//! Минимальный HTTP/1.1-клиент поверх `TcpStream` (паттерн repo: studio-cli ходит в демон
//! тем же сырым TCP — `send_and_read`, studio-cli main.rs:259).
//!
//! Движки студии отдают предсказуемый поднабор: тело с `Content-Length` или chunked,
//! один запрос — один ответ, `Connection: close`. Пул соединений C# `HttpClient` здесь не
//! нужен: каждый вызов адаптера открывает своё соединение (частота низкая — один POST
//! `/prompt` на вариант генерации, Program.cs:757–797).
//!
//! Таймауты — на каждый вызов ([`HttpClient::get`]/[`HttpClient::post_json`] и стриминговый
//! [`HttpClient::post_json_stream`]) через `tokio::time::timeout`; отмена —
//! [`tokio_util::sync::CancellationToken`].

use std::fmt::Write as _;
use std::io;
use std::time::Duration;

use serde_json::Value;
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpStream, lookup_host};
use tokio_util::sync::CancellationToken;

/// Ошибки транспортного уровня (соединение, ответ, разбор).
#[derive(Debug, Error)]
pub enum HttpError {
    /// Соединение не установлено или оборвалось (C#: `HttpRequestException` без ответа →
    /// retryable, Comfy.cs:180).
    #[error("соединение не удалось: {0}")]
    Connect(String),
    /// Ответ пришёл не HTTP/1.x (ожидали статусную строку `HTTP/1.1 NNN`).
    #[error("не HTTP-ответ: {0}")]
    BadResponse(String),
    /// Тело не разобрано: chunked-кадры повреждены или JSON невалиден.
    #[error("битое тело ответа: {0}")]
    BadBody(String),
    /// Адрес движка не разобран (ожидали `http://host[:port]`; https локальным движкам не нужен).
    #[error("не удалось разобрать адрес движка «{0}»: нужна схема http://host[:порт]")]
    BadUrl(String),
    /// Таймаут запроса (C#: `TimeoutException` → retryable, Comfy.cs:179).
    #[error("таймаут запроса к движку ({0} с)")]
    Timeout(u64),
    /// Отмена владельцем (C#: `OperationCanceledException`).
    #[error("отменено")]
    Cancelled,
    /// Ввод-вывод сокета.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Заголовок ответа (имя в нижнем регистре).
pub(crate) type Headers = Vec<(String, String)>;

/// Найти заголовок (регистронезависимо — C# `HttpHeaders` игнорирует регистр имён).
pub(crate) fn header<'h>(headers: &'h Headers, name: &str) -> Option<&'h str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Ответ с полностью прочитанным телом.
#[derive(Debug, Clone)]
pub struct SimpleResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl SimpleResponse {
    /// 2xx — успех (C#: `resp.IsSuccessStatusCode`).
    #[must_use]
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Тело как JSON (C#: `JsonNode.Parse`).
    ///
    /// # Errors
    ///
    /// [`HttpError::BadBody`] — тело не JSON.
    pub fn json(&self) -> Result<Value, HttpError> {
        serde_json::from_slice(&self.body).map_err(|e| HttpError::BadBody(e.to_string()))
    }

    /// Тело как текст (C#: `ReadAsStringAsync`).
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Стриминговый ответ: заголовки прочитаны, тело читается по строкам (NDJSON Ollama —
/// Llm.cs:61–72). Владеет сокетом.
pub struct StreamResponse {
    pub status: u16,
    body: BodyStream,
}

impl StreamResponse {
    /// 2xx — успех.
    #[must_use]
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Прочитать остаток тела как текст (сообщение об ошибке: C# `ReadAsStringAsync`,
    /// Llm.cs:60).
    ///
    /// # Errors
    ///
    /// [`HttpError`] — сокет или битый chunked-кадр.
    pub async fn read_all_text(&mut self) -> Result<String, HttpError> {
        let mut out = String::new();
        while let Some(line) = self.body.read_line().await? {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&line);
        }
        Ok(out)
    }

    /// Следующая строка тела без `\n`; `None` — конец тела. Chunked-декодирование
    /// прозрачно (строка может попадать между кадрами — буферизуем).
    ///
    /// # Errors
    ///
    /// [`HttpError`] — сокет или битый chunk-заголовок.
    pub async fn read_line(&mut self) -> Result<Option<String>, HttpError> {
        self.body.read_line().await
    }
}

/// HTTP-клиент до одного адреса движка (`ComfyUI` :8188 / Ollama :11434 — из
/// [`studio_core::Settings`]).
#[derive(Debug, Clone)]
pub struct HttpClient {
    host: String,
    port: u16,
}

impl HttpClient {
    /// Разобрать `http://host[:port]` (C# `new Uri(s.ComfyUrl)`, Comfy.cs:20).
    ///
    /// # Errors
    ///
    /// [`HttpError::BadUrl`] — схема не `http` или адрес не разобран.
    pub fn from_url(url: &str) -> Result<Self, HttpError> {
        let rest = url
            .strip_prefix("http://")
            .ok_or_else(|| HttpError::BadUrl(url.to_string()))?;
        let hostport = rest.split('/').next().unwrap_or_default();
        let (host, port) = match hostport.rsplit_once(':') {
            Some((h, p)) => (
                h,
                p.parse::<u16>()
                    .map_err(|_| HttpError::BadUrl(url.to_string()))?,
            ),
            None => (hostport, 80),
        };
        if host.is_empty() {
            return Err(HttpError::BadUrl(url.to_string()));
        }
        Ok(Self {
            host: host.to_string(),
            port,
        })
    }

    /// Адрес (host, port) — для логов и тестов.
    #[must_use]
    pub fn addr(&self) -> (&str, u16) {
        (&self.host, self.port)
    }

    /// Открыть сокет к движку (сырой — для WebSocket-рукопожатия, [`crate::ws`]).
    ///
    /// # Errors
    ///
    /// [`HttpError::Connect`] — адрес не резолвится или соединение отказано.
    pub async fn connect(&self) -> Result<TcpStream, HttpError> {
        let addrs = lookup_host((self.host.as_str(), self.port))
            .await
            .map_err(|e| HttpError::Connect(e.to_string()))?;
        let mut last = None;
        for addr in addrs {
            match TcpStream::connect(addr).await {
                Ok(s) => return Ok(s),
                Err(e) => last = Some(e),
            }
        }
        Err(HttpError::Connect(last.map_or_else(
            || "нет адресов".to_string(),
            |e| e.to_string(),
        )))
    }

    /// GET с таймаутом (C#: `http.GetStringAsync(path, cts.Token)`).
    ///
    /// # Errors
    ///
    /// [`HttpError`] — соединение, таймаут, отмена, разбор.
    pub async fn get(
        &self,
        path: &str,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<SimpleResponse, HttpError> {
        self.request("GET", path, None, timeout, cancel).await
    }

    /// POST с JSON-телом (C#: `http.PostAsJsonAsync(path, body)`).
    ///
    /// # Errors
    ///
    /// [`HttpError`] — соединение, таймаут, отмена, разбор.
    pub async fn post_json(
        &self,
        path: &str,
        body: &Value,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<SimpleResponse, HttpError> {
        let raw = serde_json::to_vec(body).map_err(|e| HttpError::BadBody(e.to_string()))?;
        self.request("POST", path, Some(&raw), timeout, cancel)
            .await
    }

    /// POST с JSON-телом и потоковым чтением ответа (C# `ChatAsync`:
    /// `HttpCompletionOption.ResponseHeadersRead`, Llm.cs:59 — заголовки сразу, тело
    /// по строкам). Таймаут покрывает соединение и заголовки; таймауты строк — на
    /// вызывающем (Llm.cs:58,65: 180 с до первой загрузки, 60 с между строками).
    ///
    /// # Errors
    ///
    /// [`HttpError`] — соединение, таймаут заголовков, отмена.
    pub async fn post_json_stream(
        &self,
        path: &str,
        body: &Value,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<StreamResponse, HttpError> {
        let raw = serde_json::to_vec(body).map_err(|e| HttpError::BadBody(e.to_string()))?;
        let fut = self.stream_inner("POST", path, &raw);
        tokio::select! {
            res = fut => res,
            () = cancel.cancelled() => Err(HttpError::Cancelled),
            () = tokio::time::sleep(timeout) => Err(HttpError::Timeout(timeout.as_secs())),
        }
    }

    /// Запрос целиком: соединиться, отправить, прочитать тело (до `timeout`; отмена — `cancel`).
    ///
    /// # Errors
    ///
    /// [`HttpError`] — см. [`Self::connect`], [`HttpError::Timeout`], [`HttpError::Cancelled`].
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
        timeout: Duration,
        cancel: &CancellationToken,
    ) -> Result<SimpleResponse, HttpError> {
        let fut = self.request_inner(method, path, body);
        tokio::select! {
            res = fut => res,
            () = cancel.cancelled() => Err(HttpError::Cancelled),
            () = tokio::time::sleep(timeout) => Err(HttpError::Timeout(timeout.as_secs())),
        }
    }

    async fn request_inner(
        &self,
        method: &str,
        path: &str,
        body: Option<&[u8]>,
    ) -> Result<SimpleResponse, HttpError> {
        let stream = self.connect().await?;
        let mut reader = BufReader::new(stream);
        write_request(&mut reader, method, path, body).await?;
        let (status, headers) = read_headers(&mut reader).await?;
        let mut body_stream = BodyStream::from_headers(reader, &headers);
        let bytes = body_stream.read_all().await?;
        Ok(SimpleResponse {
            status,
            body: bytes,
        })
    }

    async fn stream_inner(
        &self,
        method: &str,
        path: &str,
        body: &[u8],
    ) -> Result<StreamResponse, HttpError> {
        let stream = self.connect().await?;
        let mut reader = BufReader::new(stream);
        write_request(&mut reader, method, path, Some(body)).await?;
        let (status, headers) = read_headers(&mut reader).await?;
        Ok(StreamResponse {
            status,
            body: BodyStream::from_headers(reader, &headers),
        })
    }
}

/// Записать запрос: request-line + Host + (Content-Type/Content-Length) + пустая строка.
///
/// `Connection: close` — один запрос на соединение.
///
/// # Errors
///
/// [`HttpError::Io`] — сокет.
pub(crate) async fn write_request(
    stream: &mut BufReader<TcpStream>,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
) -> Result<(), HttpError> {
    let host = stream
        .get_ref()
        .peer_addr()
        .map_or_else(|_| "127.0.0.1".to_string(), |a| a.to_string());
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    if let Some(b) = body {
        head.push_str("Content-Type: application/json\r\n");
        // write! вместо push_str(&format!()) — clippy::format_push_string; String не ошибается
        let _ = write!(head, "Content-Length: {}\r\n", b.len());
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    if let Some(b) = body {
        stream.write_all(b).await?;
    }
    stream.flush().await?;
    Ok(())
}

/// Прочитать статусную строку и заголовки до `\r\n\r\n`. Имена заголовков — в нижнем регистре.
///
/// # Errors
///
/// [`HttpError::BadResponse`] — нет статусной строки `HTTP/1.x`; [`HttpError::Io`].
pub(crate) async fn read_headers(
    stream: &mut BufReader<TcpStream>,
) -> Result<(u16, Headers), HttpError> {
    let mut line = String::new();
    stream.read_line(&mut line).await?;
    let mut parts = line.split_whitespace();
    let version = parts
        .next()
        .ok_or_else(|| HttpError::BadResponse("пустой ответ".to_string()))?;
    if !version.starts_with("HTTP/") {
        return Err(HttpError::BadResponse(line));
    }
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| HttpError::BadResponse(line.clone()))?;
    let mut headers = Headers::new();
    loop {
        line.clear();
        if stream.read_line(&mut line).await? == 0 {
            break; // EOF до конца заголовков
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_lowercase(), value.trim().to_string()));
        }
    }
    Ok((status, headers))
}

/// Тело ответа: точное чтение по `Content-Length`, chunked-декодирование или чтение до EOF.
pub(crate) struct BodyStream {
    stream: BufReader<TcpStream>,
    chunked: bool,
    /// Сколько байт ещё в текущем chunk-е (chunked-режим).
    chunk_left: usize,
    /// Раскодированные ещё не отданные байты (строка может лежать между кадрами).
    buf: Vec<u8>,
    pos: usize,
    eof: bool,
}

impl BodyStream {
    fn from_headers(stream: BufReader<TcpStream>, headers: &Headers) -> Self {
        let chunked = header(headers, "transfer-encoding")
            .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
        Self {
            stream,
            chunked,
            chunk_left: 0,
            buf: Vec::new(),
            pos: 0,
            eof: false,
        }
    }

    /// Тело целиком (для `SimpleResponse`): chunked — раскодировать, иначе — до EOF
    /// (при `Connection: close` это эквивалентно `Content-Length`).
    ///
    /// # Errors
    ///
    /// [`HttpError::BadBody`] — битый chunk-заголовок; [`HttpError::Io`].
    pub(crate) async fn read_all(&mut self) -> Result<Vec<u8>, HttpError> {
        let mut out = Vec::new();
        loop {
            // сначала отдаём накопленное, потом добавляем
            out.extend_from_slice(&self.buf[self.pos..]);
            self.buf.clear();
            self.pos = 0;
            if !self.fill().await? {
                return Ok(out);
            }
        }
    }

    /// Строка тела без `\n`; `None` — конец. Chunked-кадры прозрачны.
    ///
    /// # Errors
    ///
    /// [`HttpError::BadBody`] — битый chunk-заголовок; [`HttpError::Io`].
    pub(crate) async fn read_line(&mut self) -> Result<Option<String>, HttpError> {
        loop {
            if let Some(rel) = self.buf[self.pos..].iter().position(|&b| b == b'\n') {
                let end = self.pos + rel;
                let mut line = self.buf[self.pos..end].to_vec();
                if line.last() == Some(&b'\n') {
                    line.pop();
                }
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                self.pos = end + 1;
                self.maybe_compact();
                return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
            }
            if !self.fill().await? {
                // EOF: остаток без `\n` — отдаём один раз (как .NET ReadLineAsync), потом None
                if self.pos < self.buf.len() {
                    let line = self.buf[self.pos..].to_vec();
                    self.pos = self.buf.len();
                    return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
                }
                return Ok(None);
            }
        }
    }

    fn maybe_compact(&mut self) {
        if self.pos > 4096 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
    }

    /// Дать ещё байт в `buf`; `false` — конец тела.
    async fn fill(&mut self) -> Result<bool, HttpError> {
        if self.eof {
            return Ok(false);
        }
        if !self.chunked {
            let mut tmp = vec![0u8; 8192];
            let n = self.stream.read(&mut tmp).await?;
            if n == 0 {
                self.eof = true;
                return Ok(false);
            }
            self.buf.extend_from_slice(&tmp[..n]);
            return Ok(true);
        }
        // chunked: заголовок размера, данные, CRLF
        while self.chunk_left == 0 {
            let mut size_line = String::new();
            let n = self.stream.read_line(&mut size_line).await?;
            if n == 0 {
                self.eof = true;
                return Ok(false);
            }
            let size_str = size_line
                .trim_end()
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            let size = usize::from_str_radix(&size_str, 16)
                .map_err(|_| HttpError::BadBody(size_line.clone()))?;
            if size == 0 {
                // trailer: до пустой строки
                loop {
                    let mut t = String::new();
                    if self.stream.read_line(&mut t).await? == 0 {
                        self.eof = true;
                        return Ok(false);
                    }
                    if t == "\r\n" || t == "\n" {
                        self.eof = true;
                        return Ok(false);
                    }
                }
            }
            self.chunk_left = size;
        }
        let mut tmp = vec![0u8; self.chunk_left.min(8192)];
        let n = self.stream.read(&mut tmp).await?;
        if n == 0 {
            self.eof = true;
            return Ok(false);
        }
        self.chunk_left -= n;
        self.buf.extend_from_slice(&tmp[..n]);
        if self.chunk_left == 0 {
            // CRLF после данных chunk-а
            let mut crlf = [0u8; 2];
            let _ = self.stream.read_exact(&mut crlf).await;
        }
        Ok(true)
    }
}
