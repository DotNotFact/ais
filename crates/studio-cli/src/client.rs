//! Клиент живого демона для команд CLI (задача 7.4). Реализация переехала в
//! `studio_api::http` (задача 7.5: тот же клиент нужен MCP-мосту) — здесь только
//! re-export и автозапуск демона из ЭТОГО бинаря (`current_exe`).
//!
//! Мосты ОБЯЗАНЫ слать `Origin` (D-P7-2: Rust строже C# — без Origin любой не-GET
//! получает 403; прецедент C# — Mcp.cs:134, Program.cs:1415).

pub use studio_api::http::{Client, ClientError};

/// Поднять демон, если он не отвечает (паритет C# `EnsureServer`, Mcp.cs:321–328):
/// `aistudio-rs --no-window` в фоне → опрос `/api/health` 30 × 500 мс. Вывод
/// дочернего демона — в `<AiRoot>/logs/daemon.log` (путь несёт `Client` из
/// настроек, см. `studio_api::http::daemon_log_path`), а не в null.
///
/// # Errors
///
/// Строка-причина для «ERROR …»: exe не запустился или демон не ответил за 15 с.
pub fn ensure_daemon(api: &Client) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|err| format!("current_exe: {err}"))?;
    studio_api::http::ensure_daemon(api, &exe)
}
