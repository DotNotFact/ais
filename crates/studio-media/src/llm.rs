//! Переписчик текста через Ollama (Llm.cs, 130 строк; parity-map:112) или — Rust-расширение —
//! через OpenAI-совместимый локальный сервер (llama.cpp владельца, `/v1/chat/completions`).
//!
//! Бэкенд выбирает `MediaConfig::llm_backend` (собирается из `Settings::llm_backend`).
//!
//! Модель и температура — из [`studio_core::Settings`] (`llm_model` = `gemma4:12b`,
//! `llm_temperature` = 0.4; Settings.cs:12–14). «Веб-режим» (буфер обмена, Llm.cs:97–98) —
//! [`web_task`]; буфер — студия UI.
//!
//! VRAM-протокол: `unload=true` → `keep_alive=0` (выгрузка модели сразу после ответа —
//! «видеопамять досталась генератору», Llm.cs:33,46; Program.cs:741).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::config::{
    LLM_KEEP_ALIVE_KEEP, LLM_KEEP_ALIVE_UNLOAD, LLM_OPENAI_DEFAULT_BASE_URL, LlmBackend,
    MediaConfig,
};
use crate::http::{HttpClient, HttpError, StreamResponse};
use crate::ws::base64_encode;

/// Ошибки адаптера переписчика (Ollama / OpenAI-compatible).
///
/// Тексты Ollama — дословно C#
/// (якоря в вариантах); вариант [`Ollama`](Self::Ollama) переиспользуется и OpenAI-веткой
/// (существующий тип, новый не заводим).
#[derive(Debug, Error)]
pub enum LlmError {
    /// C#: `$"Ollama: {(int)resp.StatusCode} {тело}"` (Llm.cs:60) и `$"Ollama: {err}"`
    /// на поле `error` кадра (Llm.cs:68).
    #[error("Ollama: {0}")]
    Ollama(String),
    /// Простой потока: первая загрузка модели — 180 с, между строками — 60 с (Llm.cs:58,65).
    /// В C# это `OperationCanceledException` связанного CTS — пробрасывается наружу.
    #[error("таймаут простоя Ollama ({0} с) — модель зависла")]
    IdleTimeout(u64),
    /// Соединение не установлено (C#: `HttpRequestException` — пробрасывается).
    #[error("Ollama не отвечает: {0}")]
    Unreachable(String),
    /// Кадр не разобран (в C# `JsonNode.Parse` бросает `JsonException` — не ловится, Llm.cs:67).
    #[error("кадр Ollama не разобран: {0}")]
    BadChunk(String),
    /// Картинку не прочитали (Llm.cs:40: `File.ReadAllBytesAsync`).
    #[error("не удалось прочитать картинку {path}: {reason}")]
    ImageRead { path: String, reason: String },
    /// Отмена владельцем.
    #[error("отменено владельцем")]
    Cancelled,
    /// Транспортная ошибка.
    #[error(transparent)]
    Http(#[from] HttpError),
}

/// Параметры одного запроса к модели (C# `ChatAsync`, Llm.cs:35–36).
#[derive(Debug, Clone, Default)]
pub struct ChatOptions<'a> {
    /// `json` — ответ держим в форме «любой JSON» (`format: "json"`, Llm.cs:54).
    pub json: bool,
    /// `unload` — `keep_alive=0`: выгрузить модель сразу после ответа, чтобы видеопамять
    /// досталась генератору (Llm.cs:33,46).
    pub unload: bool,
    /// `imagePath` — кадр для «оживления»: base64 в `user.images` (Llm.cs:39–40).
    pub image_path: Option<&'a Path>,
    /// `schema` — JSON Schema: Ollama сам держит ответ в этой форме (сценарий урока,
    /// Llm.cs:52–53); важнее `json`.
    pub schema: Option<&'a Value>,
    /// Контекст модели (C# `numCtx = 8192`, Llm.cs:36; дефолт — из
    /// [`MediaConfig::llm_num_ctx`]).
    pub num_ctx: i32,
}

impl ChatOptions<'_> {
    /// Дефолты C#: json=false, unload=false, без картинки и схемы, `num_ctx` из конфига.
    #[must_use]
    pub const fn new(cfg: &MediaConfig) -> Self {
        Self {
            json: false,
            unload: false,
            image_path: None,
            schema: None,
            num_ctx: cfg.llm_num_ctx,
        }
    }
}

/// Клиент Ollama (Llm.cs:11). Модель/температура — из настроек.
pub struct LlmClient {
    http: HttpClient,
    model: String,
    temperature: f64,
    cfg: MediaConfig,
}

impl LlmClient {
    /// Адрес — по бэкенду из `cfg`: Ollama → `Settings::ollama_url` (C# Settings.cs:11:
    /// `http://127.0.0.1:11434`); `OpenAi` → `cfg.llm_base_url` / `Settings::llm_base_url`,
    /// пусто → [`LLM_OPENAI_DEFAULT_BASE_URL`].
    ///
    /// # Errors
    ///
    /// [`HttpError::BadUrl`] — адрес не разобран.
    pub fn new(settings: &studio_core::Settings, cfg: MediaConfig) -> Result<Self, HttpError> {
        // Адрес по бэкенду из конфига (cfg собирается из Settings — from_settings):
        // Ollama → settings.ollama_url; OpenAi → cfg.llm_base_url, иначе
        // settings.llm_base_url, иначе дефолт llama.cpp владельца (:8091).
        let url = match cfg.llm_backend {
            LlmBackend::Ollama => settings.ollama_url.clone(),
            LlmBackend::OpenAi => {
                let from_cfg = cfg.llm_base_url.trim();
                let from_settings = settings.llm_base_url.trim();
                if !from_cfg.is_empty() {
                    from_cfg.to_string()
                } else if !from_settings.is_empty() {
                    from_settings.to_string()
                } else {
                    LLM_OPENAI_DEFAULT_BASE_URL.to_string()
                }
            }
        };
        Ok(Self {
            http: HttpClient::from_url(&url)?,
            model: settings.llm_model.clone(),
            temperature: settings.llm_temperature,
            cfg,
        })
    }

    /// Переписчик жив? Ollama — C# `AliveAsync` (Llm.cs:15–19: GET `/api/tags`, 800 мс,
    /// catch → false); `OpenAi` — GET `/v1/models` (тот же таймаут пробы, catch → false).
    pub async fn alive(&self, cancel: &CancellationToken) -> bool {
        let path = match self.cfg.llm_backend {
            LlmBackend::Ollama => "/api/tags",
            LlmBackend::OpenAi => "/v1/models",
        };
        matches!(
            self.http
                .get(
                    path,
                    Duration::from_millis(self.cfg.llm_alive_timeout_ms),
                    cancel
                )
                .await,
            Ok(r) if r.is_success()
        )
    }

    /// Модель на месте? Ollama — C# `HasModelAsync` (Llm.cs:21–29: `/api/tags`,
    /// `models[].name` равно модели или модели с `:latest`; catch → false).
    /// `OpenAi` — `/v1/models`, `data[].id` равно модели (alias llama.cpp — дословно;
    /// catch → false).
    pub async fn has_model(&self, cancel: &CancellationToken) -> bool {
        match self.cfg.llm_backend {
            LlmBackend::Ollama => match self
                .http
                .get(
                    "/api/tags",
                    Duration::from_secs(self.cfg.llm_http_timeout_s),
                    cancel,
                )
                .await
            {
                Ok(r) => r.json().is_ok_and(|v| {
                    v.get("models")
                        .and_then(Value::as_array)
                        .is_some_and(|models| {
                            models.iter().any(|m| {
                                m.get("name").and_then(Value::as_str).is_some_and(|name| {
                                    name == self.model || name == format!("{}:latest", self.model)
                                })
                            })
                        })
                }),
                Err(_) => false,
            },
            LlmBackend::OpenAi => match self
                .http
                .get(
                    "/v1/models",
                    Duration::from_secs(self.cfg.llm_http_timeout_s),
                    cancel,
                )
                .await
            {
                Ok(r) => r.json().is_ok_and(|v| {
                    v.get("data")
                        .and_then(Value::as_array)
                        .is_some_and(|models| {
                            models.iter().any(|m| {
                                m.get("id").and_then(Value::as_str) == Some(self.model.as_str())
                            })
                        })
                }),
                Err(_) => false,
            },
        }
    }

    /// Один запрос к модели: ответ потоком (`on_token` - живой вывод, Llm.cs:35).
    /// Возвращает [`clean`](Self::clean)-нутый полный ответ.
    ///
    /// # Errors
    ///
    /// [`LlmError`] - не-2xx, поле `error`, битый кадр, таймаут простоя, отмена.
    pub async fn chat(
        &self,
        system: &str,
        user: &str,
        opts: &ChatOptions<'_>,
        on_token: impl FnMut(&str),
        cancel: &CancellationToken,
    ) -> Result<String, LlmError> {
        Ok(self
            .chat_with_usage(system, user, opts, on_token, cancel)
            .await?
            .text)
    }

    /// То же, что [`Self::chat`], но с расходом токенов провайдера в [`ChatReply`]:
    /// Ollama - `prompt_eval_count`/`eval_count` финального чанка, OpenAI-совместимый -
    /// `usage.{prompt,completion}_tokens`. Неизвестный usage - нули (не выдумываем).
    ///
    /// # Errors
    ///
    /// Как у [`Self::chat`].
    pub async fn chat_with_usage(
        &self,
        system: &str,
        user: &str,
        opts: &ChatOptions<'_>,
        mut on_token: impl FnMut(&str),
        cancel: &CancellationToken,
    ) -> Result<ChatReply, LlmError> {
        // OpenAI-совместимый бэкенд — отдельная нестримовая ветка (llama.cpp);
        // Ollama-путь ниже не тронут.
        if matches!(self.cfg.llm_backend, LlmBackend::OpenAi) {
            return self.chat_openai(system, user, on_token, cancel).await;
        }
        let mut user_msg = json!({ "role": "user", "content": user });
        // gemma4 видит картинки: для «оживления» кадра переписчик смотрит на сам кадр (Llm.cs:39–40)
        if let Some(image_path) = opts.image_path {
            let bytes = std::fs::read(image_path).map_err(|e| LlmError::ImageRead {
                path: image_path.to_string_lossy().into_owned(),
                reason: e.to_string(),
            })?;
            user_msg["images"] = json!([base64_encode(&bytes)]);
        }
        let mut body = json!({
            "model": self.model,
            "stream": true,
            "think": false,
            // unload ? 0 : "2m" (Llm.cs:46) — число или строка, как в C#
            // unload ? 0 : "2m" (Llm.cs:46) — число или строка, как в C#
            "keep_alive": if opts.unload { json!(LLM_KEEP_ALIVE_UNLOAD) } else { json!(LLM_KEEP_ALIVE_KEEP) },
            "options": { "temperature": self.temperature, "num_ctx": opts.num_ctx },
            "messages": [
                { "role": "system", "content": system },
                user_msg,
            ],
        });
        // schema важнее json (Llm.cs:52–54)
        if let Some(schema) = opts.schema {
            body["format"] = schema.clone();
        } else if opts.json {
            body["format"] = json!("json");
        }

        // Свой таймаут простоя: при потоковом чтении HttpClient.Timeout не действует,
        // заглохшая модель висела бы вечно (Llm.cs:56–58: первая загрузка — до ~2 мин).
        let mut resp: StreamResponse = tokio::select! {
            r = self.http.post_json_stream(
                "/api/chat",
                &body,
                Duration::from_secs(self.cfg.llm_idle_first_s),
                cancel,
            ) => r?,
            () = cancel.cancelled() => return Err(LlmError::Cancelled),
        };
        if !resp.is_success() {
            let text = resp.read_all_text().await.unwrap_or_default();
            return Err(LlmError::Ollama(format!("{} {}", resp.status, text)));
        }

        let mut sb = String::new();
        let mut usage = (0u64, 0u64);
        loop {
            let line = tokio::select! {
                r = tokio::time::timeout(
                    Duration::from_secs(self.cfg.llm_idle_line_s),
                    resp.read_line(),
                ) => r.map_err(|_| LlmError::IdleTimeout(self.cfg.llm_idle_line_s))??,
                () = cancel.cancelled() => return Err(LlmError::Cancelled),
            };
            let Some(line) = line else { break }; // конец потока
            if line.is_empty() {
                continue;
            }
            let chunk: Value =
                serde_json::from_str(&line).map_err(|e| LlmError::BadChunk(e.to_string()))?;
            if let Some(err) = chunk.get("error") {
                let msg = err.as_str().map_or_else(|| err.to_string(), String::from);
                return Err(LlmError::Ollama(msg));
            }
            let tok = chunk
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !tok.is_empty() {
                sb.push_str(tok);
                on_token(tok);
            }
            if chunk.get("done").and_then(Value::as_bool) == Some(true) {
                usage = usage_ollama(&chunk);
                break;
            }
        }
        Ok(ChatReply {
            text: Self::clean(&sb),
            tokens_in: usage.0,
            tokens_out: usage.1,
        })
    }

    /// Один запрос к OpenAI-совместимому серверу (llama.cpp): POST
    /// `/v1/chat/completions` `{model, messages:[{role,content}…], stream:false,
    /// temperature}`, ответ — `choices[0].message.content`.
    ///
    /// Ollama-специфика (`keep_alive`/`unload`, `num_ctx`, `format: json|schema`, картинки
    /// в `images[]`) сюда не переносится — llama.cpp этот набор не принимает; ветка
    /// `ChatOptions` не смотрит. Таймаут — общий `llm_http_timeout_s` из конфига;
    /// idle-line таймаут простоя между NDJSON-строками к ней неприменим: тело не стримится,
    /// `post_json` держит таймаут на запрос целиком. Пустой/отсутствующий `content`
    /// (в т.ч. пустой `choices`) → ошибка существующим типом [`LlmError::Ollama`].
    async fn chat_openai(
        &self,
        system: &str,
        user: &str,
        mut on_token: impl FnMut(&str),
        cancel: &CancellationToken,
    ) -> Result<ChatReply, LlmError> {
        let body = json!({
            "model": self.model,
            "stream": false,
            "temperature": self.temperature,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
        });
        let resp = self
            .http
            .post_json(
                "/v1/chat/completions",
                &body,
                Duration::from_secs(self.cfg.llm_http_timeout_s),
                cancel,
            )
            .await?;
        if !resp.is_success() {
            return Err(LlmError::Ollama(format!("{} {}", resp.status, resp.text())));
        }
        let v = resp.json()?;
        let content = v
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        let Some(content) = content else {
            return Err(LlmError::Ollama(
                "пустой ответ OpenAI-совместимого переписчика: нет choices[0].message.content"
                    .to_string(),
            ));
        };
        // Не стримится: живой вывод — один вызов с полным текстом (Ollama шлёт по токенам).
        let (tokens_in, tokens_out) = usage_openai(&v);
        on_token(content);
        Ok(ChatReply {
            text: Self::clean(content),
            tokens_in,
            tokens_out,
        })
    }

    /// Какие модели Ollama сейчас лежат в памяти (имя → ГБ видеопамяти; C# `LoadedAsync`,
    /// Llm.cs:77–88: `/api/ps` 1000 мс; catch → пустой словарь; `size_vram/1e9` с округлением
    /// до 0.1 — `Math.Round(x, 1)`, к чётным).
    pub async fn loaded(&self, cancel: &CancellationToken) -> BTreeMap<String, f64> {
        let mut d = BTreeMap::new();
        if let Ok(r) = self
            .http
            .get(
                "/api/ps",
                Duration::from_millis(self.cfg.llm_ps_timeout_ms),
                cancel,
            )
            .await
        {
            if let Ok(v) = r.json() {
                if let Some(models) = v.get("models").and_then(Value::as_array) {
                    for m in models {
                        let name = m
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("?")
                            .to_string();
                        let size = m.get("size_vram").and_then(Value::as_i64).unwrap_or(0);
                        d.insert(name, round_gb(size));
                    }
                }
            }
        }
        d
    }

    /// Выгрузить модель из видеопамяти немедленно (C# `UnloadAsync`, Llm.cs:91–94:
    /// POST `/api/generate` `{model, keep_alive: 0}`; ошибки глушатся). Вызывается перед
    /// любой генерацией (Program.cs:741 «видеопамять — генератору») и в `FreeAll`
    /// (Program.cs:1208).
    ///
    /// Без cancellation-токена — как в C# (Llm.cs:91–94: `UnloadAsync()` без ct): выгрузка
    /// VRAM должна уйти в провод, даже если владелец уже отменил прогон («Стоп»/FreeAll,
    /// Program.cs:741, 1208–1212), иначе модель останется в VRAM — две модели разом = OOM,
    /// боль владельца (AGENTS.md:25). Тот же паттерн, что [`ComfyClient::free`]
    /// (Comfy.cs:141–144 — без ct).
    pub async fn unload(&self) {
        let body = json!({ "model": self.model, "keep_alive": LLM_KEEP_ALIVE_UNLOAD });
        let _ = self
            .http
            .post_json(
                "/api/generate",
                &body,
                Duration::from_secs(self.cfg.llm_http_timeout_s),
                &CancellationToken::new(),
            )
            .await;
    }

    /// Текст задания для веб-нейронки: системная инструкция + запрос одним куском
    /// (C# `WebTask`, Llm.cs:97–98, дословно).
    #[must_use]
    pub fn web_task(system: &str, user: &str) -> String {
        format!(
            "{}\n\n---\nВХОДНОЙ ТЕКСТ:\n{}\n---\nОтветь строго в формате, описанном выше, без пояснений.",
            system.trim(),
            user.trim()
        )
    }

    /// Убирает обёртки ```...``` и кавычки, которые модели любят добавлять
    /// (C# `Clean`, Llm.cs:101–111, дословно).
    #[must_use]
    pub fn clean(t: &str) -> String {
        let mut s = t.trim().to_string();
        if s.starts_with("```") {
            // C#: nl = IndexOf('\n'); t = nl > 0 ? t[(nl + 1)..] : t[3..];
            match s.find('\n') {
                Some(nl) if nl > 0 => s = s[nl + 1..].to_string(),
                _ => s = s[3..].to_string(),
            }
            if s.ends_with("```") {
                s = s[..s.len() - 3].to_string();
            }
        }
        // C#: Trim().Trim('"').Trim() — кавычки с обеих сторон (все подряд)
        s.trim().trim_matches('"').trim().to_string()
    }
}

/// `Math.Round(x, 1)` — к чётным (MidpointRounding.ToEven — дефолт C#, Llm.cs:84).
// long → double: то же деление, что в C# (Llm.cs:84); size_vram — десетты ГБ, < 2^53 байт.
#[allow(clippy::cast_precision_loss)]
fn round_gb(bytes: i64) -> f64 {
    let x = bytes as f64 / 1e9;
    let scaled = x * 10.0;
    let floor = scaled.floor();
    let diff = scaled - floor;
    let r = if diff < 0.5 {
        floor
    } else if diff > 0.5 {
        floor + 1.0
    } else if floor % 2.0 == 0.0 {
        floor
    } else {
        floor + 1.0
    };
    r / 10.0
}

/// Ответ модели вместе с расходом токенов провайдера (usage).
///
/// Неизвестный usage - нули: выдумывать число хуже, чем честно не знать
/// (бюджет по токенам тогда просто не сработает).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatReply {
    /// Полный очищенный ответ.
    pub text: String,
    /// Токены запроса (prompt).
    pub tokens_in: u64,
    /// Токены ответа (completion).
    pub tokens_out: u64,
}

/// Usage OpenAI-ответа: (`prompt_tokens`, `completion_tokens`); нет поля - нули.
fn usage_openai(v: &Value) -> (u64, u64) {
    let usage = v.get("usage");
    (
        usage
            .and_then(|u| u.get("prompt_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        usage
            .and_then(|u| u.get("completion_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
    )
}

/// Usage финального Ollama-чанка: `prompt_eval_count`/`eval_count`.
fn usage_ollama(chunk: &Value) -> (u64, u64) {
    (
        chunk
            .get("prompt_eval_count")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        chunk.get("eval_count").and_then(Value::as_u64).unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_parsing_both_protocols() {
        let openai = json!({"usage": {"prompt_tokens": 120, "completion_tokens": 34}});
        assert_eq!(usage_openai(&openai), (120, 34));
        assert_eq!(
            usage_openai(&json!({})),
            (0, 0),
            "нет usage - нули, не выдумка"
        );
        let ollama = json!({"done": true, "prompt_eval_count": 200, "eval_count": 50});
        assert_eq!(usage_ollama(&ollama), (200, 50));
        assert_eq!(usage_ollama(&json!({"done": true})), (0, 0));
    }
}
