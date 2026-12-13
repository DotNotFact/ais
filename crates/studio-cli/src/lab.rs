//! Команда `lab` — песочница промптов (порт C# `Lab.cs` + `LabCommand`,
//! Program.cs:1372–1393): `list`, `ab` (A/B в очередь через демона), `promote`,
//! `rollback`. Логика файлов — фасад (`ReadFacade::lab_*`); CLI печатает и
//! отдаёт код возврата. `ab` ставит задачи HTTP-путём к живому демону
//! (`POST /api/run`, как `make`) — очередь владельца CLI не пишет сам.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use studio_api::read::{LabPromoteOutcome, LabRefusal, ReadFacade};
use studio_core::recipe::{Engine, Kind};

use crate::client::{Client, ClientError, ensure_daemon};

/// Текстовый узел JSON (C# `JsonNode.ToString()` для скаляров): строка — как есть.
fn node_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Движок как в recipes.json (C# строка; enum serde lowercase).
const fn engine_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Comfy => "comfy",
        Engine::Tts => "tts",
        Engine::Film => "film",
        Engine::Mesh => "mesh",
        Engine::None => "none",
    }
}

/// Kind как подпапка output (C# строка kind, 3d — строчными).
const fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Images => "Images",
        Kind::Videos => "Videos",
        Kind::Audio => "Audio",
        Kind::ThreeD => "3d",
        Kind::Text => "Text",
    }
}

/// Опция вида `--candidate` (C# `Opt`, Program.cs:1374): первое вхождение, нет значения — пусто.
fn opt<'a>(args: &'a [String], key: &str) -> &'a str {
    args.iter()
        .position(|arg| arg == key)
        .and_then(|i| args.get(i + 1))
        .map_or("", String::as_str)
}

/// ISO-штамп `s` (C# `DateTime.Now.ToString("s")` — единая реализация в ядре, NIT-2 6.0b).
fn now_iso() -> String {
    studio_core::timefmt::now_iso()
}

/// Случайный сид A/B (C# `Random.Shared.NextInt64(1, 1_000_000_000)`).
fn random_seed() -> i64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    i64::try_from(nanos % 999_999_999).unwrap_or(0) + 1
}

/// Команда `lab`: код возврата — паритет C# (успех 0, отказ/ошибка 1, справка 2).
pub fn run(args: &[String], settings_path: &Path) -> u8 {
    match dispatch(args, settings_path) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("ERROR {message}");
            1
        }
    }
}

fn dispatch(args: &[String], settings_path: &Path) -> Result<u8, String> {
    let sub = args.first().map_or("list", String::as_str);
    let facade = studio_api::read::open_app(settings_path);
    match sub {
        "list" => {
            list(&facade);
            Ok(0)
        }
        "promote" => promote(&facade, opt(args, "--candidate")),
        "rollback" => rollback(&facade, opt(args, "--candidate")),
        "ab" => ab(&facade, args),
        _ => {
            println!(
                "aistudio lab list — кандидаты и кейсы\naistudio lab ab --candidate <имя.vN> --case <id> — A/B в очередь + карточка «Сравнить»\naistudio lab promote --candidate <имя.vN> — закрепить после победы\naistudio lab rollback --candidate <имя.vN|цель.md> — вернуть последний бэкап"
            );
            Ok(2)
        }
    }
}

/// `lab list` (Lab.cs:89–108) — дословно построчно.
fn list(facade: &Arc<ReadFacade>) {
    println!(
        "Кандидаты промптов (app\\labs\\prompts) — A/B: aistudio lab ab --candidate <имя> --case <кейс>"
    );
    let candidates = facade.lab_candidates();
    for candidate in &candidates {
        let target = facade.lab_target_path(&candidate.target, None).map_or_else(
            || format!("app\\prompts\\{}  (цели нет!)", candidate.target),
            |path| path.display().to_string(),
        );
        println!("  {}  →  {target}", candidate.name);
    }
    if candidates.is_empty() {
        println!("  нет");
    }
    println!("\nЭталонные кейсы (app\\labs\\cases.json):");
    for case in facade.lab_cases() {
        let text = node_text(case.get("text"));
        let shown: String = text.chars().take(90).collect();
        println!(
            "  {}  [{}]  {shown}",
            node_text(case.get("id")),
            node_text(case.get("recipe"))
        );
    }
    let history = facade.lab_history_tail();
    if !history.is_empty() {
        println!("\nЗакреплено (history\\promote.log):");
        for line in &history {
            println!("  {line}");
        }
    }
}

/// Строка счёта кандидата (Lab.cs:192) — печатается до исхода.
fn tally_line(name: &str, tally: &studio_core::lab::Tally) {
    println!(
        "Сравнения «{name}»: лучше кандидата — {}, лучше текущего — {}, одинаково — {}, оба плохо — {} (карточек {})",
        tally.b, tally.a, tally.equal, tally.bad, tally.reviews
    );
}

/// `lab promote` (Lab.cs:188–232): счёт, затем исход.
fn promote(facade: &Arc<ReadFacade>, cand: &str) -> Result<u8, String> {
    match facade.lab_promote(cand)? {
        LabPromoteOutcome::Promoted {
            tally,
            candidate,
            target,
            sha256,
        } => {
            tally_line(cand, &tally);
            println!(
                "ЗАКРЕПЛЕНО: {} → {} (SHA-256 {}, прежний — в app\\labs\\backups). Строку об этом — в CHANGELOG.md, [Unreleased].",
                candidate.display(),
                target.display(),
                studio_core::lab::short_sha(&sha256)
            );
            Ok(0)
        }
        LabPromoteOutcome::Refused { tally, reason } => {
            tally_line(cand, &tally);
            match reason {
                LabRefusal::NotWinning => {
                    println!(
                        "НЕ ЗАКРЕПЛЯЮ: кандидат должен победить хотя бы в одном сравнении и выигрывать чаще, чем проигрывать."
                    );
                }
                LabRefusal::MultiProject(projects) => {
                    println!(
                        "НЕ ЗАКРЕПЛЯЮ: карточки «{cand}» из разных проектов ({}) — в чью копию писать? Нужны карточки одного проекта.",
                        projects.join(", ")
                    );
                }
                LabRefusal::Changed { was, now } => {
                    println!(
                        "НЕ ЗАКРЕПЛЯЮ: кандидат изменился после сравнения ({} → {}) — нужен новый A/B.",
                        studio_core::lab::short_sha(&was),
                        studio_core::lab::short_sha(&now)
                    );
                }
            }
            Ok(1)
        }
    }
}

/// `lab rollback` (Lab.cs:236–261).
fn rollback(facade: &Arc<ReadFacade>, cand: &str) -> Result<u8, String> {
    let (backup, target) = facade.lab_rollback(cand)?;
    let backup_name = backup
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    println!("ОТКАТ: {backup_name} → {}", target.display());
    Ok(0)
}

/// Ожидание задачи (--wait у `ab`): опрос `/api/queue` до терминального статуса.
/// Промежуточных строк C# follow (WAITING/PAUSED) здесь нет — исход тот же.
fn follow_wait(api: &Client, id: &str) -> Result<(), String> {
    loop {
        let (status, body) = api.get_json("/api/queue").map_err(|err| match err {
            ClientError::NotRunning => "окно AI Studio закрылось".to_string(),
            other => other.to_string(),
        })?;
        if status != 200 {
            return Err(format!("демон вернул HTTP {status}"));
        }
        // /api/queue отдаёт поле `rows` (read.rs queue_snapshot); раньше
        // читался `items` (поле файла queue.json) — --wait падал сразу
        // «задачу убрали из очереди» (аудит 13.12.2026).
        let items = body
            .get("rows")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let Some(item) = items
            .iter()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        else {
            return Err("задачу убрали из очереди".to_string());
        };
        match item.get("status").and_then(Value::as_str).unwrap_or("") {
            "done" => return Ok(()),
            "error" => {
                return Err(node_text(item.get("error")));
            }
            "cancelled" => return Err("CANCELLED".to_string()),
            _ => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

/// Постановка A или B через демона (`POST /api/run`, как make): id или текст ошибки.
fn post_run(api: &Client, payload: &Map<String, Value>, wait: bool) -> Result<String, String> {
    let (status, resp) = api
        .post_json("/api/run", &Value::Object(payload.clone()))
        .map_err(|err| match err {
            ClientError::NotRunning => "окно AI Studio закрылось".to_string(),
            other => other.to_string(),
        })?;
    if status == 202 {
        // Ask-гейт демона: задача НЕ встала; владелец разрешает в окне/CLI, затем lab повторяется.
        let ask_id = node_text(resp.get("askId")).if_empty("?");
        return Err(format!(
            "демон ждёт разрешения ask {ask_id}: разрешите в окне или `aistudio-rs ask resolve {ask_id} allow`, затем повторите lab"
        ));
    }
    if status == 409 {
        return Err(node_text(resp.get("error")).if_empty("задача отклонена (BuildJob)"));
    }
    if status != 200 {
        return Err(format!("демон вернул HTTP {status}"));
    }
    let id = node_text(resp.get("id"));
    if wait {
        follow_wait(api, &id)?;
    }
    Ok(id)
}

trait IfEmpty {
    fn if_empty(self, fallback: &str) -> String;
}

impl IfEmpty for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

/// `lab ab` (Lab.cs:111–164): A (текущий промпт) и B (кандидат) с одним сидом
/// в очередь демона + карточка в «Сравнить» с привязкой к SHA-256 кандидата.
#[allow(clippy::too_many_lines)]
fn ab(facade: &Arc<ReadFacade>, args: &[String]) -> Result<u8, String> {
    let settings = facade.settings();
    let cand_name = opt(args, "--candidate");
    let case_id = opt(args, "--case");
    let seed_opt: Option<i64> = opt(args, "--seed").parse().ok();
    let proj_owned = opt(args, "--proj").to_owned();
    let proj: Option<&str> = if proj_owned.is_empty() {
        None
    } else {
        Some(&proj_owned)
    };
    let brand = args.iter().any(|arg| arg == "--brand");
    let wait = args.iter().any(|arg| arg == "--wait");

    let candidates = facade.lab_candidates();
    let Some(candidate) = candidates.iter().find(|c| c.name == cand_name).cloned() else {
        return Err(format!("нет кандидата «{cand_name}» — aistudio lab list"));
    };
    if facade.lab_target_path(&candidate.target, proj).is_none() {
        return Err(format!(
            "цели «{}» нет — проверь папки промптов проектов, app\\prompts и папки плагинов",
            candidate.target
        ));
    }
    let cases = facade.lab_cases();
    let Some(case) = cases
        .iter()
        .find(|c| node_text(c.get("id")) == case_id)
        .cloned()
    else {
        return Err(format!("нет кейса «{case_id}»"));
    };
    let case_recipe = node_text(case.get("recipe"));
    let (mut recipes, mut broken) = crate::make::load_recipes_from_disk(&settings);
    studio_api::read::append_plugins(&settings, &mut recipes, &mut broken);
    let Some(recipe) = recipes.iter().find(|r| r.key == case_recipe).cloned() else {
        return Err(format!("в кейсе рецепт «{case_recipe}» — такого нет"));
    };
    if recipe.engine != Engine::Comfy {
        return Err(format!(
            "A/B по промпту — только генераторы (comfy), а «{}» — {}",
            recipe.key,
            engine_label(recipe.engine)
        ));
    }
    let seed0 = seed_opt.unwrap_or_else(random_seed);
    let digits: String = now_iso().chars().filter(char::is_ascii_digit).collect();
    let stamp = if digits.len() >= 12 {
        format!("{}-{}", &digits[4..8], &digits[8..14.min(digits.len())])
    } else {
        digits
    };
    let topic_a = format!("_lab-{}-{stamp}-a", candidate.name);
    let topic_b = format!("_lab-{}-{stamp}-b", candidate.name);
    let group = format!("Песочница / {} / {case_id}", candidate.name);
    // Картинка кейса: относительный путь — от корня labs (Lab.cs:126–132).
    let img_raw = node_text(case.get("image"));
    let image: Option<PathBuf> = if img_raw.is_empty() {
        None
    } else {
        let raw = PathBuf::from(&img_raw);
        let resolved = if raw.is_absolute() {
            raw
        } else {
            settings.data_dir().join("labs").join(raw)
        };
        if !resolved.exists() {
            return Err(format!(
                "в кейсе «{case_id}» картинка «{img_raw}» не найдена (ожидался {}) — сгенерируй fixture или поправь cases.json",
                resolved.display()
            ));
        }
        Some(resolved)
    };
    let payload = |topic: &str, prompt_file: Option<&Path>| -> Map<String, Value> {
        let aspect_text = node_text(case.get("aspect"));
        let aspect = if studio_core::SIZES
            .iter()
            .any(|(key, _, _)| *key == aspect_text)
        {
            aspect_text
        } else {
            "16:9".to_string()
        };
        let duration: i64 = node_text(case.get("duration")).parse().unwrap_or(5);
        let mut map = Map::new();
        map.insert("recipe".to_owned(), Value::String(recipe.key.clone()));
        map.insert("topic".to_owned(), Value::String(topic.to_owned()));
        map.insert(
            "text".to_owned(),
            case.get("text").cloned().unwrap_or(Value::Null),
        );
        map.insert("aspect".to_owned(), Value::String(aspect));
        map.insert("count".to_owned(), Value::from(1));
        map.insert("duration".to_owned(), Value::from(duration));
        map.insert("mode".to_owned(), Value::String("local".to_owned()));
        map.insert("seed".to_owned(), Value::from(seed0));
        map.insert("group".to_owned(), Value::String(group.clone()));
        map.insert("enqueue".to_owned(), Value::Bool(true));
        map.insert(
            "image".to_owned(),
            image.as_ref().map_or(Value::Null, |path| {
                Value::String(path.to_string_lossy().into_owned())
            }),
        );
        map.insert(
            "projectId".to_owned(),
            proj.map_or(Value::Null, |p| Value::String(p.to_owned())),
        );
        map.insert(
            "brand".to_owned(),
            if brand {
                Value::Bool(true)
            } else {
                Value::Null
            },
        );
        map.insert(
            "promptFile".to_owned(),
            prompt_file.map_or(Value::Null, |path| {
                Value::String(path.to_string_lossy().into_owned())
            }),
        );
        map
    };

    let api = Client::new(&settings);
    if ensure_daemon(&api).is_err() {
        eprintln!("ERROR AI Studio не поднялась в фоне");
        return Ok(1);
    }
    // A не встал — B не ставим: в очереди не остался бы сирота без карточки (Lab.cs:143–146).
    post_run(&api, &payload(&topic_a, None), wait)?;
    post_run(&api, &payload(&topic_b, Some(&candidate.path)), wait)?;

    let registry_text = std::fs::read_to_string(settings.data_dir().join("projects.json")).ok();
    let registry = match studio_core::projects::load_registry(
        registry_text.as_deref(),
        &studio_core::projects::seed(&settings),
    ) {
        studio_core::projects::RegistryLoad::FromFile(reg)
        | studio_core::projects::RegistryLoad::Seed(reg) => reg,
    };
    let project = studio_core::projects::resolve(&registry, proj, &topic_a);
    let out_root = studio_core::projects::output_root(&settings, Some(&project));
    let dir_of = |topic: &str| {
        PathBuf::from(&out_root)
            .join(kind_label(recipe.kind))
            .join(topic)
            .to_string_lossy()
            .into_owned()
    };
    let cand_bytes = std::fs::read(&candidate.path).map_err(|err| err.to_string())?;
    let body = json!({
        "title": format!("Песочница: {} · кейс {} · сид {}", candidate.name, case_id, seed0),
        "pairs": [{
            "a": { "label": format!("A — текущий {}", candidate.target), "path": dir_of(&topic_a) },
            "b": { "label": format!("B — кандидат {}", candidate.name), "path": dir_of(&topic_b) },
        }],
        "lab": {
            "candidate": candidate.name,
            "case": case_id,
            "seed": seed0,
            "at": now_iso(),
            "project": proj,
            "sha256": studio_core::lab::sha256_hex(&cand_bytes),
            "bytes": cand_bytes.len(),
        },
    });
    let (status, resp) = api
        .post_json("/api/reviews/create", &body)
        .map_err(|err| match err {
            ClientError::NotRunning => "окно AI Studio закрылось".to_string(),
            other => other.to_string(),
        })?;
    if status != 200 {
        return Err(format!("демон вернул HTTP {status}: {resp}"));
    }
    let rid = node_text(resp.get("id"));
    println!("ОЧЕРЕДЬ: A и B ждут ▶ (группа «{group}»), сид у обоих {seed0}");
    println!("СРАВНИТЬ: в окне AI Studio — вкладка «Сравнить», карточка {rid}");
    println!(
        "После вердикта «лучше B»: aistudio lab promote --candidate {}",
        candidate.name
    );
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use studio_api::{endpoints, http::HttpServer};
    use studio_queue::JobQueue;

    /// Живой контур `ab`: временный `AiRoot`, демон на ephemeral-порту, настоящая
    /// очередь и карточки на диске (паттерн make-тестов 7.4).
    struct Env {
        root: PathBuf,
        settings_path: PathBuf,
        _facade: Arc<ReadFacade>,
    }

    impl Env {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let root = std::env::temp_dir().join(format!(
                "studio-cli-lab-{}-{nanos}-{tag}",
                std::process::id()
            ));
            let app = root.join("data");
            std::fs::create_dir_all(app.join("prompts")).expect("prompts");
            std::fs::create_dir_all(app.join("labs").join("prompts")).expect("labs/prompts");
            std::fs::write(app.join("prompts").join("clean.md"), "старый").expect("цель");
            let candidate = app.join("labs").join("prompts").join("clean.v2.md");
            std::fs::write(&candidate, "новый кандидат").expect("кандидат");
            std::fs::write(
                app.join("recipes.json"),
                r#"[{ "key": "photo", "engine": "comfy", "kind": "Images" }]"#,
            )
            .expect("recipes");
            std::fs::write(
                app.join("labs").join("cases.json"),
                r#"[{ "id": "case1", "recipe": "photo", "text": "нормальный текст задачи" }]"#,
            )
            .expect("cases");
            // Свободный порт демона — в settings.json до открытия фасадов.
            // Probe→bind гоняется с параллельными тестами: занятый порт — следующая попытка.
            let settings_path = root.join("settings.json");
            let mut facade = None;
            for _attempt in 0..10 {
                let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("порт");
                let port = probe.local_addr().expect("addr").port();
                drop(probe);
                std::fs::write(
                    &settings_path,
                    serde_json::json!({
                        "AiRoot": root.to_string_lossy().replace('\\', "/"),
                        "DaemonPort": port,
                        // never: lab ab-тест проверяет путь A/B без A2-гейта ask
                        // (под ask демон вернёт 202 pending — отдельный контур).
                        "ToolPolicy": "never",
                    })
                    .to_string(),
                )
                .expect("settings");
                let settings = studio_core::Settings::load(&settings_path);
                let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
                // Восстановление — фасадным путём (реестр проектов + голос),
                // тем же, что демон (daemon.rs prepare); make::restore_job удалён.
                let candidate = Arc::new(ReadFacade::open(settings.clone(), Arc::clone(&queue)));
                queue
                    .load(&|v: &Value| candidate.restore(v))
                    .expect("queue.load");
                if let Ok(server) = HttpServer::bind(port, endpoints::router(&candidate), &settings)
                {
                    server.spawn().expect("поток сервера");
                    facade = Some(candidate);
                    break;
                }
            }
            let facade = facade.expect("демон не поднялся за 10 попыток");
            Self {
                root,
                settings_path,
                _facade: facade,
            }
        }

        fn app(&self) -> PathBuf {
            self.root.join("data")
        }

        fn items(&self) -> Vec<Value> {
            let text = std::fs::read_to_string(self.app().join("queue").join("queue.json"))
                .expect("queue.json");
            let v: Value = serde_json::from_str(&text).expect("json");
            v.get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        }

        fn argv(items: &[&str]) -> Vec<String> {
            items.iter().map(|s| (*s).to_string()).collect()
        }
    }

    #[test]
    fn lab_ab_errors_before_daemon() {
        let env = Env::new("errors");
        let facade = studio_api::read::open_app(&env.settings_path);
        let err = ab(
            &facade,
            &Env::argv(&["--candidate", "нет.v1", "--case", "case1"]),
        )
        .expect_err("нет кандидата");
        assert!(err.contains("нет кандидата «нет.v1»"), "{err}");
        let err = ab(
            &facade,
            &Env::argv(&["--candidate", "clean.v2", "--case", "нет-кейса"]),
        )
        .expect_err("нет кейса");
        assert!(err.contains("нет кейса «нет-кейса»"), "{err}");
        assert!(env.items().is_empty(), "отказы — до очереди");
    }

    #[test]
    fn lab_ab_queues_pair_and_creates_review() {
        let env = Env::new("happy");
        let facade = studio_api::read::open_app(&env.settings_path);
        let code = ab(
            &facade,
            &Env::argv(&["--candidate", "clean.v2", "--case", "case1", "--seed", "42"]),
        )
        .expect("ab");
        assert_eq!(code, 0);
        let items = env.items();
        assert_eq!(items.len(), 2, "A и B в очереди: {items:?}");
        for item in &items {
            assert_eq!(item["status"], "waiting", "ждёт ▶ владельца: {item}");
            assert_eq!(item["payload"]["seed"], 42, "один сид у обоих: {item}");
            assert_eq!(
                item["payload"]["group"], "Песочница / clean.v2 / case1",
                "{item}"
            );
            assert_eq!(item["payload"]["mode"], "local");
        }
        let a = items
            .iter()
            .find(|i| {
                i["payload"]["topic"]
                    .as_str()
                    .is_some_and(|t| t.ends_with("-a"))
            })
            .expect("A");
        let b = items
            .iter()
            .find(|i| {
                i["payload"]["topic"]
                    .as_str()
                    .is_some_and(|t| t.ends_with("-b"))
            })
            .expect("B");
        assert!(
            a["payload"].get("promptFile").is_none_or(Value::is_null),
            "A — текущий промпт (без promptFile): {a}"
        );
        let prompt_file = b["payload"]["promptFile"].as_str().expect("promptFile у B");
        assert!(
            prompt_file.ends_with("clean.v2.md"),
            "B — кандидат: {prompt_file}"
        );

        // Карточка «Сравнить» на диске: lab-привязка к SHA-256 кандидата.
        let reviews_dir = env.app().join("reviews");
        let mut docs: Vec<Value> = Vec::new();
        for entry in std::fs::read_dir(&reviews_dir).expect("reviews").flatten() {
            let text = std::fs::read_to_string(entry.path()).expect("карточка");
            docs.push(serde_json::from_str(&text).expect("json карточки"));
        }
        assert_eq!(docs.len(), 1, "{docs:?}");
        let doc = &docs[0];
        assert_eq!(doc["lab"]["candidate"], "clean.v2");
        assert_eq!(doc["lab"]["case"], "case1");
        assert_eq!(doc["lab"]["seed"], 42);
        let cand_bytes = std::fs::read(env.app().join("labs").join("prompts").join("clean.v2.md"))
            .expect("кандидат");
        assert_eq!(
            doc["lab"]["sha256"],
            studio_core::lab::sha256_hex(&cand_bytes),
            "вердикт привязан к содержимому кандидата"
        );
        let pair = &doc["pairs"][0];
        assert!(
            pair["a"]["path"]
                .as_str()
                .is_some_and(|p| p.ends_with("-a")),
            "путь A: {pair}"
        );
        assert!(
            pair["b"]["path"]
                .as_str()
                .is_some_and(|p| p.ends_with("-b")),
            "путь B: {pair}"
        );
    }
}
