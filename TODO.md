# TODO — studio-rs (закрытое — исход сюда, не удалять молча)

> Перед новой функциональной задачей сверить `D:\AI\docs\TODO_PATH.md`: там порядок P0/P1,
> правила независимой приёмки и граница текущего UI WIP. Этот файл остаётся реестром долгов порта.

## Ближайшие шаги (итерация 0 → фаза 1)
- [x] 0.14 Официальный скилл gpui-kit: `npx skills add longbridge/gpui-kit` (локально,
      `DISABLE_TELEMETRY=1`) — выполнено 2026-12-05: `gpui-kit` + `gpui-kit-design-guides`
      в `.agents/skills/` (+ копия `.claude/skills/`), `skills-lock.json`; бан-паттерны чисто;
      SKILL.md прочитаны целиком; детали — REPORT.md §4.
- [x] 0.15 Независимое ревью фазы 0 (code-reviewer + rust-reviewer, свежий контекст) — ИСХОД: проведено (коммит `c5a28a3` «вердикты 0.15»); сверка — `docs/parity-map.md`; статус снят 12.12.2026 при сверке бэклога.
- [x] Установить C++ workload VS (link.exe + Windows SDK) — выполнено 2026-12-05:
      workload `NativeDesktop` (v18.12) + --includeRecommended → MSVC 14.52.37025
      (link.exe) + Win11 SDK 26100; probe build cargo exit 0; детали — REPORT.md §2.
- [x] Фаза 1: аудит 27 C#-файлов + index.html + recipes/workflows → parity-map — ИСХОД: аудит завершён (parity-map: все 8 аудиторов, 27 C# прочитаны); статус снят 12.12.2026.

- [x] 3.2 Песочница + BuildJob (studio-core) — выполнено 2026-12-06: sandbox.rs (InProject, Program.cs:216–225; три дословных сообщения parity-map:30–32) + build_job.rs (единая точка входа Program.cs:204–315; гейты песочницы/лицензий не дублируются); DoD-тест «отказ ДО JobQueue.Add» с двойником sink'а; 91 тестов studio-core, мутационная проверка ×3; verify GREEN. Отмечено в IMPLEMENTATION_PLAN (чекбокс 3.2 — тимлид при приёмке).
- [x] 3.3 Очередь (studio-queue) — выполнено 2026-12-06: атомарный queue.json + .bak (Queue.cs:80–84/115–138), error-card (106), id 8-hex (30), Auto не сериализуется, QueueOps bulk (лимит 500 — параметр, причины дословно), next_runnable дословно (157/162); 35 тестов, мутационные проверки; изолир. ревью a19aff13 (2 раунда) «готово». Детали — CHANGELOG/decisions.md.
- [x] 3.4 Настройки (studio-core) — выполнено 2026-12-06: settings.json (ВСЕ числа, включая доп. — DaemonPort/QueueBulkLimit/VramMutexGb/health_*×11), 10 производных путей дословно, дефолты Settings.cs:9–42, load без падений (карантин .corrupt, BUSY, BOM, stale-rewrite), атомарный save, Component::full_path (Recipes.cs:303–304); 22 теста (studio-core 113), мутации ×5; изолир. ревью 0c434c14 «готово». Детали — CHANGELOG/decisions.md.
- [x] 3.5 Проекты (studio-core) — выполнено 2026-12-06: реестр проектов (Project 12 полей дословно, seed 19–32 из Settings, resolve SelfTest.cs:438–441, мутации add/update/activate/delete с дословными сообщениями, валидация), корни, PromptPath (98–104, связь с 3.1 — резолв вызывающая сторона), 0 I/O в src (образец 3.2; диск — вызывающая сторона, RegistryLoad::Seed), Settings + project_name_max_len (60); +25 тестов (studio-core 138, workspace 182), мутации ×3; изолир. ревью 904dc190 «готово» (MINOR-2 исправлен тимлидом). Детали — CHANGELOG/decisions.md.
- [x] 3.6 Зелёные тесты + срез чек-листа — выполнено 2026-12-06: docs/selftest-checklist.md расширен на месте (аудит фазы 1 сохранён, 6bc3b3c): 125 проверок SelfTest.cs (601 строка) → covered 20 / deferred 100 / n/a 5; найдено 6 gap → закрыты 3 новыми тестами (#39/#86/#90+#106+#107+#109; test-only, продуктовый diff 0); мутации ×9 все краснели и откатаны; workspace 185 зелёный; verify GREEN; изолир. ревью d30996e8 «готово» (MINOR имя теста — исправлен тимлидом; README — строка индекса добавлена). Детали — CHANGELOG/decisions.md.
- [x] 3.7 CLI make — dry-run (studio-cli) — выполнено 2026-12-06: `make` order п.3 — parse → payload (24 ключа, порядок C#) → BuildJob → JobQueue::add (путь Enqueue, parity-map:62); коды 0/1/2 паритет; справка/«QUEUED»/sandbox-отказ дословно (Program.cs:1325/1422/244); 18 тестов (real temp, моков нет), мутации ×3; изолир. ревью 98abe27c «готово» (свой E2E бинарника); MINOR-1 (flake) + MINOR-3 (BOM) — тимлид. Interim до фазы 7 (прямая запись queue.json) — decisions.md; гонка+degraded — known-bugs. Детали — CHANGELOG/REPORT §17.

- [x] 5 (п.4 order_of_work, DoD C.7 «5 Стилевой файл») studio-theme — выполнено 2026-12-06: zero-deps крейт — токены (theme/pixel.json + tokens.rs-зеркало с якорями), 17 шаблонов (порядок :188), пиксельные примитивы (Bayer 4×4 стандартная, outline_1px 4-соседство, sprite_shade свет/тень, integer_scale/nearest анти-слоп), WCAG 2.1 контраст (мин 3.28 = спека :592), showcase headless (17 per-template + 3 агрегатных); 70 тестов зелёные; мутации ×4 краснели/откачены; изолир. ревью 27870c5a «готово» (независимый пересчёт контраста, Bayer вручную, 9 значений построчно). gpui не подключён на уровне workspace → showcase headless; визуал+ui-qa — фаза 6. Детали — CHANGELOG/decisions.md.

- [x] 4 (п.5 order_of_work, DoD C.7 «4 Движки» — медиа-часть) studio-media — выполнено 2026-12-06/08: адаптеры движков (ComfyClient /prompt+WS-прогресс, LlmClient Ollama /api/chat, TTS-сборка tts_say/tts_prep, рукописный HTTP/1.1+WS поверх TcpStream, свои SHA-1/base64) + VRAM-мьютекс (Semaphore(1), порог 14.4 из конфига, Guard/Busy дословно); MediaConfig — C#-хардкоды с якорями; plan.rs — шов BuildJob (EngineSink/RunItem документированы); 47 тестов (свой харнесс, моков нет), мутации ×5; изолир. ревью 0b9328e1 «НЕ ГОТОВО» → MAJOR-1 исправлен (unload без ct + регресс-тест tests/llm.rs:373–398) → 47/47 + ре-верификация «ГОТОВО» 08.12; MINOR-1/2 приняты с пометкой (decisions/known-bugs). Живое железо — SKIP «отложено до cutover» (ПРОМПТ:620); watchdog/сироты — studio-proc. Детали — CHANGELOG/decisions.md/REPORT §19.
- [x] 4 (п.5 order_of_work, DoD C.7 «4 Движки» — proc-часть) studio-proc — выполнено 2026-12-08: Job Object (KILL_ON_JOB_CLOSE всегда + лимиты из конфига), менеджер процессов (CreateProcessW CREATE_SUSPENDED → привязка → ResumeThread, 0 сирот), PID-файлы с защитой протухшего PID (сверка имени образа, kill чужих запрещён), watchdog (stall/max_runtime → останов + отчёт JSON Lines), детект портов 8188/11434/8190 (Get-NetTCPConnection), инвентаризация (Get-CimInstance + RAM K32GetProcessMemoryInfo + VRAM nvidia-smi), классификация 11 ролей (паритет Procs.cs); все числа из settings.json; 66 тестов (реальные дети cmd/ping + .bat с внуком, моков нет), мутации ×5 краснели/откачены; изолир. ревью aa56607d «ГОТОВО» (BLOCKER/MAJOR/MINOR 0, NIT 1, ИНФО 3); находка Settings::load (= паритет C#) → follow-up. Крейт-библиотека, не подключён к cli/демону (фаза 7). Детали — CHANGELOG/decisions.md/REPORT §20.
- [x] 6.0b (slice фазы 7.1, пререквизит фазы 6) studio-api::read — выполнено 2026-12-08: in-process read-фасад (снимок очереди/рецептов/настроек/проектов под UI-вкладки «Очередь»/«Создать»/«Настройки»; граница ui → core+theme+api); enqueue только через BuildJob (дословный паритет C# Enqueue Program.cs:186–197); restore — builder queue.load; НЕТ start/pause/resume/stop (правило 4); Serialize-only; очередь только через JobQueue API; 16 тестов (real temp AiRoot, моков нет), мутации ×3; изолир. ревью 3b13d5ef «ГОТОВО» (MINOR-1 = ложная тревога — load_registry снимает BOM сам, projects.rs:203; регресс-тест projects_bom_stripped_reads_registry добавлен тимлидом). Детали — CHANGELOG/decisions.md/REPORT §21.
- [x] 7.2 (фаза 7 «API и мосты», HTTP-ядро) studio-api::http — выполнено 2026-12-08: рукописный HTTP/1.1 сервер (D-P7-1, без hyper — фолбэк не потребовался), bind 127.0.0.1 из Settings.daemon_port, порт-лок, персистентный демон, thread-per-connection, парсинг с лимитами из конфига (413/431/400/501, smuggling, bounded read_line), Origin-гейт строже C#, таймауты, keep-alive, маршрутизация + 405-whitelist, тело POST → Map для ReadFacade::enqueue; cross-crate studio-core/settings.rs +5 полей (D-P7-8); 58 тестов (42 http), мутации ×3+×5+×2; изолир. ревью c4f7f466 «ГОТОВО» (MINOR-1/2 закрыты добивкой 549ac5d9, MINOR-3/NIT-1 отложены). Детали — CHANGELOG/decisions.md/REPORT §22.

## Известные долги (не забыть)
- [x] Воркер очереди, первый срез — выполнено 10.12.2026, закоммичено 12.12.2026 (status-gate):
      для закоммиченного): `studio-api::worker` — claim → `VramMutex` →
      `EngineSink` → done(files)/error; `studio-queue::mark_done_files`; 4 теста; verify GREEN.
- [x] UIX-спецификация окна — выполнена 10.12.2026, закоммичена 12.12.2026: `docs/UIX.md` — задача и объекты, каркас
      sidebar + master–detail, шкала 2/4/8/12/16/24/32, шесть экранов с каркасами, состояния,
      клавиатура, чек-лист. Найдено 8 дефектов текущего окна (верхние вкладки, равные плитки,
      нет статус-строки, нет master–detail, нет пустых/загрузочных/ошибочных состояний, нет
      клавиатуры, сводка в 3 строки, шаблоны `studio-theme` не применены).
- [x] Перестройка окна по `docs/UIX.md` — выполнена 10.12.2026, закоммичена 12.12.2026: навигация
      слева вместо вкладок, статус-строка, инспектор, палитра Ctrl+K, «Хочу» (CRUD в
      `app/wishlist.json`), пиксельный логотип и иконки, шкала 2/4/8/12/16/24/32;
      36 headless-тестов, проверка 375/768/1280.
      Дизайн v6 (12.12.2026): палитра tessl+rust в токены, PillSwitch, кнопки
      рейла/инспектора, fuzzy-палитра, Ctrl+Enter, дизер-прогресс+steps очереди,
      большая кнопка Создать, группы Настроек, `DESIGN.md`; 40 headless-тестов.
      Сделано после: жёсткое ревью среза v6 (Major дизер-бар + клавиатурный
      путь кнопок), фильтр групп + роуминг очереди ↑↓/Home/End (+двойной клик
      в инспектор строки), правка настроек 6.4b (2 поля: `default_count`,
      `rewrite_mode`), превью картинок результатов (loading/fallback у `img`),
      живой health инъекцией через cli-refresher, вердикт «Сравнить» по
      семантике C# Reviews.cs. Осталось проверить: полный Tab-проход по
      разделам. Скелетоны для синхронных экранов неприменимы (фасад синхронный;
      единственная async-загрузка — сами `img`, у них loading-фолбэк).
- [x] Воркер, остаток (a)–(f) закрыты 12.12.2026 (см. CHANGELOG; эндпоинт ▶ — только владелец, правило 4): (a) реальный `EngineSink` на адаптерах studio-media (Comfy/TTS/Ollama +
      `vram_actions` перед движком); (b) эндпоинт ▶ и цикл демона (только владелец, правило 4);
      (c) телеметрия `app\runs\*.json` (фаза 8); (d) перечитывание входных файлов при ▶
      (Program.cs:378); (e) повтор сбоя по `Telemetry.Kind`; (f) прогресс в очередь закрыт 12.12.2026: expectedSec/startsInSec/leftSec/тоталы по истории (Eta.PerVariant) + Live percent/stage/total/quietSec от sink-колбэка (MCP показывает общий процент). (a)–(f) закрыты (см. CHANGELOG).
- [ ] Полный selftest: порт SelfTest.cs 55 КБ (parity 8) — секции 0–5 на настоящем коде есть (сверка 12.12.2026); осталось: домен Film/Lesson-исполнение (CondenseDoc/UserMessage/ProjectFiles/Parse/DemoLines/Props портированы 12.12.2026; Refine3D портирован). Шапка `selftest.rs` актуализирована 12.12.2026 (SKIP — только окружение).
- [x] START.bat: демон `--no-window` (фаза 2) — выполнено 2026-12-06 (задачи 2.1+2.3): демон слушает :8191; START/STOP проверены end-to-end (:8191 Listen + HTTP 200 + 0 сирот).
- [ ] Nursery-линты clippy: отдельная lint-задача (инж. стандарт 4).
- [x] Пиксельные headless-диффы gpui-kit: проверено (фаза 0, по докам скилла) — API
      растеризации/пиксель-диффов нет; headless-тесты = семантические утверждения
      (state/focus/bounds/AccessKit). Требование снято (инж. стандарт 5); запись — REPORT.md §5.
- ~~Гейт cargo-deny в verify.ps1 (инж. стандарт 4)~~ — закрыто сверкой 12.12.2026: гейт включён (deny.toml + verify.ps1 deny-gate).
      (внешних зависимостей ноль); включить ДО первой внешней зависимости (фаза 3+, gpui и т.п.)
      — находка rust-reviewer 0.15.
      → ТРИГЕРНУТ 06.12.2026 задачей 3.1: studio-core получил первые ВНЕШНИЕ зависимости
      (json5, regex, serde, serde_json, indexmap, thiserror). cargo-deny не установлен,
      verify.ps1 НЕ менялся (харнес — зона тимлида); решение тимлида: установить + гейт до
      мержа 3.1 или записать в docs/deferred.md.
- [ ] CI с закреплённым старым тулчейном: проверить чтение Cargo.lock v4 (cargo ≤ 1.83 не
      читают v4; REPORT.md U4) — находка rust-reviewer 0.15.
- [ ] License проекта (MIT OR Apache-2.0 — гипотеза): решение владельца на фазе 10.
- [x] `docs/deferred.md` — создан и в репозитории; статус снят 12.12.2026 (создавать при первой эскалации — файл на месте).
- [ ] Порт 8190 → 8191 cutover (после заморозки C#-приложения).
- [x] START.bat:18 (браузер на :8191) — ИСХОД 12.12.2026: браузер заменён запуском нативного `aistudio-rs-ui.exe` (решение владельца 2026-12-06); живой smoke окна — за владельцем.
- [x] verify.ps1: ветка SKIP size-gate не инкрементировала счётчик пропусков (находка задачи 2.4) — закрыто 2026-12-06: фикс `$skip++` в ветке SKIP, коммит 66fff0d (указание владельца 06.12); итог больше не занижает SKIP.
- [ ] Числовой бюджет размера exe: в RUST-STUDIO-ПРОМПТ.md числового порога нет (UNKNOWN U5, REPORT.md §10.3); зафиксировать порог числом (perf-auditor) до фазы 4+ — с GPUI размер exe резко вырастет.
- [x] 3.2 deferred scope (studio-core) — закрыто сверкой 12.12.2026 (a–d на настоящем коде): (a) mesh чистые проверки портированы 12.12.2026 (detail/sizeCm/rawMesh/refine/idea-from-filename над ctx-фактами, тесты build_job); (b) FsFacts/FileTexts подключены к реальному диску (DiskFacts/DiskTexts в read.rs и make.rs; сверка 12.12.2026); (c) ApplyVoice закрыт на фасаде (read.rs apply_voice + тест enqueue_apply_voice_switches_and_refuses_unknown; сверка 12.12.2026); (d) Plugins.Append+Check закрыты (обход папок, ClassTypes графов, битый object_info; MinVram в append-пути фасада не обвиняет — GPU за границей api→proc; сверка 12.12.2026).
- [ ] 3.3 deferred (studio-queue): owner-loop — ops очереди есть (start/pause/move/remove/clear в queue.rs и фасаде; сверка 12.12.2026), осталось подключение цикла ▶ к воркеру (только владелец), перечитывание входных файлов при ▶ (Program.cs:378), закрепление projectId (Queue.cs:90); bulk voice для film закрыт 12.12.2026 (SetVoice на фасаде: проверка голоса/рецепта, per-item правила, пересборка Job не-film); обработка Err(add) после push в память (нет API отката; C# проглатывает save-ошибки — decisions.md); queue_bulk_limit подключён из settings в фасаде (bulk_limit; сверка 12.12.2026).
- [ ] 3.4 deferred (studio-core → потребители): подключить доп. числа — studio-cli DAEMON_PORT const (main.rs:35) → settings.daemon_port; studio-queue bulk limit → settings.queue_bulk_limit (owner-loop); CLI-стартап ОБЯЗАН вызывать Settings::ensure_dirs (иначе logs/runs не создаются — отклонение (2)); ключи settings.json владельца сверх снимка (UNKNOWN — REPORT §14; снимок 06.12.2026); Component::size_mb — вызывающая сторона (I/O-граница).
- [ ] 3.5 deferred (studio-core → потребители): запись реестра на диск — мутации атомарно .tmp→.bak (вызывающая сторона CLI/api; RegistryLoad::Seed флаг; схема 3.3/3.4); чтение projects.json при стартапе (CLI); резолв PromptPath в потоке Enqueue (паттерн Program.cs:1269–1271: Resolve → PromptPath → ReadAllText — owner-loop/фаза 7); follow-up: Unicode-фолдинг find (ревью 904dc190 MINOR-3: resolve-темы Unicode-lowercase, find — ASCII; C# OrdinalIgnoreCase нашёл бы «ОБЩИЙ»→«Общий» через Find/Activate, Rust — NotFound; направление безопасное, id ASCII-слаги); char.IsLetterOrDigit против is_alphanumeric — исчерпывающее Unicode-равенство не проверено; UNC IsPathRooted — не тестировался на реальном UNC (поведение совпадает). Seed `projects.json` при старте демона и Unicode-find закрыты 12.12.2026 (`daemon::seed_projects_file`; `projects::find` — `to_lowercase` с обеих сторон, тест «ОБЩИЙ»).
- [ ] 3.6 deferred: NIT #88 — ЗАКРЫТ 12.12.2026 (отдельный ассерт !Auto на Auto=true элементе в `start_group_unpauses_and_pause_all_clears_auto`; раньше ассерт был вакуумен — обе задачи добавлялись с auto=false); per-check строки owner-loop (#99–105 — добавить при порте Start/Pause/Move/TryClaim); Расширение фазы 3 (Lesson/Film — IMPLEMENTATION_PLAN.md:205–216; Reviews/Keep/Gallery/Dict/Voices/Telemetry/Lab/Refine3D/GraphUi портированы 12.12.2026) — планировать ПОСЛЕ панели владельца (7 вопросов, RESEARCH-MEDIA §7) или влить в фазы 6/7/8; полный порт SelfTest.cs — фаза 8.
- [x] 3.7 deferred (studio-cli → фаза 7) — HTTP-путь и follow сделаны в 7.4 (08.12.2026): `make` → `POST /api/run` живому демону (прямая запись queue.json убрана, гонка Load+Add снята); `--wait` → follow-цикл `/api/queue` 2 с с сообщениями parity-map:60 (WAITING/PAUSED/FILE/ERROR задачу убрали/окно закрылось). Остаток: STAGE/PROGRESS (нужен воркер очереди — G8), отмена Ctrl+C → exit 130 «CANCELLED» (в std нет обработчика сигналов), восстановление projects.json/object_info при degraded — known-bugs. Очистка temp-каталогов Env — MINOR-1 (суффикс nanos добавлен). BOM-strip recipes.json + --prompt-file сделаны (MINOR-3, parity Recipes.cs:82).
- [x] 7.2 deferred (08.12.2026): follow-up ревью HTTP-ядра MINOR-3/NIT-1 закрыты 12.12.2026 (дубль Host → 400, ведущие нули Content-Length → 400; тесты request.rs). Статус снят 12.12.2026.
- [ ] 7.5 deferred (08.12.2026): `free_pc` — единственный из 13 паритет-инструментов MCP без порта (нужен action-путь владельца); остальные 12 портированы (`voices_*`/`dict_add`/`tts_prepare` — с доменами; `pc_health`/`whats_running`/`recent_files`/`review_create`/`review_result` — 12.12.2026 поверх доменов); `queue_status` без процента/этапа/остатка (`leftSec`/`startsInSec`) — это поля движкового воркера (G8), строка — статус/тема/файлы/шаги; MCP-e2e в гейт 7.7 (`initialize` + `tools/call` с `text_file` вне песочницы → isError) — отдельная задача. Список tools в `harness/e2e-phase7.ps1` сверен с реестром (14 инструментов, verify e2e PASS 12.12.2026).
- [ ] 7.6 deferred (08.12.2026): длинный ход ACP (ВАРИАНТ 2 — ход живёт до конца задачи с
      потоком статусов через `session/update`) — в baseline ВАРИАНТ 1 (`end_turn` сразу после
      постановки), потому что ▶ у владельца (правило 4); `session/request_permission`
      (allow_once/allow_always/reject_once/reject_always) — задача 7.9 (политика ask/never/deny
      + аудит); ACP v2 (Preview, не frozen) — по решению владельца; `session/load`
      (`loadSession: false`) — нужен persistent-снимок сессий, сейчас сессии живут в процессе;
      ACP-e2e живым хостом (Orca v1 / Zed) — железо владельца, иначе SKIP;       ACP-e2e в гейт 7.7
      (`initialize` + `session/new` + `session/prompt`) — СДЕЛАНО в 7.7 (`harness/e2e-phase7.ps1`).
- [ ] 6.0 deferred (08.12.2026): бинарник окна есть (studio-ui bin `aistudio-rs-ui`, ветка Ui в main.rs; сверка 12.12.2026) —
      остаётся только живое окно —
      проверка — headless-тест + `ui-headless`. Живое окно, 375/768/1280 × dark/light, контраст и
      вердикт ui-qa — задача 6.5. Reduced-motion (AnimationsEnabled) и анимации `pixel-motion` — 6.5.
      Tab-фокус (FocusView) и стрелки/Home/End — там же; сейчас клики мышью. Пин gpui-kit `=0.11.0`
      — снять, когда `str::trim_prefix` стабилизируют (rust-lang #142312). `test-support` в обычной
      зависимости (`studio-ui`) — пересмотреть после появления release-бинарника (D-P6-2).
- [ ] 7.10 deferred (08.12.2026): скилл `studio-access` — описание, а не проверка: смоук
      «новый клиент реально подключился» (живой хост Orca v1/Zed и внешний MCP-клиент) требует
      железа/установки владельца — SKIP, SKIP ≠ PASS. Пример `.mcp.json` в скилле указывает на
      `aistudio-rs.exe`; живой корень `D:\AI\.mcp.json` до cutover запускает C#-exe — это
      осознанно, переключение — вместе с cutover (TODO `Порт 8190 → 8191`). Своего `AGENTS.md`
      у внешних клиентов ещё нет — чек-лист скилла; таблицу `docs/agent/README.md` правит
      владелец при реальном подключении новой нейронки.
- [ ] 7.9 deferred (08.12.2026): уведомление владельцу о срабатывании watchdog — только строка
      `logs/incidents.jsonl`: тост/пуш в UI — фаза 6 (сейчас владелец видит инцидент файлом);
      канал вопросов для MCP и HTTP — нет запроса сервер → клиент, поэтому политика `ask` там
      работает как `never` (MCP elicitation — волна 2; HTTP мог бы спросить разве что панель
      владельца, но её показ — фаза 6); решения `allow_always` живут в памяти СЕССИИ — перезапуск
      агента/демона их забывает (персистентных правил разрешений нет); watchdog живёт в процессе:
      перезапуск студии обнуляет окно (осознанно: онлайн-защита от петли, а не счётчик за всё время);
      ACP `session/request_permission` без капабилити-флага в `initialize` (ACP v1 не имеет такого
      флага) — клиент обязан ответить; `session/cancel` во время ожидания разрешения не прерывает
      ожидание (кап 120 с); запись журналов best-effort — ошибки диска не видны наружу.
- [ ] 7.8 deferred (08.12.2026): полный `verify` через MCP-инструмент не гоняется в e2e-гейте:
      `verify.ps1` запустил бы `cargo test`, а тест моста снова позвал бы verify — рекурсия; проверка
      — юнит-тесты на пластиковом харнесе + живой smoke (снимок, `verify OK (fmt)`, чужой гейт,
      лок двумя прогонами). Полный прогон через MCP — вручную, по решению владельца; MCP-tool
      `verify` в гейт 7.7 (было отложено) — НЕ добавлять без разрыва рекурсии.
- [ ] 7.7 deferred (08.12.2026): e2e с ЖИВЫМИ движками (ComfyUI/TTS/Blender) — SKIP: генерация
      только через очередь + ▶ владельца (правило 4), железо владельца; живой ACP-хост (Orca v1 /
      Zed) — SKIP с причиной (SKIP ≠ PASS); MCP-tool `verify` (задача 7.8) в e2e-гейт — когда 7.8
      будет сделана; e2e фазы 6 (UI) — отдельный гейт.
- [ ] 7.4 deferred (08.12.2026): Ctrl+C в `--wait` закрыт 12.12.2026 (SetConsoleCtrlHandler через windows-sys: отмена через API + «CANCELLED» + exit 130, тест wait_ctrl_c_handler_cancels_task); `ps` → `/api/services` + `/api/health` есть (эндпоинты в endpoints.rs; снимок — cli-refresher поверх studio-proc; сверка 12.12.2026); Seed `projects.json` на диск при старте демона — ЗАКРЫТ 12.12.2026 в `daemon::prepare` (фасад 6.0b по-прежнему read-only); автозапуск демона из CLI пишет stdout в null — лог старта виден только при ручном `--no-window`.
- [ ] studio-theme deferred: gpui-kit подключён в workspace (gpui-kit =0.11.0; сверка 12.12.2026); ui-qa гейт на showcase (живое окно 375/768/1280 × dark/light) — после подключения gpui (фаза 6); ASSUMPTIONS подтвердить владельцу/фазе 6: skeleton=Pending (templates.rs:352), автоскрытие тоста (templates.rs:220), mapping кнопки «белый/графитовый» (templates.rs:169), outline 4-соседство (pixel.rs:190); NIT-1: prose-поля `dither.impl`/`contrast.note` закрыты тестом `pixel_json_prose_fields_present` (12.12.2026); рантайм-консумпция pixel.json — workspace-решение (serde_json), не блок фазы 5.
- [ ] studio-media deferred: живые подключения движков + VRAM-замеры на живом железе — отложено до cutover (ПРОМПТ:620, правило 2); EnsureStartedAsync/подъём движков — волна studio-proc (C.7 «4 Движки») + daemon-режим (фаза 7); E2E-генерация через очередь — волна studio-queue/api; plan()←BuiltJob — шов не построен (plan.rs документирует EngineSink+RunItem); idle-line таймаут llm.chat (60 с между NDJSON-строками) — дыра покрытия; порядок WS-кадров живого ComfyUI — неизвестен (эталон модель C#); вынос MediaConfig в settings.json — UNKNOWN (владелец/тимлид); криптостойкость random_key (nanos^pid LCG) — UNKNOWN (нужен ли rand); коллизии put_input при конкурентных копированиях — UNKNOWN; независимая реализация accept-key в WS-харнессе — будущее (щит сейчас: RFC-векторы, known-bugs [Open]).
- [ ] studio-proc deferred: находка Settings::load (studio-core стирает неизвестные Proc*-ключи settings.json при перезаписи; = паритет C# — ревьюер aa56607d) — cross-crate follow-up: решение «core сохраняет неизвестные поля» = осознанное расхождение от C#-паритета (decisions 08.12); NIT-1 sys.rs run_tool taskkill — ЗАКРЫТО 12.12.2026: ключ `KillTreeRunTimeoutSec` (дефолт 30 с), проброшен во все вызовы `kill_tree`; health/VRAM-мониторинг (parity-map:103/:145) — раздел proc/media в фазе 6 (точки интеграции: nvidia::gpu_summary, ports::detect_ports, пороги health_* в Settings); подключение крейта к cli/демону + daemon-режим — фаза 7 (daemon_port в ProcConfig — поллинг START.bat); реальный ComfyUI/Ollama/Blender в инвентаризации — SKIP до cutover (правило 2, ПРОМПТ:620).
- [ ] 6.0b deferred (studio-api → фазы 6.3/7): cancel/hold/bulk есть в queue.rs и фасаде (сверка 12.12.2026); остаток — форма snapshot/ETA и политика auto (ниже); форма snapshot / position 1-based — подтвердить с ui-qa (6.3); числовой ETA — порт Telemetry (parity-map:117, фаза 6/8); Seed projects.json на диск — поведение старта приложения (6.1 shell / daemon фаза 7); переход CLI make → api/run сделан в 7.4 (HTTP к живому демону; сверка 12.12.2026); политика auto для UI-постановки («всё ждёт ▶» vs паритет C# auto=true) — вопрос владельца (6.3); NIT-2 дубль now_iso с studio-queue — унификация фаза 7.
- [x] 6.4b — выполнено, закоммичено 12.12.2026: правка настроек из окна — только `default_count` и `rewrite_mode` через фасад (`update_default_count`/`update_rewrite_mode`: валидация ядра `validate_editable` → атомарный `Settings::save` → память; негативные тесты «память и диск не тронуты»); живой health — инъекцией снимка от cli-refresher поверх studio-proc в фасад (api→proc сохранён, decisions 08.12), индикаторы по порогам `health_*` (Health.cs дословно). Остаток: правка прочих полей (пути/порты/URL) — отдельное решение (производные пути и занятый порт демона; см. settings.rs UI).
- [ ] Очередь: двойной клик по строке открывает инспектор строки (реализовано для узкого окна листом; широкое — инспектор виден в каркасе). Полный Tab-проход по разделам — проверить отдельно (таб-остановки есть у вкладок/темы/кнопок; инпуты — нативные).
- [ ] 6.5b-motion deferred (studio-ui, срез 6.5): reduced-motion (Windows `AnimationsEnabled` + внутренний переключатель; при reduced — без пружин, мгновенные состояния; дизер-переходы без нарастания — скилл `pixel-motion`). Открытые вопросы (НЕ решать в одиночку): (1) чтение `HKCU\Software\Microsoft\Accessibility\AnimationsEnabled` не ложится в границу ui → core+theme+api (нет registry-доступа в core/theme/api; ветки: `windows`-крейт с registry-фичами vs метод фасада vs exposition через studio-proc) — архитектурное решение; (2) местоположение внутреннего переключателя (шапка vs «Настройки» — 6.4 сделал её read-only); (3) механизм пока без потребителя: пружин/анимаций в UI нет (правило 5 — анимации только после выбора владельца досборки `pixel-motion`), флаг ни на что не влияет. Триггер возврата: появление первой анимации/пружины в UI ИЛИ решение владельца о местоположении переключателя. Системный флаг уже проведён через фасад в лоадер (12.12.2026, `animations_enabled`; verify GREEN) — остались переключатель и сами анимации.
- [x] 7.2 deferred (studio-api::http → 7.3/7.4) — закрыто 12.12.2026 (MINOR-3/NIT-1 в request.rs; query_param в endpoints.rs; PID-лок/retry/эндпоинты 7.3–7.4 — в коммитах): MINOR-3/NIT-1 закрыты 12.12.2026 (дубль Host и ведущие нули Content-Length → 400, тесты request.rs); query-строка в Request::query() СЫРАЯ — параметры ?path=/?w=1 разбирать в хендлерах 7.3 (или хелпер); PID-лок (файл harness\service.pid) — СДЕЛАНО в 7.4 (daemon.rs, контракт START/STOP); serve() завершается на первой ошибке accept (server.rs:106) — в 7.4 обёрнуто retry-циклом клиента (daemon.rs::run); GET вне /api/ → 404 (в C# index.html — G4, веб-UI в Rust нет); эндпоинты /api/run+/api/state+/api/queue/bulk+/api/bye — 7.3 (ядро готово, Router).
