//! `make` — постановка задачи в очередь окна (C# `Cli`, Program.cs:1319–1372;
//! `RemoteMake`, Program.cs:1412–1452; parity-map:59–63). Задача 3.7 — вертикальный
//! срез (`order_of_work` п.3).
//!
//! C# `make`: разбор аргументов → payload → HTTP POST `api/run` в сервер окна
//! (Program.cs:1414–1416); сервер делает `Enqueue` = `BuildJob` + `JobQueue.Add`
//! (Program.cs:186–197). Сама CLI ничего не генерирует (правило 4 CLAUDE.md: агент
//! лишь ставит в очередь, ▶ запускает только владелец — parity-map:53).
//!
//! Задача 7.4: постановка идёт HTTP-путём к живому демону — `POST /api/run`
//! (паритет C# `RemoteMake`, Program.cs:1414–1416; parity-map:59–63). `BuildJob` и
//! очередь — НА СЕРВЕРЕ (Program.cs:186–197): CLI больше не пишет `queue.json` сам
//! (снята interim-гонка known-bugs «Load + Add»), проверки песочницы/лицензий
//! остаются в `BuildJob` и здесь НЕ дублируются. Демон не поднят — CLI поднимает
//! его (`--no-window`) и ждёт `/api/health` (Mcp.cs:321–328).
//!
//! `--wait`: follow-цикл опроса `/api/queue` с сообщениями партнёра C#
//! (parity-map:60: «WAITING …», «PAUSED …», «FILE путь», «ERROR окно AI Studio
//! закрылось», «ERROR задачу убрали из очереди»). Полноценный STAGE/PROGRESS
//! (Program.cs:1409) требует воркера очереди — открытый вопрос G8 (план фазы 7).
//! `ps` (`ShowProcs`, Program.cs:1166) — отдельная задача (studio-proc, parity-map:115).
//!
//! Коды возврата (parity-map:59): справка/нет рецепта → 2, ошибка/отказ → 1 («ERROR …»),
//! успех → 0 («QUEUED …»); 130 («CANCELLED», Ctrl+C) — отложен: обработчика сигналов
//! в std нет, вводить зависимость ради него 7.4 не стал (отчёт 7.4).

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde_json::{Map, Value};

use studio_core::load::{BrokenEntry, load_recipes};
use studio_core::recipe::{Engine, Recipe, resolve_recipe_path};
use studio_core::sandbox::{FsFacts, Project, Sandbox, full_path};
use studio_core::{BuildContext, BuildError, BuildRequest, FileTexts, Settings, build_job};
use studio_queue::RestoreResult;

use crate::client::{Client, ClientError, ensure_daemon};

/// Строчный лимит глубины ссылок (симлинк/junction): структурная защита от циклов,
/// не число студии (AGENTS.md «числа из конфига» — про порты/таймауты/пороги).
const MAX_LINK_DEPTH: usize = 32;

/// Шаг опроса `/api/queue` в follow-цикле `--wait` — паритет C# Program.cs:1431 (2 с).
/// В тестах — 50 мс: иначе тест follow-цикла ждёт секундами.
#[cfg(not(test))]
const FOLLOW_POLL: Duration = Duration::from_secs(2);
#[cfg(test)]
const FOLLOW_POLL: Duration = Duration::from_millis(50);

/// Справка `make` — дословно C# (Program.cs:1325–1327). «aistudio» — имя программы
/// из C# (дословный паритет сообщений; Rust-бинарь — `aistudio-rs`).
const USAGE_LINES: [&str; 3] = [
    "aistudio make <рецепт> --topic Тема --text \"идея\" [--raw] [--brand] [--proj проект] [--aspect 16:9] [--count N] [--duration S] [--image путь] [--takes N] [--voice-id голос] [--enqueue] [--group Г]",
    "aistudio make lesson --topic Ponial --name Раздел/Урок --text-file doc.md [--extra-file исследование.md] [--takes 2] [--group \"Ponial / Раздел\"] [--wait]",
    "aistudio make 3d --topic Тема (--text \"предмет\" | --image картинка.png) [--detail low|mid|high] [--size-cm 25] [--raw] [--seed N] [--wait]",
];

/// Результат `make`: код возврата + строки stdout/stderr (печатает `main`;
/// тесты проверяют строки, не перехватывая консоль).
#[derive(Debug, Default)]
pub struct MakeOutcome {
    /// Код возврата: 0 — «QUEUED …», 1 — «ERROR …», 2 — справка (parity-map:59).
    pub exit: i32,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
}

/// Факты ФС на реальном диске (C#: `File.Exists`; `File.ResolveLinkTarget(full, true)`
/// — Program.cs:218–219; parity-map:62).
struct DiskFacts;

impl FsFacts for DiskFacts {
    fn exists(&self, path: &Path) -> bool {
        // C# File.Exists: false при любой ошибке (нет файла, нет доступа) — так же и здесь.
        path.exists()
    }

    fn resolve_link_target(&self, path: &Path) -> Option<PathBuf> {
        // C#: конечная цель ссылки (симлинк/junction — реперс-точка); нет файла или не
        // ссылка → None («проверяем как есть», Program.cs:219 catch).
        let mut cur = path.to_path_buf();
        for _ in 0..MAX_LINK_DEPTH {
            let Ok(target) = std::fs::read_link(&cur) else {
                // Не реперс-точка (или нет доступа) — C# catch → «проверяем как есть».
                return None;
            };
            cur = if target.is_absolute() {
                target
            } else {
                cur.parent().unwrap_or_else(|| Path::new(".")).join(target)
            };
        }
        // Циклическая цепочка — конечной цели нет (C# ResolveLinkTarget бросил бы;
        // здесь — «как есть»: безопасный отказ от подмены пути).
        None
    }
}

/// Текст входного файла (C#: `File.ReadAllText`, Program.cs:253/269) — реальный диск.
struct DiskTexts;

impl FileTexts for DiskTexts {
    fn read_text(&self, path: &Path) -> Result<String, BuildError> {
        Ok(std::fs::read_to_string(path)?)
    }
}

/// `make` из `main`: `args` — аргументы ПОСЛЕ слова `make` (C# `Cli(args[1..])`,
/// Program.cs:60); `settings_path` — путь settings.json (C# Settings.cs:89–91).
///
/// Порядок — как в C#: `Settings.Load` (+`LoadWarning`, Program.cs:21) → recipes.json
/// (+`Broken`, Program.cs:23; Recipes.cs:79: `AppDir\recipes.json`) → разбор аргументов
/// → payload → `POST /api/run` живому демону (Program.cs:1414–1416). Ошибки
/// разбора/постановки → «ERROR …» + exit 1 (Program.cs:1371).
pub fn run(args: &[String], settings_path: &Path) -> MakeOutcome {
    run_with(args, settings_path, true)
}

/// То же, но с явным флагом автозапуска демона: тесты поднимают демон сами (иначе
/// `ensure_daemon` породил бы тестовый бинарь с `--no-window`).
pub fn run_with(args: &[String], settings_path: &Path, autostart: bool) -> MakeOutcome {
    let s = Settings::load(settings_path);
    let mut out = MakeOutcome::default();
    if let Some(w) = s.load_warning() {
        // C# Program.cs:21: «Настройки: …» — владелец должен знать.
        out.stderr.push(format!("Настройки: {w}"));
    }
    // C# Settings.cs:120–121 (в Load): каталоги logs/runs; studio-core вынес в ensure_dirs
    // (отклонение 3.4 — вызывать при старте CLI, TODO 3.4).
    if let Err(err) = s.ensure_dirs() {
        out.exit = 1;
        out.stderr.push(format!("ERROR {err}"));
        return out;
    }
    // C# Program.cs:23: битый рецепт не роняет старт — владелец получает предупреждение.
    let (recipes, broken) = load_recipes_from_disk(&s);
    for b in &broken {
        out.stderr
            .push(format!("recipes.json: {} — {}", b.what, b.why));
    }

    // C# Program.cs:1323–1330: справка (exit 2) — до try-блока.
    if args.is_empty() || args[0].starts_with("--") || !recipes.iter().any(|r| r.key == args[0]) {
        return usage_outcome(&recipes);
    }
    // C# Program.cs:1331–1371: try/catch — ошибка → «ERROR …» + exit 1. Вывод
    // накапливается в `out` по ходу (C# печатает сразу): строки, напечатанные ДО
    // ошибки follow-цикла («QUEUED», «WAITING»), не теряются при exit 1.
    match enqueue(args, &s, &recipes, autostart, &mut out) {
        Ok(()) => out,
        Err(err) => {
            out.exit = 1;
            // C# Program.cs:1371: «ERROR » + (ex.ToString() при --debug, иначе ex.Message).
            // Stack-trace .NET невоспроизводим — при --debug печатаем цепочку anyhow.
            let msg = if flag(args, "--debug") {
                format!("{err:?}")
            } else {
                format!("{err}")
            };
            out.stderr.push(format!("ERROR {msg}"));
            out
        }
    }
}

/// Справка `make` (C# Program.cs:1325–1328): 3 строки справки + список рецептов.
fn usage_outcome(recipes: &[Recipe]) -> MakeOutcome {
    let mut out = MakeOutcome {
        exit: 2,
        ..Default::default()
    };
    out.stdout
        .extend(USAGE_LINES.iter().map(|line| (*line).to_string()));
    let keys: Vec<&str> = recipes.iter().map(|r| r.key.as_str()).collect();
    out.stdout.push(format!("Рецепты: {}", keys.join(", ")));
    out
}

/// Рецепты с диска (`AppDir\recipes.json`, Recipes.cs:79–83): ошибка чтения →
/// broken-запись (старт не роняет). Общий код CLI `make` и демона (7.4): оба читают
/// один файл с одинаковым BOM-обходом (ревью 3.7 MINOR-3).
#[must_use]
pub(crate) fn load_recipes_from_disk(s: &Settings) -> (Vec<Recipe>, Vec<BrokenEntry>) {
    let path = s.app_dir().join("recipes.json");
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            // C# File.ReadAllText (Recipes.cs:82) снимает BOM через StreamReader;
            // std::fs::read_to_string — нет, снимаем вручную для паритета.
            let loaded = load_recipes(text.strip_prefix('\u{FEFF}').unwrap_or(text.as_str()));
            (loaded.recipes, loaded.broken)
        }
        Err(err) => (
            Vec::new(),
            vec![BrokenEntry {
                what: "recipes.json".to_string(),
                why: format!("не читается: {err}"),
            }],
        ),
    }
}

/// Тело `Cli` после проверки справки: payload → `POST /api/run` → «QUEUED {id}»
/// (C# Program.cs:1333–1371 + `Enqueue` 186–197 + `RemoteMake` 1412–1452).
#[allow(clippy::too_many_lines)] // Дословный порт C# Cli(): порядок разбора и сообщений — часть паритета.
fn enqueue(
    args: &[String],
    s: &Settings,
    recipes: &[Recipe],
    autostart: bool,
    out: &mut MakeOutcome,
) -> Result<()> {
    let key = args[0].as_str(); // рецепт проверен в run() (Program.cs:1323)
    // C# Program.cs:1334: --llm — разовая модель переписчика (settings.json не меняется).
    // Dry-run: переписчика нет — флаг принят и проигнорирован (UNKNOWN — отчёт 3.7).
    // C# Program.cs:1335–1336: --topic (дефолт «Misc») + ValidTopic со своим сообщением.
    let topic = opt_val(args, "--topic", "Misc");
    if !valid_topic(topic) {
        bail!("--topic: имя папки без \\ / : * ? \" < > |");
    }
    let Some(r) = recipes.iter().find(|x| x.key == key) else {
        // Недостижимо: run() сверил наличие рецепта до вызова (Program.cs:1323).
        bail!("внутренняя ошибка: рецепт «{key}» не найден");
    };
    let film = r.engine == Engine::Film;

    // C# Program.cs:1341–1342: --text-file: film → путь в payload (песочница — BuildJob);
    // иначе CLI сам читает текст в payload.text (ошибка чтения → «ERROR …» + 1).
    let tfile = opt_val(args, "--text-file", "");
    let text: Option<String> = if tfile.is_empty() {
        nonempty(opt_val(args, "--text", "")).map(str::to_string)
    } else if film {
        None
    } else {
        Some(
            std::fs::read_to_string(tfile)
                .with_context(|| format!("не читается файл текста: {tfile}"))?,
        )
    };

    // C# Program.cs:1347–1348, 1357: int.Parse(Opt(...)) — битое число → исключение → 1.
    let takes_default = takes_default(r, film);
    let count = parse_int(args, "--count", "1")?;
    let duration = parse_int(args, "--duration", "5")?;
    let takes = parse_int(args, "--takes", &takes_default)?;
    let vary = parse_int(args, "--vary", "1")?;
    // C# Program.cs:1351/1353: TryParse — битое значение → null (без ошибки).
    let seed = nonempty(opt_val(args, "--seed", "")).and_then(|v| v.parse::<i64>().ok());
    let size_cm = nonempty(opt_val(args, "--size-cm", "")).and_then(|v| v.parse::<f64>().ok());
    // C# Program.cs:1361–1366: --scenes «N-M» — границы числа сцен урока.
    let scenes = nonempty(opt_val(args, "--scenes", ""));

    // Пути — Path.GetFullPath на разборе (C# Program.cs:1350, 1354–1358).
    let image = nonempty(opt_val(args, "--image", "")).map(full_path);
    let prompt_file = nonempty(opt_val(args, "--prompt-file", "")).map(full_path);
    let extra_file = nonempty(opt_val(args, "--extra-file", "")).map(full_path);
    let project = nonempty(opt_val(args, "--project", "")).map(full_path);
    let text_file = if film && !tfile.is_empty() {
        Some(full_path(tfile))
    } else {
        None
    };
    let path_value = |p: &Option<PathBuf>| match p {
        Some(p) => Value::String(p.to_string_lossy().into_owned()),
        None => Value::Null,
    };

    // C# Program.cs:1344–1359: payload — порядок ключей как у C# JsonObject
    // (System.Text.Json.Nodes хранит порядок вставки; serde_json preserve_order).
    let mut payload = Map::new();
    let mut put = |k: &str, v: Value| {
        payload.insert(k.to_string(), v);
    };
    put("recipe", Value::String(key.to_string()));
    // C#: NormTopic(topic) — нормализация ниже по job.topic (результат тот же).
    put("topic", Value::String(topic.to_string()));
    // C#: text = film&&textFile → null; иначе строка (пустая, если neither --text nor --text-file).
    let payload_text = match (&text, film && !tfile.is_empty()) {
        (Some(t), _) => Value::String(t.clone()),
        (None, true) => Value::Null,
        (None, false) => Value::String(String::new()),
    };
    put("text", payload_text);
    put(
        "aspect",
        Value::String(opt_val(args, "--aspect", "16:9").to_string()),
    );
    put("count", Value::from(count));
    put("duration", Value::from(duration));
    put("takes", Value::from(takes));
    put(
        "brand",
        if flag(args, "--brand") {
            Value::Bool(true)
        } else {
            Value::Null
        },
    );
    put(
        "projectId",
        nonempty(opt_val(args, "--proj", "")).map_or(Value::Null, |s| Value::String(s.to_string())),
    );
    put(
        "mode",
        Value::String(if flag(args, "--raw") { "raw" } else { "local" }.to_string()),
    );
    put("image", path_value(&image));
    put(
        "voice",
        Value::String(opt_val(args, "--voice", "").to_string()),
    );
    put(
        "voiceId",
        Value::String(opt_val(args, "--voice-id", "").to_string()),
    );
    put("seed", seed.map_or(Value::Null, Value::from));
    put(
        "name",
        Value::String(opt_val(args, "--name", "").to_string()),
    );
    put(
        "group",
        Value::String(opt_val(args, "--group", "").to_string()),
    );
    // C# Program.cs:1352: CLI всегда enqueue=true — задача встаёт и ждёт ▶ владельца.
    put("enqueue", Value::Bool(true));
    put(
        "detail",
        Value::String(opt_val(args, "--detail", "").to_string()),
    );
    put("sizeCm", size_cm.map_or(Value::Null, Value::from));
    put("textFile", path_value(&text_file));
    put("extraFile", path_value(&extra_file));
    put("project", path_value(&project));
    put("vary", Value::from(vary));
    put("promptFile", path_value(&prompt_file));
    if let Some(sn) = scenes {
        // C# Program.cs:1363–1365: mm[0] и mm[^1] (split всегда даёт ≥1 элемент).
        let parts: Vec<&str> = sn.split('-').collect();
        if let (Some(&lo), Some(&hi)) = (parts.first(), parts.last()) {
            put("minScenes", Value::from(parse_int_str(lo, "minScenes")?));
            put("maxScenes", Value::from(parse_int_str(hi, "maxScenes")?));
        }
    }

    // C# Program.cs:1368 → Enqueue (188): `BuildJob` — единая точка входа, но теперь НА
    // СЕРВЕРЕ (Program.cs:186–197; parity-map:62): CLI ставит задачу живому демону
    // `POST /api/run` (Program.cs:1414–1416), очередь владельца не пишется напрямую
    // (снята interim-гонка known-bugs «Load + Add»).
    let api = Client::new(s);
    if autostart {
        ensure_daemon(&api).map_err(anyhow::Error::msg)?;
    }
    let (status, resp) = api
        .post_json("/api/run", &Value::Object(payload))
        .map_err(|err| anyhow::Error::msg(api_message(&err)))?;
    // Отказ `BuildJob` → 409 `{error, id: null, group: null}` (Dashboard.cs:302–306):
    // текст дословно C# — построчный вывод остаётся «ERROR {текст}» + exit 1.
    if status == 409 {
        let msg = resp
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("задача отклонена (BuildJob)");
        bail!("{msg}");
    }
    if status != 200 {
        bail!("демон вернул HTTP {status}");
    }
    let id = resp
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let group = resp
        .get("group")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    if flag(args, "--wait") {
        // C# Program.cs:1425 (--wait); Ctrl+C → «CANCELLED» + exit 130 (Program.cs:1432).
        install_ctrl_c_handler();
        CTRL_C_CANCELLED.store(false, std::sync::atomic::Ordering::SeqCst);
        out.stdout.push(format!(
            "QUEUED {id} — задача в очереди окна AI Studio (раздел «Очередь»)"
        ));
        if follow(&api, &id, out)? {
            out.stdout.push("CANCELLED".to_string());
            out.exit = 130;
        }
    } else {
        // C# Program.cs:1422 (без --wait) — дословно. Группа — та, что встала в очередь.
        out.stdout.push(format!(
            "QUEUED {id} — ждёт ▶ в окне AI Studio (вкладка «Очередь», группа «{group}»)"
        ));
    }
    Ok(())
}

/// Текст ошибки клиента в терминах C# (parity-map:60): недоступный демон —
/// «окно AI Studio закрылось» (Program.cs:1435), остальное — как есть.
fn api_message(err: &ClientError) -> String {
    match err {
        ClientError::NotRunning => "окно AI Studio закрылось".to_string(),
        other => other.to_string(),
    }
}

/// Признак Ctrl+C в --wait (Program.cs:1432): обработчик консоли ставит флаг,
/// follow-цикл на следующей итерации отменяет задачу через API и возвращает `true`.
static CTRL_C_CANCELLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Обработчик консоли: `CTRL_C_EVENT` (0) → флаг; остальное — системе (возврат 0).
unsafe extern "system" fn on_ctrl_c(ctrl_type: u32) -> i32 {
    if ctrl_type == 0 {
        CTRL_C_CANCELLED.store(true, std::sync::atomic::Ordering::SeqCst);
        1
    } else {
        0
    }
}

/// Установить обработчик Ctrl+C (один раз на процесс; повторный вызов — no-op по смыслу).
fn install_ctrl_c_handler() {
    unsafe {
        windows_sys::Win32::System::Console::SetConsoleCtrlHandler(Some(on_ctrl_c), 1);
    }
}

/// Follow-цикл `--wait`: опрос `/api/queue` → сообщения C# (parity-map:60).
/// Возврат: `Ok(true)` — отменено пользователем (Ctrl+C, задача уже отменена через API,
/// вызывающая печатает «CANCELLED» и отдаёт exit 130); `Ok(false)` — задача дошла
/// до `done`; отмена/ошибка/исчезновение/закрытие окна → `Err`
/// (вызывающая сторона печатает «ERROR …» и отдаёт exit 1 — Program.cs:1435–1437).
fn follow(api: &Client, id: &str, out: &mut MakeOutcome) -> Result<bool> {
    let mut last: Option<String> = None;
    loop {
        if CTRL_C_CANCELLED.load(std::sync::atomic::Ordering::SeqCst) {
            // C# Program.cs:1432: Ctrl+C — отменить задачу и выйти с кодом 130.
            let _ = api.post_json(
                &format!("/api/queue/cancel?id={id}"),
                &serde_json::json!({}),
            );
            return Ok(true);
        }
        let (status, body) = api
            .get_json("/api/queue")
            .map_err(|err| anyhow::Error::msg(api_message(&err)))?;
        if status != 200 {
            bail!("демон вернул HTTP {status}");
        }
        let row = body.get("rows").and_then(Value::as_array).and_then(|rows| {
            rows.iter()
                .find(|row| row.get("id").and_then(Value::as_str) == Some(id))
        });
        // C# Program.cs:1437: задача исчезла из очереди (убрали/почистили).
        let Some(row) = row else {
            bail!("задачу убрали из очереди");
        };
        let state = row
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        // Строки статуса печатаются на смене состояния (не каждые 2 с — вывод не спамится).
        if last.as_deref() != Some(state.as_str()) {
            match state.as_str() {
                "waiting" => out
                    .stdout
                    .push("WAITING ждёт ▶ в окне AI Studio".to_string()),
                "paused" => out
                    .stdout
                    .push("PAUSED на паузе — ▶ в окне AI Studio".to_string()),
                _ => {}
            }
            last = Some(state.clone());
        }
        match state.as_str() {
            // C# Program.cs:1448: «FILE путь» на каждый готовый файл.
            "done" => {
                for file in row
                    .get("files")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if let Some(file) = file.as_str() {
                        out.stdout.push(format!("FILE {file}"));
                    }
                }
                return Ok(false);
            }
            "cancelled" => bail!("задачу убрали из очереди"),
            "error" => {
                let msg = row
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("задача завершилась ошибкой");
                bail!("{msg}");
            }
            _ => {}
        }
        std::thread::sleep(FOLLOW_POLL);
    }
}

/// Восстановление Job из payload при `JobQueue.Load` (Queue.cs:73/89 builder — C# передаёт
/// `BuildJob`). Err → error-карточка (Queue.cs:106; parity-map:38,50).
pub(crate) fn restore_job(v: &Value, s: &Settings, recipes: &[Recipe]) -> RestoreResult {
    let Some(obj) = v.as_object() else {
        return Err("payload — не объект".to_string());
    };
    let req = build_request_from_payload(obj);
    let r = req
        .recipe
        .as_deref()
        .and_then(|k| recipes.iter().find(|x| x.key == k));
    let existing = existing_files(&req, r);
    let facts = DiskFacts;
    let texts = DiskTexts;
    let projects: [Project; 0] = [];
    let output_root = s.output_root().to_string_lossy().into_owned();
    let sandbox = Sandbox {
        facts: &facts,
        ai_root: &s.ai_root,
        projects: &projects,
    };
    let ctx = build_ctx(recipes, &sandbox, &existing, s.default_count, &output_root);
    build_job(&ctx, &texts, &req).map_err(|e| e.to_string())
}

/// [`BuildContext`] на реальном диске (песочница живая: `AiRoot` + факты файлов).
const fn build_ctx<'a>(
    recipes: &'a [Recipe],
    sandbox: &'a Sandbox<'a, DiskFacts>,
    existing: &'a [PathBuf],
    default_count: i32,
    output_root: &'a str,
) -> BuildContext<'a, DiskFacts> {
    BuildContext {
        recipes,
        sandbox,
        // Реестр проектов (ProjectEntry + topicMatch) — отложен (TODO 3.5).
        projects: &[],
        active_project: None,
        // Снимок object_info ComfyUI — нет (ComfyUI не запускаем; плагин-гейт честно
        // ответит «нет object_info.json», Program.cs:239–240).
        object_info: None,
        existing_files: existing,
        default_count,
        output_root,
    }
}

/// Файлы, которые «есть» на диске, для гейтов `BuildJob` (C#: `File.Exists` внутри
/// Program.cs:233/243/251/266/290 — studio-core получает факты параметром, у. 3.2):
/// promptFile/textFile/extraFile/image + файлы плагина, если рецепт плагинный
/// (Recipes.cs:109/159–166 — относительные пути от папки плагина).
fn existing_files(req: &BuildRequest, r: Option<&Recipe>) -> Vec<PathBuf> {
    let mut cand: Vec<String> = Vec::new();
    for p in [
        req.prompt_file.as_deref(),
        req.text_file.as_deref(),
        req.extra_file.as_deref(),
        req.image.as_deref(),
        req.raw_mesh.as_deref(),
    ] {
        if let Some(p) = nonempty(p.unwrap_or("")) {
            cand.push(p.to_string());
        }
    }
    if let Some(r) = r {
        if let Some(dir) = r.plugin_dir.as_deref() {
            let base = PathBuf::from(dir);
            // Файлы графов/скриптов (plugin_problems, build_job.rs): Resolve(path, pluginDir).
            for path in [
                r.workflow.as_deref(),
                r.workflow_with_image.as_deref(),
                r.image_workflow.as_deref(),
                r.post_script.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                cand.push(
                    resolve_recipe_path(path, &base)
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            // Промпты: у плагина путь от папки плагина; абсолютный — как есть (Recipes.cs:159–166).
            for path in [r.prompt.as_deref(), r.prompt_with_image.as_deref()]
                .into_iter()
                .flatten()
            {
                let full = if Path::new(path).is_absolute() {
                    PathBuf::from(path)
                } else {
                    resolve_recipe_path(path, &base)
                };
                cand.push(full.to_string_lossy().into_owned());
            }
        }
    }
    cand.into_iter()
        .filter(|p| Path::new(p).exists())
        .map(PathBuf::from)
        .collect()
}

/// `BuildRequest` из payload — как `BuildJob` читает `JsonObject b` (Program.cs:206–234):
/// строки → `as_str`, числа → `as_i64` (нечисловой/отсутствующий ключ → None → дефолт
/// studio-core, C# `Int(k, d)`), bool → `as_bool`.
fn build_request_from_payload(b: &Map<String, Value>) -> BuildRequest {
    let s = |k: &str| b.get(k).and_then(Value::as_str).map(str::to_string);
    let n = |k: &str| {
        b.get(k)
            .and_then(Value::as_i64)
            .and_then(|v| i32::try_from(v).ok())
    };
    BuildRequest {
        recipe: s("recipe"),
        topic: s("topic"),
        aspect: s("aspect"),
        count: n("count"),
        duration: n("duration"),
        takes: n("takes"),
        detail: s("detail"),
        size_cm: b.get("sizeCm").and_then(Value::as_f64),
        raw_mesh: s("rawMesh"),
        refine: b.get("refine").and_then(Value::as_bool),
        brand: b.get("brand").and_then(Value::as_bool),
        text: s("text"),
        image: s("image"),
        seed: b.get("seed").and_then(Value::as_i64),
        voice: s("voice"),
        prompt_file: s("promptFile"),
        text_file: s("textFile"),
        name: s("name"),
        project: s("project"),
        extra_file: s("extraFile"),
        extra: s("extra"),
        min_scenes: n("minScenes"),
        max_scenes: n("maxScenes"),
        project_id: s("projectId"),
        vary: n("vary"),
        force: b.get("force").and_then(Value::as_bool),
    }
}

/// C#: `Opt(k, d)` (Program.cs:1321): первое вхождение ключа, значение — следующий аргумент,
/// иначе дефолт (ключ последний — тоже дефолт).
fn opt_val<'a>(args: &'a [String], key: &str, default: &'a str) -> &'a str {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .map_or(default, String::as_str)
}

/// C#: `Flag(k)` (Program.cs:1322).
fn flag(args: &[String], key: &str) -> bool {
    args.iter().any(|a| a == key)
}

/// C# `is { Length: > 0 }`: Some для непустой строки.
const fn nonempty(s: &str) -> Option<&str> {
    if s.is_empty() { None } else { Some(s) }
}

/// C# Program.cs:1348: film — takes рецепта (>0), иначе 2; остальные движки — 4.
fn takes_default(r: &Recipe, film: bool) -> String {
    if film {
        (if r.takes > 0 { r.takes } else { 2 }).to_string()
    } else {
        "4".to_string()
    }
}

/// C#: `int.Parse(Opt(k, d))` (Program.cs:1347–1348): битое число → исключение →
/// «ERROR …» + exit 1 (текст `.NET` `FormatException` невоспроизводим — своё сообщение,
/// код возврата — паритет; UNKNOWN — отчёт 3.7).
fn parse_int(args: &[String], key: &str, default: &str) -> Result<i32> {
    parse_int_str(opt_val(args, key, default), key)
}

fn parse_int_str(v: &str, key: &str) -> Result<i32> {
    // C# int.Parse допускает ведущие/хвостовые пробелы.
    v.trim()
        .parse::<i32>()
        .map_err(|_| anyhow::anyhow!("{key}: значение «{v}» — не целое число"))
}

/// C#: `TopicParts` (Program.cs:1287): «\» → «/», split по «/» без пустых, с trim'ом частей.
fn topic_parts(v: &str) -> Vec<String> {
    v.replace('\\', "/")
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// C#: `ValidTopic` (Program.cs:1288): 1–4 части; часть не начинается с «.» и не содержит
/// символов `Path.GetInvalidFileNameChars()` (control 0–31 + : * ? " < > |). Зеркало
/// studio-core `build_job::valid_topic` (приватная — CLI нужен ПРЕД-контроль Program.cs:1336
/// со своим сообщением «--topic: …»; вынос в studio-core — отдельная задача).
fn valid_topic(v: &str) -> bool {
    let parts = topic_parts(v);
    !parts.is_empty()
        && parts.len() <= 4
        && parts.iter().all(|p| {
            !p.starts_with('.')
                && !p.chars().any(|c| {
                    c.is_control()
                        || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|' | '/' | '\\')
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    use studio_api::ReadFacade;
    use studio_api::endpoints;
    use studio_api::http::HttpServer;
    use studio_queue::JobQueue;

    /// `make` в тестах — без автозапуска демона: тестовый бинарь с `--no-window`
    /// не должен подниматься (демон в тестах — [`Env::start_daemon`]).
    fn run(args: &[String], settings_path: &Path) -> MakeOutcome {
        run_with(args, settings_path, false)
    }

    /// Тест-рецепты (минимальный inline-JSON — как в тестах studio-core): photo (comfy),
    /// 3d (mesh, уровни детализации), lesson (film, пакетная). Песочница живая: `AiRoot` —
    /// временный каталог теста.
    const RECIPES: &str = r#"[
        { "key": "photo", "engine": "comfy", "kind": "Images" },
        { "key": "3d", "engine": "mesh", "kind": "3d",
          "defaultLevel": "mid",
          "levels": { "low": { "faces": 5000 }, "mid": { "faces": 20000 }, "high": { "faces": 60000 } } },
        { "key": "lesson", "engine": "film", "kind": "Videos", "batch": true }
    ]"#;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    /// Тестовое окружение: реальный временный `AiRoot` + settings.json + app/recipes.json +
    /// (после make) app/queue/queue.json. Мок-тестов нет: реальные файлы, реальный `BuildJob`,
    /// реальная очередь (`DoD` 3.7).
    struct Env {
        root: PathBuf,
        settings: PathBuf,
    }

    impl Env {
        fn new(tag: &str) -> Self {
            Self::with_recipes(tag, RECIPES)
        }

        fn with_recipes(tag: &str, recipes_json: &str) -> Self {
            // Ревью 3.7 MINOR-1: имя ключевалось только PID — при переиспользовании PID
            // между прогонами оставался старый queue.json, и ассерты краснели. Наносекунды
            // дают уникальность на прогон.
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let root = std::env::temp_dir().join(format!(
                "studio-cli-37-{}-{nanos}-{tag}",
                std::process::id()
            ));
            std::fs::create_dir_all(root.join("app")).expect("временный каталог создаётся");
            let settings = root.join("settings.json");
            // AiRoot — временный корень: песочница живая, только здесь и в папках проектов.
            let json = serde_json::json!({ "AiRoot": root.to_string_lossy() });
            std::fs::write(
                &settings,
                serde_json::to_string_pretty(&json).expect("json"),
            )
            .expect("settings.json");
            std::fs::write(root.join("app").join("recipes.json"), recipes_json)
                .expect("recipes.json");
            Self { root, settings }
        }

        fn queue_file(&self) -> PathBuf {
            self.root.join("app").join("queue").join("queue.json")
        }

        /// Элементы queue.json с диска (реальный файл очереди).
        fn items(&self) -> Vec<Value> {
            let text = std::fs::read_to_string(self.queue_file()).expect("queue.json существует");
            let v: Value = serde_json::from_str(&text).expect("queue.json — валидный JSON");
            v.get("items")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        }
    }

    /// Живой демон на ephemeral-порту: `DaemonPort` пишется в settings.json, и `make`
    /// ходит в него по HTTP (задача 7.4 — настоящий путь, не мок).
    struct TestDaemon {
        facade: Arc<ReadFacade>,
    }

    impl Env {
        fn start_daemon(&self) -> TestDaemon {
            // Свободный порт подбираем ОС (8191 — контракт живого демона, тесты его не трогают).
            // Probe→bind гоняется с параллельными тестами: занятый порт — следующая попытка.
            for _attempt in 0..10 {
                let mut s = Settings::load(&self.settings);
                let probe = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("свободный порт");
                s.daemon_port = probe.local_addr().expect("addr").port();
                drop(probe);
                std::fs::write(
                    &self.settings,
                    serde_json::to_string_pretty(&s).expect("json"),
                )
                .expect("settings.json с DaemonPort");
                let (recipes, _broken) = super::load_recipes_from_disk(&s);
                let queue = Arc::new(JobQueue::default_with_file(s.queue_file()));
                queue
                    .load(&|v: &Value| super::restore_job(v, &s, &recipes))
                    .expect("queue.load");
                let facade = Arc::new(ReadFacade::open(s.clone(), queue));
                if let Ok(server) = HttpServer::bind(s.daemon_port, endpoints::router(&facade), &s)
                {
                    server.spawn().expect("поток сервера");
                    return TestDaemon { facade };
                }
            }
            panic!("демон не поднялся за 10 попыток");
        }
    }

    /// id задачи — 8 hex (Queue.cs:30; parity-map:56): «QUEUED {id} — …».
    fn queued_id(line: &str) -> &str {
        line.strip_prefix("QUEUED ")
            .and_then(|rest| rest.split(" — ").next())
            .expect("формат «QUEUED {id} — …» (Program.cs:1422)")
    }

    #[test]
    fn make_usage_without_recipe_or_with_flag_first() {
        // C# Program.cs:1323–1330: нет аргументов / --флаг первым / неизвестный рецепт →
        // справка + exit 2 (parity-map:59).
        let env = Env::new("usage");
        let out = run(&[], &env.settings);
        assert_eq!(out.exit, 2);
        assert_eq!(out.stdout.len(), 4, "3 строки справки + «Рецепты: …»");
        assert_eq!(out.stdout[0], USAGE_LINES[0]);
        assert!(out.stdout[3].starts_with("Рецепты: "), "{:?}", out.stdout);
        assert!(out.stdout[3].contains("photo") && out.stdout[3].contains("lesson"));
        let out = run(&argv(&["--raw"]), &env.settings);
        assert_eq!(out.exit, 2, "--флаг первым — справка");
        let out = run(&argv(&["нет-такого", "--topic", "Коты"]), &env.settings);
        assert_eq!(out.exit, 2, "неизвестный рецепт — справка");
        assert!(out.stderr.is_empty());
    }

    #[test]
    fn wait_ctrl_c_handler_cancels_task() {
        // Program.cs:1432: Ctrl+C в --wait → отмена задачи через API + exit 130 у вызывающего.
        let env = Env::new("ctrlc");
        let _daemon = env.start_daemon();
        let out = run(
            &argv(&[
                "photo",
                "--topic",
                "Коты",
                "--text",
                "нормальный текст задачи",
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 0, "stderr: {:?}", out.stderr);
        let id = queued_id(&out.stdout[0]).to_owned();
        let settings = Settings::load(&env.settings);
        let api = Client::new(&settings);
        let mut follow_out = MakeOutcome {
            stdout: Vec::new(),
            stderr: Vec::new(),
            exit: 0,
        };
        CTRL_C_CANCELLED.store(false, std::sync::atomic::Ordering::SeqCst);
        // Симуляция Ctrl+C: обработчик консоли ставит флаг и возвращает TRUE (не умираем).
        let handled = unsafe { on_ctrl_c(0) };
        assert_eq!(handled, 1);
        let cancelled = follow(&api, &id, &mut follow_out).expect("follow");
        CTRL_C_CANCELLED.store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(cancelled, "follow возвращает признак отмены для exit 130");
        let items = env.items();
        assert_eq!(
            items[0]["status"],
            Value::String("cancelled".into()),
            "задача отменена на демоне"
        );
    }

    #[test]
    fn make_test_recipe_reaches_queue_and_prints_queued() {
        // DoD 3.7/7.4: make → `POST /api/run` живому демону → BuildJob + JobQueue.Add в
        // реальный временный queue.json → «QUEUED {id}» (Program.cs:1422 дословно).
        let env = Env::new("queued");
        let _daemon = env.start_daemon();
        let out = run(
            &argv(&[
                "photo",
                "--topic",
                "Коты",
                "--text",
                "нормальный текст задачи",
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 0, "stderr: {:?}", out.stderr);
        assert!(out.stderr.is_empty());
        assert_eq!(out.stdout.len(), 1);
        let id = queued_id(&out.stdout[0]);
        assert_eq!(id.len(), 8, "id — 8 hex (Queue.cs:30): {id}");
        assert!(
            id.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
            "id — нижний регистр hex: {id}"
        );
        assert_eq!(
            out.stdout[0],
            format!("QUEUED {id} — ждёт ▶ в окне AI Studio (вкладка «Очередь», группа «Коты»)"),
            "дословно Program.cs:1422 (группа по умолчанию — тема, Program.cs:200)"
        );
        // Задача реально в очереди на диске.
        let items = env.items();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it["id"], Value::String(id.to_string()));
        assert_eq!(it["status"], Value::String("waiting".into()), "ждёт ▶");
        assert_eq!(it["group"], Value::String("Коты".into()));
        assert_eq!(it["mode"], Value::String("local".into()));
        assert_eq!(it["payload"]["recipe"], Value::String("photo".into()));
        assert_eq!(it["payload"]["topic"], Value::String("Коты".into()));
        assert_eq!(
            it["payload"]["enqueue"],
            Value::Bool(true),
            "CLI всегда enqueue=true"
        );
        assert!(
            it.get("auto").is_none(),
            "auto не сериализуется (parity-map:57)"
        );
    }

    #[test]
    fn make_sandbox_violation_fails_in_buildjob_before_queue_add() {
        // DoD 3.7: тест-рецепт «падает в BuildJob — как положено»: promptFile вне песочницы →
        // отказ дословным сообщением (parity-map:30; Program.cs:244); очередь владельца НЕ
        // засоряется: отказ ДО Load+Add (Program.cs:188–189).
        let env = Env::new("sandbox");
        // Отказ приходит от СЕРВЕРНОГО BuildJob (409 + текст) — CLI его не дублирует.
        let _daemon = env.start_daemon();
        let outside =
            std::env::temp_dir().join(format!("studio-cli-37-{}-outside", std::process::id()));
        std::fs::create_dir_all(&outside).expect("каталог");
        let pfile = outside.join("prompt.md");
        std::fs::write(&pfile, "промпт вне песочницы").expect("файл");
        let out = run(
            &argv(&[
                "photo",
                "--topic",
                "Коты",
                "--text",
                "нормальный текст задачи",
                "--prompt-file",
                &pfile.to_string_lossy(),
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 1);
        assert!(out.stdout.is_empty(), "отказ — нет «QUEUED»");
        assert_eq!(
            out.stderr,
            vec![format!(
                "ERROR Файл промпта вне песочницы ({} и папки проектов): {}",
                env.root.to_string_lossy(),
                pfile.to_string_lossy()
            )],
            "дословно Program.cs:244 / parity-map:30"
        );
        assert!(
            env.items().is_empty(),
            "отказ ДО JobQueue.Add: очередь пуста (сам файл пишет load демона — паритет Queue.cs:112)"
        );
    }

    #[test]
    fn make_bad_topic_and_bad_number_exit_1() {
        // C# Program.cs:1336: ValidTopic → ArgumentException → «ERROR --topic: …» + 1.
        let env = Env::new("bad-args");
        let out = run(
            &argv(&["photo", "--topic", "тема: со двоеточием", "--text", "текст"]),
            &env.settings,
        );
        assert_eq!(out.exit, 1);
        assert_eq!(
            out.stderr,
            vec!["ERROR --topic: имя папки без \\ / : * ? \" < > |".to_string()]
        );
        // C#: int.Parse(Opt("--count","abc")) → исключение → «ERROR …» + 1 (parity-map:59).
        let out = run(
            &argv(&[
                "photo",
                "--topic",
                "Коты",
                "--text",
                "текст",
                "--count",
                "abc",
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 1);
        assert!(
            out.stderr[0].starts_with("ERROR --count"),
            "{:?}",
            out.stderr
        );
        assert!(!env.queue_file().exists());
    }

    #[test]
    fn make_detail_level_goes_to_payload() {
        // --detail: известный уровень → как дан (Program.cs:1352; BuildJob Program.cs:231);
        // без --detail — пустая строка в payload (C# Opt-дефолт). Мутационная точка 3.7.
        let env = Env::new("detail");
        let _daemon = env.start_daemon();
        let out = run(
            &argv(&[
                "3d",
                "--topic",
                "Торт",
                "--text",
                "торт на празднике",
                "--detail",
                "high",
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 0, "{:?}", out.stderr);
        let out2 = run(
            &argv(&[
                "3d",
                "--topic",
                "Пирог",
                "--text",
                "другой торт на празднике",
            ]),
            &env.settings,
        );
        assert_eq!(out2.exit, 0, "{:?}", out2.stderr);
        let items = env.items();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["payload"]["detail"], Value::String("high".into()));
        assert_eq!(
            items[1]["payload"]["detail"],
            Value::String(String::new()),
            "без --detail payload.detail — пустая строка (C# Opt-дефолт)"
        );
    }

    #[test]
    fn make_lesson_film_reads_text_file_and_default_group() {
        // film (lesson): --text-file → payload.textFile полным путём (песочница — BuildJob);
        // группа по умолчанию — «тема / раздел» (DefaultGroup, Program.cs:200–201).
        let env = Env::new("lesson");
        let _daemon = env.start_daemon();
        let doc = env.root.join("doc.md");
        std::fs::write(&doc, "длинный текст урока больше двадцати символов").expect("doc.md");
        let out = run(
            &argv(&[
                "lesson",
                "--topic",
                "Ponial",
                "--name",
                "03-Threading/Lock",
                "--text-file",
                &doc.to_string_lossy(),
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 0, "{:?}", out.stderr);
        let items = env.items();
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0]["group"],
            Value::String("Ponial / 03-Threading".into()),
            "DefaultGroup: урок «Раздел/Урок» → «тема / раздел»"
        );
        assert_eq!(
            items[0]["payload"]["textFile"],
            Value::String(doc.to_string_lossy().into_owned()),
            "film: textFile полным путём (Program.cs:1354)"
        );
        assert_eq!(
            items[0]["payload"]["name"],
            Value::String("03-Threading/Lock".into())
        );
        assert!(
            out.stdout[0].contains("группа «Ponial / 03-Threading»"),
            "группа в «QUEUED» (Program.cs:1422): {}",
            out.stdout[0]
        );
    }

    #[test]
    fn make_second_enqueue_preserves_existing_items() {
        // Очередь владельца поднимается с диска ДО Add (JobQueue.Load — Program.cs:56):
        // второй make не затирает первый (иначе Add затёр бы queue.json).
        let env = Env::new("twice");
        let _daemon = env.start_daemon();
        let out1 = run(
            &argv(&["photo", "--topic", "Один", "--text", "первая задача"]),
            &env.settings,
        );
        let out2 = run(
            &argv(&["photo", "--topic", "Два", "--text", "вторая задача"]),
            &env.settings,
        );
        assert_eq!(out1.exit, 0, "{:?}", out1.stderr);
        assert_eq!(out2.exit, 0, "{:?}", out2.stderr);
        let items = env.items();
        assert_eq!(items.len(), 2, "Load+Add: обе задачи в очереди");
        assert_ne!(items[0]["id"], items[1]["id"]);
        assert_eq!(items[0]["payload"]["topic"], Value::String("Один".into()));
        assert_eq!(items[1]["payload"]["topic"], Value::String("Два".into()));
    }

    #[test]
    fn make_wait_follows_queue_and_reports_cancellation() {
        // --wait: формат C# Program.cs:1425 + follow-цикл опроса `/api/queue` (parity-map:60):
        // WAITING печатается на ожидании ▶; отмена владельцем → «ERROR задачу убрали из
        // очереди» + exit 1 (Program.cs:1437). Моков нет: живой демон и настоящая отмена.
        let env = Env::new("wait");
        let daemon = env.start_daemon();
        let settings = env.settings.clone();
        let args = argv(&[
            "photo",
            "--topic",
            "Коты",
            "--text",
            "нормальный текст задачи",
            "--wait",
        ]);
        let handle = std::thread::spawn(move || run(&args, &settings));
        // Ждём постановки (id появляется в queue.json).
        let id = loop {
            if let Some(item) = env.items().first() {
                break item["id"].as_str().expect("id задачи").to_string();
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        // Даём follow-циклу увидеть waiting (шаг в тестах — 50 мс), затем отменяем задачу.
        std::thread::sleep(Duration::from_millis(250));
        daemon.facade.cancel(&id).expect("отмена задачи");
        let out = handle.join().expect("поток make не паникует");
        assert_eq!(
            out.exit, 1,
            "отмена → exit 1: stdout {:?}, stderr {:?}",
            out.stdout, out.stderr
        );
        assert!(
            out.stdout[0].contains("QUEUED")
                && out.stdout[0].contains("задача в очереди окна AI Studio (раздел «Очередь»)"),
            "дословно Program.cs:1425: {}",
            out.stdout[0]
        );
        assert!(
            out.stdout
                .iter()
                .any(|line| line == "WAITING ждёт ▶ в окне AI Studio"),
            "follow печатает статус ожидания (parity-map:60): {:?}",
            out.stdout
        );
        assert_eq!(
            out.stderr,
            vec!["ERROR задачу убрали из очереди".to_string()],
            "дословно Program.cs:1437"
        );
    }

    #[test]
    fn make_without_daemon_reports_closed_window() {
        // Демон не поднят и автозапуск выключен (как в тестах): ошибка — терминами C#
        // (Program.cs:1435), а не сырой io-текст.
        let env = Env::new("no-daemon");
        let out = run(
            &argv(&["photo", "--topic", "Коты", "--text", "текст задачи"]),
            &env.settings,
        );
        assert_eq!(out.exit, 1, "{:?}", out.stdout);
        assert_eq!(
            out.stderr,
            vec!["ERROR окно AI Studio закрылось".to_string()],
            "недоступный демон — дословно Program.cs:1435"
        );
    }

    #[test]
    fn make_reports_broken_recipes_but_enqueues_working_ones() {
        // C# Program.cs:23 + Recipes.cs:88: битый рецепт не роняет старт — предупреждение
        // владельцу, рабочие рецепты доступны.
        let env = Env::with_recipes(
            "broken",
            r#"[ { "key": "photo", "engine": "comfy", "kind": "Images" }, { "takes": "not-a-number" } ]"#,
        );
        let _daemon = env.start_daemon();
        let out = run(
            &argv(&[
                "photo",
                "--topic",
                "Коты",
                "--text",
                "нормальный текст задачи",
            ]),
            &env.settings,
        );
        assert_eq!(out.exit, 0, "{:?}", out.stderr);
        assert!(
            out.stderr
                .iter()
                .any(|l| l.starts_with("recipes.json: рецепт #2 —")),
            "предупреждение о битом рецепте (Program.cs:23): {:?}",
            out.stderr
        );
        assert_eq!(env.items().len(), 1);
    }
}
