//! Реестр проектов — `Projects` (Projects.cs, 195 строк; parity-map:106,153) — задача 3.5.
//!
//! Проект = контекст генерации: свои папки, голос по умолчанию, бренд и стиль. Реестр лежит в
//! `app\projects.json` (`{ active, projects:[…] }`); «никаких проектных имён в коде ядра» — всё в
//! реестре (parity-map:153): Seed (Projects.cs:19–32) переносит бывшие зашитые значения
//! (general/brand/ponial).
//!
//! ## Граница I/O (AGENTS.md крейта: «без I/O кроме settings») — образец 3.2
//!
//! В `src/` НОЛЬ I/O: текст `projects.json` приходит параметром ([`parse_registry`],
//! [`load_registry`]), факты существования файлов — через [`FsFacts`] ([`brand_file`],
//! [`prompt_path`]). C# `Root()`/`Write()` (чтение файла, запись Seed, мутации с записью)
//! разделены: чистая логика — здесь, диск — вызывающая сторона (CLI/api): прочитать текст →
//! [`load_registry`] → при [`RegistryLoad::Seed`] записать Seed (атомарная схема `.tmp`→`.bak` —
//! 3.3/3.4). Битый/отсутствующий файл → Seed (C# `Root()` затирает битый файл Seed'ом —
//! Projects.cs:41–43).
//!
//! ## Паритет (дословно Projects.cs)
//!
//! [`ProjectRegistry::seed`] (Seed), [`find`] (Find), [`resolve`] (Resolve: явный id → тема →
//! активный → первый → Seed general), [`state`] (State), [`active_id`] (`ActiveId`),
//! [`output_root`]/[`default_voice`]/[`style`]/[`brand`]/[`lesson_dir`]/[`default_voice_of`]
//! (`Str`-хелперы: `Trim`, пустое → дефолт), [`brand_file`], [`prompt_path`] (Projects.cs:98–104
//! — резолв промптов 3.1: `promptsDir` проекта важнее `app\prompts`), [`roots`] (`OutputRoot` +
//! `outputRoot` проектов; `folder` НЕ входит — корни песочницы `InProject` — `sandbox.rs`, 3.2),
//! [`add`]/[`update`]/[`activate`]/[`delete`] + валидация (сообщения дословно; SelfTest.cs:438–441).
//!
//! ## Отклонения (для decisions.md — отчёт 3.5)
//!
//! 1. 0 I/O в `src/` (образец 3.2): C# `Root()` читает файл и пишет Seed сам; здесь текст —
//!    параметром, запись — вызывающая сторона.
//! 2. Строгая типизация serde против `ToString()`-снисходительности C#: поле неверного типа →
//!    весь файл → Seed (fail-closed); C# держал бы реестр со строкой или упал на `GetValue<bool>`
//!    (`Brand`, Projects.cs:90).
//! 3. `find` — Unicode-lowercase с обеих сторон (как `topicMatch` в `resolve`) вместо
//!    C# `OrdinalIgnoreCase`: экзотика folding (турецкая I и т.п.) не равна, направление
//!    безопасное (id — ASCII-слаги). `roots` — по-прежнему ASCII-фолдинг.
//! 4. `topicMatch` в реестре — строгий `Vec<String>`: C# на строке вместо массива упал бы
//!    (`AsArray`), здесь — Seed (fail-closed).
//! 5. Неизвестные JSON-поля теряются при пересохранении (C# `JsonObject` хранит их).
//! 6. Явный `null` поля в теле запроса ≠ отсутствие поля (типизированное тело): C# считал бы
//!    `null` значением «очистить в пустое» (Projects.cs:168 `ContainsKey`), здесь поле
//!    пропускается.
//! 7. Лимит имени (60) — из настроек (`Settings::project_name_max_len`, Projects.cs:124 в C# —
//!    хардкод); ТЕКСТ ошибки дословен C# (число в нём зафиксировано).
//! 8. Длина имени — кодовые точки (`chars().count()`), C# — единицы UTF-16 (расходятся на
//!    astral-символах); slug: `is_alphanumeric` ≈ C# `char.IsLetterOrDigit` (Unicode-классы).
//! 9. Без блокировки (C# `Lock Gate`, Projects.cs:15): чистые функции, мутации сериализует
//!    вызывающая сторона (owner-loop/api — TODO).

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sandbox::FsFacts;
use crate::settings::Settings;

/// Ошибки реестра проектов — тексты дословно как C# (Projects.cs:123–132,142,166,176,187–189;
/// SelfTest.cs:441).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProjectsError {
    /// C#: «У проекта нужно имя.» (Projects.cs:123).
    #[error("У проекта нужно имя.")]
    NoName,
    /// C#: «Имя проекта — не длиннее 60 знаков.» (Projects.cs:124). Число — из
    /// [`Settings::project_name_max_len`]; текст дословен (отклонение 7).
    #[error("Имя проекта — не длиннее 60 знаков.")]
    NameTooLong,
    /// C#: ««{label}»: нужен полный путь, например D:\Projects\Имя.» (Projects.cs:131).
    #[error("«{label}»: нужен полный путь, например D:\\Projects\\Имя.")]
    NeedFullPath { label: &'static str },
    /// C#: ««{label}»: в пути лишние знаки.» (Projects.cs:132: `*?\"<>|`).
    #[error("«{label}»: в пути лишние знаки.")]
    BadCharsInPath { label: &'static str },
    /// C#: «Проект «{name}» уже есть.» (Projects.cs:142).
    #[error("Проект «{name}» уже есть.")]
    Duplicate { name: String },
    /// C#: «Нет такого проекта.» (Projects.cs:166,176,187).
    #[error("Нет такого проекта.")]
    NotFound,
    /// C#: «Проект «Общий» убрать нельзя — на него падают задачи без проекта.» (Projects.cs:188).
    #[error("Проект «Общий» убрать нельзя — на него падают задачи без проекта.")]
    GeneralProtected,
    /// C#: «В очереди есть незавершённые задачи этого проекта — сначала дождись их или отмени.»
    /// (Projects.cs:189; `inUse` — Dashboard.cs:188: живые задачи `waiting`/`paused`/`running`).
    #[error("В очереди есть незавершённые задачи этого проекта — сначала дождись их или отмени.")]
    InUse,
    /// Файл `projects.json` не разобрался (битый JSON / не объект / нет `projects[]`). C#
    /// `Root()` (Projects.cs:39–44) в этом случае берёт Seed и перезаписывает файл; сообщение —
    /// для вызывающей стороны (журнал/владелец).
    #[error(
        "projects.json разобрать не удалось: {reason} — работает Seed (C# Root() перезаписывает файл сразу)"
    )]
    Parse { reason: String },
}

/// Запись реестра — проект (Projects.cs:8–11,24–30): id, имя, папки, бренд, стиль.
///
/// Имена полей — `camelCase` как в реальном `app\projects.json` (пишет C#). Отсутствующие поля
/// получают дефолты (`#[serde(default)]`: строки — `""`, `brand` — false, `topicMatch` — []) —
/// паритет C# `Str()` (Projects.cs:86: null/missing → `""`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    /// Рабочая папка проекта (C# `folder`). Пусто — не корень песочницы (sandbox.rs, 3.2).
    pub folder: String,
    /// Куда класть результат (C# `outputRoot`); пусто — общая `D:\AI\output` ([`output_root`]).
    pub output_root: String,
    /// Id голоса из `app\voices` по умолчанию (C# `defaultVoice`).
    pub default_voice: String,
    /// Приписка к промпту: «спокойный свет, латунь» (C# `style`).
    pub style: String,
    /// Папка промптов проекта (C# `promptsDir`); пусто — `app\prompts` ([`prompt_path`]).
    pub prompts_dir: String,
    /// Подмешивать правила бренда (C# `brand`).
    pub brand: bool,
    /// Файл правил бренда для брифа (C# `brandBriefFile`).
    pub brand_brief_file: String,
    /// Файл правил бренда для генераторов (C# `brandGenFile`).
    pub brand_gen_file: String,
    /// Подстроки темы: старые задачи без проекта относятся к проекту ([`resolve`]).
    pub topic_match: Vec<String>,
    /// Шаблон роликов-уроков (C# `lessonVideoDir`).
    pub lesson_video_dir: String,
}

/// Корень `projects.json`: `{ active, projects[] }` (Projects.cs:19–32).
///
/// `projects` — обязательное поле (C# `Root()`: объект без `projects[]` → Seed, Projects.cs:40);
/// `active` — непустое значение иначе «general» ([`active_id`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRegistry {
    #[serde(default)]
    pub active: String,
    pub projects: Vec<Project>,
}

/// Seed реестра — записи, которые заводятся при первом запуске (Projects.cs:18–32): бывшие
/// зашитые значения переехали сюда («никаких проектных имён в коде ядра» — parity-map:153).
///
/// Пути бренда — из настроек: `brandBriefFile` = `AiRoot\studio\brand.md`, `brandGenFile` =
/// `AppDir\prompts\brand_gen.md`, `lessonVideoDir` Ponial = `s.LessonVideoDir` (Projects.cs:27,30).
#[must_use]
pub fn seed(s: &Settings) -> ProjectRegistry {
    ProjectRegistry {
        active: "general".to_string(),
        projects: vec![
            // C# Projects.cs:24–25: general («Общий») — всё пусто, brand=false.
            Project {
                id: "general".to_string(),
                name: "Общий".to_string(),
                ..Project::default()
            },
            // Нейтральный бренд-проект: имя конкретного внешнего проекта из seed
            // удалено 13.12.2026 (D:/AI не знает о чужих проектах); topicMatch по id.
            Project {
                id: "brand".to_string(),
                name: "Brand".to_string(),
                folder: String::new(),
                brand: true,
                brand_brief_file: Path::new(&s.ai_root)
                    .join("studio")
                    .join("brand.md")
                    .to_string_lossy()
                    .into_owned(),
                brand_gen_file: s
                    .data_dir()
                    .join("prompts")
                    .join("brand_gen.md")
                    .to_string_lossy()
                    .into_owned(),
                topic_match: vec!["brand".to_string()],
                ..Project::default()
            },
            // C# Projects.cs:29–30: ponial — lessonVideoDir из настроек.
            Project {
                id: "ponial".to_string(),
                name: "Ponial".to_string(),
                folder: r"D:\Projects\Local\PetProjects\Ponial".to_string(),
                topic_match: vec!["ponial".to_string()],
                lesson_video_dir: s.lesson_video_dir.clone(),
                ..Project::default()
            },
        ],
    }
}

/// Разобрать текст `projects.json` (json5 — как `settings.json`/`recipes.json`: C#
/// `Settings.Json` = `ReadCommentHandling.Skip` + `AllowTrailingCommas`).
///
/// BOM снимается (C# `File.ReadAllText` снимает его сам — Settings.cs:95; урок 3.4).
/// Годен только объект с массивом `projects` (C# `Root()`: Projects.cs:40:
/// `is JsonObject o && o["projects"] is JsonArray`).
///
/// # Errors
///
/// [`ProjectsError::Parse`] — битый JSON, не объект или нет `projects[]` (C# в этом случае
/// берёт Seed и перезаписывает файл — Projects.cs:41–43).
pub fn parse_registry(text: &str) -> Result<ProjectRegistry, ProjectsError> {
    let t = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    json5::from_str::<ProjectRegistry>(t).map_err(|e| ProjectsError::Parse {
        reason: e.to_string(),
    })
}

/// Решение [`parse_registry`] глазами C# `Root()` (Projects.cs:34–45).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryLoad {
    /// Файл разобран — работаем с ним (C# `Root()`: `return o`).
    FromFile(ProjectRegistry),
    /// Файла нет / текст не читается / битый / не тот формат → Seed. Вызывающая сторона
    /// записывает Seed на диск (C# `Root()`: Projects.cs:41–43 — битый файл затирается Seed'ом).
    Seed(ProjectRegistry),
}

/// [`parse_registry`] + ветка Seed — чистая часть C# `Root()` (чтение файла — вызывающая
/// сторона: `None` = файла нет или прочитать не удалось; C# `catch { }` — Projects.cs:40).
#[must_use]
pub fn load_registry(text: Option<&str>, seed: &ProjectRegistry) -> RegistryLoad {
    match text.and_then(|t| parse_registry(t).ok()) {
        Some(reg) => RegistryLoad::FromFile(reg),
        None => RegistryLoad::Seed(seed.clone()),
    }
}

/// C# `ActiveId` (Projects.cs:57): непустой `active` → он (БЕЗ `Trim` — `Length > 0`);
/// иначе «general».
#[must_use]
pub fn active_id(reg: &ProjectRegistry) -> &str {
    if reg.active.is_empty() {
        "general"
    } else {
        &reg.active
    }
}

/// Состояние реестра для UI (C# `State`, Projects.cs:61–66): активный разрешается
/// `Find(active)` → `Find("general")` → первый; `projects` — копия (C# `DeepClone`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    /// Id активного проекта; «general» — когда найти некого (реестр пуст).
    pub active: String,
    /// Копия записей реестра.
    pub projects: Vec<Project>,
}

/// C# `State` (Projects.cs:61–66) — `GET /api/projects` (Dashboard.cs:183).
#[must_use]
pub fn state(reg: &ProjectRegistry) -> State {
    let active = find(reg, &reg.active)
        .or_else(|| find(reg, "general"))
        .or_else(|| reg.projects.first());
    State {
        // C#: active?["id"]?.ToString() ?? "general" — найденный id (даже пустой) иначе «general».
        active: active.map_or_else(|| "general".to_string(), |p| p.id.clone()),
        projects: reg.projects.clone(),
    }
}

/// C# `Find` (Projects.cs:68–73): пустое/пробельное → `None`; первое совпадение по `id` или
/// `name`.
///
/// Регистр: Unicode-lowercase с обеих сторон (как `topicMatch` в [`resolve`]);
/// C# `OrdinalIgnoreCase` ближе, но не равен в экзотике (отклонение 3).
#[must_use]
pub fn find<'a>(reg: &'a ProjectRegistry, id_or_name: &str) -> Option<&'a Project> {
    if id_or_name.trim().is_empty() {
        return None;
    }
    let needle = id_or_name.to_lowercase();
    reg.projects
        .iter()
        .find(|p| p.id.to_lowercase() == needle || p.name.to_lowercase() == needle)
}

/// Проект задачи (C# `Resolve`, Projects.cs:76–84).
///
/// Явный id/имя → по подстроке темы
/// (`topicMatch`, регистронезависимо — как `topic.to_lowercase().contains` в 3.2, `build_job.rs`)
/// → активный ([`active_id`]) → первый. Никогда не пуст: реестр пуст → Seed general
/// (C#: Projects.cs:83 `Seed(s)["projects"]![0]`).
///
/// [`Cow::Borrowed`] — запись из реестра; [`Cow::Owned`] — Seed general (реестр пуст).
#[must_use]
pub fn resolve<'a>(
    reg: &'a ProjectRegistry,
    project_id: Option<&str>,
    topic: &str,
) -> Cow<'a, Project> {
    // C#: if (Find(s, projectId) is { } e) return e; — Find сам отсекает пустое.
    if let Some(pid) = project_id {
        if let Some(p) = find(reg, pid) {
            return Cow::Borrowed(p);
        }
    }
    // C#: foreach p → foreach topicMatch → sub Length > 0 && topic.Contains(sub).
    // Sub не тримится (C# не тримит при резолве — Trim только в NormMatch при записи).
    for p in &reg.projects {
        for m in &p.topic_match {
            if !m.is_empty() && topic.to_lowercase().contains(&m.to_lowercase()) {
                return Cow::Borrowed(p);
            }
        }
    }
    // C#: Find(s, ActiveId(s)) ?? all.FirstOrDefault() ?? Seed(s)["projects"][0].
    if let Some(p) = find(reg, active_id(reg)) {
        return Cow::Borrowed(p);
    }
    reg.projects
        .first()
        .map_or_else(|| Cow::Owned(seed_general()), Cow::Borrowed)
}

/// Seed general (Projects.cs:24–25) — последний резерв [`resolve`] (реестр пуст).
fn seed_general() -> Project {
    Project {
        id: "general".to_string(),
        name: "Общий".to_string(),
        ..Project::default()
    }
}

/// C# `OutputRoot` (Projects.cs:87): `Str(p, "outputRoot")` (с `Trim`) непустой → он;
/// иначе `s.OutputRoot` (общая `D:\AI\output`).
#[must_use]
pub fn output_root(s: &Settings, p: Option<&Project>) -> String {
    let r = p.map_or("", |p| p.output_root.trim());
    if r.is_empty() {
        s.output_root().to_string_lossy().into_owned()
    } else {
        r.to_string()
    }
}

/// C# `DefaultVoice` (Projects.cs:88): непустой `defaultVoice` (с `Trim`) → `Some`, иначе
/// `None` (голоса у проекта нет).
#[must_use]
pub fn default_voice(p: Option<&Project>) -> Option<&str> {
    let v = p?.default_voice.trim();
    if v.is_empty() { None } else { Some(v) }
}

/// C# `Style` (Projects.cs:89): непустой `style` (с `Trim`) → `Some`, иначе `None`.
#[must_use]
pub fn style(p: Option<&Project>) -> Option<&str> {
    let v = p?.style.trim();
    if v.is_empty() { None } else { Some(v) }
}

/// C# `Brand` (Projects.cs:90): `brand == true`; `None` (нет проекта) → false.
#[must_use]
pub fn brand(p: Option<&Project>) -> bool {
    p.is_some_and(|p| p.brand)
}

/// C# `LessonDir` (Projects.cs:91): `lessonVideoDir` найденного проекта (с `Trim`),
/// непустой → `Some`, иначе `None`.
#[must_use]
pub fn lesson_dir<'a>(reg: &'a ProjectRegistry, project_id: Option<&str>) -> Option<&'a str> {
    let p = project_id.and_then(|id| find(reg, id));
    let d = p.map_or("", |p| p.lesson_video_dir.trim());
    if d.is_empty() { None } else { Some(d) }
}

/// C# `DefaultVoiceOf` (Projects.cs:92): [`default_voice`] найденного проекта.
#[must_use]
pub fn default_voice_of<'a>(reg: &'a ProjectRegistry, project_id: Option<&str>) -> Option<&'a str> {
    default_voice(project_id.and_then(|id| find(reg, id)))
}

/// C# `BrandFile` (Projects.cs:94–95): файл правил бренда проекта — `clean=true` для брифа
/// (`brandBriefFile`), иначе для генераторов (`brandGenFile`).
///
/// Нет файла на диске или поле
/// пусто → `None` (правил бренда нет). Существование — [`FsFacts`] (факт диска параметром,
/// образец 3.2).
#[must_use]
pub fn brand_file<'a, F: FsFacts + ?Sized>(
    facts: &F,
    p: Option<&'a Project>,
    clean: bool,
) -> Option<&'a str> {
    let f = p.map_or("", |p| {
        if clean {
            p.brand_brief_file.trim()
        } else {
            p.brand_gen_file.trim()
        }
    });
    if f.is_empty() || !facts.exists(Path::new(f)) {
        None
    } else {
        Some(f)
    }
}

/// Путь системного промпта (C# `PromptPath`, Projects.cs:98–104) — резолв промптов 3.1
/// (`Recipe.prompt` — голые имена, recipe.rs:184–186):
///
/// 1. Имя с корнем (`Path.IsPathRooted`) → как есть: кандидат из песочницы (`app\labs`) или
///    промпт плагина — только полный путь (Projects.cs:100).
/// 2. `promptsDir` проекта непуст И файл там есть → `promptsDir\<FileName>` (Projects.cs:102) —
///    промпт проекта важнее общего.
/// 3. Иначе → `AppDir\prompts\<FileName>` (Projects.cs:103).
///
/// `Path.GetFileName` — хвост после последнего разделителя (каталог в имени отбрасывается);
/// существование — [`FsFacts`]. Чтение файла — вызывающая сторона (C# `File.ReadAllText`,
/// Program.cs:1270).
#[must_use]
pub fn prompt_path<F: FsFacts + ?Sized>(
    facts: &F,
    s: &Settings,
    p: Option<&Project>,
    name: &str,
) -> PathBuf {
    // C#: if (Path.IsPathRooted(name)) return name;
    if is_path_rooted(name) {
        return PathBuf::from(name);
    }
    // C#: var n = Path.GetFileName(name);
    let n = file_name(name);
    // C#: Str(p, "promptsDir") — Trim; File.Exists(Path.Combine(d, n)).
    let d = p.map_or("", |p| p.prompts_dir.trim());
    if !d.is_empty() {
        let cand = Path::new(d).join(n);
        if facts.exists(&cand) {
            return cand;
        }
    }
    // C#: return Path.Combine(s.AppDir, "prompts", n);
    s.data_dir().join("prompts").join(n)
}

/// C# `Roots` (Projects.cs:106–113): корни, внутри которых окно разрешает показывать и
/// открывать файлы (Dashboard.cs:403 `InRoots`).
///
/// Общая `OutputRoot` + непустые `outputRoot`
/// проектов, без дублей (C# `OrdinalIgnoreCase` — здесь ASCII-фолдинг, отклонение 3).
///
/// `folder` проектов НЕ входит: корни песочницы входных файлов (`InProject`, Program.cs:221–223)
/// — `sandbox::Project::roots` (задача 3.2); это другой список.
#[must_use]
pub fn roots(s: &Settings, reg: &ProjectRegistry) -> Vec<String> {
    let mut res = vec![s.output_root().to_string_lossy().into_owned()];
    for p in &reg.projects {
        let r = p.output_root.trim();
        if !r.is_empty() && !res.iter().any(|x| x.eq_ignore_ascii_case(r)) {
            res.push(r.to_string());
        }
    }
    res
}

/// Тело запроса Add/Update (C# `JsonObject b` из окна — Dashboard.cs:184–185): присутствие
/// поля = `Some`.
///
/// Типизированное тело: неизвестные ключи игнорируются, явный `null` неотличим
/// от отсутствия (отклонение 6).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectBody {
    pub name: Option<String>,
    pub folder: Option<String>,
    pub output_root: Option<String>,
    pub default_voice: Option<String>,
    pub style: Option<String>,
    pub prompts_dir: Option<String>,
    pub brand: Option<bool>,
    pub brand_brief_file: Option<String>,
    pub brand_gen_file: Option<String>,
    pub topic_match: Option<TopicMatchInput>,
    pub lesson_video_dir: Option<String>,
}

/// `topicMatch` в теле запроса: массив строк или строка через `,`/`;`/перенос (C# `NormMatch`,
/// Projects.cs:154–160: `JsonArray` или `ToString().Split`).
///
/// Число/bool — ошибка разбора
/// (C# сделал бы `ToString()`; отклонение 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TopicMatchInput {
    List(Vec<String>),
    Text(String),
}

/// Нормализация `topicMatch` (C# `NormMatch`, Projects.cs:154–160): массив → `Trim` каждого,
/// пустые убрать; строка → `Split([',', ';', '\n'])` c `Trim`+удалением пустых; пусто →
/// `[name.ToLowerInvariant()]`.
fn norm_match(input: Option<&TopicMatchInput>, name: &str) -> Vec<String> {
    let mut l: Vec<String> = match input {
        Some(TopicMatchInput::List(items)) => items
            .iter()
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        Some(TopicMatchInput::Text(t)) => t
            .split([',', ';', '\n'])
            .map(str::trim)
            .filter(|x| !x.is_empty())
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    };
    if l.is_empty() {
        // C#: if (l.Count == 0) l.Add(name.ToLowerInvariant());
        l.push(name.to_lowercase());
    }
    l
}

/// Значение строкового поля тела: `Trim`, отсутствие → `""` (C# Projects.cs:147/168:
/// `b[k]?.ToString()?.Trim() ?? ""`).
fn field_str(v: Option<&String>) -> String {
    v.map(|s| s.trim().to_string()).unwrap_or_default()
}

/// Валидация полей окна (C# `Validate`, Projects.cs:118–135): имя (для Add всегда; для Update
/// — только если ключ пришёл), затем пути в порядке словаря `labels` (Projects.cs:126–127 —
/// порядок ошибок воспроизводится). `null` (Ok) — всё в порядке.
fn validate(s: &Settings, body: &ProjectBody, is_new: bool) -> Result<(), ProjectsError> {
    // C# Projects.cs:120–125: if (isNew || b.ContainsKey("name")).
    if is_new || body.name.is_some() {
        let name = body.name.as_deref().unwrap_or("").trim();
        if name.is_empty() {
            return Err(ProjectsError::NoName);
        }
        // C#: name.Length > 60 — лимит из настроек (отклонение 7); текст ошибки дословен.
        let max_len = i64::from(s.project_name_max_len);
        let len = i64::try_from(name.chars().count()).unwrap_or(i64::MAX);
        if len > max_len {
            return Err(ProjectsError::NameTooLong);
        }
    }
    // C# Projects.cs:126–133: labels — порядок обхода = порядок ошибок.
    let path_fields = [
        (body.folder.as_deref(), "Рабочая папка проекта"),
        (body.output_root.as_deref(), "Папка результатов"),
        (body.prompts_dir.as_deref(), "Папка промптов проекта"),
        (body.lesson_video_dir.as_deref(), "Шаблон роликов-уроков"),
        (body.brand_brief_file.as_deref(), "Правила бренда для брифа"),
        (
            body.brand_gen_file.as_deref(),
            "Правила бренда для генераторов",
        ),
    ];
    for (raw, label) in path_fields {
        // C#: b[k]?.ToString()?.Trim() is { Length: > 0 } v — Trim, пустое пропускается.
        let v = raw.map(str::trim).filter(|v| !v.is_empty());
        if let Some(v) = v {
            if !is_path_rooted(v) {
                return Err(ProjectsError::NeedFullPath { label });
            }
            // C#: v.IndexOfAny(['*', '?', '"', '<', '>', '|']) >= 0.
            if v.contains(['*', '?', '"', '<', '>', '|']) {
                return Err(ProjectsError::BadCharsInPath { label });
            }
        }
    }
    Ok(())
}

/// Добавить проект (C# `Add`, Projects.cs:137–152).
///
/// Валидация → проверка дубля по имени/id →
/// slug (строчные буквы/цифры, остальное `-`, `Trim('-')`, пусто → «project»; коллизии —
/// `slug-2`, `slug-3`, …) → запись в реестр. Возвращает (новый реестр, id).
///
/// Запись на диск (`Write`, Projects.cs:47–55) — вызывающая сторона (граница I/O, отклонение 1).
///
/// # Errors
///
/// [`ProjectsError`] — валидация (дословно C#) или дубль «Проект «{name}» уже есть.».
pub fn add(
    s: &Settings,
    reg: &ProjectRegistry,
    body: &ProjectBody,
) -> Result<(ProjectRegistry, String), ProjectsError> {
    validate(s, body, true)?;
    // C#: var name = b["name"]!.ToString().Trim();
    let name = body.name.as_deref().unwrap_or("").trim().to_string();
    // C#: if (Find(s, name) is not null) return ($"Проект «{name}» уже есть.", null);
    if find(reg, &name).is_some() {
        return Err(ProjectsError::Duplicate { name });
    }
    // C#: slug = ToLowerInvariant → буквы/цифры иначе '-' → Trim('-'); пусто → "project".
    let mut slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        slug = "project".to_string();
    }
    // C#: var id = slug; for (var i = 2; Find(s, id) is not null; i++) id = $"{slug}-{i}";
    let mut id = slug.clone();
    let mut i = 2;
    while find(reg, &id).is_some() {
        id = format!("{slug}-{i}");
        i += 1;
    }
    // C# Projects.cs:146–148: id + все поля (brand → bool; topicMatch → NormMatch(b[k], name);
    // остальные → Trim ?? "").
    let mut new_reg = reg.clone();
    new_reg.projects.push(Project {
        id: id.clone(),
        name: name.clone(),
        folder: field_str(body.folder.as_ref()),
        output_root: field_str(body.output_root.as_ref()),
        default_voice: field_str(body.default_voice.as_ref()),
        style: field_str(body.style.as_ref()),
        prompts_dir: field_str(body.prompts_dir.as_ref()),
        brand: body.brand.unwrap_or(false),
        brand_brief_file: field_str(body.brand_brief_file.as_ref()),
        brand_gen_file: field_str(body.brand_gen_file.as_ref()),
        topic_match: norm_match(body.topic_match.as_ref(), &name),
        lesson_video_dir: field_str(body.lesson_video_dir.as_ref()),
    });
    Ok((new_reg, id))
}

/// Обновить проект (C# `Update`, Projects.cs:162–171): валидация (имя — только если пришло) →
/// поиск по `id` ТОЧНЫМ сравнением (регистрозависимо, C# `==`) → применение только присутствующих
/// полей.
///
/// Дубль имени НЕ проверяется (паритет: C# Update не зовёт Find).
///
/// # Errors
///
/// [`ProjectsError`] — валидация (дословно C#) или «Нет такого проекта.».
pub fn update(
    s: &Settings,
    reg: &ProjectRegistry,
    id: &str,
    body: &ProjectBody,
) -> Result<ProjectRegistry, ProjectsError> {
    validate(s, body, false)?;
    let mut new_reg = reg.clone();
    // C# Projects.cs:166: FirstOrDefault(x => x["id"]?.ToString() == id) — точное сравнение.
    let Some(p) = new_reg.projects.iter_mut().find(|p| p.id == id) else {
        return Err(ProjectsError::NotFound);
    };
    // C# Projects.cs:167–168: foreach Fields → if (b.ContainsKey(k)) p[k] = …
    if let Some(v) = body.name.as_ref() {
        p.name = v.trim().to_string();
    }
    if let Some(v) = body.folder.as_ref() {
        p.folder = v.trim().to_string();
    }
    if let Some(v) = body.output_root.as_ref() {
        p.output_root = v.trim().to_string();
    }
    if let Some(v) = body.default_voice.as_ref() {
        p.default_voice = v.trim().to_string();
    }
    if let Some(v) = body.style.as_ref() {
        p.style = v.trim().to_string();
    }
    if let Some(v) = body.prompts_dir.as_ref() {
        p.prompts_dir = v.trim().to_string();
    }
    if let Some(b) = body.brand {
        p.brand = b;
    }
    if let Some(v) = body.brand_brief_file.as_ref() {
        p.brand_brief_file = v.trim().to_string();
    }
    if let Some(v) = body.brand_gen_file.as_ref() {
        p.brand_gen_file = v.trim().to_string();
    }
    if let Some(tm) = body.topic_match.as_ref() {
        // C#: NormMatch(b[k], p["name"]?.ToString() ?? id) — имя проекта (field есть всегда).
        let fallback = p.name.clone();
        p.topic_match = norm_match(Some(tm), &fallback);
    }
    if let Some(v) = body.lesson_video_dir.as_ref() {
        p.lesson_video_dir = v.trim().to_string();
    }
    Ok(new_reg)
}

/// Активировать проект (C# `Activate`, Projects.cs:173–180): [`find`] по id или имени
/// (регистронезависимо); `active` = id найденного.
///
/// # Errors
///
/// [`ProjectsError::NotFound`] — «Нет такого проекта.».
pub fn activate(reg: &ProjectRegistry, id: &str) -> Result<ProjectRegistry, ProjectsError> {
    let p = find(reg, id).ok_or(ProjectsError::NotFound)?;
    let mut new_reg = reg.clone();
    new_reg.active.clone_from(&p.id);
    Ok(new_reg)
}

/// Убрать запись из реестра (C# `Delete`, Projects.cs:183–194): папки и файлы проекта не
/// трогаются.
///
/// Порядок проверок дословно: существование (`id` точное сравнение) → защита
/// «Общего» → `in_use` (живые задачи очереди — Dashboard.cs:188). Если удалённый был активен —
/// `active` → «general».
///
/// # Errors
///
/// [`ProjectsError`] — «Нет такого проекта.», защита «Общего» или `in_use`-отказ (дословно C#).
pub fn delete(
    reg: &ProjectRegistry,
    id: &str,
    in_use: impl Fn(&str) -> bool,
) -> Result<ProjectRegistry, ProjectsError> {
    // C# Projects.cs:187: FirstOrDefault(x => x["id"]?.ToString() == id) — точное сравнение.
    if !reg.projects.iter().any(|p| p.id == id) {
        return Err(ProjectsError::NotFound);
    }
    // C# Projects.cs:188: id == "general" (регистрозависимо).
    if id == "general" {
        return Err(ProjectsError::GeneralProtected);
    }
    // C# Projects.cs:189: inUse(id).
    if in_use(id) {
        return Err(ProjectsError::InUse);
    }
    let mut new_reg = reg.clone();
    new_reg.projects.retain(|p| p.id != id);
    // C# Projects.cs:191: if (root["active"]?.ToString() == id) root["active"] = "general";
    if new_reg.active == id {
        new_reg.active = "general".to_string();
    }
    Ok(new_reg)
}

/// C# `Path.IsPathRooted` (Windows-семантика): диск+разделитель (`C:\`, `C:/`) или ведущий
/// разделитель (`\`, `/`). «C:foo» — НЕ корень (относительный path на диске C).
fn is_path_rooted(p: &str) -> bool {
    let mut it = p.chars();
    match it.next() {
        Some('/' | '\\') => true,
        Some(c) if c.is_ascii_alphabetic() => {
            it.next() == Some(':') && matches!(it.next(), Some('/' | '\\'))
        }
        _ => false,
    }
}

/// C# `Path.GetFileName`: хвост после последнего разделителя; завершающий разделитель → `""`
/// (отличие от `Path::file_name`: Rust вернул бы «dir» для «dir\»). Без нормализации — C#
/// `GetFileName` тоже не нормализует.
fn file_name(p: &str) -> &str {
    match p.rfind(['/', '\\']) {
        Some(i) => &p[i + 1..],
        None => p,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Снимок реального `D:\AI\data\projects.json` (06.12.2026): `camelCase`, три записи
    /// (parity-map:153) — как `tests/data/settings.json` в 3.4.
    const REAL: &str = include_str!("../tests/data/projects.json");

    /// Временный каталог (идиома 3.2/3.4: реальный ФС в тестах; src/ — чистая логика).
    fn dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("studio-core-projects-{}-{tag}", std::process::id()));
        // Остатки прошлого упавшего прогона не должны влиять на тест.
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("временный каталог создаётся");
        d
    }

    /// Факты диска для тестов: существование — реальный ФС (временный каталог); симлинков в
    /// реестре проектов нет — `resolve_link_target` всегда `None`. Мок НЕ подменяет логику —
    /// только факты диска (как `TmpFacts` в sandbox.rs).
    struct TmpFacts;

    impl FsFacts for TmpFacts {
        fn exists(&self, path: &Path) -> bool {
            path.exists()
        }
        fn resolve_link_target(&self, _path: &Path) -> Option<PathBuf> {
            None
        }
    }

    #[test]
    fn seed_matches_projects_cs_19_32() {
        // Seed — дословно Projects.cs:19–32 (defолты C# Settings: AiRoot=D:\AI).
        let s = Settings::default();
        let reg = seed(&s);
        assert_eq!(reg.active, "general");
        assert_eq!(reg.projects.len(), 3);

        // C# Projects.cs:24–25: general («Общий») — всё пусто, brand=false.
        let g = &reg.projects[0];
        assert_eq!(g.id, "general");
        assert_eq!(g.name, "Общий");
        assert_eq!(g.folder, "");
        assert_eq!(g.output_root, "");
        assert_eq!(g.default_voice, "");
        assert_eq!(g.style, "");
        assert_eq!(g.prompts_dir, "");
        assert!(!g.brand);
        assert_eq!(g.brand_brief_file, "");
        assert_eq!(g.brand_gen_file, "");
        assert!(g.topic_match.is_empty(), "seed-проект: topic_match пусто");
        assert_eq!(g.lesson_video_dir, "");

        // brand-проект seed: бренд, topicMatch по id.
        let i = &reg.projects[1];
        assert_eq!(i.id, "brand");
        assert_eq!(i.name, "Brand");
        assert_eq!(i.folder, "");
        assert!(i.brand);
        assert_eq!(i.brand_brief_file, r"D:\AI\studio\brand.md");
        assert_eq!(i.brand_gen_file, r"D:\AI\data\prompts\brand_gen.md");
        assert_eq!(i.topic_match, ["brand"]);
        assert_eq!(i.lesson_video_dir, "");

        // C# Projects.cs:29–30: ponial — lessonVideoDir из настроек.
        let p = &reg.projects[2];
        assert_eq!(p.id, "ponial");
        assert_eq!(p.name, "Ponial");
        assert_eq!(p.folder, r"D:\Projects\Local\PetProjects\Ponial");
        assert!(!p.brand);
        assert_eq!(p.topic_match, ["ponial"]);
        assert_eq!(
            p.lesson_video_dir,
            r"D:\Projects\Local\PetProjects\Ponial\lesson-video"
        );
    }

    #[test]
    fn seed_paths_come_from_settings() {
        // Пути Seed — из настроек (Projects.cs:27,30), не хардкод: AiRoot/AppDir/LessonVideoDir.
        let d = dir("seed-settings");
        let mut s = Settings::default();
        s.ai_root = d.to_string_lossy().into_owned();
        s.lesson_video_dir = r"X:\lesson".to_string();
        let reg = seed(&s);
        assert_eq!(
            reg.projects[1].brand_brief_file,
            d.join("studio").join("brand.md").to_string_lossy()
        );
        assert_eq!(
            reg.projects[1].brand_gen_file,
            d.join("data")
                .join("prompts")
                .join("brand_gen.md")
                .to_string_lossy()
        );
        assert_eq!(reg.projects[2].lesson_video_dir, r"X:\lesson");
    }

    #[test]
    fn real_projects_json_snapshot_parses_and_equals_seed() {
        // Реальный app\projects.json (parity-map:153) разбирается и равен Seed при дефолтных
        // настройках — файл создан тем же Seed (C# Root(), Projects.cs:41–43).
        let reg = parse_registry(REAL).expect("реальный projects.json разбирается");
        assert_eq!(reg, seed(&Settings::default()));
        assert_eq!(reg.active, "general");
        let brand = find(&reg, "brand").expect("brand есть");
        assert!(brand.brand);
        assert_eq!(brand.topic_match, ["brand"]);
        let ponial = find(&reg, "ponial").expect("ponial есть");
        assert_eq!(
            ponial.lesson_video_dir,
            r"D:\Projects\Local\PetProjects\Ponial\lesson-video"
        );
    }

    #[test]
    fn serde_roundtrip_camel_case_defaults_unknown() {
        // Ключи — camelCase как в реальном файле; обратный roundtrip идентичен.
        let reg = parse_registry(REAL).expect("реальный projects.json");
        let text = serde_json::to_string_pretty(&reg).expect("сериализация");
        assert!(text.contains("\"outputRoot\""), "camelCase-ключ: {text}");
        assert!(text.contains("\"topicMatch\""));
        assert!(text.contains("\"brandBriefFile\""));
        assert!(text.contains("\"lessonVideoDir\""));
        assert_eq!(parse_registry(&text).expect("roundtrip"), reg);
        // Порядок полей записи — как в C# (id, name, folder, … — Projects.cs:146–147):
        let pos_id = text.find("\"id\"").expect("id");
        let pos_name = text.find("\"name\"").expect("name");
        let pos_folder = text.find("\"folder\"").expect("folder");
        assert!(
            pos_id < pos_name && pos_name < pos_folder,
            "порядок: {text}"
        );

        // Отсутствующие поля → дефолты (C# Str(): missing → ""; Project::default).
        let partial = parse_registry(r#"{"projects":[{"id":"x"}]}"#).expect("частичная запись");
        let p = &partial.projects[0];
        assert_eq!(p.name, "");
        assert!(!p.brand);
        assert!(
            p.topic_match.is_empty(),
            "частичная запись: topic_match пусто"
        );

        // Неизвестные поля игнорируются (как System.Text.Json; отклонение 5 — теряются).
        let extra =
            parse_registry(r#"{"active":"general","projects":[{"id":"x","future":1}],"extra":2}"#)
                .expect("неизвестные ключи");
        assert_eq!(extra.projects[0].id, "x");
    }

    #[test]
    fn load_registry_branches_verbatim_root_cs() {
        // C# Root() (Projects.cs:34–45): годен объект с projects[] → он; иначе Seed.
        let seed_reg = seed(&Settings::default());
        let ok = r#"{"active":"general","projects":[{"id":"general"}]}"#;
        assert_eq!(
            load_registry(Some(ok), &seed_reg),
            RegistryLoad::FromFile(parse_registry(ok).expect("валидный"))
        );
        for bad in [
            "{",                       // битый JSON
            "null",                    // C#: JsonNode.Parse → null, не JsonObject
            "[1,2]",                   // не объект
            r#"{"projects":{}}"#,      // projects не массив
            r#"{"active":"general"}"#, // нет projects[]
            "",                        // пустой текст
        ] {
            assert_eq!(
                load_registry(Some(bad), &seed_reg),
                RegistryLoad::Seed(seed_reg.clone()),
                "ветка Seed: {bad:?}"
            );
        }
        // Файла нет / прочитать не удалось (C#: File.Exists → false / catch) → Seed.
        assert_eq!(
            load_registry(None, &seed_reg),
            RegistryLoad::Seed(seed_reg.clone())
        );
    }

    #[test]
    fn parse_strips_bom() {
        // C# File.ReadAllText снимает BOM (урок 3.4: serde — нет, снимаем явно).
        let with_bom = format!("\u{FEFF}{}", r#"{"active":"general","projects":[]}"#);
        let reg = parse_registry(&with_bom).expect("BOM снимается");
        assert!(reg.projects.is_empty(), "пустой список: BOM снят");
    }

    #[test]
    fn find_by_id_or_name_case_insensitive_and_whitespace() {
        let reg = seed(&Settings::default());
        assert_eq!(find(&reg, "brand").map(|p| p.id.as_str()), Some("brand"));
        assert_eq!(
            find(&reg, "BRAND").map(|p| p.id.as_str()),
            Some("brand"),
            "ASCII-регистр"
        );
        assert_eq!(
            find(&reg, "Brand").map(|p| p.id.as_str()),
            Some("brand"),
            "по имени"
        );
        assert_eq!(find(&reg, "Общий").map(|p| p.id.as_str()), Some("general"));
        // C# Find: IsNullOrWhiteSpace → null (Projects.cs:70).
        assert!(find(&reg, "").is_none());
        assert!(find(&reg, "   ").is_none());
        assert!(find(&reg, "нет такого").is_none());
        // Follow-up TODO 3.5 (ревью 904dc190 MINOR-3) закрыт:find — Unicode-lowercase,
        // как resolve/topicMatch; C# OrdinalIgnoreCase нашёл бы «ОБЩИЙ» → «Общий».
        let mut cyr = reg.clone();
        cyr.projects.push(Project {
            id: "cyr".to_string(),
            name: "Проект".to_string(),
            ..Project::default()
        });
        assert_eq!(
            find(&cyr, "ПРОЕКТ").map(|p| p.id.as_str()),
            Some("cyr"),
            "кириллица складывается регистронезависимо"
        );
        assert_eq!(find(&reg, "ОБЩИЙ").map(|p| p.id.as_str()), Some("general"));
        assert_eq!(find(&cyr, "cyr").map(|p| p.id.as_str()), Some("cyr"));
    }

    #[test]
    fn resolve_verbatim_selftest_438_440() {
        // SelfTest.cs:438–440 — дословно.
        let reg = seed(&Settings::default());
        assert_eq!(
            resolve(&reg, None, "Ponial").id,
            "ponial",
            "тема Ponial не нашла проект Ponial"
        );
        let r = resolve(&reg, None, "Brand/Реклама");
        assert_eq!(r.id, "brand", "тема Brand не дала проект с брендом");
        assert!(brand(Some(r.as_ref())));
        assert_eq!(
            resolve(&reg, Some("ponial"), "Brand").id,
            "ponial",
            "явный проект не главнее темы"
        );
        // Тема регистронезависимо (OrdinalIgnoreCase — build_job.rs:269).
        assert_eq!(resolve(&reg, None, "МОЙ BRAND").id, "brand");

        // Активный: тема не сработала → Find(ActiveId).
        let mut act = reg.clone();
        act.active = "ponial".to_string();
        assert_eq!(resolve(&act, None, "без темы").id, "ponial");
        // Активный не найден → первый.
        let first = ProjectRegistry {
            active: "zzz".to_string(),
            projects: vec![
                Project {
                    id: "a".to_string(),
                    ..Project::default()
                },
                Project {
                    id: "b".to_string(),
                    ..Project::default()
                },
            ],
        };
        assert_eq!(resolve(&first, None, "без темы").id, "a");
        // Реестр пуст → Seed general (Projects.cs:83).
        let empty = ProjectRegistry::default();
        let r = resolve(&empty, None, "без темы");
        assert_eq!(r.id, "general");
        assert_eq!(r.name, "Общий");
        // Пустая строка в topicMatch не срабатывает (Length > 0, Projects.cs:82): иначе
        // вернулась бы «b» (первое совпадение) вместо «a» (первый — резерв после active).
        let empty_sub = ProjectRegistry {
            active: "zzz".to_string(),
            projects: vec![
                Project {
                    id: "a".to_string(),
                    ..Project::default()
                },
                Project {
                    id: "b".to_string(),
                    topic_match: vec![String::new()],
                    ..Project::default()
                },
            ],
        };
        assert_eq!(resolve(&empty_sub, None, "z").id, "a", "пустой sub — мимо");
    }

    #[test]
    fn active_id_no_trim() {
        // C# ActiveId (Projects.cs:57): Length > 0 — БЕЗ Trim.
        let mut reg = ProjectRegistry::default();
        assert_eq!(active_id(&reg), "general");
        reg.active = "brand".to_string();
        assert_eq!(active_id(&reg), "brand");
        reg.active = " brand".to_string();
        assert_eq!(active_id(&reg), " brand", "Trim нет — дословно C#");
    }

    #[test]
    fn state_resolves_active_fallbacks() {
        // C# State (Projects.cs:61–66): Find(active) → Find("general") → первый; иначе «general».
        let reg = seed(&Settings::default());
        let st = state(&reg);
        assert_eq!(st.active, "general");
        assert_eq!(st.projects.len(), 3, "копия (DeepClone)");

        let mut no_general = ProjectRegistry {
            active: "zzz".to_string(),
            projects: vec![Project {
                id: "x".to_string(),
                ..Project::default()
            }],
        };
        assert_eq!(state(&no_general).active, "x", "Find(general) нет → первый");
        no_general.projects.push(Project {
            id: "general".to_string(),
            ..Project::default()
        });
        assert_eq!(
            state(&no_general).active,
            "general",
            "general важнее первого"
        );

        let empty = ProjectRegistry::default();
        let st = state(&empty);
        assert_eq!(st.active, "general");
        assert!(st.projects.is_empty(), "дефолтный реестр: проектов нет");
    }

    #[test]
    fn roots_output_roots_only_dedup() {
        // C# Roots (Projects.cs:107–113): OutputRoot + outputRoot проектов, дубли без учёта
        // регистра — один раз; пустые — мимо. folder НЕ входит (это корни InProject — 3.2).
        let s = Settings::default(); // output_root = D:\AI\output
        let mut reg = seed(&Settings::default());
        reg.projects[1].output_root = String::new(); // brand — пусто
        reg.projects[2].output_root = r"D:\Pon".to_string();
        reg.projects.push(Project {
            id: "dup".to_string(),
            output_root: r"d:\pon".to_string(), // регистр другой — дубль
            folder: r"D:\Folder".to_string(),   // folder в Roots НЕ входит
            ..Project::default()
        });
        assert_eq!(
            roots(&s, &reg),
            [r"D:\AI\output".to_string(), r"D:\Pon".to_string()]
        );
    }

    #[test]
    fn output_root_trim_or_default() {
        // C# OutputRoot (Projects.cs:87): Str (Trim) непустой → он; иначе s.OutputRoot.
        let s = Settings::default();
        let p = Project {
            output_root: "  D:\\X  ".to_string(),
            ..Project::default()
        };
        assert_eq!(output_root(&s, Some(&p)), "D:\\X");
        let empty = Project::default();
        assert_eq!(output_root(&s, Some(&empty)), r"D:\AI\output");
        assert_eq!(output_root(&s, None), r"D:\AI\output");
    }

    #[test]
    fn voice_style_brand_trim_empty_none() {
        // C# Projects.cs:88–92: Str (Trim), пустое → None/false.
        let mut reg = seed(&Settings::default());
        let mut p = Project {
            default_voice: " v1 ".to_string(),
            style: " спокойный свет ".to_string(),
            lesson_video_dir: r" D:\L ".to_string(),
            ..Project::default()
        };
        assert_eq!(default_voice(Some(&p)), Some("v1"));
        assert_eq!(style(Some(&p)), Some("спокойный свет"));
        p.default_voice = String::new();
        p.style = "   ".to_string();
        assert_eq!(default_voice(Some(&p)), None);
        assert_eq!(style(Some(&p)), None);
        assert_eq!(default_voice(None), None);
        assert!(!brand(None), "None → false (Projects.cs:90)");
        assert!(brand(Some(&Project {
            brand: true,
            ..Project::default()
        })));
        assert!(!brand(Some(&Project::default())));

        // LessonDir/DefaultVoiceOf — через Find; неизвестный id → None.
        reg.projects[0].default_voice = "g1".to_string();
        reg.projects[0].lesson_video_dir = r"D:\L1".to_string();
        assert_eq!(default_voice_of(&reg, Some("general")), Some("g1"));
        assert_eq!(default_voice_of(&reg, Some("zzz")), None);
        assert_eq!(default_voice_of(&reg, None), None);
        assert_eq!(lesson_dir(&reg, Some("general")), Some(r"D:\L1"));
        assert_eq!(lesson_dir(&reg, Some("zzz")), None);
        assert_eq!(lesson_dir(&reg, None), None);
        reg.projects[0].lesson_video_dir = "  ".to_string();
        assert_eq!(lesson_dir(&reg, Some("general")), None, "пустое → None");
    }

    #[test]
    fn brand_file_verbatim_94_95() {
        // C# BrandFile (Projects.cs:94–95): clean → brandBriefFile, иначе brandGenFile;
        // нет файла → None (правил бренда нет).
        let d = dir("brand-file");
        let brief = d.join("brief.md");
        fs::write(&brief, "правила").expect("запись");
        let mut p = Project {
            brand_brief_file: format!("  {}  ", brief.to_string_lossy()),
            brand_gen_file: d.join("gen.md").to_string_lossy().into_owned(),
            ..Project::default()
        };
        let facts = TmpFacts;
        assert_eq!(
            brand_file(&facts, Some(&p), true),
            Some(brief.to_string_lossy().as_ref())
        );
        assert_eq!(
            brand_file(&facts, Some(&p), false),
            None,
            "brandGenFile не создан → None"
        );
        fs::write(d.join("gen.md"), "gen").expect("запись");
        assert_eq!(
            brand_file(&facts, Some(&p), false),
            Some(d.join("gen.md").to_string_lossy().as_ref()),
            "Trim полей"
        );
        p.brand_brief_file = String::new();
        assert_eq!(
            brand_file(&facts, Some(&p), true),
            None,
            "пустое поле → None"
        );
        assert_eq!(brand_file(&facts, None, true), None);
    }

    #[test]
    fn prompt_path_verbatim_98_104() {
        // C# PromptPath (Projects.cs:98–104) — ядро связи с 3.1.
        let d = dir("prompt-path");
        let mut s = Settings::default();
        s.ai_root = d.to_string_lossy().into_owned();
        let facts = TmpFacts;
        let app_prompts = s.data_dir().join("prompts");

        // 1) Корень (IsPathRooted) — как есть, без I/O (кандидат labs/плагин — Projects.cs:100).
        assert_eq!(
            prompt_path(&facts, &s, None, r"D:\labs\c.md"),
            Path::new(r"D:\labs\c.md")
        );
        assert_eq!(
            prompt_path(&facts, &s, None, r"\rel\c.md"),
            Path::new(r"\rel\c.md"),
            "ведущий разделитель — корень (Windows IsPathRooted)"
        );

        // 2) promptsDir проекта + файл есть → promptsDir\<FileName> (Projects.cs:102).
        let with_c = d.join("promptsdir");
        fs::create_dir_all(&with_c).expect("каталог");
        fs::write(with_c.join("c.md"), "x").expect("файл");
        let p = Project {
            prompts_dir: with_c.to_string_lossy().into_owned(),
            ..Project::default()
        };
        assert_eq!(
            prompt_path(&facts, &s, Some(&p), "c.md"),
            with_c.join("c.md"),
            "promptsDir важнее app\\prompts"
        );
        // Завершающий разделитель promptsDir — join не дублирует.
        let p_trail = Project {
            prompts_dir: format!("{}{}", with_c.to_string_lossy(), "\\"),
            ..Project::default()
        };
        assert_eq!(
            prompt_path(&facts, &s, Some(&p_trail), "c.md"),
            with_c.join("c.md")
        );

        // 3) promptsDir есть, файла нет → app\prompts (Projects.cs:102–103).
        let p_empty = Project {
            prompts_dir: d.join("no-such-dir").to_string_lossy().into_owned(),
            ..Project::default()
        };
        assert_eq!(
            prompt_path(&facts, &s, Some(&p_empty), "c.md"),
            app_prompts.join("c.md")
        );

        // promptsDir пуст (или проекта нет) → app\prompts.
        assert_eq!(
            prompt_path(&facts, &s, Some(&Project::default()), "c.md"),
            app_prompts.join("c.md")
        );
        assert_eq!(
            prompt_path(&facts, &s, None, "c.md"),
            app_prompts.join("c.md")
        );

        // Path.GetFileName: каталог в имени отбрасывается (Projects.cs:101).
        assert_eq!(
            prompt_path(&facts, &s, None, r"sub\c.md"),
            app_prompts.join("c.md"),
            "GetFileName отбрасывает каталог"
        );
    }

    #[test]
    fn is_path_rooted_and_file_name_helpers() {
        // IsPathRooted (Windows): диск+разделитель или ведущий разделитель.
        assert!(is_path_rooted(r"C:\x"));
        assert!(is_path_rooted("C:/x"));
        assert!(is_path_rooted(r"\x"));
        assert!(is_path_rooted("/x"));
        assert!(
            !is_path_rooted(r"C:x"),
            "C:foo — относительный (на диске C)"
        );
        assert!(!is_path_rooted("x"));
        assert!(!is_path_rooted(""));
        // GetFileName: хвост после последнего разделителя; завершающий → "".
        assert_eq!(file_name(r"D:\a\b.md"), "b.md");
        assert_eq!(file_name("b.md"), "b.md");
        assert_eq!(file_name(r"a\"), "", "C# GetFileName(\"a\\\") == \"\"");
        assert_eq!(file_name(r"\"), "");
        assert_eq!(file_name("a/b.md"), "b.md");
    }

    #[test]
    fn validate_verbatim_messages_and_order() {
        // C# Validate (Projects.cs:118–135) — сообщения дословно (SelfTest.cs:441).
        let s = Settings::default();
        let no_name = ProjectBody::default();
        assert_eq!(
            validate(&s, &no_name, true).unwrap_err().to_string(),
            "У проекта нужно имя."
        );
        // 61 знак — отказ; 60 — ок (лимит из настроек: project_name_max_len=60).
        let long: String = "и".repeat(61);
        let body_long = ProjectBody {
            name: Some(long),
            ..ProjectBody::default()
        };
        assert_eq!(
            validate(&s, &body_long, true).unwrap_err().to_string(),
            "Имя проекта — не длиннее 60 знаков."
        );
        let ok60 = ProjectBody {
            name: Some("и".repeat(60)),
            ..ProjectBody::default()
        };
        assert!(validate(&s, &ok60, true).is_ok());

        // Полный путь обязателен; дословный текст с ярлыком (Projects.cs:126,131).
        // Имя в теле — валидное: C# Validate(isNew=true) сначала проверяет имя (Projects.cs:120).
        let rel = ProjectBody {
            name: Some("Тест".to_string()),
            folder: Some("относительный".to_string()),
            ..ProjectBody::default()
        };
        assert_eq!(
            validate(&s, &rel, true).unwrap_err().to_string(),
            "«Рабочая папка проекта»: нужен полный путь, например D:\\Projects\\Имя."
        );
        // Лишние знаки (Projects.cs:132: *?\"<>|).
        for ch in ['*', '?', '"', '<', '>', '|'] {
            let bad = ProjectBody {
                name: Some("Тест".to_string()),
                folder: Some(format!(r"D:\P{ch}x")),
                ..ProjectBody::default()
            };
            assert_eq!(
                validate(&s, &bad, true).unwrap_err().to_string(),
                "«Рабочая папка проекта»: в пути лишние знаки.",
                "знак {ch}"
            );
        }
        // Порядок ошибок — порядок словаря labels (Projects.cs:126–127): folder раньше outputRoot.
        let both = ProjectBody {
            name: Some("Тест".to_string()),
            folder: Some("относительный".to_string()),
            output_root: Some("тоже".to_string()),
            ..ProjectBody::default()
        };
        assert!(matches!(
            validate(&s, &both, true),
            Err(ProjectsError::NeedFullPath {
                label: "Рабочая папка проекта"
            })
        ));
        // Update без имени — проверка имени НЕ выполняется (isNew=false, Projects.cs:120).
        assert!(validate(&s, &ProjectBody::default(), false).is_ok());
        // Update с именем "" — отказ (ключ пришёл).
        let empty_name = ProjectBody {
            name: Some("  ".to_string()),
            ..ProjectBody::default()
        };
        assert!(matches!(
            validate(&s, &empty_name, false),
            Err(ProjectsError::NoName)
        ));
        // Путь из пробелов — пустое значение пропускается (Projects.cs:129 Length > 0).
        let spaces = ProjectBody {
            name: Some("Тест".to_string()),
            folder: Some("   ".to_string()),
            ..ProjectBody::default()
        };
        assert!(validate(&s, &spaces, true).is_ok());
    }

    // Тест-сценарий на весь C# Add целиком — длина оправдана (как run_steps_inner).
    #[allow(clippy::too_many_lines)]
    #[test]
    fn add_slug_trim_collision_and_fields() {
        // C# Add (Projects.cs:137–152).
        let s = Settings::default();
        let reg = seed(&s);

        // Slug: строчные буквы/цифры, остальное '-', Trim('-') (Projects.cs:143–144).
        let body = ProjectBody {
            name: Some(" Мой Проект! ".to_string()),
            folder: Some("  D:\\X  ".to_string()),
            brand: Some(true),
            topic_match: Some(TopicMatchInput::Text("a, b;c\nd".to_string())),
            ..ProjectBody::default()
        };
        let (reg2, id) = add(&s, &reg, &body).expect("валидный проект");
        assert_eq!(
            id, "мой-проект",
            "кириллица сохраняется, знаки → '-', края срезаны"
        );
        let p = reg2.projects.last().expect("добавлен");
        assert_eq!(p.name, "Мой Проект!", "Trim имени");
        assert_eq!(p.folder, "D:\\X", "Trim полей");
        assert!(p.brand);
        assert_eq!(p.topic_match, ["a", "b", "c", "d"], "Split , ; \\n + Trim");
        // Пустой topicMatch → [name.ToLowerInvariant()] (Projects.cs:158).
        let (reg3, id3) = add(
            &s,
            &reg2,
            &ProjectBody {
                name: Some("Тест".to_string()),
                ..ProjectBody::default()
            },
        )
        .expect("валидный");
        assert_eq!(id3, "тест");
        assert_eq!(
            reg3.projects.last().expect("добавлен").topic_match,
            ["тест"]
        );
        // Пустой slug (все знаки) → "project", коллизия → "project-2" (Projects.cs:144–145).
        let (reg4, id4) = add(
            &s,
            &reg3,
            &ProjectBody {
                name: Some("!!!".to_string()),
                ..ProjectBody::default()
            },
        )
        .expect("валидный");
        assert_eq!(id4, "project");
        let (_, id5) = add(
            &s,
            &reg4,
            &ProjectBody {
                name: Some("???".to_string()),
                ..ProjectBody::default()
            },
        )
        .expect("валидный");
        assert_eq!(id5, "project-2");
        // Дубль по имени в другом регистре (Unicode-find, TODO 3.5): дубль, не «…-2».
        assert_eq!(
            add(
                &s,
                &reg2,
                &ProjectBody {
                    name: Some("Мой-Проект".to_string()),
                    ..ProjectBody::default()
                }
            )
            .unwrap_err()
            .to_string(),
            "Проект «Мой-Проект» уже есть."
        );
        // Дубль по имени (Find: id или имя) — дословно (Projects.cs:142).
        assert_eq!(
            add(
                &s,
                &reg,
                &ProjectBody {
                    name: Some("Brand".to_string()),
                    ..ProjectBody::default()
                }
            )
            .unwrap_err()
            .to_string(),
            "Проект «Brand» уже есть."
        );
        // Дубль по id: имя «general» совпадает с id существующего.
        assert_eq!(
            add(
                &s,
                &reg,
                &ProjectBody {
                    name: Some("general".to_string()),
                    ..ProjectBody::default()
                }
            )
            .unwrap_err()
            .to_string(),
            "Проект «general» уже есть."
        );
        // Валидация — до дубля и до slug (Projects.cs:139).
        assert!(matches!(
            add(
                &s,
                &reg,
                &ProjectBody {
                    name: Some("  ".to_string()),
                    ..ProjectBody::default()
                }
            ),
            Err(ProjectsError::NoName)
        ));
    }

    #[test]
    fn update_partial_exact_id_and_rename() {
        // C# Update (Projects.cs:162–171).
        let s = Settings::default();
        let reg = seed(&s);

        // Поиск по id — ТОЧНОЕ сравнение (регистрозависимо, C# ==, Projects.cs:166).
        assert_eq!(
            update(&s, &reg, "BRAND", &ProjectBody::default())
                .unwrap_err()
                .to_string(),
            "Нет такого проекта."
        );
        // Только присутствующие поля (Projects.cs:168 ContainsKey); остальные — без изменений.
        let upd = update(
            &s,
            &reg,
            "brand",
            &ProjectBody {
                style: Some(" латунь ".to_string()),
                ..ProjectBody::default()
            },
        )
        .expect("существование");
        let p = find(&upd, "brand").expect("brand");
        assert_eq!(p.style, "латунь");
        assert_eq!(p.folder, "", "нет поля — не тронуто");
        assert_eq!(p.name, "Brand", "нет имени — не тронуто");
        // Дубль имени НЕ проверяется (паритет: Update не зовёт Find) — переименование в занятое
        // имя проходит; id не входит в Fields — остаётся (Projects.cs:115,167–168).
        let ren = update(
            &s,
            &reg,
            "ponial",
            &ProjectBody {
                name: Some("Brand".to_string()),
                ..ProjectBody::default()
            },
        )
        .expect("переименование — без проверки дубля");
        let renamed = find(&ren, "ponial").expect("id не меняется");
        assert_eq!(renamed.name, "Brand");
        // topicMatch: пустой текст → [name.ToLowerInvariant()] от имени ПРОЕКТА (Projects.cs:168).
        let tm = update(
            &s,
            &reg,
            "brand",
            &ProjectBody {
                topic_match: Some(TopicMatchInput::Text(String::new())),
                ..ProjectBody::default()
            },
        )
        .expect("валидный");
        assert_eq!(
            find(&tm, "brand").expect("brand").topic_match,
            ["brand"],
            "fallback — имя проекта"
        );
    }

    #[test]
    fn activate_by_id_or_name_sets_id() {
        // C# Activate (Projects.cs:173–180): Find по id или имени; active = id найденного.
        let reg = seed(&Settings::default());
        assert_eq!(activate(&reg, "ponial").expect("есть").active, "ponial");
        assert_eq!(activate(&reg, "PONIAL").expect("есть").active, "ponial");
        assert_eq!(activate(&reg, "Общий").expect("по имени").active, "general");
        assert_eq!(
            activate(&reg, "zzz").unwrap_err().to_string(),
            "Нет такого проекта."
        );
        // Реестр не мутируется (чистая функция — копия).
        assert_eq!(reg.active, "general");
    }

    #[test]
    fn delete_guards_order_and_active_reset() {
        // C# Delete (Projects.cs:183–194): существование → защита «Общего» → inUse.
        let mut reg = seed(&Settings::default());
        reg.active = "brand".to_string();

        // Порядок: сначала существование (точное сравнение) — «GENERAL» → NotFound, НЕ защита.
        assert_eq!(
            delete(&reg, "GENERAL", |_| false).unwrap_err().to_string(),
            "Нет такого проекта."
        );
        // Защита «Общего» (Projects.cs:188) — дословно; in_use НЕ вызывается (Cell — внутри Fn).
        let called = std::cell::Cell::new(false);
        assert_eq!(
            delete(&reg, "general", |id| {
                called.set(true);
                let _ = id;
                true
            })
            .unwrap_err()
            .to_string(),
            "Проект «Общий» убрать нельзя — на него падают задачи без проекта."
        );
        assert!(!called.get(), "inUse не вызывается до гейта general");
        // Живые задачи очереди (Projects.cs:189; Dashboard.cs:188).
        assert_eq!(
            delete(&reg, "brand", |_| true).unwrap_err().to_string(),
            "В очереди есть незавершённые задачи этого проекта — сначала дождись их или отмени."
        );
        // Нет такого проекта.
        assert_eq!(
            delete(&reg, "zzz", |_| false).unwrap_err().to_string(),
            "Нет такого проекта."
        );
        // Успех: запись убрана; active был brand → general (Projects.cs:191).
        let del = delete(&reg, "brand", |_| false).expect("освобождён");
        assert!(find(&del, "brand").is_none());
        assert_eq!(del.active, "general");
        // Удаление неактивного — active не меняется.
        let del2 = delete(&del, "ponial", |_| false).expect("есть");
        assert_eq!(del2.active, "general");
        assert_eq!(del2.projects.len(), 1);
        // Реестр не мутируется.
        assert_eq!(reg.projects.len(), 3);
    }

    #[test]
    fn project_name_max_len_from_settings() {
        // AGENTS.md:30: число — из конфига, не хардкод (Projects.cs:124 в C# — хардкод).
        let mut s = Settings::default();
        s.project_name_max_len = 5;
        let reg = ProjectRegistry::default();
        let long = ProjectBody {
            name: Some("шесть6".to_string()), // 6 знаков > 5
            ..ProjectBody::default()
        };
        assert!(matches!(
            add(&s, &reg, &long),
            Err(ProjectsError::NameTooLong)
        ));
        let ok = ProjectBody {
            name: Some("пять".to_string()), // 4 знака ≤ 5
            ..ProjectBody::default()
        };
        assert!(add(&s, &reg, &ok).is_ok());
        // Дефолт 60 — в Settings::default (settings.rs).
        assert_eq!(Settings::default().project_name_max_len, 60);
    }

    #[test]
    fn topic_match_input_untagged() {
        // Тело запроса: массив или строка (Projects.cs:156–157); число — ошибка (отклонение 2).
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct B {
            #[serde(default)]
            topic_match: Option<TopicMatchInput>,
        }
        let a: B = serde_json::from_str(r#"{"topicMatch":["a","b"]}"#).expect("массив");
        assert_eq!(
            a.topic_match,
            Some(TopicMatchInput::List(vec![
                "a".to_string(),
                "b".to_string()
            ]))
        );
        let t: B = serde_json::from_str(r#"{"topicMatch":"a, b"}"#).expect("строка");
        assert_eq!(
            t.topic_match,
            Some(TopicMatchInput::Text("a, b".to_string()))
        );
        assert!(serde_json::from_str::<B>(r#"{"topicMatch":42}"#).is_err());
    }
}
