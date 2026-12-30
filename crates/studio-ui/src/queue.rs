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
pub const fn row_cancellable(row: &QueueRow) -> bool {
    matches!(
        row.status,
        QueueStatus::Known(KnownQueueStatus::Waiting | KnownQueueStatus::Paused)
    )
}

/// Строка ставится на паузу (waiting — `Pause`, QueueOps.cs: только не начатые).
#[must_use]
pub const fn row_pausable(row: &QueueRow) -> bool {
    matches!(row.status, QueueStatus::Known(KnownQueueStatus::Waiting))
}

/// Строка снимается с паузы (paused — `Unpause`, QueueOps.cs).
#[must_use]
pub const fn row_resumable(row: &QueueRow) -> bool {
    matches!(row.status, QueueStatus::Known(KnownQueueStatus::Paused))
}

/// Группы очереди в порядке первого появления (v6 фильтр «Группа: …»).
/// Пустая группа строки — тоже группа (показывается как есть, без переименований).
#[must_use]
pub fn group_names(rows: &[QueueRow]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for row in rows {
        if !out.contains(&row.group) {
            out.push(row.group.clone());
        }
    }
    out
}

/// Строка проходит фильтр группы (`None` — все группы).
#[must_use]
pub fn row_matches_group(row: &QueueRow, group: Option<&str>) -> bool {
    group.is_none_or(|name| row.group == name)
}

/// Направление роуминга по списку очереди (UIX §6: стрелки + Home/End).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Roam {
    /// ↑ — предыдущая строка (у края — остаться).
    Up,
    /// ↓ — следующая строка (у края — остаться).
    Down,
    /// Home — первая строка.
    Home,
    /// End — последняя строка.
    End,
}

/// Новый индекс выбора при роуминге: кламп по краям, без зацикливания.
/// Пустой список — `None`; без текущего выбора ↑/End берут последнюю,
/// ↓/Home — первую.
#[must_use]
pub fn roam(current: Option<usize>, len: usize, direction: Roam) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    Some(match (direction, current) {
        (Roam::Home, _) | (Roam::Down, None) => 0,
        (Roam::End, _) | (Roam::Up, None) => last,
        (Roam::Down, Some(index)) => index.saturating_add(1).min(last),
        (Roam::Up, Some(index)) => index.saturating_sub(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_api::QueueStatus;

    /// Строка с группой (для фильтра/роуминга).
    fn row_in_group(status: QueueStatus, group: &str) -> QueueRow {
        let mut row = row(status);
        row.group = group.to_owned();
        row
    }

    #[test]
    fn groups_dedup_in_first_appearance_order() {
        let rows = vec![
            row_in_group(QueueStatus::Known(KnownQueueStatus::Waiting), "Project"),
            row_in_group(QueueStatus::Known(KnownQueueStatus::Waiting), "House"),
            row_in_group(QueueStatus::Known(KnownQueueStatus::Done), "Project"),
        ];
        assert_eq!(
            group_names(&rows),
            vec!["Project".to_owned(), "House".to_owned()]
        );
        assert!(group_names(&[]).is_empty(), "пустых строк: групп нет");
        // Фильтр: None — все; Some — только своя группа.
        assert!(rows.iter().all(|r| row_matches_group(r, None)));
        assert_eq!(
            rows.iter()
                .filter(|r| row_matches_group(r, Some("House")))
                .count(),
            1
        );
        assert_eq!(
            rows.iter()
                .filter(|r| row_matches_group(r, Some("Нет такой")))
                .count(),
            0
        );
    }

    #[test]
    fn roam_clamps_and_handles_empty() {
        assert_eq!(roam(None, 0, Roam::Down), None);
        assert_eq!(roam(Some(0), 0, Roam::End), None);
        assert_eq!(roam(None, 3, Roam::Down), Some(0));
        assert_eq!(roam(None, 3, Roam::Up), Some(2));
        assert_eq!(roam(Some(0), 3, Roam::Up), Some(0)); // кламп, не цикл
        assert_eq!(roam(Some(2), 3, Roam::Down), Some(2));
        assert_eq!(roam(Some(1), 3, Roam::Down), Some(2));
        assert_eq!(roam(Some(1), 3, Roam::Home), Some(0));
        assert_eq!(roam(Some(1), 3, Roam::End), Some(2));
    }

    /// Минимальная строка очереди под предикаты (поля-заглушки; интересует только статус).
    fn row(status: QueueStatus) -> QueueRow {
        QueueRow {
            result_ids: Vec::new(),
            request_id: None,
            retry_of: None,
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
            runnable: false,
            expected_sec: None,
            starts_in_sec: None,
            left_sec: None,
            stage_index: None,
            stage: None,
            percent: None,
            total: None,
            quiet_sec: None,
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
