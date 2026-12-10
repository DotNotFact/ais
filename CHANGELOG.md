# CHANGELOG — studio-rs

Все значимые изменения проекта. Формат: [Unreleased] для текущей работы; закрытое —
в секции версии. Правило 9 `D:\AI\CLAUDE.md`: доки меняются вместе с кодом, в том же коммите.

## [Unreleased]

### Исправлено
- **Баг-хант по крейтам остальных фаз (10.12.2026).** Систематическое ревью 7 крейтов
  (workflow, read-only) + верификация каждой находки по коду и C#-эталону (урок: часть
  находок оказалась ложной — отклонены после проверки). Три подтверждённых бага исправлены,
  каждый с тестом, два — с мутационной проверкой:
  1. `studio-api` / ACP `file_uri_path` декодировал только `%20` — не-ASCII пути (кириллица
     от клиентов Zed/Cursor, ACP v1 URI процент-кодированы) оставались литералом, картинка
     молча обнулялась на `File.Exists`. Фикс: полный `percent_decode` (commit `a18c249`).
  2. `studio-media` машина прогресса ComfyUI извлекала `node` через `as_str` (только строка)
     — числовой `node` (ComfyUI может слать числом; C# `node.ToString()`) терялся →
     `ok=true` → преждевременный обрыв прогона. Фикс: `node_id` (строка или число) в
     `executing`/`executed` (commit `fbbcf0a`).
  3. `studio-media` `put_input` считал тики файла с секундным разрешением (`as_secs()`),
     теряя 100нс C# `LastWriteTimeUtc.Ticks` — два входа с одинаковой длиной и mtime в
     пределах секунды дали бы одно имя (коллизия). Фикс: `subsec_nanos()/100` (commit
     `a18d8a5`).
  Ложные находки верифицированы и отклонены: «машина прогресса не обработана» (обрабатывает
  все типы кадров, comfy.rs:817–874), «устаревшие комментарии» (комментарии корректны).
  Остаточные находки (bridge-timeout 5с vs бюджет обработчика 30с; непокрытые пути ошибок
  save/bulk/cancel; VRAM ok-flag; `under()` drive-root) — триаж с владельцем/триггером в
  `docs/known-bugs.md`. Полный `verify.ps1` GREEN (exit 0, пропущено 0).

### Добавлено
- **Срез 6.5b «Роль slider у темы + Tab-достижимость» (10.12.2026, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Переключатель темы — `Role::Slider`; значение
  темы через AccessKit (`aria_label` «Тема: Тёмная/Светлая», обновляется при смене); стрелки
  left/right/up/down переключают тему, Home/End ставят первую/последнюю (`on_key_down` +
  `Keystroke.key`). MINOR-1 ревью 6.5a закрыт: `theme_toggle_reachable_via_tab` — Tab-порядок
  замыкается на theme-toggle, снятие `tab_stop` ловится мутацией (тест покраснел → восстановлен
  → зелёный). Тесты: 4 headless. Reduced-motion (Windows `AnimationsEnabled` + переключатель)
  ОТЛОЖЕН с открытыми вопросами (чтение системного флага не ложится в границу ui → core+theme+api;
  механизм пока без потребителя — пружин/анимаций нет, правило 5) — см. IMPLEMENTATION_PLAN
  6.5b-motion и TODO.
- **Задача 6.5a «Клавиатурная навигация оболочки» (09.12.2026, срез 6.5, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Вкладки и переключатель темы стали
  Tab-остановками (`track_focus` + `tab_stop(true)`, focus-handle'ы в `Shell`): клавиша Tab
  переводит фокус между вкладками, Enter/Space активирует вкладку/переключатель под фокусом
  (`ClickEvent::Keyboard` на key-up — правило gpui-kit: `track_focus` + `on_click`, отдельные
  биндинги не нужны), клик даёт фокус. Остаток 6.5 (роль slider у темы + стрелки/Home/End +
  AccessKit-значение, reduced-motion, визуальная приёмка 375/768/1280 × dark/light + ui-qa) —
  срезы 6.5b/6.5c (последний — железо владельца). Тесты: 4 headless (Tab-навигация,
  активация Enter/Space, переключатель темы клавиатурно); мутация (снял `tab_stop` у вкладок)
  проверена (покраснел → восстановлен → зелёный). Независимое ревью: ГОТОВО (MINOR-1 —
  Tab-достижимость theme-toggle, отнесена в 6.5b).
- **Задача 6.4 «Настройки» и «Что работает» (09.12.2026, веха B плана восстановления
  `D:\AI\docs\TODO_PATH.md`).** «Настройки»: строки чисел и путей только для чтения из
  модели фасада (`settings::rows` — 10 полей `SettingsView`, порядок детерминированный;
  числа из конфига, UI не дублирует и не хардкодит); `load_warning` — дословно баннером
  `settings-warning` (честный фолбэк: владелец видит причину, почему настройки взяты по
  умолчанию, Settings.cs:85/109–111); контролов правки НЕТ — фасад read-only (6.0b),
  правка настроек отложена в 6.4b (валидация + атомарное сохранение + негативные тесты).
  «Что работает»: честное «нет данных» (`health::no_data_text`) — не «здоровый» статус и
  не выдуманные значения (health требует studio-proc, он вне границы UI; api не зовёт
  proc — decisions 08.12; `/api/health` минимальный — 7.3); кнопок запуска/остановки НЕТ
  (правило 4 — ▶ только владелец). Тесты: 5 юнит + 5 headless (реальный временный AiRoot,
  моков нет); мутации ×2 проверены (краснели → восстановлены → зелёный). MINOR
  независимого ревью (мёртвый `Tab::hint()`) закрыт в этом же задании.
- **Задача 6.3 «Результаты» и «Сравнить» (09.12.2026, веха B плана восстановления
  `D:\AI\docs\TODO_PATH.md`).** «Результаты»: галерея файлов результата задач из снимка
  очереди — только через песочницу фасада (`ReadFacade::allowed_output_file`), произвольные
  пути не допускаются; отсутствующий файл явно помечен, вне песочницы — пометка; пустая
  галерея — явное пустое состояние; превью отложены (честный плейсхолдер, нет
  image-зависимости — приёмка 6.5). «Сравнить»: карточки `app\reviews\<id>.json` через
  новый метод фасада `reviews()` (вид 1 «пары» / вид 2 «набор», формат — шапка
  `app/src/Reviews.cs`); отсутствие решения владельца — «ждёт решения владельца», не
  автоматический «лучший» (правило 6); битый файл — причина дословно; порядок
  детерминированный. Фасад только читает (решение пишет владелец). Экспорт `ReviewCard`
  через studio-api. Тесты: 4 юнит + 4 headless (реальный временный AiRoot, моков нет);
  мутация (decided всегда false) проверена (краснел → восстановлен → зелёный).
- **Задача 6.2 «Очередь» — снимок и операции владельца (09.12.2026, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Вкладка «Очередь» оболочки: снимок через
  `ReadFacade::queue_snapshot()` (позиции/статусы/темы/группы/рецепты — из модели; UI не
  читает и не пишет queue.json напрямую), сводка счётчиков, «ждёт ▶ владельца» (флаг
  running — только чтение, ▶ нажимает владелец), error-карточки дословно (Queue.cs:106),
  явное пустое состояние. Операции владельца — только безопасные: cancel (Queue.cs:295–306,
  waiting/paused) и bulk pause/unpause (QueueOps.cs, только не начатые); start/stop движка
  НЕТ (правило 4 — регресс-тест). Статусы pass-through: неизвестная строка queue.json
  видна как есть (честность). Экспорт `KnownQueueStatus`/`BulkOp` через studio-api (граница
  ui → core+theme+api). Тесты: 2 юнит + 5 headless (реальный временный AiRoot, моков нет);
  мутация Pause↔Unpause проверена (краснел → восстановлен → зелёный).
- **Задача 6.1b «Создать» — форма поверх `ReadFacade` (09.12.2026, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Вкладка «Создать» оболочки: выбор проекта/
  рецепта из модели фасада (`ProjectsView`/`recipes()`), тема, бриф, разрешённые параметры
  рецепта (`RecipeInfo::options`; фиксированный пул `create::OPTION_KEYS`, рендерятся только
  разрешённые). Submit собирает payload (паритет C# `JsonObject`, Program.cs:186) и зовёт
  `ReadFacade::enqueue` (BuildJob — единая точка входа): статус «QUEUED {id}» или ошибка
  дословно (`ApiError` transparent к BuildError; пустой бриф — «Напиши или вставь текст
  задачи.», Program.cs:309). start/pause/resume/stop в UI НЕТ (правило 4 — регресс-тест).
  Значения/лимиты — из модели/Settings (дефолт count подставляет BuildJob, UI не дублирует).
  Wiring приложения: `studio_api::read::open_app` — паритет `daemon::prepare` (ensure_dirs +
  `queue.load` при старте: каталог `app\queue` создаёт load, Queue.cs:78; без него первая
  запись очереди падала os error 3 — найдено headless-тестом); `default_settings_path` —
  единственный источник (локальная копия studio-cli снята). Тесты: 8 юнит + 7 headless
  (реальный временный AiRoot, моков нет); мутация ключа payload проверена (краснел →
  восстановлен → зелёный). 6.1 остаётся открытой: пиксельные шаблоны card/button/input +
  визуальная приёмка (6.5).
- **paths-gate и ремонт маршрута инструкций (09.12.2026, план восстановления
  `D:\AI\docs\TODO_PATH.md`, P0-A).** Новый гейт `harness/verify.ps1`: в активных
  инструкциях (промпты порта, `AGENTS.md`/`CLAUDE.md` порта и крейтов, у живого корня
  `D:\AI` — также `docs/agent/README.md` и `Дословно.txt`) не должно быть устаревших
  путей `D:\AI\RUST-STUDIO-*` и `D:\AI\Дословно.txt` (с 08.12.2026 промпты — в
  `docs/prompts/`, директивы — в `docs/agent/`); строки с пометкой «историческое» —
  архивные, не нарушение. Whitelist `VERIFY_GATES` (`studio-api/src/mcp.rs`)
  синхронизирован: 14 имён. В `docs/prompts/RUST-STUDIO-BOOTSTRAP.md` оба устаревших
  пути к мастер-промту заменены относительными (`docs/prompts/RUST-STUDIO-ПРОМПТ.md`).
  Репозиторий `D:\AI` (отдельная задача P0-A.3–A.5): `docs/agent/Дословно.txt` очищен
  до дословных директив владельца (ответ агента — в архиве `Дословно-архив.md`),
  канон скиллов в `AGENTS.md` — `studio-rs/.agents/skills/`, карта адаптеров
  `docs/agent/README.md` дополнена слоем `studio-rs`.
- **Задача 6.1a «запуск окна» — приёмка UI-старта (09.12.2026, план восстановления P0-B).**
  Бинарник `aistudio-rs-ui` (studio-ui) и субкоманда `aistudio-rs ui` (studio-cli) открывают
  ОДНО окно: код один — `studio_ui::run` (D-P6-5). Библиотека не паникует: `run` возвращает
  типизированный `RunError` (`WindowOpen`/`WindowNotOpened`), пользовательское сообщение
  делают бинарник/CLI (P0-B.2). Начальная геометрия 1280×800 — утверждённое исключение из
  правила «числа — только из config» (decisions.md 09.12.2026), закреплено тестом (P0-B.3).
  Тесты (P0-B.4): разбор `ui` в CLI, одна функция двух входов, сообщения ошибок, геометрия.
  Визуальный smoke — только владелец (P0-B.5). 6.1 «Создать» НЕ завершена: нет формы
  ReadFacade, брифа, выбора рецепта, постановки в очередь.
- **deny-gate и чистка зависимостей (09.12.2026, план восстановления `docs/TODO_PATH.md`,
  P1.1).** Выполнен отложенный `cargo-deny` (установлен 0.22.3): создан `deny.toml`
  (licences/advisories/bans/sources; политика — инж. стандарт 4). Обоснованные
  исключения: Unicode-3.0 (транзит gpui/image), notify CC0-1.0 и option-ext MPL-2.0
  (транзит UI-стека, без gpui-kit не убираются). Внутренние крейты: `publish = false`
  + license-поле «MIT OR Apache-2.0» как учётная гипотеза до решения владельца фазы 10
  (decisions.md 09.12.2026; исключения cargo-deny не чинят «unlicensed»). NIT-2 ревью:
  regex paths-gate дополнен forward-slash-вариантом. `serde_json` обновлён 1.0.154 →
  1.0.157 (закрыты RUSTSEC-2026-0649/0650/0659). Новый гейт `deny-gate` в
  `harness/verify.ps1` (SKIP запрещён: нет cargo-deny/deny.toml → FAIL) и шаги в
  `.github/workflows/ci.yml`. Whitelist `VERIFY_GATES` синхронизирован: 16 имён.
  Проверено: `cargo deny check` — advisories/bans/licenses/sources ok; мутация
  (снятие Apache-2.0 из allow) → FAIL, восстановлено.
- **status-gate (09.12.2026, план восстановления `docs/TODO_PATH.md`, P1.2).** Новый гейт
  `harness/verify.ps1`: рабочее дерево не замещает статус задачи — незакоммиченный код не
  может быть помечен `[x]` в `IMPLEMENTATION_PLAN.md`/`CHANGELOG.md`/`TODO.md`; допустим
  только WIP со ссылкой на hash/ветку. Условие — пара: незакоммиченные изменения кода
  И добавка «- [x]» в незакоммиченном диффе статусных доков. Whitelist `VERIFY_GATES`
  (`studio-api/src/mcp.rs`) синхронизирован: 15 имён; строка scoped `AGENTS.md` studio-api
  и таблица гейтов `harness-internals.md` — в том же коммите.
- **Фаза 6, задача 6.0 — GPUI-шов и оболочка (08.12.2026).** `gpui-kit` впервые подключён на
  уровне workspace (`[workspace.dependencies]`, версия закреплена точно `=0.11.0`); `studio-ui`
  получает `gpui-kit` + `studio-theme`/`studio-core`/`studio-api` и превращается из пустого крейта
  в оболочку: `Tab` — шесть вкладок («Создать», «Очередь», «Результаты», «Сравнить», «Настройки»,
  «Что работает») с замкнутым порядком `next`/`prev` (= Tab-порядок), `Shell` — шапка с проектом,
  переключатель темы, пустое состояние вкладки и строка статуса с AccessKit-ролью Status. ВСЕ
  цвета — из `studio_theme::Palette` через `gpui_color`, отступы и кегли — из `tokens` (hex-гейт
  зелёный). Тесты: 4 юнит + headless `tests/ui.rs` (рендер кадра → клик по вкладке → клик по теме →
  чтение статуса), гейт `ui-headless` в `verify.ps1` теперь проверяет живой UI, а не пустой крейт.
  Почему не gpui-kit 0.13: с gpui-pre 0.3.15 upstream зовёт ещё нестабильный `str::trim_prefix`
  (rust-lang #142312) — на stable 1.98 сборка падает; 0.11.0 пинит gpui-pre =0.3.14 (D-P6-1).
  Окно-бинарник и субкоманда `ui` пока не подключены — задача 6.1+ (TODO).
- **Сводка фазы 7 для приёмки (08.12.2026).** `IMPLEMENTATION_PLAN.md` — раздел «Итог фазы 7»:
  таблица 7.1–7.10 (что сдано, коммит, факт), таблица DoD C.7 «7 API» с доказательствами (e2e
  HTTP/MCP/ACP, Origin 403, песочница на уровне MCP, одна очередь на три входа), полный список
  отложенного в 8 группах и бюджет. `REPORT.md` — раздел 23 с теми же данными, но в формате
  отчёта (§23.5 — UNKNOWN/ASSUMPTIONS). `TODO.md` — явная запись 7.2 deferred (дубль `Host`,
  ведущие нули `Content-Length`). Код не менялся.
- **Контракт клиента студии — скилл `studio-access` (08.12.2026, задача 7.10).** Новый скилл
  `.agents/skills/studio-access/SKILL.md` (frontmatter agentskills.io) — одно описание того,
  как ЛЮБОЙ клиент подключается к студии: четыре входа (MCP `mcp`, ACP `acp`, HTTP
  `127.0.0.1:<DaemonPort>`, CLI `make`), запись `.mcp.json`, таблицы инструментов MCP, методов
  ACP, эндпоинтов HTTP и GET/POST, путь `repo_snapshot` → задача → `queue_status` → файл в
  `D:\AI\output\<Kind>\<тема>\`, границы (песочница, движки только через очередь, ▶ владельца)
  и охрана вызовов (watchdog/политика/аудит — что делать после `isError`/`refusal`/429).
  Раздел «Скиллы: один канон» и чек-лист нового клиента (свой `AGENTS.md` ≤ 10 строк без копий
  правил). Зеркало `.claude/skills/studio-access` — junction, создан `harness/skills-link.ps1`
  (в git не версионируется). Доки: `docs/ARCHITECTURE.md` — новый раздел «Мосты клиентов»
  (таблица входов, поток клиента, охрана); `docs/README.md` — раздел «Как подключить клиента»;
  `AGENTS.md` — имя скилла в списке «Куда смотреть». Код не менялся: поведение студии уже описано
  предыдущими задачами 7.2–7.9, скилл его фиксирует для внешних нейронок.
- **Охрана вызовов: watchdog, разрешения, аудит (08.12.2026, задача 7.9).** Новый модуль
  `studio-api::guard` — один слой на три входа (MCP, ACP, HTTP). Watchdog: один и тот же
  вызов (имя + хеш аргументов) `WatchdogRepeatLimit` раз за скользящее окно
  `WatchdogWindowSec` → вызов останавливается с объяснением (MCP — `isError`, ACP — `refusal`,
  HTTP — 429) и пишется в `logs/incidents.jsonl` (файл для владельца); легитимные повторы с
  другими аргументами и повторы после окна не режутся. Политика `ToolPolicy`: `ask` (по
  умолчанию) — ACP спрашивает клиента `session/request_permission` (`allow_once`/
  `allow_always`/`reject_*`, ожидание `AcpPermissionTimeoutSec`, нет ответа — отказ),
  `allow_always` запоминается на сессию; `never` — без вопросов; `deny` — опасные действия
  (`generate`/`prompt`/`run`/`verify`) запрещаются сразу. Каждое решение и исход — строка в
  `logs/audit.jsonl` (когда, канал, кто, действие, хеш и начало аргументов, исход). Четыре новых
  ключа `Settings` (D-P7-8), неизвестная политика читается как `ask` (fail-safe).
- **MCP-инструменты харнеса (08.12.2026, задача 7.8).** В `studio-api::mcp` — два инструмента:
  `repo_snapshot` (запуск `harness/hydrate.ps1` без аргументов → текст `harness/repo_snapshot.md`)
  и `verify` (`harness/verify.ps1`, аргумент `gates` — ТОЛЬКО имена из whitelist `VERIFY_GATES`,
  13 гейтов; без `gates` — весь прогон). Свободного shell нет: произвольная строка клиента до
  командной строки не доходит. Таймаут — новый ключ `HarnessTimeoutSec` (600 с, D-P7-8); по
  истечении дерево процессов снимается (`taskkill /T /F`), сирот нет. Вывод — в
  `logs/mcp-<имя>.log` (файлы, а не pipe: большой вывод cargo не блокирует мост); ответ — хвост
  лога, полный — `logs/verify.log`. Харнеса нет (портативный exe) — isError с причиной.
- **Лок `verify` и режим `-Only` в харнесе (08.12.2026, задача 7.8).** `harness/verify.ps1`
  получает `-Only <имена>` (выбранные гейты; остальные — явный SKIP, неизвестное имя — FAIL) и
  берёт лок `logs/verify.lock` с PID: второй прогон отвечает «verify уже идёт» и кодом 3 (MOB
  моста отдаёт isError), протухший лок мёртвого процесса снимается. Лок общий для MCP, ручного
  запуска и pre-commit. Скрипты харнеса теперь ставят UTF-8 для stdout: без консоли PowerShell
  писал OEM-кодировкой, и хвост лога читался мусором.
- **e2e-гейт фазы 7 (08.12.2026, задача 7.7).** `harness/e2e-phase7.ps1` — новый гейт
  `verify.ps1`: HTTP, MCP и ACP в ОДНОМ прогоне на живом демоне (DoD C.7 «7 API»). 18 проверок:
  `/api/health`, `/api/queue`, POST `/api/run` без Origin → 403 (D-P7-2) и с Origin → 200 + id;
  MCP `initialize`/`tools/list`, `generate` с `text_file` вне песочницы → `isError`, рабочий
  `generate` → задача с id; ACP `initialize` (`protocolVersion "1"`), `session/new`,
  `session/prompt` → `end_turn`; одна очередь на три входа — ровно 3 задачи, все `waiting`
  (правило 4: ничего не запущено); демон жив после трёх входов; после остановки 0 сирот.
  Изоляция: временный `AiRoot`, свободный `DaemonPort` из своего `settings.json`, копия exe —
  очередь и порт 8191 владельца не трогаются. В `verify.ps1` — после routes-gate; нет exe →
  FAIL (не SKIP). Проверено мутациями 08.12.2026: `text_file` не пробрасывается → 2 FAIL;
  ACP отвечает `max_tokens` → FAIL. Детали — `docs/ai-architecture/harness-internals.md` §2.1.
- **ACP-адаптер (08.12.2026, задача 7.6 фазы 7).** `studio-api::acp` + команда `aistudio-rs acp`
  (stdio, построчный JSON-RPC 2.0, протокол ACP v1 — stable): studio-rs = АГЕНТ, Orca/Zed/Cursor
  = КЛИЕНТ. `initialize` → `protocolVersion "1"`, `agentCapabilities` (`loadSession: false`,
  без image/audio/embeddedContext, без http/sse), `authMethods: []`; до `initialize` прочие
  запросы → `-32600`. `session/new` → `{sessionId}`: `cwd` обязателен, абсолютный и внутри
  `AiRoot` (паритет песочницы MCP); непустой `mcpServers` → `-32602` (запуск чужого процесса из
  запроса клиента = поверхность атаки); `_meta.recipe` — рецепт сессии (по умолчанию `photo`).
  `session/prompt` — ВАРИАНТ 1: задача встаёт в очередь (`POST /api/run`, `enqueue=true`, ▶ у
  владельца), ответ `end_turn` сразу; отказ `BuildJob` → stopReason `refusal` с текстом,
  отмена → `cancelled` (не ошибка RPC). Ход показывает `session/update`
  (`agent_message_chunk`, `tool_call`). `session/cancel` — уведомление: снимает последнюю задачу
  сессии на демоне. Блоки prompt: `text` и `resource_link` (путь в песочнице; первая картинка →
  `image`). Ошибки: `-32700/-32600/-32601/-32602/-32603`. Приёмка 08.12.2026: 8 тестов на
  живом HTTP-сервере (studio-api 87/87), мутации ×2 краснели и откачены, живой smoke бинаря,
  `verify.ps1` GREEN. Отложено: длинный ход (вариант 2), `session/request_permission` (7.9),
  ACP v2 (Preview).
- **HTTP-эндпоинты демона (08.12.2026, задача 7.3 фазы 7).** `studio-api::endpoints::router` —
  10 GET (`/api/state?w=1`, `/api/recipes`, `/api/settings`, `/api/queue`, `/api/queue/state`,
  `/api/projects`, `/api/version`, `/api/health`, `/api/file?path=`, `/api/thumb?path=`) и 4 POST
  (`/api/run`, `/api/queue/cancel`, `/api/bye`, `/api/queue/bulk`) поверх `ReadFacade` и
  HTTP-ядра 7.2. Данные только через фасад: очередь — `JobQueue`, генерация — `BuildJob`;
  `/api/run` → 200 `{error,id,group}` / 409 при отказе песочницы. `/api/file` и `/api/thumb`
  отдают файлы ТОЛЬКО из песочницы output/runs (runs — лишь у `/api/file`, как в C#);
  `thumb` — ASSUMPTION: байты исходника + `multipart`-free `max-age=86400` (генерация миниатюр
  отложена, image-зависимостей нет). Owner-action эндпоинты (`/api/queue/start` и пр.) не
  регистрируются (правило 4) → 405/404 автоматически. `Response::bytes` — тело с собственными
  `Content-Type`/`Cache-Control`. Приёмка 08.12.2026: 13 тестов эндпоинтов (studio-api 71/71),
  мутации ×2 краснели и откачены, `verify.ps1` GREEN, `routes-gate` PASS 14.
- **routes-gate (08.12.2026, запрос владельца).** Новый гейт `harness/verify.ps1` сверяет таблицу
  маршрутов `Router` (studio-api, задача 7.3) со списком эндпоинтов в `IMPLEMENTATION_PLAN.md`
  (маркеры `routes-gate:begin/end`, строки `GET`/`POST`/`FORBID`): маршрут без строки в плане,
  строка без маршрута и зарегистрированный запрещённый правилом 4 путь (`/api/queue/start` и
  подобные) → FAIL; нет `endpoints.rs` (клон до 7.3) → явный SKIP. Проверено мутациями 08.12.2026:
  удаление `/api/thumb` из плана, лишний `GET /api/selftest-fake`, `/api/recipes` в `FORBID` → FAIL
  с точной причиной; восстановление → PASS (14 маршрутов = 10 GET + 4 POST). Детали —
  `docs/ai-architecture/harness-internals.md` §2.1, строка routes-gate в таблице гейтов.

### Изменено
- **`url_encode` вынесен в `studio-api::http` (08.12.2026, задача 7.6).** Кодирование
  query-параметра было локальной копией в `mcp.rs`; второй мост (ACP) кодирует id задачи так
  же — функция живёт в `http/client.rs` (`http::url_encode`) и закреплена тестом. Поведение MCP
  не изменилось.
- **HTTP-клиент демона переехал в `studio-api::http` (08.12.2026, задача 7.5).** Тот же
  `TcpStream`-клиент нужен MCP-мосту, поэтому реализация живёт рядом с сервером
  (`http/client.rs`), а `studio-cli/src/client.rs` стал тонким re-export'ом + автозапуск
  демона из `current_exe`. Поведение `make` не изменилось (16/16 тестов).
- **Демон и CLI `make` через HTTP (08.12.2026, задача 7.4 фазы 7).** `--no-window` больше не
  отдаёт HTTP-200 заглушку: это настоящий API (ядро 7.2 + эндпоинты 7.3) поверх живого
  `ReadFacade`, порт — `Settings::DaemonPort` (константа `DAEMON_PORT` убрана), PID-лок
  `harness\service.pid` (контракт `START.bat`/`STOP.bat`; штатный выход убирает файл, `taskkill` —
  нет), accept-цикл переживает ошибку приёма и продолжает слушать. `make` ставит задачу
  `POST /api/run` (паритет Program.cs:1414–1416): `BuildJob` и очередь — на сервере, CLI
  `queue.json` не пишет (снята interim-гонка known-bugs «Load+Add»); демон не поднят — CLI
  поднимает `--no-window` и ждёт `/api/health` (30×500 мс, Mcp.cs:321–328). `--wait` —
  follow-цикл `/api/queue` 2 с с сообщениями «WAITING …», «PAUSED …», «FILE …»,
  «ERROR задачу убрали из очереди», «ERROR окно AI Studio закрылось» (parity-map:60). Клиент
  шлёт `Origin` (D-P7-2). Отложено: Ctrl+C → 130 (в std нет обработчика сигналов),
  `ps` (нужен `/api/services` — studio-proc), Seed projects.json на диск. Проверено: 16 тестов
  studio-cli, мутации ×2, живой smoke (health 200, POST без Origin 403, PID-файл снят, порт
  освобождён), `verify.ps1` GREEN.
- **Слой агента (08.12.2026, запрос владельца).** Мастер-промт `RUST-STUDIO-ПРОМПТ.md` и срез
  `RUST-STUDIO-BOOTSTRAP.md` перенесены из корня `D:\AI` в `docs/prompts/` — size-гейт
  `harness/verify.ps1` больше не уходит в SKIP (файлы снова в workspace). `REVIEW-phase-2.md` →
  `docs/reviews/`. Дубль скиллов `.claude/skills/gpui-kit` и `gpui-kit-design-guides` (побайтные
  копии `.agents/skills/`) заменён junction-ссылками: одна физическая копия, `.claude/skills/`
  в `.gitignore`. Ссылки на промпт обновлены в `AGENTS.md`, `CLAUDE.md`, `README.md`, `PROMPTS.md`,
  `docs/ai-architecture/harness-internals.md`. Канон правил родительской папки — `D:\AI\AGENTS.md`
  (`CLAUDE.md` там теперь только адаптер), карта слоя — `D:\AI\docs\agent\README.md`.
  Ссылки не версионируются: на чистом клоне их создаёт новый `harness/skills-link.ps1`
  (идемпотентен; `-Force` заменяет каталоги старого клона только при побайтном совпадении с
  каноном — отличающаяся копия не удаляется), а новый **skills-gate** в `verify.ps1` краснеет,
  если скилл не виден через `.claude/skills`, если там настоящий каталог вместо ссылки или если
  ссылка ведёт вне этого репозитория; хеши не сверяются — у ссылки содержимое всегда равно цели. Проверено мутацией: удалены все 8 ссылок → `FAIL skills-gate (8)`,
  exit 1, streak 1; восстановление скриптом → PASS 8/8, streak 0; случай «старый клон» — без
  `-Force` exit 1, с `-Force` LINK и совпадение SHA256. Побочная находка: 6 из 8 скиллов вообще
  не были видны Claude Code (ссылки были только у gpui-kit). hygiene-gate корня теперь применим
  только к живому корню (рядом `AGENTS.md` + `app\`): прогон verify в клоне падал на чужих .md
  временной папки — в клоне теперь явный SKIP с причиной, в `D:\AI\studio-rs` по-прежнему PASS.

### Добавлено
- **MCP-сервер (08.12.2026, задача 7.5 фазы 7).** Команда `aistudio-rs mcp` — stdio JSONL
  JSON-RPC 2.0 (`studio-api::mcp`): `initialize`, `ping`, `tools/list`, `tools/call`;
  уведомления (`notifications/*`) ответа не ждут, неизвестный метод — `-32601`. Три инструмента
  D-P7-5: `generate` (payload → `POST /api/run`, только в очередь — ▶ владелец), `queue_status`
  (снимок `/api/queue`, фильтр по id), `cancel` (`POST /api/queue/cancel?id=`). Мост — тонкий
  адаптер к ЖИВОМУ демону по HTTP (D-P7-4), `Origin` обязателен (D-P7-2); демон не поднят —
  `--no-window` и опрос `/api/health` (Mcp.cs:321–328). Безопасность: аргументы `generate`
  проходят whitelist (чужие ключи в `POST /api/run` не попадают), `prompt_file` в MCP НЕТ
  (parity-map:48), `text_file`/`extra_file` песочничит `BuildJob`. Расхождения с C#: битый JSON
  → `-32700` (C# пропускал молча), `queue_status` без процента/Этапа/остатка — их даёт
  движковый воркер (G8). Проверено: 6 новых тестов studio-api (78/78), мутации ×2, живой smoke
  бинаря на stdio (id задачи в queue.json, демон остановлен).
- Фаза 0 (харнес): репозиторий `studio-rs` — git init, `.gitignore`, scoped-правила по
  8 крейтам; `AGENTS.md` (≤80 строк) + `CLAUDE.md` (@AGENTS.md + маршрутизация);
  6 скиллов `.agents/skills` (pixel-style, pixel-motion + references, rust-testing,
  windows-proc, engine-adapters, parity-map); 10 агентов `.claude/agents` (team-lead,
  integrator, code-reviewer, rust-reviewer, bug-hunter, ui-qa, test-writer, docs-keeper,
  perf-auditor, quality-critic); хуки: pre-commit (fmt+clippy+build, `.githooks`) и
  Stop-хук (`.claude/hooks/build-check.ps1` → verify.ps1).
- Харнес-скрипты: `harness/verify.ps1` (гейты + hex-gate + size-gate + счётчик красных
  прогонов), `harness/hydrate.ps1` (детерминированный repo_snapshot), `harness/pre-commit.ps1`;
  `START.bat` / `STOP.bat` (Win11-контракт, демон 127.0.0.1:8191, PID-файл, 0 сирот).
- Скелет cargo workspace: 8 крейтов (studio-core/queue/media/proc/api/theme/ui/cli),
  бинарь `aistudio-rs` (команды make/ps/mcp/ui — заготовки фаз 2–8; selftest — честная
  заглушка фазы 0, печатает ВСЁ OK и два выполненных факта), clippy pedantic через
  workspace lints, profile.release под размер портативного exe.
- Доки: `docs/` (README-индекс, decisions, known-bugs, parity-map-скелет, STYLE,
  ARCHITECTURE), `README.md`, `CHANGELOG.md`, `TODO.md`, `IMPLEMENTATION_PLAN.md`,
  `WORKLOG.md`, `PROMPTS.md`, `ralph_history.txt`, `REPORT.md`.
- Официальные скиллы gpui-kit (вендор longbridge): `gpui-kit` (SKILL.md + 22 reference-файла:
  coding-guides, conventions, каталог компонентов, headless-тесты `#[gpui_kit::test]`) и
  `gpui-kit-design-guides` — в `.agents/skills/` (+ копия в `.claude/skills/`), `skills-lock.json`;
  установка локальная (scope project), `DISABLE_TELEMETRY=1`; бан-паттерны (curl|sh,
  Invoke-Expression, TLS-bypass, .env) — чисто; SKILL.md прочитаны целиком (правило отбора PDF).
- `.gitattributes`: нормализация переводов строк (репозиторий — LF; `.bat` — CRLF для cmd.exe;
  sh-хуки и код — LF). Защита от CRLF в `.githooks/pre-commit` и от багов cmd.exe с UTF-8.

- Фаза 1 (реверс-инжиниринг, DoD C.7 «1 Реверс»): `docs/parity-map.md` — полный инвентарь всех
  27 C#-файлов `D:\AI\app\src` + `web/index.html` + 7 источников данных (recipes/workflows/prompts/
  voices/queue/reviews/settings) → Rust-крейты; 10 пунктов `<parity>` (формат C.6); подтверждённые
  якоря (песочница Recipes.cs:244–268, LicenseOk — 7 условий, атомарный Queue.Save, коды возврата,
  MCP — 13 инструментов, имена вкладок); 15 уточнений-расхождений (порт 8190, нет команды `ui`,
  у MCP нет prompt_file, ▶-reload только film, демон самозакрывается); раздел «Расхождения»
  (порог VRAM 14,4 в C# отсутствует, z-image cfg=1 vs 1,7, TTS без emotion-сплита, Procs без
  Job Objects, thumb-cache захардкожен, taste-profile.json не существует).
  `docs/selftest-checklist.md` — 125 проверок из SelfTest.cs (55 КБ) с привязкой к
  studio-core/media/cli (якорь SelfTest.cs:497 сверен).

- Фаза 2 (каркас, задача 2.1): daemon-режим `--no-window` в бинаре `aistudio-rs`
  (studio-cli): распознавание флага в любой позиции аргументов; TCP-листенер
  127.0.0.1:8191 (Listen); один инстанс — занятый порт -> сообщение «что случилось
  + что сделать» (STOP.bat / taskkill / TIME_WAIT) + exit 1; персистентный
  accept-цикл (std::net, жив до STOP — решение фазы 0, НЕ самозакрытие C# 120/150 с);
  чистое завершение (только потоки — 0 сирот); минимальный HTTP 200 + Content-Length
  + Connection: close (заглушка; разбор запросов и полный API — фаза 7). 9 тестов
  (реальные TCP-сокеты, ephemeral-порты, 8191 не трогают): диспетч фазы 0 не сломан,
  позиции флага, занятый порт, HTTP-200 end-to-end, ранний разрыв клиента, битые
  запросы (мусор / обрезанная request-line / все 256 байт), read-timeout молчащего
  клиента, 4 конкурентных соединения. Ревью: code-reviewer «ок», rust-reviewer
  «правки (1)» (CHANGELOG — эта запись); усиление по правилу улучшения (+3 краевых
  теста, Ctrl+C задокументирован). Расхождения с C#: демон персистентный (C#
  самозакрывается), порт 8191 (C# 8190 — целевой порт Rust-рантайма, cutover позже).

- verify.ps1: hygiene-гейт — детерминированный контроль корня `D:\AI`: любой `.md` вне
  явного канона (README, РУКОВОДСТВО, CLAUDE, CHANGELOG, TODO, RUST-STUDIO-ПРОМПТ,
  RUST-STUDIO-BOOTSTRAP, ИНВЕНТАРЬ — 8 файлов) или дубль контента (SHA256) → FAIL.
  Запрет неиндексированных временных отчётов в корне студии (директива владельца
  06.12.2026). Проверено в обе стороны: негативный тест (пара временных .md) → 3 флага,
  RED exit 1; после удаления → GREEN, счётчик пропусков корректен.

- REVIEW-phase-2.md — черновик независимого ревью фазы 2 (вердикты code-reviewer и
  rust-reviewer, усиление); закоммичен по blanket-согласию владельца 06.12.2026
  («да везде») — рекомендация тимлида: сохранить audit trail в истории.

- `docs/ai-architecture/harness-internals.md` — справочник архитектуры харнеса (задача 3
  директивы 06.12; НЕ автозагружается): инвентарь гейтов `verify.ps1` (11 гейтов, SKIP≠PASS,
  коды 0/1/2), `hydrate.ps1`, pre-commit/Stop-хуки, START/STOP (PID-файл, 0 сирот),
  selftest-заглушка, логи; таблица отброшенных ИИ-техник (16 строк: техника | причина |
  дата | источник), включая ~~правило улучшения~~ (заменено на Surplus Hardening Gate)
  и отказы родительской студии (Hi3DGen spconv sm_120, Construct-аддон GPL-3.0).
  Discoverability — ровно 2 указателя (`AGENTS.md` «Куда смотреть» + `docs/README.md`).
  Изолированное ревью code-reviewer: 8 правок-указателей применено до коммита; строки
  Hi3DGen/Construct сверены дословно с D:\AI\CHANGELOG.md:23 и LICENSES.md:58-59.

- Фаза 3 (задача 3.1, studio-core): доменные модели и рецепты — `Recipe` (дефолты дословно
  Recipes.cs:12–72, camelCase), `Kind` (Images|Videos|Audio|3d|Text) / `Engine`
  (comfy|tts|film|mesh|none — parity-map:63), `license_ok` — 7 условий дословно
  Recipes.cs:254–261 (parity-critical, не сужено/не ослаблено: «свой» — StartsWith, НЕ
  Contains; `\bmit\b` — regex-крейт; пусто → false), производный `Component::commercial()`
  (Recipes.cs:300; флага «commercial» в `recipes.json` нет — решение 05.12 C7: вычисляется,
  не парсится), `Component`/`MeshLevel`/`PluginRequires`, валидация манифеста плагина
  (`validate_plugin_manifest` — 4 отказа дословно как C# `Plugins.Broken` + разбор; порядок
  проверок — как в C#), `workflow_patch` (set_prompt/set_everywhere/set_by_title/
  try_set_by_title/coerce/set_image/class_types — те же правила, что tools\run_workflow.py,
  Recipes.cs:427–497; массивы-связи не трогаются; первый LoadImage — в порядке файла),
  загрузка `recipes.json` (`load_recipes` — JSON с `//` комментариями через json5 +
  trailing commas, как C# Settings.Json; whole-file parse → при успехе список без проверки
  key (дословно C#), при ошибке — поштучно: «Один битый рецепт не должен ронять старт
  студии»). Тесты: 54 (50 unit + 4 integration): таблица истинности LicenseOk (все 7
  условий, каждое может уронить — мутационная проверка: удалён cc0 / StartsWith→Contains /
  positive→negative — тесты покраснели и восстановлены), снимок реального `recipes.json`
  (11 рецептов, `tests/data/recipes.json` — копия `D:\AI\app\recipes.json` 06.12.2026,
  оригинал read-only не менялся), WorkflowPatch, плагины. Первые ВНЕШНИЕ зависимости
  workspace: json5, regex, serde, serde_json (preserve_order), indexmap, thiserror — долг
  cargo-deny триггернут (TODO.md), verify.ps1 не менялся. Зависимости 3.1 НЕ реализованы
  (отмечено): PromptPath-резолв промптов — 3.5; `Component::full_path`/`size_mb` и пути из
  настроек — 3.4; обход папки плагинов + `Plugins.Check` (object_info/VRAM) — 3.4 (в 3.2 — только чистая часть проверок).
  verify.ps1 GREEN (exit 0). Изолированное ревью 4da768ec: «готово»; закоммичено.

- Фаза 3 (задача 3.2, studio-core): песочница + `BuildJob`. `sandbox.rs` — чистая логика
  `InProject` (Program.cs:216–225; parity-map:14,30–32,62): корень песочницы (`AiRoot`,
  пример значения `D:\AI` — в коде приходит параметром) + корни проектов (`folder`/
  `outputRoot`); ссылка (симлинк/junction) разрешается в конечную цель через трейт `FsFacts`
  (факты диска — параметры, I/O в `src/` нет; тесты — временный каталог); `Under` дословно
  C# (префикс + разделитель, `TrimEnd` корня; регистр — ASCII-фолдинг (отклонение от C# OrdinalIgnoreCase — decisions.md); пустой корень — не
  песочница). `build_job.rs` — единая точка входа `BuildJob` (Program.cs:204–315;
  parity-map:62): рецепт → тема (`ValidTopic`/`NormTopic` дословно) → плагин-гейт
  (`Plugins.Check` чистая часть: файлы/ноды `object_info`/лицензии `license_ok` — проверки
  НЕ дублируются в CLI/HTTP/MCP) → песочница promptFile/textFile/extraFile (три дословных
  сообщения отказов, parity-map:30–32) → ветка film (имя урока, extraFile только при
  существовании файла, длина текста) → mesh → идея/короткий текст/`image_required`.
  Ошибки — `BuildError` (thiserror), тексты дословно C#. Чтение входных файлов — через
  трейт `FileTexts` (вызывающая сторона; 3.4). `JobQueue.Add` (3.3) не реализован: гейты —
  чистый gate ДО очереди; порядок «падает в BuildJob до JobQueue.Add» подтверждён тестом с
  двойником ствола очереди (sink — допустимо по ТЗ 3.2; проверка песочницы настоящая).
  `b["image"]` вне песочницы намеренно (Р30). Тесты: +37 (итого 91 в studio-core = 82 unit + 4 public_api + 5
  integration); из них новых +32 unit +5 integration sandbox_buildjob: DoD-тест (отказ ДО Add, очередь пуста), три дословных сообщения песочницы,
  резолв ссылки в конечную цель, гейты лицензий/плагинов до песочницы, дефолты/clamp'ы C#,
  резолв проекта (явный → topicMatch → активный), happy path через sink. Мутационная
  проверка ×3: отключён резолв ссылки — 2 теста покраснели; отключён гейт лицензий — 1
  тест покраснел; отключена песочница promptFile — 3 теста покраснели; все восстановлены.
  Изолированное ревью 5c3e75b3: вердикт «готово». До коммита устранены: M1 — `Under` на байтовом сравнении (срез строк паниковал на не-ASCII-пути — DoS-вектор в security-проверке); M2 — ветка extraFile дословно C#: файл есть → песочница+чтение, файла нет → `b["extra"]` (Program.cs:266–271); MINOR — `ValidTopic` отклоняет control-символы (`is_control`; шире C# на 0x7F–0x9F — fail-closed). Каждый фикс мутирован — тест краснел.
  verify.ps1 GREEN (exit 0); 91/91 тестов; закоммичено.

- Фаза 3 (задача 3.3, studio-queue): очередь — атомарный queue.json с восстановлением из .bak.
  `JobQueue` (queue.rs): load — foreach [path, path+".bak"], первый существующий, битый → следующий
  (Queue.cs:80–84); оба битые/отсутствуют → Ok(пусто) + нормализованный save() (Queue.cs:112);
  вставка без дублей по id (109); running→waiting при загрузке (104) и шаги (105); error-card —
  job null + waiting/paused → Status="error" при Load, НЕ на клике ▶ (106; parity-map:38,50);
  restore-колбэк (payload → Result<BuiltJob, String>) — причина ошибки в карточку (73/89/106).
  save — замок на весь I/O; write(.tmp) → rename(file→.bak) → rename(.tmp→file) (отклонение от
  File.Replace — в std аналога нет, decisions.md); при ошибке .tmp удаляется (Queue.cs:142).
  id — 8 hex, создаёт очередь (Queue.cs:30; parity-map:56): splitmix64(nanos^counter), atomic-
  счётчик — 0 дублей в плотном цикле 50K. Auto НЕ сериализуется (parity-map:57) — после
  перезапуска все ждут ▶; next_runnable — Auto-first + Runnable (Queue.cs:157/162 дословно):
  без ▶ и без auto → None (SelfTest.cs:491). QueueOps bulk (QueueOps.cs): голос/пауза/снять
  паузу у не начатых, лимит — параметр (500 — QueueOps.cs:19), Distinct, дословные причины
  («идёт сейчас — править нельзя» / «уже не в очереди (...)» / «уже на паузе» / «не на паузе»),
  save только если changed. mark_running — started ??= + сброс finished/error.
  Тесты: +35 (workspace 157 = 9 bin + 104 core + 4 public_api + 5 sandbox + 35 queue): .bak при
  отсутствующем основном, error-card только при Load, Auto не сериализуется, причины bulk
  дословно, next_runnable все 4 ветки, id 0 дублей, StepState file=null + sec round, restore-канал
  ошибки. Мутации (×7 по раундам): пропуск .bak → RED; инверсия Runnable → RED; отключение
  id-счётчика → RED; снятие округления sec → RED; отключение restore → RED; сериализация auto →
  RED; лимит bulk → RED; все восстановлены. Изолированное ревью a19aff13: раунд 1 «НЕ ГОТОВО»
  (1 BLOCKER + 2 MAJOR + 13 MINOR — .bak не поднимался при отсутствии основного; next_runnable
  инвертирован; доки по отклонениям) → все исправлены; раунд 2 «ГОТОВО» (7 из 8 NIT исправлены;
  Cargo.toml newline — автор заявил фикс фактически без него, исправлен в финальном раунде;
  step_state_round_trip — возвращено полное равенство). verify.ps1 GREEN (exit 0); закоммичено.

- Фаза 3 (задача 3.4, studio-core): настройки — settings.json (ВСЕ числа), производные
  пути, дефолты. `Settings` (settings.rs): 21 поле C# (PascalCase) + доп. числа (DaemonPort=8191 —
  studio-cli main.rs:35; QueueBulkLimit=500 — QueueOps.cs:19; VramMutexGb=14.4 — AGENTS.md:25;
  11 health_* порогов — Health.cs; parity-map:132/145); дефолты дословно Settings.cs:9–42;
  10 производных путей дословно Path.Combine (Settings.cs:44–55, включая историческое
  «python_embeded»). load() никогда не падает: нет файла → дефолты + создание файла; каталог
  на месте файла → дефолты (File.Exists-паритет); занят → BUSY_WARNING дословно
  (Settings.cs:101); битый → карантин `.corrupt-yyyyMMdd-HHmmss` (106) + два дословных
  предупреждения (109–111); «null» → дефолты (95); BOM снимается; stale-rewrite (перезапись
  только если текст != сериализация — 114–119). save(): tmp=`<file>.<pid>.tmp`, запись
  ЦЕЛИКОМ → rename(file→.bak) → rename(tmp→file) (отклонение от File.Replace — в std аналога
  нет, decisions.md); при ошибке tmp удаляется (Settings.cs:81). ensure_dirs (logs/runs) —
  вынесен из load (граница крейта «без I/O кроме settings»; CLI-стартап обязан вызывать —
  TODO). Календарь без зависимостей (алгоритм Хинنانта — сверен с оракулом .NET DateTime:
  високосные 2000/2100/1900, границы суток, отрицательные дни). `Component::full_path`
  (recipe.rs) — дословно Recipes.cs:303–304 (пусто→None, абсолютный→как есть, иначе
  comfy_root\models через resolve_recipe_path). `tests/data/settings.json` — снимок реального
  D:\AI\app\settings.json (06.12.2026, SHA256 сверен, без секретов; include_str!).
  Тесты: +22 (studio-core 113 = 104 lib + 4 public_api + 5 sandbox; workspace 157): дефолты
  по каждому полю, производные пути, числа только из конфига, устойчивость load (все ветки),
  атомарный save с .bak, full_path (4 ветки). Мутации ×5: дефолт 2→3, tts-venv→tts_env,
  отключён rename→.bak, карантин всегда None, фильтр пустой строки в full_path — все RED,
  восстановлены. На этапе разработки пойман реальный баг автора: stamp_utc с двоеточиями
  ломал rename на Windows (исправлен). Изолированное ревью 0c434c14: «ГОТОВО» (MINOR-1 —
  два rename вместо File.Replace → decisions.md + комментарий исправлен тимлидом; NIT:
  снимок CRLF — git нормализует; UTF-16 не поддержан — карантин, безопасно).
  verify.ps1 GREEN (exit 0); закоммичено.

- Фаза 3 (задача 3.5, studio-core): реестр проектов — корни песочницы, бренды, стили.
  `projects.rs` (1633 строк): `Project` (12 полей дословно Projects.cs:8–11/24–30),
  `ProjectRegistry {active, projects}`, `seed` (19–32; пути бренда из Settings — «никакого
  Istok в коде ядра», parity-map:153), `parse_registry`/`load_registry` (json5 + BOM; ветки
  C# Root(): битый/отсутствующий → Seed, тест 6 битых входов), `resolve` (дословно
  SelfTest.cs:438–440: явный id → тема → активный → первый → Seed general), `state`/`find`
  (ASCII-фолдинг), `add`/`update`/`activate`/`delete` + валидация (сообщения дословно
  Projects.cs:123–132; порядок folder→outputRoot→promptsDir→lessonVideoDir→brief→gen;
  delete-гейт «существование→«Общий»→inUse» + смена active 187–191), `prompt_path` (98–104
  дословно: rooted→как есть; promptsDir+файл→promptsDir\<FileName>; иначе AppDir\prompts\
  <FileName>; завершающий разделитель → ""), `roots` (OutputRoot + outputRoot, дедуп;
  folder НЕ входит — корни InProject в sandbox.rs 3.2). Граница I/O — образец 3.2: 0 I/O в
  src (текст параметром, FsFacts — факты диска); запись на диск — вызывающая сторона
  (RegistryLoad::Seed флаг). Связь с 3.1: Recipe.prompt остаётся голым именем; резолв через
  projects::prompt_path (вызывающая сторона, паттерн Program.cs:1269–1271); закладки 3.1
  заменены ссылками, тесты 3.1 не тронуты (git diff — ровно 2 док-хунка). Settings +
  `project_name_max_len` (дефолт 60 — Projects.cs:124, образцово 3.4). Тесты: +25
  (studio-core 138 = 127 lib + 6 public_api + 5 sandbox; workspace 182 = cli 9 + core 138 +
  queue 35): реестр (seed/parse/resolve/state/find/мутации; SelfTest.cs:438–441 дословно),
  корни, PromptPath (юнит + внешний), parse(снимок) == seed(default Settings) — дважды.
  Мутации ×3: ветка prompt_path, порядок resolve (тема раньше явного id), delete-гейт
  «Общий» — все RED, откатаны. Снимок projects.json (06.12.2026): без секретов (скан
  ревьюера); отличие от реального файла только EOL — git нормализует. Изолированное ревью
  904dc190: «ГОТОВО» (BLOCKER/MAJOR нет; MINOR-1 доки — этот коммит; MINOR-2 тест-ключи
  ProjectNameMaxLen — добавлены тимлидом; MINOR-3 ASCII-фолдинг find против Unicode-тем
  resolve — оговорка в decisions.md + follow-up TODO; NIT delete retain против Remove-first
  — known-bugs). verify.ps1 GREEN (exit 0; честно: первый прогон RED на fmt-гейте —
  cargo fmt, 1 красный из бюджета 2; UNVERIFIED-заявление — текущий GREEN подтверждён
  ревьюером). Закоммичено.

- Фаза 3 (задача 3.6, studio-core tests + чек-лист): зелёные тесты + срез чек-листа
  SelfTest.cs. `docs/selftest-checklist.md` — расширен НА МЕСТЕ (аудит фазы 1 сохранён,
  коммит 6bc3b3c): новая секция «Задача 3.6 — статусы покрытия (2026-12-06)»: все 125
  проверок SelfTest.cs (601 строка) со статусами — covered 20 / deferred 100 / n/a 5;
  per-check таблицы по областям (recipes 17, queue 21, sandbox 6, projects 6,
  licenses/settings 0 — закрыты Rust-тестами 3.1/3.4, прочие 75). Принцип среза:
  полный порт SelfTest — фаза 8. Найдены gap → закрыты 3 новыми тестами (test-only
  добавления, продуктовый diff 0): `build_job.rs::detail_level_selection_matches_csharp`
  (#39, Program.cs:231/SelfTest.cs:185 — 4 ветки: известный уровень как дан, default,
  неизвестный→default, без default→первый в порядке файла);
  `ops.rs::voice_applies_only_to_listed_ids` (#86, SelfTest.cs:421 — голос только
  целевым списком id); `queue.rs::restart_preserves_count_group_steps_and_voice`
  (#90+#106+#107+#109, SelfTest.cs:429/488/490/492 — после перезапуска 4 из 4, группа,
  шаги (done цел, sec=12 через EPSILON, running→waiting Queue.cs:105), голос в payload;
  restart_copy — реальное чтение/запись файла + load, SelfTest.cs:486–487).
  Мутации ×9 (3 продуктовых области: licenses to_lowercase, recipe faces 20000→2000,
  sandbox разделитель '\' + 6 верификаций gap-тестов) — все краснели на сломанном коде
  и откатаны точечно. Тесты: studio-core 139 (+1), studio-queue 37 (+2), cli 9,
  workspace 185 (+3) — все зелёные. verify.ps1 GREEN (exit 0; SKIP ×2 size-gate —
  SKIP ≠ PASS; red_streak 0). Изолированное ревью d30996e8 (~8 мин): «ГОТОВО» —
  независимый пересчёт 20/100/5=125 (покрытие #1–125 полное), 23 проверки сверены с
  C#-якорями, 36 covered-тестов grepped, гейты перезапущены; MINOR (checklist:74/77 —
  неверное имя теста pause_unstarted_only → pause_unpause_only_unstarted, ops.rs:139)
  исправлен тимлидом; README.md дополнен строкой индекса чек-листа. Закоммичено.

- Фаза 3 (задача 3.7, studio-cli): `make` — вертикальный срез order_of_work п.3 (CLI make
  dry-run). Parse аргументов → payload (24 ключа, порядок C# JsonObject) → BuildJob →
  JobQueue::add (путь Enqueue окна, parity-map:62); коды возврата 0/1/2 паритет
  (parity-map:59); справка дословно Program.cs:1325–1327, «QUEUED {id}» :1422, sandbox-
  отказ в BuildJob до Add (DoD). Interim до фазы 7: прямая запись queue.json (не HTTP
  api/run — daemon фазы 2 без API очереди), триггер возврата — фаза 7 (decisions.md);
  гонка Load+Add + degraded — known-bugs [Open]. 18 тестов studio-cli (real temp AiRoot,
  реальный queue.json, моков нет), мутации ×3; изолир. ревью 98abe27c «ГОТОВО» (свой E2E
  бинарника: QUEUED/usage/sandbox дословно); MINOR-1 (flake PID-temp → nanos-суффикс) +
  MINOR-3 (BOM recipes.json) исправлены тимлидом. Закоммичено.

- Фаза 5 (крейт studio-theme, стилевой файл — п.4 order_of_work / DoD C.7 «5 Стилевой файл»):
  `studio-theme` — zero-deps крейт: токены темы, пиксельные примитивы, showcase всех 17
  шаблонов. `theme/pixel.json` (73 строки, схема C.5 ПРОМПТ:557–590): палитры dark/light
  (12 hex дословно :562–563), статусы, accent, dither bayer4x4, spacing/border/shadow/type/
  focus/cursor/scrollbar/disabled/contrast. `src/tokens.rs` (830) — зеркало pixel.json с
  якорями файл:строка; `src/templates.rs` (548) — 17 шаблонов (TemplateKey::ALL, порядок
  :188: panel_bezel…queue_readout); `src/dither.rs` (155) — Bayer 4×4 стандартная (B2→B4),
  threshold/transition без сглаживания; `src/pixel.rs` (382) — Grid/Mask, outline_1px
  4-соседство, sprite_shade свет-сверху/тень-снизу, integer_scale/nearest (анти-слоп);
  `src/contrast.rs` (193) — WCAG 2.1 (пороги 4.5 text / 3.0 border-focus; минимум 3.28 =
  light accent/bg, спека :592 — пересчитано независимо ревьюером); `src/color.rs` (75) —
  строгий #rrggbb; `src/minijson.rs` (335, #[cfg(test)]) — зеркальная сверка pixel.json
  7 тестами. gpui/serde на уровне workspace НЕ подключены (нет [workspace.dependencies]) →
  крейт чистый Rust; showcase = headless-тесты (визуальный рендер невозможен без gpui;
  ResolvedBlock-формат = что ui-qa §7 будет сверять в фазе 6). Тесты: studio-theme 70
  (50 lib + 20 integration/showcase) — зелёные; clippy/fmt exit 0. Мутации ×4 (Bayer-ячейка,
  ключ шаблона, hex палитры, type scale) — все краснели, откачены. verify.ps1 — GREEN после
  закрытия WIP медиа (тимлид). Изолированное ревью 27870c5a (~31 мин): «ГОТОВО» — независимый
  пересчёт 20 контрастных пар, 17 ключей в порядке спеки, Bayer вручную, 9 значений токенов
  построчно, мутации правдоподобны, сканы чисты. ASSUMPTIONS (skeleton=Pending, автоскрытие
  тоста, mapping кнопки, 4-соседство) — подтвердить в фазе 6/владельцу (NIT-2). Закоммичено.

- Фаза 4 (крейт studio-media, п.5 order_of_work / DoD C.7 «4 Движки» — медиа-часть): адаптеры движков
  + VRAM-мьютекс. `ComfyClient` (comfy.rs, 998) — POST /prompt дословно (порядок ключей C#
  JsonObject), WS-прогресс (RFC 6455, рукописные SHA-1/base64), один retry при retryable, outputs
  (temp-пропуск/subfolder/distinct), фоновый VRAM-сэмплер /system_stats, put_input,
  interrupt/delete_from_queue/free без cancel-токена (очистка VRAM обязана уйти в провод после
  отмены владельца); `MediaConfig` (config.rs, 109) — все хардкоды C# дословно с якорями
  (таймауты/ретраи/num_ctx 8192/keep_alive); рукописный HTTP/1.1 (http.rs, 524) поверх TcpStream
  (таймауты+отмена через select!, без reqwest/hyper); WS-клиент (ws.rs, 370) — рукопожатие с
  проверкой Sec-WebSocket-Accept, фреймы/фрагментация/ping/pong/close; `LlmClient` (llm.rs, 343) —
  Ollama /api/chat NDJSON, keep_alive 0(число)/«2m»(строка) дословно (Llm.cs:33,46), images
  base64, loaded (/api/ps, round-to-even), unload без ct (Llm.cs:91–94); TTS (tts.rs, 323) —
  сборка команд tts_say.py/tts_prep.py дословно, разбор PROGRESS/PREP/wav, rename pNN, prep.json
  (скрипты не запускаются — правило 2); `VramMutex` (vram.rs, 119) — tokio Semaphore(1) в Arc
  (acquire_owned, tokio ≥1.53), порог из Settings::vram_mutex_gb (14.4 ГБ — конфиг; требование
  parity-map:132, в C# нет), VramGuard drop≈Release (Program.cs:724), VramBusy дословно
  (Program.cs:721), parse_vram_csv МиБ→ГБ /1000; `plan.rs` (77) — шов BuildJob: VramAction/
  FREE_ALL/JUDGE/vram_actions как данные (воркер исполняет под мьютексом) + документ пробела
  studio-core (EngineSink + RunItem). Тесты: studio-media 47 (lib 3 + comfy_client 14 + llm 11 +
  smoke 2 + tts 12 + vram 5) — харнесс свой (tests/common, моков нет); мутации ×5 краснели/
  откачены. Изолир. ревью 0b9328e1: «НЕ ГОТОВО» → MAJOR-1 исправлен (llm.unload с отменённым
  токеном не доходил до провода — llm.rs:281–292 + регресс-тест tests/llm.rs:373–398) → 47/47,
  гейты 0; ре-верификация 08.12 — «ГОТОВО». MINOR-1/2 приняты с пометкой (decisions/known-bugs).
  Живое железо — SKIP «отложено до cutover» (ПРОМПТ:620). Урок: цикличность accept-key харнеса —
  щит только RFC-векторы (поймали опечатку SHA-1 h2; known-bugs [Open]). Закоммичено.

- Фаза 4 (DoD C.7 «4 Движки», proc-часть, п.5 order_of_work): крейт `studio-proc` — управление
  процессами Windows: Job Object (`KILL_ON_JOB_CLOSE` всегда + лимиты из конфига), менеджер
  процессов (`CreateProcessW` CREATE_SUSPENDED → привязка к Job → `ResumeThread` — 0 сирот,
  гонка с внуками исключена), PID-файлы с защитой от протухшего PID (сверка имени образа,
  kill чужих запрещён), watchdog (зависание/зацикливание → останов дерева + отчёт JSON Lines),
  детект портов 8188/11434/8190 (`Get-NetTCPConnection -State Listen`, не netstat), инвентаризация
  (`Get-CimInstance Win32_Process` + RAM `K32GetProcessMemoryInfo` + VRAM `nvidia-smi`),
  классификация 11 ролей (паритет Procs.cs:53–71); все числа из settings.json; 66 тестов
  (реальные дети cmd/ping + .bat с внуком, temp-каталоги, моков нет); движки не запускались.

- Задача 6.0b (slice фазы 7.1, пререквизит фазы 6): модуль `studio-api::read` — in-process
  read-фасад (типизированные снимки очереди/рецептов/настроек/проектов под виджеты UI-вкладок
  «Очередь»/«Создать»/«Настройки»; граница ui → core+theme+api — UI не зависит от studio-queue
  напрямую); постановка `enqueue` только через `studio_core::build_job` (единая точка входа,
  дословный паритет C# Enqueue Program.cs:186–197); `restore` — builder для `queue.load`
  владельца; у фасада НЕТ методов start/pause/resume/stop (правило 4 — ▶ только владелец);
  снапшот-типы `serde::Serialize` только (без Deserialize); очередь — только через API
  `JobQueue` (прямых чтений/записей queue.json из фасада нет); 16 тестов (real temp AiRoot,
  моков нет).

- Задача 7.2 (фаза 7 «API и мосты», HTTP-ядро): модуль `studio-api::http` — рукописный HTTP/1.1
  сервер (решение D-P7-1: без hyper/reqwest/axum — нулевые НОВЫЕ зависимости, корневой
  Cargo.toml/Cargo.lock не тронуты); bind ТОЛЬКО 127.0.0.1 (порт из `Settings.daemon_port`),
  порт-лок единственного инстанса (`PortInUse`), персистентный accept-цикл (демон жив до STOP —
  решение фазы 0), thread-per-connection (std threads); парсинг с лимитами из конфига (заголовки
  16 KiB/100 строк → 431, тело 1 MiB → 413 отказ ДО чтения, битый запрос → 400, chunked → 501,
  дубль Content-Length → 400 request-smuggling, absolute-form → 400, HTTP/1.1 без Host → 400,
  ограниченный read_line против гигантских строк); Origin-гейт СТРОЖЕ C# (все не-GET без своего
  Origin из allowlist localhost/127.0.0.1 → 403; GET — пропуск; decisions:72–74); таймауты на все
  обработчики (socket + дедлайн разбора + keep-alive-пауза → 408, бюджет обработчика → 503);
  keep-alive + ошибки → close (паритет C# Response.Close()); маршрутизация (method,path)→handler,
  GET-whitelist → 405 (паритет Dashboard.cs:132), тело POST → `serde_json::Map` готово для
  `ReadFacade::enqueue` (7.3); cross-crate: `studio-core/settings.rs` +5 полей
  (ApiTimeoutSec/ApiHandlerTimeoutSec/ApiMaxBodyBytes/ApiMaxHeaderBytes/ApiMaxHeaderCount — только
  поля структуры, D-P7-8, known-bugs:44–49); 58 тестов studio-api (42 http: Origin-матрица,
  405/404, таймауты из конфига, 8 параллельных клиентов, парсинг-кейсы, loopback, порт-лок,
  keep-alive, пайплайн, bound-before-EOF; моков нет), мутации ×3 автора + ×5 ревьюера + ×2
  добивки (MINOR-1/2); изолир. ревью c4f7f466 «ГОТОВО» (BLOCKER 0; MAJOR-1 доки — этот коммит;
  MINOR-1/2 закрыты тестами, MINOR-3/NIT-1 отложены). Фолбэк на hyper не потребовался.

### Изменено
- `START.bat` / `STOP.bat`: комментарии переведены с русского на английский (в C.3 были
  русские) — cmd.exe нестабильно парсит batch в UTF-8 без BOM при `chcp 65001`
  (наблюдение итерации 0: обрезки команд и мусор в stderr); логика и команды не изменены,
  файлы теперь чистый ASCII.
- `IMPLEMENTATION_PLAN.md` / `WORKLOG.md`: исправлена арифметика Σmin фазы 0
  (0.1–0.13 = 36, всего с 0.14–0.15 = 40; в черновике было 38/42).
- `docs/decisions.md`: + факт ID C++ workload VS 18 (`NativeDesktop`, не устаревший `VCTools`).
- Правки по независимому ревью фазы 0 (итерация 0, 0.15): `crates/studio-cli/src/main.rs` —
  привязка `cmd @ ("make" | "ps" | "mcp" | "ui")` вместо избыточного
  `.map(String::as_str).unwrap_or_default()`; `.gitignore` — `.cargo/*` +
  `!.cargo/config.toml` (конфиг крейтов отслеживается); description студийных скиллов —
  третье лицо («Применяется при…», стандарт agentskills.io); RULE синхронизации двух копий
  gpui-kit-скиллов — `docs/README.md`; долги: гейт cargo-deny (до первой внешней
  зависимости) и проверка Cargo.lock v4 на старом тулчейне — `TODO.md` + REPORT.md U4.
- `docs/known-bugs.md` / `docs/parity-map.md`: без изменений итерации 0 (parity — фаза 1).
- Фаза 2 (каркас, задача 2.3): `START.bat` — запуск демона получил `-WindowStyle Hidden`
  (Start-Process): консольное окно демона больше не висит всё время его жизни (паритет C#
  WindowStyle=Hidden, Dashboard.cs:624 / Mcp.cs:325; бинарь — консольная PE-подсистема, окно
  создаётся скрытым, IsWindowVisible=False). Контракт START/STOP проверен end-to-end: PID-файл
  (верный PID), :8191 Listen, HTTP 200, 0 сирот (вкл. conhost), порт свободен, PID-файл удалён;
  перезапуск при TIME_WAIT-сокетах успешен (AddrInUse не всплыл; SO_REUSEADDR демон не получил —
  решение тимлида, сломал бы порт-лок на Windows). Rust-код не менялся.
- Фаза 2 (каркас, задача 2.4): CI. Локальный гейт `harness\verify.ps1` GREEN (exit 0): fmt/
  clippy/build/test (9/9 studio-cli)/ui-headless/selftest («ВСЁ OK»)/orphans/hex-gate PASS;
  size-gate SKIP ×2 (файлов промптов нет в workspace — залогировано, SKIP ≠ PASS); red_streak 0.
  Создан `.github/workflows/ci.yml` — «спящий» актив на будущее (remote нет): windows-latest,
  ветка master, fmt --check → clippy -D warnings → build --release → test --workspace; без
  секретов/сторонних actions; тулчейн — rust-toolchain.toml (rustup образа runner). Трактовка
  «CI зелёный» в DoD фазы 2 — локальный гейт verify.ps1 (выносит владелец). Rust-код не менялся.
- Фаза 2 (каркас, задача 2.5): размер exe оптимизирован + записан. `Cargo.toml`
  `[profile.release]`: добавлены `panic = "abort"` + `strip = true` (к уже имевшимся
  `opt-level="s"` / `lto=true` / `codegen-units=1`). exe 176 640 Б (172,5 КБ) → 163 328 Б
  (159,5 КБ), −7,5% (весь выигрыш — `panic="abort"`; `strip` на msvc — no-op, оставлен по
  цитате мастер-промта стр. 337). `opt-level="z"` отклонён (замер −2 КБ; мастер-промт фиксирует
  "s"). Запись — REPORT.md §10. Численного бюджета exe в мастер-промте нет (UNKNOWN U5).
  verify.ps1 GREEN (exit 0). Rust-код не менялся.

- Правило улучшения заменено Surplus Hardening Gate (решение владельца 06.12.2026): факт <
  min → verify.ps1 + точечный diff-аудит bug-hunter; чисто — досрочное закрытие «усиление не
  применимо». Обновлены `<time_budget>` мастер-промта, `.claude/agents/team-lead.md`,
  преамбула `IMPLEMENTATION_PLAN.md`; решения — `docs/decisions.md`. Цикл бэклога: одна задача
  — одно свежее окно контекста + изолированное ревью code-reviewer.

### Исправлено
- verify.ps1: ветка SKIP size-гейта не инкрементировала `$skip` — зелёный итог показывал
  «пропущено 0» при двух реально пропущенных шагах (SKIP ≠ PASS нарушался в счётчике).
  Добавлен `$skip++`; прогон подтверждает «GREEN (пропущено 2 — не пройдено)».
