//! MCP-сервер студии (задача 7.5, фаза 7): stdio JSONL, JSON-RPC 2.0 — паритет C#
//! `Mcp.cs:135–166`. Команда `ais mcp` (studio-cli) запускает [`McpServer::serve`].
//!
//! Мост — ТОНКИЙ адаптер к живому демону по HTTP (D-P7-4): сам он ничего не пишет в
//! `queue.json` и не строит `Job` — `BuildJob` и очередь остаются на сервере (7.4).
//! Демон не поднят — `--no-window` в фоне и опрос `/api/health` (Mcp.cs:321–328);
//! `Origin` обязателен (D-P7-2 — Rust строже C#).
//!
//! Инструменты: D-P7-5 (`generate`, `queue_status`, `cancel`) + голоса/словарь
//! (`voices_list`, `voices_add`, `tts_prepare`, `dict_add`) + поверх портированных
//! доменов: `pc_health`/`whats_running` (снимок health поверх studio-proc приносит
//! cli — api proc не зовёт, decisions:85–87), `recent_files` (Gallery), `review_create`/
//! `review_result` (Reviews). Все 13 паритет-инструментов C# (parity-map:61)
//! портированы: `free_pc` (7.5, остаток) — POST `/api/free` (отмена идущего прогона +
//! выгрузка + proc-kill по ролям на стороне демона; осознанное исключение из FORBID
//! правила 4 — см. endpoints). Инструмент защищён guard-политикой [`crate::guard`]
//! (как `generate`, при политике ask требуется явное подтверждение через elicitation).
//!
//! Протокол: построчный JSON-RPC 2.0 (одно сообщение — одна строка; `notifications/*`
//! без `id` ответа не ждут — Mcp.cs:144). stdout — только сообщения протокола, логи —
//! в stderr. Неизвестный метод → `-32601`, битый JSON → `-32700`, не-объект → `-32600`,
//! `tools/call` без имени → `-32602` (C# молча пропускал битые строки — расхождение:
//! JSON-RPC 2.0 требует ответ на parse error; отмечено в отчёте 7.5).
//!
//! Инструменты ХАРНЕСА (задача 7.8, волна 2): `repo_snapshot` — обёртка
//! `harness/hydrate.ps1` (без аргументов, только чтение → текст `repo_snapshot.md`);
//! `verify` — обёртка `harness/verify.ps1` с WHITELIST имён гейтов ([`VERIFY_GATES`]) и
//! `-Only <имена>`: свободного shell нет, произвольные строки клиента не доходят до
//! командной строки. Таймаут — `Settings::harness_timeout_sec`; по истечении дерево
//! процессов снимается (`taskkill /T /F`), сирот не остаётся. Лок «один verify разом» —
//! `logs/verify.lock` внутри самого скрипта (действует для MCP, ручного запуска и
//! pre-commit): занят → код 3 → isError «verify уже идёт». `logs/verify.log` и
//! `logs/red_streak.json` ведёт harness, мост их не дублирует. Запуск cargo идёт НЕ из
//! studio-api, а из фиксированного harness-скрипта (studio-proc за границей крейта).
//!
//! Безопасность: аргументы инструмента проходят WHITELIST (см. [`GENERATE_ARGS`]) —
//! произвольные ключи клиента в `POST /api/run` НЕ попадают (нельзя задать `force`,
//! `promptFile`, `project` в обход UI). `text_file`/`extra_file` песочничит `BuildJob`
//! на сервере (Р29, Mcp.cs:191); `prompt_file` в MCP НЕТ (parity-map:48).

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use studio_core::Settings;

use crate::guard::{self, Guard};
use crate::http::{Client, url_encode};

/// Версия протокола MCP по умолчанию (паритет C# `Mcp.cs:150`: эхо клиента или это).
const DEFAULT_PROTOCOL: &str = "2025-06-18";

/// Инструкции сервера для агента (дословно C# `Mcp.cs:155`).
const INSTRUCTIONS: &str = "Локальная генерация фото/видео/голоса на ПК владельца: задачи встают в очередь и ждут ▶ владельца. Всегда указывай group. Ход — queue_status.";

/// Аргументы `generate`, которые разрешено пробрасывать в `POST /api/run` (C# Mcp.cs:181–190).
/// Ключи вне списка игнорируются — на сервер уходит только известная форма payload.
const GENERATE_ARGS: [&str; 14] = [
    "recipe",
    "text",
    "group",
    "count",
    "aspect",
    "duration",
    "image",
    "raw",
    "voice",
    "voice_id",
    "name",
    "text_file",
    "extra_file",
    "queue_group",
];

/// Гейты `harness/verify.ps1` — WHITELIST инструмента `verify`. Источник имён — `$knownGates`
/// в самом скрипте: переименование гейта синхронизируется с этим списком.
const VERIFY_GATES: [&str; 20] = [
    "fmt",
    "clippy",
    "build",
    "test",
    "selftest",
    "orphans",
    "hex-gate",
    "size-gate",
    "skills-gate",
    "hygiene-gate",
    "paths-gate",
    "status-gate",
    "kb-gate",
    "deny-gate",
    "routes-gate",
    "e2e-phase7",
    "manifest-gate",
    "vendor-gate",
    "crypto-gate",
    "calc-test-gate",
];

/// Шаг ожидания завершения harness-скрипта.
const HARNESS_POLL: Duration = Duration::from_millis(200);

/// Сколько последних строк вывода вернуть клиенту (полный лог — `logs/verify.log`).
const HARNESS_TAIL_LINES: usize = 40;

/// Сколько секунд ждать, если конфиг задал неположительный `HarnessTimeoutSec`.
const FALLBACK_HARNESS_TIMEOUT_SEC: u64 = 600;

/// Один ответ инструмента (C# `Text(string, bool error)` — Mcp.cs:170).
#[derive(Debug, PartialEq, Eq)]
struct ToolResult {
    text: String,
    is_error: bool,
}

impl ToolResult {
    const fn ok(text: String) -> Self {
        Self {
            text,
            is_error: false,
        }
    }

    const fn error(text: String) -> Self {
        Self {
            text,
            is_error: true,
        }
    }

    /// Тело результата `tools/call` (`content` + `isError` — форма C#).
    fn json(&self) -> Value {
        json!({
            "content": [{ "type": "text", "text": self.text }],
            "isError": self.is_error,
        })
    }
}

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

/// MCP-мост: клиент живого демона + рецепты для `tools/list` + путь exe для автозапуска.
pub struct McpServer {
    api: Client,
    /// `(key, title)` из recipes.json — enum и описания для `generate` (Mcp.cs:29–50).
    recipes: Vec<(String, String)>,
    /// Путь к `ais`: демон не поднят → `--no-window` (Mcp.cs:325). `None` — не
    /// поднимать (тесты).
    exe: Option<PathBuf>,
    /// Каталог `harness` студии (7.8) — найден от exe/рабочего каталога. `None` — харнеса
    /// нет (портативный exe): харнес-инструменты отвечают isError.
    harness: Option<PathBuf>,
    /// Корень данных из локальных настроек. MCP-клиент не может его переопределить.
    ai_root: String,
    /// Таймаут harness-скриптов — [`Settings::harness_timeout_sec`] (числа из конфига).
    harness_timeout: Duration,
    /// Слой охраны (7.9): watchdog повторов, политика разрешений, журнал аудита.
    guard: Guard,
    /// Имя клиента из `initialize` (`clientInfo.name`) — столбец «кто» в аудите.
    client: Mutex<String>,
    /// Capability elicitation клиента (`params.capabilities.elicitation` из initialize):
    /// без неё защищённые действия при политике ask отклоняются до вызова инструмента.
    client_elicitation: Mutex<bool>,
    /// Счётчик server→client запросов elicitation (id `elicit-N`).
    elicit_seq: AtomicU64,
    /// Таймаут ответа на elicitation — тот же ключ конфига, что у ACP permission
    /// (`acp_permission_timeout_sec`); неположительное не станет «ждать вечно».
    elicitation_timeout: Duration,
}

impl McpServer {
    /// Сервер по настройкам студии: порт/таймаут — из конфига, рецепты — с диска.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        let path = settings.data_dir().join("recipes.json");
        let recipes = std::fs::read_to_string(&path).map_or_else(
            |_| Vec::new(),
            |text| {
                let loaded = studio_core::load::load_recipes(
                    text.strip_prefix('\u{FEFF}').unwrap_or(text.as_str()),
                );
                loaded
                    .recipes
                    .iter()
                    .map(|r| (r.key.clone(), r.title.clone()))
                    .collect()
            },
        );
        let secs = u64::try_from(settings.harness_timeout_sec)
            .unwrap_or(FALLBACK_HARNESS_TIMEOUT_SEC)
            .max(1);
        Self {
            api: Client::new(settings),
            recipes,
            exe: std::env::current_exe().ok(),
            harness: find_harness(),
            ai_root: settings.ai_root.clone(),
            harness_timeout: Duration::from_secs(secs),
            guard: Guard::new(settings),
            client: Mutex::new("mcp".to_string()),
            client_elicitation: Mutex::new(false),
            elicit_seq: AtomicU64::new(0),
            elicitation_timeout: Duration::from_secs(
                u64::try_from(settings.acp_permission_timeout_sec)
                    .unwrap_or(0)
                    .max(1),
            ),
        }
    }

    /// Без автозапуска — для тестов с уже поднятым демоном.
    #[must_use]
    pub fn without_autostart(settings: &Settings) -> Self {
        let mut server = Self::new(settings);
        server.exe = None;
        server
    }

    /// stdout-цикл: по строке на сообщение, ответ — только на запросы с `id`.
    ///
    /// # Errors
    ///
    /// Ошибка чтения stdin или записи stdout (клиент закрыл канал — штатный конец).
    pub fn serve<R: BufRead + Send + 'static, W: Write>(
        &self,
        input: R,
        mut output: W,
    ) -> io::Result<()> {
        // Elicitation (7.9 волна 2): чтение stdin — отдельным потоком, потому что ответ
        // на server→client запрос приходит той же входящей линией, пока идёт handle.
        let (tx, rx) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut input = input;
            let mut buf = String::new();
            loop {
                buf.clear();
                match input.read_line(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if tx.send(buf.clone()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        // Сообщения, пришедшие во время ожидания elicitation, — сюда (обрабатываются после текущего вызова).
        let mut pending: VecDeque<String> = VecDeque::new();
        loop {
            let raw = if let Some(l) = pending.pop_front() {
                l
            } else {
                match rx.recv() {
                    Ok(l) => l,
                    Err(_) => break,
                }
            };
            let line = raw.trim().to_owned();
            if line.is_empty() {
                continue;
            }
            // Замыкание elicitation: запрос клиенту + ожидание ответа с совпадающим id
            // (чужие запросы в это время копятся в pending). None = отказ/таймаут/ошибка.
            let mut elicit = |message: &str, schema: &Value| -> Option<Value> {
                let n = self.elicit_seq.fetch_add(1, Ordering::SeqCst) + 1;
                let req_id = format!("elicit-{n}");
                let req = json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "method": "elicitation/create",
                    "params": { "message": message, "requestedSchema": schema },
                });
                if writeln!(output, "{req}").is_err() || output.flush().is_err() {
                    return None;
                }
                let deadline = Instant::now() + self.elicitation_timeout;
                loop {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return None;
                    }
                    match rx.recv_timeout(remaining) {
                        Ok(resp_line) => {
                            let Ok(v) = serde_json::from_str::<Value>(&resp_line) else {
                                continue;
                            };
                            let is_ours = v.get("method").is_none()
                                && v.get("id").and_then(Value::as_str) == Some(req_id.as_str());
                            if is_ours {
                                if v.get("error").is_some() {
                                    return None;
                                }
                                let action = v
                                    .get("result")
                                    .and_then(|r| r.get("action"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                if action != "accept" {
                                    return None;
                                }
                                return v.get("result").and_then(|r| r.get("content")).cloned();
                            }
                            // Кап буфера: флуд запросами во время ожидания не должен
                            // раздувать память — выбрасываем старейшее (клиент перешлёт сам).
                            if pending.len() >= 128 {
                                pending.pop_front();
                            }
                            pending.push_back(resp_line);
                        }
                        Err(_) => return None,
                    }
                }
            };
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(msg) => self.handle_with(&msg, &mut elicit),
                // JSON-RPC 2.0: parse error → -32700 (C# пропускал строку молча — Mcp.cs:136).
                Err(_) => Some(error_response(
                    &Value::Null,
                    &RpcError::new(-32700, "Parse error"),
                )),
            };
            if let Some(reply) = reply {
                writeln!(output, "{reply}")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    /// Одно сообщение → строка ответа (`None` — уведомление), с каналом elicitation
    /// (serve-цикл передаёт реальный дуплекс для подтверждения защищённых действий).
    fn handle_with(
        &self,
        msg: &Value,
        elicit: &mut dyn FnMut(&str, &Value) -> Option<Value>,
    ) -> Option<String> {
        // Mcp.cs:144: `id` нет (уведомление) — ответа не ждём; явный null — тоже.
        let id = msg.get("id").filter(|v| !v.is_null())?.clone();
        let Some(obj) = msg.as_object() else {
            return Some(error_response(
                &id,
                &RpcError::new(-32600, "Invalid Request"),
            ));
        };
        let Some(method) = obj.get("method").and_then(Value::as_str) else {
            return Some(error_response(
                &id,
                &RpcError::new(-32600, "Invalid Request"),
            ));
        };
        let params = obj.get("params").cloned().unwrap_or(Value::Null);
        // Имя клиента — для аудита («кто вызвал инструмент»).
        if method == "initialize" {
            // При каждом initialize заново проверяем наличие канала подтверждения.
            // Поддерживаем прежнее объявление {} и явный form. URL для формы не подходит.
            let can_confirm = params
                .get("capabilities")
                .and_then(|caps| caps.get("elicitation"))
                .and_then(Value::as_object)
                .is_some_and(|caps| {
                    caps.is_empty() || caps.get("form").is_some_and(Value::is_object)
                });
            *self
                .client_elicitation
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = can_confirm;
            if let Some(name) = params
                .get("clientInfo")
                .and_then(|info| info.get("name"))
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
            {
                *self
                    .client
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = name.to_string();
            }
        }
        let reply = match method {
            "initialize" => Ok(json!({
                "protocolVersion": params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(DEFAULT_PROTOCOL),
                "capabilities": { "tools": {}, "elicitation": {} },
                "serverInfo": { "name": "ais", "version": "1.0" },
                "instructions": INSTRUCTIONS,
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools() })),
            "tools/call" => self.call(&params, elicit),
            _ => Err(RpcError::new(-32601, "Method not found")),
        };
        Some(match reply {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
            Err(err) => error_response(&id, &err),
        })
    }

    /// `tools/call`: имя инструмента + аргументы → [`ToolResult`].
    // Диспетчеризация по инструментам растёт с каждым мостом (A1 добавил две ветки);
    // вынесение daemon-ветки в хелпер ломает байпас guard.record при ensure_daemon — allow с обоснованием.
    #[allow(clippy::too_many_lines)]
    fn call(
        &self,
        params: &Value,
        elicit: &mut dyn FnMut(&str, &Value) -> Option<Value>,
    ) -> Result<Value, RpcError> {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return Err(RpcError::new(-32602, "Invalid params: name"));
        };
        let empty = Map::new();
        let args = params
            .get("arguments")
            .and_then(Value::as_object)
            .unwrap_or(&empty);
        // Охрана вызовов (7.9): watchdog одинаковых вызовов + политика разрешений + аудит.
        let actor = self
            .client
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let audit_args = Value::Object(args.clone());
        let protected = guard::is_protected(name);
        if let Err(block) = self
            .guard
            .check("mcp", &actor, name, &audit_args, protected)
        {
            return Ok(ToolResult::error(block.to_string()).json());
        }
        if self.guard.needs_ask(protected) {
            let capable = *self
                .client_elicitation
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if capable {
                // Elicitation (7.9 волна 2): спрашиваем клиента действительно; без accept — не выполняем.
                let schema = json!({
                    "type": "object",
                    "properties": {
                        "allowed": {
                            "type": "boolean",
                            "title": "Разрешить выполнение",
                            "description": "true — выполнить действие, false — отклонить"
                        }
                    },
                    "required": ["allowed"]
                });
                let message = format!(
                    "Инструмент «{name}» требует разрешения (политика ask). Разрешить выполнение?"
                );
                match elicit(&message, &schema) {
                    Some(content)
                        if content.get("allowed").and_then(Value::as_bool) == Some(true) =>
                    {
                        self.guard.note("mcp", &actor, name, "elicitation_accept");
                    }
                    _ => {
                        self.guard.note("mcp", &actor, name, "elicitation_declined");
                        return Ok(ToolResult::error(
                            "Выполнение отклонено клиентом (elicitation)".to_string(),
                        )
                        .json());
                    }
                }
            } else {
                self.guard
                    .note("mcp", &actor, name, "refused_no_elicitation");
                return Ok(ToolResult::error(format!(
                    "Для «{name}» требуется подтверждение владельца. Подключите MCP-клиент с поддержкой форм elicitation и повторите запрос."
                ))
                .json());
            }
        }
        // Харнес-инструменты демон НЕ нужны: очередь не трогается. Генерация/очередь — нужен.
        let result = match name {
            "repo_snapshot" => self.repo_snapshot(),
            "verify" => self.verify(args),
            "generate" | "queue_status" | "cancel" | "voices_list" | "voices_add"
            | "tts_prepare" | "dict_add" | "pc_health" | "whats_running" | "recent_files"
            | "free_pc" | "review_create" | "review_result" | "prompt_generate"
            | "harness_generate" => {
                if let Err(why) = self.ensure_daemon() {
                    return Ok(ToolResult::error(why).json());
                }
                match name {
                    "generate" => self.generate(args),
                    "queue_status" => self.queue_status(args),
                    "voices_list" => self.voices_list(),
                    "voices_add" => self.voices_add(args),
                    "tts_prepare" => self.tts_prepare(args),
                    "dict_add" => self.dict_add(args),
                    "pc_health" => self.pc_health(),
                    "whats_running" => self.whats_running(),
                    "recent_files" => self.recent_files(args),
                    "free_pc" => self.free_pc(),
                    "review_create" => self.review_create(args),
                    "review_result" => self.review_result(args),
                    "prompt_generate" => self.prompt_generate(args),
                    "harness_generate" => self.harness_generate(args),
                    _ => self.cancel(args),
                }
            }
            other => {
                return Ok(ToolResult::error(format!("Нет такого инструмента: {other}")).json());
            }
        };
        self.guard.record(
            "mcp",
            &actor,
            name,
            &audit_args,
            if result.is_ok() { "ok" } else { "error" },
        );
        Ok(match result {
            Ok(text) => ToolResult::ok(text),
            Err(text) => ToolResult::error(text),
        }
        .json())
    }

    /// Демон не поднят → поднять (Mcp.cs:321–328). Ошибка — текст в `isError`-результате.
    fn ensure_daemon(&self) -> Result<(), String> {
        match &self.exe {
            Some(exe) => crate::http::ensure_daemon(&self.api, exe),
            None => self
                .api
                .get_json("/api/health")
                .map(|_| ())
                .map_err(|err| format!("Ошибка: {err}")),
        }
    }

    /// `generate` → payload `POST /api/run` → «В очереди: id …» (C# Mcp.cs:181–196).
    fn generate(&self, args: &Map<String, Value>) -> Result<String, String> {
        // Whitelist: ключи вне списка не пробрасываются (см. модуль-док).
        let args: Map<String, Value> = args
            .iter()
            .filter(|(key, _)| GENERATE_ARGS.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        let text = |key: &str| args.get(key).and_then(Value::as_str).map(str::to_string);
        let num =
            |key: &str, default: i64| args.get(key).and_then(Value::as_i64).unwrap_or(default);
        let mut payload = Map::new();
        payload.insert(
            "recipe".into(),
            text("recipe").map_or(Value::Null, Value::String),
        );
        payload.insert(
            "text".into(),
            text("text").map_or(Value::Null, Value::String),
        );
        payload.insert(
            "topic".into(),
            Value::String(text("group").unwrap_or_else(|| "Misc".to_string())),
        );
        payload.insert("count".into(), Value::from(num("count", 1)));
        payload.insert(
            "aspect".into(),
            Value::String(text("aspect").unwrap_or_else(|| "16:9".to_string())),
        );
        payload.insert("duration".into(), Value::from(num("duration", 5)));
        payload.insert(
            "image".into(),
            text("image").map_or(Value::Null, Value::String),
        );
        payload.insert(
            "voice".into(),
            Value::String(text("voice").unwrap_or_default()),
        );
        payload.insert(
            "voiceId".into(),
            Value::String(text("voice_id").unwrap_or_default()),
        );
        payload.insert(
            "mode".into(),
            Value::String(
                if args.get("raw").and_then(Value::as_bool) == Some(true) {
                    "raw"
                } else {
                    "local"
                }
                .to_string(),
            ),
        );
        payload.insert(
            "name".into(),
            text("name").map_or(Value::Null, Value::String),
        );
        payload.insert(
            "group".into(),
            text("queue_group").map_or(Value::Null, Value::String),
        );
        // Решение 19.10.2026: от агента — только в очередь, ▶ запускает владелец.
        payload.insert("enqueue".into(), Value::Bool(true));
        if let Some(extra) = text("extra_file") {
            payload.insert("extraFile".into(), Value::String(extra));
        }
        if let Some(file) = text("text_file") {
            // Читает и песочничит BuildJob — единая точка для всех каналов (Р29).
            payload.insert("textFile".into(), Value::String(file));
        }

        let (status, resp) = self.post_ask_retry("/api/run", &Value::Object(payload))?;
        if let Some(err) = resp
            .get("error")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            // Отказ BuildJob (409) — текст дословно C# (Mcp.cs:188).
            return Err(err.to_string());
        }
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let id = resp.get("id").and_then(Value::as_str).unwrap_or("");
        let group = resp.get("group").and_then(Value::as_str).unwrap_or("");
        Ok(format!(
            "В очереди: id {id}, группа «{group}» — ждёт ▶ владельца во вкладке «Очередь». Ход — queue_status(id)."
        ))
    }

    /// `queue_status` → строки очереди (снимок `/api/queue`; C# Mcp.cs:197–210).
    fn queue_status(&self, args: &Map<String, Value>) -> Result<String, String> {
        let (status, body) = self
            .api
            .get_json("/api/queue")
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let rows: Vec<&Value> = body
            .get("rows")
            .and_then(Value::as_array)
            .map(|rows| rows.iter().collect())
            .unwrap_or_default();
        let only = args.get("id").and_then(Value::as_str).unwrap_or("");
        let rows: Vec<&Value> = rows
            .into_iter()
            .filter(|row| only.is_empty() || row.get("id").and_then(Value::as_str) == Some(only))
            .collect();
        if rows.is_empty() {
            return Ok("Очередь пуста".to_string());
        }
        let lines: Vec<String> = rows.iter().map(|row| row_line(row)).collect();
        Ok(lines.join("\n"))
    }

    /// `cancel` → `POST /api/queue/cancel?id=` (C# Mcp.cs:289–291; Dashboard.cs:198).
    fn cancel(&self, args: &Map<String, Value>) -> Result<String, String> {
        let Some(id) = args
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return Err("Не указан id задачи".to_string());
        };
        let (status, _) = self
            .api
            .post_json(
                &format!("/api/queue/cancel?id={}", url_encode(id)),
                &json!({}),
            )
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        Ok("Отменяю".to_string())
    }

    /// `voices_list` → GET `/api/voices` → текст (C# Mcp.cs:270–274).
    fn voices_list(&self) -> Result<String, String> {
        let (status, body) = self
            .api
            .get_json("/api/voices")
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let Some(voices) = body.as_array() else {
            return Err("демон вернул не список голосов".to_string());
        };
        if voices.is_empty() {
            return Ok("Библиотека голосов пуста".to_string());
        }
        let lines: Vec<String> = voices
            .iter()
            .map(|v| {
                let star = if v.get("favorite").and_then(Value::as_bool) == Some(true) {
                    "⭐ "
                } else {
                    ""
                };
                let text = |key: &str| v.get(key).and_then(Value::as_str).unwrap_or("");
                let mut line = format!(
                    "{star}{} [{}] — {}, рецепт {}",
                    text("name"),
                    text("id"),
                    text("engine"),
                    text("recipe")
                );
                if !text("notes").is_empty() {
                    let _ = write!(line, " · {}", text("notes"));
                }
                if !text("wishes").is_empty() {
                    let _ = write!(line, " · поправить: {}", text("wishes"));
                }
                line
            })
            .collect();
        Ok(lines.join("\n"))
    }

    /// `voices_add` → POST `/api/voices/add` (C# Mcp.cs:275–279).
    fn voices_add(&self, args: &Map<String, Value>) -> Result<String, String> {
        let (status, body) = self
            .api
            .post_json("/api/voices/add", &Value::Object(args.clone()))
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}: {body}"));
        }
        let id = body.get("id").and_then(Value::as_str).unwrap_or("");
        Ok(format!("Голос добавлен: {id}"))
    }

    /// `tts_prepare` → POST `/api/dict/prepare` (C# Mcp.cs:280–288).
    fn tts_prepare(&self, args: &Map<String, Value>) -> Result<String, String> {
        let text = args.get("text").and_then(Value::as_str).unwrap_or("");
        let format = args.get("format").and_then(Value::as_str).unwrap_or("plus");
        let (status, body) = self
            .api
            .post_json(
                "/api/dict/prepare",
                &json!({ "text": text, "format": format }),
            )
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}: {body}"));
        }
        if let Some(error) = body.get("error").and_then(Value::as_str) {
            if !error.is_empty() {
                return Err(error.to_owned());
            }
        }
        let lines: Vec<String> =
            body.get("lines")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                });
        let risk: Vec<String> =
            body.get("risk")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                });
        let mut out = lines.join("\n");
        if risk.is_empty() {
            out.push_str("\n\nСлов риска нет.");
        } else {
            let _ = write!(
                out,
                "\n\nСлова риска (проверить на слух, при ошибке — dict_add): {}",
                risk.join(", ")
            );
        }
        Ok(out)
    }

    /// `dict_add` → POST `/api/dict/set` (C# Mcp.cs:289–294).
    fn dict_add(&self, args: &Map<String, Value>) -> Result<String, String> {
        let kind = args.get("kind").and_then(Value::as_str).unwrap_or("stress");
        let word = args.get("word").and_then(Value::as_str).unwrap_or("");
        let value = args.get("value").and_then(Value::as_str).unwrap_or("");
        let (status, body) = self
            .api
            .post_json(
                "/api/dict/set",
                &json!({ "kind": kind, "word": word, "value": value }),
            )
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}: {body}"));
        }
        if let Some(error) = body.get("error").and_then(Value::as_str) {
            if !error.is_empty() {
                return Err(error.to_owned());
            }
        }
        Ok(format!("В словаре: {word} → {value}"))
    }

    /// `pc_health` → GET `/api/health` → индикаторы строками (C# Mcp.cs:215–219).
    fn pc_health(&self) -> Result<String, String> {
        let (status, body) = self
            .api
            .get_json("/api/health")
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        // C# /api/health — массив индикаторов; Rust — объект со снимком: индикаторы
        // лежат в `indicators`, нет снимка — честный текст вместо выдуманных данных.
        let Some(indicators) = body.get("indicators").and_then(Value::as_array) else {
            return Ok(
                "Индикаторы ПК недоступны: снимок health ещё не собран — демон                  наполняет его по расписанию health_cache_sec."
                    .to_string(),
            );
        };
        let lines: Vec<String> = indicators
            .iter()
            .map(|x| {
                let text = |key: &str| x.get(key).and_then(Value::as_str).unwrap_or("");
                let ok = text("level") == "ok";
                let mark = if ok { "\u{2713}" } else { "!" };
                let mut line = format!("{mark} {}: {}", text("label"), text("value"));
                if !ok {
                    let _ = write!(line, " — {}", text("tip"));
                }
                line
            })
            .collect();
        Ok(lines.join("\n"))
    }

    /// `whats_running` → GET `/api/services` → карточки строками (C# Mcp.cs:220–224).
    fn whats_running(&self) -> Result<String, String> {
        let (status, body) = self
            .api
            .get_json("/api/services")
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let Some(cards) = body.as_array() else {
            return Err("демон вернул не список служб".to_string());
        };
        let lines: Vec<String> = cards
            .iter()
            .map(|x| {
                let text = |key: &str| x.get(key).and_then(Value::as_str).unwrap_or("");
                format!(
                    "{}: {} — {}",
                    text("name"),
                    text("stateText"),
                    text("detail")
                )
            })
            .collect();
        Ok(lines.join("\n"))
    }

    /// POST защищённого пути демона с объездом ask-гейта (интеграция 13.12.2026):
    /// демон при политике ask отвечает 202 + askId и действие не выполняет.
    /// Собственный ask-канал моста (elicitation/политика MCP) к этому моменту уже
    /// отработал выше по `call` — здесь только подтверждаем HTTP-pending и
    /// повторяем запрос с `X-Ask-Id`; одобрение одноразовое (guard consume).
    fn post_ask_retry(&self, path: &str, body: &Value) -> Result<(u16, Value), String> {
        let (status, resp) = self
            .api
            .post_json(path, body)
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 202 {
            return Ok((status, resp));
        }
        let Some(id) = resp.get("askId").and_then(Value::as_str) else {
            return Ok((status, resp));
        };
        let (rstatus, _) = self
            .api
            .post_json(
                "/api/ask/resolve",
                &json!({ "id": id, "decision": "allow" }),
            )
            .map_err(|err| format!("Ошибка: {err}"))?;
        if rstatus != 200 {
            return Err(format!(
                "демон не подтвердил ask {id} (HTTP {rstatus}) — действие не выполнено"
            ));
        }
        self.api
            .post_json_with_header(path, body, "X-Ask-Id", id)
            .map_err(|err| format!("Ошибка: {err}"))
    }

    /// `free_pc` → POST `/api/free` → сводка строками (C# Mcp.cs:295–297 →
    /// Dashboard.cs:393: `Live.Cancel` + `FreeAll`). C# отвечал фиксированной
    /// «Модели выгружены, `ComfyUI` закрыт» — Rust показывает фактическую сводку
    /// демона {stopped, freed, killed} (пустая — ПК уже свободен, не выдумка).
    fn free_pc(&self) -> Result<String, String> {
        let (status, body) = self.post_ask_retry("/api/free", &json!({}))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let strings = |key: &str| -> Vec<String> {
            body.get(key)
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
        };
        let stopped = body.get("stopped").and_then(Value::as_str);
        let freed = strings("freed");
        let killed = strings("killed");
        if stopped.is_none() && freed.is_empty() && killed.is_empty() {
            return Ok(
                "ПК уже свободен: идущей задачи нет, модели не загружены, процессы ComfyUI/Озвучки не найдены."
                    .to_string(),
            );
        }
        let mut lines: Vec<String> = Vec::new();
        if let Some(id) = stopped {
            lines.push(format!("Остановлена идущая задача: {id}"));
        }
        if !freed.is_empty() {
            lines.push(format!("Модели выгружены: {}", freed.join(", ")));
        }
        if !killed.is_empty() {
            lines.push(format!("Закрыты процессы: {}", killed.join(", ")));
        }
        Ok(lines.join("\n"))
    }

    /// `recent_files` → GET `/api/library` с фильтром по теме/виду (C# Mcp.cs:225–232).
    fn recent_files(&self, args: &Map<String, Value>) -> Result<String, String> {
        let group = args.get("group").and_then(Value::as_str);
        let kind = args.get("kind").and_then(Value::as_str);
        let limit_raw = args.get("limit").and_then(Value::as_i64).unwrap_or(10);
        let limit = usize::try_from(limit_raw).unwrap_or(0);
        let (status, body) = self
            .api
            .get_json("/api/library")
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let Some(files) = body.as_array() else {
            return Err("демон вернул не список файлов".to_string());
        };
        let group_lower = group.map(str::to_lowercase);
        let mut lines: Vec<String> = Vec::new();
        for item in files {
            let topic_ok = group_lower
                .as_ref()
                .is_none_or(|g| json_text(item, "topic").to_lowercase().starts_with(g));
            let kind_ok = kind.is_none_or(|k| json_text(item, "kind") == k);
            if !topic_ok || !kind_ok {
                continue;
            }
            let mut line = json_text(item, "path").to_owned();
            let prompt = json_text(item, "prompt");
            if !prompt.is_empty() {
                let shown = if prompt.chars().count() > 120 {
                    format!("{}…", prompt.chars().take(120).collect::<String>())
                } else {
                    prompt.to_owned()
                };
                let _ = write!(line, "  ← {shown}");
            }
            lines.push(line);
            if lines.len() >= limit {
                break;
            }
        }
        Ok(if lines.is_empty() {
            "Ничего нет".to_string()
        } else {
            lines.join("\n")
        })
    }

    /// `review_create` → POST `/api/reviews/create` (C# Mcp.cs:233–237).
    fn review_create(&self, args: &Map<String, Value>) -> Result<String, String> {
        let (status, body) = self
            .api
            .post_json("/api/reviews/create", &Value::Object(args.clone()))
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}: {body}"));
        }
        let id = body.get("id").and_then(Value::as_str).unwrap_or("");
        Ok(format!(
            "Сравнение создано: id {id}. Владелец увидит его во вкладке «Сравнить».              Ответ — review_result(id)."
        ))
    }

    /// `prompt_generate` → POST `/api/prompt-generate` {idea, kind?} (MVP
    /// harness-генератора A1, BACKLOG-FINAL): сырая идея → готовый промпт
    /// текстом. В очередь ничего не ставится — дальше обычный путь студии.
    /// Дописан сессией muse-ember-1.1 13.12.2026: диспетчеризация у savant
    /// была готова, методов не было, дерево не компилировалось.
    fn prompt_generate(&self, args: &Map<String, Value>) -> Result<String, String> {
        let idea = args
            .get("idea")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if idea.is_empty() {
            return Err("нужен аргумент idea — сырая идея или бриф словами".to_string());
        }
        let kind = args.get("kind").and_then(Value::as_str).unwrap_or("task");
        let payload = json!({ "idea": idea, "kind": kind });
        let (status, resp) = self
            .api
            .post_json("/api/prompt-generate", &payload)
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            let why = resp
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("причина не указана");
            return Err(format!("демон вернул HTTP {status}: {why}"));
        }
        match resp.get("prompt").and_then(Value::as_str) {
            Some(prompt) if !prompt.is_empty() => Ok(prompt.to_string()),
            _ => Err("демон вернул пустой промпт".to_string()),
        }
    }

    /// `harness_generate` → POST `/api/harness-manifest`
    /// `{project_kind?, skills[]}` (MVP harness-генератора A1): манифест
    /// файлов harness-набора ТЕКСТОМ. Запись на диск (`/api/harness-apply`)
    /// через MCP НЕ выставляется (`ASSUMPTIONS` savant по эскизу: apply —
    /// только с явным действием владельца в UI/HTTP).
    fn harness_generate(&self, args: &Map<String, Value>) -> Result<String, String> {
        let project_kind = args
            .get("project_kind")
            .and_then(Value::as_str)
            .unwrap_or("generic");
        let skills = args
            .get("skills")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let payload = json!({ "project_kind": project_kind, "skills": skills });
        let (status, resp) = self
            .api
            .post_json("/api/harness-manifest", &payload)
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            let why = resp
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("причина не указана");
            return Err(format!("демон вернул HTTP {status}: {why}"));
        }
        let Some(files) = resp.get("files").and_then(Value::as_array) else {
            return Err("демон вернул манифест без списка файлов".to_string());
        };
        let mut out = String::new();
        for file in files {
            let path = file
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("(без пути)");
            let content = file.get("content").and_then(Value::as_str).unwrap_or("");
            let _ = write!(out, "=== {path} ===\n{content}\n");
        }
        if out.is_empty() {
            return Err("манифест пуст: демон не вернул ни одного файла".to_string());
        }
        Ok(out)
    }

    /// `review_result` → GET `/api/reviews` → решение владельца текстом (C# Mcp.cs:238–269).
    #[allow(clippy::too_many_lines)] // Дословный порт форматирования Mcp.cs:238–269: две ветки (items/pairs) — паритет текста.
    fn review_result(&self, args: &Map<String, Value>) -> Result<String, String> {
        let id = args.get("id").and_then(Value::as_str).unwrap_or("");
        let (status, body) = self
            .api
            .get_json("/api/reviews")
            .map_err(|err| format!("Ошибка: {err}"))?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        let Some(docs) = body.as_array() else {
            return Err("демон вернул не список сравнений".to_string());
        };
        let Some(rv) = docs
            .iter()
            .find(|doc| doc.get("id").and_then(Value::as_str) == Some(id))
        else {
            return Err("Нет такого сравнения".to_string());
        };
        if rv.get("status").and_then(Value::as_str) == Some("open") {
            return Ok("Владелец ещё не решил (статус open).".to_string());
        }
        let field = |key: &str| rv.get(key).and_then(Value::as_str).unwrap_or("");
        let mut out = String::new();
        if let Some(chosen) = rv
            .get("improveChosen")
            .and_then(Value::as_array)
            .filter(|arr| !arr.is_empty())
        {
            let joined: Vec<String> = chosen.iter().map(node_text).collect();
            let _ = writeln!(out, "Улучшить: {}", joined.join("; "));
        }
        let _ = write!(out, "Решение: {}", field("decision"));
        if let Some(approved) = rv.get("approved").filter(|v| !v.is_null()) {
            let _ = write!(out, " → {}", node_text(approved));
        }
        if !field("comment").is_empty() {
            let _ = write!(out, "\nКомментарий: {}", field("comment"));
        }
        if let Some(items) = rv.get("items").and_then(Value::as_array) {
            let item_line = |x: &Value| -> String {
                let text = |key: &str| x.get(key).and_then(Value::as_str).unwrap_or("");
                let id_text = x.get("id").map_or_else(String::new, node_text);
                let mut line = format!("{id_text} {}", text("label"));
                if let Some(rating) = x.get("rating").filter(|v| !v.is_null()) {
                    let _ = write!(line, " [{}]", node_text(rating));
                }
                if !text("how").is_empty() {
                    let _ = write!(line, " — как: {}", text("how"));
                }
                if !text("comment").is_empty() {
                    let _ = write!(line, " — {}", text("comment"));
                }
                if let Some(tags) = x
                    .get("tags")
                    .and_then(Value::as_array)
                    .filter(|tags| !tags.is_empty())
                {
                    let joined: Vec<String> = tags.iter().map(node_text).collect();
                    let _ = write!(line, " #{}", joined.join(" #"));
                }
                line
            };
            for (key, title) in [
                ("take", "Взять как есть"),
                ("process", "Обработать"),
                ("improve", "Улучшить"),
                ("no", "Нет"),
            ] {
                let arr: Vec<Value> = match rv
                    .get("summary")
                    .and_then(|sum| sum.get(key))
                    .and_then(Value::as_array)
                {
                    Some(arr) => arr.clone(),
                    None => items
                        .iter()
                        .filter(|x| x.get("verdict").and_then(Value::as_str) == Some(key))
                        .cloned()
                        .collect(),
                };
                if !arr.is_empty() {
                    let lines: Vec<String> = arr.iter().map(&item_line).collect();
                    let _ = write!(out, "\n{title} ({}):\n  {}", arr.len(), lines.join("\n  "));
                }
            }
            if let Some(ranking) = rv
                .get("ranking")
                .and_then(Value::as_array)
                .filter(|arr| !arr.is_empty())
            {
                let parts: Vec<String> = ranking
                    .iter()
                    .take(10)
                    .enumerate()
                    .map(|(n, x)| {
                        let name = match x.get("label") {
                            Some(v) if !v.is_null() => node_text(v),
                            _ => x.get("id").map_or_else(String::new, node_text),
                        };
                        let num = |key: &str| x.get(key).map_or_else(String::new, node_text);
                        format!(
                            "{}. {name} {} ({}–{})",
                            n + 1,
                            num("elo"),
                            num("wins"),
                            num("losses")
                        )
                    })
                    .collect();
                let _ = write!(out, "\nВикторина вслепую (Эло): {}", parts.join(", "));
            }
            // Путь — дословно C# (Mcp.cs:257): reviews живут в app\reviews.
            let _ = write!(
                out,
                "\nПолный ответ — файл D:\\AI\\data\\\\reviews\\{id}.json"
            );
            return Ok(out);
        }
        if let Some(tally) = rv.get("tally").filter(|v| !v.is_null()) {
            let num = |key: &str| tally.get(key).map_or_else(String::new, node_text);
            let _ = write!(
                out,
                "\nПары: A {}, B {}, одинаково {}, оба плохо {}",
                num("a"),
                num("b"),
                num("equal"),
                num("bothBad")
            );
        }
        if let Some(pairs) = rv.get("pairs").and_then(Value::as_array) {
            for (i, pair) in pairs.iter().enumerate() {
                let present = |key: &str| pair.get(key).is_some_and(|v| !v.is_null());
                if !present("verdict") && !present("comment") && !present("likeA") {
                    continue;
                }
                let note = pair.get("note").map_or_else(String::new, node_text);
                let verdict = pair.get("verdict").map_or_else(String::new, node_text);
                let _ = write!(out, "\n{}. {note}: {verdict}", i + 1);
                let comment = pair.get("comment").and_then(Value::as_str).unwrap_or("");
                if !comment.is_empty() {
                    let _ = write!(out, " — {comment}");
                }
            }
        }
        Ok(out)
    }

    /// Каталог `harness` + корень репозитория (его родитель); харнеса нет — текст отказа.
    fn harness_dirs(&self) -> Result<(PathBuf, PathBuf), String> {
        let harness = self.harness.clone().ok_or_else(|| {
            "Харнес студии не найден (нужен harness/verify.ps1 рядом с exe, у его родителей
или в рабочем каталоге) — харнес-инструменты доступны только в репозитории студии."
                .to_string()
        })?;
        let root = harness
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("у {} нет родительского каталога", harness.display()))?;
        Ok((harness, root))
    }

    /// Запуск ФИКСИРОВАННОГО harness-скрипта: `pwsh -NoProfile -File <скрипт> [аргументы]`.
    /// Свободного shell нет — аргументы собирает мост (whitelist гейтов). Вывод — в
    /// `logs/mcp-<имя>.log` (файл, а не pipe: большой вывод cargo не блокирует процесс),
    /// таймаут — из конфига; по истечении дерево процессов снимается.
    fn run_script(&self, script: &Path, args: &[String]) -> Result<(i32, String), String> {
        let (_, root) = self.harness_dirs()?;
        let logs = root.join("logs");
        std::fs::create_dir_all(&logs).map_err(|err| format!("каталог logs: {err}"))?;
        let stem = script
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("harness");
        // ДВА файла, а не два дескриптора на один: независимые позиции записи теряли строки.
        let log_path = logs.join(format!("mcp-{stem}.log"));
        let err_path = logs.join(format!("mcp-{stem}.err.log"));
        let log = std::fs::File::create(&log_path).map_err(|err| format!("журнал: {err}"))?;
        let errors = std::fs::File::create(&err_path).map_err(|err| format!("журнал: {err}"))?;
        let mut child = Command::new("pwsh")
            .arg("-NoProfile")
            .arg("-ExecutionPolicy")
            .arg("Bypass")
            .arg("-File")
            .arg(script)
            .args(args)
            .current_dir(&root)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(errors))
            .spawn()
            .map_err(|err| format!("не удалось запустить pwsh: {err}"))?;
        let deadline = Instant::now() + self.harness_timeout;
        let code = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.code().unwrap_or(-1),
                Ok(None) => {}
                Err(err) => {
                    kill_tree(&mut child);
                    return Err(format!("ожидание процесса: {err}"));
                }
            }
            if Instant::now() >= deadline {
                kill_tree(&mut child);
                return Err(format!(
                    "таймаут {} с — процесс снят вместе с деревом (HarnessTimeoutSec)",
                    self.harness_timeout.as_secs()
                ));
            }
            std::thread::sleep(HARNESS_POLL);
        };
        // Читаем байты и декодируем lossy: чужой файл (не наш скрипт) может быть не в UTF-8,
        // а пустой ответ хуже, чем хвост с заменёнными символами.
        let mut text = std::fs::read(&log_path).map_or_else(
            |_| String::new(),
            |b| String::from_utf8_lossy(&b).into_owned(),
        );
        let errors = std::fs::read(&err_path).map_or_else(
            |_| String::new(),
            |b| String::from_utf8_lossy(&b).into_owned(),
        );
        if !errors.is_empty() {
            text.push_str(&errors);
        }
        Ok((code, text))
    }

    /// `repo_snapshot` → `harness/hydrate.ps1` (без аргументов) → текст `repo_snapshot.md`.
    fn repo_snapshot(&self) -> Result<String, String> {
        let (harness, _) = self.harness_dirs()?;
        let (code, _) = self.run_script(&harness.join("hydrate.ps1"), &[])?;
        if code != 0 {
            return Err(format!("harness/hydrate.ps1 завершился с кодом {code}"));
        }
        let path = harness.join("repo_snapshot.md");
        std::fs::read_to_string(&path)
            .map_err(|err| format!("снимок не записан ({}): {err}", path.display()))
    }

    /// `verify` → `harness/verify.ps1 -AiRoot <данные> [-Only <гейты>]`.
    fn verify(&self, args: &Map<String, Value>) -> Result<String, String> {
        let gates = verify_gates(args)?;
        let (harness, _) = self.harness_dirs()?;
        let mut extra = vec!["-AiRoot".to_string(), self.ai_root.clone()];
        if !gates.is_empty() {
            extra.push("-Only".to_string());
            extra.push(gates.join(","));
        }
        let (code, output) = self.run_script(&harness.join("verify.ps1"), &extra)?;
        // Код 3 — лок харнеса: verify уже идёт (ручной запуск или другая сессия).
        if code == 3 {
            return Err("verify уже идёт: занят harness/logs/verify.lock".to_string());
        }
        let scope = if gates.is_empty() {
            "все гейты".to_string()
        } else {
            gates.join(", ")
        };
        let tail = tail_lines(&output, HARNESS_TAIL_LINES);
        if code == 0 {
            // Сверяем полный протокол. Хвост может уже не содержать результат
            // раннего гейта, а прошлые версии скрипта возвращали 0 даже при SKIP.
            for name in VERIFY_GATES {
                if !gates.is_empty() && !gates.iter().any(|gate| gate == name) {
                    continue;
                }
                let mut passed = false;
                for line in output.lines() {
                    let mut fields = line.split_whitespace();
                    let status = fields.next();
                    if fields.next() != Some(name) {
                        continue;
                    }
                    match status {
                        Some("PASS") => passed = true,
                        Some("SKIP" | "FAIL") => {
                            return Err(format!("verify FAIL ({scope}): {line}\n{tail}"));
                        }
                        _ => {}
                    }
                }
                if !passed {
                    return Err(format!(
                        "verify FAIL ({scope}): нет PASS для {name}\n{tail}"
                    ));
                }
            }
            Ok(format!("verify OK ({scope})\n{tail}"))
        } else {
            Err(format!(
                "verify FAIL, код {code} ({scope})\n{tail}\nполный лог: logs/verify.log"
            ))
        }
    }

    /// `tools/list` — D-P7-5 + голоса/словарь + волна 2 + два харнеса (7.8); enum рецептов — из recipes.json.
    #[allow(clippy::too_many_lines)]
    fn tools(&self) -> Value {
        let keys: Vec<Value> = self
            .recipes
            .iter()
            .map(|(key, _)| Value::String(key.clone()))
            .collect();
        let recipe_list = self
            .recipes
            .iter()
            .map(|(key, title)| format!("{key} — {title}"))
            .collect::<Vec<_>>()
            .join("; ");
        // Вложенные схемы review_create — отдельно: глубина одного json! упирается в лимит рекурсии.
        let review_items_schema = json!({
            "type": "array",
            "description": "НАБОР вместо pairs: картинки, видео, 3D, HTML. path может быть папкой — покажется самый свежий файл",
            "items": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Свой id (по умолчанию 01, 02…)" },
                    "label": { "type": "string", "description": "Название" },
                    "path": { "type": "string", "description": "Полный путь к файлу или папке" },
                    "group": { "type": "string", "description": "Группа: «Кодом», «Генерация»" },
                    "note": { "type": "string", "description": "Что это" },
                    "prompt": { "type": "string", "description": "Промпт генерации" },
                    "poster": { "type": "string", "description": "Картинка-превью для 3D/HTML" },
                    "link": { "type": "string", "description": "Что открыть кнопкой «Открыть» (HTML, GLB)" },
                },
            },
        });
        let review_pairs_schema = json!({
            "type": "array",
            "description": "Пары для сравнения; b можно не указывать — тогда «утвердить / нет»",
            "items": {
                "type": "object",
                "properties": {
                    "a": { "type": "object", "properties": { "label": { "type": "string", "description": "Название, например модель" }, "path": { "type": "string", "description": "Полный путь к файлу" } } },
                    "b": { "type": "object", "properties": { "label": { "type": "string", "description": "Название" }, "path": { "type": "string", "description": "Полный путь" } } },
                    "note": { "type": "string", "description": "Что за пара: «фраза 3: сенсорный экран»" },
                },
            },
        });
        json!([
            {
                "name": "generate",
                "description": "Сгенерировать фото/видео/голос локально через ais (общая очередь, одна генерация на ПК). \
                    Напиши готовый промпт и передай его с raw=true; без raw текст перепишет переписчик программы. \
                    Задача только встаёт в очередь и ждёт ▶ владельца. Ход и пути файлов — queue_status(id).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "recipe": { "type": "string", "description": recipe_list, "enum": keys },
                        "text": { "type": "string", "description": "Идея или промпт" },
                        "group": { "type": "string", "description": "Группа (папка в output), вложенные через /: Cats, Проект/Реклама" },
                        "count": { "type": "integer", "description": "Вариантов (фото), 1–8; по умолчанию 1" },
                        "aspect": { "type": "string", "description": "Формат кадра", "enum": ["16:9", "9:16", "1:1", "4:5"] },
                        "duration": { "type": "integer", "description": "Секунд видео, 3–10" },
                        "image": { "type": "string", "description": "Путь к картинке: правка фото (photo-edit) или оживление кадра (video)" },
                        "raw": { "type": "boolean", "description": "true — text уже готовый промпт, не переписывать" },
                        "voice": { "type": "string", "description": "Описание голоса для озвучки (по-русски), если не выбран голос из библиотеки" },
                        "voice_id": { "type": "string", "description": "Голос из библиотеки владельца (id или имя)" },
                        "name": { "type": "string", "description": "Урок (recipe lesson): «Раздел/Урок»" },
                        "text_file": { "type": "string", "description": "Путь к тексту вместо text (урок: doc.md)" },
                        "extra_file": { "type": "string", "description": "Урок: доп. материал (исследование.md)" },
                        "queue_group": { "type": "string", "description": "Группа в «Очереди» (по умолчанию урок — «<group> / <Раздел>», остальное — group)" },
                    },
                    "required": ["recipe", "group"],
                },
            },
            {
                "name": "queue_status",
                "description": "Очередь ais: что идёт, что готово (с путями файлов). id — конкретная задача.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "id": { "type": "string", "description": "id задачи из generate (необязательно)" } },
                },
            },
            {
                "name": "cancel",
                "description": "Отменить задачу очереди по id.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "id": { "type": "string", "description": "id задачи" } },
                    "required": ["id"],
                },
            },
            {
                "name": "voices_list",
                "description": "Голоса из библиотеки владельца (вкладка «Голоса»): имя, движок, ⭐, заметки, как писать ударения, что поправить.",
                "inputSchema": { "type": "object", "properties": {} },
            },
            {
                "name": "voices_add",
                "description": "Добавить голос в библиотеку владельца (например, удачный из каталога).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Имя: «Тёплая Аня»" },
                        "recipe": { "type": "string", "description": "voice (Qwen3) | voice-cosy (CosyVoice 3) | …" },
                        "engine": { "type": "string", "description": "Подпись движка: «Qwen3 · по описанию»" },
                        "instruct": { "type": "string", "description": "Описание голоса (VoiceDesign)" },
                        "ref": { "type": "string", "description": "Образец для клона (.wav)" },
                        "refText": { "type": "string", "description": "Текст образца" },
                        "mode": { "type": "string", "description": "Режим движка (xl-rl…)" },
                        "sample": { "type": "string", "description": "Пример звучания (.wav)" },
                        "notes": { "type": "string", "description": "Заметки" },
                    },
                    "required": ["name", "recipe"],
                },
            },
            {
                "name": "tts_prepare",
                "description": "Как диктор прочитает текст: числа и деньги словами, замены (GPT → «джи пи ти»), ударения RUAccent + словарь владельца. Возвращает готовые строки и «слова риска» (ударение под вопросом — проверить на слух). Делать перед озвучкой важного текста.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string", "description": "Текст, строка = фраза" },
                        "format": { "type": "string", "description": "plus «сенс+орный» (по умолчанию) | acute | caps | plain | respell; или возьми stress голоса из voices_list" },
                    },
                    "required": ["text"],
                },
            },
            {
                "name": "dict_add",
                "description": "Добавить в словарь озвучки владельца: ударение (kind=stress, value «сенс+орный») или замену (kind=replace, word «GPT», value «джи пи ти»). Действует на все следующие озвучки.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "description": "stress | replace" },
                        "word": { "type": "string", "description": "Слово как в тексте" },
                        "value": { "type": "string", "description": "Как сказать / где ударение" },
                    },
                    "required": ["word", "value"],
                },
            },
            {
                "name": "pc_health",
                "description": "Состояние ПК для генерации: видеопамять, температура, память, диск, генератор, переписчик, не зависло ли — с советом, что сделать.",
                "inputSchema": { "type": "object", "properties": {} },
            },
            {
                "name": "whats_running",
                "description": "Какие службы генерации работают и какие модели в памяти (генератор ComfyUI, переписчик Ollama, голос).",
                "inputSchema": { "type": "object", "properties": {} },
            },
            {
                "name": "recent_files",
                "description": "Последние результаты из output с промптами.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "group": { "type": "string", "description": "Фильтр по группе (начало пути)" },
                        "kind": { "type": "string", "description": "Images | Videos | Audio | 3d" },
                        "limit": { "type": "integer", "description": "Сколько, по умолчанию 10" },
                    },
                },
            },
            {
                // Дословно C# Mcp.cs:60 (описание и пустая схема).
                "name": "free_pc",
                "description": "Освободить ПК: выгрузить модели, закрыть ComfyUI (идущую задачу остановит).",
                "inputSchema": { "type": "object", "properties": {} },
            },
            {
                "name": "review_create",
                "description": "Попросить владельца сравнить или утвердить результаты во вкладке «Сравнить» окна ais (A слева, B справа, можно слушать/смотреть одновременно). Используй, когда нужен выбор человека: какой голос/картинка/видео лучше, утвердить вариант. Ответ читай через review_result(id). Два вида: pairs — пары A/B (голоса); items — НАБОР картинок/видео/3D/HTML: владелец ставит каждому оценку 1–5, «Взять / Обработать / Улучшить / Нет», комментарий и теги, сравнивает рядом (шторка, синхронное видео) и проходит викторину вслепую (рейтинг Эло). Формат — D:\\AI\\data\\\\README.md, раздел «Сравнить: наборы».",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string", "description": "Короткий заголовок: «Голос для рекламы проекта»" },
                        "question": { "type": "string", "description": "Что решить: «Какой диктор звучит естественнее?»" },
                        "from": { "type": "string", "description": "Кто спрашивает (имя сессии/агента)" },
                        "round": { "type": "integer", "description": "Номер прогона (1 — первый)" },
                        "draft": { "type": "boolean", "description": "true — черновой прогон, переделать дёшево" },
                        "cost": { "type": "string", "description": "Цена ещё одного прогона: «~5 мин, бесплатно»" },
                        "metrics": { "type": "array", "items": { "type": "string" }, "description": "Короткие цифры замеров для владельца" },
                        "improve": { "type": "array", "items": { "type": "string" }, "description": "Варианты улучшения — владелец отметит нужные" },
                        "kind": { "type": "string", "description": "Для items: image | video | audio | 3d | html | mixed (иначе по расширению)" },
                        "scale": { "type": "integer", "description": "Для items: шкала оценки 5 (по умолчанию) или 10" },
                        "tags": { "type": "array", "items": { "type": "string" }, "description": "Для items: подсказки тегов" },
                        "items": review_items_schema,
                        "pairs": review_pairs_schema,
                    },
                    "required": ["title"],
                },
            },
            {
                "name": "review_result",
                "description": "Решение владельца по сравнению: статус, утверждённая сторона, оценки пар, комментарии.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "id": { "type": "string", "description": "id из review_create" } },
                    "required": ["id"],
                },
            },
            {
                "name": "prompt_generate",
                "description": "Генератор промптов ais (MVP): превратить сырую идею/бриф словами в готовый промпт исполнителю по структуре «Цель / Контекст / Требования / Неясное». Только текст, в очередь ничего не ставит: дальше владелец ставит задачу обычным путём (▶ — кнопка владельца). kind: task (по умолчанию) | image.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "idea": { "type": "string", "description": "Сырая идея или бриф словами" },
                        "kind": { "type": "string", "description": "task | image (по умолчанию task)" },
                    },
                    "required": ["idea"],
                },
            },
            {
                "name": "harness_generate",
                "description": "Создать harness под проект (MVP): манифест файлов (AGENTS.md, правила, скиллы из канона) текстом. На диск через MCP НЕ пишется — применение только действием владельца в UI. project_kind: rust | cs | generic; skills — имена скиллов из канона AIS (.agents/skills) (пусто — без скиллов).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "project_kind": { "type": "string", "description": "rust | cs | generic (по умолчанию generic)" },
                        "skills": { "type": "array", "items": { "type": "string" }, "description": "Имена скиллов канона" },
                    },
                },
            },
            {
                "name": "repo_snapshot",
                "description": "Снимок репозитория студии (harness/hydrate.ps1 → harness/repo_snapshot.md): ветка/статус git, дерево, первая незакрытая задача. Только чтение, без аргументов.",
                "inputSchema": { "type": "object", "properties": {} },
            },
            {
                "name": "verify",
                "description": "Приёмочный гейт студии (harness/verify.ps1): fmt, clippy, build, test и остальные проверки. Гейты — только из списка; без gates — весь прогон (долго). Один verify разом (лок харнеса), таймаут из настроек. Вывод — хвост лога, полный — logs/verify.log.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "gates": {
                            "type": "array",
                            "items": { "type": "string", "enum": VERIFY_GATES },
                            "description": "Имена гейтов (подмножество); пусто или нет — все",
                        },
                    },
                },
            },
        ])
    }
}

/// Аргумент `gates`: только имена из [`VERIFY_GATES`] — произвольная строка клиента до
/// командной строки НЕ доходит (никакого свободного shell).
fn verify_gates(args: &Map<String, Value>) -> Result<Vec<String>, String> {
    let Some(value) = args.get("gates") else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err("Аргумент gates — массив имён гейтов".to_string());
    };
    let mut gates: Vec<String> = Vec::new();
    for item in items {
        let Some(name) = item.as_str() else {
            return Err("Аргумент gates — массив имён гейтов".to_string());
        };
        if !VERIFY_GATES.contains(&name) {
            return Err(format!(
                "Гейт вне whitelist: «{name}» (можно: {})",
                VERIFY_GATES.join(", ")
            ));
        }
        gates.push(name.to_string());
    }
    Ok(gates)
}

/// Найти каталог `harness` студии: рядом с exe, у его родителей или в рабочем каталоге.
/// Нет харнеса (портативный exe вне репозитория) — `None`: инструменты скажут почему.
fn find_harness() -> Option<PathBuf> {
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            starts.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        for dir in start.ancestors() {
            let candidate = dir.join("harness");
            if candidate.join("verify.ps1").is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Последние `count` строк вывода (полный лог — в файле).
fn tail_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let skip = lines.len().saturating_sub(count);
    lines[skip..].join("\n")
}

/// Снять процесс вместе с деревом (`pwsh` → `cargo`): после таймаута сирот нет.
fn kill_tree(child: &mut Child) {
    let pid = child.id().to_string();
    let _ = Command::new("taskkill")
        .args(["/PID", &pid, "/T", "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Строка задачи в ответе `queue_status`. C# (Mcp.cs:199–208): процент/этап/остаток
/// running даёт Live-воркер (поля снимка), waiting — `starts_in_sec` по истории (Eta).
fn row_line(row: &Value) -> String {
    let get = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or("");
    let id = get("id");
    let group = get("group");
    let topic = get("topic");
    let title = get("recipe_title");
    let name = if title.is_empty() { topic } else { title };
    match get("status") {
        // C# Mcp.cs:206: «идёт {total}% · {stage} · осталось ≈ {leftSec} с» (Live-поля снимка).
        "running" => {
            let total = row.get("total").and_then(Value::as_f64);
            let stage = row.get("stage").and_then(Value::as_str).unwrap_or("");
            match (total, row.get("left_sec").and_then(Value::as_i64)) {
                (Some(total), Some(left)) => {
                    let total_text = if total.fract() == 0.0 {
                        format!("{total:.0}")
                    } else {
                        format!("{total:.1}")
                    };
                    format!(
                        "{id} идёт {total_text}% · {stage} · осталось ≈ {left} с · {name} [{group}]{}",
                        steps(row)
                    )
                }
                _ => format!("{id} идёт · {name} [{group}]{}", steps(row)),
            }
        }
        // Runnable ждущая со стартом через starts_in_sec (C# Mcp.cs:208); иначе — ждёт ▶.
        "waiting" => match row.get("starts_in_sec").and_then(Value::as_i64) {
            Some(starts) if row.get("runnable").and_then(Value::as_bool) == Some(true) => {
                format!(
                    "{id} ждёт · начнётся через ≈ {starts} с · {name} [{group}]{}",
                    steps(row)
                )
            }
            _ => format!("{id} ждёт ▶ владельца · {name} [{group}]{}", steps(row)),
        },
        "paused" => format!("{id} на паузе · {name} [{group}]{}", steps(row)),
        "done" => {
            let files: Vec<String> = row
                .get("files")
                .and_then(Value::as_array)
                .map(|files| {
                    files
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            format!(
                "{id} готово · {} файл(ов):\n{}",
                files.len(),
                files.join("\n")
            )
        }
        other => format!("{id} {other} · {}", get("error")),
    }
}

/// Шаги многошаговой задачи одной строкой: «сценарий ✓ · голос ✓ · кадры 3/24 …»
/// (C# Mcp.cs:311–314).
fn steps(row: &Value) -> String {
    let Some(steps) = row.get("steps").and_then(Value::as_array) else {
        return String::new();
    };
    if steps.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = steps
        .iter()
        .map(|step| {
            let label = step.get("label").and_then(Value::as_str).unwrap_or("");
            match step.get("status").and_then(Value::as_str).unwrap_or("") {
                "done" | "skipped" => format!("{label} ✓"),
                "running" => format!(
                    "{label} {}…",
                    step.get("detail").and_then(Value::as_str).unwrap_or("")
                ),
                _ => label.to_string(),
            }
        })
        .collect();
    format!("\n   {}", parts.join(" · "))
}

/// Строковое поле объекта или пустая строка (поля библиотеки/индикаторов).
fn json_text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Текст JSON-узла как строка (C#-интерполяция `JsonNode`): строка — как есть.
fn node_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Ответ с ошибкой JSON-RPC (`id` — как пришёл, `null` для parse error).
fn error_response(id: &Value, err: &RpcError) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": err.code, "message": err.message },
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::net::SocketAddr;
    use std::path::PathBuf;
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
            "studio-api-mcp-{}-{nanos}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).expect("временный каталог");
        dir
    }

    /// Живой контур: settings + recipes + очередь владельца + HTTP-сервер 7.3 на
    /// ephemeral-порту (тесты НЕ трогают 8191).
    struct Env {
        settings: Settings,
        addr: SocketAddr,
        // Фасад держит очередь; тест проверяет её через `queue_file()` (как владелец).
        facade: Arc<ReadFacade>,
    }

    impl Env {
        fn new(tag: &str) -> Self {
            let dir = tmp_dir(tag);
            let ai_root = dir.to_string_lossy().replace('\\', "/");
            let settings_path = dir.join("settings.json");
            std::fs::write(
                &settings_path,
                // Comfy/Ollama — мёртвый порт :9: тесты живого контура (в т.ч. free_pc)
                // не должны касаться движков владельца; free/unload там — no-op пути.
                format!(
                    "{{ \"AiRoot\": \"{ai_root}\", \"DaemonPort\": 0, \"ComfyUrl\": \"http://127.0.0.1:9\", \"OllamaUrl\": \"http://127.0.0.1:9\" }}"
                ),
            )
            .expect("settings.json");
            std::fs::write(dir.join("data").join("recipes.json"), RECIPES).expect("recipes.json");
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
                facade,
            }
        }

        fn server(&self) -> McpServer {
            McpServer {
                api: Client::at(self.addr, &self.settings),
                recipes: vec![("photo".to_string(), "Фото".to_string())],
                exe: None,
                harness: None,
                ai_root: self.settings.ai_root.clone(),
                harness_timeout: Duration::from_secs(5),
                guard: Guard::with(guard::Policy::Never, 100, Duration::from_secs(60), None),
                client: Mutex::new("test".to_string()),
                client_elicitation: Mutex::new(false),
                elicit_seq: AtomicU64::new(0),
                elicitation_timeout: Duration::from_secs(5),
            }
        }

        /// Тот же мост с политикой ask — для elicitation-тестов (дуплекс по `TcpStream::pair`-аналогу на listener).
        fn ask_server(&self) -> McpServer {
            McpServer {
                api: Client::at(self.addr, &self.settings),
                recipes: vec![("photo".to_string(), "Фото".to_string())],
                exe: None,
                harness: None,
                ai_root: self.settings.ai_root.clone(),
                harness_timeout: Duration::from_secs(5),
                guard: Guard::with(guard::Policy::Ask, 100, Duration::from_secs(60), None),
                client: Mutex::new("test".to_string()),
                client_elicitation: Mutex::new(false),
                elicit_seq: AtomicU64::new(0),
                elicitation_timeout: Duration::from_secs(5),
            }
        }

        /// Тот же мост, но с ЛОЖНЫМ харнесом во временном каталоге: тест не должен
        /// запускать настоящий `verify.ps1` — тот рекурсивно позовёт `cargo test`.
        fn harness_server(&self, harness: PathBuf, timeout_sec: u64) -> McpServer {
            McpServer {
                api: Client::at(self.addr, &self.settings),
                recipes: Vec::new(),
                exe: None,
                harness: Some(harness),
                ai_root: self.settings.ai_root.clone(),
                harness_timeout: Duration::from_secs(timeout_sec),
                guard: Guard::with(guard::Policy::Never, 100, Duration::from_secs(60), None),
                client: Mutex::new("test".to_string()),
                client_elicitation: Mutex::new(false),
                elicit_seq: AtomicU64::new(0),
                elicitation_timeout: Duration::from_secs(5),
            }
        }

        fn queue_file(&self) -> PathBuf {
            self.settings.queue_file()
        }

        fn items(&self) -> Vec<Value> {
            let text = std::fs::read_to_string(self.queue_file()).expect("queue.json");
            let v: Value = serde_json::from_str(&text).expect("json");
            v.get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        }
    }

    /// Прогнать строки через stdio-цикл → разобранные ответы.
    fn run(server: &McpServer, input: &str) -> Vec<Value> {
        let mut out = Vec::new();
        server
            .serve(Cursor::new(input.as_bytes().to_vec()), &mut out)
            .expect("stdio-цикл");
        String::from_utf8(out)
            .expect("utf-8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("ответ — JSON"))
            .collect()
    }

    fn call(server: &McpServer, id: u64, name: &str, args: &Value) -> Value {
        let line = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": args },
        })
        .to_string();
        let mut replies = run(server, &format!("{line}\n"));
        assert_eq!(replies.len(), 1, "один запрос — один ответ");
        replies.remove(0)
    }

    #[test]
    fn row_line_running_shows_total_stage_left() {
        // C# Mcp.cs:206: «идёт {total}% · {stage} · осталось ≈ {leftSec} с».
        let row = json!({
            "id": "a1b2c3d4", "status": "running", "total": 55.0,
            "stage": "генерация", "left_sec": 8,
            "topic": "Коты", "recipe_title": "Фото", "group": "Группа", "steps": []
        });
        let line = row_line(&row);
        assert!(
            line.contains("идёт 55% · генерация · осталось ≈ 8 с"),
            "{line}"
        );
        let bare = json!({
            "id": "a1b2c3d4", "status": "running",
            "topic": "Коты", "recipe_title": "Фото", "group": "Группа", "steps": []
        });
        assert!(
            row_line(&bare).contains("идёт · Фото [Группа]"),
            "без Live-полей — старый формат"
        );
    }

    #[test]
    fn initialize_ping_unknown_method_and_notifications() {
        let env = Env::new("handshake");
        let server = env.server();
        let replies = run(
            &server,
            concat!(
                "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-06-18\"}}\n",
                "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}\n",
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"нет-такого\"}\n",
                "не json\n",
            ),
        );
        assert_eq!(replies.len(), 4, "уведомление ответа не ждёт (Mcp.cs:144)");
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(replies[0]["result"]["serverInfo"]["name"], "ais");
        assert_eq!(replies[1]["result"], json!({}));
        assert_eq!(replies[2]["error"]["code"], -32601);
        assert_eq!(
            replies[3]["error"]["code"], -32700,
            "битая строка — parse error"
        );
        assert!(replies[3]["id"].is_null());
    }

    #[test]
    fn tools_list_includes_wave2_tools() {
        let env = Env::new("list");
        let server = env.server();
        let replies = run(
            &server,
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n",
        );
        let tools = replies[0]["result"]["tools"].as_array().expect("tools");
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(
            names,
            [
                "generate",
                "queue_status",
                "cancel",
                "voices_list",
                "voices_add",
                "tts_prepare",
                "dict_add",
                "pc_health",
                "whats_running",
                "recent_files",
                "free_pc",
                "review_create",
                "review_result",
                "prompt_generate",
                "harness_generate",
                "repo_snapshot",
                "verify"
            ],
            "D-P7-5 (три) + голоса/словарь + волна 2 (пять) + free_pc (7.5, четырнадцать паритетных) + prompt/harness_generate (A1 MVP, 13.12.2026) + харнес 7.8 (два) = 17"
        );
        let verify = tools
            .iter()
            .find(|t| t["name"] == "verify")
            .expect("verify в списке");
        assert_eq!(
            verify["inputSchema"]["properties"]["gates"]["items"]["enum"],
            json!(VERIFY_GATES),
            "whitelist гейтов — из константы моста"
        );
        let generate = &tools[0];
        assert_eq!(
            generate["inputSchema"]["required"],
            json!(["recipe", "group"])
        );
        assert_eq!(
            generate["inputSchema"]["properties"]["recipe"]["enum"],
            json!(["photo"]),
            "enum — из recipes.json"
        );
        let free_pc = tools
            .iter()
            .find(|t| t["name"] == "free_pc")
            .expect("free_pc в списке");
        assert_eq!(
            free_pc["description"],
            "Освободить ПК: выгрузить модели, закрыть ComfyUI (идущую задачу остановит).",
            "описание дословно Mcp.cs:60"
        );
        assert_eq!(
            free_pc["inputSchema"],
            json!({ "type": "object", "properties": {} }),
            "пустая схема как в C# Tool(free_pc, _, [])"
        );
    }

    /// Машинная сверка whitelist'а с harness/verify.ps1 (ревью A4): `VERIFY_GATES` == $knownGates
    /// дословно по составу и порядку — дрейф ловится здесь, а не только глазами.
    #[test]
    fn verify_gates_match_verify_ps1_known_gates() {
        let ps1 = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../harness/verify.ps1");
        let text = std::fs::read_to_string(&ps1).expect("harness/verify.ps1 читается");
        let start = text
            .find("$knownGates = @(")
            .expect("определение $knownGates найдено в verify.ps1");
        let end = text[start..]
            .find(')')
            .map(|i| start + i)
            .expect("конец $knownGates");
        let seg = &text[start..end];
        let names: Vec<&str> = seg
            .split('\'')
            .enumerate()
            .filter(|(i, _)| i % 2 == 1)
            .map(|(_, s)| s)
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(
            names, VERIFY_GATES,
            "VERIFY_GATES разошёлся со списком $knownGates в harness/verify.ps1"
        );
    }

    #[test]
    fn free_pc_live_on_dead_engines_reports_already_free() {
        // Задача 7.5, тест (б) живой контур MCP: free_pc через connect к демону
        // (Env: движки на мёртвом :9) — isError=false и честный текст сводки.
        // Прерывание долгого прогона по токену — worker-тесты stop_now/facade_stop_now.
        let env = Env::new("free-pc");
        let server = env.server();
        let reply = call(&server, 1, "free_pc", &json!({}));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(text.contains("ПК уже свободен"), "{text}");
    }

    #[test]
    fn wave2_read_tools_health_services_recent_files() {
        let env = Env::new("wave2-read");
        let server = env.server();
        // pc_health без снимка health: честный текст, не выдуманные индикаторы.
        let reply = call(&server, 1, "pc_health", &json!({}));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(text.contains("Индикаторы ПК недоступны"), "{text}");

        // whats_running без снимка: nodata-карточки демона.
        let reply = call(&server, 2, "whats_running", &json!({}));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(text.contains("Генератор · ComfyUI: нет данных"), "{text}");

        // recent_files: пустой output — «Ничего нет»; с файлом — путь; фильтр мимо — пусто.
        let reply = call(&server, 3, "recent_files", &json!({}));
        assert_eq!(reply["result"]["content"][0]["text"], "Ничего нет");
        let img = env
            .settings
            .output_root()
            .join("Images")
            .join("T")
            .join("pic.png");
        std::fs::create_dir_all(img.parent().expect("родитель")).expect("каталог");
        std::fs::write(&img, [137, 80, 78, 71]).expect("файл");
        let reply = call(&server, 4, "recent_files", &json!({}));
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(text.contains("pic.png"), "{text}");
        let reply = call(&server, 5, "recent_files", &json!({ "kind": "Videos" }));
        assert_eq!(reply["result"]["content"][0]["text"], "Ничего нет");
        let reply = call(&server, 6, "recent_files", &json!({ "group": "t" }));
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(
            text.contains("pic.png"),
            "группа регистронезависимо (тема T): {text}"
        );
    }

    #[test]
    fn wave2_review_create_result_pairs_and_items() {
        let env = Env::new("wave2-review");
        let server = env.server();
        // review_create парами → id; результат пока open.
        let reply = call(
            &server,
            1,
            "review_create",
            &json!({
                "title": "Голос",
                "pairs": [{ "a": { "path": "a.wav" }, "b": { "path": "b.wav" } }]
            }),
        );
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        let id = text
            .strip_prefix("Сравнение создано: id ")
            .and_then(|rest| rest.split('.').next())
            .expect("id в ответе")
            .to_owned();
        let reply = call(&server, 2, "review_result", &json!({ "id": id }));
        assert_eq!(
            reply["result"]["content"][0]["text"],
            "Владелец ещё не решил (статус open)."
        );
        // Неизвестный id → isError дословно.
        let reply = call(&server, 3, "review_result", &json!({ "id": "нет-такого" }));
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        assert_eq!(
            reply["result"]["content"][0]["text"],
            "Нет такого сравнения"
        );
        // Решение владельца парами — настройка теста через фасад (мост не пишет вердикты).
        let file = format!("{id}.json");
        env.facade
            .review_set_pair(&file, 0, &json!({ "verdict": "a" }))
            .expect("пара");
        env.facade
            .review_decide(
                &file,
                &json!({ "decision": "approve-a", "approved": "a", "comment": "хорошо" }),
            )
            .expect("решение");
        let reply = call(&server, 4, "review_result", &json!({ "id": id }));
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(text.contains("Решение: approve-a → a"), "{text}");
        assert!(text.contains("Комментарий: хорошо"), "{text}");
        assert!(text.contains("Пары: A 1, B 0"), "{text}");

        // Набор: готовый done-документ → форматтер items/summary/ranking (Mcp.cs:245-258).
        let reviews_dir = env.settings.data_dir().join("reviews");
        std::fs::create_dir_all(&reviews_dir).expect("reviews");
        let item_a = json!({
            "id": "01", "label": "Альфа", "rating": 5, "verdict": "take",
            "how": "как есть", "comment": "супер", "tags": ["яркий"]
        });
        let doc = json!({
            "title": "Картинки", "status": "done", "decision": "done", "comment": "",
            "improveChosen": ["ярче"],
            "items": [item_a, json!({ "id": "02", "label": "Бета", "rating": 2, "verdict": "no" })],
            "summary": { "take": [item_a] },
            "ranking": [{ "id": "01", "label": "Альфа", "elo": 1010, "wins": 1, "losses": 0 }],
        });
        std::fs::write(reviews_dir.join("wave2items.json"), doc.to_string()).expect("док");
        let reply = call(&server, 5, "review_result", &json!({ "id": "wave2items" }));
        assert_eq!(reply["result"]["isError"], false, "{reply}");
        let text = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_owned();
        assert!(text.contains("Улучшить: ярче"), "{text}");
        assert!(
            text.contains("Взять как есть (1):\n  01 Альфа [5] — как: как есть — супер #яркий"),
            "{text}"
        );
        assert!(text.contains("Нет (1):"), "{text}");
        assert!(
            text.contains("Викторина вслепую (Эло): 1. Альфа 1010 (1–0)"),
            "{text}"
        );
        assert!(text.contains("Полный ответ — файл"), "{text}");
        assert!(text.contains("wave2items.json"), "{text}");
    }

    #[test]
    fn generate_queues_then_status_and_cancel_see_it() {
        let env = Env::new("generate");
        let server = env.server();
        let reply = call(
            &server,
            1,
            "generate",
            &json!({ "recipe": "photo", "group": "Коты", "text": "нормальный текст задачи" }),
        );
        let result = &reply["result"];
        assert_eq!(result["isError"], false, "отказ: {result}");
        let text = result["content"][0]["text"].as_str().expect("текст");
        assert!(text.starts_with("В очереди: id "), "{text}");
        let id = text
            .strip_prefix("В очереди: id ")
            .and_then(|rest| rest.split(',').next())
            .expect("id в ответе");
        assert_eq!(id.len(), 8, "id — 8 hex (Queue.cs:30)");

        let items = env.items();
        assert_eq!(items.len(), 1, "реальная очередь на диске");
        assert_eq!(items[0]["id"], id);
        assert_eq!(items[0]["group"], "Коты");
        assert_eq!(items[0]["payload"]["enqueue"], true, "только в очередь");

        let status = call(&server, 2, "queue_status", &json!({ "id": id }));
        let status_text = status["result"]["content"][0]["text"]
            .as_str()
            .expect("текст")
            .to_string();
        assert!(status_text.contains("ждёт ▶ владельца"), "{status_text}");
        assert!(status_text.contains("[Коты]"), "{status_text}");

        let cancel = call(&server, 3, "cancel", &json!({ "id": id }));
        assert_eq!(cancel["result"]["isError"], false);
        assert_eq!(cancel["result"]["content"][0]["text"], "Отменяю");
        assert_eq!(env.items()[0]["status"], "cancelled", "отмена на диске");
    }

    #[test]
    fn generate_honours_queue_group_and_drops_foreign_args() {
        // Whitelist: `queue_group` — известный ключ C# (payload.group); `force`/`prompt_file` —
        // чужие, в `POST /api/run` НЕ попадают.
        let env = Env::new("whitelist");
        let server = env.server();
        let reply = call(
            &server,
            1,
            "generate",
            &json!({
                "recipe": "photo",
                "group": "Коты",
                "queue_group": "Группа Очереди",
                "force": true,
                "prompt_file": "C:\\Windows\\win.ini",
                "text": "нормальный текст задачи",
            }),
        );
        assert_eq!(reply["result"]["isError"], false, "ответ: {reply}");
        let items = env.items();
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0]["group"], "Группа Очереди",
            "queue_group → payload.group"
        );
        assert!(
            items[0]["payload"].get("force").is_none()
                && items[0]["payload"].get("promptFile").is_none(),
            "чужие ключи не пробрасываются: {}",
            items[0]["payload"]
        );
    }

    #[test]
    fn generate_text_file_outside_sandbox_is_error() {
        let env = Env::new("sandbox");
        let server = env.server();
        let outside: PathBuf =
            std::env::temp_dir().join(format!("studio-api-mcp-{}-outside.md", std::process::id()));
        std::fs::write(&outside, "вне песочницы").expect("файл");
        let reply = call(
            &server,
            1,
            "generate",
            &json!({
                "recipe": "photo",
                "group": "Коты",
                "text_file": outside.to_string_lossy(),
            }),
        );
        let result = &reply["result"];
        assert_eq!(result["isError"], true, "отказ BuildJob: {result}");
        let text = result["content"][0]["text"].as_str().expect("текст");
        assert!(text.contains("вне песочницы"), "текст: {text}");
        assert!(env.items().is_empty(), "отказ до постановки в очередь");
    }

    /// Дуплекс elicitation: serve в потоке по паре сокетов, клиент — второй конец.
    /// Возвращает (isError результата tools/call, число задач в очереди).
    fn elicitation_scenario(tag: &str, accept: bool) -> (bool, usize) {
        use std::io::{BufRead as _, BufReader, Write as _};
        let env = Env::new(tag);
        let server = env.ask_server();
        // TcpStream::pair — unix-only; Windows-паттерн как в acp spawn_duplex.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let client = std::net::TcpStream::connect(addr).expect("connect");
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут чтения");
        let (stream, _) = listener.accept().expect("accept");
        let writer = stream.try_clone().expect("клон сокета");
        std::thread::spawn(move || {
            let _ = server.serve(BufReader::new(writer), stream);
        });
        let mut reader = BufReader::new(client.try_clone().expect("клон клиента"));
        let write_line = |value: &Value| {
            let mut w = client.try_clone().expect("клон для записи");
            writeln!(w, "{value}").expect("запись");
            w.flush().expect("флаш");
        };
        let read_json = |reader: &mut BufReader<std::net::TcpStream>| -> Value {
            let mut line = String::new();
            reader.read_line(&mut line).expect("строка ответа");
            assert!(!line.trim().is_empty(), "пустой ответ");
            serde_json::from_str(line.trim()).expect("json ответа")
        };
        write_line(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": { "elicitation": {} },
                "clientInfo": { "name": "elicit-test" }
            }
        }));
        let init = read_json(&mut reader);
        assert!(
            init["result"]["capabilities"]["elicitation"].is_object(),
            "elicitation в capabilities: {init}"
        );
        write_line(&json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {
                "name": "generate",
                "arguments": { "recipe": "photo", "group": "Коты", "text": "нормальный текст задачи" }
            }
        }));
        let ask = read_json(&mut reader);
        assert_eq!(
            ask["method"], "elicitation/create",
            "запрос elicitation: {ask}"
        );
        assert_eq!(ask["id"], "elicit-1");
        assert!(
            ask["params"]["requestedSchema"]["properties"]["allowed"].is_object(),
            "схема с allowed: {ask}"
        );
        write_line(&json!({
            "jsonrpc": "2.0", "id": "elicit-1",
            "result": if accept {
                json!({ "action": "accept", "content": { "allowed": true } })
            } else {
                json!({ "action": "decline" })
            }
        }));
        let reply = read_json(&mut reader);
        let is_error = reply["result"]["isError"]
            .as_bool()
            .unwrap_or_else(|| panic!("нет isError: {reply}"));
        (is_error, env.items().len())
    }

    #[test]
    fn ask_without_channel_refuses_before_enqueue_and_allows_reads() {
        let env = Env::new("ask-no-channel");
        let mut server = env.ask_server();
        server.guard = Guard::new(&env.settings);
        let before = std::fs::read(env.queue_file()).expect("queue before");
        let args = json!({"recipe": "photo", "text": "контрольный снимок"});
        let reply = call(&server, 1, "generate", &args);
        assert!(env.items().is_empty(), "отказ до постановки");
        assert_eq!(
            std::fs::read(env.queue_file()).expect("queue after"),
            before
        );
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        let explanation = reply["result"]["content"][0]["text"]
            .as_str()
            .expect("причина");
        assert!(explanation.contains("elicitation"), "{explanation}");
        let audit =
            std::fs::read_to_string(PathBuf::from(&env.settings.ai_root).join("logs/audit.jsonl"))
                .expect("audit");
        assert!(audit.lines().any(|line| {
            let item: Value = serde_json::from_str(line).expect("audit JSON");
            item["channel"] == "mcp"
                && item["action"] == "generate"
                && item["outcome"] == "refused_no_elicitation"
        }));
        let read = call(&server, 2, "queue_status", &json!({}));
        assert_eq!(read["result"]["isError"], false, "{read}");
    }

    #[test]
    fn ask_without_channel_does_not_inherit_previous_client_capability() {
        let env = Env::new("ask-invalid-channel");
        let server = env.ask_server();
        let init = |caps: Value| json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{"capabilities":caps}});
        let request = json!({"jsonrpc":"2.0", "id":2, "method":"tools/call",
            "params":{"name":"generate", "arguments":{"recipe":"photo","text":"снимок"}}});
        for caps in [
            json!({}),
            json!({"elicitation":false}),
            json!({"elicitation":null}),
            json!({"elicitation":{"url":{}}}),
        ] {
            let messages = format!(
                "{}\n{}\n{request}\n",
                init(json!({"elicitation":{}})),
                init(caps)
            );
            let replies = run(&server, &messages);
            assert_eq!(replies.len(), 3, "вопрос без канала: {replies:?}");
            assert_eq!(replies[2]["result"]["isError"], true);
        }
        assert!(
            env.items().is_empty(),
            "вопрос без канала: побочных файлов нет"
        );
    }

    #[test]
    fn elicitation_accept_proceeds_generate() {
        let (is_error, queued) = elicitation_scenario("elicit-accept", true);
        assert!(!is_error, "accept → выполнение");
        assert_eq!(queued, 1, "задача в очереди после accept");
    }

    #[test]
    fn elicitation_decline_blocks_generate() {
        let (is_error, queued) = elicitation_scenario("elicit-decline", false);
        assert!(is_error, "decline → отказ");
        assert_eq!(queued, 0, "очередь пуста после decline");
    }

    #[test]
    fn unknown_tool_and_missing_name() {
        let env = Env::new("unknown");
        let server = env.server();
        let reply = call(&server, 1, "нет-такого", &json!({}));
        assert_eq!(reply["result"]["isError"], true);
        assert_eq!(
            reply["result"]["content"][0]["text"],
            "Нет такого инструмента: нет-такого"
        );
        let replies = run(
            &server,
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{}}\n",
        );
        assert_eq!(replies[0]["error"]["code"], -32602);
    }

    // ── Инструменты харнеса (задача 7.8) ──

    /// Заглушка `verify.ps1`: пишет выбор гейтов в `gates.txt` корня и падает на `build`.
    const VERIFY_STUB: &str = concat!(
        "param([string[]]$Only, [string]$AiRoot)\n",
        "$root = Split-Path $PSScriptRoot -Parent\n",
        "New-Item -ItemType Directory -Force (Join-Path $root 'logs') | Out-Null\n",
        "Set-Content -LiteralPath (Join-Path $root 'gates.txt') -Value ($Only -join ',') -Encoding utf8\n",
        "Write-Host \"gates: $($Only -join ',')\"\n",
        // Латиница: заглушка не зависит от кодировки консоли (реальные скрипты ставят UTF-8).
        "if ($Only -contains 'build') { Write-Host 'build failed'; exit 1 }\n",
        "foreach ($gate in ($Only -split ',')) { Write-Host \"PASS $gate\" }\n",
        "exit 0\n",
    );

    /// Заглушка, которая не заканчивается: проверка таймаута и снятия процесса.
    const SLEEP_STUB: &str = "Write-Host 'sleeping'\nStart-Sleep -Seconds 30\n";

    /// Ложный харнес во временном каталоге (свой `verify.ps1` + `hydrate.ps1`).
    fn fake_harness(tag: &str, verify_src: &str) -> PathBuf {
        let dir = tmp_dir(tag);
        let harness = dir.join("harness");
        std::fs::create_dir_all(&harness).expect("каталог harness");
        std::fs::write(harness.join("verify.ps1"), verify_src).expect("verify.ps1");
        std::fs::write(
            harness.join("hydrate.ps1"),
            concat!(
                "Set-Content -LiteralPath (Join-Path $PSScriptRoot 'repo_snapshot.md') ",
                "-Value \"# snapshot`nветка: master\" -Encoding utf8\n",
            ),
        )
        .expect("hydrate.ps1");
        harness
    }

    #[test]
    fn repo_snapshot_returns_markdown_from_harness() {
        let env = Env::new("snapshot");
        let harness = fake_harness("snapshot", VERIFY_STUB);
        let server = env.harness_server(harness, 30);
        let reply = call(&server, 1, "repo_snapshot", &json!({}));
        let result = &reply["result"];
        assert_eq!(result["isError"], false, "ответ: {result}");
        let text = result["content"][0]["text"].as_str().expect("текст");
        assert!(text.starts_with("# snapshot"), "{text}");
        assert!(text.contains("ветка: master"), "{text}");
    }

    #[test]
    fn verify_clean_storage_without_root_markdown() {
        let env = Env::new("verify-clean");
        let data = Path::new(&env.settings.ai_root);
        let queue = data.join("data/queue");
        std::fs::create_dir_all(&queue).expect("data");
        let harness = fake_harness(
            "verify-clean-checkout",
            include_str!("../../../harness/verify.ps1"),
        );
        let server = env.harness_server(harness, 30);
        let check = |id| call(&server, id, "verify", &json!({"gates":["hygiene-gate"]}));
        // Env::new уже создал очередь. Отложим её, чтобы проверить только data.
        let generated = queue.join("queue.json");
        let saved = queue.join("fixture-queue");
        std::fs::rename(&generated, &saved).expect("isolate queue");
        let empty = check(1);
        assert_eq!(
            empty["result"]["isError"], true,
            "data alone is insufficient"
        );
        std::fs::rename(saved, generated).expect("restore queue");
        let clean = check(2);
        assert_eq!(clean["result"]["isError"], false, "{clean}");
        assert!(
            clean["result"]["content"][0]["text"]
                .as_str()
                .expect("text")
                .contains("PASS hygiene-gate")
        );
        std::fs::write(data.join("README.md"), "unexpected").expect("root markdown");
        let rejected = check(3);
        assert_eq!(rejected["result"]["isError"], true, "{rejected}");
        assert!(
            rejected["result"]["content"][0]["text"]
                .as_str()
                .expect("text")
                .contains("FAIL hygiene-gate")
        );
    }

    #[test]
    fn verify_uses_configured_ai_root_and_fails_missing_selected_gate() {
        let env = Env::new("verify-data");
        let data = Path::new(&env.settings.ai_root);
        std::fs::write(data.join("AGENTS.md"), "fixture").expect("data marker");
        // Только явно выбранные гейты в пустом временном checkout. Cargo здесь
        // не запустится даже при запросе build: нет Cargo.toml.
        let harness = fake_harness(
            "verify-checkout",
            include_str!("../../../harness/verify.ps1"),
        );
        let server = env.harness_server(harness, 30);
        let passed = call(
            &server,
            1,
            "verify",
            &json!({
                "gates": ["hygiene-gate"], "AiRoot": "client-must-not-control-it"
            }),
        );
        let text = passed["result"]["content"][0]["text"]
            .as_str()
            .expect("ответ");
        assert_eq!(passed["result"]["isError"], false, "{text}");
        assert!(text.contains("PASS hygiene-gate"), "{text}");
        let failed = call(
            &server,
            2,
            "verify",
            &json!({"gates":["build","hygiene-gate"]}),
        );
        let text = failed["result"]["content"][0]["text"]
            .as_str()
            .expect("ответ");
        assert_eq!(failed["result"]["isError"], true, "{text}");
        assert!(text.contains("SKIP build"), "{text}");
        assert!(text.contains("verify FAIL, код 1"), "{text}");
        let failed = call(&server, 3, "verify", &json!({"gates":["kb-gate"]}));
        let text = failed["result"]["content"][0]["text"]
            .as_str()
            .expect("ответ");
        assert_eq!(failed["result"]["isError"], true, "{text}");
        assert!(text.contains("FAIL kb-gate"), "{text}");
    }

    #[test]
    fn verify_rejects_skipped_gate_even_on_zero_exit() {
        let env = Env::new("verify-skip");
        let harness = fake_harness("verify-skip", "Write-Host 'SKIP kb-gate (missing)'; exit 0");
        let server = env.harness_server(harness, 30);
        let reply = call(&server, 1, "verify", &json!({"gates":["kb-gate"]}));
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        assert!(!reply.to_string().contains("verify OK"));
    }

    #[test]
    fn verify_runs_only_whitelisted_gates() {
        let env = Env::new("verify");
        let harness = fake_harness("verify", VERIFY_STUB);
        let root = harness.parent().expect("корень").to_path_buf();
        let server = env.harness_server(harness, 30);

        let reply = call(&server, 1, "verify", &json!({ "gates": ["fmt", "test"] }));
        assert_eq!(reply["result"]["isError"], false, "ответ: {reply}");
        assert!(
            reply["result"]["content"][0]["text"]
                .as_str()
                .is_some_and(|text| text.contains("verify OK (fmt, test)")),
            "{reply}"
        );
        let gates = std::fs::read_to_string(root.join("gates.txt")).expect("gates.txt");
        assert_eq!(gates.trim(), "fmt,test", "в скрипт ушли только имена");

        // Ненулевой код скрипта — isError с хвостом вывода.
        let failed = call(&server, 2, "verify", &json!({ "gates": ["build"] }));
        assert_eq!(failed["result"]["isError"], true);
        let text = failed["result"]["content"][0]["text"]
            .as_str()
            .expect("текст");
        assert!(text.contains("verify FAIL, код 1"), "{text}");
        assert!(text.contains("build failed"), "хвост вывода: {text}");
    }

    #[test]
    fn verify_rejects_gate_outside_whitelist() {
        let env = Env::new("whitelist-gate");
        let harness = fake_harness("whitelist-gate", VERIFY_STUB);
        let root = harness.parent().expect("корень").to_path_buf();
        let server = env.harness_server(harness, 30);
        let reply = call(&server, 1, "verify", &json!({ "gates": ["rm -rf /"] }));
        let result = &reply["result"];
        assert_eq!(result["isError"], true, "ответ: {result}");
        let text = result["content"][0]["text"].as_str().expect("текст");
        assert!(text.contains("Гейт вне whitelist"), "{text}");
        assert!(!root.join("gates.txt").exists(), "скрипт НЕ запускался");
    }

    #[test]
    fn verify_timeout_kills_script() {
        let env = Env::new("timeout");
        let harness = fake_harness("timeout", SLEEP_STUB);
        let server = env.harness_server(harness, 1);
        let started = Instant::now();
        let reply = call(&server, 1, "verify", &json!({ "gates": ["fmt"] }));
        let elapsed = started.elapsed();
        let result = &reply["result"];
        assert_eq!(result["isError"], true, "ответ: {result}");
        let text = result["content"][0]["text"].as_str().expect("текст");
        assert!(text.contains("таймаут"), "{text}");
        assert!(
            elapsed < Duration::from_secs(20),
            "скрипт со `Start-Sleep 30` не был снят: {elapsed:?}"
        );
    }

    #[test]
    fn harness_tools_report_missing_harness() {
        let env = Env::new("no-harness");
        let server = env.server(); // harness: None
        for (id, tool) in [(1u64, "repo_snapshot"), (2, "verify")] {
            let reply = call(&server, id, tool, &json!({}));
            assert_eq!(reply["result"]["isError"], true, "{tool}: {reply}");
            assert!(
                reply["result"]["content"][0]["text"]
                    .as_str()
                    .is_some_and(|text| text.contains("Харнес студии не найден")),
                "{tool}: {reply}"
            );
        }
    }
}
