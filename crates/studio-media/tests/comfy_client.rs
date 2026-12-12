//! Тесты `ComfyClient` против реального TCP-сервера (харнесс `common`): тело POST
//! `/prompt`, WS-прогресс дословно C#, reject 4xx, `execution_error`, чужая очередь,
//! выгрузка `/free`, обрыв связи + повтор, outputs (temp/subfolder/distinct), опрос
//! `/queue`, пик VRAM, `put_input`, `alive`, `object_info`.
//!
//! Мутации, на которые рассчитаны тесты (таблица в отчёте фазы 4):
//! - сломать путь `/prompt` → `submit_prompt_body_verbatim` красный;
//! - убрать retry в `run` → `run_connection_lost_retry_succeeds` красный;
//! - убрать фильтр `type == "temp"` в `outputs` → `run_happy_path...` красный;
//! - `Semaphore::new(1)` → в тестах VRAM (см. `vram.rs`).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use studio_media::{ComfyClient, ComfyError, ComfyProgress, MediaConfig};

mod common;

/// Быстрый конфиг: таймауты/задержки — миллисекунды (инъекция конфига, без моков).
fn fast_cfg() -> MediaConfig {
    MediaConfig {
        comfy_http_timeout_s: 5,
        comfy_alive_timeout_ms: 500,
        comfy_queue_timeout_ms: 500,
        comfy_stats_timeout_ms: 500,
        comfy_silence_limit_ms: 300,
        comfy_queued_attempts: 3,
        comfy_queued_delay_ms: 10,
        comfy_outputs_attempts: 3,
        comfy_outputs_timeout_ms: 500,
        comfy_outputs_delay_ms: 10,
        comfy_vram_sample_interval_ms: 20,
        comfy_retry_delay_ms: 10,
        ..MediaConfig::default()
    }
}

fn test_settings(ai_root: &std::path::Path, comfy_url: &str) -> studio_core::Settings {
    let mut s = studio_core::Settings::default();
    s.ai_root = ai_root.to_string_lossy().into_owned();
    s.comfy_url = comfy_url.to_string();
    s
}

fn client_for(ai_root: &std::path::Path, url: &str) -> ComfyClient {
    ComfyClient::new(&test_settings(ai_root, url), fast_cfg()).expect("клиент строится")
}

/// Граф из двух нод с заголовками (C# titles из `_meta.title` / `class_type`).
fn two_node_graph() -> Value {
    json!({
        "1": { "class_type": "KSampler", "_meta": { "title": "Выборка" } },
        "2": { "class_type": "SaveImage" },
    })
}

/// Кадры успеха с `prompt_id` (порядок — как у `ComfyUI`).
fn success_frames(pid: &str) -> Vec<Vec<u8>> {
    vec![
        common::frame(&json!({ "type": "execution_start", "data": { "prompt_id": pid } })),
        common::frame(&json!({ "type": "executing", "data": { "node": "1", "prompt_id": pid } })),
        common::frame(&json!({ "type": "executing", "data": { "node": "2", "prompt_id": pid } })),
        common::frame(
            &json!({ "type": "progress", "data": { "value": 2, "max": 4, "prompt_id": pid } }),
        ),
        common::frame(&json!({ "type": "executed", "data": { "node": "2", "prompt_id": pid } })),
        common::frame(&json!({ "type": "execution_success", "data": { "prompt_id": pid } })),
    ]
}

/// Как [`success_frames`], но `node` — ЧИСЛО (1, 2), не строка. `ComfyUI` может слать
/// `node` числом; C# берёт `node.ToString()` (Comfy.cs:273/286), т.е. число и строка
/// равноценны. Баг-хант 10.12.2026: Rust-машина прогресса использовала `as_str`
/// (только строка) → числовой `node` терялся.
fn numeric_node_frames(pid: &str) -> Vec<Vec<u8>> {
    vec![
        common::frame(&json!({ "type": "execution_start", "data": { "prompt_id": pid } })),
        common::frame(&json!({ "type": "executing", "data": { "node": 1, "prompt_id": pid } })),
        common::frame(&json!({ "type": "executing", "data": { "node": 2, "prompt_id": pid } })),
        common::frame(
            &json!({ "type": "progress", "data": { "value": 2, "max": 4, "prompt_id": pid } }),
        ),
        common::frame(&json!({ "type": "executed", "data": { "node": 2, "prompt_id": pid } })),
        common::frame(&json!({ "type": "execution_success", "data": { "prompt_id": pid } })),
    ]
}

/// Ответ `/history/<pid>`: temp-файл (пропуск), subfolder, дубликат.
fn history_with_files(pid: &str) -> Value {
    json!({
        pid: {
            "outputs": {
                "2": {
                    "images": [
                        { "filename": "a.png", "subfolder": "videos", "type": "output" },
                        { "filename": "b.png", "type": "temp" },
                        { "filename": "a.png", "subfolder": "videos", "type": "output" },
                    ]
                }
            }
        }
    })
}

#[test]
fn client_id_format() {
    // C# Comfy.cs:21: «aistudio-» + 8 hex
    let tmp = common::temp_dir("cid");
    let client = client_for(&tmp, "http://127.0.0.1:1");
    let id = client.client_id();
    assert!(id.starts_with("aistudio-"), "префикс client_id: {id}");
    let hex = &id["aistudio-".len()..];
    assert_eq!(hex.len(), 8, "8 hex-символов: {id}");
    assert!(hex.chars().all(|c| c.is_ascii_hexdigit()), "hex: {id}");
    common::cleanup(&tmp);
}

#[tokio::test]
async fn submit_prompt_body_verbatim() {
    // Тело POST /prompt дословно C# Comfy.cs:191–200: {prompt, client_id,
    // extra_data:{extra_pnginfo:{workflow}}}; ответ — prompt_id.
    let server = common::TestServer::start(|req| {
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/prompt");
        common::Reply::json(200, &json!({ "prompt_id": "pid1" }))
    });
    let tmp = common::temp_dir("submit");
    let client = client_for(&tmp, &server.url());
    let api = two_node_graph();
    let ui = json!({ "nodes": [], "links": [] });
    let pid = client
        .submit_prompt(&api, &ui, &CancellationToken::new())
        .await
        .expect("200 + prompt_id");
    assert_eq!(pid, "pid1");

    let log = server.request_log();
    assert_eq!(log.len(), 1);
    let body: Value = serde_json::from_str(&log[0].body).expect("тело — JSON");
    assert_eq!(body["prompt"], api, "prompt — граф дословно");
    assert_eq!(body["client_id"], client.client_id(), "client_id клиента");
    assert_eq!(
        body["extra_data"]["extra_pnginfo"]["workflow"], ui,
        "uiGraph уходит в extra_pnginfo.workflow"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn submit_prompt_reject_4xx_shortened() {
    // Не-2xx → WorkflowRejected с Shorten(текст, 1500) (C# Comfy.cs:199).
    let long = "x".repeat(2000);
    let server = common::TestServer::start(move |_| common::Reply::text(400, &long));
    let tmp = common::temp_dir("reject");
    let client = client_for(&tmp, &server.url());
    let err = client
        .submit_prompt(&two_node_graph(), &json!({}), &CancellationToken::new())
        .await
        .expect_err("400 — отказ");
    match err {
        ComfyError::WorkflowRejected(ref msg) => {
            // Внутри — сокращённое тело ответа; префикс «ComfyUI отверг воркфлоу: » — в
            // выводе ошибки (thiserror).
            assert!(msg.ends_with('…'), "хвост «…»: {msg}");
            assert_eq!(msg.chars().count(), 1501, "1500 символов + «…»");
            assert!(
                err.to_string().starts_with("ComfyUI отверг воркфлоу: "),
                "дословный префикс: {err}"
            );
        }
        other => panic!("ожидался WorkflowRejected, получен: {other:?}"),
    }
    common::cleanup(&tmp);
}

#[tokio::test]
async fn run_happy_path_progress_outputs_vram() {
    // Полный прогон: WS-прогресс (стадии/проценты), outputs (temp — пропуск, subfolder,
    // distinct), пик VRAM из фонового сэмплера /system_stats.
    let server =
        common::TestServer::start(|req| match req.path.split('?').next().unwrap_or_default() {
            "/prompt" => common::Reply::json(200, &json!({ "prompt_id": "pid1" })),
            "/system_stats" => common::Reply::json(
                200,
                &json!({ "devices": [ { "vram_total": 16e9f64, "vram_free": 6e9f64 } ] }),
            ),
            p if p.starts_with("/history/") => {
                common::Reply::json(200, &history_with_files("pid1"))
            }
            // Задержка перед кадрами — окно покоя сэмплеру VRAM (в проде ComfyUI молчит
            // секунды: загрузка моделей; здесь прогон сжат до миллисекунд).
            p if p.starts_with("/ws") => common::Reply::ws_delayed(
                success_frames("pid1"),
                false,
                std::time::Duration::from_millis(100),
            ),
            _ => common::Reply::json(200, &json!({})),
        });
    let tmp = common::temp_dir("happy");
    let client = client_for(&tmp, &server.url());
    let reports: Arc<Mutex<Vec<ComfyProgress>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = reports.clone();
    let files = client
        .run(
            &two_node_graph(),
            &json!({ "nodes": [] }),
            move |p| sink.lock().expect("репорты").push(p),
            &CancellationToken::new(),
        )
        .await
        .expect("прогон успех");

    // Outputs: temp пропущен, subfolder в пути, дубликат отброшен.
    let expected = test_settings(&tmp, "")
        .comfy_root()
        .join("output")
        .join("videos")
        .join("a.png");
    assert_eq!(files, vec![expected], "один файл: temp пропущен, distinct");

    // Прогресс: «в очереди» 0% → «старт» → стадии нод → 99% → «готово» 100%.
    let reps = reports.lock().expect("репорты").clone();
    assert_eq!(reps[0].stage, "в очереди");
    assert!(reps[0].percent.abs() < 1e-9, "«в очереди» — 0%");
    assert!(reps.iter().any(|p| p.stage == "старт"), "stage «старт»");
    assert!(
        reps.iter().any(|p| p.stage == "Выборка"),
        "stage из _meta.title"
    );
    assert!(
        reps.iter().any(|p| p.stage == "SaveImage"),
        "stage из class_type"
    );
    assert!(
        reps.iter().any(|p| (p.percent - 50.0).abs() < 1e-9),
        "50% после первой готовой ноды"
    );
    assert!(
        reps.iter().any(|p| (p.percent - 75.0).abs() < 1e-9),
        "75% = (1 + 2/4)/2"
    );
    assert!(
        reps.iter().any(|p| (p.percent - 99.0).abs() < 1e-9),
        "99% — потолок до «готово»"
    );
    let last = reps.last().expect("есть репорты");
    assert_eq!(last.stage, "готово");
    assert!((last.percent - 100.0).abs() < 1e-9, "«готово» — 100%");

    // VRAM: пик = total − free = 10 ГБ; всего 16 ГБ (сэмплер отработал).
    assert!(
        (client.peak_vram_gb() - 10.0).abs() < 1e-6,
        "пик VRAM 10 ГБ, получен {}",
        client.peak_vram_gb()
    );
    assert!(
        (client.vram_total_gb() - 16.0).abs() < 1e-6,
        "всего VRAM 16 ГБ"
    );
    common::cleanup(&tmp);
}

/// Числовой `node` в кадрах прогресса обрабатывается как строковый (C#
/// `node.ToString()`), а не обрывает прогон преждевременно. Баг-хант 10.12.2026:
/// `as_str` терял числовой node → `None` → `ok=true` → `Finish` на первом же
/// кадре executing; стадии нод («Выборка»/«SaveImage») не появлялись.
#[tokio::test]
async fn run_numeric_node_frames_process_like_strings() {
    let server =
        common::TestServer::start(|req| match req.path.split('?').next().unwrap_or_default() {
            "/prompt" => common::Reply::json(200, &json!({ "prompt_id": "pid1" })),
            "/system_stats" => common::Reply::json(
                200,
                &json!({ "devices": [ { "vram_total": 16e9f64, "vram_free": 6e9f64 } ] }),
            ),
            p if p.starts_with("/history/") => {
                common::Reply::json(200, &history_with_files("pid1"))
            }
            p if p.starts_with("/ws") => common::Reply::ws(numeric_node_frames("pid1"), false),
            _ => common::Reply::json(200, &json!({})),
        });
    let tmp = common::temp_dir("numnode");
    let client = client_for(&tmp, &server.url());
    let reports: Arc<Mutex<Vec<ComfyProgress>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = reports.clone();
    client
        .run(
            &two_node_graph(),
            &json!({ "nodes": [] }),
            move |p| sink.lock().expect("репорты").push(p),
            &CancellationToken::new(),
        )
        .await
        .expect("прогон успех");
    let reps = reports.lock().expect("репорты").clone();
    let stages: Vec<&str> = reps.iter().map(|p| p.stage.as_str()).collect();
    // Числовой node → current = node_id → стадии нод разрешаются (как строковые).
    assert!(
        reps.iter().any(|p| p.stage == "Выборка"),
        "стадия ноды 1 (числовой node) должна появляться: {stages:?}"
    );
    assert!(
        reps.iter().any(|p| p.stage == "SaveImage"),
        "стадия ноды 2 (числовой node): {stages:?}"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn run_execution_error_not_retryable() {
    // execution_error → EngineError «Ошибка в ComfyUI: {node}: {msg}»; без «oom/disconnected/
    // timeout» — не ретраится (один /prompt).
    let server =
        common::TestServer::start(|req| match req.path.split('?').next().unwrap_or_default() {
            "/prompt" => common::Reply::json(200, &json!({ "prompt_id": "pid1" })),
            p if p.starts_with("/ws") => common::Reply::ws(
                vec![
                    common::frame(
                        &json!({ "type": "execution_start", "data": { "prompt_id": "pid1" } }),
                    ),
                    common::frame(&json!({
                        "type": "execution_error",
                        "data": {
                            "node_type": "KSampler",
                            "exception_message": "wrong dtype",
                            "prompt_id": "pid1",
                        }
                    })),
                ],
                false,
            ),
            _ => common::Reply::json(200, &json!({})),
        });
    let tmp = common::temp_dir("err");
    let client = client_for(&tmp, &server.url());
    let err = client
        .run(
            &two_node_graph(),
            &json!({}),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("execution_error — провал");
    match err {
        ComfyError::EngineError(ref msg) => {
            // Внутри — «{node_type}: {exception_message}»; префикс «Ошибка в ComfyUI: » —
            // в выводе ошибки (thiserror, C# Comfy.cs:318).
            assert_eq!(msg, "KSampler: wrong dtype", "node_type: exception_message");
            assert_eq!(
                err.to_string(),
                "Ошибка в ComfyUI: KSampler: wrong dtype",
                "дословный префикс C#"
            );
        }
        other => panic!("ожидался EngineError, получен: {other:?}"),
    }
    let prompts = server
        .request_log()
        .iter()
        .filter(|r| r.path == "/prompt")
        .count();
    assert_eq!(prompts, 1, "неретраибельная ошибка — один прогон");
    common::cleanup(&tmp);
}

#[tokio::test]
async fn run_connection_lost_retry_succeeds() {
    // Обрыв WS (close-кадр) → cleanup (interrupt + delete) → ConnectionLost (retryable)
    // → один повтор: free + sleep + второй прогон успех (C# Comfy.cs:160–172).
    let ws_calls = Arc::new(AtomicUsize::new(0));
    let server = {
        let ws_calls = ws_calls.clone();
        common::TestServer::start(move |req| {
            match req.path.split('?').next().unwrap_or_default() {
                "/prompt" => common::Reply::json(200, &json!({ "prompt_id": "pid1" })),
                p if p.starts_with("/ws") => {
                    let n = ws_calls.fetch_add(1, Ordering::SeqCst);
                    if n == 0 {
                        // Первый прогон: сервер сразу закрывает связь.
                        common::Reply::ws(vec![common::close_frame()], false)
                    } else {
                        common::Reply::ws(success_frames("pid1"), false)
                    }
                }
                p if p.starts_with("/history/") => {
                    common::Reply::json(200, &history_with_files("pid1"))
                }
                _ => common::Reply::json(200, &json!({})),
            }
        })
    };
    let tmp = common::temp_dir("retry");
    let client = client_for(&tmp, &server.url());
    let reports: Arc<Mutex<Vec<ComfyProgress>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = reports.clone();
    let files = client
        .run(
            &two_node_graph(),
            &json!({}),
            move |p| sink.lock().expect("репорты").push(p),
            &CancellationToken::new(),
        )
        .await
        .expect("второй прогон — успех");
    assert_eq!(files.len(), 1, "файлы после повтора");

    let reps = reports.lock().expect("репорты").clone();
    assert!(
        reps.iter().any(|p| p.stage.contains("перезапускаю")),
        "отчёт «сбой (…) — перезапускаю и повторяю один раз»"
    );

    // Порядок вызовов (run_once: сначала WS, потом /prompt): ws, prompt, cleanup
    // (interrupt, delete), free, повтор (ws, prompt), history. Запросы сэмплера VRAM
    // (/system_stats) — фоновые, их число зависит от таймингов — исключаем.
    let paths: Vec<String> = server
        .request_log()
        .iter()
        .map(|r| {
            format!(
                "{} {}",
                r.method,
                r.path.split('?').next().unwrap_or_default()
            )
        })
        .filter(|p| !p.ends_with(" /system_stats"))
        .collect();
    let expected = [
        "GET /ws",
        "POST /prompt",
        "POST /interrupt",
        "POST /queue",
        "POST /free",
        "GET /ws",
        "POST /prompt",
        "GET /history/pid1",
    ];
    assert_eq!(paths, expected, "очерёдность cleanup → free → повтор");
    common::cleanup(&tmp);
}

#[tokio::test]
async fn run_interrupted_verbatim() {
    // execution_interrupted → «Остановлено» (C# Comfy.cs:291) + cleanup.
    let server = common::TestServer::start(|req| {
        match req.path.split('?').next().unwrap_or_default() {
            "/prompt" => common::Reply::json(200, &json!({ "prompt_id": "pid1" })),
            p if p.starts_with("/ws") => common::Reply::ws(
                vec![
                    common::frame(
                        &json!({ "type": "execution_start", "data": { "prompt_id": "pid1" } }),
                    ),
                    common::frame(
                        &json!({ "type": "execution_interrupted", "data": { "prompt_id": "pid1" } }),
                    ),
                ],
                false,
            ),
            _ => common::Reply::json(200, &json!({})),
        }
    });
    let tmp = common::temp_dir("interrupted");
    let client = client_for(&tmp, &server.url());
    let err = client
        .run(
            &two_node_graph(),
            &json!({}),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("interrupted — провал");
    assert!(
        matches!(err, ComfyError::Interrupted),
        "Interrupted, получен: {err:?}"
    );
    assert_eq!(err.to_string(), "Остановлено", "дословный текст C#");
    let log = server.request_log();
    assert!(
        log.iter().any(|r| r.path == "/interrupt"),
        "cleanup: interrupt"
    );
    assert!(
        log.iter().any(|r| r.method == "POST" && r.path == "/queue"),
        "cleanup: delete_from_queue"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn run_cancelled_cleans_up() {
    // Отмена владельца во время прогона → Cancelled + cleanup (чужую очередь не трогаем —
    // здесь своя задача, interrupt/delete разрешены; C# Comfy.cs:298–304).
    let server =
        common::TestServer::start(|req| match req.path.split('?').next().unwrap_or_default() {
            "/prompt" => common::Reply::json(200, &json!({ "prompt_id": "pid1" })),
            p if p.starts_with("/ws") => common::Reply::ws(
                vec![common::frame(
                    &json!({ "type": "execution_start", "data": { "prompt_id": "pid1" } }),
                )],
                true, // держим соединение — прогон висит, ждём отмену
            ),
            _ => common::Reply::json(200, &json!({})),
        });
    let tmp = common::temp_dir("cancel");
    let client = client_for(&tmp, &server.url());
    let cancel = CancellationToken::new();
    let cancel2 = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        cancel2.cancel();
    });
    let err = client
        .run(&two_node_graph(), &json!({}), |_| {}, &cancel)
        .await
        .expect_err("отмена — провал");
    assert!(
        matches!(err, ComfyError::Cancelled),
        "Cancelled, получен: {err:?}"
    );
    let log = server.request_log();
    assert!(
        log.iter().any(|r| r.path == "/interrupt"),
        "cleanup по отмене"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn foreign_queued_counts_and_unreachable() {
    // Чужие задачи: не «aistudio-» префикс (C# Comfy.cs:113–128, client_id в a[3]).
    let server = common::TestServer::start(|req| {
        assert_eq!(req.path, "/queue");
        common::Reply::json(
            200,
            &json!({
                "queue_running": [
                    [0, "p1", {}, { "client_id": "other-1" }, {}],
                    [1, "p2", {}, { "client_id": "aistudio-abcdef12" }, {}],
                ],
                "queue_pending": [
                    [2, "p3", {}, { "client_id": "x" }, {}],
                ],
            }),
        )
    });
    let tmp = common::temp_dir("foreign");
    let client = client_for(&tmp, &server.url());
    assert_eq!(
        client.foreign_queued(&CancellationToken::new()).await,
        Some(2),
        "p1 и p3 чужие, p2 — наш"
    );

    // ComfyUI не отвечает → None (не 0!).
    let dead = client_for(&tmp, "http://127.0.0.1:1");
    assert_eq!(
        dead.foreign_queued(&CancellationToken::new()).await,
        None,
        "недоступный ComfyUI — None"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn queued_semantics() {
    // queued(): prompt_id в queue_pending → true; нет → false; все попытки упали → true
    // («лучше подождать», C# Comfy.cs:350).
    let server = common::TestServer::start(|req| {
        assert_eq!(req.path, "/queue");
        common::Reply::json(200, &json!({ "queue_pending": [ [2, "pidX", {}, {}] ] }))
    });
    let tmp = common::temp_dir("queued");
    let client = client_for(&tmp, &server.url());
    let cancel = CancellationToken::new();
    assert!(
        client
            .queued("pidX", &cancel)
            .await
            .expect("очередь читается")
    );
    assert!(
        !client
            .queued("pidY", &cancel)
            .await
            .expect("очередь читается")
    );

    // Сервер отдаёт не-JSON → 3 попытки → true.
    let bad = common::TestServer::start(|_| common::Reply::text(500, "err"));
    let client2 = client_for(&tmp, &bad.url());
    assert!(
        client2
            .queued("pidZ", &CancellationToken::new())
            .await
            .expect("финал"),
        "все попытки упали — считаем в очереди"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn outputs_polling_retry() {
    // history пуст → опрос ещё раз (задержка) → записи нет → файлы.
    let calls = Arc::new(AtomicUsize::new(0));
    let server = {
        let calls = calls.clone();
        common::TestServer::start(move |req| {
            if req.path.starts_with("/history/") {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                if n == 0 {
                    common::Reply::json(200, &json!({})) // entry ещё не готов
                } else {
                    common::Reply::json(200, &history_with_files("pid1"))
                }
            } else {
                common::Reply::json(200, &json!({}))
            }
        })
    };
    let tmp = common::temp_dir("outputs");
    let client = client_for(&tmp, &server.url());
    let files = client
        .outputs("pid1", &CancellationToken::new())
        .await
        .expect("опрос успех");
    assert_eq!(files.len(), 1, "один файл после повторного опроса");
    assert_eq!(calls.load(Ordering::SeqCst), 2, "два опроса /history");
    common::cleanup(&tmp);
}

#[tokio::test]
async fn free_body_verbatim() {
    // POST /free {unload_models: true, free_memory: true} (C# Comfy.cs:141–144).
    let server = common::TestServer::start(|req| {
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/free");
        common::Reply::json(200, &json!({}))
    });
    let tmp = common::temp_dir("free");
    let client = client_for(&tmp, &server.url());
    client.free().await;
    let log = server.request_log();
    assert_eq!(log.len(), 1);
    let body: Value = serde_json::from_str(&log[0].body).expect("JSON");
    assert_eq!(body, json!({ "unload_models": true, "free_memory": true }));
    common::cleanup(&tmp);
}

#[tokio::test]
async fn alive_and_object_info() {
    let server = common::TestServer::start(|req| match req.path.as_str() {
        "/system_stats" => common::Reply::json(200, &json!({ "devices": [] })),
        "/object_info" => common::Reply::json(200, &json!({ "KSampler": { "input": {} } })),
        _ => common::Reply::json(404, &json!({})),
    });
    let tmp = common::temp_dir("alive");
    let client = client_for(&tmp, &server.url());
    let cancel = CancellationToken::new();
    assert!(client.alive(&cancel).await, "200 на /system_stats — жив");
    let info = client.object_info(&cancel).await.expect("object_info");
    assert!(info.get("KSampler").is_some(), "KSampler в object_info");

    let dead = client_for(&tmp, "http://127.0.0.1:1");
    assert!(
        !dead.alive(&CancellationToken::new()).await,
        "недоступен — мёртв"
    );
    common::cleanup(&tmp);
}

#[test]
fn put_input_copies_with_labelled_name() {
    // C# Comfy.cs:97–109: имя aistudio_{len:x}_{ticks:x}{ext}; файл копируется в input.
    let tmp = common::temp_dir("putinput");
    let src = tmp.join("my pic.png");
    std::fs::write(&src, b"hello").expect("исходник записан");
    let client = client_for(&tmp, "http://127.0.0.1:1");
    let name = client.put_input(&src).expect("копия создана");
    assert!(
        name.starts_with("aistudio_5_"),
        "длина файла в имени: {name}"
    );
    assert!(
        std::path::Path::new(&name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png")),
        "расширение сохранено: {name}"
    );
    let dst = test_settings(&tmp, "")
        .comfy_root()
        .join("input")
        .join(&name);
    assert!(dst.exists(), "файл в ComfyUI\\input");
    assert_eq!(std::fs::read(&dst).expect("чтение"), b"hello", "содержимое");

    // Уже лежит в input — имя возвращается без копирования.
    let again = client.put_input(&dst).expect("уже в input");
    assert_eq!(again, name);
    common::cleanup(&tmp);
}

#[test]
fn put_input_parallel_distinct_mtimes_distinct_names() {
    // Баг-хант 10.12.2026 (тики 100 нс): два входа одной длины с mtime,
    // отличающимися на 1 мс, не должны давать одно имя (иначе перезапись).
    // Параллельно из двух потоков — без гонки за один dst (имена разные).
    let tmp = common::temp_dir("putinput-par");
    let src_a = tmp.join("a.png");
    let src_b = tmp.join("b.png");
    std::fs::write(&src_a, b"aaaaa").expect("a записан");
    std::fs::write(&src_b, b"bbbbb").expect("b записан");
    let t0 = std::time::SystemTime::now();
    // Windows: set_modified на read-only хэндле — PermissionDenied; нужен write-доступ.
    std::fs::OpenOptions::new()
        .write(true)
        .open(&src_a)
        .expect("a открыт")
        .set_modified(t0)
        .expect("mtime a");
    std::fs::OpenOptions::new()
        .write(true)
        .open(&src_b)
        .expect("b открыт")
        .set_modified(t0 + Duration::from_millis(1))
        .expect("mtime b");
    let client = Arc::new(client_for(&tmp, "http://127.0.0.1:1"));
    let (ca, cb) = (Arc::clone(&client), Arc::clone(&client));
    let (sa, sb) = (src_a.clone(), src_b.clone());
    let ha = std::thread::spawn(move || ca.put_input(&sa));
    let hb = std::thread::spawn(move || cb.put_input(&sb));
    let name_a = ha.join().expect("поток a").expect("копия a");
    let name_b = hb.join().expect("поток b").expect("копия b");
    assert_ne!(
        name_a, name_b,
        "разные mtime — разные имена: {name_a} vs {name_b}"
    );
    let input = test_settings(&tmp, "").comfy_root().join("input");
    assert_eq!(
        std::fs::read(input.join(&name_a)).expect("чтение a"),
        b"aaaaa"
    );
    assert_eq!(
        std::fs::read(input.join(&name_b)).expect("чтение b"),
        b"bbbbb"
    );
    common::cleanup(&tmp);
}
