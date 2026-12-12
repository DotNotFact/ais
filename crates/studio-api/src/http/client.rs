//! Тонкий HTTP-клиент демона студии (перенесён из studio-cli в 7.5): `TcpStream` из std,
//! без новых зависимостей (D-P7-1 — рукописный клиент рядом с рукописным сервером 7.2).
//!
//! Зачем в studio-api: мосты фазы 7 (CLI `make` 7.4, MCP 7.5, ACP 7.6) — тонкие адаптеры
//! к ЖИВОМУ демону по HTTP (D-P7-4), а не прямая запись `queue.json`. Клиент живёт рядом
//! с сервером, чтобы не дублировать разбор ответа в каждом мосте.
//!
//! Мосты ОБЯЗАНЫ слать `Origin` (D-P7-2: Rust строже C# — без Origin любой не-GET
//! получает 403; прецедент C# — Mcp.cs:134, Program.cs:1415).

use std::fmt;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
use studio_core::Settings;

use crate::http::request::Limits;

/// Запас на гонку с серверным бюджетом обработчика (см. [`bridge_timeout`]).
const HANDLER_RACE_MARGIN: Duration = Duration::from_secs(2);

/// Таймаут моста: `max(api_timeout_sec, api_handler_timeout_sec) + 2 с`, обе величины —
/// после нормализации [`Limits::from_settings`] (≤ 0 → дефолты `Settings::default`:
/// 5 с / 30 с; раньше клиент брал только `api_timeout_sec` и ≤ 0 ужимал в `max(1)`).
///
/// Зачем `max` с handler-бюджетом: бюджет обработчика на сервере — `api_handler_timeout_sec`
/// (30 с по умолчанию; превышение → 503, `http/router.rs` `run_handler`), а лёгкий
/// `api_timeout_sec` (5 с) — лишь сокетный/parse-таймаут сервера. Тяжёлый `BuildJob`
/// дольше 5 с клиент раньше обрекал на собственный таймаут, хотя сервер доходил до
/// `enqueue`: задача оказывалась в очереди при ошибке у агента, повтор — дубль.
/// Эталон C# — `Mcp.cs:15`: `HttpClient.Timeout = 30 с` (та же величина, что handler-бюджет).
/// Запас 2 с — на гонку ровно на границе handler-бюджета: серверный 503 end-to-end (поток →
/// канал → запись ответа → чтение клиентом) обязан успеть дойти до моста, пока мост ещё ждёт.
fn bridge_timeout(settings: &Settings) -> Duration {
    let limits = Limits::from_settings(settings);
    limits
        .io_timeout
        .max(limits.handler_timeout)
        .saturating_add(HANDLER_RACE_MARGIN)
}

/// Сколько раз и с каким шагом ждать поднятия демона (Mcp.cs:321–328: 30 × 500 мс).
const AUTOSTART_POLLS: u32 = 30;
const AUTOSTART_INTERVAL: Duration = Duration::from_millis(500);

/// Ошибка обращения к демону (`anyhow` — на стороне вызывающего: бинарь, AGENTS.md).
#[derive(Debug)]
pub enum ClientError {
    /// Демон не слушает порт (connect отклонён / таймаут) — «окно AI Studio закрылось».
    NotRunning,
    /// Ответ не разобрался как HTTP/1.1 (битые заголовки, нет статусной строки).
    Protocol(String),
    /// Ошибка ввода-вывода после установленного соединения.
    Io(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotRunning => f.write_str("демон AI Studio не запущен"),
            Self::Protocol(why) => write!(f, "ответ демона не разобран: {why}"),
            Self::Io(why) => write!(f, "связь с демоном: {why}"),
        }
    }
}

impl std::error::Error for ClientError {}

/// Клиент демона: адрес — `Settings::daemon_port` (только loopback; D-P7-1).
#[derive(Debug, Clone)]
pub struct Client {
    addr: SocketAddr,
    timeout: Duration,
}

impl Client {
    /// Клиент по настройкам студии: порт — из конфига (AGENTS.md: числа не хардкодятся);
    /// таймаут — [`bridge_timeout`] (покрывает серверный handler-бюджет + запас на 503).
    #[must_use]
    pub fn new(settings: &Settings) -> Self {
        Self {
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, settings.daemon_port)),
            timeout: bridge_timeout(settings),
        }
    }

    /// Клиент на явный адрес — тесты (живой демон на ephemeral-порту); таймаут — тот же
    /// [`bridge_timeout`], чтобы тест не зависал на битом конфиге.
    #[must_use]
    pub fn at(addr: SocketAddr, settings: &Settings) -> Self {
        Self {
            addr,
            timeout: bridge_timeout(settings),
        }
    }

    /// Адрес, на который смотрит клиент (лог/диагностика).
    #[must_use]
    pub const fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// `Origin` демона (D-P7-2: allowlist сервера — `http://127.0.0.1:<порт>`).
    #[must_use]
    pub fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    /// `GET path` → (статус, JSON-тело). Не-JSON/пустое тело → [`Value::Null`].
    ///
    /// # Errors
    ///
    /// [`ClientError::NotRunning`] — демон не слушает порт; [`ClientError::Protocol`] —
    /// ответ не HTTP/1.1; [`ClientError::Io`] — обрыв после соединения.
    pub fn get_json(&self, path: &str) -> Result<(u16, Value), ClientError> {
        self.request("GET", path, None)
    }

    /// `POST path` с JSON-телом → (статус, JSON-тело); 4xx/5xx возвращаются как `Ok`
    /// (тело важнее кода: отказ `BuildJob` — 409 + `error` в теле, Dashboard.cs:302–306).
    ///
    /// # Errors
    ///
    /// См. [`Self::get_json`]; плюс [`ClientError::Protocol`], если тело не сериализуется.
    pub fn post_json(&self, path: &str, body: &Value) -> Result<(u16, Value), ClientError> {
        let bytes =
            serde_json::to_vec(body).map_err(|err| ClientError::Protocol(err.to_string()))?;
        self.request("POST", path, Some(&bytes))
    }

    /// Один запрос: `Connection: close` (ответ читается до Content-Length, без keep-alive —
    /// мосты шлют запросы по одному, переиспользование соединения не нужно).
    fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<(u16, Value), ClientError> {
        let mut stream = TcpStream::connect_timeout(&self.addr, self.timeout).map_err(|err| {
            match err.kind() {
                io::ErrorKind::ConnectionRefused
                | io::ErrorKind::TimedOut
                | io::ErrorKind::WouldBlock => ClientError::NotRunning,
                _ => ClientError::Io(err.to_string()),
            }
        })?;
        stream
            .set_read_timeout(Some(self.timeout))
            .map_err(|err| ClientError::Io(err.to_string()))?;
        stream
            .set_write_timeout(Some(self.timeout))
            .map_err(|err| ClientError::Io(err.to_string()))?;

        let mut head = format!(
            "{method} {path} HTTP/1.1\r\n\
             Host: 127.0.0.1:{}\r\n\
             Origin: {}\r\n\
             Connection: close\r\n",
            self.addr.port(),
            self.origin()
        );
        if method != "GET" {
            head.push_str("Content-Type: application/json\r\n");
        }
        if let Some(body) = body {
            // write! в String не падает (fmt::Write); ошибка невозможна — не Result.
            let _ = write!(head, "Content-Length: {}\r\n", body.len());
        }
        head.push_str("\r\n");
        stream
            .write_all(head.as_bytes())
            .map_err(|err| ClientError::Io(err.to_string()))?;
        if let Some(body) = body {
            stream
                .write_all(body)
                .map_err(|err| ClientError::Io(err.to_string()))?;
        }
        stream
            .flush()
            .map_err(|err| ClientError::Io(err.to_string()))?;

        let (status, body) = read_response(&mut stream)?;
        let value = if body.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&body).unwrap_or(Value::Null)
        };
        Ok((status, value))
    }
}

/// Прочитать ответ: заголовки до `\r\n\r\n`, тело — ровно `Content-Length` байт.
fn read_response(stream: &mut TcpStream) -> Result<(u16, Vec<u8>), ClientError> {
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0_u8; 4096];
    let head_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        let n = stream
            .read(&mut chunk)
            .map_err(|err| ClientError::Io(err.to_string()))?;
        if n == 0 {
            return Err(ClientError::Protocol(
                "соединение закрыто до заголовков".into(),
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| ClientError::Protocol(format!("нет статусной строки: {head:?}")))?;
    let length = head
        .lines()
        .skip(1)
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < length {
        let n = stream
            .read(&mut chunk)
            .map_err(|err| ClientError::Io(err.to_string()))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(length);
    Ok((status, body))
}

/// encodeURIComponent для query-параметра (id задачи — 8 hex, но клиент не верит на слово).
/// Общий для мостов фазы 7 (MCP 7.5, ACP 7.6).
#[must_use]
pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(char::from(*b));
            }
            _ => {
                // write! в String не падает (fmt::Write); ошибка невозможна — не Result.
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Поднять демон, если он не отвечает (паритет C# `EnsureServer`, Mcp.cs:321–328):
/// `exe --no-window` в фоне → опрос `/api/health` 30 × 500 мс.
///
/// # Errors
///
/// Строка-причина для «ERROR …»: exe не запустился или демон не ответил за 15 с.
pub fn ensure_daemon(api: &Client, exe: &Path) -> Result<(), String> {
    if api.get_json("/api/health").is_ok() {
        return Ok(());
    }
    std::process::Command::new(exe)
        .arg("--no-window")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|err| format!("не удалось запустить демон ({}): {err}", exe.display()))?;
    for _ in 0..AUTOSTART_POLLS {
        if api.get_json("/api/health").is_ok() {
            return Ok(());
        }
        std::thread::sleep(AUTOSTART_INTERVAL);
    }
    Err(format!(
        "AI Studio не запустилась — проверь демон на {} (START.bat)",
        api.addr()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_escapes_non_id_chars() {
        assert_eq!(url_encode("8cd10000"), "8cd10000", "id как есть");
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
    }

    /// Таймаут моста = `max(api, handler)` после нормализации `Limits` (≤ 0 → дефолты
    /// 5/30) + 2 с запаса на гонку с серверным 503 (см. `bridge_timeout`).
    #[test]
    fn timeout_covers_handler_budget_plus_margin() {
        let cases: [(i32, i32, u64); 5] = [
            (5, 30, 32),  // дефолты: handler-бюджет 30 с + запас 2 с
            (60, 30, 62), // api > handler: берётся api + запас
            (5, 0, 32),   // handler ≤ 0 → дефолт 30 → 32 (не max(1))
            (5, 5, 7),    // равные бюджеты + запас
            (0, 0, 32),   // оба ≤ 0 → дефолты 5/30 → 32 (асимметрия «0 → 1» устранена)
        ];
        for (api, handler, expected) in cases {
            let mut settings = Settings::default();
            settings.api_timeout_sec = api;
            settings.api_handler_timeout_sec = handler;
            let client = Client::new(&settings);
            assert_eq!(
                client.timeout,
                Duration::from_secs(expected),
                "api_timeout_sec={api}, api_handler_timeout_sec={handler}"
            );
        }
    }

    #[test]
    fn origin_matches_daemon_allowlist() {
        let settings = Settings::default();
        let client = Client::at(SocketAddr::from((Ipv4Addr::LOCALHOST, 8191)), &settings);
        assert_eq!(client.origin(), "http://127.0.0.1:8191");
    }
}
