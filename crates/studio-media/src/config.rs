//! Числа адаптеров: что берётся из [`studio_core::Settings`], что — хардкод C#.
//!
//! Правило AGENTS.md:30 — «числа (порт, таймауты, пороги) — только в конфиге».
//! Из `settings.json` (C# Settings.cs) приходят адреса и модели:
//! [`Settings::comfy_url`] (`http://127.0.0.1:8188`), [`Settings::ollama_url`]
//! (`http://127.0.0.1:11434`), [`Settings::llm_model`] (`gemma4:12b`),
//! [`Settings::llm_temperature`] (0.4), [`Settings::vram_mutex_gb`] (14.4 — требование
//! к studio-media, parity-map:132; в C# Settings его нет).
//!
//! Таймауты/ретраи/интервалы в C# settings.json ОТСУТСТВУЮТ — захардкожены в Comfy.cs /
//! Tts.cs / Llm.cs. По правилу задачи они портированы дословно ([`MediaConfig::default`],
//! якорь в комментарии каждого поля) и помечены UNKNOWN в отчёте фазы 4: в C# их не выносили
//! в конфиг, а AGENTS.md требует конфига — источник истины для значений — C#-хардкод.

/// База OpenAI-совместимого переписчика по умолчанию: локальный llama.cpp владельца
/// (`http://127.0.0.1:8091`); путь `/v1/...` добавляет клиент.
///
/// Применяется, когда
/// `llm_base_url` пуст (и в `Settings`, и в [`MediaConfig`]).
pub const LLM_OPENAI_DEFAULT_BASE_URL: &str = "http://127.0.0.1:8091";

/// Бэкенд переписчика: Ollama (`/api/chat`, NDJSON-стрим — C# Llm.cs) или
/// OpenAI-совместимый сервер (`/v1/chat/completions` — локальный llama.cpp владельца).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LlmBackend {
    /// Ollama — паритет C# (`/api/chat` NDJSON).
    #[default]
    Ollama,
    /// OpenAI-compatible (`/v1/chat/completions`, без стрима).
    OpenAi,
}

impl LlmBackend {
    /// Разбор строки конфига (`Settings::llm_backend`): `openai` (регистр и края
    /// игнорируются) → [`OpenAi`](Self::OpenAi); всё остальное → [`Ollama`](Self::Ollama).
    /// Неизвестное значение — Ollama fail-safe (политика guard: спросить/известное
    /// безопасное, а не молча новый протокол).
    #[must_use]
    pub fn parse(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("openai") {
            Self::OpenAi
        } else {
            Self::Ollama
        }
    }

    /// Строка конфига для этого бэкенда (`ollama` | `openai`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::OpenAi => "openai",
        }
    }
}

/// Таймауты, интервалы и ретраи адаптеров — дословно C#-хардкоды (якоря в комментариях).
///
/// Все поля тестируемые: тесты подставляют короткие значения (инъекция конфига, без моков).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaConfig {
    // ── ComfyUI (Comfy.cs) ──
    /// Общий таймаут HTTP-клиента `ComfyUI`: `TimeSpan.FromSeconds(60)` (Comfy.cs:20).
    pub comfy_http_timeout_s: u64,
    /// [`AliveAsync`](crate::comfy::ComfyClient::alive): `CancellationTokenSource(800)` (Comfy.cs:32).
    pub comfy_alive_timeout_ms: u64,
    /// [`ForeignQueuedAsync`](crate::comfy::ComfyClient::foreign_queued): `CancellationTokenSource(1500)`
    /// (Comfy.cs:117) и опрос `/queue` в [`QueuedAsync`](crate::comfy::ComfyClient::queued)
    /// (Comfy.cs:342): 1500 мс на попытку.
    pub comfy_queue_timeout_ms: u64,
    /// Замер `/system_stats` фонового сэмплера VRAM: `CancellationTokenSource(1500)` (Comfy.cs:215).
    pub comfy_stats_timeout_ms: u64,
    /// Watchdog тишины WS: `TimeSpan.FromMinutes(20)` (Comfy.cs:26 — «видео-модель с холодного
    /// диска — до ~10 мин; 20 мин полной тишины при запущенном промпте — уже зависание»).
    pub comfy_silence_limit_ms: u64,
    /// [`QueuedAsync`](crate::comfy::ComfyClient::queued): 3 попытки (Comfy.cs:338), задержка
    /// между попытками 500 мс (Comfy.cs:348); все попытки упали — «считаем, что в очереди»
    /// (Comfy.cs:350: лучше подождать, чем убить корректный прогон).
    pub comfy_queued_attempts: u32,
    pub comfy_queued_delay_ms: u64,
    /// [`OutputsAsync`](crate::comfy::ComfyClient::outputs): до 120 попыток (Comfy.cs:356 —
    /// «до 60 с: запись большого видео в history бывает дольше»), таймаут запроса 5000 мс
    /// (Comfy.cs:360), задержка 500 мс (Comfy.cs:365).
    pub comfy_outputs_attempts: u32,
    pub comfy_outputs_timeout_ms: u64,
    pub comfy_outputs_delay_ms: u64,
    /// Фоновый сэмплер VRAM: раз в 2 с (Comfy.cs:232).
    pub comfy_vram_sample_interval_ms: u64,
    /// Повтор прогона после внешнего сбоя: задержка 2000 мс (Comfy.cs:169).
    pub comfy_retry_delay_ms: u64,
    /// Сокращение текста ответа в сообщениях об ошибках: `Shorten(respText, 1500)` (Comfy.cs:199)
    /// и `Shorten(error, 800)` (Comfy.cs:318).
    pub comfy_reject_shorten: usize,
    pub comfy_error_shorten: usize,

    // ── Ollama / переписчик (Llm.cs) ──
    /// Общий таймаут HTTP-клиента: `TimeSpan.FromMinutes(10)` (Llm.cs:13).
    pub llm_http_timeout_s: u64,
    /// [`AliveAsync`](crate::llm::LlmClient::alive): `CancellationTokenSource(800)` (Llm.cs:17).
    pub llm_alive_timeout_ms: u64,
    /// [`LoadedAsync`](crate::llm::LlmClient::loaded): `CancellationTokenSource(1000)` (Llm.cs:82).
    pub llm_ps_timeout_ms: u64,
    /// Простой потока перед первым байтом: 180 с (Llm.cs:58 — «первая загрузка модели в память —
    /// до ~2 мин»); при потоковом чтении `HttpClient.Timeout` не действует.
    pub llm_idle_first_s: u64,
    /// Простой между строками NDJSON: 60 с (Llm.cs:65 — сброс таймера на каждой строке).
    pub llm_idle_line_s: u64,
    /// Контекст модели по умолчанию: параметр `numCtx = 8192` (Llm.cs:36).
    pub llm_num_ctx: i32,
    /// Бэкенд переписчика (Rust-расширение; в C# только Ollama): собирается из
    /// `Settings::llm_backend` в местах построения конфига (engine). Дефолт — Ollama.
    pub llm_backend: LlmBackend,
    /// База OpenAI-совместимого бэкенда: собирается из `Settings::llm_base_url`;
    /// пустое при [`LlmBackend::OpenAi`] → [`LLM_OPENAI_DEFAULT_BASE_URL`].
    pub llm_base_url: String,

    // ── TTS (Tts.cs) ──
    /// [`PrepareAsync`](crate::tts): `CancelAfter(TimeSpan.FromMinutes(2))` (Tts.cs:118 —
    /// «двух минут хватает с запасом (≈15 с с загрузкой моделей); дольше — значит завис,
    /// озвучиваем как есть»). Запуск `tts_prep.py` — студия процессов (волна studio-proc);
    /// число портировано дословно.
    pub tts_prep_timeout_s: u64,
}

/// `keep_alive` при выгрузке модели Ollama: число 0 (Llm.cs:46: `unload ? 0 : "2m"`).
pub const LLM_KEEP_ALIVE_UNLOAD: i32 = 0;
/// `keep_alive` при обычном запросе: строка «2m» (Llm.cs:46).
pub const LLM_KEEP_ALIVE_KEEP: &str = "2m";

impl Default for MediaConfig {
    /// Значения — дословно C#-хардкоды (якоря — в полях [`MediaConfig`]).
    fn default() -> Self {
        Self {
            comfy_http_timeout_s: 60,
            comfy_alive_timeout_ms: 800,
            comfy_queue_timeout_ms: 1500,
            comfy_stats_timeout_ms: 1500,
            comfy_silence_limit_ms: 20 * 60 * 1000,
            comfy_queued_attempts: 3,
            comfy_queued_delay_ms: 500,
            comfy_outputs_attempts: 120,
            comfy_outputs_timeout_ms: 5000,
            comfy_outputs_delay_ms: 500,
            comfy_vram_sample_interval_ms: 2000,
            comfy_retry_delay_ms: 2000,
            comfy_reject_shorten: 1500,
            comfy_error_shorten: 800,
            llm_http_timeout_s: 600,
            llm_alive_timeout_ms: 800,
            llm_ps_timeout_ms: 1000,
            llm_idle_first_s: 180,
            llm_idle_line_s: 60,
            llm_num_ctx: 8192,
            llm_backend: LlmBackend::Ollama,
            llm_base_url: String::new(),
            tts_prep_timeout_s: 120,
        }
    }
}

impl MediaConfig {
    /// Дефолтный конфиг с бэкендом переписчика из настроек: `llm_backend`
    /// разбирается [`LlmBackend::parse`] (неизвестное → Ollama fail-safe),
    /// `llm_base_url` копируется как есть (пустое — дефолт llama.cpp применит клиент).
    /// Таймауты/ретраи — [`MediaConfig::default`].
    #[must_use]
    pub fn from_settings(settings: &studio_core::Settings) -> Self {
        Self {
            llm_backend: LlmBackend::parse(&settings.llm_backend),
            llm_base_url: settings.llm_base_url.clone(),
            ..Self::default()
        }
    }
}
