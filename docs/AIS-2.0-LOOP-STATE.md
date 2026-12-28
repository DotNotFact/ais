# AIS 2.0 — автономный цикл: состояние (Loop State)

> State-файл длинного автономного цикла (Goal, Pending asks, In progress, Next, Done,
> Decisions, Constraints, Exact identifiers, Unverified). После каждого раунда обновляется;
> при сжатии контекста продолжение — с этого файла.
> Дата старта: 2026-12-25. Репозиторий: AIS, ветка `master`, HEAD `fcf5ed1`.

## Goal

Довести исполнимые без владельца тикеты фазы 0 бэклога AIS 2.0
(`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`) до состояния «машина сказала зелёное»:
скелетные крейты (0.7–0.8), роли агентов (0.9), 4 новых гейта verify.ps1 (0.10–0.13),
синхронизация `VERIFY_GATES`, документация гейтов, самодостаточный канон скиллов
(0.14), исправление красного baseline — с повторными прогонами гейтов и независимым ревью.
AIS не должен зависеть от внешних папок, путей и сервисов.

## Пределы и стоп-правила (объявлены до старта)

- **Раунды:** не более 12 в этой сессии (один раунд = одна проверяемая правка + прогон гейта).
- **Стоп:** выполнены все исполнимые без владельца тикеты фазы 0 И гейты прогнаны
  (красные — только из-за отсутствующего окружения, с доказательством), либо 2 красных
  прогона подряд на одном гейте (эскалация по `docs/deferred.md`), либо остались только
  решения владельца.
- **Контекст:** состояние — в этом файле; инструменты — `harness/verify.ps1`, `cargo *`, `pwsh`.
- **Нельзя без владельца:** менять действующие `README.md`, `IMPLEMENTATION_PLAN.md`,
  `docs/UIX.md`; менять дефолты настроек; принимать решения 0.4–0.6.
- **Можно:** новые файлы в `crates/studio-*`, `docs/`, `.claude/agents/`, `harness/README.md`;
  правки `harness/verify.ps1`, `crates/studio-api/src/mcp.rs`, `crates/studio-api/src/read.rs`
  (синхронизация гейтов и документация); канон скиллов `.agents/skills` (внутри репозитория).

## Pending asks (решения владельца, не выполняются агентом)

1. **0.1** — текст мастер-промпта v3: в репозитории отсутствует
   (`docs/prompts/` — только `RUST-STUDIO-ПРОМПТ.md`, `RUST-STUDIO-BOOTSTRAP.md`).
2. **0.2** — замена действующих `README.md` и `docs/UIX.md` на версии 2.0 (черновики готовы:
   `docs/AIS-2.0-README-2.0.md`, `docs/UIX-2.0.md`).
3. **0.4–0.6** — решения владельца: Windows 11 only; брейкпоинты; типографика (Fira Code —
   канон); reduced-motion источник; ключи settings (PascalCase/snake_case); порт 8191 → 0;
   лицензия MIT OR Apache-2.0.
4. **0.15** — замена активного `IMPLEMENTATION_PLAN.md` черновиком 2.0 (сейчас блокирует
   `routes-gate`, который читает маркеры `routes-gate:begin/end` в старом плане).

## In progress

- 26.12.2026. По новому запросу начата фаза 1. Статические отчёты 1.1, 1.3–1.5 и 1.10 воспроизводятся через python tools/audit_v2.py --check. Требуется независимая сверка. Ниже сохранён итог фазы 0.

- Цикл остановлен (стоп-правило выполнено; Раунды 12–13): все исполнимые без владельца
  тикеты фазы 0 сделаны, финальная верификация прогнана, третье независимое ревью R11 —
  1 находка исправлена и верифицирована машиной. Остались только решения владельца
  (Pending asks), средовой `selftest` и транзиентный `e2e-phase7` (повтор PASS).

## Next

- Фаза 1. Проверить классификацию долга в audit-v2.md, соответствие реальных рецептов capability-map.md, типы получателей в readfacade-audit.md. Сверить кандидатов из i18n-inventory.md и vendor-paths.md. Перейти к 1.7 и 1.9. Поэлементный аудит 1.2 зависит от решения по пяти вкладкам.
- Решения владельца из Pending asks.

## Done

### Раунд 1 (2026-12-25): базовая линия, окружение скиллов, красный тест
- **Факт:** `cargo check --workspace` → exit 0 (23.59 s).
- **Факт:** `cargo test --workspace` → **FAIL** на baseline:
  `crates/studio-ui/tests/ui.rs:836` `ad_screen_uses_real_queue_and_waits_for_owner`
  (`left: 0, right: 1`; 90 passed; 1 failed), тест добавлен незакоммиченным диффом.
- **Причина (доказано):** на 375×1000 рабочая область заканчивается на y≈916 (шапка 48 +
  тело 868), нижняя навигация 916–972, статус 972–1000; `create-submit` bounds
  `y=902..950`, центр `y=926` попадает в нижнюю навигацию — клик переключал вкладку на
  `Wishlist` (5-я из 9 кнопок). Рабочая область скроллится (`overflow_y_scroll`,
  `crates/studio-ui/src/lib.rs:1952`).
- **Фикс:** в тесте перед кликом `create-submit` при `width == 375` прокрутка `work` на
  −600 px (`window.scroll("work", ScrollDelta::Pixels(point(px(0.), px(-600.))), cx)`),
  без ослабления проверок.
- **Скиллы:** 16 junction в `.agents/skills` вели на отсутствующий внешний каталог;
  `skills-gate` FAIL, `kb-gate` FAIL. `.claude/skills/*` (27) вели на несуществующий путь.
  Итог (после раунда 11): канон скиллов — `.agents/skills` внутри репозитория (27 скиллов),
  `.claude/skills/*` — 27 junction-адаптеров на них.
- **Гейты:** `verify.ps1 -Only skills-gate,hygiene-gate,paths-gate,status-gate,kb-gate -AiRoot <AiRoot>`
  → GREEN, exit 0 (`PASS skills-gate (27 скиллов)`, `PASS hygiene-gate (7 .md)`,
  `PASS paths-gate`, `PASS status-gate`, `PASS kb-gate (индекс 35 ссылок, eval-наборов 28,
  снапшот 4 дн, гейты синхронны)`).

### Раунд 2 (2026-12-25): тикеты 0.7–0.8 — скелетные крейты
- Созданы `crates/studio-store`, `crates/studio-market`, `crates/studio-brief`,
  `crates/studio-calc`, `crates/studio-installer`, `crates/studio-crypto`
  (`Cargo.toml`, `src/lib.rs`, `AGENTS.md`); workspace members 8 → 14.
- `docs/ARCHITECTURE.md` дополнен разделом «Крейты AIS 2.0 (скелеты, фаза 0.7–0.8)»;
  `Cargo.lock` дополнен 6 пакетами.
- **Проверки:** `cargo check --workspace` → exit 0; `cargo fmt --check` → exit 0;
  `cargo clippy --all-targets -- -D warnings` → exit 0; `cargo tree --workspace` — новые
  крейты без зависимостей, циклов нет.

### Раунд 3 (2026-12-25): тикет 0.9 — роли агентов
- Созданы `.claude/agents/plugin-maintainer.md`, `.claude/agents/market-curator.md`,
  `.claude/agents/calc-modeler.md` в формате существующих 11 ролей; ссылки на локальные
  скиллы AIS `.agents/skills/{code-review-excellence,security-audit,rust-testing,rust-best-practices,test-authoring}`.

### Раунд 4 (2026-12-25): тикеты 0.10–0.13 — 4 гейта
- `harness/verify.ps1`: добавлены `manifest-gate`, `vendor-gate`, `crypto-gate`,
  `calc-test-gate`; `$knownGates` 16 → 20 (`verify.ps1:33–35`).
- `crates/studio-api/src/mcp.rs:83`: `VERIFY_GATES: [&str; 16]` → `[&str; 20]` (+4 имени).
- `crates/studio-api/src/read.rs`: `harness_gates_policy_md()` перечисляет 20 гейтов; тест
  `harness_manifest_agents_md_carries_gates_policy` проверяет +4 имени.
- `crates/studio-api/AGENTS.md`: «16 имён» → «20 имён».
- `harness/README.md`: создан — описание 20 гейтов, `-Only`, `-AiRoot`, коды выхода.
- **Проверки:** `verify.ps1 -Only fmt,manifest-gate,vendor-gate,crypto-gate,calc-test-gate,kb-gate -AiRoot <AiRoot>`
  → GREEN, exit 0; `cargo test -p studio-api --lib` → 220 passed, 0 failed, exit 0.

### Раунд 5 (2026-12-25): диверсии новых гейтов + тесты
- **Диверсия `manifest-gate`:** временный `plugins\__probe\manifest.json` `{"manifest_version":2}`
  → `FAIL manifest-gate (3)` (нет обязательных полей), exit 1; удалён.
- **Диверсия `vendor-gate`:** временный `crates\studio-crypto\src\_vendor_probe.rs` с
  `const PROBE: &str = r"D:\AI\probe";` → `FAIL vendor-gate (281 ... > baseline 280)`,
  exit 1; удалён. Проба в нижнем регистре `d:\ai\probe` → тоже FAIL.
- **Диверсия `crypto-gate`:** временные `data/probe.txt` + `integrity.json` с нулевым
  sha256 → `FAIL crypto-gate (1)`, exit 1; удалены.
- **Диверсия `calc-test-gate`:** временный `crates\studio-calc\tests\_probe.rs` с падающим
  тестом → `FAIL calc-test-gate (exit 101)`, exit 1; удалён.
- **Факт:** `cargo test --workspace` → exit 0 (46.2 s), включая ранее красный
  `ad_screen_uses_real_queue_and_waits_for_owner`.

### Раунд 6 (2026-12-25): полный verify + первое независимое ревью
- **Факт:** `pwsh -NoProfile -File harness/verify.ps1 -AiRoot D:\AI` → exit 1 (228.6 s):
  19 из 20 гейтов PASS, единственный FAIL — `selftest (exit 1)` по окружению:
  отсутствует `D:\AI\tts-venv\Scripts\python.exe` (`Test-Path` → False) и TTS-модели
  (`...models--Qwen--Qwen3-TTS-12Hz-1.7B-VoiceDesign`,
  `...models--Systran--faster-whisper-large-v3`, `...models--ResembleAI--chatterbox`).
- **НЕ проверено:** зелёный `selftest` без установленного TTS-окружения невозможен;
  это не связано с правками фазы 0 (новые крейты пустые, `selftest` их не трогает).

### Раунд 7 (2026-12-25): первое независимое ревью → исправления
- **Ревьюер** (свежий контекст, read-only): вердикт **«нужны правки (10)»**.
- **Исправлено:**
  1. `crypto-gate`: ложный GREEN при `{}`, `files` строкой, записи без `path`
     (исключение обрывало try-блок без `catch`). Добавлен общий `catch` перед `finally`
     в `verify.ps1` (необработанное исключение = `FAIL verify ...` + код 1).
  2. `crypto-gate`: файлы в `data/` без `integrity.json` и лишние файлы — теперь FAIL.
  3. `manifest-gate`: строгая проверка типа `manifest_version` (число 2), точный регистр
     имён полей, различие «каталог plugins/ отсутствует» vs «0 манифестов», сообщения
     «provides пуст», «provides.capabilities отсутствует/пуст», try/catch вокруг гейта.
  4. `harness/README.md`: baseline 274 → 280; описаны детали гейтов.
  5. `docs/ai-architecture/harness-internals.md`: добавлены 4 строки новых гейтов.
  6. `docs/ARCHITECTURE.md`: путь `D:\AI\output\...` → `<AiRoot>/output/...`; список CLI-команд.
  7. Обновлены номера строк (`$knownGates` :33–35, тест `mcp.rs:2091`, сверка `verify.ps1:256–263`).
  8. План 0.11: формулировка сужена до абсолютных путей (хардкод-порты и имена — 3.5).
  9. Статусы: зависимости 0.7/0.8 от 0.4 сняты; 0.9 — по итогу раунда 11 `[x]`.
  10. `CHANGELOG.md` `[Unreleased]`: записи о 0.7–0.14 и фиксе теста.

### Раунд 8 (2026-12-25): 0.14 — канон скиллов внутри AIS
- Канон скиллов восстановлен в репозитории: `.agents/skills` — 27 скиллов (26 из git +
  `rust-testing` скопирован как обычные файлы; `.gitignore` больше не исключает его),
  `.claude/skills` — 27 junction-адаптеров на `.agents/skills/<name>`.
- `AGENTS.md`, `CLAUDE.md`, `docs/README.md`, `docs/ai-architecture/harness-internals.md`,
  роли `.claude/agents/*.md`, `CHANGELOG.md`, `docs/decisions.md` — убраны ссылки на внешние
  папки и пути; внешние папки и сервисы не используются.
- **Проверка:** `verify.ps1 -Only skills-gate -AiRoot D:\AI` →
  `PASS skills-gate (27 скиллов видны через .claude\skills)`, exit 0.

### Раунд 9 (2026-12-25): 0.3 (частично), 1.6, 1.8, 1.2 (экранный уровень)
- `pwsh -NoProfile -File harness\hydrate.ps1` → `snapshot -> harness\repo_snapshot.md (422 строк)`,
  exit 0 (файл gitignored, `.gitignore:24`).
- `docs/dep-graph.md` (1.6): 14 крейтов, таблица границ, внешние зависимости, проверка циклов:
  `cycles: []`, `violations: []`.
- `docs/test-audit.md` (1.8): `cargo test --workspace -- --list` → exit 0, **893 теста**
  (203 интеграционных); 4 `#[ignore]` в `crates/studio-api/src/worker.rs:739,745,751,789`;
  6 скелетных крейтов без тестов; пробелы приоритизированы.
- `docs/ui-parity-v1-v2.md` (1.2, `[~]`): 9 вкладок `Tab` → UIX-2.0 (4 переработаны,
  5 не описаны: `Compare`, `Wishlist`, `Health`, `Spend`, `Docs`), 7 новых экранов v2.
- Найдено и исправлено в плане: тикет 1.2 указывал файл `docs/parity-map.md`, что перезаписало бы
  действующую C#-парити-карту (`docs/parity-map.md`, 36 КБ) → заменено на `docs/ui-parity-v1-v2.md`.

### Раунд 10 (2026-12-25): второе независимое ревью
- **Ревьюер** (свежий контекст, read-only): вердикт **«нужны правки (6)»**:
  1. `crypto-gate`: `integrity.json` = `[]`, `null` или пустой файл → `$cg = $null` → валидация
     пропускалась целиком, `PASS crypto-gate (0 файлов...)`, exit 0 даже при файлах в `data/`.
  2. `crypto-gate`: внутренние `..` в пути (`data/../../../Cargo.toml`, `data/../Cargo.toml`)
     резолвились вне `crates\studio-crypto` и принимались.
  3. `manifest-gate`: `provides: 123`, `provides: "x"`, `provides.capabilities: "x" | {} | null`
     проходили.
  4. `crypto-gate`: регистрозависимое сравнение `-cnotcontains` давало ложный FAIL
     (`data/PROBE.TXT` vs `data/probe.txt` на Windows).
  5. `docs/ARCHITECTURE.md:19,60`: неполный список CLI-команд (нет `motion-plan`, `--no-window`
     в списке команд).
  6. Противоречие статуса 0.14 между планом (`[x]`) и `LOOP-STATE` (Pending asks/Unverified).

### Раунд 11 (2026-12-25): исправления второго ревью + самодостаточность AIS
- `crypto-gate` (`harness/verify.ps1`): пустой/null/не-объектный `integrity.json` → FAIL;
  отсутствие `integrity.json` при непустом `data/` → FAIL; лишний/недостающий файл → FAIL;
  путь обязан быть внутри `crates\studio-crypto\data\` (любой сегмент `..` и абсолютный путь
  запрещены), путь канонизируется (`GetFullPath`/`GetRelativePath`), сравнение путей без учёта
  регистра (Windows).
- `manifest-gate` (`harness/verify.ps1`): `provides` обязан быть объектом, `provides.capabilities`
  — непустым массивом; отдельные сообщения для каждого случая; try/catch вокруг тела гейта.
- `docs/ARCHITECTURE.md`: добавлен `motion-plan`, таблица CLI исправлена (команды — `ais` без
  аргументов / `USAGE`, флаг `--no-window` — демон).
- `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`: 0.14 → `[x]` без зависимости от 0.4/0.9; 0.9 → `[x]`;
  все внешние упоминания/пути удалены.
- Удалены все ссылки на внешние папки/пути из `AGENTS.md`, `CLAUDE.md`, `docs/README.md`,
  `docs/ai-architecture/harness-internals.md`, `docs/decisions.md`, `.claude/agents/*.md`,
  `CHANGELOG.md`, `docs/AIS-2.0-*.md`; код-комментарии с внешним путём переписаны.
  Проверка: поиск по репозиторию (`rg`, включая скрытые файлы, вне `target`/`logs`/`.git`)
  по внешним именам и путям → 0 совпадений.
- **Матрица диверсий (после фикса; временные файлы удалены после каждого прогона, между
  красными — зелёный сброс, в конце `{"streak": 0}`):**
  - `crypto-gate`: `[]` → FAIL exit 1; `null` → FAIL exit 1; пустой файл → FAIL exit 1;
    `{}` → FAIL exit 1; `files` строкой → FAIL exit 1; запись без `path` → FAIL exit 1;
    `../Cargo.toml` → FAIL exit 1; `data/../../../Cargo.toml` (реальный sha Cargo.toml) →
    FAIL exit 1; `data/../Cargo.toml` (реальный sha Cargo.toml крейта) → FAIL exit 1;
    файл в `data/` без `integrity.json` → FAIL exit 1; `data/probe.txt` + `integrity.json = []`
    → FAIL exit 1; лишний файл `extra.txt` → FAIL exit 1; отсутствующий указанный файл → FAIL
    exit 1; неверный sha → FAIL exit 1; валидный `data/probe.txt` → PASS exit 0;
    `data/PROBE.TXT` (регистр) → PASS exit 0; `data/./probe.txt` → PASS exit 0.
  - `manifest-gate`: `provides: 123` → FAIL exit 1; `provides: "x"` → FAIL exit 1;
    `provides.capabilities: "x"` → FAIL exit 1; `capabilities: {}` → FAIL exit 1;
    `capabilities: null` → FAIL exit 1; валидный манифест → PASS exit 0; пустой `plugins/` →
    PASS exit 0; отсутствие `plugins/` → PASS exit 0.
  - `vendor-gate`: проба `D:\AI\probe` → FAIL 281 > 280 exit 1; `d:\ai\probe` → FAIL exit 1;
    чисто → PASS 280 <= 280 exit 0.
  - `calc-test-gate`: падающий тест → FAIL exit 1; проходящий → PASS exit 0.
- **Итог после правок:**
  - `cargo fmt --check` → exit 0;
  - `cargo clippy --all-targets -- -D warnings` → exit 0;
  - `cargo test --workspace` → exit 0;
  - `pwsh -NoProfile -File harness\verify.ps1 -Only fmt,manifest-gate,vendor-gate,crypto-gate,calc-test-gate,kb-gate,skills-gate,status-gate,paths-gate,hygiene-gate -AiRoot D:\AI`
    → GREEN, exit 0;
  - Полный `verify.ps1 -AiRoot D:\AI` — см. Раунд 12 (финальный прогон фазы 0).

### Раунд 12 (2026-12-25): финальная верификация (тикет 0.16) + останов цикла
- **Частичный прогон** `verify.ps1 -Only fmt,manifest-gate,vendor-gate,crypto-gate,calc-test-gate,kb-gate,skills-gate,status-gate,paths-gate,hygiene-gate -AiRoot D:\AI`
  → GREEN, exit 0 (10/10 PASS; kb-gate: снапшот 0 дн, гейты синхронны; status-gate: 0 добавок
  «- [x]» в статусных доках).
- **Полный прогон** `verify.ps1 -AiRoot D:\AI` → RED, exit 1: 18 из 20 гейтов PASS,
  FAIL `selftest` (окружение: нет `D:\AI\tts-venv\Scripts\python.exe` + TTS-моделей) и
  FAIL `e2e-phase7 (1 из 18)`. Гейты `fmt/clippy/build/test` полного прогона PASS (подтверждают
  зелёные `cargo fmt --check` / `clippy -D warnings` / `test --workspace`). `deny-gate` в этом
  прогоне PASS (сеть была доступна; ранее — сетевой таймаут, см. Unverified).
- **e2e-phase7 — транзиентный флаки, не регрессия:** отдельный запуск `harness\e2e-phase7.ps1`
  → PASS (18/18, exit 0); через `verify.ps1 -Only e2e-phase7` → PASS (18/18), GREEN, exit 0.
  Падение в полном прогоне — контейншн тайминга/порта при последовательном запуске 20 гейтов
  (build/test/clippy перед e2e); повтор стабильно зелёный. Корневая причина не изолирована;
  кандидат в `docs/known-bugs.md` при повторе. E2E-инфраструктура в фазе 0 не правилась.
- **Streak:** `logs\red_streak.json` → `{"streak": 0}` после зелёного `-Only e2e-phase7`
  (логика `verify.ps1:486–490`: `$fail>0 → streak++`, иначе 0; считается на прогон, не по гейту).
- **Внешние ссылки:** поиск по репозиторию (скрытые файлы, вне `target`/`logs`/`.git`) по
  внешним именам/путям → 0 совпадений. Канон скиллов самодостаточен (27 в `.agents/skills`).
- **Вывод:** стоп-правило выполнено — все исполнимые без владельца тикеты фазы 0 сделаны;
  красные гейты: `selftest` (средовой, с доказательством) + `e2e-phase7` (транзиентный, повтор
  PASS). Остались только решения владельца (Pending asks). DoD 0.16 «зелёный прогон exit 0»
  недостижим на этой машине из-за средового `selftest`; функционально зелёные все гейты, кроме
  `selftest`.

### Раунд 13 (2026-12-25): третье независимое ревью (R11) → 1 правка
- **Ревьюер** (свежий контекст, read-only, враждебный): вердикт **«нужны правки (1)»**.
  Машиной проверил: crypto-gate (19 диверсий — false-GREEN/false-RED нет), manifest-gate
  (22 bad-манифеста — каждый даёт своё сообщение), канон скиллов (27 каталогов + 27 junction,
  rust-testing — обычные файлы), внешние ссылки (rg → 0), cargo fmt/clippy/test (exit 0),
  консистентность доков, синхронизацию гейтов (20 имён).
- **Находка (исправлена):** `.gitignore:5` (`data/` без ведущего слэша) игнорировал
  `crates/studio-crypto/data/` → встроенные правила крипты (фаза 8, тикеты 8.1/8.9) не попали бы
  под версионирование; на свежем клоне `data/` отсутствует → crypto-gate молча PASS «0 правил» →
  проверка целостности отключена invisibly. **Фикс:** исключение `!crates/studio-crypto/data/`
  (по образцу строки 7). **Проверка машиной:** `git check-ignore crates/studio-crypto/data/_probe.txt`
  → EXIT=1 (не игнорируется), `git status` → `?? crates/studio-crypto/data/`; корневой `data/`
  (рантайм) → игнорируется (`.gitignore:5`, EXIT=0); исключение `studio-core/tests/data/`
  работает; пробы удалены.
- **Наблюдение (не в счёт, прояснено минимально):** тикет 0.10 DoD смешивал «17 PASS»
  (последовательный плановый номер) и «20 имён» (итог раунда 4). Добавлено уточняющее примечание
  (тикеты 0.10–0.13 сделаны одним заходом, 16 → 20; числа DoD — плановые артефакты). Плановые
  числа не переписывались.
- **UNKNOWN:** зелёный прогон `selftest` непроверяем (нужен `D:\AI\tts-venv` + TTS-модели,
  отсутствуют) — средовое, не связано с фазой 0.
- **Итог:** единственная находка закрыта и верифицирована машиной (правка тривиальна — одна
  строка `.gitignore`, повторное ревью не требуется). Наблюдение прояснено. Цикл фазы 0 завершён.

## Decisions

- 2026-12-25 (агент): канон скиллов AIS — `.agents/skills` в самом репозитории (27 скиллов);
  `.claude/skills/*` — junction-адаптеры (`harness/skills-link.ps1`); внешние папки и сервисы
  не используются. Запись в `docs/decisions.md`.
- 2026-12-25 (агент): действующие `README.md`, `IMPLEMENTATION_PLAN.md`, `docs/UIX.md`
  не заменяются: `routes-gate` парсит маркеры `routes-gate:begin/end` в
  `IMPLEMENTATION_PLAN.md:455–459`, а `README-2.0` описывает ещё не существующие функции.
- 2026-12-25 (агент): baseline `vendor-gate` = 280 строк (без учёта регистра, вне `target/`);
  регистрозависимый `rg` даёт 274.
- 2026-12-25 (агент): крипто-гейт проверяет только файлы внутри `crates/studio-crypto/data/`;
  `integrity.json` обязателен, если в `data/` есть файлы.

## Constraints

- AIS AGENTS.md: thiserror в либах / anyhow в бинарях; без unwrap/expect/panic в либах;
  hex только в `crates/studio-theme/theme/pixel.json`; числа из конфига.
- Гейты: `$knownGates` (`harness/verify.ps1:33–35`) == `VERIFY_GATES`
  (`crates/studio-api/src/mcp.rs:83`) == `harness_gates_policy_md` (`crates/studio-api/src/read.rs`).
  Тест синхронизации — `crates/studio-api/src/mcp.rs:2091`; сверка — `harness/verify.ps1:256–263`.
- `verify.ps1` возвращает exit 1 при любом SKIP; скелетных «PASS с TODO» нет (BLK-3).
- Каждый новый гейт проверяется диверсией (временный плохой вход → FAIL, затем удаление).
- AIS не содержит ссылок на внешние папки/сервисы; канон скиллов — внутри репозитория.

## Exact identifiers

- Гейты (16 существующих): `fmt, clippy, build, test, selftest, orphans, hex-gate, size-gate,
  skills-gate, hygiene-gate, paths-gate, status-gate, kb-gate, deny-gate, routes-gate, e2e-phase7`
- Новые гейты (4): `manifest-gate, vendor-gate, crypto-gate, calc-test-gate`
- Крейты новые (6): `studio-store, studio-market, studio-brief, studio-calc, studio-installer, studio-crypto`
- Команда гейта: `pwsh -NoProfile -File harness\verify.ps1 -AiRoot D:\AI`

## Unverified

- Мастер-промпт v3 и `AIS-2.0-UIX.md` — отсутствуют на диске (`UNKNOWN`).
- `selftest` — FAIL по отсутствующему TTS-окружению (`D:\AI\tts-venv` отсутствует).
- `deny-gate`: в последнем полном прогоне (Раунд 12) PASS; ранее (Раунд 6/7) — сетевой
  таймаут GitHub advisory-db, обход `cargo deny --offline check` exit 0. Флаки от сети.
- `e2e-phase7` в полном прогоне (Раунд 12) — транзиентный флаки (1 из 18); повтор отдельно
  и через `-Only` → PASS 18/18. Корневая причина контейншна не изолирована (`UNKNOWN`).
- Пункты 0.1, 0.2, 0.4–0.6, 0.15 — ждут решений/артефактов владельца.

## Журнал раундов

- R1: baseline, канон скиллов, фикс красного теста — DONE.
- R2: 0.7–0.8 скелетные крейты — DONE.
- R3: 0.9 роли агентов — DONE.
- R4: 0.10–0.13 гейты + синхронизация VERIFY_GATES — DONE.
- R5: диверсии гейтов + `cargo test --workspace` — DONE.
- R6: полный `verify.ps1` (19/20 PASS, selftest — окружение) — DONE.
- R7: первое независимое ревью «нужны правки (10)» → исправлено 10 — DONE.
- R8: 0.14 — канон скиллов внутри AIS — DONE.
- R9: hydrate + 1.6 dep-graph + 1.8 test-audit + 1.2 экранный уровень — DONE.
- R10: второе независимое ревью «нужны правки (6)» — DONE.
- R11: исправлены 6 находок, удалены внешние ссылки/пути, матрица диверсий — DONE.
- R12: финальная верификация (частичный GREEN 10/10; полный RED: selftest средовой +
  e2e-phase7 транзиентный флаки, повтор PASS 18/18) — DONE.
- R13: третье независимое ревью (R11) — «нужны правки (1)»: `.gitignore` игнорировал
  `crates/studio-crypto/data/` → исправлено + верифицировано машиной; наблюдение прояснено — DONE.
- Останов: стоп-правило выполнено — исполнимые тикеты фазы 0 сделаны, правка третьего ревью
  внесена; остались решения владельца (Pending asks), средовой selftest и транзиентный
  e2e-phase7 (повтор PASS).

### Продолжение 26.12.2026 · фаза 1

- Инвентарь 14 крейтов, кандидаты на публичный API, зависимости и приоритеты долга. В карте конвертации по пять значений Kind и Engine. Сохранить обработку старых заданий, отдельно проверить маршруты Film и Mesh.
- В двух блоках ReadFacade 107 публичных методов. В карте приведены ссылки на объявления и возможные места вызова. Текстовый поиск по имени даёт ложные совпадения. Окончательная классификация перед 2.8 требует разрешения типов.
- Четыре теста test_audit_v2.py и проверка воспроизводимости трёх файлов прошли. Rust и дефолты UI не менялись. Независимое ревью и проверка работающей студии остаются открытыми.
- В примере motion-ru уточнены действия секций, постановка по данным модели, перемотка и эффекты клавиатуры. Ограничения перечислены в known-bugs.md и BRIEF.md. Приёмки звука и выпуска нет.

### Продолжение 26.12.2026 · тексты и переносимость

- В i18n-inventory.md учтено 2 344 вхождения и 2 013 разных литералов. Это кандидаты на проверку. Результат включает диагностику, возможны пропуски английских строк. В vendor-paths.md классифицированы 280 строк с упоминанием дисков. Из них 13 требуют проверки вне комментариев и тестовых областей. Настройки приложения, интерфейс и критерии vendor-gate не менялись.
- Уточнение к 1.5. В ревью число 387 воспроизводится объединённым поиском адреса и двух дисков с учётом регистра. Только адрес встречается в 114 строках.
- Семь тестов test_audit_v2.py и --check для пяти отчётов прошли. Ручная оценка кандидатов и независимая проверка открыты.
- В motion-ru после ревью добавлены --queue-brief, --prefer, проверка контактных кадров, общие границы карточек и синхронизация по видимым символам. На четырёх входах пройдено по 968 кадров холста. Остаются три отклонения движения, проверка реального запуска и прослушивание.
