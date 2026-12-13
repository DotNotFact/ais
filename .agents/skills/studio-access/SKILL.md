---
name: studio-access
description: Контракт подключения любого клиента (MCP, ACP, HTTP, CLI) к AI Studio — repo_snapshot → задача → queue_status, песочница, очередь, ▶ только владелец, охрана вызовов. Применяется при подключении новой нейронки или написании клиента студии. Не использовать, когда нужен адаптер движка внутри studio-rs — для этого engine-adapters; сборка внешнего MCP-сервера с нуля — mcp-builder.
---

# studio-access — как подключиться к AI Studio

Студия — ОДИН демон и ОДНА очередь. Клиент (нейронка, редактор, скрипт) только ставит
задачи и читает статусы. Он не запускает движки и не пишет `queue.json`.

## Главное правило

Генерация — только через очередь; ▶ нажимает владелец (правило 4 `D:\AI\AGENTS.md`).
Клиент получает `QUEUED <id>` и дальше спрашивает статус. «Сгенерируй и покажи результат
сразу» — нельзя: результат появится после ▶.

## Четыре входа, один демон

| Вход | Запуск | Транспорт |
|---|---|---|
| MCP | `aistudio-rs.exe mcp` | stdio, построчный JSON-RPC 2.0 |
| ACP | `aistudio-rs.exe acp` | stdio, построчный JSON-RPC 2.0 (ACP v1, студия = агент) |
| HTTP | демон `aistudio-rs.exe --no-window` | `127.0.0.1:<DaemonPort>` из `settings.json` (до cutover 8191) |
| CLI | `aistudio-rs.exe make <рецепт> --topic <тема> …` | тот же HTTP, живой демон |

Демон не поднят — мост сам запускает `--no-window` в фоне и ждёт `/api/health`.
Второй демон не поднимается: порт — это лок (один инстанс).

## Подключение по MCP

Запись в `.mcp.json` клиента (образец — `D:\AI\.mcp.json`):

```json
{ "mcpServers": { "ai-studio": { "command": "<путь>\\aistudio-rs.exe", "args": ["mcp"] } } }
```

Инструменты (`tools/list`):

| Инструмент | Аргументы | Что делает |
|---|---|---|
| `generate` | `recipe`, `group` (обязательны); `text`, `raw`, `count`, `aspect`, `duration`, `image`, `voice`, `voice_id`, `name`, `text_file`, `extra_file`, `queue_group` | Задача в очередь (`POST /api/run`) |
| `queue_status` | `id` (необязателен) | Очередь: что идёт, что готово, пути файлов |
| `cancel` | `id` | Отмена задачи |
| `pc_health` | — | Индикаторы ПК (VRAM/температура/память/диск; без снимка — честный текст) |
| `whats_running` | — | Службы: генератор/переписчик/голос и модели в памяти |
| `recent_files` | `group`, `kind`, `limit` (необязательны) | Последние результаты из output с промптами |
| `review_create` | `title` (обязателен), `pairs` или `items` | Карточка сравнения в «Сравнить» для решения владельца |
| `review_result` | `id` | Решение владельца по карточке (или «ещё не решил») |
| `voices_list` / `voices_add` | — / `name`, `recipe` | Библиотека голосов: список / добавить |
| `tts_prepare` / `dict_add` | `text` / `word`, `value` | Подготовка озвучки (ударения/слова риска) / запись в словарь |
| `repo_snapshot` | — | Снимок репозитория (`harness/hydrate.ps1`), только чтение |
| `verify` | `gates` (имена из списка) | Приёмочный гейт `harness/verify.ps1` |

`free_pc` в списке нет: нужен action-путь владельца (выгрузка моделей останавливает идущую задачу) — TODO 7.5 в studio-rs.

`raw: false` — текст перепишет переписчик программы. Готовый промпт передавай с `raw: true`.
Ошибка приходит как `isError` с текстом; повторять тот же вызов не нужно (см. «Охрана»).

## Подключение по ACP

Клиент находит команду `acp` (Orca v1, Zed, Cursor — любой ACP v1). Порядок:

1. `initialize` → `protocolVersion: "1"`, `authMethods: []` (локальная студия, входа нет).
2. `session/new` → `{sessionId}`; `cwd` обязателен, абсолютный и внутри песочницы `AiRoot`;
   непустой `mcpServers` отклоняется (`-32602`).
3. `session/prompt` → `{stopReason}`: `end_turn` — задача встала в очередь (не «готово!»),
   `refusal` — отказ (текст дословно), `cancelled` — отмена.
4. `session/cancel` (уведомление) — отменяет последнюю задачу сессии.

Ход сообщений — уведомления `session/update` (`agent_message_chunk`, `tool_call`).
Рецепт сессии — `_meta.recipe` в `session/new` (по умолчанию `photo`).
Политика `ask` требует ответа на `session/request_permission`
(`allow_once`/`allow_always`/`reject_once`/`reject_always`); молчание = отказ.

## Подключение по HTTP

Пиши только `127.0.0.1`. На любой не-GET обязателен заголовок `Origin`:
`http://localhost:<порт>` или `http://127.0.0.1:<порт>`. Без него — 403 (D-P7-2).

GET: `/api/state?w=1`, `/api/recipes`, `/api/settings`, `/api/queue`, `/api/queue/state`,
`/api/projects`, `/api/version`, `/api/health`, `/api/file`, `/api/thumb`.
POST: `/api/run` (задача), `/api/queue/cancel`, `/api/queue/bulk`, `/api/bye` (останов).
Эндпоинтов start/pause/resume/stop НЕТ — это операции владельца (правило 4).

## Поток работы клиента

1. `repo_snapshot` (или `GET /api/health`) — студия жива, состояние известно.
2. `generate` / `session/prompt` / `POST /api/run` — задача в очередь, получить `id`.
3. `queue_status` / `GET /api/queue` — ждать `done` и пути файлов; процент и этап пока
   не отдаются (нет воркера очереди — `TODO.md`, G8).
4. Файл результата — `D:\AI\output\<Kind>\<тема>\`; отдавать её владельцу, не копировать.

## Границы

- Песочница: `text_file`, `extra_file`, `prompt_file`, `cwd` — только внутри `D:\AI` и папок
  проектов. Нарушение — отказ ДО очереди, три дословных сообщения C#.
- Движки (ComfyUI, TTS, Ollama, Blender) напрямую не запускать: две модели в VRAM — нехватка
  памяти. Единственное исключение — `tools/run_workflow.py` для 3D при пустой очереди.
- Результаты не переносить из `output\`; входы, что надо хранить, — `<тема>\inputs\`.

## Охрана вызовов (задача 7.9)

Один слой `studio-api::guard` на все входы:

- **watchdog**: тот же вызов (имя + аргументы) `WatchdogRepeatLimit` раз за `WatchdogWindowSec`
  → вызов остановлен (MCP `isError`, ACP `refusal`, HTTP 429) и записан в `logs/incidents.jsonl`.
  Останов — сигнал «я зациклился»: меняй аргументы или спроси владельца, не повторяй.
- **политика** `ToolPolicy`: `ask` (по умолчанию), `never` (без вопросов), `deny` (опасные
  действия `generate`/`prompt`/`run`/`verify` запрещены).
- **аудит**: `logs/audit.jsonl` — когда, канал, кто, действие, исход. Клиенту его читать не
  нужно; это журнал владельца.

## Скиллы: один канон

Скилл — каталог с `SKILL.md` и frontmatter `name` + `description` (стандарт agentskills.io).
Физическая копия одна: `.agents/skills/<name>/`. `.claude/skills/<name>` — junction на неё,
его создаёт `pwsh harness/skills-link.ps1` (ссылки в git не лежат). Копию не разводить:
`verify.ps1` (skills-gate) краснеет, если скилл не виден через `.claude/skills` или копия
разошлась с каноном.

## Новый клиент — чек-лист

- [ ] Запись в конфиг клиента (`.mcp.json` или команда `acp`) с путём к exe.
- [ ] Свой `AGENTS.md` клиента — не больше 10 строк: ссылка на `D:\AI\AGENTS.md` и маршрут.
  Правила не копировать: канон один.
- [ ] Клиент показывает владельцу `QUEUED <id>` и статус, а не выдаёт задачу за готовый результат.
- [ ] Повтор после `isError`/`refusal`/429 не делается автоматически.
- [ ] Свой файл слоя — строка в таблице `docs/agent/README.md` (правило «новая нейронка»).
