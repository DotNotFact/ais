//! Watchdog: зависание/зацикливание → останов + отчёт (сценарий PLAN).
//! Реальные дочерние процессы (cmd/PowerShell); движки не запускаются.

mod common;

use std::time::{Duration, Instant};

use studio_proc::classify::Role;
use studio_proc::manager::ProcessManager;
use studio_proc::watchdog::{Watchdog, WatchdogReason};

use common::{sleeper_spec, temp_dir, test_config, wait_dead};

#[test]
fn stall_stops_process_and_writes_report() {
    // Зависание: прогресс молчит дольше WatchdogStallSec → poll останавливает дерево
    // (taskkill /F /T) и даёт событие; отчёт (JSON Lines) пишется в файл.
    let dir = temp_dir("stall");
    let cfg = test_config(&dir); // WatchdogStallSec=1, KillWait=5, ReportFile — зададим
    let report = dir.join("watchdog.jsonl");
    let cfg = cfg.with_watchdog_report_file(report.to_string_lossy().into_owned());
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    let mut wd = Watchdog::new(cfg);
    wd.track(child.pid(), child.command_line(), Some(Role::ComfyUi));
    // Даём прогрессу промолчать дольше порога (1 с) — но меньше жизни ребёнка (45 с).
    std::thread::sleep(Duration::from_millis(1400));
    let events = wd.poll().expect("poll без ошибок");
    assert_eq!(events.len(), 1, "ровно одно событие зависания: {events:?}");
    let ev = &events[0];
    assert_eq!(ev.pid, child.pid());
    assert_eq!(ev.reason, WatchdogReason::Stall);
    assert!(ev.killed, "дерево остановлено");
    assert_eq!(ev.role.as_deref(), Some("ComfyUI"));
    assert!(ev.stall_sec >= 1, "тишина зафиксирована: {}", ev.stall_sec);
    // Процесс мёртв — сироты не осталось.
    assert!(wait_dead(child.pid(), Duration::from_secs(10)));
    // Отчёт на диске: JSON Lines с PID и причиной.
    let text = std::fs::read_to_string(&report).expect("отчёт записан");
    assert!(
        text.contains(&format!("\"pid\":{}", child.pid())),
        "отчёт: {text}"
    );
    assert!(text.contains("stall"), "отчёт: {text}");
    common::cleanup(&manager);
}

#[test]
fn touched_process_is_not_stopped() {
    // Прогресс движется (touch) → зависания нет → poll не трогает процесс.
    let dir = temp_dir("touched");
    let cfg = test_config(&dir);
    let report = dir.join("watchdog.jsonl");
    let cfg = cfg.with_watchdog_report_file(report.to_string_lossy().into_owned());
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(30)).expect("ребёнок");
    let mut wd = Watchdog::new(cfg);
    wd.track(child.pid(), child.command_line(), None);
    // Touch после track, poll сразу — тишина < порога (1 с).
    wd.touch(child.pid());
    let events = wd.poll().expect("poll");
    assert!(
        events.is_empty(),
        "живой с прогрессом не останавливается: {events:?}"
    );
    assert!(child.is_alive(), "процесс не тронут");
    // Отчёт не создан (событий не было).
    assert!(!report.exists(), "без событий отчёт не пишется");
    wd.untrack(child.pid());
    common::cleanup(&manager);
}

#[test]
fn dead_child_is_untracked_without_event() {
    // Штатный выход ребёнка — не событие; poll отцепляет мёртвых.
    let dir = temp_dir("dead-untrack");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(1)).expect("ребёнок"); // умрёт ~за 1 с
    let mut wd = Watchdog::new(cfg);
    wd.track(child.pid(), child.command_line(), None);
    assert!(
        wait_dead(child.pid(), Duration::from_secs(10)),
        "ребёнок завершился сам"
    );
    let events = wd.poll().expect("poll");
    assert!(events.is_empty(), "штатный выход — не событие: {events:?}");
    assert!(wd.tracked().is_empty(), "мёртвый отцеплен");
}

#[test]
fn max_runtime_stops_looping_process() {
    // Зацикливание: процесс жив дольше WatchdogMaxRuntimeSec → останов + отчёт
    // (прогресс при этом «двигается» — touch каждые 200 мс, зависания нет).
    let dir = temp_dir("max-runtime");
    let file = dir.join("settings.json");
    std::fs::write(
        &file,
        r#"{"WatchdogMaxRuntimeSec": 1, "WatchdogStallSec": 60, "WatchdogKillWaitSec": 5, "PsTimeoutSec": 90}"#,
    )
    .expect("запись конфига");
    let cfg = studio_proc::ProcConfig::load(&file);
    let report = dir.join("watchdog.jsonl");
    let cfg = cfg.with_watchdog_report_file(report.to_string_lossy().into_owned());
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    let mut wd = Watchdog::new(cfg);
    wd.track(child.pid(), child.command_line(), None);
    // 1.4 с «живого» процесса с touch: зависание не сработает (порог 60 с),
    // а лимит времени (1 с) — сработает.
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(1400) {
        wd.touch(child.pid());
        std::thread::sleep(Duration::from_millis(200));
    }
    let events = wd.poll().expect("poll");
    assert_eq!(
        events.len(),
        1,
        "ровно одно событие зацикливания: {events:?}"
    );
    assert_eq!(events[0].reason, WatchdogReason::MaxRuntime);
    assert!(events[0].killed);
    assert!(
        wait_dead(child.pid(), Duration::from_secs(10)),
        "зациклившийся остановлен"
    );
    common::cleanup(&manager);
}
