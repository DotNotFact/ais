//! Showcase всех 17 шаблонов — headless-рендер: каждый шаблон → тест,
//! утверждающий метрики/структуру (C.7 `DoD` фазы 5, `RUST-STUDIO-ПРОМПТ.md:610`:
//! «showcase всех 17 шаблонов готов; ui-qa прошёл showcase»).
//!
//! Форма выбрана headless-тестами (не bin-пример, не живое окно):
//! 1) gpui не подключён на уровне workspace — рисующий бинарь невозможен;
//! 2) тесты машинопроверяемы (мутационный принцип: сломал токен — тест
//!    краснеет) и живут в том же гейте, что и остальная библиотека;
//! 3) формат «шаблон → resolved-блок из токенов» — ровно то, что ui-qa
//!    будет сверять с вычисленными стилями phase 6 (`<design_system>` §7,
//!    `RUST-STUDIO-ПРОМПТ.md:223`);
//! 4) живое окно (375/768/1280 × dark/light) подключит тимлид с phase 6 —
//!    там пиксельный кот и bezel-switch получают визуальные снимки.
//!
//! Данные примеров — только из спецификации (`Котик.txt:60`,
//! `RUST-STUDIO-ПРОМПТ.md:188`); выдуманных чисел нет.

use studio_theme::color::Color;
use studio_theme::dither;
use studio_theme::templates::{
    Button, Card, DestructiveConfirm, DialogList, EmptyState, ErrorCard, Navigation, PanelBezel,
    PillSwitch, ProgressBar, QueueItem, QueueReadout, Readout, ReadoutKind, RecipeCard,
    ResolvedBlock, Skeleton, Template, TemplateKey, Toast, Tooltip,
};
use studio_theme::tokens::{
    ACCENT, Cursor, DitherUse, LEGAL_TOKEN_COLORS, OUTLINE_PX, Palette, Radius, SPACING_STEPS_PX,
    Status, TYPE_SCALE_PX, Theme, UiScale, legal_check,
};

// ---------------------------------------------------------------------------
// Примеры шаблонов (данные — из спецификации)
// ---------------------------------------------------------------------------

/// Экземпляр каждого шаблона с данными из спецификации.
const fn sample(key: TemplateKey) -> Template {
    match key {
        TemplateKey::PanelBezel => Template::PanelBezel(PanelBezel),
        TemplateKey::Card => Template::Card(Card),
        TemplateKey::Button => Template::Button(Button),
        TemplateKey::PillSwitch => Template::PillSwitch(PillSwitch),
        TemplateKey::Readout => Template::Readout(Readout {
            kind: ReadoutKind::Clock,
        }),
        TemplateKey::QueueItem => Template::QueueItem(QueueItem {
            status: Status::Generating,
        }),
        TemplateKey::ProgressBar => Template::ProgressBar(ProgressBar),
        TemplateKey::DialogList => Template::DialogList(DialogList),
        TemplateKey::EmptyState => Template::EmptyState(EmptyState),
        TemplateKey::ErrorCard => Template::ErrorCard(ErrorCard),
        TemplateKey::Tooltip => Template::Tooltip(Tooltip { delay_ms: 240 }),
        TemplateKey::Toast => Template::Toast(Toast {
            auto_hide: true,
            action_button: true,
        }),
        TemplateKey::Skeleton => Template::Skeleton(Skeleton),
        TemplateKey::DestructiveConfirm => Template::DestructiveConfirm(DestructiveConfirm),
        TemplateKey::RecipeCard => Template::RecipeCard(RecipeCard),
        TemplateKey::Navigation => Template::Navigation(Navigation),
        TemplateKey::QueueReadout => Template::QueueReadout(QueueReadout),
    }
}

/// Общие утверждения к любому resolved-блоку (метрики — только из токенов).
fn assert_common(block: &ResolvedBlock) {
    let palette = Palette::for_theme(block.theme);
    // Граница: 1-px обводка, цвет — palette.line (ПРОМПТ:179).
    assert_eq!(block.border_px, OUTLINE_PX);
    assert_eq!(block.border, palette.line);
    // D1 заменил лимит 4 px. Проверяем привязку всех шаблонов к шкале.
    let expected = match block.key {
        TemplateKey::PillSwitch => [16, 16, 16],
        TemplateKey::ProgressBar => [2, 2, 3],
        TemplateKey::Readout
        | TemplateKey::QueueReadout
        | TemplateKey::Tooltip
        | TemplateKey::Skeleton => [4, 5, 6],
        TemplateKey::DialogList | TemplateKey::DestructiveConfirm => [12, 15, 16],
        _ => [8, 10, 12],
    };
    for (scale, px) in UiScale::ALL.into_iter().zip(expected) {
        assert_eq!(block.radius.device_px(scale, 1.0, 32), Some(px));
    }
    // Поверхности и текст — из палитры темы.
    assert_eq!(block.surface, palette.surface);
    assert_eq!(block.text, palette.text);
    // Никаких выдуманных цветов.
    for color in [block.surface, block.text, block.border]
        .into_iter()
        .chain(block.accent)
        .chain(block.status)
    {
        assert!(
            LEGAL_TOKEN_COLORS.contains(&color),
            "выдуманный цвет {} в {:?}",
            color.to_hex(),
            block.key
        );
    }
    // Тени — только всплывающие слои (ПРОМПТ:180): тень только у тоста.
    assert_eq!(block.shadow, block.key == TemplateKey::Toast);
    // Пилюля — только pill-switch (Котик.txt:3).
    assert_eq!(
        block.radius == Radius::Pill,
        block.key == TemplateKey::PillSwitch
    );
    // Внутренняя тень бортика — только bezel/pill-switch (ПРОМПТ:180).
    let inner = matches!(block.key, TemplateKey::PanelBezel | TemplateKey::PillSwitch);
    assert_eq!(block.inner_top_shadow, inner);
}

// ---------------------------------------------------------------------------
// По одному тесту на каждый из 17 шаблонов
// ---------------------------------------------------------------------------

/// 1. Панель/bezel: формованный бортик с внутренней тенью (ПРОМПТ:188, :180).
#[test]
fn showcase_01_panel_bezel() {
    let block = sample(TemplateKey::PanelBezel).resolve(Theme::Dark);
    assert_common(&block);
    assert!(block.inner_top_shadow); // внутренняя тень по верхней границе
    assert!(!block.shadow); // не всплывающий слой — внешней тени нет
}

/// 2. Карточка: базовые токены палитры (ПРОМПТ:188).
#[test]
fn showcase_02_card() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::Card).resolve(theme);
        assert_common(&block);
        assert!(block.accent.is_none());
        assert!(block.status.is_none());
        assert!(block.dither.is_none());
        assert!(!block.tabular_nums);
    }
}

/// 3. Кнопка: глянцевый пластик, день белый / ночь графитовый (ПРОМПТ:188).
///    Mapping цветов на токены в спецификации не задан — цвет из палитры
///    темы (ASSUMPTION в отчёте); акцентов/статусов/дизера у кнопки нет.
#[test]
fn showcase_03_button() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::Button).resolve(theme);
        assert_common(&block);
        assert!(block.accent.is_none());
        assert!(block.status.is_none());
        assert!(block.dither.is_none());
        assert!(!block.shadow);
    }
    // День и ночь различаются (палитры следуют за состоянием, Котик.txt:1).
    let day = sample(TemplateKey::Button).resolve(Theme::Light);
    let night = sample(TemplateKey::Button).resolve(Theme::Dark);
    assert_ne!(day.surface, night.surface);
}

/// 4. Pill-switch: bezel-переключатель темы (ПРОМПТ:188, :217; Котик.txt:3).
#[test]
fn showcase_04_pill_switch() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::PillSwitch).resolve(theme);
        assert_common(&block);
        assert_eq!(block.radius, Radius::Pill);
        assert!(block.inner_top_shadow); // бортик с внутренней тенью
    }
}

/// 5. Ридаут (Clock/Light/Music), цифры tabular-nums (ПРОМПТ:181, :188;
///    Котик.txt:60).
#[test]
fn showcase_05_readout() {
    for kind in ReadoutKind::ALL {
        let template = Template::Readout(Readout { kind });
        for theme in [Theme::Dark, Theme::Light] {
            let block = template.resolve(theme);
            assert_common(&block);
            assert!(block.tabular_nums);
        }
    }
}

/// 6. Элемент очереди: статус → цвет + дизер у generating (ПРОМПТ:176, :188).
#[test]
fn showcase_06_queue_item() {
    for theme in [Theme::Dark, Theme::Light] {
        let palette = Palette::for_theme(theme);
        // generating: акцент + дизер-анимация (ПРОМПТ:176, :567).
        let generating = Template::QueueItem(QueueItem {
            status: Status::Generating,
        })
        .resolve(theme);
        assert_common(&generating);
        assert_eq!(generating.status, Some(palette.accent));
        assert_eq!(generating.dither, Some(DitherUse::Generating));
        assert!(generating.tabular_nums);
        // pending: нейтральный muted, без дизера (ПРОМПТ:176, :566).
        let pending = Template::QueueItem(QueueItem {
            status: Status::Pending,
        })
        .resolve(theme);
        assert_eq!(pending.status, Some(palette.muted));
        assert_eq!(pending.dither, None);
        // ok/err — свои цвета по темам (ПРОМПТ:568–569).
        let ok = Template::QueueItem(QueueItem { status: Status::Ok }).resolve(theme);
        assert_eq!(ok.status, Some(Status::Ok.color(theme)));
        let err = Template::QueueItem(QueueItem {
            status: Status::Err,
        })
        .resolve(theme);
        assert_eq!(err.status, Some(Status::Err.color(theme)));
    }
}

/// 7. Пиксельный прогресс-бар: заполнение дизером 4×4 Bayer (ПРОМПТ:188, :576).
#[test]
fn showcase_07_progress_bar() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::ProgressBar).resolve(theme);
        assert_common(&block);
        assert_eq!(block.dither, Some(DitherUse::Progress));
        assert_eq!(block.accent, Some(Status::Generating.color(theme)));
    }
    // Заполнение — дизер 4×4: при покрытии 1/2 ровно 8 из 16 клеток тайла
    // (матрица Бейера, Котик.txt:23; предрассчитанный паттерн, не шейдер).
    assert_eq!(dither::filled_count(0.5), 8);
    assert_eq!(dither::filled_count(0.25), 4);
    // Покрытие прогресса монотонно добавляет клетки (дизер-волна рассвета).
    let mut prev = 0;
    for step in 0..=16u32 {
        let now = dither::filled_count(f64::from(step) / 16.0);
        assert!(now >= prev);
        prev = now;
    }
}

/// 8. Диалог/лист: базовые токены (ПРОМПТ:188).
#[test]
fn showcase_08_dialog_list() {
    let block = sample(TemplateKey::DialogList).resolve(Theme::Dark);
    assert_common(&block);
    assert!(block.accent.is_none());
    assert!(block.status.is_none());
    assert!(block.dither.is_none());
}

/// 9. Пустое состояние: приглашение к действию «что сделать» (ПРОМПТ:188;
///    docs/DESIGN.md правило 7 текущей студии).
#[test]
fn showcase_09_empty_state() {
    let block = sample(TemplateKey::EmptyState).resolve(Theme::Dark);
    assert_common(&block);
    assert!(block.accent.is_none()); // приглашение — не акцент-действие
    assert!(block.status.is_none());
}

/// 10. Error-карточка: «что случилось + что сделать» (ПРОМПТ:188):
///     ошибка — status.err по темам (ПРОМПТ:569).
#[test]
fn showcase_10_error_card() {
    let dark = sample(TemplateKey::ErrorCard).resolve(Theme::Dark);
    let light = sample(TemplateKey::ErrorCard).resolve(Theme::Light);
    assert_common(&dark);
    assert_common(&light);
    assert_eq!(dark.status, Some(Status::Err.color(Theme::Dark)));
    assert_eq!(light.status, Some(Status::Err.color(Theme::Light)));
    assert_eq!(dark.status.unwrap().to_hex(), "#ef5350"); // pixel.json status.err.dark (v6)
    assert_eq!(light.status.unwrap().to_hex(), "#c5221f"); // pixel.json status.err.light (v6)
}

/// 11. Тултип: 1-px обводка, появляется через 240 мс (ПРОМПТ:188).
#[test]
fn showcase_11_tooltip() {
    let tooltip = Template::Tooltip(Tooltip { delay_ms: 240 });
    assert_eq!(tooltip.key(), TemplateKey::Tooltip);
    let block = tooltip.resolve(Theme::Dark);
    assert_common(&block);
    assert_eq!(block.border_px, OUTLINE_PX); // 1-px обводка
}

/// 12. Тост: всплывающий слой — тень (правило 6), автоскрытие, кнопка
///     действия (ПРОМПТ:188). Длительность автоскрытия — UNKNOWN (нет в
///     спецификации), поэтому только флаги.
#[test]
fn showcase_12_toast() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::Toast).resolve(theme);
        assert_common(&block);
        assert!(block.shadow); // единственный всплывающий слой со тенью
    }
}

/// 13. Скелетон-загрузка: дизер 4×4 вместо спиннера (ПРОМПТ:188);
///     состояние нейтральное (ожидание, ПРОМПТ:176).
#[test]
fn showcase_13_skeleton() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::Skeleton).resolve(theme);
        assert_common(&block);
        assert_eq!(block.dither, Some(DitherUse::Skeleton));
        assert_eq!(block.status, Some(Status::Pending.color(theme)));
    }
}

/// 14. Подтверждение деструктивного: кнопка status.err + явное последствие
///     (ПРОМПТ:188).
#[test]
fn showcase_14_destructive_confirm() {
    let block = sample(TemplateKey::DestructiveConfirm).resolve(Theme::Dark);
    assert_common(&block);
    assert_eq!(block.status, Some(Status::Err.color(Theme::Dark))); // кнопка status.err
}

/// 15. Карточка рецепта: превью, kind, модель, бейдж лицензии (ПРОМПТ:188).
///     Содержимое — phase 6; на уровне токенов — базовая палитра.
#[test]
fn showcase_15_recipe_card() {
    let block = sample(TemplateKey::RecipeCard).resolve(Theme::Dark);
    assert_common(&block);
    assert!(block.dither.is_none());
    assert!(!block.shadow);
}

/// 16. Навигация (табы/сайдбар): активный = акцент (ПРОМПТ:188).
#[test]
fn showcase_16_navigation() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::Navigation).resolve(theme);
        assert_common(&block);
        assert_eq!(block.accent, Some(Palette::for_theme(theme).accent)); // один акцент на экран
    }
}

/// 17. Ридаут очереди: позиция, ETA, скорость — tabular-nums (ПРОМПТ:188).
#[test]
fn showcase_17_queue_readout() {
    for theme in [Theme::Dark, Theme::Light] {
        let block = sample(TemplateKey::QueueReadout).resolve(theme);
        assert_common(&block);
        assert!(block.tabular_nums);
    }
}

// ---------------------------------------------------------------------------
// Сквозные проверки showcase
// ---------------------------------------------------------------------------

/// Все 17 шаблонов присутствуют: счёт, ключи, порядок, round-trip `key()`.
#[test]
fn showcase_all_17_templates_present() {
    let keys = TemplateKey::ALL;
    assert_eq!(keys.len(), 17);
    // Порядок — <design_system> §2 (ПРОМПТ:188) = скилл pixel-style:60–67.
    let expected: [&str; 17] = [
        "panel_bezel",
        "card",
        "button",
        "pill_switch",
        "readout",
        "queue_item",
        "progress_bar",
        "dialog_list",
        "empty_state",
        "error_card",
        "tooltip",
        "toast",
        "skeleton",
        "destructive_confirm",
        "recipe_card",
        "navigation",
        "queue_readout",
    ];
    let actual: Vec<&str> = keys.iter().map(|k| k.as_str()).collect();
    assert_eq!(actual, expected);
    // Round-trip: каждый ключ даёт ровно свой шаблон.
    for key in keys {
        assert_eq!(sample(key).key(), key);
    }
}

/// Каждый шаблон разрешается в обеих темах и проходит общие метрики.
#[test]
fn showcase_resolves_in_both_themes() {
    for key in TemplateKey::ALL {
        for theme in [Theme::Dark, Theme::Light] {
            let block = sample(key).resolve(theme);
            assert_eq!(block.key, key);
            assert_eq!(block.theme, theme);
            assert_common(&block);
        }
    }
}

/// Токены, на которые ссылается showcase, согласованы с pixel.json
/// (шкалы, курсоры, реестр цветов) — косвенный гейт «числа из спецификации».
#[test]
fn showcase_token_sanity() {
    assert_eq!(SPACING_STEPS_PX, [2, 4, 8, 12, 16, 24, 32]);
    assert_eq!(TYPE_SCALE_PX, [10, 12, 14, 16, 20, 24, 32]);
    assert_eq!(Cursor::ALL.len(), 4);
    assert_eq!(LEGAL_TOKEN_COLORS.len(), 26);
    // Реестр не содержит дублей (иначе гейт «выдуманных цветов» слепнет).
    let mut sorted = LEGAL_TOKEN_COLORS;
    sorted.sort_unstable();
    let dups = sorted.windows(2).any(|w| w[0] == w[1]);
    assert!(!dups);
    // legal_check — публичный хелпер для phase 6.
    assert!(legal_check(ACCENT.primary));
    assert!(!legal_check(Color::rgb(0x01, 0x02, 0x03)));
}
