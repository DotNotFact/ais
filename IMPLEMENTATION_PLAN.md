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

## Отложенное / неизвестное

- Пиксельные headless-диффы gpui-kit: проверено на фазе 0 — в доках скилла
  растеризации/пиксель-диффов нет; headless-тесты = семантические утверждения
  (state/focus/bounds/AccessKit, `#[gpui_kit::test]`, `TestAppContext`,
  `TestWindowExt`). Требование снято (инж. стандарт 5); запись — REPORT.md.
- Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4) — сейчас только pedantic.
- `docs/deferred.md` — создаётся при первой эскалации красных прогонов (review_loops п.8).