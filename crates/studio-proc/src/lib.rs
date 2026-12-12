//! studio-proc — студийные процессы: Job Objects (`KILL_ON_JOB_CLOSE`), watchdog,
//! 0 сирот после shutdown, инвентаризация через `Get-CimInstance`, PID-файлы,
//! детект портов через `Get-NetTCPConnection`, классификация ролей (parity-map:143).
//!
//! Зависимость: только studio-core (граница крейта: proc → core, корневой AGENTS.md).
//! Правила крейта — `AGENTS.md` рядом. Реализация: фаза 6 (задача studio-proc).
//!
//! # Модули
//!
//! - [`job`] — Job Object: `KILL_ON_JOB_CLOSE` + лимиты ресурсов из конфига;
//! - [`manager`] — запуск дочерних процессов (`CREATE_SUSPENDED` → привязка →
//!   `ResumeThread`), `kill_all`, закрытие менеджера добивает дерево — 0 сирот;
//! - [`pidfile`] — PID-файлы + защита от протухшего PID (сверка имени образа);
//! - [`watchdog`] — останов зависших/зациклившихся процессов + отчёт (JSON Lines);
//! - [`ports`] — детект портов 8188/11434/8190 через `Get-NetTCPConnection`
//!   (не `netstat`; `wmic` не используется — KB5067470);
//! - [`inventory`] — «Диспетчер задач» студии: `Get-CimInstance Win32_Process` +
//!   RAM + VRAM (паритет Procs.cs);
//! - [`classify`] — процесс → роль из 11 ролей (Procs.cs:53–71, parity-map:143);
//! - [`nvidia`] — видеопамять через `nvidia-smi` (внешний инструмент, не движок);
//! - [`tools`] — запуск внешних инструментов с таймаутом + разбор CSV;
//! - [`sys`] — низкоуровневые Win32-операции (живость, образ, ожидание выхода,
//!   `taskkill /F /T`, RAM);
//! - [`config`] — числа только из `settings.json` (AGENTS.md:30; parity-map:155);
//! - [`error`] — ошибки (`thiserror`; сообщение = «что случилось + что сделать»).
//!
//! # Честность объёма (отчёт studio-proc)
//!
//! - Health/VRAM-мониторинг (parity-map:103/:145) — ВНЕ этого крейта (решение
//!   тимлида: раздел между proc и media). Естественные точки интеграции:
//!   [`nvidia::gpu_summary`] (сводка GPU для Health) и [`ports::detect_ports`]
//!   (живость сервисов); пороги Health — уже в [`studio_core::Settings`]
//!   (`health_*`), забирает их studio-media.
//! - Подключение к cli/демону — фаза 7 (крейт здесь — библиотека).

pub mod classify;
pub mod config;
pub mod error;
pub mod inventory;
pub mod job;
pub mod manager;
pub mod nvidia;
pub mod pidfile;
pub mod ports;
pub mod sys;
pub mod tools;
pub mod watchdog;

pub use classify::{Role, classify, describe};
pub use config::{ProcConfig, ProcKeys};
pub use error::ProcError;
pub use inventory::{
    ProcInfo, StudioProcess, disk_free_gb, find_comfy, free_ram_gb, kill_studio_process,
    list_processes, studio_processes,
};
pub use job::{Job, JobLimits, JobStatus};
pub use manager::{ChildInfo, KillResult, ManagedChild, ProcessManager, SpawnSpec};
pub use nvidia::{GpuSnapshot, gpu_summary, parse_gpu_line, vram_by_pid};
pub use pidfile::{
    PidVerify, StopOutcome, read_pid, remove_pid, stop_by_pidfile, verify_pid, write_pid,
};
pub use ports::{ListeningPort, detect_ports, is_port_listening};
pub use watchdog::{TrackedProcess, Watchdog, WatchdogEvent, WatchdogReason, append_report};
