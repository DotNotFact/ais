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
| 1.1–1.5 | Фаза 1: реверс-инжиниринг → parity-map + selftest-checklist | main-session + 8 read-only сабагентов-аудиторов | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 22/44 | ≈6–8 (оценка; поштучный wall-clock аудиторов не фиксировался — UNKNOWN) | parity-map.md (158 строк) + selftest-checklist.md (125 проверок) произведены — commit 6bc3b3c; движки и D:\AI\app не тронуты; принята владельцем 2026-12-05 |
| 2.1 | Демон --no-window (studio-cli): bind :8191, один инстанс, персистентный, HTTP-200 заглушка | сабагент-автор (249e6494) + 2 ревьюера (изолированно, read-only) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 16/32 | ≈11 (оценка: автор ≈8 + усиление ≈3 + ревью ≈0.3; поштучный wall-clock не фиксировался — UNKNOWN) | code-reviewer «ок», rust-reviewer «правки (1)» (CHANGELOG); усиление +3 краевых теста; verify GREEN (exit 0, 9/9); commit f8f69d6 |
| 2.2 | Портативный exe из чистой папки: сборка + запуск из чистого temp | сабагент-автор (24681ae8) + независимая проверка тимлида | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 6/12 | ≈0.3 (оценка: автор ~7 мин wall-clock; UNKNOWN) | exe ПОРТАТЕЛЕН (DoD): selftest + --no-window из чистой папки, без зависимостей от репо/D:\AI; 176 КБ; VCRUNTIME140.dll (VC++ Redist); код не менялся |
| 2.3 | START/STOP по контракту: фикс окна консоли демона + тест жизненного цикла | сабагент-автор (646c1137) + независимая проверка тимлида | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 6/12 | ≈0.5 (оценка: автор ~20–25 мин + проверка тимлида; UNKNOWN) | START/STOP по контракту; фикс START.bat:15 (-WindowStyle Hidden) — окно консоли скрыто (IsWindowVisible=False); E2E 4× + перезапуск при TIME_WAIT ok; Rust не менялся |
| 2.4 | CI: verify.ps1 зелёный + .github/workflows/ci.yml (спящий актив) | сабагент-автор (bddbe862) + независимая проверка тимлида | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 8/16 | ≈0.15 (оценка: автор ~3 мин + проверка тимлида; UNKNOWN) | verify.ps1 GREEN (exit 0): fmt/clippy/build/test 9-9/ui-headless/selftest/orphans/hex-gate PASS, size-gate SKIP ×2; ci.yml создан (windows-latest, fmt→clippy→build→test); Rust не менялся |
| 2.5 | Размер exe: замер + profile.release (strip/panic=abort) + запись в REPORT.md | сабагент-автор (5a3b373b) + независимая проверка тимлида | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 4/8 | ≈0.3 (оценка: автор ~12 мин + проверка тимлида; UNKNOWN) | exe 176 640 → 163 328 Б (−7,5%); panic="abort" + strip=true; opt-level="z" отклонён; REPORT.md §10; verify GREEN; Rust-код не менялся |
| 2.6 | Финальный гейт фазы 2: verify 3× подряд GREEN + DoD C.7 записан | тимлид (гейт) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 2/4 | ≈0.1 (оценка: прогон гейта ×3 + запись DoD; UNKNOWN) | verify GREEN ×3 (exit 0, red_streak 0); cargo build 0/0; DoD C.7 — REPORT §11; SKIP ≠ PASS залогирован; кода нет |
| 3.1 | Доменные модели и рецепты (studio-core): Recipe/Kind/Engine, LicenseOk (7 условий), Commercial, плагины, WorkflowPatch, recipes.json (// комментарии) | сабагент-автор (дочка session-4445cf46); факт сверен тимлидом | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 26/41 | ≈1.2 (wall-clock 06:32–07:45 MSK, один агент, без пауз) | машинный гейт GREEN (verify exit 0; SKIP ≠ PASS: size-gate ×2); 54 теста (50 unit + 4 integration): таблица истинности LicenseOk + снимок реального recipes.json (11 рецептов) + WorkflowPatch; мутационная проверка ×3 (cc0/StartsWith/positive) — тесты краснели и восстановлены; первые внешние зависимости workspace — триггер долга cargo-deny (TODO); изолир. ревью 4da768ec: «готово» (BLOCKER/MAJOR нет; 7 MINOR отложены); cargo-deny отложен (docs/deferred.md) |
| 3.2 | Песочница + BuildJob (studio-core): InProject (Program.cs:216–225), три дословных сообщения отказов, BuildJob — единая точка входа (204–315), гейты до очереди | сабагент-автор (дочка session-4445cf46); факт сверен тимлидом | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 25/37 | ≈0.5 (наблюдение тимлида: автор active ~30 мин суммарно, реализация + фиксы ревью до ~09:25 MSK; оценка автора «09:40» - backfill, было в будущем) | машинный гейт GREEN (verify exit 0; SKIP ≠ PASS: size-gate ×2); 91 тестов studio-core (82 unit + 4 public_api + 5 integration sandbox_buildjob, +37 к 3.1): DoD «отказ ДО JobQueue.Add» (двойник sink), три дословных сообщения песочницы, резолв ссылки, гейты лицензий/плагинов; мутационная проверка ×3 (ссылка/лицензии/promptFile) — тесты краснели и восстановлены; изолир. ревью 5c3e75b3: «готово» (2 MAJOR устранены, машина 91/91 + verify GREEN); закоммичено |
| 3.3 | Очередь (studio-queue): атомарный queue.json + .bak, error-card, id 8-hex, Auto не сериализуется, QueueOps bulk, next_runnable дословно | сабагент-автор (8fb251de, 4 раунда) + изолир. ревьюер (a19aff13) ×2; факт сверял тимлид | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 26/40 | ≈1.7 (наблюдение тимлида: автор ~58 мин за 4 раунда + ревьюер-1 ~35 мин + ревьюер-2 ~10 мин; автор первоначально заявил «~3 часа» — backfill, факт = наблюдение) | машинный гейт GREEN (verify exit 0; SKIP ≠ PASS: size-gate ×2); 35 тестов queue (workspace 157): .bak при отсутствии основного (B1), next_runnable = Auto-first + Runnable дословно (M1, Queue.cs:157/162), error-card только при Load, Auto не сериализуется, причины bulk дословно, id 0 дублей в 50K; мутации — тесты краснели и восстановлены; ревью: раунд 1 «НЕ ГОТОВО» (1 BLOCKER + 2 MAJOR + 13 MINOR) → все исправлены, раунд 2 «ГОТОВО» (7 из 8 NIT; NIT-5 → decisions); честность: NIT-1 (Cargo.toml newline) первоначально заявлен исправленным фактически без него — исправлен в финальном раунде; закоммичено |
| 3.4 | Настройки (studio-core): settings.json (ВСЕ числа), производные пути, дефолты дословно Settings.cs, load без падений (карантин .corrupt/BUSY/BOM/stale-rewrite), атомарный save, Component::full_path | сабагент-автор (0e855c7b) + изолир. ревьюер (0c434c14); факт сверял тимлид | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 12.5/21.5 | ≈1.1 (наблюдение тимлида: автор ~54 мин + ревьюер ~12 мин; время автора заявлено честно) | машинный гейт GREEN (verify exit 0; SKIP ≠ PASS: size-gate ×2); studio-core 113 тестов (+22): дефолты 21 поля дословно, 10 производных путей дословно, full_path (Recipes.cs:303–304), устойчивость load — все ветки, снимок реального settings.json (SHA256 сверен, без секретов); календарь Хиннанта против оракула .NET DateTime; мутации ×5 краснели и восстановлены; ревью 0c434c14 «ГОТОВО» (MINOR-1 два rename → decisions + комментарий исправлен тимлидом; снимок CRLF — git нормализует); закоммичено |
| 3.5 | Проекты (studio-core): реестр (12 полей, seed из Settings, resolve SelfTest.cs:438–441, мутации дословно), корни, PromptPath (связь с 3.1), 0 I/O в src | сабагент-автор (b5bf6a26) + изолир. ревьюер (904dc190); MINOR-2 исправил тимлид; факт сверял тимлид (диффы, CJK/ctrl-скан, счётчики) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 12.5/21.5 | ≈0.7 (наблюдение тимлида: автор ~20 мин 11:55–12:14 + ревьюер ~13 мин 12:17–12:29 + тимлид MINOR-2/доки ~10 мин; автор заявил «~1 час (11:44–12:45)» — 12:45 в будущем, прогноз не наблюдение) | машинный гейт GREEN (verify exit 0; честно: первый прогон RED на fmt — 1 красный из бюджета 2; UNVERIFIED-заявление — текущий GREEN подтверждён ревьюером); studio-core 138 (+25, workspace 182): реестр дословно (seed/resolve/мутации), корни, PromptPath, parse(снимок)==seed; снимок projects.json без секретов (отличие только EOL — git нормализует); мутации ×3 краснели и откатаны; ревью 904dc190 «ГОТОВО» (MINOR-1 доки — этот коммит; MINOR-2 тест-ключи — добавил тимлид: assert дефолта 60 + ключ конфига 63; MINOR-3 ASCII-фолдинг — decisions + follow-up TODO; NIT delete retain — known-bugs); закоммичено |
| 3.6 | Зелёные тесты + срез чек-листа SelfTest.cs: covered 20/deferred 100/n/a 5 из 125; 6 gap → 3 новых теста; мутации ×9 | сабагент-автор (8a9fb399) + изолир. ревьюер (d30996e8); MINOR (имя теста) исправил тимлид; факт сверял тимлид (диффы, substance трёх тестов, сканы) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 19/32 | ≈0.9 (наблюдение тимлида: автор ~31 мин 13:46–14:16 — заявил честно и совпало с наблюдением + ревьюер ~8 мин 14:18–14:26 + тимлид факт-чек/доки ~15 мин) | машинный гейт GREEN (verify exit 0, 14:16:34; SKIP ≠ PASS: size-gate ×2; red_streak 0 до и после — ревьюер); workspace 185 (core 139 + queue 37 + cli 9): 3 новых теста — test-only добавления (numstat 39/0+59/0+123/0, продуктовый diff 0); substance сверен тимлидом (4 ветки detail Program.cs:231; voice только целевым списком; restart 4/4+группа+шаги+голос, restart_copy — реальный файл); мутации ×9 (3 продуктовые области + 6 верификаций gap) все краснели и откатаны точечно; ревью d30996e8 «ГОТОВО» (независимый пересчёт 20/100/5=125, 23 проверки против C#, 36 тестов grepped; MINOR имя — исправлен тимлидом; README-индекс — дополнен); закоммичено |
| 3.7 | CLI make — dry-run (studio-cli): parse → payload (24 ключа, порядок C#) → BuildJob → JobQueue::add; коды 0/1/2 паритет; справка/QUEUED/sandbox дословно | сабагент-автор (c199ee15) + изолир. ревью (98abe27c); MINOR-1/MINOR-3 исправил тимлид; факт сверял тимлид | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 16/32 | ≈2.5 (наблюдение тимлида: автор ~1ч53м 14:40–16:33 + ревьюер ~38мин 16:36–17:14 + тимлид MINOR-фиксы/доки; gap order п.3 — оценка задним числом) | машинный гейт: studio-cli test 18/18 + clippy -D warnings 0 + fmt 0 (зелёно); полный verify.ps1 GREEN — батчем с theme/media перед коммитом; 18 тестов (real temp AiRoot, моков нет); мутации ×3 краснели и откатаны; изолир. ревью 98abe27c «ГОТОВО» (свой E2E бинарника: QUEUED/usage/sandbox дословно); MINOR-1 (flake PID-temp → nanos) + MINOR-3 (BOM recipes.json) — тимлид; interim до фазы 7 (decisions), гонка+degraded (known-bugs); закоммичено |
| 5 (п.4) | studio-theme: zero-deps стилевой файл — токены (pixel.json+зеркало tokens.rs), 17 шаблонов, пиксель-примитивы (Bayer 4×4, outline, sprite_shade, nearest), WCAG 2.1, showcase headless 17+3 | сабагент-автор (3bd9a538) + изолир. ревьюер (27870c5a); факт сверял тимлид (git/numstat/сканы/diff lib.rs) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | — (план-декомпозиции фазы 5 нет; DoD C.7 «5 Стилевой файл») | ≈2.2 (наблюдение тимлида: автор 14:40–16:25 ~1 ч 45 м [заявил 2 ч — расхождение зафиксировано] + ревьюер 16:27–16:58 ~31 мин + тимлид факт-чек/доки) | машинный гейт: cargo test -p studio-theme 70/70 exit 0; clippy -p studio-theme --all-targets -D warnings exit 0; fmt -p studio-theme --check exit 0 (ревьюер; автор — то же + чистая пересборка после cargo clean); verify.ps1 workspace — GREEN после закрытия media-WIP (тимлид, при коммите); мутации ×4 (Bayer-ячейка/ключ шаблона/hex палитры/type scale) краснели и откатаны; ревью 27870c5a «ГОТОВО»: независимый пересчёт 20 контрастных пар (мин 3.2797=3.28 спека :592), 17 ключей в порядке :188, Bayer вручную (B2→B4), 9 значений токенов построчно, объёмы файлов = не-пустые строки, якоря Котик.txt реальны, мутации правдоподобны, сканы чисты, API без утечек; закоммичено |
| 4 (п.5) | studio-media: адаптеры движков + VRAM-мьютекс (ComfyUI /prompt+WS-прогресс, Ollama /api/chat, TTS-сборка, рукописный HTTP/1.1+WS, VramMutex/Guard, plan-шов) | автор (2e1f5747) + изолир. ревьюер (0b9328e1) + ре-верификация (08.12); факт сверял тимлид | qwen4-35b-a3b-ud-q4_k_xl (локальная) | — (план-декомпозиции фазы 4 нет; DoD C.7 «4 Движки» / п.5 order_of_work; мастер-промт: фаза 4 = 280/560) | ≈4.8 (наблюдение тимлида: автор 06.12 14:40–18:52 ≈4 ч 10 м [сам заявил то же; отладка SHA-1 ~40 мин + фикс MAJOR-1 12–15 мин внутри отрезка] + ревьюер ≈0.3 (06.12, первичное) + ≈0.3 (08.12, ре-верификация); тимлид доки/приёмка — вне счётчика по конвенции) | машинный гейт: cargo test -p studio-media 47/47 exit 0 (llm 10→11 после фикса); clippy -p studio-media --all-targets -D warnings 0; fmt 0; мутации ×5 краснели/откачены; verify.ps1 workspace GREEN (06.12 + повтор 07.12 + контрольный 08.12 перед коммитом); изолир. ревью 0b9328e1: «НЕ ГОТОВО» (MAJOR-1: llm.unload с отменённым токеном не доходил до провода) → фикс (llm.rs:281–292 + регресс-тест tests/llm.rs:373–398) → ре-верификация «ГОТОВО» 08.12 (независимый прогон 47/47); MINOR-1/2 приняты с пометкой (decisions/known-bugs); живое железо SKIP (cutover, ПРОМПТ:620); урок: цикличность accept-key харнеса (щит — RFC-векторы, поймали опечатку SHA-1 h2); закоммичено |
| 4 (п.5) | studio-proc: управление процессами Windows — Job Object (KILL_ON_JOB_CLOSE + лимиты из конфига), менеджер (CreateProcessW CREATE_SUSPENDED→привязка→ResumeThread, 0 сирот), PID-файлы (защита протухшего PID), watchdog (stall/max_runtime + отчёт JSON Lines), порты 8188/11434/8190 (Get-NetTCPConnection), инвентаризация (Get-CimInstance + RAM K32GetProcessMemoryInfo + VRAM nvidia-smi), 11 ролей (паритет Procs.cs); все числа из settings.json | автор (0d589c13) + изолир. ревьюер (aa56607d); факт сверял тимлид | qwen4-35b-a3b-ud-q4_k_xl (локальная) | — (план-декомпозиции proc нет; DoD C.7 «4 Движки» / п.5 order_of_work; мастер-промт: фаза 4 = 280/560) | ≈2.2 (наблюдение тимлида: автор 00:03–02:03 ≈2 ч + ревьюер ≈0.15 (02:08–02:16); тимлид доки/приёмка — вне счётчика по конвенции) | машинный гейт: cargo test -p studio-proc 66/66 exit 0; clippy -p studio-proc --all-targets -D warnings 0 (ревьюер после cargo clean); fmt 0; CJK/BOM/CRLF 0 (21 файл); build --workspace 0 (зелёно); мутации ×5 краснели/откачены (автор) + ×2 независимо повторены красными (ревьюер, копия %TEMP%); 0 сирот через Get-Process/Get-CimInstance; движки НЕ запускались (правило 2); изолир. ревью aa56607d «ГОТОВО» (BLOCKER/MAJOR/MINOR 0, NIT 1 taskkill-backstop sys.rs:207, ИНФО 3); находка Settings::load (стирает Proc*-ключи с диска) = паритет C# (ревьюер: C# стирает так же) → follow-up (decisions/known-bugs); закоммичено |
| 7.1 (6.0b) | studio-api::read: in-process read-фасад (задача 7.1 плана; в работе шла под номером 6.0b, пререквизит фазы 6) — снимок очереди/рецептов/настроек/проектов под UI-вкладки, enqueue только через BuildJob (паритет C# Enqueue Program.cs:186–197), restore builder, НЕТ start/pause/resume/stop (правило 4), Serialize-only, очередь только через JobQueue API | автор (c12002fd) + изолир. ревьюер (3b13d5ef) + MINOR-разбор/регресс-тест тимлид | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 17/33 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.1; бюджет фазы 7 = 120/240) | ≈0.9 (наблюдение тимлида: автор 00:59–01:33 ≈34 мин + ревьюер ≈0.3 (01:37–01:54); тимлид MINOR-разбор/регресс-тест/доки — вне счётчика по конвенции) | машинный гейт: cargo test -p studio-api 16/16 exit 0; clippy -p studio-api --all-targets -D warnings 0 (pedantic; MSRV map_or_default 1.98→match); fmt 0; CJK/BOM/CR 0; verify.ps1 workspace GREEN (контрольный, exit 0); мутации ×3 краснели/откачены (автор) + ×2 независимо повторены (ревьюер, %TEMP%) + ×1 тимлид (BOM-мутация выявила: load_registry снимает BOM сам → MINOR-1 ложная тревога); изолир. ревью 3b13d5ef «ГОТОВО» (BLOCKER/MAJOR 0, MINOR 1 false-positive, NIT 2, ИНФО 7); OQ1–OQ7 решены тимлидом (decisions); commit bef1790 (та же работа, что 6.0b — одна строка, чтобы не считать часы дважды) |
| 7.2 | studio-api::http: рукописное HTTP-ядро (фаза 7 «API и мосты») — HTTP/1.1 сервер 127.0.0.1 (D-P7-1, без hyper), порт-лок, персистентный демон, thread-per-connection, парсинг с лимитами из конфига (413/431/400/501, smuggling, bounded read_line), Origin-гейт строже C#, таймауты, keep-alive, маршрутизация + 405-whitelist, тело POST → Map для ReadFacade::enqueue; cross-crate studio-core/settings.rs +5 полей (D-P7-8) | автор (549ac5d9) + изолир. ревьюер (c4f7f466) + добивка MINOR-1/2 (549ac5d9) | qwen4-35b-a3b-ud-q4_k_xl (локальная) | 27/47 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.2; декомпозиция 9008b001; бюджет фазы 7 = 120/240) | ≈2.2 (наблюдение тимлида: автор 04:05–05:24 ≈1ч19м + ревьюер ≈0.4 (05:27–05:52) + добивка MINOR-1/2 ≈0.5 (05:53–06:26); тимлид verify/доки — вне счётчика по конвенции) | машинный гейт: cargo test -p studio-api 58/58 exit 0 (42 http); clippy -p studio-api --all-targets -D warnings 0; fmt 0; cargo test --workspace exit 0; verify.ps1 GREEN (контрольный тимлида, exit 0); CJK/BOM/CR 0; мутации ×3 автора + ×5 ревьюера + ×2 добивки краснели/откачены; фазз ревьюера (120 мусорных клиентов + обрезки 58 позиций + 4МБ-строка + пайплайн) краши 0; изолир. ревью c4f7f466 «ГОТОВО» (MAJOR-1 доки — этот коммит; MINOR-1/2 закрыты добивкой, MINOR-3/NIT-1 отложены); рукописный HTTP фолбэк на hyper не потребовался; commit 51791bf |
| 7.4 | CLI: демон на HTTP-сервере studio-api (эндпоинты 7.3, порт из Settings, PID-лок harness\service.pid, retry accept — персистентность D-P7-4) + `make` через POST /api/run (BuildJob на сервере, автозапуск демона, follow-цикл --wait с сообщениями parity-map:60) | автор + приёмка: тесты/мутации/живой smoke (Codebuff-агент, 08.12.2026) | Codebuff-агент | 26/44 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.4) | ≈1.6 (разведка + код + тесты + мутации + живой smoke + доки) | машинный гейт: cargo test -p studio-cli 16/16 exit 0 (демон на ephemeral-порту, постановка по HTTP, PID-лок, follow+отмена); fmt 0; clippy -p studio-cli --all-targets -D warnings 0; verify.ps1 GREEN exit 0 (routes-gate PASS 14); мутации ×2 краснели/откачены (чужой Origin у клиента → make_…queued; PID-лок пишет «0» → pid_lock ×2), файлы восстановлены байт-в-байт (cmp); живой smoke бинаря: /api/health 200, GET /api/queue 200, POST /api/run без Origin → 403, PID-файл создан и снят, после kill порт 8191 свободен, 0 сирот; отложено: Ctrl+C→130 (нет обработчика сигналов в std), `ps` (нужен /api/services — studio-proc); commit a0ecccd |
| 7.5 | MCP-сервер (studio-api::mcp + `aistudio-rs mcp`): stdio JSONL JSON-RPC 2.0 — initialize/ping/tools/list/tools/call, три инструмента D-P7-5 (generate/queue_status/cancel), whitelist аргументов, автозапуск демона; HTTP-клиент 7.4 перенесён в studio-api::http (нужен мосту) | автор + приёмка (Codebuff-агент, 08.12.2026) | Codebuff-агент | 25/43 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.5) | ≈1.4 (чтение C# Mcp.cs, перенос клиента, mcp-модуль, тесты/мутации, живой smoke, доки) | машинный гейт: cargo test -p studio-api 78/78 exit 0 (+6 mcp: handshake/уведомления, tools/list, generate→status→cancel на реальном queue.json, queue_group+whitelist чужих ключей, песочница text_file → isError, неизвестный инструмент/-32602); studio-cli 16/16; fmt 0; clippy -p studio-api -p studio-cli --all-targets -D warnings 0; мутации ×2 краснели/откачены (уведомление получает ответ → счёт ответов 5≠4; неизвестный инструмент isError=false), файл восстановлен (cmp); живой smoke: демон :8193 + `mcp` по файловому stdio — initialize/tools/list/generate/queue_status/cancel, id 8cd10000 в queue.json, PID-файл снят, демон остановлен; отложено: 10 инструментов волны 2, процент/ETA в queue_status (G8) — TODO; commit 80df350 |
| 7.6 | ACP-адаптер (studio-api::acp + `aistudio-rs acp`): stdio JSONL JSON-RPC 2.0, ACP v1 — initialize/session/new/session/prompt, session/update (чанки/tool_call), session/cancel (уведомление); песочница cwd/`resource_link`, отказ непустого `mcpServers`; мост к живому демону по HTTP | автор + приёмка (Codebuff-агент, 08.12.2026) | Codebuff-агент | 27/46 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.6) | ≈1.5 (сверка контракта v1, модуль + CLI, 8 тестов, мутации, живой smoke, доки) | машинный гейт: cargo test -p studio-api 87/87 exit 0 (+8 acp: capabilities, гейт до initialize/-32700/-32601/батч, cwd/mcpServers, prompt→очередь на реальном queue.json, refusal, resource_link вне песочницы, cancel на диске, cancelled-ход); studio-cli 16/16; fmt 0; clippy -p studio-api -p studio-cli --all-targets -D warnings 0; мутации ×2 краснели/откачены (гейт initialize снят → requests_before_initialize красный; session/cancel не снимает задачу → cancel_notification красный), файл восстановлен байт-в-байт (cmp); живой smoke: демон :8194 + `acp` по файловому stdio — initialize (authMethods []), session/new, prompt → `end_turn` + agent_message_chunk/tool_call, second prompt → `end_turn`, win.ini → `-32602` «файл вне песочницы», cancel → статус `cancelled` в queue.json, PID-файл снят, демон остановлен; отложено: длинный ход (вариант 2), `session/request_permission` (7.9), ACP v2 — TODO; commit 12b5ed8 |
| 7.7 | e2e-гейт фазы 7 (`harness/e2e-phase7.ps1` + шаг в `verify.ps1`): HTTP + MCP + ACP в одном прогоне на живом демоне, изоляция временным AiRoot/портом/exe | автор + приёмка (Codebuff-агент, 08.12.2026) | Codebuff-агент | 16.5/25.5 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.7) | ≈1.1 (скрипт гейта, встраивание в verify, отладка PowerShell (ложное предупреждение сериализатора — убран ConvertTo-Json из диагностики), мутации ×2, живой прогон, доки) | машинный гейт: `pwsh harness/e2e-phase7.ps1` — PASS 18 (HTTP health/queue/403 без Origin/200+id; MCP initialize/tools-list=3/text_file вне песочницы → isError/рабочий generate → id; ACP initialize v1/session-new/session-prompt end_turn; очередь = 3 задачи HTTP+MCP+ACP, все waiting; демон жив; 0 сирот), exit 0; мутации ×2 с пересборкой release краснели с точной причиной (MCP не пробрасывает text_file → 2 FAIL; ACP `max_tokens` вместо `end_turn` → 1 FAIL), файлы восстановлены (cmp), release пересобран; verify.ps1 GREEN exit 0 — e2e-phase7 PASS; отложено: e2e с живыми движками, живой ACP-хост (Orca/Zed) — SKIP, MCP-tool verify (7.8) — TODO; commit 8c88090 |
| 7.8 | MCP-tools харнеса (studio-api::mcp): `repo_snapshot` (hydrate.ps1 → текст снимка) и `verify` (whitelist 13 имён гейтов + `-Only`, таймаут `HarnessTimeoutSec`, лок в harness, вывод в файл) | автор + приёмка (Codebuff-агент, 08.12.2026) | Codebuff-агент | 15/23 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.8) | ≈1.4 (две инструмента, `-Only` и лок в verify.ps1, правка кодировки UTF-8, отладка двух дескрипторов на один файл и OEM-кодировки, 6 тестов, мутации ×2, живой smoke, доки) | машинный гейт: cargo test -p studio-api 92/92 exit 0 (+6: repo_snapshot из пластикового харнеса; verify только whitelist + FAIL-код + хвост; отказ чужого гейта (скрипт НЕ запущен); таймаут 1 с против `Start-Sleep 30` — ответ <20 с; без харнеса → isError); studio-cli 16/16; fmt 0; clippy -p studio-api -p studio-cli -p studio-core --all-targets -D warnings 0; мутации ×2 краснели/откачены (whitelist снят → verify_rejects…; таймаут снят → verify_timeout… 30.25 s), файл восстановлен (cmp); живой smoke бмнаря: `mcp` на настоящем harness/ — 5 инструментов, repo_snapshot → текст снимка, `verify OK (fmt)` с хвостом, `rm -rf /` → «Гейт вне whitelist», verify во время другого `verify.ps1` → «verify уже идёт» (код 3), лок снят, первый прогон exit 0; отложено: живой прогон всех гейтов через MCP (в verify — рекурсия) — TODO; commit 66409fe |
| 7.3 | studio-api::http: HTTP-эндпоинты поверх ReadFacade (10 GET + 4 POST, /api/file + /api/thumb в песочнице output/runs, bulk/bye exposed, /api/run → BuildJob) — принята | автор вне наблюдаемой сессии (код владельца) + приёмка/ревью: Codebuff-агент 08.12.2026 | не зафиксирована | 20/35 (IMPLEMENTATION_PLAN, «Фаза 7», задача 7.3) | ≈0.4 (только приёмка 08.12: чтение кода, 2 мутации, гейты; время автора не наблюдалось — не зачтено) | машинный гейт: cargo test -p studio-api 71/71 exit 0 (13 endpoints); мутации ×2 краснели/откачены (thumb разрешает runs → thumb_endpoint_serves_original_with_cache_header; 409→200 у /api/run → run_returns_id_and_group_or_409), файл восстановлен байт-в-байт (cmp IDENTICAL); verify.ps1 GREEN exit 0, routes-gate PASS 14 (10 GET + 4 POST); commit ea17aef |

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
- Дальше: фаза 2 (каркас: portable exe + daemon --no-window + CI + size; studio-core = фаза 3) — начата 2026-12-05 (фаза 1 принята); «готово» не объявляется
  (машинный гейт доковой фазы — ревью, не verify).

## Фаза 2 — детали (итерации 2–8)

- Итерация 2 (2026-12-05): декомпозиция фазы 2 (тимлид) — 6 задач 2.1–2.6, Σmin 42 / Σmax 84
  (бюджет фазы 80/160); план на диске — IMPLEMENTATION_PLAN.md (секция «Фаза 2»). Владелец
  принял фазу 1 + выбрал «Фаза 2 по плану — каркас» (PROMPTS.md №4).
- Итерация 3 (2026-12-05): задача 2.1 — демон --no-window (studio-cli). Сабагент-автор
  (249e6494, qwen4-35b-a3b-ud-q4_k_xl локальная): bind TCP 127.0.0.1:8191, один инстанс
  (порт-лок; занятый порт → сообщение + exit 1), персистентный accept-цикл (std::net, жив
  до STOP — решение фазы 0, НЕ самозакрытие C# 120/150 с), чистое завершение (0 сирот),
  минимальный HTTP 200 (заглушка; полный API — фаза 7); флаг в любой позиции.
- Ревью (изолированно, read-only): code-reviewer «ок» (требования 1–7 + контракт START/STOP,
  BLOCKER/MAJOR нет); rust-reviewer «правки (1)» (CHANGELOG — запись фазы 2/2.1, в коммите
  f8f69d6). NIT: TIME_WAIT (std не ставит SO_REUSEADDR на Windows) — учтено в 2.3; Cargo.toml
  newline — исправлен; порт-лок без PID-файла демона — принято (паритет C#, PID-файл пишет
  START.bat; PID-лок демона — фаза 3).
- Усиление по правилу улучшения (автор ≈8 ИИ-часов < min 16 → время_улучшения на тот же код):
  +3 краевых теста (битый HTTP/мусор/все 256 байт; read-timeout молчащего клиента; 4
  конкурентных соединения) — всего 9; Ctrl+C задокументирован комментарием у run_daemon
  (FFI SetConsoleCtrlHandler сознательно не добавлен — оверинжиниринг); починены doc_markdown
  + байтовый литерал с кириллицей (невалиден в Rust).
- Верификация (тимлид, независимо): verify.ps1 exit 0 GREEN — fmt/clippy/build/test (9/9
  studio-cli)/ui-headless/selftest («ВСЁ OK»)/orphans/hex-gate PASS; SKIP size-gate ×2
  (файлов промптов нет в workspace — залогировано, не-pass). E2E smoke (logs/): :8191 Listen,
  HTTP 200, второй инстанс exit 1, taskkill → порт свободен + 0 сирот, перезапуск ok.
- Коммит: f8f69d6 (feat(cli): daemon + доки CHANGELOG/parity-map в том же коммите); журналы
  — в закрывающем коммите итерации (хэш — в git log; самоссылка невозможна).
- Находки для 2.3: START.bat:15 поднимает exe без -WindowStyle Hidden → окно консоли висит
  всё время жизни демона (C# имел Hidden, Dashboard.cs:624) — чинить контракт; TIME_WAIT —
  тест START→STOP→START может быть flaky (AddrInUse до ~2 мин), учесть.
- Границы: движки НЕ запускались; D:\AI\app не тронут; журналы автора не тронуты (только
  код: main.rs/Cargo.toml/Cargo.lock).
- Итерация 4 (2026-12-05): задача 2.2 — портативный exe из чистой папки. Сабагент-автор
  (24681ae8): cargo build --release (0/0, exe 176 КБ); чистая папка (%TEMP%, вне D:\AI/репо) →
  selftest «ВСЁ OK» + --no-window :8191 Listen/HTTP 200/0 сирот; зависимости — только системные
  DLL + VCRUNTIME140.dll (VC++ Redist; UNKNOWN на голой Windows); grep по крейтам — 0 внешних
  файлов. Независимая верификация тимлида подтвердила (чистая папка → selftest + демон). Вердикт:
  exe ПОРТАТЕЛЕН (DoD C.7). Код не менялся; усиление не применимо. Размер 176 КБ (вырос после 2.1)
  + crt-static (полный self-contained, но больше размер) — тема задачи 2.5.
- Итерация 5 (2026-12-06): задача 2.3 — START/STOP по контракту. Сабагент-автор (646c1137):
  фикс START.bat:15 — Start-Process получил -WindowStyle Hidden (аналог C# WindowStyle=Hidden,
  Dashboard.cs:624) — консольное окно демона больше не висит (бинарь консольный, PE-подсистема;
  после фикса окно создаётся скрытым, IsWindowVisible=False, проверено на двух PID). Тест
  контракта: START → PID-файл (верный PID) + :8191 Listen + HTTP 200; STOP → 0 сирот (вкл.
  conhost) + порт свободен + PID-файл удалён. E2E реальными скриптами 4× (START→STOP→START→STOP).
  TIME_WAIT: после STOP осталось 4 TimeWait-сокета на :8191 — перезапуск START при них успешен
  (AddrInUse не всплыл); SO_REUSEADDR демон не получил (решение тимлида — сломал бы порт-лок на
  Windows). Независимая проверка тимлида: запуск командой START.bat:15 → Listen + HTTP 200 +
  MWH=0 + STOP.bat → 0 сирот/порт свободен/PID-файл удалён. Rust не менялся; усиление не
  применимо (точечный фикс скрипта). Наблюдение владельцу: START.bat:18 открывает браузер на
  :8191 (HTTP-заглушка 200 «чтобы браузер не висел») — за сессию в браузере владельца осталось
  3 тестовые вкладки; паритет C# браузер НЕ открывает (нативное окно Gui(), Dashboard.cs:624) —
  уместность открытия браузера в фазе 2 (UI будет GPUI-нативным, фазы 5–6) — решение владельца.
- Итерация 6 (2026-12-06): задача 2.4 — CI. Сабагент-автор (bddbe862): verify.ps1 GREEN
  (exit 0, 0 красных прогонов, red_streak 0): fmt/clippy/build/test (9/9 studio-cli)/ui-headless/
  selftest («ВСЁ OK»)/orphans/hex-gate PASS; size-gate SKIP ×2 (файлов промптов нет в workspace —
  залогировано, SKIP ≠ PASS). Создан .github/workflows/ci.yml с нуля (.github/ в репозитории не
  было): windows-latest, ветка master, fmt --check → clippy -D warnings → build --release →
  test --workspace; permissions contents:read + concurrency + workflow_dispatch; тулчейн через
  rustup образа runner + rust-toolchain.toml (без сторонних actions); предупреждение о Cargo.lock
  v4 в комментарии (долг «CI со старым тулчейном» — TODO). Независимая проверка тимлида:
  verify.ps1 перезапущен (GREEN exit 0) + ci.yml прочитан. Трактовка «CI зелёный» в DoD фазы 2 —
  локальный гейт verify.ps1 (remote нет; выносит владелец). Rust не менялся; усиление не
  применимо (автор ≈0.05 ч; артефакт создан, чинить нечего). Находка (не чинили — harness
  фиксирован): verify.ps1 ветка SKIP size-gate не инкрементирует счётчик пропусков (итог
  «пропущено 0» при двух SKIP) — долг в TODO.md.
- Итерация 7 (2026-12-06): задача 2.5 — размер exe. Сабагент-автор (5a3b373b): exe
  176 640 Б (172,5 КБ) → 163 328 Б (159,5 КБ), −7,5%. Применено в [profile.release]:
  panic="abort" (весь выигрыш; landing pads/таблицы раскрутки; безопасно — cargo test
  test-профилем, catch_unwind в crates 0) + strip=true (на msvc no-op — 0 байт, замерил;
  оставлен по цитате мастер-промта стр. 337). Отклонено: opt-level="z" (замер −2 048 Б,
  мастер-промт стр. 337 фиксирует "s"), crt-static (отложен ранее), lto/codegen-units (уже
  оптимальны). Численного бюджета exe в мастер-промте НЕТ (UNKNOWN U5; дословно стр. 337 —
  strip/opt-level="s"/LTO; предложение: perf-auditor фиксирует порог до фазы 4+). Запись —
  REPORT.md §10. Уточнение: size-gate verify.ps1 — гейт строк промптов (≤900/≤160), не размера
  exe; exe-размер в verify.ps1 не гейтится. Независимая проверка тимлида: exe-замер совпал +
  verify.ps1 перезапущен (GREEN exit 0) + REPORT §10 прочитан. Rust-код не менялся (только
  профиль); усиление не применимо (профиль оптимален в рамках задачи).
- Итерация 8 (2026-12-06): задача 2.6 — финальный гейт фазы 2. verify.ps1 зелёный
  3 прогонов подряд (exit 0 ×3, red_streak 0); cargo build 0/0 (clippy -D warnings + build
  PASS). DoD C.7 «2 Каркас» (мастер-промт стр. 607) — все применимые пункты закрыты
  (REPORT.md §11): build 0/0, портативный exe (2.2), verification_gate зелёные + SKIP
  залогированы, START/STOP (2.3), daemon жив (2.1), CI зелёный (2.4, локальный гейт), размер
  exe записан (2.5). SKIP ≠ PASS: пропуски size-gate ×2 + ui-headless 0 тестов залогированы
  явно, не засчитаны. Живое железо (GPUI-окно) — фазы 4–6. Фаза 2 «Каркас» закрыта. Усиление
  не применимо (гейт-задача, кода нет). На подтверждение владельцу: трактовка «CI зелёный».

## Что поручено ИИ и что проверено вручную (правило deliverables)

- ИИ: все файлы фазы 0; прогон verify.ps1 / hydrate.ps1; сборка; коммиты.
- Машиной (автоматически, не «на глаз»): cargo fmt/clippy/build/test, verify-гейт,
  hydrate-снапшот, hex-gate, счётчик красных прогонов — доказательства в `logs/verify.log`.
- Вручную владельцем: ничего на этом шаге не требуется; визуальная приёмка UI — с фазы 6.
- Независимое ревью (0.15): ещё не проведено — «готово» без него не объявляется
  (вердикт code-reviewer «готово» — обязательное условие слова «готово»).
