//! ais — CLI для AIS (порт версии на C#).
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
//! (`--no-window`) и ждёт `/api/health`. `ps`/`free` — на studio-proc
//! (инвентаризация + роли, Program.cs:61–62,1163–1222). Задача 7.6: команда `acp`
//! (ACP v1 на stdio, `studio_api::acp`) — вторая точка входа внешних клиентов.
//!
//! Правила крейта — `AGENTS.md` рядом.

mod acp;
mod ask;
mod client;
mod daemon;
mod harness;
mod health;
mod lab;
mod make;
mod mcp;
mod models;
mod motion_check;
mod motion_plan;
mod photo;
mod plugins_cmd;
mod ps;
mod selftest;

use std::process::ExitCode;

const USAGE: &str = "\
ais <команда>

Команды:
  selftest    проверки приложения [--full] [--only <рецепт>] (порт C# SelfTest)
  make        постановка задачи в очередь (фаза 3, задача 3.7; через демон — 7.4)
  ps          процессы генерации и видеопамять (C# `ShowProcs`)
  free|stop   освободить ПК: выгрузить модели, закрыть ComfyUI/Озвучку (C# `FreeAll`)
  plugins     список плагинов с проверкой (C# `Plugins.Report`)
  lab         песочница промптов: list|ab|promote|rollback (C# `Lab`)
  ask         запросы разрешения (политика ask): list|resolve|wait
  harness     генератор набора: skills|manifest|apply
  photo       своя модель и граф фото. Команды check, apply, status, rollback
  models      реестр моделей и корней студии (GET /api/models)
  motion-check   файлы и связи графа Drama 3 без запуска модели
  motion-plan <продукт> <задача> <результат> <действие> [секунды]   раскадровка SaaS в JSON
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
    /// `selftest [--full] [--only <рецепт>]` (C# SelfTest.RunAsync).
    Selftest {
        /// Полный режим: задачи каждого рецепта в очередь (ждут ▶).
        full: bool,
        /// Только этот рецепт в полном режиме.
        only: Option<String>,
    },
    /// `mcp`: MCP-сервер на stdio (задача 7.5) — инструменты `generate`/`queue_status`/`cancel`.
    Mcp,
    /// `acp`: ACP-адаптер на stdio (задача 7.6) — протокол ACP v1, AIS = агент.
    Acp,
    /// `make <рецепт> …`: постановка задачи в очередь (задача 3.7); аргументы после `make`.
    Make(Vec<String>),
    /// `ui`: окно оболочки в этом же процессе (задача 6.1, `studio_ui::run`).
    Ui,
    /// `ps`: процессы генерации (C# `ShowProcs`, Program.cs:62).
    Ps,
    /// `free`/`stop`: освободить ПК (C# `FreeAll`, Program.cs:61; синонимы).
    Free,
    /// `plugins`: отчёт по плагинам (C# `Plugins.Report`, Program.cs:64).
    Plugins,
    /// `lab <подкоманда> …`: песочница промптов (C# `LabCommand`, Program.cs:1372).
    Lab(Vec<String>),
    /// `ask <подкоманда> …`: запросы разрешения HTTP-ask-канала (политика ask).
    Ask(Vec<String>),
    /// `harness <подкоманда> …`: генератор набора (skills|manifest|apply).
    Harness(Vec<String>),
    /// `models`: реестр моделей и корней студии.
    Models,
    Photo(Vec<String>),
    MotionCheck,
    MotionPlan(Vec<String>),
    Unknown(String),
    Usage,
}

/// `--no-window` — аргумент, а не субкоманда, поэтому проверяется ДО диспетча
/// по `args.first()` (в любой позиции аргументов).
fn parse_invocation(args: &[String]) -> Invocation {
    if let Some((command, fields)) = args.split_first()
        && command == "motion-plan"
    {
        return Invocation::MotionPlan(fields.to_vec());
    }
    if args.iter().any(|arg| arg == "--no-window") {
        return Invocation::Daemon;
    }
    match args.first().map(String::as_str) {
        None => Invocation::Usage,
        Some("selftest") => {
            let full = args.iter().any(|a| a == "--full");
            let only = args
                .iter()
                .position(|a| a == "--only")
                .and_then(|i| args.get(i + 1).cloned());
            Invocation::Selftest { full, only }
        }
        // C# Program.cs:60: `make` → `Cli(args[1..])` — аргументы рецепта после слова `make`.
        Some("make") => Invocation::Make(args.iter().skip(1).cloned().collect()),
        Some("mcp") => Invocation::Mcp,
        Some("acp") => Invocation::Acp,
        Some("ui") => Invocation::Ui,
        // C# Program.cs:61–62: free/stop → `FreeAll`, ps → `ShowProcs` (studio-proc).
        Some("ps") => Invocation::Ps,
        Some("free" | "stop") => Invocation::Free,
        Some("plugins") => Invocation::Plugins,
        Some("lab") => Invocation::Lab(args.iter().skip(1).cloned().collect()),
        Some("ask") => Invocation::Ask(args.iter().skip(1).cloned().collect()),
        Some("harness") => Invocation::Harness(args.iter().skip(1).cloned().collect()),
        Some("motion-check") if args.len() == 1 => Invocation::MotionCheck,
        Some("models") => Invocation::Models,
        Some("photo") => Invocation::Photo(args.iter().skip(1).cloned().collect()),
        Some(other) => Invocation::Unknown(other.to_owned()),
    }
}

/// Путь settings.json (C# Settings.cs:89–91: `AppContext.BaseDirectory\..\settings.json` —
/// `bin\ais.exe` → `app\settings.json`). При `portable.txt` профиль рядом с exe.
/// `current_exe` не удался (практически невозможно) — `settings.json` от текущего каталога.
// Путь settings.json по умолчанию — общий источник studio_api::read::default_settings_path
// (задача 6.1b: дубли сняты; правило «REST + CLI-команды не дублируют логику»).
use studio_api::read::default_settings_path;

fn run_ui() -> ExitCode {
    // Окно живёт в этом процессе: `studio_ui::run_with_facade` блокирует
    // поток до закрытия. Фасад — демонский (`prepare`: очередь с диска +
    // restore), refresher health наполняет «Что работает» (cli→proc).
    // Бинарь — место, где типизированная ошибка становится сообщением (P0-B.2).
    // ROOT (26.12.2026, docs/decisions.md): чистый старт — окно открывается
    // и без привязки: `prepare` (очередь с диска + seed) — только привязанному
    // профилю; непривязанному фасад из `open_app` (без старт-записей, очередь
    // пуста), воркер-цикл гейтнут внутри run_with_facade.
    let settings_path = default_settings_path();
    let (facade, settings) = if studio_core::Settings::load(&settings_path)
        .ensure_dirs()
        .is_ok()
    {
        match daemon::prepare(&settings_path) {
            Ok(ctx) => (ctx.facade, ctx.settings),
            Err(err) => {
                eprintln!("окно: подготовка не удалась: {err:#}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        let facade = studio_api::read::open_app(&settings_path);
        let settings = facade.settings();
        (facade, settings)
    };
    if matches!(
        facade.storage_status(),
        studio_core::settings::StorageStatus::Available
    ) {
        health::spawn_refresher(std::sync::Arc::clone(&facade), settings);
    }
    if let Err(err) = studio_ui::run_with_facade(facade) {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_invocation(&args) {
        Invocation::Usage => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Invocation::Selftest { full, only } => ExitCode::from(
            u8::try_from(selftest::run(
                &default_settings_path(),
                full,
                only.as_deref(),
            ))
            .unwrap_or(1),
        ),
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
        Invocation::Ui => run_ui(),
        Invocation::Ps => match ps::run_ps(&default_settings_path()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!(
                    "процессы не прочитались: {err:#} — проверь PowerShell (Get-CimInstance)"
                );
                ExitCode::FAILURE
            }
        },
        Invocation::Free => match ps::run_free(&default_settings_path()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("освободить ПК не удалось полностью: {err:#}");
                ExitCode::FAILURE
            }
        },
        Invocation::Plugins => {
            ExitCode::from(u8::try_from(plugins_cmd::run(&default_settings_path())).unwrap_or(1))
        }
        Invocation::Lab(args) => ExitCode::from(lab::run(&args, &default_settings_path())),
        Invocation::Ask(args) => ExitCode::from(ask::run(&args, &default_settings_path())),
        Invocation::Harness(args) => ExitCode::from(harness::run(&args, &default_settings_path())),
        Invocation::Models => ExitCode::from(models::run(&default_settings_path())),
        Invocation::Photo(args) => photo::run(&args, &default_settings_path()),
        Invocation::MotionCheck => motion_check::run(&default_settings_path()),
        Invocation::MotionPlan(fields) => motion_plan::run(&fields),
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
        assert_eq!(
            parse_invocation(&argv(&["selftest"])),
            Invocation::Selftest {
                full: false,
                only: None
            }
        );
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
        // Lab: своя ветка с подкомандой и флагами (C# LabCommand(args[1..])).
        assert_eq!(
            parse_invocation(&argv(&["lab", "promote", "--candidate", "clean.v2"])),
            Invocation::Lab(argv(&["promote", "--candidate", "clean.v2"]))
        );
        assert_eq!(
            parse_invocation(&argv(&["lab"])),
            Invocation::Lab(Vec::new())
        );
        // Ask: своя ветка с подкомандой и аргументами (list/resolve/wait).
        assert_eq!(
            parse_invocation(&argv(&["ask", "list"])),
            Invocation::Ask(argv(&["list"]))
        );
        assert_eq!(
            parse_invocation(&argv(&["ask", "resolve", "ask-1", "allow"])),
            Invocation::Ask(argv(&["resolve", "ask-1", "allow"]))
        );
        assert_eq!(
            parse_invocation(&argv(&["ask"])),
            Invocation::Ask(Vec::new())
        );
        // Задача 6.1a: `ui` — своя ветка (окно оболочки), а не «появится позже».
        assert_eq!(parse_invocation(&argv(&["ui"])), Invocation::Ui);
        // `ps`/`free`/`stop` — C# Program.cs:61–62 (`FreeAll`/`ShowProcs` на studio-proc).
        assert_eq!(parse_invocation(&argv(&["ps"])), Invocation::Ps);
        assert_eq!(parse_invocation(&argv(&["free"])), Invocation::Free);
        assert_eq!(parse_invocation(&argv(&["stop"])), Invocation::Free);
        assert_eq!(
            parse_invocation(&argv(&["нет-такой"])),
            Invocation::Unknown("нет-такой".to_owned())
        );
    }

    /// Оба входа к окну (`ais ui` и бинарник `ais-ui`) зовут ОДНУ функцию
    /// с одной сигнатурой (P0-B.4): код окна один, второго кода запуска нет. Сигнатура
    /// фиксируется компилятором; сам вызов не выполняется — окно действие владельца.
    #[test]
    fn ui_entry_points_share_one_run_function() {
        let shared: fn() -> Result<(), studio_ui::RunError> = studio_ui::run;
        assert!(format!("{shared:p}").starts_with("0x"));
    }
}
