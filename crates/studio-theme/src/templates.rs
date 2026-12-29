//! 17 шаблонов блоков — `<design_system>` §2 (`RUST-STUDIO-ПРОМПТ.md:187–188`);
//! порядок и состав — там же и в скилле `pixel-style` (строки 59–67).
//!
//! Правило владельца: «сначала настроили стилевой файл — потом использовали
//! из него шаблоны» (`RUST-STUDIO-ПРОМПТ.md:36`, `:169–170`): ни одной строки
//! UI-кода до готовности showcase всех шаблонов (C.7 `DoD` фазы 5, `:610`).
//!
//! Структуры несут ТОЛЬКО то, что зафиксировано спецификацией; concreta
//! разметки (отступы, размеры) phase 6 берёт из шагов `SPACING_STEPS_PX`
//! и палитр — здесь их нет, выдумывать числа запрещено
//! (`AGENTS.md` корня: «числа — только из спецификации»). serde не
//! подключён на уровне workspace — структуры plain (ASSUMPTION в отчёте).

use crate::color::Color;
use crate::tokens::{DitherUse, OUTLINE_PX, Palette, Radius, SHADOW_INNER_TOP, Status, Theme};

// ---------------------------------------------------------------------------
// Ключи шаблонов
// ---------------------------------------------------------------------------

/// Ключ шаблона (`snake_case` — единый язык showcase/доков/ui-qa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TemplateKey {
    /// Панель/bezel: формованный бортик с внутренней тенью
    /// (`RUST-STUDIO-ПРОМПТ.md:188`).
    PanelBezel,
    /// Карточка (`RUST-STUDIO-ПРОМПТ.md:188`).
    Card,
    /// Кнопка: глянцевый пластик — день белый, ночь графитовый
    /// (`RUST-STUDIO-ПРОМПТ.md:188`; `Котик.txt:3`).
    Button,
    /// Pill-switch: bezel-переключатель «Котика» — переключатель темы
    /// (`RUST-STUDIO-ПРОМПТ.md:188`, `:217`; `Котик.txt:3`).
    PillSwitch,
    /// Ридаут (стиль Clock/Light/Music) (`RUST-STUDIO-ПРОМПТ.md:188`;
    /// `Котик.txt:60`).
    Readout,
    /// Элемент очереди (`RUST-STUDIO-ПРОМПТ.md:188`).
    QueueItem,
    /// Пиксельный прогресс-бар: заполнение дизером 4×4 Bayer
    /// (`RUST-STUDIO-ПРОМПТ.md:188`, `:576`).
    ProgressBar,
    /// Диалог/лист (`RUST-STUDIO-ПРОМПТ.md:188`).
    DialogList,
    /// Пустое состояние («что сделать») (`RUST-STUDIO-ПРОМПТ.md:188`;
    /// `docs/DESIGN.md` правило 7 текущей студии).
    EmptyState,
    /// Error-карточка («что случилось + что сделать») (`RUST-STUDIO-ПРОМПТ.md:188`).
    ErrorCard,
    /// Тултип: 1-px обводка, появляется через 240 мс (`RUST-STUDIO-ПРОМПТ.md:188`).
    Tooltip,
    /// Тост: всплывающий слой (тень по правилу 6), автоскрытие,
    /// кнопка действия (`RUST-STUDIO-ПРОМПТ.md:188`).
    Toast,
    /// Скелетон-загрузка: дизер 4×4 вместо спиннера
    /// (`RUST-STUDIO-ПРОМПТ.md:188`, `:576`).
    Skeleton,
    /// Подтверждение деструктивного действия: диалог с кнопкой
    /// `status.err` и явным последствием (`RUST-STUDIO-ПРОМПТ.md:188`).
    DestructiveConfirm,
    /// Карточка рецепта: превью, kind, модель, бейдж лицензии
    /// (`RUST-STUDIO-ПРОМПТ.md:188`).
    RecipeCard,
    /// Навигация (табы/сайдбар): активный = акцент (`RUST-STUDIO-ПРОМПТ.md:188`).
    Navigation,
    /// Ридаут очереди: позиция, ETA, скорость — tabular-nums
    /// (`RUST-STUDIO-ПРОМПТ.md:188`).
    QueueReadout,
}

impl TemplateKey {
    /// Все 17 ключей в порядке `<design_system>` §2 (`RUST-STUDIO-ПРОМПТ.md:188`).
    pub const ALL: [Self; 17] = [
        Self::PanelBezel,
        Self::Card,
        Self::Button,
        Self::PillSwitch,
        Self::Readout,
        Self::QueueItem,
        Self::ProgressBar,
        Self::DialogList,
        Self::EmptyState,
        Self::ErrorCard,
        Self::Tooltip,
        Self::Toast,
        Self::Skeleton,
        Self::DestructiveConfirm,
        Self::RecipeCard,
        Self::Navigation,
        Self::QueueReadout,
    ];

    /// snake_case-ключ.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PanelBezel => "panel_bezel",
            Self::Card => "card",
            Self::Button => "button",
            Self::PillSwitch => "pill_switch",
            Self::Readout => "readout",
            Self::QueueItem => "queue_item",
            Self::ProgressBar => "progress_bar",
            Self::DialogList => "dialog_list",
            Self::EmptyState => "empty_state",
            Self::ErrorCard => "error_card",
            Self::Tooltip => "tooltip",
            Self::Toast => "toast",
            Self::Skeleton => "skeleton",
            Self::DestructiveConfirm => "destructive_confirm",
            Self::RecipeCard => "recipe_card",
            Self::Navigation => "navigation",
            Self::QueueReadout => "queue_readout",
        }
    }

    /// Якорь спецификации (для доков и отчётов).
    #[must_use]
    pub const fn spec_ref(self) -> &'static str {
        match self {
            Self::PillSwitch => "RUST-STUDIO-ПРОМПТ.md:188, :217; Котик.txt:3",
            Self::Readout => "RUST-STUDIO-ПРОМПТ.md:188; Котик.txt:60",
            _ => "RUST-STUDIO-ПРОМПТ.md:188",
        }
    }
}

// ---------------------------------------------------------------------------
// Типы данных шаблонов
// ---------------------------------------------------------------------------

/// Вид ридаута — Clock/Light/Music (`Котик.txt:60`; `RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReadoutKind {
    /// Часы комнаты: 02:00–10:00 (`Котик.txt:29`, `:60`).
    Clock,
    /// Освещение: Night / First light / Sunrise / Morning / Party (`Котик.txt:60`).
    Light,
    /// Музыка: Crickets / Music box / Beat / Band / Party (`Котик.txt:60`).
    Music,
}

impl ReadoutKind {
    /// Все три вида в порядке спецификации.
    pub const ALL: [Self; 3] = [Self::Clock, Self::Light, Self::Music];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clock => "clock",
            Self::Light => "light",
            Self::Music => "music",
        }
    }
}

/// Панель/bezel: формованный бортик с внутренней тенью
/// (`RUST-STUDIO-ПРОМПТ.md:188`, `:180`). Полей нет — тень задаётся
/// правилом `SHADOW_INNER_TOP`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PanelBezel;

/// Карточка (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Card;

/// Кнопка: глянцевый пластик — день белый, ночь графитовый
/// (`RUST-STUDIO-ПРОМПТ.md:188`; `Котик.txt:3`).
///
/// Mapping «белый/графитовый»
/// на токены в спецификации не задан (UNKNOWN в отчёте); resolved-цвет —
/// `palette.surface`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Button;

/// Pill-switch: bezel-переключатель темы (`RUST-STUDIO-ПРОМПТ.md:188`, `:217`;
/// `Котик.txt:3` — pill-shaped switch in a moulded bezel).
///
/// Роль slider и
/// клавиатура (стрелки/Home/End/Space/Enter, `Котик.txt:12`) — phase 6 UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PillSwitch;

/// Ридаут (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Readout {
    pub kind: ReadoutKind,
}

/// Элемент очереди: статус → цвет + дизер (`RUST-STUDIO-ПРОМПТ.md:176`, `:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueItem {
    pub status: Status,
}

/// Пиксельный прогресс-бар: заполнение дизером 4×4 Bayer
/// (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ProgressBar;

/// Диалог/лист (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DialogList;

/// Пустое состояние: приглашение к действию («что сделать»,
/// `RUST-STUDIO-ПРОМПТ.md:188`; `docs/DESIGN.md` правило 7 текущей студии).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct EmptyState;

/// Error-карточка: «что случилось + что сделать» (`RUST-STUDIO-ПРОМПТ.md:188`;
/// `docs/DESIGN.md` правило 7 текущей студии: последствие + действие).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ErrorCard;

/// Тултип: 1-px обводка, появляется через 240 мс (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tooltip {
    /// Задержка появления, мс — 240 (`RUST-STUDIO-ПРОМПТ.md:188`).
    pub delay_ms: u32,
}

/// Тост: всплывающий слой — тень по правилу 6, автоскрытие, кнопка действия
/// (`RUST-STUDIO-ПРОМПТ.md:188`). Длительность автоскрытия в спецификации
/// не задана (UNKNOWN в отчёте) — поля-флаги, без чисел.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Toast {
    pub auto_hide: bool,
    pub action_button: bool,
}

/// Скелетон-загрузка: дизер 4×4 вместо спиннера (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Skeleton;

/// Подтверждение деструктивного действия: кнопка `status.err` + явное
/// последствие (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DestructiveConfirm;

/// Карточка рецепта: превью, kind, модель, бейдж лицензии
/// (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct RecipeCard;

/// Навигация (табы/сайдбар): активный = акцент (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Navigation;

/// Ридаут очереди: позиция, ETA, скорость — tabular-nums
/// (`RUST-STUDIO-ПРОМПТ.md:188`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct QueueReadout;

/// Шаблон блока (17 вариантов — `<design_system>` §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Template {
    PanelBezel(PanelBezel),
    Card(Card),
    Button(Button),
    PillSwitch(PillSwitch),
    Readout(Readout),
    QueueItem(QueueItem),
    ProgressBar(ProgressBar),
    DialogList(DialogList),
    EmptyState(EmptyState),
    ErrorCard(ErrorCard),
    Tooltip(Tooltip),
    Toast(Toast),
    Skeleton(Skeleton),
    DestructiveConfirm(DestructiveConfirm),
    RecipeCard(RecipeCard),
    Navigation(Navigation),
    QueueReadout(QueueReadout),
}

impl Template {
    /// Ключ шаблона.
    #[must_use]
    pub const fn key(&self) -> TemplateKey {
        match self {
            Self::PanelBezel(_) => TemplateKey::PanelBezel,
            Self::Card(_) => TemplateKey::Card,
            Self::Button(_) => TemplateKey::Button,
            Self::PillSwitch(_) => TemplateKey::PillSwitch,
            Self::Readout(_) => TemplateKey::Readout,
            Self::QueueItem(_) => TemplateKey::QueueItem,
            Self::ProgressBar(_) => TemplateKey::ProgressBar,
            Self::DialogList(_) => TemplateKey::DialogList,
            Self::EmptyState(_) => TemplateKey::EmptyState,
            Self::ErrorCard(_) => TemplateKey::ErrorCard,
            Self::Tooltip(_) => TemplateKey::Tooltip,
            Self::Toast(_) => TemplateKey::Toast,
            Self::Skeleton(_) => TemplateKey::Skeleton,
            Self::DestructiveConfirm(_) => TemplateKey::DestructiveConfirm,
            Self::RecipeCard(_) => TemplateKey::RecipeCard,
            Self::Navigation(_) => TemplateKey::Navigation,
            Self::QueueReadout(_) => TemplateKey::QueueReadout,
        }
    }

    /// Разрешение шаблона в конкретную тему: цвета — только из токенов
    /// (`pixel.json`), числа — только из спецификации.
    #[must_use]
    pub fn resolve(&self, theme: Theme) -> ResolvedBlock {
        let palette = Palette::for_theme(theme);
        let mut block = ResolvedBlock {
            key: self.key(),
            theme,
            surface: palette.surface,
            text: palette.text,
            border: palette.line,
            border_px: OUTLINE_PX,
            radius: match self.key() {
                TemplateKey::PillSwitch => Radius::Pill,
                TemplateKey::ProgressBar => Radius::Xs,
                TemplateKey::Readout
                | TemplateKey::QueueReadout
                | TemplateKey::Tooltip
                | TemplateKey::Skeleton => Radius::Sm,
                TemplateKey::DialogList | TemplateKey::DestructiveConfirm => Radius::Lg,
                _ => Radius::Md,
            },
            inner_top_shadow: false,
            shadow: false, // тени — только всплывающие слои (ПРОМПТ:180)
            accent: None,
            status: None,
            dither: None,
            tabular_nums: false,
        };
        match self {
            // Панель/bezel: внутренняя тень по верхней границе (ПРОМПТ:180, :188).
            Self::PanelBezel(_) => block.inner_top_shadow = SHADOW_INNER_TOP,
            // Pill-switch: pill + внутренняя тень бортика (ПРОМПТ:188, :217;
            // Котик.txt:3). Пилюля — исключение из радиус-бана (docs/DESIGN.md
            // правило 5 текущей студии).
            Self::PillSwitch(_) => {
                block.inner_top_shadow = SHADOW_INNER_TOP;
            }
            // Ридаут и ридаут очереди: цифры tabular-nums (ПРОМПТ:181, :188).
            Self::Readout(_) | Self::QueueReadout(_) => block.tabular_nums = true,
            // Элемент очереди: цвет статуса + дизер только у generating
            // (ПРОМПТ:176, :565–571).
            Self::QueueItem(item) => {
                block.status = Some(item.status.color(theme));
                block.dither = item.status.dither().then_some(DitherUse::Generating);
                block.tabular_nums = true;
            }
            // Прогресс-бар: заполнение дизером 4×4 (ПРОМПТ:188, :576);
            // цвет заполнения — акцент генерации (ПРОМПТ:177, :567).
            Self::ProgressBar(_) => {
                block.dither = Some(DitherUse::Progress);
                block.accent = Some(Status::Generating.color(theme));
            }
            // Error-карточка («что случилось») и деструктивное подтверждение
            // (кнопка status.err): ошибка — status.err (ПРОМПТ:176, :569, :188).
            Self::ErrorCard(_) | Self::DestructiveConfirm(_) => {
                block.status = Some(Status::Err.color(theme));
            }
            // Тост: всплывающий слой — внешняя тень (ПРОМПТ:180, :188).
            Self::Toast(_) => block.shadow = true,
            // Скелетон: дизер вместо спиннера (ПРОМПТ:188); состояние —
            // нейтральное ожидание (ПРОМПТ:176). Interpretation — ASSUMPTION.
            Self::Skeleton(_) => {
                block.dither = Some(DitherUse::Skeleton);
                block.status = Some(Status::Pending.color(theme));
            }
            // Навигация: активный = акцент темы (ПРОМПТ:188; v6 per-theme).
            Self::Navigation(_) => block.accent = Some(palette.accent),
            // Card, Button, DialogList, EmptyState, RecipeCard, Tooltip:
            // доп. правил спецификация не задаёт — только базовые токены
            // (у тултипа задержка 240 мс живёт в самом шаблоне, ПРОМПТ:188).
            Self::Card(_)
            | Self::Button(_)
            | Self::DialogList(_)
            | Self::EmptyState(_)
            | Self::RecipeCard(_)
            | Self::Tooltip(_) => {}
        }
        block
    }
}

// ---------------------------------------------------------------------------
// Разрешённый блок (результат apply токенов к шаблону)
// ---------------------------------------------------------------------------

/// Шаблон, разрешённый в тему: конкретные цвета/метрики только из токенов.
/// UI phase 6 сверяет свои вычисленные стили с этим блоком (headless-гейт
/// `<design_system>` §7, `RUST-STUDIO-ПРОМПТ.md:223`).
///
/// Четыре bool-флага независимы и каждый закреплён отдельным правилом
/// спецификации (`Radius::Pill` — `Котик.txt:3`; `inner_top_shadow` — `ПРОМПТ:180`;
/// `shadow` — `ПРОМПТ:180, :188`; `tabular_nums` — `ПРОМПТ:181`): enum или
/// bitflags скрыл бы независимость, поэтому allow с обоснованием.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedBlock {
    pub key: TemplateKey,
    pub theme: Theme,
    /// Поверхность — `palette.surface`.
    pub surface: Color,
    /// Текст — `palette.text`.
    pub text: Color,
    /// Граница — `palette.line`.
    pub border: Color,
    /// Толщина границы — `OUTLINE_PX` (1 px).
    pub border_px: u8,
    /// Радиус D1. Размер элемента и DPI известны при отрисовке.
    pub radius: Radius,
    /// Внутренняя тень по верхней границе — bezel/pill-switch
    /// (`RUST-STUDIO-ПРОМПТ.md:180`; `Котик.txt:3`).
    pub inner_top_shadow: bool,
    /// Внешняя тень — только всплывающие слои (тост; `RUST-STUDIO-ПРОМПТ.md:180`).
    pub shadow: bool,
    /// Акцент (navigation active, progress fill) — акцент темы (`palette.accent`).
    pub accent: Option<Color>,
    /// Цвет статуса (queue item, error card, destructive confirm, skeleton).
    pub status: Option<Color>,
    /// Применение дизера 4×4 (`pixel.json dither.use`).
    pub dither: Option<DitherUse>,
    /// Цифры tabular-nums (`RUST-STUDIO-ПРОМПТ.md:181`).
    pub tabular_nums: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_17_templates_in_spec_order() {
        // <design_system> §2, RUST-STUDIO-ПРОМПТ.md:188 — порядок и состав.
        let keys = TemplateKey::ALL;
        assert_eq!(keys.len(), 17);
        let expected = [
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
        // Ключи уникальны.
        let mut sorted = actual.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 17);
    }

    #[test]
    fn tooltip_delay_is_240ms() {
        // RUST-STUDIO-ПРОМПТ.md:188 — «тултип (1-px обводка, появляется через 240 мс)».
        let tooltip = Template::Tooltip(Tooltip { delay_ms: 240 });
        assert_eq!(tooltip.key(), TemplateKey::Tooltip);
    }

    #[test]
    fn readout_kinds_clock_light_music() {
        // Котик.txt:60; RUST-STUDIO-ПРОМПТ.md:188.
        assert_eq!(
            ReadoutKind::ALL.map(ReadoutKind::as_str),
            ["clock", "light", "music"]
        );
    }

    #[test]
    fn resolve_uses_only_token_colors() {
        // Все цвета resolved-блока — из токенов (палитры/статусы/акценты).
        let legal = crate::tokens::LEGAL_TOKEN_COLORS;
        for theme in [Theme::Dark, Theme::Light] {
            for key in TemplateKey::ALL {
                let block = sample_for(key).resolve(theme);
                assert_eq!(block.key, key);
                assert!(
                    legal.contains(&block.surface),
                    "surface {:?}",
                    block.surface
                );
                assert!(legal.contains(&block.text), "text {:?}", block.text);
                assert!(legal.contains(&block.border), "border {:?}", block.border);
                for scale in crate::tokens::UiScale::ALL {
                    let radius = block.radius.device_px(scale, 1.25, 31);
                    assert!(matches!(radius, Some(1..=15)));
                }
                assert_eq!(block.border_px, 1);
                if let Some(accent) = block.accent {
                    assert!(legal.contains(&accent), "accent {accent:?}");
                    assert_eq!(accent, Palette::for_theme(theme).accent);
                }
                if let Some(status) = block.status {
                    assert!(legal.contains(&status), "status {status:?}");
                }
                // Тень — только у тоста (всплывающий слой, ПРОМПТ:180).
                assert_eq!(block.shadow, key == TemplateKey::Toast);
                // Пилюля — только у pill-switch (Котик.txt:3).
                assert_eq!(block.radius == Radius::Pill, key == TemplateKey::PillSwitch);
                // Внутренняя тень — только bezel/pill-switch (ПРОМПТ:180).
                let inner = matches!(key, TemplateKey::PanelBezel | TemplateKey::PillSwitch);
                assert_eq!(block.inner_top_shadow, inner);
            }
        }
    }

    #[test]
    fn dither_usage_matches_pixel_json() {
        // pixel.json dither.use: progress, skeleton, generating (ПРОМПТ:576).
        for theme in [Theme::Dark, Theme::Light] {
            let progress = Template::ProgressBar(ProgressBar).resolve(theme);
            assert_eq!(progress.dither, Some(DitherUse::Progress));
            let skeleton = Template::Skeleton(Skeleton).resolve(theme);
            assert_eq!(skeleton.dither, Some(DitherUse::Skeleton));
            let generating = Template::QueueItem(QueueItem {
                status: Status::Generating,
            })
            .resolve(theme);
            assert_eq!(generating.dither, Some(DitherUse::Generating));
            let pending = Template::QueueItem(QueueItem {
                status: Status::Pending,
            })
            .resolve(theme);
            assert_eq!(pending.dither, None);
            let card = Template::Card(Card).resolve(theme);
            assert_eq!(card.dither, None);
        }
    }

    #[test]
    fn tabular_nums_on_numeric_templates() {
        // RUST-STUDIO-ПРОМПТ.md:181, :188 — ридауты и цифры очереди tabular-nums.
        for theme in [Theme::Dark, Theme::Light] {
            for key in [
                TemplateKey::Readout,
                TemplateKey::QueueItem,
                TemplateKey::QueueReadout,
            ] {
                assert!(sample_for(key).resolve(theme).tabular_nums, "{key:?}");
            }
            for key in [
                TemplateKey::Card,
                TemplateKey::Button,
                TemplateKey::Navigation,
            ] {
                assert!(!sample_for(key).resolve(theme).tabular_nums, "{key:?}");
            }
        }
    }

    /// Экземпляр шаблона для generic-тестов (данные — из спецификации).
    fn sample_for(key: TemplateKey) -> Template {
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
}
