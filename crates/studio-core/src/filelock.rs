//! Файловый замок записи состояния — `queue.json`/`settings.json` (AIS-10, plans/08 шаг 1).
//!
//! Один владелец состояния: у каждого файла состояния — ОДИН процесс-владелец и межпроцессный
//! замок (правило state-owner). Замок — lock-файл рядом с целью
//! (`<file>.lock`): PID владельца и время захвата; создание — `create_new`
//! (std-эквивалент `O_EXCL`).
//!
//! Контракт (правило state-owner: тихий no-op запрещён):
//! - повторный захват занятого замка — явная ошибка [`LockError::Busy`] (PID держателя +
//!   время захвата), а не тихий пропуск записи;
//! - lock-файл от мёртвого PID (владелец упал) — пересоздание с записью в журнал
//!   (append-only); битый lock-файл (PID не разобрать) — так же, с пометкой в журнале;
//! - [`write_locked`] — запись под замком атомарна: write-temp + rename.
//!
//! Живость PID проверяется `tasklist /FI "PID eq N"` — без новых зависимостей (std живости
//! процесса не даёт; windows-sys в чистый домен не тянем). Живой PID → [`LockError::Busy`];
//! мёртвый или неразборчивый lock → пересоздание + журнал. Живость проверить не удалось —
//! fail-closed: замок считается занятым (явная ошибка безопаснее кражи замка у живого
//! владельца).
//!
//! Фасады `settings.json`/`queue.json` пишут под этим замком СВОИМИ схемами (с `.bak` —
//! паритет C#); [`write_locked`] — простой примитив «запись под замком» для других состояний.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use thiserror::Error;

/// Ошибка файлового замка (thiserror; сообщение = «что случилось + что сделать»).
#[derive(Debug, Error)]
pub enum LockError {
    /// Замок записи занят другим процессом: запись НЕ выполнена. Дождись освобождения
    /// или проверь процесс-держателя (PID в сообщении).
    #[error(
        "замок записи {path} занят процессом {holder_pid} (захвачен {since}) — запись не выполнена; дождись освобождения или проверь процесс {holder_pid}"
    )]
    Busy {
        /// Защищаемый файл (цель замка).
        path: String,
        /// PID процесса, держащего замок.
        holder_pid: u32,
        /// Время захвата lock-файла (ISO UTC; пустая строка, если в lock-файле его нет).
        since: String,
    },

    /// Ошибка файловой системы при работе с lock-файлом или журналом.
    #[error("не удалось выполнить замок записи {path}: {reason}")]
    Io {
        /// Путь, на котором произошла ошибка.
        path: String,
        /// Причина (сообщение ОС).
        reason: String,
    },
}

/// Эксклюзивный замок записи файла состояния. Держится до конца записи;
/// освобождение — по выходу из области видимости ([`Drop`]).
#[derive(Debug)]
pub struct FileLock {
    target: PathBuf,
    lock_path: PathBuf,
}

impl FileLock {
    /// Захватить замок записи `target`.
    ///
    /// Lock-файл — `<target>.lock` рядом с целью; создание — `create_new` (`O_EXCL`):
    /// замок занят живым процессом → [`LockError::Busy`]; держатель мёртв или lock-файл
    /// битый → пересоздание с записью в журнал (`journal`, append-only).
    ///
    /// # Errors
    ///
    /// [`LockError::Busy`] — замок занят живым процессом (или живость проверить не удалось —
    /// fail-closed); [`LockError::Io`] — ошибка создания/чтения lock-файла или журнала.
    pub fn acquire(target: &Path, journal: &Path) -> Result<Self, LockError> {
        let lock_path = lock_path_for(target);
        acquire_inner(target, &lock_path, journal)
    }

    /// Защищаемый файл (цель замка).
    #[must_use]
    pub fn target(&self) -> &Path {
        &self.target
    }

    /// Путь lock-файла замка (`<target>.lock`).
    #[must_use]
    pub fn lock_path(&self) -> &Path {
        &self.lock_path
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // Освобождение best-effort: lock-файл свой — удаляем. Уже удалён (внешне) —
        // делать нечего; ошибка не сообщается (Drop не может вернуть ошибку).
        let _ = fs::remove_file(&self.lock_path);
    }
}

/// Записать `text` в `target` под замком атомарно: write-temp + rename.
///
/// Временный файл — `<target>.<pid>.tmp` (уникален на процесс, образец C# Settings.cs:74);
/// rename внутри одного тома на Windows атомарен: читатель видит либо старый файл, либо
/// новый ЦЕЛИКОМ (состояния «между двумя записями» нет). При сбое `.tmp` удаляется,
/// цель остаётся целой.
///
/// # Errors
///
/// [`LockError::Busy`] — замок занят (запись НЕ выполнена, цель цела);
/// [`LockError::Io`] — ошибка записи/переименования.
pub fn write_locked(target: &Path, journal: &Path, text: &str) -> Result<(), LockError> {
    let _lock = FileLock::acquire(target, journal)?;
    let tmp = PathBuf::from(format!(
        "{}.{}.tmp",
        target.to_string_lossy(),
        std::process::id()
    ));
    if let Err(e) = fs::write(&tmp, text) {
        let _ = fs::remove_file(&tmp);
        return Err(io_error(&tmp, &e));
    }
    if let Err(e) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(io_error(target, &e));
    }
    Ok(())
}

/// Путь lock-файла: `<target>.lock` рядом с целью.
fn lock_path_for(target: &Path) -> PathBuf {
    PathBuf::from(format!("{}.lock", target.to_string_lossy()))
}

fn acquire_inner(target: &Path, lock_path: &Path, journal: &Path) -> Result<FileLock, LockError> {
    // 1. Первый захват: create_new (O_EXCL).
    match create_lock(lock_path) {
        Ok(()) => return Ok(locked(target, lock_path)),
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(io_error(lock_path, &e)),
        Err(_) => {}
    }
    // 2. Замок существует: читаем держателя.
    let holder = match read_holder(lock_path) {
        Ok(h) => h,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Гонка: lock-файл исчез между проверками — один повтор создания.
            create_lock(lock_path).map_err(|e| io_error(lock_path, &e))?;
            return Ok(locked(target, lock_path));
        }
        Err(e) => return Err(io_error(lock_path, &e)),
    };
    // 3. Держатель жив — явная ошибка Busy (не тихий no-op).
    if let Some((pid, since)) = &holder {
        if pid_alive(*pid) {
            return Err(LockError::Busy {
                path: target.to_string_lossy().into_owned(),
                holder_pid: *pid,
                since: since.clone(),
            });
        }
    }
    // 4. Держатель мёртв (или lock-файл битый — PID не разобрать): пересоздание
    //    с записью в журнал (явно, не молча). Журнал — ПЕРЕД пересозданием: запись
    //    аудита не теряется, даже если пересоздание упадёт.
    journal_stale(journal, lock_path, holder.map(|(pid, _)| pid))?;
    remove_lock(lock_path)?;
    create_lock(lock_path).map_err(|e| io_error(lock_path, &e))?;
    Ok(locked(target, lock_path))
}

fn locked(target: &Path, lock_path: &Path) -> FileLock {
    FileLock {
        target: target.to_path_buf(),
        lock_path: lock_path.to_path_buf(),
    }
}

/// Создать lock-файл (`create_new` = `O_EXCL`) и записать PID владельца + время захвата.
/// Сбой записи — lock-файл удаляется (иначе остался бы битый замок от себя же).
fn create_lock(lock_path: &Path) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(lock_path)?;
    let line = format!("{}\n{}\n", std::process::id(), iso_utc_now());
    if let Err(e) = file.write_all(line.as_bytes()) {
        let _ = fs::remove_file(lock_path);
        return Err(e);
    }
    Ok(())
}

/// Держатель из lock-файла: (PID, время захвата). `None` — файл битый/пустой
/// (PID не разобрать). Ошибка чтения (отлично от `NotFound`) — к вызывающему.
fn read_holder(lock_path: &Path) -> io::Result<Option<(u32, String)>> {
    let text = fs::read_to_string(lock_path)?;
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(pid) = lines.next().and_then(|l| l.parse::<u32>().ok()) else {
        return Ok(None);
    };
    let since = lines.next().unwrap_or_default().to_string();
    Ok(Some((pid, since)))
}

fn remove_lock(lock_path: &Path) -> Result<(), LockError> {
    match fs::remove_file(lock_path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_error(lock_path, &e)),
    }
}

/// Запись в журнал (append-only): протухший замок пересоздан.
fn journal_stale(
    journal: &Path,
    lock_path: &Path,
    holder_pid: Option<u32>,
) -> Result<(), LockError> {
    let why = match holder_pid {
        Some(pid) => format!("держатель PID {pid} мёртв"),
        None => "lock-файл неразборчив (PID не определён)".to_string(),
    };
    let line = format!(
        "{} пересоздан протухший замок {} ({why})\n",
        iso_utc_now(),
        lock_path.display()
    );
    if let Some(parent) = journal.parent() {
        fs::create_dir_all(parent).map_err(|e| io_error(parent, &e))?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(journal)
        .map_err(|e| io_error(journal, &e))?;
    file.write_all(line.as_bytes())
        .map_err(|e| io_error(journal, &e))
}

fn io_error(path: &Path, e: &io::Error) -> LockError {
    LockError::Io {
        path: path.to_string_lossy().into_owned(),
        reason: e.to_string(),
    }
}

/// Жив ли процесс `pid`: `tasklist /FI "PID eq N" /NH` (без новых зависимостей).
///
/// Живой: строка с образом и PID; мёртвый: «No tasks are running…» — локализация не
/// важна, ищем PID как отдельный токен. При отказе `tasklist` сохраняем замок
/// (fail-closed: явный Busy безопаснее кражи замка у живого держателя).
fn pid_alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    match std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
    {
        Err(_) => true,
        Ok(out) => retain_lock(
            pid,
            out.status.success() && out.stderr.is_empty(),
            &out.stdout,
        ),
    }
}

fn retain_lock(pid: u32, success: bool, stdout: &[u8]) -> bool {
    if !success || stdout.trim_ascii().is_empty() {
        return true;
    }
    let expected = pid.to_string();
    String::from_utf8_lossy(stdout)
        .split_whitespace()
        .any(|tok| tok == expected)
}

/// Текущее время в ISO UTC (`2026-12-15T16:00:00Z`).
fn iso_utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    iso_utc(secs)
}

fn iso_utc(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX);
    let tod = secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

/// Дни от эпохи (1970-01-01) — civil-алгоритм Хиннанта (дубль `settings.rs::civil_from_days`:
/// самодостаточность модуля; объединить при третьем пользователе).
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::retain_lock;

    #[test]
    fn uncertain_pid_probe_never_unlocks_another_writer() {
        assert!(retain_lock(42, false, b"access denied"));
        assert!(retain_lock(42, true, b" \r\n"));
        assert!(retain_lock(42, true, b"ais.exe   42  Console"));
        assert!(!retain_lock(42, true, b"INFO: No tasks are running."));
    }
}
