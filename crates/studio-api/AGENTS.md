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