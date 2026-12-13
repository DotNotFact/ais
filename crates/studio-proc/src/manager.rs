//! Менеджер студийных дочерних процессов: Job Object + PID + останов дерева.
//!
//! [`ProcessManager::spawn`] создаёт процесс с `CREATE_SUSPENDED` → привязывает к
//! Job Object → возобновляет (`ResumeThread`). Гонка «процесс успел породить внука
//! до привязки» исключена: до привязки не выполнена ни одна инструкция. Если
//! привязка отказала — приостановленный процесс добивается ([`crate::sys::
//! terminate_suspended`]): полумера «процесс вне задания» невозможна → 0 сирот.
//!
//! [`ProcessManager`] владеет дескриптором Job (`KILL_ON_JOB_CLOSE`): закрытие
//! менеджера (штатный shutdown или падение) добивает ВСЁ дерево — сироты не остаются
//! (windows-proc SKILL). [`ManagedChild`] владеет дескриптором процесса (живость/код
//! выхода); его закрытие процесс НЕ останавливает — останов только через
//! [`ManagedChild::kill_tree`] или закрытие менеджера.
//!
//! Командная строка собирается по правилам Windows (MSDN «Quoting Arguments»:
//! 2n+1 бэкслэш перед кавычкой, удвоенные бэкслэши перед закрывающей кавычкой);
//! roundtrip проверен реальным `CommandLineToArgvW` в тестах.

use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateProcessW, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, ResumeThread, STARTUPINFOW,
};

use crate::config::ProcConfig;
use crate::error::ProcError;
use crate::job::Job;
use crate::sys;

/// Что запустить: программа, аргументы, рабочий каталог, окно консоли.
///
/// Конструктор проверяет только форму; путь существует ли — решает `CreateProcessW`
/// (ошибка возврата — [`ProcError::Spawn`], не паника).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpawnSpec {
    program: String,
    args: Vec<String>,
    cwd: Option<PathBuf>,
    create_no_window: bool,
}

impl SpawnSpec {
    /// Программа (путь или имя из PATH — `CreateProcessW` ищет по PATH).
    /// По умолчанию — без окна консоли (`CREATE_NO_WINDOW`): движки студии
    /// не должны мигать окнами перед владельцем.
    #[must_use]
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            create_no_window: true,
        }
    }

    /// Добавить аргумент.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Добавить несколько аргументов.
    #[must_use]
    pub fn args(mut self, args: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Рабочий каталог процесса (наследуется от менеджера, если не задан).
    #[must_use]
    pub fn cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    /// Разрешить консоль процессу (по умолчанию — без окна).
    #[must_use]
    pub const fn with_window(mut self) -> Self {
        self.create_no_window = false;
        self
    }

    /// Программа (для сообщений/тестов).
    #[must_use]
    pub fn program(&self) -> &str {
        &self.program
    }

    /// Аргументы (для сообщений/тестов).
    #[must_use]
    pub fn args_list(&self) -> &[String] {
        &self.args
    }
}

/// Запущенный дочерний процесс: дескриптор + метаданные. Владение дескриптором —
/// здесь; процесс жив, пока жив [`ProcessManager`] (Job Object), даже когда
/// [`ManagedChild`] закрыт вызывающей стороной.
#[derive(Debug)]
pub struct ManagedChild {
    pid: u32,
    process: HANDLE,
    command_line: String,
    started: Instant,
}

impl ManagedChild {
    /// PID процесса.
    #[must_use]
    pub const fn pid(&self) -> u32 {
        self.pid
    }

    /// Полная командная строка (как её видит `CreateProcessW`).
    #[must_use]
    pub fn command_line(&self) -> &str {
        &self.command_line
    }

    /// Когда запущен (монотонные часы).
    #[must_use]
    pub const fn started(&self) -> Instant {
        self.started
    }

    /// Жив ли процесс (по своему дескриптору: `GetExitCodeProcess`).
    #[must_use]
    pub fn is_alive(&self) -> bool {
        sys::handle_alive(self.process)
    }

    /// Код выхода: `None` — процесс ещё работает.
    #[must_use]
    pub fn exit_code(&self) -> Option<u32> {
        sys::handle_exit_code(self.process)
    }

    /// Остановить дерево этого процесса (`taskkill /F /T` + ожидание `kill_tree_wait_sec`).
    ///
    /// # Errors
    ///
    /// [`ProcError::Kill`] — процесс не завершился за ожидание (проверить сироту).
    pub fn kill_tree(&self, cfg: &ProcConfig) -> Result<(), ProcError> {
        sys::kill_tree(
            self.pid,
            Duration::from_secs(cfg.kill_tree_wait_sec),
            Duration::from_secs(cfg.kill_tree_run_timeout_sec),
        )
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        // Дескриптор процесса закрыт — процесс НЕ остановлен (его держит Job Object
        // менеджера); закрытие ManagedChild — только освобождение дескриптора.
        if !self.process.is_null() {
            // SAFETY: дескриптор создан CreateProcessW этим менеджером, закрыт один раз.
            unsafe {
                CloseHandle(self.process);
            }
            self.process = ptr::null_mut();
        }
    }
}

/// Запись о ребёнке менеджера (PID + командная строка; дескриптор — у [`ManagedChild`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildInfo {
    /// PID.
    pub pid: u32,
    /// Командная строка.
    pub command_line: String,
}

/// Результат остановки одного ребёнка ([`ProcessManager::kill_all`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillResult {
    /// PID.
    pub pid: u32,
    /// Командная строка.
    pub command_line: String,
    /// Дерево остановлено (или уже было мертво).
    pub ok: bool,
}

/// Менеджер студийных процессов: Job Object + список детей + останов.
///
/// Владение: [`Job`] (дескриптор задания) — здесь; [`ManagedChild`] (дескрипторы
/// процессов) — у вызывающей стороны. Закрытие менеджера закрывает дескриптор Job →
/// `KILL_ON_JOB_CLOSE` добивает дерево → 0 сирот (штатный shutdown; падение процесса
/// закрывает дескрипторы автоматически — та же гарантия).
pub struct ProcessManager {
    cfg: ProcConfig,
    job: Job,
    children: Vec<ChildInfo>,
}

impl ProcessManager {
    /// Создать менеджера: Job Object с `KILL_ON_JOB_CLOSE` + лимитами из конфига.
    ///
    /// # Errors
    ///
    /// [`ProcError::CreateJob`] / [`ProcError::SetJobLimits`] — задание не создано/не настроено.
    pub fn new(cfg: &ProcConfig) -> Result<Self, ProcError> {
        Ok(Self {
            cfg: cfg.clone(),
            job: Job::create(&cfg.job_limits)?,
            children: Vec::new(),
        })
    }

    /// Запустить процесс в задании: `CREATE_SUSPENDED` → привязка → `ResumeThread`.
    ///
    /// # Errors
    ///
    /// [`ProcError::Spawn`] — `CreateProcessW` отказал (путь/аргументы/права) или
    /// `ResumeThread` не возобновил главный поток (приостановленный процесс добит —
    /// «успешного» спауна с висящим ребёнком не бывает);
    /// [`ProcError::Assign`] — привязка к заданию отказала (процесс добит до
    /// выполнения инструкций — сирот не остаётся).
    pub fn spawn(&mut self, spec: &SpawnSpec) -> Result<ManagedChild, ProcError> {
        let program = spec.program.trim();
        if program.is_empty() {
            return Err(ProcError::Spawn {
                program: spec.program.clone(),
                code: 0,
                reason: "пустая программа — укажите путь или имя из PATH".to_string(),
            });
        }
        let cmdline = build_command_line(program, &spec.args);
        // UTF-16 буферы с нулевым терминатором (CreateProcessW — wide-строки).
        // lpApplicationName = NULL: имя без пути разрешается CreateProcessW ТОЛЬКО
        // относительно текущего каталога (PATH-поиск — для первого токена командной
        // строки, как у std::process::Command); программа уже в начале командной строки.
        let mut cmdline_w: Vec<u16> = wide(&cmdline);
        let cwd_w: Option<Vec<u16>> = spec.cwd.as_ref().map(|p| wide(&p.to_string_lossy()));
        let mut flags: PROCESS_CREATION_FLAGS = CREATE_SUSPENDED;
        if spec.create_no_window {
            flags |= CREATE_NO_WINDOW;
        }
        let si = STARTUPINFOW {
            cb: sys::size_u32::<STARTUPINFOW>(),
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        // SAFETY: все буферы валидны и живут до возврата; pi/si — на стеке;
        // результат проверяется; при успехе владение дескрипторами переносим ниже.
        let ok = unsafe {
            CreateProcessW(
                ptr::null(), // lpApplicationName: PATH-поиск по первому токену cmdline
                cmdline_w.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0, // bInheritHandles: наследование не нужно
                flags,
                ptr::null(), // окружение: наследуется от менеджера
                cwd_w.as_ref().map_or(ptr::null(), Vec::as_ptr),
                ptr::from_ref(&si),
                ptr::from_mut(&mut pi),
            )
        };
        if ok == 0 {
            return Err(ProcError::Spawn {
                program: program.to_string(),
                code: crate::error::last_error_code(),
                reason: crate::error::last_error_reason(),
            });
        }
        // Привязка к заданию — до возобновления: процесс не выполнил ни инструкции,
        // внуков породить не мог; сирота исключён.
        // SAFETY: pi.hProcess — валидный дескриптор, созданный CreateProcessW выше.
        let assign_result = unsafe { self.job.assign(pi.hProcess, pi.dwProcessId) };
        if let Err(e) = assign_result {
            sys::terminate_suspended(pi.hProcess);
            // SAFETY: дескриптор потока тоже создан этим CreateProcessW; процесс добит —
            // закрываем и его (иначе — утечка дескриптора на мёртвый процесс).
            unsafe {
                CloseHandle(pi.hThread);
            }
            return Err(e);
        }
        // SAFETY: pi.hThread валиден (создан этим вызовом); ResumeThread возвращает
        // предыдущий счётчик приостановок, при ошибке — (u32::MAX) и GetLastError.
        let resume_result = unsafe { ResumeThread(pi.hThread) };
        if resume_result == u32::MAX {
            // Ошибка захватывается ДО любых дальнейших вызовов — они перезапишут
            // last-error потока (стиль Spawn выше: program/code/reason).
            let code = crate::error::last_error_code();
            let reason = crate::error::last_error_reason();
            // Rollback как в ветке Assign: процесс всё ещё приостановлен и уже в Job;
            // добиваем его (terminate_suspended закрывает и hProcess) и закрываем
            // поток — иначе «успешно» вернули бы висящего ребёнка вне учёта.
            sys::terminate_suspended(pi.hProcess);
            // SAFETY: дескриптор потока создан этим CreateProcessW, ещё не закрыт.
            unsafe {
                CloseHandle(pi.hThread);
            }
            return Err(ProcError::Spawn {
                program: program.to_string(),
                code,
                reason: format!(
                    "ResumeThread не возобновил главный поток процесса {}: {reason} — \
                     приостановленный процесс остановлен, сирот не осталось",
                    pi.dwProcessId
                ),
            });
        }
        // SAFETY: pi.hThread валиден и больше не нужен — закрываем один раз.
        unsafe {
            CloseHandle(pi.hThread);
        }
        let child = ManagedChild {
            pid: pi.dwProcessId,
            process: pi.hProcess,
            command_line: cmdline,
            started: Instant::now(),
        };
        self.children.push(ChildInfo {
            pid: child.pid,
            command_line: child.command_line.clone(),
        });
        Ok(child)
    }

    /// Остановить всех детей: `taskkill /F /T` по каждому + ожидание выхода.
    ///
    /// Ошибки по каждому ребёнку — в [`KillResult::ok`] (частичный сбой не скрывается
    /// и не роняет останов остальных). Сироты после успешного `ok=true` невозможны:
    /// дерево добито, а закрытие менеджера добивает остаток через Job Object.
    #[must_use]
    pub fn kill_all(&self) -> Vec<KillResult> {
        self.children
            .iter()
            .map(|c| {
                let ok = sys::kill_tree(
                    c.pid,
                    Duration::from_secs(self.cfg.kill_tree_wait_sec),
                    Duration::from_secs(self.cfg.kill_tree_run_timeout_sec),
                )
                .is_ok();
                KillResult {
                    pid: c.pid,
                    command_line: c.command_line.clone(),
                    ok,
                }
            })
            .collect()
    }

    /// Список запущенных детей (PID + командная строка).
    #[must_use]
    pub fn children(&self) -> &[ChildInfo] {
        &self.children
    }

    /// Job Object менеджера (лимиты/состояние — [`Job::query`]).
    #[must_use]
    pub const fn job(&self) -> &Job {
        &self.job
    }

    /// Конфиг менеджера.
    #[must_use]
    pub const fn config(&self) -> &ProcConfig {
        &self.cfg
    }
}

impl Drop for ProcessManager {
    fn drop(&mut self) {
        // Дескриптор Job закроется полем job (Drop полей) → KILL_ON_JOB_CLOSE добьёт
        // дерево привязанных процессов (внуков включительно) — 0 сирот при любом
        // исходе: штатный shutdown, паника, падение.
    }
}

/// Собрать командную строку Windows: программа + аргументы с кавычками по правилам
/// MSDN («Quoting Arguments», парсер `CommandLineToArgvW`).
#[must_use]
pub(crate) fn build_command_line(program: &str, args: &[String]) -> String {
    let mut cmd = String::with_capacity(program.len() + 32);
    push_arg(&mut cmd, program);
    for a in args {
        cmd.push(' ');
        push_arg(&mut cmd, a);
    }
    cmd
}

/// Одно правило кавычивания аргумента (MSDN): кавычки нужны пустому аргументу или
/// аргументу с пробелами/табами/переводами строк/кавычками; бэкслэши перед кавычкой
/// удваиваются (+1), бэкслэши перед закрывающей кавычкой удваиваются.
fn push_arg(cmd: &mut String, arg: &str) {
    let needs_quotes = arg.is_empty()
        || arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '\u{B}' | '"'));
    if !needs_quotes {
        cmd.push_str(arg);
        return;
    }
    cmd.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                // 2n+1 бэкслэш перед кавычкой: парсер съест 2n как литерал, +1 экранирует кавычку.
                push_backslashes(cmd, backslashes * 2 + 1);
                cmd.push('"');
                backslashes = 0;
            }
            _ => {
                // Бэкслэши не перед кавычкой — литералы.
                push_backslashes(cmd, backslashes);
                cmd.push(c);
                backslashes = 0;
            }
        }
    }
    // Перед закрывающей кавычкой бэкслэши удваиваем: чётное число → литералы,
    // кавычка закрывает (нечётное — экранировало бы её, строка не закрылась бы).
    push_backslashes(cmd, backslashes * 2);
    cmd.push('"');
}

fn push_backslashes(cmd: &mut String, n: usize) {
    for _ in 0..n {
        cmd.push('\\');
    }
}

/// UTF-16 строка с нулевым терминатором (для wide-API).
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::c_void;

    /// Roundtrip через реальный парсер Windows `CommandLineToArgvW` (shell32):
    /// собранная командная строка разбирается обратно в исходные аргументы.
    #[test]
    fn command_line_roundtrips_through_windows_parser() {
        let cases: Vec<Vec<&str>> = vec![
            vec!["prog.exe"],
            vec!["prog.exe", "arg"],
            vec!["prog.exe", "a b"],
            vec!["prog.exe", ""],
            vec!["prog.exe", "a\"b"],
            vec!["prog.exe", "a\\b"],
            vec!["prog.exe", "a\\ b\\"],
            vec!["prog.exe", "trailing\\"],
            vec!["prog.exe", "\\\"quoted\\\""],
            vec![r"C:\path with spaces\app.exe", "--flag", "значение"],
            vec!["prog.exe", "--a=1", "-b", "two words"],
        ];
        for args in &cases {
            let owned: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
            let cmdline = build_command_line(&owned[0], &owned[1..]);
            let parsed = parse_via_windows(&cmdline);
            assert_eq!(parsed, *args, "roundtrip для {args:?} (строка: {cmdline})");
        }
    }

    /// `CommandLineToArgvW` — реальный парсер Windows (не мок): если бы кавычивание
    /// было неверным, тест краснел бы на сломанном `push_arg`.
    fn parse_via_windows(cmdline: &str) -> Vec<String> {
        let wide_cmd = wide(cmdline);
        let mut num_args = 0i32;
        // SAFETY: wide_cmd валиден и терминирован; результат — локально-аллоцированный
        // массив, освобождаем LocalFree (иначе — утечка в тесте).
        let argv = unsafe {
            windows_sys::Win32::UI::Shell::CommandLineToArgvW(
                wide_cmd.as_ptr(),
                std::ptr::from_mut(&mut num_args),
            )
        };
        if argv.is_null() || num_args <= 0 {
            return Vec::new();
        }
        let count = usize::try_from(num_args).unwrap_or(0);
        let args_slice = unsafe { std::slice::from_raw_parts(argv.cast::<*mut u16>(), count) };
        let parsed: Vec<String> = args_slice
            .iter()
            .map(|p| {
                let mut len = 0usize;
                while unsafe { *p.add(len) } != 0 {
                    len += 1;
                }
                let slice = unsafe { std::slice::from_raw_parts(*p, len) };
                String::from_utf16_lossy(slice)
            })
            .collect();
        // SAFETY: argv выдан CommandLineToArgvW (LocalAlloc) — освобождаем LocalFree.
        unsafe {
            windows_sys::Win32::Foundation::LocalFree(argv.cast::<c_void>());
        }
        parsed
    }

    #[test]
    fn quoting_msdn_examples() {
        // Точечные проверки правил MSDN (строки — как их должен видеть парсер).
        let mut cmd = String::new();
        push_arg(&mut cmd, "a");
        assert_eq!(cmd, "a");
        cmd.clear();
        push_arg(&mut cmd, "a b");
        assert_eq!(cmd, "\"a b\"");
        cmd.clear();
        push_arg(&mut cmd, "");
        assert_eq!(cmd, "\"\"");
        cmd.clear();
        push_arg(&mut cmd, "a\\ b\\");
        assert_eq!(cmd, "\"a\\ b\\\\\"");
        cmd.clear();
        push_arg(&mut cmd, "say \"hi\"");
        assert_eq!(cmd, "\"say \\\"hi\\\"\"");
    }

    #[test]
    fn wide_appends_nul_terminator() {
        assert_eq!(wide("abc"), vec![97u16, 98, 99, 0]);
    }
}
