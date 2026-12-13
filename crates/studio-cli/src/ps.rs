//! Команды `ps` и `free`/`stop` (паритет C# ``ShowProcs``/``FreeAll``, Program.cs:1163–1222).
//!
//! `ps` — таблица студийных процессов (роли studio-proc) + сводка видеопамяти;
//! интерактивного закрытия по одному в CLI нет (C# interactive — меню окна).
//! `free`/`stop` — освободить ПК: выгрузить модель Ollama и модели `ComfyUI`
//! (HTTP, ошибки глушатся — как в C#), закрыть процессы ролей ComfyUI/Озвучка.
//! Очередь проекта, dev-серверы и Ollama-сервер не трогаются (`FreeAll` так же).
//! Движки НЕ запускаются: только выгрузка/детект (правило 4 — остановка не генерация).

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

use studio_proc::{GpuSnapshot, ProcConfig, Role, StudioProcess};

/// ГБ из МБ с одним знаком — как C# `UsedMb / 1024.0:0.0`.
fn gb(mb: u64) -> String {
    format!(
        "{:.1}",
        f64::from(u32::try_from(mb).unwrap_or(u32::MAX)) / 1024.0
    )
}

/// Таблица `ps` текстом (чистая функция — тестируется без живых процессов).
#[must_use]
pub fn format_procs(list: &[StudioProcess], gpu: &GpuSnapshot) -> Vec<String> {
    let mut lines = vec![format!(
        "Процессы генерации · видеопамять {} из {} ГБ",
        gb(gpu.used_mb),
        gb(gpu.total_mb)
    )];
    lines.push("# | Кто | Что делает | PID | RAM".to_owned());
    if list.is_empty() {
        lines.push("ничего не запущено — ПК свободен".to_owned());
        return lines;
    }
    for (i, proc) in list.iter().enumerate() {
        lines.push(format!(
            "{} | {} | {} | {} | {} МБ",
            i + 1,
            proc.role.as_str(),
            proc.what,
            proc.pid,
            proc.ram_mb
        ));
    }
    lines
}

/// Роли, которые закрывает `free` (`FreeAll`: только `ComfyUI` и Озвучка).
#[must_use]
pub fn free_kill_roles(list: &[StudioProcess]) -> Vec<&StudioProcess> {
    list.iter()
        .filter(|proc| matches!(proc.role, Role::ComfyUi | Role::VoiceOver))
        .collect()
}

/// Итог `free` после закрытия (C# `FreeAll` non-quiet): «Можно играть…» + ещё работающие.
#[must_use]
pub fn format_free_summary(list: &[StudioProcess], gpu: &GpuSnapshot) -> Vec<String> {
    let mut lines = vec![format!(
        "Можно играть. Видеопамять {} ГБ (это Windows и открытые программы).",
        gb(gpu.used_mb)
    )];
    let left: Vec<&str> = list
        .iter()
        .filter(|proc| !matches!(proc.role, Role::Ollama | Role::AiStudio))
        .map(|proc| proc.role.as_str())
        .collect();
    if !left.is_empty() {
        lines.push(format!(
            "Ещё работают: {} — закрыть можно в «Что запущено».",
            left.join(", ")
        ));
    }
    lines
}

/// `ps`: инвентаризация через studio-proc, таблица в stdout. Код — SUCCESS.
pub fn run_ps(settings_path: &Path) -> anyhow::Result<()> {
    // C# Settings.cs:120-121 (в Load): каталоги logs/runs — CLI-стартап обязан (TODO 3.4).
    studio_core::Settings::load(settings_path).ensure_dirs()?;
    let cfg = ProcConfig::load(settings_path);
    let list = studio_proc::studio_processes(&cfg)?;
    let gpu = studio_proc::gpu_summary(&cfg);
    for line in format_procs(&list, &gpu) {
        println!("{line}");
    }
    Ok(())
}

/// `free`/`stop`: выгрузка моделей (HTTP к Ollama/ComfyUI; ошибки глушатся —
/// как ``UnloadAsync``/``FreeAsync`` C#) + закрытие ComfyUI/Озвучки. Всегда exit 0
/// при живом процессе (C# `return 0` безусловен после `FreeAll`).
pub fn run_free(settings_path: &Path) -> anyhow::Result<()> {
    let settings = studio_core::Settings::load(settings_path);
    // C# Settings.cs:120-121 (в Load): каталоги logs/runs — CLI-стартап обязан (TODO 3.4).
    settings.ensure_dirs()?;
    let cfg = ProcConfig::load(settings_path);
    // Модели: Ollama keep_alive=0, ComfyUI free — best-effort, молча при отказе.
    let _ = sync_post_json(
        &settings.ollama_url,
        "/api/generate",
        &serde_json::json!({ "model": settings.llm_model, "keep_alive": 0 }),
    );
    let _ = sync_post_json(
        &settings.comfy_url,
        "/free",
        &serde_json::json!({ "unload_models": true, "free_memory": true }),
    );
    let list = studio_proc::studio_processes(&cfg)?;
    for proc in free_kill_roles(&list) {
        println!("Закрываю {} (PID {})", proc.role.as_str(), proc.pid);
        let _ = studio_proc::kill_studio_process(proc.pid, &cfg);
    }
    std::thread::sleep(Duration::from_millis(1500));
    let gpu = studio_proc::gpu_summary(&cfg);
    let left = studio_proc::studio_processes(&cfg).unwrap_or_default();
    for line in format_free_summary(&left, &gpu) {
        println!("{line}");
    }
    Ok(())
}

/// Синхронный POST JSON на базовый URL вида `http://host:port` (порт по умолчанию —
/// `default_port`). Ошибки — вызывающему (здесь глушатся на уровне `let _ =`).
fn sync_post_json(base_url: &str, path: &str, body: &serde_json::Value) -> std::io::Result<()> {
    let (host, port) = parse_host_port(base_url, 0);
    let mut stream = TcpStream::connect((host.as_str(), port))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let payload = body.to_string();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    stream.write_all(request.as_bytes())?;
    let mut sink = Vec::new();
    let _ = stream.read_to_end(&mut sink);
    Ok(())
}

/// `http://host[:port][/…]` → (host, port|default).
pub(crate) fn parse_host_port(url: &str, default_port: u16) -> (String, u16) {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let authority = rest.split('/').next().unwrap_or(rest);
    match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => {
            let parsed = port.parse::<u16>().unwrap_or(default_port);
            (host.to_owned(), parsed)
        }
        _ => (authority.to_owned(), default_port),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(role: Role, pid: u32) -> StudioProcess {
        StudioProcess {
            pid,
            role,
            what: "описание",
            name: "python.exe".to_owned(),
            command_line: String::new(),
            ram_mb: 512,
            vram_mb: 0,
        }
    }

    fn gpu(used_mb: u64, total_mb: u64) -> GpuSnapshot {
        GpuSnapshot {
            used_mb,
            total_mb,
            util_pct: 0,
            temp_c: 0,
            throttling: false,
            available: total_mb > 0,
        }
    }

    #[test]
    fn format_procs_empty_is_free_pc() {
        let lines = format_procs(&[], &gpu(2048, 16384));
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("2.0 из 16.0 ГБ"), "{}", lines[0]);
        assert_eq!(lines[2], "ничего не запущено — ПК свободен");
    }

    #[test]
    fn format_procs_lists_roles() {
        let list = vec![proc(Role::ComfyUi, 4242), proc(Role::Ollama, 77)];
        let lines = format_procs(&list, &gpu(0, 0));
        assert!(
            lines[2].contains("1 | ComfyUI | описание | 4242 | 512 МБ"),
            "{}",
            lines[2]
        );
        assert!(lines[3].contains("Ollama"), "{}", lines[3]);
    }

    #[test]
    fn free_kills_only_comfy_and_voiceover() {
        let list = vec![
            proc(Role::ComfyUi, 1),
            proc(Role::VoiceOver, 2),
            proc(Role::Ollama, 3),
            proc(Role::LegacyQueue, 4),
            proc(Role::AiStudio, 5),
        ];
        let killed: Vec<u32> = free_kill_roles(&list).iter().map(|p| p.pid).collect();
        assert_eq!(
            killed,
            vec![1, 2],
            "`FreeAll` трогает только ComfyUI/Озвучку"
        );
    }

    #[test]
    fn free_summary_excludes_ollama_and_studio() {
        let list = vec![
            proc(Role::Ollama, 1),
            proc(Role::AiStudio, 2),
            proc(Role::Python, 3),
        ];
        let lines = format_free_summary(&list, &gpu(1024, 0));
        assert!(lines[0].starts_with("Можно играть."), "{}", lines[0]);
        assert!(lines[1].contains("Python"), "{}", lines[1]);
        assert!(!lines[1].contains("Ollama"), "{}", lines[1]);
    }

    #[test]
    fn parse_host_port_variants() {
        assert_eq!(
            parse_host_port("http://127.0.0.1:8188", 0),
            ("127.0.0.1".into(), 8188)
        );
        assert_eq!(
            parse_host_port("http://localhost:11434/api", 0),
            ("localhost".into(), 11434)
        );
        assert_eq!(
            parse_host_port("http://127.0.0.1", 8188),
            ("127.0.0.1".into(), 8188)
        );
        assert_eq!(
            parse_host_port("127.0.0.1:9999", 0),
            ("127.0.0.1".into(), 9999)
        );
    }
}
