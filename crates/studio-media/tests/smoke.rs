//! Смоук: интеграционные тесты видят публичный API крейта и его зависимости
//! (`studio-core`, `serde_json`, `tokio`) — проверка перед набором больших тестов.

use tokio_util::sync::CancellationToken;

mod common;

#[tokio::test]
async fn smoke_server_and_deps() {
    let server = common::TestServer::start(|req| {
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/system_stats");
        common::Reply::json(200, &serde_json::json!({ "ok": true }))
    });
    let mut settings = studio_core::Settings::default();
    settings.comfy_url = server.url();
    let client = studio_media::ComfyClient::new(&settings, studio_media::MediaConfig::default())
        .expect("адрес тест-сервера разбирается");
    let cancel = CancellationToken::new();
    assert!(client.alive(&cancel).await, "тест-сервер отвечает 200");
    let log = server.request_log();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].path, "/system_stats");
}

#[test]
fn smoke_pure_fns() {
    // Чистые функции доступны без сервера.
    assert_eq!(
        studio_media::tts::progress_report(3, 10),
        ("фраза/дубль 3 из 10".to_string(), 30.0)
    );
    assert!(studio_media::LlmClient::clean("  \"x\"  ").contains('x'));
    let m = studio_media::VramMutex::new(14.4);
    assert!(!m.needs_ollama_unload(14.4));
    assert!(m.needs_ollama_unload(14.5));
}
