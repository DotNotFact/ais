# Архитектура AIS

Полная спецификация — мастер-промт `<architecture>`; здесь — зафиксированный каркас,
от которого отталкиваются фазы 2+.

## Расположение
Корень Cargo определяется по `Cargo.toml` проекта. Данные и движки остаются в настроенном
`AiRoot`. Сборка и запуск из другой папки описаны в [README](../README.md).

## Граф крейтов (ацикличен; rust-reviewer сверяет `cargo tree`)
```
studio-core   — домен: recipes, settings, projects, песочница, лицензии (корень, без соседей)
studio-proc   → core   — процессы, Job Objects, 0 сирот
studio-queue  → core   — очередь, queue.json-совместимость, атомарная запись
studio-media  → core+proc — адаптеры движков, VRAM-мутекс
studio-api    → core+queue+media — HTTP 127.0.0.1, MCP, ACP
studio-theme  — только gpui: токены, палитры, примитивы (без бизнес-логики)
studio-ui     → core+theme+api — GPUI-воркспейсы (модели чтения)
studio-cli    → все — бинарь ais (selftest|make|mcp|acp|ui|ps|free|stop|plugins|lab|ask|harness|models|motion-check|motion-plan; полный список — `ais` без аргументов)
```

### Крейты AIS 2.0 (скелеты, фаза 0.7–0.8)

Шесть крейтов созданы пустыми (тикеты 0.7–0.8 плана `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`),
без зависимостей; границы появятся в фазах 2–8:

```
studio-store     → core (позже) — экспорт/импорт job-bundle (.ais-bundle), стерилизатор
studio-market    → core+installer (позже) — каталог плагинов, проверки, пайплайн установки
studio-brief     → core+crypto (позже) — переписчик промптов, схема брифа, гейт лени
studio-calc      → core+media (позже) — инвентарь железа, VRAM-модель, рекомендации
studio-installer → core (позже) — очередь загрузок, SHA-256, распаковка и размещение
studio-crypto    → core (позже) — целостность встроенных правил (ed25519-индекс)
```

Запрещённые зависимости для всех шести: `studio-ui`, `studio-api`, `studio-cli`.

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
| CLI | `studio-cli` | HTTP к демону (stdio для `mcp`/`acp`) | команды — `ais` без аргументов (`USAGE`), в т.ч. `make`, `selftest`, `mcp`, `acp`, `ui`; флаг `--no-window` — демон |

Путь клиента: `repo_snapshot` (или `/api/health`) → задача (`generate` / `session/prompt` /
`POST /api/run`) → `queue_status`/`/api/queue` → файл в `<AiRoot>/output/<Kind>/<тема>/`.
▶ нажимает владелец: `session/prompt` отвечает `end_turn` сразу после постановки в очередь.
Эндпоинтов и инструментов start/pause/resume/stop нет (правило 4), песочница проверяется
в `BuildJob` (общая для всех входов).

Охрана вызовов — `studio-api::guard` (задача 7.9), один слой на все входы: watchdog повторов
(`WatchdogRepeatLimit`/`WatchdogWindowSec`), политика `ToolPolicy` (`ask`/`never`/`deny`),
журналы `logs/audit.jsonl` и `logs/incidents.jsonl`. Все числа — из `Settings` (D-P7-8).

## Данные и портативность
- Общий путь настроек для CLI и окна определяет `studio_api::read::default_settings_path`.
- `Settings::data_dir` задаёт `<AiRoot>/data`. В нём находятся очередь, логи и запуски.
- Вывод — только `<AiRoot>/output/<Kind>/<тема>`. Переименование проекта не меняет каталоги движков.
- Fira Code вшивается как asset; лицензия OFL-1.1 прикладывается.

## Слои (по порядку работы, order_of_work)
харнес → реверс-инжиниринг (parity-map) → каркас + вертикальный срез → core+queue+CLI →
studio-theme + showcase (ДО UI) → media+proc+daemon → UI-воркспейсы → api → тесты
непрерывно → циклы улучшения → упаковка/cutover.
