# IMPLEMENTATION_PLAN — studio-rs

Формат: задачи с чекбоксами `[ ]`; у каждой — `ai_hours_min/max` (time_budget мастер-промта,
правила тимлида 1–6: разбивка анализ/навигация/подход/код/самопроверка/ревью ×N/скрытые баги/
улучшение/доки). Факт-часы — `WORKLOG.md`. Бюджет проекта: min 2600 / max 5200 ИИ-часов
(таблица фаз — `<time_budget>`; DoD фаз — Приложение C.7).

Surplus Hardening Gate (владелец, 06.12.2026; заменяет ~~правило улучшения~~): факт <
ai_hours_min → verify.ps1 + один точечный diff-аудит bug-hunter по диффу задачи; дефектов нет —
досрочное закрытие с пометкой «усиление не применимо»; дефекты есть — чинить в этом же коде.
Цикл бэклога: одна задача — одно свежее окно контекста сабагента + изолированное ревью
code-reviewer (read-only, без истории разговора) до закрытия.

---

## Фаза 0 — Харнес и репозиторий (бюджет фазы: 40–80 ИИ-часов; DoD C.7 «0 Харнес»)

- [x] 0.1 Репозиторий: git init, .gitignore, core.hooksPath (hb п.1) — ai_hours_min: 1, ai_hours_max: 2
- [x] 0.2 AGENTS.md ≤ 80 строк (hb п.2) — ai_hours_min: 2, ai_hours_max: 4
- [x] 0.3 CLAUDE.md: первая строка @AGENTS.md + маршрутизация (hb п.3) — ai_hours_min: 1, ai_hours_max: 2
- [x] 0.4 Скиллы `.agents/skills`: 6 локальных (pixel-style, pixel-motion + references,
      rust-testing, windows-proc, engine-adapters, parity-map) (hb п.4) — ai_hours_min: 6, ai_hours_max: 12
- [x] 0.5 Агенты `.claude/agents`: 10 шт с frontmatter и вердиктами (hb п.5) — ai_hours_min: 4, ai_hours_max: 8
- [x] 0.6 Хуки: pre-commit (fmt+clippy+build) + Stop-хук (verify) (hb п.6) — ai_hours_min: 2, ai_hours_max: 4
- [x] 0.7 `harness/verify.ps1` (hb п.7, C.1: гейты + size-gate + счётчик красных прогонов) — ai_hours_min: 3, ai_hours_max: 6
- [x] 0.8 START.bat / STOP.bat (hb п.8, C.3, Win11-контракт, порт 8191) — ai_hours_min: 2, ai_hours_max: 4
- [x] 0.9 Файлы плана и журналов: IMPLEMENTATION_PLAN, WORKLOG, PROMPTS, ralph_history (hb п.9) — ai_hours_min: 2, ai_hours_max: 4
- [x] 0.10 `harness/hydrate.ps1` → repo_snapshot.md (hb п.10, C.2) — ai_hours_min: 2, ai_hours_max: 4
- [x] 0.11 Scoped-правила по крейтам: AGENTS.md в каждом из 8 крейтов (hb п.11) — ai_hours_min: 2, ai_hours_max: 4
- [x] 0.12 Скелет workspace: Cargo.toml + 8 крейтов + бинарь aistudio-rs.exe (DoD: verify зелёный на скелете) — ai_hours_min: 6, ai_hours_max: 12
- [x] 0.13 Доки: docs/ (README, decisions, known-bugs, parity-map, STYLE, ARCHITECTURE), CHANGELOG, TODO, REPORT — ai_hours_min: 3, ai_hours_max: 6
- [x] 0.14 Официальный скилл gpui-kit: `npx skills add longbridge/gpui-kit` (локально, DISABLE_TELEMETRY=1);
      при отсутствии сети — записать UNKNOWN и написать свой минимум (hb п.4) — ai_hours_min: 2, ai_hours_max: 4
      — выполнено: установлены `gpui-kit` + `gpui-kit-design-guides` в `.agents/skills/` (+ копия в `.claude/skills/`),
      skills-lock.json, скоуп project; бан-паттерны (curl|sh, Invoke-Expression, TLS-bypass, .env) — чисто;
      оба SKILL.md прочитаны целиком; неиспользуемые vendor-каталоги (.kiro/.qoder/.trae) удалены.
- [x] 0.15 Независимое ревью фазы 0 (code-reviewer + rust-reviewer, свежий контекст, read-only)
      — ai_hours_min: 2, ai_hours_max: 4
      — проведено 2026-12-05: code-reviewer «правки (2)» → исправлено → «ок»; rust-reviewer «ок»
      (3 nit исправлены/записаны, 1 UNKNOWN — REPORT U4). Вердикты и решения тимлида — REPORT.md §9.

Примечание: сумма min задач фазы 0 (0.1–0.15) ≈ 40 ИИ-часа — нижняя граница бюджета фазы (40–80);
разница между фактом этой сессии и min закрывается правилом улучшения и циклами ревью (0.15).

## Фаза 1 — Реверс-инжиниринг (бюджет фазы: 120–240 ИИ-часов; DoD C.7 «1 Реверс»)

- [x] 1.1 Аудит 27 C#-файлов `D:\AI\app\src` (556 КБ, 7,6K строк) по-узкому (Grep; монолиты
      Program.cs/SelfTest.cs/Dashboard.cs не читать подряд) — read-only сабагенты можно параллелить — ai_hours_min: 8, ai_hours_max: 16 (8 параллельных read-only аудиторов)
- [x] 1.2 Аудит `D:\AI\app\web\index.html` (286 КБ) — по секциям — ai_hours_min: 4, ai_hours_max: 8
- [x] 1.3 Разбор recipes.json / app/workflows / app/prompts / app/voices / app/queue/queue.json / app/reviews — ai_hours_min: 3, ai_hours_max: 6
- [x] 1.4 SelfTest.cs (55 КБ) → чек-лист проверок с привязкой к модулям studio-core/media/cli
      → `docs/selftest-checklist.md` — ai_hours_min: 4, ai_hours_max: 8
- [x] 1.5 `docs/parity-map.md` — инвентарь всех 27 файлов + index.html + recipes/workflows + 10 пунктов <parity> (формат C.6) — ai_hours_min: 3, ai_hours_max: 6

Декомпозиция фазы 1 (тимлид, time_budget правило 1): min = 22 ИИ-часа (задачи 1.1-1.5), max = 44 - в бюджете фазы (120-240). Аудит: 8 параллельных read-only сабагентов; синтез (parity-map + selftest-checklist): main-session. Движки и папку D:\AI\app не трогать.

## Фаза 2 — Rust-каркас и портативный exe (бюджет фазы: 80–160 ИИ-часов; DoD C.7 «2 Каркас»)

DoD C.7 «2 Каркас»: cargo build 0/0; портативный exe стартует из чистой папки; все применимые
checks verification_gate зелёные (пропуски логируются); START/STOP работают по контракту;
daemon (--no-window) жив; CI зелёный; оптимизация размера exe записана.

Состояние (фаза 0): 8 крейтов; бинарь aistudio-rs (скелет: selftest работает, make/ps/mcp/ui → exit 1);
START/STOP.bat написаны под контракт --no-window (порт 8191, PID harness\service.pid, 0 сирот);
verify.ps1 GREEN; profile.release (opt-level "s"/lto/cgou=1, exe ~121 КБ). CI нет (.github нет,
remote нет). Daemon --no-window НЕ реализован (заглушка флаг не распознаёт — START уронит процесс).

Задачи (декомпозиция тимлида, time_budget правила 1–4; тимлид не пишет код — правило 5):

- [x] 2.1 Daemon-режим `--no-window` (studio-cli): bind TCP 127.0.0.1:8191 (Listen); один инстанс
      (порт + PID-лок); keep-alive (жив до STOP — решение фазы 0, НЕ самозакрытие C#); чистое
      завершение (порт освобождён, 0 сирот); порт занят → выход с сообщением. Минимальный HTTP-ответ
      допустим (полный API — фаза 7). Паритет C#: --no-window (Dashboard.cs:624, Mcp.cs:325), но демон
      персистентный. — ai_hours_min: 16, ai_hours_max: 32
      — выполнено 2026-12-05: демон --no-window (bind :8191, один инстанс порт-локом,
      персистентный до STOP, минимальный HTTP 200); 9 тестов; ревью code-reviewer «ок» +
      rust-reviewer «правки (1)» (CHANGELOG); усиление по правилу улучшения (+3 краевых
      теста, Ctrl+C задокументирован); verify GREEN (exit 0); commit f8f69d6. PID-лок
      со стороны демона — фаза 3 (make/ps).
- [x] 2.2 Портативный exe из чистой папки: build release → копировать exe в чистый temp (без D:\AI,
      без репозитория) → selftest + --no-window → внешних зависимостей нет; чинить, если нужны D:\AI/репо.
      — ai_hours_min: 6, ai_hours_max: 12
      — выполнено 2026-12-05: exe ПОРТАТЕЛЕН (DoD C.7 выполнен); независимая проверка тимлида:
      чистая папка (%TEMP%, вне D:\AI/репо) → selftest «ВСЁ OK» (exit 0) + --no-window :8191
      Listen + HTTP 200 + 0 сирот. Размер 176 КБ (вырос после 2.1 → тема 2.5); зависимость
      VCRUNTIME140.dll (VC++ Redist; UNKNOWN на голой Windows); crt-static отложен (размер).
      Код не менялся; усиление не применимо (верификация независимая и полная).
- [x] 2.3 START/STOP по контракту: тест с daemon — START.bat (поднял демон, PID-файл, :8191 Listen) +
      STOP.bat (убил, 0 сирот, порт свободен); E2E через Start-Process -Wait -PassThru; чинить контракт.
      — ai_hours_min: 6, ai_hours_max: 12
      — выполнено 2026-12-06: START/STOP по контракту; фикс START.bat:15 — Start-Process
      получил -WindowStyle Hidden (аналог C# WindowStyle=Hidden, Dashboard.cs:624) — окно
      консоли демона скрыто (IsWindowVisible=False). Независимая проверка тимлида (командой
      START.bat:15): :8191 Listen + HTTP 200 + STOP.bat → 0 сирот / порт свободен / PID-файл
      удалён; E2E сабагента 4× + перезапуск при TIME_WAIT — успешен (SO_REUSEADDR не добавлен —
      решение тимлида). Rust не менялся; усиление не применимо (точечный фикс). Наблюдение:
      START.bat:18 открывает браузер — решение владельца.
- [x] 2.4 CI: verify.ps1 = локальный CI-гейт (Stop-хук) зелёный; создать .github/workflows/ci.yml
      (fmt/clippy/build/test) на будущее (remote); трактовку «CI зелёный» (локальный гейт) — владельцу.
      — ai_hours_min: 8, ai_hours_max: 16
      — выполнено 2026-12-06: verify.ps1 GREEN (exit 0; независимая проверка тимлида): fmt/
      clippy/build/test (9/9 studio-cli)/ui-headless/selftest/orphans/hex-gate PASS; size-gate
      SKIP ×2 (нет файлов промптов в workspace — залогировано, SKIP ≠ PASS); red_streak 0.
      Создан .github/workflows/ci.yml («спящий» актив, remote нет): windows-latest, ветка master,
      fmt --check → clippy -D warnings → build --release → test --workspace; без секретов/
      сторонних actions; тулчейн — rust-toolchain.toml. Трактовка «CI зелёный» в DoD = локальный
      гейт verify.ps1 (выносит владелец). Rust не менялся; усиление не применимо. Находка (не
      чинили — harness фиксирован): verify.ps1 SKIP size-gate не инкрементирует счётчик пропусков
      — долг в TODO.md.
- [x] 2.5 Оптимизация размера exe записана: замер (target/release), profile.release (+ рассмотреть
      strip/panic="abort"), запись в REPORT.md/docs; size-gate зелёный. — ai_hours_min: 4, ai_hours_max: 8
      — выполнено 2026-12-06: exe 176 640 Б (172,5 КБ) → 163 328 Б (159,5 КБ), −7,5%.
      [profile.release]: + panic="abort" (весь выигрыш) + strip=true (на msvc no-op — 0 Б,
      оставлен по цитате мастер-промта стр. 337); opt-level="z" отклонён (замер −2 КБ; стр. 337
      фиксирует "s"). Запись — REPORT.md §10. Численного бюджета exe в мастер-промте нет
      (UNKNOWN U5; perf-auditor фиксирует порог до фазы 4+). Уточнение: size-gate verify.ps1 —
      гейт строк промптов, не размера exe. verify.ps1 GREEN (exit 0; независимый прогон тимлида).
      Rust-код не менялся; усиление не применимо (профиль оптимален в рамках задачи).
- [x] 2.6 Финальный гейт: verify.ps1 зелёный N подряд + cargo build 0/0; запись DoD фазы 2 в
      WORKLOG/REPORT (SKIP ≠ PASS для живого железа). — ai_hours_min: 2, ai_hours_max: 4
      — выполнено 2026-12-06: финальный гейт фазы 2. verify.ps1 зелёный 3 прогонов подряд
      (exit 0 ×3, red_streak 0); cargo build 0/0 (clippy -D warnings + build). DoD C.7 «2
      Каркас» — все применимые пункты закрыты (REPORT.md §11). SKIP ≠ PASS: пропуски size-gate
      ×2 + ui-headless 0 тестов залогированы. Живое железо (GPUI-окно) — фазы 4–6. Фаза 2
      закрыта; усиление не применимо (гейт-задача, кода нет). На подтверждение владельцу:
      трактовка «CI зелёный» = локальный гейт.

Декомпозиция: Σmin 42 / Σmax 84 — в бюджете фазы (80–160; фаза 0 уже построила скелет, остаток < полной
оценки фазы). Порядок: 2.1 (daemon) → 2.2/2.3 (портативность/START-STOP, зависят от daemon) →
2.4/2.5 (CI/размер, параллельно) → 2.6 (гейт). Ревью: code-reviewer/rust-reviewer (изолированно,
read-only); verify-гейт; правило улучшения (3).

## Фазы 3–12

Смотреть `<time_budget>` (min/max по фазам) и C.7 (DoD). Задачи декомпозируются тимлидом
перед выдачей; порядок — `<order_of_work>` (вертикальный срез как можно раньше).
Живое железо владельца (фазы 4 — движки, 10 — cutover): в чистом окружении пункты DoD
помечать SKIP с причиной «отложено до cutover» (SKIP ≠ PASS); движки без владельца не запускать.

### Фаза 3 — Доменное ядро (studio-core/queue): рецепты, песочница, очередь, настройки, проекты

DoD C.7 «3 Ядро» (мастер-промт:608): unit-тесты recipes/настроек/проектов/песочницы/лицензий/очереди
зелёные; тест песочницы падает в BuildJob до `JobQueue.Add`. Фаза 3 — чистая доменная логика, живое
железо НЕ нужно (DoD достижим в чистом окружении; SKIP-пункты не требуются). Числа (пути, пороги) —
из конфига (AGENTS.md), в задачах не финализируются. Бюджет фазы 240–480 ИИ-часов (time_budget L71).
Зависимости: 3.2/3.3 используют модели 3.1; 3.6 — после всех; фасад фазы 7 (7.1) требует фазу 3
(песочница/BuildJob, studio-core). Порядок: 3.1 → 3.2 → 3.3 → (3.4 ∥ 3.5) → 3.6.

- [x] 3.1 Доменные модели и рецепты (studio-core)
      Recipe: Kind=Images|Videos|Audio|3d|Text; Engine=comfy|tts|film|mesh|none (parity-map:63).
      LicenseOk — 7 условий дословно C# (Recipes.cs:254–261; при порте НЕ сужать — parity-map:55);
      Commercial — производное (Recipes.cs:300; флага commercial в recipes.json нет — решение 05.12 C7).
      Плагины, WorkflowPatch. recipes.json — JSON с // комментариями (нужен json_comments; 11 рецептов,
      parity-map:121). Резолв промптов: Projects.PromptPath (Projects.cs:98–104: promptsDir проекта →
      app prompts). Тесты: таблица истинности LicenseOk (7 условий), загрузка/валидация рецептов.
      Разбивка: анализ 3–5, навигация 2–3, подход 2–3, код 6–10, самопроверка 2–3, ревью ×5–8 = 8–12,
      скрытые баги 2–4, доки 1 → точная сумма частей (правило 4) — ai_hours_min: 26, ai_hours_max: 41

- [x] 3.2 Песочница + BuildJob (studio-core)
      promptFile/textFile/extraFile вне песочницы ({AiRoot}=D:\AI и папки проектов) → отказ
      (Program.cs:244/252/268 — дословные сообщения parity-map:30–32). BuildJob — единая точка входа
      (Program.cs:204–332; вызывается из Enqueue:188, JobQueue.Load:56, QueueOps.SetVoice:66,
      RunItem:378; проверки песочницы/лицензий НЕ дублируются — parity-map:62).
      DoD-тест: тест песочницы ПАДАЕТ в BuildJob до JobQueue.Add (мок-тесты на сломанном коде — бан).
      Разбивка: анализ 3–4, навигация 2–3, подход 2–3, код 5–8, самопроверка 2–3, ревью ×5–8 = 8–12,
      скрытые баги 2–3, доки 1 → точная сумма частей (правило 4) — ai_hours_min: 25, ai_hours_max: 37

- [x] 3.3 Очередь (studio-queue)
      Атомарный queue.json: tmp=file+".tmp" → WriteAllText(tmp) → File.Replace(tmp,file,file+".bak",
      ignoreMetadataErrors:true) (Queue.cs:115–138). Восстановление из .bak (Queue.cs:80–84;
      SelfTest.cs:497 «битый queue.json не поднялся из .bak»). Error-карточка: job null + waiting/paused
      → Status="error" при Load/перезапуске, НЕ на клике ▶ (Queue.cs:106; parity-map:38,50).
      id задачи = Guid "N"[..8] — 8 hex, создаёт очередь не BuildJob (Queue.cs:30; parity-map:56).
      Auto НЕ сериализуется — после перезапуска даже одиночные ждут ▶ (parity-map:57).
      QueueOps: bulk (голос/пауза/снять паузу) у не начатых, лимит 500 (QueueOps.cs; parity-map:118).
      Тесты: атомарная запись, .bak-восстановление, error-карточка, id, Auto не сериализуется.
      Разбивка: анализ 3–4, навигация 2–3, подход 2–3, код 6–10, самопроверка 2–3, ревью ×5–8 = 8–12,
      скрытые баги 2–4, доки 1 → точная сумма частей (правило 4) — ai_hours_min: 26, ai_hours_max: 40

- [x] 3.4 Настройки (studio-core)
      settings.json (ВСЕ числа), производные пути, дефолты (Settings.cs, 124 строк; parity-map:109).
      Тесты: дефолты, производные пути, числа только из конфига.
      Разбивка: анализ 2–3, навигация 1–2, подход 1, код 3–5, самопроверка 1–2, ревью ×3–5 = 3–6,
      скрытые баги 1–2, доки 0.5 → точная сумма частей (правило 4) — ai_hours_min: 12.5, ai_hours_max: 21.5

- [x] 3.5 Проекты (studio-core)
      Реестр проектов = корни песочницы, бренды, стили (Projects.cs, 195 строк; parity-map:106).
      PromptPath (Projects.cs:98–104) — связь с 3.1. Тесты: реестр, корни песочницы, PromptPath.
      Разбивка: анализ 2–3, навигация 1–2, подход 1, код 3–5, самопроверка 1–2, ревью ×3–5 = 3–6,
      скрытые баги 1–2, доки 0.5 → точная сумма частей (правило 4) — ai_hours_min: 12.5, ai_hours_max: 21.5

- [x] 3.6 Зелёные тесты + срез чек-листа (studio-core tests)
      unit-тесты всех 6 областей зелёные (DoD). Проверки SelfTest.cs (601 строк; 125 самопроверок)
      по recipes/queue/sandbox/licenses/settings/projects → docs/selftest-checklist.md (СРЕЗ; полный
      порт SelfTest — фаза 8). Мутация-принцип: сломал код — тест покраснел (DoD C.7 «8 Тесты»).
      Разбивка: анализ 2–3, навигация 2–3, подход 1–2, код 4–8, самопроверка 2–3, ревью ×5 = 5–8,
      скрытые баги 2–4, доки 1 → точная сумма частей (правило 4) — ai_hours_min: 19, ai_hours_max: 32

- [x] 3.7 CLI make — dry-run (studio-cli)
      добавлена при приёмке: закрыт хвост order_of_work п.3 (CLI make dry-run) — gap, вне
      изначальной декомпозиции фазы 3 (Σ ниже — сумма 3.1–3.6). `make`: parse → payload
      (24 ключа, порядок C#) → BuildJob → JobQueue::add (путь Enqueue окна, parity-map:62);
      коды 0/1/2 паритет; справка/«QUEUED»/sandbox-отказ дословно (Program.cs:1325/1422/244).
      Interim до фазы 7 (прямая запись queue.json, не HTTP api/run) — decisions.md; гонка+
      degraded — known-bugs [Open]. 18 тестов studio-cli (real temp, моков нет), мутации ×3;
      изолир. ревью 98abe27c «ГОТОВО» (свой E2E бинарника). Факт-часы — WORKLOG.

Декомпозиция: Σmin 121 / Σmax 193 ИИ-часов — точная сумма частей каждой задачи (правило 4
мастер-промта:91: задача не может стоить меньше суммы min-частей). Честно о бюджете: бюджет фазы 3
240–480 (time_budget L71); core-задачи (121/193) его не вычерпывают — Σmin 121 ниже нижней границы
240, Σmax 193 ниже верхней 480; остаток покрывает «расширение фазы 3» (ниже) и резерв на скрытые
баги. Факт-часы — WORKLOG.

#### Расширение фазы 3 (ОТЛОЖЕНО — уточнить после панели и закрытия core-DoD)

За пределами DoD C.7 «3 Ядро» — файлы studio-core из инвентаря (parity-map:93–126): Reviews (Эло
K=32 старт 1000, Reviews.cs 442), Keep (★Важно, AutoCleanDays=7, 318), Gallery (превью ffmpeg, 232),
Lab (A/B promote/rollback, 221), Dict (ударения, 118), Voices (реестр app\voices\<id>.json; json-
профилей сейчас 0 — схема в Voices.cs, 103), Telemetry (runs/*.json, 69), GraphUi (API→UI мост
холста, 177), Refine (Refine3D, 91), Lesson/Film (урок film: demo/script/voice/timing/render/montage,
Lesson.cs 621 + Film.cs 171; Recipe.Steps — только UI, parity-map:58). Предложение тимлида:
планировать ПОСЛЕ закрытия core-DoD фазы 3 ИЛИ влить в нужные фазы (6 UI — compare/library; 7 API —
review_create/review_result MCP-tools; 8 Тесты — SelfTest порт). MediaPlugin-интерфейс — уточнить
после результатов панели (D:\AI\docs\RESEARCH-MEDIA-2026-12-06.md): может добавить задачу в 3.x или
в фазу 4.

### Фаза 5 — Стилевой файл (studio-theme): пиксельные примитивы + 17 шаблонов (DoD C.7 «5 Стилевой файл»; п.4 order_of_work)

DoD: studio-theme + пиксельные примитивы (дизер 4×4) + showcase всех 17 шаблонов; ui-qa прошёл
showcase (визуальная часть — фаза 6, gpui не подключён). Числа — только из <design_system>
(ПРОМПТ:168–231, :557–592) + бриф «Котик» (:40–47). gpui/gpui-kit/serde на уровне workspace НЕ
подключены ([workspace.dependencies] нет) → крейт zero-deps; решение о wiring — тимлид
(prerequisite фазы 6, decisions 2026-12-06).

- [x] 5.1 studio-theme — токены + пиксельные примитивы + showcase 17 шаблонов — выполнено 2026-12-06
      (автор 3bd9a538, ревью 27870c5a «ГОТОВО»): zero-deps; theme/pixel.json (схема C.5 :557–590);
      tokens.rs-зеркало с якорями + 7 тестов сверки через minijson #[cfg(test)]; 17 шаблонов
      (порядок :188); Bayer 4×4 стандартная (B2→B4); outline_1px 4-соседство; sprite_shade
      свет/тень; integer_scale/nearest анти-слоп; WCAG 2.1 (мин 3.28 = :592); showcase headless
      (17 per-template + 3 агрегатных, ResolvedBlock-формат под ui-qa §7); 70 тестов; мутации ×4;
      ASSUMPTIONS (skeleton=Pending, тост, mapping кнопки, 4-соседство) — подтвердить фазе 6/
      владельцу. Детали — CHANGELOG/decisions/REPORT §18.

### Фаза 7 — API и мосты: ACP-адаптер + единый MCP-контур (ЧЕРНОВИК для тимлида)

Архитектура зафиксирована в `docs/decisions.md` (записи 2026-12-06: ACP-адаптер, единый
MCP-контур, разрешения, hydrate+verify как MCP-tools, watchdog, универсальные AGENTS.md/skills,
общий контекст моделей). Фаза 7 по `<time_budget>` (мастер-промт:76): бюджет 120–240 ИИ-часов
и покрывает HTTP-часть — задачи ниже (черновик архитектора, 2026-12-06) её не вычерпывают;
финальная декомпозиция и пересчёт min/max — за тимлидом (time_budget правила 1–2, план §«Фазы 3–12»).
Зависимости: 7.1 требует фазу 3 (песочница/BuildJob, studio-core); 7.2/7.3 работают на скелете
фасада сразу; реальная генерация через `generate` — с фазы 3 (очередь), живые движки — фаза 4
+ железо владельца (в чистом окружении e2e-генерации помечать SKIP, движки не запускать).
Порядок: 7.1 → (7.2 ∥ 7.3) → 7.4 ∥ 7.5 → 7.6 → 7.7. Числа (порт моста, таймауты, пороги
watchdog, лимиты ресурсов) — из конфига (AGENTS.md), в задачах не финализируются.

- [ ] 7.1 (черновик) Фасад студии — единый сервисный слой studio-api для всех мостов
      (HTTP/MCP/ACP): постановка в очередь (enqueue=true; «start» не принимается — ▶ только
      владелец, parity-map.md:53), чтение очереди/health/рецептов; генерация — только через
      BuildJob (единая точка входа, parity-map.md:62); политика разрешений ask/never/deny
      из конфига + журнал аудита (мастер-промт:631). Разбивка: анализ 2–4 ч, навигация 1–2 ч,
      подход 1–2 ч, код 4–8 ч, самопроверка 1–2 ч, ревью ×5 = 5–10 ч, скрытые баги 2–4 ч,
      доки 1 ч → точная сумма частей (правило 4) — ai_hours_min: 17, ai_hours_max: 33
- [ ] 7.2 (черновик) MCP-сервер (studio-api, модуль `mcp`): `aistudio-rs mcp`, stdio JSONL
      (построчный JSON-RPC 2.0 — паритет C# Mcp.cs:135-166); `initialize`, `tools/list`,
      `tools/call`; 13 паритет-инструментов (parity-map.md:61; в MCP — `text_file`, НЕ
      `prompt_file` — parity-map.md:48); неизвестный метод → -32601; уведомления без ответа;
      whitelist аргументов инструментов; демон не поднят — поднять (--no-window; Mcp.cs:325,
      урок Р23); e2e — файловый редирект, не pipe (known-bugs: EPERM). Разбивка: анализ 2–4 ч,
      навигация 1–2 ч, подход 1 ч, код 8–12 ч (13 инструментов), самопроверка 2–3 ч,
      ревью ×5–8 = 8–16 ч, скрытые баги 2–4 ч, доки 1 ч → точная сумма частей (правило 4) —
      ai_hours_min: 25, ai_hours_max: 43
- [ ] 7.3 (черновик) ACP-адаптер (studio-api, модуль `acp`): `aistudio-rs acp`, stdio
      JSON-RPC 2.0; контракт ACP v1 (stable): `initialize`, `session/new`, `session/prompt`,
      `session/update`, `session/request_permission` — эти 5 из мастер-промта:158;
      `session/cancel` — из спецификации ACP v1 (agentclientprotocol.com), не из цитаты;
      agent-capabilities (promptCapabilities; tool-calls через фасад 7.1); сверка
      совместимости с v2 (существование v2 подтверждено вебом 2026-12-06 — детали v2
      UNKNOWN до сверки); e2e: тестовый stdio-клиент; живой клиент (Orca/Cursor) — на железе
      владельца, иначе SKIP с причиной. Разбивка: анализ 3–5 ч (спецификация — новая
      территория), навигация 1–2 ч, подход 2–3 ч, код 8–12 ч, самопроверка 2–3 ч,
      ревью ×8 = 8–16 ч (сложная — 8 циклов, time_budget правило 2), скрытые баги 2–4 ч,
      доки 1 ч → точная сумма частей (правило 4) — ai_hours_min: 27, ai_hours_max: 46
- [ ] 7.4 (черновик) MCP-tools харнеса: `repo_snapshot` (обёртка harness/hydrate.ps1,
      read-only, без аргументов) и `verify` (обёртка harness/verify.ps1: whitelist имён
      гейтов, никакого произвольного shell и пользовательских аргументов, таймаут из конфига,
      лок «один verify разом»; запуск cargo — НЕ напрямую из studio-api (границы api →
      core+queue+media: studio-proc недоступен) — делегирование живому daemon (в нём
      studio-proc: Job Object, лимиты ресурсов из конфига, 0 сирот) либо фиксированному
      harness-скрипту; лог logs/verify.log, red_streak общий с харнесом). Тесты: аргумент
      вне whitelist → отказ; таймаут → прерывание без сирот. Разбивка: анализ 2–3 ч,
      навигация 1 ч, код 4–6 ч, самопроверка 1–2 ч, ревью ×5 = 5–8 ч, скрытые баги 1–2 ч,
      доки 1 ч → точная сумма частей (правило 4) — ai_hours_min: 15, ai_hours_max: 23
- [ ] 7.5 (черновик) Watchdog вызовов инструментов: одинаковый вызов (имя + хеш аргументов)
      N раз за окно → останов вызова (isError с объяснением) + отчёт владельцу (журнал
      инцидента + уведомление; политика сессии — из конфига). N и окно — из конфига
      (значения задаёт тимлид). Место — фасад 7.1 (MCP/ACP/HTTP единообразно); не путать с
      процессным watchdog studio-proc. Тесты: зацикливание → останов + отчёт; легитимные
      повторные вызовы (разные аргументы/окно) не режутся. Разбивка: анализ 1–2 ч,
      навигация 1 ч, код 2–4 ч, самопроверка 1 ч, ревью ×5 = 5–8 ч, скрытые баги 1–2 ч,
      доки 0.5 ч → точная сумма частей (правило 4) — ai_hours_min: 11.5, ai_hours_max: 18.5
- [ ] 7.6 (черновик) Контракт универсальных AGENTS.md/skills + скилл `studio-access`
      (`.agents/skills/`, frontmatter agentskills.io, hb п.4): как ЛЮБОЙ клиент подключается —
      repo_snapshot → задача → queue_status; точки входа ACP/MCP; правило «генерация только
      очередью, ▶ владелец». Обновить docs/README.md и docs/ARCHITECTURE.md (секции MCP/ACP);
      зеркало `.claude/skills/` — только `npx skills update` (docs/README.md:19-22).
      Разбивка: анализ 1 ч, подход 0.5–1 ч, код/текст 1–2 ч, самопроверка 0.5 ч,
      ревью ×3 = 3–4 ч (тривиальная — 3 цикла), доки 0.5 ч → точная сумма частей (правило 4) —
      ai_hours_min: 6.5, ai_hours_max: 9
- [ ] 7.7 (черновик) E2E-гейт фазы 7 (часть ACP/MCP): MCP `initialize` + `tools/call` с
      файлом вне песочницы → корректный isError (мастер-промт:272); ACP session/new +
      session/prompt; watchdog-сценарий; verify-tool: гейт вне whitelist → отказ; DoD C.7
      «7 API» (мастер-промт:613) — в отчёт с фактическими часами (WORKLOG). HTTP-часть DoD —
      отдельная декомпозиция тимлида. Разбивка: анализ 1–2 ч, навигация 1 ч, код 2–4 ч,
      самопроверка 1 ч, ревью ×5 = 5–8 ч, скрытые баги 1–2 ч → точная сумма частей (правило 4) —
      ai_hours_min: 11, ai_hours_max: 18

Декомпозиция (черновик): Σmin 113 / Σmax 190.5 ИИ-часов — точная сумма частей каждой задачи
(правило 4 мастер-промта:91: задача не может стоить меньше суммы min-частей). Честно о бюджете:
ACP/MCP-часть НЕ покрывает нижнюю границу фазы 7 (120; мастер-промт:76) — Σmin 113 < 120,
значит HTTP-часть фазы 7 (отдельная декомпозиция тимлида) должна дать ≥ 7 мин-часов, чтобы
фаза достигла нижней границы бюджета; Σmax 190.5 < 240 — запас на HTTP-часть и скрытые баги
укладывается в верхнюю границу фазы.
Ревью изолировано (code-reviewer/rust-reviewer, свежий контекст); verify-гейт на каждую
задачу; Surplus Hardening Gate — по правилу 3. Задачи НЕ выдавать до утверждения тимлидом
(черновик архитектора 2026-12-06; UNKNOWN — v2-совместимость ACP, см. 7.3).

## Отложенное / неизвестное

- Пиксельные headless-диффы gpui-kit: проверено на фазе 0 — в доках скилла
  растеризации/пиксель-диффов нет; headless-тесты = семантические утверждения
  (state/focus/bounds/AccessKit, `#[gpui_kit::test]`, `TestAppContext`,
  `TestWindowExt`). Требование снято (инж. стандарт 5); запись — REPORT.md.
- Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4) — сейчас только pedantic.
- `docs/deferred.md` — создаётся при первой эскалации красных прогонов (review_loops п.8).