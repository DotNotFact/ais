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
//!   запуском только у владельца очереди (правило 4 CLAUDE.md); cancel/hold/bulk — открытый
//!   вопрос фазы 6.3/7 (см. REPORT задачи 6.0b);
//! - очередь — только через API [`studio_queue::JobQueue`] (прямых чтений/записей
//!   queue.json из фасада нет — класс known-bugs «CLI interim Load+Add» не повторяется);
//! - MCP/ACP-обвязка — следующие срезы фазы 7 (7.5/7.6); HTTP — [`http`] ниже (7.2).
//!
//! Задача 7.2 (фаза 7 «API и мосты», первая) — [`http`]: рукописный HTTP/1.1 сервер
//! (решение D-P7-1) — инфраструктура демона: bind `127.0.0.1` (порт из
//! [`studio_core::Settings`], один инстанс: порт = лок), парсинг запроса с лимитами
//! (числа — `Settings`, D-P7-8), маршрутизация-скелет `(method, path)` → обработчик,
//! Origin-гейт на все не-GET (D-P7-2 — Rust строже C#), таймауты на всё, keep-alive;
//! персистентный демон — D-P7-4. Бизнес-эндпоинты (`/api/run`, `/api/state`) — 7.3;
//! интеграция в daemon `run_daemon` — 7.4.

pub mod http;
pub mod read;

pub use read::{
    ApiError, ComponentInfo, LevelInfo, ProjectView, ProjectsView, QueueRow, QueueSnapshot,
    QueueStatus, ReadFacade, RecipeInfo, SettingsView, StatusCounts, StepView,
};

// Типы очереди, которые фасад возвращает наружу (enqueue → [`ReadFacade::enqueue`]):
// UI называет их через api (граница ui → core+theme+api; studio-queue ui не видит).
pub use studio_queue::QueueItem;
