//! aistudio-rs — CLI-хаб AI Studio (порт C#-версии `D:\AI\app`).
//!
//! Фаза 2, задача 2.1 + фаза 7, задача 7.4: daemon-режим `--no-window` — HTTP-сервер
//! studio-api на `127.0.0.1:<Settings::daemon_port>` (7.2-ядро + эндпоинты 7.3) поверх
//! живого read-фасада; PID-лок `harness\service.pid` — тот же файл, что пишет `START.bat`
//! и читает `STOP.bat`. Демон персистентный (D-P7-4): живёт, пока его не остановят;
//! самозакрытие C# по простою 120/150 с — осознанное расхождение (`docs/parity-map.md`).
//!
//! Фаза 3, задача 3.7 + 7.4: команда `make` — разбор аргументов → payload → `POST /api/run`
//! живому демону (паритет C# `RemoteMake`, Program.cs:1414–1416) → «QUEUED {id}»;
//! `--wait` — follow-цикл опроса `/api/queue` (`WAITING`/`PAUSED`/`FILE`, parity-map:60).
//! `BuildJob` и очередь остаются на СЕРВЕРЕ: CLI не пишет `queue.json` сам (снята
//! interim-гонка known-bugs «Load + Add»). Демон не поднят — CLI поднимает его
//! (`--no-window`) и ждёт `/api/health`. `ps` (`ShowProcs`) — отдельная задача
//! (studio-proc, parity-map:115); полные `mcp|ui` — фазы 6–8. Задача 7.6: команда `acp`
//! (ACP v1 на stdio, `studio_api::acp`) — вторая точка входа внешних клиентов.
//!
//! Правила крейта — `AGENTS.md` рядом.

mod acp;
mod client;
mod daemon;
mod make;
mod mcp;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
aistudio-rs <команда>

Команды:
  selftest    проверки приложения (скелет фазы 0; полный порт — фаза 8)
  make        постановка задачи в очередь (фаза 3, задача 3.7; через демон — 7.4)
  ps          список процессов (C# ShowProcs; studio-proc — отдельная задача)
  mcp         MCP-мост через stdio (фаза 7)
  acp         ACP-адаптер через stdio (фаза 7)
  ui          запуск окна интерфейса (фаза 6)

Флаги:
  --no-window запуск демона без окна (HTTP 127.0.0.1:<DaemonPort> из settings.json; один инстанс)";

/// Разбор аргументов — тестируемая часть `main`.
#[derive(Debug, PartialEq, Eq)]
enum Invocation {
    /// `--no-window`: персистентный демон (задача 2.1 + API 7.4).
    Daemon,
    Selftest,
    /// `mcp`: MCP-сервер на stdio (задача 7.5) — инструменты `generate`/`queue_status`/`cancel`.
    Mcp,
    /// `acp`: ACP-адаптер на stdio (задача 7.6) — протокол ACP v1, studio-rs = агент.
    Acp,
    /// `make <рецепт> …`: постановка задачи в очередь (задача 3.7); аргументы после `make`.
    Make(Vec<String>),
    /// Команда известна, но появится в одной из фаз 2–8.
    NotImplemented(String),
    Unknown(String),
    Usage,
}

/// `--no-window` — аргумент, а не субкоманда, поэтому проверяется ДО диспетча
/// по `args.first()` (в любой позиции аргументов).
fn parse_invocation(args: &[String]) -> Invocation {
    if args.iter().any(|arg| arg == "--no-window") {
        return Invocation::Daemon;
    }
    match args.first().map(String::as_str) {
        None => Invocation::Usage,
        Some("selftest") => Invocation::Selftest,
        // C# Program.cs:60: `make` → `Cli(args[1..])` — аргументы рецепта после слова `make`.
        Some("make") => Invocation::Make(args.iter().skip(1).cloned().collect()),
        Some("mcp") => Invocation::Mcp,
        Some("acp") => Invocation::Acp,
        Some(cmd @ ("ps" | "ui")) => Invocation::NotImplemented(cmd.to_owned()),
        Some(other) => Invocation::Unknown(other.to_owned()),
    }
}

/// Путь settings.json (C# Settings.cs:89–91: `AppContext.BaseDirectory\..\settings.json` —
/// `bin\aistudio.exe` → `app\settings.json`). Портативный exe: каталог exe → родитель.
/// `current_exe` не удался (практически невозможно) — `settings.json` от текущего каталога.
fn default_settings_path() -> PathBuf {
    match std::env::current_exe() {
        Ok(exe) => exe.parent().and_then(std::path::Path::parent).map_or_else(
            || PathBuf::from("settings.json"),
            |dir| dir.join("settings.json"),
        ),
        Err(_) => PathBuf::from("settings.json"),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_invocation(&args) {
        Invocation::Usage => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Invocation::Selftest => {
            println!("aistudio-rs selftest — скелет фазы 0");
            println!("[ok] binary launched");
            println!("[ok] аргументы разобраны");
            println!("ВСЁ OK");
            ExitCode::SUCCESS
        }
        Invocation::Daemon => {
            match daemon::run(&default_settings_path(), &daemon::default_pid_path()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("{err:#}");
                    ExitCode::FAILURE
                }
            }
        }
        Invocation::Mcp => match mcp::run(&default_settings_path()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("{err:#}");
                ExitCode::FAILURE
            }
        },
        Invocation::Acp => match acp::run(&default_settings_path()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("{err:#}");
                ExitCode::FAILURE
            }
        },
        Invocation::Make(args) => {
            // Задача 3.7/7.4: `make` → POST /api/run → «QUEUED {id}» (parity-map:59–63).
            let out = make::run(&args, &default_settings_path());
            for line in &out.stdout {
                println!("{line}");
            }
            for line in &out.stderr {
                eprintln!("{line}");
            }
            ExitCode::from(u8::try_from(out.exit).unwrap_or(1))
        }
        Invocation::NotImplemented(cmd) => {
            eprintln!("команда `{cmd}` появится в одной из фаз 2–8 (см. IMPLEMENTATION_PLAN.md)");
            ExitCode::FAILURE
        }
        Invocation::Unknown(other) => {
            eprintln!("неизвестная команда: {other}");
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn no_window_flag_is_an_argument_not_a_subcommand() {
        assert_eq!(
            parse_invocation(&argv(&["--no-window"])),
            Invocation::Daemon
        );
        // Флаг проверяется до диспетча по args.first(): работает в любой позиции.
        assert_eq!(
            parse_invocation(&argv(&["selftest", "--no-window"])),
            Invocation::Daemon
        );
        assert_eq!(
            parse_invocation(&argv(&["--no-window", "make"])),
            Invocation::Daemon
        );
    }

    #[test]
    fn existing_commands_dispatch_unchanged() {
        assert_eq!(parse_invocation(&argv(&[])), Invocation::Usage);
        assert_eq!(parse_invocation(&argv(&["selftest"])), Invocation::Selftest);
        // Задача 3.7: `make` — своя ветка с аргументами после слова `make` (C# Cli(args[1..])).
        assert_eq!(
            parse_invocation(&argv(&["make"])),
            Invocation::Make(Vec::new())
        );
        assert_eq!(
            parse_invocation(&argv(&["make", "photo", "--topic", "Коты"])),
            Invocation::Make(argv(&["photo", "--topic", "Коты"]))
        );
        // Задача 7.5: `mcp` — своя ветка (MCP-сервер на stdio).
        assert_eq!(parse_invocation(&argv(&["mcp"])), Invocation::Mcp);
        // Задача 7.6: `acp` — своя ветка (ACP-адаптер на stdio).
        assert_eq!(parse_invocation(&argv(&["acp"])), Invocation::Acp);
        // `ps` (ShowProcs — studio-proc, parity-map:115) и ui остаются за фаз 2–8.
        for cmd in ["ps", "ui"] {
            assert_eq!(
                parse_invocation(&argv(&[cmd])),
                Invocation::NotImplemented(cmd.to_owned())
            );
        }
        assert_eq!(
            parse_invocation(&argv(&["нет-такой"])),
            Invocation::Unknown("нет-такой".to_owned())
        );
    }
}
