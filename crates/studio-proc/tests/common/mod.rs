//! Общие хелперы интеграционных тестов studio-proc.
//!
//! Тесты — настоящие: реальные дочерние процессы (cmd/PowerShell, собственные .bat во
//! временных каталогах), реальный Win32-API, реальный PowerShell. Движки студии
//! (ComfyUI/TTS/Blender/Ollama) НЕ запускаются — AGENTS.md.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use studio_proc::config::ProcConfig;
use studio_proc::manager::SpawnSpec;
use studio_proc::sys;

/// Временный каталог теста (уникальный по тегу; остатки прошлого прогона удаляются).
pub fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("studio-proc-it-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("временный каталог создаётся");
    d
}

/// Тестовый конфиг: числа — через settings.json (не хардкод в коде теста), таймауты
/// уменьшены, чтобы тесты были быстрыми; `PsTimeoutSec` — запас на медленный WMI.
pub fn test_config(dir: &Path) -> ProcConfig {
    let file = dir.join("settings.json");
    std::fs::write(
        &file,
        r#"{
            "PsTimeoutSec": 90,
            "WatchdogStallSec": 1,
            "WatchdogKillWaitSec": 5,
            "WatchdogPollMs": 50,
            "KillTreeWaitSec": 8,
            "PidVerifyWaitSec": 8
        }"#,
    )
    .expect("запись тестового конфига");
    ProcConfig::load(&file)
}

/// Без сети: даже loopback-ping в песочнице может завершиться сразу.
/// cmd.exe остаётся родителем для проверок PID, дерева и командной строки.
pub const SLEEP_COMMAND: &str =
    "powershell.exe -NoLogo -NoProfile -NonInteractive -Command Start-Sleep -Seconds";

pub fn sleeper_spec(secs: u32) -> SpawnSpec {
    SpawnSpec::new("cmd.exe")
        .arg("/d")
        .arg("/c")
        .args(SLEEP_COMMAND.split_ascii_whitespace())
        .arg(secs.to_string())
}

/// Ждать смерти процесса (до `timeout`); true — смерть подтверждена
/// (`OpenProcess`/`GetExitCodeProcess` — реальный Win32).
pub fn wait_dead(pid: u32, timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        if !sys::process_alive(pid) {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Очистка теста: остановить всех детей менеджера (очистка обязана пройти —
/// утверждение, а не тихий пропуск; уже мёртвые дети — успех, гонка не ошибка).
pub fn cleanup(manager: &studio_proc::ProcessManager) {
    for r in manager.kill_all() {
        assert!(
            r.ok,
            "очистка: процесс {} не остановлен ({})",
            r.pid, r.command_line
        );
    }
}
