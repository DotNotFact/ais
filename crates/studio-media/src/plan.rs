//! Шов `BuildJob` (studio-core) — состояние фазы 4 и чистое планирование.
//!
//! ## Шва выполнения движка в studio-core НЕТ
//! [`studio_core::build_job`] — чистый gate ([`BuildContext`](studio_core::BuildContext) →
//! [`BuiltJob`](studio_core::BuiltJob)); единственная I/O-передаша — [`FileTexts`](studio_core::FileTexts)
//! (текст входных файлов). Engine-sink'а нет: в C# `RunItem` (Program.cs:378) вызывает
//! `BuildJob` и дальше исполняет движок НАПРЯМУЮ внутри воркера очереди; `studio-queue`
//! имеет `QueueItem` с `BuiltJob`, но runner-трейта нет.
//! studio-core НЕ менялся (чужой крейт) — что нужно для интеграции (отчёт тимлиду):
//!
//! 1. Трейт `EngineSink` (в studio-core или studio-queue):
//!    `async fn run(&self, job: &BuiltJob, cancel: &CancellationToken) -> Result<Vec<PathBuf>>`;
//! 2. Воркер очереди (аналог `RunItem`): держит [`VramMutex`](crate::vram::VramMutex),
//!    адаптеры ([`ComfyClient`](crate::comfy::ComfyClient) / [`TtsClient`](crate::tts) /
//!    [`LlmClient`](crate::llm::LlmClient)) и вызывает его под шлюзом;
//! 3. Генерация — только очередью (AGENTS.md:28): адаптеры не стартуют процессы движков
//!    (правило 2; старт — волна studio-proc).
//!
//! До тех пор studio-media отдаёт чистую планировочную часть: `BuiltJob` → движок +
//! VRAM-последовательность выгрузки (якоря Program.cs).

use studio_core::{BuiltJob, Engine};

/// Действие выгрузки видеопамяти перед движком (якоря Program.cs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VramAction {
    /// `llm.UnloadAsync()` — «видеопамять — генератору» (Program.cs:741;
    /// Llm.cs:91–94: POST `/api/generate` `keep_alive=0`).
    UnloadLlm,
    /// `comfy.FreeAsync()` — выгрузить модели `ComfyUI`, процесс жив (Comfy.cs:141–144:
    /// POST `/free` `{unload_models: true, free_memory: true}`).
    FreeComfy,
}

/// Освободить всё: LLM + `ComfyUI` (C# `FreeAll`, Program.cs:1208–1212).
pub const FREE_ALL: &[VramAction] = &[VramAction::UnloadLlm, VramAction::FreeComfy];

/// Перед судьёй: `ComfyUI` из памяти (Program.cs:933 «видеопамять — судье»); дальше LLM
/// работает с `keep_alive="2m"` (Llm.cs:46).
pub const JUDGE: &[VramAction] = &[VramAction::FreeComfy];

/// Последовательность выгрузки перед движком (C# `GenerateCore`, Program.cs:737–754,
/// дословно):
/// - `none` → [] (Program.cs:737 — ранний выход);
/// - `comfy` → [`UnloadLlm`] (Program.cs:741);
/// - `tts` → [`UnloadLlm`, `FreeComfy`] (Program.cs:741+744);
/// - `mesh` → [`UnloadLlm`] (Program.cs:741; `FreeComfy` МЕЖДУ стадиями — Program.cs:858,874:
///   после концепта «FLUX и его энкодер (≈8 ГБ) — из видеопамяти до `Pixal3D`», перед Blender
///   «видеопамять — превью EEVEE» — это стадии внутри 3D-прогона, уровень очереди);
/// - `film` → [`UnloadLlm`] (Program.cs:741; GPU-шаги урока берут `Live.Gate` поштучно —
///   Film.cs:18, Program.cs:390–392).
#[must_use]
pub const fn vram_actions(engine: Engine) -> &'static [VramAction] {
    match engine {
        Engine::None => &[],
        Engine::Comfy | Engine::Mesh | Engine::Film => &[VramAction::UnloadLlm],
        Engine::Tts => &[VramAction::UnloadLlm, VramAction::FreeComfy],
    }
}

/// План движка задачи: движок + VRAM-последовательность.
#[derive(Debug, Clone, PartialEq)]
pub struct EnginePlan {
    pub engine: Engine,
    pub actions: &'static [VramAction],
}

/// План для [`BuiltJob`] (по `recipe.engine`). Исполнение (HTTP/процессы) — воркер очереди;
/// см. документацию модуля.
#[must_use]
pub const fn plan(job: &BuiltJob) -> EnginePlan {
    let engine = job.recipe.engine;
    EnginePlan {
        engine,
        actions: vram_actions(engine),
    }
}
