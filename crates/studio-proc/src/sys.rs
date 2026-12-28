//! Низкоуровневые Win32-операции над процессами (windows-proc SKILL).
//!
//! - [`process_state`] / [`process_alive`] — жив ли процесс (`OpenProcess` +
//!   `GetExitCodeProcess`; `STILL_ACTIVE`);
//! - [`process_image_name`] — имя образа (`QueryFullProcessImageNameW`) — сверка PID
//!   с ожидаемым именем перед kill (защита от протухшего PID, crates AGENTS.md);
//! - [`wait_for_exit`] — ждать выхода до таймаута (`taskkill` асинхронный — windows-proc);
//! - [`kill_tree`] — останов дерева: `TASKKILL /F /T /PID` (контракт крейта) + ожидание;
//! - [`working_set_mb`] — RAM процесса (`K32GetProcessMemoryInfo`) для «Диспетчера задач»
//!   (паритет Procs.cs:32 `WorkingSet64`).
//!
//! `wmic` не используется нигде (KB5067470 — удалён из Win11); инвентаризация —
//! [`crate::inventory`] через `Get-CimInstance`.

use std::mem::size_of;
use std::ptr;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    QueryFullProcessImageNameW, TerminateProcess,
};

use crate::error::ProcError;

/// `STILL_ACTIVE` (winbase.h, 259) как u32 — для сравнения с `GetExitCodeProcess`.
/// Тип в windows-sys — `NTSTATUS` (i32); фиксируем u32-представление константы.
pub(crate) const STILL_ACTIVE_CODE: u32 = 0x103;

/// `ERROR_INVALID_PARAMETER` — процесс уже не существует.
const ERROR_INVALID_PARAMETER: i32 = 87;
/// Буфер имени образа: 4096 символов (пути длиннее — вне реальности студии).
const IMAGE_BUF_CHARS: usize = 4096;
/// МБ в байте для `WorkingSetSize`.
const MB: usize = 1024 * 1024;

/// Состояние процесса по PID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcState {
    /// Живой процесс; `image` — базовое имя образа (`None` — имя запросить не удалось).
    Alive { image: Option<String> },
    /// Процесса нет (PID свободен или уже мёртв).
    Dead,
    /// Процесс есть, но прав на запрос нет — сверить/остановить нельзя.
    NoAccess,
}

/// Жив ли процесс по PID (`OpenProcess` + `GetExitCodeProcess`).
///
/// `NoAccess` считается «живым» (консервативно: не подтверждаем смерть без данных).
#[must_use]
pub fn process_alive(pid: u32) -> bool {
    !matches!(process_state(pid), ProcState::Dead)
}

/// Состояние процесса по PID: жив/мёртв/нет доступа + имя образа для живого.
#[must_use]
pub fn process_state(pid: u32) -> ProcState {
    // SAFETY: OpenProcess с правом запроса; результат проверяется (null — отказ).
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        let err = std::io::Error::last_os_error();
        return match err.raw_os_error() {
            Some(ERROR_INVALID_PARAMETER) => ProcState::Dead,
            _ => ProcState::NoAccess, // ACCESS_DENIED и прочее — «есть, но не видно»
        };
    }
    let state = query_state(handle);
    // SAFETY: handle открыт этим вызовом и больше не нужен.
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(handle);
    }
    state
}

/// Состояние по уже открытому дескриптору процесса.
fn query_state(handle: HANDLE) -> ProcState {
    let mut code = 0u32;
    // SAFETY: handle валиден (открыт выше), buf — на стеке.
    let ok = unsafe { GetExitCodeProcess(handle, std::ptr::from_mut(&mut code)) };
    if ok == 0 {
        return ProcState::NoAccess;
    }
    if code != STILL_ACTIVE_CODE {
        return ProcState::Dead;
    }
    ProcState::Alive {
        image: process_image_name_handle(handle),
    }
}

/// Код выхода по дескриптору: `None` — процесс ещё работает (`STILL_ACTIVE`).
pub(crate) fn handle_exit_code(handle: HANDLE) -> Option<u32> {
    if handle.is_null() {
        return None;
    }
    let mut code = 0u32;
    // SAFETY: handle принадлежит вызывающему (создан CreateProcessW/OpenProcess);
    // buf — на стеке.
    let ok = unsafe { GetExitCodeProcess(handle, std::ptr::from_mut(&mut code)) };
    if ok == 0 || code == STILL_ACTIVE_CODE {
        None
    } else {
        Some(code)
    }
}

/// Жив ли процесс по дескриптору (для [`crate::manager::ManagedChild`]).
pub(crate) fn handle_alive(handle: HANDLE) -> bool {
    handle_exit_code(handle).is_none() && !handle.is_null()
}

/// Имя образа процесса по дескриптору (`QueryFullProcessImageNameW`) — базовое имя.
fn process_image_name_handle(handle: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; IMAGE_BUF_CHARS];
    let mut len = u32::try_from(buf.len()).unwrap_or(0);
    // SAFETY: buf валиден и по размеру; handle валиден.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            0, // PROCESS_NAME_IMAGE_PATHNAME (полный путь)
            buf.as_mut_ptr(),
            std::ptr::from_mut(&mut len),
        )
    };
    if ok == 0 || len == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..usize::try_from(len).ok()?]);
    // Базовое имя (паритет сверки Procs.cs: имя процесса из WMI — «cmd.exe» и т. п.).
    let name = full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string();
    Some(name)
}

/// Имя образа процесса по PID (для сверки PID-файла перед kill).
///
/// # Errors
///
/// [`ProcError::VerifyImage`] — процесс мёртв или образ не запросить (сверка
/// невозможна — kill по PID-файлу запрещён).
pub fn process_image_name(pid: u32) -> Result<String, ProcError> {
    // SAFETY: OpenProcess с правом запроса; результат проверяется.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return Err(ProcError::VerifyImage {
            pid,
            reason: crate::error::last_error_reason(),
        });
    }
    let result = process_image_name_handle(handle);
    // SAFETY: handle открыт этим вызовом.
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(handle);
    }
    result.ok_or_else(|| ProcError::VerifyImage {
        pid,
        reason: "QueryFullProcessImageNameW не вернул имя".to_string(),
    })
}

/// Ждать выхода процесса до таймаута; `true` — выход подтверждён.
///
/// Поллинг `GetExitCodeProcess` с шагом `poll` (минимум 10 мс). Открыть процесс не
/// удалось (смерть/нет доступа) — выход не подтверждается (`false`).
#[must_use]
pub fn wait_for_exit(pid: u32, timeout: Duration, poll: Duration) -> bool {
    let poll = poll.max(Duration::from_millis(10));
    // SAFETY: OpenProcess с правом запроса; результат проверяется.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return false;
    }
    let start = Instant::now();
    let mut exited = false;
    loop {
        if handle_exit_code(handle).is_some() {
            exited = true;
            break;
        }
        if start.elapsed() >= timeout {
            break;
        }
        std::thread::sleep(poll);
    }
    // SAFETY: handle открыт этим вызовом.
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(handle);
    }
    exited
}

/// Остановить дерево процессов: `taskkill /F /T /PID` (контракт крейта) + ожидание
/// выхода (`taskkill` асинхронный — windows-proc SKILL: ждать до таймаута).
///
/// Свой процесс (PID текущего процесса) — отказ: студия не трогает саму себя.
/// Процесс, уже мёртвый к моменту проверки, — успех (гонка не ошибка).
/// `run_timeout` — таймаут самого `taskkill.exe` (конфиг: `KillTreeRunTimeoutSec`)..
///
/// # Errors
///
/// [`ProcError` Kill] — процесс не завершился за `wait` (проверить сироту вручную)
/// или `taskkill` не стартовал.
pub fn kill_tree(pid: u32, wait: Duration, run_timeout: Duration) -> Result<(), ProcError> {
    if pid == std::process::id() {
        return Err(Kill::refused(pid, "это собственный процесс — отказ"));
    }
    let exe = "taskkill.exe";
    let args = ["/F", "/T", "/PID", &pid.to_string()];
    let out = crate::tools::run_tool(exe, &args, run_timeout)?;
    if wait_for_exit(pid, wait, Duration::from_millis(50)) {
        return Ok(());
    }
    match process_state(pid) {
        ProcState::Dead => Ok(()),
        _ => Err(Kill::not_exited(pid, out.code, wait)),
    }
}

/// Добить процесс до первых инструкций (ветка ошибки привязки к Job Object):
/// процесс создан с `CREATE_SUSPENDED`, внуков ещё нет — `TerminateProcess` достаточен.
pub(crate) fn terminate_suspended(handle: HANDLE) {
    if handle.is_null() {
        return;
    }
    // SAFETY: handle принадлежит вызывающему; TerminateProcess безотказен для
    // приостановленного процесса; код выхода — 1 (аварийный останов).
    unsafe {
        TerminateProcess(handle, 1);
        windows_sys::Win32::Foundation::CloseHandle(handle);
    }
}

/// RAM процесса, МБ (`K32GetProcessMemoryInfo` → `WorkingSetSize`) — паритет
/// Procs.cs:32 (`WorkingSet64 / (1 << 20)`).
///
/// `None` — процесс мёртв или RAM не запросить (строку «Диспетчера задач» пропускаем —
/// паритет Procs.cs:31–34 `catch { }`).
#[must_use]
pub fn working_set_mb(pid: u32) -> Option<u64> {
    // SAFETY: OpenProcess с правами запроса+чтения; результат проверяется.
    let handle =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: size_u32::<PROCESS_MEMORY_COUNTERS>(),
        ..Default::default()
    };
    // SAFETY: counters по размеру (cb выставлен); handle валиден.
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            handle,
            ptr::from_mut(&mut counters),
            size_u32::<PROCESS_MEMORY_COUNTERS>(),
        )
    };
    // SAFETY: handle открыт этим вызовом.
    unsafe {
        windows_sys::Win32::Foundation::CloseHandle(handle);
    }
    if ok == 0 {
        return None;
    }
    usize_to_mb(counters.WorkingSetSize)
}

/// байты → МБ (округление вниз; переполнение/отрицание — `None`).
fn usize_to_mb(bytes: usize) -> Option<u64> {
    u64::try_from(bytes.checked_div(MB)?).ok()
}

/// `size_of::<T>()` → u32 (структуры Win32 заведомо < 4 ГБ).
pub(crate) fn size_u32<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(0)
}

/// Обёртка ошибки «не удалось остановить» (сообщение = что случилось + что делать).
struct Kill;

impl Kill {
    fn refused(pid: u32, reason: &str) -> ProcError {
        ProcError::Kill {
            pid,
            reason: format!("{reason} — процесс не тронут"),
        }
    }

    fn not_exited(pid: u32, taskkill_code: i32, wait: Duration) -> ProcError {
        ProcError::Kill {
            pid,
            reason: format!(
                "taskkill /F /T вернул код {taskkill_code}, процесс не завершился за {wait:?} — \
                 проверьте сироту вручную (Get-Process/Get-CimInstance)"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OpenProcess, ProcState, query_state};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::PROCESS_SYNCHRONIZE;

    #[test]
    fn denied_exit_code_is_not_evidence_of_death() {
        // Реальный живой процесс, но дескриптор даёт право только на ожидание.
        // SAFETY: открываем свой PID, результат проверяем до использования.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, std::process::id()) };
        assert!(!handle.is_null());
        let state = query_state(handle);
        // SAFETY: этот тест владеет дескриптором и закрывает его ровно один раз.
        unsafe { CloseHandle(handle) };
        assert!(matches!(state, ProcState::NoAccess), "{state:?}");
    }
}
