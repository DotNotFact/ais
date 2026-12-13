//! Рукописный парсер запроса HTTP/1.1 (решение D-P7-1: без `hyper`/`reqwest`/`axum` —
//! прецедент studio-media `http.rs`, decisions:144 п.4; малая поверхность зависимостей,
//! размер exe 159,5 КБ profile "s").
//!
//! Разбор: request-line → заголовки → тело по `Content-Length`. ВСЁ с лимитами
//! ([`Limits`] — числа из [`studio_core::Settings`], D-P7-8): переполнение/битый запрос →
//! [`HttpError`] (400/408/413/431/501), а не паника и не переполнение памяти.
//!
//! Защита от медленных клиентов (slow-loris): дедлайн разбора + socket-таймауты ставит
//! [`crate::http::server`]; строки читаются ОГРАНИЧЕННО — гигантская строка без `\n`
//! не съест память (std `read_line` не ограничен — здесь свой ограниченный чит).
//!
//! Тело — сырые байты ([`Request::body`]); JSON-объект — по требованию
//! ([`Request::json_object`], паритет C# `Body()`, Dashboard.cs:422–427): загрузка файлов
//! (`/api/upload`, Dashboard.cs:366–373) потребляет сырые байты, не JSON.

use std::io::BufRead;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};
use studio_core::Settings;

use crate::http::error::HttpError;

// ─────────────────────────────── Лимиты ───────────────────────────────

/// Лимиты и таймауты запроса — из [`Settings`] (D-P7-8: числа только в конфиге).
/// Несмысленные значения (≤ 0) — дефолты [`Settings::default`] (страховка: лимит всегда
/// положительный, числа из конфига не теряются).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Таймаут сокета + дедлайн разбора + пауза keep-alive (`Settings::api_timeout_sec`).
    pub io_timeout: Duration,
    /// Бюджет выполнения обработчика (`Settings::api_handler_timeout_sec`).
    pub handler_timeout: Duration,
    /// Максимальный размер тела (`Settings::api_max_body_bytes`).
    pub max_body: usize,
    /// Максимальный размер блока заголовков, байт, включая request-line
    /// (`Settings::api_max_header_bytes`).
    pub max_header_bytes: usize,
    /// Максимальное число строк заголовков (`Settings::api_max_header_count`).
    pub max_header_count: usize,
}

impl Limits {
    /// Лимиты из настроек (дефолты — `Settings::default`; ≤ 0 в конфиге — тоже дефолт).
    pub fn from_settings(settings: &Settings) -> Self {
        let d = Settings::default();
        let positive = |value: i64, default: i64| if value > 0 { value } else { default };
        let seconds = |value: i32, default: i32| {
            u64::try_from(positive(i64::from(value), i64::from(default))).unwrap_or(1)
        };
        let size = |value: i64, default: i64| {
            usize::try_from(positive(value, default)).unwrap_or(usize::MAX)
        };
        Self {
            io_timeout: Duration::from_secs(seconds(settings.api_timeout_sec, d.api_timeout_sec)),
            handler_timeout: Duration::from_secs(seconds(
                settings.api_handler_timeout_sec,
                d.api_handler_timeout_sec,
            )),
            max_body: size(settings.api_max_body_bytes, d.api_max_body_bytes),
            max_header_bytes: size(settings.api_max_header_bytes, d.api_max_header_bytes),
            max_header_count: size(
                i64::from(settings.api_max_header_count),
                i64::from(d.api_max_header_count),
            ),
        }
    }
}

// ─────────────────────────────── Метод ───────────────────────────────

/// Метод запроса. Контракт студии (parity-map:71) — GET (чтение) и POST (действие);
/// прочие — [`Method::Other`] (маршрутизация → 405; Rust строже C#: switch Dashboard.cs
/// метод-агностичен, здесь — явный контракт).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Method {
    /// `GET` — чтение; Origin-гейт НЕ применяется (read-only, D-P7-2).
    Get,
    /// `POST` — действие; Origin обязателен (D-P7-2).
    Post,
    /// Прочий метод (сырая строка) — 405 после Origin-гейта.
    Other(String),
}

impl Method {
    /// Разбор метода request-line: RFC 9110 — токен из букв; мусор (цифры/спейсы/пусто)
    /// → [`HttpError::BadRequest`].
    fn parse(raw: &str) -> Result<Self, HttpError> {
        if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_alphabetic()) {
            return Err(HttpError::BadRequest(format!(
                "некорректный метод: {raw:?}"
            )));
        }
        Ok(match raw {
            "GET" => Self::Get,
            "POST" => Self::Post,
            other => Self::Other(other.to_owned()),
        })
    }
}

// ─────────────────────────────── Запрос ───────────────────────────────

/// HTTP-запрос: метод, путь, query, заголовки (имена — в нижнем регистре), тело.
/// Владеет данными (передаётся в поток-обработчик).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    method: Method,
    /// Исходный target (path + query) — для логов.
    target: String,
    /// Путь без query (`/api/state`). Точное строковое сравнение в маршрутизации —
    /// нормализацию делает песочница 7.3 (файлы), для маршрутов точного совпадения не нужна.
    path: String,
    /// Query без `?` (пусто, если нет). Разбор параметров query — задача 7.3.
    query: String,
    /// Версия: 0 — HTTP/1.0, 1 — HTTP/1.1 (семантика keep-alive — [`Request::wants_close`]).
    version: u8,
    /// Заголовки: `(имя_в_нижнем_регистре, значение)`; дубликаты сохранены
    /// (проверки — Content-Length/Origin).
    headers: Vec<(String, String)>,
    /// Тело запроса (сырые байты; лимит — [`Limits::max_body`]).
    body: Vec<u8>,
}

impl Request {
    /// Метод запроса.
    #[must_use]
    pub const fn method(&self) -> &Method {
        &self.method
    }

    /// Путь без query (для маршрутизации — точное сравнение).
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Query без `?` (пусто, если нет).
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Исходный target (path + query).
    #[must_use]
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Все заголовки: `(имя_в_нижнем_регистре, значение)` (дубликаты сохранены).
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Первый заголовок с данным именем (регистронезависимо: имена хранятся в нижнем
    /// регистре, запрос — в любом; RFC 9110 §5.1).
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(header_name, _)| header_name.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Тело запроса (сырые байты — для загрузок файлов, `/api/upload`).
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Тело запроса как JSON-объект (паритет C# `Body()`, Dashboard.cs:422–427):
    /// пустое тело → пустой объект; не-объект (массив/скаляр) или не-JSON →
    /// [`HttpError::BadJsonBody`] (→ 400). Разбор — по требованию и внутри HTTP-слоя
    /// (7.3 отдаёт результат напрямую в [`crate::ReadFacade::enqueue`], read.rs:563 —
    /// `&serde_json::Map`).
    ///
    /// # Errors
    ///
    /// [`HttpError::BadJsonBody`] — тело не разобрано в JSON-объект.
    pub fn json_object(&self) -> Result<Map<String, Value>, HttpError> {
        if self.body.is_empty() {
            return Ok(Map::new());
        }
        let value: Value = serde_json::from_slice(&self.body)
            .map_err(|e| HttpError::BadJsonBody(e.to_string()))?;
        value
            .as_object()
            .cloned()
            .ok_or_else(|| HttpError::BadJsonBody("ожидался JSON-объект".to_owned()))
    }

    /// Закрывать ли соединение после ответа (RFC 9110 §9.3.1/§9.6): `Connection: close`
    /// от клиента; HTTP/1.0 без `Connection: keep-alive` (дефолт 1.0 — close).
    #[must_use]
    pub fn wants_close(&self) -> bool {
        let connection: Vec<String> = self
            .headers
            .iter()
            .filter(|(name, _)| name == "connection")
            .map(|(_, value)| value.to_ascii_lowercase())
            .collect();
        let has_close = connection.iter().any(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|token| token == "close")
        });
        let has_keep_alive = connection.iter().any(|value| {
            value
                .split(',')
                .map(str::trim)
                .any(|token| token == "keep-alive")
        });
        if self.version == 1 {
            has_close // HTTP/1.1: keep-alive по умолчанию
        } else {
            !has_keep_alive // HTTP/1.0: close по умолчанию
        }
    }
}

// ─────────────────────────────── Парсер ───────────────────────────────

/// Разобрать запрос из потока. `deadline` — общий дедлайн разбора (защита от slow-loris:
/// медленный клиент → [`HttpError::Timeout`], а не вечное ожидание); socket-таймауты
/// чтения ставит [`crate::http::server`]. Ограничение строк — по [`Limits::max_header_bytes`].
///
/// # Errors
///
/// [`HttpError::BadRequest`] (400) — битый запрос; [`HttpError::HeadersTooLarge`] (431) —
/// переполнение заголовков; [`HttpError::BodyTooLarge`] (413) — тело больше лимита (не читается);
/// [`HttpError::Timeout`] (408) — дедлайн/socket-таймаут; [`HttpError::ChunkedUnsupported`]
/// (501); [`HttpError::Io`] — сокет.
pub(crate) fn parse_request(
    reader: &mut impl BufRead,
    deadline: Instant,
    limits: &Limits,
) -> Result<Request, HttpError> {
    let request_line = read_line(reader, deadline, limits)?;
    let (method, target, version) = parse_request_line(&request_line)?;
    let headers = parse_headers(reader, deadline, limits, request_line.len(), version)?;
    // chunked-тело не поддерживается (501): клиенты контракта шлют Content-Length.
    if headers.iter().any(|(name, _)| name == "transfer-encoding") {
        return Err(HttpError::ChunkedUnsupported);
    }
    let content_length = content_length(&headers, limits)?;
    let body = read_body(reader, deadline, limits, content_length)?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Ok(Request {
        method,
        target: target.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        version,
        headers,
        body,
    })
}

/// Request-line: `METHOD SP target SP HTTP/version` (ровно 3 токена). Только
/// origin-form (`/path?query`): absolute-form («http://…») — это запрос прокси, демон
/// им не прокси; управляющие символы в target — отказ (защита от request smuggling).
fn parse_request_line(request_line: &str) -> Result<(Method, &str, u8), HttpError> {
    let mut parts = request_line.split_ascii_whitespace();
    let (Some(method_raw), Some(target), Some(version_raw), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(HttpError::BadRequest(format!(
            "некорректная request-line: {request_line:?}"
        )));
    };
    let method = Method::parse(method_raw)?;
    if !target.starts_with('/') {
        return Err(HttpError::BadRequest(format!(
            "некорректный target: {target:?}"
        )));
    }
    if target.bytes().any(|b| b.is_ascii_control()) {
        return Err(HttpError::BadRequest(
            "target содержит управляющие символы".to_owned(),
        ));
    }
    let version = match version_raw {
        "HTTP/1.1" => 1,
        "HTTP/1.0" => 0,
        other => {
            return Err(HttpError::BadRequest(format!(
                "неподдерживаемая версия HTTP: {other}"
            )));
        }
    };
    Ok((method, target, version))
}

/// Заголовки до пустой строки; имена — в нижний регистр (RFC 9110 §5.1). Лимиты:
/// число строк и суммарный размер блока (с request-line) — переполнение → 431.
/// HTTP/1.1 требует Host (RFC 9110 §3.2 → 400); HTTP/1.0 — нет.
fn parse_headers(
    reader: &mut impl BufRead,
    deadline: Instant,
    limits: &Limits,
    request_line_len: usize,
    version: u8,
) -> Result<Vec<(String, String)>, HttpError> {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut head_bytes = request_line_len + 2; // request-line + CRLF
    loop {
        let line = read_line(reader, deadline, limits)?;
        head_bytes += line.len() + 2;
        if line.is_empty() {
            break;
        }
        if headers.len() >= limits.max_header_count {
            return Err(HttpError::HeadersTooLarge(format!(
                "больше {} строк заголовков",
                limits.max_header_count
            )));
        }
        if head_bytes > limits.max_header_bytes {
            return Err(HttpError::HeadersTooLarge(format!(
                "блок заголовков больше {} байт",
                limits.max_header_bytes
            )));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(HttpError::BadRequest(format!(
                "некорректный заголовок: {line:?}"
            )));
        };
        let name = name.trim();
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| !b.is_ascii_control() && !b.is_ascii_whitespace())
        {
            return Err(HttpError::BadRequest(format!(
                "некорректное имя заголовка: {name:?}"
            )));
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    // RFC 9110 §3.2: дубль Host → 400 (любая версия); HTTP/1.1 без Host → 400.
    let host_count = headers.iter().filter(|(name, _)| name == "host").count();
    if host_count > 1 {
        return Err(HttpError::BadRequest(
            "дублирующийся заголовок Host".to_owned(),
        ));
    }
    if version == 1 && host_count == 0 {
        return Err(HttpError::BadRequest(
            "запрос HTTP/1.1 без заголовка Host".to_owned(),
        ));
    }
    Ok(headers)
}

/// Размер тела из `Content-Length`: нет — 0; дубликаты → 400 (защита от request
/// smuggling, RFC 9110 §8.6); не-число → 400; больше лимита → 413 (тело НЕ читается —
/// отказ до приёма, экономия и защита).
fn content_length(headers: &[(String, String)], limits: &Limits) -> Result<usize, HttpError> {
    let values: Vec<&str> = headers
        .iter()
        .filter(|(name, _)| name == "content-length")
        .map(|(_, value)| value.as_str())
        .collect();
    if values.len() > 1 {
        return Err(HttpError::BadRequest(
            "дублирующийся заголовок Content-Length".to_owned(),
        ));
    }
    let Some(value) = values.first() else {
        return Ok(0);
    };
    // Ведущие нули («005») → 400: защита от рассинхрона парсеров (RFC 9110 §8.6, follow-up 7.2).
    if value.is_empty()
        || (value.len() > 1 && value.starts_with('0'))
        || !value.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(HttpError::BadRequest(format!(
            "некорректный Content-Length: {value:?}"
        )));
    }
    let length: u64 = value
        .parse()
        .map_err(|_| HttpError::BadRequest(format!("некорректный Content-Length: {value:?}")))?;
    if length > u64::try_from(limits.max_body).unwrap_or(u64::MAX) {
        return Err(HttpError::BodyTooLarge {
            limit: limits.max_body,
        });
    }
    Ok(usize::try_from(length).unwrap_or(limits.max_body))
}

/// Тело: ровно `content_length` байт (дедлайн на каждом куске — slow-drip → 408;
/// EOF раньше — 400).
fn read_body(
    reader: &mut impl BufRead,
    deadline: Instant,
    limits: &Limits,
    content_length: usize,
) -> Result<Vec<u8>, HttpError> {
    let mut body = vec![0_u8; content_length];
    let mut filled = 0;
    while filled < content_length {
        if Instant::now() >= deadline {
            return Err(HttpError::Timeout(limits.io_timeout.as_secs()));
        }
        match reader.read(&mut body[filled..]) {
            Ok(0) => {
                return Err(HttpError::BadRequest(
                    "соединение закрыто до конца тела запроса".to_owned(),
                ));
            }
            Ok(n) => filled += n,
            Err(e) if is_timeout(&e) => {
                return Err(HttpError::Timeout(limits.io_timeout.as_secs()));
            }
            Err(e) => return Err(HttpError::Io(e)),
        }
    }
    Ok(body)
}

/// Ошибка чтения — это таймаут? Windows: `SO_RCVTIMEO` даёт `WSAETIMEDOUT` →
/// [`std::io::ErrorKind::TimedOut`]; неблокирующий сокет — `WouldBlock`. Оба — таймаут
/// запроса (408), а не ошибка ввода-вывода (500).
fn is_timeout(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// Прочитать одну строку (до `\n`, без `\r\n`/`\n`), ОГРАНИЧЕННУЮ лимитом заголовков.
///
/// Свой ограниченный чит вместо std `read_line`: `read_line` не ограничен по длине —
/// клиент, льющий гигантскую строку без `\n`, съел бы всю память демона. Чит — по одному
/// байту (`BufReader` буферизует: один sysread на ~8 КБ, побайльный цикл — memcpy из
/// буфера); непрочитанные байты остаются в буфере `BufReader` для следующего вызова
/// (и для тела запроса / следующего запроса keep-alive). Строка не может превысить
/// [`Limits::max_header_bytes`].
///
/// # Errors
///
/// [`HttpError::BadRequest`] — EOF до конца строки; [`HttpError::HeadersTooLarge`] —
/// строка больше лимита; [`HttpError::Timeout`] — дедлайн или socket-таймаут;
/// [`HttpError::Io`] — сокет.
fn read_line(
    reader: &mut impl BufRead,
    deadline: Instant,
    limits: &Limits,
) -> Result<String, HttpError> {
    let mut out: Vec<u8> = Vec::new();
    let mut byte = [0_u8; 1];
    loop {
        if Instant::now() >= deadline {
            return Err(HttpError::Timeout(limits.io_timeout.as_secs()));
        }
        match reader.read(&mut byte) {
            Ok(0) => {
                return Err(HttpError::BadRequest(
                    "соединение закрыто до конца заголовков".to_owned(),
                ));
            }
            Ok(_) => {}
            Err(e) if is_timeout(&e) => {
                return Err(HttpError::Timeout(limits.io_timeout.as_secs()));
            }
            Err(e) => return Err(HttpError::Io(e)),
        }
        if byte[0] == b'\n' {
            // Конец строки: снять хвостовой \r (CRLF — RFC 9110 §5).
            if out.last() == Some(&b'\r') {
                out.pop();
            }
            return Ok(String::from_utf8_lossy(&out).into_owned());
        }
        out.push(byte[0]);
        if out.len() > limits.max_header_bytes {
            return Err(HttpError::HeadersTooLarge(format!(
                "строка заголовков больше {} байт",
                limits.max_header_bytes
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Тестовые лимиты (числа — как в конфиге, но маленькие; реальный путь из Settings
    /// проверяет server.rs — здесь буферный разбор без сокета).
    fn limits() -> Limits {
        Limits {
            io_timeout: Duration::from_secs(5),
            handler_timeout: Duration::from_secs(30),
            max_body: 1024,
            max_header_bytes: 512,
            max_header_count: 16,
        }
    }

    /// Разобрать запрос из буфера (`Cursor` — `BufRead`; дедлайн в будущем).
    fn parse(input: &[u8]) -> Result<Request, HttpError> {
        let mut cursor = Cursor::new(input);
        parse_request(
            &mut cursor,
            Instant::now() + Duration::from_secs(5),
            &limits(),
        )
    }

    #[test]
    fn simple_get_parses() {
        let req = parse(
            b"GET /api/state?w=1 HTTP/1.1\r\nHost: 127.0.0.1:8191\r\nOrigin: http://localhost:8191\r\n\r\n",
        )
        .expect("валидный GET");
        assert_eq!(req.method(), &Method::Get);
        assert_eq!(req.path(), "/api/state");
        assert_eq!(req.query(), "w=1");
        assert_eq!(req.header("host"), Some("127.0.0.1:8191"));
        assert_eq!(req.header("origin"), Some("http://localhost:8191"));
        assert!(!req.wants_close(), "HTTP/1.1 — keep-alive по умолчанию");
    }

    #[test]
    fn header_names_are_case_insensitive() {
        // RFC 9110 §5.1: имена полей регистронезависимы — храним в нижнем регистре.
        let req = parse(b"GET / HTTP/1.1\r\nHOST: h\r\n\r\n").expect("валидный");
        assert_eq!(req.header("host"), Some("h"));
        assert_eq!(req.header("Host"), Some("h"));
    }

    #[test]
    fn post_json_body_parses_into_map() {
        // Тело в serde_json::Map — паритет C# JsonObject (Program.cs:186);
        // ReadFacade::enqueue принимает &Map (read.rs:563).
        let req = parse(
            b"POST /api/run HTTP/1.1\r\nHost: h\r\nContent-Type: application/json\r\nContent-Length: 26\r\n\r\n{\"topic\":\"koty\",\"count\":2}",
        )
        .expect("валидный POST");
        assert_eq!(req.method(), &Method::Post);
        let map = req.json_object().expect("JSON-объект");
        assert_eq!(map.get("topic"), Some(&Value::String("koty".to_owned())));
        assert_eq!(map.get("count"), Some(&Value::from(2)));
    }

    #[test]
    fn empty_body_gives_empty_map() {
        // Паритет C# Body(): пустое тело → пустой объект (Dashboard.cs:426).
        let req = parse(b"POST /api/bye HTTP/1.1\r\nHost: h\r\n\r\n").expect("валидный");
        assert!(req.json_object().expect("пустое тело").is_empty());
    }

    #[test]
    fn non_object_json_rejected() {
        // C# `AsObject()` на массиве/скаляре бросает (500 в catch); Rust строже и честнее:
        // это ошибка клиента (400 BadJsonBody).
        for body in [b"[1,2]" as &[u8], b"null", b"\"text\"", b"42"] {
            let req = parse(
                &[
                    b"POST /api/x HTTP/1.1\r\nHost: h\r\nContent-Length: ".to_vec(),
                    body.len().to_string().as_bytes().to_vec(),
                    b"\r\n\r\n".to_vec(),
                    body.to_vec(),
                ]
                .concat(),
            )
            .expect("запрос с телом парсится");
            assert!(
                matches!(req.json_object(), Err(HttpError::BadJsonBody(_))),
                "не-объект {body:?} — BadJsonBody"
            );
        }
    }

    #[test]
    fn malformed_request_lines_rejected() {
        let cases: [&[u8]; 7] = [
            b"GARBAGE\r\n\r\n",                                                 // не 3 токена
            b"GET /\r\n\r\n",                                                   // нет версии
            b"GET / HTTP/9.9\r\nHost: h\r\n\r\n", // неподдерживаемая версия
            b"GET / HTTP/1.1 extra\r\nHost: h\r\n\r\n", // лишний токен
            b"G3T / HTTP/1.1\r\nHost: h\r\n\r\n", // метод не из букв
            b"GET http://evil.example/ HTTP/1.1\r\nHost: evil.example\r\n\r\n", // absolute-form (прокси)
            b"GET /api/\x01x HTTP/1.1\r\nHost: h\r\n\r\n", // управляющий символ в target
        ];
        for case in cases {
            assert!(
                matches!(parse(case), Err(HttpError::BadRequest(_))),
                "битая request-line {case:?} — BadRequest"
            );
        }
    }

    #[test]
    fn header_count_limit_gives_431() {
        // Лимит 16 строк: 17-я → HeadersTooLarge (431).
        let mut raw = b"GET / HTTP/1.1\r\nHost: h\r\n".to_vec();
        for i in 0..17 {
            raw.extend_from_slice(format!("X-N: {i}\r\n").as_bytes());
        }
        raw.extend_from_slice(b"\r\n");
        assert!(matches!(parse(&raw), Err(HttpError::HeadersTooLarge(_))));
    }

    #[test]
    fn header_bytes_limit_gives_431() {
        // Одна строка больше лимита блока (512) → HeadersTooLarge; строка НЕ читается
        // до конца (ограниченный read_line — защита от гигантской строки без \n).
        let mut raw = b"GET / HTTP/1.1\r\nHost: h\r\nX-Big: ".to_vec();
        raw.extend(std::iter::repeat_n(b'a', 600));
        raw.extend_from_slice(b"\r\n\r\n");
        assert!(matches!(parse(&raw), Err(HttpError::HeadersTooLarge(_))));
    }

    #[test]
    fn oversized_line_without_newline_hits_bound_before_eof() {
        // MINOR-1 (ревьюер 7.2): построчный bound в read_line должен срабатывать ДО EOF.
        // Вход: oversized-строка + немедленный EOF (хвостового \r\n нет). С bound → 431
        // (bound срабатывает посередине строки, до EOF); БЕЗ bound (мутация M5 ревьюера)
        // → 400 («соединение закрыто до конца заголовков» — EOF приходит первым).
        // Различает пути: header_bytes_limit_gives_431 (строка С хвостовым \r\n) ловится
        // блочной проверкой head_bytes на СЛЕДУЮЩЕЙ итерации и проходит даже без bound.
        let mut raw = b"GET / HTTP/1.1\r\nX-Big: ".to_vec();
        raw.extend(std::iter::repeat_n(b'a', 600));
        // Хвостового \n нет — EOF сразу после строки.
        assert!(
            matches!(parse(&raw), Err(HttpError::HeadersTooLarge(_))),
            "oversized-строка + немедленный EOF — 431 (bound ДО EOF)"
        );
    }

    #[test]
    fn body_over_limit_gives_413_without_reading() {
        // Content-Length больше лимита → 413 ДО чтения тела: в буфере нет тела вообще —
        // разбор всё равно даёт BodyTooLarge (отказ до приёма).
        let raw = b"POST /api/x HTTP/1.1\r\nHost: h\r\nContent-Length: 2000\r\n\r\n";
        assert!(matches!(
            parse(raw),
            Err(HttpError::BodyTooLarge { limit: 1024 })
        ));
    }

    #[test]
    fn bad_content_length_rejected() {
        let cases: [&[u8]; 5] = [
            b"GET / HTTP/1.1\r\nHost: h\r\nContent-Length: abc\r\n\r\n",
            b"GET / HTTP/1.1\r\nHost: h\r\nContent-Length: -1\r\n\r\n",
            b"GET / HTTP/1.1\r\nHost: h\r\nContent-Length: \r\n\r\n",
            // Ведущие нули — 400 (follow-up 7.2, RFC 9110 §8.6).
            b"GET / HTTP/1.1\r\nHost: h\r\nContent-Length: 005\r\n\r\n12345",
            // Дубликаты Content-Length — request smuggling (RFC 9110 §8.6).
            b"GET / HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\nContent-Length: 0\r\n\r\n",
        ];
        for case in cases {
            assert!(
                matches!(parse(case), Err(HttpError::BadRequest(_))),
                "битый Content-Length {case:?} — BadRequest"
            );
        }
    }

    #[test]
    fn truncated_body_rejected() {
        // Content-Length: 10, прислано 3 байта и EOF → BadRequest (не паника).
        let raw = b"POST /api/x HTTP/1.1\r\nHost: h\r\nContent-Length: 10\r\n\r\nabc";
        assert!(matches!(parse(raw), Err(HttpError::BadRequest(_))));
    }

    #[test]
    fn host_required_on_11_only() {
        // RFC 9110 §3.2: HTTP/1.1 без Host → 400; HTTP/1.0 — без Host допустим.
        assert!(matches!(
            parse(b"GET / HTTP/1.1\r\n\r\n"),
            Err(HttpError::BadRequest(_))
        ));
        assert!(parse(b"GET / HTTP/1.0\r\n\r\n").is_ok());
        // Дубль Host → 400 в обеих версиях (follow-up 7.2 MINOR-3, RFC 9110 §3.2).
        assert!(matches!(
            parse(b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n"),
            Err(HttpError::BadRequest(_))
        ));
        assert!(matches!(
            parse(b"GET / HTTP/1.0\r\nHost: a\r\nHost: b\r\n\r\n"),
            Err(HttpError::BadRequest(_))
        ));
    }

    #[test]
    fn chunked_unsupported_gives_501() {
        let raw = b"POST /api/x HTTP/1.1\r\nHost: h\r\nTransfer-Encoding: chunked\r\n\r\n";
        assert!(matches!(parse(raw), Err(HttpError::ChunkedUnsupported)));
    }

    #[test]
    fn wants_close_matrix() {
        // HTTP/1.0: close по умолчанию, если не попросили keep-alive.
        assert!(parse(b"GET / HTTP/1.0\r\n\r\n").expect("1.0").wants_close());
        assert!(
            !parse(b"GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n")
                .expect("1.0+ka")
                .wants_close()
        );
        // HTTP/1.1: keep-alive по умолчанию, close — по просьбе клиента.
        assert!(
            !parse(b"GET / HTTP/1.1\r\nHost: h\r\n\r\n")
                .expect("1.1")
                .wants_close()
        );
        assert!(
            parse(b"GET / HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n")
                .expect("1.1+close")
                .wants_close()
        );
    }

    #[test]
    fn non_utf8_headers_are_lossy_not_panic() {
        // Битые байты в заголовке — replacement-символы (как C# File.ReadAllText
        // и studio-media http.rs), а не паника.
        let req = parse(b"GET / HTTP/1.1\r\nHost: h\r\nX-Bad: \xFF\xFE\r\n\r\n")
            .expect("битый заголовок — lossy, не паника");
        assert!(req.header("x-bad").is_some());
    }

    #[test]
    fn expired_deadline_gives_timeout() {
        // Дедлайн в прошлом — мгновенный Timeout (защита от slow-loris; путь сокета — server.rs).
        let mut cursor = Cursor::new(b"GET / HTTP/1.1\r\nHost: h\r\n\r\n");
        let err = parse_request(
            &mut cursor,
            Instant::now()
                .checked_sub(Duration::from_secs(1))
                .expect("монотонные часы не уходят в прошлое"),
            &limits(),
        )
        .expect_err("дедлайн истёк");
        assert!(matches!(err, HttpError::Timeout(_)));
    }

    #[test]
    fn malformed_header_names_rejected() {
        // Нет двоеточия; пустое имя.
        assert!(matches!(
            parse(b"GET / HTTP/1.1\r\nHost h\r\n\r\n"),
            Err(HttpError::BadRequest(_))
        ));
        assert!(matches!(
            parse(b"GET / HTTP/1.1\r\n: value\r\n\r\n"),
            Err(HttpError::BadRequest(_))
        ));
    }

    #[test]
    fn duplicate_headers_are_kept() {
        // Дубликаты хранятся (Origin-гейт считает; CL-дубликаты отклоняются выше).
        let req = parse(
            b"GET / HTTP/1.1\r\nHost: h\r\nX-Dup: a\r\nX-Dup: b\r\nOrigin: http://x\r\nOrigin: http://y\r\n\r\n",
        )
        .expect("валидный");
        let dup_count = req.headers().iter().filter(|(n, _)| n == "x-dup").count();
        let origin_count = req.headers().iter().filter(|(n, _)| n == "origin").count();
        assert_eq!((dup_count, origin_count), (2, 2));
    }
}
