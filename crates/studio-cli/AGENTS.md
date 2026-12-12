# studio-cli — правила крейта (scoped, hb п.11)

- Бинарь `aistudio-rs`: `make | ps | selftest | mcp | acp | ui | lab` — паритет UX сообщений с C#
  («QUEUED id», «ERROR …»); код возврата — паритет.
- `mcp` (задача 7.5) — MCP-сервер на stdio: протокол в `studio_api::mcp`, здесь только
  `stdin.lock()`/`stdout.lock()`; stdout — только JSONL протокола, логи — в stderr
  (лишняя строка ломает сессию агента).
- `acp` (задача 7.6) — ACP-адаптер на stdio (протокол ACP v1): реализация в `studio_api::acp`,
  здесь только stdio-цикл и настройки. `Stdout` (не `StdoutLock`): ход пишет из своего
  потока, замок берёт адаптер. Кода `acp` в C# НЕТ — паритет «changed» (decisions 2026-12-06).
- `make`/`ps` ходят в живой daemon через `127.0.0.1:<DaemonPort>` или поднимают его
  (урок C# known-bugs Р23); один инстанс: порт + PID-лок.
  С 7.4 так и есть: демон (`--no-window`, [`daemon`]) — HTTP-сервер studio-api
  (ядро 7.2 + эндпоинты 7.3) поверх живого `ReadFacade`; `make` → payload →
  `POST /api/run` (Program.cs:1414–1416), `BuildJob` и очередь — НА СЕРВЕРЕ, CLI
  `queue.json` не пишет (гонка Load+Add known-bugs снята). Клиент — [`client`]
  (`TcpStream`, `Origin` обязателен — D-P7-2). PID-лок `harness\service.pid` —
  контракт `START.bat`/`STOP.bat` (штатный выход убирает файл; `taskkill` — нет,
  файл снимает STOP.bat). Команда `ps` — отдельная задача (studio-proc, эндпоинта нет).
  Ctrl+C в `--wait` (exit 130, Program.cs:1432) — отложен: обработчика сигналов в std
  нет, зависимость ради него не вводилась (отчёт 7.4).
- Ошибки: `anyhow` (бинарь); сообщения для человека: «что случилось + что сделать».
- Тесты песочницы обязаны падать в BuildJob до `JobQueue.Add` — очередь владельца
  не засоряется реальными задачами.
- E2E CLI: запуск через `Start-Process -Wait -PassThru -NoNewWindow
  -RedirectStandardOutput` (прямой запуск в pwsh даёт дублированный вывод WinExe);
  MCP e2e — через файловый редирект.
- selftest (фаза 8): все проверки C# SelfTest.cs; 55-КБ монолит декомпозировать на
  модули studio-core / studio-media / studio-cli. Сейчас (фаза 0) — честная заглушка,
  помеченная в REPORT.md.