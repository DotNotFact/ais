//! Сериализация ответа HTTP/1.1: статусная строка + заголовки + тело (JSON).
//!
//! Паритет C#: каждый ответ — `Content-Type: application/json; charset=utf-8` +
//! `Cache-Control: no-store` (Dashboard.cs:429,433–434); error-ответы —
//! `{"error": "..."}` (Dashboard.cs:389,398).

use std::io::Write;

use serde_json::Value;

use crate::http::error::HttpError;

/// Исходящий ответ: статус, заголовок Content-Type, Cache-Control, тело (байты).
#[derive(Debug, Clone)]
pub struct Response {
    status: u16,
    content_type: String,
    cache_control: String,
    body: Vec<u8>,
    /// Дополнительные заголовки после стандартных (Range: `Content-Range`,
    /// `Accept-Ranges` — задача A2/B; порядок — как добавлены).
    extra_headers: Vec<(String, String)>,
}

impl Response {
    /// JSON-ответ (`Content-Type: application/json; charset=utf-8` — паритет
    /// Dashboard.cs:429 `Send(ctx, "application/json; charset=utf-8", ...)`;
    /// `Cache-Control: no-store` — Dashboard.cs:434).
    #[must_use]
    pub fn json(status: u16, value: &Value) -> Self {
        // serde_json::to_vec на `Value` не может упасть: `Value` — JSON-safe-дерево
        // (нечисловые float сериализуются как null). Пустое тело при ошибке —
        // недостижимый fallback (unwrap/expect в либе запрещены, AGENTS.md корня).
        let body = serde_json::to_vec(value).unwrap_or_default();
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_owned(),
            cache_control: "no-store".to_owned(),
            body,
            extra_headers: Vec::new(),
        }
    }

    /// Ответ с готовым телом и собственными `Content-Type`/`Cache-Control` — файлы
    /// (`/api/file`, `/api/thumb`, задача 7.3): Content-Type по расширению — паритет
    /// Dashboard.cs:442–448 `SendFile`; `Cache-Control: max-age=86400` — паритет
    /// Dashboard.cs:216 (превью галереи).
    #[must_use]
    pub fn bytes(status: u16, content_type: &str, cache_control: &str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type: content_type.to_owned(),
            cache_control: cache_control.to_owned(),
            body,
            extra_headers: Vec::new(),
        }
    }

    /// Добавить заголовок ответа (Range-ответы 206/416: `Content-Range`; `Accept-Ranges`).
    #[must_use]
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.extra_headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Error-ответ `{"error": "..."}` (паритет C# — Dashboard.cs:389,398).
    pub(crate) fn error(status: u16, message: &str) -> Self {
        Self::json(status, &serde_json::json!({ "error": message }))
    }

    /// HTTP-статус ответа.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// Тело ответа (байты).
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Записать ответ в поток: статусная строка, `Content-Type`, `Content-Length`,
    /// `Cache-Control` (дефолт `no-store` — паритет Dashboard.cs:434; файлы —
    /// [`Response::bytes`]), `Connection` — keep-alive или close (решает
    /// [`crate::http::server`]).
    ///
    /// # Errors
    ///
    /// [`std::io::Error`] — сокет (клиент отключился — нормальный путь, см. server.rs).
    pub(crate) fn write_to(
        &self,
        writer: &mut impl Write,
        keep_alive: bool,
    ) -> std::io::Result<()> {
        let connection = if keep_alive { "keep-alive" } else { "close" };
        let mut extra = String::new();
        for (name, value) in &self.extra_headers {
            // Заголовки ставят только свои обработчики (значения без CRLF — вход
            // валидируется вызывающим: размер/диапазон — числа, инъекции нет).
            extra.push_str(name);
            extra.push_str(": ");
            extra.push_str(value);
            extra.push_str("\r\n");
        }
        write!(
            writer,
            "HTTP/1.1 {} {}\r\n\
             Content-Type: {}\r\n\
             Content-Length: {}\r\n\
             Cache-Control: {}\r\n\
             {}\
             Connection: {}\r\n\
             \r\n",
            self.status,
            reason_phrase(self.status),
            self.content_type,
            self.body.len(),
            self.cache_control,
            extra,
            connection,
        )?;
        writer.write_all(&self.body)?;
        writer.flush()
    }
}

/// Error-ответ из [`HttpError`]: статус — [`HttpError::status`], тело — `{"error": "..."}`
/// (паритет C#: Dashboard.cs:389,398).
pub fn error_response(err: &HttpError) -> Response {
    Response::error(err.status(), &err.to_string())
}

/// Статусная фраза (RFC 9110); неизвестный статус — пустая (статусная строка остаётся
/// валидной: `HTTP/1.1 418 \r\n`).
const fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        206 => "Partial Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        416 => "Range Not Satisfiable",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "",
    }
}
