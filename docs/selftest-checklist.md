# SelfTest — чек-лист проверок (порт C# `SelfTest.cs`)

Источник: `D:\AI\app\src\SelfTest.cs` (55 КБ, 601 строка). Аудит: read-only сабагент,
2026-12-05, фаза 1 (реверс-инжиниринг). Якоря 497 / 121 / 266 / 43–46 сверены с диском
точечно (команда тимлида) — совпадают. Сверено с диском повторно в задаче 3.6 (2026-12-06):
601 строка, 125 проверок — совпадает. Срез статусов покрытия — «Задача 3.6 — статусы
покрытия» ниже; полный порт SelfTest.cs — фаза 8.

**Семантика команды** (`SelfTest.cs:7–11, 106–113`): `aistudio selftest [--full]` —
11 доменных тестов во временных папках, затем пробы окружения (программы, рецепты,
плагины, песочница, Ollama, диск, GPU); при `--full` проверочные генерации только
СТАВЯТСЯ в очередь (группа `_selftest`, ждут ▶ владельца — решение 19.10.2026).
Отчёт — консоль + `app\logs\selftest.md`; возврат 0/1.

**Итог: 125 проверок.** По модулям Rust: studio-core ≈ 110 · studio-cli ≈ 13 ·
studio-media = 2 напрямую (nvidia-smi №15, props Remotion №125; реальные движки — строка 17).
По типам: unit (телеметрия, графы 3D) · integration (temp-папки) · headless (пробы
окружения) · e2e (`--full`).

**Без живого железа** портируются сейчас: №28–116 (всё в temp-папках).
**Требуют живого железа/сервисов — отложить до cutover (SKIP с причиной):** №8 (Remotion),
№12–13 (Ollama), №15 (nvidia-smi), №16–17 (генерации через ComfyUI/Blender/TTS/film);
existence-пробы №1–7 формально headless, но смысл только с установленными движками.
(Группировки выше — план фазы 1; фактические статусы задачи 3.6 — см. раздел
«Задача 3.6 — статусы покрытия».)

## Задача 3.6 — статусы покрытия (2026-12-06)

Срез всех 125 проверок → статус. Принцип среза: фаза 3 = 6 областей зелёные (DoD C.7 «3 Ядро»)
+ gap-тесты дописаны; **полный порт SelfTest.cs — фаза 8** (TODO.md «Полный selftest»;
parity-map:19, 94). Статусы:

- **covered** — есть Rust-тест (имя + файл крейта);
- **deferred** — фаза 8 (полный порт SelfTest) или другая фаза + причина;
- **n/a** — вне области Rust-ядра (живые сервисы/железо, Windows-процессы) + причина;
- **gap\*** — должна была быть покрыта, теста не было → gap закрыт в 3.6 (тест дописан,
  тривиальный и безопасный; проверен мутацией — «сломал код — тест покраснел»).

### Сводные счётчики

| Статус | Кол-во | Примечание |
|---|---|---|
| covered | 20 | из них 6 — gap\*, закрыты в 3.6 |
| deferred | 100 | фаза 8 / «Расширение фазы 3» / owner-loop (3.3 deferred) |
| n/a | 5 | живые сервисы/железо/Windows-процессы — SKIP до cutover |
| **Итого** | **125** | |

> **Сверка 12.12.2026 (волны 4–5): счётчики и статусы ниже — срез 06.12.2026, устарели против диска.** Секция 0 selftest доведена до полного C#-реестра: FilmTest (#112–116), Lesson #117–125, KeepTest (#48–60), RefineTest, N6×3, telemetry (#18–27) и review (#61–84) исполняются на настоящем коде (`crates/studio-cli/src/selftest.rs`, строки дословно C#). Пересчёт covered/deferred по всем 125 — следующей актуализацией чек-листа; до неё таблицы ниже читать как историю среза 3.6, а не текущее покрытие. Живой остаток вне покрытия: `--full` e2e с движками — только владелец (▶).

| Область | Проверок | covered | deferred | n/a | gap\* |
|---|---|---|---|---|---|
| recipes (#9, #10, #33–47) | 17 | 3 | 14 | 0 | 1 (#39) |
| queue (#85–90, #97–111) | 21 | 13 | 8 | 0 | 5 (#86, #90, #106, #107, #109) |
| sandbox (#11, #28–32) | 6 | 0 | 6 | 0 | 0 |
| licenses | 0 | — | — | — | область закрыта Rust-тестами (проверок SelfTest нет) |
| settings | 0 | — | — | — | область закрыта Rust-тестами (проверок SelfTest нет) |
| projects (#91–96) | 6 | 4 | 2 | 0 | 0 |
| прочие (#1–8, #12–27, #48–84, #112–125) | 75 | 0 | 70 | 5 | 0 |
| **Итого** | **125** | **20** | **100** | **5** | **6** |

### recipes — #9, #10, #33–47 (17 проверок)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 9 | каждый рецепт: графы, промпты, файлы моделей (Plugins.Check) | deferred | Plugins.Check — I/O (файлы, object_info, GPU); TODO.md «3.2 deferred (d)»; полный порт — фаза 8 |
| 10 | плагины читаются (Plugins.Broken пуст) | covered | plugins.rs: broken_json_is_rejection, no_key_rejected, key_must_match_folder, key_must_be_free, version_required, check_order_matches_csharp, valid_manifest_accepted; load.rs: broken_item_skipped_others_load. Plugins.Append (обход папок) — deferred (TODO.md «3.2 deferred (d)») |
| 33 | рецепт 3D: уровни, граф или скрипт Blender | covered | load.rs: real_recipe_3d_levels_and_set (уровни реального снимка); recipe.rs: mesh_level_defaults_match_csharp, camel_case_fields_parse (поля workflow/postScript). Existence файлов — см. #9 (deferred) |
| 34–38 | по уровню: DecimateMesh/BakeNormal/LoadImage/Remesh — обход графа | deferred | обход графа реального рецепта — полный порт SelfTest (фаза 8). Механизм патча покрыт: workflow_patch.rs (20 тестов: set_by_title, set_image, coerce, ветки ошибок) |
| 39 | уровень по умолчанию (Job.Level) | gap\* | build_job.rs: detail_level_selection_matches_csharp (новый в 3.6; Program.cs:231 / SelfTest.cs:185). Мутация: снят guard contains_key — тест покраснел |
| 40–47 | RefineTest: промпт, концепт, сырой меш, советы по отчёту | deferred | Refine3D не портирован (IMPLEMENTATION_PLAN.md:205–216 «Расширение фазы 3»; TODO.md «3.2 deferred (a)» — mesh refine); фаза 8 |

### queue — #85–90, #97–111 (21 проверка)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 85 | массовая смена голоса: изменено 1, отказов 4 | covered | ops.rs: voice_sets_payload_voice_id; queue.rs: edit_verbatim_reasons (done/running/нет такой задачи); ops.rs: pause_unpause_only_unstarted. Правила film SetVoice (QueueOps.cs:59–62 «голос уже начитан») — deferred (TODO.md «3.3 deferred») |
| 86 | голос записан только в целевую задачу | gap\* | ops.rs: voice_applies_only_to_listed_ids (новый в 3.6; SelfTest.cs:421). Мутация: bulk по всем id — тест покраснел |
| 87 | несуществующий голос отклонён | deferred | валидация по библиотеке голосов (QueueOps.cs:31–33 Voices.Find) — библиотека не портирована (IMPLEMENTATION_PLAN.md:205–216); фаза 8 |
| 88 | пауза bulk: изменено 2, status=paused, !Auto | covered | ops.rs: pause_unpause_only_unstarted, pause_already_paused_returns_reason. !Auto — проставляется в коде (ops.rs:76; set_hold — queue.rs:451), отдельного ассерта нет (NIT — рекомендация в отчёте 3.6) |
| 89 | снятие паузы → waiting, без ▶ не стартует | covered | ops.rs: unpause_not_paused_returns_reason; queue.rs: next_runnable_no_start_no_auto_returns_none |
| 90 | голос пережил перезапуск | gap\* | queue.rs: restart_preserves_count_group_steps_and_voice (новый в 3.6; SelfTest.cs:429). Мутация: payload → Null в from_json (item.rs) — покраснел на voice-ассерте |
| 97 | пакетные задачи не стартуют без ▶ | covered | queue.rs: next_runnable_no_start_no_auto_returns_none (SelfTest.cs:471) |
| 98 | одиночная (auto) стартует сразу | covered | queue.rs: next_runnable_auto_waiting_returns_some_without_start (Queue.cs:162) |
| 99–104 | ▶ группы B; ⏸ группы; ▶ всех по порядку; «следующей»; ↓; ⏸ карточки | deferred | owner-loop не портирован: Start/Pause(group)/Move/PauseItem (parity-map:13 TODO; TODO.md «3.3 deferred» — owner-loop, ▶ только владелец); фазы 4/7 |
| 105 | TryClaim — гонка | deferred | TryClaim — owner-loop (TODO.md «3.3 deferred»); переходы cancel/hold покрыты: queue.rs: cancel_and_hold_transitions |
| 106 | после рестарта задач 4 из 4 | gap\* | queue.rs: restart_preserves_count_group_steps_and_voice (новый в 3.6; SelfTest.cs:488). Мутация: group убран из to_json (item.rs) — покраснел на group-ассерте |
| 107 | шаги идущей задачи пережили рестарт (running→waiting, done цел, sec=12) | gap\* | queue.rs: restart_preserves_count_group_steps_and_voice (новый в 3.6; SelfTest.cs:490). Мутация: убрана нормализация шагов (queue.rs, Queue.cs:105) — покраснел на step-ассерте |
| 108 | после рестарта очередь не идёт без ▶ | covered | queue.rs: next_runnable_no_start_no_auto_returns_none, auto_not_serialized_after_restart (SelfTest.cs:491) |
| 109 | группа переживает перезапуск | gap\* | queue.rs: restart_preserves_count_group_steps_and_voice (новый в 3.6; SelfTest.cs:492). Мутация: group убран из to_json — покраснел на group-ассерте |
| 110 | queue.json.bak существует | covered | queue.rs: atomic_write_leaves_no_corrupt_main_file |
| 111 | битый queue.json поднялся из .bak | covered | queue.rs: corrupt_main_file_recovers_from_bak (SelfTest.cs:497; Queue.cs:80–84) |

### sandbox — #11, #28–32 (6 проверок)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 11 | песочница: у кандидатов есть цель, кейсы → рецепты | deferred | Lab (app\labs: Candidates/Cases/TargetPath) не портирован (IMPLEMENTATION_PLAN.md:205–216 «Расширение фазы 3» — Lab A/B promote/rollback); фаза 8 |
| 28 | кандидат image.v9.md → image.md | deferred | разбор Lab не портирован — см. #11 |
| 29–30 | битый cases.json: ошибка + остальные грузятся | deferred | разбор Lab не портирован — см. #11 |
| 31–32 | Rollback восстановил прежний image.md | deferred | Lab.Rollback не портирован — см. #11 |

Примечание: песочница путей InProject (BuildJob; Program.cs:216–225) — отдельная область,
прямых проверок SelfTest.cs нет; покрыта в 3.2: sandbox.rs (6 тестов), build_job.rs
(песочничные гейты), tests/sandbox_buildjob.rs (5).

### licenses — проверок SelfTest.cs нет

Лицензии в SelfTest.cs не проверяются напрямую. Область закрыта Rust-тестами (DoD 3.1/3.2):
license.rs: truth_table_all_seven_conditions, truth_table_negatives (Recipes.cs:254–261);
tests/public_api.rs: license_ok_spot_table_via_public_api, real_recipes_licenses_pass_license_ok;
load.rs: real_recipes_licenses_all_allowed; build_job.rs: license_gate_in_plugin_problems;
tests/sandbox_buildjob.rs: license_gate_is_single_and_verbatim.
Мутации: 3.1 ×3 (cc0/StartsWith/positive) + 3.6 ×1 (регистронезависимость) — всё краснело.

### settings — проверок SelfTest.cs нет

SelfTest.cs использует поля Settings (пути), но поведение настроек не проверяет. Область
закрыта Rust-тестами (DoD 3.4): settings.rs — 21 тест (дефолты 21 поля дословно, 10
производных путей, Component::full_path, устойчивость load, снимок реального settings.json,
календарь Хиннанта). Мутации: 3.4 ×5 — всё краснело.

### projects — #91–96 (6 проверок)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 91 | проект по теме: «Пониал» → ponial | covered | projects.rs: resolve_verbatim_selftest_438_440 (SelfTest.cs:438–440) |
| 92 | Istok/«Реклама» → istok с брендом | covered | projects.rs: resolve_verbatim_selftest_438_440 (id=istok + brand) |
| 93 | явный проект главнее темы | covered | projects.rs: resolve_verbatim_selftest_438_440; build_job.rs: project_resolution_explicit_then_topic_match_then_active |
| 94 | пустое имя / относительный путь — отказ | covered | projects.rs: validate_verbatim_messages_and_order («У проекта нужно имя.» + «нужен полный путь…», Projects.cs:118–135); add_slug_trim_collision_and_fields |
| 95–96 | конспект «★ Важно» без потери конца | deferred | Lesson.CondenseDoc не портирован (IMPLEMENTATION_PLAN.md:205–216 — Lesson); фаза 8 |

### прочие — #1–8, #12–27, #48–84, #112–125 (75 проверок)

| # | Проверка | Статус | Причина |
|---|----------|---------|---------|
| 1–7 | пробы существования движков/инструментов (Python, ffmpeg, скрипты, шрифт, Blender) | deferred | пробы окружения — порт вместе со studio-cli selftest (фаза 8; TODO.md «Полный selftest»); в чистом окружении — SKIP (движков нет) |
| 8 | шаблон уроков Remotion (optional) | deferred | см. #1–7; optional — нет файла → SKIP, не сбой (SelfTest.cs:46–48) |
| 12–13 | Ollama отвечает / модель есть | n/a | живой HTTP-сервис — SKIP до cutover (фазы 4/10); вне Rust-ядра |
| 14 | свободно > 20 ГБ на OutputRoot | deferred | проба диска (DriveInfo) — studio-cli selftest (фаза 8) |
| 15 | GPU отвечает nvidia-smi | n/a | Windows-процесс + живое железо — SKIP до cutover (фаза 4) |
| 16–17 | (--full) сервер окна поднялся / генерации поставлены в очередь | n/a | Windows-процесс (Process.Start, SelfTest.cs:593–600) + живые движки; e2e — фаза 8 на железе владельца; без железа — SKIP. Генерации только СТАВЯТСЯ в очередь, ждут ▶ (решение 19.10.2026) |
| 18–27 | телеметрия: типы сбоев по тексту | deferred | Telemetry не портирован (IMPLEMENTATION_PLAN.md:205–216 «Расширение фазы 3»); фаза 8 |
| 48–60 | Keep «★ Важно»: автоуборка только просроченного | deferred | Keep не портирован (там же); фаза 8 |
| 61–84 | Review: пары голосов, наборы картинок, Elo | deferred | Reviews не портирован (там же; фаза 6 UI «Сравнить» / фаза 8) |
| 112–116 | Film: пропуск готовых шагов, пауза, стоп сейчас | deferred | Film не портирован (там же — Lesson/Film); фаза 8 |
| 117–124 | Lesson: сценарий, код из doc.md, транслит, разметка демо | deferred | Lesson не портирован (там же); фаза 8 |
| 125 | props шаблона Remotion: 300 кадров, главы | deferred | studio-media (parity-map:94 — studio-media = 2 напрямую); фазы 4/8 |

### Gap\*, закрытые в 3.6 (6 проверок, 3 новых теста)

| Проверка | Тест (новый в 3.6) | Мутация |
|---|---|---|
| #39 | studio-core build_job.rs: detail_level_selection_matches_csharp | снят guard `contains_key` (build_job.rs:325) — покраснел |
| #86 | studio-queue ops.rs: voice_applies_only_to_listed_ids | bulk по всем id очереди вместо выбранных — покраснел |
| #90, #106, #107, #109 | studio-queue queue.rs: restart_preserves_count_group_steps_and_voice | group убран из to_json (item.rs) — покраснел на group-ассерте restart-теста («группа потерялась») и на json_keys_are_camel_case_parity; payload → Null (item.rs) — покраснел на voice-ассерте; нормализация шагов убрана (queue.rs, Queue.cs:105) — покраснел на step-ассерте |

Счётчики тестов: studio-core 138 → 139; studio-queue 35 → 37; workspace 182 → 185.
Мутаций в 3.6 — 9 правок кода: три продуктовые области, не мутация-тестированные в 3.3–3.5
(licenses, recipes, sandbox) + 6 верификаций новых gap-тестов (ключевые ассерты каждого
покраснели от отдельной мутации; ассерт «4 из 4» в restart-тесте отдельной мутацией не
проверялся — логика подсчёта дополнительно покрыта .bak-тестами). Все краснели, все откачены,
сьют зелёный (verify GREEN exit 0, SKIP ≠ PASS: size-gate ×2 — существовавшее состояние).

## Чек-лист

### RunAsync — реестр и пробы окружения (строки 22–104)

| # | Проверка | Якорь | Модуль Rust | Тип | Дословное сообщение |
|---|----------|-------|-------------|-----|---------------------|
| 1 | Python ComfyUI (s.ComfyPython) существует | 43 | studio-cli | headless | путь в detail |
| 2 | Python озвучки (s.TtsPython) | 43 | studio-cli | headless | путь |
| 3 | ffmpeg (s.Ffmpeg) | 43 | studio-cli | headless | путь |
| 4 | скрипт озвучки tools\tts_say.py | 44 | studio-cli | headless | путь |
| 5 | тайминг сцен tools\scene_timing.py | 44 | studio-cli | headless | путь |
| 6 | шрифт кода уроков (s.CodeFont) | 45 | studio-cli | headless | путь |
| 7 | Blender для 3D (s.BlenderExe) | 45 | studio-cli | headless | путь |
| 8 | шаблон уроков Remotion (node_modules\@remotion\cli\remotion-cli.js) | 46 | studio-cli | headless | optional: нет → SKIP, не сбой |
| 9 | каждый рецепт: графы, промпты, файлы моделей (Plugins.Check) | 54 | studio-core | integration | «графы, промпты и N файл(ов) моделей на месте» / «нет: …» |
| 10 | плагины читаются (Plugins.Broken пуст) | 56 | studio-core | integration | «N в app\plugins читаются» / «Id: Why» |
| 11 | песочница: у кандидатов есть цель (Lab.TargetPath), кейсы → существующие рецепты | 59–61 | studio-core | integration | «N кандидат(ов), M кейс(ов)» / «цели нет: …», «кейс id: рецепт … не найден» |
| 12 | Ollama отвечает (AliveAsync); нет → SKIP | 66 | studio-cli | headless | «отвечает» / «не запущен — переписчик недоступен, проверь пропущена; запусти Ollama» |
| 13 | модель s.LlmModel есть (HasModelAsync) | 67 | studio-cli | headless | «для брифа и промптов» |
| 14 | свободно > 20 ГБ на разделе OutputRoot | 71 | studio-cli | headless | «N ГБ свободно» |
| 15 | GPU отвечает nvidia-smi (TotalMb>0); нет → SKIP | 73 | studio-media | headless | «X из Y ГБ занято» / «nvidia-smi не отвечает — проверка пропущена» |
| 16 | (--full) сервер окна поднялся (EnsureServer сам стартует процесс `--no-window`, опрос 30×0.5 с) | 81, 593–600 | studio-cli | e2e | «не поднялся» |
| 17 | (--full) 6 рецептов + lesson (при Engine=film) ставятся в очередь через api/run, группа _selftest; фильтр `only` | 84–102 | studio-cli (движки — studio-media) | e2e | «id N — ждёт ▶ владельца (группа _selftest)» / текст ошибки |

### TelemetryTest (117–134) — studio-core, unit

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 18 | «CUDA out of memory. Tried to allocate 12.00 GiB» → oom | 121 | studio-core | unit | ««{msg}» определён как {X} вместо {Y}» |
| 19 | «CUDA error: an illegal memory access was encountered» → node | 122 | studio-core | unit | » |
| 20 | «Ошибка в ComfyUI: KSampler» → node | 123 | studio-core | unit | » |
| 21 | «websocket connection reset by peer» → disconnected | 124 | studio-core | unit | » |
| 22 | «ComfyUI отверг воркфлоу: value not in list» → reject | 125 | studio-core | unit | » |
| 23 | «Ollama не отвечает» → llm | 126 | studio-core | unit | » |
| 24 | «модель не найдена в списке» → llm | 127 | studio-core | unit | » |
| 25 | «нет места на диске D:» → disk | 128 | studio-core | unit | » |
| 26 | «ComfyUI молчал 20 мин без сообщений — прогон зависший» → timeout | 129 | studio-core | unit | » |
| 27 | «что-то совсем другое» → other | 130 | studio-core | unit | » |

### LabTest (137–158) — studio-core (песочница), integration (temp-папка)

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 28 | кандидат image.v9.md → цель image.md | 144 | studio-core | integration | «кандидат image.v9.md разобран неверно» |
| 29 | cases.json: не-объекты отфильтрованы | 146 | studio-core | integration | «битый cases.json: не-объекты не отфильтрованы» |
| 30 | битый cases.json → пустой список | 148 | studio-core | integration | «битый cases.json: не пустой список» |
| 31 | Rollback возвращает последний бэкап | 154 | studio-core | integration | «откат вернул не последний бэкап» |
| 32 | Rollback без бэкапа → ArgumentException | 156 | studio-core | integration | «откат без бэкапа принят» |

### MeshTest (163–187) — studio-core (графы рецептов), unit; SKIP без рецепта mesh: «ПРОПУЩЕНО: рецепта 3D нет» (165)

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 33 | рецепт 3D: уровни + граф + скрипт Blender | 166 | studio-core | unit | «у рецепта 3D нет уровней, графа или скрипта Blender» |
| 34 | ×уровень: грани дошли до DecimateMesh (target_face_count) | 175 | studio-core | unit | «уровень {key}: грани не дошли до DecimateMesh» |
| 35 | ×уровень: текстура до запекания нормали (resolution) | 176 | studio-core | unit | «уровень {key}: текстура не дошла до запекания нормали» |
| 36 | ×уровень: картинка до LoadImage | 177 | studio-core | unit | «картинка не дошла до LoadImage» |
| 37 | ×уровень: RemeshMesh drop_inverted_components=true | 180 | studio-core | unit | «RemeshMesh: drop_inverted_components выключен — меш будет с двойной оболочкой» |
| 38 | ×уровень: band×512 ≥ 4×resolution (UDF-ремеш, замер 02.11.2026) | 181 | studio-core | unit | «RemeshMesh: полоса уже 4/512 габарита — оболочки срастутся, будут дырки» |
| 39 | уровень по умолчанию | 185 | studio-core | unit | «уровень по умолчанию не тот» |

### RefineTest (190–221) — studio-core, integration; SKIP: «ПРОПУЩЕНО: рецепта 3D с уровнями нет» (192)

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 40 | свой GLB принят | 210 | studio-core | integration | «отказ на свой GLB: …» |
| 41 | name «three tier cake», topic «Cake» | 211 | studio-core | integration | «имя или тема не те: …» |
| 42 | промпт прошлого раза без вердикта Blender | 212 | studio-core | integration | «промпт прошлого раза не найден или с вердиктом Blender» |
| 43 | концепт + сырой меш + уровень + sizeCm=100 | 213 | studio-core | integration | «концепт, сырой меш, уровень или размер не найдены» |
| 44 | советы == {size, detail, solid, light, color} | 215 | studio-core | integration | «советы не те: …» |
| 45 | fromImage=false (концепт FLUX не за свою картинку) | 216 | studio-core | integration | «концепт FLUX принят за свою картинку» |
| 46 | GLB вне output / пустой путь отклонены | 217 | studio-core | integration | «GLB вне output или пустой путь не отклонён» |
| 47 | Compose: «Было: A cake.» + «Исправить: ягоды крупнее; только сам предмет» | 219 | studio-core | integration | «текст для переписчика собран не так» |

### KeepTest (228–288) — studio-core (автоуборка), integration

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 48 | штамп ставится (файл и папка) | 252 | studio-core | integration | «штамп не ставится» |
| 49 | штамп вне output отклонён | 254 | studio-core | integration | «штамп ставится вне output» |
| 50 | AutoClean без ошибки | 257 | studio-core | integration | «уборка упала: …» |
| 51 | просроченное без штампа перенесено (old/take/lone) | 258 | studio-core | integration | «просроченное без штампа осталось на месте» |
| 52 | отчёт «_имя.json» ушёл вместе с файлом | 259 | studio-core | integration | «отчёт «_имя.json» не ушёл вместе с файлом» |
| 53 | перенесённое реально лежит в _trash-auto | 261 | studio-core | integration | «в _trash-auto нет перенесённого — файл пропал» |
| 54 | ×8 целы: свежий / со штампом / _preview / .raw / inputs живой темы / запись голоса / вход задачи очереди / папка со штампом | 262–264 | studio-core | integration | «удалён {why}: {имя}» |
| 55 | пустая папка запуска удалена, тема осталась | 265 | studio-core | integration | «пустые папки: удалена тема или осталась пустая папка запуска» |
| 56 | moved == 3 | 266 | studio-core | integration | «перенесено {n} вместо 3» |
| 57 | возвращённый файл: новая неделя, не убран | 274 | studio-core | integration | «возвращённый позже недели файл снова убран» |
| 58 | возврат записан в реестр (returned, cleaned очищен) | 276 | studio-core | integration | «возврат не записан — на следующей неделе файл вернётся снова и снова» |
| 59 | возвращённый без штампа убран снова | 279 | studio-core | integration | «возвращённый файл без штампа живёт вечно» |
| 60 | битый keep.json → ошибка, уборки нет вовсе | 286 | studio-core | integration | «битый реестр, а уборка прошла» |

### ReviewTest (302–399) — studio-core (ревью), integration — 24 проверки

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 61 | пары: неизвестный вердикт отклонён | 317 | studio-core | integration | «пары: неизвестный вердикт пары принят» |
| 62 | пары: неизвестное решение отклонено | 319 | studio-core | integration | «пары: неизвестное решение принято» |
| 63 | пары: итог посчитан (status done, tally.b=1) | 322 | studio-core | integration | «пары: итог не посчитан» |
| 64 | пары: файл пары пусается в окно (Allows) | 323 | studio-core | integration | «пары: файл пары не пускается в окно» |
| 65 | набор: папка → самый свежий файл | 341 | studio-core | integration | «набор: папка не показывает самый свежий файл» |
| 66 | набор: пустая папка ждёт | 342 | studio-core | integration | «набор: пустая папка должна ждать файла» |
| 67 | набор: kind элемента определён | 343 | studio-core | integration | «набор: вид элемента не определён» |
| 68 | набор: файл из папки и ссылка пусаются | 344 | studio-core | integration | «набор: файл из папки/ссылка не пускается в окно» |
| 69 | набор: файл вне запросов не пускается | 345 | studio-core | integration | «набор: окно пускает файл вне запросов» |
| 70 | набор: оценка вне шкалы отклонена | 351 | studio-core | integration | «набор: оценка вне шкалы принята» |
| 71 | набор: неизвестный вердикт отклонён | 353 | studio-core | integration | «набор: неизвестный вердикт принят» |
| 72 | набор: теги очищены от повторов/пустых | 355 | studio-core | integration | «набор: теги не очищены от повторов и пустых» |
| 73 | набор: пустой комментарий не стёрт | 356 | studio-core | integration | «набор: пустой комментарий не стёрт» |
| 74 | набор: показной «file» не попал в файл запроса | 357 | studio-core | integration | «набор: показной «file» попал в файл запроса» |
| 75 | викторина: первым 01 (2 победы, bothBad=1) | 363 | studio-core | integration | «викторина: первым должен быть 01 с двумя победами» |
| 76 | викторина: последним 02 | 364 | studio-core | integration | «викторина: последним должен быть 02» |
| 77 | викторина: undo отменил ответ | 366 | studio-core | integration | «викторина: отмена ответа не сработала» |
| 78 | викторина: пара из одного элемента отклонена | 368 | studio-core | integration | «викторина: пара из одного элемента принята» |
| 79 | итог: чужое решение («take») отклонено | 371 | studio-core | integration | «набор: чужое решение («take» — это вердикт элемента) принято» |
| 80 | итог: status done | 375 | studio-core | integration | «набор: итог не записан» |
| 81 | итог: сводка take/improve/no/unmarked | 376 | studio-core | integration | «набор: сводка «взять / улучшить / нет» неверна» |
| 82 | итог: avgRating == 4 | 378 | studio-core | integration | «набор: средняя оценка неверна» |
| 83 | запрос без pairs/items отклонён | 380 | studio-core | integration | «запрос без pairs и items принят» |
| 84 | 24 одновременные записи (Parallel.For, 8 потоков): ни оценка, ни ответ викторины не потеряны (Р20) | 387–397 | studio-core | integration | «набор: одновременные записи теряются — оценок {lost} из 24, ответов викторины {lostM} из 8…» |

### BulkTest (402–433) — studio-core (очередь-домен), integration; SKIP: «ПРОПУЩЕНО: в библиотеке нет голоса с подключённым движком» (407)

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 85 | массовая смена голоса: изменено 1, отказов 4 (running/done/чужой id) | 420 | studio-core | integration | «изменено {c}, отказов {n} (ждали 1 и 4): {error}» |
| 86 | голос записан только в целевую задачу | 421 | studio-core | integration | «голос записан не туда» |
| 87 | несуществующий голос отклонён | 422 | studio-core | integration | «несуществующий голос принят» |
| 88 | пауза пачкой: changed=2, status=paused, !Auto | 424 | studio-core | integration | «пауза пачкой не встала» |
| 89 | снятие паузы → waiting, авто-старт без ▶ нет | 426 | studio-core | integration | «снятие паузы запустило задачу без ▶» |
| 90 | голос пережил перезапуск (reload queue.json) | 429 | studio-core | integration | «голос не пережил перезапуск» |

### ProjectsTest (436–450) — studio-core, integration (реестр РЕАЛЬНЫЙ — в порту нужен фиктивный)

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 91 | тема «Ponial» → проект ponial | 438 | studio-core | integration | «тема Ponial не нашла проект Ponial» |
| 92 | «Istok/Реклама» → istok с брендом | 439 | studio-core | integration | «тема Istok не дала проект с брендом» |
| 93 | явный проект главнее темы | 440 | studio-core | integration | «явный проект не главнее темы» |
| 94 | пустое имя / относительный путь отклонены | 441 | studio-core | integration | «кривой проект принят» |
| 95 | конспект >60 000 → <30 000 знаков, «КОНЕЦ-СЦЕНАРИЯ» и «## Раздел 12» целы | 447 | studio-core | integration | «конспект: {a} → {b}, конец потерян» |
| 96 | короткий конспект не изменён | 448 | studio-core | integration | «короткий конспект изменён» |

### QueueTest (453–501) — studio-core (очередь-домен), integration

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 97 | пакетная задача не стартует без ▶ | 465 | studio-core | integration | «пакетная задача стартовала без ▶» |
| 98 | одиночная (auto) стартует сразу | 467 | studio-core | integration | «одиночная генерация не стартовала сразу» |
| 99 | ▶ группы B запускает её | 469 | studio-core | integration | «▶ группы B не запустил её» |
| 100 | ⏸ группы останавливает | 470 | studio-core | integration | «⏸ группы не остановил её» |
| 101 | ▶ всё — по порядку (a1 первый) | 471 | studio-core | integration | «▶ всё — не по порядку» |
| 102 | «следующей» (Move next) | 472 | studio-core | integration | ««следующей» не сработало» |
| 103 | ↓ (Move down) | 473 | studio-core | integration | «↓ не сработало» |
| 104 | ⏸ карточки (PauseItem) снимает с очереди | 474 | studio-core | integration | «⏸ карточки не снял её с очереди» |
| 105 | гонка: отменённая до старта не стартует (TryClaim) | 479 | studio-core | integration | «отменённая задача всё равно стартовала (TryClaim)» |
| 106 | после перезапуска 4 задачи из 4 | 488 | studio-core | integration | «после перезапуска задач {n} из 4» |
| 107 | шаги идущей задачи пережили перезапуск (running→waiting, done цел, sec=12) | 490 | studio-core | integration | «шаги идущей задачи не пережили перезапуск» |
| 108 | после перезапуска очередь не идёт без ▶ | 491 | studio-core | integration | «после перезапуска очередь пошла без ▶» |
| 109 | группа переживает перезапуск | 492 | studio-core | integration | «группа потерялась» |
| 110 | копия queue.json.bak существует | 493 | studio-core | integration | «нет копии queue.json.bak» |
| 111 | битый queue.json поднимается из .bak (4 задачи) | 497 | studio-core | integration | «битый queue.json не поднялся из .bak» |

### FilmTest (504–539) — studio-core (пайплайн шагов; фиктивные шаги, без движка), integration

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 112 | мягкая пауза после шага 1 (PausedException, шаг done, шаг 2 не начат) | 520 | studio-core | integration | «мягкая пауза не встала после шага 1» |
| 113 | «стоп сейчас» посреди шага: отмена, шаг paused, файл не создан, gate (видеокарта) отпущен | 527 | studio-core | integration | ««стоп сейчас» не оборвал шаг или не отпустил видеокарту» |
| 114 | продолжение без пересчёта готового | 531 | studio-core | integration | «продолжение пересчитало готовое: шаг 1 — {r1} раз(а), выполнено {ran}» |
| 115 | готовая задача не пересчитывается | 533 | studio-core | integration | «готовая задача пересчиталась» |
| 116 | изменённый вход (mtime новее) → пересчёт следующих шагов | 537 | studio-core | integration | «изменённый вход не пересчитал следующий шаг» |

### LessonTest (542–575) — studio-core (разбор), integration; Props → studio-media

| # | Проверка | Якорь | Модуль | Тип | Дословное сообщение |
|---|----------|-------|--------|-----|---------------------|
| 117 | файлы проекта: bin/obj исключены, табуляция→пробелы, нумерация строк | 549 | studio-core | integration | «файлы проекта: bin/obj не исключены или табуляция не заменена» |
| 118 | вход модели: «### FILE Program.cs (8 строк)», «   5| lock (gate)», «dotnet run -- bad» | 551 | studio-core | integration | «вход модели без нумерации строк или демо» |
| 119 | strict-разбор: ровно 3 проблемы (латиница, Other.cs, «сцен 3») | 560 | studio-core | integration | «проверка не заметила латиницу или неверный файл: …» |
| 120 | нестрого: второй ответ починен (4 сцены) | 562 | studio-core | integration | «второй ответ не починен» |
| 121 | код вырезан дословно, подсветка в диапазоне | 564 | studio-core | integration | «код вырезан не дословно или подсветка вне диапазона» |
| 122 | сцена с неверной ссылкой → title, латиница убрана | 566 | studio-core | integration | «сцена с неверной ссылкой не стала заголовком или латиница осталась: …» |
| 123 | пункты итога (labels) целы | 568 | studio-core | integration | «пункты итога потерялись» |
| 124 | разметка вывода демо: header/section/info/bad | 570 | studio-core | integration | «разметка вывода демо: …» |
| 125 | props Remotion: 300 кадров, from=90, 1 глава | 572 | studio-media | integration | «props шаблона: кадры или главы посчитаны неверно» |

## Якорь 497 — подтверждён

`SelfTest.cs:497` = `Check(JobQueue.Snapshot().Count == 4, "битый queue.json не поднялся из .bak");`
В 493 проверяется создание копии queue.json.bak; в 494 queue.json перезаписан мусором «{битый»;
в 495–496 сброс и повторная загрузка; в 497 — что очередь поднялась именно из .bak (4 задачи).
Единственная проверка восстановления из .bak в файле. Точечная сверка с диском (тимлид,
фаза 1): строки 497, 121, 266, 43–46 — совпадают с отчётом аудитора дословно.

## Ловушки для порта

1. Жёсткие пути: `tools\tts_say.py`, `tools\scene_timing.py` (44); `LessonVideoDir\node_modules\@remotion` (46); `app\plugins` (56); `app\prompts` / `app\labs` (59–61, 140–143); `app\logs\selftest.md` (110).
2. TempDir = `%TEMP%\aistudio-selftest\<name>` (292); KeepTest ставит время файлов (239) и живёт на реестре keep.json + AutoCleanDays=7 (233).
3. `Procs.Gpu()` = nvidia-smi (72–73) — только NVIDIA, иначе SKIP.
4. Ollama — живой HTTP-сервис (64–67), без него SKIP.
5. `--full`: `Process.Start(Environment.ProcessPath, "--no-window")` (597) + HTTP на Dashboard.Url с Origin `http://localhost:8190` (79–80) — привязка к Windows-процессу и дашборду.
6. `JobQueue.ResetForTest()` — глобальное статическое состояние очереди (413, 427, 432, 462, 486, 495, 500); в Rust — явный reset/очередь на тест.
7. ProjectsTest читает РЕАЛЬНЫЙ реестр проектов (Ponial, Istok с брендом, 438–440) — в тестах нужен фиктивный реестр.
8. BulkTest требует голос с подключённым движком в библиотеке (Voices.List, 406), иначе SKIP.
9. Mesh/Refine: рецепт mesh с уровнями обязателен; классы нод ComfyUI (DecimateMesh, BakeNormalMapFromMesh, RemeshMesh, LoadImage) и константы UDF-ремеша (512 / band 4 / drop_inverted, 178–182) — специфика графа.
10. FilmTest: gate (SemaphoreSlim) имитирует видеокарту; контракт PauseAfterStep / PausedException / «стоп сейчас» — часть пайплайна.
11. LessonTest: табуляция→пробелы, нумерация строк «   5| », транслит латиницы, демо «dotnet run -- bad», сетка кадров Remotion (10 с → 300 кадров).
12. Культурозависимые форматы: DateTime "s" (233, 272), `{free:0}` (71) — в Rust фиксировать инвариантный формат.
13. Сам SelfTest пишущий: создаёт temp-папки, пишет selftest.md, в `--full` стартует процесс; в read-аудите не запускать.

## Привязка к фазам порта

- **Фаза 3 (Ядро):** №9–11, 18–32, 33–39, 48–60, 85–96, 97–116 (домен в temp-папках; песочница, лицензии, очередь, Keep, проекты, телеметрия, графы).
- **Фаза 4 (Движки):** №12–15, 17 (живые сервисы; без железа — SKIP до cutover).
- **Фаза 8 (Тесты):** весь чек-лист зелёный + №16 (сервер) + №40–47 (Refine) + №61–84 (ревью) + №117–125 (урок/film-пайплайн).
- DoD фазы 8: «SelfTest портирован» = все 125 проверок в studio-core/media/cli (кроме помеченных SKIP-до-cutover).