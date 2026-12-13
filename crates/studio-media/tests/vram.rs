//! VRAM-мьютекс: сериализация двух вызовов движка через реальный TCP-сервер
//! (мутация `Semaphore::new(1)` → `new(8)` делает тест красным), дословная ошибка
//! `VramBusy` (Program.cs:721), порог 14.4 ГБ (строго больше), разбор `nvidia-smi` CSV
//! и порядок выгрузок Tts (`UnloadLlm` → `FreeComfy`, Program.cs:741,744) под одним шлюзом.

mod common;

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use tokio_util::sync::CancellationToken;

use studio_core::Engine;
use studio_media::{
    ComfyClient, FREE_ALL, HttpClient, JUDGE, LlmClient, MediaConfig, VramAction, VramBusy,
    VramMutex, parse_vram_csv, vram_actions,
};

#[tokio::test]
async fn vram_mutex_serializes_two_engine_calls() {
    // Две «долгие» задачи движка (POST /prompt, 200 мс на сервере) под одним шлюзом:
    // вторая не должна попасть на сервер, пока первая держит слот.
    let server = common::TestServer::start(|req| {
        if req.path == "/prompt" {
            std::thread::sleep(Duration::from_millis(200));
        }
        common::Reply::json(200, &json!({ "prompt_id": "pid" }))
    });
    let mutex = Arc::new(VramMutex::new(14.4));
    let http = HttpClient::from_url(&server.url()).expect("адрес сервера");
    let mut tasks = Vec::new();
    for i in 0..2u32 {
        let m = mutex.clone();
        let h = http.clone();
        tasks.push(tokio::spawn(async move {
            let guard = m.lock().await;
            let _ = h
                .post_json(
                    "/prompt",
                    &json!({ "n": i }),
                    Duration::from_secs(5),
                    &CancellationToken::new(),
                )
                .await;
            // Слот держим ещё 50 мс — детерминированный порядок обработчиков сервера.
            tokio::time::sleep(Duration::from_millis(50)).await;
            drop(guard);
        }));
    }
    for t in tasks {
        t.await.expect("задача не паникует");
    }
    assert_eq!(
        server.max_concurrent(),
        1,
        "две задачи движка — строго последовательно (две разом в VRAM — OOM, боль владельца)"
    );
    assert_eq!(server.request_log().len(), 2, "оба вызова дошли");
}

#[tokio::test]
async fn vram_try_lock_busy_verbatim() {
    // C# Program.cs:721: `Gate.WaitAsync(0, ct)` → дословная ошибка.
    let m = VramMutex::new(14.4);
    let g1 = m.try_lock().expect("первый захват");
    let err = m.try_lock().expect_err("второй — шлюз занят");
    assert_eq!(err, VramBusy);
    assert_eq!(
        err.to_string(),
        "Уже идёт другая генерация (из окна или консоли) — дождись её или нажми «Стоп».",
        "дословный текст (Program.cs:721)"
    );
    drop(g1);
    assert!(m.try_lock().is_ok(), "после drop — свободен");
}

#[test]
fn vram_threshold_and_csv_parse() {
    // Порог — из конфига (Settings::vram_mutex_gb, 14.4 ГБ); превышение — строго больше.
    let m = VramMutex::new(14.4);
    assert!(
        (m.threshold_gb() - 14.4).abs() < 1e-12,
        "порог — из конструктора (конфиг)"
    );
    assert!(!m.needs_ollama_unload(0.0));
    assert!(!m.needs_ollama_unload(14.4), "ровно порог — не превышение");
    assert!(m.needs_ollama_unload(14.41));
    assert!(m.needs_ollama_unload(15.9));

    // «used, total» в МиБ → (ГБ, ГБ); деление на 1024 — паритет с C# Health.cs:37
    // (`UsedMb / 1024.0`); `/1e9` в Comfy.cs:220 — про байты, не про МиБ из nvidia-smi.
    assert_eq!(parse_vram_csv("15360, 16384"), Some((15.0, 16.0)));
    assert_eq!(
        parse_vram_csv(" 100 , 200 "),
        Some((0.097_656_25, 0.195_312_5))
    );
    assert_eq!(parse_vram_csv("garbage"), None);
    assert_eq!(parse_vram_csv("1,2,3"), None);
}

#[tokio::test]
async fn tts_unload_order_under_one_gate() {
    // Tts: vram_actions = [UnloadLlm, FreeComfy] (Program.cs:741,744) — под одним шлюзом,
    // сначала выгрузка LLM (keep_alive=0), потом освобождение ComfyUI.
    let server = common::TestServer::start(|_| common::Reply::json(200, &json!({})));
    let mut s = studio_core::Settings::default();
    s.ollama_url = server.url();
    s.comfy_url = server.url();
    let llm = LlmClient::new(&s, MediaConfig::default()).expect("llm клиент");
    let comfy = ComfyClient::new(&s, MediaConfig::default()).expect("comfy клиент");
    let mutex = Arc::new(VramMutex::new(14.4));
    let guard = mutex.lock().await;
    for action in vram_actions(Engine::Tts) {
        match action {
            VramAction::UnloadLlm => llm.unload().await,
            VramAction::FreeComfy => comfy.free().await,
        }
    }
    drop(guard);
    let log = server.request_log();
    let paths: Vec<&str> = log.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(
        paths,
        ["/api/generate", "/free"],
        "сначала unload LLM, потом free ComfyUI"
    );
}

#[test]
fn vram_actions_matrix() {
    // Матрица выгрузок (parity-map:132; Program.cs:933 — судья только FreeComfy;
    // 1208–1212 — FreeAll).
    let none: &[VramAction] = &[];
    assert_eq!(vram_actions(Engine::None), none);
    assert_eq!(vram_actions(Engine::Comfy), &[VramAction::UnloadLlm][..]);
    assert_eq!(vram_actions(Engine::Mesh), &[VramAction::UnloadLlm][..]);
    assert_eq!(vram_actions(Engine::Film), &[VramAction::UnloadLlm][..]);
    assert_eq!(
        vram_actions(Engine::Tts),
        &[VramAction::UnloadLlm, VramAction::FreeComfy][..]
    );
    assert_eq!(
        FREE_ALL,
        &[VramAction::UnloadLlm, VramAction::FreeComfy][..]
    );
    assert_eq!(JUDGE, &[VramAction::FreeComfy][..]);
}
