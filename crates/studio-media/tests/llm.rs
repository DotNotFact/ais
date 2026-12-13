//! Тесты `LlmClient` против реального TCP-сервера: тело `/api/chat` дословно (Llm.cs),
//! NDJSON-стрим, `keep_alive` 0 (число) vs "2m" (строка), base64-картинка, `error`-поле,
//! не-2xx, `loaded` (округление до 0.1, к чётным), `unload`, `clean`, `web_task`.
//! Живой Ollama не запускается (правило 2) — только локальный сервер.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use studio_media::{ChatOptions, LlmBackend, LlmClient, LlmError, MediaConfig};

fn fast_cfg() -> MediaConfig {
    MediaConfig {
        llm_http_timeout_s: 5,
        llm_alive_timeout_ms: 500,
        llm_ps_timeout_ms: 500,
        llm_idle_first_s: 2,
        llm_idle_line_s: 2,
        ..MediaConfig::default()
    }
}

fn client_for(url: &str) -> LlmClient {
    let mut s = studio_core::Settings::default();
    s.ollama_url = url.to_string();
    s.llm_model = "gemma4:12b".to_string();
    s.llm_temperature = 0.7;
    LlmClient::new(&s, fast_cfg()).expect("клиент строится")
}

/// OpenAI-клиент: бэкенд/база — и в Settings, и в `MediaConfig` (как собирает engine
/// через `MediaConfig::from_settings`); модель — alias llama.cpp владельца.
fn openai_client_for(url: &str) -> LlmClient {
    let mut s = studio_core::Settings::default();
    s.llm_backend = "openai".to_string();
    s.llm_base_url = url.to_string();
    s.llm_model = "gemma-4-12b".to_string();
    s.llm_temperature = 0.7;
    let cfg = MediaConfig::from_settings(&s);
    let cfg = MediaConfig {
        llm_http_timeout_s: 5,
        llm_alive_timeout_ms: 500,
        ..cfg
    };
    LlmClient::new(&s, cfg).expect("openai-клиент строится")
}

#[tokio::test]
async fn chat_body_and_stream_verbatim() {
    // Тело (Llm.cs:35–54): model, stream:true, think:false, keep_alive "2m",
    // options{temperature, num_ctx}, messages[system, user]; NDJSON → токены.
    let server = common::TestServer::start(|req| {
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/api/chat");
        common::Reply::text(
            200,
            "{\"message\":{\"content\":\"Привет\"}}\n{\"message\":{\"content\":\", мир\"}}\n{\"done\":true}\n",
        )
    });
    let client = client_for(&server.url());
    let tokens: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = tokens.clone();
    let out = client
        .chat(
            "система",
            "пользователь",
            &ChatOptions::new(&fast_cfg()),
            move |t| sink.lock().expect("токены").push(t.to_string()),
            &CancellationToken::new(),
        )
        .await
        .expect("чат успех");
    assert_eq!(out, "Привет, мир", "склейка токенов");
    {
        let toks = tokens.lock().expect("токены");
        assert_eq!(toks.as_slice(), ["Привет", ", мир"]);
    }

    let body: Value = serde_json::from_str(&server.request_log()[0].body).expect("тело — JSON");
    assert_eq!(body["model"], "gemma4:12b");
    assert_eq!(body["stream"], true);
    assert_eq!(body["think"], false);
    assert_eq!(
        body["keep_alive"], "2m",
        "keep_alive — строка «2m» (Llm.cs:46)"
    );
    assert_eq!(body["options"]["temperature"], 0.7);
    assert_eq!(body["options"]["num_ctx"], 8192, "num_ctx из конфига");
    assert_eq!(
        body["messages"][0],
        json!({ "role": "system", "content": "система" })
    );
    assert_eq!(
        body["messages"][1],
        json!({ "role": "user", "content": "пользователь" })
    );
    assert!(body.get("format").is_none(), "без json/schema — нет format");
}

#[tokio::test]
async fn chat_unload_keep_alive_is_number_zero() {
    // unload → keep_alive=0 — ЧИСЛО, не строка (Llm.cs:33,46).
    let server = common::TestServer::start(|_| {
        common::Reply::text(200, "{\"message\":{\"content\":\"ок\"}}\n{\"done\":true}\n")
    });
    let client = client_for(&server.url());
    let opts = ChatOptions {
        unload: true,
        ..ChatOptions::new(&fast_cfg())
    };
    let out = client
        .chat("с", "п", &opts, |_| {}, &CancellationToken::new())
        .await
        .expect("чат успех");
    assert_eq!(out, "ок");
    let body: Value = serde_json::from_str(&server.request_log()[0].body).expect("JSON");
    assert_eq!(body["keep_alive"], json!(0));
    assert!(
        body["keep_alive"].is_number(),
        "0 — число (mutation: «2m» → красный)"
    );
}

#[tokio::test]
async fn chat_format_schema_beats_json() {
    // schema важнее json (Llm.cs:52–54); json=true без schema → format "json".
    let server = common::TestServer::start(|_| common::Reply::text(200, "{\"done\":true}\n"));
    let client = client_for(&server.url());

    let schema = json!({ "type": "object", "properties": { "a": { "type": "string" } } });
    let opts = ChatOptions {
        json: true,
        schema: Some(&schema),
        ..ChatOptions::new(&fast_cfg())
    };
    client
        .chat("с", "п", &opts, |_| {}, &CancellationToken::new())
        .await
        .expect("чат успех");
    let body: Value = serde_json::from_str(&server.request_log()[0].body).expect("JSON");
    assert_eq!(body["format"], schema, "schema — дословно в format");

    let opts = ChatOptions {
        json: true,
        ..ChatOptions::new(&fast_cfg())
    };
    client
        .chat("с", "п", &opts, |_| {}, &CancellationToken::new())
        .await
        .expect("чат успех");
    let body: Value = serde_json::from_str(&server.request_log()[1].body).expect("JSON");
    assert_eq!(body["format"], json!("json"));
}

#[tokio::test]
async fn chat_image_base64() {
    // Картинка → user.images = [base64] (Llm.cs:39–40).
    let tmp = common::temp_dir("llmimg");
    let img = tmp.join("frame.png");
    std::fs::write(&img, b"hello").expect("картинка записана");
    let server = common::TestServer::start(|_| common::Reply::text(200, "{\"done\":true}\n"));
    let client = client_for(&server.url());
    let opts = ChatOptions {
        image_path: Some(&img),
        ..ChatOptions::new(&fast_cfg())
    };
    client
        .chat("с", "п", &opts, |_| {}, &CancellationToken::new())
        .await
        .expect("чат успех");
    let body: Value = serde_json::from_str(&server.request_log()[0].body).expect("JSON");
    assert_eq!(
        body["messages"][1]["images"],
        json!(["aGVsbG8="]),
        "base64(b\"hello\") — дословно"
    );
    // Битый путь — ImageRead, сервер не дёргается.
    let opts = ChatOptions {
        image_path: Some(std::path::Path::new("нет-такого-кадра.png")),
        ..ChatOptions::new(&fast_cfg())
    };
    let err = client
        .chat("с", "п", &opts, |_| {}, &CancellationToken::new())
        .await
        .expect_err("нет файла — ошибка");
    assert!(
        matches!(err, LlmError::ImageRead { .. }),
        "ImageRead: {err:?}"
    );
    common::cleanup(&tmp);
}

#[tokio::test]
async fn chat_error_field_and_non_2xx() {
    // Поле error в кадре → Ollama(msg) (Llm.cs:67–70).
    let server = common::TestServer::start(|_| {
        common::Reply::text(200, "{\"error\":\"model not found\"}\n")
    });
    let client = client_for(&server.url());
    let err = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("error — провал");
    assert!(
        matches!(err, LlmError::Ollama(ref m) if m == "model not found"),
        "{err:?}"
    );

    // Не-2xx → «{status} {тело}» (Llm.cs:60–63).
    let server = common::TestServer::start(|_| common::Reply::text(500, "boom"));
    let client = client_for(&server.url());
    let err = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("500 — провал");
    assert!(
        matches!(err, LlmError::Ollama(ref m) if m == "500 boom"),
        "«500 boom»: {err:?}"
    );
}

#[tokio::test]
async fn chat_bad_chunk_and_done_breaks() {
    // Битый кадр → BadChunk (Llm.cs:65–66).
    let server = common::TestServer::start(|_| common::Reply::text(200, "не json\n"));
    let client = client_for(&server.url());
    let err = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("битый кадр — провал");
    assert!(matches!(err, LlmError::BadChunk(_)), "BadChunk: {err:?}");

    // done:true — конец; subsequent-кадры игнорируются.
    let server = common::TestServer::start(|_| {
        common::Reply::text(
            200,
            "{\"message\":{\"content\":\"a\"}}\n{\"done\":true}\n{\"message\":{\"content\":\"b\"}}\n",
        )
    });
    let client = client_for(&server.url());
    let out = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect("чат успех");
    assert_eq!(out, "a", "после done — выход");
}

#[tokio::test]
async fn chat_idle_first_timeout() {
    // Сервер принял соединение, но молчит: таймаут первой загрузки (llm_idle_first_s).
    let server = common::TestServer::start(|_| {
        std::thread::sleep(Duration::from_secs(3)); // дольше, чем llm_idle_first_s=2
        common::Reply::text(200, "{\"done\":true}\n")
    });
    let client = client_for(&server.url());
    let started = std::time::Instant::now();
    let err = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("молчание — таймаут");
    assert!(
        matches!(err, LlmError::Http(studio_media::HttpError::Timeout(_))),
        "HttpError::Timeout: {err:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "таймаут сработал до ответа сервера"
    );
}

#[tokio::test]
async fn chat_idle_line_timeout_after_first_chunk() {
    // Сервер прислал первый NDJSON-кадр и заглох: таймаут МЕЖстрочного простоя
    // (llm_idle_line_s, llm.rs:209) — IdleTimeout(2), а не вечное висение и не EOF.
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("порт");
    let port = listener.local_addr().expect("адрес").port();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
        let mut buf = [0_u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
        let _ = stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{\"message\":{\"content\":\"a\"}}\n",
        );
        let _ = stream.flush();
        // Держим соединение открытым дольше llm_idle_line_s=2 — это не EOF, а stall.
        std::thread::sleep(Duration::from_secs(4));
    });
    let client = client_for(&format!("http://127.0.0.1:{port}"));
    let started = std::time::Instant::now();
    let err = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("stall после первого кадра — IdleTimeout");
    assert!(
        matches!(err, LlmError::IdleTimeout(2)),
        "межстрочный idle (llm_idle_line_s=2): {err:?}"
    );
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "таймаут сработал до закрытия сервера"
    );
}

#[tokio::test]
async fn has_model_and_alive() {
    let server = common::TestServer::start(|req| match req.path.as_str() {
        "/api/tags" => common::Reply::json(
            200,
            &json!({ "models": [ { "name": "gemma4:12b" }, { "name": "other:1b" } ] }),
        ),
        _ => common::Reply::json(404, &json!({})),
    });
    let client = client_for(&server.url());
    let cancel = CancellationToken::new();
    assert!(client.alive(&cancel).await, "200 на /api/tags — жив");
    assert!(client.has_model(&cancel).await, "модель есть");

    // Модель с :latest тоже считается (Llm.cs:21–29).
    let server2 = common::TestServer::start(|_| {
        common::Reply::json(
            200,
            &json!({ "models": [ { "name": "gemma4:12b:latest" } ] }),
        )
    });
    let client2 = client_for(&server2.url());
    assert!(client2.has_model(&cancel).await, ":latest — та же модель");
    // другой клиент к server2: модели нет
    let mut s = studio_core::Settings::default();
    s.ollama_url = server2.url();
    s.llm_model = "absent:1b".to_string();
    let absent = LlmClient::new(&s, fast_cfg()).expect("клиент");
    assert!(!absent.has_model(&cancel).await, "чужой модели нет");

    // Ollama недоступна → alive=false, has_model=false (catch → false).
    let dead = client_for("http://127.0.0.1:1");
    assert!(!dead.alive(&cancel).await);
    assert!(!dead.has_model(&cancel).await);
    // Серверы тестов — в памяти, останавливаются в Drop (каталогов нет).
}

#[tokio::test]
async fn loaded_rounding_and_unload_body() {
    // /api/ps: size_vram/1e9, округление до 0.1 «к чётным» (Math.Round, Llm.cs:77–88).
    let server = common::TestServer::start(|req| match req.path.as_str() {
        "/api/ps" => common::Reply::json(
            200,
            &json!({ "models": [
                { "name": "gemma4:12b", "size_vram": 8_500_000_000i64 },
                { "name": "half", "size_vram": 250_000_000i64 },
                { "name": "round_up", "size_vram": 750_000_000i64 },
                { "name": "banker_low", "size_vram": 1_250_000_000i64 },
            ] }),
        ),
        "/api/generate" => common::Reply::json(200, &json!({})),
        _ => common::Reply::json(404, &json!({})),
    });
    let client = client_for(&server.url());
    let cancel = CancellationToken::new();
    let loaded = client.loaded(&cancel).await;
    assert_eq!(loaded.get("gemma4:12b"), Some(&8.5));
    assert_eq!(loaded.get("half"), Some(&0.2), "250000000 → 0.2 (к чётным)");
    assert_eq!(
        loaded.get("round_up"),
        Some(&0.8),
        "750000000 → 0.8 (к чётным)"
    );
    assert_eq!(
        loaded.get("banker_low"),
        Some(&1.2),
        "1250000000 → 1.2 (к чётным)"
    );

    // unload: POST /api/generate {model, keep_alive: 0}; ошибки глушатся.
    client.unload().await;
    let log = server.request_log();
    let gen_req = log
        .iter()
        .find(|r| r.path == "/api/generate")
        .expect("unload ушёл");
    let body: Value = serde_json::from_str(&gen_req.body).expect("JSON");
    assert_eq!(body, json!({ "model": "gemma4:12b", "keep_alive": 0 }));

    // Ollama недоступна → loaded пустой (catch → {}).
    let dead = client_for("http://127.0.0.1:1");
    assert!(dead.loaded(&CancellationToken::new()).await.is_empty());
    dead.unload().await; // не паникует
}

#[tokio::test]
async fn unload_reaches_server_even_when_owner_cancelled() {
    // Регрессия MAJOR-1 (ревью фазы 4): C# UnloadAsync — БЕЗ ct (Llm.cs:91–94), выгрузка
    // VRAM должна уйти в провод, даже если владелец уже отменил («Стоп»/FreeAll,
    // Program.cs:741, 1208–1212) — иначе модель останется в VRAM (две разом = OOM).
    // Сигнатура токена не принимает — заранее отменённый токен её не блокирует.
    let server = common::TestServer::start(|req| {
        assert_eq!(req.path, "/api/generate");
        common::Reply::json(200, &json!({}))
    });
    let client = client_for(&server.url());
    let owner_cancel = CancellationToken::new();
    owner_cancel.cancel(); // владелец отменил — unload всё равно должен уйти
    client.unload().await;
    let log = server.request_log();
    let gen_req = log
        .iter()
        .find(|r| r.path == "/api/generate")
        .expect("unload дошёл до провода");
    let body: Value = serde_json::from_str(&gen_req.body).expect("JSON");
    assert_eq!(
        body,
        json!({ "model": "gemma4:12b", "keep_alive": 0 }),
        "keep_alive=0 — число"
    );
}

#[tokio::test]
async fn chat_openai_request_and_response() {
    // OpenAI-ветка: POST /v1/chat/completions {model, messages, stream:false, temperature};
    // ответ choices[0].message.content; alive/has_model — GET /v1/models data[].id.
    let server = common::TestServer::start(|req| match req.path.as_str() {
        "/v1/chat/completions" => common::Reply::json(
            200,
            &json!({ "choices": [ { "message": { "role": "assistant", "content": "Привет, мир" } } ] }),
        ),
        "/v1/models" => common::Reply::json(200, &json!({ "data": [ { "id": "gemma-4-12b" } ] })),
        _ => common::Reply::json(404, &json!({})),
    });
    let client = openai_client_for(&server.url());
    let cancel = CancellationToken::new();
    assert!(client.alive(&cancel).await, "/v1/models 200 — жив");
    assert!(client.has_model(&cancel).await, "alias gemma-4-12b есть");

    let tokens: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = tokens.clone();
    let out = client
        .chat(
            "система",
            "пользователь",
            &ChatOptions::new(&fast_cfg()),
            move |t| sink.lock().expect("токены").push(t.to_string()),
            &CancellationToken::new(),
        )
        .await
        .expect("openai чат успех");
    assert_eq!(out, "Привет, мир", "choices[0].message.content");
    {
        let toks = tokens.lock().expect("токены");
        assert_eq!(
            toks.as_slice(),
            ["Привет, мир"],
            "без стрима — один вызов on_token полным текстом"
        );
    }

    let log = server.request_log();
    let chat_req = log
        .iter()
        .find(|r| r.path == "/v1/chat/completions")
        .expect("запрос чата ушёл");
    assert_eq!(chat_req.method, "POST");
    let body: Value = serde_json::from_str(&chat_req.body).expect("тело — JSON");
    assert_eq!(body["model"], "gemma-4-12b", "alias из настроек");
    assert_eq!(body["stream"], false, "без стрима");
    assert_eq!(body["temperature"], 0.7);
    assert_eq!(
        body["messages"][0],
        json!({ "role": "system", "content": "система" })
    );
    assert_eq!(
        body["messages"][1],
        json!({ "role": "user", "content": "пользователь" })
    );
    assert!(
        body.get("keep_alive").is_none(),
        "Ollama-специфики в openai-теле нет"
    );
    assert!(body.get("format").is_none(), "format в openai-теле нет");
    assert!(body.get("options").is_none(), "options в openai-теле нет");
}

#[tokio::test]
async fn chat_openai_empty_choices_is_error() {
    // Пустой choices → ошибка существующим типом (LlmError::Ollama).
    let server = common::TestServer::start(|_| common::Reply::json(200, &json!({ "choices": [] })));
    let client = openai_client_for(&server.url());
    let err = client
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("пустой choices — провал");
    assert!(
        matches!(err, LlmError::Ollama(_)),
        "существующий тип ошибки: {err:?}"
    );

    // Пустой content → та же ошибка.
    let server2 = common::TestServer::start(|_| {
        common::Reply::json(
            200,
            &json!({ "choices": [ { "message": { "content": "" } } ] }),
        )
    });
    let client2 = openai_client_for(&server2.url());
    let err2 = client2
        .chat(
            "с",
            "п",
            &ChatOptions::new(&fast_cfg()),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .expect_err("пустой content — провал");
    assert!(
        matches!(err2, LlmError::Ollama(_)),
        "существующий тип ошибки: {err2:?}"
    );
}

#[test]
fn llm_backend_parse_and_from_settings_fail_safe() {
    // Parse: openai (регистр/края не важны) → OpenAi; неизвестное → Ollama fail-safe.
    assert_eq!(LlmBackend::parse("openai"), LlmBackend::OpenAi);
    assert_eq!(LlmBackend::parse("OpenAI"), LlmBackend::OpenAi);
    assert_eq!(LlmBackend::parse(" openai "), LlmBackend::OpenAi);
    assert_eq!(LlmBackend::parse("ollama"), LlmBackend::Ollama);
    assert_eq!(LlmBackend::parse("bogus"), LlmBackend::Ollama);
    assert_eq!(LlmBackend::parse(""), LlmBackend::Ollama);
    // Сборка из Settings: неизвестный бэкенд не уводит в новый протокол.
    let mut s = studio_core::Settings::default();
    s.llm_backend = "bogus".to_string();
    s.llm_base_url = "http://127.0.0.1:8091".to_string();
    let cfg = MediaConfig::from_settings(&s);
    assert_eq!(cfg.llm_backend, LlmBackend::Ollama);
    assert_eq!(cfg.llm_base_url, "http://127.0.0.1:8091");
    // Дефолт конфига — Ollama + пустая база (дефолт llama.cpp применит клиент).
    assert_eq!(MediaConfig::default().llm_backend, LlmBackend::Ollama);
    assert_eq!(MediaConfig::default().llm_base_url, "");
}

#[test]
fn clean_and_web_task_verbatim() {
    // clean (Llm.cs:96–104): снять ```-обёртку и кавычки.
    assert_eq!(LlmClient::clean("```json\n{\"a\":1}\n```"), "{\"a\":1}");
    assert_eq!(LlmClient::clean("```\nfoo\n```"), "foo");
    assert_eq!(LlmClient::clean("\"quoted\""), "quoted");
    assert_eq!(LlmClient::clean("  spaced  "), "spaced");
    assert_eq!(LlmClient::clean("plain"), "plain");
    assert_eq!(LlmClient::clean("```"), "");

    // web_task — дословно (Program.cs, промпт веб-задачи).
    assert_eq!(
        LlmClient::web_task("SYS", "USR"),
        "SYS\n\n---\nВХОДНОЙ ТЕКСТ:\nUSR\n---\nОтветь строго в формате, описанном выше, без пояснений."
    );
}
