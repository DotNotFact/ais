//! Ошибки HTTP-ядра — только thiserror (AGENTS.md корня: anyhow — для бинарей).
//!
//! Каждая ошибка имеет HTTP-статус ([`HttpError::status`]): ошибки парсинга/переполнения
//! дают error-ответ (400/403/405/408/413/431/500/501/503), а не панику и не падение
//! демона (задача 7.2; studio-api/AGENTS.md:13 — таймауты и один инстанс).
//!
//! Тело error-ответа — `{"error": "..."}` (паритет C#: Dashboard.cs:389,398 —
//! `Json(ctx, new JsonObject { ["error"] = ... })`).

use std::io;

use thiserror::Error;

/// Ошибка HTTP-ядра: парсинг, лимиты, таймауты, Origin-гейт, маршрутизация, bind.
#[derive(Debug, Error)]
pub enum HttpError {
    /// Битый запрос: request-line, заголовки, оборванное тело (→ 400).
    #[error("битый запрос: {0}")]
    BadRequest(String),

    /// Тело запроса — не JSON-объект (→ 400). Паритет: C# `Body()` ждёт `JsonObject`
    /// (Dashboard.cs:422–427); C# на не-объекте падал в catch (500) — Rust строже и честнее:
    /// это ошибка клиента (400).
    #[error("тело запроса — не JSON-объект: {0}")]
    BadJsonBody(String),

    /// Заголовки (или request-line) переполнили лимит из [`studio_core::Settings`]
    /// (→ 431): защита от переполнения памяти заголовками.
    #[error("заголовки запроса слишком велики: {0}")]
    HeadersTooLarge(String),

    /// Тело запроса больше лимита из [`studio_core::Settings`] (→ 413): тело НЕ читается.
    #[error("тело запроса больше лимита ({limit} байт)")]
    BodyTooLarge { limit: usize },

    /// Таймаут запроса ([`studio_core::Settings::api_timeout_sec`]): медленный клиент не
    /// прислал запрос целиком (→ 408). Соединение закрывается.
    #[error("таймаут запроса ({0} с)")]
    Timeout(u64),

    /// Origin-гейт (D-P7-2): нет Origin / чужой Origin / несколько Origin на запросе
    /// (→ 403). Rust строже C#: C# пропускал БЕЗ Origin (parity-map:53) — мосты
    /// (MCP/CLI) обязаны слать Origin (Mcp.cs:134, Program.cs:1415).
    #[error("запрещено: {0}")]
    Forbidden(String),

    /// Метод не разрешён для пути (→ 405): GET вне GET-whitelist
    /// (паритет Dashboard.cs:132) либо метод вне контракта GET/POST.
    #[error("метод не разрешён для {0}")]
    MethodNotAllowed(String),

    /// Путь не найден (→ 404): неизвестный `/api/*` POST (паритет Dashboard.cs:387–389)
    /// или путь вне `/api/`.
    #[error("путь не найден: {0}")]
    NotFound(String),

    /// `Transfer-Encoding` запроса не поддерживается (→ 501): рукописное ядро 7.2 работает
    /// с `Content-Length`; клиенты контракта (C# `HttpClient`, браузер) шлют `Content-Length`.
    #[error("chunked-кодирование тела запроса не поддерживается")]
    ChunkedUnsupported,

    /// Обработчик не уложился в бюджет [`studio_core::Settings::api_handler_timeout_sec`]
    /// (→ 503); соединение закрывается. Застрявший поток умирает вместе с процессом
    /// (демон-модель D-P7-4: потоки, не процессы — сироты невозможны).
    #[error("обработчик не уложился в таймаут ({0} с)")]
    HandlerTimeout(u64),

    /// Внутренняя ошибка обработчика или запуска потока (→ 500; паритет Dashboard.cs:396–398).
    #[error("внутренняя ошибка сервера: {0}")]
    Internal(String),

    /// Порт занят — лок единственного инстанса (bind-time ошибка, HTTP-ответом НЕ бывает:
    /// parity-map:51 — PID-локи в C# нет, лок = привязка порта, Program.cs:51;
    /// прецедент сообщения — studio-cli main.rs:104–117).
    #[error(
        "порт {addr} уже занят — вероятно, демон AI Studio уже запущен \
         (один инстанс: порт = лок).\n\
         Что сделать: остановите демон (STOP.bat или taskkill) и повторите; \
         если его нет — подождите пару минут, пока ОС освободит порт"
    )]
    PortInUse { addr: String },

    /// Ошибка ввода-вывода сокета/листаенера (→ 500, best-effort; обычно — закрытие соединения).
    #[error(transparent)]
    Io(#[from] io::Error),
}

impl HttpError {
    /// HTTP-статус error-ответа (см. таблицу в модуль-доке: 400/403/404/405/408/413/431/500/501/503).
    ///
    /// [`HttpError::PortInUse`] — bind-time ошибка: на проводе не появляется (status не вызывается).
    #[must_use]
    pub const fn status(&self) -> u16 {
        match self {
            Self::BadRequest(_) | Self::BadJsonBody(_) => 400,
            Self::HeadersTooLarge(_) => 431,
            Self::BodyTooLarge { .. } => 413,
            Self::Timeout(_) => 408,
            Self::Forbidden(_) => 403,
            Self::MethodNotAllowed(_) => 405,
            Self::NotFound(_) => 404,
            Self::ChunkedUnsupported => 501,
            Self::HandlerTimeout(_) => 503,
            Self::Internal(_) | Self::Io(_) | Self::PortInUse { .. } => 500,
        }
    }
}
