//! Job Object Windows: ядро гарантии «0 сирот» (windows-proc SKILL, crates AGENTS.md).
//!
//! [`Job`] создаётся с `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`: закрытие дескриптора
//! (в т. ч. при падении менеджера/демона) добивает ВСЁ дерево привязанных процессов —
//! сироты не остаются. Лимиты ресурсов (память процесса/задании, число процессов) —
//! только из конфига ([`crate::config::ProcConfig`]).
//!
//! Привязка (`assign`) выполняется для процесса, созданного с `CREATE_SUSPENDED`
//! ([`crate::manager::ProcessManager::spawn`]) — до первых инструкций процесса,
//! гонка «успел породить внука до привязки» исключена.
//!
//! Win11-контракт: только `CreateJobObjectW`/`SetInformationJobObject`/
//! `AssignProcessToJobObject`/`QueryInformationJobObject` (без `wmic` — KB5067470).

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_JOB_MEMORY, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};

use crate::error::ProcError;

/// МБ → байты для лимитов Job Object.
const MB: u64 = 1024 * 1024;

/// Лимиты ресурсов Job Object (0 — лимит не задан). Только из конфига (AGENTS.md:30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct JobLimits {
    /// Лимит памяти одного процесса в задании, МБ (`ProcessMemoryLimit`).
    pub process_memory_limit_mb: u64,
    /// Лимит памяти всего задания, МБ (`JobMemoryLimit`).
    pub job_memory_limit_mb: u64,
    /// Максимум процессов в задании (`ActiveProcessLimit`).
    pub active_process_limit: u32,
}

/// Состояние Job Object — `QueryInformationJobObject` (лимиты + статистика процессов).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobStatus {
    /// `KILL_ON_JOB_CLOSE` задан — закрытие дескриптора добьёт дерево (0 сирот).
    pub kill_on_close: bool,
    /// Лимит памяти процесса, байт (0 — не задан).
    pub process_memory_limit_bytes: u64,
    /// Лимит памяти задания, байт (0 — не задан).
    pub job_memory_limit_bytes: u64,
    /// Лимит числа процессов (0 — не задан).
    pub active_process_limit: u32,
    /// Всего процессов было привязано (счётчик Windows).
    pub total_processes: u32,
    /// Процессов сейчас в задании (счётчик Windows).
    pub active_processes: u32,
}

/// Дескриптор Job Object с `KILL_ON_JOB_CLOSE`.
///
/// `Drop` закрывает дескриптор → Windows добивает всё дерево привязанных процессов.
/// Это штатный shutdown: «закрытие окна UI ≠ shutdown» — здесь shutdown = закрытие
/// [`ProcessManager`](crate::manager::ProcessManager), который владеет этим Job.
#[derive(Debug)]
pub struct Job {
    handle: HANDLE,
}

impl Job {
    /// Создать Job Object с `KILL_ON_JOB_CLOSE` и лимитами из конфига.
    ///
    /// # Errors
    ///
    /// [`ProcError::CreateJob`] — `CreateJobObjectW` отказал;
    /// [`ProcError::SetJobLimits`] — лимиты не заданы (в т. ч. переполнение МБ→байты).
    pub fn create(limits: &JobLimits) -> Result<Self, ProcError> {
        // SAFETY: CreateJobObjectW(null, null) — дескриптор без атрибутов наследования,
        // безымянное задание; результат проверяется на null.
        let handle = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if handle.is_null() {
            return Err(ProcError::CreateJob {
                code: crate::error::last_error_code(),
                reason: crate::error::last_error_reason(),
            });
        }
        let mut job = Self { handle };
        if let Err(e) = job.apply_limits(limits) {
            // Лимиты не встали — задание не пригодно; закрываем дескриптор один раз
            // (Drop после возврата ошибки не вызывается — handle обнулён в close()).
            job.close();
            return Err(e);
        }
        Ok(job)
    }

    /// Задать лимиты (`JobObjectExtendedLimitInformation`).
    fn apply_limits(&self, limits: &JobLimits) -> Result<(), ProcError> {
        let mut ext = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // KILL_ON_JOB_CLOSE — всегда: это ядро «0 сирот», не опция конфига.
        ext.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if limits.process_memory_limit_mb != 0 {
            let bytes = mb_to_bytes(limits.process_memory_limit_mb).ok_or_else(|| {
                ProcError::SetJobLimits {
                    code: 0,
                    reason: format!(
                        "лимит процесса {} МБ не помещается в адресное пространство",
                        limits.process_memory_limit_mb
                    ),
                }
            })?;
            ext.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            ext.ProcessMemoryLimit = bytes;
        }
        if limits.job_memory_limit_mb != 0 {
            let bytes =
                mb_to_bytes(limits.job_memory_limit_mb).ok_or_else(|| ProcError::SetJobLimits {
                    code: 0,
                    reason: format!(
                        "лимит задания {} МБ не помещается в адресное пространство",
                        limits.job_memory_limit_mb
                    ),
                })?;
            ext.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
            ext.JobMemoryLimit = bytes;
        }
        if limits.active_process_limit != 0 {
            ext.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            ext.BasicLimitInformation.ActiveProcessLimit = limits.active_process_limit;
        }
        // SAFETY: ext — валидный JOBOBJECT_EXTENDED_LIMIT_INFORMATION; размер — size_of;
        // handle принадлежит этому Job (создан выше, не закрыт).
        let ok = unsafe {
            SetInformationJobObject(
                self.handle,
                JobObjectExtendedLimitInformation,
                ptr::from_ref(&ext).cast::<c_void>(),
                size_u32::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
            )
        };
        if ok == 0 {
            return Err(ProcError::SetJobLimits {
                code: crate::error::last_error_code(),
                reason: crate::error::last_error_reason(),
            });
        }
        Ok(())
    }

    /// Привязать процесс к заданию (`AssignProcessToJobObject`).
    ///
    /// Вызывается для процесса, созданного с `CREATE_SUSPENDED` — до первых инструкций.
    ///
    /// # Safety
    ///
    /// `process` — валидный дескриптор процесса (создан `CreateProcessW` и ещё не закрыт);
    /// функция передаёт его ядру (`AssignProcessToJobObject`) — как любой FFI-вызов.
    ///
    /// # Errors
    ///
    /// [`ProcError::Assign`] — привязка отказала (вызывающий обязан остановить процесс:
    /// процесс вне задания — потенциальный сирота).
    pub unsafe fn assign(&self, process: HANDLE, pid: u32) -> Result<(), ProcError> {
        // SAFETY: контракт вызывающего — process валиден; self.handle — дескриптор этого Job.
        let ok = unsafe { AssignProcessToJobObject(self.handle, process) };
        if ok == 0 {
            return Err(ProcError::Assign {
                pid,
                code: crate::error::last_error_code(),
                reason: crate::error::last_error_reason(),
            });
        }
        Ok(())
    }

    /// Запросить состояние: лимиты (как заданы) + счётчики процессов Windows.
    ///
    /// # Errors
    ///
    /// [`ProcError::QueryJob`] — запрос отказал.
    pub fn query(&self) -> Result<JobStatus, ProcError> {
        let mut ext = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: буферы валидны и по размеру; handle — дескриптор этого Job.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle,
                JobObjectExtendedLimitInformation,
                ptr::from_mut(&mut ext).cast::<c_void>(),
                size_u32::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>(),
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(ProcError::QueryJob {
                code: crate::error::last_error_code(),
                reason: crate::error::last_error_reason(),
            });
        }
        let mut acct = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        // SAFETY: то же — буфер валиден, handle тот же.
        let ok = unsafe {
            QueryInformationJobObject(
                self.handle,
                JobObjectBasicAccountingInformation,
                ptr::from_mut(&mut acct).cast::<c_void>(),
                size_u32::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>(),
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(ProcError::QueryJob {
                code: crate::error::last_error_code(),
                reason: crate::error::last_error_reason(),
            });
        }
        let flags = ext.BasicLimitInformation.LimitFlags;
        Ok(JobStatus {
            kill_on_close: flags & JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE != 0,
            process_memory_limit_bytes: ext.ProcessMemoryLimit as u64,
            job_memory_limit_bytes: ext.JobMemoryLimit as u64,
            active_process_limit: ext.BasicLimitInformation.ActiveProcessLimit,
            total_processes: acct.TotalProcesses,
            active_processes: acct.ActiveProcesses,
        })
    }

    /// Дескриптор задания (для отладки/расширений; владение остаётся у [`Job`]).
    #[must_use]
    pub const fn handle(&self) -> HANDLE {
        self.handle
    }

    /// Закрыть дескриптор (один раз; повторный вызов — no-op: handle обнуляется).
    fn close(&mut self) {
        if self.handle.is_null() {
            return;
        }
        // SAFETY: handle создавался CreateJobObjectW и ещё не закрыт (проверка выше).
        unsafe {
            CloseHandle(self.handle);
        }
        self.handle = ptr::null_mut();
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // KILL_ON_JOB_CLOSE: закрытие дескриптора добивает дерево привязанных процессов.
        self.close();
    }
}

/// МБ → байты для полей лимитов (usize); переполнение — `None` (вызывающий сообщает).
fn mb_to_bytes(mb: u64) -> Option<usize> {
    mb.checked_mul(MB).and_then(|b| usize::try_from(b).ok())
}

/// `size_of::<T>()` → u32 (структуры Win32 заведомо < 4 ГБ; переполнение невозможно).
fn size_u32<T>() -> u32 {
    u32::try_from(size_of::<T>()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kill_on_close_always_set() {
        // Ядро «0 сирот» не опция: KILL_ON_JOB_CLOSE стоит даже при нулевых лимитах.
        let job = Job::create(&JobLimits::default()).expect("Job создаётся");
        let st = job.query().expect("запрос состояния");
        assert!(st.kill_on_close, "KILL_ON_JOB_CLOSE — всегда");
        assert_eq!(st.process_memory_limit_bytes, 0);
        assert_eq!(st.job_memory_limit_bytes, 0);
        assert_eq!(st.active_process_limit, 0);
    }

    #[test]
    fn limits_roundtrip_from_config_values() {
        // Лимиты — как из конфига (МБ) → байты в QueryInformationJobObject.
        let limits = JobLimits {
            process_memory_limit_mb: 512,
            job_memory_limit_mb: 4096,
            active_process_limit: 8,
        };
        let job = Job::create(&limits).expect("Job создаётся");
        let st = job.query().expect("запрос состояния");
        assert!(st.kill_on_close);
        assert_eq!(st.process_memory_limit_bytes, 512 * MB);
        assert_eq!(st.job_memory_limit_bytes, 4096 * MB);
        assert_eq!(st.active_process_limit, 8);
    }

    #[test]
    fn absurd_mb_limit_errors_without_panic() {
        // Переполнение МБ→байты — ошибка, не паника (либ-код: без unwrap/panic).
        let limits = JobLimits {
            process_memory_limit_mb: u64::MAX,
            ..JobLimits::default()
        };
        let err = Job::create(&limits).expect_err("переполненный лимит — ошибка");
        assert!(
            matches!(err, ProcError::SetJobLimits { .. }),
            "получено: {err:?}"
        );
    }

    #[test]
    fn drop_does_not_panic() {
        // Двойное закрытие исключено: close() обнуляет handle, Drop — идемпотентен.
        let job = Job::create(&JobLimits::default()).expect("Job создаётся");
        drop(job);
    }
}
