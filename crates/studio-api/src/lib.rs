//! studio-api — интерфейсы: HTTP `127.0.0.1` (порт из конфига, Origin-проверка POST),
//! MCP stdio-мост (песочница на уровне MCP), ACP JSON-RPC 2.0.
//!
//! Зависимости: studio-core + studio-queue + studio-media.
//! Правила крейта — `AGENTS.md` рядом. Реализация: фаза 7.
//!
//! Задача 6.0b (slice фазы 7.1) — [`read`]: минимальный in-process read-фасад студии
//! ([`ReadFacade`]) для вкладок UI «Очередь»/«Создать»/«Настройки» (граница фаза 6:
//! ui → core+theme+api — данные UI получает ТОЛЬКО через api):
//!
//! - снимок очереди (элементы/статусы/позиция/ETA/VRAM — под строки `QueueReadout`,
//!   `<design_system>`:211), рецепты, настройки, проекты — типизированные структуры
//!   (`serde::Serialize`) под прямое потребление UI-виджетами;
//! - постановка в очередь — только через `studio_core::build_job` (единая точка входа,
//!   parity-map.md:62); проверок песочницы/лицензий фасад НЕ дублирует;
//! - «Start» НЕ принимается: у фасада НЕТ методов start/pause/resume/stop — ▶ и управление
//!   запуском только у владельца очереди (правило 4 CLAUDE.md); операции владельца (задача
//!   7.3, D-P7-3): cancel/hold/bulk — обёртки над studio-queue (`ReadFacade::cancel`,
//!   `ReadFacade::bulk`), семантика дословно C# (Queue.cs:295–306, QueueOps.cs:11–72);
//! - очередь — только через API [`studio_queue::JobQueue`] (прямых чтений/записей
//!   queue.json из фасада нет — класс known-bugs «CLI interim Load+Add» не повторяется);
//! - MCP/ACP-обвязка — следующие срезы фазы 7 (7.5/7.6); HTTP — [`http`] ниже (7.2).
//!
//! Задача 7.2 (фаза 7 «API и мосты», первая) — [`http`]: рукописный HTTP/1.1 сервер
//! (решение D-P7-1) — инфраструктура демона: bind `127.0.0.1` (порт из
//! [`studio_core::Settings`], один инстанс: порт = лок), парсинг запроса с лимитами
//! (числа — `Settings`, D-P7-8), маршрутизация-скелет `(method, path)` → обработчик,
//! Origin-гейт на все не-GET (D-P7-2 — Rust строже C#), таймауты на всё, keep-alive;
//! персистентный демон — D-P7-4.
//!
//! Задача 7.3 (фаза 7, вторая) — [`endpoints`]: HTTP-эндпоинты поверх [`ReadFacade`] и
//! ядра 7.2 — 10 GET (`/api/state?w=1`, `/api/recipes`, `/api/settings`, `/api/queue`,
//! `/api/queue/state`, `/api/projects`, `/api/version`, `/api/health`, `/api/file`,
//! `/api/thumb`) + 4 POST (`/api/run`, `/api/queue/cancel`, `/api/bye`, `/api/queue/bulk`;
//! parity-map:73 — bulk+bye ОБЯЗАНЫ exposed); НЕ выставляются owner-action эндпоинты
//! (правило 4, decisions:76–77) → 405/404 автоматически. Файлы — только из песочницы
//! studio-core ([`ReadFacade::allowed_output_file`]); Origin-гейт/таймауты — ядро (D-P7-2).
//! Интеграция в daemon `run_daemon` — 7.4.

//! Задача 7.5 (фаза 7, третья) — [`mcp`]: MCP-сервер на stdio (построчный JSON-RPC 2.0):
//! `initialize`, `ping`, `tools/list`, `tools/call`; инструменты D-P7-5 — `generate`
//! (`POST /api/run`, только в очередь), `queue_status` (`/api/queue`), `cancel`
//! (`/api/queue/cancel`). Мост — тонкий адаптер к живому демону ([`http::Client`], `Origin`
//! обязателен — D-P7-2); демон не поднят → `--no-window` (Mcp.cs:321–328). Аргументы —
//! whitelist; песочница `text_file` — в `BuildJob`. 10 остальных паритет-инструментов —
//! волна 2.

//! Задача 7.6 (фаза 7, четвёртая) — [`acp`]: ACP-адаптер на stdio (построчный JSON-RPC 2.0,
//! протокол ACP v1 stable): AIS = АГЕНТ, внешний клиент (Orca/Zed/Cursor) = КЛИЕНТ.
//! `initialize` (`protocolVersion: "1"`, `authMethods: []`), `session/new` (cwd — в
//! песочнице `AiRoot`, непустой `mcpServers` отклоняется), `session/prompt` (задача в
//! очередь демона, ответ `end_turn` сразу — правило 4; `refusal`/`cancelled` как stopReason),
//! `session/cancel` — уведомление. Обновления хода — `session/update`
//! (`agent_message_chunk`, `tool_call`). Мост — тот же [`http::Client`] (D-P7-4, `Origin`
//! обязателен — D-P7-2), что у MCP.

pub mod acp;
pub mod custom_photo;
pub mod endpoints;
pub mod engine;
pub mod film;
pub mod guard;
pub mod health;
pub mod http;
pub mod interview;
pub mod mcp;
pub mod read;
pub mod results;
pub mod wishlist;
pub mod worker;

pub use interview::InterviewState;
pub use wishlist::{WishError, WishItem, Wishlist};
pub use worker::{EngineSink, SinkOutput, Step, Worker, WorkerError};

pub use read::{
    ApiError, BulkOutcome, BulkSkipped, ComponentInfo, KnownQueueStatus, LevelInfo, ProjectView,
    ProjectsView, QueueRow, QueueSnapshot, QueueStatus, ReadFacade, RecipeInfo, ReviewCard,
    SettingsView, StatusCounts, StepView,
};

// Типы очереди, которые фасад возвращает наружу (enqueue → [`ReadFacade::enqueue`]) и
// которые принимает bulk (операции владельца, задача 6.2): UI называет их через api
// (граница ui → core+theme+api; studio-queue ui не видит).
pub use studio_queue::{BulkOp, MoveDir, QueueItem};
