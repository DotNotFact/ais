# Решения AIS (docs/decisions.md)

- 2026-12-29 | UIX D1, #3. Вместо общего ограничения в 4 px шаблоны получают Radius из studio-theme. Значения xs, sm, md и lg — 0,125, 0,25, 0,5 и 0,75 rem при базе 16 логических пикселей. Масштаб интерфейса и DPI применяются до единственного округления к ближайшему целому с выбором чётного на середине. Короткая сторона ограничивает диаметр. Pill и Circle учитывают размер элемента. | Решение владельца от 28.12.2026 | AIS-UIX-2.0-spec.md §1 и §10. Изменены токены и 17 шаблонов. Визуальная проверка окна GPUI остаётся открытой.

Формат: дата | решение | кто | основание. Отменённое зачёркивается `~~текст~~`, НЕ удаляется.
Сначала Grep — не дублируй существующее решение; вопрос владельцу — только про вкус.

- 2026-12-05 | Портативный режим активируется маркером `portable.txt` рядом с exe либо
  флагом CLI; из существования `data\` режим НЕ выводить | мастер-промт `<architecture>`
  (решение владельца, зафиксированное в промте) | hb/architecture
- 2026-12-05 | Порт HTTP по умолчанию до cutover — 8191 (8190 занято живым C#-приложением;
  обе apps на 8190 разом подерутся за queue.json) | мастер-промт `<architecture>` | owner
- 2026-12-05 | Тема по умолчанию — тёмная (dusk); светлая (morning paper) равноправна |
  правило 1 `D:/AI/docs/DESIGN.md` текущей студии | мастер-промт `<design_system>` 1
- 2026-12-05 | Главный акцент один (coral); decor-акценты (butter-yellow/teal/mint/indigo)
  — только иллюстрации | мастер-промт C.5 + `<design_system>` 1 | owner
- 2026-12-05 | hex-литералы в studio-ui запрещены (verify hex-gate); гексы только в
  `theme/pixel.json` | мастер-промт `<design_system>` 6 + hb п.7 | owner
- 2026-12-05 | Стилевой файл (studio-theme + showcase 17 шаблонов) — ДО любого UI-кода |
  правило владельца, дословно в `<design_system>` | owner
- 2026-12-05 | Звук — opt-in фаза 5б, по умолчанию выключен | `<design_system>` 4 | owner
- 2026-12-05 | Стеклянная капсула-ручка с рефракцией НЕ переносится (нет фрагментных
  шейдеров для UI в GPUI); её роль — bezel pill-switch + пиксельный кот-маскот |
  `<context>` (явное ограничение промта) | owner
- 2026-12-05 | Бюджет красных verify-прогонов: максимум 2 подряд на задачу, третий —
  эскалация тимлиду (смена подхода или docs/deferred.md) | `<review_loops>` п.8 (PDF схема 4) | owner
- 2026-12-05 | Approval-политика сессии Strata: ask → never (автономный режим) |
  решение владельца, уведомление сессии 2026-12-05 | owner (сессия, не репозиторий)
- 2026-12-05 | Установка C++ workload VS 18 Enterprise (link.exe + Windows SDK) выполнена
  по согласованию с владельцем (UAC подтверждён) — блокировало cargo build | итерация 0 |
  owner + агент (статус — REPORT.md)
- 2026-12-05 | VS 18: актуальный ID C++ workload основного продукта —
  `Microsoft.VisualStudio.Workload.NativeDesktop` (v18.12, «Desktop development with C++»);
  `Microsoft.VisualStudio.Workload.VCTools` в каталоге — устаревшая запись 18.9 (только
  Build Tools), `modify --add VCTools` падает «Cannot find package in product graph».
  Fact для чистых машин: ставить NativeDesktop + --includeRecommended | итерация 0, логи
  установщика (%TEMP%\dd_installer_*.log) | агент (технический факт)
- 2026-12-05 | License проекта: рабочая гипотеза MIT OR Apache-2.0; финальное решение —
  владелец на фазе 10 | агент (ASSUMPTION) | TODO.md
- 2026-12-06 | START.bat:18 (открытие браузера на :8191) — оставить как есть до нативного
  GPUI-окна, убрать/заменить в фазах 5–6; паритет C# — нативное окно (Gui()), не браузер |
  owner (сессия 2026-12-06) | наблюдение 2.3 + parity-map (C# Gui(), Dashboard.cs:624)
- 2026-12-06 | ~~Правило улучшения (≥1 ч усиления: время_улучшения = max(1, ai_hours_min − факт_решения))~~
  заменено Surplus Hardening Gate: факт < min → verify.ps1 + один точечный diff-аудит
  bug-hunter по диффу задачи; дефектов нет — закрытие досрочно с пометкой «усиление не
  применимо»; дефекты есть — чинить в этом же коде | owner (сессия 2026-12-06, дословно) |
  time_budget правило 3, редакция 06.12.2026
- 2026-12-06 | Цикл бэклога: одна задача — одно свежее окно контекста сабагента; изолированное
  ревью code-reviewer (read-only, без истории разговора) обязательно до закрытия задачи |
  owner (сессия 2026-12-06) | AGENTS.md «Честность отчётов»
- 2026-12-06 | ACP-адаптер — в studio-api (модуль `acp`), точка входа — новая CLI-команда
  `aistudio-rs acp` (stdio, JSON-RPC 2.0 построчно): studio-rs = ACP-агент, внешние клиенты
  (Orca, Cursor, Zed) = ACP-клиент. Контракт — ACP v1 (stable): `initialize`, `session/new`,
  `session/prompt`, `session/update`, `session/request_permission` — этих 5 — набор
  мастер-промта; `session/cancel` — из спецификации ACP v1 (agentclientprotocol.com), НЕ из
  цитаты мастер-промта; существует и v2 (agentclientprotocol.com/protocol/v2) — совместимость
  сверить в задаче 7.6 (ACP; в нумерации черновика 06.12 это была 7.3 — декомпозиция 9008b001,
  08.12), до сверки UNKNOWN. Команды `acp` в C# НЕТ — паритет «changed»
  (этой записью). Границы не нарушены: api → core+queue+media; cli → бинарь → все |
  owner (директива 2026-12-06 п.1) + архитектор (проектный черновик, сессия 2026-12-06) |
  мастер-промт `<architecture>` (RUST-STUDIO-ПРОМПТ.md:142, :158); docs/ARCHITECTURE.md:16;
  crates/studio-api/AGENTS.md:9-10; agentclientprotocol.com/protocol/v1; ACP-host Orca:
  https://github.com/stablyai/orca/issues/24119 (HTTP 200, прямая проверка 2026-12-06)
- 2026-12-06 | Единый MCP-контур: ОДИН MCP-сервер — studio-api (модуль `mcp`), транспорт stdio
  JSONL (построчный JSON-RPC 2.0 — паритет C#: Mcp.cs:135-166), точка входа `aistudio-rs mcp`;
  13 паритет-инструментов (parity-map.md:61) + инструменты харнеса (repo_snapshot, verify —
  запись ниже). Мост — тонкий адаптер: вызывает живой daemon по 127.0.0.1:<порт из конфига>
  (до cutover 8191 — решение 2026-12-05), демон не поднят — поднимает (--no-window; паритет
  Mcp.cs:325; урок Р23). Все мосты (HTTP/MCP/ACP) — один фасад (сервисный слой studio-api);
  генерация — только через BuildJob, единая точка входа, логика не дублируется в ветках
  CLI/HTTP/MCP/ACP (parity-map.md:62). Вторая реализация MCP в других крейтах запрещена |
  owner (директива 2026-12-06 п.2) + архитектор (проектный черновик) |
  D:\AI\app\src\Mcp.cs:8,135-166,325 (read-only); docs/parity-map.md:61-62;
  мастер-промт:307; crates/studio-cli/src/main.rs:24
- 2026-12-06 | Аутентификация и разрешения: stdio-мосты (MCP/ACP) — Origin-проверка не нужна
  (транспорт не HTTP; паритет: C# SameOrigin пропускает запросы БЕЗ Origin — parity-map.md:53);
  HTTP — Origin-проверка на ВСЕХ POST, только loopback (studio-api/AGENTS.md:3-5). ▶ только
  владелец: MCP/ACP/CLI ставят в очередь (enqueue=true; C#: Mcp.cs:188, Program.cs:190
  b.Remove("start") — решение 19.10.2026, parity-map.md:53); параметр «start» внешним
  клиентам НЕ принимается ни на одном уровне. Опасные операции — session/request_permission
  (ACP); политика «ask» по умолчанию, «never»/«deny» — только явным решением владельца в
  конфиге; журнал аудита (кто, когда, аргументы, исход) | owner (директива п.2) + архитектор |
  parity-map.md:53; crates/studio-api/AGENTS.md:3-5; мастер-промт:158, :631 (D.0 принцип 2)
- 2026-12-06 | hydrate+verify — как MCP-инструменты харнеса: `repo_snapshot` — обёртка
  harness/hydrate.ps1 (read-only, БЕЗ аргументов; отдаёт harness/repo_snapshot.md); `verify` —
  обёртка harness/verify.ps1 (имена гейтов — фиксированный whitelist; произвольный shell и
  пользовательские аргументы запрещены; таймаут — из конфига; один verify разом — лок; запуск
  cargo — НЕ напрямую из studio-api (границы api → core+queue+media: studio-proc недоступен) —
  делегируется живому daemon (в нём studio-proc: Job Object, лимиты ресурсов из конфига, 0
  сирот) либо фиксированному harness-скрипту; лог logs/verify.log; счётчик red_streak общий
  с харнесом). Внешнему клиенту напрямую НЕ даются: harness-скрипты,
  произвольные команды, запись вне песочницы, прямой запуск движков (только очередь), ▶ |
  owner (директива 2026-12-06 п.4) + архитектор (проектный черновик) |
  harness/hydrate.ps1:1-2,19; harness/verify.ps1:6-20,46-51; проверки фиксированы —
  мастер-промт:105,108 (hb п.7,10); AGENTS.md «числа — только в конфиге» (:30)
- 2026-12-06 | Watchdog вызовов инструментов (защита от зацикливания): одинаковый вызов
  (имя инструмента + хеш аргументов) N раз за окно — останов вызова (isError с объяснением)
  + отчёт владельцу (журнал инцидента + уведомление; убивать ли сессию — политика из конфига).
  N и окно — из конфига (значения задаёт тимлид в конфиге; в доках не хардкодим).
  Место — фасадный слой studio-api: действует для MCP, ACP и HTTP единообразно. Не пересекается
  с процессным watchdog studio-proc (Job Objects) — другой слой, роль не меняет |
  owner (директива 2026-12-06 п.5) + архитектор (проектный черновик) |
  директива п.5; AGENTS.md:30 (числа — из конфига); мастер-промт:631 (движок разрешений +
  журнал аудита); docs/parity-map.md:143 (процессный watchdog — отдельная сущность)
- 2026-12-06 | Контракт универсальных AGENTS.md и `.agents/skills/`: корневой AGENTS.md
  клиент-агностичен (стандарт agentskills.io; вендор-специфичная маршрутизация — только
  CLAUDE.md, первая строка @AGENTS.md); канон скиллов — `.agents/skills/` (зеркало
  `.claude/skills/` синхронизируется `npx skills update`, зеркало вручную не править —
  docs/README.md:19-22); новые скиллы ACP/MCP — только в `.agents/skills/` с frontmatter по
  hb п.4 (имя без слов vendor); универсальный контекст для ЛЮБОГО клиента =
  harness/repo_snapshot.md + docs/ (parity-map, decisions) + очередь |
  owner (директива 2026-12-06 п.3) + архитектор (проектный черновик) |
  директива п.3; мастер-промт:100-102 (hb п.2-4); docs/README.md:19-22
- 2026-12-06 | Внешние и локальные модели — общий контекст: единый источник правды —
  harness/repo_snapshot.md (hydrate), docs/ (parity-map — паритет; decisions — решения),
  queue.json (состояние очереди). Модель получает контекст MCP-инструментами (repo_snapshot,
  queue_status, verify) и скиллами; хранилищ контекста под конкретную модель нет; локальные
  модели (Ollama и т.п.) — те же инструменты и тот же AGENTS.md, без модель-специфичных
  адаптеров | owner (директива 2026-12-06 п.6) + архитектор (проектный черновик) |
  директива п.6; AGENTS.md «Честность отчётов» (:35-38); harness/hydrate.ps1:1-2
- 2026-12-06 | Фаза 2 «Каркас» принята и закрыта по DoD C.7 (мастер-промт:607): сборка 0/0,
  портативный exe (159,5 КБ, −7,5%), START/STOP e2e (:8191 Listen + HTTP 200 + 0 сирот), демон
  жив, verify.ps1 3× GREEN (exit 0 ×3, red_streak 0), размер exe записан (REPORT.md §11).
  REVIEW-phase-2.md:5 «ждёт приёмки владельца» — приёмка выдана blanket-согласием владельца
  (сессия 06.12: «отвечай "да" везде, я даю своё согласие на всё это»). Переход к фазе 3
  (studio-core domain); живое железо (GPUI-окно) — фазы 4–6. | owner (blanket-согласие
  сессии 06.12, фиксирует тимлид) | REVIEW-phase-2.md:5,136; ralph_history.txt iter 8;
  план 2.1–2.6 [x]; verify GREEN
- 2026-12-06 | Трактовка «CI зелёный» (DoD фазы 2) — подтверждена blanket-согласием: каноничный
  локальный гейт — verify.ps1 (Stop-хук .claude/hooks/build-check.ps1; коды 0/1/2); ci.yml
  (GitHub Actions) — собственные шаги fmt/clippy/build/test с кодами возврата cargo, НЕ вызывает
  verify.ps1 («спящий» актив, remote нет). «CI зелёный» в DoD фазы 2 = verify.ps1 GREEN (задача
  2.4) + наличие ci.yml. Дефект счётчика пропусков (TODO:30) — починен 66fff0d ($skip++ в ветке
  SKIP). | owner (blanket-согласие сессии 06.12, фиксирует тимлид) | ralph_history.txt iter 8
  («на подтверждение владельцу — трактовка "CI зелёный"»); план:98-109 (задача 2.4 [x]);
  docs/ai-architecture/harness-internals.md (секция про ci.yml)
- 2026-12-06 | Отклонения порта 3.1 (studio-core) от C# Recipes.cs — записаны, чтобы не всплывали на ревью 3.2/3.5: (1) recipes.json через json5 — superset C#-конфига (реальные данные парсятся идентично); (2) Kind/Engine — строгие enum (неизвестный Kind → рецепт в Broken, студия стартует; C# — строки без валидации); (3) serde — точный camelCase (C# PropertyNameCaseInsensitive; риск для рукописных манифестов 3.2); (4) файл «null» → Broken «не массив рецептов» (C# — тихий пустой список; результат эквивалентен); (5) try_set_by_title/нода без inputs — Rust мягче (ошибка/пропуск), C# ронял наверх. На реальных данных (recipes.json, zimage-refine) поведение идентично C#. | тимлид (приёмка 3.1, изолир. ревью 4da768ec «готово») | Recipes.cs:254-261/300/427-497; parity-map п.1,4; AGENTS.md (либы: thiserror, без panic) |
- 2026-12-06 | Отклонения порта 3.2 (studio-core) от C#: (1) FileTexts/FsFacts — чтение входных файлов и факты диска на вызывающей стороне (трейты), не в studio-core: 0 I/O в src (граница крейтов); поведение сохранено (idea = содержимое файла, песочница ДО чтения, дословные ошибки Program.cs:244/252/268); подключение к диску — 3.4; (2) Under — сравнение регистра ASCII-фолдинг (eq_ignore_ascii_case) вместо C# OrdinalIgnoreCase: корни на этой машине ASCII (D:\AI); кириллический edge — Rust строже (fail-closed); (3) ValidTopic отклоняет control-символы (is_control) — шире C# Path.GetInvalidFileNameChars на 0x7F–0x9F (DEL/C1), fail-closed; (4) частичные порты (долги в TODO): mesh (rawMesh/detail/sizeCm/refine/idea-from-filename), Plugins.Append (Recipes.cs:127–149) / ClassTypes / object_info-битый вариант, ApplyVoice-заглушка (Program.cs:283–284), UNC-корень (UNKNOWN — REPORT §12). Ревью 5c3e75b3 «готово»: M1 (паника среза строк в Under на не-ASCII → байтовое сравнение) и M2 (ветка extraFile: нет файла → b["extra"], дословно Program.cs:266–271) устранены до коммита. | тимлид (приёмка 3.2, изолир. ревью 5c3e75b3 «готово») | Program.cs:204-315/216-225/266-271/283-284; Recipes.cs:127-149; parity-map п.3; sandbox.rs:64-65/111-127; build_job.rs:428-442/650 |
- 2026-12-06 | Отклонения порта 3.3 (studio-queue) от C#: (1) атомарная запись queue.json — write(.tmp) → rename(file→.bak) → rename(.tmp→file) вместо File.Replace (Queue.cs:115–138): в std аналога нет; окно между rename'ами — при смерти процесса основной файл отсутствует, но load() поднимает .bak (Queue.cs:80–84, foreach [path, .bak]); худший случай — потеря одного поколения состояния, сиротский .tmp удаляется при следующем save — принято; (2) id задачи — splitmix64(nanos^counter) 32 бита, 8 hex вместо Guid.NewGuid "N"[..8] (Queue.cs:30): без uuid-зависимости; наблюдаемый формат и 32-битное пространство коллизий совпадают с C#; atomic-счётчик — 0 дублей intra-process до 65K; cross-restart — ограничение 32-битного пространства (known-bugs); (3) оба файла битые/отсутствуют → Ok(пусто) + нормализованный save() (C# Queue.cs:112 всегда Save() — паритет); (4) now_iso() — UTC без зонального маркера вместо C# «s»-формата (локальное время, Queue.cs:127): в std локального времени нет, chrono-зависимость не оправдана; метки диагностические; (5) save()/add() → Result (C# проглатывает IOException, Queue.cs:140–142): fail-loud, решает вызывающая сторона; после Err(save) элемент остаётся в памяти — обрабатывает owner-loop (TODO); (6) частичные порты (долги в TODO): bulk voice для film («голос уже начитан»/«у вида нет голоса»/«этот голос уже выбран» — QueueOps.cs:59–62) — пересборка Job на вызывающей стороне; owner-loop: start/pause(group)/Move/Remove/ClearFinished/TryClaim, ▶, перечитывание входных файлов при ▶ (Program.cs:378), закрепление projectId (Queue.cs:90). Ревью a19aff13 (изолир., 2 раунда): раунд 1 «НЕ ГОТОВО» (B1 — .bak не поднимался при отсутствии основного файла; M1 — next_runnable инвертирован относительно Queue.cs:157/162; M2 — доки; 13 MINOR) → все исправлены; раунд 2 «ГОТОВО» (7 из 8 NIT исправлены; NIT-5 = пункт (5) настоящего). | тимлид (приёмка 3.3, изолир. ревью a19aff13) | Queue.cs:30/80–84/93/106/109–112/115–142/157–162; QueueOps.cs:19/55–71; SelfTest.cs:491/497; parity-map п.2
- 2026-12-06 | Отклонения порта 3.4 (studio-core Settings) от C#: (1) атомарная запись settings.json — write(.tmp) → rename(file→.bak) → rename(.tmp→file) вместо File.Replace (Settings.cs:78): в std аналога нет; окно между rename'ами — при смерти процесса основной файл отсутствует, load() из .bak НЕ восстанавливает (паритет с C# Load — настройки не авто-восстанавливаются, нет файла → дефолты), прежнее состояние остаётся в .bak для ручного возврата — принято; формулировка комментария исправлена тимлидом (settings.rs:389–393); (2) ensure_dirs (logs/runs) вынесен из load (C# делал внутри Load, Settings.cs:120–121) — граница крейта «без I/O кроме settings»; CLI-стартап ОБЯЗАН вызывать ensure_dirs (TODO); (3) доп. числа вне C# Settings: DaemonPort=8191 (studio-cli main.rs:35 + решение 05.12), QueueBulkLimit=500 (QueueOps.cs:19), VramMutexGb=14.4 (AGENTS.md:25; в C# числового порога нет — требование parity-map:132), 11 health_* порогов (Health.cs:21/38/46/56/66/119; parity-map:145 «вынести в конфиг») — источники сверены на диске; потребители подключаются последующими задачами (TODO); (4) serde чувствителен к регистру ключей (C# PropertyNameCaseInsensitive): реальный файл PascalCase (пишет C#), отклонение запинено тестом unknown_fields_ignored_and_keys_are_pascal_case; неизвестные ключи игнорируются; (5) serde_json pretty пишет \n, C# WriteIndented на Windows — \r\n: первый Rust-load после C#-записи перезапишет файл однажды (stale-rewrite); после cutover неактуально; (6) save() → Result (C# проглатывает IOException, Settings.cs:68–70/81): fail-loud; внутри load() результат перезаписи игнорируется — паритет поведения C#; (7) json5 — superset C#-конфига (комментарии/trailing commas; урок 3.1); (8) Component::size_mb не портирован (диск+кэш — вызывающая сторона; урок 3.2); Component::full_path — портирован дословно Recipes.cs:303–304 (пусто→None, абсолютный→как есть, иначе comfy_root/models через resolve_recipe_path); (9) BOM снимается явно (C# StreamReader снимает сам); UTF-16 settings.json не поддержан — карантин .corrupt + дефолты (поведение безопасное, edge); (10) сбой сериализации (NaN в памяти) пропускает stale-rewrite вместо падения C#; (11) SettingsError::NoFilePath вместо C#-эджа FilePath="" (save без load → ошибка, не запись в CWD); (12) метки .corrupt-файлов — UTC (в std локального времени нет; C# DateTime.Now) — диагностические. tests/data/settings.json — снимок реального D:\AI\app\settings.json (06.12.2026, SHA256 сверен, 745 Б): без учёток/ключей/токенов — только пути, localhost-URL, числа, имена моделей; include_str! на этапе компиляции; CRLF нормализуется git в LF (.gitattributes *.json eol=lf) — на тесты не влияет. Ревью 0c434c14 (изолир.): «ГОТОВО» (BLOCKER/MAJOR нет; MINOR-1 два rename → пункт (1) + комментарий исправлен тимлидом; календарь Хиннанта сверен с оракулом .NET DateTime; 5/5 мутаций краснели). | тимлид (приёмка 3.4, изолир. ревью 0c434c14) | Settings.cs:9–55/68–82/95/101–121; Recipes.cs:303–304; Health.cs:21/38/46/56/66/119; QueueOps.cs:19; parity-map:109/132/145/155
- 2026-12-06 | Отклонения порта 3.5 (studio-core Projects) от C#: (1) 0 I/O в src (образец 3.2, AGENTS.md крейта «без I/O кроме settings»): текст projects.json параметром (parse_registry/load_registry), факты диска через sandbox::FsFacts (brand_file, prompt_path); чтение/запись projects.json, затирание битого файла Seed'ом (C# Root():41–43 делает сам), атомарная запись мутаций (.tmp→.bak, схема 3.3/3.4) — вызывающая сторона (CLI/api; RegistryLoad::Seed даёт флаг); (2) строгая типизация serde против снисходительности ToString() C#: поле неверного типа → весь файл → Seed (fail-closed; C# держал бы строку или упал на GetValue<bool> — Brand:90); (3) find/roots — ASCII-фолдинг (eq_ignore_ascii_case) вместо OrdinalIgnoreCase (урок 3.2, fail-closed для не-ASCII; запинено тестом projects.rs:948–957); оговорка (ревью 904dc190 MINOR-3): внутри модуля несогласованно — resolve-темы складывают Unicode-toLowerCase (projects.rs:298, «МОЙ BRAND»→brand работает), а find — только ASCII; следствие: C# OrdinalIgnoreCase нашёл бы «ОБЩИЙ»→«Общий» через Find/Activate (Projects.cs:72), Rust — NotFound; направление безопасное (id — ASCII-слаги); follow-up — решить Unicode-фолдинг find (TODO); (4) topicMatch в реестре — строгий Vec<String>: C# на строке упал бы (AsArray), здесь → Seed; (5) неизвестные JSON-поля теряются при пересохранении (C# JsonObject хранит; файл машино-ведущий — риск низкий); (6) явный null в теле ≠ отсутствие поля (типизированное тело не различает без Option<Option<T>>; C# ContainsKey считал бы null «очистить» — Projects.cs:168; тест на поведение не написан — пробел признан); (7) лимит имени 60 — из Settings (project_name_max_len; Projects.cs:124 — в C# хардкод в валидаторе), текст ошибки дословен C# (число в тексте зафиксировано — напряжение признано в settings.rs:141–144: при project_name_max_len≠60 текст соврёт; дефолт 60 = паритет) (ревью NIT-3); (8) длина имени — кодовые точки (chars().count()) против единиц UTF-16; slug: is_alphanumeric ≈ char.IsLetterOrDigit (исчерпывающее Unicode-равенство не проверено — UNKNOWN REPORT §15); (9) без блокировки (C# Lock Gate:15): чистые функции, сериализация мутаций — вызывающая сторона. Сохранение паритета (не отклонения; в коде projects.rs): BOM снимается в parse_registry (C# File.ReadAllText снимает сам; урок 3.4; тест parse_strips_bom); FsFacts параметром для project_path/brand_file (C# вызывает File.Exists сам — граница I/O). Ревью 904dc190 (изолир., ~13 мин): «ГОТОВО» — BLOCKER/MAJOR нет; 3 MINOR (MINOR-1 доки — закрыты этим коммитом; MINOR-2 тест-ключи ProjectNameMaxLen в settings.rs — добавлены тимлидом: assert дефолта 60 + ключ конфига 63; MINOR-3 = оговорка пункта (3)) + 4 NIT (свод счёта отклонений — настоящий, в модуль-доке 9 пунктов; delete retain против C# Remove-first — known-bugs; напряжение текст/конфиг — пункт (7); UNVERIFIED-заявление автора про fmt-RED — правдоподобно, не опровержимо, текущий GREEN подтверждён ревьюером). Снимок projects.json (06.12.2026): без учёток/ключей/токенов (скан key|token|passw|secret|account|login|credential — чисто); отличие от реального файла только EOL (LF против CRLF — git нормализует, прецедент 3.4). Мутации ×3 (ветка prompt_path, порядок resolve, гейт delete «Общий») — все краснели, откатаны. | тимлид (приёмка 3.5, изолир. ревью 904dc190) | Projects.cs:19–32/41–43/72/76–84/98–104/123–132/168/187–191; SelfTest.cs:438–441; parity-map:106/153
- 2026-12-06 | 3.6 (срез чек-листа SelfTest): методические решения: (1) docs/selftest-checklist.md РАСШИРЕН на месте — аудит фазы 1 (коммит 6bc3b3c, 125 проверок) сохранён без изменений; новая секция «Задача 3.6 — статусы покрытия (2026-12-06)» с per-check таблицами по областям; создание дублирующего файла отклонено; (2) принцип статусов 125 проверок SelfTest.cs (601 строка): covered = существует Rust-тест (имя+файл), deferred = полный порт SelfTest (фаза 8) либо область не портирована (Lab/Telemetry/Keep/Reviews/Film/Lesson — «Расширение фазы 3», IMPLEMENTATION_PLAN.md:205–216; owner-loop — TODO «3.3 deferred»), n/a = вне области Rust-ядра (GUI/живые движки/процессы Windows), gap* = найдено в 3.6 и закрыто новыми тестами (#39/#86/#90/#106/#107/#109 → 3 теста); итог covered 20 / deferred 100 / n/a 5 = 125, покрытие #1–125 полное (независимый пересчёт ревьюера d30996e8); (3) #8 (окружение Remotion) → deferred, не n/a (группировка фазы 1 относila его к «живому железу»; добавлена сноска — SelfTest.cs:46–48 «нет файла → SKIP, не сбой»); (4) #33/#85 помечены covered с нотами (ядро проверок покрыто; existence файлов — deferred #9; film-голос SetVoice QueueOps.cs:59–62 — deferred); (5) три новых теста — только добавления в mod tests (build_job.rs +39, ops.rs +59, queue.rs +123; продуктовый diff 0 — numstat); числа не ослаблены (sec=12.0 через f64::EPSILON); мок-тестов нет (реальные temp-файлы + реальный serde; QueueSink — двойник из 3.2, документирован); (6) честная нота автора: ассерт «4 из 4» (count) в restart-тесте отдельной мутацией не гонялся — счёт покрыт corrupt_main_file_recovers_from_bak (.bak-тест); зафиксировано в чек-листе; (7) MINOR ревью (checklist:74/77 — несуществующее имя теста «pause_unstarted_only»; фактическое — pause_unpause_only_unstarted, ops.rs:139) исправлен тимлидом до коммита; docs/README.md дополнен строкой индекса чек-листа (отсутствовала — существовавшее состояние, не регрессия 3.6). Ревью d30996e8 (изолир., ~8 мин): «ГОТОВО» — пересчёт 20/100/5=125 сам, 23 проверки сверены с C#-якорями (SelfTest.cs/Program.cs:231/Queue.cs:104–105/QueueOps.cs:31–33,59–63), 36 covered-тестов grepped, три теста прочитаны полностью, 9 мутаций проверены чтением, гейты перезапущены (139/37/185; verify GREEN; red_streak 0 до и после). | тимлид (приёмка 3.6, изолир. ревью d30996e8) | SelfTest.cs (601 строк, 125 проверок); Program.cs:231; Queue.cs:104–105; QueueOps.cs:59–63; parity-map:19/94; IMPLEMENTATION_PLAN.md:192–197/205–216
- 2026-12-06 | 3.7 (CLI make dry-run): отклонение — `make` ставит задачу НАПРЯМУЮ через BuildJob + JobQueue::add (тот же путь, что Enqueue окна, parity-map:62), НЕ через HTTP api/run живого окна | тимлид (приёмка 3.7, изолир. ревью 98abe27c MAJOR-1) | основание: order_of_work п.3 (core+queue+CLI make dry-run); демон фазы 2 — HTTP-200 заглушка без API очереди, путь C# (POST api/run, Program.cs:1414) невозможен до studio-api (фаза 7); проверки песочницы/лицензий внутри BuildJob — здесь не дублируются; ТРИГГЕР ВОЗВРАТА — фаза 7 (make → 127.0.0.1:8191 api/run); scoped-правило studio-cli/AGENTS.md «make/ps ходят в daemon через 127.0.0.1» — ЦЕЛЕВАЯ архитектура, НЕ переписывать, восстановить в фазе 7; гонка Load+Add + degraded-восстановление — known-bugs [Open]

- 2026-12-06 | studio-theme (фаза 5 по C.7 / п.4 order_of_work): (1) gpui/gpui-kit/serde НЕ подключены на уровне workspace (в корневом Cargo.toml нет [workspace.dependencies] — подтверждено автором и ревьюером) → крейт zero-deps чистый Rust; рантайм-консумпция pixel.json не требуется DoD фазы 5 (ПРОМПТ:610): tokens.rs — зеркало pixel.json (схема :557–590), структурная сверка 7 тестами pixel_json_* через minijson #[cfg(test)]; риск drift закрыт тестами; рантайм-консумпция/serde — workspace-решение тимлида (prerequisite фазы 6); (2) showcase = headless-тесты (17 per-template + 3 агрегатных: присутствие/порядок/round-trip/resolve обеих тем/token sanity): машинопроверяемые метрики/структура; формат ResolvedBlock = то, что ui-qa §7 (:223) будет сверять в фазе 6; визуальная часть (живое окно 375/768/1280 × dark/light) отложена до фазы 6 (gpui нет); артефактов headless достаточно для DoD фазы 5 (оценка ревьюера); (3) Bayer 4×4 — стандартная рекурсивная конструкция B2→B4 (dither.rs:16; бриф задаёт только имя паттерна — ASSUMPTION задокументирован dither.rs:5–10); outline_1px — 4-соседство (минимальное прочтение брифа, pixel.rs:190–193); sprite_shade — свет сверху/тень снизу (Котик.txt:14); nearest/integer_scale — только целый масштаб, анти-слоп; (4) ASSUMPTIONS, не зафиксированные спекой (skeleton=Pending templates.rs:352–353; длительность автоскрытия тоста templates.rs:220–222; mapping «белый/графитовый» кнопки templates.rs:169–172; 4-соседство обводки) — подтвердить в фазе 6/владельцу (ревьюер NIT-2); (5) ui-qa гейт на showcase — следующий шаг тимлида после фазы 6 (подключение gpui); (6) NIT-1 (ревьюер): миниjson-зеркало не сверяет prose-поля dither.impl/contrast.note — на поведение не влияет, отложено. Ревьюер 27870c5a (изолир., ~31 мин 16:27–16:58): «ГОТОВО» — независимый пересчёт 20 контрастных пар своим скриптом (минимум 3.2797 = light accent/bg, спека :592), 17 ключей в порядке :188 (сверено со скиллом pixel-style), Bayer проверен вручную (B2→B4), WCAG 2.1 формулы корректны, 9 значений токенов сверены построчно с ПРОМПТ, объёмы файлов = число не-пустых строк, якоря Котик.txt реальны, мутации ×4 правдоподобны (якоря+тесты), гейты 70/70+clippy 0+fmt 0 (theme), сканы чисты, публичный API без утечек, unwrap в либ-коде нет. | тимлид (приёмка studio-theme, изолир. ревью 27870c5a) | RUST-STUDIO-ПРОМПТ.md:168–231/557–592/592/610/223; Котик.txt:3,14; DoD C.7 фаза 5

- 2026-12-08 | studio-media (фаза 4, п.5 order_of_work, DoD C.7 «4 Движки» — медиа-часть): (1) MINOR-1 принят с пометкой — чужой prompt_id-кадр → лишний callback прогресса (comfy.rs:803–810; C# Comfy.cs:273 пропускает Report через continue) — очередь локальная, владелец один, влияние = шум прогресса, не данных; (2) MINOR-2 принято отклонение — executing node=null: Rust завершает без промежуточного репорта ≤99% (comfy.rs:686–690/753–755 против C# Comfy.cs:282+295 — C# даёт один через Report()) — ложного прогресса нет; (3) MAJOR-1 фикс + семантика cleanup без cancel-токена — comfy interrupt/delete/free и llm unload уходят в провод после отмены владельца (C# Comfy.cs:130–144, Llm.cs:91–94 — без токена; VRAM-выгрузка обязательна: две модели в VRAM = OOM, Program.cs:741/1208–1212, AGENTS.md:25); llm.unload с отменённым токеном не доходил до провода — исправлен по якорю Llm.cs:91–94 (llm.rs:281–292: свой свежий CancellationToken::new(), ошибки глушатся) + регресс-тест (tests/llm.rs:373–398); (4) рукописный HTTP/1.1+WS поверх TcpStream (http.rs/ws.rs) без reqwest/hyper — малая поверхность зависимостей (studio-core/thiserror/serde_json/tokio/tokio-util), полный контроль таймаутов/отмены; SHA-1/base64 свои (expect в либах запрещён — regex исключён, парсеры ручные); (5) числа MediaConfig — C#-хардкоды дословно с якорями файл:строка (config.rs); «числа только из конфига» = единый источник чисел; вынос в settings.json — UNKNOWN (тимлид/владелец); (6) шва BuildJob нет — plan.rs документирует потребность (EngineSink + RunItem с VramMutex+адаптерами), studio-core не тронут (граница media → core; ядро о медиа не знает); (7) пункты DoD C.7 «4 Движки» на живом железе — SKIP «отложено до cutover» (ПРОМПТ:620); watchdog/сироты процессов — волна studio-proc. Ре-верификация 0b9328e1 (08.12, независимый прогон по дереву: fmt/clippy 0, test 47/47): «ГОТОВО» (код крейта); чек-лист состава коммита — этим коммитом. | тимлид (приёмка studio-media, изолир. ревью 0b9328e1 + фикс автора 2e1f5747) | RUST-STUDIO-ПРОМПТ.md:609/620/348; parity-map:100/107/112/113/132; Comfy.cs:273/282+295/130–144; Llm.cs:33/46/91–94; Program.cs:721–724/741/1208–1212; crates/studio-media/AGENTS.md

- 2026-12-08 | studio-proc (фаза 4, п.5 order_of_work, DoD C.7 «4 Движки» — proc-часть): (1) НАХОДКА Settings::load (автор 0d589c13, подтверждена ревьюером aa56607d) — studio_core::Settings::load (settings.rs:343) перезаписывает settings.json, отбрасывая неизвестные ключи → Proc*-ключи владельца (WatchdogStallSec и т.п.) стираются с диска при первом load; в памяти конфиг верен (ProcConfig читает ключи до перезаписи, config.rs:152); запинено тестом finding_settings_rewrite_drops_proc_keys_from_disk (config.rs:408). Уточнение ревьюера: C# Settings.cs Load() стирает неизвестные ключи ТАК ЖЕ (System.Text.Json не сохраняет неизвестные члены) → Rust = точный паритет C#, не регресс; фикс-направление (core сохраняет неизвестные поля) = осознанное расхождение от C#-паритета — follow-up задача (решение после сверки C#-паритета), proc-коммит не блокирует. (2) Отклонение — описания ролей «Python»/«Node-Remotion»: литералы D:\AI/d:\ai в C# → формулировки от конфига не зависящие (AGENTS.md:30), задокументированы classify.rs:90–93/156–160. (3) CreateProcessW lpApplicationName=NULL (PATH-поиск по первому токену cmdline, как std::Command) — именованный lpApplicationName без пути ищется только в текущем каталоге (os error 2); баг найден тестами автора, принято. (4) nvidia gpu_summary при ошибке — нули + available=false (не молчаливые нули C#) — принятое отклонение, тест gpu_snapshot_is_honest_without_nvidia. (5) NIT-1 (ревьюер): sys.rs:207 run_tool taskkill — хардкод 30 с таймаута (внутренний safety-backstop; KillTreeWaitSec покрывает только ожидание выхода) — follow-up: ключ конфига или пометка внутренней константы. (6) Health/VRAM-мониторинг (parity-map:103/:145) — вне крейта proc (тимлид разделит proc/media в фазе 6); точки интеграции (nvidia::gpu_summary, ports::detect_ports, пороги health_* в Settings) приняты. (7) Крейт — библиотека, не подключён к cli/демону (фаза 7); daemon_port в ProcConfig — поллинг START.bat (фаза 7). Ревьюер aa56607d (изолир., ~8 мин): «ГОТОВО» (BLOCKER/MAJOR/MINOR 0, NIT 1, ИНФО 3) — 66/66, clippy 0 после cargo clean, fmt 0, CJK/BOM/CR 0 (21 файл), скоуп чистый, lock = Cargo.toml deps, движки не запускались (grep), thiserror только, unwrap/expect в либ-коде 0 (25 .expect( только в #[cfg(test)]), числа из конфига, KILL_ON_JOB_CLOSE всегда (job.rs:102); мутации ×2 независимо повторены красными (KILL_ON_JOB_CLOSE→0; pidfile verify→всегда Match); паритет Procs.cs (:15–37/:40–51/:53–71/:74–104/:106–109); дисциплина сирот (manager.rs:220/340, pidfile.rs:148, watchdog.rs:131/180). | тимлид (приёмка studio-proc, изолир. ревью aa56607d) | parity-map:103/115/143/145; Procs.cs:15–37/40–51/53–71/74–104/106–109; Settings.cs (C#); .agents/skills/windows-proc; crates/studio-proc/AGENTS.md

- 2026-12-08 | 6.0b studio-api::read (slice фазы 7.1, пререквизит фазы 6 — граница ui → core+theme+api, UI не зависит от studio-queue напрямую): (1) serde — только Serialize, без Deserialize (UI потребляет Rust-типы in-process; queue.json — ручной сериализатор studio-queue item.rs NIT-8; вход enqueue = serde_json::Map паритет C# JsonObject; фаза 7 HTTP десериализует сама); (2) enqueue — дословный паритет C# Enqueue (Program.cs:186–197: «start» удаляется, projectId закрепляется, batch=recipe.Batch||payload["enqueue"], auto=!batch, group=trim||DefaultGroup, mode=payload||RewriteMode), только через BuildJob (единая точка входа parity-map:62; проверки песочницы/лицензий не дублируются); (3) БЕН — у фасада НЕТ start/pause/resume/stop (правило 4: ▶ только владелец; structural-проверка ревьюера); cancel/hold/bulk — отдельный slice 6.3/7.1 (семантика паритет C#, правило 4 не нарушается — не «start»); (4) auto=true одиночной задачи = паритет C# (WebRun startNow=false) — ПРИНЯТО; политика UI «всё ждёт ▶» — вопрос владельца (6.3); правило 4 на уровне фасада не нарушено (цикл исполнения — машина владельца); (5) MINOR-1 ревью 3b13d5ef (BOM projects.json → Seed) = ЛОЖНАЯ ТРЕВОГА: BOM снимает load_registry → parse_registry (projects.rs:203, урок 3.4; тест studio-core parse_strips_bom) — тимлид мутацией проверил (facade-strip не нужен), регресс-тест projects_bom_stripped_reads_registry добавлен как end-to-end pin; (6) Seed projects.json на диск — поведение старта приложения (6.1/daemon фаза 7), фасад только читает (Seed in-memory); (7) ETA/VRAM — pass-through строк recipes.json (interim; числовой ETA — порт Telemetry parity-map:117); (8) дубли glue с CLI make.rs (DiskFacts/existing_files/now_iso/build_request_from_payload/default_group) — interim до фазы 7 (make → api/run через фасад снимет дубли + гонку Load+Add — триггер decisions 06.12); now_iso зеркало приватного studio-queue (трогать крейт нельзя; NIT-2, унификация фаза 7); (9) MAX_LINK_DEPTH=32 (DiskFacts) — структурная защита от циклов ссылок, не доменное число (образец make.rs:36). Ревьюер 3b13d5ef (изолир., ~17 мин): «ГОТОВО» (BLOCKER/MAJOR 0, MINOR 1 false-positive, NIT 2, ИНФО 7) — 15/15 на момент ревью (после +1 регресс-тест тимлида = 16/16), clippy pedantic 0 (MSRV map_or_default 1.98 vs workspace 1.85 → match), fmt 0, CJK/BOM/CR 0, скоуп чистый, паритет enqueue построчно, правило 4 структурно, мутации ×2 независимо повторены красными. | тимлид (приёмка 6.0b, изолир. ревью 3b13d5ef + MINOR-разбор/регресс-тест тимлид) | Program.cs:186–201; Queue.cs:36–37/73/89/146–152; Projects.cs:61–66; parity-map:57/62/117; RUST-STUDIO-ПРОМПТ.md <design_system>:211; IMPLEMENTATION_PLAN.md:258–263; crates/studio-api/AGENTS.md

- 2026-12-08 | 7.2 studio-api::http (фаза 7 «API и мосты», HTTP-ядро) — решения тимлида (декомпозиция 9008b001; phase7_plan.txt): (1) D-P7-1 HTTP-стек — РУКОПИСНЫЙ HTTP/1.1 (прецедент studio-media decisions:144 п.4 — без reqwest/hyper/axum; малая поверхность зависимостей, размер портативного exe 159,5 КБ profile "s"; демон local-only 127.0.0.1 — контролируемые клиенты, минимальная поверхность атаки); конкурентность std threads (thread-per-connection — прецедент std- демона studio-cli, нативные socket-таймауты, низкочастотный трафик 700/2000 мс parity-map:67); фолбэк на hyper НЕ потребовался (автор: все DoD-кейсы зелёные с 1–2 захода; 2 бага найдены+покрыты тестами: потеря хвоста chunk-а в ограниченном read_line; Windows ErrorKind::TimedOut vs WouldBlock). (2) D-P7-2 Origin — Rust СТРОЖЕ C#: отказ (403) даже БЕЗ Origin на всех не-GET (decisions:72–74; C# пропускал без Origin — parity-map:53, осознанное расхождение); allowlist http://localhost:<порт> + http://127.0.0.1:<порт>, порт из конфига; мосты MCP/CLI (7.5/7.6) ОБЯЗАНЫ слать Origin (прецедент Mcp.cs:134, Program.cs:1415). (3) D-P7-4 daemon-модель — ПЕРСИСТЕНТНЫЙ демон (жив до STOP — решение фазы 0, НЕ самозакрытие C# 120/150 с Program.cs:135–173; parity-map:52 «changed»). (4) D-P7-8 config-ключи — новые HTTP-ключи (таймауты, лимиты) ТОЛЬКО через структуру Settings (studio-core), не свободные keys (known-bugs:44–49: Settings::load стирает неизвестные ключи с диска); +5 полей (ApiTimeoutSec=5/ApiHandlerTimeoutSec=30/ApiMaxBodyBytes=1048576/ApiMaxHeaderBytes=16384/ApiMaxHeaderCount=100 — числа Rust-стороны, в C# HttpListener таких лимитов НЕТ — усиление, обоснованы в комментариях settings.rs; ≤0 в конфиге → дефолт). (5) Экспозиция (D-P7-3/G6): «start» внешним клиентам не принимается (правило 4, decisions:76–77); /api/queue/bulk + /api/bye обязаны exposed (parity-map:73) — роуты 7.3; cancel/hold/bulk-семантика паритет C# (cancel queue.rs:416, set_hold:437, bulk лимит 500) — фасад-cancel открытый вопрос 6.3/7. (6) MINOR-3 (дубль Host → 400, RFC 9110 §3.2, request.rs:345) + NIT-1 (Content-Length ведущие нули, RFC 9110 §8.6, request.rs:370) — ОТЛОЖЕНЫ как follow-up (низкий риск: loopback + Origin-allowlist; код как отревьюен). Ревьюер c4f7f466 (изолир., ~25 мин): «ГОТОВО» (код) — BLOCKER 0; MAJOR-1 (доки — этот коммит); MINOR-1 (bound read_line не закреплён) + MINOR-2 (пайплайн-регресс бага №1 не закреплён) закрыты добивкой автора 549ac5d9 (oversized_line_without_newline_hits_bound_before_eof request.rs:613 — мутация M6 bound OFF красит ровно его 57/1; pipelined_two_requests_one_segment_no_tail_loss server.rs:677 — мутация M7 потеря хвоста 36 failed); MINOR-3/NIT-1 отложены; фазз (120 мусорных клиентов + обрезки 58 позиций + 4МБ-строка + пайплайн) краши 0; безопасность (smuggling/переполнение/loopback/паники) чисто; home-rules (0 unwrap/expect/panic в либах, thiserror, числа из конфига, cargo tree api→core+queue без новых deps, Cargo.toml/lock не тронуты); 58/58, clippy 0, fmt 0; контрольный verify.ps1 тимлида GREEN (exit 0). | тимлид (приёмка 7.2, изолир. ревью c4f7f466 + добивка MINOR-1/2 автор 549ac5d9) | parity-map:51/53/67/71/73; Dashboard.cs:129/132/302–306/405–409/416–417/422–434; Program.cs:186–197/1415; Mcp.cs:134/321–328; decisions:72–77/144; phase7_plan.txt (D-P7-1…8); crates/studio-api/AGENTS.md; crates/studio-api/src/http/
- 2026-12-08 | Задача 7.5 (MCP-сервер) — решения автора, приняты вместе с задачей: (1) HTTP-клиент демона
  переехал из studio-cli в `studio-api::http::client` — мост обязан ходить к живому демону
  (D-P7-4), а зависимость cli→api уже есть; обратной нет, циклов нет; автозапуск демона остался
  в CLI (он знает `current_exe`), сигнатура `ensure_daemon(api, exe)`. (2) Протокол — построчный
  JSON-RPC 2.0 (паритет C# Mcp.cs:135–166); отличие от C#: битый JSON → `-32700`, не-объект →
  `-32600`, `tools/call` без имени → `-32602` (C# молча пропускал строки — JSON-RPC 2.0 требует
  ответ на parse error; ошибка протокола видна клиенту). (3) Аргументы `generate` — WHITELIST
  `GENERATE_ARGS` (14 имён C#): произвольные ключи агента не уходят в `POST /api/run`, задать
  `force`/`project`/`prompt_file` в обход UI нельзя; `prompt_file` в MCP нет намеренно
  (parity-map:48 — только `text_file`, его песочничит BuildJob). (4) `queue_status` без
  процента/этапа/остатка — этих полей нет в снимке фасада: их даёт движковый воркер (G8);
  строка — статус/тема/файлы/шаги, расхождение формы записано в отчёте 7.5/TODO. (5) Скоуп
  D-P7-5: три инструмента (generate/queue_status/cancel); остальные 10 — волна 2 (studio-proc
  или отложенные домены Reviews/Voices/Dict/Gallery). | тимлид (приёмка 7.5, 08.12.2026) |
  Mcp.cs:135–166/181–298/321–328; parity-map:48/61; decisions:76–77/85–87; D-P7-2/D-P7-4/
  D-P7-5; IMPLEMENTATION_PLAN (7.5); crates/studio-api/src/mcp.rs; crates/studio-api/src/http/client.rs
- 2026-12-08 | Задача 7.6 (ACP-адаптер) — решения автора, приняты вместе с задачей: (1) протокол ACP v1
  (stable) реализован РУКОПИСНО, без Rust-SDK `agent-client-protocol` — решение D-P7-1 (нулевые новые
  зависимости; SDK привязывает коды к своим schema-релизам); v2 (Preview) не реализуется —
  официальная рекомендация держать v1 и добавлять v2 рядом. (2) Семантика хода — ВАРИАНТ 1 плана:
  `session/prompt` ставит задачу в очередь и сразу отвечает `end_turn` (правило 4 — ▶ у владельца);
  отказ `BuildJob` — stopReason `refusal` с текстом ОТКАЗА, отмена — `cancelled`, это НЕ ошибки RPC.
  Длинный ход (вариант 2) отложен (TODO 7.6). (3) `session/new` отклоняет непустой `mcpServers`
  (`-32602`): запуск процесса по запросу клиента — поверхность атаки; `cwd` проверяется той же
  песочницей `AiRoot`, что и `text_file` в MCP (паритет). (4) `session/request_permission` в baseline
  НЕ выдаётся: агент не запускает инструментов, разрешения ask/never/deny + аудит — задача 7.9.
  (5) Ответы на запросы могут идти не по порядку (каждый — свой поток), но рукопожатие
  `initialize`/`ping`/`session/new` обрабатывается в потоке чтения — детерминированный порядок;
  `session/cancel` обрабатывается там же и поэтому приходит ВО ВРЕМЯ хода. (6) `url_encode` переехал
  из `mcp.rs` в `http::url_encode` — общий для обоих мостов. (7) `resource_link` в prompt — путь
  файла `file://` в песочнице: первая картинка → `image`, остальные — текст «Файл: …» (baseline).
  | тимлид (приёмка 7.6, 08.12.2026) | agentclientprotocol.com/protocol/v1; decisions:49–61
  (ACP-адаптер, 2026-12-06); D-P7-1/D-P7-2/D-P7-4; IMPLEMENTATION_PLAN (7.6);
  crates/studio-api/src/acp.rs; crates/studio-cli/src/acp.rs
- 2026-12-08 | Задача 7.8 (MCP-tools харнеса) — решения автора, приняты вместе с задачей:
  (1) `verify` — обёртка ФИКСИРОВАННОГО `harness/verify.ps1` с `-Only`: cargo запускает скрипт, а
  не studio-api (studio-proc за границей крейта); аргумент `gates` — только имена из whitelist
  `VERIFY_GATES` (13), произвольная строка клиента до командной строки не доходит. (2) Лок «один
  verify разом» живёт В СКРИПТЕ (`logs/verify.lock` + PID, код 3 при занят), а не в мосте: тогда
  он общий для MCP, ручного запуска и pre-commit; протухший лок мёртвого процесса снимается.
  (3) Вывод скрипта — в файлы `logs/mcp-<имя>.log`/`.err.log`, а не pipe: полный вывод cargo
  переполняет буфер и подвешивает ожидание до таймаута; два отдельных файла (а не два дескриптора
  на один) — иначе позиции записи теряют строки. (4) Таймаут — новый ключ
  `Settings::HarnessTimeoutSec` (600 с, D-P7-8); по истечении — `taskkill /T /F` по PID pwsh (без
  сирот cargo). (5) Харнес ищется от exe/родителей/cwd; нового ключа-пути НЕТ — портативный exe вне
  репозитория получает isError с причиной (честно, а не молчаливый отказ). (6) UTF-8 для stdout
  в скриптах: без консоли PowerShell пишет OEM-кодировкой, и хвост лога не читался. (7) Тесты —
  пластиковый харнес в temp (настоящий verify рекурсивно вызвал бы cargo test): проверяются
  whitelist, код, хвост, таймаут, отсутствие харнеса; полный прогон через MCP — smoke вручную.
  | тимлид (приёмка 7.8, 08.12.2026) | IMPLEMENTATION_PLAN (7.8); D-P7-8; AGENTS.md:30 (числа
  из конфига); crates/studio-api/src/mcp.rs; harness/verify.ps1; docs/ai-architecture/
  harness-internals.md §2.1

- 2026-12-08 | Задача 7.9 (watchdog вызовов + разрешения ask/never/deny + аудит) — решения автора,
  приняты вместе с задачей: (1) Один слой `studio-api::guard` на три входа (MCP/ACP/HTTP), а не
  три реализации: одинаковое поведение и один журнал. (2) Порог watchdog — «достигнуто = стоп»:
  при `WatchdogRepeatLimit = N` первые `N-1` вызовов проходят, `N`-й останавливается (окно
  скользящее, отметки старше окна вычищаются), ключ — имя + канонический JSON аргументов
  (`preserve_order`: порядок ключей клиента не нормализуется). (3) Опасные действия — явный список
  `PROTECTED_ACTIONS` (`generate`/`prompt`/`run`/`verify`), решает вызывающая сторона; чтение и
  отмена не защищаются. (4) `ask` без канала вопросов (MCP, HTTP) не блокирует: у этих протоколов
  нет запроса сервер → клиент; вопрос задаётся только в ACP (`session/request_permission`), MCP и
  HTTP при `ask` работают как `never` — это записано в TODO волны 2 (MCP elicitation).
  (5) Ответ клиента на наш запрос — сообщение БЕЗ `method`; `serve` роутит его по id в ожидающий ход
  (раньше такой ответ считался бы `-32600`); id агента — свой счётчик, пространства id сторон
  независимы (JSON-RPC). (6) Нет ответа за `AcpPermissionTimeoutSec` → `refusal` (fail-closed:
  молчание клиента = отказ, а не разрешение). (7) Запись журналов best-effort: сбой диска не
  ломает вызов; инциденты — отдельный файл `incidents.jsonl` (его читает владелец), аудит —
  `audit.jsonl`; время — мс от эпохи (без chrono). (8) Ответ HTTP-охраны — 429 (новый статус в
  `reason_phrase`), тело — как у всех ошибок: `{error}` + null-поля. (9) Тесты ACP с разрешениями —
  дуплекс на loopback `TcpStream`: статичный `Cursor` не может ответить во время запроса (гонка);
  базовые ACP-тесты и e2e-гейт ставят `ToolPolicy: never` — они про транспорт, не про диалог
  разрешений.
  | тимлид (приёмка 7.9, 08.12.2026) | IMPLEMENTATION_PLAN (7.9); D-P7-8; AGENTS.md:30 (числа из
  конфига); crates/studio-api/src/guard.rs; acp.rs; mcp.rs; endpoints.rs; harness/e2e-phase7.ps1
- 2026-12-08 | Задача 7.10 (контракт клиента + скилл `studio-access`) — решения автора, приняты
  вместе с задачей: (1) Контракт живёт в СКИЛЛЕ, а не в отдельном документе и не в коде:
  агенты находят скиллы стандартным путём, а доки остаются картой, не руководством; копии
  в `docs/` нет — два места разойдутся. (2) Скилл описывает только ВХОДЫ и правила; числа
  (порт, лимиты) и поведение берутся из кода/`Settings` — в скилле нет ни одного числа-правды,
  которое может устареть (порт указан как «из `settings.json`, до cutover 8191»). (3) Скилл
  не `pixel-*` и не `rust-*`: он для ВНЕШНИХ нейронок (клиентов студии), поэтому лежит в том
  же каноне `.agents/skills/` — один механизм junction/skills-gate, новых мест нет.
  (4) `.mcp.json` в примере указывает на `aistudio-rs.exe`, а живой корневой `D:\AI\.mcp.json`
  остаётся C#-exe до cutover: переключение — часть cutover, а не этой задачи (TODO `7.10
  deferred`). (5) Проверка задачи — `skills-gate` в `verify.ps1`: скилл без junction красный;
  живое подключение внешнего клиента — SKIP (железо владельца, SKIP ≠ PASS).
  | тимлид (приёмка 7.10, 08.12.2026) | IMPLEMENTATION_PLAN (7.10); AGENTS.md `D:\AI` (нового
  файла в корне нет); crates/studio-api/src/{mcp,acp,endpoints}.rs; harness/skills-link.ps1
- 2026-12-08 | Фаза 6, задача 6.0 (GPUI-шов) — решения тимлида: **(D-P6-1)** `gpui-kit` —
  единственная новая внешняя зависимость UI-слоя, версия закреплена точно `=0.11.0` в
  `[workspace.dependencies]`. 0.12/0.13 не собираются на stable 1.98: с `gpui-pre` 0.3.15
  upstream зовёт `str::trim_prefix` — он ещё unstable (rust-lang #142312), и `gpui-pre-macros`
  падает с E0658 (проверено сборкой 0.13, потом 0.11 прошла). Поднимать версию — когда API
  стабилизируют либо проект уйдёт на beta/nightly (решение владельца). **(D-P6-2)** фича
  `test-support` включена в ОБЫЧНОЙ зависимости `studio-ui`: без неё элемент не регистрируется для
  `window.find(...)` в headless-тесте, а дублировать вид ради теста — хуже. Риск: feature в release-
  сборке; снять, если вырастет размер exe или появится гейт. **(D-P6-3)** 6.0 — только шов: вкладки
  и оболочка без содержимого; окно-бинарник и субкоманда `aistudio-rs ui` — следующие задачи 6.1+;
  UI читает `ReadFacade` В ПРОЦЕССЕ (без HTTP), поэтому фаза 7 не пререквизит. **(D-P6-4)**
  `studio-theme` остаётся zero-deps: конвертер цвета `gpui_color` живёт в `studio-ui` (граница
  `ui → theme` не разворачивается в `theme → gpui`).
  | тимлид (приёмка 6.0, 08.12.2026) | IMPLEMENTATION_PLAN (Фаза 6); Cargo.toml; crates/studio-ui;
  crates/studio-theme; rust-lang #142312; опыт сборки gpui-kit 0.13 → E0658
- 2026-12-09 | Начальная геометрия окна (1280×800 px) — формально утверждённое исключение из
  правила «числа — только из config»: именованные константы `WINDOW_WIDTH_PX`/`WINDOW_HEIGHT_PX`
  в `crates/studio-ui/src/app.rs`, НЕ в `Settings` и не в токенах темы | владелец (план
  восстановления `D:\AI\docs\TODO_PATH.md`, P0-B.3 — вариант «формально утвердить исключение») |
  размер окна — параметр запуска, а не бизнес-константа и не визуальный токен (в массивы
  `SPACING_STEPS_PX`/`TYPE_SCALE_PX` не входит); значение закреплено тестом
  `window_geometry_is_approved_exception` — смена значения требует обновления этого решения.
  Там же P0-B.2: `studio_ui::run` возвращает типизированный `RunError` вместо `.expect`
  (библиотека не паникует); задача принята как 6.1a «запуск окна», 6.1 «Создать» НЕ завершена
  | IMPLEMENTATION_PLAN (Фаза 6, 6.1a); crates/studio-ui; D:\AI\docs\TODO_PATH.md
- 2026-12-09 | license-поле внутренних крейтов заполнено учётной гипотезой
  `MIT OR Apache-2.0` (Cargo.toml, 8 крейтов; `publish = false` там же) — НЕ решение о
  лицензии проекта: финальная лицензия и LICENSE-файл остаются решением владельца
  фазы 10 (TODO.md «MIT OR Apache-2.0 — гипотеза»); крейты не публикуются, поле нужно
  для гейта cargo-deny (P1.1: исключения не чинят «unlicensed» — крейту нужно поле).
  При смене решения — обновить поле и эту запись | тимлид (приёмка P1.1, 09.12.2026) |
  TODO.md «License проекта»; deny.toml [[licenses.exceptions]] (история); cargo-deny 0.22
  (unlicensed не исключается)
- 2026-12-09 | Задача 6.4 принята как read-only срез вехи B: «Настройки» — строки чисел/путей
  только из модели фасада (`SettingsView`) + `load_warning` дословно, контролов правки НЕТ
  (фасад read-only 6.0b); правка настроек отложена в 6.4b (валидация + атомарное сохранение +
  негативные тесты — требование `TODO_PATH` 6.4 «любая изменяющая настройка…» условно
  выполнено: в срезе изменяемых настроек нет). «Что работает» — честное «нет данных»
  (health требует studio-proc, он вне границы UI; api не зовёт proc — decisions 08.12;
  `/api/health` минимальный — 7.3), не «здоровый» статус; кнопок запуска НЕТ (правило 4).
  Мёртвый `Tab::hint()` (появился от удаления ветки пустого состояния в этом же диффе)
  удалён — MINOR независимого ревью | тимлид (приёмка 6.4, 09.12.2026) |
  `D:\AI\docs\TODO_PATH.md` §4 (веха B, 6.4); crates/studio-ui (settings.rs, health.rs);
  parity-map:17/54 (health «ожидает», вкладки ≠ C#)
- 2026-12-09 | Задача 6.5 раздроблена на атомарные срезы (веха B): 6.5a — клавиатурная
  навигация оболочки (Tab-порядок + Enter/Space для вкладок и переключателя темы) — готова
  (независимое ревью ГОТОВО); 6.5b — роль slider у темы (стрелки/Home/End + AccessKit-значение)
  + reduced-motion (`AnimationsEnabled` + переключатель) + Tab/Shift+Tab-достижимость
  theme-toggle (MINOR-1 ревью 6.5a: прямой Tab не ловит снятие `tab_stop` у темы, Shift+Tab
  харнесс не симулирует — разобраться в этом срезе); 6.5c — визуальная приёмка
  (375/768/1280 × dark/light, DPI, контраст машиной) + ui-qa гейт (≥8/10, скриншоты как
  артефакты) — живое окно, железо владельца (SKIP ≠ PASS). Основание: 6.5 — самая крупная
  задача (30/55 ИИ-часов), часть аппаратно зависима; атомарный срез по протоколу §3 |
  тимлид (приёмка 6.5a, 09.12.2026) | `D:\AI\docs\TODO_PATH.md` §4 (веха B, 6.5);
  crates/studio-ui (lib.rs)

- 2026-12-10 | Воркер очереди (первый срез) — в `studio-api`, не в `studio-media`:
  граница крейтов `api → core+queue+media` (AGENTS.md), `media → core+proc` очередь не видит.
  `Worker::step` — операция ВЛАДЕЛЬЦА (кнопка ▶), автозапуска в демоне нет (правило 4
  `D:\AI\CLAUDE.md`); эндпоинт ▶ и цикл — отдельная задача. Движок — трейт `EngineSink`
  (RPITIT, без `async_trait` и новых зависимостей); VRAM-шлюз берётся воркером до вызова
  движка, освобождается после (C# `finally`, Program.cs:724). Статусы — дословно C#:
  `mark_done_files` (Queue.cs:196–206) / `mark_error` (Queue.cs:106); задача без `BuiltJob`
  получает карточку ошибки, а не висит «ждущей». Телеметрия `app\runs` не портирована —
  записано в known-bugs/TODO, не тихая деградация. | тимлид (срез 10.12.2026) |
  `crates/studio-api/src/worker.rs`, `crates/studio-queue/src/queue.rs`

- 2026-12-12 | Дизайн v6 принят как эталон GPUI: палитра tessl+rust вместо «dusk» (индиго/coral) — токены только в studio-theme (pixel.json → tokens.rs), акцент per-theme в Palette; PillSwitch-треугольник 999px витрины НЕ перенесён (бан радиусов >4px) — квадратный куб; rem-масштаб окна, лоадер-кот, конвейер, 3D и deco не переносятся без отдельной задачи (нужны API картинок/ассеты). Источник: HTML-витрина D:\AI\studio-rs\docs\reviews\design-v6 (v4.3). | владелец (новый HTML UIX) + тимлид | crates/studio-theme/theme/pixel.json, crates/studio-ui/src/lib.rs, DESIGN.md

- 2026-12-12 | Правка настроек (6.4b) узким срезом: только default_count (1–100) и rewrite_mode (auto|local|web|raw) — валидация в core (validate_editable), фасад держит Mutex<Settings> и пишет атомарно ДО замены в памяти; остальные поля read-only (пути производны от ai_root, порт демона занят). Граница ui→api→core(save) не нарушена; api→proc по-прежнему запрещён — живой health отложен инъекцией через cli. | тимлид (разведка recon-next) | crates/studio-core/src/settings.rs, crates/studio-api/src/read.rs, crates/studio-ui/src/lib.rs (settings_screen)

- 2026-12-13 | `random_key` в studio-media принят как есть, без крипто-RNG: реализация
  (crates/studio-media/src/ws.rs:66-79) — `nanos ^ pid` + LCG, crate `rand` не добавляется.
  Контекст: ключи — нонсы протокола на loopback (Sec-WebSocket-Key рукопожатия ws.rs:104,
  маска pong-кадра ws.rs:208, источник энтропии client_id-hex8 в comfy.rs:999-1005), не
  секреты и не токены доступа; C# на тех же местах использует RNG ClientWebSocket —
  отклонение уже помечено UNKNOWN в ws.rs. Последствие: при первом же использовании
  random_key вне loopback/протокольных нонсов (авторизация, подписи, внешние WS) —
  обязателен переход на OS-CSPRNG/`rand` отдельным решением, текущее принятие на такие
  места не распространяется | тимлид (приёмка A7, 13.12.2026) |
  crates/studio-media/src/ws.rs:58-79,104,208; crates/studio-media/src/comfy.rs:997-1005;
  TODO.md (studio-media deferred)
- 2026-12-13 | Формат имён `put_input` принят как есть (паритет C#), параллелизм не
  выделяется отдельным локом: имя `aistudio_{len:x}_{ticks:x}{ext}`
  (crates/studio-media/src/comfy.rs:248-287, Comfy.cs PutInput), тики — 100нс Windows
  (фикс 10.12.2026: subsec_nanos, без секундной потери). Контекст: коллизия возможна
  только при одинаковых длине и mtime в 100нс — в проде конкурентных копирований нет
  (sink под VRAM-шлюзом, одна задача зараз; crates/studio-api/src/engine.rs:99), а
  параллельный put_input с разными mtime покрыт тестом
  put_input_parallel_distinct_mtimes_distinct_names (tests/comfy_client.rs:709).
  Последствие: смена формата имени = отклонение от C# — только новым решением; если
  появится конкурентное копирование из нескольких задач, нужен уникальный суффикс/лок
  в put_input (совпадающее имя при тех же len+ticks = тот же вход, перезапись безвредна) |
  тимлид (приёмка A7, 13.12.2026) | crates/studio-media/src/comfy.rs:241-287;
  crates/studio-media/tests/comfy_client.rs:678-736; CHANGELOG.md (фикс тиков put_input, 10.12.2026)
- 2026-12-13 | Бренд «ais» и доводка окна до витрины v6: видимое имя проекта — «ais»
  (логотип и заголовок окна GPUI, кикеры is / NO. 04, строки CLI/HTTP-ошибок,
  описания MCP/ACP, serverInfo.name ai-studio→ais, имя агента ACP, подпись
  процесса в ps/health). НЕ переименовано осознанно: бинарь istudio-rs.exe
  (ломает START/STOP.bat, verify/e2e, release workflow, .mcp.json корня —
  отдельная координированная миграция по решению владельца) и папка
  workflows\AI Studio в ComfyUI (диск, паритет C# — переименование осиротит
  существующую папку). Fira Code вшит ассетом (VF TTF OFL, ssets/fonts/OFL.txt
  рядом) — до этого токен FONT_FAMILY нигде не применялся. Tab в Textarea
  брифа перевязан экшенами FocusNextField/FocusPrevField (контекст «Input»
  gpui-kit отдаёт Tab в IndentInline редактора). Loader по решению владельца
  не тронут: его дизайн в GPUI каноничен. | владелец (бренд ais, минимум логотип) |
  crates/studio-ui/src/{app,chrome,lib}.rs, crates/studio-ui/assets/fonts/,
  crates/studio-api/src/{acp,engine,health,mcp,read}.rs,
  crates/studio-api/src/http/{client,error}.rs,
  crates/studio-cli/src/{ask,harness,lab,make,selftest}.rs,
  crates/studio-core/src/build_job.rs, crates/studio-proc/src/classify.rs,
  harness/e2e-phase7.ps1, DESIGN.md, CHANGELOG.md
- 2026-12-15 | AIS-10 (plans/08 шаг 1): межпроцессный замок записи `queue.json`/`settings.json` —
  lock-файл `<file>.lock` (PID + время захвата, `create_new`/O_EXCL). Повторный захват занятого
  замка — явная ошибка (`SettingsError::Locked`/`QueueError::Locked`), НЕ тихий no-op
  (правило state-owner: заглушка-но-op запрещена). Протухший замок от
  мёртвого PID — пересоздание с записью в журнал (`data\logs\filelock.log`, append-only).
  Живость PID — `tasklist /FI "PID eq N"` (без новых зависимостей: std живости процесса не даёт,
  windows-sys в чистый домен не тянем); fail-closed — живость проверить не удалось → замок
  считается занятым (явная ошибка безопаснее кражи замка у живого держателя). `write_locked` —
  запись под замком атомарна (write-temp + rename). Фасады settings/queue пишут под замком
  СВОИМИ схемами (с `.bak` — паритет C#); замок — общий примитив. Тесты написаны ДО кода
  (правило владельца «тесты до кода для логики»): (а) два параллельных захвата — второй Busy,
  (б) lock от мёртвого PID пересоздаётся с журналом, (в) запись под замком атомарна. |
  агент (инструкция владельца 13.12 `ses_d94990e50ffe`, обратимо, ждёт подтверждения) |
  crates/studio-core/src/filelock.rs, crates/studio-core/src/settings.rs,
  crates/studio-queue/src/queue.rs, crates/studio-core/tests/filelock.rs,
  crates/studio-queue/tests/filelock.rs
- 2026-12-15 | AIS-10: локальный MR-поток без remote — `harness\mr-train.ps1`: задача = ветка
  `task/<Task>` от master → verify (существующие гейты `harness\verify.ps1`) → merge в master
  (`--no-ff`) + append-only журнал `data\mr-train.jsonl` (задача, ветка, хеши base/head/merge,
  вердикт гейтов green/red/conflict). Без зелёного verify ветка НЕ мержится; грязное дерево
  (отслеживаемые правки) — отказ; существующая ветка задачи — отказ (одна задача — один MR);
  конфликт мержа — мерж отменён, ветка сохранена. Никуда НЕ пушится: у репозитория нет remote,
  а создание remote = пуш — запрещено правилом владельца «не пушить без моего слова» (13.12).
  Журнал: `<aiRoot>\data\mr-train.jsonl` (фолбэк — `<Root>\data\`). Селф-тест потока —
  `harness\mr-train-selftest.ps1` (временный репозиторий, фейковый verify). |
  агент (инструкция владельца 13.12 `ses_d94990e50ffe`, обратимо, ждёт подтверждения) |
  harness/mr-train.ps1
- 2026-12-17 | Название AIS, команды `ais` и `ais-ui`. Уточнение к решению 13.12 —
  актуальные имена бинарников определяют манифесты Cargo. Корень исходников независим
  от каталога данных. Сохраняем совместимость путей, имена крейтов `studio-*`,
  идентификаторы движков и существующие данные | владелец, реализация агента |
  README.md, crates/studio-cli/Cargo.toml, crates/studio-ui/Cargo.toml, harness/verify.ps1
- 2026-12-25 | Канон скиллов AIS — `.agents/skills` в самом репозитории (27 скиллов,
  включая `rust-testing`); без зависимости от внешних папок и сервисов. `.claude/skills/*`
  пересозданы `harness/skills-link.ps1` (27 junction-адаптеров на `.agents/skills/<name>`) |
  агент (правило владельца 25.12.2026: AIS не должен зависеть от сторонних папок) |
  `skills-gate` FAIL (27) до пересоздания; после — PASS
- 2026-12-25 | AIS 2.0, тикеты 0.7–0.8: созданы скелетные крейты `studio-store`,
  `studio-market`, `studio-brief`, `studio-calc`, `studio-installer`, `studio-crypto`
  (пустые `lib.rs`, без зависимостей), workspace members 8 → 14 | агент (план
  `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`) | `cargo check --workspace` exit 0,
  `cargo tree --workspace` ацикличен
- 2026-12-25 | AIS 2.0, тикеты 0.10–0.13: добавлены гейты `manifest-gate`, `vendor-gate`,
  `crypto-gate`, `calc-test-gate`; `$knownGates` и `VERIFY_GATES` 16 → 20; политика
  гейтов в `harness_gates_policy_md` и `harness/README.md` обновлена | агент (план
  `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`) | `verify.ps1 -Only ... -AiRoot D:\AI` exit 0;
  диверсии каждого гейта красные
- 2026-12-25 | Действующие `README.md`, `IMPLEMENTATION_PLAN.md` и `docs/UIX.md` не
  заменяются черновиками AIS 2.0: `routes-gate` читает маркеры `routes-gate:begin/end`
  в `IMPLEMENTATION_PLAN.md:455–459`, а `README-2.0` описывает ещё не реализованные функции;
  черновики — `docs/AIS-2.0-README-2.0.md`, `docs/UIX-2.0.md`,
  `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`, отчёт — `docs/AIS-2.0-REVIEW.md`,
  состояние цикла — `docs/AIS-2.0-LOOP-STATE.md` | агент | `docs/AIS-2.0-REVIEW.md`
- 2026-12-26 | Чистый старт (ROOT): отсутствие `settings.json` отделено от поломки
  сохранённых настроек — `Settings::is_bound` = false (чистый старт): `load` не пишет на
  диск (без stale-rewrite, соседних `.lock`/`.bak`), `ensure_dirs` отказывает
  `SettingsError::Unbound`, `daemon::prepare` отказывает ДО записей в хранилище,
  `open_app` (окно) открывается без `ensure_dirs`/`queue.load` (очередь в памяти пуста).
  Воркер-цикл окна гейтнут привязкой (`run_with_facade`: `claim_queue` создавал
  `data\queue` и `queue.json.worker.lock`); `ais ui` при непривязанном профиль тоже
  открывает окно (фасад из `open_app`, `prepare` — только привязанный); правка из окна
  настроек при непривязанном отклоняется (`apply_settings_edit` — дефолтный settings.json
  пре-коммитил бы AiRoot без выбора папки). Отклонение от C# (Settings.cs:114–121: `Load`
  дописывал файл и создавал каталоги logs/runs) и уточнение решения 2026-12-06, отклонение
  (2) («CLI-стартап ОБЯЗАН вызывать ensure_dirs»): вызов при старте сохранён, но только
  для привязанного профиля. Битый/занятый файл — существующий профиль (дефолты +
  `load_warning` + stale-rewrite как раньше); явный `save()` — акт привязки (но из окна
  настроек до привязки недоступен). selftest CI (ci.yml, release.yml) и локальный
  verify.ps1 обеспечиваются явным временным профилем `target\settings.json` (verify —
  только если файла нет); START.bat — fast-fail пре-чек профиля. Чистый runner/клон
  не создаёт `D:\AI` | Qwen (OpenCode), раунд 1 ROOT | local-plan.md ROOT;
  H state/audits/continuation-26.md:72; независимое ревью раунда (5 дефектов — закрыты);
  тесты — `missing_file_gives_defaults_and_nothing_is_written`,
  `ensure_dirs_refuses_when_unbound`, `prepare_refuses_when_unbound_and_writes_nothing`,
  `open_app_unbound_writes_nothing_and_queue_is_empty`, `settings_edit_refuses_when_unbound`
- 2026-12-26 | ROOT R2.1: акт привязки на уровне ядра — `Settings::bind_root(root)`,
  всё-или-ничего: валидация выбранного корня (абсолютный путь; существует каталог либо
  создаётся — создание части акта; существующий корень пробуется на запись — одноразовый
  файл уникального имени (PID + наносекунды, `create_new` чужое не перезаписывает), сразу
  удаляется) + `ai_root` + `bound=true` + явный `save()` (settings.json — акт разрешён
  непривязанному профилю). При любой ошибке состояние откатывается В ПАМЯТИ
  (`ai_root`/`bound`), в т.ч. сбой save (`SettingsError::Locked`/`Write`/`Serialize`/
  `NoFilePath`); отказ корня — `SettingsError::BindRoot` («что случилось + что сделать»).
  Намеренные исключения на диске: созданный корень при сбое save НЕ удаляется
  (агентское решение, основание: удаление рискованнее — гонка с владельцем/процессами,
  повторная привязка корректна; отмена — зачёркиванием владельцем); протухший/битый
  `settings.json.lock` — журнал замка создаёт `<root>\data\logs\filelock.log` под корнем
  (AIS-10; нормальный путь — только settings.json). Что привязка НАМЕРЕННО НЕ
  делает: не создаёт logs/runs/queue (`ensure_dirs` — гейт привязки), не создаёт
  подпапки AIS\modules/models/workflows/cache (`suggest_layout` + константа
  `AIS_LAYOUT_DIRS` — чистое предложение; имена из контракта (AIS/modules, AIS/models,
  AIS/workflows, AIS/cache), разделитель в коде — обратный слэш (Windows-only
  обоснование — settings.rs:145–149); создание — раунд 2.3 после подтверждения
  владельца), не трогает прочие файлы в корне. Способ
  проверки read-only (Windows): атрибут «только чтение» записи НЕ блокирует — проверка
  по атрибуту была бы ложной, поэтому write-проба; детерминированные тесты: путь-под-
  файлом, путь, занятый файлом, несуществующий диск (буква ищется в рантайме); юнит-тест
  на отказ ACL требует icacls/изменения прав — UNKNOWN (не покрыт). Предложение
  владельцу (в R2.1 НЕ делалось): перенос журнала замка от `ai_root` (сейчас
  `<ai_root>\data\logs\filelock.log` — под новым привязанным корнем; зона AIS-10).
  | Qwen (OpenCode),
  ROOT раунд 2.1 | local-plan.md:37 (контракт ROOT); решение 26.12 (чистый старт,
  ensure_dirs вынесен из load — 06.12 отклонение (2)); тесты —
  `bind_root_sets_root_bound_and_writes_settings`, `bind_not_called_writes_nothing`,
  `bind_root_rejects_relative_path`,
  `bind_root_rejects_unavailable_roots_without_partial_writes`,
  `bind_root_rolls_back_when_save_fails`, `bind_root_leaves_created_root_on_save_failure`,
  `bind_root_preserves_foreign_files`,
  `bind_root_creates_lock_journal_under_root_on_stale_lock`,
  `suggest_layout_is_pure_relative_paths`,
  `bind_root_creates_nothing_beyond_profile_file`; проверка мутацией: снятие отката и
  создание подпапок в bind — 3 красных (тесты не пустые)
- 2026-12-26 | ROOT R2.2: детект недоступности хранилища привязанного профиля —
  `Settings::storage_status() -> StorageStatus` (Unbound / Available /
  Unavailable{reason, hint}) + `Settings::reconnect_hint() -> Option<String>`
  («что сделать» для UI раунда 2.3). Сценарий — смена буквы диска
  (`ai_root=D:\AI`, диск D: пропал/переименован): три состояния различимы,
  «привязки нет» ≠ «хранилище пропало». Детект — read-only stat корня
  (`fs::metadata`): НИКАКИХ записей (write-пробы в детекте нет — она мутация;
  read-only-корень для UI-гейта — отдельный шаг раунда 2.3); поведение `load()`
  не меняется (load не падает и не пишет от состояния корня); при Unavailable
  привязка НЕ сломана (`is_bound=true`, `ai_root` прежний). Переподключение —
  повторный `bind_root` на новом корне (семантика R2.1 не менялась): после
  Unavailable bind_root корректен, settings.json перезаписан новым AiRoot.
  Форма API — enum с reason+hint (структурно для UI), `reconnect_hint` —
  строковая подсказка. `StorageStatus` НЕ реэкспортирован в lib.rs — прецедент
  R2.1 (`AIS_LAYOUT_DIRS`/`suggest_layout` тоже не реэкспортированы): путь
  `studio_core::settings::StorageStatus`. В R2.2 НЕ делалось: UI-поток
  переподключения (раунд 2.3), portable.txt (раунд 2.4), перенос журнала замка
  filelock от `ai_root` (AIS-10 — предложение владельцу, решение R2.1),
  live-перенос хранилища (MIGRATE-тема). | Qwen (OpenCode),
  ROOT раунд 2.2 | local-plan.md ROOT (контракт: «при смене буквы диска
  предложить переподключение»); решение 26.12 (чистый старт; R2.1 `bind_root`);
  тесты — `storage_status_available_for_bound_profile_with_live_root`,
  `storage_status_unavailable_when_root_lost` (пропавший корень; буква диска
  ищется в рантайме C..Z — как в R2.1; путь, занятый файлом),
  `storage_status_unbound_is_distinct_from_unavailable`,
  `reconnect_bind_root_after_unavailable_storage`,
  `storage_status_detects_without_writes` (отрицательный пин: снимок записей
  до/после детекта на всех трёх состояниях)
- 2026-12-26 | ROOT R2.3: UI выбора папки + диалог переподключения — экран
  `storage_gate` (studio-ui) ЗАМЕНЯЕТ основной каркас окна, пока хранилище
  недоступно (Unbound/Unavailable, R2.2): «что случилось» + «что сделать» +
  ввод пути; Unbound — «Привязать», Unavailable — «Переподключить» (reason и
  hint дословно из `StorageStatus`). Акт привязки — фасад
  `ReadFacade::bind_storage_root(root)`: мутация settings ПОД замком фасада
  (`Settings::bind_root` под замком; всё-или-ничего R2.1); отказ BindRoot —
  дословно в статус-строку, состояние не меняется, повтор возможен. После
  привязки чистого старта — шаг предложения раскладки (`suggest_layout`:
  четыре относительных пути `AIS\modules/models/workflows/cache` дословно из
  ядра); создание подпапок — ТОЛЬКО по явному подтверждению владельца
  («Создать папки»/Enter → фасад `create_layout_dirs`: только четыре папки
  AIS\*, чужие файлы в корне целы, повтор идемпотентен, непривязанный профиль
  отклоняется); «Пропустить»/Esc — создание без записей. Переподключение
  (Unavailable) после привязки сразу возвращает основной Shell: раскладка
  восстановленного хранилища своя, повторное предложение — шум. Отмена
  (Esc/«Отмена»): экран остаётся, ввод очищен, записей нет. Клавиатура:
  фокус на ввод пути с первого кадра, Tab-цепочка ввод→привязка→отмена;
  переход на шаг раскладки фокусит первую кнопку («Создать папки») — иначе
  висячий фокус удалённого поля ломает Tab-цепочку шага. Enter привязывает/
  создаёт папки ТОЛЬКО при фокусе не на кнопке гейта (`focused_key` = None):
  кнопки gpui-kit активируются key-up, и безусловный key-down дублировал бы
  действие («Пропустить»+Enter создавал папки вопреки пропуску, «Отмена»+
  Enter привязывал) — фикс двойного Enter (ревью R2.3). Старт-операции
  (`ensure_dirs` + `queue.load`)
  после привязки в текущей сессии НАМЕРЕННО не выполняются: путь queue.json
  у экземпляра очереди зафиксирован при сборке фасада (`open_app` — настройки
  ДО привязки; у `JobQueue` нет сеттера пути) — `queue.load` писал бы в
  прежний корень (для чистого старта — дефолтный `D:\AI`, мимо выбора); полное
  восстановление фасада (очередь, рецепты, `ensure_dirs`) и воркер-цикл
  (гейтнут `is_bound` при старте `run_with_facade`; `claim_queue` взял бы лок
  по старому пути) — при следующем запуске. Честный остаток: постановка в
  очередь В СЕССИИ после привязки/переподключения пишет в прежний путь
  queue.json (путь фиксирован при сборке фасада ДО привязки) — сирота мимо
  выбора (для чистого старта `D:\AI\data\queue\queue.json` + журнал замка в
  `D:\AI\data\logs`; при следующем запуске `open_app` читает очередь из
  НОВОГО корня — задача потеряна) — или отклоняется `Err` при переподключении
  (save падает на потерянном пути); исполнение и восстановление очереди — со
  следующего запуска. Отложение осознанное: пересборка фасада/очереди/воркера
  в сессии — другой масштаб (вынесено в `known-bugs`).
  `StorageStatus`/`suggest_layout`/`AIS_LAYOUT_DIRS` НЕ реэкспортированы в
  lib.rs studio-api — прецедент R2.1/R2.2: studio-ui использует путь
  `studio_core::settings::*` напрямую (граница ui→core+theme+api, зависимость
  есть); facade-методы аддитивны. Анимаций нет (правило 5 — сборка
  pixel-motion только после выбора владельца). Нативного диалога выбора
  папки у gpui-kit нет — поле+валидация (нативный диалог — вне среза).
  Read-only корень (ACL) в юнит-тестах не покрыт — как в R2.1: требует
  icacls/изменения прав, UNKNOWN. | Qwen (OpenCode),
  ROOT раунд 2.3 | local-plan.md ROOT (контракт: «Чистый AIS открывается без
  моделей… До выбора функции и папки никаких записей в хранилище», «при смене
  буквы диска предложить переподключение»); решения 26.12 (чистый старт),
  R2.1 (`bind_root`, `suggest_layout`), R2.2 (`storage_status`);
  gpui-kit-design-guides (ошибка: что случилось + как восстановиться;
  кнопка — результат, не жест)
  тесты — `bind_storage_root_binds_selected_folder`,
  `bind_storage_root_reject_is_verbatim_and_writes_nothing`,
  `bind_storage_root_reconnects_unavailable_storage`,
  `create_layout_dirs_only_four_and_foreign_intact` (studio-api);
  `storage_gate_unbound_replaces_main_frame`,
  `storage_gate_cancel_keeps_screen_and_writes_nothing`,
  `storage_gate_bind_error_verbatim_and_retry`,
  `storage_gate_bind_file_occupied_verbatim`,
  `storage_gate_bind_success_layout_offer_then_skip`,
  `storage_gate_create_dirs_explicit_and_foreign_intact`,
  `storage_gate_unavailable_shows_reason_and_reconnects`,
  `storage_gate_widths_and_themes` (375/768/1280 px, тёмная и светлая),
  `storage_gate_keyboard_tab_chain_and_enter`; регрессия фикса двойного Enter
  (ревью R2.3): различители бага — красные на unfixed-коде (мутация подтверждена):
  `storage_gate_enter_on_skip_button_does_not_create_dirs`,
  `storage_gate_enter_on_cancel_button_does_not_bind`;
  `storage_gate_enter_on_bind_button_binds_once_and_shows_layout`,
  `storage_gate_enter_on_input_binds` — поведенческие guard'ы (зелены до и после
  фикса, не различители; оговорка в комментариях ui.rs) (studio-ui headless)
- 2026-12-26 | ROOT R2.4: детект портативного режима + репетиция переноса +
  микрофикс фокуса storage_gate. (1) Маркер: `portable_marker_present(exe_dir)`
  (studio-core settings.rs, константа `PORTABLE_MARKER = "portable.txt"`) —
  read-only stat файла в КАТАЛОГЕ exe. Положение — каталог exe (мастер-промт
  RUST-STUDIO-ПРОМПТ.md:162 «рядом с exe, как у StreamTube»; приёмка :275 «копия
  exe в чистую папку + portable.txt»); идиома exe→родитель (`default_settings_path`
  в studio-api, паритет C# `AppContext.BaseDirectory\..`) — для settings.json,
  НЕ положение маркера. Режим НЕ выводится из существования `data\` (решение
  владельца 2026-12-05; пин-тесты). Ядро про `current_exe` не знает — каталог
  exe передаёт вызывающая сторона. Что НЕ делает: поведение settings/data от
  маркера НЕ меняется (исполнение — после решения владельца по развилке
  locations, см. запись ниже); каталог с именем маркера маркером не считается
  (`is_file`). CLI-флаг `--portable` ОТЛОЖЕН (решение агента): в R2.4 у флага
  нет потребителя (портативное поведение — после решения владельца), флаг-
  no-op, молча принимаемый и игнорируемый, хуже отсутствия; идиома
  `parse_invocation` — пер-командные варианты (enum `Invocation`), глобальный
  флаг потребовал бы правки всех вариантов и всех существующих тестов
  (раздувание диффа); после решения владельца вписывается тривиально
  (маркер ∥ флаг — одна точка решения в main). (2) Репетиция переноса
  (контракт ROOT: «проверить ... перенос ... на временных корнях»): юнит-тест
  ядра — bind к корню X (temp) с данными (recipes.json + projects.json в
  `X\data`) → симуляция переноса: `fs::rename` X→X2 внутри ОДНОГО temp-каталога
  (один том; Windows: rename каталога на том же томе атомарен, данные НЕ
  копируются — честная имитация «папку перенесли»; копирование+удаление и
  переименование родительского каталога — запасные способы, не понадобились:
  rename внутри temp устойчив) → `storage_status` старого пути → Unavailable
  (привязка не сломана: `is_bound=true`, `ai_root` прежний — семантика R2.2 не
  менялась) → `bind_root(X2)` → Available; данные читаются из нового корня
  (`data_dir` = X2\data, рецепты и реестр парсятся доменом), чужие файлы в
  родителе целы, старый путь пропал; профиль на диске — новый AiRoot (перенос
  переживает перезапуск). Тесты не мутируют D:\AI и живые пути (только
  temp_dir). (3) Микрофикс фокуса (остаток ревью R2.3): при закрытии
  storage_gate → основной Shell («Пропустить», «Создать папки», Esc-пропуск
  шага раскладки; переподключение Unavailable при успехе привязки) фокус НЕ
  висит на удалённой кнопке гейта — хелпер `focus_section_after_gate`: вкладка
  текущего раздела тем же приёмом, что Ctrl+цифра (`on_key`) и закрытие
  палитры (`close_palette`): `tab_focus[index].focus`. Порядок клика gpui:
  фокус на кнопке — mouse-down, `on_click` — mouse-up, явный фокус в
  обработчике побеждает (проверено headless). Сигнатуры `storage_skip` /
  `storage_create_dirs` получили `&mut Window` (вызовы: `on_key`, кнопки
  гейта, `storage_cancel`); семантика привязки/создания/пропуска НЕ менялась.
  Анимаций нет. | Qwen (OpenCode), ROOT раунд 2.4 | local-plan.md ROOT
  (контракт: «...перенос... на временных корнях»); решение владельца
  2026-12-05 (маркер portable.txt; из data\ не выводить); мастер-промт
  RUST-STUDIO-ПРОМПТ.md:162/275; тесты —
  `portable_marker_position_is_exe_dir`, `portable_mode_not_inferred_from_data_dir`,
  `storage_move_rehearsal_renames_root_and_rebinds` (studio-core);
  `storage_gate_skip_focuses_frame_tab_and_tab_chain_works`,
  `storage_gate_create_dirs_focuses_frame_tab`,
  `storage_gate_reconnect_focuses_frame_tab` (studio-ui headless);
  различители подтверждены мутацией: no-op хелпера фокуса — 3 красных
  (фокус висел на удалённой кнопке: `Some(false)`); `exists()` + вывод из
  `data\` — 2 красных (каталог-маркер засчитан; вывод из data\)
- 2026-12-26 | ВОПРОС ВЛАДЕЛЬЦУ (развилка R2.4 locations — НЕ реализовано):
  где живут данные. Мастер-промт RUST-STUDIO-ПРОМПТ.md:162: «Настройки/очередь/
  логи: по умолчанию `%APPDATA%\ai-studio-rs\`; портативный режим: `data\`
  рядом с exe». ТЕКУЩИЙ порт и C#-паритет: settings.json относительно exe
  (`default_settings_path`: exe→родитель; паритет C# Settings.cs:89–91), AiRoot —
  отдельный корень из настроек (дефолт D:\AI), `data_dir` = AiRoot\data.
  Опции (цены кратко): (A) оставить как есть — portable-маркер только детект
  (нулевая цена; пункт приёмки :275 «data\ создан рядом с exe» остаётся
  открытым — портативность не выполняется); (B) `%APPDATA%` по умолчанию для
  settings вне portable — ломается паритет C# (settings.json рядом с exe) и
  существующие профили (не читаются: нужна миграция профилей или двойное
  чтение); (C) `data\` рядом с exe при маркере — конфликтует с AiRoot-
  архитектурой (`data_dir`/output/ComfyUI/tts-venv/журнал замка — всё производно
  от AiRoot): потребовал бы MIGRATE или двух режимов путей + раздельных тестов.
  Решение владельца, не агента: до решения R2.4 реализует только детект
  (маркер ∥ флаг), исполнение — отдельный раунд. | Qwen (OpenCode),
  ROOT раунд 2.4 | мастер-промт:162/275; read.rs `default_settings_path`;
 decisions 2026-12-05 (маркер); R2.1–R2.3 (AiRoot, bind_root)
- 2026-12-26 | PACK.1: место каталога комплектов — `studio-market` (scoped-
  правило: «каталог плагинов»; файлы тикета 7.1 `crates/studio-market/src/catalog.rs`
  + `docs/catalog-format.md` — файла не существовало, PACK.1 стал его дизайн-
  входом). Формат: JSON, `catalog_version: 1`, неизвестные поля игнорируются
  (forward-compat, прецедент BLK-5 README-2.0:147). Встроенные данные —
  `crates/studio-market/data/catalog.json` (файл репозитория; crypto-упаковка —
  8.1); рантайм-офлайн-кэш — `<AiRoot>\data\` (прецедент `data\models.json`,
  settings.rs:591–595), реализация 7.1; НЕ `models\` (каталог — метаданные, не
  веса; `models\` занимает инсталлятор 4.6). Версия комплекта — строгий semver
  (сравнение нужно 7.3: обновление/откат/old-versions-rot); версия компонента —
  строка upstream (именование моделей «large-v3»/«12Hz-1.7B» не semver —
  вынужденный semver был бы ложью); неизвестное — литерал `unknown`, `null` —
  ошибка разбора (`Measure<T>`, ручные serde-импл: untagged-enum дал бы null).
  «Без личных путей»: гейт загрузчика (`CatalogError::PersonalPath`, паттерны
  `[A-Za-z]:\\` и `C:\Users`; UNC не блокируется) + файловый тест (мутация
  подтверждена: путь в данных → тест красный, файл восстановлен хеш-в-хеш).
  LicenseOk загрузчик НЕ применяет — это гейт 7.2 (`checks.rs`, ДО скачивания):
  каталог вправе перечислять заблокированные лицензии и честное `unknown`
  (лицензия Ollama в docs не доказана). Кандидаты — 8 связок из доказательств
  репозитория (recipes.json, мастер-промт:26, examples/motion-ru, settings.rs):
  фото FLUX.2 klein 4B и Z-Image Turbo, видео LTX-2.5 22B NVFP4 (функция
  `Videos` по recipes.json:73 — в задаче-контексте был сгруппирован с 3D,
  каталог следует доказательству), 3D Pixal3D/TRELLIS.2 + Blender 5.2.2,
  озвучка Qwen3-TTS и Chatterbox (статус absent-now: tts-venv/tts-chatterbox
  отсутствуют на диске, deferred.md:6–32, selftest-FAIL зафиксирован), музыка
  ACE-Step 1.5 Turbo, LLM Ollama + gemma4:12b (дефолт llm_model settings.rs:527).
  Размеры/хеши/источники не доказаны → `unknown` (числа не выдуманы).
  Инвентаризация — `docs/PACK-INVENTORY.md` (верхний слой D:\AI, только имена,
  contents не читался; MIGRATE-тема НЕ решалась — отдельная строка H-плана).
  Открыто PACK.2: подбор совместимых альтернатив + причины отказа + 5 сценариев
  (слабый GPU, CPU, неизвестное железо, офлайн, нехватка места); схема их
  допускает — поля GPU/VRAM/RAM/место/ОС обязательны у компонента. Тесты:
  studio-market 24 (18 юнит + 6 данных), clippy -D warnings exit 0; verify.ps1
  не запускался (красный selftest — среда, deferred.md).
  Ревью R1 (5 находок) — исправлено тем же заходом: (1) КРИТ `.gitignore`:5
  правило `data/` молча игнорировало `crates/studio-market/data/catalog.json`
  (`git add -A` терял data-payload; на чистом клоне/CI падал бы
  `tests/catalog_data.rs`) — добавлено исключение `!crates/studio-market/data/`
  (тот же паттерн, что у studio-core/tests/data и studio-crypto/data);
  доказательство: `git check-ignore -v` → exit 1, `git status -uall` видит файл.
  (2) Из имени ACE-Step удалено «папка songs» — деталь НЕ доказана в
  репозитории (единственное вхождение — сам catalog.json; README.md:28 —
  checkpoints): каталог продаёт честность данных, непроверенного в данных нет.
  (3) `CatalogError::BadFunction` УДАЛЁН (мёртвый вариант: неизвестная строка
  function отклоняется serde на разборе → Parse; doc обещал поведение, которого
  не происходило). Решение «удалить, а не пре-валидировать»: пре-валидация
  String→Kind потребовала бы промежуточного представления и дала бы только
  kit-id в контексте, а сообщение serde исчерпывающее («unknown variant ...
  expected one of Images/Videos/Audio/3d/Text»); поведение зафиксировано
  тестом `unknown_function_is_a_parse_error`. (4) semver-guard: ведущие нули
  отвергаются (паттерн `^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$`) —
  заявление «строгий semver» в decisions/catalog-format стало истиной
  (semver.org: numeric identifiers без ведущих нулей; запатченный «01.0.0»
  уронил бы парсер сравнения версий 7.3); тест `rejects_non_semver_kit_version`
  расширен cases «01.2.3»/«007.0.0», мутация (старый `^\d+\.\d+\.\d+$`) —
  тест краснел, код возвращён. (5) `Catalog.updated`: проверка непустоты
  (новый вариант `EmptyCatalogField`) + скан «без личных путей» (паттерны
  `[A-Za-z]:\\`/`C:\Users`) — обещание §8 «личные пути в любой строке» стало
  истиной; тест `updated_field_is_scanned_and_required`, мутация (снятые
  проверки) — тест краснел, код возвращён. Итог: studio-market 26 тестов
  (20 юнит + 6 данных), fmt/clippy -D warnings exit 0. | H-план PACK +
  диспатч 26.12 (PACK.1); scoped AGENTS.md studio-market;
  AIS-2.0-IMPLEMENTATION-PLAN-2.0.md:871–880; AIS-2.0-README-2.0.md:113–147;
  deferred.md:6–32 | исполнитель PACK.1 (OpenCode)
- 2026-12-26 | PACK.2: движок подбора совместимых комплектов — модуль
  `selection.rs` в `studio-market` (Новый крейт НЕ оправдан: подбор работает
  над данными каталога и `Kind` studio-core — scoped-правило «каталог плагинов»
  покрывает; имя по области — selection). Форма профиля: `HardwareProfile` —
  `platform: String` (ОБЯЗАТЕЛЬНА, сверяется с `platforms` компонентов),
  `vram_gb`/`ram_gb`/`free_disk_gb`: `Measure<f64>` (неизвестное ≠ ноль:
  неизвестное НЕ отвергает, а помечает dimension непроверенной), `online: bool`.
  Вердикты: `Rejected` (жёсткие провалы: ОС не совпадает; X<Y по числам
  профиля и каталога; offline×absent-now — причины НЕПУСТЫе, человекочитаемые,
  с числами) / `Unknown` (жёстких провалов нет, но dimension профиля
  неизвестна — комплект НЕ отвергнут и НЕ рекомендован; `unverified` — какие
  измерения не проверены) / `Compatible` (всё проверено; `alternatives` —
  другие совместимые комплекты той же функции с характеристиками; `notes` —
  честные оговорки). Агрегация требований: VRAM — пик по очереди (модели
  грузятся по очереди, VRAM-мьютекс AGENTS.md корня:29); место на диске —
  сумма известного (файлы сосуществуют, нижняя оценка); RAM — максимум.
  Неизвестное на стороне КАТАЛОГА → оговорка (не блокирует Compatible);
  неизвестное на стороне ПРОФИЛЯ → unverified (вердикт Unknown).
  Решение absent-now×offline: ОТКАЗ (скачать при online=false нельзя) —
  статус absent-now означает «компонент сейчас отсутствует локально»;
  absent-now×online: НЕ отказ (загрузка при установке), статус честно виден
  в оговорках вердикта; `verified-before` («проверена ранее») — локальное
  присутствие предполагается (в задаче-контракте именовалось «checked» —
  маппинг зафиксирован здесь). CPU-only имеют два выражения: VRAM неизвестен
  → GPU-комплекты не рекомендованы (Unknown с VRAM в unverified); VRAM = 0
  (GPU отсутствует) → отказ с числами (0 < требование). «Неизвестное железо»
  (все dimension неизвестны) → Unknown по каждому комплекту со списком
  неизвестных полей — тихо не отвергает и не рекомендует. Мутации ×4
  (каждая подтверждена красным СООТВЕТСТВУЮЩИХ тестов на unfixed-коде, код
  возвращён): M1 unknown→проход — unknown_hardware + cpu_only; M2
  offline-отказ снят — offline; M3 альтернативы пусты — alternatives; M4
  числовой guard снят — cpu_only + disk + alternatives + offline (4 из 8;
  weak_gpu/platform_mismatch/every_rejection/unknown_hardware при M4
  остаются зелёными — инварианты, не мутационные цели; расхождение 3-vs-4
  сверено повторным прогоном: 4 FAILED поимённо). Ревью R2 (2 находки, обе
  тестовые): комментарий о мутациях приведён в соответствие факту (было
  «каждый тест красен» — завышение; ссылка на отсутствующий «отчёт PACK.2»
  убрана, ссылка на decisions.md); альтернативы запинены сильнее —
  само-исключение (`a.kit_id != id`) и невакуумная изоляция функции
  (flux2-альтернативы не содержат ltx25 при непустом фото-списке);
  мутации фиксов: (i) снят `!= kit_id` — само-исключение красное;
  (ii) снят фильтр `k.function == function` — изоляция красная; код
  возвращён. Тесты: 8 новых
  (5 сценариев контракта: weak_gpu/cpu_only/unknown_hardware/offline/disk +
  alternatives + причины-инвариант + ОС). Численный сценарий места — на
  фикстуре (100 ГБ): в реальном каталоге нет доказанных disk_gb/RAM
  (PACK-INVENTORY.md «Размеры... не доказаны НИГДЕ») — данные НЕ менялись
  (граница PACK.2), движок готов к заполненным размерам без правок кода.
  Отложено: UI-рендеринг «показать» (отдельный раунд, UIX не тронут);
  7.1 источники/офлайн-кэш; 7.2 LicenseOk; размеры/хеши каталога (куратор). |
  H-план PACK + диспатч 26.12 (PACK.2); scoped AGENTS.md studio-market;
  AGENTS.md корня:29 (VRAM-мьютекс); PACK.1 (схема/Measure/status) |
  исполнитель PACK.2 (OpenCode)
- 2026-12-26 | PHOTO.1: ядро установки — библиотека `studio-installer` (файлы
  по плану 4.5/4.6: `download.rs`, `verify.rs`, `place.rs` + добавленные
  `plan.rs` (разрешение и план) и `install.rs` (пайплайн); `queue.rs` и
  `unpack.rs` ОТЛОЖЕНЫ). H-план PHOTO: «Выбрать папку, показать состав и
  объём, подтвердить, получить только зависимости фото…». Решения: (1)
  граница каталога — installer НЕ зависит от `studio-market` (dep-graph:
  installer → core; ребро market → installer зарезервировано 7.3 — installer
  → market дало бы цикл); каталог читается как ДАННЫЕ, проекция `plan.rs`
  (`CatalogData`): только поля установки; правила PACK.1 дублируются минимально
  (неизвестное — литерал `unknown`, null — ошибка разбора; sha256 — 64 hex или
  unknown), полная валидация — работа market. (2) «Только зависимости фото»:
  в план входят компоненты ОДНОЙ функции; `requires` на комплект другой
  функции — ошибка данных (`CrossFunctionDependency`), а не молчаливое
  включение; порядок: комплекты `requires` раньше, компоненты топологически
  по `depends_on` (цикл — честная ошибка: валидатор market циклы не отвергает).
  (3) Объём: `total_size_bytes` — `Some` только если размеры известны У ВСЕХ
  (частичная сумма не заявляется как итог — UI не покажет нижнюю оценку как
  «объём»; контраст с `disk_sum` PACK.2 — та для отказа по совместимости, не
  для показа); `unknown_size_ids` — оговорка покомпонентно; у реальных
  кандидатов объём/хеш — честное unknown (PACK-INVENTORY: не доказаны НИГДЕ).
  (4) Политика неизвестного хеша: движок хеш НЕ выдумывает и НЕ молча
  пропускает — verify возвращает `HashStatus::Unknown`/`SizeStatus::Unknown`,
  установка продолжается, результат несёт честный флаг (UI PHOTO.2 обязан
  показать «хеш не проверен: неизвестен»); известный хеш — строго: mismatch →
  ошибка → ретрай. (5) Лимит ретраев — `MAX_VERIFY_RETRIES=3`: единственный
  документированный лимит в объёме инсталлятора (план 4.6 «≤ 3 ретрая, потом
  удаление с логом»); примён к битому файлу: до 3 циклов «выборка+проверка»;
  РЕТРАЙ = ПОВТОРНАЯ выборка источника с нуля — partial при mismatch
  удаляется с логом installers-clean (продолжение докачки битых данных
  бессмысленно: та же проверка повторилась бы, исправленный источник между
  попытками не помог бы — ревью PHOTO.1 находка 1), затем partial удаляется
  с логом; причина `Failed` собирается ПО ФАКТУ — `RemoveOutcome` (удалён /
  уже чисто / не удалён), «удалён с логом» не должно противоречить журналу
  (находка 2); инфраструктурная ошибка (размещение/каталог) не теряет
  накопленный журнал чистки: записи записываются на диск ДО передачи ошибки
  (находка 4).
  Журнал чистки — `CleanupLog` →
  `<data>\installers-clean.log`. (6) Семантика отмены (единая политика
  UIX-2.0.md §8.5:660–661): отмена на шаге «Скачивание» — partial СОХРАНЁН для
  докачки (`Cancelled` с путём; отмена до компонента файл не трогает); отмена
  на остальных шагах — откат компонента + чистка временных файлов с логом;
  уже размещённые компоненты НЕ удаляются (валидная установка). Провал
  компонента останавливает комплект: остаток плана не начинается (зависимые
  проваленного ставиться нечему). (7) Докачка: partial продолжается с его
  длины (не с нуля; canary-тест); partial больше источника — мусор: удалён и
  выборка заново. (8) Размещение: `models\` (план 4.6; PACK.1 «`models\`
  занимает инсталлятор 4.6»), `plugins\` (README-2.0:106); корни выдаёт
  вызывающая сторона (`InstallDirs`) — библиотека раскладку AiRoot/выбранного
  корня не решает; движки/скрипты — многофайловые компоненты, распаковка 4.6
  (отложена): честный Failed, а не «куда-то положили»; атомарность = rename
  (один том; межтомовый перенос — честная ошибка, молчаливый copy+delete не
  атомарное подключение). (9) Идемпотентность «повтор без дублей»: цель
  занята — `AlreadyInstalled` (пропуск честно; замена с версиями — 7.3/8.4),
  неиспользованный partial убирается с логом. (10) Точка вставки `LicenseOk`
  (план :884 «ДО скачивания и запуска»): начало `install_component` — ДО
  первого вызова `fetch_to_partial`; сам гейт НЕ реализован (тикет 7.2,
  `checks.rs`); проекция `plan` лицензию не несёт (механике установки не
  нужна). (11) `queue.rs` отложен: контракт строки PHOTO очереди не требует
  (перечислены: временная загрузка, хеш, атомарное подключение, отмена,
  докачка, битый файл, повтор без дублей, тестовый локальный источник);
  `studio-queue` не тронут («сирота очереди» — не зона раунда). `unpack.rs`
  отложен: фото-кандидаты однофайловые. (12) Имя файла компонента = его id в
  каталоге (поля каталога имени файла НЕ содержат — вопрос conductora'у;
  реальные источники URL — решение куратора 7.x). Сетевых скачиваний нет
  (граница раунда): источник — локальный каталог (фикстуры/тест). Тесты: 46
  (28 юнит + 18 интеграционных `tests/photo_scenario.rs`, имена — по пунктам
  контракта; реальный каталог — для «только зависимости фото» и честного
  unknown, фикстуры — для чисел и сценариев); мутации M1–M7 подтверждены
  красным СООТВЕТСТВУЮЩИХ тестов на unfixed-коде, код возвращён (M1 докачка
  с нуля — 4 теста; M2 дубль размещения — 2; M3 unknown-хеш как «проверен» —
  2; M4 отмена без partial — 1; M5 проверка функции снята — 1; M6 частичная
  сумма заявлена — 2; M7 чистка после ретраев снята — 2). Ревью PHOTO.1
  (вердикт «нужны правки (4)»: 2 СУЩ + 2 МЕЛ) — исправлено тем же заходом;
  ревью-мутации M-R1–M-R4 (находки 1–4) — каждая красным СООТВЕТСТВУЮЩИХ
  тестов на unfixed-коде, код возвращён: M-R1 ретрай без перечитывания
  источника — `retry_rereads_source_after_corrupt_partial`; M-R2 «всегда
  удалён с логом» — `missing_source_failed_reason_matches_facts`; M-R3
  отмена внутри цикла копирования —
  `cancel_mid_copy_keeps_partial_and_resumes` (детерминированный хук
  `on_chunk` в `fetch_to_partial`; ветка входа честно названа
  `cancel_at_download_entry_keeps_partial_for_resume`); M-R4 передача
  ошибки до записи журнала — `cleanup_log_persisted_before_place_error`);
  fmt/clippy
  -D warnings/test/check --workspace exit 0; в крейте 0 строк с буквами
  дисков (vendor-gate baseline не растёт); verify.ps1 НЕ запускался
  (selftest-гейт красный по среде — docs/deferred.md, D:\AI\tts-venv
  отсутствует; не гонялся и не ослаблялся по диспатчу). | H-план PHOTO +
  диспатч 26.12 (PHOTO.1); scoped AGENTS.md studio-installer;
  AIS-2.0-IMPLEMENTATION-PLAN-2.0.md:631–652 (4.5/4.6), :884 (7.2 — точка
  вставки); UIX-2.0.md §8.5:650–662 (отмена/partial); PACK.1 (схема/Measure/
  статусы), PACK.2 (агрегация VRAM/место) | исполнитель PHOTO.1 (OpenCode)
- 2026-12-27 | PHOTO.2: UI-поток «фото» + приёмка после перезапуска.
  studio-ui: чистый модуль `photo_install.rs` (текст/структура без I/O и gpui —
  прецедент `storage_gate` R2.3) + вид `Shell::photo_install_block` на вкладке
  «Создать» — ПОД формой и панелью харнеса (UIX §4.1:356 «Нужно скачать» —
  панель на «Создать»; место: форма, submit и кнопки харнеса «Собрать»/
  «Записать» стоят на границе вьюпорта — прежние тесты целы, вьюпорт не
  сдвигаем). Решения: (1) Выбор папки установки — AiRoot: папка выбрана на
  экране хранилища (ROOT R2.3: «до выбора функции и папки никаких записей»;
  повторный выбор в панели — второй источник истины); панель показывает
  разрешённые пути `AIS\models` / `AIS\plugins` (корни выдаёт вызывающая
  сторона — PHOTO.1 (8)). Источник — папка из ввода панели (PHOTO.1: только
  локальный источник; сеть — куратор 7.x). (2) Состав и объём: фасад
  `catalog_json` (`<AiRoot>\data\catalog.json` — прецедент `docs_list`;
  `api → installer` НЕ добавлено: фасад возвращает сырой JSON, проекцию
  `CatalogData` строит UI) → `plan_for_kit`; неизвестное честно: «размер
  неизвестен», «хеш не проверен: неизвестен» (решение conductora'а: UI обязан
  показать), «Итог неизвестен» + `unknown_size_ids` (частичная сумма не
  заявляется — PHOTO.1 (3)); имя комплекта: в проекции поля `name` нет —
  показывается id дословно (поле в ядро ради показа не добавляется). (3)
  Подтверждение явное: «Установить» без состава — честный отказ «Сначала
  «Показать состав»» (без случайного запуска). (4) Прогресс: additive
  `InstallRequest::on_chunk` (решение conductora'а: хук `on_chunk` принят
  именно под UI-прогресс — боевой код передаёт хук из UI; `install_component`
  прокидывает его в `fetch_to_partial`); значение — в состояние панели
  («Выбрано из источника: N байт (последняя выборка)»; смещение каждого
  компонента начинается с нуля — подпись честна). Выборка синхронна
  (локальный источник): live-перерисовка кадра внутри выборки невозможна
  (однопоточный цикл событий) — асинхронная очередь тикет 4.5, задокументировано.
  (5) Результат честен: успех / `Failed` с причиной / флаг «хеш не проверен»
  (`HashStatus::Unknown`) / ошибка размещения дословно (`InstallError::Place` —
  ветка `PlaceError::Move`: политика одного тома — открытый вопрос владельца) /
  `AlreadyInstalled` (повтор без дублей); движок — честный `Failed`
  (размещение типа не определено, распаковка 4.6 отложена) — UI не маскирует.
  (6) Приёмка после перезапуска (headless): «перезапуск» — свежий Shell/
  состояние с диска (новый фасад из того же settings.json); семантика conductora'а
  в раунде — ранняя проверка цели (`check_existing`: содержимое сверяется с
  хешем каталога или байтами локального источника): повторная выборка НЕ нужна
  → `AlreadyInstalled`, файл на месте, без дублей; НЕТ аудио/видео/LLM сверх
  связки фото (план — только модели; на диске лишнего нет; частичных файлов нет,
  журналу нечего записать — чистка не требовалась). (7) Клавиатура/геометрия:
  Tab-остановки через `alloc_focus` (прецеденты R2.3/R2.4: ввод → «Показать
  состав» → «Установить»); 375/768/1280 px × dark/light. Тесты: 8 интеграционных
  (`tests/photo_ui.rs`) + 5 юнит (`photo_install.rs`); мутации M-P1 (неизвестный
  хеш → «проверен»), M-P3 (хук не прокинут), M-P4 (`AlreadyInstalled` замаскирован
  как «установлен»), M-P6 (частичная сумма заявлена как итог) — каждая красным
  СООТВЕТСТВУЮЩИХ тестов на unfixed-коде, код возвращён; 22 интеграционных
  installer целы; из прежних 107 ui-тестов красный один —
  `settings_tab_load_warning_verbatim` — из-за параллельных правок (механизм
  `storage_pending`/`bound` в settings.rs:927–928: битый settings.json →
  `bound=false` → Unbound → гейт вместо основного каркаса); поток
  storage/settings PHOTO.2 не трогал; доказательство: полный прогон ui в
  середине сессии — 107/107 зелёный со всеми изменениями studio-ui, красный
  появился после параллельных правок (зона `connect_storage` в read.rs — новая
  неформатированная работа conductora'а). Параллельные правки conductora'а в
  раунде
  (НЕ работа PHOTO.2, не тронуты): `install.rs` — `check_existing`/
  `check_contents` + тесты `repeat_checked_*` (приёмка «повторная выборка НЕ
  нужна»); тест `plan.rs` `closure_diamond_counts_shared_files_once_and_rejects_conflicts`
  — добавлен conductora'ом параллельно (в прогоне до раунда — 28 юнит, теста
  не было; на момент финального прогона — зелёный, 29 юнит: работа
  conductora'а завершена в раунде, PHOTO.2 его не трогала). Открыто: политика одного тома
  partial/цель (владелец); 4.6 распаковка (движок/скрипт — размещение);
  реальный источник каталога (куратор 7.x); `<AiRoot>\data\catalog.json` —
  тестовая конвенция PHOTO.2. | H-план PHOTO + диспатч 27.12
  (PHOTO.2); scoped AGENTS.md studio-ui; AIS-2.0-IMPLEMENTATION-PLAN-2.0.md:729,
  :802–805 (6.3), :837 (состояния); UIX-2.0.md §4.1:356; dep-graph.md
  (ребро ui → installer) | исполнитель PHOTO.2 (OpenCode)

## 27.12.2026 · Первый запуск и переподключение

Решение владельца по R2.4. Маркер portable.txt рядом с исполняемым файлом означает локальный settings.json в той же папке. Обычная установка использует прежний путь. Очередь и логи остаются в data выбранного хранилища. Профиль родительской папки при маркере не подхватывается и не переносится. Существующей переносимой копии с прежним профилем может потребоваться вновь указать хранилище.

Пустой или восстановленный из ошибки профиль без явного абсолютного AiRoot получает StoragePending. Его значения по умолчанию не разрешают запуск служб. Занятый файл не дописывается. При недоступном корне запуск не пересоздаёт папку. До подтверждения привязки используются отключённые очередь и список идей. Повторное появление диска само по себе не закрывает экран выбора.

connect_storage проверяет каталог и читает очередь без записи до сохранения профиля, включая резервную копию при повреждении основной. Если прочитать состояние невозможно, профиль остаётся прежним. Выбор папки может оставить пустой каталог. Уже подключённую очередь нельзя сменить на ходу. В окне после первой привязки данные загружаются заново, обработчик запрашивается при первом ручном старте или возобновлении. При ошибке захвата возможен повтор. Процесс обновления сведений о здоровье запускается только при старте CLI с подключённым профилем.

## 27.12.2026 · Каталог и установщик

При отсутствии data/catalog.json используется включённая при сборке копия данных studio-market/data/catalog.json без записи в хранилище. Ошибки локального каталога видны в окне. При подтверждении панель повторяет расчёт и сравнивает его с показанным планом. На недоступный для распаковки движок или скрипт указывает сам состав. Копирование такого комплекта не начинается.

Требования к оборудованию и объём учитывают транзитивные зависимости комплектов. Общие файлы считаются один раз. До записи проверяются имена и конфликты. Существующая цель сверяется с известным SHA-256 или содержимым локального источника. Локальное совпадение не доказывает происхождение данных. При несовпадении пользовательский файл сохраняется. Внешние загрузки, распаковка, одобрение лицензии и проверка изображения остаются отдельными этапами.

## 27.12.2026 · Подтверждение и проверка хранилища

При политике ask защищённая команда MCP без канала подтверждения возвращает отказ и событие refused_no_elicitation. Каждая инициализация заново определяет поддержку форм. Явные политики never и deny сохранены. До подключения хранилища мосты MCP и ACP не открывают журналы.

Проверка хранилища принимает прежнюю структуру с AGENTS.md и data либо инициализированную папку с data/queue/queue.json. Для второй структуры без прежнего маркера hygiene-gate требует ноль Markdown в корне. Это не меняет требования kb-gate к базе знаний. Живой перенос не выполнялся.

## 27.12.2026 · Проверка переносимости после RED-BLOCK

После серии из пяти красных запусков последняя проверка выявила 300 строк с буквами дисков при лимите 280. Сохраняем лимит и счётчик под контролем verify.ps1. Сверяем производные пути с единым эталоном старого профиля, для выбора нового хранилища в тестах используем временный каталог ОС. До повторного запуска считаем совпадения фильтром самого гейта.

## 27.12.2026 · Локальные фото

В CLI доступны ais photo check, apply, status и rollback. Для первого импорта передайте --model с путём к .safetensors и --license с реальной лицензией MIT, Apache-2.0, CC0 или свой для собственных весов. Стандартный граф можно заменить через --workflow с экспортом ComfyUI API. После первой установки разрешено менять один файл. Check проверяет структуру и подстановку без записи. Передайте код проверки в apply --expect, чтобы исключить подмену исходников и смену выбора в другом окне. При запуске apply без кода проверка идёт заново по текущему содержимому.

Проверяются типы, диапазоны тензоров и опорные размерности SD. Это предварительная проверка, она не доказывает качество и полноту весов. Допускается стандартный граф из семи узлов без расширений. Реальная проба доступна через очередь по решению владельца. После изменения пары перезапустите открытый AIS. Активный рецепт появляется в списке. Повторное открытие задания использует его собственный ключ.

Для публикации без перезаписи нужны жёсткие ссылки внутри тома. Содержимое исходных файлов копируется. Контрольные суммы определяют имена копий в каталоге checkpoints ComfyUI и графов в data/custom-photo. Версии сохраняются для восстановления очереди. При отказе прежний индекс остаётся рабочим. Графический выбор реализован на вкладке «Создать» (панель под формой и панелью харнеса): проверка, подключение по коду проверки и откат; поля видны во время проверки — layout не скачет, а guard черновика в обработке результата живой; Esc отменяет подтверждение; чипы лицензии несут aria «Лицензия: …» и toggled.

Повторная генерация своей моделью не хеширует файл заново: результат проверки кэшируется на время сессии по ключу (путь, длина, время изменения). Файлы неизменяемы по контракту импорта (publish create-only); смена длины или времени = подмена → ключ меняется → повторная проверка. Граница угрозы: противник с правом записи в хранилище может подделать время изменения — подменить файл он может и без кэша, кэш границу не расширяет. Ёмкость кэша ограничена (8 записей), переполнение очищает его. Ошибки источников разведены дословно: отсутствующий файл модели, не-UTF-8 содержимое, файловая система без жёстких ссылок (совет про NTFS); общий текст «проверьте путь и доступ» больше не скрывает эти причины.
