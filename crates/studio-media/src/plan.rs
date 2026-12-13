//! VRAM-последовательность выгрузки перед движком (чистое планирование, якоря Program.cs).
//!
//! Исполнение живёт в studio-api: `EngineSink::run` воркера (worker.rs) зовёт
//! [`vram_actions`] через `plan::vram_actions` в engine.rs — шов BuiltJob→EngineSink
//! построен там (12.12.2026). Бывшая `plan()`/`EnginePlan` удалены 13.12.2026 как мёртвый
//! публичный API без вызывающих (решение тимлида, мега-бэклог C/медиа).
//! [`studio_core::build_job`] — чистый gate ([`BuildContext`](studio_core::BuildContext) →
//! [`BuiltJob`](studio_core::BuiltJob)); единственная I/O-передаша —
//! [`FileTexts`](studio_core::FileTexts) (текст входных файлов).

use studio_core::Engine;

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
