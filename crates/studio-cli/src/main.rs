//! aistudio-rs — CLI-хаб AI Studio (порт C#-версии `D:\AI\app`).
//!
//! Фаза 0 (харнес): скелет — разбор аргументов и честная заглушка `selftest`.
//! Полный набор команд (`make`, `ps`, `mcp`, `ui`) и все проверки selftest
//! появляются в фазах 2–8 (см. `docs/parity-map.md`, пункты 8–9).
//!
//! Правила крейта — `AGENTS.md` рядом.

use std::process::ExitCode;

const USAGE: &str = "\
aistudio-rs <команда>

Команды:
  selftest   проверки приложения (скелет фазы 0; полный порт — фаза 8)
  make       постановка задачи в очередь (фаза 3)
  ps         состояние очереди (фаза 3)
  mcp        MCP-мост через stdio (фаза 7)
  ui         запуск окна интерфейса (фаза 6)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("selftest") => {
            println!("aistudio-rs selftest — скелет фазы 0");
            println!("[ok] binary launched");
            println!("[ok] аргументы разобраны");
            println!("ВСЁ OK");
            ExitCode::SUCCESS
        }
        Some("make" | "ps" | "mcp" | "ui") => {
            let cmd = args.first().map(String::as_str).unwrap_or_default();
            eprintln!("команда `{cmd}` появится в одной из фаз 2–8 (см. IMPLEMENTATION_PLAN.md)");
            ExitCode::FAILURE
        }
        Some(other) => {
            eprintln!("неизвестная команда: {other}");
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
