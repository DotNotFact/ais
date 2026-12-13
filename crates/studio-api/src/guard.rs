//! Слой охраны вызовов (задача 7.9, фаза 7): watchdog повторов, разрешения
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
        }
    }

    /// Слой с явными параметрами (тесты; журналы — в `logs`, если задан).
    #[must_use]
    pub fn with(policy: Policy, limit: usize, window: Duration, logs: Option<PathBuf>) -> Self {
        Self {
            policy,
            limit: limit.max(1),
            window,
            hits: Mutex::new(HashMap::new()),
            logs,
            audit_failures: std::sync::atomic::AtomicU64::new(0),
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
