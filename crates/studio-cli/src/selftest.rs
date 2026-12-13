//! `selftest [--full] [--only <рецепт>]` — порт C# `SelfTest.RunAsync`:
//! проверки окружения и доменов без генераций; `--full` ставит по одной
//! задаче каждого рецепта в очередь (группа `_selftest`, ждёт ▶ владельца).
//! Отчёт — консоль + `logs\selftest.md`; код возврата 0/1 по C#.
//!
//! Секция 0 (доменные проверки на настоящем коде, как в C#): очередь, bulk,
//! проекты, сравнение, телеметрия, аудит-регрессии, урок (Lesson.CondenseDoc/Parse).
//! SKIP — только окружение (Ollama и nvidia-smi не запущены, опциональные файлы
//! отсутствуют): честно «ПРОПУЩЕНО: …», не PASS.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use studio_core::Settings;

use crate::ps::parse_host_port;

#[derive(Debug, Clone)]
struct Row {
    what: String,
    ok: bool,
    detail: String,
    skipped: bool,
}

impl Row {
    fn ok(what: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            ok: true,
            detail: detail.into(),
            skipped: false,
        }
    }
    fn fail(what: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            ok: false,
            detail: detail.into(),
            skipped: false,
        }
    }
    fn skip(what: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            what: what.into(),
            ok: true,
            detail: detail.into(),
            skipped: true,
        }
    }
    /// Строка «ПРОПУЩЕНО: …» — skipped, как C# (`d.StartsWith("ПРОПУЩЕНО")`).
    fn from_result(what: &str, result: &Result<String, String>) -> Self {
        match result {
            Ok(detail) if detail.starts_with("ПРОПУЩЕНО") => {
                Self::skip(what, detail.clone())
            }
            Ok(detail) => Self::ok(what, detail.clone()),
            Err(why) => Self::fail(what, why.clone()),
        }
    }
}

/// МБ → ГБ (каст через u32: видеопамять заведомо < 4 ТБ, точность не теряется).
fn mb_to_gb(mb: u64) -> f64 {
    f64::from(u32::try_from(mb).unwrap_or(u32::MAX)) / 1024.0
}

/// Временный каталог проверки (C# `TempDir`): свежий, не трогает данные владельца.
fn temp_dir(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "aistudio-selftest-{}-{tag}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("временный каталог самотеста");
    dir
}

/// Проверка-стоппер секции 0 (C# `Check`): Err с причиной дословно.
fn check(ok: bool, why: &str) -> Result<(), String> {
    if ok { Ok(()) } else { Err(why.to_owned()) }
}

/// Полный прогон: секции 0–5 как в C#. Возвращает код возврата 0/1.
/// Линейная оркестрация секций — allow, как `wish_screen`/`inspector` в UI.
#[allow(clippy::too_many_lines)]
pub fn run(settings_path: &Path, full: bool, only: Option<&str>) -> i32 {
    let settings = Settings::load(settings_path);
    if let Some(warning) = settings.load_warning() {
        eprintln!("Настройки: {warning}");
    }
    // C# Settings.cs:120-121 (в Load): каталоги logs/runs — CLI-стартап обязан (TODO 3.4);
    // отчёт selftest пишется в logs, без каталога прогон врал бы сам себе.
    if let Err(err) = settings.ensure_dirs() {
        eprintln!("ERROR {err}");
        return 1;
    }
    let mut rows: Vec<Row> = Vec::new();
    let push = |rows: &mut Vec<Row>, row: Row| {
        let mark = if row.skipped {
            "SKIP"
        } else if row.ok {
            "OK  "
        } else {
            "FAIL"
        };
        println!("{mark} {} — {}", row.what, row.detail);
        rows.push(row);
    };

    // ── Секция 0: доменные проверки (без генераций) ──
    for (what, test) in section0_checks() {
        let result = test(&settings);
        push(&mut rows, Row::from_result(what, &result));
    }

    // ── Секция 1: программы и окружения ──
    let ai_root = Path::new(&settings.ai_root);
    let remotion = PathBuf::from(&settings.lesson_video_dir)
        .join("node_modules")
        .join("@remotion")
        .join("cli")
        .join("remotion-cli.js");
    for (name, path, optional) in [
        ("Python ComfyUI", settings.comfy_python(), false),
        ("Python озвучки", settings.tts_python(), false),
        (
            "ffmpeg",
            if settings.ffmpeg.is_empty() {
                PathBuf::from("ffmpeg")
            } else {
                PathBuf::from(&settings.ffmpeg)
            },
            false,
        ),
        (
            "скрипт озвучки",
            ai_root.join("tools").join("tts_say.py"),
            false,
        ),
        (
            "тайминг сцен",
            ai_root.join("tools").join("scene_timing.py"),
            false,
        ),
        (
            "шрифт кода уроков",
            PathBuf::from(&settings.code_font),
            false,
        ),
        (
            "Blender для 3D",
            PathBuf::from(&settings.blender_exe),
            false,
        ),
        ("шаблон уроков Remotion", remotion, true),
    ] {
        let exists = path.exists();
        let detail = path.display().to_string();
        push(
            &mut rows,
            if exists {
                Row::ok(name, detail)
            } else if optional {
                Row::skip(name, detail)
            } else {
                Row::fail(name, detail)
            },
        );
    }

    // ── Секция 2: рецепты (графы, промпты, модели) + плагины ──
    let (mut recipes, mut broken) = crate::make::load_recipes_from_disk(&settings);
    studio_api::read::append_plugins(&settings, &mut recipes, &mut broken);
    let info_keys = studio_api::read::object_info_keys(&settings);
    let proc_cfg = studio_proc::ProcConfig::load(settings_path);
    let gpu_total_gb = mb_to_gb(studio_proc::gpu_summary(&proc_cfg).total_mb);
    for recipe in &recipes {
        let problems =
            studio_api::read::plugin_check(&settings, recipe, gpu_total_gb, info_keys.as_ref());
        let plugin_suffix = if recipe.plugin_dir.is_some() {
            format!(" (плагин {})", recipe.version)
        } else {
            String::new()
        };
        let what = format!("рецепт {}{plugin_suffix}", recipe.key);
        // Нет object_info.json (ComfyUI ни разу не запускался) - ноды плагина не
        // проверить: это условие окружения, а не поломка (SKIP, как Ollama/GPU).
        if recipe.plugin_dir.is_some()
            && info_keys.is_none()
            && !recipe.requires.comfy_nodes.is_empty()
        {
            push(
                &mut rows,
                Row::skip(
                    what,
                    "нет object_info.json (ComfyUI не запускался) — ноды плагина не проверить",
                ),
            );
            continue;
        }
        if problems.is_empty() {
            let models = recipe.uses.iter().filter(|u| u.file.is_some()).count();
            push(
                &mut rows,
                Row::ok(
                    what,
                    format!("графы, промпты и {models} файл(ов) моделей на месте"),
                ),
            );
        } else {
            push(
                &mut rows,
                Row::fail(what, format!("нет: {}", problems.join(", "))),
            );
        }
    }
    let plugin_broken: Vec<&studio_core::load::BrokenEntry> = broken
        .iter()
        .filter(|entry| entry.what != "recipes.json" && !entry.what.starts_with("рецепт"))
        .collect();
    let plugin_count = recipes.iter().filter(|r| r.plugin_dir.is_some()).count();
    if plugin_broken.is_empty() {
        push(
            &mut rows,
            Row::ok(
                "плагины",
                format!("{plugin_count} в data\\plugins читаются"),
            ),
        );
    } else {
        let detail = plugin_broken
            .iter()
            .map(|entry| format!("{}: {}", entry.what, entry.why))
            .collect::<Vec<_>>()
            .join("; ");
        push(&mut rows, Row::fail("плагины", detail));
    }

    // ── Секция 2а: песочница Lab (C# SelfTest.cs:71–74) ──
    let lab_facade = studio_api::read::open_app(settings_path);
    let lab_candidates = lab_facade.lab_candidates();
    let mut lab_missing: Vec<String> = lab_candidates
        .iter()
        .filter(|c| lab_facade.lab_target_path(&c.target, None).is_none())
        .map(|c| format!("цели нет: {}", c.target))
        .collect();
    let lab_cases = lab_facade.lab_cases();
    lab_missing.extend(
        lab_cases
            .iter()
            .filter(|c| {
                let recipe = c
                    .get("recipe")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                recipes.iter().all(|r| r.key != recipe)
            })
            .map(|c| {
                format!(
                    "кейс {}: рецепт {} не найден",
                    c.get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or(""),
                    c.get("recipe")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                )
            }),
    );
    push(
        &mut rows,
        if lab_missing.is_empty() {
            Row::ok(
                "песочница",
                format!(
                    "{} кандидат(ов), {} кейс(ов)",
                    lab_candidates.len(),
                    lab_cases.len()
                ),
            )
        } else {
            Row::fail("песочница", lab_missing.join(", "))
        },
    );

    // ── Секция 3: переписчик (бэкенд — из настроек переданного Settings) ──
    if studio_media::LlmBackend::parse(&settings.llm_backend) == studio_media::LlmBackend::OpenAi {
        // OpenAI-совместимый сервер (llama.cpp владельца): GET {base}/v1/models.
        let base = if settings.llm_base_url.trim().is_empty() {
            studio_media::LLM_OPENAI_DEFAULT_BASE_URL.to_string()
        } else {
            settings.llm_base_url.trim().to_string()
        };
        let (alive, models) = openai_models(&base);
        if alive {
            push(&mut rows, Row::ok("llama.cpp", "отвечает"));
            let has = models.iter().any(|id| id == &settings.llm_model);
            push(
                &mut rows,
                if has {
                    Row::ok(
                        format!("модель {}", settings.llm_model),
                        "для брифа и промптов",
                    )
                } else {
                    Row::fail(
                        format!("модель {}", settings.llm_model),
                        "нет в llama.cpp — проверь пропущена; запусти llama.cpp",
                    )
                },
            );
        } else {
            push(
                &mut rows,
                Row::skip(
                    "llama.cpp",
                    "llama.cpp не запущен — переписчик недоступен, проверь пропущена; запусти llama.cpp",
                ),
            );
        }
    } else {
        let (alive, models) = ollama_tags(&settings.ollama_url);
        if alive {
            push(&mut rows, Row::ok("Ollama", "отвечает"));
            let has = models.iter().any(|name| {
                name == &settings.llm_model || name.starts_with(&format!("{}:", settings.llm_model))
            });
            push(
                &mut rows,
                if has {
                    Row::ok(
                        format!("модель {}", settings.llm_model),
                        "для брифа и промптов",
                    )
                } else if let Some(found) = fallback_rewriter_present(&settings) {
                    // Взаимозаменяемый блок: настроенная Ollama пуста, но переписчик
                    // доступен другим бэкендом (llama.cpp владельца) или модель лежит локально.
                    match found {
                        FallbackRewriter::LiveNow => Row::ok(
                            format!("модель {}", settings.llm_model),
                            "через llama.cpp (fallback-бэкенд)",
                        ),
                        FallbackRewriter::OnDisk => Row::skip(
                            format!("модель {}", settings.llm_model),
                            "есть локально для llama.cpp в dev-cache, сервер не запущен — переписчик недоступен, проверь пропущена; запусти llama.cpp",
                        ),
                    }
                } else {
                    Row::fail(
                        format!("модель {}", settings.llm_model),
                        "нет в Ollama — проверь пропущена; запусти Ollama",
                    )
                },
            );
        } else {
            push(
                &mut rows,
                Row::skip(
                    "Ollama",
                    "не запущен — переписчик недоступен, проверь пропущена; запусти Ollama",
                ),
            );
        }
    }

    // ── Секция 4: диск и видеокарта ──
    match studio_proc::disk_free_gb(&proc_cfg, &settings.output_root()) {
        Some(free) => push(
            &mut rows,
            if free > 20.0 {
                Row::ok("место на диске", format!("{free:.0} ГБ свободно"))
            } else {
                Row::fail("место на диске", format!("{free:.0} ГБ свободно — мало"))
            },
        ),
        None => push(&mut rows, Row::fail("место на диске", "не прочиталось")),
    }
    let gpu = studio_proc::gpu_summary(&proc_cfg);
    if gpu.available && gpu.total_mb > 0 {
        let gb = |mb: u64| f64::from(u32::try_from(mb).unwrap_or(u32::MAX)) / 1024.0;
        push(
            &mut rows,
            Row::ok(
                "видеокарта",
                format!(
                    "{:.1} из {:.0} ГБ занято",
                    gb(gpu.used_mb),
                    gb(gpu.total_mb)
                ),
            ),
        );
    } else {
        push(
            &mut rows,
            Row::skip("видеокарта", "nvidia-smi не отвечает — проверка пропущена"),
        );
    }

    // ── Секция 5: полный режим — задачи в очередь (ждут ▶ владельца) ──
    if full {
        run_full_enqueues(settings_path, only, &mut rows, &push);
    }

    finish(&settings, &rows)
}

type SectionCheck = fn(&Settings) -> Result<String, String>;

/// Порт C# `LabTest` (SelfTest.cs:150–170): битый cases.json → пусто,
/// кандидаты разбираются, откат возвращает последний бэкап.
fn lab_test(_settings: &Settings) -> Result<String, String> {
    let dir = temp_dir("lab");
    std::fs::write(
        dir.join("settings.json"),
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let app = dir.join("data");
    let prompts = app.join("prompts");
    let cand_dir = app.join("labs").join("prompts");
    std::fs::create_dir_all(&prompts).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&cand_dir).map_err(|e| e.to_string())?;
    std::fs::write(prompts.join("image.md"), "текущий").map_err(|e| e.to_string())?;
    std::fs::write(cand_dir.join("image.v9.md"), "кандидат").map_err(|e| e.to_string())?;
    let facade = studio_api::read::open_app(&dir.join("settings.json"));
    let candidates = facade.lab_candidates();
    check(
        candidates.len() == 1
            && candidates[0].name == "image.v9"
            && candidates[0].target == "image.md",
        "кандидат image.v9.md разобран неверно",
    )?;
    let cases_path = app.join("labs").join("cases.json");
    std::fs::write(&cases_path, "[{\"id\":\"x\"}, 42, \"строка\"]").map_err(|e| e.to_string())?;
    check(
        facade.lab_cases().len() == 1,
        "битый cases.json: не-объекты не отфильтрованы",
    )?;
    std::fs::write(&cases_path, "{битый").map_err(|e| e.to_string())?;
    check(
        facade.lab_cases().is_empty(),
        "битый cases.json: не пустой список",
    )?;
    let backup_dir = app.join("labs").join("backups");
    std::fs::create_dir_all(&backup_dir).map_err(|e| e.to_string())?;
    std::fs::write(backup_dir.join("image.md.20260101-000000.bak"), "давний")
        .map_err(|e| e.to_string())?;
    std::fs::write(
        backup_dir.join("image.md.20260102-000000.bak"),
        "предыдущий",
    )
    .map_err(|e| e.to_string())?;
    facade.lab_rollback("image.v9")?;
    let restored = std::fs::read_to_string(prompts.join("image.md")).map_err(|e| e.to_string())?;
    check(restored == "предыдущий", "откат вернул не последний бэкап")?;
    check(
        facade.lab_rollback("nope.md").is_err(),
        "откат без бэкапа принят",
    )?;
    Ok(
        "кандидаты и цели, битый cases.json → пусто, откат — последний бэкап, без бэкапа — ошибка"
            .to_owned(),
    )
}

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Состояние фикстуры `FilmTest`. Дубль `film.rs` `tests::Fixture` (studio-api:355):
/// cfg(test)-фикстура api видна только внутри api, а прод `run_steps` — настоящий.
struct FilmFixture {
    dir: PathBuf,
    gate: studio_media::VramMutex,
    slow: AtomicBool,
    pause: AtomicBool,
    r1: AtomicUsize,
    r2: AtomicUsize,
    r3: AtomicUsize,
}

/// Один шаг `FilmTest` (`FilmStep`, SelfTest.cs:525–530): a/b держат гейт, c — нет.
struct FilmFakeStep {
    kind: u8,
    dir: PathBuf,
    state: Arc<FilmFixture>,
}

impl FilmFakeStep {
    fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }
    fn outputs(&self) -> Vec<PathBuf> {
        match self.kind {
            0 => vec![self.file("a")],
            1 => vec![self.file("b")],
            _ => vec![self.file("c")],
        }
    }
    fn inputs(&self) -> Vec<PathBuf> {
        match self.kind {
            1 => vec![self.file("a")],
            2 => vec![self.file("b")],
            _ => Vec::new(),
        }
    }
}

impl studio_api::film::FilmStepDef for FilmFakeStep {
    fn name(&self) -> &str {
        match self.kind {
            0 => "a",
            1 => "b",
            _ => "c",
        }
    }
    fn label(&self) -> &str {
        match self.kind {
            0 => "шаг 1",
            1 => "шаг 2",
            _ => "шаг 3",
        }
    }
    fn gpu(&self) -> bool {
        self.kind != 2
    }
    fn weight(&self) -> f64 {
        1.0
    }
    fn done(&self) -> bool {
        studio_api::film::fresh(&self.outputs(), &self.inputs())
    }
    // RPITIT-трейт связывает все заимствования одним 'a; async fn этого не выражает (E0521).
    #[allow(clippy::manual_async_fn)]
    fn run<'a>(
        &'a self,
        report: &'a studio_api::film::ProgressFn<'a>,
        cancel: &'a tokio_util::sync::CancellationToken,
    ) -> impl std::future::Future<Output = Result<(), String>> + 'a {
        async move {
            match self.kind {
                0 => {
                    let count = self.state.r1.fetch_add(1, Ordering::Relaxed) + 1;
                    std::fs::write(self.file("a"), "1").map_err(|e| e.to_string())?;
                    if count == 1 {
                        self.state.pause.store(true, Ordering::Relaxed);
                    }
                    Ok(())
                }
                1 => {
                    self.state.r2.fetch_add(1, Ordering::Relaxed);
                    report("1/2", 0.5);
                    if self.state.slow.load(Ordering::Relaxed) {
                        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
                    }
                    let _ = cancel;
                    std::fs::write(self.file("b"), "2").map_err(|e| e.to_string())?;
                    Ok(())
                }
                _ => {
                    self.state.r3.fetch_add(1, Ordering::Relaxed);
                    std::fs::write(self.file("c"), "3").map_err(|e| e.to_string())?;
                    Ok(())
                }
            }
        }
    }
}

/// Порт C# `FilmTest` (SelfTest.cs:516–552): движок ролика на фиктивных шагах —
/// мягкая пауза после шага 1, «стоп сейчас» посреди шага 2, продолжение без
/// пересчёта готового, готовое не пересчитывается, изменённый вход → пересчёт.
/// Секция 0 синхронна, `run_steps` асинхронен: локальный `Runtime::block_on`.
fn film_test(settings: &Settings) -> Result<String, String> {
    let state = Arc::new(FilmFixture {
        dir: temp_dir("film"),
        gate: studio_media::VramMutex::new(settings.vram_mutex_gb),
        slow: AtomicBool::new(false),
        pause: AtomicBool::new(false),
        r1: AtomicUsize::new(0),
        r2: AtomicUsize::new(0),
        r3: AtomicUsize::new(0),
    });
    let runtime =
        tokio::runtime::Runtime::new().map_err(|e| format!("рантайм FilmTest не поднялся: {e}"))?;
    runtime.block_on(film_scenario(state))
}

/// Асинхронная часть `FilmTest`: пять прогонов `run_steps` по C# SelfTest.cs:533–550.
#[allow(clippy::too_many_lines)] // Линейный сценарий пяти прогонов — порядок и есть проверка (C# FilmTest целиком).
async fn film_scenario(state: Arc<FilmFixture>) -> Result<String, String> {
    use studio_api::film::{FilmRunError, run_steps};
    use studio_queue::StepState;
    use tokio_util::sync::CancellationToken;
    let defs: Vec<FilmFakeStep> = (0_u8..3)
        .map(|kind| FilmFakeStep {
            kind,
            dir: state.dir.clone(),
            state: Arc::clone(&state),
        })
        .collect();
    let mut steps_state: Vec<StepState> = Vec::new();
    let save = |_steps: &[StepState]| {};
    let pause_after = || state.pause.load(Ordering::Relaxed);

    // 1) Мягкая пауза после шага 1 (SelfTest.cs:533).
    let first = run_steps(
        &mut steps_state,
        &defs,
        &save,
        Some(&state.gate),
        &CancellationToken::new(),
        &pause_after,
        None,
    )
    .await;
    check(
        first == Err(FilmRunError::Paused)
            && state.r1.load(Ordering::Relaxed) == 1
            && state.r2.load(Ordering::Relaxed) == 0
            && steps_state
                .first()
                .is_some_and(|step| step.status == "done"),
        "мягкая пауза не встала после шага 1",
    )?;

    // 2) «Стоп сейчас» посреди медленного шага 2 (SelfTest.cs:536–541).
    state.pause.store(false, Ordering::Relaxed);
    state.slow.store(true, Ordering::Relaxed);
    let cancel = CancellationToken::new();
    let canceller = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        canceller.cancel();
    });
    let stopped = run_steps(
        &mut steps_state,
        &defs,
        &save,
        Some(&state.gate),
        &cancel,
        &pause_after,
        None,
    )
    .await;
    check(
        stopped == Err(FilmRunError::Cancelled)
            && steps_state
                .get(1)
                .is_some_and(|step| step.status == "paused")
            && !state.dir.join("b").exists()
            && state.gate.try_lock().is_ok(),
        "«стоп сейчас» не оборвал шаг или не отпустил видеокарту",
    )?;

    // 3) Продолжение без пересчёта готового (SelfTest.cs:543–544).
    state.slow.store(false, Ordering::Relaxed);
    let ran = run_steps(
        &mut steps_state,
        &defs,
        &save,
        Some(&state.gate),
        &CancellationToken::new(),
        &pause_after,
        None,
    )
    .await
    .map_err(|e| e.to_string())?;
    let (r1, r2, r3) = (
        state.r1.load(Ordering::Relaxed),
        state.r2.load(Ordering::Relaxed),
        state.r3.load(Ordering::Relaxed),
    );
    check(
        ran == 2 && r1 == 1 && r2 == 2 && r3 == 1,
        &format!("продолжение пересчитало готовое: шаг 1 — {r1} раз(а), выполнено {ran}"),
    )?;

    // 4) Готовая задача не пересчитывается (SelfTest.cs:545–546).
    let ran = run_steps(
        &mut steps_state,
        &defs,
        &save,
        Some(&state.gate),
        &CancellationToken::new(),
        &pause_after,
        None,
    )
    .await
    .map_err(|e| e.to_string())?;
    check(
        ran == 0 && state.r1.load(Ordering::Relaxed) == 1 && state.r3.load(Ordering::Relaxed) == 1,
        "готовая задача пересчиталась",
    )?;

    // 5) Вход шага 2 новее выхода — шаги 2 и 3 пересчитываются (SelfTest.cs:547–550).
    let input_a = std::fs::OpenOptions::new()
        .write(true)
        .open(state.dir.join("a"))
        .map_err(|e| e.to_string())?;
    input_a
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(60))
        .map_err(|e| e.to_string())?;
    std::fs::remove_file(state.dir.join("c")).map_err(|e| e.to_string())?;
    let ran = run_steps(
        &mut steps_state,
        &defs,
        &save,
        Some(&state.gate),
        &CancellationToken::new(),
        &pause_after,
        None,
    )
    .await
    .map_err(|e| e.to_string())?;
    check(
        ran == 2 && state.r1.load(Ordering::Relaxed) == 1,
        "изменённый вход не пересчитал следующий шаг",
    )?;
    Ok("пауза после шага, «стоп сейчас» посреди шага (видеокарта отпущена), продолжение без пересчёта, изменённый вход → пересчёт".to_owned())
}

fn section0_checks() -> Vec<(&'static str, SectionCheck)> {
    vec![
        ("очередь: диск, группы, пауза", queue_test),
        ("очередь: массовая смена голоса и пауза", bulk_test),
        ("проекты: реестр, проект по теме", projects_test),
        (
            "ролик: пропуск готовых шагов, пауза, стоп сейчас",
            film_test,
        ),
        ("урок: конспект (Lesson.CondenseDoc)", lesson_condense_test),
        (
            "урок: сценарий, демо и props (Lesson.Parse)",
            lesson_parse_test,
        ),
        ("сравнение: пары голосов и наборы картинок", review_test),
        ("3D: уровни детализации попадают в граф Pixal3D", mesh_test),
        (
            "«★ Важно»: автоуборка трогает только просроченное без штампа",
            keep_test,
        ),
        (
            "3D «Доработать»: находит промпт, концепт, сырой меш и советы по отчёту",
            refine_test,
        ),
        ("телеметрия: типы сбоев по тексту", telemetry_test),
        ("песочница: кандидаты, cases и откат бэкапа", lab_test),
        (
            "аудит C1: рецепт без key пропускается, остальные грузятся",
            audit_c1_test,
        ),
        (
            "аудит C2: путь с разделителем (output-old ≠ output)",
            audit_c2_test,
        ),
        ("аудит C4: тихий ноль .wav = ошибка", audit_c4_test),
        (
            "аудит C6: Reviews.Prune очищает удалённые файлы из открытых ревью",
            audit_c6_test,
        ),
        (
            "N6: промпт проекта важнее общего app\\prompts",
            n6_target_test,
        ),
        ("N6: promote привязан к SHA-256 кандидата", n6_promote_test),
        ("N6: история запусков — mode и один kind", n6_telemetry_test),
        ("N3: у записи без файлов есть причина", n3_test),
    ]
}

/// Итог: консоль + `logs\selftest.md` (C# SelfTest.cs:119–126).
fn finish(settings: &Settings, rows: &[Row]) -> i32 {
    use std::fmt::Write as _;
    let failed = rows.iter().filter(|r| !r.ok && !r.skipped).count();
    let skipped = rows.iter().filter(|r| r.skipped).count();
    let verdict = if failed == 0 {
        if skipped > 0 {
            format!("**Всё в порядке, {skipped} проверка(и) пропущено (окружение).**")
        } else {
            "**Всё в порядке.**".to_owned()
        }
    } else {
        format!("**Проблем: {failed}.**")
    };
    let mut md = format!(
        "# Самотест ais — {}\n\n{verdict} Режим: {}.\n\n| | Проверка | Подробно | Время |\n|---|---|---|---|\n",
        stamp_now(),
        "по доменам (без генераций)"
    );
    for row in rows {
        let mark = if row.skipped {
            "⏭"
        } else if row.ok {
            "✅"
        } else {
            "❌"
        };
        let _ = writeln!(
            md,
            "| {mark} | {} | {} |  |",
            row.what,
            row.detail.replace('|', "/")
        );
    }
    let report = settings.log_dir().join("selftest.md");
    let _ = std::fs::create_dir_all(settings.log_dir());
    let _ = std::fs::write(&report, md);
    let summary = if failed == 0 {
        if skipped > 0 {
            format!("ВСЁ OK ({skipped} пропущено)")
        } else {
            "ВСЁ OK".to_owned()
        }
    } else {
        format!("ПРОБЛЕМ: {failed}")
    };
    println!("\n{summary} — отчёт {}", report.display());
    i32::from(failed > 0)
}

fn sample_job(recipe: studio_core::Recipe, topic: &str, idea: &str) -> studio_core::BuiltJob {
    studio_core::BuiltJob {
        recipe,
        topic: topic.to_owned(),
        aspect: "16:9".to_owned(),
        count: 1,
        duration: 5,
        takes: 1,
        detail: String::new(),
        size_cm: 0.0,
        raw_mesh: None,
        refine: false,
        brand: false,
        idea: idea.to_owned(),
        image: None,
        seed: None,
        voice_instruct: None,
        voice_args: Vec::new(),
        voice_name: None,
        stress: None,
        project_id: None,
        style: None,
        output_root: None,
        prompt_override: None,
        vary: 1,
        name: "gen".to_owned(),
        extra: String::new(),
        project: None,
        min_scenes: 0,
        max_scenes: 0,
    }
}

#[allow(clippy::too_many_lines)]
fn queue_test(_settings: &Settings) -> Result<String, String> {
    use studio_core::Engine;
    use studio_queue::{JobQueue, MoveDir};
    let dir = temp_dir("queue");
    let file = dir.join("queue.json");
    let recipe = studio_core::Recipe {
        key: "text".to_owned(),
        engine: Engine::None,
        ..studio_core::Recipe::default()
    };
    let restore = |payload: &serde_json::Value| {
        Ok(sample_job(
            recipe.clone(),
            payload
                .get("topic")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("T"),
            payload
                .get("text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(""),
        ))
    };
    let q = JobQueue::default_with_file(file.clone());
    q.reset_for_test();
    q.load(&restore).map_err(|e| e.to_string())?;
    let add = |text: &str, group: &str, auto: bool| -> String {
        let payload = serde_json::json!({ "recipe": "text", "topic": "T", "text": text });
        q.add(
            Some(sample_job(recipe.clone(), "T", text)),
            "raw".to_owned(),
            payload,
            group.to_owned(),
            auto,
            "2026-01-01T00:00:00".to_owned(),
        )
        .map_err(|e| e.to_string())
        .expect("add")
        .id
    };
    let a1 = add("a1", "A", false);
    let a2 = add("a2", "A", false);
    let b1 = add("b1", "B", false);
    check(
        q.next_runnable().is_none(),
        "пакетная задача стартовала без ▶",
    )?;
    let c1 = add("c1", "C", true);
    check(
        q.next_runnable().is_some_and(|it| it.id == c1),
        "одиночная генерация не стартовала сразу",
    )?;
    q.mark_done(&c1).map_err(|e| e.to_string())?;
    q.start(Some("B")).map_err(|e| e.to_string())?;
    check(
        q.next_runnable().is_some_and(|it| it.id == b1),
        "▶ группы B не запустил её",
    )?;
    q.pause(Some("B")).map_err(|e| e.to_string())?;
    check(q.next_runnable().is_none(), "⏸ группы не остановил её")?;
    q.start(None).map_err(|e| e.to_string())?;
    check(
        q.next_runnable().is_some_and(|it| it.id == a1),
        "▶ всё — не по порядку",
    )?;
    q.move_item(&b1, MoveDir::Next).map_err(|e| e.to_string())?;
    check(
        q.next_runnable().is_some_and(|it| it.id == b1),
        "«следующей» не сработало",
    )?;
    q.move_item(&b1, MoveDir::Down).map_err(|e| e.to_string())?;
    check(
        q.next_runnable().is_some_and(|it| it.id == a1),
        "↓ не сработало",
    )?;
    q.set_hold(&a1, true).map_err(|e| e.to_string())?;
    check(
        q.next_runnable().is_some_and(|it| it.id == b1),
        "⏸ карточки не снял её с очереди",
    )?;
    let d1 = add("d1", "D", true);
    let picked = q.next_runnable().map(|it| it.id);
    q.cancel(&d1).map_err(|e| e.to_string())?;
    check(
        picked.as_deref() == Some(d1.as_str())
            && !q.try_claim(&d1).map_err(|e| e.to_string())?
            && q.find(&d1).is_some_and(|it| it.status == "cancelled"),
        "отменённая задача всё равно стартовала (TryClaim)",
    )?;
    q.remove(&d1).map_err(|e| e.to_string())?;
    q.resume_item(&a1).map_err(|e| e.to_string())?;
    // Шаги a2 до running (edit только waiting/paused — как C# оперирует напрямую).
    q.edit(std::slice::from_ref(&a2), |it| {
        it.steps = vec![
            studio_queue::StepState {
                name: "script".to_owned(),
                label: String::new(),
                status: "done".to_owned(),
                detail: String::new(),
                sec: 12.0,
                gpu: false,
                file: None,
            },
            studio_queue::StepState {
                name: "voice".to_owned(),
                label: String::new(),
                status: "waiting".to_owned(),
                detail: String::new(),
                sec: 0.0,
                gpu: false,
                file: None,
            },
        ];
        None
    })
    .map_err(|e| e.to_string())?;
    q.mark_running(&a2).map_err(|e| e.to_string())?;
    // «Перезапуск программы»: новый экземпляр на том же файле (reset_for_test
    // в Rust удаляет файл — для перезапуска не годится, в отличие от C#).
    let q = JobQueue::default_with_file(file.clone());
    q.load(&restore).map_err(|e| e.to_string())?;
    check(
        q.snapshot().len() == 4,
        &format!("после перезапуска задач {} из 4", q.snapshot().len()),
    )?;
    let x2 = q.find(&a2).ok_or("a2 потеряна")?;
    check(
        x2.status == "waiting"
            && x2.steps[0].status == "done"
            && x2.steps[1].status == "waiting"
            && (x2.steps[0].sec - 12.0).abs() < f64::EPSILON,
        "шаги идущей задачи не пережили перезапуск",
    )?;
    check(
        !q.running() && q.next_runnable().is_none(),
        "после перезапуска очередь пошла без ▶",
    )?;
    check(
        q.find(&a1).is_some_and(|it| it.group == "A"),
        "группа потерялась",
    )?;
    check(
        Path::new(&format!("{}.bak", file.display())).exists(),
        "нет копии queue.json.bak",
    )?;
    std::fs::write(&file, "{битый").map_err(|e| e.to_string())?;
    let q = JobQueue::default_with_file(file);
    q.load(&restore).map_err(|e| e.to_string())?;
    check(
        q.snapshot().len() == 4,
        &format!(
            "битый queue.json не поднялся из .bak (задач {})",
            q.snapshot().len()
        ),
    )?;
    Ok("▶/⏸ группы и всего, одиночная — сразу, «следующей», ↓, ⏸ карточки, отмена до старта, перезапуск (running→waiting, шаги целы), битый файл → .bak".to_owned())
}

#[allow(
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::too_many_lines
)]
fn bulk_test(settings: &Settings) -> Result<String, String> {
    use studio_queue::{BulkOp, JobQueue, StepState};
    let dir = temp_dir("bulk");
    let file = dir.join("queue.json");
    let (recipes, _) = crate::make::load_recipes_from_disk(settings);
    let facade = studio_api::read::open_app(&settings_path_of(settings));
    let voice = facade
        .voices_list()
        .into_iter()
        .find(|(_, v)| recipes.iter().any(|r| r.key == v.recipe));
    let Some((voice_id, voice)) = voice else {
        return Ok("ПРОПУЩЕНО: в библиотеке нет голоса с подключённым движком".to_owned());
    };
    let film = studio_core::Recipe {
        key: "lesson".to_owned(),
        engine: studio_core::Engine::Film,
        batch: true,
        ..studio_core::Recipe::default()
    };
    let restore = |payload: &serde_json::Value| {
        Ok(sample_job(
            film.clone(),
            payload
                .get("topic")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("T"),
            "x",
        ))
    };
    let q = JobQueue::default_with_file(file);
    q.reset_for_test();
    q.load(&restore).map_err(|e| e.to_string())?;
    let add = |name: &str| -> String {
        let payload =
            serde_json::json!({ "recipe": "lesson", "topic": "T", "name": name, "voiceId": "" });
        q.add(
            Some(sample_job(film.clone(), "T", "x")),
            "local".to_owned(),
            payload,
            "G".to_owned(),
            false,
            "2026-01-01T00:00:00".to_owned(),
        )
        .map_err(|e| e.to_string())
        .expect("add")
        .id
    };
    let a = add("1");
    let b = add("2");
    let c = add("3");
    let d = add("4");
    q.edit(std::slice::from_ref(&b), |it| {
        it.steps.push(StepState {
            name: "voice".to_owned(),
            label: String::new(),
            status: "done".to_owned(),
            detail: String::new(),
            sec: 0.0,
            gpu: false,
            file: None,
        });
        None
    })
    .map_err(|e| e.to_string())?;
    q.mark_running(&c).map_err(|e| e.to_string())?;
    q.mark_done(&d).map_err(|e| e.to_string())?;
    let ids = vec![a.clone(), b.clone(), c.clone(), d, "нет-такого".to_owned()];
    let res = studio_queue::ops::bulk(&q, BulkOp::Voice, &ids, &voice_id, 500)
        .map_err(|e| e.to_string())?;
    check(
        res.changed == 1 && res.skipped.len() == 4,
        &format!(
            "изменено {}, отказов {} (ждали 1 и 4)",
            res.changed,
            res.skipped.len()
        ),
    )?;
    let voice_of = |id: &str| {
        q.find(id).and_then(|it| {
            it.payload
                .get("voiceId")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
        })
    };
    check(
        voice_of(&a).as_deref() == Some(voice_id.as_str())
            && voice_of(&b).is_none()
            && voice_of(&c).is_none(),
        "голос записан не туда",
    )?;
    let hold = studio_queue::ops::bulk(&q, BulkOp::Pause, &[a.clone(), b], "", 500)
        .map_err(|e| e.to_string())?;
    check(
        hold.changed == 2
            && q.find(&a)
                .is_some_and(|it| it.status == "paused" && !it.auto),
        "пауза пачкой не встала",
    )?;
    studio_queue::ops::bulk(&q, BulkOp::Unpause, std::slice::from_ref(&a), "", 500)
        .map_err(|e| e.to_string())?;
    check(
        q.find(&a).is_some_and(|it| it.status == "waiting") && q.next_runnable().is_none(),
        "снятие паузы запустило задачу без ▶",
    )?;
    drop(q);
    let q2 = JobQueue::default_with_file(dir.join("queue.json"));
    q2.reset_for_test();
    q2.load(&restore).map_err(|e| e.to_string())?;
    check(
        q2.find(&a)
            .and_then(|it| {
                it.payload
                    .get("voiceId")
                    .and_then(serde_json::Value::as_str)
                    .map(ToOwned::to_owned)
            })
            .is_some_and(|v| v == voice_id),
        "голос не пережил перезапуск",
    )?;
    Ok(format!(
        "голос «{}»: записан в задачу и в queue.json, идущая/готовая/начитанная/чужой id — отказ с причиной, пауза и снятие паузы не запускают",
        voice.name
    ))
}

fn settings_path_of(settings: &Settings) -> PathBuf {
    // settings.json живёт в data_dir (C#: exe в bin\ → ..\settings.json = app\settings.json).
    // Раньше здесь был AiRoot — load переписывал мусорный D:\AI\settings.json в замороженном корне.
    settings.data_dir().join("settings.json")
}

fn projects_test(settings: &Settings) -> Result<String, String> {
    use studio_core::projects::{self, ProjectBody};
    let loaded = Settings::load(&settings_path_of(settings));
    let reg = match std::fs::read_to_string(loaded.data_dir().join("projects.json")) {
        Ok(text) => match projects::load_registry(Some(&text), &projects::seed(&loaded)) {
            projects::RegistryLoad::FromFile(reg) | projects::RegistryLoad::Seed(reg) => reg,
        },
        Err(_) => projects::seed(&loaded),
    };
    check(
        projects::resolve(&reg, None, "Ponial").id == "ponial",
        "тема Ponial не нашла проект Ponial",
    )?;
    let project = projects::resolve(&reg, None, "Brand/Реклама");
    check(
        project.id == "brand" && projects::brand(Some(&project)),
        "тема Brand не дала проект с брендом",
    )?;
    check(
        projects::resolve(&reg, Some("ponial"), "Project").id == "ponial",
        "явный проект не главнее темы",
    )?;
    let empty_name = ProjectBody {
        name: Some(String::new()),
        ..ProjectBody::default()
    };
    let relative = ProjectBody {
        name: Some("X".to_owned()),
        folder: Some("относительный".to_owned()),
        ..ProjectBody::default()
    };
    check(
        projects::add(&loaded, &reg, &empty_name).is_err()
            && projects::add(&loaded, &reg, &relative).is_err(),
        "кривой проект принят",
    )?;
    Ok("тема → проект, явный проект главнее, пустое имя и относительный путь отклонены".to_owned())
}

#[allow(clippy::too_many_lines)] // Сценарий C# LessonTest одним тестом (SelfTest.cs:554-587).
fn lesson_parse_test(_settings: &Settings) -> Result<String, String> {
    // Lesson.ProjectFiles (SelfTest.cs:557–562): настоящий обход temp-проекта —
    // Program.cs с табами, файлы в bin/ и obj/ исключены, таб → пробелы.
    let dir = temp_dir("lesson-src");
    std::fs::write(
        dir.join("Program.cs"),
        "var counter = 0;\nRunParallel(() => counter++);\n\nvar gate = new Lock();\nlock (gate)\n{\n\tcounter++;\n}\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("obj")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("obj").join("Gen.cs"), "// не берётся").map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir.join("bin")).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("bin").join("Skip.cs"), "// не берётся").map_err(|e| e.to_string())?;
    std::fs::write(
        dir.join("settings.json"),
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let facade = studio_api::read::open_app(&dir.join("settings.json"));
    let files = facade.lesson_project_files(Some(&dir));
    check(
        files.len() == 1
            && files.first().is_some_and(|file| {
                file.rel == "Program.cs"
                    && file
                        .lines
                        .get(6)
                        .is_some_and(|line| line == "    counter++;")
            }),
        "файлы проекта: bin/obj не исключены или табуляция не заменена",
    )?;
    // Lesson.Parse/DemoLines/Props (SelfTest.cs:563-587): ссылки, транслит, кадры — без модели.
    let answer = serde_json::json!({
        "title": "Тест",
        "scenes": [
            { "type": "code", "voice": "Счётчик увеличивают сразу несколько потоков.",
              "caption": "counter++", "title": "", "file": "Program.cs", "from": 1, "to": 2,
              "highlight": [2, 9], "focus": "counter++", "file2": "", "from2": 0, "to2": 0,
              "highlight2": [], "demo": "", "diagram": "", "labels": [], "values": [] },
            { "type": "compare", "voice": "Слева без замка, справа под lock.",
              "caption": "было / стало", "title": "", "file": "Program.cs", "from": 2, "to": 2,
              "highlight": [], "focus": "", "file2": "Other.cs", "from2": 1, "to2": 3,
              "highlight2": [], "demo": "", "diagram": "", "labels": [], "values": [] },
            { "type": "output", "voice": "Запускаем и видим потери.",
              "caption": "вывод", "title": "", "file": "", "from": 0, "to": 0,
              "highlight": [], "focus": "5", "file2": "", "from2": 0, "to2": 0,
              "highlight2": [], "demo": "bad", "diagram": "", "labels": [], "values": [] },
            { "type": "recap", "voice": "Запомним главное.",
              "caption": "итог", "title": "Итог", "file": "", "from": 0, "to": 0,
              "highlight": [], "focus": "", "file2": "", "from2": 0, "to2": 0,
              "highlight2": [], "demo": "", "diagram": "",
              "labels": ["Одна переменная — Interlocked", "Несколько полей — lock", "Без await внутри"],
              "values": [] }
        ]
    })
    .to_string();
    let (_strict_script, problems) =
        studio_core::lesson::parse_script(&answer, &files, true, 4, 4, true);
    check(
        problems.iter().any(|p| p.contains("латиница"))
            && problems.iter().any(|p| p.contains("Other.cs"))
            && problems.iter().any(|p| p.contains("сцен 3"))
            && problems.len() == 3,
        &format!(
            "проверка не заметила латиницу или неверный файл: {}",
            problems.join("; ")
        ),
    )?;
    let (script, _) = studio_core::lesson::parse_script(&answer, &files, true, 4, 4, false);
    let script = script.ok_or_else(|| "второй ответ не починен".to_string())?;
    check(script.scenes.len() == 4, "второй ответ не починен")?;
    let code_lines: Vec<String> = script.scenes[0]["code"]["lines"]
        .as_array()
        .expect("code lines")
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(ToOwned::to_owned)
        .collect();
    check(
        code_lines == ["var counter = 0;", "RunParallel(() => counter++);"]
            && script.scenes[0]["code"]["highlight"]
                .as_array()
                .is_some_and(|items| items.len() == 1),
        "код вырезан не дословно или подсветка вне диапазона",
    )?;
    let voice2 = script.scenes[1]["voice"].as_str().unwrap_or("");
    check(
        script.scenes[1]["type"] == "title" && !voice2.chars().any(|c| c.is_ascii_alphabetic()),
        "сцена с неверной ссылкой не стала заголовком или латиница осталась",
    )?;
    check(
        script.scenes[3]["labels"]
            .as_array()
            .is_some_and(|labels| labels.len() == 3),
        "пункты итога потерялись",
    )?;
    let bad = studio_core::lesson::demo_lines(
        "═════\n  lock\n═════\n── [bad] без lock ──\n  Ожидали 10\n  ✗ Потеряно 5\n",
    );
    let kinds: Vec<&str> = bad
        .iter()
        .filter_map(|line| line["kind"].as_str())
        .collect();
    check(
        kinds == ["header", "section", "info", "bad"],
        "разметка вывода демо",
    )?;
    let film = studio_core::lesson::to_json(&script, "test", "2026-01-01T00:00:00");
    let demo = serde_json::json!({ "bad": bad, "good": [] });
    let props = studio_core::lesson::props(
        &film,
        "T/L",
        Some(&[
            (0.0, 3.0, 2.5),
            (3.0, 2.0, 1.5),
            (5.0, 2.0, 1.5),
            (7.0, 3.0, 2.5),
        ]),
        Some(&demo),
    );
    check(
        props["durationInFrames"] == 300
            && props["scenes"][1]["from"] == 90
            && props["chapters"].as_array().is_some_and(|ch| ch.len() == 1),
        "props шаблона: кадры или главы посчитаны неверно",
    )?;
    Ok("файлы проекта без bin/obj, код дословно, неверный файл → заголовок, латиница → транслит, вывод демо размечен, props 300 кадров".to_owned())
}

fn lesson_condense_test(_settings: &Settings) -> Result<String, String> {
    // Lesson.CondenseDoc (SelfTest.cs:455-462): длинный конспект сжат с сохранением
    // заголовков и сценария; короткий неизменён.
    let mut doc = String::from("# Урок\n\n");
    for i in 1..=12 {
        use std::fmt::Write as _;
        write!(doc, "## Раздел {i}\n\n").expect("строка заголовка");
        let paragraphs: Vec<String> = (0..20).map(|_| "я".repeat(380)).collect();
        doc.push_str(&paragraphs.join("\n\n"));
        doc.push_str("\n\n");
    }
    doc.push_str("## Сценарий для видео\n\nКОНЕЦ-СЦЕНАРИЯ\n");
    let cut = studio_core::lesson::condense_doc(&doc);
    let char_len = |text: &str| text.chars().count();
    check(
        char_len(&doc) > 60_000
            && char_len(&cut) < 30_000
            && cut.contains("КОНЕЦ-СЦЕНАРИЯ")
            && cut.contains("## Раздел 12"),
        &format!("конспект: {} → {}", char_len(&doc), char_len(&cut)),
    )?;
    check(
        studio_core::lesson::condense_doc("коротко") == "коротко",
        "короткий конспект изменён",
    )?;
    Ok(format!(
        "конспект {} → {} знаков, заголовки и сценарий сохранены",
        char_len(&doc),
        char_len(&cut)
    ))
}

#[allow(clippy::too_many_lines)]
fn review_test(_settings: &Settings) -> Result<String, String> {
    use serde_json::json;
    let dir = temp_dir("reviews");
    let media = dir.join("media");
    std::fs::create_dir_all(&media).map_err(|e| e.to_string())?;
    let f = |name: &str| -> String {
        let path = media.join(name);
        std::fs::write(&path, [1, 2, 3]).expect("медиа");
        path.to_string_lossy().into_owned()
    };
    std::fs::write(
        dir.join("settings.json"),
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let facade = studio_api::read::open_app(&dir.join("settings.json"));
    // 1. Пары.
    let pid = facade
        .review_create(json!({
            "title": "голоса",
            "pairs": [{"a": {"label": "A", "path": f("a.wav")}, "b": {"label": "B", "path": f("b.wav")}}]
        }))
        .map_err(|e| e.to_string())?;
    facade
        .review_set_pair(&pid, 0, &json!({"verdict": "b", "comment": "мягче"}))
        .map_err(|e| e.to_string())?;
    check(
        facade
            .review_set_pair(&pid, 0, &json!({"verdict": "c"}))
            .is_err(),
        "пары: неизвестный вердикт пары принят",
    )?;
    check(
        facade
            .review_decide(&pid, &json!({"decision": "approve-c"}))
            .is_err(),
        "пары: неизвестное решение принято",
    )?;
    facade
        .review_decide(&pid, &json!({"decision": "approve-b", "approved": "B"}))
        .map_err(|e| e.to_string())?;
    let pr = facade.review_detail(&pid).map_err(|e| e.to_string())?;
    check(
        pr["status"] == json!("done") && pr["tally"]["b"] == json!(1),
        "пары: итог не посчитан",
    )?;
    check(
        facade.review_allows(&f("a.wav")),
        "пары: файл пары не пускается в окно",
    )?;
    // 2. Набор: файл, папка с генерацией (свежий), пустая папка.
    let gen_dir = media.join("g01");
    std::fs::create_dir_all(&gen_dir).map_err(|e| e.to_string())?;
    let empty = media.join("g02");
    std::fs::create_dir_all(&empty).map_err(|e| e.to_string())?;
    let id = facade
        .review_create(json!({
            "title": "картинки", "kind": "image", "scale": 5,
            "items": [
                {"id": "01", "label": "раз", "path": f("01.png"), "link": f("01.html")},
                {"id": "02", "label": "два", "path": f("02.png")},
                {"id": "g01", "label": "ген", "path": gen_dir.to_string_lossy(), "prompt": "кафе"},
                {"id": "g02", "label": "ждёт", "path": empty.to_string_lossy()}
            ]
        }))
        .map_err(|e| e.to_string())?;
    std::fs::write(gen_dir.join("old.png"), [1]).map_err(|e| e.to_string())?;
    let fresh = gen_dir.join("new.png");
    std::fs::write(&fresh, [1]).map_err(|e| e.to_string())?;
    let listed = facade.review_detail(&id).map_err(|e| e.to_string())?;
    let its = listed["items"].as_array().expect("items");
    check(
        its[2]["file"] == json!(fresh.to_string_lossy()),
        "набор: папка не показывает самый свежий файл",
    )?;
    check(
        its[3]["file"].is_null(),
        "набор: пустая папка должна ждать файла",
    )?;
    check(
        its[0]["kind"] == json!("image"),
        "набор: вид элемента не определён",
    )?;
    check(
        facade.review_allows(&fresh.to_string_lossy()) && facade.review_allows(&f("01.html")),
        "набор: файл из папки/ссылка не пускается в окно",
    )?;
    check(
        !facade.review_allows(&dir.join("чужой.png").to_string_lossy()),
        "набор: окно пускает файл вне запросов",
    )?;
    facade
        .review_set_item(
            &id,
            "01",
            &json!({"rating": 5, "verdict": "take", "tags": ["для ролика", "для ролика", " "]}),
        )
        .map_err(|e| e.to_string())?;
    facade
        .review_set_item(
            &id,
            "02",
            &json!({"rating": 3, "verdict": "improve", "how": "теплее свет"}),
        )
        .map_err(|e| e.to_string())?;
    facade
        .review_set_item(&id, "g01", &json!({"verdict": "no", "comment": "пёстро"}))
        .map_err(|e| e.to_string())?;
    facade
        .review_set_item(&id, "g01", &json!({"comment": serde_json::Value::Null}))
        .map_err(|e| e.to_string())?;
    check(
        facade
            .review_set_item(&id, "01", &json!({"rating": 6}))
            .is_err(),
        "набор: оценка вне шкалы принята",
    )?;
    check(
        facade
            .review_set_item(&id, "01", &json!({"verdict": "maybe"}))
            .is_err(),
        "набор: неизвестный вердикт принят",
    )?;
    let o = facade.review_detail(&id).map_err(|e| e.to_string())?;
    check(
        o["items"][0]["tags"]
            .as_array()
            .is_some_and(|t| t.len() == 1),
        "набор: теги не очищены",
    )?;
    check(
        o["items"][2]["comment"].is_null(),
        "набор: пустой комментарий не стёрт",
    )?;
    // #74 (SelfTest.cs:374): показной (resolve в detail) «file» не должен
    // попадать в сырой файл запроса — SetItem пишет документ как есть с диска.
    let raw_path = dir.join("data").join("reviews").join(format!("{id}.json"));
    let raw_text = std::fs::read_to_string(&raw_path).map_err(|e| e.to_string())?;
    let raw: serde_json::Value = serde_json::from_str(&raw_text).map_err(|e| e.to_string())?;
    check(
        raw["items"][2]
            .get("file")
            .is_none_or(serde_json::Value::is_null),
        "набор: показной «file» попал в файл запроса",
    )?;
    // 3. Викторина.
    for (a, b, winner) in [
        ("01", "02", "a"),
        ("02", "01", "b"),
        ("01", "g01", "both-bad"),
        ("g01", "02", "equal"),
    ] {
        facade
            .review_match(&id, &json!({"a": a, "b": b, "winner": winner}))
            .map_err(|e| e.to_string())?;
    }
    let o = facade.review_detail(&id).map_err(|e| e.to_string())?;
    let rk = o["ranking"].as_array().expect("ranking");
    check(
        rk[0]["id"] == json!("01") && rk[0]["wins"] == json!(2) && rk[0]["bothBad"] == json!(1),
        "викторина: первым должен быть 01 с двумя победами",
    )?;
    check(
        rk.last().is_some_and(|last| last["id"] == json!("02")),
        "викторина: последним должен быть 02",
    )?;
    let after = facade
        .review_match(&id, &json!({"undo": true}))
        .map_err(|e| e.to_string())?;
    check(
        after["matches"] == json!(3),
        "викторина: отмена ответа не сработала",
    )?;
    check(
        facade
            .review_match(&id, &json!({"a": "01", "b": "01", "winner": "a"}))
            .is_err(),
        "викторина: пара из одного элемента принята",
    )?;
    // 4. Итог.
    check(
        facade
            .review_decide(&id, &json!({"decision": "take"}))
            .is_err(),
        "набор: чужое решение принято",
    )?;
    facade
        .review_decide(&id, &json!({"decision": "done", "comment": "ок"}))
        .map_err(|e| e.to_string())?;
    let o = facade.review_detail(&id).map_err(|e| e.to_string())?;
    let sum = &o["summary"];
    check(o["status"] == json!("done"), "набор: итог не записан")?;
    check(
        sum["take"].as_array().is_some_and(|a| a.len() == 1)
            && sum["improve"][0]["how"] == json!("теплее свет")
            && sum["no"].as_array().is_some_and(|a| a.len() == 1)
            && sum["unmarked"] == json!(1),
        "набор: сводка неверна",
    )?;
    let avg = sum["avgRating"].as_f64().unwrap_or(-1.0);
    check((avg - 4.0).abs() < 0.01, "набор: средняя оценка неверна")?;
    check(
        facade.review_create(json!({"title": "пусто"})).is_err(),
        "запрос без pairs и items принят",
    )?;
    // 5. Одновременные записи — ни одна не теряется (Р20): потоки на том же фасаде.
    let many: Vec<serde_json::Value> = (1..=24)
        .map(|k| json!({"id": format!("m{k:02}"), "path": f("01.png")}))
        .collect();
    let cid = facade
        .review_create(json!({"title": "гонка", "items": many}))
        .map_err(|e| e.to_string())?;
    let facade = Arc::new(facade);
    let mut handles = Vec::new();
    for k in 1..=24usize {
        let facade = Arc::clone(&facade);
        let cid = cid.clone();
        handles.push(std::thread::spawn(move || {
            facade
                .review_set_item(&cid, &format!("m{k:02}"), &json!({"rating": 1 + (k % 5)}))
                .map_err(|e| e.to_string())?;
            if k % 3 == 0 {
                facade
                    .review_match(
                        &cid,
                        &json!({"a": format!("m{k:02}"), "b": format!("m{:02}", k - 1), "winner": "a"}),
                    )
                    .map_err(|e| e.to_string())?;
            }
            Ok::<(), String>(())
        }));
    }
    for handle in handles {
        handle
            .join()
            .map_err(|_| "поток записи упал".to_owned())??;
    }
    let co = facade.review_detail(&cid).map_err(|e| e.to_string())?;
    let lost = co["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|x| x.get("rating").is_none_or(serde_json::Value::is_null))
        .count();
    let lost_m = 8usize.saturating_sub(co["matches"].as_array().map_or(0, Vec::len));
    check(
        lost == 0 && lost_m == 0,
        &format!(
            "набор: одновременные записи теряются — оценок {lost} из 24, ответов викторины {lost_m} из 8"
        ),
    )?;
    Ok("пары: итог A/B; набор: оценка, вердикт, теги, папка → свежий файл, викторина Эло с отменой, одновременные записи, сводка для агента; вердикты и решения — из фиксированных списков".to_owned())
}

fn telemetry_test(_settings: &Settings) -> Result<String, String> {
    for (msg, expected) in [
        ("CUDA out of memory. Tried to allocate 12.00 GiB", "oom"),
        (
            "CUDA error: an illegal memory access was encountered",
            "node",
        ),
        ("Ошибка в ComfyUI: KSampler", "node"),
        ("websocket connection reset by peer", "disconnected"),
        ("ComfyUI отверг воркфлоу: value not in list", "reject"),
        ("Ollama не отвечает", "llm"),
        ("модель не найдена в списке", "llm"),
        ("нет места на диске D:", "disk"),
        (
            "ComfyUI молчал 20 мин без сообщений — прогон зависший",
            "timeout",
        ),
        ("что-то совсем другое", "other"),
    ] {
        let got = studio_core::telemetry::kind(msg);
        check(
            got == expected,
            &format!("«{msg}» определён как {got} вместо {expected}"),
        )?;
    }
    Ok(
        "OOM ≠ сбой ноды, обрыв ≠ переписчик, диск раньше переписчика, тишина прогона — timeout"
            .to_owned(),
    )
}

fn audit_c1_test(_settings: &Settings) -> Result<String, String> {
    let loaded = studio_core::load::load_recipes(
        r#"[{"key":"ok1","engine":"comfy"}, {"engine":"comfy"}, {"key":"ok2","engine":"tts"}]"#,
    );
    check(
        loaded.recipes.len() == 2,
        "рецепт без key не пропущен или лишние потеряны",
    )?;
    check(
        loaded.broken.iter().any(|b| b.why.contains("нет key")),
        "причина «нет key» не записана",
    )?;
    Ok("рецепт без key → broken, остальные грузятся".to_owned())
}

fn audit_c2_test(_settings: &Settings) -> Result<String, String> {
    check(
        !studio_core::sandbox::under("D:\\AI\\output", Path::new("D:\\AI\\output-old\\x.png")),
        "output-old посчитано внутри output",
    )?;
    check(
        studio_core::sandbox::under("D:\\AI\\output", Path::new("D:\\AI\\output\\x.png")),
        "файл внутри output не признан своим",
    )?;
    Ok("путь с разделителем: output-old ≠ output".to_owned())
}

fn audit_c4_test(_settings: &Settings) -> Result<String, String> {
    check(
        studio_media::tts::zero_wav(0, 2, 100),
        "тихий ноль .wav не ошибка",
    )?;
    check(
        !studio_media::tts::zero_wav(1, 2, 100),
        "настоящий .wav — не ошибка",
    )?;
    Ok("тихий ноль .wav = ошибка".to_owned())
}

fn audit_c6_test(_settings: &Settings) -> Result<String, String> {
    let dir = temp_dir("prune");
    std::fs::write(
        dir.join("settings.json"),
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let facade = studio_api::read::open_app(&dir.join("settings.json"));
    let rid = facade
        .review_create(serde_json::json!({
            "title": "удаление",
            "items": [
                {"id": "01", "label": "жив", "path": "keep.png"},
                {"id": "02", "label": "мёртв", "path": "gone.png"}
            ]
        }))
        .map_err(|e| e.to_string())?;
    facade
        .review_prune(&[studio_core::sandbox::full_path("gone.png")
            .to_string_lossy()
            .into_owned()])
        .map_err(|e| e.to_string())?;
    let doc = facade.review_detail(&rid).map_err(|e| e.to_string())?;
    let ids: Vec<String> = doc["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|it| {
            it.get("id")
                .and_then(serde_json::Value::as_str)
                .map(ToOwned::to_owned)
        })
        .collect();
    check(
        ids == vec!["01".to_owned()],
        "мёртвый элемент не вычищен из открытого ревью",
    )?;
    Ok("Reviews.Prune очищает удалённые файлы из открытых ревью".to_owned())
}

fn n3_test(_settings: &Settings) -> Result<String, String> {
    use serde_json::json;
    check(
        studio_core::telemetry::no_files_note(&json!({"files": [], "error": "boom"}))
            == "сбой — файлов нет",
        "N3: сбой без файлов не объяснён",
    )?;
    check(
        !studio_core::telemetry::is_run(&json!({"text": "подготовленный"})),
        "N3: prep.json посчитан запуском",
    )?;
    check(
        studio_core::telemetry::is_run(&json!({"recipe": "photo"})),
        "N3: запуск с рецептом не признан запуском",
    )?;
    Ok("у записи без файлов есть причина; *.prep.json — не запуск".to_owned())
}

fn mesh_test(settings: &Settings) -> Result<String, String> {
    let (recipes, _) = crate::make::load_recipes_from_disk(settings);
    let Some(recipe) = recipes
        .iter()
        .find(|r| r.engine == studio_core::Engine::Mesh)
    else {
        return Ok("ПРОПУЩЕНО: рецепта 3D нет".to_owned());
    };
    check(
        !recipe.levels.is_empty() && recipe.workflow.is_some() && recipe.post_script.is_some(),
        "у рецепта 3D нет уровней, графа или скрипта Blender",
    )?;
    let base = match &recipe.plugin_dir {
        Some(dir) => PathBuf::from(dir),
        None => settings.data_dir(),
    };
    let wf_path =
        studio_core::recipe::resolve_recipe_path(recipe.workflow.as_deref().expect("граф"), &base);
    let wf_text = std::fs::read_to_string(&wf_path).map_err(|e| e.to_string())?;
    let input_of = |wf: &serde_json::Map<String, serde_json::Value>,
                    class: &str,
                    field: &str|
     -> serde_json::Value {
        wf.values()
            .find(|node| node.get("class_type").and_then(serde_json::Value::as_str) == Some(class))
            .and_then(|node| node.get("inputs"))
            .and_then(|inputs| inputs.get(field))
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    };
    let expand = |raw: &str, level: &studio_core::MeshLevel| -> String {
        let aspect_ltx = match "16:9" {
            "9:16" => "9:16 (Portrait Widescreen)",
            "1:1" => "1:1 (Square)",
            "4:5" => "3:4 (Portrait Standard)",
            _ => "16:9 (Widescreen)",
        };
        raw.replace("{faces}", &level.faces.to_string())
            .replace("{tex}", &level.tex.to_string())
            .replace("{aspect}", "16:9")
            .replace("{duration}", "5")
            .replace(concat!("{aspect", "_ltx}"), aspect_ltx)
    };
    for (key, level) in &recipe.levels {
        let mut wf =
            studio_core::workflow_patch::parse_workflow(&wf_text).map_err(|e| e.to_string())?;
        for (k, v) in &recipe.set {
            studio_core::workflow_patch::set_by_title(&mut wf, k, &expand(v, level))
                .map_err(|e| e.to_string())?;
        }
        studio_core::workflow_patch::set_image(&mut wf, "probe.png").map_err(|e| e.to_string())?;
        check(
            input_of(&wf, "DecimateMesh", "target_face_count").as_i64()
                == Some(i64::from(level.faces)),
            &format!("уровень {key}: грани не дошли до DecimateMesh"),
        )?;
        check(
            input_of(&wf, "BakeNormalMapFromMesh", "resolution").as_i64()
                == Some(i64::from(level.tex)),
            &format!("уровень {key}: текстура не дошла до запекания нормали"),
        )?;
        check(
            input_of(&wf, "LoadImage", "image").as_str() == Some("probe.png"),
            "картинка не дошла до LoadImage",
        )?;
        check(
            input_of(&wf, "RemeshMesh", "sign_mode.drop_inverted_components").as_bool()
                == Some(true),
            "RemeshMesh: drop_inverted_components выключен",
        )?;
        let band = input_of(&wf, "RemeshMesh", "band").as_f64().unwrap_or(0.0);
        let res = input_of(&wf, "RemeshMesh", "resolution")
            .as_f64()
            .unwrap_or(0.0);
        check(
            band * 512.0 >= 4.0 * res,
            "RemeshMesh: полоса уже 4/512 габарита",
        )?;
    }
    let default_key = recipe
        .default_level
        .as_deref()
        .unwrap_or_else(|| recipe.levels.keys().next().map_or("", String::as_str));
    Ok(format!(
        "{} треугольников; по умолчанию {default_key}",
        recipe
            .levels
            .values()
            .map(|lv| lv.faces)
            .collect::<Vec<_>>()
            .iter()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// UNIX-секунды сейчас (для `since`/`cleaned`/`returned` в keep.json фикстуры).
fn unix_secs_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Старение файлов фикстуры Keep (адаптация C# `File.SetCreationTime`, SelfTest.cs:256).
///
/// Обоснование: std не ставит creation-time назад, а Rust `born = max(mtime, ctime)`
/// (read.rs:1993) — одним mtime возраст не подделать. Повторяем технику
/// api-теста `keep_stamp_plan_and_autoclean`: pwsh ставит `CreationTime` и
/// `LastWriteTime` на N дней назад; плюс `since` в keep.json (как в C# и api-тесте).
/// Все ассерты исхода при этом — настоящие проверки прода на фасаде.
fn age_files(items: &[(PathBuf, i64)]) -> Result<(), String> {
    // Прямые операторы по файлам (как api-тест): вложенные @() PowerShell сплющивает.
    let statements: Vec<String> = items
        .iter()
        .map(|(path, days)| {
            format!(
                "$item = Get-Item -LiteralPath '{}'; \
                 $item.CreationTime = (Get-Date).AddDays(-{days}); \
                 $item.LastWriteTime = (Get-Date).AddDays(-{days})",
                path.display().to_string().replace('\'', "''"),
            )
        })
        .collect();
    let script = format!("$ErrorActionPreference='Stop'; {}", statements.join("; "));
    let out = std::process::Command::new("pwsh")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .map_err(|e| format!("pwsh не запустился для старения файлов: {e}"))?;
    check(
        out.status.success(),
        &format!(
            "старение файлов фикстуры не удалось: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ),
    )
}

/// Один файл фикстуры Keep (C# `F`, SelfTest.cs:251–258): создан и поставлен
/// в очередь на старение (`age_files`).
fn keep_fixture_file(
    output: &Path,
    ages: &mut Vec<(PathBuf, i64)>,
    rel: &str,
    age_days: i64,
) -> Result<PathBuf, String> {
    let file = output.join(rel);
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&file, [1_u8, 2, 3]).map_err(|e| e.to_string())?;
    ages.push((file.clone(), age_days));
    Ok(file)
}

/// Порт C# `KeepTest` (SelfTest.cs:245–305): автоуборка на фасаде во временной
/// папке — старое без штампа в `_trash-auto`, штамп/спутники/папка/inputs/голос/
/// очередь целы, возврат — новая неделя, битый реестр — стоп.
#[allow(clippy::too_many_lines)] // Линейный сценарий C# KeepTest целиком: порядок шагов и есть проверка.
fn keep_test(_settings: &Settings) -> Result<String, String> {
    let dir = temp_dir("keep");
    let settings_path = dir.join("settings.json");
    std::fs::write(
        &settings_path,
        format!(
            "{{ \"AiRoot\": \"{}\", \"AutoCleanDays\": 7 }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let settings = Settings::load(&settings_path);
    let data_dir = settings.data_dir();
    let output = settings.output_root();
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let keep_path = data_dir.join("keep.json");
    std::fs::write(
        &keep_path,
        serde_json::json!({ "since": studio_core::keep::format_iso(unix_secs_now() - 30 * 86_400) })
            .to_string(),
    )
    .map_err(|e| e.to_string())?;

    let mut ages: Vec<(PathBuf, i64)> = Vec::new();
    let old = keep_fixture_file(&output, &mut ages, "Images/T/old.png", 10)?;
    keep_fixture_file(&output, &mut ages, "Images/T/_old.json", 10)?;
    let fresh = keep_fixture_file(&output, &mut ages, "Images/T/new.png", 1)?;
    let star = keep_fixture_file(&output, &mut ages, "Images/T/star.png", 10)?;
    let preview = keep_fixture_file(&output, &mut ages, "Images/T/star_preview.png", 10)?;
    let raw = keep_fixture_file(&output, &mut ages, "Images/T/star.raw.glb", 10)?;
    let input = keep_fixture_file(&output, &mut ages, "Images/T/inputs/src.png", 10)?;
    let rec = keep_fixture_file(&output, &mut ages, "Audio/My/inputs/rec.wav", 10)?;
    let take = keep_fixture_file(&output, &mut ages, "Audio/My/run1/x.wav", 10)?;
    let queued = keep_fixture_file(&output, &mut ages, "Images/Q/inq.png", 10)?;
    let house = keep_fixture_file(&output, &mut ages, "3d/H/a.glb", 10)?;
    let lone = keep_fixture_file(&output, &mut ages, "Images/E/sub/e.png", 10)?;

    let facade = studio_api::read::open_app(&settings_path);
    // Вход задачи в очереди защищает реестр (очередь читает план с диска при уборке).
    let queue_file = settings.queue_file();
    if let Some(parent) = queue_file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        &queue_file,
        serde_json::json!({ "items": [{ "image": queued.to_string_lossy() }] }).to_string(),
    )
    .map_err(|e| e.to_string())?;

    let stamped = facade
        .keep_set(&star.to_string_lossy(), true)
        .map_err(|e| e.to_string())?;
    let stamped_dir = facade
        .keep_set(&output.join("3d/H").to_string_lossy(), true)
        .map_err(|e| e.to_string())?;
    check(stamped && stamped_dir, "штамп не ставится")?;
    let outside = dir.join("elsewhere.png");
    std::fs::write(&outside, [1_u8]).map_err(|e| e.to_string())?;
    let outside_stamped = facade
        .keep_set(&outside.to_string_lossy(), true)
        .map_err(|e| e.to_string())?;
    check(!outside_stamped, "штамп ставится вне output")?;

    age_files(&ages)?;
    let result = facade.keep_autoclean();
    check(
        result.get("error").is_none(),
        &format!("уборка упала: {}", result["error"]),
    )?;
    check(
        !old.exists() && !take.exists() && !lone.exists(),
        "просроченное без штампа осталось на месте",
    )?;
    check(
        !output.join("Images/T/_old.json").exists(),
        "отчёт «_имя.json» не ушёл вместе с файлом",
    )?;
    let bin = result
        .get("dir")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("в итоге уборки нет dir: {result}"))?
        .to_owned();
    let bin_dir = PathBuf::from(&bin);
    check(
        bin_dir.join("Images/T/old.png").exists() && bin_dir.join("Images/T/_old.json").exists(),
        "в _trash-auto нет перенесённого — файл пропал",
    )?;
    for (file, why) in [
        (&fresh, "свежий"),
        (&star, "со штампом"),
        (&preview, "спутник _preview"),
        (&raw, "спутник .raw"),
        (&input, "inputs живой темы"),
        (&rec, "запись голоса"),
        (&queued, "вход задачи в очереди"),
        (&house, "в папке со штампом"),
    ] {
        check(
            file.exists(),
            &format!(
                "удалён {why}: {}",
                file.file_name()
                    .map_or_else(|| "?".to_owned(), |n| n.to_string_lossy().into_owned())
            ),
        )?;
    }
    check(
        !output.join("Images/E/sub").exists() && output.join("Images/E").exists(),
        "пустые папки: удалена тема или осталась пустая папка запуска",
    )?;
    let moved = |value: &serde_json::Value| value.get("moved").and_then(serde_json::Value::as_i64);
    check(
        moved(&result) == Some(3),
        &format!("перенесено {} вместо 3", result["moved"]),
    )?;

    // Вернули файл на место через 10 дней после уборки — у него новая неделя.
    std::fs::rename(bin_dir.join("Images/T/old.png"), &old).map_err(|e| e.to_string())?;
    let norm_key = |path: &Path| path.to_string_lossy().replace('\\', "/").to_lowercase();
    let mut store: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&keep_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if !store["cleaned"].is_object() {
        store["cleaned"] = serde_json::json!({});
    }
    if let Some(cleaned) = store["cleaned"].as_object_mut() {
        // Обновляем существующий ключ prod-формы (разделители у плана свои —
        // дубль ключа в cleaned prod не снимет: C# здесь пересекается по строке).
        let key = cleaned
            .keys()
            .find(|k| k.replace('\\', "/").to_lowercase() == norm_key(&old))
            .cloned()
            .unwrap_or_else(|| old.to_string_lossy().into_owned());
        cleaned.insert(
            key,
            serde_json::json!(studio_core::keep::format_iso(unix_secs_now() - 10 * 86_400)),
        );
    }
    std::fs::write(&keep_path, store.to_string()).map_err(|e| e.to_string())?;
    let again = facade.keep_autoclean();
    check(
        moved(&again) == Some(0) && old.exists(),
        "возвращённый позже недели файл снова убран",
    )?;
    let store: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&keep_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let has_key = |section: &str, path: &Path| {
        store
            .get(section)
            .and_then(serde_json::Value::as_object)
            .is_some_and(|obj| {
                obj.keys()
                    .any(|k| k.replace('\\', "/").to_lowercase() == norm_key(path))
            })
    };
    check(
        has_key("returned", &old) && !has_key("cleaned", &old),
        "возврат не записан — на следующей неделе файл вернётся снова и снова",
    )?;
    let mut store = store;
    if let Some(returned) = store
        .get_mut("returned")
        .and_then(serde_json::Value::as_object_mut)
    {
        if let Some(key) = returned
            .keys()
            .find(|k| k.replace('\\', "/").to_lowercase() == norm_key(&old))
            .cloned()
        {
            returned.insert(
                key,
                serde_json::json!(studio_core::keep::format_iso(unix_secs_now() - 8 * 86_400)),
            );
        }
    }
    std::fs::write(&keep_path, store.to_string()).map_err(|e| e.to_string())?;
    let third = facade.keep_autoclean();
    check(
        moved(&third) == Some(1) && !old.exists(),
        "возвращённый файл без штампа живёт вечно",
    )?;
    // Для следующей проверки — обратно свежим запуском (первый old*.png из мусорки).
    let mut back: Vec<PathBuf> = std::fs::read_dir(bin_dir.join("Images/T"))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            name.starts_with("old")
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        })
        .collect();
    back.sort();
    let back = back
        .first()
        .ok_or_else(|| "в _trash-auto нет вернувшегося old*.png".to_string())?
        .clone();
    std::fs::rename(&back, &old).map_err(|e| e.to_string())?;

    // Битый реестр — ничего не трогаем.
    let old2 = keep_fixture_file(&output, &mut ages, "Images/T/old2.png", 10)?;
    age_files(&[(old2.clone(), 10)])?;
    let voices = data_dir.join("voices");
    std::fs::create_dir_all(&voices).map_err(|e| e.to_string())?;
    std::fs::write(voices.join("broken.json"), "{ не json").map_err(|e| e.to_string())?;
    let bad = facade.keep_autoclean();
    check(
        bad.get("error").is_some_and(|e| !e.is_null()) && old2.exists(),
        "битый реестр, а уборка прошла",
    )?;
    Ok(
        "старое без штампа — в _trash-auto, штамп/спутники/папка/inputs/голос/очередь целы, возврат — новая неделя, битый реестр — стоп"
            .to_owned(),
    )
}

/// Порт C# `RefineTest` (SelfTest.cs:207–238): «Доработать» во временной папке
/// по готовому GLB — промпт без вердикта, концепт, сырой меш, уровень, советы.
#[allow(clippy::too_many_lines)] // Линейный сценарий C# RefineTest целиком.
fn refine_test(settings: &Settings) -> Result<String, String> {
    let (recipes, _) = crate::make::load_recipes_from_disk(settings);
    let Some(recipe) = recipes
        .iter()
        .find(|r| r.engine == studio_core::Engine::Mesh && r.levels.len() >= 2)
    else {
        return Ok("ПРОПУЩЕНО: рецепта 3D с уровнями нет".to_owned());
    };
    let (low, level) = recipe
        .levels
        .iter()
        .next()
        .ok_or_else(|| "ПРОПУЩЕНО: рецепта 3D с уровнями нет".to_string())?;
    let dir = temp_dir("refine");
    let settings_path = dir.join("settings.json");
    std::fs::write(
        &settings_path,
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    // Фасад читает рецепты из temp app\recipes.json — кладём настоящий файл с диска,
    // иначе у temp-фасада нет рецепта 3D и refine_info честно вернёт отказ.
    let temp_app = dir.join("data");
    std::fs::create_dir_all(&temp_app).map_err(|e| e.to_string())?;
    let real_recipes = settings.data_dir().join("recipes.json");
    std::fs::copy(&real_recipes, temp_app.join("recipes.json"))
        .map_err(|e| format!("копия рецептов не удалась: {e}"))?;
    let temp_settings = Settings::load(&settings_path);
    let kind_folder = match recipe.kind {
        studio_core::Kind::Images => "Images",
        studio_core::Kind::Videos => "Videos",
        studio_core::Kind::Audio => "Audio",
        studio_core::Kind::ThreeD => "3d",
        studio_core::Kind::Text => "Text",
    };
    let theme_dir = temp_settings.output_root().join(kind_folder).join("Cake");
    let stem = "Pixal3D_three_tier_cake_1102_0127_2";
    let glb = theme_dir.join(format!("{stem}.glb"));
    let inputs = theme_dir.join("inputs");
    std::fs::create_dir_all(&inputs).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(temp_settings.runs_dir()).map_err(|e| e.to_string())?;
    std::fs::write(&glb, [1_u8]).map_err(|e| e.to_string())?;
    std::fs::write(inputs.join(format!("{stem}_concept.png")), [1_u8])
        .map_err(|e| e.to_string())?;
    std::fs::write(inputs.join(format!("{stem}_raw.glb")), [1_u8]).map_err(|e| e.to_string())?;
    std::fs::write(
        theme_dir.join(format!("_{stem}.json")),
        serde_json::json!({
            "budget": { "max_tris": level.faces },
            "tris": level.faces,
            "dims_m": { "width": 1.0, "depth": 0.8, "height": 0.6 },
            "warnings": ["много отдельных кусков (80) — проверь превью: не рассыпался ли предмет"],
        })
        .to_string(),
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        temp_settings.runs_dir().join("run.json"),
        serde_json::json!({
            "files": [glb.to_string_lossy()],
            "prompt": "A three-tier cake.\n\n3D: ok",
        })
        .to_string(),
    )
    .map_err(|e| e.to_string())?;

    let facade = studio_api::read::open_app(&settings_path);
    let info = facade.refine_info(&glb.to_string_lossy());
    check(
        info.get("error").is_none(),
        &format!("отказ на свой GLB: {}", info["error"]),
    )?;
    check(
        info["name"] == "three tier cake" && info["topic"] == "Cake",
        &format!("имя или тема не те: {} / {}", info["name"], info["topic"]),
    )?;
    check(
        info["prompt"] == "A three-tier cake.",
        "промпт прошлого раза не найден или с вердиктом Blender",
    )?;
    check(
        !info["concept"].is_null()
            && !info["raw"].is_null()
            && info["level"] == low.as_str()
            && info["sizeCm"].as_f64() == Some(100.0),
        "концепт, сырой меш, уровень или размер не найдены",
    )?;
    let advice: Vec<&str> = info["advice"].as_array().map_or_else(Vec::new, |items| {
        items.iter().filter_map(serde_json::Value::as_str).collect()
    });
    let advice_set: std::collections::HashSet<&str> = advice.iter().copied().collect();
    check(
        advice_set
            == ["size", "detail", "solid", "light", "color"]
                .into_iter()
                .collect(),
        &format!("советы не те: {}", advice.join(",")),
    )?;
    check(
        info["fromImage"] == false,
        "концепт FLUX принят за свою картинку",
    )?;
    let foreign = facade.refine_info(&dir.join("x.glb").to_string_lossy());
    let empty = facade.refine_info("");
    check(
        foreign.get("error").is_some_and(|e| !e.is_null())
            && empty.get("error").is_some_and(|e| !e.is_null()),
        "GLB вне output или пустой путь не отклонён",
    )?;
    let text = studio_core::refine::compose(
        "торт",
        Some("A cake."),
        "ягоды крупнее",
        &["alone".to_owned(), "nope".to_owned()],
    );
    check(
        text.contains("Было: A cake.")
            && text.contains("Исправить: ягоды крупнее; только сам предмет"),
        "текст для переписчика собран не так",
    )?;
    Ok(format!(
        "«{}», уровень {low}, советы: {}",
        info["name"].as_str().unwrap_or(""),
        advice.join(", ")
    ))
}

/// Порт C# `N6Regression.LabTargetPrefersProjectPrompt` (N6Regression.cs:39–86).
/// Фасад держит снимок реестра с открытия — projects.json перезаписываем и
/// переоткрываем фасад на шаг (как перезапуск окна в C#).
#[allow(clippy::too_many_lines)] // Линейный сценарий C# целиком: пять шагов приоритета цели.
fn n6_target_test(_settings: &Settings) -> Result<String, String> {
    let dir = temp_dir("n6-target");
    let settings_path = dir.join("settings.json");
    std::fs::write(
        &settings_path,
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let settings = Settings::load(&settings_path);
    let data_dir = settings.data_dir();
    let common = data_dir.join("prompts");
    std::fs::create_dir_all(&common).map_err(|e| e.to_string())?;
    let common_file = common.join("image.md");
    std::fs::write(&common_file, "общий").map_err(|e| e.to_string())?;
    let project_dir = |id: &str| -> Result<PathBuf, String> {
        let proj = dir.join(id);
        std::fs::create_dir_all(&proj).map_err(|e| e.to_string())?;
        std::fs::write(proj.join("image.md"), format!("проект {id}")).map_err(|e| e.to_string())?;
        Ok(proj)
    };
    let p1 = project_dir("p1")?;
    let p2 = project_dir("p2")?;
    let p3 = dir.join("p3");
    std::fs::create_dir_all(&p3).map_err(|e| e.to_string())?;

    let write_projects = |active: &str, items: &[(&str, &Path)]| -> Result<(), String> {
        let projects: Vec<serde_json::Value> = items
            .iter()
            .map(|(id, proj)| {
                serde_json::json!({
                    "id": id,
                    "name": id,
                    "promptsDir": proj.to_string_lossy().replace('\\', "/"),
                })
            })
            .collect();
        std::fs::write(
            data_dir.join("projects.json"),
            serde_json::json!({ "active": active, "projects": projects }).to_string(),
        )
        .map_err(|e| e.to_string())
    };
    let norm = |path: &Path| path.to_string_lossy().replace('\\', "/");
    let target_is = |found: Option<PathBuf>, expected: &Path| -> bool {
        found.is_some_and(|path| norm(&path) == norm(expected))
    };

    // 1. Активный проект со своей копией — она и есть цель.
    write_projects("p1", &[("p1", &p1), ("p2", &p2), ("p3", &p3)])?;
    let facade = studio_api::read::open_app(&settings_path);
    check(
        target_is(
            facade.lab_target_path("image.md", None),
            &p1.join("image.md"),
        ),
        "активный проект должен победить общий app\\prompts",
    )?;
    // 2. Явно указанный проект важнее активного.
    check(
        target_is(
            facade.lab_target_path("image.md", Some("p2")),
            &p2.join("image.md"),
        ),
        "явный projectId должен победить активный проект",
    )?;
    // 3. Активный проект без копии — общий файл.
    write_projects("p3", &[("p1", &p1), ("p3", &p3)])?;
    let facade = studio_api::read::open_app(&settings_path);
    check(
        target_is(facade.lab_target_path("image.md", None), &common_file),
        "без копии у проекта цель — общий app\\prompts",
    )?;
    // 4. Общего файла нет, копии у двух проектов — неоднозначно.
    std::fs::remove_file(&common_file).map_err(|e| e.to_string())?;
    write_projects("p3", &[("p1", &p1), ("p2", &p2), ("p3", &p3)])?;
    let facade = studio_api::read::open_app(&settings_path);
    check(
        facade.lab_target_path("image.md", None).is_none(),
        "два владельца промпта должны давать «цель неоднозначна»",
    )?;
    // 5. Остался один владелец — его файл.
    write_projects("p3", &[("p1", &p1), ("p3", &p3)])?;
    let facade = studio_api::read::open_app(&settings_path);
    check(
        target_is(
            facade.lab_target_path("image.md", None),
            &p1.join("image.md"),
        ),
        "единственный владелец должен находиться",
    )?;
    Ok(
        "активный проект > общий app\\prompts; явный проект > активный; два владельца — null"
            .to_owned(),
    )
}

/// Порт C# `N6Regression.LabPromoteBindsToCandidateHash` (N6Regression.cs:90–154)
/// через фасад (сценарий продублирован из api-теста `lab_promote_binds_to_candidate_hash`:
/// selftest — отдельный контур, как `FilmTest`).
#[allow(clippy::too_many_lines)] // Дословный порт сценария N6: promote, журнал, два отказа.
fn n6_promote_test(_settings: &Settings) -> Result<String, String> {
    use studio_api::read::{LabPromoteOutcome, LabRefusal};
    let dir = temp_dir("n6-promote");
    let settings_path = dir.join("settings.json");
    std::fs::write(
        &settings_path,
        format!(
            "{{ \"AiRoot\": \"{}\" }}",
            dir.to_string_lossy().replace('\\', "/")
        ),
    )
    .map_err(|e| e.to_string())?;
    let settings = Settings::load(&settings_path);
    let data_dir = settings.data_dir();
    let prompts = data_dir.join("prompts");
    std::fs::create_dir_all(&prompts).map_err(|e| e.to_string())?;
    let target = prompts.join("clean.md");
    std::fs::write(&target, "старый").map_err(|e| e.to_string())?;
    let proj_dir = dir.join("p1");
    std::fs::create_dir_all(&proj_dir).map_err(|e| e.to_string())?;
    let project_target = proj_dir.join("clean.md");
    std::fs::write(&project_target, "проектный").map_err(|e| e.to_string())?;
    let write_projects = |items: &[(&str, &Path)]| -> Result<(), String> {
        let projects: Vec<serde_json::Value> = items
            .iter()
            .map(|(id, proj)| {
                serde_json::json!({
                    "id": id,
                    "name": id,
                    "promptsDir": proj.to_string_lossy().replace('\\', "/"),
                })
            })
            .collect();
        std::fs::write(
            data_dir.join("projects.json"),
            serde_json::json!({ "active": "general", "projects": projects }).to_string(),
        )
        .map_err(|e| e.to_string())
    };
    write_projects(&[("p1", &proj_dir)])?;
    let cand_dir = data_dir.join("labs").join("prompts");
    std::fs::create_dir_all(&cand_dir).map_err(|e| e.to_string())?;
    let cand = cand_dir.join("clean.v2.md");
    std::fs::write(&cand, "новый").map_err(|e| e.to_string())?;
    let sha_of = |path: &Path| -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        Ok(studio_core::lab::sha256_hex(&bytes))
    };
    let make_card = |facade: &studio_api::read::ReadFacade, project: &str| -> Result<(), String> {
        facade
            .review_create(serde_json::json!({
                "title": format!("N6 promote {project}"),
                "pairs": [{
                    "a": {"label": "A", "path": "a.png"},
                    "b": {"label": "B", "path": "b.png"},
                    "verdict": "b",
                }],
                "lab": {
                    "candidate": "clean.v2",
                    "project": project,
                    "sha256": sha_of(&cand)?,
                },
            }))
            .map_err(|e| e.to_string())?;
        Ok(())
    };
    let facade = studio_api::read::open_app(&settings_path);
    make_card(&facade, "p1")?;
    let project_before = sha_of(&project_target)?;
    let outcome = facade.lab_promote("clean.v2")?;
    check(
        matches!(outcome, LabPromoteOutcome::Promoted { .. }),
        &format!("promote при вердикте «B» и неизменном кандидате: {outcome:?}"),
    )?;
    check(
        std::fs::read_to_string(&project_target).map_err(|e| e.to_string())? == "новый",
        "копия проекта не получила текст кандидата",
    )?;
    check(
        std::fs::read_to_string(&target).map_err(|e| e.to_string())? == "старый",
        "общий app\\prompts не должен меняться, пока цель — копия проекта",
    )?;
    let log_path = data_dir.join("labs").join("history").join("promote.log");
    let log_text = std::fs::read_to_string(&log_path).map_err(|e| e.to_string())?;
    let rec: serde_json::Value = serde_json::from_str(log_text.lines().last().unwrap_or(""))
        .map_err(|e| format!("promote.log не json: {e}"))?;
    let norm = |path: &Path| path.to_string_lossy().replace('\\', "/");
    check(
        rec["candidateSha256"] == sha_of(&cand)?,
        "promote.log без SHA-256 кандидата",
    )?;
    check(
        rec["candidateBytes"].as_u64() == std::fs::metadata(&cand).map(|m| m.len()).ok(),
        "promote.log без размера кандидата",
    )?;
    check(
        rec["to"]
            .as_str()
            .is_some_and(|to| to.replace('\\', "/") == norm(&project_target)),
        &format!("promote.log указывает «{}» вместо копии проекта", rec["to"]),
    )?;
    check(
        rec["targetSha256Before"] == project_before.as_str(),
        "promote.log без SHA-256 прежней цели",
    )?;

    // Кандидат изменился после вердикта — закреплять нельзя.
    std::fs::write(&cand, "подменён").map_err(|e| e.to_string())?;
    let outcome = facade.lab_promote("clean.v2")?;
    check(
        matches!(
            outcome,
            LabPromoteOutcome::Refused {
                reason: LabRefusal::Changed { .. },
                ..
            }
        ),
        &format!("изменённый кандидат должен быть отвергнут: {outcome:?}"),
    )?;
    check(
        std::fs::read_to_string(&project_target).map_err(|e| e.to_string())? == "новый",
        "изменённый кандидат всё же перезаписал цель",
    )?;

    // Карточки кандидата из двух разных проектов — цель неоднозначна.
    std::fs::write(&cand, "новый").map_err(|e| e.to_string())?;
    let p2_dir = dir.join("p2");
    std::fs::create_dir_all(&p2_dir).map_err(|e| e.to_string())?;
    let p2_target = p2_dir.join("clean.md");
    std::fs::write(&p2_target, "второй проект").map_err(|e| e.to_string())?;
    write_projects(&[("p1", &proj_dir), ("p2", &p2_dir)])?;
    // Реестр фасада — снимок с открытия: переоткрываем, как перезапуск окна.
    let facade = studio_api::read::open_app(&settings_path);
    make_card(&facade, "p2")?;
    let outcome = facade.lab_promote("clean.v2")?;
    check(
        matches!(
            outcome,
            LabPromoteOutcome::Refused {
                reason: LabRefusal::MultiProject(_),
                ..
            }
        ),
        &format!("карточки из двух проектов — цель неоднозначна: {outcome:?}"),
    )?;
    check(
        std::fs::read_to_string(&p2_target).map_err(|e| e.to_string())? == "второй проект",
        "неоднозначная цель всё же перезаписана",
    )?;
    Ok("promote пишет SHA-256/размер кандидата и SHA-256 прежней цели; изменённый кандидат и карточки из двух проектов — отказ".to_owned())
}

/// Порт C# `N6Regression.TelemetryHasModeAndSingleKind` (N6Regression.cs:158–175):
/// mode у успеха и сбоя, kind только у сбоя и без повтора в тексте ошибки.
fn n6_telemetry_test(_settings: &Settings) -> Result<String, String> {
    let mut input = studio_core::telemetry::TelemetryInput {
        recipe: "voice".to_owned(),
        topic: "n6".to_owned(),
        mode: "raw".to_owned(),
        seconds: 1,
        ..studio_core::telemetry::TelemetryInput::default()
    };
    let ok = studio_core::telemetry::record(&input, "2026-01-01T00:00:00");
    check(
        ok["mode"] == "raw",
        &format!("в успешной записи mode = «{}» вместо raw", ok["mode"]),
    )?;
    check(
        ok.get("kind").is_none(),
        "у успешной записи не должно быть kind",
    )?;
    input.error = Some("CUDA out of memory".to_owned());
    let bad = studio_core::telemetry::record(&input, "2026-01-01T00:00:01");
    check(bad["mode"] == "raw", "у сбоя тоже должен быть mode")?;
    check(
        bad["kind"] == "oom",
        &format!("kind = «{}» вместо oom", bad["kind"]),
    )?;
    check(
        bad["error"] == "CUDA out of memory",
        "в тексте ошибки не должно быть префикса kind",
    )?;
    Ok("mode есть у успеха и сбоя; kind только у сбоя и без повтора в тексте ошибки".to_owned())
}

/// `yyyy-MM-dd HH:mm` из UNIX-времени (алгоритм `civil_from_days`, как в api).
fn stamp_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX);
    let rem = secs % 86_400;
    // Howard Hinnant civil_from_days.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!(
        "{year:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// GET `{ollama_url}/api/tags` → (жив, имена моделей). Синхронно, ошибки — (false, []).
/// Где нашёлся переписчик вне настроенного бэкенда (взаимозаменяемость блоков).
enum FallbackRewriter {
    /// Второй бэкенд жив и модель в нём есть.
    LiveNow,
    /// Модель-файл лежит локально (llama.cpp не запущен) — проверка пропускается честно.
    OnDisk,
}

/// Фолбэк-проба переписчика: llama.cpp (OpenAI-совместимый) жив с моделью →
/// [`FallbackRewriter::LiveNow`]; иначе GGUF модели на диске в dev-cache →
/// [`FallbackRewriter::OnDisk`]; иначе [`None`] (настроенный бэкенд — единственный вердикт).
fn fallback_rewriter_present(settings: &Settings) -> Option<FallbackRewriter> {
    let base = if settings.llm_base_url.is_empty() {
        "http://127.0.0.1:8091"
    } else {
        settings.llm_base_url.as_str()
    };
    let (alive, models) = openai_models(base);
    if alive
        && models
            .iter()
            .any(|m| m == "gemma-4-12b" || m == &settings.llm_model)
    {
        return Some(FallbackRewriter::LiveNow);
    }
    if llama_gemma_on_disk() {
        return Some(FallbackRewriter::OnDisk);
    }
    None
}

/// GGUF-модель gemma в HF-кэше владельца (`D:\dev-cache\huggingface\hub\models--*gemma*`):
/// снапшоты с файлами > 1 МБ (симлинки HF-кэша metadata следует).
fn llama_gemma_on_disk() -> bool {
    let hub = std::path::Path::new(r"D:\dev-cache\huggingface\hub");
    let Ok(entries) = std::fs::read_dir(hub) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.contains("gemma") {
            continue;
        }
        if dir_has_big_gguf(&entry.path(), 0) {
            return true;
        }
    }
    false
}

fn dir_has_big_gguf(dir: &std::path::Path, depth: usize) -> bool {
    if depth > 4 {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if dir_has_big_gguf(&path, depth + 1) {
                return true;
            }
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
            && std::fs::metadata(&path).is_ok_and(|m| m.len() > 1_000_000)
        {
            return true;
        }
    }
    false
}

fn ollama_tags(base_url: &str) -> (bool, Vec<String>) {
    models_like(base_url, "/api/tags", 11434, "models", "name")
}

/// GET `{base}/v1/models` (OpenAI-совместимый llama.cpp) → (жив, id моделей).
/// Синхронно, ошибки — (false, []): тот же паттерн пробы, что [`ollama_tags`].
fn openai_models(base_url: &str) -> (bool, Vec<String>) {
    models_like(base_url, "/v1/models", 8091, "data", "id")
}

/// Общая проба списка моделей: GET `{base_url}{path}` → (жив, `array_key[].field`).
/// Синхронно (`TcpStream`, как в `ollama_tags`); ошибки соединения/разбора — (false, []).
fn models_like(
    base_url: &str,
    path: &str,
    default_port: u16,
    array_key: &str,
    field: &str,
) -> (bool, Vec<String>) {
    let (host, port) = parse_host_port(base_url, default_port);
    let Ok(mut stream) = TcpStream::connect((host.as_str(), port)) else {
        return (false, Vec::new());
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let request =
        format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return (false, Vec::new());
    }
    let mut raw = Vec::new();
    let _ = stream.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw);
    let Some(start) = text.find('{') else {
        return (false, Vec::new());
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text[start..]) else {
        return (false, Vec::new());
    };
    let names = value
        .get(array_key)
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |models| {
            models
                .iter()
                .filter_map(|m| m.get(field).and_then(serde_json::Value::as_str))
                .map(ToOwned::to_owned)
                .collect()
        });
    (true, names)
}

/// Секция 5: демо́н на эфемерном порту + постановка задач (C# SelfTest.cs:90–117).
#[allow(clippy::too_many_lines)]
fn run_full_enqueues(
    settings_path: &Path,
    only: Option<&str>,
    rows: &mut Vec<Row>,
    push: &dyn Fn(&mut Vec<Row>, Row),
) {
    let ctx = match crate::daemon::prepare(settings_path) {
        Ok(ctx) => ctx,
        Err(err) => {
            push(
                rows,
                Row::fail("сервер", format!("демон не поднялся: {err:#}")),
            );
            return;
        }
    };
    let probe = std::net::TcpListener::bind(("127.0.0.1", 0));
    let Ok(probe) = probe else {
        push(rows, Row::fail("сервер окна", "порт не свободен"));
        return;
    };
    let port = probe.local_addr().map_or(0, |a| a.port());
    drop(probe);
    let mut server_settings = ctx.settings.clone();
    server_settings.daemon_port = port;
    let server = match studio_api::http::HttpServer::bind(
        port,
        studio_api::endpoints::router(&ctx.facade),
        &server_settings,
    ) {
        Ok(server) => server,
        Err(err) => {
            push(rows, Row::fail("сервер окна", format!("{err}")));
            return;
        }
    };
    if server.spawn().is_err() {
        push(rows, Row::fail("сервер окна", "не поднялся"));
        return;
    }
    let api = crate::client::Client::new(&server_settings);
    let recipes = ctx.facade.recipes();
    let has = |key: &str| recipes.iter().any(|r| r.key == key);
    let mut tasks: Vec<(&str, serde_json::Value)> = vec![
        (
            "text",
            serde_json::json!({ "text": "короче надо картинку кота на окне, ну вечер, уютно", "mode": "local" }),
        ),
        (
            "photo",
            serde_json::json!({ "text": "a red apple on a wooden table, soft daylight, photo", "mode": "raw" }),
        ),
        (
            "photo-z",
            serde_json::json!({ "text": "a ceramic cup of tea on a windowsill, morning light, photo", "mode": "raw" }),
        ),
        (
            "voice",
            serde_json::json!({ "text": "Проверка связи. Всё работает.", "mode": "raw", "takes": 1 }),
        ),
        (
            "video",
            serde_json::json!({ "text": "A candle flame flickering gently in a dark room, the camera remains static, soft crackle", "mode": "raw", "duration": 3 }),
        ),
        (
            "3d",
            serde_json::json!({ "text": "A red ceramic coffee mug with a round handle, product photo, three-quarter view from slightly above, plain light grey background", "mode": "raw", "detail": "low" }),
        ),
    ];
    if recipes
        .iter()
        .any(|r| r.engine == studio_core::Engine::Film)
    {
        tasks.push((
            "lesson",
            serde_json::json!({ "name": "Раздел/Урок", "text": "текст урока для самопроверки достаточной длины", "mode": "raw" }),
        ));
    }
    for (key, mut payload) in tasks {
        if !has(key) || only.is_some_and(|only| only != key) {
            continue;
        }
        payload["recipe"] = serde_json::json!(key);
        payload["topic"] = payload
            .get("topic")
            .cloned()
            .unwrap_or_else(|| serde_json::json!("_selftest"));
        payload["count"] = serde_json::json!(1);
        payload["aspect"] = serde_json::json!("16:9");
        payload["enqueue"] = serde_json::json!(true);
        payload["group"] = serde_json::json!("_selftest");
        match api.post_json("/api/run", &payload) {
            Ok((status, body)) => {
                let err = body.get("error").and_then(serde_json::Value::as_str);
                if status == 200 && err.is_none_or(str::is_empty) {
                    let id = body
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("?");
                    push(
                        rows,
                        Row::ok(
                            format!("рецепт {key}: в очереди"),
                            format!("id {id} — ждёт ▶ владельца (группа _selftest)"),
                        ),
                    );
                } else {
                    push(
                        rows,
                        Row::fail(
                            format!("рецепт {key}: в очереди"),
                            err.map_or_else(|| format!("HTTP {status}"), ToOwned::to_owned),
                        ),
                    );
                }
            }
            Err(err) => push(
                rows,
                Row::fail(format!("рецепт {key}: в очереди"), format!("{err}")),
            ),
        }
    }
}
