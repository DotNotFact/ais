//! studio-ui — оболочка приложения студии на `gpui-kit` (фаза 6, задача 6.0).
//!
//! Правило владельца: UI строится ТОЛЬКО на `studio-theme` (токены и шаблоны фазы 5);
//! hex-литералов в этом крейте нет — verify hex-gate валит сборку. Цвета берутся из
//! [`studio_theme::Palette`], шаг отступов — из `studio_theme::tokens`.
//!
//! Каркас — по `docs/UIX.md` §2: **sidebar workspace**, а не верхние вкладки.
//! Регионы: шапка 48, навигация 200 (рейл 56, на узком — нижняя полоса), рабочая
//! область ≥ 320, инспектор 320 (на узком — лист), статус-строка 28. Брейкпоинты —
//! [`layout::Breakpoint`] (375 / 768 / 1280).
//!
//! Данные — только через [`ReadFacade`] (ui → core+theme+api): очередь, рецепты,
//! настройки, проекты, карточки сравнения, список идей «Хочу». ▶ и запуск движков в
//! окне НЕТ (правило 4) — только операции владельца: постановка, пауза, отмена.
//!
//! Окно запускают два входа (задача 6.1a): бинарник `aistudio-rs-ui` и субкоманда
//! `aistudio-rs ui` (studio-cli, D-P6-5). Оба зовут [`run`] — код окна один.

mod app;

pub mod ask;
pub mod chrome;
pub mod command;
pub mod create;
pub mod health;
pub mod layout;
pub mod loader;
pub mod queue;
pub mod results;
pub mod settings;
pub mod wishlist_view;

pub use app::{RunError, WINDOW_HEIGHT_PX, WINDOW_WIDTH_PX, run, run_with_facade};
pub use create::{FormData, OPTION_KEYS, option_label, status_text};
pub use queue::{row_cancellable, row_pausable, row_resumable, status_label};
pub use results::{FileStatus, file_status};

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::test::TestSupportExt;
use gpui_kit::{
    Context, Entity, FocusHandle, Focusable, KeyDownEvent, Render, SharedString, Window, div, px,
    rgb,
};
use studio_api::{KnownQueueStatus, QueueRow, QueueStatus, ReadFacade};
use studio_theme::{Palette, Status, Theme, tokens};

use chrome::Icon;
use command::Action;

/// Семь разделов окна — навигация слева (UIX §1: объекты, а не «модули»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tab {
    /// «Создать» — бриф, рецепт, параметры.
    Create,
    /// «Очередь» — задачи, статусы, операции владельца.
    Queue,
    /// «Результаты» — файлы и запуски.
    Results,
    /// «Сравнить» — карточки вкуса (`app/reviews/`).
    Compare,
    /// «Хочу» — идеи на потом (CRUD, `app/wishlist.json`).
    Wishlist,
    /// «Что работает» — состояние движков и ПК.
    Health,
    /// «Настройки» — числа и пути из `settings.json`.
    Settings,
}

impl Tab {
    /// Порядок разделов в навигации и в Tab-порядке фокуса — один список.
    pub const ALL: [Self; 7] = [
        Self::Create,
        Self::Queue,
        Self::Results,
        Self::Compare,
        Self::Wishlist,
        Self::Health,
        Self::Settings,
    ];

    /// Стабильный id элемента (headless-тесты и хоткеи).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Create => "tab-create",
            Self::Queue => "tab-queue",
            Self::Results => "tab-results",
            Self::Compare => "tab-compare",
            Self::Wishlist => "tab-wishlist",
            Self::Health => "tab-health",
            Self::Settings => "tab-settings",
        }
    }

    /// Подпись раздела (русская, как в C#-студии).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Create => "Создать",
            Self::Queue => "Очередь",
            Self::Results => "Результаты",
            Self::Compare => "Сравнить",
            Self::Wishlist => "Хочу",
            Self::Health => "Что работает",
            Self::Settings => "Настройки",
        }
    }

    /// Пиксельная иконка раздела.
    #[must_use]
    pub const fn icon(self) -> Icon {
        match self {
            Self::Create => Icon::Create,
            Self::Queue => Icon::Queue,
            Self::Results => Icon::Results,
            Self::Compare => Icon::Compare,
            Self::Wishlist => Icon::Wish,
            Self::Health => Icon::Health,
            Self::Settings => Icon::Settings,
        }
    }

    /// Следующий раздел по порядку (стрелка вправо; последний замыкается на первый).
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Create => Self::Queue,
            Self::Queue => Self::Results,
            Self::Results => Self::Compare,
            Self::Compare => Self::Wishlist,
            Self::Wishlist => Self::Health,
            Self::Health => Self::Settings,
            Self::Settings => Self::Create,
        }
    }

    /// Предыдущий раздел по порядку (стрелка влево).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Create => Self::Settings,
            Self::Queue => Self::Create,
            Self::Results => Self::Queue,
            Self::Compare => Self::Results,
            Self::Wishlist => Self::Compare,
            Self::Health => Self::Wishlist,
            Self::Settings => Self::Health,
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

/// Текущее время мс от эпохи — для срока pending-ask (`expires_at_ms` guard).
#[must_use]
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| {
            u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Оболочка окна: шапка, навигация, рабочая область, инспектор, статус-строка.
/// Флаги — состояния слоёв окна (форма, лист, палитра, меню); один enum на четыре
/// независимых слоя был бы ложной связью.
#[allow(clippy::struct_excessive_bools)]
pub struct Shell {
    tab: Tab,
    theme: Theme,
    /// Модель всех экранов: данные — только через фасад.
    facade: Arc<ReadFacade>,
    topic_input: Entity<InputState>,
    brief_input: Entity<InputState>,
    param_inputs: BTreeMap<String, Entity<InputState>>,
    /// Id выбранного проекта из фасада (НЕ имя): в `payload` уходит `projectId`,
    /// который читает `BuildJob`. Имя для показа резолвится
    /// из фасада в месте рендера (инспектор).
    selected_project: SharedString,
    selected_recipe: SharedString,
    create_status: SharedString,
    /// Статус последнего решения по pending-ask (A2-UI).
    ask_status: SharedString,
    /// Панель манифеста харнеса (чужой `harness_block`): скиллы канона,
    /// выбранный набор, собранные файлы и статус.
    harness_skills: Vec<String>,
    harness_selected: Vec<String>,
    harness_files: Vec<(String, String)>,
    harness_dir_input: Entity<InputState>,
    harness_status: SharedString,
    queue_status: SharedString,
    /// Статус экрана «Результаты» (reveal/open папки файла; ошибка — дословно).
    results_status: SharedString,
    /// Выбранная строка очереди (master–detail): id задачи.
    selected_row: Option<String>,
    /// Фильтр очереди по группе (v6); `None` — все группы.
    queue_group: Option<String>,
    /// Форма параметров раскрыта (UIX §4.1: «Изменить» на месте, без модальных окон).
    show_params: bool,
    /// Инспектор открыт листом (компактное и узкое окно).
    inspector_open: bool,
    /// Навигация свёрнута в рейл вручную (v6 кнопка в шапке); на Compact
    /// рейл и так по брейкпоинту — флаг действует только на Wide.
    nav_collapsed: bool,
    /// Инспектор скрыт вручную на Wide (v6 кнопка в шапке).
    inspector_hidden: bool,
    /// Палитра команд открыта (Ctrl+K).
    palette_open: bool,
    palette_input: Entity<InputState>,
    /// Клавиатурный выбор команды палитры (↑↓ + Enter): индекс в текущем
    /// отфильтрованном списке; ввод текста сбрасывает его на первую команду.
    palette_selected: usize,
    /// Тост (автоскрытие 6 с): новые инциденты watchdog со старта окна.
    toast: Option<(String, std::time::Instant)>,
    /// Сколько инцидентов уже учтено тостом/стартом (детект роста в секундном цикле).
    incidents_seen: usize,
    wish_input: Entity<InputState>,
    wish_status: SharedString,
    /// Выбор карточки «Сравнить» (Reviews): файл детали + статус операций.
    compare_selected: Option<String>,
    compare_status: SharedString,
    compare_comment_input: Entity<InputState>,
    /// Правка настроек (6.4b): вводы двух редактируемых полей + статус-строка.
    settings_count_input: Entity<InputState>,
    settings_rewrite_input: Entity<InputState>,
    settings_status: SharedString,
    tab_focus: Vec<FocusHandle>,
    theme_focus: FocusHandle,
    /// Tab-остановки кнопок шапки (v6 рейл/инспектор): клавиатурный путь
    /// Enter/Space — как у вкладок (ревью №2: без них кнопки были mouse-only).
    nav_focus: FocusHandle,
    inspector_focus: FocusHandle,
    /// Пул Tab-остановок контентных кнопок (хелперы `button`/`chip_button`/
    /// `group_chip` и точечные контролы), ключуемый СТАБИЛЬНЫМ id контрола
    /// (`alloc_focus`): ключ включает id связанной сущности там, где кнопка
    /// действует на выбранный объект (деталь очереди — id строки задачи,
    /// карточки — id элемента/файла). Хэндл одного контрола переживает
    /// смену дерева: появление/исчезновение соседей и смена выбора не
    /// перепривязывают фокус на чужой контрол. Пул растёт по требованию —
    /// лимита нет (худшие экраны: «Сравнить» 9 кнопок на элемент детали,
    /// очередь — по кнопке на строку; все укладываются по факту ключей).
    dyn_focus: RefCell<BTreeMap<String, FocusHandle>>,
}

impl Shell {
    /// Оболочка на тёмной теме (тема по умолчанию — `studio_theme::THEME_DEFAULT`).
    pub fn new(facade: Arc<ReadFacade>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut param_inputs = BTreeMap::new();
        for key in create::OPTION_KEYS {
            param_inputs.insert(key.to_string(), cx.new(|cx| InputState::new(window, cx)));
        }
        let (selected_project, selected_recipe) = initial_selections(&facade);
        let mut tab_focus = Vec::new();
        for _ in Tab::ALL {
            tab_focus.push(cx.focus_handle().tab_stop(true));
        }
        let theme_focus = cx.focus_handle().tab_stop(true);
        let nav_focus = cx.focus_handle().tab_stop(true);
        let inspector_focus = cx.focus_handle().tab_stop(true);
        // Live-обновление: снимок фасада читается при рендере, но перерендер без
        // этого цикла никто не инициировал (статусы/процент замерли до клика/F5).
        // Паттерн gpui/git (gpui-pre 0.3.14 `Context::spawn` + `background_executor().timer`,
        // образец — carousel state gpui-component): цикл умирает сам, когда WeakEntity
        // оболочки не апгрейдится (окно закрыто) — спама после закрытия нет.
        cx.spawn(async move |this, cx| {
            loop {
                // Задержка тика — политика loader::repaint_delay: 250 мс, пока
                // идёт задача и анимации разрешены (конвейер движется живо),
                // иначе 1 с (тосты/health дёшевы). Активность окна здесь не
                // спросить (нет Window) — считаем активным; флаг окна оставит
                // себе отдельную задачу, если появится.
                let Some(entity) = this.upgrade() else {
                    break;
                };
                let delay = entity.update(cx, |this, _| {
                    loader::repaint_delay(
                        this.facade.any_running(),
                        this.facade.animations_enabled(),
                        true,
                    )
                });
                cx.background_executor().timer(delay).await;
                let Some(this) = this.upgrade() else {
                    break;
                };
                this.update(cx, |this, cx| {
                    this.check_incidents_toast();
                    cx.notify();
                });
            }
        })
        .detach();
        // Стартовый тост: инциденты из прошлых запусков видны сразу, а не только в health.
        let incidents_total = facade.incidents_health().total;
        let toast = (incidents_total > 0).then(|| {
            (
                format!(
                    "Инцидентов watchdog из прошлых запусков: {incidents_total} — журнал logs/incidents.jsonl"
                ),
                std::time::Instant::now(),
            )
        });
        let harness_skills = facade.harness_skills().unwrap_or_default();
        Self {
            tab: Tab::ALL[0],
            theme: tokens::THEME_DEFAULT,
            facade,
            topic_input: cx.new(|cx| InputState::new(window, cx)),
            brief_input: cx.new(|cx| InputState::new(window, cx)),
            param_inputs,
            selected_project: SharedString::from(selected_project),
            selected_recipe: SharedString::from(selected_recipe),
            create_status: SharedString::new(""),
            ask_status: SharedString::new(""),
            harness_skills,
            harness_selected: Vec::new(),
            harness_files: Vec::new(),
            harness_dir_input: cx.new(|cx| InputState::new(window, cx)),
            harness_status: SharedString::new(""),
            queue_status: SharedString::new(""),
            results_status: SharedString::new(""),
            selected_row: None,
            queue_group: None,
            show_params: true,
            inspector_open: false,
            nav_collapsed: false,
            inspector_hidden: false,
            palette_open: false,
            palette_input: cx.new(|cx| InputState::new(window, cx)),
            palette_selected: 0,
            toast,
            incidents_seen: incidents_total,
            wish_input: cx.new(|cx| InputState::new(window, cx)),
            wish_status: SharedString::new(""),
            compare_selected: None,
            compare_status: SharedString::new(""),
            compare_comment_input: cx.new(|cx| InputState::new(window, cx)),
            settings_count_input: cx.new(|cx| InputState::new(window, cx)),
            settings_rewrite_input: cx.new(|cx| InputState::new(window, cx)),
            settings_status: SharedString::new(""),
            tab_focus,
            theme_focus,
            nav_focus,
            inspector_focus,
            dyn_focus: RefCell::new(BTreeMap::new()),
        }
    }

    /// Текущий раздел.
    #[must_use]
    pub const fn tab(&self) -> Tab {
        self.tab
    }

    /// Текущая тема.
    #[must_use]
    pub const fn theme(&self) -> Theme {
        self.theme
    }

    /// Палитра текущей темы (единственный источник цветов UI).
    #[must_use]
    pub const fn palette(&self) -> Palette {
        Palette::for_theme(self.theme)
    }

    /// Выбрать раздел (то же, что клик по навигации).
    pub const fn select(&mut self, tab: Tab) {
        self.tab = tab;
    }

    /// Переключить тему.
    pub const fn toggle_theme(&mut self) {
        self.theme = match self.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
    }

    /// Установить тему явно (Home/End у переключателя).
    pub const fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
    }

    /// Строка статуса: раздел + тема (её читает headless-тест).
    #[must_use]
    pub fn status_text(&self) -> SharedString {
        SharedString::from(format!(
            "{} · {}",
            self.tab.label(),
            theme_label(self.theme)
        ))
    }

    /// Тост по росту числа инцидентов watchdog (секундный цикл окна): новые записи
    /// в журнале всплывают один раз и гаснут через 6 секунд; стартовая пачка — в `new()`.
    fn check_incidents_toast(&mut self) {
        let total = self.facade.incidents_health().total;
        if total > self.incidents_seen {
            let n = total - self.incidents_seen;
            self.incidents_seen = total;
            self.toast = Some((
                format!("Watchdog: новых инцидентов {n} — подробности в «Что работает»"),
                std::time::Instant::now(),
            ));
        }
        if self
            .toast
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(6))
        {
            self.toast = None;
        }
    }

    /// Tab-остановка контрола по стабильному ключу: тот же ключ — тот же
    /// хэндл во всех кадрах (фокус не перепривязывается при смене дерева);
    /// новый ключ создаёт хэндл по требованию. Ключ обязан включать id
    /// связанной сущности, если контрол действует на выбранный объект
    /// (напр. `detail-cancel:<id строки>`): иначе после смены выбора тот же
    /// хэндл сядет на кнопку другой задачи.
    fn alloc_focus(&self, cx: &Context<Self>, key: &str) -> FocusHandle {
        self.dyn_focus
            .borrow_mut()
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone()
    }

    /// Индекс текущего раздела в [`Tab::ALL`].
    fn tab_index(&self) -> usize {
        Tab::ALL
            .iter()
            .position(|tab| *tab == self.tab)
            .unwrap_or(0)
    }

    /// Открыть палитру команд и отдать ей фокус.
    fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = true;
        self.palette_selected = 0;
        let handle = self.palette_input.read(cx).focus_handle(cx);
        handle.focus(window, cx);
        cx.notify();
    }

    /// Закрыть палитру; фокус возвращается на раздел-источник (UIX §5).
    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = false;
        let index = self.tab_index();
        self.tab_focus[index].focus(window, cx);
        cx.notify();
    }

    /// Клавиатура окна: Ctrl+K — палитра, Ctrl+1…7 — разделы, F5 — обновить
    /// снимок, Esc — закрыть слой; в палитре ↑↓/Enter ведут выбор команды.
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if event.keystroke.modifiers.control {
            if key == "k" {
                self.open_palette(window, cx);
                return;
            }
            // Ctrl+Enter: поставить задачу из «Создать» (v6; та же кнопка,
            // что «Поставить в очередь» — ▶ движкам это не запускает).
            if key == "enter" {
                if self.tab == Tab::Create {
                    self.submit(cx);
                }
                return;
            }
            if let Some(digit) = key.chars().next().and_then(|c| c.to_digit(10)) {
                if digit >= 1 {
                    let index = (digit - 1) as usize;
                    if let Some(tab) = Tab::ALL.get(index).copied() {
                        self.tab = tab;
                        // Фокус — на выбранный раздел (как run_action палитры):
                        // иначе он остаётся на старом контроле поверх нового экрана.
                        self.tab_focus[index].focus(window, cx);
                        cx.notify();
                    }
                }
                return;
            }
        }
        // F5 (UIX §6): обновить снимок. Фасад читает данные при каждом
        // рендере (снапшоты очереди/проектов/настроек — живые), поэтому
        // принудительный кадр и есть перезагрузка снимка.
        if key == "f5" {
            cx.notify();
            return;
        }
        // Клавиатурный выбор команды палитры: ↑↓ двигают выбор (кламп),
        // Enter выполняет, прочие клавиши (печать фильтра) сбрасывают
        // выбор на первую команду. Esc — общий блок ниже.
        if self.palette_open {
            let query = self.palette_input.read(cx).value().to_string();
            let found = command::filter(&query);
            match key {
                "down" => {
                    if !found.is_empty() {
                        self.palette_selected = (self.palette_selected + 1).min(found.len() - 1);
                    }
                    cx.notify();
                    return;
                }
                "up" => {
                    self.palette_selected = self.palette_selected.saturating_sub(1);
                    cx.notify();
                    return;
                }
                "enter" => {
                    if let Some(command) =
                        found.get(self.palette_selected.min(found.len().saturating_sub(1)))
                    {
                        let action = command.action;
                        self.run_action(action, window, cx);
                    }
                    return;
                }
                "escape" => {}
                _ => {
                    self.palette_selected = 0;
                }
            }
        }
        // Роуминг по очереди (UIX §6, v6): ↑/↓/Home/End двигают выбор.
        // Фокус на пилюле темы — стрелки её (toggle), не очереди.
        if self.tab == Tab::Queue && !self.theme_focus.is_focused(window) {
            let direction = match key {
                "down" => Some(queue::Roam::Down),
                "up" => Some(queue::Roam::Up),
                "home" => Some(queue::Roam::Home),
                "end" => Some(queue::Roam::End),
                _ => None,
            };
            if let Some(direction) = direction {
                let snapshot = self.facade.queue_snapshot();
                let visible: Vec<&QueueRow> = snapshot
                    .rows
                    .iter()
                    .filter(|row| queue::row_matches_group(row, self.queue_group.as_deref()))
                    .collect();
                let current = self
                    .selected_row
                    .as_ref()
                    .and_then(|id| visible.iter().position(|row| &row.id == id))
                    .or(if visible.is_empty() { None } else { Some(0) });
                if let Some(index) = queue::roam(current, visible.len(), direction) {
                    self.selected_row = Some(visible[index].id.clone());
                    cx.notify();
                }
                return;
            }
        }
        if key == "escape" {
            if self.palette_open {
                self.close_palette(window, cx);
            } else if self.inspector_open {
                self.inspector_open = false;
                cx.notify();
            }
        }
    }

    /// Выполнить команду палитры.
    fn run_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Go(tab) => self.tab = tab,
            Action::ToggleTheme => self.toggle_theme(),
        }
        self.palette_open = false;
        let index = self.tab_index();
        self.tab_focus[index].focus(window, cx);
        cx.notify();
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

/// Русское склонение по числу: 1 файл, 2 файла, 5 файлов.
pub(crate) fn plural_ru(
    n: usize,
    one: &'static str,
    few: &'static str,
    many: &'static str,
) -> &'static str {
    let n100 = n % 100;
    let n10 = n % 10;
    if (11..=14).contains(&n100) {
        many
    } else if n10 == 1 {
        one
    } else if (2..=4).contains(&n10) {
        few
    } else {
        many
    }
}

/// Поле ввода в цветах темы: тёмная тема не должна показывать белые прямоугольники.
fn field(
    input: &Entity<InputState>,
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    palette: Palette,
) -> impl IntoElement {
    Input::new(input)
        .id(id)
        .aria_label(label.into())
        .px(step(2))
        .py(step(1))
        .bg(gpui_color(palette.surface))
        .text_color(gpui_color(palette.text))
        .border_1()
        .border_color(gpui_color(palette.line))
        .w_full()
}

/// Начальный выбор формы «Создать» — из модели фасада, не из UI-литералов.
/// Проект — ID активного из реестра: payload шлёт `projectId` (его читает
/// `BuildJob`), имя фасаду резолва не нужно.
fn initial_selections(facade: &ReadFacade) -> (String, String) {
    let projects = facade.projects();
    let project = projects
        .projects
        .iter()
        .find(|p| p.id == projects.active)
        .or_else(|| projects.projects.first())
        .map_or_else(String::new, |p| p.id.clone());
    let recipe = facade
        .recipes()
        .first()
        .map_or_else(String::new, |r| r.key.clone());
    (project, recipe)
}

/// Статус строки очереди в языке темы (лампа: один цвет — один смысл).
const fn row_status(status: &QueueStatus) -> Status {
    match status {
        QueueStatus::Known(KnownQueueStatus::Running) => Status::Generating,
        QueueStatus::Known(KnownQueueStatus::Done) => Status::Ok,
        QueueStatus::Known(KnownQueueStatus::Error) => Status::Err,
        QueueStatus::Known(KnownQueueStatus::Cancelled) => Status::Cancelled,
        QueueStatus::Known(KnownQueueStatus::Waiting | KnownQueueStatus::Paused)
        | QueueStatus::Other(_) => Status::Pending,
    }
}

/// Прогресс идущей одиночной задачи из снимка: «стадия · N%» (поля percent/stage
/// фасада, C# Live). `None`, когда percent не задан (не идёт / нет Live-данных).
fn row_progress_text(row: &QueueRow) -> Option<String> {
    let percent = row.percent?;
    let stage = row.stage.as_deref().unwrap_or("—");
    Some(format!("{stage} · {:.0}%", percent.round()))
}

/// Кнопка оболочки: 1 px граница, наведение светлее, primary — акцентная рамка 2 px.
/// `big` — `.btn.big` v6 (16rem × 3rem, только постановка в очередь).
/// `focus` — Tab-остановка этого кадра (`Shell::alloc_focus`): с ней
/// `track_focus` + `on_click` активируется с клавиатуры (Enter/Space),
/// как у кнопок шапки; визуально фокус не отличается (паритет шапки).
#[allow(clippy::too_many_arguments)]
fn button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    primary: bool,
    big: bool,
    focus: &FocusHandle,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    let mut base = div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .test_support()
        .track_focus(focus)
        .px(step(3))
        .py(step(2))
        // v6 .btn.primary: акцент-заливка + on_accent текст (не рамка).
        .bg(gpui_color(if primary {
            palette.accent
        } else {
            palette.bg2
        }))
        .text_color(gpui_color(if primary {
            palette.on_accent
        } else {
            palette.text
        }))
        .border_1()
        .border_color(gpui_color(if primary {
            palette.accent
        } else {
            palette.line
        }))
        .cursor_pointer()
        .hover(|style| style.border_color(gpui_color(palette.muted)))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(label.into());
    if primary {
        base = base.border_2();
    }
    if big {
        // v6 min-width 16rem; min 200px + shrink — на окне ~320px ряд не рвётся.
        base = base
            .w(px(256.))
            .min_w(px(200.))
            .flex_shrink_1()
            .text_size(font(3))
            .h(px(48.))
            .flex()
            .items_center()
            .justify_center();
    }
    base
}

/// Малая кнопка строки очереди: текст 10 px, отступы 8/2 — не сжимает строку.
/// `focus` — Tab-остановка кадра, как у `button`.
fn chip_button(
    id: impl Into<gpui_kit::ElementId>,
    label: &'static str,
    palette: Palette,
    focus: &FocusHandle,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .test_support()
        .track_focus(focus)
        .px(step(2))
        .py(step(1))
        .text_size(font(0))
        .bg(gpui_color(palette.bg2))
        .text_color(gpui_color(palette.text))
        .border_1()
        .border_color(gpui_color(palette.line))
        .cursor_pointer()
        .hover(|style| style.border_color(gpui_color(palette.muted)))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(label)
}

/// Чип фильтра по группе (v6): активный — акцентная рамка и текст.
/// `focus` — Tab-остановка кадра, как у `button`.
fn group_chip(
    id: impl Into<gpui_kit::ElementId>,
    label: SharedString,
    active: bool,
    palette: Palette,
    focus: &FocusHandle,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .test_support()
        .track_focus(focus)
        .aria_label(format!("Группа: {label}"))
        .px(step(2))
        .py(step(1))
        .text_size(font(0))
        .bg(gpui_color(palette.bg2))
        .text_color(gpui_color(if active {
            palette.accent
        } else {
            palette.text
        }))
        .border_1()
        .border_color(gpui_color(if active {
            palette.accent
        } else {
            palette.line
        }))
        .cursor_pointer()
        .hover(|style| style.border_color(gpui_color(palette.muted)))
        .on_click(cx.listener(move |this, _, window, cx| handler(this, window, cx)))
        .child(label)
}

impl Shell {
    // ── Шапка ──

    /// Шапка 48 px: логотип, палитра команд, тема (селектора проекта в шапке нет — решение владельца 13.12.2026).
    fn header(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let row = div()
            .id("header")
            .flex()
            .items_center()
            .gap(step(2))
            .h(px(layout::HEADER_PX))
            .px(px(16.))
            .bg(gpui_color(palette.bg2))
            .border_b_1()
            .border_color(gpui_color(palette.line))
            .child(chrome::logo(palette))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(font(1)).child("AI STUDIO"))
                    // На узком окне подпись под логотипом скрыта — место кнопкам.
                    .when(bp != layout::Breakpoint::Narrow, |col| {
                        col.child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(palette.muted))
                                .child("RUST · GPUI"),
                        )
                    }),
            );
        row.child(div().flex_1())
            // v6: сворачивание навигации и инспектора кнопками шапки
            // (на Narrow навигация — нижняя полоса, рейл не нужен).
            .when(bp != layout::Breakpoint::Narrow, |row| {
                row.child(self.nav_toggle_button(palette, cx))
            })
            .when(bp == layout::Breakpoint::Wide, |row| {
                row.child(self.inspector_toggle_button(palette, cx))
            })
            .child(
                div()
                    .id("command-open")
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&self.alloc_focus(cx, "command-open"))
                    .aria_label("Команды")
                    .flex()
                    .items_center()
                    .gap(step(1))
                    .px(step(3))
                    .py(step(2))
                    .bg(gpui_color(palette.bg2))
                    .text_color(gpui_color(palette.text))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    .hover(|style| style.border_color(gpui_color(palette.muted)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_palette(window, cx);
                    }))
                    .child(div().text_size(font(1)).child("Команды"))
                    .when(bp != layout::Breakpoint::Narrow, |button| {
                        button.child(chrome::kbd("Ctrl K", palette))
                    }),
            )
            .child(self.theme_toggle(palette, bp, cx))
    }

    /// Кнопка сворачивания навигации в рейл (v6 `#railBtn`, шапка).
    fn nav_toggle_button(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("nav-toggle")
            .role(gpui_kit::Role::Button)
            .test_support()
            .track_focus(&self.nav_focus)
            .aria_label(if self.nav_collapsed {
                "Навигация: развернуть"
            } else {
                "Навигация: свернуть"
            })
            .flex()
            .items_center()
            .px(step(2))
            .py(step(1))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.nav_collapsed = !this.nav_collapsed;
                cx.notify();
            }))
            .child(chrome::icon(
                chrome::Icon::Rail,
                if self.nav_collapsed {
                    palette.accent
                } else {
                    palette.muted
                },
                palette.bg2,
            ))
    }

    /// Кнопка скрытия инспектора (v6 `#inspBtn`, шапка, только Wide).
    fn inspector_toggle_button(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("inspector-toggle")
            .role(gpui_kit::Role::Button)
            .test_support()
            .track_focus(&self.inspector_focus)
            .aria_label(if self.inspector_hidden {
                "Инспектор: показать"
            } else {
                "Инспектор: скрыть"
            })
            .flex()
            .items_center()
            .px(step(2))
            .py(step(1))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.inspector_hidden = !this.inspector_hidden;
                cx.notify();
            }))
            .child(chrome::icon(
                chrome::Icon::Inspector,
                if self.inspector_hidden {
                    palette.accent
                } else {
                    palette.muted
                },
                palette.bg2,
            ))
    }

    /// Переключатель темы (`PillSwitch` v6, шаблон 4): роль Slider, трек+куб;
    /// стрелки — toggle, Home — тёмная, End — светлая (тесты 6.5b).
    fn theme_toggle(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("theme-toggle")
            .role(gpui_kit::Role::Slider)
            .test_support()
            .track_focus(&self.theme_focus)
            .aria_label(format!("Тема: {}", theme_label(self.theme)))
            .px(step(2))
            .py(step(1))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_theme();
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "left" | "right" | "up" | "down" => this.toggle_theme(),
                    "home" => this.set_theme(Theme::Dark),
                    "end" => this.set_theme(Theme::Light),
                    _ => return,
                }
                cx.notify();
            }))
            // PillSwitch (v6, шаблон 4): трек 1px + куб акцент темы;
            // куб справа в тёмной, слева в светлой. Скругление трека
            // 999px из макета не переносим — бан >4px (studio-ui AGENTS).
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .id("theme-pill-track")
                            .test_support()
                            .w(px(36.))
                            .h(px(18.))
                            .p(px(1.))
                            .flex()
                            .items_center()
                            .bg(gpui_color(palette.bg))
                            .border_1()
                            .border_color(gpui_color(palette.line))
                            .when(self.theme == Theme::Dark, |track| {
                                track.child(div().flex_1()).child(
                                    div()
                                        .w(px(14.))
                                        .h(px(14.))
                                        .flex_shrink_0()
                                        .bg(gpui_color(palette.accent)),
                                )
                            })
                            .when(self.theme == Theme::Light, |track| {
                                track.child(
                                    div()
                                        .w(px(14.))
                                        .h(px(14.))
                                        .flex_shrink_0()
                                        .bg(gpui_color(palette.accent)),
                                )
                            }),
                    )
                    // На узком окне — только трек, имя темы в aria_label.
                    .when(bp != layout::Breakpoint::Narrow, |row| {
                        row.child(div().text_size(font(1)).child(theme_label(self.theme)))
                    }),
            )
    }

    // ── Навигация ──

    /// Навигация слева: 200 px с подписями, 56 px рейлом на компактном окне.
    fn sidebar(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut col = div()
            .id("sidebar")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(1))
            .w(px(bp.nav_width()))
            .flex_shrink_0()
            .p(step(2))
            .bg(gpui_color(palette.bg2))
            .border_r_1()
            .border_color(gpui_color(palette.line));
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            col = col.child(self.nav_item(tab, i, palette, bp, cx));
        }
        col.child(div().flex_1())
            .child(chrome::dither_rule(palette, bp.dither_cells()))
    }

    /// Один пункт навигации: иконка, подпись (кроме рейла), счётчик ожидающих.
    fn nav_item(
        &self,
        tab: Tab,
        index: usize,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let selected = tab == self.tab;
        let bg = if selected {
            palette.surface
        } else {
            palette.bg2
        };
        let fg = if selected {
            palette.text
        } else {
            palette.muted
        };
        let icon_color = if selected {
            palette.accent
        } else {
            palette.muted
        };
        let mut item = div()
            .id(tab.id())
            .role(gpui_kit::Role::Button)
            .test_support()
            .track_focus(&self.tab_focus[index])
            .aria_label(tab.label())
            .flex()
            .items_center()
            .gap(step(2))
            .h(px(40.))
            .px(step(2))
            .bg(gpui_color(bg))
            .text_color(gpui_color(fg))
            .cursor_pointer()
            .hover(|style| style.bg(gpui_color(palette.surface)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                cx.notify();
            }))
            .child(chrome::icon(tab.icon(), icon_color, bg));
        if bp == layout::Breakpoint::Compact {
            item = item.justify_center().px(px(0.));
        } else {
            item = item.child(div().text_size(font(2)).child(tab.label()));
            if tab == Tab::Queue {
                let waiting = self.facade.queue_snapshot().counts.waiting;
                if waiting > 0 {
                    item = item.child(div().flex_1()).child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.accent))
                            .child(format!("{waiting}")),
                    );
                }
            }
        }
        item
    }

    /// Нижняя полоса навигации на узком окне (375 px): шесть иконок 44 px.
    fn bottom_nav(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let mut row = div()
            .id("bottom-nav")
            .test_support()
            .flex()
            .items_center()
            .h(px(layout::TOUCH_MIN_PX + 12.0))
            .px(step(1))
            .bg(gpui_color(palette.bg2))
            .border_t_1()
            .border_color(gpui_color(palette.line));
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            let selected = tab == self.tab;
            let bg = if selected {
                palette.surface
            } else {
                palette.bg2
            };
            let icon_color = if selected {
                palette.accent
            } else {
                palette.muted
            };
            row = row.child(
                div()
                    .id(tab.id())
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&self.tab_focus[i])
                    .aria_label(tab.label())
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .h(px(layout::TOUCH_MIN_PX))
                    .bg(gpui_color(bg))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tab = tab;
                        cx.notify();
                    }))
                    .child(chrome::icon(tab.icon(), icon_color, bg)),
            );
        }
        row
    }

    // ── Рабочая область ──

    /// Рабочая область: заголовок раздела и экран.
    fn work_area(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut area = div()
            .id("work")
            .test_support()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(layout::WORK_MIN_PX))
            .min_h(px(0.))
            .gap(step(4))
            .p(px(bp.pad()))
            .overflow_y_scroll();
        if bp != layout::Breakpoint::Wide {
            // Кнопка по ширине текста, не во всю рабочую область.
            area = area.child(div().flex().w(px(220.)).child(button(
                "inspector-open",
                "Что будет использовано",
                palette,
                false,
                false,
                &self.alloc_focus(cx, "inspector-open"),
                cx,
                |this, _, cx| {
                    this.inspector_open = !this.inspector_open;
                    cx.notify();
                },
            )));
        }
        // Pending-ask баннер (A2-UI): список guard читается в рендере — тот же
        // ритм, что у снимков фасада (секундный цикл окна), без своего поллинга.
        area = area.child(self.pending_banner(palette, cx));
        area.child(self.screen(palette, bp, cx))
    }

    /// Баннер висящих запросов разрешения: актор, действие, превью и срок
    /// по каждому + «Разрешить»/«Отклонить» (решение — `resolve_pending`
    /// guard фасада, канал `"ui"`). Нет pending и статуса — пуст.
    fn pending_banner(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let asks = self.facade.guard().list_pending_asks();
        let mut col = div().flex().flex_col().gap(step(2));
        if ask::banner_visible(&asks) {
            col = col.child(
                div()
                    .id("pending-ask-title")
                    .test_support()
                    .aria_label("Запросы разрешения владельца ожидают решения")
                    .text_size(font(1))
                    .text_color(gpui_color(palette.accent))
                    .child("Запросы разрешения — ждут решения владельца"),
            );
            let now = now_ms();
            for ask_item in &asks {
                let row = ask::pending_row_text(ask_item, now);
                let allow_id = format!("pending-ask-allow-{}", ask_item.id);
                let deny_id = format!("pending-ask-deny-{}", ask_item.id);
                let resolve_id = ask_item.id.clone();
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .p(step(2))
                        .border_1()
                        .border_color(gpui_color(palette.accent))
                        .child(
                            div()
                                .id(format!("pending-ask-{}", ask_item.id))
                                .test_support()
                                .aria_label(row.clone())
                                .text_size(font(1))
                                .child(row),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(step(2))
                                .child(button(
                                    allow_id.clone(),
                                    "Разрешить",
                                    palette,
                                    false,
                                    false,
                                    &self.alloc_focus(cx, &allow_id),
                                    cx,
                                    {
                                        let resolve_id = resolve_id.clone();
                                        move |this, _, cx| {
                                            this.resolve_ask(&resolve_id, true, cx);
                                        }
                                    },
                                ))
                                .child(button(
                                    deny_id.clone(),
                                    "Отклонить",
                                    palette,
                                    false,
                                    false,
                                    &self.alloc_focus(cx, &deny_id),
                                    cx,
                                    move |this, _, cx| {
                                        this.resolve_ask(&resolve_id, false, cx);
                                    },
                                )),
                        ),
                );
            }
        }
        if !self.ask_status.is_empty() {
            col = col.child(
                div()
                    .id("pending-ask-status")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .aria_label(self.ask_status.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(self.ask_status.clone()),
            );
        }
        col
    }

    /// Решение владельца по одному pending-ask через guard фасада.
    fn resolve_ask(&mut self, id: &str, allow: bool, cx: &mut Context<Self>) {
        let result = self.facade.guard().resolve_pending("ui", id, allow);
        self.ask_status = SharedString::from(ask::resolve_status_text(&result));
        cx.notify();
    }

    /// Экран текущего раздела.
    fn screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        match self.tab {
            Tab::Create => self.create_screen(palette, bp, cx).into_any_element(),
            Tab::Queue => self.queue_screen(palette, bp, cx).into_any_element(),
            Tab::Results => self.results_screen(palette, bp, cx).into_any_element(),
            Tab::Compare => self.compare_screen(palette, cx).into_any_element(),
            Tab::Wishlist => self.wish_screen(palette, cx).into_any_element(),
            Tab::Health => self.health_screen(palette).into_any_element(),
            Tab::Settings => self.settings_screen(palette, bp, cx).into_any_element(),
        }
    }

    /// Заголовок экрана: надзаголовок, название, одна строка смысла.
    fn screen_title(
        palette: Palette,
        eyebrow: &'static str,
        title: &'static str,
        sub: impl Into<SharedString>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(step(1))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(eyebrow),
            )
            .child(div().text_size(font(5)).child(title))
            .child(
                div()
                    .text_size(font(2))
                    .text_color(gpui_color(palette.muted))
                    .child(sub.into()),
            )
    }

    // ── «Создать» ──

    /// Экран «Создать»: текст задачи, список рецептов, параметры, одна кнопка.
    fn create_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let recipe = self.selected_recipe_info();
        let sub = match &recipe {
            Some(recipe) => format!("{} · {}", recipe.title, recipe.eta),
            None => "Выбери рецепт — он определит модель и время".to_string(),
        };
        div()
            .flex()
            .flex_col()
            .gap(step(4))
            .child(Self::screen_title(
                palette,
                "AI STUDIO / NO. 07 · RUST GPUI",
                "Новая задача",
                sub,
            ))
            .child(Self::text_field(
                "Тема",
                "create-topic",
                &self.topic_input,
                palette,
            ))
            // Бриф + генератор (A1-UI) одной строкой: кнопка рядом с полем,
            // высота экрана не растёт (submit остаётся в кадре). Идея из брифа →
            // фасадный `generate_prompt` (kind по рецепту) → результат
            // подставляется в бриф (поле остаётся редактируемым); ошибка —
            // дословно в create-status ниже.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .child(div().text_size(font(1)).child("Бриф"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(step(2))
                            .child(div().flex_1().min_w(px(0.)).child(field(
                                &self.brief_input,
                                "create-brief",
                                "Бриф",
                                palette,
                            )))
                            .child(button(
                                "create-generate",
                                "Сгенерировать промпт",
                                palette,
                                false,
                                false,
                                &self.alloc_focus(cx, "create-generate"),
                                cx,
                                |this, window, cx| {
                                    this.generate_prompt(window, cx);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("РЕЦЕПТ"),
            )
            .child(self.recipe_list(palette, bp, cx))
            .child(self.params_block(palette, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    // Большая primary-кнопка (v6 `.btn.big`: 16rem × 3rem).
                    .child(button(
                        "create-submit",
                        "Поставить в очередь",
                        palette,
                        true,
                        true,
                        &self.alloc_focus(cx, "create-submit"),
                        cx,
                        |this, _, cx| {
                            this.submit(cx);
                        },
                    ))
                    // На узком окне подсказка скрыта — место большой кнопке.
                    .when(bp != layout::Breakpoint::Narrow, |row| {
                        row.child(chrome::kbd("Ctrl Enter", palette))
                    }),
            )
            .child(
                div()
                    .id("create-status")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .aria_label(self.create_status.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(self.create_status.clone()),
            )
            // Панель манифеста харнеса — чужая harness_block (решение
            // интегратора): после статуса формы, чтобы submit оставалась
            // видна без скролла; внутренности блока — не мои, не трогаю.
            .child(self.harness_block(palette, cx))
    }
    /// Генерация промпта по текущему брифу через фасад; результат — в бриф
    /// (поле остаётся редактируемым), ошибка — дословно в `create_status`.
    fn generate_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let brief = self.brief_input.read(cx).value().to_string();
        let kind = self
            .selected_recipe_info()
            .map_or("task", |recipe| create::generate_kind(recipe.kind));
        let result = self.facade.generate_prompt(&brief, kind);
        let mut brief = brief;
        let status = create::apply_generated_prompt(&mut brief, &result);
        if result.is_ok() {
            self.brief_input.update(cx, |input, cx| {
                input.set_value(brief, window, cx);
            });
        }
        self.create_status = SharedString::from(status);
        cx.notify();
    }

    /// Текстовое поле: подпись над полем (подсказка — в подписи, не внутри).
    fn text_field(
        label: &'static str,
        id: &'static str,
        input: &Entity<InputState>,
        palette: Palette,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(step(1))
            .child(div().text_size(font(1)).child(label))
            .child(field(input, id, label, palette))
    }

    /// Панель harness (H5–H6 MVP): чекбоксы скиллов канона, каталог записи,
    /// «Собрать» (манифест) и «Записать» (apply внутри `AiRoot`). Логика — в фасаде;
    /// здесь только показ и клики.
    fn harness_block(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let mut list = div().flex().flex_col().gap(step(1));
        for skill in &self.harness_skills {
            let on = self.harness_selected.iter().any(|s| s == skill);
            let mark = if on { "☑" } else { "☐" };
            let id = format!("harness-skill-{skill}");
            let focus = self.alloc_focus(cx, &id);
            let skill_for_click = skill.clone();
            list = list.child(button(
                id,
                format!("{mark} {skill}"),
                palette,
                false,
                false,
                &focus,
                cx,
                move |this, _, cx| this.toggle_harness_skill(&skill_for_click, cx),
            ));
        }
        div()
            .flex()
            .flex_col()
            .gap(step(2))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("HARNESS · набор для проекта"),
            )
            .child(list)
            .child(Self::text_field(
                "Куда записать (от корня студии)",
                "harness-dir",
                &self.harness_dir_input,
                palette,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(button(
                        "harness-build",
                        "Собрать",
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "harness-build"),
                        cx,
                        |this, _, cx| this.build_harness(cx),
                    ))
                    .child(button(
                        "harness-apply",
                        "Записать",
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "harness-apply"),
                        cx,
                        |this, _, cx| this.apply_harness(cx),
                    )),
            )
            .child(
                div()
                    .id("harness-status")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .aria_label(self.harness_status.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(self.harness_status.clone()),
            )
    }

    /// Переключает скилл в наборе harness; список держится отсортированным.
    fn toggle_harness_skill(&mut self, skill: &str, cx: &mut Context<Self>) {
        if let Some(pos) = self.harness_selected.iter().position(|s| s == skill) {
            self.harness_selected.remove(pos);
        } else {
            self.harness_selected.push(skill.to_owned());
            self.harness_selected.sort();
        }
        cx.notify();
    }

    /// Собирает манифест harness (ничего не пишет); результат держится до «Записать».
    fn build_harness(&mut self, cx: &mut Context<Self>) {
        match self
            .facade
            .harness_manifest("generic", &self.harness_selected)
        {
            Ok(files) => {
                self.harness_status =
                    SharedString::from(format!("Собрано файлов: {}", files.len()));
                self.harness_files = files;
            }
            Err(err) => {
                self.harness_status = SharedString::from(err.to_string());
                self.harness_files.clear();
            }
        }
        cx.notify();
    }

    /// Записывает собранный манифест в каталог (внутри корня студии; песочница фасада).
    fn apply_harness(&mut self, cx: &mut Context<Self>) {
        if self.harness_files.is_empty() {
            self.harness_status = SharedString::from("Сначала нажми «Собрать»");
            cx.notify();
            return;
        }
        let typed = self.harness_dir_input.read(cx).value().to_string();
        let dir = if typed.trim().is_empty() {
            "harness".to_string()
        } else {
            typed.trim().to_string()
        };
        match self.facade.apply_harness(&dir, &self.harness_files, false) {
            Ok(written) => {
                self.harness_status =
                    SharedString::from(format!("Записано файлов: {} → {dir}", written.len()));
            }
            Err(err) => self.harness_status = SharedString::from(err.to_string()),
        }
        cx.notify();
    }

    /// Список рецептов: строки 44 px с моделью и временем (не сетка плиток).
    /// На узком окне модель и время скрыты — тема рецепта занимает всю строку.
    #[allow(clippy::too_many_lines)]
    fn recipe_list(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut list = div().flex().flex_col().gap(step(1));
        for (i, recipe) in self.facade.recipes().iter().enumerate() {
            let key = recipe.key.clone();
            let title = recipe.title.clone();
            let selected = recipe.key == *self.selected_recipe;
            let model = recipe
                .uses
                .first()
                .map_or_else(String::new, |use_| use_.name.clone());
            let eta = recipe.eta.clone();
            let bg = if selected {
                palette.surface
            } else {
                palette.bg2
            };
            let fg = if selected {
                palette.text
            } else {
                palette.muted
            };
            list =
                list.child(
                    div()
                        .id(format!("recipe-{i}"))
                        .role(gpui_kit::Role::Button)
                        .test_support()
                        .track_focus(&self.alloc_focus(cx, &format!("recipe-{key}")))
                        .aria_label(title.clone())
                        .flex()
                        .items_center()
                        .gap(step(2))
                        .h(px(layout::TOUCH_MIN_PX))
                        .px(step(2))
                        .bg(gpui_color(bg))
                        .border_1()
                        .border_color(gpui_color(if selected {
                            palette.accent
                        } else {
                            palette.line
                        }))
                        .cursor_pointer()
                        .hover(|style| style.border_color(gpui_color(palette.muted)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.selected_recipe = SharedString::from(key.clone());
                            cx.notify();
                        }))
                        .child(div().w(px(8.)).h(px(8.)).flex_shrink_0().bg(gpui_color(
                            if selected {
                                palette.accent
                            } else {
                                palette.line
                            },
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_size(font(2))
                                .text_color(gpui_color(fg))
                                .text_ellipsis()
                                .child(title),
                        )
                        // На узком окне модель и время скрыты: тема занимает всю строку.
                        .when(bp != layout::Breakpoint::Narrow, |row| {
                            row.child(
                                div()
                                    .max_w(px(320.))
                                    .flex_shrink_0()
                                    .text_size(font(1))
                                    .text_color(gpui_color(palette.muted))
                                    .text_ellipsis()
                                    .child(format!("{model} · {eta}")),
                            )
                        }),
                );
        }
        list
    }

    /// Параметры рецепта: сводка одной строкой и форма на месте по «Изменить».
    fn params_block(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let mut block = div()
            .flex()
            .flex_col()
            .gap(step(2))
            .p(step(2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child("ПАРАМЕТРЫ"),
                    )
                    .child(div().text_size(font(1)).child(self.params_summary(cx)))
                    .child(div().flex_1())
                    .child(button(
                        "create-params-toggle",
                        if self.show_params {
                            "Свернуть"
                        } else {
                            "Изменить"
                        },
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "create-params-toggle"),
                        cx,
                        |this, _, cx| {
                            this.show_params = !this.show_params;
                            cx.notify();
                        },
                    )),
            );
        if self.show_params {
            let mut fields = div().flex().flex_wrap().gap(step(3));
            for key in self.selected_recipe_options() {
                let label = create::option_label(&key);
                if let Some(input) = self.param_inputs.get(&key) {
                    fields = fields.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(step(1))
                            .w(px(200.))
                            .child(div().text_size(font(1)).child(label))
                            .child(field(input, format!("create-param-{key}"), label, palette)),
                    );
                }
            }
            block = block.child(fields);
        }
        block
    }

    /// Сводка параметров: значения из полей, пустое — «по умолчанию».
    fn params_summary(&self, cx: &Context<Self>) -> String {
        let mut parts = Vec::new();
        for key in self.selected_recipe_options() {
            if let Some(input) = self.param_inputs.get(&key) {
                let value = input.read(cx).value().to_string();
                if !value.trim().is_empty() {
                    parts.push(format!("{} {value}", create::option_label(&key)));
                }
            }
        }
        if parts.is_empty() {
            "по умолчанию".to_string()
        } else {
            parts.join(" · ")
        }
    }

    /// Опции выбранного рецепта — форма показывает только их.
    fn selected_recipe_options(&self) -> Vec<String> {
        self.facade
            .recipes()
            .iter()
            .find(|r| r.key == *self.selected_recipe)
            .map_or_else(Vec::new, |r| r.options.clone())
    }

    /// Выбранный рецепт из модели фасада.
    fn selected_recipe_info(&self) -> Option<studio_api::RecipeInfo> {
        self.facade
            .recipes()
            .into_iter()
            .find(|r| r.key == *self.selected_recipe)
    }

    /// Постановка в очередь: значения из `InputState` → payload → фасад.
    fn submit(&mut self, cx: &mut Context<Self>) {
        let mut params = BTreeMap::new();
        for key in self.selected_recipe_options() {
            if let Some(input) = self.param_inputs.get(&key) {
                params.insert(key, input.read(cx).value().to_string());
            }
        }
        let form = FormData {
            project_id: self.selected_project.to_string(),
            recipe: self.selected_recipe.to_string(),
            topic: self.topic_input.read(cx).value().to_string(),
            brief: self.brief_input.read(cx).value().to_string(),
            params,
        };
        let result = self.facade.enqueue(&form.to_payload());
        self.create_status = SharedString::from(create::status_text(&result));
        cx.notify();
    }

    // ── «Очередь» ──

    /// Экран «Очередь»: список слева, детали выбранной задачи справа.
    /// Один вид = один экран: список и детали живут по одному отступу.
    #[allow(clippy::too_many_lines)]
    fn queue_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let snapshot = self.facade.queue_snapshot();
        let counts = snapshot.counts;
        let counts_aria = format!(
            "Ожидает: {} · Выполняется: {} · Пауза: {} · Готово: {} · Ошибка: {} · Отменено: {}",
            counts.waiting,
            counts.running,
            counts.paused,
            counts.done,
            counts.error,
            counts.cancelled
        );
        let mut counts_text = format!(
            "{} ждут · {} идёт · {} готово · {} ошибка · {} отменено",
            counts.waiting, counts.running, counts.done, counts.error, counts.cancelled
        );
        if counts.paused > 0 {
            let _ = write!(counts_text, " · {} на паузе", counts.paused);
        }
        let running_text = if snapshot.running {
            "▶ запущено (владелец)"
        } else {
            "ждёт ▶ владельца"
        };
        let col = div().flex().flex_col().gap(step(3)).child(
            div()
                .flex()
                .flex_col()
                .gap(step(1))
                .child(
                    div()
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child("ОЧЕРЕДЬ"),
                )
                .child(div().text_size(font(5)).child("Задачи"))
                .child(
                    div()
                        .id("queue-counts")
                        .test_support()
                        .aria_label(counts_aria)
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child(counts_text),
                )
                .child(
                    div()
                        .id("queue-running")
                        .test_support()
                        .aria_label(running_text)
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child(running_text),
                )
                // Действия владельца в своём окне (Queue.cs Start/Pause/ClearFinished):
                // по HTTP этих маршрутов нет (правило 4 — агент ▶ не нажимает).
                .child(
                    div()
                        .flex()
                        .gap(step(2))
                        .child(button(
                            "queue-start-all",
                            "▶ Всё",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "queue-start-all"),
                            cx,
                            |this, _, cx| {
                                this.start_all(cx);
                            },
                        ))
                        .child(button(
                            "queue-pause-all",
                            "⏸ Всё",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "queue-pause-all"),
                            cx,
                            |this, _, cx| {
                                this.pause_all(cx);
                            },
                        ))
                        .child(button(
                            "queue-clear",
                            "Очистить завершённые",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "queue-clear"),
                            cx,
                            |this, _, cx| {
                                this.clear_finished(cx);
                            },
                        )),
                ),
        );
        if snapshot.rows.is_empty() {
            return col.child(
                div()
                    .id("queue-empty")
                    .test_support()
                    .aria_label("Очередь пуста")
                    .flex()
                    .flex_col()
                    .gap(step(2))
                    .child(div().text_size(font(3)).child("Очередь пуста"))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("Создай задачу — она появится здесь."),
                    )
                    .child(button(
                        "queue-empty-create",
                        "Создать",
                        palette,
                        true,
                        false,
                        &self.alloc_focus(cx, "queue-empty-create"),
                        cx,
                        |this, _, cx| {
                            this.tab = Tab::Create;
                            cx.notify();
                        },
                    )),
            );
        }
        // Фильтр по группе (v6): видимые строки — из снимка с фильтром;
        // индексы элементов остаются снимковыми (queue-row-{i} стабилен).
        let visible: Vec<&QueueRow> = snapshot
            .rows
            .iter()
            .filter(|row| queue::row_matches_group(row, self.queue_group.as_deref()))
            .collect();
        let selected_id = self
            .selected_row
            .clone()
            .filter(|id| visible.iter().any(|row| &row.id == id))
            .or_else(|| visible.first().map(|row| row.id.clone()));
        let mut chips = div()
            .id("queue-groups")
            .test_support()
            .flex()
            .flex_wrap()
            .gap(step(1));
        chips = chips.child(group_chip(
            "queue-group-all",
            SharedString::from("Все"),
            self.queue_group.is_none(),
            palette,
            &self.alloc_focus(cx, "queue-group-all"),
            cx,
            |this, _, cx| {
                this.queue_group = None;
                this.selected_row = None;
                cx.notify();
            },
        ));
        for (i, name) in queue::group_names(&snapshot.rows).iter().enumerate() {
            let group_name = name.clone();
            let picked = group_name.clone();
            let label = if group_name.is_empty() {
                SharedString::from("без группы")
            } else {
                SharedString::from(group_name.clone())
            };
            chips = chips.child(group_chip(
                format!("queue-group-{i}"),
                label,
                self.queue_group.as_deref() == Some(group_name.as_str()),
                palette,
                &self.alloc_focus(cx, &format!("queue-group:{group_name}")),
                cx,
                move |this, _, cx| {
                    this.queue_group = Some(picked.clone());
                    this.selected_row = None;
                    cx.notify();
                },
            ));
        }
        let mut list = div()
            .flex()
            .flex_col()
            .gap(step(1))
            .flex_1()
            .min_w(px(280.));
        if visible.is_empty() {
            list = list.child(
                div()
                    .id("queue-group-empty")
                    .test_support()
                    .aria_label("В выбранной группе задач нет")
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("В группе нет задач — сбрось фильтр «Все»."),
            );
        }
        for (i, row) in snapshot.rows.iter().enumerate() {
            if !queue::row_matches_group(row, self.queue_group.as_deref()) {
                continue;
            }
            list = list.child(self.queue_row(i, row, palette, selected_id.as_deref(), cx));
        }
        let detail = selected_id
            .as_deref()
            .and_then(|id| snapshot.rows.iter().find(|row| row.id == id))
            .map_or_else(
                || {
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("Выбери задачу слева.")
                        .into_any_element()
                },
                |row| self.queue_detail(row, palette, cx).into_any_element(),
            );
        let detail_panel = div()
            .id("queue-detail")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(2))
            .w(px(320.))
            .flex_shrink_0()
            .p(step(3))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .child(detail);
        let body = if bp == layout::Breakpoint::Narrow {
            div()
                .flex()
                .flex_col()
                .gap(step(3))
                .child(list)
                .child(detail_panel)
        } else {
            div().flex().gap(step(3)).child(list).child(detail_panel)
        };
        col.child(chips).child(body).child(
            div()
                .id("queue-status")
                .role(gpui_kit::Role::Status)
                .test_support()
                .aria_label(self.queue_status.clone())
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(self.queue_status.clone()),
        )
    }

    /// Строка списка очереди: лампа, тема, статус, ETA, операции владельца.
    fn queue_row(
        &self,
        i: usize,
        row: &QueueRow,
        palette: Palette,
        selected: Option<&str>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut label = format!(
            "#{} {} · {} · {} · {}",
            row.position,
            queue::status_label(&row.status),
            row.topic,
            row.group,
            row.recipe_title
        );
        if let Some(progress) = row_progress_text(row) {
            let _ = write!(label, " · {progress}");
        }
        let is_selected = selected == Some(row.id.as_str());
        let bg = if is_selected {
            palette.surface
        } else {
            palette.bg2
        };
        let line = div()
            .id(format!("queue-row-{i}"))
            .role(gpui_kit::Role::Button)
            .test_support()
            .track_focus(&self.alloc_focus(cx, &format!("queue-row:{}", row.id)))
            .aria_label(label)
            .flex()
            .items_center()
            .gap(step(2))
            .p(step(2))
            .bg(gpui_color(bg))
            .border_1()
            .border_color(gpui_color(if is_selected {
                palette.line
            } else {
                palette.bg2
            }))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.line)))
            .on_click(cx.listener({
                let id = row.id.clone();
                move |this, _, _, cx| {
                    this.selected_row = Some(id.clone());
                    cx.notify();
                }
            }))
            // Двойной клик (gpui-pre не даёт on_double_click; click_count ставит
            // Windows-платформа): выбрать строку и открыть её детали —
            // на узком окне это лист инспектора, на широком он и так виден.
            .on_mouse_down(gpui_kit::MouseButton::Left, {
                let id = row.id.clone();
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, _, cx| {
                    if event.click_count >= 2 {
                        this.selected_row = Some(id.clone());
                        this.inspector_open = true;
                        cx.notify();
                    }
                })
            })
            .child(chrome::lamp(row_status(&row.status), self.theme))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(font(2))
                            .text_ellipsis()
                            .child(row.topic.clone()),
                    )
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child({
                                let base = format!(
                                    "{} · {}",
                                    queue::status_label(&row.status),
                                    row.eta.clone().unwrap_or_else(|| "≈ —".to_string())
                                );
                                match row_progress_text(row) {
                                    Some(progress) => format!("{base} · {progress}"),
                                    None => base,
                                }
                            }),
                    )
                    // Ошибка — в той же колонке, одной строкой: не сжимает строку.
                    .when_some(row.error.clone(), |col, error| {
                        col.child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(Status::Err.color(self.theme)))
                                .text_ellipsis()
                                .child(error),
                        )
                    }),
            );
        line.child(self.queue_op_buttons(i, row, palette, cx))
    }

    /// Детали выбранной задачи: группа, шаги, прогресс, ошибка, операции.
    #[allow(clippy::too_many_lines)]
    fn queue_detail(
        &self,
        row: &QueueRow,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let done = row
            .steps
            .iter()
            .filter(|step| step.status == "done")
            .count();
        let total = row.steps.len();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(2))
            .child(
                div()
                    .id("queue-detail-topic")
                    .test_support()
                    .aria_label(row.topic.clone())
                    .text_size(font(3))
                    .child(row.topic.clone()),
            )
            .child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(format!(
                        "{} · группа «{}» · id {}",
                        queue::status_label(&row.status),
                        row.group,
                        row.id
                    )),
            );
        // Прогресс одиночной идущей задачи (percent/stage из Live снимка фасада).
        if let Some(progress) = row_progress_text(row) {
            col = col.child(
                div()
                    .id("queue-detail-progress")
                    .test_support()
                    .aria_label(progress.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(progress),
            );
        }
        // quietSec: тишина > 120 с — warn-стиль (токен Err — единственная тревожная
        // роль палитры). Кнопки перезапуска нет по правилам: только индикация.
        if let Some(quiet) = row.quiet_sec {
            let warn = quiet > 120;
            col = col.child(
                div()
                    .id("queue-detail-quiet")
                    .test_support()
                    .aria_label(format!("тишина {quiet} с"))
                    .text_size(font(1))
                    .text_color(gpui_color(if warn {
                        Status::Err.color(self.theme)
                    } else {
                        palette.muted
                    }))
                    .child(format!("тишина {quiet} с")),
            );
        }
        if total > 0 {
            // INSPECTOR_PX=320: (320−32)/8 = 36 клеток по 8 px (константа — без каста).
            const CELLS: usize = 36;
            // Завершено = done + skipped: иначе skipped навсегда держит <100%.
            let finished = done + row.steps.iter().filter(|s| s.status == "skipped").count();
            // Процент целым числом: ширина полосы без потери точности usize→f32.
            let percent = finished
                .saturating_mul(100)
                .checked_div(total)
                .map_or(100, |p| u16::try_from(p).unwrap_or(100));
            let fraction = f32::from(percent) / 100.0;
            // Steps-точками (v6): завершённые — акцент, running — line_strong,
            // впереди — контур. Wrap: шагов может быть больше панели 320px.
            let mut dots = div().flex().flex_wrap().gap(px(4.));
            // Текущий шаг — первый незавершённый (waiting ещё не running,
            // но уже текущий); error красится своим статусом, не контуром.
            let current = row
                .steps
                .iter()
                .position(|s| !matches!(s.status.as_str(), "done" | "skipped"));
            for (index, step_row) in row.steps.iter().enumerate() {
                let (bg, border) = match step_row.status.as_str() {
                    // done/skipped — завершённые шаги.
                    "done" | "skipped" => (palette.accent, palette.accent),
                    "error" => {
                        let err = Status::Err.color(self.theme);
                        (err, err)
                    }
                    _ if Some(index) == current || step_row.status == "running" => {
                        (palette.line_strong, palette.line_strong)
                    }
                    _ => (palette.bg, palette.line),
                };
                dots = dots.child(
                    div()
                        .w(px(10.))
                        .h(px(10.))
                        .flex_shrink_0()
                        .bg(gpui_color(bg))
                        .border_1()
                        .border_color(gpui_color(border)),
                );
            }
            // Дизер-прогресс: все 4 строки Bayer 4×4 (ревью №1: одна строка y=0
            // насыщалась на 66%). Квант шкалы — 1/16 по порогам матрицы.
            let mut bar = div().flex().flex_col().size_full();
            for y in 0..4usize {
                let mut strip = div().flex().h(px(2.)).flex_shrink_0();
                for x in 0..CELLS {
                    let on = studio_theme::dither::filled(x, y, f64::from(fraction));
                    strip = strip.child(div().flex_1().h(px(2.)).bg(gpui_color(if on {
                        palette.accent
                    } else {
                        palette.bg
                    })));
                }
                bar = bar.child(strip);
            }
            col = col
                .child(
                    div()
                        .text_size(font(1))
                        .child(format!("шаги: {finished} из {total}")),
                )
                .child(dots)
                .child(
                    div()
                        .w(px(layout::INSPECTOR_PX - 32.0))
                        .h(px(12.))
                        .p(px(1.))
                        .bg(gpui_color(palette.bg))
                        .border_1()
                        .border_color(gpui_color(palette.line))
                        .child(bar),
                );
        }
        if let Some(error) = &row.error {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .border_1()
                    .border_color(gpui_color(Status::Err.color(self.theme)))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(Status::Err.color(self.theme)))
                            .child("Что случилось"),
                    )
                    .child(div().text_size(font(1)).child(error.clone()))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child("Что сделать: проверь движок и повтори задачу."),
                    ),
            );
        }
        let mut ops = div().flex().flex_wrap().gap(step(2));
        if queue::row_pausable(row) {
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-pause",
                "Пауза",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-pause:{id}")),
                cx,
                move |this, _, cx| {
                    this.pause_row(&id, cx);
                },
            ));
        }
        if queue::row_resumable(row) {
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-unpause",
                "Возобновить",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-unpause:{id}")),
                cx,
                move |this, _, cx| {
                    this.unpause_row(&id, cx);
                },
            ));
        }
        if queue::row_cancellable(row) {
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-cancel",
                "Отменить",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-cancel:{id}")),
                cx,
                move |this, _, cx| {
                    this.cancel_row(&id, cx);
                },
            ));
        }
        // «Снова» — только error-карточка (C# Dashboard «↻ Снова» → RetryItem;
        // фасад `retry` сам отказывает не-error задачам с причиной).
        if matches!(
            row.status,
            studio_api::QueueStatus::Known(studio_api::KnownQueueStatus::Error)
        ) {
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-retry",
                "Снова",
                palette,
                true,
                false,
                &self.alloc_focus(cx, &format!("detail-retry:{id}")),
                cx,
                move |this, _, cx| {
                    this.retry_row(&id, cx);
                },
            ));
        }
        // Сдвиг/убрать карточку (Queue.cs Move/Remove) — только waiting/paused.
        let movable = matches!(
            row.status,
            studio_api::QueueStatus::Known(
                studio_api::KnownQueueStatus::Waiting | studio_api::KnownQueueStatus::Paused
            )
        );
        if movable {
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-move-up",
                "Вверх",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-move-up:{id}")),
                cx,
                move |this, _, cx| {
                    this.move_row(&id, studio_api::MoveDir::Up, cx);
                },
            ));
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-move-down",
                "Вниз",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-move-down:{id}")),
                cx,
                move |this, _, cx| {
                    this.move_row(&id, studio_api::MoveDir::Down, cx);
                },
            ));
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-move-next",
                "Следующей",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-move-next:{id}")),
                cx,
                move |this, _, cx| {
                    this.move_row(&id, studio_api::MoveDir::Next, cx);
                },
            ));
            let id = row.id.clone();
            ops = ops.child(button(
                "detail-remove",
                "Убрать",
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-remove:{id}")),
                cx,
                move |this, _, cx| {
                    this.remove_row(&id, cx);
                },
            ));
        }
        col.child(ops)
    }

    /// Кнопки операций владельца по строке: только безопасные (cancel, pause, unpause).
    fn queue_op_buttons(
        &self,
        i: usize,
        row: &QueueRow,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut ops = div().flex().gap(step(1)).flex_shrink_0();
        if queue::row_cancellable(row) {
            let id = row.id.clone();
            ops = ops.child(chip_button(
                format!("queue-cancel-{i}"),
                "Отменить",
                palette,
                &self.alloc_focus(cx, &format!("queue-cancel:{id}")),
                cx,
                move |this, _, cx| {
                    this.cancel_row(&id, cx);
                },
            ));
        }
        if queue::row_pausable(row) {
            let id = row.id.clone();
            ops = ops.child(chip_button(
                format!("queue-pause-{i}"),
                "Пауза",
                palette,
                &self.alloc_focus(cx, &format!("queue-pause:{id}")),
                cx,
                move |this, _, cx| {
                    this.pause_row(&id, cx);
                },
            ));
        }
        if matches!(
            row.status,
            studio_api::QueueStatus::Known(studio_api::KnownQueueStatus::Error)
        ) {
            let id = row.id.clone();
            ops = ops.child(chip_button(
                format!("queue-retry-{i}"),
                "Снова",
                palette,
                &self.alloc_focus(cx, &format!("queue-retry:{id}")),
                cx,
                move |this, _, cx| {
                    this.retry_row(&id, cx);
                },
            ));
        }
        if queue::row_resumable(row) {
            let id = row.id.clone();
            ops = ops.child(chip_button(
                format!("queue-unpause-{i}"),
                "Возобновить",
                palette,
                &self.alloc_focus(cx, &format!("queue-unpause:{id}")),
                cx,
                move |this, _, cx| {
                    this.unpause_row(&id, cx);
                },
            ));
        }
        ops
    }

    /// Отмена строки: операция владельца через фасад.
    fn cancel_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.cancel(id) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// «Снова» на error-карточке: фасад `retry` переставляет ту же задачу из
    /// `payload` оригинала (`RetryItem`, Program.cs:342–348); успех — выбор новой задачи.
    fn retry_row(&mut self, id: &str, cx: &mut Context<Self>) {
        let result = self.facade.retry(id);
        self.queue_status = SharedString::from(create::status_text(&result));
        if let Ok(item) = &result {
            self.selected_row = Some(item.id.clone());
        }
        cx.notify();
    }

    /// Пауза строки (QueueOps.cs `Pause`).
    fn pause_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.bulk_row(id, studio_api::BulkOp::Pause, cx);
    }

    /// Возобновление строки ▶ у карточки (`ResumeItem` Queue.cs:259: Auto=true,
    /// стартует без ▶ группы) — не bulk-Unpause (`SetHold`: ждёт группу).
    fn unpause_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.resume_item(id) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// ▶ всё/группа из шапки очереди (Queue.cs `Start`) — действие владельца в окне.
    fn start_all(&mut self, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.start_queue(None) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// ⏸ всё из шапки очереди (Queue.cs `Pause`).
    fn pause_all(&mut self, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.pause_queue(None) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Очистить завершённые карточки (Queue.cs `ClearFinished`).
    fn clear_finished(&mut self, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.clear_finished() {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Сдвинуть карточку (Queue.cs `Move`).
    fn move_row(&mut self, id: &str, dir: studio_api::MoveDir, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.move_item(id, dir) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Убрать карточку (Queue.cs `Remove`; идущую очередь не убирает).
    fn remove_row(&mut self, id: &str, cx: &mut Context<Self>) {
        self.queue_status = match self.facade.remove_item(id) {
            Ok(()) => {
                if self.selected_row.as_deref() == Some(id) {
                    self.selected_row = None;
                }
                SharedString::new("")
            }
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Bulk-правка одной строки: ошибка — дословно в строку статуса.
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

    // ── «Результаты» ──

    /// Галерея файлов результата: только через песочницу фасада.
    /// Превью карточки результата (6.4c): картинка в песочнице — `img(Path)`;
    /// существующий не-image файл — плейсхолдер; нет файла — пустой блок
    /// (статус текстом ниже в карточке).
    fn result_preview(
        &self,
        index: usize,
        name: &str,
        file: &str,
        status_kind: &results::FileStatus,
        palette: Palette,
    ) -> impl IntoElement {
        if let Some(path) = results::preview_path(&self.facade, file) {
            // `img` грузит файл асинхронно сам (единственная async-загрузка UI):
            // loading — честный плейсхолдер на время декода, fallback — файл
            // картинкой не оказался (битый/не декодируется).
            let file_is_glb = file.to_lowercase().ends_with(".glb");
            let c_bg = gpui_color(palette.bg);
            let c_line = gpui_color(palette.line);
            let c_muted = gpui_color(palette.muted);
            // Reduced-motion: флаг — Copy-bool до замыкания (with_loading требует 'static).
            let reduced_motion = !self.facade.animations_enabled();
            div()
                .id(format!("result-preview-{index}"))
                .test_support()
                .aria_label(format!("Превью: {name}"))
                .w_full()
                .h(px(120.))
                .child(
                    gpui_kit::img(path)
                        .w_full()
                        .h(px(120.))
                        .with_loading(move || {
                            div()
                                .w_full()
                                .h(px(120.))
                                .bg(c_bg)
                                .border_1()
                                .border_color(c_line)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(loader::loader(palette, "загрузка…", None, reduced_motion))
                                .into_any_element()
                        })
                        .with_fallback(move || {
                            // GLB без _preview.png: пиксель-куб вместо пустой заглушки.
                            let inner = if file_is_glb {
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(step(1))
                                    .child(loader::cube_glyph(palette, 6.))
                                    .child(
                                        div()
                                            .text_size(font(0))
                                            .text_color(c_muted)
                                            .child("3D · без превью"),
                                    )
                                    .into_any_element()
                            } else {
                                div()
                                    .text_size(font(1))
                                    .text_color(c_muted)
                                    .child("без превью")
                                    .into_any_element()
                            };
                            div()
                                .w_full()
                                .h(px(120.))
                                .bg(c_bg)
                                .border_1()
                                .border_color(c_line)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(inner)
                                .into_any_element()
                        }),
                )
                .into_any_element()
        } else if *status_kind == results::FileStatus::Ok {
            div()
                .id(format!("result-preview-{index}"))
                .test_support()
                .aria_label(format!("Без превью: {name}"))
                .w_full()
                .h(px(120.))
                .bg(gpui_color(palette.bg))
                .border_1()
                .border_color(gpui_color(palette.line))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("без превью"),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        }
    }

    /// Превью медиа «Сравнить»: картинка в песочнице — `img` тем же путём, что превью
    /// результатов ([`results::preview_path`]); существующий не-image файл — честная
    /// подпись «файл: <имя>»; файла/пути нет — пустой блок с якорем (подпись стороны
    /// текстом показывает вызывающий код).
    fn media_preview(
        &self,
        id: String,
        label: &str,
        path: &str,
        palette: Palette,
    ) -> gpui_kit::AnyElement {
        if path.is_empty() {
            // Пустой якорь без бокса: пути стороны нет — показывать нечего.
            return div().id(id).test_support().into_any_element();
        }
        let name = std::path::Path::new(path)
            .file_name()
            .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned());
        if let Some(img_path) = results::preview_path(&self.facade, path) {
            div()
                .id(id)
                .test_support()
                .aria_label(format!("Превью: {label}"))
                .w(px(160.))
                .h(px(100.))
                .bg(gpui_color(palette.bg))
                .border_1()
                .border_color(gpui_color(palette.line))
                .child(gpui_kit::img(img_path).w_full().h(px(100.)))
                .into_any_element()
        } else if self
            .facade
            .allowed_output_file(path, true)
            .is_some_and(|f| f.exists())
        {
            div()
                .id(id)
                .test_support()
                .aria_label(format!("файл: {name}"))
                .w(px(160.))
                .h(px(100.))
                .bg(gpui_color(palette.bg))
                .border_1()
                .border_color(gpui_color(palette.line))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .text_ellipsis()
                        .child(format!("файл: {name}")),
                )
                .into_any_element()
        } else {
            div()
                .id(id)
                .test_support()
                .aria_label(label.to_owned())
                .into_any_element()
        }
    }

    /// Сторона пары/элемент набора: превью, подпись, для не-картинки — reveal-кнопка
    /// (п.3: открыть папку Проводником; ошибка — в статус «Сравнить»).
    fn compare_side(
        &self,
        preview_id: String,
        label: String,
        path: &str,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let revealable = !path.is_empty()
            && !results::is_image_file(path)
            && self
                .facade
                .allowed_output_file(path, true)
                .is_some_and(|f| f.exists());
        let reveal_path = path.to_owned();
        let chip_id = format!("{preview_id}-reveal");
        let chip_focus = format!("{preview_id}-reveal:{reveal_path}");
        div()
            .flex()
            .flex_col()
            .gap(step(1))
            .child(self.media_preview(preview_id, &label, path, palette))
            .child(div().text_size(font(2)).text_ellipsis().child(label))
            .when(revealable, |col| {
                col.child(chip_button(
                    chip_id,
                    "Открыть папку",
                    palette,
                    &self.alloc_focus(cx, &chip_focus),
                    cx,
                    {
                        let picked = reveal_path.clone();
                        move |this, _, cx| {
                            this.compare_reveal(&picked, cx);
                        }
                    },
                ))
            })
    }

    /// Reveal файла сравнения в Проводнике (фасад-гейт песочницы output/runs).
    fn compare_reveal(&mut self, path: &str, cx: &mut Context<Self>) {
        self.compare_status = match self.facade.reveal_path(path) {
            Ok(_) => SharedString::from("Папка с файлом открыта"),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Показать файл в Проводнике (reveal): гейт песочницы output/runs + существование —
    /// в фасаде; ошибка — дословно в статус экрана, не паника.
    fn reveal_result(&mut self, file: &str, cx: &mut Context<Self>) {
        self.results_status = match self.facade.reveal_path(file) {
            Ok(_) => SharedString::from("Папка с файлом открыта"),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Открыть файл программой по умолчанию (фасад `open_path`, тот же гейт).
    fn open_result(&mut self, file: &str, cx: &mut Context<Self>) {
        self.results_status = match self.facade.open_path(file) {
            Ok(_) => SharedString::from("Файл открыт"),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    #[allow(clippy::too_many_lines)] // галерея одним экраном: карточки+пустое+статус
    fn results_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let snapshot = self.facade.queue_snapshot();
        let mut grid = div().flex().flex_wrap().gap(step(2));
        let mut index = 0usize;
        let mut any = false;
        for row in &snapshot.rows {
            for file in &row.files {
                any = true;
                // Имя файла без пути: путь целиком не читается в карточке.
                let name = std::path::Path::new(file)
                    .file_name()
                    .map_or_else(|| file.clone(), |name| name.to_string_lossy().to_string());
                let status_kind = results::file_status(&self.facade, file);
                let status = match status_kind {
                    results::FileStatus::Ok => "файл на месте",
                    results::FileStatus::Missing => "файла нет",
                    results::FileStatus::OutsideSandbox => "вне песочницы",
                };
                let label = format!("{name} · {status}");
                let mut card = div()
                    .id(format!("result-{index}"))
                    .test_support()
                    .aria_label(label.clone())
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .w(px(if bp == layout::Breakpoint::Narrow {
                        320.
                    } else {
                        240.
                    }))
                    .p(step(2))
                    .bg(gpui_color(palette.bg2))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    // Клик по карточке — reveal файла в Проводнике (фасад-гейт
                    // песочницы; ошибка — в статус экрана, не молча).
                    .on_click(cx.listener({
                        let picked = file.clone();
                        move |this, _, _, cx| {
                            this.reveal_result(&picked, cx);
                        }
                    }))
                    .child(
                        div()
                            .text_size(font(2))
                            .text_ellipsis()
                            .child(row.topic.clone()),
                    );
                card = card.child(self.result_preview(index, &name, file, &status_kind, palette));
                // Действия с файлом — только когда файл на месте (иначе фасад честно
                // откажет; кнопка ради отказа не нужна). «В корзину» нет по правилам.
                let file_reveal = file.clone();
                let file_open = file.clone();
                card = card.when(status_kind == results::FileStatus::Ok, |card| {
                    card.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(step(1))
                            .child(chip_button(
                                format!("result-reveal-{index}"),
                                "Открыть папку",
                                palette,
                                &self.alloc_focus(cx, &format!("result-reveal:{file_reveal}")),
                                cx,
                                {
                                    let picked = file_reveal.clone();
                                    move |this, _, cx| {
                                        this.reveal_result(&picked, cx);
                                    }
                                },
                            ))
                            .child(chip_button(
                                format!("result-open-{index}"),
                                "Открыть",
                                palette,
                                &self.alloc_focus(cx, &format!("result-open:{file_open}")),
                                cx,
                                {
                                    let picked = file_open.clone();
                                    move |this, _, cx| {
                                        this.open_result(&picked, cx);
                                    }
                                },
                            )),
                    )
                });
                grid = grid.child(
                    card.child(div().text_size(font(1)).text_ellipsis().child(name))
                        .child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(palette.muted))
                                .child(status),
                        ),
                );
                index += 1;
            }
        }
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(Self::screen_title(
                palette,
                "РЕЗУЛЬТАТЫ",
                "Файлы",
                format!(
                    "{} {} · колонок: {}",
                    index,
                    plural_ru(index, "файл", "файла", "файлов"),
                    bp.result_columns()
                ),
            ));
        if any {
            col = col.child(grid);
        } else {
            // Пустое состояние с действием (UIX §4.4): кнопка перехода — как пустая очередь.
            col = col.child(
                div()
                    .id("results-empty")
                    .test_support()
                    .aria_label("Результатов пока нет")
                    .flex()
                    .flex_col()
                    .gap(step(2))
                    .child(div().text_size(font(3)).child("Пока пусто"))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("Создай что-нибудь — результат появится здесь."),
                    )
                    .child(button(
                        "results-empty-create",
                        "Создать",
                        palette,
                        true,
                        false,
                        &self.alloc_focus(cx, "results-empty-create"),
                        cx,
                        |this, _, cx| {
                            this.tab = Tab::Create;
                            cx.notify();
                        },
                    )),
            );
        }
        col.child(
            div()
                .id("results-status")
                .role(gpui_kit::Role::Status)
                .test_support()
                .aria_label(self.results_status.clone())
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(self.results_status.clone()),
        )
    }

    // ── «Сравнить» ──

    /// Вердикт пары (Reviews `SetPair`): ошибка — дословно в статус экрана.
    fn compare_set_pair(
        &mut self,
        file: &str,
        index: usize,
        verdict: &'static str,
        cx: &mut Context<Self>,
    ) {
        let body = serde_json::json!({ "verdict": verdict });
        self.compare_status = match self.facade.review_set_pair(file, index, &body) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Оценка элемента набора (`SetItem`): rating и/или verdict ручками кнопок.
    fn compare_set_item(
        &mut self,
        file: &str,
        item_id: &str,
        body: &serde_json::Value,
        cx: &mut Context<Self>,
    ) {
        self.compare_status = match self.facade.review_set_item(file, item_id, body) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Итоговое решение (`Decide`) с комментарием из поля ввода.
    fn compare_decide(&mut self, file: &str, decision: &'static str, cx: &mut Context<Self>) {
        let comment = self
            .compare_comment_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        let body = serde_json::json!({ "decision": decision, "comment": comment });
        self.compare_status = match self.facade.review_decide(file, &body) {
            Ok(()) => SharedString::from(format!("Решение записано: {decision}")),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Карточки сравнения: клик открывает деталь (пары A/B или набор),
    /// вердикты и решение пишет владелец кнопками (окно само не выбирает).
    #[allow(clippy::too_many_lines)] // список карточек + пустое состояние одним экраном
    fn compare_screen(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let cards = self.facade.reviews();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(Self::screen_title(
                palette,
                "СРАВНИТЬ",
                "Карточки вкуса",
                format!("{} карточек · решение за тобой", cards.len()),
            ));
        if cards.is_empty() {
            // Пустое состояние с действием (UIX §5): кнопка перехода в очередь —
            // образцы для «Сравнить» рождаются из готовых задач.
            return col.child(
                div()
                    .id("compare-empty")
                    .test_support()
                    .aria_label("Сравнений нет")
                    .flex()
                    .flex_col()
                    .gap(step(2))
                    .child(
                        div()
                            .text_size(font(2))
                            .text_color(gpui_color(palette.muted))
                            .child("Сравнений нет"),
                    )
                    .child(button(
                        "compare-empty-queue",
                        "Очередь",
                        palette,
                        true,
                        false,
                        &self.alloc_focus(cx, "compare-empty-queue"),
                        cx,
                        |this, _, cx| {
                            this.tab = Tab::Queue;
                            cx.notify();
                        },
                    )),
            );
        }
        let mut list = div().flex().flex_col().gap(step(2));
        for (i, card) in cards.iter().enumerate() {
            let status = if let Some(broken) = &card.broken {
                format!("битый файл: {broken}")
            } else if card.decided {
                "решение принято".to_string()
            } else {
                "ждёт решения владельца".to_string()
            };
            let aria = format!("{} · {} · {}", card.title, card.question, status);
            let selected = self.compare_selected.as_deref() == Some(card.file.as_str());
            let file_pick = card.file.clone();
            list = list.child(
                div()
                    .id(format!("review-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&self.alloc_focus(cx, &format!("review:{file_pick}")))
                    .aria_label(aria.clone())
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .border_1()
                    .border_color(gpui_color(if selected {
                        palette.accent
                    } else {
                        palette.line
                    }))
                    .bg(gpui_color(if selected {
                        palette.surface
                    } else {
                        palette.bg2
                    }))
                    .cursor_pointer()
                    .hover(|style| style.border_color(gpui_color(palette.muted)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.compare_selected = Some(file_pick.clone());
                        cx.notify();
                    }))
                    .child(div().text_size(font(2)).child(card.title.clone()))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(aria),
                    ),
            );
        }
        col = col.child(list);
        if let Some(file) = &self.compare_selected {
            col = col.child(self.compare_detail(file, palette, cx));
        }
        col.child(
            div()
                .id("cmp-status")
                .role(gpui_kit::Role::Status)
                .test_support()
                .aria_label(self.compare_status.clone())
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(self.compare_status.clone()),
        )
    }

    /// Деталь выбранной карточки: пары с вердиктами или элементы с оценками,
    /// затем решение с комментарием. Документ перечитывается из фасада в рендере.
    fn compare_detail(&self, file: &str, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let doc = match self.facade.review_detail(file) {
            Ok(doc) => doc,
            Err(err) => {
                return div()
                    .id("cmp-detail-error")
                    .test_support()
                    .aria_label(err.to_string())
                    .text_size(font(1))
                    .text_color(gpui_color(Status::Err.color(self.theme)))
                    .child(err.to_string())
                    .into_any_element();
            }
        };
        let mut col = div()
            .id("cmp-detail")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(2))
            .p(step(2))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line));
        let is_set = doc.get("items").is_some_and(serde_json::Value::is_array);
        if is_set {
            col = col.child(self.compare_items_detail(&doc, file, palette, cx));
        } else {
            col = col.child(self.compare_pairs_detail(&doc, file, palette, cx));
        }
        // Решение + комментарий.
        let decisions: &[(&'static str, &'static str)] = if is_set {
            &[
                ("done", "Готово"),
                ("more", "Ещё"),
                ("viewed", "Посмотрел"),
                ("reject-all", "Отклонить всё"),
            ]
        } else {
            &[
                ("approve-a", "Утвердить A"),
                ("approve-b", "Утвердить B"),
                ("reject-all", "Отклонить всё"),
                ("more", "Ещё"),
                ("viewed", "Посмотрел"),
                ("equal", "Одинаково"),
            ]
        };
        let mut decide_row = div().flex().flex_wrap().items_center().gap(step(1));
        for (decision, label) in decisions {
            let file_decide = file.to_owned();
            decide_row = decide_row.child(button(
                format!("cmp-decide-{}", decision.replace('-', "_")),
                *label,
                palette,
                false,
                false,
                &self.alloc_focus(
                    cx,
                    &format!("cmp-decide-{}:{file}", decision.replace('-', "_")),
                ),
                cx,
                move |this, _, cx| {
                    this.compare_decide(&file_decide, decision, cx);
                },
            ));
        }
        col = col
            .child(field(
                &self.compare_comment_input,
                "cmp-comment",
                "Комментарий к решению",
                palette,
            ))
            .child(decide_row);
        col.into_any_element()
    }

    /// Элементы набора в детали «Сравнить»: вердикты и рейтинг кнопками.
    fn compare_items_detail(
        &self,
        doc: &serde_json::Value,
        file: &str,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut col = div().flex().flex_col().gap(step(2));
        let scale = doc
            .get("scale")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(5);
        if let Some(items) = doc.get("items").and_then(serde_json::Value::as_array) {
            for (index, item) in items.iter().enumerate() {
                let item_id = item
                    .get("id")
                    .and_then(serde_json::Value::as_str)
                    .map_or_else(|| format!("{:02}", index + 1), ToOwned::to_owned);
                let label = item
                    .get("label")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("без подписи")
                    .to_owned();
                let current_verdict = item
                    .get("verdict")
                    .and_then(serde_json::Value::as_str)
                    .map(ToOwned::to_owned);
                let current_rating = item.get("rating").and_then(serde_json::Value::as_i64);
                let item_path = item
                    .get("path")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let mut row = div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .child(self.compare_side(
                        format!("cmp-item-preview-{index}"),
                        label,
                        &item_path,
                        palette,
                        cx,
                    ));
                let mut verdicts = div().flex().flex_wrap().gap(step(1));
                for verdict in ["take", "process", "improve", "no"] {
                    let file_verdict = file.to_owned();
                    let item_pick = item_id.clone();
                    verdicts = verdicts.child(button(
                        format!("cmp-item-{item_id}-{verdict}"),
                        verdict,
                        palette,
                        current_verdict.as_deref() == Some(verdict),
                        false,
                        &self.alloc_focus(cx, &format!("cmp-item-{file}-{item_id}-{verdict}")),
                        cx,
                        move |this, _, cx| {
                            let body = serde_json::json!({ "verdict": verdict });
                            this.compare_set_item(&file_verdict, &item_pick, &body, cx);
                        },
                    ));
                }
                for rating in 1..=scale {
                    let file_rating = file.to_owned();
                    let item_pick = item_id.clone();
                    verdicts = verdicts.child(button(
                        format!("cmp-item-{item_id}-r{rating}"),
                        rating.to_string(),
                        palette,
                        current_rating == Some(rating),
                        false,
                        &self.alloc_focus(cx, &format!("cmp-item-{file}-{item_id}-r{rating}")),
                        cx,
                        move |this, _, cx| {
                            let body = serde_json::json!({ "rating": rating });
                            this.compare_set_item(&file_rating, &item_pick, &body, cx);
                        },
                    ));
                }
                row = row.child(verdicts);
                col = col.child(row);
            }
        }
        col
    }

    /// Пары A/B в детали «Сравнить»: вердикт пары кнопками (`Reviews.SetPair`).
    fn compare_pairs_detail(
        &self,
        doc: &serde_json::Value,
        file: &str,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut col = div().flex().flex_col().gap(step(2));
        if let Some(pairs) = doc.get("pairs").and_then(serde_json::Value::as_array) {
            let _ = pairs;
            for (index, pair) in pairs.iter().enumerate() {
                let side_label = |side: &str| -> String {
                    let label = pair
                        .get(side)
                        .and_then(|side_value| side_value.get("label"))
                        .and_then(serde_json::Value::as_str);
                    label.map_or_else(
                        || {
                            pair.get(side)
                                .and_then(|side_value| side_value.get("path"))
                                .and_then(serde_json::Value::as_str)
                                .map_or_else(String::new, |path| {
                                    std::path::Path::new(path).file_name().map_or_else(
                                        || path.to_owned(),
                                        |name| name.to_string_lossy().into_owned(),
                                    )
                                })
                        },
                        ToOwned::to_owned,
                    )
                };
                // Ключ фокуса пары — по идентичности сторон (id/path), не по позиции:
                // перестановка пар не перевяжет фокус на чужую пару (ревью D1).
                let pair_part = |side: &str| -> String {
                    pair.get(side)
                        .and_then(|v| v.get("id"))
                        .and_then(serde_json::Value::as_str)
                        .map(ToOwned::to_owned)
                        .or_else(|| {
                            pair.get(side)
                                .and_then(|v| v.get("path"))
                                .and_then(serde_json::Value::as_str)
                                .map(ToOwned::to_owned)
                        })
                        .unwrap_or_else(|| side_label(side))
                };
                let pair_key = format!("{file}|{}|{}", pair_part("a"), pair_part("b"));
                let current = pair
                    .get("verdict")
                    .and_then(serde_json::Value::as_str)
                    .map(ToOwned::to_owned);
                let side_path = |side: &str| -> String {
                    pair.get(side)
                        .and_then(|v| v.get("path"))
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned()
                };
                let mut row = div().flex().flex_col().gap(step(1)).child(
                    div()
                        .flex()
                        .gap(step(2))
                        .child(self.compare_side(
                            format!("cmp-pair-preview-{index}-a"),
                            format!("A: {}", side_label("a")),
                            &side_path("a"),
                            palette,
                            cx,
                        ))
                        .child(div().flex_1())
                        .child(self.compare_side(
                            format!("cmp-pair-preview-{index}-b"),
                            format!("B: {}", side_label("b")),
                            &side_path("b"),
                            palette,
                            cx,
                        )),
                );
                let mut verdicts = div().flex().flex_wrap().gap(step(1));
                for (verdict, label) in [
                    ("a", "Лучше A"),
                    ("b", "Лучше B"),
                    ("equal", "Одинаково"),
                    ("both-bad", "Оба плохо"),
                ] {
                    let file_verdict = file.to_owned();
                    verdicts = verdicts.child(button(
                        format!("cmp-pair-{index}-{verdict}"),
                        label,
                        palette,
                        current.as_deref() == Some(verdict),
                        false,
                        &self.alloc_focus(cx, &format!("cmp-pair-{pair_key}-{verdict}")),
                        cx,
                        move |this, _, cx| {
                            this.compare_set_pair(&file_verdict, index, verdict, cx);
                        },
                    ));
                }
                row = row.child(verdicts);
                col = col.child(row);
            }
        }
        col
    }

    // ── «Хочу» ──

    /// Список идей: добавить, отметить, удалить — настоящий CRUD через фасад.
    #[allow(clippy::too_many_lines)]
    fn wish_screen(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let items = self.facade.wishlist_items();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(Self::screen_title(
                palette,
                "ХОЧУ",
                "Идеи на потом",
                wishlist_view::summary(&items),
            ));
        col = col.child(
            div()
                .flex()
                .items_center()
                .gap(step(2))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap(step(1))
                        .child(div().text_size(font(1)).child("Новая идея"))
                        .child(field(&self.wish_input, "wish-input", "Новая идея", palette)),
                )
                .child(button(
                    "wish-add",
                    "Добавить",
                    palette,
                    true,
                    false,
                    &self.alloc_focus(cx, "wish-add"),
                    cx,
                    |this, _, cx| {
                        this.wish_add(cx);
                    },
                )),
        );
        if items.is_empty() {
            col = col.child(
                div()
                    .id("wish-empty")
                    .test_support()
                    .aria_label(wishlist_view::empty_text())
                    .text_size(font(2))
                    .text_color(gpui_color(palette.muted))
                    .child(wishlist_view::empty_text()),
            );
        } else {
            let mut list = div().flex().flex_col().gap(step(1));
            for (i, item) in items.iter().enumerate() {
                let toggle_id = item.id.clone();
                let remove_id = item.id.clone();
                let done = item.done;
                list = list.child(
                    div()
                        .id(format!("wish-item-{i}"))
                        .test_support()
                        .aria_label(wishlist_view::item_label(item))
                        .flex()
                        .items_center()
                        .gap(step(2))
                        .p(step(2))
                        .bg(gpui_color(palette.bg2))
                        .border_1()
                        .border_color(gpui_color(palette.line))
                        .child(
                            div()
                                .id(format!("wish-toggle-{i}"))
                                .role(gpui_kit::Role::Button)
                                .test_support()
                                .track_focus(
                                    &self.alloc_focus(cx, &format!("wish-toggle:{toggle_id}")),
                                )
                                .aria_label(if done {
                                    "Снять отметку"
                                } else {
                                    "Отметить сделанным"
                                })
                                .w(px(16.))
                                .h(px(16.))
                                .flex_shrink_0()
                                .bg(gpui_color(if done { palette.accent } else { palette.bg }))
                                .border_1()
                                .border_color(gpui_color(palette.line))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.wish_toggle(&toggle_id, cx);
                                })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_size(font(2))
                                .text_color(gpui_color(if done {
                                    palette.muted
                                } else {
                                    palette.text
                                }))
                                .text_ellipsis()
                                .child(item.text.clone()),
                        )
                        .child(button(
                            format!("wish-remove-{i}"),
                            "Удалить",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, &format!("wish-remove:{remove_id}")),
                            cx,
                            move |this, _, cx| {
                                this.wish_remove(&remove_id, cx);
                            },
                        )),
                );
            }
            col = col.child(list);
        }
        if let Some(warning) = self.facade.wishlist_warning() {
            col = col.child(
                div()
                    .id("wish-warning")
                    .test_support()
                    .aria_label(warning.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(Status::Err.color(self.theme)))
                    .child(warning),
            );
        }
        col.child(
            div()
                .id("wish-status")
                .role(gpui_kit::Role::Status)
                .test_support()
                .aria_label(self.wish_status.clone())
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(self.wish_status.clone()),
        )
    }

    /// Добавить идею: текст из поля, ошибка — дословно.
    fn wish_add(&mut self, cx: &mut Context<Self>) {
        let text = self.wish_input.read(cx).value().to_string();
        self.wish_status = match self.facade.wish_add(&text) {
            Ok(item) => SharedString::from(format!("добавлено: {}", item.text)),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Переключить «сделано».
    fn wish_toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        self.wish_status = match self.facade.wish_toggle(id) {
            Ok(done) => SharedString::from(if done {
                "отмечено сделанным"
            } else {
                "снова в работе"
            }),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Удалить идею.
    fn wish_remove(&mut self, id: &str, cx: &mut Context<Self>) {
        self.wish_status = match self.facade.wish_remove(id) {
            Ok(()) => SharedString::from("удалено"),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    // ── «Что работает» и «Настройки» ──

    /// «Что работает»: индикаторы ПК/движков из снимка фасада (наполняет
    /// cli-refresher поверх studio-proc); нет снимка — честное «нет данных».
    /// Кнопок действий нет (правило 4): только чтение/детект.
    fn health_screen(&self, palette: Palette) -> impl IntoElement {
        let mut col = div().flex().flex_col().gap(step(3)).child(
            div()
                .flex()
                .flex_col()
                .gap(step(1))
                .child(
                    div()
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child("ЧТО РАБОТАЕТ"),
                )
                .child(div().text_size(font(5)).child("Движки и ПК")),
        );
        let indicators = self.facade.health_indicators();
        if indicators.is_empty() {
            return col.child(
                div()
                    .id("health-empty")
                    .test_support()
                    .aria_label(health::no_data_text())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(health::no_data_text()),
            );
        }
        let mut rows = div().flex().flex_col().gap(step(1));
        for indicator in &indicators {
            let lamp_color = match indicator.level {
                studio_api::health::HealthLevel::Ok => Status::Ok.color(self.theme),
                studio_api::health::HealthLevel::Warn => palette.accent,
                studio_api::health::HealthLevel::Bad => Status::Err.color(self.theme),
            };
            rows = rows.child(
                div()
                    .id(format!("health-row-{}", indicator.key))
                    .test_support()
                    .aria_label(format!(
                        "{}: {} — {}",
                        indicator.label, indicator.value, indicator.tip
                    ))
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .bg(gpui_color(palette.bg2))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(step(2))
                            .child(
                                div()
                                    .w(px(8.))
                                    .h(px(8.))
                                    .flex_shrink_0()
                                    .bg(gpui_color(lamp_color)),
                            )
                            .child(div().text_size(font(2)).child(indicator.label))
                            .child(div().flex_1())
                            .child(div().text_size(font(1)).child(indicator.value.clone())),
                    )
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child(indicator.tip.clone()),
                    ),
            );
        }
        col = col.child(rows);
        if let Some(snapshot) = self.facade.health_snapshot() {
            col = col.child(self.health_services_list(&snapshot, palette));
        }
        col
    }

    /// Карточки служб «Что работает» по снимку (состояния текстом, кнопок нет).
    fn health_services_list(
        &self,
        snapshot: &studio_api::health::HealthSnapshot,
        palette: Palette,
    ) -> impl IntoElement {
        let settings = self.facade.settings();
        let cards = studio_api::health::service_cards(snapshot, &settings);
        let mut services = div().flex().flex_col().gap(step(1));
        for card in &cards {
            services = services.child(
                div()
                    .id(format!("health-service-{}", card.key))
                    .test_support()
                    .aria_label(format!(
                        "{}: {} — {}",
                        card.name, card.state_text, card.detail
                    ))
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .p(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.bg2))
                    .child(div().text_size(font(1)).child(card.name.clone()))
                    .child(div().flex_1())
                    .when(card.pid.is_some() || card.ram_mb.is_some(), |row| {
                        use std::fmt::Write as _;
                        let mut meta = String::new();
                        if let Some(pid) = card.pid {
                            let _ = write!(meta, "PID {pid}");
                        }
                        if let Some(ram_mb) = card.ram_mb {
                            if !meta.is_empty() {
                                meta.push_str(" · ");
                            }
                            let _ = write!(meta, "{ram_mb} МБ");
                        }
                        row.child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(palette.muted))
                                .child(meta),
                        )
                    })
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(card.state_text.clone()),
                    ),
            );
        }
        services
    }

    /// Применить «Вариантов по умолчанию» (6.4b): парсинг здесь, диапазон
    /// и запись — фасад/ядро. Ошибка — дословно в статус-строку.
    fn settings_apply_count(&mut self, cx: &mut Context<Self>) {
        let text = self.settings_count_input.read(cx).value().trim().to_owned();
        self.settings_status = match text.parse::<i32>() {
            Ok(value) => match self.facade.update_default_count(value) {
                Ok(()) => {
                    SharedString::from(format!("Сохранено: вариантов по умолчанию — {value}"))
                }
                Err(err) => SharedString::from(err.to_string()),
            },
            Err(_) => SharedString::from(format!(
                "настройка «Вариантов по умолчанию» недопустима: {text} — введи целое число"
            )),
        };
        cx.notify();
    }

    /// Применить «Режим переписчика» (6.4b): множество режимов — ядро.
    fn settings_apply_rewrite(&mut self, cx: &mut Context<Self>) {
        let text = self
            .settings_rewrite_input
            .read(cx)
            .value()
            .trim()
            .to_owned();
        self.settings_status = match self.facade.update_rewrite_mode(&text) {
            Ok(()) => SharedString::from(format!("Сохранено: режим переписчика — {text}")),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// «Настройки»: группы строк; два поля правятся (6.4b), остальные — чтение.
    fn settings_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let view = self.facade.settings_view();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(Self::screen_title(
                palette,
                "НАСТРОЙКИ",
                "Пути и числа",
                "Значения из settings.json; правятся только два поля ниже — остальные read-only",
            ));
        let mut list = div().flex().flex_col().gap(step(1));
        let mut current_group: Option<&'static str> = None;
        let mut group_index = 0usize;
        for row in settings::rows(&view) {
            // Заголовок секции при смене группы (v6 группы Настроек).
            if current_group != Some(row.group) {
                current_group = Some(row.group);
                list = list.child(
                    div()
                        .id(format!("settings-group-{group_index}"))
                        .test_support()
                        .aria_label(row.group)
                        .pt(step(2))
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child(row.group.to_uppercase()),
                );
                group_index += 1;
            }
            list = list.child(self.settings_row_item(&row, palette, bp, cx));
        }
        col = col.child(list);
        // Статус правки (6.4b): успех или отказ валидации дословно.
        col = col.child(
            div()
                .id("settings-status")
                .role(gpui_kit::Role::Status)
                .test_support()
                .aria_label(self.settings_status.clone())
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(self.settings_status.clone()),
        );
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

    /// Ряд правки поля настроек (6.4b): ввод (placeholder — текущее значение)
    /// + кнопка «Применить» через фасад.
    fn settings_edit_controls(
        &self,
        row: &settings::SettingRow,
        input: &Entity<InputState>,
        apply_id: &'static str,
        apply: fn(&mut Self, &mut gpui_kit::Context<Self>),
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(step(2))
            .child(field(
                input,
                format!("settings-input-{}", row.key),
                format!("сейчас: {}", row.value),
                palette,
            ))
            .child(button(
                apply_id,
                "Применить",
                palette,
                false,
                false,
                &self.alloc_focus(cx, apply_id),
                cx,
                move |this, _, cx| apply(this, cx),
            ))
    }

    /// Одна строка «Настроек»: два поля — с правкой (6.4b), остальные — чтение.
    fn settings_row_item(
        &self,
        row: &settings::SettingRow,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let aria = format!("{}: {}", row.label, row.value);
        // На узком окне подпись над значением: длинные пути не влезают в строку.
        let narrow = bp == layout::Breakpoint::Narrow;
        let mut item = div()
            .id(format!("settings-row-{}", row.key))
            .test_support()
            .aria_label(aria)
            .p(step(1))
            .border_b_1()
            .border_color(gpui_color(palette.bg2));
        // Редактируемые поля (6.4b): ввод + «Применить» через фасад;
        // остальные строки — read-only как раньше.
        let editable = match row.key {
            "default-count" => Some((
                &self.settings_count_input,
                "settings-apply-count",
                Self::settings_apply_count as fn(&mut Self, &mut gpui_kit::Context<Self>),
            )),
            "rewrite-mode" => Some((
                &self.settings_rewrite_input,
                "settings-apply-rewrite",
                Self::settings_apply_rewrite as fn(&mut Self, &mut gpui_kit::Context<Self>),
            )),
            _ => None,
        };
        if let Some((input, apply_id, apply)) = editable {
            let edit_row = self.settings_edit_controls(row, input, apply_id, apply, palette, cx);
            if narrow {
                item = item
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(row.label),
                    )
                    .child(edit_row);
            } else {
                item = item
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .w(px(200.))
                            .flex_shrink_0()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(row.label),
                    )
                    .child(div().flex_1().min_w(px(0.)).child(edit_row));
            }
        } else if narrow {
            item = item
                .flex()
                .flex_col()
                .gap(step(1))
                .child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child(row.label),
                )
                .child(
                    div()
                        .min_w(px(0.))
                        .text_size(font(1))
                        .text_ellipsis()
                        .child(row.value.clone()),
                );
        } else {
            item = item
                .flex()
                .items_center()
                .gap(step(2))
                .child(
                    div()
                        .w(px(200.))
                        .flex_shrink_0()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child(row.label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(font(1))
                        .text_ellipsis()
                        .child(row.value.clone()),
                );
        }
        item
    }
    // ── Инспектор ──

    /// Инспектор: «что будет использовано» — модель, лицензия, VRAM, время.
    #[allow(clippy::too_many_lines)]
    fn inspector(&self, palette: Palette) -> impl IntoElement {
        let mut col = div()
            .id("inspector")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(2))
            .w(px(layout::INSPECTOR_PX))
            .flex_shrink_0()
            .min_h(px(0.))
            .p(step(4))
            .bg(gpui_color(palette.bg2))
            .border_l_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("ЧТО БУДЕТ ИСПОЛЬЗОВАНО"),
            );
        match self.tab {
            Tab::Create => {
                if let Some(recipe) = self.selected_recipe_info() {
                    let count = self.facade.settings_view().default_count;
                    col = col
                        .child(div().text_size(font(2)).child(recipe.title.clone()))
                        .child(Self::kv(palette, "время", recipe.eta.clone()))
                        .child(Self::kv(palette, "вариантов", count.to_string()));
                    // Компонент — три строки: роль, модель, «лицензия · VRAM».
                    for use_ in &recipe.uses {
                        col = col.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(step(1))
                                .child(
                                    div()
                                        .text_size(font(0))
                                        .text_color(gpui_color(palette.muted))
                                        .child(use_.role.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(font(1))
                                        .text_ellipsis()
                                        .child(use_.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(font(0))
                                        .text_color(gpui_color(palette.muted))
                                        .text_ellipsis()
                                        .child(format!("{} · VRAM {}", use_.license, use_.vram)),
                                ),
                        );
                    }
                } else {
                    col = col.child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("Рецепт не выбран."),
                    );
                }
                // Показываем имя проекта: selected_project хранит id (payload projectId).
                let project_name = self
                    .facade
                    .projects()
                    .projects
                    .iter()
                    .find(|p| p.id == *self.selected_project)
                    .map_or_else(
                        || self.selected_project.to_string(),
                        |p| p.name.clone(),
                    );
                col.child(Self::kv(palette, "проект", project_name))
            }
            Tab::Queue => {
                let snapshot = self.facade.queue_snapshot();
                let row = self
                    .selected_row
                    .as_deref()
                    .and_then(|id| snapshot.rows.iter().find(|row| row.id == id))
                    .or_else(|| snapshot.rows.first());
                match row {
                    Some(row) => {
                        let mut col = col
                            .child(div().text_size(font(2)).child(row.topic.clone()))
                            .child(Self::kv(palette, "статус", queue::status_label(&row.status)))
                            .child(Self::kv(palette, "группа", row.group.clone()))
                            .child(Self::kv(palette, "рецепт", row.recipe_title.clone()))
                            .child(Self::kv(
                                palette,
                                "ETA",
                                row.eta.clone().unwrap_or_else(|| "—".to_string()),
                            ))
                            .child(Self::kv(palette, "добавлено", row.added.clone()));
                        // Идущая задача: лоадер конвейера по доле expected (leftSec из снимка).
                        if let (Some(expected), Some(left)) = (row.expected_sec, row.left_sec) {
                            if expected > 0 {
                                let progress = (1.0
                                    - f64::from(i32::try_from(left).unwrap_or(i32::MAX))
                                        / f64::from(i32::try_from(expected).unwrap_or(i32::MAX)))
                                .clamp(0.0, 1.0);
                                col = col.child(loader::loader(
                                    palette,
                                    "Генерация",
                                    Some(progress),
                                    !self.facade.animations_enabled(),
                                ));
                            }
                        }
                        col
                    }
                    None => col.child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("Очередь пуста."),
                    ),
                }
            }
            Tab::Wishlist => col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("Идеи хранятся в app/wishlist.json. Отметка «сделано» не ставит задачу в очередь."),
            ),
            Tab::Results => col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("Файлы показываются только из папок результатов (песочница студии)."),
            ),
            Tab::Compare => col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("Карточки лежат в app/reviews. Решение принимает владелец."),
            ),
            Tab::Health => col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("Состояние движков придёт от демона — в этом срезе данных нет."),
            ),
            Tab::Settings => col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("Правка настроек — отдельная задача: валидация и атомарная запись."),
            ),
        }
    }

    /// Строка «подпись — значение» в инспекторе: одна строка, подпись 80 px.
    fn kv(palette: Palette, key: &str, value: impl Into<SharedString>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(step(2))
            .child(
                div()
                    .w(px(80.))
                    .flex_shrink_0()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(key.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(font(1))
                    .text_ellipsis()
                    .child(value.into()),
            )
    }

    /// Инспектор листом поверх контента (компактное и узкое окно).
    fn inspector_sheet(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("inspector-sheet")
            .test_support()
            .absolute()
            .top(px(layout::HEADER_PX))
            .right(px(0.))
            .bottom(px(layout::STATUS_PX))
            .w(px(layout::INSPECTOR_PX))
            .flex()
            .flex_col()
            .gap(step(2))
            .p(step(4))
            .bg(gpui_color(palette.surface))
            .border_l_1()
            .border_color(gpui_color(palette.line))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("ЧТО БУДЕТ ИСПОЛЬЗОВАНО"),
                    )
                    .child(button(
                        "inspector-close",
                        "Закрыть",
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "inspector-close"),
                        cx,
                        |this, _, cx| {
                            this.inspector_open = false;
                            cx.notify();
                        },
                    )),
            )
            .child(self.inspector_body(palette))
    }

    /// Тело инспектора без рамки (для листа).
    fn inspector_body(&self, palette: Palette) -> impl IntoElement {
        let full = self.inspector(palette);
        div().flex().flex_col().gap(step(2)).child(full)
    }

    // ── Статус-строка ──

    /// Статус-строка 28 px: очередь слева, раздел и тема справа.
    fn status_bar(&self, palette: Palette, bp: layout::Breakpoint) -> impl IntoElement {
        let counts = self.facade.queue_snapshot().counts;
        let vram = self
            .facade
            .health_snapshot()
            .and_then(|snapshot| snapshot.gpu)
            .map_or_else(
                || "VRAM —".to_owned(),
                |gpu| {
                    let gb = |mb: u64| f64::from(u32::try_from(mb).unwrap_or(u32::MAX)) / 1024.0;
                    format!("VRAM {:.1}/{:.1} ГБ", gb(gpu.used_mb), gb(gpu.total_mb))
                },
            );
        let summary = if bp == layout::Breakpoint::Narrow {
            format!("{} ждут · {} идёт", counts.waiting, counts.running)
        } else {
            format!(
                "{} ждут ▶ · {} идёт · {} готово · {}",
                counts.waiting, counts.running, counts.done, vram
            )
        };
        let status = self.status_text();
        div()
            .id("status-bar")
            .test_support()
            .flex()
            .items_center()
            .justify_between()
            .h(px(layout::STATUS_PX))
            .px(step(2))
            .bg(gpui_color(palette.bg2))
            .border_t_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(1))
                    .child(chrome::lamp(
                        if counts.running > 0 {
                            Status::Generating
                        } else {
                            Status::Pending
                        },
                        self.theme,
                    ))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(summary),
                    ),
            )
            .when(self.toast.is_some(), |row| {
                let (text, _) = self.toast.as_ref().expect("toast задан веткой when");
                row.child(
                    div()
                        .id("toast")
                        .role(gpui_kit::Role::Alert)
                        .test_support()
                        .aria_label(text.clone())
                        .px(step(2))
                        .py(step(1))
                        .bg(gpui_color(palette.bg2))
                        .border_1()
                        .border_color(gpui_color(palette.line))
                        .text_size(font(0))
                        .text_color(gpui_color(palette.text))
                        .child(text.clone()),
                )
            })
            .child(
                div()
                    .id("status")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .aria_label(status.clone())
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(status),
            )
    }

    // ── Палитра команд ──

    /// Палитра команд: поле фильтра и список действий.
    fn command_palette(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let query = self.palette_input.read(cx).value().to_string();
        let found = command::filter(&query);
        let mut list = div().flex().flex_col().gap(step(1));
        if found.is_empty() {
            list = list.child(
                div()
                    .id("command-empty")
                    .test_support()
                    .aria_label("Ничего не найдено")
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child("Ничего не найдено — измени запрос."),
            );
        }
        let selected_index = self.palette_selected.min(found.len().saturating_sub(1));
        for (index, command) in found.into_iter().enumerate() {
            list = list.child(Self::command_item(
                command,
                &query,
                index == selected_index,
                palette,
                cx,
            ));
        }
        div()
            .id("command-overlay")
            .test_support()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .flex()
            .justify_center()
            .pt(px(96.))
            .px(step(3))
            .child(
                div()
                    .id("command-panel")
                    .test_support()
                    .w_full()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(step(2))
                    .p(step(3))
                    .bg(gpui_color(palette.surface))
                    .border_2()
                    .border_color(gpui_color(palette.accent))
                    .shadow_lg()
                    .child(field(
                        &self.palette_input,
                        "command-input",
                        "Куда идём? Начни печатать",
                        palette,
                    ))
                    .child(list)
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child("Esc — закрыть · Ctrl+K — открыть"),
                    ),
            )
    }

    /// Строка команды палитры: подпись с подсветкой совпавших букв (v6 fuzzy
    /// `.cmd mark`); выбранная ↑↓ строка — рамка акцентом + заливка bg2.
    fn command_item(
        command: command::Command,
        query: &str,
        is_selected: bool,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let action = command.action;
        let marks = command::matched_indices(command.label, query);
        let mut segments: Vec<(String, bool)> = Vec::new();
        for (index, ch) in command.label.chars().enumerate() {
            let on = marks.contains(&index);
            match segments.last_mut() {
                Some((text, last_on)) if *last_on == on => text.push(ch),
                _ => segments.push((ch.to_string(), on)),
            }
        }
        let mut label_el = div().flex().text_size(font(2));
        for (text, on) in segments {
            label_el = label_el.child(
                div()
                    .text_color(gpui_color(if on { palette.accent } else { palette.text }))
                    .child(text),
            );
        }
        div()
            .id(format!("command-{}", command.id))
            .role(gpui_kit::Role::Button)
            .test_support()
            .aria_label(command.label)
            .border_1()
            .border_color(gpui_color(if is_selected {
                palette.accent
            } else {
                palette.surface
            }))
            .bg(gpui_color(if is_selected {
                palette.bg2
            } else {
                palette.surface
            }))
            .flex()
            .items_center()
            .gap(step(2))
            .px(step(2))
            .py(step(1))
            .cursor_pointer()
            .hover(|style| style.bg(gpui_color(palette.bg2)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.run_action(action, window, cx);
            }))
            .child(label_el)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(command.hint),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = self.palette();
        let width = f32::from(window.viewport_size().width);
        let bp = layout::Breakpoint::from_width(width);
        let mut root = div()
            .id("shell")
            .flex()
            .flex_col()
            .size_full()
            .bg(gpui_color(palette.bg))
            .text_color(gpui_color(palette.text))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_key(event, window, cx);
            }))
            .child(self.header(palette, bp, cx));
        let mut body = div().flex().flex_1().min_h(px(0.));
        if bp.shows_sidebar() {
            // Ручное сворачивание на Wide = рейл Compact (v6 200→56).
            let side_bp = if self.nav_collapsed && bp == layout::Breakpoint::Wide {
                layout::Breakpoint::Compact
            } else {
                bp
            };
            body = body.child(self.sidebar(palette, side_bp, cx));
        }
        body = body.child(self.work_area(palette, bp, cx));
        if bp.shows_inspector() && !self.inspector_hidden {
            body = body.child(self.inspector(palette));
        }
        root = root.child(body);
        if bp == layout::Breakpoint::Narrow {
            root = root.child(self.bottom_nav(palette, cx));
        }
        root = root.child(self.status_bar(palette, bp));
        if self.palette_open {
            root = root.child(self.command_palette(palette, cx));
        }
        if self.inspector_open && !bp.shows_inspector() {
            root = root.child(self.inspector_sheet(palette, cx));
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Порядок разделов замкнут в обе стороны и совпадает с `ALL`.
    #[test]
    fn tab_order_is_closed_ring() {
        for (i, tab) in Tab::ALL.iter().enumerate() {
            let next = Tab::ALL[(i + 1) % Tab::ALL.len()];
            let prev = Tab::ALL[(i + Tab::ALL.len() - 1) % Tab::ALL.len()];
            assert_eq!(tab.next(), next, "{:?}.next", tab.label());
            assert_eq!(tab.prev(), prev, "{:?}.prev", tab.label());
        }
    }

    /// Дизер-бар очереди: доля закрашенных клеток сетки 36×4 ≈ проценту на
    /// всей шкале (ревью №1: одна строка y=0 насыщалась на 66%).
    #[test]
    fn dither_bar_grid_matches_fraction() {
        for fraction in [0.0f64, 0.1, 0.33, 0.5, 0.66, 0.9, 1.0] {
            let filled = (0..36usize)
                .map(|x| {
                    (0..4usize)
                        .filter(move |&y| studio_theme::dither::filled(x, y, fraction))
                        .count()
                })
                .sum::<usize>();
            let filled_u32 = u32::try_from(filled).expect("клеток ≤ 144");
            let share = f64::from(filled_u32) / (36.0 * 4.0);
            // Квант Bayer 4×4 — 1/16; допуск с запасом на сетку 36 не кратной 4.
            assert!(
                (share - fraction).abs() <= 0.09,
                "fraction {fraction}: доля закрашенного {share:.3}"
            );
        }
    }

    /// Цвет-конвертер точно раскладывает каналы (bg dark v6 tessl = 0a/0a/0c).
    #[test]
    fn gpui_color_keeps_channels() {
        let c = gpui_color(Palette::DARK.bg);
        assert_eq!(c, rgb(0x0a_0a_0c));
    }

    /// Начальная геометрия — утверждённое исключение (decisions.md 09.12.2026, P0-B.3).
    #[test]
    fn window_geometry_is_approved_exception() {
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

    /// Сообщения ошибок запуска — «что случилось + что сделать».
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
