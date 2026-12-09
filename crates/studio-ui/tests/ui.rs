//! Headless UI-тесты оболочки (задача 6.0) и формы «Создать» (задача 6.1b): рендер кадра,
//! клик по вкладке, ввод в инпуты, постановка в очередь через фасад, чтение строк статуса
//! через AccessKit-элементы.
//!
//! Правило `crates/studio-ui/AGENTS.md`: тест ведёт себя как человек (клик/ввод по элементу),
//! а не вызывает обработчики напрямую. Фикстура — реальный временный `AiRoot` (моков нет):
//! `settings.json` + `app/recipes.json`, очередь — настоящая (образец — фикстура studio-cli 3.7).

use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size};
use serde_json::Value;
use studio_api::ReadFacade;
use studio_core::Settings;
use studio_ui::Shell;

/// Тест-рецепты (минимальный inline-JSON — как в тестах studio-core/studio-cli): photo
/// (comfy) с опциями aspect/count — форма «Создать» показывает именно их.
const RECIPES: &str = r#"[
    { "key": "photo", "title": "Фото", "engine": "comfy", "kind": "Images",
      "options": [ "aspect", "count" ] }
]"#;

/// Фикстура: реальный временный `AiRoot` + `settings.json` + `app/recipes.json`; фасад —
/// одной сборкой приложения (паритет `run()`: `studio_api::read::open_app`). Наносекунды
/// в имени — уникальность на прогон (урок studio-cli 3.7 MINOR-1: переиспользование PID).
fn fixture_root(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-61b-{nanos}-{tag}"));
    std::fs::create_dir_all(root.join("app")).expect("временный каталог создаётся");
    let settings = root.join("settings.json");
    // AiRoot — временный корень: песочница живая, только здесь и в папках проектов.
    let json = serde_json::json!({ "AiRoot": root.to_string_lossy() });
    std::fs::write(
        &settings,
        serde_json::to_string_pretty(&json).expect("json"),
    )
    .expect("settings.json");
    std::fs::write(root.join("app").join("recipes.json"), RECIPES).expect("recipes.json");
    root
}

fn fixture_facade(tag: &str) -> Arc<ReadFacade> {
    let root = fixture_root(tag);
    studio_api::read::open_app(&root.join("settings.json"))
}

/// Элементы queue.json с диска (реальный файл очереди фикстуры).
fn queue_items(facade_root: &std::path::Path) -> Vec<Value> {
    let queue_file = {
        let s = Settings::load(&facade_root.join("settings.json"));
        s.queue_file()
    };
    let text = std::fs::read_to_string(&queue_file).expect("queue.json существует");
    let v: Value = serde_json::from_str(&text).expect("queue.json — валидный JSON");
    v.get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn open_shell_with(cx: &mut TestAppContext, facade: Arc<ReadFacade>) -> gpui_kit::AnyWindowHandle {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(1280.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            // Фасад переносится в замыкание (build — FnOnce): владелец у окна.
            |window, cx| cx.new(|cx| Shell::new("Общий", facade, window, cx)),
        )
        .expect("окно оболочки")
        .0
    })
}

fn open_shell(cx: &mut TestAppContext, tag: &str) -> gpui_kit::AnyWindowHandle {
    open_shell_with(cx, fixture_facade(tag))
}

/// Постановка тестовой задачи через фасад (реальный `BuildJob` + реальная очередь фикстуры):
/// рецепт photo, тема, бриф ≥ 4 букв (иначе `IdeaTooShort` — не цель теста).
fn enqueue_job(facade: &ReadFacade, topic: &str) {
    let mut p = serde_json::Map::new();
    p.insert("recipe".to_string(), Value::String("photo".to_string()));
    p.insert("topic".to_string(), Value::String(topic.to_string()));
    p.insert(
        "text".to_string(),
        Value::String(format!("Задача «{topic}» для очереди тестов")),
    );
    facade.enqueue(&p).expect("постановка в очередь фикстуры");
}

#[gpui_kit::test]
fn shell_switches_tab_and_theme_through_ui(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "switch");

    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "стартовое состояние"
        );

        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Тёмная"),
            "клик по вкладке «Очередь»"
        );

        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Светлая"),
            "клик по переключателю темы"
        );

        // Негатив: вкладка остаётся прежней после переключения темы, а не сбрасывается.
        window.click("tab-settings", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Настройки · Светлая"),
            "вкладка «Настройки» на светлой теме"
        );
    });
}

/// Стартовая оболочка: тёмная тема, первая вкладка, шапка проекта (перенесено из юнит-тестов
/// 6.0: `Shell::new` требует окно и фасад — 6.1b).
#[gpui_kit::test]
fn shell_starts_on_first_tab_and_dark_theme(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "start");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Создать · Тёмная"));
        // Форма «Создать» видна на стартовой вкладке (6.1b).
        assert!(!window.find_all("create-submit").is_empty());
    });
}

/// Переключения темы и вкладки меняют палитру и строку статуса (перенесено из юнит-тестов 6.0).
#[gpui_kit::test]
fn select_and_toggle_change_state(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "toggle");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Настройки · Светлая"));
    });
}

/// Вкладка «Создать»: ввод темы/брифа и «Поставить в очередь» → «QUEUED {id}», задача
/// реально в queue.json фикстуры (постановка только через фасад, 6.1b).
#[gpui_kit::test]
fn create_form_queues_through_ui(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-61b-{nanos}-queue"));
    // Фикстура с предсказуемым корнем — чтобы проверить queue.json на диске.
    std::fs::create_dir_all(root.join("app")).expect("временный каталог");
    let settings = root.join("settings.json");
    let json = serde_json::json!({ "AiRoot": root.to_string_lossy() });
    std::fs::write(
        &settings,
        serde_json::to_string_pretty(&json).expect("json"),
    )
    .expect("settings");
    std::fs::write(root.join("app").join("recipes.json"), RECIPES).expect("recipes.json");
    let facade = studio_api::read::open_app(&settings);

    cx.update(gpui_kit::init);
    let handle = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(1280.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            // Фасад переносится в замыкание (build — FnOnce): владелец у окна.
            |window, cx| cx.new(|cx| Shell::new("Общий", facade, window, cx)),
        )
        .expect("окно оболочки")
        .0
    });

    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Опции выбранного рецепта (aspect/count) — форма показывает только разрешённые.
        assert!(!window.find_all("create-param-aspect").is_empty());
        assert!(!window.find_all("create-param-count").is_empty());

        window.click("create-topic", cx);
        window.input("Коты", cx);
        window.click("create-brief", cx);
        window.input("Кот на подоконнике", cx);
        window.click("create-submit", cx);
        window.render_frame(cx);

        // Снимок держим в переменной: label() возвращает &str из снимка (E0716).
        let snapshot = window.find("create-status");
        let status = snapshot.label().map(str::to_string).unwrap_or_default();
        assert!(
            status.starts_with("QUEUED ") && status.len() == "QUEUED ".len() + 8,
            "статус постановки: {status}"
        );
    });

    // Реальный файл очереди фикстуры: ровно одна задача, ждёт ▶ (правило 4).
    let items = queue_items(&root);
    assert_eq!(items.len(), 1, "задача реально в queue.json");
    assert_eq!(items[0]["status"], Value::String("waiting".to_string()));
}

/// Пустой бриф — отказ `BuildJob` дословно в строке статуса (UI валидацию не дублирует).
#[gpui_kit::test]
fn create_empty_brief_refused_verbatim(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "empty-brief");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-topic", cx);
        window.input("Коты", cx);
        // Бриф пуст — submit без ввода в create-brief.
        window.click("create-submit", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("create-status").label(),
            Some("Напиши или вставь текст задачи."),
            "отказ BuildJob дословно (Program.cs:309)"
        );
    });
}

/// Негатив по правилу 4: в форме «Создать» НЕТ кнопок start/pause/resume/stop —
/// ▶ и управление запуском только у владельца.
#[gpui_kit::test]
fn create_has_no_start_controls(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "no-start");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for forbidden in [
            "btn-start",
            "btn-pause",
            "btn-resume",
            "btn-stop",
            "start",
            "stop",
        ] {
            assert!(
                window.find_all(forbidden).is_empty(),
                "запрещённый контрол {forbidden} не должен существовать (правило 4)"
            );
        }
        // Единственное действие формы — постановка в очередь.
        assert!(!window.find_all("create-submit").is_empty());
    });
}

/// Форма «Создать» живёт в обеих темах: переключение темы не ломает инпуты и статус.
#[gpui_kit::test]
fn create_form_renders_in_both_themes(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "themes");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!window.find_all("create-topic").is_empty(), "тёмная тема");
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("create-topic").is_empty(),
            "светлая тема: форма на месте"
        );
        assert_eq!(window.find("status").label(), Some("Создать · Светлая"));
    });
}

/// Некорректный бриф (MINOR-2 ревью 09.12.2026): непустой, но < 4 букв/цифр →
/// `IdeaTooShort` дословно (`Program.cs:311–312`; `build_job.rs:500–501`) — второй
/// вариант отказа `BuildJob` после `IdeaMissing`.
#[gpui_kit::test]
fn create_short_brief_refused_verbatim(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "short-brief");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-topic", cx);
        window.input("Коты", cx);
        window.click("create-brief", cx);
        window.input("аб", cx);
        window.click("create-submit", cx);
        window.render_frame(cx);
        let snapshot = window.find("create-status");
        assert_eq!(
            snapshot.label(),
            Some("Текст «аб» слишком короткий — похоже на случайное нажатие. Допиши задачу или нажми «Запустить всё равно»."),
            "отказ BuildJob дословно (Program.cs:312)"
        );
    });
}

/// Tab-порядок полей формы (контракт 6.1b «focus/tab order»): Tab переводит фокус
/// с поля на поле — клавиатурный путь ввода, не только клик.
#[gpui_kit::test]
fn create_form_tab_order_moves_focus(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "tab-order");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Клик ставит фокус на первое поле формы.
        window.click("create-topic", cx);
        assert_eq!(window.find("create-topic").focused(), Some(true));
        // Tab — фокус уходит на следующее поле (бриф).
        window.press("tab", cx);
        assert_eq!(
            window.find("create-brief").focused(),
            Some(true),
            "Tab переводит фокус с темы на бриф"
        );
        // Обратно Shift+Tab не проверяем: полный клавиатурный проход — приёмка 6.5.
    });
}

// ── «Очередь» (задача 6.2): снимок через фасад, операции владельца, регресс правила 4 ──

/// Пустая очередь — явное пустое состояние, не «здоровый» список; «ждёт ▶ владельца».
#[gpui_kit::test]
fn queue_tab_empty_state(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "queue-empty");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-empty").is_empty(),
            "пустая очередь — явное пустое состояние"
        );
        assert_eq!(
            window.find("queue-running").label(),
            Some("ждёт ▶ владельца"),
            "▶ нажимает владелец (правило 4)"
        );
    });
}

/// Строки и сортировка: позиции 1..3 в порядке очереди, сводка счётчиков из снимка.
#[gpui_kit::test]
fn queue_tab_rows_sorted_by_position(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-rows");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    enqueue_job(&facade, "Гамма");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        for (i, topic) in ["Альфа", "Бета", "Гамма"].iter().enumerate() {
            // Снимок в переменной: label() borrow'ит из снимка (E0716).
            // Метка строки: «#позиция статус · тема · группа · рецепт».
            let snap = window.find(format!("queue-row-{i}"));
            let label = snap.label().unwrap_or_default();
            assert!(
                label.starts_with(&format!("#{} Ожидает · {topic}", i + 1)),
                "строка {i} в позиции: {label}"
            );
        }
        let counts_snap = window.find("queue-counts");
        let counts = counts_snap.label().unwrap_or_default();
        assert!(counts.contains("Ожидает: 3"), "сводка счётчиков: {counts}");
    });
}

/// Отмена: waiting → Отменено (операция владельца через фасад, Queue.cs:295–306);
/// отменённая строка больше не отменяема (только не начатые).
#[gpui_kit::test]
fn queue_tab_cancel_row(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-cancel");
    enqueue_job(&facade, "Коты");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        window.click("queue-cancel-0", cx);
        window.render_frame(cx);
        let snap = window.find("queue-row-0");
        let label = snap.label().unwrap_or_default();
        assert!(label.contains("Отменено"), "статус после отмены: {label}");
        assert!(
            window.find_all("queue-cancel-0").is_empty(),
            "отменённая строка не отменяема (Queue.cs:295–306)"
        );
    });
}

/// Hold: waiting → Пауза → Возобновить → Ожидает (QueueOps.cs — только не начатые).
#[gpui_kit::test]
fn queue_tab_pause_resume_row(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-pause");
    enqueue_job(&facade, "Коты");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        window.click("queue-pause-0", cx);
        window.render_frame(cx);
        let snap = window.find("queue-row-0");
        let label = snap.label().unwrap_or_default();
        assert!(label.contains("Пауза"), "статус после паузы: {label}");
        window.click("queue-unpause-0", cx);
        window.render_frame(cx);
        let snap = window.find("queue-row-0");
        let label = snap.label().unwrap_or_default();
        assert!(
            label.contains("Ожидает"),
            "статус после возобновления: {label}"
        );
    });
}

/// Негатив по правилу 4: на вкладке «Очередь» НЕТ запуска/остановки движка —
/// ▶ нажимает только владелец; флаг running — только чтение.
#[gpui_kit::test]
fn queue_tab_no_start_controls(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "queue-no-start");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        for forbidden in [
            "btn-start",
            "start",
            "btn-stop",
            "stop",
            "resume-engine",
            "launch",
        ] {
            assert!(
                window.find_all(forbidden).is_empty(),
                "запрещённый контрол {forbidden} не должен существовать (правило 4)"
            );
        }
        // Единственные контролы — операции очереди владельца и флаг только для чтения.
        assert!(!window.find_all("queue-running").is_empty());
    });
}

// ── «Результаты» и «Сравнить» (задача 6.3): данные только через фасад ──

/// Пустая галерея «Результаты» — явное пустое состояние (не «здоровый» список).
#[gpui_kit::test]
fn results_tab_empty_state(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "results-empty");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-results", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("results-empty").is_empty(),
            "пустая галерея — явное пустое состояние"
        );
    });
}

/// Пустое «Сравнить» — явное пустое состояние.
#[gpui_kit::test]
fn compare_tab_empty_state(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "compare-empty");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-compare", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("compare-empty").is_empty(),
            "пустое «Сравнить» — явное пустое состояние"
        );
    });
}

/// Карточки сравнений: без решения владельца — «ждёт» (правило 6 — вкус решает человек,
/// не автоматический «лучший»); с решением — «решение принято».
#[gpui_kit::test]
fn compare_tab_pending_and_decided(cx: &mut TestAppContext) {
    let root = fixture_root("compare-cards");
    let reviews = root.join("app").join("reviews");
    std::fs::create_dir_all(&reviews).expect("каталог reviews");
    std::fs::write(
        reviews.join("20261209-000000-voice.json"),
        r#"{ "title": "Голос для Истока", "question": "Какой диктор лучше?",
             "from": "сессия CosyVoice",
             "pairs": [ { "a": { "label": "Qwen3", "path": "x.wav" },
                         "b": { "label": "CosyVoice", "path": "y.wav" } } ] }"#,
    )
    .expect("пары");
    std::fs::write(
        reviews.join("20261209-111111-refs.json"),
        r#"{ "title": "Доска референсов", "question": "Что взять в ролик?",
             "from": "motion-director", "status": "done",
             "items": [ { "id": "01", "label": "Латунные поля", "path": "01.png" } ] }"#,
    )
    .expect("набор");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-compare", cx);
        window.render_frame(cx);
        // Порядок детерминированный (по имени файла): пары — первыми.
        let pending = window.find("review-0");
        assert!(
            pending
                .label()
                .unwrap_or_default()
                .contains("ждёт решения владельца"),
            "без решения — «ждёт»: {:?}",
            pending.label()
        );
        let decided = window.find("review-1");
        assert!(
            decided
                .label()
                .unwrap_or_default()
                .contains("решение принято"),
            "с решением — «решение принято»: {:?}",
            decided.label()
        );
    });
}

/// Битый файл сравнения — причина дословно в карточке (честность: не молчаливый пропуск).
#[gpui_kit::test]
fn compare_tab_broken_file_visible(cx: &mut TestAppContext) {
    let root = fixture_root("compare-broken");
    let reviews = root.join("app").join("reviews");
    std::fs::create_dir_all(&reviews).expect("каталог reviews");
    std::fs::write(reviews.join("20261209-222222-bad.json"), "{ не json").expect("битый файл");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-compare", cx);
        window.render_frame(cx);
        let card = window.find("review-0");
        assert!(
            card.label().unwrap_or_default().contains("битый файл"),
            "битый файл виден: {:?}",
            card.label()
        );
    });
}

// ── «Настройки» и «Что работает» (задача 6.4): данные только через фасад ──

/// «Настройки»: числа и пути из модели фасада (конфиг), не из UI-литералов; чистые
/// настройки — без фантомного предупреждения (причина показывается только при фолбэке).
#[gpui_kit::test]
fn settings_tab_shows_values_from_model(cx: &mut TestAppContext) {
    let root = fixture_root("settings-values");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        // Строка «Корень AI» — значение из конфига (временный AiRoot фикстуры).
        let root_str = root.to_string_lossy().to_string();
        let ai_root = window.find("settings-row-ai-root");
        let label = ai_root.label().unwrap_or_default();
        assert!(
            label.contains(&root_str),
            "значение из конфига, не UI-литерал: {label}"
        );
        // Числа из конфига: порт демона (подпись + значение из Settings).
        let port = window.find("settings-row-daemon-port");
        let port_label = port.label().unwrap_or_default();
        assert!(
            port_label.contains("Порт демона"),
            "порт из конфига: {port_label}"
        );
        // Чистые настройки — предупреждения НЕТ (не показываем фантомную причину).
        assert!(
            window.find_all("settings-warning").is_empty(),
            "чистые настройки — без предупреждения"
        );
    });
}

/// Битый settings.json — причина фолбэка дословно (владелец видит, почему настройки
/// взяты по умолчанию; честность, Settings.cs:109–111 — не молчаливый фолбэк).
#[gpui_kit::test]
fn settings_tab_load_warning_verbatim(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-64-{nanos}-warning"));
    std::fs::create_dir_all(root.join("app")).expect("временный каталог");
    let settings = root.join("settings.json");
    // Битый JSON → Settings::load откладывает файл + дефолты + причина (дословно).
    std::fs::write(&settings, "{ не валидный json").expect("settings.json");
    let facade = studio_api::read::open_app(&settings);
    let expected = facade
        .settings_view()
        .load_warning
        .clone()
        .expect("битый файл — причина есть");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        let warning = window.find("settings-warning");
        assert_eq!(
            warning.label(),
            Some(expected.as_str()),
            "причина дословно (Settings.cs:109–111)"
        );
    });
}

/// Негатив: на вкладке «Настройки» НЕТ контролов правки — фасад read-only (6.0b),
/// правка настроек — отдельная задача 6.4b (валидация + атомарное сохранение).
#[gpui_kit::test]
fn settings_tab_has_no_edit_controls(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "settings-no-edit");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        for forbidden in [
            "settings-save",
            "settings-edit",
            "settings-input",
            "btn-save",
        ] {
            assert!(
                window.find_all(forbidden).is_empty(),
                "контрол правки {forbidden} не должен существовать (read-only, 6.4b)"
            );
        }
        // Строки только для чтения на месте.
        assert!(!window.find_all("settings-row-ai-root").is_empty());
    });
}

/// «Что работает»: честное «нет данных» (studio-proc вне границы UI) — не «здоровый»
/// статус; кнопок действий НЕТ (правило 4 — ▶ и запуск движков только у владельца).
#[gpui_kit::test]
fn health_tab_shows_no_data(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "health-no-data");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-health", cx);
        window.render_frame(cx);
        let empty = window.find("health-empty");
        let label = empty.label().unwrap_or_default();
        assert!(label.contains("Нет данных"), "явное «нет данных»: {label}");
        // Негатив по правилу 4: нет кнопок запуска/остановки/действия движка.
        for forbidden in [
            "btn-start",
            "start",
            "btn-stop",
            "stop",
            "health-action",
            "launch",
        ] {
            assert!(
                window.find_all(forbidden).is_empty(),
                "запрещённый контрол {forbidden} не должен существовать (правило 4)"
            );
        }
    });
}

/// «Настройки» и «Что работает» живёт в обеих темах: переключение темы не ломает
/// строки и пустое состояние.
#[gpui_kit::test]
fn settings_and_health_render_in_both_themes(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "settings-health-themes");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("settings-row-ai-root").is_empty(),
            "тёмная тема: строки на месте"
        );
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("settings-row-ai-root").is_empty(),
            "светлая тема: строки на месте"
        );
        window.click("tab-health", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("health-empty").is_empty(),
            "светлая тема: «Что работает» на месте"
        );
        assert_eq!(
            window.find("status").label(),
            Some("Что работает · Светлая")
        );
    });
}

// ── Клавиатурная навигация (задача 6.5a): Tab-порядок + активация Enter/Space ──

/// Вкладки — Tab-остановки: клик даёт фокус, Tab переводит фокус на следующую
/// вкладку (порядок `Tab::ALL`: theme-toggle → вкладки → содержимое).
#[gpui_kit::test]
fn header_tabs_navigate_with_tab_key(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "tab-nav");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-create", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-create").focused(),
            Some(true),
            "клик по вкладке даёт фокус (Tab-остановка)"
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-queue").focused(),
            Some(true),
            "Tab переводит фокус на следующую вкладку"
        );
        // Tab — только фокус, вкладка не выбирается (выбор — Enter/Space/клик).
        assert_eq!(window.find("status").label(), Some("Создать · Тёмная"));
    });
}

/// Активация Enter: фокус на вкладке + Enter — вкладка выбирается (`ClickEvent::Keyboard`
/// в `on_click`, правило gpui-kit: `track_focus` + `on_click` активируется с клавиатуры).
#[gpui_kit::test]
fn tab_activates_with_enter_key(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "tab-enter");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-create", cx);
        window.render_frame(cx);
        window.press("tab", cx); // фокус → tab-queue (выбор ещё «Создать»)
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Создать · Тёмная"));
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Тёмная"),
            "Enter активирует вкладку под фокусом"
        );
    });
}

/// Активация Space: то же, что Enter (кнопки активируются на key-up).
#[gpui_kit::test]
fn tab_activates_with_space_key(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "tab-space");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-create", cx);
        window.render_frame(cx);
        window.press("tab", cx); // фокус → tab-queue
        window.render_frame(cx);
        window.press("space", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Тёмная"),
            "Space активирует вкладку под фокусом"
        );
    });
}

/// Переключатель темы — Tab-остановка и активируется Enter (клавиатурный путь):
/// клик фокусирует и переключает тему, Enter переключает обратно.
#[gpui_kit::test]
fn theme_toggle_activates_with_enter_key(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-enter");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("theme-toggle").focused(),
            Some(true),
            "клик по переключателю даёт фокус"
        );
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Светлая"),
            "клик переключает тему"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "Enter активирует переключатель (клавиатурный путь)"
        );
    });
}

// ── Срез 6.5b: роль slider у темы — стрелки + Home/End, значение через AccessKit ──

/// Стрелки у переключателя темы (роль slider): left/right переключают тему.
#[gpui_kit::test]
fn theme_toggle_arrows_switch_theme(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-arrows");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Клик фокусирует переключатель (тема → Светлая).
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Создать · Светлая"));
        // Стрелка — переключение (slider: значение меняется стрелками).
        window.press("left", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "стрелка left переключает тему"
        );
        window.press("right", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Светлая"),
            "стрелка right переключает тему"
        );
    });
}

/// Home/End у переключателя темы: Home — первая тема (Тёмная), End — последняя (Светлая).
#[gpui_kit::test]
fn theme_toggle_home_end_set_theme(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-home-end");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("theme-toggle", cx); // фокус + тема → Светлая
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Создать · Светлая"));
        // End — последняя тема шкалы (Светлая): уже Светлая, но ставит явно.
        window.press("home", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "Home ставит первую тему (Тёмная)"
        );
        window.press("end", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Светлая"),
            "End ставит последнюю тему (Светлая)"
        );
    });
}

/// Значение slider'а через AccessKit: `aria_label` переключателя содержит текущую тему.
#[gpui_kit::test]
fn theme_toggle_slider_value_via_accesskit(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-a11y");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let toggle = window.find("theme-toggle");
        assert_eq!(toggle.role(), Some(gpui_kit::Role::Slider), "роль slider");
        assert_eq!(
            toggle.label(),
            Some("Тема: Тёмная"),
            "значение темы через AccessKit (aria_label)"
        );
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("theme-toggle").label(),
            Some("Тема: Светлая"),
            "значение обновляется при смене темы"
        );
    });
}

/// MINOR-1 ревью 6.5a: переключатель темы достижим по Tab (это Tab-остановка —
/// снятие `tab_stop` у темы должно ловиться тестом, а не только кликом).
#[gpui_kit::test]
fn theme_toggle_reachable_via_tab(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-tab-reach");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Tab-порядок: theme-toggle — первая остановка (шапка до вкладок). С фокуса
        // на последней вкладке Tab замыкает порядок на theme-toggle.
        window.click("tab-health", cx);
        window.render_frame(cx);
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("theme-toggle").focused(),
            Some(true),
            "Tab-порядок замыкается на theme-toggle (Tab-остановка)"
        );
    });
}
