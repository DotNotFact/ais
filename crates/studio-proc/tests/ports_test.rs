//! Детект портов 8188/11434/8190 через `Get-NetTCPConnection` (не netstat).
//! Реальный слушатель — `TcpListener` теста (не мок, не движок).

mod common;

use std::net::TcpListener;

use common::{temp_dir, test_config};

/// Порт студии из конфига (`ComfyUrl`) = порт нашего слушателя → детект его видит.
#[test]
fn detects_listening_port_with_owner_pid() {
    // Реальный LISTENING-сокет процесса теста: Get-NetTCPConnection обязан его найти
    // и назвать OUR pid (сверка с std::process::id()).
    let listener = TcpListener::bind("127.0.0.1:0").expect("слушатель поднимается");
    let port = listener.local_addr().expect("порт слушателя").port();
    let dir = temp_dir("ports-listen");
    let file = dir.join("settings.json");
    std::fs::write(
        &file,
        format!(r#"{{"ComfyUrl": "http://127.0.0.1:{port}", "PsTimeoutSec": 90}}"#),
    )
    .expect("запись конфига");
    let cfg = studio_proc::ProcConfig::load(&file);
    assert!(
        cfg.ports_to_detect().contains(&port),
        "порт из конфига: {:?}",
        cfg.ports_to_detect()
    );
    let found = studio_proc::detect_ports(&cfg).expect("детект портов");
    let entry = found
        .iter()
        .find(|lp| lp.port == port)
        .unwrap_or_else(|| panic!("слушающий порт {port} не найден: {found:?}"));
    assert!(
        entry.pids.contains(&std::process::id()),
        "владелец — процесс теста ({}): {:?}",
        std::process::id(),
        entry.pids
    );
    // Слушатель всё ещё жив — сессия не закрыта.
    drop(listener);
}

#[test]
fn free_port_is_not_listening() {
    // Свободный порт (заняли-отпустили) → в детекте отсутствует.
    let listener = TcpListener::bind("127.0.0.1:0").expect("слушатель");
    let port = listener.local_addr().expect("порт").port();
    drop(listener); // порт свободен
    let dir = temp_dir("ports-free");
    let cfg = test_config(&dir); // дефолтные 8188/11434/8190 + PsTimeout
    let found = studio_proc::detect_ports(&cfg).expect("детект портов");
    assert!(
        found.iter().all(|lp| lp.port != port),
        "свободный порт {port} не должен слушаться: {found:?}"
    );
}

#[test]
fn is_port_listening_helper_agrees_with_detect() {
    // Тонкая проверка согласована с полным детектом (один и тот же путь Get-NetTCPConnection).
    let listener = TcpListener::bind("127.0.0.1:0").expect("слушатель");
    let port = listener.local_addr().expect("порт").port();
    let dir = temp_dir("ports-helper");
    let file = dir.join("settings.json");
    std::fs::write(
        &file,
        format!(r#"{{"ComfyUrl": "http://127.0.0.1:{port}", "PsTimeoutSec": 90}}"#),
    )
    .expect("запись конфига");
    let cfg = studio_proc::ProcConfig::load(&file);
    assert!(
        studio_proc::is_port_listening(&cfg, port).expect("детект"),
        "слушающий порт определяется"
    );
    drop(listener);
    // После закрытия слушателя порт свободен (детект повторный — свежий вызов).
    let found = studio_proc::detect_ports(&cfg).expect("детект");
    assert!(found.iter().all(|lp| lp.port != port));
}
