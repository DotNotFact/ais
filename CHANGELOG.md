# CHANGELOG — studio-rs

Все значимые изменения проекта. Формат: [Unreleased] для текущей работы; закрытое —
в секции версии. Правило 9 `D:\AI\CLAUDE.md`: доки меняются вместе с кодом, в том же коммите.

## [Unreleased]

### Изменено
- **aria-состояния: тема — switch, строки очереди — option в listbox, активные элементы — expanded/pressed (разрыв №3 аудита 15.12)** (15.12.2026).
  ```diff
  ~ Тема: роль Slider без состояния и без Space (lib.rs:1635, 1653–1661; эталон
  ~   index.html:64 `role="switch" aria-checked`, app.js:1678); строки очереди —
  ~   Button без aria-selected (эталон app.js:528,536: listbox + option);
  ~   активные элементы без aria-current/pressed/expanded (app.js:854, 385,
  ~   index.html:56)
  + Тема: `Role::Switch` + `aria_toggled` (checked = светлая тема, паритет
  +   app.js:1678); Space/Enter активируют фокусный switch (активация gpui —
  +   двойной разбор в on_key_down дал бы два toggle); стрелки/Home/End сохранены
  + Строки очереди: `Role::ListBoxOption` + `aria_selected`; панель задач —
  +   `Role::List` (id `queue-list`)
  + Навигация: активный раздел — `aria_selected` (ближайшее доступное состояние:
  +   gpui-pre 0.3.14 не даёт aria-current/aria_pressed — остаток зафиксирован
  +   в отчёте задачи); «Изменить» формы параметров — `aria_expanded`
  +   (show_params); кнопка «Что будет использовано» — `aria_toggled` (лист
  +   открыт = pressed); хелпер `button_with_aria` (тело общее с `button`,
  +   вызовы без aria не тронуты)
  ```
  Тесты: `theme_toggle_switch_state_via_accesskit` (роль switch + checked до/после),
  `theme_toggle_space_and_enter_activate`, `queue_rows_are_listbox_options` (роли +
  aria-selected переезжает по клику), `nav_active_tab_marks_selected`,
  `active_controls_carry_aria_states` (expanded у «Изменить», toggled у кнопки
  инспектора); старый тест роли slider переписан на switch (поведение изменилось
  по аудиту, не ослабление). Scoped-правило `crates/studio-ui/AGENTS.md` (роль
  slider) обновлено в том же коммите (правило 9). Loader не тронут.
  Scope: studio-ui. Files: `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`,
  `crates/studio-ui/AGENTS.md`, `CHANGELOG.md`. Refs:
  `istok-pack/reports/uix-v6-audit-2026-12-15.md` разрыв №3, эталон design-v6
  `index.html:56–66`, `app.js:854, 1019, 1637`. Commit: — (см. git log).
- **Повторная постановка той же задачи — явный отказ, дубль в очередь не попадает (разрыв №2 аудита 15.12)** (15.12.2026).
  ```diff
  ~ Повторный клик по «Поставить в очередь» и Ctrl+Enter дублировали задачу: каждый submit
  ~   звал `facade.enqueue` без проверки (lib.rs:2835, 972) — два быстрых клика давали
  ~   две одинаковые задачи в очереди (эталон templates.css:35, app.js:1125–1130:
  ~   состояние is-loading блокирует повторный submit)
  + `create::is_duplicate_waiting`: если в очереди уже ЖДЁТ задача с теми же
  +   recipe/topic/text — submit отказывает дословно «Задача уже в очереди — дубль не
  +   поставлен» (явный отказ в статус-строке вкладки), enqueue не зовётся; готовая/
  +   ошибочная задача дублем не считается (повторная постановка разрешена)
  ```
  Минимальное решение без флага `submitting` и таймеров (цена S аудита): время-окно
  (800 мс витрины) дубль не ловит — медленный второй клик с тем же текстом дублировал
  бы задачу; отказ детерминирован. Кнопка физически не disabled — токен disabled
  (pixel.json:60) в хелпер `button()` не прокинут (разрыв №11 аудита, отдельная задача).
  Тесты: headless `create_double_submit_enqueues_one_task` (два быстрых submit +
  Ctrl+Enter → одна задача в queue.json фикстуры, явный отказ в статусе), юнит
  `duplicate_waiting_blocks_resubmit` / `non_waiting_task_is_not_duplicate`
  (create.rs). Loader не тронут.
  Scope: studio-ui. Files: `crates/studio-ui/src/{lib,create}.rs`,
  `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs:
  `istok-pack/reports/uix-v6-audit-2026-12-15.md` разрыв №2, эталон design-v6
  `templates.css:35`, `app.js:1125–1130`. Commit: — (см. git log).
- **Двойной клик по готовой задаче открывает просмотрщик результата, а не лист инспектора (UIX §4.2, разрыв №1 аудита 15.12)** (15.12.2026).
  ```diff
  ~ Двойной клик по строке очереди выбирал строку и открывал лист инспектора (на узком окне —
  ~   лист, на широком — и так видимые детали): у готовой задачи файл не открывался,
  ~   что нарушало UIX §4.2 («двойной — открывает файл, если задача готова»)
  + Двойной клик по готовой задаче (статус done, файлы есть) открывает просмотрщик
  +   результата — существующий `Overlay::Viewer` (коммит b90b6fd, новая система
  +   оверлеев не изобреталась); по НЕ готовой — выбор строки + явный отказ в статусе
  +   очереди («Задача «тема» ещё не готова — файла нет», паритет app.js:1280–1289),
  +   лист инспектора не открывается; подсказка панели задач — «двойной — открыть
  +   файл, если готова»
  ```
  Тесты: `queue_double_click_done_task_opens_viewer` (даблклик по готовой → просмотрщик
  открыт и инспектор НЕ открыт; по не готовой → отказ в статусе, листа нет; Esc закрывает
  просмотрщик); `esc_closes_top_overlay_first` — лист открывается кнопкой «Что будет
  использовано» (dblclick больше не ведёт в лист). Loader не тронут.
  Scope: studio-ui. Files: `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`,
  `CHANGELOG.md`. Refs: `istok-pack/reports/uix-v6-audit-2026-12-15.md` разрыв №1,
  `docs/UIX.md` §4.2, эталон design-v6 `app.js:1280–1289`, коммит b90b6fd (просмотрщик).
  Commit: — (см. git log).
- **Один владелец `queue.json`/`settings.json`: межпроцессный замок записи (AIS-10, plans/08 шаг 1, срез 1)** (15.12.2026).
  ```diff
  ~ Settings::save / JobQueue::save_locked — запись без межпроцессного замка (внутрипроцессный
  ~   мьютекс очереди / без замка у настроек): второй процесс (демон + окно/CLI) перезаписывает
  ~   файл, данные теряются молча — «два владельца» из аудита (plans/08 §1)
  + studio_core::filelock — lock-файл `<file>.lock` (PID + время захвата, create_new/O_EXCL):
  +   повторный захват занятого замка — явная ошибка (SettingsError::Locked / QueueError::Locked),
  +   не тихий no-op; протухший замок от мёртвого PID — пересоздание с записью в журнал
  +   (data\logs\filelock.log, append-only); write_locked — запись под замком атомарна
  +   (write-temp + rename)
  ```
  Инструкция владельца (13.12, `ses_d94990e50ffe`): «один владелец queue.json и settings.json,
  файловый замок»; правило `personal-wiki rules\state-owner.md`: один владелец состояния + замок,
  заглушка-но-op запрещена. Живость PID — `tasklist` (без новых зависимостей: std живости
  процесса не даёт; fail-closed — живость проверить не удалось → замок считается занятым).
  Фасады пишут под замком СВОИМИ схемами (с `.bak` — паритет C#); журнал пересозданий —
  `data\logs\filelock.log`. Тесты написаны ДО кода (правило владельца): красный прогон
  «unresolved import filelock» зафиксирован; сами тесты — срез 2. Loader не тронут.
  Scope: studio-core + studio-queue. Files: `crates/studio-core/src/{filelock,settings,lib}.rs`,
  `crates/studio-queue/src/queue.rs`, `crates/studio-core/AGENTS.md`,
  `crates/studio-queue/AGENTS.md`, `docs/decisions.md`, `CHANGELOG.md`.
  Refs: `istok-pack/ais-pack-archive/plans/08-rust-only-migration.md` §5 шаг 1,
  `istok-pack/reports/opencode-mismatch-review.md` №6, `D:\personal-wiki\rules\state-owner.md`.
  Commit: — (см. git log).
- **Окно GPUI доведено до дизайн-витрины v6; бренд «ais»** (13.12.2026). Шрифт: Fira Code (VF, OFL) вшит ассетом `crates/studio-ui/assets/fonts/` и зарегистрирован при старте — раньше токен `FONT_FAMILY` нигде не применялся, окно рендерилось системным sans. Бренд: логотип, заголовок окна, кикеры `ais / NO. 04`, видимые строки CLI/API/MCP/ACP и `serverInfo.name` — «ais» (бинарь `aistudio-rs.exe` не переименован, папка workflows «AI Studio» на диске оставлена по паритету C#). Шапка: проект-кнопка «Общий ▾» (цикл по проектам фасада), `NO. 04 · RUST GPUI`, порядок Команды→инспектор→рейл→тема, PillSwitch по витрине (куб слева в тёмной). Экраны: «Создать» — сетка `.cr-grid` (панель рецептов карточками с пиксель-иконкой по kind и бейджем лицензии, textarea брифа, центрированная постановка); «Очередь» — панель задач, однострочные строки, деталь «{вид} · {тема}»; «Результаты» — группы-папки по теме и чинённая карточка (кнопки поверх имени устранены); «Сравнить» — две колонки список/деталь; «Хочу» — панель-список с пиксель-чекбоксами; «Настройки» — панели групп; «Что работает» — панели ПК/движков с подзаголовком-сводкой. Инспектор: строки рецепта по витрине на всех разделах + секция «СОСТОЯНИЕ» с живыми местными часами. Loader не тронут. Tab в Textarea брифа перевязан экшенами FocusNextField/FocusPrevField (контекст «Input»: IndentInline редактора не должен запирать Tab-порядок формы).
  Scope: studio-ui (+ бренд-строки studio-api/cli/core/proc). Files: `crates/studio-ui/src/{lib,chrome,app}.rs`, `crates/studio-ui/assets/fonts/`, `crates/studio-api/src/{acp,engine,health,mcp,read}.rs`, `crates/studio-api/src/http/{client,error}.rs`, `crates/studio-cli/src/{ask,harness,lab,make,selftest}.rs`, `crates/studio-core/src/build_job.rs`, `crates/studio-proc/src/classify.rs`, `harness/e2e-phase7.ps1`, `DESIGN.md`, `docs/decisions.md`. Refs: дизайн-витрина v6 (`docs/reviews/design-v6`), скилл pixel-style. Commit: — (см. git log).
- **Нейтральность к именованным проектам: scrub упоминаний и удаление селектора из шапки** (13.12.2026). Seed-проект с именем конкретного внешнего проекта заменён нейтральным brand (id/name/topicMatch; тесты переведены на него, фикстура projects.json синхронна, паритет C# seed осознанно разойдён); роли классификатора переименованы в LegacyQueue/LegacyMenu; project-чип и меню проектов удалены из header окна (внутренний контекст выбранного проекта для создания/инспектора сохранён), поле `project` и `project_name()` удалены как мёртвые; остальные упоминания в коде/доках/тестах заменены нейтральными формулировками. `git grep -i` по репозиторию — 0 совпадений.

### Исправлено
- **Аудит 13.12.2026: два дедлока, ACP-ошибки демона, TTS, VRAM, песочница** (13.12.2026). `health_indicators` больше не держит `settings_lock` через `queue_snapshot` (самодедлок на холодном ETA); `projects_save` вызывается с путём, посчитанным до `registry_lock` (инверсия порядка «настройки → реестр»); демон и lab-тесты восстанавливают очередь фасадным `restore` (project/style/voice не теряются; `make::restore_job` и его кластер удалены). ACP: HTTP-ошибки демона ≠ 409 → JSON-RPC `-32603` со статусом и причиной, `refusal` — только отказ BuildJob. TTS: ненулевой код выхода скрипта = ошибка; строки `PROGRESS`/`PREP` проведены в прогресс-колбэк. Копирование результата в output пробрасывает ошибку. VRAM: МиБ→ГБ делением на 1024 (Health.cs), порог мьютекса больше не смещён. `ResumeThread` проверяется, при отказе — rollback spawn. Песочница: `..` у корня абсолютного/UNC-пути отбрасывается, у относительного сохраняется. UI: опция `size` уходит ключом `sizeCm` числом. CLI: `lab --wait` читает `rows` у `/api/queue`. Nursery `too_long_first_doc_paragraph` закрыта (87 мест) и включена в линты. Проверка: `verify.ps1` GREEN (пропущено 0).
- **Очередь: откат всех мутаторов при сбое save; Tab-доступность окна; nursery `redundant_clone` (12.12.2026, волна 6).** `load`/`mark_running`/`mark_done(_files)`/`mark_error`/`set_hold`/`start`/`pause`/`resume_item`/`try_claim`/`move_item`/`remove`/`clear_finished`: снапшот + `save_locked` + откат при Err (как add/cancel/edit); тесты `.tmp`-каталогом на set_hold/remove/mark_done/try_claim. Окно: `track_focus` у всех хелперов кнопок/чипов и точечных контролов (пул `alloc_focus` по стабильным ключам контролов) — Tab/Shift+Tab по всем разделам, Enter/Space активируют; палитра Ctrl+K с ↑↓/Enter и Esc-возвратом фокуса; F5 перечитывает снимок (`cx.notify`); +8 headless-тестов. Чек-лист selftest пересчитан по коду: **covered 120 / deferred 0 / n/a 5** (#74 — сырой ассерт `items[2].file is null` в review_test; продакшн-путь оказался чист). Линт `redundant_clone` включён в workspace после фикса всех срабатываний.
- **Очередь: откат cancel/edit без окна гонки, таймаут мостов, песочница корня диска, `ensure_dirs` CLI (12.12.2026).** `save` раздвоён на `save_locked` под удержанным замком: мутация + запись + откат — одна критическая секция для `add`/`cancel`/`edit` (откат по свежему id/полям не топчет чужую успешную правку); тесты путей ошибок без моков — каталог `.tmp` и непустой каталог `.bak` для очереди и фасада (`cancel_`/`edit_rolls_back_when_save_fails`, `cancel_returns_queue_error_when_tmp_unwritable`, `bulk_pause_returns_queue_error_when_tmp_unwritable`). Таймаут HTTP-мостов (MCP/ACP/CLI) = `max(api_timeout_sec, api_handler_timeout_sec) + 2 с` с нормализацией сервера (паритет C# Mcp.cs:15 — 30 с; раньше клиент сдавался на 5 с при живом обработчике и задаче, риск дубля); серверные сокетные 5 с не тронуты. `sandbox::under`: корень-диск и UNC-шара по C#-канону TrimEnd+sep (+ fail-closed guard пустого после среза корня). CLI `ps`/`free`/`plugins`/`selftest` зовут `Settings::ensure_dirs` при старте (закрыт остаток TODO 3.4; lab/make/mcp/acp/демон звали ранее).
- **WS-харнес: независимый оракул accept-key (12.12.2026).** Тест-сервер studio-media больше не зовёт продовый `ws_accept_key`: своя реализация SHA-1 (RFC 3174, кольцевой буфер) и base64 (RFC 4648, битовый аккумулятор) в `tests/common/mod.rs` с самопроверкой векторами RFC 6455 §1.3 и RFC 3174 — сломанный accept-key теперь краснеет на интеграционных WS-тестах (known-bugs «харнесс WS цикличность» закрыт).
- **Очередь: откат push при сбое save и закрепление projectId (12.12.2026).** `JobQueue::add` при ошибке `save()` откатывает push в памяти (контракт Err сохранён, в отличие от проглатывания save-ошибок в C# — decisions.md; тест `add_rolls_back_when_save_fails` техникой «файл-блокатор»). `load` закрепляет `projectId` восстановленного job в payload недостающего ключа (Queue.cs:90; тест `load_pins_project_id_into_payload`). Тесты-дыры media закрыты: межстрочный idle-таймаут `llm.chat` после первого кадра (`chat_idle_line_timeout_after_first_chunk`) и параллельный `put_input` с разными mtime (`put_input_parallel_distinct_mtimes_distinct_names`; mtime выставляется write-хэндлом — Windows не даёт read-only).

### Добавлено
- **Селф-тест mr-train: поток на временном репозитории (AIS-10, срез 4)** (15.12.2026). `harness\mr-train-selftest.ps1` — 19 проверок на временном репозитории с фейковым verify (реальный репозиторий и гейты не затрагиваются): start создаёт ветку от master; второй start отклоняется (одна задача — один MR); зелёный verify → merge в master + строка журнала (verdict=green, хеши base/head/merge); красный verify → ветка НЕ мержится, в журнал verdict=red; журнал append-only (первая строка не меняется); finish вне ветки задачи отклоняется; журнал по умолчанию — `aiRoot\data\mr-train.jsonl`. Запуск: `pwsh harness\mr-train-selftest.ps1` (exit 0 — всё зелёное). Loader не тронут. Scope: harness. Files: `harness/mr-train-selftest.ps1`, `CHANGELOG.md`. Refs: срез 3 (`harness/mr-train.ps1`, коммит 24ff6d6). Commit: — (см. git log).
- **Локальный MR-поток без remote: `harness\mr-train.ps1` (AIS-10, срез 3)** (15.12.2026). Правило владельца «одна задача — один MR» сохраняется ЛОКАЛЬНО: задача получает ветку `task/<Task>` от master (`-Phase start`), ветка мержится в master только после зелёного verify (`-Phase finish`; `harness\verify.ps1` — существующие гейты; красный verify → ветка НЕ мержится). Каждый прогон пишется в append-only журнал `data\mr-train.jsonl` (задача, ветка, хеши base/head/merge, вердикт гейтов green/red/conflict). Грязное дерево (отслеживаемые правки) — отказ; существующая ветка задачи — отказ; конфликт мержа — мерж отменён (`merge --abort`), ветка сохранена. Никуда НЕ пушится: у репозитория нет remote, а создание remote = пуш — запрещено правилом владельца «не пушить без моего слова» (13.12, `ses_d94990e50ffe`). Путь журнала: `<aiRoot>\data\mr-train.jsonl` (фолбэк — `<Root>\data\mr-train.jsonl`); `-Root`/`-VerifyScript`/`-Journal` — для селф-теста. Loader не тронут. Scope: harness. Files: `harness/mr-train.ps1`, `docs/decisions.md`, `CHANGELOG.md`. Refs: `istok-pack/reports/opencode-mismatch-review.md` №6 (правило «одна задача — один MR» стало нерабочим после удаления remote), инструкция владельца 13.12 `ses_d94990e50ffe`. Commit: — (см. git log).
- **Тесты файлового замка записи состояния (AIS-10, plans/08 шаг 1, срез 2)** (15.12.2026). Тесты написаны ДО кода (правило владельца «тесты до кода для логики»: красный прогон «unresolved import `filelock`» зафиксирован до модуля — в отчёте задачи). Контракты AIS-10 (правило `personal-wiki rules\state-owner.md`): (а) два параллельных захвата — второй падает с явным `Busy` (PID держателя + время захвата), последовательно и в потоке; после освобождения замок снова захватывается (не «залипает»); (б) протухший lock от мёртвого PID (настоящий завершившийся процесс) пересоздаётся с записью в журнал; битый lock-файл (PID не разобрать) — так же, с пометкой «неразборчив»; (в) запись под замком атомарна: write-temp + rename, новый текст ЦЕЛИКОМ, без `.tmp`-остатков; при занятом замке цель не портится (старое содержимое цело). Фасады: `Settings::save` и `JobQueue::load`/`add` под занятым замком — явный `Locked` (состояние очереди не меняется — откат мутатора), после освобождения — успех. 7 тестов (studio-core 5 + studio-queue 2); реальный ФС, моков нет. Loader не тронут. Scope: studio-core + studio-queue. Files: `crates/studio-core/tests/filelock.rs`, `crates/studio-queue/tests/filelock.rs`, `CHANGELOG.md`. Refs: `istok-pack/ais-pack-archive/plans/08-rust-only-migration.md` §5 шаг 1, `D:\personal-wiki\rules\state-owner.md`, срез 1 (коммит a623f9c). Commit: — (см. git log).
- **Вкладка «Расходы»: по задачам и по месяцам (BACKLOG «Цена модели + учёт денег в UI», срез 3)** (15.12.2026). Девятый раздел окна (навигация/палитра команд/Tab-кольцо — `Tab::Spend`, иконка-монета `Icon::Spend`): агрегация из ТЕХ ЖЕ данных, без нового хранилища — ядро `spend::report`/`SpendReport` (по месяцам «ГГГГ-ММ» из `time` прогонов и по темам задач, ключи отсортированы; прогон без темы — не задача), фасад `spend_report` (ридер `runs\*.json` + цены реестра `Models`, роль `rewrite`). Экран: сводка «N прогонов · N ток · X ден.», панели «ПО ЗАДАЧАМ» и «ПО МЕСЯЦАМ» строками «ключ: токены · деньги» (нет цен — «нет цен»); прогонов нет — честная пустота «Нет данных» (UIX §5), не выдумка. Тесты: ядро (группировка/сортировка/тема-пропуск), фасад (месяцы/темы из прогонов фикстуры), headless окна (пустота + сводка + обе панели). Loader не тронут. Scope: studio-core + studio-api + studio-ui. Files: `crates/studio-core/src/spend.rs`, `crates/studio-api/src/read.rs`, `crates/studio-ui/src/{lib,chrome,command}.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2, `docs/UIX.md` §5 (пустое состояние), коммиты e63b4f7/12e43d3 (срезы 1–2). Commit: — (см. git log).
- **Учёт денег: карточка задачи и статус-бар (BACKLOG «Цена модели + учёт денег в UI», срез 2)** (15.12.2026). Факт расхода (против резерва-бюджета в той же карточке) из существующих данных, без нового хранилища: ядро `spend` дополнено счётчиком прогонов с usage и `sum_runs` (записи телеметрии без токенов — не usage: usage не выдумываем); фасад: `run_records` (ридер `runs\*.json`, только настоящие запуски `is_run`), `spend_totals` (вся студия) и `task_spend` (связь прогонов с задачами — тема+рецепт: id задачи в телеметрии нет, это единственная доступная связь; `None` при отсутствии прогонов — «нет данных», не ноль). UI: карточка задачи («Очередь») — строка «факт: N ток · X ден.» (деньги по цене роли `rewrite` из реестра `Models`, та же цена, что у воркера `run_cost_micro`; нет цен — «нет цен в реестре»); статус-бар — сегмент «расход: …» (прогонов нет — «расход: нет данных»). Тесты: ядро (сумма по записям, записи без токенов пропускаются), фасад (2 теста: токены/деньги/связь тема+рецепт, пустая история — ноль без выдумки), headless окна (статус-бар и карточка: факт/«нет данных»). Loader не тронут. Scope: studio-core + studio-api + studio-ui. Files: `crates/studio-core/src/spend.rs`, `crates/studio-api/src/read.rs`, `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2, `crates/studio-core/src/budget.rs` (резерв/факт), `crates/studio-core/src/telemetry.rs` (схема runs). Commit: — (см. git log).
- **Цена модели в UI: панель harness и карточка задачи (BACKLOG «Цена модели + учёт денег в UI», срез 1)** (15.12.2026). Новый модуль `studio_core::spend` (чистый домен, без I/O): `price_per_1m_micro` (цена записи за 1M токенов = цена за 1k × 1000, целые микроединицы, без `f64`), `format_micro` (десятичная строка без хвостовых нулей), `price_text` («X ден. ед./1M вход · Y ден. ед./1M выход» или «цена неизвестна»). UI: панель harness («Создать») и карточка задачи («Очередь», деталь) показывают модель переписчика и её цену — модель по роли `rewrite` из реестра `Models` настроек (тот же выбор, что у генератора промптов фасада `generate_prompt`), иначе прежний `LlmModel`; если записи/цены в реестре нет — явное «цена неизвестна» (не выдумка; текущий `settings.json` владельца: `Models: []` — цена не показывается, это честно). Денежная единица в реестре не зафиксирована (имена полей `*MicroUsd*`) — в UI «ден. ед.»; пересчёт в рубли требует решения владельца. Тесты: ядро (5 тестов `spend.rs`: цена за 1M, формат, честный «неизвестна», usage-разбор, сумма неполна → `None`), headless окна (2 теста: «цена неизвестна» при пустом реестре; цена из реестра с ролью `rewrite`). Loader не тронут. Scope: studio-core + studio-ui. Files: `crates/studio-core/src/{spend,lib}.rs`, `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2 (пункт «Цена модели + учёт денег в UI»), `crates/studio-core/src/settings.rs` (`ModelEntry.price_*_micro_per_1k`). Commit: — (см. git log).
- **Пошаговый диалог-интервью: headless-тесты ключевых шагов (BACKLOG §2)** (15.12.2026). Пять headless-тестов `tests/ui.rs` (ввод → state → focus, правило `crates/studio-ui/AGENTS.md`): открыть диалог (кнопка «Интервью», `role=dialog`, первый вопрос общего блока), ответить + Enter → следующий вопрос (ответ в `data\interview.json`, `open=true`), «Назад» (возврат на предыдущий вопрос, ответ сохраняется) и «Пропустить» (ответ не записывается — в «неизвестно»), «Завершить» → бриф (диалог закрыт, бриф с режимом и ответом в панели harness, `open=false`), Esc (закрывает верхний слой, `open=true` — прерванный), восстановление прерванного диалога (состояние из файла: режим/индекс/ответы — диалог открыт без клика, на своём вопросе). Попутно `aria_label` у поля вопроса и блока брифа (тесты читают текст через AccessKit). Полный прогон: `cargo test --workspace` зелёный. Scope: studio-ui. Files: `crates/studio-ui/tests/ui.rs`, `crates/studio-ui/src/lib.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2, `crates/studio-ui/AGENTS.md` (headless-тесты). Commit: — (см. git log).
- **Пошаговый диалог-интервью: бриф + восстановление прерванного диалога (BACKLOG §2)** (15.12.2026). Финальный шаг диалога подключает существующее переписывание брифа (не дублирует): «Завершить» собирает бриф из ответов (вопрос → ответ; без ответа — «неизвестно» + сводка «Неизвестно: N пунктов» — правило скилла), показывает его в панели harness и передаёт в генератор общим шагом `rewrite_idea` (тот же, что у кнопки «Переписать бриф»; переписчик недоступен — честный статус, бриф виден). Состояние диалога живёт в файле состояния студии `data\interview.json` (правило «состояние живёт в файлах», `personal-wiki rules state-owner`): режим, индекс вопроса, ответы, флаг `open`; прерванный диалог (Esc/клик мимо) восстанавливается при следующем запуске — поле получает сохранённый ответ и фокус. Битый файл — копия `interview.json.bad` и явный отказ (образец keep.json; молчаливый дефолт запрещён). Фасад: `interview_state`/`interview_save` (атомарная запись tmp+rename, замок `interview_gate`). Тесты: круг состояния через файл, битый файл → .bad + отказ, бриф с «неизвестно». Scope: studio-api + studio-ui. Files: `crates/studio-api/src/{lib,read,interview}.rs`, `crates/studio-ui/src/{lib,interview}.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2, `D:\personal-wiki\rules\state-owner.md`, образец keep.json (read.rs). Commit: — (см. git log).
- **Пошаговый диалог-интервью: вопросы по режимам (BACKLOG §2, матрица скилла `harness-interview`)** (15.12.2026). У диалога свой набор вопросов на режим — план/задача/фича/очистка (те же режимы, что у кнопки «Режим» панели harness, коммит 200a1b2): общий блок банка `reference.md` (что делаешь / кто пользователь / что считается готовым / главный риск / язык — условия остановки SKILL.md) + режимная тройка из структуры соответствующего `PROMPT_SYSTEM_*` (план: шаги/критерии/откат; задача: результат месяца/границы/горизонт года; фича: сценарий/поведение/скоуп; очистка: текст/что сохранить/структура). `questions_for(mode)` сворачивает неизвестный режим в «задача» (как `prompt_system` фасада); смена режима сбрасывает индекс диалога на первый вопрос; заголовок и прогресс «Вопрос N из M» — по набору режима. Тесты: у каждого режима свой набор (общий блок + режимная часть, id уникальны, ≤12 — правило скилла), `questions_for` по строке. Scope: studio-ui. Files: `crates/studio-ui/src/{lib,interview}.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2, скилл `.agents/skills/harness-interview/{SKILL,reference}.md`, коммит 200a1b2 (режимы «Подробно»). Commit: — (см. git log).
- **Пошаговый диалог-интервью в окне: каркас оверлея (BACKLOG §2, скилл `harness-interview`)** (15.12.2026). В окне появился модальный диалог вопрос-ответ в стеке `Overlay` (вариант `Interview` — система оверлеев палитры/просмотрщика, коммиты 00a044d/341265f, НЕ новая): кнопка «Интервью» в панели harness открывает диалог (подложка + `role=dialog`, клик мимо закрывает), вопрос → поле ответа → следующий вопрос; кнопки «Назад»/«Пропустить»/«Завершить», Enter — следующий вопрос (на последнем — завершить), Esc закрывает верхний слой стека (фокус — на кнопку-источник). Вопросы — общий блок банка скилла (`reference.md` №1, 2, 4, 6, 7: что делаешь / кто пользователь / что считается готовым / главный риск / язык), рекомендация — первый вариант; пустой ответ не записывается (правило скилла: нет ответа → «неизвестно», а не догадка). Состояние диалога (индекс, ответы) — в памяти Shell; файл состояния и восстановление прерванного диалога — следующий срез задачи. Тесты: банк вопросов (правила скилла ≤12, рекомендация первая), кламп индекса, пустой ответ ≠ догадка. Loader не тронут. Scope: studio-ui. Files: `crates/studio-ui/src/{lib,interview}.rs`, `CHANGELOG.md`. Refs: `istok-pack/BACKLOG.md` §2, скилл `.agents/skills/harness-interview/SKILL.md`, коммиты 00a044d/341265f (стек оверлеев). Commit: — (см. git log).
- **UI P0-аудита, пункт 1: видимый фокус клавиатуры** (15.12.2026). В studio-ui не было ни одного focus-стиля (комментарий `button()`: «визуально фокус не отличается») — владелец не видел, где находится с клавиатуры. Решение без рефакторинга отрисовки (в BACKLOG.md пункт оценён как L из-за `FocusHandle::is_focused` с `&Window`): ключ контрола в фокусе считается один раз в начале кадра (`refresh_focus_key` — опрос пула `dyn_focus` и статических хэндлов через `is_focused(window)`), хелперы получают `FocusStop { handle, focused }` и рисуют ринг 2 px акцентом (токен `FOCUS_RING_PX`; у primary-кнопок — контрастный, т.к. рамка уже акцентная). Смена фокуса перерисовывает кадр сразу (`observe_pending_input`). Ринг: кнопки/чипы/фильтры, навигация (боковая + нижняя полоса), пилюля темы, строки очереди, карточки рецептов и сравнения, чекбоксы «Хочу», кнопки шапки. Пункты палитры: фокус = выбор (акцентная рамка + заливка), отдельный ринг не нужен. Поля ввода (gpui-kit `Input`) — отложены: `field()` свободная функция без доступа к состоянию Shell, ринг потребует смены сигнатур ~10 вызовов (зафиксировано в отчёте задачи). Тест `tab_focus_tracked_for_visible_ring`: Tab-порядок = порядок в дереве, ключ отслежен и совпадает с фокусом AccessKit. Scope: studio-ui. Files: `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/reports/ui-design-v6-element-gaps.md` (P0 #1, §15–16), MASTER-HANDOFF §17.5, BACKLOG.md §2 (оценка L). Commit: — (см. git log).
- **UI P0-аудита, пункт 5: просмотрщик результата (открыть/скопировать путь/избранное)** (15.12.2026). Клик по карточке «Результатов» открывает модальный просмотрщик (`Overlay::Viewer` в Esc-стеке, `role=Dialog` + подложка как у палитры): имя файла, путь, состояние; действия — «Открыть» (системная программа, фасад `open_path`), «Скопировать путь» (системный буфер gpui), «Показать в папке» (reveal), «В избранное»/«Убрать из избранного» (штамп keep через фасад `keep_set`/`keep_stamped`, `data\keep.json`), «Закрыть» (Esc). Действия с файлом видны только когда файл на месте (иначе фасад честно откажет); путь копируется всегда. Клик по карточке больше не reveal-ит (reveal остался чипом под карточкой). Минимальная версия: встроенного превью изображения в просмотрщике нет (полировка P1). Тест `result_viewer_actions_and_esc_close`: role=dialog, буфер обмена после «Скопировать путь», keep.json после штампа, Esc закрывает. Scope: studio-ui. Files: `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/reports/ui-design-v6-element-gaps.md` (P0 #5, §7, §13), MASTER-HANDOFF §17.5–17.6 (вопрос 9). Commit: — (см. git log).
- **UI P0-аудита, пункт 2: Esc-стек оверлеев и лист инспектора как диалог** (15.12.2026). Независимые флаги `palette_open`/`inspector_open` заменены стеком модальных оверлеев (`Overlay::Palette` / `Overlay::InspectorSheet`): Esc закрывает ВЕРХНИЙ слой стека, а не «палитру, иначе лист». Фокус-возврат: палитра — на раздел-источник (как раньше), лист — на кнопку «Что будет использовано» (хэндл жив в пуле `dyn_focus`; раньше лист фокус не возвращал вовсе — разрыв аудита §16). Лист инспектора объявлен диалогом (`role=Dialog` + `aria_label` «Инспектор»); порядок кадра: лист ниже палитры (под лист палитра не открывается — накрыта). Тест `esc_closes_top_overlay_first`: лист + палитра поверх, первый Esc закрывает палитру (лист остаётся), второй — лист; role=dialog листа. Scope: studio-ui. Files: `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/reports/ui-design-v6-element-gaps.md` (P0 #2, §13, §16), MASTER-HANDOFF §17.5. Commit: — (см. git log).
- **UI P0-аудита, пункт 3: подложка палитры команд, `role=dialog`, клик мимо закрывает** (15.12.2026). Оверлей палитры получил затемняющую подложку (v6 `.cmdk-back`): новый токен темы `SCRIM_OPACITY` (0.625, точно представим в f32/f64 — сверка с `pixel.json` при EPS 1e-9) + секция `scrim` в `pixel.json`; цвет подложки — `palette.bg` с этой непрозрачностью. Панель палитры объявлена диалогом (`role=Dialog` + `aria_label` «Палитра команд» — экранный диктор понимает модальный слой); подвал палитры дополнен подсказками «↑↓ — выбор · Enter — перейти» (Ctrl+K переключает). Клик мимо панели закрывает палитру: GPUI шлёт клик всем hitbox-ам под курсором (не только переднему), поэтому панель гасит клик `stop_propagation` — подложка слышит только клики мимо панели (иначе клик по инпуту палитры закрывал её же). Тест `palette_dialog_role_and_backdrop_closes`: role=dialog + имя, подложка на месте, клик в угол закрывает. Scope: studio-theme + studio-ui. Files: `crates/studio-theme/src/tokens.rs`, `crates/studio-theme/theme/pixel.json`, `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/reports/ui-design-v6-element-gaps.md` (P0 #3, §12–13), MASTER-HANDOFF §17.5. Commit: — (см. git log).
- **UI P0-аудита (пункты 2–4): подтверждения разрушительных действий, фокус-ловушка палитры, Esc-возврат** (15.12.2026, коммиты 005ef45, a66da4c, 6275812 + тест этого коммита). «Убрать» в очереди, «Очистить завершённые» и удаление идеи «Хочу» — в два шага: первый клик показывает вопрос («Точно убрать?», «Точно очистить?», «Точно?»), второй выполняет (состояние `pending_confirm` по ключу контрола). Палитра команд: Tab/Shift+Tab листают команды вместо ухода фокуса в фон (фокус-ловушка), Ctrl+K стал переключателем (повторный закрывает). Headless-тесты: `queue_remove_needs_second_click`, `queue_clear_needs_second_click_and_keeps_waiting` (первый клик не трогает строки, второй убирает только завершённые — waiting остаётся), двухшаговое удаление в `wishlist_add_toggle_remove`. Других разрушительных действий в окне нет: сброса настроек и удаления рецептов в UI пока нет (P1-разрывы аудита). Scope: studio-ui. Files: `crates/studio-ui/src/lib.rs`, `crates/studio-ui/tests/ui.rs`, `CHANGELOG.md`. Refs: `istok-pack/reports/ui-design-v6-element-gaps.md` (P0 #2–4), MASTER-HANDOFF §17.5. Commit: — (см. git log).
- **A1/A2 целиком: генератор и pending ask в окне, гейтинг HTTP, CLI ask** (13.12.2026). Окно: кнопка «Сгенерировать промпт» (kind по рецепту, результат — в поле брифа), панель harness (чекбоксы скиллов канона, «Собрать»/«Записать» в AiRoot), баннер pending ask на всех вкладках с кнопками «Разрешить»/«Отклонить». HTTP: `POST /api/run` и `/api/free` под политикой ask отвечают 202 + askId (действие не выполняется), повтор с `X-Ask-Id` после resolve — одноразово (consume, argsHash+action сверяются); MCP/ACP мосты после своих разрешений подтверждают pending и повторяют сами. CLI: `aistudio-rs ask list|resolve|wait`, `make --ask-id`. Политика манифеста B3: гейты обязательны (16 имён из verify.ps1), хуки build-check рекомендованы и выключены до первого зелёного verify. Решения A7 (random_key/put_input) зафиксированы в decisions.md. Проверка: verify GREEN (0 пропущено).
- **Harness-генератор MVP + HTTP ask-канал + Range для `/api/file`** (13.12.2026, интеграция параллельных сессий savant/muse). Генератор: `generate_prompt`/`harness_manifest`/`apply_harness` в фасаде (переписчик — настроенный LLM-бэкенд, скиллы только из канона, запись только внутри `AiRoot` с `force`), эндпоинты `/api/prompt-generate`, `/api/harness-manifest`, `/api/harness-apply`, MCP `prompt_generate`/`harness_generate` (apply через MCP не выставлен). Ask-канал: pending permissions в Guard (кап 32, срок из `AcpPermissionTimeoutSec`, fail-closed), `POST /api/ask` → 202, `GET /api/ask`, `POST /api/ask/resolve`; в защищённые действия пока не встроен (бэкенд канала). Range: один диапазон, 206 + `Content-Range`, seek+take, 416 на невалидный; песочница `/api/file` проверяется первой.
- **MCP `free_pc` + ACP `session/load` + тост инцидентов** (13.12.2026, остаток 7.5/7.6/7.9). free_pc: Worker::stop_now (токен прогона в фасаде, отмена через гонку sink↔cancel), `POST /api/free` (осознанное исключение правила 4; routes-gate план синхронизирован, маршрутов 20 GET + 28 POST), выгрузка живых движков, proc-kill ролей колбэком из cli; free_pc в protected у guard. ACP session/load: транскрипты сессий в `logs/acp-sessions/*.jsonl` (best-effort), replay user/update-событий, capability `loadSession: true`, счётчик id продолжается от файлов. Тост watchdog: стартовый при непустых инцидентах + всплывающий при росте журнала (автоскрытие 6 с), индикатор «Инциденты» в health.
- **Шаги 0–1 эскиза быстрых тестов: тайминги гейтов + `harness/fast.ps1`** (13.12.2026). verify.ps1 меряет длительности (итог `gate durations:` в консоль и verify.log); fast.ps1 — T1 affected-проверки по графу из Cargo.toml (core→все потребители честно; fail-safe на весь workspace при корневых изменениях), опциональный общий `CARGO_TARGET_DIR` для worktree. Прогоны: core-дифф 57 с (8 крейтов), ui-дифф 26 с (ui+cli), пустой дифф — exit 2 с подсказкой. Полный verify не заменяет (см. harness-internals §2.9).
- **Описания скиллов: валидатор 27/27** (13.12.2026). skill-creator quick_validate по всему канону: исправлены невалидные YAML-двоеточия в 7 описаниях и превышения лимита 1024 (claude-api, diagram-design, test-authoring уплотнены).
- **Selftest: секция 0 доведена до полного C#-реестра; nursery-группа `missing_const_for_fn` включена (12.12.2026).** Добавлены строки KeepTest (автоуборка на настоящем фасаде; возраст файлов — pwsh-проставление creation-time + `since`, техника api-теста), RefineTest (GLB-концепт/raw/отчёт в temp; ассерты :223–232) и N6×3 (приоритет проектного промпта, promote-SHA, telemetry mode/kind) — имена и порядок дословно SelfTest.cs:23–49; живой прогон «ВСЁ OK», SKIP только окружение. Линт `missing_const_for_fn` включён в `[workspace.lints.clippy]` после механического `clippy --fix` по workspace (verify `-D warnings` зелёный); остальные nursery-группы — по одной на задачу (TODO).
- **Selftest: FilmTest и Lesson #117 в секции 0 (12.12.2026).** Строка «ролик: пропуск готовых шагов, пауза, стоп сейчас» дословно C#: фикстура-дубль, пять прогонов `run_steps` через локальный `Runtime::block_on`, ассерты :533–550 (пауза, «стоп сейчас» с отпусканием VRAM-гейта, продолжение без пересчёта, готовое не пересчитывается, изменённый вход → пересчёт); tokio/tokio-util добавлены прямыми зависимостями studio-cli. Lesson #117: вместо фабрикации SourceFile — temp-проект и настоящий `ReadFacade::lesson_project_files` (bin/obj исключены, табы → пробелы, `Lines[6]` дословно).
- **Хвост сессии 12.12 доведён до зелёного verify (12.12.2026).** Предыдущая сессия оборвалась на переполнении контекста посреди Film-раннера и reduced-motion (clippy красный, verify не запускался, ~60 файлов «ждали коммита»). Доведено: Film-раннер (`film.rs`) — clippy-чистка без смены поведения (алиасы колбэков с lifetime-параметрами, `mem::take` вместо клона снимка, `Option<Instant>` вместо `now-2s`, `() = cancel.cancelled()` по прецеденту studio-media, ручной `impl Future` в тесте с точечным allow — RPITIT-трейт не выражает `async fn`); reduced-motion — флаг `animations_enabled` фасада проведён в лоадер окна без захвата `self` в `'static`-замыкание; `read.rs` — doc-бэктики, `#[must_use]` у `open_app`, `addr_of_mut!` в реестре. Итог: `cargo clippy --all-targets -D warnings` и `pwsh harness/verify.ps1` GREEN (пропущено 0), workspace-тесты зелёные.
- **Seed `projects.json` при старте демона + Unicode-find проектов (12.12.2026).** `daemon::prepare` пишет Seed на диск при отсутствующем/битом файле (паритет Projects.cs:41–43; фасад 6.0b остаётся read-only, сбой записи — предупреждение, не отказ старта; тест `prepare_seeds_projects_file_when_missing`). `projects::find` — Unicode-lowercase с обеих сторон, как `resolve` (follow-up ревью 904dc190 MINOR-3 закрыт; тест «ОБЩИЙ»→«Общий», дубль по имени в другом регистре теперь ловится как в C#).
- **KillTreeRunTimeoutSec, prose-тест pixel.json, START.bat → нативное окно (12.12.2026).** Хардкод 30 с у `taskkill` вынесен в ключ конфига `KillTreeRunTimeoutSec` (дефолт 30) и проброшен во все вызовы `kill_tree`. Тест `pixel_json_prose_fields_present` ловит пустые `dither.impl`/`contrast.note`. Тест паузы очереди усилен (Auto=true элемент, ассерт !Auto не вакуумен). `START.bat` открывает нативный `aistudio-rs-ui.exe` вместо браузера на :8191 (решение владельца 2026-12-06); живой smoke окна — за владельцем.
- **Lesson, срез 2: сценарий из ответа модели (12.12.2026).** Core: `Parse` (strict — проблемы списком и частичный скрипт, не только пустой; нестрогий — транслит голоса и заголовки вместо битых ссылок), `Ref` (фрагмент файла по границам с клампами и предупреждением о >16 строках), `Schema` ответа, `Speakable`-транслит (диграфы/аббревиатуры), `Clean` обёрток модели, `DemoLines` и `Props` шаблона (кадры по timing, главы). Selftest: проверка сценария больше не SKIP.
- **Lesson, срез 1: конспект и файлы проекта (12.12.2026).** Core `lesson`: `CondenseDoc` (сжатие по разделам с сохранением заголовков и сценария/итога/вывода целиком), `UserMessage` (бюджет файлов 40000, демо/доп. материал с отрезкой), `Cut`; фасад `lesson_project_files` (только *.cs без bin/obj и ссылок, Program.cs первым, макс. 12). Selftest: проверка конспекта больше не SKIP. Исполнение уроков (LessonFilm: сценарий/кадры/монтаж) — следующий срез.
- **Live-прогресс воркера: percent/stage/total/quietSec (12.12.2026).** `EngineSink` получил progress-колбэк (C# `Live.Stage`): переписчик стадии 1–2, генерация — общий процент по вариантам и нодам ComfyUI; воркер держит общий `LiveProgress` с фасадом, снапшот running-строки отдаёт `stageIndex/stage/percent/total` (формула Dashboard.cs:567–569) и `quietSec`, `leftSec` — по формуле total>12 (темп elapsed) / film по весам; MCP `queue_status` показывает «идёт {total}% · {stage} · осталось ≈ {leftSec} с».
- **Лоадер конвейера, GraphUi для холста, пиксель-куб GLB (12.12.2026).** UI: компонент лоадера по референсу владельца (адаптация под пиксель-стиль: стадии-пилюли Очередь→Генерация→Проверка→Готово, пиксель-куб по треку прогресса, дизер 4×4 на неопределённой загрузке; reduced-motion квантует куб на границы стадий) — в превью изображений и в инспекторе идущей задачи; GLB без превью показывает пиксель-куб вместо пустой заглушки. Core `graph`: перенумерация нод и сборка UI-графа для холста ComfyUI (GraphUi.cs дословно), sink пишет `_последний.json` (+keepAs по вариантам) и шлёт перенумерованный граф в ComfyUI.
- **Прогресс очереди: expectedSec/startsInSec/leftSec (12.12.2026).** Снапшот и `queue_status`: оценка по истории запусков (`Eta.PerVariant` — медиана последних 200 runs, кэш 1 мин; для voice делитель всегда 1), `runnable`, накопление `startsInSec` для ждущих и тоталы `leftSec/leftSecRunning` (Dashboard.cs:541–615). На момент среза — без Live-процента; percent/stage/total/quietSec добавлены следующим срезом Live-progress (см. выше).
- **Refine3D: «Доработать» GLB (12.12.2026).** Порт Refine.cs: `GET /api/refine/info` (концепт/raw из inputs, отчёт Blender, промпт прошлого запуска из runs, советы по цифрам) и `POST /api/refine` с ветками look (правки вида переписчиком) / mesh (детализация по концепту) / size (сырой GLB, только Blender) — тексты и поля дословно Dashboard.cs:307–355. Маршрутов: 20 GET + 27 POST.
- **Ctrl+C в `make --wait` (12.12.2026).** Обработчик консоли (`windows-sys`, SetConsoleCtrlHandler): Ctrl+C отменяет задачу через `POST /api/queue/cancel`, печатает «CANCELLED», exit 130 (Program.cs:1432).
- **Bulk «Голос…» с полным SetVoice (12.12.2026).** Проверка голоса в библиотеке и его рецепта до правок; per-item правила QueueOps.cs:55–71 (film с готовым шагом «голос» — отказ, не-tts/film — отказ, тот же голос — отказ); payload + пересборка Job под новый голос для не-film с откатом payload при отказе сборки; film — только payload. (Ранее ops писал только payload.)
- **Plugins.Append/Check сверены с C# (12.12.2026).** Обход папок, валидация манифестов, ClassTypes графов и битый object_info уже были портированы; исправлен формат MinVram под C# `{0.#}` («16 ГБ», не «16.0 ГБ») + тест.
- **Mesh-ветка BuildJob: чистые проверки (12.12.2026).** Портированы Program.cs:292–308: неизвестный уровень детализации — отказ с составом уровней; `sizeCm` вне 1…1000 — отказ; `rawMesh` только существующий `.glb` внутри общего output; `refine` как есть; идея из имени картинки без штампа загрузки. Поля `size_cm/raw_mesh/refine` в BuiltJob и payload-маппере.
- **HTTP-hardening парсера запросов (12.12.2026).** Дубль заголовка `Host` → 400 (RFC 9110 §3.2, follow-up 7.2 MINOR-3) и `Content-Length` с ведущими нулями («005») → 400 (§8.6, NIT-1) — защита от рассинхрона парсеров на loopback-поверхности демона.
- **Цикл воркера в демоне + retry_item (12.12.2026).** Демон крутит воркер по образцу C# `QueueWorker` (Program.cs:336–345): поток каждые 400 мс зовёт `Worker::step` с реальным `MediaEngineSink` и VRAM-шлюзом из конфига; задача исполняется только при запущенной владельцем очереди (▶) или auto — самозапуска нет. Фасад: `queue_arc()` для цикла, `retry_item` (Program.cs:327–333: payload клоном, группа оригинала, `startNow` → auto, новый элемент). Прогресс/этап/ETA закрыты следующими срезами (см. выше).
- **Песочница Lab: кандидаты промптов, A/B, promote/rollback (12.12.2026).** Порт `Lab.cs` + CLI `aistudio-rs lab list|ab|promote|rollback`: кандидаты `labs\prompts\<цель>.vN.md` с целью по приоритету генерации (проект → `app\prompts` → плагин; два владельца без общего файла — неоднозначно); A/B — две задачи с одним сидом через демона (`POST /api/run`) + карточка в «Сравнить» с привязкой к проекту и SHA-256 кандидата; promote только при победе кандидата, карточках одного проекта и неизменном содержимом (SHA сверяется), с бэкапом в `labs\backups` и строкой в `history\promote.log` (SHA обеих сторон); rollback — последний бэкап, цель только в песочнице записи. Selftest: LabTest в секции 0 и живая проверка «песочница» вместо SKIP.
- **MCP: инструменты поверх портированных доменов (12.12.2026).** `pc_health` (индикаторы из снимка health демона; без снимка — честный текст, не выдуманные данные), `whats_running` (карточки `/api/services`: генератор/переписчик/голос), `recent_files` (фильтр по теме/виду/лимиту поверх `/api/library`, промпт обрезан до 120 символов — Mcp.cs:225–232), `review_create`/`review_result` (создание в «Сравнить»; текст решения владельца дословно Mcp.cs:238–269 — обе ветки items/summary/ranking и pairs/tally). Все — тонкий мост в демона по HTTP, как остальные инструменты. `free_pc` не портирован: нужен action-путь владельца (TODO 7.5). Инструментов в `tools/list`: 14 (12 паритетных + 2 харнеса).
- **Keep + Gallery (12.12.2026).** Штампы «★ Важно»: план уборки по реестровым
  защитам (голоса/сравнения/очередь/проекты), автоуборка в `_trash-auto` при
  старте демона (лог `autoclean.log`, спутники и пустые папки — как C#),
  `keep.json` с `.bad` при битой записи; библиотека показывает штампы и сроки.
  Gallery: миниатюры ffmpeg в `D:\dev-cache\aistudio-thumbs`, meta из
  sidecar/PNG-tEXt/MP4/takes.json/сравнений/голосов, cleanup-кандидаты
  (тесты/отклонённые/дубли), trash в `_trash-auto` вместо Корзины (отклонение
  зафиксировано в коде). Эндпоинты: keep/info, keep, trash, cleanup,
  cleanup/apply, meta. Маршрутов: 19 GET + 26 POST.
- **Dashboard-хвост: history/library/projects/settings/upload/open (12.12.2026).**
  `GET /api/history` (runs с filesNote), `GET /api/library` (галерея output
  без Keeper-штампов — домен Keep следующим срезом), `POST /api/settings`
  (SaveSettings-подмножество дословно: rewriteMode/defaultCount clamp 1–8/
  comfyArgs только флаги/autoJudge), CRUD проектов (add/update/activate/delete
  с записью реестра; занятый очередью проект не удаляется), `POST /api/upload`
  (в runs/uploads), `POST /api/open` (Проводник только для разрешённых путей).
  Маршрутов: 16 GET + 22 POST.
- **SelfTest-порт (12.12.2026).** `aistudio-rs selftest [--full] [--only <рецепт>]`:
  секции 0–5 по C# (очередь/bulk/проекты/сравнение/телеметрия/аудит C1/C2/C4/C6/N3,
  файлы программ, проверка рецептов и плагинов, Ollama, диск/GPU; `--full` ставит
  задачи в очередь на эфемерном демоне). Домены без порта (Film/Lesson/Keep/Lab/
  Refine) — честный SKIP. Попутно найден и исправлен parity-баг C1 в
  `load_recipes`: keyless-фильтр после whole-parse пути (Recipes.cs:104–111).
- **Переписчик Claude + стадии RunItem 1–2 (12.12.2026).** `ClaudeCli`
  в studio-media (поиск exe, auth-статус с кэшем, `claude -p` без инструментов,
  таймаут/kill); sink выполняет стадии clean→бриф и промпт-под-модель
  (Claude или Ollama по режиму, prompt-файлы с брендом/проектом, `Extras`,
  vary-варианты, ApplyAnswer для TTS) — тексты и ошибки дословно C#;
  `SinkOutput` несёт brief/prompt/rewriter в телеметрию. EnsureLlm
  (автоподъём Ollama) не портирован — нет переписчика → отказ с причиной.
- **Воркер: реальный EngineSink (12.12.2026).** `MediaEngineSink` в
  studio-api: VRAM-действия по плану media, Comfy-прогон по вариантам
  (патч графа, seed, аспект, `recipe.set`, входная картинка, копирование
  в output с дедупом `_v1/_2`), TTS-скрипт (строки из идеи, сбор wav,
  zero-wav провал), mesh/film — честный отказ до своих срезов, none —
  пустой результат. Шаг воркера перечитывает film-задачу на ▶
  (`restore` из payload, Program.cs:379). Rewrite-стадии 1–2 (чистка/
  промпт) — следующий подсрез RunItem.
- **Голоса и словарь озвучки (12.12.2026).** Домены `Voices.cs`/`Dict.cs`:
  ядро `studio-core::{voices,dict}` (модель голоса, Args, FindSame, slug;
  ToPlus/валидация словаря дословно), фасад — CRUD голосов
  (`app\voices\<id>.json`, дубль по FindSame), словарь (stress/replace,
  запись через `.tmp`), `dict_prepare` через `tts_prep.py`; HTTP
  `/api/voices*` + `/api/dict*`; MCP `voices_list`/`voices_add`/
  `tts_prepare`/`dict_add`; `ApplyVoice` в BuildJob (Program.cs:279–287:
  голос переключает рецепт, unknown — отказ до постановки). Удаление голоса —
  файл, не Корзина (отклонение от C# зафиксировано в коде).
- **Сравнения: запись вердиктов Reviews (12.12.2026).** Чистая логика C#
  `Reviews.cs` в `studio-core::reviews` (create-валидация, SetPair/SetItem,
  викторина Elo K=32, Decide с tally/summary — тексты дословно); фасад —
  detail/create/pair/item/match/decide/reopen/allows/prune с одним замком и
  записью `.tmp`→rename под `app\reviews\`; HTTP `/api/reviews*` (6 POST +
  GET-список); экран «Сравнить» — деталь парами/наборами, вердикты кнопками,
  рейтинг, решение с комментарием. Маршрутов: 12 GET + 10 POST.
- **Плагины: Append+Check и команда `plugins` (12.12.2026).** Обход
  `app\plugins\<id>\plugin.json` в фасаде (`append_plugins` + `plugin_check`
  дословно по Recipes.cs: файлы графов/промптов, ноды по object_info и
  class_type графов, MinVram при известной GPU, модели Uses и лицензии
  правила 3); битые плагины — в broken с причинами. CLI `plugins` —
  отчёт `Plugins.Report` с кодом возврата 1 при проблемах.
- **CLI `ps` и `free`/`stop` (12.12.2026).** `ps` — таблица студийных процессов
  и видеопамяти на studio-proc (паритет C# `ShowProcs`, Program.cs:1163);
  `free`/`stop` — выгрузка моделей Ollama/ComfyUI + закрытие ComfyUI/Озвучки
  (`FreeAll`, Program.cs:1206), очередь проекта не трогается. studio-proc
  подключён к cli (ui/api его по-прежнему не видят).
- **Живой health «Что работает» (12.12.2026).** Снимок приносит cli-refresher
  поверх studio-proc и кладёт в фасад (граница api→proc сохранена): GPU
  (занято/температура/троттлинг), RAM, диск, живость движков по портам,
  загруженные модели Ollama, процессы-роли. Индикаторы по порогам `health_*`
  из конфига (Health.cs дословно по текстам), эндпоинты `/api/health`
  (расширен) и `/api/services`, экран «Что работает» рендерит строки и службы;
  без продюсера — прежний честный NoData. Маршрутов: 11 GET + 4 POST.
- **Очередь: owner-операции ядра (12.12.2026).** `start`/`pause` групп,
  `try_claim` (гонка NextRunnable→старт закрыта; воркер на нём), `move_item`
  (up/down/next дословно C#), `remove`, `clear_finished`, `resume_item`
  (Auto=true), счётчики — в `studio-queue` + фасад + кнопки окна
  («▶ Всё/⏸ Всё/Очистить», сдвиги в деталях). HTTP-маршрутов НЕТ (правило 4).
- **Телеметрия прогонов (12.12.2026).** Порт `Telemetry.cs` в
  `studio-core::telemetry` (kind/retryable/record/is_run/no_files_note/slug
  дословно); воркер пишет `app\runs\*.json` best-effort после каждого шага
  (поля sink'а — пустые до реального движка, не выдумываются).
- **Очередь: двойной клик в детали (12.12.2026).** `on_mouse_down` +
  `click_count>=2` (нативного dblclick в gpui-pre нет; счётчик ставит
  Windows-платформа): выбрать строку и открыть инспектор строки (на узком
  окне — лист). Превью результатов: у `img` — честные loading/fallback
  («загрузка…» на время декода, «без превью» для недекодируемого файла);
  единственная async-загрузка UI — сами картинки.

### Исправлено
- **Очередь: постановка без Load падала NotFound (12.12.2026).** `JobQueue::save`
  писал `.tmp` в отсутствующий каталог `queue\` (каталог создавал только `load`,
  Queue.cs:78): тест `enqueue_apply_voice…` падал на `fs::write(.tmp)`. Теперь
  `save()` сам создаёт родительский каталог (ошибка — `QueueError::Io` с путём).
- **Жёсткое ревью среза v6 (12.12.2026, изолированный ревьюер) — Major №1/№2 закрыты.**
  Дизер-прогресс очереди был одной строкой Bayer (y=0: шкала насыщалась на 66%) —
  теперь все 4 строки, доля клеток ≈ проценту (юнит-гвард). Кнопки рейла/инспектора
  шапки получили Tab-остановки и Enter/Space (были mouse-only, нарушение scoped-AGENTS).
  Миноры: шаги по статусу (running/skipped, процент done+skipped), wrap точек,
  big-кнопка сжимается на узком окне, тест групп Настроек читает заголовки дословно.
  Добивка того же ревью: текущий шаг-точек — первый незавершённый (waiting до
  running тоже подсвечен), error-шаг красится статусом; `fuzzy_score` при прямом
  вызове нормализует регистр и пробелы как `filter` (+тест), подсветка İ-строк
  честно пропускается; big-кнопка — кегль 16 (v6 `.btn.big`). Заодно:
  `JobQueue::save()` создаёт родительский каталог перед записью `.tmp`
  (тест apply-voice падал NotFound, если каталог удалён после load).

### Добавлено
- **Очередь: фильтр по группам + роуминг (12.12.2026).** Чипы групп из снимка
  (v6), ↑/↓/Home/End двигают выбор с клампом (UIX §6) — чистая логика в
  `studio-ui/src/queue.rs` (`group_names`, `row_matches_group`, `roam`) + тесты.
- **Настройки 6.4b: правка двух полей (12.12.2026).** `default_count` (диапазон
  ядра 1–100) и `rewrite_mode` (auto|local|web|raw): валидация в core
  (`Settings::validate_editable`), фасад `Mutex<Settings>` + `update_*`
  (валидация → атомарная запись → память; отказ не трогает ни то, ни другое),
  UI — инпуты с «Применить» и статус-строкой. Негативные тесты в core/api/UI.
- **Результаты: превью картинок (12.12.2026).** `img(Path)` gpui-kit для
  png/jpg/gif/webp/svg внутри песочницы; прочим файлам — плейсхолдер.
  Хелперы `is_image_file`/`preview_path` в `studio-ui/src/results.rs`.

### Изменено
- **Дизайн v6 (HTML-витрина `studio-rs-design-v6`, v4.3) перенесён в GPUI (12.12.2026).**
  Палитра «dusk» (индиго/coral) заменена tessl+rust: `pixel.json` + `tokens.rs` —
  bg `#0a0a0c`/`#f4f2ef`, акцент per-theme `#f5531d`/`#bd3a06` (+deep, on_accent),
  `line_strong`, ok/err v6, cream-shade decor; контраст-гейт 12 пар × 2 темы,
  реестр цветов 26. UI: PillSwitch-визуал темы (трек+куб), кнопки рейла и
  инспектора в шапке, fuzzy-палитра Ctrl+K с подсветкой букв, Ctrl+Enter в
  «Создать», steps-точки и дизер-прогресс очереди, большая кнопка 256×48,
  группы «Настроек». Написан `DESIGN.md` порта (токены/каркас/компоненты/
  отложенное без имитации: живой health, вердикт A/B, превью, скелетоны —
  нужны методы фасада). Headless-тестов UI: 40.

### Добавлено
- **Каркас окна перестроен по `docs/UIX.md` (10.12.2026).** Верхние вкладки заменены
  навигацией слева: шапка 48 (логотип-котик-слизень, проект, «Команды», тема), навигация
  200 px (рейл 56 на компактном окне, нижняя полоса на узком), рабочая область ≥ 320 px,
  инспектор 320 px («что будет использовано»; на узком — лист), статус-строка 28 px.
  Брейкпоинты 375 / 768 / 1280 — `layout.rs`, тесты на каждый размер. Шкала отступов
  доведена до 2/4/8/12/16/24/32 (`tokens.rs` + `pixel.json` + два теста). Новые элементы UX:
  палитра команд `Ctrl+K` с фильтром и Esc (`command.rs`), список рецептов строками 44 px,
  «Очередь» master–detail с выбором строки, пиксельные иконки 5×5 и дизер-линейка
  (`chrome.rs`). Новый раздел «Хочу» — настоящий CRUD идей в `AppDir\wishlist.json`
  (`studio-api::wishlist`: add/remove/toggle, атомарная запись tmp+rename, битый файл —
  причина владельцу; 3 теста). Окно по-прежнему только читает данные через `ReadFacade`,
  ▶ и запуск движков отсутствуют (правило 4). Headless-тесты: 36 (5 новых). Вход для GLM
  по пикселю/3D/параллаксу — `docs/UIX-GLM-BRIEF.md` (промпт, файлы, 10 анализов, вопросы).
- **UX/UI окна спроектирован заново (10.12.2026).** Запрос владельца: «фото UI нравятся, но
  UX, отступы и расположение — плохо; используй скиллы и продумай интерфейс». Прочитаны
  нормативный гайд `gpui-kit-design-guides` (969 строк) и `pixel-style`; написан `docs/UIX.md`:
  задача и объекты, каркас sidebar + master–detail (вместо верхних вкладок), три региона с
  минимумами (56/320/280), шкала отступов 2/4/8/12/16/24/32 и типографика 10–32, шесть экранов
  с каркасами, состояния (покой/наведение/нажатие/фокус/выбрано/выключено/загрузка/ошибка/пусто),
  клавиатурный путь, чек-лист приёмки. Записаны 8 дефектов текущего окна. Код окна в этом
  срезе не менялся — перестройка по спецификации — следующая задача `studio-ui`.
- **Воркер очереди — первый срез (10.12.2026).** `studio-api::worker` — порт C# `RunItem`
  (Program.cs:378): `Worker::step` берёт `next_runnable`, ставит `running`, держит
  `VramMutex` (порог из `settings.json`), зовёт шов `EngineSink` и переводит статус дословно
  C#: `mark_done` с файлами (`Queue.cs:196–206`) или `mark_error` (`Queue.cs:106`). Задача
  без плана (`BuiltJob`) получает карточку ошибки, а не висит «ждущей». Автозапуска нет:
  шаг зовёт владелец кнопкой ▶ (правило 4) — эндпоинт ▶ и цикл демона отдельная задача.
  `studio-queue`: новый `mark_done_files` (статус done + файлы результата). Граница крейтов
  соблюдена: воркер в `studio-api` (api → core+queue+media), `studio-media` не знает очередь.
  4 теста (пустая очередь, успех с файлами, сбой движка, задача без плана) — двойник движка
  реализует настоящий трейт, копии логики нет. `cargo fmt`/`clippy -D warnings` чисто,
  `harness/verify.ps1` — GREEN (18 e2e). Не портировано и записано в known-bugs: телеметрия
  `app\runs`, перечитывание входных файлов при ▶, повтор сбоя по `Telemetry.Kind`.

### Исправлено
- **Проверка всех экранов и светлой темы (10.12.2026).** Сняты снимки 7 экранов × 2 темы
  (`docs/UIX/shots/`) и 375 px для очереди, «Хочу» и настроек. Найдено и исправлено:
  в тёмной теме поля были белыми — теперь цвет поверхности и 1 px граница; текст ошибки
  в строке очереди сжимался в колонку в одну букву — ошибка переехала в колонку темы одной
  строкой; сводка очереди печаталась трижды — осталось две строки; карточки «Результатов»
  показывали полный путь вместо имени файла; кнопки очереди уменьшены до 10 px и не сжимают
  тему; на 375 px настройки показывают подпись над значением (пути больше не обрезаются
  в никуда), строка «Хочу» усекается, кнопка инспектора не растягивается на всю ширину;
  склонение «2 файла / 3 идеи» вместо «2 файлов / 3 идей»; «0 вариантов» в заголовке
  «Создать» заменено на число из настроек.
- **Баг-хант по крейтам остальных фаз (10.12.2026).** Систематическое ревью 7 крейтов
  (workflow, read-only) + верификация каждой находки по коду и C#-эталону (урок: часть
  находок оказалась ложной — отклонены после проверки). Три подтверждённых бага исправлены,
  каждый с тестом, два — с мутационной проверкой:
  1. `studio-api` / ACP `file_uri_path` декодировал только `%20` — не-ASCII пути (кириллица
     от клиентов Zed/Cursor, ACP v1 URI процент-кодированы) оставались литералом, картинка
     молча обнулялась на `File.Exists`. Фикс: полный `percent_decode` (commit `a18c249`).
  2. `studio-media` машина прогресса ComfyUI извлекала `node` через `as_str` (только строка)
     — числовой `node` (ComfyUI может слать числом; C# `node.ToString()`) терялся →
     `ok=true` → преждевременный обрыв прогона. Фикс: `node_id` (строка или число) в
     `executing`/`executed` (commit `fbbcf0a`).
  3. `studio-media` `put_input` считал тики файла с секундным разрешением (`as_secs()`),
     теряя 100нс C# `LastWriteTimeUtc.Ticks` — два входа с одинаковой длиной и mtime в
     пределах секунды дали бы одно имя (коллизия). Фикс: `subsec_nanos()/100` (commit
     `a18d8a5`).
  Ложные находки верифицированы и отклонены: «машина прогресса не обработана» (обрабатывает
  все типы кадров, comfy.rs:817–874), «устаревшие комментарии» (комментарии корректны).
  Остаточные находки (bridge-timeout 5с vs бюджет обработчика 30с; непокрытые пути ошибок
  save/bulk/cancel; VRAM ok-flag; `under()` drive-root) — триаж с владельцем/триггером в
  `docs/known-bugs.md`. Полный `verify.ps1` GREEN (exit 0, пропущено 0).

### Добавлено
- **Срез 6.5b «Роль slider у темы + Tab-достижимость» (10.12.2026, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Переключатель темы — `Role::Slider`; значение
  темы через AccessKit (`aria_label` «Тема: Тёмная/Светлая», обновляется при смене); стрелки
  left/right/up/down переключают тему, Home/End ставят первую/последнюю (`on_key_down` +
  `Keystroke.key`). MINOR-1 ревью 6.5a закрыт: `theme_toggle_reachable_via_tab` — Tab-порядок
  замыкается на theme-toggle, снятие `tab_stop` ловится мутацией (тест покраснел → восстановлен
  → зелёный). Тесты: 4 headless. Reduced-motion (Windows `AnimationsEnabled` + переключатель)
  ОТЛОЖЕН с открытыми вопросами (чтение системного флага не ложится в границу ui → core+theme+api;
  механизм пока без потребителя — пружин/анимаций нет, правило 5) — см. IMPLEMENTATION_PLAN
  6.5b-motion и TODO.
- **Задача 6.5a «Клавиатурная навигация оболочки» (09.12.2026, срез 6.5, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Вкладки и переключатель темы стали
  Tab-остановками (`track_focus` + `tab_stop(true)`, focus-handle'ы в `Shell`): клавиша Tab
  переводит фокус между вкладками, Enter/Space активирует вкладку/переключатель под фокусом
  (`ClickEvent::Keyboard` на key-up — правило gpui-kit: `track_focus` + `on_click`, отдельные
  биндинги не нужны), клик даёт фокус. Остаток 6.5 (роль slider у темы + стрелки/Home/End +
  AccessKit-значение, reduced-motion, визуальная приёмка 375/768/1280 × dark/light + ui-qa) —
  срезы 6.5b/6.5c (последний — железо владельца). Тесты: 4 headless (Tab-навигация,
  активация Enter/Space, переключатель темы клавиатурно); мутация (снял `tab_stop` у вкладок)
  проверена (покраснел → восстановлен → зелёный). Независимое ревью: ГОТОВО (MINOR-1 —
  Tab-достижимость theme-toggle, отнесена в 6.5b).
- **Задача 6.4 «Настройки» и «Что работает» (09.12.2026, веха B плана восстановления
  `D:\AI\docs\TODO_PATH.md`).** «Настройки»: строки чисел и путей только для чтения из
  модели фасада (`settings::rows` — 10 полей `SettingsView`, порядок детерминированный;
  числа из конфига, UI не дублирует и не хардкодит); `load_warning` — дословно баннером
  `settings-warning` (честный фолбэк: владелец видит причину, почему настройки взяты по
  умолчанию, Settings.cs:85/109–111); контролов правки НЕТ — фасад read-only (6.0b),
  правка настроек отложена в 6.4b (валидация + атомарное сохранение + негативные тесты).
  «Что работает»: честное «нет данных» (`health::no_data_text`) — не «здоровый» статус и
  не выдуманные значения (health требует studio-proc, он вне границы UI; api не зовёт
  proc — decisions 08.12; `/api/health` минимальный — 7.3); кнопок запуска/остановки НЕТ
  (правило 4 — ▶ только владелец). Тесты: 5 юнит + 5 headless (реальный временный AiRoot,
  моков нет); мутации ×2 проверены (краснели → восстановлены → зелёный). MINOR
  независимого ревью (мёртвый `Tab::hint()`) закрыт в этом же задании.
- **Задача 6.3 «Результаты» и «Сравнить» (09.12.2026, веха B плана восстановления
  `D:\AI\docs\TODO_PATH.md`).** «Результаты»: галерея файлов результата задач из снимка
  очереди — только через песочницу фасада (`ReadFacade::allowed_output_file`), произвольные
  пути не допускаются; отсутствующий файл явно помечен, вне песочницы — пометка; пустая
  галерея — явное пустое состояние; превью отложены (честный плейсхолдер, нет
  image-зависимости — приёмка 6.5). «Сравнить»: карточки `app\reviews\<id>.json` через
  новый метод фасада `reviews()` (вид 1 «пары» / вид 2 «набор», формат — шапка
  `app/src/Reviews.cs`); отсутствие решения владельца — «ждёт решения владельца», не
  автоматический «лучший» (правило 6); битый файл — причина дословно; порядок
  детерминированный. Фасад только читает (решение пишет владелец). Экспорт `ReviewCard`
  через studio-api. Тесты: 4 юнит + 4 headless (реальный временный AiRoot, моков нет);
  мутация (decided всегда false) проверена (краснел → восстановлен → зелёный).
- **Задача 6.2 «Очередь» — снимок и операции владельца (09.12.2026, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Вкладка «Очередь» оболочки: снимок через
  `ReadFacade::queue_snapshot()` (позиции/статусы/темы/группы/рецепты — из модели; UI не
  читает и не пишет queue.json напрямую), сводка счётчиков, «ждёт ▶ владельца» (флаг
  running — только чтение, ▶ нажимает владелец), error-карточки дословно (Queue.cs:106),
  явное пустое состояние. Операции владельца — только безопасные: cancel (Queue.cs:295–306,
  waiting/paused) и bulk pause/unpause (QueueOps.cs, только не начатые); start/stop движка
  НЕТ (правило 4 — регресс-тест). Статусы pass-through: неизвестная строка queue.json
  видна как есть (честность). Экспорт `KnownQueueStatus`/`BulkOp` через studio-api (граница
  ui → core+theme+api). Тесты: 2 юнит + 5 headless (реальный временный AiRoot, моков нет);
  мутация Pause↔Unpause проверена (краснел → восстановлен → зелёный).
- **Задача 6.1b «Создать» — форма поверх `ReadFacade` (09.12.2026, веха B плана
  восстановления `D:\AI\docs\TODO_PATH.md`).** Вкладка «Создать» оболочки: выбор проекта/
  рецепта из модели фасада (`ProjectsView`/`recipes()`), тема, бриф, разрешённые параметры
  рецепта (`RecipeInfo::options`; фиксированный пул `create::OPTION_KEYS`, рендерятся только
  разрешённые). Submit собирает payload (паритет C# `JsonObject`, Program.cs:186) и зовёт
  `ReadFacade::enqueue` (BuildJob — единая точка входа): статус «QUEUED {id}» или ошибка
  дословно (`ApiError` transparent к BuildError; пустой бриф — «Напиши или вставь текст
  задачи.», Program.cs:309). start/pause/resume/stop в UI НЕТ (правило 4 — регресс-тест).
  Значения/лимиты — из модели/Settings (дефолт count подставляет BuildJob, UI не дублирует).
  Wiring приложения: `studio_api::read::open_app` — паритет `daemon::prepare` (ensure_dirs +
  `queue.load` при старте: каталог `app\queue` создаёт load, Queue.cs:78; без него первая
  запись очереди падала os error 3 — найдено headless-тестом); `default_settings_path` —
  единственный источник (локальная копия studio-cli снята). Тесты: 8 юнит + 7 headless
  (реальный временный AiRoot, моков нет); мутация ключа payload проверена (краснел →
  восстановлен → зелёный). 6.1 остаётся открытой: пиксельные шаблоны card/button/input +
  визуальная приёмка (6.5).
- **paths-gate и ремонт маршрута инструкций (09.12.2026, план восстановления
  `D:\AI\docs\TODO_PATH.md`, P0-A).** Новый гейт `harness/verify.ps1`: в активных
  инструкциях (промпты порта, `AGENTS.md`/`CLAUDE.md` порта и крейтов, у живого корня
  `D:\AI` — также `docs/agent/README.md` и `Дословно.txt`) не должно быть устаревших
  путей `D:\AI\RUST-STUDIO-*` и `D:\AI\Дословно.txt` (с 08.12.2026 промпты — в
  `docs/prompts/`, директивы — в `docs/agent/`); строки с пометкой «историческое» —
  архивные, не нарушение. Whitelist `VERIFY_GATES` (`studio-api/src/mcp.rs`)
  синхронизирован: 14 имён. В `docs/prompts/RUST-STUDIO-BOOTSTRAP.md` оба устаревших
  пути к мастер-промту заменены относительными (`docs/prompts/RUST-STUDIO-ПРОМПТ.md`).
  Репозиторий `D:\AI` (отдельная задача P0-A.3–A.5): `docs/agent/Дословно.txt` очищен
  до дословных директив владельца (ответ агента — в архиве `Дословно-архив.md`),
  канон скиллов в `AGENTS.md` — `studio-rs/.agents/skills/`, карта адаптеров
  `docs/agent/README.md` дополнена слоем `studio-rs`.
- **Задача 6.1a «запуск окна» — приёмка UI-старта (09.12.2026, план восстановления P0-B).**
  Бинарник `aistudio-rs-ui` (studio-ui) и субкоманда `aistudio-rs ui` (studio-cli) открывают
  ОДНО окно: код один — `studio_ui::run` (D-P6-5). Библиотека не паникует: `run` возвращает
  типизированный `RunError` (`WindowOpen`/`WindowNotOpened`), пользовательское сообщение
  делают бинарник/CLI (P0-B.2). Начальная геометрия 1280×800 — утверждённое исключение из
  правила «числа — только из config» (decisions.md 09.12.2026), закреплено тестом (P0-B.3).
  Тесты (P0-B.4): разбор `ui` в CLI, одна функция двух входов, сообщения ошибок, геометрия.
  Визуальный smoke — только владелец (P0-B.5). 6.1 «Создать» НЕ завершена: нет формы
  ReadFacade, брифа, выбора рецепта, постановки в очередь.
- **deny-gate и чистка зависимостей (09.12.2026, план восстановления `docs/TODO_PATH.md`,
  P1.1).** Выполнен отложенный `cargo-deny` (установлен 0.22.3): создан `deny.toml`
  (licences/advisories/bans/sources; политика — инж. стандарт 4). Обоснованные
  исключения: Unicode-3.0 (транзит gpui/image), notify CC0-1.0 и option-ext MPL-2.0
  (транзит UI-стека, без gpui-kit не убираются). Внутренние крейты: `publish = false`
  + license-поле «MIT OR Apache-2.0» как учётная гипотеза до решения владельца фазы 10
  (decisions.md 09.12.2026; исключения cargo-deny не чинят «unlicensed»). NIT-2 ревью:
  regex paths-gate дополнен forward-slash-вариантом. `serde_json` обновлён 1.0.154 →
  1.0.157 (закрыты RUSTSEC-2026-0649/0650/0659). Новый гейт `deny-gate` в
  `harness/verify.ps1` (SKIP запрещён: нет cargo-deny/deny.toml → FAIL) и шаги в
  `.github/workflows/ci.yml`. Whitelist `VERIFY_GATES` синхронизирован: 16 имён.
  Проверено: `cargo deny check` — advisories/bans/licenses/sources ok; мутация
  (снятие Apache-2.0 из allow) → FAIL, восстановлено.
- **status-gate (09.12.2026, план восстановления `docs/TODO_PATH.md`, P1.2).** Новый гейт
  `harness/verify.ps1`: рабочее дерево не замещает статус задачи — незакоммиченный код не
  может быть помечен `[x]` в `IMPLEMENTATION_PLAN.md`/`CHANGELOG.md`/`TODO.md`; допустим
  только WIP со ссылкой на hash/ветку. Условие — пара: незакоммиченные изменения кода
  И добавка «- [x]» в незакоммиченном диффе статусных доков. Whitelist `VERIFY_GATES`
  (`studio-api/src/mcp.rs`) синхронизирован: 15 имён; строка scoped `AGENTS.md` studio-api
  и таблица гейтов `harness-internals.md` — в том же коммите.
- **Фаза 6, задача 6.0 — GPUI-шов и оболочка (08.12.2026).** `gpui-kit` впервые подключён на
  уровне workspace (`[workspace.dependencies]`, версия закреплена точно `=0.11.0`); `studio-ui`
  получает `gpui-kit` + `studio-theme`/`studio-core`/`studio-api` и превращается из пустого крейта
  в оболочку: `Tab` — шесть вкладок («Создать», «Очередь», «Результаты», «Сравнить», «Настройки»,
  «Что работает») с замкнутым порядком `next`/`prev` (= Tab-порядок), `Shell` — шапка с проектом,
  переключатель темы, пустое состояние вкладки и строка статуса с AccessKit-ролью Status. ВСЕ
  цвета — из `studio_theme::Palette` через `gpui_color`, отступы и кегли — из `tokens` (hex-гейт
  зелёный). Тесты: 4 юнит + headless `tests/ui.rs` (рендер кадра → клик по вкладке → клик по теме →
  чтение статуса), гейт `ui-headless` в `verify.ps1` теперь проверяет живой UI, а не пустой крейт.
  Почему не gpui-kit 0.13: с gpui-pre 0.3.15 upstream зовёт ещё нестабильный `str::trim_prefix`
  (rust-lang #142312) — на stable 1.98 сборка падает; 0.11.0 пинит gpui-pre =0.3.14 (D-P6-1).
  Окно-бинарник и субкоманда `ui` пока не подключены — задача 6.1+ (TODO).
- **Сводка фазы 7 для приёмки (08.12.2026).** `IMPLEMENTATION_PLAN.md` — раздел «Итог фазы 7»:
  таблица 7.1–7.10 (что сдано, коммит, факт), таблица DoD C.7 «7 API» с доказательствами (e2e
  HTTP/MCP/ACP, Origin 403, песочница на уровне MCP, одна очередь на три входа), полный список
  отложенного в 8 группах и бюджет. `REPORT.md` — раздел 23 с теми же данными, но в формате
  отчёта (§23.5 — UNKNOWN/ASSUMPTIONS). `TODO.md` — явная запись 7.2 deferred (дубль `Host`,
  ведущие нули `Content-Length`). Код не менялся.
- **Контракт клиента студии — скилл `studio-access` (08.12.2026, задача 7.10).** Новый скилл
  `.agents/skills/studio-access/SKILL.md` (frontmatter agentskills.io) — одно описание того,
  как ЛЮБОЙ клиент подключается к студии: четыре входа (MCP `mcp`, ACP `acp`, HTTP
  `127.0.0.1:<DaemonPort>`, CLI `make`), запись `.mcp.json`, таблицы инструментов MCP, методов
  ACP, эндпоинтов HTTP и GET/POST, путь `repo_snapshot` → задача → `queue_status` → файл в
  `D:\AI\output\<Kind>\<тема>\`, границы (песочница, движки только через очередь, ▶ владельца)
  и охрана вызовов (watchdog/политика/аудит — что делать после `isError`/`refusal`/429).
  Раздел «Скиллы: один канон» и чек-лист нового клиента (свой `AGENTS.md` ≤ 10 строк без копий
  правил). Зеркало `.claude/skills/studio-access` — junction, создан `harness/skills-link.ps1`
  (в git не версионируется). Доки: `docs/ARCHITECTURE.md` — новый раздел «Мосты клиентов»
  (таблица входов, поток клиента, охрана); `docs/README.md` — раздел «Как подключить клиента»;
  `AGENTS.md` — имя скилла в списке «Куда смотреть». Код не менялся: поведение студии уже описано
  предыдущими задачами 7.2–7.9, скилл его фиксирует для внешних нейронок.
- **Охрана вызовов: watchdog, разрешения, аудит (08.12.2026, задача 7.9).** Новый модуль
  `studio-api::guard` — один слой на три входа (MCP, ACP, HTTP). Watchdog: один и тот же
  вызов (имя + хеш аргументов) `WatchdogRepeatLimit` раз за скользящее окно
  `WatchdogWindowSec` → вызов останавливается с объяснением (MCP — `isError`, ACP — `refusal`,
  HTTP — 429) и пишется в `logs/incidents.jsonl` (файл для владельца); легитимные повторы с
  другими аргументами и повторы после окна не режутся. Политика `ToolPolicy`: `ask` (по
  умолчанию) — ACP спрашивает клиента `session/request_permission` (`allow_once`/
  `allow_always`/`reject_*`, ожидание `AcpPermissionTimeoutSec`, нет ответа — отказ),
  `allow_always` запоминается на сессию; `never` — без вопросов; `deny` — опасные действия
  (`generate`/`prompt`/`run`/`verify`) запрещаются сразу. Каждое решение и исход — строка в
  `logs/audit.jsonl` (когда, канал, кто, действие, хеш и начало аргументов, исход). Четыре новых
  ключа `Settings` (D-P7-8), неизвестная политика читается как `ask` (fail-safe).
- **MCP-инструменты харнеса (08.12.2026, задача 7.8).** В `studio-api::mcp` — два инструмента:
  `repo_snapshot` (запуск `harness/hydrate.ps1` без аргументов → текст `harness/repo_snapshot.md`)
  и `verify` (`harness/verify.ps1`, аргумент `gates` — ТОЛЬКО имена из whitelist `VERIFY_GATES`,
  13 гейтов; без `gates` — весь прогон). Свободного shell нет: произвольная строка клиента до
  командной строки не доходит. Таймаут — новый ключ `HarnessTimeoutSec` (600 с, D-P7-8); по
  истечении дерево процессов снимается (`taskkill /T /F`), сирот нет. Вывод — в
  `logs/mcp-<имя>.log` (файлы, а не pipe: большой вывод cargo не блокирует мост); ответ — хвост
  лога, полный — `logs/verify.log`. Харнеса нет (портативный exe) — isError с причиной.
- **Лок `verify` и режим `-Only` в харнесе (08.12.2026, задача 7.8).** `harness/verify.ps1`
  получает `-Only <имена>` (выбранные гейты; остальные — явный SKIP, неизвестное имя — FAIL) и
  берёт лок `logs/verify.lock` с PID: второй прогон отвечает «verify уже идёт» и кодом 3 (MOB
  моста отдаёт isError), протухший лок мёртвого процесса снимается. Лок общий для MCP, ручного
  запуска и pre-commit. Скрипты харнеса теперь ставят UTF-8 для stdout: без консоли PowerShell
  писал OEM-кодировкой, и хвост лога читался мусором.
- **e2e-гейт фазы 7 (08.12.2026, задача 7.7).** `harness/e2e-phase7.ps1` — новый гейт
  `verify.ps1`: HTTP, MCP и ACP в ОДНОМ прогоне на живом демоне (DoD C.7 «7 API»). 18 проверок:
  `/api/health`, `/api/queue`, POST `/api/run` без Origin → 403 (D-P7-2) и с Origin → 200 + id;
  MCP `initialize`/`tools/list`, `generate` с `text_file` вне песочницы → `isError`, рабочий
  `generate` → задача с id; ACP `initialize` (`protocolVersion "1"`), `session/new`,
  `session/prompt` → `end_turn`; одна очередь на три входа — ровно 3 задачи, все `waiting`
  (правило 4: ничего не запущено); демон жив после трёх входов; после остановки 0 сирот.
  Изоляция: временный `AiRoot`, свободный `DaemonPort` из своего `settings.json`, копия exe —
  очередь и порт 8191 владельца не трогаются. В `verify.ps1` — после routes-gate; нет exe →
  FAIL (не SKIP). Проверено мутациями 08.12.2026: `text_file` не пробрасывается → 2 FAIL;
  ACP отвечает `max_tokens` → FAIL. Детали — `docs/ai-architecture/harness-internals.md` §2.1.
- **ACP-адаптер (08.12.2026, задача 7.6 фазы 7).** `studio-api::acp` + команда `aistudio-rs acp`
  (stdio, построчный JSON-RPC 2.0, протокол ACP v1 — stable): studio-rs = АГЕНТ, Orca/Zed/Cursor
  = КЛИЕНТ. `initialize` → `protocolVersion "1"`, `agentCapabilities` (`loadSession: false`,
  без image/audio/embeddedContext, без http/sse), `authMethods: []`; до `initialize` прочие
  запросы → `-32600`. `session/new` → `{sessionId}`: `cwd` обязателен, абсолютный и внутри
  `AiRoot` (паритет песочницы MCP); непустой `mcpServers` → `-32602` (запуск чужого процесса из
  запроса клиента = поверхность атаки); `_meta.recipe` — рецепт сессии (по умолчанию `photo`).
  `session/prompt` — ВАРИАНТ 1: задача встаёт в очередь (`POST /api/run`, `enqueue=true`, ▶ у
  владельца), ответ `end_turn` сразу; отказ `BuildJob` → stopReason `refusal` с текстом,
  отмена → `cancelled` (не ошибка RPC). Ход показывает `session/update`
  (`agent_message_chunk`, `tool_call`). `session/cancel` — уведомление: снимает последнюю задачу
  сессии на демоне. Блоки prompt: `text` и `resource_link` (путь в песочнице; первая картинка →
  `image`). Ошибки: `-32700/-32600/-32601/-32602/-32603`. Приёмка 08.12.2026: 8 тестов на
  живом HTTP-сервере (studio-api 87/87), мутации ×2 краснели и откачены, живой smoke бинаря,
  `verify.ps1` GREEN. Отложено: длинный ход (вариант 2), `session/request_permission` (7.9),
  ACP v2 (Preview).
- **HTTP-эндпоинты демона (08.12.2026, задача 7.3 фазы 7).** `studio-api::endpoints::router` —
  10 GET (`/api/state?w=1`, `/api/recipes`, `/api/settings`, `/api/queue`, `/api/queue/state`,
  `/api/projects`, `/api/version`, `/api/health`, `/api/file?path=`, `/api/thumb?path=`) и 4 POST
  (`/api/run`, `/api/queue/cancel`, `/api/bye`, `/api/queue/bulk`) поверх `ReadFacade` и
  HTTP-ядра 7.2. Данные только через фасад: очередь — `JobQueue`, генерация — `BuildJob`;
  `/api/run` → 200 `{error,id,group}` / 409 при отказе песочницы. `/api/file` и `/api/thumb`
  отдают файлы ТОЛЬКО из песочницы output/runs (runs — лишь у `/api/file`, как в C#);
  `thumb` — ASSUMPTION: байты исходника + `multipart`-free `max-age=86400` (генерация миниатюр
  отложена, image-зависимостей нет). Owner-action эндпоинты (`/api/queue/start` и пр.) не
  регистрируются (правило 4) → 405/404 автоматически. `Response::bytes` — тело с собственными
  `Content-Type`/`Cache-Control`. Приёмка 08.12.2026: 13 тестов эндпоинтов (studio-api 71/71),
  мутации ×2 краснели и откачены, `verify.ps1` GREEN, `routes-gate` PASS 14.
- **routes-gate (08.12.2026, запрос владельца).** Новый гейт `harness/verify.ps1` сверяет таблицу
  маршрутов `Router` (studio-api, задача 7.3) со списком эндпоинтов в `IMPLEMENTATION_PLAN.md`
  (маркеры `routes-gate:begin/end`, строки `GET`/`POST`/`FORBID`): маршрут без строки в плане,
  строка без маршрута и зарегистрированный запрещённый правилом 4 путь (`/api/queue/start` и
  подобные) → FAIL; нет `endpoints.rs` (клон до 7.3) → явный SKIP. Проверено мутациями 08.12.2026:
  удаление `/api/thumb` из плана, лишний `GET /api/selftest-fake`, `/api/recipes` в `FORBID` → FAIL
  с точной причиной; восстановление → PASS (14 маршрутов = 10 GET + 4 POST). Детали —
  `docs/ai-architecture/harness-internals.md` §2.1, строка routes-gate в таблице гейтов.

### Изменено
- **`url_encode` вынесен в `studio-api::http` (08.12.2026, задача 7.6).** Кодирование
  query-параметра было локальной копией в `mcp.rs`; второй мост (ACP) кодирует id задачи так
  же — функция живёт в `http/client.rs` (`http::url_encode`) и закреплена тестом. Поведение MCP
  не изменилось.
- **HTTP-клиент демона переехал в `studio-api::http` (08.12.2026, задача 7.5).** Тот же
  `TcpStream`-клиент нужен MCP-мосту, поэтому реализация живёт рядом с сервером
  (`http/client.rs`), а `studio-cli/src/client.rs` стал тонким re-export'ом + автозапуск
  демона из `current_exe`. Поведение `make` не изменилось (16/16 тестов).
- **Демон и CLI `make` через HTTP (08.12.2026, задача 7.4 фазы 7).** `--no-window` больше не
  отдаёт HTTP-200 заглушку: это настоящий API (ядро 7.2 + эндпоинты 7.3) поверх живого
  `ReadFacade`, порт — `Settings::DaemonPort` (константа `DAEMON_PORT` убрана), PID-лок
  `harness\service.pid` (контракт `START.bat`/`STOP.bat`; штатный выход убирает файл, `taskkill` —
  нет), accept-цикл переживает ошибку приёма и продолжает слушать. `make` ставит задачу
  `POST /api/run` (паритет Program.cs:1414–1416): `BuildJob` и очередь — на сервере, CLI
  `queue.json` не пишет (снята interim-гонка known-bugs «Load+Add»); демон не поднят — CLI
  поднимает `--no-window` и ждёт `/api/health` (30×500 мс, Mcp.cs:321–328). `--wait` —
  follow-цикл `/api/queue` 2 с с сообщениями «WAITING …», «PAUSED …», «FILE …»,
  «ERROR задачу убрали из очереди», «ERROR окно AI Studio закрылось» (parity-map:60). Клиент
  шлёт `Origin` (D-P7-2). Отложено: Ctrl+C → 130 (в std нет обработчика сигналов),
  `ps` (нужен `/api/services` — studio-proc), Seed projects.json на диск. Проверено: 16 тестов
  studio-cli, мутации ×2, живой smoke (health 200, POST без Origin 403, PID-файл снят, порт
  освобождён), `verify.ps1` GREEN.
- **Слой агента (08.12.2026, запрос владельца).** Мастер-промт `RUST-STUDIO-ПРОМПТ.md` и срез
  `RUST-STUDIO-BOOTSTRAP.md` перенесены из корня `D:\AI` в `docs/prompts/` — size-гейт
  `harness/verify.ps1` больше не уходит в SKIP (файлы снова в workspace). `REVIEW-phase-2.md` →
  `docs/reviews/`. Дубль скиллов `.claude/skills/gpui-kit` и `gpui-kit-design-guides` (побайтные
  копии `.agents/skills/`) заменён junction-ссылками: одна физическая копия, `.claude/skills/`
  в `.gitignore`. Ссылки на промпт обновлены в `AGENTS.md`, `CLAUDE.md`, `README.md`, `PROMPTS.md`,
  `docs/ai-architecture/harness-internals.md`. Канон правил родительской папки — `D:\AI\AGENTS.md`
  (`CLAUDE.md` там теперь только адаптер), карта слоя — `D:\AI\docs\agent\README.md`.
  Ссылки не версионируются: на чистом клоне их создаёт новый `harness/skills-link.ps1`
  (идемпотентен; `-Force` заменяет каталоги старого клона только при побайтном совпадении с
  каноном — отличающаяся копия не удаляется), а новый **skills-gate** в `verify.ps1` краснеет,
  если скилл не виден через `.claude/skills`, если там настоящий каталог вместо ссылки или если
  ссылка ведёт вне этого репозитория; хеши не сверяются — у ссылки содержимое всегда равно цели. Проверено мутацией: удалены все 8 ссылок → `FAIL skills-gate (8)`,
  exit 1, streak 1; восстановление скриптом → PASS 8/8, streak 0; случай «старый клон» — без
  `-Force` exit 1, с `-Force` LINK и совпадение SHA256. Побочная находка: 6 из 8 скиллов вообще
  не были видны Claude Code (ссылки были только у gpui-kit). hygiene-gate корня теперь применим
  только к живому корню (рядом `AGENTS.md` + `app\`): прогон verify в клоне падал на чужих .md
  временной папки — в клоне теперь явный SKIP с причиной, в `D:\AI\studio-rs` по-прежнему PASS.

### Добавлено
- **MCP-сервер (08.12.2026, задача 7.5 фазы 7).** Команда `aistudio-rs mcp` — stdio JSONL
  JSON-RPC 2.0 (`studio-api::mcp`): `initialize`, `ping`, `tools/list`, `tools/call`;
  уведомления (`notifications/*`) ответа не ждут, неизвестный метод — `-32601`. Три инструмента
  D-P7-5: `generate` (payload → `POST /api/run`, только в очередь — ▶ владелец), `queue_status`
  (снимок `/api/queue`, фильтр по id), `cancel` (`POST /api/queue/cancel?id=`). Мост — тонкий
  адаптер к ЖИВОМУ демону по HTTP (D-P7-4), `Origin` обязателен (D-P7-2); демон не поднят —
  `--no-window` и опрос `/api/health` (Mcp.cs:321–328). Безопасность: аргументы `generate`
  проходят whitelist (чужие ключи в `POST /api/run` не попадают), `prompt_file` в MCP НЕТ
  (parity-map:48), `text_file`/`extra_file` песочничит `BuildJob`. Расхождения с C#: битый JSON
  → `-32700` (C# пропускал молча), `queue_status` без процента/Этапа/остатка — их даёт
  движковый воркер (G8). Проверено: 6 новых тестов studio-api (78/78), мутации ×2, живой smoke
  бинаря на stdio (id задачи в queue.json, демон остановлен).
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
  настроек — 3.4; обход папки плагинов + `Plugins.Check` (object_info/VRAM) — 3.4 (в 3.2 — только чистая часть проверок).
  verify.ps1 GREEN (exit 0). Изолированное ревью 4da768ec: «готово»; закоммичено.

- Фаза 3 (задача 3.2, studio-core): песочница + `BuildJob`. `sandbox.rs` — чистая логика
  `InProject` (Program.cs:216–225; parity-map:14,30–32,62): корень песочницы (`AiRoot`,
  пример значения `D:\AI` — в коде приходит параметром) + корни проектов (`folder`/
  `outputRoot`); ссылка (симлинк/junction) разрешается в конечную цель через трейт `FsFacts`
  (факты диска — параметры, I/O в `src/` нет; тесты — временный каталог); `Under` дословно
  C# (префикс + разделитель, `TrimEnd` корня; регистр — ASCII-фолдинг (отклонение от C# OrdinalIgnoreCase — decisions.md); пустой корень — не
  песочница). `build_job.rs` — единая точка входа `BuildJob` (Program.cs:204–315;
  parity-map:62): рецепт → тема (`ValidTopic`/`NormTopic` дословно) → плагин-гейт
  (`Plugins.Check` чистая часть: файлы/ноды `object_info`/лицензии `license_ok` — проверки
  НЕ дублируются в CLI/HTTP/MCP) → песочница promptFile/textFile/extraFile (три дословных
  сообщения отказов, parity-map:30–32) → ветка film (имя урока, extraFile только при
  существовании файла, длина текста) → mesh → идея/короткий текст/`image_required`.
  Ошибки — `BuildError` (thiserror), тексты дословно C#. Чтение входных файлов — через
  трейт `FileTexts` (вызывающая сторона; 3.4). `JobQueue.Add` (3.3) не реализован: гейты —
  чистый gate ДО очереди; порядок «падает в BuildJob до JobQueue.Add» подтверждён тестом с
  двойником ствола очереди (sink — допустимо по ТЗ 3.2; проверка песочницы настоящая).
  `b["image"]` вне песочницы намеренно (Р30). Тесты: +37 (итого 91 в studio-core = 82 unit + 4 public_api + 5
  integration); из них новых +32 unit +5 integration sandbox_buildjob: DoD-тест (отказ ДО Add, очередь пуста), три дословных сообщения песочницы,
  резолв ссылки в конечную цель, гейты лицензий/плагинов до песочницы, дефолты/clamp'ы C#,
  резолв проекта (явный → topicMatch → активный), happy path через sink. Мутационная
  проверка ×3: отключён резолв ссылки — 2 теста покраснели; отключён гейт лицензий — 1
  тест покраснел; отключена песочница promptFile — 3 теста покраснели; все восстановлены.
  Изолированное ревью 5c3e75b3: вердикт «готово». До коммита устранены: M1 — `Under` на байтовом сравнении (срез строк паниковал на не-ASCII-пути — DoS-вектор в security-проверке); M2 — ветка extraFile дословно C#: файл есть → песочница+чтение, файла нет → `b["extra"]` (Program.cs:266–271); MINOR — `ValidTopic` отклоняет control-символы (`is_control`; шире C# на 0x7F–0x9F — fail-closed). Каждый фикс мутирован — тест краснел.
  verify.ps1 GREEN (exit 0); 91/91 тестов; закоммичено.

- Фаза 3 (задача 3.3, studio-queue): очередь — атомарный queue.json с восстановлением из .bak.
  `JobQueue` (queue.rs): load — foreach [path, path+".bak"], первый существующий, битый → следующий
  (Queue.cs:80–84); оба битые/отсутствуют → Ok(пусто) + нормализованный save() (Queue.cs:112);
  вставка без дублей по id (109); running→waiting при загрузке (104) и шаги (105); error-card —
  job null + waiting/paused → Status="error" при Load, НЕ на клике ▶ (106; parity-map:38,50);
  restore-колбэк (payload → Result<BuiltJob, String>) — причина ошибки в карточку (73/89/106).
  save — замок на весь I/O; write(.tmp) → rename(file→.bak) → rename(.tmp→file) (отклонение от
  File.Replace — в std аналога нет, decisions.md); при ошибке .tmp удаляется (Queue.cs:142).
  id — 8 hex, создаёт очередь (Queue.cs:30; parity-map:56): splitmix64(nanos^counter), atomic-
  счётчик — 0 дублей в плотном цикле 50K. Auto НЕ сериализуется (parity-map:57) — после
  перезапуска все ждут ▶; next_runnable — Auto-first + Runnable (Queue.cs:157/162 дословно):
  без ▶ и без auto → None (SelfTest.cs:491). QueueOps bulk (QueueOps.cs): голос/пауза/снять
  паузу у не начатых, лимит — параметр (500 — QueueOps.cs:19), Distinct, дословные причины
  («идёт сейчас — править нельзя» / «уже не в очереди (...)» / «уже на паузе» / «не на паузе»),
  save только если changed. mark_running — started ??= + сброс finished/error.
  Тесты: +35 (workspace 157 = 9 bin + 104 core + 4 public_api + 5 sandbox + 35 queue): .bak при
  отсутствующем основном, error-card только при Load, Auto не сериализуется, причины bulk
  дословно, next_runnable все 4 ветки, id 0 дублей, StepState file=null + sec round, restore-канал
  ошибки. Мутации (×7 по раундам): пропуск .bak → RED; инверсия Runnable → RED; отключение
  id-счётчика → RED; снятие округления sec → RED; отключение restore → RED; сериализация auto →
  RED; лимит bulk → RED; все восстановлены. Изолированное ревью a19aff13: раунд 1 «НЕ ГОТОВО»
  (1 BLOCKER + 2 MAJOR + 13 MINOR — .bak не поднимался при отсутствии основного; next_runnable
  инвертирован; доки по отклонениям) → все исправлены; раунд 2 «ГОТОВО» (7 из 8 NIT исправлены;
  Cargo.toml newline — автор заявил фикс фактически без него, исправлен в финальном раунде;
  step_state_round_trip — возвращено полное равенство). verify.ps1 GREEN (exit 0); закоммичено.

- Фаза 3 (задача 3.4, studio-core): настройки — settings.json (ВСЕ числа), производные
  пути, дефолты. `Settings` (settings.rs): 21 поле C# (PascalCase) + доп. числа (DaemonPort=8191 —
  studio-cli main.rs:35; QueueBulkLimit=500 — QueueOps.cs:19; VramMutexGb=14.4 — AGENTS.md:25;
  11 health_* порогов — Health.cs; parity-map:132/145); дефолты дословно Settings.cs:9–42;
  10 производных путей дословно Path.Combine (Settings.cs:44–55, включая историческое
  «python_embeded»). load() никогда не падает: нет файла → дефолты + создание файла; каталог
  на месте файла → дефолты (File.Exists-паритет); занят → BUSY_WARNING дословно
  (Settings.cs:101); битый → карантин `.corrupt-yyyyMMdd-HHmmss` (106) + два дословных
  предупреждения (109–111); «null» → дефолты (95); BOM снимается; stale-rewrite (перезапись
  только если текст != сериализация — 114–119). save(): tmp=`<file>.<pid>.tmp`, запись
  ЦЕЛИКОМ → rename(file→.bak) → rename(tmp→file) (отклонение от File.Replace — в std аналога
  нет, decisions.md); при ошибке tmp удаляется (Settings.cs:81). ensure_dirs (logs/runs) —
  вынесен из load (граница крейта «без I/O кроме settings»; CLI-стартап обязан вызывать —
  TODO). Календарь без зависимостей (алгоритм Хинنانта — сверен с оракулом .NET DateTime:
  високосные 2000/2100/1900, границы суток, отрицательные дни). `Component::full_path`
  (recipe.rs) — дословно Recipes.cs:303–304 (пусто→None, абсолютный→как есть, иначе
  comfy_root\models через resolve_recipe_path). `tests/data/settings.json` — снимок реального
  D:\AI\app\settings.json (06.12.2026, SHA256 сверен, без секретов; include_str!).
  Тесты: +22 (studio-core 113 = 104 lib + 4 public_api + 5 sandbox; workspace 157): дефолты
  по каждому полю, производные пути, числа только из конфига, устойчивость load (все ветки),
  атомарный save с .bak, full_path (4 ветки). Мутации ×5: дефолт 2→3, tts-venv→tts_env,
  отключён rename→.bak, карантин всегда None, фильтр пустой строки в full_path — все RED,
  восстановлены. На этапе разработки пойман реальный баг автора: stamp_utc с двоеточиями
  ломал rename на Windows (исправлен). Изолированное ревью 0c434c14: «ГОТОВО» (MINOR-1 —
  два rename вместо File.Replace → decisions.md + комментарий исправлен тимлидом; NIT:
  снимок CRLF — git нормализует; UTF-16 не поддержан — карантин, безопасно).
  verify.ps1 GREEN (exit 0); закоммичено.

- Фаза 3 (задача 3.5, studio-core): реестр проектов — корни песочницы, бренды, стили.
  `projects.rs` (1633 строк): `Project` (12 полей дословно Projects.cs:8–11/24–30),
  `ProjectRegistry {active, projects}`, `seed` (19–32; пути бренда из Settings — «никакого
  Project в коде ядра», parity-map:153), `parse_registry`/`load_registry` (json5 + BOM; ветки
  C# Root(): битый/отсутствующий → Seed, тест 6 битых входов), `resolve` (дословно
  SelfTest.cs:438–440: явный id → тема → активный → первый → Seed general), `state`/`find`
  (ASCII-фолдинг), `add`/`update`/`activate`/`delete` + валидация (сообщения дословно
  Projects.cs:123–132; порядок folder→outputRoot→promptsDir→lessonVideoDir→brief→gen;
  delete-гейт «существование→«Общий»→inUse» + смена active 187–191), `prompt_path` (98–104
  дословно: rooted→как есть; promptsDir+файл→promptsDir\<FileName>; иначе AppDir\prompts\
  <FileName>; завершающий разделитель → ""), `roots` (OutputRoot + outputRoot, дедуп;
  folder НЕ входит — корни InProject в sandbox.rs 3.2). Граница I/O — образец 3.2: 0 I/O в
  src (текст параметром, FsFacts — факты диска); запись на диск — вызывающая сторона
  (RegistryLoad::Seed флаг). Связь с 3.1: Recipe.prompt остаётся голым именем; резолв через
  projects::prompt_path (вызывающая сторона, паттерн Program.cs:1269–1271); закладки 3.1
  заменены ссылками, тесты 3.1 не тронуты (git diff — ровно 2 док-хунка). Settings +
  `project_name_max_len` (дефолт 60 — Projects.cs:124, образцово 3.4). Тесты: +25
  (studio-core 138 = 127 lib + 6 public_api + 5 sandbox; workspace 182 = cli 9 + core 138 +
  queue 35): реестр (seed/parse/resolve/state/find/мутации; SelfTest.cs:438–441 дословно),
  корни, PromptPath (юнит + внешний), parse(снимок) == seed(default Settings) — дважды.
  Мутации ×3: ветка prompt_path, порядок resolve (тема раньше явного id), delete-гейт
  «Общий» — все RED, откатаны. Снимок projects.json (06.12.2026): без секретов (скан
  ревьюера); отличие от реального файла только EOL — git нормализует. Изолированное ревью
  904dc190: «ГОТОВО» (BLOCKER/MAJOR нет; MINOR-1 доки — этот коммит; MINOR-2 тест-ключи
  ProjectNameMaxLen — добавлены тимлидом; MINOR-3 ASCII-фолдинг find против Unicode-тем
  resolve — оговорка в decisions.md + follow-up TODO; NIT delete retain против Remove-first
  — known-bugs). verify.ps1 GREEN (exit 0; честно: первый прогон RED на fmt-гейте —
  cargo fmt, 1 красный из бюджета 2; UNVERIFIED-заявление — текущий GREEN подтверждён
  ревьюером). Закоммичено.

- Фаза 3 (задача 3.6, studio-core tests + чек-лист): зелёные тесты + срез чек-листа
  SelfTest.cs. `docs/selftest-checklist.md` — расширен НА МЕСТЕ (аудит фазы 1 сохранён,
  коммит 6bc3b3c): новая секция «Задача 3.6 — статусы покрытия (2026-12-06)»: все 125
  проверок SelfTest.cs (601 строка) со статусами — covered 20 / deferred 100 / n/a 5;
  per-check таблицы по областям (recipes 17, queue 21, sandbox 6, projects 6,
  licenses/settings 0 — закрыты Rust-тестами 3.1/3.4, прочие 75). Принцип среза:
  полный порт SelfTest — фаза 8. Найдены gap → закрыты 3 новыми тестами (test-only
  добавления, продуктовый diff 0): `build_job.rs::detail_level_selection_matches_csharp`
  (#39, Program.cs:231/SelfTest.cs:185 — 4 ветки: известный уровень как дан, default,
  неизвестный→default, без default→первый в порядке файла);
  `ops.rs::voice_applies_only_to_listed_ids` (#86, SelfTest.cs:421 — голос только
  целевым списком id); `queue.rs::restart_preserves_count_group_steps_and_voice`
  (#90+#106+#107+#109, SelfTest.cs:429/488/490/492 — после перезапуска 4 из 4, группа,
  шаги (done цел, sec=12 через EPSILON, running→waiting Queue.cs:105), голос в payload;
  restart_copy — реальное чтение/запись файла + load, SelfTest.cs:486–487).
  Мутации ×9 (3 продуктовых области: licenses to_lowercase, recipe faces 20000→2000,
  sandbox разделитель '\' + 6 верификаций gap-тестов) — все краснели на сломанном коде
  и откатаны точечно. Тесты: studio-core 139 (+1), studio-queue 37 (+2), cli 9,
  workspace 185 (+3) — все зелёные. verify.ps1 GREEN (exit 0; SKIP ×2 size-gate —
  SKIP ≠ PASS; red_streak 0). Изолированное ревью d30996e8 (~8 мин): «ГОТОВО» —
  независимый пересчёт 20/100/5=125 (покрытие #1–125 полное), 23 проверки сверены с
  C#-якорями, 36 covered-тестов grepped, гейты перезапущены; MINOR (checklist:74/77 —
  неверное имя теста pause_unstarted_only → pause_unpause_only_unstarted, ops.rs:139)
  исправлен тимлидом; README.md дополнен строкой индекса чек-листа. Закоммичено.

- Фаза 3 (задача 3.7, studio-cli): `make` — вертикальный срез order_of_work п.3 (CLI make
  dry-run). Parse аргументов → payload (24 ключа, порядок C# JsonObject) → BuildJob →
  JobQueue::add (путь Enqueue окна, parity-map:62); коды возврата 0/1/2 паритет
  (parity-map:59); справка дословно Program.cs:1325–1327, «QUEUED {id}» :1422, sandbox-
  отказ в BuildJob до Add (DoD). Interim до фазы 7: прямая запись queue.json (не HTTP
  api/run — daemon фазы 2 без API очереди), триггер возврата — фаза 7 (decisions.md);
  гонка Load+Add + degraded — known-bugs [Open]. 18 тестов studio-cli (real temp AiRoot,
  реальный queue.json, моков нет), мутации ×3; изолир. ревью 98abe27c «ГОТОВО» (свой E2E
  бинарника: QUEUED/usage/sandbox дословно); MINOR-1 (flake PID-temp → nanos-суффикс) +
  MINOR-3 (BOM recipes.json) исправлены тимлидом. Закоммичено.

- Фаза 5 (крейт studio-theme, стилевой файл — п.4 order_of_work / DoD C.7 «5 Стилевой файл»):
  `studio-theme` — zero-deps крейт: токены темы, пиксельные примитивы, showcase всех 17
  шаблонов. `theme/pixel.json` (73 строки, схема C.5 ПРОМПТ:557–590): палитры dark/light
  (12 hex дословно :562–563), статусы, accent, dither bayer4x4, spacing/border/shadow/type/
  focus/cursor/scrollbar/disabled/contrast. `src/tokens.rs` (830) — зеркало pixel.json с
  якорями файл:строка; `src/templates.rs` (548) — 17 шаблонов (TemplateKey::ALL, порядок
  :188: panel_bezel…queue_readout); `src/dither.rs` (155) — Bayer 4×4 стандартная (B2→B4),
  threshold/transition без сглаживания; `src/pixel.rs` (382) — Grid/Mask, outline_1px
  4-соседство, sprite_shade свет-сверху/тень-снизу, integer_scale/nearest (анти-слоп);
  `src/contrast.rs` (193) — WCAG 2.1 (пороги 4.5 text / 3.0 border-focus; минимум 3.28 =
  light accent/bg, спека :592 — пересчитано независимо ревьюером); `src/color.rs` (75) —
  строгий #rrggbb; `src/minijson.rs` (335, #[cfg(test)]) — зеркальная сверка pixel.json
  7 тестами. gpui/serde на уровне workspace НЕ подключены (нет [workspace.dependencies]) →
  крейт чистый Rust; showcase = headless-тесты (визуальный рендер невозможен без gpui;
  ResolvedBlock-формат = что ui-qa §7 будет сверять в фазе 6). Тесты: studio-theme 70
  (50 lib + 20 integration/showcase) — зелёные; clippy/fmt exit 0. Мутации ×4 (Bayer-ячейка,
  ключ шаблона, hex палитры, type scale) — все краснели, откачены. verify.ps1 — GREEN после
  закрытия WIP медиа (тимлид). Изолированное ревью 27870c5a (~31 мин): «ГОТОВО» — независимый
  пересчёт 20 контрастных пар, 17 ключей в порядке спеки, Bayer вручную, 9 значений токенов
  построчно, мутации правдоподобны, сканы чисты. ASSUMPTIONS (skeleton=Pending, автоскрытие
  тоста, mapping кнопки, 4-соседство) — подтвердить в фазе 6/владельцу (NIT-2). Закоммичено.

- Фаза 4 (крейт studio-media, п.5 order_of_work / DoD C.7 «4 Движки» — медиа-часть): адаптеры движков
  + VRAM-мьютекс. `ComfyClient` (comfy.rs, 998) — POST /prompt дословно (порядок ключей C#
  JsonObject), WS-прогресс (RFC 6455, рукописные SHA-1/base64), один retry при retryable, outputs
  (temp-пропуск/subfolder/distinct), фоновый VRAM-сэмплер /system_stats, put_input,
  interrupt/delete_from_queue/free без cancel-токена (очистка VRAM обязана уйти в провод после
  отмены владельца); `MediaConfig` (config.rs, 109) — все хардкоды C# дословно с якорями
  (таймауты/ретраи/num_ctx 8192/keep_alive); рукописный HTTP/1.1 (http.rs, 524) поверх TcpStream
  (таймауты+отмена через select!, без reqwest/hyper); WS-клиент (ws.rs, 370) — рукопожатие с
  проверкой Sec-WebSocket-Accept, фреймы/фрагментация/ping/pong/close; `LlmClient` (llm.rs, 343) —
  Ollama /api/chat NDJSON, keep_alive 0(число)/«2m»(строка) дословно (Llm.cs:33,46), images
  base64, loaded (/api/ps, round-to-even), unload без ct (Llm.cs:91–94); TTS (tts.rs, 323) —
  сборка команд tts_say.py/tts_prep.py дословно, разбор PROGRESS/PREP/wav, rename pNN, prep.json
  (скрипты не запускаются — правило 2); `VramMutex` (vram.rs, 119) — tokio Semaphore(1) в Arc
  (acquire_owned, tokio ≥1.53), порог из Settings::vram_mutex_gb (14.4 ГБ — конфиг; требование
  parity-map:132, в C# нет), VramGuard drop≈Release (Program.cs:724), VramBusy дословно
  (Program.cs:721), parse_vram_csv МиБ→ГБ /1000; `plan.rs` (77) — шов BuildJob: VramAction/
  FREE_ALL/JUDGE/vram_actions как данные (воркер исполняет под мьютексом) + документ пробела
  studio-core (EngineSink + RunItem). Тесты: studio-media 47 (lib 3 + comfy_client 14 + llm 11 +
  smoke 2 + tts 12 + vram 5) — харнесс свой (tests/common, моков нет); мутации ×5 краснели/
  откачены. Изолир. ревью 0b9328e1: «НЕ ГОТОВО» → MAJOR-1 исправлен (llm.unload с отменённым
  токеном не доходил до провода — llm.rs:281–292 + регресс-тест tests/llm.rs:373–398) → 47/47,
  гейты 0; ре-верификация 08.12 — «ГОТОВО». MINOR-1/2 приняты с пометкой (decisions/known-bugs).
  Живое железо — SKIP «отложено до cutover» (ПРОМПТ:620). Урок: цикличность accept-key харнеса —
  щит только RFC-векторы (поймали опечатку SHA-1 h2; known-bugs [Open]). Закоммичено.

- Фаза 4 (DoD C.7 «4 Движки», proc-часть, п.5 order_of_work): крейт `studio-proc` — управление
  процессами Windows: Job Object (`KILL_ON_JOB_CLOSE` всегда + лимиты из конфига), менеджер
  процессов (`CreateProcessW` CREATE_SUSPENDED → привязка к Job → `ResumeThread` — 0 сирот,
  гонка с внуками исключена), PID-файлы с защитой от протухшего PID (сверка имени образа,
  kill чужих запрещён), watchdog (зависание/зацикливание → останов дерева + отчёт JSON Lines),
  детект портов 8188/11434/8190 (`Get-NetTCPConnection -State Listen`, не netstat), инвентаризация
  (`Get-CimInstance Win32_Process` + RAM `K32GetProcessMemoryInfo` + VRAM `nvidia-smi`),
  классификация 11 ролей (паритет Procs.cs:53–71); все числа из settings.json; 66 тестов
  (реальные дети cmd/ping + .bat с внуком, temp-каталоги, моков нет); движки не запускались.

- Задача 6.0b (slice фазы 7.1, пререквизит фазы 6): модуль `studio-api::read` — in-process
  read-фасад (типизированные снимки очереди/рецептов/настроек/проектов под виджеты UI-вкладок
  «Очередь»/«Создать»/«Настройки»; граница ui → core+theme+api — UI не зависит от studio-queue
  напрямую); постановка `enqueue` только через `studio_core::build_job` (единая точка входа,
  дословный паритет C# Enqueue Program.cs:186–197); `restore` — builder для `queue.load`
  владельца; у фасада НЕТ методов start/pause/resume/stop (правило 4 — ▶ только владелец);
  снапшот-типы `serde::Serialize` только (без Deserialize); очередь — только через API
  `JobQueue` (прямых чтений/записей queue.json из фасада нет); 16 тестов (real temp AiRoot,
  моков нет).

- Задача 7.2 (фаза 7 «API и мосты», HTTP-ядро): модуль `studio-api::http` — рукописный HTTP/1.1
  сервер (решение D-P7-1: без hyper/reqwest/axum — нулевые НОВЫЕ зависимости, корневой
  Cargo.toml/Cargo.lock не тронуты); bind ТОЛЬКО 127.0.0.1 (порт из `Settings.daemon_port`),
  порт-лок единственного инстанса (`PortInUse`), персистентный accept-цикл (демон жив до STOP —
  решение фазы 0), thread-per-connection (std threads); парсинг с лимитами из конфига (заголовки
  16 KiB/100 строк → 431, тело 1 MiB → 413 отказ ДО чтения, битый запрос → 400, chunked → 501,
  дубль Content-Length → 400 request-smuggling, absolute-form → 400, HTTP/1.1 без Host → 400,
  ограниченный read_line против гигантских строк); Origin-гейт СТРОЖЕ C# (все не-GET без своего
  Origin из allowlist localhost/127.0.0.1 → 403; GET — пропуск; decisions:72–74); таймауты на все
  обработчики (socket + дедлайн разбора + keep-alive-пауза → 408, бюджет обработчика → 503);
  keep-alive + ошибки → close (паритет C# Response.Close()); маршрутизация (method,path)→handler,
  GET-whitelist → 405 (паритет Dashboard.cs:132), тело POST → `serde_json::Map` готово для
  `ReadFacade::enqueue` (7.3); cross-crate: `studio-core/settings.rs` +5 полей
  (ApiTimeoutSec/ApiHandlerTimeoutSec/ApiMaxBodyBytes/ApiMaxHeaderBytes/ApiMaxHeaderCount — только
  поля структуры, D-P7-8, known-bugs:44–49); 58 тестов studio-api (42 http: Origin-матрица,
  405/404, таймауты из конфига, 8 параллельных клиентов, парсинг-кейсы, loopback, порт-лок,
  keep-alive, пайплайн, bound-before-EOF; моков нет), мутации ×3 автора + ×5 ревьюера + ×2
  добивки (MINOR-1/2); изолир. ревью c4f7f466 «ГОТОВО» (BLOCKER 0; MAJOR-1 доки — этот коммит;
  MINOR-1/2 закрыты тестами, MINOR-3/NIT-1 отложены). Фолбэк на hyper не потребовался.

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
- 15.12.2026: валюта UI - рубли (решение владельца): метки «ден. ед.»/«ден.» заменены на «₽» в spend.rs/lib.rs и тестах; имена полей *MicroUsd* - легаси-нейминг (значения = микрорубли), записано в doc spend.rs.
