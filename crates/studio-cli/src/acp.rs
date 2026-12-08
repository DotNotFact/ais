//! Команда `aistudio-rs acp` (задача 7.6): ACP-адаптер студии на stdio.
//!
//! Мост — тонкий адаптер к ЖИВОМУ демону по HTTP (D-P7-4), как `mcp` 7.5: сам он не пишет
//! `queue.json` и не строит `Job`. Демон не поднят — `--no-window` в фоне и опрос
//! `/api/health`. Реализация протокола (ACP v1) — `studio_api::acp`; здесь только провод
//! stdin/stdout и настройки студии.

use std::io;
use std::path::Path;
use std::sync::Arc;

use anyhow::Context as _;
use studio_api::acp::AcpServer;
use studio_core::Settings;

/// stdio-цикл ACP: stdout — только сообщения протокола, логи — в stderr (клиент читает
/// stdout как JSONL, посторонняя строка ломает сессию).
///
/// # Errors
///
/// Ошибка чтения stdin / записи stdout (клиент закрыл канал — штатный конец).
pub fn run(settings_path: &Path) -> anyhow::Result<()> {
    let settings = Settings::load(settings_path);
    if let Some(warning) = settings.load_warning() {
        eprintln!("Настройки: {warning}");
    }
    // Демон поднимает свои каталоги; здесь предупреждение, а не отказ: ACP не пишет на диск.
    if let Err(err) = settings.ensure_dirs() {
        eprintln!("каталоги студии: {err}");
    }
    let server = Arc::new(AcpServer::new(&settings));
    // Stdout (не StdoutLock): поток хода пишет из своего потока — замок берёт сам адаптер.
    server
        .serve(io::stdin().lock(), io::stdout())
        .context("ACP: stdio-цикл оборвался")
}
