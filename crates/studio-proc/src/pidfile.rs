//! PID-файлы и защита от протухшего PID (windows-proc SKILL, crates AGENTS.md).
//!
//! Контракт: «Свой запуск — только через PID-файл (`harness\service.pid`) и дерево»;
//! «Перед kill: сверить, что PID всё ещё принадлежит ожидаемому процессу
//! (переиспользование PID — реальность Windows)»; «taskkill асинхронный — ждать выхода
//! (до 3 с) и ретраить проверку».
//!
//! [`stop_by_pidfile`] — полный путь остановки: читает PID → сверяет имя образа →
//! `taskkill /F /T` → ждёт выхода (`PidVerifyWaitSec`) → результат. Протухший PID
//! (имя не совпало) — kill ЗАПРЕЩЁН ([`PidVerify::Stale`]): чужие процессы (IDE,
//! система, движки владельца) не трогаем никогда.

use std::path::Path;
use std::time::Duration;

use crate::config::ProcConfig;
use crate::error::ProcError;
use crate::sys;

/// Результат сверки PID-файла с реальным процессом.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PidVerify {
    /// PID жив И имя образа совпало с ожидаемым — можно останавливать.
    Match {
        /// PID из файла.
        pid: u32,
    },
    /// PID жив, но имя образа ДРУГОЕ — PID переиспользован; kill запрещён.
    Stale {
        /// PID из файла.
        pid: u32,
        /// Найденное имя образа (для отчёта владельцу).
        found: String,
    },
    /// PID больше не жив — останавливать нечего.
    Dead {
        /// PID из файла.
        pid: u32,
    },
    /// Имя образа запросить не удалось (процесс есть, но прав нет) — сверка невозможна,
    /// kill запрещён (консервативно).
    CannotVerify {
        /// PID из файла.
        pid: u32,
        /// Причина (что сказал Windows).
        reason: String,
    },
    /// Файла нет — сервис не запущен (или PID-файл уже удалён штатным `STOP`).
    NoFile,
}

/// Результат остановки по PID-файлу.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopOutcome {
    /// Файла нет — останавливать нечего.
    NoFile,
    /// Kill отклонён защитой от протухшего PID (процесс не тронут).
    Refused(PidVerify),
    /// Дерево остановлено (процесс завершился за ожидание).
    Killed {
        /// PID остановленного процесса.
        pid: u32,
    },
    /// `taskkill` выполнен, но выход не подтверждён за ожидание — ретрай проверки
    /// сирот/порта на вызывающей стороне (windows-proc: «потом ретраи проверки»).
    NotConfirmed {
        /// PID, выход которого не подтверждён.
        pid: u32,
    },
}

/// Записать PID в файл (родительский каталог создаётся при необходимости).
///
/// # Errors
///
/// [`ProcError::PidFileWrite`] — файл/каталог недоступны.
pub fn write_pid(path: &Path, pid: u32) -> Result<(), ProcError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|e| ProcError::PidFileWrite {
                path: crate::error::path_str(path),
                reason: e.to_string(),
            })?;
        }
    }
    std::fs::write(path, pid.to_string()).map_err(|e| ProcError::PidFileWrite {
        path: crate::error::path_str(path),
        reason: e.to_string(),
    })
}

/// Прочитать PID из файла: `Ok(None)` — файла нет; ошибка — файл битый/недоступен.
///
/// # Errors
///
/// [`ProcError::PidFileRead`] — чтение не удалось;
/// [`ProcError::PidFileMalformed`] — содержимое не число PID.
pub fn read_pid(path: &Path) -> Result<Option<u32>, ProcError> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(ProcError::PidFileRead {
                path: crate::error::path_str(path),
                reason: e.to_string(),
            });
        }
    };
    let trimmed = text.trim();
    trimmed
        .parse::<u32>()
        .map(Some)
        .map_err(|_| ProcError::PidFileMalformed {
            path: crate::error::path_str(path),
            content: trimmed.chars().take(64).collect(),
        })
}

/// Удалить PID-файл (штатный `STOP`: «убить → проверить → удалить `service.pid`»).
///
/// # Errors
///
/// [`ProcError::PidFileRead`] — удалить не удалось (файла нет — успеха; это no-op).
pub fn remove_pid(path: &Path) -> Result<(), ProcError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ProcError::PidFileRead {
            path: crate::error::path_str(path),
            reason: format!("не удалось удалить: {e}"),
        }),
    }
}

/// Сверить PID из файла с ожидаемым именем процесса (защита от протухшего PID).
///
/// # Errors
///
/// [`ProcError::PidFileMalformed`] / [`ProcError::PidFileRead`] — файл не читается.
pub fn verify_pid(path: &Path, expected_name: &str) -> Result<PidVerify, ProcError> {
    let Some(pid) = read_pid(path)? else {
        return Ok(PidVerify::NoFile);
    };
    Ok(verify_running(pid, expected_name))
}

/// Сверить живущий PID с ожидаемым именем образа.
fn verify_running(pid: u32, expected_name: &str) -> PidVerify {
    match sys::process_state(pid) {
        sys::ProcState::Dead => PidVerify::Dead { pid },
        sys::ProcState::NoAccess => PidVerify::CannotVerify {
            pid,
            reason: "процесс есть, но прав на запрос имени нет".to_string(),
        },
        sys::ProcState::Alive { image: None } => PidVerify::CannotVerify {
            pid,
            reason: "имя образа запросить не удалось".to_string(),
        },
        sys::ProcState::Alive { image: Some(image) } => {
            if image.eq_ignore_ascii_case(expected_name) {
                PidVerify::Match { pid }
            } else {
                PidVerify::Stale { pid, found: image }
            }
        }
    }
}

/// Остановить процесс по PID-файлу: сверка → `taskkill /F /T` → ожидание выхода.
///
/// Протухший PID (имя не совпало, нет доступа, файл битый) — kill НЕ выполняется
/// ([`StopOutcome::Refused`]): чужие процессы не трогаем (crates AGENTS.md).
///
/// PID-файл НЕ удаляется — удаление после успеха на вызывающей стороне
/// ([`remove_pid`]; контракт `STOP.bat`: «убить → проверить сирот/порт → удалить»).
///
/// # Errors
///
/// [`ProcError::PidFileMalformed`] / [`ProcError::PidFileRead`] — файл не читается;
/// [`ProcError::Kill`] — `taskkill` не стартовал.
pub fn stop_by_pidfile(
    path: &Path,
    expected_name: &str,
    cfg: &ProcConfig,
) -> Result<StopOutcome, ProcError> {
    let Some(pid) = read_pid(path)? else {
        return Ok(StopOutcome::NoFile);
    };
    match verify_running(pid, expected_name) {
        PidVerify::Match { pid } => {
            let wait = Duration::from_secs(cfg.pid_verify_wait_sec);
            match sys::kill_tree(
                pid,
                wait,
                Duration::from_secs(cfg.kill_tree_run_timeout_sec),
            ) {
                Ok(()) => Ok(StopOutcome::Killed { pid }),
                Err(e) => {
                    // taskkill отработал, но выход не подтверждён — не ошибка остановки,
                    // а факт «проверить сироту» (ретрай — на вызывающей стороне).
                    if matches!(e, ProcError::Kill { .. }) {
                        Ok(StopOutcome::NotConfirmed { pid })
                    } else {
                        Err(e)
                    }
                }
            }
        }
        refused => Ok(StopOutcome::Refused(refused)),
    }
}
