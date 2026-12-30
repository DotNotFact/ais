//! Демон студии `--no-window` (задача 7.4): HTTP-сервер studio-api поверх живого
//! [`ReadFacade`] — владелец очереди (`Arc<JobQueue>`) и фасада один, в этом процессе.
//!
//! Что заменило скелет фазы 2: вместо «минимальный HTTP-200 на любой запрос» — настоящий
//! API (7.2-ядро + эндпоинты 7.3 + `/api/free` 7.5): `/api/run` ставит задачи через
//! `BuildJob`, `/api/queue` отдаёт снимок очереди, `/api/*` вне таблицы — 405/404
//! (правило 4: тяги ▶ нет; `/api/free` — не запуск, а путь `free_pc`, см. endpoints).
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

/// Записать Seed `projects.json` на диск, если файла нет или он битый
/// (паритет `Projects.cs:41–43`). Фасад остаётся read-only (6.0b): запись —
/// на границе процесса, как загрузка очереди. Сбой записи не фатален: фасад
/// поднимет Seed в памяти, владелец увидит предупреждение в логе старта.
fn seed_projects_file(settings: &Settings) {
    let path = settings.data_dir().join("projects.json");
    let needs_seed = match std::fs::read_to_string(&path) {
        Ok(text) => studio_core::projects::parse_registry(&text).is_err(),
        Err(_) => true,
    };
    if !needs_seed {
        return;
    }
    let seed = studio_core::projects::seed(settings);
    let Ok(text) = serde_json::to_string_pretty(&seed) else {
        eprintln!("projects.json: Seed не сериализовался — реестр поднимется в памяти");
        return;
    };
    let tmp = path.with_extension("json.tmp");
    let write_result = (|| -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&tmp, &text)?;
        std::fs::rename(&tmp, &path)
    })();
    match write_result {
        Ok(()) => {
            eprintln!("projects.json: отсутствовал или битый — записан Seed (Projects.cs:41–43)");
        }
        Err(err) => {
            eprintln!("projects.json: Seed не записан ({err}) — реестр поднимется в памяти");
        }
    }
}

/// Подготовить демона: настройки → каталоги → очередь с диска → фасад.
///
/// # Errors
///
/// Непривязанный профиль (settings.json отсутствует, ROOT 26.12.2026) — отказ ДО любых
/// записей в хранилище. Недоступные каталоги и повреждённый снимок без
/// пригодной резервной копии блокируют старт.
pub fn prepare(settings_path: &Path) -> anyhow::Result<Daemon> {
    let settings = Settings::load(settings_path);
    if let Some(warning) = settings.load_warning() {
        // C# Program.cs:21: владелец должен знать о проблеме settings.json.
        eprintln!("Настройки: {warning}");
    }
    // ROOT (26.12.2026, docs/decisions.md): чистый старт — settings.json отсутствует, демон
    // отказывает ДО записей в хранилище: ни каталогов logs/runs, ни seed'а projects.json,
    // ни queue.json. Владелец указывает существующий профиль или выбирает папку в окне.
    if !settings.is_bound() {
        anyhow::bail!(
            "демон: хранилище не привязано — settings.json ({}) отсутствует; \
             укажи существующий профиль или открой окно (ais ui / ais-ui.exe): \
             до выбора папки записи в хранилище нет",
            settings_path.to_string_lossy()
        );
    }
    settings
        .ensure_dirs()
        .context("демон: не удалось создать каталоги logs/runs")?;
    seed_projects_file(&settings);
    // C#: JobQueue.Load — Program.cs:56; восстановление Job — builder BuildJob (Queue.cs:89)
    // через фасад: реестр проектов + голос (make::restore_job их не знал — аудит §2,
    // тот же путь, что open_app в studio-api). Фасад — ДО load, очередь одна (Arc).
    let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
    let facade = Arc::new(ReadFacade::open(settings.clone(), Arc::clone(&queue)));
    for entry in facade.broken_recipes() {
        eprintln!("recipes.json: {} — {}", entry.what, entry.why);
    }
    // Владелец порта и worker.lock ещё не определён. Восстановление Running → Waiting
    // допустимо в памяти, но до первой мутации нельзя перезаписывать живую очередь.
    queue
        .load_snapshot(&|payload: &Value| facade.restore(payload))
        .context("демон: не удалось прочитать queue.json")?;
    // free_pc (7.5): proc-kill колбэк в фасад — api proc не зовёт (decisions 08.12),
    // закрывает только роли ComfyUI/Озвучка (C# FreeAll; тот же отбор, что `free` CLI).
    // Образец инъекции — health-снимок (health::spawn_refresher в run()).
    {
        let cfg_path = settings_path.to_path_buf();
        facade.set_proc_kill(Arc::new(move || {
            let cfg = studio_proc::ProcConfig::load(&cfg_path);
            let mut killed = Vec::new();
            if let Ok(list) = studio_proc::studio_processes(&cfg) {
                for proc in crate::ps::free_kill_roles(&list) {
                    if studio_proc::kill_studio_process(proc.pid, &cfg).is_ok() {
                        killed.push(format!("{} (PID {})", proc.role.as_str(), proc.pid));
                    }
                }
            }
            killed
        }));
    }
    // Автоуборка при старте (Keep.AutoClean при запуске AIS) — в фоне,
    // итог виден в «Что работает» (keep/info lastClean) и логе autoclean.log.
    {
        let facade_bg = Arc::clone(&facade);
        std::thread::spawn(move || {
            let _ = facade_bg.keep_autoclean();
        });
    }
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
    // Health-снимок для /api/health+/api/services (cli — слой с proc; api нет).
    crate::health::spawn_refresher(Arc::clone(&ctx.facade), ctx.settings.clone());
    // Цикл воркера (C# QueueWorker): демон исполняет задачи запущенной очереди;
    // ▶ владельца ставит флаг start (окно/HTTP), без него шаг только для auto.
    let mut server = bind(&ctx)?;
    let _lock = PidLock::acquire(pid_path)?;
    let _worker_loop = studio_api::worker::spawn_loop(Arc::clone(&ctx.facade))?;
    println!(
        "ais демон: слушаю http://{} (PID {}), PID-лок {}",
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
        std::fs::create_dir_all(root.join("data")).expect("временный каталог");
        std::fs::write(
            root.join("settings.json"),
            serde_json::json!({ "AiRoot": root.to_string_lossy() }).to_string(),
        )
        .expect("settings.json");
        std::fs::write(
            root.join("data").join("recipes.json"),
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
        // Тест предмета — форма ответа /api/run, не ask-гейт: политика never
        // (как фикстуры make/lab), иначе демон отвечает 202 pending.
        std::fs::write(
            &settings_path,
            serde_json::json!({
                "AiRoot": root.to_string_lossy(),
                "ToolPolicy": "never"
            })
            .to_string(),
        )?;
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
    fn late_start_cannot_reset_the_owners_running_job() -> anyhow::Result<()> {
        let root = temp_root("late-owner");
        let profile = root.join("settings.json");
        // Реальный занятый порт без гонки между проверкой и повторным bind.
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
        std::fs::write(
            &profile,
            serde_json::json!({
                "AiRoot": root, "DaemonPort": listener.local_addr()?.port(), "ToolPolicy":"never"
            })
            .to_string(),
        )?;
        let first = prepare(&profile)?;
        let job = serde_json::json!({"recipe":"photo", "topic":"Урок", "text":"Friday"});
        let item = first.facade.enqueue(job.as_object().expect("payload"))?;
        first.facade.queue_arc().mark_running(&item.id)?;
        let path = first.settings.queue_file();
        let before = std::fs::read(&path)?;

        let second = prepare(&profile)?;
        assert!(bind(&second).is_err(), "порт владельца уже занят");
        assert!(
            std::fs::read(&path)? == before,
            "prepare изменил живую очередь"
        );
        let desktop = studio_api::read::open_app(&profile);
        assert_eq!(desktop.queue_snapshot().rows.len(), 1);
        assert!(
            std::fs::read(&path)? == before,
            "open_app изменил живую очередь"
        );
        Ok(())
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

    #[test]
    fn prepare_seeds_projects_file_when_missing() -> anyhow::Result<()> {
        // Паритет Projects.cs:41–43: нет projects.json — демон пишет Seed на диск.
        let root = temp_root("seed-projects");
        let settings_path = root.join("settings.json");
        let daemon = prepare(&settings_path)?;
        let path = daemon.settings.data_dir().join("projects.json");
        let text = std::fs::read_to_string(&path)?;
        let reg = studio_core::projects::parse_registry(&text)?;
        assert_eq!(reg.projects.len(), 3, "general/project/ponial");
        assert_eq!(reg.projects[0].id, "general");
        Ok(())
    }

    #[test]
    fn missing_root_blocks_bootstrap_without_creating_data() {
        let root = temp_root("lost-drive");
        let profile = root.join("settings.json");
        let missing = root.join("disconnected");
        std::fs::write(&profile, serde_json::json!({"AiRoot":missing}).to_string())
            .expect("profile");
        assert!(prepare(&profile).is_err());
        assert!(!missing.exists());
    }

    #[test]
    fn prepare_refuses_when_unbound_and_writes_nothing() {
        // ROOT (26.12.2026, docs/decisions.md): чистый старт — settings.json отсутствует,
        // демон отказывает ДО записей в хранилище: ни каталогов logs/runs, ни seed'а
        // projects.json, ни queue.json. Отрицательный тест: вернётся авто-создание при
        // загрузке — тест упадёт на непустом каталоге.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("studio-cli-74-{nanos}-unbound"));
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let settings_path = dir.join("settings.json");
        // expect_err не зовём: Daemon не Debug. let-else (clippy::manual_let_else).
        let Err(err) = prepare(&settings_path) else {
            panic!("чистый старт — демон должен отказаться до записей");
        };
        let msg = format!("{err:#}");
        assert!(
            msg.contains("хранилище не привязано"),
            "«что случилось + что сделать»: {msg}"
        );
        let entries: Vec<String> = std::fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            entries.is_empty(),
            "до выбора папки не записано ничего: {entries:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
