# Решения studio-rs (docs/decisions.md)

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
  сверить в задаче 7.3, до сверки UNKNOWN. Команды `acp` в C# НЕТ — паритет «changed»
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
- 2026-12-06 | Отклонения порта 3.5 (studio-core Projects) от C#: (1) 0 I/O в src (образец 3.2, AGENTS.md крейта «без I/O кроме settings»): текст projects.json параметром (parse_registry/load_registry), факты диска через sandbox::FsFacts (brand_file, prompt_path); чтение/запись projects.json, затирание битого файла Seed'ом (C# Root():41–43 делает сам), атомарная запись мутаций (.tmp→.bak, схема 3.3/3.4) — вызывающая сторона (CLI/api; RegistryLoad::Seed даёт флаг); (2) строгая типизация serde против снисходительности ToString() C#: поле неверного типа → весь файл → Seed (fail-closed; C# держал бы строку или упал на GetValue<bool> — Brand:90); (3) find/roots — ASCII-фолдинг (eq_ignore_ascii_case) вместо OrdinalIgnoreCase (урок 3.2, fail-closed для не-ASCII; запинено тестом projects.rs:948–957); оговорка (ревью 904dc190 MINOR-3): внутри модуля несогласованно — resolve-темы складывают Unicode-toLowerCase (projects.rs:298, «МОЙ ИСТОК»→istok работает), а find — только ASCII; следствие: C# OrdinalIgnoreCase нашёл бы «ОБЩИЙ»→«Общий» через Find/Activate (Projects.cs:72), Rust — NotFound; направление безопасное (id — ASCII-слаги); follow-up — решить Unicode-фолдинг find (TODO); (4) topicMatch в реестре — строгий Vec<String>: C# на строке упал бы (AsArray), здесь → Seed; (5) неизвестные JSON-поля теряются при пересохранении (C# JsonObject хранит; файл машино-ведущий — риск низкий); (6) явный null в теле ≠ отсутствие поля (типизированное тело не различает без Option<Option<T>>; C# ContainsKey считал бы null «очистить» — Projects.cs:168; тест на поведение не написан — пробел признан); (7) лимит имени 60 — из Settings (project_name_max_len; Projects.cs:124 — в C# хардкод в валидаторе), текст ошибки дословен C# (число в тексте зафиксировано — напряжение признано в settings.rs:141–144: при project_name_max_len≠60 текст соврёт; дефолт 60 = паритет) (ревью NIT-3); (8) длина имени — кодовые точки (chars().count()) против единиц UTF-16; slug: is_alphanumeric ≈ char.IsLetterOrDigit (исчерпывающее Unicode-равенство не проверено — UNKNOWN REPORT §15); (9) без блокировки (C# Lock Gate:15): чистые функции, сериализация мутаций — вызывающая сторона. Сохранение паритета (не отклонения; в коде projects.rs): BOM снимается в parse_registry (C# File.ReadAllText снимает сам; урок 3.4; тест parse_strips_bom); FsFacts параметром для project_path/brand_file (C# вызывает File.Exists сам — граница I/O). Ревью 904dc190 (изолир., ~13 мин): «ГОТОВО» — BLOCKER/MAJOR нет; 3 MINOR (MINOR-1 доки — закрыты этим коммитом; MINOR-2 тест-ключи ProjectNameMaxLen в settings.rs — добавлены тимлидом: assert дефолта 60 + ключ конфига 63; MINOR-3 = оговорка пункта (3)) + 4 NIT (свод счёта отклонений — настоящий, в модуль-доке 9 пунктов; delete retain против C# Remove-first — known-bugs; напряжение текст/конфиг — пункт (7); UNVERIFIED-заявление автора про fmt-RED — правдоподобно, не опровержимо, текущий GREEN подтверждён ревьюером). Снимок projects.json (06.12.2026): без учёток/ключей/токенов (скан key|token|passw|secret|account|login|credential — чисто); отличие от реального файла только EOL (LF против CRLF — git нормализует, прецедент 3.4). Мутации ×3 (ветка prompt_path, порядок resolve, гейт delete «Общий») — все краснели, откатаны. | тимлид (приёмка 3.5, изолир. ревью 904dc190) | Projects.cs:19–32/41–43/72/76–84/98–104/123–132/168/187–191; SelfTest.cs:438–441; parity-map:106/153
- 2026-12-06 | 3.6 (срез чек-листа SelfTest): методические решения: (1) docs/selftest-checklist.md РАСШИРЕН на месте — аудит фазы 1 (коммит 6bc3b3c, 125 проверок) сохранён без изменений; новая секция «Задача 3.6 — статусы покрытия (2026-12-06)» с per-check таблицами по областям; создание дублирующего файла отклонено; (2) принцип статусов 125 проверок SelfTest.cs (601 строка): covered = существует Rust-тест (имя+файл), deferred = полный порт SelfTest (фаза 8) либо область не портирована (Lab/Telemetry/Keep/Reviews/Film/Lesson — «Расширение фазы 3», IMPLEMENTATION_PLAN.md:205–216; owner-loop — TODO «3.3 deferred»), n/a = вне области Rust-ядра (GUI/живые движки/процессы Windows), gap* = найдено в 3.6 и закрыто новыми тестами (#39/#86/#90/#106/#107/#109 → 3 теста); итог covered 20 / deferred 100 / n/a 5 = 125, покрытие #1–125 полное (независимый пересчёт ревьюера d30996e8); (3) #8 (окружение Remotion) → deferred, не n/a (группировка фазы 1 относila его к «живому железу»; добавлена сноска — SelfTest.cs:46–48 «нет файла → SKIP, не сбой»); (4) #33/#85 помечены covered с нотами (ядро проверок покрыто; existence файлов — deferred #9; film-голос SetVoice QueueOps.cs:59–62 — deferred); (5) три новых теста — только добавления в mod tests (build_job.rs +39, ops.rs +59, queue.rs +123; продуктовый diff 0 — numstat); числа не ослаблены (sec=12.0 через f64::EPSILON); мок-тестов нет (реальные temp-файлы + реальный serde; QueueSink — двойник из 3.2, документирован); (6) честная нота автора: ассерт «4 из 4» (count) в restart-тесте отдельной мутацией не гонялся — счёт покрыт corrupt_main_file_recovers_from_bak (.bak-тест); зафиксировано в чек-листе; (7) MINOR ревью (checklist:74/77 — несуществующее имя теста «pause_unstarted_only»; фактическое — pause_unpause_only_unstarted, ops.rs:139) исправлен тимлидом до коммита; docs/README.md дополнен строкой индекса чек-листа (отсутствовала — существовавшее состояние, не регрессия 3.6). Ревью d30996e8 (изолир., ~8 мин): «ГОТОВО» — пересчёт 20/100/5=125 сам, 23 проверки сверены с C#-якорями (SelfTest.cs/Program.cs:231/Queue.cs:104–105/QueueOps.cs:31–33,59–63), 36 covered-тестов grepped, три теста прочитаны полностью, 9 мутаций проверены чтением, гейты перезапущены (139/37/185; verify GREEN; red_streak 0 до и после). | тимлид (приёмка 3.6, изолир. ревью d30996e8) | SelfTest.cs (601 строк, 125 проверок); Program.cs:231; Queue.cs:104–105; QueueOps.cs:59–63; parity-map:19/94; IMPLEMENTATION_PLAN.md:192–197/205–216
- 2026-12-06 | 3.7 (CLI make dry-run): отклонение — `make` ставит задачу НАПРЯМУЮ через BuildJob + JobQueue::add (тот же путь, что Enqueue окна, parity-map:62), НЕ через HTTP api/run живого окна | тимлид (приёмка 3.7, изолир. ревью 98abe27c MAJOR-1) | основание: order_of_work п.3 (core+queue+CLI make dry-run); демон фазы 2 — HTTP-200 заглушка без API очереди, путь C# (POST api/run, Program.cs:1414) невозможен до studio-api (фаза 7); проверки песочницы/лицензий внутри BuildJob — здесь не дублируются; ТРИГГЕР ВОЗВРАТА — фаза 7 (make → 127.0.0.1:8191 api/run); scoped-правило studio-cli/AGENTS.md «make/ps ходят в daemon через 127.0.0.1» — ЦЕЛЕВАЯ архитектура, НЕ переписывать, восстановить в фазе 7; гонка Load+Add + degraded-восстановление — known-bugs [Open]

- 2026-12-06 | studio-theme (фаза 5 по C.7 / п.4 order_of_work): (1) gpui/gpui-kit/serde НЕ подключены на уровне workspace (в корневом Cargo.toml нет [workspace.dependencies] — подтверждено автором и ревьюером) → крейт zero-deps чистый Rust; рантайм-консумпция pixel.json не требуется DoD фазы 5 (ПРОМПТ:610): tokens.rs — зеркало pixel.json (схема :557–590), структурная сверка 7 тестами pixel_json_* через minijson #[cfg(test)]; риск drift закрыт тестами; рантайм-консумпция/serde — workspace-решение тимлида (prerequisite фазы 6); (2) showcase = headless-тесты (17 per-template + 3 агрегатных: присутствие/порядок/round-trip/resolve обеих тем/token sanity): машинопроверяемые метрики/структура; формат ResolvedBlock = то, что ui-qa §7 (:223) будет сверять в фазе 6; визуальная часть (живое окно 375/768/1280 × dark/light) отложена до фазы 6 (gpui нет); артефактов headless достаточно для DoD фазы 5 (оценка ревьюера); (3) Bayer 4×4 — стандартная рекурсивная конструкция B2→B4 (dither.rs:16; бриф задаёт только имя паттерна — ASSUMPTION задокументирован dither.rs:5–10); outline_1px — 4-соседство (минимальное прочтение брифа, pixel.rs:190–193); sprite_shade — свет сверху/тень снизу (Котик.txt:14); nearest/integer_scale — только целый масштаб, анти-слоп; (4) ASSUMPTIONS, не зафиксированные спекой (skeleton=Pending templates.rs:352–353; длительность автоскрытия тоста templates.rs:220–222; mapping «белый/графитовый» кнопки templates.rs:169–172; 4-соседство обводки) — подтвердить в фазе 6/владельцу (ревьюер NIT-2); (5) ui-qa гейт на showcase — следующий шаг тимлида после фазы 6 (подключение gpui); (6) NIT-1 (ревьюер): миниjson-зеркало не сверяет prose-поля dither.impl/contrast.note — на поведение не влияет, отложено. Ревьюер 27870c5a (изолир., ~31 мин 16:27–16:58): «ГОТОВО» — независимый пересчёт 20 контрастных пар своим скриптом (минимум 3.2797 = light accent/bg, спека :592), 17 ключей в порядке :188 (сверено со скиллом pixel-style), Bayer проверен вручную (B2→B4), WCAG 2.1 формулы корректны, 9 значений токенов сверены построчно с ПРОМПТ, объёмы файлов = число не-пустых строк, якоря Котик.txt реальны, мутации ×4 правдоподобны (якоря+тесты), гейты 70/70+clippy 0+fmt 0 (theme), сканы чисты, публичный API без утечек, unwrap в либ-коде нет. | тимлид (приёмка studio-theme, изолир. ревью 27870c5a) | RUST-STUDIO-ПРОМПТ.md:168–231/557–592/592/610/223; Котик.txt:3,14; DoD C.7 фаза 5
