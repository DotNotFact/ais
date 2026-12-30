//! AIS-10 — фасад очереди под межпроцессным замком: `queue.json` пишет один владелец.
//!
//! Тесты написаны ДО кода (правило владельца «тесты до кода для логики», красный прогон —
//! в отчёте задачи AIS-10). Контракт: запись очереди под занятым замком — явная ошибка
//! [`QueueError::Locked`] (заглушка-но-op запрещена, правило `state-owner.md`);
//! после освобождения замка запись проходит.

use std::fs;
use std::path::PathBuf;

use studio_core::filelock::FileLock;
use studio_queue::JobQueue;

/// Временный каталог теста (идиома ops.rs `tmp_queue`: реальный ФС, уникальная папка).
fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "studio-queue-filelock-{}-{tag}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("временный каталог создаётся");
    d
}

/// Восстановление Job не важно для теста замка: очередь поднимается из пустого файла,
/// restore-колбэк не зовётся (файла нет — очередь пуста, C#-паритет Queue.cs:80–84).
fn no_restore(payload: &serde_json::Value) -> studio_queue::RestoreResult {
    let _ = payload;
    Err("тест замка: восстановление не требуется".to_string())
}

/// queue.json под занятым замком: `load` (который пишет нормализованное состояние —
/// Queue.cs:112) падает с явным `QueueError::Locked`; после освобождения — проходит.
#[test]
fn queue_load_under_held_lock_is_explicit_error() {
    let d = dir("queue");
    let queue_file = d.join("queue.json");
    let queue = JobQueue::default_with_file(queue_file.clone());

    // Замок на queue.json держит «другой процесс» (наш PID — живой, значит Busy).
    let lock = FileLock::acquire(&queue_file, &d.join("filelock.log"))
        .expect("замок queue.json захватывается");

    let err = queue
        .load(&no_restore)
        .expect_err("load под занятым замком обязан упасть");
    assert!(
        matches!(err, studio_queue::QueueError::Locked { .. }),
        "ожидался QueueError::Locked, получен {err:?}"
    );

    drop(lock);
    // После освобождения замка подъём очереди проходит (замок не «залип»).
    queue
        .load(&no_restore)
        .expect("после освобождения load проходит");
    assert!(queue_file.exists(), "queue.json записан после load");
    let _ = fs::remove_dir_all(&d);
}

/// Мутация очереди (`add`) под занятым замком — явный `QueueError::Locked`,
/// состояние в памяти не меняется (откат мутатора при Err save — паритет 12.12.2026).
#[test]
fn queue_add_under_held_lock_is_explicit_error() {
    let d = dir("add");
    let queue_file = d.join("queue.json");
    let queue = JobQueue::default_with_file(queue_file.clone());
    queue.load(&no_restore).expect("стартовый load");

    let lock = FileLock::acquire(&queue_file, &d.join("filelock.log"))
        .expect("замок queue.json захватывается");

    let before = queue.snapshot().len();
    let revision = queue.versioned_snapshot().0;
    // add: минимальный payload без Job (error-карточка допустима — restore не зовётся).
    let payload = serde_json::json!({ "topic": "тест замка", "kind": "image" });
    let err = queue
        .add(
            None,
            "image".to_string(),
            payload,
            String::new(),
            false,
            "тест замка".to_string(),
        )
        .expect_err("add под занятым замком обязан упасть");
    assert!(
        matches!(err, studio_queue::QueueError::Locked { .. }),
        "ожидался QueueError::Locked, получен {err:?}"
    );
    assert_eq!(
        queue.snapshot().len(),
        before,
        "отказ записи не меняет состояние очереди"
    );
    assert_eq!(queue.versioned_snapshot().0, revision);
    drop(lock);
    let _ = fs::remove_dir_all(&d);
}
