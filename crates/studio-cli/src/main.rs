//! aistudio-rs — CLI-хаб AI Studio (порт C#-версии `D:\AI\app`).
//!
//! Фаза 2, задача 2.1: daemon-режим `--no-window` — TCP-листенер
//! `127.0.0.1:8191` (один инстанс: занятый порт = демон уже работает),
//! персистентный (живёт, пока его не остановят; самозакрытие C# через 120/150 с
//! простоя — осознанное расхождение, `docs/parity-map.md`, «Расхождения»),
//! минимальный HTTP-200, чтобы браузер из `START.bat` не висел.
//!
//! Фаза 3, задача 3.7: команда `make` — постановка задачи в очередь (вертикальный
//! срез, `order_of_work` п.3): разбор аргументов → `BuildJob` (studio-core) →
//! `JobQueue.Add` (studio-queue) → «QUEUED {id}» (модуль [`make`]). HTTP-путь к
//! окну/демону и ход-вывод (STAGE/PROGRESS/FILE) — отложены до фазы 7 (studio-api);
//! `ps` (`ShowProcs`) — отдельная задача (studio-proc, parity-map:115); полные
//! `mcp|ui` — фазы 6–8.
//!
//! Правила крейта — `AGENTS.md` рядом.

mod make;

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "\
aistudio-rs <команда>

Команды:
  selftest    проверки приложения (скелет фазы 0; полный порт — фаза 8)
  make        постановка задачи в очередь (фаза 3, задача 3.7)
  ps          список процессов (C# ShowProcs; studio-proc — отдельная задача)
  mcp         MCP-мост через stdio (фаза 7)
  ui          запуск окна интерфейса (фаза 6)

Флаги:
  --no-window запуск демона без окна (TCP 127.0.0.1:8191; один инстанс)";

// Числа демона — в одном месте (AGENTS.md: «числа — только в конфиге»; системы
// настроек ещё нет, поэтому временное место — константы здесь).
// TODO фаза 3: вынести DAEMON_PORT и CONN_READ_TIMEOUT в settings/config.

/// Порт демона (контракт `START.bat`/`STOP.bat`: `Get-NetTCPConnection -LocalPort 8191`).
const DAEMON_PORT: u16 = 8191;

/// Таймаут чтения запроса соединения: висящий клиент не держит поток вечно.
const CONN_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// Тело HTTP-заглушки демона: `START.bat` открывает браузер на порт 8191 —
/// браузер должен получить ответ, а не висеть. Полный API — фаза 7.
const DAEMON_BODY: &str = "AI Studio daemon (phase 2 skeleton)";

/// Адрес демона: только loopback (внешний доступ не нужен) + [`DAEMON_PORT`].
fn daemon_addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], DAEMON_PORT))
}

/// Разбор аргументов — тестируемая часть `main`.
#[derive(Debug, PartialEq, Eq)]
enum Invocation {
    /// `--no-window`: персистентный демон (задача 2.1).
    Daemon,
    Selftest,
    /// `make <рецепт> …`: постановка задачи в очередь (задача 3.7); аргументы после `make`.
    Make(Vec<String>),
    /// Команда известна, но появится в одной из фаз 2–8.
    NotImplemented(String),
    Unknown(String),
    Usage,
}

/// `--no-window` — аргумент, а не субкоманда, поэтому проверяется ДО диспетча
/// по `args.first()` (в любой позиции аргументов).
fn parse_invocation(args: &[String]) -> Invocation {
    if args.iter().any(|arg| arg == "--no-window") {
        return Invocation::Daemon;
    }
    match args.first().map(String::as_str) {
        None => Invocation::Usage,
        Some("selftest") => Invocation::Selftest,
        // C# Program.cs:60: `make` → `Cli(args[1..])` — аргументы рецепта после слова `make`.
        Some("make") => Invocation::Make(args.iter().skip(1).cloned().collect()),
        Some(cmd @ ("ps" | "mcp" | "ui")) => Invocation::NotImplemented(cmd.to_owned()),
        Some(other) => Invocation::Unknown(other.to_owned()),
    }
}

/// Путь settings.json (C# Settings.cs:89–91: `AppContext.BaseDirectory\..\settings.json` —
/// `bin\aistudio.exe` → `app\settings.json`). Портативный exe: каталог exe → родитель.
/// `current_exe` не удался (практически невозможно) — `settings.json` от текущего каталога.
fn default_settings_path() -> PathBuf {
    match std::env::current_exe() {
        Ok(exe) => exe.parent().and_then(std::path::Path::parent).map_or_else(
            || PathBuf::from("settings.json"),
            |dir| dir.join("settings.json"),
        ),
        Err(_) => PathBuf::from("settings.json"),
    }
}

/// Бинд TCP-листенера демона. Занятый порт — лок единственного инстанса:
/// если демон уже работает, второй не поднимается (`main` печатает сообщение
/// и выходит с ненулевым кодом).
fn bind_daemon_listener(addr: SocketAddr) -> anyhow::Result<TcpListener> {
    TcpListener::bind(addr).map_err(|err| match err.kind() {
        ErrorKind::AddrInUse => anyhow::anyhow!(
            "порт {addr} уже занят — вероятно, демон AI Studio уже запущен \
             (или порт недавно освобождён и держится в `TIME_WAIT`).\n\
             Что сделать: остановите демон (STOP.bat или taskkill /F /IM aistudio-rs.exe); \
             если его нет — подождите пару минут, пока ОС освободит порт, и повторите."
        ),
        _ => anyhow::anyhow!(
            "не удалось занять порт {addr}: {err}.\n\
             Что сделать: проверьте, свободен ли порт, и повторите запуск демона."
        ),
    })
}

/// Обработка одного соединения: минимальный HTTP-200 с текстом-заглушкой —
/// `START.bat` открывает браузер на `http://127.0.0.1:8191`, браузер не должен
/// висеть. Тело запроса не разбирается (полный API — фаза 7). Вызывается в
/// отдельном потоке; ошибки ввода-вывода клиента игнорируются — один клиент
/// не должен ронять демон.
fn handle_connection(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(CONN_READ_TIMEOUT));
    let mut buf = [0_u8; 1024];
    let _ = stream.read(&mut buf); // заголовок запроса отбрасываем
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{DAEMON_BODY}",
        DAEMON_BODY.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
    // drop(stream) закрывает соединение; при выходе процесса ОС освобождает порт.
}

/// Accept-цикл демона: бесконечный — процесс живёт, пока его не остановят
/// (keep-alive, решение фазы 0). Поток на соединение — не дочерний процесс:
/// сироты невозможны, все потоки умирают вместе с процессом (`STOP.bat`
/// проверяет ноль сирот и освобождение порта).
fn serve(listener: &TcpListener) {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                // Builder::spawn (в отличие от thread::spawn) возвращает Result —
                // исчерпание ресурсов не роняет демон паникой.
                if let Err(err) = std::thread::Builder::new()
                    .name("daemon-conn".to_owned())
                    .spawn(move || handle_connection(stream))
                {
                    eprintln!("демон: не удалось обработать соединение: {err}");
                }
            }
            Err(err) => eprintln!("демон: ошибка приёма соединения: {err}"),
        }
    }
}

/// Daemon-режим `--no-window` (задача 2.1): бинд [`daemon_addr`] (порт = лок
/// единственного инстанса) и персистентный accept-цикл. `addr` — параметр,
/// чтобы тесты брали ephemeral-порт; `main` передаёт константный 8191.
///
/// Завершение (Ctrl+C / kill): дефолтный консольный хендлер Windows убивает
/// процесс по Ctrl+C — ОС освобождает порт, все потоки умирают вместе с
/// процессом; дочерних процессов нет, поэтому сироты невозможны. Явный
/// `SetConsoleCtrlHandler` сознательно НЕ добавлен — для скелета фазы 2 это
/// оверинжиниринг; путь taskkill проверен E2E smoke (порт освобождён, 0 сирот).
fn run_daemon(addr: SocketAddr) -> anyhow::Result<()> {
    let listener = bind_daemon_listener(addr)?;
    let pid = std::process::id();
    println!("aistudio-rs демон: слушаю http://{addr} (PID {pid})");
    serve(&listener);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse_invocation(&args) {
        Invocation::Usage => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Invocation::Selftest => {
            println!("aistudio-rs selftest — скелет фазы 0");
            println!("[ok] binary launched");
            println!("[ok] аргументы разобраны");
            println!("ВСЁ OK");
            ExitCode::SUCCESS
        }
        Invocation::Daemon => match run_daemon(daemon_addr()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("{err:#}");
                ExitCode::FAILURE
            }
        },
        Invocation::Make(args) => {
            // Задача 3.7: `make` → BuildJob + JobQueue.Add → «QUEUED {id}» (parity-map:59–63).
            let out = make::run(&args, &default_settings_path());
            for line in &out.stdout {
                println!("{line}");
            }
            for line in &out.stderr {
                eprintln!("{line}");
            }
            ExitCode::from(u8::try_from(out.exit).unwrap_or(1))
        }
        Invocation::NotImplemented(cmd) => {
            eprintln!("команда `{cmd}` появится в одной из фаз 2–8 (см. IMPLEMENTATION_PLAN.md)");
            ExitCode::FAILURE
        }
        Invocation::Unknown(other) => {
            eprintln!("неизвестная команда: {other}");
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    /// Ephemeral-порт от ОС: тесты не должны трогать 8191 (контракт живого
    /// демона на машине владельца).
    fn ephemeral_addr() -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], 0))
    }

    #[test]
    fn no_window_flag_is_an_argument_not_a_subcommand() {
        assert_eq!(
            parse_invocation(&argv(&["--no-window"])),
            Invocation::Daemon
        );
        // Флаг проверяется до диспетча по args.first(): работает в любой позиции.
        assert_eq!(
            parse_invocation(&argv(&["selftest", "--no-window"])),
            Invocation::Daemon
        );
        assert_eq!(
            parse_invocation(&argv(&["--no-window", "make"])),
            Invocation::Daemon
        );
    }

    #[test]
    fn existing_commands_dispatch_unchanged() {
        assert_eq!(parse_invocation(&argv(&[])), Invocation::Usage);
        assert_eq!(parse_invocation(&argv(&["selftest"])), Invocation::Selftest);
        // Задача 3.7: `make` — своя ветка с аргументами после слова `make` (C# Cli(args[1..])).
        assert_eq!(
            parse_invocation(&argv(&["make"])),
            Invocation::Make(Vec::new())
        );
        assert_eq!(
            parse_invocation(&argv(&["make", "photo", "--topic", "Коты"])),
            Invocation::Make(argv(&["photo", "--topic", "Коты"]))
        );
        // `ps` (ShowProcs — studio-proc, parity-map:115) и mcp/ui остаются за фаз 2–8.
        for cmd in ["ps", "mcp", "ui"] {
            assert_eq!(
                parse_invocation(&argv(&[cmd])),
                Invocation::NotImplemented(cmd.to_owned())
            );
        }
        assert_eq!(
            parse_invocation(&argv(&["нет-такой"])),
            Invocation::Unknown("нет-такой".to_owned())
        );
    }

    #[test]
    fn listener_binds_on_free_ephemeral_port() -> anyhow::Result<()> {
        let listener = bind_daemon_listener(ephemeral_addr())?;
        let addr = listener.local_addr()?;
        assert_ne!(addr.port(), 0, "ОС должна выдать реальный порт");
        // Контракт «порт в Listen»: соединение принимается (демон жив).
        TcpStream::connect(addr)?;
        Ok(())
    }

    #[test]
    fn busy_port_is_rejected_with_actionable_message() -> anyhow::Result<()> {
        let probe = bind_daemon_listener(ephemeral_addr())?; // этот листенер держит порт
        let addr = probe.local_addr()?;
        match bind_daemon_listener(addr) {
            Ok(_) => anyhow::bail!("занятый порт должен отклоняться (один инстанс)"),
            Err(err) => {
                let msg = format!("{err:#}");
                assert!(msg.contains("уже занят"), "нужно объяснить причину: {msg}");
                assert!(msg.contains("STOP.bat"), "нужно сказать, что делать: {msg}");
            }
        }
        Ok(())
    }

    /// Отправить запрос и прочитать весь ответ (демон закрывает соединение —
    /// `Connection: close`).
    fn send_and_read(stream: &mut TcpStream, request: &[u8]) -> anyhow::Result<String> {
        stream.write_all(request)?;
        stream.flush()?;
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf)?;
        Ok(String::from_utf8(buf)?)
    }

    /// Валидный ответ 200: статусная строка, `Content-Length` соответствует
    /// телу, тело — заглушка демона.
    fn assert_valid_http_200(response: &str) {
        assert!(
            response.starts_with("HTTP/1.1 200"),
            "ожидался 200: {response}"
        );
        let (head, body) = response
            .split_once("\r\n\r\n")
            .expect("ответ с разделителем заголовков");
        let content_length = head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .expect("заголовок Content-Length");
        assert_eq!(
            content_length,
            DAEMON_BODY.len().to_string(),
            "Content-Length должен соответствовать телу:\n{response}"
        );
        assert_eq!(body, DAEMON_BODY, "тело должно быть заглушкой:\n{response}");
    }

    /// Тестовый демон на ephemeral-порту. `serve()` бесконечен — фоновый
    /// поток умрёт вместе с процессом теста.
    fn spawn_test_daemon() -> anyhow::Result<SocketAddr> {
        let listener = bind_daemon_listener(ephemeral_addr())?;
        let addr = listener.local_addr()?;
        std::thread::spawn(move || serve(&listener));
        Ok(addr)
    }

    #[test]
    fn daemon_answers_minimal_http_200() -> anyhow::Result<()> {
        let addr = spawn_test_daemon()?;
        let mut stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let response = send_and_read(&mut stream, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")?;
        assert_valid_http_200(&response);
        Ok(())
    }

    #[test]
    fn malformed_requests_get_valid_response_and_daemon_stays_alive() -> anyhow::Result<()> {
        let addr = spawn_test_daemon()?;
        // Демон не разбирает запрос (полный API — фаза 7): даже мусор и
        // обрезанная request-line получают валидный 200.
        let all_bytes: Vec<u8> = (0..=255_u8).collect(); // все байты, включая 0x00
        let cases: [&[u8]; 3] = [
            b"\xFF\xFE\x00\x01 garbage \r\n\r\n",
            b"GET / HTTP/9.99 TRUNCATED", // обрезанная request-line: без CRLF
            &all_bytes,
        ];
        for case in cases {
            let mut stream = TcpStream::connect(addr)?;
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let response = send_and_read(&mut stream, case)?;
            assert_valid_http_200(&response);
        }
        // Демон жив после таких клиентов: обычный запрос — обычный ответ.
        let mut stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let response = send_and_read(&mut stream, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")?;
        assert_valid_http_200(&response);
        Ok(())
    }

    #[test]
    fn silent_client_hits_read_timeout_and_daemon_stays_alive() -> anyhow::Result<()> {
        let addr = spawn_test_daemon()?;
        // Клиент подключился, но НЕ прислал ничего: read() блокируется до
        // CONN_READ_TIMEOUT. (Частичный запрос таймаута НЕ даёт — read()
        // возвращает полученные байты сразу, и демон отвечает немедленно;
        // это покрыто malformed_requests_get_valid_response_and_daemon_stays_alive.)
        let mut stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(Some(CONN_READ_TIMEOUT * 2))?;
        let started = Instant::now();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf)?; // EOF после закрытия соединения демоном
        let elapsed = started.elapsed();
        let response = String::from_utf8(buf)?;
        assert_valid_http_200(&response);
        assert!(
            elapsed >= CONN_READ_TIMEOUT / 2,
            "ответ должен прийти после срабатывания read-timeout ({CONN_READ_TIMEOUT:?}), а не сразу: {elapsed:?}"
        );
        assert!(
            elapsed < Duration::from_secs(15),
            "соединение должно закрыться по таймауту, а не висеть вечно: {elapsed:?}"
        );
        // Демон жив и принимает новых клиентов после «тихого» соединения.
        let mut stream2 = TcpStream::connect(addr)?;
        stream2.set_read_timeout(Some(Duration::from_secs(5)))?;
        let response2 = send_and_read(&mut stream2, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")?;
        assert_valid_http_200(&response2);
        Ok(())
    }

    #[test]
    fn concurrent_clients_all_get_response() -> anyhow::Result<()> {
        let addr = spawn_test_daemon()?;
        let mut handles = Vec::new();
        for i in 0..4_u32 {
            handles.push(std::thread::spawn(move || -> anyhow::Result<String> {
                let mut stream = TcpStream::connect(addr)?;
                stream.set_read_timeout(Some(Duration::from_secs(10)))?;
                let request = format!("GET /client{i} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
                send_and_read(&mut stream, request.as_bytes())
            }));
        }
        for handle in handles {
            let response = handle.join().expect("поток клиента не должен паниковать")?;
            assert_valid_http_200(&response);
        }
        // После параллельных соединений демон жив (accept-цикл не завис).
        let mut stream = TcpStream::connect(addr)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let response = send_and_read(&mut stream, b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")?;
        assert_valid_http_200(&response);
        Ok(())
    }

    #[test]
    fn handle_connection_survives_client_early_disconnect() -> anyhow::Result<()> {
        let listener = TcpListener::bind(ephemeral_addr())?;
        let addr = listener.local_addr()?;
        let client = TcpStream::connect(addr)?;
        drop(client); // клиент отключился, не отправив запрос
        let (server_side, _) = listener.accept()?;
        handle_connection(server_side); // не должен паниковать при EOF/ошибке записи
        Ok(())
    }
}
