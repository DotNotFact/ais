//! Тест-харнесс studio-media: реальный TCP-сервер (паттерн `TcpListener` из studio-cli
//! main.rs:238) — без моков: настоящие сокеты, настоящий serde, настоящие temp-файлы.
//!
//! Сервер: поток на соединение, пишет каждый запрос в лог, отвечает по решателю
//! (JSON/текст/WS-кадры). Считает одновременные соединения (`max_concurrent`) — для
//! проверки серилизации VRAM-мьютекса. WS-рукопожатие — через независимую реализацию в этом же файле (см. `oracle_ws_accept_key`)
//! (известный баг «харнесс WS цикличность»: общий с клиентом код не ловил бы сломанный accept).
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
    pub const fn ws(frames: Vec<Vec<u8>>, hold: bool) -> Self {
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

/// Независимый «оракул» `Sec-WebSocket-Accept` для тест-сервера (known-bugs,
/// «харнесс WS цикличность»): раньше харнесс считал accept той же публичной
/// `studio_media::ws::ws_accept_key`, что и клиент под тестом, — сломанный
/// accept-key интеграционными тестами не ловился (сервер и клиент ошибались
/// одинаково и соглашались). Поэтому здесь своя реализация SHA-1 (RFC 3174)
/// и base64 (RFC 4648) с другой структурой кода, чем в `src/ws.rs`, и GUID,
/// записанный независимо. Самопроверка векторами RFC — в [`oracle_self_check`]:
/// опечатка в этой реализации упадёт громко, а не продублирует продовую.
const ORACLE_WS_GUID: &str = concat!("258EAFA5-E914-", "47DA-95CA-", "C5AB0DC85B11");

fn oracle_ws_accept_key(key: &str) -> String {
    oracle_self_check();
    oracle_accept_unchecked(key)
}

fn oracle_accept_unchecked(key: &str) -> String {
    let mut material = key.as_bytes().to_vec();
    material.extend_from_slice(ORACLE_WS_GUID.as_bytes());
    oracle_base64_encode(&oracle_sha1(&material))
}

/// Самопроверка оракула по внешним векторам (один раз на процесс): RFC 6455 §1.3
/// и SHA-1("abc") из RFC 3174.
fn oracle_self_check() {
    static CHECKED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    CHECKED.get_or_init(|| {
        assert_eq!(
            oracle_hex(&oracle_sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d",
            "оракул SHA-1 не сошёлся с вектором RFC 3174"
        );
        assert_eq!(
            oracle_accept_unchecked("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=",
            "оракул accept-key не сошёлся с примером RFC 6455 §1.3"
        );
    });
}

fn oracle_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// SHA-1 по RFC 3174, независимая структура: паддинг арифметикой итоговой
/// длины, расписание сообщения — кольцевой буфер на 16 слов (не массив на 80,
/// как в `src/ws.rs`), рабочие переменные — по индексам состояния.
fn oracle_sha1(data: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let padded_len = ((data.len() + 8) / 64 + 1) * 64;
    let mut padded = vec![0u8; padded_len];
    padded[..data.len()].copy_from_slice(data);
    padded[data.len()] = 0x80;
    padded[padded_len - 8..].copy_from_slice(&bit_len.to_be_bytes());

    for block in padded.chunks_exact(64) {
        // Кольцевой буфер: слот i отдаёт W[i] и далее W[i+16], W[i+32], …
        let mut ring = [0u32; 16];
        for (slot, word) in ring.iter_mut().enumerate() {
            *word = u32::from_be_bytes([
                block[slot * 4],
                block[slot * 4 + 1],
                block[slot * 4 + 2],
                block[slot * 4 + 3],
            ]);
        }
        let (mut v0, mut v1, mut v2, mut v3, mut v4) =
            (state[0], state[1], state[2], state[3], state[4]);
        for step in 0..80usize {
            let word = if step < 16 {
                ring[step]
            } else {
                let expanded = (ring[(step - 3) & 15]
                    ^ ring[(step - 8) & 15]
                    ^ ring[(step - 14) & 15]
                    ^ ring[step & 15])
                    .rotate_left(1);
                ring[step & 15] = expanded;
                expanded
            };
            let (round_fn, konst) = if step < 20 {
                ((v1 & v2) | (!v1 & v3), 0x5A82_7999u32)
            } else if step < 40 {
                (v1 ^ v2 ^ v3, 0x6ED9_EBA1)
            } else if step < 60 {
                ((v1 & v2) | (v1 & v3) | (v2 & v3), 0x8F1B_BCDC)
            } else {
                (v1 ^ v2 ^ v3, 0xCA62_C1D6)
            };
            let next = v0
                .rotate_left(5)
                .wrapping_add(round_fn)
                .wrapping_add(v4)
                .wrapping_add(konst)
                .wrapping_add(word);
            v4 = v3;
            v3 = v2;
            v2 = v1.rotate_left(30);
            v1 = v0;
            v0 = next;
        }
        state[0] = state[0].wrapping_add(v0);
        state[1] = state[1].wrapping_add(v1);
        state[2] = state[2].wrapping_add(v2);
        state[3] = state[3].wrapping_add(v3);
        state[4] = state[4].wrapping_add(v4);
    }

    let mut digest = [0u8; 20];
    for (i, word) in state.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// base64 по RFC 4648 (§4, стандартный алфавит), независимая структура:
/// потоковый битовый аккумулятор (секстеты выдаются по мере накопления битов),
/// а не нарезка по тройкам байтов, как в `src/ws.rs`.
fn oracle_base64_encode(data: &[u8]) -> String {
    const DICTIONARY: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    let mut acc: u32 = 0;
    let mut pending: u32 = 0; // битов в аккумуляторе, ещё не выданных секстетом
    for &byte in data {
        acc = (acc << 8) | u32::from(byte);
        pending += 8;
        while pending >= 6 {
            pending -= 6;
            let idx = ((acc >> pending) & 0x3F) as usize;
            out.push(char::from(DICTIONARY[idx]));
        }
        acc &= (1u32 << pending) - 1;
    }
    if pending > 0 {
        let idx = ((acc << (6 - pending)) & 0x3F) as usize;
        out.push(char::from(DICTIONARY[idx]));
        // Остаток 2 бита — был 1 байт (нужны два паддинга), 4 бита — 2 байта (один)
        out.push('=');
        if pending == 2 {
            out.push('=');
        }
    }
    out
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
        let accept = oracle_ws_accept_key(&key);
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
