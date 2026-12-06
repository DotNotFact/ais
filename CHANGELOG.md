# CHANGELOG — studio-rs

Все значимые изменения проекта. Формат: [Unreleased] для текущей работы; закрытое —
в секции версии. Правило 9 `D:\AI\CLAUDE.md`: доки меняются вместе с кодом, в том же коммите.

## [Unreleased]

### Добавлено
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
  настроек — 3.4; обход папки плагинов + `Plugins.Check` (object_info/VRAM) — 3.2.
  verify.ps1 GREEN (exit 0). НЕ закоммичено — ждёт изолированного ревью (тимлид).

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
