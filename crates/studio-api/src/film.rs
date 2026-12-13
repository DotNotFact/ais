//! Движок многошаговых роликов — порт C# Film.cs (RunStepsAsync/Fresh).
//!
//! Шаги по порядку, готовые и свежие пропускаются, пауза после шага,
//! «стоп сейчас» обрывает шаг через токен и освобождает VRAM-гейт.
//! Определения шагов урока (script/voice/frames/…) — следующий срез
//! (`LessonFilm`); здесь только раннер и проверка свежести выходов.

use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use studio_media::VramMutex;
use studio_queue::StepState;
use tokio_util::sync::CancellationToken;

/// Колбэк записи карточки на диск: снимок состояний шагов (вызывающий).
pub type SaveFn<'a> = dyn Fn(&[StepState]) + Sync + 'a;
/// Колбэк мягкой паузы: true — остановиться перед следующим неготовым шагом.
pub type PauseFn<'a> = dyn Fn() -> bool + Sync + 'a;
/// Колбэк прогресса: подробность и доля шага 0..1 (live-подпись и report шага).
pub type ProgressFn<'a> = dyn Fn(&str, f64) + Sync + 'a;
/// Общие состояния шагов раннера (мьютекс держится только на время правки/снимка).
type SharedSteps = Arc<Mutex<Vec<StepState>>>;

/// Шаг ролика (`FilmStep`, Film.cs:20): Done — выходы на месте и свежее входов.
pub trait FilmStepDef {
    /// Имя шага (script/voice/frames/…).
    fn name(&self) -> &str;
    /// Подпись для карточки очереди.
    fn label(&self) -> &str;
    /// Шаг держит видеокарту (гейт на время Run).
    fn gpu(&self) -> bool;
    /// Вес шага в общем проценте.
    fn weight(&self) -> f64;
    /// Выходы готовы и свежее входов (C# Done).
    fn done(&self) -> bool;
    /// Выполнить шаг; report — подробность и доля шага 0..1 (C# `FilmReport`).
    fn run<'a>(
        &'a self,
        report: &'a ProgressFn<'a>,
        cancel: &'a CancellationToken,
    ) -> impl Future<Output = Result<(), String>> + 'a;
}

/// Исход раннера: пауза/отмена — не ошибки движка, решает вызывающий (C# исключения).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FilmRunError {
    /// Мягкая пауза после шага (`PausedException`, Film.cs:10).
    #[error("пауза после шага")]
    Paused,
    /// «Стоп сейчас»/отмена токена (C# `OperationCanceledException`).
    #[error("отменено")]
    Cancelled,
    /// Шаг упал с причиной (текст — в карточку error).
    #[error("{0}")]
    Failed(String),
}

/// Все выходы на месте и не старше входов (`Film.Fresh`, Film.cs:89–97):
/// отсутствующие входы не считаются — их могли убрать после готового шага.
#[must_use]
pub fn fresh(outputs: &[PathBuf], inputs: &[PathBuf]) -> bool {
    if outputs.is_empty() {
        return false;
    }
    let mut oldest_out: Option<SystemTime> = None;
    for output in outputs {
        let Ok(metadata) = std::fs::metadata(output) else {
            return false;
        };
        let Ok(modified) = metadata.modified() else {
            return false;
        };
        oldest_out = Some(oldest_out.map_or(modified, |current| current.min(modified)));
    }
    let Some(oldest_out) = oldest_out else {
        return false;
    };
    for input in inputs {
        if let Ok(metadata) = std::fs::metadata(input) {
            if let Ok(modified) = metadata.modified() {
                if modified > oldest_out {
                    return false;
                }
            }
        }
    }
    true
}

fn save_now(shared: &SharedSteps, save: &SaveFn<'_>) {
    let snapshot = shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    save(&snapshot);
}

/// Выполнить шаги по порядку (`Film.RunStepsAsync`, Film.cs:29–87).
///
/// Пауза проверяется перед каждым неготовым шагом; отмена обрывает шаг
/// (статус paused) и освобождает гейт. Возвращает, сколько шагов реально выполнено.
/// `save` — запись карточки на диск (вызывающий); `live` — живой прогресс (Live.StageText/Percent).
///
/// # Errors
///
/// - `FilmRunError::Paused` — пауза после шага (готовая работа сохранена);
/// - `FilmRunError::Cancelled` — токен отменён (шаг помечен paused);
/// - `FilmRunError::Failed` — шаг упал (статус error, причина текстом).
#[allow(clippy::too_many_lines)] // Дословный порт Film.RunStepsAsync (Film.cs:29-87): порядок проверок — паритет.
pub async fn run_steps<D: FilmStepDef>(
    steps_state: &mut Vec<StepState>,
    defs: &[D],
    save: &SaveFn<'_>,
    gpu: Option<&VramMutex>,
    cancel: &CancellationToken,
    pause_after: &PauseFn<'_>,
    live: Option<&ProgressFn<'_>>,
) -> Result<usize, FilmRunError> {
    let shared = Arc::new(Mutex::new(std::mem::take(steps_state)));
    let result = run_steps_inner(&shared, defs, save, gpu, cancel, pause_after, live).await;
    match Arc::try_unwrap(shared) {
        Ok(mutex) => {
            *steps_state = mutex
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        Err(arc) => {
            let mut guard = arc
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *steps_state = std::mem::take(&mut *guard);
        }
    }
    result
}

#[allow(clippy::too_many_lines)]
async fn run_steps_inner<D: FilmStepDef>(
    shared: &SharedSteps,
    defs: &[D],
    save: &SaveFn<'_>,
    gpu: Option<&VramMutex>,
    cancel: &CancellationToken,
    pause_after: &PauseFn<'_>,
    live: Option<&ProgressFn<'_>>,
) -> Result<usize, FilmRunError> {
    // Имена шагов разошлись с определениями — состояния собираем заново (Film.cs:31-32).
    let names_match = {
        let guard = shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.len() == defs.len()
            && guard
                .iter()
                .zip(defs.iter())
                .all(|(state, def)| state.name == def.name())
    };
    if !names_match {
        let mut guard = shared
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = defs
            .iter()
            .map(|def| StepState {
                name: def.name().to_string(),
                label: def.label().to_string(),
                gpu: def.gpu(),
                ..StepState::default()
            })
            .collect();
        drop(guard);
        save_now(shared, save);
    }
    let total_weight: f64 = defs.iter().map(FilmStepDef::weight).sum::<f64>().max(1e-6);

    // Итог уже есть (повтор готовой задачи) — пересчитывать нечего (Film.cs:35-40).
    if defs.last().is_some_and(<D as FilmStepDef>::done) {
        {
            let mut guard = shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for state in guard.iter_mut() {
                if state.status != "done" {
                    state.status = "skipped".to_string();
                }
            }
        }
        save_now(shared, save);
        return Ok(0);
    }

    let mut before = 0.0_f64;
    let mut ran = 0_usize;
    for (index, def) in defs.iter().enumerate() {
        if cancel.is_cancelled() {
            return Err(FilmRunError::Cancelled);
        }
        if def.done() {
            let mut need_save = false;
            {
                let mut guard = shared
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(state) = guard.get_mut(index) {
                    if state.status != "done" {
                        state.status = "skipped".to_string();
                        need_save = true;
                    }
                }
            }
            if need_save {
                save_now(shared, save);
            }
            before += def.weight();
            continue;
        }
        if pause_after() {
            return Err(FilmRunError::Paused);
        }
        {
            let mut guard = shared
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(state) = guard.get_mut(index) {
                state.status = "running".to_string();
                state.detail.clear();
            }
        }
        save_now(shared, save);
        let started = Instant::now();
        let b0 = before;
        let last_save = Arc::new(Mutex::new(None::<Instant>));
        let last_detail = Arc::new(Mutex::new(String::new()));
        let report = {
            let shared = Arc::clone(shared);
            let last_save = Arc::clone(&last_save);
            let last_detail = Arc::clone(&last_detail);
            let label = def.label().to_string();
            let weight = def.weight();
            move |detail: &str, fraction: f64| {
                let changed = {
                    let mut last = last_detail
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let changed = *last != detail;
                    *last = detail.to_string();
                    changed
                };
                let snapshot = {
                    let mut guard = shared
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(state) = guard.get_mut(index) {
                        state.detail = detail.to_string();
                    }
                    guard.clone()
                };
                if let Some(live) = live {
                    let text = format!("{label} {detail}").trim().to_string();
                    live(
                        &text,
                        100.0 * (b0 + weight * fraction.clamp(0.0, 1.0)) / total_weight,
                    );
                }
                if changed {
                    let mut last = last_save
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if last.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
                        *last = Some(Instant::now());
                        drop(last);
                        save(&snapshot);
                    }
                }
            }
        };
        report("", 0.0);

        // VRAM-гейт на время шага (Film.cs:71): отмена во время ожидания — paused.
        let held_guard = match (def.gpu(), gpu) {
            (true, Some(gate)) => {
                tokio::select! {
                    permit = gate.lock() => Some(permit),
                    () = cancel.cancelled() => {
                        {
                            let mut guard = shared
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            if let Some(state) = guard.get_mut(index) {
                                state.status = "paused".to_string();
                                state.sec += started.elapsed().as_secs_f64();
                            }
                        }
                        save_now(shared, save);
                        return Err(FilmRunError::Cancelled);
                    }
                }
            }
            _ => None,
        };

        let outcome = tokio::select! {
            result = def.run(&report, cancel) => result.map_err(FilmRunError::Failed),
            () = cancel.cancelled() => Err(FilmRunError::Cancelled),
        };
        match outcome {
            Ok(()) => {
                {
                    let mut guard = shared
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(state) = guard.get_mut(index) {
                        state.status = "done".to_string();
                        state.sec += started.elapsed().as_secs_f64();
                    }
                }
                drop(held_guard);
                save_now(shared, save);
                ran += 1;
                before += def.weight();
            }
            Err(FilmRunError::Cancelled) => {
                {
                    let mut guard = shared
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(state) = guard.get_mut(index) {
                        state.status = "paused".to_string();
                        state.sec += started.elapsed().as_secs_f64();
                    }
                }
                drop(held_guard);
                save_now(shared, save);
                return Err(FilmRunError::Cancelled);
            }
            Err(failed) => {
                {
                    let mut guard = shared
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(state) = guard.get_mut(index) {
                        state.status = "error".to_string();
                        state.sec += started.elapsed().as_secs_f64();
                    }
                }
                drop(held_guard);
                save_now(shared, save);
                return Err(failed);
            }
        }
    }
    Ok(ran)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    struct Fixture {
        dir: PathBuf,
        gate: VramMutex,
        saves: Arc<AtomicUsize>,
        slow: Arc<AtomicBool>,
        pause: Arc<AtomicBool>,
        r1: Arc<AtomicUsize>,
        r2: Arc<AtomicUsize>,
        r3: Arc<AtomicUsize>,
    }

    struct FakeStep {
        kind: u8,
        dir: PathBuf,
        state: Arc<Fixture>,
    }

    impl FakeStep {
        fn file(&self, name: &str) -> PathBuf {
            self.dir.join(name)
        }
        fn outputs(&self) -> Vec<PathBuf> {
            match self.kind {
                0 => vec![self.file("a")],
                1 => vec![self.file("b")],
                _ => vec![self.file("c")],
            }
        }
        fn inputs(&self) -> Vec<PathBuf> {
            match self.kind {
                1 => vec![self.file("a")],
                2 => vec![self.file("b")],
                _ => Vec::new(),
            }
        }
    }

    impl FilmStepDef for FakeStep {
        fn name(&self) -> &str {
            match self.kind {
                0 => "a",
                1 => "b",
                _ => "c",
            }
        }
        fn label(&self) -> &str {
            match self.kind {
                0 => "шаг 1",
                1 => "шаг 2",
                _ => "шаг 3",
            }
        }
        fn gpu(&self) -> bool {
            self.kind != 2
        }
        fn weight(&self) -> f64 {
            1.0
        }
        fn done(&self) -> bool {
            fresh(&self.outputs(), &self.inputs())
        }
        // RPITIT-трейт связывает все три заимствования одним 'a; async fn этого не выражает (E0521).
        #[allow(clippy::manual_async_fn)]
        fn run<'a>(
            &'a self,
            report: &'a ProgressFn<'a>,
            cancel: &'a CancellationToken,
        ) -> impl Future<Output = Result<(), String>> + 'a {
            async move {
                match self.kind {
                    0 => {
                        let count = self.state.r1.fetch_add(1, Ordering::Relaxed) + 1;
                        std::fs::write(self.file("a"), "1").map_err(|e| e.to_string())?;
                        if count == 1 {
                            self.state.pause.store(true, Ordering::Relaxed);
                        }
                        Ok(())
                    }
                    1 => {
                        self.state.r2.fetch_add(1, Ordering::Relaxed);
                        report("1/2", 0.5);
                        if self.state.slow.load(Ordering::Relaxed) {
                            tokio::time::sleep(Duration::from_secs(20)).await;
                        }
                        let _ = cancel;
                        std::fs::write(self.file("b"), "2").map_err(|e| e.to_string())?;
                        Ok(())
                    }
                    _ => {
                        self.state.r3.fetch_add(1, Ordering::Relaxed);
                        std::fs::write(self.file("c"), "3").map_err(|e| e.to_string())?;
                        Ok(())
                    }
                }
            }
        }
    }

    fn fixture(tag: &str) -> Arc<Fixture> {
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "studio-api-film-{}-{nanos}-{tag}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("каталог теста");
        Arc::new(Fixture {
            dir,
            gate: VramMutex::new(14.4),
            saves: Arc::new(AtomicUsize::new(0)),
            slow: Arc::new(AtomicBool::new(false)),
            pause: Arc::new(AtomicBool::new(false)),
            r1: Arc::new(AtomicUsize::new(0)),
            r2: Arc::new(AtomicUsize::new(0)),
            r3: Arc::new(AtomicUsize::new(0)),
        })
    }

    fn steps(state: &Arc<Fixture>) -> Vec<FakeStep> {
        (0_u8..3)
            .map(|kind| FakeStep {
                kind,
                dir: state.dir.clone(),
                state: Arc::clone(state),
            })
            .collect()
    }

    #[tokio::test]
    async fn film_run_pause_cancel_resume_and_stale_inputs() {
        // SelfTest.cs:516-551: пауза после шага, «стоп сейчас» посреди шага
        // (видеокарта отпущена), продолжение без пересчёта, изменённый вход → пересчёт.
        let state = fixture("steps");
        let defs = steps(&state);
        let mut state_steps: Vec<StepState> = Vec::new();
        let saves = Arc::clone(&state.saves);
        let save = move |_steps: &[StepState]| {
            saves.fetch_add(1, Ordering::Relaxed);
        };
        let pause = Arc::clone(&state.pause);
        let pause_after = move || pause.load(Ordering::Relaxed);

        // 1) Мягкая пауза после шага 1.
        let first = run_steps(
            &mut state_steps,
            &defs,
            &save,
            Some(&state.gate),
            &CancellationToken::new(),
            &pause_after,
            None,
        )
        .await;
        assert_eq!(first, Err(FilmRunError::Paused), "{first:?}");
        assert_eq!(state.r1.load(Ordering::Relaxed), 1);
        assert_eq!(state.r2.load(Ordering::Relaxed), 0);
        assert_eq!(state_steps[0].status, "done");

        // 2) «Стоп сейчас» посреди медленного шага 2: paused, файла нет, гейт отпущен.
        state.pause.store(false, Ordering::Relaxed);
        state.slow.store(true, Ordering::Relaxed);
        let cancel = CancellationToken::new();
        let canceller = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(400)).await;
            canceller.cancel();
        });
        let stopped = run_steps(
            &mut state_steps,
            &defs,
            &save,
            Some(&state.gate),
            &cancel,
            &pause_after,
            None,
        )
        .await;
        assert_eq!(stopped, Err(FilmRunError::Cancelled), "{stopped:?}");
        assert_eq!(state_steps[1].status, "paused");
        assert!(
            !state.dir.join("b").exists(),
            "недописанный шаг не оставляет файл"
        );
        assert!(
            state.gate.try_lock().is_ok(),
            "видеокарта отпущена после отмены"
        );
        drop(state.gate.try_lock().expect("гейт для проверки"));

        // 3) Продолжение без пересчёта готового.
        state.slow.store(false, Ordering::Relaxed);
        let ran = run_steps(
            &mut state_steps,
            &defs,
            &save,
            Some(&state.gate),
            &CancellationToken::new(),
            &pause_after,
            None,
        )
        .await
        .expect("продолжение");
        assert_eq!(ran, 2);
        assert_eq!(state.r1.load(Ordering::Relaxed), 1);
        assert_eq!(state.r2.load(Ordering::Relaxed), 2);
        assert_eq!(state.r3.load(Ordering::Relaxed), 1);

        // 4) Готовая задача не пересчитывается.
        let ran0 = run_steps(
            &mut state_steps,
            &defs,
            &save,
            Some(&state.gate),
            &CancellationToken::new(),
            &pause_after,
            None,
        )
        .await
        .expect("повтор готовой");
        assert_eq!(ran0, 0);
        assert_eq!(state.r1.load(Ordering::Relaxed), 1);
        assert_eq!(state.r3.load(Ordering::Relaxed), 1);

        // 5) Вход шага 2 новее выхода, выход шага 3 удалён → пересчёт шагов 2 и 3.
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(state.dir.join("a"), "1").expect("перезапись входа a");
        std::fs::remove_file(state.dir.join("c")).expect("удаление выхода c");
        let ran2 = run_steps(
            &mut state_steps,
            &defs,
            &save,
            Some(&state.gate),
            &CancellationToken::new(),
            &pause_after,
            None,
        )
        .await
        .expect("пересчёт после изменения входа");
        assert_eq!(ran2, 2, "изменённый вход пересчитал шаги 2 и 3");
        assert_eq!(state.r1.load(Ordering::Relaxed), 1);
        assert!(state.saves.load(Ordering::Relaxed) > 0, "save вызывался");
    }
}
