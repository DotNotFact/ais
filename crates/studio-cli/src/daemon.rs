//! Демон студии `--no-window` (задача 7.4): HTTP-сервер studio-api поверх живого
//! [`ReadFacade`] — владелец очереди (`Arc<JobQueue>`) и фасада один, в этом процессе.
//!
//! Что заменило скелет фазы 2: вместо «минимальный HTTP-200 на любой запрос» — настоящий
//! API (7.2-ядро + эндпоинты 7.3): `/api/run` ставит задачи через `BuildJob`, `/api/queue`
//! отдаёт снимок очереди, `/api/*` вне таблицы — 405/404 (правило 4: тяги ▶ нет).
//!
//! Порт — `Settings::daemon_port` (D-P7-8: числа из конфига, не константа `DAEMON_PORT`).
//! PID-лок — `harness\service.pid`: тот же файл, что пишет `START.bat` и читает `STOP.bat`
//! (контракт фазы 2), поэтому демон, поднятый из CLI, останавливается тем же `STOP.bat`.
//!
//! Персистентность (D-P7-4): `HttpServer::serve` возвращает ошибку на первой неудаче
//! accept — здесь она логируется, листенер пересоздаётся, цикл продолжается (демон живёт
//! до остановки владельца; самозакрытия C# по простою нет — parity-map:52).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Context as _;
use serde_json::Value;
use studio_api::ReadFacade;
use studio_api::endpoints;
use studio_api::http::HttpServer;
use studio_core::Settings;
use studio_queue::JobQueue;

use crate::make;

/// Пауза перед пересозданием листенера после ошибки accept (защита от busy-loop).
const ACCEPT_RETRY: Duration = Duration::from_millis(200);

/// Демон-владелец: настройки + фасад. Очередь владельца живёт внутри фасада
/// (`Arc<JobQueue>`) — второй экземпляр не создаётся (иначе два состояния `queue.json`).
pub struct Daemon {
    /// Настройки старта (порт, пути, лимиты — единый источник чисел).
    pub settings: Settings,
    /// Read-фасад: данные эндпоинтов, очередь и постановка через `BuildJob`.
    pub facade: Arc<ReadFacade>,
}

/// Подготовить демона: настройки → каталоги → очередь с диска → фасад.
///
/// # Errors
///
/// `ensure_dirs` (logs/runs) и `queue.load` (запись нормализованного `queue.json`) —
/// старт без каталогов/очереди не имеет смысла.
pub(crate) fn prepare(settings_path: &Path) -> anyhow::Result<Daemon> {
    let settings = Settings::load(settings_path);
    if let Some(warning) = settings.load_warning() {
        // C# Program.cs:21: владелец должен знать о проблеме settings.json.
        eprintln!("Настройки: {warning}");
    }
    settings
        .ensure_dirs()
        .context("демон: не удалось создать каталоги logs/runs")?;
    // C#: JobQueue.Load — Program.cs:56; восстановление Job — builder BuildJob (Queue.cs:89).
    let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
    let (recipes, broken) = make::load_recipes_from_disk(&settings);
    for entry in &broken {
        eprintln!("recipes.json: {} — {}", entry.what, entry.why);
    }
    queue
        .load(&|payload: &Value| make::restore_job(payload, &settings, &recipes))
        .context("демон: не удалось прочитать queue.json")?;
    let facade = Arc::new(ReadFacade::open(settings.clone(), queue));
    Ok(Daemon { settings, facade })
}

/// PID-лок: файл живёт, пока живёт демон (контракт `START.bat`/`STOP.bat`).
pub struct PidLock {
    path: PathBuf,
}

impl PidLock {
    /// Записать текущий PID в `path` (каталог создаётся при необходимости).
    ///
    /// # Errors
    ///
    /// Ошибка создания каталога/записи файла — демон без PID-файла не остановить
    /// `STOP.bat`, поэтому это отказ старта, а не молчаливое продолжение.
    pub fn acquire(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("PID-лок: каталог {} не создан", parent.display()))?;
            }
        }
        std::fs::write(path, std::process::id().to_string())
            .with_context(|| format!("PID-лок: {} не записан", path.display()))?;
        Ok(Self {
            path: path.to_path_buf(),
        })
    }
}

impl Drop for PidLock {
    fn drop(&mut self) {
        // Штатный выход (в т.ч. ошибка старта листенера): файл не должен пережить демон.
        // `taskkill`/Ctrl+C файл не убирает — это делает STOP.bat (контракт фазы 2).
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Путь PID-лока: `harness\service.pid` от корня репозитория (контракт `START.bat`:15,
/// `STOP.bat`:4 — оба работают от корня). Корень ищется вверх от exe: у `cargo test`
/// каталога `harness` рядом нет, поэтому запасной вариант — текущий каталог.
#[must_use]
pub fn default_pid_path() -> PathBuf {
    let mut dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    while let Some(current) = dir {
        if current.join("harness").is_dir() {
            return current.join("harness").join("service.pid");
        }
        dir = current.parent().map(Path::to_path_buf);
    }
    PathBuf::from("harness").join("service.pid")
}

/// Демон-режим `--no-window`: листенер на `Settings::daemon_port` + PID-лок + вечный
/// accept-цикл (обёртка `serve()` в retry — 7.2 отдал решение 7.4).
///
/// # Errors
///
/// Занятый порт (второй экземпляр не поднимается), ошибка PID-файла, повторный bind
/// после неустранимой ошибки accept.
pub fn run(settings_path: &Path, pid_path: &Path) -> anyhow::Result<()> {
    let ctx = prepare(settings_path)?;
    let mut server = bind(&ctx)?;
    let _lock = PidLock::acquire(pid_path)?;
    println!(
        "aistudio-rs демон: слушаю http://{} (PID {}), PID-лок {}",
        server.local_addr(),
        std::process::id(),
        pid_path.display()
    );
    loop {
        match server.serve() {
            Ok(()) => return Ok(()),
            Err(err) => {
                eprintln!("демон: ошибка приёма ({err}) — пересоздаю листенер");
                std::thread::sleep(ACCEPT_RETRY);
                server = bind(&ctx)?;
            }
        }
    }
}

/// Забиндить порт из конфига на роутере 7.3 (ошибки — actionable из [`HttpError`]).
fn bind(ctx: &Daemon) -> anyhow::Result<HttpServer> {
    HttpServer::bind(
        ctx.settings.daemon_port,
        endpoints::router(&ctx.facade),
        &ctx.settings,
    )
    .with_context(|| format!("демон: порт {} не занят", ctx.settings.daemon_port))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpStream;

    /// Временный корень студии: `settings.json` с `AiRoot`; `DaemonPort` дописывается тестом.
    fn temp_root(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!(
            "studio-cli-74-{}-{nanos}-{tag}",
            std::process::id()
        ));
        std::fs::create_dir_all(root.join("app")).expect("временный каталог");
        std::fs::write(
            root.join("settings.json"),
            serde_json::json!({ "AiRoot": root.to_string_lossy() }).to_string(),
        )
        .expect("settings.json");
        std::fs::write(
            root.join("app").join("recipes.json"),
            r#"[ { "key": "photo", "engine": "comfy", "kind": "Images" } ]"#,
        )
        .expect("recipes.json");
        root
    }

    #[test]
    fn pid_lock_writes_current_pid_and_removes_file_on_drop() {
        let root = temp_root("pid");
        let path = root.join("harness").join("service.pid");
        {
            let _lock = PidLock::acquire(&path).expect("PID-лок");
            let text = std::fs::read_to_string(&path).expect("PID-файл");
            assert_eq!(
                text,
                std::process::id().to_string(),
                "PID-файл — собственный PID демона"
            );
        }
        assert!(!path.exists(), "штатный выход убирает PID-файл");
    }

    #[test]
    fn pid_lock_overwrites_stale_pid() {
        // Протухший PID (демон был убит taskkill) не мешает старту: файл перезаписывается.
        let root = temp_root("pid-stale");
        let path = root.join("harness").join("service.pid");
        std::fs::create_dir_all(path.parent().expect("harness")).expect("каталог");
        std::fs::write(&path, "999999").expect("старый PID");
        let _lock = PidLock::acquire(&path).expect("PID-лок");
        assert_eq!(
            std::fs::read_to_string(&path).expect("PID-файл"),
            std::process::id().to_string()
        );
    }

    #[test]
    fn daemon_serves_api_and_enqueues_via_build_job() -> anyhow::Result<()> {
        // Демон собран как в проде (prepare), но на ephemeral-порту: 8191 не трогаем.
        let root = temp_root("serve");
        let settings_path = root.join("settings.json");
        let ctx = prepare(&settings_path)?;
        let probe = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        let port = probe.local_addr()?.port();
        drop(probe);
        let mut settings = ctx.settings.clone();
        settings.daemon_port = port;
        let server = HttpServer::bind(port, endpoints::router(&ctx.facade), &settings)?;
        server.spawn()?;

        let api = crate::client::Client::new(&settings);
        let (status, body) = api.get_json("/api/health")?;
        assert_eq!(status, 200, "{body}");
        assert_eq!(body["ok"], Value::Bool(true));

        // POST без Origin → 403 (D-P7-2), с Origin → 200 и задача на диске.
        let raw = raw_post(
            port,
            "/api/run",
            false,
            r#"{"recipe":"photo","topic":"Коты","text":"текст"}"#,
        )?;
        assert!(raw.starts_with("HTTP/1.1 403"), "{raw}");
        let (status, body) = api.post_json(
            "/api/run",
            &serde_json::json!({ "recipe": "photo", "topic": "Коты", "text": "текст" }),
        )?;
        assert_eq!(status, 200, "{body}");
        let id = body["id"].as_str().expect("id задачи");
        assert_eq!(id.len(), 8, "id — 8 hex (Queue.cs:30)");
        let queue_text = std::fs::read_to_string(ctx.settings.queue_file())?;
        let queue: Value = serde_json::from_str(&queue_text)?;
        let items = queue["items"].as_array().expect("items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], Value::String(id.to_string()));
        Ok(())
    }

    /// Сырой запрос (для проверки Origin-гейта без клиента, который Origin всегда шлёт).
    fn raw_post(port: u16, path: &str, origin: bool, body: &str) -> anyhow::Result<String> {
        let mut stream = TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let origin_line = if origin {
            format!("Origin: http://127.0.0.1:{port}\r\n")
        } else {
            String::new()
        };
        let request = format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{origin_line}\
             Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes())?;
        stream.flush()?;
        let mut reader = BufReader::new(stream);
        let mut head = String::new();
        reader.read_line(&mut head)?;
        Ok(head)
    }

    #[test]
    fn prepare_reads_existing_queue_from_disk() -> anyhow::Result<()> {
        // Перезапуск демона: очередь поднимается с диска (Program.cs:56), задачи не теряются.
        let root = temp_root("restore");
        let settings_path = root.join("settings.json");
        let first = prepare(&settings_path)?;
        let payload = serde_json::json!({ "recipe": "photo", "topic": "Коты", "text": "текст" });
        let item = first
            .facade
            .enqueue(payload.as_object().expect("объект"))
            .expect("постановка");
        drop(first);
        let second = prepare(&settings_path)?;
        let snapshot = second.facade.queue_snapshot();
        assert_eq!(snapshot.rows.len(), 1, "задача пережила перезапуск");
        assert_eq!(snapshot.rows[0].id, item.id);
        assert_eq!(
            snapshot.rows[0].status,
            studio_api::read::QueueStatus::Known(studio_api::read::KnownQueueStatus::Waiting)
        );
        Ok(())
    }
}
