# AGENTS.md — AIS (читать первым)

Для моушн-задач до изменений прочитай `.agents/skills/motion-production/SKILL.md` и `examples/motion-ru/BRIEF.md`. Повторную жалобу сначала воспроизведи на старом материале. Зафиксируй причину пропуска и контрольный тест до правки сцены. Превью не означает приёмку.

## Стек

При подготовке секций и повторных замечаниях применяй роль `.claude/agents/motion-director.md`. Передай исполнителю одну секцию и два стыка. Независимую оценку проводит другой рецензент. Порядок выпуска через очередь описан в `examples/motion-ru/BRIEF.md`.
Rust stable ≥ 1.85 (edition 2024) · GPUI + gpui-kit · tokio · Windows x86_64, портативный exe.
Пиксель-стиль по брифу «Котик»; шрифт Fira Code (asset, OFL-1.1); светлая и тёмная палитры.

## Границы крейтов (ацикличны; rust-reviewer сверяет `cargo tree`)
proc → core · queue → core · media → core+proc · api → core+queue+media
ui → core+theme+api · theme → только gpui (токены/примитивы) · cli → бинарь → все
Циклы запрещены. Scoped-правила — AGENTS.md внутри каждого крейта.

## Команды (точные)
Build  cargo build --release
Lint   cargo clippy --all-targets -- -D warnings
Format cargo fmt
Test   cargo test --workspace
Gate   pwsh harness\verify.ps1   (exit 0 = зелёный; SKIP ≠ PASS; 3 красных подряд = эскалация)
Snap   pwsh harness\hydrate.ps1  (repo_snapshot.md — подкладывать в промт КАЖДОЙ итерации)

## Запреты
- В либах — только thiserror, в бинарях — anyhow; unwrap/expect/panic в либах запрещены
  (исключение — `unreachable` с комментарием-обоснованием).
- crates\studio-ui — только токены из studio-theme; hex-литералы красят сборку (verify hex-gate).
- Движки (ComfyUI, TTS, Blender, Ollama) — только через очередь; напрямую не запускать.
- VRAM-мутекс: две модели в VRAM разом запрещены; порог 14.4 ГБ — из конфига, не хардкод.
- Генерация — только очередью; ▶ запускает только владелец.
- Результат — только в `<AiRoot>\output\<Kind>\<тема>\`; путь из настроек, не хардкод.
- Тест не ослаблять, чтобы прошло; сломанный тест чинится с комментарием, не удаляется.
- Мок-тесты, проходящие на сломанном коде, — находка ревьюера; не писать.
- Числа (порт, таймауты, пороги) — только в конфиге.
- Доки меняются вместе с кодом: тот же коммит (CHANGELOG / decisions / known-bugs / TODO).
- Эмодзи-иконки, градиенты, glassmorphism, скругления > 4 px, тени на не-всплывающих
  слоях, дефолтные стили gpui-kit (фокус/курсор/скроллбар) — анти-слоп бан.

## Честность отчётов
- «Готово» говорит машина: verify зелёный + code-reviewer «готово»; пропущенная проверка ≠ пройденная.
- Факты о репозитории — только из инструментов (`harness\repo_snapshot.md`), не из памяти.
- Непроверенное — `UNKNOWN:`, решения неинтерактивного режима — `ASSUMPTIONS:` в REPORT.md.
- Ревьюер всегда изолирован от автора кода: свежий контекст, read-only, без истории разговора.
- Бюджет красных прогонов: максимум 2 красных verify подряд на задачу, третий — эскалация
  тимлиду (смена подхода или `docs\deferred.md`), а не кружение на красном.

## Куда смотреть

- Ролик по заявке или сайту — `examples/motion-ru/README.md`. Подтверди факты и права, подготовь раскадровку, бриф и музыкальную сетку. Из каталога примера запусти `node jobs.mjs direction.json` для заданий по сценам и `node --test tests.mjs` для самопроверки. Сверь вход, выдержку, уход и оба стыка по реальным кадрам. Пример создаёт только черновик.
- Скиллы: `.agents/skills/<name>/SKILL.md` — единственный канон скиллов AIS (27 скиллов,
  все хранятся в репозитории; внешние папки и сервисы не используются): pixel-style, pixel-motion,
  rust-testing, rust-best-practices, windows-proc, engine-adapters, parity-map, gpui-kit,
  gpui-kit-design-guides, studio-access — контракт клиента и др.; детали — в `references/`.
  `.claude/skills/<name>` — только junction-адаптеры на них. Перед правкой проверьте
  физическую цель и область задачи. Порядок обновления и проверки ссылок — `docs/README.md`.
- Агенты: `.claude/agents/<name>.md` (тимлид, integrator, ревьюеры, quality-critic).
- Доки: `docs/README.md` — индекс; читать по-узкому (Grep), монолиты не читать подряд.
- Паритет с C#: `docs/parity-map.md` — единственная правда.
- Мастер-промт порта: `docs/prompts/RUST-STUDIO-ПРОМПТ.md` (+ `RUST-STUDIO-BOOTSTRAP.md`) — справочник, читать по разделам.
- Внутренности харнеса: `docs/ai-architecture/harness-internals.md` — гейты verify/hydrate и таблица отброшенных ИИ-техник (справочник, не автозагружать).
