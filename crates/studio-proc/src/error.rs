//! Ошибки studio-proc (thiserror; AGENTS.md: в либах только thiserror).
//!
//! Сообщение = «что случилось + что сделать» (правило studio-core, образец 3.4).

use std::path::Path;

/// Ошибка операции с процессами/конфигом студии.
///
/// Win32-код ошибки включён в сообщение по факту (`std::io::Error` из
/// `from_raw_os_error` даёт человекочитаемое описание кода).
#[derive(Debug, thiserror::Error)]
pub enum ProcError {
    /// `CreateJobObjectW` отказал (нехватка прав/ресурсов): менеджер процессов не создан.
    #[error(
        "не удалось создать Job Object: {reason} (код {code}) — проверьте, не ограничен ли объект заданием группы Windows"
    )]
    CreateJob { code: u32, reason: String },

    /// `SetInformationJobObject` отказал (битый набор лимитов): Job Object не настроен.
    #[error(
        "не удалось задать лимиты Job Object: {reason} (код {code}) — проверьте JobMemoryLimitMb/JobProcessMemoryLimitMb в settings.json"
    )]
    SetJobLimits { code: u32, reason: String },

    /// `QueryInformationJobObject` отказал: состояние Job Object неизвестно.
    #[error("не удалось запросить состояние Job Object: {reason} (код {code})")]
    QueryJob { code: u32, reason: String },

    /// Процесс не привязан к Job Object (`AssignProcessToJobObject`): защита от сирот
    /// не действует для него; процесс сразу добит, чтобы не осталось полумеры.
    #[error(
        "не удалось привязать процесс {pid} к Job Object: {reason} (код {code}) — процесс остановлен, сирот не осталось"
    )]
    Assign { pid: u32, code: u32, reason: String },

    /// Дочерний процесс не запустился (`CreateProcessW`): путь/аргументы/права.
    #[error("не удалось запустить {program}: {reason} (код {code}) — проверьте путь и аргументы")]
    Spawn {
        program: String,
        code: u32,
        reason: String,
    },

    /// Внешний инструмент не стартовал (`CreateProcessW` для taskkill/PowerShell/`nvidia-smi`).
    #[error(
        "не удалось запустить {exe}: {reason} — проверьте установку ({exe} вызывается по имени из PATH или из конфига)"
    )]
    ToolStart { exe: String, reason: String },

    /// Останов дерева не удался: процесс жив после `taskkill /F /T` (проверить сироту).
    #[error("не удалось остановить процесс {pid}: {reason}")]
    Kill { pid: u32, reason: String },

    /// Внешний инструмент не завершился за отведённое время — убит по таймауту
    /// (windows-proc SKILL: «таймауты на все внешние вызовы»).
    #[error(
        "{exe} не завершился за {secs} с — убит по таймауту; попробуйте увеличить таймаут в settings.json"
    )]
    ToolTimeout { exe: String, secs: u64 },

    /// Внешний инструмент вернул ненулевой код: `{stderr}` — причина от инструмента.
    #[error("{exe} завершился с ошибкой (код {code}): {stderr}")]
    ToolFailed {
        exe: String,
        code: i32,
        stderr: String,
    },

    /// Вывод инструмента не разбирается (ожидался CSV/числа).
    #[error("нельзя разобрать вывод {tool}: {reason}")]
    Parse { tool: String, reason: String },

    /// PID-файл отсутствует — убивать нечего (нормально после штатного `STOP`).
    #[error("PID-файл {path} отсутствует — процесс уже остановлен или файл удалён")]
    PidFileMissing { path: String },

    /// PID-файл не читается (права/диск).
    #[error("нельзя прочитать PID-файл {path}: {reason}")]
    PidFileRead { path: String, reason: String },

    /// PID-файл не записывается (каталог/права).
    #[error("нельзя записать PID-файл {path}: {reason}")]
    PidFileWrite { path: String, reason: String },

    /// Содержимое PID-файла — не число PID: файл устарел/повреждён; удалите файл.
    #[error(
        "PID-файл {path} повреждён: «{content}» — это не PID; удалите файл и перезапустите сервис"
    )]
    PidFileMalformed { path: String, content: String },

    /// Имя образа процесса получить не удалось (`OpenProcess`/`QueryFullProcessImageNameW`):
    /// сверка PID с ожидаемым именем невозможна — kill по PID-файлу запрещён
    /// (защита от протухшего PID, crates/studio-proc/AGENTS.md).
    #[error(
        "нельзя сверить имя процесса {pid}: {reason} — kill по PID-файлу отклонён (защита от протухшего PID)"
    )]
    VerifyImage { pid: u32, reason: String },

    /// Операция с файлом отчёта/конфига на диске.
    #[error("ошибка файла {path}: {reason}")]
    Io { path: String, reason: String },
}

/// Последний Win32-код ошибки потока (`GetLastError`) → u32; нет кода → 0.
pub(crate) fn last_error_code() -> u32 {
    std::io::Error::last_os_error()
        .raw_os_error()
        .and_then(|c| u32::try_from(c).ok())
        .unwrap_or(0)
}

/// Последняя Win32-ошибка потока → человекочитаемое описание.
pub(crate) fn last_error_reason() -> String {
    std::io::Error::last_os_error().to_string()
}

/// Путь для сообщений ошибок (кратко, без кавычек).
pub(crate) fn path_str(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
