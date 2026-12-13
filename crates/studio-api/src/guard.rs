//! Слой охраны вызовов (задача 7.9, фаза 7).
//!
//! Watchdog повторов, разрешения
//! ask/never/deny и журнал аудита — ОДИН механизм для MCP, ACP и HTTP (решение 2026-12-06:
//! «место — фасадный слой studio-api»; не путать с процессным watchdog studio-proc —
//! там Job Objects и убийство процессов, здесь — решения по вызовам).
//!
//! Три роли [`Guard`]:
//!
//! - **Watchdog** — защита от зацикливания клиента: один и тот же вызов (имя + хеш
//!   аргументов) [`Settings::watchdog_repeat_limit`] раз за скользящее окно
//!   [`Settings::watchdog_window_sec`] → вызов останавливается (клиент получает объяснение),
//!   в журнал инцидентов пишется строка. Ограничения: окно и порог — из конфига
//!   (AGENTS.md: числа не хардкодятся).
//! - **Разрешения** — политика [`Settings::tool_policy`]: `ask` (по умолчанию) — у клиента
//!   спрашивают (ACP `session/request_permission`), `never` — не спрашивать (выполнять),
//!   `deny` — опасные вызовы запрещать. Неизвестное значение → `ask` (fail-safe: спрашивать,
//!   а не разрешать молча). Опасность вызова решает вызывающая сторона (`protected`):
//!   генерация, харнес-гейт и прочее, что тратит ресурсы владельца; чтение — нет.
//! - **Аудит** — JSON Lines в `<AiRoot>/logs/audit.jsonl`: когда (мс от эпохи), канал
//!   (mcp/acp/http), кто (имя клиента или id сессии), действие, хеш и начало аргументов,
//!   исход. Инциденты watchdog — отдельный файл `incidents.jsonl` (его читает владелец).
//!
//! HTTP-ask-канал (A2-минимум, бэкенд): поверх политики `ask` — pending-хранилище
//! ([`Guard::create_pending`]/[`Guard::pending_ask`]/[`Guard::resolve_pending`]):
//! запрос с хешем+превью аргументов, срок — `acp_permission_timeout_sec`, по истечении —
//! `expired` (fail-closed), кап [`MAX_PENDING_ASKS`]. HTTP-ручки — в `endpoints`
//! (`/api/ask` + `/api/ask/resolve`); UI-промпт/CLI-poll — отдельная волна интегратора.
//! Гейт конкретных действий встроен в `endpoints` (`/api/run`, `/api/free`):
//! одобренный запрос одноразово «съедается» ([`Guard::consume_approved_match`] →
//! [`AskStatus::Consumed`]) только под то же действие и те же аргументы (хеш).
//!
//! Запись журнала — best-effort: сбой диска не должен ломать вызов (ошибка не
//! возвращается — аудит вспомогателен, ответ клиенту важнее).

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use studio_core::Settings;

/// Сколько символов аргументов попадает в аудит (полные аргументы бывают длинными —
/// промпты; хеш отличает вызовы, начало помогает человеку).
const AUDIT_ARGS_PREFIX: usize = 200;

/// Защитный кап одновременно висящих HTTP-ask-запросов (A2-минимум): без капа клиент
/// мог бы забить хранилище запросами, на которые владелец никогда не ответит.
///
/// Отдельного
/// ключа Settings под кап нет (территория волны A2 — guard/endpoints; срок ожидания —
/// [`Settings::acp_permission_timeout_sec`]) — вынос капа в конфиг — волна интегратора (D-P7-8).
pub const MAX_PENDING_ASKS: usize = 32;

/// Опасные действия (тратят ресурсы владельца): имена действий у мостов.
/// `generate`/`prompt`/`run` — постановка задачи (GPU ждёт ▶), `verify` — прогон харнеса
/// (сборка/тесты), `free_pc` — освобождение ПК (7.5: останавливает идущую задачу и
/// выгружает модели — разрушительно, политика ask/deny обязана его видеть).
/// Чтение и отмена задачи — не опасные.
const PROTECTED_ACTIONS: [&str; 5] = ["generate", "prompt", "run", "verify", "free_pc"];

/// Тратит ли действие ресурсы владельца (на него действует политика `deny`).
#[must_use]
pub fn is_protected(action: &str) -> bool {
    PROTECTED_ACTIONS.contains(&action)
}

/// Политика разрешений (ключ `ToolPolicy`). В C# такого движка нет — Rust-расширение.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// Спрашивать у клиента (по умолчанию).
    Ask,
    /// Не спрашивать — выполнять.
    Never,
    /// Запрещать опасные вызовы.
    Deny,
}

impl Policy {
    /// Разбор из конфига; пустое/неизвестное → [`Policy::Ask`] (fail-safe).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().as_str() {
            "never" => Self::Never,
            "deny" => Self::Deny,
            _ => Self::Ask,
        }
    }

    /// Строка для журнала/диагностики.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Never => "never",
            Self::Deny => "deny",
        }
    }
}

/// Почему вызов остановлен.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Один и тот же вызов повторился `count` раз за окно — watchdog.
    Repeat { count: usize, window: Duration },
    /// Действие запрещено политикой разрешений.
    Denied,
    /// Клиент не ответил на запрос разрешения за отведённое время (fail-closed).
    NoAnswer,
}

/// Статус HTTP-ask-запроса (канал A2: pending → решение владельца либо истечение).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AskStatus {
    /// Ждёт решения владельца.
    Pending,
    /// Владелец разрешил.
    Approved,
    /// Владелец отказал.
    Denied,
    /// Срок вышел без ответа — fail-closed (действие НЕ разрешено).
    Expired,
    /// Одобрение использовано гейтом защищённого действия (одноразово: повторно
    /// тот же id не принимается — A2-гейтинг `/api/run`/`/api/free`).
    Consumed,
}

impl AskStatus {
    /// Строка для JSON/журнала.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::Expired => "expired",
            Self::Consumed => "consumed",
        }
    }
}

/// Снимок одного HTTP-ask-запроса (то, что видит клиент по опросу и владелец по resolve).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingAsk {
    /// Id запроса (опрос/resolve — по нему).
    pub id: String,
    /// Кто просит (актор вызывающего канала; HTTP — из тела запроса, дефолт — вызывающий).
    pub actor: String,
    /// Защищённое действие ([`is_protected`]).
    pub action: String,
    /// Хеш вызова (имя + JSON аргументов, hex) — какой именно вызов одобряют.
    pub args_hash: String,
    /// Начало аргументов (превью для владельца; полные аргументы не хранятся).
    pub args_preview: String,
    /// Когда поставлен (мс от эпохи).
    pub created_ms: u64,
    /// Когда истекает без ответа (мс от эпохи) = created + срок из Settings.
    pub expires_at_ms: u64,
    /// Текущий статус.
    pub status: AskStatus,
}

/// Внутренняя запись хранилища: снимок + дедлайн монотонных часов для истечения.
#[derive(Debug, Clone)]
struct PendingRecord {
    ask: PendingAsk,
    deadline: Instant,
}

/// Почему постановка/решение ask-запроса не выполнились.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingError {
    /// Кап pending исчерпан ([`MAX_PENDING_ASKS`]) — новые запросы не принимаем.
    Full,
    /// Запроса с таким id нет (не было или уже вычищен после истечения).
    NotFound,
    /// Запрос уже решён (повторный resolve — 409 у канала).
    AlreadyResolved(AskStatus),
    /// Срок вышел: одобрить поздно, fail-closed (статус остаётся `expired`).
    Expired,
}

impl fmt::Display for PendingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => write!(
                f,
                "слишком много ожидающих запросов разрешения (кап {MAX_PENDING_ASKS}) — подождите, пока владелец ответит на прежние"
            ),
            Self::NotFound => f.write_str("запроса разрешения с таким id нет"),
            Self::AlreadyResolved(status) => {
                write!(f, "запрос уже решён: {}", status.as_str())
            }
            Self::Expired => {
                f.write_str("срок ожидания разрешения истёк — действие отклонено (fail-closed)")
            }
        }
    }
}

/// Почему гейт не принял одобренный ask-запрос ([`Guard::consume_approved_match`]).
/// Действие не выполняется; несовпадение действия/аргументов одобрение НЕ тратит.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsumeError {
    /// Запроса с таким id нет (не было или уже вычищен после истечения).
    NotFound,
    /// Статус — не `approved` (`pending` — ещё не решён; `denied`/`consumed` —
    /// терминальные: одобрение не оживает и не используется дважды).
    NotApproved(AskStatus),
    /// Срок одобрения вышел без использования — fail-closed (статус → `expired`).
    Expired,
    /// Одобрено другое действие, чем пытается выполнить гейт.
    ActionMismatch,
    /// Аргументы не совпадают с одобренными (хеш вызова другой).
    ArgsMismatch,
}

impl ConsumeError {
    /// Строка статуса для JSON гейта (клиент видит причину тем же полем `status`).
    #[must_use]
    pub const fn status_str(&self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::NotApproved(status) => status.as_str(),
            Self::Expired => "expired",
            Self::ActionMismatch => "action_mismatch",
            Self::ArgsMismatch => "args_mismatch",
        }
    }
}

impl fmt::Display for ConsumeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("запроса разрешения с таким id нет"),
            Self::NotApproved(status) => write!(
                f,
                "разрешение не одобрено (статус: {}) — действие не выполняется",
                status.as_str()
            ),
            Self::Expired => f.write_str(
                "срок одобрения истёк — действие отклонено (fail-closed); повторите запрос без заголовка X-Ask-Id",
            ),
            Self::ActionMismatch => {
                f.write_str("одобрение выдано на другое действие — действие не выполняется")
            }
            Self::ArgsMismatch => f.write_str(
                "аргументы не совпадают с одобренными — действие не выполняется; повторите с теми же аргументами",
            ),
        }
    }
}

impl fmt::Display for Block {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repeat { count, window } => write!(
                f,
                "Остановлено watchdog: один и тот же вызов {count} раз за {} с. \
                 Смени аргументы или подожди — иначе студия защитится снова.",
                window.as_secs()
            ),
            Self::Denied => f.write_str(
                "Действие запрещено политикой разрешений студии (ToolPolicy=deny). \
                 Владелец может сменить политику в настройках.",
            ),
            Self::NoAnswer => f.write_str(
                "Клиент не ответил на запрос разрешения — действие отклонено (fail-closed).",
            ),
        }
    }
}

/// Слой охраны: политика + watchdog + аудит.
pub struct Guard {
    policy: Policy,
    limit: usize,
    window: Duration,
    /// Отметки времени повторов: хеш вызова → времена (старые вычищаются при проверке).
    hits: Mutex<HashMap<u64, VecDeque<Instant>>>,
    /// Каталог журналов (`<AiRoot>/logs`); `None` — аудита нет (тесты без диска).
    logs: Option<PathBuf>,
    /// Сбои записи аудита/инцидентов (best-effort не молчит): виден в health-снимке.
    audit_failures: std::sync::atomic::AtomicU64,
    /// Срок жизни HTTP-ask-запроса без ответа владельца (`Settings::acp_permission_timeout_sec`):
    /// по истечении запрос `expired` — действие не разрешено (fail-closed, как ACP).
    ask_timeout: Duration,
    /// Кап одновременно висящих pending ([`MAX_PENDING_ASKS`] в проде; тесты — меньше).
    pending_cap: usize,
    /// HTTP-ask-хранилище: id → запись (pending + недавно решённые/истёкшие для опроса;
    /// терминальные вычищаются при постановке, когда срок + ещё один срок позади).
    pending: Mutex<HashMap<String, PendingRecord>>,
    /// Последовательность для id ask-запросов (уникальность внутри процесса).
    ask_seq: std::sync::atomic::AtomicU64,
}

impl Guard {
    /// Слой по настройкам студии: политика, порог/окно watchdog — из конфига.
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        Self {
            policy: Policy::parse(&settings.tool_policy),
            limit: usize::try_from(settings.watchdog_repeat_limit)
                .unwrap_or(1)
                .max(1),
            window: Duration::from_secs(
                u64::try_from(settings.watchdog_window_sec)
                    .unwrap_or(1)
                    .max(1),
            ),
            hits: Mutex::new(HashMap::new()),
            logs: Some(std::path::Path::new(&settings.ai_root).join("logs")),
            audit_failures: std::sync::atomic::AtomicU64::new(0),
            // Срок ask — из Settings (≤0 → дефолт поля, как Limits::from_settings).
            ask_timeout: Duration::from_secs(
                u64::try_from(i64::from(settings.acp_permission_timeout_sec)).unwrap_or_else(
                    |_| {
                        u64::try_from(i64::from(Settings::default().acp_permission_timeout_sec))
                            .unwrap_or(120)
                    },
                ),
            ),
            pending_cap: MAX_PENDING_ASKS,
            pending: Mutex::new(HashMap::new()),
            ask_seq: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Слой с явными параметрами (тесты; журналы — в `logs`, если задан).
    #[must_use]
    pub fn with(policy: Policy, limit: usize, window: Duration, logs: Option<PathBuf>) -> Self {
        Self::with_pending(
            policy,
            limit,
            window,
            logs,
            Duration::from_secs(
                u64::try_from(i64::from(Settings::default().acp_permission_timeout_sec))
                    .unwrap_or(120),
            ),
            MAX_PENDING_ASKS,
        )
    }

    /// Слой с явными параметрами ask-канала (тесты: короткий срок, малый кап).
    #[must_use]
    pub fn with_pending(
        policy: Policy,
        limit: usize,
        window: Duration,
        logs: Option<PathBuf>,
        ask_timeout: Duration,
        pending_cap: usize,
    ) -> Self {
        Self {
            policy,
            limit: limit.max(1),
            window,
            hits: Mutex::new(HashMap::new()),
            logs,
            audit_failures: std::sync::atomic::AtomicU64::new(0),
            ask_timeout,
            pending_cap: pending_cap.max(1),
            pending: Mutex::new(HashMap::new()),
            ask_seq: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Политика разрешений.
    #[must_use]
    pub const fn policy(&self) -> Policy {
        self.policy
    }

    /// Нужно ли спросить клиента перед вызовом (политика `ask` + опасное действие).
    #[must_use]
    pub fn needs_ask(&self, protected: bool) -> bool {
        protected && self.policy == Policy::Ask
    }

    /// Срок жизни pending-ask без ответа (из Settings / конструктора тестов).
    #[must_use]
    pub const fn ask_timeout(&self) -> Duration {
        self.ask_timeout
    }

    /// Поставить HTTP-ask-запрос (канал A2): защита caller'а — `is_protected(action)` +
    /// политика `ask` проверяются до вызова ([`Self::needs_ask`]); здесь — только
    /// хранилище: кап pending, срок из [`Settings::acp_permission_timeout_sec`], аудит.
    /// Полные аргументы НЕ храним — хеш + превью ([`args_preview`]).
    ///
    /// # Errors
    ///
    /// [`PendingError::Full`] — кап исчерпан.
    pub fn create_pending(
        &self,
        channel: &str,
        actor: &str,
        action: &str,
        args: &Value,
    ) -> Result<PendingAsk, PendingError> {
        let now = Instant::now();
        let created_ms = now_ms();
        let snapshot = {
            let mut pending = lock(&self.pending);
            Self::sweep(&mut pending, now, self.ask_timeout);
            let waiting = pending
                .values()
                .filter(|record| record.ask.status == AskStatus::Pending)
                .count();
            if waiting >= self.pending_cap {
                return Err(PendingError::Full);
            }
            // Id: хеш (последовательность, время, актор, действие) — не угадывается
            // соседним номером; уникальность дополнительно сверяем с картой.
            let id = loop {
                let seq = self
                    .ask_seq
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut hasher = DefaultHasher::new();
                seq.hash(&mut hasher);
                created_ms.hash(&mut hasher);
                actor.hash(&mut hasher);
                action.hash(&mut hasher);
                let candidate = format!("ask-{:016x}", hasher.finish());
                if !pending.contains_key(&candidate) {
                    break candidate;
                }
            };
            let ask = PendingAsk {
                id: id.clone(),
                actor: actor.to_owned(),
                action: action.to_owned(),
                args_hash: format!("{:016x}", call_hash(action, args)),
                args_preview: args_preview(args),
                created_ms,
                expires_at_ms: created_ms.saturating_add(
                    u64::try_from(self.ask_timeout.as_millis()).unwrap_or(u64::MAX),
                ),
                status: AskStatus::Pending,
            };
            let deadline = now + self.ask_timeout;
            pending.insert(
                id,
                PendingRecord {
                    ask: ask.clone(),
                    deadline,
                },
            );
            ask
        };
        self.note(channel, actor, action, "ask_pending");
        Ok(snapshot)
    }

    /// Снимок ask-запроса по id (опрос статуса): истёкший без ответа — `expired`
    /// (переход фиксируется здесь же — resolve после срока его не одобрит).
    #[must_use]
    pub fn pending_ask(&self, id: &str) -> Option<PendingAsk> {
        let mut pending = lock(&self.pending);
        Self::sweep(&mut pending, Instant::now(), self.ask_timeout);
        pending.get(id).map(|record| record.ask.clone())
    }

    /// Все висящие (`pending`) запросы — список для окна владельца (после sweep).
    #[must_use]
    pub fn list_pending_asks(&self) -> Vec<PendingAsk> {
        let mut pending = lock(&self.pending);
        Self::sweep(&mut pending, Instant::now(), self.ask_timeout);
        let mut waiting: Vec<PendingAsk> = pending
            .values()
            .filter(|record| record.ask.status == AskStatus::Pending)
            .map(|record| record.ask.clone())
            .collect();
        waiting.sort_by(|a, b| (a.created_ms, &a.id).cmp(&(b.created_ms, &b.id)));
        waiting
    }

    /// Решение владельца по ask-запросу (`allow=true` — разрешить, иначе отказать).
    /// Истёкший запрос одобрить нельзя (fail-closed): ошибка [`PendingError::Expired`],
    /// статус не меняется.
    ///
    /// # Errors
    ///
    /// [`PendingError::NotFound`] / [`PendingError::AlreadyResolved`] / [`PendingError::Expired`].
    pub fn resolve_pending(
        &self,
        channel: &str,
        id: &str,
        allow: bool,
    ) -> Result<PendingAsk, PendingError> {
        let outcome = {
            let mut pending = lock(&self.pending);
            Self::sweep(&mut pending, Instant::now(), self.ask_timeout);
            let Some(record) = pending.get_mut(id) else {
                return Err(PendingError::NotFound);
            };
            match record.ask.status {
                AskStatus::Pending => {
                    record.ask.status = if allow {
                        AskStatus::Approved
                    } else {
                        AskStatus::Denied
                    };
                    Ok(record.ask.clone())
                }
                AskStatus::Expired => Err(PendingError::Expired),
                resolved => Err(PendingError::AlreadyResolved(resolved)),
            }
        };
        match &outcome {
            Ok(ask) => self.note(
                channel,
                &ask.actor,
                &ask.action,
                if allow { "ask_approved" } else { "ask_denied" },
            ),
            Err(PendingError::Expired) => {
                if let Some(ask) = self.pending_ask(id) {
                    self.note(channel, &ask.actor, &ask.action, "ask_expired");
                }
            }
            Err(_) => {}
        }
        outcome
    }

    /// Одноразово использовать одобренный владельцем ask-запрос гейтом защищённого
    /// действия (A2-гейтинг в `endpoints`): id должен быть в статусе `approved`,
    /// не истёк, `action` и хеш `args` совпадают с одобренными. Успех → статус
    /// `consumed` (повторно тот же id не принимается), снимок возвращается.
    /// Несовпадение действия/аргументов одобрение НЕ тратит (клиент мог ошибиться
    /// телом — повтор с верными аргументами ещё пройдёт до срока).
    ///
    /// # Errors
    ///
    /// [`ConsumeError::NotFound`] / [`ConsumeError::NotApproved`] /
    /// [`ConsumeError::Expired`] / [`ConsumeError::ActionMismatch`] /
    /// [`ConsumeError::ArgsMismatch`].
    pub fn consume_approved_match(
        &self,
        channel: &str,
        id: &str,
        action: &str,
        args: &Value,
    ) -> Result<PendingAsk, ConsumeError> {
        let now = Instant::now();
        let outcome = {
            let mut pending = lock(&self.pending);
            Self::sweep(&mut pending, now, self.ask_timeout);
            let Some(record) = pending.get_mut(id) else {
                return Err(ConsumeError::NotFound);
            };
            match record.ask.status {
                AskStatus::Approved => {
                    if now >= record.deadline {
                        // Одобрен, но вовремя не использован: срок вышел —
                        // fail-closed, статус фиксируется expired (sweep approved
                        // не переводит — только pending).
                        record.ask.status = AskStatus::Expired;
                        Err(ConsumeError::Expired)
                    } else if record.ask.action != action {
                        Err(ConsumeError::ActionMismatch)
                    } else if record.ask.args_hash != format!("{:016x}", call_hash(action, args)) {
                        Err(ConsumeError::ArgsMismatch)
                    } else {
                        record.ask.status = AskStatus::Consumed;
                        Ok(record.ask.clone())
                    }
                }
                AskStatus::Expired => Err(ConsumeError::Expired),
                status => Err(ConsumeError::NotApproved(status)),
            }
        };
        if let Ok(ask) = &outcome {
            self.note(channel, &ask.actor, &ask.action, "ask_consumed");
        }
        outcome
    }

    /// Ленивая уборка хранилища под замком: pending за дедлайном → `expired`;
    /// терминальные записи старше дедлайн + срок вычищаются (опрос по ним — `NotFound`,
    /// хранилище не растёт безлимитно помимо капа pending).
    fn sweep(pending: &mut HashMap<String, PendingRecord>, now: Instant, ask_timeout: Duration) {
        pending.retain(|_, record| {
            if record.ask.status == AskStatus::Pending && now >= record.deadline {
                record.ask.status = AskStatus::Expired;
            }
            record.ask.status == AskStatus::Pending
                || record
                    .deadline
                    .checked_add(ask_timeout)
                    .is_none_or(|until| now < until)
        });
    }

    /// Проверка вызова ДО выполнения: watchdog повторов и запрет политики.
    ///
    /// `protected` — действие тратит ресурсы владельца (генерация, харнес-гейт): на него
    /// действует политика `deny`.
    ///
    /// # Errors
    ///
    /// [`Block::Repeat`] — зацикливание; [`Block::Denied`] — запрещено политикой.
    pub fn check(
        &self,
        channel: &str,
        actor: &str,
        action: &str,
        args: &Value,
        protected: bool,
    ) -> Result<(), Block> {
        let key = call_hash(action, args);
        let count = {
            let mut hits = lock(&self.hits);
            let now = Instant::now();
            let queue = hits.entry(key).or_default();
            while queue
                .front()
                .is_some_and(|at| now.duration_since(*at) > self.window)
            {
                queue.pop_front();
            }
            queue.push_back(now);
            queue.len()
        };
        if count >= self.limit {
            self.incident(channel, actor, action, &args_preview(args), key, count);
            return Err(Block::Repeat {
                count,
                window: self.window,
            });
        }
        if protected && self.policy == Policy::Deny {
            self.record(channel, actor, action, args, "denied");
            return Err(Block::Denied);
        }
        Ok(())
    }

    /// Записать исход вызова в журнал аудита (`ok`/`error`/`refused`/…).
    pub fn record(&self, channel: &str, actor: &str, action: &str, args: &Value, outcome: &str) {
        let line = json!({
            "ts": now_ms(),
            "channel": channel,
            "actor": actor,
            "action": action,
            "hash": call_hash(action, args),
            "args": args_preview(args),
            "outcome": outcome,
        });
        self.append("audit.jsonl", &line);
    }

    /// Запись в журнал аудита строкой без аргументов (например, решение клиента).
    pub fn note(&self, channel: &str, actor: &str, action: &str, outcome: &str) {
        let line = json!({
            "ts": now_ms(),
            "channel": channel,
            "actor": actor,
            "action": action,
            "outcome": outcome,
        });
        self.append("audit.jsonl", &line);
    }

    /// Инцидент watchdog: отдельный файл для владельца + строка в аудите.
    fn incident(
        &self,
        channel: &str,
        actor: &str,
        action: &str,
        args: &str,
        hash: u64,
        count: usize,
    ) {
        let line = json!({
            "ts": now_ms(),
            "kind": "watchdog",
            "channel": channel,
            "actor": actor,
            "action": action,
            "hash": hash,
            "args": args,
            "count": count,
            "windowSec": self.window.as_secs(),
            "limit": self.limit,
            "policy": self.policy.as_str(),
        });
        self.append("incidents.jsonl", &line);
        self.append(
            "audit.jsonl",
            &json!({
                "ts": now_ms(),
                "channel": channel,
                "actor": actor,
                "action": action,
                "hash": hash,
                "outcome": "blocked_repeat",
            }),
        );
    }

    /// Сколько записей аудита/инцидентов не удалось записать (best-effort сбои видны
    /// владельцу в health-снимке, а не молча — 7.9 остаток).
    #[must_use]
    pub fn audit_failures(&self) -> u64 {
        self.audit_failures
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Дописать строку в `<logs>/<file>` (best-effort: сбой диска вызов не ломает,
    /// но считается в [`Self::audit_failures`]).
    fn append(&self, file: &str, line: &Value) {
        let Some(logs) = &self.logs else {
            return;
        };
        if std::fs::create_dir_all(logs).is_err() {
            self.audit_failures
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return;
        }
        let path = logs.join(file);
        match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            Ok(mut handle) => {
                use std::io::Write as _;
                if writeln!(handle, "{line}").is_err() {
                    self.audit_failures
                        .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
            }
            Err(_) => {
                self.audit_failures
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
}

/// Хеш вызова: имя + канонический JSON аргументов (`preserve_order` — порядок ключей
/// клиента сохраняется: «те же аргументы» = те же байты, что клиент прислал).
fn call_hash(action: &str, args: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    action.hash(&mut hasher);
    serde_json::to_string(args)
        .unwrap_or_default()
        .hash(&mut hasher);
    hasher.finish()
}

/// Начало аргументов для журнала (полные — в хеше).
fn args_preview(args: &Value) -> String {
    let text = serde_json::to_string(args).unwrap_or_default();
    text.chars().take(AUDIT_ARGS_PREFIX).collect()
}

/// Текущее время, мс от эпохи (без chrono: время — число, читаемое владельцем).
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// Мьютекс без паники (отравленный замок не роняет студию).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Каталог журналов студии (`<AiRoot>/logs`) — для вызывающих, кому нужен путь.
#[must_use]
pub fn logs_dir(ai_root: &str) -> PathBuf {
    Path::new(ai_root).join("logs")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "studio-api-guard-{}-{nanos}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("временный каталог");
        dir
    }

    #[test]
    fn repeat_trips_watchdog_and_writes_incident() {
        let dir = tmp_dir("repeat");
        let guard = Guard::with(Policy::Never, 3, Duration::from_secs(60), Some(dir.clone()));
        let args = json!({ "id": "8cd10000" });
        assert!(guard.check("mcp", "test", "cancel", &args, false).is_ok());
        assert!(guard.check("mcp", "test", "cancel", &args, false).is_ok());
        let blocked = guard
            .check("mcp", "test", "cancel", &args, false)
            .expect_err("третий одинаковый вызов — стоп");
        assert!(
            matches!(blocked, Block::Repeat { count: 3, .. }),
            "{blocked:?}"
        );

        let incidents = std::fs::read_to_string(dir.join("incidents.jsonl")).expect("инцидент");
        assert!(incidents.contains("\"kind\":\"watchdog\""), "{incidents}");
        assert!(incidents.contains("\"action\":\"cancel\""), "{incidents}");
        assert!(incidents.contains("\"count\":3"), "{incidents}");
        let audit = std::fs::read_to_string(dir.join("audit.jsonl")).expect("аудит");
        assert!(audit.contains("blocked_repeat"), "{audit}");
    }

    #[test]
    fn audit_write_failures_are_counted_not_silent() {
        // Журналы указать в НЕ-каталог (существующий файл): create_dir_all упадёт —
        // сбой считается счётчиком и виден владельцу (best-effort не молчит), вызов не падает.
        let dir = tmp_dir("auditfail");
        let file_as_dir = dir.join("not-a-dir");
        std::fs::write(&file_as_dir, b"x").expect("файл-подпорка");
        let guard = Guard::with(Policy::Never, 2, Duration::from_secs(60), Some(file_as_dir));
        guard.record("mcp", "test", "cancel", &json!({ "id": "1" }), "ok");
        guard.note("mcp", "test", "cancel", "probe");
        assert_eq!(
            guard.audit_failures(),
            2,
            "оба сбоя записи аудита посчитаны"
        );
    }

    #[test]
    fn different_arguments_are_not_cut() {
        let guard = Guard::with(Policy::Never, 2, Duration::from_secs(60), None);
        for i in 0..10 {
            let args = json!({ "text": format!("задача {i}") });
            assert!(
                guard.check("mcp", "test", "generate", &args, false).is_ok(),
                "разные аргументы — не зацикливание (итерация {i})"
            );
        }
        // Разные ИМЕНА при тех же аргументах — тоже разные вызовы.
        let args = json!({ "id": "x" });
        assert!(guard.check("mcp", "t", "cancel", &args, false).is_ok());
        assert!(
            guard
                .check("mcp", "t", "queue_status", &args, false)
                .is_ok()
        );
    }

    #[test]
    fn window_expiry_forgets_old_calls() {
        let guard = Guard::with(Policy::Never, 2, Duration::from_millis(60), None);
        let args = json!({ "id": "1" });
        assert!(guard.check("acp", "s", "prompt", &args, true).is_ok());
        assert!(guard.check("acp", "s", "prompt", &args, true).is_err());
        std::thread::sleep(Duration::from_millis(120));
        assert!(
            guard.check("acp", "s", "prompt", &args, true).is_ok(),
            "окно прошло — счётчик сброшен"
        );
    }

    #[test]
    fn deny_blocks_protected_actions_only() {
        let dir = tmp_dir("deny");
        let guard = Guard::with(Policy::Deny, 100, Duration::from_secs(60), Some(dir));
        let args = json!({});
        assert_eq!(
            guard.check("mcp", "t", "verify", &args, true),
            Err(Block::Denied),
            "опасное действие под deny"
        );
        assert!(
            guard
                .check("mcp", "t", "queue_status", &args, false)
                .is_ok(),
            "чтение не защищается"
        );
        assert!(!guard.needs_ask(true), "deny не спрашивает — запрещает");
    }

    #[test]
    fn ask_policy_asks_only_for_protected() {
        let guard = Guard::with(Policy::Ask, 100, Duration::from_secs(60), None);
        assert!(guard.needs_ask(true), "опасное действие — спросить");
        assert!(!guard.needs_ask(false), "чтение — без вопросов");
        assert!(
            guard.check("acp", "s", "prompt", &json!({}), true).is_ok(),
            "ask сам по себе не блокирует: решение принимает канал"
        );
    }

    #[test]
    fn protected_actions_are_resource_actions() {
        for action in ["generate", "prompt", "run", "verify", "free_pc"] {
            assert!(is_protected(action), "{action} тратит ресурсы");
        }
        for action in ["queue_status", "repo_snapshot", "cancel"] {
            assert!(!is_protected(action), "{action} не опасен");
        }
    }

    #[test]
    fn pending_ask_confirm_deny_expire_and_cap() {
        // Канал A2 (юнит): pending → confirm/deny; срок вышел → expired и resolve поздно
        // (fail-closed); кап pending не даёт хранить безлимит.
        let guard = Guard::with_pending(
            Policy::Ask,
            100,
            Duration::from_secs(60),
            None,
            Duration::from_millis(200),
            2,
        );
        let args = json!({ "text": "задача" });
        let first = guard
            .create_pending("http", "tester", "run", &args)
            .expect("pending 1");
        assert_eq!(first.status, AskStatus::Pending);
        assert_eq!(first.action, "run");
        assert!(!first.args_hash.is_empty(), "хеш вызова в снимке");
        assert!(
            first.expires_at_ms > first.created_ms,
            "срок из конструктора"
        );

        // Опрос до решения — pending; confirm → approved; повторный resolve — ошибка.
        assert_eq!(
            guard.pending_ask(&first.id).expect("запрос").status,
            AskStatus::Pending
        );
        let approved = guard
            .resolve_pending("http", &first.id, true)
            .expect("confirm");
        assert_eq!(approved.status, AskStatus::Approved);
        assert_eq!(
            guard.resolve_pending("http", &first.id, false),
            Err(PendingError::AlreadyResolved(AskStatus::Approved)),
            "повторное решение не перетирает первое"
        );

        // Отдельное deny-решение.
        let second = guard
            .create_pending("http", "tester", "run", &args)
            .expect("pending 2");
        assert_eq!(
            guard
                .resolve_pending("http", &second.id, false)
                .expect("deny")
                .status,
            AskStatus::Denied
        );

        // Кап: два висящих — третий отклонён.
        let a = guard.create_pending("http", "t", "run", &args).expect("a");
        let _b = guard.create_pending("http", "t", "run", &args).expect("b");
        assert_eq!(
            guard.create_pending("http", "t", "run", &args),
            Err(PendingError::Full),
            "кап pending"
        );
        assert_eq!(guard.list_pending_asks().len(), 2, "список владельца — оба");

        // Истечение: опрос переводит в expired, resolve поздно — fail-closed.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(
            guard.pending_ask(&a.id).expect("истёкший запрос").status,
            AskStatus::Expired,
            "без ответа за срок — expired"
        );
        assert_eq!(
            guard.resolve_pending("http", &a.id, true),
            Err(PendingError::Expired),
            "поздний confirm не разрешает"
        );
        assert_eq!(
            guard.pending_ask(&a.id).expect("статус").status,
            AskStatus::Expired,
            "статус не ожил после позднего resolve"
        );
        assert_eq!(guard.pending_ask("ask-нет-такого"), None, "неизвестный id");
        assert_eq!(
            guard.resolve_pending("http", "ask-нет-такого", true),
            Err(PendingError::NotFound)
        );
    }

    #[test]
    fn ask_consume_approved_match_once_expires_and_mismatch_keeps_approval() {
        // A2-гейт: approved+совпадение → consumed (повторно — отказ); pending/denied
        // не проходят; несовпадение аргументов одобрение не тратит; протухший
        // approved → expired (fail-closed).
        let guard = Guard::with_pending(
            Policy::Ask,
            100,
            Duration::from_secs(60),
            None,
            Duration::from_millis(300),
            32,
        );
        let args = json!({ "text": "задача" });
        let ask = guard
            .create_pending("http", "http", "run", &args)
            .expect("pending");
        // Ещё не одобрен — гейт не пропускает.
        assert_eq!(
            guard.consume_approved_match("http", &ask.id, "run", &args),
            Err(ConsumeError::NotApproved(AskStatus::Pending)),
            "pending не одобрен"
        );
        guard
            .resolve_pending("http", &ask.id, true)
            .expect("confirm");
        // Чужие аргументы — мимо, одобрение не потрачено.
        assert_eq!(
            guard.consume_approved_match("http", &ask.id, "run", &json!({ "text": "другая" })),
            Err(ConsumeError::ArgsMismatch),
            "хеш аргументов другой"
        );
        // Чужое действие — мимо, одобрение не потрачено.
        assert_eq!(
            guard.consume_approved_match("http", &ask.id, "free_pc", &args),
            Err(ConsumeError::ActionMismatch),
            "действие другое"
        );
        // Верная пара — consumed; повторно тот же id не принимается.
        let used = guard
            .consume_approved_match("http", &ask.id, "run", &args)
            .expect("consume");
        assert_eq!(used.status, AskStatus::Consumed);
        assert_eq!(
            guard.consume_approved_match("http", &ask.id, "run", &args),
            Err(ConsumeError::NotApproved(AskStatus::Consumed)),
            "одноразовость: второй раз — отказ"
        );

        // Denied не оживает одобрением по гейту.
        let denied = guard
            .create_pending("http", "http", "run", &args)
            .expect("pending 2");
        guard
            .resolve_pending("http", &denied.id, false)
            .expect("deny");
        assert_eq!(
            guard.consume_approved_match("http", &denied.id, "run", &args),
            Err(ConsumeError::NotApproved(AskStatus::Denied)),
            "denied не проходит"
        );

        // Протухший approved: срок вышел до использования → Expired, статус expired.
        let stale = guard
            .create_pending("http", "http", "run", &args)
            .expect("pending 3");
        guard
            .resolve_pending("http", &stale.id, true)
            .expect("confirm");
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(
            guard.consume_approved_match("http", &stale.id, "run", &args),
            Err(ConsumeError::Expired),
            "протухший approved не проходит (fail-closed)"
        );
        assert_eq!(
            guard.pending_ask(&stale.id).expect("статус").status,
            AskStatus::Expired,
            "статус зафиксирован expired"
        );
        assert_eq!(
            guard.consume_approved_match("http", "ask-нет-такого", "run", &args),
            Err(ConsumeError::NotFound),
            "неизвестный id"
        );
    }

    #[test]
    fn policy_parsing_is_fail_safe() {
        assert_eq!(Policy::parse("never"), Policy::Never);
        assert_eq!(Policy::parse(" DENY "), Policy::Deny);
        assert_eq!(Policy::parse("ask"), Policy::Ask);
        assert_eq!(Policy::parse(""), Policy::Ask, "пустое → спрашивать");
        assert_eq!(Policy::parse("разрешить всё"), Policy::Ask);
        let defaults = Settings::default();
        assert_eq!(Policy::parse(&defaults.tool_policy), Policy::Ask, "дефолт");
    }
}
