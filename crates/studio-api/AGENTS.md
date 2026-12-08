# studio-api — правила крейта (scoped, hb п.11)

- HTTP `127.0.0.1`, порт из конфига: до cutover — 8191 (8190 занято живым C#-приложением;
  обе apps на 8190 разом подерутся за queue.json).
- Origin-проверка на ВСЕХ POST (нет Origin/чужой Origin — отказ); файлы отдаются только
  из output/runs/сравнений — путь только через песочницу studio-core.
- MCP stdio-мост: песочница и на этом уровне (tool `generate` с `text_file`/`prompt_file`
  — отказ вне `D:\AI` и папок проектов; e2e через файловый редирект, не pipe).
- ACP JSON-RPC 2.0: `initialize`, `session/new`, `session/prompt`, `session/update`,
  `session/request_permission` — паритет контракта.
- REST + CLI-команды не дублируют логику: очередь и генерация — только через
  studio-queue/studio-media; BuildJob — единственная точка входа.
- Таймауты на все обработчики; один инстанс (порт + PID-лок); daemon-модель:
  закрытие UI-клиента не убивает daemon.

## Модуль `read` — in-process read-фасад (задача 6.0b, slice фазы 7.1)

- `ReadFacade` (src/read.rs): снимок очереди (элементы/статусы/позиция/ETA/VRAM — под
  строки `QueueReadout`, `<design_system>`:211), рецепты, настройки, проекты + постановка
  (`enqueue`) — данные вкладок UI «Очередь»/«Создать»/«Настройки» (граница фаза 6:
  ui → core+theme+api — UI получает данные только через api).
- Очередь — экземпляр владельца (`Arc<JobQueue>`); работа с ней ТОЛЬКО через её API:
  прямых чтений/записей queue.json из фасада нет (класс known-bugs «CLI interim Load+Add
  гонка» не повторяется). Восстановление Job при Load владельца — `ReadFacade::restore`
  (builder Queue.cs:73/89 — `BuildJob`).
- `enqueue` — только через `studio_core::build_job` (единая точка входа, parity-map:62);
  проверок песочницы/лицензий фасад не дублирует; отказ BuildJob — ДО постановки
  (очередь владельца не засоряется, правило studio-queue).
- «Start» НЕ принимается: у фасада НЕТ методов start/pause/resume/stop — ▶ и управление
  запуском только у владельца (правило 4 CLAUDE.md; parity-map:53). cancel/hold/bulk
  (studio-queue их имеет) — открытый вопрос фазы 6.3/7, семантику не выдумываем
  (REPORT задачи 6.0b).
- Снапшот-типы — `serde::Serialize` только, без `Deserialize`: UI потребляет Rust-типы
  directly (парсинга нет); queue.json имеет ручной сериализатор studio-queue (item.rs,
  NIT-8 — derive молча потерял бы поле). Фаза 7 (HTTP) сериализует эти типы как есть.
  Обоснование — модуль-документация src/read.rs.
- Все числа (порт, дефолт count, режим переписчика) — из `Settings`, не хардкод;
  ETA/VRAM в снимке — pass-through recipes.json (расчётных полей фасад не выдумывает;
  расчёт ETA и VRAM-мьютекс — открытые вопросы, фаза 4/6 + studio-media).

## Модуль `http` — рукописное HTTP-ядро (задача 7.2, фаза 7)

- Сервер (`HttpServer`): bind ТОЛЬКО `127.0.0.1`, порт — `Settings.daemon_port` (один
  инстанс: порт = лок, parity-map:51 — PID-локи в C# нет); персистентный accept-цикл
  (D-P7-4: демон живёт до STOP); поток на соединение — std threads (D-P7-1: выбор
  автора 7.2 — нулевые новые зависимости; прецедент std-демона studio-cli).
- Рукописный парсинг (D-P7-1: без `hyper`/`reqwest`/`axum`): request-line, заголовки,
  тело по `Content-Length` — ВСЁ с лимитами из `Settings` (D-P7-8: `api_timeout_sec`,
  `api_handler_timeout_sec`, `api_max_body_bytes`, `api_max_header_bytes`,
  `api_max_header_count` — новые ключи ТОЛЬКО полями структуры, known-bugs:44–49);
  переполнение/битый запрос → error-ответ (400/408/413/431/501), не паника.
- Маршрутизация-скелет (`Router`): `(method, path)` → обработчик; GET-whitelist —
  паритет Dashboard.cs:416–417: GET на `/api/*` без GET-маршрута → 405
  (Dashboard.cs:132); конкретный список эндпоинтов — 7.3 (`/api/queue/bulk` и
  `/api/bye` ОБЯЗАНЫ exposed, parity-map:73).
- Origin-гейт (D-P7-2 — Rust СТРОЖЕ C#): все методы кроме GET обязаны иметь ровно один
  Origin из allowlist (`http://localhost:<порт>` + `http://127.0.0.1:<порт>`, порт —
  из конфига); нет Origin → 403 (C# пропускал — осознанное расхождение; мосты MCP/CLI
  обязаны слать Origin, Mcp.cs:134).
- Таймауты на всё: socket I/O + дедлайн разбора + keep-alive-пауза
  (`api_timeout_sec` → 408) + бюджет обработчика (`api_handler_timeout_sec` → 503).
- Keep-alive (HTTP/1.1 default — опрос 700/2000 мс не переподключается, parity-map:67);
  ошибки — всегда close (паритет C# `Response.Close()`).
- Тело — `Request::json_object`: `serde_json::Map` (паритет C# `JsonObject`;
  `ReadFacade::enqueue` принимает `&Map`); сырые байты — `Request::body` (`/api/upload`).
- WebSocket ВООБЩЕ нет (parity-map:67,83 — в C# его нет: опрос `/api/state` 700/2000 мс
  + `/api/queue/state` 1/2 с). Ошибки — только `HttpError` (thiserror).
- Бизнес-эндпоинты (`/api/run`, `/api/state` и т.п.) — 7.3; интеграция в daemon
  `run_daemon` studio-cli — 7.4.