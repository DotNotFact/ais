//! Refresher health-снимка (cli — единственный слой, которому разрешён
//! studio-proc): собирает [`HealthSnapshot`] из GPU/портов/процессов и кладёт
//! в фасад по расписанию `health_cache_sec` (Health.cs: кеш 3 с, сеть — 60 с).
//!
//! Граница: api proc не зовёт (decisions 08.12) — фасад только держит снимок;
//! наполняет cli и в демоне (`--no-window`), и в окне (`ui`). Движки только
//! детектятся (TCP/HTTP GET) — запуск/остановка вне среза (правило 4).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::{Duration, Instant};

use studio_api::ReadFacade;
use studio_api::health::{GpuHealth, HealthProcess, HealthSnapshot};
use studio_core::Settings;
use studio_proc::ProcConfig;

use crate::ps::parse_host_port;

/// Собрать снимок один раз (чистый сбор без цикла — тестируется на живом proc
/// только дымом; логика индикаторов — в studio-api `health`).
#[must_use]
pub fn collect_snapshot(
    settings: &Settings,
    cfg: &ProcConfig,
    net_ok: Option<bool>,
) -> HealthSnapshot {
    let gpu = studio_proc::gpu_summary(cfg);
    let gpu = gpu.available.then_some(GpuHealth {
        used_mb: gpu.used_mb,
        total_mb: gpu.total_mb,
        util_pct: gpu.util_pct,
        temp_c: gpu.temp_c,
        throttling: gpu.throttling,
    });
    let processes: Vec<HealthProcess> = studio_proc::studio_processes(cfg)
        .unwrap_or_default()
        .iter()
        .map(|proc| HealthProcess {
            pid: proc.pid,
            role: proc.role.as_str().to_owned(),
            what: proc.what.to_owned(),
            ram_mb: proc.ram_mb,
        })
        .collect();
    let comfy_proc_visible = processes.iter().any(|p| p.role == "ComfyUI");
    let (llm_loaded_gb, llm_loaded_names) =
        ollama_loaded(&settings.ollama_url, &settings.llm_model);
    let output_root = settings.output_root();
    let disk_name = output_root
        .components()
        .next()
        .map_or_else(String::new, |c| {
            c.as_os_str().to_string_lossy().into_owned()
        });
    HealthSnapshot {
        gpu,
        free_ram_gb: studio_proc::free_ram_gb(cfg),
        disk_free_gb: studio_proc::disk_free_gb(cfg, &output_root),
        disk_name,
        comfy_alive: tcp_reachable(&settings.comfy_url, 8188),
        comfy_proc_visible,
        ollama_alive: tcp_reachable(&settings.ollama_url, 11434),
        llm_loaded_gb,
        llm_loaded_names,
        net_ok,
        processes,
        // Тот же снимок — без второго канала: ридер api читает только
        // <AiRoot>/logs/incidents.jsonl (guard::logs_dir от ai_root настроек).
        incidents: studio_api::health::read_incidents(&settings.ai_root),
        audit_write_failures: 0,
    }
}

/// Фоновый refresher: каждые `health_cache_sec` свежий снимок в фасад;
/// интернет перепроверять раз в ~60 с (Health.cs:31). Поток демона.
pub fn spawn_refresher(facade: Arc<ReadFacade>, settings: Settings) {
    std::thread::spawn(move || {
        let cfg = ProcConfig::from_settings(&settings, &studio_proc::ProcKeys::default());
        let period =
            Duration::from_secs(u64::try_from(settings.health_cache_sec.max(1)).unwrap_or(3));
        let mut net: Option<(Instant, bool)> = None;
        loop {
            let net_ok = match net {
                Some((at, ok)) if at.elapsed() < Duration::from_secs(60) => Some(ok),
                _ => {
                    let ok = tcp_reachable("https://huggingface.co", 443);
                    net = Some((Instant::now(), ok));
                    Some(ok)
                }
            };
            let snapshot = collect_snapshot(&settings, &cfg, net_ok);
            facade.set_health_snapshot(snapshot);
            std::thread::sleep(period);
        }
    });
}

fn tcp_reachable(url: &str, default_port: u16) -> bool {
    let (host, port) = parse_host_port(url, default_port);
    let Some(addr) = format!("{host}:{port}")
        .to_socket_addrs()
        .ok()
        .and_then(|mut it| it.next())
    else {
        return false;
    };
    TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
}

/// Загруженные модели Ollama: GET `/api/ps` → (сумма `size_vram` ГБ, имена).
/// Нет ответа/парсинга — (0, только заданная модель не светится): пустой список.
fn ollama_loaded(base_url: &str, _model: &str) -> (f64, Vec<String>) {
    let Some(body) = sync_get_json(base_url, "/api/ps") else {
        return (0.0, Vec::new());
    };
    let mut total_gb = 0.0f64;
    let mut names = Vec::new();
    if let Some(models) = body.get("models").and_then(serde_json::Value::as_array) {
        for model in models {
            if let Some(size_vram) = model.get("size_vram").and_then(serde_json::Value::as_u64) {
                total_gb += f64::from(u32::try_from(size_vram).unwrap_or(u32::MAX)) / 1e9;
            }
            if let Some(name) = model.get("name").and_then(serde_json::Value::as_str) {
                names.push(name.to_owned());
            }
        }
    }
    (total_gb, names)
}

fn sync_get_json(base_url: &str, path: &str) -> Option<serde_json::Value> {
    let (host, port) = parse_host_port(base_url, 11434);
    let mut stream = TcpStream::connect((host.as_str(), port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .ok()?;
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let start = text.find('{')?;
    serde_json::from_str(&text[start..]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collect_snapshot_on_empty_root_is_honest() {
        // Временный корень без настроек: живой proc-вызов не падает, GPU может
        // быть доступен (машина с nvidia) или нет — оба пути честны.
        let dir = std::env::temp_dir().join(format!("studio-cli-health-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let settings = Settings::load(&dir.join("settings.json"));
        let cfg = ProcConfig::load(&dir.join("settings.json"));
        let snap = collect_snapshot(&settings, &cfg, None);
        // Диск временного каталога читается всегда (есть свободное место).
        assert!(snap.disk_free_gb.is_some(), "диск дал число: {snap:?}");
        assert!(
            snap.net_ok.is_none(),
            "сеть не проверялась — None, не выдумка"
        );
    }
}
