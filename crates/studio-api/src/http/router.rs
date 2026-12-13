//! Маршрутизация-скелет: `(method, path)` → обработчик (задача 7.2 — инфраструктура;
//! конкретные эндпоинты `/api/run`, `/api/state` и т.п. — задача 7.3).
//!
//! GET-whitelist — паритет Dashboard.cs:416–417 (`ReadOnlyApi`): GET на `/api/*` без
//! зарегистрированного GET-маршрута → 405 (Dashboard.cs:132). В Rust whitelist —
//! производный от таблицы маршрутов: путь «разрешён на чтение», если на него есть
//! GET-маршрут (C#-овский `HashSet` здесь избыточен — таблица маршрутов несёт ту же
//! информацию). Конкретный список 20 GET-эндпоинтов — 7.3; здесь — механизм + тест-маршруты.
//!
//! Origin-гейт (D-P7-2; Rust СТРОЖЕ C#): все методы кроме GET обязаны иметь ровно один
//! Origin из allowlist (`http://localhost:<порт>` + `http://127.0.0.1:<порт>`, порт —
//! забиненный = `Settings::daemon_port` в проде). C# пропускал БЕЗ Origin
//! (parity-map:53, `SameOrigin` Dashboard.cs:412–413) — осознанное расхождение
//! (decisions:72–74): мосты MCP/CLI обязаны слать Origin (Mcp.cs:134, Program.cs:1415).

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::http::error::HttpError;
use crate::http::request::{Limits, Method, Request};
use crate::http::response::{Response, error_response};

/// Обработчик маршрута: запрос → ответ или ошибка (статус — из [`HttpError::status`];
/// ошибки обработчика 7.3 — отказы фасада/очереди, Dashboard.cs:396–398 → 500).
pub type Handler = Arc<dyn Fn(&Request) -> Result<Response, HttpError> + Send + Sync>;

/// Таблица маршрутов: `(method, path)` → обработчик.
///
/// Точное строковое сравнение
/// (нормализацию путей делает песочница 7.3 для файлов; маршруты — точные строки).
/// Дубликаты — побеждает первый зарегистрированный.
#[derive(Default)]
pub struct Router {
    routes: Vec<(Method, String, Handler)>,
}

impl Router {
    /// Пустой роутер (скелет 7.2; список эндпоинтов — 7.3).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Зарегистрировать обработчик для пары (`method`, `path`). Builder-стиль: цепочка
    /// `Router::new().get(...).post(...)`.
    #[must_use]
    pub fn route(
        mut self,
        method: Method,
        path: &str,
        handler: impl Fn(&Request) -> Result<Response, HttpError> + Send + Sync + 'static,
    ) -> Self {
        self.routes
            .push((method, path.to_owned(), Arc::new(handler)));
        self
    }

    /// GET-маршрут (путь попадает в GET-whitelist — see модуль-док).
    #[must_use]
    pub fn get(
        self,
        path: &str,
        handler: impl Fn(&Request) -> Result<Response, HttpError> + Send + Sync + 'static,
    ) -> Self {
        self.route(Method::Get, path, handler)
    }

    /// POST-маршрут (действие; Origin-гейт обязателен — D-P7-2).
    #[must_use]
    pub fn post(
        self,
        path: &str,
        handler: impl Fn(&Request) -> Result<Response, HttpError> + Send + Sync + 'static,
    ) -> Self {
        self.route(Method::Post, path, handler)
    }

    /// Найти обработчик для точной пары (метод, путь).
    pub(crate) fn find(&self, method: &Method, path: &str) -> Option<&Handler> {
        self.routes
            .iter()
            .find(|(route_method, route_path, _)| route_method == method && route_path == path)
            .map(|(_, _, handler)| handler)
    }
}

/// Диспетч запроса: Origin-гейт → маршрутизация → обработчик (с таймаутом).
///
/// Порядок (паритет Dashboard.cs:129–132 + усиление Rust — D-P7-2):
/// 1. Origin-гейт — все методы кроме GET: нет Origin / чужой / несколько → 403
///    (C# пропускал без Origin — осознанное расхождение);
/// 2. GET на `/api/*` без GET-маршрута → 405 (whitelist, Dashboard.cs:132 — в C# 405
///    даже для неизвестного пути: гейт whitelist стоит ДО switch);
/// 3. точная пара (метод, путь) → обработчик; ошибка обработчика → её статус
///    (дефолт 500, Dashboard.cs:396–398);
/// 4. остальное → 404 (неизвестный `/api/*` POST — Dashboard.cs:387–389; путь вне
///    `/api/` — в C# это index.html окна, в Rust веб-UI нет — открытый вопрос G4).
pub fn dispatch(
    req: Request,
    router: &Router,
    allowed_origins: &[String],
    limits: &Limits,
) -> Response {
    // 1. Origin-гейт (GET — read-only, пропускается: studio-api/AGENTS.md:5).
    if req.method() != &Method::Get {
        if let Err(err) = check_origin(&req, allowed_origins) {
            return error_response(&err);
        }
    }
    // 2–4. Маршрутизация.
    match req.method() {
        Method::Get => match router.find(&Method::Get, req.path()) {
            Some(handler) => run_handler(req, handler, limits.handler_timeout),
            None if req.path().starts_with("/api/") => {
                error_response(&HttpError::MethodNotAllowed(req.path().to_owned()))
            }
            None => error_response(&HttpError::NotFound(req.path().to_owned())),
        },
        Method::Post => match router.find(&Method::Post, req.path()) {
            Some(handler) => run_handler(req, handler, limits.handler_timeout),
            None => error_response(&HttpError::NotFound(req.path().to_owned())),
        },
        Method::Other(_) => error_response(&HttpError::MethodNotAllowed(req.path().to_owned())),
    }
}

/// Origin-гейт: ровно один Origin из allowlist (см. модуль-док). Несколько Origin —
/// отказ (невозможно установить единый доверенный источник).
fn check_origin(req: &Request, allowed: &[String]) -> Result<(), HttpError> {
    let origins: Vec<&str> = req
        .headers()
        .iter()
        .filter(|(name, _)| name == "origin")
        .map(|(_, value)| value.as_str())
        .collect();
    match origins.as_slice() {
        [] => Err(HttpError::Forbidden(
            "Origin не передан — POST только со своей страницы (localhost)".to_owned(),
        )),
        [one] if allowed.iter().any(|a| a.eq_ignore_ascii_case(one)) => Ok(()),
        [one] => Err(HttpError::Forbidden(format!("чужой Origin: {one}"))),
        _ => Err(HttpError::Forbidden(
            "несколько заголовков Origin — запрос отклонён".to_owned(),
        )),
    }
}

/// Запуск обработчика с таймаутом ([`Limits::handler_timeout`] — `Settings::api_handler_timeout_sec`):
/// рабочий поток + канал; превышение → 503 и закрытие соединения. Застрявший поток-обработчик
/// умирает вместе с процессом (демон-модель D-P7-4: потоки, не процессы — сироты невозможны,
/// прецедент studio-cli main.rs:139–141). Паника обработчика → 500 (поток мёртв, канал
/// закрыт; паритет Dashboard.cs:396–398).
fn run_handler(req: Request, handler: &Handler, timeout: Duration) -> Response {
    let (tx, rx) = mpsc::channel();
    let handler = Arc::clone(handler);
    // Builder::spawn возвращает Result (в отличие от thread::spawn) — исчерпание ресурсов
    // не роняет демон паникой (прецедент studio-cli main.rs:146–153).
    let spawned = thread::Builder::new()
        .name("api-handler".to_owned())
        .spawn(move || {
            let _ = tx.send(handler(&req));
        });
    match spawned {
        Ok(_) => match rx.recv_timeout(timeout) {
            Ok(Ok(response)) => response,
            Ok(Err(err)) => error_response(&err),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                error_response(&HttpError::Internal("обработчик упал".to_owned()))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                error_response(&HttpError::HandlerTimeout(timeout.as_secs()))
            }
        },
        // Поток не создан — 500; демон жив (соединение закроется, accept-цикл живёт).
        Err(e) => error_response(&HttpError::Internal(format!(
            "не удалось запустить обработчик: {e}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::request::parse_request;
    use serde_json::{Value, json};
    use std::io::Cursor;
    use std::time::Instant;

    /// Тестовый роутер-скелет (7.2): echo GET/POST, write-only путь (405), падающий
    /// обработчик (500), медленный обработчик (503). Бизнес-эндпоинты — 7.3.
    fn router() -> Router {
        Router::new()
            .get("/api/echo", |_| {
                Ok(Response::json(200, &json!({ "ok": true })))
            })
            .post("/api/echo", |req| {
                let payload = req.json_object()?;
                Ok(Response::json(
                    200,
                    &json!({ "topic": payload.get("topic").cloned().unwrap_or(Value::Null) }),
                ))
            })
            .post("/api/write-only", |_| {
                Ok(Response::json(200, &json!({ "written": true })))
            })
            .get("/api/fail", |_| {
                Err(HttpError::Internal("плановый сбой теста".to_owned()))
            })
            .get("/api/sleep", |_| {
                thread::sleep(Duration::from_millis(300));
                Ok(Response::json(200, &json!({})))
            })
    }

    /// Allowlist Origin: порт 8191 (в тестах диспетча порт — часть строки allowlist).
    fn origins() -> Vec<String> {
        vec![
            "http://localhost:8191".to_owned(),
            "http://127.0.0.1:8191".to_owned(),
        ]
    }

    /// Лимиты: бюджет обработчика 100 мс (для теста 503).
    fn limits() -> Limits {
        Limits {
            io_timeout: Duration::from_secs(5),
            handler_timeout: Duration::from_millis(100),
            max_body: 1024,
            max_header_bytes: 512,
            max_header_count: 16,
        }
    }

    /// Запрос из сырых байт (буферный разбор — как в парсере).
    fn parse(raw: &[u8]) -> Request {
        let mut cursor = Cursor::new(raw);
        parse_request(
            &mut cursor,
            Instant::now() + Duration::from_secs(5),
            &limits(),
        )
        .expect("валидный тест-запрос")
    }

    /// Диспетч сырого запроса через тест-роутер.
    fn dispatch_raw(raw: &[u8]) -> Response {
        dispatch(parse(raw), &router(), &origins(), &limits())
    }

    #[test]
    fn get_without_origin_passes() {
        // GET — read-only: Origin не требуется (D-P7-2; studio-api/AGENTS.md:5).
        let response = dispatch_raw(b"GET /api/echo HTTP/1.1\r\nHost: h\r\n\r\n");
        assert_eq!(response.status(), 200);
    }

    #[test]
    fn post_origin_matrix() {
        // Rust СТРОЖЕ C#: без Origin — 403 (C# пропускал, parity-map:53).
        assert_eq!(
            dispatch_raw(b"POST /api/echo HTTP/1.1\r\nHost: h\r\nContent-Length: 2\r\n\r\n{}")
                .status(),
            403,
            "нет Origin — отказ"
        );
        // Свой Origin (localhost / 127.0.0.1) — маршрут работает.
        for host in ["localhost", "127.0.0.1"] {
            let raw = format!(
                "POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://{host}:8191\r\nContent-Length: 2\r\n\r\n{{}}"
            );
            assert_eq!(
                dispatch_raw(raw.as_bytes()).status(),
                200,
                "свой Origin {host}"
            );
        }
        // Чужой Origin — 403.
        let raw = "POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://evil.example\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(dispatch_raw(raw.as_bytes()).status(), 403, "чужой Origin");
        // Свой хост, чужой порт — 403 (порт из конфига, не любой).
        let raw = "POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://localhost:9999\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(dispatch_raw(raw.as_bytes()).status(), 403, "чужой порт");
        // Регистронезависимость схемы/хоста (URL: scheme/host — case-insensitive).
        let raw = "POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: HTTP://LOCALHOST:8191\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(dispatch_raw(raw.as_bytes()).status(), 200, "регистр Origin");
    }

    #[test]
    fn multiple_origins_rejected() {
        // Несколько Origin — невозможно установить единый доверенный источник → 403.
        let raw = b"POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://localhost:8191\r\nOrigin: http://127.0.0.1:8191\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(dispatch_raw(raw).status(), 403);
    }

    #[test]
    fn get_whitelist_gives_405() {
        // GET на POST-only путь — 405 (паритет Dashboard.cs:132: не в whitelist).
        assert_eq!(
            dispatch_raw(b"GET /api/write-only HTTP/1.1\r\nHost: h\r\n\r\n").status(),
            405
        );
        // GET на неизвестный /api/* — тоже 405 (в C# гейт whitelist стоит ДО switch).
        assert_eq!(
            dispatch_raw(b"GET /api/nonexistent HTTP/1.1\r\nHost: h\r\n\r\n").status(),
            405
        );
        // GET на зарегистрированный путь — 200 (whitelist = пути с GET-маршрутом).
        assert_eq!(
            dispatch_raw(b"GET /api/echo HTTP/1.1\r\nHost: h\r\n\r\n").status(),
            200
        );
    }

    #[test]
    fn unknown_post_gives_404() {
        // Неизвестный /api/* POST — 404 (паритет Dashboard.cs:387–389).
        let raw = b"POST /api/nonexistent HTTP/1.1\r\nHost: h\r\nOrigin: http://localhost:8191\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(dispatch_raw(raw).status(), 404);
        // Путь вне /api/ — 404 (в C# это index.html окна; веб-UI в Rust нет — G4).
        assert_eq!(
            dispatch_raw(b"GET /unknown HTTP/1.1\r\nHost: h\r\n\r\n").status(),
            404
        );
    }

    #[test]
    fn other_methods_give_405_after_origin_gate() {
        // PUT с Origin — 405 (метод вне контракта GET/POST).
        let raw = "PUT /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://localhost:8191\r\nContent-Length: 0\r\n\r\n";
        assert_eq!(dispatch_raw(raw.as_bytes()).status(), 405);
        // PUT без Origin — 403: Origin-гейт ПЕРВЫЙ (порядок Dashboard.cs:129).
        let raw = "PUT /api/echo HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\n\r\n";
        assert_eq!(dispatch_raw(raw.as_bytes()).status(), 403);
    }

    #[test]
    fn handler_error_gives_its_status() {
        // Ошибка обработчика → её статус (паритет Dashboard.cs:396–398: 500 + {error};
        // тело — полный текст ошибки thiserror).
        let response = dispatch_raw(b"GET /api/fail HTTP/1.1\r\nHost: h\r\n\r\n");
        assert_eq!(response.status(), 500);
        let body: Value = serde_json::from_slice(response.body()).expect("JSON-тело");
        assert_eq!(
            body["error"],
            "внутренняя ошибка сервера: плановый сбой теста"
        );
    }

    #[test]
    fn handler_timeout_gives_503() {
        // Обработчик спит 300 мс, бюджет 100 мс (Limits.handler_timeout) → 503.
        let response = dispatch_raw(b"GET /api/sleep HTTP/1.1\r\nHost: h\r\n\r\n");
        assert_eq!(response.status(), 503);
    }

    #[test]
    fn body_json_reaches_handler() {
        // Тело → serde_json::Map → обработчик (ReadFacade::enqueue возьмёт &Map — read.rs:563).
        let raw = b"POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://localhost:8191\r\nContent-Length: 16\r\n\r\n{\"topic\":\"koty\"}";
        let response = dispatch_raw(raw);
        assert_eq!(response.status(), 200);
        let body: Value = serde_json::from_slice(response.body()).expect("JSON-тело");
        assert_eq!(body["topic"], json!("koty"));
    }

    #[test]
    fn empty_body_post_gives_empty_map() {
        // Пустое тело POST → пустой Map (паритет C# Body(), Dashboard.cs:426).
        let raw = b"POST /api/echo HTTP/1.1\r\nHost: h\r\nOrigin: http://localhost:8191\r\n\r\n";
        let response = dispatch_raw(raw);
        assert_eq!(response.status(), 200);
        let body: Value = serde_json::from_slice(response.body()).expect("JSON-тело");
        assert_eq!(body["topic"], Value::Null, "пустое тело → topic null");
    }
}
