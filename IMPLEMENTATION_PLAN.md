# IMPLEMENTATION_PLAN — AIS

Срез работы 26.12.2026 с открытой приёмкой приведён в [состоянии фазы 1](docs/AIS-2.0-LOOP-STATE.md). Проверки примера отделены от выпуска студии. Критерии приведены в [брифе](examples/motion-ru/BRIEF.md).

Для текущего запуска используйте [README](README.md). Названия бинарников
в закрытых этапах сохранены на дату выполнения.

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

### Фаза 6 — UI на studio-theme: 6 воркспейсов на GPUI (декомпозиция 08.12.2026; DoD C.7 «6 UI»)

DoD C.7 «6 UI» (мастер-промт:612): 6 воркспейсов на шаблонах; доступность (FocusView/AccessKit)
зелёная; обе темы × 3 ширины; анимации уважают reduced-motion; в `studio-ui` нет hex (гейт жив).
Бюджет фазы (`<time_budget>` L75): 400–800 ИИ-часов. Зависимости: фаза 5 (токены, 17 шаблонов —
готовы), фаза 3 (модели), 6.0b/7.x (`studio-api::read` — модель чтения), фаза 7 — НЕ обязательна:
UI читает фасад В ПРОЦЕССЕ (`ReadFacade`), а не через HTTP (граница `ui → core+theme+api`).
Порядок: 6.0 → 6.1 → 6.2 → (6.3 ∥ 6.4) → 6.5. Числа (размеры, отступы, тайминги) — только из
`studio-theme`/`Settings`; хардкод и hex — бан (verify hex-gate). Владелец нажимает ▶ сам:
в UI НЕТ кнопок start/pause/resume/stop.

- [x] 6.0 GPUI-шов + оболочка (studio-ui) — выполнено 08.12.2026
      `[workspace.dependencies] gpui-kit = "0.13"` (D-P6-1); studio-ui получает gpui-kit +
      studio-theme/core/api; модуль оболочки: `Tab` (6 вкладок, порядок = Tab-порядок фокуса,
      `next`/`prev` замыкаются), `Shell` (проект в шапке, вкладка, тема, палитра из
      `studio_theme::Palette`), конвертер цвета `gpui_color` (каналы без потерь), переключатель
      темы и строка статуса (AccessKit-роль Status) — на ней стоят headless-тесты. Тесты:
      4 юнит (порядок вкладок, стартовое состояние, смена темы/вкладки, цвет) + headless
      `tests/ui.rs` (рендер → клик по вкладке → клик по теме → статус). Гейт — `ui-headless`
      в `verify.ps1` (был пустой крейт). Содержимое вкладок — 6.1–6.4.
      ФАКТ 08.12: `[workspace.dependencies] gpui-kit = "=0.11.0"` (D-P6-1: 0.12+ зовёт
      нестабильный `str::trim_prefix` — сборка на stable 1.98 падала на gpui-pre-macros, проверено);
      `studio-ui` — `Tab` (6 вкладок, `next`/`prev` замкнуты), `Shell` (шапка с проектом,
      переключатель темы, пустое состояние, строка статуса), все цвета/отступы/кегли — из
      `studio-theme` (`gpui_color`, `SPACING_STEPS_PX`, `TYPE_SCALE_PX`); hex-гейт зелёный.
      Тесты: 4 юнит + headless `tests/ui.rs` (рендер → клик по вкладке → клик по теме → статус;
      `.test_support()` на трёх id — D-P6-2). Первый verify дал RED на fmt и clippy
      (`too_many_lines` в `render`) — разбито на `header`/`tab_row`/`content`/`status_line`; второй
      прогон GREEN, `ui-headless` PASS. Окно-бинарник и `aistudio-rs ui` — 6.1+ (TODO).
      — ai_hours_min: 15, ai_hours_max: 25 (факт ≈1.9 — WORKLOG; commit 9ecadcd)
- [x] 6.1a Запуск окна: бинарник `aistudio-rs-ui` + субкоманда `aistudio-rs ui` — выполнено
      09.12.2026 (приёмка незакоммиченного UI-старта как ОТДЕЛЬНОЙ задачи; план восстановления
      `D:\AI\docs\TODO_PATH.md`, P0-B). Код окна один: `studio_ui::run` зовут оба входа
      (D-P6-5). P0-B.2: `.expect` убран из библиотеки — `run` возвращает типизированный
      `RunError` (`WindowOpen`/`WindowNotOpened`), пользовательское сообщение делает
      бинарник/CLI. P0-B.3: начальная геометрия 1280×800 — утверждённое исключение
      (decisions.md 09.12.2026), закреплено тестом `window_geometry_is_approved_exception`.
      P0-B.4 тесты: разбор `ui` (CLI), одна функция двух входов, сообщения ошибок, геометрия.
      P0-B.5 визуальный smoke — только владелец (одно окно, закрытие, 0 сирот, обе темы,
      DPI 100%/125%, без браузера и движков). 6.1 «Создать» НЕ завершена: нет формы
      ReadFacade, брифа, выбора рецепта, enqueue. — бюджет не закладывался (ретро-приёмка
      WIP); факт — WORKLOG; commit — этот же коммит (см. git log)
- [x] 6.1b «Создать»: форма поверх `ReadFacade` — выполнено 09.12.2026 (веха B, срез
      `D:\AI\docs\TODO_PATH.md`). Поля: проект/рецепт (выбор из модели фасада), тема, бриф,
      разрешённые параметры рецепта (`RecipeInfo::options` — фиксированный пул
      `create::OPTION_KEYS`, рендерятся только разрешённые); значения/лимиты — из модели/
      Settings (дефолт count подставляет BuildJob из `Settings::default_count`, UI не
      дублирует). Submit → payload (паритет C# JsonObject, Program.cs:186) →
      `ReadFacade::enqueue` (BuildJob — единая точка входа) → «QUEUED {id}»; ошибки
      дословны (`ApiError` transparent к BuildError, Program.cs:309). start/pause/resume/
      stop НЕТ (правило 4 — регресс-тест `create_has_no_start_controls`). Wiring:
      `studio_api::read::open_app` (паритет `daemon::prepare`: ensure_dirs + queue.load —
      старт создаёт каталог app\queue, Queue.cs:78; без load первая запись падала os error 3);
      `default_settings_path` — единственный источник (копия studio-cli снята). Тесты:
      8 юнит (payload/числовые параметры/дословная ошибка/подписи) + 7 headless (ввод →
      state → enqueue в реальный queue.json фикстуры, пустой бриф — дословно, нет
      запрещённых кнопок, обе темы); мутация (ключ payload «text»→«idea») — тест покраснел,
      файл восстановлен (SHA256), повторный прогон зелёный. 6.1 остаётся открытой: пиксельные
      шаблоны card/button/input из studio-theme + визуальная приёмка (6.5). — бюджет не
      закладывался (срез вехи B); факт — WORKLOG; commit — этот же коммит (см. git log)
- [x] 6.2 Вкладка «Очередь»: снимок очереди и операции владельца — выполнено 09.12.2026
      (веха B, срез `D:\AI\docs\TODO_PATH.md`). Снимок через `ReadFacade::queue_snapshot()`
      (позиции/статусы/темы/группы/рецепты — из модели; UI не читает queue.json напрямую);
      сводка счётчиков и «ждёт ▶ владельца» (флаг running — только чтение); error-карточки
      дословно (Queue.cs:106); пустая очередь — явное пустое состояние. Операции владельца
      только безопасные: cancel (Queue.cs:295–306 — waiting/paused) и bulk pause/unpause
      (QueueOps.cs — только не начатые); ▶ и запуск движков НЕТ (правило 4 — регресс-тест
      `queue_tab_no_start_controls`). Статусы pass-through (неизвестная строка queue.json
      видна как есть). Тесты: 2 юнит (подписи статусов + предикаты операций) + 5 headless
      (пустой список, сортировка по позициям, cancel, hold pause/resume, регресс правила 4);
      мутация (перестановка Pause↔Unpause) — тест покраснел, восстановлен (SHA256), зелёный.
      Экспорт `KnownQueueStatus`/`BulkOp` через studio-api (граница ui → api). — бюджет не
      закладывался (срез вехи B); факт — WORKLOG; commit — этот же коммит (см. git log)
- [x] 6.3 Вкладки «Результаты» и «Сравнить» — выполнено 09.12.2026 (веха B, срез
      `D:\AI\docs\TODO_PATH.md`). «Результаты»: галерея файлов результата задач из снимка
      очереди — только через песочницу фасада (`allowed_output_file`), произвольные пути не
      допускаются; отсутствующий файл явно помечен («файла нет»), вне песочницы — пометка
      («вне песочницы»); пустая галерея — явное пустое состояние; превью отложены (честный
      плейсхолдер, нет image-зависимости — визуальная приёмка 6.5). «Сравнить»: карточки
      `app\reviews\<id>.json` через новый метод фасада `reviews()` (вид 1 «пары» / вид 2
      «набор», формат — шапка `app/src/Reviews.cs`); отсутствие решения владельца — «ждёт
      решения владельца», не автоматический «лучший» (правило 6); битый файл — причина
      дословно (честность, не молчаливый пропуск); порядок детерминированный (по имени
      файла). Фасад только читает (решение пишет владелец). Тесты: 3 юнит фасада (пустой
      каталог/карточки/битый файл) + 1 юнит песочницы (Ok/Missing/OutsideSandbox) + 4
      headless (пустые галереи, «ждёт»/«решение принято», битый файл); мутация (decided
      всегда false) — тест покраснел, восстановлен (SHA256), зелёный. — бюджет не
      закладывался (срез вехи B); факт — WORKLOG; commit — этот же коммит (см. git log)
- [ ] 6.1 Вкладка «Создать»: бриф, рецепт, параметры (шаблоны card/button/input из studio-theme)
      Модель — `ReadFacade` (рецепты/проекты/настройки); постановка — только `enqueue` (BuildJob),
      ответ `QUEUED <id>`; пустой бриф — отказ с дословным текстом; нет hex, только токены.
      Тесты: ввод → state → focus → layout → AccessKit; пустое состояние. — 40/70
      [Исходная декомпозиция фазы 6. ФУНКЦИОНАЛЬНАЯ часть выполнена срезом 6.1b (веха B,
      09.12.2026): форма поверх ReadFacade, enqueue, дословный отказ, тесты. ОСТАЁТСЯ
      пиксельная часть — шаблоны card/button/input из studio-theme (вместе с визуальной
      приёмкой 6.5c; headless вычисленные стили не раскрывает — сверка ui-qa на живом окне).]
- [ ] 6.2 Вкладка «Очередь»: `QueueRow` на шаблоне queue-item, прогресс дизером 4×4
      Статусы/группы/позиция/«ждёт ▶»; cancel/hold/bulk — операции владельца (фасад), start НЕТ.
      Тесты: строки по снимку, пустая очередь (empty-state), сортировка. — 40/70
      [Исходная декомпозиция фазы 6. ФУНКЦИОНАЛЬНАЯ часть выполнена срезом 6.2 (веха B,
      09.12.2026): снимок очереди, позиции/статусы/группы, «ждёт ▶», cancel/hold/bulk через
      фасад, регресс правила 4. ОСТАЁТСЯ пиксельная часть — `QueueRow` на шаблоне queue-item
      + прогресс дизером 4×4 (визуальная приёмка 6.5c).]
- [ ] 6.3 Вкладки «Результаты» и «Сравнить»: галерея и карточки вкуса
      Сетка превью (`/api/thumb`-путь, только output/runs), карточки `app/reviews/<id>.json`
      (решение владельца не в чате — правило 6). Тесты: выбор, отметка выбора, пустое состояние. — 35/60
      [Исходная декомпозиция фазы 6. ФУНКЦИОНАЛЬНАЯ часть выполнена срезом 6.3 (веха B,
      09.12.2026): галерея через песочницу фасада, карточки reviews() через фасад, «ждёт
      решения владельца» (правило 6). ОСТАЁТСЯ пиксельная часть — сетка превью (`/api/thumb`,
      image-зависимость) + отметка выбора (визуальная приёмка 6.5c).]
- [x] 6.4 Вкладки «Настройки» и «Что работает» — выполнено 09.12.2026 (веха B, срез
      `D:\AI\docs\TODO_PATH.md`). «Настройки»: строки чисел и путей ТОЛЬКО из модели фасада
      (`settings::rows` — 10 полей `SettingsView`, порядок детерминированный; числа из
      конфига, UI не дублирует); `load_warning` дословно баннером `settings-warning`
      (честный фолбэк — владелец видит причину, Settings.cs:85/109–111); контролов правки
      НЕТ (фасад read-only 6.0b; правка настроек — отдельная задача 6.4b: валидация +
      атомарное сохранение + негативные тесты). «Что работает»: честное «нет данных»
      (`health::no_data_text`) — не «здоровый» статус, не выдуманные значения (health
      требует studio-proc, он вне границы UI; api не зовёт proc — decisions 08.12);
      кнопок запуска НЕТ (правило 4 — регресс-тесты). Тесты: 5 юнит (settings 3 + health 2,
      реальный временный AiRoot, моков нет) + 5 headless (значения из модели, предупреждение
      дословно, нет контролов правки, «нет данных», обе темы); мутации ×2 (ai_root→литерал;
      health-текст→«всё в порядке») — unit И headless покраснели, восстановлены, зелёный.
      MINOR ревью (мёртвый `Tab::hint()`) закрыт этим же диффом (удалён). — бюджет не
      закладывался (срез вехи B); факт — WORKLOG; commit — этот же коммит (см. git log)
- [x] 6.5a Клавиатурная навигация оболочки (Tab-порядок + Enter/Space) — выполнено
      09.12.2026 (срез 6.5, веха B). Вкладки и переключатель темы — Tab-остановки
      (`track_focus` + `tab_stop(true)`, handle'ы в `Shell`); активация Enter/Space
      (`ClickEvent::Keyboard` на key-up); клик даёт фокус. Тесты: 4 headless (Tab-навигация
      между вкладками, активация Enter/Space, переключатель темы клавиатурно); мутация
      (снял `tab_stop` у вкладок) — 3 теста покраснели, восстановлены. Независимое ревью
      ГОТОВО. Остаток 6.5 — срезы 6.5b/6.5c. — бюджет не закладывался (срез); факт —
      WORKLOG; commit — см. git log
- [x] 6.5b Роль slider у темы + Tab-достижимость темы — выполнено 10.12.2026 (срез 6.5, веха B).
      Переключатель темы — `Role::Slider`; значение темы через AccessKit (`aria_label` «Тема:
      Тёмная/Светлая», обновляется при смене); стрелки left/right/up/down переключают тему,
      Home/End ставят первую/последнюю (`on_key_down` + `Keystroke.key`). MINOR-1 ревью 6.5a
      закрыт: `theme_toggle_reachable_via_tab` — Tab-порядок замыкается на theme-toggle, снятие
      `tab_stop` у темы ловится мутацией (тест покраснел). Тесты: 4 headless (стрелки, Home/End,
      значение AccessKit, Tab-достижимость). «Стрелки в списках» — отложены (списков в UI пока
      нет; появятся — добавить в этот же срез). — срез 6.5 (часть 30/55); факт — WORKLOG;
      commit — см. git log
- [ ] 6.5b-motion Reduced-motion (Windows `AnimationsEnabled` + внутренний переключатель) —
      ОТЛОЖЕН, открытые вопросы (не решать в одиночку): (1) чтение системного флага
      `HKCU\Software\Microsoft\Accessibility\AnimationsEnabled` не ложится в границу ui →
      core+theme+api (нет registry-доступа; ветки: `windows`-крейт с registry-фичами vs метод
      фасада vs exposition через studio-proc) — нужно архитектурное решение; (2) местоположение
      внутреннего переключателя (шапка vs «Настройки» — но 6.4 сделал её read-only); (3) механизм
      пока без потребителя: пружин/анимаций в UI нет (правило 5 — анимации только после выбора
      владельца досборки `pixel-motion`), флаг ни на что не влияет. При reduced — без пружин,
      мгновенные состояния; дизер-переходы без нарастания (скилл `pixel-motion`). — срез 6.5
- [ ] 6.5c Визуальная приёмка + ui-qa гейт — живое окно / железо владельца
      375/768/1280 px × dark/light, 100%/125% DPI, контраст машиной, полный FocusView-проход;
      ui-qa: оценки ≥ 8/10 в обеих темах, вердикт, скриншоты как артефакты ревью (не текстовые
      заявления). SKIP ≠ PASS — железо владельца.

Декомпозиция: Σmin 195 / Σmax 340 ИИ-часов — ниже бюджета фазы 400–800: остаток — скрытые баги,
итерации ui-qa и анимации (фаза 9). Факт — WORKLOG.

### Фаза 7 — API и мосты: HTTP-ядро, MCP, ACP (декомпозиция 9008b001, 2026-12-08; решения D-P7-1…8)

Бюджет фазы `<time_budget>` (мастер-промт:76): 120–240 ИИ-часов. Фаза 7 НЕ зависит от gpui/фазы 6
(UI потребляет in-process ReadFacade, а не HTTP). Архитектура — `docs/decisions.md` (записи
2026-12-06: ACP-адаптер, единый MCP-контур, разрешения, hydrate+verify как MCP-tools, watchdog,
универсальные AGENTS.md/skills, общий контекст моделей) + решения тимлида 2026-12-08 (D-P7-1…8).
Порядок: 7.2 → 7.3 → 7.4 → (7.5 ∥ 7.6) → 7.7 — мосты зовут живой демон по HTTP, поэтому HTTP-ядро
первым (отклонение от черновика архитектора, где 7.1 ∥ 7.2). Зависимости: 7.1 — фаза 3
(песочница/BuildJob, studio-core); 7.2 → 7.3 → 7.4 последовательны; 7.5/7.6 — поверх HTTP-демона;
7.7 — последним. Числа (порт, таймауты, лимиты тела, N/окно watchdog) — только из конфига
(AGENTS.md), в задачах не финализируются; новые ключи — ТОЛЬКО полями структуры Settings (D-P7-8;
known-bugs:44–49 — Settings::load стирает неизвестные ключи с диска).

Перенумерация относительно черновика архитектора 2026-12-06 (та же работа — новый номер):
7.1 read-фасад (остаток → 7.9); 7.2 HTTP-ядро (новое — HTTP-часть бюджета); 7.3 HTTP-эндпоинты
(новое); 7.4 daemon + CLI cutover (новое); 7.5 MCP (был 7.2); 7.6 ACP (был 7.3); 7.7 E2E (был 7.7);
7.8 MCP-tools харнеса (был 7.4); 7.9 watchdog + разрешения ask/never/deny + аудит (был 7.5 + остаток
7.1); 7.10 контракт AGENTS.md/skills + скилл studio-access (был 7.6).

- [x] 7.1 Read-фасад + постановка в очередь (studio-api::read; выполнен под номером «6.0b», пререквизит
      фазы 6 — коммит bef1790)
      Снимок очереди/рецептов/настроек/проектов для вкладок UI и мостов; enqueue только через BuildJob
      (паритет C# Enqueue Program.cs:186–197; parity-map:53,62); restore-builder; start/pause/resume/
      stop НЕ выставляются (правило 4); типы Serialize-only; очередь — только через JobQueue API.
      Остаток черновика (политика разрешений ask/never/deny + журнал аудита, мастер-промт:631)
      перенесён в 7.9. — ai_hours_min: 17, ai_hours_max: 33 (факт ≈0.9 — WORKLOG)
- [x] 7.2 HTTP-ядро (studio-api::http — коммит 51791bf, 2026-12-08)
      Рукописный HTTP/1.1 (D-P7-1: без hyper/reqwest/axum — нулевые новые зависимости), bind только
      127.0.0.1, порт из Settings.daemon_port, порт-лок (один инстанс), персистентный accept-цикл
      (D-P7-4), thread-per-connection; парсинг с лимитами из конфига (431/413/400/501, request
      smuggling, bounded read_line); Origin-гейт 403 на всех не-GET (D-P7-2 — строже C#); таймауты
      408/503; keep-alive + ошибки → close (паритет Response.Close()); маршрутизация + GET-whitelist →
      405 (паритет Dashboard.cs:132); тело POST → serde_json::Map под ReadFacade::enqueue.
      Cross-crate: studio-core/settings.rs +5 полей (D-P7-8). 58 тестов studio-api (42 http), мутации
      ×3 автора + ×5 ревьюера + ×2 добивки, фазз ревьюера (120 клиентов) — краши 0; изолир. ревью
      c4f7f466 «ГОТОВО». Отложенные follow-up: дубль Host (RFC 9110 §3.2), ведущие нули Content-Length
      (§8.6); serve() обрывается на первой ошибке accept → цикл в 7.4; Request::query() сырой → разбор
      ?path=/?w=1 в хендлерах 7.3. — ai_hours_min: 27, ai_hours_max: 47 (факт ≈2.2 — WORKLOG)
- [x] 7.3 HTTP-эндпоинты поверх ReadFacade (studio-api::http, Router) — принята 08.12.2026:
      `crates/studio-api/src/endpoints.rs` (10 GET + 4 POST, `pub fn router`), `read.rs` +170
      (доступ к файлам песочницы), `lib.rs`, `response.rs`, `AGENTS.md`. Приёмка: 13 тестов
      эндпоинтов (studio-api 71/71), мутации ×2 (thumb без песочницы runs; 409→200 у /api/run)
      краснели и откачены, routes-gate PASS 14.
      Данные — только через фасад (REST не дублирует логику: очередь — JobQueue, генерация —
      BuildJob); `/api/run` → 200/409 + {error,id,group} (паритет Dashboard.cs:302–306);
      `/api/file` и `/api/thumb` — только из output/runs через studio-core (Inside()
      Dashboard.cs:405–409); снапшот-типы Serialize-only (read.rs:5), тело запроса —
      serde_json::Map (read.rs:9–10). Сверку «Router ↔ список ниже» делает routes-gate в
      harness/verify.ps1: маркеры и строки GET/POST/FORBID машиночитаемы — не переставлять.
      <!-- routes-gate:begin -->
      GET /api/state, /api/recipes, /api/settings, /api/queue, /api/queue/state, /api/projects, /api/version, /api/health, /api/services, /api/reviews, /api/voices, /api/dict, /api/history, /api/library, /api/keep/info, /api/cleanup, /api/meta, /api/refine/info, /api/file, /api/thumb, /api/ask, /api/harness-skills, /api/models
      POST /api/run, /api/queue/cancel, /api/bye, /api/queue/bulk, /api/reviews/create, /api/reviews/pair, /api/reviews/item, /api/reviews/match, /api/reviews/decide, /api/reviews/reopen, /api/voices/add, /api/voices/update, /api/voices/delete, /api/dict/set, /api/dict/delete, /api/dict/prepare, /api/settings, /api/projects/add, /api/projects/update, /api/projects/activate, /api/projects/delete, /api/upload, /api/open, /api/keep, /api/trash, /api/cleanup/apply, /api/refine, /api/free, /api/prompt-generate, /api/harness-manifest, /api/harness-apply, /api/harness-export, /api/file/write, /api/ask, /api/ask/resolve
      FORBID /api/queue/{start,pause,stopnow,retry,remove,move}, /api/webtask, /api/launch, /api/action
      <!-- routes-gate:end -->
      Оценка тимлида (декомпозиция 9008b001): 20/35 (рычаг: отложить /api/file+/api/thumb → 19/33).
      — ai_hours_min: 20, ai_hours_max: 35 (факт ≈0.4 — только приёмка 08.12; время автора
      вне наблюдаемой сессии — WORKLOG)
- [x] 7.4 Daemon: полный API вместо HTTP-200 заглушки + CLI make cutover (принята 08.12.2026)
      `run_daemon` поднимает HTTP-сервер studio-api (ядро 7.2 + эндпоинты 7.3) поверх живого
      `ReadFacade`: демон-владелец `Arc<JobQueue>` + фасад, порт — `Settings::daemon_port` вместо
      константы `DAEMON_PORT`, PID-лок `harness\service.pid` (контракт `START.bat`:15/`STOP.bat`:4),
      `serve()` в retry-цикле (персистентность D-P7-4; ошибка accept → лог + пересоздание листенера).
      CLI: `make` → payload → `POST /api/run` живому демону (паритет Program.cs:1414–1416; `BuildJob`
      на СЕРВЕРЕ — interim-гонка known-bugs:25–30 и дубли glue сняты); std-клиент (`TcpStream`,
      `Origin` обязателен — D-P7-2); демон не поднят → автозапуск `--no-window` + опрос `/api/health`
      30×500 мс (Mcp.cs:321–328). `--wait` → follow-цикл `/api/queue` 2 с (Program.cs:1431), сообщения
      parity-map:60 («WAITING …», «PAUSED …», «FILE путь», «ERROR окно AI Studio закрылось»,
      «ERROR задачу убрали из очереди»); коды 0/1/2. Отложено: Ctrl+C → `/api/queue/cancel` → «CANCELLED»
      exit 130 (в std нет обработчика сигналов — зависимость ради него не вводилась); `ps` →
      `/api/services+/api/health` (эндпоинта нет — задача studio-proc); Seed projects.json на диск при
      старте (поведение фасада 6.0b не менялось). 16 тестов studio-cli (демон на ephemeral-порту +
      постановка по HTTP + PID-лок + follow/отмена), мутации ×2 (чужой Origin в клиенте; PID-лок пишет 0)
      краснели/откачены; живой smoke бинаря 08.12: `/api/health` 200, POST без Origin 403, PID-файл
      создан и снят, порт после остановки свободен. — ai_hours_min: 26, ai_hours_max: 44
      (факт ≈1.6 — WORKLOG; commit a0ecccd)
- [x] 7.5 MCP-сервер (studio-api::mcp; был черновик 7.2) — принята 08.12.2026: `aistudio-rs mcp`, stdio JSONL (построчный
      JSON-RPC 2.0 — паритет C# Mcp.cs:135–166); initialize, ping, tools/list, tools/call; неизвестный
      метод → -32601; уведомления без ответа; whitelist аргументов; демон не поднят → поднять
      (--no-window; Mcp.cs:325, урок Р23); мост — тонкий адаптер к живому демону, ОБЯЗАН слать Origin
      (D-P7-2); e2e — файловый редирект, не pipe (known-bugs: EPERM, 17–18). Песочница НЕ дублируется
      (text_file → BuildJob, Mcp.cs:191; в MCP — `text_file`, НЕ `prompt_file`, parity-map:48).
      13 паритет-инструментов сверены (parity-map:61 ↔ Mcp.cs:181–298): generate, queue_status, pc_health,
      whats_running, recent_files, free_pc, cancel, review_create, voices_list, voices_add, tts_prepare,
      dict_add, review_result. D-P7-5: в фазе 7 экспонируются generate + queue_status + cancel (фасад
      готов); остальные 10 — волна 2 (pc_health/whats_running/free_pc требуют daemon-эндпоинтов поверх
      studio-proc — api НЕ может звать proc, decisions:85–87; review_*/voices_*/dict_add/recent_files —
      отложенные домен-модули Reviews/Voices/Dict/Gallery).       Оценка 25/43 покрывала все 13 — переоценка
      на старте задачи (time_budget правило 1).

      Факт 08.12.2026: `crates/studio-api/src/mcp.rs` (`McpServer::{new, without_autostart,
      serve, handle, call, generate, queue_status, cancel, tools}`; `row_line`/`steps`/
      `url_encode`; `ToolResult`, `RpcError`); HTTP-клиент 7.4 переехал в
      `crates/studio-api/src/http/client.rs` (нужен мосту; studio-cli/src/client.rs — тонкий
      re-export + автозапуск из `current_exe`); `crates/studio-cli/src/mcp.rs` (stdlib-цикл
      stdin/stdout), `main.rs` — ветка `Mcp`. Скоуп D-P7-5: `generate` + `queue_status` +
      `cancel`. Сверх паритета C#: аргументы `generate` проходят WHITELIST [`GENERATE_ARGS`]
      (произвольные ключи клиента в `POST /api/run` не попадают; `prompt_file` в MCP НЕТ —
      parity-map:48); битый JSON → `-32700`, не-объект → `-32600`, `tools/call` без имени →
      `-32602` (C# молча пропускал строки — расхождение, JSON-RPC 2.0 требует ответ).
      `queue_status` без процента/этапа/остатка: их даёт движковый воркер (G8) — строка
      статус/тема/файлы/шаги, расхождение формы зафиксировано. 78 тестов studio-api
      (+6 mcp: handshake/уведомления, tools/list, generate→status→cancel на реальном
      queue.json, queue_group и whitelist чужих ключей, песочница `text_file` вне AiRoot →
      isError до постановки, неизвестный инструмент/-32602), 16 studio-cli; мутации ×2 (уведомление получает ответ; неизвестный
      инструмент → isError=false) краснели и откачены, файлы восстановлены (`cmp`); живой
      smoke бинаря 08.12: initialize/tools/list/generate/queue_status/cancel по stdio,
      id 8cd10000 в queue.json, демон :8193 остановлен, `/api/health` 200. Отложено (TODO):
      10 инструментов волны 2; процент/ETA в `queue_status` (G8); e2e в гейт 7.7.
      — ai_hours_min: 25, ai_hours_max: 43 (факт ≈1.4 — WORKLOG; commit 80df350)
- [x] 7.6 ACP-адаптер (studio-api::acp + команда `acp` в studio-cli; был черновик 7.3)
      G1 закрыт (research 08.12): v1 — STABLE («current stable ACP protocol version is 1»), v2 — Preview
      (не frozen); совместимость — согласование protocolVersion в initialize; официальная рекомендация:
      держать v1 и добавлять v2 рядом. Реализуем v1 baseline, v2 — опциональное позднее расширение.
      Транспорт: stdio, JSON-RPC 2.0, newline-delimited (вложенные переводы строк запрещены, UTF-8),
      stdout — только ACP-сообщения, stderr — логи, батчи запрещены, ключи camelCase / дискриминаторы
      snake_case, пути абсолютные, строки 1-based.
      Контракт v1 (studio-rs = АГЕНТ; клиент — Orca/Zed/Cursor): initialize (clientCapabilities/
      clientInfo → protocolVersion + agentCapabilities{loadSession, promptCapabilities, mcpCapabilities,
      sessionCapabilities, auth} + agentInfo + authMethods; studio-rs: authMethods [], fs/terminal НЕ
      advertise; до initialize прочие запросы → -32600), session/new (cwd ОБЯЗАТЕЛЕН — валидировать
      песочницей D:\AI, паритет MCP text_file; mcpServers — непустой список отклонять: запуск
      произвольных процессов из клиентского запроса = поверхность атаки; → sessionId), session/prompt
      (prompt: ContentBlock[] baseline text+resource_link; result один раз в конце хода — stopReason
      end_turn|max_tokens|max_turn_requests|refusal|cancelled), session/update (уведомление без id:
      agent_message_chunk / tool_call / tool_call_update / plan / available_commands_update /
      session_info_update / usage_update; capability-gated варианты не слать), session/request_permission
      (agent→client: toolCall ОБЯЗАТЕЛЕН, options allow_once|allow_always|reject_once|reject_always;
      remember-решения хранит агент; политика ask/never/deny из конфига + аудит → 7.9), session/cancel —
      УВЕДОМЛЕНИЕ (не request): отменить джоб и ответить на висящий prompt stopReason "cancelled" (не
      ошибкой). Ошибки: -32700/-32600/-32601/-32602/-32603/-32800/-32000/-32002. Расширяемость: _meta,
      методы с префиксом «_». Семантика хода (решение на старте): ВАРИАНТ 1 — end_turn сразу после
      постановки в очередь + стрим статусов через agent_message_chunk, session/cancel → отмена джоба
      (согласуется с «постановка + ▶ владелец», правило 4); ВАРИАНТ 2 — ход живёт до конца джоба (долгий
      turn, cancel сложнее). Открытый вопрос: ручной JSON-RPC vs Rust-SDK `agent-client-protocol`
      (проверенный рантайм + TCK vs политика зависимостей deny.toml и привязка SDK к schema-релизам).
      Путь acp→очередь — как у MCP-моста: тонкий адаптер к живому демону по HTTP (D-P7-4), не прямая
      запись queue.json и не in-process.       e2e: headless stdio-клиент через файловый редирект (EPERM,
      known-bugs:17–18); живой хост (Orca v1 / Zed) — железо владельца, иначе SKIP с причиной (SKIP ≠ PASS).
      ФАКТ 08.12: `AcpServer` (`acp.rs`) — v1 baseline: `initialize` (`protocolVersion "1"`,
      `authMethods []`, fs/terminal/mcp НЕ advertise, до initialize → `-32600`),
      `session/new` (cwd обязателен/абсолютный/в песочнице `AiRoot`; непустой `mcpServers` →
      `-32602`; `_meta.recipe` — рецепт сессии), `session/prompt` (текст + `resource_link`
      внутри песочницы; ВАРИАНТ 1 — задача в очередь, `end_turn` сразу; `refusal` на отказ
      `BuildJob`, `cancelled` на отмену), `session/update` (`agent_message_chunk`, `tool_call`),
      `session/cancel` — уведомление: снимает последнюю задачу сессии на демоне. Мост — как
      MCP: живой демон по HTTP, `Origin` (D-P7-2), автозапуск `--no-window`; клиент
      `http::Client`, `url_encode` вынесен туда же. Запросы — в потоках, рукопожатие — по
      порядку в потоке чтения (отмена проходит во время хода). Rust-SDK
      `agent-client-protocol` НЕ взят: D-P7-1/deny.toml — рукописный JSON-RPC. 87 тестов
      studio-api (+8 acp: capabilities, гейт до initialize/-32700/-32601/батч, cwd/mcpServers,
      prompt→очередь на реальном queue.json, refusal, resource_link вне песочницы, cancel на
      диске, cancelled-ход), 16 studio-cli; мутации ×2 (гейт initialize; cancel не снимает
      задачу) краснели и откачены (`cmp`); живой smoke 08.12: демон :8194 + `acp` по файловому
      stdio — initialize/session/new/два prompt/`end_turn`+чанки/win.ini → `-32602`/cancel →
      статус `cancelled` в queue.json, демон остановлен. Отложено (TODO): длинный ход
      (вариант 2), `session/request_permission` (7.9), ACP v2, e2e в гейт 7.7.
      — ai_hours_min: 27, ai_hours_max: 46 (факт ≈1.5 — WORKLOG; commit 12b5ed8)
- [x] 7.7 E2E-гейт фазы 7 (черновик 7.7 + HTTP-часть): DoD C.7 «7 API» (мастер-промт:613) — e2e HTTP,
      MCP и ACP зелёные; MCP initialize + tools/call с файлом вне песочницы → корректный isError
      (мастер-промт:272); ACP session/new + session/prompt; Origin-проверка (403 без Origin); гейт
      вне whitelist → отказ (7.8, если к тому моменту сделан); отчёт с фактическими часами (WORKLOG).
      ФАКТ 08.12: `harness/e2e-phase7.ps1` — новый гейт verify: 18 проверок в одном прогоне на
      живом демоне: HTTP (`/api/health`, `/api/queue`, POST `/api/run` без Origin → 403, с Origin →
      200+id), MCP (`initialize`, `tools/list` = 3, `generate` с `text_file` вне песочницы →
      `isError`, рабочий `generate` → задача с id), ACP (`initialize` → `protocolVersion "1"`,
      `session/new` → sessionId, `session/prompt` → `end_turn`), одна очередь: ровно 3 задачи
      HTTP+MCP+ACP, все `waiting` (правило 4), демон жив, после стопа 0 сирот. Изоляция — временный
      `AiRoot` + свободный `DaemonPort` из своего `settings.json` + копия exe: очередь и порт 8191
      владельца не трогаются. Гейт в `verify.ps1` после routes-gate (нет exe — FAIL, не SKIP);
      мутации ×2 (MCP не пробрасывает `text_file` → 2 FAIL; ACP отвечает `max_tokens` → FAIL)
      краснели с точной причиной, файлы восстановлены (`cmp`); `verify.ps1` GREEN exit 0,
      e2e-phase7 PASS 18. Отложено (TODO): e2e с живыми движками (SKIP — фаза 4/6, железо
      владельца); живой ACP-хост (Orca v1 / Zed) — SKIP; MCP-tool `verify` (7.8) в гейт.
      — ai_hours_min: 16.5, ai_hours_max: 25.5 (факт ≈1.1 — WORKLOG; commit 8c88090)

Волна 2 (ОТЛОЖЕНО — D-P7-6: DoD C.7 «7 API» не требует; харнесс-контур не user-facing parity):

- [x] 7.8 MCP-tools харнеса (был черновик 7.4): repo_snapshot (обёртка harness/hydrate.ps1, read-only,
      без аргументов) и verify (обёртка harness/verify.ps1: whitelist имён гейтов, никакого произвольного
      shell и пользовательских аргументов, таймаут из конфига, лок «один verify разом»; запуск cargo —
      НЕ напрямую из studio-api (studio-proc за границей api → core+queue+media) — делегирование живому
      демону либо фиксированному harness-скрипту; лог logs/verify.log, red_streak общий с харнесом).
      Тесты: аргумент вне whitelist → отказ; таймаут → прерывание без сирот.
      ФАКТ 08.12: инструменты в `studio-api::mcp` — `repo_snapshot` (hydrate.ps1 без аргументов →
      текст `repo_snapshot.md`) и `verify` (`-Only <гейты>` в `harness/verify.ps1`; whitelist
      `VERIFY_GATES` = 13 имён; свободного shell нет — произвольная строка клиента до командной
      строки не доходит). Таймаут — новый ключ `Settings::HarnessTimeoutSec` (600 с, D-P7-8),
      вывод — в `logs/mcp-<имя>.log` (файлы, не pipe: большой вывод cargo не блокирует), по
      таймауту дерево снимается `taskkill /T /F`. Лок «один verify разом» — в САМОМ скрипте
      (`logs/verify.lock` + PID): занят → код 3 → мост отдаёт isError; протухший лок снимается.
      Харнес ищется от exe/родителей/cwd (нового ключа-пути нет). UTF-8 для stdout скриптов
      (иначе без консоли вывод в OEM-кодировке и хвост лога не читался). Тесты 6 (92 в
      studio-api): repo_snapshot из пластикового харнеса, verify только whitelist + FAIL-код,
      отказ чужого гейта (скрипт НЕ запущен), таймаут 1 с против `Start-Sleep 30` (<20 с ответ),
      без харнеса → isError; мутации ×2 (whitelist снят; таймаут снят — 30 с) краснели и
      откачены; живой smoke: `mcp` на настоящем харнесе — 5 инструментов, snapshot,
      `verify OK (fmt)`, `rm -rf /` → «Гейт вне whitelist», verify во время другого verify →
      «уже идёт» (код 3), лок снят. Отложено (TODO): e2e-гейт 7.8? нет — e2e не запускает
      verify (рекурсия), проверка — smoke + лок двумя прогонами.
      — ai_hours_min: 15, ai_hours_max: 23 (факт ≈1.4 — WORKLOG; commit 66409fe)
- [x] 7.9 Watchdog вызовов + разрешения ask/never/deny + журнал аудита (был черновик 7.5 + остаток 7.1):
      ФАКТ 08.12: новый модуль `studio-api::guard` — один слой на MCP/ACP/HTTP. Watchdog:
      ключ = имя + канонический JSON аргументов (`preserve_order`), скользящее окно; при
      `WatchdogRepeatLimit` (20) за `WatchdogWindowSec` (60) вызов останавливается с объяснением
      (MCP `isError`, ACP `refusal`, HTTP 429) и пишется `logs/incidents.jsonl`; разные аргументы
      и повторы после окна не режутся. Политика `ToolPolicy`: `ask` (дефолт) — ACP спрашивает
      клиента `session/request_permission` (`allow_once`/`allow_always`/`reject_once`/
      `reject_always`; `allow_always` помнится в сессии; ожидание `AcpPermissionTimeoutSec` = 120,
      нет ответа — отказ, fail-closed); `never` — без вопросов; `deny` — опасные действия
      (`generate`/`prompt`/`run`/`verify`) сразу отказываются (MCP/HTTP при `ask` = `never`: у них
      нет канала вопросов — TODO волны 2). Аудит — `logs/audit.jsonl` (когда/канал/кто/действие/
      хеш+начало аргументов/исход), best-effort. Четыре ключа Settings (D-P7-8), неизвестная
      политика → `ask`. Ответ клиента на запрос агента (сообщение без `method`) роутится по
      собственному счётчику id. Тесты 12 (106 в studio-api): watchdog ×3 (срабатывание и
      инцидент-файл, разные аргументы, истечение окна), deny/ask-политика ×2, парсинг fail-safe,
      список опасных; MCP-интеграция (guard в `call`, имя клиента из `initialize`), ACP на дуплексе
      (allow_once → задача, reject → refusal, молчание → отказ по таймауту, allow_always → второй
      ход без вопроса), ACP watchdog (второй одинаковый ход — refusal), HTTP (429 на порог и на deny,
      очередь нетронута). Мутации ×2 (порог `>`; `deny`→`ask`) краснели и откачены. verify GREEN.
      Отложено (TODO): уведомление владельцу кроме `incidents.jsonl` (тост/пуш — фаза 6).
      одинаковый вызов (имя + хеш аргументов) N раз за окно → останов (isError с объяснением) + отчёт
      владельцу (журнал инцидента + уведомление); N и окно — из конфига. Место — фасадный слой
      (MCP/ACP/HTTP единообразно), не путать с процессным watchdog studio-proc. Тесты: зацикливание →
      останов + отчёт; легитимные повторы (разные аргументы/окно) не режутся.
      — ai_hours_min: 18, ai_hours_max: 32 (факт ≈1.6 — WORKLOG; commit ff3f0bb)
- [x] 7.10 Контракт универсальных AGENTS.md/skills + скилл studio-access (был черновик 7.6):
      `.agents/skills/`, frontmatter agentskills.io, hb п.4; как ЛЮБОЙ клиент подключается —
      repo_snapshot → задача → queue_status; точки входа ACP/MCP; правило «генерация только очередью,
      ▶ владелец». Обновить docs/README.md и docs/ARCHITECTURE.md (секции MCP/ACP); зеркало
      `.claude/skills/` — только через harness/skills-link.ps1 (junction на канон).
      ФАКТ 08.12: скилл `.agents/skills/studio-access/SKILL.md` (frontmatter `name`+`description`,
      стандарт agentskills.io) — четыре входа (MCP `mcp` с 5 инструментами, ACP `acp` v1 с
      `initialize`/`session/new`/`session/prompt`/`session/cancel`, HTTP `127.0.0.1:<DaemonPort>`
      10 GET + 4 POST с Origin, CLI `make`), образец `.mcp.json`, поток `repo_snapshot` → задача →
      `queue_status` → файл в `output\<Kind>\<тема>`, границы (песочница, движки только через
      очередь, ▶ владельца, запрет start/pause/resume/stop), охрана 7.9 и смысл
      `isError`/`refusal`/429 (не повторять молча). Раздел «Скиллы: один канон» (канон
      `.agents/skills`, junction, skills-gate) и чек-лист нового клиента (свой `AGENTS.md` ≤ 10
      строк, строка в `docs/agent/README.md`). Junction `.claude/skills/studio-access` создан
      `harness/skills-link.ps1` (8 OK + 1 LINK, exit 0; в git не версионируется). Доки:
      `docs/ARCHITECTURE.md` — раздел «Мосты клиентов» (таблица входов, поток, охрана),
      `docs/README.md` — раздел «Как подключить клиента», `studio-rs/AGENTS.md` — имя скилла в
      «Куда смотреть». Код не менялся — поведение уже есть (7.2–7.9); проверка — skills-gate
      в `verify.ps1` (скилл виден через `.claude/skills`).
      — ai_hours_min: 6.5, ai_hours_max: 9 (факт ≈0.7 — WORKLOG; commit b71b2e3)

### Итог фазы 7 — для приёмки целиком (08.12.2026)

Тот же свод в формате отчёта — `REPORT.md` §23 (что сдано, DoD, отложенное, бюджет).

Все 10 задач закрыты, факт ниже — из WORKLOG. Порядок сдачи: 7.1 → 7.2 → 7.3 → 7.4 →
7.5 ∥ 7.6 → 7.7 → 7.8 → 7.9 → 7.10.

| # | Что сдано | Коммит | Факт, ИИ-ч |
|---|---|---|---|
| 7.1 | Read-фасад `studio-api::read`: снимок очереди/рецептов/настроек/проектов, постановка только через `BuildJob`, НЕТ start/pause/resume/stop | `bef1790` | ≈0.9 |
| 7.2 | HTTP-ядро: рукописный HTTP/1.1 на `127.0.0.1:<DaemonPort>`, порт-лок, Origin-гейт, лимиты и таймауты из `Settings` | `51791bf`, `549ac5d9` | ≈2.2 |
| 7.3 | 10 GET + 4 POST поверх фасада; `/api/file` и `/api/thumb` — только из песочницы; owner-эндпоинты не выставляются | `ea17aef` | ≈0.4 |
| 7.4 | Демон на полном API + `make` через `POST /api/run`, follow-цикл `--wait`, PID-лок | `a0ecccd` | ≈1.6 |
| 7.5 | MCP stdio: `initialize`/`ping`/`tools/list`/`tools/call`, инструменты `generate`/`queue_status`/`cancel` | `80df350` | ≈1.4 |
| 7.6 | ACP v1 stdio: `initialize`/`session/new`/`session/prompt`/`session/cancel`, песочница `cwd`/`resource_link` | `12b5ed8` | ≈1.5 |
| 7.7 | `harness/e2e-phase7.ps1`: 18 проверок HTTP+MCP+ACP на одном демоне, гейт в `verify.ps1` | `8c88090` | ≈1.1 |
| 7.8 | MCP-tools харнеса: `repo_snapshot`, `verify` (whitelist 13 гейтов, `-Only`, таймаут, лок) | `66409fe` | ≈1.4 |
| 7.9 | `studio-api::guard`: watchdog повторов, политика `ask`/`never`/`deny`, `logs/audit.jsonl` + `logs/incidents.jsonl` | `ff3f0bb`, `033296d` | ≈1.6 |
| 7.10 | Скилл `studio-access` + раздел «Мосты клиентов» в `docs/ARCHITECTURE.md`, индекс `docs/README.md` | `b71b2e3`, `e8d2103` | ≈0.7 |

Итог: 10 задач, факт ≈12.8 ИИ-часа. Тесты `studio-api` — 106; `verify.ps1` GREEN, пропущено 0;
e2e-phase7 PASS 18.

**DoD C.7 «7 API»** (мастер-промт:613: «e2e HTTP/MCP/ACP зелёные; Origin-проверка;
песочница на уровне MCP») — доказательства:

| Пункт DoD | Чем доказан |
|---|---|
| e2e HTTP | `e2e-phase7.ps1`: `/api/health` 200, `/api/queue` 200, `POST /api/run` → 200 + id; гейт `e2e-phase7` в `verify.ps1` PASS 18 |
| e2e MCP | `MCP initialize → serverInfo ai-studio`, `tools/list → 5 инструментов`, `generate` → задача с id |
| e2e ACP | `ACP initialize → protocolVersion 1`, `session/new → sessionId`, `session/prompt → end_turn` |
| Origin-проверка | `POST /api/run` без Origin → 403, с Origin → 200 (D-P7-2); юнит-тесты HTTP-ядра |
| Песочница на уровне MCP | `generate` с `text_file` вне песочницы → `isError`; проверка в `BuildJob` — общая для трёх входов (три дословных сообщения) |
| Сверх текста DoD | Одна очередь на три входа: ровно 3 задачи (HTTP+MCP+ACP), все `waiting` — правило 4; демон жив после всех вызовов; после стопа 0 сирот |

Границы фазы (что DoD НЕ требует и потому не блокирует приёмку): волна 2 — D-P7-6
(`7.8–7.10` вынесены из бюджета фазы 7); воркер очереди (G8) — иначе нет e2e «генерация
произошла»; живые движки и живой ACP-хост — железо владельца (SKIP ≠ PASS).

**Полный список отложенного по фазе 7** (сводно; подробно — `TODO.md`, записи `7.2`–`7.10`):

1. Волна 2 и паритет MCP: 10 остальных паритет-инструментов (`pc_health`, `whats_running`,
   `free_pc`, `review_*`, `voices_*`, `dict_add`, `recent_files`); `queue_status` без процента,
   этапа и остатка (`leftSec`/`startsInSec` — поля воркера очереди); канал вопросов для MCP
   (elicitation) и HTTP — сейчас политика `ask` там работает как `never`.
2. Живое железо и владелец: e2e с живыми движками ComfyUI/TTS/Blender (SKIP, правило 4);
   живой ACP-хост Orca v1/Zed (SKIP); смоук «новый клиент реально подключился» для скилла
   `studio-access` (SKIP); VRAM-замеры — фаза 4/cutover.
3. Воркер очереди (G8): нет e2e «генерация произошла», нет STAGE/PROGRESS в CLI `--wait`,
   нет `leftSec`/`startsInSec` в статусах.
4. ACP: длинный ход (вариант 2 — статусы через `session/update` до конца задачи); `session/load`
   (сессии живут в процессе); ACP v2 (Preview) — по решению владельца; `session/cancel` во время
   ожидания `session/request_permission` не прерывает ожидание (кап `AcpPermissionTimeoutSec`).
5. Охрана: инцидент watchdog только файлом `logs/incidents.jsonl` (тост/пуш — фаза 6);
   `allow_always` живёт в памяти сессии (персистентных правил разрешений нет); окно watchdog
   обнуляется с перезапуском процесса (осознанно); журналы best-effort — ошибки диска наружу
   не видны; запрос разрешения без капабилити-флага в `initialize` (в ACP v1 его нет).
6. HTTP/CLI: Ctrl+C в `--wait` → `POST /api/queue/cancel` + exit 130 (нет обработчика сигналов);
   `ps` → `/api/services` (нужен studio-proc); запись `projects.json` на диск при старте демона;
   лог автозапуска демона из CLI идёт в null; follow-up 7.2 — дубль `Host` (RFC 9110 §3.2) и
   ведущие нули `Content-Length` (§8.6); GET `/` — 404 (G4: веб-UI в Rust нет).
7. Харнес: полный `verify` через MCP-инструмент в e2e-гейт НЕ ставится — рекурсия
   (`verify` → `cargo test` → мост → `verify`); проверено юнит-тестами и живым smoke вручную.
8. Cutover: порт 8190 → 8191 и переключение корневого `D:\AI\.mcp.json` с C#-exe на `aistudio-rs.exe`.

Бюджет (D-P7-7): Σmin/Σmax оценок 7.2–7.7 = 141.5/240.5 ИИ-часов (7.1 закрыт фактом; факт 7.1 ≈0.9,
7.2 ≈2.2 — WORKLOG) — нижняя граница 120 покрыта, верхняя 240 впритык (+1; рычаг: отложить
/api/file+/api/thumb −2 max либо принять «на границе»). С волной 2 (7.8–7.10 ≈39.5/64) Σ ≈181/305 —
перебор 240, поэтому волна 2 вне фазы 7 (D-P7-6). Всего по фазе закрыто ≈6.1 ИИ-часа факта (08.12.2026).

Решения тимлида 2026-12-08 (полные формулировки — docs/decisions.md, запись 08.12):
D-P7-1 HTTP-стек — рукописный HTTP/1.1 (прецедент studio-media decisions:144 п.4; без hyper/reqwest/
axum; малая поверхность зависимостей, размер exe 159,5 КБ, демон local-only 127.0.0.1), конкурентность —
std threads (прецедент std-демона studio-cli, нативные socket-таймауты); фолбэк на hyper — только
решением тимлида, в 7.2 не потребовался (2 бага найдены и покрыты тестами: потеря хвоста chunk-а в
bounded read_line; Windows ErrorKind::TimedOut vs WouldBlock).
D-P7-2 Origin — Rust СТРОЖЕ C#: 403 даже БЕЗ Origin на всех не-GET (decisions:72–74; C# пропускал без
Origin — parity-map:53, осознанное расхождение); allowlist http://localhost:<порт> и
http://127.0.0.1:<порт>, порт из конфига; мосты MCP/CLI/ACP ОБЯЗАНЫ слать Origin (прецедент Mcp.cs:134,
Program.cs:1415); bind только 127.0.0.1.
D-P7-3 Экспозиция — правило 4: «start» внешним клиентам НЕ принимается (decisions:76–77; parity-map:53);
bulk ОБЯЗАН быть exposed (parity-map:73, паритет C#-UI); cancel/hold/bulk — операции владельца,
семантика паритет C# (cancel queue.rs:416, set_hold:437, bulk лимит 500).
D-P7-4 Daemon-модель — ПЕРСИСТЕНТНЫЙ демон (жив до STOP, решение фазы 0; НЕ самозакрытие C# 120/150 с
Program.cs:135–173; parity-map:52 «changed»).
D-P7-5 MCP-подмножество фазы 7 — generate + queue_status + cancel (см. 7.5).
D-P7-6/D-P7-7 — волна 2 (7.8–7.10) вне фазы 7; ядро 7.1–7.7 принято по бюджету.
D-P7-8 Config-ключи — только поля структуры Settings, не свободные ключи settings.json (known-bugs:44–49).

Вопросы владельцу (не блокируют 7.3): G10 — auto-политика внешних постановок (паритет C# auto=true
одиночной, decisions:148 п.4, принято в фасаде, vs «всё ждёт ▶»; влияет на 7.3 enqueue и 6.3 UI);
G4 — START.bat:18 открывает браузер на :8191, а в Rust web-UI нет (GET `/` сейчас 404); G8 — воркер
очереди (RunItem-аналог / EngineSink, studio-media/src/plan.rs:3–17) НЕ реализован: DoD C.7 «7 API» не
блокирует (живые движки SKIP до cutover), но без него нет e2e «генерация произошла».

Ревью изолировано (code-reviewer/rust-reviewer, свежий контекст); verify-гейт на каждую задачу;
Surplus Hardening Gate — по правилу 3. Исходные research-заметки — logs/_md/phase7_plan.txt и
logs/_md/phase7_acp.md (scratch, в .gitignore); актуальная декомпозиция фазы 7 — этот раздел.

## Отложенное / неизвестное

- Пиксельные headless-диффы gpui-kit: проверено на фазе 0 — в доках скилла
  растеризации/пиксель-диффов нет; headless-тесты = семантические утверждения
  (state/focus/bounds/AccessKit, `#[gpui_kit::test]`, `TestAppContext`,
  `TestWindowExt`). Требование снято (инж. стандарт 5); запись — REPORT.md.
- Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4) — сейчас только pedantic.
- `docs/deferred.md` — создаётся при первой эскалации красных прогонов (review_loops п.8).
