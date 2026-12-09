//! MCP-сервер студии (задача 7.5, фаза 7): stdio JSONL, JSON-RPC 2.0 — паритет C#
//! `Mcp.cs:135–166`. Команда `aistudio-rs mcp` (studio-cli) запускает [`McpServer::serve`].
//!
//! Мост — ТОНКИЙ адаптер к живому демону по HTTP (D-P7-4): сам он ничего не пишет в
//! `queue.json` и не строит `Job` — `BuildJob` и очередь остаются на сервере (7.4).
//! Демон не поднят — `--no-window` в фоне и опрос `/api/health` (Mcp.cs:321–328);
//! `Origin` обязателен (D-P7-2 — Rust строже C#).
//!
//! Скоуп D-P7-5 — три инструмента из 13 паритет-инструментов C# (parity-map:61):
//! `generate`, `queue_status`, `cancel`. Остальные 10 — волна 2: `pc_health`/
//! `whats_running`/`free_pc` требуют daemon-эндпоинтов поверх studio-proc (api НЕ может
//! звать proc, decisions:85–87); `review_*`/`voices_*`/`dict_add`/`recent_files` — отложенные
//! домен-модули Reviews/Voices/Dict/Gallery.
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

use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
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
const VERIFY_GATES: [&str; 16] = [
    "fmt",
    "clippy",
    "build",
    "test",
    "ui-headless",
    "selftest",
    "orphans",
    "hex-gate",
    "size-gate",
    "skills-gate",
    "hygiene-gate",
    "paths-gate",
    "status-gate",
    "deny-gate",
    "routes-gate",
    "e2e-phase7",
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
    fn ok(text: String) -> Self {
        Self {
            text,
            is_error: false,
        }
    }

    fn error(text: String) -> Self {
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
    /// Путь к `aistudio-rs`: демон не поднят → `--no-window` (Mcp.cs:325). `None` — не
    /// поднимать (тесты).
    exe: Option<PathBuf>,
    /// Каталог `harness` студии (7.8) — найден от exe/рабочего каталога. `None` — харнеса
    /// нет (портативный exe): харнес-инструменты отвечают isError.
    harness: Option<PathBuf>,
    /// Таймаут harness-скриптов — [`Settings::harness_timeout_sec`] (числа из конфига).
    harness_timeout: Duration,
    /// Слой охраны (7.9): watchdog повторов, политика разрешений, журнал аудита.
    guard: Guard,
    /// Имя клиента из `initialize` (`clientInfo.name`) — столбец «кто» в аудите.
    client: Mutex<String>,
}

impl McpServer {
    /// Сервер по настройкам студии: порт/таймаут — из конфига, рецепты — с диска.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        let path = settings.app_dir().join("recipes.json");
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
            harness_timeout: Duration::from_secs(secs),
            guard: Guard::new(settings),
            client: Mutex::new("mcp".to_string()),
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
    pub fn serve<R: BufRead, W: Write>(&self, input: R, mut output: W) -> io::Result<()> {
        for line in input.lines() {
            let line = line?;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(line) {
                Ok(msg) => self.handle(&msg),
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

    /// Одно сообщение → строка ответа (`None` — уведомление).
    fn handle(&self, msg: &Value) -> Option<String> {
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
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "ai-studio", "version": "1.0" },
                "instructions": INSTRUCTIONS,
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools() })),
            "tools/call" => self.call(&params),
            _ => Err(RpcError::new(-32601, "Method not found")),
        };
        Some(match reply {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
            Err(err) => error_response(&id, &err),
        })
    }

    /// `tools/call`: имя инструмента + аргументы → [`ToolResult`].
    fn call(&self, params: &Value) -> Result<Value, RpcError> {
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
            // У MCP нет запроса сервер → клиент (7.9): политика ask здесь работает как never —
            // в аудите видно, что разрешение не спрашивалось (TODO волны 2 — elicitation).
            self.guard.note("mcp", &actor, name, "ask_without_channel");
        }
        // Харнес-инструменты демон НЕ нужны: очередь не трогается. Генерация/очередь — нужен.
        let result = match name {
            "repo_snapshot" => self.repo_snapshot(),
            "verify" => self.verify(args),
            "generate" | "queue_status" | "cancel" => {
                if let Err(why) = self.ensure_daemon() {
                    return Ok(ToolResult::error(why).json());
                }
                match name {
                    "generate" => self.generate(args),
                    "queue_status" => self.queue_status(args),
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

        let (status, resp) = self
            .api
            .post_json("/api/run", &Value::Object(payload))
            .map_err(|err| format!("Ошибка: {err}"))?;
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

    /// `verify` → `harness/verify.ps1 [-Only <гейты>]`: весь прогон или выбранные гейты.
    fn verify(&self, args: &Map<String, Value>) -> Result<String, String> {
        let gates = verify_gates(args)?;
        let (harness, _) = self.harness_dirs()?;
        let mut extra: Vec<String> = Vec::new();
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
            Ok(format!("verify OK ({scope})\n{tail}"))
        } else {
            Err(format!(
                "verify FAIL, код {code} ({scope})\n{tail}\nполный лог: logs/verify.log"
            ))
        }
    }

    /// `tools/list` — три инструмента D-P7-5 + два харнеса (7.8); enum рецептов — из recipes.json.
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
        json!([
            {
                "name": "generate",
                "description": "Сгенерировать фото/видео/голос локально через AI Studio (общая очередь, одна генерация на ПК). \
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
                "description": "Очередь AI Studio: что идёт, что готово (с путями файлов). id — конкретная задача.",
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

/// Строка задачи в ответе `queue_status`. C# (Mcp.cs:199–208) показывает процент/этап/
/// остаток — их даёт движковый воркер (G8, не реализован): здесь статус/тема/файлы.
fn row_line(row: &Value) -> String {
    let get = |key: &str| row.get(key).and_then(Value::as_str).unwrap_or("");
    let id = get("id");
    let group = get("group");
    let topic = get("topic");
    let title = get("recipe_title");
    let name = if title.is_empty() { topic } else { title };
    match get("status") {
        "running" => format!("{id} идёт · {name} [{group}]{}", steps(row)),
        "waiting" => format!("{id} ждёт ▶ владельца · {name} [{group}]{}", steps(row)),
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
        std::fs::create_dir_all(dir.join("app")).expect("временный каталог");
        dir
    }

    /// Живой контур: settings + recipes + очередь владельца + HTTP-сервер 7.3 на
    /// ephemeral-порту (тесты НЕ трогают 8191).
    struct Env {
        settings: Settings,
        addr: SocketAddr,
        // Фасад держит очередь; тест проверяет её через `queue_file()` (как владелец).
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
                _facade: facade,
            }
        }

        fn server(&self) -> McpServer {
            McpServer {
                api: Client::at(self.addr, &self.settings),
                recipes: vec![("photo".to_string(), "Фото".to_string())],
                exe: None,
                harness: None,
                harness_timeout: Duration::from_secs(5),
                guard: Guard::with(guard::Policy::Never, 100, Duration::from_secs(60), None),
                client: Mutex::new("test".to_string()),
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
                harness_timeout: Duration::from_secs(timeout_sec),
                guard: Guard::with(guard::Policy::Never, 100, Duration::from_secs(60), None),
                client: Mutex::new("test".to_string()),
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
        assert_eq!(replies[0]["result"]["serverInfo"]["name"], "ai-studio");
        assert_eq!(replies[1]["result"], json!({}));
        assert_eq!(replies[2]["error"]["code"], -32601);
        assert_eq!(
            replies[3]["error"]["code"], -32700,
            "битая строка — parse error"
        );
        assert!(replies[3]["id"].is_null());
    }

    #[test]
    fn tools_list_has_three_phase7_tools() {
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
                "repo_snapshot",
                "verify"
            ],
            "D-P7-5 (три) + харнес 7.8 (два)"
        );
        let verify = &tools[4];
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
        "param([string[]]$Only)\n",
        "$root = Split-Path $PSScriptRoot -Parent\n",
        "New-Item -ItemType Directory -Force (Join-Path $root 'logs') | Out-Null\n",
        "Set-Content -LiteralPath (Join-Path $root 'gates.txt') -Value ($Only -join ',') -Encoding utf8\n",
        "Write-Host \"gates: $($Only -join ',')\"\n",
        // Латиница: заглушка не зависит от кодировки консоли (реальные скрипты ставят UTF-8).
        "if ($Only -contains 'build') { Write-Host 'build failed'; exit 1 }\n",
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
