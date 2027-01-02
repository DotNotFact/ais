//! Headless-тесты UI-потока PHOTO.2: панель установки фото-комплекта
//! (состояния, ввод, подтверждение, прогресс хука `on_chunk`, результат),
//! клавиатура/Tab-порядок (прецеденты R2.3/R2.4), геометрия 375/768/1280 и
//! приёмка ПОСЛЕ ПЕРЕЗАПУСКА (свежий Shell/состояние с диска → `AlreadyInstalled`
//! → файл на месте, повтор без дублей → нет аудио/видео/LLM сверх связки).
//!
//! CUSTOM (27.12, находки ревью #3/#4/#6/#7): дословные сообщения проверки,
//! полный цикл Check→Apply→Undo своей пары, инвалидация при смене поля,
//! Esc-отмена подтверждения, Tab-цепочка панели, aria чипов лицензии,
//! видимость полей во время busy.
//!
//! Идиома — `tests/ui.rs`: тест ведёт себя как человек (клик/ввод по элементу),
//! фикстура — реальный временный `AiRoot` (моков нет). Источник — ТЕСТОВЫЙ
//! ЛОКАЛЬНЫЙ (контракт приёмки: образ через пайплайн, НЕ реальный ComfyUI/сеть);
//! «изображение» — файл-фикстура (PNG-сигнатура + payload, тестовые байты).
//!
//! Панель стоит ПОД формой и панелью харнеса (решение PHOTO.2: вьюпорт формы/
//! submit/кнопок харнеса не сдвигаем — прежние тесты целы), поэтому окна выше
//! (прецедент harness-тестов 2200 px): панель должна дотягиваться без скролла.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size};
use studio_api::ReadFacade;
use studio_ui::Shell;

/// Тест-рецепты (минимальный inline-JSON — идиома `tests/ui.rs`).
const RECIPES: &str = r#"[
    { "key": "photo", "title": "Фото", "engine": "comfy", "kind": "Images",
      "options": [ "aspect", "count" ] }
]"#;

/// Фикстуры «образа» через пайплайн: PNG-сигнатура + тестовый payload
/// (НЕ настоящий образ — тестовые байты локального источника).
const IMAGE_BASE: &[u8] = b"\x89PNG\r\n\x1a\nfixture-image-base-weights";
const IMAGE_REFINER: &[u8] = b"\x89PNG\r\n\x1a\nfixture-image-refiner-weights";
/// sha256 фикстур (известный хеш — строгая проверка; вычислен над байтами выше).
const BASE_SHA: &str = "15a2d44d7407aa5692afb9e99f03b317ba5e0d6f6f3c3a8b9a73b4e758f77ce2";
const REF_SHA: &str = "c838510a47358cef09db6a50d373579c73343818d037a1e2d5a3beb1dbda7856";

/// Путь реального каталога PACK.1 (данные читаются, НЕ меняются — граница).
fn real_catalog_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../studio-market/data/catalog.json")
}

/// Фикстура каталога (тестовый код): фото-комплект Images с двумя моделями
/// (известные размеры/хеши, `depends_on`: refiner ← base) + аудио-комплект
/// (инвариант приёмки: «только зависимости фото» — аудио в план не входит).
fn fixture_catalog_text() -> String {
    format!(
        r#"{{"catalog_version": 1, "updated": "2026-12-27", "kits": [
            {{"id": "ais.photo.ui-fixture", "function": "Images", "version": "1.0.0",
              "name": "Фото-фикстура UI", "requires": [], "evidence": "тест PHOTO.2",
              "status": "verified-before", "components": [
                {{"id": "model.photo-base", "name": "Модель основы", "type": "model",
                  "version": "1.0", "license": "MIT",
                  "source": "https://example.invalid/model.photo-base",
                  "size_bytes": {}, "sha256": "{}", "platforms": ["windows-x64"],
                  "depends_on": [], "evidence": "тест PHOTO.2"}},
                {{"id": "model.photo-refiner", "name": "Модель/details", "type": "model",
                  "version": "1.0", "license": "MIT",
                  "source": "https://example.invalid/model.photo-refiner",
                  "size_bytes": {}, "sha256": "{}", "platforms": ["windows-x64"],
                  "depends_on": ["model.photo-base"], "evidence": "тест PHOTO.2"}}
            ]}},
            {{"id": "ais.audio.ui-fixture", "function": "Audio", "version": "1.0.0",
              "name": "Аудио-фикстура", "requires": [], "evidence": "тест PHOTO.2",
              "status": "verified-before", "components": [
                {{"id": "model.audio-extra", "name": "Аудио-модель", "type": "model",
                  "version": "1.0", "license": "MIT", "source": "unknown",
                  "size_bytes": 5, "sha256": "unknown", "platforms": ["windows-x64"],
                  "depends_on": [], "evidence": "тест PHOTO.2"}}
            ]}}
        ]}}"#,
        IMAGE_BASE.len(),
        BASE_SHA,
        IMAGE_REFINER.len(),
        REF_SHA,
    )
}

/// Свежий временный корень прогона (идиома тестов репозитория: `temp_dir` +
/// нанosekунды + тег; личные пути в коде запрещены — vendor-gate) + фикстура:
/// settings.json (`AiRoot`), recipes.json, каталог `<data>\catalog.json`,
/// локальный источник `source\` с файлами компонентов.
fn photo_root(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!("studio-ui-photo2-{nanos}-{tag}"));
    std::fs::create_dir_all(root.join("data")).expect("временный каталог создаётся");
    std::fs::create_dir_all(root.join("source")).expect("каталог источника");
    std::fs::write(
        root.join("settings.json"),
        serde_json::to_string(&serde_json::json!({ "AiRoot": root.to_string_lossy() }))
            .expect("json"),
    )
    .expect("settings.json");
    std::fs::write(root.join("data").join("recipes.json"), RECIPES).expect("recipes.json");
    std::fs::write(
        root.join("data").join("catalog.json"),
        fixture_catalog_text(),
    )
    .expect("каталог фикстуры");
    std::fs::write(root.join("source").join("model.photo-base"), IMAGE_BASE).expect("образ основы");
    std::fs::write(
        root.join("source").join("model.photo-refiner"),
        IMAGE_REFINER,
    )
    .expect("образ(details)");
    root
}

#[gpui_kit::test]
fn first_bind_opens_photo_catalog_in_the_same_window(cx: &mut TestAppContext) {
    for custom in [false, true] {
        let root = photo_root("first-bind");
        let target = if custom {
            root.clone()
        } else {
            root.join("clean")
        };
        let gate = studio_api::read::open_app(&root.join("fresh-settings.json"));
        let handle = open_photo_window(cx, gate, 1280., 3000., &mut None);
        let _ = cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            window.click("storage-path-input", cx);
            window.input(target.to_string_lossy().as_ref(), cx);
            window.click("storage-bind", cx);
            window.render_frame(cx);
            window.click("storage-skip", cx);
            window.render_frame(cx);
            assert!(
                !window.find_all("photo-kit-0").is_empty(),
                "custom={custom}"
            );
            assert_eq!(window.find_all("photo-kit-1").is_empty(), custom);
            window.click("photo-show-plan", cx);
            window.render_frame(cx);
            assert_eq!(window.find_all("photo-unpack-required").is_empty(), custom);
            let plan = window
                .find("photo-plan")
                .label()
                .unwrap_or_default()
                .to_string();
            let id = if custom {
                "ais.photo.ui-fixture"
            } else {
                "ais.photo.flux2-klein"
            };
            assert!(plan.contains(id), "{plan}");
        });
        assert!(!target.join("AIS").exists());
        if !custom {
            assert!(!target.join("data").exists());
        }
    }
}

#[gpui_kit::test]
fn changed_catalog_invalidates_photo_confirmation(cx: &mut TestAppContext) {
    let root = photo_root("stale");
    let handle = open_photo_window(cx, photo_facade(&root), 1280., 3000., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        assert!(!window.find_all("photo-plan").is_empty());
        window.click("photo-source-input", cx);
        window.input(root.join("source").to_string_lossy().as_ref(), cx);
        std::fs::write(root.join("data/catalog.json"), "invalid").expect("changed");
        window.click("photo-install", cx);
        window.render_frame(cx);
        assert!(window.find_all("photo-plan").is_empty());
        assert!(!root.join("AIS").exists());
        assert!(!root.join("data/partial").exists());
        assert_ne!(
            window
                .find("photo-status")
                .label()
                .unwrap_or_default()
                .len(),
            0
        );
    });
}

fn photo_facade(root: &Path) -> Arc<ReadFacade> {
    studio_api::read::open_app(&root.join("settings.json"))
}

/// Окно с фасадом и заданной геометрией + захват сущности Shell (прецедент
/// `open_storage_window`: тема через сущность).
fn open_photo_window(
    cx: &mut TestAppContext,
    facade: Arc<ReadFacade>,
    width: f32,
    height: f32,
    shell_out: &mut Option<gpui_kit::Entity<Shell>>,
) -> gpui_kit::AnyWindowHandle {
    cx.update(gpui_kit::init);
    let handle = cx.update(|cx| {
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
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        if !window.find_all("create-models").is_empty() {
            window.click("create-models", cx);
            window.render_frame(cx);
        }
    })
    .unwrap();
    handle
}

/// Геометрия и темы: панель на 375 / 768 / 1280 px и в обеих темах — контролы
/// видимы, геометрия ненулевая (прецедент `storage_gate_widths_and_themes`).
#[gpui_kit::test]
fn photo_panel_widths_and_themes(cx: &mut TestAppContext) {
    for width in [375_f32, 768., 1280.] {
        let root = photo_root(&format!("width-{width}"));
        let facade = photo_facade(&root);
        let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
        let handle = open_photo_window(cx, facade, width, 3000., &mut shell_entity);
        let _ = cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                !window.find_all("photo-install-panel").is_empty(),
                "панель установки фото на {width} px"
            );
            for id in [
                "photo-kit-0",
                "photo-source-input",
                "photo-show-plan",
                "photo-install",
            ] {
                let bounds = window.find(id).bounds();
                assert!(
                    bounds.size.width > px(0.),
                    "{id} на {width} px имеет геометрию: {bounds:?}"
                );
            }
        });
        // Обе темы: тёмная (дефолт) и светлая — панель на месте.
        let shell = shell_entity.expect("Shell создан");
        cx.update(|cx| shell.update(cx, |shell, _| shell.set_theme(studio_theme::Theme::Light)));
        let _ = cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                !window.find_all("photo-install-panel").is_empty(),
                "панель на {width} px, светлая тема"
            );
        });
    }
}

/// Клавиатура (прецеденты R2.3/R2.4): Tab-цепочка панели — ввод пути →
/// «Показать состав» → «Установить»; активация Enter/Space — у кнопок.
#[gpui_kit::test]
fn photo_panel_tab_chain(cx: &mut TestAppContext) {
    let root = photo_root("tab-chain");
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-source-input", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("photo-source-input").focused(),
            Some(true),
            "клик ставит фокус на ввод пути источника"
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("photo-show-plan").focused(),
            Some(true),
            "первый Tab — «Показать состав»"
        );
        window.press("tab", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("photo-install").focused(),
            Some(true),
            "второй Tab — «Установить»"
        );
    });
}

/// Состав и объём честно: имя/тип/версия/размер/хеш по компоненту; итог —
/// сумма (размеры известны); куда — раскладка `AiRoot`; неизвестного нет.
#[gpui_kit::test]
fn photo_show_plan_lists_composition_and_size(cx: &mut TestAppContext) {
    let root = photo_root("composition");
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // До подтверждения — состава нет; «Установить» без состава не запускает.
        assert!(
            window.find_all("photo-plan").is_empty(),
            "до «Показать состав» плана нет"
        );
        window.click("photo-install", cx);
        window.render_frame(cx);
        let status = window
            .find("photo-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            status.contains("Сначала «Показать состав»"),
            "явное подтверждение: {status}"
        );
        assert!(
            !root.join("AIS").join("models").exists(),
            "без состава и подтверждения записей нет"
        );
        // Состав: клик по полю источника (путь вводится позже — для состава не нужен).
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        assert!(!window.find_all("photo-plan").is_empty(), "состав показан");
        let plan_label = window
            .find("photo-plan")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            plan_label.contains("ais.photo.ui-fixture"),
            "комплект в заголовке: {plan_label}"
        );
        let row0 = window
            .find("photo-plan-row-0")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(row0.contains("Модель основы"), "{row0}");
        assert!(row0.contains("модель"), "{row0}");
        assert!(row0.contains("1.0"), "{row0}");
        assert!(
            row0.contains(&format!("{} байт", IMAGE_BASE.len())),
            "размер честно из каталога: {row0}"
        );
        assert!(row0.contains("sha256:"), "хеш известен: {row0}");
        // Третей строки нет: в план фото ONLY два компонента (аудио — не фото).
        assert!(
            window.try_find("photo-plan-row-2").is_none(),
            "состав = только зависимости фото (2 компонента)"
        );
        let total = window
            .find("photo-plan-total")
            .label()
            .unwrap_or_default()
            .to_string();
        assert_eq!(
            total,
            format!("Итого: {} байт", IMAGE_BASE.len() + IMAGE_REFINER.len()),
            "итог — сумма известных размеров"
        );
        let targets = window
            .find("photo-targets")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            targets.contains("models"),
            "куда: раскладка AiRoot: {targets}"
        );
    });
}

/// Реальный каталог: хеши/размеры Z-Image Turbo неизвестны — панель показывает
/// «хеш не проверен: неизвестен» / «размер неизвестен» / «Итог неизвестен»
/// (решение conductora'а PHOTO.2); установка движка — честный Failed
/// (распаковка 4.6 отложена), комплект останавливается, модели не ставятся.
#[gpui_kit::test]
fn photo_real_catalog_unverified_hash_and_engine_failure(cx: &mut TestAppContext) {
    let root = photo_root("real-catalog");
    // Реальный каталог (чтение) в AiRoot фикстуры; источник — engine.comfyui.
    let real = std::fs::read_to_string(real_catalog_path()).expect("реальный каталог читается");
    std::fs::write(root.join("data").join("catalog.json"), &real).expect("каталог");
    std::fs::write(
        root.join("source").join("engine.comfyui"),
        b"engine-fixture",
    )
    .expect("исходник движка");
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Два фото-комплекта реального каталога — оба чипа на месте.
        assert!(
            !window.find_all("photo-kit-0").is_empty()
                && !window.find_all("photo-kit-1").is_empty(),
            "чипы фото-комплектов"
        );
        window.click("photo-kit-1", cx);
        window.render_frame(cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        let row0 = window
            .find("photo-plan-row-0")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            row0.contains("хеш не проверен: неизвестен"),
            "честный флаг неизвестного хеша: {row0}"
        );
        assert!(row0.contains("размер неизвестен"), "{row0}");
        let total = window
            .find("photo-plan-total")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            total.contains("Итог неизвестен"),
            "частичная сумма не заявляется: {total}"
        );
        // Установка: engine.comfyui — первый компонент; размещение типа движок
        // не определено (4.6) — честный Failed, остаток плана не начинается.
        window.click("photo-source-input", cx);
        window.input(root.join("source").to_string_lossy().as_ref(), cx);
        window.click("photo-install", cx);
        window.render_frame(cx);
        let status = window
            .find("photo-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(status.contains("провал компонента"), "{status}");
        assert!(status.contains("engine.comfyui"), "{status}");
        assert!(status.contains("Engine"), "тип честно: {status}");
        assert!(status.contains("4.6"), "причина — тикет 4.6: {status}");
    });
    // Модели не установлены (комплект остановлен на движке).
    assert!(
        !root
            .join("AIS")
            .join("models")
            .join("model.z-image-turbo-6b")
            .exists(),
        "модели не ставятся после провала движка"
    );
}

/// Приёмка ПОСЛЕ ПЕРЕЗАПУСКА: установка через пайплайн (локальный источник,
/// образ — фикстура) → «перезапуск» (свежий Shell/состояние с диска) → образ
/// получить можно (зависимости разрешены → `AlreadyInstalled` → файл на месте,
/// повтор без дублей) → НЕТ аудио/видео/LLM сверх выбранной связки.
#[allow(clippy::too_many_lines)]
// приёмка целиком: запуск → перезапуск → инварианты диска.
#[gpui_kit::test]
fn photo_install_then_restart_already_installed_no_extras(cx: &mut TestAppContext) {
    let root = photo_root("restart");
    // Запуск 1: установка через пайплайн (явное подтверждение).
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-source-input", cx);
        window.input(root.join("source").to_string_lossy().as_ref(), cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        assert!(!window.find_all("photo-plan").is_empty(), "состав показан");
        window.click("photo-install", cx);
        window.render_frame(cx);
        let status = window
            .find("photo-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(status.contains("установка завершена"), "{status}");
        assert!(
            status.contains("model.photo-base — установлен"),
            "образ основы установлен: {status}"
        );
        assert!(
            status.contains("model.photo-refiner — установлен"),
            "образ(details) установлен: {status}"
        );
        // Прогресс хука `on_chunk`: значение дошло до состояния панели (> 0).
        let progress = window
            .find("photo-progress")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            progress.contains("Выбрано из источника:"),
            "прогресс хука: {progress}"
        );
        let bytes: u64 = progress
            .split_whitespace()
            .nth(3)
            .expect("число байт в тексте прогресса")
            .parse()
            .expect("число");
        assert!(bytes > 0, "хук on_chunk вызывался: {progress}");
    });
    // Образ на месте (через пайплайн: проверка + атомарное размещение).
    assert_eq!(
        std::fs::read(root.join("AIS").join("models").join("model.photo-base"))
            .expect("образ основы на месте"),
        IMAGE_BASE
    );
    assert_eq!(
        std::fs::read(root.join("AIS").join("models").join("model.photo-refiner"))
            .expect("образ(details) на месте"),
        IMAGE_REFINER
    );

    // «Перезапуск»: свежий Shell/состояние с диска (новый фасад — тот же
    // settings.json; каталог и источник — с диска).
    let facade2 = photo_facade(&root);
    let mut shell2: Option<gpui_kit::Entity<Shell>> = None;
    let handle2 = open_photo_window(cx, facade2, 1280., 3000., &mut shell2);
    let _ = cx.update_window(handle2, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-source-input", cx);
        window.input(root.join("source").to_string_lossy().as_ref(), cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        window.click("photo-install", cx);
        window.render_frame(cx);
        let status = window
            .find("photo-status")
            .label()
            .unwrap_or_default()
            .to_string();
        // Образ получить можно: пайплайн разрешает зависимости → AlreadyInstalled.
        assert!(status.contains("установка завершена"), "{status}");
        assert!(
            status.contains("model.photo-base — уже установлен: повтор без дублей"),
            "идемпотентность основы: {status}"
        );
        assert!(
            status.contains("model.photo-refiner — уже установлен: повтор без дублей"),
            "идемпотентность(details): {status}"
        );
    });
    // Повтор без дублей: в целевом каталоге ровно два файла (плана), содержимое
    // не изменилось; частичные файлы убраны (журнал installers-clean честен).
    let models = root.join("AIS").join("models");
    let entries: Vec<String> = std::fs::read_dir(&models)
        .expect("каталог целей")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries.len(), 2, "повтор без дублей: {entries:?}");
    assert_eq!(
        std::fs::read(models.join("model.photo-base")).expect("образ"),
        IMAGE_BASE,
        "содержимое не изменилось"
    );
    // Повторная выборка НЕ нужна (решение conductora'а: ранняя проверка цели —
    // содержимое сверяется с хешем каталога, выборка не выполняется): partial'ов
    // нет, удалять нечего — записи в журнале нет (Absent — не ошибка, чистка
    // не требовалась), журнал не создаётся.
    assert!(
        !root.join("data").join("installers-clean.log").exists(),
        "идемпотентный повтор не удалял ничего — журнал не создаётся"
    );
    // Частичных файлов не осталось (выборка при повторе не выполнялась).
    let partial: Vec<String> = std::fs::read_dir(root.join("data").join("partial"))
        .expect("каталог partial")
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(partial.is_empty(), "частичных файлов нет: {partial:?}");

    // Подтверждение ОТСУТСТВИЯ аудио/видео/LLM сверх выбранной связки:
    // в плане нет таких компонентов (2 строки — модели), на диске ничего
    // лишнего не установлено и не скачано.
    assert!(
        !root
            .join("AIS")
            .join("models")
            .join("model.audio-extra")
            .exists(),
        "аудио-модель связки фото не требуется"
    );
    assert!(
        !root.join("AIS").join("plugins").exists(),
        "плагины не устанавливались (их нет в плане)"
    );
    for name in [
        "model.audio-extra",
        "video.ltx",
        "llm.gemma",
        "engine.comfyui",
    ] {
        assert!(
            !models.join(name).exists(),
            "{name}: не установлено (вне связки фото)"
        );
    }
}

/// Провал выборки — честный Failed: источник пуст (файлов компонентов нет) —
/// ретраи исчерпаны, причина дословно, записей размещения нет, падение нет.
#[gpui_kit::test]
fn photo_install_missing_source_honest_failed(cx: &mut TestAppContext) {
    let root = photo_root("missing-source");
    std::fs::remove_file(root.join("source").join("model.photo-base")).expect("убран образ");
    std::fs::remove_file(root.join("source").join("model.photo-refiner")).expect("убран details");
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-source-input", cx);
        window.input(root.join("source").to_string_lossy().as_ref(), cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        window.click("photo-install", cx);
        window.render_frame(cx);
        let status = window
            .find("photo-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(status.contains("провал компонента"), "{status}");
        assert!(status.contains("источник"), "причина — источник: {status}");
        assert!(status.contains("ретраи исчерпаны: 3"), "{status}");
    });
    assert!(
        !root.join("AIS").join("models").exists(),
        "при провале выборки размещения нет"
    );
}

/// Инфраструктурная ошибка размещения (каталог целей заблокирован файлом) —
/// честная ошибка пользователю дословно, падение нет (решение conductora'а:
/// `PlaceError` UI обрабатывает корректно; `Move` — та же ветка `InstallError::Place`).
#[gpui_kit::test]
fn photo_install_place_error_verbatim(cx: &mut TestAppContext) {
    let root = photo_root("place-error");
    // Каталог целей занят файлом — create_dir_all провалится (PlaceError::CreateDir).
    std::fs::create_dir_all(root.join("AIS")).expect("AIS");
    std::fs::write(root.join("AIS").join("models"), "не каталог".as_bytes()).expect("blocker");
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-source-input", cx);
        window.input(root.join("source").to_string_lossy().as_ref(), cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        window.click("photo-install", cx);
        window.render_frame(cx);
        let status = window
            .find("photo-status")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            status.contains("размещение компонента не удалось"),
            "честная ошибка размещения: {status}"
        );
        assert!(
            status.contains("целевой каталог"),
            "причина дословно: {status}"
        );
    });
}

/// Первый комплект показывает закреплённый объём и блокировку распаковки.
/// Переключение чипа сбрасывает состав предыдущего комплекта.
#[gpui_kit::test]
fn photo_kit_switch_resets_plan(cx: &mut TestAppContext) {
    let root = photo_root("kit-switch");
    let real = std::fs::read_to_string(real_catalog_path()).expect("реальный каталог");
    std::fs::write(root.join("data").join("catalog.json"), &real).expect("каталог");
    let facade = photo_facade(&root);
    let mut shell_entity: Option<gpui_kit::Entity<Shell>> = None;
    let handle = open_photo_window(cx, facade, 1280., 3000., &mut shell_entity);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        let first = window
            .find("photo-plan")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            first.contains("ais.photo.flux2-klein"),
            "первый комплект: {first}"
        );
        let total = window
            .find("photo-plan-total")
            .label()
            .unwrap_or_default()
            .to_string();
        assert_eq!(total, "Итого: 18057503560 байт");
        let unpack = window
            .find("photo-unpack-required")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(unpack.contains("ComfyUI 0.37.0 portable (Windows NVIDIA)"));
        // Переключение на второй комплект: план сброшен (состава больше нет).
        window.click("photo-kit-1", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("photo-plan").is_empty(),
            "состав сброшен при смене комплекта"
        );
        window.click("photo-show-plan", cx);
        window.render_frame(cx);
        let second = window
            .find("photo-plan")
            .label()
            .unwrap_or_default()
            .to_string();
        assert!(
            second.contains("ais.photo.z-image-turbo"),
            "второй комплект: {second}"
        );
    });
}

#[gpui_kit::test]
fn own_photo_inputs_and_confirmation_are_separate(cx: &mut TestAppContext) {
    for width in [375., 768., 1280.] {
        let root = photo_root("own-photo");
        let facade = photo_facade(&root);
        let mut entity = None;
        let handle = open_photo_window(cx, facade, width, 3200., &mut entity);
        let shell = entity.unwrap();
        for theme in [studio_theme::Theme::Dark, studio_theme::Theme::Light] {
            cx.update(|cx| shell.update(cx, |v, _| v.set_theme(theme)));
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                window.click("custom-photo-toggle", cx);
                window.render_frame(cx);
                for id in [
                    "custom-photo-model",
                    "custom-photo-workflow",
                    "choose-model",
                    "choose-workflow",
                    "photo-license-0",
                    "photo-license-3",
                    "photo-license-4",
                    "custom-photo-check",
                    "custom-photo-rollback",
                ] {
                    let bounds = window.find(id).bounds();
                    assert!(
                        bounds.size.width > px(0.)
                            && bounds.origin.x >= px(0.)
                            && bounds.origin.x + bounds.size.width <= px(width + 1.),
                        "{id} {width} {bounds:?}"
                    );
                }
                assert!(window.find_all("custom-photo-apply").is_empty());
                window.click("custom-photo-check", cx);
                window.render_frame(cx);
                assert!(
                    window
                        .find("custom-photo-status")
                        .label()
                        .unwrap_or_default()
                        .contains("Выберите")
                );
                window.click("custom-photo-rollback", cx);
                window.render_frame(cx);
                assert!(!window.find_all("custom-photo-undo-confirm").is_empty());
                window.click("custom-photo-cancel", cx);
                window.render_frame(cx);
                assert!(window.find_all("custom-photo-undo-confirm").is_empty());
                window.click("custom-photo-toggle", cx);
                window.render_frame(cx);
            })
            .unwrap();
        }
        assert!(!root.join("data/custom-photo").exists());
    }
}

// ─── CUSTOM: графическое подключение своей пары (находки ревью #3/#4/#6/#7) ───
//
// Идиома та же: реальный временный AiRoot, моков нет. Фикстура модели —
// минимальный валидный checkpoint SD (опорные тензоры, F16, нулевой payload —
// структуру проверяет studio-api::custom_photo::checkpoint). Фоновые задачи
// run_photo двигает `cx.run_until_parked()` ВНЕ closure `update_window`
// (он принадлежит TestAppContext), поэтому сценарий разрезан на вызовы
// update_window с прокачкой экзекьютора между ними. Двойное нажатие под busy
// защищено флагом busy и скрытием ряда действий — в UI элемент недоступен,
// поэтому проверяется отсутствие кнопки, а не повторный вызов.

/// Стандартный граф `ComfyUI` API — тот же исходник, что `DEFAULT_GRAPH` API.
const STANDARD_GRAPH: &str = include_str!("../../studio-api/src/custom_photo/standard.json");

/// Фикстура минимального валидного checkpoint SD: 5 опорных тензоров, F16,
/// нулевой payload (идиома studio-api `custom_photo/tests.rs`).
fn custom_model_bytes() -> Vec<u8> {
    let mut header = serde_json::json!({});
    let mut offset = 0usize;
    for (key, shape) in [
        (
            "model.diffusion_model.input_blocks.0.0.weight",
            vec![320, 4, 3, 3],
        ),
        ("model.diffusion_model.out.2.weight", vec![4, 320, 3, 3]),
        (
            "first_stage_model.decoder.conv_in.weight",
            vec![512, 4, 3, 3],
        ),
        (
            "first_stage_model.decoder.conv_out.weight",
            vec![3, 128, 3, 3],
        ),
        (
            "cond_stage_model.transformer.text_model.final_layer_norm.weight",
            vec![768],
        ),
    ] {
        let end = offset + shape.iter().product::<usize>() * 2;
        header[key] =
            serde_json::json!({"dtype": "F16", "shape": shape, "data_offsets": [offset, end]});
        offset = end;
    }
    let mut bytes = header.to_string().into_bytes();
    bytes.resize(bytes.len().next_multiple_of(8), b' ');
    let mut file = (bytes.len() as u64).to_le_bytes().to_vec();
    file.extend(bytes);
    file.resize(file.len() + offset, 0);
    file
}

/// Дословный статус панели своей модели (находка #6: точные сообщения).
fn custom_status(window: &impl TestWindowExt) -> String {
    window
        .find("custom-photo-status")
        .label()
        .unwrap_or_default()
        .to_string()
}

/// Пары из index.json хранилища (дословный ключ не нужен — сравнение полей).
fn custom_pairs(root: &Path) -> Vec<serde_json::Value> {
    let path = root.join("data").join("custom-photo").join("index.json");
    let text = std::fs::read_to_string(&path).expect("index.json");
    let value: serde_json::Value = serde_json::from_str(&text).expect("валидный JSON");
    value["pairs"].as_array().expect("пары").clone()
}

/// Проверка и подключение первой пары: дословные сообщения, aria чипа
/// лицензии, видимость полей под busy, файл на месте, оригинал цел.
#[gpui_kit::test]
fn custom_photo_check_apply_flow(cx: &mut TestAppContext) {
    let root = photo_root("custom-flow");
    let model = root.join("мой файл.safetensors");
    std::fs::write(&model, custom_model_bytes()).expect("модель-фикстура");
    let graph_path = root.join("граф.json");
    std::fs::write(&graph_path, STANDARD_GRAPH).expect("граф-фикстура");
    let before = std::fs::read(&model).expect("исходная модель");
    let handle = open_photo_window(cx, photo_facade(&root), 1280., 3200., &mut None);
    // 1. Пустая проверка и проверка без лицензии — дословно (находка #6).
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("custom-photo-toggle", cx);
        window.render_frame(cx);
        window.click("custom-photo-check", cx);
        window.render_frame(cx);
        assert_eq!(custom_status(window), "Выберите модель или граф.");
        window.click("custom-photo-model", cx);
        window.input(model.to_string_lossy().as_ref(), cx);
        window.render_frame(cx);
        window.click("custom-photo-check", cx);
        window.render_frame(cx);
        assert_eq!(custom_status(window), "Выберите лицензию модели.");
        // Чип лицензии: aria «Лицензия: MIT» (находка #3).
        window.click("photo-license-0", cx);
        window.render_frame(cx);
        assert!(
            window
                .find("photo-license-0")
                .label()
                .unwrap_or_default()
                .to_string()
                .contains("Лицензия: MIT"),
            "aria-имя чипа лицензии"
        );
        // 2. Проверка: поля видны и под busy (находка #7), ряд действий скрыт.
        window.click("custom-photo-check", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("custom-photo-model").is_empty(),
            "поля видны во время проверки"
        );
        assert!(
            window.find_all("custom-photo-check").is_empty(),
            "ряд действий скрыт под busy"
        );
    });
    cx.run_until_parked();
    // 3. Проверка завершена: «Проверено» + «Подключить».
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Проверено"),
            "проверка завершена: {}",
            custom_status(window)
        );
        assert!(
            !window.find_all("custom-photo-apply").is_empty(),
            "«Подключить» появилось"
        );
        window.click("custom-photo-apply", cx);
    });
    cx.run_until_parked();
    // 4. Подключено: файл на месте, оригинал не тронут.
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Выбор сохранён"),
            "пара подключена: {}",
            custom_status(window)
        );
    });
    let checkpoints = root
        .join("ComfyUI")
        .join("ComfyUI")
        .join("models")
        .join("checkpoints");
    let installed: Vec<String> = std::fs::read_dir(&checkpoints)
        .expect("checkpoints создан")
        .map(|e| {
            e.expect("запись")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(installed.len(), 1, "один файл модели: {installed:?}");
    assert!(
        installed[0].starts_with("ais-") && installed[0].ends_with(".safetensors"),
        "имя из хеша: {}",
        installed[0]
    );
    assert_eq!(
        std::fs::read(&model).expect("модель"),
        before,
        "оригинал не тронут"
    );
    assert_eq!(
        std::fs::read_to_string(&graph_path).expect("граф"),
        STANDARD_GRAPH,
        "граф-оригинал не тронут"
    );
}

/// Откат: без прежней пары — дословный отказ; после второй пары — обмен на
/// диске, оригиналы целы (находка #6: полный цикл Check→Apply→Undo).
#[gpui_kit::test]
fn custom_photo_undo_flow(cx: &mut TestAppContext) {
    let root = photo_root("custom-undo");
    let model = root.join("модель.safetensors");
    std::fs::write(&model, custom_model_bytes()).expect("модель-фикстура");
    let graph_path = root.join("граф.json");
    std::fs::write(&graph_path, STANDARD_GRAPH).expect("граф-фикстура");
    let before = std::fs::read(&model).expect("исходная модель");
    let handle = open_photo_window(cx, photo_facade(&root), 1280., 3200., &mut None);
    // Пара 1: проверка + подключение.
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("custom-photo-toggle", cx);
        window.click("custom-photo-model", cx);
        window.input(model.to_string_lossy().as_ref(), cx);
        window.click("photo-license-0", cx);
        window.render_frame(cx);
        window.click("custom-photo-check", cx);
    });
    cx.run_until_parked();
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Проверено"),
            "{}",
            custom_status(window)
        );
        window.click("custom-photo-apply", cx);
    });
    cx.run_until_parked();
    // Откат без прежней пары — дословный отказ.
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("custom-photo-rollback", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("custom-photo-undo-confirm").is_empty(),
            "подтверждение отката"
        );
        window.click("custom-photo-undo-confirm", cx);
    });
    cx.run_until_parked();
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Нет предыдущей пары."),
            "отказ дословен: {}",
            custom_status(window)
        );
    });
    // Пара 2: изменённый граф → проверка + подключение.
    let mut wf: serde_json::Value = serde_json::from_str(STANDARD_GRAPH).expect("граф");
    wf["3"]["inputs"]["steps"] = serde_json::json!(22);
    std::fs::write(&graph_path, wf.to_string()).expect("изменённый граф");
    let _ = cx.update_window(handle, |_, window, cx| {
        window.click("custom-photo-workflow", cx);
        window.input(graph_path.to_string_lossy().as_ref(), cx);
        window.render_frame(cx);
        window.click("custom-photo-check", cx);
    });
    cx.run_until_parked();
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Проверено"),
            "{}",
            custom_status(window)
        );
        window.click("custom-photo-apply", cx);
    });
    cx.run_until_parked();
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Выбор сохранён"),
            "{}",
            custom_status(window)
        );
    });
    let pairs = custom_pairs(&root);
    assert_eq!(pairs.len(), 2, "две пары: {pairs:?}");
    // Откат: первая пара снова активна (обмен на диске).
    let _ = cx.update_window(handle, |_, window, cx| {
        window.click("custom-photo-rollback", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("custom-photo-undo-confirm").is_empty(),
            "подтверждение отката"
        );
        window.click("custom-photo-undo-confirm", cx);
    });
    cx.run_until_parked();
    let pairs2 = custom_pairs(&root);
    assert_eq!(pairs2[0], pairs[1], "откат вернул первую пару");
    assert_eq!(pairs2[1], pairs[0], "вторая пара ушла в историю");
    assert_eq!(
        std::fs::read(&model).expect("модель"),
        before,
        "оригинал не тронут после отката"
    );
    assert_eq!(
        std::fs::read_to_string(&graph_path).expect("граф"),
        wf.to_string(),
        "граф-оригинал не тронут"
    );
}

/// Esc отменяет подтверждение отката (находка #4); смена поля после
/// проверки сбрасывает «Подключить» (guard черновика — находка #7).
#[gpui_kit::test]
fn custom_photo_esc_cancels_and_field_change_invalidates(cx: &mut TestAppContext) {
    let root = photo_root("custom-esc");
    let model = root.join("модель.safetensors");
    std::fs::write(&model, custom_model_bytes()).expect("модель-фикстура");
    let facade = photo_facade(&root);
    let handle = open_photo_window(cx, facade, 1280., 3200., &mut None);
    // Подтверждение отката отменяется Esc (прецедент storage/interview).
    // Возврат фокуса — в обработчике кнопки, которая исчезает из дерева:
    // иначе gpui не диспатчит клавиши (путь фокуса пуст).
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("custom-photo-toggle", cx);
        window.render_frame(cx);
        window.click("custom-photo-rollback", cx);
        window.render_frame(cx);
        assert!(
            !window.find_all("custom-photo-undo-confirm").is_empty(),
            "подтверждение показано"
        );
        window.press("escape", cx);
        window.render_frame(cx);
        assert!(
            window.find_all("custom-photo-undo-confirm").is_empty(),
            "Esc отменил подтверждение"
        );
        assert!(
            !window.find_all("custom-photo-check").is_empty(),
            "ряд действий вернулся"
        );
    });
    // Проверка → «Подключить» → смена поля → подтверждение сброшено.
    let _ = cx.update_window(handle, |_, window, cx| {
        window.click("custom-photo-model", cx);
        window.input(model.to_string_lossy().as_ref(), cx);
        window.render_frame(cx);
        window.click("photo-license-0", cx);
        window.render_frame(cx);
        window.click("custom-photo-check", cx);
    });
    cx.run_until_parked();
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            custom_status(window).contains("Проверено"),
            "проверка: {}",
            custom_status(window)
        );
        assert!(
            !window.find_all("custom-photo-apply").is_empty(),
            "«Подключить» после проверки"
        );
        window.click("custom-photo-model", cx);
        assert_eq!(
            window.find("custom-photo-model").focused(),
            Some(true),
            "клик по полю модели ставит фокус"
        );
        window.input(" (правка)", cx);
        window.render_frame(cx);
    });
    // InputEvent::Change доставляется подписчику в конце шага апдейта —
    // сброс виден после дренажа исполнителя (в живом приложении исполнитель
    // идёт между кадрами, задержка пользователю невидима).
    cx.run_until_parked();
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.find_all("custom-photo-apply").is_empty(),
            "смена поля сбросила подтверждение"
        );
        assert!(
            !window.find_all("custom-photo-check").is_empty(),
            "вернулись «Проверить»/«Прежняя пара»"
        );
    });
}

/// Tab-цепочка панели: поле модели → кнопки выбора → чипы лицензии →
/// «Проверить» → «Прежняя пара» (прецедент `photo_panel_tab_chain`).
#[gpui_kit::test]
fn custom_photo_tab_chain(cx: &mut TestAppContext) {
    let root = photo_root("custom-tab");
    let facade = photo_facade(&root);
    let handle = open_photo_window(cx, facade, 1280., 3200., &mut None);
    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("custom-photo-toggle", cx);
        window.render_frame(cx);
        // Старт с поля модели (клик ставит фокус), дальше Tab по порядку рендера.
        window.click("custom-photo-model", cx);
        window.render_frame(cx);
        for id in [
            "choose-model",
            "custom-photo-workflow",
            "choose-workflow",
            "photo-license-0",
            "photo-license-1",
            "photo-license-2",
            "photo-license-3",
            "photo-license-4",
            "custom-photo-check",
            "custom-photo-rollback",
        ] {
            window.press("tab", cx);
            window.render_frame(cx);
            assert_eq!(window.find(id).focused(), Some(true), "Tab → {id}");
        }
    });
}
