//! Вкладка «Очередь» (задача 6.2): снимок очереди через [`ReadFacade`].
//!
//! Правила (план восстановления `D:\AI\docs\TODO_PATH.md`, 6.2;
//! `crates/studio-ui/AGENTS.md`):
//! - снимок и операции только через фасад: очередь — экземпляр владельца
//!   ([`ReadFacade`]); UI не читает и не пишет queue.json напрямую;
//! - операции владельца и только безопасные: cancel (Queue.cs:295–306 — waiting/paused →
//!   cancelled) и bulk pause/unpause (QueueOps.cs — только не начатые); ▶ и запуск движков
//!   НЕТ (правило 4 — регресс-тест `queue_tab_no_start_controls`);
//! - статусы — pass-through: неизвестная строка queue.json показывается как есть
//!   (честность: UI видит то, что на диске, `QueueStatus::Other`);
//! - числа (позиции, счётчики) — из снимка, UI их не вычисляет.

use studio_api::{KnownQueueStatus, QueueRow, QueueStatus};

/// Подпись статуса по-русски; `Other` — pass-through (UI видит то, что на диске).
#[must_use]
pub fn status_label(status: &QueueStatus) -> String {
    match status {
        QueueStatus::Known(known) => match known {
            KnownQueueStatus::Waiting => "Ожидает".to_owned(),
            KnownQueueStatus::Running => "Выполняется".to_owned(),
            KnownQueueStatus::Paused => "Пауза".to_owned(),
            KnownQueueStatus::Done => "Готово".to_owned(),
            KnownQueueStatus::Error => "Ошибка".to_owned(),
            KnownQueueStatus::Cancelled => "Отменено".to_owned(),
        },
        QueueStatus::Other(raw) => raw.clone(),
    }
}

/// Строка отменяема (waiting/paused — `Cancel`, Queue.cs:295–306: только не начатые).
#[must_use]
pub fn row_cancellable(row: &QueueRow) -> bool {
    matches!(
        row.status,
        QueueStatus::Known(KnownQueueStatus::Waiting | KnownQueueStatus::Paused)
    )
}

/// Строка ставится на паузу (waiting — `Pause`, QueueOps.cs: только не начатые).
#[must_use]
pub fn row_pausable(row: &QueueRow) -> bool {
    matches!(row.status, QueueStatus::Known(KnownQueueStatus::Waiting))
}

/// Строка снимается с паузы (paused — `Unpause`, QueueOps.cs).
#[must_use]
pub fn row_resumable(row: &QueueRow) -> bool {
    matches!(row.status, QueueStatus::Known(KnownQueueStatus::Paused))
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_api::QueueStatus;

    /// Минимальная строка очереди под предикаты (поля-заглушки; интересует только статус).
    fn row(status: QueueStatus) -> QueueRow {
        QueueRow {
            id: "a1b2c3d4".to_owned(),
            position: 1,
            status,
            group: String::new(),
            mode: "local".to_owned(),
            topic: "Тема".to_owned(),
            recipe_key: "photo".to_owned(),
            recipe_title: "Фото".to_owned(),
            eta: None,
            vram: Vec::new(),
            auto: false,
            added: String::new(),
            started: None,
            finished: None,
            error: None,
            files: Vec::new(),
            steps: Vec::new(),
            work_dir: None,
            payload: serde_json::Value::Null,
        }
    }

    #[test]
    fn status_label_known_and_passthrough() {
        assert_eq!(
            status_label(&QueueStatus::Known(KnownQueueStatus::Waiting)),
            "Ожидает"
        );
        assert_eq!(
            status_label(&QueueStatus::Known(KnownQueueStatus::Running)),
            "Выполняется"
        );
        assert_eq!(
            status_label(&QueueStatus::Known(KnownQueueStatus::Paused)),
            "Пауза"
        );
        assert_eq!(
            status_label(&QueueStatus::Known(KnownQueueStatus::Done)),
            "Готово"
        );
        assert_eq!(
            status_label(&QueueStatus::Known(KnownQueueStatus::Error)),
            "Ошибка"
        );
        assert_eq!(
            status_label(&QueueStatus::Known(KnownQueueStatus::Cancelled)),
            "Отменено"
        );
        // Неизвестная строка queue.json — pass-through дословно (честность).
        assert_eq!(
            status_label(&QueueStatus::Other("странный".to_owned())),
            "странный"
        );
    }

    #[test]
    fn row_operations_match_queue_semantics() {
        // Cancel: waiting/paused (Queue.cs:295–306); running/done/error/cancelled — нет.
        assert!(row_cancellable(&row(QueueStatus::Known(
            KnownQueueStatus::Waiting
        ))));
        assert!(row_cancellable(&row(QueueStatus::Known(
            KnownQueueStatus::Paused
        ))));
        assert!(!row_cancellable(&row(QueueStatus::Known(
            KnownQueueStatus::Running
        ))));
        assert!(!row_cancellable(&row(QueueStatus::Known(
            KnownQueueStatus::Done
        ))));
        assert!(!row_cancellable(&row(QueueStatus::Other("x".to_owned()))));
        // Pause: только waiting; Unpause: только paused (QueueOps.cs — не начатые).
        assert!(row_pausable(&row(QueueStatus::Known(
            KnownQueueStatus::Waiting
        ))));
        assert!(!row_pausable(&row(QueueStatus::Known(
            KnownQueueStatus::Paused
        ))));
        assert!(row_resumable(&row(QueueStatus::Known(
            KnownQueueStatus::Paused
        ))));
        assert!(!row_resumable(&row(QueueStatus::Known(
            KnownQueueStatus::Waiting
        ))));
    }
}
