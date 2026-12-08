//! ACP-адаптер студии (задача 7.6, фаза 7): stdio JSONL, JSON-RPC 2.0, протокол ACP v1
//! (stable, agentclientprotocol.com). Команда `aistudio-rs acp` (studio-cli) запускает
//! [`AcpServer::serve`].
//!
//! Роли: studio-rs — АГЕНТ, внешний клиент (Orca/Zed/Cursor) — КЛИЕНТ. Транспорт —
//! построчный JSON-RPC 2.0 (одно сообщение — одна строка, UTF-8, вложенных переводов строк
//! нет, батчи запрещены → массив на входе это `-32600`); stdout — только сообщения
//! протокола, логи — в stderr.
//!
//! Мост — ТОНКИЙ адаптер к живому демону по HTTP (D-P7-4), как MCP-мост 7.5: сам он не
//! пишет `queue.json` и не строит `Job` — `BuildJob` и очередь остаются на сервере. Демон
//! не поднят — `--no-window` в фоне и опрос `/api/health`; `Origin` обязателен (D-P7-2).
//!
//! Контракт v1 baseline (скоуп 7.6):
//!
//! - `initialize` → `protocolVersion: "1"`, `agentCapabilities` (`loadSession: false`,
//!   `promptCapabilities` без image/audio/embeddedContext, `mcpCapabilities` без http/sse,
//!   пустые `sessionCapabilities`), `agentInfo`, `authMethods: []` (авторизации нет —
//!   локальная студия). До `initialize` прочие запросы → `-32600` (кроме `ping`).
//! - `session/new` → `{sessionId}`. `cwd` обязателен, абсолютный и внутри песочницы
//!   (`AiRoot` — паритет MCP `text_file`). `mcpServers` непустой → `-32602`: запуск
//!   произвольных процессов из клиентского запроса — поверхность атаки.
//!   `_meta.recipe` — рецепт сессии (по умолчанию [`DEFAULT_RECIPE`]).
//! - `session/prompt` → `{stopReason}`. Поблочно: `text` → текст задачи, `resource_link`
//!   (путь `file://`, внутри песочницы; первая картинка → `image`) → вход задачи.
//!   Семантика хода — ВАРИАНТ 1 плана: задача встаёт в очередь, ответ `end_turn` сразу
//!   (правило 4 — ▶ нажимает владелец); статусы хода — уведомления `session/update`
//!   (`agent_message_chunk`, `tool_call`). `refusal` — отказ `BuildJob` (текст дословно),
//!   `cancelled` — отмена сессии, `max_tokens`/`max_turn_requests` не выдаются.
//! - `session/cancel` — УВЕДОМЛЕНИЕ (не запрос): отменяет последнюю задачу сессии
//!   (`POST /api/queue/cancel`) и помечает сессию отменённой — ход, который начнётся или
//!   ещё не ответил, закроется `stopReason: "cancelled"`, а не ошибкой.
//!
//! Ошибки: `-32700` битый JSON, `-32600` не объект/неизвестное состояние (до
//! `initialize`), `-32601` неизвестный метод, `-32602` параметры (cwd, prompt, sessionId),
//! `-32603` транспорт демона. `session/request_permission` (агент → клиент) в v1 baseline
//! НЕ выдаётся: агент не запускает инструментов, разрешения `ask/never/deny` — задача 7.9.
//! Расширяемость — `_meta` (клиент), методы с префиксом `_` не поддерживаются в baseline.
//!
//! Отклонение от спецификации (зафиксировано в отчёте 7.6): `session/cancel` обрабатывается
//! в потоке чтения, запросы — в своих потоках (так отмена приходит во время хода), но сам
//! ход — постановка в очередь без ожидания движка, поэтому окно «отмена во время хода»
//! короткое. Длинный ход (ожидание результата) — вариант 2, отложен (TODO.md).

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value, json};
use studio_core::Settings;

use crate::http::{Client, url_encode};

/// Версия протокола ACP (v1 — stable; v2 — Preview, не реализуется в baseline).
pub const PROTOCOL_VERSION: &str = "1";

/// Имя агента в `initialize` (`agentInfo.name`).
const AGENT_NAME: &str = "AI Studio";

/// Рецепт сессии по умолчанию: ACP не несёт рецепта — студия ставит фото.
const DEFAULT_RECIPE: &str = "photo";

/// Расширения файлов, которые уходят в payload как `image` (правка/оживление кадра).
const IMAGE_EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Ошибка JSON-RPC (код + сообщение).
#[derive(Debug)]
struct RpcError {
    code: i64,
    message: String,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Состояние ACP-сессии: рабочая папка клиента, рецепт, последняя задача, флаг отмены.
#[derive(Debug)]
struct Session {
    /// Рецепт сессии (`_meta.recipe` в `session/new`, иначе [`DEFAULT_RECIPE`]).
    recipe: String,
    /// `session/cancel` пришёл: следующий/текущий ход закроется `cancelled`.
    cancelled: bool,
    /// id последней задачи — отмена по `session/cancel`.
    last_job: Option<String>,
}

/// ACP-адаптер: клиент живого демона + сессии + путь exe для автозапуска.
pub struct AcpServer {
    api: Client,
    /// Корень песочницы (`AiRoot`) — проверка `cwd` и путей `resource_link`.
    ai_root: String,
    /// Путь к `aistudio-rs`: демон не поднят → `--no-window`. `None` — не поднимать (тесты).
    exe: Option<PathBuf>,
    sessions: Mutex<HashMap<String, Session>>,
    /// Счётчик id сессий (`acp-000001`).
    ids: AtomicU64,
    /// `initialize` был: до него прочие запросы → `-32600`.
    initialized: AtomicBool,
}

impl AcpServer {
    /// Сервер по настройкам студии: порт/таймаут и корень песочницы — из конфига.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        Self {
            api: Client::new(settings),
            ai_root: settings.ai_root.clone(),
            exe: std::env::current_exe().ok(),
            sessions: Mutex::new(HashMap::new()),
            ids: AtomicU64::new(0),
            initialized: AtomicBool::new(false),
        }
    }

    /// Без автозапуска — для тестов с уже поднятым демоном.
    #[must_use]
    pub fn without_autostart(settings: &Settings) -> Self {
        let mut server = Self::new(settings);
        server.exe = None;
        server
    }

    /// stdout-цикл: строки читаются в этом потоке. `initialize`/`ping`/`session/new`
    /// выполняются здесь же, по порядку (рукопожатие детерминировано); `session/prompt` —
    /// в своём потоке, поэтому `session/cancel` приходит ВО ВРЕМЯ хода. Ответы пишутся
    /// под общим мьютексом; потоки дожидаются в конце — EOF не теряет ответов.
    ///
    /// # Errors
    ///
    /// Ошибка чтения stdin или записи ответа в stdout (клиент закрыл канал — штатный конец).
    pub fn serve<R: BufRead, W: Write + Send + 'static>(
        self: Arc<Self>,
        input: R,
        output: W,
    ) -> io::Result<()> {
        let out = Arc::new(Mutex::new(output));
        let mut pending = Vec::new();
        for line in input.lines() {
            let line = line?;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(line) else {
                // JSON-RPC 2.0: parse error → -32700, id неизвестен → null.
                write_msg(
                    &out,
                    &error_value(&Value::Null, &RpcError::new(-32700, "Parse error")),
                )?;
                continue;
            };
            // Батч (массив) запрещён — это не запрос и не уведомление: ответ с id null.
            if !msg.is_object() {
                write_msg(
                    &out,
                    &error_value(&Value::Null, &RpcError::new(-32600, "Invalid Request")),
                )?;
                continue;
            }
            if msg.get("id").is_none_or(Value::is_null) {
                self.notification(&msg);
                continue;
            }
            // Долгий запрос (ход) — отдельный поток; остальное — по порядку здесь.
            if msg.get("method").and_then(Value::as_str) == Some("session/prompt") {
                let me = Arc::clone(&self);
                let sink = Arc::clone(&out);
                pending.push(std::thread::spawn(move || {
                    if let Some(reply) = me.handle(&msg, &sink) {
                        let _ = write_msg(&sink, &reply);
                    }
                }));
                continue;
            }
            if let Some(reply) = self.handle(&msg, &out) {
                write_msg(&out, &reply)?;
            }
        }
        for handle in pending {
            let _ = handle.join();
        }
        Ok(())
    }

    /// Уведомления клиента: `session/cancel` отменяет задачу; прочие (`notifications/*`)
    /// ответа не ждут и молча игнорируются.
    fn notification(&self, msg: &Value) {
        if msg.get("method").and_then(Value::as_str) != Some("session/cancel") {
            return;
        }
        let Some(session_id) = msg
            .get("params")
            .and_then(|params| params.get("sessionId"))
            .and_then(Value::as_str)
        else {
            return;
        };
        let job = {
            let mut sessions = lock(&self.sessions);
            sessions.get_mut(session_id).and_then(|session| {
                session.cancelled = true;
                session.last_job.clone()
            })
        };
        if let Some(job) = job {
            // Отмена — waiting/paused (JobQueue::cancel); идущих воркеров в Rust ещё нет (G8).
            let _ = self.cancel_job(&job);
        }
    }

    /// Один запрос → ответ (`None` — уведомление, ответа не ждёт).
    fn handle<W: Write>(&self, msg: &Value, out: &Mutex<W>) -> Option<Value> {
        let id = msg.get("id").filter(|value| !value.is_null())?.clone();
        let Some(obj) = msg.as_object() else {
            return Some(error_value(&id, &RpcError::new(-32600, "Invalid Request")));
        };
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            return Some(error_value(&id, &RpcError::new(-32600, "Invalid Request")));
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        // Спецификация ACP v1: до initialize агент отвечает -32600 (ping — исключение).
        if method != "initialize" && method != "ping" && !self.initialized.load(Ordering::SeqCst) {
            return Some(error_value(
                &id,
                &RpcError::new(-32600, "Invalid Request: сначала initialize"),
            ));
        }
        let result = match method {
            "initialize" => Ok(self.initialize(&params)),
            "ping" => Ok(json!({})),
            "session/new" => self.session_new(&params),
            "session/prompt" => self.session_prompt(&params, out),
            _ => Err(RpcError::new(-32601, "Method not found")),
        };
        Some(match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(err) => error_value(&id, &err),
        })
    }

    /// `initialize`: версия протокола, возможности агента, `authMethods: []`.
    fn initialize(&self, _params: &Value) -> Value {
        self.initialized.store(true, Ordering::SeqCst);
        json!({
            "protocolVersion": PROTOCOL_VERSION,
            "agentCapabilities": {
                // Сессии не восстанавливаются после перезапуска (очередь — у владельца).
                "loadSession": false,
                // Картинки/аудио в prompt не принимаются; вложения — resource_link.
                "promptCapabilities": { "image": false, "audio": false, "embeddedContext": false },
                "mcpCapabilities": { "http": false, "sse": false },
                "sessionCapabilities": {},
            },
            "agentInfo": { "name": AGENT_NAME, "version": env!("CARGO_PKG_VERSION") },
            // Локальная студия: вход не нужен, методов авторизации нет.
            "authMethods": [],
        })
    }

    /// `session/new`: `cwd` в песочнице, `mcpServers` пустой → `sessionId`.
    fn session_new(&self, params: &Value) -> Result<Value, RpcError> {
        let cwd = params.get("cwd").and_then(Value::as_str).unwrap_or("");
        if cwd.trim().is_empty() {
            return Err(RpcError::new(-32602, "Invalid params: cwd обязателен"));
        }
        if !Path::new(cwd).is_absolute() {
            return Err(RpcError::new(
                -32602,
                "Invalid params: cwd должен быть абсолютным путём",
            ));
        }
        let full = studio_core::sandbox::full_path(cwd);
        if !in_sandbox(&self.ai_root, &full) {
            return Err(RpcError::new(
                -32602,
                format!("cwd вне песочницы студии: {}", full.display()),
            ));
        }
        // Клиентский MCP-сервер = запуск процесса по запросу клиента — не принимаем.
        if params
            .get("mcpServers")
            .and_then(Value::as_array)
            .is_some_and(|servers| !servers.is_empty())
        {
            return Err(RpcError::new(
                -32602,
                "mcpServers: запуск внешних MCP-серверов не поддерживается",
            ));
        }
        let recipe = params
            .get("_meta")
            .and_then(|meta| meta.get("recipe"))
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .unwrap_or(DEFAULT_RECIPE)
            .to_string();
        let n = self.ids.fetch_add(1, Ordering::SeqCst) + 1;
        let session_id = format!("acp-{n:06x}");
        lock(&self.sessions).insert(
            session_id.clone(),
            Session {
                recipe,
                cancelled: false,
                last_job: None,
            },
        );
        Ok(json!({ "sessionId": session_id }))
    }

    /// `session/prompt`: задача в очередь демона, ответ — `stopReason` (ВАРИАНТ 1).
    fn session_prompt<W: Write>(&self, params: &Value, out: &Mutex<W>) -> Result<Value, RpcError> {
        let Some(session_id) = params.get("sessionId").and_then(Value::as_str) else {
            return Err(RpcError::new(-32602, "Invalid params: sessionId"));
        };
        let (recipe, cancelled) = {
            let sessions = lock(&self.sessions);
            let Some(session) = sessions.get(session_id) else {
                return Err(RpcError::new(-32602, "Invalid params: неизвестная сессия"));
            };
            (session.recipe.clone(), session.cancelled)
        };
        let (text, image) = prompt_text(params.get("prompt"), &self.ai_root)?;
        if cancelled {
            self.take_cancel(session_id);
            return Ok(json!({ "stopReason": "cancelled" }));
        }
        if let Err(why) = self.ensure_daemon() {
            return Err(RpcError::new(-32603, why));
        }
        let payload = job_payload(&recipe, &text, image, params.get("_meta"));
        let (status, resp) = self
            .api
            .post_json("/api/run", &payload)
            .map_err(|err| RpcError::new(-32603, err.to_string()))?;
        if let Some(err) = resp
            .get("error")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
        {
            // Отказ BuildJob — текст дословно клиенту, ход закрыт (не ошибка RPC).
            send_chunk(out, session_id, err);
            return Ok(json!({ "stopReason": "refusal" }));
        }
        if status != 200 {
            return Err(RpcError::new(-32603, format!("демон вернул HTTP {status}")));
        }
        let job = resp
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let group = resp
            .get("group")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if self.note_job(session_id, &job) {
            // Отмена пришла, пока шёл POST: задача уже в очереди — снимаем её.
            let _ = self.cancel_job(&job);
            send_chunk(out, session_id, "Отменено");
            return Ok(json!({ "stopReason": "cancelled" }));
        }
        send_chunk(
            out,
            session_id,
            &format!(
                "В очереди: id {job}, группа «{group}» — ждёт ▶ владельца во вкладке «Очередь»."
            ),
        );
        send_update(
            out,
            session_id,
            &json!({
                "sessionUpdate": "tool_call",
                "toolCallId": job,
                "title": "Задача в очереди AI Studio",
                "kind": "other",
                "status": "completed",
            }),
        );
        Ok(json!({ "stopReason": "end_turn" }))
    }

    /// Запомнить задачу сессии; `true` — отмена пришла, пока шёл POST.
    fn note_job(&self, session_id: &str, job: &str) -> bool {
        let mut sessions = lock(&self.sessions);
        sessions.get_mut(session_id).is_some_and(|session| {
            session.last_job = Some(job.to_string());
            let flag = session.cancelled;
            session.cancelled = false;
            flag
        })
    }

    /// Отменить задачу демона (`POST /api/queue/cancel`; id — в query).
    fn cancel_job(&self, job: &str) -> Result<(u16, Value), crate::http::ClientError> {
        let path = format!("/api/queue/cancel?id={}", url_encode(job));
        self.api.post_json(&path, &json!({}))
    }

    /// Сбросить флаг отмены сессии (ход закрылся `cancelled`).
    fn take_cancel(&self, session_id: &str) {
        if let Some(session) = lock(&self.sessions).get_mut(session_id) {
            session.cancelled = false;
        }
    }

    /// Демон не поднят → поднять (`--no-window`); ошибка — причина для `-32603`.
    fn ensure_daemon(&self) -> Result<(), String> {
        match &self.exe {
            Some(exe) => crate::http::ensure_daemon(&self.api, exe),
            None => self
                .api
                .get_json("/api/health")
                .map(|_| ())
                .map_err(|err| err.to_string()),
        }
    }
}

/// Блоки `prompt` (ACP v1 baseline: `text` + `resource_link`) → текст задачи и картинка.
/// Пути `resource_link` проверяются песочницей студии (паритет MCP `text_file`).
fn prompt_text(
    prompt: Option<&Value>,
    ai_root: &str,
) -> Result<(String, Option<String>), RpcError> {
    let Some(blocks) = prompt.and_then(Value::as_array) else {
        return Err(RpcError::new(-32602, "Invalid params: prompt"));
    };
    if blocks.is_empty() {
        return Err(RpcError::new(-32602, "Invalid params: пустой prompt"));
    }
    let mut parts: Vec<String> = Vec::new();
    let mut image: Option<String> = None;
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let Some(text) = block.get("text").and_then(Value::as_str) else {
                    return Err(RpcError::new(-32602, "Invalid params: text-блок без text"));
                };
                parts.push(text.to_string());
            }
            Some("resource_link") => {
                let Some(uri) = block.get("uri").and_then(Value::as_str) else {
                    return Err(RpcError::new(
                        -32602,
                        "Invalid params: resource_link без uri",
                    ));
                };
                let path = file_uri_path(uri);
                let full = studio_core::sandbox::full_path(&path);
                if !in_sandbox(ai_root, &full) {
                    return Err(RpcError::new(
                        -32602,
                        format!("файл вне песочницы студии: {}", full.display()),
                    ));
                }
                let text = full.to_string_lossy().into_owned();
                if image.is_none() && is_image(&text) {
                    image = Some(text);
                } else {
                    parts.push(format!("Файл: {text}"));
                }
            }
            other => {
                return Err(RpcError::new(
                    -32602,
                    format!(
                        "Invalid params: неподдерживаемый блок prompt ({})",
                        other.unwrap_or("без type")
                    ),
                ));
            }
        }
    }
    let text = parts.join("\n").trim().to_string();
    if text.is_empty() && image.is_none() {
        return Err(RpcError::new(-32602, "Invalid params: пустой prompt"));
    }
    Ok((text, image))
}

/// Путь в песочнице: сам корень (`cwd` = `AiRoot`) или что-то внутри него.
/// [`studio_core::sandbox::under`] требует префикс с разделителем — корень ему не «под».
fn in_sandbox(root: &str, full: &Path) -> bool {
    full == studio_core::sandbox::full_path(root) || studio_core::sandbox::under(root, full)
}

/// `file:///D:/AI/...` → путь файла (Windows: срезать `file://` и ведущий `/`).
fn file_uri_path(uri: &str) -> String {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    // Процент-кодирование ACP не требует, но пробел `%20` встречается — простой случай.
    rest.replace("%20", " ")
}

/// Расширение — картинка (уходит в payload как `image`).
fn is_image(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            let ext = ext.to_ascii_lowercase();
            IMAGE_EXTS.contains(&ext.as_str())
        })
}

/// Payload `POST /api/run` для хода: рецепт, текст, тема, режим, картинка, только в очередь.
fn job_payload(recipe: &str, text: &str, image: Option<String>, meta: Option<&Value>) -> Value {
    let mut payload = Map::new();
    payload.insert("recipe".into(), Value::String(recipe.to_string()));
    payload.insert("text".into(), Value::String(text.to_string()));
    // Тема (папка output) — ACP её не несёт: `_meta.group`, иначе «Misc» (как MCP).
    payload.insert(
        "topic".into(),
        Value::String(
            meta.and_then(|m| m.get("group"))
                .and_then(Value::as_str)
                .filter(|group| !group.is_empty())
                .unwrap_or("Misc")
                .to_string(),
        ),
    );
    // raw — как в MCP: клиент-агент присылает готовый промпт (переписчик не нужен).
    let raw = meta.and_then(|m| m.get("raw")).and_then(Value::as_bool) == Some(true);
    payload.insert(
        "mode".into(),
        Value::String(if raw { "raw" } else { "local" }.to_string()),
    );
    if let Some(image) = image {
        payload.insert("image".into(), Value::String(image));
    }
    // Правило 4: от агента — только в очередь, ▶ нажимает владелец.
    payload.insert("enqueue".into(), Value::Bool(true));
    Value::Object(payload)
}

/// Уведомление `session/update` (без `id` — ответа не ждёт).
fn send_update<W: Write>(out: &Mutex<W>, session_id: &str, update: &Value) {
    let msg = json!({
        "jsonrpc": "2.0",
        "method": "session/update",
        "params": { "sessionId": session_id, "update": update.clone() },
    });
    let _ = write_msg(out, &msg);
}

/// Текстовый чанк ассистента (`agent_message_chunk`).
fn send_chunk<W: Write>(out: &Mutex<W>, session_id: &str, text: &str) {
    send_update(
        out,
        session_id,
        &json!({
            "sessionUpdate": "agent_message_chunk",
            "content": { "type": "text", "text": text },
        }),
    );
}

/// Запись одного сообщения: одна строка JSON + перевод строки, под мьютексом.
fn write_msg<W: Write>(out: &Mutex<W>, msg: &Value) -> io::Result<()> {
    let mut guard = lock(out);
    writeln!(guard, "{msg}")?;
    guard.flush()
}

/// Ответ с ошибкой JSON-RPC (`id` — как пришёл, `null` для parse error).
fn error_value(id: &Value, err: &RpcError) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": err.code, "message": err.message },
    })
}

/// Мьютекс без паники: отравленный замок (упавший поток-обработчик) не роняет адаптер.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::SocketAddr;
    use std::sync::Arc;

    use studio_queue::JobQueue;

    use crate::endpoints;
    use crate::http::HttpServer;
    use crate::read::ReadFacade;

    const RECIPES: &str = r#"[{ "key": "photo", "engine": "comfy", "kind": "Images" }]"#;

    /// Временный каталог (PID + наносекунды — параллельные тесты не мешают друг другу).
    fn tmp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "studio-api-acp-{}-{nanos}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).expect("временный каталог");
        dir
    }

    /// Живой контур: settings + recipes + очередь владельца + HTTP-сервер 7.3 на
    /// ephemeral-порту.
    struct Env {
        settings: Settings,
        addr: SocketAddr,
        dir: PathBuf,
        _facade: Arc<ReadFacade>,
    }

    impl Env {
        fn new(tag: &str) -> Self {
            let dir = tmp_dir(tag);
            let ai_root = dir.to_string_lossy().replace('\\', "/");
            let settings_path = dir.join("settings.json");
            std::fs::write(
                &settings_path,
                format!("{{ \"AiRoot\": \"{ai_root}\", \"DaemonPort\": 0 }}"),
            )
            .expect("settings.json");
            std::fs::write(dir.join("app").join("recipes.json"), RECIPES).expect("recipes.json");
            let settings = Settings::load(&settings_path);
            let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
            let facade = Arc::new(ReadFacade::open(settings.clone(), Arc::clone(&queue)));
            queue
                .load(&|v| facade.restore(v))
                .expect("очередь поднимается");
            let server = HttpServer::bind(0, endpoints::router(&facade), &settings)
                .expect("bind на ephemeral-порт");
            let addr = server.local_addr();
            server.spawn().expect("поток сервера");
            Self {
                settings,
                addr,
                dir,
                _facade: facade,
            }
        }

        fn server(&self) -> Arc<AcpServer> {
            Arc::new(AcpServer {
                api: Client::at(self.addr, &self.settings),
                ai_root: self.settings.ai_root.clone(),
                exe: None,
                sessions: Mutex::new(HashMap::new()),
                ids: AtomicU64::new(0),
                initialized: AtomicBool::new(false),
            })
        }

        fn cwd(&self) -> String {
            self.dir.to_string_lossy().replace('\\', "/")
        }

        fn items(&self) -> Vec<Value> {
            let text = std::fs::read_to_string(self.settings.queue_file()).expect("queue.json");
            let v: Value = serde_json::from_str(&text).expect("json");
            v.get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        }
    }

    /// Общий stdout теста: потоки-обработчики пишут под мьютексом.
    #[derive(Clone)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            lock(&self.0).extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Прогнать строки через stdio-цикл → все сообщения (ответы + уведомления).
    fn run(server: &Arc<AcpServer>, input: &str) -> Vec<Value> {
        let out = Shared(Arc::new(Mutex::new(Vec::new())));
        Arc::clone(server)
            .serve(Cursor::new(input.as_bytes().to_vec()), out.clone())
            .expect("stdio-цикл");
        let text = String::from_utf8(lock(&out.0).clone()).expect("utf-8");
        text.lines()
            .map(|line| serde_json::from_str(line).expect("сообщение — JSON"))
            .collect()
    }

    fn init_line(id: u64) -> String {
        format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"initialize\",\"params\":{{\"protocolVersion\":\"1\",\"clientCapabilities\":{{}},\"clientInfo\":{{\"name\":\"test\",\"version\":\"1\"}}}}}}\n"
        )
    }

    fn new_session_line(id: u64, cwd: &str) -> String {
        format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"session/new\",\"params\":{{\"cwd\":\"{cwd}\",\"mcpServers\":[]}}}}\n"
        )
    }

    fn reply(messages: &[Value], id: u64) -> &Value {
        messages
            .iter()
            .find(|msg| msg.get("id").and_then(Value::as_u64) == Some(id))
            .unwrap_or_else(|| panic!("нет ответа на id {id}: {messages:?}"))
    }

    fn notifications<'a>(messages: &'a [Value], kind: &str) -> Vec<&'a Value> {
        messages
            .iter()
            .filter(|msg| {
                msg.get("method").and_then(Value::as_str) == Some("session/update")
                    && msg["params"]["update"]["sessionUpdate"].as_str() == Some(kind)
            })
            .collect()
    }

    #[test]
    fn initialize_answers_v1_capabilities() {
        let env = Env::new("init");
        let messages = run(&env.server(), &init_line(1));
        let result = &reply(&messages, 1)["result"];
        assert_eq!(result["protocolVersion"], PROTOCOL_VERSION);
        assert_eq!(result["agentInfo"]["name"], AGENT_NAME);
        assert_eq!(result["authMethods"], json!([]), "авторизации нет");
        assert_eq!(result["agentCapabilities"]["loadSession"], false);
        assert_eq!(
            result["agentCapabilities"]["mcpCapabilities"],
            json!({ "http": false, "sse": false }),
            "fs/terminal/mcp не advertise"
        );
    }

    #[test]
    fn requests_before_initialize_and_unknown_method_and_parse_error() {
        let env = Env::new("gate");
        let cwd = env.cwd();
        let messages = run(
            &env.server(),
            &format!(
                "{}{}{}{}",
                new_session_line(1, &cwd),
                init_line(2),
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session/plus\"}\n",
                "не json\n",
            ),
        );
        assert_eq!(
            reply(&messages, 1)["error"]["code"],
            -32600,
            "до initialize → -32600"
        );
        assert!(
            reply(&messages, 2)["result"].is_object(),
            "initialize прошёл"
        );
        assert_eq!(reply(&messages, 3)["error"]["code"], -32601);
        let parse = messages
            .iter()
            .find(|msg| msg.get("id").is_some_and(Value::is_null))
            .expect("ответ на parse error");
        assert_eq!(parse["error"]["code"], -32700);
        // Батч запрещён: массив — не запрос.
        let batch = run(
            &env.server(),
            "[{\"jsonrpc\":\"2.0\",\"id\":9,\"method\":\"ping\"}]\n",
        );
        assert_eq!(batch[0]["error"]["code"], -32600);
    }

    #[test]
    fn session_new_validates_cwd_and_mcp_servers() {
        let env = Env::new("session");
        let cwd = env.cwd();
        let outside = std::env::temp_dir().to_string_lossy().replace('\\', "/");
        let with_mcp = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"session/new\",\"params\":{{\"cwd\":\"{cwd}\",\"mcpServers\":[{{\"name\":\"x\",\"command\":\"cmd\"}}]}}}}\n"
        );
        let input = [
            init_line(1),
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session/new\",\"params\":{}}\n".to_string(),
            new_session_line(3, &outside),
            with_mcp,
        ]
        .concat();
        let messages = run(&env.server(), &input);
        assert_eq!(
            reply(&messages, 2)["error"]["code"],
            -32602,
            "cwd обязателен"
        );
        assert_eq!(
            reply(&messages, 3)["error"]["code"],
            -32602,
            "cwd вне песочницы"
        );
        assert!(
            reply(&messages, 3)["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("вне песочницы")),
            "{:?}",
            reply(&messages, 3)["error"]
        );
        assert_eq!(
            reply(&messages, 4)["error"]["code"],
            -32602,
            "mcpServers — поверхность атаки"
        );
        let ok = run(
            &env.server(),
            &format!("{}{}", init_line(1), new_session_line(2, &cwd)),
        );
        let session_id = reply(&ok, 2)["result"]["sessionId"]
            .as_str()
            .unwrap_or_else(|| panic!("session/new: {:?} cwd={cwd}", reply(&ok, 2)))
            .to_string();
        assert!(session_id.starts_with("acp-"), "{session_id}");
    }

    #[test]
    fn prompt_queues_job_and_ends_turn() {
        let env = Env::new("prompt");
        let cwd = env.cwd();
        let messages = run(
            &env.server(),
            &[
                init_line(1),
                new_session_line(2, &cwd),
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session/prompt\",\"params\":{\"sessionId\":\"acp-000001\",\"prompt\":[{\"type\":\"text\",\"text\":\"нормальный текст задачи\"}],\"_meta\":{\"raw\":true}}}\n".to_string(),
            ]
            .concat(),
        );
        assert_eq!(
            reply(&messages, 3)["result"]["stopReason"],
            "end_turn",
            "ответ: {:?}",
            reply(&messages, 3)
        );
        let chunks = notifications(&messages, "agent_message_chunk");
        assert_eq!(chunks.len(), 1, "один чанк с id задачи");
        let text = chunks[0]["params"]["update"]["content"]["text"]
            .as_str()
            .expect("текст");
        assert!(text.contains("В очереди: id "), "{text}");
        let id = text
            .trim_start_matches("В очереди: id ")
            .split(',')
            .next()
            .expect("id")
            .to_string();
        assert_eq!(id.len(), 8, "id задачи — 8 hex");

        let items = env.items();
        assert_eq!(items.len(), 1, "задача на диске");
        assert_eq!(items[0]["id"], id);
        assert_eq!(items[0]["payload"]["enqueue"], true, "только в очередь");
        assert_eq!(items[0]["payload"]["mode"], "raw");
        assert_eq!(items[0]["status"], "waiting", "ждёт ▶ владельца");
        let tool_calls = notifications(&messages, "tool_call");
        assert_eq!(tool_calls.len(), 1);
        assert_eq!(tool_calls[0]["params"]["update"]["toolCallId"], id);
    }

    #[test]
    fn prompt_refusal_is_a_stop_reason_not_an_error() {
        let env = Env::new("refusal");
        let cwd = env.cwd();
        let messages = run(
            &env.server(),
            &[
                init_line(1),
                format!(
                    "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session/new\",\"params\":{{\"cwd\":\"{cwd}\",\"mcpServers\":[],\"_meta\":{{\"recipe\":\"gone-recipe\"}}}}}}\n"
                ),
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session/prompt\",\"params\":{\"sessionId\":\"acp-000001\",\"prompt\":[{\"type\":\"text\",\"text\":\"нормальный текст задачи\"}]}}\n".to_string(),
            ]
            .concat(),
        );
        assert_eq!(reply(&messages, 3)["result"]["stopReason"], "refusal");
        assert!(reply(&messages, 3).get("error").is_none(), "не ошибка RPC");
        let chunks = notifications(&messages, "agent_message_chunk");
        assert_eq!(chunks.len(), 1, "текст отказа клиенту");
        assert!(env.items().is_empty(), "отказ до постановки в очередь");
    }

    #[test]
    fn resource_link_outside_sandbox_is_refused() {
        let env = Env::new("link");
        let cwd = env.cwd();
        let messages = run(
            &env.server(),
            &format!(
                "{}{}{}",
                init_line(1),
                new_session_line(2, &cwd),
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session/prompt\",\"params\":{\"sessionId\":\"acp-000001\",\"prompt\":[{\"type\":\"text\",\"text\":\"нормальный текст задачи\"},{\"type\":\"resource_link\",\"uri\":\"file:///C:/Windows/win.ini\"}]}}\n",
            ),
        );
        assert_eq!(reply(&messages, 3)["error"]["code"], -32602);
        assert!(env.items().is_empty());
    }

    #[test]
    fn cancel_notification_cancels_session_job() {
        let env = Env::new("cancel");
        let cwd = env.cwd();
        let server = env.server();
        let messages = run(
            &server,
            &format!(
                "{}{}{}",
                init_line(1),
                new_session_line(2, &cwd),
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session/prompt\",\"params\":{\"sessionId\":\"acp-000001\",\"prompt\":[{\"type\":\"text\",\"text\":\"нормальный текст задачи\"}]}}\n",
            ),
        );
        assert_eq!(reply(&messages, 3)["result"]["stopReason"], "end_turn");
        assert_eq!(env.items()[0]["status"], "waiting");
        // `session/cancel` — уведомление без id: ответа нет, задача снимается на демоне.
        let after = run(
            &server,
            "{\"jsonrpc\":\"2.0\",\"method\":\"session/cancel\",\"params\":{\"sessionId\":\"acp-000001\"}}\n",
        );
        assert!(after.is_empty(), "уведомление ответа не ждёт");
        assert_eq!(env.items()[0]["status"], "cancelled", "отмена на диске");
    }

    #[test]
    fn cancelled_flag_closes_next_turn_as_cancelled() {
        let env = Env::new("flag");
        let cwd = env.cwd();
        let server = env.server();
        let messages = run(
            &server,
            &format!("{}{}", init_line(1), new_session_line(2, &cwd)),
        );
        assert_eq!(reply(&messages, 2)["result"]["sessionId"], "acp-000001");
        // Отмена до хода (клиент нажал «стоп» между запросами): ход не ставит задачу.
        server.notification(&json!({
            "jsonrpc": "2.0",
            "method": "session/cancel",
            "params": { "sessionId": "acp-000001" },
        }));
        let turn = run(
            &server,
            "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"session/prompt\",\"params\":{\"sessionId\":\"acp-000001\",\"prompt\":[{\"type\":\"text\",\"text\":\"нормальный текст задачи\"}]}}\n",
        );
        assert_eq!(
            reply(&turn, 4)["result"]["stopReason"],
            "cancelled",
            "не ошибка"
        );
        assert!(env.items().is_empty(), "отменённый ход задачу не ставит");
    }
}
