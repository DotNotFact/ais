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
//! Безопасность: аргументы инструмента проходят WHITELIST (см. [`GENERATE_ARGS`]) —
//! произвольные ключи клиента в `POST /api/run` НЕ попадают (нельзя задать `force`,
//! `promptFile`, `project` в обход UI). `text_file`/`extra_file` песочничит `BuildJob`
//! на сервере (Р29, Mcp.cs:191); `prompt_file` в MCP НЕТ (parity-map:48).

use std::fmt::Write as _;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use serde_json::{Map, Value, json};
use studio_core::Settings;

use crate::http::Client;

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
        Self {
            api: Client::new(settings),
            recipes,
            exe: std::env::current_exe().ok(),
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
        if let Err(why) = self.ensure_daemon() {
            return Ok(ToolResult::error(why).json());
        }
        let result = match name {
            "generate" => self.generate(args),
            "queue_status" => self.queue_status(args),
            "cancel" => self.cancel(args),
            other => {
                return Ok(ToolResult::error(format!("Нет такого инструмента: {other}")).json());
            }
        };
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

    /// `tools/list` — три инструмента D-P7-5; enum рецептов — из recipes.json.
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
        ])
    }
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

/// encodeURIComponent для query-параметра (id — 8 hex, но клиент не верит на слово).
fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(*b));
            }
            _ => {
                // write! в String не падает (fmt::Write); ошибка невозможна — не Result.
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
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
        assert_eq!(names, ["generate", "queue_status", "cancel"], "D-P7-5");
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
}
