//! studio-ui — оболочка приложения студии на `gpui-kit` (фаза 6, задача 6.0).
//!
//! Правило владельца: UI строится ТОЛЬКО на `studio-theme` (токены и шаблоны фазы 5);
//! hex-литералов в этом крейте нет — verify hex-gate валит сборку. Цвета берутся из
//! [`studio_theme::Palette`], шаг отступов — из `studio_theme::tokens`.
//!
//! Задача 6.0 — шов, а не экраны: `gpui-kit` подключён на уровне workspace
//! (`[workspace.dependencies]`, D-P6-1), оболочка знает шапку с проектом, шесть вкладок
//! (`Tab`) и переключатель темы; содержимое вкладок — пустые состояния фаз 6.1+.
//! Проверка — `tests/ui.rs` (headless: рендер → клик → состояние), `verify.ps1`
//! (гейт `ui-headless` = `cargo test -p studio-ui`).
//!
//! Окно запускают два входа (задача 6.1a «запуск окна»): бинарник `aistudio-rs-ui` этого
//! крейта и субкоманда `aistudio-rs ui` (studio-cli, D-P6-5). Оба зовут [`run`] — код окна
//! один; ошибка запуска типизирована ([`RunError`]), паник в библиотеке нет.

mod app;

pub use app::{DEFAULT_PROJECT, RunError, WINDOW_HEIGHT_PX, WINDOW_WIDTH_PX, run};

use gpui_kit::prelude::*;
use gpui_kit::test::TestSupportExt;
use gpui_kit::{Context, Render, SharedString, Window, div, px, rgb};
use studio_theme::{Palette, Theme, tokens};

/// Шесть воркспейсов = шесть вкладок окна (parity-map:83): шапка с проектами + вкладки.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    /// «Создать» — бриф, рецепт, параметры (модель чтения `ReadFacade`).
    Create,
    /// «Очередь» — задачи, статусы, ▶ владельца.
    Queue,
    /// «Результаты» — файлы и запуски.
    Results,
    /// «Сравнить» — карточки вкуса (`app/reviews/`).
    Compare,
    /// «Настройки» — числа и пути из `settings.json`.
    Settings,
    /// «Что работает» — состояние движков и ПК.
    Health,
}

impl Tab {
    /// Порядок вкладок в шапке и в Tab-порядке фокуса — один список.
    pub const ALL: [Self; 6] = [
        Self::Create,
        Self::Queue,
        Self::Results,
        Self::Compare,
        Self::Settings,
        Self::Health,
    ];

    /// Стабильный id элемента (нужен headless-тестам и хоткеям).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Create => "tab-create",
            Self::Queue => "tab-queue",
            Self::Results => "tab-results",
            Self::Compare => "tab-compare",
            Self::Settings => "tab-settings",
            Self::Health => "tab-health",
        }
    }

    /// Подпись вкладки (русская, как в C#-студии).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Create => "Создать",
            Self::Queue => "Очередь",
            Self::Results => "Результаты",
            Self::Compare => "Сравнить",
            Self::Settings => "Настройки",
            Self::Health => "Что работает",
        }
    }

    /// Подсказка пустого состояния: что здесь будет (фазы 6.1+).
    #[must_use]
    pub const fn hint(self) -> &'static str {
        match self {
            Self::Create => "Бриф, рецепт и параметры. Задача встанет в очередь и будет ждать ▶.",
            Self::Queue => "Задачи и статусы. Запускает владелец кнопкой ▶.",
            Self::Results => "Готовые файлы и запуски. Результат — в output\\<вид>\\<тема>.",
            Self::Compare => "Карточки вкуса: что лучше, решает владелец здесь, а не в чате.",
            Self::Settings => "Числа и пути из settings.json. Правка — только полями настроек.",
            Self::Health => "Движки и ПК: что живо, что занято, сколько VRAM.",
        }
    }

    /// Следующая вкладка по порядку (стрелка вправо; последняя замыкается на первую).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Create => Self::Queue,
            Self::Queue => Self::Results,
            Self::Results => Self::Compare,
            Self::Compare => Self::Settings,
            Self::Settings => Self::Health,
            Self::Health => Self::Create,
        }
    }

    /// Предыдущая вкладка по порядку (стрелка влево).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Create => Self::Health,
            Self::Queue => Self::Create,
            Self::Results => Self::Queue,
            Self::Compare => Self::Results,
            Self::Settings => Self::Compare,
            Self::Health => Self::Settings,
        }
    }
}

/// Имя темы для человека: подпись переключателя.
#[must_use]
pub const fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "Тёмная",
        Theme::Light => "Светлая",
    }
}

/// Цвет темы в вид gpui (`0xRRGGBB`).
#[must_use]
pub fn gpui_color(color: studio_theme::Color) -> gpui_kit::Rgba {
    let [r, g, b] = color.channels();
    rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b))
}

/// Оболочка окна: шапка (проект + тема), строка вкладок, пустое состояние вкладки.
pub struct Shell {
    tab: Tab,
    theme: Theme,
    project: SharedString,
}

impl Shell {
    /// Оболочка на тёмной теме (тема по умолчанию — `studio_theme::THEME_DEFAULT`).
    pub fn new(project: impl Into<SharedString>) -> Self {
        Self {
            tab: Tab::ALL[0],
            theme: tokens::THEME_DEFAULT,
            project: project.into(),
        }
    }

    /// Текущая вкладка.
    #[must_use]
    pub fn tab(&self) -> Tab {
        self.tab
    }

    /// Текущая тема.
    #[must_use]
    pub fn theme(&self) -> Theme {
        self.theme
    }

    /// Палитра текущей темы (единственный источник цветов UI).
    #[must_use]
    pub fn palette(&self) -> Palette {
        Palette::for_theme(self.theme)
    }

    /// Выбрать вкладку (то же, что клик по ней).
    pub fn select(&mut self, tab: Tab) {
        self.tab = tab;
    }

    /// Переключить тему (пиксельный pill-switch, «Котик»).
    pub fn toggle_theme(&mut self) {
        self.theme = match self.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
    }

    /// Строка статуса: вкладка + тема (её читает headless-тест).
    #[must_use]
    pub fn status_text(&self) -> SharedString {
        SharedString::from(format!(
            "{} · {}",
            self.tab.label(),
            theme_label(self.theme)
        ))
    }
}

/// Шаг сетки отступов (`tokens::SPACING_STEPS_PX`) в пикселях.
fn step(index: usize) -> gpui_kit::Pixels {
    px(f32::from(tokens::SPACING_STEPS_PX[index]))
}

/// Кегль типографической шкалы (`tokens::TYPE_SCALE_PX`) в пикселях.
fn font(index: usize) -> gpui_kit::Pixels {
    px(f32::from(tokens::TYPE_SCALE_PX[index]))
}

impl Shell {
    /// Шапка: имя проекта и переключатель темы (pill-switch «Котика»).
    fn header(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .pb(step(4))
            .child(div().text_size(font(5)).child(self.project.clone()))
            .child(
                div()
                    .id("theme-toggle")
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label("Тема")
                    .px(step(4))
                    .py(step(1))
                    .bg(gpui_color(palette.bg2))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_theme();
                        cx.notify();
                    }))
                    .child(format!("Тема: {}", theme_label(self.theme))),
            )
    }

    /// Строка вкладок: выбранная — на поверхности, остальные — приглушённые.
    fn tab_row(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().gap(step(2));
        for tab in Tab::ALL {
            let selected = tab == self.tab;
            let (bg, fg, line) = if selected {
                (palette.surface, palette.text, palette.line)
            } else {
                (palette.bg2, palette.muted, palette.bg2)
            };
            row = row.child(
                div()
                    .id(tab.id())
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label(tab.label())
                    .px(step(4))
                    .py(step(1))
                    .bg(gpui_color(bg))
                    .text_color(gpui_color(fg))
                    .border_1()
                    .border_color(gpui_color(line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select(tab);
                        cx.notify();
                    }))
                    .child(tab.label()),
            );
        }
        row
    }

    /// Содержимое вкладки: пустое состояние до задач 6.1–6.4.
    fn content(&self, palette: Palette) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(step(3))
            .p(step(4))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .child(div().text_size(font(3)).child(self.tab.label()))
            .child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(self.tab.hint()),
            )
    }

    /// Строка статуса (AccessKit-роль Status) — на ней стоят headless-тесты.
    fn status_line(&self, palette: Palette) -> impl IntoElement {
        let status = self.status_text();
        div()
            .id("status")
            .role(gpui_kit::Role::Status)
            .test_support()
            .aria_label(status.clone())
            .pt(step(1))
            .text_size(font(0))
            .text_color(gpui_color(palette.muted))
            .child(status)
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette();
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(gpui_color(palette.bg))
            .text_color(gpui_color(palette.text))
            .p(step(4))
            .child(self.header(palette, cx))
            .child(self.tab_row(palette, cx))
            .child(self.content(palette))
            .child(self.status_line(palette))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Порядок вкладок замкнут в обе стороны и совпадает с `ALL`.
    #[test]
    fn tab_order_is_closed_ring() {
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let next = Tab::ALL[(i + 1) % Tab::ALL.len()];
            let prev = Tab::ALL[(i + Tab::ALL.len() - 1) % Tab::ALL.len()];
            assert_eq!(tab.next(), next, "{:?}.next", tab.label());
            assert_eq!(tab.prev(), prev, "{:?}.prev", tab.label());
        }
    }

    /// Стартовая оболочка: тёмная тема, первая вкладка, шапка проекта.
    #[test]
    fn shell_starts_on_first_tab_and_dark_theme() {
        let shell = Shell::new("Общий");
        assert_eq!(shell.tab(), Tab::Create);
        assert_eq!(shell.theme(), Theme::Dark);
        assert_eq!(shell.palette(), Palette::DARK);
        assert_eq!(shell.status_text(), "Создать · Тёмная");
    }

    /// Переключения темы и вкладки меняют палитру и строку статуса.
    #[test]
    fn select_and_toggle_change_state() {
        let mut shell = Shell::new("Общий");
        shell.select(Tab::Settings);
        shell.toggle_theme();
        assert_eq!(shell.tab(), Tab::Settings);
        assert_eq!(shell.theme(), Theme::Light);
        assert_eq!(shell.palette(), Palette::LIGHT);
        assert_eq!(shell.status_text(), "Настройки · Светлая");
    }

    /// Цвет-конвертер точно раскладывает каналы (bg dark = 17/17/2b).
    #[test]
    fn gpui_color_keeps_channels() {
        let c = gpui_color(Palette::DARK.bg);
        assert_eq!(c, rgb(0x17_17_2b));
    }

    /// Начальная геометрия — утверждённое исключение (decisions.md 09.12.2026, P0-B.3):
    /// значения закреплены; смена требует обновления решения. Это не визуальные токены:
    /// их нет в массивах `SPACING_STEPS_PX`/`TYPE_SCALE_PX` studio-theme.
    #[test]
    fn window_geometry_is_approved_exception() {
        // Значения закреплены; сравнение с допуском (clippy float_cmp): литералы
        // 1280.0/800.0 representable точно, но lint требует явную форму сравнения.
        let approx = |a: f32, b: f32| (a - b).abs() < f32::EPSILON;
        assert!(approx(WINDOW_WIDTH_PX, 1280.0));
        assert!(approx(WINDOW_HEIGHT_PX, 800.0));
        assert!(!tokens::SPACING_STEPS_PX.iter().any(|&v| {
            approx(f32::from(v), WINDOW_WIDTH_PX) || approx(f32::from(v), WINDOW_HEIGHT_PX)
        }));
        assert!(!tokens::TYPE_SCALE_PX.iter().any(|&v| {
            approx(f32::from(v), WINDOW_WIDTH_PX) || approx(f32::from(v), WINDOW_HEIGHT_PX)
        }));
    }

    /// Сообщения ошибок запуска — «что случилось + что сделать» (инж. стандарт 2);
    /// библиотека не паникует, причина возвращается типом (P0-B.2).
    #[test]
    fn run_error_messages_are_actionable() {
        let e = RunError::WindowOpen("нет драйвера".to_owned());
        assert_eq!(
            e.to_string(),
            "окно оболочки не открылось: нет драйвера — проверь дисплей/драйвер и запусти снова"
        );
        assert_eq!(
            RunError::WindowNotOpened.to_string(),
            "окно оболочки не открылось: запуск завершился без окна"
        );
    }
}
