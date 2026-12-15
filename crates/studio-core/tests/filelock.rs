//! AIS-10 — тесты файлового замка записи `queue.json`/`settings.json` (plans/08 шаг 1).
//!
//! Правило владельца (13.12, `ses_d94990e50ffe`): «Тесты до кода для логики» — этот файл
//! написан ДО модуля `studio_core::filelock` (красный прогон зафиксирован в отчёте задачи).
//! Контракты AIS-10 (правило `personal-wiki rules\state-owner.md`: один владелец состояния,
//! замок, запрет заглушки-но-op):
//! (а) два параллельных захвата — второй падает с явной ошибкой (Busy + PID держателя);
//! (б) lock-файл от мёртвого PID пересоздаётся — с записью в журнал;
//! (в) запись под замком атомарна (write-temp + rename) — при сбое цель не портится.
//! Плюс фасад: `Settings::save` под занятым замком — явный `SettingsError::Locked`.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use studio_core::Settings;
use studio_core::filelock::{FileLock, LockError, write_locked};

/// Временный каталог теста (идиома реального ФС: settings.rs `dir(tag)`).
fn dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("studio-core-filelock-{}-{tag}", std::process::id()));
    // Остатки прошлого упавшего прогона не должны влиять на тест.
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("временный каталог создаётся");
    d
}

/// PID заведомо мёртвого процесса: настоящий потомок, уже завершившийся.
/// (tasklist его не найдёт — живой PID так не получить.)
fn dead_pid() -> u32 {
    let mut child = Command::new("cmd")
        .args(["/C", "exit 0"])
        .spawn()
        .expect("cmd спавнится");
    let pid = child.id();
    child.wait().expect("cmd завершается");
    pid
}

/// (а) Повторный захват занятого замка — явная ошибка Busy с PID держателя, не тихий no-op.
/// Два параллельных захвата (последовательный и в потоке) + освобождение возвращает замок.
#[test]
fn second_acquire_fails_explicitly() {
    let d = dir("busy");
    let target = d.join("queue.json");
    let journal = d.join("filelock.log");

    let held = FileLock::acquire(&target, &journal).expect("первый захват свободен");
    assert_eq!(held.target(), target.as_path());
    assert_eq!(held.lock_path(), d.join("queue.json.lock").as_path());

    // Последовательный второй захват того же процесса — Busy (замок удерживается нами).
    let err = FileLock::acquire(&target, &journal).expect_err("второй захват обязан упасть");
    match err {
        LockError::Busy {
            path,
            holder_pid,
            since,
        } => {
            assert_eq!(path, target.to_string_lossy());
            assert_eq!(holder_pid, std::process::id());
            assert!(!since.is_empty(), "время захвата есть в lock-файле");
        }
        LockError::Io { path, reason } => {
            panic!("ожидался Busy, получен IO: {path}: {reason}");
        }
    }

    // Параллельный захват (второй поток), пока замок удерживается, — тоже Busy.
    let t_target = target.clone();
    let t_journal = journal.clone();
    let handle = std::thread::spawn(move || FileLock::acquire(&t_target, &t_journal));
    let err = handle
        .join()
        .expect("поток завершается")
        .expect_err("параллельный захват обязан упасть");
    assert!(
        matches!(err, LockError::Busy { .. }),
        "ожидался Busy, получен {err:?}"
    );

    // После освобождения (Drop) замок снова захватывается — замок не «залип».
    drop(held);
    let again = FileLock::acquire(&target, &journal).expect("после освобождения замок свободен");
    drop(again);
    let _ = fs::remove_dir_all(&d);
}

/// (б) Lock-файл от мёртвого PID (владелец упал) — пересоздание с записью в журнал.
#[test]
fn stale_lock_from_dead_pid_is_recreated_with_journal() {
    let d = dir("stale");
    let target = d.join("settings.json");
    let journal = d.join("filelock.log");
    let lock_path = d.join("settings.json.lock");
    let pid = dead_pid();

    // Протухший замок: держатель мёртв (процесс упал/его сняли по таймауту).
    fs::write(&lock_path, format!("{pid}\n2026-12-14T23:00:00Z\n")).expect("lock-файл пишется");

    let lock = FileLock::acquire(&target, &journal).expect("протухший замок пересоздаётся");
    assert_eq!(lock.lock_path(), lock_path);

    // Владелец lock-файла теперь мы (PID живого процесса-владельца замка).
    let text = fs::read_to_string(&lock_path).expect("lock-файл читается");
    assert_eq!(
        text.lines().next().unwrap_or("").trim(),
        std::process::id().to_string(),
        "lock-файл принадлежит новому владельцу"
    );

    // Журнал: запись о пересоздании с PID мёртвого держателя (append-only аудит).
    let log = fs::read_to_string(&journal).expect("журнал пишется");
    assert!(
        log.contains(&pid.to_string()),
        "журнал фиксирует мёртвый PID: {log}"
    );
    assert!(
        log.contains("пересоздан"),
        "журнал фиксирует пересоздание: {log}"
    );

    drop(lock);
    let _ = fs::remove_dir_all(&d);
}

/// (б, доп.) Битый lock-файл (PID не разобрать) — пересоздание с записью в журнал.
#[test]
fn garbage_lock_is_recreated_with_journal() {
    let d = dir("garbage");
    let target = d.join("queue.json");
    let journal = d.join("filelock.log");
    let lock_path = d.join("queue.json.lock");

    fs::write(&lock_path, "это не lock-файл\n").expect("lock-файл пишется");

    assert!(
        FileLock::acquire(&target, &journal).is_ok(),
        "битый lock пересоздаётся"
    );
    let log = fs::read_to_string(&journal).expect("журнал пишется");
    assert!(
        log.contains("неразборчив"),
        "журнал фиксирует битый lock: {log}"
    );
    let _ = fs::remove_dir_all(&d);
}

/// (в) Запись под замком атомарна: write-temp + rename; без .tmp-остатков;
/// при занятом замке цель НЕ портится (старое содержимое цело).
#[test]
fn write_under_lock_is_atomic_tmp_rename() {
    let d = dir("atomic");
    let target = d.join("queue.json");
    let journal = d.join("filelock.log");

    write_locked(&target, &journal, "first").expect("первая запись");
    assert_eq!(fs::read_to_string(&target).expect("читается"), "first");

    // Перезапись: цель содержит НОВЫЙ текст ЦЕЛИКОМ; временных файлов не осталось.
    let big = "полное содержимое ".repeat(200);
    write_locked(&target, &journal, &big).expect("вторая запись");
    assert_eq!(
        fs::read_to_string(&target).expect("читается"),
        big,
        "rename дал цели новый текст целиком"
    );
    let tmps: Vec<String> = fs::read_dir(&d)
        .expect("каталог читается")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
        })
        .collect();
    assert!(tmps.is_empty(), ".tmp-остатков нет: {tmps:?}");

    // Сбой записи (замок занят) — цель не тронута: читатель видит старый файл, не обрезок.
    let held = FileLock::acquire(&target, &journal).expect("замок захватывается");
    let err = write_locked(&target, &journal, "порча")
        .expect_err("запись под занятым замком обязана упасть");
    assert!(
        matches!(err, LockError::Busy { .. }),
        "ожидался Busy: {err:?}"
    );
    assert_eq!(
        fs::read_to_string(&target).expect("читается"),
        big,
        "цель осталась целой при отказе записи"
    );
    drop(held);
    let _ = fs::remove_dir_all(&d);
}

/// Фасад settings: `Settings::save` под занятым замком — явный `SettingsError::Locked`
/// (заглушка-но-op запрещена); после освобождения запись проходит.
#[test]
fn settings_save_under_held_lock_is_explicit_error() {
    let d = dir("settings");
    let settings_path = d.join("settings.json");
    let settings = Settings::load(&settings_path);
    // load() мог сам дописать файл (устаревший) — замок к этому моменту свободен.

    let lock = FileLock::acquire(&settings_path, &d.join("filelock.log"))
        .expect("замок settings.json захватывается");

    let err = settings
        .save()
        .expect_err("save под занятым замком обязан упасть");
    assert!(
        matches!(err, studio_core::SettingsError::Locked { .. }),
        "ожидался SettingsError::Locked, получен {err:?}"
    );

    drop(lock);
    settings.save().expect("после освобождения запись проходит");
    assert!(settings_path.exists(), "settings.json записан");
    let _ = fs::remove_dir_all(&d);
}
