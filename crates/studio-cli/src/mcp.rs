//! Команда `ais mcp` (задача 7.5): MCP-сервер студии на stdio.
//!
//! Мост — тонкий адаптер к ЖИВОМУ демону по HTTP (D-P7-4): сам он не пишет `queue.json`
//! и не строит `Job` — `BuildJob` и очередь остаются на сервере (7.4). Демон не поднят —
//! `--no-window` в фоне и опрос `/api/health` (Mcp.cs:321–328). Реализация протокола —
//! `studio_api::mcp`; здесь только провод stdin/stdout и настройки студии.

use std::io;
use std::path::Path;

use anyhow::Context as _;
use studio_api::mcp::McpServer;
use studio_core::Settings;

/// stdio-цикл MCP: stdout — только сообщения протокола, логи — в stderr (агент читает
/// stdout как JSONL, посторонняя строка ломает сессию).
///
/// # Errors
///
/// Ошибка чтения stdin / записи stdout (клиент закрыл канал — штатный конец).
pub fn run(settings_path: &Path) -> anyhow::Result<()> {
    let settings = Settings::load(settings_path);
    if let Some(warning) = settings.load_warning() {
        // C# Program.cs:21: владелец должен знать о проблеме settings.json — в stderr.
        eprintln!("Настройки: {warning}");
    }
    // Мост пишет журнал действий. До подключения хранилища он недоступен.
    settings
        .ensure_dirs()
        .context("подключите хранилище в AIS")?;
    let server = McpServer::new(&settings);
    let stdout = io::stdout();
    // BufReader<Stdin> вместо StdinLock: elicitation читает stdin из reader-потока,
    // а MutexGuard<StdinRaw> — не Send.
    // На части версий stable этой проверки ещё нет. Область ограничена одним let.
    #[allow(unknown_lints)]
    #[allow(
        clippy::bufreader_stdin,
        reason = "McpServer::serve requires Send + static. StdinLock cannot cross threads."
    )]
    let input = io::BufReader::new(io::stdin());
    server
        .serve(input, stdout.lock())
        .context("MCP: stdio-цикл оборвался")
}
