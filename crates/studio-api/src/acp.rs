//! ACP-адаптер студии (задача 7.6, фаза 7): stdio JSONL, JSON-RPC 2.0, протокол ACP v1
//! (stable, agentclientprotocol.com). Команда `ais acp` (studio-cli) запускает
//! [`AcpServer::serve`].
//!
//! Роли: AIS — АГЕНТ, внешний клиент (Orca/Zed/Cursor) — КЛИЕНТ. Транспорт —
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
//! - `initialize` → `protocolVersion: "1"`, `agentCapabilities` (`loadSession: true`,
//!   `promptCapabilities` без image/audio/embeddedContext, `mcpCapabilities` без http/sse,
//!   пустые `sessionCapabilities`), `agentInfo`, `authMethods: []` (авторизации нет —
//!   локальная студия). До `initialize` прочие запросы → `-32600` (кроме `ping`).
//! - `session/new` → `{sessionId}`. `cwd` обязателен, абсолютный и внутри песочницы
//!   (`AiRoot` — паритет MCP `text_file`). `mcpServers` непустой → `-32602`: запуск
//!   произвольных процессов из клиентского запроса — поверхность атаки.
//!   `_meta.recipe` — рецепт сессии (по умолчанию [`DEFAULT_RECIPE`]).
//! - `session/load` → `{}` (пустой результат). Параметры — как `session/new`
//!   (`cwd` валидируется той же проверкой песочницы, непустой `mcpServers` → `-32602`),
//!   плюс `sessionId` сохранённой сессии. Транскрипт читается с диска (см. «Персистентность
//!   сессий» ниже): сессия восстанавливается в память, а события хода пересылаются клиенту
//!   уведомлениями `session/update` в исходном порядке — пользовательские сообщения как
//!   `user_message_chunk`, агентские чанки и `tool_call` — дословно теми же update-объектами,
//!   что шли в live-ходе. Финального ответа хода в replay нет (load отвечает `{}`).
//!   Отсутствует файл сессии → `-32602` «Session not found: \<id\>»; `cwd` не совпал с
//!   сохранённым → `-32602` с текстом о несовпадении. Повторный load уже загруженной в
//!   память сессии — идемпотентный `{}` без повторного replay.
//! - `session/prompt` → `{stopReason}`. Поблочно: `text` → текст задачи, `resource_link`
//!   (путь `file://`, внутри песочницы; первая картинка → `image`) → вход задачи.
//!   Семантика хода — ВАРИАНТ 1 плана: задача встаёт в очередь, ответ `end_turn` сразу
//!   (правило 4 — ▶ нажимает владелец); статусы хода — уведомления `session/update`
//!   (`agent_message_chunk`, `tool_call`). `refusal` — отказ `BuildJob` (текст дословно),
//!   `cancelled` — отмена сессии, `max_tokens`/`max_turn_requests` не выдаются.
//! - `session/cancel` — УВЕДОМЛЕНИЕ (не запрос): отменяет последнюю задачу сессии
//!   (`POST /api/queue/cancel`) и помечает сессию отменённой — ход, который начнётся или
//!   ещё не ответил, закроется `stopReason: "cancelled"`, а не ошибкой. Если ход в этот
//!   момент ждёт разрешения (`session/request_permission`), ожидание прерывается
//!   немедленно (поллинг флага отмены): исход — тот же fail-closed `refusal`, что и по
//!   таймауту, но без ожидания капа (аудит: `permission_cancelled`).
//!
//! Ошибки: `-32700` битый JSON, `-32600` не объект/неизвестное состояние (до
//! `initialize`), `-32601` неизвестный метод, `-32602` параметры (cwd, prompt, sessionId;
//! включая «Session not found» у `session/load`), `-32603` транспорт демона.
//!
//! Персистентность сессий (остаток 7.6): транскрипт каждой сессии — append-only JSONL в
//! `<AiRoot>/logs/acp-sessions/<sessionId>.jsonl` (каталог — [`crate::guard::logs_dir`] от
//! `AiRoot`, как `acp-permissions.json`; одна строка — одно JSON-событие):
//!
//! - `{"type":"session_new","cwd":…,"recipe":…}` — первая строка файла (пишется с
//!   усечением при `session/new`, чтобы переиспользованный id не смешивал транскрипты);
//! - `{"type":"user_prompt","text":…,"image":…}` — разобранный ход клиента (тексты блоков
//!   после [`prompt_text`]; `image` — путь первой картинки или `null`);
//! - `{"type":"update","update":{…}}` — update-объект ровно как отправлялся клиенту в
//!   live-ходе (`agent_message_chunk` / `tool_call`); replay шлёт его дословно;
//! - `{"type":"turn_end","stopReason":…}` — исход хода (`end_turn`/`refusal`/`cancelled`);
//!   в replay не уходит (это был ответ на запрос, не уведомление).
//!
//! Запись — best-effort: сбой диска не ломает ход, причина пишется в stderr (stdout —
//! только протокол). Счётчик id при старте продолжает номера существующих файлов, чтобы
//! перезапуск агента не переиспользовал id сохранённой сессии.
//!
//! Охрана вызовов (задача 7.9, общая с MCP/HTTP — [`crate::guard`]):
//!
//! - `session/prompt` защищён watchdog'ом: тот же текст задачи `N` раз за окно (`Settings::watchdog_repeat_limit`/`watchdog_window_sec`) → `refusal` с объяснением (зациклевший клиент очереди не засыпает).
//! - Политика `ToolPolicy`: `ask` (по умолчанию) — перед постановкой задачи агент спрашивает клиента `session/request_permission` (`allow_once`/`allow_always`/`reject_once`/`reject_always`), нет ответа за `Settings::acp_permission_timeout_sec` — отказ (fail-closed); `never` — без вопросов; `deny` — отказ без вопроса.
//! - `allow_always` ПЕРСИСТЕНТЕН (TODO 7.9): ключ решения сегодня — [`Session::allowed`]
//!   (bool без привязки к тексту задачи, рецепту или id сессии), ровно он и пишется в
//!   `<AiRoot>/logs/acp-permissions.json` записью `{channel:"acp", action:"prompt",
//!   scope:"always"}`. Место консистентно с журналом охраны: `guard` уже держит
//!   `audit.jsonl`/`incidents.jsonl` в `<AiRoot>/logs` (путь — `crate::guard::logs_dir`
//!   от `AiRoot` из настроек, не хардкод) — правила лежат рядом, владелец видит и может
//!   удалить их тем же способом. Загрузка — при создании [`AcpServer`]; запись — в момент
//!   ответа `allow_always`, атомарно (`.tmp` → rename, как `wishlist` в этом крейте).
//!   Невалидный файл → пустой набор правил + строка в аудите, адаптер не падает.
//! - Побочные запросы агента (этот — единственный) идут с СОБСТВЕННЫМИ id (счётчик [`AcpServer`]); ответы клиента (сообщение без `method`) доставляются ожидающему ходу по id, а не считаются запросами.
//! - Каждое решение и исход — строка в `<AiRoot>/logs/audit.jsonl` (кто = id сессии, когда, действие, исход).
//!
//! Расширяемость — `_meta` (клиент), методы с префиксом `_` не поддерживаются в baseline.
//!
//! Отклонение от спецификации (зафиксировано в отчёте 7.6): `session/cancel` обрабатывается
//! в потоке чтения, запросы — в своих потоках (так отмена приходит во время хода), но сам
//! ход — постановка в очередь без ожидания движка, поэтому окно «отмена во время хода»
//! короткое — КРОМЕ ожидания разрешения: оно длинное (кап из настроек) и прерывается
//! отменой немедленно (см. выше). Длинный ход (ожидание результата) — вариант 2, отложен (TODO.md).

use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use studio_core::Settings;

use crate::endpoints::percent_decode;
use crate::http::{Client, url_encode};

/// Версия протокола ACP (v1 — stable; v2 — Preview, не реализуется в baseline).
pub const PROTOCOL_VERSION: &str = "1";

/// Имя агента в `initialize` (`agentInfo.name`).
const AGENT_NAME: &str = "ais";

/// Рецепт сессии по умолчанию: ACP не несёт рецепта — студия ставит фото.
const DEFAULT_RECIPE: &str = "photo";

/// Расширения файлов, которые уходят в payload как `image` (правка/оживление кадра).
const IMAGE_EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Файл персистентных правил `allow_always` (TODO 7.9) — рядом с журналом охраны
/// (`audit.jsonl`/`incidents.jsonl` в `<AiRoot>/logs`, [`crate::guard::logs_dir`]).
const PERMISSIONS_FILE: &str = "acp-permissions.json";

/// Подкаталог транскриптов сессий внутри `<AiRoot>/logs`: `<sessionId>.jsonl`
/// (формат — модуль-документация, раздел «Персистентность сессий»).
const SESSIONS_DIR: &str = "acp-sessions";

/// Канал/действие единственного вопроса разрешений ACP (вызовы `guard.note`/`check`
/// в `session_prompt`/`permission_refusal`) и scope персистентного правила: ровно
/// тот ключ, который сегодня несёт `Session.allowed` (действие `prompt` без
/// привязки к тексту, рецепту или сессии).
const PERMISSION_CHANNEL: &str = "acp";
const PERMISSION_ACTION: &str = "prompt";
const PERMISSION_SCOPE_ALWAYS: &str = "always";

/// Шаг поллинга ожидания разрешения: ожидание — не настройка студии, а внутренний
/// цикл опроса канала ответа + флага отмены сессии. Семантику не меняет (кап —
/// `Settings::acp_permission_timeout_sec`), только латентность отмены (≤ шаг).
const PERMISSION_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Одно персистентное правило разрешения (`allow_always`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PermissionRule {
    /// Канал входа (`acp`).
    channel: String,
    /// Действие (`prompt` — постановка задачи).
    action: String,
    /// Область действия правила (`always`).
    scope: String,
}

impl PermissionRule {
    /// Правило, которое пишет ответ `allow_always` (ровно ключ `Session.allowed`).
    fn always_prompt() -> Self {
        Self {
            channel: PERMISSION_CHANNEL.to_string(),
            action: PERMISSION_ACTION.to_string(),
            scope: PERMISSION_SCOPE_ALWAYS.to_string(),
        }
    }
}

/// Файл правил на диске: `{"rules": [ {channel, action, scope}, … ]}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PermissionRulesFile {
    #[serde(default)]
    rules: Vec<PermissionRule>,
}

/// Исход ожидания разрешения: ответ клиента, таймаут или отмена сессии.
#[derive(Debug)]
enum PermissionAnswer {
    /// Клиент ответил (`allow_once`/`allow_always`/`reject_*`/`error`/пусто).
    Answered(String),
    /// Нет ответа за кап из настроек (fail-closed: отказ).
    TimedOut,
    /// Пришёл `session/cancel` этой сессии, пока ждали (немедленный отказ).
    Cancelled,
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

/// Состояние ACP-сессии: рабочая папка клиента, рецепт, последняя задача, флаг отмены.
#[derive(Debug)]
struct Session {
    // Нормализованный `cwd` сессии в памяти не держим: он нужен только заголовком
    // транскрипта (`session_new`) и сверкой при `session/load` — оба раза читается с диска.
    /// Рецепт сессии (`_meta.recipe` в `session/new`, иначе [`DEFAULT_RECIPE`]).
    recipe: String,
    /// `session/cancel` пришёл: следующий/текущий ход закроется `cancelled`.
    cancelled: bool,
    /// id последней задачи — отмена по `session/cancel`.
    last_job: Option<String>,
    /// `allow_always` в разрешениях (7.9): следующие ходы сессии не спрашивают.
    /// Тот же ключ персистится в [`PermissionRule::always_prompt`] (TODO 7.9).
    allowed: bool,
}

/// ACP-адаптер: клиент живого демона + сессии + путь exe для автозапуска.
pub struct AcpServer {
    api: Client,
    /// Корень песочницы (`AiRoot`) — проверка `cwd` и путей `resource_link`.
    ai_root: String,
    /// Путь к `ais`: демон не поднят → `--no-window`. `None` — не поднимать (тесты).
    exe: Option<PathBuf>,
    sessions: Mutex<HashMap<String, Session>>,
    /// Счётчик id сессий (`acp-000001`).
    ids: AtomicU64,
    /// `initialize` был: до него прочие запросы → `-32600`.
    initialized: AtomicBool,
    /// Слой охраны (7.9): watchdog повторов, политика разрешений, журнал аудита.
    guard: crate::guard::Guard,
    /// Ответы клиента на НАШИ запросы (`session/request_permission`): id → канал.
    pending: Mutex<HashMap<u64, std::sync::mpsc::Sender<Value>>>,
    /// Счётчик id наших запросов (пространства id сторон независимы — JSON-RPC).
    next_request: AtomicU64,
    /// Ожидание ответа на разрешение — `Settings::acp_permission_timeout_sec`.
    permission_timeout: std::time::Duration,
    /// Файл персистентных `allow_always` (`<AiRoot>/logs/acp-permissions.json`).
    permissions_file: PathBuf,
    /// Правила из файла, загруженные при создании сервера (переживают сессии и
    /// перезапуск агента; `allow_always` дописывает их атомарно на диск).
    permission_rules: Mutex<Vec<PermissionRule>>,
    /// Каталог транскриптов `<AiRoot>/logs/acp-sessions` — `session/load` читает оттуда,
    /// `session/new`/`session/prompt` туда append'ятся (best-effort, см. модуль-док).
    sessions_dir: PathBuf,
}

impl AcpServer {
    /// Сервер по настройкам студии: порт/таймаут и корень песочницы — из конфига.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        // Путь — от `AiRoot` из настроек через `guard::logs_dir` (рядом с аудитом
        // охраны), не хардкод: корень студии может быть не `D:\AI`.
        let permissions_file = permissions_path(&settings.ai_root);
        let (rules, load_warning) = load_permission_rules(&permissions_file);
        let sessions_dir = sessions_dir(&settings.ai_root);
        // Продолжить нумерацию id существующих транскриптов: иначе перезапуск дал бы
        // новой сессии id сохранённой — и `session/load` нашёл бы не тот файл.
        let next_id = initial_ids_counter(&sessions_dir);
        let guard = crate::guard::Guard::new(settings);
        let server = Self {
            api: Client::new(settings),
            ai_root: settings.ai_root.clone(),
            exe: std::env::current_exe().ok(),
            sessions: Mutex::new(HashMap::new()),
            ids: AtomicU64::new(next_id),
            initialized: AtomicBool::new(false),
            guard,
            pending: Mutex::new(HashMap::new()),
            next_request: AtomicU64::new(0),
            // Число — из конфига; неположительное значение не станет «ждать вечно».
            permission_timeout: Duration::from_secs(
                u64::try_from(settings.acp_permission_timeout_sec)
                    .unwrap_or(0)
                    .max(1),
            ),
            permissions_file,
            permission_rules: Mutex::new(rules),
            sessions_dir,
        };
        // Невалидный файл правил — пустой набор (не падаем), но след в аудите есть.
        if let Some(warning) = load_warning {
            server.guard.note(
                PERMISSION_CHANNEL,
                PERMISSION_CHANNEL,
                PERMISSION_ACTION,
                &format!("permission_rules_invalid:{warning}"),
            );
        }
        server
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
            // Ответ клиента на НАШ запрос (`session/request_permission`): нет `method` — это
            // не запрос к нам, а ответ; доставить ожидающему ходу.
            if msg.get("method").is_none() {
                self.route_response(&msg);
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
            "session/load" => self.session_load(&params, out),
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
                // Сессии восстанавливаются `session/load` из транскриптов в
                // `<AiRoot>/logs/acp-sessions` (см. модуль-док).
                "loadSession": true,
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
        let full = self.validate_cwd(params)?;
        validate_mcp_servers(params)?;
        let recipe = params
            .get("_meta")
            .and_then(|meta| meta.get("recipe"))
            .and_then(Value::as_str)
            .filter(|key| !key.is_empty())
            .unwrap_or(DEFAULT_RECIPE)
            .to_string();
        let cwd = full.to_string_lossy().into_owned();
        let n = self.ids.fetch_add(1, Ordering::SeqCst) + 1;
        let session_id = format!("acp-{n:06x}");
        lock(&self.sessions).insert(
            session_id.clone(),
            Session {
                recipe: recipe.clone(),
                cancelled: false,
                last_job: None,
                allowed: false,
            },
        );
        // Первая строка транскрипта — с усечением: переиспользованный id (перезапуск с
        // уже удалённым каталогом и т.п.) не должен смешивать два транскрипта в один файл.
        self.write_session_header(&session_id, &cwd, &recipe);
        Ok(json!({ "sessionId": session_id }))
    }

    /// `cwd` из параметров: обязателен, абсолютен, внутри песочницы (`AiRoot`).
    /// Общий для `session/new` и `session/load` (паритет проверок дословно).
    fn validate_cwd(&self, params: &Value) -> Result<PathBuf, RpcError> {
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
        Ok(full)
    }

    /// `session/load`: восстановить сессию из транскрипта и replay'нуть события хода
    /// уведомлениями `session/update` в исходном порядке, затем пустой результат `{}`.
    ///
    /// Порядок проверок: `sessionId` → `cwd` (как `session/new`) → `mcpServers` → файл →
    /// совпадение `cwd` с сохранённым. Нет файла/нет заголовка `session_new` → `-32602`
    /// «Session not found: \<id\>». Replay: `user_prompt` → `user_message_chunk`,
    /// `update` → дословно, `turn_end` пропускается (ответа хода при load нет — по спеке
    /// load отвечает `{}` после всех уведомлений).
    fn session_load<W: Write>(&self, params: &Value, out: &Mutex<W>) -> Result<Value, RpcError> {
        let Some(session_id) = params
            .get("sessionId")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        else {
            return Err(RpcError::new(-32602, "Invalid params: sessionId"));
        };
        let full = self.validate_cwd(params)?;
        validate_mcp_servers(params)?;
        // Уже загружена в этом процессе: повторный load — `{}` без второго replay.
        if lock(&self.sessions).contains_key(session_id) {
            return Ok(json!({}));
        }
        let not_found = || RpcError::new(-32602, format!("Session not found: {session_id}"));
        let Some(path) = session_file_path(&self.sessions_dir, session_id) else {
            return Err(not_found());
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Err(not_found());
        };
        // Битые строки пропускаем (хвост мог оборваться на сбое записи); заголовок обязателен.
        let events: Vec<Value> = text
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .collect();
        let header = events
            .first()
            .filter(|event| event.get("type").and_then(Value::as_str) == Some("session_new"));
        let (Some(stored_cwd), Some(recipe)) = header.map_or((None, None), |header| {
            (
                header.get("cwd").and_then(Value::as_str),
                header.get("recipe").and_then(Value::as_str),
            )
        }) else {
            return Err(not_found());
        };
        if !same_path(&full, stored_cwd) {
            return Err(RpcError::new(
                -32602,
                format!(
                    "Invalid params: cwd не совпадает с сохранённой папкой сессии \
                     {session_id}: было «{stored_cwd}», запрошено «{}»",
                    full.display()
                ),
            ));
        }
        let last_job = events.iter().rev().find_map(|event| {
            event
                .get("update")
                .and_then(|update| update.get("toolCallId"))
                .and_then(Value::as_str)
                .map(str::to_string)
        });
        let recipe = recipe.to_string();
        lock(&self.sessions).insert(
            session_id.to_string(),
            Session {
                recipe,
                cancelled: false,
                last_job,
                allowed: false,
            },
        );
        // Номер загруженной сессии не должен переиспользоваться для новой в этом процессе.
        if let Some(n) = session_id
            .strip_prefix("acp-")
            .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        {
            self.ids.fetch_max(n, Ordering::SeqCst);
        }
        replay_transcript(out, session_id, &events);
        Ok(json!({}))
    }

    /// Записать заголовок транскрипта (`session_new`) с усечением файла (best-effort).
    fn write_session_header(&self, session_id: &str, cwd: &str, recipe: &str) {
        let event = json!({ "type": "session_new", "cwd": cwd, "recipe": recipe });
        let Some(path) = session_file_path(&self.sessions_dir, session_id) else {
            return;
        };
        if let Err(err) = write_session_event(&path, &event, true) {
            eprintln!(
                "acp: не создать транскрипт сессии {session_id} в {}: {err}",
                path.display()
            );
        }
    }

    /// Дописать событие в транскрипт сессии (best-effort): сбой диска — строка в stderr,
    /// ход не ломается (stdout — только протокол).
    fn append_session_event(&self, session_id: &str, event: &Value) {
        let Some(path) = session_file_path(&self.sessions_dir, session_id) else {
            return;
        };
        if let Err(err) = write_session_event(&path, event, false) {
            eprintln!(
                "acp: не записать событие сессии {session_id} в {}: {err}",
                path.display()
            );
        }
    }

    /// Отправить update-объект клиенту И записать его в транскрипт (live-половина replay:
    /// порядок уведомлений клиенту и строк в файле совпадает).
    fn notify<W: Write>(&self, out: &Mutex<W>, session_id: &str, update: &Value) {
        self.append_session_event(session_id, &json!({ "type": "update", "update": update }));
        send_update(out, session_id, update);
    }

    /// Текстовый чанк ассистента (`agent_message_chunk`) с записью в транскрипт.
    fn chunk<W: Write>(&self, out: &Mutex<W>, session_id: &str, text: &str) {
        self.notify(
            out,
            session_id,
            &json!({
                "sessionUpdate": "agent_message_chunk",
                "content": { "type": "text", "text": text },
            }),
        );
    }

    /// `session/prompt`: задача в очередь демона, ответ — `stopReason` (ВАРИАНТ 1).
    /// Обёртка дописывает `turn_end` в транскрипт по результату хода (replay его пропускает).
    fn session_prompt<W: Write>(&self, params: &Value, out: &Mutex<W>) -> Result<Value, RpcError> {
        let result = self.session_prompt_inner(params, out);
        if let Ok(value) = &result {
            if let (Some(session_id), Some(stop_reason)) = (
                params.get("sessionId").and_then(Value::as_str),
                value.get("stopReason").and_then(Value::as_str),
            ) {
                self.append_session_event(
                    session_id,
                    &json!({ "type": "turn_end", "stopReason": stop_reason }),
                );
            }
        }
        result
    }

    /// `POST /api/run` с объездом ask-гейта демона: при политике ask демон отвечает
    /// 202 + askId. Разрешение клиента уже получено выше по ходу (permission пройден) —
    /// подтверждаем pending и повторяем с `X-Ask-Id` (интеграция 13.12.2026, как MCP-мост).
    fn post_run_ask_retry(&self, payload: &Value) -> Result<(u16, Value), RpcError> {
        let (status, resp) = self
            .api
            .post_json("/api/run", payload)
            .map_err(|err| RpcError::new(-32603, err.to_string()))?;
        if status != 202 {
            return Ok((status, resp));
        }
        let Some(ask_id) = resp.get("askId").and_then(Value::as_str).map(str::to_owned) else {
            return Ok((status, resp));
        };
        let (rstatus, _) = self
            .api
            .post_json(
                "/api/ask/resolve",
                &json!({ "id": ask_id, "decision": "allow" }),
            )
            .map_err(|err| RpcError::new(-32603, err.to_string()))?;
        if rstatus != 200 {
            return Ok((status, resp));
        }
        self.api
            .post_json_with_header("/api/run", payload, "X-Ask-Id", &ask_id)
            .map_err(|err| RpcError::new(-32603, err.to_string()))
    }

    fn session_prompt_inner<W: Write>(
        &self,
        params: &Value,
        out: &Mutex<W>,
    ) -> Result<Value, RpcError> {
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
        // Ход разобран — в транскрипт до проверок охраны: replay должен показать и
        // отказанные/отменённые ходы, а не только дошедшие до очереди.
        self.append_session_event(
            session_id,
            &json!({ "type": "user_prompt", "text": text, "image": image }),
        );
        if cancelled {
            self.take_cancel(session_id);
            return Ok(json!({ "stopReason": "cancelled" }));
        }
        // Охрана вызовов (7.9): watchdog повторов + политика разрешений + аудит.
        let audit_args = json!({ "sessionId": session_id, "text": text, "image": image });
        let protected = crate::guard::is_protected("prompt");
        if let Err(block) = self
            .guard
            .check("acp", session_id, "prompt", &audit_args, protected)
        {
            self.chunk(out, session_id, &block.to_string());
            return Ok(json!({ "stopReason": "refusal" }));
        }
        if let Some(refusal) = self.permission_refusal(out, session_id)? {
            return Ok(refusal);
        }
        if let Err(why) = self.ensure_daemon() {
            return Err(RpcError::new(-32603, why));
        }
        let payload = job_payload(&recipe, &text, image, params.get("_meta"));
        let (status, resp) = self.post_run_ask_retry(&payload)?;
        let daemon_error = resp
            .get("error")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty());
        // Ошибки демона (403/413/429/500/503) — настоящие ошибки RPC: клиент
        // должен видеть статус и причину, а не `refusal`. `refusal` — только
        // отказ BuildJob: HTTP 409 (контракт /api/run) либо 200 с текстом
        // ошибки. Раньше `error` проверялся ПЕРЕД статусом, и любая ошибка
        // демона превращалась в отказ хода без причины (аудит 13.12.2026).
        if status != 200 && status != 409 {
            let suffix = daemon_error.map_or_else(String::new, |text| format!(": {text}"));
            return Err(RpcError::new(
                -32603,
                format!("демон вернул HTTP {status}{suffix}"),
            ));
        }
        if let Some(err) = daemon_error {
            // Отказ BuildJob — текст дословно клиенту, ход закрыт (не ошибка RPC).
            self.guard
                .record("acp", session_id, "prompt", &audit_args, "refused");
            self.chunk(out, session_id, err);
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
            self.chunk(out, session_id, "Отменено");
            return Ok(json!({ "stopReason": "cancelled" }));
        }
        self.chunk(
            out,
            session_id,
            &format!(
                "В очереди: id {job}, группа «{group}» — ждёт ▶ владельца во вкладке «Очередь»."
            ),
        );
        self.notify(
            out,
            session_id,
            &json!({
                "sessionUpdate": "tool_call",
                "toolCallId": job,
                "title": "Задача в очереди ais",
                "kind": "other",
                "status": "completed",
            }),
        );
        self.guard
            .record("acp", session_id, "prompt", &audit_args, "ok");
        Ok(json!({ "stopReason": "end_turn" }))
    }

    /// Спросить клиента, если политика `ask` (7.9).
    ///
    /// `Some(refusal)` — готовый ответ хода (`stopReason: refusal`); `None` — можно ставить
    /// задачу. Для политик `never`/`deny` и после `allow_always` вопроса нет.
    fn permission_refusal<W: Write>(
        &self,
        out: &Mutex<W>,
        session_id: &str,
    ) -> Result<Option<Value>, RpcError> {
        if !self.guard.needs_ask(true) || self.session_allows(session_id) {
            return Ok(None);
        }
        let refusal = json!({ "stopReason": "refusal" });
        match self.ask_permission(out, session_id)? {
            PermissionAnswer::Answered(ref option) if option == "allow_once" => {
                self.guard
                    .note("acp", session_id, "prompt", "permission_allow_once");
                Ok(None)
            }
            PermissionAnswer::Answered(ref option) if option == "allow_always" => {
                self.guard
                    .note("acp", session_id, "prompt", "permission_allow_always");
                self.remember_allow(session_id);
                Ok(None)
            }
            PermissionAnswer::Answered(option) => {
                self.guard.note(
                    "acp",
                    session_id,
                    "prompt",
                    &format!("permission_rejected:{option}"),
                );
                self.chunk(
                    out,
                    session_id,
                    &format!("Клиент не разрешил действие ({option}) — задача не поставлена."),
                );
                Ok(Some(refusal))
            }
            PermissionAnswer::TimedOut => {
                self.guard
                    .note("acp", session_id, "prompt", "permission_timeout");
                self.chunk(out, session_id, &crate::guard::Block::NoAnswer.to_string());
                Ok(Some(refusal))
            }
            PermissionAnswer::Cancelled => {
                // `session/cancel` посреди ожидания: ТОТ ЖЕ refusal-путь, что при
                // таймауте (fail-closed), но немедленный. Флаг отмены израсходован
                // этим ходом (`take_cancel`) — иначе следующий ход ложно закроется
                // `cancelled`; отличает исход только запись в аудите.
                self.take_cancel(session_id);
                self.guard
                    .note("acp", session_id, "prompt", "permission_cancelled");
                self.chunk(
                    out,
                    session_id,
                    "Ожидание разрешения отменено — задача не поставлена.",
                );
                Ok(Some(refusal))
            }
        }
    }

    /// Спросить клиента (`session/request_permission`, ACP v1).
    ///
    /// [`PermissionAnswer::Answered`] — ответ клиента (включая `"error"` — клиент вернул
    /// ошибку RPC); [`PermissionAnswer::TimedOut`] — не ответил за
    /// [`Settings::acp_permission_timeout_sec`] (fail-closed: отказ);
    /// [`PermissionAnswer::Cancelled`] — `session/cancel` этой сессии пришёл во время
    /// ожидания: цикл поллит флаг отмены каждые [`PERMISSION_POLL_INTERVAL`] и выходит
    /// сразу, не дожидаясь капа.
    fn ask_permission<W: Write>(
        &self,
        out: &Mutex<W>,
        session_id: &str,
    ) -> Result<PermissionAnswer, RpcError> {
        let id = self.next_request.fetch_add(1, Ordering::SeqCst) + 1;
        let tool_call = json!({
            "toolCallId": format!("prompt-{id}"),
            "title": "Постановка задачи в очередь ais",
            "kind": "other",
            "status": "pending",
        });
        let (sender, receiver) = std::sync::mpsc::channel();
        lock(&self.pending).insert(id, sender);
        let request = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "session/request_permission",
            "params": {
                "sessionId": session_id,
                "toolCall": tool_call,
                "options": [
                    { "optionId": "allow_once", "name": "Разрешить один раз", "kind": "allow_once" },
                    { "optionId": "allow_always", "name": "Разрешить всегда", "kind": "allow_always" },
                    { "optionId": "reject_once", "name": "Отклонить", "kind": "reject_once" },
                    { "optionId": "reject_always", "name": "Отклонить навсегда", "kind": "reject_always" }
                ]
            }
        });
        if let Err(err) = write_msg(out, &request) {
            lock(&self.pending).remove(&id);
            return Err(RpcError::new(-32603, err.to_string()));
        }
        // Поллинг короткими шагами до дедлайна из настроек: между шагами проверяем
        // флаг отмены сессии — `session/cancel` приходит в потоке чтения во время
        // этого ожидания и должен прерывать его сразу, а не по истечении капа.
        let deadline = Instant::now() + self.permission_timeout;
        loop {
            if self.session_cancelled(session_id) {
                lock(&self.pending).remove(&id);
                return Ok(PermissionAnswer::Cancelled);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                lock(&self.pending).remove(&id);
                return Ok(PermissionAnswer::TimedOut);
            }
            let step = remaining.min(PERMISSION_POLL_INTERVAL);
            match receiver.recv_timeout(step) {
                Ok(response) => {
                    if response.get("error").is_some() {
                        return Ok(PermissionAnswer::Answered("error".to_string()));
                    }
                    let option = response
                        .get("result")
                        .and_then(|result| result.get("outcome"))
                        .and_then(|outcome| outcome.get("optionId"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    return Ok(PermissionAnswer::Answered(option));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    lock(&self.pending).remove(&id);
                    return Ok(PermissionAnswer::TimedOut);
                }
            }
        }
    }

    /// Доставить ответ клиента на наш запрос (`session/request_permission`) по id.
    fn route_response(&self, msg: &Value) {
        let Some(id) = msg.get("id").and_then(Value::as_u64) else {
            return;
        };
        if let Some(sender) = lock(&self.pending).remove(&id) {
            let _ = sender.send(msg.clone());
        }
    }

    /// Разрешение уже есть: `allow_always` этой сессии ИЛИ персистентное правило
    /// `acp/prompt/always` (загружено при создании сервера — переживает перезапуск).
    fn session_allows(&self, session_id: &str) -> bool {
        let in_session = lock(&self.sessions)
            .get(session_id)
            .is_some_and(|session| session.allowed);
        in_session || lock(&self.permission_rules).contains(&PermissionRule::always_prompt())
    }

    /// Запомнить `allow_always`: в сессию (быстрый путь) и в персистентные правила
    /// с атомарной записью на диск. Сбой диска ход не ломает: правило остаётся в
    /// памяти до перезапуска, провал виден только строкой в аудите.
    fn remember_allow(&self, session_id: &str) {
        if let Some(session) = lock(&self.sessions).get_mut(session_id) {
            session.allowed = true;
        }
        let rule = PermissionRule::always_prompt();
        let snapshot = {
            let mut rules = lock(&self.permission_rules);
            if !rules.contains(&rule) {
                rules.push(rule);
            }
            rules.clone()
        };
        if let Err(err) = save_permission_rules(&self.permissions_file, &snapshot) {
            self.guard.note(
                PERMISSION_CHANNEL,
                session_id,
                PERMISSION_ACTION,
                &format!("permission_rules_save_failed:{err}"),
            );
        }
    }

    /// Пришёл ли `session/cancel` этой сессии (флаг ставит поток чтения в `notification`).
    fn session_cancelled(&self, session_id: &str) -> bool {
        lock(&self.sessions)
            .get(session_id)
            .is_some_and(|session| session.cancelled)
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
/// ACP v1: URI процент-кодированы; клиенты (Zed/Cursor) кодируют не-ASCII пути
/// (кириллица и т.п.) — декодируем весь %XX-поток, а не только `%20` (баг-хант
/// 10.12.2026: раньше не-ASCII путь оставался литералом `%D0%9A…`, картинка
/// молча обнулялась на File.Exists).
fn file_uri_path(uri: &str) -> String {
    let rest = uri.strip_prefix("file://").unwrap_or(uri);
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    percent_decode(rest)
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

/// Replay транскрипта при `session/load`: события — уведомлениями `session/update`
/// в исходном порядке. `user_prompt` → `user_message_chunk` (текст; пустой текст с
/// картинкой → «Файл: \<путь\>»), `update` — дословно как шёл live, `session_new`/
/// `turn_end` пропускаются (ответа хода при load нет). Пишется напрямую, без записи
/// в файл: `notify`/`chunk` здесь не годятся — replay не должен дублировать транскрипт.
fn replay_transcript<W: Write>(out: &Mutex<W>, session_id: &str, events: &[Value]) {
    for event in events {
        match event.get("type").and_then(Value::as_str) {
            Some("user_prompt") => {
                let mut text = event
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if text.is_empty() {
                    if let Some(image) = event
                        .get("image")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        text = format!("Файл: {image}");
                    }
                }
                if !text.is_empty() {
                    send_update(
                        out,
                        session_id,
                        &json!({
                            "sessionUpdate": "user_message_chunk",
                            "content": { "type": "text", "text": text },
                        }),
                    );
                }
            }
            Some("update") => {
                if let Some(update) = event.get("update") {
                    send_update(out, session_id, update);
                }
            }
            _ => {}
        }
    }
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

/// Непустой `mcpServers` у `session/new`/`session/load` — запуск процесса по запросу
/// клиента, поверхность атаки: отказываем одинаково в обоих методах.
fn validate_mcp_servers(params: &Value) -> Result<(), RpcError> {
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
    Ok(())
}

/// Каталог транскриптов: `<AiRoot>/logs/acp-sessions` (тот же [`crate::guard::logs_dir`],
/// что у правил разрешений и журнала охраны).
fn sessions_dir(ai_root: &str) -> PathBuf {
    crate::guard::logs_dir(ai_root).join(SESSIONS_DIR)
}

/// Файл транскрипта сессии. `sessionId` приходит от клиента и становится именем файла —
/// допускаются только `[A-Za-z0-9_-]` (наши id — `acp-<hex>`): разделители/`..` отрезаны,
/// иначе load читал бы произвольные `<id>.jsonl` вне каталога сессий.
fn session_file_path(dir: &Path, session_id: &str) -> Option<PathBuf> {
    if session_id.is_empty()
        || !session_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return None;
    }
    Some(dir.join(format!("{session_id}.jsonl")))
}

/// Одна строка события транскрипта: `truncate` — заголовок при `session/new`, иначе append.
fn write_session_event(path: &Path, event: &Value, truncate: bool) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    }
    let line = format!("{event}\n");
    let write = || -> io::Result<()> {
        if truncate {
            std::fs::write(path, &line)
        } else {
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?;
            file.write_all(line.as_bytes())
        }
    };
    write().map_err(|err| err.to_string())
}

/// Стартовый счётчик id сессий: максимум номера существующих файлов `acp-<hex>.jsonl`
/// (нет каталога — 0). Перезапуск агента не переиспользует id сохранённой сессии.
fn initial_ids_counter(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_prefix("acp-")
                .and_then(|rest| rest.strip_suffix(".jsonl"))
                .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        })
        .max()
        .unwrap_or(0)
}

/// Совпадение путей с учётом Windows-регистра: нормализованные `full_path` равны либо
/// строково равны без учёта ASCII-регистра (клиент мог прислать другой регистр букв).
fn same_path(full: &Path, stored: &str) -> bool {
    full == studio_core::sandbox::full_path(stored)
        || full.to_string_lossy().eq_ignore_ascii_case(stored)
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

/// Путь файла правил: `<AiRoot>/logs/acp-permissions.json` — каталог берётся из
/// `crate::guard::logs_dir` (тот же, где журнал охраны), корень — `AiRoot` из
/// настроек студии; абсолютного хардкода нет.
fn permissions_path(ai_root: &str) -> PathBuf {
    crate::guard::logs_dir(ai_root).join(PERMISSIONS_FILE)
}

/// Загрузить правила разрешений: файла нет — пустой набор без предупреждения;
/// невалидный/нечитаемый — пустой набор + причина (вызывающий пишет её в аудит).
/// Адаптер из-за файла правил не падает никогда (fail-closed: спрашивать снова).
fn load_permission_rules(path: &Path) -> (Vec<PermissionRule>, Option<String>) {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let body = text.strip_prefix('\u{FEFF}').unwrap_or(text.as_str());
            match serde_json::from_str::<PermissionRulesFile>(body) {
                Ok(file) => (file.rules, None),
                Err(err) => (Vec::new(), Some(format!("{}: {err}", path.display()))),
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => (Vec::new(), None),
        Err(err) => (Vec::new(), Some(format!("{}: {err}", path.display()))),
    }
}

/// Атомарная запись правил: tmp-файл рядом, затем rename (как `wishlist` в этом
/// крейте: частичный файл никогда не виден читателю).
fn save_permission_rules(path: &Path, rules: &[PermissionRule]) -> Result<(), String> {
    let file = PermissionRulesFile {
        rules: rules.to_vec(),
    };
    let text = serde_json::to_string_pretty(&file).map_err(|err| err.to_string())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|err| err.to_string())?;
    std::fs::rename(&tmp, path).map_err(|err| err.to_string())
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
        std::fs::create_dir_all(dir.join("data")).expect("временный каталог");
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
                // Политика never: базовые тесты — про протокол, не про разрешения;
                // цикл запроса разрешения проверяется своим тестом на дуплексе.
                format!(
                    "{{ \"AiRoot\": \"{ai_root}\", \"DaemonPort\": 0, \"ToolPolicy\": \"never\" }}"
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
                dir,
                _facade: facade,
            }
        }

        fn server(&self) -> Arc<AcpServer> {
            self.server_with("never", 5, 100)
        }

        /// Сервер с политикой разрешений, таймаутом ответа и порогом watchdog.
        /// Правила `allow_always` грузятся с диска тем же путём, что в проде
        /// (`AcpServer::new`), — иначе тест «переживает пересоздание» ничего бы
        /// не проверял; аудит пишется в настоящий `<AiRoot>/logs`, как у `Guard::new`.
        fn server_with(
            &self,
            policy: &str,
            permission_timeout_sec: u64,
            repeat_limit: usize,
        ) -> Arc<AcpServer> {
            let permissions_file = permissions_path(&self.settings.ai_root);
            let (rules, load_warning) = load_permission_rules(&permissions_file);
            let guard = crate::guard::Guard::with(
                crate::guard::Policy::parse(policy),
                repeat_limit,
                Duration::from_secs(60),
                Some(crate::guard::logs_dir(&self.settings.ai_root)),
            );
            if let Some(warning) = load_warning {
                guard.note(
                    PERMISSION_CHANNEL,
                    PERMISSION_CHANNEL,
                    PERMISSION_ACTION,
                    &format!("permission_rules_invalid:{warning}"),
                );
            }
            Arc::new(AcpServer {
                api: Client::at(self.addr, &self.settings),
                ai_root: self.settings.ai_root.clone(),
                exe: None,
                sessions: Mutex::new(HashMap::new()),
                // Как в проде (`AcpServer::new`): номера id продолжаются от файлов
                // транскриптов на диске, иначе пересозданный сервер переиспользовал бы id.
                ids: AtomicU64::new(initial_ids_counter(&sessions_dir(&self.settings.ai_root))),
                initialized: AtomicBool::new(false),
                guard,
                pending: Mutex::new(HashMap::new()),
                next_request: AtomicU64::new(0),
                permission_timeout: Duration::from_secs(permission_timeout_sec),
                permissions_file,
                permission_rules: Mutex::new(rules),
                sessions_dir: sessions_dir(&self.settings.ai_root),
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
        assert_eq!(result["agentCapabilities"]["loadSession"], true);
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
        assert!(
            env.items().is_empty(),
            "resource_link вне песочницы: побочных файлов нет"
        );
    }

    /// Баг-хант 10.12.2026: ACP v1 URI процент-кодированы; клиенты (Zed/Cursor) кодируют
    /// не-ASCII пути. Раньше `file_uri_path` декодировал только `%20` — кириллический путь
    /// оставался литералом `%D0%9A…`, картинка молча обнулялась на File.Exists.
    #[test]
    fn file_uri_path_decodes_percent_encoded_non_ascii() {
        assert_eq!(
            file_uri_path("file:///D:/AI/output/%D0%9A%D0%BE%D1%82%D1%8B/x.png"),
            "D:/AI/output/Коты/x.png",
            "кириллица декодируется (было: литерал %D0%9A…)"
        );
        assert_eq!(
            file_uri_path("file:///D:/AI/my%20file.png"),
            "D:/AI/my file.png",
            "%20 по-прежнему пробел"
        );
        assert_eq!(
            file_uri_path("file:///D:/AI/x.png"),
            "D:/AI/x.png",
            "путь без кодировки — как есть"
        );
        assert_eq!(
            file_uri_path("file:///D:/AI/%zz.png"),
            "D:/AI/%zz.png",
            "кривой escape — литерал"
        );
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

    #[test]
    fn watchdog_stops_repeated_prompt() {
        let env = Env::new("loop");
        let cwd = env.cwd();
        let (mut reader, mut writer, handle) = spawn_duplex(env.server_with("never", 5, 2));
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        );
        assert_eq!(read_msg(&mut reader)["result"]["sessionId"], "acp-000001");
        // Ходы последовательные: зацикливание — это повтор, а не гонка потоков.
        let turn = |id: u64| {
            json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": { "sessionId": "acp-000001", "prompt": [
                    { "type": "text", "text": "нормальный текст задачи" } ] } })
        };
        let mut updates = Vec::new();
        for id in 3..=4u64 {
            send(&mut writer, &turn(id));
            loop {
                let msg = read_msg(&mut reader);
                if msg.get("method").is_some() {
                    updates.push(msg);
                    continue;
                }
                if msg.get("id").and_then(Value::as_u64) == Some(id) {
                    let expected = if id == 3 { "end_turn" } else { "refusal" };
                    assert_eq!(msg["result"]["stopReason"], expected, "{msg:?}");
                    break;
                }
            }
        }
        let watchdog_said = updates
            .iter()
            .filter_map(|msg| msg["params"]["update"]["content"]["text"].as_str())
            .any(|text| text.contains("watchdog"));
        assert!(watchdog_said, "объяснение клиенту: {updates:?}");
        assert_eq!(env.items().len(), 1, "второй вызов очередь не тронул");
        drop(reader);
        drop(writer);
        let _ = handle.join();
    }

    /// Дуплексный канал (loopback TCP): клиент отвечает ВО ВРЕМЯ запроса — так
    /// проверяется весь цикл `session/request_permission` (статичный `Cursor` — гонка).
    fn spawn_duplex(
        server: Arc<AcpServer>,
    ) -> (
        std::io::BufReader<std::net::TcpStream>,
        std::net::TcpStream,
        std::thread::JoinHandle<()>,
    ) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let client = std::net::TcpStream::connect(addr).expect("connect");
        // Без таймаута чтения сломанный сценарий (например, неотменённое ожидание)
        // вешал бы тест до капа всего прогона вместо красного assertion'а.
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("read timeout");
        let (server_side, _) = listener.accept().expect("accept");
        let reader = std::io::BufReader::new(server_side.try_clone().expect("clone"));
        let writer = server_side;
        let handle = std::thread::spawn(move || {
            let _ = server.serve(reader, writer);
        });
        (
            std::io::BufReader::new(client.try_clone().expect("clone")),
            client,
            handle,
        )
    }

    fn read_msg(reader: &mut std::io::BufReader<std::net::TcpStream>) -> Value {
        let mut line = String::new();
        reader.read_line(&mut line).expect("строка от сервера");
        assert!(!line.is_empty(), "сервер закрыл поток раньше ответа");
        serde_json::from_str(&line).unwrap_or_else(|err| panic!("не JSON: {line:?}: {err}"))
    }

    fn send(writer: &mut std::net::TcpStream, msg: &Value) {
        writeln!(writer, "{msg}").expect("запись клиента");
        writer.flush().expect("flush");
    }

    /// Рукопожатие + сессия + один ход по дуплексу. `answer` — тело `result` ответа на
    /// `session/request_permission` (`None` — молчать, как сломанный клиент).
    fn prompt_with_permission(server: Arc<AcpServer>, cwd: &str, answer: Option<&Value>) -> Value {
        let (mut reader, mut writer, handle) = spawn_duplex(server);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        );
        let session_id = read_msg(&mut reader)["result"]["sessionId"]
            .as_str()
            .expect("sessionId")
            .to_string();
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": { "sessionId": session_id, "prompt": [
                    { "type": "text", "text": "нормальный текст задачи" } ] } }),
        );
        let reply = loop {
            let msg = read_msg(&mut reader);
            if msg.get("method").and_then(Value::as_str) == Some("session/request_permission") {
                if let Some(answer) = answer {
                    send(
                        &mut writer,
                        &json!({ "jsonrpc": "2.0", "id": msg["id"].clone(), "result": answer }),
                    );
                }
                continue;
            }
            if msg.get("id").and_then(Value::as_u64) == Some(3) {
                break msg;
            }
        };
        // Оба конца клиента закрыть ДО join: иначе серверный `lines()` ждёт EOF вечно.
        drop(reader);
        drop(writer);
        let _ = handle.join();
        reply
    }

    #[test]
    fn ask_policy_asks_client_and_allow_once_queues() {
        let env = Env::new("perm-allow");
        let cwd = env.cwd();
        let reply = prompt_with_permission(
            env.server_with("ask", 5, 100),
            &cwd,
            Some(&json!({ "outcome": { "outcome": "selected", "optionId": "allow_once" } })),
        );
        assert_eq!(reply["result"]["stopReason"], "end_turn", "{reply:?}");
        assert_eq!(env.items().len(), 1, "разрешено — задача в очереди");
    }

    #[test]
    fn ask_policy_reject_answer_refuses() {
        let env = Env::new("perm-reject");
        let cwd = env.cwd();
        let reply = prompt_with_permission(
            env.server_with("ask", 5, 100),
            &cwd,
            Some(&json!({ "outcome": { "outcome": "selected", "optionId": "reject_once" } })),
        );
        assert_eq!(reply["result"]["stopReason"], "refusal", "{reply:?}");
        assert!(env.items().is_empty(), "отклонено — очередь пуста");
    }

    #[test]
    fn ask_policy_without_answer_is_refused_by_timeout() {
        let env = Env::new("perm-timeout");
        let cwd = env.cwd();
        // Молчащий клиент: 1 с ожидания → отказ (fail-closed), а не вечное ожидание.
        let reply = prompt_with_permission(env.server_with("ask", 1, 100), &cwd, None);
        assert_eq!(reply["result"]["stopReason"], "refusal", "{reply:?}");
        assert!(env.items().is_empty(), "нет ответа — очередь пуста");
    }

    #[test]
    fn allow_always_covers_next_turns_of_session() {
        let env = Env::new("perm-always");
        let cwd = env.cwd();
        let server = env.server_with("ask", 5, 100);
        let (mut reader, mut writer, handle) = spawn_duplex(server);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        );
        assert_eq!(read_msg(&mut reader)["result"]["sessionId"], "acp-000001");
        let turn = |id: u64| {
            json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": { "sessionId": "acp-000001", "prompt": [
                    { "type": "text", "text": "нормальный текст задачи" } ], "_meta": { "group": "Misc" } } })
        };
        // Первый ход: клиент разрешает навсегда.
        send(&mut writer, &turn(3));
        loop {
            let msg = read_msg(&mut reader);
            if msg.get("method").and_then(Value::as_str) == Some("session/request_permission") {
                send(
                    &mut writer,
                    &json!({ "jsonrpc": "2.0", "id": msg["id"].clone(),
                        "result": { "outcome": { "outcome": "selected", "optionId": "allow_always" } } }),
                );
                continue;
            }
            if msg.get("id").and_then(Value::as_u64) == Some(3) {
                assert_eq!(msg["result"]["stopReason"], "end_turn", "{msg:?}");
                break;
            }
        }
        // Второй ход: спрашивать больше не должны — ответ без запроса разрешения.
        send(&mut writer, &turn(4));
        loop {
            let msg = read_msg(&mut reader);
            assert_ne!(
                msg.get("method").and_then(Value::as_str),
                Some("session/request_permission"),
                "allow_always помнится в сессии: {msg:?}"
            );
            if msg.get("id").and_then(Value::as_u64) == Some(4) {
                assert_eq!(msg["result"]["stopReason"], "end_turn", "{msg:?}");
                break;
            }
        }
        assert_eq!(env.items().len(), 2, "оба хода в очереди");
        // Оба конца клиента закрыть ДО join: иначе серверный `lines()` ждёт EOF вечно.
        drop(reader);
        drop(writer);
        let _ = handle.join();
    }

    /// TODO 7.9: `session/cancel` во время ожидания разрешения прерывает его
    /// немедленно (тот же refusal-путь, что у таймаута, но не ждёт полный кап),
    /// а флаг отмены израсходован этим ходом — следующий ход спрашивает снова.
    #[test]
    fn cancel_during_permission_wait_refuses_immediately() {
        let env = Env::new("perm-cancel");
        let cwd = env.cwd();
        // Кап 5 с — отмена обязана вернуть ход заметно раньше.
        let (mut reader, mut writer, handle) = spawn_duplex(env.server_with("ask", 5, 100));
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        );
        assert_eq!(read_msg(&mut reader)["result"]["sessionId"], "acp-000001");
        let turn = |id: u64| {
            json!({ "jsonrpc": "2.0", "id": id, "method": "session/prompt",
                "params": { "sessionId": "acp-000001", "prompt": [
                    { "type": "text", "text": "нормальный текст задачи" } ] } })
        };
        send(&mut writer, &turn(3));
        // Дождаться запроса разрешения — ход теперь висит в ожидании ответа.
        loop {
            let msg = read_msg(&mut reader);
            if msg.get("method").and_then(Value::as_str) == Some("session/request_permission") {
                break;
            }
        }
        let started = Instant::now();
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "method": "session/cancel",
                "params": { "sessionId": "acp-000001" } }),
        );
        // На запрос разрешения НЕ отвечаем: ход обязан закрыться сам, быстро.
        loop {
            let msg = read_msg(&mut reader);
            if msg.get("id").and_then(Value::as_u64) == Some(3) {
                assert_eq!(msg["result"]["stopReason"], "refusal", "{msg:?}");
                break;
            }
        }
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(2),
            "отмена прервала ожидание, а не дождалась капа 5 с: {elapsed:?}"
        );
        assert!(env.items().is_empty(), "отменённый ход задачу не ставит");
        // Флаг отмены израсходован отменённым ходом: следующий ход спрашивает
        // разрешение обычным путём, а не закрывается ложным `cancelled`.
        send(&mut writer, &turn(4));
        loop {
            let msg = read_msg(&mut reader);
            if msg.get("method").and_then(Value::as_str) == Some("session/request_permission") {
                send(
                    &mut writer,
                    &json!({ "jsonrpc": "2.0", "id": msg["id"].clone(),
                        "result": { "outcome": { "outcome": "selected", "optionId": "allow_once" } } }),
                );
                continue;
            }
            if msg.get("id").and_then(Value::as_u64) == Some(4) {
                assert_eq!(msg["result"]["stopReason"], "end_turn", "{msg:?}");
                break;
            }
        }
        assert_eq!(env.items().len(), 1, "второй ход дошёл до очереди");
        drop(reader);
        drop(writer);
        let _ = handle.join();
    }

    /// TODO 7.9: `allow_always` персистентен — новый `AcpServer` на том же
    /// `AiRoot` применяет правило без повторного вопроса клиенту.
    #[test]
    fn allow_always_survives_server_recreation() {
        let env = Env::new("perm-persist");
        let cwd = env.cwd();
        // Первый сервер: клиент разрешает навсегда.
        let reply = prompt_with_permission(
            env.server_with("ask", 5, 100),
            &cwd,
            Some(&json!({ "outcome": { "outcome": "selected", "optionId": "allow_always" } })),
        );
        assert_eq!(reply["result"]["stopReason"], "end_turn", "{reply:?}");
        assert_eq!(env.items().len(), 1);
        let file = permissions_path(&env.settings.ai_root);
        let text = std::fs::read_to_string(&file).expect("файл правил записан");
        assert!(text.contains("\"action\": \"prompt\""), "{text}");
        assert!(text.contains("\"scope\": \"always\""), "{text}");

        // Второй сервер на том же AiRoot: ход проходит БЕЗ запроса разрешения.
        // id новой сессии — acp-000002, не 000001: счётчик продолжается от номера
        // существующего файла транскрипта (session/load, остаток 7.6) — семантика
        // изменилась осознанно, пин обновлён точечно.
        let (mut reader, mut writer, handle) = spawn_duplex(env.server_with("ask", 5, 100));
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        );
        assert_eq!(read_msg(&mut reader)["result"]["sessionId"], "acp-000002");
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": { "sessionId": "acp-000002", "prompt": [
                    { "type": "text", "text": "нормальный текст задачи" } ] } }),
        );
        loop {
            let msg = read_msg(&mut reader);
            assert_ne!(
                msg.get("method").and_then(Value::as_str),
                Some("session/request_permission"),
                "allow_always пережил пересоздание сервера: {msg:?}"
            );
            if msg.get("id").and_then(Value::as_u64) == Some(3) {
                assert_eq!(msg["result"]["stopReason"], "end_turn", "{msg:?}");
                break;
            }
        }
        assert_eq!(env.items().len(), 2, "оба хода в очереди");
        drop(reader);
        drop(writer);
        let _ = handle.join();
    }

    /// Невалидный файл правил → пустой набор (спрашивать снова), не падение;
    /// причина — строкой в аудите охраны.
    #[test]
    fn invalid_permissions_file_starts_empty_and_audits() {
        let env = Env::new("perm-invalid");
        let cwd = env.cwd();
        let file = permissions_path(&env.settings.ai_root);
        std::fs::create_dir_all(file.parent().expect("каталог logs")).expect("logs");
        std::fs::write(&file, "{ это не json").expect("битый файл правил");
        let reply = prompt_with_permission(
            env.server_with("ask", 5, 100),
            &cwd,
            Some(&json!({ "outcome": { "outcome": "selected", "optionId": "allow_once" } })),
        );
        assert_eq!(reply["result"]["stopReason"], "end_turn", "{reply:?}");
        assert_eq!(env.items().len(), 1, "спросили заново — задача в очереди");
        let audit = std::fs::read_to_string(
            crate::guard::logs_dir(&env.settings.ai_root).join("audit.jsonl"),
        )
        .expect("аудит");
        assert!(audit.contains("permission_rules_invalid"), "{audit}");
    }

    #[test]
    fn deny_policy_refuses_without_asking() {
        let env = Env::new("perm-deny");
        let cwd = env.cwd();
        let messages = run(
            &env.server_with("deny", 5, 100),
            &[
                init_line(1),
                new_session_line(2, &cwd),
                "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"session/prompt\",\"params\":{\"sessionId\":\"acp-000001\",\"prompt\":[{\"type\":\"text\",\"text\":\"нормальный текст задачи\"}]}}\n".to_string(),
            ]
            .concat(),
        );
        assert_eq!(reply(&messages, 3)["result"]["stopReason"], "refusal");
        assert!(env.items().is_empty(), "deny — очередь пуста");
        let chunks = notifications(&messages, "agent_message_chunk");
        let text = chunks[0]["params"]["update"]["content"]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(text.contains("запрещено"), "{text}");
    }

    /// Остаток 7.6 (а): ход на первом сервере → новый `AcpServer` на том же `AiRoot` →
    /// `session/load` replay'ит user prompt и `tool_call` с тем же id задачи, затем новый
    /// prompt в восстановленной сессии работает.
    #[test]
    #[allow(clippy::too_many_lines)] // Полный дуплекс-сценарий одним тестом: ход → load/replay → новый ход.
    fn session_load_replays_transcript_and_new_prompt_works() {
        let env = Env::new("load-replay");
        let cwd = env.cwd();

        // Сервер 1: рукопожатие, сессия, один успешный ход.
        let (mut reader, mut writer, handle) = spawn_duplex(env.server());
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/new",
                "params": { "cwd": cwd, "mcpServers": [] } }),
        );
        let session_id = read_msg(&mut reader)["result"]["sessionId"]
            .as_str()
            .expect("sessionId")
            .to_string();
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": { "sessionId": session_id, "prompt": [
                    { "type": "text", "text": "нормальный текст задачи" } ] } }),
        );
        let mut job_id = String::new();
        loop {
            let msg = read_msg(&mut reader);
            if msg["params"]["update"]["sessionUpdate"] == "tool_call" {
                job_id = msg["params"]["update"]["toolCallId"]
                    .as_str()
                    .expect("toolCallId")
                    .to_string();
            }
            if msg.get("id").and_then(Value::as_u64) == Some(3) {
                assert_eq!(msg["result"]["stopReason"], "end_turn", "{msg:?}");
                break;
            }
        }
        assert_eq!(job_id.len(), 8, "id задачи в tool_call");
        drop(reader);
        drop(writer);
        let _ = handle.join();
        assert_eq!(env.items().len(), 1);

        // Транскрипт на диске: заголовок + user_prompt + update + turn_end.
        let transcript_path =
            sessions_dir(&env.settings.ai_root).join(format!("{session_id}.jsonl"));
        let transcript = std::fs::read_to_string(&transcript_path).expect("транскрипт сессии");
        assert!(
            transcript.contains("\"type\":\"session_new\""),
            "{transcript}"
        );
        assert!(
            transcript.contains("\"type\":\"user_prompt\""),
            "{transcript}"
        );
        assert!(transcript.contains("\"type\":\"turn_end\""), "{transcript}");

        // Сервер 2 (новый экземпляр на том же AiRoot): load → replay до ответа {}.
        let (mut reader, mut writer, handle) = spawn_duplex(env.server());
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": "1", "clientCapabilities": {},
                    "clientInfo": { "name": "test", "version": "1" } } }),
        );
        assert_eq!(read_msg(&mut reader)["id"], 1);
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 2, "method": "session/load",
                "params": { "sessionId": session_id, "cwd": cwd, "mcpServers": [] } }),
        );
        let mut replay: Vec<Value> = Vec::new();
        loop {
            let msg = read_msg(&mut reader);
            if msg.get("id").and_then(Value::as_u64) == Some(2) {
                assert_eq!(msg["result"], json!({}), "load отвечает пустым результатом");
                assert!(msg.get("error").is_none(), "{msg:?}");
                break;
            }
            replay.push(msg);
        }
        let kinds: Vec<&str> = replay
            .iter()
            .map(|msg| {
                msg["params"]["update"]["sessionUpdate"]
                    .as_str()
                    .unwrap_or_default()
            })
            .collect();
        assert_eq!(
            kinds,
            ["user_message_chunk", "agent_message_chunk", "tool_call"],
            "replay в исходном порядке хода: {replay:?}"
        );
        assert!(
            replay[0]["params"]["update"]["content"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("нормальный текст задачи")),
            "user prompt в replay: {:?}",
            replay[0]
        );
        assert_eq!(
            replay[2]["params"]["update"]["toolCallId"].as_str(),
            Some(job_id.as_str()),
            "tool_call replay'ится с тем же id задачи"
        );
        assert_eq!(replay[2]["params"]["sessionId"], session_id);

        // Новый prompt в восстановленной сессии работает и ставит вторую задачу.
        send(
            &mut writer,
            &json!({ "jsonrpc": "2.0", "id": 3, "method": "session/prompt",
                "params": { "sessionId": session_id, "prompt": [
                    { "type": "text", "text": "вторая задача после load" } ] } }),
        );
        loop {
            let msg = read_msg(&mut reader);
            if msg.get("id").and_then(Value::as_u64) == Some(3) {
                assert_eq!(msg["result"]["stopReason"], "end_turn", "{msg:?}");
                break;
            }
        }
        assert_eq!(env.items().len(), 2, "ход после load дошёл до очереди");
        drop(reader);
        drop(writer);
        let _ = handle.join();
    }

    /// Остаток 7.6 (б): load несуществующей сессии → `-32602` «Session not found».
    #[test]
    fn session_load_unknown_session_is_not_found() {
        let env = Env::new("load-missing");
        let cwd = env.cwd();
        let messages = run(
            &env.server(),
            &format!(
                "{}{}",
                init_line(1),
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session/load\",\"params\":{\"sessionId\":\"acp-ffffff\",\"cwd\":\"".to_string()
                    + &cwd
                    + "\",\"mcpServers\":[]}}\n"
            ),
        );
        assert_eq!(reply(&messages, 2)["error"]["code"], -32602);
        assert!(
            reply(&messages, 2)["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("Session not found: acp-ffffff")),
            "{:?}",
            reply(&messages, 2)["error"]
        );
        // Без sessionId — тот же -32602, но про параметры.
        let messages = run(
            &env.server(),
            &format!(
                "{}{}",
                init_line(1),
                "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"session/load\",\"params\":{\"cwd\":\""
                    .to_string()
                    + &cwd
                    + "\",\"mcpServers\":[]}}\n"
            ),
        );
        assert_eq!(reply(&messages, 2)["error"]["code"], -32602);
    }

    /// Остаток 7.6 (в): load с cwd вне песочницы отклоняется как `session/new`;
    /// cwd внутри песочницы, но не совпавший с сохранённым, — тоже `-32602`.
    #[test]
    fn session_load_rejects_foreign_and_mismatched_cwd() {
        let env = Env::new("load-cwd");
        let cwd = env.cwd();
        // Создаём настоящую сохранённую сессию первым сервером.
        let created = run(
            &env.server(),
            &format!("{}{}", init_line(1), new_session_line(2, &cwd)),
        );
        let session_id = reply(&created, 2)["result"]["sessionId"]
            .as_str()
            .expect("sessionId созданной сессии")
            .to_string();

        // Чужой cwd вне AiRoot (родитель временного корня студии).
        let outside = std::env::temp_dir().to_string_lossy().replace('\\', "/");
        let load_line = |id: u64, load_cwd: &str| {
            format!(
                "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"session/load\",\"params\":{{\"sessionId\":\"{session_id}\",\"cwd\":\"{load_cwd}\",\"mcpServers\":[]}}}}\n"
            )
        };
        let messages = run(
            &env.server(),
            &format!("{}{}", init_line(1), load_line(2, &outside)),
        );
        assert_eq!(
            reply(&messages, 2)["error"]["code"],
            -32602,
            "cwd вне песочницы"
        );
        assert!(
            reply(&messages, 2)["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("вне песочницы")),
            "{:?}",
            reply(&messages, 2)["error"]
        );

        // Cwd внутри песочницы, но не тот, что сохранён.
        let other = format!("{cwd}/other");
        let messages = run(
            &env.server(),
            &format!("{}{}", init_line(1), load_line(2, &other)),
        );
        assert_eq!(
            reply(&messages, 2)["error"]["code"],
            -32602,
            "cwd не совпал с сохранённым"
        );
        assert!(
            reply(&messages, 2)["error"]["message"]
                .as_str()
                .is_some_and(|m| m.contains("не совпадает")),
            "{:?}",
            reply(&messages, 2)["error"]
        );
    }
}
