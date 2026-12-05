# WORKLOG — studio-rs (ИИ-часы)

Единица: 1 ИИ-час = 1 час работы ОДНОГО сабагента; параллельные суммируются, а не делятся
(`<time_budget>`). Факт сверяет тимлид по этому файлу перед выдачей каждой задачи
(time_budget п.7), а не по календарю.

Стоп-бюджет: 90% max = 4680 ИИ-часов — стоп выдач + отчёт владельцу; 100% = 5200 —
жёсткий стоп (только доки и передача владельцу). Счётчик — сумма колонки «Факт».

| # | Задача | Сабагент | Модель | min/max | Факт (ИИ-часы) | Вердикт |
|---|--------|----------|--------|---------|----------------|---------|
| 0.1–0.13 | Фаза 0: харнес + скелет workspace | main-session (Strata) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | см. IMPLEMENTATION_PLAN (Σmin = 36) | ≈3.8 (wall-clock 15:52–19:38 MSK, один агент; из них ~1 ч — ожидание владельца/UAC и загрузка VS, не работа агента) | машинный гейт GREEN (verify exit 0); commit 0ecb65f; ждёт независимое ревью 0.15 |
| 0.14 | Скилл gpui-kit (npx) | main-session (Strata) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 2/4 | ≈0.5 | ok — скиллы установлены и проверены (бан-паттерны чисто, SKILL.md прочитаны целиком; REPORT.md §4) |
| 0.15 | Независимое ревью фазы 0 | 2 ревьюера (code-reviewer + rust-reviewer) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 2/4 | ≈0.3 (два параллельных read-only ревьюера, wall-clock ~10 мин) | code-reviewer «правки (2)» → исправлено → «ок»; rust-reviewer «ок» (3 nit исправлены/записаны, 1 UNKNOWN — REPORT U4); детали — REPORT.md §9 |
| 1.1–1.5 | Фаза 1: реверс-инжиниринг → parity-map + selftest-checklist | main-session + 8 read-only сабагентов-аудиторов | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 22/44 | ≈6–8 (оценка; поштучный wall-clock аудиторов не фиксировался — UNKNOWN) | parity-map.md (158 строк) + selftest-checklist.md (125 проверок) произведены — commit 6bc3b3c; движки и D:\AI\app не тронуты; ждёт приёмки владельца |

## Фаза 0 — детали (итерация 0)

- Сабагент: main-session (один агент, без параллели — wall-clock ≈ ИИ-часы).
- Модель: qwen4-35b-a3b-ud-q4_k_xl (локальная, Strata).
- Первый коммит: `0ecb65f` (131 файл, 23592 вставок; pre-commit hook прошёл).
- Второй коммит: фиксация WORKLOG/ralph_history/TODO/CHANGELOG/decisions + REPORT.md +
  .gitattributes (его хэш — в git log; самоссылка невозможна).
- Факт: ≈3.8 ИИ-часа wall-clock (15:52–19:38 MSK; задача 0.14 и фиксация — в коммите
  0.15). Плановый Σmin (36 для 0.1–0.13, 40 с 0.14–0.15) — оценка тимлида из
  `<time_budget>`; факт ниже — одна сессия, без параллельных сабагентов; расхождение
  зафиксировано как факт эффективности, не ошибка.
- verify.ps1 (2026-12-05, итерация 0): GREEN exit 0 — fmt/clippy/build/test/ui-headless/
  selftest/orphans/hex-gate PASS; size-gate SKIP ×2 (файлов промптов нет в workspace);
  red_streak = 0. Доказательства — `logs/verify.log` (локально; logs/ в .gitignore).
- Ревью 0.15: два независимых ревьюера (свежий контекст, read-only). code-reviewer —
  «правки (2)» (протухшая цифра снапшота в REPORT; незакоммиченные журналы) + nit по
  третьему лицу description студийных скиллов; rust-reviewer — «ок» (3 nit:
  стиль main.rs, .cargo/ в .gitignore, cargo-deny на будущее; 1 UNKNOWN: Cargo.lock v4).
  Все правки — в закрывающем коммите итерации 0; вердикты и решения тимлида — REPORT.md §9.

## Фаза 1 — детали (итерация 1)

- Сабагенты: 8 read-only аудиторов (параллельно, две волны): SelfTest.cs; Program.cs;
  Dashboard+Mcp; Recipes/Queue/QueueOps/Lesson/Film; index.html; данные (recipes/workflows/
  prompts/voices/queue/reviews); support (Reviews/Gallery/Lab/Projects/Settings/Telemetry/
  Dict/Refine/Shell); движки (Comfy/Ollama/Procs/Health). Синтез: main-session.
- Модель: qwen4-35b-a3b-ud-q4_k_xl (локальная).
- Факт: ≈6–8 ИИ-часов (оценка; поштучный wall-clock аудиторов не фиксировался — UNKNOWN).
  Wall-clock фазы ≈19:58–21:45 MSK; аудиторы шли параллельно и суммируются по правилу
  WORKLOG, не делятся.
- Deliverables: docs/parity-map.md (158 строк: 10 пунктов C.6, подтверждённые якоря,
  index.html, инвентарь 27 C#-файлов + 7 источников данных → крейты, расхождения) +
  docs/selftest-checklist.md (125 проверок, якорь 497 сверен) — commit 6bc3b3c;
  журналы — в закрывающем коммите итерации 1.
- Границы: движки НЕ запускались; D:\AI\app — только чтение; verify.ps1 не перезапускался
  (доковый коммит; pre-commit hook fmt/clippy/build зелёный).
- Ключевые находки (детали в parity-map.md): порт 8190 захардкожен ×3; команды `ui` в C# нет;
  у MCP нет prompt_file; ▶-reload только film; LicenseOk — 7 условий («свой» = StartsWith);
  Queue.Save атомарный (.tmp→Replace+.bak); PID-лока нет (привязка порта, демон самозакрывается
  ~120 с простоя); порога VRAM 14.4 в C# НЕТ (только Live.Gate SemaphoreSlim(1,1) + выгрузка);
  z-image cfg=1 vs матрица 1.7; TTS-сплит calm/whisper/intense отсутствует; у Procs нет
  Job Objects/PID/watchdog; .agents/taste-profile.json ещё не существует; recipes.json
  начинается с // комментариев (нужен json_comments/json5).
- Дальше: фаза 2 (studio-core) — после приёмки владельцем; «готово» не объявляется
  (машинный гейт доковой фазы — ревью, не verify).

## Что поручено ИИ и что проверено вручную (правило deliverables)

- ИИ: все файлы фазы 0; прогон verify.ps1 / hydrate.ps1; сборка; коммиты.
- Машиной (автоматически, не «на глаз»): cargo fmt/clippy/build/test, verify-гейт,
  hydrate-снапшот, hex-gate, счётчик красных прогонов — доказательства в `logs/verify.log`.
- Вручную владельцем: ничего на этом шаге не требуется; визуальная приёмка UI — с фазы 6.
- Независимое ревью (0.15): ещё не проведено — «готово» без него не объявляется
  (вердикт code-reviewer «готово» — обязательное условие слова «готово»).