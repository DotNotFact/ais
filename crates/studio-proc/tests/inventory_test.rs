//! «Диспетчер задач» студии: источник данных — `Get-CimInstance Win32_Process`
//! (паритет Procs.cs) + RAM (`K32GetProcessMemoryInfo`) + VRAM (`nvidia-smi`).
//! Реальная инвентаризация: ребёнок теста ищется по PID в живом выводе WMI.

mod common;

use std::time::Duration;

use studio_proc::manager::ProcessManager;

use common::{sleeper_spec, temp_dir, test_config};

#[test]
fn list_processes_sees_real_spawned_child() {
    // Ребёнок теста (cmd/PowerShell) виден в живом выводе Win32_Process по своему PID —
    // доказательство, что путь Get-CimInstance→CSV→ProcInfo работает на реальных данных.
    let dir = temp_dir("inventory-child");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(30)).expect("ребёнок");
    let infos = studio_proc::list_processes(&cfg).expect("инвентаризация");
    assert!(infos.len() > 10, "процессов системы много: {}", infos.len());
    let mine = infos
        .iter()
        .find(|i| i.pid == child.pid())
        .unwrap_or_else(|| panic!("ребёнок {} не найден в Win32_Process", child.pid()));
    assert_eq!(mine.name.to_lowercase(), "cmd.exe", "имя: {}", mine.name);
    assert!(
        mine.command_line.to_lowercase().contains("start-sleep"),
        "командная строка: {}",
        mine.command_line
    );
    common::cleanup(&manager);
}

#[test]
fn studio_processes_filters_by_roles_and_excludes_self() {
    // Паритет Procs.cs:26–28: нераспознанные процессы (наш cmd/PowerShell) и СВОЙ процесс
    // в список студии не попадают; список сортируется по роли.
    let dir = temp_dir("studio-list");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(30)).expect("ребёнок");
    let studio = studio_proc::studio_processes(&cfg).expect("список студии");
    assert!(
        studio.iter().all(|p| p.pid != child.pid()),
        "cmd/PowerShell — не роль студии (Procs.cs:53–71)"
    );
    assert!(
        studio.iter().all(|p| p.pid != std::process::id()),
        "свой процесс исключён (Procs.cs:28)"
    );
    // Сортировка по роли — паритет Procs.cs:36 OrderBy(Role).
    let roles: Vec<&str> = studio.iter().map(|p| p.role.as_str()).collect();
    let mut sorted = roles.clone();
    sorted.sort_unstable();
    assert_eq!(roles, sorted, "сортировка по роли: {roles:?}");
    common::cleanup(&manager);
}

#[test]
fn find_comfy_is_consistent_with_real_inventory() {
    // Паритет Procs.cs:40–51: запрос только по python.exe + «ComfyUI\main.py».
    // На машине теста ComfyUI не запущен (движки запрещены) — результат согласован:
    // либо None, либо найденный процесс РЕАЛЬНО содержит comfyui\main.py.
    let dir = temp_dir("find-comfy");
    let cfg = test_config(&dir);
    let found = studio_proc::find_comfy(&cfg).expect("поиск ComfyUI");
    if let Some(info) = &found {
        assert!(
            info.command_line
                .to_lowercase()
                .contains("comfyui\\main.py"),
            "нашёл не то: {:?}",
            info.command_line
        );
        assert_eq!(info.name.to_lowercase(), "python.exe");
    }
}

#[test]
fn kill_studio_process_stops_real_child() {
    // Паритет Procs.cs:106–109 (Kill entireProcessTree + WaitForExit): останов
    // реального ребёнка по PID через taskkill /F /T + ожидание из конфига.
    let dir = temp_dir("kill-studio");
    let cfg = test_config(&dir);
    let mut manager = ProcessManager::new(&cfg).expect("менеджер");
    let child = manager.spawn(&sleeper_spec(45)).expect("ребёнок");
    studio_proc::kill_studio_process(child.pid(), &cfg).expect("останов");
    assert!(
        common::wait_dead(child.pid(), Duration::from_secs(10)),
        "процесс мёртв после kill_studio_process"
    );
    common::cleanup(&manager);
}
