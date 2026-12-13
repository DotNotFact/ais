# REPORT.md — фаза 0 (итерация 0), 2026-12-05

Сессия: Strata, `D:\AI\studio-rs`, модель qwen4-35b-a3b-ud-q4_k_xl (локальная),
approval-политика `never` (автономный режим). Мастер-промт: `D:/AI/RUST-STUDIO-ПРОМПТ.md`
(фаза 0 = `<harness_bootstrap>` пп. 1–11 + DoD C.7 «0 Харнес»).

Коммиты: `0ecb65f` (основной, 131 файл) + коммит фиксации (WORKLOG/ralph_history/TODO/
CHANGELOG/decisions + этот отчёт + `.gitattributes`; его хэш — в `git log`).

Статус фазы: **машинный гейт зелёный** (verify.ps1 exit 0) + независимое ревью проведено
(0.15): code-reviewer «правки (2)» → правки внесены → закрыто «ок»; rust-reviewer «ок»
(3 nit + 1 UNKNOWN — записаны). Вердикты — §9; правило 7 `D:/AI/CLAUDE.md` и `<honesty>`
соблюдены: «готово» сказано только после вердикта code-reviewer.

---

## 1. Что сделано (DoD C.7 «0 Харнес» + harness_bootstrap пп. 1–11)

| # | Пункт | Статус | Доказательство |
|---|-------|--------|----------------|
| 1 | Репозиторий: git init, `.gitignore`, `core.hooksPath=.githooks` | DONE | commit `0ecb65f`; ветка master |
| 2 | `AGENTS.md` ≤ 80 строк | DONE | 49 строк |
| 3 | `CLAUDE.md`: первая строка `@AGENTS.md` + маршрутизация | DONE | первая строка файла |
| 4 | Скиллы `.agents/skills`: 6 студийных + 2 официальных gpui-kit | DONE | frontmatter проверен скриптом (name = папка, `a-z0-9-`, description 1–1024, SKILL.md < 500 строк); бан-паттерны чисто (§4) |
| 5 | Агенты `.claude/agents`: 10 шт | DONE | frontmatter name/description/model у всех 10 |
| 6 | Хуки: pre-commit (fmt+clippy+build) + Stop-хук (verify) | DONE* | pre-commit прошёл на `0ecb65f`; Stop-хук — см. UNKNOWN U1 |
| 7 | `harness/verify.ps1` | DONE | GREEN exit 0 (§3) |
| 8 | `START.bat` / `STOP.bat` (порт 8191, Win11-контракт) | DONE | STOP.bat протестирован: exit 0, чистый stderr; START — проверка link.exe проходит; запуск демона — фаза 2 (U2) |
| 9 | Файлы плана/журналов: IMPLEMENTATION_PLAN, WORKLOG, PROMPTS, ralph_history | DONE | фиксация хэша `0ecb65f` — в этих файлах (коммит фиксации) |
| 10 | `harness/hydrate.ps1` → `harness/repo_snapshot.md` | DONE | снапшот детерминирован (gitignored — рабочий артефакт; числа не фиксирую — проверяется прогоном hydrate.ps1) |
| 11 | Scoped-правила: `AGENTS.md` в каждом из 8 крейтов | DONE | `crates/studio-*/AGENTS.md` |

## 2. Тулчейн: чистая машина без линкера (ключевое наблюдение итерации)

`rustup` не поставляет `link.exe` — для msvc-таргета нужен VS Build Tools/Enterprise
с C++ workload (подтверждено: probe-сборка падала «linker `link.exe` not found»).
Установка VS 18 Enterprise (Workload «Desktop development with C++») — по согласованию
с владельцем (решение в `docs/decisions.md`). Хронология попыток:

1. `Start-Process -Verb RunAs` без прав сессии → «Операция была отменена пользователем»
   (сессия не админ). Владелец подтвердил установку и нажатие UAC.
2. Запуск с `ArgumentList` массивом → `installPath` обрезался на пробеле
   («C:\Program») → «Невозможно найти установленный продукт». Лог:
   `%TEMP%\dd_installer_20261205190714.log`.
3. Корректное экранирование кавычек, но ID `Microsoft.VisualStudio.Workload.VCTools` →
   «Cannot find package … in product graph» (запись VCTools в каталоге VS 18 —
   устаревшая 18.9, только для Build Tools).
4. **Итог:** `Microsoft.VisualStudio.Workload.NativeDesktop` (v18.12) + `--includeRecommended`
   → установка успешна: MSVC 14.52.37025 (`link.exe`) + Windows 11 SDK 26100;
   vswhere находит компонент `Microsoft.VisualStudio.Component.VC.Tools.x86.x64`;
   probe-сборка `cargo build` → exit 0.

Факт ID зафиксирован в `docs/decisions.md` (пригодится на чистых машинах).
Владелец подтвердил UAC трижды (два отклонения: сессия без прав; одна случайная отмена).

## 3. verify.ps1 — машинный гейт (первый официальный прогон)

**GREEN, exit 0** (2026-12-05, итерация 0; `logs/verify.log`, `logs/red_streak.json`):

- PASS: `fmt` · `clippy` (pedantic, `-D warnings`) · `build` (8 крейтов, release 1.5 с) ·
  `test` (0 тестов — скелет) · `ui-headless` (0 тестов — скелет) · `selftest`
  («ВСЁ OK» + 2 факта, exit 0) · `orphans` (0 сирот) · `hex-gate` (hex-литералов в
  studio-ui нет).
- SKIP ×2: `size-gate RUST-STUDIO-ПРОМПТ.md` / `RUST-STUDIO-BOOTSTRAP.md` — файлов
  промптов нет в workspace (гейт живёт там, где лежат промпты). Примечание о честности:
  SKIP size-gate не инкрементирует счётчик в строке «пропущено N» — это поведение
  дословно приложения C.1 мастер-промта (строка 465); фактические пропуски — эти два.
- `red_streak.json` = `{"streak": 0}`.

SKIP ≠ PASS: тесты и ui-headless формально зелёные, но пусты (0 тестов) — скелет фазы 0;
настоящие тесты — фаза 1+.

## 4. Скилл gpui-kit (задача 0.14)

- Команда: `npx -y skills add longbridge/gpui-kit --skill '*' --copy -y` при
  `DISABLE_TELEMETRY=1`, scope **project** (никогда `-g` — правило hb п. 4).
- Установлено: `gpui-kit` (SKILL.md 279 строк + 22 reference-файла: coding-guides,
  conventions, каталог 75+ компонентов, headless-тесты `#[gpui_kit::test]` /
  `TestAppContext` / `TestWindowExt`) и `gpui-kit-design-guides` (SKILL.md 60 строк +
  design-guides.md). Места: `.agents/skills/` (канон студии) + `.claude/skills/`
  (копия для Claude Code); `skills-lock.json` с хэшами версий.
- Проверки по правилу отбора PDF: бан-паттерны (`curl | sh`, `Invoke-Expression`,
  TLS-bypass, чтение `.env`) — **чисто**; оба SKILL.md прочитаны **целиком**;
  frontmatter соответствует стандарту agentskills.io; design-guides требуют
  «tokens before values, no raw hex» — согласуется с hex-gate студии.
- Зачищено: `.kiro/`, `.qoder/`, `.trae/` — копии для инструментов, которые проект
  не использует (установлены CLI автоматически).

## 5. ASSUMPTIONS / UNKNOWN (правило честности)

ASSUMPTIONS:

- **A1.** `START.bat`/`STOP.bat`: комментарии на английском вместо русского (в C.3
  были русские) — cmd.exe нестабильно парсит batch в UTF-8 без BOM при `chcp 65001`
  (наблюдены обрезки команд и мусор в stderr на русских комментариях). Логика и команды
  идентичны C.3; файлы — чистый ASCII. Отмечено в CHANGELOG.
- **A2.** `selftest` — честная заглушка фазы 0 («ВСЁ OK» + 2 выполненных факта, без
  реальных проверок). Полный selftest = порт SelfTest.cs 55 КБ (parity 8, фаза 1+).
- **A3.** PASS `test` и `ui-headless` формально истинны, но пусты (0 тестов) — скелет.
- **A4.** Git-идентичность репозитория: `DotNotFact <140886710+DotNotFact@users.noreply.github.com>`
  — repo-local, как в родительском репозитории `D:\AI` (глобальной конфигурации нет).
- **A5.** `.gitattributes` (LF в репозитории; CRLF только для `.bat`) добавлен сверх
  списка фазы 0 — гигиена репозитория; защищает sh-хук от CRLF.
- **A6.** Факт-часы ≈3.8 ИИ-часа wall-clock (15:52–19:38 MSK) против планового Σmin 40 —
  min есть оценка тимлида из `<time_budget>`; одна сессия без параллельных сабагентов.
  Расхождение зафиксировано в WORKLOG как факт эффективности, не ошибка учёта.

UNKNOWN:

- **U1.** Срабатывание Stop-хука (`.claude/hooks/build-check.ps1`) в живой сессии
  Claude Code/Strata — не проверено в этом окружении (нет триггера сессии). Сам скрипт:
  синтаксис проверен (`[scriptblock]::Create`), логика вычитана (узкие пути, exit 2
  на красный verify). Проверить при первом реальном Stop-событии.
- **U2.** `START.bat` не может запустить демон: бинарь — скелет фазы 0 (нет режима
  `--no-window` и порта 8191); ожидание порта завершится ошибкой. Известный долг
  (TODO.md), демон — фаза 2.
- **U3.** Растеризация пиксельных headless-диффов gpui-kit — **снято, не unknown**:
  в доках скилла API растеризации/пиксель-диффов нет; headless-тесты gpui-kit =
  семантические утверждения (state/focus/layout bounds/AccessKit). Требование снято
  по инж. стандарту 5 (мастер-промт: «проверить возможность растеризации на фазе 0,
  иначе требование снято»). Записано также в IMPLEMENTATION_PLAN и TODO.
- **U4.** `Cargo.lock` version 4 (написан cargo 1.98.0) против `rust-version = 1.85`:
  cargo ≤ 1.81 lock v4 не читают (находка rust-reviewer 0.15; точную stable-версию с
  поддержкой v4 офлайн не верифицировал). Практически некритично: channel = "stable"
  (плавающий; здесь 1.98.0), lock содержит только локальные path-пакеты. Если появится
  CI с закреплённым старым тулчейном (cargo ≤ 1.83) — проверить чтение v4-лока на нём
  (долг — TODO.md).

## 6. Отклонения от мастер-промта (сводно)

- **D1.** Русские комментарии в START/STOP.bat → английские (A1; причина техническая,
  зафиксирована в CHANGELOG).
- **D2.** Арифметика Σmin фазы 0 исправлена до коммита (36/40 вместо 38/42).
- **D3.** Vendor-каталоги `.kiro/.qoder/.trae` удалены после установки скилла (не
  используются проектом).
- Прочее — дословно по C.1/C.2/C.3 (verify.ps1/hydrate.ps1 сверены с приложением
  мастер-промта построчно; size-gate без инкремента счётчика — как в оригинале).

## 7. Как проверить (команды владельца)

```powershell
cd D:\AI\studio-rs
pwsh harness\verify.ps1          # ожидаемо: GREEN, exit 0; SKIP ×2 size-gate
pwsh harness\hydrate.ps1         # снапшот → harness\repo_snapshot.md
git log --oneline                # 0ecb65f + коммит фиксации
cargo test --workspace           # 0 тестов (скелет фазы 0)
.\target\release\aistudio-rs.exe selftest   # «ВСЁ OK»
git config core.hooksPath        # .githooks
```

## 8. Что дальше

1. ~~0.15 — независимое ревью фазы 0~~ — **проведено** (вердикты — §9).
2. **Фаза 1** — реверс-инжиниринг: аудит 27 C#-файлов `D:\AI\app\src` + `web\index.html`
   + recipes/workflows/queue → `docs/parity-map.md` (скелет готов, 10 пунктов).

## 9. Вердикты независимого ревью (задача 0.15, 2026-12-05)

Два независимых ревьюера: свежий контекст, read-only, без истории сессии автора
(изоляция не наруждена; machine-evidence гейта принят из `logs/`).

- **code-reviewer** (DoD C.7 «0 Харнес» + hb пп. 1–11 + приложения C.1–C.3): вердикт
  **«правки (2)»** — находка 1 (minor): протухшая цифра «снапшот 127 строк» в §1 п.10
  (фактический снапшот 114 строк) → счётчик убран (цифра проверяема только прогоном
  hydrate.ps1); находка 2 (minor): незакоммиченные журналы (PROMPTS/REPORT/WORKLOG) →
  закрыты коммитом. Nit (не в вердикте): description студийных скиллов — императив
  «Применять при…» вместо третьего лица → исправлено на «Применяется при…». Всё
  остальное подтверждено: verify.ps1/hydrate.ps1 дословно совпадают с C.1/C.2 (включая
  поведение size-gate без инкремента счётчика — как в оригинале, строка 465 мастер-промта);
  START/STOP.bat логически идентичны C.3; frontmatter скиллов/агентов выдержан машинно;
  «131 файл, 23592 вставок» в ralph_history точно совпадает с `git show --shortstat`.
  Формулировка ревьюера: после двух правок фаза закрывается вердиктом «ок».
- **rust-reviewer** (workspace, линты, граф крейтов, тулчейн): вердикт **«ок»**.
  3 nit + 1 UNKNOWN: (1) `main.rs:36` — избыточный `.map(String::as_str).unwrap_or_default()`
  → исправлен привязкой `Some(cmd @ ("make" | "ps" | "mcp" | "ui"))`; (2) `.gitignore`
  игнорировал `.cargo/` целиком → `.cargo/*` + `!.cargo/config.toml`; (3) нет гейта
  cargo-deny в verify.ps1 (инж. стандарт 4) — на фазе 0 no-op (внешних зависимостей ноль),
  долг записан в TODO.md, включить до первой внешней зависимости; (4) Cargo.lock v4 vs
  rust-version 1.85 → UNKNOWN U4 (§5). Подтверждено без находок: `[lints] workspace = true`
  во всех 8 манифестах; граф зависимостей согласован в трёх местах (корневой AGENTS.md,
  инж. стандарт 1, doc-комментарии lib.rs); 0 рёбер фактических (скелет) → циклов нет;
  в либах нет unwrap/expect/panic/unsafe/`#[allow]`/todo; hex-литералов во всём crates —
  0; selftest честно заглушен (A2); коды возврата — уточнение фазы 1: Program.cs:131–132
  это обработка --no-window в Gui(), НЕ коды возврата (якорь из отчёта rust-reviewer неточен);
  фактическая таблица кодов C# (0/1/2/130) и расхождения с Rust — в docs/parity-map.md (п.9).

**Решение тимлида (сессия):** все 3 nit исправлены в закрывающем коммите; UNKNOWN U4 и
долг cargo-deny записаны (REPORT §5, TODO.md); предодобренное ревьюером закрытие принято
без второго круга ревью — правки журнального уровня, семантика кода не менялась
(единственная правка кода — стиль в main.rs, гейт перезапускался и остался зелёным).
Наблюдение code-reviewer о двух копиях gpui-kit-скиллов зафиксировано правилом
синхронизации в `docs/README.md`.

---

## 10. Задача 2.5 — размер exe: замер и оптимизация (2026-12-06)

Фаза 2 «каркас». DoD фазы 2 (мастер-промт, строка 607): «…оптимизация размера exe
записана». Изменения оставлены в рабочем дереве (не закоммичены — коммит за тимлидом):
единственный файл — `Cargo.toml` (+`panic = "abort"`, +`strip = true` в `[profile.release]`).

### 10.1 Замер (target\release\aistudio-rs.exe, x86_64-pc-windows-msvc)

| Конфигурация `[profile.release]` | Байты | КБ | Δ к базлину |
|---|---|---|---|
| Базлин задачи 2.2: `opt-level="s"`, `lto=true`, `codegen-units=1` | 176 640 | 172,5 | — |
| + `panic="abort"` | 163 328 | 159,5 | −13 312 (−7,5%) |
| + `strip=true` (**итог**) | 163 328 | 159,5 | −13 312 (strip на msvc — no-op) |
| Эксперимент `opt-level="z"` (НЕ применён) | 161 280 | 157,5 | −2 048 от «s» |

### 10.2 Применено / отклонено

**Применено:**

- `panic = "abort"` — −13 312 байт (−7,5%). Убирает landing pads и таблицы раскрутки.
  Безопасно: `cargo test` собирает test-профилем (unwind), `catch_unwind` в crates — 0
  (grep); release-поведение при панике: сообщение + backtrace печатаются, затем abort —
  для CLI/демона приемлемо (процесс и так завершается с ошибкой).
- `strip = true` — замерен эффект: 0 байт (на msvc символы и debug-info живут в отдельном
  PDB, в exe не попадают). Оставлен осознанно: мастер-промт (стр. 337) называет `strip`
  инструментом размера; опция безвредна и сработает при смене таргета или если
  debug-info начнёт вкладываться в exe.

**Отклонено:**

- `opt-level = "z"` — замерено: −2 048 байт (−1,3%) против «s». Мастер-промт (стр. 337)
  дословно фиксирует `opt-level = "s"`; «z» дальше режет скорость (рендер GPUI в фазах
  4–5) ради ~2 КБ. Отклонено данными и цитатой.
- `crt-static` — осознанно отложен ранее (увеличил бы размер); не тронут.
- `lto = "thin"` / `codegen-units > 1` — уже стояли оптимальные для размера значения
  (`lto = true` = fat LTO, `codegen-units = 1`); цена — более медленная сборка (~2 с
  пересборки после правки профиля, 9 пакетов в lock). Приемлемо.

### 10.3 Бюджет размера из мастер-промта

**Численного порога размера exe в `D:\AI\RUST-STUDIO-ПРОМПТ.md` нет** — поиск по словам
размер/КБ/байт/size/strip/panic/бюджет/порог/МБ дал только качественные упоминания:

1. Строка 337 (`<windows11_contract>`), дословно: «Портативный exe: target
   `x86_64-pc-windows-msvc`, Win10 1803+ (UCRT встроен, рантайм не ставить);
   `strip`/`opt-level = "s"`/LTO для размера; exe без подписи — SmartScreen
   предупреждает впервые, записать в README (как у StreamTube).»
2. Строка 244 (perf-auditor): «размер exe против бюджета» — без числа.
3. Строка 607 (DoD фазы 2): «…оптимизация размера exe записана».

Итоговый вывод: exe в бюджете в том смысле, в каком бюджет задан — портативный
самодостаточный файл, весь инструментарий размера из стр. 337 (`strip` + `opt-level="s"`
+ LTO) применён или обоснованно отклонён, записано здесь. Численного порога нет →
UNKNOWN U5.

### 10.4 verify.ps1 — полный прогон после изменений

**GREEN, exit 0** (2026-12-06, `logs/verify.log`): PASS fmt · clippy · build ·
test (9 passed, 0 failed) · ui-headless · selftest («ВСЁ OK») · orphans · hex-gate;
SKIP ×2 size-gate (нет файлов промптов в workspace — ожидаемо, SKIP ≠ PASS, как в §3).
`red_streak.json` сброшен в 0.

Уточнение о size-gate (строки 31–35 verify.ps1): это гейт **строкового объёма промптов**
(приложение D.8: ПРОМПТ ≤ 900 строк, BOOTSTRAP ≤ 160; пороги захардкожены в скрипте),
а не размера exe — exe-размер в verify.ps1 не гейтится. Поэтому «size-gate зелёный» по
задаче 2.5 означает: гейт работает штатно и печатает SKIP по ожидаемой причине.

### 10.5 UNKNOWN / наблюдения

- **U5.** В мастер-промте нет числового бюджета exe (см. 10.3). Предложение тимлиду:
  зафиксировать порог числом (perf-auditor, строка 244 обещает «размер exe против
  бюджета») до фазы 4+, когда GPUI-зависимости резко увеличат размер.
- Наблюдение: 163 КБ — exe фазы 2 (скелет: CLI + HTTP-демон, 1 внешняя зависимость —
  anyhow). С GPUI/gpui-kit (фаза 3+) размер вырастет существенно; текущий профиль
  (s + fat LTO + cgu=1 + abort + strip) — правильная база, пересмотр имеет смысл после
  первого GPUI-замера.
- Правка профиля потребовала терминального перевода строки в конце `Cargo.toml`
  (файл исторически был без него) — видно в diff как +1/−1 на `codegen-units = 1`.

## 11. Фаза 2 «Каркас» — DoD C.7 (финальный гейт, 2026-12-06)

Финальный гейт фазы 2. verify.ps1 зелёный 3 прогонов подряд (exit 0 ×3, red_streak 0);
`cargo build` 0/0 (clippy `-D warnings` + build PASS). DoD C.7 (мастер-промт, строка 607) —
все применимые пункты закрыты:

| Пункт DoD C.7 | Чем закрыт |
|---|---|
| `cargo build` 0/0 | verify.ps1: clippy `-D warnings` + build PASS |
| Портативный exe стартует из чистой папки | 2.2 — exe из чистого temp, без зависимостей от репо / D:\AI |
| Все применимые проверки verification_gate зелёные (пропуски логируются) | verify GREEN ×3 подряд; SKIP ×2 size-gate + ui-headless 0 тестов — залогированы (SKIP ≠ PASS) |
| START/STOP работают по контракту | 2.3 — E2E 4× + фикс START.bat:15 (окно консоли скрыто) |
| daemon (--no-window) жив | 2.1 — bind :8191, один инстанс, HTTP-200 |
| CI зелёный | 2.4 — локальный гейт verify.ps1 (remote нет; трактовку выносит владелец) |
| Оптимизация размера exe записана | 2.5 — −7,5% (176 640 → 163 328 Б), REPORT §10 |

SKIP ≠ PASS: пропуски (size-gate ×2 — файлов промптов нет в workspace; ui-headless — 0 тестов
на этапе каркаса) явно залогированы, НЕ засчитаны как пройденные. Живое железо (окно GPUI,
рендер) — не проверяется на этапе каркаса (фазы 4–6).

Итог: фаза 2 «Каркас» — все применимые пункты DoD C.7 закрыты. На подтверждение владельцу:
трактовка «CI зелёный» = локальный гейт verify.ps1.

## 12. Фаза 3 — studio-core: задачи 3.1 и 3.2 (2026-12-06)

### 12.1 Задача 3.1 — доменные модели и рецепты
Изолированное ревью 4da768ec: «готово»; закоммичено (d42d4c5). Отклонения от C# — docs/decisions.md.

### 12.2 Задача 3.2 — песочница + BuildJob
Изолированное ревью 5c3e75b3: «готово». MAJOR ×2 устранены до коммита: M1 — `Under` на байтовом
сравнении (срез строк паниковал на не-ASCII-пути — DoS-вектор в security-проверке песочницы);
M2 — ветка extraFile дословно C# (Program.cs:266–271). Машина: 91/91 тестов studio-core,
verify.ps1 GREEN (exit 0; SKIP ×2 size-gate залогированы — SKIP ≠ PASS).

UNKNOWN: UNC-корень песочницы (`\\server\share`): .NET нормализует его в `\\?\UNC\...`, здесь UNC
сохраняется как есть — нормализация не проверена исполнением (комментарий sandbox.rs:64–65); в
песочнице студии не встречается, расхождение строгее (fail-closed).
ASSUMPTIONS: `FsFacts`/`FileTexts` — факты диска и чтение входных файлов приходят параметрами
(0 I/O в src studio-core); подключение к реальному диску — задача 3.4.

## 13. Фаза 3 — studio-queue: задача 3.3 (2026-12-06)

Очередь (studio-queue): атомарный queue.json + восстановление из .bak, error-card, id 8-hex,
Auto не сериализуется, QueueOps bulk (лимит 500 — параметр), next_runnable дословно
(Queue.cs:157/162), restore-колбэк с каналом ошибки. 35 тестов (workspace 157); мутации —
все новые тесты краснели на сломанном коде. Изолированное ревью a19aff13 (2 раунда):
раунд 1 «НЕ ГОТОВО» (B1 — .bak не поднимался при отсутствии основного файла; M1 —
next_runnable инвертирован; M2 — доки; 13 MINOR) → все исправлены; раунд 2 «ГОТОВО»
(7 из 8 NIT исправлены; NIT-5 → decisions.md). verify.ps1 GREEN (exit 0; SKIP ×2 size-gate —
SKIP ≠ PASS). Закоммичено.

UNKNOWN: cross-restart коллизии id (32-битное пространство, персистентного счётчика между
перезапусками нет — не протестировано и не гарантировано; known-bugs); owner-loop не портирован
(start/pause(group)/Move/Remove/ClearFinished/TryClaim, ▶, перечитывание входных файлов при ▶
Program.cs:378, закрепление projectId Queue.cs:90); bulk voice для film (QueueOps.cs:59–62 —
пересборка Job на вызывающей стороне); поведение File.Replace на уровне ОС не эмулировалось
(принято по документации); реальный обрыв процесса между rename'ами не эмулировался kill-ом
(состояние «основной отсутствует, .bak есть» смоделировано удалением файла — эквивалентно
для Load).
ASSUMPTIONS: атомарная запись — два rename вместо File.Replace (в std аналога нет; худший
случай — потеря одного поколения состояния, .bak поднимается при Load); save()/add() → Result
fail-loud (C# проглатывает IOException — Queue.cs:140–142); лимит bulk — параметр вызывающему
(500 — QueueOps.cs:19; источник settings.queue_bulk_limit — 3.4).

## 14. Фаза 3 — studio-core: задача 3.4 (2026-12-06)

Настройки (studio-core): settings.json (ВСЕ числа, включая доп. — DaemonPort=8191,
QueueBulkLimit=500, VramMutexGb=14.4, 11 health_* порогов), 10 производных путей дословно,
дефолты Settings.cs:9–42, load без падений (карантин .corrupt, BUSY_WARNING, BOM,
stale-rewrite), атомарный save (два rename — отклонение, decisions.md), Component::full_path
(Recipes.cs:303–304). +22 теста (studio-core 113, workspace 157); мутации ×5. Изолированное
ревью 0c434c14: «ГОТОВО» (календарь Хиннанта сверен с оракулом .NET DateTime; снимок
реального settings.json — SHA256 сверен, без секретов). verify.ps1 GREEN (exit 0;
SKIP ×2 size-gate — SKIP ≠ PASS). Закоммичено.

UNKNOWN: есть ли у владельца на машине ключи settings.json сверх снимка (снимок 06.12.2026,
21 поле; неизвестные ключи serde игнорирует — load не упадёт); точное поведение File.Replace
на том же томе (принята rename-схема — решение 3.3); потребители доп. чисел не подключены
(studio-cli DAEMON_PORT const main.rs:35, queue bulk limit — TODO, последующие задачи).
ASSUMPTIONS: `tests/data/settings.json` как fixture — снимок реального файла, без
учёток/ключей/токенов (пути, localhost-URL, числа, имена моделей), provenance 06.12.2026;
CRLF нормализуется git в LF (.gitattributes *.json eol=lf) — на тесты не влияет
(include_str! + JSON-парсинг); атомарный save — два rename вместо File.Replace (окно —
при смерти процесса основной файл отсутствует → дефолты, прежнее состояние в .bak для
ручного возврата; паритет с C# Load — настройки не авто-восстанавливаются).

## 15. Фаза 3 — studio-core: задача 3.5 (2026-12-06)

Реестр проектов (studio-core): `Project` (12 полей дословно), `seed` (Projects.cs:19–32,
пути бренда из Settings — «никакого Project в коде ядра»), `resolve` (SelfTest.cs:438–440
дословно: явный id → тема → активный → первый → Seed general), мутации с дословными
сообщениями, валидация (порядок + гейты), `roots`, `prompt_path` (98–104, связь с 3.1 —
резолв Recipe.prompt вызывающая сторона, паттерн Program.cs:1269–1271). 0 I/O в src
(образец 3.2; диск — вызывающая сторона, RegistryLoad::Seed флаг). +25 тестов
(studio-core 138, workspace 182 = cli 9 + core 138 + queue 35); мутации ×3 (ветка
prompt_path, порядок resolve, delete-гейт). Изолированное ревью 904dc190 (~13 мин):
«ГОТОВО» — BLOCKER/MAJOR нет; MINOR-1 (доки — этот коммит), MINOR-2 (тест-ключи
ProjectNameMaxLen — добавлены тимлидом: assert дефолта + ключ конфига), MINOR-3
(ASCII-фолдинг find против Unicode-тем resolve — decisions.md + follow-up TODO).
Снимок projects.json: без секретов, отличие только EOL (git нормализует). verify.ps1
GREEN (exit 0; SKIP ×2 size-gate — SKIP ≠ PASS; честно: первый прогон RED на fmt-гейте —
1 красный из бюджета 2; UNVERIFIED-заявление — текущий GREEN подтверждён ревьюером).
Закоммичено.

UNKNOWN: исчерпывающее равенство char.IsLetterOrDigit и is_alphanumeric не проверено на
всех Unicode-классах (край No-категория); UNC-ветка IsPathRooted — поведение совпадает
(ведущий разделитель → true), на реальном UNC не тестировалась (в песочнице не встречается);
тест на поведение «явный null ≠ отсутствие поля» не написан (отклонение (6) признано —
типизированное тело не различает без Option<Option<T>>); заявление автора про fmt-RED
неопровержимо (logs не хранят PASS/FAIL-шапки; red_streak обнулился GREEN-прогоном
ревьюера).
ASSUMPTIONS: tests/data/projects.json как fixture — снимок реального файла (06.12.2026),
без учёток/ключей/токенов (скан ревьюера); запись реестра на диск — вызывающая сторона
(атомарная схема .tmp→.bak 3.3/3.4); строгая типизация serde — fail-closed в Seed (в
снисходительность ToString() C# не воспроизведена — решение); ASCII-фолдинг find —
направление безопасное (id — ASCII-слаги), Unicode-фолдинг — follow-up TODO.

## 16. Фаза 3 — studio-core tests: задача 3.6 (2026-12-06)

Зелёные тесты + срез чек-листа SelfTest.cs: docs/selftest-checklist.md расширен НА МЕСТЕ
(аудит фазы 1 сохранён, 6bc3b3c) — все 125 проверок SelfTest.cs (601 строка) со статусами:
covered 20 / deferred 100 / n/a 5; per-check таблицы по областям. Найдено 6 gap
(#39/#86/#90/#106/#107/#109) → закрыты 3 новыми тестами (test-only добавления:
build_job.rs +39, ops.rs +59, queue.rs +123; продуктовый diff 0): уровень по умолчанию
(Program.cs:231), голос только целевым списком id (SelfTest.cs:421), перезапуск сохраняет
4/4+группу+шаги+голос (SelfTest.cs:488–492; restart_copy — реальный файл + load).
Мутации ×9 (licenses to_lowercase, faces 20000→2000, sandbox разделитель '\', 6
верификаций gap-тестов) — все краснели на сломанном коде, откатаны точечно. Тесты:
studio-core 139, studio-queue 37, cli 9, workspace 185 — зелёные. verify.ps1 GREEN
(exit 0; SKIP ×2 size-gate — SKIP ≠ PASS; red_streak 0). Изолированное ревью d30996e8
(~8 мин): «ГОТОВО» — независимый пересчёт 20/100/5=125 (покрытие #1–125 полное),
23 проверки сверены с C#-якорями, 36 covered-тестов grepped, три теста прочитаны
полностью, 9 мутаций проверены чтением, гейты перезапущены. MINOR (checklist:74/77 —
неверное имя теста) исправлен тимлидом; README.md дополнен строкой индекса.
Закоммичено. **core-DoD фазы 3 (C.7 «3 Ядро») закрыт: 6/6 задач.**

UNKNOWN: точный состав deferred-строк #95–96 зависит от непортированного Lesson.CondenseDoc
(ссылка на план в чек-листе); ассерт «4 из 4» (count) в restart-тесте отдельной мутацией
не гонялся — счёт покрыт corrupt_main_file_recovers_from_bak (честная нота автора,
зафиксирована в чек-листе); литеральных Check( в SelfTest.cs — 101, часть в циклах
(×уровень/×8/Parallel) — 125 есть нумерация аудита фазы 1, не противоречие (сверено
ревьюером).
ASSUMPTIONS: чек-лист расширен на месте (не новый файл — аудит фазы 1 сохранён);
#33/#85 covered с нотами (existence файлов — deferred #9; film-голос — deferred);
#8 → deferred со сноской (Remotion optional, SelfTest.cs:46–48 «нет файла → SKIP,
не сбой»); Расширение фазы 3 (план:205–216) — после панели владельца (7 вопросов,
RESEARCH-MEDIA §7) или вливание в фазы 6/7/8.

## 17. Фаза 3 — studio-cli: задача 3.7 (2026-12-06)

Вертикальный срез order_of_work п.3 (core+queue+CLI make dry-run) — закрыт хвост «CLI make».
`aistudio-rs make …`: parse аргументов → payload (24 ключа, порядок C# JsonObject) →
BuildJob → JobQueue::add — тот же путь, что Enqueue окна (parity-map:62). Коды возврата
0/1/2 паритет (parity-map:59); справка дословно Program.cs:1325–1327; «QUEUED {id}» :1422;
тест песочницы --prompt-file отказывает в BuildJob ДО JobQueue.Add (DoD C.7 — очередь
владельца не засоряется реальными задачами).

Отклонение (interim до фазы 7): `make` пишет queue.json напрямую (BuildJob+Add), НЕ через
HTTP api/run живого окна — демон фазы 2 без API очереди, путь C# (POST api/run,
Program.cs:1414) невозможен до studio-api. Триггер возврата — фаза 7 (make →
127.0.0.1:8191 api/run); scoped-правило studio-cli/AGENTS.md «make/ps ходят в daemon через
127.0.0.1» — целевая архитектура, не переписана, восстановится в фазе 7. Полная запись —
decisions.md 06.12; гонка Load+Add + degraded-восстановление (projects=[]/object_info=None)
+ сосуществование с C#-окном — known-bugs [Open] (ревью 98abe27c MAJOR-1).

Тесты: 18 studio-cli (real temp AiRoot, реальный queue.json, моков нет — banned), мутации
×3 краснели и откатаны. Изолированное ревью 98abe27c: «ГОТОВО» — свой E2E бинарника
(QUEUED/usage/sandbox дословно против C#). MINOR-1 (flake: PID-temp каталог переиспользовался
между прогонами → nanos-суффикс для cross-run уникальности) + MINOR-3 (BOM-strip
recipes.json, parity Recipes.cs:82 / File.ReadAllText) исправлены тимлидом; cargo test
-p studio-cli 18/18, clippy -D warnings 0, fmt 0. Полный verify.ps1 — батчем с theme/media
перед коммитом (media WIP был красен).

UNKNOWN: посимвольный паритет всех 24 payload-ключей сверх сверки с C# JsonObject по
parity-map (полный независимый diff полей не гонялся); follow-loop (--wait
STAGE/PROGRESS/FILE) не портирован — отложен до фазы 7 (TODO 3.7 deferred).
ASSUMPTIONS: прямая запись queue.json безопасна при dry-run (владелец не запускает ▶ до
фазы 7, очередь локальна/пуста); degraded-состояние (projects=[]) приемлемо interim —
known-bugs, фикс в фазе 7.

## 18. Фаза 5 — studio-theme: стилевой файл (2026-12-06)

DoD C.7 «5 Стилевой файл»: studio-theme + пиксельные примитивы (дизер 4×4) + showcase всех
17 шаблонов. Реализовано zero-deps крейтом (gpui/serde на уровне workspace НЕ подключены —
[workspace.dependencies] отсутствует, подтверждено автором и ревьюером): theme/pixel.json
(схема C.5 ПРОМПТ:557–590; палитры dark/light дословно :562–563), tokens.rs — зеркало с
якорями файл:строка + структурная сверка 7 тестами через minijson #[cfg(test)]; templates.rs
— 17 шаблонов (TemplateKey::ALL, порядок :188, сверено со скиллом pixel-style); dither.rs —
Bayer 4×4 стандартная (рекурсивная B2→B4, проверено ревьюером вручную); pixel.rs — Grid/Mask,
outline_1px 4-соседство, sprite_shade свет-сверху/тень-снизу (Котик.txt:14), integer_scale/
nearest (анти-слоп); contrast.rs — WCAG 2.1 (пороги 4.5/3.0; минимум 3.28 = light accent/bg,
спека :592 — независимый пересчёт ревьюером своим скриптом: 0 падений, мин 3.2797); color.rs —
строгий #rrggbb. Showcase = headless-тесты (17 per-template + 3 агрегатных): gpui нет →
визуальный рендер невозможен; ResolvedBlock-формат = то, что ui-qa §7 (:223) будет сверять
в фазе 6; артефактов достаточно для DoD фазы 5 (оценка ревьюера). Тесты: studio-theme 70
(50 lib + 20 integration) зелёные; clippy/fmt exit 0. Мутации ×4 (Bayer-ячейка, ключ шаблона,
hex палитры, type scale) — все краснели, откачены. verify.ps1 — GREEN после закрытия media-WIP
(Workspace в момент задачи был загрязнён WIP автора studio-media — 2 красных ws::tests::*,
fmt --all красный только на media-файлах; не регрессия темы). Изолированное ревью 27870c5a
(~31 мин): «ГОТОВО» — BLOCKER/MAJOR/MINOR нет; NIT-1 (minijson не сверяет prose-поля
dither.impl/contrast.note), NIT-2 (ASSUMPTIONS подтвердить фазе 6/владельцу), ИНФО (доки в
том же коммите; gpui-решение за тимлидом). Закоммичено.

UNKNOWN: точные значения не зафиксированы спекой и приняты как ASSUMPTIONS (skeleton=
Pending templates.rs:352; длительность автоскрытия тоста templates.rs:220; mapping кнопки
«белый/графитовый» templates.rs:169; outline 4-соседство pixel.rs:190 — минимальное прочтение
брифа) — подтвердить в фазе 6/владельцу. gpui/gpui-kit/serde wiring — workspace-решение
тимлида (prerequisite фазы 6; записано в decisions). Бинарный визуальный showcase (живое окно
375/768/1280 × dark/light) + ui-qa — фаза 6.
ASSUMPTIONS: zero-deps допустим для DoD фазы 5 (рантайм-консумпция pixel.json не требуется;
зеркало+тест-гейт закрывает drift); showcase headless достаточен для «showcase всех 17
шаблонов готов» (визуальная часть ui-qa — фаза 6); Bayer 4×4 стандартная (бриф задаёт только
имя паттерна); палитры/числа — только из ПРОМПТ:557–592 + Котик.txt (якоря реальны, сверены
ревьюером).

## 19. Фаза 4 — studio-media: адаптеры движков + VRAM-мьютекс (2026-12-06/08)

DoD C.7 «4 Движки» (медиа-часть; п.5 order_of_work): адаптеры ComfyUI /prompt + WS-прогресс,
Ollama /api/chat, TTS-сборка, VRAM-мьютекс. Пункты DoD на живом железе (движки, VRAM-замеры) —
SKIP «отложено до cutover» по правилу ПРОМПТ:620 (движки без владельца не запускались);
watchdog/сироты процессов — волна studio-proc (proc-часть C.7 «4 Движки»). Реализовано:
ComfyClient (comfy.rs, 998) — POST /prompt дословно (порядок ключей C# JsonObject), один retry
при retryable, outputs (temp-пропуск/subfolder/distinct), фоновый VRAM-сэмплер /system_stats,
put_input, interrupt/delete_from_queue/free без cancel-токена (очистка VRAM обязана уйти в провод
даже после отмены владельца — Program.cs:741/1208–1212); MediaConfig (config.rs, 109) — все
хардкоды C# дословно с якорями файл:строка (таймауты/ретраи/num_ctx 8192/keep_alive); рукописный
HTTP/1.1 (http.rs, 524) поверх TcpStream — таймауты+отмена через select!, без reqwest/hyper
(малая поверхность зависимостей, полный контроль отмены); WS-клиент RFC 6455 (ws.rs, 370) —
рукопожатие с проверкой Sec-WebSocket-Accept, фреймы/фрагментация/ping/pong/close, свои
SHA-1+base64 (без внешних крейтов; expect в либах запрещён — regex исключён, парсеры ручные);
LlmClient (llm.rs, 343) — /api/chat NDJSON-стрим, keep_alive 0(число)/"2m"(строка) дословно
(Llm.cs:33,46), images base64, schema>json, loaded (/api/ps, round-to-even), unload без ct
(Llm.cs:91–94), clean, web_task; TTS (tts.rs, 323) — сборка команд tts_say.py/tts_prep.py
дословно, разбор PROGRESS/PREP/wav-строк, rename pNN, prep.json (скрипты НЕ запускаются —
правило 2 CLAUDE.md); VramMutex (vram.rs, 119) — tokio Semaphore(1) в Arc (acquire_owned,
tokio ≥1.53), порог из Settings::vram_mutex_gb (14.4 ГБ — конфиг, не хардкод; требование
parity-map:132, в C# нет), VramGuard drop ≈ Release (Program.cs:724), VramBusy дословно
(Program.cs:721), needs_ollama_unload строго >, parse_vram_csv МиБ→ГБ /1000; plan.rs (77) —
шов BuildJob: VramAction/FREE_ALL/JUDGE/vram_actions/plan как ДАННЫЕ (воркер исполняет под
VramMutex) + документирован пробел studio-core (trait EngineSink + RunItem); studio-core не
тронут (граница media → core). Зависимости (+11/−0 к stub): studio-core (path), thiserror 2,
serde_json 1, tokio 1 (rt/rt-multi-thread/net/io-util/time/sync/macros), tokio-util 0.7;
dev-deps нет — харнесс свой (tests/common/mod.rs, 306: test-серверы HTTP/WS/Ollama, моков нет).

Тесты: studio-media 47 (lib 3 [ws.rs] + comfy_client 14 + llm 11 + smoke 2 + tts 12 + vram 5) —
зелёные; clippy -p studio-media --all-targets -D warnings 0; fmt 0. Мутации ×5 (краснели,
откачены точечно): /prompt→/promptX → submit_prompt_body_verbatim; retry-guard→false →
run_connection_lost_retry_succeeds; фильтр "temp"→"temp_never" → run_happy_path_progress_outputs_vram;
Semaphore(1)→new(8) → vram_mutex_serializes_two_engine_calls + vram_try_lock_busy_verbatim;
keep_alive UNLOAD(0)→KEEP("2m") → chat_unload_keep_alive_is_number_zero.

Ревью: изолированное 0b9328e1 (06.12): «НЕ ГОТОВО» — MAJOR-1: llm.unload с отменённым токеном
владельца не доходил до провода (класс: очистка VRAM обязана уйти после отмены, иначе две модели
в VRAM = OOM); MINOR-1 (чужой prompt_id-кадр → лишний callback, comfy.rs:803–810 против
Comfy.cs:273), MINOR-2 (executing node=null — Rust завершает без промежуточного репорта ≤99%,
C# даёт один через Report(), Comfy.cs:282+295). Фикс автора (2e1f5747, ~12–15 мин): llm.rs:281–292 —
pub async fn unload(&self): параметр cancel убран, внутри свой свежий CancellationToken::new() (:289),
ошибки глушатся let _ = (паттерн C# Llm.cs:91–94, симметрично ComfyClient::free comfy.rs:355–366);
док-комментарий :276–280 (Llm.cs:91–94; Program.cs:741/1208–1212; AGENTS.md:25). Регресс-тест
tests/llm.rs:373–398 unload_reaches_server_even_when_owner_cancelled: владелец-токен отменён до
вызова (:385), ассерт что /api/generate ДОШЁЛ до провода (:388–391) с телом {model, keep_alive: 0}
(:393–397). Вызовы обновлены: tests/llm.rs:358/:370/:386, tests/vram.rs:112 (старых вызовов с
токеном в дереве нет — grep ревьюера). Комментарии comfy.rs:686–690/:753–755 (MINOR-2, поведение
не тронуто). Тимлид верифицировал: 47/47, clippy/fmt 0, scope = только studio-media, CJK 0,
verify.ps1 GREEN (06.12 + повтор 07.12). MINOR-1/2 приняты тимлидом с пометкой (decisions.md +
known-bugs.md). Ре-верификация 0b9328e1 (08.12, независимый повторный прогон по дереву:
fmt/clippy 0, test 47/47 exit 0): «ГОТОВО» (код крейта) — при условии состава коммита; чек-лист
(REPORT §19 + decisions + known-bugs + рутина CHANGELOG/TODO/WORKLOG/ralph) закрыт этим коммитом.

Урок харнеса (accept-key цикличность): тест-сервер WS считает Sec-WebSocket-Accept той же
публичной функцией, что и клиент под тестом (tests/common/mod.rs:217 и src/ws.rs:126–133) —
интеграционные WS-тесты не могут поймать сломанный accept-key/SHA-1 (сойдутся на одной неверной
функции). Единственный щит — юнит-RFC-векторы (sha1_rfc3174_vectors,
ws_accept_matches_rfc6455_example); именно они поймали опечатку константы h2 (0x98BA_CDFE вместо
0x98BADCFE): интеграционные тесты остались бы зелёными, а живой ComfyUI отклонил бы рукопожатие.
Записано в known-bugs [Open]; при ревью крейтов с WS учитывать (независимая реализация accept в
харнессе — будущее).

Баги, пойманные тестами за фазу (честность): (1) опечатка SHA-1 h2 (сломала бы живой WS — см.
урок выше); (2) класс «cleanup с отменённым токеном не доходит до провода» — сначала в comfy
(поймал свой тест run_cancelled_cleans_up), потом в llm unload (поймал ревьюер 0b9328e1) — оба
починены + регресс-тесты. ws_delay харнеса (задержка кадров после 101) — детерминизм VRAM-
сэмплера в сжатом тесте (в проде ComfyUI молчит секунды — проблемы нет).

SKIP (отложено до cutover — ПРОМПТ:620, правило 2 CLAUDE.md): живые ComfyUI/Ollama/TTS-
подключения; nvidia-smi/NVML живым процессом (parse_vram_csv покрыт юнит-тестом); исполнение
tts_say.py/tts_prep.py (покрыты сборка команды + разбор вывода); EnsureStartedAsync/подъём
движков — волна studio-proc; E2E-генерация через очередь — волна queue/api; VRAM-замеры на живом
железе владельца — cutover (C.7 «4 Движки»); plan() из BuiltJob не покрыт (шов не построен;
покрыты vram_actions + константы).

UNKNOWN: random_key (nanos^pid LCG, без rand-крейта — не криптостойко; нужен ли rand — ?);
числа MediaConfig = C#-хардкоды дословно (выносить ли в settings.json — ?); PROGRESS-парсинг
ASCII-цифры вручную (.NET \d — Unicode; может ли tts_say.py дать не-ASCII — маловероятно, ?);
idle-line таймаут llm.chat (60 с между NDJSON-строками) — НЕ ПОКРЫТ тестами (харнесс пишет тело
разом; idle-first покрыт); порядок WS-кадров живого ComfyUI НЕИЗВЕСТЕН (эталон — модель C#);
edge-кейсы Ollama NDJSON — ?; put_input имена aistudio_{len:x}_{ticks:x}{ext} при конкурентных
копированиях (коллизии практически невозможны, под конкурентностью не тестировалось — ?).

ASSUMPTIONS: порог VRAM 14.4 ГБ — требование studio-media (parity-map:132; ПРОМПТ L122/126/157;
AGENTS.md:25), в C# нет; из Settings::vram_mutex_gb; превышение строгое (>). VramMutex = tokio
Semaphore(1) ≈ C# SemaphoreSlim(1,1) (Program.cs:14, 721–724). Cleanup-вызовы (comfy
interrupt/delete/free, llm unload) без ct — C# так же (Comfy.cs:130–144, Llm.cs:91–94).
keep_alive Ollama: 0 (число) unload / "2m" (строка) иначе — дословно (Llm.cs:33,46). Все
таймауты/ретраи — C#-хардкоды дословно в MediaConfig (правило «числа только из конфига» = единый
источник чисел; вынос в settings.json — UNKNOWN). WS-прогресс = модель C#: события WS + опрос
/queue при тишине (queued(): 3 попытки, при провале Ok(true)). executing node=null и чужой
prompt_id-кадр — принятые отклонения (decisions/known-bugs). Шва BuildJob нет — plan.rs
документирует потребность (EngineSink + RunItem); studio-core не тронут. Имена clientId/put_input
не криптостойки. Закоммичено.

## 20. Фаза 4 — studio-proc: управление процессами Windows (2026-12-08)

Задача: proc-часть DoD C.7 «4 Движки» (п.5 order_of_work: «studio-media + VRAM-мьютекс +
процессы + daemon-режим»). Крейт-библиотека Windows-процессов: Job Objects, менеджер,
PID-файлы, watchdog, детект портов, инвентаризация, классификация ролей, nvidia-smi.
Не подключён к cli/демону (фаза 7). Автор — сабагент 0d589c13 (~2 ч: 00:03–02:03 МСК);
изолированный ревьюер aa56607d (~8 мин: 02:08–02:16).

### Что построено (якоря файл:строка)
- job.rs:78 `Job::create` — Job Object + `KILL_ON_JOB_CLOSE` всегда (безусловно, job.rs:102) +
  лимиты из конфига (0=выкл); Drop закрывает дескриптор → дерево добивается.
- manager.rs:220 `spawn` — `CreateProcessW` CREATE_SUSPENDED → привязка к Job → `ResumeThread`;
  при отказе привязки процесс добивается до инструкций (сирота исключена). manager.rs:306
  `kill_all` (taskkill /F /T + ожидание). manager.rs:340 Drop менеджера = shutdown.
  Кавычинг командной строки — MSDN-правила, roundtrip через реальный `CommandLineToArgvW`.
- pidfile.rs:148 `verify_running` — сверка PID→имя образа (`QueryFullProcessImageNameW`);
  протухший PID/нет доступа → kill ЗАПРЕЩЁН. pidfile.rs:181 `stop_by_pidfile` (сверка →
  taskkill /F /T → ожидание `PidVerifyWaitSec` → Killed/Refused/NotConfirmed).
- watchdog.rs:131 `poll` — зависание (тишина прогресса ≥ `WatchdogStallSec`) / зацикливание
  (жизнь ≥ `WatchdogMaxRuntimeSec`) → останов дерева + событие; watchdog.rs:180 `append_report`
  (JSON Lines). Сценарий «зацикливание → останов + отчёт» — тест max_runtime_stops_looping_process.
- ports.rs:34 `detect_ports` — `Get-NetTCPConnection -State Listen` (НЕ netstat; тест
  script_mentions_get_net_tcp_connection_not_netstat пинит); порты из конфига: 8188/11434 из
  ComfyUrl/OllamaUrl, 8190 из StudioPort (config.rs:193 ports_to_detect).
- inventory.rs:68 `list_processes` (`Get-CimInstance Win32_Process`: ProcessId/ParentProcessId/
  Name/CommandLine/ExecutablePath); inventory.rs:97 `studio_processes` (классификация + RAM
  `K32GetProcessMemoryInfo` + VRAM nvidia-smi, сортировка по роли — паритет Procs.cs:15–37,
  свой процесс исключён Procs.cs:28); inventory.rs:136 `find_comfy` (Procs.cs:40–51);
  inventory.rs:169 `kill_studio_process` (Procs.cs:106–109).
- classify.rs:95 `classify` — 11 ролей parity-map:143 дословно по ветвям Procs.cs:53–71
  (порядок = семантика: ComfyUI/TTS-правила раньше «Python из AiRoot»).
- nvidia.rs:44 `vram_by_pid`, nvidia.rs:66 `gpu_summary` (паритет Procs.cs:74–104; при ошибке —
  нули + available=false вместо молчаливых нулей C# — принятое отклонение).
- tools.rs (внешние вызовы с таймаутом + убийство по таймауту, CSV-парсер), sys.rs (живость/
  образ/ожидание/taskkill/RAM), config.rs:151 `ProcConfig::load`, error.rs (thiserror,
  «что случилось + что сделать»).

### Тесты и гейты
66 тестов (42 lib + интеграционные 7 job_tree_orphans + 6 pidfile + 4 watchdog + 4 inventory +
3 ports). Настоящие дети (cmd/ping + .bat с внуком через `start /b`), temp-каталоги, моков нет
(grep mock/fake/stub = 0). Движки НЕ запускались (правило 2). Гейты: cargo test -p studio-proc
66/66 exit 0; clippy --all-targets -D warnings 0 (ревьюер после cargo clean -p studio-proc);
fmt --check 0; build --workspace 0; CJK 0 (21 файл), BOM 0, CRLF 0 (LF). Сирот после прогонов
нет (Get-CimInstance ping.exe пусто; ревьюер добил единственную leftover-копию cmd.exe от
мутационного прогона, LEFT=0).

### Мутации
×5 (автор): job.rs LimitFlags=0 (снял KILL_ON_JOB_CLOSE) → manager_drop_kills_whole_tree_zero_orphans
красный («сирота: процесс жив после закрытия Job»); watchdog stalled=false →
stall_stops_process_and_writes_report красный; classify правило ComfyUI → rule_order_is_semantic
красный; pidfile сверка имени → всегда Match → stop_by_pidfile_refuses_stale_... красный (чужой
убит); config studio_port → хардкод 8190 → numbers_come_from_config_file красный. Все откачены
точечно. Ревьюер aa56607d независимо повторил 2 из 5 (в копии %TEMP%, дерево не трогал):
KILL_ON_JOB_CLOSE→0 и pidfile verify→всегда Match — обе покрасили как обязаны.

### Проверка сирот (метод)
Тест orphan_check_via_get_process_and_cim: дерево (ребёнок + внук, найден по ParentProcessId в
живом Win32_Process) видно через Get-Process -Id И Get-CimInstance ДО закрытия менеджера; после
закрытия (потеря родителя, KILL_ON_JOB_CLOSE) — ни тот, ни другой не видят (wait_dead по
OpenProcess/GetExitCodeProcess + PS-проверка). Нюанс: zombie с открытым дескриптором может
попадать в enumeration — дескриптор закрывается до PS-проверки.

### Ревью (изолированный, aa56607d, ~8 мин)
«ГОТОВО» — BLOCKER 0 / MAJOR 0 / MINOR 0 / NIT 1 / ИНФО 3. Machine-перепроверка: 66/66, clippy 0
(после cargo clean), fmt 0, CJK/BOM/CR 0 (21 файл), скоуп чистый (studio-proc + lock), lock =
Cargo.toml deps, новых package-записей нет; запрет движков (grep — только комментарии/класс-
строки/тест-данные); thiserror только; unwrap/expect/panic в либ-коде 0 (все 25 .expect( в
#[cfg(test)]); числа из конфига (порты из ComfyUrl/OllamaUrl/StudioPort); KILL_ON_JOB_CLOSE всегда.
Паритет Procs.cs сверен (:15–37/:40–51/:53–71/:74–104/:106–109). Дисциплина сирот (manager.rs:220/
340, pidfile.rs:148, watchdog.rs:131/180). NIT-1: sys.rs:207 run_tool taskkill — хардкод 30 с
таймаута (внутренний safety-backstop быстрого вызова; KillTreeWaitSec покрывает только ожидание
выхода процесса) — follow-up: ключ конфига или пометка внутренней константы.

### НАХОДКА (cross-crate, подтверждена ревьюером, НЕ блокирует)
studio_core::Settings::load (settings.rs:343) десериализует в типизированный Settings и
перезаписывает файл при расхождении (:383–388), отбрасывая неизвестные ключи → Proc*-ключи
владельца (WatchdogStallSec и т.п.) стираются с диска при первом load. В памяти конфиг верен
(ProcConfig читает ключи ДО перезаписи, config.rs:152–153); запинено тестом
finding_settings_rewrite_drops_proc_keys_from_disk (config.rs:408). Уточнение ревьюера: C#
Settings.cs Load() делает то же (System.Text.Json не сохраняет неизвестные члены) → поведение
Rust = ТОЧНЫЙ ПАРИТЕТ C#, не регресс. Фикс-направление (studio-core сохраняет неизвестные поля)
= ОСОЗНАННОЕ РАСХОЖДЕНИЕ от C#-паритета — follow-up задача (решение тимлида после сверки
C#-паритета); proc-коммит не блокирует (в памяти конфиг всегда верен; проблема — только потеря
ключей владельцем с диска при последующих загрузках; Rust-приложение ещё не в проде).

### UNKNOWN / ASSUMPTIONS
UNKNOWN: реальный ComfyUI/Ollama/Blender в инвентаризации не проверялся (запуск движков запрещён)
— пути классификации/детекта верифицированы синтетикой + реальными WMI/PS-вызовами + тестовым
слушателем порта; Get-NetTCPConnection на живом C#-приложении (порт 8190) не проверялся.
Workspace-wide build/test ревьюер не запускал (параллельный автор studio-api) — scoped
-p studio-proc достаточен для вердикта по крейту. Наблюдение вне объёма: на машине владельца
занято ~15,4 ГБ VRAM (выше порога мьютекса 14,4) — домен media/health, не proc.
ASSUMPTIONS: Proc*-ключи — верхний уровень settings.json, PascalCase (образец 3.4); дефолты в
коде (stall 120 с parity-map:145, max_runtime 0=выкл, kill-wait 3 с, nvidia-timeout 3 с
Procs.cs:87, kill-tree-wait 5 с Procs.cs:108, лимиты Job 0=выкл, powershell.exe переопределяется
PowershellExe); описания ролей «Python»/«Node-Remotion» — формулировки от конфига не зависящие
(литералы D:\AI/d:\ai в C#; AGENTS.md:30; отклонение задокументировано classify.rs:90–93/156–160);
регистронезависимость путей to_lowercase ≡ OrdinalIgnoreCase (ASCII); CreateProcessW
lpApplicationName=NULL (PATH-поиск по первому токену cmdline, как std::Command) — именованный
lpApplicationName без пути ищется ТОЛЬКО в текущем каталоге (os error 2) — баг найден тестами
автора, принято. Health/VRAM-мониторинг (parity-map:103/:145) — вне крейта (тимлид разделит
proc/media в фазе 6); точки интеграции: nvidia::gpu_summary, ports::detect_ports, пороги health_*
в Settings. Закоммичено.

## 21. Задача 6.0b — studio-api::read: in-process read-фасад (slice фазы 7.1) (2026-12-08)

Задача: минимальный in-process read-фасад крейта studio-api — slice фазы 7.1, пререквизит
фазы 6 (граница ui → core+theme+api: UI получает данные вкладок «Очередь»/«Создать»/«Настройки»
только через api; прямая зависимость ui → studio-queue запрещена — root AGENTS.md). Автор —
сабагент c12002fd (~34 мин: 00:59–01:33 МСК); изолированный ревьюер 3b13d5ef (~17 мин:
01:37–01:54). Крейт studio-api был пуст (lib.rs-заглушка фазы 0).

### Что построено (якоря файл:строка)
Модуль `crates/studio-api/src/read.rs` (1471 строка) + lib.rs (мод-док + реэкспорты) +
Cargo.toml (deps) + AGENTS.md крейта (секция «Модуль read»).
- ApiError (read.rs:49) — thiserror: Build(#[from] BuildError) + Queue(#[from] QueueError);
  anyhow не использовался (либ-код).
- QueueStatus (read.rs:79, untagged Known/Other) — известные статусы lowercase-паритет queue.json;
  неизвестная строка (ручная правка файла) — pass-through Other, не молчащий дефолт.
- QueueRow (read.rs:116: id/position/status/group/mode/topic/recipe_key/recipe_title/eta/vram/
  auto/added/started/finished/error/files/steps/work_dir/payload) — ридауты QueueReadout
  <design_system>:211 (позиция/ETA/VRAM). QueueSnapshot (read.rs:171: running/rows/counts),
  StatusCounts (read.rs:159, 6 статусов + other — суммы сходятся с rows.len()).
- RecipeInfo (read.rs:208) + ComponentInfo (read.rs:194, license_ok — производная
  studio-core::license_ok, не дубль) + LevelInfo (read.rs:182).
- SettingsView (read.rs:240), ProjectView (read.rs:259), ProjectsView (read.rs:274,
  паритет C# State Projects.cs:61–66).
- ReadFacade (read.rs:286) + impl (read.rs:294): open(settings, Arc<JobQueue>) (read.rs:302 —
  recipes.json BOM/json5, ошибка чтения → broken-запись degraded; projects.json нет/битый → Seed
  in-memory, на диск НЕ пишем); queue_snapshot (read.rs:352), recipes (read.rs:434),
  settings_view (read.rs:483), projects (read.rs:501), settings/broken_recipes (read.rs:336/343),
  restore(payload) (read.rs:534 — builder для queue.load владельца, Queue.cs:73/89 BuildJob),
  enqueue(payload: &Map) (read.rs:562 — BuildJob единая точка входа parity-map:62).
- enqueue — дословный порт C# Enqueue (Program.cs:186–197, сверено по живому исходнику
  D:\AI\app\src\Program.cs, read-only): «start» удаляется из payload (:190), projectId
  закрепляется (:193), тема нормализована, batch = recipe.Batch || payload["enqueue"] (:191),
  auto = !batch (:192, startNow — операция владельца, у фасада НЕТ), group = payload.trim() ||
  DefaultGroup (:194), mode = payload || s.RewriteMode (:195, из конфига).
- БЕН: у фасада НЕТ методов start/pause/resume/stop (правило 4 CLAUDE.md) — проверено
  ревьюером структурно (полный список pub fn: open/settings/broken_recipes/queue_snapshot/
  recipes/settings_view/projects/restore/enqueue).
- Glue BuildJob (образец make.rs 3.7): DiskFacts/DiskTexts, existing_files,
  build_request_from_payload, default_group, now_iso/civil_from_days (зеркало приватного
  now_iso studio-queue, тот же UTC-формат; дубль задокументирован read.rs:831–834, унификация
  фаза 7 — NIT-2).

### serde: только Serialize, без Deserialize
Обоснование (модуль-док read.rs:6–10): (1) UI потребляет Rust-типы directly in-process,
парсинга нет; (2) queue.json имеет ручной сериализатор studio-queue (item.rs, NIT-8 — derive
молча потерял бы поле); (3) вход enqueue — serde_json::Map (паритет C# JsonObject), фаза 7 HTTP
десериализует тело запроса в Map сама. Тест сериализации снимка — есть
(snapshot_serializes_for_phase7_http).

### Тесты и гейты
16 тестов (15 автора + 1 регресс-тест тимлида projects_bom_stripped_reads_registry). Настоящие:
real temp AiRoot (уникальные каталоги, read.rs:920–926), реальный Settings::load (порт 9911/
count 3/режим web — числа из конфига), реальный JobQueue (default_with_file + load/add/
mark_running/snapshot), реальный queue.json на диске, recipes.json с BOM+// комментариями,
projects.json; моков нет (grep mock/fake/stub = 0). Фикстура очереди 7 элементов
(waiting/paused/done/error-карточка/cancelled/running/unknown-статус); enqueue через BuildJob
включая путь отказа песочницы (TextFileOutside — сообщение сверяется с прямым вызовом build_job,
дословно studio-core, не дублируется; отказ ДО постановки, queue.json чист); restore round-trip
через «перезапуск»; parity auto/mode (Program.cs:191–195); parity-map:57 (auto не сериализуется
после перезапуска); degraded recipes; Seed-реестр; сериализация под фазу 7 HTTP.
Гейты: cargo test -p studio-api 16/16 exit 0; clippy -p studio-api --all-targets -D warnings 0
(pedantic; пойман MSRV-конфликт Option::map_or_default 1.98 vs workspace 1.85 → заменено на
match); fmt 0; CJK 0; LF без BOM.

### Мутации
×3 (автор, все пойманы + точечный откат): position idx+1→idx (0-based) → 4 теста красных;
eta→None (хардкод) → 2 теста красных; auto=!batch→false → enqueue_auto_and_mode_follow_csharp
красный. Ревьюер 3b13d5ef независимо повторил 2 из 3 (в копии %TEMP%, дерево не трогал):
position idx+1→idx (4 теста красных) + auto=!batch→false (1 тест) — обе покрасили как обязаны.
+ ×1 тимлид (регресс-тест BOM): мутация «убрать facade-strip BOM» оставила тест
projects_bom_stripped_reads_registry GREEN — выяснилось: BOM снимает load_registry →
parse_registry (projects.rs:203, урок 3.4), facade-strip избыточен (см. MINOR-1 ниже).

### Ревью (изолированный, 3b13d5ef, ~17 мин)
«ГОТОВО» — BLOCKER 0 / MAJOR 0 / MINOR 1 / NIT 2 / ИНФО 7. Machine-перепроверка: 15/15 (на момент
ревью), clippy 0, fmt 0, CJK 0, BOM/CR 0, скоуп чистый (studio-api + lock). Паритет enqueue с
Program.cs:186–197 построчно. Правило 4 структурно (нет start/pause/resume/stop; прямых
чтений/записей queue.json из либ-кода нет — только #[cfg(test)]).

### MINOR-1 (ревьюер) — ложная тревога, разобрана тимлидом
Ревьюер MINOR-1: «BOM не снимается с projects.json (в отличие от recipes.json read.rs:306–308) —
C# File.ReadAllText (Projects.cs:38–40) BOM снимает; projects.json с BOM молча падает в Seed».
Тимлид при приёмке: (1) добавил регресс-тест projects_bom_stripped_reads_registry (BOM-файл →
реестр с диска active p2, не Seed); (2) провёл мутацию «убрать facade-strip BOM» — тест остался
GREEN; (3) проверка: BOM снимает load_registry → parse_registry (projects.rs:203
`strip_prefix('\u{FEFF}')`, урок 3.4; тест studio-core parse_strips_bom projects.rs:923–925).
Вывод: MINOR-1 — ложная тревога (load_registry BOM снимает сам); facade-level strip избыточен
(не введён); регресс-тест оставлен как end-to-end pin поведения. Итог: 16/16 тестов, код фасада —
без изменений (оригинальный авторский), только + регресс-тест + комментарий.

### NIT (приняты, не блокер)
NIT-1: нестрочные mode/group/enqueue — C# b["mode"]?.ToString() строifies любое значение (число →
«42»), Rust as_str() → None → дефолт; только кривые payload. NIT-2: дубль now_iso/civil_from_days
(read.rs:835–865 ≡ queue.rs:571–600) — приватная функция studio-queue, трогать крейт в 6.0b нельзя;
задокументирован, унификация фаза 7.

### Решения тимлида по открытым вопросам автора (OQ)
OQ1 cancel/hold/bulk для UI → отдельный slice (6.3/7.1) через фасад, семантика паритет C#
(cancel queue.rs:416, set_hold:437, bulk лимит Settings::queue_bulk_limit); правило 4 не нарушается
(это не «start»). OQ2 форма snapshot / position 1-based → подтвердить в 6.3 с ui-qa. OQ3 ETA:
pass-through строки Recipe.eta = interim (паритет); числовой ETA — порт Telemetry (parity-map:117),
фаза 6/8. OQ4 VRAM: строки из recipes.json достаточно для ридаутов фазы 6 (суммарный расчёт +
мьютекс — домен studio-media, VramMutex готов). OQ5 Seed projects.json на диск → поведение старта
приложения (6.1 shell / daemon фаза 7); фасад только читает — верно. OQ6 дубли glue с CLI make.rs
(3.7 interim) → фаза 7: make → api/run через фасад (триггер в decisions 06.12). OQ7 auto=true
одиночной = паритет C# (WebRun startNow=false) — ПРИНЯТО в фасаде; политика UI «всё ждёт ▶» →
вопрос владельца (фаза 6.3); правило 4 на уровне фасада не нарушено (start-методов нет; цикл
исполнения — машина владельца).

### UNKNOWN / ASSUMPTIONS
UNKNOWN: расчёт ETA (числовой — порт Telemetry); VRAM-итог (суммарный — домен media); glue-дубли
с CLI (до перехода CLI на фасад фаза 7 живут в двух местах); workspace-wide build ревьюер не
перезапускал намеренно (параллельный автор studio-proc) — scoped -p studio-api достаточен.
ASSUMPTIONS: семантика auto/mode/group сверена по живому C# Program.cs:186–201 + Queue.cs:146–152
(read-only); parity-map:62 подтверждает путь BuildJob→Add; payload["mode"] нестрочной (null) →
fallback на s.RewriteMode (C# JsonValue null ToString() → "" — микроотличие, зафиксировано в коде);
неизвестный статус queue.json → QueueStatus::Other (pass-through; в C# закрытый набор Queue.cs:36–37
— ветка защитная); MAX_LINK_DEPTH=32 (DiskFacts) — структурная защита от циклов ссылок, не число
студии (образец make.rs:36), в конфиг не выносил. Закоммичено.

## 22. Задача 7.2 — studio-api::http: рукописное HTTP-ядро (фаза 7) (2026-12-08)

### Контекст
Первая задача фазы 7 «API и мосты» (декомпозиция 9008b001; решения D-P7-1…8 — logs/_md/
phase7_plan.txt + decisions.md 08.12). HTTP-ядро — инфраструктура для эндпоинтов 7.3 + мостов
MCP/ACP 7.5/7.6 (они зовут живой демон по 127.0.0.1). Фаза 7 не зависит от gpui/фазы 6 (UI
потребляет in-process ReadFacade 6.0b, не HTTP).

### Что построено (якоря файл:строка)
Модуль `studio-api::http` (6 файлов, ~2095 строк + 2 теста добивки MINOR-1/2): `HttpServer`
(server.rs:57 bind 127.0.0.1 из Settings.daemon_port, :93 serve персистентный accept-цикл, :131
PortInUse порт-лок, :150 handle_connection keep-alive), `Request` (request.rs:237 parse_request
рукописный + :440 ограниченный read_line, :31 Limits из Settings, :183 json_object → Map),
`Router` (router.rs:33 builder, :98 dispatch, :129 check_origin, :153 run_handler recv_timeout),
`Response` (response.rs:15 json + Cache-Control no-store), `HttpError` (error.rs:16, 13 вариантов
thiserror, :93 статус-маппинг). Рукописный HTTP/1.1 (D-P7-1, без hyper) — нулевые НОВЫЕ
зависимости, корневой Cargo.toml/Cargo.lock не тронуты.

### Ключевые решения
D-P7-1 рукописный HTTP/1.1 (прецедент studio-media decisions:144; размер exe; демон local-only);
std threads (прецедент studio-cli daemon; нативные socket-таймауты); D-P7-2 Origin строже C# (нет
Origin → 403 на всех не-GET; decisions:72–74); D-P7-4 демон персистентный (решение фазы 0); D-P7-8
config-ключи через структуру Settings (+5 полей; known-bugs:44–49). Фолбэк на hyper НЕ потребовался
(автор: все DoD-кейсы зелёные; 2 бага найдены+покрыты: потеря хвоста chunk-а в read_line; Windows
ErrorKind::TimedOut vs WouldBlock).

### Тесты и гейты (машинные; контрольный verify.ps1 тимлида exit 0)
cargo test -p studio-api 58/58 (42 http: Origin-матрица/405/404/таймауты из конфига/8 параллельных
клиентов/парсинг-кейсы/loopback/порт-лок/keep-alive/пайплайн/bound-before-EOF; 16 read 6.0b);
cargo test --workspace exit 0; clippy --all-targets -D warnings 0; fmt 0; build --release 0;
CJK/BOM/CR 0; verify.ps1 GREEN (fmt/clippy/build/ui-headless/selftest/orphans/hex-gate/
hygiene-gate PASS, size-gate SKIP ×2). Тесты настоящие (ephemeral-порт, реальные TcpStream-клиенты,
temp settings.json), моков нет.

### Мутации
Автор ×3 (Origin-гейт → 4 красных; 405-whitelist → 2; лимит тела → 2) + ревьюер ×5 независимо (bind
0.0.0.0 → 12; таймаут-хардкод → 2; TimedOut-фикс → 2; пустое тело → 3; read_line bound OFF → blind
spot MINOR-1) + добивка MINOR-1/2 ×2 (M6 bound OFF → новый тест краснел 57/1; M7 потеря хвоста → 36
failed). Все откатаны, 58/58 green, остатков мутаций нет (grep).

### Фазз + безопасность (ревьюер, копия %TEMP%)
120 мусорных клиентов (xorshift) + обрезка POST на всех 58 позициях + 4МБ-строка без \n + пайплайн
(два GET одним сегментом) — демон жив везде, краши 0, коды валидны. Безопасность: smuggling (дубль
CL → 400, любой TE → 501 до чтения тела, absolute-form/control-символы → 400), переполнение (413 до
чтения тела, 431 заголовки по байтам и числу строк, bounded read_line), loopback-only (не 0.0.0.0),
handler-паника → 500 без падения демона, slow-loris закрыт (two-layer таймауты) — чисто.

### Ревью (изолированный, c4f7f466, ~25 мин): «ГОТОВО» (код)
BLOCKER 0; MAJOR-1 (доки — этот коммит); MINOR-1 (bound read_line не закреплён) + MINOR-2
(пайплайн-регресс бага №1 не закреплён) — закрыты добивкой автора 549ac5d9
(oversized_line_without_newline_hits_bound_before_eof request.rs:613;
pipelined_two_requests_one_segment_no_tail_loss server.rs:677); MINOR-3 (дубль Host, RFC 9110
§3.2) + NIT-1 (Content-Length ведущие нули, RFC 9110 §8.6) — ОТЛОЖЕНЫ (follow-up; низкий риск:
loopback + Origin-allowlist). Паритет с C# выверен по якорям (Origin строже decisions:72–74;
405-до-switch Dashboard.cs:132; error→close Response.Close(); тело→Map Dashboard.cs:422–427;
Content-Type/Cache-Control Dashboard.cs:429/433–434). Home-rules: 0 unwrap/expect/panic в либах,
thiserror, числа из конфига, cargo tree api→core+queue без новых deps.

### UNKNOWN / ASSUMPTIONS (7.2)
UNKNOWN: G4 (что отдавать на `/` — START.bat:18 браузер; веб-UI в Rust нет → сейчас 404); G8 (воркер
очереди RunItem/EngineSink — не блок 7.2, без него нет e2e «генерация произошла»); cargo test
--workspace / build --release ревьюер не повторял (по указанию — verify.ps1 тимлида GREEN).
ASSUMPTIONS: дефолты лимитов (5с/30с/1MiB/16KiB/100 — числа Rust-стороны, в C# HttpListener таких
нет — усиление, обоснованы в settings.rs); Origin-гейт шире POST (все не-GET); 405 для неизвестного
/api/* GET (паритет C# whitelist-до-switch Dashboard.cs:132); error-тело {"error"} на 403/405
(безопасный суперсет пустого тела C# — оценка ревьюера ИНФО-1); query-строка в Request::query()
сырая (параметры ?path=/?w=1 — хендлеры 7.3). Закоммичено.

## 23. Итог фазы 7 — API и мосты (7.1–7.10), сводка для приёмки (2026-12-08)

Сессия: Codebuff-агент, `D:\AI\studio-rs`. Задачи 7.1–7.10 приняты по одной; этот раздел
собирает фазу целиком: что сдано, чем доказан DoD C.7 «7 API», что отложено.

### 23.1 Сданное (факт — WORKLOG, доки — CHANGELOG/decisions)

| # | Что сдано | Коммит | Факт, ИИ-ч | Гейт |
|---|---|---|---|---|
| 7.1 | `studio-api::read` — read-фасад для UI и мостов; постановка только через `BuildJob`; НЕТ start/pause/resume/stop | `bef1790` | ≈0.9 | `cargo test -p studio-api` 16/16 |
| 7.2 | `studio-api::http` — рукописный HTTP/1.1, `127.0.0.1:<DaemonPort>`, порт-лок, Origin-гейт, лимиты/таймауты из `Settings` | `51791bf`, `549ac5d9` | ≈2.2 | 58 тестов studio-api (42 http), фазз 120 клиентов |
| 7.3 | `studio-api::endpoints` — 10 GET + 4 POST, `/api/file` и `/api/thumb` только из песочницы | `ea17aef` | ≈0.4 | 71/71, routes-gate PASS 14 |
| 7.4 | Демон на полном API; `make` → `POST /api/run`; follow `--wait`; PID-лок | `a0ecccd` | ≈1.6 | studio-cli 16/16, живой smoke |
| 7.5 | `studio-api::mcp` + `aistudio-rs mcp` — `generate`/`queue_status`/`cancel` | `80df350` | ≈1.4 | 78/78, живой smoke |
| 7.6 | `studio-api::acp` + `aistudio-rs acp` — ACP v1 (`session/prompt` → `end_turn`) | `12b5ed8` | ≈1.5 | 87/87, живой smoke |
| 7.7 | `harness/e2e-phase7.ps1` + гейт в `verify.ps1` | `8c88090` | ≈1.1 | PASS 18 |
| 7.8 | MCP-tools харнеса: `repo_snapshot`, `verify` (whitelist 13 гейтов) | `66409fe` | ≈1.4 | 92/92, живой smoke |
| 7.9 | `studio-api::guard` — watchdog, политика `ask`/`never`/`deny`, аудит и инциденты | `ff3f0bb`, `033296d` | ≈1.6 | 106/106, мутации ×2 |
| 7.10 | Скилл `studio-access` + «Мосты клиентов» в ARCHITECTURE, индекс README | `b71b2e3`, `e8d2103` | ≈0.7 | skills-gate 9 скиллов |

Итог: 10 задач, факт ≈12.8 ИИ-часа; `verify.ps1` GREEN, пропущено 0; `e2e-phase7` PASS 18.

### 23.2 DoD C.7 «7 API» — что входит и чем доказано

Формулировка мастер-промта:613: «e2e HTTP/MCP/ACP зелёные; Origin-проверка; песочница на
уровне MCP». Проверка — `harness/e2e-phase7.ps1` в одном прогоне на живом демоне (свой
временный `AiRoot`, свой порт, своя копия exe; очередь и порт 8191 владельца не трогаются):

| Пункт DoD | Наблюдённое доказательство |
|---|---|
| e2e HTTP | `HTTP GET /api/health → 200`, `GET /api/queue → 200`, `POST /api/run` с Origin → `200 + id` |
| e2e MCP | `initialize → serverInfo ai-studio`, `tools/list → 5 инструментов`, `generate` → `задача с id` |
| e2e ACP | `initialize → protocolVersion 1`, `session/new → sessionId`, `session/prompt → end_turn` |
| Origin-проверка | `POST /api/run` без Origin → `403` (D-P7-2: строже C#) |
| Песочница на уровне MCP | `generate` с `text_file` вне песочницы → `isError`; та же проверка в `BuildJob` для трёх входов |
| Сверх текста DoD | одна очередь на три входа: ровно 3 задачи, все `waiting` (правило 4); демон жив после HTTP+MCP+ACP; после стопа 0 сирот |

### 23.3 Полный список отложенного (сводно; подробно — TODO.md, записи 7.2–7.10)

1. **Волна 2 / паритет MCP**: 10 остальных инструментов (`pc_health`, `whats_running`,
   `free_pc`, `review_*`, `voices_*`, `dict_add`, `recent_files`); `queue_status` без процента,
   этапа и остатка (`leftSec`/`startsInSec`); канал вопросов для MCP/HTTP — `ask` там работает
   как `never`.
2. **Живое железо владельца (SKIP, SKIP ≠ PASS)**: e2e с движками ComfyUI/TTS/Blender; живой
   ACP-хост Orca v1/Zed; смоук реального подключения внешнего клиента (7.10); VRAM-замеры.
3. **Воркер очереди (G8)**: нет e2e «генерация произошла», нет STAGE/PROGRESS в `--wait`.
4. **ACP**: длинный ход (вариант 2), `session/load`, ACP v2, `session/cancel` во время ожидания
   разрешения не прерывает его.
5. **Охрана**: инцидент только файлом `logs/incidents.jsonl` (тост — фаза 6); `allow_always`
   в памяти сессии; окно watchdog обнуляется с перезапуском; журналы best-effort.
6. **HTTP/CLI**: Ctrl+C → exit 130; `ps` → `/api/services`; запись `projects.json` при старте;
   лог автозапуска демона в null; follow-up 7.2 — дубль `Host` и ведущие нули `Content-Length`;
   GET `/` → 404 (G4).
7. **Харнес**: полный `verify` через MCP в e2e — нельзя (рекурсия).
8. **Cutover**: порт 8190 → 8191 и переключение `D:\AI\.mcp.json` на `aistudio-rs.exe`.

### 23.4 Бюджет

Оценки 7.2–7.7: 141.5/240.5 ИИ-ч; с 7.1 — 158.5/273.5; с волной 2 — 198/337.5. Бюджет фазы
(мастер-промт:76) — 120–240; D-P7-6/D-P7-7 выносят волну 2 (7.8–7.10, 39.5/64) за пределы
фазы 7, ядро 7.1–7.7 принято по бюджету. Факт ниже нижней границы: ≈12.8 ИИ-ч.

### 23.5 UNKNOWN / ASSUMPTIONS

- UNKNOWN: работа автора 7.3 не наблюдалась (код владельца) — зачтена только приёмка ≈0.4.
- UNKNOWN: живое подключение внешнего клиента и живой ACP-хост не проверялись — SKIP.
- ASSUMPTIONS: число тестов `studio-api` — 106 на момент 7.10; `verify.ps1` прогон фазы —
  GREEN, пропущено 0.

## 24. Фаза 6 — 6.0 GPUI-шов и оболочка (2026-12-08)

Первая задача фазы 6 (UI на `studio-theme`). План на фазу 6 декомпозирован в
`IMPLEMENTATION_PLAN.md` (6.0–6.5) — до этого раздела не было.

### 24.1 Что построено

- `[workspace.dependencies] gpui-kit = "=0.11.0"` — единственная новая внешняя зависимость
  (вместе с её транзитивными crates). `studio-ui` подключён к `gpui-kit` + `studio-theme` +
  `studio-core` + `studio-api`; в `crates/studio-ui/AGENTS.md` границы не менялись.
- `crates/studio-ui/src/lib.rs` — оболочка:
  - `Tab`: шесть вкладок (Создать / Очередь / Результаты / Сравнить / Настройки / Что работает),
    `ALL`, `id()`, `label()`, `hint()`, `next()`/`prev()` — замкнутый порядок = Tab-порядок.
  - `Shell`: проект в шапке, выбранная вкладка, тема, `palette()`; `select`, `toggle_theme`,
    `status_text` — состояние и строка статуса для тестов.
  - Рендер: `header` (проект + переключатель темы), `tab_row` (6 кнопок), `content` (пустое
    состояние вкладки), `status_line` (AccessKit-роль `Status`). Все цвета — `gpui_color` из
    `Palette`, отступы — `SPACING_STEPS_PX`, кегли — `TYPE_SCALE_PX`.
- `crates/studio-ui/tests/ui.rs` — headless-тест: рендер кадра, клик по «Очередь», клик по теме,
  негатив (после смены темы вкладка та же), клик по «Настройки» на светлой теме.

### 24.2 Находки на ходу

1. `gpui-kit` 0.13/0.12 не собираются на stable 1.98: `gpui-pre-macros` 0.3.15+ зовёт
   `str::trim_prefix` — ещё unstable (rust-lang #142312) → E0658. Сборка 0.11.0 пинит
   `gpui-pre =0.3.14` и прошла. Решение — D-P6-1 (план/decisions).
2. `window.find(id)` в headless-тесте требует `.test_support()` на элементе; без него —
   «Registered paths: none». Фича `test-support` включена в ОБЫЧНУЮ зависимость
   `studio-ui` (D-P6-2), иначе вид для теста пришлось бы дублировать.
3. Первый полный `verify.ps1` — RED (fmt + clippy `too_many_lines` в `render`): `render`
   разбит на четыре метода. Второй прогон — GREEN.

### 24.3 Гейты (наблюдённые)

- `cargo test -p studio-ui`: 4 юнит + 1 headless, все ok.
- `cargo clippy -p studio-ui --all-targets -- -D warnings` — 0; `cargo fmt --all --check` — 0.
- `verify.ps1`: `GREEN (пропущено 0 — не пройдено)`, exit 0; PASS fmt, clippy, build, test,
  ui-headless, selftest, orphans, hex-gate, size-gate ×2, skills-gate, hygiene-gate, routes-gate,
  e2e-phase7 (18). `ui-headless` теперь проверяет живой UI, а не пустой крейт.

### 24.4 UNKNOWN / ASSUMPTIONS

- UNKNOWN: как оболочка выглядит в живом окне — окно-бинарника и `aistudio-rs ui` пока нет;
  визуальную проверку (375/768/1280 × dark/light, контраст, ui-qa) закрывает 6.5.
- ASSUMPTIONS: шесть вкладок названы по паритету C#-дашборда (Создать/Очередь/Результаты/
  Сравнить/Настройки/Что работает) — сверить с владельцем при 6.1–6.4.
- ASSUMPTIONS: `test-support` в обычной зависимости не влияет на поведение UI (D-P6-2);
  пересмотреть при появлении release-бинарника.
