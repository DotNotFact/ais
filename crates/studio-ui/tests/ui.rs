//! Headless UI-тесты оболочки (задача 6.0) и формы «Создать» (задача 6.1b): рендер кадра,
//! клик по вкладке, ввод в инпуты, постановка в очередь через фасад, чтение строк статуса
//! через AccessKit-элементы.
//!
//! Правило `crates/studio-ui/AGENTS.md`: тест ведёт себя как человек (клик/ввод по элементу),
//! а не вызывает обработчики напрямую. Фикстура — реальный временный `AiRoot` (моков нет):
//! `settings.json` + `app/recipes.json`, очередь — настоящая (образец — фикстура studio-cli 3.7).

use std::sync::Arc;

use gpui_kit::test::{TestQueryExt, TestWindowExt};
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
    fixture_root_ext(tag, Value::Null)
}

/// Фикстура с дополнительными ключами `settings.json` (объект `extra`): тесты
/// реестра `Models` (цены) и других полей настроек. Остальное — как `fixture_root`.
fn fixture_root_ext(tag: &str, extra: Value) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-61b-{nanos}-{tag}"));
    std::fs::create_dir_all(root.join("data")).expect("временный каталог создаётся");
    let settings = root.join("settings.json");
    // AiRoot — временный корень: песочница живая, только здесь и в папках проектов.
    let mut json = serde_json::json!({ "AiRoot": root.to_string_lossy() });
    if let Value::Object(map) = extra {
        for (key, value) in map {
            json[key] = value;
        }
    }
    std::fs::write(
        &settings,
        serde_json::to_string_pretty(&json).expect("json"),
    )
    .expect("settings.json");
    std::fs::write(root.join("data").join("recipes.json"), RECIPES).expect("recipes.json");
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

fn open_shell_with(cx: &TestAppContext, facade: Arc<ReadFacade>) -> gpui_kit::AnyWindowHandle {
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
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .expect("окно оболочки")
        .0
    })
}

fn open_shell(cx: &TestAppContext, tag: &str) -> gpui_kit::AnyWindowHandle {
    open_shell_with(cx, fixture_facade(tag))
}

/// Окно заданного размера: каркас UIX проверяется на 375 / 768 / 1280 px.
fn open_shell_sized(
    cx: &TestAppContext,
    tag: &str,
    width: f32,
    height: f32,
) -> gpui_kit::AnyWindowHandle {
    let facade = fixture_facade(tag);
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(width), px(height)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .expect("окно оболочки")
        .0
    })
}

/// Вкладка «Документы»: список `docs\*.md` и текст выбранного (v1).
#[gpui_kit::test]
fn docs_tab_lists_and_shows_document(cx: &mut TestAppContext) {
    let root = fixture_root("docs-tab");
    std::fs::create_dir_all(root.join("docs")).expect("docs");
    std::fs::write(root.join("docs").join("a.md"), "# Заголовок A\nтекст\n").expect("a.md");
    std::fs::write(root.join("docs").join("b.md"), "# Заголовок B\n").expect("b.md");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-docs", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("docs-list").is_empty(),
            "список документов"
        );
        window.click("docs-item-b.md", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("docs-content").is_empty(),
            "текст документа"
        );
    });
}

/// Разрушительное «Убрать» в очереди требует второго клика (P0 UI-аудита).
#[gpui_kit::test]
fn queue_remove_needs_second_click(cx: &mut TestAppContext) {
    let root = fixture_root("queue-confirm");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    enqueue_job(&facade, "Подтверждение");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(!window.find_all("queue-row-0").is_empty(), "строка есть");
        window.click("detail-remove", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-row-0").is_empty(),
            "первый клик только спрашивает"
        );
        window.click("detail-remove", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("queue-row-0").is_empty(),
            "второй клик убирает"
        );
    });
}

/// «Очистить завершённые» требует второго клика (P0 UI-аудита, пункт 4): первый
/// клик только спрашивает, второй убирает завершённые; ждущие остаются.
#[gpui_kit::test]
fn queue_clear_needs_second_click_and_keeps_waiting(cx: &mut TestAppContext) {
    let root = fixture_root("queue-clear-confirm");
    let settings = Settings::load(&root.join("settings.json"));
    let queue_file = settings.queue_file();
    if let Some(parent) = queue_file.parent() {
        std::fs::create_dir_all(parent).expect("каталог очереди");
    }
    let doc = serde_json::json!({
        "running": false,
        "items": [
            {
                "id": "aaaa0003", "group": "Тест", "status": "done", "mode": "local",
                "added": "2026-12-06T10:00:00", "files": [],
                "payload": { "recipe": "photo", "topic": "Готовая", "text": "нормальный текст задачи" }
            },
            {
                "id": "aaaa0004", "group": "Тест", "status": "waiting", "mode": "local",
                "added": "2026-12-06T10:01:00", "files": [],
                "payload": { "recipe": "photo", "topic": "Ждущая", "text": "нормальный текст задачи" }
            }
        ]
    });
    std::fs::write(&queue_file, doc.to_string()).expect("queue.json фикстуры");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        // Подписи всех строк (порядок не важен — проверяем состав).
        let row_labels = |window: &gpui_kit::Window| -> Vec<String> {
            (0..4)
                .filter_map(|i| {
                    window
                        .find_all(format!("queue-row-{i}"))
                        .first()
                        .map(|snap| snap.label().unwrap_or_default().to_string())
                })
                .collect()
        };
        let labels = row_labels(window);
        assert!(
            labels.iter().any(|l| l.contains("Готовая")),
            "завершённая строка на месте до очистки: {labels:?}"
        );
        // Первый клик — только вопрос: состав строки не изменился.
        window.click("queue-clear", cx);
        window.render_frame(cx);
        let labels = row_labels(window);
        assert!(
            labels.iter().any(|l| l.contains("Готовая")),
            "первый клик не очищает: {labels:?}"
        );
        // Второй клик — очищает завершённые; ждущая остаётся.
        window.click("queue-clear", cx);
        window.render_frame(cx);
        let labels = row_labels(window);
        assert!(
            !labels.iter().any(|l| l.contains("Готовая")),
            "завершённая убрана вторым кликом: {labels:?}"
        );
        assert!(
            labels.iter().any(|l| l.contains("Ждущая")),
            "ждущая не тронута очисткой: {labels:?}"
        );
    });
}

/// Карточка задачи показывает бюджет из payload (F9): токены · секунды · деньги.
#[gpui_kit::test]
fn queue_detail_shows_budget_from_payload(cx: &mut TestAppContext) {
    let root = fixture_root("queue-budget");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let mut p = serde_json::Map::new();
    p.insert("recipe".to_string(), Value::String("photo".to_string()));
    p.insert("topic".to_string(), Value::String("Бюджет".to_string()));
    p.insert(
        "text".to_string(),
        Value::String("задача с бюджетом для теста".to_string()),
    );
    p.insert("maxSeconds".to_string(), Value::from(600));
    p.insert("maxTokens".to_string(), Value::from(1000));
    facade.enqueue(&p).expect("постановка с бюджетом");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-detail-budget").is_empty(),
            "бюджет виден в карточке задачи"
        );
    });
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

/// Harness-панель (MVP, H5–H6): «Собрать» без выбранных скиллов даёт три шаблонных
/// файла, «Записать» пишет их в каталог фикстуры (внутри `AiRoot`).
#[gpui_kit::test]
fn harness_panel_builds_and_applies(cx: &mut TestAppContext) {
    // Панель стоит ПОСЛЕ create-status (решение интегратора — submit видна
    // без скролла в стандартном окне); здесь окно выше, чтобы клики по
    // «Собрать»/«Записать» дотянулись без скролла рабочей области.
    let handle = open_shell_sized(cx, "harness-panel", 1280., 2200.);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("harness-build").is_empty(),
            "панель harness видна на «Создать»"
        );
        assert!(
            !window.find_all("harness-rewrite").is_empty()
                && !window.find_all("harness-mode").is_empty(),
            "кнопки режима и переписывания брифа есть"
        );
        window.click("harness-build", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("harness-status").label(),
            Some("Собрано файлов: 3"),
            "манифест без скиллов — три шаблонных файла"
        );
        window.click("harness-apply", cx);
        window.render_frame(cx);
        assert!(
            window
                .find("harness-status")
                .label()
                .unwrap_or_default()
                .starts_with("Записано файлов: 3"),
            "apply пишет три файла: {:?}",
            window.find("harness-status").label()
        );
    });
}

/// Цена модели переписчика в панели harness (BACKLOG «Цена модели + учёт денег
/// в UI», срез 1): реестр пуст — модель прежний `LlmModel` и «цена неизвестна»
/// (не выдумка); реестр с ролью `rewrite` и ценами — цена за 1M токенов
/// (цена за 1k × 1000, целые микроединицы).
#[gpui_kit::test]
fn harness_panel_shows_model_price_or_unknown(cx: &mut TestAppContext) {
    // Пустой реестр (дефолтная фикстура): честное «цена неизвестна».
    let handle = open_shell_sized(cx, "price-empty", 1280., 2200.);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        let element = window.find("harness-model-price");
        let label = element.label().unwrap_or_default().to_string();
        assert!(
            label.contains("цена неизвестна"),
            "нет цены в реестре — честное «неизвестна»: {label}"
        );
        assert!(
            label.contains("gemma4:12b"),
            "модель без записи реестра — прежний LlmModel: {label}"
        );
    });

    // Реестр с ролью `rewrite`: модель и цена из реестра.
    let extra = serde_json::json!({ "Models": [
        { "Id": "fast", "Provider": "ollama", "Roles": ["rewrite"],
          "PriceInMicroPer1k": 1_500_000, "PriceOutMicroPer1k": 3_000_000 }
    ]});
    let root = fixture_root_ext("price-known", extra);
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        let element = window.find("harness-model-price");
        let label = element.label().unwrap_or_default().to_string();
        assert!(label.contains("fast"), "модель из реестра: {label}");
        assert!(
            label.contains("1500 ₽/1M вход"),
            "цена за 1M (1.5 ₽/1k × 1000): {label}"
        );
        assert!(label.contains("3000 ₽/1M выход"), "цена выхода: {label}");
    });
}

/// Цена LLM-модели в карточке задачи (срез 1): та же строка, что в панели
/// harness — реестр `Models` настроек, «цена неизвестна» без цен.
#[gpui_kit::test]
fn queue_detail_shows_model_price(cx: &mut TestAppContext) {
    let extra = serde_json::json!({ "Models": [
        { "Id": "fast", "Provider": "ollama", "Roles": ["rewrite"],
          "PriceInMicroPer1k": 1_500_000, "PriceOutMicroPer1k": 3_000_000 }
    ]});
    let root = fixture_root_ext("queue-price", extra);
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    enqueue_job(&facade, "Цена модели");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        let element = window.find("queue-detail-model-price");
        let label = element.label().unwrap_or_default().to_string();
        assert!(
            label.contains("1500 ₽/1M вход"),
            "карточка задачи показывает цену из реестра: {label}"
        );
    });
}

/// Учёт денег (BACKLOG «Цена модели + учёт денег в UI», срез 2): статус-бар и
/// карточка задачи показывают факт расхода из телеметрии прогонов; прогонов нет —
/// «нет данных» (не выдумка). Деньги — по цене роли `rewrite` из реестра.
#[gpui_kit::test]
fn status_bar_and_card_show_spend_or_no_data(cx: &mut TestAppContext) {
    // Прогонов нет: честное «нет данных» в статус-баре.
    let handle = open_shell(cx, "spend-empty");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let element = window.find("status-spend");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(label, "расход: нет данных");
    });

    // Реестр с ценой (1 ₽/1k вход, 2 ₽/1k выход) + прогон с usage.
    let extra = serde_json::json!({ "Models": [
        { "Id": "fast", "Provider": "ollama", "Roles": ["rewrite"],
          "PriceInMicroPer1k": 1_000_000, "PriceOutMicroPer1k": 2_000_000 }
    ]});
    let root = fixture_root_ext("spend-known", extra);
    let runs = root.join("data").join("runs");
    std::fs::create_dir_all(&runs).expect("runs");
    std::fs::write(
        runs.join("20261201-000000_a.json"),
        serde_json::json!({
            "time": "2026-12-01T10:00:00", "recipe": "photo", "topic": "Коты",
            "tokensIn": 100, "tokensOut": 200, "ok": true
        })
        .to_string(),
    )
    .expect("run");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    enqueue_job(&facade, "Коты");
    enqueue_job(&facade, "Собаки");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Статус-бар: токены и деньги (100×1/1000 + 200×2/1000 = 0.5 ₽).
        let element = window.find("status-spend");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(label, "расход: 300 ток · 0.5 ₽");
        // Карточка задачи с прогоном: факт против резерва.
        window.click("tab-queue", cx);
        window.render_frame(cx);
        window.click("queue-row-0", cx);
        window.render_frame(cx);
        let element = window.find("queue-detail-spend");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(
            label, "факт: 300 ток · 0.5 ₽",
            "прогон найден по теме и рецепту"
        );
        // Карточка задачи без прогонов: «нет данных», не ноль.
        window.click("queue-row-1", cx);
        window.render_frame(cx);
        let element = window.find("queue-detail-spend");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(label, "факт: нет данных (прогонов нет)");
    });
}

/// Вкладка «Расходы» (BACKLOG «Цена модели + учёт денег в UI», срез 3):
/// пустая честная сводка без прогонов; с прогонами — панели по задачам и
/// месяцам из тех же данных (телеметрия + цены реестра), без нового хранилища.
#[gpui_kit::test]
fn spend_tab_shows_empty_state_and_aggregates(cx: &mut TestAppContext) {
    // Прогонов нет: честная пустота.
    let handle = open_shell(cx, "spend-tab-empty");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-spend", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("spend-empty").is_empty(),
            "пустота видна без прогонов"
        );
        let element = window.find("spend-summary");
        let label = element.label().unwrap_or_default().to_string();
        assert!(label.contains("прогонов пока нет"), "{label}");
    });

    // С прогонами и ценой в реестре: сводка и панели по задачам/месяцам.
    let extra = serde_json::json!({ "Models": [
        { "Id": "fast", "Provider": "ollama", "Roles": ["rewrite"],
          "PriceInMicroPer1k": 1_000_000, "PriceOutMicroPer1k": 2_000_000 }
    ]});
    let root = fixture_root_ext("spend-tab-data", extra);
    let runs = root.join("data").join("runs");
    std::fs::create_dir_all(&runs).expect("runs");
    std::fs::write(
        runs.join("20261201-000000_a.json"),
        serde_json::json!({
            "time": "2026-12-01T10:00:00", "recipe": "photo", "topic": "Коты",
            "tokensIn": 100, "tokensOut": 200, "ok": true
        })
        .to_string(),
    )
    .expect("run");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-spend", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("spend-empty").is_empty(),
            "пустоты нет при наличии прогонов"
        );
        // Сводка: 1 прогон, 300 токенов, 0.5 ₽ (100×1/1000 + 200×2/1000).
        let element = window.find("spend-summary");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(label, "1 прогон · 300 ток · 0.5 ₽");
        // Панель по задачам: тема из телеметрии прогонов.
        let element = window.find("spend-by-topic-Коты");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(label, "Коты: 300 ток · 0.5 ₽");
        // Панель по месяцам: месяц прогона.
        let element = window.find("spend-by-month-2026-12");
        let label = element.label().unwrap_or_default().to_string();
        assert_eq!(label, "2026-12: 300 ток · 0.5 ₽");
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
    std::fs::create_dir_all(root.join("data")).expect("временный каталог");
    let settings = root.join("settings.json");
    let json = serde_json::json!({ "AiRoot": root.to_string_lossy() });
    std::fs::write(
        &settings,
        serde_json::to_string_pretty(&json).expect("json"),
    )
    .expect("settings");
    std::fs::write(root.join("data").join("recipes.json"), RECIPES).expect("recipes.json");
    let facade = studio_api::read::open_app(&settings);
    // Ожидаемый projectId — активный проект реестра фасада (форма шлёт id, не имя:
    // BuildJob читает projectId, build_job.rs:345).
    let expected_project_id = facade.projects().active;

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
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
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
    // Payload пинит projectId (id активного проекта), а не project (имя — его BuildJob не читает).
    assert_eq!(
        items[0]["payload"]["projectId"],
        Value::String(expected_project_id),
        "projectId в payload очереди"
    );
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

/// Видимый фокус (P0 UI-аудита, пункт 1): Tab двигает фокус по остановкам,
/// оболочка отслеживает ключ контрола в фокусе — ринг рисуется хелперами
/// из того же флага (`focused_control_key`). Сущность Shell захватывается
/// при создании окна (корень окна — обёртка `gpui_base::root::Root`).
#[gpui_kit::test]
fn tab_focus_tracked_for_visible_ring(cx: &mut TestAppContext) {
    let facade = fixture_facade("focus-ring");
    cx.update(gpui_kit::init);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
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
            |window, cx| {
                let shell = cx.new(|cx| Shell::new(facade, window, cx));
                shell_entity = Some(shell.clone());
                shell
            },
        )
        .expect("окно оболочки")
        .0
    });
    let shell = shell_entity.expect("Shell создан при открытии окна");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let focused_key =
            |cx: &gpui_kit::App| cx.read_entity(&shell, |shell, _| shell.focused_control_key());
        // Старт: фокус не на известной остановке.
        assert_eq!(focused_key(cx), None, "старт — фокуса нет");
        // Tab-порядок = порядок в дереве: первая остановка — кнопка проекта
        // в шапке; ключ отслежен и совпадает с фокусом AccessKit.
        window.press("tab", cx);
        window.render_frame(cx);
        let first = focused_key(cx);
        assert_eq!(
            first.as_deref(),
            Some("project-open"),
            "первый Tab — кнопка проекта в шапке"
        );
        assert_eq!(
            window.find("project-open").focused(),
            Some(true),
            "фокус действительно на кнопке проекта"
        );
        // Ещё Tab — следующая остановка шапки («Команды»).
        window.press("tab", cx);
        window.render_frame(cx);
        let second = focused_key(cx);
        assert_eq!(
            second.as_deref(),
            Some("command-open"),
            "второй Tab — кнопка «Команды»"
        );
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

#[gpui_kit::test]
fn ad_screen_uses_real_queue_and_waits_for_owner(cx: &mut TestAppContext) {
    for width in [375_u16, 768, 1280] {
        let root = fixture_root("remotion-ui");
        std::fs::write(root.join("data/recipes.json"),r#"[{"key":"ad","title":"Ролик","engine":"film","kind":"Videos","options":["aspect","takes"],"batch":true}]"#).expect("recipe");
        let facade = studio_api::read::open_app(&root.join("settings.json"));
        cx.update(gpui_kit::init);
        let handle = cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                        gpui_kit::Point::default(),
                        size(px(f32::from(width)), px(1000.)),
                    ))),
                    ..Default::default()
                },
                cx,
                |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
            )
            .expect("window")
            .0
        });
        cx.update_window(handle, |_, window, cx| {
            for theme in ["dark", "light"] {
                window.render_frame(cx);
                for id in [
                    "create-topic",
                    "create-brief",
                    "film-guide",
                    "film-voice",
                    "film-song",
                    "create-submit",
                    "create-status",
                ] {
                    let bounds = window.find(id).bounds();
                    println!("{width} {theme} {id} {bounds:?}");
                    assert!(bounds.size.width > px(0.));
                }
                window.click("theme-toggle", cx);
            }
            window.click("create-topic", cx);
            window.input("Мастерская", cx);
            window.click("create-brief", cx);
            window.input("https://example.org", cx);
            window.click("film-song", cx);
            window.click("film-voice", cx);
            window.render_frame(cx);
            // На 375 форма выше окна: рабочая область скроллится (overflow_y_scroll),
            // и без прокрутки центр кнопки попадает в нижнюю навигацию.
            if width == 375 {
                window.scroll(
                    "work",
                    gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-600.))),
                    cx,
                );
                window.render_frame(cx);
            }
            window.click("create-submit", cx);
            window.render_frame(cx);
        })
        .expect("interaction");
        let items = queue_items(&root);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["status"], "waiting");
        assert_eq!(items[0]["payload"]["recipe"], "ad");
        assert_eq!(items[0]["payload"]["text"], "https://example.org");
        assert_eq!(items[0]["payload"]["extra"], "+voice\n+song");
        assert_eq!(items[0]["payload"]["enqueue"], true);
    }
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
        // Tab: тема → «Сгенерировать промпт» (кнопка в строке подписи брифа) →
        // бриф (порядок сетки v6: подпись с кнопкой выше поля).
        window.press("tab", cx);
        window.press("tab", cx);
        assert_eq!(
            window.find("create-brief").focused(),
            Some(true),
            "Tab переводит фокус с темы через кнопку на бриф"
        );
        // Обратно Shift+Tab — в полном Tab-проходе create_screen_tab_pass_* ниже.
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

/// На временной очереди меняем только статусы фикстуры. Движков и старта нет.
#[gpui_kit::test]
fn queue_conveyor_tracks_live_total_and_disappears_on_finish(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-conveyor");
    enqueue_job(&facade, "Рассвет");
    let id = facade.queue_snapshot().rows[0].id.clone();
    let queue = facade.queue_arc();
    let live = facade.live_progress_arc();
    let handle = open_shell_with(cx, facade);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(window.find_all("queue-conveyor").is_empty());
        queue.mark_running(&id).expect("fixture running");
        window.render_frame(cx);
        assert!(
            window
                .find("queue-conveyor")
                .label()
                .is_some_and(|s| s.contains("Выполняется"))
        );
        {
            let mut progress = live.lock().expect("fixture progress");
            progress.item_id = Some(id.clone());
            progress.stage_index = 3;
            "Рендер кадра".clone_into(&mut progress.stage_text);
            progress.percent = 80.0;
        }
        window.render_frame(cx);
        // Процент шага 80, всей задачи 10 + 0.9 × 80 = 82.
        assert_eq!(
            window.find("queue-conveyor").label(),
            Some("#1 · Рассвет · Рендер кадра · 82%")
        );
        queue.mark_done(&id).expect("fixture complete");
        window.render_frame(cx);
        assert!(window.find_all("queue-conveyor").is_empty());
    })
    .expect("window");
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

/// Фильтр очереди по группе (v6): чип группы оставляет только свои строки;
/// «Все» возвращает полный список. Группы фикстуры = темы задач (дефолт C#).
#[gpui_kit::test]
fn queue_group_filter_shows_only_group_rows(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-groups");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    enqueue_job(&facade, "Гамма");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-group-1").is_empty(),
            "чип второй группы есть"
        );
        window.click("queue-group-1", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("queue-row-1").len() == 1,
            "строка группы Бета видна"
        );
        assert!(
            window.find_all("queue-row-0").is_empty(),
            "строки чужих групп скрыты"
        );
        assert!(
            window.find_all("queue-row-2").is_empty(),
            "строки чужих групп скрыты"
        );
        let detail = window.find("queue-detail-topic");
        assert_eq!(detail.label(), Some("Бета"), "детали выбранной группы");
        window.click("queue-group-all", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find_all("queue-row-2").len(),
            1,
            "«Все» вернул строки"
        );
    });
}

/// Роуминг по очереди (UIX §6): ↓/End/Home двигают выбор, деталь следует.
#[gpui_kit::test]
fn queue_roaming_moves_selection(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-roam");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    enqueue_job(&facade, "Гамма");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        let detail = window.find("queue-detail-topic");
        assert_eq!(detail.label(), Some("Альфа"), "старт — первая строка");
        window.press("down", cx);
        window.render_frame(cx);
        let detail = window.find("queue-detail-topic");
        assert_eq!(detail.label(), Some("Бета"), "↓ — следующая");
        window.press("end", cx);
        window.render_frame(cx);
        let detail = window.find("queue-detail-topic");
        assert_eq!(detail.label(), Some("Гамма"), "End — последняя");
        window.press("down", cx);
        window.render_frame(cx);
        let detail = window.find("queue-detail-topic");
        assert_eq!(
            detail.label(),
            Some("Гамма"),
            "у края — остаться (кламп, не цикл)"
        );
        window.press("home", cx);
        window.render_frame(cx);
        let detail = window.find("queue-detail-topic");
        assert_eq!(detail.label(), Some("Альфа"), "Home — первая");
        window.press("up", cx);
        window.render_frame(cx);
        let detail = window.find("queue-detail-topic");
        assert_eq!(detail.label(), Some("Альфа"), "↑ у края — остаться");
    });
}

/// Двойной клик по строке очереди (UIX §4.2, разрыв №1 аудита 15.12):
/// готовая задача открывает просмотрщик результата (существующий
/// `Overlay::Viewer`), а не лист инспектора; не готовая — явный отказ
/// в статусе очереди, лист не открывается. Поведение проверено на обоих
/// окнах: и на широком (инспектор в каркасе виден), и на узком (лист
/// появлялся бы только по `inspector_open`).
#[gpui_kit::test]
fn queue_double_click_done_task_opens_viewer(cx: &mut TestAppContext) {
    // Фикстура с предсказуемым корнем: в queue.json — готовая задача с файлом.
    let root = fixture_root("queue-dblclick");
    let queue_file = {
        let s = Settings::load(&root.join("settings.json"));
        s.queue_file()
    };
    std::fs::create_dir_all(queue_file.parent().expect("путь к queue.json")).expect("data\\queue");
    let done_item = serde_json::json!({
        "id": "dead1111",
        "group": "Коты",
        "status": "done",
        "mode": "local",
        "added": "2026-12-15T10:00:00Z",
        "finished": "2026-12-15T10:05:00Z",
        "files": [format!(r"{}\кот.png", root.display())],
        "payload": { "recipe": "photo", "topic": "Коты", "text": "Кот на подоконнике" }
    });
    std::fs::write(
        &queue_file,
        serde_json::to_string_pretty(&serde_json::json!({ "items": [done_item] }))
            .expect("queue.json"),
    )
    .expect("запись queue.json фикстуры");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    // Вторая задача — НЕ готовая (ждёт): отказ dblclick проверяется на ней.
    enqueue_job(&facade, "Бета");
    cx.update(gpui_kit::init);
    let handle = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(375.), px(700.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .expect("узкое окно")
        .0
    });
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("viewer-overlay").is_empty(),
            "до dblclick просмотрщика нет"
        );
        // Готовая задача: dblclick — просмотрщик результата, НЕ лист инспектора.
        window.double_click("queue-row-0", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("viewer-overlay").is_empty(),
            "dblclick по готовой задаче открыл просмотрщик (UIX §4.2)"
        );
        assert!(
            window.find_all("inspector-sheet").is_empty(),
            "лист инспектора не открылся"
        );
        // Просмотрщик показывает файл готовой задачи.
        let viewer = window.find("viewer-panel");
        assert!(
            viewer
                .label()
                .is_some_and(|label| label.contains("Просмотр результата")),
            "просмотрщик результата: {:?}",
            viewer.label()
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("viewer-overlay").is_empty(),
            "Esc закрыл просмотрщик"
        );
        // Не готовая задача: dblclick — выбор строки + явный отказ в статусе,
        // лист инспектора не открывается (старое поведение закрыто).
        window.double_click("queue-row-1", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("inspector-sheet").is_empty(),
            "dblclick по НЕ готовой задаче не открывает лист инспектора"
        );
        let detail = window.find("queue-detail-topic");
        assert_eq!(
            detail.label(),
            Some("Бета"),
            "dblclick выбрал вторую строку"
        );
        let status = window.find("queue-status");
        assert!(
            status
                .label()
                .is_some_and(|label| label.contains("ещё не готова")),
            "явный отказ в статусе очереди: {:?}",
            status.label()
        );
    });
}

/// Esc-стек оверлеев (P0 UI-аудита, пункт 2): Esc закрывает ВЕРХНИЙ слой —
/// палитра поверх листа инспектора закрывается первым Esc, лист — вторым.
/// Лист объявлен диалогом (role=dialog).
#[gpui_kit::test]
fn esc_closes_top_overlay_first(cx: &mut TestAppContext) {
    let facade = fixture_facade("esc-stack");
    enqueue_job(&facade, "Альфа");
    cx.update(gpui_kit::init);
    let handle = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(375.), px(700.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .expect("узкое окно")
        .0
    });
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        // Лист инспектора открывается кнопкой «Что будет использовано»
        // (узкое окно); dblclick по строке с тех пор ведёт в просмотрщик
        // результата (разрыв №1 аудита 15.12), а не в лист.
        window.click("inspector-open", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("inspector-sheet").is_empty(),
            "лист открыт"
        );
        // Лист объявлен диалогом.
        let dialogs = window.find_all_by_role(gpui_kit::Role::Dialog);
        assert!(
            dialogs.iter().any(|d| d.label() == Some("Инспектор")),
            "лист с role=dialog: {:?}",
            dialogs.iter().map(|d| d.label()).collect::<Vec<_>>()
        );
        // Палитра поверх листа.
        window.press("ctrl-k", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("command-panel").is_empty(),
            "палитра открыта поверх листа"
        );
        // Первый Esc — палитра (верх стека), лист остаётся.
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("command-panel").is_empty(),
            "Esc закрыл палитру"
        );
        assert!(
            !window.find_all("inspector-sheet").is_empty(),
            "лист остался после первого Esc"
        );
        // Второй Esc — лист.
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("inspector-sheet").is_empty(),
            "второй Esc закрыл лист"
        );
    });
}

/// Owner-кнопки очереди: ▶/⏸ всё, сдвиг и убрать карточку (Queue.cs
/// Start/Pause/Move/Remove) — действия владельца в своём окне.
#[gpui_kit::test]
fn queue_owner_buttons_move_and_remove(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-owner");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        for id in ["queue-start-all", "queue-pause-all", "queue-clear"] {
            assert!(!window.find_all(id).is_empty(), "кнопка шапки {id}");
        }
        // Первая выбрана по умолчанию: «Вниз» меняет порядок строк.
        window.click("detail-move-down", cx);
        window.render_frame(cx);
        let snap = window.find("queue-row-0");
        assert!(
            snap.label().unwrap_or_default().contains("Бета"),
            "после сдвига вниз первая — Бета: {}",
            snap.label().unwrap_or_default()
        );
        // Убрать карточку Беты (выбрана после сдвига? выбор по id Альфы —
        // деталь Альфы: убрать её, останется одна Бета).
        // Удаление - в два шага: первый клик спрашивает, второй убирает.
        window.click("detail-remove", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-row-1").is_empty(),
            "первый клик только подтверждает намерение"
        );
        window.click("detail-remove", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("queue-row-1").is_empty(),
            "второй клик убирает строку"
        );
        // Очистка завершённых - тоже в два шага.
        window.click("queue-clear", cx);
        window.render_frame(cx);
        window.click("queue-clear", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-row-0").is_empty(),
            "waiting не зачищена clear-ом"
        );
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
        assert!(
            !window.find_all("results-empty-create").is_empty(),
            "пустое состояние «Результаты» — кнопка перехода «Создать» (UIX §4.4)"
        );
        window.click("results-empty-create", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "кнопка пустого состояния ведёт на «Создать»"
        );
    });
}

/// Превью результатов (6.4c): картинка в песочнице — элемент превью;
/// видео — плейсхолдер «без превью» с тем же якорем.
#[gpui_kit::test]
fn results_preview_for_image_and_placeholder_for_video(cx: &mut TestAppContext) {
    // 1×1 прозрачный PNG (валидный декодируемый минимум).
    const PNG_1X1: [u8; 67] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let root = fixture_root("results-preview");
    let settings = Settings::load(&root.join("settings.json"));
    let out_dir = settings.output_root();
    std::fs::create_dir_all(&out_dir).expect("output root");
    let png = out_dir.join("shot.png");
    std::fs::write(&png, PNG_1X1).expect("png результата");
    let mp4 = out_dir.join("clip.mp4");
    std::fs::write(&mp4, b"x").expect("mp4 результата");
    let queue_file = settings.queue_file();
    if let Some(parent) = queue_file.parent() {
        std::fs::create_dir_all(parent).expect("каталог очереди");
    }
    let doc = serde_json::json!({
        "running": false,
        "items": [{
            "id": "aaaa0001", "group": "Тест", "status": "done", "mode": "local",
            "added": "2026-12-06T10:00:00",
            "files": [png.to_string_lossy(), mp4.to_string_lossy()],
            "payload": { "recipe": "photo", "topic": "Котик", "text": "нормальный текст задачи" }
        }]
    });
    std::fs::write(&queue_file, doc.to_string()).expect("queue.json фикстуры");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-results", cx);
        window.render_frame(cx);
        let img_snap = window.find("result-preview-0");
        let img_label = img_snap.label().unwrap_or_default();
        assert!(
            img_label.starts_with("Превью:"),
            "картинка — превью: {img_label}"
        );
        let video_snap = window.find("result-preview-1");
        let video_label = video_snap.label().unwrap_or_default();
        assert!(
            video_label.starts_with("Без превью:"),
            "видео — плейсхолдер: {video_label}"
        );
    });
}

/// Вердикт пары и решение через окно (Reviews SetPair/Decide): клик по карточке
/// открывает деталь, кнопки пишут в файл на диске.
#[gpui_kit::test]
fn compare_verdict_pair_and_decide_via_ui(cx: &mut TestAppContext) {
    let root = fixture_root("compare-verdict");
    let reviews = root.join("data").join("reviews");
    std::fs::create_dir_all(&reviews).expect("каталог reviews");
    let card_path = reviews.join("voice1.json");
    std::fs::write(
        &card_path,
        r#"{"title":"Голос","question":"Кто лучше?","from":"тест","pairs":[{"a":{"label":"A","path":"a.wav"},"b":{"label":"B","path":"b.wav"}}]}"#,
    )
    .expect("карточка");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-compare", cx);
        window.render_frame(cx);
        window.click("review-0", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("cmp-pair-0-b").is_empty(),
            "кнопка вердикта B"
        );
        window.click("cmp-pair-0-b", cx);
        window.render_frame(cx);
        window.click("cmp-decide-approve_b", cx);
        window.render_frame(cx);
        let status = window.find("cmp-status");
        assert!(
            status
                .label()
                .unwrap_or_default()
                .starts_with("Решение записано"),
            "статус решения: {}",
            status.label().unwrap_or_default()
        );
    });
    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&card_path).expect("файл карточки"))
            .expect("json");
    assert_eq!(saved["pairs"][0]["verdict"], serde_json::json!("b"));
    assert_eq!(saved["tally"]["b"], serde_json::json!(1));
    assert_eq!(saved["decision"], serde_json::json!("approve-b"));
    assert_eq!(saved["status"], serde_json::json!("done"));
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
        assert!(
            !window.find_all("compare-empty-queue").is_empty(),
            "пустое состояние «Сравнить» — кнопка перехода «Очередь» (UIX §5)"
        );
        window.click("compare-empty-queue", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Тёмная"),
            "кнопка пустого состояния ведёт в очередь"
        );
    });
}

/// Карточки сравнений: без решения владельца — «ждёт» (правило 6 — вкус решает человек,
/// не автоматический «лучший»); с решением — «решение принято».
#[gpui_kit::test]
fn compare_tab_pending_and_decided(cx: &mut TestAppContext) {
    let root = fixture_root("compare-cards");
    let reviews = root.join("data").join("reviews");
    std::fs::create_dir_all(&reviews).expect("каталог reviews");
    std::fs::write(
        reviews.join("20261209-000000-voice.json"),
        r#"{ "title": "Голос для проекта", "question": "Какой диктор лучше?",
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
    let reviews = root.join("data").join("reviews");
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

/// Превью пары A/B (image): миниатюра стороны в детали «Сравнить» — тот же путь
/// песочницы, что превью результатов (`preview_path`); аудио-сторона — без картинки.
#[gpui_kit::test]
fn compare_image_pair_preview_exists(cx: &mut TestAppContext) {
    // 1×1 прозрачный PNG (валидный декодируемый минимум) — как в results-preview тесте.
    const PNG_1X1: [u8; 67] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let root = fixture_root("compare-pair-preview");
    let settings = Settings::load(&root.join("settings.json"));
    let out_dir = settings.output_root();
    std::fs::create_dir_all(&out_dir).expect("output root");
    let png = out_dir.join("side-a.png");
    std::fs::write(&png, PNG_1X1).expect("png стороны A");
    let reviews = root.join("data").join("reviews");
    std::fs::create_dir_all(&reviews).expect("каталог reviews");
    std::fs::write(
        reviews.join("pair-img.json"),
        serde_json::json!({
            "title": "Картинки", "question": "Что лучше?", "from": "тест",
            "pairs": [{
                "a": { "label": "A-shot", "path": png.to_string_lossy() },
                "b": { "label": "B-sound", "path": "b.wav" }
            }]
        })
        .to_string(),
    )
    .expect("карточка пары");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-compare", cx);
        window.render_frame(cx);
        window.click("review-0", cx);
        window.render_frame(cx);
        let preview_a = window.find("cmp-pair-preview-0-a");
        let label_a = preview_a.label().unwrap_or_default();
        assert!(
            label_a.starts_with("Превью:"),
            "image-сторона A — превью-элемент: {label_a}"
        );
        let snap_b = window.find("cmp-pair-preview-0-b");
        let label_b = snap_b.label().unwrap_or_default();
        assert!(
            !label_b.starts_with("Превью:"),
            "аудио-сторона B — не превью: {label_b}"
        );
    });
}

/// Error-карточка очереди: кнопка «Снова» присутствует только у ошибки; клик
/// переставляет ту же задачу (`RetryItem`) — новая строка в очереди, статус QUEUED.
#[gpui_kit::test]
fn queue_error_card_retry_reenqueues(cx: &mut TestAppContext) {
    let root = fixture_root("queue-retry");
    let settings = Settings::load(&root.join("settings.json"));
    let queue_file = settings.queue_file();
    if let Some(parent) = queue_file.parent() {
        std::fs::create_dir_all(parent).expect("каталог очереди");
    }
    let doc = serde_json::json!({
        "running": false,
        "items": [{
            "id": "aaaa0009", "group": "Тест", "status": "error", "mode": "local",
            "added": "2026-12-06T10:00:00", "error": "движок недоступен",
            "payload": { "recipe": "photo", "topic": "Котик", "text": "нормальный текст задачи" }
        }]
    });
    std::fs::write(&queue_file, doc.to_string()).expect("queue.json фикстуры");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("detail-retry").is_empty(),
            "кнопка «Снова» на error-карточке"
        );
        assert!(
            !window.find_all("queue-retry-0").is_empty(),
            "чип «Снова» в строке error-карточки"
        );
        window.click("detail-retry", cx);
        window.render_frame(cx);
        let status_snap = window.find("queue-status");
        let status = status_snap.label().unwrap_or_default();
        assert!(
            status.starts_with("QUEUED "),
            "retry переставил задачу: {status}"
        );
        assert!(
            !window.find_all("queue-row-1").is_empty(),
            "новая строка задачи после retry"
        );
    });
}

/// Карточка результата с существующим файлом: кнопки reveal/open есть
/// (клики в headless НЕ жмём — explorer.exe в тестах не спавним).
#[gpui_kit::test]
fn results_card_has_reveal_and_open_buttons(cx: &mut TestAppContext) {
    let root = fixture_root("results-actions");
    let settings = Settings::load(&root.join("settings.json"));
    let out_dir = settings.output_root();
    std::fs::create_dir_all(&out_dir).expect("output root");
    let mp4 = out_dir.join("clip.mp4");
    std::fs::write(&mp4, b"x").expect("mp4 результата");
    let queue_file = settings.queue_file();
    if let Some(parent) = queue_file.parent() {
        std::fs::create_dir_all(parent).expect("каталог очереди");
    }
    let doc = serde_json::json!({
        "running": false,
        "items": [{
            "id": "aaaa0002", "group": "Тест", "status": "done", "mode": "local",
            "added": "2026-12-06T10:00:00",
            "files": [mp4.to_string_lossy()],
            "payload": { "recipe": "photo", "topic": "Котик", "text": "нормальный текст задачи" }
        }]
    });
    std::fs::write(&queue_file, doc.to_string()).expect("queue.json фикстуры");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-results", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("result-reveal-0").is_empty(),
            "кнопка «Открыть папку» на карточке результата"
        );
        assert!(
            !window.find_all("result-open-0").is_empty(),
            "кнопка «Открыть» на карточке результата"
        );
        assert!(
            window.find_all("result-trash-0").is_empty(),
            "кнопки «В корзину» нет и быть не должно"
        );
    });
}

/// Просмотрщик результата (P0 UI-аудита, пункт 5): клик по карточке открывает
/// диалог с действиями — скопировать путь (системный буфер), штамп избранного
/// (keep.json), Esc закрывает.
#[gpui_kit::test]
fn result_viewer_actions_and_esc_close(cx: &mut TestAppContext) {
    let root = fixture_root("viewer");
    let settings = Settings::load(&root.join("settings.json"));
    let out_dir = settings.output_root();
    std::fs::create_dir_all(&out_dir).expect("output root");
    let png = out_dir.join("shot.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\n").expect("png результата");
    let queue_file = settings.queue_file();
    if let Some(parent) = queue_file.parent() {
        std::fs::create_dir_all(parent).expect("каталог очереди");
    }
    let doc = serde_json::json!({
        "running": false,
        "items": [{
            "id": "aaaa0005", "group": "Тест", "status": "done", "mode": "local",
            "added": "2026-12-06T10:00:00",
            "files": [png.to_string_lossy()],
            "payload": { "recipe": "photo", "topic": "Котик", "text": "нормальный текст задачи" }
        }]
    });
    std::fs::write(&queue_file, doc.to_string()).expect("queue.json фикстуры");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-results", cx);
        window.render_frame(cx);
        // Клик по карточке — просмотрщик (role=dialog).
        window.click("result-0", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("viewer-panel").is_empty(),
            "клик по карточке открыл просмотрщик"
        );
        let dialogs = window.find_all_by_role(gpui_kit::Role::Dialog);
        assert!(
            dialogs
                .iter()
                .any(|d| d.label() == Some("Просмотр результата")),
            "просмотрщик с role=dialog: {:?}",
            dialogs.iter().map(|d| d.label()).collect::<Vec<_>>()
        );
        // Скопировать путь: системный буфер + статус экрана.
        window.click("viewer-copy", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("results-status").label(),
            Some("Путь скопирован в буфер"),
            "статус после копирования"
        );
        let clip = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(
            clip.as_deref(),
            Some(png.to_string_lossy().as_ref()),
            "путь файла в буфере обмена"
        );
        // Штамп избранного: keep.json записан, статус — дословно.
        window.click("viewer-keep", cx);
        window.render_frame(cx);
        assert!(
            root.join("data").join("keep.json").exists(),
            "штамп записан в keep.json"
        );
        assert_eq!(
            window.find("results-status").label(),
            Some("Файл в избранном"),
            "статус после штампа"
        );
        // Esc закрывает просмотрщик (стек оверлеев).
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("viewer-panel").is_empty(),
            "Esc закрыл просмотрщик"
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
    std::fs::create_dir_all(root.join("data")).expect("временный каталог");
    let settings = root.join("settings.json");
    // Битый JSON → Settings::load откладывает файл + дефолты + причина (дословно).
    std::fs::write(&settings, "{ не валидный json").expect("settings.json");
    let facade = studio_api::read::open_app(&settings);
    let expected = facade
        .settings_view()
        .load_warning
        .expect("битый файл — причина есть");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Восстановление дефолтов не является выбором папки. Причина
        // видна до привязки и сохраняется на исходной вкладке после неё.
        assert_eq!(
            window.find("storage-profile-warning").label(),
            Some(expected.as_str())
        );
        window.click("storage-path-input", cx);
        window.input(root.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        window.click("storage-skip", cx);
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
fn settings_tab_edits_only_two_fields_via_facade(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "settings-edit");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        // Контролы правки — только у двух полей 6.4b; путей/порта нет.
        assert!(!window.find_all("settings-apply-count").is_empty());
        assert!(!window.find_all("settings-apply-rewrite").is_empty());
        assert!(
            window.find_all("settings-save").is_empty(),
            "общей кнопки сохранения нет — запись по полям через фасад"
        );
        assert!(!window.find_all("settings-row-ai-root").is_empty());

        // Негатив первым: 0 вне диапазона ядра — отказ дословно, строка прежняя.
        let before = window
            .find("settings-row-default-count")
            .label()
            .unwrap_or_default()
            .to_owned();
        window.click("settings-input-default-count", cx);
        window.input("0", cx);
        window.click("settings-apply-count", cx);
        window.render_frame(cx);
        let status = window.find("settings-status");
        assert!(
            status
                .label()
                .unwrap_or_default()
                .contains("Вариантов по умолчанию"),
            "отказ валидации дословно: {}",
            status.label().unwrap_or_default()
        );
        let row = window.find("settings-row-default-count");
        assert_eq!(
            row.label().unwrap_or_default(),
            before,
            "значение не изменилось при отказе"
        );

        // Валидная правка: стереть «0», ввести 7 — применяется и перерисовывает строку.
        // Клик по «Применить» увёл фокус на кнопку (она теперь Tab-остановка) —
        // возвращаем в инпут кликом, как человек.
        window.click("settings-input-default-count", cx);
        window.press("backspace", cx);
        window.input("7", cx);
        window.click("settings-apply-count", cx);
        window.render_frame(cx);
        let status = window.find("settings-status");
        assert!(
            status.label().unwrap_or_default().starts_with("Сохранено"),
            "статус сохранения: {}",
            status.label().unwrap_or_default()
        );
        let row = window.find("settings-row-default-count");
        assert!(
            row.label().unwrap_or_default().contains(": 7"),
            "строка показала новое значение: {}",
            row.label().unwrap_or_default()
        );

        // Режим переписчика: неизвестный — отказ; raw после очистки — применяется.
        window.click("settings-input-rewrite-mode", cx);
        window.input("bogus", cx);
        window.click("settings-apply-rewrite", cx);
        window.render_frame(cx);
        let status = window.find("settings-status");
        assert!(
            status
                .label()
                .unwrap_or_default()
                .contains("Режим переписчика"),
            "отказ режима дословно: {}",
            status.label().unwrap_or_default()
        );
        window.click("settings-input-rewrite-mode", cx);
        for _ in 0..5 {
            window.press("backspace", cx);
        }
        window.input("raw", cx);
        window.click("settings-apply-rewrite", cx);
        window.render_frame(cx);
        let status = window.find("settings-status");
        assert!(
            status.label().unwrap_or_default().starts_with("Сохранено"),
            "raw применён: {}",
            status.label().unwrap_or_default()
        );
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

/// Живой health (инъекция снимка cli→facade): строки индикаторов и служб
/// рендерятся из снимка; без снимка — прежний честный `NoData` (`health_tab_shows_no_data`).
#[gpui_kit::test]
fn health_tab_renders_injected_snapshot(cx: &mut TestAppContext) {
    let facade = fixture_facade("health-live");
    facade.set_health_snapshot(studio_api::health::HealthSnapshot {
        gpu: Some(studio_api::health::GpuHealth {
            used_mb: 4096,
            total_mb: 16384,
            util_pct: 10,
            temp_c: 55,
            throttling: false,
        }),
        free_ram_gb: Some(2.0),
        disk_free_gb: Some(500.0),
        disk_name: "D:\\".to_owned(),
        comfy_alive: true,
        comfy_proc_visible: true,
        ollama_alive: false,
        llm_loaded_gb: 0.0,
        llm_loaded_names: Vec::new(),
        net_ok: Some(true),
        processes: Vec::new(),
        incidents: studio_api::health::IncidentsHealth::default(),
        audit_write_failures: 0,
    });
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-health", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("health-empty").is_empty(),
            "снапшот есть — NoData нет"
        );
        for row in [
            "health-row-vram",
            "health-row-ram",
            "health-row-comfy",
            "health-row-llm",
        ] {
            assert!(!window.find_all(row).is_empty(), "индикатор {row}");
        }
        let ram = window.find("health-row-ram");
        assert!(
            ram.label().unwrap_or_default().contains("Память"),
            "RAM-индикатор: {}",
            ram.label().unwrap_or_default()
        );
        assert!(
            !window.find_all("health-service-comfy").is_empty(),
            "карточка службы"
        );
        assert!(
            !window.find_all("health-service-tts").is_empty(),
            "карточка голоса"
        );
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

// ── Срез 6.5b: тема — стрелки + Home/End, значение через AccessKit;
// ── разрыв №3 аудита 15.12: роль switch + checked + Space/Enter ──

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

/// Тема через AccessKit (разрыв №3 аудита 15.12): роль switch (эталон
/// index.html:64 `role="switch"`), состояние — checked (aria-checked =
/// светлая тема, паритет app.js:1678), значение — `aria_label`.
#[gpui_kit::test]
fn theme_toggle_switch_state_via_accesskit(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-a11y");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let toggle = window.find("theme-toggle");
        assert_eq!(toggle.role(), Some(gpui_kit::Role::Switch), "роль switch");
        assert_eq!(
            toggle.checked(),
            Some(false),
            "тёмная тема — checked=false (aria-checked)"
        );
        assert_eq!(
            toggle.label(),
            Some("Тема: Тёмная"),
            "значение темы через AccessKit (aria_label)"
        );
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        let toggle = window.find("theme-toggle");
        assert_eq!(
            toggle.label(),
            Some("Тема: Светлая"),
            "значение обновляется при смене темы"
        );
        assert_eq!(
            toggle.checked(),
            Some(true),
            "светлая тема — checked=true (app.js:1678)"
        );
    });
}

/// Space/Enter у переключателя темы (UIX §6, разрыв №3 аудита 15.12):
/// активация без мыши — switch активируется Space/Enter.
#[gpui_kit::test]
fn theme_toggle_space_and_enter_activate(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "theme-space");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Клик фокусирует переключатель (тема → Светлая).
        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Создать · Светлая"));
        // Space — переключение (роль switch: активация с клавиатуры).
        window.press("space", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "Space переключает тему"
        );
        // Enter — тоже активация switch.
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Светлая"),
            "Enter переключает тему"
        );
    });
}

/// Строки очереди (разрыв №3 аудита 15.12): панель — listbox, строки —
/// option с aria-selected (эталон app.js:528,536); выбранная строка —
/// selected=true, выбор переезжает по клику.
#[gpui_kit::test]
fn queue_rows_are_listbox_options(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-a11y");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        let list = window.find("queue-list");
        assert_eq!(list.role(), Some(gpui_kit::Role::List), "панель — listbox");
        let first = window.find("queue-row-0");
        assert_eq!(
            first.role(),
            Some(gpui_kit::Role::ListBoxOption),
            "строка — option"
        );
        assert_eq!(
            first.selected(),
            Some(true),
            "выбранная строка (старт — первая) — aria-selected"
        );
        let second = window.find("queue-row-1");
        assert_eq!(
            second.selected(),
            Some(false),
            "невбранная строка — aria-selected=false"
        );
        // Клик выбирает вторую строку: состояние выбора переезжает.
        window.click("queue-row-1", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("queue-row-0").selected(),
            Some(false),
            "первая строка сняла выбор"
        );
        assert_eq!(
            window.find("queue-row-1").selected(),
            Some(true),
            "вторая строка выбрана"
        );
    });
}

/// Навигация (разрыв №3 аудита 15.12): активный раздел — aria-selected
/// (эталон app.js:854 `aria-current="true"`; gpui-pre 0.3.14 не даёт
/// aria-current — ближайшее доступное состояние).
#[gpui_kit::test]
fn nav_active_tab_marks_selected(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "nav-a11y");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-create").selected(),
            Some(true),
            "старт — «Создать» активен"
        );
        assert_eq!(
            window.find("tab-queue").selected(),
            Some(false),
            "остальные разделы не активны"
        );
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-create").selected(),
            Some(false),
            "«Создать» стал неактивен"
        );
        assert_eq!(
            window.find("tab-queue").selected(),
            Some(true),
            "«Очередь» активна"
        );
    });
}

/// Активные элементы (разрыв №3 аудита 15.12): «Изменить» — aria-expanded
/// (эталон app.js:385), кнопка инспектора — aria-pressed/toggled
/// (эталон index.html:56).
#[gpui_kit::test]
fn active_controls_carry_aria_states(cx: &mut TestAppContext) {
    // «Изменить» формы параметров — на широком окне (старт: форма раскрыта,
    // `show_params: true` — UIX §4.1 «Изменить» на месте).
    let handle = open_shell(cx, "aria-expanded");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let toggle = window.find("create-params-toggle");
        assert_eq!(toggle.expanded(), Some(true), "форма раскрыта на старте");
        window.click("create-params-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("create-params-toggle").expanded(),
            Some(false),
            "клик свернул форму — aria-expanded=false"
        );
    });
    // Кнопка «Что будет использовано» — на узком окне (лист вместо инспектора).
    let handle = open_shell_sized(cx, "aria-pressed", 375., 700.);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let btn = window.find("inspector-open");
        assert_eq!(btn.checked(), Some(false), "лист закрыт — не нажата");
        window.click("inspector-open", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("inspector-open").checked(),
            Some(true),
            "лист открыт — aria-pressed (toggled)"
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
        // Tab-порядок: theme-toggle — первая остановка (шапка до навигации).
        // С фокуса на последнем разделе Tab замыкает порядок на theme-toggle.
        window.click("tab-settings", cx);
        window.render_frame(cx);
        // Достижимость по Tab + относительный порядок шапки: inspector →
        // nav → theme внутри круга (визуальный порядок шапки v6: Команды,
        // инспектор, рейл, тема; точный порядок инпутов экрана не пиним).
        let mut seen: Vec<&str> = Vec::new();
        for _ in 0..16 {
            window.press("tab", cx);
            window.render_frame(cx);
            for candidate in ["nav-toggle", "inspector-toggle", "theme-toggle"] {
                if window.find(candidate).focused() == Some(true) {
                    seen.push(candidate);
                }
            }
            if seen.last() == Some(&"theme-toggle") {
                break;
            }
        }
        let pos = |id: &str| seen.iter().position(|seen_id| *seen_id == id);
        assert!(
            pos("inspector-toggle") < pos("nav-toggle") && pos("nav-toggle") < pos("theme-toggle"),
            "Tab-порядок шапки inspector→nav→theme в круге: {seen:?}"
        );
    });
}

/// Стартовый тост: инциденты watchdog из прошлых запусков видны сразу при открытии окна.
#[gpui_kit::test]
fn startup_toast_shows_past_incidents(cx: &mut TestAppContext) {
    let root = fixture_root("toast-incidents");
    std::fs::create_dir_all(root.join("logs")).expect("logs");
    std::fs::write(
        root.join("logs").join("incidents.jsonl"),
        "{\"ts\":1,\"kind\":\"watchdog\",\"channel\":\"mcp\",\"actor\":\"t\",\"action\":\"generate\",\"count\":21,\"limit\":20,\"windowSec\":60}\n",
    )
    .expect("incidents.jsonl");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !window.find_all("toast").is_empty(),
            "стартовый тост инцидентов виден"
        );
    });
}

// ── Каркас UIX: навигация слева, инспектор, статус-строка, 375 / 768 / 1280 ──

/// 1280 px: навигация слева, инспектор 320 и статус-строка внизу.
#[gpui_kit::test]
fn wide_shell_has_sidebar_inspector_and_status_bar(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "chrome-wide");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!window.find_all("sidebar").is_empty(), "навигация слева");
        assert!(
            window.find_all("bottom-nav").is_empty(),
            "нижней полосы нет"
        );
        assert!(!window.find_all("inspector").is_empty(), "инспектор 320");
        assert!(
            !window.find_all("status-bar").is_empty(),
            "статус-строка внизу"
        );
        assert_eq!(
            window.find_all("tab-create").len(),
            1,
            "раздел в навигации один раз"
        );
    });
}

/// 768 px: рейл без инспектора; инспектор открывается кнопкой листом.
#[gpui_kit::test]
fn compact_shell_shows_rail_without_inspector(cx: &mut TestAppContext) {
    let handle = open_shell_sized(cx, "chrome-compact", 768., 800.);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!window.find_all("sidebar").is_empty(), "рейл 56");
        assert!(window.find_all("inspector").is_empty(), "инспектор скрыт");
        assert!(window.find_all("bottom-nav").is_empty());
        window.click("inspector-open", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("inspector-sheet").is_empty(),
            "инспектор открывается листом"
        );
    });
}

/// 375 px: одна колонка и нижняя полоса навигации; статус-строка остаётся.
#[gpui_kit::test]
fn narrow_shell_uses_bottom_nav(cx: &mut TestAppContext) {
    let handle = open_shell_sized(cx, "chrome-narrow", 375., 700.);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.find_all("sidebar").is_empty(),
            "боковой навигации нет"
        );
        assert!(!window.find_all("bottom-nav").is_empty(), "нижняя полоса");
        assert!(
            !window.find_all("status-bar").is_empty(),
            "статус-строка остаётся"
        );
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert_eq!(window.find("status").label(), Some("Очередь · Тёмная"));
    });
}

/// Палитра команд: кнопка открывает, фильтр ищет, клик ведёт в раздел.
#[gpui_kit::test]
fn command_palette_filters_and_navigates(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "command");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("command-open", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("command-panel").is_empty(),
            "палитра открылась"
        );
        window.click("command-input", cx);
        window.input("очеред", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("command-create").is_empty(),
            "фильтр убрал лишние команды"
        );
        window.click("command-queue", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("command-panel").is_empty(),
            "после команды палитра закрылась"
        );
        assert_eq!(window.find("status").label(), Some("Очередь · Тёмная"));
    });
}

/// «Хочу»: добавить, отметить, удалить — настоящий CRUD через фасад (файл на диске).
#[gpui_kit::test]
fn wishlist_add_toggle_remove(cx: &mut TestAppContext) {
    let facade = fixture_facade("wish-crud");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-wishlist", cx);
        window.render_frame(cx);
        assert!(!window.find_all("wish-empty").is_empty(), "список пуст");
        window.click("wish-input", cx);
        window.input("котик-слизень", cx);
        window.click("wish-add", cx);
        window.render_frame(cx);
        assert!(!window.find_all("wish-item-0").is_empty(), "идея добавлена");
        window.click("wish-toggle-0", cx);
        window.render_frame(cx);
        let snap = window.find("wish-item-0");
        let label = snap.label().unwrap_or_default();
        assert!(label.starts_with("сделано"), "отметка сделана: {label}");
        // Удаление идеи - в два шага (P0 UI-аудита): первый клик только спрашивает.
        window.click("wish-remove-0", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("wish-item-0").is_empty(),
            "первый клик не удаляет"
        );
        window.click("wish-remove-0", cx);
        window.render_frame(cx);
        assert!(!window.find_all("wish-empty").is_empty(), "идея удалена");
    });
}

// ── Дизайн v6 (docs/reviews/design-v6): каркас и палитра ──

/// Кнопка рейла в шапке (v6 `#railBtn`): Wide 200px → рейл 56px → обратно.
#[gpui_kit::test]
fn nav_toggle_collapses_sidebar_to_rail(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "nav-toggle");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let wide = window.find("sidebar").bounds().size.width;
        assert!(
            (wide - gpui_kit::px(200.)).abs() < gpui_kit::px(1.),
            "широкая навигация: {wide:?}"
        );
        window.click("nav-toggle", cx);
        window.render_frame(cx);
        let rail = window.find("sidebar").bounds().size.width;
        assert!(
            (rail - gpui_kit::px(56.)).abs() < gpui_kit::px(1.),
            "рейл после сворачивания: {rail:?}"
        );
        window.click("nav-toggle", cx);
        window.render_frame(cx);
        let back = window.find("sidebar").bounds().size.width;
        assert!(
            (back - gpui_kit::px(200.)).abs() < gpui_kit::px(1.),
            "навигация развернулась: {back:?}"
        );
    });
}

/// Кнопка инспектора в шапке (v6 `#inspBtn`): скрыть/показать на Wide.
#[gpui_kit::test]
fn inspector_toggle_hides_and_shows(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "inspector-toggle");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(!window.find_all("inspector").is_empty(), "инспектор виден");
        window.click("inspector-toggle", cx);
        window.render_frame(cx);
        assert!(window.find_all("inspector").is_empty(), "инспектор скрыт");
        window.click("inspector-toggle", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("inspector").is_empty(),
            "инспектор снова виден"
        );
    });
}

/// Группы «Настроек» (v6): три секции-заголовка, строки под ними на месте.
#[gpui_kit::test]
fn settings_groups_render(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "settings-groups");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        // Заголовки читаются дословно: переименование группы красит тест (ревью №4).
        for (group, expected) in [
            ("settings-group-0", "Пути"),
            ("settings-group-1", "Движки и демон"),
            ("settings-group-2", "Модели"),
        ] {
            let found = window.find(group);
            assert_eq!(found.label(), Some(expected), "заголовок {group}");
        }
        assert!(
            !window.find_all("settings-row-ai-root").is_empty(),
            "строки под заголовками на месте"
        );
    });
}

/// Кнопки рейла/инспектора шапки — Tab-остановки: Enter после фокуса
/// (клик) переключает обратно (ревью №2: без `track_focus` путь был mouse-only).
#[gpui_kit::test]
fn header_toggles_activate_with_enter_key(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "header-toggles-keys");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("nav-toggle", cx);
        window.render_frame(cx);
        let rail = window.find("sidebar").bounds().size.width;
        assert!(
            (rail - gpui_kit::px(56.)).abs() < gpui_kit::px(1.),
            "рейл кликом: {rail:?}"
        );
        assert_eq!(
            window.find("nav-toggle").focused(),
            Some(true),
            "клик дал фокус кнопке рейла"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        let wide = window.find("sidebar").bounds().size.width;
        assert!(
            (wide - gpui_kit::px(200.)).abs() < gpui_kit::px(1.),
            "Enter развернул навигацию: {wide:?}"
        );
        window.click("inspector-toggle", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("inspector").is_empty(),
            "инспектор скрыт кликом"
        );
        window.press("space", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("inspector").is_empty(),
            "Space показал инспектор обратно"
        );
    });
}

/// Ctrl+Enter в «Создать» ставит задачу (v6): тот же путь, что кнопка.
#[gpui_kit::test]
fn ctrl_enter_submits_create_form(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "ctrl-enter");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-topic", cx);
        window.input("котик в тумане", cx);
        window.click("create-brief", cx);
        window.input("туманный рассвет над водой", cx);
        window.render_frame(cx);
        window.click("tab-create", cx);
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        let found = window.find("create-status");
        let status = found.label().unwrap_or_default();
        assert!(
            status.starts_with("QUEUED"),
            "Ctrl+Enter поставил задачу: {status}"
        );
    });
}

/// Разрыв №2 аудита 15.12: два быстрых submit — ОДНА задача в очереди.
/// Повторная постановка той же формы (клик и Ctrl+Enter) — явный отказ
/// «Задача уже в очереди — дубль не поставлен»; queue.json не растёт.
/// Защита от дубля — `create::is_duplicate_waiting` (детерминированная,
/// без таймеров: время-окно медленный второй клик не ловит).
#[gpui_kit::test]
fn create_double_submit_enqueues_one_task(cx: &mut TestAppContext) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-61b-{nanos}-dup"));
    // Фикстура с предсказуемым корнем — чтобы проверить queue.json на диске.
    std::fs::create_dir_all(root.join("data")).expect("временный каталог");
    let settings = root.join("settings.json");
    std::fs::write(
        &settings,
        serde_json::to_string_pretty(&serde_json::json!({ "AiRoot": root.to_string_lossy() }))
            .expect("json"),
    )
    .expect("settings");
    std::fs::write(root.join("data").join("recipes.json"), RECIPES).expect("recipes.json");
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
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .expect("окно оболочки")
        .0
    });

    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-topic", cx);
        window.input("Коты", cx);
        window.click("create-brief", cx);
        window.input("Кот на подоконнике", cx);
        // Первый submit — задача в очереди.
        window.click("create-submit", cx);
        window.render_frame(cx);
        let status = window
            .find("create-status")
            .label()
            .map(str::to_string)
            .unwrap_or_default();
        assert!(status.starts_with("QUEUED "), "первый submit: {status}");
        // Второй быстрый submit той же формы — явный отказ, дубля нет.
        window.click("create-submit", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("create-status").label(),
            Some("Задача уже в очереди — дубль не поставлен"),
            "второй submit — явный отказ"
        );
        // Ctrl+Enter — тот же путь и та же защита.
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("create-status").label(),
            Some("Задача уже в очереди — дубль не поставлен"),
            "Ctrl+Enter — тот же отказ"
        );
    });

    // Реальный файл очереди фикстуры: ровно одна задача — дубль не поставлен.
    let items = queue_items(&root);
    assert_eq!(items.len(), 1, "два быстрых submit — одна задача");
}

// ── Tab-волна: полный Tab-проход по экранам, Shift+Tab, Ctrl+K/Ctrl+цифры, F5 ──

/// Полный Tab-проход «Создать»: тема → кнопка генератора → бриф → параметры →
/// постановка (рецепты — левая колонка сетки v6, их Tab-остановки раньше темы);
/// Shift+Tab возвращает фокус на предыдущую остановку.
#[gpui_kit::test]
fn create_screen_tab_pass_reaches_submit_and_back(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "create-tab-pass");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-topic", cx);
        assert_eq!(window.find("create-topic").focused(), Some(true));
        let candidates = [
            "create-generate",
            "create-brief",
            "create-params-toggle",
            "create-param-aspect",
            "create-param-count",
            "create-submit",
        ];
        let mut seen: Vec<&str> = Vec::new();
        for _ in 0..16 {
            window.press("tab", cx);
            window.render_frame(cx);
            for candidate in candidates {
                if window.find(candidate).focused() == Some(true) {
                    seen.push(candidate);
                }
            }
            if seen.last() == Some(&"create-submit") {
                break;
            }
        }
        let pos = |id: &str| seen.iter().position(|seen_id| *seen_id == id);
        assert!(
            pos("create-submit").is_some(),
            "Tab-проход обязан достичь create-submit: {seen:?}"
        );
        assert!(
            pos("create-submit") == Some(seen.len() - 1),
            "create-submit — последняя остановка цепочки: {seen:?}"
        );
        assert!(
            pos("create-generate") < pos("create-brief")
                && pos("create-brief") < pos("create-param-aspect")
                && pos("create-param-aspect") < pos("create-param-count")
                && pos("create-param-count") < pos("create-submit"),
            "Tab-цепочка «Создать»: {seen:?}"
        );
        window.press("shift-tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("create-param-count").focused(),
            Some(true),
            "Shift+Tab с постановки возвращает на последнее поле параметров"
        );
    });
}

/// Tab-проход «Очереди»: от чипа группы — к операциям строк и детали.
#[gpui_kit::test]
fn queue_tab_pass_reaches_group_chips_and_ops(cx: &mut TestAppContext) {
    let facade = fixture_facade("queue-tab-pass");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        window.click("queue-group-all", cx);
        assert_eq!(
            window.find("queue-group-all").focused(),
            Some(true),
            "клик по чипу группы даёт фокус (Tab-остановка)"
        );
        let candidates = [
            "queue-group-0",
            "queue-group-1",
            "queue-cancel-0",
            "detail-cancel",
            "detail-remove",
        ];
        let mut seen: Vec<&str> = Vec::new();
        for _ in 0..40 {
            window.press("tab", cx);
            window.render_frame(cx);
            for candidate in candidates {
                if window.find(candidate).focused() == Some(true) {
                    seen.push(candidate);
                }
            }
            if seen.last() == Some(&"detail-remove") {
                break;
            }
        }
        let pos = |id: &str| seen.iter().position(|seen_id| *seen_id == id);
        assert!(
            pos("queue-group-0").is_some(),
            "Tab дошёл до чипов групп: {seen:?}"
        );
        assert!(
            pos("detail-cancel").is_some() && pos("queue-group-0") < pos("detail-cancel"),
            "Tab: чипы групп раньше операций детали: {seen:?}"
        );
        assert!(
            seen.contains(&"queue-cancel-0"),
            "Tab дошёл до операций строки: {seen:?}"
        );
        assert!(
            pos("detail-remove").is_some(),
            "Tab-цепочка дошла до конца операций детали (detail-remove): {seen:?}"
        );
    });
}

/// Ctrl+K открывает палитру и фокусирует её инпут; Esc закрывает и
/// возвращает фокус на раздел-источник (UIX §5).
#[gpui_kit::test]
fn palette_ctrl_k_focuses_input_and_esc_returns_focus(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "palette-keys");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-create", cx);
        window.press("ctrl-k", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("command-panel").is_empty(),
            "Ctrl+K открыл палитру"
        );
        assert_eq!(
            window.find("command-input").focused(),
            Some(true),
            "палитра отдала фокус своему инпуту"
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("command-panel").is_empty(),
            "Esc закрыл палитру"
        );
        assert_eq!(
            window.find("tab-create").focused(),
            Some(true),
            "Esc вернул фокус на раздел-источник"
        );
    });
}

/// Клавиатурный выбор команды палитры: ↓ на вторую строку, Enter выполняет;
/// после фильтра Enter ведёт в отфильтрованный раздел.
#[gpui_kit::test]
fn palette_arrows_and_enter_choose_command(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "palette-arrows");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("command-open", cx);
        assert_eq!(
            window.find("command-input").focused(),
            Some(true),
            "клик по «Команды» открыл палитру и отдал фокус её инпуту"
        );
        window.press("down", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Тёмная"),
            "↓+Enter выбрал вторую команду («Очередь»)"
        );
        // Фильтр: печать сбрасывает выбор на первую совпавшую команду.
        window.press("ctrl-k", cx);
        window.render_frame(cx);
        window.input("рез", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Результаты · Тёмная"),
            "Enter после фильтра выбрал «Результаты»"
        );
        assert!(
            window.find_all("command-panel").is_empty(),
            "палитра закрылась после выполнения команды"
        );
    });
}

/// Палитра команд (P0 UI-аудита, пункт 3): панель объявлена диалогом
/// (role=dialog + имя), подложка затемняет фон, клик мимо панели закрывает.
#[gpui_kit::test]
fn palette_dialog_role_and_backdrop_closes(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "palette-dialog");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("command-open", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("command-panel").is_empty(),
            "палитра открыта"
        );
        // Панель — диалог: экранный диктор понимает модальный слой.
        let dialogs = window.find_all_by_role(gpui_kit::Role::Dialog);
        assert!(
            dialogs.iter().any(|d| d.label() == Some("Палитра команд")),
            "панель с role=dialog и именем: {:?}",
            dialogs.iter().map(|d| d.label()).collect::<Vec<_>>()
        );
        // Подложка есть и накрывает оверлей.
        assert!(
            !window.find_all("command-backdrop").is_empty(),
            "подложка под панелью"
        );
        // Клик мимо панели (в угол, не в панель) закрывает палитру.
        window.click_at(
            "command-backdrop",
            gpui_kit::Point::new(gpui_kit::px(10.), gpui_kit::px(10.)),
            cx,
        );
        window.render_frame(cx);
        assert!(
            window.find_all("command-panel").is_empty(),
            "клик по подложке закрыл палитру"
        );
    });
}

/// Ctrl+2…9 переключают разделы с клавиатуры (UIX §6; разделов девять —
/// «Расходы» встал между «Что работает» и «Настройки», BACKLOG срез 3).
#[gpui_kit::test]
fn ctrl_digits_navigate_sections(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "ctrl-digits");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-create", cx);
        for (digit, label) in [
            (2, "Очередь"),
            (3, "Результаты"),
            (4, "Сравнить"),
            (5, "Хочу"),
            (6, "Что работает"),
            (7, "Расходы"),
            (8, "Настройки"),
            (9, "Документы"),
        ] {
            window.press(&format!("ctrl-{digit}"), cx);
            window.render_frame(cx);
            let status = window.find("status").label().unwrap_or_default().to_owned();
            assert!(
                status.starts_with(label),
                "Ctrl+{digit} → «{label}»: {status}"
            );
            if digit == 2 {
                assert_eq!(
                    window.find("tab-queue").focused(),
                    Some(true),
                    "Ctrl+2 перенёс фокус на вкладку выбранного раздела"
                );
            }
        }
    });
}

/// F5 не ломает окно, а снимок перечитывается при рендере: задача,
/// поставленная в фасад извне открытого окна, появляется в «Очереди».
/// Честно: `press` сам рендерит кадры, поэтому ветка f5→notify этим тестом
/// не пинится (покрыта только ревью кода) — тест пинит живой путь чтения
/// снапшотов фасада в рендере и отсутствие вреда от F5.
#[gpui_kit::test]
fn f5_key_does_not_break_and_snapshot_rereads_on_render(cx: &mut TestAppContext) {
    let facade = fixture_facade("f5-refresh");
    let handle = open_shell_with(cx, facade.clone());
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-empty").is_empty(),
            "старт: очередь пуста"
        );
        enqueue_job(&facade, "Альфа");
        window.press("f5", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("queue-row-0").is_empty(),
            "F5 показал новую задачу из снимка"
        );
    });
}

/// «Хочу»: Tab из инпута новой идеи на кнопку «Добавить»; Enter добавляет.
#[gpui_kit::test]
fn wishlist_tab_reaches_add_button(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "wish-tab");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-wishlist", cx);
        window.click("wish-input", cx);
        window.input("котик-слизень", cx);
        window.press("tab", cx);
        assert_eq!(
            window.find("wish-add").focused(),
            Some(true),
            "Tab из инпута идеи — на кнопку «Добавить»"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("wish-item-0").is_empty(),
            "Enter по «Добавить» создал идею"
        );
    });
}

/// «Настройки»: Tab из инпута числа на кнопку «Применить» поля.
#[gpui_kit::test]
fn settings_tab_reaches_apply_button(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "settings-tab");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-settings", cx);
        window.render_frame(cx);
        window.click("settings-input-default-count", cx);
        assert_eq!(
            window.find("settings-input-default-count").focused(),
            Some(true),
            "инпут числа настроек фокусируется кликом"
        );
        window.press("tab", cx);
        assert_eq!(
            window.find("settings-apply-count").focused(),
            Some(true),
            "Tab из инпута числа — на «Применить» (варианты по умолчанию)"
        );
    });
}

/// Space активирует тоггл «Хочу» под фокусом (клавиатурный путь без мыши).
#[gpui_kit::test]
fn wishlist_toggle_activates_with_space_key(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "wish-space");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-wishlist", cx);
        window.click("wish-input", cx);
        window.input("котик-слизень", cx);
        window.click("wish-add", cx);
        window.render_frame(cx);
        window.click("wish-toggle-0", cx);
        let snap = window.find("wish-item-0");
        let label = snap.label().unwrap_or_default().to_owned();
        assert!(
            label.starts_with("сделано"),
            "клик отметил сделанным: {label}"
        );
        assert_eq!(
            window.find("wish-toggle-0").focused(),
            Some(true),
            "тоггл под фокусом после клика"
        );
        window.press("space", cx);
        window.render_frame(cx);
        let snap = window.find("wish-item-0");
        let label = snap.label().unwrap_or_default().to_owned();
        assert!(
            !label.starts_with("сделано"),
            "Space вернул идею в работу: {label}"
        );
    });
}

/// Enter активирует карточку рецепта под фокусом: выбранный рецепт меняется
/// (параметры формы следуют выбору).
#[gpui_kit::test]
fn recipe_card_activates_with_enter_key(cx: &mut TestAppContext) {
    // Два рецепта с разными опциями: выбор виден по полям параметров.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-recipe-enter-{nanos}"));
    std::fs::create_dir_all(root.join("data")).expect("временный каталог создаётся");
    let settings = root.join("settings.json");
    let json = serde_json::json!({ "AiRoot": root.to_string_lossy() });
    std::fs::write(
        &settings,
        serde_json::to_string_pretty(&json).expect("json"),
    )
    .expect("settings.json");
    std::fs::write(
        root.join("data").join("recipes.json"),
        r#"[
            { "key": "photo", "title": "Фото", "engine": "comfy", "kind": "Images",
              "options": [ "aspect", "count" ] },
            { "key": "voice", "title": "Голос", "engine": "tts", "kind": "Audio",
              "options": [ "duration" ] }
        ]"#,
    )
    .expect("recipes.json");
    let facade = studio_api::read::open_app(&settings);
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Карточки рецептов — левая колонка сетки: клик фокусирует первую,
        // Tab идёт на вторую (клавиатурная активация — Enter ниже).
        window.click("recipe-0", cx);
        assert_eq!(
            window.find("recipe-0").focused(),
            Some(true),
            "клик по первой карточке рецепта ставит фокус"
        );
        assert!(
            !window.find_all("create-param-aspect").is_empty(),
            "выбран первый рецепт (параметры photo)"
        );
        window.press("tab", cx);
        assert_eq!(
            window.find("recipe-1").focused(),
            Some(true),
            "Tab — на вторую карточку рецепта"
        );
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("create-param-duration").is_empty(),
            "Enter выбрал второй рецепт (параметры voice)"
        );
        assert!(
            window.find_all("create-param-aspect").is_empty(),
            "параметры первого рецепта ушли с экрана"
        );
    });
}

/// Стабильность фокуса при смене выбора роумингом (MAJOR-1 ревью волны 6):
/// деталь-«Отменить» сфокусирована клавиатурой; стрелка ↓ меняет
/// выбранную строку — фокус НЕ перевязывается на «Отменить» другой задачи
/// (ключ фокуса включает id строки), Enter после роуминга ничего не отменяет.
#[gpui_kit::test]
fn focus_stays_bound_after_roaming_selection_change(cx: &mut TestAppContext) {
    let facade = fixture_facade("focus-bound");
    enqueue_job(&facade, "Альфа");
    enqueue_job(&facade, "Бета");
    enqueue_job(&facade, "Гамма");
    let handle = open_shell_with(cx, facade);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-queue", cx);
        window.render_frame(cx);
        // Tab-проходом — на «detail-cancel» выбранной первой строки (Альфа).
        let mut reached = false;
        for _ in 0..40 {
            window.press("tab", cx);
            window.render_frame(cx);
            if window.find("detail-cancel").focused() == Some(true) {
                reached = true;
                break;
            }
        }
        assert!(reached, "Tab дошёл до «detail-cancel» строки «Альфа»");
        assert_eq!(
            window.find("queue-detail-topic").label(),
            Some("Альфа"),
            "деталь — строка «Альфа»"
        );
        // ↓ роумингом выбирает «Бету»: деталь перерисовывается под неё.
        window.press("down", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("queue-detail-topic").label(),
            Some("Бета"),
            "↓ выбрал строку «Бета»"
        );
        assert_ne!(
            window.find("detail-cancel").focused(),
            Some(true),
            "фокус НЕ перевязался на «Отменить» строки «Бета»"
        );
        // Enter после роуминга не должен отменить чужую (или свою) задачу.
        window.press("enter", cx);
        window.render_frame(cx);
        let row0 = window.find("queue-row-0");
        assert!(
            row0.label().unwrap_or_default().starts_with("#1 Ожидает"),
            "строка «Альфа» не отменена: {}",
            row0.label().unwrap_or_default()
        );
        let row1 = window.find("queue-row-1");
        assert!(
            row1.label().unwrap_or_default().starts_with("#2 Ожидает"),
            "строка «Бета» не отменена: {}",
            row1.label().unwrap_or_default()
        );
    });
}

// ── Генератор промптов, манифест харнеса и pending-ask (A1/A2-UI) ──

/// Кнопка «Сгенерировать промпт» при пустом брифе: фасад отказывает до LLM —
/// ошибка дословно в create-status, бриф не тронут (успешная подстановка —
/// модельный тест `create::apply_generated_prompt_substitutes_brief_*`).
#[gpui_kit::test]
fn generate_with_empty_brief_shows_verbatim_error(cx: &mut TestAppContext) {
    let handle = open_shell(cx, "generate-empty");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !window.find_all("create-generate").is_empty(),
            "кнопка генератора у поля брифа"
        );
        window.click("create-generate", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("create-status").label(),
            Some("пустая идея: генератор промптов ждёт текст идеи"),
            "ошибка генератора дословно в статусе"
        );
    });
}

/// Панель манифеста оставленного `harness_block` (решение интегратора):
/// чекбоксы скиллов канона + «Собрать» → статус фасада (собранные файлы или
/// дословная ошибка канона). Моей дублирующей preview-панели в окне нет.
#[gpui_kit::test]
fn harness_block_build_reports_facade_status(cx: &mut TestAppContext) {
    // Панель — под статусом формы, список скиллов длинный: окно выше
    // стандартного, чтобы клик по «Собрать» дотянулся без скролла.
    let handle = open_shell_sized(cx, "harness-panel", 1280., 2200.);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("harness-build").is_empty(),
            "кнопка «Собрать» оставленного harness_block на месте"
        );
        assert!(
            window.find_all("harness-show").is_empty()
                && window.find_all("harness-preview").is_empty(),
            "моя дублирующая preview-панель удалена (решение интегратора)"
        );
        window.click("harness-build", cx);
        window.render_frame(cx);
        let snapshot = window.find("harness-status");
        let status = snapshot.label().unwrap_or_default();
        assert!(
            !status.trim().is_empty(),
            "статус после «Собрать»: собрано файлов или дословная ошибка фасада"
        );
    });
}

/// Pending-ask (A2-UI): висящий запрос в guard фасада — баннер виден в окне
/// (актор/действие/превью/срок); «Отклонить» решает через guard, баннер уходит.
#[gpui_kit::test]
fn pending_ask_banner_visible_and_deny_resolves(cx: &mut TestAppContext) {
    let facade = fixture_facade("pending-ask");
    let handle = open_shell_with(cx, facade.clone());
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.find_all("pending-ask-title").is_empty(),
            "нет pending — баннера нет"
        );
    });

    // Внешний канал ставит запрос в тот же guard, что читает окно.
    let pending = facade
        .guard()
        .create_pending(
            "http",
            "mcp",
            "generate",
            &serde_json::json!({ "text": "Кот на подоконнике" }),
        )
        .expect("pending ставится в guard фикстуры");

    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !window.find_all("pending-ask-title").is_empty(),
            "висящий pending — баннер виден"
        );
        let row_id = format!("pending-ask-{}", pending.id);
        let row = window.find(row_id);
        let text = row.label().unwrap_or_default().to_string();
        assert!(text.contains("mcp"), "актор в строке: {text}");
        assert!(text.contains("generate"), "действие в строке: {text}");
        assert!(
            text.contains("Кот на подоконнике"),
            "превью аргументов в строке: {text}"
        );
        assert!(text.contains("срок:"), "срок в строке: {text}");

        let deny_id = format!("pending-ask-deny-{}", pending.id);
        window.click(deny_id, cx);
        window.render_frame(cx);
        assert!(
            window.find_all("pending-ask-title").is_empty(),
            "после решения баннер уходит"
        );
        assert_eq!(
            window.find("pending-ask-status").label(),
            Some("Отклонено: generate (mcp)"),
            "статус решения в окне"
        );
    });

    let resolved = facade
        .guard()
        .pending_ask(&pending.id)
        .expect("запрос остался в guard после решения");
    assert_eq!(
        resolved.status,
        studio_api::guard::AskStatus::Denied,
        "guard зафиксировал отказ владельца"
    );
}

// ── Пошаговый диалог-интервью (BACKLOG §2, скилл harness-interview) ──

/// Окно с фасадом из заданного корня фикстуры и высокой рабочей области:
/// панель harness (кнопка «Интервью») стоит после формы, клики дотягиваются
/// без скролла (образец `harness_panel_builds_and_applies`).
fn open_interview_shell(cx: &TestAppContext, root: &std::path::Path) -> gpui_kit::AnyWindowHandle {
    // У фикстуры свой реальный каталог. Иначе поиск от exe забирает изменчивый
    // список скиллов разработчика, и положение кнопок зависит от его машины.
    let skill = root.join("ais/.agents/skills/interview-example");
    std::fs::create_dir_all(&skill).expect("каталог скилла фикстуры");
    std::fs::write(skill.join("SKILL.md"), "# Interview example\n").expect("описание скилла");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    assert_eq!(
        facade.harness_skills().expect("локальный канон фикстуры"),
        ["interview-example"]
    );
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(1280.), px(2200.)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(facade, window, cx)),
        )
        .expect("окно оболочки")
        .0
    })
}

/// Файл состояния диалога фикстуры (`data\interview.json`).
fn interview_state_file(root: &std::path::Path) -> Value {
    let path = root.join("data").join("interview.json");
    let text = std::fs::read_to_string(&path).expect("interview.json существует");
    serde_json::from_str(&text).expect("interview.json — валидный JSON")
}

/// Открыть диалог, ответить на первый вопрос и перейти дальше (Enter):
/// вопрос меняется, ответ записан в файл состояния (open=true).
#[gpui_kit::test]
fn interview_opens_and_answers_question(cx: &mut TestAppContext) {
    let root = fixture_root("interview-open");
    let handle = open_interview_shell(cx, &root);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.find_all("interview-panel").is_empty(),
            "до клика диалога нет"
        );
        // Кнопка «Интервью» в панели harness открывает диалог.
        window.click("create-tools", cx);
        window.render_frame(cx);
        window.click("harness-interview", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("interview-panel").is_empty(),
            "диалог открыт"
        );
        // Роль диалога (как у палитры/просмотрщика).
        let dialogs = window.find_all_by_role(gpui_kit::Role::Dialog);
        assert!(
            dialogs.iter().any(|d| d.label() == Some("Интервью")),
            "панель с role=dialog: {:?}",
            dialogs.iter().map(|d| d.label()).collect::<Vec<_>>()
        );
        // Первый вопрос — общий блок банка скилла.
        assert_eq!(
            window.find("interview-question").label(),
            Some("Что ты делаешь?")
        );
        // Ответ + Enter — следующий вопрос.
        window.click("interview-answer", cx);
        window.input("десктоп", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("interview-question").label(),
            Some("Кто пользователь?"),
            "Enter перевёл на следующий вопрос"
        );
    });
    // Состояние в файле: диалог открыт, ответ записан.
    let state = interview_state_file(&root);
    assert_eq!(
        state["open"],
        Value::Bool(true),
        "диалог открыт (open=true)"
    );
    assert_eq!(
        state["answers"]["purpose"],
        Value::String("десктоп".into()),
        "ответ записан в файл"
    );
}

/// «Назад» возвращает на предыдущий вопрос (ответ сохраняется), «Пропустить»
/// уходит дальше и ответ не записывает (уйдёт в «неизвестно»).
#[gpui_kit::test]
fn interview_back_and_skip(cx: &mut TestAppContext) {
    let root = fixture_root("interview-back-skip");
    let handle = open_interview_shell(cx, &root);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        window.click("harness-interview", cx);
        window.render_frame(cx);
        // Ответ на первый вопрос + Enter → второй.
        window.click("interview-answer", cx);
        window.input("десктоп", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("interview-question").label(),
            Some("Кто пользователь?")
        );
        // «Назад» — первый вопрос.
        window.click("interview-back", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("interview-question").label(),
            Some("Что ты делаешь?"),
            "«Назад» вернул на первый вопрос"
        );
        // Ответ первого вопроса записан (состояние в файле).
        let state = interview_state_file(&root);
        assert_eq!(state["answers"]["purpose"], Value::String("десктоп".into()));
        // «Пропустить» — следующий вопрос, ответ не записан.
        window.click("interview-skip", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("interview-question").label(),
            Some("Кто пользователь?"),
            "«Пропустить» перевёл дальше"
        );
        let state = interview_state_file(&root);
        assert!(
            state["answers"].get("purpose").is_none(),
            "пропуск — ответ не записан (в «неизвестно»)"
        );
    });
}

/// «Завершить»: диалог закрыт, бриф собран из ответов и виден в панели
/// harness (переписчик в тесте недоступен — честный статус, бриф на месте),
/// состояние — open=false (интервью завершено).
#[gpui_kit::test]
fn interview_finish_produces_brief(cx: &mut TestAppContext) {
    let root = fixture_root("interview-finish");
    let handle = open_interview_shell(cx, &root);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        window.click("harness-interview", cx);
        window.render_frame(cx);
        // Ответ на первый вопрос, затем «Завершить».
        window.click("interview-answer", cx);
        window.input("десктоп", cx);
        window.click("interview-finish", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("interview-panel").is_empty(),
            "диалог закрыт после «Завершить»"
        );
        // Бриф виден в панели harness: режим + ответ владельца.
        let rewritten = window
            .find("harness-rewritten")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            rewritten.contains("Режим: plan"),
            "бриф содержит режим: {rewritten}"
        );
        assert!(
            rewritten.contains("Что ты делаешь? десктоп"),
            "бриф содержит ответ: {rewritten}"
        );
        assert!(
            rewritten.contains("неизвестно"),
            "без ответа — «неизвестно»: {rewritten}"
        );
    });
    // Интервью завершено: open=false.
    let state = interview_state_file(&root);
    assert_eq!(state["open"], Value::Bool(false), "завершено — open=false");
}

/// Esc закрывает диалог (верхний слой стека); прерванный диалог помечен
/// open=true — восстановление при следующем запуске.
#[gpui_kit::test]
fn interview_esc_closes_and_marks_interrupted(cx: &mut TestAppContext) {
    let root = fixture_root("interview-esc");
    let handle = open_interview_shell(cx, &root);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-tools", cx);
        window.render_frame(cx);
        window.click("harness-interview", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("interview-panel").is_empty(),
            "диалог открыт"
        );
        // Esc — закрыть (верхний слой стека оверлеев).
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("interview-panel").is_empty(),
            "Esc закрыл диалог"
        );
    });
    // Прерванный диалог — open=true (восстановится при следующем запуске).
    let state = interview_state_file(&root);
    assert_eq!(
        state["open"],
        Value::Bool(true),
        "прерванный диалог — open=true"
    );
}

/// Прерванный диалог восстанавливается при следующем запуске: состояние из
/// файла (режим/индекс/ответы) — диалог открыт без клика, на своём вопросе.
#[gpui_kit::test]
fn interview_restores_interrupted_dialog(cx: &mut TestAppContext) {
    let root = fixture_root("interview-restore");
    // Состояние прошлого запуска: диалог прерван на режиме «фича», вопрос 2.
    let state = serde_json::json!({
        "open": true,
        "mode": "feature",
        "index": 1,
        "answers": { "purpose": "десктоп" }
    });
    std::fs::write(root.join("data").join("interview.json"), state.to_string())
        .expect("interview.json");
    let handle = open_interview_shell(cx, &root);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !window.find_all("interview-panel").is_empty(),
            "прерванный диалог восстановлен без клика"
        );
        // Режим «фича», индекс 1 → второй вопрос общего блока.
        assert_eq!(
            window.find("interview-question").label(),
            Some("Кто пользователь?"),
            "восстановлен на своём вопросе (режим фича, индекс 1)"
        );
    });
}

// ── Экран выбора хранилища (ROOT R2.3): Unbound/Unavailable → выбор папки,
// привязка через фасад, предложение раскладки, переподключение. Реальный ФС,
// временные каталоги, моков нет (идиома фикстур этого файла). ──

/// Непривязанная фикстура (ROOT R2.3, раунд 1): временный каталог БЕЗ
/// settings.json — чистый старт; `open_app` ничего не пишет,
/// `storage_status()` = Unbound.
fn unbound_dir(tag: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("studio-ui-23-{nanos}-{tag}"));
    std::fs::create_dir_all(&dir).expect("временный каталог создаётся");
    dir
}

/// Непривязанный фасад: settings.json отсутствует.
fn unbound_facade(dir: &std::path::Path) -> Arc<ReadFacade> {
    studio_api::read::open_app(&dir.join("settings.json"))
}

/// Фикстура Unavailable (ROOT R2.2/R2.3): settings.json ЕСТЬ (профиль
/// привязан), но `AiRoot` — путь ПОД ФАЙЛОМ (`blocker`): корень не существует
/// и создан быть не может — детерминированный аналог пропавшего диска.
/// Старт-операции `open_app` на таком диске падают и глотаются —
/// Unavailable сохраняется.
fn unavailable_facade(dir: &std::path::Path) -> Arc<ReadFacade> {
    std::fs::write(dir.join("blocker"), "не каталог".as_bytes()).expect("blocker");
    let lost = dir.join("blocker").join("sub");
    let settings_path = dir.join("settings.json");
    std::fs::write(
        &settings_path,
        serde_json::to_string(&serde_json::json!({ "AiRoot": lost.to_string_lossy() }))
            .expect("json"),
    )
    .expect("settings.json");
    studio_api::read::open_app(&settings_path)
}

/// Окно с готовым фасадом и заданной геометрией + захват сущности Shell
/// (для темы: переключатель в шапке, которую экран выбора скрывает).
fn open_storage_window(
    cx: &TestAppContext,
    facade: Arc<ReadFacade>,
    width: f32,
    height: f32,
    shell_out: &mut Option<gpui_kit::Entity<Shell>>,
) -> gpui_kit::AnyWindowHandle {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(width), px(height)),
                ))),
                ..Default::default()
            },
            cx,
            |window, cx| {
                let shell = cx.new(|cx| Shell::new(facade, window, cx));
                *shell_out = Some(shell.clone());
                shell
            },
        )
        .expect("окно оболочки")
        .0
    })
}

/// Содержимое каталога (негативный пин: записей нет).
fn dir_entries(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("read_dir")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Непривязанное окно: экран выбора папки «вместо» основного — «что случилось»
/// + «что сделать» + ввод пути; основной каркас (шапка/навигация/рабочая
/// область/статус-строка) скрыт. До выбора — НИКАКИХ записей (пункт 1).
#[gpui_kit::test]
fn storage_gate_unbound_replaces_main_frame(cx: &mut TestAppContext) {
    let dir = unbound_dir("unbound-frame");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "экран выбора на месте"
        );
        assert_eq!(
            window.find("storage-gate-title").label(),
            Some("хранилище не привязано"),
            "«что случилось»: состояние"
        );
        assert!(
            window
                .find("storage-gate-happened")
                .label()
                .is_some_and(|l| l.contains("settings.json")),
            "«что случилось»: причина"
        );
        assert!(
            window
                .find("storage-gate-action")
                .label()
                .is_some_and(|l| !l.is_empty()),
            "«что сделать» есть"
        );
        assert!(
            !window.find_all("storage-path-input").is_empty(),
            "ввод пути"
        );
        assert!(
            !window.find_all("storage-bind").is_empty(),
            "кнопка привязки"
        );
        assert!(
            !window.find_all("storage-cancel").is_empty(),
            "кнопка отмены"
        );
        // Основной каркас скрыт: экран «вместо», а не поверх.
        for hidden in ["header", "tab-create", "work", "status"] {
            assert!(
                window.find_all(hidden).is_empty(),
                "элемент основного каркаса {hidden} скрыт экраном выбора"
            );
        }
    });
    // До выбора папки записей нет: каталог пуст (чистый старт, раунд 1).
    let entries = dir_entries(&dir);
    assert!(
        entries.is_empty(),
        "до выбора папки не записано ничего: {entries:?}"
    );
}

/// Отмена (Esc и кнопка «Отмена»): экран остаётся, ввод очищен, записей нет
/// (пункт 1). Проверка очищения — поведенческая: привязка пустого поля даёт
/// отказ «путь не абсолютный» (если бы ввод остался — привязка прошла бы).
#[gpui_kit::test]
fn storage_gate_cancel_keeps_screen_and_writes_nothing(cx: &mut TestAppContext) {
    let dir = unbound_dir("cancel");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // candidate — путь ВНУТРИ временного каталога: тест не пишет мимо ФС.
        let candidate = dir.join("candidate");
        // Esc: экран остаётся, ввод очищен.
        window.click("storage-path-input", cx);
        window.input(candidate.to_string_lossy().as_ref(), cx);
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "Esc — экран выбора остаётся"
        );
        // Пустое поле → отказ «путь не абсолютный»: ввод очищен отменой.
        window.click("storage-bind", cx);
        window.render_frame(cx);
        let status = window
            .find("storage-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            status.contains("путь не абсолютный"),
            "отмена очистила ввод (иначе привязка прошла бы): {status}"
        );
        // Кнопка «Отмена»: экран остаётся.
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "после отказа экран на месте"
        );
        window.click("storage-path-input", cx);
        window.input(candidate.to_string_lossy().as_ref(), cx);
        window.click("storage-cancel", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "«Отмена» — экран выбора остаётся"
        );
    });
    // Записей нет: каталог пуст (ни settings.json, ни candidate).
    let entries = dir_entries(&dir);
    assert!(
        entries.is_empty(),
        "отмена не записывает ничего: {entries:?}"
    );
}

/// Ошибка привязки — текст дословно в UI, состояние не меняется, повтор
/// возможен (пункт 2): пустой путь → отказ ядра; затем верный путь → успех.
#[gpui_kit::test]
fn storage_gate_bind_error_verbatim_and_retry(cx: &mut TestAppContext) {
    let dir = unbound_dir("bind-error");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Пустый путь: отказ валидации абсолютности — дословно из ядра (R2.1).
        window.click("storage-bind", cx);
        window.render_frame(cx);
        let status = window
            .find("storage-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            status.contains("путь не абсолютный"),
            "причина дословно: {status}"
        );
        assert!(
            status.contains("выбери папку хранилища"),
            "подсказка «что сделать» дословно: {status}"
        );
        // Состояние не изменилось: экран тот же, записей нет.
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "отказ не закрывает экран"
        );
        // Повтор возможен: верный путь (ввод пуст — отказ не заблокировал ввод).
        let target = dir.join("storage");
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "повторная привязка успешна — предложение раскладки"
        );
    });
    let entries = dir_entries(&dir);
    assert!(
        entries.contains(&"settings.json".to_string()) && entries.contains(&"storage".to_string()),
        "успех записал профиль и корень: {entries:?}"
    );
}

/// Занятый файлом путь: отказ «путь занят файлом» дословно, состояние не
/// меняется (пункт 2: ошибка `BindRoot` видна владельцу).
#[gpui_kit::test]
fn storage_gate_bind_file_occupied_verbatim(cx: &mut TestAppContext) {
    let dir = unbound_dir("bind-file-occupied");
    std::fs::write(dir.join("not-a-dir.txt"), "файл").expect("файл-препятствие");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let occupied = dir.join("not-a-dir.txt");
        window.click("storage-path-input", cx);
        window.input(occupied.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        let status = window
            .find("storage-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            status.contains("путь занят файлом"),
            "причина дословно: {status}"
        );
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "отказ не закрывает экран, повтор возможен"
        );
    });
    // Состояние не изменилось: профиля нет.
    let entries = dir_entries(&dir);
    assert!(
        !entries.contains(&"settings.json".to_string()),
        "отказ не пишет профиль: {entries:?}"
    );
}

/// Успех привязки чистого старта → предложение раскладки: четыре относительных
/// пути дословно из ядра; «Пропустить» — без создания папок → основной Shell
/// (пункты 2/4: создание — только по явному подтверждению).
#[gpui_kit::test]
fn storage_gate_bind_success_layout_offer_then_skip(cx: &mut TestAppContext) {
    let dir = unbound_dir("layout-skip");
    let target = dir.join("storage");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            !target.exists(),
            "до привязки корень не создан (записей нет)"
        );
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        // Предложение раскладки: четыре относительных пути (контракт ROOT).
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "предложение раскладки после привязки"
        );
        for (index, expected) in [
            r"AIS\modules",
            r"AIS\models",
            r"AIS\workflows",
            r"AIS\cache",
        ]
        .iter()
        .enumerate()
        {
            let label = window
                .find(format!("storage-layout-item-{index}"))
                .label()
                .unwrap_or_default()
                .to_string();
            assert!(
                label.contains(expected),
                "пункт {index}: {expected} дословно, получено: {label}"
            );
        }
        // «Пропустить»: папки НЕ созданы, основной Shell доступен.
        window.click("storage-skip", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "успех закрывает экран выбора"
        );
        assert!(
            !window.find_all("tab-create").is_empty(),
            "основной Shell доступен"
        );
    });
    // Корень создан актом привязки; подпапки раскладки — НЕ созданы (пропуск).
    assert!(target.is_dir(), "корень создан привязкой");
    for rel in studio_core::settings::AIS_LAYOUT_DIRS {
        assert!(
            !target.join(rel).exists(),
            "пропуск раскладки не создаёт папки: {rel}"
        );
    }
    // Профиль записан выбранным корнем.
    let text = std::fs::read_to_string(dir.join("settings.json")).expect("settings.json");
    assert!(text.contains("storage"), "AiRoot в профиле: {text}");
}

/// «Создать папки» — явное подтверждение раскладки: четыре папки AIS\* созданы,
/// ЧУЖИЕ файлы в корне целы (пункт 4: создание только после подтверждения).
#[gpui_kit::test]
fn storage_gate_create_dirs_explicit_and_foreign_intact(cx: &mut TestAppContext) {
    let dir = unbound_dir("create-dirs");
    let target = dir.join("storage");
    std::fs::create_dir_all(&target).expect("корень");
    std::fs::write(target.join("чужой.txt"), "владелец").expect("чужой файл");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "предложение раскладки"
        );
        // До подтверждения — папок нет (предложение = чистый лист без I/O).
        for rel in studio_core::settings::AIS_LAYOUT_DIRS {
            assert!(
                !target.join(rel).exists(),
                "до подтверждения папки нет: {rel}"
            );
        }
        window.click("storage-create-dirs", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "создание закрывает экран выбора"
        );
        assert!(
            !window.find_all("tab-create").is_empty(),
            "основной Shell доступен"
        );
    });
    for rel in studio_core::settings::AIS_LAYOUT_DIRS {
        assert!(target.join(rel).is_dir(), "папка создана: {rel}");
    }
    assert!(
        target.join("чужой.txt").is_file(),
        "чужие файлы в корне целы (контракт ROOT)"
    );
}

/// Unavailable (смена буквы диска): экран «хранилище недоступно» с reason и
/// hint ДОСЛОВО из `StorageStatus` → «Переподключить» → ввод нового пути →
/// привязка → восстановление (пункт 5). До подтверждения — никаких записей.
#[gpui_kit::test]
fn storage_gate_unavailable_shows_reason_and_reconnects(cx: &mut TestAppContext) {
    let dir = unbound_dir("unavailable");
    let facade = unavailable_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-gate-title").label(),
            Some("хранилище недоступно"),
            "состояние Unavailable"
        );
        let happened = window
            .find("storage-gate-happened")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            happened.contains("не найдена"),
            "reason дословно из StorageStatus: {happened}"
        );
        let action = window
            .find("storage-gate-action")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            action.contains("переподключи хранилище"),
            "hint дословно из StorageStatus: {action}"
        );
        // Кнопка переподключения на месте (подпись состояния — «Переподключить»;
        // действие проверяется кликом ниже).
        assert!(
            !window.find_all("storage-bind").is_empty(),
            "кнопка привязки/переподключения на месте"
        );
        // До подтверждения — никаких записей: новый корень не создан.
        let fresh = dir.join("reconnected");
        assert!(!fresh.exists(), "до переподключения корень не создан");
        // Переподключение: ввод нового пути → привязка → восстановление.
        window.click("storage-path-input", cx);
        window.input(fresh.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "восстановление закрывает экран выбора"
        );
        assert!(
            !window.find_all("tab-create").is_empty(),
            "основной Shell доступен после переподключения"
        );
    });
    assert!(
        dir.join("reconnected").is_dir(),
        "корень переподключения создан"
    );
    let text = std::fs::read_to_string(dir.join("settings.json")).expect("settings.json");
    assert!(
        text.contains("reconnected"),
        "AiRoot обновлён переподключением: {text}"
    );
}

/// Геометрия и темы: экран выбора на 375 / 768 / 1280 px и в обеих темах —
/// контролы видимы, геометрия ненулевая (пункт 6).
#[gpui_kit::test]
fn storage_gate_widths_and_themes(cx: &mut TestAppContext) {
    for width in [375_f32, 768., 1280.] {
        let dir = unbound_dir(&format!("width-{width}"));
        let facade = unbound_facade(&dir);
        let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
        let handle = open_storage_window(cx, facade, width, 800., &mut shell_entity);
        let _ = cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                !window.find_all("storage-gate").is_empty(),
                "экран выбора на {width} px"
            );
            for id in [
                "storage-gate-title",
                "storage-path-input",
                "storage-bind",
                "storage-cancel",
            ] {
                let bounds = window.find(id).bounds();
                assert!(
                    bounds.size.width > px(0.),
                    "{id} на {width} px имеет геометрию: {bounds:?}"
                );
            }
        });
        // Обе темы: тёмная (дефолт) и светлая — экран на месте.
        let shell = shell_entity.expect("Shell создан");
        cx.update(|cx| shell.update(cx, |shell, _| shell.set_theme(studio_theme::Theme::Light)));
        let _ = cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                !window.find_all("storage-gate").is_empty(),
                "экран выбора на {width} px, светлая тема"
            );
            assert!(
                !window.find_all("storage-path-input").is_empty(),
                "ввод пути в светлой теме на {width} px"
            );
        });
    }
}

/// Клавиатура (пункт 6): фокус на ввод с первого кадра; Tab-цепочка
/// ввод → «Привязать» → «Отмена»; Enter в поле привязывает.
#[gpui_kit::test]
fn storage_gate_keyboard_tab_chain_and_enter(cx: &mut TestAppContext) {
    let dir = unbound_dir("keyboard");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Фокус на ввод пути с первого кадра (клавиатурный путь сразу).
        assert_eq!(
            window.find("storage-path-input").focused(),
            Some(true),
            "стартовый фокус на вводе пути"
        );
        // Tab-цепочка: ввод → «Привязать» → «Отмена».
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-bind").focused(),
            Some(true),
            "первый Tab — кнопка привязки"
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-cancel").focused(),
            Some(true),
            "второй Tab — кнопка отмены"
        );
        // Enter в поле привязывает (клавиатурный путь выбора).
        let target = dir.join("storage");
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "Enter привязал и показал предложение раскладки"
        );
    });
    assert!(
        dir.join("storage").is_dir(),
        "Enter-привязка создала корень"
    );
}

// ── Регрессия находки 1 (ревью R2.3): двойной Enter на экранах storage_gate.
// Кнопки gpui-kit активируются на key-up (`track_focus` + `on_click`); корневой
// key-down-обработчик не должен дублировать активацию кнопки под фокусом.
// Идиома нажатия — как `tab_activates_with_enter_key`. ──

/// (а) Фокус «Пропустить» (шаг Layout) + Enter → папки НЕ созданы, шаг =
/// пропуск. unfixed: key-down выполнил бы `storage_create_dirs` вопреки
/// намерению пропуска (запись без явного подтверждения). Переход на шаг
/// раскладки фокусит первую кнопку («Создать папки») — Tab доводит до
/// «Пропустить» (иначе висячий фокус удалённого поля ломает Tab-цепочку).
#[gpui_kit::test]
fn storage_gate_enter_on_skip_button_does_not_create_dirs(cx: &mut TestAppContext) {
    let dir = unbound_dir("enter-skip");
    let target = dir.join("storage");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Привязка через Enter в поле → шаг раскладки.
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "шаг предложения раскладки показан"
        );
        // Фокус-перехода — на первой кнопке («Создать папки»).
        assert_eq!(
            window.find("storage-create-dirs").focused(),
            Some(true),
            "переход на шаг раскладки фокусит первую кнопку"
        );
        // Tab → «Пропустить».
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-skip").focused(),
            Some(true),
            "Tab доводит фокус до «Пропустить»"
        );
        // Enter: key-up активирует «Пропустить», а НЕ «Создать папки».
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "пропуск закрыл экран выбора"
        );
        assert!(
            !window.find_all("tab-create").is_empty(),
            "основной Shell доступен"
        );
    });
    // Папки НЕ созданы: пропуск — без записей.
    for rel in studio_core::settings::AIS_LAYOUT_DIRS {
        assert!(
            !target.join(rel).exists(),
            "Enter на «Пропустить» не создаёт папки: {rel}"
        );
    }
}

/// (б) Фокус «Отмена» (шаг Choose) + Enter → привязки нет, экран на месте,
/// записей нет. unfixed: key-down выполнил бы `storage_bind` (запись
/// settings.json + корень), затем key-up очистил ввод.
#[gpui_kit::test]
fn storage_gate_enter_on_cancel_button_does_not_bind(cx: &mut TestAppContext) {
    let dir = unbound_dir("enter-cancel");
    let candidate = dir.join("candidate");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("storage-path-input", cx);
        window.input(candidate.to_string_lossy().as_ref(), cx);
        // Tab-цепочка: ввод → «Привязать» → «Отмена».
        window.press("tab", cx);
        window.render_frame(cx);
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-cancel").focused(),
            Some(true),
            "фокус на «Отмена»"
        );
        // Enter: key-up активирует «Отмена», а НЕ «Привязать».
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-gate").is_empty(),
            "экран выбора на месте (отмена не закрыла его)"
        );
    });
    // Привязки нет: ни settings.json, ни корень.
    let entries = dir_entries(&dir);
    assert!(
        !entries.contains(&"settings.json".to_string()),
        "Enter на «Отмена» не пишет профиль: {entries:?}"
    );
    assert!(!candidate.exists(), "Enter на «Отмена» не создаёт корень");
}

/// (в) Фокус «Привязать» (шаг Choose) + Enter → ОДИНАРНАЯ привязка, шаг
/// предложения раскладки ПОКАЗАН. Поведенческий guard фикса: `on_key` не
/// дублирует key-down при фокусе на кнопке — кнопка активируется key-up сама.
/// (Двойная привязка на «Привязать» не манифестирует: key-up подавляется после
/// обработки key-down в `on_key` — тест проверяет целевое итоговое состояние,
/// не различитель бага; различители — тесты (а) и (б).)
#[gpui_kit::test]
fn storage_gate_enter_on_bind_button_binds_once_and_shows_layout(cx: &mut TestAppContext) {
    let dir = unbound_dir("enter-bind");
    let target = dir.join("storage");
    let facade = unbound_facade(&dir);
    let handle = open_storage_window(cx, facade, 1280., 800., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        // Tab: ввод → «Привязать».
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-bind").focused(),
            Some(true),
            "фокус на «Привязать»"
        );
        // Enter: key-up активирует «Привязать» ОДИН раз (фикс: on_key не
        // дублирует key_down при фокусе на кнопке) — шаг раскладки не пропущен.
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "предложение раскладки показано (одинарная привязка, шаг не пропущен)"
        );
    });
    assert!(target.is_dir(), "корень создан привязкой");
    let text = std::fs::read_to_string(dir.join("settings.json")).expect("settings.json");
    assert!(text.contains("storage"), "AiRoot в профиле: {text}");
}

/// (г) Enter при фокусе на вводе — прежний сценарий (работает как раньше):
/// хендл ввода НЕ в пуле `dyn_focus` → `focused_key` = None → корневой
/// обработчик привязывает. Пин precondition: `focused_control_key()` = None.
#[gpui_kit::test]
fn storage_gate_enter_on_input_binds(cx: &mut TestAppContext) {
    let dir = unbound_dir("enter-input");
    let target = dir.join("storage");
    let facade = unbound_facade(&dir);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_storage_window(cx, facade, 1280., 800., &mut shell_entity);
    let shell = shell_entity.expect("Shell создан");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Фокус на ввод пути (стартовый).
        assert_eq!(
            window.find("storage-path-input").focused(),
            Some(true),
            "стартовый фокус на вводе пути"
        );
        // Precondition: хендл ввода не в пуле dyn_focus → ключа фокуса нет.
        let focused_key = cx.read_entity(&shell, |shell, _| shell.focused_control_key());
        assert_eq!(focused_key, None, "фокус на вводе — ключа в пуле нет");
        window.input(target.to_string_lossy().as_ref(), cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "Enter на вводе привязал и показал предложение раскладки"
        );
    });
    assert!(target.is_dir(), "Enter-привязка на вводе создала корень");
}

// ── ROOT R2.4: микрофикс фокуса (остаток ревью R2.3): при закрытии гейта
// фокус не висит на удалённой кнопке — он уходит на вкладку текущего раздела
// (тот же приём, что Ctrl+цифра: `tab_focus[index].focus`), и Tab-цепочка
// основного каркаса работает. Различитель: unfixed фокус оставался бы на
// удалённой кнопке гейта («storage-skip» / «storage-create-dirs» /
// «storage-bind») — ключа вкладки основного каркаса нет, Tab не двигается. ──

/// «Пропустить» → основной Shell: фокус — на вкладку текущего раздела
/// (дефолт — «Создать»), Tab двигает фокус на следующую вкладку (цепочка
/// не сломана висячим фокусом удалённой кнопки гейта).
#[gpui_kit::test]
fn storage_gate_skip_focuses_frame_tab_and_tab_chain_works(cx: &mut TestAppContext) {
    let dir = unbound_dir("focus-skip");
    let target = dir.join("storage");
    let facade = unbound_facade(&dir);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_storage_window(cx, facade, 1280., 800., &mut shell_entity);
    let shell = shell_entity.expect("Shell создан");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "шаг предложения раскладки"
        );
        window.click("storage-skip", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "пропуск закрыл экран выбора"
        );
        // Фокус — на вкладку текущего раздела, не на гейт.
        assert_eq!(
            window.find("tab-create").focused(),
            Some(true),
            "после закрытия гейта фокус — на вкладку раздела"
        );
        let focused_key = cx.read_entity(&shell, |shell, _| shell.focused_control_key());
        assert_eq!(
            focused_key.as_deref(),
            Some("tab:0"),
            "ключ фокуса — вкладка раздела"
        );
        // Tab-цепочка работает: Tab двигает фокус на следующую вкладку.
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-queue").focused(),
            Some(true),
            "Tab двигает фокус на следующий раздел"
        );
        let moved = cx.read_entity(&shell, |shell, _| shell.focused_control_key());
        assert_eq!(moved.as_deref(), Some("tab:1"), "следующая остановка");
    });
}

/// «Создать папки» (после подтверждения создания) → основной Shell: то же —
/// фокус на вкладку раздела, Tab-цепочка работает.
#[gpui_kit::test]
fn storage_gate_create_dirs_focuses_frame_tab(cx: &mut TestAppContext) {
    let dir = unbound_dir("focus-create-dirs");
    let target = dir.join("storage");
    let facade = unbound_facade(&dir);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_storage_window(cx, facade, 1280., 800., &mut shell_entity);
    let shell = shell_entity.expect("Shell создан");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("storage-path-input", cx);
        window.input(target.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("storage-layout").is_empty(),
            "шаг предложения раскладки"
        );
        window.click("storage-create-dirs", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "создание закрыло экран выбора"
        );
        assert_eq!(
            window.find("tab-create").focused(),
            Some(true),
            "после закрытия гейта фокус — на вкладку раздела"
        );
        let focused_key = cx.read_entity(&shell, |shell, _| shell.focused_control_key());
        assert_eq!(focused_key.as_deref(), Some("tab:0"));
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-queue").focused(),
            Some(true),
            "Tab двигает фокус на следующий раздел"
        );
    });
    // Создание подтверждено: четыре папки раскладки на месте.
    for rel in studio_core::settings::AIS_LAYOUT_DIRS {
        assert!(target.join(rel).is_dir(), "папка создана: {rel}");
    }
}

/// Переподключение (Unavailable → `bind_root` нового корня): гейт закрывается
/// СРАЗУ (шаг раскладки не показывается) — фокус не висит на удалённой кнопке
/// «Переподключить», а уходит на вкладку раздела; Tab-цепочка работает.
#[gpui_kit::test]
fn storage_gate_reconnect_focuses_frame_tab(cx: &mut TestAppContext) {
    let dir = unbound_dir("focus-reconnect");
    let fresh = dir.join("reconnected");
    let facade = unavailable_facade(&dir);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_storage_window(cx, facade, 1280., 800., &mut shell_entity);
    let shell = shell_entity.expect("Shell создан");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("storage-gate-title").label(),
            Some("хранилище недоступно"),
            "состояние Unavailable"
        );
        window.click("storage-path-input", cx);
        window.input(fresh.to_string_lossy().as_ref(), cx);
        window.click("storage-bind", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("storage-gate").is_empty(),
            "переподключение закрыло экран выбора"
        );
        assert_eq!(
            window.find("tab-create").focused(),
            Some(true),
            "после закрытия гейта фокус — на вкладку раздела, а не на удалённую кнопку"
        );
        let focused_key = cx.read_entity(&shell, |shell, _| shell.focused_control_key());
        assert_eq!(focused_key.as_deref(), Some("tab:0"));
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("tab-queue").focused(),
            Some(true),
            "Tab двигает фокус на следующий раздел"
        );
    });
    assert!(
        fresh.is_dir(),
        "корень переподключения создан (фикс не меняет семантику привязки)"
    );
}

#[gpui_kit::test]
fn new_from_queue_reopens_editor_after_models(cx: &mut TestAppContext) {
    let handle = open_shell_sized(cx, "new-from-models", 1280., 1050.);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("create-models", cx);
        window.render_frame(cx);
        assert!(window.find_all("create-topic").is_empty());
        window.click("tab-queue", cx);
        window.render_frame(cx);
        window.click("queue-new", cx);
        window.render_frame(cx);
        assert!(!window.find_all("create-topic").is_empty());
    })
    .unwrap();
}

#[gpui_kit::test]
fn create_sections_hide_unrelated_controls_and_keep_draft(cx: &mut TestAppContext) {
    let root = fixture_root("sections");
    let facade = studio_api::read::open_app(&root.join("settings.json"));
    let handle = open_shell_with(cx, facade.clone());
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find_all("harness-build").is_empty());
        window.click("create-topic", cx);
        window.input("Морской берег", cx);
        window.click("create-brief", cx);
        window.input("Чайки над водой на рассвете", cx);
        window.click("create-models", cx);
        window.render_frame(cx);
        assert!(!window.find_all("custom-photo-toggle").is_empty());
        assert!(window.find_all("create-submit").is_empty());
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(facade.queue_snapshot().rows.len(), 0);
        window.click("create-tools", cx);
        window.render_frame(cx);
        assert!(window.find_all("custom-photo-toggle").is_empty());
        assert!(!window.find_all("harness-build").is_empty());
        assert!(window.find_all("create-submit").is_empty());
        window.press("ctrl-enter", cx);
        window.render_frame(cx);
        assert_eq!(facade.queue_snapshot().rows.len(), 0);
        window.click("create-editor", cx);
        window.render_frame(cx);
        assert!(!window.find_all("create-topic").is_empty());
        window.click("create-submit", cx);
        window.render_frame(cx);
    })
    .unwrap();

    // Проверяем содержимое сохранённой задачи. Видимость поля не подтверждает сохранность текста.
    let items = queue_items(&root);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["status"], "waiting");
    assert_eq!(items[0]["payload"]["topic"], "Морской берег");
    assert_eq!(items[0]["payload"]["text"], "Чайки над водой на рассвете");
}

#[gpui_kit::test]
fn create_sections_keyboard_switches_and_keeps_focus(cx: &mut TestAppContext) {
    let handle = open_shell_sized(cx, "sections-keyboard", 1280., 1050.);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("tab-create", cx);
        window.render_frame(cx);
        for _ in 0..24 {
            if window.find("create-editor").focused() == Some(true) {
                break;
            }
            window.press("tab", cx);
            window.render_frame(cx);
        }
        assert_eq!(window.find("create-editor").focused(), Some(true));
        for (movement, section, key, content) in [
            ("tab", "create-models", "enter", "custom-photo-toggle"),
            ("tab", "create-tools", "space", "harness-build"),
            ("shift-tab", "create-models", "space", "custom-photo-toggle"),
            ("shift-tab", "create-editor", "enter", "create-topic"),
        ] {
            window.press(movement, cx);
            window.render_frame(cx);
            assert_eq!(window.find(section).focused(), Some(true), "{section}");
            window.press(key, cx);
            window.render_frame(cx);
            assert!(!window.find_all(content).is_empty(), "{section} via {key}");
            assert_eq!(window.find(section).focused(), Some(true), "{section}");
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn external_job_shows_live_progress_on_create(cx: &mut TestAppContext) {
    let facade = fixture_facade("external");
    let handle = open_shell_with(cx, facade.clone());
    enqueue_job(&facade, "Студия");
    let id = facade.queue_snapshot().rows[0].id.clone();
    facade.queue_arc().mark_running(&id).unwrap();
    let live = facade.live_progress_arc();
    {
        let mut p = live.lock().unwrap();
        p.item_id = Some(id);
        p.percent = 60.;
        p.stage_index = 2;
        "Сэмплинг".clone_into(&mut p.stage_text);
    }
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window
                .find("workspace-progress")
                .label()
                .is_some_and(|s| s.contains("Сэмплинг") && s.contains("60"))
        );
        assert!(!window.find_all("create-topic").is_empty());
    })
    .unwrap();
}
