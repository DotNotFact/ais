//! Задача 7.2 (фаза 7 «API и мосты», ПЕРВАЯ задача) — HTTP-инфраструктура демона студии.
//!
//! Рукописный HTTP/1.1 сервер (решение D-P7-1: без `hyper`/`reqwest`/`axum` — прецедент
//! studio-media `http.rs`, decisions:144 п.4; малая поверхность зависимостей, размер exe).
//!
//! Скоуп 7.2 — инфраструктура, НЕ бизнес-эндпоинты (`/api/run`, `/api/state` и т.п. —
//! задача 7.3; здесь — тест-маршруты для проверки Origin/405/таймаутов/парсинга):
//!
//! - [`HttpServer`] — bind `127.0.0.1` только (внешний доступ не нужен), порт —
//!   [`studio_core::Settings::daemon_port`] (один инстанс: порт = лок, parity-map:51 —
//!   PID-локи в C# нет); персистентный accept-цикл (D-P7-4: демон живёт до STOP);
//!   конкурентность — std threads, thread-per-connection (D-P7-1: выбор автора 7.2 —
//!   нулевые новые зависимости; прецедент std-демона studio-cli main.rs:142–158,
//!   интеграция 7.4 — в этот же демон);
//! - [`Request`] — рукописный парсинг запроса: request-line, заголовки, тело по
//!   `Content-Length`; ВСЁ с лимитами из [`studio_core::Settings`] (D-P7-8:
//!   `api_timeout_sec`, `api_handler_timeout_sec`, `api_max_body_bytes`,
//!   `api_max_header_bytes`, `api_max_header_count` — новые ключи ТОЛЬКО полями структуры:
//!   known-bugs:44–49); переполнение/битый запрос → error-ответ
//!   (400/408/413/431/501), не паника и не падение демона;
//! - [`Router`] — маршрутизация-скелет: `(method, path)` → [`Handler`]; GET-whitelist —
//!   паритет Dashboard.cs:416–417: GET на `/api/*` без GET-маршрута → 405
//!   (Dashboard.cs:132); неизвестный `/api/*` POST → 404 (Dashboard.cs:387–389);
//! - Origin-гейт (D-P7-2 — Rust СТРОЖЕ C#): все методы кроме GET обязаны иметь ровно один
//!   Origin из allowlist (`http://localhost:<порт>` + `http://127.0.0.1:<порт>`, порт —
//!   забиненный = из конфига); нет Origin → 403 (C# пропускал без Origin, parity-map:53 —
//!   осознанное расхождение; мосты MCP/CLI обязаны слать Origin, Mcp.cs:134);
//! - таймауты на всё: socket I/O + дедлайн разбора + keep-alive-пауза
//!   (`api_timeout_sec` → 408) + бюджет обработчика (`api_handler_timeout_sec` → 503);
//! - keep-alive (HTTP/1.1 default — опрос UI 700/2000 мс не переподключается,
//!   parity-map:67); ошибки — всегда close (паритет C# `Response.Close()`);
//! - тело — [`Request::json_object`]: `serde_json::Map` (паритет C# `JsonObject`,
//!   Program.cs:186; [`crate::ReadFacade::enqueue`] принимает `&Map` — read.rs:563;
//!   фаза 7 десериализует тело в Map сама — read.rs:9–10).
//!
//! WebSocket ВООБЩЕ нет (parity-map:67,83 — в C# его нет: опрос `/api/state` 700/2000 мс
//! и `/api/queue/state` 1/2 с). Бизнес-логики нет (7.3). Интеграция в daemon `run_daemon`
//! studio-cli — задача 7.4. Ошибки — только [`HttpError`] (thiserror).

mod client;
mod error;
mod request;
mod response;
mod router;
mod server;

pub use client::{
    Client, ClientError, QueueChange, RemoteJob, RemoteQueue, daemon_log_path, ensure_daemon,
    url_encode,
};
pub use error::HttpError;
pub use request::{Method, Request};
pub use response::Response;
pub use router::{Handler, Router};
pub use server::HttpServer;
