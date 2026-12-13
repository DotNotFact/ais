//! Команда `ask` — окно владельца для HTTP-ask-канала (политика `ToolPolicy: ask`):
//! `ask list` — висящие запросы разрешения (`GET /api/ask`), `ask resolve <id>
//! allow|deny` — решение владельца (`POST /api/ask/resolve`), `ask wait <id>
//! [--timeout-sec N]` — опрос `GET /api/ask?id=` до терминального статуса.
//!
//! Защищённые действия гейтятся на сервере (endpoints `ask_gate`): без одобрения
//! владелец видит запрос здесь (или в окне), одобряет — и клиент повторяет действие
//! с заголовком `X-Ask-Id`. CLI ничего не выполняет сам — только канал к живому
//! демону (`Client` с обязательным `Origin`, D-P7-2); демон не поднят —
//! `ensure_daemon` поднимает его (`--no-window`), как `make`/`lab ab`.
//!
//! Коды возврата: resolved/wait-approved → 0; отказ/истечение/таймаут ожидания/
//! не найден → 1 («ERROR что случилось + что сделать»); справка/битые аргументы → 2.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use studio_core::Settings;

use crate::client::{Client, ClientError, ensure_daemon};

/// Справка `ask` (стиль соседних команд: что случилось + что делать дальше).
const USAGE: &str = "\
aistudio ask list — висящие запросы разрешения (политика ask)
aistudio ask resolve <id> allow|deny — разрешить/отказать запросу из ask list
aistudio ask wait <id> [--timeout-sec N] — ждать решения владельца (exit 0 = approved)";

/// Шаг опроса статуса в `wait` (паритет follow-цикла `make --wait`: 2 с; тесты — 50 мс).
#[cfg(not(test))]
const WAIT_POLL: Duration = Duration::from_secs(2);
#[cfg(test)]
const WAIT_POLL: Duration = Duration::from_millis(50);

/// Команда `ask`: код возврата — по исходу подкоманды (см. модуль-док).
pub fn run(args: &[String], settings_path: &Path) -> u8 {
    match dispatch(args, settings_path) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("ERROR {err:#}");
            1
        }
    }
}

fn dispatch(args: &[String], settings_path: &Path) -> Result<u8> {
    let settings = Settings::load(settings_path);
    let api = Client::new(&settings);
    match args.first().map(String::as_str) {
        Some("list") => {
            ensure(&api)?;
            list(&api)
        }
        Some("resolve") => {
            ensure(&api)?;
            resolve(&api, args)
        }
        Some("wait") => {
            ensure(&api)?;
            wait(&api, &settings, args)
        }
        _ => {
            println!("{USAGE}");
            Ok(2)
        }
    }
}

/// Демон поднят или поднят сейчас; иначе — «что случилось + что сделать».
fn ensure(api: &Client) -> Result<()> {
    ensure_daemon(api)
        .map_err(|err| anyhow::anyhow!(err))
        .with_context(|| {
            "ais не поднялась в фоне — открой окно ais или запусти START.bat, затем повтори команду"
                .to_string()
        })
}

/// Ошибка связи с демоном → контекст «что случилось + что сделать».
fn client_context(err: ClientError) -> anyhow::Error {
    match err {
        ClientError::NotRunning => anyhow::anyhow!(
            "демон ais не отвечает — открой окно ais или запусти START.bat, затем повтори команду"
        ),
        other => anyhow::anyhow!(other)
            .context("не удалось поговорить с демоном — попробуй ещё раз, если демон жив"),
    }
}

/// Текстовый узел JSON (C# `JsonNode.ToString()` для скаляров): строка — как есть.
fn node_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Опция вида `--timeout-sec` (как `opt` у lab): первое вхождение, нет значения — пусто.
fn opt<'a>(args: &'a [String], key: &str) -> &'a str {
    args.iter()
        .position(|arg| arg == key)
        .and_then(|i| args.get(i + 1))
        .map_or("", String::as_str)
}

/// `ask list`: pending из `GET /api/ask` ({pending:[...]}) — по строке на запрос.
fn list(api: &Client) -> Result<u8> {
    let (status, body) = api.get_json("/api/ask").map_err(client_context)?;
    if status != 200 {
        bail!(
            "демон вернул HTTP {status}: {} — проверь, что живой демон поднят (START.bat)",
            node_text(body.get("error"))
        );
    }
    let pending = body
        .get("pending")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if pending.is_empty() {
        println!(
            "Нет ожидающих запросов разрешения — всё тихо. Новые появятся, когда клиент под политикой ToolPolicy=ask попробует защищённое действие."
        );
        return Ok(0);
    }
    println!("Ожидают решения ({}):", pending.len());
    for ask in &pending {
        let preview: String = node_text(ask.get("argsPreview")).chars().take(80).collect();
        println!(
            "  {}  {}  от {}  срок до {} мс  {preview}",
            node_text(ask.get("id")),
            node_text(ask.get("action")),
            node_text(ask.get("actor")),
            ask.get("expiresAtMs").and_then(Value::as_u64).unwrap_or(0),
        );
    }
    println!(
        "Разрешить: aistudio ask resolve <id> allow — отказать: aistudio ask resolve <id> deny"
    );
    Ok(0)
}

/// `ask resolve <id> allow|deny`: решение владельца (`POST /api/ask/resolve`).
fn resolve(api: &Client, args: &[String]) -> Result<u8> {
    let Some(id) = args.get(1).filter(|id| !id.is_empty()) else {
        println!("{USAGE}");
        println!("Не хватает id: возьми его из `aistudio ask list`.");
        return Ok(2);
    };
    let decision = args.get(2).map_or("", String::as_str);
    if !matches!(decision, "allow" | "deny") {
        println!("{USAGE}");
        println!("Решение — allow или deny: aistudio ask resolve {id} allow|deny.");
        return Ok(2);
    }
    let (status, body) = api
        .post_json(
            "/api/ask/resolve",
            &json!({ "id": id, "decision": decision }),
        )
        .map_err(client_context)?;
    match status {
        200 => {
            let st = node_text(body.get("status"));
            if decision == "allow" {
                println!(
                    "{id}: {st} — разрешено. Клиент повторит действие с заголовком X-Ask-Id: {id}."
                );
            } else {
                println!("{id}: {st} — отказано. Клиент получит отказ, действие не выполнится.");
            }
            Ok(0)
        }
        404 | 409 => {
            eprintln!(
                "ERROR {} — сверь id в `aistudio ask list` (запрос уже решён или истёк) и повтори",
                node_text(body.get("error"))
            );
            Ok(1)
        }
        other => bail!(
            "демон вернул HTTP {other}: {} — проверь, что живой демон поднят (START.bat)",
            node_text(body.get("error"))
        ),
    }
}

/// `ask wait <id> [--timeout-sec N]`: опрос до терминального статуса; exit 0 —
/// `approved` (и `consumed` — одобрение уже использовано выполненным действием),
/// иначе — 1. Без `--timeout-sec` срок — `Settings::acp_permission_timeout_sec`
/// (тот же, что у pending на сервере).
fn wait(api: &Client, settings: &Settings, args: &[String]) -> Result<u8> {
    let Some(id) = args.get(1).filter(|id| !id.is_empty()) else {
        println!("{USAGE}");
        println!("Не хватает id: возьми его из `aistudio ask list`.");
        return Ok(2);
    };
    let timeout = match opt(args, "--timeout-sec") {
        "" => Duration::from_secs(
            u64::try_from(i64::from(settings.acp_permission_timeout_sec))
                .unwrap_or(120)
                .max(1),
        ),
        raw => {
            let secs: u64 = raw.parse().with_context(|| {
                format!(
                    "--timeout-sec «{raw}» — не число: задай секунды, например --timeout-sec 30"
                )
            })?;
            Duration::from_secs(secs.max(1))
        }
    };
    let deadline = Instant::now() + timeout;
    let path = format!("/api/ask?id={}", studio_api::http::url_encode(id));
    loop {
        let (status, body) = api.get_json(&path).map_err(client_context)?;
        match status {
            200 => match body.get("status").and_then(Value::as_str).unwrap_or("") {
                "approved" | "consumed" => {
                    println!("{id}: approved — клиент может выполнить действие с X-Ask-Id: {id}");
                    return Ok(0);
                }
                "denied" => {
                    eprintln!("{id}: denied — владелец отказал, действие не выполнится");
                    return Ok(1);
                }
                "expired" => {
                    eprintln!(
                        "{id}: expired — срок вышел без ответа (fail-closed); клиент повторит запрос без заголовка"
                    );
                    return Ok(1);
                }
                "pending" => {
                    if Instant::now() >= deadline {
                        eprintln!(
                            "{id}: pending — за {} с решения нет; ответь в `aistudio ask list` или повтори wait",
                            timeout.as_secs()
                        );
                        return Ok(1);
                    }
                }
                other => bail!(
                    "демон вернул неожиданный статус ask «{other}» — проверь демона (START.bat) и повтори"
                ),
            },
            404 => {
                eprintln!(
                    "ERROR запроса {id} нет — он истёк и вычищен либо id с ошибкой; список свежих: aistudio ask list"
                );
                return Ok(1);
            }
            other => bail!(
                "демон вернул HTTP {other}: {} — проверь, что живой демон поднят (START.bat)",
                node_text(body.get("error"))
            ),
        }
        std::thread::sleep(WAIT_POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::Arc;

    use studio_api::{endpoints, http::HttpServer, read::ReadFacade};
    use studio_queue::JobQueue;

    /// Живой контур (паттерн lab-тестов): временный `AiRoot`, демон на ephemeral-порту.
    struct Env {
        settings_path: PathBuf,
        addr: std::net::SocketAddr,
        settings: Settings,
        _facade: Arc<ReadFacade>,
        _root: PathBuf,
    }

    impl Env {
        fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let root = std::env::temp_dir().join(format!(
                "studio-cli-ask-{}-{nanos}-{tag}",
                std::process::id()
            ));
            std::fs::create_dir_all(root.join("data")).expect("app");
            let settings_path = root.join("settings.json");
            // Свободный порт демона — в settings.json до открытия фасадов (гонка probe→bind
            // закрывается циклом попыток, как в lab).
            let mut bound = None;
            for _attempt in 0..10 {
                let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("порт");
                let port = probe.local_addr().expect("addr").port();
                drop(probe);
                std::fs::write(
                    &settings_path,
                    serde_json::json!({
                        "AiRoot": root.to_string_lossy().replace('\\', "/"),
                        "DaemonPort": port,
                    })
                    .to_string(),
                )
                .expect("settings");
                let settings = Settings::load(&settings_path);
                let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
                let facade = Arc::new(ReadFacade::open(settings.clone(), Arc::clone(&queue)));
                queue
                    .load(&|v: &Value| facade.restore(v))
                    .expect("queue.load");
                if let Ok(server) = HttpServer::bind(port, endpoints::router(&facade), &settings) {
                    let addr = server.local_addr();
                    server.spawn().expect("поток сервера");
                    bound = Some((settings, facade, addr));
                    break;
                }
            }
            let (settings, facade, addr) = bound.expect("демон не поднялся за 10 попыток");
            Self {
                settings_path,
                addr,
                settings,
                _facade: facade,
                _root: root,
            }
        }

        fn argv(items: &[&str]) -> Vec<String> {
            items.iter().map(|s| (*s).to_string()).collect()
        }

        /// Создать pending живым гейтом /api/run (202) и вернуть askId.
        fn create_pending(&self) -> String {
            let api = Client::at(self.addr, &self.settings);
            let (status, body) = api
                .post_json("/api/run", &json!({ "text": "задача из теста" }))
                .expect("POST /api/run");
            assert_eq!(status, 202, "гейт ask: {body}");
            let id = body["askId"].as_str().expect("askId").to_owned();
            assert_eq!(body["status"], "pending");
            id
        }

        fn status_of(&self, id: &str) -> String {
            let api = Client::at(self.addr, &self.settings);
            let path = format!("/api/ask?id={}", studio_api::http::url_encode(id));
            let (status, body) = api.get_json(&path).expect("GET /api/ask");
            assert_eq!(status, 200, "опрос: {body}");
            body["status"].as_str().expect("status").to_owned()
        }
    }

    #[test]
    fn ask_list_resolve_wait_live() {
        // Живой контур CLI: pending от гейта /api/run виден в ask list; resolve allow
        // → wait сразу approved (exit 0); повторный resolve — 409/exit 1; deny →
        // wait exit 1; wait по pending до таймаута — exit 1; неизвестный id — exit 1.
        let env = Env::new("live");
        let id = env.create_pending();

        assert_eq!(
            run(&Env::argv(&["list"]), &env.settings_path),
            0,
            "list exit"
        );
        assert_eq!(env.status_of(&id), "pending", "list не решает запрос");

        assert_eq!(
            run(&Env::argv(&["resolve", &id, "allow"]), &env.settings_path),
            0,
            "resolve allow exit"
        );
        assert_eq!(env.status_of(&id), "approved");
        assert_eq!(
            run(
                &Env::argv(&["wait", &id, "--timeout-sec", "5"]),
                &env.settings_path
            ),
            0,
            "wait approved exit 0"
        );
        // Повторное решение — 409 у сервера → exit 1, статус не перетёрт.
        assert_eq!(
            run(&Env::argv(&["resolve", &id, "deny"]), &env.settings_path),
            1,
            "повторный resolve exit 1"
        );
        assert_eq!(env.status_of(&id), "approved");

        // Deny-ветка: resolve deny → статус denied, wait — exit 1.
        let id2 = env.create_pending();
        assert_eq!(
            run(&Env::argv(&["resolve", &id2, "deny"]), &env.settings_path),
            0,
            "resolve deny exit"
        );
        assert_eq!(env.status_of(&id2), "denied");
        assert_eq!(
            run(
                &Env::argv(&["wait", &id2, "--timeout-sec", "5"]),
                &env.settings_path
            ),
            1,
            "wait denied exit 1"
        );

        // Pending без ответа за --timeout-sec → exit 1 (статус остаётся pending).
        let id3 = env.create_pending();
        assert_eq!(
            run(
                &Env::argv(&["wait", &id3, "--timeout-sec", "1"]),
                &env.settings_path
            ),
            1,
            "wait timeout exit 1"
        );
        assert_eq!(
            env.status_of(&id3),
            "pending",
            "таймаут wait запрос не решает"
        );

        // Неизвестный id — exit 1; битые аргументы — справка/exit 2.
        assert_eq!(
            run(
                &Env::argv(&["wait", "ask-неттакого", "--timeout-sec", "1"]),
                &env.settings_path
            ),
            1,
            "wait unknown exit 1"
        );
        assert_eq!(
            run(&Env::argv(&[]), &env.settings_path),
            2,
            "без подкоманды — usage"
        );
        assert_eq!(
            run(
                &Env::argv(&["resolve", &id3, "может-быть"]),
                &env.settings_path
            ),
            2,
            "плохое решение — usage"
        );
        assert_eq!(
            run(&Env::argv(&["resolve"]), &env.settings_path),
            2,
            "resolve без id — usage"
        );
    }
}
