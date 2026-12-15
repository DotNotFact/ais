//! `settings.json` — настройки AI Studio (Settings.cs, 124 строки; parity-map:109,155) — задача 3.4.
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

/// Допустимый диапазон «Вариантов по умолчанию» для правки из окна (6.4b):
/// константа валидации ядра (прецедент — `projects::project_name_max_len`).
///
/// Значения из файла вне диапазона НЕ отклоняются загрузкой (паритет C#) —
/// диапазон проверяется только при записи из UI ([`Settings::validate_editable`]).
pub const DEFAULT_COUNT_RANGE: (i32, i32) = (1, 100);

/// Допустимые режимы переписчика (Settings.cs:18–19: local|web|raw + дефолт auto).
/// Порядок — как в подсказке владельцу.
pub const REWRITE_MODES: [&str; 4] = ["auto", "local", "web", "raw"];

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

    /// Загрузить `settings.json` из `path` (C# `Settings.Load()`, Settings.cs:87–123).
    ///
    /// Путь вычисляет вызывающая сторона: C# — `AppContext.BaseDirectory\..\settings.json`
    /// (Settings.cs:89–91; `bin\ais.exe` → `app\settings.json`).
    ///
    /// Никогда не падает (паритет C#):
    /// 1. файла нет (или по пути каталог — `File.Exists` → false) → дефолты;
    /// 2. файл занят (ошибка ввода-вывода при чтении) → дефолты + [`Settings::load_warning`];
    /// 3. файл битый → откладывается рядом (`.corrupt-<timestamp>`, Settings.cs:106–107),
    ///    дефолты + предупреждение (Settings.cs:109–111 — дословно);
    /// 4. файл «null» → дефолты (C#: `Deserialize<Settings>(...) ?? new()`, Settings.cs:95);
    /// 5. затем — дописывание на диск, если файл устарел (Settings.cs:114–119: «в покое CLI
    ///    не пишет на диск вовсе»): текст файла != сериализация → [`Settings::save`],
    ///    ошибка записи игнорируется (C# проглатывает).
    ///
    /// Отклонения от C# (для decisions.md): (1) создание каталогов logs/runs
    /// (Settings.cs:120–121) вынесено в [`Settings::ensure_dirs`] — studio-core не делает
    /// I/O кроме settings; (2) timestamp битого файла — UTC (std не даёт локальное время;
    /// C# — `DateTime.Now`); (3) BOM снимается явно (C# — `StreamReader` снимает его сам);
    /// (4) сбой сериализации (NaN в памяти) пропускает дописывание вместо падения C#.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        let mut s = Self::default();
        // C# Settings.cs:95: File.Exists(file) — каталог файлом НЕ является (File.Exists → false).
        let text = if is_file(path) {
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
        if let Some(t) = text {
            // C# Settings.cs:95: Deserialize<Settings>(text, Json) ?? new() — «null» → дефолты.
            // Формат: json5 (комментарии + trailing commas — C# Settings.cs:62–63).
            if let Ok(maybe) = json5::from_str::<Option<Self>>(&t) {
                s = maybe.unwrap_or_default();
                // Lossless: неизвестные ключи исходного текста — в unknown_keys (мерж при save).
                if let Ok(serde_json::Value::Object(raw)) = json5::from_str::<serde_json::Value>(&t)
                {
                    let known: std::collections::HashSet<String> =
                        match serde_json::to_value(Self::default()) {
                            Ok(serde_json::Value::Object(m)) => {
                                m.keys().map(|k| k.to_lowercase()).collect()
                            }
                            _ => std::collections::HashSet::new(),
                        };
                    s.unknown_keys = raw
                        .into_iter()
                        .filter(|(k, _)| !known.contains(&k.to_lowercase()))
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
        // C# Settings.cs:114–119: дописываем новые поля только когда файл реально устарел.
        // Ошибку сериализации (NaN/Infinity в памяти) и ошибки записи игнорируем — C#-овский
        // Save не роняет CLI; settings остаются валидными в памяти.
        if let Ok(text) = s.to_file_text() {
            let current = fs::read_to_string(path).ok();
            if current.as_deref() != Some(text.as_str()) {
                let _ = s.save();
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
        self.log_dir().join("filelock.log")
    }

    /// Создать каталоги `logs` и `runs` (C# Settings.cs:120–121 — внутри `Load`).
    ///
    /// Отклонение (для decisions.md): вынесено из [`Settings::load`] — studio-core не делает
    /// I/O кроме settings; вызывающая сторона (CLI) вызывает это при старте.
    ///
    /// # Errors
    ///
    /// [`SettingsError::MkDir`] — каталог `logs`/`runs` создать не удалось.
    pub fn ensure_dirs(&self) -> Result<(), SettingsError> {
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
        assert_eq!(s.ai_root, r"D:\AI");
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
        assert_eq!(s.data_dir(), PathBuf::from(r"D:\AI\data"));
        assert_eq!(s.comfy_dir(), PathBuf::from(r"D:\AI\ComfyUI"));
        assert_eq!(s.comfy_root(), PathBuf::from(r"D:\AI\ComfyUI\ComfyUI"));
        assert_eq!(
            s.comfy_python(),
            PathBuf::from(r"D:\AI\ComfyUI\python_embeded\python.exe")
        );
        assert_eq!(
            s.tts_python(),
            PathBuf::from(r"D:\AI\tts-venv\Scripts\python.exe")
        );
        assert_eq!(s.output_root(), PathBuf::from(r"D:\AI\output"));
        assert_eq!(s.log_dir(), PathBuf::from(r"D:\AI\data\logs"));
        assert_eq!(s.runs_dir(), PathBuf::from(r"D:\AI\data\runs"));
        assert_eq!(
            s.queue_file(),
            PathBuf::from(r"D:\AI\data\queue\queue.json")
        );
        assert_eq!(
            s.comfy_workflows_dir(),
            PathBuf::from(r"D:\AI\ComfyUI\ComfyUI\user\default\workflows\ais")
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
        assert_eq!(s.ai_root, r"D:\AI");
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
        assert_eq!(s.ai_root, r"D:\AI");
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
            s.ai_root, r"D:\AI",
            "PascalCase-ключ сработал; нижний регистр — нет"
        );
    }

    #[test]
    fn missing_file_gives_defaults_and_file_is_created() {
        // C#: файла нет → new(); затем дописывание (Settings.cs:114–119) создаёт файл.
        let d = dir("missing-file");
        let file = d.join("settings.json");
        let s = Settings::load(&file);
        assert_eq!(s.ai_root, r"D:\AI");
        assert!(s.load_warning().is_none());
        assert_eq!(s.file_path(), Some(file.as_path()));
        assert!(file.exists(), "файл создан с дефолтами");
        // Второй load читает записанное — числа из конфига, без предупреждения.
        let s2 = Settings::load(&file);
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
        assert_eq!(s.ai_root, r"D:\AI");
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
        assert_eq!(s.ai_root, r"D:\AI", "дефолты");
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
        assert_eq!(s2.ai_root, r"D:\AI");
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
        assert_eq!(s.ai_root, r"D:\AI");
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
        assert_eq!(s.ai_root, r"D:\AI");
        assert!(s.load_warning().is_none(), "BOM — не битый файл");
    }

    #[test]
    fn save_is_atomic_with_bak() {
        // C# Settings.cs:71–82: .tmp → замена с .bak; .tmp не остаётся.
        let d = dir("save-atomic");
        let file = d.join("settings.json");
        let mut s = Settings::load(&file); // создаёт файл дефолтами
        assert!(file.exists());
        s.auto_clean_days = 8;
        s.save().expect("save");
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
    fn ensure_dirs_creates_logs_and_runs() {
        // C# Settings.cs:120–121 (Load создаёт LogDir/RunsDir) — вынесено из load (отклонение).
        let root = dir("ensure-dirs");
        let s = Settings {
            ai_root: root.to_string_lossy().into_owned(),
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
}
