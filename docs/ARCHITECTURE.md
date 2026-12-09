# ARCHITECTURE.md — архитектура studio-rs (каркас фазы 0)

Полная спецификация — мастер-промт `<architecture>`; здесь — зафиксированный каркас,
от которого отталкиваются фазы 2+.

## Расположение
Отдельный workspace `D:\AI\studio-rs\` (корень `D:\AI` смешивает движки ~145 ГБ, исходники,
доки и вывод — `<folder_audit>`). Движки остаются на месте и не трогаются (правило 2).

## Граф крейтов (ацикличен; rust-reviewer сверяет `cargo tree`)
```
studio-core   — домен: recipes, settings, projects, песочница, лицензии (корень, без соседей)
studio-proc   → core   — процессы, Job Objects, 0 сирот
studio-queue  → core   — очередь, queue.json-совместимость, атомарная запись
studio-media  → core+proc — адаптеры движков, VRAM-мутекс
studio-api    → core+queue+media — HTTP 127.0.0.1, MCP, ACP
studio-theme  — только gpui: токены, палитры, примитивы (без бизнес-логики)
studio-ui     → core+theme+api — GPUI-воркспейсы (модели чтения)
studio-cli    → все — бинарь aistudio-rs (make|ps|selftest|mcp|ui)
```

UI-слой: `studio-ui` — оболочка на `gpui-kit` (версия закреплена точно в
`[workspace.dependencies]`, D-P6-1: 0.12+ зовёт нестабильный `str::trim_prefix` и не собирается
на stable). `studio-theme` остаётся zero-deps; конвертер цвета в gpui живёт в `studio-ui`.
Вкладки: Создать / Очередь / Результаты / Сравнить / Настройки / Что работает. Содержимое —
задачи 6.1–6.4, доступность и визуальная приёмка — 6.5.

## Daemon-модель (один exe)
- Очередь, движки и Job Object живут в daemon-процессе (`--no-window`); закрытие окна ≠
  shutdown (опционально трей); `KILL_ON_JOB_CLOSE` добивает дерево — 0 сирот.
- CLI `make`/`ps` ходит в живой daemon через `127.0.0.1:<порт>` или поднимает его (Р23).
- Один инстанс: порт + PID-лок. Порт до cutover — 8191.

## Мосты клиентов (MCP, ACP, HTTP, CLI)
Один демон, одна очередь. Мосты — тонкие адаптеры: они не пишут `queue.json` и не строят
`Job`, а ходят к живому демону по HTTP (D-P7-4) с обязательным `Origin` (D-P7-2).
Контракт для внешних клиентов — скилл `studio-access`.

| Вход | Код | Протокол | Что отдаёт |
|---|---|---|---|
| HTTP | `studio-api::http` + `::endpoints` | рукописный HTTP/1.1, `127.0.0.1:<DaemonPort>` | 10 GET + 4 POST (`/api/run`, `/api/queue/cancel`, `/api/queue/bulk`, `/api/bye`) |
| MCP | `studio-api::mcp` | stdio, JSON-RPC 2.0 (построчно) | инструменты `generate`, `queue_status`, `cancel`, `repo_snapshot`, `verify` |
| ACP | `studio-api::acp` | stdio, ACP v1 (студия = агент) | `initialize`, `session/new`, `session/prompt`, `session/cancel` |
| CLI | `studio-cli` | HTTP к демону | `make`, `selftest`, `mcp`, `acp`, `--no-window` |

Путь клиента: `repo_snapshot` (или `/api/health`) → задача (`generate` / `session/prompt` /
`POST /api/run`) → `queue_status`/`/api/queue` → файл в `D:\AI\output\<Kind>\<тема>\`.
▶ нажимает владелец: `session/prompt` отвечает `end_turn` сразу после постановки в очередь.
Эндпоинтов и инструментов start/pause/resume/stop нет (правило 4), песочница проверяется
в `BuildJob` (общая для всех входов).

Охрана вызовов — `studio-api::guard` (задача 7.9), один слой на все входы: watchdog повторов
(`WatchdogRepeatLimit`/`WatchdogWindowSec`), политика `ToolPolicy` (`ask`/`never`/`deny`),
журналы `logs/audit.jsonl` и `logs/incidents.jsonl`. Все числа — из `Settings` (D-P7-8).

## Данные и портативность
- Настройки/очередь/логи: `%APPDATA%\ai-studio-rs\` по умолчанию; портативный режим —
  маркер `portable.txt` рядом с exe (или флаг CLI), тогда `data\` рядом с exe.
- recipes/workflows/prompts: сначала читаются из `D:\AI\app\` (совместимость); миграция —
  `tools/migrate_recipes.ps1` + запись в decisions.md.
- Вывод — только `D:\AI\output\<Kind>\<тема>\`; путь из настроек.
- Fira Code вшивается как asset; лицензия OFL-1.1 прикладывается.

## Слои (по порядку работы, order_of_work)
харнес → реверс-инжиниринг (parity-map) → каркас + вертикальный срез → core+queue+CLI →
studio-theme + showcase (ДО UI) → media+proc+daemon → UI-воркспейсы → api → тесты
непрерывно → циклы улучшения → упаковка/cutover.