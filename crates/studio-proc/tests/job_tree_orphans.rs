//! 0 сирот: Job Object добивает дерево при закрытии менеджера (штатный shutdown /
//! потеря родителя) и при `kill_all`. Дочерние процессы — реальные (cmd/PowerShell +
//! собственный .bat с внуком); движки не запускаются.
//!
//! Сценарии критериев готовности (`DoD`): `kill` и «потеря родителя» подтверждены через реальный Win32
//! (`OpenProcess`/`GetExitCodeProcess` — тот же путь, что и у `Get-Process`/`Get-CimInstance`).

mod common;

use std::path::{Path, PathBuf};

use studio_proc::ProcError;
use studio_proc::job::JobLimits;
use studio_proc::manager::{ProcessManager, SpawnSpec};

use common::{sleeper_spec, temp_dir, test_config, wait_dead};

/// .bat, порождающий внука: `start /b cmd /c …` — внук остаётся в задании
/// (`JOB_OBJECT_LIMIT_BREAKAWAY_OK` не задан → членство наследуется).
fn tree_bat(dir: &Path, secs: u32) -> PathBuf {
    let bat = dir.join("tree.bat");
    std::fs::write(
        &bat,
        format!(
            "@echo off\r\nstart \"\" /b cmd /d /c \"{sleep} {secs}\"\r\n{sleep} {secs}\r\n",
            sleep = common::SLEEP_COMMAND
        ),
    )
    .expect("запись .bat");
    bat
}

#[test]
fn manager_drop_kills_whole_tree_zero_orphans() {
    // «Потеря родителя»: закрытие менеджера закрывает дескриптор Job →
    // KILL_ON_JOB_CLOSE добивает И ребёнка, И внука (внук — потомок в том же задании).
    let dir = temp_dir("tree-drop");
    let cfg = test_config(&dir);
    let bat = tree_bat(&dir, 45);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер создаётся");
    let child = manager
        .spawn(
            &SpawnSpec::new("cmd.exe")
                .arg("/c")
                .arg(bat.to_string_lossy().as_ref()),
        )
        .expect("дочерний процесс запускается");
    let child_pid = child.pid();
    // Ждём, пока внук породится, и НАХОДИМ его через реальный Win32_Process
    // (ParentProcessId — тот же источник, что Get-CimInstance).
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let infos = studio_proc::list_processes(&cfg).expect("инвентаризация Win32_Process");
    let grandchildren: Vec<u32> = infos
        .iter()
        .filter(|i| i.parent_pid == child_pid && i.name.eq_ignore_ascii_case("cmd.exe"))
        .map(|i| i.pid)
        .collect();
    assert!(
        !grandchildren.is_empty(),
        "внук должен быть виден в Win32_Process (ParentProcessId={child_pid})"
    );
    // Потеря родителя: менеджер выходит из области видимости — дескриптор Job
    // закрывается — дерево добивается.
    drop(manager);
    for pid in std::iter::once(child_pid).chain(grandchildren.iter().copied()) {
        assert!(
            wait_dead(pid, std::time::Duration::from_secs(15)),
            "сирота: процесс {pid} жив после закрытия Job Object"
        );
    }
}

#[test]
fn kill_all_terminates_children_zero_orphans() {
    // «kill»: kill_all → taskkill /F /T по каждому ребёнку; дерево мертво.
    let dir = temp_dir("kill-all");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер создаётся");
    let c1 = manager.spawn(&sleeper_spec(45)).expect("ребёнок 1");
    let c2 = manager.spawn(&sleeper_spec(45)).expect("ребёнок 2");
    assert!(c1.is_alive() && c2.is_alive());
    let results = manager.kill_all();
    assert_eq!(results.len(), 2);
    assert!(
        results.iter().all(|r| r.ok),
        "частичный сбой не скрыт: {results:?}"
    );
    assert!(wait_dead(c1.pid(), std::time::Duration::from_secs(10)));
    assert!(wait_dead(c2.pid(), std::time::Duration::from_secs(10)));
    // Менеджер закрывается — Job закрывается; сирот не осталось (проверено выше).
}

#[test]
fn dropping_child_handle_does_not_kill_but_manager_drop_does() {
    // Дескриптор процесса (ManagedChild) ≠ останов: закрытие ManagedChild освобождает
    // дескриптор, но процесс жив (его держит Job). Убивает только закрытие менеджера.
    let dir = temp_dir("handle-semantics");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер создаётся");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    let pid = child.pid();
    drop(child); // дескриптор процесса закрыт — процесс НЕ остановлен
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(
        studio_proc::sys::process_alive(pid),
        "процесс должен жить без дескриптора (его держит Job Object)"
    );
    drop(manager);
    assert!(wait_dead(pid, std::time::Duration::from_secs(10)));
}

/// Проверка сирот инструментами `DoD` — `Get-Process` и `Get-CimInstance` (до/после):
/// дерево живо до закрытия менеджера и мертво после (те же команды, что у STOP.bat).
#[test]
fn orphan_check_via_get_process_and_cim() {
    let dir = temp_dir("orphan-dod");
    let cfg = test_config(&dir);
    let bat = tree_bat(&dir, 45);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager
        .spawn(
            &SpawnSpec::new("cmd.exe")
                .arg("/c")
                .arg(bat.to_string_lossy().as_ref()),
        )
        .expect("ребёнок");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    let infos = studio_proc::list_processes(&cfg).expect("инвентаризация");
    let grandchildren: Vec<u32> = infos
        .iter()
        .filter(|i| i.parent_pid == child.pid() && i.name.eq_ignore_ascii_case("cmd.exe"))
        .map(|i| i.pid)
        .collect();
    assert!(!grandchildren.is_empty(), "внук найден через Win32_Process");
    let pids: Vec<u32> = std::iter::once(child.pid())
        .chain(grandchildren.iter().copied())
        .collect();
    // ДО: Get-Process и Get-CimInstance видят дерево живым.
    for pid in &pids {
        assert!(
            ps_sees_pid(&cfg, *pid),
            "Get-Process до: процесс {pid} должен быть жив"
        );
        assert!(
            cim_sees_pid(&cfg, *pid),
            "Get-CimInstance до: процесс {pid} должен быть жив"
        );
    }
    // Потеря родителя: закрытие менеджера → KILL_ON_JOB_CLOSE.
    drop(manager);
    assert!(wait_dead(child.pid(), std::time::Duration::from_secs(15)));
    for pid in &pids {
        assert!(
            wait_dead(*pid, std::time::Duration::from_secs(15)),
            "сирота {pid}"
        );
    }
    // Дескриптор ребёнка закрываем: процесс, вышедший, но с открытым дескриптором,
    // может ещё попадать в enumeration (zombie) — Get-Process/CIM ещё бы его видели.
    drop(child);
    std::thread::sleep(std::time::Duration::from_millis(300));
    // ПОСЛЕ: ни Get-Process, ни Get-CimInstance процессов не видят — сирот 0.
    for pid in &pids {
        assert!(
            !ps_sees_pid(&cfg, *pid),
            "Get-Process после: сирота {pid} видна"
        );
        assert!(
            !cim_sees_pid(&cfg, *pid),
            "Get-CimInstance после: сирота {pid} видна"
        );
    }
}

/// `Get-Process -Id <pid>`: true — процесс виден (жив). PowerShell — реальный вызов.
fn ps_sees_pid(cfg: &studio_proc::ProcConfig, pid: u32) -> bool {
    let script = format!(
        "Get-Process -Id {pid} -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Id"
    );
    let args = studio_proc::tools::ps_args(&script);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    studio_proc::tools::run_tool(
        &cfg.powershell_exe,
        &refs,
        std::time::Duration::from_secs(60),
    )
    .is_ok_and(|out| !out.stdout.trim().is_empty())
}

/// `Get-CimInstance Win32_Process -Filter "ProcessId=<pid>"`: true — процесс виден.
fn cim_sees_pid(cfg: &studio_proc::ProcConfig, pid: u32) -> bool {
    let script = format!(
        "Get-CimInstance Win32_Process -Filter 'ProcessId={pid}' | Select-Object -ExpandProperty ProcessId"
    );
    let args = studio_proc::tools::ps_args(&script);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    studio_proc::tools::run_tool(
        &cfg.powershell_exe,
        &refs,
        std::time::Duration::from_secs(60),
    )
    .is_ok_and(|out| !out.stdout.trim().is_empty())
}

#[test]
fn spawn_bogus_program_is_error_not_panic() {
    // Реальная ошибка CreateProcessW (файла нет) — ошибка, не паника (либ-код).
    let dir = temp_dir("spawn-error");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер создаётся");
    let err = manager
        .spawn(&SpawnSpec::new("такого-программы-нет-студия.exe"))
        .expect_err("такой программы нет");
    assert!(matches!(err, ProcError::Spawn { .. }), "получено: {err:?}");
    // Пустая программа — тоже ошибка (без паники).
    let err = manager
        .spawn(&SpawnSpec::new("   "))
        .expect_err("пустая программа");
    assert!(matches!(err, ProcError::Spawn { .. }), "получено: {err:?}");
}

#[test]
fn resource_limits_from_config_are_visible_in_job() {
    // Лимиты ресурсов — из конфига (settings.json) → QueryInformationJobObject.
    let dir = temp_dir("limits");
    let file = dir.join("settings.json");
    std::fs::write(
        &file,
        r#"{"JobProcessMemoryLimitMb": 512, "JobMemoryLimitMb": 2048, "JobActiveProcessLimit": 4}"#,
    )
    .expect("запись конфига");
    let cfg = studio_proc::ProcConfig::load(&file);
    assert_eq!(
        cfg.job_limits,
        JobLimits {
            process_memory_limit_mb: 512,
            job_memory_limit_mb: 2048,
            active_process_limit: 4,
        }
    );
    let manager = ProcessManager::new(&cfg).expect("менеджер создаётся");
    let status = manager.job().query().expect("запрос Job");
    assert!(status.kill_on_close, "KILL_ON_JOB_CLOSE — всегда");
    assert_eq!(status.process_memory_limit_bytes, 512 * 1024 * 1024);
    assert_eq!(status.job_memory_limit_bytes, 2048 * 1024 * 1024);
    assert_eq!(status.active_process_limit, 4);
}

#[test]
fn spawned_child_runs_after_assign_and_is_tracked() {
    // CREATE_SUSPENDED → привязка → ResumeThread: ребёнок работает (жив), менеджер
    // его помнит (children), Job видит привязку (accounting).
    let dir = temp_dir("spawn-tracked");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер создаётся");
    let child = manager.spawn(&sleeper_spec(30)).expect("ребёнок");
    assert!(child.is_alive(), "ребёнок жив после ResumeThread");
    assert_eq!(manager.children().len(), 1);
    assert_eq!(manager.children()[0].pid, child.pid());
    assert!(
        child.command_line().contains("Start-Sleep"),
        "командная строка: {}",
        child.command_line()
    );
    let status = manager.job().query().expect("запрос Job");
    assert!(
        status.total_processes >= 1,
        "Job видит привязку: {status:?}"
    );
    assert!(status.active_processes >= 1, "Job видит живого: {status:?}");
    common::cleanup(&manager);
}
