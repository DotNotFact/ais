//! PID-файлы и защита от протухшего PID (windows-proc SKILL, crates AGENTS.md).
//! Реальные дочерние процессы; чужие процессы не трогаются — kill отклоняется.

mod common;

use std::time::Duration;

use studio_proc::ProcError;
use studio_proc::manager::ProcessManager;
use studio_proc::pidfile::{PidVerify, StopOutcome};

use common::{sleeper_spec, temp_dir, test_config, wait_dead};

#[test]
fn write_read_roundtrip_and_malformed() {
    let dir = temp_dir("pidfile-roundtrip");
    let file = dir.join("service.pid");
    // Файла нет → None (без ошибки).
    assert_eq!(studio_proc::read_pid(&file).expect("чтение"), None);
    // Запись/чтение.
    studio_proc::write_pid(&file, 4321).expect("запись");
    assert_eq!(studio_proc::read_pid(&file).expect("чтение"), Some(4321));
    // Битое содержимое — честная ошибка (не тихий None).
    std::fs::write(&file, "не-pid").expect("запись мусора");
    let err = studio_proc::read_pid(&file).expect_err("битый файл");
    assert!(
        matches!(err, ProcError::PidFileMalformed { .. }),
        "получено: {err:?}"
    );
    // Удаление: повторное удаление — no-op (успех).
    studio_proc::remove_pid(&file).expect("удаление");
    studio_proc::remove_pid(&file).expect("повторное удаление — no-op");
    assert_eq!(studio_proc::read_pid(&file).expect("чтение"), None);
}

#[test]
fn verify_matches_expected_name_and_detects_stale() {
    // Сверка PID с именем образа (QueryFullProcessImageNameW): совпало → Match;
    // не совпало (PID «протух» — имя другое) → Stale с найденным именем.
    let dir = temp_dir("pidfile-verify");
    let cfg = test_config(&dir);
    let file = dir.join("service.pid");
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    studio_proc::write_pid(&file, child.pid()).expect("запись");
    match studio_proc::verify_pid(&file, "cmd.exe").expect("сверка") {
        PidVerify::Match { pid } => assert_eq!(pid, child.pid()),
        other => panic!("ожидался Match, получено: {other:?}"),
    }
    // Протухший PID: имя процесса не «студия-сервис.exe» → Stale (kill запрещён).
    match studio_proc::verify_pid(&file, "студия-сервис.exe").expect("сверка") {
        PidVerify::Stale { pid, found } => {
            assert_eq!(pid, child.pid());
            assert_eq!(found.to_lowercase(), "cmd.exe");
        }
        other => panic!("ожидался Stale, получено: {other:?}"),
    }
    common::cleanup(&manager);
}

#[test]
fn stop_by_pidfile_refuses_stale_and_keeps_child_alive() {
    // Главное свойство защиты: PID-файл указывает на ЖИВОЙ процесс с ДРУГИМ именем —
    // останов ОТКЛОНЯЕТСЯ, процесс не тронут (чужие процессы — AGENTS.md).
    let dir = temp_dir("pidfile-refuse");
    let cfg = test_config(&dir);
    let file = dir.join("service.pid");
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    studio_proc::write_pid(&file, child.pid()).expect("запись");
    let outcome = studio_proc::stop_by_pidfile(&file, "не-тот-процесс.exe", &cfg).expect("останов");
    assert!(
        matches!(outcome, StopOutcome::Refused(PidVerify::Stale { .. })),
        "протухший PID — отказ: {outcome:?}"
    );
    assert!(
        studio_proc::sys::process_alive(child.pid()),
        "процесс ЖИВ — kill по чужому имени не выполнен"
    );
    common::cleanup(&manager);
}

#[test]
fn stop_by_pidfile_kills_matching_child() {
    // Имя совпало → taskkill /F /T + ожидание → процесс мёртв (0 сирот).
    let dir = temp_dir("pidfile-kill");
    let cfg = test_config(&dir);
    let file = dir.join("service.pid");
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    studio_proc::write_pid(&file, child.pid()).expect("запись");
    let outcome = studio_proc::stop_by_pidfile(&file, "cmd.exe", &cfg).expect("останов");
    assert!(
        matches!(outcome, StopOutcome::Killed { .. }),
        "остановлен: {outcome:?}"
    );
    assert!(
        wait_dead(child.pid(), Duration::from_secs(10)),
        "процесс мёртв"
    );
    // Штатный STOP удаляет PID-файл после успеха.
    studio_proc::remove_pid(&file).expect("удаление");
    assert_eq!(studio_proc::read_pid(&file).expect("чтение"), None);
    common::cleanup(&manager);
}

#[test]
fn verify_dead_pid_and_missing_file() {
    // PID больше не жив → Dead (останавливать нечего); файла нет → NoFile.
    let dir = temp_dir("pidfile-dead");
    let cfg = test_config(&dir);
    let file = dir.join("service.pid");
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(1)).expect("ребёнок");
    let pid = child.pid();
    common::cleanup(&manager);
    assert!(wait_dead(pid, Duration::from_secs(10)));
    studio_proc::write_pid(&file, pid).expect("запись мёртвого PID");
    match studio_proc::verify_pid(&file, "cmd.exe").expect("сверка") {
        PidVerify::Dead { pid: dead } => assert_eq!(dead, pid),
        other => panic!("ожидался Dead, получено: {other:?}"),
    }
    // Файла нет → NoFile (и verify, и stop — без ошибки).
    studio_proc::remove_pid(&file).expect("удаление");
    assert_eq!(
        studio_proc::verify_pid(&file, "cmd.exe").expect("сверка"),
        PidVerify::NoFile
    );
    assert_eq!(
        studio_proc::stop_by_pidfile(&file, "cmd.exe", &cfg).expect("останов"),
        StopOutcome::NoFile
    );
}

#[test]
fn stop_by_pidfile_malformed_is_error() {
    // Битый PID-файл — ошибка (владелец удалит файл), не паника и не «успех».
    let dir = temp_dir("pidfile-malformed");
    let cfg = test_config(&dir);
    let file = dir.join("service.pid");
    std::fs::write(&file, "мусор вместо pid").expect("запись");
    let err = studio_proc::stop_by_pidfile(&file, "cmd.exe", &cfg).expect_err("битый файл");
    assert!(
        matches!(err, ProcError::PidFileMalformed { .. }),
        "получено: {err:?}"
    );
}
