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

pub mod create;
pub mod health;
pub mod queue;
pub mod results;
pub mod settings;

pub use app::{DEFAULT_PROJECT, RunError, WINDOW_HEIGHT_PX, WINDOW_WIDTH_PX, run};
pub use create::{FormData, OPTION_KEYS, option_label, status_text};
pub use queue::{row_cancellable, row_pausable, row_resumable, status_label};
pub use results::{FileStatus, file_status};

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::test::TestSupportExt;
use gpui_kit::{Context, Entity, FocusHandle, Render, SharedString, Window, div, px, rgb};
use studio_api::{QueueRow, ReadFacade};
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

/// Оболочка окна: шапка (проект + тема), строка вкладок, содержимое вкладки.
/// Все шесть вкладок имеют содержимое (задачи 6.1b–6.4): данные — только через
/// [`ReadFacade`] (ui → core+theme+api); «Что работает» — честное «нет данных» (6.4).
pub struct Shell {
    tab: Tab,
    theme: Theme,
    project: SharedString,
    /// Модель вкладки «Создать» (задача 6.1b): проекты/рецепты/настройки и постановка —
    /// только через фасад (ui → core+theme+api; `JSON` и `BuildJob` напрямую — нет).
    facade: Arc<ReadFacade>,
    /// Инпуты формы «Создать»: тема, бриф и фиксированный пул параметров
    /// ([`create::OPTION_KEYS`]); рендерятся только разрешённые выбранным рецептом.
    topic_input: Entity<InputState>,
    brief_input: Entity<InputState>,
    param_inputs: BTreeMap<String, Entity<InputState>>,
    /// Выбранные проект (имя) и рецепт (ключ) — из модели фасада, не из UI-литералов.
    selected_project: SharedString,
    selected_recipe: SharedString,
    /// Строка статуса «Создать»: «QUEUED {id}» или ошибка дословно ([`create::status_text`]).
    create_status: SharedString,
    /// Строка статуса «Очередь» (задача 6.2): ошибка операции владельца дословно
    /// (cancel/bulk — [`ReadFacade`]); успех виден по обновлённому снимку строки.
    queue_status: SharedString,
    /// Focus-handle'ы клавиатурной навигации (задача 6.5a): Tab-остановки вкладок
    /// (порядок `Tab::ALL`) и переключателя темы. Активация Enter/Space — из
    /// `track_focus` + `on_click` (`ClickEvent::Keyboard`), отдельные биндинги не нужны.
    tab_focus: Vec<FocusHandle>,
    theme_focus: FocusHandle,
}

impl Shell {
    /// Оболочка на тёмной теме (тема по умолчанию — `studio_theme::THEME_DEFAULT`).
    /// Модель «Создать» — [`ReadFacade`] (задача 6.1b): инпуты создаются здесь, выбор
    /// проекта/рецепта — из модели фасада (активный проект, первый рецепт).
    pub fn new(
        project: impl Into<SharedString>,
        facade: Arc<ReadFacade>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut param_inputs = BTreeMap::new();
        for key in create::OPTION_KEYS {
            param_inputs.insert(key.to_string(), cx.new(|cx| InputState::new(window, cx)));
        }
        let (selected_project, selected_recipe) = initial_selections(&facade);
        // Focus-handle'ы клавиатурной навигации (6.5a): Tab-остановки вкладок (порядок
        // `Tab::ALL`) и переключателя темы.
        let mut tab_focus = Vec::new();
        for _ in Tab::ALL {
            tab_focus.push(cx.focus_handle().tab_stop(true));
        }
        let theme_focus = cx.focus_handle().tab_stop(true);
        Self {
            tab: Tab::ALL[0],
            theme: tokens::THEME_DEFAULT,
            project: project.into(),
            facade,
            topic_input: cx.new(|cx| InputState::new(window, cx)),
            brief_input: cx.new(|cx| InputState::new(window, cx)),
            param_inputs,
            selected_project: SharedString::from(selected_project),
            selected_recipe: SharedString::from(selected_recipe),
            create_status: SharedString::new(""),
            queue_status: SharedString::new(""),
            tab_focus,
            theme_focus,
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

    /// Установить тему явно (Home/End у переключателя, срез 6.5b): Home — первая
    /// тема шкалы, End — последняя. Значение slider'а — тема (роль Slider, 6.5b).
    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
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

/// Цвета кнопки выбора: выбранная — на поверхности, остальные — приглушённые
/// (тот же приём, что у строки вкладок).
fn pick_colors(
    selected: bool,
    palette: Palette,
) -> (
    studio_theme::Color,
    studio_theme::Color,
    studio_theme::Color,
) {
    if selected {
        (palette.surface, palette.text, palette.line)
    } else {
        (palette.bg2, palette.muted, palette.bg2)
    }
}

/// Начальный выбор формы «Создать» (задача 6.1b) — из модели фасада, не из UI-литералов:
/// активный проект реестра (`ProjectsView::active`), первый рецепт (`recipes()`).
fn initial_selections(facade: &ReadFacade) -> (String, String) {
    let projects = facade.projects();
    let project = projects
        .projects
        .iter()
        .find(|p| p.id == projects.active)
        .or_else(|| projects.projects.first())
        .map_or_else(String::new, |p| p.name.clone());
    let recipe = facade
        .recipes()
        .first()
        .map_or_else(String::new, |r| r.key.clone());
    (project, recipe)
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
                // Переключатель темы — роль slider (срез 6.5b): значение темы через
                // AccessKit (aria_label с текущим значением), стрелки переключают,
                // Home/End ставят первую/последнюю тему. Клик и Enter/Space — как было (6.5a).
                div()
                    .id("theme-toggle")
                    .role(gpui_kit::Role::Slider)
                    .test_support()
                    .track_focus(&self.theme_focus)
                    .aria_label(format!("Тема: {}", theme_label(self.theme)))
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
                    .on_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, _, cx| {
                        match event.keystroke.key.as_str() {
                            "left" | "right" | "up" | "down" => this.toggle_theme(),
                            "home" => this.set_theme(Theme::Dark),
                            "end" => this.set_theme(Theme::Light),
                            _ => return,
                        }
                        cx.notify();
                    }))
                    .child(format!("Тема: {}", theme_label(self.theme))),
            )
    }

    /// Строка вкладок: выбранная — на поверхности, остальные — приглушённые.
    /// Каждая вкладка — Tab-остановка (6.5a): Tab-порядок + активация Enter/Space.
    fn tab_row(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().gap(step(2));
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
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
                    .track_focus(&self.tab_focus[i])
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

    /// Содержимое вкладки: «Создать» (6.1b) — форма поверх [`ReadFacade`]; «Очередь»
    /// (6.2), «Результаты»/«Сравнить» (6.3), «Настройки»/«Что работает» (6.4) — данные
    /// только через фасад; все шесть вкладок имеют содержимое.
    fn content(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(step(3))
            .p(step(4))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line));
        if self.tab == Tab::Create {
            // Форма «Создать» (6.1b): выбор проекта/рецепта (модель фасада), тема, бриф,
            // разрешённые параметры рецепта, «Поставить в очередь». start/pause/resume/stop
            // НЕТ (правило 4 — ▶ и управление запуском только у владельца).
            panel = panel
                .child(self.project_row(palette, cx))
                .child(self.recipe_row(palette, cx))
                .child(Self::text_input_row(
                    "Тема",
                    "create-topic",
                    &self.topic_input,
                ))
                .child(Self::text_input_row(
                    "Бриф",
                    "create-brief",
                    &self.brief_input,
                ))
                .child(self.param_row(palette, cx))
                .child(Self::submit_button(palette, cx))
                .child(self.create_status_line(palette));
        } else if self.tab == Tab::Queue {
            // «Очередь» (6.2): снимок через фасад (позиции/статусы/группы — из модели),
            // операции владельца (cancel/pause/unpause — только безопасные), ▶ и запуск
            // движков НЕТ (правило 4 — регресс-тест queue_tab_no_start_controls).
            panel = panel
                .child(self.queue_counts_line(palette))
                .child(self.queue_running_line(palette))
                .child(self.queue_rows(palette, cx))
                .child(self.queue_status_line(palette));
        } else if self.tab == Tab::Results {
            // «Результаты» (6.3): галерея файлов через песочницу фасада; произвольные
            // пути не допускаются; превью отложены (честный плейсхолдер, приёмка 6.5).
            panel = panel.child(self.results_content(palette));
        } else if self.tab == Tab::Compare {
            // «Сравнить» (6.3): карточки app\reviews через фасад; отсутствие решения
            // владельца — «ждёт», не автоматический «лучший» (правило 6).
            panel = panel.child(self.compare_content(palette));
        } else if self.tab == Tab::Settings {
            // «Настройки» (6.4): числа и пути из модели фасада (только чтение); правка
            // настроек — отдельная задача 6.4b (валидация + атомарное сохранение).
            panel = panel.child(self.settings_content(palette));
        } else {
            // «Что работает» (6.4): честное «нет данных» (studio-proc вне границы UI);
            // кнопок действий НЕТ (правило 4 — ▶ и запуск движков у владельца).
            panel = panel.child(Self::health_content(palette));
        }
        panel
    }

    /// Строка выбора проекта: имена из `ProjectsView` (модель фасада, не UI-литералы).
    fn project_row(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().gap(step(2));
        for (i, project) in self.facade.projects().projects.iter().enumerate() {
            let name = project.name.clone();
            let label = SharedString::from(name.clone());
            let selected = project.name == *self.selected_project;
            let (bg, fg, line) = pick_colors(selected, palette);
            row = row.child(
                div()
                    .id(format!("project-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label(name.clone())
                    .px(step(4))
                    .py(step(1))
                    .bg(gpui_color(bg))
                    .text_color(gpui_color(fg))
                    .border_1()
                    .border_color(gpui_color(line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_project = SharedString::from(name.clone());
                        cx.notify();
                    }))
                    .child(label),
            );
        }
        row
    }

    /// Строка выбора рецептов: ключ/заголовок из `recipes()` (модель фасада).
    fn recipe_row(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().gap(step(2));
        for (i, recipe) in self.facade.recipes().iter().enumerate() {
            let key = recipe.key.clone();
            let title = recipe.title.clone();
            let selected = recipe.key == *self.selected_recipe;
            let (bg, fg, line) = pick_colors(selected, palette);
            row = row.child(
                div()
                    .id(format!("recipe-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label(title.clone())
                    .px(step(4))
                    .py(step(1))
                    .bg(gpui_color(bg))
                    .text_color(gpui_color(fg))
                    .border_1()
                    .border_color(gpui_color(line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_recipe = SharedString::from(key.clone());
                        cx.notify();
                    }))
                    .child(title),
            );
        }
        row
    }

    /// Текстовый инпут формы: подпись + `Input` (значение читается при submit).
    fn text_input_row(
        label: &'static str,
        id: &'static str,
        input: &Entity<InputState>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(step(1))
            .child(div().text_size(font(1)).child(label))
            .child(Input::new(input).id(id).aria_label(label).w(px(320.)))
    }

    /// Инпуты разрешённых параметров выбранного рецепта (`RecipeInfo::options`):
    /// пул фиксирован ([`create::OPTION_KEYS`]), рендерятся только разрешённые.
    fn param_row(&self, _palette: Palette, _cx: &mut Context<Self>) -> impl IntoElement {
        let mut row = div().flex().flex_col().gap(step(2));
        for key in self.selected_recipe_options() {
            let label = create::option_label(&key);
            if let Some(input) = self.param_inputs.get(&key) {
                row = row.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .child(div().text_size(font(1)).child(label))
                        .child(
                            Input::new(input)
                                .id(format!("create-param-{key}"))
                                .aria_label(label)
                                .w(px(320.)),
                        ),
                );
            }
        }
        row
    }

    /// Кнопка «Поставить в очередь» — единственное действие формы (правило 4: ▶ у владельца).
    fn submit_button(palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("create-submit")
            .role(gpui_kit::Role::Button)
            .test_support()
            .aria_label("Поставить в очередь")
            .px(step(4))
            .py(step(1))
            .bg(gpui_color(palette.surface))
            .text_color(gpui_color(palette.text))
            .border_1()
            .border_color(gpui_color(palette.line))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.submit(cx);
            }))
            .child("Поставить в очередь")
    }

    /// Строка статуса «Создать»: «QUEUED {id}» или ошибка дословно (AccessKit-роль Status).
    fn create_status_line(&self, palette: Palette) -> impl IntoElement {
        div()
            .id("create-status")
            .role(gpui_kit::Role::Status)
            .test_support()
            .aria_label(self.create_status.clone())
            .text_size(font(1))
            .text_color(gpui_color(palette.muted))
            .child(self.create_status.clone())
    }

    /// Опции выбранного рецепта (`RecipeInfo::options`) — форма показывает только их;
    /// рецепт не найден — пустой список (неизвестный рецепт откажет `BuildJob` дословно).
    fn selected_recipe_options(&self) -> Vec<String> {
        self.facade
            .recipes()
            .iter()
            .find(|r| r.key == *self.selected_recipe)
            .map_or_else(Vec::new, |r| r.options.clone())
    }

    /// Постановка в очередь (задача 6.1b): значения из `InputState` → payload →
    /// [`ReadFacade::enqueue`] (`BuildJob` — единая точка входа; дефолт count подставляет
    /// `BuildJob` из `Settings::default_count` — UI число не дублирует). Статус —
    /// «QUEUED {id}» или ошибка дословно ([`create::status_text`]); валидацию UI не дублирует.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let mut params = BTreeMap::new();
        for key in self.selected_recipe_options() {
            if let Some(input) = self.param_inputs.get(&key) {
                params.insert(key, input.read(cx).value().to_string());
            }
        }
        let form = FormData {
            project: self.selected_project.to_string(),
            recipe: self.selected_recipe.to_string(),
            topic: self.topic_input.read(cx).value().to_string(),
            brief: self.brief_input.read(cx).value().to_string(),
            params,
        };
        let result = self.facade.enqueue(&form.to_payload());
        self.create_status = SharedString::from(create::status_text(&result));
        cx.notify();
    }

    // ── «Очередь» (задача 6.2): снимок и операции владельца через фасад ──

    /// Сводка очереди: счётчики из снимка (UI их не вычисляет).
    fn queue_counts_line(&self, palette: Palette) -> impl IntoElement {
        let counts = self.facade.queue_snapshot().counts;
        let mut text = format!(
            "Ожидает: {} · Выполняется: {} · Пауза: {} · Готово: {} · Ошибка: {} · Отменено: {}",
            counts.waiting,
            counts.running,
            counts.paused,
            counts.done,
            counts.error,
            counts.cancelled
        );
        if counts.other > 0 {
            text = format!("{text} · Прочие: {}", counts.other);
        }
        div()
            .id("queue-counts")
            .test_support()
            .aria_label(text.clone())
            .text_size(font(1))
            .text_color(gpui_color(palette.muted))
            .child(text)
    }

    /// «ждёт ▶ владельца»: флаг running только для чтения (▶ нажимает владелец, правило 4).
    fn queue_running_line(&self, palette: Palette) -> impl IntoElement {
        let running = self.facade.queue_snapshot().running;
        let text = if running {
            "▶ запущено (владелец)"
        } else {
            "ждёт ▶ владельца"
        };
        div()
            .id("queue-running")
            .test_support()
            .aria_label(text)
            .text_size(font(1))
            .text_color(gpui_color(palette.muted))
            .child(text)
    }

    /// Строки очереди: позиции/статусы/темы/группы/рецепты из снимка; error-карточка
    /// дословно; операции владельца по строкам (только безопасные). Пустая очередь —
    /// явное пустое состояние (не «здоровый» список).
    fn queue_rows(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.facade.queue_snapshot();
        let mut col = div().flex().flex_col().gap(step(2)).flex_1();
        if snapshot.rows.is_empty() {
            return col.child(
                div()
                    .id("queue-empty")
                    .test_support()
                    .aria_label("Очередь пуста")
                    .text_size(font(2))
                    .text_color(gpui_color(palette.muted))
                    .child("Очередь пуста"),
            );
        }
        for (i, row) in snapshot.rows.iter().enumerate() {
            col = col.child(Self::queue_row(i, row, palette, cx));
        }
        col
    }

    /// Одна строка очереди (6.2): позиция/статус/тема/группа/рецепт из снимка,
    /// error-карточка дословно, кнопки операций владельца (см. `queue_op_buttons`).
    fn queue_row(
        i: usize,
        row: &QueueRow,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Метка строки для AccessKit/тестов: позиция, статус, тема, группа, рецепт.
        let label = format!(
            "#{} {} · {} · {} · {}",
            row.position,
            queue::status_label(&row.status),
            row.topic,
            row.group,
            row.recipe_title
        );
        let mut row_div = div()
            .id(format!("queue-row-{i}"))
            .test_support()
            .aria_label(label)
            .flex()
            .items_center()
            .gap(step(2))
            .p(step(2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .child(div().text_size(font(1)).child(format!("#{}", row.position)))
            .child(
                div()
                    .text_size(font(1))
                    .child(queue::status_label(&row.status)),
            )
            .child(div().text_size(font(1)).child(row.topic.clone()))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(row.group.clone()),
            )
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(row.recipe_title.clone()),
            );
        // Error-карточка (Queue.cs:106) — текст BuildJob дословно.
        if let Some(error) = &row.error {
            row_div = row_div.child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.text))
                    .child(error.clone()),
            );
        }
        row_div.child(Self::queue_op_buttons(i, row, palette, cx))
    }

    /// Кнопки операций владельца по строке (6.2): только безопасные — cancel
    /// (Queue.cs:295–306) и bulk pause/unpause (QueueOps.cs), только не начатые;
    /// ▶ и запуск движков НЕТ (правило 4).
    fn queue_op_buttons(
        i: usize,
        row: &QueueRow,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut ops = div().flex().gap(step(1));
        if queue::row_cancellable(row) {
            let cancel_id = row.id.clone();
            ops = ops.child(
                div()
                    .id(format!("queue-cancel-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label("Отменить")
                    .px(step(2))
                    .py(step(1))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // Ссылка на захваченный id: listener — Fn, не FnOnce.
                        this.cancel_row(&cancel_id, cx);
                    }))
                    .child("Отменить"),
            );
        }
        if queue::row_pausable(row) {
            let pause_id = row.id.clone();
            ops = ops.child(
                div()
                    .id(format!("queue-pause-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label("Пауза")
                    .px(step(2))
                    .py(step(1))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.pause_row(&pause_id, cx);
                    }))
                    .child("Пауза"),
            );
        }
        if queue::row_resumable(row) {
            let resume_id = row.id.clone();
            ops = ops.child(
                div()
                    .id(format!("queue-unpause-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .aria_label("Возобновить")
                    .px(step(2))
                    .py(step(1))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unpause_row(&resume_id, cx);
                    }))
                    .child("Возобновить"),
            );
        }
        ops
    }

    /// Отмена строки (6.2): операция владельца через фасад (Queue.cs:295–306).
    fn cancel_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.cancel(id) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Пауза строки (6.2): операция владельца через фасад (QueueOps.cs `Pause`).
    fn pause_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.bulk_row(id, studio_api::BulkOp::Pause, cx);
    }

    /// Возобновление строки (6.2): операция владельца через фасад (QueueOps.cs `Unpause`).
    fn unpause_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.bulk_row(id, studio_api::BulkOp::Unpause, cx);
    }

    /// Bulk-правка одной строки (6.2): ошибка — дословно в строку статуса.
    fn bulk_row(&mut self, id: &str, op: studio_api::BulkOp, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.bulk(op, &[id.to_string()], "") {
            Ok(outcome) => match outcome.error {
                Some(err) => SharedString::from(err),
                None => SharedString::new(""),
            },
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Строка статуса «Очередь» (6.2): ошибка операции владельца дословно
    /// (AccessKit-роль Status).
    fn queue_status_line(&self, palette: Palette) -> impl IntoElement {
        div()
            .id("queue-status")
            .role(gpui_kit::Role::Status)
            .test_support()
            .aria_label(self.queue_status.clone())
            .text_size(font(1))
            .text_color(gpui_color(palette.muted))
            .child(self.queue_status.clone())
    }

    // ── «Результаты» и «Сравнить» (задача 6.3): данные только через фасад ──

    /// Галерея «Результаты» (6.3): файлы результата задач из снимка очереди — только
    /// через песочницу фасада ([`results::file_status`]); отсутствующий файл явно
    /// помечен, вне песочницы — пометка (не показывается как результат). Пустая
    /// галерея — явное пустое состояние. Превью отложены (честный плейсхолдер).
    fn results_content(&self, palette: Palette) -> impl IntoElement {
        let snapshot = self.facade.queue_snapshot();
        let mut col = div().flex().flex_col().gap(step(2)).flex_1();
        let mut index = 0usize;
        let mut any = false;
        for row in &snapshot.rows {
            for file in &row.files {
                any = true;
                let label = match results::file_status(&self.facade, file) {
                    results::FileStatus::Ok => file.clone(),
                    results::FileStatus::Missing => format!("{file} — файла нет"),
                    results::FileStatus::OutsideSandbox => format!("{file} — вне песочницы"),
                };
                col = col.child(
                    div()
                        .id(format!("result-{index}"))
                        .test_support()
                        .aria_label(label.clone())
                        .text_size(font(1))
                        .child(label),
                );
                index += 1;
            }
        }
        if !any {
            col = col.child(
                div()
                    .id("results-empty")
                    .test_support()
                    .aria_label("Результатов пока нет")
                    .text_size(font(2))
                    .text_color(gpui_color(palette.muted))
                    .child("Результатов пока нет"),
            );
        }
        col
    }

    /// Карточки «Сравнить» (6.3): `app\reviews\<id>.json` через фасад ([`ReadFacade::reviews`]);
    /// отсутствие решения владельца — «ждёт решения владельца», не автоматический
    /// «лучший» (правило 6 — вкус решает человек). Битый файл — причина дословно.
    fn compare_content(&self, palette: Palette) -> impl IntoElement {
        let cards = self.facade.reviews();
        let mut col = div().flex().flex_col().gap(step(2)).flex_1();
        if cards.is_empty() {
            return col.child(
                div()
                    .id("compare-empty")
                    .test_support()
                    .aria_label("Сравнений нет")
                    .text_size(font(2))
                    .text_color(gpui_color(palette.muted))
                    .child("Сравнений нет"),
            );
        }
        for (i, card) in cards.iter().enumerate() {
            let status = if let Some(broken) = &card.broken {
                format!("битый файл: {broken}")
            } else if card.decided {
                "решение принято".to_string()
            } else {
                "ждёт решения владельца".to_string()
            };
            let aria = format!("{} · {} · {}", card.title, card.question, status);
            col = col.child(
                div()
                    .id(format!("review-{i}"))
                    .test_support()
                    .aria_label(aria.clone())
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .child(div().text_size(font(1)).child(card.title.clone()))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child(aria),
                    ),
            );
        }
        col
    }

    // ── «Настройки» и «Что работает» (задача 6.4): данные только через фасад ──

    /// «Настройки» (6.4): строки чисел и путей только для чтения из [`settings::rows`]
    /// (модель фасада — числа из конфига, UI не вычисляет); `load_warning` дословно
    /// (владелец видит причину фолбэка). Контролов правки НЕТ: фасад — read-фасад (6.0b),
    /// правка настроек — отдельная задача 6.4b (валидация + атомарное сохранение).
    fn settings_content(&self, palette: Palette) -> impl IntoElement {
        let view = self.facade.settings_view();
        let mut col = div().flex().flex_col().gap(step(2)).flex_1();
        for row in settings::rows(&view) {
            let aria = format!("{}: {}", row.label, row.value);
            col = col.child(
                div()
                    .id(format!("settings-row-{}", row.key))
                    .test_support()
                    .aria_label(aria)
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(row.label),
                    )
                    .child(div().text_size(font(1)).child(row.value)),
            );
        }
        // Причина фолбэка — во владение: `view` живёт до конца функции, а вид требует
        // 'static (урок E0597: borrow из `view` не может пережить функцию).
        let warning = settings::load_warning(&view).map(str::to_string);
        if let Some(warning) = warning {
            col = col.child(
                div()
                    .id("settings-warning")
                    .test_support()
                    .aria_label(warning.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.text))
                    .child(warning),
            );
        }
        col
    }

    /// «Что работает» (6.4): честное «нет данных» ([`health::no_data_text`]) — не
    /// «здоровый» статус, не выдуманные значения (studio-proc вне границы UI). Кнопок
    /// действий НЕТ: ▶ и запуск движков — действие владельца (правило 4).
    fn health_content(palette: Palette) -> impl IntoElement {
        div()
            .id("health-empty")
            .test_support()
            .aria_label(health::no_data_text())
            .text_size(font(2))
            .text_color(gpui_color(palette.muted))
            .child(health::no_data_text())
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
            .child(self.content(palette, cx))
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

    // Состояние Shell (стартовая вкладка/тема, переключения) проверяется headless-тестами
    // tests/ui.rs: Shell::new требует окно и фасад (задача 6.1b), юнит-тест без окна не собрать.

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
