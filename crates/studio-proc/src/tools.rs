//! Запуск внешних инструментов с таймаутом + разбор CSV.
//!
//! Контракт windows-proc SKILL: «таймауты на все внешние вызовы». Инструменты:
//! `powershell.exe` (`Get-CimInstance`/`Get-NetTCPConnection`), `taskkill.exe`
//! (`/F /T /PID`), `nvidia-smi` (видеопамять). Запуск — без окна
//! (`CREATE_NO_WINDOW`), stdout/stderr — в трубах (читаются параллельными потоками,
//! чтобы не словить дедлок на полном буфере pipes), ожидание — поллинг `try_wait`
//! с убиением по таймауту.
//!
//! CSV — вывод `ConvertTo-Csv -NoTypeInformation` (PowerShell): все поля в кавычках,
//! кавычка внутри поля удвоена; разбор — состояние-машина (commas/quotes/newlines).

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::error::ProcError;

/// `CREATE_NO_WINDOW` (winbase.h): инструмент не мигает консолью при вызове из студии.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Шаг поллинга `try_wait` (мс): таймауты внешних вызовов — секунды, дробить не надо.
const POLL_MS: u64 = 25;

/// Вывод внешнего инструмента: код возврата + stdout/stderr (lossy UTF-8).
#[derive(Debug, Clone)]
pub struct ToolOutput {
    /// Код возврата процесса; убит по таймауту — `-1`.
    pub code: i32,
    /// stdout (lossy UTF-8).
    pub stdout: String,
    /// stderr (lossy UTF-8).
    pub stderr: String,
}

// MSRV 1.85: std::process::Child не отдаёт дескриптор первичного потока
// до Rust 1.100. У только что созданного CREATE_SUSPENDED ребёнка ровно
// один поток. При неоднозначности не возобновляем ничего.
fn resume_new_child(child: &mut std::process::Child) -> std::io::Result<()> {
    use std::io::Error;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessIdOfThread, OpenThread, ResumeThread, THREAD_QUERY_LIMITED_INFORMATION,
        THREAD_SUSPEND_RESUME,
    };
    let pid = child.id();
    // SAFETY: снимок принадлежит текущему вызову. OwnedHandle закрывает его
    // также на всех ветках отказа. Размер entry задаётся перед чтением.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(Error::last_os_error());
    }
    // SAFETY: успешное создание передало нам единственный дескриптор снимка.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = THREADENTRY32::default();
    let mut id = None;
    let mut first = true;
    loop {
        entry.dwSize = crate::sys::size_u32::<THREADENTRY32>();
        // SAFETY: snapshot жив, буфер записи соответствует THREADENTRY32.
        let ok = unsafe {
            if first {
                first = false;
                Thread32First(snapshot.as_raw_handle(), &raw mut entry)
            } else {
                Thread32Next(snapshot.as_raw_handle(), &raw mut entry)
            }
        };
        if ok == 0 {
            let e = Error::last_os_error();
            if e.raw_os_error() != i32::try_from(ERROR_NO_MORE_FILES).ok() {
                return Err(e);
            }
            break;
        }
        if entry.th32OwnerProcessID == pid && id.replace(entry.th32ThreadID).is_some() {
            return Err(Error::other("неоднозначный первичный поток"));
        }
    }
    let id = id.ok_or_else(|| Error::other("не найден первичный поток"))?;
    // SAFETY: только поток нашего приостановленного дочернего процесса.
    let handle = unsafe {
        OpenThread(
            THREAD_QUERY_LIMITED_INFORMATION | THREAD_SUSPEND_RESUME,
            0,
            id,
        )
    };
    if handle.is_null() {
        return Err(Error::last_os_error());
    }
    // SAFETY: валидный дескриптор передаётся одному владельцу.
    let thread = unsafe { OwnedHandle::from_raw_handle(handle) };
    // SAFETY: проверяем принадлежность по открытому дескриптору и что
    // исходный ребёнок ещё жив, исключая переиспользование идентификатора.
    if unsafe { GetProcessIdOfThread(thread.as_raw_handle()) } != pid || child.try_wait()?.is_some()
    {
        return Err(Error::other("поток не принадлежит запущенному инструменту"));
    }
    // SAFETY: child привязан к Job, открытый дескриптор проверен выше.
    match unsafe { ResumeThread(thread.as_raw_handle()) } {
        1 => Ok(()),
        u32::MAX => Err(Error::last_os_error()),
        _ => Err(Error::other("неожиданное состояние первичного потока")),
    }
}

/// Запустить инструмент с аргументами, дождаться выхода до `timeout`.
///
/// # Errors
///
/// [`ProcError::ToolStart`] — запуск не удался (нет файла/прав);
/// [`ProcError::ToolTimeout`] — не завершился за `timeout` (убит).
pub fn run_tool(exe: &str, args: &[&str], timeout: Duration) -> Result<ToolOutput, ProcError> {
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_SUSPENDED;
    // Собственный Job на короткоживущий вызов. taskkill сам вызывается через
    // run_tool, поэтому рекурсивно использовать его для очистки нельзя.
    let job = crate::Job::create(&crate::JobLimits::default())?;
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // SAFETY-нейтрально: creation_flags — значение для CreateProcessW внутри std.
        .creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    let mut child = cmd.spawn().map_err(|e| ProcError::ToolStart {
        exe: exe.to_string(),
        reason: e.to_string(),
    })?;
    // SAFETY: Child владеет обоими дескрипторами. Пока главный поток остановлен,
    // утилита не может породить потомков за пределами Job.
    if let Err(e) = unsafe { job.assign(child.as_raw_handle(), child.id()) } {
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    if let Err(e) = resume_new_child(&mut child) {
        let reason = e.to_string();
        drop(job);
        let _ = child.wait();
        return Err(ProcError::ToolStart {
            exe: exe.to_string(),
            reason,
        });
    }
    // Чтение труб — в потоках: инструмент, пишущий > буфера pipes, не зависнет,
    // пока мы ждём выхода (иначе — дедлок «читаем после wait»).
    let stdout_reader = child.stdout.take().map(spawn_reader);
    let stderr_reader = child.stderr.take().map(spawn_reader);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    drop(job);
                    let _ = child.wait();
                    join_reader(stdout_reader);
                    join_reader(stderr_reader);
                    return Err(ProcError::ToolTimeout {
                        exe: exe.to_string(),
                        secs: timeout.as_secs(),
                    });
                }
                std::thread::sleep(Duration::from_millis(POLL_MS));
            }
            Err(e) => {
                drop(job);
                let _ = child.wait();
                join_reader(stdout_reader);
                join_reader(stderr_reader);
                return Err(ProcError::ToolStart {
                    exe: exe.to_string(),
                    reason: format!("try_wait: {e}"),
                });
            }
        }
    };
    // И после штатного выхода внук может удерживать открытый конец трубы.
    drop(job);
    let stdout = join_reader(stdout_reader);
    let stderr = join_reader(stderr_reader);
    Ok(ToolOutput {
        code: status.code().unwrap_or(-1),
        stdout,
        stderr,
    })
}

/// Поток-читатель трубы: до EOF, lossy UTF-8 (паник-источников нет — только `read`).
fn spawn_reader<R: Read + Send + 'static>(mut pipe: R) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        // read до EOF: pipe закрывается процессом → остаток буфера дочитывается.
        let _ = pipe.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

/// Дожидаться потока-читателя; паника потока (невозможна — только `read`) → пустой вывод.
fn join_reader(reader: Option<std::thread::JoinHandle<String>>) -> String {
    reader.and_then(|h| h.join().ok()).unwrap_or_default()
}

/// Разбор CSV (`ConvertTo-Csv -NoTypeInformation`): строки полей.
///
/// Правила (RFC 4180 + PowerShell): поля в кавычках; `""` внутри кавычек — литеральная
/// кавычка; разделитель — `,`; конец строки — `\n`/`\r\n`; пустые строки пропускаются.
///
/// # Errors
///
/// [`String`] — незакрытая кавычка (вывод обрезан — разбор невозможен честно).
pub fn parse_csv(text: &str) -> Result<Vec<Vec<String>>, String> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes => {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            }
            '"' => in_quotes = true,
            ',' if !in_quotes => row.push(std::mem::take(&mut field)),
            // `\r` вне кавычек — часть `\r\n`-разделителя строк; внутри кавычек —
            // литерал поля (RFC 4180).
            '\r' if !in_quotes => {}
            '\n' if !in_quotes => {
                row.push(std::mem::take(&mut field));
                // Пустая строка — в rows не идёт, но и в следующую не копится.
                let is_empty_row = row.len() == 1 && row[0].is_empty();
                if is_empty_row {
                    row = Vec::new();
                } else {
                    rows.push(std::mem::take(&mut row));
                }
            }
            _ => field.push(c),
        }
    }
    if in_quotes {
        return Err("незакрытая кавычка в CSV — вывод обрезан".to_string());
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// Найти строку по имени колонки в заголовке CSV (порядок колонок PowerShell не гарантируем).
#[must_use]
pub fn column_index(header: &[String], name: &str) -> Option<usize> {
    header.iter().position(|h| h.eq_ignore_ascii_case(name))
}

/// Префикс PowerShell-скриптов: UTF-8 вывод (командные строки и пути могут содержать
/// не-ASCII символы — кириллица в путях студии; OEM-кодировка исказила бы данные).
pub const PS_PREAMBLE: &str = "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8;$OutputEncoding=[System.Text.Encoding]::UTF8;";

/// Аргументы вызова PowerShell: без профиля (чистое окружение), без диалогов, команда.
#[must_use]
pub fn ps_args(script: &str) -> Vec<String> {
    vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-Command".to_string(),
        format!("{PS_PREAMBLE}{script}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_parses_powershell_shape() {
        // Вывод ConvertTo-Csv: заголовок + строки, поля в кавычках.
        let text =
            "\"ProcessId\",\"Name\",\"CommandLine\"\n\"1234\",\"cmd.exe\",\"cmd /c ping -n 2\"\n";
        let rows = parse_csv(text).expect("валидный CSV");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0], vec!["ProcessId", "Name", "CommandLine"]);
        assert_eq!(rows[1], vec!["1234", "cmd.exe", "cmd /c ping -n 2"]);
    }

    #[test]
    fn csv_handles_quotes_commas_and_newlines() {
        // Комма внутри кавычек, удвоенная кавычка, перевод строки внутри поля.
        let text = "\"a,b\",\"say \"\"hi\"\"\",\"line1\nline2\"\n";
        let rows = parse_csv(text).expect("валидный CSV");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0], "a,b");
        assert_eq!(rows[0][1], "say \"hi\"");
        assert_eq!(rows[0][2], "line1\nline2");
    }

    #[test]
    fn csv_empty_input_is_empty_rows() {
        // Нет слушающих портов → PowerShell печатает ничего.
        assert_eq!(
            parse_csv("").expect("пустой вывод"),
            Vec::<Vec<String>>::new()
        );
        assert_eq!(
            parse_csv("\n\n").expect("пустые строки"),
            Vec::<Vec<String>>::new()
        );
    }

    #[test]
    fn csv_truncated_quote_is_error() {
        // Вывод обрезан (процесс убит по таймауту) — честная ошибка, не тихий сдвиг.
        let err = parse_csv("\"a\",\"b\n").expect_err("незакрытая кавычка");
        assert!(err.contains("незакрытая кавычка"), "получено: {err}");
    }

    #[test]
    fn column_index_case_insensitive() {
        let header = vec!["ProcessId".to_string(), "CommandLine".to_string()];
        assert_eq!(column_index(&header, "processid"), Some(0));
        assert_eq!(column_index(&header, "COMMANDLINE"), Some(1));
        assert_eq!(column_index(&header, "ParentProcessId"), None);
    }

    #[test]
    fn run_tool_captures_stdout_and_code() {
        // Реальный вызов: cmd /c echo — вывод и код возврата.
        // Вывод — ASCII: cmd.exe печатает в OEM-кодовой странице консоли (не UTF-8);
        // UTF-8-путь обеспечивает PS_PREAMBLE PowerShell-вызовов (ports/inventory).
        let out = run_tool(
            "cmd.exe",
            &["/c", "echo", "studio"],
            Duration::from_secs(10),
        )
        .expect("cmd.exe запускается");
        assert_eq!(out.code, 0);
        assert!(out.stdout.contains("studio"), "получено: {:?}", out.stdout);
    }

    #[test]
    fn run_tool_does_not_wait_for_inherited_pipe_after_parent_exit() {
        let start = Instant::now();
        let out = run_tool(
            "cmd.exe",
            &[
                "/d",
                "/c",
                "start",
                "/b",
                "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep",
                "-Seconds",
                "30",
            ],
            Duration::from_secs(5),
        )
        .expect("родитель завершился штатно");
        assert_eq!(out.code, 0);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn run_tool_nonzero_code_is_reported_not_hidden() {
        // cmd /c exit 3 — код виден вызывающему (не глотаем).
        let out = run_tool("cmd.exe", &["/c", "exit", "3"], Duration::from_secs(10))
            .expect("cmd.exe запускается");
        assert_eq!(out.code, 3);
    }

    #[test]
    fn run_tool_missing_exe_is_error_not_panic() {
        // Либа: ошибка, не паника.
        let err = run_tool(
            "студии-такого-инструмента-нет.exe",
            &[],
            Duration::from_secs(5),
        )
        .expect_err("такого exe нет");
        assert!(
            matches!(err, ProcError::ToolStart { .. }),
            "получено: {err:?}"
        );
    }

    #[test]
    fn run_tool_timeout_kills_and_errors() {
        // Реальный спящий ребёнок: таймаут — ошибка, процесс убит (сирот не оставить),
        // и функция возвращается БЫСТРО: прямой kill только cmd оставлял внука
        // с унаследованными pipe — join ждал EOF ~30 с. Start-Sleep, в отличие от
        // ping, не завершится немедленно при недоступном сетевом стеке.
        let start = Instant::now();
        let err = run_tool(
            "cmd.exe",
            &[
                "/d",
                "/c",
                "powershell.exe",
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep",
                "-Seconds",
                "30",
            ],
            Duration::from_millis(300),
        )
        .expect_err("Start-Sleep на 30 с не успеет за 300 мс");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "таймаут обязан срабатывать быстро, не ждать внука: {:?}",
            start.elapsed()
        );
        assert!(
            matches!(err, ProcError::ToolTimeout { .. }),
            "получено: {err:?}"
        );
    }
}
