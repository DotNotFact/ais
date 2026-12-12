//! studio-queue — очередь задач: queue.json-совместимый формат C#-приложения,
//! группы, атомарная запись (`.tmp` → замена + `.bak`), error-карточки.
//!
//! Зависимость: studio-core. Правила крейта — `AGENTS.md` рядом. Реализация: фаза 3.
//!
//! Задача 3.3 — [`JobQueue`]: атомарный queue.json (Queue.cs:115–138), восстановление
//! из `.bak` (Queue.cs:80–84; SelfTest.cs:497), error-карточка при Load (Queue.cs:106),
//! id = 8 hex (Queue.cs:30), Auto не сериализуется (parity-map:57), bulk-операции
//! `QueueOps` (QueueOps.cs; лимит — параметр, из настроек — 3.4).

pub mod item;
pub mod ops;
pub mod queue;

pub use item::{QueueItem, StepState};
pub use ops::{BulkOp, BulkResult, bulk};
pub use queue::{JobQueue, MoveDir, QueueError, RestoreFn, RestoreResult};
