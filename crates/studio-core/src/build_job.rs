//! `BuildJob` — единая точка входа задачи из payload окна, CLI, MCP или очереди на диске
//! (Program.cs:204–315; parity-map:62).
//!
//! Вызывается из `Enqueue` (Program.cs:188), `JobQueue.Load` (Program.cs:56), `QueueOps.SetVoice`
//! и `RunItem` (Program.cs:378); проверки песочницы/лицензий в CLI/HTTP/MCP НЕ дублируются.
//! Возвращает [`BuiltJob`] (задача) или [`BuildError`] (текст ошибки проверки — дословно C#).
//!
//! Чистая доменная логика (studio-core): ФС не читается. Файловые факты приходят через
//! [`crate::sandbox::FsFacts`] (существование файла, конечная цель ссылки) и текст входных
//! файлов через [`FileTexts`]; чтение с диска — задача 3.4 (подключение конфига/настроек).
//! Очередь реализована в `studio-queue` (задача 3.3): гейты `BuildJob` — чистый gate ДО
//! любого взаимодействия с очередью; порядок «падает в `BuildJob` до `JobQueue.Add`» подтверждается
//! тестовым двойником sink'а (допустимо по ТЗ 3.2: двойник только для «ствола очереди»).

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::license::license_ok;
use crate::recipe::{Engine, Kind, Recipe, resolve_recipe_path};
use crate::sandbox::{FsFacts, Project, Sandbox};

/// Допустимые пропорции кадра (Recipes.cs:389–392 `Job.Sizes`): ключ → (W, H).
pub const SIZES: [(&str, i32, i32); 4] = [
    ("16:9", 1344, 768),
    ("9:16", 768, 1344),
    ("1:1", 1024, 1024),
    ("4:5", 896, 1120),
];

/// Проект задачи для резолва (Projects.cs): besides песочничных roots — `topicMatch`
/// (подстроки темы, по которым старые задачи без проекта относятся к проекту).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectEntry {
    pub base: Project,
    pub topic_match: Vec<String>,
}

impl ProjectEntry {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.base.name
    }
    #[must_use]
    pub fn id(&self) -> &str {
        &self.base.id
    }
    #[must_use]
    pub const fn brand(&self) -> bool {
        self.base.brand
    }
    #[must_use]
    pub fn style(&self) -> &str {
        &self.base.style
    }
}

/// Текст входного файла (promptFile/textFile/extraFile) — читает вызывающая сторона.
///
/// В C# `BuildJob` читает файл сам (`File.ReadAllText`, Program.cs:253/269); в studio-core
/// чтение — I/O вне `src/` (задача 3.4). Вызывающая сторона передаёт текст по пути, который
/// песочница уже одобрила; ошибка чтения — [`BuildError::TextRead`].
pub trait FileTexts {
    /// C#: `File.ReadAllText(full)` для textFile (Program.cs:253) и extraFile (Program.cs:269).
    ///
    /// # Errors
    ///
    /// [`BuildError::TextRead`] — ошибка чтения файла на стороне вызывающего.
    fn read_text(&self, path: &Path) -> Result<String, BuildError>;
}

/// Ошибки построения задачи — тексты дословно как C# `BuildJob` (Program.cs:204–315;
/// parity-map:30–32 — три сообщения песочницы слово-в-слово).
#[derive(Debug, Error)]
pub enum BuildError {
    #[error("REWORK mediaBrief — {0}")]
    MediaBrief(String),
    /// C#: «Не выбрано, что создать.» (Program.cs:207) — рецепт не найден по ключу.
    #[error("Не выбрано, что создать.")]
    NoRecipe,
    /// C#: «Тема — имя папки без \ / : * ? " < > |» (Program.cs:209).
    #[error("Тема — имя папки без \\ / : * ? \" < > |")]
    BadTopic,
    /// C#: «Плагин «{key}» не готов: {problems}» (Program.cs:240; список через "; ").
    #[error("Плагин «{key}» не готов: {problems}")]
    PluginNotReady { key: String, problems: String },
    /// C#: «Файл промпта не найден: {path}» (Program.cs:243).
    #[error("Файл промпта не найден: {path}")]
    PromptFileMissing { path: String },
    /// C#: «Файл промпта вне песочницы (`{ai_root}` и папки проектов): `{path}`» (Program.cs:244).
    #[error("Файл промпта вне песочницы ({ai_root} и папки проектов): {path}")]
    PromptFileOutside { ai_root: String, path: String },
    /// C#: «Нет файла текста урока: {path}» (film; Program.cs:251).
    #[error("Нет файла текста урока: {path}")]
    LessonTextMissing { path: String },
    /// C#: «Нет файла текста: {path}» (не film; Program.cs:251).
    #[error("Нет файла текста: {path}")]
    TextFileMissing { path: String },
    /// C#: «Файл текста вне песочницы (`{ai_root}` и папки проектов): `{path}`» (Program.cs:252).
    #[error("Файл текста вне песочницы ({ai_root} и папки проектов): {path}")]
    TextFileOutside { ai_root: String, path: String },
    /// C#: «Доп. материал вне песочницы (`{ai_root}` и папки проектов): `{path}`» (Program.cs:268).
    #[error("Доп. материал вне песочницы ({ai_root} и папки проектов): {path}")]
    ExtraFileOutside { ai_root: String, path: String },
    /// C#: «Нужно имя урока: «Раздел/Урок», например 03-Threading/Lock.» (Program.cs:262).
    #[error("Нужно имя урока: «Раздел/Урок», например 03-Threading/Lock.")]
    BadLessonName,
    /// C#: «Нужен текст урока (doc.md): --text-file или text.» (Program.cs:275).
    #[error("Нужен текст урока (doc.md): --text-file или text.")]
    LessonTextTooShort,
    /// Ad accepts a site or an explicit brief, never a lesson path.
    #[error("Для ролика нужен HTTPS-сайт или бриф до 4000 символов и формат 16:9.")]
    BadAdBrief,
    /// C#: «Нет файла картинки: {path}» (mesh; Program.cs:290).
    #[error("Нет файла картинки: {path}")]
    MeshImageMissing { path: String },
    /// C#: «Нет уровня детализации «{detail}»: {available}» (Program.cs:292).
    #[error("Нет уровня детализации «{detail}»: {available}")]
    MeshDetailMissing { detail: String, available: String },
    /// C#: «Размер {value} см — вне 1…1000 см (наибольшая сторона предмета).» (Program.cs:295).
    #[error("Размер {value} см — вне 1…1000 см (наибольшая сторона предмета).")]
    MeshSizeOutOfRange { value: f64 },
    /// C#: «Нет сырой модели для доработки: {path}» (Program.cs:302).
    #[error("Нет сырой модели для доработки: {path}")]
    MeshRawMissing { path: String },
    /// C#: «Опиши предмет словами или перетащи его картинку.» (mesh; Program.cs:309).
    #[error("Опиши предмет словами или перетащи его картинку.")]
    MeshIdeaMissing,
    /// C#: «Напиши или вставь текст задачи.» (Program.cs:309).
    #[error("Напиши или вставь текст задачи.")]
    IdeaMissing,
    /// C#: «Текст «{idea}» слишком короткий — похоже на случайное нажатие. Допиши задачу
    /// или нажми «Запустить всё равно».» (Program.cs:312).
    #[error(
        "Текст «{idea}» слишком короткий — похоже на случайное нажатие. Допиши задачу или нажми «Запустить всё равно»."
    )]
    IdeaTooShort { idea: String },
    /// C#: «Перетащи картинку, которую правим.» (Program.cs:313; `image_required`).
    #[error("Перетащи картинку, которую правим.")]
    ImageRequired,
    /// Ошибка чтения текста входного файла на стороне вызывающего (чтение — вне studio-core).
    #[error(transparent)]
    TextRead(#[from] std::io::Error),
    /// C#: «Нет такого голоса в библиотеке.» (Program.cs:284).
    #[error("Нет такого голоса в библиотеке.")]
    VoiceNotFound,
    /// C#: «Для голоса «{name}» нет рецепта «{recipe}» — движок ещё не подключён.» (Program.cs:285).
    #[error("Для голоса «{name}» нет рецепта «{recipe}» — движок ещё не подключён.")]
    VoiceRecipeMissing { name: String, recipe: String },
}

/// Задача, собранная `BuildJob` — доменная часть `Job` (Recipes.cs:331–388) без рантайм-полей
/// очереди (WaitSec/SeedUsed/VoiceArgs — заполняются позже; очередь — задача 3.3).
#[derive(Debug, Clone, PartialEq)]
pub struct BuiltJob {
    pub recipe: Recipe,
    /// Тема — нормализованная (`NormTopic`: части через «/», Program.cs:1289).
    pub topic: String,
    pub aspect: String,
    pub count: i32,
    pub duration: i32,
    pub takes: i32,
    /// 3D: ключ уровня детализации из `Recipe.levels`.
    pub detail: String,
    /// 3D: наибольшая сторона предмета, см; 0 — не задано (Program.cs:296).
    pub size_cm: f64,
    /// 3D: путь сырой GLB для повторной постобработки (Program.cs:303).
    pub raw_mesh: Option<String>,
    /// 3D: дорабатывать существующую модель, не генерировать заново (Program.cs:305).
    pub refine: bool,
    pub brand: bool,
    /// Текст задачи (`b["text"]` или содержимое textFile).
    pub idea: String,
    /// Путь референс-картинки; вне песочницы намеренно (Р30) — existence решает вызывающий.
    pub image: Option<String>,
    pub seed: Option<i64>,
    pub voice_instruct: Option<String>,
    /// Аргументы движка озвучки из голоса библиотеки (`Voices.Args`, Program.cs:323);
    /// пусто у задач без выбранного голоса.
    pub voice_args: Vec<String>,
    /// Имя выбранного голоса библиотеки (`VoiceName`, Program.cs:323).
    pub voice_name: Option<String>,
    /// Способ записи ударений голоса (`Stress`, Program.cs:323).
    pub stress: Option<String>,
    pub project_id: Option<String>,
    pub style: Option<String>,
    /// Корень результата проекта; `None` — общая output.
    pub output_root: Option<String>,
    /// Песочница: полный путь промпт-кандидата вместо системного промпта рецепта (Program.cs:245).
    pub prompt_override: Option<PathBuf>,
    /// Разные промпты на варианты — только для картинок comfy (Program.cs:256–257).
    pub vary: i32,
    /// Урок: имя «Раздел/Урок».
    pub name: String,
    /// Урок: доп. материал (исследование).
    pub extra: String,
    /// Урок: папка проекта (явно или где лежит doc.md).
    pub project: Option<String>,
    pub min_scenes: i32,
    pub max_scenes: i32,
}

/// Вход `BuildJob` — payload окна/CLI/MCP/очереди (C# `JsonObject b`).
///
/// Строгие поля; неизвестные
/// ключи payload игнорируются (как System.Text.Json по умолчанию). Числа — как в C#: отсутствующие
/// или нечисловые → дефолт (`Int(k, d)`, Program.cs:210).
#[derive(Debug, Clone, Default)]
pub struct BuildRequest {
    /// `b["recipe"]` — ключ рецепта.
    pub recipe: Option<String>,
    /// `b["topic"]`.
    pub topic: Option<String>,
    /// `b["aspect"]`.
    pub aspect: Option<String>,
    /// `b["count"]` (дефолт — `default_count` из настроек; C#: s.DefaultCount).
    pub count: Option<i32>,
    /// `b["duration"]` (C# default 5).
    pub duration: Option<i32>,
    /// `b["takes"]` (C# default 4).
    pub takes: Option<i32>,
    /// `b["detail"]` — уровень детализации 3D.
    pub detail: Option<String>,
    /// `b["sizeCm"]` — наибольшая сторона предмета, см (mesh; Program.cs:293).
    pub size_cm: Option<f64>,
    /// `b["rawMesh"]` — сырая GLB прошлой модели (mesh-доработка; Program.cs:298).
    pub raw_mesh: Option<String>,
    /// `b["refine"]` — доработка существующей модели (mesh; Program.cs:305).
    pub refine: Option<bool>,
    /// `b["brand"]`.
    pub brand: Option<bool>,
    /// `b["text"]`.
    pub text: Option<String>,
    /// `b["image"]` — референс-картинка (вне песочницы намеренно, Р30).
    pub image: Option<String>,
    /// `b["seed"]`.
    pub seed: Option<i64>,
    /// `b["voice"]` — голосовая инструкция.
    pub voice: Option<String>,
    /// `b["promptFile"]` — A/B-кандидат промпта (песочница, Program.cs:241–246).
    pub prompt_file: Option<String>,
    /// `b["textFile"]` — текст урока/промпта файлом (песочница, Program.cs:249–255).
    pub text_file: Option<String>,
    /// `b["name"]` — имя урока «Раздел/Урок» (film).
    pub name: Option<String>,
    /// `b["project"]` — папка проекта урока.
    pub project: Option<String>,
    /// `b["extraFile"]` — доп. материал урока (песочница, Program.cs:266–270).
    pub extra_file: Option<String>,
    /// `b["extra"]` — доп. материал строкой.
    pub extra: Option<String>,
    /// `b["minScenes"]` (C# default 12).
    pub min_scenes: Option<i32>,
    /// `b["maxScenes"]` (C# default 30).
    pub max_scenes: Option<i32>,
    /// `b["projectId"]` — явный проект задачи.
    pub project_id: Option<String>,
    /// `b["vary"]` — разные промпты на варианты (Program.cs:256; C# default 1).
    pub vary: Option<i32>,
    /// `b["force"]` — «Запустить всё равно» для короткого текста (Program.cs:311).
    pub force: Option<bool>,
}

/// Контекст `BuildJob` — всё, что в C# берётся из статических реестров и настроек.
pub struct BuildContext<'a, F: ?Sized> {
    /// Рецепты (`recipes.FirstOrDefault(x => x.Key == …)`, Program.cs:206).
    pub recipes: &'a [Recipe],
    /// Песочница: `AiRoot` + проекты + факты ФС (Program.cs:216–225).
    pub sandbox: &'a Sandbox<'a, F>,
    /// Реестр проектов для резолва проекта задачи (Projects.Resolve, Program.cs:226).
    pub projects: &'a [ProjectEntry],
    /// Активный проект (projects.json `active`; C#: Projects.ActiveId).
    pub active_project: Option<String>,
    /// Снимок `object_info` `ComfyUI` для гейта плагинов (C#: `ObjectInfo(s)`; `None` — нет снимка).
    pub object_info: Option<&'a [String]>,
    /// Файлы, которые «есть» на диске, по полным путям (C#: File.Exists / Component.SizeMb>0).
    /// Пустой набор = ни один файл не существует (тестовый контур); 3.4 подключит реальный диск.
    pub existing_files: &'a [PathBuf],
    /// `s.DefaultCount` (Settings.cs; пример значения 2).
    pub default_count: i32,
    /// `s.OutputRoot` — общая папка результатов (`AiRoot\output`; Settings.cs:49).
    pub output_root: &'a str,
}

impl<F: FsFacts + ?Sized> BuildContext<'_, F> {
    fn recipe(&self, key: &str) -> Option<&Recipe> {
        self.recipes.iter().find(|r| r.key == key)
    }

    /// C#: `File.Exists(p)` (Program.cs:233/243/251/266/290/300).
    fn file_exists(&self, p: &str) -> bool {
        self.existing_files.iter().any(|f| f == Path::new(p))
    }

    /// C#: `Projects.Resolve(s, projectId, topic)` (Projects.cs:76–84): явный id/имя →
    /// по подстроке темы (`topicMatch`, `OrdinalIgnoreCase`) → активный → первый.
    fn resolve_project(&self, project_id: Option<&str>, topic: &str) -> Option<&ProjectEntry> {
        let find = |id_or_name: &str| {
            self.projects.iter().find(|p| {
                p.id().eq_ignore_ascii_case(id_or_name) || p.name().eq_ignore_ascii_case(id_or_name)
            })
        };
        if let Some(pid) = project_id.filter(|s| !s.trim().is_empty()) {
            if let Some(p) = find(pid) {
                return Some(p);
            }
        }
        for p in self.projects {
            for m in &p.topic_match {
                if !m.is_empty() && topic.to_lowercase().contains(&m.to_lowercase()) {
                    return Some(p);
                }
            }
        }
        if let Some(active) = self.active_project.as_deref().filter(|s| !s.is_empty()) {
            if let Some(p) = find(active) {
                return Some(p);
            }
        }
        self.projects.first()
    }
}

/// Собрать задачу из payload — `BuildJob` (Program.cs:204–315).
///
/// Порядок проверок — дословно C#: рецепт → тема → плагин-гейт → песочница promptFile →
/// textFile → ветка film (имя урока, extraFile, длина текста) → mesh → идея/короткий текст →
/// `image_required`. Взаимодействие с очередью (`JobQueue.Add`) происходит ПОСЛЕ успешного
/// возврата на стороне вызывающего (задача 3.3): гейты — чистый gate до очереди.
///
/// # Errors
///
/// [`BuildError`] — текст ошибки проверки дословно как C# `BuildJob`
/// (Program.cs:204–315; песочница — parity-map:30–32).
#[allow(clippy::too_many_lines)] // Дословный порт C# BuildJob (Program.cs:204–315): порядок проверок — часть паритета; дробление нарушило бы его.
pub fn build_job<F: FsFacts + ?Sized, T: FileTexts + ?Sized>(
    ctx: &BuildContext<'_, F>,
    texts: &T,
    b: &BuildRequest,
) -> Result<BuiltJob, BuildError> {
    // C#: recipes.FirstOrDefault(x => x.Key == b["recipe"]?.ToString()) (Program.cs:206).
    let key = b.recipe.as_deref().unwrap_or_default();
    let r = ctx.recipe(key).ok_or(BuildError::NoRecipe)?.clone();

    // C#: topic = (b["topic"] ?? "").Trim(); ValidTopic (Program.cs:208–209, 1287–1289).
    let topic_raw = b.topic.as_deref().unwrap_or("").trim().to_string();
    if !valid_topic(&topic_raw) {
        return Err(BuildError::BadTopic);
    }

    // C#: proj = Projects.Resolve(s, b["projectId"], topic) (Program.cs:226).
    let proj = ctx.resolve_project(b.project_id.as_deref(), &topic_raw);

    // Числа с дефолтами C# (Int(k, d), Program.cs:210; clamp — Math.Clamp).
    let count = b.count.unwrap_or(ctx.default_count).clamp(1, 8);
    let duration = b.duration.unwrap_or(5).clamp(3, 10);

    // Aspect: known → как дан, иначе «16:9» (Program.cs:229; Job.Sizes, Recipes.cs:389).
    let aspect = match b.aspect.as_deref() {
        Some(a) if SIZES.iter().any(|(k, _, _)| *k == a) => a.to_string(),
        _ => "16:9".to_string(),
    };

    // Detail: known level → как дан, иначе default_level ?? первый ?? "" (Program.cs:231).
    let detail = match b.detail.as_deref() {
        Some(dt) if r.levels.contains_key(dt) => dt.to_string(),
        _ => r
            .default_level
            .clone()
            .or_else(|| r.levels.keys().next().cloned())
            .unwrap_or_default(),
    };

    // Brand: явный bool payload, иначе бренд проекта (Program.cs:232; Projects.Brand).
    let brand = b
        .brand
        .unwrap_or_else(|| proj.is_some_and(ProjectEntry::brand));

    // Image: непустой путь И файл существует (Program.cs:233). Вне песочницы намеренно (Р30):
    // existence-факт приходит из existing_files (диск — 3.4); в тестовом контуре — явный набор.
    let image = match b.image.as_deref() {
        Some(im) if !im.is_empty() && ctx.file_exists(im) => Some(im.to_string()),
        _ => None,
    };

    // Плагин-гейт: Plugins.Check (Program.cs:239–240) — до песочницы файлов, как в C#.
    if r.plugin_dir.is_some() {
        let problems = plugin_problems(ctx, &r);
        if !problems.is_empty() {
            return Err(BuildError::PluginNotReady {
                key: r.key,
                problems: problems.join("; "),
            });
        }
    }

    let mut prompt_override: Option<PathBuf> = None;
    // promptFile: существование → песочница (Program.cs:241–246).
    if let Some(pfile) = b.prompt_file.as_deref().filter(|s| !s.is_empty()) {
        if !ctx.file_exists(pfile) {
            return Err(BuildError::PromptFileMissing {
                path: pfile.to_string(),
            });
        }
        match ctx.sandbox.in_project(pfile) {
            Some(full) => prompt_override = Some(full),
            None => {
                return Err(BuildError::PromptFileOutside {
                    ai_root: ctx.sandbox.ai_root.to_string(),
                    path: pfile.to_string(),
                });
            }
        }
    }

    // textFile: существование (сообщение зависит от engine) → песочница → текст в idea (249–255).
    let mut idea = b.text.as_deref().unwrap_or("").trim().to_string();
    let text_file_dir: Option<String> = match b.text_file.as_deref().filter(|s| !s.is_empty()) {
        Some(tf) => {
            if !ctx.file_exists(tf) {
                return Err(if r.engine == Engine::Film {
                    BuildError::LessonTextMissing {
                        path: tf.to_string(),
                    }
                } else {
                    BuildError::TextFileMissing {
                        path: tf.to_string(),
                    }
                });
            }
            let full_tf =
                ctx.sandbox
                    .in_project(tf)
                    .ok_or_else(|| BuildError::TextFileOutside {
                        ai_root: ctx.sandbox.ai_root.to_string(),
                        path: tf.to_string(),
                    })?;
            idea = texts.read_text(&full_tf)?;
            full_tf.parent().map(|p| p.to_string_lossy().to_string())
        }
        None => None,
    };

    // Vary: clamp(1, count); только comfy+Images (Program.cs:256–257).
    // C#: job.Vary = Math.Clamp(Int("vary", 1), 1, job.Count) (Program.cs:256): дефолт vary — 1,
    // НЕ count. Ошибка ports-версии: брал b.count — исправлено на литерал 1 (дефолт C#).
    let vary = if r.engine != Engine::Comfy || r.kind != Kind::Images {
        1
    } else {
        b.vary.unwrap_or(1).clamp(1, count)
    };

    let mut name = String::new();
    let mut extra = String::new();
    let mut project: Option<String> = None;
    let mut min_scenes = 12;
    let mut max_scenes = 30;
    let mut takes_out = b.takes.unwrap_or(4).clamp(1, 8);

    if r.engine == Engine::Film {
        // Урок (Program.cs:258–277): имя «Раздел/Урок», проект, extraFile/extra, clamp'ы, длина.
        let ad = r.key == "ad";
        if ad && (idea.trim().is_empty() || idea.chars().count() > 4000 || aspect != "16:9") {
            return Err(BuildError::BadAdBrief);
        }
        name = if ad {
            norm_topic(&topic_raw)
        } else {
            norm_topic(b.name.as_deref().unwrap_or("").trim())
        };
        if name.is_empty() || !valid_topic(&name) {
            return Err(BuildError::BadLessonName);
        }
        project = b
            .project
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or(text_file_dir);
        // C# Program.cs:266–271: extraFile непуст И файл существует → песочница + read;
        // ИНАЧЕ (в т.ч. «extraFile непуст, но файла нет») → Extra = b["extra"] ?? "".
        match b.extra_file.as_deref().filter(|s| !s.is_empty()) {
            Some(xf) if ctx.file_exists(xf) => {
                let full_xf =
                    ctx.sandbox
                        .in_project(xf)
                        .ok_or_else(|| BuildError::ExtraFileOutside {
                            ai_root: ctx.sandbox.ai_root.to_string(),
                            path: xf.to_string(),
                        })?;
                extra = texts.read_text(&full_xf)?;
            }
            _ => extra = b.extra.clone().unwrap_or_default(),
        }
        let takes_default = if r.takes > 0 { r.takes } else { 2 };
        takes_out = b.takes.unwrap_or(takes_default).clamp(1, 8);
        min_scenes = b.min_scenes.unwrap_or(12).clamp(1, 60);
        max_scenes = b.max_scenes.unwrap_or(30).clamp(min_scenes, 60);
        if !ad && idea.trim().chars().count() < 20 {
            return Err(BuildError::LessonTextTooShort);
        }
        return Ok(BuiltJob {
            recipe: r,
            topic: norm_topic(&topic_raw),
            aspect,
            count,
            duration,
            takes: takes_out,
            detail,
            brand,
            idea,
            image,
            seed: b.seed,
            voice_instruct: nonempty(b.voice.as_deref()),
            voice_args: Vec::new(),
            voice_name: None,
            stress: None,
            project_id: proj.map(|p| p.id().to_string()),
            style: proj.and_then(|p| nonempty(Some(p.style()))),
            output_root: output_root(ctx, proj),
            prompt_override,
            vary,
            name,
            extra,
            project,
            min_scenes,
            max_scenes,
            size_cm: 0.0,
            raw_mesh: None,
            refine: false,
        });
    }

    // Голос: ApplyVoice (Program.cs:278–286) выполняет фасад после core build_job
    // (read.rs apply_voice: библиотека голосов — файловый слой, core остаётся чистым).

    let mut size_cm = 0.0_f64;
    let mut raw_mesh: Option<String> = None;
    let mut refine = false;
    if r.engine == Engine::Mesh {
        // Ветка mesh (Program.cs:288–309): проверки чистые, над ctx-фактами.
        if let Some(want) = b.image.as_deref().filter(|s| !s.is_empty()) {
            if image.is_none() && !ctx.file_exists(want) {
                return Err(BuildError::MeshImageMissing {
                    path: want.to_string(),
                });
            }
        }
        if let Some(want_detail) = b.detail.as_deref().filter(|s| !s.is_empty()) {
            if !r.levels.contains_key(want_detail) {
                return Err(BuildError::MeshDetailMissing {
                    detail: want_detail.to_string(),
                    available: r.levels.keys().cloned().collect::<Vec<_>>().join(", "),
                });
            }
        }
        if let Some(cm) = b.size_cm {
            if cm < 1.0 || cm > 1000.0 {
                return Err(BuildError::MeshSizeOutOfRange { value: cm });
            }
            size_cm = cm;
        }
        if let Some(rm) = b.raw_mesh.as_deref().filter(|s| !s.is_empty()) {
            // Только существующий .glb внутри общего output (Program.cs:298–304).
            let full = crate::sandbox::full_path(rm);
            if !ctx.file_exists(rm)
                || !rm.to_ascii_lowercase().ends_with(".glb")
                || !crate::sandbox::under(ctx.output_root, &full)
            {
                return Err(BuildError::MeshRawMissing {
                    path: rm.to_string(),
                });
            }
            raw_mesh = Some(rm.to_string());
        }
        refine = b.refine == Some(true);
        // 3D по своей картинке: имя предмета — из имени файла (Program.cs:307–308).
        if idea.is_empty() {
            if let Some(img) = &image {
                idea = mesh_idea_from_image(img);
            }
        }
    }

    // Идея обязательна (Program.cs:309): mesh — словами или картинкой; иначе текст.
    if idea.is_empty() {
        return Err(if r.engine == Engine::Mesh {
            BuildError::MeshIdeaMissing
        } else {
            BuildError::IdeaMissing
        });
    }
    // Защита от случайного запуска (Program.cs:311–312): < 4 букв/цифр без force.
    if idea.chars().filter(|c| c.is_alphanumeric()).count() < 4 && b.force != Some(true) {
        return Err(BuildError::IdeaTooShort { idea });
    }
    // Картинка обязательна (Program.cs:313).
    if r.image_required && image.is_none() {
        return Err(BuildError::ImageRequired);
    }

    Ok(BuiltJob {
        recipe: r,
        topic: norm_topic(&topic_raw),
        aspect,
        count,
        duration,
        takes: takes_out,
        detail,
        brand,
        idea,
        image,
        seed: b.seed,
        voice_instruct: nonempty(b.voice.as_deref()),
        voice_args: Vec::new(),
        voice_name: None,
        stress: None,
        project_id: proj.map(|p| p.id().to_string()),
        style: proj.and_then(|p| nonempty(Some(p.style()))),
        output_root: output_root(ctx, proj),
        prompt_override,
        vary,
        name,
        extra,
        project,
        min_scenes,
        max_scenes,
        size_cm,
        raw_mesh,
        refine,
    })
}

/// Имя предмета из имени картинки: срез штампа загрузки в начале имени
/// (C# Regex.Replace по якорю начала, Program.cs:308).
fn mesh_idea_from_image(image: &str) -> String {
    let stem = Path::new(image)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let bytes = stem.as_bytes();
    let stamped = bytes.len() >= 16
        && bytes[..8].iter().all(u8::is_ascii_digit)
        && bytes[8] == b'-'
        && bytes[9..15].iter().all(u8::is_ascii_digit)
        && bytes[15] == b'_';
    if stamped {
        stem[16..].to_string()
    } else {
        stem.to_string()
    }
}

fn nonempty(s: Option<&str>) -> Option<String> {
    match s {
        Some(s) if !s.is_empty() => Some(s.to_string()),
        _ => None,
    }
}

/// C#: `Projects.OutputRoot(s, proj)` (Projects.cs:87): outputRoot проекта, иначе общая;
/// в Job кладётся только если отличается от общей (Program.cs:237).
fn output_root<F: FsFacts + ?Sized>(
    ctx: &BuildContext<'_, F>,
    proj: Option<&ProjectEntry>,
) -> Option<String> {
    let orr = proj
        .map(|p| p.base.output_root.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(ctx.output_root);
    if orr.eq_ignore_ascii_case(ctx.output_root) {
        None
    } else {
        Some(orr.to_string())
    }
}

/// Чистая часть `Plugins.Check` (Recipes.cs:152–202) для гейта `BuildJob` (Program.cs:239–240):
/// файлы графов/скриптов/промптов + ноды comfy по снимку `object_info` + лицензии uses.
/// VRAM (`GpuTotalGb`) и `Component.SizeMb` (диск) — 3.4; в 3.2 гейт закрывает файловую и
/// лицензионную части (отмечено в отчёте).
fn plugin_problems<F: FsFacts + ?Sized>(ctx: &BuildContext<'_, F>, r: &Recipe) -> Vec<String> {
    let mut p = Vec::new();
    let base = PathBuf::from(r.plugin_dir.clone().unwrap_or_default());
    // Файлы: (что, путь) — Resolve(path) = PluginDir + GetFullPath (Recipes.cs:109).
    for (what, path) in [
        ("граф", r.workflow.as_deref()),
        ("граф с картинкой", r.workflow_with_image.as_deref()),
        ("3D-граф", r.image_workflow.as_deref()),
        ("скрипт", r.post_script.as_deref()),
    ] {
        if let Some(path) = path {
            let full = resolve_recipe_path(path, &base);
            if !ctx.existing_files.iter().any(|f| f == &full) {
                p.push(format!("нет файла {what}: {path}"));
            }
        }
    }
    // Промпты: у плагина путь от папки плагина (Recipes.cs:159–166).
    for (what, path) in [
        ("промпт", r.prompt.as_deref()),
        ("промпт с картинкой", r.prompt_with_image.as_deref()),
    ] {
        if let Some(path) = path {
            let full = if Path::new(path).is_absolute() {
                PathBuf::from(path)
            } else {
                resolve_recipe_path(path, &base)
            };
            if !ctx.existing_files.iter().any(|f| f == &full) {
                p.push(format!("нет файла {what}: {path}"));
            }
        }
    }
    // Ноды comfy по снимку object_info (Recipes.cs:167–183): нет снимка — сообщение C#.
    let known = if r.engine == Engine::Comfy {
        ctx.object_info
    } else {
        None
    };
    if !r.requires.comfy_nodes.is_empty() && r.engine == Engine::Comfy {
        match known {
            None => p.push(
                "нет data\\logs\\object_info.json — ноды не проверить (запусти ComfyUI через ais)"
                    .to_string(),
            ),
            Some(known) => {
                for n in &r.requires.comfy_nodes {
                    if !known.iter().any(|k| k == n) {
                        p.push(format!("ноды нет в ComfyUI: {n}"));
                    }
                }
            }
        }
    }
    // Лицензии uses — правило 3 (Recipes.cs:196–199; C7: Commercial производен).
    for u in &r.uses {
        if !license_ok(&u.license) {
            p.push(format!(
                "лицензии нет в списке разрешённых (правило 3, docs/MODELS/LICENSES.md): «{}»",
                u.license
            ));
        }
    }
    p
}

/// C#: `TopicParts` (Program.cs:1287): «\» → «/», split по «/» без пустых и с trim'ом частей.
fn topic_parts(v: &str) -> Vec<String> {
    v.replace('\\', "/")
        .split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// C#: `ValidTopic` (Program.cs:1288): 1–4 части; в части нет символов
/// `Path.GetInvalidFileNameChars()` и не начинается с «.».
fn valid_topic(v: &str) -> bool {
    let parts = topic_parts(v);
    !parts.is_empty()
        && parts.len() <= 4
        && parts.iter().all(|p| {
            !p.starts_with('.')
                // C# Path.GetInvalidFileNameChars() (Windows): control-символы 0–31 + : * ? " < > |.
                && !p
                    .chars()
                    .any(|c| {
                        c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|' | '/' | '\\')
                    })
        })
}

/// C#: `NormTopic` (Program.cs:1289): части через «/».
fn norm_topic(v: &str) -> String {
    topic_parts(v).join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::{Project, Sandbox};
    use std::fs;
    use std::path::PathBuf;

    /// Тестовые факты ФС: существует ли файл (по реальному временному каталогу) +
    /// симлинк-таблица. Мок НЕ подменяет логику песочницы — только факты диска, которых
    /// в чистой логике быть не может (AGENTS.md studio-core: «во время тестов можно
    /// использовать временный каталог»).
    struct TmpFacts {
        links: Vec<(PathBuf, PathBuf)>,
    }

    impl TmpFacts {
        fn new() -> Self {
            Self { links: Vec::new() }
        }
        fn dir(tag: &str) -> PathBuf {
            let d = std::env::temp_dir()
                .join(format!("studio-core-buildjob-{}-{tag}", std::process::id()));
            fs::create_dir_all(&d).expect("временный каталог создаётся");
            d
        }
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

    /// Тестовый текст входных файлов: читает по пути (реальный временный каталог).
    struct TmpTexts;

    impl FileTexts for TmpTexts {
        fn read_text(&self, path: &Path) -> Result<String, BuildError> {
            Ok(fs::read_to_string(path)?)
        }
    }

    /// «Ствол очереди» — тестовый двойник sink'а (допустим по ТЗ 3.2: двойник только для
    /// ствола очереди, НЕ для проверки песочницы). Считает Add и хранит payload.
    #[derive(Default)]
    struct QueueSink {
        added: Vec<BuiltJob>,
    }

    impl QueueSink {
        /// Аналог `Enqueue` (Program.cs:186–197): `BuildJob` → при Err возврат ошибки,
        /// при Ok — JobQueue.Add. Порядок «гейт ДО Add» виден по `added`.
        fn enqueue<F: FsFacts + ?Sized, T: FileTexts + ?Sized>(
            &mut self,
            ctx: &BuildContext<'_, F>,
            texts: &T,
            b: &BuildRequest,
        ) -> Result<(), BuildError> {
            let job = build_job(ctx, texts, b)?; // гейт — ДО Add (Program.cs:188–189)
            self.added.push(job); // JobQueue.Add — 3.3
            Ok(())
        }
    }

    fn recipe(key: &str, engine: Engine) -> Recipe {
        Recipe {
            key: key.to_string(),
            engine,
            ..Recipe::default()
        }
    }

    struct Ctx {
        facts: TmpFacts,
        projects: Vec<ProjectEntry>,
        ai_root: String,
        existing: Vec<PathBuf>,
        output_root: String,
        active_project: Option<String>,
    }

    impl Ctx {
        fn new(tag: &str) -> Self {
            let root = TmpFacts::dir(tag);
            Self {
                facts: TmpFacts::new(),
                projects: Vec::new(),
                ai_root: root.to_string_lossy().to_string(),
                existing: Vec::new(),
                output_root: format!(r"{}\output", root.display()),
                active_project: None,
            }
        }

        /// Собрать `BuildContext` на время borrows полей `self`; recipes передаются снаружи.
        fn with_ctx<R>(
            &self,
            recipes: &[Recipe],
            f: impl FnOnce(BuildContext<'_, TmpFacts>) -> R,
        ) -> R {
            let projects: Vec<Project> = self.projects.iter().map(|p| p.base.clone()).collect();
            let sandbox = Sandbox {
                facts: &self.facts,
                ai_root: &self.ai_root,
                projects: &projects,
            };
            f(BuildContext {
                recipes,
                sandbox: &sandbox,
                projects: &self.projects,
                active_project: self.active_project.clone(),
                object_info: None,
                existing_files: &self.existing,
                default_count: 2,
                output_root: &self.output_root,
            })
        }

        fn build<T: FileTexts + ?Sized>(
            &self,
            recipes: &[Recipe],
            texts: &T,
            b: &BuildRequest,
        ) -> Result<BuiltJob, BuildError> {
            self.with_ctx(recipes, |ctx| build_job(&ctx, texts, b))
        }
    }

    #[test]
    fn do_d_sandbox_violation_fails_in_buildjob_before_queue_add() {
        // DoD 3.2: тест песочницы ПАДАЕТ в BuildJob до JobQueue.Add. Мок-тестов на сломанном
        // коде быть не должно: здесь двойник — только ствол очереди (sink), проверка
        // песочницы настоящая (sandbox.rs, мутационно проверена ниже).
        let mut c = Ctx::new("dod");
        let recipes = [recipe("photo", Engine::Comfy)];
        let outside = TmpFacts::dir("outside-dod").join("prompt.md");
        fs::write(&outside, "вредный промпт").expect("файл пишется");
        c.existing.push(outside.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("нормальный текст задачи".to_string()),
            prompt_file: Some(outside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let mut sink = QueueSink::default();
        // with_ctx держит все borrows полей c до конца closure; ctx живёт внутри.
        let err = c
            .with_ctx(&recipes, |ctx| sink.enqueue(&ctx, &TmpTexts, &b))
            .expect_err("путь вне песочницы — отказ");
        assert_eq!(
            err.to_string(),
            format!(
                "Файл промпта вне песочницы ({} и папки проектов): {}",
                c.ai_root,
                outside.to_string_lossy()
            ),
            "дословно Program.cs:244"
        );
        assert!(
            sink.added.is_empty(),
            "отказ ДО JobQueue.Add: очередь пуста (Program.cs:188–189)"
        );
    }

    #[test]
    fn prompt_file_outside_sandbox_rejected_verbatim() {
        // Program.cs:244 дословно (parity-map:30).
        let mut c = Ctx::new("pf-out");
        let recipes = [recipe("photo", Engine::Comfy)];
        let outside = TmpFacts::dir("pf-outside").join("p.md");
        fs::write(&outside, "x").expect("файл");
        c.existing.push(outside.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            prompt_file: Some(outside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let err = c
            .build(&recipes, &TmpTexts, &b)
            .expect_err("вне песочницы — отказ");
        assert_eq!(
            err.to_string(),
            format!(
                "Файл промпта вне песочницы ({} и папки проектов): {}",
                c.ai_root,
                outside.to_string_lossy()
            )
        );
    }

    #[test]
    fn prompt_file_inside_sandbox_accepted() {
        // Внутри AiRoot — ок; prompt_override = полный нормализованный путь (Program.cs:245).
        let mut c = Ctx::new("pf-in");
        let recipes = [recipe("photo", Engine::Comfy)];
        let inside = PathBuf::from(&c.ai_root)
            .join("data")
            .join("prompts")
            .join("ab.md");
        fs::create_dir_all(inside.parent().expect("родитель")).expect("каталог");
        fs::write(&inside, "кандидат").expect("файл");
        c.existing.push(inside.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            prompt_file: Some(inside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("в песочнице — ок");
        assert_eq!(job.prompt_override.as_deref(), Some(inside.as_path()));
    }

    #[test]
    fn prompt_file_missing_message_verbatim() {
        // Program.cs:243: «Файл промпта не найден: {pfile}» — ДО песочницы.
        let c = Ctx::new("pf-miss");
        let recipes = [recipe("photo", Engine::Comfy)];
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            prompt_file: Some(r"C:\nope\missing.md".to_string()),
            ..Default::default()
        };
        let err = c
            .build(&recipes, &TmpTexts, &b)
            .expect_err("нет файла — отказ");
        assert_eq!(
            err.to_string(),
            "Файл промпта не найден: C:\\nope\\missing.md"
        );
    }

    #[test]
    fn text_file_outside_sandbox_rejected_verbatim() {
        // Program.cs:252 дословно (parity-map:31).
        let mut c = Ctx::new("tf-out");
        let recipes = [recipe("photo", Engine::Comfy)];
        let outside = TmpFacts::dir("tf-outside").join("t.md");
        fs::write(&outside, "текст").expect("файл");
        c.existing.push(outside.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text_file: Some(outside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("отказ");
        assert_eq!(
            err.to_string(),
            format!(
                "Файл текста вне песочницы ({} и папки проектов): {}",
                c.ai_root,
                outside.to_string_lossy()
            )
        );
    }

    #[test]
    fn ad_brief_is_not_a_lesson() {
        let c = Ctx::new("ad-brief");
        let recipes = [recipe("ad", Engine::Film)];
        let mut b = BuildRequest {
            recipe: Some("ad".to_string()),
            topic: Some("Студия".to_string()),
            text: Some("https://example.org".to_string()),
            ..Default::default()
        };
        let ad = c.build(&recipes, &TmpTexts, &b).expect("ad");
        assert_eq!(ad.name, "Студия");
        b.text = None;
        assert!(matches!(
            c.build(&recipes, &TmpTexts, &b),
            Err(BuildError::BadAdBrief)
        ));
    }

    #[test]
    fn text_file_missing_message_depends_on_engine() {
        // Program.cs:251: film → «Нет файла текста урока», иначе → «Нет файла текста».
        let c = Ctx::new("tf-miss");
        let photo = [recipe("photo", Engine::Comfy)];
        let lesson = [recipe("lesson", Engine::Film)];
        let b_photo = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text_file: Some(r"C:\nope\t.md".to_string()),
            ..Default::default()
        };
        let e1 = c.build(&photo, &TmpTexts, &b_photo).expect_err("отказ");
        assert_eq!(e1.to_string(), "Нет файла текста: C:\\nope\\t.md");
        let b_film = BuildRequest {
            recipe: Some("lesson".to_string()),
            topic: Some("тема".to_string()),
            text_file: Some(r"C:\nope\t.md".to_string()),
            ..Default::default()
        };
        let e2 = c.build(&lesson, &TmpTexts, &b_film).expect_err("отказ");
        assert_eq!(e2.to_string(), "Нет файла текста урока: C:\\nope\\t.md");
    }

    #[test]
    fn text_file_inside_sandbox_becomes_idea() {
        // Program.cs:253–254: текст читается в idea; textFileDir → project урока.
        let mut c = Ctx::new("tf-in");
        let recipes = [recipe("photo", Engine::Comfy)];
        let inside = PathBuf::from(&c.ai_root).join("doc.md");
        fs::write(&inside, "содержимое файла").expect("файл");
        c.existing.push(inside.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text_file: Some(inside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.idea, "содержимое файла");
    }

    #[test]
    fn extra_file_outside_sandbox_rejected_verbatim() {
        // Program.cs:268 дословно (parity-map:32); film-ветка.
        let mut c = Ctx::new("xf-out");
        let recipes = [recipe("lesson", Engine::Film)];
        let doc = PathBuf::from(&c.ai_root)
            .join("Раздел")
            .join("Урок")
            .join("doc.md");
        fs::create_dir_all(doc.parent().expect("родитель")).expect("каталог");
        fs::write(&doc, "длинный текст урока больше двадцати символов").expect("файл");
        c.existing.push(doc.clone());
        let outside = TmpFacts::dir("xf-outside").join("research.md");
        fs::write(&outside, "исследование").expect("файл");
        c.existing.push(outside.clone());
        let b = BuildRequest {
            recipe: Some("lesson".to_string()),
            topic: Some("тема".to_string()),
            name: Some("Раздел/Урок".to_string()),
            text_file: Some(doc.to_string_lossy().to_string()),
            extra_file: Some(outside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("отказ");
        assert_eq!(
            err.to_string(),
            format!(
                "Доп. материал вне песочницы ({} и папки проектов): {}",
                c.ai_root,
                outside.to_string_lossy()
            )
        );
    }

    #[test]
    fn extra_file_missing_is_not_rejected() {
        // Program.cs:266–271: «if … && File.Exists(xf)» — нет файла → песочница НЕ проверяется,
        // Extra = b["extra"] ?? "" (271). Мутационно: снятие File.Exists дало бы отказ.
        let mut c = Ctx::new("xf-miss");
        let recipes = [recipe("lesson", Engine::Film)];
        let doc = PathBuf::from(&c.ai_root).join("doc.md");
        fs::write(&doc, "длинный текст урока больше двадцати символов").expect("файл");
        c.existing.push(doc.clone());
        let b = BuildRequest {
            recipe: Some("lesson".to_string()),
            topic: Some("тема".to_string()),
            name: Some("Раздел/Урок".to_string()),
            text_file: Some(doc.to_string_lossy().to_string()),
            extra_file: Some(r"C:\nope\research.md".to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.extra, "");
    }

    #[test]
    fn extra_file_missing_falls_back_to_extra_string() {
        // M2 (Program.cs:266–271): «extraFile непуст, но файла нет» → else-ветка C#:
        // Extra = b["extra"] ?? "" — строка НЕ теряется. Мутационно: возврат к if/else без
        // покрытия «нет файла» сделал бы этот тест красным (extra == "").
        let mut c = Ctx::new("xf-fallback");
        let recipes = [recipe("lesson", Engine::Film)];
        let doc = PathBuf::from(&c.ai_root).join("doc.md");
        fs::write(&doc, "длинный текст урока больше двадцати символов").expect("файл");
        c.existing.push(doc.clone());
        let b = BuildRequest {
            recipe: Some("lesson".to_string()),
            topic: Some("тема".to_string()),
            name: Some("Раздел/Урок".to_string()),
            text_file: Some(doc.to_string_lossy().to_string()),
            extra_file: Some(r"C:\nope\research.md".to_string()),
            extra: Some("строка урока".to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(
            job.extra, "строка урока",
            "b[\"extra\"] не теряется при отсутствующем extraFile"
        );
    }

    #[test]
    fn project_folder_is_sandbox_root() {
        // Program.cs:221–223: folder проекта — корень песочницы; вне AiRoot, но в проекте — ок.
        let mut c = Ctx::new("proj-root");
        let proj_dir = TmpFacts::dir("proj-folder");
        c.projects.push(ProjectEntry {
            base: Project {
                id: "p".to_string(),
                name: "P".to_string(),
                folder: proj_dir.to_string_lossy().to_string(),
                output_root: String::new(),
                brand: false,
                style: String::new(),
            },
            topic_match: Vec::new(),
        });
        let recipes = [recipe("photo", Engine::Comfy)];
        let inside = proj_dir.join("lesson.md");
        fs::write(&inside, "текст").expect("файл");
        c.existing.push(inside.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text_file: Some(inside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("в проекте — ок");
        assert_eq!(job.idea, "текст");
    }

    #[test]
    fn no_recipe_and_bad_topic_verbatim() {
        // Program.cs:207/209 дословно.
        let c = Ctx::new("basic");
        let recipes = [recipe("photo", Engine::Comfy)];
        let e1 = c
            .build(&recipes, &TmpTexts, &BuildRequest::default())
            .expect_err("нет рецепта");
        assert_eq!(e1.to_string(), "Не выбрано, что создать.");
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема: со двоеточием".to_string()),
            text: Some("текст".to_string()),
            ..Default::default()
        };
        let e2 = c.build(&recipes, &TmpTexts, &b).expect_err("плохая тема");
        assert_eq!(e2.to_string(), "Тема — имя папки без \\ / : * ? \" < > |");
        // MINOR-3: control-символы 0–31 (C# Path.GetInvalidFileNameChars на Windows) — отклонение.
        // Мутационно-атрибутируемо: удаление `is_control()` из valid_topic красит этот assert.
        let b_ctrl = BuildRequest {
            topic: Some("тема\u{1}".to_string()),
            ..b
        };
        let e3 = c
            .build(&recipes, &TmpTexts, &b_ctrl)
            .expect_err("control-символ в теме");
        assert_eq!(e3.to_string(), "Тема — имя папки без \\ / : * ? \" < > |");
    }

    #[test]
    fn idea_required_and_too_short_verbatim() {
        // Program.cs:309/311–312 дословно.
        let c = Ctx::new("idea");
        let recipes = [recipe("photo", Engine::Comfy)];
        let e1 = c
            .build(
                &recipes,
                &TmpTexts,
                &BuildRequest {
                    recipe: Some("photo".to_string()),
                    topic: Some("тема".to_string()),
                    ..Default::default()
                },
            )
            .expect_err("нет идеи");
        assert_eq!(e1.to_string(), "Напиши или вставь текст задачи.");
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("ыа".to_string()),
            ..Default::default()
        };
        let e2 = c.build(&recipes, &TmpTexts, &b).expect_err("короткий");
        assert_eq!(
            e2.to_string(),
            "Текст «ыа» слишком короткий — похоже на случайное нажатие. Допиши задачу или нажми «Запустить всё равно»."
        );
        // force=true — проходит (Program.cs:311).
        let b2 = BuildRequest {
            force: Some(true),
            ..b
        };
        assert!(c.build(&recipes, &TmpTexts, &b2).is_ok());
    }

    #[test]
    fn lesson_branch_requires_name_and_long_text() {
        // Program.cs:262/275 дословно.
        let c = Ctx::new("lesson");
        let recipes = [recipe("lesson", Engine::Film)];
        let e1 = c
            .build(
                &recipes,
                &TmpTexts,
                &BuildRequest {
                    recipe: Some("lesson".to_string()),
                    topic: Some("тема".to_string()),
                    text: Some("длинный текст урока больше двадцати символов".to_string()),
                    ..Default::default()
                },
            )
            .expect_err("нет имени");
        assert_eq!(
            e1.to_string(),
            "Нужно имя урока: «Раздел/Урок», например 03-Threading/Lock."
        );
        let e2 = c
            .build(
                &recipes,
                &TmpTexts,
                &BuildRequest {
                    recipe: Some("lesson".to_string()),
                    topic: Some("тема".to_string()),
                    name: Some("Раздел/Урок".to_string()),
                    text: Some("кратко".to_string()),
                    ..Default::default()
                },
            )
            .expect_err("короткий текст урока");
        assert_eq!(
            e2.to_string(),
            "Нужен текст урока (doc.md): --text-file или text."
        );
    }

    #[test]
    fn plugin_gate_runs_before_sandbox_and_is_verbatim() {
        // Program.cs:239–240: плагин не готов → отказ ДО песочницы файлов.
        let mut c = Ctx::new("plugin");
        let mut r = recipe("myplug", Engine::Comfy);
        r.plugin_dir = Some(TmpFacts::dir("plug").to_string_lossy().to_string());
        r.workflow = Some("wf.json".to_string());
        let recipes = [r];
        let outside = TmpFacts::dir("plug-outside").join("p.md");
        fs::write(&outside, "x").expect("файл");
        c.existing.push(outside.clone());
        let b = BuildRequest {
            recipe: Some("myplug".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            prompt_file: Some(outside.to_string_lossy().to_string()),
            ..Default::default()
        };
        let err = c
            .build(&recipes, &TmpTexts, &b)
            .expect_err("плагин не готов");
        assert!(
            err.to_string().starts_with("Плагин «myplug» не готов: "),
            "получено: {err}"
        );
        assert!(err.to_string().contains("нет файла граф: wf.json"));
    }

    #[test]
    fn license_gate_in_plugin_problems() {
        // Лицензия вне allowlist — проблема плагина (Recipes.cs:196–199; правило 3).
        let c = Ctx::new("lic");
        let mut r = recipe("myplug", Engine::Comfy);
        r.plugin_dir = Some(TmpFacts::dir("lic-plug").to_string_lossy().to_string());
        r.uses.push(crate::recipe::Component {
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
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("лицензия");
        assert!(
            err.to_string()
                .contains("лицензии нет в списке разрешённых")
        );
    }

    #[test]
    fn mesh_image_missing_verbatim() {
        // Program.cs:290 дословно.
        let c = Ctx::new("mesh");
        let recipes = [recipe("3d", Engine::Mesh)];
        let b = BuildRequest {
            recipe: Some("3d".to_string()),
            topic: Some("тема".to_string()),
            image: Some(r"C:\nope\img.png".to_string()),
            ..Default::default()
        };
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("нет картинки");
        assert_eq!(err.to_string(), "Нет файла картинки: C:\\nope\\img.png");
    }

    #[test]
    fn mesh_detail_unknown_and_size_range() {
        // Program.cs:292/293-296 дословно.
        let c = Ctx::new("mesh2");
        let mut r = recipe("3d", Engine::Mesh);
        r.levels
            .insert("low".to_string(), crate::recipe::MeshLevel::default());
        r.levels
            .insert("high".to_string(), crate::recipe::MeshLevel::default());
        let recipes = [r];
        let base = BuildRequest {
            recipe: Some("3d".to_string()),
            topic: Some("тема".to_string()),
            text: Some("нормальный текст задачи про предмет".to_string()),
            ..Default::default()
        };
        let mut b = base.clone();
        b.detail = Some("turbo".to_string());
        let err = c
            .build(&recipes, &TmpTexts, &b)
            .expect_err("неизвестный уровень");
        assert_eq!(err.to_string(), "Нет уровня детализации «turbo»: low, high");
        let mut b = base.clone();
        b.size_cm = Some(0.5);
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("размер < 1");
        assert_eq!(
            err.to_string(),
            "Размер 0.5 см — вне 1…1000 см (наибольшая сторона предмета)."
        );
        let mut b = base;
        b.size_cm = Some(25.0);
        let job = c
            .build(&recipes, &TmpTexts, &b)
            .expect("размер в диапазоне");
        assert!(
            (job.size_cm - 25.0).abs() < f64::EPSILON,
            "size_cm в задаче: {}",
            job.size_cm
        );
    }

    #[test]
    fn mesh_raw_mesh_validation() {
        // Program.cs:298-304: только существующий .glb внутри общего output.
        let mut c = Ctx::new("mesh3");
        let recipes = [recipe("3d", Engine::Mesh)];
        let base = BuildRequest {
            recipe: Some("3d".to_string()),
            topic: Some("тема".to_string()),
            text: Some("нормальный текст задачи про предмет".to_string()),
            ..Default::default()
        };
        let outside = r"C:\outside\m.glb".to_string();
        c.existing.push(PathBuf::from(&outside));
        let mut b = base.clone();
        b.raw_mesh = Some(outside.clone());
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("вне output");
        assert_eq!(
            err.to_string(),
            format!("Нет сырой модели для доработки: {outside}")
        );

        let inside_txt = PathBuf::from(&c.output_root)
            .join("m.txt")
            .to_string_lossy()
            .into_owned();
        c.existing.push(PathBuf::from(&inside_txt));
        let mut b = base.clone();
        b.raw_mesh = Some(inside_txt.clone());
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("не glb");
        assert_eq!(
            err.to_string(),
            format!("Нет сырой модели для доработки: {inside_txt}")
        );

        let inside_glb = PathBuf::from(&c.output_root)
            .join("m.glb")
            .to_string_lossy()
            .into_owned();
        c.existing.push(PathBuf::from(&inside_glb));
        let mut b = base;
        b.raw_mesh = Some(inside_glb.clone());
        let job = c
            .build(&recipes, &TmpTexts, &b)
            .expect("валидная сырая модель");
        assert_eq!(job.raw_mesh.as_deref(), Some(inside_glb.as_str()));
    }

    #[test]
    fn mesh_refine_and_idea_from_image_name() {
        // Program.cs:305-308: refine как есть; идея — из имени картинки без штампа загрузки.
        let mut c = Ctx::new("mesh4");
        let recipes = [recipe("3d", Engine::Mesh)];
        let image = PathBuf::from(&c.output_root)
            .join("20260101-120000_cat статуя.png")
            .to_string_lossy()
            .into_owned();
        c.existing.push(PathBuf::from(&image));
        let b = BuildRequest {
            recipe: Some("3d".to_string()),
            topic: Some("тема".to_string()),
            image: Some(image),
            refine: Some(true),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("mesh по картинке");
        assert_eq!(job.idea, "cat статуя");
        assert!(job.refine);
    }

    #[test]
    fn image_required_verbatim() {
        // Program.cs:313 дословно.
        let c = Ctx::new("imgreq");
        let mut r = recipe("photo-edit", Engine::Comfy);
        r.image_required = true;
        let recipes = [r];
        let b = BuildRequest {
            recipe: Some("photo-edit".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            ..Default::default()
        };
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("нет картинки");
        assert_eq!(err.to_string(), "Перетащи картинку, которую правим.");
    }

    #[test]
    fn defaults_and_clamps_match_csharp() {
        // Program.cs:210/229–231/256: дефолты и clamp'ы.
        let c = Ctx::new("defaults");
        let recipes = [recipe("photo", Engine::Comfy)];
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            count: Some(99),
            duration: Some(1),
            aspect: Some("21:9".to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.count, 8, "clamp(1,8)");
        assert_eq!(job.duration, 3, "clamp(3,10)");
        assert_eq!(job.aspect, "16:9", "неизвестный aspect → 16:9");
        // vary = clamp(Int("vary", 1), 1, count) (Program.cs:256): payload vary отсутствует → 1.
        assert_eq!(job.vary, 1);
    }

    #[test]
    fn topic_normalization() {
        // NormTopic (Program.cs:1289): «Раздел\Урок» → «Раздел/Урок».
        let c = Ctx::new("topic");
        let recipes = [recipe("photo", Engine::Comfy)];
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some(" Раздел \\ Урок ".to_string()),
            text: Some("текст задачи".to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.topic, "Раздел/Урок");
    }

    #[test]
    fn project_resolution_explicit_then_topic_match_then_active() {
        // Projects.Resolve (Projects.cs:76–84): явный id → topicMatch → активный → первый.
        let mut c = Ctx::new("proj-res");
        c.projects.push(ProjectEntry {
            base: Project {
                id: "general".to_string(),
                name: "Общий".to_string(),
                folder: String::new(),
                output_root: String::new(),
                brand: false,
                style: String::new(),
            },
            topic_match: Vec::new(),
        });
        c.projects.push(ProjectEntry {
            base: Project {
                id: "project".to_string(),
                name: "Project".to_string(),
                folder: String::new(),
                output_root: String::new(),
                brand: true,
                style: String::new(),
            },
            topic_match: vec!["проект".to_string()],
        });
        c.active_project = Some("general".to_string());
        let recipes = [recipe("photo", Engine::Comfy)];
        // По теме (topicMatch) — бренд проекта.
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("задача про проект".to_string()),
            text: Some("текст задачи".to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.project_id.as_deref(), Some("project"));
        assert!(job.brand);
        // Явный projectId перекрывает topicMatch.
        let b2 = BuildRequest {
            project_id: Some("general".to_string()),
            ..b
        };
        let job2 = c.build(&recipes, &TmpTexts, &b2).expect("ок");
        assert_eq!(job2.project_id.as_deref(), Some("general"));
        assert!(!job2.brand);
    }

    #[test]
    fn output_root_only_when_differs_from_common() {
        // Program.cs:237: OutputRoot в Job — только если отличается от общей.
        let mut c = Ctx::new("outroot");
        c.projects.push(ProjectEntry {
            base: Project {
                id: "p".to_string(),
                name: "P".to_string(),
                folder: String::new(),
                output_root: r"D:\Projects\out".to_string(),
                brand: false,
                style: String::new(),
            },
            topic_match: Vec::new(),
        });
        let recipes = [recipe("photo", Engine::Comfy)];
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.output_root.as_deref(), Some(r"D:\Projects\out"));
    }

    #[test]
    fn queue_sink_gate_order_holds_on_valid_request() {
        // Валидный запрос: BuildJob ок → sink.added непустой (гейт не ломает happy path).
        let c = Ctx::new("sink-ok");
        let recipes = [recipe("photo", Engine::Comfy)];
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            ..Default::default()
        };
        let mut sink = QueueSink::default();
        c.with_ctx(&recipes, |ctx| sink.enqueue(&ctx, &TmpTexts, &b))
            .expect("ок");
        assert_eq!(sink.added.len(), 1);
    }

    #[test]
    fn symlink_to_outside_is_rejected_by_final_target() {
        // Program.cs:219: ResolveLinkTarget(true) — конечная цель; ссылка внутри песочницы
        // на файл вне → отказ. Мутационно: без резолва ссылки тест покраснел бы (приняли б).
        let mut c = Ctx::new("link");
        let recipes = [recipe("photo", Engine::Comfy)];
        let outside = TmpFacts::dir("link-outside").join("secret.md");
        fs::write(&outside, "секрет").expect("файл");
        c.existing.push(outside.clone());
        let link = PathBuf::from(&c.ai_root).join("link.md");
        // File.Exists(link) в C# — true (ссылка существует как файл); existence-факт задаём явно.
        c.existing.push(link.clone());
        c.facts.links.push((link.clone(), outside));
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            prompt_file: Some(link.to_string_lossy().to_string()),
            ..Default::default()
        };
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("отказ");
        assert!(
            err.to_string().starts_with("Файл промпта вне песочницы"),
            "получено: {err}"
        );
    }

    #[test]
    fn full_path_normalization_used_in_messages() {
        // Сообщения несут исходный путь payload (C#: {pfile}/{tf}/{xf} — как введено).
        let c = Ctx::new("msg-path");
        let recipes = [recipe("photo", Engine::Comfy)];
        let weird = r"C:\Users\x\..\..\secret.md";
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            prompt_file: Some(weird.to_string()),
            ..Default::default()
        };
        let err = c.build(&recipes, &TmpTexts, &b).expect_err("отказ");
        assert!(err.to_string().ends_with(weird), "получено: {err}");
    }

    #[test]
    fn image_outside_sandbox_is_intentionally_allowed() {
        // Р30 (Program.cs:214–215): b["image"] вне песочницы намеренно — не отказ.
        let mut c = Ctx::new("img-outside");
        let recipes = [recipe("photo", Engine::Comfy)];
        let img = TmpFacts::dir("img-anywhere").join("ref.png");
        fs::write(&img, "png").expect("файл");
        c.existing.push(img.clone());
        let b = BuildRequest {
            recipe: Some("photo".to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            image: Some(img.to_string_lossy().to_string()),
            ..Default::default()
        };
        let job = c.build(&recipes, &TmpTexts, &b).expect("ок");
        assert_eq!(job.image.as_deref(), Some(img.to_string_lossy().as_ref()));
    }

    #[test]
    fn detail_level_selection_matches_csharp() {
        // Gap 3.6 (#39, SelfTest.cs:185 / Program.cs:231): detail — известный уровень
        // идёт как дан, иначе default_level ?? первый уровень в порядке файла.
        let c = Ctx::new("detail");
        let r3d: Recipe = serde_json::from_str(
            r#"{"key":"3d","engine":"mesh","levels":{"high":{"faces":60000},"low":{"faces":5000},"mid":{}},"defaultLevel":"mid"}"#,
        )
        .expect("рецепт 3D с уровнями");
        let r_nodflt: Recipe = serde_json::from_str(
            r#"{"key":"3d2","engine":"mesh","levels":{"high":{"faces":60000},"low":{"faces":5000}}}"#,
        )
        .expect("рецепт 3D без defaultLevel");
        let recipes = [r3d, r_nodflt];
        let mk = |detail: Option<&str>, recipe_key: &str| BuildRequest {
            recipe: Some(recipe_key.to_string()),
            topic: Some("тема".to_string()),
            text: Some("текст задачи".to_string()),
            detail: detail.map(str::to_string),
            ..Default::default()
        };
        // Известный уровень — как дан.
        let job = c
            .build(&recipes, &TmpTexts, &mk(Some("low"), "3d"))
            .expect("ок");
        assert_eq!(job.detail, "low");
        // Без detail — default_level.
        let job = c.build(&recipes, &TmpTexts, &mk(None, "3d")).expect("ок");
        assert_eq!(job.detail, "mid", "уровень по умолчанию");
        // Неизвестный уровень у mesh-рецепта — отказ mesh-ветки (Program.cs:292):
        // fallback строки 231 (:231) не спасает, когда detail задан явно.
        let err = c
            .build(&recipes, &TmpTexts, &mk(Some("xxx"), "3d"))
            .expect_err("неизвестный уровень mesh — отказ");
        assert_eq!(
            err.to_string(),
            "Нет уровня детализации «xxx»: high, low, mid"
        );
        // Без defaultLevel — первый уровень в порядке файла (SelfTest.cs:185).
        let job = c.build(&recipes, &TmpTexts, &mk(None, "3d2")).expect("ок");
        assert_eq!(job.detail, "high");
    }
}
