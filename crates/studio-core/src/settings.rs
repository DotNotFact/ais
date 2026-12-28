//! `settings.json` — настройки AIS (Settings.cs, 124 строки; parity-map:109,155) — задача 3.4.
//!
//! ВСЕ числа — здесь, а не хардкод в коде (AGENTS.md:30): порт демона, таймауты, пороги
//! (VRAM-мьютекс, Health), лимит bulk-операций очереди. Дефолты — дословно инициализаторы C#
//! Settings.cs; числа, которые C# держит вне Settings (порт — Dashboard.cs:66, лимит 500 —
//! QueueOps.cs:19, VRAM 14,4 — требование studio-media, пороги Health — Health.cs), вынесены
//! в конфиг поparity-map:145/155 и AGENTS.md (отклонения — в отчёте 3.4 для decisions.md).
//!
//! Граница I/O (AGENTS.md studio-core): разрешена только загрузка/сохранение settings.
//! [`Settings::load`] не падает (паритет C#): нет файла → дефолты; файл занят (ошибка ввода-
//! вывода) → дефолты + [`Settings::load_warning`]; битый → откладывается рядом
//! (`.corrupt-<timestamp>`), дефолты + предупреждение; CLI печатает предупреждение владельцу.
//!
//! Акт привязки (ROOT R2.1, 26.12.2026): [`Settings::bind_root`] — валидация выбранного
//! корня (абсолютный / существует или создаваем / write-проба) + `ai_root` + `bound` +
//! явный save (settings.json). Каталоги logs/runs/queue и подпапки раскладки
//! ([`AIS_LAYOUT_DIRS`]) привязка НЕ создаёт — отдельные явные шаги (раунды 2.2–2.4).
//! [`suggest_layout`] — чистое предложение раскладки, без I/O.
//!
//! Детект недоступности хранилища (ROOT R2.2, 26.12.2026): [`Settings::storage_status`] —
//! read-only stat корня привязанного профиля (смена буквы диска: три состояния
//! [`StorageStatus`]: Unbound / Available / Unavailable с «что случилось + что сделать»).
//! Записи нет, поведение [`Settings::load`] не меняется; переподключение — повторный
//! [`Settings::bind_root`] на новом корне.
//!
//! Детект портативного режима (ROOT R2.4, 26.12.2026): [`portable_marker_present`] —
//! read-only проверка маркера `portable.txt` в каталоге exe (решение владельца
//! 2026-12-05; режим НЕ выводится из существования `data\`). Это только детект
//! факта активации: исполнение маркера (locations данных) — после решения
//! владельца (развилка в docs/decisions.md, запись R2.4).
//!
//! Формат: JSON с комментариями и trailing commas (C# Settings.Json:
//! `ReadCommentHandling.Skip` + `AllowTrailingCommas`, Settings.cs:62–63) — парсер json5
//! (superset; урок 3.1: реальные данные парсятся идентично). Имена полей — `PascalCase`,
//! как в реальном `app\settings.json`; C# `PropertyNameCaseInsensitive` — у serde регистр
//! чувствителен (отклонение — в отчёте).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// C# Settings.cs:101 — файл занят (окно, антивирус, вторая команда); CLI печатает владельцу.
const BUSY_WARNING: &str = "settings.json занят — работаю с настройками по умолчанию; запись повторится, когда файл освободится";

/// C# Settings.cs:110 — битый файл не отложился (место `.corrupt-*` занято или перемещение не удалось).
const CORRUPT_NOT_DEFERRED_WARNING: &str =
    "settings.json битый и не отложился — работаю с настройками по умолчанию";

/// Ошибка записи/сериализации настроек (thiserror; сообщение = «что случилось + что сделать»).
#[derive(Debug, Error)]
pub enum SettingsError {
    /// settings.json записать не удалось (файл занят, нет доступа): настройки остаются
    /// валидными в памяти, запись повторится при следующем запуске (C# Settings.cs:68–70 —
    /// запись на диск не должна ронять CLI).
    #[error(
        "не удалось записать {path}: {reason} — настройки останутся валидными в памяти, запись повторится при следующем запуске"
    )]
    Write { path: String, reason: String },

    /// Каталог (logs/runs, C# Settings.cs:120–121) создать не удалось.
    #[error("не удалось создать {path}: {reason}")]
    MkDir { path: String, reason: String },

    /// Чистый старт без привязки хранилища (ROOT, 26.12.2026): settings.json отсутствует —
    /// файла нет, а не он битый (битый/занятый — существующий профиль с дефолтами). До выбора
    /// папки хранилища записи нет: каталоги logs/runs (C# Settings.cs:120–121 создавал их в
    /// `Load`) не создаются. Отклонение задокументировано в docs/decisions.md.
    #[error(
        "хранилище не привязано: {path} отсутствует — выбери папку хранилища; до выбора каталоги не создаются"
    )]
    Unbound { path: String },

    /// Отказ привязки корня (ROOT R2.1, 26.12.2026): корень непригоден как хранилище —
    /// не абсолютный путь, занят файлом, не создаётся либо read-only/недоступен. Акт
    /// привязки не оставляет частичных записей: состояние в памяти и на диске прежнее.
    /// Сообщение — «что случилось + что сделать».
    #[error("не удалось привязать корень {path}: {reason} — {hint}")]
    BindRoot {
        /// Отклонённый путь (как передан).
        path: String,
        /// Что случилось (результат валидации или причина ОС).
        reason: String,
        /// Что сделать (выбрать другую папку / проверить права доступа).
        hint: String,
    },

    /// Настройки не сериализуются в JSON (практически — NaN/Infinity в числовом поле:
    /// JSON их не поддерживает; из файла NaN/Infinity прийти не могут).
    #[error(
        "настройки не сериализуются: {0} — проверьте числовые поля (JSON не поддерживает NaN/Infinity)"
    )]
    Serialize(String),

    /// Путь к settings.json не задан: в C# `FilePath` ставит [`Settings::load`] (Settings.cs:66,113);
    /// загрузите настройки через [`Settings::load`].
    #[error("путь к settings.json не задан — загрузите настройки через Settings::load(path)")]
    NoFilePath,

    /// Замок записи settings.json занят другим процессом (AIS-10, plans/08 шаг 1): запись
    /// НЕ выполнена. Явная ошибка (правило `state-owner.md`: тихий no-op запрещён) —
    /// повтори после освобождения замка.
    #[error(
        "замок записи settings.json занят (процесс {holder_pid}, захват {since}) — запись не выполнена; повтори после освобождения"
    )]
    Locked {
        /// PID процесса, держащего замок.
        holder_pid: u32,
        /// Время захвата lock-файла (ISO UTC).
        since: String,
    },

    /// Поле, редактируемое из UI (задача 6.4b), не прошло валидацию: значение
    /// НЕ записано ни в память, ни на диск. Сообщение — «что случилось + что сделать».
    #[error("настройка «{field}» недопустима: {value} — {hint}")]
    Invalid {
        /// Имя поля по-русски (как в окне настроек).
        field: String,
        /// Отклонённое значение (строкой — как ввёл владелец).
        value: String,
        /// Что допустимо вместо этого.
        hint: String,
    },
}

impl From<crate::filelock::LockError> for SettingsError {
    /// Ошибка замка становится явной ошибкой настроек: Busy → [`SettingsError::Locked`]
    /// (запись не выполнена), IO → [`SettingsError::Write`].
    fn from(e: crate::filelock::LockError) -> Self {
        match e {
            crate::filelock::LockError::Busy {
                holder_pid, since, ..
            } => Self::Locked { holder_pid, since },
            crate::filelock::LockError::Io { path, reason } => Self::Write { path, reason },
        }
    }
}

/// Состояние хранилища профиля (ROOT R2.2, 26.12.2026).
///
/// Три состояния различимы — «привязки нет» ≠ «хранилище пропало». Детект
/// ([`Settings::storage_status`]) — read-only stat корня: записи нет, поведение
/// [`Settings::load`] не меняется. Типичный случай [`StorageStatus::Unavailable`] —
/// смена буквы диска (`ai_root=D:\AI`, диск D: пропал/переименован): привязка не
/// сломана, но хранилище недоступно.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageStatus {
    /// Чистый старт: settings.json отсутствует, выбора папки хранилища ещё не было —
    /// привязка совершается [`Settings::bind_root`].
    Unbound,
    /// Профиль привязан и корень существует каталогом — хранилище доступно.
    Available,
    /// Профиль привязан, но корень недоступен (пропавший диск/смена буквы, удалённая
    /// папка, путь занят файлом). [`StorageStatus::Unavailable::reason`] — что
    /// случилось; [`StorageStatus::Unavailable::hint`] — что сделать (для UI
    /// переподключения, раунд 2.3). Привязка при этом НЕ сломана:
    /// [`Settings::is_bound`] остаётся true, [`Settings::ai_root`] прежний.
    Unavailable {
        /// Что случилось (путь и причина детекта).
        reason: String,
        /// Что сделать (переподключить хранилище — выбрать доступную папку).
        hint: String,
    },
}

/// Допустимый диапазон «Вариантов по умолчанию» для правки из окна (6.4b):
/// константа валидации ядра (прецедент — `projects::project_name_max_len`).
///
/// Значения из файла вне диапазона НЕ отклоняются загрузкой (паритет C#) —
/// диапазон проверяется только при записи из UI ([`Settings::validate_editable`]).
pub const DEFAULT_COUNT_RANGE: (i32, i32) = (1, 100);

/// Допустимые режимы переписчика (Settings.cs:18–19: local|web|raw + дефолт auto).
/// Порядок — как в подсказке владельцу.
pub const REWRITE_MODES: [&str; 4] = ["auto", "local", "web", "raw"];

/// Четыре папки раскладки AIS относительно выбранного корня (ROOT, 26.12.2026).
///
/// Контракт (local-plan.md:37): «Предложение для выбранного корня — AIS/modules,
/// AIS/models, AIS/workflows, AIS/cache с относительными путями».
///
/// Обоснование имён — дословно из контракта. Префикс `AIS\` отделяет данные студии от
/// чужих файлов в выбранном корне (контракт: «сохранность чужих файлов»): студия занимает
/// свою подпапку, чужое в корне не трогает. Обратный слэш — формат Windows (студия —
/// Windows `x86_64`, AGENTS.md:8). Это предложение раскладки, а не настраиваемое число:
/// в конфиг не выносится (числа из конфига — AGENTS.md:30 — о параметрах студии).
pub const AIS_LAYOUT_DIRS: [&str; 4] = [
    r"AIS\modules",
    r"AIS\models",
    r"AIS\workflows",
    r"AIS\cache",
];

/// Пункт предложения раскладки: относительный путь (как показывают владельцу) и
/// абсолютный (корень + относительный).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutEntry {
    /// Относительный путь от выбранного корня (например, `AIS\modules`).
    pub relative: &'static str,
    /// Абсолютный путь: корень + [`LayoutEntry::relative`].
    pub absolute: PathBuf,
}

/// Настройки из `settings.json` (Settings.cs) — единый источник чисел студии (AGENTS.md:30).
///
/// Поля C# (Settings.cs:9–42) — значения и семантика дословно из инициализаторов.
/// Дополнительные числа (отклонения от C# — см. отчёт 3.4): [`Settings::daemon_port`],
/// [`Settings::queue_bulk_limit`], [`Settings::vram_mutex_gb`] и пороги `health_*`
/// (parity-map:145 «вынести в конфиг»).
///
/// Отсутствующие поля получают дефолты C# (контейнерный `#[serde(default)]` →
/// `Settings::default()`). Неизвестные поля JSON при чтении игнорируются, но сохраняются
/// для lossless-перезаписи ([`Settings::unknown_keys`] — паритет C# `_unknown`, 13.12.2026;
/// раньше перезапись стирала чужие ключи — известный баг, закрыт).
/// Имена — `PascalCase` (`rename_all`; реальный `settings.json` — `PascalCase`).
// bool-поля — формат конфига C# (serde читает/пишет их bool'ами; Settings.cs:9–42):
// замена на enum'ы изменила бы формат settings.json. `bound` (ROOT, 26.12.2026) —
// рантайм-поле (serde skip), в файл не попадает. Прецедент явного allow —
// #[allow(clippy::too_many_lines)] в selftest.rs.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Settings {
    // ── Поля C# Settings.cs:9–42 (порядок объявления — как в C#: порядок записи на диск) ──
    /// Корень студии (C# Settings.cs:9). Производные пути ([`Settings::data_dir`] и остальные)
    /// считаются от него.
    pub ai_root: String,
    /// Адрес `ComfyUI` (C# Settings.cs:10).
    pub comfy_url: String,
    /// Адрес Ollama (C# Settings.cs:11).
    pub ollama_url: String,
    /// Модель-переписчик. gemma4:12b — Apache-2.0, хороший русский, ~8 ГБ (C# Settings.cs:12–13).
    pub llm_model: String,
    /// Температура переписчика (C# Settings.cs:14).
    pub llm_temperature: f64,
    /// Бэкенд переписчика: `ollama` (по умолчанию) | `openai` (OpenAI-совместимый
    /// локальный сервер, напр. llama.cpp владельца). Rust-расширение (в C# нет);
    /// неизвестное значение читается как `ollama` (fail-safe — см. `LlmBackend::parse`
    /// в studio-media).
    pub llm_backend: String,
    /// База OpenAI-совместимого бэкенда (`http://host[:port]`, без `/v1` — путь
    /// добавляет клиент `/v1/chat/completions`). Пустое при `openai` означает
    /// `http://127.0.0.1:8091` (локальный llama.cpp владельца). Rust-расширение.
    pub llm_base_url: String,
    /// Реестр моделей по ролям (Rust-расширение, формат AIS): переписчик, интервью и
    /// другие берут модель по роли ([`Settings::model_for_role`]); пусто — прежние
    /// поля `LlmModel`/`ClaudeModel`. Неизвестные ключи записи переживают Load→Save.
    pub models: Vec<ModelEntry>,
    /// Путь к ffmpeg (C# Settings.cs:15).
    pub ffmpeg: String,
    /// Сколько секунд ждать холодный старт `ComfyUI` (бывает 4–5 мин при занятом диске;
    /// C# Settings.cs:16–17).
    pub comfy_start_timeout_sec: i32,
    /// Как переписывать текст: local (Ollama) | web (веб-нейронка через буфер) | raw (как есть).
    /// Запоминается (C# Settings.cs:18–19).
    pub rewrite_mode: String,
    /// Переписчик Claude (режимы auto/claude): модель для `claude -p` (C# Settings.cs:20–21).
    pub claude_model: String,
    /// Усилие переписчика Claude (C# Settings.cs:22).
    pub claude_effort: String,
    /// Путь к CLI Claude — если не найдётся сам (C# Settings.cs:20,23).
    pub claude_exe: String,
    /// Останавливаться после брифа и промпта, чтобы проверить/поправить. По умолчанию —
    /// без остановок (C# Settings.cs:24–25).
    pub review_steps: bool,
    /// Дублей/вариантов по умолчанию (C# Settings.cs:26; используется `BuildJob` — 3.2).
    pub default_count: i32,
    /// Перед озвучкой готовить текст `tools\tts_prep.py` (числа словами, ударения, словарь;
    /// C# Settings.cs:27–28).
    pub tts_prep: bool,
    /// Доп. флаги запуска `ComfyUI`, например «--use-ck-attention» (быстрое внимание
    /// comfy-kitchen) — замеры в docs\MODELS\SPEED.md (C# Settings.cs:29–30).
    pub comfy_args: String,
    /// После 2+ вариантов картинки gemma4 сверяет каждый с брифом: лучший первым, недочёты —
    /// в карточке задачи (C# Settings.cs:31–32).
    pub auto_judge: bool,
    /// Результаты без штампа «★ Важно» старше стольких дней при запуске переносятся в
    /// output\_trash-auto; 0 — не чистить (C# Settings.cs:33–34; Keep.cs).
    pub auto_clean_days: i32,
    /// Шрифт кода в роликах-уроках (Cascadia Mono, OFL, есть в Windows) — шаблон берёт его
    /// отсюда (C# Settings.cs:35–36).
    pub code_font: String,
    /// Файл ударений в tools\ (его же читает `tools\russian_stress.py`). Имя историческое,
    /// у владельца задано в settings.json (C# Settings.cs:38–39; паритет: реальное значение —
    /// «`stress_project.json`», parity-map:155).
    pub stress_dict_file: String,
    /// Remotion-шаблон уроков (данные проекта Ponial — вне D:\AI по правилу владельца;
    /// C# Settings.cs:37,40).
    pub lesson_video_dir: String,
    /// Blender без окна для рецепта 3D (постобработка GLB и превью), всегда с
    /// --factory-startup (C# Settings.cs:41–42).
    pub blender_exe: String,

    // ── Числа, которых в C# Settings НЕТ (захардкожены в других файлах C#; вынесены в
    // конфиг по AGENTS.md:30 и parity-map — отклонения зафиксированы в отчёте 3.4) ──
    /// Порт демона (контракт START.bat/STOP.bat; studio-cli). C#: 8190 — константа
    /// Dashboard.cs:66, НЕ в Settings (parity-map:155); целевой порт Rust-рантайма — 8191
    /// (решение 2026-12-05; cutover 8190 — позже, TODO.md).
    pub daemon_port: u16,
    /// Лимит bulk-операций очереди за один вызов (QueueOps.cs:19: «За раз — не больше 500
    /// задач.»; parity-map:118). В C# — хардкод; здесь — конфиг (источник для studio-queue).
    pub queue_bulk_limit: i32,
    /// Максимальная длина имени проекта, знаков (Projects.cs:124: «Имя проекта — не длиннее
    /// 60 знаков.»). В C# — хардкод в валидаторе Projects.cs; вынесено в конфиг по образцу
    /// 3.4 (`QueueBulkLimit`) и AGENTS.md:30. Текст ошибки остаётся дословным C# (число в нём
    /// зафиксировано — отклонение зафиксировано в отчёте 3.5).
    pub project_name_max_len: i32,
    /// Порог VRAM-мьютекса, ГБ: «две модели в VRAM разом запрещены; порог 14,4 ГБ — из
    /// конфига, не хардкод» (AGENTS.md:25). В C# не реализовано — требование к studio-media
    /// (parity-map:132); в Settings C# нет.
    pub vram_mutex_gb: f64,

    // ── Пороги Health-монитора (Health.cs; parity-map:145 — «вынести в конфиг») ──
    /// Доля занятой видеопамяти для предупреждения, когда генерация НЕ идёт
    /// (Health.cs:38: `UsedMb > TotalMb * 0.45`).
    pub health_vram_warn_frac: f64,
    /// Температура GPU, °C: ≥ — «bad» (Health.cs:46).
    pub health_temp_bad_c: i32,
    /// Температура GPU, °C: ≥ — «warn» (Health.cs:46).
    pub health_temp_warn_c: i32,
    /// Свободной оперативной памяти меньше (ГБ) — «bad» (Health.cs:56: `freeRam < 4`).
    pub health_ram_bad_gb: f64,
    /// Свободной оперативной памяти меньше (ГБ) — «warn» (Health.cs:56: `freeRam < 8`).
    pub health_ram_warn_gb: f64,
    /// Свободного места на диске меньше (ГБ) — «bad» (Health.cs:66: `freeGb < 15`).
    pub health_disk_bad_gb: f64,
    /// Свободного места на диске меньше (ГБ) — «warn» (Health.cs:66: `freeGb < 40`).
    pub health_disk_warn_gb: f64,
    /// Прогресс молчит дольше (с) — «bad» на ранних шагах (Health.cs:119: `120`).
    pub health_stall_sec: i32,
    /// То же на поздних шагах (stage≥3), рецепт video (Health.cs:119: `300`).
    pub health_stall_video_sec: i32,
    /// То же на поздних шагах (stage≥3), не video (Health.cs:119: `150`).
    pub health_stall_other_sec: i32,
    /// Кэш `CheckAsync` (с) (Health.cs:21: `TimeSpan.FromSeconds(3)`).
    pub health_cache_sec: i32,

    // ── HTTP API студии (studio-api::http, фаза 7.2) ──
    // Решение D-P7-8: новые ключи — ТОЛЬКО полями структуры (known-bugs:44–49:
    // `Settings::load` стирает с диска неизвестные ключи; поля структуры — известные,
    // сохраняются). В C# этих чисел НЕТ (HttpListener без таймаута запроса — осознанное
    // усиление Rust, parity-map:52); значения-дефолты — прецеденты репозитория.
    /// Таймаут ввода-вывода запроса (с): чтение сокета, дедлайн разбора заголовков/тела,
    /// пауза keep-alive между запросами одного соединения. Медленный клиент не держит
    /// соединение вечно (прецедент: `CONN_READ_TIMEOUT` studio-cli main.rs:47).
    /// Несмысленное значение (≤ 0) — дефолт (страховка, числа из конфига не теряются).
    pub api_timeout_sec: i32,
    /// Бюджет выполнения обработчика (с): превышение → 503 и закрытие соединения;
    /// застрявший поток-обработчик умирает вместе с процессом (демон-модель D-P7-4:
    /// потоки, не процессы — сироты невозможны).
    pub api_handler_timeout_sec: i32,
    /// Максимальный размер тела запроса, байт; больше → 413 (тело не читается).
    /// JSON-нагрузка студии мала (постановка задачи — килобайты), 1 MiB — с запасом.
    pub api_max_body_bytes: i64,
    /// Максимальный размер блока заголовков запроса, байт (включая request-line);
    /// больше → 431 (защита от переполнения памяти заголовками).
    pub api_max_header_bytes: i64,
    /// Максимальное число строк заголовков; больше → 431.
    pub api_max_header_count: i32,
    /// Таймаут MCP-инструментов харнеса (`repo_snapshot`/`verify`, задача 7.8), с: дольше —
    /// процесс снимается вместе с деревом (`taskkill /T /F`), ответ — isError. В C# таких
    /// инструментов нет; ключ — Rust-расширение (D-P7-8). Полный `verify.ps1` идёт ~2 мин,
    /// 600 с — с запасом на холодную сборку.
    pub harness_timeout_sec: i32,

    // ── Слой охраны вызовов (studio-api::guard, задача 7.9) ──
    // В C# движка разрешений/watchdog нет — Rust-расширение (D-P7-8); числа и политика —
    // только из конфига (AGENTS.md:30).
    /// Политика разрешений мостов: `ask` (спрашивать у клиента — по умолчанию), `never`
    /// (не спрашивать — выполнять), `deny` (запрещать опасные действия). Неизвестное
    /// значение читается как `ask` (fail-safe: спросить, а не разрешить молча).
    pub tool_policy: String,
    /// Watchdog вызовов: сколько раз ОДИН И ТОТ ЖЕ вызов (имя + аргументы) допустим за
    /// окно `watchdog_window_sec`; при достижении порога вызов останавливается.
    pub watchdog_repeat_limit: i32,
    /// Окно watchdog, с (скользящее).
    pub watchdog_window_sec: i32,
    /// Сколько секунд ACP-адаптер ждёт ответ на `session/request_permission`; нет ответа —
    /// отказ (fail-closed, не разрешать молча).
    pub acp_permission_timeout_sec: i32,

    // ── Рантайм-поля (C# [JsonIgnore]; ставит только load) ──
    /// Путь к settings.json (C# `FilePath`, Settings.cs:66,113). Не сериализуется.
    #[serde(skip)]
    file_path: Option<PathBuf>,
    /// Почему настройки взяты по умолчанию, а не с диска (битый или занятый файл) — CLI
    /// печатает это владельцу (C# `LoadWarning`, Settings.cs:84–85,101,109–111). Не сериализуется.
    #[serde(skip)]
    load_warning: Option<String>,
    /// Неизвестные ключи исходного файла (lossless round-trip; паритет C# `_unknown`):
    /// ключи других схем (Proc*, пользовательские) переживают Load→Save, значение
    /// известного поля всегда побеждает. Не сериализуется сам — мерджится в `save`.
    #[serde(skip)]
    unknown_keys: std::collections::BTreeMap<String, serde_json::Value>,
    /// Восстановление повреждённого профиля не подтверждает выбор папки.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    storage_pending: bool,
    /// Доверенный абсолютный путь получен из профиля или выбран владельцем.
    #[serde(skip)]
    bound: bool,
}

impl Settings {
    /// Модель на роль (`rewrite`, `interview`, `judge`, …): первая запись реестра
    /// [`Settings::models`], у которой роль объявлена; `None` — реестр её не знает,
    /// и вызывающий берёт прежние поля `Llm*`/`Claude*` (обратная совместимость).
    #[must_use]
    pub fn model_for_role(&self, role: &str) -> Option<&ModelEntry> {
        self.models
            .iter()
            .find(|m| m.roles.iter().any(|r| r == role))
    }
}

/// Провайдер записи реестра → бэкенд переписчика (`ollama` | `openai`).
///
/// `None` — провайдер пустой/неизвестный: настройки `LlmBackend`/`LlmBaseUrl`
/// остаются как есть (fail-safe, см. `LlmBackend::parse` в studio-media).
#[must_use]
pub fn backend_of(provider: &str) -> Option<&'static str> {
    match provider.trim().to_ascii_lowercase().as_str() {
        "ollama" => Some("ollama"),
        "llama-server" | "llamaserver" | "llama.cpp" | "openai-compatible" | "openai"
        | "lmstudio" | "lm-studio" | "vllm" => Some("openai"),
        _ => None,
    }
}

/// Предложение раскладки AIS для выбранного корня (ROOT R2.1).
///
/// Четыре относительных пути [`AIS_LAYOUT_DIRS`], отнесённые к `root`. Чистая функция —
/// без I/O: ничего не создаётся и не проверяется. Создание подпапок — отдельный явный
/// шаг после подтверждения владельца (раунд 2.3); [`Settings::bind_root`] подпапки НЕ создаёт.
#[must_use]
pub fn suggest_layout(root: &Path) -> Vec<LayoutEntry> {
    AIS_LAYOUT_DIRS
        .iter()
        .map(|rel| LayoutEntry {
            relative: rel,
            absolute: root.join(rel),
        })
        .collect()
}

/// Имя файла маркера портативного режима (решение владельца 2026-12-05).
///
/// «Портативный режим активируется маркером `portable.txt` рядом с exe либо
/// флагом CLI». Имя — часть контракта владельца (прецедент —
/// [`AIS_LAYOUT_DIRS`]), не настраиваемое число: в конфиг не выносится.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// Детект портативного режима (ROOT R2.4): маркер `portable.txt` рядом с exe.
///
/// Положение маркера — КАТАЛОГ exe (`exe_dir.join(PORTABLE_MARKER)`):
/// мастер-промт `RUST-STUDIO-ПРОМПТ.md:162` («маркерным файлом `portable.txt`
/// рядом с exe, как у `StreamTube`») и критерий приёмки там же :275 («копия exe
/// в чистую папку + `portable.txt`»). Идиома exe→родитель (путь settings.json,
/// `default_settings_path` в studio-api; паритет C# `AppContext.BaseDirectory\..`)
/// — для settings.json, НЕ положение маркера: маркер живёт рядом с exe.
///
/// Что функция НЕ делает (решение владельца 2026-12-05 + развилка R2.4):
/// - режим НЕ выводится из существования `data\` (папка может быть без маркера —
///   пин-тест `portable_mode_not_inferred_from_data_dir`);
/// - размещение настроек определяет вызывающая сторона. При наличии маркера
///   настройки лежат рядом с exe, очередь и логи остаются в выбранной папке.
///
/// Вызывающая сторона передаёт каталог exe (`std::env::current_exe()` → parent):
/// ядро про `current_exe` не знает (граница studio-core). Read-only stat:
/// записей нет; каталог с именем маркера маркером НЕ считается (`is_file`).
#[must_use]
pub fn portable_marker_present(exe_dir: &Path) -> bool {
    exe_dir.join(PORTABLE_MARKER).is_file()
}

/// Модель в реестре [`Settings::models`] (Rust-расширение): одна запись на модель,
/// роли решают, кого звать.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct ModelEntry {
    /// Имя модели для провайдера (`gemma4:12b`, `qwen4-35b-a3b`…).
    pub id: String,
    /// Как её звать: `ollama` | `llama-server` | `openai-compatible` | `claude` | `gemini`.
    /// Неизвестное значение не отвергается при загрузке — решает вызывающий.
    pub provider: String,
    /// Адрес сервера; пусто/нет — умолчание провайдера.
    pub endpoint: Option<String>,
    /// Окно контекста в токенах (справка для выбора).
    pub ctx: Option<u32>,
    /// Свободные метки: `fast`, `smart`, `local`, `paid`…
    pub tags: Vec<String>,
    /// Роли, которые модель может исполнять: `rewrite`, `interview`, `judge`…
    pub roles: Vec<String>,
    /// Цена за 1000 входных токенов в целых микроединицах валюты (денежная единица × 1e6).
    /// Нет цены - стоимость не считается (честный ноль, а не выдумка).
    pub price_in_micro_per_1k: Option<u64>,
    /// Цена за 1000 выходных токенов в микроединицах.
    pub price_out_micro_per_1k: Option<u64>,
}

impl ModelEntry {
    /// Стоимость токенов по ценам записи (микроединицы); нет цен - `None`.
    ///
    /// Целые микроединицы и умножение перед делением: без `f64` и без
    /// потери копеек.
    #[must_use]
    pub fn cost_micro_usd(&self, tokens_in: u64, tokens_out: u64) -> Option<u64> {
        let price_in = self.price_in_micro_per_1k?;
        let price_out = self.price_out_micro_per_1k?;
        let cost_in = tokens_in.checked_mul(price_in)?.checked_div(1000)?;
        let cost_out = tokens_out.checked_mul(price_out)?.checked_div(1000)?;
        cost_in.checked_add(cost_out)
    }
}

impl Default for Settings {
    /// Дефолты — дословно инициализаторы C# Settings.cs:9–42, плюс числа, которые C#
    /// хардкодит вне Settings (см. комментарии полей и отчёт 3.4).
    fn default() -> Self {
        Self {
            ai_root: r"D:\AI".to_string(),
            comfy_url: "http://127.0.0.1:8188".to_string(),
            ollama_url: "http://127.0.0.1:11434".to_string(),
            llm_model: "gemma4:12b".to_string(),
            llm_temperature: 0.4,
            llm_backend: "ollama".to_string(),
            llm_base_url: String::new(),
            models: Vec::new(),
            ffmpeg: r"C:\Program Files\ShareX\ffmpeg.exe".to_string(),
            comfy_start_timeout_sec: 600,
            rewrite_mode: "auto".to_string(),
            claude_model: "claude-fable-5-1".to_string(),
            claude_effort: "max".to_string(),
            claude_exe: String::new(),
            review_steps: false,
            default_count: 2,
            tts_prep: true,
            comfy_args: String::new(),
            auto_judge: true,
            auto_clean_days: 7,
            code_font: r"C:\Windows\Fonts\CascadiaMono.ttf".to_string(),
            stress_dict_file: "stress.json".to_string(),
            lesson_video_dir: r"D:\Projects\Local\PetProjects\Ponial\lesson-video".to_string(),
            blender_exe: r"D:\AI\Blender52\blender-5.2.2-windows-x64\blender.exe".to_string(),
            daemon_port: 8191,
            queue_bulk_limit: 500,
            project_name_max_len: 60,
            vram_mutex_gb: 14.4,
            health_vram_warn_frac: 0.45,
            health_temp_bad_c: 84,
            health_temp_warn_c: 78,
            health_ram_bad_gb: 4.0,
            health_ram_warn_gb: 8.0,
            health_disk_bad_gb: 15.0,
            health_disk_warn_gb: 40.0,
            health_stall_sec: 120,
            health_stall_video_sec: 300,
            health_stall_other_sec: 150,
            health_cache_sec: 3,
            // HTTP API (фаза 7.2): таймаут запроса = прецедент CONN_READ_TIMEOUT (studio-cli
            // main.rs:47); обработчик — с запасом (дисковая запись очереди, не движки);
            // лимиты — защита от переполнения (тело 1 MiB, заголовки 16 KiB / 100 строк).
            api_timeout_sec: 5,
            api_handler_timeout_sec: 30,
            api_max_body_bytes: 1_048_576,
            api_max_header_bytes: 16_384,
            api_max_header_count: 100,
            // MCP-tools харнеса (7.8): полный verify ~2 мин, 600 с — с запасом.
            harness_timeout_sec: 600,
            // Охрана вызовов (7.9): спрашивать по умолчанию; 20 одинаковых вызовов за
            // минуту — уже петля (человек столько не жмёт); ожидание ответа — 2 мин.
            tool_policy: "ask".to_string(),
            watchdog_repeat_limit: 20,
            watchdog_window_sec: 60,
            acp_permission_timeout_sec: 120,
            file_path: None,
            load_warning: None,
            unknown_keys: std::collections::BTreeMap::new(),
            // Чистый старт: привязки нет, пока load не найдёт файл (ROOT, 26.12.2026).
            bound: false,
            storage_pending: false,
        }
    }
}

impl Settings {
    // ── Производные пути (C# [JsonIgnore]-свойства Settings.cs:44–55; дословно Path.Combine) ──

    /// Реестр моделей и корней (`data\models.json`, см. [`crate::models`]).
    #[must_use]
    pub fn models_registry_path(&self) -> PathBuf {
        self.data_dir().join("models.json")
    }

    /// Данные студии: `<AiRoot>\data` (до 13.12.2026 — `app\`, где рядом жил
    /// C#-проект; после его снятия данные отделены от кода).
    #[must_use]
    pub fn data_dir(&self) -> PathBuf {
        Path::new(&self.ai_root).join("data")
    }

    /// C#: `Path.Combine(AiRoot, "ComfyUI")` (Settings.cs:45).
    #[must_use]
    pub fn comfy_dir(&self) -> PathBuf {
        Path::new(&self.ai_root).join("ComfyUI")
    }

    /// C#: `Path.Combine(ComfyDir, "ComfyUI")` (Settings.cs:46).
    #[must_use]
    pub fn comfy_root(&self) -> PathBuf {
        self.comfy_dir().join("ComfyUI")
    }

    /// C#: `Path.Combine(ComfyDir, "python_embeded", "python.exe")` (Settings.cs:47).
    #[must_use]
    pub fn comfy_python(&self) -> PathBuf {
        self.comfy_dir().join("python_embeded").join("python.exe")
    }

    /// C#: `Path.Combine(AiRoot, "tts-venv", "Scripts", "python.exe")` (Settings.cs:48).
    #[must_use]
    pub fn tts_python(&self) -> PathBuf {
        Path::new(&self.ai_root)
            .join("tts-venv")
            .join("Scripts")
            .join("python.exe")
    }

    /// C#: `Path.Combine(AiRoot, "output")` (Settings.cs:49) — общая папка результатов
    /// (`D:\AI\output\<Kind>\<тема>\`, AGENTS.md:27).
    #[must_use]
    pub fn output_root(&self) -> PathBuf {
        Path::new(&self.ai_root).join("output")
    }

    /// C#: `Path.Combine(AppDir, "logs")` (Settings.cs:50).
    #[must_use]
    pub fn log_dir(&self) -> PathBuf {
        self.data_dir().join("logs")
    }

    /// C#: `Path.Combine(AppDir, "runs")` (Settings.cs:51).
    #[must_use]
    pub fn runs_dir(&self) -> PathBuf {
        self.data_dir().join("runs")
    }

    /// Очередь окна на диске — переживает перезапуск и перезагрузку
    /// (C#: `Path.Combine(AppDir, "queue", "queue.json")`, Settings.cs:52–53).
    #[must_use]
    pub fn queue_file(&self) -> PathBuf {
        self.data_dir().join("queue").join("queue.json")
    }

    /// Папка, которую `ComfyUI` показывает в боковой панели Workflows
    /// (C#: `Path.Combine(ComfyRoot, "user", "default", "workflows", "AI Studio")`,
    /// Settings.cs:54–55).
    #[must_use]
    pub fn comfy_workflows_dir(&self) -> PathBuf {
        self.comfy_root()
            .join("user")
            .join("default")
            .join("workflows")
            .join("ais")
    }

    /// Путь к settings.json (C# `FilePath`, Settings.cs:66): ставит [`Settings::load`];
    /// у `Settings::default()` — `None`.
    #[must_use]
    pub fn file_path(&self) -> Option<&Path> {
        self.file_path.as_deref()
    }

    /// Почему настройки взяты по умолчанию, а не с диска (C# `LoadWarning`, Settings.cs:85):
    /// `None` — настройки с диска (или файла нет, и он будет создан). CLI печатает
    /// владельцу.
    #[must_use]
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// Есть явный корень хранилища. Доступность проверяет `storage_status`.
    #[must_use]
    pub const fn is_bound(&self) -> bool {
        self.bound
    }

    /// Акт привязки (ROOT R2.1, 26.12.2026): владелец выбрал корень хранилища.
    ///
    /// Что привязка делает — и только это:
    /// 1. валидирует корень: абсолютный путь; существует (каталог) либо создаваем
    ///    (создание несуществующего корня — часть акта: папка уже выбрана владельцем);
    ///    существующий корень пробуется на запись (одноразовый файл уникального имени,
    ///    сразу удаляется) — read-only/недоступный → явная ошибка, без частичных записей;
    /// 2. ставит `ai_root` и `bound = true` (в памяти);
    /// 3. явный [`Settings::save`] — пишет settings.json: привязка разрешена
    ///    непривязанному профилю, ибо это и есть акт создания профиля.
    ///
    /// Что привязка НАМЕРЕННО НЕ делает (отдельные явные шаги, раунды 2.2–2.4 ROOT):
    /// - не создаёт каталоги logs/runs/queue — [`Settings::ensure_dirs`] (гейт привязки);
    /// - не создаёт подпапки [`AIS_LAYOUT_DIRS`] — [`suggest_layout`] лишь предложение,
    ///   создание — после подтверждения владельца (раунд 2.3);
    /// - не трогает прочие файлы в корне (кроме одноразовой пробы записи).
    ///
    /// Всё-или-ничего в памяти: при любой ошибке состояние остаётся прежним
    /// (`ai_root`/`bound`); сбой [`Settings::save`] откатывает изменения в памяти.
    /// Исключения на диске (намеренные):
    /// - созданный корень при сбое save НЕ удаляется (выбор папки владельцем уже
    ///   состоялся; удаление рискованнее — гонка с владельцем/процессами, повторная
    ///   привязка к созданной папке корректна) — пустая папка выбранного пути остаётся;
    /// - исключение: протухший/битый `settings.json.lock` рядом с профилем — save под
    ///   замком (AIS-10) пишет журнал в `<root>\data\logs\filelock.log`, и под выбранным
    ///   корнем появляется `data\logs`. Нормальный путь (замка нет) — привязка пишет
    ///   только settings.json. Перенос журнала замка от `ai_root` — отдельное решение
    ///   владельца (зона AIS-10); запинено тестом
    ///   `bind_root_creates_lock_journal_under_root_on_stale_lock`.
    ///
    /// # Errors
    ///
    /// [`SettingsError::BindRoot`] — корень отклонён (не абсолютный / занят файлом /
    /// не создаётся / read-only); [`SettingsError::NoFilePath`] — настройки не загружены
    /// через [`Settings::load`]; [`SettingsError::Write`], [`SettingsError::Locked`],
    /// [`SettingsError::Serialize`] — settings.json записать не удалось (состояние
    /// откатано, привязка не совершена).
    pub fn bind_root(&mut self, root: &Path) -> Result<(), SettingsError> {
        let candidate = self.prepare_root(root)?;
        candidate.save()?;
        *self = candidate;
        Ok(())
    }

    /// Проверяет выбранный путь и при необходимости создаёт каталог.
    /// Возвращает кандидата без изменения текущего профиля и без записи настроек.
    ///
    /// # Errors
    /// Возвращает ошибку привязки при недоступности или отказе записи в каталог.
    pub fn prepare_root(&self, root: &Path) -> Result<Self, SettingsError> {
        let path = root.to_string_lossy().into_owned();
        let reject = |reason: String, hint: String| SettingsError::BindRoot {
            path: path.clone(),
            reason,
            hint,
        };
        if !root.is_absolute() {
            return Err(reject(
                "путь не абсолютный".to_owned(),
                "выбери папку хранилища полным путём".to_owned(),
            ));
        }
        match fs::metadata(root) {
            Ok(meta) if meta.is_dir() => {
                // Существующий корень: проба записи (ACL read-only, отвалившийся сетевой
                // диск). Атрибут «только чтение» Windows записи не блокирует — проверка
                // по атрибуту была бы ложной; проба — единственный надёжный способ.
                probe_writable(root).map_err(|reason| {
                    reject(
                        format!("папка read-only или недоступна: {reason}"),
                        "проверь права доступа к папке и доступность диска".to_owned(),
                    )
                })?;
            }
            Ok(_) => {
                return Err(reject(
                    "путь занят файлом".to_owned(),
                    "выбери папку, а не файл".to_owned(),
                ));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Несуществующий корень: создание — часть акта привязки (папка выбрана).
                fs::create_dir_all(root).map_err(|e| {
                    reject(
                        format!("не удалось создать папку: {e}"),
                        "проверь диск и права доступа либо выбери существующую папку".to_owned(),
                    )
                })?;
            }
            Err(e) => {
                return Err(reject(
                    format!("путь недоступен: {e}"),
                    "проверь путь и права доступа".to_owned(),
                ));
            }
        }
        let mut candidate = self.clone();
        candidate.ai_root = path;
        candidate.bound = true;
        candidate.storage_pending = false;
        Ok(candidate)
    }

    /// Состояние хранилища (ROOT R2.2, 26.12.2026): детект «привязан, но хранилище
    /// недоступно» — смена буквы диска, отвалившийся сетевой диск, удалённая папка.
    ///
    /// Детект — read-only stat корня ([`std::fs::metadata`]): НИКАКИХ записей.
    /// Write-пробы здесь нет: она создавала бы файл — это уже мутация, а не детект
    /// (read-only корень для UI-гейта — отдельный шаг раунда 2.3). Поведение
    /// [`Settings::load`] не меняется: load не падает и не пишет от состояния корня.
    ///
    /// Три состояния различимы: [`StorageStatus::Unbound`] (привязки нет — НЕ
    /// недоступность), [`StorageStatus::Available`] (корень — каталог),
    /// [`StorageStatus::Unavailable`] (что случилось + что сделать). Паник нет:
    /// любая ошибка ОС становится причиной `Unavailable`.
    #[must_use]
    pub fn storage_status(&self) -> StorageStatus {
        if !self.bound {
            return StorageStatus::Unbound;
        }
        let reconnect = "переподключи хранилище: выбери доступную папку \
                         и привяжи её заново (bind_root)";
        match fs::metadata(&self.ai_root) {
            Ok(meta) if meta.is_dir() => StorageStatus::Available,
            Ok(_) => StorageStatus::Unavailable {
                reason: format!("путь хранилища {} занят файлом, а не папкой", self.ai_root),
                hint: reconnect.to_owned(),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => StorageStatus::Unavailable {
                reason: format!(
                    "папка хранилища {} не найдена: диск сменил букву/отключился \
                     или папка удалена",
                    self.ai_root
                ),
                hint: reconnect.to_owned(),
            },
            Err(e) => StorageStatus::Unavailable {
                reason: format!("путь хранилища {} недоступен: {e}", self.ai_root),
                hint: reconnect.to_owned(),
            },
        }
    }

    /// Можно ли запускать службы для ранее выбранного каталога.
    #[must_use]
    pub fn storage_available(&self) -> bool {
        matches!(self.storage_status(), StorageStatus::Available)
    }

    /// Подсказка переподключения (ROOT R2.2): `Some` — только для
    /// [`StorageStatus::Unavailable`] («что сделать» для UI раунда 2.3); `None` —
    /// [`StorageStatus::Unbound`] (привязка — первый акт, не переподключение) и
    /// [`StorageStatus::Available`].
    #[must_use]
    pub fn reconnect_hint(&self) -> Option<String> {
        match self.storage_status() {
            StorageStatus::Unavailable { hint, .. } => Some(hint),
            StorageStatus::Unbound | StorageStatus::Available => None,
        }
    }

    /// Загрузить `settings.json` из `path` (C# `Settings.Load()`, Settings.cs:87–123).
    ///
    /// Путь вычисляет вызывающая сторона: C# — `AppContext.BaseDirectory\..\settings.json`
    /// (Settings.cs:89–91; `bin\ais.exe` → `app\settings.json`).
    ///
    /// Никогда не падает (паритет C#):
    /// 1. файла нет (или по пути каталог — `File.Exists` → false) → дефолты; отклонение ROOT
    ///    (26.12.2026): БЕЗ записи на диск — чистый старт, [`Settings::is_bound`] = false;
    /// 2. файл занят (ошибка ввода-вывода при чтении) → дефолты + [`Settings::load_warning`];
    /// 3. файл битый → откладывается рядом (`.corrupt-<timestamp>`, Settings.cs:106–107),
    ///    дефолты + предупреждение (Settings.cs:109–111 — дословно);
    /// 4. файл «null» → дефолты (C#: `Deserialize<Settings>(...) ?? new()`, Settings.cs:95);
    /// 5. затем — дописывание на диск, если файл устарел (Settings.cs:114–119: «в покое CLI
    ///    не пишет на диск вовсе»): текст файла != сериализация → [`Settings::save`],
    ///    ошибка записи игнорируется (C# проглатывает). Дописывание выполняется только для прочитанного
    ///    профиля. При восстановлении без явного корня сохраняется `StoragePending`.
    ///
    /// Отклонения от C# (для decisions.md): (1) создание каталогов logs/runs
    /// (Settings.cs:120–121) вынесено в [`Settings::ensure_dirs`] — studio-core не делает
    /// I/O кроме settings; (2) timestamp битого файла — UTC (std не даёт локальное время;
    /// C# — `DateTime.Now`); (3) BOM снимается явно (C# — `StreamReader` снимает его сам);
    /// (4) сбой сериализации (NaN в памяти) пропускает дописывание вместо падения C#.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        Self::load_profile(path, true)
    }

    /// Отложить запись дефолтов непривязанного профиля до подтверждения хранилища.
    #[must_use]
    pub fn load_for_binding(path: &Path) -> Self {
        Self::load_profile(path, false)
    }

    fn load_profile(path: &Path, backfill_unbound: bool) -> Self {
        let mut s = Self::default();
        // C# Settings.cs:95: File.Exists(file) — каталог файлом НЕ является (File.Exists → false).
        let file_present = is_file(path);
        let text = if file_present {
            // C# File.ReadAllText: невалидные байты → replacement-символ (исключения нет);
            // BOM снимается StreamReader'ом (detectEncodingFromByteOrderMarks).
            // C# Settings.cs:97–101: IOException/UnauthorizedAccessException — файл занят
            // (окно, антивирус, вторая команда): работаем по умолчанию + предупреждение.
            if let Ok(bytes) = fs::read(path) {
                let mut t = String::from_utf8_lossy(&bytes).into_owned();
                if let Some(rest) = t.strip_prefix('\u{FEFF}') {
                    t = rest.to_string();
                }
                Some(t)
            } else {
                s.load_warning = Some(BUSY_WARNING.to_string());
                None
            }
        } else {
            // Файла нет → C# new() без предупреждения.
            None
        };
        let readable = text.is_some();
        let mut explicit_root = false;
        if let Some(t) = text {
            // C# Settings.cs:95: Deserialize<Settings>(text, Json) ?? new() — «null» → дефолты.
            // Формат: json5 (комментарии + trailing commas — C# Settings.cs:62–63).
            if let Ok(maybe) = json5::from_str::<Option<Self>>(&t) {
                s = maybe.unwrap_or_default();
                // Lossless: неизвестные ключи исходного текста — в unknown_keys (мерж при save).
                if let Ok(serde_json::Value::Object(raw)) = json5::from_str::<serde_json::Value>(&t)
                {
                    explicit_root = raw
                        .get("AiRoot")
                        .and_then(serde_json::Value::as_str)
                        .is_some_and(|path| path == s.ai_root && Path::new(path).is_absolute());
                    let known: std::collections::HashSet<String> =
                        match serde_json::to_value(Self::default()) {
                            Ok(serde_json::Value::Object(m)) => {
                                m.keys().map(|k| k.to_lowercase()).collect()
                            }
                            _ => std::collections::HashSet::new(),
                        };
                    s.unknown_keys = raw
                        .into_iter()
                        .filter(|(k, _)| {
                            k != "StoragePending" && !known.contains(&k.to_lowercase())
                        })
                        .collect();
                }
            } else {
                // C# Settings.cs:103–112: JsonException — битый файл молча не затираем:
                // откладываем рядом, настройки — по умолчанию.
                let stamp = stamp_utc(SystemTime::now());
                let deferred = defer_corrupt(path, &stamp);
                s = Self::default();
                s.load_warning = Some(corrupt_warning(deferred.as_deref()));
            }
        }
        s.file_path = Some(path.to_path_buf());
        // Дописывание дефолтов не должно превращать их в выбор пользователя
        // даже при следующем запуске. Занятый файл не перезаписываем.
        s.storage_pending |= file_present && !explicit_root;
        s.bound = explicit_root && !s.storage_pending;
        if readable && (backfill_unbound || s.bound) {
            // C# Settings.cs:114–119: дописываем новые поля только когда файл реально устарел.
            // Ошибку сериализации (NaN/Infinity в памяти) и ошибки записи игнорируем — C#-овский
            // Save не роняет CLI; settings остаются валидными в памяти.
            if let Ok(text) = s.to_file_text() {
                let current = fs::read_to_string(path).ok();
                if current.as_deref() != Some(text.as_str()) {
                    let _ = s.save();
                }
            }
        }
        s
    }

    /// Валидация полей, редактируемых из окна настроек (задача 6.4b):
    /// `default_count` — в [`DEFAULT_COUNT_RANGE`]; `rewrite_mode` — один из
    /// [`REWRITE_MODES`] (Settings.cs:18–19 + дефолт `auto`). Остальные поля
    /// не проверяются: они приходят из файла как есть (паритет C#), а не из UI.
    ///
    /// # Errors
    ///
    /// [`SettingsError::Invalid`] — поле вне допустимого множества/диапазона.
    pub fn validate_editable(&self) -> Result<(), SettingsError> {
        if !(DEFAULT_COUNT_RANGE.0..=DEFAULT_COUNT_RANGE.1).contains(&self.default_count) {
            return Err(SettingsError::Invalid {
                field: "Вариантов по умолчанию".to_owned(),
                value: self.default_count.to_string(),
                hint: format!(
                    "введи целое число от {} до {}",
                    DEFAULT_COUNT_RANGE.0, DEFAULT_COUNT_RANGE.1
                ),
            });
        }
        if !REWRITE_MODES.contains(&self.rewrite_mode.as_str()) {
            return Err(SettingsError::Invalid {
                field: "Режим переписчика".to_owned(),
                value: self.rewrite_mode.clone(),
                hint: format!("допустимы: {}", REWRITE_MODES.join(", ")),
            });
        }
        Ok(())
    }
    /// Текст файла настроек: объект класса + неизвестные ключи из исходного файла
    /// (lossless; значение известного поля побеждает — как C# `ToFileText`).
    ///
    /// # Errors
    ///
    /// [`SettingsError::Serialize`] — настройки не сериализуются (NaN/Infinity в памяти).
    fn to_file_text(&self) -> Result<String, SettingsError> {
        let mut v =
            serde_json::to_value(self).map_err(|e| SettingsError::Serialize(e.to_string()))?;
        if let serde_json::Value::Object(map) = &mut v {
            for (k, val) in &self.unknown_keys {
                map.entry(k.clone()).or_insert_with(|| val.clone());
            }
        }
        serde_json::to_string_pretty(&v).map_err(|e| SettingsError::Serialize(e.to_string()))
    }

    /// Записать настройки на диск (C# `Settings.Save()`, Settings.cs:71–82).
    ///
    /// Под межпроцессным замком записи (AIS-10, plans/08 шаг 1): занятой замок →
    /// [`SettingsError::Locked`], запись не выполняется (правило `state-owner.md`).
    ///
    /// Атомарно: `.tmp` ЦЕЛИКОМ (имя уникально на процесс — Settings.cs:73–74: «окно и CLI не
    /// пишут в один .tmp одновременно») → основной → `.bak` → `.tmp` → основной. Отклонение
    /// от C# `File.Replace` (Settings.cs:78): в std его нет — два rename, та же схема, что в save studio-queue:
    /// между двумя rename'ами основной файл может отсутствовать; `load()` из `.bak` НЕ восстанавливает
    /// (паритет с C# Load — настройки не авто-восстанавливаются, нет файла → дефолты), прежнее
    /// состояние остаётся в `.bak` для ручного возврата; rename внутри одного тома на Windows —
    /// атомарная операция ФС.
    ///
    /// C# проглатывает IOException/UnauthorizedAccessException (запись повторится при
    /// следующем запуске — Settings.cs:68–70); здесь ошибка возвращается вызывающему, но
    /// внутри [`Settings::load`] результат перезаписи игнорируется — как в C#.
    ///
    /// # Errors
    ///
    /// [`SettingsError::NoFilePath`] — путь не задан (его ставит [`Settings::load`]);
    /// [`SettingsError::Serialize`] — настройки не сериализуются (NaN/Infinity в памяти);
    /// [`SettingsError::Write`] — ошибка диска/файла; временный файл при этом удаляется
    /// (C# Settings.cs:81); [`SettingsError::Locked`] — замок записи занят другим процессом
    /// (AIS-10): запись не выполнена.
    pub fn save(&self) -> Result<(), SettingsError> {
        let Some(file) = self.file_path.as_deref() else {
            return Err(SettingsError::NoFilePath);
        };
        let text = self.to_file_text()?;
        // AIS-10 (plans/08 шаг 1): межпроцессный замок записи — settings.json пишет один
        // процесс-владелец; повторный захват занятого замка — явная ошибка
        // [`SettingsError::Locked`] (правило `state-owner.md`: тихий no-op запрещён).
        // Замок держится до конца записи; журнал пересозданий протухших замков —
        // [`Settings::filelock_journal`].
        let _lock = crate::filelock::FileLock::acquire(file, &self.filelock_journal())?;
        // C# Settings.cs:74: FilePath + "." + Environment.ProcessId + ".tmp".
        let tmp = PathBuf::from(format!(
            "{}.{}.tmp",
            file.to_string_lossy(),
            std::process::id()
        ));
        let result = write_atomic(file, &tmp, &text);
        if result.is_err() {
            // C# Settings.cs:81: try { File.Delete(tmp); } catch { }
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    /// Журнал пересозданий протухших замков — `logs\filelock.log` студии (`data\logs`):
    /// логовая зона студии, а не корень данных (правило 11 `D:\AI\AGENTS.md`).
    fn filelock_journal(&self) -> PathBuf {
        if !self.storage_available()
            && let Some(file) = &self.file_path
        {
            return file.with_extension("filelock.log");
        }
        self.log_dir().join("filelock.log")
    }

    /// Создать каталоги `logs` и `runs` (C# Settings.cs:120–121 — внутри `Load`).
    ///
    /// Отклонение (для decisions.md): вынесено из [`Settings::load`] — studio-core не делает
    /// I/O кроме settings; вызывающая сторона (CLI) вызывает это при старте.
    /// ROOT (26.12.2026): непривязанный профиль (settings.json отсутствует) отказывает —
    /// до выбора папки хранилища каталоги не создаются (чистый старт без записей).
    ///
    /// # Errors
    ///
    /// [`SettingsError::Unbound`] — хранилище не привязано (файл настроек отсутствует).
    /// [`SettingsError::MkDir`] — каталог `logs`/`runs` создать не удалось.
    pub fn ensure_dirs(&self) -> Result<(), SettingsError> {
        if !self.bound {
            let path = self.file_path.as_ref().map_or_else(
                || "settings.json".to_owned(),
                |p| p.to_string_lossy().into_owned(),
            );
            return Err(SettingsError::Unbound { path });
        }
        // Только bind_root вправе создать отсутствующий корень.
        if let StorageStatus::Unavailable { reason, hint } = self.storage_status() {
            return Err(SettingsError::BindRoot {
                path: self.ai_root.clone(),
                reason,
                hint,
            });
        }
        for dir in [self.log_dir(), self.runs_dir()] {
            fs::create_dir_all(&dir).map_err(|e| SettingsError::MkDir {
                path: dir.to_string_lossy().into_owned(),
                reason: e.to_string(),
            })?;
        }
        Ok(())
    }
}

/// Файл ли по пути (C# `File.Exists`: каталог → false).
fn is_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.is_file())
}

/// Проба записи существующего корня (ROOT R2.1, [`Settings::bind_root`]): файл
/// уникального имени (PID + наносекунды эпохи — `create_new` чужой файл НЕ перезаписывает;
/// коллизия имени практически невозможна, а fail-closed при ней безопаснее пропущенного
/// read-only), сразу удаляется (best-effort — тот же образец, что Drop
/// [`crate::filelock::FileLock`]). Атрибут «только чтение» Windows записи в папку не
/// мешает, поэтому проверка по атрибуту была бы ложной: проба — единственный надёжный
/// способ (отказ ACL, отвалившийся сетевой диск, read-only монтирование).
fn probe_writable(root: &Path) -> Result<(), String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let probe = root.join(format!(
        ".ais-bind-probe-{}-{nanos}.tmp",
        std::process::id()
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Битый файл откладывается рядом: `file` + `.corrupt-<stamp>` (C# Settings.cs:106).
/// Если место занято — C# `File.Move` бросает, catch → `bad = ""` → «не отложился».
fn corrupt_path(file: &Path, stamp: &str) -> PathBuf {
    PathBuf::from(format!("{}.corrupt-{stamp}", file.to_string_lossy()))
}

/// Отложить битый файл (C# Settings.cs:106–107): успех → Some(новый путь), иначе None.
fn defer_corrupt(file: &Path, stamp: &str) -> Option<PathBuf> {
    let bad = corrupt_path(file, stamp);
    if bad.exists() {
        return None;
    }
    match fs::rename(file, &bad) {
        Ok(()) => Some(bad),
        Err(_) => None,
    }
}

/// C# Settings.cs:109–111 — сообщение владельцу: отложили битый файл или нет.
fn corrupt_warning(deferred: Option<&Path>) -> String {
    match deferred.and_then(Path::file_name) {
        Some(name) => format!(
            "settings.json битый — отложен в {}, работаю с настройками по умолчанию",
            name.to_string_lossy()
        ),
        None => CORRUPT_NOT_DEFERRED_WARNING.to_string(),
    }
}

/// Атомарная запись (отклонение от C# `File.Replace` — см. [`Settings::save`]):
/// `.tmp` ЦЕЛИКОМ → основной → `.bak` → `.tmp` → основной.
fn write_atomic(file: &Path, tmp: &Path, text: &str) -> Result<(), SettingsError> {
    // 1. Временный файл пишем ЦЕЛИКОМ (C# Settings.cs:77: File.WriteAllText(tmp, ...)).
    fs::write(tmp, text).map_err(|e| write_error(file, &e))?;
    // 2. основной → .bak (C# Settings.cs:78: File.Replace(tmp, file, file + ".bak");
    //    File.Exists-гейт — каталог на месте файла Replace не проходит).
    if is_file(file) {
        let bak = PathBuf::from(format!("{}.bak", file.to_string_lossy()));
        fs::rename(file, &bak).map_err(|e| write_error(file, &e))?;
    }
    // 3. .tmp → основной (C# Settings.cs:78–79: Replace / Move).
    fs::rename(tmp, file).map_err(|e| write_error(file, &e))?;
    Ok(())
}

fn write_error(file: &Path, e: &std::io::Error) -> SettingsError {
    SettingsError::Write {
        path: file.to_string_lossy().into_owned(),
        reason: e.to_string(),
    }
}

/// Timestamp для имени битого файла: `yyyyMMdd-HHmmss` (C# Settings.cs:106 —
/// `DateTime.Now.ToString("yyyyMMdd-HHmmss")`). Отклонение: UTC — в std нет локального времени.
fn stamp_utc(now: SystemTime) -> String {
    let secs = i64::try_from(now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs())
        .unwrap_or(i64::MAX);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let (hour, minute, second) = (tod / 3600, (tod % 3600) / 60, tod % 60);
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// Дни от эпохи (1970-01-01) — civil-алгоритм Хиннанта (без зависимостей; std не даёт
/// календарную арифметику дат). В либе не используется — обратная проверка [`civil_from_days`]
/// в тестах roundtrip.
#[cfg(test)]
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12; // март = 0
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Обратный ход `days_from_civil`: (год, месяц, день).
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    const LEGACY_ROOT: &str = r"D:\AI";
    use super::*;
    use std::time::Duration;

    /// Снимок реального `D:\AI\data\settings.json` (06.12.2026): `PascalCase`; значения —
    /// дефолты C#, кроме `StressDictFile` (parity-map:155).
    const REAL: &str = include_str!("../tests/data/settings.json");

    /// Временный каталог (идиома 3.2/3.3: реальный ФС в тестах; src/ — чистая логика).
    fn dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("studio-core-settings-{}-{tag}", std::process::id()));
        // Остатки прошлого упавшего прогона не должны влиять на тест.
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("временный каталог создаётся");
        d
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).expect("файл читается")
    }

    fn parse(text: &str) -> Settings {
        json5::from_str(text).expect("валидный settings.json")
    }

    #[test]
    fn backend_of_maps_known_providers_and_tolerates_unknown() {
        assert_eq!(backend_of("ollama"), Some("ollama"));
        assert_eq!(backend_of(" Ollama "), Some("ollama"));
        assert_eq!(backend_of("llama-server"), Some("openai"));
        assert_eq!(backend_of("openai-compatible"), Some("openai"));
        assert_eq!(backend_of("vllm"), Some("openai"));
        assert_eq!(backend_of("claude"), None, "claude - не бэкенд LlmClient");
        assert_eq!(backend_of(""), None);
        assert_eq!(backend_of("нечто"), None);
    }

    #[test]
    fn model_cost_is_integer_micro_units() {
        let entry = ModelEntry {
            price_in_micro_per_1k: Some(1_500_000),
            price_out_micro_per_1k: Some(3_000_000),
            ..ModelEntry::default()
        };
        assert_eq!(
            entry.cost_micro_usd(1000, 1000),
            Some(1_500_000 + 3_000_000)
        );
        assert_eq!(
            entry.cost_micro_usd(500, 0),
            Some(750_000),
            "половина от цены за 1k"
        );
        assert_eq!(entry.cost_micro_usd(0, 0), Some(0));
        let no_price = ModelEntry::default();
        assert_eq!(
            no_price.cost_micro_usd(1000, 1000),
            None,
            "нет цены - не выдумываем"
        );
    }

    #[test]
    fn models_registry_picks_by_role_and_tolerates_unknown_provider() {
        let s = parse(
            r#"{ AiRoot: "D:/AI", Models: [
                { Id: "fast", Provider: "ollama", Roles: ["rewrite"], Tags: ["fast"] },
                { Id: "smart", Provider: "llama-server", Ctx: 131072, Roles: ["interview", "rewrite"] }
            ] }"#,
        );
        assert_eq!(
            s.model_for_role("interview").map(|m| m.id.as_str()),
            Some("smart")
        );
        assert_eq!(
            s.model_for_role("rewrite").map(|m| m.id.as_str()),
            Some("fast"),
            "первая подходящая запись выигрывает"
        );
        assert_eq!(s.model_for_role("judge"), None);
        // Пустой реестр (по умолчанию) - роль не найдена, работают прежние поля.
        assert!(Settings::default().model_for_role("rewrite").is_none());
        assert_eq!(Settings::default().llm_model, "gemma4:12b");
    }

    #[test]
    fn defaults_match_csharp_settings_cs() {
        // Инициализаторы C# Settings.cs:9–42 — дословно (каждое поле).
        let s = Settings::default();
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert_eq!(s.comfy_url, "http://127.0.0.1:8188");
        assert_eq!(s.ollama_url, "http://127.0.0.1:11434");
        assert_eq!(s.llm_model, "gemma4:12b");
        assert!((s.llm_temperature - 0.4).abs() < f64::EPSILON);
        assert_eq!(s.llm_backend, "ollama", "переписчик по умолчанию — Ollama");
        assert_eq!(s.llm_base_url, "", "openai-пусто → http://127.0.0.1:8091");
        assert_eq!(s.ffmpeg, r"C:\Program Files\ShareX\ffmpeg.exe");
        assert_eq!(s.comfy_start_timeout_sec, 600);
        assert_eq!(s.rewrite_mode, "auto");
        assert_eq!(s.claude_model, "claude-fable-5-1");
        assert_eq!(s.claude_effort, "max");
        assert_eq!(s.claude_exe, "");
        assert!(!s.review_steps);
        assert_eq!(s.default_count, 2);
        assert!(s.tts_prep);
        assert_eq!(s.comfy_args, "");
        assert!(s.auto_judge);
        assert_eq!(s.auto_clean_days, 7);
        assert_eq!(s.code_font, r"C:\Windows\Fonts\CascadiaMono.ttf");
        assert_eq!(s.stress_dict_file, "stress.json");
        assert_eq!(
            s.lesson_video_dir,
            r"D:\Projects\Local\PetProjects\Ponial\lesson-video"
        );
        assert_eq!(
            s.blender_exe,
            r"D:\AI\Blender52\blender-5.2.2-windows-x64\blender.exe"
        );
        // Числа вне C# Settings (отклонения для decisions.md):
        assert_eq!(s.daemon_port, 8191, "решение 2026-12-05; studio-cli");
        assert_eq!(s.queue_bulk_limit, 500, "QueueOps.cs:19");
        assert_eq!(s.project_name_max_len, 60, "Projects.cs:124");
        assert!(
            (s.vram_mutex_gb - 14.4).abs() < f64::EPSILON,
            "AGENTS.md:25"
        );
        assert!(
            (s.health_vram_warn_frac - 0.45).abs() < f64::EPSILON,
            "Health.cs:38"
        );
        assert_eq!(s.health_temp_bad_c, 84, "Health.cs:46");
        assert_eq!(s.health_temp_warn_c, 78, "Health.cs:46");
        assert!(
            (s.health_ram_bad_gb - 4.0).abs() < f64::EPSILON,
            "Health.cs:56"
        );
        assert!(
            (s.health_ram_warn_gb - 8.0).abs() < f64::EPSILON,
            "Health.cs:56"
        );
        assert!(
            (s.health_disk_bad_gb - 15.0).abs() < f64::EPSILON,
            "Health.cs:66"
        );
        assert!(
            (s.health_disk_warn_gb - 40.0).abs() < f64::EPSILON,
            "Health.cs:66"
        );
        assert_eq!(s.health_stall_sec, 120, "Health.cs:119");
        assert_eq!(s.health_stall_video_sec, 300, "Health.cs:119");
        assert_eq!(s.health_stall_other_sec, 150, "Health.cs:119");
        assert_eq!(s.health_cache_sec, 3, "Health.cs:21");
        // HTTP API (фаза 7.2, D-P7-8): в C# этих чисел нет — дефолты Rust.
        assert_eq!(
            s.api_timeout_sec, 5,
            "прецедент CONN_READ_TIMEOUT (studio-cli main.rs:47)"
        );
        assert_eq!(s.api_handler_timeout_sec, 30);
        assert_eq!(s.api_max_body_bytes, 1_048_576);
        assert_eq!(s.api_max_header_bytes, 16_384);
        assert_eq!(s.api_max_header_count, 100);
        assert_eq!(s.harness_timeout_sec, 600, "MCP-tools харнеса (7.8)");
        // Охрана вызовов (7.9): дефолты Rust-расширения.
        assert_eq!(s.tool_policy, "ask", "политика по умолчанию — спрашивать");
        assert_eq!(s.watchdog_repeat_limit, 20);
        assert_eq!(s.watchdog_window_sec, 60);
        assert_eq!(s.acp_permission_timeout_sec, 120);
        // Рантайм-поля: до load пусты.
        assert!(s.file_path().is_none());
        assert!(s.load_warning().is_none());
    }

    #[test]
    fn derived_paths_verbatim_from_ai_root() {
        // Settings.cs:44–55 ([JsonIgnore]-свойства) — дословно Path.Combine.
        let s = Settings::default();
        let legacy = Path::new(LEGACY_ROOT);
        assert_eq!(s.data_dir(), legacy.join(r"data"));
        assert_eq!(s.comfy_dir(), legacy.join(r"ComfyUI"));
        assert_eq!(s.comfy_root(), legacy.join(r"ComfyUI\ComfyUI"));
        assert_eq!(
            s.comfy_python(),
            legacy.join(r"ComfyUI\python_embeded\python.exe")
        );
        assert_eq!(s.tts_python(), legacy.join(r"tts-venv\Scripts\python.exe"));
        assert_eq!(s.output_root(), legacy.join(r"output"));
        assert_eq!(s.log_dir(), legacy.join(r"data\logs"));
        assert_eq!(s.runs_dir(), legacy.join(r"data\runs"));
        assert_eq!(s.queue_file(), legacy.join(r"data\queue\queue.json"));
        assert_eq!(
            s.comfy_workflows_dir(),
            legacy.join(r"ComfyUI\ComfyUI\user\default\workflows\ais")
        );
    }

    #[test]
    fn derived_paths_follow_custom_ai_root() {
        // Производные — от AiRoot (C# Path.Combine(AiRoot, ...)): студию перенесли в другую папку.
        let root = dir("custom-root");
        let s = Settings {
            ai_root: root.to_string_lossy().into_owned(),
            ..Settings::default()
        };
        assert_eq!(s.data_dir(), root.join("data"));
        assert_eq!(s.comfy_root(), root.join("ComfyUI").join("ComfyUI"));
        assert_eq!(s.output_root(), root.join("output"));
        assert_eq!(
            s.queue_file(),
            root.join("data").join("queue").join("queue.json")
        );
        assert_eq!(
            s.comfy_workflows_dir(),
            root.join("ComfyUI")
                .join("ComfyUI")
                .join("user")
                .join("default")
                .join("workflows")
                .join("ais")
        );
    }

    #[test]
    fn loads_real_settings_json() {
        // Реальный app\settings.json (parity-map:155): PascalCase, значения владельца.
        let s = parse(REAL);
        assert_eq!(
            s.llm_backend, "ollama",
            "в реальном файле ключа нет → дефолт"
        );
        assert_eq!(s.llm_base_url, "", "в реальном файле ключа нет → дефолт");
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert_eq!(s.comfy_url, "http://127.0.0.1:8188");
        assert_eq!(s.ollama_url, "http://127.0.0.1:11434");
        assert_eq!(s.llm_model, "gemma4:12b");
        assert!((s.llm_temperature - 0.4).abs() < f64::EPSILON);
        assert_eq!(s.ffmpeg, r"C:\Program Files\ShareX\ffmpeg.exe");
        assert_eq!(s.comfy_start_timeout_sec, 600);
        assert_eq!(s.rewrite_mode, "auto");
        assert_eq!(s.claude_model, "claude-fable-5-1");
        assert_eq!(s.claude_effort, "max");
        assert_eq!(s.claude_exe, "");
        assert!(!s.review_steps);
        assert_eq!(s.default_count, 2);
        assert!(s.tts_prep);
        assert_eq!(s.comfy_args, "");
        assert!(s.auto_judge);
        assert_eq!(s.auto_clean_days, 7);
        assert_eq!(s.code_font, r"C:\Windows\Fonts\CascadiaMono.ttf");
        assert_eq!(
            s.stress_dict_file, "stress_project.json",
            "parity-map:155 — значение владельца, не дефолт C#"
        );
        assert_eq!(
            s.lesson_video_dir,
            r"D:\Projects\Local\PetProjects\Ponial\lesson-video"
        );
        assert_eq!(
            s.blender_exe,
            r"D:\AI\Blender52\blender-5.2.2-windows-x64\blender.exe"
        );
        // Доп. конфиг-числа в реальном C#-файле отсутствуют → дефолты Rust.
        assert_eq!(s.daemon_port, 8191);
        assert_eq!(s.queue_bulk_limit, 500);
        assert!((s.vram_mutex_gb - 14.4).abs() < f64::EPSILON);
    }

    #[test]
    fn partial_file_merges_with_defaults() {
        // Отсутствующие поля → дефолты C# (контейнерный #[serde(default)]).
        let s = parse(r#"{"AiRoot": "D:\\AI2"}"#);
        assert_eq!(s.ai_root, r"D:\AI2");
        assert_eq!(s.comfy_start_timeout_sec, 600);
        assert!(s.tts_prep);
        assert_eq!(s.default_count, 2);
        assert_eq!(s.daemon_port, 8191);
    }

    #[test]
    fn comments_and_trailing_commas_ok() {
        // C# Settings.cs:62–63: ReadCommentHandling.Skip + AllowTrailingCommas.
        let text = r#"
        {
          // режим переписывания
          "AiRoot": "D:\\AI",
          "AutoJudge": true, // в строке
        }
        "#;
        let s = parse(text);
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert!(s.auto_judge);
    }

    #[test]
    fn numbers_come_only_from_config() {
        // AGENTS.md:30: числа (порт, таймауты, пороги) — только в конфиге.
        // Каждое число в файле перекрывает дефолт; не перечисленные — дефолты.
        let d = dir("numbers-config");
        let file = d.join("settings.json");
        fs::write(
            &file,
            r#"{
                "ComfyStartTimeoutSec": 42,
                "DefaultCount": 5,
                "AutoCleanDays": 1,
                "DaemonPort": 1234,
                "QueueBulkLimit": 7,
                "ProjectNameMaxLen": 63,
                "VramMutexGb": 9.5,
                "HealthTempBadC": 90,
                "HealthStallVideoSec": 250,
                "LlmBackend": "openai",
                "LlmBaseUrl": "http://127.0.0.1:8091"
            }"#,
        )
        .expect("запись конфига");
        let s = Settings::load(&file);
        assert_eq!(s.comfy_start_timeout_sec, 42);
        assert_eq!(s.default_count, 5);
        assert_eq!(s.auto_clean_days, 1);
        assert_eq!(s.daemon_port, 1234);
        assert_eq!(s.queue_bulk_limit, 7);
        assert_eq!(s.project_name_max_len, 63);
        assert!((s.vram_mutex_gb - 9.5).abs() < f64::EPSILON);
        assert_eq!(s.health_temp_bad_c, 90);
        assert_eq!(s.health_stall_video_sec, 250);
        assert_eq!(s.llm_backend, "openai", "ключ LlmBackend (PascalCase)");
        assert_eq!(s.llm_base_url, "http://127.0.0.1:8091", "ключ LlmBaseUrl");
        // Не перечислены — дефолты (не хардкод в коде):
        assert_eq!(s.health_stall_sec, 120);
        assert_eq!(s.health_stall_other_sec, 150);
        assert_eq!(s.health_cache_sec, 3);
        assert!((s.llm_temperature - 0.4).abs() < f64::EPSILON);
        assert_eq!(
            s.auto_clean_days, 1,
            "прочитано из конфига, а не из дефолта 7"
        );
    }

    #[test]
    fn http_api_numbers_come_from_config() {
        // Фаза 7.2 (D-P7-8): HTTP-ключи — поля структуры Settings; см. known-bugs:44–49 —
        // неизвестные ключи `load` стирает, поэтому только через структуру. Здесь —
        // чтение ключей из settings.json + сохранение после перезаписи (load→save→load).
        let d = dir("http-numbers");
        let file = d.join("settings.json");
        fs::write(
            &file,
            r#"{
                "ApiTimeoutSec": 2,
                "ApiHandlerTimeoutSec": 7,
                "ApiMaxBodyBytes": 4096,
                "ApiMaxHeaderBytes": 8192,
                "ApiMaxHeaderCount": 16
            }"#,
        )
        .expect("запись конфига");
        let s = Settings::load(&file);
        assert_eq!(s.api_timeout_sec, 2);
        assert_eq!(s.api_handler_timeout_sec, 7);
        assert_eq!(s.api_max_body_bytes, 4096);
        assert_eq!(s.api_max_header_bytes, 8192);
        assert_eq!(s.api_max_header_count, 16);
        // Поля структуры переживают перезапись файла (известные ключи сохраняются):
        // явная повторная запись + второй load — значения на месте.
        s.save().expect("save");
        let s2 = Settings::load(&file);
        assert_eq!(s2.api_timeout_sec, 2);
        assert_eq!(s2.api_handler_timeout_sec, 7);
        assert_eq!(s2.api_max_body_bytes, 4096);
        assert_eq!(s2.api_max_header_bytes, 8192);
        assert_eq!(s2.api_max_header_count, 16);
        // Файл без HTTP-ключей (старый settings.json) → дефолты, load не падает:
        let old = d.join("old.json");
        fs::write(&old, r#"{"AiRoot": "D:\\AI"}"#).expect("запись");
        let s3 = Settings::load(&old);
        assert_eq!(s3.api_timeout_sec, 5, "дефолт при отсутствии ключа");
        assert_eq!(s3.api_max_body_bytes, 1_048_576);
    }

    #[test]
    fn unknown_fields_ignored_and_keys_are_pascal_case() {
        // Неизвестные поля игнорируются (как System.Text.Json по умолчанию).
        // Отклонение: C# PropertyNameCaseInsensitive — serde регистрочувствителен:
        // «airoot» не распознаётся (как неизвестное поле). Тест пинит отклонение.
        let s = parse(r#"{"airoot": "wrong", "AiRoot": "D:\\AI", "Future": 1}"#);
        assert_eq!(
            s.ai_root, LEGACY_ROOT,
            "PascalCase-ключ сработал; нижний регистр — нет"
        );
    }

    #[test]
    fn missing_file_gives_defaults_and_nothing_is_written() {
        // C#: файла нет → new(); затем дописывание (Settings.cs:114–119) создаёт файл.
        // Отклонение ROOT (26.12.2026, docs/decisions.md): чистый старт — до выбора папки
        // никаких записей: settings.json не создаётся, соседних .lock/.bak нет, is_bound=false.
        let d = dir("missing-file");
        let file = d.join("settings.json");
        let s = Settings::load(&file);
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert!(
            s.load_warning().is_none(),
            "отсутствие привязки — не поломка"
        );
        assert_eq!(s.file_path(), Some(file.as_path()));
        assert!(!s.is_bound(), "файла нет — привязки нет");
        assert!(!file.exists(), "чистый старт не создаёт settings.json");
        let entries: Vec<String> = fs::read_dir(&d)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            entries.is_empty(),
            "ни .lock, ни .bak, ни .tmp: {entries:?}"
        );
        // Явная запись — это и есть привязка: save создаёт файл, второй load читает профиль.
        let binder = s.clone();
        binder.save().expect("явная привязка: save");
        assert!(file.exists());
        assert!(
            !read(&file).contains("\"Bound\""),
            "bound — рантайм-поле, в файл не сериализуется (serde skip)"
        );
        let s2 = Settings::load(&file);
        assert!(s2.is_bound(), "save поставил файл — load привязал профиль");
        assert_eq!(s2.ai_root, s.ai_root);
        assert!(s2.load_warning().is_none());
    }

    #[test]
    fn unknown_keys_survive_load_save_roundtrip() {
        // Lossless (паритет C# _unknown): чужие ключи (Proc* и пользовательские) переживают
        // Load→Save; известное поле, изменённое в памяти, побеждает при записи.
        let d = dir("unknown-roundtrip");
        let file = d.join("settings.json");
        fs::write(
            &file,
            r#"{"WatchdogStallSec": 42, "CustomFutureKey": 7, "DefaultCount": 2}"#,
        )
        .expect("запись");
        let mut s = Settings::load(&file);
        assert_eq!(s.default_count, 2, "известное поле прочитано");
        s.default_count = 5;
        s.save().expect("save");
        let on_disk = read(&file);
        assert!(
            on_disk.contains("\"WatchdogStallSec\": 42"),
            "Proc*-ключ цел: {on_disk}"
        );
        assert!(
            on_disk.contains("\"CustomFutureKey\": 7"),
            "пользовательский ключ цел: {on_disk}"
        );
        assert!(
            on_disk.contains("\"DefaultCount\": 5"),
            "изменённое значение класса побеждает: {on_disk}"
        );
        // Второй круг: ключи стабильны.
        let s2 = Settings::load(&file);
        assert_eq!(s2.default_count, 5);
        s2.save().expect("save 2");
        let on_disk2 = read(&file);
        assert!(
            on_disk2.contains("\"WatchdogStallSec\": 42"),
            "круг 2: {on_disk2}"
        );
    }

    #[test]
    fn null_file_gives_defaults_and_is_rewritten() {
        // C# Settings.cs:95: Deserialize<Settings>(...) ?? new() — «null» → дефолты;
        // затем дописывание: файл становится дефолтным объектом.
        let d = dir("null-file");
        let file = d.join("settings.json");
        fs::write(&file, "null").expect("запись");
        let s = Settings::load(&file);
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert!(s.load_warning().is_none());
        assert!(
            read(&file).contains("\"AiRoot\""),
            "файл дописан дефолтами (C#: current != text → Save)"
        );
    }

    #[test]
    fn corrupt_file_deferred_and_recreated() {
        // C# Settings.cs:103–112: битый → отложить рядом (.corrupt-<ts>), дефолты,
        // предупреждение; затем дописывание пересоздаёт файл.
        let d = dir("corrupt");
        let file = d.join("settings.json");
        fs::write(&file, "{ this is not json ]").expect("запись");
        let s = Settings::load(&file);
        assert_eq!(s.ai_root, LEGACY_ROOT, "дефолты");
        let w = s.load_warning().expect("предупреждение");
        assert!(
            w.starts_with("settings.json битый — отложен в "),
            "получено: {w}"
        );
        assert!(
            w.ends_with(", работаю с настройками по умолчанию"),
            "получено: {w}"
        );
        // Битый файл отложен рядом с исходным именем:
        let corrupts: Vec<String> = fs::read_dir(&d)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("settings.json.corrupt-"))
            .collect();
        assert_eq!(corrupts.len(), 1, "ровно один .corrupt-файл: {corrupts:?}");
        assert_eq!(
            read(&d.join(&corrupts[0])),
            "{ this is not json ]",
            "содержимое сохранено"
        );
        // settings.json пересоздан дефолтами — второй load чистый:
        let s2 = Settings::load(&file);
        assert_eq!(s2.ai_root, LEGACY_ROOT);
        assert!(
            s2.load_warning().is_none(),
            "второй load — без предупреждения"
        );
    }

    #[test]
    fn defer_corrupt_collision_leaves_file() {
        // C# File.Move на занятое место бросает → catch → «не отложился» (bad = "").
        let d = dir("defer-collision");
        let file = d.join("settings.json");
        fs::write(&file, "битый").expect("запись");
        let bad = corrupt_path(&file, "20261206-101500");
        fs::write(&bad, "existing").expect("existing .corrupt");
        assert!(defer_corrupt(&file, "20261206-101500").is_none());
        assert_eq!(read(&file), "битый", "исходный файл не тронут");
        assert_eq!(read(&bad), "existing");
    }

    #[test]
    fn corrupt_warning_texts_verbatim() {
        // C# Settings.cs:109–111 — дословно (CLI печатает владельцу).
        let d = dir("warning-text");
        let file = d.join("settings.json");
        let bad = corrupt_path(&file, "20261206-101500");
        assert_eq!(
            corrupt_warning(Some(&bad)),
            "settings.json битый — отложен в settings.json.corrupt-20261206-101500, \
             работаю с настройками по умолчанию"
        );
        assert_eq!(
            corrupt_warning(None),
            "settings.json битый и не отложился — работаю с настройками по умолчанию"
        );
    }

    #[test]
    fn busy_warning_verbatim() {
        // C# Settings.cs:101 — дословно (одной строкой, без переносов).
        assert_eq!(
            BUSY_WARNING,
            "settings.json занят — работаю с настройками по умолчанию; запись повторится, когда файл освободится"
        );
    }

    #[test]
    fn directory_at_path_is_not_a_file() {
        // C# File.Exists(каталог) → false → дефолты БЕЗ предупреждения (Settings.cs:95);
        // запись (Save) на каталог не удаётся и молча пропускается (catch IOException).
        let d = dir("dir-at-path");
        let file = d.join("settings.json");
        fs::create_dir(&file).expect("каталог");
        let s = Settings::load(&file);
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert!(
            s.load_warning().is_none(),
            "каталог — не «битый» и не «занятый» файл"
        );
        assert!(file.is_dir(), "каталог на месте не тронут");
        assert!(
            !d.join("settings.json.bak").exists(),
            "Replace-ветка не выполнялась (File.Exists → false)"
        );
    }

    #[test]
    fn bom_is_stripped() {
        // C# File.ReadAllText снимает BOM; serde — нет, поэтому load снимает U+FEFF сам.
        let d = dir("bom");
        let file = d.join("settings.json");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(br#"{"AiRoot": "D:\\AI"}"#);
        fs::write(&file, bytes).expect("запись");
        let s = Settings::load(&file);
        assert_eq!(s.ai_root, LEGACY_ROOT);
        assert!(s.load_warning().is_none(), "BOM — не битый файл");
    }

    #[test]
    fn save_is_atomic_with_bak() {
        // C# Settings.cs:71–82: .tmp → замена с .bak; .tmp не остаётся.
        let d = dir("save-atomic");
        let file = d.join("settings.json");
        let mut s = Settings::load(&file); // ROOT: чистый старт — файл НЕ создаётся (привязки нет)
        assert!(!file.exists());
        s.save().expect("save 1 — явная запись создаёт файл");
        assert!(file.exists());
        s.auto_clean_days = 8;
        s.save().expect("save 2");
        let bak = d.join("settings.json.bak");
        assert!(bak.exists(), ".bak создан при второй записи");
        assert_eq!(
            parse(&read(&bak)).auto_clean_days,
            7,
            ".bak — предыдущее состояние"
        );
        assert_eq!(parse(&read(&file)).auto_clean_days, 8, "основной — новый");
        let tmps: Vec<String> = fs::read_dir(&d)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| {
                Path::new(n)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("tmp"))
            })
            .collect();
        assert!(tmps.is_empty(), ".tmp не остаётся: {tmps:?}");
    }

    #[test]
    fn save_without_path_errors() {
        // Отклонение от C#: Save с FilePath="" писал бы «.<pid>.tmp» в CWD и падал;
        // Rust возвращает ошибка и не трогает диск.
        let err = Settings::default().save().expect_err("нет пути — ошибка");
        assert!(matches!(err, SettingsError::NoFilePath), "получено: {err}");
    }

    #[test]
    fn validate_editable_accepts_defaults_and_range_edges() {
        // Дефолты C# и края диапазона — допустимы.
        assert!(Settings::default().validate_editable().is_ok());
        for (count, mode) in [(1, "auto"), (100, "raw"), (4, "local"), (4, "web")] {
            let s = Settings {
                default_count: count,
                rewrite_mode: mode.to_owned(),
                ..Settings::default()
            };
            assert!(
                s.validate_editable().is_ok(),
                "count={count} mode={mode}: {:?}",
                s.validate_editable()
            );
        }
    }

    #[test]
    fn validate_editable_rejects_out_of_range_and_unknown_mode() {
        // Негативы 6.4b: UI-запись таких значений обязана отклоняться ДО диска.
        for count in [0, -1, 101] {
            let s = Settings {
                default_count: count,
                ..Settings::default()
            };
            let err = s.validate_editable().expect_err("вне диапазона — ошибка");
            assert!(
                matches!(err, SettingsError::Invalid { .. }),
                "count={count}: {err}"
            );
            assert!(
                err.to_string().contains("Вариантов по умолчанию"),
                "подпись поля в сообщении: {err}"
            );
        }
        let s = Settings {
            rewrite_mode: "bogus".to_owned(),
            ..Settings::default()
        };
        let err = s
            .validate_editable()
            .expect_err("неизвестный режим — ошибка");
        assert!(
            matches!(err, SettingsError::Invalid { .. }),
            "получено: {err}"
        );
        assert!(err.to_string().contains("auto"), "подсказка режимов: {err}");
    }

    #[test]
    fn save_load_roundtrip_and_no_rewrite_when_fresh() {
        let d = dir("roundtrip");
        let file = d.join("settings.json");
        let mut s = Settings::load(&file);
        s.ai_root = d.to_string_lossy().into_owned();
        s.comfy_start_timeout_sec = 42;
        s.llm_temperature = 0.25;
        s.review_steps = true;
        s.save().expect("save");
        let before = read(&file);
        let s2 = Settings::load(&file);
        // Числа — из конфига, не из дефолтов кода:
        assert_eq!(s2.comfy_start_timeout_sec, 42);
        assert!((s2.llm_temperature - 0.25).abs() < f64::EPSILON);
        assert!(s2.review_steps);
        assert_eq!(s2.ai_root, s.ai_root);
        assert_eq!(s2.daemon_port, 8191);
        assert_eq!(s2.queue_bulk_limit, 500);
        // Свежий файл не перезаписывается (Settings.cs:114: «в покое CLI не пишет на диск вовсе»):
        assert_eq!(read(&file), before, "файл не перезаписан, когда актуален");
        assert!(s2.load_warning().is_none());
    }

    #[test]
    fn incomplete_profile_requires_selection_even_after_reload() {
        for text in ["{}", "null", "{broken!", r#"{AiRoot:"relative"}"#] {
            let folder = dir("incomplete-profile");
            let profile = folder.join("settings.json");
            fs::write(&profile, text).expect("profile");
            for _ in 0..2 {
                let settings = Settings::load(&profile);
                assert!(!settings.is_bound(), "implicit storage from {text}");
                assert_eq!(settings.storage_status(), StorageStatus::Unbound);
            }
            let chosen = folder.join("chosen");
            let mut settings = Settings::load(&profile);
            settings.bind_root(&chosen).expect("select folder");
            assert!(Settings::load(&profile).storage_available());
        }
    }

    #[test]
    fn missing_root_is_not_created_by_service_startup() {
        let root = dir("missing-drive").join("lost");
        let settings = Settings {
            ai_root: root.to_string_lossy().into_owned(),
            bound: true,
            ..Settings::default()
        };
        assert!(settings.ensure_dirs().is_err());
        assert!(!root.exists());
    }

    #[test]
    fn ensure_dirs_creates_logs_and_runs() {
        // C# Settings.cs:120–121 (Load создаёт LogDir/RunsDir) — вынесено из load (отклонение).
        // ROOT (26.12.2026): каталоги создаются только привязанному профилю; непривязанный
        // отказывает — отдельный тест ниже.
        let root = dir("ensure-dirs");
        let s = Settings {
            ai_root: root.to_string_lossy().into_owned(),
            bound: true,
            ..Settings::default()
        };
        s.ensure_dirs().expect("ensure_dirs");
        assert!(s.log_dir().is_dir());
        assert!(s.runs_dir().is_dir());
        assert_eq!(s.log_dir(), root.join("data").join("logs"));
        assert_eq!(s.runs_dir(), root.join("data").join("runs"));
        // Идемпотентно (create_dir_all):
        s.ensure_dirs().expect("идемпотентно");
    }

    #[test]
    fn ensure_dirs_refuses_when_unbound() {
        // ROOT (26.12.2026): чистый старт (settings.json отсутствует) — до выбора папки
        // никаких записей в хранилище: ensure_dirs отказывает, каталоги не создаются.
        let root = dir("ensure-dirs-unbound");
        let file = root.join("settings.json");
        let s = Settings::load(&file);
        assert!(!s.is_bound(), "файла нет — привязки нет");
        let err = s
            .ensure_dirs()
            .expect_err("непривязанный профиль — отказ, а не запись");
        assert!(
            matches!(err, SettingsError::Unbound { .. }),
            "получено: {err}"
        );
        assert!(
            err.to_string().contains("хранилище не привязано"),
            "«что случилось + что сделать»: {err}"
        );
        assert!(
            !root.join("data").exists(),
            "каталоги logs/runs до выбора папки не создаются"
        );
    }

    #[test]
    fn stamp_utc_format_and_civil_roundtrip() {
        // yyyyMMdd-HHmmss (C# Settings.cs:106); календарь — без зависимостей.
        assert_eq!(stamp_utc(UNIX_EPOCH), "19700101-000000");
        let j2k = UNIX_EPOCH + Duration::from_secs(946_684_800); // 2000-01-01T00:00:00Z
        assert_eq!(stamp_utc(j2k), "20000101-000000");
        let with_time = j2k + Duration::from_secs(3 * 3600 + 59 * 60 + 7);
        assert_eq!(stamp_utc(with_time), "20000101-035907");
        // Якорь civil-алгоритма: 2000-01-01 — день 10957 от эпохи.
        assert_eq!(days_from_civil(2000, 1, 1), 10_957);
        // Roundtrip на високосных и не високосных датах:
        for (year, month, day) in [
            (2024, 2, 29),
            (2023, 2, 28),
            (2100, 3, 1),
            (1970, 1, 1),
            (2026, 12, 6),
        ] {
            assert_eq!(
                civil_from_days(days_from_civil(year, month, day)),
                (year, month, day)
            );
        }
    }

    // ── ROOT R2.1: акт привязки (bind_root) и предложение раскладки ──
    // Реальный ФС (идиома dir()); мок-тестов нет: проверка мутацией — сломать
    // гейт/откат/создание — тест краснеет.

    /// Имена записей каталога (сортировка — для детерминированного сравнения).
    fn entry_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("read_dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn bind_root_sets_root_bound_and_writes_settings() {
        // (а) Успешная привязка: is_bound=true, ai_root установлен, settings.json записан
        // (явный save — акт привязки, разрешён непривязанному профилю),ensure_dirs после
        // привязки работает (гейт открыт). Реальный ФС, временный корень.
        let d = dir("bind-ok");
        let file = d.join("settings.json");
        let mut s = Settings::load(&file); // чистый старт: привязки нет
        assert!(!s.is_bound());
        let root = d.join("storage");
        assert!(!root.exists());
        s.bind_root(&root).expect("привязка");
        assert!(s.is_bound(), "акт привязки ставит bound=true");
        assert_eq!(s.ai_root, root.to_string_lossy().into_owned());
        assert!(root.is_dir(), "несуществующий корень создан (часть акта)");
        assert!(file.exists(), "settings.json записан явным save");
        assert!(
            !read(&file).contains("\"Bound\""),
            "bound — рантайм-поле, в файл не сериализуется"
        );
        // Второй load читает привязанный профиль с выбранным корнем:
        let s2 = Settings::load(&file);
        assert!(s2.is_bound());
        assert_eq!(s2.ai_root, root.to_string_lossy().into_owned());
        // ensure_dirs после привязки: logs/runs создаются (C# Settings.cs:120–121).
        s.ensure_dirs().expect("ensure_dirs после привязки");
        assert!(s.log_dir().is_dir());
        assert!(s.runs_dir().is_dir());
        // Повторная привязка к тому же корню идемпотентна (профиль уже привязан):
        s.bind_root(&root).expect("повторная привязка");
        assert!(s.is_bound());
    }

    #[test]
    fn bind_not_called_writes_nothing() {
        // (б) «Отмена»: пока привязка НЕ вызвана, в каталоге профиля и в хранилище
        // ничего не появляется. Непривязанный load + ensure_dirs покрыт раундом 1
        // (missing_file_gives_defaults_and_nothing_is_written, ensure_dirs_refuses_when_unbound);
        // этот тест пинит сценарий отмены: отказ пользователя = вызова bind_root нет —
        // и тогда записи нет вовсе (ни .lock/.bak/.tmp, ни каталога хранилища).
        let d = dir("bind-cancelled");
        let file = d.join("settings.json");
        let s = Settings::load(&file);
        let root = d.join("storage");
        assert!(!s.is_bound());
        // Владелец нажал «Отмена»: bind_root не вызван — хранилище и профиль целы.
        assert!(!file.exists(), "отмена: settings.json не создан");
        assert!(!root.exists(), "отмена: каталог хранилища не создан");
        assert!(
            entry_names(&d).is_empty(),
            "отмена: ни .lock, ни .bak, ни .tmp: {:?}",
            entry_names(&d)
        );
        // Гейт раунда 1 по-прежнему закрывает записи до привязки:
        let err = s.ensure_dirs().expect_err("непривязанный профиль — отказ");
        assert!(matches!(err, SettingsError::Unbound { .. }), "{err}");
        assert!(
            entry_names(&d).is_empty(),
            "после отказа — по-прежнему пусто"
        );
    }

    #[test]
    fn bind_root_rejects_relative_path() {
        // (в1) Относительный путь — явная ошибка «что случилось + что сделать»;
        // состояние не меняется (всё-или-ничего), на диск ничего не пишет.
        let mut s = Settings::default();
        let err = s
            .bind_root(Path::new(r"relative\storage"))
            .expect_err("относительный путь — отказ");
        assert!(matches!(err, SettingsError::BindRoot { .. }), "{err}");
        assert!(
            err.to_string().contains("путь не абсолютный"),
            "«что случилось»: {err}"
        );
        assert!(
            err.to_string().contains("полным путём"),
            "«что сделать»: {err}"
        );
        assert!(!s.is_bound(), "отказ не привязывает");
        assert_eq!(s.ai_root, LEGACY_ROOT, "ai_root не изменён");
        assert!(!Path::new("relative").exists(), "на диск ничего не создано");
    }

    #[test]
    fn bind_root_rejects_unavailable_roots_without_partial_writes() {
        // (в2) Недоступный/не-каталог корень — явная ошибка, без частичных записей.
        // Способ проверки (Windows): атрибут «только чтение» записи НЕ блокирует — это
        // не read-only в смысле ACL; устойчивые детерминированные кейсы: путь-под-файлом,
        // путь, занятый файлом, и диск, которого нет на машине (буква ищется в рантайме —
        // тест не зависит от набора дисков). ACL-проба write реализована (probe_writable),
        // но юнит-тест на отказ ACL требует icacls/изменения прав — UNKNOWN (отчёт R2.1).
        let d = dir("bind-unavailable");
        // Путь-под-файлом: создать нельзя (создание — часть акта привязки).
        let blocker = d.join("blocker.txt");
        fs::write(&blocker, "чужой файл").expect("запись блока");
        let under_file = blocker.join("sub");
        let mut s = Settings::load(&d.join("settings.json"));
        let err = s
            .bind_root(&under_file)
            .expect_err("путь под файлом — отказ");
        assert!(matches!(err, SettingsError::BindRoot { .. }), "{err}");
        assert_eq!(read(&blocker), "чужой файл", "файл-блокатор цел");
        assert!(!under_file.exists(), "подпапка не создана");
        assert!(!s.is_bound(), "отказ не привязывает");
        // Путь, занятый файлом: каталог вместо файла — отказ.
        let err = s
            .bind_root(&blocker)
            .expect_err("путь занят файлом — отказ");
        assert!(matches!(err, SettingsError::BindRoot { .. }), "{err}");
        assert!(err.to_string().contains("занят файлом"), "{err}");
        assert_eq!(read(&blocker), "чужой файл", "файл не затёрт");
        // Диска нет на машине: создание корня невозможно — явная ошибка.
        let missing_drive = (b'C'..=b'Z')
            .map(|c| c as char)
            .find(|c| fs::metadata(format!("{c}:\\")).is_err());
        let Some(drive) = missing_drive else {
            panic!("на машине есть свободная буква диска (C..Z) для проверки");
        };
        let phantom = PathBuf::from(format!("{drive}:\\ais-bind-phantom-root"));
        let err = s
            .bind_root(&phantom)
            .expect_err("несуществующий диск — отказ");
        assert!(matches!(err, SettingsError::BindRoot { .. }), "{err}");
        assert!(
            err.to_string().contains("не удалось создать папку"),
            "«что случилось»: {err}"
        );
        assert!(!s.is_bound(), "после трёх отказов привязки нет");
        assert_eq!(s.ai_root, LEGACY_ROOT, "ai_root не изменился ни разу");
        // Частичных записей нет: в каталоге профиля — только файл-блокатор.
        assert_eq!(entry_names(&d), vec!["blocker.txt".to_string()]);
    }

    #[test]
    fn bind_root_rolls_back_when_save_fails() {
        // Всё-или-ничего (ROOT R2.1): сбой save при привязке откатывает ai_root/bound
        // в памяти — привязка не совершена. Замок settings.json занят тем же процессом:
        // pid_alive для своего PID всегда true (filelock.rs) — Busy детерминирован,
        // tasklist не вызывается. Корень заранее существует — на диск ничего не пишется.
        let d = dir("bind-save-fails");
        let file = d.join("settings.json");
        let root = d.join("storage");
        fs::create_dir_all(&root).expect("корень");
        let mut s = Settings::load(&file);
        let lock = crate::filelock::FileLock::acquire(&file, &d.join("journal.log"))
            .expect("замок захватывается");
        let err = s
            .bind_root(&root)
            .expect_err("занятый замок — save не пройдёт");
        assert!(matches!(err, SettingsError::Locked { .. }), "{err}");
        assert!(!s.is_bound(), "откат: bound прежний (false)");
        assert_eq!(s.ai_root, LEGACY_ROOT, "откат: ai_root прежний");
        drop(lock);
        assert_eq!(
            entry_names(&d),
            vec!["storage".to_string()],
            "settings.json не создан; замок освобождён"
        );
    }

    #[test]
    fn bind_root_creates_lock_journal_under_root_on_stale_lock() {
        // Исключение (AIS-10; ревью R2.1): рядом с профилем протухший/битый
        // settings.json.lock — save под замком пишет журнал в <ai_root>\data\logs\filelock.log,
        // а ai_root к моменту save уже НОВЫЙ корень: привязка СОЗДАЁТ data\logs под выбранным
        // корнем. Это задокументированное исключение из «привязка не создаёт logs/runs/queue»
        // (нормальный путь — только settings.json; запинен в
        // bind_root_creates_nothing_beyond_profile_file). Перенос журнала от ai_root —
        // отдельное решение владельца (AIS-10), в R2.1 не делался.
        // Пустой lock-файл: read_holder → Ok(None) → stale-ветка acquire_inner (детерминировано,
        // tasklist не вызывается).
        let d = dir("bind-stale-lock");
        let file = d.join("settings.json");
        fs::write(d.join("settings.json.lock"), "").expect("пустой замок");
        let mut s = Settings::load(&file); // файла нет: чистый старт, привязки нет
        assert!(!s.is_bound());
        let root = d.join("storage");
        s.bind_root(&root)
            .expect("привязка успешна, несмотря на протухший замок");
        // ФАКТ-пин: журнал замка появился под НОВЫМ корнем (исключение):
        let journal = root.join("data").join("logs").join("filelock.log");
        assert!(
            journal.is_file(),
            "журнал замка под корнем: {}",
            journal.display()
        );
        assert!(
            read(&journal).contains("пересоздан протухший замок"),
            "содержание журнала: {}",
            read(&journal)
        );
        // Остальной пин привязки сохранён: профиль записан, bound=true:
        assert!(s.is_bound());
        assert_eq!(s.ai_root, root.to_string_lossy().into_owned());
        assert!(file.exists(), "settings.json записан");
        // Протухший замок пересоздан и освобождён (Drop FileLock):
        assert!(!d.join("settings.json.lock").exists(), "замок освобождён");
        // Прочего под корнем нет: только data\logs; runs/queue и подпапки раскладки
        // привязка не создавала:
        assert_eq!(entry_names(&root), vec!["data".to_string()]);
        assert_eq!(entry_names(&root.join("data")), vec!["logs".to_string()]);
    }

    #[test]
    fn bind_root_leaves_created_root_on_save_failure() {
        // Намеренное исключение (ревью R2.1): созданный привязкой корень при сбое save
        // НЕ удаляется — удаление рискованнее (гонка с владельцем/процессами), повторная
        // привязка к созданной папке корректна. Память откатана (!is_bound, ai_root прежний),
        // settings.json НЕ записан, но папка существует и пуста.
        let d = dir("bind-created-root-remains");
        let file = d.join("settings.json");
        let root = d.join("storage"); // не существует — привязка должна его создать
        assert!(!root.exists());
        let mut s = Settings::load(&file);
        let lock = crate::filelock::FileLock::acquire(&file, &d.join("journal.log"))
            .expect("замок захватывается");
        let err = s
            .bind_root(&root)
            .expect_err("занятый замок — save не пройдёт");
        assert!(matches!(err, SettingsError::Locked { .. }), "{err}");
        assert!(!s.is_bound(), "память откатана: bound прежний");
        assert_eq!(s.ai_root, LEGACY_ROOT, "память откатана: ai_root прежний");
        assert!(root.is_dir(), "созданный корень остаётся (намеренно)");
        assert!(
            entry_names(&root).is_empty(),
            "корень пуст: внутри ничего не записано"
        );
        assert!(!file.exists(), "settings.json не записан");
        drop(lock);
        // Повторная привязка к созданному корню корректна (гейта на него нет):
        s.bind_root(&root)
            .expect("повторная привязка к созданному корню");
        assert!(s.is_bound());
        assert!(file.exists(), "повторная привязка записала settings.json");
    }

    #[test]
    fn bind_root_preserves_foreign_files() {
        // (г) Сохранность чужих файлов (контракт ROOT): привязка к корню с чужими
        // файлами/папками не удаляет и не перезаписывает их. Проба записи — временный
        // файл уникального имени (create_new), сразу удаляется; мусора в корне нет.
        let d = dir("bind-foreign");
        let root = d.join("storage");
        fs::create_dir_all(root.join("keep-me")).expect("чужая папка");
        let foreign = root.join("чужой.txt");
        fs::write(&foreign, "важное содержимое").expect("чужой файл");
        let mut s = Settings::load(&d.join("settings.json"));
        s.bind_root(&root).expect("привязка к существующему корню");
        assert_eq!(read(&foreign), "важное содержимое", "чужой файл цел");
        assert!(root.join("keep-me").is_dir(), "чужая папка цела");
        assert_eq!(
            entry_names(&root),
            vec!["keep-me".to_string(), "чужой.txt".to_string()],
            "чужое не тронуто; probe-мусора нет"
        );
        assert!(s.is_bound());
        assert_eq!(s.ai_root, root.to_string_lossy().into_owned());
    }

    #[test]
    fn suggest_layout_is_pure_relative_paths() {
        // (д) Предложение раскладки: четыре относительных пути из контракта ROOT
        // (local-plan.md:37), отнесённые к корню; чистая функция — без I/O: ничего
        // не создаётся и не проверяется на диске.
        let chosen = std::env::temp_dir().join("ВыбранныйКорень");
        let root = chosen.as_path();
        let entries = suggest_layout(root);
        assert_eq!(
            entries.iter().map(|e| e.relative).collect::<Vec<_>>(),
            vec![
                r"AIS\modules",
                r"AIS\models",
                r"AIS\workflows",
                r"AIS\cache"
            ]
        );
        assert_eq!(
            entries
                .iter()
                .map(|e| e.absolute.clone())
                .collect::<Vec<_>>(),
            vec![
                root.join(r"AIS\modules"),
                root.join(r"AIS\models"),
                root.join(r"AIS\workflows"),
                root.join(r"AIS\cache"),
            ]
        );
        // Константа — тот же состав и порядок (предложение не выдумет пятой папки):
        assert_eq!(AIS_LAYOUT_DIRS.len(), entries.len());
        // Чистота: после вызова на диске ничего не появляется (корень даже не требовал
        // существовать — функция его не трогает).
        assert!(!root.exists(), "suggest_layout не создаёт корень");
    }

    #[test]
    fn bind_root_creates_nothing_beyond_profile_file() {
        // (е) Отрицательный пин: привязка НЕ создаёт data\logs, data\runs, data\queue
        // и подпапки раскладки — это отдельные явные шаги (ensure_dirs — раунд 1,
        // создание подпапок — раунд 2.3 после подтверждения).
        let d = dir("bind-minimal");
        let file = d.join("settings.json");
        let mut s = Settings::load(&file);
        let root = d.join("storage");
        s.bind_root(&root).expect("привязка");
        // В корне — ровно созданная папка (пустая): ни подпапок раскладки, ни мусора.
        assert_eq!(entry_names(&root), Vec::<String>::new());
        for entry in suggest_layout(&root) {
            assert!(
                !entry.absolute.exists(),
                "подпапка раскладки не создана привязкой: {}",
                entry.absolute.display()
            );
        }
        // В каталоге профиля — settings.json и выбранный корень (создан актом);
        // ни .bak, ни .tmp, ни .lock, ни data\ с logs/runs/queue.
        assert_eq!(
            entry_names(&d),
            vec!["settings.json".to_string(), "storage".to_string()],
            "только файл профиля и выбранный корень; .bak/.tmp/.lock/data нет"
        );
        assert!(!root.join("data").exists(), "data\\ не создана привязкой");
        // Каталоги logs/runs появятся только от явного ensure_dirs (гейт открыт):
        s.ensure_dirs().expect("ensure_dirs");
        assert!(s.log_dir().is_dir());
        assert!(s.runs_dir().is_dir());
    }

    // ── ROOT R2.2: детект недоступности хранилища и переподключение ──
    // Реальный ФС (идиома dir()); пропавший диск ищется в рантайме (буква C..Z,
    // которой нет на машине — как в bind_root_rejects_unavailable_roots_without_partial_writes).
    // Мок-тестов нет: сломать гейт bound или ветки metadata детекта — тест краснеет.

    #[test]
    fn storage_status_available_for_bound_profile_with_live_root() {
        // (а) Привязанный профиль с доступным корнем → Available. Реальный сценарий:
        // load читает settings.json с существующим AiRoot; детект — stat, без записи.
        let d = dir("status-available");
        let root = d.join("storage");
        fs::create_dir_all(&root).expect("корень");
        let file = d.join("settings.json");
        fs::write(
            &file,
            format!(
                r#"{{ "AiRoot": "{}" }}"#,
                root.to_string_lossy().replace('\\', r"\\")
            ),
        )
        .expect("запись конфига");
        let s = Settings::load(&file);
        assert!(s.is_bound(), "файл прочитан — профиль привязан");
        assert_eq!(s.ai_root, root.to_string_lossy().into_owned());
        assert_eq!(s.storage_status(), StorageStatus::Available);
        assert_eq!(
            s.reconnect_hint(),
            None,
            "доступное хранилище — подсказки нет"
        );
        // Тот же статус у профиля, привязанного в памяти (bind_root):
        let mut s2 = Settings::load(&d.join("other.json"));
        s2.bind_root(&root).expect("привязка");
        assert_eq!(s2.storage_status(), StorageStatus::Available);
    }

    #[test]
    fn storage_status_unavailable_when_root_lost() {
        // (б) Корень на пропавшем диске / недоступном пути → Unavailable с причиной;
        // привязка НЕ сломана (is_bound=true, ai_root прежний), записей детект не делает.
        let d = dir("status-unavailable");
        let file = d.join("settings.json");
        let root = d.join("storage");
        let mut s = Settings::load(&file);
        s.bind_root(&root).expect("привязка");
        assert_eq!(s.storage_status(), StorageStatus::Available);
        // Корень пропал (смена буквы диска / удаление папки):
        fs::remove_dir(&root).expect("корень удалён");
        let root_str = root.to_string_lossy().into_owned();
        match s.storage_status() {
            StorageStatus::Unavailable { reason, hint } => {
                assert!(reason.contains(&root_str), "путь в причине: {reason}");
                assert!(!hint.is_empty(), "«что сделать» есть");
            }
            other => panic!("пропавший корень — Unavailable, получено: {other:?}"),
        }
        assert!(s.is_bound(), "привязка не сломана детектом");
        assert_eq!(s.ai_root, root_str, "ai_root прежний");
        // Буква диска пропала с машины (детерминированный поиск — как в R2.1):
        let missing_drive = (b'C'..=b'Z')
            .map(|c| c as char)
            .find(|c| fs::metadata(format!("{c}:\\")).is_err());
        let Some(drive) = missing_drive else {
            panic!("на машине есть свободная буква диска (C..Z) для проверки");
        };
        s.ai_root = format!(r"{drive}:\ais-r22-phantom");
        match s.storage_status() {
            StorageStatus::Unavailable { reason, hint } => {
                assert!(!reason.is_empty(), "причина есть: {reason}");
                assert!(!hint.is_empty(), "«что сделать» есть: {hint}");
            }
            other => panic!("пропавший диск — Unavailable, получено: {other:?}"),
        }
        // Путь занят файлом:
        let blocker = d.join("blocker.txt");
        fs::write(&blocker, "чужой файл").expect("запись блока");
        s.ai_root = blocker.to_string_lossy().into_owned();
        match s.storage_status() {
            StorageStatus::Unavailable { reason, .. } => {
                assert!(reason.contains("занят файлом"), "причина: {reason}");
            }
            other => panic!("путь занят файлом — Unavailable, получено: {other:?}"),
        }
        // Записей детект не сделал: в каталоге профиля — файл профиля и блокатор.
        assert_eq!(
            entry_names(&d),
            vec!["blocker.txt".to_string(), "settings.json".to_string()],
            "детект read-only: новых записей нет"
        );
    }

    #[test]
    fn storage_status_unbound_is_distinct_from_unavailable() {
        // (в) Непривязанный профиль → Unbound — НЕ путать с Unavailable: у Unbound
        // хранилище не «пропало», его ещё не выбрали. Чистый старт раунда 1.
        let d = dir("status-unbound");
        let file = d.join("settings.json"); // файла нет — чистый старт
        let s = Settings::load(&file);
        assert!(!s.is_bound(), "файла нет — привязки нет");
        assert_eq!(s.storage_status(), StorageStatus::Unbound);
        assert_eq!(
            s.reconnect_hint(),
            None,
            "Unbound — не переподключение, а первый выбор папки"
        );
        // Гейт раунда 1 по-прежнему закрывает записи до привязки:
        let err = s.ensure_dirs().expect_err("непривязанный профиль — отказ");
        assert!(matches!(err, SettingsError::Unbound { .. }), "{err}");
    }

    #[test]
    fn reconnect_bind_root_after_unavailable_storage() {
        // (г) Переподключение: bind_root поверх «привязан-но-недоступен» профиля —
        // после Unavailable повторная привязка корректна, состояние чистое.
        let d = dir("status-reconnect");
        let file = d.join("settings.json");
        let old_root = d.join("old-storage");
        let mut s = Settings::load(&file);
        s.bind_root(&old_root).expect("первая привязка");
        fs::remove_dir(&old_root).expect("старый корень пропал");
        assert!(
            matches!(s.storage_status(), StorageStatus::Unavailable { .. }),
            "хранилище пропало — Unavailable"
        );
        // Переподключение на новом корне:
        let new_root = d.join("new-storage");
        s.bind_root(&new_root).expect("переподключение");
        assert!(s.is_bound(), "профиль остаётся привязанным");
        assert_eq!(s.ai_root, new_root.to_string_lossy().into_owned());
        assert_eq!(s.storage_status(), StorageStatus::Available);
        assert!(file.exists(), "settings.json записан переподключением");
        // Второй load читает профиль с НОВЫМ корнем (переподключение переживает
        // перезапуск — на диске именно новый AiRoot):
        let s2 = Settings::load(&file);
        assert!(s2.is_bound());
        assert_eq!(s2.ai_root, new_root.to_string_lossy().into_owned());
        assert_eq!(s2.storage_status(), StorageStatus::Available);
    }

    #[test]
    fn storage_status_detects_without_writes() {
        // (д) Отрицательный пин: детект сам по себе ничего не создаёт — ни в
        // каталоге профиля, ни в корне. Снимок записей до/после storage_status и
        // reconnect_hint на всех трёх состояниях.
        let d = dir("status-no-writes");
        let file = d.join("settings.json");
        let root = d.join("storage");
        let mut s = Settings::load(&file);
        // Unbound:
        let before = entry_names(&d);
        assert_eq!(s.storage_status(), StorageStatus::Unbound);
        assert_eq!(s.reconnect_hint(), None);
        assert_eq!(entry_names(&d), before, "Unbound-детект без записи");
        // Available:
        s.bind_root(&root).expect("привязка");
        let before = entry_names(&d);
        assert_eq!(s.storage_status(), StorageStatus::Available);
        assert_eq!(s.reconnect_hint(), None);
        assert_eq!(entry_names(&d), before, "Available-детект без записи");
        let before_root = entry_names(&root);
        assert_eq!(s.storage_status(), StorageStatus::Available);
        assert_eq!(entry_names(&root), before_root, "корень не мутирован");
        // Unavailable:
        fs::remove_dir(&root).expect("корень пропал");
        let before_unavail = entry_names(&d); // снимок ПОСЛЕ удаления корня
        assert!(matches!(
            s.storage_status(),
            StorageStatus::Unavailable { .. }
        ));
        assert!(s.reconnect_hint().is_some());
        assert_eq!(
            entry_names(&d),
            before_unavail,
            "Unavailable-детект без записи"
        );
    }

    // ── ROOT R2.4: детект портативного режима (маркер portable.txt) ──

    #[test]
    fn portable_marker_position_is_exe_dir() {
        // Положение маркера — каталог exe (мастер-промт:162 «рядом с exe, как у
        // StreamTube», приёмка :275 «копия exe в чистую папку + portable.txt»).
        // Идиома exe→родитель (settings.json) — НЕ положение маркера: маркер в
        // родителе каталога exe режим НЕ активирует.
        let d = dir("portable-position");
        let app = d.join("app");
        let exe_dir = app.join("bin");
        fs::create_dir_all(&exe_dir).expect("каталоги app и bin");
        // Маркер в каталоге exe — режим активирован.
        fs::write(exe_dir.join(PORTABLE_MARKER), "").expect("маркер");
        assert!(portable_marker_present(&exe_dir));
        // Маркер в РОДИТЕЛЕ каталога exe (app\) — не активация: положение — exe_dir.
        fs::remove_file(exe_dir.join(PORTABLE_MARKER)).expect("маркер снят");
        fs::write(app.join(PORTABLE_MARKER), "").expect("маркер в родителе");
        assert!(
            !portable_marker_present(&exe_dir),
            "маркер в родителе каталога exe режим не активирует"
        );
        // Каталог с именем маркера маркером НЕ считается (is_file, не exists).
        fs::remove_file(app.join(PORTABLE_MARKER)).expect("маркер в родителе снят");
        fs::create_dir(exe_dir.join(PORTABLE_MARKER)).expect("каталог-маркер");
        assert!(
            !portable_marker_present(&exe_dir),
            "каталог с именем маркера — не маркер"
        );
    }

    #[test]
    fn portable_mode_not_inferred_from_data_dir() {
        // Пин решения владельца 2026-12-05: «из существования data\ режим НЕ
        // выводить». data\ есть, маркера нет — НЕ портативный; маркер есть,
        // data\ нет — портативный (детект data\ не требует и не создаёт).
        let d = dir("portable-not-inferred");
        let exe_dir = d.join("bin");
        fs::create_dir_all(exe_dir.join("data")).expect("data\\ рядом с exe");
        assert!(
            !portable_marker_present(&exe_dir),
            "data\\ существует, маркера нет — режим НЕ выводится из data\\"
        );
        let clean = d.join("clean");
        fs::create_dir_all(&clean).expect("каталог без data");
        fs::write(clean.join(PORTABLE_MARKER), "").expect("маркер");
        assert!(
            portable_marker_present(&clean),
            "маркер есть, data\\ нет — портативный"
        );
        assert!(
            !clean.join("data").exists(),
            "детект не создаёт data\\ (read-only)"
        );
    }

    #[test]
    fn storage_move_rehearsal_renames_root_and_rebinds() {
        // ROOT R2.4 — репетиция переноса хранилища (контракт ROOT: «проверить
        // ... перенос ... на временных корнях»). Способ симуляции: fs::rename
        // корня X в X2 внутри ОДНОГО temp-каталога — один том (Windows: rename
        // каталога на том же томе атомарен, данные НЕ копируются: честная
        // имитация «папку перенесли»). Копирование+удаление и переименование
        // родительского каталога — запасные способы, не понадобились (том один,
        // rename внутри temp устойчив).
        let d = dir("move-rehearsal");
        let profile = d.join("settings.json");
        let root = d.join("storage");
        let moved = d.join("storage-moved");
        fs::write(d.join("foreign.txt"), "чужой файл").expect("чужой файл");
        let mut s = Settings::load(&profile);
        s.bind_root(&root).expect("привязка корня X");
        // Данные под корнем: recipes.json + projects.json — файлы, которые
        // фасад читает из data_dir (studio-api, ReadFacade::open).
        let data = root.join("data");
        fs::create_dir_all(&data).expect("data");
        fs::write(
            data.join("recipes.json"),
            r#"[{ "key": "photo", "title": "Фото", "kind": "Images", "engine": "comfy" }]"#,
        )
        .expect("recipes.json");
        fs::write(
            data.join("projects.json"),
            r#"{ "active": "alpha", "projects": [{ "id": "alpha", "name": "Альфа" }] }"#,
        )
        .expect("projects.json");
        // ПЕРЕНОС: корень X переименован в X2 на том же томе.
        fs::rename(&root, &moved).expect("перенос корня (rename на том же томе)");
        // Старый путь пропал → Unavailable (R2.2); привязка не сломана.
        assert!(
            matches!(s.storage_status(), StorageStatus::Unavailable { .. }),
            "старый путь X пропал — Unavailable"
        );
        assert!(s.is_bound(), "привязка не сломана переносом");
        assert_eq!(
            s.ai_root,
            root.to_string_lossy().into_owned(),
            "ai_root прежний (изменение — только явным bind_root)"
        );
        // Переподключение: bind_root на новом корне (семантика R2.1/R2.2).
        s.bind_root(&moved).expect("переподключение к X2");
        assert!(s.is_bound(), "профиль остаётся привязанным");
        assert_eq!(s.ai_root, moved.to_string_lossy().into_owned());
        assert_eq!(s.storage_status(), StorageStatus::Available);
        // Данные читаются из НОВОГО корня: data_dir — X2\data, файлы на месте,
        // парсятся доменом (рецепты + реестр проектов).
        assert_eq!(s.data_dir(), moved.join("data"));
        let recipes: Vec<crate::recipe::Recipe> =
            json5::from_str(&read(&moved.join("data").join("recipes.json")))
                .expect("recipes.json разбирается из нового корня");
        assert_eq!(recipes.len(), 1);
        assert_eq!(recipes[0].key, "photo");
        let reg = crate::projects::parse_registry(&read(&moved.join("data").join("projects.json")))
            .expect("projects.json разбирается из нового корня");
        assert_eq!(crate::projects::active_id(&reg), "alpha");
        assert_eq!(reg.projects.len(), 1);
        assert_eq!(reg.projects[0].name, "Альфа");
        // Перенос сохранил данные и чужие файлы; старый путь X пропал.
        assert_eq!(
            read(&d.join("foreign.txt")),
            "чужой файл",
            "чужие файлы в родителе целы"
        );
        assert!(!root.exists(), "старый путь X пропал");
        // Профиль на диске — новый AiRoot: перенос переживает перезапуск.
        let s2 = Settings::load(&profile);
        assert!(s2.is_bound());
        assert_eq!(s2.ai_root, moved.to_string_lossy().into_owned());
        assert_eq!(s2.storage_status(), StorageStatus::Available);
    }
}
