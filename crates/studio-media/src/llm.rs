//! Переписчик текста через Ollama (Llm.cs, 130 строк; parity-map:112).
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

use crate::config::{LLM_KEEP_ALIVE_KEEP, LLM_KEEP_ALIVE_UNLOAD, MediaConfig};
use crate::http::{HttpClient, HttpError, StreamResponse};
use crate::ws::base64_encode;

/// Ошибки адаптера Ollama. Тексты — дословно C# (якоря в вариантах).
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
    /// Адрес — `Settings::ollama_url` (C# Settings.cs:11: `http://127.0.0.1:11434`).
    ///
    /// # Errors
    ///
    /// [`HttpError::BadUrl`] — адрес не разобран.
    pub fn new(settings: &studio_core::Settings, cfg: MediaConfig) -> Result<Self, HttpError> {
        Ok(Self {
            http: HttpClient::from_url(&settings.ollama_url)?,
            model: settings.llm_model.clone(),
            temperature: settings.llm_temperature,
            cfg,
        })
    }

    /// Ollama жив? (C# `AliveAsync`, Llm.cs:15–19: GET `/api/tags`, 800 мс, catch → false).
    pub async fn alive(&self, cancel: &CancellationToken) -> bool {
        matches!(
            self.http
                .get(
                    "/api/tags",
                    Duration::from_millis(self.cfg.llm_alive_timeout_ms),
                    cancel
                )
                .await,
            Ok(r) if r.is_success()
        )
    }

    /// Модель на месте? (C# `HasModelAsync`, Llm.cs:21–29: `/api/tags`, `models[].name`
    /// равно модели или модели с `:latest`; catch → false).
    pub async fn has_model(&self, cancel: &CancellationToken) -> bool {
        match self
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
        }
    }

    /// Один запрос к модели: ответ потоком (`on_token` — живой вывод, Llm.cs:35).
    /// Возвращает [`clean`](Self::clean)-нутый полный ответ.
    ///
    /// # Errors
    ///
    /// [`LlmError`] — не-2xx, поле `error`, битый кадр, таймаут простоя, отмена.
    pub async fn chat(
        &self,
        system: &str,
        user: &str,
        opts: &ChatOptions<'_>,
        mut on_token: impl FnMut(&str),
        cancel: &CancellationToken,
    ) -> Result<String, LlmError> {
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
                break;
            }
        }
        Ok(Self::clean(&sb))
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
