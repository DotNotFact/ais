//! «Диспетчер задач» студии — источник данных (паритет Procs.cs; parity-map:115).
//!
//! Инвентаризация — `Get-CimInstance Win32_Process` (windows-proc SKILL: `wmic`
//! удалён из Win11, KB5067470 — не использовать). Колонки: `ProcessId`,
//! `ParentProcessId`, `Name`, `CommandLine`, `ExecutablePath` (Procs.cs:19 +
//! `ParentProcessId` для дерева).
//!
//! - [`list_processes`] — все процессы (сырые данные WMI);
//! - [`studio_processes`] — отфильтрованные по ролей ([`crate::classify`]) + RAM
//!   (`K32GetProcessMemoryInfo`) + VRAM (`nvidia-smi`), отсортированные по роли
//!   (Procs.cs:36 `OrderBy(Role)`); свой процесс исключается (Procs.cs:28);
//! - [`find_comfy`] — только `ComfyUI`: запрос по `python.exe` (Procs.cs:40–51);
//! - [`kill_studio_process`] — останов по решению владельца (Procs.cs:106–109:
//!   `Kill(entireProcessTree)` + `WaitForExit(5000)`; здесь — `taskkill /F /T` +
//!   ожидание из конфига).
//!
//! Видеопамять — вызов `nvidia-smi` (внешний инструмент, НЕ движок).

use std::time::Duration;

use crate::classify::{self, Role};
use crate::config::ProcConfig;
use crate::error::ProcError;
use crate::nvidia;
use crate::sys;
use crate::tools::{self, parse_csv, run_tool};

/// Строка `Win32_Process` (данные `Get-CimInstance`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    /// PID.
    pub pid: u32,
    /// PID родителя (для дерева «кто кого породил»).
    pub parent_pid: u32,
    /// Имя образа («cmd.exe», «python.exe» — как в WMI).
    pub name: String,
    /// Командная строка (пустая — недоступна/не задана).
    pub command_line: String,
    /// Путь исполняемого файла (пустой — недоступен).
    pub executable_path: String,
}

/// Процесс студии в «Диспетчере задач» (паритет `GenProcess`, Procs.cs:7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioProcess {
    /// PID.
    pub pid: u32,
    /// Роль студии (11 ролей — parity-map:143).
    pub role: Role,
    /// «Что» — описание роли (Procs.cs:56–69).
    pub what: &'static str,
    /// Имя образа.
    pub name: String,
    /// Командная строка.
    pub command_line: String,
    /// Рабочее множество, МБ (Procs.cs:32 `WorkingSet64 / (1 << 20)`).
    pub ram_mb: u64,
    /// Видеопамять, МБ (`nvidia-smi`; 0 — WDDM не отдала или GPU нет — Procs.cs:73).
    pub vram_mb: u64,
}

/// Все процессы системы: `Get-CimInstance Win32_Process` (Procs.cs:19).
///
/// # Errors
///
/// [`ProcError::ToolStart`] / [`ProcError::ToolTimeout`] / [`ProcError::ToolFailed`] —
/// PowerShell не отдал данные; [`ProcError::Parse`] — вывод не разбирается.
pub fn list_processes(cfg: &ProcConfig) -> Result<Vec<ProcInfo>, ProcError> {
    let script = "$ErrorActionPreference='Stop';\
         Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CommandLine,ExecutablePath | \
         ConvertTo-Csv -NoTypeInformation";
    let args = tools::ps_args(script);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run_tool(
        &cfg.powershell_exe,
        &arg_refs,
        Duration::from_secs(cfg.ps_timeout_sec),
    )?;
    if out.code != 0 {
        return Err(ProcError::ToolFailed {
            exe: cfg.powershell_exe.clone(),
            code: out.code,
            stderr: out.stderr.trim().to_string(),
        });
    }
    parse_proc_infos(&out.stdout)
}

/// Процессы студии: роли + RAM + VRAM, сортировка по роли (Procs.cs:15–37).
///
/// Свой процесс исключается (Procs.cs:28); процесс, который между WMI-запросом и
/// замером RAM уже умер, пропускается (Procs.cs:31–34 `catch { }`).
///
/// # Errors
///
/// См. [`list_processes`].
pub fn studio_processes(cfg: &ProcConfig) -> Result<Vec<StudioProcess>, ProcError> {
    let infos = list_processes(cfg)?;
    // VRAM по PID (Procs.cs:17 `VramByPid()`); ошибка nvidia-smi → пустая карта
    // (паритет Procs.cs:89 `catch { }` — «Диспетчер задач» живёт без видеопамяти).
    let vram: std::collections::HashMap<u32, u64> = nvidia::vram_by_pid(cfg)
        .unwrap_or_default()
        .into_iter()
        .collect();
    let self_pid = std::process::id();
    let mut result: Vec<StudioProcess> = infos
        .iter()
        .filter_map(|info| {
            if info.pid == self_pid {
                return None;
            }
            let (role, what) = classify::classify(info, &cfg.ai_root)?;
            let ram_mb = sys::working_set_mb(info.pid)?;
            Some(StudioProcess {
                pid: info.pid,
                role,
                what,
                name: info.name.clone(),
                command_line: info.command_line.clone(),
                ram_mb,
                vram_mb: vram.get(&info.pid).copied().unwrap_or(0),
            })
        })
        .collect();
    // Procs.cs:36 — OrderBy(Role): сортировка по имени роли (ordinal, как в C#).
    result.sort_by(|a, b| a.role.as_str().cmp(b.role.as_str()));
    Ok(result)
}

/// Свободная оперативная память, ГБ (Health.cs:197–206 `FreeRamGb`: WMI
/// `FreePhysicalMemory` в КБ → `/1024/1024`).
///
/// Отличие от C#: там при ошибке
/// возвращается сентинел 99 («всё свободно») — здесь честный `None`.
#[must_use]
pub fn free_ram_gb(cfg: &ProcConfig) -> Option<f64> {
    let script = "$ErrorActionPreference='Stop'; \
         (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory";
    let out = tools::run_tool(
        &cfg.powershell_exe,
        &tools::ps_args(script)
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        std::time::Duration::from_secs(cfg.ps_timeout_sec),
    )
    .ok()?;
    if out.code != 0 {
        return None;
    }
    let kb: f64 = out.stdout.trim().parse().ok()?;
    Some(kb / 1024.0 / 1024.0)
}

fn output_drive(root: &std::path::Path) -> Option<char> {
    use std::path::{Component, Prefix};
    let Component::Prefix(prefix) = root.components().next()? else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) if drive.is_ascii_alphabetic() => {
            Some(char::from(drive))
        }
        _ => None,
    }
}

/// Свободное место на диске корня `root`, ГБ (Health.cs:64–66: `DriveInfo`
/// корня `OutputRoot`, `/1e9`). `None` — PowerShell не отдал число.
#[must_use]
pub fn disk_free_gb(cfg: &ProcConfig, root: &std::path::Path) -> Option<f64> {
    // Windows PowerShell can return an empty PSDrive.Free in restricted sessions.
    let drive = output_drive(root)?;
    let script = format!(
        "$ErrorActionPreference='Stop'; [System.IO.DriveInfo]::new('{drive}:').AvailableFreeSpace"
    );
    let out = tools::run_tool(
        &cfg.powershell_exe,
        &tools::ps_args(&script)
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        std::time::Duration::from_secs(cfg.ps_timeout_sec),
    )
    .ok()?;
    if out.code != 0 {
        return None;
    }
    let bytes: f64 = out.stdout.trim().parse().ok()?;
    (bytes.is_finite() && bytes >= 0.0).then_some(bytes / 1e9)
}

/// Найти `ComfyUI` (Procs.cs:40–51): запрос только по `python.exe` (меню рисуется
/// мгновенно — без обхода всех процессов), командная строка содержит `ComfyUI\main.py`.
///
/// # Errors
///
/// См. [`list_processes`].
pub fn find_comfy(cfg: &ProcConfig) -> Result<Option<ProcInfo>, ProcError> {
    let script = "$ErrorActionPreference='Stop';\
         Get-CimInstance Win32_Process -Filter \"Name='python.exe'\" | \
         ConvertTo-Csv -NoTypeInformation";
    let args = tools::ps_args(script);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let out = run_tool(
        &cfg.powershell_exe,
        &arg_refs,
        Duration::from_secs(cfg.ps_timeout_sec),
    )?;
    if out.code != 0 {
        return Err(ProcError::ToolFailed {
            exe: cfg.powershell_exe.clone(),
            code: out.code,
            stderr: out.stderr.trim().to_string(),
        });
    }
    let infos = parse_proc_infos(&out.stdout)?;
    Ok(infos
        .into_iter()
        .find(|i| i.command_line.to_lowercase().contains("comfyui\\main.py")))
}

/// Остановить процесс студии (Procs.cs:106–109): дерево + ожидание из конфига
/// (`KillTreeWaitSec`; C# — `WaitForExit(5000)`).
///
/// Вызывается «Диспетчером задач» по решению владельца; чужие процессы студия не
/// трогает (crates AGENTS.md) — список кандидатов даёт [`studio_processes`].
///
/// # Errors
///
/// [`ProcError::Kill`] — дерево не остановлено за ожидание (проверить сироту).
pub fn kill_studio_process(pid: u32, cfg: &ProcConfig) -> Result<(), ProcError> {
    sys::kill_tree(
        pid,
        Duration::from_secs(cfg.kill_tree_wait_sec),
        Duration::from_secs(cfg.kill_tree_run_timeout_sec),
    )
}

/// Разбор CSV `Win32_Process` (колонки — по имени заголовка, порядок колонок
/// PowerShell не гарантируем; пустые поля — недоступные CommandLine/ExecutablePath).
fn parse_proc_infos(text: &str) -> Result<Vec<ProcInfo>, ProcError> {
    let rows = parse_csv(text).map_err(|e| ProcError::Parse {
        tool: "Get-CimInstance Win32_Process".to_string(),
        reason: e,
    })?;
    let Some(header) = rows.first() else {
        return Ok(Vec::new());
    };
    let col = |name: &str| {
        tools::column_index(header, name).ok_or_else(|| ProcError::Parse {
            tool: "Get-CimInstance Win32_Process".to_string(),
            reason: format!("в заголовке нет колонки {name}: {header:?}"),
        })
    };
    let pid_col = col("ProcessId")?;
    let parent_col = col("ParentProcessId")?;
    let name_col = col("Name")?;
    let cmd_col = col("CommandLine")?;
    let exe_col = col("ExecutablePath")?;
    let mut result = Vec::with_capacity(rows.len() - 1);
    for row in rows.iter().skip(1) {
        let Some(pid_s) = row.get(pid_col) else {
            continue;
        };
        let Ok(pid) = pid_s.parse::<u32>() else {
            continue;
        };
        let field = |idx: usize| row.get(idx).cloned().unwrap_or_default();
        result.push(ProcInfo {
            pid,
            parent_pid: field(parent_col).parse().unwrap_or(0),
            name: field(name_col),
            command_line: field(cmd_col),
            executable_path: field(exe_col),
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_proc_infos_by_header_names() {
        // CSV с колонками в порядке, отличном от ожидаемого, — разбор по именам.
        let text = "\"Name\",\"ProcessId\",\"CommandLine\",\"ExecutablePath\",\"ParentProcessId\"\n\
                    \"cmd.exe\",\"4321\",\"cmd /c ping -n 2 127.0.0.1\",\"C:\\Windows\\System32\\cmd.exe\",\"999\"\n";
        let infos = parse_proc_infos(text).expect("валидный CSV");
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].pid, 4321);
        assert_eq!(infos[0].parent_pid, 999);
        assert_eq!(infos[0].name, "cmd.exe");
        assert_eq!(infos[0].command_line, "cmd /c ping -n 2 127.0.0.1");
    }

    #[test]
    fn parse_proc_infos_missing_columns_is_error() {
        // Битый заголовок — честная ошибка, не тихий пустой список.
        let text = "\"Foo\",\"Bar\"\n\"1\",\"2\"\n";
        let err = parse_proc_infos(text).expect_err("нет ProcessId");
        assert!(matches!(err, ProcError::Parse { .. }), "получено: {err:?}");
    }

    #[cfg(windows)]
    #[test]
    fn disk_query_only_interpolates_the_drive_letter() {
        use std::path::Path;
        assert_eq!(
            super::output_drive(Path::new(r"D:\work's files")),
            Some('D')
        );
        assert_eq!(super::output_drive(Path::new(r"\\?\E:\data")), Some('E'));
        assert_eq!(super::output_drive(Path::new(r"\\host\share")), None);
        assert_eq!(super::output_drive(Path::new("relative")), None);
    }

    #[test]
    fn parse_proc_infos_empty_output() {
        // Пустой вывод (теоретически невозможен для Win32_Process, но защита есть).
        assert_eq!(parse_proc_infos("").expect("пусто"), Vec::<ProcInfo>::new());
    }
}
