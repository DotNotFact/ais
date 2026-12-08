//! Сериализация ответа HTTP/1.1: статусная строка + заголовки + тело (JSON).
//!
//! Паритет C#: каждый ответ — `Content-Type: application/json; charset=utf-8` +
//! `Cache-Control: no-store` (Dashboard.cs:429,433–434); error-ответы —
//! `{"error": "..."}` (Dashboard.cs:389,398).

use std::io::Write;

use serde_json::Value;

use crate::http::error::HttpError;

/// Исходящий ответ: статус, заголовок Content-Type, тело (байты).
#[derive(Debug, Clone)]
pub struct Response {
    status: u16,
    content_type: String,
    body: Vec<u8>,
}

impl Response {
    /// JSON-ответ (`Content-Type: application/json; charset=utf-8` — паритет
    /// Dashboard.cs:429 `Send(ctx, "application/json; charset=utf-8", ...)`).
    #[must_use]
    pub fn json(status: u16, value: &Value) -> Self {
        // serde_json::to_vec на `Value` не может упасть: `Value` — JSON-safe-дерево
        // (нечисловые float сериализуются как null). Пустое тело при ошибке —
        // недостижимый fallback (unwrap/expect в либе запрещены, AGENTS.md корня).
        let body = serde_json::to_vec(value).unwrap_or_default();
        Self {
            status,
            content_type: "application/json; charset=utf-8".to_owned(),
            body,
        }
    }

    /// Error-ответ `{"error": "..."}` (паритет C# — Dashboard.cs:389,398).
    pub(crate) fn error(status: u16, message: &str) -> Self {
        Self::json(status, &serde_json::json!({ "error": message }))
    }

    /// HTTP-статус ответа.
    #[must_use]
    pub fn status(&self) -> u16 {
        self.status
    }

    /// Тело ответа (байты).
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Записать ответ в поток: статусная строка, `Content-Type`, `Content-Length`,
    /// `Cache-Control: no-store` (паритет Dashboard.cs:434), `Connection` — keep-alive
    /// или close (решает [`crate::http::server`]).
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
        write!(
            writer,
            "HTTP/1.1 {} {}\r\n\
             Content-Type: {}\r\n\
             Content-Length: {}\r\n\
             Cache-Control: no-store\r\n\
             Connection: {}\r\n\
             \r\n",
            self.status,
            reason_phrase(self.status),
            self.content_type,
            self.body.len(),
            connection,
        )?;
        writer.write_all(&self.body)?;
        writer.flush()
    }
}

/// Error-ответ из [`HttpError`]: статус — [`HttpError::status`], тело — `{"error": "..."}`
/// (паритет C#: Dashboard.cs:389,398).
pub(crate) fn error_response(err: &HttpError) -> Response {
    Response::error(err.status(), &err.to_string())
}

/// Статусная фраза (RFC 9110); неизвестный статус — пустая (статусная строка остаётся
/// валидной: `HTTP/1.1 418 \r\n`).
fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "",
    }
}
