//! Тест-харнесс studio-media: реальный TCP-сервер (паттерн `TcpListener` из studio-cli
//! main.rs:238) — без моков: настоящие сокеты, настоящий serde, настоящие temp-файлы.
//!
//! Сервер: поток на соединение, пишет каждый запрос в лог, отвечает по решателю
//! (JSON/текст/WS-кадры). Считает одновременные соединения (`max_concurrent`) — для
//! проверки серилизации VRAM-мьютекса. WS-рукопожатие — через `studio_media::ws::ws_accept_key`
//! (тот же код, что у клиента, — RFC 6455 сверяется юнит-тестом в ws.rs).
// Общие хелперы модуля нужны не всем тест-бинарям — dead_code здесь не ошибка.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Записанный запрос (метод, путь с query, тело).
#[derive(Debug, Clone)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub body: String,
}

/// Ответ сервера.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// WS-upgrade: после 101 отправить эти кадры (готовые, см. [`text_frame`]).
    pub ws_frames: Vec<Vec<u8>>,
    /// Держать WS-соединение открытым после кадров (тесты отмены).
    pub ws_hold: bool,
    /// Задержка перед кадрами (после 101). В проде `ComfyUI` молчит секунды (загрузка
    /// моделей) — окно покоя, за которое фоновый сэмплер VRAM успевает снять замер.
    pub ws_delay: Duration,
}

impl Reply {
    /// JSON-ответ.
    pub fn json(status: u16, v: &serde_json::Value) -> Self {
        Self {
            status,
            body: serde_json::to_vec(v).expect("тест: serde_json сериализуем"),
            ws_frames: Vec::new(),
            ws_hold: false,
            ws_delay: Duration::ZERO,
        }
    }

    /// Текстовый/«сырой» ответ (тело обёртки не важно — клиент читает байты).
    pub fn text(status: u16, s: &str) -> Self {
        Self {
            status,
            body: s.as_bytes().to_vec(),
            ws_frames: Vec::new(),
            ws_hold: false,
            ws_delay: Duration::ZERO,
        }
    }

    /// WS-upgrade: 101 + кадры; `hold` — не закрывать соединение после кадров.
    pub fn ws(frames: Vec<Vec<u8>>, hold: bool) -> Self {
        Self {
            status: 101,
            body: Vec::new(),
            ws_frames: frames,
            ws_hold: hold,
            ws_delay: Duration::ZERO,
        }
    }

    /// WS-upgrade с задержкой перед кадрами (см. [`Reply::ws_delay`]).
    pub fn ws_delayed(frames: Vec<Vec<u8>>, hold: bool, delay: Duration) -> Self {
        Self {
            ws_delay: delay,
            ..Self::ws(frames, hold)
        }
    }
}

/// Тест-сервер: адрес, лог запросов, счётчик одновременных соединений.
pub struct TestServer {
    port: u16,
    requests: Arc<Mutex<Vec<RecordedRequest>>>,
    max_concurrent: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl TestServer {
    /// Запустить сервер на свободном порту; решатель вызывает на каждый запрос.
    #[must_use]
    pub fn start(handler: impl Fn(RecordedRequest) -> Reply + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("тест-сервер: bind");
        let port = listener.local_addr().expect("тест-сервер: port").port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let max_concurrent = Arc::new(AtomicUsize::new(0));
        let current = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let handler = Arc::new(handler);
        let (rq, cu, mx, st, hd) = (
            requests.clone(),
            current.clone(),
            max_concurrent.clone(),
            stop.clone(),
            handler,
        );
        thread::spawn(move || {
            for stream in listener.incoming() {
                if st.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let _ = stream.set_nodelay(true);
                let (rq, cu, mx, hd) = (rq.clone(), cu.clone(), mx.clone(), hd.clone());
                thread::spawn(move || {
                    let cur = cu.fetch_add(1, Ordering::SeqCst) + 1;
                    mx.fetch_max(cur, Ordering::SeqCst);
                    handle_conn(stream, &rq, hd.as_ref());
                    cu.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Self {
            port,
            requests,
            max_concurrent,
            stop,
        }
    }

    /// Базовый адрес сервера (для `Settings::comfy_url` / `ollama_url`).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Лог запросов в порядке поступления.
    #[must_use]
    pub fn request_log(&self) -> Vec<RecordedRequest> {
        self.requests.lock().expect("тест: лог не отравлен").clone()
    }

    /// Максимум одновременных обработчиков за время жизни сервера.
    #[must_use]
    pub fn max_concurrent(&self) -> usize {
        self.max_concurrent.load(Ordering::SeqCst)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Разбудить `incoming()`, чтобы поток приёма завершился.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

fn handle_conn(
    mut stream: TcpStream,
    requests: &Mutex<Vec<RecordedRequest>>,
    handler: &dyn Fn(RecordedRequest) -> Reply,
) {
    stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
    // Заголовки запроса — до пустой строки
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => return,
            Ok(_) => head.push(byte[0]),
        }
    }
    let head_str = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head_str.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((n, v)) = line.split_once(':') {
            headers.push((n.trim().to_lowercase(), v.trim().to_string()));
        }
    }
    let content_length: usize = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; content_length];
    if content_length > 0 && stream.read_exact(&mut body).is_err() {
        return;
    }
    let req = RecordedRequest {
        method,
        path,
        body: String::from_utf8_lossy(&body).into_owned(),
    };
    if let Ok(mut log) = requests.lock() {
        log.push(req.clone());
    }
    let reply = handler(req);

    let is_ws = headers
        .iter()
        .any(|(n, v)| n == "upgrade" && v.eq_ignore_ascii_case("websocket"));
    if is_ws && !reply.ws_frames.is_empty() {
        let key = headers
            .iter()
            .find(|(n, _)| n == "sec-websocket-key")
            .map(|(_, v)| v.clone())
            .unwrap_or_default();
        let accept = studio_media::ws::ws_accept_key(&key);
        let resp = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        if stream.write_all(resp.as_bytes()).is_err() {
            return;
        }
        let _ = stream.flush();
        if !reply.ws_delay.is_zero() {
            thread::sleep(reply.ws_delay);
        }
        for f in &reply.ws_frames {
            if stream.write_all(f).is_err() {
                return;
            }
        }
        let _ = stream.flush();
        if reply.ws_hold {
            // Держим соединение до конца теста (отмена приходит из клиента).
            thread::sleep(Duration::from_secs(60));
        }
        return;
    }

    let reason = match reply.status {
        400 => "Bad Request",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reason,
        reply.body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply.body);
    let _ = stream.flush();
}

/// Текстовый WS-кадр (сервер→клиент без маски, RFC 6455 §5.1).
#[must_use]
pub fn text_frame(payload: &str) -> Vec<u8> {
    let bytes = payload.as_bytes();
    let mut frame = vec![0x81u8]; // fin + opcode text
    let len = bytes.len();
    if len < 126 {
        // Тесты шлют короткие кадры; ветки 126/127 — на будущее (клиент их читает).
        #[allow(clippy::cast_possible_truncation)] // len < 126 — влезает
        let len8 = len as u8;
        frame.push(len8);
    } else {
        frame.push(126);
        #[allow(clippy::cast_possible_truncation)] // len <= 65535 в тестах
        let wide = len as u16;
        frame.extend_from_slice(&wide.to_be_bytes());
    }
    frame.extend_from_slice(bytes);
    frame
}

/// Close-кадр (opcode 8, пустой payload).
#[must_use]
pub fn close_frame() -> Vec<u8> {
    vec![0x88, 0x00]
}

/// Кадр прогресса `ComfyUI` с нашим `prompt_id`.
#[must_use]
pub fn frame(obj: &serde_json::Value) -> Vec<u8> {
    text_frame(&obj.to_string())
}

/// Уникальный temp-каталог (crate `tempfile` в зависимостях студии нет: nanos + pid).
#[must_use]
pub fn temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir =
        std::env::temp_dir().join(format!("studio-media-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("тест: temp-каталог создан");
    dir
}

/// Удалить temp-каталог (best effort — тест не падает из-за уборки).
pub fn cleanup(dir: &std::path::Path) {
    let _ = std::fs::remove_dir_all(dir);
}
