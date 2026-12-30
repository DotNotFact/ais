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
//! - «Start» НЕ принимается: у фасада НЕТ методов start/pause/resume — ▶ и управление
//!   запуском только у владельца очереди (правило 4 CLAUDE.md; parity-map.md:53).
//!   Единственное исключение останова — [`ReadFacade::free_pc`]/[`ReadFacade::stop_now`]
//!   (задача 7.5): отмена ИДУЩЕГО прогона движка (C# `Live.Cancel` в `/api/free`,
//!   Dashboard.cs:393) — не запуск и не управление очередью; осознанное изменение
//!   границы зафиксировано в TODO (7.5).
//!   Операции владельца (задача 7.3, D-P7-3): [`ReadFacade::cancel`] (Queue.cs:295–306)
//!   и [`ReadFacade::bulk`] (QueueOps.cs:11–72 — «Голос…», «Пауза», «Снять паузу»);
//!   семантика — дословно C# (обёртки над [`studio_queue::JobQueue::cancel`] и
//!   [`studio_queue::ops::bulk`]), не выдумана;
//! - все числа (порт, дефолт count, режим переписчика, лимиты) — из [`Settings`], не хардкод;
//! - ошибки — только thiserror ([`ApiError`]); unwrap/expect/panic в коде либы запрещены.

use std::fmt::Write as _;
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
    BuildContext, BuildError, BuildRequest, BuiltJob, FileTexts, ProjectEntry, Settings,
    SettingsError, build_job, license_ok,
};

use crate::wishlist::{WishError, WishItem, Wishlist};
mod media_brief;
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
    /// Валидация/запись настроек из окна (задача 6.4b): `SettingsError`
    /// (валидация полей ядра, атомарная запись) — текст доходит до UI дословно.
    #[error(transparent)]
    Settings(#[from] SettingsError),
    /// Отказ разбора/записи карточки сравнения (Reviews.cs `ArgumentException`
    /// тексты дословно из ядра; сюда же — плохой id и ошибки диска reviews/).
    #[error("{0}")]
    Review(String),
    /// Отказ словаря озвучки (Dict.cs тексты дословно; сюда же — ошибки диска tools/).
    #[error("{0}")]
    Dict(String),
    /// Отказ генератора харнеса (MVP, без C#-аналога): LLM-бэкенд недоступен,
    /// неизвестный скилл, путь вне `AiRoot`, невалидный путь файла манифеста.
    /// HTTP-слой мапит в 400 (как соседние `Review`/`Dict`).
    #[error("{0}")]
    Harness(String),
    /// Конфликт записи харнеса без `force`: файлы уже существуют — список
    /// относительных путей дословно в ошибке; HTTP-слой мапит в 409.
    #[error("файлы уже существуют (нужен force): {}", .0.join(", "))]
    HarnessConflict(Vec<String>),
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

/// Статус элемента в снимке: известные — [`KnownQueueStatus`].
///
/// Неизвестная строка из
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
///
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
    pub result_ids: Vec<String>,
    pub request_id: Option<String>,
    pub retry_of: Option<String>,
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
    /// Запустится без нажатия ▶ (очередь запущена/auto/группа запущена) — C# `runnable`.
    pub runnable: bool,
    /// Оценка полной длительности по истории запусков, секунды (C# `expectedSec`).
    pub expected_sec: Option<i64>,
    /// Через сколько начнётся ждущая задача, секунды (C# `startsInSec`): сумма остатков впереди.
    pub starts_in_sec: Option<i64>,
    /// Остаток идущей задачи, секунды (C# `leftSec` без Live-процента: expected − прошло, минимум 5).
    pub left_sec: Option<i64>,
    /// Индекс стадии Live (C# `stageIndex`, только у идущей).
    pub stage_index: Option<i64>,
    /// Текст стадии Live (C# `stage`, только у идущей).
    pub stage: Option<String>,
    /// Процент внутри стадии генерации (C# `percent`, только у идущей).
    pub percent: Option<f64>,
    /// Общий процент задачи (C# `total`: стадия 1→3, 2→7, 3+→10+percent*0.9; у урока — percent).
    pub total: Option<f64>,
    /// Секунд с последнего сдвига прогресса (C# `quietSec`: видно, не зависло ли).
    pub quiet_sec: Option<i64>,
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
    pub revision: u64,
    /// Состояние «▶ запущено» (Queue.cs:69 `Running`) — только чтение; ▶ нажимает владелец.
    pub running: bool,
    pub rows: Vec<QueueRow>,
    pub counts: StatusCounts,
    /// Суммарный остаток всех задач, секунды (C# `QueueState` `leftSec`).
    pub left_sec: i64,
    /// Остаток только запущенного контура: идущая + runnable ждущие (C# `leftSecRunning`).
    pub left_sec_running: i64,
}

// ─────────────────────────── Bulk-правки (задача 7.3) ───────────────────────────

/// Пропущенная bulk-правка (паритет C# QueueOps.cs:46: `{ id, name, reason }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BulkSkipped {
    pub id: String,
    /// Название задачи (QueueOps.cs:52 `Title`): «тема/имя» у урока с именем (≠ «gen»),
    /// иначе тема; задача не найдена — id (QueueOps.cs:46: `item is null ? id : …`).
    pub name: String,
    pub reason: String,
}

/// Результат bulk-правки (паритет C# QueueOps.cs:9: `{ changed, skipped:[{id,name,reason}],
/// voice, error }`).
///
/// `voice`/`error` в JSON отсутствуют при `None` — C# не выставляет эти
/// ключи для pause/unpause без ошибки (QueueOps.cs:17–39).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
/// (`<design_system>`:210).
///
/// `license_ok` — производная [`license_ok`] (Recipes.cs:300,
/// решение C7): флаг «commercial» в recipes.json больше нет.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
/// `<design_system>`:215).
///
/// ВСЕ значения — из [`Settings`] (конфиг), фасад ничего не
/// вычисляет и не хардкодит. Тема (палитры) — domain studio-theme, сюда не входит.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsView {
    pub ai_root: String,
    pub data_dir: String,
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectsView {
    /// Id активного проекта («general», когда найти некого — `projects::state`).
    pub active: String,
    pub projects: Vec<ProjectView>,
}

/// Карточка сравнения в представлении UI (вкладка «Сравнить», задача 6.3): файл
/// `app\reviews\<id>.json` и минимум полей для показа состояния «ждёт решения
/// владельца».
///
/// Формат — шапка `app/src/Reviews.cs` (вид 1 «пары» / вид 2 «набор»);
/// решение пишет владелец (C#-окно/API) — фасад только читает (срез 6.3).
/// Битый файл виден (`broken` дословно), а не молча пропускается (честность).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

/// Строка плана уборки (`Keep.Item`, Keep.cs:159): штамп и срок ухода.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepPlanItem {
    /// Полный путь файла.
    pub path: String,
    /// Сохранить навсегда (штамп свой/спутника/папки).
    pub kept: bool,
    /// Когда уйдёт в автоуборку (ISO «s»); None — никогда.
    pub due_at: Option<String>,
}

/// Итог постановки refine-задачи (`POST /api/refine`, Dashboard.cs:310–355):
/// `how` — ветка (look|mesh|size), `id` — новая задача, `error` — текст отказа C#.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefineOutcome {
    /// Ветка доработки, если выбрана.
    pub how: Option<String>,
    /// id поставленной задачи (успех).
    pub id: Option<String>,
    /// Текст отказа (info/error веток Dashboard.cs:315–351).
    pub error: Option<String>,
}

/// Исход закрепления кандидата (`Lab.Promote`, Lab.cs:188–232): счёт всегда
/// известен — CLI печатает его первой строкой, как C#.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabPromoteOutcome {
    /// Кандидат записан в цель, бэкап и строка `promote.log` сделаны.
    Promoted {
        /// Счёт по карточкам на момент закрепления.
        tally: studio_core::lab::Tally,
        /// Путь файла кандидата (`labs\\prompts\\<имя>.vN.md`).
        candidate: PathBuf,
        /// Куда записан кандидат (цель по `TargetPath`).
        target: PathBuf,
        /// SHA-256 кандидата после закрепления.
        sha256: String,
    },
    /// Закрепление не выполнено (цель не тронута) — причина текстом C#.
    Refused {
        /// Счёт по карточкам.
        tally: studio_core::lab::Tally,
        /// Причина отказа.
        reason: LabRefusal,
    },
}

/// Причина отказа `Lab.Promote` — строки печатает CLI дословно (Lab.cs:195/204/215).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabRefusal {
    /// Кандидат не выигрывает (`B <= A` или `B == 0`, Lab.cs:193–197).
    NotWinning,
    /// Карточки из разных проектов — в чью копию писать неясно (Lab.cs:202–206).
    MultiProject(Vec<String>),
    /// Кандидат изменился после вердикта: SHA в карточках не текущий (Lab.cs:213–217).
    Changed {
        /// SHA-256 из первой карточки (Rated[0] в C#).
        was: String,
        /// Текущий SHA-256 кандидата.
        now: String,
    },
}

/// Кэш плана Keep: (момент, `ai_root`, план по ключам путей).
type KeepPlanCacheEntry = (
    std::time::Instant,
    String,
    std::collections::HashMap<String, KeepPlanItem>,
);

// ─────────────────────────────── Фасад ───────────────────────────────

/// Колбэк proc-kill свободной (инъекция cli в демоне, образец — health-снимок):
/// закрывает процессы ролей ComfyUI/Озвучка, возвращает подписи закрытых для сводки.
pub type ProcKillCallback = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Сводка `free_pc` (задача 7.5): что реально остановлено/освобождено/закрыто.
/// Пустые поля — честно «нечего»: движок на мёртвом порту в `freed` не попадает.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FreePcSummary {
    /// id остановленной идущей задачи (None — никто не шёл).
    pub stopped: Option<String>,
    /// Выгруженные движки: «comfy» | «llm» (только живые на момент пробы).
    pub freed: Vec<String>,
    /// Подписи закрытых процессов ролей ComfyUI/Озвучка (из proc-kill колбэка cli).
    pub killed: Vec<String>,
}

/// Выгрузка моделей живых движков для [`ReadFacade::free_pc`]: Comfy
/// [`studio_media::ComfyClient::free`] + LLM [`studio_media::LlmClient::unload`]
/// (порядок C# `FreeAll`, Program.cs:1208–1212). Живость — `alive`-проба адаптера:
/// на мёртвом порту пробы нет — no-op и без записи в сводку (тесты на `:9`).
/// Синхронный фасад зовёт асинхронные адаптеры на выделенном потоке со своим
/// runtime: HTTP-обработчик — std-поток, вложенный runtime там нельзя, а поток
/// изолирует и случай вызова уже из runtime (паника `block_on` невозможна).
fn free_loaded_engines(settings: &Settings) -> Vec<String> {
    let settings = settings.clone();
    let joined = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .ok()?;
        Some(runtime.block_on(async move {
            let mut freed = Vec::new();
            let cfg = studio_media::MediaConfig::from_settings(&settings);
            let token = tokio_util::sync::CancellationToken::new();
            if let Ok(comfy) = studio_media::ComfyClient::new(&settings, cfg.clone()) {
                if comfy.alive(&token).await {
                    comfy.free().await;
                    freed.push("comfy".to_owned());
                }
            }
            if let Ok(llm) = studio_media::LlmClient::new(&settings, cfg) {
                if llm.alive(&token).await {
                    llm.unload().await;
                    freed.push("llm".to_owned());
                }
            }
            freed
        }))
    })
    .join();
    joined.ok().flatten().unwrap_or_default()
}

/// In-process read-фасад студии (задача 6.0b, slice фазы 7.1): снимок очереди, рецепты,
/// настройки, проекты + постановка через [`build_job`].
///
/// Очередь — экземпляр владельца
/// ([`JobQueue`] в [`Arc`]): фасад работает с ней ТОЛЬКО через её API (прямых чтений/записей
/// queue.json нет — класс known-bugs «CLI interim Load+Add» не повторяется).
pub struct ReadFacade {
    /// Настройки под замком (6.4b): правка двух полей из окна — валидация
    /// ядра → атомарная запись на диск → только потом замена в памяти.
    settings: std::sync::Mutex<Settings>,
    recipes: Vec<Recipe>,
    broken_recipes: Vec<BrokenEntry>,
    /// Замок реестра проектов (CRUD из окна: мутации ядра + запись на диск).
    registry: std::sync::Mutex<projects::ProjectRegistry>,
    queue: Arc<JobQueue>,
    storage_issue: Option<String>,
    /// Список идей «Хочу» (`AppDir\wishlist.json`): CRUD владельца, замок — один на фасад.
    wishlist: std::sync::Mutex<Wishlist>,
    /// Снимок health (инъекция из cli поверх `studio-proc`; api proc не зовёт —
    /// decisions 08.12). None — источник ещё не наполнил (UI: честный `NoData`).
    health: std::sync::Mutex<Option<crate::health::HealthSnapshot>>,
    /// Токен идущего прогона воркера + id его задачи (`free_pc`, задача 7.5):
    /// воркер регистрирует при старте шага, фасад отменяет по [`Self::stop_now`]
    /// (воркер живёт в потоке цикла демона — прямой ссылки у фасада на него нет).
    run_stop: std::sync::Mutex<Option<(String, tokio_util::sync::CancellationToken)>>,
    /// Инъекция proc-kill из cli (образец — снимок health выше): закрыть процессы
    /// ролей ComfyUI/Озвучка в [`Self::free_pc`] может только слой с studio-proc.
    /// None — демон собран без cli (тесты/UI): сводка killed пуста, не паника.
    proc_kill: std::sync::Mutex<Option<ProcKillCallback>>,
    /// Охрана вызовов HTTP-канала (7.9): один Guard на фасад — watchdog/аудит HTTP
    /// и счётчик сбоев аудита видны health-снимку. Мосты MCP/ACP — отдельные процессы
    /// со своими Guard (счётчики не суммируются — ограничение зафиксировано).
    guard: Arc<crate::guard::Guard>,
    /// Один замок «прочитать → поменять → записать» карточек сравнений
    /// (Reviews.cs:151–156 `Gate`).
    review_gate: std::sync::Mutex<()>,
    /// Замок словаря озвучки (Dict.cs:16 `Gate`) и голосов: чтение/запись
    /// файлов под одним замком фасада.
    dict_gate: std::sync::Mutex<()>,
    /// Замок уборки Keep (Keep.cs:23 `Gate`): Set ждёт конца автоуборки.
    keep_gate: std::sync::Mutex<()>,
    /// Замок состояния диалога-интервью (`data\interview.json`): чтение и
    /// запись под одним замком фасада (образец `keep_gate`; состояние живёт в
    /// файлах — правило state-owner).
    interview_gate: std::sync::Mutex<()>,
    /// Кэш плана Keep на 10 с (Keep.cs:160–172): (момент, `ai_root`, план).
    keep_plan_cache: std::sync::Mutex<Option<KeepPlanCacheEntry>>,
    /// Кэш Eta.PerVariant на 1 минуту: (момент, рецепт → медиана секунд на вариант).
    eta_cache:
        std::sync::Mutex<Option<(std::time::Instant, std::collections::HashMap<String, f64>)>>,
    /// Живой прогресс воркера (C# `Live`): снапшот читает его для running-строки.
    live_progress: Arc<std::sync::Mutex<crate::worker::LiveProgress>>,
    /// Системный флаг анимаций Windows, считанный при старте (pixel-motion reduced-motion).
    animations_enabled: bool,
    /// Итог последней автоуборки этого процесса (`LastClean`).
    last_clean: std::sync::Mutex<Option<Value>>,
}

/// Обход плагинов (`Plugins.Append`, Recipes.cs:135–157).
///
/// `app\plugins\<id>\plugin.json`
/// в порядке папок (`OrdinalIgnoreCase`), валидация манифеста ядром, `plugin_dir`
/// выставляется, проблемы — [`plugin_check`]. Битые плагины — в `broken`
/// (id → причина дословно), старт не роняют. `gpu_total_gb = 0` — GPU неизвестен
/// (`MinVram` не обвиняет, как C# при молчащем `nvidia-smi`).
pub fn append_plugins(
    settings: &Settings,
    recipes: &mut Vec<studio_core::Recipe>,
    broken: &mut Vec<BrokenEntry>,
) {
    let root = settings.data_dir().join("plugins");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort_by_key(|p| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().to_lowercase())
    });
    let info_keys = object_info_keys(settings);
    for dir in dirs {
        let id = dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let file = dir.join("plugin.json");
        if !file.exists() {
            broken.push(BrokenEntry {
                what: id,
                why: "нет plugin.json — манифест плагина потерялся".to_owned(),
            });
            continue;
        }
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(err) => {
                broken.push(BrokenEntry {
                    what: id,
                    why: err.to_string(),
                });
                continue;
            }
        };
        let keys: Vec<String> = recipes.iter().map(|r| r.key.clone()).collect();
        match studio_core::plugins::validate_plugin_manifest(&id, &text, &keys) {
            Ok(mut recipe) => {
                recipe.plugin_dir = Some(dir.to_string_lossy().into_owned());
                recipe.problems = plugin_check(settings, &recipe, 0.0, info_keys.as_ref());
                recipes.push(recipe);
            }
            Err(err) => broken.push(BrokenEntry {
                what: id,
                why: err.to_string(),
            }),
        }
    }
}

/// Проверка плагина (Recipes.cs:160–209 `Plugins.Check`).
///
/// Файлы графов/промптов,
/// ноды `ComfyUI` по снимку `object_info` + `class_type` графов, `MinVram` (только при
/// известном total GPU), модели из `Uses` (размер > 0) и лицензии (правило 3).
/// `object_info` передаётся готовым набором ключей (None — снимка нет).
#[must_use]
pub fn plugin_check<S: std::hash::BuildHasher>(
    settings: &Settings,
    recipe: &studio_core::Recipe,
    gpu_total_gb: f64,
    object_info_keys: Option<&std::collections::HashSet<String, S>>,
) -> Vec<String> {
    let mut problems = Vec::new();
    let exists = |p: &Path| p.exists();
    for (what, path) in [
        ("граф", &recipe.workflow),
        ("граф с картинкой", &recipe.workflow_with_image),
        ("3D-граф", &recipe.image_workflow),
        ("скрипт", &recipe.post_script),
    ] {
        if let Some(path) = path {
            let full = resolve_recipe_path(path, &recipe_base(recipe, settings));
            if !exists(&full) {
                problems.push(format!("нет файла {what}: {path}"));
            }
        }
    }
    for (what, path) in [
        ("промпт", &recipe.prompt),
        ("промпт с картинкой", &recipe.prompt_with_image),
    ] {
        if let Some(path) = path {
            let full = if Path::new(path).is_absolute() {
                PathBuf::from(path)
            } else if recipe.plugin_dir.is_some() {
                resolve_recipe_path(path, &recipe_base(recipe, settings))
            } else {
                settings
                    .data_dir()
                    .join("prompts")
                    .join(Path::new(path).file_name().unwrap_or_default())
            };
            if !exists(&full) {
                problems.push(format!("нет файла {what}: {path}"));
            }
        }
    }
    let is_comfy = recipe.engine == studio_core::Engine::Comfy;
    let known = if is_comfy { object_info_keys } else { None };
    if is_comfy && !recipe.requires.comfy_nodes.is_empty() {
        match known {
            None => {
                let info_file = settings.log_dir().join("object_info.json");
                problems.push(if info_file.exists() {
                    "data\\\\logs\\object_info.json не читается — ноды не проверить".to_owned()
                } else {
                    "нет data\\\\logs\\object_info.json — ноды не проверить (запусти ComfyUI через ais)".to_owned()
                });
            }
            Some(known) => {
                for node in &recipe.requires.comfy_nodes {
                    if !known.contains(node) {
                        problems.push(format!("ноды нет в ComfyUI: {node}"));
                    }
                }
            }
        }
    }
    if let Some(known) = known {
        for (what, path) in [
            ("граф", &recipe.workflow),
            ("граф с картинкой", &recipe.workflow_with_image),
            ("3D-граф", &recipe.image_workflow),
        ] {
            let Some(path) = path else { continue };
            let full = resolve_recipe_path(path, &recipe_base(recipe, settings));
            if !exists(&full) {
                continue;
            }
            let file_name = full
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            for class_type in class_types(&full) {
                if !known.contains(&class_type) {
                    problems.push(format!(
                        "нода «{class_type}» из {what} ({file_name}) не найдена в ComfyUI — обнови object_info, перезапустив ComfyUI"
                    ));
                }
            }
        }
    }
    if is_comfy
        && recipe.requires.min_vram_gb > 0.0
        && gpu_total_gb > 0.0
        && gpu_total_gb < recipe.requires.min_vram_gb
    {
        problems.push(format!(
            "видеопамяти не хватает: нужно {} ГБ, есть {} ГБ",
            gb_one_decimal(recipe.requires.min_vram_gb),
            gb_one_decimal(gpu_total_gb)
        ));
    }
    problems.extend(plugin_component_problems(settings, recipe));
    problems
}

/// Число ГБ одной десятичной цифрой с обрезкой хвостового ".0" (C# формат {0.#}, Recipes.cs:199).
fn gb_one_decimal(value: f64) -> String {
    let text = format!("{value:.1}");
    match text.strip_suffix(".0") {
        Some(stripped) => stripped.to_owned(),
        None => text,
    }
}

/// Проблемы компонентов из `Uses` (Recipes.cs:202–208): нет модели на диске
/// или лицензия вне белого списка правила 3.
fn plugin_component_problems(settings: &Settings, recipe: &studio_core::Recipe) -> Vec<String> {
    let mut problems = Vec::new();
    for component in &recipe.uses {
        if let Some(file) = &component.file {
            if !file.is_empty() && component_size_mb(settings, file) <= 0 {
                problems.push(format!("нет модели: {file}"));
            }
        }
        if !studio_core::license_ok(&component.license) {
            problems.push(format!(
                "лицензии нет в списке разрешённых (правило 3, docs/MODELS/LICENSES.md): «{}»",
                component.license
            ));
        }
    }
    problems
}

/// База относительных путей рецепта: папка плагина или `app\` (Recipes.cs:117 `Resolve`).
fn recipe_base(recipe: &studio_core::Recipe, settings: &Settings) -> PathBuf {
    match &recipe.plugin_dir {
        Some(dir) => PathBuf::from(dir),
        None => settings.data_dir(),
    }
}

/// Все `class_type` из графа в API-формате (Recipes.cs:230–242): пустой список,
/// если граф не читается. Дубли — как C# (без повторов).
fn class_types(wf_path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(wf_path) else {
        return Vec::new();
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text)
    else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for node in map.values() {
        if let Some(class_type) = node.get("class_type").and_then(serde_json::Value::as_str) {
            if !class_type.is_empty() && !out.iter().any(|c| c == class_type) {
                out.push(class_type.to_owned());
            }
        }
    }
    out
}

/// Размер файла/папки модели, МБ (Recipes.cs:318–324 `SizeMb` без 30-с кэша:
/// проверка идёт на старте, не в цикле панели). `<= 0` — файла нет.
fn component_size_mb(settings: &Settings, file: &str) -> i64 {
    let path = if Path::new(file).is_absolute() {
        PathBuf::from(file)
    } else {
        settings.comfy_root().join("models").join(file)
    };
    let meta = std::fs::metadata(&path).ok();
    match meta {
        Some(meta) if meta.is_file() => i64::try_from(meta.len() / (1024 * 1024)).unwrap_or(0),
        Some(meta) if meta.is_dir() => {
            fn dir_bytes(dir: &Path) -> u64 {
                let mut total = 0u64;
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            total += dir_bytes(&path);
                        } else if let Ok(meta) = std::fs::metadata(&path) {
                            total += meta.len();
                        }
                    }
                }
                total
            }
            i64::try_from(dir_bytes(&path) / (1024 * 1024)).unwrap_or(0)
        }
        _ => -1,
    }
}

/// Ключи снимка `object_info` из `logs\object_info.json` (Recipes.cs:215–227).
///
/// None — файла нет или не читается; кэш по mtime+len делает вызывающая сторона
/// при необходимости (проверка на старте — один раз).
#[must_use]
pub fn object_info_keys(settings: &Settings) -> Option<std::collections::HashSet<String>> {
    let file = settings.log_dir().join("object_info.json");
    let text = std::fs::read_to_string(&file).ok()?;
    let serde_json::Value::Object(map) = serde_json::from_str::<serde_json::Value>(&text).ok()?
    else {
        return None;
    };
    Some(map.keys().cloned().collect())
}

/// Чистка одного документа карточки (Reviews.cs:415–435 `Prune`): пары/элементы
/// с удалёнными файлами вычищаются, викторина и ranking — вместе с ними.
/// Возвращает true, если документ изменился.
fn prune_review_doc(doc: &mut Value, gone: &[PathBuf]) -> bool {
    let dead = |path: Option<&str>| -> bool {
        path.is_some_and(|p| !p.is_empty() && gone.contains(&studio_core::sandbox::full_path(p)))
    };
    let mut changed = false;
    let mut removed_ids: Vec<String> = Vec::new();
    if let Some(pairs) = doc.get_mut("pairs").and_then(Value::as_array_mut) {
        let before = pairs.len();
        pairs.retain(|pair| {
            !(dead(
                pair.get("a")
                    .and_then(|s| s.get("path"))
                    .and_then(Value::as_str),
            ) || dead(
                pair.get("b")
                    .and_then(|s| s.get("path"))
                    .and_then(Value::as_str),
            ))
        });
        changed |= pairs.len() != before;
    }
    if let Some(items) = doc.get_mut("items").and_then(Value::as_array_mut) {
        let mut kept = Vec::new();
        for item in items.drain(..) {
            let is_dead = ["path", "poster", "link", "file"]
                .iter()
                .any(|k| dead(item.get(k).and_then(Value::as_str)));
            if is_dead {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    if !id.is_empty() {
                        removed_ids.push(id.to_owned());
                    }
                }
                changed = true;
            } else {
                kept.push(item);
            }
        }
        *items = kept;
    }
    if !removed_ids.is_empty() {
        if let Some(matches) = doc.get_mut("matches").and_then(Value::as_array_mut) {
            matches.retain(|m| {
                !(removed_ids
                    .iter()
                    .any(|id| m.get("a").and_then(Value::as_str) == Some(id.as_str()))
                    || removed_ids
                        .iter()
                        .any(|id| m.get("b").and_then(Value::as_str) == Some(id.as_str())))
            });
        }
        let ranking = studio_core::reviews::ranking(doc);
        doc["ranking"] = ranking;
    }
    changed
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
        let recipes_path = settings.data_dir().join("recipes.json");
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
        let projects_path = settings.data_dir().join("projects.json");
        let text = std::fs::read_to_string(&projects_path).ok();
        let registry = match load_registry(text.as_deref(), &projects::seed(&settings)) {
            RegistryLoad::FromFile(reg) | RegistryLoad::Seed(reg) => reg,
        };
        let mut recipes = recipes;
        let mut broken = broken;
        append_plugins(&settings, &mut recipes, &mut broken);
        crate::custom_photo::append_active(&settings, &mut recipes, &mut broken);
        let wishlist = Wishlist::open(settings.data_dir().join("wishlist.json"));
        Self::assemble(settings, queue, recipes, broken, registry, wishlist)
    }

    fn assemble(
        settings: Settings,
        queue: Arc<JobQueue>,
        recipes: Vec<Recipe>,
        broken: Vec<BrokenEntry>,
        registry: projects::ProjectRegistry,
        wishlist: Wishlist,
    ) -> Self {
        let guard = Arc::new(crate::guard::Guard::new(&settings));
        Self {
            settings: std::sync::Mutex::new(settings),
            recipes,
            broken_recipes: broken,
            registry: std::sync::Mutex::new(registry),
            queue,
            storage_issue: None,
            wishlist: std::sync::Mutex::new(wishlist),
            health: std::sync::Mutex::new(None),
            run_stop: std::sync::Mutex::new(None),
            proc_kill: std::sync::Mutex::new(None),
            guard,
            review_gate: std::sync::Mutex::new(()),
            dict_gate: std::sync::Mutex::new(()),
            keep_gate: std::sync::Mutex::new(()),
            interview_gate: std::sync::Mutex::new(()),
            keep_plan_cache: std::sync::Mutex::new(None),
            eta_cache: std::sync::Mutex::new(None),
            live_progress: Arc::new(std::sync::Mutex::new(crate::worker::LiveProgress::default())),
            animations_enabled: animations_enabled_system(),
            last_clean: std::sync::Mutex::new(None),
        }
    }

    /// Замок реестра проектов (порядок: настройки → реестр, везде одинаково).
    fn registry_lock(&self) -> std::sync::MutexGuard<'_, projects::ProjectRegistry> {
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Замок настроек: отравленный замок не роняет окно (образец — wishlist).
    fn settings_lock(&self) -> std::sync::MutexGuard<'_, Settings> {
        self.settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Очередь владельца (цикл воркера демона; тот же экземпляр, что у HTTP).
    #[must_use]
    pub fn queue_arc(&self) -> Arc<JobQueue> {
        Arc::clone(&self.queue)
    }

    /// При отключённых анимациях индикатор сохраняет точную долю без шлейфа.
    /// Настройка считывается при создании фасада.
    #[must_use]
    pub const fn animations_enabled(&self) -> bool {
        self.animations_enabled
    }

    /// Есть ли идущая задача — дешёвый признак для тика окна (без сборки
    /// полного [`Self::queue_snapshot`]).
    #[must_use]
    pub fn any_running(&self) -> bool {
        self.queue.running()
    }

    /// Общий живой прогресс с воркером демона (C# `Live`): цикл шага пишет,
    /// снапшот очереди читает для running-строки.
    #[must_use]
    pub fn live_progress_arc(&self) -> Arc<std::sync::Mutex<crate::worker::LiveProgress>> {
        Arc::clone(&self.live_progress)
    }

    /// Настройки фасада (конфиг — единый источник чисел студии). Копия:
    /// снимок под замком (6.4b — поля правит окно; вызывающие не держат замок).
    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings_lock().clone()
    }

    /// Хвост инцидентов watchdog из `<AiRoot>/logs/incidents.jsonl` (путь —
    /// `AiRoot` из настроек фасада через [`crate::guard::logs_dir`]; файла нет
    /// → пусто, битые строки пропускаются). Единый ридер снимка health —
    /// второго канала для UI/HTTP нет.
    #[must_use]
    pub fn incidents_health(&self) -> crate::health::IncidentsHealth {
        let ai_root = self.settings_lock().ai_root.clone();
        crate::health::read_incidents(&ai_root)
    }

    /// Положить свежий снимок health (его собирает cli поверх `studio-proc`;
    /// api proc не зовёт). Вызывается refresher-потоком демона/окна.
    /// `incidents` снимка фасад перезаполняет из СВОИХ настроек тем же
    /// ридером ([`Self::incidents_health`]): путь журнала — только
    /// `<AiRoot>/logs/incidents.jsonl` фасада, снимок — единственный канал.
    /// Охрана вызовов фасада (HTTP-канал демона): роутер клонирует этот Arc.
    #[must_use]
    pub fn guard(&self) -> Arc<crate::guard::Guard> {
        Arc::clone(&self.guard)
    }

    /// Сколько записей аудита не удалось записать (best-effort сбои видны в health).
    #[must_use]
    pub fn audit_write_failures(&self) -> u64 {
        self.guard.audit_failures()
    }

    pub fn set_health_snapshot(&self, mut snapshot: crate::health::HealthSnapshot) {
        snapshot.incidents = self.incidents_health();
        snapshot.audit_write_failures = self.guard.audit_failures();
        let mut guard = self
            .health
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(snapshot);
    }

    /// Текущий снимок health (None — источник ещё не наполнил: честный `NoData`).
    #[must_use]
    pub fn health_snapshot(&self) -> Option<crate::health::HealthSnapshot> {
        self.health
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Индикаторы «Что работает» по снимку + порогам конфига (Health.cs).
    /// Нет снимка — пустой список (UI показывает `NoData`, не выдумывает).
    #[must_use]
    pub fn health_indicators(&self) -> Vec<crate::health::HealthIndicator> {
        let Some(snapshot) = self.health_snapshot() else {
            return Vec::new();
        };
        // Снимок настроек ДО queue_snapshot: его путь (row_for → eta_per_variant)
        // сам берёт settings_lock — удерживаемый здесь guard дал бы самодедлок
        // на холодном ETA-кэше (Mutex не реентерабелен).
        let settings = self.settings();
        let running = self.queue_snapshot().running;
        crate::health::indicators(&snapshot, &settings, running)
    }

    /// Зарегистрировать токен идущего прогона (воркер, старт шага): [`Self::stop_now`]
    /// отменит именно его. Один прогон за раз — повторная регистрация затирает слот.
    pub fn register_run_stop(&self, item_id: &str, token: tokio_util::sync::CancellationToken) {
        let mut slot = self
            .run_stop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *slot = Some((item_id.to_owned(), token));
    }

    /// Снять регистрацию прогона (воркер, финиш шага — успех или ошибка).
    pub fn clear_run_stop(&self) {
        let mut slot = self
            .run_stop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *slot = None;
    }

    /// Отменить токен идущего прогона (C# `Live.Cancel`, Dashboard.cs:393).
    /// `Some(id)` — отменена задача id; `None` — прогона нет (сводка `free_pc` честно
    /// пуста по останову). Не запуск и не пауза очереди — только прерывание движка.
    #[must_use]
    pub fn stop_now(&self) -> Option<String> {
        let slot = self
            .run_stop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match slot.as_ref() {
            Some((id, token)) => {
                token.cancel();
                Some(id.clone())
            }
            None => None,
        }
    }

    /// Положить proc-kill колбэк (его задаёт cli в демоне поверх studio-proc —
    /// api proc не зовёт, decisions 08.12; образец — [`Self::set_health_snapshot`]).
    /// Колбэк закрывает ТОЛЬКО процессы ролей ComfyUI/Озвучка (C# `FreeAll`) и
    /// возвращает человеческие подписи закрытых («`ComfyUI` (PID …)») для сводки.
    pub fn set_proc_kill(&self, callback: ProcKillCallback) {
        let mut slot = self
            .proc_kill
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *slot = Some(callback);
    }

    /// Освободить ПК (C# `FreeAll` + `Live.Cancel`, Mcp.cs:295–297 → Dashboard.cs:393):
    /// остановить идущий прогон → выгрузить модели живых движков (Comfy free +
    /// LLM unload; мёртвый порт — no-op и в сводку не попадает) → proc-kill колбэк
    /// cli (роли ComfyUI/Озвучка). Ошибок не возвращает: C# глушит сбои выгрузки
    /// (`UnloadAsync`/`FreeAsync` catch), а сводка честно показывает, что сделано.
    #[must_use]
    pub fn free_pc(&self) -> FreePcSummary {
        let stopped = self.stop_now();
        let freed = free_loaded_engines(&self.settings());
        let killed = {
            let slot = self
                .proc_kill
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            slot.as_ref().map_or_else(Vec::new, |callback| callback())
        };
        FreePcSummary {
            stopped,
            freed,
            killed,
        }
    }

    /// Правка настроек из окна (6.4b): только два поля — `default_count` и
    /// `rewrite_mode`. Порядок: валидация ядра → атомарная запись на диск →
    /// замена в памяти. Отказ валидации/диска — [`ApiError::Settings`] дословно,
    /// ни память, ни диск не меняются.
    fn apply_settings_edit(&self, mutate: impl FnOnce(&mut Settings)) -> Result<(), ApiError> {
        let mut guard = self.settings_lock();
        // ROOT (26.12.2026, docs/decisions.md): непривязанный профиль — записей нет:
        // дефолтный settings.json пре-коммитил бы AiRoot без выбора папки (поток
        // выбора — раунд 2); до привязки правка из окна отклоняется.
        if !guard.is_bound() {
            let path = guard.file_path().map_or_else(
                || "settings.json".to_owned(),
                |p| p.to_string_lossy().into_owned(),
            );
            return Err(ApiError::Settings(SettingsError::Unbound { path }));
        }
        let mut candidate = guard.clone();
        mutate(&mut candidate);
        candidate.validate_editable()?;
        candidate.save()?;
        *guard = candidate;
        Ok(())
    }

    /// «Вариантов по умолчанию» из окна настроек (6.4b, диапазон ядра).
    ///
    /// # Errors
    ///
    /// [`ApiError::Settings`] — значение вне диапазона или диск недоступен.
    pub fn update_default_count(&self, value: i32) -> Result<(), ApiError> {
        self.apply_settings_edit(|settings| settings.default_count = value)
    }

    /// «Режим переписчика» из окна настроек (6.4b, множество ядра).
    ///
    /// # Errors
    ///
    /// [`ApiError::Settings`] — режим не из допустимых или диск недоступен.
    pub fn update_rewrite_mode(&self, value: &str) -> Result<(), ApiError> {
        self.apply_settings_edit(|settings| value.clone_into(&mut settings.rewrite_mode))
    }

    /// Акт привязки хранилища из экрана выбора папки (ROOT R2.3, 26.12.2026):
    /// мутация настроек ПОД ЗАМКОМ фасада — [`Settings::bind_root`] (валидация
    /// выбранного корня → `ai_root` + `bound` → явный save settings.json; при
    /// ошибке ядро откатывает состояние в памяти — всё-или-ничего, R2.1).
    ///
    /// Чем это отличается от [`Self::apply_settings_edit`]: тот гейтнут
    /// непривязку (правка полей до выбора папки отклоняется), а привязка —
    /// ровно тот акт, который непривязанному профилю РАЗРЕШЁН (создание
    /// settings.json — акт привязки, R2.1).
    ///
    /// Меняет только настройки экрана выбора. Для перехода к очереди, рецептам
    /// и списку идей используйте [`Self::connect_storage`].
    ///
    /// # Errors
    ///
    /// [`ApiError::Settings`] — корень отклонён ([`SettingsError::BindRoot`]:
    /// не абсолютный / занят файлом / read-only / недоступен) или settings.json
    /// записать не удалось ([`SettingsError::Write`]/`Locked`/`Serialize`/
    /// `NoFilePath`): состояние не изменилось, повтор возможен. Текст — дословно.
    pub fn bind_storage_root(&self, root: &Path) -> Result<(), ApiError> {
        self.require_storage_gate(root)?;
        let mut guard = self.settings_lock();
        guard.bind_root(root)?;
        Ok(())
    }

    /// После выбора заново привязывает очередь, рецепты и список идей к одному корню.
    /// Пустой каталог остаётся пустым до явного действия. Воркер здесь не запускается.
    ///
    /// # Errors
    /// Возвращает ошибку привязки без смены активной папки.
    pub fn connect_storage(&self, root: &Path) -> Result<Arc<Self>, ApiError> {
        self.connect_storage_checked(root, |_| Ok(()))
    }

    /// Проверяет ресурсы нового фасада до записи профиля. Замыкание использует
    /// только новый фасад, старые настройки заблокированы до конца операции.
    ///
    /// # Errors
    /// При отказе проверки или записи предыдущая привязка сохраняется.
    pub fn connect_storage_checked(
        &self,
        root: &Path,
        check: impl FnOnce(&Arc<Self>) -> Result<(), SettingsError>,
    ) -> Result<Arc<Self>, ApiError> {
        self.require_storage_gate(root)?;
        let mut current = self.settings_lock();
        let candidate = current.prepare_root(root)?;
        let queue = Arc::new(JobQueue::default_with_file(candidate.queue_file()));
        let active = Arc::new(Self::open(candidate.clone(), Arc::clone(&queue)));
        queue.load_snapshot(&|payload| active.restore(payload))?;
        check(&active)?;
        candidate.save()?;
        *current = candidate;
        Ok(active)
    }

    fn require_storage_gate(&self, root: &Path) -> Result<(), ApiError> {
        if !self.queue.file().as_os_str().is_empty() {
            return Err(SettingsError::BindRoot {
                path: root.display().to_string(),
                reason: "Очередь уже подключена к текущему хранилищу".into(),
                hint: "Перезапустите AIS перед сменой папки".into(),
            }
            .into());
        }
        Ok(())
    }

    /// Экран переподключения сохраняется до пересборки всей сессии.
    #[must_use]
    pub fn storage_status(&self) -> studio_core::settings::StorageStatus {
        use studio_core::settings::StorageStatus;
        let status = self.settings().storage_status();
        if let Some(reason) = &self.storage_issue
            && matches!(status, StorageStatus::Available)
        {
            return StorageStatus::Unavailable {
                reason: reason.clone(),
                hint: "Проверьте доступ и подтвердите подключение папки".into(),
            };
        }
        status
    }

    /// Создание папок раскладки ([`studio_core::settings::suggest_layout`]:
    /// `AIS\modules`, `AIS\models`, `AIS\workflows`, `AIS\cache`) под привязанным
    /// корнем — ЯВНОЕ подтверждение владельца в экране выбора папки (ROOT R2.3).
    ///
    /// Предложение раскладки — чистый лист без I/O (`suggest_layout`); этот метод
    /// — единственная запись, и только по клику. Создаются ТОЛЬКО четыре папки:
    /// чужие файлы в корне не трогаются (контракт ROOT: «сохранность чужих
    /// файлов»); существующие папки не перезаписываются (`create_dir_all`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Settings(SettingsError::Unbound)`] — привязки нет (создавать
    /// нечего; дефолтный `AiRoot` без выбора папки — запись мимо выбора).
    /// [`ApiError::Settings(SettingsError::MkDir)`] — папку создать не удалось
    /// (причина дословно).
    pub fn create_layout_dirs(&self) -> Result<(), ApiError> {
        let settings = self.settings();
        if !settings.is_bound() {
            let path = settings.file_path().map_or_else(
                || "settings.json".to_owned(),
                |p| p.to_string_lossy().into_owned(),
            );
            return Err(ApiError::Settings(SettingsError::Unbound { path }));
        }
        let root = std::path::Path::new(&settings.ai_root);
        for entry in studio_core::settings::suggest_layout(root) {
            std::fs::create_dir_all(&entry.absolute).map_err(|e| {
                ApiError::Settings(SettingsError::MkDir {
                    path: entry.absolute.to_string_lossy().into_owned(),
                    reason: e.to_string(),
                })
            })?;
        }
        Ok(())
    }

    /// Битые записи recipes.json с причинами (пропущены при загрузке; старт не упал —
    /// паритет C# Recipes.cs:74–75). Пусто, если всё разобрано.
    #[must_use]
    pub fn broken_recipes(&self) -> &[BrokenEntry] {
        &self.broken_recipes
    }

    // ── «Хочу» (список идей владельца) ──

    /// Замок списка: отравленный замок не роняет окно — данные остаются доступны.
    fn wishlist_lock(&self) -> std::sync::MutexGuard<'_, Wishlist> {
        self.wishlist
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Идеи списка «Хочу» (копия: UI не держит замок).
    #[must_use]
    pub fn wishlist_items(&self) -> Vec<WishItem> {
        self.wishlist_lock().items().to_vec()
    }

    /// Причина, почему список начат пустым (битый файл) — дословно.
    #[must_use]
    pub fn wishlist_warning(&self) -> Option<String> {
        self.wishlist_lock().warning().map(str::to_string)
    }

    /// Добавить идею в «Хочу».
    ///
    /// # Errors
    ///
    /// [`WishError`] — пустой текст или файл не записался.
    pub fn wish_add(&self, text: &str) -> Result<WishItem, WishError> {
        self.wishlist_lock().add(text)
    }

    /// Удалить идею из «Хочу».
    ///
    /// # Errors
    ///
    /// [`WishError`] — идеи нет или файл не записался.
    pub fn wish_remove(&self, id: &str) -> Result<(), WishError> {
        self.wishlist_lock().remove(id)
    }

    /// Переключить «сделано» у идеи.
    ///
    /// # Errors
    ///
    /// [`WishError`] — идеи нет или файл не записался.
    pub fn wish_toggle(&self, id: &str) -> Result<bool, WishError> {
        self.wishlist_lock().toggle(id)
    }

    // ── Чтение ──

    /// Снимок очереди (Queue.cs:162–164): элементы, статусы, позиция, ETA, VRAM — под
    /// строки `QueueReadout` (`<design_system>`:211). Только чтение: ▶ не трогает.
    #[must_use]
    /// Секунд на вариант рецепта — медиана последних запусков из runs
    /// (`Eta.PerVariant`, Queue.cs:357–381), кэш 1 минута. Нет истории — `None`.
    #[allow(clippy::cast_precision_loss)] // Секунды запусков малы: потеря точности на порядках не видна.
    fn eta_per_variant(&self, recipe: &str) -> Option<f64> {
        {
            let cache = self
                .eta_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some((at, map)) = cache.as_ref() {
                if at.elapsed() < std::time::Duration::from_secs(60) {
                    return map.get(recipe).copied();
                }
            }
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.settings_lock().runs_dir())
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.path())
                    .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by(|a, b| b.cmp(a));
        let mut by_recipe: std::collections::HashMap<String, Vec<f64>> =
            std::collections::HashMap::new();
        for file in files.iter().take(200) {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let sec = doc.get("seconds").and_then(Value::as_i64).unwrap_or(0);
            if sec <= 0 {
                continue;
            }
            let key = doc
                .get("recipe")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let variants = doc
                .get("files")
                .and_then(Value::as_array)
                .map_or(1, Vec::len)
                .max(1);
            let per_variant = if key == "voice" {
                sec as f64
            } else {
                sec as f64 / variants as f64
            };
            by_recipe.entry(key).or_default().push(per_variant);
        }
        let mut map: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
        for (key, mut values) in by_recipe {
            values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(median) = values.get(values.len() / 2) {
                map.insert(key, *median);
            }
        }
        let result = map.get(recipe).copied();
        *self
            .eta_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((std::time::Instant::now(), map));
        result
    }

    #[allow(clippy::cast_possible_truncation)] // C# (int)waitAhead: усечение как в оригинале.
    #[allow(clippy::too_many_lines)] // Строки + второй проход остатков/стартов (Dashboard.cs:529-587) одной операцией.
    pub fn queue_snapshot(&self) -> QueueSnapshot {
        let (revision, items, running, groups) = self.queue.versioned_snapshot();
        let mut counts = StatusCounts::default();
        let mut rows: Vec<QueueRow> = items
            .iter()
            .enumerate()
            .map(|(idx, it)| {
                let row = self.row_for(idx, it, running, &groups);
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
        // Остатки и старты (Dashboard.cs:563-583,596-615): идущая — leftSec от expected
        // (без Live-процента — ветка total<=12); runnable ждущие накапливают waitAhead.
        let now = unix_now();
        let mut wait_ahead = 0.0_f64;
        let mut left_sec = 0_i64;
        let mut left_sec_running = 0_i64;
        for row in &mut rows {
            match &row.status {
                QueueStatus::Known(KnownQueueStatus::Running) => {
                    let elapsed = row
                        .started
                        .as_deref()
                        .and_then(studio_core::keep::parse_iso_secs)
                        .map_or(0, |started| (now - started).max(0));
                    let film = self
                        .recipes
                        .iter()
                        .find(|r| r.key == row.recipe_key)
                        .is_some_and(|r| r.engine == Engine::Film);
                    let live = self
                        .live_progress
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .clone();
                    let is_live = live.item_id.as_deref() == Some(row.id.as_str());
                    // Общий процент (Dashboard.cs:567-569): переписчик ≈10%, генерация — остальное;
                    // у урока Live.Percent уже общий по весам шагов.
                    let total = if is_live {
                        if film {
                            live.percent
                        } else {
                            match live.stage_index {
                                1 => 3.0,
                                2 => 7.0,
                                3.. => 10.0 + live.percent * 0.9,
                                _ => 0.0,
                            }
                        }
                    } else {
                        0.0
                    };
                    if is_live {
                        row.stage_index = Some(live.stage_index);
                        row.stage = Some(live.stage_text.clone());
                        row.percent = Some((live.percent * 10.0).round() / 10.0);
                        row.total = Some((total * 10.0).round() / 10.0);
                        row.quiet_sec = Some(
                            i64::try_from(live.updated.elapsed().as_secs()).unwrap_or(i64::MAX),
                        );
                    }
                    // leftSec (Dashboard.cs:572-573): у урока доля по весам; total>12 —
                    // темп по elapsed; иначе expected − прошло.
                    let left = if film {
                        row.expected_sec.map(|expected| {
                            (f64::from(i32::try_from(expected).unwrap_or(i32::MAX))
                                * (1.0 - total / 100.0))
                                .max(5.0) as i64
                        })
                    } else if total > 12.0 {
                        Some(
                            (f64::from(i32::try_from(elapsed).unwrap_or(i32::MAX)) / total
                                * (100.0 - total)) as i64,
                        )
                    } else {
                        row.expected_sec.map(|expected| (expected - elapsed).max(5))
                    };
                    row.left_sec = left;
                    let left_value = left.unwrap_or(0);
                    wait_ahead += f64::from(i32::try_from(left_value).unwrap_or(i32::MAX));
                    left_sec += left_value;
                    left_sec_running += left_value;
                }
                QueueStatus::Known(KnownQueueStatus::Waiting | KnownQueueStatus::Paused) => {
                    if row.runnable {
                        row.starts_in_sec = Some(wait_ahead as i64);
                        wait_ahead += f64::from(
                            i32::try_from(row.expected_sec.unwrap_or(60)).unwrap_or(i32::MAX),
                        );
                        left_sec_running += row.expected_sec.unwrap_or(0);
                    }
                    left_sec += row.expected_sec.unwrap_or(0);
                }
                _ => {}
            }
        }
        QueueSnapshot {
            revision,
            running,
            rows,
            counts,
            left_sec,
            left_sec_running,
        }
    }

    /// Строка задачи снимка: `position` — 1-based порядковый номер; ETA/VRAM/заголовок —
    /// из рецепта по ключу (recipes.json); тема/ключ — из job, у error-карточки — из payload.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)] // Шаги/варианты малы; (int) как C#.
    fn row_for(&self, idx: usize, it: &QueueItem, running: bool, groups: &[String]) -> QueueRow {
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
        // runnable/expectedSec (Dashboard.cs:541-545): per-variant по истории,
        // film без истории — FilmDefaultSec; у урока остаток режется готовыми шагами.
        let engine = it.job.as_ref().map(|job| job.recipe.engine);
        let film = engine == Some(Engine::Film);
        let per_variant = self
            .eta_per_variant(&recipe_key)
            .or_else(|| film.then_some(4200.0));
        let variants_count = it.job.as_ref().map_or(1, |job| job.count.max(1));
        let mut expected = per_variant.map(|per| {
            if matches!(engine, Some(Engine::Tts | Engine::Film)) {
                per
            } else {
                per * f64::from(variants_count)
            }
        });
        if film {
            if let Some(current) = expected {
                if !it.steps.is_empty() {
                    let done = it
                        .steps
                        .iter()
                        .filter(|step| step.status == "done" || step.status == "skipped")
                        .count();
                    expected = Some(current * (1.0 - done as f64 / it.steps.len() as f64).max(0.1));
                }
            }
        }
        let runnable = it.status == "waiting"
            && (it.auto
                || running
                || groups
                    .iter()
                    .any(|group| group.eq_ignore_ascii_case(&it.group)));
        QueueRow {
            result_ids: crate::results::result_ids(it),
            request_id: it.request_id.clone(),
            retry_of: it.retry_of.clone(),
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
            runnable,
            expected_sec: expected.map(|value| value as i64),
            starts_in_sec: None,
            left_sec: None,
            stage_index: None,
            stage: None,
            percent: None,
            total: None,
            quiet_sec: None,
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
        let settings = self.settings_lock();
        SettingsView {
            ai_root: settings.ai_root.clone(),
            data_dir: settings.data_dir().to_string_lossy().into_owned(),
            output_root: settings.output_root().to_string_lossy().into_owned(),
            queue_file: settings.queue_file().to_string_lossy().into_owned(),
            comfy_url: settings.comfy_url.clone(),
            ollama_url: settings.ollama_url.clone(),
            daemon_port: settings.daemon_port,
            llm_model: settings.llm_model.clone(),
            rewrite_mode: settings.rewrite_mode.clone(),
            default_count: settings.default_count,
            load_warning: settings.load_warning().map(str::to_string),
        }
    }

    /// Реестр проектов (паритет C# `State`, Projects.cs:61–66 — `GET /api/projects`).
    #[must_use]
    pub fn projects(&self) -> ProjectsView {
        let state = projects::state(&self.registry_lock());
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

    /// Записать реестр проектов на диск (Projects.cs `Write`): `.tmp` → `.bak` → основной.
    /// `path` считает вызывающий ДО `registry_lock`: все вызовы идут под замком
    /// реестра, а `settings_lock` под ним — инверсия объявленного порядка
    /// (настройки → реестр, см. [`Self::registry_lock`]).
    fn projects_save(reg: &projects::ProjectRegistry, path: &Path) -> Result<(), ApiError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| queue_io(parent, e))?;
        }
        let text = serde_json::to_string_pretty(reg).unwrap_or_default();
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| queue_io(&tmp, e))?;
        let bak = path.with_extension("json.bak");
        if path.exists() {
            let _ = std::fs::rename(path, &bak);
        }
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            queue_io(path, e)
        })
    }

    /// Добавить проект (`Projects.Add`, Dashboard.cs:184): `(error, id)` как C# —
    /// ошибка валидации текстом в `error`, успех — новый id.
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — запись projects.json не удалась.
    pub fn project_add(&self, body: &Value) -> Result<(Option<String>, Option<String>), ApiError> {
        let settings = self.settings_lock().clone();
        let parsed: projects::ProjectBody =
            serde_json::from_value(body.clone()).map_err(|e| ApiError::Review(e.to_string()))?;
        let path = settings.data_dir().join("projects.json");
        let mut guard = self.registry_lock();
        match projects::add(&settings, &guard, &parsed) {
            Ok((new_reg, id)) => {
                Self::projects_save(&new_reg, &path)?;
                *guard = new_reg;
                Ok((None, Some(id)))
            }
            Err(err) => Ok((Some(err.to_string()), None)),
        }
    }

    /// Изменить проект (`Projects.Update`, Dashboard.cs:185): ошибка текстом или None.
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — запись projects.json не удалась.
    pub fn project_update(&self, id: &str, body: &Value) -> Result<Option<String>, ApiError> {
        let settings = self.settings_lock().clone();
        let parsed: projects::ProjectBody =
            serde_json::from_value(body.clone()).map_err(|e| ApiError::Review(e.to_string()))?;
        let path = settings.data_dir().join("projects.json");
        let mut guard = self.registry_lock();
        match projects::update(&settings, &guard, id, &parsed) {
            Ok(new_reg) => {
                Self::projects_save(&new_reg, &path)?;
                *guard = new_reg;
                Ok(None)
            }
            Err(err) => Ok(Some(err.to_string())),
        }
    }

    /// Активировать проект (`Projects.Activate`, Dashboard.cs:186).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — запись projects.json не удалась.
    pub fn project_activate(&self, id: &str) -> Result<Option<String>, ApiError> {
        let path = self.settings_lock().data_dir().join("projects.json");
        let mut guard = self.registry_lock();
        match projects::activate(&guard, id) {
            Ok(new_reg) => {
                Self::projects_save(&new_reg, &path)?;
                *guard = new_reg;
                Ok(None)
            }
            Err(err) => Ok(Some(err.to_string())),
        }
    }

    /// Удалить проект (`Projects.Delete`, Dashboard.cs:187–189): занятый очередью — отказ.
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — запись projects.json не удалась.
    pub fn project_delete(&self, id: &str) -> Result<Option<String>, ApiError> {
        let queue = self.queue.clone();
        let in_use = |project_id: &str| {
            queue.snapshot().iter().any(|item| {
                item.job.as_ref().is_some_and(|job| {
                    job.project_id.as_deref() == Some(project_id)
                        && matches!(item.status.as_str(), "waiting" | "paused" | "running")
                })
            })
        };
        let path = self.settings_lock().data_dir().join("projects.json");
        let mut guard = self.registry_lock();
        match projects::delete(&guard, id, in_use) {
            Ok(new_reg) => {
                Self::projects_save(&new_reg, &path)?;
                *guard = new_reg;
                Ok(None)
            }
            Err(err) => Ok(Some(err.to_string())),
        }
    }

    /// Сохранить подмножество настроек из окна (`SaveSettings`, Dashboard.cs:270–272,481–488):
    /// rewriteMode из словаря, defaultCount clamp 1..8, comfyArgs только флаги,
    /// autoJudge bool. Возвращает подмножество-ответ C# для окна.
    ///
    /// # Errors
    ///
    /// [`ApiError::Settings`] — запись settings.json не удалась.
    pub fn save_settings_subset(&self, body: &Value) -> Result<Value, ApiError> {
        let mut guard = self.settings_lock();
        let mut candidate = guard.clone();
        if let Some(mode) = body.get("rewriteMode").and_then(Value::as_str) {
            if ["auto", "claude", "local", "web", "raw"].contains(&mode) {
                mode.clone_into(&mut candidate.rewrite_mode);
            }
        }
        if let Some(count) = body.get("defaultCount").and_then(Value::as_i64) {
            candidate.default_count = i32::try_from(count.clamp(1, 8)).unwrap_or(8);
        }
        if let Some(args) = body.get("comfyArgs").and_then(Value::as_str) {
            if args
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == ' ')
            {
                args.trim().clone_into(&mut candidate.comfy_args);
            }
        }
        if let Some(judge) = body.get("autoJudge").and_then(Value::as_bool) {
            candidate.auto_judge = judge;
        }
        candidate.save()?;
        *guard = candidate;
        Ok(serde_json::json!({
            "rewriteMode": guard.rewrite_mode,
            "defaultCount": guard.default_count,
            "llm": guard.llm_model,
            "comfyArgs": guard.comfy_args,
            "autoJudge": guard.auto_judge,
        }))
    }

    /// История запусков (`History`, Dashboard.cs:506–520): последние 40 файлов
    /// runs/*.json по имени, только настоящие запуски (`is_run`), файлы —
    /// только существующие, + `filesNote` (Telemetry.NoFilesNote).
    #[must_use]
    pub fn history(&self) -> Vec<Value> {
        let runs_dir = self.settings_lock().runs_dir();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&runs_dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| {
                        p.extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by(|a, b| b.cmp(a));
        files.truncate(40);
        let mut out = Vec::new();
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(mut doc) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if !studio_core::telemetry::is_run(&doc) {
                continue;
            }
            let existing: Vec<Value> =
                doc.get("files")
                    .and_then(Value::as_array)
                    .map_or_else(Vec::new, |arr| {
                        arr.iter()
                            .filter(|path_value| {
                                path_value.as_str().is_some_and(|p| Path::new(p).exists())
                            })
                            .cloned()
                            .collect()
                    });
            let note = {
                let mut probe = doc.clone();
                probe["files"] = Value::Array(existing.clone());
                studio_core::telemetry::no_files_note(&probe)
            };
            if let Some(obj) = doc.as_object_mut() {
                obj.insert("files".to_owned(), Value::Array(existing));
                obj.insert("filesNote".to_owned(), serde_json::json!(note));
            }
            out.push(doc);
        }
        out
    }

    /// Записи прогонов из `runs\*.json` (только настоящие запуски `is_run`,
    /// битые файлы пропускаются) — общий ридер для сводок расходов.
    fn run_records(&self) -> Vec<Value> {
        let runs_dir = self.settings_lock().runs_dir();
        let Ok(entries) = std::fs::read_dir(&runs_dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            })
            .collect();
        files.sort();
        let mut out = Vec::new();
        for path in files {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if studio_core::telemetry::is_run(&doc) {
                out.push(doc);
            }
        }
        out
    }

    /// Расход студии по истории прогонов (BACKLOG «Цена модели + учёт денег»):
    /// токены телеметрии (`tokensIn`/`tokensOut`), деньги — по цене модели роли
    /// `rewrite` из реестра `Models` (та же цена, что у воркера `run_cost_micro`).
    /// Прогонов нет — нулевая сводка (`runs == 0`); цены нет — `cost_micro`
    /// `None` (не выдумываем).
    #[must_use]
    pub fn spend_totals(&self) -> studio_core::spend::SpendTotals {
        let settings = self.settings();
        let price = settings.model_for_role("rewrite");
        let records = self.run_records();
        studio_core::spend::sum_runs(records.iter(), price)
    }

    /// Расход задачи: прогоны, совпавшие по теме и рецепту (связь прогонов
    /// с задачами — единственная доступная: в телеметрии нет id задачи).
    /// `None` — таких прогонов нет («нет данных», не ноль).
    #[must_use]
    pub fn task_spend(
        &self,
        topic: &str,
        recipe_key: &str,
    ) -> Option<studio_core::spend::SpendTotals> {
        let settings = self.settings();
        let price = settings.model_for_role("rewrite");
        let records = self.run_records();
        let matching: Vec<&Value> = records
            .iter()
            .filter(|rec| {
                rec.get("topic").and_then(Value::as_str) == Some(topic)
                    && rec.get("recipe").and_then(Value::as_str) == Some(recipe_key)
            })
            .filter(|rec| studio_core::spend::run_usage(rec).is_some())
            .collect();
        if matching.is_empty() {
            return None;
        }
        Some(studio_core::spend::sum_runs(matching.into_iter(), price))
    }

    /// Отчёт по расходам (вкладка «Расходы»): агрегация тех же прогонов и цен,
    /// что [`Self::spend_totals`], по месяцам и темам задач — без нового хранилища.
    #[must_use]
    pub fn spend_report(&self) -> studio_core::spend::SpendReport {
        let settings = self.settings();
        let price = settings.model_for_role("rewrite");
        let records = self.run_records();
        studio_core::spend::report(records.iter(), price)
    }

    /// Карта метаданных галереи из runs/*.json: путь файла → (промпт, рецепт)
    /// (Dashboard.cs:635–643; промпт фолбэчится в строки голоса).
    fn library_meta(settings: &Settings) -> std::collections::HashMap<String, (String, String)> {
        let mut meta: std::collections::HashMap<String, (String, String)> =
            std::collections::HashMap::new();
        if let Ok(entries) = std::fs::read_dir(settings.runs_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                let prompt = doc
                    .get("prompt")
                    .and_then(Value::as_str)
                    .filter(|p| !p.is_empty())
                    .map_or_else(
                        || {
                            doc.get("voice").and_then(Value::as_array).map_or_else(
                                String::new,
                                |arr| {
                                    arr.iter()
                                        .filter_map(Value::as_str)
                                        .collect::<Vec<_>>()
                                        .join(" ")
                                },
                            )
                        },
                        ToOwned::to_owned,
                    );
                let recipe = doc
                    .get("recipe")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                if let Some(files) = doc.get("files").and_then(Value::as_array) {
                    for file in files {
                        if let Some(path_str) = file.as_str() {
                            meta.insert(path_str.to_owned(), (prompt.clone(), recipe.clone()));
                        }
                    }
                }
            }
        }
        meta
    }

    // ── Keep: штампы «★ Важно» и автоуборка (Keep.cs) ──

    fn keep_file_path(&self) -> PathBuf {
        self.settings_lock().data_dir().join("keep.json")
    }

    fn keep_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.keep_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Загрузка keep.json с нормализацией (Keep.cs:36–58): битый файл —
    /// копия `.bad` и отказ с причиной C#; отсутствующий — новый (`since`=now).
    fn keep_load(&self) -> Result<Value, ApiError> {
        let path = self.keep_file_path();
        let mut doc = if path.exists() {
            let text = read_shared_retry(&path);
            match serde_json::from_str::<Value>(&text) {
                Ok(value @ Value::Object(_)) => value,
                Ok(_) => {
                    let _ = std::fs::copy(&path, format!("{}.bad", path.display()));
                    return Err(ApiError::Dict(
                        "data\\\\keep.json не читается (не объект); копия — keep.json.bad, штампы не тронуты, уборка отложена".to_owned(),
                    ));
                }
                Err(err) => {
                    let _ = std::fs::copy(&path, format!("{}.bad", path.display()));
                    return Err(ApiError::Dict(format!(
                        "data\\\\keep.json не читается ({err}); копия — keep.json.bad, штампы не тронуты, уборка отложена"
                    )));
                }
            }
        } else {
            serde_json::json!({})
        };
        let obj = doc.as_object_mut().expect("объект гарантирован выше");
        let mut dirty = false;
        for key in ["files", "cleaned"] {
            if !obj.get(key).is_some_and(Value::is_object) {
                obj.insert(key.to_owned(), serde_json::json!({}));
                dirty = true;
            }
        }
        if obj.get("since").is_none_or(Value::is_null) {
            obj.insert("since".to_owned(), serde_json::json!(now_iso()));
            dirty = true;
        }
        if dirty {
            self.keep_save(&doc)?;
        }
        Ok(doc)
    }

    fn keep_save(&self, doc: &Value) -> Result<(), ApiError> {
        let path = self.keep_file_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| queue_io(parent, e))?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(doc).unwrap_or_default();
        std::fs::write(&tmp, text).map_err(|e| queue_io(&tmp, e))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            queue_io(&path, e)
        })?;
        if let Ok(mut cache) = self.keep_plan_cache.lock() {
            *cache = None;
        }
        Ok(())
    }

    // ── Состояние диалога-интервью (`data\interview.json`, BACKLOG §2) ──

    /// Путь файла состояния диалога-интервью (папка данных студии).
    fn interview_file_path(&self) -> PathBuf {
        self.settings_lock().data_dir().join("interview.json")
    }

    /// Состояние диалога-интервью: прерванный диалог восстанавливается при
    /// следующем запуске (правило «состояние живёт в файлах», state-owner).
    ///
    /// Отсутствующий файл — дефолт (диалог закрыт). Битый/не-объект — копия
    /// `.bad` и явный отказ (образец keep.json: молчаливый дефолт запрещён,
    /// если отказ небезопасен).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — `data\interview.json` не читается или не объект.
    pub fn interview_state(&self) -> Result<crate::interview::InterviewState, ApiError> {
        let _gate = self
            .interview_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let path = self.interview_file_path();
        if !path.exists() {
            return Ok(crate::interview::InterviewState::default());
        }
        let text = read_shared_retry(&path);
        let state: crate::interview::InterviewState =
            serde_json::from_str(&text).map_err(|err| {
                let _ = std::fs::copy(&path, format!("{}.bad", path.display()));
                ApiError::Dict(format!(
                    "data\\interview.json не читается ({err}); копия — interview.json.bad, \
                     диалог не восстановлен"
                ))
            })?;
        Ok(state)
    }

    /// Сохранить состояние диалога-интервью (атомарно: tmp + rename).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка диска записи `data\interview.json`.
    pub fn interview_save(&self, state: &crate::interview::InterviewState) -> Result<(), ApiError> {
        let _gate = self
            .interview_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let path = self.interview_file_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| queue_io(parent, e))?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(state).unwrap_or_default();
        std::fs::write(&tmp, text).map_err(|e| queue_io(&tmp, e))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            queue_io(&path, e)
        })?;
        Ok(())
    }

    /// Штампы для окна (`Stamped`, Keep.cs:84–89): ключи `files` как в файле.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — `app\keep.json` не читается или не объект.
    pub fn keep_stamped(&self) -> Result<Vec<String>, ApiError> {
        let path = self.keep_file_path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let text = read_shared_retry(&path);
        let doc: Value = serde_json::from_str(&text).map_err(|e| ApiError::Dict(e.to_string()))?;
        let Some(obj) = doc.as_object() else {
            return Err(ApiError::Dict("data\\\\keep.json не объект".to_owned()));
        };
        Ok(obj
            .get("files")
            .and_then(Value::as_object)
            .map_or_else(Vec::new, |files| files.keys().cloned().collect()))
    }

    /// Поставить/снять штамп файлу или папке внутри output (`Set`, Keep.cs:92–107).
    /// Возвращает false без ошибки, если путь вне output или (при установке) его нет.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — `app\keep.json` не читается или не пишется.
    pub fn keep_set(&self, path: &str, on: bool) -> Result<bool, ApiError> {
        let full = studio_core::sandbox::full_path(path);
        let full_str = full
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_owned();
        let settings = self.settings_lock().clone();
        let output_root = settings.output_root();
        let root_str = output_root.to_string_lossy().into_owned();
        if !studio_core::sandbox::under(&root_str, &full) || (on && !full.exists()) {
            return Ok(false);
        }
        let _gate = self.keep_lock();
        let mut doc = self.keep_load()?;
        let existing_key = doc
            .get("files")
            .and_then(Value::as_object)
            .and_then(|files| {
                files
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&full_str))
                    .cloned()
            })
            .unwrap_or(full_str);
        if on {
            doc["files"][&existing_key] = serde_json::json!(now_iso());
        } else if let Some(files) = doc.get_mut("files").and_then(Value::as_object_mut) {
            files.shift_remove(&existing_key);
        }
        self.keep_save(&doc)?;
        Ok(true)
    }

    /// Защищённые реестровые пути (`Protected`, Keep.cs:129–157): файлы и папки
    /// из голосов/сравнений/очереди/проектов внутри output. Неразобранный реестр — ошибка.
    fn keep_protected(
        settings: &Settings,
    ) -> Result<(std::collections::HashSet<String>, Vec<String>), ApiError> {
        let mut files: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut dirs: Vec<String> = Vec::new();
        let output_root = settings.output_root();
        let root_str = output_root.to_string_lossy().into_owned();
        let mut registries: Vec<PathBuf> = Vec::new();
        for dir_name in ["voices", "reviews"] {
            if let Ok(entries) = std::fs::read_dir(settings.data_dir().join(dir_name)) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    {
                        registries.push(path);
                    }
                }
            }
        }
        registries.push(settings.queue_file());
        registries.push(settings.data_dir().join("projects.json"));
        for path in registries.iter().filter(|p| p.exists()) {
            let text = read_shared_retry(path);
            let doc: Value = serde_json::from_str(&text).map_err(|e| {
                let rel = path
                    .strip_prefix(settings.data_dir())
                    .unwrap_or(path)
                    .display();
                ApiError::Dict(format!(
                    "не читается {rel} ({e}) — не знаю, что в нём нужно, уборка отложена"
                ))
            })?;
            protected_walk(&doc, &root_str, &mut files, &mut dirs);
        }
        Ok((files, dirs))
    }

    /// План уборки по видимым файлам (`Plan`/`Build`, Keep.cs:162–233, кэш 10 с).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — keep.json/реестр не читается (уборка отложена).
    pub fn keep_plan(&self) -> Result<std::collections::HashMap<String, KeepPlanItem>, ApiError> {
        let settings = self.settings_lock().clone();
        {
            let cache = self
                .keep_plan_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some((at, root, plan)) = cache.as_ref() {
                if *root == settings.ai_root && at.elapsed() < std::time::Duration::from_secs(10) {
                    return Ok(plan.clone());
                }
            }
        }
        let _gate = self.keep_lock();
        let plan = self.keep_plan_build(&settings)?;
        if let Ok(mut cache) = self.keep_plan_cache.lock() {
            *cache = Some((std::time::Instant::now(), settings.ai_root, plan.clone()));
        }
        Ok(plan)
    }

    #[allow(clippy::too_many_lines)] // Дословный порт Keep.Plan/Build (Keep.cs:162–233): этапы плана — часть паритета.
    fn keep_plan_build(
        &self,
        settings: &Settings,
    ) -> Result<std::collections::HashMap<String, KeepPlanItem>, ApiError> {
        let mut res: std::collections::HashMap<String, KeepPlanItem> =
            std::collections::HashMap::new();
        let output_root = settings.output_root();
        if !output_root.exists() {
            return Ok(res);
        }
        let store = self.keep_load()?;
        let now_secs = unix_now();
        let since = store
            .get("since")
            .and_then(Value::as_str)
            .and_then(studio_core::keep::parse_iso_secs)
            .unwrap_or(now_secs);
        let date_map = |key: &str| -> std::collections::HashMap<String, i64> {
            store.get(key).and_then(Value::as_object).map_or_else(
                std::collections::HashMap::new,
                |obj| {
                    obj.iter()
                        .map(|(k, v)| {
                            (
                                norm_path_key(Path::new(k)),
                                v.as_str()
                                    .and_then(studio_core::keep::parse_iso_secs)
                                    .unwrap_or(i64::MIN),
                            )
                        })
                        .collect()
                },
            )
        };
        let cleaned = date_map("cleaned");
        let returned = date_map("returned");
        let days = i64::from(settings.auto_clean_days);
        let stamped: std::collections::HashSet<String> = self
            .keep_stamped()?
            .iter()
            .map(|p| norm_path_key(Path::new(p)))
            .collect();
        let (protected_files, protected_dirs) = Self::keep_protected(settings)?;
        let mut all: Vec<PathBuf> = Vec::new();
        collect_library_files(
            &output_root,
            &output_root,
            &studio_core::keep::MEDIA_EXTS,
            &mut all,
        );
        all.sort_by_key(|p| {
            std::cmp::Reverse(
                p.metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
            )
        });
        all.truncate(studio_core::keep::SHOWN);
        let stems: Vec<(String, String)> = stamped
            .iter()
            .filter(|p| Path::new(p).exists())
            .map(|p| {
                let path = Path::new(p);
                (
                    norm_path_key(&studio_core::keep::topic_dir(
                        path.parent().unwrap_or_else(|| Path::new("")),
                    )),
                    path.file_stem()
                        .map_or_else(String::new, |s| s.to_string_lossy().to_lowercase()),
                )
            })
            .collect();
        let kept_dirs: Vec<String> = stamped
            .iter()
            .filter(|p| Path::new(p).is_dir())
            .map(|p| format!("{p}\\"))
            .collect();
        let lost_names: std::collections::HashSet<String> = stamped
            .iter()
            .filter(|p| {
                let path = Path::new(p);
                !path.exists()
            })
            .map(|p| {
                Path::new(p)
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().to_lowercase())
            })
            .collect();
        let kept = |file: &Path| -> bool {
            let key = norm_path_key(file);
            if stamped.contains(&key) || kept_dirs.iter().any(|d| key.starts_with(d)) {
                return true;
            }
            let name_lower = file
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().to_lowercase());
            let rel_segments: Vec<String> = file
                .strip_prefix(&output_root)
                .unwrap_or(file)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect();
            if !lost_names.is_empty()
                && (lost_names.contains(&name_lower)
                    || rel_segments.iter().any(|seg| lost_names.contains(seg)))
            {
                return true;
            }
            let dir = norm_path_key(&studio_core::keep::topic_dir(
                file.parent().unwrap_or_else(|| Path::new("")),
            ));
            let stem = file
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().to_lowercase());
            stems.iter().any(|(stem_dir, stem_name)| {
                stem_dir == &dir
                    && (stem == *stem_name
                        || stem.starts_with(&format!("{stem_name}_"))
                        || stem.starts_with(&format!("{stem_name}.")))
            })
        };
        let guarded = |file: &Path| -> bool {
            let key = norm_path_key(file);
            protected_files.contains(&key) || protected_dirs.iter().any(|d| key.starts_with(d))
        };
        let due_of = |file: &Path| -> i64 {
            let (modified, created) = match file.metadata() {
                Ok(meta) => (meta.modified().ok(), meta.created().ok()),
                Err(_) => (None, None),
            };
            let born = modified
                .map_or(0, systemtime_secs)
                .max(created.map_or(0, systemtime_secs));
            let key = norm_path_key(file);
            studio_core::keep::due_at(
                born,
                since,
                cleaned.get(&key).copied(),
                returned.get(&key).copied(),
                days,
            )
        };
        let is_inputs = |file: &Path| {
            studio_core::keep::inputs_topic(file.parent().unwrap_or_else(|| Path::new("")))
                .is_some()
        };
        let mut results: Vec<KeepPlanItem> = Vec::new();
        for file in &all {
            if is_inputs(file) {
                continue;
            }
            let is_kept = kept(file);
            let due = if is_kept || guarded(file) || days <= 0 {
                None
            } else {
                Some(due_of(file))
            };
            let item = KeepPlanItem {
                path: file.to_string_lossy().into_owned(),
                kept: is_kept,
                due_at: due.map(studio_core::keep::format_iso),
            };
            res.insert(norm_path_key(file), item.clone());
            results.push(item);
        }
        for file in &all {
            if !is_inputs(file) {
                continue;
            }
            let is_kept = kept(file);
            let ext_lower = file.extension().map_or_else(String::new, |e| {
                format!(".{}", e.to_string_lossy().to_lowercase())
            });
            let mut due: Option<i64> = None;
            if !is_kept
                && !guarded(file)
                && days > 0
                && !studio_core::keep::AUDIO_EXTS.contains(&ext_lower.as_str())
            {
                let topic = format!(
                    "{}\\",
                    norm_path_key(&studio_core::keep::topic_dir(
                        file.parent().unwrap_or_else(|| Path::new(""))
                    ))
                );
                let mates: Vec<&KeepPlanItem> = results
                    .iter()
                    .filter(|item| norm_path_key(Path::new(&item.path)).starts_with(&topic))
                    .collect();
                if !mates.is_empty() && mates.iter().all(|mate| mate.due_at.is_some()) {
                    let mates_max = mates
                        .iter()
                        .filter_map(|mate| {
                            mate.due_at
                                .as_deref()
                                .and_then(studio_core::keep::parse_iso_secs)
                        })
                        .max()
                        .unwrap_or(0);
                    due = Some(mates_max.max(due_of(file)));
                }
            }
            res.insert(
                norm_path_key(file),
                KeepPlanItem {
                    path: file.to_string_lossy().into_owned(),
                    kept: is_kept,
                    due_at: due.map(studio_core::keep::format_iso),
                },
            );
        }
        Ok(res)
    }

    /// Автоуборка запуска (`AutoClean`, Keep.cs:240–317): просроченное без штампа —
    /// в `output\_trash-auto\<дата>\` со спутниками; вернувшиеся — ещё неделя.
    /// Итог — `lastClean` + строка в `logs\autoclean.log`; ошибки — в `{error}`.
    #[must_use]
    pub fn keep_autoclean(&self) -> Value {
        let settings = self.settings_lock().clone();
        let at = now_iso();
        if settings.auto_clean_days <= 0 {
            let value = serde_json::json!({ "at": at, "moved": 0, "sizeMb": 0 });
            if let Ok(mut slot) = self.last_clean.lock() {
                *slot = Some(value.clone());
            }
            return value;
        }
        match self.keep_autoclean_inner(&settings) {
            Ok(value) => value,
            Err(message) => {
                let _ = std::fs::create_dir_all(settings.log_dir());
                let _ = std::fs::write(
                    settings.log_dir().join("autoclean.log"),
                    format!("# {at} — уборка не шла: {message}\n"),
                );
                let value = serde_json::json!({ "at": at, "error": message });
                if let Ok(mut slot) = self.last_clean.lock() {
                    *slot = Some(value.clone());
                }
                value
            }
        }
    }

    #[allow(clippy::too_many_lines)] // Дословный порт Keep.AutoClean (Keep.cs:240–317): переносы, спутники, пустые папки.
    fn keep_autoclean_inner(&self, settings: &Settings) -> Result<Value, String> {
        let _gate = self.keep_lock();
        if let Ok(mut cache) = self.keep_plan_cache.lock() {
            *cache = None;
        }
        let now = now_iso();
        let now_secs = unix_now();
        // План напрямую: keep_plan() повторно взял бы keep_gate (мы его держим).
        let plan = self.keep_plan_build(settings).map_err(|e| e.to_string())?;
        let due: Vec<String> = plan
            .values()
            .filter(|item| {
                item.due_at
                    .as_deref()
                    .and_then(studio_core::keep::parse_iso_secs)
                    .is_some_and(|due| due <= now_secs)
            })
            .map(|item| item.path.clone())
            .collect();
        let date = now_iso_date();
        let bin = settings.output_root().join("_trash-auto").join(&date);
        let output_root = settings.output_root();
        let root_str = output_root.to_string_lossy().into_owned();
        let mut log = String::new();
        let mut store = self.keep_load().map_err(|e| e.to_string())?;
        let mut moved_count: i64 = 0;
        let mut moved_bytes: u64 = 0;
        let mut dirty = false;
        let alive: std::collections::HashSet<String> = plan
            .values()
            .filter(|item| !due.contains(&item.path))
            .map(|item| {
                let path = Path::new(&item.path);
                norm_path_key(
                    &path.with_file_name(
                        path.file_stem()
                            .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
                    ),
                )
            })
            .collect();
        let move_one = |src: &Path, log: &mut String| -> Option<PathBuf> {
            let rel = src.strip_prefix(&output_root).unwrap_or(src);
            let mut dst = bin.join(rel);
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if dst.exists() {
                let time_part: String = now_iso().chars().filter(char::is_ascii_digit).collect();
                let suffix = time_part.get(8..14).unwrap_or("000000");
                let stem = dst
                    .file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                let ext = dst
                    .extension()
                    .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
                dst = dst.with_file_name(format!("{stem}~{suffix}{ext}"));
            }
            match std::fs::rename(src, &dst) {
                Ok(()) => {
                    let _ = writeln!(log, "{} -> {}", src.display(), dst.display());
                    Some(dst)
                }
                Err(err) => {
                    let _ = writeln!(log, "# не перенёсся {}: {err}", src.display());
                    None
                }
            }
        };
        let mut cleaned_map: serde_json::Map<String, Value> = store
            .get("cleaned")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut returned_map: serde_json::Map<String, Value> = store
            .get("returned")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for path_str in &due {
            let src = PathBuf::from(path_str);
            let key_norm = norm_path_key(&src);
            let cleaned_key = cleaned_map
                .keys()
                .find(|k| norm_path_key(Path::new(k)) == key_norm)
                .cloned();
            if let Some(key) = cleaned_key {
                cleaned_map.shift_remove(&key);
                returned_map.insert(path_str.clone(), serde_json::json!(now));
                dirty = true;
                let _ = writeln!(log, "# вернули из _trash-auto — ещё неделя: {path_str}");
                continue;
            }
            let len = src.metadata().map_or(0, |m| m.len());
            if move_one(&src, &mut log).is_none() {
                continue;
            }
            cleaned_map.insert(path_str.clone(), serde_json::json!(now));
            dirty = true;
            moved_count += 1;
            moved_bytes += len;
            let stem = src
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            let dir = src.parent().unwrap_or_else(|| Path::new(""));
            if alive.contains(&norm_path_key(&dir.join(&stem))) {
                continue;
            }
            for mate_name in [
                format!("_{stem}.json"),
                format!("{stem}.json"),
                format!("{stem}.txt"),
            ] {
                let mate_path = dir.join(&mate_name);
                if mate_path.exists() {
                    let _ = move_one(&mate_path, &mut log);
                }
            }
        }
        if dirty {
            store["cleaned"] = Value::Object(cleaned_map);
            store["returned"] = Value::Object(returned_map);
            self.keep_save(&store).map_err(|e| e.to_string())?;
        }
        let (_, protected_dirs) = Self::keep_protected(settings).map_err(|e| e.to_string())?;
        let mut due_dirs: Vec<PathBuf> = due
            .iter()
            .filter_map(|path_str| Path::new(path_str).parent().map(Path::to_path_buf))
            .collect();
        due_dirs.sort_by_key(|p| std::cmp::Reverse(p.as_os_str().len()));
        due_dirs.dedup();
        for dir in due_dirs {
            let mut current: Option<PathBuf> = Some(dir);
            while let Some(d) = current {
                let rel = d.strip_prefix(&output_root).unwrap_or(&d).to_path_buf();
                let segments = studio_core::keep::path_segments(&rel);
                if segments.len() <= 2 {
                    break;
                }
                let slashed = format!("{}\\", norm_path_key(&d));
                let protected = protected_dirs.iter().any(|x| x == &slashed);
                let empty = std::fs::read_dir(&d).is_ok_and(|mut entries| entries.next().is_none());
                if !empty || protected {
                    break;
                }
                if std::fs::remove_dir(&d).is_err() {
                    break;
                }
                current = d.parent().map(Path::to_path_buf);
            }
        }
        let mb = mb_rounded_tenth(moved_bytes);
        if !log.is_empty() {
            let _ = std::fs::create_dir_all(settings.log_dir());
            let header = format!(
                "# {} — в {}: {moved_count} файл(ов), {mb} МБ (без «★ Важно» старше {} дн.)\n{log}",
                &now_iso()[..16.min(now_iso().len())],
                bin.strip_prefix(&output_root).unwrap_or(&bin).display(),
                settings.auto_clean_days
            );
            let log_path = settings.log_dir().join("autoclean.log");
            let existing = std::fs::read_to_string(&log_path).unwrap_or_default();
            let _ = std::fs::write(&log_path, format!("{existing}{header}"));
        }
        let _ = &root_str;
        let value = serde_json::json!({
            "at": now,
            "moved": moved_count,
            "sizeMb": mb,
            "dir": bin.to_string_lossy(),
        });
        if let Ok(mut slot) = self.last_clean.lock() {
            *slot = Some(value.clone());
        }
        Ok(value)
    }

    /// Сводка Keep для окна (`/api/keep/info`): дни, штампы, ошибка, последний итог.
    #[must_use]
    pub fn keep_info(&self) -> Value {
        let (files, error) = match self.keep_stamped() {
            Ok(stamped) => (serde_json::json!(stamped), Value::Null),
            Err(err) => (serde_json::json!([]), serde_json::json!(err.to_string())),
        };
        let last = self
            .last_clean
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .unwrap_or(Value::Null);
        serde_json::json!({
            "days": self.settings_lock().auto_clean_days,
            "files": files,
            "error": error,
            "lastClean": last,
        })
    }

    /// Кандидаты уборки (`Gallery.Cleanup`, Gallery.cs:166–211): ничего не удаляет.
    /// Тесты — `_`-папки/Bench и черновики `_p01_t2.wav`; отклонённые в закрытых
    /// сравнениях; точные копии (остаётся самый старый). Образцы голосов защищены.
    #[allow(clippy::too_many_lines)]
    // Дословный порт Gallery.Cleanup (Gallery.cs:166–211): три правила кандидатов.
    #[must_use]
    pub fn gallery_cleanup(&self) -> Value {
        let settings = self.settings_lock().clone();
        let output_root = settings.output_root();
        let mut all: Vec<PathBuf> = Vec::new();
        if output_root.exists() {
            collect_all_files(&output_root, &mut all);
        }
        // _ЧТО ЗДЕСЬ не трогаем (Gallery.cs:169).
        all.retain(|path| {
            let rel = path.strip_prefix(&output_root).unwrap_or(path);
            !rel.to_string_lossy().starts_with("_ЧТО ЗДЕСЬ")
                && path.file_name().is_some_and(|n| n != "_ЧТО ЗДЕСЬ.txt")
        });
        let mut protect: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (_, voice) in self.voices_list() {
            for candidate in [&voice.ref_path, &voice.sample] {
                if !candidate.is_empty() {
                    protect.insert(norm_path_key(Path::new(candidate)));
                }
            }
        }
        let is_test = |path: &Path| -> bool {
            let rel = path.strip_prefix(&output_root).unwrap_or(path);
            let segments = studio_core::keep::path_segments(rel);
            let dir_segments = &segments[..segments.len().saturating_sub(1)];
            dir_segments
                .iter()
                .any(|seg| seg.starts_with('_') || seg.eq_ignore_ascii_case("Bench"))
                || (path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| {
                        let lower = name.to_lowercase();
                        lower.starts_with("_p")
                            && lower.strip_suffix(".wav").is_some_and(|stem| {
                                stem.split('_').nth(1).is_some_and(|part| {
                                    !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())
                                }) && stem.rsplit('_').next().is_some_and(|part| {
                                    !part.is_empty() && part.chars().all(|c| c.is_ascii_digit())
                                })
                            })
                    }))
        };
        let test_files: Vec<PathBuf> = all.iter().filter(|f| is_test(f)).cloned().collect();
        let mut rejected: Vec<PathBuf> = Vec::new();
        for doc in self.review_documents() {
            if doc.get("status").and_then(Value::as_str) == Some("open") {
                continue;
            }
            let Some(pairs) = doc.get("pairs").and_then(Value::as_array) else {
                continue;
            };
            for pair in pairs {
                let add = |side: &str, rejected: &mut Vec<PathBuf>| {
                    if let Some(path) = pair
                        .get(side)
                        .and_then(|s| s.get("path"))
                        .and_then(Value::as_str)
                    {
                        let candidate = PathBuf::from(path);
                        if candidate.exists() {
                            rejected.push(candidate);
                        }
                    }
                };
                if pair.get("verdict").and_then(Value::as_str) == Some("both-bad") {
                    add("a", &mut rejected);
                    add("b", &mut rejected);
                }
                if pair.get("likeA").and_then(Value::as_bool) == Some(false) {
                    add("a", &mut rejected);
                }
                if pair.get("likeB").and_then(Value::as_bool) == Some(false) {
                    add("b", &mut rejected);
                }
            }
        }
        let mut dupes: Vec<PathBuf> = Vec::new();
        let mut by_len: std::collections::HashMap<u64, Vec<PathBuf>> =
            std::collections::HashMap::new();
        for path in &all {
            if let Ok(meta) = path.metadata() {
                if meta.len() > 0 {
                    by_len.entry(meta.len()).or_default().push(path.clone());
                }
            }
        }
        for group in by_len.values().filter(|g| g.len() > 1) {
            let mut by_hash: std::collections::HashMap<u64, Vec<PathBuf>> =
                std::collections::HashMap::new();
            for path in group {
                let Ok(bytes) = std::fs::read(path) else {
                    continue;
                };
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                std::hash::Hash::hash(&bytes, &mut hasher);
                by_hash
                    .entry(std::hash::Hasher::finish(&hasher))
                    .or_default()
                    .push(path.clone());
            }
            for same in by_hash.values().filter(|g| g.len() > 1) {
                let mut sorted = same.clone();
                sorted.sort_by_key(|p| {
                    p.metadata()
                        .and_then(|m| m.created())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
                });
                dupes.extend(sorted.into_iter().skip(1));
            }
        }
        let rule = |title: &str, why: &str, files: Vec<PathBuf>| -> Value {
            let mut list: Vec<PathBuf> = files
                .into_iter()
                .filter(|f| !protect.contains(&norm_path_key(f)))
                .collect();
            list.sort_by_key(|p| std::cmp::Reverse(p.metadata().map_or(0, |m| m.len())));
            list.dedup_by(|a, b| norm_path_key(a) == norm_path_key(b));
            let total_bytes: u64 = list
                .iter()
                .map(|f| f.metadata().map_or(0, |m| m.len()))
                .sum();
            let size_mb = mb_rounded_tenth(total_bytes);
            let rel_of = |path: &Path| {
                path.strip_prefix(&output_root)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned()
            };
            serde_json::json!({
                "title": title,
                "why": why,
                "count": list.len(),
                "sizeMb": size_mb,
                "files": list.iter().map(|f| serde_json::json!({
                    "path": f.to_string_lossy(),
                    "rel": rel_of(f),
                    "sizeKb": f.metadata().map_or(0, |m| m.len() / 1024),
                })).collect::<Vec<_>>(),
            })
        };
        let test_set: std::collections::HashSet<String> =
            test_files.iter().map(|f| norm_path_key(f)).collect();
        serde_json::json!({
            "test": rule(
                "Тесты и замеры",
                "папки, начинающиеся с «_» или «Bench», и черновые дубли озвучки — их делали для проверки, не для работы",
                test_files,
            ),
            "rejected": rule(
                "Ты отклонил в «Выбрать»",
                "варианты с 👎 или «оба плохо» в закрытых сравнениях",
                rejected.into_iter().filter(|f| !test_set.contains(&norm_path_key(f))).collect(),
            ),
            "dupes": rule(
                "Точные копии",
                "один и тот же файл лежит в нескольких местах — оставляем самый старый",
                dupes.into_iter().filter(|f| !test_set.contains(&norm_path_key(f))).collect(),
            ),
        })
    }

    /// Сырые документы reviews/*.json (битые пропускаются) — для meta/cleanup.
    fn review_documents(&self) -> Vec<Value> {
        let dir = self.reviews_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut docs = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(text) = std::fs::read_to_string(&path) {
                if let Ok(doc) = serde_json::from_str::<Value>(&text) {
                    docs.push(doc);
                }
            }
        }
        docs
    }

    /// Убрать файлы в `_trash-auto\<дата>\` (Gallery.Trash, Gallery.cs:213–229):
    /// только внутри output; отклонение от C# — перенос в trash-auto вместо
    /// Корзины Windows (восстановимо тем же путём, галерея «_»-папки не показывает).
    /// Открытые ревью после удаления чистятся (`Prune`).
    pub fn gallery_trash(&self, paths: &[String]) -> usize {
        let settings = self.settings_lock().clone();
        let output_root = settings.output_root();
        let root_str = output_root.to_string_lossy().into_owned();
        let date = now_iso_date();
        let mut deleted: Vec<String> = Vec::new();
        for raw in paths {
            let full = studio_core::sandbox::full_path(raw);
            if !studio_core::sandbox::under(&root_str, &full) || !full.is_file() {
                continue;
            }
            let rel = full
                .strip_prefix(&output_root)
                .unwrap_or(&full)
                .to_path_buf();
            let mut dst = output_root.join("_trash-auto").join(&date).join(&rel);
            if let Some(parent) = dst.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if dst.exists() {
                let time_part: String = now_iso().chars().filter(char::is_ascii_digit).collect();
                let suffix = time_part.get(8..14).unwrap_or("000000");
                let stem = dst
                    .file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                let ext = dst
                    .extension()
                    .map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
                dst = dst.with_file_name(format!("{stem}~{suffix}{ext}"));
            }
            if std::fs::rename(&full, &dst).is_ok() {
                deleted.push(raw.clone());
            }
        }
        let count = deleted.len();
        if count > 0 {
            let _ = self.review_prune(&deleted);
        }
        count
    }

    /// Миниатюра галереи (`ThumbAsync`, Gallery.cs:23–51): картинка — JPEG 360px,
    /// видео — WebP 3с, звук — волна. Кэш находится в scratch текущего `AiRoot`.
    /// ffmpeg — из настроек (`s.Ffmpeg`), гейт сериализует (C# — 3 параллельно).
    pub fn gallery_thumb(&self, path: &str) -> Option<PathBuf> {
        let mut source = PathBuf::from(path);
        let ext_lower = source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext_lower == "glb" || ext_lower == "gltf" {
            let stem = source
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            source = source.with_file_name(format!("{stem}_preview.png"));
        }
        let meta = source.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        let ai_root = PathBuf::from(&self.settings_lock().ai_root);
        if !ai_root.is_absolute() {
            return None;
        }
        let thumb_dir = ai_root.join("scratch").join("ais-thumbs");
        std::fs::create_dir_all(&thumb_dir).ok()?;
        let modified_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        let key = thumb_cache_key(&source, modified_nanos);
        let ext = format!(".{ext_lower}");
        let is_video = [".mp4", ".webm", ".mov"].contains(&ext.as_str());
        let is_audio = [".wav", ".mp3", ".ogg", ".flac"].contains(&ext.as_str());
        let dst_ext = if is_video {
            ".webp"
        } else if is_audio {
            ".png"
        } else {
            ".jpg"
        };
        let dst = thumb_dir.join(format!("{key}{dst_ext}"));
        if dst.exists() {
            return Some(dst);
        }
        let _gate = THUMB_GATE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if dst.exists() {
            return Some(dst);
        }
        let settings = self.settings_lock().clone();
        let ffmpeg = if settings.ffmpeg.is_empty() {
            "ffmpeg".to_owned()
        } else {
            settings.ffmpeg
        };
        let src_str = source.to_string_lossy().into_owned();
        let dst_str = dst.to_string_lossy().into_owned();
        let args: Vec<String> = if is_video {
            vec![
                "-t".into(),
                "3".into(),
                "-i".into(),
                src_str,
                "-vf".into(),
                "fps=8,scale='min(360,iw)':-2:flags=lanczos".into(),
                "-c:v".into(),
                "libwebp_anim".into(),
                "-loop".into(),
                "0".into(),
                "-q:v".into(),
                "55".into(),
                "-an".into(),
                dst_str,
            ]
        } else if is_audio {
            vec![
                "-i".into(),
                src_str,
                "-filter_complex".into(),
                "showwavespic=s=480x140:split_channels=0:colors=0xE8913A".into(),
                "-frames:v".into(),
                "1".into(),
                dst_str,
            ]
        } else {
            vec![
                "-i".into(),
                src_str,
                "-vf".into(),
                "scale='if(gt(iw,ih),min(360,iw),-2)':'if(gt(iw,ih),-2,min(360,ih))'".into(),
                "-q:v".into(),
                "5".into(),
                dst_str,
            ]
        };
        let _ = run_ffmpeg_wait(&ffmpeg, &args, std::time::Duration::from_secs(120));
        dst.exists().then_some(dst)
    }

    /// Промпт/описание файла (`MetaAsync`, Gallery.cs:55–103):
    /// sidecar → PNG tEXt → MP4 (ffmetadata) → takes.json → сравнения → голоса.
    #[must_use]
    pub fn gallery_meta(&self, path: &str) -> Option<(String, String)> {
        let source = Path::new(path);
        if !source.is_file() {
            return None;
        }
        let settings = self.settings_lock().clone();
        if let Some(text) = sidecar_text(source) {
            return Some((text, "файл описания рядом".to_owned()));
        }
        let ext_lower = source
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext_lower == "png" {
            if let Some(chunks) = png_text_chunks(source) {
                if let Some(graph) = chunks.get("prompt") {
                    if let Some(prompt) = prompt_from_graph(graph) {
                        return Some((prompt, "вшит в PNG (ComfyUI)".to_owned()));
                    }
                }
                if let Some(params) = chunks.get("parameters") {
                    return Some((params.clone(), "вшит в PNG".to_owned()));
                }
            }
        }
        if ext_lower == "mp4" || ext_lower == "webm" {
            if let Some(prompt) = mp4_meta_prompt(&settings, source) {
                return Some((prompt, "вшит в видео (ComfyUI)".to_owned()));
            }
        }
        if let Some(text) = takes_meta(source) {
            return Some((text, "takes.json озвучки".to_owned()));
        }
        for doc in self.review_documents() {
            let Some(pairs) = doc.get("pairs").and_then(Value::as_array) else {
                continue;
            };
            for pair in pairs {
                for side in ["a", "b"] {
                    let Some(item) = pair.get(side) else { continue };
                    if item
                        .get("path")
                        .and_then(Value::as_str)
                        .is_some_and(|p| norm_path_key(Path::new(p)) == norm_path_key(source))
                    {
                        let label = item.get("label").and_then(Value::as_str).unwrap_or("");
                        let note = pair.get("note").and_then(Value::as_str).unwrap_or("");
                        let instr = item
                            .get("voice")
                            .and_then(|v| v.get("instruct"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let mut text = format!("{label}\n{note}");
                        if !instr.is_empty() {
                            let _ = write!(text, "\n\nОписание голоса: {instr}");
                        }
                        return Some((
                            text.trim().to_owned(),
                            format!(
                                "сравнение «{}»",
                                doc.get("title").and_then(Value::as_str).unwrap_or("")
                            ),
                        ));
                    }
                }
            }
        }
        for (_, voice) in self.voices_list() {
            if !voice.sample.is_empty()
                && norm_path_key(Path::new(&voice.sample)) == norm_path_key(source)
            {
                let mut text = format!("Голос «{}»", voice.name);
                if !voice.instruct.is_empty() {
                    let _ = write!(text, "\n\nОписание: {}", voice.instruct);
                }
                return Some((text, "библиотека голосов".to_owned()));
            }
        }
        None
    }

    /// Галерея файлов output (`Library`, Dashboard.cs:633–670) со штампами и
    /// сроками плана Keep (битый реестр — план пуст, как C# catch): видимые медиа
    /// по mtime desc (Shown=3000), промпт/рецепт — из истории runs.
    #[must_use]
    pub fn library(&self) -> Vec<Value> {
        const MEDIA_EXTS: [&str; 9] = [
            ".png", ".jpg", ".jpeg", ".webp", ".mp4", ".webm", ".wav", ".mp3", ".glb",
        ];
        let settings = self.settings_lock().clone();
        let meta = Self::library_meta(&settings);
        let output_root = settings.output_root();
        if !output_root.exists() {
            return Vec::new();
        }
        let mut found: Vec<PathBuf> = Vec::new();
        collect_library_files(&output_root, &output_root, &MEDIA_EXTS, &mut found);
        found.sort_by(|a, b| {
            let modified = |p: &Path| {
                p.metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
            };
            modified(b).cmp(&modified(a))
        });
        found.truncate(3000);
        // Штампы/сроки из плана Keep (битый реестр — план пуст, как C# catch).
        let keep_plan = self.keep_plan().unwrap_or_default();
        let now_secs = unix_now();
        found
            .into_iter()
            .map(|path| {
                let keep_item = keep_plan.get(&norm_path_key(&path));
                let due_days = keep_item
                    .and_then(|item| item.due_at.as_deref())
                    .and_then(studio_core::keep::parse_iso_secs)
                    .map(|due| days_rounded_tenth(due - now_secs));
                let rel = path
                    .strip_prefix(&output_root)
                    .unwrap_or(&path)
                    .to_path_buf();
                let parts: Vec<String> = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                let kind = parts.first().cloned().unwrap_or_default();
                let is_audio = kind == "Audio" && parts.len() > 3;
                let topic_parts: Vec<String> = if parts.len() > 2 {
                    let end = parts.len() - 1 - usize::from(is_audio);
                    parts[1..end].to_vec()
                } else {
                    Vec::new()
                };
                let topic = topic_parts.join("/");
                let (prompt, recipe) = meta
                    .get(&path.to_string_lossy().into_owned())
                    .cloned()
                    .unwrap_or_else(|| (String::new(), String::new()));
                let size_kb = path.metadata().map_or(0, |m| m.len() / 1024);
                let modified = path
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let dir = if topic_parts.is_empty() {
                    serde_json::Value::Null
                } else {
                    let mut dir = output_root.join(&kind);
                    for part in &topic_parts {
                        dir = dir.join(part);
                    }
                    serde_json::json!(dir.to_string_lossy())
                };
                serde_json::json!({
                    "path": path.to_string_lossy(),
                    "name": path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                    "kind": kind,
                    "topic": topic,
                    "sizeKb": size_kb,
                    "dir": dir,
                    "time": iso_at_systemtime(modified),
                    "prompt": prompt,
                    "recipe": recipe,
                    "keep": keep_item.is_some_and(|item| item.kept),
                    "dueDays": due_days.map_or(serde_json::Value::Null, |days| serde_json::json!(days)),
                })
            })
            .collect()
    }

    /// Загруженный файл в `runs\uploads\<stamp>_<name>` (Dashboard.cs:366–373).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — запись не удалась.
    pub fn save_upload(&self, name: &str, bytes: &[u8]) -> Result<PathBuf, ApiError> {
        let dir = self.settings_lock().runs_dir().join("uploads");
        std::fs::create_dir_all(&dir).map_err(|e| queue_io(&dir, e))?;
        let safe_name = Path::new(name).file_name().map_or_else(
            || "image.png".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let stamp: String = now_iso().chars().filter(char::is_ascii_digit).collect();
        let dst = dir.join(format!("{stamp}_{safe_name}"));
        std::fs::write(&dst, bytes).map_err(|e| queue_io(&dst, e))?;
        Ok(dst)
    }

    /// Цель для «открыть в Проводнике» разрешена (Dashboard.cs:361–364):
    /// внутри output-корней, или файл запросов «Сравнить»/голосов своих библиотек.
    #[must_use]
    pub fn open_allowed(&self, path: &str) -> bool {
        let settings = self.settings_lock().clone();
        let roots = projects::roots(&settings, &self.registry_lock());
        let full = studio_core::sandbox::full_path(path);
        roots
            .iter()
            .any(|root| studio_core::sandbox::under(root, &full))
            || self.review_allows(path)
            || self.voice_allows(path)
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
        let dir = self.settings_lock().data_dir().join("reviews");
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

    // ── Сравнения «Сравнить»: запись вердиктов (Reviews.cs Create/SetPair/
    // SetItem/Match/Decide/Reopen; ядро — studio_core::reviews) ──

    fn review_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.review_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn reviews_dir(&self) -> PathBuf {
        self.settings_lock().data_dir().join("reviews")
    }

    /// Путь карточки по id (Reviews.cs:143–147 `PathOf`): плохой id — отказ
    /// «плохой id» дословно (символы имени файла и `..` запрещены).
    fn review_path(&self, id: &str) -> Result<PathBuf, ApiError> {
        let bad = id.is_empty()
            || id.contains("..")
            || id.chars().any(|c| {
                c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            });
        if bad {
            return Err(ApiError::Review("плохой id".to_owned()));
        }
        Ok(self.reviews_dir().join(format!("{id}.json")))
    }

    fn review_load(&self, id: &str) -> Result<Value, ApiError> {
        let path = self.review_path(id)?;
        let text = std::fs::read_to_string(&path).map_err(|e| ApiError::Review(e.to_string()))?;
        let value: Value =
            serde_json::from_str(&text).map_err(|e| ApiError::Review(e.to_string()))?;
        if !value.is_object() {
            return Err(ApiError::Review(format!("карточка «{id}» — не объект")));
        }
        Ok(value)
    }

    /// Запись карточки через `.tmp` → rename (Reviews.cs:158–167; без `.bak`).
    fn review_save(&self, id: &str, doc: &Value) -> Result<(), ApiError> {
        let path = self.review_path(id)?;
        let dir = self.reviews_dir();
        std::fs::create_dir_all(&dir).map_err(|e| ApiError::Review(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string(doc).unwrap_or_default())
            .map_err(|e| ApiError::Review(e.to_string()))?;
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            ApiError::Review(e.to_string())
        })
    }

    /// Полный документ карточки для окна (`Resolve`, Reviews.cs:73–85):
    /// id из имени файла, `status ??= open`, элементам — id/file/kind.
    /// `file` — имя с `.json` или stem; файлы вне песочницы не проверяются
    /// здесь (показ — `review_allows`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — плохой id / файл не читается / не объект.
    pub fn review_detail(&self, file: &str) -> Result<Value, ApiError> {
        let id = file.strip_suffix(".json").unwrap_or(file);
        let _gate = self.review_lock();
        let mut doc = self.review_load(id)?;
        let Some(obj) = doc.as_object_mut() else {
            return Ok(doc);
        };
        obj.insert("id".to_owned(), serde_json::json!(id));
        obj.entry("status".to_owned())
            .or_insert(serde_json::json!("open"));
        let path = self.review_path(id)?;
        if !obj.contains_key("created") {
            if let Ok(meta) = path.metadata() {
                if let Ok(created) = meta.created() {
                    obj.insert(
                        "created".to_owned(),
                        serde_json::json!(iso_at_systemtime(created)),
                    );
                }
            }
        }
        resolve_review_items(&mut doc);
        Ok(doc)
    }

    /// Создать карточку (`Create`, Reviews.cs:114–141): валидация ядра,
    /// id — штамп+4 hex, status=open, created=now. Возвращает id.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — причина дословно из `studio_core::reviews`.
    pub fn review_create(&self, mut req: Value) -> Result<String, ApiError> {
        studio_core::reviews::validate_create(&mut req).map_err(ApiError::Review)?;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let stamp: String = now_iso().chars().filter(char::is_ascii_digit).collect();
        let rid = format!("{}-{:04x}", stamp, (now_ms & 0xffff) as u16);
        req["status"] = serde_json::json!("open");
        req["created"] = serde_json::json!(now_iso());
        if let Some(obj) = req.as_object_mut() {
            obj.remove("id");
        }
        let _gate = self.review_lock();
        self.review_save(&rid, &req)?;
        Ok(rid)
    }

    /// Оценка пары (`SetPair`): verdict/likeA/likeB/comment + ratedAt.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — причина дословно.
    pub fn review_set_pair(&self, file: &str, index: usize, body: &Value) -> Result<(), ApiError> {
        let id = file.strip_suffix(".json").unwrap_or(file);
        let _gate = self.review_lock();
        let mut doc = self.review_load(id)?;
        studio_core::reviews::set_pair(&mut doc, index, body, &now_iso())
            .map_err(ApiError::Review)?;
        self.review_save(id, &doc)
    }

    /// Оценка элемента набора (`SetItem`): rating/verdict/how/comment/tags.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — причина дословно.
    pub fn review_set_item(&self, file: &str, item_id: &str, body: &Value) -> Result<(), ApiError> {
        let id = file.strip_suffix(".json").unwrap_or(file);
        let _gate = self.review_lock();
        let mut doc = self.review_load(id)?;
        studio_core::reviews::set_item(&mut doc, item_id, body, &now_iso())
            .map_err(ApiError::Review)?;
        self.review_save(id, &doc)
    }

    /// Ответ викторины (`Match`): возвращает `{matches, ranking}`.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — причина дословно.
    pub fn review_match(&self, file: &str, body: &Value) -> Result<Value, ApiError> {
        let id = file.strip_suffix(".json").unwrap_or(file);
        let _gate = self.review_lock();
        let mut doc = self.review_load(id)?;
        let out = studio_core::reviews::apply_match(&mut doc, body, &now_iso())
            .map_err(ApiError::Review)?;
        self.review_save(id, &doc)?;
        Ok(out)
    }

    /// Итоговое решение (`Decide`): словарь по виду карточки, summary/tally.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — причина дословно.
    pub fn review_decide(&self, file: &str, body: &Value) -> Result<(), ApiError> {
        let id = file.strip_suffix(".json").unwrap_or(file);
        let _gate = self.review_lock();
        let mut doc = self.review_load(id)?;
        studio_core::reviews::decide(&mut doc, body, &now_iso()).map_err(ApiError::Review)?;
        self.review_save(id, &doc)
    }

    /// Вернуть в работу (`Reopen`): status=open.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — карточка не читается.
    pub fn review_reopen(&self, file: &str) -> Result<(), ApiError> {
        let id = file.strip_suffix(".json").unwrap_or(file);
        let _gate = self.review_lock();
        let mut doc = self.review_load(id)?;
        doc["status"] = serde_json::json!("open");
        self.review_save(id, &doc)
    }

    /// Файлы проекта урока: *.cs без bin/obj, Program.cs первым, макс. 12
    /// (`Lesson.ProjectFiles`, Lesson.cs:29-40). Ссылки не обходим; табуляция → 4 пробела.
    #[must_use]
    pub fn lesson_project_files(&self, dir: Option<&Path>) -> Vec<studio_core::lesson::SourceFile> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let Ok(file_type) = entry.file_type() else {
                    continue;
                };
                if file_type.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if file_type.is_dir() {
                    walk(&path, out);
                } else if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("cs"))
                {
                    out.push(path);
                }
            }
        }
        let Some(dir) = dir.filter(|dir| dir.is_dir()) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = Vec::new();
        walk(dir, &mut files);
        files.retain(|path| {
            path.strip_prefix(dir).is_ok_and(|rel| {
                !rel.components()
                    .any(|segment| matches!(segment.as_os_str().to_str(), Some("bin" | "obj")))
            })
        });
        files.sort_by(|a, b| {
            let a_program = a
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Program.cs"));
            let b_program = b
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("Program.cs"));
            b_program.cmp(&a_program).then_with(|| {
                a.to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.to_string_lossy().to_lowercase())
            })
        });
        files.truncate(12);
        files
            .iter()
            .map(|path| {
                let rel = path
                    .strip_prefix(dir)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let text = std::fs::read(path)
                    .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                    .unwrap_or_default();
                let lines = text
                    .lines()
                    .map(|line| line.replace('\t', "    ").trim_end().to_string())
                    .collect();
                studio_core::lesson::SourceFile { rel, lines }
            })
            .collect()
    }

    // ── Песочница Lab: кандидаты промптов, promote/rollback (Lab.cs) ──

    fn lab_root(&self) -> PathBuf {
        self.settings_lock().data_dir().join("labs")
    }

    /// Кандидаты в `labs\\prompts\\*.v*.md` (`Lab.Candidates`, Lab.cs:20–29):
    /// порядок — цель (Ordinal), затем номер версии.
    #[must_use]
    pub fn lab_candidates(&self) -> Vec<studio_core::lab::Candidate> {
        let dir = self.lab_root().join("prompts");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut candidates: Vec<studio_core::lab::Candidate> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                path.is_file()
                    .then(|| studio_core::lab::parse_candidate(&path))
                    .flatten()
            })
            .collect();
        candidates.sort_by(|a, b| {
            a.target
                .cmp(&b.target)
                .then_with(|| a.version.cmp(&b.version))
        });
        candidates
    }

    /// Эталонные кейсы (`Lab.Cases`, Lab.cs:76–87): нет файла или битый — пусто.
    #[must_use]
    pub fn lab_cases(&self) -> Vec<Value> {
        let path = self.lab_root().join("cases.json");
        std::fs::read_to_string(&path)
            .map_or_else(|_| Vec::new(), |text| studio_core::lab::parse_cases(&text))
    }

    /// Куда писать кандидата (`Lab.TargetPath`, Lab.cs:44–62) — порядок как у генерации.
    #[must_use]
    pub fn lab_target_path(&self, target: &str, project_id: Option<&str>) -> Option<PathBuf> {
        fn project_prompt(
            project: &studio_core::projects::Project,
            target: &str,
        ) -> Option<PathBuf> {
            if project.prompts_dir.is_empty() {
                return None;
            }
            let file = Path::new(&project.prompts_dir).join(target);
            file.exists().then_some(file)
        }
        let settings = self.settings_lock().clone();
        let registry = self.registry_lock();
        let project = match project_id {
            Some(id) => projects::find(&registry, id),
            None => projects::find(&registry, projects::active_id(&registry)),
        };
        if let Some(project) = project {
            if let Some(found) = project_prompt(project, target) {
                return Some(found);
            }
        }
        let direct = settings.data_dir().join("prompts").join(target);
        if direct.exists() {
            return Some(direct);
        }
        for recipe in &self.recipes {
            if recipe.plugin_dir.is_none() {
                continue;
            }
            for prompt in [
                recipe.prompt.as_deref(),
                recipe.prompt_with_image.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                if Path::new(prompt).file_name().and_then(|n| n.to_str()) == Some(target) {
                    let resolved = resolve_recipe_path(prompt, &recipe_base(recipe, &settings));
                    if resolved.exists() {
                        return Some(resolved);
                    }
                }
            }
        }
        let owners: Vec<PathBuf> = registry
            .projects
            .iter()
            .filter_map(|project| project_prompt(project, target))
            .collect();
        if owners.len() == 1 {
            owners.into_iter().next()
        } else {
            None
        }
    }

    /// Счёт кандидата по карточкам (`Lab.Tally`, Lab.cs:167–184).
    #[must_use]
    pub fn lab_tally(&self, cand: &str) -> studio_core::lab::Tally {
        studio_core::lab::tally(&self.review_documents(), cand)
    }

    /// Метка бэкапа `yyyyMMdd-HHmmss` из `now_iso` (как штамп C# в Lab.cs:221).
    fn lab_stamp() -> String {
        let digits: String = now_iso().chars().filter(char::is_ascii_digit).collect();
        if digits.len() >= 14 {
            format!("{}-{}", &digits[..8], &digits[8..14])
        } else {
            digits
        }
    }

    /// Закрепить кандидата (`Lab.Promote`, Lab.cs:188–232): прежняя цель — в
    /// `labs\\backups`, строка — в `labs\\history\\promote.log` с SHA-256 обеих сторон.
    ///
    /// # Errors
    ///
    /// Текстом C# (`ArgumentException`): нет кандидата / нет цели / чтение и запись
    /// файлов не удались. Отказы по вердикту — не ошибка, а `LabPromoteOutcome::Refused`.
    #[allow(clippy::too_many_lines)] // Дословный порт Lab.Promote (Lab.cs:188–232): проверки вердикта/проекта/SHA — паритет.
    pub fn lab_promote(&self, cand: &str) -> Result<LabPromoteOutcome, String> {
        let candidates = self.lab_candidates();
        let Some(candidate) = candidates.iter().find(|c| c.name == cand).cloned() else {
            return Err(format!("нет кандидата «{cand}»"));
        };
        let tally = self.lab_tally(&candidate.name);
        if tally.b <= tally.a || tally.b == 0 {
            return Ok(LabPromoteOutcome::Refused {
                tally,
                reason: LabRefusal::NotWinning,
            });
        }
        let docs = self.review_documents();
        let cards: Vec<&Value> = docs
            .iter()
            .filter(|doc| {
                doc.get("lab")
                    .and_then(|lab| lab.get("candidate"))
                    .and_then(Value::as_str)
                    == Some(candidate.name.as_str())
            })
            .collect();
        let distinct = |values: Vec<&str>| -> Vec<String> {
            let mut out: Vec<String> = Vec::new();
            for value in values {
                if !out.iter().any(|seen| seen.eq_ignore_ascii_case(value)) {
                    out.push(value.to_owned());
                }
            }
            out
        };
        let rated_projects = distinct(
            cards
                .iter()
                .filter_map(|card| {
                    card.get("lab")
                        .and_then(|lab| lab.get("project"))
                        .and_then(Value::as_str)
                        .filter(|project| !project.is_empty())
                })
                .collect(),
        );
        if rated_projects.len() > 1 {
            return Ok(LabPromoteOutcome::Refused {
                tally,
                reason: LabRefusal::MultiProject(rated_projects),
            });
        }
        let target_opt = self.lab_target_path(
            &candidate.target,
            rated_projects.first().map(String::as_str),
        );
        let Some(target) = target_opt else {
            return Err(format!(
                "нет цели «{}» — проверь папки промптов проектов, data\\\\prompts и папки плагинов",
                candidate.target
            ));
        };
        let cand_bytes = std::fs::read(&candidate.path).map_err(|err| err.to_string())?;
        let sha = studio_core::lab::sha256_hex(&cand_bytes);
        let rated = distinct(
            cards
                .iter()
                .filter_map(|card| {
                    card.get("lab")
                        .and_then(|lab| lab.get("sha256"))
                        .and_then(Value::as_str)
                })
                .collect(),
        );
        if !rated.is_empty() && !rated.iter().any(|seen| seen.eq_ignore_ascii_case(&sha)) {
            return Ok(LabPromoteOutcome::Refused {
                tally,
                reason: LabRefusal::Changed {
                    was: rated[0].clone(),
                    now: sha,
                },
            });
        }
        let root = self.lab_root();
        let backup_dir = root.join("backups");
        std::fs::create_dir_all(&backup_dir).map_err(|err| err.to_string())?;
        let target_sha_before = if target.exists() {
            let bytes = std::fs::read(&target).map_err(|err| err.to_string())?;
            Some(studio_core::lab::sha256_hex(&bytes))
        } else {
            None
        };
        if target.exists() {
            let backup = backup_dir.join(format!("{}.{}.bak", candidate.target, Self::lab_stamp()));
            if backup.exists() {
                return Err(format!("бэкап уже существует: {}", backup.display()));
            }
            std::fs::copy(&target, &backup).map_err(|err| err.to_string())?;
        }
        std::fs::copy(&candidate.path, &target).map_err(|err| err.to_string())?;
        let history_dir = root.join("history");
        std::fs::create_dir_all(&history_dir).map_err(|err| err.to_string())?;
        let record = serde_json::json!({
            "at": now_iso(),
            "candidate": candidate.name,
            "to": target.to_string_lossy(),
            "a": tally.a,
            "b": tally.b,
            "equal": tally.equal,
            "bothBad": tally.bad,
            "candidateSha256": sha,
            "candidateBytes": cand_bytes.len(),
            "targetSha256Before": target_sha_before,
        });
        let log_path = history_dir.join("promote.log");
        let mut text = std::fs::read_to_string(&log_path).unwrap_or_default();
        text.push_str(&record.to_string());
        text.push('\n');
        std::fs::write(&log_path, text).map_err(|err| err.to_string())?;
        Ok(LabPromoteOutcome::Promoted {
            tally,
            candidate: candidate.path,
            target,
            sha256: sha,
        })
    }

    /// Последние строки `promote.log` (`Lab.List`, Lab.cs:101–106) — для CLI.
    #[must_use]
    pub fn lab_history_tail(&self) -> Vec<String> {
        let log = self.lab_root().join("history").join("promote.log");
        let Ok(text) = std::fs::read_to_string(&log) else {
            return Vec::new();
        };
        let lines: Vec<&str> = text.lines().collect();
        let start = lines.len().saturating_sub(10);
        lines[start..]
            .iter()
            .map(|line| (*line).to_owned())
            .collect()
    }

    /// Откат промпта к последнему бэкапу (`Lab.Rollback`, Lab.cs:236–261).
    /// Возвращает `(файл бэкапа, цель)`.
    ///
    /// # Errors
    ///
    /// Текстом C# (`ArgumentException`): имя пусто/некорректно, цель вне песочницы
    /// записи, бэкапа нет, копирование не удалось.
    pub fn lab_rollback(&self, cand: &str) -> Result<(PathBuf, PathBuf), String> {
        let target_name = self
            .lab_candidates()
            .iter()
            .find(|c| c.name == cand)
            .map_or_else(
                || {
                    Path::new(cand)
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
                },
                |c| c.target.clone(),
            );
        if target_name.is_empty() {
            return Err("не указано имя кандидата — ais lab list".to_string());
        }
        if target_name.contains(['*', '?']) {
            return Err(format!("некорректное имя «{cand}»"));
        }
        let settings = self.settings_lock().clone();
        let target = self
            .lab_target_path(&target_name, None)
            .unwrap_or_else(|| settings.data_dir().join("prompts").join(&target_name));
        // Песочница записи: цель — только data\\\\prompts или папка плагина (Lab.cs:242–250).
        let target_lossy = target.to_string_lossy();
        let full = studio_core::sandbox::full_path(&target_lossy);
        let under_root = |root: &Path| -> bool {
            let full_key = norm_path_key(&full);
            let root_key = norm_path_key(root);
            full_key.len() > root_key.len()
                && full_key.starts_with(&root_key)
                && full_key.as_bytes()[root_key.len()] == b'\\'
        };
        let in_prompts = under_root(&settings.data_dir().join("prompts"));
        let in_plugin = self
            .recipes
            .iter()
            .filter_map(|r| r.plugin_dir.as_deref())
            .any(|dir| under_root(&studio_core::sandbox::full_path(dir)));
        if !in_prompts && !in_plugin {
            return Err(format!(
                "откат «{cand}»: цель «{target_name}» вне data\\\\prompts и папок плагинов"
            ));
        }
        let backup_dir = self.lab_root().join("backups");
        let prefix = format!("{target_name}.");
        let mut names: Vec<PathBuf> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&backup_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let file_name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                if file_name.starts_with(&prefix)
                    && file_name.to_ascii_lowercase().ends_with(".bak")
                {
                    names.push(path);
                }
            }
        }
        // Метка фиксированной ширины: сортировка имён по убыванию = последняя первой.
        names.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
        let Some(latest) = names.into_iter().next() else {
            return Err(format!(
                "нет бэкапа «{target_name}» в data\\\\labs\\backups"
            ));
        };
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        std::fs::copy(&latest, &target).map_err(|err| err.to_string())?;
        Ok((latest, target))
    }

    // ── Refine3D: «Доработать» готовый GLB (Refine.cs) ──

    /// Информация о готовом GLB для окна доработки (`Refine3D.Info`, Refine.cs:28–78):
    /// валидация (только существующий .glb внутри output), концепт/raw из inputs,
    /// отчёт Blender, промпт прошлого запуска из runs, советы по цифрам.
    /// Ошибки — объектом {error} с текстом C# (эндпоинт всегда 200, как в Dashboard).
    #[must_use]
    #[allow(clippy::too_many_lines)] // Дословный порт Refine3D.Info (Refine.cs:28–78): сборка ответа по частям — паритет полей.
    pub fn refine_info(&self, glb: &str) -> Value {
        let error = |text: &str| serde_json::json!({ "error": text });
        let settings = self.settings_lock().clone();
        let Some(recipe) = self
            .recipes
            .iter()
            .find(|r| r.engine == Engine::Mesh)
            .cloned()
        else {
            return error("нет рецепта 3D");
        };
        if glb.trim().is_empty() {
            return error("Не указан файл модели");
        }
        let full = studio_core::sandbox::full_path(glb);
        let output_root = settings.output_root();
        let root_str = output_root.to_string_lossy().into_owned();
        let valid_glb = full.to_string_lossy().to_lowercase().ends_with(".glb");
        if !studio_core::sandbox::under(&root_str, &full) || !full.exists() || !valid_glb {
            return error("Доработать можно только GLB из output");
        }
        let dir = full
            .parent()
            .map_or_else(|| settings.data_dir(), Path::to_path_buf);
        let stem = full
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let inputs = dir.join("inputs");
        let concept = {
            let named = inputs.join(format!("{stem}_concept.png"));
            if named.exists() {
                Some(named)
            } else {
                let mut found: Vec<PathBuf> = std::fs::read_dir(&inputs)
                    .map(|entries| {
                        entries
                            .flatten()
                            .map(|entry| entry.path())
                            .filter(|path| {
                                path.file_name().is_some_and(|name| {
                                    name.to_string_lossy()
                                        .starts_with(&format!("{stem}_source."))
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                found.sort();
                found.into_iter().next()
            }
        };
        let raw_path = inputs.join(format!("{stem}_raw.glb"));
        let raw = raw_path.exists().then_some(raw_path);
        let report_path = dir.join(format!("_{stem}.json"));
        let report: Value = std::fs::read_to_string(&report_path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        let max_tris = report
            .get("budget")
            .and_then(|budget| budget.get("max_tris"))
            .and_then(Value::as_i64);
        let tris = report.get("tris").and_then(Value::as_i64);
        let level_pairs: Vec<(String, i64)> = recipe
            .levels
            .iter()
            .map(|(key, level)| (key.clone(), i64::from(level.faces)))
            .collect();
        let level = studio_core::refine::level_of(max_tris, &level_pairs);
        let dim = |key: &str| {
            report
                .get("dims_m")
                .and_then(|dims| dims.get(key))
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
        };
        let size_cm =
            (dim("width").max(dim("depth")).max(dim("height")) * 100.0 * 10.0).round() / 10.0;
        // Промпт прошлого запуска: runs от новых к старым, совпадение по файлу (Refine.cs:50–60).
        let prompt = {
            let mut files: Vec<PathBuf> = std::fs::read_dir(settings.runs_dir())
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
                        .collect()
                })
                .unwrap_or_default();
            files.sort_by_key(|path| {
                std::cmp::Reverse(
                    path.metadata()
                        .and_then(|meta| meta.modified())
                        .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
                )
            });
            let mut found_prompt: Option<String> = None;
            for file in files {
                let Ok(text) = std::fs::read_to_string(&file) else {
                    continue;
                };
                let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                let hit = doc
                    .get("files")
                    .and_then(Value::as_array)
                    .is_some_and(|files| {
                        files.iter().any(|entry| match entry {
                            Value::String(text) => {
                                norm_path_key(Path::new(text)) == norm_path_key(&full)
                            }
                            _ => false,
                        })
                    });
                if hit {
                    found_prompt = doc.get("prompt").and_then(Value::as_str).map(|prompt| {
                        prompt
                            .split("\n\n3D: ")
                            .next()
                            .unwrap_or(prompt)
                            .trim()
                            .to_string()
                    });
                    break;
                }
            }
            found_prompt
        };
        let warnings: Vec<String> = report
            .get("warnings")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|warning| match warning {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let concept_str = concept
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned());
        let last_level = recipe.levels.keys().last().cloned();
        let advice = studio_core::refine::advice(&studio_core::refine::AdviceInput {
            size_cm,
            tris,
            max_tris,
            level: level.as_deref(),
            last_level: last_level.as_deref(),
            warnings: &warnings,
            concept: concept_str.as_deref(),
            prompt: prompt.as_deref(),
        });
        let kind_folder = match recipe.kind {
            studio_core::Kind::Images => "Images",
            studio_core::Kind::Videos => "Videos",
            studio_core::Kind::Audio => "Audio",
            studio_core::Kind::ThreeD => "3d",
            studio_core::Kind::Text => "Text",
        };
        let topic = match dir.strip_prefix(output_root.join(kind_folder)) {
            Ok(rel) => {
                let text = rel.to_string_lossy().replace('\\', "/");
                if text.is_empty() {
                    // GLB напрямую в папке вида: C# GetRelativePath даёт «.» (Refine.cs:70).
                    Some(".".to_string())
                } else {
                    Some(text)
                }
            }
            Err(_) => None,
        };
        let mut obj = Map::new();
        obj.insert(
            "path".to_string(),
            Value::String(full.to_string_lossy().into_owned()),
        );
        obj.insert(
            "name".to_string(),
            Value::String(studio_core::refine::title_from_stem(&stem)),
        );
        obj.insert(
            "topic".to_string(),
            topic.map_or(Value::Null, Value::String),
        );
        obj.insert(
            "prompt".to_string(),
            prompt.map_or(Value::Null, Value::String),
        );
        obj.insert(
            "concept".to_string(),
            concept_str.clone().map_or(Value::Null, Value::String),
        );
        obj.insert(
            "fromImage".to_string(),
            Value::Bool(
                concept_str
                    .as_deref()
                    .is_some_and(|concept| concept.to_lowercase().contains("_source.")),
            ),
        );
        obj.insert(
            "raw".to_string(),
            raw.map_or(Value::Null, |path| {
                Value::String(path.to_string_lossy().into_owned())
            }),
        );
        obj.insert(
            "level".to_string(),
            level.map_or(Value::Null, Value::String),
        );
        obj.insert(
            "sizeCm".to_string(),
            if size_cm > 0.0 {
                serde_json::json!(size_cm)
            } else {
                Value::Null
            },
        );
        obj.insert(
            "tris".to_string(),
            tris.map_or(Value::Null, |value| serde_json::json!(value)),
        );
        obj.insert(
            "fixes".to_string(),
            Value::Array(
                studio_core::refine::FIXES
                    .iter()
                    .map(|(id, label, text)| {
                        serde_json::json!({ "id": id, "label": label, "text": text })
                    })
                    .collect(),
            ),
        );
        obj.insert(
            "advice".to_string(),
            Value::Array(
                advice
                    .iter()
                    .map(|item| Value::String(item.clone()))
                    .collect(),
            ),
        );
        Value::Object(obj)
    }

    /// Постановка задачи доработки (`POST /api/refine`, Dashboard.cs:310–355):
    /// ветки look (правки вида) / mesh (детализация) / size (только размер по сырому GLB).
    #[must_use]
    #[allow(clippy::too_many_lines)] // Дословный порт блока /api/refine (Dashboard.cs:310–355): ветки look/mesh/size.
    pub fn refine_task(&self, body: &Map<String, Value>) -> RefineOutcome {
        let mut outcome = RefineOutcome {
            how: None,
            id: None,
            error: None,
        };
        let path = body
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let info = self.refine_info(&path);
        if let Some(err) = info.get("error").and_then(Value::as_str) {
            outcome.error = Some(err.to_string());
            return outcome;
        }
        let Some(recipe) = self
            .recipes
            .iter()
            .find(|r| r.engine == Engine::Mesh)
            .cloned()
        else {
            outcome.error = Some("нет рецепта 3D".to_string());
            return outcome;
        };
        let text_of = |key: &str| info.get(key).and_then(Value::as_str).map(ToOwned::to_owned);
        let remark = body
            .get("remark")
            .and_then(Value::as_str)
            .map_or("", str::trim)
            .to_string();
        let fixes: Vec<String> = body
            .get("fixes")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let detail = body
            .get("detail")
            .and_then(Value::as_str)
            .filter(|d| !d.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| text_of("level"));
        let size = body.get("sizeCm").and_then(Value::as_f64);
        let obj_name = text_of("name").unwrap_or_default();
        let mut task = Map::new();
        task.insert("recipe".to_string(), Value::String(recipe.key));
        task.insert(
            "topic".to_string(),
            info.get("topic").cloned().unwrap_or(Value::Null),
        );
        task.insert(
            "group".to_string(),
            Value::String("3D доработка".to_string()),
        );
        task.insert(
            "detail".to_string(),
            detail.clone().map_or(Value::Null, Value::String),
        );
        task.insert(
            "sizeCm".to_string(),
            size.or_else(|| info.get("sizeCm").and_then(Value::as_f64))
                .map_or(Value::Null, |value| serde_json::json!(value)),
        );
        task.insert("mode".to_string(), Value::String("raw".to_string()));
        // Промпт прошлого раза едет дальше (Dashboard.cs:328–329).
        let prompt_text = text_of("prompt")
            .filter(|prompt| !prompt.is_empty())
            .unwrap_or_else(|| format!("Название: {obj_name}"));
        task.insert("text".to_string(), Value::String(prompt_text));
        let info_level = text_of("level");
        if !remark.is_empty() || !fixes.is_empty() {
            outcome.how = Some("look".to_string());
            if info.get("fromImage").and_then(Value::as_bool) == Some(true) {
                outcome.error = Some(
                    "Модель сделана по твоей картинке — словами её не поправить: замени картинку в «Создать» или поменяй детализацию и размер."
                        .to_string(),
                );
            }
            let composed = studio_core::refine::compose(
                &obj_name,
                text_of("prompt").as_deref(),
                &remark,
                &fixes,
            );
            task.insert("text".to_string(), Value::String(composed));
            task.insert("refine".to_string(), Value::Bool(true));
            task.insert("mode".to_string(), Value::String("auto".to_string()));
        } else if detail != info_level {
            outcome.how = Some("mesh".to_string());
            match text_of("concept") {
                Some(concept) => {
                    task.insert("image".to_string(), Value::String(concept));
                }
                None => {
                    outcome.error = Some(
                        "Нет картинки-концепта прошлой модели в inputs — опиши правку словами."
                            .to_string(),
                    );
                }
            }
        } else if size.is_some() {
            outcome.how = Some("size".to_string());
            match text_of("raw") {
                Some(raw) => {
                    task.insert("rawMesh".to_string(), Value::String(raw));
                    if let Some(concept) = text_of("concept") {
                        task.insert("image".to_string(), Value::String(concept));
                    }
                }
                None => {
                    outcome.error = Some(
                        "Нет сырого GLB прошлой модели в inputs — размер поменяется только с новой моделью."
                            .to_string(),
                    );
                }
            }
        } else {
            outcome.error = Some(
                "Нечего менять: напиши, что исправить, выбери подсказку, детализацию или размер."
                    .to_string(),
            );
        }
        if outcome.error.is_none() {
            match self.enqueue(&task) {
                Ok(item) => outcome.id = Some(item.id),
                Err(err) => outcome.error = Some(err.to_string()),
            }
        }
        outcome
    }

    /// Файлы карточек разрешены к показу в окне даже вне output
    /// (Reviews.cs:364–389 `Allows`): сам файл или файл внутри папки из path.
    #[must_use]
    pub fn review_allows(&self, path: &str) -> bool {
        let Ok(full) = std::fs::canonicalize(path) else {
            // Путь ещё не существует (папка-файл) — сравниваем по полному пути без канона.
            let full = studio_core::sandbox::full_path(path);
            return self.review_allows_full(&full);
        };
        self.review_allows_full(&full)
    }

    fn review_allows_full(&self, full: &Path) -> bool {
        let dir = self.reviews_dir();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return false;
        };
        let same = |candidate: &str| -> bool {
            if candidate.is_empty() {
                return false;
            }
            let full_c = std::fs::canonicalize(candidate)
                .unwrap_or_else(|_| studio_core::sandbox::full_path(candidate));
            if full_c == full {
                return true;
            }
            full_c.is_dir()
                && full
                    .parent()
                    .is_some_and(|parent| parent == full_c.as_path())
        };
        for entry in entries.flatten() {
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let Some(pairs) = doc.get("pairs").and_then(Value::as_array) {
                for pair in pairs {
                    for side in ["a", "b"] {
                        if pair
                            .get(side)
                            .and_then(|s| s.get("path"))
                            .and_then(Value::as_str)
                            .is_some_and(same)
                        {
                            return true;
                        }
                    }
                }
            }
            if let Some(items) = doc.get("items").and_then(Value::as_array) {
                for item in items {
                    for key in ["path", "poster", "link", "file"] {
                        if item.get(key).and_then(Value::as_str).is_some_and(same) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Вычистить из открытых карточек записи удалённых файлов
    /// (Reviews.cs:394–441 `Prune`): done не правим; пустая карточка удаляется.
    ///
    /// # Errors
    ///
    /// [`ApiError::Review`] — запись карточки не удалась.
    pub fn review_prune(&self, deleted_files: &[String]) -> Result<(), ApiError> {
        let gone: Vec<PathBuf> = deleted_files
            .iter()
            .map(|f| studio_core::sandbox::full_path(f))
            .collect();
        if gone.is_empty() {
            return Ok(());
        }
        let dir = self.reviews_dir();
        if !dir.exists() {
            return Ok(());
        }
        let _gate = self.review_lock();
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Ok(());
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(mut doc) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if doc.get("status").and_then(Value::as_str) == Some("done") {
                continue;
            }
            if !prune_review_doc(&mut doc, &gone) {
                continue;
            }
            let left = doc.get("pairs").and_then(Value::as_array).map_or_else(
                || {
                    doc.get("items")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len)
                },
                Vec::len,
            );
            let stem = path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            if left == 0 {
                let _ = std::fs::remove_file(&path);
            } else {
                self.review_save(&stem, &doc)?;
            }
        }
        Ok(())
    }

    // ── Голоса и словарь озвучки (Voices.cs / Dict.cs) ──

    fn dict_lock(&self) -> std::sync::MutexGuard<'_, ()> {
        self.dict_gate
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn voices_dir(&self) -> PathBuf {
        self.settings_lock().data_dir().join("voices")
    }

    fn voice_path(&self, id: &str) -> Result<PathBuf, ApiError> {
        let bad = id.is_empty()
            || id.contains("..")
            || id.chars().any(|c| {
                c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            });
        if bad {
            return Err(ApiError::Dict("плохой id голоса".to_owned()));
        }
        Ok(self.voices_dir().join(format!("{id}.json")))
    }

    /// Библиотека голосов (`Voices.List`): favorite сверху, внутри — по имени.
    /// Битые файлы пропускаются молча (C# `catch {}` в List).
    #[must_use]
    pub fn voices_list(&self) -> Vec<(String, studio_core::voices::Voice)> {
        Self::voices_list_in(&self.voices_dir())
    }

    /// Список голосов из каталога без замков фасада (для `apply_voice` под
    /// уже взятым замком настроек в `build_job_for` — повторный lock deadlock'нулся бы).
    #[must_use]
    pub fn voices_list_in(dir: &Path) -> Vec<(String, studio_core::voices::Voice)> {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Vec::new();
        };
        let mut out: Vec<(String, studio_core::voices::Voice)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let id = path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(voice) = serde_json::from_str::<studio_core::voices::Voice>(&text) else {
                continue;
            };
            out.push((id, voice));
        }
        out.sort_by(|a, b| {
            b.1.favorite
                .unwrap_or(false)
                .cmp(&a.1.favorite.unwrap_or(false))
                .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
        });
        out
    }

    /// Голос по id или имени (`Voices.Find`).
    #[must_use]
    pub fn voice_find(&self, id_or_name: &str) -> Option<(String, studio_core::voices::Voice)> {
        let list = self.voices_list();
        studio_core::voices::find_voice(&list, id_or_name).cloned()
    }

    /// Добавить голос (`Voices.Add` + Dashboard `FindSame`): дубль по образцу или
    /// параметрам отдаёт существующий id (`existed=true`), новый — slug+`-xxxx`.
    /// Документ пишется как пришёл (поля C#), нормализуются только
    /// recipe/favorite/status/created и удаляется `id`.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — «у голоса нужно имя» дословно или ошибка диска.
    pub fn voice_add(&self, mut doc: Value) -> Result<(String, bool), ApiError> {
        let _gate = self.dict_lock();
        let voice: studio_core::voices::Voice =
            serde_json::from_value(doc.clone()).map_err(|e| ApiError::Dict(e.to_string()))?;
        studio_core::voices::validate_new_voice(&voice).map_err(ApiError::Dict)?;
        let list = self.voices_list();
        if let Some(existing) = studio_core::voices::find_same(&list, &voice) {
            return Ok((existing.to_owned(), true));
        }
        if doc
            .get("recipe")
            .and_then(Value::as_str)
            .is_none_or(|r| r.trim().is_empty())
        {
            doc["recipe"] = serde_json::json!("voice");
        }
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let id =
            studio_core::voices::slug_id(&voice.name, &format!("{:04x}", (nanos & 0xffff) as u16));
        if let Some(obj) = doc.as_object_mut() {
            obj.remove("id");
            obj.entry("created".to_owned())
                .or_insert(serde_json::json!(now_iso()));
            obj.entry("favorite".to_owned())
                .or_insert(serde_json::json!(true));
            obj.entry("status".to_owned())
                .or_insert(serde_json::json!("draft"));
        }
        let path = self.voice_path(&id)?;
        std::fs::create_dir_all(self.voices_dir()).map_err(|e| ApiError::Dict(e.to_string()))?;
        std::fs::write(&path, serde_json::to_string(&doc).unwrap_or_default())
            .map_err(|e| ApiError::Dict(e.to_string()))?;
        Ok((id, false))
    }

    /// Правка голоса из окна (`Voices.Update`): name/favorite/notes/stress/
    /// wishes/sample/status — что пришло, то и пишется (null — как в C#: `DeepClone` null).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — плохой id / файл не читается / запись не удалась.
    pub fn voice_update(&self, id: &str, body: &Value) -> Result<(), ApiError> {
        let _gate = self.dict_lock();
        let path = self.voice_path(id)?;
        let text = std::fs::read_to_string(&path).map_err(|e| ApiError::Dict(e.to_string()))?;
        let mut doc: Value =
            serde_json::from_str(&text).map_err(|e| ApiError::Dict(e.to_string()))?;
        for key in [
            "name", "favorite", "notes", "stress", "wishes", "sample", "status",
        ] {
            if let Some(value) = body.get(key) {
                doc[key] = value.clone();
            }
        }
        std::fs::write(&path, serde_json::to_string(&doc).unwrap_or_default())
            .map_err(|e| ApiError::Dict(e.to_string()))
    }

    /// Убрать голос из библиотеки. Отклонение от C#: там — Корзина Windows
    /// (`SendToRecycleBin`); здесь — удаление файла (нет VB `FileIO` в Rust без
    /// новых зависимостей): вернуть голос можно только пересозданием.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — плохой id / ошибка диска.
    pub fn voice_delete(&self, id: &str) -> Result<(), ApiError> {
        let _gate = self.dict_lock();
        let path = self.voice_path(id)?;
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| ApiError::Dict(e.to_string()))?;
        }
        Ok(())
    }

    /// Аргументы скрипта озвучки по голосу из библиотеки (`Voices.Args`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — голос не найден.
    pub fn voice_args(&self, id_or_name: &str) -> Result<Vec<String>, ApiError> {
        let _gate = self.dict_lock();
        let list = self.voices_list();
        let (_, voice) = studio_core::voices::find_voice(&list, id_or_name)
            .ok_or_else(|| ApiError::Dict(format!("нет голоса «{id_or_name}»")))?;
        Ok(studio_core::voices::voice_args(voice))
    }

    /// Образцы голосов можно слушать в окне, даже вне output (`Voices.Allows`).
    #[must_use]
    pub fn voice_allows(&self, path: &str) -> bool {
        let full = studio_core::sandbox::full_path(path);
        self.voices_list().iter().any(|(_, voice)| {
            !voice.sample.is_empty() && studio_core::sandbox::full_path(&voice.sample) == full
        })
    }

    fn dict_file(&self, kind: &str) -> PathBuf {
        let settings = self.settings_lock();
        let file = if kind == "replace" {
            "tts_replace.json".to_owned()
        } else {
            settings.stress_dict_file.clone()
        };
        Path::new(&settings.ai_root).join("tools").join(file)
    }

    #[allow(clippy::unused_self)]
    fn dict_load_file(&self, path: &Path) -> serde_json::Map<String, Value> {
        std::fs::read_to_string(path).map_or_else(
            |_| serde_json::Map::new(),
            |text| {
                serde_json::from_str::<Value>(&text)
                    .ok()
                    .and_then(|v| v.as_object().cloned())
                    .unwrap_or_default()
            },
        )
    }

    /// Словарь для показа (`Dict.List`): stress+replace, без `_`-ключей, сортировка.
    #[must_use]
    pub fn dict_list(&self) -> Value {
        let _gate = self.dict_lock();
        let clean = |kind: &str| -> Value {
            let map = self.dict_load_file(&self.dict_file(kind));
            let entries: Vec<(String, String)> = map
                .into_iter()
                .map(|(key, value)| {
                    let text = value
                        .as_str()
                        .map_or_else(|| value.to_string(), ToOwned::to_owned);
                    (key, text)
                })
                .collect();
            let cleaned = studio_core::dict::clean_list(&entries);
            Value::Object(
                cleaned
                    .into_iter()
                    .map(|(k, v)| (k, serde_json::json!(v)))
                    .collect(),
            )
        };
        serde_json::json!({ "stress": clean("stress"), "replace": clean("replace") })
    }

    /// Добавить/исправить слово (`Dict.Set`): валидация ядра, запись словаря
    /// через `.tmp` (`tts_prep.py` не прочитает недописанный файл).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — причина дословно C# или ошибка диска.
    pub fn dict_set(&self, kind: &str, word: &str, value: &str) -> Result<(), ApiError> {
        let (word, value) =
            studio_core::dict::validate_set(kind, word, value).map_err(ApiError::Dict)?;
        let _gate = self.dict_lock();
        let path = self.dict_file(kind);
        let mut map = self.dict_load_file(&path);
        map.insert(word, serde_json::json!(value));
        self.dict_save(&path, &Value::Object(map))
    }

    /// Удалить слово (`Dict.Delete`): `_`-ключи и отсутствующие — тихий no-op.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — ошибка записи.
    pub fn dict_delete(&self, kind: &str, word: &str) -> Result<(), ApiError> {
        if word.starts_with('_') {
            return Ok(());
        }
        let _gate = self.dict_lock();
        let path = self.dict_file(kind);
        let mut map = self.dict_load_file(&path);
        if map.remove(word).is_none() {
            return Ok(());
        }
        self.dict_save(&path, &Value::Object(map))
    }

    #[allow(clippy::unused_self)]
    fn dict_save(&self, path: &Path, doc: &Value) -> Result<(), ApiError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| ApiError::Dict(e.to_string()))?;
        }
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(doc).unwrap_or_default();
        std::fs::write(&tmp, text).map_err(|e| ApiError::Dict(e.to_string()))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            ApiError::Dict(e.to_string())
        })
    }

    /// Подготовка текста (`Dict.PrepareAsync`): прогнать через `tts_prep.py`
    /// (media-команда), вернуть {lines, risk, error}. Временный файл и
    /// `.prep.json` чистятся в любом исходе (finally в C#).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — каталог runs не создался / скрипт не запустился.
    pub fn dict_prepare(&self, text: &str, format: &str) -> Result<Value, ApiError> {
        let settings = self.settings_lock().clone();
        let runs_dir = settings.runs_dir();
        std::fs::create_dir_all(&runs_dir).map_err(|e| ApiError::Dict(e.to_string()))?;
        let stamp: String = now_iso().chars().filter(char::is_ascii_digit).collect();
        let millis = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_millis());
        let file = runs_dir.join(format!("_prep_{stamp}-{millis:03}.txt"));
        std::fs::write(&file, text).map_err(|e| ApiError::Dict(e.to_string()))?;
        let result = self.dict_prepare_run(&settings, &file, format, text);
        let prep_json = file.with_extension("prep.json");
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&prep_json);
        result
    }

    #[allow(clippy::unused_self)]
    fn dict_prepare_run(
        &self,
        settings: &Settings,
        file: &Path,
        format: &str,
        text: &str,
    ) -> Result<Value, ApiError> {
        let args = studio_media::tts::build_prep_command(
            &settings.tts_python(),
            Path::new(&settings.ai_root),
            file,
            format,
        );
        let mut command = std::process::Command::new(&args[0]);
        command
            .args(&args[1..])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|e| ApiError::Dict(format!("tts_prep.py не запустился: {e}")))?;
        let timeout =
            std::time::Duration::from_secs(studio_media::MediaConfig::default().tts_prep_timeout_s);
        let deadline = std::time::Instant::now() + timeout;
        let output = loop {
            match child.try_wait() {
                Ok(Some(_)) => {
                    break child
                        .wait_with_output()
                        .map_err(|e| ApiError::Dict(e.to_string()))?;
                }
                Ok(None) => {
                    if std::time::Instant::now() > deadline {
                        let _ = child.kill();
                        return Err(ApiError::Dict(format!(
                            "tts_prep.py не уложился в {} с — подготовка прервана",
                            timeout.as_secs()
                        )));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(err) => return Err(ApiError::Dict(err.to_string())),
            }
        };
        let prep_json_path = file.with_extension("prep.json");
        let card = std::fs::read_to_string(&prep_json_path)
            .ok()
            .and_then(|text_json| studio_media::tts::parse_prep_json(&text_json));
        let (lines, risk) = card.map_or_else(|| (Vec::new(), Vec::new()), |c| (c.lines, c.risk));
        let error_text = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let error = if lines.is_empty() && !text.trim().is_empty() {
            let detail = if error_text.is_empty() {
                "нет prep.json".to_owned()
            } else {
                error_text
            };
            Some(format!(
                "Подготовка не вышла: {detail}. Подробности — data\\\\logs\\tts.log."
            ))
        } else {
            None
        };
        Ok(serde_json::json!({
            "lines": lines,
            "risk": risk,
            "error": error,
        }))
    }

    // ── Восстановление Job (владелец очереди при Load) ──

    /// Восстановление Job из payload при `JobQueue::load` (Queue.cs:73/89 builder — C#
    /// передаёт `BuildJob`). Err → error-карточка (Queue.cs:106; parity-map:38,50).
    ///
    /// При старте до получения права записи на очередь вызывается
    /// `queue.load_snapshot(&|v| facade.restore(v))`.
    ///
    /// # Errors
    ///
    /// Err(причина) — отказ [`build_job`] (в т.ч. битый payload); причина уходит в
    /// error-карточку очереди (Queue.cs:106).
    pub fn restore(&self, payload: &Value) -> RestoreResult {
        let Some(obj) = payload.as_object() else {
            return Err("payload — не объект".to_string());
        };
        self.build_payload(obj).map_err(|e| e.to_string())
    }

    fn build_payload(&self, payload: &Map<String, Value>) -> Result<BuiltJob, BuildError> {
        let mut req = build_request_from_payload(payload);
        let expected = media_brief::prepare(payload, &mut req)?;
        let job = self.build_job_for(&req, payload.get("voiceId").and_then(Value::as_str))?;
        if let Some((kind, engine)) = expected
            && (job.recipe.kind != kind
                || job.recipe.engine != engine
                || job.topic != req.topic.as_deref().unwrap_or_default()
                || (engine == Engine::Comfy && job.recipe.workflow.is_none())
                || job.recipe.key == "seedvr2-upscale"
                || (engine == Engine::Tts && job.voice_instruct != req.voice))
        {
            return Err(BuildError::MediaBrief(format!(
                "Проверьте тему и рецепт {kind:?}/{engine:?}, граф и инструкцию голоса"
            )));
        }
        Ok(job)
    }

    /// Обычная постановка (`WebRun`, Program.cs:184): без права запуска — задача исполняема
    /// только по флагу запущенной очереди или как auto (см. [`Self::enqueue_inner`]).
    ///
    /// # Errors
    ///
    /// См. [`Self::enqueue_inner`].
    pub fn enqueue(&self, payload: &Map<String, Value>) -> Result<QueueItem, ApiError> {
        self.enqueue_inner(payload, None)
    }

    // ── Постановка (единая точка входа — BuildJob) ──

    /// Постановка задачи в очередь владельца: [`build_job`] (единая точка входа,
    /// parity-map.md:62 — проверки песочницы/лицензий внутри, фасад НЕ дублирует) →
    /// [`JobQueue::add`] (Queue.cs:146–152). Отказ `BuildJob` — ДО постановки: очередь
    /// владельца не засоряется (правило studio-queue AGENTS.md).
    ///
    /// «Start» НЕ принимается: фасад не запускает ничего (правило 4 CLAUDE.md). Флаг `auto`
    /// вычисляется как в C# `Enqueue` (Program.cs:191–192): `batch = recipe.Batch ||
    /// payload["enqueue"]`, `auto = start_now || !batch` (startNow=true — только `retry_item`,
    /// Program.cs:180–184). `auto` лишь помечает задачу для цикла
    /// владельца — фактический ▶ по-прежнему нажимает владелец.
    ///
    /// `payload` — как C# `JsonObject b` (Program.cs:186): неизвестные ключи сохраняются
    /// (C# `b.DeepClone()`), «start» удаляется (Program.cs:190).
    ///
    /// # Errors
    ///
    /// [`ApiError::Build`] — отказ [`build_job`] (текст дословно C#, parity-map:30–32);
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    fn enqueue_inner(
        &self,
        payload: &Map<String, Value>,
        retry_of: Option<&str>,
    ) -> Result<QueueItem, ApiError> {
        let start_now = retry_of.is_some();
        let receipt = if let Some(key) = payload.get("request_id") {
            use sha2::{Digest, Sha256};
            let key = key.as_str().ok_or(QueueError::InvalidRequestId)?;
            let mut original = Value::Object(payload.clone());
            original.sort_all_objects();
            let digest = format!("{:x}", Sha256::digest(original.to_string().as_bytes()));
            if let Some(existing) = self.queue.replay(key, &digest)? {
                return Ok(existing);
            }
            Some((key, digest))
        } else {
            None
        };
        // C# Enqueue (Program.cs:188): BuildJob — единая точка входа.
        let job = self.build_payload(payload)?;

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
        // Program.cs:191–192: batch/auto; startNow=true — только retry_item (владелец нажал «Повторить»).
        let batch = job.recipe.batch
            || (job.recipe.engine == Engine::Film && job.recipe.key == "ad")
            || p.get("enqueue").and_then(Value::as_bool).unwrap_or(false);
        let auto = start_now || !batch;
        // Program.cs:194: группа — payload (trim), иначе DefaultGroup (уроки — «Тема / Раздел»).
        let group_raw = p.get("group").and_then(Value::as_str).unwrap_or("");
        let group = nonempty(group_raw.trim()).map_or_else(|| default_group(&job), str::to_string);
        // Program.cs:195: mode — payload, иначе s.RewriteMode (конфиг, не хардкод).
        let mode = p
            .get("mode")
            .and_then(Value::as_str)
            .map_or_else(|| self.settings_lock().rewrite_mode.clone(), str::to_string);

        // Постановка через API очереди владельца (прямых записей queue.json из фасада нет).
        let mut item = QueueItem::new(
            String::new(),
            Some(job),
            mode,
            Value::Object(p),
            group,
            auto,
            now_iso(),
        );
        item.retry_of = retry_of.map(str::to_owned);
        if let Some((key, digest)) = receipt {
            item.request_id = Some(key.to_owned());
            item.request_digest = Some(digest);
        }
        Ok(self.queue.submit(item)?)
    }

    /// Повторить задачу (`RetryItem`, Program.cs:327–333): payload оригинала клоном,
    /// группа оригинала, постановка как нажатие владельца (`startNow: true` → auto).
    /// Новый элемент очереди; оригинал (в т.ч. error-карточка) остаётся как есть.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — «Нет такой задачи» дословно (C#); отказ `BuildJob` — прозрачно.
    pub fn retry_item(&self, id: &str) -> Result<QueueItem, ApiError> {
        let Some(item) = self.queue.find(id) else {
            return Err(ApiError::Dict("Нет такой задачи".to_string()));
        };
        // Payload элемента — JsonObject (как C# `it.Payload.DeepClone()`); не объект —
        // пустая карта (BuildJob ниже даст свою причину, как в обычной постановке).
        let mut payload = match item.payload {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        payload.insert("group".to_string(), Value::String(item.group.clone()));
        payload.remove("request_id");
        self.enqueue_inner(&payload, Some(id))
    }

    /// «Снова» на error-карточке (C# Dashboard «↻ Снова» → `RetryItem`, Program.cs:342–348):
    /// та же задача заново из payload оригинала — см. [`Self::retry_item`]. В C# кнопку
    /// показывает только error-карточка; здесь то же правило держит сам фасад: идущая и
    /// любая не-error задача — отказ с причиной (повторять «живую» задачу нельзя).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — «Нет такой задачи» (неизвестный id) или «Повторить можно
    /// только задачу с ошибкой (сейчас: …)»; отказ `BuildJob` — прозрачно.
    pub fn retry(&self, id: &str) -> Result<QueueItem, ApiError> {
        let Some(item) = self.queue.find(id) else {
            return Err(ApiError::Dict("Нет такой задачи".to_string()));
        };
        if item.status != "error" {
            return Err(ApiError::Dict(format!(
                "Повторить можно только задачу с ошибкой (сейчас: {})",
                item.status
            )));
        }
        self.retry_item(id)
    }

    // ── Операции владельца: cancel / bulk (задача 7.3, D-P7-3) ──

    /// Отмена задачи до старта (Queue.cs:295–306 `Cancel`; [`JobQueue::cancel`] queue.rs:416):
    /// waiting/paused → cancelled. «Отмена сильнее стопа сейчас» (отмена cts у идущей) —
    /// [`JobQueue::cancel`] трогает только waiting/paused: идущую задачу останавливает
    /// «Стоп сейчас» владельца (stopnow — операция окна, не HTTP).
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

    // ── Owner-операции окна (Queue.cs Start/Pause/Move/Remove/ClearFinished/
    // ResumeItem): только in-process окно владельца; HTTP-маршрутов НЕТ
    // (правило 4: агент по HTTP ▶ не нажимает — routes-gate FORBID).

    /// ▶ группа/всё из окна владельца (Queue.cs:209 `Start`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn start_queue(&self, group: Option<&str>) -> Result<(), ApiError> {
        self.queue.start(group)?;
        Ok(())
    }

    /// ⏸ группа/всё из окна владельца (Queue.cs:220 `Pause`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn pause_queue(&self, group: Option<&str>) -> Result<(), ApiError> {
        self.queue.pause(group)?;
        Ok(())
    }

    /// ▶ у карточки (Queue.cs:259 `ResumeItem`): стартует без ▶ группы.
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn resume_item(&self, id: &str) -> Result<(), ApiError> {
        self.queue.resume_item(id)?;
        Ok(())
    }

    /// Сдвинуть карточку (Queue.cs:267 `Move`): up/down/next.
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn move_item(&self, id: &str, dir: studio_queue::MoveDir) -> Result<(), ApiError> {
        self.queue.move_item(id, dir)?;
        Ok(())
    }

    /// Убрать карточку, кроме идущей (Queue.cs:309 `Remove`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn remove_item(&self, id: &str) -> Result<(), ApiError> {
        self.queue.remove(id)?;
        Ok(())
    }

    /// Очистить завершённые карточки (Queue.cs:315 `ClearFinished`).
    ///
    /// # Errors
    ///
    /// [`ApiError::Queue`] — ошибка записи queue.json.
    pub fn clear_finished(&self) -> Result<(), ApiError> {
        self.queue.clear_finished()?;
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
    /// op=voice — полный паритет `SetVoice` (QueueOps.cs:26–71): проверка голоса
    /// и его рецепта до правок; per-item правила («у этого вида задач нет голоса»,
    /// «голос уже начитан», «этот голос уже выбран»); payload + пересборка Job
    /// под новый голос для не-film (откат payload при отказе сборки); film — только
    /// payload (Job перечитывается на ▶).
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
        let limit = bulk_limit(&self.settings_lock());
        if op == BulkOp::Voice {
            return self.bulk_voice(ids, voice_id, limit);
        }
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

    /// Bulk «Голос…» с полным `SetVoice` (QueueOps.cs:26–71) — см. `Self::bulk`.
    fn bulk_voice(
        &self,
        ids: &[String],
        voice_id: &str,
        limit: usize,
    ) -> Result<BulkOutcome, ApiError> {
        let mut outcome = BulkOutcome {
            changed: 0,
            skipped: Vec::new(),
            voice: None,
            error: None,
        };
        if ids.is_empty() {
            outcome.error = Some("Не выбрано ни одной задачи.".to_string());
            return Ok(outcome);
        }
        if ids.len() > limit {
            outcome.error = Some(format!("За раз — не больше {limit} задач."));
            return Ok(outcome);
        }
        // QueueOps.cs:27–36: голос резолвится до правок; пустой — «по умолчанию».
        let trimmed = voice_id.trim();
        let (canonical_id, voice_name) = if trimmed.is_empty() {
            (String::new(), "по умолчанию".to_string())
        } else {
            let list = self.voices_list();
            let Some((found_id, voice)) = studio_core::voices::find_voice(&list, trimmed).cloned()
            else {
                outcome.error = Some("Такого голоса нет в библиотеке.".to_string());
                return Ok(outcome);
            };
            if self.recipes.iter().all(|r| r.key != voice.recipe) {
                outcome.error = Some(format!(
                    "Для голоса «{}» нет рецепта «{}» — движок не подключён.",
                    voice.name, voice.recipe
                ));
                return Ok(outcome);
            }
            (found_id, voice.name)
        };
        outcome.voice = Some(voice_name);
        let edits = self.queue.edit(ids, |it| {
            let engine = it.job.as_ref().map(|job| job.recipe.engine);
            let film = engine == Some(Engine::Film);
            // QueueOps.cs:59: голос урока уже начитан — смена без сброса шагов ничего не изменит.
            if film
                && it
                    .steps
                    .iter()
                    .any(|s| s.name == "voice" && (s.status == "done" || s.status == "skipped"))
            {
                return Some("голос уже начитан (шаг «голос» готов)".to_string());
            }
            if !film && engine != Some(Engine::Tts) {
                return Some("у этого вида задач нет голоса".to_string());
            }
            let before = it
                .payload
                .get("voiceId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if before == canonical_id {
                return Some("этот голос уже выбран".to_string());
            }
            if !it.payload.is_object() {
                it.payload = Value::Object(Map::new());
            }
            it.payload["voiceId"] = Value::String(canonical_id.clone());
            if !film {
                // Пересборка Job под новый голос (QueueOps.cs:64–68): BuildJob из payload
                // (voiceId внутри) + ApplyVoice фасада; отказ — откатить payload.
                let payload_map = it.payload.as_object().cloned().unwrap_or_default();
                match self.build_payload(&payload_map) {
                    Ok(job) => {
                        it.job = Some(job);
                    }
                    Err(err) => {
                        it.payload["voiceId"] = Value::String(before);
                        return Some(err.to_string());
                    }
                }
            }
            None
        })?;
        for (id, reason) in edits {
            match reason {
                None => outcome.changed += 1,
                Some(reason) => outcome.skipped.push(BulkSkipped {
                    id: id.clone(),
                    name: self.item_title(&id),
                    reason,
                }),
            }
        }
        Ok(outcome)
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
        let settings = self.settings_lock();
        let mut roots = projects::roots(&settings, &self.registry_lock());
        if include_runs {
            let runs = settings.runs_dir().to_string_lossy().into_owned();
            if !roots.iter().any(|r| r.eq_ignore_ascii_case(&runs)) {
                roots.push(runs);
            }
        }
        roots
            .iter()
            .any(|root| studio_core::sandbox::under(root, &full))
            .then_some(full)
    }

    /// Показать файл результата в Проводнике (`/api/open`, Dashboard.cs:361–365):
    /// `explorer.exe /select,<path>` — папка открывается с выделением файла.
    /// Гейт — тот же, что у выдачи файла: путь обязан лежать в песочнице
    /// ([`Self::allowed_output_file`] с runs) И существовать; иначе отказ с причиной,
    /// Проводник не запускается (произвольный путь владельца не открываем).
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — вне песочницы / файла нет / `explorer.exe` не стартовал.
    pub fn reveal_path(&self, path: &str) -> Result<PathBuf, ApiError> {
        let full = self.revealable_file(path)?;
        spawn_explorer(&format!("/select,{}", full.to_string_lossy()))
            .map_err(|e| ApiError::Dict(format!("Проводник не открылся: {e}")))?;
        Ok(full)
    }

    /// Открыть файл результата программой по умолчанию (Dashboard.cs:361–365,
    /// ветка несуществующего пути там — папка; здесь файл обязан существовать):
    /// `explorer.exe <path>` открывает файл ассоциированной программой.
    /// Гейт — как у [`Self::reveal_path`]: песочница + существование.
    ///
    /// # Errors
    ///
    /// [`ApiError::Dict`] — вне песочницы / файла нет / `explorer.exe` не стартовал.
    pub fn open_path(&self, path: &str) -> Result<PathBuf, ApiError> {
        let full = self.revealable_file(path)?;
        spawn_explorer(&full.to_string_lossy())
            .map_err(|e| ApiError::Dict(format!("Файл не открылся: {e}")))?;
        Ok(full)
    }

    /// Общий гейт reveal/open: песочница output/runs + существование файла.
    fn revealable_file(&self, path: &str) -> Result<PathBuf, ApiError> {
        let Some(full) = self.allowed_output_file(path, true) else {
            return Err(ApiError::Dict(format!(
                "Файл вне песочницы результатов: {path}"
            )));
        };
        if !full.exists() {
            return Err(ApiError::Dict(format!("Файла нет: {path}")));
        }
        Ok(full)
    }

    /// [`BuildContext`] на реальном диске + вызов [`build_job`] — общий путь `enqueue` и
    /// `restore` (песочница живая: `AiRoot` + roots проектов + факты файлов).
    fn build_job_for(
        &self,
        req: &BuildRequest,
        voice_ref: Option<&str>,
    ) -> Result<BuiltJob, BuildError> {
        let settings = self.settings_lock();
        let r = req
            .recipe
            .as_deref()
            .and_then(|k| self.recipes.iter().find(|x| x.key == k));
        // Старое задание хранит ключ именно той пары, которую выбрали до переключения.
        let archived = if r.is_none() {
            req.recipe
                .as_deref()
                .filter(|key| key.starts_with(crate::custom_photo::PREFIX))
                .and_then(|key| crate::custom_photo::archived_recipe(&settings, key))
        } else {
            None
        };
        let existing = existing_files(req, r.or(archived.as_ref()));
        let facts = DiskFacts;
        let texts = DiskTexts;
        // Реестр проектов: roots песочницы (Program.cs:221–223) + резолв проекта (226).
        // Замок — только на сборку owned-списка (потом apply_voice берёт заново).
        let registry = self.registry_lock();
        let entries: Vec<ProjectEntry> = registry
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
        let output_root = settings.output_root().to_string_lossy().into_owned();
        let active = Some(active_id(&registry).to_string());
        drop(registry);
        let sandbox = Sandbox {
            facts: &facts,
            ai_root: &settings.ai_root,
            projects: &sandbox_projects,
        };
        let ctx = BuildContext {
            recipes: archived
                .as_ref()
                .map_or(self.recipes.as_slice(), std::slice::from_ref),
            sandbox: &sandbox,
            projects: &entries,
            active_project: active,
            // Снимок object_info ComfyUI — нет (движки не запускаем; плагин-гейт честно
            // ответит «нет object_info», Program.cs:239–240; образец — make.rs:432–434).
            object_info: None,
            existing_files: &existing,
            default_count: settings.default_count,
            output_root: &output_root,
        };
        let mut job = build_job(&ctx, &texts, req)?;
        self.apply_voice(&mut job, voice_ref, &settings.data_dir())?;
        Ok(job)
    }

    /// Голос из библиотеки по задаче (`ApplyVoice`, Program.cs:279–287,319–324):
    /// явный `voiceId` или дефолт проекта для рецепта `voice`; рецепт голоса
    /// обязан существовать (кроме `voice-lab` — лаборатория гоняет движки сама).
    fn apply_voice(
        &self,
        job: &mut BuiltJob,
        voice_ref: Option<&str>,
        data_dir: &Path,
    ) -> Result<(), BuildError> {
        let requested_key = job.recipe.key.clone();
        let effective = voice_ref
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| {
                (requested_key == "voice")
                    .then(|| {
                        let registry = self.registry_lock();
                        studio_core::projects::default_voice_of(
                            &registry,
                            job.project_id.as_deref(),
                        )
                        .map(ToOwned::to_owned)
                    })
                    .flatten()
            });
        let Some(vid) = effective else {
            return Ok(());
        };
        let list = Self::voices_list_in(&data_dir.join("voices"));
        let Some((_, voice)) = studio_core::voices::find_voice(&list, &vid) else {
            return Err(BuildError::VoiceNotFound);
        };
        let voice_recipe_key = if voice.recipe.is_empty() {
            "voice"
        } else {
            voice.recipe.as_str()
        };
        let voice_recipe = self
            .recipes
            .iter()
            .find(|r| r.key == voice_recipe_key)
            .cloned();
        let Some(voice_recipe) = voice_recipe else {
            return Err(BuildError::VoiceRecipeMissing {
                name: voice.name.clone(),
                recipe: voice_recipe_key.to_owned(),
            });
        };
        if requested_key != "voice-lab" {
            job.recipe = voice_recipe;
        }
        if !voice.instruct.is_empty() {
            job.voice_instruct = Some(voice.instruct.clone());
        }
        job.voice_args = studio_core::voices::voice_args(voice);
        job.voice_name = Some(voice.name.clone());
        job.stress = (!voice.stress.is_empty()).then(|| voice.stress.clone());
        Ok(())
    }
}

// ──────────────────────────── Сборка приложения (6.1b) ────────────────────────────

/// Профиль рядом с exe при наличии portable.txt. Для обычной установки
/// сохраняется прежний путь в родительской папке каталога приложения.
///
/// Единственный источник — studio-cli
/// использует эту функцию вместо своей копии (задача 6.1b, дубли сняты).
#[must_use]
pub fn default_settings_path() -> PathBuf {
    std::env::current_exe().map_or_else(
        |_| PathBuf::from("settings.json"),
        |exe| settings_path_for_exe(&exe),
    )
}

#[cfg(any(windows, test))]
const fn animation_preference(success: i32, enabled: i32) -> bool {
    success != 0 && enabled != 0
}

#[cfg(windows)]
fn animations_enabled_system() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };

    let mut enabled = 0_i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION записывает один BOOL в живой
    // выровненный i32. Вызов синхронный, указатель не сохраняется.
    let success = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            std::ptr::addr_of_mut!(enabled).cast(),
            0,
        )
    };
    animation_preference(success, enabled)
}

#[cfg(not(windows))]
const fn animations_enabled_system() -> bool {
    true
}

fn settings_path_for_exe(exe: &Path) -> PathBuf {
    let Some(dir) = exe.parent() else {
        return PathBuf::from("settings.json");
    };
    if studio_core::settings::portable_marker_present(dir) {
        return dir.join("settings.json");
    }
    dir.parent().unwrap_or(dir).join("settings.json")
}

/// Открывает профиль для окна. Если каталоги или очередь недоступны,
/// остаётся на экране выбора с отключёнными очередью и списком идей.
#[must_use]
pub fn open_app(settings_path: &Path) -> Arc<ReadFacade> {
    let settings = Settings::load_for_binding(settings_path);
    let issue = match settings.ensure_dirs() {
        Ok(()) => {
            let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
            let facade = ReadFacade::open(settings.clone(), Arc::clone(&queue));
            // Ещё не получены порт и worker.lock. Второе окно не должно сохранять
            // восстановленные статусы поверх очереди работающего демона.
            match queue.load_snapshot(&|payload| facade.restore(payload)) {
                Ok(()) => return Arc::new(facade),
                Err(err) => err.to_string(),
            }
        }
        Err(err) => err.to_string(),
    };
    let registry = projects::seed(&settings);
    let mut gate = ReadFacade::assemble(
        settings,
        Arc::new(JobQueue::detached()),
        Vec::new(),
        Vec::new(),
        registry,
        Wishlist::detached(),
    );
    gate.storage_issue = Some(issue);
    Arc::new(gate)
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
pub(crate) struct DiskFacts;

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

/// C#: `is { Length: > 0 }`: Some для непустой строки (образец — make.rs:559–561).
const fn nonempty(s: &str) -> Option<&str> {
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
/// Единая реализация — `studio_core::timefmt` (NIT-2 6.0b закрыт в волне 6);
/// переэкспорт сохраняет все вызовы `crate::read::now_iso` в крейте.
pub(crate) use studio_core::timefmt::now_iso;

/// Сбор файлов галереи рекурсивно с фильтром видимости (`Keep.Visible`,
/// Keep.cs:112–113): media-расширение, имя и сегменты пути без `_`-префикса.
fn collect_library_files(root: &Path, dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_library_files(root, &path, exts, out);
            continue;
        }
        let ext_ok = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| exts.contains(&format!(".{}", e.to_lowercase()).as_str()));
        if !ext_ok {
            continue;
        }
        let name_ok = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| !n.starts_with('_'));
        let rel_ok = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .components()
            .all(|c| !c.as_os_str().to_string_lossy().starts_with('_'));
        if name_ok && rel_ok {
            out.push(path);
        }
    }
}

/// `explorer.exe <arg>` без консольного окна (`CREATE_NO_WINDOW`, образец —
/// запуск инструментов в studio-proc). Ошибка старта — `io::Error` наружу: вызывающий
/// превращает её в статус-строку фасада, паники нет.
fn spawn_explorer(arg: &str) -> std::io::Result<std::process::Child> {
    let mut command = std::process::Command::new("explorer.exe");
    command.arg(arg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command.spawn()
}

/// Ошибка диска очереди с путём (для записей вне очереди — projects/uploads).
fn queue_io(path: &Path, source: std::io::Error) -> ApiError {
    ApiError::Queue(QueueError::Io {
        path: path.display().to_string(),
        source,
    })
}

/// Рекурсивный обход реестрового JSON (`Protected.Walk`, Keep.cs:133–149):
/// строки-пути внутри output — в файлы или папки (с trailing `\`).
fn protected_walk(
    value: &Value,
    root_str: &str,
    files: &mut std::collections::HashSet<String>,
    dirs: &mut Vec<String>,
) {
    match value {
        Value::Object(map) => {
            for entry in map.values() {
                protected_walk(entry, root_str, files, dirs);
            }
        }
        Value::Array(arr) => {
            for entry in arr {
                protected_walk(entry, root_str, files, dirs);
            }
        }
        Value::String(text)
            if text.len() > 3 && text.len() < 400 && Path::new(text).is_absolute() =>
        {
            let full = studio_core::sandbox::full_path(text);
            if !studio_core::sandbox::under(root_str, &full) {
                return;
            }
            if full.is_dir() {
                dirs.push(format!("{}\\", norm_path_key(&full)));
            } else {
                files.insert(norm_path_key(&full));
            }
        }
        _ => {}
    }
}

/// Мегабайты с точностью 0.1 (C# `(bytes / 1048576.0 * 10).Round() / 10`):
/// потеря точности `u64`→`f64` на порядках размеров файлов очистки не видна.
#[allow(clippy::cast_precision_loss)]
fn mb_rounded_tenth(bytes: u64) -> f64 {
    (bytes as f64 / 1_048_576.0 * 10.0).round() / 10.0
}

/// Дни с точностью 0.1, не ниже нуля (срок плана Keep): разница в секундах
/// на порядках сроков уборки теряет точность, не видимую в десятых долях дня.
#[allow(clippy::cast_precision_loss)]
fn days_rounded_tenth(diff_secs: i64) -> f64 {
    ((diff_secs as f64 / 86_400.0 * 10.0).round() / 10.0).max(0.0)
}

/// Гейт миниатюр: ffmpeg-вызовы сериализованы против гонок кэша.
static THUMB_GATE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Ключ миниатюры по пути (lowercase) и mtime.
fn thumb_cache_key(source: &Path, modified_nanos: u128) -> String {
    let lower = source.to_string_lossy().to_lowercase();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&lower, &mut hasher);
    std::hash::Hash::hash(&modified_nanos, &mut hasher);
    let h1 = std::hash::Hasher::finish(&hasher);
    let mut hasher2 = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&modified_nanos, &mut hasher2);
    std::hash::Hash::hash(&lower, &mut hasher2);
    let h2 = std::hash::Hasher::finish(&hasher2);
    format!("{h1:016x}{:08x}", (h2 & 0xffff_ffff) as u32)
}

/// Нормализованный ключ пути для сравнений C# `OrdinalIgnoreCase`:
/// строчный, `/` → `\`, без trailing `\`.
fn norm_path_key(path: &Path) -> String {
    path.to_string_lossy()
        .to_lowercase()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_owned()
}

/// Чтение файла с ретраями (`ReadShared`, Keep.cs:69–79): очередь пишет
/// через замену — три попытки с паузой 200 мс; итоговая ошибка — пустая строка
/// у вызывающих с разбором даст честную ошибку формата.
fn read_shared_retry(path: &Path) -> String {
    for attempt in 0..3 {
        match std::fs::read_to_string(path) {
            Ok(text) => return text,
            Err(_) if attempt < 2 => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(_) => return String::new(),
        }
    }
    String::new()
}

fn unix_now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or(i64::MAX)
}

fn systemtime_secs(at: std::time::SystemTime) -> i64 {
    i64::try_from(
        at.duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or(i64::MAX)
}

fn now_iso_date() -> String {
    now_iso()[..10].to_owned()
}

/// Все файлы каталога рекурсивно (для cleanup — без фильтра видимости).
fn collect_all_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_all_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// Описание рядом с файлом (`MetaAsync` шаг 1): `имя.txt` / `имя.png.txt`.
fn sidecar_text(source: &Path) -> Option<String> {
    let mut candidates = vec![source.with_extension("txt")];
    if let Some(name) = source.file_name() {
        candidates.push(source.with_file_name(format!("{}.txt", name.to_string_lossy())));
    }
    for candidate in candidates {
        if candidate.is_file() {
            if let Ok(text) = std::fs::read_to_string(&candidate) {
                return Some(text.trim().to_owned());
            }
        }
    }
    None
}

/// Текстовые чанки PNG (`PngText`, Gallery.cs:105–132): tEXt/iTXt до IDAT.
fn png_text_chunks(path: &Path) -> Option<std::collections::HashMap<String, String>> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 8 || data[..8] != [137, 80, 78, 71, 13, 10, 26, 10] {
        return None;
    }
    let mut out: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut pos = 8usize;
    while pos + 8 <= data.len() {
        let len = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        let chunk_type = std::str::from_utf8(&data[pos + 4..pos + 8]).ok()?;
        if chunk_type == "IDAT" || chunk_type == "IEND" || len > 50_000_000 {
            break;
        }
        let start = pos + 8;
        let end = start.checked_add(len as usize)?;
        if end > data.len() {
            break;
        }
        let chunk = &data[start..end];
        if chunk_type == "tEXt" {
            if let Some(zero) = chunk.iter().position(|b| *b == 0) {
                if zero > 0 {
                    let key = String::from_utf8_lossy(&chunk[..zero]).into_owned();
                    let value = String::from_utf8_lossy(&chunk[zero + 1..]).into_owned();
                    out.insert(key, value);
                }
            }
        } else if chunk_type == "iTXt" {
            if let Some(zero) = chunk.iter().position(|b| *b == 0) {
                if zero > 0 && chunk.get(zero + 1) == Some(&0) {
                    let rest = &chunk[zero + 3.min(chunk.len() - zero)..];
                    let lang_end = rest.iter().position(|b| *b == 0);
                    if let Some(lang_end) = lang_end {
                        let after_lang = &rest[lang_end + 1..];
                        if let Some(trans_end) = after_lang.iter().position(|b| *b == 0) {
                            let key = String::from_utf8_lossy(&chunk[..zero]).into_owned();
                            let value =
                                String::from_utf8_lossy(&after_lang[trans_end + 1..]).into_owned();
                            out.insert(key, value);
                        }
                    }
                }
            }
        }
        pos = end + 4;
    }
    Some(out)
}

/// Тексты промпт-нод из графа `ComfyUI` (`PromptFromGraph`, Gallery.cs:135–157):
/// негативные линки исключены, самые длинные первыми, без дублей.
fn prompt_from_graph(json_text: &str) -> Option<String> {
    let graph = serde_json::from_str::<Value>(json_text).ok()?;
    let obj = graph.as_object()?;
    let mut negative: std::collections::HashSet<String> = std::collections::HashSet::new();
    for node in obj.values() {
        if let Some(inputs) = node.get("inputs").and_then(Value::as_object) {
            for (key, value) in inputs {
                if key.to_lowercase().contains("negative") {
                    if let Some(link) = value.as_array().and_then(|arr| arr.first()) {
                        let id = match link {
                            Value::String(s) => s.clone(),
                            Value::Number(n) => n.to_string(),
                            _ => continue,
                        };
                        negative.insert(id);
                    }
                }
            }
        }
    }
    let mut texts: Vec<String> = Vec::new();
    for (id, node) in obj {
        if negative.contains(id) {
            continue;
        }
        let class = node.get("class_type").and_then(Value::as_str).unwrap_or("");
        let class_lower = class.to_lowercase();
        if !class_lower.contains("textencode") && !class_lower.contains("prompt") {
            continue;
        }
        if let Some(inputs) = node.get("inputs").and_then(Value::as_object) {
            for (key, value) in inputs {
                if ["text", "prompt", "positive", "text_g", "text_l"].contains(&key.as_str()) {
                    if let Some(text) = value.as_str() {
                        if text.trim().len() > 3 {
                            texts.push(text.trim().to_owned());
                        }
                    }
                }
            }
        }
    }
    if texts.is_empty() {
        return None;
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    texts.retain(|text| seen.insert(text.clone()));
    texts.sort_by_key(|text| std::cmp::Reverse(text.len()));
    Some(texts.join("\n\n"))
}

/// Метаданные MP4/WebM через ffmetadata (`MetaAsync` шаг 3): prompt/comment → граф.
fn mp4_meta_prompt(settings: &Settings, source: &Path) -> Option<String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = std::env::temp_dir().join(format!("aistudio_meta_{nanos:x}.txt"));
    let ffmpeg = if settings.ffmpeg.is_empty() {
        "ffmpeg".to_owned()
    } else {
        settings.ffmpeg.clone()
    };
    let args: Vec<String> = vec![
        "-i".into(),
        source.to_string_lossy().into_owned(),
        "-f".into(),
        "ffmetadata".into(),
        tmp.to_string_lossy().into_owned(),
    ];
    let _ = run_ffmpeg_wait(&ffmpeg, &args, std::time::Duration::from_secs(120));
    let text = std::fs::read_to_string(&tmp).ok()?;
    let _ = std::fs::remove_file(&tmp);
    for line in text.lines() {
        let lower = line.to_lowercase();
        for prefix in ["prompt=", "comment="] {
            if lower.starts_with(prefix) {
                let value = &line[prefix.len()..];
                let unescaped = value
                    .replace("\\\n", "\n")
                    .replace("\\=", "=")
                    .replace("\\;", ";");
                if let Some(prompt) = prompt_from_graph(&unescaped) {
                    return Some(prompt);
                }
            }
        }
    }
    None
}

/// Текст фразы из `takes.json` озвучки (`MetaAsync` шаг 4).
fn takes_meta(source: &Path) -> Option<String> {
    let takes = source.parent()?.join("takes.json");
    if !takes.is_file() {
        return None;
    }
    let stem = {
        let name = source.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let trailing_digits = name.chars().rev().take_while(char::is_ascii_digit).count();
        let p_pos = name.len().saturating_sub(trailing_digits + 1);
        if trailing_digits > 0 && name[p_pos..].starts_with('p') {
            name[p_pos..].to_owned()
        } else {
            String::new()
        }
    };
    let text = std::fs::read_to_string(&takes).ok()?;
    let doc: Value = serde_json::from_str(&text).ok()?;
    for entry in doc.as_array()? {
        let Some(file) = entry.get("file").and_then(Value::as_str) else {
            continue;
        };
        let stem_match = !stem.is_empty()
            && Path::new(file)
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|file_stem| file_stem == stem);
        if norm_path_key(Path::new(file)) == norm_path_key(source) || stem_match {
            let phrase = entry.get("text").and_then(Value::as_str).unwrap_or("");
            return Some(format!("Текст: «{phrase}»"));
        }
    }
    None
}

/// Запуск ffmpeg с дедлайном и kill (контракт `Film.FfmpegAsync` без стадий).
fn run_ffmpeg_wait(ffmpeg: &str, args: &[String], timeout: std::time::Duration) -> bool {
    let mut command = std::process::Command::new(ffmpeg);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => return false,
        }
    }
}

/// ISO8601 «s» из системного времени (для `created` карточки из метаданных файла).
fn iso_at_systemtime(at: std::time::SystemTime) -> String {
    studio_core::timefmt::format_iso_at(at)
}

/// `Resolve` карточки набора (Reviews.cs:73–85): id по порядку, `file` —
/// что показывать (папка → свежий медиафайл), `kind` по виду файла.
fn resolve_review_items(doc: &mut Value) {
    let Some(items) = doc.get_mut("items").and_then(Value::as_array_mut) else {
        return;
    };
    for (index, item) in items.iter_mut().enumerate() {
        if !item.is_object() {
            continue;
        }
        if item.get("id").is_none() {
            item["id"] = serde_json::json!(format!("{:02}", index + 1));
        }
        let path_str = item
            .get("path")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);
        let file = path_str.as_deref().and_then(review_file_of);
        item["file"] = serde_json::json!(file);
        if item.get("kind").is_none() {
            let source = file
                .as_deref()
                .or_else(|| item.get("poster").and_then(Value::as_str))
                .or_else(|| item.get("link").and_then(Value::as_str))
                .or(path_str.as_deref())
                .unwrap_or("");
            item["kind"] = serde_json::json!(studio_core::reviews::kind_of(source));
        }
    }
}

/// Путь-файл — он сам, если есть; путь-папка — самый свежий медиафайл в ней;
/// иначе null — «ждёт файла» (Reviews.cs:88–100 `FileOf`).
fn review_file_of(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let candidate = Path::new(path);
    if candidate.is_file() {
        return Some(path.to_owned());
    }
    if candidate.is_dir() {
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        if let Ok(entries) = std::fs::read_dir(candidate) {
            for entry in entries.flatten() {
                let entry_path = entry.path();
                let is_media = entry_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| {
                        let lower = ext.to_lowercase();
                        matches!(
                            lower.as_str(),
                            "png"
                                | "jpg"
                                | "jpeg"
                                | "webp"
                                | "mp4"
                                | "webm"
                                | "wav"
                                | "mp3"
                                | "glb"
                                | "gltf"
                                | "html"
                                | "htm"
                        )
                    });
                if !is_media {
                    continue;
                }
                if let Ok(meta) = entry.metadata() {
                    if let Ok(modified) = meta.modified() {
                        if best.as_ref().is_none_or(|(at, _)| modified > *at) {
                            best = Some((modified, entry_path));
                        }
                    }
                }
            }
        }
        return best.map(|(_, p)| p.to_string_lossy().into_owned());
    }
    None
}

// ─────────────────── Генератор промптов и харнес (MVP) ───────────────────
//
// ASSUMPTIONS (решения тимлида по эскизу docs/HARNESS-GENERATOR-SKETCH.md §9,
// зафиксированы здесь — не переоткрывать при ревью):
// - вход генератора промптов — текст идеи; механизм — настроенный LLM-бэкенд
//   студии (существующий `studio_media::LlmClient`, как в `rewrite_stages`),
//   шага «судьи»/оценки качества в MVP НЕТ;
// - формат — фиксированный шаблон в коде ниже; `app/prompts` НЕ читаем;
// - скиллы в манифесте — только канон AIS (`.agents/skills`), по списку
//   владельца; неизвестный скилл — ошибка со списком доступных;
// - запись на диск — только `apply_harness` с явным `force`-решением вызывающего
//   и только внутри `AiRoot` (песочница core); MCP apply НЕ exponится;
// - паритет: новый функционал без C#-аналога (строка в docs/parity-map.md).
//
// Генератор сам генерацию НЕ запускает и в очередь ничего не ставит: результат
// `generate_prompt` — текст; дальше обычный путь студии (очередь, ▶ владельца).

/// Системный шаблон генератора промптов, обычная задача (`kind = "task"` и любой
/// неизвестный `kind` — ASSUMPTIONS выше: неизвестное сворачивается в `task`).
const PROMPT_SYSTEM_TASK: &str = "Ты — генератор промптов ais. Преврати идею \
пользователя в готовый промпт для исполнителя (агента или человека). Верни ТОЛЬКО \
готовый промпт, без пояснений, вступлений и заключений. Структура промпта строго: \
«Цель», «Контекст», «Требования», «Неясное (вопросы владельцу)». Требования — \
проверяемые и конкретные; ничего не выдумывай сверх идеи: сомнительное и \
противоречивое выноси в «Неясное» списком вопросов владельцу (максимум 3), а не \
догадывайся молча. Генерацию не запускай и результат не обещай — только текст промпта.";

/// Системный шаблон генератора промптов, генерация изображения (`kind = "image"`):
/// те же разделы, но «Требования» обязана покрывать стиль и композицию кадра.
const PROMPT_SYSTEM_IMAGE: &str = "Ты — генератор промптов ais для генерации \
изображения. Преврати идею пользователя в готовый промпт для модели генерации \
изображения. Верни ТОЛЬКО готовый промпт, без пояснений, вступлений и заключений. \
Структура промпта строго: «Цель», «Контекст», «Требования», «Неясное (вопросы \
владельцу)». В «Требования» обязательно конкретизируй: что в кадре и где (объект, \
действие, окружение), стиль и настроение, композицию и свет, ракурс/план; отдельно \
строкой «Нельзя» — что недопустимо (артефакты, лишний текст, водяные знаки — по \
смыслу идеи). Формат и соотношение сторон называй только если они есть в идее; \
ничего не выдумывай сверх неё: сомнительное выноси в «Неясное» списком вопросов \
владельцу (максимум 3). Генерацию не запускай — только текст промпта.";

/// Системный шаблон `kind = "plan"`: подробный план-промпт для агента.
const PROMPT_SYSTEM_PLAN: &str = "Ты - генератор промптов ais. Преврати идею \
пользователя в ПОДРОБНЫЙ план-промпт для агента, который будет исполнять работу. Верни \
ТОЛЬКО готовый план, без пояснений и вступлений. Структура строго: «Цель», \
«Контекст», «План шагов» (нумерованные шаги, у каждого проверяемый результат), \
«Критерии приёмки» (имена тестов, если это код), «Риски и откат», «Неясное \
(вопросы владельцу)» (максимум 3). Ничего не выдумывай сверх идеи. Генерацию не \
запускай - только текст.";

/// Системный шаблон `kind = "feature"`: спецификация фичи.
const PROMPT_SYSTEM_FEATURE: &str = "Ты - генератор промптов ais. Преврати идею \
пользователя в спецификацию ФИЧИ. Верни ТОЛЬКО спецификацию. Структура строго: \
«Фича» (одно предложение), «Пользователь и сценарий», «Поведение» (шаги пользователя \
и ответ системы), «Границы» (что вне скоупа), «Критерии приёмки» (проверяемые), \
«Тесты» (имена тестов), «Неясное (вопросы владельцу)» (максимум 3). Генерацию не \
запускай - только текст.";

/// Системный шаблон `kind = "clean"`: очистка текста без изменения фактов.
const PROMPT_SYSTEM_CLEAN: &str = "Ты - редактор текста пользователя. Очисти его: \
убери воду, канцелярит, крылатые фразы и повторы; сохрани ВСЕ факты, числа, имена и \
ограничения; не добавляй ничего своего. Верни только очищенный текст одним-двумя \
абзацами, без пояснений.";

/// Системный шаблон генератора по `kind` (неизвестный вид сворачивается в `task`).
fn prompt_system(kind: &str) -> &'static str {
    match kind.trim().to_ascii_lowercase().as_str() {
        "image" => PROMPT_SYSTEM_IMAGE,
        "plan" => PROMPT_SYSTEM_PLAN,
        "feature" => PROMPT_SYSTEM_FEATURE,
        "clean" => PROMPT_SYSTEM_CLEAN,
        _ => PROMPT_SYSTEM_TASK,
    }
}

/// Тип проекта манифеста харнеса после нормализации: `rust`/`cs` — свои команды,
/// всё остальное — `generic` (плейсхолдеры TODO владельцу).
fn harness_kind(project_kind: &str) -> &'static str {
    match project_kind.trim().to_ascii_lowercase().as_str() {
        "rust" => "rust",
        "cs" => "cs",
        _ => "generic",
    }
}

/// Отдельный каталог данных и checkout AIS могут находиться на разных дисках.
fn skills_canon_dir(settings: &Settings) -> PathBuf {
    find_skills_canon(
        Path::new(&settings.ai_root),
        std::env::current_exe().ok().as_deref(),
        &studio_core::sandbox::current_dir(),
    )
}

fn find_skills_canon(ai_root: &Path, exe: Option<&Path>, cwd: &Path) -> PathBuf {
    let skills = Path::new(".agents/skills");
    let configured = ai_root.join("ais").join(skills);
    if configured.is_dir() {
        return configured;
    }
    let legacy = ai_root.join("studio-rs").join(skills);
    if legacy.is_dir() {
        return legacy;
    }
    // У cargo build и cargo test разные уровни вложенности. Не подхватываем
    // произвольную .agents из родительского каталога другого проекта.
    if let Some(repo) = exe.and_then(Path::parent).and_then(|dir| {
        dir.ancestors().find(|p| {
            p.join("Cargo.toml").is_file() && p.join("crates/studio-api/Cargo.toml").is_file()
        })
    }) {
        return repo.join(skills);
    }
    // Совместимость с запуском из старого рабочего каталога вне checkout.
    let old_cwd = cwd.join("studio-rs").join(skills);
    if old_cwd.is_dir() {
        old_cwd
    } else {
        configured
    }
}

/// Доступные скиллы канона: подкаталоги с `SKILL.md`, сортировка по имени —
/// детерминированно (список «доступных» в ошибке неизвестного скилла стабилен).
fn available_skills(canon: &Path) -> Result<Vec<String>, ApiError> {
    let entries = std::fs::read_dir(canon).map_err(|e| {
        ApiError::Harness(format!(
            "канон скиллов не найден: {} ({e})",
            canon.display()
        ))
    })?;
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("SKILL.md").is_file())
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    Ok(names)
}

/// Все файлы подкаталога рекурсивно (относительные пути через `/`, сортировка
/// стабильна) — для `references/` выбранного скилла.
fn collect_files_recursive(base: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            collect_files_recursive(base, &path, out);
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(base)
        {
            let content = std::fs::read_to_string(&path).unwrap_or_default();
            out.push((rel.to_string_lossy().replace('\\', "/"), content));
        }
    }
}

/// Команды по типу проекта для `AGENTS.md` манифеста (rust/cs/generic).
fn harness_commands(kind: &str) -> &'static str {
    match kind {
        "rust" => {
            "- Формат: `cargo fmt`\n- Линт: `cargo clippy --all-targets -- -D warnings`\n- Тесты: `cargo test`\n- Гейт студии: `pwsh harness\\verify.ps1` (если проект — AIS; иначе TODO — свой гейт)"
        }
        "cs" => {
            "- Сборка: `dotnet build`\n- Selftest: TODO владельцу (своя команда selftest / тестов)\n- Гейт: `pwsh .\\verify.ps1`"
        }
        _ => {
            "- TODO владельцу: команды сборки\n- TODO владельцу: команды тестов\n- Гейт: `pwsh .\\verify.ps1`"
        }
    }
}

/// Политика гейтов/хуков манифеста (решение интегратора, 13.12.2026; B3):
/// гейты обязательны (имена — дословно из `$knownGates` в `harness/verify.ps1`
/// студии, не выдумывать), хуки `build-check` рекомендованы и по умолчанию
/// выключены до первого зелёного verify.
const fn harness_gates_policy_md() -> &'static str {
    "## Политика гейтов и хуков\n\n\
     - Гейты — ОБЯЗАТЕЛЬНЫ: `fmt`, `clippy` (`cargo clippy --all-targets -- -D warnings`), \
     `build`, `test`, `selftest`, `orphans`, `hex-gate`, `size-gate`, `skills-gate`, \
     `hygiene-gate`, `paths-gate`, `status-gate`, `kb-gate`, `deny-gate`, `routes-gate`, \
     `e2e-phase7`, `manifest-gate`, `vendor-gate`, `crypto-gate`, `calc-test-gate`. \
     Имена гейтов — дословно из `$knownGates` в `harness/verify.ps1` студии \
     (туда входят verify-гейты `skills-gate`, `kb-gate`, `routes-gate`); свой `verify.ps1` \
     обязан покрывать обязательные проверки под тип проекта, SKIP ≠ PASS.\n\
     - Хуки (`build-check`) — РЕКОМЕНДОВАНЫ, по умолчанию ВЫКЛЮЧЕНЫ. \
     TODO владельцу: включить `.claude/hooks/build-check.ps1` после первого зелёного verify.\n\n"
}

/// Шаблон `AGENTS.md` манифеста под тип проекта.
fn harness_agents_md(kind: &str, skills: &[String]) -> String {
    let kind_label = match kind {
        "rust" => "Rust",
        "cs" => "C#",
        _ => "generic",
    };
    let skills_text = if skills.is_empty() {
        "Скиллы не выбраны при сборке. Добавить позже: пересобери манифест \
         (включи скилл по имени из канона AIS (`.agents/skills`))."
            .to_string()
    } else {
        skills
            .iter()
            .map(|s| format!("- `skills/{s}/SKILL.md`"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    format!(
        "# AGENTS.md — правила проекта ({kind_label})\n\n\
         Собрано генератором харнеса ais (MVP): стартовая точка, правь под себя.\n\n\
         ## Что за проект\n\n\
         - Тип проекта: {kind_label} — TODO владельцу: одной строкой, что это за проект.\n\n\
         ## Команды\n\n\
         {}\n\n\
         {}\
         ## Запреты студии (не обсуждаются)\n\n\
         - Генерация — только через очередь ais; запуск ▶ — только владелец.\n\
         - Движки (ComfyUI, TTS, Blender, Ollama) напрямую не запускать.\n\
         - Результат генерации — только туда, куда указывает настройка студии (путь из настроек, не хардкод).\n\n\
         ## Скиллы (копии канона на момент сборки)\n\n\
         {skills_text}\n\n\
         ## Куда смотреть\n\n\
         - Этот файл — правила для агентов.\n\
         - `README-HARNESS.md` — что собрано, как применять и как откатить.\n\
         - `verify.ps1` — локальная проверка (заполни TODO под свой проект).\n\
         - `skills/<имя>/SKILL.md` — выбранные скиллы; канон — AIS (`.agents/skills`), \
         копии обновляются пересборкой манифеста.\n",
        harness_commands(kind),
        harness_gates_policy_md()
    )
}

/// Шаблон `README-HARNESS.md`: что собрано, как применять/откатить.
fn harness_readme_md(kind: &str, skills: &[String], file_paths: &[String]) -> String {
    let list = file_paths
        .iter()
        .map(|p| format!("- `{p}`"))
        .collect::<Vec<_>>()
        .join("\n");
    let skills_text = if skills.is_empty() {
        "без скиллов".to_string()
    } else {
        skills.join(", ")
    };
    format!(
        "# README-HARNESS — собранный харнес ({kind})\n\n\
         Скиллы: {skills_text}.\n\n\
         ## Что собрано\n\n\
         {list}\n\n\
         ## Как применять\n\n\
         Файлы уже записаны генератором (только внутри `AiRoot` студии) либо примени \
         из манифеста вручную: скопируй перечисленные файлы в корень проекта как есть. \
         Существующие файлы запись без `force` не перезаписывает — конфликт виден \
         в ошибке до записи.\n\n\
         ## Как откатить\n\n\
         Удали перечисленные выше файлы (они перечислены полностью). Если запись шла \
         с `force` поверх существовавших файлов — восстанови их из git/бэкапа проекта \
         (генератор бэкапов не делает).\n\n\
         ## Заметки\n\n\
         - `verify.ps1` — стаб с TODO под тип проекта, не копия гейта студии.\n\
         - Скиллы — копии канона AIS (`.agents/skills`) на момент сборки; \
         обновляются пересборкой манифеста, руками в проекте не правятся как канон.\n"
    )
}

/// Стаб `verify.ps1` под тип проекта: TODO-комментарии, честный `exit 0` заглушки.
fn harness_verify_ps1(kind: &str) -> String {
    let commands = match kind {
        "rust" => {
            "#   cargo fmt --check\n#   cargo clippy --all-targets -- -D warnings\n#   cargo test\n#   pwsh harness\\verify.ps1   (если проект — AIS)"
        }
        "cs" => "#   dotnet build\n#   TODO: команда selftest / тестов проекта",
        _ => "#   TODO владельцу: команда сборки\n#   TODO владельцу: команда тестов",
    };
    format!(
        "# verify.ps1 — СТАБ, собран генератором харнеса ais (тип: {kind}).\n\
         # TODO владельцу: замени заглушку своими проверками. Это НЕ копия verify студии.\n\n\
         $ErrorActionPreference = 'Stop'\n\
         Write-Host 'TODO: заполни verify.ps1 под свой проект'\n\
         {commands}\n\
         # TODO: проверки выше — раскомментируй и добавь свои; падающая проверка обязана exit 1.\n\
         exit 0\n"
    )
}

/// Детерминированная сборка манифеста харнеса из явного каталога канона
/// (публичный путь фасада зовёт её с [`skills_canon_dir`]; тесты — fixture-канон).
///
/// Файлы: `AGENTS.md`, `README-HARNESS.md`, `verify.ps1` и для каждого выбранного
/// скилла — `skills/<имя>/SKILL.md` (+ все файлы `references/` и прочих подпапок
/// скилла рекурсивно, если есть). Итог сортируется по пути — два вызова с одними
/// входами дают байт-в-байт равный результат. Неизвестный скилл — ошибка со
/// списком доступных (ASSUMPTIONS в шапке секции).
fn harness_manifest_from(
    canon: &Path,
    project_kind: &str,
    skills: &[String],
) -> Result<Vec<(String, String)>, ApiError> {
    let kind = harness_kind(project_kind);
    // Пустой выбор скиллов канон не требует (манифест из трёх шаблонных файлов);
    // с непустым — канон обязателен, неизвестный скилл виден по списку доступных.
    let available = if skills.is_empty() {
        Vec::new()
    } else {
        available_skills(canon)?
    };
    for skill in skills {
        if !available.iter().any(|a| a == skill) {
            return Err(ApiError::Harness(format!(
                "неизвестный скилл «{skill}»; доступны: {}",
                available.join(", ")
            )));
        }
    }
    let mut selected: Vec<String> = skills.to_vec();
    selected.sort();
    selected.dedup();
    let mut files: Vec<(String, String)> = Vec::new();
    let mut skill_files: Vec<(String, String)> = Vec::new();
    for skill in &selected {
        let dir = canon.join(skill);
        let mut under_skill: Vec<(String, String)> = Vec::new();
        collect_files_recursive(&dir, &dir, &mut under_skill);
        for (rel, content) in under_skill {
            skill_files.push((format!("skills/{skill}/{rel}"), content));
        }
    }
    files.push(("AGENTS.md".to_string(), harness_agents_md(kind, &selected)));
    files.push(("verify.ps1".to_string(), harness_verify_ps1(kind)));
    files.extend(skill_files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let paths: Vec<String> = files.iter().map(|(p, _)| p.clone()).collect();
    files.push((
        "README-HARNESS.md".to_string(),
        harness_readme_md(kind, &selected, &paths),
    ));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// Текстовые расширения для «создать любой файл» (H10): только то, что
/// безопасно писать агентом; исполняемые (`.exe`, `.ps1`, `.bat`, `.dll`) запрещены.
pub const ANY_FILE_EXTS: [&str; 12] = [
    "md", "txt", "json", "jsonl", "csv", "tsv", "yaml", "yml", "xml", "html", "ini", "toml",
];

/// Валидация относительного пути файла манифеста: непустой, не абсолютный,/// без `..` (компоненты — `Normal`/`CurDir` только; точка в начале отбрасывается
/// нормализацией вызывающего). Возвращает нормализованный путь через `/`.
fn validate_manifest_path(path: &str) -> Result<String, ApiError> {
    let p = Path::new(path);
    let bad = |why: &str| ApiError::Harness(format!("невалидный путь файла «{path}»: {why}"));
    if path.trim().is_empty() {
        return Err(bad("пустой путь"));
    }
    if p.is_absolute() || path.starts_with(['\\', '/']) || path.as_bytes().get(1) == Some(&b':') {
        return Err(bad("абсолютные пути запрещены"));
    }
    let mut parts: Vec<String> = Vec::new();
    for comp in p.components() {
        match comp {
            std::path::Component::Normal(os) => parts.push(os.to_string_lossy().into_owned()),
            std::path::Component::CurDir => {}
            _ => return Err(bad("компоненты `..`, корень и префиксы запрещены")),
        }
    }
    if parts.is_empty() {
        return Err(bad("пустой путь"));
    }
    Ok(parts.join("/"))
}

impl ReadFacade {
    /// Генератор промптов (MVP, ASSUMPTIONS в шапке секции): идея → готовый промпт
    /// настроенным LLM-бэкендом студии ([`studio_media::LlmClient`] — тот же клиент,
    /// что создаёт `rewrite_stages`; существующего нестримового вызова нет —
    /// `chat` с пустым `on_token` возвращает полный ответ). `kind`: `"image"` —
    /// шаблон генерации изображения, всё остальное — обычная задача.
    /// Модель недоступна (бэкенд не отвечает) → честная ошибка с причиной; в очередь
    /// ничего не ставится никогда.
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — пустая идея или LLM-бэкенд недоступен.
    pub fn generate_prompt(&self, idea: &str, kind: &str) -> Result<String, ApiError> {
        let idea = idea.trim();
        if idea.is_empty() {
            return Err(ApiError::Harness(
                "пустая идея: генератор промптов ждёт текст идеи".to_string(),
            ));
        }
        let system = prompt_system(kind);
        let mut settings = self.settings();
        // Модель переписчика - по роли из реестра (H3): реестр пуст - прежний LlmModel.
        // Провайдер и адрес записи тоже применяются, если объявлены.
        if let Some(entry) = settings.model_for_role("rewrite").cloned() {
            settings.llm_model = entry.id;
            if let Some(backend) = studio_core::settings::backend_of(&entry.provider) {
                settings.llm_backend = backend.to_string();
            }
            if let Some(endpoint) = entry.endpoint.filter(|e| !e.trim().is_empty()) {
                settings.llm_base_url = endpoint;
            }
        }
        let idea = idea.to_string();
        let system = system.to_string();
        // Синхронный фасад зовёт асинхронный адаптер на выделенном потоке со своим
        // runtime (паттерн `free_loaded_engines`): HTTP-обработчик — std-поток,
        // вложенный runtime там нельзя.
        let joined = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("runtime генератора не поднялся: {e}"))?;
            runtime.block_on(async move {
                let cfg = studio_media::MediaConfig::from_settings(&settings);
                let llm = studio_media::LlmClient::new(&settings, cfg.clone())
                    .map_err(|e| format!("LLM-бэкенд не настроен: {e}"))?;
                let cancel = tokio_util::sync::CancellationToken::new();
                if !llm.alive(&cancel).await {
                    return Err(format!(
                        "LLM-бэкенд не отвечает (модель {}): проверь, что переписчик \
                         студии запущен (настройки LLM), либо попробуй позже",
                        settings.llm_model
                    ));
                }
                let opts = studio_media::ChatOptions::new(&cfg);
                llm.chat(&system, &idea, &opts, |_| {}, &cancel)
                    .await
                    .map_err(|e| format!("LLM не сгенерировала промпт: {e}"))
            })
        })
        .join();
        match joined {
            Ok(Ok(prompt)) if !prompt.trim().is_empty() => Ok(prompt),
            Ok(Ok(_)) => Err(ApiError::Harness("LLM вернула пустой промпт".to_string())),
            Ok(Err(why)) => Err(ApiError::Harness(format!("генератор промптов: {why}"))),
            Err(_) => Err(ApiError::Harness(
                "генератор промптов упал (поток LLM завершился аварийно)".to_string(),
            )),
        }
    }

    /// Манифест харнеса под проект (MVP): детерминированно собирает файлы
    /// (`AGENTS.md`, `README-HARNESS.md`, `verify.ps1`-стаб, копии выбранных
    /// скиллов канона) — см. [`harness_manifest_from`]. На диск ничего не пишет;
    /// запись — только [`Self::apply_harness`].
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — канон скиллов не найден или скилл вне канона
    /// (со списком доступных).
    pub fn harness_manifest(
        &self,
        project_kind: &str,
        skills: &[String],
    ) -> Result<Vec<(String, String)>, ApiError> {
        let canon = skills_canon_dir(&self.settings());
        harness_manifest_from(&canon, project_kind, skills)
    }

    /// Документы базы знаний (`<AiRoot>\docs\*.md`), по алфавиту.
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] - каталог docs не читается.
    pub fn docs_list(&self) -> Result<Vec<String>, ApiError> {
        let dir = Path::new(&self.settings().ai_root).join("docs");
        let entries = std::fs::read_dir(&dir)
            .map_err(|e| ApiError::Harness(format!("docs не читается: {} ({e})", dir.display())))?;
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().to_str().map(ToOwned::to_owned))
            .filter(|n| n.to_ascii_lowercase().ends_with(".md"))
            .collect();
        names.sort();
        Ok(names)
    }

    /// Текст документа базы знаний по имени (`docs\<имя>`): только `.md` и только
    /// внутри docs (никаких `..` и разделителей пути).
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] - имя не `.md`/содержит путь, файла нет или ошибка чтения.
    pub fn docs_read(&self, name: &str) -> Result<String, ApiError> {
        let clean = name.trim();
        let ok_name = !clean.is_empty()
            && clean.to_ascii_lowercase().ends_with(".md")
            && !clean.contains(['\\', '/', ':'])
            && clean != "..";
        if !ok_name {
            return Err(ApiError::Harness(format!(
                "недопустимое имя документа «{name}»: нужно имя .md без пути"
            )));
        }
        let path = Path::new(&self.settings().ai_root).join("docs").join(clean);
        std::fs::read_to_string(&path)
            .map_err(|e| ApiError::Harness(format!("не удалось прочитать {}: {e}", path.display())))
    }

    /// Явный локальный каталог имеет приоритет. При его отсутствии
    /// доступны рекомендации из поставки без записи файлов и доступа к сети.
    ///
    /// # Errors
    /// Ошибки чтения существующего каталога передаются вызывающей стороне.
    pub fn catalog_json(&self) -> Result<String, ApiError> {
        if !matches!(
            self.storage_status(),
            studio_core::settings::StorageStatus::Available
        ) {
            return Err(ApiError::Harness("Сначала подключите хранилище".into()));
        }
        let path = self.settings().data_dir().join("catalog.json");
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                Ok(include_str!("../../studio-market/data/catalog.json").to_owned())
            }
            Err(err) => Err(ApiError::Harness(format!(
                "каталог не читается: {} ({err})",
                path.display()
            ))),
        }
    }

    /// Реестр моделей и корней (`data\models.json`): один источник «где что лежит».    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — файла нет или он невалиден (с причиной).
    pub fn models_registry(&self) -> Result<studio_core::models::ModelsRegistry, ApiError> {
        studio_core::models::ModelsRegistry::load(&self.settings().models_registry_path())
            .map_err(ApiError::Harness)
    }

    /// Скиллы канона для панели харнеса (те же имена, что принимает
    /// [`Self::harness_manifest`]); отсортированы. Ошибка — канон не найден.
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — канон скиллов не найден.
    pub fn harness_skills(&self) -> Result<Vec<String>, ApiError> {
        available_skills(&skills_canon_dir(&self.settings()))
    }

    /// Цель записи внутри `AiRoot` (общая для [`Self::apply_harness`] и
    /// [`Self::export_harness`]): абсолютный путь допустим только если уже
    /// внутри; относительный резолвится от корня с нормализацией `..`/`.`.
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — цель вне `AiRoot`.
    fn resolve_inside_ai_root(&self, target_rel: &str) -> Result<PathBuf, ApiError> {
        let ai_root = self.settings().ai_root;
        let root_full = studio_core::sandbox::full_path(&ai_root);
        let target_full = if Path::new(target_rel).is_absolute() {
            studio_core::sandbox::full_path(target_rel)
        } else if target_rel.trim().is_empty() {
            root_full.clone()
        } else {
            studio_core::sandbox::full_path(&root_full.join(target_rel).to_string_lossy())
        };
        let inside =
            target_full == root_full || studio_core::sandbox::under(&ai_root, &target_full);
        if !inside {
            return Err(ApiError::Harness(format!(
                "цель записи вне AiRoot: «{target_rel}» (запись разрешена только внутри AiRoot студии)"
            )));
        }
        Ok(target_full)
    }

    /// Экспорт манифеста в ДЕТЕРМИНИРОВАННЫЙ zip внутри `AiRoot` (H7): тот же
    /// манифест — те же байты. Возвращает (путь к файлу, размер в байтах).
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — цель вне `AiRoot`, недопустимое имя архива,
    /// слишком большой манифест или ошибка диска.
    pub fn export_harness(
        &self,
        target_rel: &str,
        name: &str,
        files: &[(String, String)],
    ) -> Result<(String, usize), ApiError> {
        let target_full = self.resolve_inside_ai_root(target_rel)?;
        let clean = name.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            return Err(ApiError::Harness(format!(
                "недопустимое имя архива «{name}»: разрешены буквы, цифры, точка, дефис и подчёркивание"
            )));
        }
        let bytes =
            studio_core::harness::zip_store(files).map_err(|e| ApiError::Harness(e.to_string()))?;
        std::fs::create_dir_all(&target_full).map_err(|e| {
            ApiError::Harness(format!(
                "не удалось создать каталог {}: {e}",
                target_full.display()
            ))
        })?;
        let dest = target_full.join(format!("{clean}.zip"));
        std::fs::write(&dest, &bytes).map_err(|e| {
            ApiError::Harness(format!("не удалось записать {}: {e}", dest.display()))
        })?;
        Ok((dest.display().to_string(), bytes.len()))
    }

    /// «Создать любой файл» (H10): пишет ТЕКСТОВЫЙ файл по относительному пути
    /// внутри `AiRoot` (та же песочница, что у манифеста харнеса). Разрешены
    /// только текстовые расширения [`ANY_FILE_EXTS`]; без `force` существующий
    /// файл не перезаписывается. Возвращает число записанных байт.
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — путь невалиден/вне `AiRoot`, расширение не из
    /// списка, файл уже есть без `force`, ошибка диска.
    pub fn write_any_file(
        &self,
        rel_path: &str,
        content: &str,
        force: bool,
    ) -> Result<usize, ApiError> {
        let rel = validate_manifest_path(rel_path)?;
        let ext = Path::new(&rel)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if !ANY_FILE_EXTS.contains(&ext.as_str()) {
            return Err(ApiError::Harness(format!(
                "недопустимый тип файла «{ext}»: разрешены {}",
                ANY_FILE_EXTS.join(", ")
            )));
        }
        let target = self.resolve_inside_ai_root(&rel)?;
        if !force && target.exists() {
            return Err(ApiError::Harness(format!(
                "файл уже есть: «{rel}» (нужен force, чтобы перезаписать)"
            )));
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                ApiError::Harness(format!(
                    "не удалось создать каталог {}: {e}",
                    parent.display()
                ))
            })?;
        }
        std::fs::write(&target, content).map_err(|e| {
            ApiError::Harness(format!("не удалось записать {}: {e}", target.display()))
        })?;
        Ok(content.len())
    }

    /// Применение манифеста харнеса на диск (MVP): пишет ТОЛЬКО внутри `AiRoot`
    /// (`target_rel` резолвится от `AiRoot` песочницей core — выход `..`/абсолютным
    /// путём наружу → отказ). Без `force` существующие файлы не перезаписывает:
    /// сначала полный список конфликтов в [`ApiError::HarnessConflict`], запись не
    /// начинается. С `force` — перезаписывает. Пути файлов валидируются
    /// [`validate_manifest_path`].
    ///
    /// # Errors
    ///
    /// [`ApiError::Harness`] — цель вне `AiRoot`, невалидный/дублирующийся путь
    /// файла, ошибка диска; [`ApiError::HarnessConflict`] — конфликты без `force`.
    pub fn apply_harness(
        &self,
        target_rel: &str,
        files: &[(String, String)],
        force: bool,
    ) -> Result<Vec<String>, ApiError> {
        let target_full = self.resolve_inside_ai_root(target_rel)?;
        // Валидация и сортировка путей (стабильный порядок записи и ответа).
        let mut normalized: Vec<(String, String)> = Vec::with_capacity(files.len());
        for (path, content) in files {
            normalized.push((validate_manifest_path(path)?, content.clone()));
        }
        normalized.sort_by(|a, b| a.0.cmp(&b.0));
        for pair in normalized.windows(2) {
            if pair[0].0 == pair[1].0 {
                return Err(ApiError::Harness(format!(
                    "дублирующийся путь в манифесте: «{}»",
                    pair[0].0
                )));
            }
        }
        // Конфликты — ДО записи: частичной записи при отказе нет.
        if !force {
            let conflicts: Vec<String> = normalized
                .iter()
                .filter(|(rel, _)| target_full.join(rel).exists())
                .map(|(rel, _)| rel.clone())
                .collect();
            if !conflicts.is_empty() {
                return Err(ApiError::HarnessConflict(conflicts));
            }
        }
        let mut written: Vec<String> = Vec::with_capacity(normalized.len());
        for (rel, content) in &normalized {
            let dest = target_full.join(rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    ApiError::Harness(format!("не удалось создать каталог для «{rel}»: {e}"))
                })?;
            }
            std::fs::write(&dest, content)
                .map_err(|e| ApiError::Harness(format!("не удалось записать «{rel}»: {e}")))?;
            written.push(rel.clone());
        }
        Ok(written)
    }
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

    #[test]
    fn skills_canon_separates_checkout_and_data_root() {
        let root = tmp_dir("canon");
        let data = root.join("data-root");
        let repo = root.join("repos/ais");
        let exe = repo.join("target/release/ais.exe");
        let resolve = || find_skills_canon(&data, Some(&exe), &root);
        let configured = data.join("ais/.agents/skills");
        let legacy = data.join("studio-rs/.agents/skills");
        let old_cwd = root.join("studio-rs/.agents/skills");
        fs::create_dir_all(root.join(".agents/skills")).expect("unrelated skills");
        assert_eq!(resolve(), configured);
        fs::create_dir_all(&old_cwd).expect("old working directory");
        assert_eq!(resolve(), old_cwd);
        fs::create_dir_all(repo.join("crates/studio-api")).expect("workspace");
        fs::write(repo.join("Cargo.toml"), "[workspace]").expect("manifest");
        fs::write(repo.join("crates/studio-api/Cargo.toml"), "[package]").expect("crate");
        assert_eq!(resolve(), repo.join(".agents/skills"));
        fs::create_dir_all(&legacy).expect("legacy");
        assert_eq!(resolve(), legacy);
        fs::create_dir_all(&configured).expect("ais");
        assert_eq!(resolve(), configured);
        fs::remove_dir_all(&root).expect("cleanup");
    }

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
            fs::create_dir_all(dir.join("data")).expect("app-каталог");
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
            fs::write(self.settings.data_dir().join("recipes.json"), text)
                .expect("recipes.json пишется");
        }

        fn with_projects(&self, text: &str) {
            fs::write(self.settings.data_dir().join("projects.json"), text)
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

    /// Минимальный снимок health для фасад-тестов инцидентов (пустые индикаторы
    /// не нужны — проверяется только поле `incidents` канала снимка).
    fn minimal_health_snapshot() -> crate::health::HealthSnapshot {
        crate::health::HealthSnapshot {
            gpu: None,
            free_ram_gb: None,
            disk_free_gb: None,
            disk_name: String::new(),
            comfy_alive: false,
            comfy_proc_visible: false,
            ollama_alive: false,
            llm_loaded_gb: 0.0,
            llm_loaded_names: Vec::new(),
            net_ok: None,
            processes: Vec::new(),
            incidents: crate::health::IncidentsHealth::default(),
            audit_write_failures: 0,
        }
    }

    #[test]
    fn health_snapshot_incidents_skip_broken_and_missing_is_empty() {
        let f = Fixture::new("incidents");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);

        // Файла нет → фасад отдаёт пусто (не «всё хорошо» выдумкой: просто 0 записей).
        assert_eq!(
            facade.incidents_health(),
            crate::health::IncidentsHealth::default(),
            "нет incidents.jsonl — пустая сводка"
        );

        // Две валидные записи в формате guard (AiRoot/logs, НЕ app/logs) + битая.
        let logs = crate::guard::logs_dir(&f.ai_root);
        fs::create_dir_all(&logs).expect("logs-каталог");
        fs::write(
            logs.join("incidents.jsonl"),
            "{\"ts\":1000,\"kind\":\"watchdog\",\"channel\":\"mcp\",\"actor\":\"t\",\"action\":\"cancel\",\"count\":3,\"windowSec\":60,\"limit\":3}\n\
             {битая строка\n\
             {\"ts\":2000,\"kind\":\"watchdog\",\"channel\":\"acp\",\"actor\":\"s\",\"action\":\"prompt\",\"count\":5,\"windowSec\":60,\"limit\":5}\n",
        )
        .expect("incidents.jsonl пишется");

        let direct = facade.incidents_health();
        assert_eq!(direct.total, 2, "битая строка пропущена: {direct:?}");
        assert_eq!(direct.recent.len(), 2);
        assert_eq!(direct.recent[1].action, "prompt");

        // Снимок — единственный канал: после set_health_snapshot фасад сам
        // перезаполнил incidents из своего AiRoot тем же ридером.
        facade.set_health_snapshot(minimal_health_snapshot());
        let snapshot = facade.health_snapshot().expect("снимок положен");
        assert_eq!(
            snapshot.incidents.total, 2,
            "снимок содержит 2: {snapshot:?}"
        );
        assert_eq!(snapshot.incidents.recent.len(), 2);
        assert_eq!(snapshot.incidents.recent[0].action, "cancel");
        assert_eq!(snapshot.incidents.recent[1].count, Some(5));
    }

    #[test]
    fn health_indicators_with_queued_item_does_not_self_deadlock() {
        // Аудит §2, КРИТ: health_indicators держал settings_lock через
        // queue_snapshot → eta_per_variant снова брал тот же Mutex (холодный
        // ETA-кэш, непустая очередь) — поток висел навсегда. Вызов — в отдельном
        // потоке с таймаутом: регрессия падает тестом, а не вешает прогон.
        let (_f, _queue, facade) = full_setup("health-deadlock");
        facade.enqueue(&valid_payload()).expect("постановка");
        facade.set_health_snapshot(minimal_health_snapshot());
        let facade = Arc::new(facade);
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = Arc::clone(&facade);
        std::thread::spawn(move || {
            let _ = tx.send(worker.health_indicators());
        });
        let indicators = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("health_indicators завершился (не самодедлок на settings_lock)");
        assert!(
            indicators.iter().any(|i| i.key == "comfy"),
            "индикатор comfy в списке: {indicators:?}"
        );
    }

    #[test]
    fn free_pc_on_dead_engines_is_empty_summary_not_panic() {
        // Задача 7.5, тест (а): temp AiRoot, движки на мёртвом порту :9 — free_pc
        // не паникует и не придумывает сводку; proc-kill инъекция (образец health)
        // видна в killed без живых процессов.
        let dir = tmp_dir("free-pc");
        fs::create_dir_all(dir.join("data")).expect("app-каталог");
        let ai_root = dir.to_string_lossy().replace('\\', "/");
        let settings_path = dir.join("settings.json");
        fs::write(
            &settings_path,
            format!(
                "{{ \"AiRoot\": \"{ai_root}\", \"ComfyUrl\": \"http://127.0.0.1:9\", \"OllamaUrl\": \"http://127.0.0.1:9\" }}"
            ),
        )
        .expect("settings.json пишется");
        let settings = Settings::load(&settings_path);
        let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
        let facade = ReadFacade::open(settings, queue);

        let summary = facade.free_pc();
        assert_eq!(
            summary,
            FreePcSummary::default(),
            "без идущей задачи, живых движков и proc-kill сводка пуста"
        );

        facade.set_proc_kill(Arc::new(|| vec!["ComfyUI (PID 4242)".to_owned()]));
        let summary = facade.free_pc();
        assert_eq!(
            summary.killed,
            vec!["ComfyUI (PID 4242)".to_owned()],
            "подписи колбэка cli — в сводке как есть"
        );
        assert!(
            summary.stopped.is_none() && summary.freed.is_empty(),
            "остальное по-прежнему пусто: {summary:?}"
        );
    }

    #[test]
    fn open_reads_settings_recipes_projects() {
        let (f, _queue, facade) = full_setup("open");
        // Настройки — с диска (реальный settings.json).
        assert_eq!(facade.settings().ai_root, f.ai_root);
        assert!(
            facade.broken_recipes().is_empty(),
            "открыто с диска: битых рецептов нет"
        );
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
        assert!(snap.rows.is_empty(), "пустая очередь: строк нет");
        assert_eq!(snap.counts, StatusCounts::default());
    }

    #[test]
    fn media_brief_queue_and_restore() {
        let f = Fixture::new("media_brief");
        f.with_recipes(
            r#"[
            {"key":"photo","kind":"Images","engine":"comfy","workflow":"photo.json"},
            {"key":"video","kind":"Videos","engine":"comfy","workflow":"video.json"},
            {"key":"mesh","kind":"3d","engine":"comfy","workflow":"mesh.json"},
            {"key":"music","kind":"Audio","engine":"comfy","workflow":"music.json"},
            {"key":"voice","kind":"Audio","engine":"tts"}
        ]"#,
        );
        let q = f.queue_arc();
        let facade = f.facade(&q);
        owner_load(&facade, &q);
        for kind in ["photo", "video", "mesh", "music", "voice"] {
            let mut p = serde_json::json!({
                "recipe":kind, "topic":"Demo", "enqueue":true, "mode":"raw",
                "mediaBrief":{
                    "job":{"recipe":kind,"topic":"Demo","text":"Только реплика"},
                    "goal":"план","output":"формат","kind":kind,
                    "objects":[{
                        "name":"имя","role":"роль","box":[0,0,1,1],"time":[0,1],
                        "surface":"металл","light":"окно","optics":"макро",
                        "continuity":"прямо","camera":"слева","beats":"пауза",
                        "scale":"метр","geometry":"куб","identity":"бас",
                        "delivery":"внятно","mix":"ровно","form":"кода","tempo":"120",
                        "zones":[{"part":"край","detail":"мягко","check":"стык"}]
                    }]
                }
            });
            let item = facade.enqueue(p.as_object().unwrap()).unwrap();
            assert!(!item.auto);
            assert_eq!(item.payload["mediaBrief"], p["mediaBrief"]);
            let job = facade.restore(&item.payload).unwrap();
            if kind == "voice" {
                assert_eq!(job.idea, "Только реплика");
                assert!(job.voice_instruct.unwrap().contains("внятно"));
            } else {
                assert!(job.idea.contains("мягко"));
            }
            let mut mismatch = p.clone();
            let wrong = if kind == "voice" { "music" } else { "voice" };
            mismatch["recipe"] = Value::from(wrong);
            mismatch["mediaBrief"]["job"]["recipe"] = Value::from(wrong);
            assert!(facade.enqueue(mismatch.as_object().unwrap()).is_err());
            if kind == "voice" {
                p["mediaBrief"]["job"]["text"] = Value::from("???");
                assert!(facade.enqueue(p.as_object().unwrap()).is_err());
                p["mediaBrief"]["job"]["text"] = Value::from("Только реплика");
            }
            p["mediaBrief"]["objects"][0]["zones"] = serde_json::json!([]);
            assert!(facade.enqueue(p.as_object().unwrap()).is_err());
            assert!(facade.restore(&p).is_err());
        }
        assert_eq!(facade.queue_snapshot().rows.len(), 5);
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
            .build_job_for(&req, None)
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
    fn replay_does_not_require_the_original_file() {
        let (f, queue, facade) = full_setup("receipt");
        let doc = f.settings.data_dir().join("input.md");
        fs::write(
            &doc,
            "Текст отдельного учебного фильма для проверки повторной отправки.",
        )
        .unwrap();
        let payload = serde_json::json!({"recipe":"film-test","topic":"Ponial","name":"03-Threading/Lock",
            "textFile":doc,"request_id":"file-test"});
        let payload = payload.as_object().unwrap();
        let item = facade.enqueue(payload).unwrap();
        fs::rename(&doc, doc.with_extension("archived")).unwrap();
        assert!(facade.build_payload(payload).is_err());
        assert_eq!(facade.enqueue(payload).unwrap().id, item.id);
        assert_eq!(queue.snapshot().len(), 1);
    }

    #[test]
    fn enqueue_film_default_group_and_text_file_in_sandbox() {
        let f = Fixture::new("film");
        f.with_recipes(RECIPES_JSON);
        // Текст урока ВНУТРИ песочницы (AiRoot) — реальный файл (Program.cs:249–255).
        let doc = f.settings.data_dir().join("doc.md");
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
    fn restore_preserves_project_style_and_voice() {
        // Аудит §2, СУЩ: восстановление — фасадным путём (реестр проектов +
        // голос библиотеки); демоновский make::restore_job их терял.
        let (f, _queue, facade) = full_setup("restore-project-voice");
        let (voice_id, _) = facade
            .voice_add(serde_json::json!({
                "name": "Тёплая Аня", "recipe": "photo-test",
                "instruct": "тёплая, спокойная", "ref": "ref.wav", "stress": "plus"
            }))
            .expect("голос добавлен");
        let mut payload = valid_payload();
        payload.insert("projectId".into(), Value::String("p2".into()));
        payload.insert("voiceId".into(), Value::String(voice_id));
        let item = facade.enqueue(&payload).expect("постановка");
        let before = item.job.as_ref().expect("job постановки");
        assert_eq!(before.project_id.as_deref(), Some("p2"));
        // p2 в PROJECTS_JSON: style «спокойный свет».
        assert_eq!(before.style.as_deref(), Some("спокойный свет"));
        assert_eq!(before.voice_name.as_deref(), Some("Тёплая Аня"));

        // «Перезапуск»: новый фасад + новая очередь на том же queue.json.
        let queue2 = f.queue_arc();
        let facade2 = f.facade(&queue2);
        owner_load(&facade2, &queue2);
        let it = queue2.find(&item.id).expect("элемент найден");
        let job = it.job.as_ref().expect("job восстановлен");
        assert_eq!(
            job.project_id.as_deref(),
            Some("p2"),
            "проект не потерян при restore"
        );
        assert_eq!(
            job.style.as_deref(),
            Some("спокойный свет"),
            "стиль проекта не потерян при restore"
        );
        assert_eq!(
            job.voice_name.as_deref(),
            Some("Тёплая Аня"),
            "голос не потерян при restore"
        );
        assert_eq!(
            job.voice_instruct.as_deref(),
            before.voice_instruct.as_deref(),
            "instruct голоса не потерян при restore"
        );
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
            norm(&sv.data_dir).ends_with("/data"),
            "data_dir: {}",
            sv.data_dir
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
    fn settings_edit_persists_to_disk_and_memory() {
        // 6.4b happy-path: валидное значение — в памяти фасада и на диске.
        let f = Fixture::new("edit-ok");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        facade.update_default_count(7).expect("валидный count");
        facade.update_rewrite_mode("local").expect("валидный режим");
        let view = facade.settings_view();
        assert_eq!(view.default_count, 7, "в памяти фасада");
        assert_eq!(view.rewrite_mode, "local", "в памяти фасада");
        let path = std::path::Path::new(&f.ai_root).join("settings.json");
        let reloaded = Settings::load(&path);
        assert_eq!(reloaded.default_count, 7, "на диске settings.json");
        assert_eq!(reloaded.rewrite_mode, "local", "на диске settings.json");
    }

    #[test]
    fn settings_edit_invalid_leaves_memory_and_disk_untouched() {
        // 6.4b негативы: отказ валидации — дословно, без записи и без мутации.
        let f = Fixture::new("edit-bad");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let path = std::path::Path::new(&f.ai_root).join("settings.json");
        let before = fs::read(&path).expect("settings.json читается");
        let err = facade
            .update_default_count(0)
            .expect_err("count 0 вне диапазона ядра");
        assert!(matches!(err, ApiError::Settings(_)), "получено: {err}");
        assert!(err.to_string().contains("Вариантов по умолчанию"), "{err}");
        let err = facade
            .update_rewrite_mode("bogus")
            .expect_err("неизвестный режим");
        assert!(matches!(err, ApiError::Settings(_)), "получено: {err}");
        assert_eq!(facade.settings_view().default_count, 3, "память не тронута");
        assert_eq!(
            facade.settings_view().rewrite_mode,
            "web",
            "память не тронута"
        );
        let after = fs::read(&path).expect("settings.json читается");
        assert_eq!(before, after, "диск не тронут при отказе валидации");
    }

    #[test]
    fn append_plugins_scans_validates_and_checks() {
        // Plugins.Append (Recipes.cs:135–157): валидный плагин принят с
        // plugin_dir и проблемами Check; битые — Broken с причинами дословно.
        let f = Fixture::new("plugins");
        let root = std::path::Path::new(&f.ai_root)
            .join("data")
            .join("plugins");
        // goodplug: граф на месте, промпт отсутствует → одна проблема.
        let good = root.join("goodplug");
        std::fs::create_dir_all(good.join("workflows")).expect("каталог плагина");
        std::fs::write(good.join("workflows").join("wf.json"), "{}").expect("граф");
        std::fs::write(
            good.join("plugin.json"),
            r#"{ "key": "goodplug", "version": "1.2", "engine": "comfy", "kind": "Images",
                "workflow": "workflows/wf.json", "prompt": "prompts/p.md",
                "uses": [{ "name": "m", "license": "GPL-3.0", "file": "m.safetensors" }] }"#,
        )
        .expect("манифест");
        // nop: папка без манифеста.
        std::fs::create_dir_all(root.join("nomanifest")).expect("каталог");
        // mismatch: key не совпадает с папкой.
        let bad = root.join("folderx");
        std::fs::create_dir_all(&bad).expect("каталог");
        std::fs::write(
            bad.join("plugin.json"),
            r#"{ "key": "other", "version": "1" }"#,
        )
        .expect("манифест");
        let mut recipes = vec![studio_core::Recipe {
            key: "photo".to_owned(),
            ..studio_core::Recipe::default()
        }];
        let mut broken = Vec::new();
        append_plugins(&f.settings, &mut recipes, &mut broken);
        assert_eq!(recipes.len(), 2, "базовый + goodplug: {recipes:?}");
        let plug = recipes
            .iter()
            .find(|r| r.key == "goodplug")
            .expect("плагин принят");
        assert!(plug.plugin_dir.is_some(), "plugin_dir выставлен");
        assert!(
            plug.problems.iter().any(|p| p.contains("промпт")),
            "нет промпта — проблема: {:?}",
            plug.problems
        );
        assert!(
            plug.problems.iter().any(|p| p.contains("нет модели")),
            "нет модели — проблема: {:?}",
            plug.problems
        );
        assert!(
            plug.problems.iter().any(|p| p.contains("лицензии нет")),
            "GPL вне белого списка: {:?}",
            plug.problems
        );
        let whys: Vec<String> = broken
            .iter()
            .map(|b| format!("{}: {}", b.what, b.why))
            .collect();
        assert!(
            whys.iter().any(|w| w.contains("нет plugin.json")),
            "nomanifest в broken: {whys:?}"
        );
        assert!(
            whys.iter().any(|w| w.contains("не совпадает с папкой")),
            "mismatch в broken: {whys:?}"
        );
    }

    #[test]
    fn plugin_check_min_vram_text_matches_csharp_format() {
        // Recipes.cs:199: формат {0.#} — целое без десятичной части ("16", не "16.0").
        let f = Fixture::new("plugins-vram");
        let recipe = studio_core::Recipe {
            key: "plug".to_owned(),
            engine: studio_core::Engine::Comfy,
            requires: studio_core::PluginRequires {
                min_vram_gb: 16.0,
                ..studio_core::PluginRequires::default()
            },
            ..studio_core::Recipe::default()
        };
        let problems = plugin_check::<std::collections::hash_map::RandomState>(
            &f.settings,
            &recipe,
            8.0,
            None,
        );
        assert!(
            problems
                .iter()
                .any(|p| p == "видеопамяти не хватает: нужно 16 ГБ, есть 8 ГБ"),
            "{problems:?}"
        );
    }

    #[test]
    fn review_roundtrip_create_pair_decide() {
        // Create → detail → SetPair → Decide: файл на диске — полный цикл C#.
        let f = Fixture::new("reviews-flow");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let rid = facade
            .review_create(serde_json::json!({
                "title": "Голос", "question": "Кто лучше?",
                "pairs": [{"a": {"path": "a.wav"}, "b": {"path": "b.wav"}}]
            }))
            .expect("создана");
        assert!(rid.contains('-'), "id штамп+hex: {rid}");
        let detail = facade.review_detail(&rid).expect("detail");
        assert_eq!(detail["id"], serde_json::json!(rid));
        assert_eq!(detail["status"], serde_json::json!("open"));
        facade
            .review_set_pair(
                &rid,
                0,
                &serde_json::json!({"verdict": "b", "comment": "теплее"}),
            )
            .expect("verdict b");
        facade
            .review_decide(
                &rid,
                &serde_json::json!({"decision": "approve-b", "comment": "ок"}),
            )
            .expect("decide");
        let after = facade.review_detail(&rid).expect("detail после");
        assert_eq!(after["pairs"][0]["verdict"], serde_json::json!("b"));
        assert_eq!(after["tally"]["b"], serde_json::json!(1));
        assert_eq!(after["status"], serde_json::json!("done"));
        assert_eq!(after["decision"], serde_json::json!("approve-b"));
        // Неверный verdict — отказ дословно.
        let err = facade
            .review_set_pair(&rid, 0, &serde_json::json!({"verdict": "zzz"}))
            .expect_err("verdict вне словаря");
        assert!(err.to_string().contains("zzz"), "{err}");
        // Плохой id — отказ.
        assert!(facade.review_detail("../escape").is_err());
    }

    #[test]
    fn review_items_set_and_prune() {
        let f = Fixture::new("reviews-items");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let rid = facade
            .review_create(serde_json::json!({
                "title": "Доска", "kind": "image", "scale": 5,
                "items": [
                    {"id": "01", "label": "A", "path": "gone.png"},
                    {"id": "02", "label": "B", "path": "keep.png"}
                ]
            }))
            .expect("создана");
        facade
            .review_set_item(
                &rid,
                "02",
                &serde_json::json!({"rating": 5, "verdict": "take"}),
            )
            .expect("оценка");
        let err = facade
            .review_set_item(&rid, "02", &serde_json::json!({"rating": 9}))
            .expect_err("rating вне шкалы");
        assert!(err.to_string().contains("вне шкалы"), "{err}");
        // Prune: gone.png удалён — элемент 01 вычищен из открытой карточки.
        facade
            .review_prune(&["gone.png".to_owned()])
            .expect("prune");
        let detail = facade.review_detail(&rid).expect("detail");
        let labels: Vec<String> = detail["items"]
            .as_array()
            .expect("items")
            .iter()
            .filter_map(|it| it.get("id").and_then(Value::as_str).map(ToOwned::to_owned))
            .collect();
        assert_eq!(labels, vec!["02".to_owned()], "01 вычищен, 02 остался");
    }

    #[test]
    fn voices_add_find_update_delete_roundtrip() {
        let f = Fixture::new("voices");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let (id, existed) = facade
            .voice_add(serde_json::json!({
                "name": "Тёплая Аня", "recipe": "voice", "instruct": "тёплая",
                "sample": "D:\\s.wav", "favorite": true
            }))
            .expect("голос добавлен");
        assert!(!existed);
        assert!(id.starts_with("Тёплая-Аня-"), "slug id: {id}");
        // Дубль по FindSame (тот же sample) — существующий, без копии.
        let (id2, existed2) = facade
            .voice_add(serde_json::json!({"name": "Другая", "sample": "D:\\s.wav"}))
            .expect("дубль найден");
        assert_eq!(id2, id);
        assert!(existed2);
        // Поиск по имени регистронезависимо.
        let found = facade.voice_find("тёплая аня").expect("найден по имени");
        assert_eq!(found.0, id);
        // Args клона.
        let args = facade.voice_args(&id).expect("args");
        assert!(args.is_empty(), "без ref — пусто: {args:?}");
        facade
            .voice_update(&id, &serde_json::json!({"favorite": false, "notes": "ок"}))
            .expect("update");
        let after = facade.voice_find(&id).expect("после update");
        assert_eq!(after.1.favorite, Some(false));
        assert_eq!(after.1.notes, "ок");
        facade.voice_delete(&id).expect("delete");
        assert!(facade.voice_find(&id).is_none(), "удалён");
        // Без имени — отказ дословно.
        let err = facade
            .voice_add(serde_json::json!({"recipe": "voice"}))
            .expect_err("без имени");
        assert!(err.to_string().contains("у голоса нужно имя"), "{err}");
    }

    #[test]
    fn dict_set_list_delete_roundtrip() {
        let f = Fixture::new("dict");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        facade
            .dict_set("stress", "сенсорный", "сенсОрный")
            .expect("ударение принято");
        facade
            .dict_set("replace", "GPT", "джи пи ти")
            .expect("замена принята");
        let list = facade.dict_list();
        assert_eq!(list["stress"]["сенсорный"], serde_json::json!("сенс+орный"));
        assert_eq!(list["replace"]["GPT"], serde_json::json!("джи пи ти"));
        // Неотмеченное ударение — отказ дословно, словарь не тронут.
        let err = facade
            .dict_set("stress", "сенсорный", "сенсорный")
            .expect_err("без ударения");
        assert!(err.to_string().contains("Отметь ударную гласную"), "{err}");
        assert_eq!(
            facade.dict_list()["stress"]["сенсорный"],
            serde_json::json!("сенс+орный")
        );
        facade.dict_delete("stress", "сенсорный").expect("delete");
        assert!(facade.dict_list()["stress"].get("сенсорный").is_none());
        // Комментарий-ключ не удаляется.
        facade.dict_delete("stress", "_комментарий").expect("noop");
    }

    #[test]
    fn enqueue_apply_voice_switches_and_refuses_unknown() {
        // Program.cs:279–287: voiceId → голос библиотеки; неизвестный — отказ
        // BuildJob ДО постановки (очередь не засоряется).
        let (_f, _queue, facade) = full_setup("apply-voice");
        let (voice_id, _) = facade
            .voice_add(serde_json::json!({
                "name": "Тёплая Аня", "recipe": "photo-test",
                "instruct": "тёплая, спокойная", "ref": "ref.wav", "stress": "plus"
            }))
            .expect("голос добавлен");
        let mut payload = serde_json::Map::new();
        payload.insert("recipe".to_owned(), serde_json::json!("photo-test"));
        payload.insert("topic".to_owned(), serde_json::json!("Коты"));
        payload.insert(
            "text".to_owned(),
            serde_json::json!("нормальный текст задачи для озвучки"),
        );
        payload.insert("voiceId".to_owned(), serde_json::json!(voice_id));
        let item = facade.enqueue(&payload).expect("постановка с голосом");
        let job = item.job.expect("job в элементе");
        assert_eq!(job.voice_name.as_deref(), Some("Тёплая Аня"));
        assert_eq!(job.voice_instruct.as_deref(), Some("тёплая, спокойная"));
        assert_eq!(job.stress.as_deref(), Some("plus"));
        assert!(
            job.voice_args.contains(&"--ref".to_owned()),
            "args клона: {:?}",
            job.voice_args
        );
        // Неизвестный голос — отказ, очередь не выросла.
        let before = facade.queue_snapshot().rows.len();
        let mut bad = payload.clone();
        bad.insert("voiceId".to_owned(), serde_json::json!("нет-такого"));
        let err = facade.enqueue(&bad).expect_err("неизвестный голос");
        assert!(err.to_string().contains("Нет такого голоса"), "{err}");
        assert_eq!(facade.queue_snapshot().rows.len(), before);
    }

    #[test]
    fn project_activate_keeps_declared_lock_order() {
        // Аудит §2, КРИТ: объявленный порядок замков — настройки → реестр
        // (комментарий у registry_lock). project_activate брал реестр, а
        // projects_save под ним — settings_lock: инверсия (AB-BA дедлок с
        // путями вида build_job_for). Тест держит settings напрямую: при
        // инверсии поток активации успел бы захватить registry и встать на
        // settings; при верном порядке он встаёт на settings ДО registry —
        // registry свободен, пока settings удерживает тест.
        let (_f, _queue, facade) = full_setup("lock-order");
        let facade = Arc::new(facade);
        let settings_guard = facade
            .settings
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (started_tx, started_rx) = std::sync::mpsc::channel::<()>();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let worker = Arc::clone(&facade);
        std::thread::spawn(move || {
            let _ = started_tx.send(());
            let _ = done_tx.send(worker.project_activate("p1"));
        });
        started_rx.recv().expect("поток активации стартовал");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let registry_free = match facade.registry.try_lock() {
            Ok(guard) => {
                drop(guard);
                true
            }
            Err(std::sync::TryLockError::WouldBlock) => false,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                drop(poisoned.into_inner());
                true
            }
        };
        drop(settings_guard);
        let result = done_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("активация завершилась после освобождения settings");
        assert!(
            registry_free,
            "project_activate взял registry_lock раньше settings_lock (инверсия объявленного порядка)"
        );
        assert!(matches!(result, Ok(None)), "активация p1: {result:?}");
        assert_eq!(facade.projects().active, "p1");
    }

    #[test]
    fn projects_crud_persists_and_validates() {
        // Dashboard projects: add → файл на диске; кривой проект — error текстом.
        let f = Fixture::new("projects-crud");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let (error, id) = facade
            .project_add(&serde_json::json!({ "name": "Мой проект", "folder": f.ai_root }))
            .expect("add");
        assert_eq!(error, None);
        let id = id.expect("id выдан");
        let projects_file = std::path::Path::new(&f.ai_root)
            .join("data")
            .join("projects.json");
        assert!(projects_file.exists(), "projects.json записан");
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(&projects_file).expect("реестр"))
                .expect("json");
        assert!(
            saved["projects"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|p| p["id"] == serde_json::json!(id))),
            "проект на диске: {saved}"
        );
        let (error, _) = facade
            .project_add(&serde_json::json!({ "name": "" }))
            .expect("add без имени — ошибка текстом, не файлом");
        assert!(error.is_some(), "пустое имя отклонено");
        assert!(
            facade.project_activate(&id).expect("activate").is_none(),
            "активация ок — без error"
        );
        assert_eq!(facade.projects().active, id);
        assert!(facade.project_delete(&id).expect("delete").is_none());
        let gone = facade
            .project_delete(&id)
            .expect("delete отсутствующего — ошибка текстом");
        assert!(gone.is_some(), "повторное удаление — error");
    }

    #[test]
    fn history_lists_runs_with_files_note() {
        // History(): prep.json пропускается, файлы — только существующие.
        let f = Fixture::new("history");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let runs = f.settings.runs_dir();
        std::fs::create_dir_all(&runs).expect("runs");
        let keep = runs.join("keep.png");
        std::fs::write(&keep, b"x").expect("файл");
        std::fs::write(
            runs.join("20260101-000000_a.json"),
            serde_json::json!({
                "recipe": "photo", "topic": "T", "ok": true,
                "files": [keep.to_string_lossy(), "gone.png"]
            })
            .to_string(),
        )
        .expect("run");
        std::fs::write(
            runs.join("20260102-000000_prep.prep.json"),
            serde_json::json!({ "text": "подготовленный" }).to_string(),
        )
        .expect("prep");
        let history = facade.history();
        assert_eq!(history.len(), 1, "prep не запуск: {history:?}");
        assert_eq!(history[0]["files"].as_array().expect("files").len(), 1);
        assert_eq!(history[0]["filesNote"], serde_json::json!(""));
    }

    /// Расходы из истории прогонов (BACKLOG «Цена модели + учёт денег», срез 2):
    /// токены телеметрии, деньги по цене роли `rewrite`; записи без токенов —
    /// не usage; связи с задачами — тема+рецепт.
    #[test]
    fn spend_totals_and_task_spend_from_runs() {
        let mut f = Fixture::new("spend");
        let queue = f.queue_arc();
        // Реестр с ценой роли `rewrite`: 1 ден./1k вход, 2 ден./1k выход.
        f.settings.models = vec![studio_core::settings::ModelEntry {
            id: "fast".to_owned(),
            provider: "ollama".to_owned(),
            roles: vec!["rewrite".to_owned()],
            price_in_micro_per_1k: Some(1_000_000),
            price_out_micro_per_1k: Some(2_000_000),
            ..Default::default()
        }];
        let facade = f.facade(&queue);
        let runs = f.settings.runs_dir();
        fs::create_dir_all(&runs).expect("runs");
        // Прогон с usage.
        fs::write(
            runs.join("20261201-000000_a.json"),
            serde_json::json!({
                "time": "2026-12-01T10:00:00", "recipe": "photo", "topic": "Коты",
                "tokensIn": 100, "tokensOut": 200, "ok": true
            })
            .to_string(),
        )
        .expect("run");
        // Прогон без токенов (Claude usage не отдаёт) — не usage.
        fs::write(
            runs.join("20261202-000000_b.json"),
            serde_json::json!({
                "time": "2026-12-02T10:00:00", "recipe": "photo", "topic": "Коты",
                "ok": true
            })
            .to_string(),
        )
        .expect("run без токенов");

        let totals = facade.spend_totals();
        assert_eq!(totals.runs, 1, "запись без токенов - не usage");
        assert_eq!(totals.tokens_total(), 300);
        assert_eq!(
            totals.cost_micro,
            Some(100 * 1_000_000 / 1000 + 200 * 2_000_000 / 1000),
            "деньги по цене роли rewrite"
        );

        // Связь с задачей — тема+рецепт: совпало — сводка есть, не совпало — нет.
        let task = facade.task_spend("Коты", "photo");
        assert!(task.is_some(), "прогон темы «Коты» найден");
        assert_eq!(task.expect("сводка").tokens_total(), 300);
        assert!(facade.task_spend("Коты", "video").is_none());
        assert!(facade.task_spend("Собаки", "photo").is_none());

        // Без цен в реестре токены есть, деньги — честное None.
        f.settings.models = Vec::new();
        let facade_noprice = f.facade(&queue);
        let totals = facade_noprice.spend_totals();
        assert_eq!(totals.tokens_total(), 300);
        assert_eq!(totals.cost_micro, None, "нет цены - не выдумываем");
    }

    #[test]
    fn spend_without_runs_is_empty_not_fabricated() {
        let f = Fixture::new("spend-empty");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let totals = facade.spend_totals();
        assert_eq!(
            totals,
            studio_core::spend::SpendTotals::default(),
            "прогонов нет - нулевая сводка"
        );
        assert!(facade.task_spend("Коты", "photo").is_none());
    }

    /// Отчёт по расходам (срез 3): агрегация тех же прогонов по месяцам и темам,
    /// без нового хранилища; ключи отсортированы.
    #[test]
    fn spend_report_groups_runs_by_month_and_topic() {
        let f = Fixture::new("spend-report");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let runs = f.settings.runs_dir();
        fs::create_dir_all(&runs).expect("runs");
        for (name, time, topic, tin, tout) in [
            (
                "20261101-000000_a.json",
                "2026-11-01T10:00:00",
                "Коты",
                10,
                20,
            ),
            (
                "20261201-000000_b.json",
                "2026-12-01T10:00:00",
                "Коты",
                30,
                40,
            ),
            (
                "20261202-000000_c.json",
                "2026-12-02T10:00:00",
                "Собаки",
                5,
                5,
            ),
        ] {
            fs::write(
                runs.join(name),
                serde_json::json!({
                    "time": time, "recipe": "photo", "topic": topic,
                    "tokensIn": tin, "tokensOut": tout, "ok": true
                })
                .to_string(),
            )
            .expect("run");
        }
        let report = facade.spend_report();
        assert_eq!(report.totals.runs, 3);
        assert_eq!(report.totals.tokens_total(), 110);
        let months: Vec<(&str, u64)> = report
            .by_month
            .iter()
            .map(|(m, t)| (m.as_str(), t.tokens_total()))
            .collect();
        assert_eq!(months, vec![("2026-11", 30), ("2026-12", 80)]);
        let topics: Vec<&str> = report.by_topic.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(topics, vec!["Коты", "Собаки"], "темы отсортированы");
    }

    #[test]
    fn lab_candidates_cases_and_rollback() {
        // Порт LabTest (SelfTest.cs:150-170): кандидаты, битый cases.json, откат.
        let f = Fixture::new("lab");
        f.with_recipes(RECIPES_JSON);
        let app = f.settings.data_dir();
        let prompts = app.join("prompts");
        let cand_dir = app.join("labs").join("prompts");
        fs::create_dir_all(&prompts).expect("prompts");
        fs::create_dir_all(&cand_dir).expect("labs/prompts");
        fs::write(prompts.join("image.md"), "текущий").expect("цель");
        fs::write(cand_dir.join("image.v9.md"), "кандидат").expect("кандидат");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);

        let candidates = facade.lab_candidates();
        assert_eq!(candidates.len(), 1, "{candidates:?}");
        assert_eq!(candidates[0].name, "image.v9");
        assert_eq!(candidates[0].target, "image.md");
        assert_eq!(
            facade.lab_target_path("image.md", None),
            Some(prompts.join("image.md")),
            "цель — общий data\\\\prompts (проектного файла нет)"
        );

        let cases_path = app.join("labs").join("cases.json");
        fs::write(&cases_path, "[{\"id\":\"x\"}, 42, \"строка\"]").expect("cases");
        assert_eq!(facade.lab_cases().len(), 1, "не-объекты отфильтрованы");
        fs::write(&cases_path, "{битый").expect("cases");
        assert!(facade.lab_cases().is_empty(), "битый cases.json — пусто");

        let backup_dir = app.join("labs").join("backups");
        fs::create_dir_all(&backup_dir).expect("backups");
        fs::write(backup_dir.join("image.md.20260101-000000.bak"), "давний").expect("бак1");
        fs::write(
            backup_dir.join("image.md.20260102-000000.bak"),
            "предыдущий",
        )
        .expect("бак2");
        facade.lab_rollback("image.v9").expect("откат");
        assert_eq!(
            fs::read_to_string(prompts.join("image.md")).expect("цель после отката"),
            "предыдущий",
            "откат вернул не последний бэкап"
        );
        assert!(
            facade.lab_rollback("nope.md").is_err(),
            "откат без бэкапа принят"
        );
    }

    #[test]
    #[allow(clippy::too_many_lines)] // Порт N6Regression целиком: promote + два отказа по C#.
    fn lab_promote_binds_to_candidate_hash() {
        // Порт N6Regression.LabPromoteBindsToCandidateHash: проектная копия цели,
        // SHA-256 в promote.log, изменённый кандидат и два проекта — отказы.
        let f = Fixture::new("lab-promote");
        f.with_recipes(RECIPES_JSON);
        let app = f.settings.data_dir();
        let root = PathBuf::from(&f.ai_root);
        let prompts = app.join("prompts");
        fs::create_dir_all(&prompts).expect("prompts");
        let target = prompts.join("clean.md");
        fs::write(&target, "старый").expect("цель общая");
        let proj_dir = root.join("p1");
        fs::create_dir_all(&proj_dir).expect("p1");
        let project_target = proj_dir.join("clean.md");
        fs::write(&project_target, "проектный").expect("цель проекта");
        let write_projects = |items: &[(&str, &PathBuf)]| {
            let projects: Vec<Value> = items
                .iter()
                .map(|(id, dir)| {
                    serde_json::json!({
                        "id": id,
                        "name": id,
                        "promptsDir": dir.to_string_lossy().replace('\\', "/"),
                    })
                })
                .collect();
            f.with_projects(
                &serde_json::json!({ "active": "general", "projects": projects }).to_string(),
            );
        };
        write_projects(&[("p1", &proj_dir)]);
        let cand_dir = app.join("labs").join("prompts");
        fs::create_dir_all(&cand_dir).expect("labs/prompts");
        let cand = cand_dir.join("clean.v2.md");
        fs::write(&cand, "новый").expect("кандидат");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let sha_of =
            |path: &Path| studio_core::lab::sha256_hex(&fs::read(path).expect("файл читается"));
        let make_card = |facade: &ReadFacade, project: &str| {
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
                        "sha256": sha_of(&cand),
                    },
                }))
                .expect("карточка A/B")
        };
        make_card(&facade, "p1");
        let project_before = sha_of(&project_target);
        let outcome = facade.lab_promote("clean.v2").expect("promote");
        assert!(
            matches!(outcome, LabPromoteOutcome::Promoted { .. }),
            "promote при вердикте B и неизменном кандидате: {outcome:?}"
        );
        assert_eq!(
            fs::read_to_string(&project_target).expect("цель проекта"),
            "новый",
            "копия проекта получила текст кандидата"
        );
        assert_eq!(
            fs::read_to_string(&target).expect("общая цель"),
            "старый",
            "общий data\\\\prompts не меняется, пока цель — копия проекта"
        );
        let log_path = app.join("labs").join("history").join("promote.log");
        let log_text = fs::read_to_string(&log_path).expect("promote.log");
        let rec: Value =
            serde_json::from_str(log_text.lines().last().expect("строка лога")).expect("json");
        assert_eq!(
            rec["candidateSha256"],
            sha_of(&cand),
            "promote.log без SHA кандидата"
        );
        assert_eq!(
            rec["candidateBytes"],
            serde_json::json!(fs::metadata(&cand).expect("мета").len())
        );
        assert_eq!(
            rec["to"].as_str().expect("to").replace('\\', "/"),
            project_target.to_string_lossy().replace('\\', "/"),
            "promote.log должен указывать копию проекта"
        );
        assert_eq!(rec["targetSha256Before"], serde_json::json!(project_before));

        // Кандидат изменился после вердикта — закреплять нельзя.
        fs::write(&cand, "подменён").expect("кандидат");
        let outcome = facade.lab_promote("clean.v2").expect("promote 2");
        assert!(
            matches!(
                outcome,
                LabPromoteOutcome::Refused {
                    reason: LabRefusal::Changed { .. },
                    ..
                }
            ),
            "изменённый кандидат: {outcome:?}"
        );
        assert_eq!(fs::read_to_string(&project_target).expect("цель"), "новый");

        // Карточки из двух проектов — цель неоднозначна.
        fs::write(&cand, "новый").expect("кандидат");
        let p2_dir = root.join("p2");
        fs::create_dir_all(&p2_dir).expect("p2");
        let p2_target = p2_dir.join("clean.md");
        fs::write(&p2_target, "второй проект").expect("цель p2");
        // Реестр фасада загружен в open — второй проект пишется прямо в его реестр
        // через projects.json для свежего фасада (как перезапуск окна в C#).
        write_projects(&[("p1", &proj_dir), ("p2", &p2_dir)]);
        let facade2 = f.facade(&queue);
        make_card(&facade2, "p2");
        let outcome = facade2.lab_promote("clean.v2").expect("promote 3");
        assert!(
            matches!(
                outcome,
                LabPromoteOutcome::Refused {
                    reason: LabRefusal::MultiProject(_),
                    ..
                }
            ),
            "два проекта: {outcome:?}"
        );
        assert_eq!(
            fs::read_to_string(&p2_target).expect("цель p2"),
            "второй проект"
        );
    }

    #[test]
    fn build_request_maps_mesh_keys() {
        // Payload mesh-ключей → BuildRequest (Program.cs:292-305): sizeCm/rawMesh/refine.
        let mut payload = Map::new();
        payload.insert("recipe".to_owned(), serde_json::json!("3d"));
        payload.insert("detail".to_owned(), serde_json::json!("high"));
        payload.insert("sizeCm".to_owned(), serde_json::json!(25.5));
        payload.insert(
            "rawMesh".to_owned(),
            serde_json::json!(PathBuf::from("m.glb").to_string_lossy()),
        );
        payload.insert("refine".to_owned(), serde_json::json!(true));
        let req = build_request_from_payload(&payload);
        assert_eq!(req.detail.as_deref(), Some("high"));
        assert_eq!(req.size_cm, Some(25.5));
        assert_eq!(req.raw_mesh.as_deref(), Some("m.glb"));
        assert_eq!(req.refine, Some(true));
    }

    #[test]
    #[allow(clippy::too_many_lines)] // Полный сценарий SetVoice одним тестом (QueueOps.cs:26–71).
    fn bulk_voice_setvoice_rules_and_rebuild() {
        // QueueOps.SetVoice (QueueOps.cs:26-71): проверка голоса, per-item правила,
        // пересборка Job для не-film, только payload для film.
        let f = Fixture::new("bulk-voice");
        f.with_recipes(
            r#"[
                { "key": "voice-tts", "engine": "tts", "kind": "Audio", "title": "TTS" },
                { "key": "lesson", "engine": "film", "kind": "Videos", "title": "Урок" },
                { "key": "photo", "engine": "comfy", "kind": "Images", "title": "Фото" }
            ]"#,
        );
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        owner_load(&facade, &queue);
        let (voice_id, existed) = facade
            .voice_add(serde_json::json!({
                "name": "Анна", "recipe": "voice-tts", "engine": "Qwen3", "instruct": "тёплая"
            }))
            .expect("голос в библиотеку");
        assert!(!existed);
        let map = |v: Value| v.as_object().expect("payload object").clone();
        let tts_item = facade
            .enqueue(&map(serde_json::json!({
                "recipe": "voice-tts", "topic": "Тема",
                "text": "нормальный текст озвучки", "enqueue": true
            })))
            .expect("tts задача");
        let photo_item = facade
            .enqueue(&map(serde_json::json!({
                "recipe": "photo", "topic": "Тема",
                "text": "нормальный текст задачи", "enqueue": true
            })))
            .expect("photo задача");
        let film_item = facade
            .enqueue(&map(serde_json::json!({
                "recipe": "lesson", "topic": "Тема", "name": "Раздел/Урок",
                "text": "длинный текст урока для проверки bulk голоса", "enqueue": true
            })))
            .expect("film задача");

        // Неизвестный голос — общая ошибка до правок.
        let out = facade
            .bulk(
                BulkOp::Voice,
                std::slice::from_ref(&tts_item.id),
                "нет-такого",
            )
            .expect("bulk");
        assert_eq!(
            out.error.as_deref(),
            Some("Такого голоса нет в библиотеке.")
        );
        assert_eq!(out.changed, 0);

        // По имени: tts меняется с пересборкой, film — только payload, photo — skip.
        let out = facade
            .bulk(
                BulkOp::Voice,
                &[tts_item.id.clone(), photo_item.id, film_item.id.clone()],
                "Анна",
            )
            .expect("bulk");
        assert_eq!(out.changed, 2, "{out:?}");
        assert_eq!(out.voice.as_deref(), Some("Анна"));
        assert_eq!(out.skipped.len(), 1, "{out:?}");
        assert_eq!(out.skipped[0].reason, "у этого вида задач нет голоса");
        let tts_after = queue.find(&tts_item.id).expect("tts после");
        assert_eq!(
            tts_after.payload["voiceId"],
            serde_json::json!(voice_id),
            "канонический id, не имя"
        );
        assert_eq!(
            tts_after
                .job
                .as_ref()
                .expect("job tts")
                .voice_name
                .as_deref(),
            Some("Анна"),
            "Job пересобран под голос"
        );
        let film_after = queue.find(&film_item.id).expect("film после");
        assert_eq!(film_after.payload["voiceId"], serde_json::json!(voice_id));
        assert_eq!(
            film_after.job.as_ref().expect("job film").recipe.key,
            "lesson",
            "film Job не пересобирается (перечитается на ▶)"
        );

        // Тот же голос повторно — skip.
        let out = facade
            .bulk(BulkOp::Voice, std::slice::from_ref(&tts_item.id), &voice_id)
            .expect("bulk");
        assert_eq!(out.changed, 0);
        assert_eq!(out.skipped[0].reason, "этот голос уже выбран");

        // Film с готовым шагом «голос» — отказ даже на сброс.
        queue
            .edit(std::slice::from_ref(&film_item.id), |it| {
                it.steps = vec![studio_queue::StepState::from_json(&serde_json::json!({
                    "name": "voice", "label": "Голос", "status": "done"
                }))];
                None
            })
            .expect("шаги");
        let out = facade
            .bulk(BulkOp::Voice, std::slice::from_ref(&film_item.id), "")
            .expect("bulk");
        assert_eq!(out.changed, 0);
        assert_eq!(
            out.skipped[0].reason,
            "голос уже начитан (шаг «голос» готов)"
        );

        // Сброс на «по умолчанию» по tts — пересборка без голоса.
        let out = facade
            .bulk(BulkOp::Voice, std::slice::from_ref(&tts_item.id), "")
            .expect("bulk");
        assert_eq!(out.changed, 1, "{out:?}");
        assert_eq!(out.voice.as_deref(), Some("по умолчанию"));
        let tts_after = queue.find(&tts_item.id).expect("tts после сброса");
        assert_eq!(tts_after.payload["voiceId"], serde_json::json!(""));
        assert_eq!(tts_after.job.as_ref().expect("job").voice_name, None);
    }

    #[test]
    fn cancel_returns_queue_error_when_tmp_unwritable() {
        // cancel(): .tmp — каталог → Err(ApiError::Queue(Io)) наружу, статус в снимке
        // фасада прежний (память не расходится с диском — откат в JobQueue::cancel).
        let (_f, queue, facade) = full_setup("cancel-save-fails");
        let item = facade.enqueue(&valid_payload()).expect("постановка");
        let tmp = format!(
            "{}.{}.tmp",
            queue.file().to_string_lossy(),
            std::process::id()
        );
        fs::create_dir(&tmp).expect("каталог .tmp");
        let err = facade
            .cancel(&item.id)
            .expect_err("save должен упасть на каталог .tmp");
        assert!(
            matches!(&err, ApiError::Queue(QueueError::Io { .. })),
            "{err:?}"
        );
        let snap = facade.queue_snapshot();
        let row = snap
            .rows
            .iter()
            .find(|r| r.id == item.id)
            .expect("строка в снимке");
        assert_eq!(
            row.status,
            QueueStatus::Known(KnownQueueStatus::Waiting),
            "статус в снимке фасада прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
    }

    #[test]
    fn bulk_pause_returns_queue_error_when_tmp_unwritable() {
        // bulk(Pause) по waiting-элементу: .tmp — каталог → Err(ApiError::Queue(Io))
        // (edit зовёт save только при changed), статус в снимке фасада прежний.
        let (_f, queue, facade) = full_setup("bulk-pause-save-fails");
        let item = facade.enqueue(&valid_payload()).expect("постановка");
        let tmp = format!(
            "{}.{}.tmp",
            queue.file().to_string_lossy(),
            std::process::id()
        );
        fs::create_dir(&tmp).expect("каталог .tmp");
        let err = facade
            .bulk(BulkOp::Pause, std::slice::from_ref(&item.id), "")
            .expect_err("save должен упасть на каталог .tmp");
        assert!(
            matches!(&err, ApiError::Queue(QueueError::Io { .. })),
            "{err:?}"
        );
        let snap = facade.queue_snapshot();
        let row = snap
            .rows
            .iter()
            .find(|r| r.id == item.id)
            .expect("строка в снимке");
        assert_eq!(
            row.status,
            QueueStatus::Known(KnownQueueStatus::Waiting),
            "статус в снимке фасада прежний (не paused)"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
    }

    #[test]
    fn retry_item_reenqueues_original_payload_as_auto() {
        // RetryItem (Program.cs:327-333): payload клоном, группа оригинала, startNow → auto.
        let (f, queue, facade) = full_setup("retry-item");
        let item = facade.enqueue(&valid_payload()).expect("постановка");
        queue
            .mark_error(&item.id, "сбой".to_string())
            .expect("error-карточка");
        let again = facade.retry_item(&item.id).expect("retry");
        assert_ne!(again.id, item.id, "новый элемент, как Enqueue в C#");
        assert_eq!(again.group, item.group, "группа оригинала");
        let next = queue.next_runnable().expect("auto runnable без ▶");
        assert_eq!(next.id, again.id);
        let original = queue.find(&item.id).expect("оригинал");
        assert_eq!(original.status, "error", "оригинал не тронут");
        let err = facade.retry_item("нет-такого").expect_err("неизвестный id");
        assert_eq!(err.to_string(), "Нет такой задачи");
        let _ = f;
    }

    #[test]
    #[allow(clippy::too_many_lines)] // Полный сценарий refine одним тестом (Refine.cs + Dashboard.cs:310-355).
    fn refine_info_and_task_branches() {
        // Refine.cs/Dashboard.cs:310-355: info из GLB+inputs+отчёта+runs; ветки size/look/mesh.
        let f = Fixture::new("refine");
        f.with_recipes(
            r#"[{ "key": "obj3d", "engine": "mesh", "kind": "3d", "title": "3D",
                "levels": { "low": { "faces": 5000 }, "high": { "faces": 60000 } },
                "defaultLevel": "low" }]"#,
        );
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        owner_load(&facade, &queue);
        let out_dir = f.settings.output_root().join("3d").join("Торты");
        let inputs = out_dir.join("inputs");
        fs::create_dir_all(&inputs).expect("inputs");
        let glb = out_dir.join("model.glb");
        fs::write(&glb, [1, 2, 3]).expect("glb");
        fs::write(inputs.join("model_concept.png"), [1]).expect("концепт");
        let raw = inputs.join("model_raw.glb");
        fs::write(&raw, [4]).expect("raw");
        fs::write(
            out_dir.join("_model.json"),
            r#"{ "budget": { "max_tris": 5000 }, "tris": 4900,
                "dims_m": { "width": 1.0, "depth": 0.5, "height": 0.2 }, "warnings": [] }"#,
        )
        .expect("отчёт");
        let runs = f.settings.runs_dir();
        fs::create_dir_all(&runs).expect("runs");
        fs::write(
            runs.join("run1.json"),
            serde_json::json!({
                "files": [glb.to_string_lossy()],
                "prompt": "торт был такой\n\n3D: вердикт Blender"
            })
            .to_string(),
        )
        .expect("runs запись");

        let info = facade.refine_info(&glb.to_string_lossy());
        assert!(info.get("error").is_none(), "{info}");
        assert_eq!(info["level"], "low", "{info}");
        assert_eq!(info["sizeCm"], serde_json::json!(100.0), "{info}");
        assert_eq!(info["topic"], "Торты", "{info}");
        assert_eq!(info["prompt"], "торт был такой", "{info}");
        let advice: Vec<&str> = info["advice"]
            .as_array()
            .expect("advice")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            advice.contains(&"size") && advice.contains(&"detail"),
            "{advice:?}"
        );

        // Ветка size: только размер по сырому GLB.
        let out = facade.refine_task(
            &serde_json::json!({
                "path": glb.to_string_lossy(), "sizeCm": 50
            })
            .as_object()
            .expect("body")
            .clone(),
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(out.how.as_deref(), Some("size"));
        let item = queue.find(&out.id.expect("id задачи")).expect("элемент");
        assert_eq!(
            item.payload["rawMesh"]
                .as_str()
                .expect("rawMesh")
                .replace('\\', "/"),
            raw.to_string_lossy().replace('\\', "/"),
            "{item:?}"
        );
        assert_eq!(item.payload["sizeCm"], serde_json::json!(50.0));

        // Ветка look: правки вида — текст переписчика + refine/auto в payload.
        let out = facade.refine_task(
            &serde_json::json!({
                "path": glb.to_string_lossy(), "fixes": ["light"]
            })
            .as_object()
            .expect("body")
            .clone(),
        );
        assert_eq!(out.error, None, "{out:?}");
        assert_eq!(out.how.as_deref(), Some("look"));
        let item = queue.find(&out.id.expect("id задачи")).expect("элемент");
        assert_eq!(item.payload["refine"], serde_json::json!(true));
        assert_eq!(item.payload["mode"], "auto");
        assert!(
            item.payload["text"]
                .as_str()
                .is_some_and(|t| t.contains("Исправить:") && t.contains("ровный рассеянный")),
            "текст переписчика: {item:?}"
        );

        // Детализация без концепта — ошибка словами (GLB без inputs-концепта).
        let glb2 = out_dir.join("bare.glb");
        fs::write(&glb2, [9]).expect("glb2");
        let out = facade.refine_task(
            &serde_json::json!({
                "path": glb2.to_string_lossy(), "detail": "high"
            })
            .as_object()
            .expect("body")
            .clone(),
        );
        assert_eq!(out.how.as_deref(), Some("mesh"));
        assert_eq!(
            out.error.as_deref(),
            Some("Нет картинки-концепта прошлой модели в inputs — опиши правку словами.")
        );

        // Вне output — ошибка info.
        let outside = PathBuf::from(&f.ai_root).join("outside.glb");
        fs::write(&outside, [1]).expect("outside");
        let info = facade.refine_info(&outside.to_string_lossy());
        assert_eq!(info["error"], "Доработать можно только GLB из output");
    }

    #[test]
    fn queue_snapshot_progress_fields_from_history() {
        // Eta.PerVariant (Queue.cs:357-381): медиана секунд/вариант по runs;
        // expectedSec/leftSec/startsInSec — Dashboard.cs:541-583,596-615.
        let (f, queue, facade) = full_setup("eta-fields");
        let runs = f.settings.runs_dir();
        fs::create_dir_all(&runs).expect("runs");
        fs::write(
            runs.join("run-a.json"),
            r#"{ "recipe": "photo-test", "seconds": 100, "files": ["a.png", "b.png"] }"#,
        )
        .expect("run a");
        fs::write(
            runs.join("run-b.json"),
            r#"{ "recipe": "photo-test", "seconds": 60, "files": ["a.png"] }"#,
        )
        .expect("run b");
        fs::write(
            runs.join("run-c.json"),
            r#"{ "recipe": "voice", "seconds": 90, "files": ["a", "b", "c", "d", "e"] }"#,
        )
        .expect("run c");
        // voice: делитель всегда 1 (Queue.cs:375) → 90, не 18.
        assert_eq!(facade.eta_per_variant("voice"), Some(90.0));

        let first = facade.enqueue(&valid_payload()).expect("первая");
        let second = facade.enqueue(&valid_payload()).expect("вторая");
        // started выставляем ДО mark_running: edit running не правит, а mark_running
        // ставит started ??= now (уже заданное не перезаписывает).
        let started_ago = studio_core::keep::format_iso(unix_now() - 10);
        queue
            .edit(std::slice::from_ref(&first.id), |it| {
                it.started = Some(started_ago.clone());
                None
            })
            .expect("started 10s ago");
        queue.mark_running(&first.id).expect("running");

        let snap = facade.queue_snapshot();
        let row1 = snap
            .rows
            .iter()
            .find(|r| r.id == first.id)
            .expect("строка 1");
        let row2 = snap
            .rows
            .iter()
            .find(|r| r.id == second.id)
            .expect("строка 2");
        // per-variant медиана [50, 60] = 60; count задачи = DefaultCount фикстуры (3) → 180.
        assert_eq!(row1.expected_sec, Some(180), "{row1:?}");
        let left = row1.left_sec.expect("leftSec идущей");
        assert!((165..=180).contains(&left), "leftSec ≈ 170: {left}");
        assert!(row2.runnable, "вторая auto — runnable");
        assert_eq!(
            row2.starts_in_sec, row1.left_sec,
            "старт второй — после остатка первой"
        );
        assert_eq!(snap.left_sec, left + 180, "тотал слева");
        assert_eq!(
            snap.left_sec_running,
            left + 180,
            "тотал запущенного контура"
        );
        let _ = f;
    }

    #[test]
    fn queue_snapshot_live_progress_fields() {
        // Live-поля running-строки (Dashboard.cs:563-577): percent/stage/total/quietSec,
        // leftSec при total>12 — темп по elapsed.
        let (f, queue, facade) = full_setup("live-progress");
        let item = facade.enqueue(&valid_payload()).expect("постановка");
        // started выставляем ДО mark_running: edit running не правит, а mark_running
        // ставит started ??= now (уже заданное не перезаписывает).
        let started_ago = studio_core::keep::format_iso(unix_now() - 10);
        queue
            .edit(std::slice::from_ref(&item.id), |it| {
                it.started = Some(started_ago.clone());
                None
            })
            .expect("started 10s ago");
        queue.mark_running(&item.id).expect("running");
        {
            let live_arc = facade.live_progress_arc();
            let mut live = live_arc
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            live.item_id = Some(item.id.clone());
            live.stage_index = 3;
            live.stage_text = "генерация".to_string();
            live.percent = 50.0;
            live.updated = std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(3))
                .expect("3 секунды назад");
        }
        let snap = facade.queue_snapshot();
        let row = snap.rows.iter().find(|r| r.id == item.id).expect("строка");
        assert_eq!(row.stage_index, Some(3), "{row:?}");
        assert_eq!(row.stage.as_deref(), Some("генерация"), "{row:?}");
        assert_eq!(row.percent, Some(50.0), "{row:?}");
        // total: стадия 3 → 10 + 50*0.9 = 55.
        assert_eq!(row.total, Some(55.0), "{row:?}");
        let quiet = row.quiet_sec.expect("quietSec");
        assert!((2..=4).contains(&quiet), "quietSec ≈ 3: {quiet}");
        // leftSec при total>12: el(≈10)/55*45 ≈ 8.
        let left = row.left_sec.expect("leftSec");
        assert!((7..=9).contains(&left), "leftSec ≈ 8: {left}");
        let _ = f;
    }

    #[test]
    fn lesson_project_files_order_and_filter() {
        // Lesson.ProjectFiles (Lesson.cs:29-40): Program.cs первым, bin/obj исключены,
        // табуляция раскрыта, хвост строк обрезан.
        let f = Fixture::new("lesson-files");
        let dir = PathBuf::from(&f.ai_root).join("proj");
        fs::create_dir_all(dir.join("sub")).expect("подкаталог");
        fs::create_dir_all(dir.join("bin")).expect("bin");
        fs::write(dir.join("Program.cs"), "a\tb  \n").expect("Program.cs");
        fs::write(dir.join("Lib.cs"), "lib\n").expect("Lib.cs");
        fs::write(dir.join("sub").join("Util.cs"), "util\n").expect("Util.cs");
        fs::write(dir.join("bin").join("Skip.cs"), "skip\n").expect("Skip.cs");
        fs::write(dir.join("note.txt"), "ignore\n").expect("note.txt");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let files = facade.lesson_project_files(Some(&dir));
        let rels: Vec<&str> = files.iter().map(|file| file.rel.as_str()).collect();
        assert_eq!(rels, ["Program.cs", "Lib.cs", "sub/Util.cs"], "{files:?}");
        assert_eq!(files[0].lines, ["a    b"], "таб раскрыт, хвост обрезан");
        assert!(
            facade.lesson_project_files(None).is_empty(),
            "без проекта: файлов нет"
        );
        assert!(
            facade
                .lesson_project_files(Some(Path::new("нет-такого-каталога")))
                .is_empty(),
            "каталога нет: файлов нет"
        );
    }

    #[test]
    fn animation_preference_uses_win32_bool_and_handles_failure() {
        assert!(animation_preference(1, 1));
        assert!(animation_preference(1, 2));
        assert!(!animation_preference(1, 0));
        assert!(!animation_preference(0, 0));
        assert!(!animation_preference(0, 1));
    }

    #[test]
    fn keep_stamp_plan_and_autoclean() {
        // Keep.cs: штамп держит файл; без штампа старше AutoCleanDays — в _trash-auto;
        // образец голоса из библиотеки защищён даже без штампа.
        let f = Fixture::new("keep");
        f.with_recipes(RECIPES_JSON);
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let out = f.settings.output_root();
        let theme_dir = out.join("Images").join("T");
        std::fs::create_dir_all(&theme_dir).expect("тема");
        let old_stamped = theme_dir.join("stamped.png");
        let old_plain = theme_dir.join("plain.png");
        let voice_sample = theme_dir.join("voice.wav");
        for file in [&old_stamped, &old_plain, &voice_sample] {
            std::fs::write(file, b"x").expect("файл результата");
        }
        // Голос с образцом = voice_sample — защищён реестром.
        facade
            .voice_add(serde_json::json!({
                "name": "Голос", "recipe": "photo-test", "sample": voice_sample.to_string_lossy()
            }))
            .expect("голос");
        assert!(
            facade
                .keep_set(&old_stamped.to_string_lossy(), true)
                .expect("штамп")
        );
        assert_eq!(facade.keep_stamped().expect("штампы").len(), 1);
        // Эта фикстура не пишет keep.json до первого Set — since=now: born клампится
        // в since, поэтому просроченность проверяем через born вручную невозможно —
        // план обязан показать stamped-kept и protected-kept без due.
        let plan = facade.keep_plan().expect("план");
        let stamped_item = plan
            .values()
            .find(|item| item.path.ends_with("stamped.png"))
            .expect("stamped в плане");
        assert!(stamped_item.kept, "штампованный — kept");
        assert!(stamped_item.due_at.is_none(), "kept — без срока");
        let plain_item = plan
            .values()
            .find(|item| item.path.ends_with("plain.png"))
            .expect("plain в плане");
        assert!(!plain_item.kept);
        assert!(plain_item.due_at.is_some(), "без штампа — срок есть");
        let voice_item = plan
            .values()
            .find(|item| item.path.ends_with("voice.wav"))
            .expect("voice в плане");
        assert!(voice_item.due_at.is_none(), "защищён реестром — без срока");
        // Cleanup-правила: _-папка — тесты; без файлов — пусто.
        let cleanup = facade.gallery_cleanup();
        assert_eq!(cleanup["test"]["count"], serde_json::json!(0));
        // Автоуборка: since 30 дней назад → plain уходит в _trash-auto, stamped/voice целы.
        // born = max(mtime, ctime) — свежесозданным файлам возраст не подделать
        // одним mtime: CreationTime ставим через PowerShell, как File.SetCreationTime в C#.
        {
            let aged = &old_plain;
            let script = format!(
                "(Get-Item -LiteralPath '{}').CreationTime = (Get-Date).AddDays(-30); \
                 (Get-Item -LiteralPath '{}').LastWriteTime = (Get-Date).AddDays(-30)",
                aged.display().to_string().replace('\'', "''"),
                aged.display().to_string().replace('\'', "''")
            );
            let status = std::process::Command::new("pwsh")
                .args(["-NoProfile", "-Command", &script])
                .status()
                .expect("pwsh для SetCreationTime");
            assert!(status.success(), "не удалось состарить файл: {script}");
        }
        let keep_path = f.settings.data_dir().join("keep.json");
        let mut store: Value =
            serde_json::from_str(&std::fs::read_to_string(&keep_path).expect("keep.json"))
                .expect("json");
        let old_since = studio_core::keep::format_iso(unix_now() - 30 * 86_400);
        store["since"] = serde_json::json!(old_since);
        std::fs::write(&keep_path, store.to_string()).expect("since назад");
        let outcome = facade.keep_autoclean();
        assert_eq!(
            outcome["moved"],
            serde_json::json!(1),
            "один файл убран: {outcome}"
        );
        assert!(!old_plain.exists(), "plain.png перенесён");
        assert!(old_stamped.exists(), "штампованный остался");
        assert!(voice_sample.exists(), "защищённый образец остался");
        let trash_dir = out.join("_trash-auto");
        assert!(trash_dir.exists(), "_trash-auto создана");
    }

    /// Состояние диалога-интервью живёт в файле (`data\interview.json`):
    /// отсутствующий файл — дефолт, запись переживает чтение (восстановление
    /// прерванного диалога — правило state-owner).
    #[test]
    fn interview_state_roundtrips_through_file() {
        let f = Fixture::new("interview");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        // Файла нет — дефолт (диалог закрыт), без ошибки.
        let state = facade.interview_state().expect("дефолт без файла");
        assert!(!state.open);
        assert_eq!(state.mode, "plan");
        // Запись → чтение кругом.
        let mut answers = std::collections::BTreeMap::new();
        answers.insert("purpose".to_string(), "десктоп".to_string());
        let saved = crate::interview::InterviewState {
            open: true,
            mode: "feature".to_string(),
            index: 2,
            answers,
        };
        facade.interview_save(&saved).expect("сохраняется");
        let path = f.settings.data_dir().join("interview.json");
        assert!(path.exists(), "interview.json на диске");
        let loaded = facade.interview_state().expect("читается");
        assert_eq!(loaded, saved, "состояние кругом не меняется");
    }

    /// Битый `interview.json` — копия `.bad` и явный отказ (молчаливый дефолт
    /// запрещён, если отказ небезопасен; образец keep.json).
    #[test]
    fn interview_corrupt_file_is_bad_copy_and_refusal() {
        let f = Fixture::new("interview-bad");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let path = f.settings.data_dir().join("interview.json");
        std::fs::write(&path, b"{ not json").expect("битый файл");
        let err = facade.interview_state().expect_err("битый файл — отказ");
        assert!(
            err.to_string().contains("interview.json"),
            "отказ упоминает файл: {err}"
        );
        assert!(
            path.with_extension("json.bad").exists(),
            "копия .bad сделана"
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
        assert!(
            facade.queue_snapshot().rows.is_empty(),
            "degraded-режим: строк нет"
        );

        // recipes.json вовсе отсутствует → broken-запись «recipes.json» (make.rs:125–131).
        let f2 = Fixture::new("broken-missing");
        let queue2 = f2.queue_arc();
        let facade2 = f2.facade(&queue2);
        assert!(
            facade2.recipes().is_empty(),
            "файл отсутствует: рецептов нет"
        );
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
            ids.contains(&"general") && ids.contains(&"brand") && ids.contains(&"ponial"),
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
        fs::create_dir_all(f.settings.data_dir().join("reviews")).expect("каталог");
        assert!(
            facade.reviews().is_empty(),
            "пустой каталог — пустой список"
        );
    }

    #[test]
    fn reviews_cards_pairs_items_and_decided() {
        let f = Fixture::new("reviews-cards");
        let dir = f.settings.data_dir().join("reviews");
        fs::create_dir_all(&dir).expect("каталог");
        // Вид 1 «пары» — без решения владельца («ждёт»).
        fs::write(
            dir.join("20261209-000000-voice.json"),
            r#"{ "title": "Голос для проекта", "question": "Какой диктор лучше?",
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
        assert_eq!(cards[0].title, "Голос для проекта");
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
        let dir = f.settings.data_dir().join("reviews");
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

    // ── Генератор харнеса (MVP): манифест/apply/prompt без живого LLM ──

    /// Fixture-канон скиллов: один скилл `alpha` с references/.
    fn harness_canon_fixture() -> PathBuf {
        let canon = tmp_dir("harness-canon");
        let skill = canon.join("alpha");
        fs::create_dir_all(skill.join("references")).expect("каталог скилла");
        fs::write(skill.join("SKILL.md"), "# alpha\nтело скилла\n").expect("SKILL.md");
        fs::write(skill.join("references").join("ref.md"), "справка\n").expect("references");
        canon
    }

    #[test]
    fn harness_manifest_deterministic_and_composition_on_fixture_canon() {
        let canon = harness_canon_fixture();
        let skills = vec!["alpha".to_string()];
        let first = harness_manifest_from(&canon, "rust", &skills).expect("манифест");
        let second = harness_manifest_from(&canon, "rust", &skills).expect("манифест повторно");
        assert_eq!(first, second, "два вызова — байт-в-байт равны");
        let paths: Vec<&str> = first.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(
            paths,
            [
                "AGENTS.md",
                "README-HARNESS.md",
                "skills/alpha/SKILL.md",
                "skills/alpha/references/ref.md",
                "verify.ps1"
            ],
            "состав и стабильная сортировка"
        );
        let skill_body = &first
            .iter()
            .find(|(p, _)| p == "skills/alpha/SKILL.md")
            .expect("скилл в манифесте")
            .1;
        assert!(skill_body.contains("тело скилла"), "копия канона дословно");
        let agents = &first
            .iter()
            .find(|(p, _)| p == "AGENTS.md")
            .expect("AGENTS.md")
            .1;
        assert!(agents.contains("cargo clippy"), "rust-команды в AGENTS.md");
        assert!(agents.contains("▶"), "запреты студии в AGENTS.md");
        // Неизвестный скилл — ошибка со списком доступных.
        let err = harness_manifest_from(&canon, "rust", &["nope".to_string()])
            .expect_err("неизвестный скилл — отказ");
        assert!(
            matches!(&err, ApiError::Harness(m) if m.contains("nope") && m.contains("alpha")),
            "ошибка называет скилл и доступных: {err}"
        );
    }

    /// B3 (13.12.2026): политика манифеста — гейты обязательны (имена дословно из
    /// `$knownGates` в `harness/verify.ps1`), хуки `build-check` рекомендованы и
    /// по умолчанию выключены до первого зелёного verify.
    #[test]
    fn harness_manifest_agents_md_carries_gates_policy() {
        let canon = harness_canon_fixture();
        let files =
            harness_manifest_from(&canon, "rust", &["alpha".to_string()]).expect("манифест");
        let agents = &files
            .iter()
            .find(|(p, _)| p == "AGENTS.md")
            .expect("AGENTS.md")
            .1;
        assert!(
            agents.contains("ОБЯЗАТЕЛЬНЫ"),
            "гейты обязательны: {agents}"
        );
        for gate in [
            "fmt",
            "clippy",
            "build",
            "test",
            "selftest",
            "orphans",
            "hex-gate",
            "size-gate",
            "skills-gate",
            "hygiene-gate",
            "paths-gate",
            "status-gate",
            "kb-gate",
            "deny-gate",
            "routes-gate",
            "e2e-phase7",
            "manifest-gate",
            "vendor-gate",
            "crypto-gate",
            "calc-test-gate",
        ] {
            assert!(
                agents.contains(gate),
                "гейт {gate} из $knownGates в AGENTS.md"
            );
        }
        assert!(
            agents.contains("-D warnings"),
            "clippy с -D warnings назван в политике"
        );
        assert!(agents.contains("build-check"), "хук build-check назван");
        assert!(
            agents.contains("РЕКОМЕНДОВАНЫ") && agents.contains("ВЫКЛЮЧЕНЫ"),
            "хуки рекомендованы и по умолчанию выключены: {agents}"
        );
        assert!(
            agents.contains("первого зелёного verify"),
            "TODO включить хуки после первого зелёного verify"
        );
    }

    #[test]
    fn prompt_system_by_kind() {
        assert_eq!(prompt_system("image"), PROMPT_SYSTEM_IMAGE);
        assert_eq!(prompt_system(" PLAN "), PROMPT_SYSTEM_PLAN);
        assert_eq!(prompt_system("feature"), PROMPT_SYSTEM_FEATURE);
        assert_eq!(prompt_system("clean"), PROMPT_SYSTEM_CLEAN);
        assert_eq!(
            prompt_system("нет-такого"),
            PROMPT_SYSTEM_TASK,
            "неизвестный вид - обычная задача"
        );
    }

    #[test]
    fn docs_list_and_read_are_sandboxed() {
        let f = Fixture::new("docs-read");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let docs = Path::new(&f.ai_root).join("docs");
        fs::create_dir_all(&docs).expect("docs");
        fs::write(docs.join("b.md"), "# B\n").expect("b");
        fs::write(docs.join("a.md"), "# A\n").expect("a");
        fs::write(docs.join("note.txt"), "x").expect("txt");
        let list = facade.docs_list().expect("список");
        assert_eq!(list, ["a.md", "b.md"], "только .md, по алфавиту");
        assert_eq!(facade.docs_read("a.md").expect("чтение"), "# A\n");
        assert!(
            facade.docs_read("..\\settings.json").is_err(),
            "выход из docs запрещён"
        );
        assert!(facade.docs_read("note.txt").is_err(), "только .md");
        assert!(facade.docs_read("nope.md").is_err(), "нет файла");
    }

    #[test]
    fn models_registry_reads_from_data_dir() {
        let f = Fixture::new("models-registry");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let path = facade.settings().models_registry_path();
        std::fs::create_dir_all(path.parent().expect("каталог data")).expect("data");
        std::fs::write(
            &path,
            r#"{"roots": {"comfy": "D:/AI/ComfyUI/models"},
                "models": [{"id": "m", "root": "comfy", "path": "x.safetensors"}]}"#,
        )
        .expect("models.json");
        let reg = facade.models_registry().expect("реестр читается");
        assert_eq!(reg.models[0].id, "m");
        assert!(reg.path_of("m").expect("путь").ends_with("x.safetensors"));
    }

    #[test]
    fn write_any_file_sandbox_extension_and_force() {
        let f = Fixture::new("any-file");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let bytes = facade
            .write_any_file("notes/idea.md", "# идея\n", false)
            .expect("запись внутри AiRoot");
        assert_eq!(bytes, "# идея\n".len());
        let path = Path::new(&f.ai_root).join("notes").join("idea.md");
        assert_eq!(fs::read_to_string(&path).expect("файл"), "# идея\n");
        // Существующий без force - отказ, содержимое цело.
        let err = facade
            .write_any_file("notes/idea.md", "x", false)
            .expect_err("уже есть");
        assert!(err.to_string().contains("уже есть"), "{err}");
        assert_eq!(fs::read_to_string(&path).expect("файл"), "# идея\n");
        // force перезаписывает.
        facade
            .write_any_file("notes/idea.md", "x", true)
            .expect("перезапись");
        assert_eq!(fs::read_to_string(&path).expect("файл"), "x");
        // Исполняемое расширение запрещено.
        let err = facade
            .write_any_file("evil.ps1", "x", false)
            .expect_err("расширение");
        assert!(err.to_string().contains("недопустимый тип"), "{err}");
        // Выход из корня - отказ.
        let err = facade
            .write_any_file("../evil.md", "x", false)
            .expect_err("вне корня");
        assert!(
            !err.to_string().is_empty(),
            "отказ вне корня: текст не пуст"
        );
    }

    #[test]
    fn harness_apply_writes_under_ai_root_and_conflicts_without_force() {
        let f = Fixture::new("harness-apply");
        let queue = f.queue_arc();
        let facade = f.facade(&queue);
        let files = vec![
            ("AGENTS.md".to_string(), "v1\n".to_string()),
            ("skills/alpha/SKILL.md".to_string(), "скилл\n".to_string()),
        ];
        let written = facade
            .apply_harness("harness-proj", &files, false)
            .expect("запись под AiRoot");
        assert_eq!(written, ["AGENTS.md", "skills/alpha/SKILL.md"]);
        let root = Path::new(&f.ai_root).join("harness-proj");
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).expect("файл на месте"),
            "v1\n"
        );
        // Повтор без force — конфликт со списком, содержимое не тронуто.
        let err = facade
            .apply_harness("harness-proj", &files, false)
            .expect_err("конфликт без force");
        assert!(
            matches!(&err, ApiError::HarnessConflict(paths)
                if paths == &vec!["AGENTS.md".to_string(), "skills/alpha/SKILL.md".to_string()]),
            "конфликт со списком файлов: {err}"
        );
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).expect("файл цел"),
            "v1\n",
            "без force существующее не перезаписывается"
        );
        // С force — перезаписывает.
        let v2 = vec![("AGENTS.md".to_string(), "v2\n".to_string())];
        facade
            .apply_harness("harness-proj", &v2, true)
            .expect("force-запись");
        assert_eq!(
            fs::read_to_string(root.join("AGENTS.md")).expect("файл перезаписан"),
            "v2\n"
        );
        // Выход за AiRoot — отказ; выход файла манифеста — отказ.
        let err = facade
            .apply_harness("../outside-harness", &files, true)
            .expect_err("цель вне AiRoot");
        assert!(
            matches!(&err, ApiError::Harness(m) if m.contains("вне AiRoot")),
            "отказ песочницы: {err}"
        );
        let evil = vec![("../evil.md".to_string(), "x".to_string())];
        let err = facade
            .apply_harness("harness-proj", &evil, true)
            .expect_err("файл вне цели");
        assert!(
            matches!(&err, ApiError::Harness(_)),
            "невалидный путь файла: {err}"
        );
        assert!(!root.join("evil.md").exists(), "ничего не записано");
    }

    #[test]
    fn prompt_generate_without_live_llm_is_error_not_panic() {
        // Temp settings, движки/LLM на мёртвом порту :9 — живой LLM не нужен и не зовётся.
        let dir = tmp_dir("prompt-dead-llm");
        fs::create_dir_all(dir.join("data")).expect("app-каталог");
        let ai_root = dir.to_string_lossy().replace('\\', "/");
        let settings_path = dir.join("settings.json");
        fs::write(
            &settings_path,
            format!("{{ \"AiRoot\": \"{ai_root}\", \"OllamaUrl\": \"http://127.0.0.1:9\" }}"),
        )
        .expect("settings.json пишется");
        let settings = Settings::load(&settings_path);
        let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
        let facade = ReadFacade::open(settings, queue);
        // Пустая идея — ошибка до вызова LLM.
        let err = facade
            .generate_prompt("  ", "task")
            .expect_err("пустая идея");
        assert!(matches!(err, ApiError::Harness(_)), "пустая идея: {err}");
        // Мёртвый бэкенд — честная ошибка с причиной, не паника и не пустой текст.
        let err = facade
            .generate_prompt("сделай кота", "task")
            .expect_err("LLM недоступна");
        assert!(
            matches!(&err, ApiError::Harness(m) if m.contains("LLM")),
            "причина в ошибке: {err}"
        );
    }

    #[test]
    fn reconnect_waits_for_confirmation_when_drive_returns() {
        let dir = tmp_dir("return-drive");
        let profile = dir.join("settings.json");
        let old = dir.join("old");
        fs::write(&profile, serde_json::json!({"AiRoot":old}).to_string()).expect("profile");
        let gate = open_app(&profile);
        fs::create_dir(&old).expect("return");
        assert!(matches!(
            gate.storage_status(),
            studio_core::settings::StorageStatus::Unavailable { .. }
        ));
        let active = gate.connect_storage(&old).expect("confirm");
        assert!(matches!(
            active.storage_status(),
            studio_core::settings::StorageStatus::Available
        ));
        assert!(!old.join("data").exists());
    }

    #[test]
    fn reconnect_reads_existing_queue_without_normalizing_it() {
        let dir = tmp_dir("resume-existing");
        let profile = dir.join("settings.json");
        let target = dir.join("old");
        let path = target.join("data/queue/queue.json");
        fs::create_dir_all(path.parent().expect("folder")).expect("queue dir");
        let original = br#"{"items":[{"id":"previous","payload":{},"status":"waiting"}]}"#;
        fs::write(&path, original).expect("fixture");
        let active = open_app(&profile)
            .connect_storage(&target)
            .expect("connect");
        assert!(active.queue_arc().find("previous").is_some());
        assert_eq!(fs::read(path).expect("queue"), original);
        assert!(active.connect_storage(&dir.join("other")).is_err());
        assert!(!dir.join("other").exists());
    }

    #[test]
    fn reconnect_recovers_backup_without_touching_either_copy() {
        let dir = tmp_dir("backup-connect");
        let target = dir.join("storage");
        let folder = target.join("data/queue");
        fs::create_dir_all(&folder).expect("folder");
        let primary = folder.join("queue.json");
        let backup = folder.join("queue.json.bak");
        let good = br#"{"items":[{"id":"previous","payload":{},"status":"waiting"}]}"#;
        fs::write(&primary, b"broken").expect("primary");
        fs::write(&backup, good).expect("backup");
        let gate = open_app(&dir.join("settings.json"));
        let active = gate.connect_storage(&target).expect("recover");
        assert!(active.queue_arc().find("previous").is_some());
        assert_eq!(fs::read(&primary).expect("old primary"), b"broken");
        assert_eq!(fs::read(&backup).expect("backup"), good);
    }

    #[test]
    fn reconnect_refuses_unreadable_queue_before_saving_profile() {
        let dir = tmp_dir("broken-connect");
        let profile = dir.join("settings.json");
        let target = dir.join("storage");
        let path = target.join("data/queue/queue.json");
        fs::create_dir_all(path.parent().expect("folder")).expect("queue dir");
        fs::write(&path, b"broken").expect("fixture");
        let gate = open_app(&profile);
        assert!(gate.connect_storage(&target).is_err());
        assert!(!profile.exists());
        assert_eq!(fs::read(path).expect("queue"), b"broken");
    }

    #[test]
    fn missing_root_never_receives_writes_after_reconnect() {
        let dir = tmp_dir("missing-stale");
        let profile = dir.join("settings.json");
        let old = dir.join("old");
        fs::write(&profile, serde_json::json!({"AiRoot":old}).to_string()).expect("profile");
        let stale = open_app(&profile);
        let target = dir.join("new");
        let active = stale.connect_storage(&target).expect("bind");
        assert!(!target.join("data").exists());
        active.clear_finished().expect("new queue");
        active.wish_add("new idea").expect("new wishlist");
        assert!(target.join("data/queue/queue.json").is_file());
        assert!(target.join("data/wishlist.json").is_file());
        // Старая папка появилась снова. Её очередь и идеи принадлежат другому сеансу.
        let previous_queue = old.join("data/queue/queue.json");
        let previous_wishes = old.join("data/wishlist.json");
        fs::create_dir_all(old.join("data/queue")).expect("old drive");
        fs::write(&previous_queue, b"sentinel queue").expect("queue");
        fs::write(&previous_wishes, b"sentinel wishes").expect("wishlist");
        let cleared = stale.clear_finished();
        let added = stale.wish_add("local idea");
        assert_eq!(
            fs::read(previous_queue).expect("old queue"),
            b"sentinel queue"
        );
        assert_eq!(
            fs::read(previous_wishes).expect("old wishes"),
            b"sentinel wishes"
        );
        assert!(cleared.is_err() && added.is_err());
    }

    #[test]
    fn missing_root_stays_missing_until_explicit_reconnect() {
        let dir = tmp_dir("missing-reconnect");
        let profile = dir.join("settings.json");
        let lost = dir.join("removable");
        fs::write(&profile, serde_json::json!({"AiRoot":lost}).to_string()).expect("profile");
        let facade = open_app(&profile);
        assert!(
            !lost.exists(),
            "opening a profile recreated the missing drive"
        );
        assert!(facade.settings().reconnect_hint().is_some());
        assert!(facade.settings().ensure_dirs().is_err());
        assert!(!lost.exists());
        let target = dir.join("replacement");
        facade.bind_storage_root(&target).expect("reconnect");
        let fresh = open_app(&profile);
        assert_eq!(fresh.settings().queue_file(), fresh.queue_arc().file());
        assert!(target.join("data").is_dir());
        assert!(!lost.exists());
    }

    #[test]
    fn portable_profile_is_local_and_data_follows_selected_storage() {
        let parent = tmp_dir("portable");
        let bin = parent.join("copy");
        fs::create_dir(&bin).expect("portable copy");
        let exe = bin.join("ais.exe");
        let legacy = parent.join("settings.json");
        fs::write(&legacy, b"unrelated settings").expect("legacy");
        assert_eq!(settings_path_for_exe(&exe), legacy);
        fs::write(bin.join(studio_core::settings::PORTABLE_MARKER), b"").expect("marker");
        let profile = settings_path_for_exe(&exe);
        assert_eq!(profile, bin.join("settings.json"));
        let gate = open_app(&profile);
        assert!(!profile.exists());
        let target = parent.join("user-selected");
        gate.connect_storage(&target).expect("choose");
        let reopened = open_app(&settings_path_for_exe(&bin.join("ais-ui.exe")));
        assert!(reopened.settings().queue_file().starts_with(&target));
        assert!(reopened.settings().log_dir().starts_with(&target));
        assert!(reopened.settings().log_dir().is_dir());
        assert!(!bin.join("data").exists());
        assert_eq!(fs::read(&legacy).expect("legacy"), b"unrelated settings");
    }

    #[test]
    fn open_app_unbound_writes_nothing_and_queue_is_empty() {
        // ROOT (26.12.2026, docs/decisions.md): чистый старт — окно открывается, но до
        // выбора папки в хранилище нет записей: ни settings.json, ни logs/runs, ни
        // queue.json; очередь в памяти пуста. Отрицательный тест: старт-операции вернутся
        // — тест упадёт на непустом каталоге.
        let dir = tmp_dir("open-app-unbound");
        let settings_path = dir.join("settings.json");
        let facade = open_app(&settings_path);
        assert!(!facade.settings().is_bound(), "файла нет — привязки нет");
        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            entries.is_empty(),
            "чистый старт не записывает ничего: {entries:?}"
        );
        assert!(
            facade.queue_snapshot().rows.is_empty(),
            "queue.load не выполнялся — очередь пуста"
        );
    }

    #[test]
    fn settings_edit_refuses_when_unbound() {
        // ROOT (26.12.2026): непривязанный профиль — правка из окна настроек отклоняется:
        // дефолтный settings.json пре-коммитил бы AiRoot без выбора папки.
        let dir = tmp_dir("settings-edit-unbound");
        let settings_path = dir.join("settings.json");
        let facade = open_app(&settings_path);
        assert!(!facade.settings().is_bound());
        let err = facade
            .update_default_count(5)
            .expect_err("непривязанный профиль — отказ");
        assert!(
            matches!(err, ApiError::Settings(SettingsError::Unbound { .. })),
            "получено: {err:?}"
        );
        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            entries.is_empty(),
            "до выбора папки не записано ничего: {entries:?}"
        );
    }

    /// Акт привязки из экрана выбора (ROOT R2.3): непривязанный фасад →
    /// `bind_storage_root` → settings.json записан выбранным корнем, профиль
    /// привязан, хранилище доступно. Старт-операции сессии не выполняются
    /// (решение R2.3): logs/runs под новым корнем после привязки НЕТ.
    #[test]
    fn bind_storage_root_binds_selected_folder() {
        let dir = tmp_dir("bind-storage-root");
        let settings_path = dir.join("settings.json");
        let facade = open_app(&settings_path);
        assert!(!facade.settings().is_bound());
        let root = dir.join("storage");
        facade
            .bind_storage_root(&root)
            .expect("несуществующий корень создаётся актом привязки");
        let settings = facade.settings();
        assert!(settings.is_bound(), "привязка совершена");
        assert_eq!(
            Path::new(&settings.ai_root),
            root,
            "ai_root — выбранный корень"
        );
        assert_eq!(
            settings.storage_status(),
            studio_core::settings::StorageStatus::Available,
            "хранилище доступно после привязки"
        );
        // settings.json — акт привязки записан (файл профиля, не корень).
        let text = fs::read_to_string(&settings_path).expect("settings.json записан");
        assert!(text.contains("storage"), "AiRoot в файле: {text}");
        // Намеренное отложение (R2.3): start-операции сессии не выполняются.
        assert!(
            !root.join("data").exists(),
            "ensure_dirs после привязки в сессии не выполнялся"
        );
    }

    /// Отказ привязки дословно и без записей (ROOT R2.3): относительный путь →
    /// `SettingsError::BindRoot`; состояние прежнее (непривязан), в каталоге
    /// профиля пусто — повтор возможен.
    #[test]
    fn bind_storage_root_reject_is_verbatim_and_writes_nothing() {
        let dir = tmp_dir("bind-storage-reject");
        let settings_path = dir.join("settings.json");
        let facade = open_app(&settings_path);
        let err = facade
            .bind_storage_root(Path::new(r"storage\относительный"))
            .expect_err("относительный путь отклоняется");
        assert!(
            matches!(err, ApiError::Settings(SettingsError::BindRoot { .. })),
            "получено: {err:?}"
        );
        assert!(
            err.to_string().contains("путь не абсолютный"),
            "причина дословно: {err}"
        );
        assert!(!facade.settings().is_bound(), "состояние не изменилось");
        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            entries.is_empty(),
            "отказ не записывает ничего: {entries:?}"
        );
    }

    /// Переподключение после Unavailable (ROOT R2.3, смена буквы диска): корень
    /// потерян → привязка нового корня восстанавливает хранилище (семантика
    /// R2.1/R2.2 не менялась — повторный `bind_root`).
    #[test]
    fn bind_storage_root_reconnects_unavailable_storage() {
        let dir = tmp_dir("bind-storage-reconnect");
        // Корень «потерян» детерминированно: AiRoot — путь под ФАЙЛОМ (создать
        // нельзя, stat — NotFound). open_app здесь стартовые операции пробует и
        // глотает сбой диска (let _): состояние Unavailable сохраняется.
        fs::write(dir.join("blocker"), "не каталог".as_bytes()).expect("blocker");
        let lost = dir.join("blocker").join("sub");
        let settings_path = dir.join("settings.json");
        // AiRoot сериализует serde_json (экранирование обратных слешей — идиомата
        // Fixture: прямой format! с «\» дал бы битый JSON → дефолты → запись мимо
        // временного каталога).
        fs::write(
            &settings_path,
            serde_json::to_string(&serde_json::json!({ "AiRoot": lost.to_string_lossy() }))
                .expect("json"),
        )
        .expect("settings.json");
        let facade = open_app(&settings_path);
        assert!(
            matches!(
                facade.settings().storage_status(),
                studio_core::settings::StorageStatus::Unavailable { .. }
            ),
            "хранилище недоступно до переподключения"
        );
        let fresh = dir.join("reconnected");
        fs::create_dir_all(&fresh).expect("новый корень");
        facade
            .bind_storage_root(&fresh)
            .expect("переподключение к доступному корню");
        assert_eq!(
            facade.settings().storage_status(),
            studio_core::settings::StorageStatus::Available,
            "хранилище восстановлено"
        );
        assert!(
            facade.settings().reconnect_hint().is_none(),
            "подсказка переподключения больше не нужна"
        );
    }

    /// Создание подпапок раскладки — только четыре и только по вызову (ROOT
    /// R2.3): чужие файлы в корне целы; повтор идемпотентен; непривязанный
    /// профиль отклоняется без записей.
    #[test]
    fn create_layout_dirs_only_four_and_foreign_intact() {
        let dir = tmp_dir("create-layout-dirs");
        let settings_path = dir.join("settings.json");
        // Непривязанный профиль: создавать нечего — отказ, записей нет.
        let facade = open_app(&settings_path);
        let err = facade
            .create_layout_dirs()
            .expect_err("без привязки создание отклоняется");
        assert!(
            matches!(err, ApiError::Settings(SettingsError::Unbound { .. })),
            "получено: {err:?}"
        );
        let entries: Vec<String> = fs::read_dir(&dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(entries.is_empty(), "отказ не создаёт папок: {entries:?}");

        // Привязанный профиль с чужим файлом в корне. AiRoot — временный каталог
        // (дефолт D:\AI — живое хранилище владельца; тест в него не пишет).
        let root = dir.join("storage");
        fs::create_dir_all(&root).expect("корень");
        fs::write(root.join("чужой.txt"), "владелец".as_bytes()).expect("чужой файл");
        fs::write(
            &settings_path,
            serde_json::to_string(&serde_json::json!({ "AiRoot": dir.to_string_lossy() }))
                .expect("json"),
        )
        .expect("settings.json");
        // С активной очередью перепривязка недопустима. Проверяем ещё и
        // сохранность чужого файла при выборе из чистого профиля.
        let running = open_app(&settings_path);
        assert!(running.bind_storage_root(&root).is_err());
        let gate = open_app(&dir.join("fresh-settings.json"));
        let facade = gate.connect_storage(&root).expect("привязка");
        facade.create_layout_dirs().expect("создание");
        for rel in studio_core::settings::AIS_LAYOUT_DIRS {
            assert!(root.join(rel).is_dir(), "папка раскладки создана: {rel}");
        }
        assert!(
            root.join("чужой.txt").is_file(),
            "чужие файлы в корне целы (контракт ROOT)"
        );
        // Повторный вызов идемпотентен (create_dir_all).
        facade.create_layout_dirs().expect("повтор");
        assert_eq!(
            fs::read(root.join("чужой.txt")).expect("чужой файл цел"),
            "владелец".as_bytes()
        );
    }
}
