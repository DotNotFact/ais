//! Клиент `ComfyUI`: POST `/prompt`, прогресс по WebSocket, выгрузка моделей, чужие задачи
//! в очереди (Comfy.cs, 383 строки; parity-map:100).
//!
//! Движок не запускается и не перезапускается: `EnsureStartedAsync` (Comfy.cs:44–85 —
//! старт процесса `ComfyUI`) — правило 2 (движки только через очередь) и волна studio-proc.
//! Повтор прогона после внешнего сбоя (Comfy.cs:160–172) портирован БЕЗ этапа подъёма
//! процесса: `free` → задержка → повтор (отклонение задокументировано в отчёте фазы 4).
//!
//! Генерационная матрица (N независимых JSON-объектов, уникальный seed, N отдельных
//! POST /prompt — Program.cs:755–797) — уровень очереди/воркера: адаптер отправляет ОДИН
//! граф на один POST `/prompt` (parity-map:135–136).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::config::MediaConfig;
use crate::http::{HttpClient, HttpError};
use crate::ws::{self, WsEvent};

/// Состояние выполнения для прогресс-бара (C# Comfy.cs:12 `record ComfyProgress`).
#[derive(Debug, Clone, PartialEq)]
pub struct ComfyProgress {
    pub stage: String,
    pub percent: f64,
    pub step: i64,
    pub steps: i64,
    pub nodes_done: usize,
    pub nodes_total: usize,
}

/// Ошибки адаптера `ComfyUI`. Тексты — дословно C# (якоря в комментариях вариантов).
#[derive(Debug, Error)]
pub enum ComfyError {
    /// C#: «`ComfyUI` отверг воркфлоу: …» (Comfy.cs:199; текст урезан до 1500 символов).
    #[error("ComfyUI отверг воркфлоу: {0}")]
    WorkflowRejected(String),
    /// C#: «Ошибка в `ComfyUI`: …» (Comfy.cs:318 — нода упала по своей вине; ≤ 800 символов).
    #[error("Ошибка в ComfyUI: {0}")]
    EngineError(String),
    /// C#: `OperationCanceledException("Остановлено")` на кадре `execution_interrupted`
    /// (Comfy.cs:291).
    #[error("Остановлено")]
    Interrupted,
    /// Отмена владельцем (C#: `OperationCanceledException` из токена — Comfy.cs:256,298).
    #[error("отменено владельцем")]
    Cancelled,
    /// Watchdog тишины: C# `$"ComfyUI молчал {SilenceLimit.TotalMinutes:0} мин без
    /// сообщений — прогон зависший"` (Comfy.cs:261).
    #[error("ComfyUI молчал {0} мин без сообщений — прогон зависший")]
    Silence(u64),
    /// C#: «`ComfyUI` оборвал связь (упал или его закрыли) — см. app\logs\comfyui.log»
    /// (Comfy.cs:324).
    #[error("ComfyUI оборвал связь (упал или его закрыли) — см. app\\logs\\comfyui.log")]
    ConnectionLost,
    /// C#: «`ComfyUI` закончил, но файлов результата нет» (Comfy.cs:328).
    #[error("ComfyUI закончил, но файлов результата нет")]
    NoOutputs,
    /// Ответ не разобран (нет `prompt_id`, не-JSON и т.п.) — в C# это падение NRE/JsonException.
    #[error("ответ ComfyUI не разобран: {0}")]
    BadResponse(String),
    /// Транспортная ошибка (соединение, таймаут, разбор).
    #[error(transparent)]
    Http(#[from] HttpError),
    /// Ошибка WebSocket-соединения/рукопожатия (Comfy.cs:186–189).
    #[error(transparent)]
    Ws(#[from] crate::ws::WsError),
    /// Файловая операция (`PutInput` — копирование в ComfyUI\input).
    #[error("ошибка файловой системы: {0}")]
    Io(#[from] std::io::Error),
}

impl ComfyError {
    /// Повторить прогон имеет смысл при внешнем сбое (C# `RetryableException`, Comfy.cs:177–183:
    /// WebSocket/Socket/IO/timeout и `HttpRequestException` без ответа или 5xx — да; 4xx
    /// (reject) и ошибки ноды (node) — нет; `OperationCanceledException` — никогда, Comfy.cs:164).
    /// Для текстовых вариантов — по [`telemetry_kind`] (Telemetry.cs:14–33: retryable =
    /// oom | disconnected | timeout).
    fn retryable(&self) -> bool {
        match self {
            ComfyError::WorkflowRejected(_)
            | ComfyError::NoOutputs
            | ComfyError::Interrupted
            | ComfyError::Cancelled
            | ComfyError::BadResponse(_)
            | ComfyError::Io(_) => false,
            ComfyError::EngineError(msg) => {
                matches!(telemetry_kind(msg), "oom" | "disconnected" | "timeout")
            }
            ComfyError::Silence(_) | ComfyError::ConnectionLost => true,
            ComfyError::Http(e) => matches!(
                e,
                HttpError::Connect(_) | HttpError::Timeout(_) | HttpError::Io(_)
            ),
            // WS-рукопожатие/соединение (C# WebSocketException → retryable), кроме отмены
            ComfyError::Ws(e) => !matches!(e, crate::ws::WsError::Cancelled),
        }
    }
}

/// Вид сбоя по тексту (Telemetry.cs:14–30 — дословно, порядок проверок важен). Полный порт
/// Telemetry — studio-core (parity-map:117); здесь только проверка «повторить ли» (Comfy.cs:181).
fn telemetry_kind(msg: &str) -> &'static str {
    let m = msg.to_lowercase();
    if m.contains("out of memory")
        || m.contains("allocation on device")
        || m.contains("memory allocation")
        || m.contains("не хватило памяти")
    {
        "oom"
    } else if m.contains("оборвал связь")
        || m.contains("websocket")
        || m.contains("connection reset")
        || m.contains("connection refused")
        || m.contains("соединение")
        || m.contains("завершился с ошибкой")
    {
        "disconnected"
    } else if m.contains("отверг воркфлоу")
        || m.contains("value not in list")
        || m.contains("required input is missing")
        || m.contains("return type mismatch")
        || m.contains("validation")
    {
        "reject"
    } else if m.contains("ошибка в comfyui") || m.contains("cuda error") || m.contains("hip error")
    {
        "node"
    } else if m.contains("нет места") || m.contains("disk") || m.contains("диск") {
        "disk"
    } else if m.contains("ollama")
        || m.contains("переписчик")
        || m.contains("claude")
        || m.contains("модель не")
    {
        "llm"
    } else if m.contains("ffmpeg") {
        "ffmpeg"
    } else if m.contains("blender") {
        "blender"
    } else if m.contains("timeout")
        || m.contains("timed out")
        || m.contains("время ожидания")
        || m.contains("завис")
    {
        "timeout"
    } else {
        "other"
    }
}

/// Клиент `ComfyUI` (Comfy.cs:18). Один экземпляр — один `client_id` (Comfy.cs:21).
pub struct ComfyClient {
    http: HttpClient,
    client_id: String,
    /// `ComfyRoot` — корень для путей результата (`output\<subfolder>\<file>`, Comfy.cs:376).
    comfy_root: PathBuf,
    cfg: MediaConfig,
    /// Пик видеопамяти последнего прогона, ГБ (0 — `ComfyUI` не отдал /`system_stats`) —
    /// C# `PeakVramGb` (Comfy.cs:152). Хранится как биты f64 (атомарно).
    peak_vram_gb: Arc<AtomicU64>,
    /// Всего видеопамяти, ГБ (C# `VramTotalGb`, Comfy.cs:153).
    vram_total_gb: Arc<AtomicU64>,
}

impl ComfyClient {
    /// Адрес — `Settings::comfy_url` (C# Settings.cs:10: `http://127.0.0.1:8188`).
    ///
    /// # Errors
    ///
    /// [`HttpError::BadUrl`] — адрес не разобран.
    pub fn new(settings: &studio_core::Settings, cfg: MediaConfig) -> Result<Self, HttpError> {
        Ok(Self {
            http: HttpClient::from_url(&settings.comfy_url)?,
            client_id: format!("aistudio-{}", random_hex8()),
            comfy_root: settings.comfy_root(),
            cfg,
            peak_vram_gb: Arc::new(AtomicU64::new(0f64.to_bits())),
            vram_total_gb: Arc::new(AtomicU64::new(0f64.to_bits())),
        })
    }

    /// `client_id` задачи в очереди `ComfyUI` (C# Comfy.cs:21: «aistudio-» + 8 hex).
    #[must_use]
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// Пик видеопамяти последнего прогона, ГБ (C# `PeakVramGb`, Comfy.cs:151–152).
    #[must_use]
    pub fn peak_vram_gb(&self) -> f64 {
        f64::from_bits(self.peak_vram_gb.load(Ordering::Relaxed))
    }

    /// Всего видеопамяти, ГБ (C# `VramTotalGb`, Comfy.cs:153).
    #[must_use]
    pub fn vram_total_gb(&self) -> f64 {
        f64::from_bits(self.vram_total_gb.load(Ordering::Relaxed))
    }

    /// `ComfyUI` жив? (C# `AliveAsync`, Comfy.cs:30–34: GET `/system_stats`, 800 мс, catch → false).
    pub async fn alive(&self, cancel: &CancellationToken) -> bool {
        matches!(
            self.http
                .get(
                    "/system_stats",
                    Duration::from_millis(self.cfg.comfy_alive_timeout_ms),
                    cancel
                )
                .await,
            Ok(r) if r.is_success()
        )
    }

    /// Снимок `object_info` (C# `ObjectInfoAsync`, Comfy.cs:87–94). Кэш на диск
    /// (`app\logs\object_info.json`) — запись на диска вне адаптера (граница I/O, как
    /// `FileTexts` в `build_job.rs`); вызывающая сторона сохраняет текст сама.
    ///
    /// # Errors
    ///
    /// [`ComfyError`] — соединение/таймаут/не-JSON.
    pub async fn object_info(&self, cancel: &CancellationToken) -> Result<Value, ComfyError> {
        let r = self
            .http
            .get(
                "/object_info",
                Duration::from_secs(self.cfg.comfy_http_timeout_s),
                cancel,
            )
            .await?;
        Ok(r.json()?)
    }

    /// Картинку пользователя — в `ComfyUI\input` (C# `PutInput`, Comfy.cs:97–109):
    /// имя с меткой размера и даты (`aistudio_{len:x}_{ticks:x}{ext}`) — чужой файл с тем же
    /// именем не затрётся; если файл уже лежит в `input` — возвращается его имя без копирования.
    ///
    /// # Errors
    ///
    /// [`ComfyError::Io`] — чтение/копирование не удалось.
    pub fn put_input(&self, path: &Path) -> Result<String, ComfyError> {
        let input_dir = self.comfy_root.join("input");
        let src = std::path::absolute(path)?; // C# Path.GetFullPath (lexically)
        let parent = src
            .parent()
            .map(|p| p.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let input_canon = input_dir.to_string_lossy().to_lowercase();
        if parent == input_canon {
            // уже лежит в input
            return Ok(src
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default());
        }
        let fi = std::fs::metadata(&src)?;
        let modified = fi
            .modified()
            .map(|t| t.duration_since(std::time::SystemTime::UNIX_EPOCH))
            .ok()
            .and_then(Result::ok);
        // Windows ticks (100 нс от 0001-01-01) — C# LastWriteTimeUtc.Ticks.
        // Баг-хант 10.12.2026: `as_secs()` отбрасывал дробную часть секунды → тики с
        // секундным разрешением, тогда как C# Ticks — 100нс; два входа с одинаковой
        // длиной и mtime в пределах секунды дали бы одно имя (коллизия/перезапись).
        // subsec_nanos()/100 — 100нс-единицы внутри секунды (полный паритет Ticks).
        let ticks: u128 = modified.map_or(0, |d| {
            u128::from(d.as_secs()) * 10_000_000
                + u128::from(d.subsec_nanos()) / 100
                + 116_444_736_000_000_000
        });
        let ext = src
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let name = format!("aistudio_{:x}_{:x}{ext}", fi.len(), ticks);
        std::fs::create_dir_all(&input_dir)?;
        std::fs::copy(&src, input_dir.join(&name))?;
        Ok(name)
    }

    /// Чужие задачи в очереди `ComfyUI` (не от AI Studio). `None` — `ComfyUI` не отвечает
    /// (C# `ForeignQueuedAsync`, Comfy.cs:113–128: GET `/queue` 1500 мс; элемент —
    /// `[номер, prompt_id, промпт, extra_data, outputs]`, `client_id` в `a[3]`; не `starts_with`
    /// «aistudio-» (или нет) — чужая).
    pub async fn foreign_queued(&self, cancel: &CancellationToken) -> Option<u32> {
        let q = self
            .http
            .get(
                "/queue",
                Duration::from_millis(self.cfg.comfy_queue_timeout_ms),
                cancel,
            )
            .await
            .ok()?
            .json()
            .ok()?;
        let mut n = 0u32;
        for part in ["queue_running", "queue_pending"] {
            if let Some(arr) = q.get(part).and_then(Value::as_array) {
                for e in arr {
                    let cid = e.as_array().and_then(|a| {
                        if a.len() > 3 {
                            a[3].get("client_id").and_then(Value::as_str)
                        } else {
                            None
                        }
                    });
                    if cid.is_none_or(|c| !c.starts_with("aistudio-")) {
                        n += 1;
                    }
                }
            }
        }
        Some(n)
    }

    /// Прервать только эту задачу (C# `InterruptAsync`, Comfy.cs:130–133; ошибки глушатся).
    ///
    /// Без cancellation-токена — как в C#: очистка должна уйти в `ComfyUI`, даже если
    /// владелец уже отменил прогон (Comfy.cs:301 — `InterruptAsync(promptId)` без ct).
    pub async fn interrupt(&self, prompt_id: &str) {
        let body = json!({ "prompt_id": prompt_id });
        let _ = self
            .http
            .post_json(
                "/interrupt",
                &body,
                Duration::from_secs(self.cfg.comfy_http_timeout_s),
                &CancellationToken::new(),
            )
            .await;
    }

    /// Убрать задачу из очереди `ComfyUI` (C# `DeleteFromQueueAsync`, Comfy.cs:135–138).
    /// Без ct — см. [`interrupt`](Self::interrupt).
    pub async fn delete_from_queue(&self, prompt_id: &str) {
        let body = json!({ "delete": [prompt_id] });
        let _ = self
            .http
            .post_json(
                "/queue",
                &body,
                Duration::from_secs(self.cfg.comfy_http_timeout_s),
                &CancellationToken::new(),
            )
            .await;
    }

    /// Выгрузить модели из видеопамяти (процесс остаётся) — C# `FreeAsync`, Comfy.cs:141–144:
    /// POST `/free` `{unload_models: true, free_memory: true}`; ошибки глушатся. Вызывается
    /// перед озвучкой (Program.cs:744), между стадиями 3D (Program.cs:858,874), перед судьёй
    /// (Program.cs:933) и в `FreeAll` (Program.cs:1208–1212). Без ct — см. [`interrupt`](Self::interrupt).
    pub async fn free(&self) {
        let body = json!({ "unload_models": true, "free_memory": true });
        let _ = self
            .http
            .post_json(
                "/free",
                &body,
                Duration::from_secs(self.cfg.comfy_http_timeout_s),
                &CancellationToken::new(),
            )
            .await;
    }

    /// Наш промпт всё ещё в очереди `ComfyUI` (впереди чужая задача)? Тишина при этом — не
    /// зависание (C# `QueuedAsync`, Comfy.cs:336–351): 3 попытки GET `/queue` по 1500 мс,
    /// задержка 500 мс; если не удалось ни разу — «считаем, что в очереди» (лучше подождать).
    ///
    /// # Errors
    ///
    /// [`ComfyError::Cancelled`] — отмена на задержке (C#: `Task.Delay(500, ct)`).
    pub async fn queued(
        &self,
        prompt_id: &str,
        cancel: &CancellationToken,
    ) -> Result<bool, ComfyError> {
        for _ in 0..self.cfg.comfy_queued_attempts {
            let outcome = self
                .http
                .get(
                    "/queue",
                    Duration::from_millis(self.cfg.comfy_queue_timeout_ms),
                    cancel,
                )
                .await
                .and_then(|r| r.json())
                .ok();
            if let Some(q) = outcome {
                let pending = q.get("queue_pending").and_then(Value::as_array);
                return Ok(pending.is_some_and(|arr| {
                    arr.iter().any(|e| {
                        e.as_array()
                            .is_some_and(|a| a.len() > 1 && a[1].as_str() == Some(prompt_id))
                    })
                }));
            }
            sleep_cancel(self.cfg.comfy_queued_delay_ms, cancel).await?;
        }
        Ok(true)
    }

    /// Пути готовых файлов в `ComfyUI\output` (C# `OutputsAsync`, Comfy.cs:353–380):
    /// опрос `/history/<id>` (до 120 попыток, 5000 мс на запрос, 500 мс между), файлы —
    /// из `outputs.<нода>.<канал>[]`: `filename` обязателен, `type == "temp"` — пропуск,
    /// `subfolder` — часть пути; дубликаты отбрасываются (Distinct).
    ///
    /// # Errors
    ///
    /// [`ComfyError::Cancelled`] — отмена на задержке опроса.
    pub async fn outputs(
        &self,
        prompt_id: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<PathBuf>, ComfyError> {
        let mut entry: Option<Value> = None;
        for _ in 0..self.cfg.comfy_outputs_attempts {
            let got = self
                .http
                .get(
                    &format!("/history/{prompt_id}"),
                    Duration::from_millis(self.cfg.comfy_outputs_timeout_ms),
                    cancel,
                )
                .await
                .ok()
                .and_then(|r| r.json().ok())
                .and_then(|h| h.get(prompt_id).cloned());
            if got.is_some() {
                entry = got;
                break;
            }
            // C# L365: entry null — опрос через 500 мс (в т.ч. после последней попытки)
            sleep_cancel(self.cfg.comfy_outputs_delay_ms, cancel).await?;
        }
        let mut files: Vec<PathBuf> = Vec::new();
        if let Some(e) = entry {
            if let Some(outputs) = e.get("outputs").and_then(Value::as_object) {
                for node_out in outputs.values() {
                    if let Some(channels) = node_out.as_object() {
                        for arr in channels.values() {
                            let Some(arr) = arr.as_array() else { continue };
                            for f in arr {
                                let Some(f) = f.as_object() else { continue };
                                let Some(filename) = f.get("filename").and_then(Value::as_str)
                                else {
                                    continue;
                                };
                                if f.get("type").and_then(Value::as_str) == Some("temp") {
                                    continue; // у SaveVideo рядом лежит "animated": [true]
                                }
                                let sub = f
                                    .get("subfolder")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default();
                                let p = if sub.is_empty() {
                                    self.comfy_root.join("output").join(filename)
                                } else {
                                    self.comfy_root.join("output").join(sub).join(filename)
                                };
                                if !files.contains(&p) {
                                    files.push(p);
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(files)
    }

    /// Отправить один граф — POST `/prompt` (часть C# `RunOnceAsync`, Comfy.cs:191–200):
    /// тело `{prompt, client_id, extra_data:{extra_pnginfo:{workflow}}}`; uiGraph уходит в
    /// `extra_pnginfo` — задачу видно в очереди `ComfyUI`, граф вшит в результат. Возвращает
    /// `prompt_id`.
    ///
    /// # Errors
    ///
    /// [`ComfyError::WorkflowRejected`] — воркфлоу отвергнут (не-2xx, Comfy.cs:199).
    pub async fn submit_prompt(
        &self,
        api: &Value,
        ui_graph: &Value,
        cancel: &CancellationToken,
    ) -> Result<String, ComfyError> {
        let body = json!({
            "prompt": api,
            "client_id": self.client_id,
            "extra_data": { "extra_pnginfo": { "workflow": ui_graph } },
        });
        let resp = self
            .http
            .post_json(
                "/prompt",
                &body,
                Duration::from_secs(self.cfg.comfy_http_timeout_s),
                cancel,
            )
            .await?;
        if !resp.is_success() {
            return Err(ComfyError::WorkflowRejected(shorten(
                &resp.text(),
                self.cfg.comfy_reject_shorten,
            )));
        }
        let v = resp.json()?;
        v.get("prompt_id")
            .and_then(Value::as_str)
            .map(String::from)
            .ok_or_else(|| ComfyError::BadResponse("нет prompt_id в ответе".to_string()))
    }

    /// Прогон с одним повтором (C# `RunAsync`, Comfy.cs:160–172): не хватило памяти / связь
    /// оборвалась / завис — выгрузка и повтор один раз; ошибки параметров (4xx reject, нода
    /// упала по своей вине) не повторяет. Пик VRAM — по всем попыткам (сброс в начале).
    ///
    /// Отклонение от C#: этап `EnsureStartedAsync` (подъём процесса `ComfyUI`) НЕ выполняется —
    /// правило 2 (движки только через очередь), старт процессов — волна studio-proc.
    ///
    /// # Errors
    ///
    /// [`ComfyError`] — см. варианты; вторая попытка не ретраится (как в C#: один повтор).
    pub async fn run(
        &self,
        api: &Value,
        ui_graph: &Value,
        mut on_progress: impl FnMut(ComfyProgress),
        cancel: &CancellationToken,
    ) -> Result<Vec<PathBuf>, ComfyError> {
        self.reset_peaks();
        match self.run_once(api, ui_graph, &mut on_progress, cancel).await {
            Ok(files) => Ok(files),
            Err(e) if e.retryable() && !cancel.is_cancelled() => {
                let kind = telemetry_kind(&e.to_string());
                on_progress(ComfyProgress {
                    stage: format!("сбой ({kind}) — перезапускаю и повторяю один раз"),
                    percent: 0.0,
                    step: 0,
                    steps: 0,
                    nodes_done: 0,
                    nodes_total: api.as_object().map_or(0, serde_json::Map::len),
                });
                self.free().await;
                sleep_cancel(self.cfg.comfy_retry_delay_ms, cancel).await?;
                self.run_once(api, ui_graph, &mut on_progress, cancel).await
            }
            Err(e) => Err(e),
        }
    }

    async fn run_once(
        &self,
        api: &Value,
        ui_graph: &Value,
        on_progress: &mut dyn FnMut(ComfyProgress),
        cancel: &CancellationToken,
    ) -> Result<Vec<PathBuf>, ComfyError> {
        // WS-соединение (C# L187–189: wsUrl = ComfyUrl.Replace("http","ws") + /ws?clientId=…)
        let ws_path = format!("/ws?clientId={}", self.client_id);
        let mut ws = ws::connect(
            &self.http,
            &ws_path,
            Duration::from_secs(self.cfg.comfy_http_timeout_s),
            cancel,
        )
        .await?;
        let prompt_id = self.submit_prompt(api, ui_graph, cancel).await?;

        // Состояние прогресса (C# L202–207): total = число нод графа; titles — заголовки нод
        // для стадии; первый отчёт — «в очереди», 0% (L207).
        let total = api.as_object().map_or(0, serde_json::Map::len);
        let titles: HashMap<String, String> = api
            .as_object()
            .map(|obj| {
                obj.iter()
                    .map(|(k, node)| {
                        let t = node
                            .get("_meta")
                            .and_then(|m| m.get("title"))
                            .and_then(Value::as_str)
                            .or_else(|| node.get("class_type").and_then(Value::as_str))
                            .unwrap_or(k.as_str());
                        (k.clone(), t.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let mut state = ProgressState::new(total);
        report(&state, on_progress);

        // Видеопамять — фоновый замер раз в 2 с (C# L209–234): не зависит от потока сообщений
        // ComfyUI (загрузка моделей и VAE молчат — без фонового замера пик теряется).
        let sampler = VramSampler::start(
            self.http.clone(),
            self.peak_vram_gb.clone(),
            self.vram_total_gb.clone(),
            cancel,
            &self.cfg,
        );

        // Чтение WS — в отдельной задаче (фрагменты не теряются при проверке тишины;
        // C# держит один ReceiveAsync наружу, Comfy.cs:245).
        let (tx, mut rx) = mpsc::channel::<WsEvent>(16);
        let reader = tokio::spawn(async move {
            loop {
                match ws.read_message().await {
                    Ok(WsEvent::Closed) => {
                        let _ = tx.send(WsEvent::Closed).await;
                        break;
                    }
                    Ok(WsEvent::Text(t)) => {
                        if tx.send(WsEvent::Text(t)).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });

        let outcome = self
            .pump(
                &mut state,
                &prompt_id,
                &titles,
                &mut rx,
                on_progress,
                cancel,
            )
            .await;
        drop(sampler); // C# finally (L313–317): vramCts.Cancel() + join сэмплера
        reader.abort();
        outcome?;

        if let Some(err) = state.error {
            return Err(ComfyError::EngineError(shorten(
                &err,
                self.cfg.comfy_error_shorten,
            )));
        }
        if !state.ok {
            // своя задача могла остаться в очереди: повтор запустил бы её второй раз (L321–324)
            self.cleanup(&prompt_id).await;
            return Err(ComfyError::ConnectionLost);
        }
        on_progress(ComfyProgress {
            stage: "готово".to_string(),
            percent: 100.0,
            step: 0,
            steps: 0,
            nodes_done: total,
            nodes_total: total,
        });
        let files = self.outputs(&prompt_id, cancel).await?;
        if files.is_empty() {
            return Err(ComfyError::NoOutputs);
        }
        Ok(files)
    }

    /// Цикл чтения WS до терминального события (C# L245–312): сообщения → прогресс,
    /// watchdog тишины, отмена владельца. `Ok(())` — ok/finishing; `Err` — провал.
    async fn pump(
        &self,
        state: &mut ProgressState,
        prompt_id: &str,
        titles: &HashMap<String, String>,
        rx: &mut mpsc::Receiver<WsEvent>,
        on_progress: &mut dyn FnMut(ComfyProgress),
        cancel: &CancellationToken,
    ) -> Result<(), ComfyError> {
        let silence = Duration::from_millis(self.cfg.comfy_silence_limit_ms);
        loop {
            if state.ok || state.error.is_some() {
                return Ok(());
            }
            tokio::select! {
                ev = rx.recv() => {
                    match ev {
                        Some(WsEvent::Text(t)) => {
                            match state.handle_message(&t, prompt_id, titles) {
                                MsgOutcome::Continue => report(state, on_progress),
                                // executing с node=null: прогон закончился (ok=true). В C#
                                // `break` выходит из switch (L282), затем Report() (L295) в
                                // теле while ещё выполняется — C# успевает дать один
                                // промежуточный репорт прогресса; Rust завершает прогон сразу,
                                // без этого репорта ≤99% — принятое отклонение (decisions).
                                MsgOutcome::Finish => return Ok(()),
                                MsgOutcome::Interrupted => {
                                    self.cleanup(prompt_id).await;
                                    return Err(ComfyError::Interrupted);
                                }
                                MsgOutcome::Failed(e) => return Err(e),
                            }
                        }
                        Some(WsEvent::Closed) | None => {
                            // связь оборвалась (C# L305–312: прерываем и убираем, иначе повтор
                            // запустит задачу второй раз)
                            self.cleanup(prompt_id).await;
                            return Err(ComfyError::ConnectionLost);
                        }
                    }
                }
                () = tokio::time::sleep(silence) => {
                    // watchdog тишины (C# L248–262): если промпт всё ещё в очереди ComfyUI
                    // (впереди чужая задача) — не зависание, ждём дальше; таймер гасим кадром.
                    if cancel.is_cancelled() {
                        self.cleanup(prompt_id).await;
                        return Err(ComfyError::Cancelled);
                    }
                    match self.queued(prompt_id, cancel).await {
                        // в очереди — не зависание; новое окно тишины
                        Ok(true) => {}
                        Ok(false) => {
                            self.cleanup(prompt_id).await;
                            return Err(ComfyError::Silence(self.cfg.comfy_silence_limit_ms / 60_000));
                        }
                        Err(_) => {
                            self.cleanup(prompt_id).await;
                            return Err(ComfyError::Cancelled);
                        }
                    }
                }
                () = cancel.cancelled() => {
                    // только своя задача: чужую (очередь Истока) не трогаем (C# L298–304)
                    self.cleanup(prompt_id).await;
                    return Err(ComfyError::Cancelled);
                }
            }
        }
    }

    /// Прервать и убрать свою задачу (C# L259–260, L301–302, L310, L322–323). Без ct —
    /// очистка уходит в `ComfyUI` даже после отмены владельца (C# L301–302).
    async fn cleanup(&self, prompt_id: &str) {
        self.interrupt(prompt_id).await;
        self.delete_from_queue(prompt_id).await;
    }

    fn reset_peaks(&self) {
        // C# L162: PeakVramGb = 0; VramTotalGb = 0 (пик — по всем попыткам прогона).
        self.peak_vram_gb.store(0f64.to_bits(), Ordering::Relaxed);
        self.vram_total_gb.store(0f64.to_bits(), Ordering::Relaxed);
    }
}

/// Исход обработки одного WS-сообщения.
enum MsgOutcome {
    Continue,
    /// `executing` с `node == null` — прогон закончился. В C# (L282) `break` выходит из
    /// switch, и `Report()` (L295) в теле while ещё выполняется; Rust завершает прогон без
    /// этого промежуточного репорта — принятое отклонение от C# (decisions).
    Finish,
    /// `execution_interrupted` — «Остановлено» (C# L291).
    Interrupted,
    /// Кадр не разобран — прогон падает (в C# `JsonNode.Parse` бросает `JsonException`,
    /// который не ловится catch'ами, Comfy.cs:305; повтор не спасёт).
    Failed(ComfyError),
}

/// Состояние прогресса прогона (C# Comfy.cs:202–207: doneIds/stage/current/step/steps).
struct ProgressState {
    total: usize,
    done_ids: HashSet<String>,
    stage: String,
    current: String,
    step: i64,
    steps: i64,
    ok: bool,
    error: Option<String>,
}

impl ProgressState {
    fn new(total: usize) -> Self {
        Self {
            total,
            done_ids: HashSet::new(),
            // C# L204: stage = "в очереди", current = ""
            stage: "в очереди".to_string(),
            current: String::new(),
            step: 0,
            steps: 0,
            ok: false,
            error: None,
        }
    }

    /// Разбор кадра прогресса (C# L270–295, дословно switch).
    fn handle_message(
        &mut self,
        text: &str,
        prompt_id: &str,
        titles: &HashMap<String, String>,
    ) -> MsgOutcome {
        let msg: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                return MsgOutcome::Failed(ComfyError::BadResponse(format!(
                    "битый кадр прогресса: {e}"
                )));
            }
        };
        let msg_type = msg.get("type").and_then(Value::as_str);
        let data = msg.get("data");
        // чужие задачи (prompt_id не наш) — пропустить, НЕ трогая счётчики (C# L273)
        if let Some(pid) = data
            .and_then(|d| d.get("prompt_id"))
            .and_then(Value::as_str)
        {
            if pid != prompt_id {
                return MsgOutcome::Continue;
            }
        }
        match msg_type {
            Some("execution_start") => self.stage = "старт".to_string(),
            Some("execution_cached") => {
                if let Some(nodes) = data.and_then(|d| d.get("nodes")).and_then(Value::as_array) {
                    for n in nodes {
                        self.done_ids.insert(node_id(n));
                    }
                }
            }
            Some("executing") => {
                if !self.current.is_empty() {
                    self.done_ids.insert(self.current.clone()); // перешли к следующей — прошлая готова
                }
                // node_id (строка ИЛИ число) — как C# `node.ToString()` (Comfy.cs:273);
                // null/нет поля → ok=true. Баг-хант 10.12.2026: `as_str` терял числовой
                // node → None → ok=true → преждевременный Finish, тогда как C# ставит
                // current = ToString() и продолжает.
                match data.and_then(|d| d.get("node")) {
                    None => self.ok = true,
                    Some(v) if v.is_null() => self.ok = true,
                    Some(node) => {
                        self.current = node_id(node);
                        self.stage = titles
                            .get(&self.current)
                            .cloned()
                            .unwrap_or_else(|| self.current.clone());
                        self.step = 0;
                        self.steps = 0;
                    }
                }
                if self.ok {
                    return MsgOutcome::Finish;
                }
            }
            Some("executed") => {
                // node_id (строка ИЛИ число) — как C# `en.ToString()` (Comfy.cs:286);
                // баг-хант 10.12.2026: as_str терял числовой node (не попадал в done_ids).
                if let Some(node) = data.and_then(|d| d.get("node")) {
                    if !node.is_null() {
                        self.done_ids.insert(node_id(node));
                    }
                }
            }
            Some("progress") => {
                self.step = data
                    .and_then(|d| d.get("value"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                self.steps = data
                    .and_then(|d| d.get("max"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
            }
            Some("execution_success") => self.ok = true,
            Some("execution_interrupted") => return MsgOutcome::Interrupted,
            Some("execution_error") => {
                let node_type = data
                    .and_then(|d| d.get("node_type"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let em = data
                    .and_then(|d| d.get("exception_message"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.error = Some(format!("{node_type}: {em}").trim().to_string());
            }
            _ => {}
        }
        MsgOutcome::Continue
    }
}

/// Отчёт прогресса (C# L206: `min(99, 100·(done + step/steps) / max(1, total))`).
// Целые → f64: те же преобразования, что в C# (Comfy.cs:206); счётчики нод/шагов < 2^53.
#[allow(clippy::cast_precision_loss)]
fn report(state: &ProgressState, on_progress: &mut dyn FnMut(ComfyProgress)) {
    let frac = if state.steps > 0 {
        state.step as f64 / state.steps as f64
    } else {
        0.0
    };
    let percent =
        (100.0 * (state.done_ids.len() as f64 + frac) / state.total.max(1) as f64).min(99.0);
    on_progress(ComfyProgress {
        stage: state.stage.clone(),
        percent,
        step: state.step,
        steps: state.steps,
        nodes_done: state.done_ids.len(),
        nodes_total: state.total,
    });
}

/// Идентификатор ноды в кадрах (`node` — строка или число; C# `node.ToString()`).
fn node_id(n: &Value) -> String {
    match n {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Фоновый сэмплер VRAM (C# L209–234): GET `/system_stats` раз в интервал; пик = max(total −
/// free) по устройствам, ГБ. Ошибка замера глушится (catch {}). Умирает по токену отмены.
struct VramSampler {
    token: CancellationToken,
}

impl VramSampler {
    fn start(
        http: HttpClient,
        peak: Arc<AtomicU64>,
        total: Arc<AtomicU64>,
        parent: &CancellationToken,
        cfg: &MediaConfig,
    ) -> Self {
        let token = parent.child_token();
        let t = token.clone();
        let cfg = cfg.clone();
        tokio::spawn(async move {
            loop {
                if let Ok(r) = http
                    .get(
                        "/system_stats",
                        Duration::from_millis(cfg.comfy_stats_timeout_ms),
                        &t,
                    )
                    .await
                {
                    if let Ok(v) = r.json() {
                        if let Some(devs) = v.get("devices").and_then(Value::as_array) {
                            for dev in devs {
                                let vram_total =
                                    dev.get("vram_total").and_then(Value::as_f64).unwrap_or(0.0);
                                if vram_total <= 0.0 {
                                    continue;
                                }
                                let vram_free = dev
                                    .get("vram_free")
                                    .and_then(Value::as_f64)
                                    .unwrap_or(vram_total);
                                total.store((vram_total / 1e9).to_bits(), Ordering::Relaxed);
                                let used = (vram_total - vram_free) / 1e9;
                                peak.fetch_max(used.to_bits(), Ordering::Relaxed);
                            }
                        }
                    }
                }
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_millis(cfg.comfy_vram_sample_interval_ms)) => {}
                    () = t.cancelled() => break,
                }
            }
        });
        Self { token }
    }
}

impl Drop for VramSampler {
    fn drop(&mut self) {
        self.token.cancel();
    }
}

/// Сократить текст до N символов с «…» (C# `Shorten`, Comfy.cs:382).
fn shorten(t: &str, n: usize) -> String {
    if t.chars().count() <= n {
        t.to_string()
    } else {
        let mut out: String = t.chars().take(n).collect();
        out.push('…');
        out
    }
}

/// 8 hex-символов для `client_id` (C# Guid.NewGuid().ToString("N")[..8], Comfy.cs:21).
/// Источник энтропии — как у WS-ключа (без crate `rand`; ASSUMPTION в отчёте фазы 4).
fn random_hex8() -> String {
    let key = ws::random_key();
    format!(
        "{:08x}",
        u32::from_be_bytes([key[0], key[1], key[2], key[3]])
    )
}

/// Сон с отменой: `Err(Cancelled)` по токену (C# `Task.Delay(ms, ct)`).
async fn sleep_cancel(ms: u64, cancel: &CancellationToken) -> Result<(), ComfyError> {
    tokio::select! {
        () = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
        () = cancel.cancelled() => Err(ComfyError::Cancelled),
    }
}
