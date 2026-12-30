//! Воркер очереди — порт C# `RunItem` (Program.cs:378): заявка → VRAM-шлюз → движок → статус.
//!
//! Генерация идёт ТОЛЬКО очередью. Шаг [`Worker::step`] крутит цикл демона ([`spawn_loop`],
//! C# `QueueWorker` Program.cs:336–345): задача исполняется, только когда очередь запущена
//! владельцем (▶ в окне) или помечена auto — самозапуска без владельца нет (правило 4).
//! Шаг берёт [`JobQueue::next_runnable`], ставит `running`, держит
//! [`VramMutex`] (одна модель в VRAM; порог из `settings.json`) и переводит статус дословно C#:
//! `mark_done` с файлами (`Queue.cs:196–206`) или `mark_error` (Queue.cs:106).
//!
//! Движок — шов [`EngineSink`]: реальные адаптеры (`ComfyClient`, `TtsClient`, `LlmClient`)
//! живут в studio-media, а порядок выгрузки памяти перед движком даёт
//! `studio_media::vram_actions` (якоря Program.cs) — их применяет sink.
//!
//! Телеметрия прогонов пишется best-effort в `app\runs\*.json` (порт
//! `Telemetry.Write`, схема — `studio_core::telemetry`); история не роняет шаг.
//! Film-задача перечитывается на ▶ (`restore`, Program.cs:379).
//! Стадии переписчика `RunItem` 1–2 выполняет sink (`engine::rewrite_stages`):
//! clean → бриф → промпт (+ vary), mesh/film движки — следующий срез.
//!
//! Останов по требованию (`free_pc`, задача 7.5): [`Worker::stop_now`] отменяет
//! токен текущего прогона (C# `Live.Cancel`, Dashboard.cs:393) — шаг гонит sink
//! против токена через `tokio::select!`: отмена бросает будущее sink на ближайшей
//! точке await (поллинг Comfy, HTTP-переписчик), задача уходит в `error` с текстом
//! [`STOPPED_ERROR`]. Токен НЕ прокинут в подпись [`EngineSink::run`]: гонка в шаге
//! даёт тот же эффект прерывания без смены шва движка; блокирующий TTS-скрипт
//! (`run_tts` — синхронный подпроцесс) гонкой не прерывается до своего конца.

use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use studio_core::{BuiltJob, Engine};
use studio_media::VramMutex;
use studio_queue::{JobQueue, QueueError};
use tokio_util::sync::CancellationToken;

/// Текст карточки ошибки остановленной задачи (C# `Live.Cancel` обрывает прогон;
/// пользователь «Стоп»/`free_pc` видит причину, а не пустую ошибку).
pub const STOPPED_ERROR: &str = "Остановлено: ПК освобождают (free_pc) — задача прервана";

/// Причина остановки по бюджету задачи (F9): отведённое на неё время истекло.
pub const BUDGET_ERROR: &str = "Бюджет задачи исчерпан (время) — задача остановлена";

/// Ждать дедлайна; без дедлайна ветка `select!` не завершается никогда.
async fn wait_until(deadline: Option<std::time::Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await,
        None => std::future::pending::<()>().await,
    }
}

/// Перерасход бюджета по факту прогона: текст ошибки или `None`.
///
/// Резерв ДО вызова - в `BudgetLedger` (studio-core); здесь сверяется факт,
/// который вернул sink. Нулевой лимит = без ограничения.
fn budget_overrun(
    budget: Option<studio_core::budget::Budget>,
    used_tokens: u64,
    used_micro_usd: u64,
) -> Option<String> {
    let b = budget?;
    if b.max_tokens > 0 && used_tokens > b.max_tokens {
        return Some(format!(
            "Бюджет задачи исчерпан (токены): {used_tokens} из {}",
            b.max_tokens
        ));
    }
    if b.max_micro_usd > 0 && used_micro_usd > b.max_micro_usd {
        return Some(format!(
            "Бюджет задачи исчерпан (деньги): {used_micro_usd} из {} микроединиц",
            b.max_micro_usd
        ));
    }
    None
}

/// Бюджет задачи из payload; неверное значение - текст ошибки (карточка error,
/// не молчаливый ноль).
fn budget_of(
    item: &studio_queue::QueueItem,
) -> Result<Option<studio_core::budget::Budget>, String> {
    match item.payload.as_object() {
        Some(body) => studio_core::budget::from_payload(body)
            .map_err(|why| format!("Бюджет задачи задан неверно: {why}")),
        None => Ok(None),
    }
}

/// Результат движка: файлы + тексты стадий переписчика для телеметрии
/// (`Telemetry.Record`: brief/prompt/rewriter/prompts — sink знает их из
/// стадий `RunItem` 1–2; у фейков — пустые).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SinkOutput {
    /// Созданные файлы результата.
    pub files: Vec<PathBuf>,
    /// Бриф переписчика (стадия 1).
    pub brief: String,
    /// Промпт модели (стадия 2; у TTS — пусто, строки отдельно).
    pub prompt: String,
    /// Кто переписывал: `raw` | `ollama` | `claude` (или пусто у фейков).
    pub rewriter: String,
    /// Промпты вариантов (`--vary`); пусто — один `prompt`.
    pub prompts: Vec<String>,
    /// Строки озвучки после переписчика (TTS).
    pub voice_lines: Vec<String>,
    /// Инструкция голоса из ответа переписчика (TTS без голоса библиотеки).
    pub instruct: Option<String>,
    /// Токены входа, потраченные LLM-стадиями (0 у фейков и медиа без LLM).
    pub tokens_in: u64,
    /// Токены выхода.
    pub tokens_out: u64,
}

/// Живой прогресс текущей задачи для окна (C# Live, Dashboard.cs:10-54):
/// стадия/текст/процент/момент последнего сдвига. Один на процесс демона;
/// фасад читает его для снапшота очереди.
#[derive(Debug, Clone)]
pub struct LiveProgress {
    /// id идущей задачи (None — никто не идёт: стадия -1, «жду задачу»).
    pub item_id: Option<String>,
    /// Индекс стадии: 0 старт, 1 чистка, 2 промпт, 3 генерация, 4 готово.
    pub stage_index: i64,
    /// Текст стадии человеческим языком.
    pub stage_text: String,
    /// Процент внутри стадии генерации 0..100.
    pub percent: f64,
    /// Когда прогресс сдвинулся последний раз (для quietSec).
    pub updated: std::time::Instant,
}

impl Default for LiveProgress {
    fn default() -> Self {
        Self {
            item_id: None,
            stage_index: -1,
            stage_text: "жду задачу".to_string(),
            percent: 0.0,
            updated: std::time::Instant::now(),
        }
    }
}

impl LiveProgress {
    /// Сброс на старте задачи (C# Live.Reset, Dashboard.cs:49-54).
    fn reset(&mut self, item_id: &str) {
        self.item_id = Some(item_id.to_string());
        self.stage_index = 0;
        self.stage_text = "старт".to_string();
        self.percent = 0.0;
        self.updated = std::time::Instant::now();
    }

    /// Сдвиг прогресса (C# Live.Stage, Dashboard.cs:44-47).
    fn set(&mut self, item_id: &str, stage_index: i64, text: &str, percent: f64) {
        self.item_id = Some(item_id.to_string());
        self.stage_index = stage_index;
        self.stage_text = text.to_string();
        self.percent = percent;
        self.updated = std::time::Instant::now();
    }

    /// Финиш задачи (C# Live.Stage(4, «готово», 100), Program.cs:1004).
    fn finish(&mut self, item_id: &str) {
        self.set(item_id, 4, "готово", 100.0);
    }
}

/// Движок задачи: реальные адаптеры studio-media подключаются за этим швом.
pub trait EngineSink {
    /// Выполнить задачу. Шлюз [`VramMutex`] уже взят воркером: в VRAM одна модель.
    /// `mode` — режим переписчика элемента очереди (`raw|auto|local|web|claude`).
    /// `progress` — сдвиги Live (индекс стадии, текст, процент; как C# `Live.Stage`).
    ///
    /// # Errors
    ///
    /// Текст сбоя для карточки очереди (дословно C#, `Queue.cs:106`).
    fn run<'a>(
        &'a self,
        job: &'a BuiltJob,
        mode: &'a str,
        progress: &'a (dyn Fn(i64, &str, f64) + Sync),
    ) -> impl Future<Output = Result<SinkOutput, String>> + 'a;
}

/// Итог одного шага — значение для окна, а не паника.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Готовых задач нет (очередь пуста или всё ждёт ▶).
    Idle,
    /// Задача выполнена; файлы записаны в элемент очереди.
    Done {
        /// id элемента очереди.
        id: String,
        /// Созданные файлы.
        files: Vec<PathBuf>,
    },
    /// Задача упала; текст ошибки — в карточке очереди.
    Failed {
        /// id элемента очереди.
        id: String,
        /// Причина для владельца.
        error: String,
    },
}

/// Ошибки воркера: только диск очереди (сбой движка — это [`Step::Failed`], не ошибка шага).
#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    /// Очередь не прочиталась/не записалась.
    #[error("{0}")]
    Queue(#[from] QueueError),
}

/// Воркер очереди: очередь + VRAM-шлюз + движок.
pub struct Worker<S: EngineSink> {
    queue: Arc<JobQueue>,
    vram: Arc<VramMutex>,
    sink: S,
    /// Каталог телеметрии (`app\runs`); None — историю не пишем (тесты/двойники).
    runs_dir: Option<PathBuf>,
    /// Фасад для перечитывания film-задачи на ▶ (Program.cs:379: doc.md
    /// читается заново). None — перечитывания нет (тесты sink'а).
    facade: Option<Arc<crate::read::ReadFacade>>,
    /// Общий живой прогресс с фасадом (снапшот читает его для running-строки).
    live: Arc<std::sync::Mutex<LiveProgress>>,
    /// Токен текущего прогона ([`Worker::stop_now`]): шаг кладёт клон при старте,
    /// тот же клон регистрирует в фасаде (`register_run_stop`) — `free_pc` фасада
    /// отменяет прогон без ссылки на воркер (воркер живёт в потоке цикла демона).
    current_token: Arc<std::sync::Mutex<Option<CancellationToken>>>,
}

impl<S: EngineSink> Worker<S> {
    /// Собрать воркер: очередь и шлюз — общие с сервером (порт 8191), движок — свой.
    #[must_use]
    pub fn new(queue: Arc<JobQueue>, vram: Arc<VramMutex>, sink: S) -> Self {
        Self {
            queue,
            vram,
            sink,
            runs_dir: None,
            facade: None,
            live: Arc::new(std::sync::Mutex::new(LiveProgress::default())),
            current_token: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// Остановить идущий прогон сейчас (C# `Live.Cancel`, Dashboard.cs:393):
    /// отменяет токен текущего шага — sink бросается на ближайшей точке await,
    /// задача получает карточку [`STOPPED_ERROR`]. `true` — прогон был (токен
    /// зарегистрирован), `false` — идти нечему (шаг на паузе между задачами).
    /// Тот же токен может отменить фасад (`ReadFacade::stop_now` — путь `free_pc`).
    #[must_use]
    pub fn stop_now(&self) -> bool {
        let slot = self
            .current_token
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match slot.as_ref() {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// Фасад для перечитывания film-задачи при ▶ (`restore` из payload).
    #[must_use]
    pub fn with_facade(mut self, facade: Arc<crate::read::ReadFacade>) -> Self {
        self.facade = Some(facade);
        self
    }

    /// Подключить общий `LiveProgress` фасада (снапшот очереди читает те же значения).
    #[must_use]
    pub fn with_live(mut self, live: Arc<std::sync::Mutex<LiveProgress>>) -> Self {
        self.live = live;
        self
    }

    /// Включить запись телеметрии прогонов в каталог (`Telemetry.Write`).
    #[must_use]
    pub fn with_runs_dir(mut self, runs_dir: PathBuf) -> Self {
        self.runs_dir = Some(runs_dir);
        self
    }

    /// Перечитывание плана film-задачи на ▶ (Program.cs:379): doc.md и исследование
    /// читаются заново. Ошибку restore не маскируем под успех: остаётся прежний план.
    fn refresh_film_job(&self, job: &mut BuiltJob, payload: &serde_json::Value) {
        if job.recipe.engine != Engine::Film {
            return;
        }
        if let Some(facade) = &self.facade {
            if let Ok(fresh) = facade.restore(payload) {
                *job = fresh;
            }
        }
    }

    /// Стоимость прогона в микроединицах по цене модели роли `rewrite`;
    /// нет цены в реестре - 0 (не выдумываем).
    fn run_cost_micro(&self, output: &SinkOutput) -> u64 {
        self.facade
            .as_ref()
            .and_then(|facade| facade.settings().model_for_role("rewrite").cloned())
            .and_then(|entry| entry.cost_micro_usd(output.tokens_in, output.tokens_out))
            .unwrap_or(0)
    }

    /// Токен прогона: регистрация в слоте воркера и в фасаде (`free_pc` отменяет по id).
    fn register_run_token(&self, id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        *self
            .current_token
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(token.clone());
        if let Some(facade) = &self.facade {
            facade.register_run_stop(id, token.clone());
        }
        token
    }

    /// Сброс живого прогресса на старте задачи (Dashboard.cs:49-54).
    fn reset_live(&self, id: &str) {
        let mut live = self
            .live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        live.reset(id);
    }

    /// Выполнить одну готовую задачу (аналог C# `RunItem`).
    ///
    /// # Errors
    ///
    /// [`WorkerError::Queue`] — очередь не записалась на диск. Сбой движка ошибкой НЕ считается:
    /// задача получает карточку `error` и владелец видит причину.
    pub async fn step(&self) -> Result<Step, WorkerError> {
        // TryClaim под замком очереди (Queue.cs:169–180): отмена/удаление между
        // NextRunnable и стартом не теряется — проигравшую гонку пропускаем.
        let (item, job) = loop {
            let Some(candidate) = self.queue.next_runnable() else {
                return Ok(Step::Idle);
            };
            let Some(job) = candidate.job.clone() else {
                // C# ставит error-карточку при Load (Queue.cs:106); задача без плана не должна
                // висеть «ждущей»: иначе ▶ крутится по кругу.
                let error =
                    "нет плана задачи (BuiltJob) — восстанови payload и повтори".to_string();
                self.queue.mark_error(&candidate.id, error.clone())?;
                return Ok(Step::Failed {
                    id: candidate.id,
                    error,
                });
            };
            if self.queue.try_claim(&candidate.id)? {
                break (candidate, job);
            }
        };
        let mut job = job;
        // Перечитывание на ▶ только для film (Program.cs:379): doc.md и
        // исследование читаются заново — правки текста подхватываются
        // без перезапуска. Ошибку restore не маскируем под успех: C# при
        // неудаче оставляет старую задачу — здесь то же (fresh только при Ok).
        self.refresh_film_job(&mut job, &item.payload);
        // Live.Reset на старте задачи (Dashboard.cs:49-54).
        self.reset_live(&item.id);
        // Бюджет задачи (F9): потолки из payload (`ais make --max-seconds N`).
        // Неверное значение - карточка error, а не молчаливый ноль: неизвестный
        // тариф не равен нулю.
        let budget = match budget_of(&item) {
            Ok(b) => b,
            Err(error) => {
                self.queue.mark_error(&item.id, error.clone())?;
                return Ok(Step::Failed { id: item.id, error });
            }
        };
        // Токен прогона (free_pc): регистрация ДО VRAM-шлюза — отмена во время
        // ожидания мьютекса срабатывает сразу на входе в гонку ниже. Тот же клон
        // — в фасаде: free_pc отменяет его по id задачи из слота фасада.
        let token = self.register_run_token(&item.id);
        let guard = self.vram.lock().await;
        let started = std::time::Instant::now();
        // Дедлайн бюджета - от НАЧАЛА работы (монотонные часы), а не от постановки:
        // ожидание в очереди считается отдельно (см. остаток дизайна F9).
        let deadline = budget.and_then(|b| b.deadline(started));
        let live = Arc::clone(&self.live);
        let progress_item_id = item.id.clone();
        let progress = move |stage_index: i64, text: &str, percent: f64| {
            let mut live = live
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            live.set(&progress_item_id, stage_index, text, percent);
        };
        // Гонка с токеном (free_pc): отмена бросает будущее sink на ближайшей
        // точке await — поллинг прогресса Comfy и HTTP-переписчик прерываются
        // там же, где их прерывал бы токен внутри sink (C# Live.Cancel).
        // biased: проверка токена первой — готовый sink не перебивает отмену.
        let outcome = tokio::select! {
            biased;
            () = token.cancelled() => Err(STOPPED_ERROR.to_owned()),
            () = wait_until(deadline) => Err(BUDGET_ERROR.to_owned()),
            out = self.sink.run(&job, &item.mode, &progress) => out,
        };
        // Слот свободен ещё под VRAM-шлюзом: следующий шаг зарегистрирует свой
        // токен только после нас (прогоны последовательны) — безусловная чистка
        // чужой токен не затрёт.
        *self
            .current_token
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        if let Some(facade) = &self.facade {
            facade.clear_run_stop();
        }
        let seconds = started.elapsed().as_secs();
        // C# `finally { Live.Gate.Release(); }` (Program.cs:724): слот свободен после движка,
        // даже когда задача упала.
        drop(guard);
        match outcome {
            Ok(output) => self.finish_done(&item, &job, budget, seconds, output),
            Err(error) => {
                self.queue.mark_error(&item.id, error.clone())?;
                self.write_telemetry(
                    &item,
                    &job,
                    seconds,
                    &[],
                    Some(&error),
                    &SinkOutput::default(),
                );
                Ok(Step::Failed { id: item.id, error })
            }
        }
    }

    /// Завершение удачного прогона: бюджет-проверка → Live.finish → mark →
    /// телеметрия. Вынесено из `step` под лимит строк крейта (clippy
    /// `too_many_lines`); поведение не изменено. Телеметрия ПЕРЕД переносом
    /// mark-результата: при Err(Cancelled) (гонка pause→cancel→finish) расход
    /// токенов/денег не теряется (ревью 30.12, P2).
    fn finish_done(
        &self,
        item: &studio_queue::QueueItem,
        job: &BuiltJob,
        budget: Option<studio_core::budget::Budget>,
        seconds: u64,
        output: SinkOutput,
    ) -> Result<Step, WorkerError> {
        // Бюджет по факту прогона (F9): токены и деньги. Перерасход -
        // error-карточка, а не done.
        let used = output.tokens_in.saturating_add(output.tokens_out);
        let cost = self.run_cost_micro(&output);
        if let Some(error) = budget_overrun(budget, used, cost) {
            self.queue.mark_error(&item.id, error.clone())?;
            self.write_telemetry(item, job, seconds, &[], Some(&error), &output);
            return Ok(Step::Failed {
                id: item.id.clone(),
                error,
            });
        }
        // Live.Stage(4, «готово», 100) перед done (Program.cs:1004).
        {
            let mut live = self
                .live
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            live.finish(&item.id);
        }
        let files: Vec<String> = output
            .files
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        let mark_result = self.queue.mark_done_files(&item.id, files.clone());
        let mark_err = mark_result.as_ref().err().map(ToString::to_string);
        self.write_telemetry(item, job, seconds, &files, mark_err.as_deref(), &output);
        mark_result?;
        Ok(Step::Done {
            id: item.id.clone(),
            files: output.files,
        })
    }

    /// Запись истории прогона (C# `Telemetry.Write`): best-effort — сбой диска
    /// историю не должен ронять генерацию (`catch {}` Telemetry.cs:56).
    /// Поля, которых у воркера нет (brief/prompt переписчика, пик VRAM),
    /// остаются пустыми до реального sink — не выдумываются.
    fn write_telemetry(
        &self,
        item: &studio_queue::QueueItem,
        job: &BuiltJob,
        seconds: u64,
        files: &[String],
        error: Option<&str>,
        output: &SinkOutput,
    ) {
        let Some(runs_dir) = &self.runs_dir else {
            return;
        };
        let input = studio_core::telemetry::TelemetryInput {
            recipe: job.recipe.key.clone(),
            topic: job.topic.clone(),
            idea: job.idea.clone(),
            brief: output.brief.clone(),
            prompt: output.prompt.clone(),
            rewriter: output.rewriter.clone(),
            prompts: output.prompts.clone(),
            voice_lines: output.voice_lines.clone(),
            files: files.to_vec(),
            seconds,
            tokens_in: output.tokens_in,
            tokens_out: output.tokens_out,
            error: error.map(str::to_owned),
            seed: job.seed,
            mode: item.mode.clone(),
            count: i64::from(job.count),
            vary: i64::from(job.vary),
            aspect: job.aspect.clone(),
            duration: i64::from(job.duration),
            detail: job.detail.clone(),
            plugin: job
                .recipe
                .plugin_dir
                .as_ref()
                .map(|_| format!("{}@{}", job.recipe.key, job.recipe.version)),
            prompt_override: job
                .prompt_override
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            ..studio_core::telemetry::TelemetryInput::default()
        };
        let stamp = telemetry_stamp();
        let rec = studio_core::telemetry::record(&input, &crate::read::now_iso());
        let path = runs_dir.join(format!(
            "{stamp}_{}.json",
            studio_core::telemetry::slug(&job.topic)
        ));
        if std::fs::create_dir_all(runs_dir).is_ok() {
            if let Ok(text) = serde_json::to_string(&rec) {
                let _ = std::fs::write(&path, text);
            }
        }
    }
}

/// Штамп имени файла телеметрии: `yyyyMMdd-HHmmss-fff` (Telemetry.cs:54 —
/// миллисекунды: два прогона одной темы в секунду не затрут друг друга).
/// Часы — UTC из `now_iso` (отклонение от локального времени C# только в имени
/// файла; поле `time` записи — тот же `now_iso`).
fn telemetry_stamp() -> String {
    let iso = crate::read::now_iso();
    let digits: String = iso.chars().filter(char::is_ascii_digit).collect();
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_millis());
    format!("{digits}-{millis:03}")
}

/// Цикл демона: шаг воркера каждые 400 мс, пока задача не закончится (C# `QueueWorker`,
/// Program.cs:336–345).
///
/// Шаг сам берёт только runnable (--запущенная очередь/auto),
/// поэтому цикл безопасно крутится всегда: пустая очередь — дешёвый Idle.
///
/// # Errors
/// Refuses a second worker on the same queue, including the desktop/daemon pair.
pub fn spawn_loop(
    facade: Arc<crate::read::ReadFacade>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    let settings = facade.settings();
    if !settings.storage_available() || facade.queue_arc().file() != settings.queue_file() {
        return Err(std::io::Error::other(
            "Переподключите хранилище перед запуском очереди",
        ));
    }
    let owner = claim_queue(&settings.queue_file())?;
    Ok(spawn_loop_with(
        facade,
        crate::engine::MediaEngineSink::new(settings),
        Some(owner),
    ))
}

fn claim_queue(path: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::OpenOptions::new()
        .share_mode(0)
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("worker.lock"))
        .map_err(|why| {
            std::io::Error::other(format!(
                "Очередь уже используется или недоступна. Проверьте другой экземпляр AIS: {why}"
            ))
        })
}

/// Цикл с явным движком (тесты/альтернативные sink). Поток живёт с процессом;
/// остановка демона — завершение процесса (PID-лок/STOP.bat), как у health-refresher.
fn spawn_loop_with<S>(
    facade: Arc<crate::read::ReadFacade>,
    sink: S,
    owner: Option<std::fs::File>,
) -> std::thread::JoinHandle<()>
where
    S: EngineSink + Send + 'static,
{
    std::thread::spawn(move || {
        let _owner = owner;
        let settings = facade.settings();
        let worker = Worker::new(
            facade.queue_arc(),
            Arc::new(studio_media::VramMutex::new(settings.vram_mutex_gb)),
            sink,
        )
        .with_facade(Arc::clone(&facade))
        .with_runs_dir(settings.runs_dir())
        .with_live(facade.live_progress_arc());
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(err) => {
                eprintln!("воркер очереди: рантайм не поднялся: {err}");
                return;
            }
        };
        runtime.block_on(async move {
            loop {
                match worker.step().await {
                    Ok(Step::Idle) => {
                        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    }
                    Ok(Step::Done { .. } | Step::Failed { .. }) => {}
                    Err(err) => {
                        eprintln!("воркер очереди: шаг не выполнен: {err}");
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    }
                }
            }
        });
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Двойник движка: настоящий `EngineSink`, без сети (тесты зовут код воркера, не копию логики).
    struct FakeSink {
        calls: AtomicUsize,
        fail: bool,
        files: Vec<PathBuf>,
    }

    impl EngineSink for FakeSink {
        fn run<'a>(
            &'a self,
            _job: &'a BuiltJob,
            _mode: &'a str,
            progress: &'a (dyn Fn(i64, &str, f64) + Sync),
        ) -> impl Future<Output = Result<SinkOutput, String>> + 'a {
            progress(3, "генерация", 50.0);
            self.calls.fetch_add(1, Ordering::Relaxed);
            let out = if self.fail {
                Err("CUDA out of memory".to_string())
            } else {
                Ok(SinkOutput {
                    files: self.files.clone(),
                    ..SinkOutput::default()
                })
            };
            std::future::ready(out)
        }
    }

    /// Долгий sink: спит минуту — отмена обязана прервать его на токене, а не
    /// дожидаться конца (`free_pc`: «идущую задачу остановит», Mcp.cs:60).
    struct LongSink {
        started: Arc<AtomicBool>,
    }

    impl EngineSink for LongSink {
        fn run<'a>(
            &'a self,
            _job: &'a BuiltJob,
            _mode: &'a str,
            _progress: &'a (dyn Fn(i64, &str, f64) + Sync),
        ) -> impl Future<Output = Result<SinkOutput, String>> + 'a {
            self.started.store(true, Ordering::Relaxed);
            async move {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                Ok(SinkOutput::default())
            }
        }
    }

    /// Дождаться входа sink в прогон (гонка с регистрацией токена в шаге).
    /// Async-sleep обязателен: `#[tokio::test]` — `current_thread`, блокирующий
    /// сон теста не даст spawned-шагу выполняться.
    async fn wait_started(started: &AtomicBool) {
        for _ in 0..200 {
            if started.load(Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("sink не вошел в прогон за 2 с");
    }

    fn tmp_queue(tag: &str) -> Arc<JobQueue> {
        let dir =
            std::env::temp_dir().join(format!("studio-api-worker-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let q = JobQueue::default_with_file(dir.join("queue.json"));
        q.reset_for_test();
        Arc::new(q)
    }

    fn job() -> BuiltJob {
        BuiltJob {
            recipe: studio_core::Recipe::default(),
            topic: "тест".to_string(),
            aspect: "16:9".to_string(),
            count: 1,
            duration: 5,
            takes: 4,
            detail: String::new(),
            size_cm: 0.0,
            raw_mesh: None,
            refine: false,
            brand: false,
            idea: "котик".to_string(),
            image: None,
            seed: None,
            voice_instruct: None,
            voice_args: Vec::new(),
            voice_name: None,
            stress: None,
            project_id: None,
            style: None,
            output_root: None,
            prompt_override: None,
            vary: 1,
            name: "gen".to_string(),
            extra: String::new(),
            project: None,
            min_scenes: 0,
            max_scenes: 0,
        }
    }

    #[tokio::test]
    #[ignore = "Local CPU render fixture. Requires Node, Chromium and FFmpeg."]
    async fn isolated_remotion_queue() {
        render_example(false, None).await;
    }

    #[tokio::test]
    #[ignore = "Local AIS ad with Windows speech, NumPy, Chromium and FFmpeg."]
    async fn isolated_ais_promo_queue() {
        render_example(true, None).await;
    }

    #[tokio::test]
    #[ignore = "Local AIS queue with Node, no generation"]
    async fn isolated_missing_release_fails_closed() {
        let queue = tmp_queue("release-denied");
        let base = std::env::temp_dir().join(format!("ais-denied-{}", std::process::id()));
        std::fs::create_dir_all(&base).expect("isolated output");
        let mut ad = job();
        ad.recipe.engine = studio_core::Engine::Film;
        ad.recipe.key = "ad".into();
        ad.recipe.kind = studio_core::Kind::Videos;
        ad.output_root = Some(base.to_string_lossy().to_string());
        ad.topic = "AIS".into();
        ad.idea = "+final film-0".into();
        let id = queue
            .add(
                Some(ad),
                "raw".into(),
                json!({}),
                "denied".into(),
                true,
                "2026-12-20T00:00:00".into(),
            )
            .expect("queue")
            .id;
        let settings = studio_core::Settings::load(&base.join("isolated-settings.json"));
        let worker = Worker::new(
            Arc::clone(&queue),
            Arc::new(VramMutex::new(14.4)),
            crate::engine::MediaEngineSink::new(settings),
        );
        let result = worker.step().await.expect("step");
        let Step::Failed { error, .. } = result else {
            panic!("unexpected result {result:?}")
        };
        assert!(error.contains("REWORK"), "{error}");
        assert_ne!(queue.find(&id).expect("job").status, "done");
    }

    #[tokio::test]
    #[ignore = "Full local Qwen, ACE-Step, Remotion queue. Requires AIS_AUDIO_ROOT."]
    async fn isolated_ais_local_queue() {
        let root = std::env::var("AIS_AUDIO_ROOT").expect("AIS_AUDIO_ROOT");
        assert!(std::path::Path::new(&root).is_absolute());
        render_example(true, Some(root)).await;
    }

    async fn render_example(studio: bool, local: Option<String>) {
        let queue = tmp_queue("remotion");
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/motion-ru/checks")
            .canonicalize()
            .expect("checks");
        let mut ad = job();
        ad.recipe.engine = studio_core::Engine::Film;
        ad.recipe.key = "ad".into();
        ad.recipe.kind = studio_core::Kind::Videos;
        let mut settings = studio_core::Settings::load(&base.join("isolated-settings.json"));
        let is_local = local.is_some();
        let output = if let Some(root) = local {
            settings.ai_root = root;
            settings.output_root()
        } else {
            base.clone()
        };
        ad.output_root = Some(output.to_string_lossy().to_string());
        ad.topic = "АИС".into();
        ad.idea = if studio {
            ad.topic = "AIS".into();
            if is_local {
                match std::env::var("AIS_LOCAL_STAGING") {
                    Ok(choice) => format!("+ais-local\n{choice}"),
                    Err(_) => "+ais-local".into(),
                }
            } else {
                "+ais".into()
            }
        } else {
            "+reference\nЧто создадим сегодня?\nИдеи|Эскиз|Сценарий|Встреча|Образы|Срок\nОт идеи до кадра".into()
        };
        let id = queue
            .add(
                Some(ad),
                "raw".into(),
                json!({}),
                "preview".into(),
                true,
                "2026-12-18T00:00:00".into(),
            )
            .expect("fixture")
            .id;
        let worker = Worker::new(
            Arc::clone(&queue),
            Arc::new(VramMutex::new(14.4)),
            crate::engine::MediaEngineSink::new(settings),
        );
        let result = worker.step().await.expect("step");
        let Step::Done { files, .. } = result else {
            panic!("render failed: {result:?}")
        };
        assert_eq!(queue.find(&id).expect("item").status, "done");
        assert_eq!(files.len(), 1);
        assert!(files[0].is_file());
        println!("Preview {}", files[0].display());
        if is_local {
            let folder = files[0].parent().expect("job folder");
            for name in [
                "audio/voice.json",
                "audio/song.wav",
                "audio/voice.wav",
                "audio/ace.jsonl",
                "brief/director.json",
                "audio-check.json",
                "measurements.log",
                "geometry.json",
            ] {
                assert!(folder.join(name).is_file(), "missing {name}");
            }
            let report: serde_json::Value = serde_json::from_slice(
                &std::fs::read(folder.join("review-status.json")).expect("geometry review"),
            )
            .expect("review");
            assert_eq!(report["status"], "UNREVIEWED", "{report}");
        }
    }

    fn add(queue: &JobQueue, with_job: bool) -> String {
        queue
            .add(
                if with_job { Some(job()) } else { None },
                "raw".to_string(),
                json!({}),
                "тест".to_string(),
                true,
                "2026-12-10T00:00:00".to_string(),
            )
            .expect("постановка")
            .id
    }

    #[test]
    fn queue_owner_cannot_be_duplicated() {
        let path =
            std::env::temp_dir().join(format!("ais-remotion-lease-{}.json", std::process::id()));
        let first = claim_queue(&path).expect("first worker");
        assert!(claim_queue(&path).is_err());
        drop(first);
        assert!(claim_queue(&path).is_ok());
    }

    #[test]
    fn spawn_loop_runs_auto_item_to_done() {
        // Цикл демона (spawn_loop_with + FakeSink): auto-задача выполняется без ▶,
        // очередь доходит до done с файлами (C# QueueWorker, Program.cs:336-345).
        let queue = tmp_queue("loop");
        // Каталог tmp_queue: та же формула имени (queue_file() у JobQueue нет — путь из Settings).
        let dir =
            std::env::temp_dir().join(format!("studio-api-worker-{}-loop", std::process::id()));
        std::fs::write(
            dir.join("settings.json"),
            format!(
                "{{ \"AiRoot\": \"{}\" }}",
                dir.to_string_lossy().replace('\\', "/")
            ),
        )
        .expect("settings.json");
        let settings = studio_core::Settings::load(&dir.join("settings.json"));
        let facade = Arc::new(crate::read::ReadFacade::open(settings, Arc::clone(&queue)));
        let id = add(&queue, true);
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: false,
            files: vec![PathBuf::from("out.png")],
        };
        let _handle = spawn_loop_with(Arc::clone(&facade), sink, None);
        let mut status = String::new();
        for _ in 0..50 {
            if let Some(item) = queue.find(&id) {
                status = item.status;
                if status == "done" {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert_eq!(status, "done", "цикл не довёл auto-задачу до done за 5 с");
        let item = queue.find(&id).expect("элемент");
        assert!(
            item.files.iter().any(|f| f.ends_with("out.png")),
            "файлы результата в элементе: {:?}",
            item.files
        );
    }

    #[tokio::test]
    async fn idle_when_queue_empty() {
        let queue = tmp_queue("idle");
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: false,
            files: Vec::new(),
        };
        let worker = Worker::new(Arc::clone(&queue), Arc::new(VramMutex::new(14.4)), sink);
        assert_eq!(worker.step().await.expect("шаг"), Step::Idle);
    }

    #[tokio::test]
    async fn done_records_files_in_queue_item() {
        let queue = tmp_queue("done");
        let id = add(&queue, true);
        let file = PathBuf::from(r"D:\AI\output\Images\тест\clip.png");
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: false,
            files: vec![file.clone()],
        };
        let worker = Worker::new(Arc::clone(&queue), Arc::new(VramMutex::new(14.4)), sink);
        let step = worker.step().await.expect("шаг");
        assert_eq!(
            step,
            Step::Done {
                id: id.clone(),
                files: vec![file.clone()]
            }
        );
        let it = queue.find(&id).expect("элемент найден");
        assert_eq!(it.status, "done", "статус done (Queue.cs:196–206)");
        assert_eq!(it.files, vec![file.to_string_lossy().into_owned()]);
        assert!(it.finished.is_some(), "время завершения записано");
        assert_eq!(worker.step().await.expect("шаг 2"), Step::Idle);
    }

    #[tokio::test]
    async fn stop_now_interrupts_long_run() {
        // free_pc на уровне воркера (C# Live.Cancel): долгий sink прерывается
        // токеном за секунды, а не за минуту; задача — error с текстом останова.
        let queue = tmp_queue("stopnow");
        let id = add(&queue, true);
        let started = Arc::new(AtomicBool::new(false));
        let worker = Arc::new(Worker::new(
            Arc::clone(&queue),
            Arc::new(VramMutex::new(14.4)),
            LongSink {
                started: Arc::clone(&started),
            },
        ));
        assert!(!worker.stop_now(), "идлещему воркеру останавливать нечего");
        let running = Arc::clone(&worker);
        let handle = tokio::spawn(async move { running.step().await });
        wait_started(&started).await;
        assert!(worker.stop_now(), "прогон идет — токен отменён");
        let step = tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("шаг завершается по отмене, а не по сну sink")
            .expect("поток шага")
            .expect("шаг");
        assert_eq!(
            step,
            Step::Failed {
                id: id.clone(),
                error: STOPPED_ERROR.to_string()
            }
        );
        let it = queue.find(&id).expect("элемент найден");
        assert_eq!(it.status, "error");
        assert_eq!(it.error.as_deref(), Some(STOPPED_ERROR));
        assert!(!worker.stop_now(), "после финиша слот токена пуст");
    }

    #[tokio::test]
    async fn budget_deadline_interrupts_long_run() {
        // Бюджет задачи (F9): maxSeconds=1, sink сам не завершается - по дедлайну
        // задача останавливается с BUDGET_ERROR, а не висит до снятия процесса.
        let queue = tmp_queue("budget");
        let id = queue
            .add(
                Some(job()),
                "raw".to_string(),
                json!({"maxSeconds": 1}),
                "тест".to_string(),
                true,
                "2026-12-10T00:00:00".to_string(),
            )
            .expect("постановка")
            .id;
        let started = Arc::new(AtomicBool::new(false));
        let worker = Worker::new(
            Arc::clone(&queue),
            Arc::new(VramMutex::new(14.4)),
            LongSink {
                started: Arc::clone(&started),
            },
        );
        let step = tokio::time::timeout(std::time::Duration::from_secs(6), worker.step())
            .await
            .expect("шаг завершается по бюджету, а не по сну sink")
            .expect("шаг");
        assert_eq!(
            step,
            Step::Failed {
                id: id.clone(),
                error: BUDGET_ERROR.to_string()
            }
        );
        let it = queue.find(&id).expect("элемент найден");
        assert_eq!(it.status, "error");
        assert_eq!(it.error.as_deref(), Some(BUDGET_ERROR));
    }

    /// Sink с заданным расходом токенов (проверка бюджета по токенам).
    struct TokenSink {
        tokens: (u64, u64),
    }

    impl EngineSink for TokenSink {
        fn run<'a>(
            &'a self,
            _job: &'a BuiltJob,
            _mode: &'a str,
            _progress: &'a (dyn Fn(i64, &str, f64) + Sync),
        ) -> impl Future<Output = Result<SinkOutput, String>> + 'a {
            std::future::ready(Ok(SinkOutput {
                tokens_in: self.tokens.0,
                tokens_out: self.tokens.1,
                ..SinkOutput::default()
            }))
        }
    }

    #[tokio::test]
    async fn token_budget_exceeded_is_error_not_done() {
        // Бюджет по токенам (F9): факт от sink сверх потолка - error, а не done.
        let queue = tmp_queue("budget-tokens");
        let id = queue
            .add(
                Some(job()),
                "raw".to_string(),
                json!({"maxTokens": 100}),
                "тест".to_string(),
                true,
                "2026-12-10T00:00:00".to_string(),
            )
            .expect("постановка")
            .id;
        let worker = Worker::new(
            Arc::clone(&queue),
            Arc::new(VramMutex::new(14.4)),
            TokenSink { tokens: (80, 50) },
        );
        let step = worker.step().await.expect("шаг");
        let Step::Failed { error, .. } = step else {
            panic!("перерасход должен быть error, а не {step:?}");
        };
        assert!(error.contains("токены"), "{error}");
        let it = queue.find(&id).expect("элемент");
        assert_eq!(it.status, "error");
        assert!(it.error.unwrap_or_default().contains("токены"));
    }

    #[tokio::test]
    async fn token_budget_within_limit_is_done() {
        let queue = tmp_queue("budget-tokens-ok");
        queue
            .add(
                Some(job()),
                "raw".to_string(),
                json!({"maxTokens": 100}),
                "тест".to_string(),
                true,
                "2026-12-10T00:00:00".to_string(),
            )
            .expect("постановка");
        let worker = Worker::new(
            Arc::clone(&queue),
            Arc::new(VramMutex::new(14.4)),
            TokenSink { tokens: (60, 30) },
        );
        assert!(matches!(
            worker.step().await.expect("шаг"),
            Step::Done { .. }
        ));
    }

    #[tokio::test]
    async fn facade_stop_now_interrupts_long_run() {
        // Путь free_pc целиком до HTTP/MCP: воркер в потоке цикла демона, отмена
        // приходит через токен, зарегистрированный воркером в фасаде.
        let dir = std::env::temp_dir().join(format!(
            "studio-api-worker-stopfacade-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(dir.join("data")).expect("каталог app");
        let ai_root = dir.to_string_lossy().replace('\\', "/");
        std::fs::write(
            dir.join("settings.json"),
            format!("{{ \"AiRoot\": \"{ai_root}\" }}"),
        )
        .expect("settings.json");
        let settings = studio_core::Settings::load(&dir.join("settings.json"));
        let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
        let facade = Arc::new(crate::read::ReadFacade::open(settings, Arc::clone(&queue)));
        let id = add(&queue, true);
        let started = Arc::new(AtomicBool::new(false));
        let worker = Arc::new(
            Worker::new(
                Arc::clone(&queue),
                Arc::new(VramMutex::new(14.4)),
                LongSink {
                    started: Arc::clone(&started),
                },
            )
            .with_facade(Arc::clone(&facade)),
        );
        assert_eq!(
            facade.stop_now(),
            None,
            "прогона нет — останавливать нечего"
        );
        let running = Arc::clone(&worker);
        let handle = tokio::spawn(async move { running.step().await });
        wait_started(&started).await;
        assert_eq!(
            facade.stop_now(),
            Some(id.clone()),
            "фасад отменил токен воркера по id идущей задачи"
        );
        let step = tokio::time::timeout(std::time::Duration::from_secs(5), handle)
            .await
            .expect("шаг завершается по отмене через фасад")
            .expect("поток шага")
            .expect("шаг");
        assert!(matches!(step, Step::Failed { .. }), "останов: {step:?}");
        assert_eq!(facade.stop_now(), None, "слот фасада очищен шагом");
    }

    #[tokio::test]
    async fn engine_failure_becomes_error_card() {
        let queue = tmp_queue("fail");
        let id = add(&queue, true);
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: true,
            files: Vec::new(),
        };
        let worker = Worker::new(Arc::clone(&queue), Arc::new(VramMutex::new(14.4)), sink);
        let step = worker.step().await.expect("шаг");
        assert_eq!(
            step,
            Step::Failed {
                id: id.clone(),
                error: "CUDA out of memory".to_string()
            }
        );
        let it = queue.find(&id).expect("элемент найден");
        assert_eq!(it.status, "error");
        assert_eq!(it.error.as_deref(), Some("CUDA out of memory"));
    }

    #[tokio::test]
    async fn telemetry_written_for_done_and_failed_steps() {
        // C# Telemetry.Write: прогон — файл runs/*.json; сбой — с kind.
        let queue = tmp_queue("telemetry");
        let id = add(&queue, true);
        let dir = std::env::temp_dir().join(format!("studio-api-runs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: false,
            files: vec![PathBuf::from("clip.png")],
        };
        let worker = Worker::new(Arc::clone(&queue), Arc::new(VramMutex::new(14.4)), sink)
            .with_runs_dir(dir.clone());
        let _ = worker.step().await.expect("шаг");
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("runs создан")
            .flatten()
            .collect();
        assert_eq!(entries.len(), 1, "один файл прогона");
        let rec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(entries[0].path()).expect("запись"))
                .expect("валидный json");
        assert_eq!(rec["ok"], json!(true));
        assert_eq!(rec["topic"], json!("тест"));
        assert!(rec.get("kind").is_none());
        let _ = id;
    }

    #[tokio::test]
    async fn telemetry_failure_carries_kind() {
        let queue = tmp_queue("telemetry-fail");
        let _id = add(&queue, true);
        let dir = std::env::temp_dir().join(format!("studio-api-runs-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: true,
            files: Vec::new(),
        };
        let worker = Worker::new(Arc::clone(&queue), Arc::new(VramMutex::new(14.4)), sink)
            .with_runs_dir(dir.clone());
        let _ = worker.step().await.expect("шаг");
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .expect("runs создан")
            .flatten()
            .collect();
        assert_eq!(entries.len(), 1);
        let rec: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(entries[0].path()).expect("запись"))
                .expect("валидный json");
        assert_eq!(rec["ok"], json!(false));
        assert_eq!(rec["kind"], json!("oom"), "CUDA out of memory → oom (Kind)");
    }

    /// Sink-двойник, запоминающий идею задачи (для проверки перечитывания).
    struct CaptureSink {
        ideas: Arc<std::sync::Mutex<Vec<String>>>,
    }

    impl EngineSink for CaptureSink {
        fn run<'a>(
            &'a self,
            job: &'a BuiltJob,
            _mode: &'a str,
            _progress: &'a (dyn Fn(i64, &str, f64) + Sync),
        ) -> impl Future<Output = Result<SinkOutput, String>> + 'a {
            self.ideas
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(job.idea.clone());
            std::future::ready(Ok(SinkOutput::default()))
        }
    }

    #[tokio::test]
    async fn film_step_rereads_document_at_start() {
        // Program.cs:379: doc.md читается заново на ▶ — правки после постановки
        // подхватываются без перезапуска.
        let dir = std::env::temp_dir().join(format!(
            "studio-api-film-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(dir.join("data")).expect("каталог app");
        let ai_root = dir.to_string_lossy().replace('\\', "/");
        std::fs::write(
            dir.join("settings.json"),
            format!("{{ \"AiRoot\": \"{ai_root}\" }}"),
        )
        .expect("settings.json");
        std::fs::write(
            dir.join("data").join("recipes.json"),
            r#"[{ "key": "lesson", "engine": "film", "kind": "Text", "title": "Урок" }]"#,
        )
        .expect("recipes.json");
        let doc = dir.join("doc.md");
        std::fs::write(&doc, "первая версия текста урока достаточно длинная").expect("doc v1");
        let settings = studio_core::Settings::load(&dir.join("settings.json"));
        let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
        let facade = Arc::new(crate::read::ReadFacade::open(
            settings.clone(),
            Arc::clone(&queue),
        ));
        let mut payload = serde_json::Map::new();
        payload.insert("recipe".to_owned(), serde_json::json!("lesson"));
        payload.insert("topic".to_owned(), serde_json::json!("Урок"));
        payload.insert("name".to_owned(), serde_json::json!("Раздел/Урок"));
        payload.insert(
            "textFile".to_owned(),
            serde_json::json!(doc.to_string_lossy()),
        );
        facade.enqueue(&payload).expect("постановка урока");
        // Правка после постановки — шаг ▶ обязан увидеть новую версию.
        std::fs::write(&doc, "вторая версия текста урока тоже достаточно длинная").expect("doc v2");
        let ideas = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = CaptureSink {
            ideas: Arc::clone(&ideas),
        };
        let worker = Worker::new(queue, Arc::new(VramMutex::new(14.4)), sink).with_facade(facade);
        let step = worker.step().await.expect("шаг");
        assert!(matches!(step, Step::Done { .. }), "шаг выполнен: {step:?}");
        let seen = ideas
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(seen.len(), 1);
        assert!(
            seen[0].contains("вторая версия"),
            "перечитана свежая версия doc.md: {}",
            seen[0]
        );
    }

    #[tokio::test]
    async fn item_without_plan_is_not_left_waiting() {
        let queue = tmp_queue("noplan");
        let id = add(&queue, false);
        let sink = FakeSink {
            calls: AtomicUsize::new(0),
            fail: false,
            files: Vec::new(),
        };
        let worker = Worker::new(Arc::clone(&queue), Arc::new(VramMutex::new(14.4)), sink);
        let step = worker.step().await.expect("шаг");
        assert!(
            matches!(step, Step::Failed { .. }),
            "без плана — карточка ошибки, получено {step:?}"
        );
        let it = queue.find(&id).expect("элемент найден");
        assert_eq!(it.status, "error", "не висит «ждущей»");
    }
}
