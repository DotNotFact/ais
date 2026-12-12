//! HTTP-сервер демона студии: bind `127.0.0.1` (порт — [`studio_core::Settings::daemon_port`];
//! только loopback — внешний доступ не нужен, studio-api/AGENTS.md:3), персистентный
//! accept-цикл (D-P7-4: демон живёт до остановки владельца — решение фазы 0, НЕ
//! самозакрытие C# 120/150 с, parity-map:52), поток на соединение.
//!
//! Конкурентность — std threads (решение D-P7-1, выбор автора 7.2): нулевые новые
//! зависимости (рукописный HTTP — минимум пакетов, размер exe); прецедент std-демона
//! studio-cli main.rs:142–158 (интеграция 7.4 — в этот же std-демон, без рантайма);
//! нативные socket-таймауты `TcpStream` (read/write) — таймауты на всё; трафик низкий
//! (опрос 700/2000 мс, parity-map:67) — thread-per-connection достаточно (C# `HttpListener`
//! тоже thread-based, Dashboard.cs:113–121).
//!
//! Один инстанс: порт = лок (parity-map:51 — PID-локи в C# нет, лок = привязка порта,
//! Program.cs:51; прецедент сообщения — studio-cli main.rs:104–117): занятый порт →
//! [`HttpError::PortInUse`], второй экземпляр не поднимается.
//!
//! Keep-alive (HTTP/1.1 default — опрос UI не переподключается каждый раз, parity-map:67);
//! пауза между запросами — [`studio_core::Settings::api_timeout_sec`]; ошибки — всегда
//! close (паритет C# `Response.Close()`, Dashboard.cs:129,132).

use std::io::{self, BufReader};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use studio_core::Settings;

use crate::http::error::HttpError;
use crate::http::request::{Limits, parse_request};
use crate::http::response::error_response;
use crate::http::router::{Router, dispatch};

/// HTTP-сервер: листенер + роутер + лимиты + allowlist Origin (порт забиненного
/// листенера = `Settings::daemon_port` в проде; ephemeral в тестах).
pub struct HttpServer {
    listener: TcpListener,
    addr: SocketAddr,
    router: Arc<Router>,
    limits: Limits,
    allowed_origins: Vec<String>,
}

impl HttpServer {
    /// Забиндить `127.0.0.1:port` (только loopback — внешний доступ демону не нужен).
    /// Порт 0 → ephemeral от ОС (тесты не трогают 8191, прецедент studio-cli main.rs:230–234).
    /// Занятый порт → [`HttpError::PortInUse`] (один инстанс: порт = лок).
    ///
    /// Allowlist Origin — `http://localhost:<порт>` + `http://127.0.0.1:<порт>`, где порт —
    /// ФАКТИЧЕСКИ забиненный (= `Settings::daemon_port` в проде; D-P7-2: порт из конфига,
    /// не хардкод).
    ///
    /// # Errors
    ///
    /// [`HttpError::PortInUse`] — порт занят (демон уже работает); [`HttpError::Io`] —
    /// bind не удался по другой причине.
    pub fn bind(port: u16, router: Router, settings: &Settings) -> Result<Self, HttpError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .map_err(|err| port_bind_error(port, &err))?;
        let addr = listener.local_addr().map_err(HttpError::Io)?;
        // Allowlist Origin — порт забиненного листенера (D-P7-2).
        let port = addr.port();
        let allowed_origins = vec![
            format!("http://localhost:{port}"),
            format!("http://127.0.0.1:{port}"),
        ];
        Ok(Self {
            listener,
            addr,
            router: Arc::new(router),
            limits: Limits::from_settings(settings),
            allowed_origins,
        })
    }

    /// Забиненный адрес (`127.0.0.1:<порт>`) — для логов демона и тестов.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// Персистентный accept-цикл: работает в ТЕКУЩЕМ потоке до ошибки приёма.
    /// Поток на соединение — один клиент не роняет демон (прецедент studio-cli
    /// main.rs:138–158; сироты невозможны: потоки умирают вместе с процессом).
    ///
    /// Ошибку создания потока соединения (исчерпание ресурсов) демон НЕ роняет:
    /// соединение закрывается (клиент увидит EOF), цикл продолжается.
    ///
    /// # Errors
    ///
    /// [`HttpError::Io`] — ошибка приёма соединения (листенер закрыт/ресурсы);
    /// решение (лог/повтор/выход) — за вызывающей стороной (демон, задача 7.4).
    pub fn serve(self) -> Result<(), HttpError> {
        for stream in self.listener.incoming() {
            match stream {
                Ok(stream) => {
                    let router = Arc::clone(&self.router);
                    let limits = self.limits;
                    let allowed_origins = self.allowed_origins.clone();
                    let _ = thread::Builder::new()
                        .name("api-conn".to_owned())
                        .spawn(move || {
                            handle_connection(stream, router, limits, allowed_origins);
                        });
                }
                Err(err) => return Err(HttpError::Io(err)),
            }
        }
        Ok(())
    }

    /// Запустить сервер в ФОНОВОМ потоке (тесты; поток живёт до выхода процесса —
    /// прецедент studio-cli main.rs:336–343). Для демона (7.4) — [`Self::serve`]
    /// в главном потоке.
    ///
    /// # Errors
    ///
    /// [`HttpError::Io`] — поток не создан.
    pub fn spawn(self) -> Result<thread::JoinHandle<()>, HttpError> {
        thread::Builder::new()
            .name("api-http".to_owned())
            .spawn(move || {
                let _ = self.serve();
            })
            .map_err(HttpError::Io)
    }
}

/// Занятый порт — actionable-сообщение (прецедент studio-cli main.rs:104–117;
/// parity-map:51: лок = привязка порта).
fn port_bind_error(port: u16, err: &io::Error) -> HttpError {
    let addr = format!("127.0.0.1:{port}");
    match err.kind() {
        io::ErrorKind::AddrInUse => HttpError::PortInUse { addr },
        _ => HttpError::Io(io::Error::new(
            err.kind(),
            format!("не удалось забиндить {addr}: {err}"),
        )),
    }
}

/// Обработка одного соединения: keep-alive-цикл запросов до close/таймаута/ошибки.
/// Ошибки ввода-вывода клиента игнорируются — один клиент не должен ронять демон
/// (прецедент studio-cli main.rs:119–123). Паники нет: все ошибки — значения
/// ([`HttpError`]) и error-ответы.
///
/// Аргументы — по значению: они перемещаются в поток соединения (требование `'static`;
/// ссылка жила бы меньше потока — `clippy::needless_pass_by_value` здесь ложен).
#[allow(clippy::needless_pass_by_value)]
fn handle_connection(
    mut stream: TcpStream,
    router: Arc<Router>,
    limits: Limits,
    allowed_origins: Vec<String>,
) {
    // Локальный демон: латентность важнее числа пакетов (Nagle только вредит).
    let _ = stream.set_nodelay(true);
    // Таймауты сокета: медленный клиент/сервер не держат соединение вечно
    // (studio-api/AGENTS.md:13 — таймауты на все обработчики; значения — Settings).
    // Ставятся ДО создания BufReader (иначе конфликт заимствований) и живут всё соединение.
    if stream.set_read_timeout(Some(limits.io_timeout)).is_err()
        || stream.set_write_timeout(Some(limits.io_timeout)).is_err()
    {
        return;
    }
    let mut reader = BufReader::new(&mut stream);
    let mut keep_alive = true;
    while keep_alive {
        let deadline = Instant::now() + limits.io_timeout;
        let req = match parse_request(&mut reader, deadline, &limits) {
            Ok(req) => req,
            Err(err) => {
                // Ошибка разбора (в т.ч. таймаут): best-effort error-ответ + close —
                // состояние соединения неизвестно (непрочитанное тело → рассинхрон
                // протокола при переиспользовании).
                let response = error_response(&err);
                let _ = response.write_to(reader.get_mut(), false);
                break;
            }
        };
        let wants_close = req.wants_close();
        let response = dispatch(req, &router, &allowed_origins, &limits);
        // Ошибки — всегда close (паритет C# Response.Close(), Dashboard.cs:129,132);
        // `Connection: close` клиента / HTTP/1.0 — close (Request::wants_close).
        let close = wants_close || response.status() >= 400;
        keep_alive = !close;
        if response.write_to(reader.get_mut(), !close).is_err() {
            // Клиент отключился — нормальный путь (прецедент main.rs:122–123).
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::response::Response;
    use serde_json::{Value, json};
    use std::fmt::Write as _;
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// Тестовые настройки: числа МАЛЕНЬКИЕ и — главное — ИЗ КОНФИГА (D-P7-8):
    /// io-таймаут 1 с, бюджет обработчика 1 с, тело 64 байта, заголовки 256 байт / 8 строк.
    /// Временный каталог — идиома репозитория (read.rs:917–927: настоящий диск, без моков).
    fn test_settings(tag: &str) -> Settings {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("studio-api-http-{}-{tag}-{n}", std::process::id()));
        fs::create_dir_all(&dir).expect("временный каталог создаётся");
        let file = dir.join("settings.json");
        fs::write(
            &file,
            r#"{ "ApiTimeoutSec": 1, "ApiHandlerTimeoutSec": 1,
                 "ApiMaxBodyBytes": 64, "ApiMaxHeaderBytes": 256, "ApiMaxHeaderCount": 8 }"#,
        )
        .expect("settings.json пишется");
        Settings::load(&file)
    }

    /// Тест-роутер-скелет (7.2): echo GET/POST, write-only путь (405), медленный
    /// обработчик (503). Конкретный список эндпоинтов — 7.3.
    fn test_router() -> Router {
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
            .get("/api/slow", |_| {
                thread::sleep(Duration::from_millis(1300));
                Ok(Response::json(200, &json!({ "ok": true })))
            })
    }

    /// Сервер на ephemeral-порту от ОС + фоновый поток (тесты НЕ трогают 8191 —
    /// прецедент main.rs:230–234; поток живёт до выхода процесса — main.rs:336–343).
    fn spawn_server() -> SocketAddr {
        let settings = test_settings("spawn");
        let server = HttpServer::bind(0, test_router(), &settings).expect("bind на ephemeral-порт");
        let addr = server.local_addr();
        server.spawn().expect("поток сервера создаётся");
        addr
    }

    /// Свой Origin для запросов тест-сервера (порт — забиненный, D-P7-2).
    fn origin(addr: SocketAddr, host: &str) -> String {
        format!("http://{host}:{}", addr.port())
    }

    /// Прочитать ответ (статусная строка + заголовки + тело по Content-Length) —
    /// клиентская сторона, НЕЗАВИСИМАЯ от серверного парсера (тест — настоящий провод).
    fn read_response<R: Read>(reader: &mut BufReader<R>) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut status_line = String::new();
        reader
            .read_line(&mut status_line)
            .expect("статусная строка");
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|token| token.parse().ok())
            .expect("статус — число");
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).expect("заголовки читаются");
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_lowercase(), value.trim().to_string()));
            }
        }
        let length: usize = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0_u8; length];
        if length > 0 {
            reader.read_exact(&mut body).expect("тело читается целиком");
        }
        (status, headers, body)
    }

    /// GET одним соединением (Connection: close).
    fn get(addr: SocketAddr, path: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        reader
            .get_mut()
            .write_all(request.as_bytes())
            .expect("запрос отправлен");
        reader.get_mut().flush().expect("flush");
        read_response(&mut reader)
    }

    /// POST одним соединением с необязательным Origin и телом.
    fn post(
        addr: SocketAddr,
        path: &str,
        origin_header: Option<&str>,
        body: &[u8],
    ) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let mut request = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
        if let Some(value) = origin_header {
            let _ = write!(request, "Origin: {value}\r\n");
        }
        let _ = write!(request, "Content-Length: {}\r\n\r\n", body.len());
        reader
            .get_mut()
            .write_all(request.as_bytes())
            .expect("заголовки отправлены");
        if !body.is_empty() {
            reader.get_mut().write_all(body).expect("тело отправлено");
        }
        reader.get_mut().flush().expect("flush");
        read_response(&mut reader)
    }

    /// Найти заголовок (имена в `read_response` — в нижнем регистре).
    fn header<'h>(headers: &'h [(String, String)], name: &str) -> Option<&'h str> {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn origin_matrix_post_vs_get() {
        let addr = spawn_server();
        // GET без Origin — пропуск (read-only, D-P7-2).
        assert_eq!(get(addr, "/api/echo").0, 200);
        // POST без Origin — 403 (Rust СТРОЖЕ C#: C# пропускал без Origin, parity-map:53).
        assert_eq!(post(addr, "/api/echo", None, b"{}").0, 403);
        // Свой Origin — localhost и 127.0.0.1 (порт — забиненный = из конфига).
        assert_eq!(
            post(addr, "/api/echo", Some(&origin(addr, "localhost")), b"{}").0,
            200
        );
        assert_eq!(
            post(addr, "/api/echo", Some(&origin(addr, "127.0.0.1")), b"{}").0,
            200
        );
        // Чужой Origin — 403.
        assert_eq!(
            post(addr, "/api/echo", Some("http://evil.example"), b"{}").0,
            403
        );
        // Свой хост, чужой порт — 403 (порт из конфига, не любой).
        assert_eq!(
            post(addr, "/api/echo", Some("http://localhost:1"), b"{}").0,
            403
        );
        // Регистронезависимость схемы/хоста.
        let upper = format!("HTTP://LOCALHOST:{}", addr.port());
        assert_eq!(
            post(addr, "/api/echo", Some(&upper), b"{}").0,
            200,
            "регистр Origin не важен"
        );
        // Несколько Origin — 403 (не установить единый доверенный источник).
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let request = format!(
            "POST /api/echo HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: {}\r\nOrigin: {}\r\nContent-Length: 2\r\n\r\n{{}}",
            origin(addr, "localhost"),
            origin(addr, "127.0.0.1")
        );
        reader
            .get_mut()
            .write_all(request.as_bytes())
            .expect("запрос");
        reader.get_mut().flush().expect("flush");
        assert_eq!(read_response(&mut reader).0, 403, "два Origin — отказ");
        // Ошибка — соединение закрывается (паритет C# Response.Close(), Dashboard.cs:129).
        let mut leftover = [0_u8; 1];
        assert_eq!(
            reader.read(&mut leftover).expect("чтение после 403"),
            0,
            "после error-ответа — EOF"
        );
    }

    #[test]
    fn get_whitelist_parity_405_and_404() {
        let addr = spawn_server();
        // GET на POST-only путь — 405 (паритет Dashboard.cs:132: не в whitelist).
        assert_eq!(get(addr, "/api/write-only").0, 405);
        // GET на неизвестный /api/* — 405 (в C# гейт whitelist стоит ДО switch).
        assert_eq!(get(addr, "/api/nonexistent").0, 405);
        // GET на зарегистрированный путь — 200.
        assert_eq!(get(addr, "/api/echo").0, 200);
        // Неизвестный /api/* POST (со своим Origin) — 404 (Dashboard.cs:387–389).
        assert_eq!(
            post(
                addr,
                "/api/nonexistent",
                Some(&origin(addr, "localhost")),
                b"{}"
            )
            .0,
            404
        );
        // Путь вне /api/ — 404 (в C# — index.html окна; веб-UI в Rust нет, открытый вопрос G4).
        assert_eq!(get(addr, "/unknown").0, 404);
    }

    #[test]
    fn slow_client_hits_timeout_from_config_and_daemon_stays_alive() {
        let addr = spawn_server();
        // Клиент прислал часть заголовков и замолчал: socket-таймаут (ApiTimeoutSec=1
        // — ИЗ КОНФИГА) → 408 + close. Значение таймаута пинится по времени.
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        stream
            .write_all(b"GET /api/echo HTTP/1.1\r\n")
            .expect("часть запроса");
        stream.flush().expect("flush");
        let mut reader = BufReader::new(&mut stream);
        let started = Instant::now();
        let (status, _, _) = read_response(&mut reader);
        let elapsed = started.elapsed();
        assert_eq!(status, 408, "медленный клиент — Request Timeout");
        assert!(
            elapsed >= Duration::from_millis(900),
            "ответ — после срабатывания таймаута из конфига (ApiTimeoutSec=1), а не сразу: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(10),
            "соединение закрылось по таймауту, а не висит вечно: {elapsed:?}"
        );
        // Демон жив: обычный запрос — обычный ответ.
        assert_eq!(get(addr, "/api/echo").0, 200);
    }

    #[test]
    fn silent_client_times_out_and_daemon_stays_alive() {
        let addr = spawn_server();
        // Клиент подключился и НЕ прислал ничего: read-таймаут → 408 + close
        // (прецедент main.rs:380–409 — там демон отвечал 200-заглушкой, здесь — честный 408).
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let started = Instant::now();
        let (status, _, _) = read_response(&mut reader);
        let elapsed = started.elapsed();
        assert_eq!(status, 408);
        assert!(
            elapsed >= Duration::from_millis(900),
            "таймаут из конфига, а не сразу: {elapsed:?}"
        );
        assert_eq!(
            get(addr, "/api/echo").0,
            200,
            "демон жив после тихого клиента"
        );
    }

    #[test]
    fn handler_timeout_gives_503_and_daemon_stays_alive() {
        let addr = spawn_server();
        // Обработчик спит 1.3 с; бюджет ApiHandlerTimeoutSec=1 (из конфига) → 503.
        let (status, _, _) = get(addr, "/api/slow");
        assert_eq!(status, 503, "бюджет обработчика — из конфига");
        // Демон жив: застрявший поток обработчика не тронул accept-цикл.
        assert_eq!(get(addr, "/api/echo").0, 200);
    }

    #[test]
    fn concurrent_clients_all_get_response() {
        let addr = spawn_server();
        // Параллельные соединения (прецедент main.rs:411–433): 8 клиентов одновременно.
        let mut handles = Vec::new();
        for _i in 0..8_u32 {
            handles.push(thread::spawn(move || get(addr, "/api/echo")));
        }
        for (i, handle) in handles.into_iter().enumerate() {
            let (status, _, _) = handle.join().expect("поток клиента не паникует");
            assert_eq!(status, 200, "клиент {i} получил ответ");
        }
        // После параллельных соединений демон жив (accept-цикл не завис).
        assert_eq!(get(addr, "/api/echo").0, 200);
    }

    #[test]
    fn malformed_requests_get_error_responses_and_daemon_stays_alive() {
        let addr = spawn_server();
        // Каждый кейс — новое соединение; сервер отвечает кодом ошибки и НЕ падает
        // (прецедент main.rs:355–378). Лимиты — из конфига: тело 64 Б, заголовки
        // 256 Б / 8 строк.
        let mut big_header = b"GET /api/echo HTTP/1.1\r\nHost: h\r\nX-Big: ".to_vec();
        big_header.extend(std::iter::repeat_n(b'a', 300));
        big_header.extend_from_slice(b"\r\n\r\n");
        let mut many_headers = b"GET /api/echo HTTP/1.1\r\nHost: h\r\n".to_vec();
        for i in 0..10 {
            many_headers.extend_from_slice(format!("X-N: {i}\r\n").as_bytes());
        }
        many_headers.extend_from_slice(b"\r\n");
        let cases: Vec<(Vec<u8>, u16)> = vec![
            (b"GARBAGE\r\n\r\n".to_vec(), 400), // битая request-line
            (b"GET / HTTP/9.9\r\nHost: h\r\n\r\n".to_vec(), 400), // версия
            (
                b"GET http://evil.example/ HTTP/1.1\r\nHost: evil.example\r\n\r\n".to_vec(),
                400, // absolute-form — не прокси
            ),
            (b"GET /api/echo HTTP/1.1\r\n\r\n".to_vec(), 400), // HTTP/1.1 без Host
            (
                b"GET /api/echo HTTP/1.1\r\nHost: h\r\nContent-Length: abc\r\n\r\n".to_vec(),
                400,
            ), // битый CL
            (
                b"GET /api/echo HTTP/1.1\r\nHost: h\r\nContent-Length: 0\r\nContent-Length: 0\r\n\r\n"
                    .to_vec(),
                400, // дубликат CL
            ),
            (
                b"GET /api/echo HTTP/1.1\r\nHost: h\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec(),
                501, // chunked не поддерживается
            ),
            (
                b"POST /api/echo HTTP/1.1\r\nHost: h\r\nContent-Length: 999999\r\n\r\n".to_vec(),
                413, // тело больше лимита — НЕ читается
            ),
            (big_header, 431),     // строка заголовка больше лимита
            (many_headers, 431),   // строк заголовков больше лимита
        ];
        for (raw, expected) in cases {
            let mut stream = TcpStream::connect(addr).expect("соединение");
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .expect("таймаут");
            let mut reader = BufReader::new(&mut stream);
            reader.get_mut().write_all(&raw).expect("отправка");
            reader.get_mut().flush().expect("flush");
            let (status, _, _) = read_response(&mut reader);
            assert_eq!(
                status,
                expected,
                "кейс {:?} — ожидаемый статус {expected}",
                String::from_utf8_lossy(&raw)
            );
        }
        // Обрезанное тело: клиент сделал half-close (FIN на запись, не закрывая чтение)
        // → сервер увидит EOF на середине тела → 400. (try_clone+drop НЕ даёт FIN,
        // пока открыт оригинал — разделение ссылок на сокет.)
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        stream
            .write_all(b"POST /api/echo HTTP/1.1\r\nHost: h\r\nContent-Length: 10\r\n\r\nabc")
            .expect("часть тела");
        stream.flush().expect("flush");
        stream
            .shutdown(std::net::Shutdown::Write)
            .expect("half-close записи");
        let mut reader = BufReader::new(&mut stream);
        assert_eq!(
            read_response(&mut reader).0,
            400,
            "обрезанное тело — BadRequest"
        );
        // Демон жив после всех таких клиентов: обычный запрос — обычный ответ.
        assert_eq!(get(addr, "/api/echo").0, 200);
    }

    #[test]
    fn binds_loopback_only() {
        let settings = test_settings("loopback");
        let server = HttpServer::bind(0, Router::new(), &settings).expect("bind");
        let addr = server.local_addr();
        assert_eq!(
            addr.ip(),
            Ipv4Addr::LOCALHOST,
            "bind только 127.0.0.1 (не 0.0.0.0 — studio-api/AGENTS.md:3)"
        );
        assert_ne!(addr.port(), 0, "ОС должна выдать реальный порт");
    }

    #[test]
    fn busy_port_is_single_instance_lock() {
        let settings = test_settings("lock");
        let first = HttpServer::bind(0, test_router(), &settings).expect("первый bind");
        let addr = first.local_addr();
        // Второй инстанс на том же порту — отказ (порт = лок, parity-map:51;
        // прецедент main.rs:289–302).
        let second = HttpServer::bind(addr.port(), Router::new(), &settings);
        let err = second.err().expect("занятый порт отклоняется");
        assert!(
            matches!(err, HttpError::PortInUse { .. }),
            "PortInUse: {err}"
        );
        let msg = err.to_string();
        assert!(msg.contains("уже занят"), "нужно объяснить причину: {msg}");
        // Первый инстанс жив и принимает соединения.
        first.spawn().expect("поток сервера");
        assert_eq!(get(addr, "/api/echo").0, 200);
    }

    #[test]
    fn keep_alive_two_requests_one_connection() {
        let addr = spawn_server();
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        // Первый запрос (HTTP/1.1 — keep-alive по умолчанию).
        reader
            .get_mut()
            .write_all(b"GET /api/echo HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("первый запрос");
        reader.get_mut().flush().expect("flush");
        let (status, headers, _) = read_response(&mut reader);
        assert_eq!(status, 200);
        assert_eq!(header(&headers, "connection"), Some("keep-alive"));
        // Второй запрос в том же соединении — тоже 200 (keep-alive работает).
        reader
            .get_mut()
            .write_all(b"GET /api/echo HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
            .expect("второй запрос");
        reader.get_mut().flush().expect("flush");
        assert_eq!(
            read_response(&mut reader).0,
            200,
            "второй запрос — в том же соединении"
        );
        // Третий — с Connection: close: ответ + close.
        reader
            .get_mut()
            .write_all(b"GET /api/echo HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("третий запрос");
        reader.get_mut().flush().expect("flush");
        let (status, headers, _) = read_response(&mut reader);
        assert_eq!(status, 200);
        assert_eq!(header(&headers, "connection"), Some("close"));
        // После close — EOF (соединение закрыто сервером).
        let mut leftover = [0_u8; 1];
        assert_eq!(
            reader.read(&mut leftover).expect("чтение"),
            0,
            "после close — EOF"
        );
    }

    #[test]
    fn pipelined_two_requests_one_segment_no_tail_loss() {
        // MINOR-2 (ревьюер 7.2): регресс бага №1 «потеря хвоста chunk-а» закреплён в репо.
        // keep_alive_two_requests_one_connection шлёт запросы РАЗНЫМИ записями/flush —
        // хвост терять негде; баг проявляется только на ПайПЛАЙНЕ (два запроса одним TCP-
        // сегментом, одна запись): старый багованный read_line читал chunk 512 Б и терял
        // байты после первого \n — второй запрос пропадал (сервер таймаутил → 408).
        // Оба запроса обязаны получить 200 (хвост не потерян).
        let addr = spawn_server();
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        // Одна запись — оба запроса одним сегментом (второй — с Connection: close).
        let pipelined: &[u8] = concat!(
            "GET /api/echo HTTP/1.1\r\nHost: h\r\n\r\n",
            "GET /api/echo HTTP/1.1\r\nHost: h\r\nConnection: close\r\n\r\n",
        )
        .as_bytes();
        stream.write_all(pipelined).expect("пайплайн-запрос");
        stream.flush().expect("flush");
        let mut reader = BufReader::new(&mut stream);
        let (status1, _, _) = read_response(&mut reader);
        let (status2, _, _) = read_response(&mut reader);
        assert_eq!(status1, 200, "первый пайплайн-запрос");
        assert_eq!(status2, 200, "второй пайплайн-запрос — хвост не потерян");
        // Демон жив после пайплайна: обычный запрос — обычный ответ.
        assert_eq!(get(addr, "/api/echo").0, 200);
    }

    #[test]
    fn http10_closes_connection() {
        let addr = spawn_server();
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        reader
            .get_mut()
            .write_all(b"GET /api/echo HTTP/1.0\r\n\r\n")
            .expect("запрос 1.0");
        reader.get_mut().flush().expect("flush");
        let (status, headers, _) = read_response(&mut reader);
        assert_eq!(status, 200);
        assert_eq!(
            header(&headers, "connection"),
            Some("close"),
            "HTTP/1.0 — close по умолчанию"
        );
        let mut leftover = [0_u8; 1];
        assert_eq!(reader.read(&mut leftover).expect("чтение"), 0);
    }

    #[test]
    fn post_body_json_reaches_handler() {
        let addr = spawn_server();
        // Тело → serde_json::Map → обработчик (ReadFacade::enqueue возьмёт &Map — read.rs:563).
        let (status, _, body) = post(
            addr,
            "/api/echo",
            Some(&origin(addr, "localhost")),
            br#"{"topic":"koty","count":2}"#,
        );
        assert_eq!(status, 200);
        let parsed: Value = serde_json::from_slice(&body).expect("JSON-ответ");
        assert_eq!(parsed["topic"], json!("koty"), "тело дошло до обработчика");
        // Пустое тело — пустой объект (паритет C# Body(), Dashboard.cs:426).
        let (status, _, body) = post(addr, "/api/echo", Some(&origin(addr, "localhost")), b"");
        assert_eq!(status, 200);
        let parsed: Value = serde_json::from_slice(&body).expect("JSON-ответ");
        assert_eq!(parsed["topic"], Value::Null, "пустое тело → пустой объект");
    }
}
