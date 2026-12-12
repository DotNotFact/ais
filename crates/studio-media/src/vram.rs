//! VRAM-мьютекс: серилизация движков по семантике C# (parity-map:132).
//!
//! ## Механизм C# (из анализа, не выдуманный)
//! Один process-wide шлюз `Live.Gate = SemaphoreSlim(1,1)` (Dashboard.cs:14) +
//! последовательная выгрузка ПЕРЕД движком:
//! - `llm.UnloadAsync()` перед любой генерацией — «видеопамять — генератору»
//!   (Program.cs:741; Llm.cs:91–94: POST `/api/generate` `keep_alive=0`);
//! - `comfy.FreeAsync()` перед озвучкой (Program.cs:744; Comfy.cs:141–144: POST `/free`
//!   `unload_models+free_memory`), между стадиями 3D (Program.cs:858,874), перед судьёй
//!   (Program.cs:933);
//! - `FreeAll` = unload LLM + free Comfy (Program.cs:1208–1212);
//! - Ollama `keep_alive` 0/"2m" (Llm.cs:46).
//!
//! Named mutex / лок-файл в C# НЕТ — единственный `Mutex` (`Local\AiStudio.ComfyStart`,
//! Comfy.cs:48) страхует старт процесса `ComfyUI` (правило 2 / волна studio-proc).
//! Занятость: `WaitAsync(0)` → дословная ошибка «Уже идёт другая генерация…»
//! (Program.cs:721).
//!
//! ## Порог 14,4 ГБ — требование studio-media, НЕ C#
//! Чисового порога в C# нет (ни в `app\src`, ни в `settings.json` — parity-map:132).
//! Требование: «полезные 14,4 ГБ» + выгрузка Ollama при превышении (RUST-STUDIO-ПРОМПТ
//! L122/126/157; AGENTS.md:25; studio-media AGENTS.md:7–8). Порог — из конфига:
//! [`studio_core::Settings::vram_mutex_gb`] (дефолт 14.4 — studio-core 3.4), не хардкод.
//!
//! Живой замер VRAM (`nvidia-smi`, studio-media AGENTS.md:6) — SKIP «отложено до cutover»
//! (чистое окружение, правило 2); портирован только разбор вывода ([`parse_vram_csv`]).

use std::sync::Arc;

use thiserror::Error;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Занятость VRAM-шлюза — дословно C# (Program.cs:721).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("Уже идёт другая генерация (из окна или консоли) — дождись её или нажми «Стоп».")]
pub struct VramBusy;

/// Серилизация движков: одна модель в VRAM разом (OOM — боль владельца, AGENTS.md:25;
/// правило 4 CLAUDE.md). C# `Live.Gate = SemaphoreSlim(1,1)` (Dashboard.cs:14).
pub struct VramMutex {
    sem: Arc<Semaphore>,
    threshold_gb: f64,
}

impl VramMutex {
    /// `threshold_gb` — из [`studio_core::Settings::vram_mutex_gb`] (конфиг, не хардкод).
    #[must_use]
    pub fn new(threshold_gb: f64) -> Self {
        Self {
            sem: Arc::new(Semaphore::new(1)),
            threshold_gb,
        }
    }

    /// Порог видеопамяти, ГБ (из настроек).
    #[must_use]
    pub const fn threshold_gb(&self) -> f64 {
        self.threshold_gb
    }

    /// Занять шлюз: ждать свободный слот (C# `Generate`: `Gate.WaitAsync` + `Release`
    /// в `finally`, Program.cs:721–724).
    pub async fn lock(&self) -> VramGuard {
        // AcquireError возможен только при закрытом семафоре; VramMutex его не закрывает.
        let permit = self
            .sem
            .clone()
            .acquire_owned()
            .await
            .unwrap_or_else(|_| unreachable!("семафор VramMutex не закрывается"));
        VramGuard { permit }
    }

    /// Попытка без ожидания (C# Program.cs:721: `WaitAsync(0, ct)` → дословная ошибка).
    ///
    /// # Errors
    ///
    /// [`VramBusy`] — шлюз занят («Уже идёт другая генерация…»).
    pub fn try_lock(&self) -> Result<VramGuard, VramBusy> {
        match self.sem.clone().try_acquire_owned() {
            Ok(permit) => Ok(VramGuard { permit }),
            Err(_) => Err(VramBusy),
        }
    }

    /// Бюджет видеопамяти (требование studio-media, parity-map:132 — в C# не реализовано):
    /// использовано больше порога → перед движком выгрузить Ollama (`keep_alive=0` /
    /// `ollama stop`, правило крейта). Ровно порог — не превышение.
    #[must_use]
    pub fn needs_ollama_unload(&self, used_vram_gb: f64) -> bool {
        used_vram_gb > self.threshold_gb
    }
}

/// Держатель слота: освобождает при drop (C# `finally { Live.Gate.Release(); }`,
/// Program.cs:724).
#[derive(Debug)]
pub struct VramGuard {
    permit: OwnedSemaphorePermit,
}

impl VramGuard {
    /// Освободить слот досрочно (C# явный `Gate.Release()`; при drop — то же самое).
    pub fn release(self) {
        drop(self.permit);
    }
}

/// Разбор вывода `nvidia-smi --query-gpu=memory.used,memory.total --format=csv,noheader,nounits`
/// (studio-media AGENTS.md:6): «used, total» в `МиБ` → (ГБ, ГБ). Деление на 1000 — десятичные
/// ГБ как в C# (`/1e9` байт, Comfy.cs:220). Живой запуск `nvidia-smi` — волна студия
/// процессов + SKIP «отложено до cutover» (чистое окружение).
#[must_use]
pub fn parse_vram_csv(line: &str) -> Option<(f64, f64)> {
    let (used, total) = line.split_once(',')?;
    let used: f64 = used.trim().parse().ok()?;
    let total: f64 = total.trim().parse().ok()?;
    Some((used / 1000.0, total / 1000.0))
}
