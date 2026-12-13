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

## Статусы покрытия (пересчёт 12.12.2026; история — задача 3.6 от 2026-12-06)

Срез всех 125 проверок → статус. Исходный срез 3.6: фаза 3 = 6 областей зелёные (DoD C.7 «3 Ядро»)
+ gap-тесты дописаны; полный порт SelfTest.cs тогда был фазой 8. К 12.12.2026 секция 0
selftest и секции 1–5 доведены до C#-реестра — статусы ниже пересчитаны по диску (запись
«Пересчёт 12.12.2026» под сводными счётчиками). Статусы:

- **covered** — есть настоящая проверка на настоящем коде: Rust-тест (имя + файл крейта)
  или ассерты секции 0 / runtime-пробы секций 1–5 selftest.rs;
- **deferred** — проверки/ассерта на диске не найдено + причина и триггер;
- **n/a** — живые сервисы/железо/Windows-процессы (SKIP ≠ covered) + причина;
- **gap\*** — исторический статус среза 3.6 (должна была быть покрыта → тест дописан в 3.6,
  проверен мутацией); в пересчёте 12.12.2026 все бывшие gap\* — обычные covered.

### Сводные счётчики

| Статус | Кол-во | Примечание |
|---|---|---|
| covered | 120 | пересчёт 12.12.2026 (см. запись ниже) + #74 закрыта Tab-волной; из них 6 — бывшие gap\* 3.6, теперь обычные covered |
| deferred | 0 | (#74 — последний deferred — закрыта ассертом на сырой файл в `review_test`) |
| n/a | 5 | живые сервисы/железо/Windows-процессы — SKIP до cutover (#12, #13, #15, #16, #17) |
| **Итого** | **125** | |

> **Пересчёт 12.12.2026 (исполнитель-документатор, grep по диску; заменяет срез 3.6 от 06.12.2026 и пометку-сверку волн 4–5).** Как считал: `crates/studio-cli/src/selftest.rs` — секция 0 (`section0_checks()`: queue, bulk, projects, film, lesson_condense, lesson_parse, review, telemetry, audit C1/C2/C4/C6, N3, lab, mesh, keep, refine, N6×3; ассерты `check(...)` по fn) + секции 1–5 в `run()`/`run_full_enqueues` (пробы окружения, рецепты/плагины, песочница 2а, Ollama, диск/GPU, `--full`); crate-тесты `#[test]` studio-core/studio-api/studio-queue/studio-media (имена fn). Критерий covered: есть исполняемая проверка на настоящем коде — ассерты секции 0 (`check()` на прод-вызовах, не тавтология-комментарий), runtime-пробы секций 1–2/4 или crate-тест на то же поведение. Спорное/unconditional-оговорки: (а) mesh (#34–38) и refine (#40–47) в секции 0 возвращают «ПРОПУЩЕНО» без реального рецепта 3D на диске — covered по наличию проверки, в чистом окружении не исполняются; bulk в секции 0 — SKIP без голоса библиотеки, но #85–90 дополнительно покрыты crate-тестами; (б) #87 в секции 0 не ассертится — covered только crate-тестом `bulk_voice_setvoice_rules_and_rebuild`; #118 — только crate-тестом `user_message_budget_and_cut` (lesson.rs); (в) #1–8/#14 — runtime-пробы selftest, cargo-тестов на них нет; (г) #16–17: код секции 5 есть, но осмысленны только `--full`-прогоном на машине владельца (без рецептов задачи молча пропускаются) — оставлены n/a; (д) #74 на момент пересчёта — deferred (ассерта на сырой файл не было); **закрыта Tab-волной**: raw-ассерт в `review_test` (SelfTest.cs:374 дословно). Итог пересчёта с этой правкой: **covered 120 / deferred 0 / n/a 5 = 125**; против среза 3.6 (20/100/5) в covered перешло 100 проверок. Таблицы ниже — уже пересчитанные; раздел «Gap\*, закрытые в 3.6» — история (теперь covered).

| Область | Проверок | covered | deferred | n/a | gap\* |
|---|---|---|---|---|---|
| recipes (#9, #10, #33–47) | 17 | 17 | 0 | 0 | 0 (бывший gap\* #39 — covered) |
| queue (#85–90, #97–111) | 21 | 21 | 0 | 0 | 0 (бывшие gap\* — covered) |
| sandbox (#11, #28–32) | 6 | 6 | 0 | 0 | 0 |
| licenses | 0 | — | — | — | область закрыта Rust-тестами (проверок SelfTest нет) |
| settings | 0 | — | — | — | область закрыта Rust-тестами (проверок SelfTest нет) |
| projects (#91–96) | 6 | 6 | 0 | 0 | 0 |
| прочие (#1–8, #12–27, #48–84, #112–125) | 75 | 70 | 0 | 5 | 0 |
| **Итого** | **125** | **120** | **0** | **5** | **0** |

### recipes — #9, #10, #33–47 (17 проверок)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 9 | каждый рецепт: графы, промпты, файлы моделей (Plugins.Check) | covered | selftest.rs секция 2 (run:183–206): `plugin_check` по каждому рецепту с диска, строка «графы, промпты и N файл(ов) моделей на месте» / «нет: …». Пересчёт 12.12.2026 |
| 10 | плагины читаются (Plugins.Broken пуст) | covered | selftest.rs секция 2 (run:208–225): broken без рецептов пуст; plugins.rs: broken_json_is_rejection, no_key_rejected, key_must_match_folder, key_must_be_free, version_required, check_order_matches_csharp, valid_manifest_accepted; load.rs: broken_item_skipped_others_load |
| 33 | рецепт 3D: уровни, граф или скрипт Blender | covered | selftest.rs `mesh_test` (check «у рецепта 3D нет уровней, графа или скрипта Blender»); load.rs: real_recipe_3d_levels_and_set; recipe.rs: mesh_level_defaults_match_csharp, camel_case_fields_parse |
| 34–38 | по уровню: DecimateMesh/BakeNormal/LoadImage/Remesh — обход графа | covered | selftest.rs `mesh_test`: per-level `check()` — target_face_count→DecimateMesh, resolution→BakeNormalMapFromMesh, image→LoadImage, drop_inverted_components=true, band×512 ≥ 4×resolution. Условно: SKIP «ПРОПУЩЕНО: рецепта 3D нет» без mesh-рецепта на диске. Механизм патча — workflow_patch.rs (20 тестов) |
| 39 | уровень по умолчанию (Job.Level) | covered | build_job.rs: detail_level_selection_matches_csharp (gap\* 3.6; Program.cs:231 / SelfTest.cs:185). В секции 0 `mesh_test` default_key только печатается в Ok-деталь, без ассерта — covered именно crate-тестом |
| 40–47 | RefineTest: промпт, концепт, сырой меш, советы по отчёту | covered | selftest.rs `refine_test`: 8 `check()` (#40 свой GLB … #47 Compose «Было: A cake.» + «Исправить: …»). Условно: SKIP без рецепта 3D с ≥2 уровнями. Плюс refine.rs: advice_rules, compose_puts_remark_first_and_skips_unknown_fixes, title_from_stem_matches_examples, level_lookup_by_faces; read.rs: refine_info_and_task_branches |

### queue — #85–90, #97–111 (21 проверка)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 85 | массовая смена голоса: изменено 1, отказов 4 | covered | selftest.rs `bulk_test`: changed==1, skipped==4 (running/done/начитанный/чужой id); ops.rs: voice_sets_payload_voice_id, edit_verbatim_reasons. Условно в секции 0: SKIP без голоса библиотеки; crate-тесты безусловны |
| 86 | голос записан только в целевую задачу | covered | selftest.rs `bulk_test` + ops.rs: voice_applies_only_to_listed_ids (gap\* 3.6) |
| 87 | несуществующий голос отклонён | covered | crate read.rs: bulk_voice_setvoice_rules_and_rebuild — «Такого голоса нет в библиотеке.», changed=0 (QueueOps.cs:31–33 Voices.Find). В секции 0 `bulk_test` этого ассерта нет |
| 88 | пауза bulk: изменено 2, status=paused, !Auto | covered | selftest.rs `bulk_test`: changed==2, status=paused, !auto (ассерт теперь есть); ops.rs: pause_unpause_only_unstarted, pause_already_paused_returns_reason |
| 89 | снятие паузы → waiting, без ▶ не стартует | covered | selftest.rs `bulk_test`: status==waiting && next_runnable().is_none(); ops.rs: unpause_not_paused_returns_reason; queue.rs: next_runnable_no_start_no_auto_returns_none |
| 90 | голос пережил перезапуск | covered | selftest.rs `bulk_test` (reload queue.json) + queue.rs: restart_preserves_count_group_steps_and_voice (gap\* 3.6) |
| 97 | пакетные задачи не стартуют без ▶ | covered | selftest.rs `queue_test`: next_runnable().is_none(); queue.rs: next_runnable_no_start_no_auto_returns_none |
| 98 | одиночная (auto) стартует сразу | covered | selftest.rs `queue_test` + queue.rs: next_runnable_auto_waiting_returns_some_without_start |
| 99–104 | ▶ группы B; ⏸ группы; ▶ всех по порядку; «следующей»; ↓; ⏸ карточки | covered | selftest.rs `queue_test`: start(Some("B"))/pause(Some("B"))/start(None)/move_item(Next)/move_item(Down)/set_hold — по `check()` на каждый шаг (SelfTest.cs:469–474) |
| 105 | TryClaim — гонка | covered | selftest.rs `queue_test`: picked==d1 до cancel, `try_claim(&d1)==false` после, статус cancelled; queue.rs: cancel_and_hold_transitions, try_claim_rejects_what_next_runnable_would_lose |
| 106 | после рестарта задач 4 из 4 | covered | selftest.rs `queue_test`: новый JobQueue на том же файле, snapshot==4; queue.rs: restart_preserves_count_group_steps_and_voice (gap\* 3.6) |
| 107 | шаги идущей задачи пережили рестарт (running→waiting, done цел, sec=12) | covered | selftest.rs `queue_test` (шаги a2: done sec=12 + waiting после перезагрузки); queue.rs: restart_preserves_count_group_steps_and_voice (gap\* 3.6) |
| 108 | после рестарта очередь не идёт без ▶ | covered | selftest.rs `queue_test`: !running && next_runnable().is_none(); queue.rs: next_runnable_no_start_no_auto_returns_none, auto_not_serialized_after_restart |
| 109 | группа переживает перезапуск | covered | selftest.rs `queue_test`: find(a1).group=="A" после перезагрузки; queue.rs: restart_preserves_count_group_steps_and_voice (gap\* 3.6) |
| 110 | queue.json.bak существует | covered | selftest.rs `queue_test`: `Path::new("{file}.bak").exists()`; queue.rs: atomic_write_leaves_no_corrupt_main_file |
| 111 | битый queue.json поднялся из .bak | covered | selftest.rs `queue_test`: битый файл → load из .bak, snapshot==4; queue.rs: corrupt_main_file_recovers_from_bak (SelfTest.cs:497; Queue.cs:80–84) |

### sandbox — #11, #28–32 (6 проверок)

| # | Проверка | Статус | Rust-тест / причина |
|---|----------|---------|---------------------|
| 11 | песочница: у кандидатов есть цель, кейсы → рецепты | covered | selftest.rs секция 2а (run:227–272): `lab_candidates`/`lab_target_path`/`lab_cases` против загруженных рецептов, строки «N кандидат(ов), M кейс(ов)» / «цели нет: …», «кейс id: рецепт … не найден» |
| 28 | кандидат image.v9.md → image.md | covered | selftest.rs `lab_test`: candidates==1, name=image.v9, target=image.md; lab.rs: candidate_name_parsing, candidate_of_path |
| 29–30 | битый cases.json: ошибка + остальные грузятся | covered | selftest.rs `lab_test`: не-объекты отфильтрованы (len==1), битый JSON → пустой список; lab.rs: cases_parsing_tolerant; read.rs: lab_candidates_cases_and_rollback |
| 31–32 | Rollback восстановил прежний image.md | covered | selftest.rs `lab_test`: откат вернул последний бэкап («предыдущий»), без бэкапа — ошибка; read.rs: lab_candidates_cases_and_rollback |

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
| 91 | проект по теме: «Пониал» → ponial | covered | selftest.rs `projects_test` + projects.rs: resolve_verbatim_selftest_438_440 (SelfTest.cs:438–440) |
| 92 | Project/«Реклама» → project с брендом | covered | selftest.rs `projects_test` + projects.rs: resolve_verbatim_selftest_438_440 (id=project + brand) |
| 93 | явный проект главнее темы | covered | selftest.rs `projects_test` + projects.rs: resolve_verbatim_selftest_438_440; build_job.rs: project_resolution_explicit_then_topic_match_then_active |
| 94 | пустое имя / относительный путь — отказ | covered | selftest.rs `projects_test` (add пустого имени и относительного пути — Err); projects.rs: validate_verbatim_messages_and_order, add_slug_trim_collision_and_fields |
| 95–96 | конспект «★ Важно» без потери конца | covered | selftest.rs `lesson_condense_test`: >60 000 → <30 000 знаков, «КОНЕЦ-СЦЕНАРИЯ» и «## Раздел 12» целы; короткий неизменён; lesson.rs: condense_keeps_headings_and_scenario |

### прочие — #1–8, #12–27, #48–84, #112–125 (75 проверок)

| # | Проверка | Статус | Причина |
|---|----------|---------|---------|
| 1–7 | пробы существования движков/инструментов (Python, ffmpeg, скрипты, шрифт, Blender) | covered | selftest.rs секция 1 (run:122–175): `path.exists()` по каждому пути из настроек, Row ok/fail. Runtime-пробы: cargo-тестов нет, результат зависит от окружения машины |
| 8 | шаблон уроков Remotion (optional) | covered | selftest.rs секция 1: тот же `exists()`, optional=true — нет файла → SKIP-строка, не сбой (SelfTest.cs:46–48) |
| 12–13 | Ollama отвечает / модель есть | n/a | живой HTTP-сервис — SKIP до cutover; код секции 3 (`ollama_tags`, run:274–303) есть, но без запущенной Ollama строки — SKIP, не covered (SKIP ≠ covered) |
| 14 | свободно > 20 ГБ на OutputRoot | covered | selftest.rs секция 4 (run:305–316): `disk_free_gb(&proc_cfg, output_root)` > 20 → ok «N ГБ свободно» |
| 15 | GPU отвечает nvidia-smi | n/a | Windows-процесс + живое железо — SKIP до cutover; код секции 4 (`gpu_summary`) есть, без nvidia-smi — SKIP |
| 16–17 | (--full) сервер окна поднялся / генерации поставлены в очередь | n/a | код секции 5 (`run_full_enqueues`, selftest.rs:2544+) есть: in-process HttpServer на эфемерном порту + POST /api/run в группу `_selftest`. Оставлено n/a: осмысленно только `--full`-прогоном на машине владельца (настройки/рецепты/▶; без рецепта задача молча пропускается `has()`-continue, проверка вакуозна). Генерации только СТАВЯТСЯ в очередь, ждут ▶ (решение 19.10.2026) |
| 18–27 | телеметрия: типы сбоев по тексту | covered | selftest.rs `telemetry_test`: цикл из 10 пар (текст → kind), `check(got == expected)` на настоящем `studio_core::telemetry::kind`; telemetry.rs: kind_order_matches_csharp |
| 48–60 | Keep «★ Важно»: автоуборка только просроченного | covered | selftest.rs `keep_test`: штамп (файл+папка), вне-output отказ, AutoClean, перенос old/take/lone + отчёт, _trash-auto, 8 «целых» категорий, пустые папки, moved==3, возврат (новая неделя/реестр/повторный уход), битый реестр → ошибка. Фикстура «битого реестра» — voices/broken.json, не битый keep.json (спорно, см. пересчёт) |
| 61–84 | Review: пары голосов, наборы картинок, Elo | covered | selftest.rs `review_test`: 24 `check()` — пары #61–64, набор #65–73, викторина #75–78, итог #79–83, гонка 24 записи #84. **#74 covered** (Tab-волна): после SetItem/match-сценария ассерт читает сырой `app/reviews/<id>.json` с диска и проверяет `items[2].get("file")` is null/absent — дословно SelfTest.cs:374 («набор: показной «file» попал в файл запроса»). Прод-путь чист: `review_set_item` грузит raw и пишет raw (`read.rs:2997`), resolve «file» — только в копии `review_detail` |
| 112–116 | Film: пропуск готовых шагов, пауза, стоп сейчас | covered | selftest.rs `film_test`/`film_scenario`: 5 `check()` на настоящем `studio_api::film::run_steps` (мягкая пауза, «стоп сейчас» + gate отпущен, продолжение без пересчёта, готовое не пересчитывается, изменённый вход → пересчёт); film.rs: film_run_pause_cancel_resume_and_stale_inputs |
| 117–124 | Lesson: сценарий, код из doc.md, транслит, разметка демо | covered | selftest.rs `lesson_parse_test`: #117 файлы проекта (bin/obj исключены, таб→пробелы), #119 strict 3 проблемы, #120 нестрого 4 сцены, #121 код дословно + подсветка, #122 заголовок+транслит, #123 labels, #124 разметка демо. #118 — только crate lesson.rs: user_message_budget_and_cut («### FILE … (N строк)», нумерация «   1| …», заголовок демо); в секции 0 ассерта #118 нет |
| 125 | props шаблона Remotion: 300 кадров, главы | covered | selftest.rs `lesson_parse_test`: `props["durationInFrames"]==300`, scenes[1].from==90, chapters==1 — на `studio_core::lesson::props` (не studio-media; parity-map:94 устарел в этой точке) |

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
| 92 | «Project/Реклама» → project с брендом | 439 | studio-core | integration | «тема Project не дала проект с брендом» |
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
7. ProjectsTest читает РЕАЛЬНЫЙ реестр проектов (Ponial, Project с брендом, 438–440) — в тестах нужен фиктивный реестр.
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