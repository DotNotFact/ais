//! Массовые правки не начатых задач очереди — `QueueOps.Bulk` (QueueOps.cs:11–72):
//! «Голос…», «Пауза», «Снять паузу».
//!
//! Ничего не запускает и не удаляет: идущие и завершённые
//! задачи не трогаются, причина отказа возвращается по каждой.
//!
//! Лимит 500 (QueueOps.cs:19; parity-map:118) — ПАРАМЕТР вызывающему (числа из настроек — 3.4,
//! не хардкод в логике).

use serde_json::Value;

use crate::queue::JobQueue;

/// Операция bulk-правки (QueueOps.cs:22–40): pause | unpause | voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkOp {
    Pause,
    Unpause,
    Voice,
}

/// Результат bulk-операции (QueueOps.cs:9: `{ changed, skipped:[{id, name, reason}], voice }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkResult {
    pub changed: usize,
    /// Пропущенные: id → причина отказа.
    pub skipped: Vec<(String, String)>,
    /// Голос (для op=voice): имя или «по умолчанию».
    pub voice: Option<String>,
    /// Общая ошибка (пусто ids / лимит / неизвестная операция / голос не найден).
    pub error: Option<String>,
}

/// Bulk-правка очереди (QueueOps.cs:13–50 `Bulk`): op по списку id; только не начатые.
///
/// # Errors
///
/// [`crate::queue::QueueError::Io`] — ошибка записи очереди на диск.
pub fn bulk(
    q: &JobQueue,
    op: BulkOp,
    ids: &[String],
    voice_id: &str,
    limit: usize,
) -> Result<BulkResult, crate::queue::QueueError> {
    let mut res = BulkResult {
        changed: 0,
        skipped: Vec::new(),
        voice: None,
        error: None,
    };
    // QueueOps.cs:18–19: пусто → ошибка; больше лимита → ошибка (лимит — параметр, 3.4).
    if ids.is_empty() {
        res.error = Some("Не выбрано ни одной задачи.".to_string());
        return Ok(res);
    }
    if ids.len() > limit {
        res.error = Some(format!("За раз — не больше {limit} задач."));
        return Ok(res);
    }
    // QueueOps.cs:36 (op=voice): имя голоса — «по умолчанию» при пустом voiceId.
    if op == BulkOp::Voice {
        res.voice = Some(if voice_id.is_empty() {
            "по умолчанию".to_string()
        } else {
            voice_id.to_string()
        });
    }
    // QueueOps.cs:43 JobQueue.Edit: только waiting/paused; причина по каждой (дословно C#).
    let edits = q.edit(ids, |it| {
        match op {
            BulkOp::Pause => {
                // Queue.cs:346: уже на паузе → причина.
                if it.status == "paused" {
                    return Some("уже на паузе".to_string());
                }
                it.status = "paused".to_string();
                it.auto = false;
                None
            }
            BulkOp::Unpause => {
                // Queue.cs:347: не на паузе → причина.
                if it.status != "paused" {
                    return Some("не на паузе".to_string());
                }
                it.status = "waiting".to_string();
                None
            }
            BulkOp::Voice => {
                // QueueOps.cs:55–71 SetVoice: voiceId в payload; для не-film — пересборка Job.
                // В 3.2/3.3 BuildJob-пересборка — на стороне вызывающего (build_job); здесь
                // payload обновляется, job пересобирает вызывающий через studio_core::build_job.
                it.payload["voiceId"] = Value::String(voice_id.to_string());
                None
            }
        }
    })?;
    for (id, err) in edits {
        match err {
            None => res.changed += 1,
            Some(reason) => res.skipped.push((id, reason)),
        }
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::JobQueue;
    use std::fs;

    fn tmp_queue(tag: &str) -> JobQueue {
        let dir =
            std::env::temp_dir().join(format!("studio-queue-ops-{}-{tag}", std::process::id()));
        fs::create_dir_all(&dir).expect("временный каталог");
        JobQueue::default_with_file(dir.join("queue.json"))
    }

    #[test]
    fn empty_ids_is_error() {
        // QueueOps.cs:18: «Не выбрано ни одной задачи.»
        let q = tmp_queue("empty");
        let res = bulk(&q, BulkOp::Pause, &[], "", 500).expect("bulk");
        assert_eq!(res.error.as_deref(), Some("Не выбрано ни одной задачи."));
    }

    #[test]
    fn over_limit_is_error() {
        // QueueOps.cs:19 / parity-map:118: лимит — параметр (500 по умолчанию C#).
        let q = tmp_queue("limit");
        let ids: Vec<String> = (0..501).map(|i| format!("id{i:04}")).collect();
        let res = bulk(&q, BulkOp::Pause, &ids, "", 500).expect("bulk");
        assert_eq!(res.error.as_deref(), Some("За раз — не больше 500 задач."));
        // Лимит 1000 — те же 501 проходят гейт лимита (но задач нет → skipped).
        let res2 = bulk(&q, BulkOp::Pause, &ids, "", 1000).expect("bulk");
        assert!(res2.error.is_none());
    }

    #[test]
    fn pause_unpause_only_unstarted() {
        // QueueOps.cs:24–25 / parity-map:118: bulk по не начатым; идущие не трогаются.
        let q = tmp_queue("pu");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("a");
        let b = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "B".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("b");
        q.mark_running(&b.id).expect("mark b running");
        let ids = vec![a.id.clone(), b.id.clone()];
        let res = bulk(&q, BulkOp::Pause, &ids, "", 500).expect("pause");
        assert_eq!(res.changed, 1, "только A (waiting) поставлен на паузу");
        assert_eq!(res.skipped.len(), 1);
        assert_eq!(q.find(&a.id).expect("a").status, "paused");
        assert_eq!(
            q.find(&b.id).expect("b").status,
            "running",
            "идущая не тронута"
        );
        // Снять паузу: A → waiting.
        let res2 =
            bulk(&q, BulkOp::Unpause, std::slice::from_ref(&a.id), "", 500).expect("unpause");
        assert_eq!(res2.changed, 1);
        assert_eq!(q.find(&a.id).expect("a").status, "waiting");
    }

    #[test]
    fn voice_sets_payload_voice_id() {
        // QueueOps.cs:63: payload["voiceId"] = voiceId (для не-film пересборка — вызывающий).
        let q = tmp_queue("voice");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("a");
        let res =
            bulk(&q, BulkOp::Voice, std::slice::from_ref(&a.id), "gemma", 500).expect("voice");
        assert_eq!(res.changed, 1);
        assert_eq!(res.voice.as_deref(), Some("gemma"));
        let it = q.find(&a.id).expect("a");
        assert_eq!(it.payload["voiceId"].as_str(), Some("gemma"));
    }

    #[test]
    fn pause_already_paused_returns_reason() {
        // MINOR-7c: уже на паузе → причина «уже на паузе» (Queue.cs:346).
        let q = tmp_queue("already_paused");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("a");
        // Первый pause — успех.
        let res1 = bulk(&q, BulkOp::Pause, std::slice::from_ref(&a.id), "", 500).expect("pause1");
        assert_eq!(res1.changed, 1);
        // Второй pause — «уже на паузе».
        let res2 = bulk(&q, BulkOp::Pause, std::slice::from_ref(&a.id), "", 500).expect("pause2");
        assert_eq!(res2.changed, 0);
        assert_eq!(res2.skipped[0].1, "уже на паузе");
    }

    #[test]
    fn unpause_not_paused_returns_reason() {
        // MINOR-7c: не на паузе → причина «не на паузе» (Queue.cs:347).
        let q = tmp_queue("not_paused");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("a");
        let res = bulk(&q, BulkOp::Unpause, std::slice::from_ref(&a.id), "", 500).expect("unpause");
        assert_eq!(res.changed, 0);
        assert_eq!(res.skipped[0].1, "не на паузе");
    }

    #[test]
    fn voice_applies_only_to_listed_ids() {
        // Gap 3.6 (#86, SelfTest.cs:421): голос пишется ТОЛЬКО в целевые задачи —
        // задача не из списка ids не тронута.
        let q = tmp_queue("voice_only");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("a");
        let b = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "B".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("b");
        let c = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "C".into(),
                false,
                "2026-12-06T10:00:00".into(),
            )
            .expect("c");
        let res = bulk(
            &q,
            BulkOp::Voice,
            &[a.id.clone(), b.id.clone()],
            "gemma",
            500,
        )
        .expect("voice");
        assert_eq!(res.changed, 2, "голос записан обеим задачам из списка");
        assert_eq!(
            q.find(&a.id).expect("a").payload["voiceId"].as_str(),
            Some("gemma")
        );
        assert_eq!(
            q.find(&b.id).expect("b").payload["voiceId"].as_str(),
            Some("gemma")
        );
        assert_eq!(
            q.find(&c.id).expect("c").payload.get("voiceId"),
            None,
            "задача не из списка не тронута"
        );
    }
}
