//! Watchdog студийных процессов.
//!
//! Мониторинг живых процессов, останов зацикливания/
//! зависания + отчёт (сценарий PLAN: «зацикливание → останов + отчёт»; crates
//! AGENTS.md: «зависший движок — таймаут + эскалация, не бесконечное ожидание»).
//!
//! Два сигнала (оба — из конфига, AGENTS.md:30):
//! - **зависание**: прогресс молчит дольше `WatchdogStallSec` (паритет Health.cs:119 —
//!   120 с; parity-map:145). Прогресс обновляется вызывающей стороной —
//!   [`Watchdog::touch`] (движок пишет в лог/очередь — демон дёргает touch);
//! - **зацикливание**: процесс жив дольше `WatchdogMaxRuntimeSec` (0 — выключено:
//!   долгий рендер Blender не обрывается по умолчанию).
//!
//! [`Watchdog::poll`] — один проход: мёртвые процессы отцепляются (штатный выход —
//! не событие), зависшие/зациклившиеся ОСТАНАВЛИВАЮТСЯ (`taskkill /F /T` + ожидание
//! `WatchdogKillWaitSec`) и дают [`WatchdogEvent`]. События дополнительно пишутся в
//! файл отчёта (JSON Lines), если путь задан (`WatchdogReportFile`).
//!
//! Поток вызывается владельцем (демон, фаза 7) на своём таймере; сам [`Watchdog::poll`]
//! — один проход без ожидания (тестируемость: решение «останавливать или нет»
//! принимается за один вызов).

use std::path::Path;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::classify::Role;
use crate::config::ProcConfig;
use crate::error::ProcError;
use crate::sys;

/// Отслеживаемый процесс: когда запущен и когда последний раз было движение.
#[derive(Debug, Clone)]
pub struct TrackedProcess {
    /// PID.
    pub pid: u32,
    /// Командная строка (для отчёта).
    pub command: String,
    /// Роль студии, если известна (для отчёта).
    pub role: Option<Role>,
    /// Когда запущен (монотонные часы).
    pub started: Instant,
    /// Последнее движение прогресса (монотонные часы).
    pub last_progress: Instant,
}

/// Причина остановки ([`WatchdogEvent::reason`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchdogReason {
    /// Прогресс молчал дольше `WatchdogStallSec` — зависание.
    Stall,
    /// Процесс жив дольше `WatchdogMaxRuntimeSec` — зацикливание.
    MaxRuntime,
}

/// Событие watchdog: процесс остановлен (или попытка остановки не удалась).
#[derive(Debug, Clone, Serialize)]
pub struct WatchdogEvent {
    /// PID остановленного процесса.
    pub pid: u32,
    /// Командная строка.
    pub command: String,
    /// Роль студии (если известна) — строкой для отчёта.
    pub role: Option<String>,
    /// Причина остановки.
    pub reason: WatchdogReason,
    /// Тишина прогресса на момент остановки, с.
    pub stall_sec: u64,
    /// Время жизни на момент остановки, с.
    pub runtime_sec: u64,
    /// Дерево остановлено (`false` — `taskkill` не подтвердил выход: проверить сироту).
    pub killed: bool,
}

/// Watchdog: отслеживает процессы, останавливает зависшие/зациклившиеся, пишет отчёт.
pub struct Watchdog {
    cfg: ProcConfig,
    tracked: Vec<TrackedProcess>,
}

impl Watchdog {
    /// Создать watchdog с конфиг-числами (дефолты и переопределения — `settings.json`).
    #[must_use]
    pub const fn new(cfg: ProcConfig) -> Self {
        Self {
            cfg,
            tracked: Vec::new(),
        }
    }

    /// Начать отслеживать процесс (прогресс — «с нуля»: без touch процесс будет
    /// остановлен через `WatchdogStallSec`).
    pub fn track(&mut self, pid: u32, command: &str, role: Option<Role>) {
        let now = Instant::now();
        self.tracked.push(TrackedProcess {
            pid,
            command: command.to_string(),
            role,
            started: now,
            last_progress: now,
        });
    }

    /// Отцепить процесс (штатно завершился или остановлен вручную).
    pub fn untrack(&mut self, pid: u32) {
        self.tracked.retain(|t| t.pid != pid);
    }

    /// Отметить движение прогресса (движок живёт — вызывающая сторона дёргает это
    /// из лога/очереди/порта). Неизвестный PID — no-op.
    pub fn touch(&mut self, pid: u32) {
        if let Some(t) = self.tracked.iter_mut().find(|t| t.pid == pid) {
            t.last_progress = Instant::now();
        }
    }

    /// Отслеживаемые процессы (для отладки/отчётов).
    #[must_use]
    pub fn tracked(&self) -> &[TrackedProcess] {
        &self.tracked
    }

    /// Один проход мониторинга: мёртвых отцепить, зависшие/зациклившиеся — остановить
    /// (`taskkill /F /T` + ожидание) и вернуть события; при заданном
    /// `WatchdogReportFile` — дописать события в отчёт (JSON Lines).
    ///
    /// # Errors
    ///
    /// [`ProcError::Io`] — файл отчёта не записался (события при этом уже возвращены
    /// вызывающему — останов свершился, потеря только в записи отчёта).
    pub fn poll(&mut self) -> Result<Vec<WatchdogEvent>, ProcError> {
        let now = Instant::now();
        let kill_wait = std::time::Duration::from_secs(self.cfg.watchdog_kill_wait_sec);
        let mut events: Vec<WatchdogEvent> = Vec::new();
        let mut keep: Vec<TrackedProcess> = Vec::with_capacity(self.tracked.len());
        for t in self.tracked.drain(..) {
            if !sys::process_alive(t.pid) {
                // Штатный выход — не событие (движок завершился сам); отцепляем.
                continue;
            }
            let stall = now.saturating_duration_since(t.last_progress).as_secs();
            let runtime = now.saturating_duration_since(t.started).as_secs();
            let stalled = stall >= self.cfg.watchdog_stall_sec;
            let looped = self.cfg.watchdog_max_runtime_sec > 0
                && runtime >= self.cfg.watchdog_max_runtime_sec;
            if !stalled && !looped {
                keep.push(t);
                continue;
            }
            // Останов: дерево процессов + ожидание выхода (taskkill асинхронный).
            let killed = sys::kill_tree(
                t.pid,
                kill_wait,
                Duration::from_secs(self.cfg.kill_tree_run_timeout_sec),
            )
            .is_ok();
            events.push(WatchdogEvent {
                pid: t.pid,
                command: t.command,
                role: t.role.map(|r| r.as_str().to_string()),
                reason: if stalled {
                    WatchdogReason::Stall
                } else {
                    WatchdogReason::MaxRuntime
                },
                stall_sec: stall,
                runtime_sec: runtime,
                killed,
            });
        }
        self.tracked = keep;
        if !events.is_empty() && !self.cfg.watchdog_report_file.is_empty() {
            append_report(Path::new(&self.cfg.watchdog_report_file), &events)?;
        }
        Ok(events)
    }
}

/// Дописать события в файл отчёта (JSON Lines: по строке на событие; каталог
/// создаётся при необходимости). Событие — данные для владельца («останов + отчёт»).
///
/// # Errors
///
/// [`ProcError::Io`] — файл/каталог недоступны или запись не удалась.
pub fn append_report(path: &Path, events: &[WatchdogEvent]) -> Result<(), ProcError> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| ProcError::Io {
                path: crate::error::path_str(path),
                reason: e.to_string(),
            })?;
        }
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| ProcError::Io {
            path: crate::error::path_str(path),
            reason: e.to_string(),
        })?;
    for event in events {
        // Сериализация события в JSON не падает (только POD-поля + строки).
        let line = serde_json::to_string(event).map_err(|e| ProcError::Io {
            path: crate::error::path_str(path),
            reason: format!("сериализация события: {e}"),
        })?;
        writeln!(file, "{line}").map_err(|e| ProcError::Io {
            path: crate::error::path_str(path),
            reason: e.to_string(),
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_touch_untrack_lifecycle() {
        // Временный каталог: конфиг не должен создаваться в CWD репозитория.
        let dir = std::env::temp_dir().join(format!("studio-proc-wd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let cfg = ProcConfig::load(&dir.join("settings.json"));
        let mut wd = Watchdog::new(cfg);
        wd.track(4321, "cmd /c ping -n 30", None);
        assert_eq!(wd.tracked().len(), 1);
        wd.touch(4321); // движение прогресса — процесс остаётся
        wd.untrack(4321);
        assert!(wd.tracked().is_empty());
        wd.touch(9999); // неизвестный PID — no-op, не паника
    }

    #[test]
    fn event_serializes_for_report() {
        // Отчёт (JSON Lines) — событие должно сериализоваться (поля для владельца).
        let event = WatchdogEvent {
            pid: 4321,
            command: "cmd /c ping -n 30 127.0.0.1".to_string(),
            role: Some("ComfyUI".to_string()),
            reason: WatchdogReason::Stall,
            stall_sec: 121,
            runtime_sec: 300,
            killed: true,
        };
        let json = serde_json::to_string(&event).expect("сериализация");
        assert!(json.contains("\"pid\":4321"), "json: {json}");
        assert!(json.contains("\"stall_sec\":121"), "json: {json}");
        assert!(json.contains("stall"), "reason: {json}");
    }
}
