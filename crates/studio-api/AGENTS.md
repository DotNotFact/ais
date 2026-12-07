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