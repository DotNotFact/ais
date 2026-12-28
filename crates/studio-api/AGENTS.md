# studio-api — правила крейта (scoped, hb п.11)

- HTTP `127.0.0.1`, порт из конфига: до cutover — 8191 (8190 занято живым C#-приложением;
  обе apps на 8190 разом подерутся за queue.json).
- Origin-проверка на ВСЕХ POST (нет Origin/чужой Origin — отказ); файлы отдаются только
  из output/runs/сравнений — путь только через песочницу studio-core.
- MCP stdio-мост: песочница и на этом уровне (tool `generate` с `text_file`/`prompt_file`
  — отказ вне `D:\AI` и папок проектов; e2e через файловый редирект, не pipe).
- ACP JSON-RPC 2.0 v1 (задача 7.6, модуль `acp`): `initialize`, `session/new`,
  `session/prompt`, `session/update`, `session/cancel`; `session/request_permission` —
  задача 7.9 (в baseline агент не выдаёт разрешений).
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
- «Start» НЕ exposed по HTTP: у фасада ЕСТЬ методы управления запуском
  (`start_queue`/`pause_queue`/`resume_item`/`stop_now`, read.rs) — их зовёт окно
  владельца напрямую (in-process), а HTTP-роутов start/pause/resume/stop НЕТ —
  ▶ только владелец (правило 4 CLAUDE.md; parity-map:53; аудит 13.12.2026:
  прежняя формулировка «методов нет» противоречила коду и кнопкам окна).
  Операции владельца
  (задача 7.3, D-P7-3): `cancel` (Queue.cs:295–306 — waiting/paused → cancelled) и
  `bulk` (QueueOps.cs:11–72 — «Голос…», «Пауза», «Снять паузу»): обёртки над
  `JobQueue::cancel`/`ops::bulk`, семантика дословно C# (только не начатые; идущие/готовые —
  skipped с причиной; лимит — `Settings::queue_bulk_limit`), не выдумана; отклонения
  (библиотека голосов, пересборка Job в SetVoice — отложены) — в отчёте 7.3.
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
  (Dashboard.cs:132); конкретный список эндпоинтов — [`endpoints`] (7.3;
  `/api/queue/bulk` и `/api/bye` exposed, parity-map:73).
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
- Бизнес-эндпоинты (`/api/run`, `/api/state` и т.п.) — [`endpoints`] (7.3); интеграция в
  daemon `run_daemon` studio-cli — 7.4.

## Модуль `endpoints` — HTTP-эндпоинты (задача 7.3, фаза 7)

- `endpoints::router(Arc<ReadFacade>)` — таблица маршрутов 7.3: 10 GET (`/api/state?w=1`,
  `/api/recipes`, `/api/settings`, `/api/queue`, `/api/queue/state`, `/api/projects`,
  `/api/version`, `/api/health`, `/api/file?path=`, `/api/thumb?path=`) + 4 POST
  (`/api/run`, `/api/queue/cancel`, `/api/bye`, `/api/queue/bulk`; phase7_plan:11–18,
  parity-map:71/73). Обработчики — `Fn(&Request) -> Result<Response, HttpError>` над
  фасадом: REST не дублирует логику (очередь — studio-queue, генерация — BuildJob).
- ОБЯЗАНЫ exposed: `/api/queue/bulk` + `/api/bye` (parity-map:73 — два FINDING: в
  известном whitelist C# их не значилось, но index.html дёргает — 1960/3095).
- НЕ выставляются (правило 4, decisions:76–77; ▶ только владелец):
  `/api/queue/{start,pause,stopnow,retry,remove,move}`, `/api/webtask`,
  `/api/launch`, `/api/action` и прочие C# action-эндпоинты — НЕ регистрируются в
  `Router` → 405 (GET, whitelist) / 404 (POST) автоматически.
- Исключение (7.5, осознанное изменение границы — TODO): `POST /api/free` exposed
  как путь MCP `free_pc` (отмена идущего прогона + выгрузка + proc-kill ролей;
  не запуск). Origin-гейт POST — как у всех; в routes-gate плана FORBID → POST.
- `/api/run` → `ReadFacade::enqueue` (BuildJob — единая точка входа; фасад НЕ дублирует
  песочницу/лицензии; G10: auto-политика как в фасаде, decisions:148 п.4): 200
  `{error:null, id, group}` (id = LastId, 8 hex — Queue.cs:30) / 409 при отказе BuildJob
  (Dashboard.cs:302–306); ошибка записи очереди — 500.
- bulk: фасад → `ops::bulk`; лимит — `Settings::queue_bulk_limit` (D-P7-8: числа из
  конфига; поле уже было — не добавлено); форма ответа — C# `{changed, skipped:[{id,name,
  reason}], voice?, error?}` (QueueOps.cs:9); ошибки — 200 + `error` в теле (C#).
- Файлы `/api/file` + `/api/thumb` — ТОЛЬКО через песочницу studio-core
  (`ReadFacade::allowed_output_file`: `Under` Program.cs:220 дословно + `full_path`
  нормализация ДО проверки префикса): корни результатов (`projects::roots` = OutputRoot +
  outputRoot проектов) + runs (только `/api/file`, Dashboard.cs:376); вне песочницы /
  нет файла → 404 (Dashboard.cs:376–377). thumb: настоящая миниатюра
  `Gallery.ThumbAsync` через ffmpeg (кэш `D:\dev-cache\aistudio-thumbs`);
  `Cache-Control: max-age=86400` — паритет Dashboard.cs:216.
- `/api/health` — МИНИМАЛЬНЫЙ (жив + очередь): полный health движков требует studio-proc
  (api НЕ может звать proc, decisions:85–87) → отложен в 7.4 (демон-владелец).
- Query-параметры хендлеры парсят сами из сырой строки `Request::query` (percent-decode;
  `+` не пробел — C# QueryString); `?w=1` у `/api/state` — пульс опроса C# (метка
  самозакрытия), Rust-демон персистентный (D-P7-4) — ответ тот же.
- Тело запроса → `Request::json_object` (`serde_json::Map`); `sendBeacon` `/api/bye`
  шлёт НЕ-JSON тело — хендлер тело не разбирает. Ошибки — только `HttpError`.

## Модуль `mcp` — MCP-сервер на stdio (задача 7.5, фаза 7)

- `McpServer` (`src/mcp.rs`): построчный JSON-RPC 2.0 на stdio — `initialize`, `ping`,
  `tools/list`, `tools/call` (паритет C# `Mcp.cs:135–166`); уведомления без `id` ответа не
  ждут; неизвестный метод → `-32601`, битый JSON → `-32700`, не-объект → `-32600`,
  `tools/call` без имени → `-32602`. stdout — ТОЛЬКО сообщения протокола, логи — в stderr.
- Инструменты D-P7-5: `generate` (payload → `POST /api/run`; `enqueue=true` всегда — только
  очередь, ▶ у владельца), `queue_status` (`/api/queue`, фильтр по `id`), `cancel`
  (`POST /api/queue/cancel?id=`); голоса/словарь (`voices_*`, `tts_prepare`, `dict_add`);
  поверх доменов (12.12.2026): `pc_health`/`whats_running` (снимок health), `recent_files`
  (Gallery), `review_create`/`review_result` (Reviews), `free_pc` (7.5: POST
  `/api/free` — отмена/выгрузка/proc-kill на демоне; protected у guard).
  Все — тонкий мост в демона по HTTP.
- Мост — тонкий адаптер к ЖИВОМУ демону по HTTP (D-P7-4): не пишет `queue.json` и не строит
  `Job`; `BuildJob` и песочница — на сервере. Демон не поднят → `--no-window` + опрос
  `/api/health` (Mcp.cs:321–328). `Origin` обязателен — [`http::Client`] (D-P7-2).
- Whitelist аргументов [`GENERATE_ARGS`]: чужие ключи клиента в `POST /api/run` не попадают
  (нельзя задать `force`, `prompt_file`, `project` в обход UI). `text_file`/`extra_file`
  песочничит `BuildJob` (Р29); `prompt_file` в MCP НЕТ (parity-map:48).
- Инструменты ХАРНЕСА (задача 7.8): `repo_snapshot` (hydrate.ps1 → текст снимка) и `verify`
  (`harness/verify.ps1` c `-Only <гейты>`; whitelist [`VERIFY_GATES`], 20 имён, сверка с `$knownGates` — тест `verify_gates_match_verify_ps1_known_gates`). Свободного shell
  нет — допускаются только имена гейтов; таймаут `Settings::HarnessTimeoutSec`, по истечении
  дерево снимается (`taskkill /T /F`). Вывод — в `logs/mcp-<имя>.log`, ответ — хвост; полный лог
  `logs/verify.log` ведёт harness. Лок «один verify разом» — в самом скрипте (`logs/verify.lock`
  + PID), мост код 3 отдаёт как «verify уже идёт». Харнес ищется от exe/родителей/cwd.
- `queue_status` без процента/этапа/остатка (`leftSec`/`startsInSec`) — их даёт движковый
  воркер (G8, не реализован); строка — статус/тема/файлы/шаги. Расхождение формы — отчёт 7.5.
- Тесты — живой контур: HTTP-сервер 7.3 на ephemeral-порту + реальный `queue.json` (моков
  нет); песочница проверяется отказом `BuildJob` ДО постановки в очередь.

## Модуль `acp` — ACP-адаптер на stdio (задача 7.6, фаза 7)

- `AcpServer` (`src/acp.rs`): построчный JSON-RPC 2.0, протокол ACP v1 (stable; v2 — Preview,
  не реализован). AIS = АГЕНТ, Orca/Zed/Cursor = КЛИЕНТ. stdout — только сообщения
  протокола, логи — в stderr; батчи запрещены (массив → `-32600`).
- `initialize` → `protocolVersion "1"`, `agentCapabilities` (`loadSession: false`, без
  image/audio/embeddedContext, без mcp http/sse), `authMethods: []`; до `initialize` прочие
  запросы → `-32600` (исключение — `ping`).
- `session/new`: `cwd` обязателен, абсолютный и внутри `AiRoot` (паритет песочницы MCP);
  непустой `mcpServers` → `-32602` (чужой процесс из запроса клиента = поверхность атаки);
  `_meta.recipe` — рецепт сессии, иначе `photo`.
- `session/prompt` — ВАРИАНТ 1 (правило 4): задача в очередь через `POST /api/run`
  (`enqueue=true`), ответ `end_turn` сразу; `refusal` — отказ `BuildJob` с текстом, `cancelled`
  — отмена (НЕ ошибка RPC). Ход виден в `session/update`: `agent_message_chunk`, `tool_call`.
  Блоки prompt: `text` и `resource_link` (путь в песочнице; первая картинка → `image`).
- `session/cancel` — УВЕДОМЛЕНИЕ: снимает последнюю задачу сессии (`/api/queue/cancel`) и
  помечает сессию; ход, не успевший ответить, закрывается `cancelled`.
- Мост — тот же [`http::Client`] (D-P7-4), автозапуск `--no-window`, `Origin` (D-P7-2).
- Охрана вызовов (задача 7.9): политика `ask` → перед `session/prompt` агент шлёт
  `session/request_permission` (`allow_once`/`allow_always`/`reject_once`/`reject_always`);
  `allow_always` помнится в [`Session`] (`allowed`); ожидание — `Settings::AcpPermissionTimeoutSec`,
  нет ответа → `refusal` (fail-closed). Собственные id агента — отдельный счётчик; ответ клиента
  (сообщение БЕЗ `method`) роутится по id ожидающему ходу, а не считается запросом. Watchdog
  повторов — тот же [`crate::guard`], что у MCP/HTTP (окно — на `session/prompt`).

## Модуль `guard` — охрана вызовов (задача 7.9, фаза 7)

- `Guard` (`src/guard.rs`) — ОДИН слой на три входа. `check(channel, actor, action, args, protected)`
  зовётся ДО действия: watchdog (имя + канонический JSON аргументов; `WatchdogRepeatLimit` за
  `WatchdogWindowSec`, скользящее окно) и запрет `ToolPolicy: deny` для `protected` (опасные —
  [`is_protected`]: `generate`/`prompt`/`run`/`verify`/`free_pc`). `needs_ask(protected)` — политика `ask`
  (ACP и MCP запрашивают подтверждение у клиента, MCP без поддержки форм отказывает). `record(...)`/`note(...)` — строка аудита после
  решения. Числа — ТОЛЬКО из `Settings` (D-P7-8); неизвестная политика → `ask` (fail-safe).
- Журналы — `<AiRoot>/logs/audit.jsonl` (когда, канал, кто, действие, хеш + начало аргументов,
  исход) и `<AiRoot>/logs/incidents.jsonl` (срабатывания watchdog: count/limit/window — читает
  владелец). Запись best-effort: сбой диска вызов не ломает.
- Поведение каналов при срабатывании: MCP — `isError` с объяснением, ACP — `stopReason: refusal`
  + чанк с причиной, HTTP — 429 `{error}`; в очередь при этом ничего не встаёт.
- Тесты — юнит (порог, окно, разные аргументы, deny/ask, парсинг) + интеграция в каждом канале;
  ACP-диалог — дуплекс на loopback `TcpStream` (`Cursor` не может ответить во время запроса).
  Запросы выполняются в потоках, рукопожатие — по порядку в потоке чтения.
- Тесты — живой контур (HTTP-сервер 7.3 на ephemeral-порту + реальный `queue.json`);
  песочница проверяется отказом до постановки в очередь.
