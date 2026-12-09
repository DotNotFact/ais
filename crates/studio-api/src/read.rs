//! Задача 6.0b (slice фазы 7.1) — [`ReadFacade`]: минимальный in-process read-фасад студии.
//!
//! Назначение: вкладкам UI «Очередь»/«Создать»/«Настройки» (фаза 6) получать данные ТОЛЬКО
//! через api (граница ui → core+theme+api). Типы — структуры под прямое потребление
//! UI-виджетами; [`serde::Serialize`] deriving — на будущую сериализацию фаза 7 (HTTP).
//! **Deserialize намеренно не deriving'им**: (1) UI потребляет Rust-типы directly, парсинга
//! нет; (2) queue.json имеет собственный ручной сериализатор studio-queue (item.rs, NIT-8:
//! derive молча потерял бы поле); Deserialize на этих типах suggest'ил бы путь парсинга,
//! которого нет, и расползся бы с форматом; (3) вход enqueue — `serde_json::Map` (паритет
//! C# `JsonObject`, Program.cs:186) — фаза 7 десериализует тело HTTP-запроса в Map сама.
//!
//! Правила (AGENTS.md корня + studio-api):
//! - очередь — только через API [`studio_queue::JobQueue`]: прямых чтений/записей
//!   queue.json из фасада НЕТ (класс known-bugs «CLI interim Load+Add гонка» не повторяется);
//! - постановка — только через [`studio_core::build_job`] (единая точка входа, parity-map.md:62);
//!   проверок песочницы/лицензий фасад НЕ дублирует;
//! - «Start» НЕ принимается: у фасада НЕТ методов start/pause/resume/stop — ▶ и управление
//!   запуском только у владельца очереди (правило 4 CLAUDE.md; parity-map.md:53).
//!   Операции владельца (задача 7.3, D-P7-3): [`ReadFacade::cancel`] (Queue.cs:295–306)
//!   и [`ReadFacade::bulk`] (QueueOps.cs:11–72 — «Голос…», «Пауза», «Снять паузу»);
//!   семантика — дословно C# (обёртки над [`studio_queue::JobQueue::cancel`] и
//!   [`studio_queue::ops::bulk`]), не выдумана;
//! - все числа (порт, дефолт count, режим переписчика, лимиты) — из [`Settings`], не хардкод;
//! - ошибки — только thiserror ([`ApiError`]); unwrap/expect/panic в коде либы запрещены.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value};
use thiserror::Error;

use studio_core::load::{BrokenEntry, load_recipes};
use studio_core::projects::{self, RegistryLoad, active_id, load_registry};
use studio_core::recipe::{Engine, Kind, Recipe, resolve_recipe_path};
use studio_core::sandbox::{FsFacts, Project as SandboxProject, Sandbox};
use studio_core::{
    BuildContext, BuildError, BuildRequest, BuiltJob, FileTexts, ProjectEntry, Settings, build_job,
    license_ok,
};
use studio_queue::item::{
    STATUS_CANCELLED, STATUS_DONE, STATUS_ERROR, STATUS_PAUSED, STATUS_RUNNING, STATUS_WAITING,
};
use studio_queue::{BulkOp, JobQueue, QueueError, QueueItem, RestoreResult, StepState};

// ─────────────────────────────── Ошибки ───────────────────────────────

/// Ошибки фасада — только thiserror (AGENTS.md корня: anyhow — для бинарей).
#[derive(Debug, Error)]
pub enum ApiError {
    /// Отказ `BuildJob` (Program.cs:204–315): текст дословно C# (parity-map:30–32 —
    /// песочница слово-в-слово). Фасад проверки НЕ дублирует — message приходит из studio-core.
    #[error(transparent)]
    Build(#[from] BuildError),
    /// Ошибка записи queue.json через API `JobQueue` (Queue.cs:115–143).
    #[error(transparent)]
    Queue(#[from] QueueError),
}

// ────────────────────────── Снимок очереди ──────────────────────────

/// Известные статусы элемента очереди (Queue.cs:36–37): waiting | running | paused |
/// done | error | cancelled. Серилизуются lowercase (паритет queue.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KnownQueueStatus {
    Waiting,
    Running,
    Paused,
    Done,
    Error,
    Cancelled,
}

/// Статус элемента в снимке: известные — [`KnownQueueStatus`]; неизвестная строка из
/// queue.json (ручная правка файла) — pass-through ([`QueueStatus::Other`]), а не молчащий
/// дефолт (честность: UI видит то, что на диске). Серилизуется голой строкой (untagged).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum QueueStatus {
    Known(KnownQueueStatus),
    Other(String),
}

impl QueueStatus {
    /// Строка queue.json → статус (Queue.cs:36–37; неизвестные значения — pass-through).
    fn from_raw(raw: &str) -> Self {
        match raw {
            STATUS_WAITING => Self::Known(KnownQueueStatus::Waiting),
            STATUS_RUNNING => Self::Known(KnownQueueStatus::Running),
            STATUS_PAUSED => Self::Known(KnownQueueStatus::Paused),
            STATUS_DONE => Self::Known(KnownQueueStatus::Done),
            STATUS_ERROR => Self::Known(KnownQueueStatus::Error),
            STATUS_CANCELLED => Self::Known(KnownQueueStatus::Cancelled),
            other => Self::Other(other.to_string()),
        }
    }
}

/// Один шаг многошаговой задачи в снимке (паритет [`StepState`], Queue.cs:5–25).
/// Статус шага — строка pass-through: у шагов свой набор (waiting | running | done |
/// skipped | paused | error, Queue.cs:9–10), вкл. «skipped», которого у элементов нет.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepView {
    pub name: String,
    pub label: String,
    pub status: String,
    pub detail: String,
    pub file: Option<String>,
    pub sec: f64,
    pub gpu: bool,
}

/// Строка задачи в снимке очереди — под ридауты `QueueReadout` («позиция, ETA, VRAM»,
/// `<design_system>`:211) и таблицу вкладки «Очередь».
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QueueRow {
    /// 8 hex-символов (Queue.cs:30; parity-map:56).
    pub id: String,
    /// Позиция в очереди: 1-based порядковый номер (порядок queue.json / снимка).
    pub position: usize,
    pub status: QueueStatus,
    /// Группа в окне (Queue.cs:34–35).
    pub group: String,
    /// local | raw (Queue.cs:32).
    pub mode: String,
    /// Тема — нормализованная `BuildJob`; у error-карточки (job=None) — из payload.
    pub topic: String,
    /// Ключ рецепта (job.recipe.key; у error-карточки — из payload).
    pub recipe_key: String,
    /// Заголовок рецепта из recipes.json; пусто, если рецепт неизвестен.
    pub recipe_title: String,
    /// Ридаут ETA — [`Recipe::eta`] («примерное время одной генерации», recipes.json).
    /// Численного расчёта ETA в репозитории пока нет — pass-through из рецепта
    /// (UNKNOWN/открытый вопрос — REPORT 6.0b: расчёт по истории запусков — fase 4/6).
    pub eta: Option<String>,
    /// Ридаут VRAM — непустые строки `vram` компонентов рецепта (recipes.json).
    /// Полное «сколько ГБ займёт»/VRAM-мьютекс — studio-media (parity-map:132), не фасад.
    pub vram: Vec<String>,
    /// Стартует сама без ▶ (Queue.cs:38–39); после перезапуска всегда false (parity-map:57).
    pub auto: bool,
    pub added: String,
    pub started: Option<String>,
    pub finished: Option<String>,
    /// Текст error-карточки (Queue.cs:106) — сообщение `BuildJob` дословно.
    pub error: Option<String>,
    /// Файлы результата задачи.
    pub files: Vec<String>,
    /// Шаги многошаговой задачи (пусто у одиночных генераций; Queue.cs:44–45).
    pub steps: Vec<StepView>,
    /// Рабочая папка многошаговой задачи (Queue.cs:46–47).
    pub work_dir: Option<String>,
    /// Payload задачи как есть (Queue.cs:33 — для «Повторить» и восстановления).
    pub payload: Value,
}

/// Счётчики статусов снимка (для сводки вкладки «Очередь»). `other` — элементы с
/// неизвестным статусом (pass-through), чтобы суммы сходились с `rows.len()`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct StatusCounts {
    pub waiting: usize,
    pub running: usize,
    pub paused: usize,
    pub done: usize,
    pub error: usize,
    pub cancelled: usize,
    pub other: usize,
}

/// Снимок очереди (Queue.cs:162–164 `Snapshot` + состояние ▶).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct QueueSnapshot {
    /// Состояние «▶ запущено» (Queue.cs:69 `Running`) — только чтение; ▶ нажимает владелец.
    pub running: bool,
    pub rows: Vec<QueueRow>,
    pub counts: StatusCounts,
}

// ─────────────────────────── Bulk-правки (задача 7.3) ───────────────────────────

/// Пропущенная bulk-правка (паритет C# QueueOps.cs:46: `{ id, name, reason }`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BulkSkipped {
    pub id: String,
    /// Название задачи (QueueOps.cs:52 `Title`): «тема/имя» у урока с именем (≠ «gen»),
    /// иначе тема; задача не найдена — id (QueueOps.cs:46: `item is null ? id : …`).
    pub name: String,
    pub reason: String,
}

/// Результат bulk-правки (паритет C# QueueOps.cs:9: `{ changed, skipped:[{id,name,reason}],
/// voice, error }`). `voice`/`error` в JSON отсутствуют при `None` — C# не выставляет эти
/// ключи для pause/unpause без ошибки (QueueOps.cs:17–39).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BulkOutcome {
    pub changed: usize,
    pub skipped: Vec<BulkSkipped>,
    /// Голос (для op=voice): имя или «по умолчанию» (QueueOps.cs:36; ops.rs:59–66).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// Общая ошибка: пусто ids / лимит / неизвестная операция (QueueOps.cs:18–19,39).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

// ───────────────────────────── Рецепты ──────────────────────────────

/// Уровень детализации 3D в представлении UI (ключ — из [`Recipe::levels`], порядок файла).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelInfo {
    pub key: String,
    pub label: String,
    pub faces: i32,
    pub tex: i32,
    pub mb: f64,
}

/// Компонент рецепта в представлении UI — ридаут «модель, лицензия» вкладки «Создать»
/// (`<design_system>`:210). `license_ok` — производная [`license_ok`] (Recipes.cs:300,
/// решение C7): флаг «commercial» в recipes.json больше нет.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComponentInfo {
    pub role: String,
    pub name: String,
    pub license: String,
    pub license_ok: bool,
    pub vram: String,
}

/// Рецепт в представлении UI (вкладка «Создать»): всё, что нужно виджету, без внутренних
/// полей conвейера (workflow/set/levels — как сырой JSON; их не потребляет UI-ридаут).
#[derive(Debug, Clone, PartialEq, Serialize)]
// Три bool-флага — 1:1 поля C# Recipe (Recipes.cs:39,49,64); группировать в struct-флаги —
// расходиться с источником паритета ( Recipes.cs) ради lint'а не стоит.
#[allow(clippy::struct_excessive_bools)]
pub struct RecipeInfo {
    pub key: String,
    pub title: String,
    pub short: String,
    pub label: String,
    pub sub: String,
    pub kind: Kind,
    pub engine: Engine,
    /// Примерное время одной генерации (Recipes.cs:66) — ридаут «ETA».
    pub eta: String,
    /// Шаги рецепта — только UI (parity-map:58; реально шаги даёт `LessonFilm.Steps()`).
    pub steps: Vec<String>,
    pub voice: Option<String>,
    pub takes: i32,
    /// Пакетная задача (урок ≈ час): встаёт и ждёт ▶ группы (Recipes.cs:39).
    pub batch: bool,
    pub image_required: bool,
    pub image_ask: String,
    /// Какие вопросы задать вкладке «Создать» (aspect, count, duration, image, takes).
    pub options: Vec<String>,
    /// Плагин-кандидат: ещё не проверен владельцем сравнением «до/после» (Recipes.cs:64).
    pub experimental: bool,
    pub levels: Vec<LevelInfo>,
    pub uses: Vec<ComponentInfo>,
    /// Проблемы плагина (Recipe.problems, recipe.rs:222) — блок «Плагины» вкладки
    /// «Система» (parity-map:79; C# `/api/recipes` → `problems`, Dashboard.cs:498).
    pub problems: Vec<String>,
}

// ──────────────────────────── Настройки и проекты ────────────────────────────

/// Настройки в представлении UI (вкладка «Настройки»: «пути, порты, тема»,
/// `<design_system>`:215). ВСЕ значения — из [`Settings`] (конфиг), фасад ничего не
/// вычисляет и не хардкодит. Тема (палитры) — domain studio-theme, сюда не входит.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SettingsView {
    pub ai_root: String,
    pub app_dir: String,
    pub output_root: String,
    pub queue_file: String,
    pub comfy_url: String,
    pub ollama_url: String,
    /// Порт демона (`Settings::daemon_port`; C# 8190 — константа Dashboard.cs:66, НЕ в
    /// Settings; целевой Rust-порт 8191 — parity-map:155).
    pub daemon_port: u16,
    pub llm_model: String,
    pub rewrite_mode: String,
    pub default_count: i32,
    /// Почему настройки взяты по умолчанию, а не с диска (`Settings::load_warning`).
    pub load_warning: Option<String>,
}

/// Проект в представлении UI (шапка проектов / «Настройки»).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectView {
    pub id: String,
    pub name: String,
    /// Активный проект реестра (projects.json `active`).
    pub active: bool,
    pub brand: bool,
    pub style: String,
    pub folder: String,
    pub output_root: String,
    pub topic_match: Vec<String>,
}

/// Реестр проектов в представлении UI (паритет C# `State`, Projects.cs:61–66 —
/// `GET /api/projects`, Dashboard.cs:183).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProjectsView {
    /// Id активного проекта («general», когда найти некого — `projects::state`).
    pub active: String,
    pub projects: Vec<ProjectView>,
}

/// Карточка сравнения в представлении UI (вкладка «Сравнить», задача 6.3): файл
/// `app\reviews\<id>.json` и минимум полей для показа состояния «ждёт решения
/// владельца». Формат — шапка `app/src/Reviews.cs` (вид 1 «пары» / вид 2 «набор»);
/// решение пишет владелец (C#-окно/API) — фасад только читает (срез 6.3).
/// Битый файл виден (`broken` дословно), а не молча пропускается (честность).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReviewCard {
    /// Имя файла (`app\reviews\<id>.json`).
    pub file: String,
    pub title: String,
    pub question: String,
    pub from: String,
    /// Вид карточки: `pairs` (вид 1 — пары) | `items` (вид 2 — набор) | `unknown`.
    pub kind: String,
    /// Число пар/элементов.
    pub items_count: usize,
    /// Есть ли решение владельца (`decision` или `status: done`) — иначе «ждёт».
    pub decided: bool,
    /// Ошибка разбора/чтения — дословно (битый файл виден, а не пропущен).
    pub broken: Option<String>,
}

// ─────────────────────────────── Фасад ───────────────────────────────

/// In-process read-фасад студии (задача 6.0b, slice фазы 7.1): снимок очереди, рецепты,
/// настройки, проекты + постановка через [`build_job`]. Очередь — экземпляр владельца
/// ([`JobQueue`] в [`Arc`]): фасад работает с ней ТОЛЬКО через её API (прямых чтений/записей
/// queue.json нет — класс known-bugs «CLI interim Load+Add» не повторяется).
pub struct ReadFacade {
    settings: Settings,
    recipes: Vec<Recipe>,
    broken_recipes: Vec<BrokenEntry>,
    registry: projects::ProjectRegistry,
    queue: Arc<JobQueue>,
}

impl ReadFacade {
    /// Открыть фасад: настройки + очередь владельца.
    ///
    /// Чтение с диска (паритет старта C#): `AppDir\recipes.json` (Recipes.cs:79–83 — ошибка
    /// чтения → broken-запись, старт не роняет), `AppDir\projects.json` (Projects.cs:34–45 —
    /// нет/битый → Seed). Seed на диск НЕ пишем: C# `Root()` затирает битый файл Seed'ом
    /// (Projects.cs:41–43), но read-фасад 6.0b — только чтение (открытый вопрос — REPORT 6.0b).
    #[must_use]
    pub fn open(settings: Settings, queue: Arc<JobQueue>) -> Self {
        let recipes_path = settings.app_dir().join("recipes.json");
        let (recipes, broken) = match std::fs::read_to_string(&recipes_path) {
            Ok(text) => {
                // C# File.ReadAllText (Recipes.cs:82) снимает BOM через StreamReader;
                // std::fs::read_to_string — нет, снимаем вручную (урок 3.7 MINOR-3).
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
        };
        // projects.json: чтение — вызывающая сторона (Projects.cs:40 catch → Seed).
        // BOM снимает load_registry → parse_registry (projects.rs:203, урок 3.4) — facade-strip избыточен.
        let projects_path = settings.app_dir().join("projects.json");
        let text = std::fs::read_to_string(&projects_path).ok();
        let registry = match load_registry(text.as_deref(), &projects::seed(&settings)) {
            RegistryLoad::FromFile(reg) | RegistryLoad::Seed(reg) => reg,
        };
        Self {
            settings,
            recipes,
            broken_recipes: broken,
            registry,
            queue,
        }
    }

    /// Настройки фасада (конфиг — единый источник чисел студии).
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Битые записи recipes.json с причинами (пропущены при загрузке; старт не упал —
    /// паритет C# Recipes.cs:74–75). Пусто, если всё разобрано.
    #[must_use]
    pub fn broken_recipes(&self) -> &[BrokenEntry] {
        &self.broken_recipes
    }

    // ── Чтение ──

    /// Снимок очереди (Queue.cs:162–164): элементы, статусы, позиция, ETA, VRAM — под
    /// строки `QueueReadout` (`<design_system>`:211). Только чтение: ▶ не трогает.
    #[must_use]
    pub fn queue_snapshot(&self) -> QueueSnapshot {
        let items = self.queue.snapshot();
        let mut counts = StatusCounts::default();
        let rows: Vec<QueueRow> = items
            .iter()
            .enumerate()
            .map(|(idx, it)| {
                let row = self.row_for(idx, it);
                match &row.status {
                    QueueStatus::Known(KnownQueueStatus::Waiting) => counts.waiting += 1,
                    QueueStatus::Known(KnownQueueStatus::Running) => counts.running += 1,
                    QueueStatus::Known(KnownQueueStatus::Paused) => counts.paused += 1,
                    QueueStatus::Known(KnownQueueStatus::Done) => counts.done += 1,
                    QueueStatus::Known(KnownQueueStatus::Error) => counts.error += 1,
                    QueueStatus::Known(KnownQueueStatus::Cancelled) => counts.cancelled += 1,
                    QueueStatus::Other(_) => counts.other += 1,
                }
                row
            })
            .collect();
        QueueSnapshot {
            running: self.queue.running(),
            rows,
            counts,
        }
    }

    /// Строка задачи снимка: `position` — 1-based порядковый номер; ETA/VRAM/заголовок —
    /// из рецепта по ключу (recipes.json); тема/ключ — из job, у error-карточки — из payload.
    fn row_for(&self, idx: usize, it: &QueueItem) -> QueueRow {
        let recipe_key = match &it.job {
            Some(job) => job.recipe.key.clone(),
            None => payload_str(it, "recipe"),
        };
        let recipe = self.recipes.iter().find(|r| r.key == recipe_key);
        let topic = match &it.job {
            Some(job) => job.topic.clone(),
            None => payload_str(it, "topic"),
        };
        // Заголовок/ETA/VRAM — из рецепта (match вместо Option::map_or_default:
        // стабильна только с 1.98, MSRV workspace — 1.85).
        let recipe_title = match recipe {
            Some(r) => r.title.clone(),
            None => String::new(),
        };
        let vram: Vec<String> = match recipe {
            Some(r) => r
                .uses
                .iter()
                .map(|c| c.vram.clone())
                .filter(|v| !v.is_empty())
                .collect(),
            None => Vec::new(),
        };
        QueueRow {
            id: it.id.clone(),
            position: idx + 1,
            status: QueueStatus::from_raw(&it.status),
            group: it.group.clone(),
            mode: it.mode.clone(),
            topic,
            recipe_key,
            recipe_title,
            eta: recipe.and_then(|r| (!r.eta.is_empty()).then(|| r.eta.clone())),
            vram,
            auto: it.auto,
            added: it.added.clone(),
            started: it.started.clone(),
            finished: it.finished.clone(),
            error: it.error.clone(),
            files: it.files.clone(),
            steps: it.steps.iter().map(step_view).collect(),
            work_dir: it
                .work_dir
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            payload: it.payload.clone(),
        }
    }

    /// Рецепты для вкладки «Создать» (порядок recipes.json).
    #[must_use]
    pub fn recipes(&self) -> Vec<RecipeInfo> {
        self.recipes
            .iter()
            .map(|r| RecipeInfo {
                key: r.key.clone(),
                title: r.title.clone(),
                short: r.short.clone(),
                label: r.label.clone(),
                sub: r.sub.clone(),
                kind: r.kind,
                engine: r.engine,
                eta: r.eta.clone(),
                steps: r.steps.clone(),
                voice: r.voice.clone(),
                takes: r.takes,
                batch: r.batch,
                image_required: r.image_required,
                image_ask: r.image_ask.clone(),
                options: r.options.clone(),
                experimental: r.experimental,
                levels: r
                    .levels
                    .iter()
                    .map(|(k, lv)| LevelInfo {
                        key: k.clone(),
                        label: lv.label.clone(),
                        faces: lv.faces,
                        tex: lv.tex,
                        mb: lv.mb,
                    })
                    .collect(),
                uses: r
                    .uses
                    .iter()
                    .map(|c| ComponentInfo {
                        role: c.role.clone(),
                        name: c.name.clone(),
                        license: c.license.clone(),
                        // Производная (Recipes.cs:300, решение C7) — studio-core, не дублируем.
                        license_ok: license_ok(&c.license),
                        vram: c.vram.clone(),
                    })
                    .collect(),
                problems: r.problems.clone(),
            })
            .collect()
    }

    /// Настройки для вкладки «Настройки» (все значения — из конфига).
    #[must_use]
    pub fn settings_view(&self) -> SettingsView {
        SettingsView {
            ai_root: self.settings.ai_root.clone(),
            app_dir: self.settings.app_dir().to_string_lossy().into_owned(),
            output_root: self.settings.output_root().to_string_lossy().into_owned(),
            queue_file: self.settings.queue_file().to_string_lossy().into_owned(),
            comfy_url: self.settings.comfy_url.clone(),
            ollama_url: self.settings.ollama_url.clone(),
            daemon_port: self.settings.daemon_port,
            llm_model: self.settings.llm_model.clone(),
            rewrite_mode: self.settings.rewrite_mode.clone(),
            default_count: self.settings.default_count,
            load_warning: self.settings.load_warning().map(str::to_string),
        }
    }

    /// Реестр проектов (паритет C# `State`, Projects.cs:61–66 — `GET /api/projects`).
    #[must_use]
    pub fn projects(&self) -> ProjectsView {
        let state = projects::state(&self.registry);
        ProjectsView {
            active: state.active.clone(),
            projects: state
                .projects
                .iter()
                .map(|p| ProjectView {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    active: p.id == state.active,
                    brand: p.brand,
                    style: p.style.clone(),
                    folder: p.folder.clone(),
                    output_root: p.output_root.clone(),
                    topic_match: p.topic_match.clone(),
                })
                .collect(),
        }
    }

    // ── Сравнения «Сравнить» (задача 6.3) ──

    /// Карточки сравнений из `AppDir\reviews\*.json` (шапка `app/src/Reviews.cs`):
    /// вид 1 «пары» (`pairs`) / вид 2 «набор» (`items`); решение владельца — `decision`
    /// или `status: done` (иначе карточка «ждёт»). Фасад только ЧИТАЕТ (решение пишет
    /// владелец в C#-окне/API — срез 6.3 не пишет). Битый/нечитаемый файл — карточка
    /// `broken` с причиной дословно (честность: не молчаливый пропуск). Порядок —
    /// детерминированный (по имени файла). Каталога нет — пустой список (владелец
    /// стартует без сравнений, Reviews.cs `Dir` создаёт каталог при первой записи).
    #[must_use]
    pub fn reviews(&self) -> Vec<ReviewCard> {
        let dir = self.settings.app_dir().join("reviews");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut cards = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let file = path.file_name().map_or_else(
                || path.to_string_lossy().into_owned(),
                |n| n.to_string_lossy().into_owned(),
            );
            cards.push(review_card(&file, &path));
        }
        cards.sort_by(|a, b| a.file.cmp(&b.file));
        cards
    }

    // ── Восстановление Job (владелец очереди при Load) ──

    /// Восстановление Job из payload при `JobQueue::load` (Queue.cs:73/89 builder — C#
    /// передаёт `BuildJob`). Err → error-карточка (Queue.cs:106; parity-map:38,50).
    ///
    /// Владелец вызывает при старте: `queue.load(&|v| facade.restore(v))`
    /// (паритет Program.cs:56 — Load при старте).
    ///
    /// # Errors
    ///
    /// Err(причина) — отказ [`build_job`] (в т.ч. битый payload); причина уходит в
    /// error-карточку очереди (Queue.cs:106).
    pub fn restore(&self, payload: &Value) -> RestoreResult {
        let Some(obj) = payload.as_object() else {
            return Err("payload — не объект".to_string());
        };
        let req = build_request_from_payload(obj);
        self.build_job_for(&req).map_err(|e| e.to_string())
    }

    // ── Постановка (единая точка входа — BuildJob) ──

    /// Постановка задачи в очередь владельца: [`build_job`] (единая точка входа,
    /// parity-map.md:62 — проверки песочницы/лицензий внутри, фасад НЕ дублирует) →
    /// [`JobQueue::add`] (Queue.cs:146–152). Отказ `BuildJob` — ДО постановки: очередь
    /// владельца не засоряется (правило studio-queue AGENTS.md).
    ///
    /// «Start» НЕ принимается: фасад не запускает ничего (правило 4 CLAUDE.md). Флаг `auto`
    /// вычисляется как в C# `Enqueue` (Program.cs:191–192): `batch = recipe.Batch ||
    /// payload["enqueue"]`, `auto = !batch` (startNow — операция владельца «Repeat»/RunItem,
    /// Program.cs:180–184, у фасада его нет). `auto` лишь помечает задачу для цикла
    /// владельца — фактический ▶ по-прежнему нажимает владелец.
    ///
    /// `payload` — как C# `JsonObject b` (Program.cs:186): неизвестные ключи сохраняются
    /// (C# `b.DeepClone()`), «start» удаляется (Program.cs:190).
    ///
    /// # Errors
    ///
    /// [`ApiError::Build`] — отказ [`build_job`] (текст дословно C#, parity-map:30–32);
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn enqueue(&self, payload: &Map<String, Value>) -> Result<QueueItem, ApiError> {
        // C# Enqueue (Program.cs:188): BuildJob — единая точка входа.
        let req = build_request_from_payload(payload);
        let job = self.build_job_for(&req)?;

        // C# Program.cs:190–195: правки payload и параметры Add.
        let mut p = payload.clone();
        // Program.cs:190: «start» в payload больше не значит «запустить».
        p.remove("start");
        // Program.cs:193: проект закрепляется за задачей.
        p.insert(
            "projectId".to_string(),
            job.project_id.clone().map_or(Value::Null, Value::String),
        );
        // Тема нормализована BuildJob — в payload пишем нормализованную (образец —
        // проверенный порт make.rs:341).
        p.insert("topic".to_string(), Value::String(job.topic.clone()));
        // Program.cs:191–192: batch/auto (startNow — владелец, у фасада нет).
        let batch = job.recipe.batch || p.get("enqueue").and_then(Value::as_bool).unwrap_or(false);
        let auto = !batch;
        // Program.cs:194: группа — payload (trim), иначе DefaultGroup (уроки — «Тема / Раздел»).
        let group_raw = p.get("group").and_then(Value::as_str).unwrap_or("");
        let group = nonempty(group_raw.trim()).map_or_else(|| default_group(&job), str::to_string);
        // Program.cs:195: mode — payload, иначе s.RewriteMode (конфиг, не хардкод).
        let mode = p
            .get("mode")
            .and_then(Value::as_str)
            .map_or_else(|| self.settings.rewrite_mode.clone(), str::to_string);

        // Постановка через API очереди владельца (прямых записей queue.json из фасада нет).
        let item = self
            .queue
            .add(Some(job), mode, Value::Object(p), group, auto, now_iso())?;
        Ok(item)
    }

    // ── Операции владельца: cancel / bulk (задача 7.3, D-P7-3) ──

    /// Отмена задачи до старта (Queue.cs:295–306 `Cancel`; [`JobQueue::cancel`] queue.rs:416):
    /// waiting/paused → cancelled. «Отмена сильнее стопа сейчас» (отмена cts у идущей) —
    /// в Rust воркера движков ещё нет (открытый вопрос G8): [`JobQueue::cancel`] трогает
    /// только waiting/paused (идущие не отменяются — демон их не исполняет).
    ///
    /// Неизвестный id — no-op (Queue.cs:297: `FirstOrDefault … return`; C# `Cancel` — void,
    /// ответа ошибкой не даёт).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn cancel(&self, id: &str) -> Result<(), ApiError> {
        self.queue.cancel(id)?;
        Ok(())
    }

    /// Массовая правка не начатых задач (QueueOps.cs:11–72 `Bulk`): обёртка над
    /// [`studio_queue::ops::bulk`]; лимит — из [`Settings::queue_bulk_limit`]
    /// (QueueOps.cs:19; 500 по умолчанию, ops.rs:5–6 «числа из настроек»).
    /// Семантика — дословно C#: только не начатые (waiting/paused), идущие/готовые —
    /// skipped с причиной (queue.rs:493–503); op=voice пишет voiceId в payload
    /// («по умолчанию» при пустом, ops.rs:59–66); op=pause/unpause — hold-семантика
    /// (queue.rs:445–462). «Start» не принимается (D-P7-3): bulk ничего не запускает.
    ///
    /// Отличия от C# (зафиксированы в отчёте 7.3): проверка голоса в библиотеке
    /// (`Voices.Find`, QueueOps.cs:29–35) и почасовые проверки `SetVoice`
    /// (QueueOps.cs:55–71: «у этого вида задач нет голоса», «голос уже начитан»,
    /// пересборка Job под новый голос) — домен Voices/пересборка отложены; `ops::bulk`
    /// пишет payload, пересборку Job выполняет вызывающая сторона (ops.rs:88–93).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn bulk(
        &self,
        op: BulkOp,
        ids: &[String],
        voice_id: &str,
    ) -> Result<BulkOutcome, ApiError> {
        let limit = bulk_limit(&self.settings);
        let res = studio_queue::ops::bulk(&self.queue, op, ids, voice_id, limit)?;
        let skipped = res
            .skipped
            .into_iter()
            .map(|(id, reason)| BulkSkipped {
                name: self.item_title(&id),
                id,
                reason,
            })
            .collect();
        Ok(BulkOutcome {
            changed: res.changed,
            skipped,
            voice: res.voice,
            error: res.error,
        })
    }

    /// Название задачи для skipped (QueueOps.cs:46,52 `Title`): у урока с именем (≠ «gen») —
    /// «тема/имя», иначе тема; error-карточка (job=None) — тема из payload; задачи нет —
    /// вызывающий код подставит id (QueueOps.cs:46 — здесь id уже ключ skipped).
    fn item_title(&self, id: &str) -> String {
        match self.queue.find(id) {
            None => id.to_string(),
            Some(it) => match &it.job {
                Some(job) => {
                    if !job.name.is_empty() && job.name != "gen" {
                        format!("{}/{}", job.topic, job.name)
                    } else {
                        job.topic.clone()
                    }
                }
                None => payload_str(&it, "topic"),
            },
        }
    }

    // ── Песочница выдачи файлов (задача 7.3, /api/file + /api/thumb) ──

    /// Песочница выдачи результата (Dashboard.cs:374–377 `/api/file`, 402–409 `InRoots`/
    /// `Inside`): корни результатов ([`projects::roots`] = `OutputRoot` + `outputRoot`
    /// проектов, parity-map:153) + — только для `/api/file` — runs (загрузки, Dashboard.cs:366–372;
    /// у `/api/thumb` runs в C# НЕ разрешён, Dashboard.cs:214). Корни Reviews/Voices
    /// (`Reviews.Allows`/`Voices.Allows`) — отложенные домен-модули (план фазы 7, волна 2).
    ///
    /// Нормализация — `Path.GetFullPath` (Program.cs:218; [`studio_core::sandbox::full_path`]),
    /// проверка корня — `Under` (Program.cs:220 дословно; [`studio_core::sandbox::under`]):
    /// `..`/симлинк-компоненты сворачиваются ДО проверки префикса (иначе «внутри» по
    /// префиксу проходит путь `output\..\..\секрет` — тест 7.3 пинит это).
    ///
    /// Возвращает полный путь, если файл в песочнице (существование НЕ проверяется —
    /// вызывающий делает `File.Exists`-гейт, паритет Dashboard.cs:376); вне песочницы —
    /// `None` (вызывающий → 404, паритет Dashboard.cs:377: не 403 — оракула существования
    /// путей нет).
    #[must_use]
    pub fn allowed_output_file(&self, path: &str, include_runs: bool) -> Option<PathBuf> {
        let full = studio_core::sandbox::full_path(path);
        let mut roots = projects::roots(&self.settings, &self.registry);
        if include_runs {
            let runs = self.settings.runs_dir().to_string_lossy().into_owned();
            if !roots.iter().any(|r| r.eq_ignore_ascii_case(&runs)) {
                roots.push(runs);
            }
        }
        roots
            .iter()
            .any(|root| studio_core::sandbox::under(root, &full))
            .then_some(full)
    }

    /// [`BuildContext`] на реальном диске + вызов [`build_job`] — общий путь `enqueue` и
    /// `restore` (песочница живая: `AiRoot` + roots проектов + факты файлов).
    fn build_job_for(&self, req: &BuildRequest) -> Result<BuiltJob, BuildError> {
        let r = req
            .recipe
            .as_deref()
            .and_then(|k| self.recipes.iter().find(|x| x.key == k));
        let existing = existing_files(req, r);
        let facts = DiskFacts;
        let texts = DiskTexts;
        // Реестр проектов: roots песочницы (Program.cs:221–223) + резолв проекта (226).
        let entries: Vec<ProjectEntry> = self
            .registry
            .projects
            .iter()
            .map(|p| ProjectEntry {
                base: SandboxProject {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    folder: p.folder.clone(),
                    output_root: p.output_root.clone(),
                    brand: p.brand,
                    style: p.style.clone(),
                },
                topic_match: p.topic_match.clone(),
            })
            .collect();
        let sandbox_projects: Vec<SandboxProject> =
            entries.iter().map(|e| e.base.clone()).collect();
        let output_root = self.settings.output_root().to_string_lossy().into_owned();
        let active = Some(active_id(&self.registry).to_string());
        let sandbox = Sandbox {
            facts: &facts,
            ai_root: &self.settings.ai_root,
            projects: &sandbox_projects,
        };
        let ctx = BuildContext {
            recipes: &self.recipes,
            sandbox: &sandbox,
            projects: &entries,
            active_project: active,
            // Снимок object_info ComfyUI — нет (движки не запускаем; плагин-гейт честно
            // ответит «нет object_info», Program.cs:239–240; образец — make.rs:432–434).
            object_info: None,
            existing_files: &existing,
            default_count: self.settings.default_count,
            output_root: &output_root,
        };
        build_job(&ctx, &texts, req)
    }
}

// ──────────────────────────── Сборка приложения (6.1b) ────────────────────────────

/// Путь settings.json по умолчанию: каталог exe → родитель (портативный exe живёт в
/// каталоге приложения, settings.json — в корне AI). Единственный источник — studio-cli
/// использует эту функцию вместо своей копии (задача 6.1b, дубли сняты).
#[must_use]
pub fn default_settings_path() -> PathBuf {
    match std::env::current_exe() {
        Ok(exe) => exe.parent().and_then(std::path::Path::parent).map_or_else(
            || PathBuf::from("settings.json"),
            |dir| dir.join("settings.json"),
        ),
        Err(_) => PathBuf::from("settings.json"),
    }
}

/// Фасад приложения по пути settings.json (паритет старта демона, studio-cli
/// daemon.rs:49–66): `Settings::load` → `JobQueue::default_with_file` → [`ReadFacade::open`]
/// → старт-операции демона (`ensure_dirs` + `queue.load`). Окно UI (задача 6.1b) и CLI
/// собирают фасад одной сборкой — второго кода wiring нет.
///
/// Числа и пути — из [`Settings`] (конфиг); очередь — экземпляр процесса (правило
/// «очередь только через API [`studio_queue::JobQueue`]»).
///
/// Старт-операции (паритет C# Program.cs:56 / `daemon::prepare`): `ensure_dirs`
/// (logs/runs) и `queue.load` — битый/отсутствующий файл → пустая очередь (владелец
/// стартует молча пустым, Queue.cs:80–84); `load` создаёт каталог `app\queue`
/// (Queue.cs:78) — без него первая запись очереди падает (os error 3). Ошибки
/// намеренно не фатальны для окна: сбой диска всплывёт на первой постановке
/// (`enqueue` → `save`), окно UI не демон.
#[must_use]
pub fn open_app(settings_path: &Path) -> Arc<ReadFacade> {
    let settings = Settings::load(settings_path);
    let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
    let facade = ReadFacade::open(settings, Arc::clone(&queue));
    let _ = facade.settings().ensure_dirs();
    let _ = queue.load(&|payload| facade.restore(payload));
    Arc::new(facade)
}

/// Одна карточка сравнения (6.3): чтение + разбор + минимум полей вид 1/вид 2
/// (шапка `app/src/Reviews.cs`); битый/нечитаемый файл — `broken` дословно.
fn review_card(file: &str, path: &Path) -> ReviewCard {
    let base = ReviewCard {
        file: file.to_owned(),
        title: String::new(),
        question: String::new(),
        from: String::new(),
        kind: "unknown".to_owned(),
        items_count: 0,
        decided: false,
        broken: None,
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            return ReviewCard {
                broken: Some(err.to_string()),
                ..base
            };
        }
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(err) => {
            return ReviewCard {
                broken: Some(err.to_string()),
                ..base
            };
        }
    };
    let Some(obj) = value.as_object() else {
        return ReviewCard {
            broken: Some("payload — не объект".to_owned()),
            ..base
        };
    };
    let s = |k: &str| {
        obj.get(k)
            .and_then(Value::as_str)
            .map_or_else(String::new, str::to_owned)
    };
    let pairs = obj
        .get("pairs")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let items = obj
        .get("items")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let kind = if pairs > 0 {
        "pairs"
    } else if items > 0 {
        "items"
    } else {
        "unknown"
    };
    // Решение владельца: `decision` или `status: done` (шапка Reviews.cs); иначе «ждёт».
    let decided =
        obj.get("decision").is_some() || obj.get("status").and_then(Value::as_str) == Some("done");
    ReviewCard {
        file: file.to_owned(),
        title: s("title"),
        question: s("question"),
        from: s("from"),
        kind: kind.to_owned(),
        items_count: pairs.max(items),
        decided,
        broken: None,
    }
}

// ──────────────────────── Glue BuildJob (образец make.rs 3.7) ────────────────────────
//
// studio-core — чистый домен (FS-факты параметром, урок 3.2); фасад (api) — законное место
// glue-кода на реальном диске. CLI 3.7 держал свою копию (interim до фазы 7); после 7.1
// CLI может перейти на фасад (открытый вопрос — REPORT 6.0b), дубли тогда снимутся.

/// Строчный лимит глубины ссылок (симлинк/junction): структурная защита от циклов,
/// не число студии (AGENTS.md «числа из конфига» — про порты/таймауты/пороги).
const MAX_LINK_DEPTH: usize = 32;

/// Факты ФС на реальном диске (C#: `File.Exists`; `File.ResolveLinkTarget(full, true)`
/// — Program.cs:218–219; parity-map:62). Образец — make.rs:58–85.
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
                cur.parent().unwrap_or(Path::new(".")).join(target)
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

/// Файлы, которые «есть» на диске, для гейтов `BuildJob` (C#: `File.Exists` внутри
/// Program.cs:233/243/251/266/290 — studio-core получает факты параметром, урок 3.2):
/// promptFile/textFile/extraFile/image + файлы плагина, если рецепт плагинный
/// (Recipes.cs:109/159–166 — относительные пути от папки плагина). Образец — make.rs:445–494.
fn existing_files(req: &BuildRequest, r: Option<&Recipe>) -> Vec<PathBuf> {
    let mut cand: Vec<String> = Vec::new();
    for p in [
        req.prompt_file.as_deref(),
        req.text_file.as_deref(),
        req.extra_file.as_deref(),
        req.image.as_deref(),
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
/// studio-core, C# `Int(k, d)`), bool → `as_bool`. Образец — make.rs:499–531.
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

/// C#: `is { Length: > 0 }`: Some для непустой строки (образец — make.rs:559–561).
fn nonempty(s: &str) -> Option<&str> {
    if s.is_empty() { None } else { Some(s) }
}

/// Лимит bulk-операции из конфига ([`Settings::queue_bulk_limit`], QueueOps.cs:19);
/// несмысленное значение (≤ 0) — дефолт (страховка, числа из конфига не теряются;
/// образец — `Limits::from_settings` request.rs:47–52).
fn bulk_limit(settings: &Settings) -> usize {
    let default = Settings::default().queue_bulk_limit;
    let value = if settings.queue_bulk_limit > 0 {
        settings.queue_bulk_limit
    } else {
        default
    };
    usize::try_from(value).unwrap_or(1)
}

/// C#: `DefaultGroup` (Program.cs:200–201): у урока с «Раздел/Урок» — «Тема / Раздел»,
/// у остального — тема. `job.name` уже нормализован `BuildJob` (частки через «/»).
/// Образец — make.rs:533–543.
fn default_group(job: &BuiltJob) -> String {
    if job.recipe.engine == Engine::Film {
        let parts: Vec<&str> = job.name.split('/').filter(|p| !p.is_empty()).collect();
        if parts.len() > 1 {
            return format!("{} / {}", job.topic, parts[0]);
        }
    }
    job.topic.clone()
}

/// Строковое поле payload элемента (тема/ключ рецепта у error-карточки — job=None).
fn payload_str(item: &QueueItem, key: &str) -> String {
    item.payload
        .get(key)
        .and_then(Value::as_str)
        .map_or_else(String::new, str::to_string)
}

/// [`StepView`] из [`StepState`] (паритет полей 1:1, Queue.cs:5–25).
fn step_view(s: &StepState) -> StepView {
    StepView {
        name: s.name.clone(),
        label: s.label.clone(),
        status: s.status.clone(),
        detail: s.detail.clone(),
        file: s.file.clone(),
        sec: s.sec,
        gpu: s.gpu,
    }
}

/// Текущее время в формате «s» ISO 8601 (Queue.cs:127 `Added = DateTime.Now` → «s»).
/// Зеркало приватного `now_iso` studio-queue (queue.rs:571–586) — тот же UTC-формат в
/// queue.json; трогать studio-queue в 6.0b нельзя — унифицировать в фазе 7 (открытый
/// вопрос — REPORT 6.0b).
fn now_iso() -> String {
    use std::time::SystemTime;
    let d = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = d.as_secs();
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (y, m, day) = civil_from_days(i64::try_from(days).unwrap_or(i64::MAX));
    format!(
        "{y:04}-{m:02}-{day:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Дни с 1970-01-01 → (год, месяц, день) — алгоритм Howard Hinnant (без зависимостей;
/// зеркало queue.rs:589–600 — см. `now_iso`).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// Тестовый recipes.json (реальный файл на диске): BOM + json5-комментарий (формат
    /// реального recipes.json — parity-map:121) + три рецепта под фасада-тесты.
    const RECIPES_JSON: &str = "\u{FEFF}// тестовый recipes.json (задача 6.0b)
[
  {
    \"key\": \"photo-test\",
    \"short\": \"TEST\",
    \"title\": \"Тест-фото\",
    \"label\": \"фото (тест)\",
    \"sub\": \"подпись теста\",
    \"kind\": \"Images\",
    \"engine\": \"comfy\",
    \"eta\": \"≈1 с (фикстура)\",
    \"uses\": [
      { \"role\": \"рисует картинку\", \"name\": \"TestModel\", \"license\": \"Apache-2.0\", \"vram\": \"≈1 ГБ\" },
      { \"role\": \"понимает промпт\", \"name\": \"TestEnc\", \"license\": \"Proprietary\", \"vram\": \"≈2 ГБ\" }
    ]
  },
  {
    \"key\": \"mesh-test\",
    \"title\": \"Тест-3D\",
    \"kind\": \"3d\",
    \"engine\": \"mesh\",
    \"levels\": { \"low\": { \"label\": \"Низкий\", \"faces\": 5000, \"tex\": 512, \"mb\": 1.5 } }
  },
  {
    \"key\": \"film-test\",
    \"title\": \"Тест-урок\",
    \"kind\": \"Videos\",
    \"engine\": \"film\",
    \"takes\": 2
  }
]";

    /// Тестовый projects.json (реестр с активным p2).
    const PROJECTS_JSON: &str = r#"{
  "active": "p2",
  "projects": [
    { "id": "p1", "name": "Первый" },
    { "id": "p2", "name": "Второй", "brand": true, "style": "спокойный свет" }
  ]
}"#;

    static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// Уникальный временный каталог (параллельные тесты не мешают друг другу; настоящий
    /// диск — мок-тесты banned, AGENTS.md корня).
    fn tmp_dir(tag: &str) -> PathBuf {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("studio-api-read-{}-{tag}-{n}", std::process::id()));
        // Остатки прошлого прогона не должны влиять на тест (идиома settings.rs studio-core):
        // PID переиспользуется ОС, порядок параллельных тестов недетерминирован — каталог с
        // тем же именем мог остаться с прошлым queue.json (found verify 7.3: «enqueue» видел
        // 2 элемента вместо 1 — старый queue.json + новый).
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("временный каталог создаётся");
        dir
    }

    /// Реальный временный `AiRoot`: settings.json (кастомные числа — порт 9911, дефолт
    /// count 3, режим web), app\, очередь через `settings.queue_file()`.
    struct Fixture {
        /// `AiRoot` в форме для JSON-строк (прямые слеши — JSON-safe).
        ai_root: String,
        settings: Settings,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let dir = tmp_dir(tag);
            fs::create_dir_all(dir.join("app")).expect("app-каталог");
            let ai_root = dir.to_string_lossy().replace('\\', "/");
            let settings_path = dir.join("settings.json");
            fs::write(
                &settings_path,
                format!(
                    "{{ \"AiRoot\": \"{ai_root}\", \"DaemonPort\": 9911, \"DefaultCount\": 3, \"RewriteMode\": \"web\" }}"
                ),
            )
            .expect("settings.json пишется");
            let settings = Settings::load(&settings_path);
            assert_eq!(settings.ai_root, ai_root, "settings.json прочитан");
            assert_eq!(settings.daemon_port, 9911);
            Self { ai_root, settings }
        }

        fn with_recipes(&self, text: &str) {
            fs::write(self.settings.app_dir().join("recipes.json"), text)
                .expect("recipes.json пишется");
        }

        fn with_projects(&self, text: &str) {
            fs::write(self.settings.app_dir().join("projects.json"), text)
                .expect("projects.json пишется");
        }

        fn queue_arc(&self) -> Arc<JobQueue> {
            Arc::new(JobQueue::default_with_file(self.settings.queue_file()))
        }

        /// Фасад НА ТОЙ ЖЕ очереди, что и тест (владелец = тест: `load`/`mark_running` —
        /// только через API `JobQueue`).
        fn facade(&self, queue: &Arc<JobQueue>) -> ReadFacade {
            ReadFacade::open(self.settings.clone(), Arc::clone(queue))
        }
    }

    /// Симуляция владельца: подъём очереди с диска при старте (Program.cs:56) с
    /// restore-колбэком фасада (Queue.cs:73/89 builder).
    fn owner_load(facade: &ReadFacade, queue: &JobQueue) {
        queue
            .load(&|v| facade.restore(v))
            .expect("очередь поднимается с диска");
    }

    /// Валидный payload постановки (рецепт фикстуры, тема, текст ≥4 букв — Program.cs:311).
    fn valid_payload() -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("recipe".into(), Value::String("photo-test".into()));
        m.insert("topic".into(), Value::String("Тест Тема".into()));
        m.insert(
            "text".into(),
            Value::String("нормальный текст задачи".into()),
        );
        m
    }

    /// Полный контур: `AiRoot` + рецепты + проекты + очередь (поднята владельцем).
    fn full_setup(tag: &str) -> (Fixture, Arc<JobQueue>, ReadFacade) {
        let f = Fixture::new(tag);
        f.with_recipes(RECIPES_JSON);
        f.with_projects(PROJECTS_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        owner_load(&facade, &queue);
        (f, queue, facade)
    }

    #[test]
    fn open_reads_settings_recipes_projects() {
        let (f, _queue, facade) = full_setup("open");
        // Настройки — с диска (реальный settings.json).
        assert_eq!(facade.settings().ai_root, f.ai_root);
        assert!(facade.broken_recipes().is_empty());
        // Рецепты — порядок recipes.json, BOM и // комментарий съедены.
        let recipes = facade.recipes();
        let keys: Vec<&str> = recipes.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, ["photo-test", "mesh-test", "film-test"]);
        // Проекты — реестр с диска, активный p2.
        let pv = facade.projects();
        assert_eq!(pv.active, "p2");
        let p2 = pv.projects.iter().find(|p| p.id == "p2").expect("p2");
        assert!(p2.active && p2.brand);
        assert_eq!(p2.style, "спокойный свет");
        assert!(
            !pv.projects
                .iter()
                .find(|p| p.id == "p1")
                .expect("p1")
                .active
        );
    }

    #[test]
    fn empty_snapshot_real_queue_json() {
        // Очередь сейчас 0 задач (parity-map:159): Load без файла → пустая валидная очередь.
        let f = Fixture::new("empty");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        owner_load(&facade, &queue);

        // queue.json создан на диске (Queue.cs:78/112 — Save после Load) и валиден.
        let text = fs::read_to_string(f.settings.queue_file()).expect("queue.json существует");
        let v: Value = serde_json::from_str(&text).expect("валидный JSON");
        assert_eq!(v["items"].as_array().map_or(0, Vec::len), 0);

        let snap = facade.queue_snapshot();
        assert!(!snap.running, "▶ не запущено (состояние только чтение)");
        assert!(snap.rows.is_empty());
        assert_eq!(snap.counts, StatusCounts::default());
    }

    #[test]
    fn enqueue_via_buildjob_writes_real_queue_json() {
        let (f, _queue, facade) = full_setup("enqueue");
        let item = facade
            .enqueue(&valid_payload())
            .expect("постановка проходит");

        // Реальный queue.json на диске — через studio-queue (фасад не писал файл напрямую).
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let v: Value = serde_json::from_str(&text).expect("валидный");
        let items = v["items"].as_array().expect("массив items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"].as_str(), Some(item.id.as_str()));
        assert_eq!(items[0]["status"].as_str(), Some("waiting"));
        assert_eq!(
            items[0]["payload"]["topic"].as_str(),
            Some("Тест Тема"),
            "payload для «Повторить»/восстановления"
        );

        // Снимок для UI-строки QueueReadout: позиция/статус/тема/рецепт/ETA/VRAM.
        let snap = facade.queue_snapshot();
        assert_eq!(snap.rows.len(), 1);
        let row = &snap.rows[0];
        assert_eq!(row.position, 1, "позиция — 1-based порядковый");
        assert_eq!(row.status, QueueStatus::Known(KnownQueueStatus::Waiting));
        assert_eq!(row.topic, "Тест Тема");
        assert_eq!(row.recipe_key, "photo-test");
        assert_eq!(row.recipe_title, "Тест-фото", "заголовок из recipes.json");
        assert_eq!(
            row.eta.as_deref(),
            Some("≈1 с (фикстура)"),
            "ETA — Recipe.eta"
        );
        assert_eq!(
            row.vram,
            vec!["≈1 ГБ".to_string(), "≈2 ГБ".to_string()],
            "VRAM — компоненты рецепта"
        );
        assert_eq!(row.added.len(), 19, "added — формат «s» ISO 8601");
        assert_eq!(snap.counts.waiting, 1);
    }

    #[test]
    fn enqueue_sandbox_refusal_comes_from_buildjob_before_queue() {
        let (f, _queue, facade) = full_setup("sandbox");

        // Файл ВНЕ песочницы (отдельный временный каталог) — реальный файл, чтобы проверка
        // дошла до песочницы (существование проверяется первым, Program.cs:251).
        let outside = tmp_dir("sandbox-outside");
        let doc = outside.join("doc.md");
        fs::write(&doc, "# текст урока для теста песочницы").expect("пишем файл");

        let mut payload = valid_payload();
        payload.remove("text");
        payload.insert(
            "textFile".into(),
            Value::String(doc.to_string_lossy().into_owned()),
        );

        let err = facade
            .enqueue(&payload)
            .expect_err("отказ песочницы ожидается");
        // Дословное сообщение даёт BuildJob (parity-map:30–32) — фасад НЕ дублирует:
        // сверяем с прямым вызовом того же build_job для того же запроса.
        let req = build_request_from_payload(&payload);
        let direct = facade
            .build_job_for(&req)
            .expect_err("BuildJob отказывает на том же запросе");
        assert_eq!(err.to_string(), direct.to_string(), "текст — из BuildJob");
        match &err {
            ApiError::Build(BuildError::TextFileOutside { ai_root, path }) => {
                assert_eq!(ai_root, &facade.settings().ai_root);
                assert_eq!(path, &doc.to_string_lossy().into_owned());
            }
            other => panic!("ожидался отказ песочницы, получен: {other:?}"),
        }
        // Отказ ДО постановки: очередь владельца не засорена (studio-queue AGENTS.md).
        let snap = facade.queue_snapshot();
        assert!(snap.rows.is_empty(), "отказ — очередь чиста");
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let v: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(
            v["items"].as_array().map_or(0, Vec::len),
            0,
            "queue.json чист"
        );
    }

    #[test]
    fn enqueue_group_explicit_and_default() {
        let (_f, _queue, facade) = full_setup("group");
        // Явная группа — как в payload (Program.cs:194, trim).
        let mut p1 = valid_payload();
        p1.insert("group".into(), Value::String("Моя группа".into()));
        let i1 = facade.enqueue(&p1).expect("постановка 1");
        assert_eq!(i1.group, "Моя группа");
        // Без группы — DefaultGroup: у не-урока это тема (Program.cs:200–201).
        let i2 = facade.enqueue(&valid_payload()).expect("постановка 2");
        assert_eq!(i2.group, "Тест Тема");
        let snap = facade.queue_snapshot();
        assert_eq!(snap.rows[0].position, 1);
        assert_eq!(snap.rows[1].position, 2);
    }

    #[test]
    fn enqueue_auto_and_mode_follow_csharp() {
        // C# Program.cs:191–192: batch = recipe.Batch || b["enqueue"]; auto = startNow || !batch.
        // startNow — операция владельца («Repeat»/RunItem, Program.cs:180–184); у фасада
        // start НЕТ (правило 4 CLAUDE.md) → auto = !batch.
        // C# Program.cs:195: mode — b["mode"] ?? s.RewriteMode (конфиг).
        let (f, _queue, facade) = full_setup("auto");
        // Одиночная (без enqueue): auto=true, mode — из настроек (web, не хардкод).
        let i1 = facade.enqueue(&valid_payload()).expect("постановка 1");
        assert!(i1.auto, "одиночная без enqueue → auto (Program.cs:192)");
        assert_eq!(i1.mode, "web", "mode без payload → s.RewriteMode");
        // Агент/скрипт (enqueue=true → batch): auto=false, mode из payload.
        let mut p2 = valid_payload();
        p2.insert("enqueue".into(), Value::Bool(true));
        p2.insert("mode".into(), Value::String("raw".into()));
        let i2 = facade.enqueue(&p2).expect("постановка 2");
        assert!(
            !i2.auto,
            "enqueue=true → batch → auto=false (Program.cs:191)"
        );
        assert_eq!(i2.mode, "raw");

        // parity-map:57: Auto НЕ сериализуется — после перезапуска всё ждёт ▶.
        let q2 = f.queue_arc();
        owner_load(&facade, &q2);
        let it = q2.find(&i1.id).expect("элемент найден");
        assert!(!it.auto, "после перезапуска auto=false");
    }

    #[test]
    fn enqueue_film_default_group_and_text_file_in_sandbox() {
        let f = Fixture::new("film");
        f.with_recipes(RECIPES_JSON);
        // Текст урока ВНУТРИ песочницы (AiRoot) — реальный файл (Program.cs:249–255).
        let doc = f.settings.app_dir().join("doc.md");
        fs::write(
            &doc,
            "Текст урока достаточной длины для BuildJob (не меньше 20 символов).",
        )
        .expect("пишем doc.md");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        owner_load(&facade, &queue);

        let mut payload = Map::new();
        payload.insert("recipe".into(), Value::String("film-test".into()));
        payload.insert("topic".into(), Value::String("Ponial".into()));
        payload.insert("name".into(), Value::String("03-Threading/Lock".into()));
        payload.insert(
            "textFile".into(),
            Value::String(doc.to_string_lossy().into_owned()),
        );
        let item = facade.enqueue(&payload).expect("урок встаёт в очередь");
        // DefaultGroup урока: «Тема / Раздел» (Program.cs:200–201).
        assert_eq!(item.group, "Ponial / 03-Threading");
        let snap = facade.queue_snapshot();
        assert_eq!(
            snap.rows[0].status,
            QueueStatus::Known(KnownQueueStatus::Waiting)
        );
        assert_eq!(snap.rows[0].topic, "Ponial");
    }

    #[test]
    fn restore_roundtrip_survives_restart() {
        // Постановка → «перезапуск» (новый JobQueue читает тот же файл, Program.cs:56) →
        // Job восстановлен из payload через BuildJob (Queue.cs:89), error-карточки нет.
        let (f, _queue, facade) = full_setup("roundtrip");
        let item = facade.enqueue(&valid_payload()).expect("постановка");

        let queue2 = f.queue_arc();
        owner_load(&facade, &queue2);
        let it = queue2.find(&item.id).expect("элемент найден");
        assert_eq!(it.status, STATUS_WAITING, "после перезапуска ждёт ▶");
        let job = it.job.as_ref().expect("job восстановлен из payload");
        assert_eq!(
            job.topic,
            item.job.as_ref().expect("job у добавленной").topic
        );
        assert_eq!(job.recipe.key, "photo-test");
        assert!(it.error.is_none(), "успешный restore — без error-карточки");
    }

    #[test]
    fn snapshot_statuses_positions_counts_and_error_card() {
        // Фикстура очереди: реальный queue.json на диске (сейчас в репозитории 0 задач —
        // parity-map:159;statuses строятся руками). Загрузка — через facade.restore.
        let f = Fixture::new("statuses");
        f.with_recipes(RECIPES_JSON);
        let qf = f.settings.queue_file();
        fs::create_dir_all(qf.parent().expect("родительский каталог")).expect("каталог queue");
        let mk = |id: &str, group: &str, status: &str, recipe: &str| {
            serde_json::json!({
                "id": id, "group": group, "status": status, "mode": "local",
                "added": "2026-12-06T10:00:00",
                "payload": { "recipe": recipe, "topic": "Тест", "text": "нормальный текст задачи" }
            })
        };
        let doc = serde_json::json!({
            "running": false,
            "items": [
                mk("aaaa0001", "G1", "waiting", "photo-test"),
                mk("aaaa0002", "G1", "paused", "photo-test"),
                mk("aaaa0003", "G2", "done", "photo-test"),
                // Рецепт «gone-recipe» неизвестен → restore Err → error-карточка (Queue.cs:106).
                mk("aaaa0004", "G2", "waiting", "gone-recipe"),
                mk("aaaa0005", "G3", "cancelled", "photo-test"),
                mk("aaaa0006", "G3", "waiting", "photo-test"),
                // Неизвестный статус — pass-through (Other), не молчащий дефолт.
                mk("weird0001", "G3", "mutter", "photo-test"),
            ]
        });
        fs::write(&qf, serde_json::to_string_pretty(&doc).expect("json")).expect("пишем fixture");

        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        owner_load(&facade, &queue);
        // running — через API владельца (mark_running — операция цикла владельца).
        queue.mark_running("aaaa0006").expect("mark_running");

        let snap = facade.queue_snapshot();
        assert_eq!(snap.rows.len(), 7);
        let positions: Vec<usize> = snap.rows.iter().map(|r| r.position).collect();
        assert_eq!(positions, vec![1, 2, 3, 4, 5, 6, 7], "позиции — 1-based");
        let status = |i: usize| snap.rows[i].status.clone();
        assert_eq!(status(0), QueueStatus::Known(KnownQueueStatus::Waiting));
        assert_eq!(status(1), QueueStatus::Known(KnownQueueStatus::Paused));
        assert_eq!(status(2), QueueStatus::Known(KnownQueueStatus::Done));
        assert_eq!(status(3), QueueStatus::Known(KnownQueueStatus::Error));
        assert_eq!(status(4), QueueStatus::Known(KnownQueueStatus::Cancelled));
        assert_eq!(status(5), QueueStatus::Known(KnownQueueStatus::Running));
        assert_eq!(
            status(6),
            QueueStatus::Other("mutter".to_string()),
            "неизвестный статус — pass-through"
        );
        // Error-карточка: текст — сообщение BuildJob дословно (Queue.cs:106; parity-map:38,50).
        let err4 = snap.rows[3].error.clone().expect("error-карточка");
        assert!(
            err4.contains("Не выбрано, что создать"),
            "сообщение BuildJob в карточке: {err4}"
        );
        let c = &snap.counts;
        assert_eq!(
            (
                c.waiting,
                c.running,
                c.paused,
                c.done,
                c.error,
                c.cancelled,
                c.other
            ),
            (1, 1, 1, 1, 1, 1, 1),
            "счётчики по статусам"
        );
    }

    #[test]
    fn recipes_view_license_levels_kind() {
        let (_f, _queue, facade) = full_setup("recipes");
        let recipes = facade.recipes();
        let photo = recipes
            .iter()
            .find(|r| r.key == "photo-test")
            .expect("photo");
        assert_eq!(photo.kind, Kind::Images);
        assert_eq!(photo.engine, Engine::Comfy);
        assert_eq!(photo.title, "Тест-фото");
        assert_eq!(photo.uses.len(), 2);
        // Лицензия — производная studio-core (Recipes.cs:300, решение C7), не дубль.
        assert!(photo.uses[0].license_ok, "Apache-2.0 — в allowlist");
        assert!(!photo.uses[1].license_ok, "Proprietary — не в allowlist");
        let mesh = recipes.iter().find(|r| r.key == "mesh-test").expect("mesh");
        assert_eq!(mesh.kind, Kind::ThreeD);
        assert_eq!(mesh.engine, Engine::Mesh);
        assert_eq!(mesh.levels.len(), 1, "уровни — порядок recipes.json");
        assert_eq!(mesh.levels[0].key, "low");
        assert_eq!(mesh.levels[0].label, "Низкий");
        assert_eq!(mesh.levels[0].faces, 5000);
        assert!(mesh.levels[0].mb > 0.0, "бюджет GLB положительный");
        let film = recipes.iter().find(|r| r.key == "film-test").expect("film");
        assert_eq!(film.engine, Engine::Film);
        assert!(!film.batch, "batch — поле рецепта (в фикстуре не задан)");
    }

    #[test]
    fn settings_view_numbers_from_config() {
        // Все числа — из settings.json (не хардкод): порт 9911 ≠ дефолт 8191.
        let f = Fixture::new("settings");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let sv = facade.settings_view();
        assert_eq!(sv.daemon_port, 9911, "порт из конфига");
        assert_eq!(sv.default_count, 3, "дефолт count из конфига");
        assert_eq!(sv.rewrite_mode, "web", "режим переписчика из конфига");
        assert_eq!(sv.ai_root, f.ai_root);
        // Производные пути — от AiRoot (сверка по нормализованным разделителям:
        // settings.json пишет AiRoot прямыми слешами, join добавляет разделитель платформы).
        let norm = |p: &str| p.replace('\\', "/");
        assert!(
            norm(&sv.app_dir).ends_with("/app"),
            "app_dir: {}",
            sv.app_dir
        );
        assert!(
            norm(&sv.output_root).ends_with("/output"),
            "output_root: {}",
            sv.output_root
        );
        assert!(
            norm(&sv.queue_file).ends_with("/queue/queue.json"),
            "queue_file: {}",
            sv.queue_file
        );
        assert!(
            sv.load_warning.is_none(),
            "настройки с диска — без предупреждения"
        );
    }

    #[test]
    fn broken_recipes_degraded_without_crash() {
        // Битый рецепт не роняет старт (паритет C# Recipes.cs:74–75; образец CLI make.rs).
        let f = Fixture::new("broken");
        f.with_recipes(
            r#"[
  { "key": "photo-test", "title": "Тест-фото", "kind": "Images", "engine": "comfy" },
  { "key": "broken-test", "title": "Битый", "kind": "nonsense", "engine": "comfy" }
]"#,
        );
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        assert_eq!(facade.recipes().len(), 1, "рабочий рецепт принят");
        assert_eq!(facade.broken_recipes().len(), 1);
        assert_eq!(facade.broken_recipes()[0].what, "рецепт #2");
        // Снимок работает в degraded-режиме.
        owner_load(&facade, &queue);
        assert!(facade.queue_snapshot().rows.is_empty());

        // recipes.json вовсе отсутствует → broken-запись «recipes.json» (make.rs:125–131).
        let f2 = Fixture::new("broken-missing");
        let queue2 = f2.queue_arc();
        let facade2 = f2.facade(&queue2);
        assert!(facade2.recipes().is_empty());
        assert_eq!(facade2.broken_recipes().len(), 1);
        assert_eq!(facade2.broken_recipes()[0].what, "recipes.json");
        assert!(facade2.broken_recipes()[0].why.contains("не читается"));
    }

    #[test]
    fn projects_seed_when_file_missing() {
        // Нет projects.json → Seed (Projects.cs:40–43; load_registry).
        let f = Fixture::new("seed");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let pv = facade.projects();
        assert_eq!(pv.active, "general", "active → general (Projects.cs:57)");
        let ids: Vec<&str> = pv.projects.iter().map(|p| p.id.as_str()).collect();
        assert!(
            ids.contains(&"general") && ids.contains(&"istok") && ids.contains(&"ponial"),
            "Seed-записи: {ids:?}"
        );
    }

    #[test]
    fn projects_bom_stripped_reads_registry() {
        // БOM projects.json снимает load_registry → parse_registry (projects.rs:203, урок 3.4;
        // C# File.ReadAllText снимает сам — Projects.cs:38–40). Тест пинит end-to-end: BOM-файл
        // → реестр с диска (active p2), не Seed (active general) — активный проект/бренды не
        // пропадают из UI. MINOR-1 ревью 6.0b: load_registry BOM снимает сам, facade-правка не нужна.
        let f = Fixture::new("projects-bom");
        f.with_recipes(RECIPES_JSON);
        f.with_projects(&format!("\u{FEFF}{PROJECTS_JSON}"));
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let pv = facade.projects();
        assert_eq!(
            pv.active, "p2",
            "BOM снят — реестр прочитан с диска, а не Seed"
        );
        let p2 = pv.projects.iter().find(|p| p.id == "p2").expect("p2");
        assert!(p2.brand && p2.active);
        assert_eq!(p2.style, "спокойный свет");
    }

    #[test]
    fn snapshot_serializes_for_phase7_http() {
        // Снапшот-типы сериализуются (фаза 7 HTTP отдаст их клиенту как есть).
        let (_f, _queue, facade) = full_setup("serde");
        facade.enqueue(&valid_payload()).expect("постановка");
        let snap = facade.queue_snapshot();
        let text = serde_json::to_string(&snap).expect("снимок сериализуется");
        let v: Value = serde_json::from_str(&text).expect("валидный JSON");
        assert_eq!(v["running"], false);
        assert_eq!(v["rows"][0]["position"], 1);
        assert_eq!(v["rows"][0]["status"], "waiting", "статус — голая строка");
        assert_eq!(v["rows"][0]["eta"], "≈1 с (фикстура)");
        assert_eq!(v["rows"][0]["vram"].as_array().map_or(0, Vec::len), 2);
        assert_eq!(v["counts"]["waiting"], 1);
        // Прочие view-типы — тоже сериализуемы.
        assert!(serde_json::to_string(&facade.recipes()).is_ok());
        assert!(serde_json::to_string(&facade.settings_view()).is_ok());
        assert!(serde_json::to_string(&facade.projects()).is_ok());
    }

    #[test]
    fn enqueue_payload_start_field_removed_and_project_fixed() {
        // C# Program.cs:190: «start» в payload больше не значит «запустить» — удаляется;
        // Program.cs:193:projectId закрепляется. Проверяем на queue.json.
        let (f, _queue, facade) = full_setup("payload");
        let mut payload = valid_payload();
        payload.insert("start".into(), Value::Bool(true));
        payload.insert("enqueue".into(), Value::Bool(true));
        let item = facade.enqueue(&payload).expect("постановка");
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let v: Value = serde_json::from_str(&text).expect("валидный");
        let it = &v["items"][0];
        assert!(
            it["payload"].get("start").is_none(),
            "«start» удалён из payload (Program.cs:190)"
        );
        assert_eq!(
            it["payload"]["projectId"].as_str(),
            Some("p2"),
            "активный проект"
        );
        // auto=false (enqueue=true → batch), но в queue.json auto НЕ сериализуется (parity-map:57).
        assert!(
            item.payload.get("start").is_none(),
            "«start» удалён и из возвращённого payload"
        );
    }

    // ── Сравнения «Сравнить» (задача 6.3) ──

    #[test]
    fn reviews_missing_and_empty_dir_are_empty() {
        let f = Fixture::new("reviews-empty");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        // Каталога reviews нет — пустой список (владелец стартует без сравнений).
        assert!(facade.reviews().is_empty(), "нет каталога — пустой список");
        // Каталог есть, но пуст — тот же результат.
        fs::create_dir_all(f.settings.app_dir().join("reviews")).expect("каталог");
        assert!(
            facade.reviews().is_empty(),
            "пустой каталог — пустой список"
        );
    }

    #[test]
    fn reviews_cards_pairs_items_and_decided() {
        let f = Fixture::new("reviews-cards");
        let dir = f.settings.app_dir().join("reviews");
        fs::create_dir_all(&dir).expect("каталог");
        // Вид 1 «пары» — без решения владельца («ждёт»).
        fs::write(
            dir.join("20261209-000000-voice.json"),
            r#"{ "title": "Голос для Истока", "question": "Какой диктор лучше?",
                 "from": "сессия CosyVoice",
                 "pairs": [ { "a": { "label": "Qwen3", "path": "x.wav" },
                             "b": { "label": "CosyVoice", "path": "y.wav" } } ] }"#,
        )
        .expect("пары пишется");
        // Вид 2 «набор» — с решением владельца (status: done).
        fs::write(
            dir.join("20261209-111111-refs.json"),
            r#"{ "title": "Доска референсов", "question": "Что взять в ролик?",
                 "from": "motion-director", "kind": "image", "status": "done",
                 "items": [ { "id": "01", "label": "Латунные поля", "path": "01.png" },
                            { "id": "02", "label": "Медь", "path": "02.png" } ] }"#,
        )
        .expect("набор пишется");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let cards = facade.reviews();
        assert_eq!(cards.len(), 2, "две карточки");
        // Порядок детерминированный — по имени файла.
        assert_eq!(cards[0].file, "20261209-000000-voice.json");
        assert_eq!(cards[0].kind, "pairs");
        assert_eq!(cards[0].items_count, 1);
        assert_eq!(cards[0].title, "Голос для Истока");
        assert!(!cards[0].decided, "без решения — «ждёт»");
        assert_eq!(cards[1].file, "20261209-111111-refs.json");
        assert_eq!(cards[1].kind, "items");
        assert_eq!(cards[1].items_count, 2);
        assert!(cards[1].decided, "status: done — решение есть");
        assert!(cards.iter().all(|c| c.broken.is_none()), "битых нет");
    }

    #[test]
    fn reviews_broken_file_is_visible_verbatim() {
        let f = Fixture::new("reviews-broken");
        let dir = f.settings.app_dir().join("reviews");
        fs::create_dir_all(&dir).expect("каталог");
        // Битый JSON — карточка broken с причиной дословно (честность: не молчаливый пропуск).
        fs::write(dir.join("20261209-222222-bad.json"), "{ не json").expect("битый файл пишется");
        // Файл не-json — игнорируется (фильтр расширений).
        fs::write(dir.join("заметка.txt"), "не карточка").expect("txt пишется");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let cards = facade.reviews();
        assert_eq!(cards.len(), 1, "только json-файл, txt пропущен");
        let broken = cards[0].broken.as_deref().expect("битый виден");
        assert!(!broken.is_empty(), "причина дословно непуста");
        assert_eq!(cards[0].file, "20261209-222222-bad.json");
    }
}
