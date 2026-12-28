//! studio-media — адаптеры движков и VRAM-мьютекс (фаза 4, C.7/п.5 `order_of_work)`:
//! `ComfyClient` (POST `/prompt`, WS-прогресс, выгрузка, чужие задачи), `TtsClient`
//! (командная строка `tts_say.py` + разбор `PROGRESS i/n`), `LlmClient` (Ollama),
//! [`VramMutex`](vram::VramMutex) (серилизация движков по семантике C# Live.Gate).
//!
//! Движки не переписываются и не трогаются (правило 2 `D:\AI\CLAUDE.md`): только
//! HTTP/API-оркестрация. Процессы (старт/kill/watchdog `tts_say.py`, `ComfyUI`, `nvidia-smi`)
//! — волна studio-proc; генерация — только очередью (AGENTS.md:28).
//!
//! Зависимости: studio-core (Settings — адреса/модель/порог VRAM; `BuiltJob` — шов
//! [`plan`]). Правила крейта — `AGENTS.md` рядом. Реализация: фаза 4 (чистое окружение,
//! живые движки не запускались — SKIP «отложено до cutover» в отчёте).
//!
//! ## Модули
//! - [`comfy`] — клиент `ComfyUI` :8188 (Comfy.cs; parity-map:100);
//! - [`tts`] — озвучка через `tools\tts_say.py` (Tts.cs; parity-map:107);
//! - [`llm`] — переписчик через Ollama (Llm.cs; parity-map:112);
//! - [`vram`] — VRAM-мьютекс (parity-map:132; механизм C# — `Live.Gate` + выгрузки);
//! - [`plan`] — шов `BuildJob`: состояние и чистое планирование;
//! - [`http`]/[`ws`] — минимальный HTTP/1.1 и WebSocket поверх `TcpStream` (паттерн repo:
//!   studio-cli main.rs:259);
//! - [`config`] — таймауты/ретраи: C#-хардкоды портированы дословно (UNKNOWN в отчёте).
//!
//! ## Числа (AGENTS.md:30)
//! Адреса, модель, температура, порог VRAM — из [`studio_core::Settings`]
//! (`comfy_url`, `ollama_url`, `llm_model`, `llm_temperature`, `vram_mutex_gb`).
//! Таймауты/интервалы/ретраи в C# settings.json отсутствуют — в [`config::MediaConfig`]
//! со значениями дословно C# (якоря в комментариях полей).

pub mod claude;
pub mod comfy;
pub mod config;
pub mod film;
pub mod http;
pub mod llm;
pub mod plan;
pub mod tts;
pub mod vram;
pub mod ws;

pub use claude::ClaudeCli;
pub use comfy::{ComfyClient, ComfyError, ComfyProgress};
pub use config::{
    LLM_KEEP_ALIVE_KEEP, LLM_KEEP_ALIVE_UNLOAD, LLM_OPENAI_DEFAULT_BASE_URL, LlmBackend,
    MediaConfig,
};
pub use http::{HttpClient, HttpError, SimpleResponse, StreamResponse};
pub use llm::{ChatOptions, LlmClient, LlmError};
pub use plan::{FREE_ALL, JUDGE, VramAction, vram_actions};
pub use tts::{PrepCard, TtsJob, TtsLine, TtsRecipe};
pub use vram::{VramBusy, VramGuard, VramMutex, parse_vram_csv};
pub use ws::{WsEvent, WsStream};
