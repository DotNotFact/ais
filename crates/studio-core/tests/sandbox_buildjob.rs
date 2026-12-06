//! Задача 3.2 — публичный API studio-core глазами потребителя: песочница (`InProject`) и
//! `BuildJob` (единая точка входа, Program.cs:204–332; parity-map:62). Юнит-тесты модулей —
//! в `src/`; здесь — внешний контур: дословные сообщения отказов (parity-map:30–32),
//! гейт «отказ ДО очереди» с тестовым двойником ствола очереди (допустимо по ТЗ 3.2:
//! двойник только для sink'а, НЕ для проверки песочницы).

use std::path::{Path, PathBuf};

use studio_core::sandbox::{FsFacts, Project, Sandbox};
use studio_core::{BuildContext, BuildError, BuildRequest, BuiltJob, FileTexts, build_job};

/// Факты ФС тестового контура: существование файла + таблица ссылок (реперс-точек на диске
/// нет — конечная цель задаётся явно; логика песочницы при этом НАСТОЯЩАЯ, не мок).
struct TmpFacts {
    links: Vec<(PathBuf, PathBuf)>,
}

impl FsFacts for TmpFacts {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }
    fn resolve_link_target(&self, path: &Path) -> Option<PathBuf> {
        self.links
            .iter()
            .find(|(from, _)| from == path)
            .map(|(_, to)| to.clone())
    }
}

/// Тексты входных файлов тестового контура: читают реальный временный каталог.
struct TmpTexts;

impl FileTexts for TmpTexts {
    fn read_text(&self, path: &Path) -> Result<String, BuildError> {
        Ok(std::fs::read_to_string(path)?)
    }
}

/// «Ствол очереди» — двойник sink'а (ТЗ 3.2): аналог Enqueue (Program.cs:186–197).
/// `BuildJob` → при Err возврат ошибки; при Ok — `JobQueue.Add` (3.3). Порядок виден по `added`.
#[derive(Default)]
struct QueueSink {
    added: Vec<BuiltJob>,
}

impl QueueSink {
    fn enqueue<F: FsFacts + ?Sized, T: FileTexts + ?Sized>(
        &mut self,
        ctx: &BuildContext<'_, F>,
        texts: &T,
        b: &BuildRequest,
    ) -> Result<(), BuildError> {
        let job = build_job(ctx, texts, b)?; // гейт — ДО Add (Program.cs:188–189)
        self.added.push(job);
        Ok(())
    }
}

fn tmp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("studio-core-32-api-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&d).expect("временный каталог создаётся");
    d
}

fn recipe(key: &str) -> studio_core::Recipe {
    studio_core::Recipe {
        key: key.to_string(),
        ..studio_core::Recipe::default()
    }
}

struct Harness {
    facts: TmpFacts,
    ai_root: String,
    existing: Vec<PathBuf>,
}

impl Harness {
    fn new(tag: &str) -> Self {
        let root = tmp_dir(tag);
        Self {
            facts: TmpFacts { links: Vec::new() },
            ai_root: root.to_string_lossy().to_string(),
            existing: Vec::new(),
        }
    }

    fn run<R>(
        &self,
        recipes: &[studio_core::Recipe],
        f: impl FnOnce(BuildContext<'_, TmpFacts>) -> R,
    ) -> R {
        let projects: Vec<Project> = Vec::new();
        let sandbox = Sandbox {
            facts: &self.facts,
            ai_root: &self.ai_root,
            projects: &projects,
        };
        f(BuildContext {
            recipes,
            sandbox: &sandbox,
            projects: &[],
            active_project: None,
            object_info: None,
            existing_files: &self.existing,
            default_count: 2,
            output_root: &format!(r"{}\output", self.ai_root),
        })
    }
}

/// `DoD` 3.2: тест песочницы ПАДАЕТ в `BuildJob` до `JobQueue.Add` — дословное сообщение
/// (`parity-map`:30; Program.cs:244) и пустой ствол очереди.
#[test]
fn dod_prompt_file_outside_fails_in_buildjob_before_queue_add() {
    let mut h = Harness::new("dod");
    let recipes = [recipe("photo")];
    let outside = tmp_dir("dod-outside").join("prompt.md");
    std::fs::write(&outside, "вредный промпт").expect("файл пишется");
    h.existing.push(outside.clone());
    let b = BuildRequest {
        recipe: Some("photo".to_string()),
        topic: Some("тема".to_string()),
        text: Some("нормальный текст задачи".to_string()),
        prompt_file: Some(outside.to_string_lossy().to_string()),
        ..Default::default()
    };
    let mut sink = QueueSink::default();
    let err = h
        .run(&recipes, |ctx| sink.enqueue(&ctx, &TmpTexts, &b))
        .expect_err("путь вне песочницы — отказ");
    assert_eq!(
        err.to_string(),
        format!(
            "Файл промпта вне песочницы ({} и папки проектов): {}",
            h.ai_root,
            outside.to_string_lossy()
        ),
        "дословно Program.cs:244 / parity-map:30"
    );
    assert!(
        sink.added.is_empty(),
        "отказ ДО JobQueue.Add: ствол очереди пуст (Program.cs:188–189)"
    );
}

/// parity-map:31 — textFile вне песочницы, дословно (Program.cs:252).
#[test]
fn text_file_outside_message_verbatim() {
    let mut h = Harness::new("tf");
    let recipes = [recipe("photo")];
    let outside = tmp_dir("tf-outside").join("t.md");
    std::fs::write(&outside, "текст").expect("файл");
    h.existing.push(outside.clone());
    let b = BuildRequest {
        recipe: Some("photo".to_string()),
        topic: Some("тема".to_string()),
        text_file: Some(outside.to_string_lossy().to_string()),
        ..Default::default()
    };
    let err = h
        .run(&recipes, |ctx| build_job(&ctx, &TmpTexts, &b))
        .expect_err("отказ");
    assert_eq!(
        err.to_string(),
        format!(
            "Файл текста вне песочницы ({} и папки проектов): {}",
            h.ai_root,
            outside.to_string_lossy()
        )
    );
}

/// parity-map:32 — extraFile вне песочницы, дословно (Program.cs:268); film-ветка.
#[test]
fn extra_file_outside_message_verbatim() {
    let mut h = Harness::new("xf");
    let mut lesson = recipe("lesson");
    lesson.engine = studio_core::Engine::Film;
    let recipes = [lesson];
    let doc = PathBuf::from(&h.ai_root).join("doc.md");
    std::fs::write(&doc, "длинный текст урока больше двадцати символов").expect("файл");
    h.existing.push(doc.clone());
    let outside = tmp_dir("xf-outside").join("research.md");
    std::fs::write(&outside, "исследование").expect("файл");
    h.existing.push(outside.clone());
    let b = BuildRequest {
        recipe: Some("lesson".to_string()),
        topic: Some("тема".to_string()),
        name: Some("Раздел/Урок".to_string()),
        text_file: Some(doc.to_string_lossy().to_string()),
        extra_file: Some(outside.to_string_lossy().to_string()),
        ..Default::default()
    };
    let err = h
        .run(&recipes, |ctx| build_job(&ctx, &TmpTexts, &b))
        .expect_err("отказ");
    assert_eq!(
        err.to_string(),
        format!(
            "Доп. материал вне песочницы ({} и папки проектов): {}",
            h.ai_root,
            outside.to_string_lossy()
        )
    );
}

/// Гейт `BuildJob`: лицензия вне allowlist в uses плагина → отказ «Плагин не готов»
/// (Program.cs:239–240; правило 3 — лицензии НЕ дублируются, проверка одна: `license_ok`).
#[test]
fn license_gate_is_single_and_verbatim() {
    let h = Harness::new("lic");
    let mut r = recipe("myplug");
    r.plugin_dir = Some(tmp_dir("lic-plug").to_string_lossy().to_string());
    r.uses.push(studio_core::Component {
        role: "рисует".to_string(),
        name: "m".to_string(),
        file: None,
        license: "CC-BY-NC".to_string(),
        vram: String::new(),
    });
    let recipes = [r];
    let b = BuildRequest {
        recipe: Some("myplug".to_string()),
        topic: Some("тема".to_string()),
        text: Some("текст задачи".to_string()),
        ..Default::default()
    };
    let err = h
        .run(&recipes, |ctx| build_job(&ctx, &TmpTexts, &b))
        .expect_err("лицензия");
    assert!(err.to_string().starts_with("Плагин «myplug» не готов: "));
    assert!(
        err.to_string()
            .contains("лицензии нет в списке разрешённых")
    );
    // Лицензия из allowlist — гейт проходит (license_ok, 3.1).
    let mut r2 = recipe("myplug");
    r2.plugin_dir = Some(tmp_dir("lic-plug2").to_string_lossy().to_string());
    r2.uses.push(studio_core::Component {
        role: "рисует".to_string(),
        name: "m".to_string(),
        file: None,
        license: "Apache-2.0".to_string(),
        vram: String::new(),
    });
    let recipes2 = [r2];
    assert!(
        h.run(&recipes2, |ctx| build_job(&ctx, &TmpTexts, &b))
            .is_ok()
    );
}

/// Happy path через ствол очереди: валидный запрос → `BuildJob` ок → `sink.added` непустой.
#[test]
fn valid_request_reaches_queue_sink() {
    let h = Harness::new("ok");
    let recipes = [recipe("photo")];
    let b = BuildRequest {
        recipe: Some("photo".to_string()),
        topic: Some("тема".to_string()),
        text: Some("текст задачи".to_string()),
        ..Default::default()
    };
    let mut sink = QueueSink::default();
    h.run(&recipes, |ctx| sink.enqueue(&ctx, &TmpTexts, &b))
        .expect("ок");
    assert_eq!(sink.added.len(), 1);
}
