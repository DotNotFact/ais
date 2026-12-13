# parity-map — паритет с C# AI Studio (единственная правда)

Формат C.6 мастер-промта: `| # | Пункт | Источник C# | Статус | Тест | Заметка |`.
Статус ∈ {ported, partial, changed}; у каждого пункта обязателен тест и заметка.
«changed» — только с записью в `docs/decisions.md`. Наполняется в фазе 1
(реверс-инжиниринг); якоря C# сверены с диском 05.12.2026 (скилл `parity-map`).

> **Независимо сверено** (ревьюер, свежий контекст, read-only, 2026-12-05): 10/10 высоковлиятельных якорей подтверждены дословно/по строкам; ~60 доп. якорей — без расхождений. Внесены 4 точечные правки: порт 8190 — 5 мест кода (было «3»); BuildJob-вызов — QueueOps.SetVoice:66; txt-скрипты — voices\scripts\; демон — 120/150 с простоя (Program.cs:141).

| # | Пункт | Источник C# | Статус | Тест | Заметка |
|---|-------|-------------|--------|------|---------|
| 1 | Рецепты: photo/video/voice/3d/lesson; переписчик (refine); урок с extraFile | recipes.json, app/prompts | partial | recipe.rs/load.rs: загрузка+валидация, снимок 11 рецептов | контракт промптов: голые имена, резолв в app\prompts; 3.1: модель+парсинг ported (отклонения - decisions.md 06.12); PromptPath - 3.5, Plugins.Check - 3.2, refine/lesson - позже |
| 2 | Очередь: постановка/старт/пауза/отмена/группы; ▶ владелец; перечитывание при ▶; атомарный queue.json + .bak | Program.cs:378; Queue.cs:115–138; SelfTest.cs:497 | partial | queue.rs: 35 тестов (.bak при отсутствии основного, error-card при Load, id 8-hex, Auto не сериализуется, причины bulk дословно, next_runnable Auto-first+Runnable, restore-канал) | НЕ снапшотить входные файлы; 3.3: атомарный queue.json + .bak (Queue.cs:80–84/115–138), error-card (106), id (30), QueueOps bulk (QueueOps.cs), next_runnable (157/162); отклонения — decisions.md 06.12; owner-loop — TODO: start/pause(group)/Move/Remove/ClearFinished/TryClaim, ▶, перечитывание входных файлов при ▶ (Program.cs:378), projectId (Queue.cs:90) |
| 3 | Песочница: promptFile/textFile/extraFile; symlink/junction; три дословных сообщения | Program.cs:244/252/268 | ported | sandbox_buildjob.rs: три дословных сообщения (каждое поле) + InProject + резолв ссылки в конечную цель | тест на каждое поле; 3.2: InProject дословно (Program.cs:216-225); Under - байтовое сравнение (не паникует на не-ASCII-путях, M1-фикс); три сообщения отказов дословно (244/252/268); диски-факты через FsFacts/FileTexts (реальный I/O - 3.4); BuildJob - единая точка входа (build_job.rs) |
| 4 | Лицензии: LicenseOk allowlist; Commercial — производное | Recipes.cs:254–261; Recipes.cs:300 | ported | license.rs: таблица истинности 7 условий + снимок recipes.json | реализация шире Apache/MIT — не сужать; 3.1: LicenseOk дословно (StartsWith «свой» не Contains, \bmit\b regex-крейт), Commercial производное (C7) |
| 5 | Галерея и «Сравнить»: карточки вкуса + taste-profile.json | app/reviews, Reviews.cs | partial | reviews.rs (Elo/decide), фасад reviews+gallery в read.rs, тесты studio-api (keep/thumb/reviews) | вкус решает человек в приложении; taste-profile.json ещё нет — утверждает владелец (сверка 12.12.2026) |
| 6 | Dashboard «Что работает»: health движков | Dashboard.cs | partial | health.rs (indicators/service_cards), /api/health + /api/services в endpoints | + опц. Free Model Radar (фаза 11); снимок приносит cli-refresher поверх studio-proc (сверка 12.12.2026) |
| 7 | MCP: tool generate + песочница на уровне MCP | Mcp.cs | partial | mcp.rs живой контур (tools/call всех инструментов), e2e-phase7 | 13 из 13 паритет-инструментов; free_pc портирован 13.12.2026 (POST /api/free — осознанное исключение правила 4, worker stop_now + proc-kill callback); e2e через файловый редирект |
| 8 | selftest: все проверки C# SelfTest.cs | SelfTest.cs (55 КБ) | partial | studio-cli selftest.rs секции 0–5 на настоящем коде | Film/Lesson/Refine — честный SKIP до портирования доменов (сверка 12.12.2026) |
| 9 | CLI: make/ps/selftest/mcp/ui; «QUEUED id», «ERROR …» | Program.cs | partial | main.rs parse_invocation, тесты make/ps/selftest/plugins/lab в studio-cli | lesson-preview и Ctrl+C exit 130 — отложены (TODO 7.4); код возврата — паритет (сверка 12.12.2026) |
| 10 | --no-window демон | Dashboard.cs:624; Mcp.cs:325 | partial | studio-cli main.rs: 9 тестов | фаза 2 (2.1): демон персистентный — жив до STOP (решение фазы 0; C# самозакрывается 120/150 с, Program.cs:141 — НЕ паритет); порт 8191 (C# 8190 — целевой Rust-рантайм, cutover позже); минимальный HTTP 200 (полный API — фаза 7); known-bugs Р23: CLI → живой daemon |

## Якоря C# — аудит фазы 1 (read-only сабагенты, сверка с диском 2026-12-05)

Сверка якорей мастер-промта и скилла parity-map с диском, дословно.
Готово 4 из 8 аудитов (Program.cs, SelfTest.cs, Dashboard.cs+Mcp.cs, Recipes.cs+Queue.cs+QueueOps.cs+Lesson.cs+Film.cs); engines / support / frontend / data — в работе.

| Якорь | Что | Факт (дословно) / уточнение |
|---|---|---|
| Program.cs:244 | песочница promptFile | «Файл промпта вне песочницы ({s.AiRoot} и папки проектов): {pfile}» (s.AiRoot=D:\AI); рядом 243: «Файл промпта не найден: {pfile}» |
| Program.cs:252 | песочница textFile | «Файл текста вне песочницы ({s.AiRoot} и папки проектов): {tf}»; 251: «Нет файла текста урока: {tf}» (film) / «Нет файла текста: {tf}» |
| Program.cs:268 | песочница extraFile | «Доп. материал вне песочницы ({s.AiRoot} и папки проектов): {xf}» |
| Program.cs:378 | перечитывание при ▶ | подтверждено, только film: BuildJob по DeepClone payload; при провале — старый Job из payload; у остальных kind перечитывания НЕТ |
| Recipes.cs:254-261 | LicenseOk | t=license.Trim().ToLowerInvariant(); пусто→false; t.Contains("apache") или "cc0" или "ltx-2 community" или "программа" или ("исключение" и "dinov3") или t.StartsWith("свой") или Regex @"\bmit\b". «свой» — StartsWith, НЕ Contains |
| Recipes.cs:300 | Commercial | «public bool Commercial => Plugins.LicenseOk(License);» — производное; флага commercial в recipes.json нет (решение владельца 05.12.2026, C7) |
| Queue.cs:115-138 | атомарный queue.json | tmp=file+".tmp" (133) → WriteAllText(tmp) (136) → если существует File.Replace(tmp,file,file+".bak",ignoreMetadataErrors:true) (137), иначе File.Move(tmp,file) (138); catch IOException/UnauthorizedAccessException (удалить tmp, не падать) — 140-142 («антивирус держит файл») |
| Queue.cs:80-84 | восстановление из .bak | foreach src in [path, path+".bak"] — «битый файл — из копии» |
| Queue.cs:106 | error-карточка | job null + waiting/paused → Status="error" (при Load/перезапуске, НЕ на клике ▶) |
| SelfTest.cs:497 | .bak-восстановление | Check(JobQueue.Snapshot().Count == 4, "битый queue.json не поднялся из .bak") — точечная сверка с диском |
| Dashboard.cs:624 | --no-window (Dashboard) | Process.Start(ProcessStartInfo(Environment.ProcessPath!, "--no-window") { UseShellExecute=true, WindowStyle=Hidden }) в EnsureServerAsync |
| Mcp.cs:325 | --no-window (MCP) | тот же Process.Start "--no-window" в EnsureServer (опрос 30×500 мс = 15 с; в Dashboard 40×500 = 20 с) |
| Program.cs:131-132 | НЕ коды возврата | обработка --no-window в Gui() — опровергает якорь из отчёта rust-reviewer (фаза 0); исправлено в REPORT.md §9 |

### Ключевые уточнения фазы 1 (расхождения с ТЗ / ранними допущениями)

- Порт C# = 8190 (Dashboard.cs:66), не 8191. 8191 — целевой порт Rust-рантайма (cutover позже). 8190 захардкожен в 5 местах кода (Dashboard.cs:66, SameOrigin:413, Mcp.cs:134, Program.cs:1415, SelfTest.cs:80; + 2 комментария: Dashboard.cs:60, Program.cs:1401) — в Rust вынести в одну константу, покрыть все 5.
- Команды `ui` в C# нет — окно = аргументы по умолчанию (Gui()). Неизвестная команда / пустой argv → молча окно, exit 0 (ошибки «unknown command» нет). Rust-заглушка `ui`→exit 1 — расхождение (решение тимлида 2026-12-05: заглушка сохраняется в фазе 2 — задача 2.1 требует сохранить `ui`→exit 1; полное разрешение при реализации `ui` — фаза 6).
- В MCP нет `prompt_file` — только `text_file` (→ payload.textFile, Mcp.cs:191). prompt_file — только CLI (--prompt-file → payload.promptFile, Program.cs:1358). <parity> п.7 упоминает оба — факт C#: один text_file.
- Перечитывание входных файлов при ▶ — только film (Program.cs:378). Мастер-промт п.2 предупреждал «иначе паритет будет шире C#» — подтверждено: у остальных kind файлы читаются один раз на постановке.
- Error-карточка за отсутствующий файл — при Load/перезапуске (Queue.cs:106); на клике ▶ film откатывается на старый текст из payload.
- PID-лока нет — лок = привязка порта (Program.cs:51); второй экземпляр открывает окно существующего. Mutex Local\AiStudio.ComfyStart — только для ComfyUI (Comfy.cs:48).
- C#-демон самозакрывается по простою: 120 с (окно ни разу не подключалось) / 150 с (подключалось), Program.cs:141 (Gui 135-173); ждущие ▶ не runnable (Queue.cs:183). «Демон живёт до остановки владельца» (START.bat фазы 0) — поведение Rust, НЕ паритет C#.
- ▶ только владелец — без личностей: localhost + POST + same-origin (Dashboard.cs:129/132/412-413); SameOrigin пропускает запросы БЕЗ Origin (MCP/CLI). Агент/CLI только ставят в очередь (enqueue=true: Mcp.cs:188; Program.cs:190 b.Remove("start"); решение 19.10.2026).
- Имена вкладок UI ≠ ТЗ: compare «Выбрать» (не «Сравнить»), library «Результаты» (не «Галерея»); «Что работает» — секция в Система; «Настройки» не вкладка. PAGES: make/queue/compare/voices/library/system (+алиасы services/models→system, history→library).
- LicenseOk шире Apache/MIT (7 условий) — при порте НЕ сужать (<parity> п.4).
- id задачи = Guid "N"[..8] (Queue.cs:30) — 8 hex; создает очередь, не BuildJob; /api/run отдает LastId.
- Auto не сериализуется — после перезапуска даже одиночные ждут ▶.
- Recipes.cs:24 (шаги film) — устарел: реально LessonFilm.Steps() (Lesson.cs:422-430) = demo, script, voice, timing, render, montage; Recipe.Steps — только UI (Dashboard.cs:495).
- Коды возврата CLI (паритет п.9): без аргументов→0 (окно); неизвестная→0 (окно); make: справка/нет рецепта→2, ошибка→1 («ERROR …»), отмена→130 («CANCELLED»), успех→0 («QUEUED …»); free/stop/ps/mcp→0; selftest/plugins→0/1; lab/lesson-preview→0/1/2. free и stop — синонимы (всегда 0).
- Дословные CLI-сообщения (п.9): «QUEUED {id} — ждёт ▶ в окне AI Studio (вкладка «Очередь», группа «{group}»)» (без --wait, 1422); «QUEUED {id} — задача в очереди окна AI Studio (раздел «Очередь»)» (с --wait, 1425); «WAITING ждёт ▶ в окне AI Studio»; «PAUSED на паузе — ▶ в окне AI Studio»; «FILE путь» (1448); «ERROR окно AI Studio закрылось» (1435); «ERROR задачу убрали из очереди» (1437); selftest: «ВСЁ OK» / «ВСЁ OK (N пропущено)» / «ПРОБЛЕМ: {failed}» (SelfTest.cs:112).
- MCP-инструменты (13): generate, queue_status, pc_health, whats_running, recent_files, free_pc, cancel, review_create, voices_list, voices_add, tts_prepare, dict_add, review_result. generate success: «В очереди: id {id}, группа «{group}» — ждёт ▶ владельца во вкладке «Очередь». Ход — queue_status(id).». Демон не поднялся: «AI Studio не запустилась — проверь D:\AI\app\bin\aistudio.exe». Неизвестный метод → -32601.
- BuildJob — единая точка входа (Program.cs:204-332): вызывается из Enqueue (188), JobQueue.Load (56), QueueOps.SetVoice (66), RunItem (378); проверки песочницы/лицензий не дублируются в CLI/HTTP/MCP. Песочница InProject (216-225): GetFullPath + ResolveLinkTarget(true) (симлинк/junction → конечная цель, НЕ компоненты пути); допустимы s.AiRoot (D:\AI) + folder/outputRoot проектов; b["image"] намеренно вне песочницы (Р30).
- Рецепты (п.1): Kind=Images|Videos|Audio|3d|Text; Engine=comfy|tts|film|mesh|none. Промпты — голые имена; резолв Projects.PromptPath (Projects.cs:98-104): promptsDir проекта → иначе app\prompts\<GetFileName>; плагин — от папки плагина (Recipes.cs:159-166). Урок читает промпт напрямую из app\prompts (Lesson.cs:153), минуя projectsDir/{{BRAND}} — ловушка. Переписчик (refine): Program.cs:404-441, режимы local|raw|auto|claude (Claude CLI если ReadyAsync, иначе Ollama s.LlmModel); clean.md → бриф → промпт.

## index.html (frontend) — аудит завершён 2026-12-05 (5-й из 8)

Единый HTML AI Studio (3108 строк): CSS 7-720, разметка 721-1020, JS 1021-3108. Раздаётся Dashboard.cs с диска (no-store). Полностью офлайн (системные шрифты, /vendor/* локально). WebSocket нет — два независимых опроса: /api/state?w=1 каждые 700 мс при запуске, иначе 2000 (1297); /api/queue/state 1 с если busy, иначе 2 с (3104), только пока вкладка очереди видима. pagehide → sendBeacon /api/bye (3095).

**Вкладки (PAGES 1062-1069, подтверждено):** make «Создать», queue «Очередь», compare «Выбрать», voices «Голоса», library «Результаты», system «Система». ALIAS 1070: services/models→system, history→library (history ещё ставит libMode='runs', 1072). Вкладки «Настройки» нет (подтверждено) — глобальные настройки в «Создать» шаг 3 + сегменты выше.

**API-контракт (studio-api).** GET (ReadOnlyApi): /api/state?w=1, /api/queue/state, /api/settings, /api/recipes, /api/health, /api/services, /api/history, /api/library, /api/reviews, /api/voices, /api/dict, /api/projects, /api/keep/info, /api/meta?path=, /api/refine/info?path=, /api/cleanup, /api/version, /api/file?path=, /api/thumb?path=. POST (действия): /api/run, /api/webtask, /api/cancel, /api/free, /api/open?path=, /api/upload?name=, /api/keep, /api/trash?path=, /api/cleanup/apply, /api/refine, /api/queue/{start,pause,stopnow,cancel,retry,remove,pauseitem,resumeitem}, /api/queue/move, /api/queue/bulk, /api/settings, /api/projects/{add,update,delete,activate}, /api/voices/{add,update,delete,record}, /api/dict/{set,delete,prepare}, /api/reviews/{pair,item,match,decide,reopen}, /api/launch?path=, /api/action?name=, /api/bye (sendBeacon). /api/quit из UI НЕ вызывается.

**Два FINDING (сверить с whitelist Dashboard.cs):** /api/queue/bulk (обработчик QueueOps.Bulk) и /api/bye (sendBeacon при выходе окна) — в известном перечне POST не значились; index.html их точно дёргает. Rust studio-api обязан exposed обе.

**Очередь + ▶.** ▶ только руками владельца: #qRun «▶ Запустить всё» (скрыт при d.running); у группы start/pause. QST-статусы (1722): waiting «в очереди», hold «ждёт ▶» (waiting && !runnable — отдельный статус), running «идёт», paused «пауза», done «готово», error «ошибка», cancelled «отменено»; running+pauseRequested → «встанет после шага». Stall-предупреждение на running-карточке (1891-1893): quietSec > 600 (шаги)/300 (видео)/150/120 → «⏳ Прогресс стоит N мин» + «Перезапустить ComfyUI» → /api/action (stall-детект клиентский, на сервере его нет). Bulk: чекбоксы только waiting/paused → /api/queue/bulk; лимита 500 в UI нет (серверный QueueOps). Отметки выбора оптимистично с офлайн-очередью ivPending (localStorage).

**Выбрать + Результаты.** compare — два формата запросов (app/reviews/<id>.json): пары A/B и наборы items. Пары: викторина + вслепую (стороны тасуются хешем id+i), вердикты «Лучше A / Одинаково / Лучше B / Оба плохо» (клавиши A/S/D/X), аудио-синхронизация «▶ Оба сразу». Наборы: режимы Сетка/По одному/Рядом/Викторина вслепую; оценка-звёзды 1..sc (5 или 10), вердикты VERD (2411): take «Взять»/process «Обработать»/improve «Улучшить»/no «Нет» (Q/W/E/R) + textarea «how» + теги; викторина вслепую Elo от 1000. library — режимы «Файлы»/«Запуски» (#libMode), просмотрщик (папка/копировать путь/☆Важно/В Корзину/похожее/✏️доработать 3D), lightbox.

**Система.** hcards из /api/health: ok/warn/bad + кнопка Action → POST /api/action?name= → тост + перезагрузка через 800 мс. pcStatus суммирует («ПК: всё в порядке ✓»). #svc из /api/services: off/sleep/idle/loaded/busy (STATE 2116), «PID N · M МБ», kill:<pid>. Блок «Плагины» (problems ⚠ из /api/recipes). Статическая таблица «Какую модель выбрать».

**Тема/CSS (для studio-ui «Котик»).** Тёмная по умолчанию (:root 13-23), светлая через prefers-color-scheme. Акцент #F0A35E (dark)/#A55210 (light); ok #7FC4A0/#2B7A54; err #EF8A7A/#B03E2B. Шрифты системные (Segoe UI Variable, Cascadia Mono) — пиксельных нет, интернета нет; tabular-nums. Радиусы --r 8px/--r-s 6px + «пилюли» (badge 10px, chip 11px) — в пиксель-стиле урезать. Тени только на всплывающих слоях. Анти-слоп: glassmorphism/backdrop-filter нет; только два плоских tint-оверлея. Переходы 90/160/280 мс только transform/opacity; focus-visible; coarse pointer → 44px.

**Rust-порт.** studio-ui: 6 воркспейсов = 6 вкладок + шапка с проектами. studio-api: GET/POST-списки выше; учесть /api/queue/bulk, /api/bye, /api/file, /api/thumb; опрос 700/2000 мс и 1/2 с (или SSE).

**Ловушки.** (1) Нет WebSocket — два опроса; при скрытой вкладке очередь не обновляется. (2) /api/queue/bulk и /api/bye не в известном whitelist — сверить с Dashboard.cs. (3) /api/quit из UI не дёргается. (4) ▶ нигде не автозапуск: run-кнопка во время работы → «Добавить в очередь». (5) waiting && !runnable = «ждёт ▶» (hold). (6) Bulk-голос пишет voiceId в каждую задачу; идущие/готовые сервер пропускает (skipped[] с reason). (7) Отметки выбора оптимистично + ivPending. (8) «Результаты» = library (Файлы/Запуски); алиас history → «Запуски». (9) Пересоздание = /api/run {text, mode:'raw'}; «force» для короткого текста. (10) Stall-детект клиентский (quietSec). (11) Лимит 500 bulk в UI не виден.

## Инвентарь файлов C# + данные → Rust-крейты (DoD C.7; все 8 аудиторов завершены 2026-12-05)

Крейтев порта 8: studio-core / studio-queue / studio-media / studio-proc / studio-api / studio-theme / studio-ui / studio-cli.

| Файл | Строк | Назначение | Rust-крейт | Паритет |
|---|---|---|---|---|
| Program.cs | 1505 | CLI + BuildJob (песочница/лицензии) + Gui + RunItem + матрица генерации | studio-cli + studio-core | 2,3,9,10 |
| SelfTest.cs | 601 | 125 самопроверок → docs/selftest-checklist.md | studio-core/media/cli (тесты) | 8 |
| Dashboard.cs | 702 | HTTP-сервер :8190, маршруты, GET-whitelist, SameOrigin, Live.Gate, TakeOver | studio-api | 6,7,10 |
| Lesson.cs | 621 | Урок (film): demo/script/voice/timing/render/montage | studio-core | 1,2 |
| Recipes.cs | 498 | Модель рецепта, LicenseOk (7 условий), плагины, WorkflowPatch | studio-core | 1,4 |
| Mcp.cs | 329 | MCP-сервер, 13 инструментов (без prompt_file) | studio-api | 7 |
| Reviews.cs | 442 | Карточки вкуса (пары/наборы), Эло K=32 старт 1000 | studio-core | 5 |
| Comfy.cs | 383 | Клиент ComfyUI :8188 (POST /prompt, WS, выгрузка) | studio-media | 6 |
| Queue.cs | 382 | Очередь; атомарный queue.json .tmp→File.Replace+.bak | studio-queue | 2 |
| Keep.cs | 318 | Штамп «★ Важно», автоуборка AutoCleanDays=7 | studio-core | уборка |
| Health.cs | 224 | Монитор ПК + «Что работает» (п.6); пороги в конфиг | studio-proc + studio-media | 6 |
| Gallery.cs | 232 | «Результаты»: превью (ffmpeg), промпты, уборка | studio-media + studio-core | 5 |
| Lab.cs | 221 | Песочница промптов A/B, promote/rollback | studio-core | 1 |
| Projects.cs | 195 | Реестр проектов = корни песочницы, бренды, стили | studio-core | 3 |
| Tts.cs | 146 | Озвучка через tools\tts_say.py (PROGRESS i/n) | studio-media | 6 |
| Film.cs | 171 | Runner шагов film (пауза/отмена/GPU-гейт/Commit .tmp→Move) | studio-core | 2 |
| Settings.cs | 124 | settings.json (все числа), производные пути, дефолты | studio-core | 10 |
| GraphUi.cs | 177 | Мост API-формат → UI-формат холста ComfyUI | studio-core | 1 |
| Refine.cs | 91 | «Доработать» 3D (Refine3D.Compose «Название/Было/Исправить») | studio-core | 1 |
| Llm.cs | 130 | Переписчик через Ollama (gemma4:12b, :11434) | studio-media | 6 |
| Claude.cs | 108 | Переписчик через Claude Code CLI (claude -p) | studio-media | 6 |
| Voices.cs | 103 | Реестр голосов app\voices\<id>.json | studio-core | 1 |
| Procs.cs | 110 | «Диспетчер задач» студии (WMI Win32_Process, nvidia-smi) | studio-proc | 6 |
| Dict.cs | 118 | Словарь ударений/замен озвучки (stress_project.json) | studio-core + studio-media | 1 |
| Telemetry.cs | 69 | История запусков app\runs\*.json, классификация сбоев | studio-core | 6 |
| QueueOps.cs | 72 | Bulk-операции (голос/пауза/снять паузу) у не начатых, лимит 500 | studio-queue | 2 |
| Shell.cs | 64 | Консоль по требованию (AttachConsole) + значок в трее | studio-ui | 10 |
| index.html | 3108 | UI: 6 вкладок + шапка проектов; опрос без WebSocket | studio-ui + studio-api | все UI |
| recipes.json | 237 | 11 рецептов; JSON с // комментариями (нужен json_comments) | studio-core | 1,4 |
| workflows\ (6) | ~42 КБ | ComfyUI API-формат (ноды/линки; кастомные ноды 3d/ltx) | studio-core (serde_json) | 1 |
| prompts\ (10) | ~27 КБ | markdown, {{плейсхолдеры}} ({{BRAND}} в 7; lesson {{MIN}}/{{MAX}}/{{MAXWORDS}}) | std fs | 1 |
| voices\scripts\ (21 txt) | ~84 КБ | txt-скрипты: dataset-01–06, clone-40s, compare\01–08, compare15\01–06; json-профилей <id>.json сейчас 0 — схема в Voices.cs | studio-core | 1 |
| queue\ (json+.bak) | 2×64 Б | состояние очереди; сейчас 0 задач; Auto не сериализуется | studio-queue | 2 |
| reviews\ (7) | ~147 КБ | карточки вкуса (pairs/items) → источник .agents/taste-profile.json | studio-core | 5 |

Итого: 27 C# файлов (558.5 КБ) + index.html + 7 источников данных. Все прочитаны read-only, движки не запускались.

## Расхождения C#↔Rust и порт-критичные факты (аудиты 5–8)

**VRAM-мьютекс.** Чисового порога 14,4 ГБ в C# НЕТ (ни в app\src, ни в settings.json). В C# мьютекс — один process-wide шлюз Live.Gate = SemaphoreSlim(1,1) (Dashboard.cs:14) + последовательная выгрузка перед движком: llm.UnloadAsync() перед любой генерацией (Program.cs:741 «видеопамять — генератору»), comfy.FreeAsync() перед озвучкой (L744) / между стадиями 3D (L858,L874) / перед судьёй (L933), FreeAll (L1208–1212); Ollama keep_alive 0/"2m". Порог 14,4 ГБ + выгрузка Ollama при превышении — ТРЕБОВАНИЕ к studio-media (RUST-STUDIO-ПРОМПТ L122/126/157, studio-rs\AGENTS.md L25, studio-media\AGENTS.md L7–8), в C# не реализовано. Минимум VRAM по рецептам — Recipes.Requires.MinVramGb («влезет ли», не мьютекс).

**Матрица генерации — расхождения с ТЗ:**
- N независимых POST /prompt (не Empty Latent-батчем): ДА (Program.cs:757–797, цикл по вариантам).
- Уникальный seed на элемент: ДА (seed0+k в «noise_seed»+«seed», L755–763).
- z-image steps 8 / cfg 1,7: steps ДА; **cfg = 1** в zimage_t2i.json:107, переопределения нет — РАСХОЖДЕНИЕ с матрицей (1,7).
- Текст на изображении 1–4 слова: ЧАСТИЧНО (image.md разрешает точные слова в кавычках; лимита 1–4 нет).
- flux2 ≤ 4 референсов: НЕ ОБЕСПЕЧЕНО (flux2_klein_edit.json имеет 2 ReferenceLatent; счётчика/лимита нет).
- durationInFrames = ceil(ms/1000×fps): НЕ ТОЧНО (LTX получает Duration.value в секундах, кадры считает граф «Math Expression (fps)»; Lesson.cs — Math.Round при Fps=30, не ceil).
- TTS-сплит по эмоциям calm/whisper/intense: НЕТ (сплит по фразам voice.md; эмоция лишь через --instruct) — пробел паритета с матрицей.

**Procs (studio-proc).** В C# НЕТ: Job Objects, PID-файлов, watchdog, Get-NetTCPConnection — защита от сирот лишь косвенная (ShellExecute). Rust studio-proc обязан добавить всё по стандарту windows-proc (0 сирот); детект портов 8188/11434/8190 — через Get-NetTCPConnection. Роли Classify: ComfyUI / Озвучка / Тест голоса / Python / Ollama / Очередь проекта / Меню проекта / Blender / Node-Remotion / ffmpeg / AI Studio.

**Health-пороги (вынести в конфиг).** Видеопамять warn >45% total без генерации; Температура bad ≥84°C / warn ≥78°C (+троттлинг reasons & ~0x5); Память bad <4 / warn <8 ГБ; Диск bad <15 / warn <40 ГБ; Прогресс bad при тишине >120 с (stage≥3: видео 300 с, иначе 150 с). Кэш CheckAsync 3 с. Порога 14,4 в Health нет.

**Gallery.** Кэш превью D:\dev-cache\aistudio-thumbs (Gallery.cs:17) — жёстко зашит, вне AiRoot → кандидать в конфиг при порте. MetaAsync — промпт у файлов не из AI Studio, по порядку: sidecar .txt → PNG tEXt/iTXt «prompt» (граф ComfyUI) / «parameters» (A1111) → MP4/WebM ffmetadata → takes.json → Reviews → Voices. Уборка (Cleanup) — только кандидаты, не удаляет; защищены образцы голосов (ref/sample).

**Reviews / taste-profile.** .agents/taste-profile.json НЕ существует (glob по D:\AI\.agents пуст) — строить из verdict/rating/Эло/комментариев карточек, утверждает владелец (паритет 5). Механика A/B-викторины готова: matches[] + ranking[] (Эло K=32, старт 1000, both-bad эло не двигает но +1 каждому) + summary{}. Verdict пары (a|b|equal|both-bad) НЕ путать с verdict элемента (take|process|improve|no). Запись карточки .tmp→Move БЕЗ .bak (Reviews.cs:160–165).

**Lab (песочница промптов).** promote — единственная команда, меняющая производственные промпты; требует B>A и B>0; бэкап в labs\backups; rollback — последний бэкап, цель отката только внутри app\prompts/плагинов (защита от ..\..\x). Кандидаты app\labs\prompts\<имя>.vN.md; кейсы app\labs\cases.json.

**Projects (корни песочницы).** Реестр app\projects.json {active, projects[]}; Seed: general («Общий»), project (brand=true, brandBriefFile=D:\AI\studio\brand.md, brandGenFile=app\prompts\brand_gen.md, topicMatch project/проект), ponial (lessonVideoDir). Roots = OutputRoot + outputRoot проектов. «Никакого Project в коде ядра» — всё в реестре. PromptPath: promptsDir проекта важнее app\prompts.

**Settings.** Все числа только в app\settings.json (AGENTS.md). Производные [JsonIgnore]: AppDir/ComfyDir/ComfyRoot/ComfyPython/TtsPython/OutputRoot/LogDir/RunsDir/QueueFile/ComfyWorkflowsDir. Порт 8190 НЕ в Settings (Dashboard.cs:66). Реальный settings.json = дефолты, кроме StressDictFile=«stress_project.json». Ключи: AiRoot=D:\AI, ComfyUrl=:8188, OllamaUrl=:11434, LlmModel=gemma4:12b, LlmTemperature=0.4, Ffmpeg=ShareX, ComfyStartTimeoutSec=600, RewriteMode=auto, ClaudeModel=claude-fable-5-1, ClaudeEffort=max, DefaultCount=2, TtsPrep=true, AutoJudge=true, AutoCleanDays=7, CodeFont=CascadiaMono, LessonVideoDir=…\Ponial\lesson-video, BlenderExe=…\Blender52\…blender.exe.

**Telemetry.** Kind (порядок проверок = семантика): oom | disconnected | reject | node | disk | llm | ffmpeg | blender | timeout | other. «нет места на диске» → disk даже с «модель» в тексте; голая CUDA/HIP-ошибка → node не oom. Retryable: oom/disconnected/timeout. catch {} — история не роняет генерацию. Refine.cs зависит от тех же runs-файлов.

**Data-файлы сейчас.** recipes.json — 11 рецептов, начинается с // комментариев (нужен json_comments/json5). workflows\ — ComfyUI API-формат (не UI), кастомные ноды (DecimateMesh/BakeNormalMapFromMesh/ResolutionSelector/Duration). prompts\ — 10 файлов, {{BRAND}} в 7. voices\ — 21 txt-скрипт, json-профилей <id>.json сейчас 0 (схема в Voices.cs:5–13). queue\ — 0 задач (json+.bak идентичны). reviews\ — 7 карточек (пары/наборы).

**Команда `acp` — Rust-расширение (паритет «changed»).** `aistudio-rs acp` (ACP-адаптер, studio-api) — НОВАЯ относительно C#: команды `acp` в C# нет (CLI C#: make/ps/selftest/mcp/ui — п.9 таблицы). Решение 2026-12-06 — docs/decisions.md (запись «ACP-адаптер»); контракт ACP v1 stable — agentclientprotocol.com (`session/cancel` — из спецификации; мастер-промт:158 перечисляет 5 методов без него).
