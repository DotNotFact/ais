# TODO — studio-rs (закрытое — исход сюда, не удалять молча)

## Ближайшие шаги (итерация 0 → фаза 1)
- [x] 0.14 Официальный скилл gpui-kit: `npx skills add longbridge/gpui-kit` (локально,
      `DISABLE_TELEMETRY=1`) — выполнено 2026-12-05: `gpui-kit` + `gpui-kit-design-guides`
      в `.agents/skills/` (+ копия `.claude/skills/`), `skills-lock.json`; бан-паттерны чисто;
      SKILL.md прочитаны целиком; детали — REPORT.md §4.
- [ ] 0.15 Независимое ревью фазы 0 (code-reviewer + rust-reviewer, свежий контекст).
- [x] Установить C++ workload VS (link.exe + Windows SDK) — выполнено 2026-12-05:
      workload `NativeDesktop` (v18.12) + --includeRecommended → MSVC 14.52.37025
      (link.exe) + Win11 SDK 26100; probe build cargo exit 0; детали — REPORT.md §2.
- [ ] Фаза 1: аудит 27 C#-файлов + index.html + recipes/workflows → parity-map (скелет готов).

- [x] 3.2 Песочница + BuildJob (studio-core) — выполнено 2026-12-06: sandbox.rs (InProject, Program.cs:216–225; три дословных сообщения parity-map:30–32) + build_job.rs (единая точка входа Program.cs:204–315; гейты песочницы/лицензий не дублируются); DoD-тест «отказ ДО JobQueue.Add» с двойником sink'а; 91 тестов studio-core, мутационная проверка ×3; verify GREEN. Отмечено в IMPLEMENTATION_PLAN (чекбокс 3.2 — тимлид при приёмке).
- [x] 3.3 Очередь (studio-queue) — выполнено 2026-12-06: атомарный queue.json + .bak (Queue.cs:80–84/115–138), error-card (106), id 8-hex (30), Auto не сериализуется, QueueOps bulk (лимит 500 — параметр, причины дословно), next_runnable дословно (157/162); 35 тестов, мутационные проверки; изолир. ревью a19aff13 (2 раунда) «готово». Детали — CHANGELOG/decisions.md.
- [x] 3.4 Настройки (studio-core) — выполнено 2026-12-06: settings.json (ВСЕ числа, включая доп. — DaemonPort/QueueBulkLimit/VramMutexGb/health_*×11), 10 производных путей дословно, дефолты Settings.cs:9–42, load без падений (карантин .corrupt, BUSY, BOM, stale-rewrite), атомарный save, Component::full_path (Recipes.cs:303–304); 22 теста (studio-core 113), мутации ×5; изолир. ревью 0c434c14 «готово». Детали — CHANGELOG/decisions.md.
- [x] 3.5 Проекты (studio-core) — выполнено 2026-12-06: реестр проектов (Project 12 полей дословно, seed 19–32 из Settings, resolve SelfTest.cs:438–441, мутации add/update/activate/delete с дословными сообщениями, валидация), корни, PromptPath (98–104, связь с 3.1 — резолв вызывающая сторона), 0 I/O в src (образец 3.2; диск — вызывающая сторона, RegistryLoad::Seed), Settings + project_name_max_len (60); +25 тестов (studio-core 138, workspace 182), мутации ×3; изолир. ревью 904dc190 «готово» (MINOR-2 исправлен тимлидом). Детали — CHANGELOG/decisions.md.
- [x] 3.6 Зелёные тесты + срез чек-листа — выполнено 2026-12-06: docs/selftest-checklist.md расширен на месте (аудит фазы 1 сохранён, 6bc3b3c): 125 проверок SelfTest.cs (601 строка) → covered 20 / deferred 100 / n/a 5; найдено 6 gap → закрыты 3 новыми тестами (#39/#86/#90+#106+#107+#109; test-only, продуктовый diff 0); мутации ×9 все краснели и откатаны; workspace 185 зелёный; verify GREEN; изолир. ревью d30996e8 «готово» (MINOR имя теста — исправлен тимлидом; README — строка индекса добавлена). Детали — CHANGELOG/decisions.md.
- [x] 3.7 CLI make — dry-run (studio-cli) — выполнено 2026-12-06: `make` order п.3 — parse → payload (24 ключа, порядок C#) → BuildJob → JobQueue::add (путь Enqueue, parity-map:62); коды 0/1/2 паритет; справка/«QUEUED»/sandbox-отказ дословно (Program.cs:1325/1422/244); 18 тестов (real temp, моков нет), мутации ×3; изолир. ревью 98abe27c «готово» (свой E2E бинарника); MINOR-1 (flake) + MINOR-3 (BOM) — тимлид. Interim до фазы 7 (прямая запись queue.json) — decisions.md; гонка+degraded — known-bugs. Детали — CHANGELOG/REPORT §17.

## Известные долги (не забыть)
- [ ] Полный selftest: порт SelfTest.cs 55 КБ (parity 8) — сейчас заглушка фазы 0.
- [x] START.bat: демон `--no-window` (фаза 2) — выполнено 2026-12-06 (задачи 2.1+2.3): демон слушает :8191; START/STOP проверены end-to-end (:8191 Listen + HTTP 200 + 0 сирот).
- [ ] Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4).
- [x] Пиксельные headless-диффы gpui-kit: проверено (фаза 0, по докам скилла) — API
      растеризации/пиксель-диффов нет; headless-тесты = семантические утверждения
      (state/focus/bounds/AccessKit). Требование снято (инж. стандарт 5); запись — REPORT.md §5.
- [ ] Гейт cargo-deny в verify.ps1 (инж. стандарт 4, мастер-промт стр. 116): на фазе 0 no-op
      (внешних зависимостей ноль); включить ДО первой внешней зависимости (фаза 3+, gpui и т.п.)
      — находка rust-reviewer 0.15.
      → ТРИГЕРНУТ 06.12.2026 задачей 3.1: studio-core получил первые ВНЕШНИЕ зависимости
      (json5, regex, serde, serde_json, indexmap, thiserror). cargo-deny не установлен,
      verify.ps1 НЕ менялся (харнес — зона тимлида); решение тимлида: установить + гейт до
      мержа 3.1 или записать в docs/deferred.md.
- [ ] CI с закреплённым старым тулчейном: проверить чтение Cargo.lock v4 (cargo ≤ 1.83 не
      читают v4; REPORT.md U4) — находка rust-reviewer 0.15.
- [ ] License проекта (MIT OR Apache-2.0 — гипотеза): решение владельца на фазе 10.
- [ ] `docs/deferred.md` — создать при первой эскалации красных прогонов (review_loops п.8).
- [ ] Порт 8190 → 8191 cutover (после заморозки C#-приложения).
- [ ] START.bat:18 (браузер на :8191) — убрать/заменить при появлении нативного GPUI-окна (фазы 5–6); решение владельца 2026-12-06 (docs/decisions.md).
- [x] verify.ps1: ветка SKIP size-gate не инкрементировала счётчик пропусков (находка задачи 2.4) — закрыто 2026-12-06: фикс `$skip++` в ветке SKIP, коммит 66fff0d (указание владельца 06.12); итог больше не занижает SKIP.
- [ ] Числовой бюджет размера exe: в RUST-STUDIO-ПРОМПТ.md числового порога нет (UNKNOWN U5, REPORT.md §10.3); зафиксировать порог числом (perf-auditor) до фазы 4+ — с GPUI размер exe резко вырастет.
- [ ] 3.2 deferred scope (studio-core): (a) mesh - detail/sizeCm/refine/idea-from-filename чистые (портируемы сейчас), только rawMesh требует фактов диска; (b) FsFacts/FileTexts -> подключение к реальному диску (план 3.4 = только settings, добавить BuildJob I/O); (c) заглушка ApplyVoice (отказы голосов Program.cs:283-284 не портированы - план «Расширение фазы 3»); (d) Plugins.Append (обход папки плагинов Recipes.cs:127-149) + ClassTypes ноды графа + вариант object_info-битый - 3.4.
- [ ] 3.3 deferred (studio-queue): owner-loop — start/pause(group)/Move/Remove/ClearFinished/TryClaim, ▶ (только владелец), перечитывание входных файлов при ▶ (Program.cs:378), закрепление projectId (Queue.cs:90); bulk voice для film (QueueOps.cs:59–62 — пересборка Job на вызывающей стороне); обработка Err(add) после push в память (нет API отката; C# проглатывает save-ошибки — decisions.md); подключение queue_bulk_limit из settings (3.4 готов, вызывающая сторона — owner-loop).
- [ ] 3.4 deferred (studio-core → потребители): подключить доп. числа — studio-cli DAEMON_PORT const (main.rs:35) → settings.daemon_port; studio-queue bulk limit → settings.queue_bulk_limit (owner-loop); CLI-стартап ОБЯЗАН вызывать Settings::ensure_dirs (иначе logs/runs не создаются — отклонение (2)); ключи settings.json владельца сверх снимка (UNKNOWN — REPORT §14; снимок 06.12.2026); Component::size_mb — вызывающая сторона (I/O-граница).
- [ ] 3.5 deferred (studio-core → потребители): запись реестра на диск — мутации атомарно .tmp→.bak (вызывающая сторона CLI/api; RegistryLoad::Seed флаг; схема 3.3/3.4); чтение projects.json при стартапе (CLI); резолв PromptPath в потоке Enqueue (паттерн Program.cs:1269–1271: Resolve → PromptPath → ReadAllText — owner-loop/фаза 7); follow-up: Unicode-фолдинг find (ревью 904dc190 MINOR-3: resolve-темы Unicode-lowercase, find — ASCII; C# OrdinalIgnoreCase нашёл бы «ОБЩИЙ»→«Общий» через Find/Activate, Rust — NotFound; направление безопасное, id ASCII-слаги); char.IsLetterOrDigit против is_alphanumeric — исчерпывающее Unicode-равенство не проверено; UNC IsPathRooted — не тестировался на реальном UNC (поведение совпадает).
- [ ] 3.6 deferred: NIT #88 — отдельный ассерт !Auto в bulk-паузе (проставляется в коде ops.rs:76 / set_hold queue.rs:451 — одна строка при следующем проходе queue-тестов); per-check строки owner-loop (#99–105 — добавить при порте Start/Pause/Move/TryClaim); Расширение фазы 3 (Reviews/Keep/Gallery/Lab/Dict/Voices/Telemetry/GraphUi/Refine/Lesson/Film — IMPLEMENTATION_PLAN.md:205–216) — планировать ПОСЛЕ панели владельца (7 вопросов, RESEARCH-MEDIA §7) или влить в фазы 6/7/8; полный порт SelfTest.cs — фаза 8.
- [ ] 3.7 deferred (studio-cli → фаза 7): follow-loop (--wait STAGE/PROGRESS/FILE, Program.cs:1409; отмена Ctrl+C exit 130 «CANCELLED» :1432); HTTP-путь к окну (make → 127.0.0.1:8191 api/run вместо прямой записи queue.json — триггер фаза 7, decisions.md); восстановление projects.json/object_info при degraded (гонка Load+Add — known-bugs); очистка temp-каталогов Env (Drop, опционально — MINOR-1 суффикс nanos добавлен). BOM-strip recipes.json + --prompt-file сделаны (MINOR-3, parity Recipes.cs:82).
