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
            Row::ok("плагины", format!("{plugin_count} в app\\plugins читаются")),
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

    // ── Секция 3: переписчик Ollama ──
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
    let app = dir.join("app");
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

fn section0_checks() -> Vec<(&'static str, SectionCheck)> {
    vec![
        ("очередь: диск, группы, пауза", queue_test),
        ("очередь: массовая смена голоса и пауза", bulk_test),
        ("проекты: реестр, проект по теме", projects_test),
        ("урок: конспект (Lesson.CondenseDoc)", lesson_condense_test),
        (
            "урок: сценарий, демо и props (Lesson.Parse)",
            lesson_parse_test,
        ),
        ("сравнение: пары голосов и наборы картинок", review_test),
        ("телеметрия: типы сбоев по тексту", telemetry_test),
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
        ("N3: у записи без файлов есть причина", n3_test),
        ("песочница: кандидаты, cases и откат бэкапа", lab_test),
        ("3D: уровни детализации попадают в граф Pixal3D", mesh_test),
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
        "# Самотест AI Studio — {}\n\n{verdict} Режим: {}.\n\n| | Проверка | Подробно | Время |\n|---|---|---|---|\n",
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
    let q = JobQueue::default_with_file(file.clone());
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
    let ids = vec![
        a.clone(),
        b.clone(),
        c.clone(),
        d.clone(),
        "нет-такого".to_owned(),
    ];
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
    let hold = studio_queue::ops::bulk(&q, BulkOp::Pause, &[a.clone(), b.clone()], "", 500)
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
    // settings.json рядом с AiRoot (портативный exe: app\settings.json — там же корень).
    Path::new(&settings.ai_root).join("settings.json")
}

fn projects_test(settings: &Settings) -> Result<String, String> {
    use studio_core::projects::{self, ProjectBody};
    let loaded = Settings::load(&settings_path_of(settings));
    let reg = match std::fs::read_to_string(loaded.app_dir().join("projects.json")) {
        Ok(text) => match projects::load_registry(Some(&text), &projects::seed(&loaded)) {
            projects::RegistryLoad::FromFile(reg) | projects::RegistryLoad::Seed(reg) => reg,
        },
        Err(_) => projects::seed(&loaded),
    };
    check(
        projects::resolve(&reg, None, "Ponial").id == "ponial",
        "тема Ponial не нашла проект Ponial",
    )?;
    let istok = projects::resolve(&reg, None, "Istok/Реклама");
    check(
        istok.id == "istok" && projects::brand(Some(&istok)),
        "тема Istok не дала проект с брендом",
    )?;
    check(
        projects::resolve(&reg, Some("ponial"), "Istok").id == "ponial",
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
    // Lesson.Parse/DemoLines/Props (SelfTest.cs:554-587): ссылки, транслит, кадры — без модели.
    let files = vec![studio_core::lesson::SourceFile {
        rel: "Program.cs".to_string(),
        lines: [
            "var counter = 0;",
            "RunParallel(() => counter++);",
            "",
            "var gate = new Lock();",
            "lock (gate)",
            "{",
            "    counter++;",
            "}",
        ]
        .iter()
        .map(|line| (*line).to_string())
        .collect(),
    }];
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
    Ok("код дословно, неверный файл → заголовок, латиница → транслит, вывод демо размечен, props 300 кадров".to_owned())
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
        None => settings.app_dir(),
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
            .replace("{aspect_ltx}", aspect_ltx)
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
fn ollama_tags(base_url: &str) -> (bool, Vec<String>) {
    let (host, port) = parse_host_port(base_url, 11434);
    let Ok(mut stream) = TcpStream::connect((host.as_str(), port)) else {
        return (false, Vec::new());
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let request =
        format!("GET /api/tags HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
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
        .get("models")
        .and_then(serde_json::Value::as_array)
        .map_or_else(Vec::new, |models| {
            models
                .iter()
                .filter_map(|m| m.get("name").and_then(serde_json::Value::as_str))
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
