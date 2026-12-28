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
//! Окно запускают два входа (задача 6.1a): бинарник `ais-ui` и субкоманда
//! `ais ui` (studio-cli, D-P6-5). Оба зовут [`run`] — код окна один.

mod app;
mod startup;
pub use startup::show_startup_error;

pub mod ask;
pub mod chrome;
pub mod command;
pub mod create;
mod custom_photo;
pub mod health;
pub mod interview;
pub mod layout;
pub mod loader;
pub mod photo_install;
pub mod queue;
pub mod results;
pub mod settings;
pub mod storage_gate;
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

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::test::TestSupportExt;
use gpui_kit::{
    Context, Entity, FocusHandle, Focusable, KeyDownEvent, Render, SharedString, Window, div, px,
    rgb,
};
use studio_api::{KnownQueueStatus, QueueRow, QueueSnapshot, QueueStatus, ReadFacade};
use studio_installer::install::{InstallRequest, install_kit};
use studio_installer::place::InstallDirs;
use studio_installer::plan::{CatalogData, InstallPlan};
use studio_installer::{CancelFlag, LocalSource};
use studio_theme::{Palette, Status, Theme, tokens};

use chrome::Icon;
use command::Action;
use interview::{InterviewQuestion, answer_of, question_at};

// Tab/Shift+Tab внутри полей gpui-kit: контекст «Input» привязывает Tab
// к IndentInline (редакторная семантика Textarea) — для полей формы Tab
// обязан двигаться по Tab-остановкам (UIX §5), поэтому Shell перевязывает
// клавиши на эти экшены и сам делает focus_next/prev окна.
#[allow(clippy::derive_partial_eq_without_eq)]
mod focus_actions {
    gpui_kit::actions!(ais_ui, [FocusNextField, FocusPrevField]);
}
use focus_actions::{FocusNextField, FocusPrevField};

/// Девять разделов окна — навигация слева (UIX §1: объекты, а не «модули»).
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
    /// «Расходы» — токены и деньги прогонов (BACKLOG «Цена модели + учёт денег»).
    Spend,
    /// «Настройки» — числа и пути из `settings.json`.
    Settings,
    /// «Документы» - чтение базы знаний `docs\*.md` в окне.
    Docs,
}

impl Tab {
    /// Порядок разделов в навигации и в Tab-порядке фокуса — один список.
    pub const ALL: [Self; 9] = [
        Self::Create,
        Self::Queue,
        Self::Results,
        Self::Compare,
        Self::Wishlist,
        Self::Health,
        Self::Spend,
        Self::Settings,
        Self::Docs,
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
            Self::Spend => "tab-spend",
            Self::Settings => "tab-settings",
            Self::Docs => "tab-docs",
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
            Self::Spend => "Расходы",
            Self::Settings => "Настройки",
            Self::Docs => "Документы",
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
            Self::Spend => Icon::Spend,
            Self::Settings => Icon::Settings,
            Self::Docs => Icon::Docs,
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
            Self::Health => Self::Spend,
            Self::Spend => Self::Settings,
            Self::Settings => Self::Docs,
            Self::Docs => Self::Create,
        }
    }

    /// Предыдущий раздел по порядку (стрелка влево).
    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::Create => Self::Docs,
            Self::Queue => Self::Create,
            Self::Results => Self::Queue,
            Self::Compare => Self::Results,
            Self::Wishlist => Self::Compare,
            Self::Health => Self::Wishlist,
            Self::Spend => Self::Health,
            Self::Settings => Self::Spend,
            Self::Docs => Self::Settings,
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

/// Заголовок для показа: ведущий эмодзи/символ рецептов (`📷 Фото — …` в
/// recipes.json) срезается — в UI иконка рисуется пикселем по kind (бан
/// эмодзи-иконок pixel-style), данные JSON при этом не правятся.
#[must_use]
pub fn clean_title(title: &str) -> String {
    let stripped = title
        .trim_start()
        .trim_start_matches(|c: char| !c.is_alphanumeric());
    let stripped = stripped.trim_start();
    if stripped.is_empty() {
        title.trim().to_string()
    } else {
        stripped.to_string()
    }
}

/// Местное время `HH:MM:SS` для ридаута инспектора. Windows — `GetLocalTime`
/// (приложение целевое под Windows, корневой `AGENTS.md`); прочее — UTC.
#[must_use]
pub fn local_time_hms() -> String {
    #[cfg(windows)]
    let (hour, minute, second) = {
        #[repr(C)]
        struct SystemTimeParts {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        unsafe extern "system" {
            fn GetLocalTime(parts: *mut SystemTimeParts);
        }
        let mut parts = SystemTimeParts {
            year: 0,
            month: 0,
            day_of_week: 0,
            day: 0,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        // SAFETY: parts — валидный буфер из 8 u16 под SYSTEMTIME kernel32.
        unsafe { GetLocalTime(std::ptr::addr_of_mut!(parts)) };
        (parts.hour, parts.minute, parts.second)
    };
    #[cfg(not(windows))]
    let (hour, minute, second) = {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs() % 86_400);
        (
            u16::try_from(secs / 3600).unwrap_or(0),
            u16::try_from((secs % 3600) / 60).unwrap_or(0),
            u16::try_from(secs % 60).unwrap_or(0),
        )
    };
    format!("{hour:02}:{minute:02}:{second:02}")
}

/// Модальный оверлей (диалог): стек [`Shell::overlay_stack`] хранит порядок
/// открытия, Esc закрывает верхний слой (P0 UI-аудита, пункт 2: стек оверлеев
/// вместо независимых флагов).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Overlay {
    /// Палитра команд (Ctrl+K).
    Palette,
    /// Лист инспектора (компактное и узкое окно).
    InspectorSheet,
    /// Просмотрщик результата: путь файла (P0 UI-аудита, пункт 5).
    Viewer(SharedString),
    /// Пошаговый диалог-интервью (скилл `harness-interview`): вопрос →
    /// ответ владельца → следующий вопрос (BACKLOG §2).
    Interview,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CreateSection {
    Editor,
    Models,
    Tools,
}

/// Оболочка окна: шапка, навигация, рабочая область, инспектор, статус-строка.
///
/// Флаги — состояния слоёв окна (форма, лист, палитра, меню); модальные слои
/// живут стеком [`Overlay`]; один enum на четыре независимых слоя был бы
/// ложной связью.
#[allow(clippy::struct_excessive_bools)]
pub struct Shell {
    create_section: CreateSection,
    tab: Tab,
    theme: Theme,
    /// Модель всех экранов: данные — только через фасад.
    facade: Arc<ReadFacade>,
    topic_input: Entity<InputState>,
    brief_input: Entity<TextareaState>,
    param_inputs: BTreeMap<String, Entity<InputState>>,
    /// Id выбранного проекта из фасада (НЕ имя): в `payload` уходит `projectId`,
    /// который читает `BuildJob`. Имя для показа резолвится
    /// из фасада в месте рендера (инспектор).
    selected_project: SharedString,
    selected_recipe: SharedString,
    ad_voice: bool,
    ad_song: bool,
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
    /// Режим «Подробно» (индекс в [`HARNESS_MODES`]) и последний переписанный промпт.
    harness_mode: usize,
    harness_rewritten: SharedString,
    /// Пошаговый диалог-интервью: индекс текущего вопроса и ответы владельца
    /// (ключ — id вопроса; режим — общий [`Shell::harness_mode`]).
    interview_index: usize,
    interview_answers: BTreeMap<String, String>,
    interview_input: Entity<InputState>,
    interview_status: SharedString,
    /// Диалог-интервью в работе (открыт или прерван, не завершён): флаг
    /// `open` файла состояния — прерванный диалог восстанавливается при
    /// следующем запуске (правило state-owner).
    interview_active: bool,
    queue_status: SharedString,
    worker_start: storage_gate::WorkerStart,
    // Конструктор Shell также используют изолированные превью и тесты без HTTP.
    desktop_api: bool,
    /// Статус экрана «Результаты» (reveal/open папки файла; ошибка — дословно).
    results_status: SharedString,
    /// Выбранная строка очереди (master–detail): id задачи.
    selected_row: Option<String>,
    /// Фильтр очереди по группе (v6); `None` — все группы.
    queue_group: Option<String>,
    /// Форма параметров раскрыта (UIX §4.1: «Изменить» на месте, без модальных окон).
    show_params: bool,
    /// Стек модальных оверлеев (низ — первый открытый): Esc закрывает верхний.
    overlay_stack: Vec<Overlay>,
    /// Навигация свёрнута в рейл вручную (v6 кнопка в шапке); на Compact
    /// рейл и так по брейкпоинту — флаг действует только на Wide.
    nav_collapsed: bool,
    /// Инспектор скрыт вручную на Wide (v6 кнопка в шапке).
    inspector_hidden: bool,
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
    /// Экран выбора хранилища (ROOT R2.3): шаг (выбор/предложение раскладки),
    /// ввод пути и статус-строка (отказ привязки — дословно из ядра).
    storage_step: storage_gate::Step,
    storage_path_input: Entity<InputState>,
    storage_message: SharedString,
    /// Панель установки фото-комплекта (PHOTO.2): выбранный комплект (id),
    /// ввод папки источника, каталог (проецируется один раз при открытии —
    /// образец `docs_init`), план состава, состояние и результат. Текст —
    /// [`photo_install`] (чистый модуль: честные «неизвестно»/«хеш не проверен»).
    custom_photo: custom_photo::Form,
    photo_kit: Option<String>,
    photo_source_input: Entity<InputState>,
    photo_catalog: Option<CatalogData>,
    photo_catalog_error: SharedString,
    photo_plan: Option<InstallPlan>,
    photo_phase: photo_install::Phase,
    photo_status: SharedString,
    /// Прогресс хука `on_chunk` (additive PHOTO.2): смещение ПОСЛЕДНЕЙ выборки
    /// в байтах (хук вызывается на каждом блоке; смещение каждого компонента
    /// начинается с нуля — подпись честна, [`photo_install::progress_text`]).
    photo_bytes: u64,
    /// «Документы»: список `docs\*.md`, выбранный документ и его текст.
    docs_list: Vec<String>,
    docs_selected: Option<String>,
    docs_text: SharedString,
    docs_status: SharedString,
    /// Ключ разрушительного действия, ждущего второго клика («remove:<id>», «clear»).
    pending_confirm: Option<String>,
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
    /// Ключ Tab-остановки, которая сейчас в фокусе: считается в начале кадра
    /// (`refresh_focus_key`), хелперы рисуют по флагу видимый ринг
    /// (P0 UI-аудита, пункт 1). `None` — фокус не на известной остановке.
    focused_key: Option<String>,
}

/// Tab-остановка кадра: хэндл фокуса + находится ли она в фокусе сейчас
/// (P0 UI-аудита, пункт 1: видимый фокус — ринг рисуется по флагу;
/// `FocusHandle::is_focused` требует `&Window`, которого у хелперов нет).
struct FocusStop {
    handle: FocusHandle,
    focused: bool,
}

impl Shell {
    /// Оболочка на тёмной теме (тема по умолчанию — `studio_theme::THEME_DEFAULT`).
    #[allow(clippy::too_many_lines)] // конструктор: все состояния слоёв + подписки окна одним телом.
    pub fn new(facade: Arc<ReadFacade>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Tab в контексте «Input» → focus_next/prev вместо IndentInline
        // Textarea (см. FocusNextField): регистр позже дефолтов gpui-kit-init,
        // обработчики — on_action корня в Render.
        cx.bind_keys(vec![
            gpui_kit::KeyBinding::new("tab", FocusNextField, Some("Input")),
            gpui_kit::KeyBinding::new("shift-tab", FocusPrevField, Some("Input")),
        ]);
        // Смена фокуса → перерисовка сразу (видимый ринг, P0 UI-аудита
        // пункт 1): наблюдатель pending-входа срабатывает на смену фокуса
        // (образец — gpui test_pending_input_observers_notified_on_focus_change).
        // Наблюдатель живёт в окне (pending_input_observers), хэндл — detach.
        cx.observe_pending_input(window, |_this, _window, cx| {
            cx.notify();
        })
        .detach();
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
        let mut shell = Self {
            tab: Tab::ALL[0],
            create_section: CreateSection::Editor,
            theme: tokens::THEME_DEFAULT,
            facade,
            topic_input: cx.new(|cx| InputState::new(window, cx)),
            brief_input: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .placeholder(
                        "Опиши одним абзацем: что получить (например: портрет в стиле pixel-art, 16:9, два варианта, мягкий дизер, янтарная лужа)",
                    )
                    .rows(4)
            }),
            param_inputs,
            selected_project: SharedString::from(selected_project),
            selected_recipe: SharedString::from(selected_recipe),
            ad_voice: false,
            ad_song: false,
            create_status: SharedString::new(""),
            ask_status: SharedString::new(""),
            harness_skills: Vec::new(),
            harness_selected: Vec::new(),
            harness_files: Vec::new(),
            harness_dir_input: cx.new(|cx| InputState::new(window, cx)),
            harness_status: SharedString::new(""),
            harness_mode: 0,
            harness_rewritten: SharedString::new(""),
            interview_index: 0,
            interview_answers: BTreeMap::new(),
            interview_input: cx.new(|cx| InputState::new(window, cx)),
            interview_status: SharedString::new(""),
            interview_active: false,
            queue_status: SharedString::new(""),
            worker_start: storage_gate::WorkerStart::default(),
            desktop_api: false,
            results_status: SharedString::new(""),
            selected_row: None,
            queue_group: None,
            show_params: true,
            overlay_stack: Vec::new(),
            nav_collapsed: false,
            inspector_hidden: false,
            palette_input: cx.new(|cx| InputState::new(window, cx)),
            palette_selected: 0,
            toast: None,
            incidents_seen: 0,
            wish_input: cx.new(|cx| InputState::new(window, cx)),
            wish_status: SharedString::new(""),
            compare_selected: None,
            compare_status: SharedString::new(""),
            compare_comment_input: cx.new(|cx| InputState::new(window, cx)),
            settings_count_input: cx.new(|cx| InputState::new(window, cx)),
            settings_rewrite_input: cx.new(|cx| InputState::new(window, cx)),
            settings_status: SharedString::new(""),
            storage_step: storage_gate::Step::default(),
            storage_path_input: cx.new(|cx| InputState::new(window, cx)),
            storage_message: SharedString::new(""),
            custom_photo:custom_photo::Form::new(window,cx),
            photo_kit: None,
            photo_source_input: cx.new(|cx| InputState::new(window, cx)),
            photo_catalog: None,
            photo_catalog_error: SharedString::new(""),
            photo_plan: None,
            photo_phase: photo_install::Phase::default(),
            photo_status: SharedString::new(""),
            photo_bytes: 0,
            docs_list: Vec::new(),
            docs_selected: None,
            docs_text: SharedString::new(""),
            docs_status: SharedString::new(""),
            pending_confirm: None,
            tab_focus,
            theme_focus,
            nav_focus,
            inspector_focus,
            dyn_focus: RefCell::new(BTreeMap::new()),
            focused_key: None,
        };
        if !shell.storage_gate_visible() {
            shell.load_storage_views(window, cx);
        }
        // Экран выбора хранилища (ROOT R2.3): при видимом экране фокус на ввод
        // пути — клавиатурный путь начинается сразу (Enter/Esc с первого кадра).
        if shell.storage_gate_visible() {
            let handle = shell.storage_path_input.read(cx).focus_handle(cx);
            handle.focus(window, cx);
        }
        shell
    }

    /// Загружаем данные только выбранного профиля, включая первое подключение
    /// в уже открытом окне. Подписки и цикл перерисовки остаются прежними.
    fn load_storage_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.incidents_seen, self.toast) = incidents_toast(&self.facade);
        self.harness_skills = self.facade.harness_skills().unwrap_or_default();
        let (list, first, text) = docs_init(&self.facade);
        self.docs_list = list;
        self.docs_selected = first;
        self.docs_text = text.into();
        self.refresh_photo_catalog();
        let state = self.facade.interview_state().unwrap_or_default();
        self.interview_active = state.open;
        self.interview_index = state.index;
        self.interview_answers = state.answers;
        self.harness_mode = HARNESS_MODES
            .iter()
            .position(|(_, kind)| *kind == state.mode)
            .unwrap_or(0);
        if self.interview_active {
            self.overlay_stack.push(Overlay::Interview);
            let saved = answer_of(&self.interview_answers, self.interview_question());
            self.interview_input
                .update(cx, |input, cx| input.set_value(saved, window, cx));
            self.interview_input
                .read(cx)
                .focus_handle(cx)
                .focus(window, cx);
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
    fn alloc_focus(&self, cx: &Context<Self>, key: &str) -> FocusStop {
        let handle = self
            .dyn_focus
            .borrow_mut()
            .entry(key.to_owned())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let focused = self.focused_key.as_deref() == Some(key);
        FocusStop { handle, focused }
    }

    /// Ключ Tab-остановки в фокусе этого кадра (P0 UI-аудита, пункт 1):
    /// пул `dyn_focus` и статические хэндлы опрашиваются через
    /// `is_focused(window)` — `&Window` есть только в `render`, поэтому ключ
    /// считается один раз в начале кадра, а хелперы читают флаг из [`FocusStop`].
    fn refresh_focus_key(&mut self, window: &Window) {
        let mut found = None;
        for (key, handle) in self.dyn_focus.borrow().iter() {
            if handle.is_focused(window) {
                found = Some(key.clone());
                break;
            }
        }
        if found.is_none() {
            for (key, handle) in [
                ("theme", &self.theme_focus),
                ("nav-toggle", &self.nav_focus),
                ("inspector-toggle", &self.inspector_focus),
            ] {
                if handle.is_focused(window) {
                    found = Some((*key).to_string());
                    break;
                }
            }
        }
        if found.is_none() {
            for (index, handle) in self.tab_focus.iter().enumerate() {
                if handle.is_focused(window) {
                    found = Some(format!("tab:{index}"));
                    break;
                }
            }
        }
        self.focused_key = found;
    }

    /// Ключ контрола в фокусе (headless-тесты видимого фокуса): `None` —
    /// фокус не на известной Tab-остановке.
    #[must_use]
    pub fn focused_control_key(&self) -> Option<String> {
        self.focused_key.clone()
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
        self.push_overlay(Overlay::Palette);
        self.palette_selected = 0;
        let handle = self.palette_input.read(cx).focus_handle(cx);
        handle.focus(window, cx);
        cx.notify();
    }

    /// Закрыть палитру; фокус возвращается на раздел-источник (UIX §5).
    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay_stack
            .retain(|overlay| *overlay != Overlay::Palette);
        let index = self.tab_index();
        self.tab_focus[index].focus(window, cx);
        cx.notify();
    }

    /// Оверлей открыт (лежит в стеке).
    fn overlay_open(&self, overlay: &Overlay) -> bool {
        self.overlay_stack.contains(overlay)
    }

    /// Открыть оверлей: на вершину стека (повторный push того же слоя — no-op).
    fn push_overlay(&mut self, overlay: Overlay) {
        if !self.overlay_stack.contains(&overlay) {
            self.overlay_stack.push(overlay);
        }
    }

    /// Esc: закрыть ВЕРХНИЙ оверлей стека (P0 UI-аудита, пункт 2). Фокус
    /// возвращается на источник: палитра — на раздел, лист — на кнопку,
    /// которая его открыла (хэндл жив в пуле `dyn_focus`).
    fn close_top_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.overlay_stack.pop() {
            // Палитра и просмотрщик возвращают фокус на раздел-источник.
            Some(Overlay::Palette | Overlay::Viewer(_)) => {
                let index = self.tab_index();
                self.tab_focus[index].focus(window, cx);
            }
            Some(Overlay::InspectorSheet) => {
                if let Some(handle) = self.dyn_focus.borrow().get("inspector-open") {
                    handle.focus(window, cx);
                }
            }
            // Диалог интервью возвращает фокус на кнопку-источник «Интервью».
            Some(Overlay::Interview) => {
                if let Some(handle) = self.dyn_focus.borrow().get("harness-interview") {
                    handle.focus(window, cx);
                }
            }
            None => {}
        }
        cx.notify();
    }

    /// Закрыть лист инспектора (кнопка «Закрыть» и Esc): фокус — на кнопку
    /// «Что будет использовано», если она есть в кадре (компактное окно).
    fn close_inspector_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay_stack
            .retain(|overlay| *overlay != Overlay::InspectorSheet);
        if let Some(handle) = self.dyn_focus.borrow().get("inspector-open") {
            handle.focus(window, cx);
        }
        cx.notify();
    }

    // ── Просмотрщик результата (P0 UI-аудита, пункт 5) ──

    /// Открыть просмотрщик файла результата: стек оверлеев + фокус на
    /// «Закрыть» (клавиатурный путь: Esc — закрыть, Enter — действие).
    fn open_viewer(&mut self, file: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay_stack
            .retain(|overlay| !matches!(overlay, Overlay::Viewer(_)));
        self.overlay_stack
            .push(Overlay::Viewer(SharedString::from(file)));
        let stop = self.alloc_focus(cx, "viewer-close");
        stop.handle.focus(window, cx);
        cx.notify();
    }

    /// Закрыть просмотрщик (кнопка «Закрыть» и Esc): фокус — на раздел.
    fn close_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay_stack
            .retain(|overlay| !matches!(overlay, Overlay::Viewer(_)));
        let index = self.tab_index();
        self.tab_focus[index].focus(window, cx);
        cx.notify();
    }

    // ── Пошаговый диалог-интервью (скилл harness-interview, BACKLOG §2) ──

    /// Банк вопросов текущего режима (режим — общий с панелью harness:
    /// план/задача/фича/очистка, у каждого свой набор — матрица скилла).
    fn interview_questions(&self) -> &'static [InterviewQuestion] {
        interview::questions_for(HARNESS_MODES[self.harness_mode].1)
    }

    /// Текущий вопрос диалога (индекс клампится: за границами — последний).
    fn interview_question(&self) -> &'static InterviewQuestion {
        question_at(self.interview_questions(), self.interview_index)
    }

    /// Сохранить состояние диалога в файл (`data\interview.json`): прерванный
    /// диалог восстановится при следующем запуске (правило state-owner).
    /// Ошибку записи показываем честно в статусе диалога.
    fn interview_persist(&mut self) {
        let state = studio_api::InterviewState {
            open: self.interview_active,
            mode: HARNESS_MODES[self.harness_mode].1.to_string(),
            index: self.interview_index,
            answers: self.interview_answers.clone(),
        };
        if let Err(err) = self.facade.interview_save(&state) {
            self.interview_status = SharedString::from(err.to_string());
        }
    }

    /// Открыть диалог: стек оверлеев + фокус на поле ответа; поле получает
    /// сохранённый ответ текущего вопроса (продолжение с места). Состояние
    /// пишется в файл (`open=true` — прерванный диалог восстановится).
    fn open_interview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.interview_active = true;
        self.push_overlay(Overlay::Interview);
        let question = self.interview_question();
        let saved = answer_of(&self.interview_answers, question);
        self.interview_input
            .update(cx, |input, cx| input.set_value(saved, window, cx));
        let handle = self.interview_input.read(cx).focus_handle(cx);
        handle.focus(window, cx);
        self.interview_status = SharedString::from("Один вопрос за раз; пропуск — в «неизвестно».");
        self.interview_persist();
        cx.notify();
    }

    /// Закрыть диалог (Esc и клик мимо): фокус — на кнопку-источник «Интервью».
    /// Диалог считается прерванным (`open` остаётся true) — восстановление при
    /// следующем запуске; состояние сохраняется в файл.
    fn close_interview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay_stack
            .retain(|overlay| *overlay != Overlay::Interview);
        if let Some(handle) = self.dyn_focus.borrow().get("harness-interview") {
            handle.focus(window, cx);
        }
        self.interview_persist();
        cx.notify();
    }

    /// Записать ответ текущего вопроса (пустой ответ не записывается —
    /// правило скилла: нет ответа → «неизвестно», а не догадка) и очистить поле.
    fn interview_record(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.interview_input.read(cx).value().to_string();
        let question_id = self.interview_question().id;
        if answer.trim().is_empty() {
            self.interview_answers.remove(question_id);
        } else {
            self.interview_answers
                .insert(question_id.to_owned(), answer.trim().to_owned());
        }
        self.interview_input.update(cx, |input, cx| {
            input.set_value(String::new(), window, cx);
        });
    }

    /// Следующий вопрос (кламп по последнему): поле очищено `interview_record`.
    fn interview_advance(&mut self, cx: &mut Context<Self>) {
        let last = self.interview_questions().len().saturating_sub(1);
        self.interview_index = (self.interview_index + 1).min(last);
        self.interview_persist();
        cx.notify();
    }

    /// «Назад»: предыдущий вопрос, поле получает сохранённый ответ (на первом
    /// вопрос — no-op, как у клампа `question_at`).
    fn interview_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.interview_record(window, cx);
        self.interview_index = self.interview_index.saturating_sub(1);
        let saved = answer_of(&self.interview_answers, self.interview_question());
        self.interview_input
            .update(cx, |input, cx| input.set_value(saved, window, cx));
        self.interview_persist();
        cx.notify();
    }

    /// «Пропустить»: ответ не записывается (уйдёт в «неизвестно» брифа),
    /// следующий вопрос.
    fn interview_skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.interview_answers.remove(self.interview_question().id);
        self.interview_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        self.interview_advance(cx);
    }

    /// Enter в поле ответа: следующий вопрос; на последнем — «Завершить».
    fn interview_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.interview_questions().len().saturating_sub(1);
        if self.interview_index >= last {
            self.interview_finish(window, cx);
        } else {
            self.interview_record(window, cx);
            self.interview_advance(cx);
        }
    }

    /// «Завершить»: собрать бриф из ответов и подключить существующее
    /// переписывание (финальный шаг диалога — не дублируем переписывание).
    /// Бриф виден в панели сразу; если переписчик недоступен — честный статус.
    /// Диалог завершён (`open=false`), состояние сохранено.
    fn interview_finish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.interview_record(window, cx);
        let kind = HARNESS_MODES[self.harness_mode].1;
        let brief =
            interview::assemble_brief(kind, self.interview_questions(), &self.interview_answers);
        self.harness_rewritten = SharedString::from(brief.clone());
        self.interview_active = false;
        self.close_interview(window, cx);
        self.rewrite_idea(&brief, kind, cx);
    }

    /// Путь файла совпадает с путём в реестре keep: регистр и хвостовые
    /// разделители Windows не важны (`keep_set` нормализует путь сам).
    fn same_file_path(a: &str, b: &str) -> bool {
        fn trim_seps(path: &str) -> &str {
            path.trim_end_matches(['\\', '/'])
        }
        trim_seps(a).eq_ignore_ascii_case(trim_seps(b))
    }

    /// Файл в избранном (штамп keep): реестр `data\keep.json` через фасад.
    /// Ошибку чтения реестра считаем «не отмечен» (штамп не виден — честно).
    fn is_stamped(&self, file: &str) -> bool {
        match self.facade.keep_stamped() {
            Ok(paths) => paths.iter().any(|path| Self::same_file_path(path, file)),
            Err(_) => false,
        }
    }

    /// Штамп «в избранное» с файла/снятие: отказ фасада (вне песочницы или
    /// файла нет) — дословно в статус экрана «Результаты».
    fn keep_toggle(&mut self, file: &str, cx: &mut Context<Self>) {
        let stamped = self.is_stamped(file);
        self.results_status = match self.facade.keep_set(file, !stamped) {
            Ok(true) if !stamped => SharedString::from("Файл в избранном"),
            Ok(true) => SharedString::from("Штамп избранного снят"),
            Ok(false) => SharedString::from("Файл вне песочницы output или отсутствует"),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// Скопировать путь файла в буфер обмена (системный буфер gpui).
    fn copy_result_path(&mut self, file: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(file.to_string()));
        self.results_status = SharedString::from("Путь скопирован в буфер");
        cx.notify();
    }

    /// Клавиатура окна: Ctrl+K — палитра, Ctrl+1…7 — разделы, F5 — обновить
    /// снимок, Esc — закрыть слой; в палитре ↑↓/Enter ведут выбор команды.
    #[allow(clippy::too_many_lines)] // диспетчер клавиш: один разбор состояний (палитра, очередь, тема).
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        // Экран выбора хранилища (ROOT R2.3): экран один — навигация скрыта;
        // Esc отменяет/пропускает. Enter привязывает/создаёт папки ТОЛЬКО когда
        // фокус не на кнопке гейта (`focused_key` = None — фокус на вводе или
        // ничем): кнопки gpui-kit активируются на key-up (`track_focus` +
        // `on_click`), и безусловный key-down-обработчик дублировал бы действие
        // («Пропустить» + Enter создавал папки вопреки пропуску; «Отмена» +
        // Enter привязывал). При фокусе на кнопке активацию оставляет key-up
        // самой кнопки. Клавиши ввода обрабатывает поле само; слои окна
        // (палитра, F5, Ctrl+цифра) пока экран виден — неактивны.
        if self.storage_gate_visible() {
            match key {
                "enter" if self.focused_key.is_none() => {
                    if self.storage_step == storage_gate::Step::Choose {
                        self.storage_bind(window, cx);
                    } else {
                        self.storage_create_dirs(window, cx);
                    }
                }
                "escape" => self.storage_cancel(window, cx),
                _ => {}
            }
            return;
        }
        if event.keystroke.modifiers.control {
            if key == "k" {
                // Ctrl+K - переключатель: открыть или закрыть (P0 UI-аудита).
                if self.overlay_open(&Overlay::Palette) {
                    self.close_palette(window, cx);
                } else {
                    self.open_palette(window, cx);
                }
                return;
            }
            // Ctrl+Enter: поставить задачу из «Создать» (v6; та же кнопка,
            // что «Поставить в очередь» — ▶ движкам это не запускает).
            if key == "enter" {
                if self.tab == Tab::Create && self.create_section == CreateSection::Editor {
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
        if self.overlay_open(&Overlay::Palette) {
            let query = self.palette_input.read(cx).value().to_string();
            let found = command::filter(&query);
            match key {
                "tab" => {
                    // Фокус-ловушка палитры (P0 UI-аудита): Tab/Shift+Tab листают
                    // команды, а не уводят фокус в фон.
                    if !found.is_empty() {
                        let len = found.len();
                        self.palette_selected = if event.keystroke.modifiers.shift {
                            (self.palette_selected + len - 1) % len
                        } else {
                            (self.palette_selected + 1) % len
                        };
                    }
                    cx.notify();
                    return;
                }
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
        // Пошаговый диалог-интервью: Enter — записать ответ и следующий
        // вопрос (на последнем — завершить). Esc — общий блок ниже (верх стека).
        if self.overlay_open(&Overlay::Interview) && key == "enter" {
            self.interview_enter(window, cx);
            return;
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
        // Esc-стек оверлеев (P0 UI-аудита, пункт 2): закрывается верхний слой.
        if key == "escape" && !self.overlay_stack.is_empty() {
            self.close_top_overlay(window, cx);
        } else if key == "escape" && self.escape_custom_photo() {
            // Инлайновые подтверждения своей фото-панели (прецедент Esc —
            // отмена в storage/interview-диалогах): «Вернуть пару» и
            // «Подключить» сбрасываются, оверлеи не тронуты. Кнопка
            // подтверждения исчезает из дерева — фокус на «Проверить»,
            // иначе клавиши перестают диспатчиться (путь фокуса gpui).
            self.alloc_focus(cx, "custom-photo-check")
                .handle
                .focus(window, cx);
            cx.notify();
        }
    }

    /// Выполнить команду палитры.
    fn run_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::Go(tab) => self.tab = tab,
            Action::ToggleTheme => self.toggle_theme(),
        }
        self.overlay_stack
            .retain(|overlay| *overlay != Overlay::Palette);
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

/// Многострочное поле брифа (`.textarea` v6: surface, рамка 1px, min-height).
/// `Textarea` gpui-kit не несёт `ElementId` (только `accessibility_id`) — обёртка
/// с id и тем же focus-handle состояния: клик/Tab/фокус-тесты видят поле брифа
/// как раньше, ввод уходит в Textarea по её собственным обработчикам.
fn textarea_field(
    input: &Entity<TextareaState>,
    id: &'static str,
    label: &'static str,
    palette: Palette,
    cx: &Context<Shell>,
) -> impl IntoElement {
    let focus = input.read(cx).focus_handle(cx);
    div()
        .id(id)
        .test_support()
        .track_focus(&focus)
        .flex()
        .on_click(cx.listener(move |this, _, window, cx| {
            this.brief_input.read(cx).focus_handle(cx).focus(window, cx);
        }))
        // Tab перехватывается экшенами FocusNextField/FocusPrevField
        // (биндинг в Shell::new) — здесь только фокус ввода по клику.
        .child(
            Textarea::new(input)
                .aria_label(label)
                .px(step(2))
                .py(step(1))
                .bg(gpui_color(palette.surface))
                .text_color(gpui_color(palette.text))
                .border_1()
                .border_color(gpui_color(palette.line))
                .w_full(),
        )
}

/// Короткая лицензия для бейджа рецепта: Apache-2.0 → Apache, MIT — как есть,
/// прочее — первое слово («GPL-3.0 (программа)» → GPL-3.0).
fn license_short(license: &str) -> String {
    let lower = license.to_lowercase();
    if lower.contains("apache") {
        return "Apache".to_string();
    }
    if lower.contains("mit") {
        return "MIT".to_string();
    }
    if lower.contains("cc-by") {
        return "CC-BY".to_string();
    }
    license
        .split_whitespace()
        .next()
        .unwrap_or(license)
        .to_string()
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
    Some(format!("Этап «{stage}» · {:.0}%", percent.round()))
}

/// Деньги строки расхода: микрорубли → «X ₽»; цен в реестре нет — `empty`
/// («нет цен в реестре» в карточке, «нет цен» в статус-баре — ширина строки).
fn spend_money_text(cost_micro: Option<u64>, empty: &str) -> String {
    cost_micro.map_or_else(
        || empty.to_owned(),
        |micro| format!("{} ₽", studio_core::spend::format_micro(micro)),
    )
}

/// Сегмент «расход» статус-бара: токены и деньги по ценам реестра `Models`;
/// прогонов нет — «расход: нет данных» (BACKLOG «Цена модели + учёт денег»,
/// usage не выдумываем).
fn spend_status_text(totals: &studio_core::spend::SpendTotals) -> String {
    if totals.runs == 0 {
        return "расход: нет данных".to_owned();
    }
    let money = spend_money_text(totals.cost_micro, "нет цен");
    format!("расход: {} ток · {money}", totals.tokens_total())
}

/// Кнопка оболочки: 1 px граница, наведение светлее, primary — акцентная рамка 2 px.
/// `big` — `.btn.big` v6 (16rem × 3rem, только постановка в очередь).
/// `stop` — Tab-остановка этого кадра (`Shell::alloc_focus`): с ней
/// `track_focus` + `on_click` активируется с клавиатуры (Enter/Space),
/// как у кнопок шапки; в фокусе — видимый ринг 2 px (P0 UI-аудита, пункт 1).
#[allow(clippy::too_many_arguments)]
fn button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    primary: bool,
    big: bool,
    stop: &FocusStop,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    button_with_aria(id, label, palette, primary, big, stop, cx, handler, None)
}

/// aria-состояние кнопки оболочки (разрыв №3 аудита 15.12): `Expanded` —
/// раскрытие формы («Изменить»/«Свернуть», паритет app.js:385), `Toggled` —
/// нажатое состояние (aria-pressed, паритет index.html:56). gpui-pre 0.3.14
/// не даёт aria-current/aria_pressed — ближайшее доступное состояние.
enum ButtonAria {
    Expanded(bool),
    Toggled(bool),
}

/// Кнопка оболочки с aria-состоянием: тело общее с [`button`], состояние
/// вешается на тот же элемент (иначе вызовы без aria не пришлось бы менять).
#[allow(clippy::too_many_arguments)]
fn button_with_aria(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    palette: Palette,
    primary: bool,
    big: bool,
    stop: &FocusStop,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
    aria: Option<&ButtonAria>,
) -> impl IntoElement {
    let mut base = div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .test_support()
        .track_focus(&stop.handle)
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
    if stop.focused {
        // Видимый фокус (P0 UI-аудита, пункт 1; токен FOCUS_RING_PX = 2):
        // ринг акцентом; у primary рамка уже акцентная — ринг контрастным.
        base = base.border_2().border_color(gpui_color(if primary {
            palette.text
        } else {
            palette.accent
        }));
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
    if let Some(ButtonAria::Expanded(value)) = aria {
        base = base.aria_expanded(*value);
    } else if let Some(ButtonAria::Toggled(value)) = aria {
        base = base.aria_toggled(gpui_kit::Toggled::from(*value));
    }
    base
}

/// Малая кнопка строки очереди: текст 10 px, отступы 8/2 — не сжимает строку.
/// `stop` — Tab-остановка кадра, как у `button`; в фокусе — ринг 2 px.
fn chip_button(
    id: impl Into<gpui_kit::ElementId>,
    label: &'static str,
    palette: Palette,
    stop: &FocusStop,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .test_support()
        .track_focus(&stop.handle)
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
        .when(stop.focused, |chip| {
            chip.border_2().border_color(gpui_color(palette.accent))
        })
        .child(label)
}

/// Чип выбора (v6): активный — акцентная рамка и текст. `aria` — полное имя
/// для скринридера («Группа: …», «Комплект: …», «Лицензия: …» — у одного
/// label не отражает роль чипа); состояние выбранности — aria-toggled
/// (прецедент a1230a7: активные элементы несут aria-состояние).
/// `stop` — Tab-остановка кадра, как у `button`; в фокусе — ринг 2 px.
fn group_chip(
    id: impl Into<gpui_kit::ElementId>,
    (label, aria): (SharedString, SharedString),
    active: bool,
    palette: Palette,
    stop: &FocusStop,
    cx: &Context<Shell>,
    handler: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .role(gpui_kit::Role::Button)
        .test_support()
        .track_focus(&stop.handle)
        .aria_label(aria)
        .aria_toggled(gpui_kit::Toggled::from(active))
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
        .when(stop.focused, |chip| {
            chip.border_2().border_color(gpui_color(palette.accent))
        })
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
        // Шапка v6 (styles.css .hdr/.brand): логотип-котик + «ais» 16px,
        // кнопка проекта, «NO. 04 · RUST GPUI»; справа — Команды, инспектор,
        // рейл, PillSwitch темы. Проект на узком окне скрыт (место кнопкам).
        let mut row = div()
            .id("header")
            .flex()
            .items_center()
            .gap(step(4))
            .h(px(layout::HEADER_PX))
            .px(step(4))
            .bg(gpui_color(palette.bg2))
            .border_b_1()
            .border_color(gpui_color(palette.line))
            .child(chrome::logo(palette))
            .child(div().text_size(font(3)).child("ais"));
        if bp != layout::Breakpoint::Narrow {
            row = row.child(self.project_button(palette, cx)).child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("NO. 04 · RUST GPUI"),
            );
        }
        let command_stop = self.alloc_focus(cx, "command-open");
        row.child(div().flex_1())
            .child(
                div()
                    .id("command-open")
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&command_stop.handle)
                    .aria_label("Команды")
                    .flex()
                    .items_center()
                    .gap(step(1))
                    .px(step(2))
                    .py(step(1))
                    .bg(gpui_color(palette.bg2))
                    .text_color(gpui_color(palette.text))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .cursor_pointer()
                    .hover(|style| style.border_color(gpui_color(palette.muted)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_palette(window, cx);
                    }))
                    .when(command_stop.focused, |button| {
                        button.border_2().border_color(gpui_color(palette.accent))
                    })
                    .child(div().text_size(font(1)).child("Команды"))
                    .when(bp != layout::Breakpoint::Narrow, |button| {
                        button.child(chrome::kbd("Ctrl K", palette))
                    }),
            )
            // v6: сворачивание навигации и инспектора кнопками шапки
            // (на Narrow навигация — нижняя полоса, рейл не нужен).
            .when(bp == layout::Breakpoint::Wide, |row| {
                row.child(self.inspector_toggle_button(palette, cx))
            })
            .when(bp != layout::Breakpoint::Narrow, |row| {
                row.child(self.nav_toggle_button(palette, cx))
            })
            .child(self.theme_toggle(palette, bp, cx))
    }

    /// Кнопка проекта в шапке (v6 `#projBtn`): имя текущего проекта;
    /// клик циклически переключает `selected_project` по списку фасада
    /// (payload формы «Создать» несёт тот же id).
    fn project_button(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let projects = self.facade.projects();
        let name = projects
            .projects
            .iter()
            .find(|p| p.id == *self.selected_project)
            .map_or_else(|| self.selected_project.to_string(), |p| p.name.clone());
        let project_stop = self.alloc_focus(cx, "project-open");
        div()
            .id("project-open")
            .role(gpui_kit::Role::Button)
            .test_support()
            .track_focus(&project_stop.handle)
            .aria_label(format!("Проект: {name} — переключить"))
            .flex()
            .items_center()
            .px(step(2))
            .py(step(1))
            .bg(gpui_color(palette.bg2))
            .text_color(gpui_color(palette.text))
            .border_1()
            .border_color(gpui_color(palette.line))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .when(project_stop.focused, |button| {
                button.border_2().border_color(gpui_color(palette.accent))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let ids: Vec<String> = this
                    .facade
                    .projects()
                    .projects
                    .into_iter()
                    .map(|p| p.id)
                    .collect();
                if ids.len() > 1 {
                    let pos = ids
                        .iter()
                        .position(|id| id == &*this.selected_project)
                        .unwrap_or(0);
                    this.selected_project = SharedString::from(ids[(pos + 1) % ids.len()].clone());
                    cx.notify();
                }
            }))
            .child(div().text_size(font(1)).child(format!("{name} ▾")))
    }

    /// Кнопка сворачивания навигации в рейл (v6 `#railBtn`, шапка).
    fn nav_toggle_button(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let focused = self.focused_key.as_deref() == Some("nav-toggle");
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
            .justify_center()
            .w(px(32.))
            .h(px(32.))
            .bg(gpui_color(palette.bg2))
            .border_1()
            // .icon-btn v6: рамка прозрачная до hover, нажатая — акцент.
            .border_color(gpui_color(if self.nav_collapsed {
                palette.accent
            } else {
                palette.bg2
            }))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.nav_collapsed = !this.nav_collapsed;
                cx.notify();
            }))
            .when(focused, |button| {
                button.border_2().border_color(gpui_color(palette.accent))
            })
            .child(chrome::icon(
                chrome::Icon::PanelH,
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
        let focused = self.focused_key.as_deref() == Some("inspector-toggle");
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
            .justify_center()
            .w(px(32.))
            .h(px(32.))
            .bg(gpui_color(palette.bg2))
            .border_1()
            // .icon-btn v6: рамка прозрачная до hover, нажатая — акцент.
            .border_color(gpui_color(if self.inspector_hidden {
                palette.accent
            } else {
                palette.bg2
            }))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.inspector_hidden = !this.inspector_hidden;
                cx.notify();
            }))
            .when(focused, |button| {
                button.border_2().border_color(gpui_color(palette.accent))
            })
            .child(chrome::icon(
                chrome::Icon::Grid,
                if self.inspector_hidden {
                    palette.accent
                } else {
                    palette.muted
                },
                palette.bg2,
            ))
    }

    /// Переключатель темы (`PillSwitch` v6, шаблон 4): роль switch (разрыв №3
    /// аудита 15.12; эталон index.html:64 `role="switch" aria-checked`),
    /// трек+куб; Space/Enter — toggle, стрелки — toggle, Home — тёмная,
    /// End — светлая (тесты 6.5b). Состояние — `aria_toggled` (checked =
    /// светлая тема, паритет app.js:1678).
    fn theme_toggle(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let focused = self.focused_key.as_deref() == Some("theme");
        div()
            .id("theme-toggle")
            .role(gpui_kit::Role::Switch)
            .test_support()
            .track_focus(&self.theme_focus)
            .aria_label(format!("Тема: {}", theme_label(self.theme)))
            .aria_toggled(gpui_kit::Toggled::from(self.theme == Theme::Light))
            .px(step(3))
            .py(step(1))
            .bg(gpui_color(palette.bg2))
            .border_1()
            .border_color(gpui_color(palette.line))
            .cursor_pointer()
            .hover(|style| style.border_color(gpui_color(palette.muted)))
            .when(focused, |pill| {
                pill.border_2().border_color(gpui_color(palette.accent))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.toggle_theme();
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                // Space/Enter НЕ разбираются здесь: gpui активирует фокусный
                // элемент с on_click клавишами Enter/Space сам (двойной разбор
                // дал бы два toggle — тест theme_toggle_space_and_enter_activate).
                match event.keystroke.key.as_str() {
                    "left" | "right" | "up" | "down" => this.toggle_theme(),
                    "home" => this.set_theme(Theme::Dark),
                    "end" => this.set_theme(Theme::Light),
                    _ => return,
                }
                cx.notify();
            }))
            // PillSwitch (v6, шаблон 4): трек 40×20 + куб акцента темы;
            // в тёмной куб слева, в светлой справа (витрина: checked = светлая).
            // Скругление трека 999px из макета не переносим — бан >4px
            // (studio-ui AGENTS; в DESIGN.md витрины — единственное исключение).
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .id("theme-pill-track")
                            .test_support()
                            .w(px(40.))
                            .h(px(20.))
                            .p(px(1.))
                            .flex()
                            .items_center()
                            .bg(gpui_color(palette.surface))
                            .border_1()
                            .border_color(gpui_color(palette.line))
                            .when(self.theme == Theme::Dark, |track| {
                                track.child(
                                    div()
                                        .w(px(16.))
                                        .h(px(16.))
                                        .flex_shrink_0()
                                        .bg(gpui_color(palette.accent)),
                                )
                            })
                            .when(self.theme == Theme::Light, |track| {
                                track.child(div().flex_1()).child(
                                    div()
                                        .w(px(16.))
                                        .h(px(16.))
                                        .flex_shrink_0()
                                        .bg(gpui_color(palette.accent)),
                                )
                            }),
                    )
                    // На узком окне — только трек, имя темы в aria_label.
                    // Подпись витрины — строчная («тёмная»).
                    .when(bp != layout::Breakpoint::Narrow, |row| {
                        row.child(
                            div()
                                .text_size(font(1))
                                .text_color(gpui_color(palette.muted))
                                .child(match self.theme {
                                    Theme::Dark => "тёмная",
                                    Theme::Light => "светлая",
                                }),
                        )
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
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        let mut col = div()
            .id("sidebar")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(0))
            .w(px(bp.nav_width()))
            .flex_shrink_0()
            // .nav v6: padding 12px 0 — пункты во всю ширину, отступы внутри.
            .py(step(3))
            .bg(gpui_color(palette.bg2))
            .border_r_1()
            .border_color(gpui_color(palette.line));
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            col = col.child(self.nav_item(tab, i, palette, bp, cx, snapshot));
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
        snapshot: &QueueSnapshot,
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
        // .nav button v6: min-height ~36, padding 4/16, gap 12, левый бар 2px
        // акцентом у текущего (aria-current), счётчик справа акцентом 10px.
        // Видимый фокус (P0 UI-аудита, пункт 1): в фокусе — 1-px акцентная
        // рамка по периметру (левый бар 2 px сохраняется).
        let focused = self.focused_key.as_deref() == Some(&format!("tab:{index}"));
        let mut item = div()
            .id(tab.id())
            .role(gpui_kit::Role::Button)
            .test_support()
            .track_focus(&self.tab_focus[index])
            .aria_label(tab.label())
            // Активный раздел — aria-selected (разрыв №3 аудита 15.12;
            // эталон app.js:854 `aria-current="true"`; gpui-pre 0.3.14 не
            // даёт aria-current — ближайшее доступное состояние).
            .aria_selected(selected)
            .flex()
            .items_center()
            .gap(step(3))
            .h(px(36.))
            .px(step(4))
            .border_l_2()
            .border_color(gpui_color(if selected {
                palette.accent
            } else {
                palette.bg2
            }))
            .bg(gpui_color(bg))
            .text_color(gpui_color(fg))
            .cursor_pointer()
            .hover(|style| style.bg(gpui_color(palette.surface)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                cx.notify();
            }))
            .when(focused, |item| {
                item.border_1()
                    .border_color(gpui_color(palette.accent))
                    .border_l_2()
            })
            .child(chrome::icon(tab.icon(), icon_color, bg));
        if bp == layout::Breakpoint::Compact {
            item = item.justify_center().px(px(0.));
        } else {
            item = item.child(div().text_size(font(2)).child(tab.label()));
            let count = match tab {
                Tab::Queue => {
                    let c = snapshot.counts;
                    c.waiting + c.running + c.paused + c.done + c.error + c.cancelled + c.other
                }
                Tab::Wishlist => self.facade.wishlist_items().len(),
                _ => 0,
            };
            if count > 0 {
                item = item.child(div().flex_1()).child(
                    div()
                        .text_size(font(0))
                        .text_color(gpui_color(palette.accent))
                        .child(format!("{count}")),
                );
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
            let focused = self.focused_key.as_deref() == Some(&format!("tab:{i}"));
            row = row.child(
                div()
                    .id(tab.id())
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&self.tab_focus[i])
                    .aria_label(tab.label())
                    // Активный раздел — aria-selected (см. nav_item).
                    .aria_selected(selected)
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
                    .when(focused, |button| {
                        button.border_1().border_color(gpui_color(palette.accent))
                    })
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
        width: f32,
        cx: &Context<Self>,
        snapshot: &QueueSnapshot,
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
            // aria-pressed (эталон index.html:56) — состояние листа:
            // toggled = лист инспектора открыт (разрыв №3 аудита 15.12).
            let sheet_open = self.overlay_open(&Overlay::InspectorSheet);
            area = area.child(div().flex().w(px(220.)).child(button_with_aria(
                "inspector-open",
                "Что будет использовано",
                palette,
                false,
                false,
                &self.alloc_focus(cx, "inspector-open"),
                cx,
                |this, window, cx| {
                    if this.overlay_open(&Overlay::InspectorSheet) {
                        this.close_inspector_sheet(window, cx);
                    } else {
                        this.push_overlay(Overlay::InspectorSheet);
                        cx.notify();
                    }
                },
                Some(&ButtonAria::Toggled(sheet_open)),
            )));
        }
        // Pending-ask баннер (A2-UI): список guard читается в рендере — тот же
        // ритм, что у снимков фасада (секундный цикл окна), без своего поллинга.
        area = area.child(self.pending_banner(palette, cx));
        area.child(self.screen(palette, bp, width, cx, snapshot))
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
        width: f32,
        cx: &Context<Self>,
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        match self.tab {
            Tab::Create => self
                .create_screen(palette, bp, width, cx, snapshot)
                .into_any_element(),
            Tab::Queue => self
                .queue_screen(palette, bp, width, cx, snapshot)
                .into_any_element(),
            Tab::Results => self
                .results_screen(palette, bp, cx, snapshot)
                .into_any_element(),
            Tab::Compare => self.compare_screen(palette, bp, cx).into_any_element(),
            Tab::Wishlist => self.wish_screen(palette, cx).into_any_element(),
            Tab::Health => self.health_screen(palette).into_any_element(),
            Tab::Spend => self.spend_screen(palette).into_any_element(),
            Tab::Settings => self.settings_screen(palette, bp, cx).into_any_element(),
            Tab::Docs => self.docs_screen(palette, bp, cx).into_any_element(),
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

    // ── Экран выбора хранилища (ROOT R2.3) ──

    /// Экран выбора хранилища нужен (ROOT R2.3): хранилище не привязано или
    /// недоступно, либо показывается предложение раскладки после привязки
    /// чистого старта. Иначе — основной каркас окна.
    fn storage_gate_visible(&self) -> bool {
        self.storage_step == storage_gate::Step::Layout
            || storage_gate::choose_view(&self.facade.storage_status()).is_some()
    }

    /// Экран выбора/переподключения хранилища (ROOT R2.3): «что случилось» +
    /// «что сделать» + ввод пути; после привязки чистого старта — предложение
    /// раскладки (создание подпапок — только по явному подтверждению). `None` —
    /// хранилище доступно и раскладка не предлагается: основной каркас.
    #[allow(clippy::too_many_lines)] // экран целиком: два шага (выбор/раскладка) + статус + подсказка.
    fn storage_gate_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let status = self.facade.storage_status();
        let layout = self.storage_step == storage_gate::Step::Layout;
        let choose = storage_gate::choose_view(&status);
        if choose.is_none() && !layout {
            return None;
        }
        let mut col = div()
            .id("storage-gate")
            .test_support()
            .aria_label("Выбор хранилища")
            .flex()
            .flex_col()
            .gap(step(4))
            .p(px(bp.pad()))
            .overflow_y_scroll();
        if let Some(warning) = self.facade.settings().load_warning() {
            col = col.child(
                div()
                    .id("storage-profile-warning")
                    .test_support()
                    .aria_label(warning.to_owned())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.text))
                    .child(warning.to_owned()),
            );
        }
        if layout {
            // Шаг предложения раскладки: относительные пути — дословно из ядра
            // (suggest_layout), UI их не выдумывает.
            let (heading, paths) = storage_gate::layout_view(&self.facade.settings().ai_root);
            let mut items = div().flex().flex_col().gap(step(1));
            for (index, relative) in paths.iter().enumerate() {
                items = items.child(
                    div()
                        .id(format!("storage-layout-item-{index}"))
                        .test_support()
                        .aria_label(format!("Папка раскладки: {relative}"))
                        .text_size(font(1))
                        .child(relative.to_string()),
                );
            }
            col = col
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(palette.muted))
                                .child("ais / NO. 04"),
                        )
                        .child(
                            div()
                                .id("storage-gate-title")
                                .test_support()
                                .aria_label("предложение раскладки")
                                .text_size(font(5))
                                .child("предложение раскладки"),
                        )
                        .child(
                            div()
                                .id("storage-gate-happened")
                                .test_support()
                                .aria_label(heading.clone())
                                .text_size(font(2))
                                .text_color(gpui_color(palette.muted))
                                .child(heading),
                        ),
                )
                .child(
                    div()
                        .id("storage-layout")
                        .test_support()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .child(items),
                )
                .child(
                    div()
                        .flex()
                        .gap(step(2))
                        .child(button(
                            "storage-create-dirs",
                            "Создать папки",
                            palette,
                            true,
                            false,
                            &self.alloc_focus(cx, "storage-create-dirs"),
                            cx,
                            Self::storage_create_dirs,
                        ))
                        .child(button(
                            "storage-skip",
                            "Пропустить",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "storage-skip"),
                            cx,
                            Self::storage_skip,
                        )),
                );
        } else if let Some(view) = choose {
            // Шаг выбора/переподключения: состояние хранилища + ввод пути.
            col = col
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(palette.muted))
                                .child("ais / NO. 04"),
                        )
                        .child(
                            div()
                                .id("storage-gate-title")
                                .test_support()
                                .aria_label(view.title)
                                .text_size(font(5))
                                .child(view.title),
                        )
                        .child(
                            div()
                                .id("storage-gate-happened")
                                .test_support()
                                .aria_label(view.happened.clone())
                                .text_size(font(2))
                                .text_color(gpui_color(palette.muted))
                                .child(view.happened.clone()),
                        ),
                )
                .child(
                    div()
                        .id("storage-gate-action")
                        .test_support()
                        .aria_label(view.action.clone())
                        .text_size(font(1))
                        .child(view.action.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .child(div().text_size(font(1)).child("Путь к папке хранилища"))
                        .child(field(
                            &self.storage_path_input,
                            "storage-path-input",
                            "путь к папке хранилища",
                            palette,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .gap(step(2))
                        .child(button(
                            "storage-bind",
                            view.bind_label,
                            palette,
                            true,
                            false,
                            &self.alloc_focus(cx, "storage-bind"),
                            cx,
                            Self::storage_bind,
                        ))
                        .child(button(
                            "storage-cancel",
                            "Отмена",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "storage-cancel"),
                            cx,
                            Self::storage_cancel,
                        )),
                );
        }
        // Отказ привязки/создания — дословно из ядра (UI не переписывает
        // причину); успех не показывает лишнего: результат виден на экране.
        if !self.storage_message.is_empty() {
            col = col.child(
                div()
                    .id("storage-status")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .aria_label(self.storage_message.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.text))
                    .child(self.storage_message.clone()),
            );
        }
        col = col.child(
            div()
                .id("storage-hint")
                .test_support()
                .text_size(font(0))
                .text_color(gpui_color(palette.muted))
                .child(storage_gate::hotkey_hint(self.storage_step)),
        );
        Some(col.into_any_element())
    }

    /// Фокус текущего раздела после закрытия экрана выбора хранилища
    /// (ROOT R2.4, остаток ревью R2.3).
    ///
    /// Тот же приём, что Ctrl+цифра (`on_key`) и закрытие палитры
    /// (`close_palette`): иначе фокус висит на удалённой кнопке гейта
    /// (её нет в `tab_stops`), `focus_next` не двигается и Tab-цепочка
    /// основного каркаса ломается.
    fn focus_section_after_gate(&self, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.tab_index();
        self.tab_focus[index].focus(window, cx);
    }

    /// Привязка/переподключение (ROOT R2.3): ввод пути → фасад
    /// (`bind_storage_root`). Успех чистого старта — шаг предложения раскладки;
    /// успех переподключения — основной Shell (раскладка у восстановленного
    /// хранилища своя). Отказ — дословно в статус-строку, состояние не
    /// меняется, повтор возможен; введённый путь сохраняется (гайд: «keep the
    /// user's input»).
    fn storage_bind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.storage_path_input.read(cx).value().trim().to_owned();
        let was_unbound = matches!(
            self.facade.storage_status(),
            studio_core::settings::StorageStatus::Unbound
        );
        match app::connect(&self.facade, std::path::Path::new(&text), self.desktop_api) {
            Ok(active) => {
                self.facade = active;
                self.worker_start = storage_gate::WorkerStart::Deferred;
                let (project, recipe) = initial_selections(&self.facade);
                self.selected_project = project.into();
                self.selected_recipe = recipe.into();
                self.load_storage_views(window, cx);
                self.storage_message = SharedString::new("");
                self.storage_step = if was_unbound {
                    self.create_section = CreateSection::Models;
                    storage_gate::Step::Layout
                } else {
                    storage_gate::Step::Choose
                };
                // Переход на шаг раскладки: фокус — на первую кнопку нового
                // шага. Иначе фокус остаётся «висячим» на удалённом поле/кнопке
                // (его нет в tab_stops) и focus_next не двигается — Tab-цепочка
                // шага ломается. Фокус ≠ создание: папки создаёт Enter/клик.
                if self.storage_step == storage_gate::Step::Layout {
                    let stop = self.alloc_focus(cx, "storage-create-dirs");
                    stop.handle.focus(window, cx);
                } else if !self.storage_gate_visible() {
                    // Переподключение успешно: гейт закрылся → основной Shell.
                    // Фокус — на вкладку текущего раздела (R2.4): иначе он
                    // висит на удалённой кнопке «привязка/переподключение».
                    self.focus_section_after_gate(window, cx);
                }
                cx.notify();
            }
            Err(err) => {
                self.storage_message = SharedString::from(err);
                cx.notify();
            }
        }
    }

    /// Отмена (ROOT R2.3): шаг выбора — экран остаётся, ввод и ошибка
    /// очищены, записей нет (Esc и кнопка «Отмена»); шаг раскладки — отказ от
    /// создания папок без записей → основной Shell.
    fn storage_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.storage_step == storage_gate::Step::Layout {
            self.storage_skip(window, cx);
            return;
        }
        self.storage_message = SharedString::new("");
        self.storage_path_input
            .update(cx, |input, cx| input.set_value(String::new(), window, cx));
        cx.notify();
    }

    /// «Создать папки» (ROOT R2.3): явное подтверждение раскладки → фасад
    /// (`create_layout_dirs`: четыре папки AIS\*, чужие файлы целы); затем
    /// основной Shell. Отказ — дословно в статус-строку, повтор возможен.
    fn storage_create_dirs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.facade.create_layout_dirs() {
            Ok(()) => {
                self.storage_message = SharedString::new("");
                self.storage_step = storage_gate::Step::Choose;
                // Гейт закрылся → основной Shell: фокус — на вкладку текущего
                // раздела (R2.4), иначе он висит на удалённой кнопке гейта.
                if !self.storage_gate_visible() {
                    self.focus_section_after_gate(window, cx);
                }
                cx.notify();
            }
            Err(err) => {
                self.storage_message = SharedString::from(err.to_string());
                cx.notify();
            }
        }
    }

    /// «Пропустить» (ROOT R2.3): папки раскладки не создаются (отмена создания
    /// — без записей) → основной Shell.
    fn storage_skip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.storage_message = SharedString::new("");
        self.storage_step = storage_gate::Step::Choose;
        // Гейт закрылся → основной Shell: фокус — на вкладку текущего раздела
        // (R2.4), иначе он висит на удалённой кнопке «Пропустить».
        if !self.storage_gate_visible() {
            self.focus_section_after_gate(window, cx);
        }
        cx.notify();
    }

    // ── Панель установки фото-комплекта (PHOTO.2) ──

    /// Выбор комплекта: состав соответствует комплекту — прежний план и
    /// статус сбрасываются (честно: план относится к другому комплекту).
    fn photo_select_kit(&mut self, kit_id: &str, cx: &mut Context<Self>) {
        if self.photo_kit.as_deref() == Some(kit_id) {
            return;
        }
        self.photo_kit = Some(kit_id.to_owned());
        self.photo_plan = None;
        self.photo_phase = photo_install::Phase::Idle;
        self.photo_status = SharedString::new("");
        cx.notify();
    }

    /// «Показать состав» (PHOTO.2): состав и объём из проекции каталога
    /// ([`studio_installer::plan::plan_for_kit`] — «только зависимости фото»:
    /// замыкание `requires`/`depends_on`). Ошибки — дословно (каталог/план),
    /// молчаливой подмены состава нет.
    fn refresh_photo_catalog(&mut self) {
        (self.photo_catalog, self.photo_catalog_error) = photo_init(&self.facade);
        let options = self
            .photo_catalog
            .as_ref()
            .map(photo_install::photo_kits)
            .unwrap_or_default();
        if !options
            .iter()
            .any(|kit| Some(&kit.id) == self.photo_kit.as_ref())
        {
            self.photo_kit = options.first().map(|kit| kit.id.clone());
        }
    }

    fn photo_show_plan(&mut self, cx: &mut Context<Self>) {
        self.refresh_photo_catalog();
        self.photo_plan = None;
        let Some(catalog) = self.photo_catalog.clone() else {
            self.photo_phase = photo_install::Phase::Error;
            self.photo_status = self.photo_catalog_error.clone();
            cx.notify();
            return;
        };
        let Some(kit_id) = self.photo_kit.clone() else {
            self.photo_phase = photo_install::Phase::Error;
            self.photo_status =
                SharedString::from("В каталоге нет фото-комплекта (функция «Images»)");
            cx.notify();
            return;
        };
        match studio_installer::plan::plan_for_kit(&catalog, &kit_id) {
            Ok(plan) => {
                self.photo_plan = Some(plan);
                self.photo_phase = photo_install::Phase::Idle;
                self.photo_status = SharedString::new("");
            }
            Err(err) => {
                self.photo_plan = None;
                self.photo_phase = photo_install::Phase::Error;
                self.photo_status = SharedString::from(err.to_string());
            }
        }
        cx.notify();
    }

    /// «Установить» (явное подтверждение — без случайного запуска): пайплайн
    /// [`studio_installer::install::install_kit`] с хуком прогресса `on_chunk`
    /// (additive PHOTO.2 — решение conductora'а: хук принят именно под UI-прогресс).
    ///
    /// Куда: раскладка `AiRoot` (`AIS\models` / `AIS\plugins`) — корни выдаёт
    /// вызывающая сторона (решение PHOTO.1 (8) в decisions); папка установки
    /// выбрана на экране хранилища (ROOT R2.3 — до выбора папки записей нет,
    /// повторный выбор в панели дал бы второй источник истины; панель показывает
    /// разрешённые пути — решение PHOTO.2). Откуда: папка источника из ввода
    /// (PHOTO.1: только локальный источник; сеть — куратор 7.x). Результат
    /// честен: успех / Failed с причиной / «хеш не проверен» / ошибка
    /// размещения дословно (`PlaceError` в [`studio_installer::InstallError`]) /
    /// «уже установлен» (повтор без дублей).
    fn photo_confirm_install(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.photo_plan.clone() else {
            self.photo_phase = photo_install::Phase::Error;
            self.photo_status = SharedString::from(
                "Сначала «Показать состав»: «Установить» ставит показанный состав",
            );
            cx.notify();
            return;
        };
        self.refresh_photo_catalog();
        let current = self
            .photo_catalog
            .as_ref()
            .and_then(|catalog| studio_installer::plan::plan_for_kit(catalog, &plan.kit_id).ok());
        if current.as_ref() != Some(&plan) {
            self.photo_phase = photo_install::Phase::Error;
            self.photo_plan = None;
            self.photo_status =
                SharedString::from("Каталог изменился или недоступен. Проверьте состав ещё раз.");
            cx.notify();
            return;
        }
        let source_dir = self.photo_source_input.read(cx).value().trim().to_owned();
        if source_dir.is_empty() {
            self.photo_phase = photo_install::Phase::Error;
            self.photo_status = SharedString::from("Укажи папку источника (локальный источник)");
            cx.notify();
            return;
        }
        let settings = self.facade.settings();
        let ai_root = std::path::Path::new(&settings.ai_root);
        let dirs = InstallDirs {
            models: ai_root.join("AIS").join("models"),
            plugins: ai_root.join("AIS").join("plugins"),
        };
        let data_dir = settings.data_dir();
        let partial_dir = data_dir.join("partial");
        let source = LocalSource::new(source_dir);
        let cancel = CancelFlag::new();
        // Прогресс хука `on_chunk`: смещение текущей выборки (хук вызывается
        // после записи каждого блока); значение — в состояние панели после
        // завершения пайплайна (кадр синхронен — live-перерисовка внутри
        // выборки невозможна; асинхронная очередь — тикет 4.5, решение PHOTO.2).
        let bytes = std::cell::Cell::new(0_u64);
        let hook = |offset: u64| bytes.set(offset);
        let request = InstallRequest {
            plan: &plan,
            source: &source,
            partial_dir: &partial_dir,
            dirs: &dirs,
            log_dir: Some(&data_dir),
            cancel: &cancel,
            on_chunk: Some(&hook),
        };
        self.photo_phase = photo_install::Phase::Downloading;
        self.photo_bytes = 0;
        match install_kit(&request) {
            Ok(outcome) => {
                self.photo_bytes = bytes.get();
                self.photo_phase = photo_install::Phase::Done;
                self.photo_status =
                    SharedString::from(photo_install::outcome_lines(&outcome).join("\n"));
            }
            Err(err) => {
                // Инфраструктурная ошибка (размещение/каталог/журнал) —
                // дословно «что случилось + что сделать» из ядра; падение нет
                // (решение conductora'а: PlaceError UI обрабатывает честно).
                self.photo_bytes = bytes.get();
                self.photo_phase = photo_install::Phase::Error;
                self.photo_status = SharedString::from(err.to_string());
            }
        }
        cx.notify();
    }

    /// Панель установки фото-комплекта (PHOTO.2): выбор комплекта, папка
    /// источника, «Показать состав» (состав + объём), «Установить» (явное
    /// подтверждение), прогресс хука `on_chunk` и результат. Состояния — план
    /// :837 (доступно / загрузка / ошибка); текст — [`photo_install`].
    #[allow(clippy::too_many_lines)] // панель целиком: комплект + ввод + состав + прогресс + результат.
    fn photo_install_block(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let mut col = div()
            .id("photo-install-panel")
            .test_support()
            .aria_label("Установка фото-комплекта")
            .flex()
            .flex_col()
            .gap(step(2));
        col = col.child(
            div()
                .text_size(font(0))
                .text_color(gpui_color(palette.muted))
                .child("PHOTO · установка фото-комплекта"),
        );
        if let Some(catalog) = self.photo_catalog.as_ref() {
            let kits = photo_install::photo_kits(catalog);
            if kits.is_empty() {
                col = col.child(
                    div()
                        .id("photo-no-kits")
                        .test_support()
                        .text_size(font(1))
                        .child("В каталоге нет фото-комплекта (функция «Images»)"),
                );
            } else {
                let mut chips = div().flex().flex_row().flex_wrap().gap(step(1));
                for (index, kit) in kits.iter().enumerate() {
                    let active = self.photo_kit.as_deref() == Some(kit.id.as_str());
                    let kit_id = kit.id.clone();
                    chips = chips.child(group_chip(
                        format!("photo-kit-{index}"),
                        (
                            format!("{} · {}", kit.id, kit.version).into(),
                            format!("Комплект: {} · {}", kit.id, kit.version).into(),
                        ),
                        active,
                        palette,
                        &self.alloc_focus(cx, &format!("photo-kit-{index}")),
                        cx,
                        move |this, _, cx| this.photo_select_kit(&kit_id, cx),
                    ));
                }
                col = col.child(chips);
            }
            col = col
                .child(Self::text_field(
                    "Папка источника (локальный источник теста)",
                    "photo-source-input",
                    &self.photo_source_input,
                    palette,
                ))
                .child(
                    div()
                        .flex()
                        .gap(step(2))
                        .child(button(
                            "photo-show-plan",
                            "Показать состав",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "photo-show-plan"),
                            cx,
                            |this, _, cx| this.photo_show_plan(cx),
                        ))
                        .child(button(
                            "photo-install",
                            "Установить",
                            palette,
                            true,
                            false,
                            &self.alloc_focus(cx, "photo-install"),
                            cx,
                            |this, _, cx| this.photo_confirm_install(cx),
                        )),
                );
        } else {
            // Каталог не найден / не проецируется — ошибка дословно (честное
            // состояние: состав не показывается, молчаливой подмены нет).
            col = col.child(
                div()
                    .id("photo-catalog-error")
                    .test_support()
                    .role(gpui_kit::Role::Status)
                    .text_size(font(1))
                    .child(self.photo_catalog_error.clone()),
            );
        }
        if let Some(plan) = self.photo_plan.as_ref() {
            let rows = photo_install::plan_rows(plan);
            let mut list = div().flex().flex_col().gap(step(1));
            for (index, row) in rows.iter().enumerate() {
                let text = format!(
                    "{} · {} · {} · {} · {}",
                    row.name, row.kind, row.version, row.size, row.hash
                );
                list = list.child(
                    div()
                        .id(format!("photo-plan-row-{index}"))
                        .test_support()
                        .aria_label(text.clone())
                        .text_size(font(1))
                        .child(text),
                );
            }
            if let Some(component) = plan.requires_unpack() {
                let message = format!(
                    "Только просмотр. Для «{}» нужна распаковка, которая пока недоступна. Файлы не будут скопированы.",
                    component.name
                );
                list = list.child(
                    div()
                        .id("photo-unpack-required")
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .aria_label(message.clone())
                        .text_size(font(1))
                        .child(message),
                );
            }
            let total = photo_install::total_text(plan);
            let settings = self.facade.settings();
            let ai_root = std::path::Path::new(&settings.ai_root);
            let targets = format!(
                "Куда: {} и {} (раскладка AiRoot)",
                ai_root.join("AIS").join("models").display(),
                ai_root.join("AIS").join("plugins").display()
            );
            col = col
                .child(
                    div()
                        .id("photo-plan")
                        .test_support()
                        .aria_label(format!("Состав комплекта «{}»", plan.kit_id))
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .child(list)
                        .child(
                            div()
                                .id("photo-plan-total")
                                .test_support()
                                .aria_label(total.clone())
                                .text_size(font(1))
                                .child(total),
                        ),
                )
                .child(
                    div()
                        .id("photo-targets")
                        .test_support()
                        .aria_label(targets.clone())
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child(targets),
                );
        }
        if self.photo_phase == photo_install::Phase::Downloading || self.photo_bytes > 0 {
            let downloading = self.photo_phase == photo_install::Phase::Downloading;
            let text = photo_install::progress_text(self.photo_bytes, downloading);
            col = col.child(
                div()
                    .id("photo-progress")
                    .test_support()
                    .role(gpui_kit::Role::Status)
                    .aria_label(text.clone())
                    .text_size(font(1))
                    .child(text),
            );
        }
        if !self.photo_status.is_empty() {
            let mut status = div()
                .id("photo-status")
                .test_support()
                .role(gpui_kit::Role::Status)
                .aria_label(self.photo_status.clone())
                .flex()
                .flex_col()
                .gap(step(1));
            for (index, line) in self.photo_status.split('\n').enumerate() {
                status = status.child(
                    div()
                        .id(format!("photo-status-line-{index}"))
                        .test_support()
                        .text_size(font(1))
                        .child(line.to_string()),
                );
            }
            col = col.child(status);
        }
        col.into_any_element()
    }

    // ── «Создать» ──

    fn running_progress(
        &self,
        row: &QueueRow,
        palette: Palette,
        id: &'static str,
        show_stage_percent: bool,
    ) -> impl IntoElement + use<> {
        let stage = row
            .stage
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Выполняется");
        let progress = loader::Progress::from_snapshot(row.total, row.expected_sec, row.left_sec);
        let title = format!("#{} · {}", row.position, row.topic);
        let stage = match row
            .percent
            .filter(|p| show_stage_percent && p.is_finite() && (0.0..=100.0).contains(p))
        {
            Some(value) => format!("{stage} {value:.0}%"),
            None => stage.to_owned(),
        };
        div()
            .id(id)
            .test_support()
            .role(gpui_kit::Role::Status)
            .aria_label(if show_stage_percent {
                format!("{title} · {stage} · всего {}", progress.readout().1)
            } else {
                format!("{title} · {stage} · {}", progress.readout().1)
            })
            .child(loader::conveyor(
                palette,
                &title,
                &stage,
                progress,
                !self.facade.animations_enabled(),
            ))
    }

    /// Экран «Создать» (v6 `.cr-grid`): слева панель рецептов карточками,
    /// справа — тема, текст задачи, параметры рецепта и большая кнопка.
    /// На узком окне сетка складывается в одну колонку (как прежняя вёрстка).
    #[allow(clippy::too_many_lines)] // экран целиком: сетка, форма, постановка
    fn create_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        width: f32,
        cx: &Context<Self>,
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        let recipe = self.selected_recipe_info();
        let sub = match &recipe {
            Some(recipe) if recipe.key == "ad" => "Remotion · 16:9 · 32,27 с · 30 к/с".to_string(),
            Some(recipe) if recipe.eta.trim().is_empty() => clean_title(&recipe.title),
            Some(recipe) => format!("{} · {}", clean_title(&recipe.title), recipe.eta),
            None => "Выбери рецепт — он определит модель и время".to_string(),
        };
        let title = Self::screen_title(palette, "ais / NO. 04 · RUST GPUI", "Новая задача", sub);
        let mut tabs = div().flex().flex_wrap().gap(step(1));
        for (section, id, label) in [
            (CreateSection::Editor, "create-editor", "Задача"),
            (CreateSection::Models, "create-models", "Модели"),
            (CreateSection::Tools, "create-tools", "Навыки"),
        ] {
            tabs = tabs.child(group_chip(
                id,
                (label.into(), label.into()),
                self.create_section == section,
                palette,
                &self.alloc_focus(cx, id),
                cx,
                move |s, _, cx| {
                    s.create_section = section;
                    cx.notify();
                },
            ));
        }
        let mut header = div()
            .flex()
            .flex_col()
            .gap(step(2))
            .child(title)
            .child(tabs);
        if let Some(row) = snapshot
            .rows
            .iter()
            .find(|r| r.status == QueueStatus::Known(KnownQueueStatus::Running))
        {
            header = header.child(self.running_progress(row, palette, "workspace-progress", true));
        }
        match self.create_section {
            CreateSection::Models => {
                return header
                    .child(self.custom_panel(palette, cx))
                    .child(self.photo_install_block(palette, cx))
                    .into_any_element();
            }
            CreateSection::Tools => {
                return header
                    .child(self.harness_block(palette, cx))
                    .into_any_element();
            }
            CreateSection::Editor => {}
        }
        let title = header;
        let ad = *self.selected_recipe == *"ad";
        let topic = Self::text_field(
            if ad {
                "Бренд и папка ролика"
            } else {
                "Тема"
            },
            "create-topic",
            &self.topic_input,
            palette,
        );
        // Бриф + генератор (A1-UI): кнопка рядом с подписью поля; результат
        // подставляется в бриф (поле остаётся редактируемым); ошибка —
        // дословно в create-status ниже.
        let brief_block = div()
            .flex()
            .flex_col()
            .gap(step(1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(div().text_size(font(1)).child(if ad {"Сайт или бриф"} else {"Текст задачи"}))
                    .child(div().flex_1())
                    .child(button(
                        "create-generate",
                        if ad {"Пример"} else {"Сгенерировать промпт"},
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "create-generate"),
                        cx,
                        |this, window, cx| {
                            if *this.selected_recipe == *"ad" {
                                if this.brief_input.read(cx).value().trim().is_empty(){
                                    this.brief_input.update(cx,|field,cx| field.set_value("Кофе с доставкой\nОбжарка | Сорта | Доставка\nВыбрать кофе",window,cx));
                                } else {
                                    this.create_status="Сохранён ваш текст. Для примера очистите бриф.".into();
                                }
                                cx.notify();
                            }else{
                                this.generate_prompt(window, cx);
                            }
                        },
                    )),
            )
            .child(textarea_field(
                &self.brief_input,
                "create-brief",
                "Текст задачи",
                palette,
                cx,
            ));
        let recipes = self.recipe_list(palette, cx);
        let params = if ad {
            self.film_options(palette, cx).into_any_element()
        } else {
            self.params_block(palette, cx).into_any_element()
        };
        // Постановка: большая кнопка по центру колонки (v6 `.enqueue-sec`),
        // подсказка клавиш под ней.
        let submit = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(step(2))
            .child(button(
                "create-submit",
                if ad {
                    "В очередь · MP4"
                } else {
                    "Поставить в очередь"
                },
                palette,
                true,
                true,
                &self.alloc_focus(cx, "create-submit"),
                cx,
                |this, _, cx| {
                    this.submit(cx);
                },
            ))
            .when(bp != layout::Breakpoint::Narrow, |col| {
                col.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(step(1))
                        .child(chrome::kbd("Ctrl Enter", palette))
                        .child(
                            div()
                                .text_size(font(1))
                                .text_color(gpui_color(palette.muted))
                                .child("— поставить ·"),
                        )
                        .child(chrome::kbd("Ctrl K", palette))
                        .child(
                            div()
                                .text_size(font(1))
                                .text_color(gpui_color(palette.muted))
                                .child("— команды"),
                        ),
                )
            });
        let status = div()
            .id("create-status")
            .role(gpui_kit::Role::Status)
            .test_support()
            .aria_label(self.create_status.clone())
            .text_size(font(1))
            .text_color(gpui_color(palette.muted))
            .child(self.create_status.clone());
        if bp == layout::Breakpoint::Narrow {
            return div()
                .flex()
                .flex_col()
                .gap(step(4))
                .child(title)
                .child(topic)
                .child(brief_block)
                .child(recipes)
                .child(params)
                .child(submit)
                .child(status)
                .into_any_element();
        }
        // Две колонки `.cr-grid`: minmax(15rem,.9fr) / minmax(20rem,1.6fr) —
        // доля левой ~36% доступной ширины, кламп в сетку 2px.
        let insp_w = if bp == layout::Breakpoint::Wide {
            layout::INSPECTOR_PX
        } else {
            0.0
        };
        let avail = (width - bp.nav_width() - insp_w - bp.pad() * 2.0 - 16.0).max(480.0);
        let left_w = (avail * 0.36).clamp(240.0, 520.0);
        let grid = div()
            .flex()
            .items_start()
            .gap(step(4))
            .child(
                div()
                    .w(px(left_w))
                    .flex_shrink_0()
                    .flex_col()
                    .child(recipes),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(step(4))
                    .child(topic)
                    .child(brief_block)
                    .child(params)
                    .child(submit)
                    .child(status),
            );
        div()
            .flex()
            .flex_col()
            .gap(step(4))
            .child(title)
            .child(grid)
            .into_any_element()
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
    #[allow(clippy::too_many_lines)] // панель: список скиллов + режимы + запись одной функцией.
    fn harness_block(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        // Цена модели переписчика (BACKLOG «Цена модели + учёт денег в UI»):
        // модель — по роли `rewrite` из реестра `Models` настроек (тот же
        // выбор, что у генератора промптов фасада), иначе прежний `LlmModel`;
        // цены в реестре нет — «цена неизвестна», не выдумка.
        let settings = self.facade.settings();
        let rewrite_entry = settings.model_for_role("rewrite");
        let model_name =
            rewrite_entry.map_or_else(|| settings.llm_model.clone(), |entry| entry.id.clone());
        let price = studio_core::spend::price_text(rewrite_entry);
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
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(button(
                        "harness-mode",
                        format!("Режим: {}", HARNESS_MODES[self.harness_mode].0),
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "harness-mode"),
                        cx,
                        |this, _, cx| this.cycle_harness_mode(cx),
                    ))
                    .child(button(
                        "harness-rewrite",
                        "Переписать бриф",
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "harness-rewrite"),
                        cx,
                        |this, _, cx| this.rewrite_brief(cx),
                    ))
                    // Пошаговый диалог-интервью (BACKLOG §2): вопросы скилла
                    // harness-interview, финальный шаг — существующее переписывание.
                    .child(button(
                        "harness-interview",
                        "Интервью",
                        palette,
                        false,
                        false,
                        &self.alloc_focus(cx, "harness-interview"),
                        cx,
                        Self::open_interview,
                    )),
            )
            .child(
                div()
                    .id("harness-model-price")
                    .test_support()
                    .aria_label(format!("модель переписчика: {model_name} · {price}"))
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(format!("модель переписчика: {model_name} · {price}")),
            )
            .child(
                div()
                    .id("harness-rewritten")
                    .test_support()
                    .aria_label(self.harness_rewritten.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.text))
                    .child(self.harness_rewritten.clone()),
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

    /// Следующий режим «Подробно»: план → задача → фича → очистка. Смена
    /// режима меняет набор вопросов диалога — индекс сбрасывается на первый.
    fn cycle_harness_mode(&mut self, cx: &mut Context<Self>) {
        self.harness_mode = next_mode(self.harness_mode);
        self.interview_index = 0;
        cx.notify();
    }

    /// «Переписать бриф»: текст брифа → генератор промптов выбранного режима →
    /// блок результата (модель переписчика - по роли `rewrite` из реестра).
    fn rewrite_brief(&mut self, cx: &mut Context<Self>) {
        let idea = self.brief_input.read(cx).value().to_string();
        if idea.trim().is_empty() {
            self.harness_status = SharedString::from("Сначала напиши текст задачи в поле «Бриф»");
            cx.notify();
            return;
        }
        let kind = HARNESS_MODES[self.harness_mode].1;
        self.rewrite_idea(&idea, kind, cx);
    }

    /// Переписывание идеи: генератор промптов режима `kind` → блок результата.
    /// Общий шаг для «Переписать бриф» и финала диалога-интервью (подключаем
    /// существующее переписывание, не дублируем его).
    fn rewrite_idea(&mut self, idea: &str, kind: &str, cx: &mut Context<Self>) {
        match self.facade.generate_prompt(idea, kind) {
            Ok(prompt) => {
                self.harness_rewritten = SharedString::from(prompt);
                self.harness_status = SharedString::from(format!("Переписано: режим {kind}"));
            }
            Err(err) => self.harness_status = SharedString::from(err.to_string()),
        }
        cx.notify();
    }

    /// «Документы»: слева список `docs\*.md`, справа текст выбранного.
    /// v1 - читаемый вид (заголовки, код, списки, таблицы), без интерактива;
    /// документ читается один раз при выборе, а не в кадре.
    fn docs_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let mut list = div().flex().flex_col().gap(step(1));
        for name in &self.docs_list {
            let id = format!("docs-item-{name}");
            let name_click = name.clone();
            let selected = self.docs_selected.as_deref() == Some(name.as_str());
            list = list.child(button(
                id,
                name.clone(),
                palette,
                selected,
                false,
                &self.alloc_focus(cx, &format!("docs-focus-{name}")),
                cx,
                move |this, _, cx| this.select_doc(&name_click, cx),
            ));
        }
        let list = div()
            .id("docs-list")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(1))
            .w(px(300.))
            .flex_shrink_0()
            .child(list);
        let list = if bp == layout::Breakpoint::Narrow {
            list.w_full()
        } else {
            list
        };
        let content = div()
            .id("docs-content")
            .test_support()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(step(2))
            .child(md_blocks(&self.docs_text, palette))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(self.docs_status.clone()),
            );
        let row = div().flex().gap(step(3)).child(list).child(content);
        let row = if bp == layout::Breakpoint::Narrow {
            row.flex_col()
        } else {
            row.flex_row()
        };
        div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(Self::screen_title(
                palette,
                "ais / NO. 09 · DOCS",
                "Документы",
                "База знаний из docs\\: читается, не правится",
            ))
            .child(row)
    }

    /// Выбор документа: прочитать ОДИН раз и запомнить (в кадре I/O нет).
    fn select_doc(&mut self, name: &str, cx: &mut Context<Self>) {
        match self.facade.docs_read(name) {
            Ok(text) => {
                self.docs_selected = Some(name.to_string());
                self.docs_text = SharedString::from(text);
                self.docs_status = SharedString::new("");
            }
            Err(err) => self.docs_status = SharedString::from(err.to_string()),
        }
        cx.notify();
    }

    /// Панель рецептов (v6 `.card` + `.recipe`): карточка — превью пикселем
    /// по kind, имя, модель·ETA muted, бейдж лицензии справа.
    #[allow(clippy::too_many_lines)] // панель рецептов одной функцией
    fn recipe_list(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let mut list = div().flex().flex_col().gap(step(1));
        for (i, recipe) in self.facade.recipes().iter().enumerate() {
            let key = recipe.key.clone();
            let title = if key == "ad" {
                "Ролик · Remotion".to_string()
            } else {
                clean_title(&recipe.title)
            };
            let selected = recipe.key == *self.selected_recipe;
            let (model, license, license_ok) = recipe.uses.first().map_or_else(
                || (String::new(), String::new(), false),
                |use_| (use_.name.clone(), use_.license.clone(), use_.license_ok),
            );
            let eta = if key == "ad" {
                "Сайт или бриф → MP4".to_string()
            } else {
                recipe.eta.clone()
            };
            let bg = if selected {
                palette.bg2
            } else {
                palette.surface
            };
            let fg = if selected {
                palette.text
            } else {
                palette.muted
            };
            let badge_color = if license_ok {
                Status::Ok.color(self.theme)
            } else {
                palette.muted
            };
            let recipe_stop = self.alloc_focus(cx, &format!("recipe-{key}"));
            list = list.child(
                div()
                    .id(format!("recipe-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&recipe_stop.handle)
                    .aria_label(title.clone())
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .min_h(px(60.))
                    .px(step(3))
                    .py(step(2))
                    .bg(gpui_color(bg))
                    .border_1()
                    .border_color(gpui_color(if selected {
                        palette.accent
                    } else {
                        palette.line_strong
                    }))
                    .cursor_pointer()
                    .hover(|style| style.border_color(gpui_color(palette.muted)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_recipe = SharedString::from(key.clone());
                        cx.notify();
                    }))
                    .when(recipe_stop.focused, |card| {
                        card.border_2().border_color(gpui_color(palette.accent))
                    })
                    .child(
                        div()
                            .w(px(44.))
                            .h(px(44.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(gpui_color(palette.bg))
                            .border_1()
                            .border_color(gpui_color(palette.line))
                            .child(chrome::kind_glyph(
                                recipe.kind,
                                if selected {
                                    palette.accent
                                } else {
                                    palette.muted
                                },
                                palette.bg,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(font(2))
                                    .text_color(gpui_color(fg))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(font(0))
                                    .text_color(gpui_color(palette.muted))
                                    .text_ellipsis()
                                    .child(format!("{model} · {eta}")),
                            ),
                    )
                    .when(!license.is_empty(), |row| {
                        row.child(
                            div()
                                .flex_shrink_0()
                                .px(step(1))
                                .py(px(1.))
                                .border_1()
                                .border_color(gpui_color(badge_color))
                                .text_size(font(0))
                                .text_color(gpui_color(badge_color))
                                .child(license_short(&license)),
                        )
                    }),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(step(2))
            .p(step(4))
            .bg(gpui_color(palette.surface))
            .border_1()
            .border_color(gpui_color(palette.line_strong))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("РЕЦЕПТЫ"),
            )
            .child(list)
    }

    /// Параметры рецепта (v6 `.params`): заголовок секции, панель со сводкой
    /// одной строкой и кнопкой «Изменить»; форма — поля на месте.
    fn film_options(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let brief = self.brief_input.read(cx).value().to_string();
        let mode = brief.trim();
        if mode.starts_with("+final") {
            return div()
                .flex()
                .flex_col()
                .gap(step(2))
                .text_size(font(1))
                .child("Выпуск проверенного MP4 · та же тема")
                .child("Нужны решения по брифу, метрики, геометрия, права и независимый просмотр.")
                .child(
                    "Очередь проверит исходную пробу. Без допуска финальный файл не создаётся.",
                );
        }
        if mode == "+ais-local" {
            return div()
                .flex()
                .flex_col()
                .gap(step(2))
                .text_size(font(1))
                .child("AIS · локальная запись · 108 BPM")
                .child("Диктор Qwen VoiceDesign → песня ACE-Step → проверка звука → проба")
                .child("При нехватке памяти или отсутствии весов задача остановится.");
        }
        if mode == "+ais-song" {
            return div()
                .flex()
                .flex_col()
                .gap(step(2))
                .text_size(font(1))
                .child("AIS · проба с вокалом и диктором · 108 BPM")
                .child("В output/Videos/Тема нужны song.wav с вокалом и voice.wav с диктором.")
                .child("Обе дорожки — PCM WAV, 32,27 с. Автоматической замены нет.");
        }
        if mode == "+ais" {
            return div()
                .flex()
                .flex_col()
                .gap(step(2))
                .text_size(font(1))
                .child("AIS · черновик с системной речью и инструменталом")
                .child("Выпуск заблокирован. Для записи с вокалом используйте +ais-song.");
        }
        let mut panel=div().flex().flex_col().gap(step(2)).text_size(font(1))
            .child(div().id("film-guide").test_support().text_color(gpui_color(palette.muted))
                .child("HTTPS первой строкой или текст. Далее заголовок, тезисы через | и призыв. Сайт читается после запуска."))
            .child("Бриф → Сцены → Звук → Превью → Проверка")
            .child("Генерация +ais-local · свои WAV +ais-song · выпуск +final film-<номер>.");
        for (voice, id, enabled, on, off) in [
            (
                true,
                "film-voice",
                self.ad_voice,
                "Диктор · voice.wav",
                "Диктор · без речи",
            ),
            (
                false,
                "film-song",
                self.ad_song,
                "Песня · song.wav",
                "Музыка · синтез",
            ),
        ] {
            panel = panel.child(button_with_aria(
                id,
                if enabled { on } else { off },
                palette,
                enabled,
                false,
                &self.alloc_focus(cx, id),
                cx,
                move |this, _, cx| {
                    if voice {
                        this.ad_voice = !this.ad_voice;
                    } else {
                        this.ad_song = !this.ad_song;
                    }
                    cx.notify();
                },
                Some(&ButtonAria::Toggled(enabled)),
            ));
        }
        panel.child(div().text_color(gpui_color(palette.muted)).child(
            if self.ad_song || self.ad_voice {
                "WAV из output/Videos/Тема. Песня 32,27 с, 120 BPM. Подтвердите права до выпуска."
            } else {
                "Оригинальная инструментальная тема. Запуск вручную в разделе «Очередь»."
            },
        ))
    }

    fn params_block(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let heading = self.selected_recipe_info().map_or_else(
            || "ПАРАМЕТРЫ РЕЦЕПТА".to_string(),
            |recipe| format!("ПАРАМЕТРЫ РЕЦЕПТА «{}»", clean_title(&recipe.title)),
        );
        // aria-expanded (эталон app.js:385 `toggle-params`) — состояние
        // формы параметров (разрыв №3 аудита 15.12). Остановка кадра и
        // aria-состояние — в переменных: элемент с aria живёт до конца
        // функции (Rust 2024: impl Trait захватывает lifetimes аргументов).
        let params_stop = self.alloc_focus(cx, "create-params-toggle");
        let params_aria = ButtonAria::Expanded(self.show_params);
        let params_btn = button_with_aria(
            "create-params-toggle",
            if self.show_params {
                "Свернуть"
            } else {
                "Изменить"
            },
            palette,
            false,
            false,
            &params_stop,
            cx,
            |this, _, cx| {
                this.show_params = !this.show_params;
                cx.notify();
            },
            Some(&params_aria),
        );
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(step(2))
            .p(step(2))
            .bg(gpui_color(palette.surface))
            .border_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(self.params_summary(cx)),
                    )
                    .child(params_btn),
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
            panel = panel.child(fields);
        }
        div()
            .flex()
            .flex_col()
            .gap(step(2))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(heading),
            )
            .child(panel)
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
        if *self.selected_recipe == *"ad" {
            return Vec::new();
        }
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
    /// Защита от дубля (аудит 15.12, разрыв №2): если та же задача уже ждёт в
    /// очереди — явный отказ, дубль не ставится (два быстрых клика / Ctrl+Enter
    /// — одна задача в очереди).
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
        let mut payload = form.to_payload();
        if form.recipe == "ad" {
            let input = form.brief.trim().to_owned();
            if input.is_empty() {
                self.create_status = "Введите ссылку HTTPS или бриф".into();
                cx.notify();
                return;
            }
            let mut tracks = Vec::new();
            if self.ad_voice {
                tracks.push("+voice");
            }
            if self.ad_song {
                tracks.push("+song");
            }
            payload.insert("extra".into(), serde_json::Value::String(tracks.join("\n")));
            payload.insert("text".into(), serde_json::Value::String(input));
            payload.insert("enqueue".into(), serde_json::Value::Bool(true));
        }
        if create::is_duplicate_waiting(&payload, &self.facade.queue_snapshot().rows) {
            self.create_status = SharedString::from("Задача уже в очереди — дубль не поставлен");
            cx.notify();
            return;
        }
        let result = self.facade.enqueue(&payload);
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
        width: f32,
        cx: &Context<Self>,
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        let stacked = bp.queue_stacks(width, self.nav_collapsed, self.inspector_hidden);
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
                        .child("ais / NO. 04"),
                )
                .child(div().text_size(font(5)).child("Очередь"))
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
                        .flex_wrap()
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
                            if self.pending_confirm.as_deref() == Some("clear") {
                                "Точно очистить?"
                            } else {
                                "Очистить завершённые"
                            },
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "queue-clear"),
                            cx,
                            |this, _, cx| {
                                if this.confirm_twice("clear", cx) {
                                    this.clear_finished(cx);
                                }
                            },
                        ))
                        .child(button(
                            "queue-new",
                            "+ Новая задача",
                            palette,
                            false,
                            false,
                            &self.alloc_focus(cx, "queue-new"),
                            cx,
                            |this, _, cx| {
                                this.tab = Tab::Create;
                                this.create_section = CreateSection::Editor;
                                cx.notify();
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
                            this.create_section = CreateSection::Editor;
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
        // Показываем фактическую работающую задачу даже при закрытом инспекторе.
        // Отфильтрованные группы не должны влиять на лоадер текущей группы.
        let mut col = col;
        if let Some(row) = visible
            .iter()
            .find(|row| row.status == QueueStatus::Known(KnownQueueStatus::Running))
        {
            col = col.child(self.running_progress(row, palette, "queue-conveyor", false));
        }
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
            (
                SharedString::from("Все"),
                SharedString::from("Фильтр группы: Все"),
            ),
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
                (label, format!("Фильтр группы: {group_name}").into()),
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
        // Панель задач — listbox для строк (эталон app.js:528:
        // `<div class="qpanel" role="listbox" aria-label="Задачи">`).
        let mut list_inner = div()
            .id("queue-list")
            .test_support()
            .role(gpui_kit::Role::List)
            .aria_label("Задачи очереди")
            .flex()
            .flex_col()
            .gap(step(1));
        if visible.is_empty() {
            list_inner = list_inner.child(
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
            list_inner =
                list_inner.child(self.queue_row(i, row, palette, selected_id.as_deref(), cx));
        }
        // Панель задач (v6): заголовок «ЗАДАЧИ» + подсказка справа; строки —
        // hairline-список внутри рамки, панель и деталь делят ширину main.
        let list = div()
            .id("queue-list-panel")
            .test_support()
            .flex()
            .flex_col()
            .when(stacked, gpui_kit::Styled::w_full)
            .when(!stacked, |panel| {
                panel.flex_1().min_w(px(layout::QUEUE_PANEL_MIN_PX))
            })
            .bg(gpui_color(palette.bg))
            .border_1()
            .border_color(gpui_color(palette.line_strong))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .px(step(3))
                    .py(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.line))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child("ЗАДАЧИ"),
                    )
                    .child(div().flex_1())
                    .when(bp != layout::Breakpoint::Narrow, |head| {
                        head.child(
                            div()
                                .text_size(font(0))
                                .text_color(gpui_color(palette.muted))
                                .child(format!(
                                    "{} {} · клик — выбрать · двойной — открыть файл, если готова",
                                    visible.len(),
                                    plural_ru(visible.len(), "строка", "строки", "строк")
                                )),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .child(list_inner),
            );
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
        let mut detail_panel = div()
            .id("queue-detail")
            .test_support()
            .flex()
            .flex_col()
            .gap(step(2))
            .p(step(4))
            .bg(gpui_color(palette.surface))
            .border_1()
            .border_color(gpui_color(palette.line_strong))
            .child(detail);
        detail_panel = if stacked {
            detail_panel.w_full()
        } else {
            detail_panel.flex_1().min_w(px(layout::QUEUE_PANEL_MIN_PX))
        };
        let body = if stacked {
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

    /// Строка списка очереди (v6 `.trow`): квадрат статуса 12px, тема одной
    /// строкой, справа мета группы/ETA и операции владельца; выбранная —
    /// акцентный левый бар + surface. Ошибка — второй строкой в той же карточке.
    #[allow(clippy::too_many_lines)] // строка очереди: обработчики и мета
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
        let meta = match row_progress_text(row) {
            Some(progress) => format!(
                "{progress} · {}",
                row.eta.clone().unwrap_or_else(|| "≈ —".to_string())
            ),
            None => format!(
                "{} · {}",
                row.group,
                row.eta.clone().unwrap_or_else(|| "≈ —".to_string())
            ),
        };
        let row_stop = self.alloc_focus(cx, &format!("queue-row:{}", row.id));
        // Строка списка — option внутри listbox (разрыв №3 аудита 15.12;
        // эталон app.js:528,536: `role="listbox"` панели + `role="option"`
        // строки с aria-selected). gpui-pre 0.3.14 не даёт aria-current —
        // ближайшее доступное состояние выбора — aria-selected.
        let mut line = div()
            .id(format!("queue-row-{i}"))
            .role(gpui_kit::Role::ListBoxOption)
            .test_support()
            .track_focus(&row_stop.handle)
            .aria_label(label)
            .aria_selected(is_selected)
            .flex()
            .flex_col()
            .bg(gpui_color(if is_selected {
                palette.surface
            } else {
                palette.bg
            }))
            .border_l_2()
            .border_color(gpui_color(if is_selected {
                palette.accent
            } else {
                palette.bg
            }))
            .cursor_pointer()
            .hover(|style| style.bg(gpui_color(palette.surface)))
            .when(row_stop.focused, |line| {
                line.border_1()
                    .border_color(gpui_color(palette.accent))
                    .border_l_2()
            })
            .on_click(cx.listener({
                let id = row.id.clone();
                move |this, _, _, cx| {
                    this.selected_row = Some(id.clone());
                    cx.notify();
                }
            }))
            // Двойной клик (gpui-pre не даёт on_double_click; click_count ставит
            // Windows-платформа) — UIX §4.2 (разрыв №1 аудита 15.12): готовая
            // задача открывает просмотрщик результата (существующий
            // `Overlay::Viewer`, коммит b90b6fd), а не лист инспектора;
            // не готовая — явный отказ в статусе очереди (эталон
            // app.js:1280–1289: «Задача … ещё не готова — файла нет»).
            .on_mouse_down(gpui_kit::MouseButton::Left, {
                let id = row.id.clone();
                let topic = row.topic.clone();
                let done_file = match &row.status {
                    QueueStatus::Known(KnownQueueStatus::Done) => row.files.first().cloned(),
                    _ => None,
                };
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    if event.click_count >= 2 {
                        this.selected_row = Some(id.clone());
                        if let Some(file) = done_file.as_deref() {
                            this.open_viewer(file, window, cx);
                        } else {
                            this.queue_status = SharedString::from(format!(
                                "Задача «{topic}» ещё не готова — файла нет"
                            ));
                            cx.notify();
                        }
                    }
                })
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .px(step(2))
                    .py(step(2))
                    .child(
                        div()
                            .w(px(12.))
                            .h(px(12.))
                            .flex_shrink_0()
                            .bg(gpui_color(row_status(&row.status).color(self.theme)))
                            .border_1()
                            .border_color(gpui_color(palette.line)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(font(2))
                            .text_color(gpui_color(if is_selected {
                                palette.text
                            } else {
                                palette.muted
                            }))
                            .text_ellipsis()
                            .child(row.topic.clone()),
                    )
                    .child(
                        div()
                            .min_w(px(0.))
                            .max_w(px(112.))
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(meta),
                    )
                    .child(self.queue_op_buttons(i, row, palette, cx)),
            );
        // Ошибка — второй строкой той же карточки (не ломает однострочный ритм).
        if let Some(error) = &row.error {
            line = line.child(
                div()
                    .px(step(2))
                    .pb(step(2))
                    .text_size(font(0))
                    .text_color(gpui_color(Status::Err.color(self.theme)))
                    .text_ellipsis()
                    .child(error.clone()),
            );
        }
        line
    }

    /// Детали выбранной задачи: группа, шаги, прогресс, ошибка, операции.
    #[allow(clippy::too_many_lines)]
    fn queue_detail(
        &self,
        row: &QueueRow,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let kind_label = self
            .facade
            .recipes()
            .iter()
            .find(|recipe| recipe.key == row.recipe_key)
            .map_or("", |recipe| match recipe.kind {
                studio_core::Kind::Images => "Фото",
                studio_core::Kind::Videos => "Видео",
                studio_core::Kind::ThreeD => "3D",
                studio_core::Kind::Audio => "Аудио",
                studio_core::Kind::Text => "Текст",
            });
        let title_text = if kind_label.is_empty() {
            row.topic.clone()
        } else {
            format!("{kind_label} · {}", row.topic)
        };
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
                    .child(title_text),
            )
            .child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(format!(
                        "группа «{}» · {}",
                        row.group,
                        queue::status_label(&row.status)
                    )),
            );
        // Бюджет задачи (F9), если задан: токены · секунды · деньги в микроединицах.
        if let Some(budget) = row
            .payload
            .as_object()
            .and_then(|body| studio_core::budget::from_payload(body).ok().flatten())
        {
            col = col.child(
                div()
                    .id("queue-detail-budget")
                    .test_support()
                    .aria_label(format!(
                        "бюджет: {} токенов · {} секунд · {} микроединиц",
                        budget.max_tokens, budget.max_seconds, budget.max_micro_usd
                    ))
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(format!(
                        "бюджет: {} ток · {} с · {} ₽",
                        budget.max_tokens, budget.max_seconds, budget.max_micro_usd
                    )),
            );
        }
        // Цена LLM-модели задачи (переписчик стадии RunItem 1–2): модель по
        // роли `rewrite` из реестра `Models`, иначе прежний `LlmModel`; цены в
        // реестре нет — «цена неизвестна» (BACKLOG «Цена модели + учёт денег»).
        let settings = self.facade.settings();
        let rewrite_entry = settings.model_for_role("rewrite");
        let model_name = rewrite_entry.map_or_else(|| settings.llm_model.clone(), |e| e.id.clone());
        let price = studio_core::spend::price_text(rewrite_entry);
        col = col.child(
            div()
                .id("queue-detail-model-price")
                .test_support()
                .aria_label(format!("модель LLM: {model_name} · {price}"))
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(format!("модель LLM: {model_name} · {price}")),
        );
        // Расход задачи (факт против резерва выше): токены прогонов-телеметрии,
        // совпавших по теме и рецепту (id задачи в телеметрии нет — это
        // единственная доступная связь); прогонов нет — «нет данных», не выдумка.
        let spend_text = match self.facade.task_spend(&row.topic, &row.recipe_key) {
            Some(totals) => {
                let money = spend_money_text(totals.cost_micro, "нет цен в реестре");
                format!("факт: {} ток · {money}", totals.tokens_total())
            }
            None => "факт: нет данных (прогонов нет)".to_owned(),
        };
        col = col.child(
            div()
                .id("queue-detail-spend")
                .test_support()
                .aria_label(spend_text.clone())
                .text_size(font(1))
                .text_color(gpui_color(palette.muted))
                .child(spend_text),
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
                        .w_full()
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
            let confirm_key = format!("remove:{id}");
            let label = if self.pending_confirm.as_deref() == Some(confirm_key.as_str()) {
                "Точно убрать?"
            } else {
                "Убрать"
            };
            ops = ops.child(button(
                "detail-remove",
                label,
                palette,
                false,
                false,
                &self.alloc_focus(cx, &format!("detail-remove:{id}")),
                cx,
                move |this, _, cx| {
                    if this.confirm_twice(&confirm_key, cx) {
                        this.remove_row(&id, cx);
                    }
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

    /// При старте через экран выбора папки обработчик ещё не запущен.
    /// Только действия владельца на запуск или возобновление могут его запросить.
    fn ensure_queue_worker(&mut self, cx: &mut Context<Self>) -> bool {
        let start = || {
            self.facade
                .settings()
                .ensure_dirs()
                .map_err(std::io::Error::other)?;
            studio_api::worker::spawn_loop(Arc::clone(&self.facade)).map(drop)
        };
        if let Err(err) = self.worker_start.ensure(start) {
            self.queue_status = SharedString::from(err.to_string());
            cx.notify();
            return false;
        }
        true
    }

    /// Возобновление строки ▶ у карточки (`ResumeItem` Queue.cs:259: Auto=true,
    /// стартует без ▶ группы) — не bulk-Unpause (`SetHold`: ждёт группу).
    fn unpause_row(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.ensure_queue_worker(cx) {
            return;
        }
        self.queue_status = match self.facade.resume_item(id) {
            Ok(()) => SharedString::new(""),
            Err(err) => SharedString::from(err.to_string()),
        };
        cx.notify();
    }

    /// ▶ всё/группа из шапки очереди (Queue.cs `Start`) — действие владельца в окне.
    fn start_all(&mut self, cx: &mut Context<Self>) {
        if !self.ensure_queue_worker(cx) {
            return;
        }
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

    /// Двухшаговое подтверждение разрушительного действия: первый клик -
    /// вопрос («Точно убрать?»), второй - действие. `true` - выполнять.
    fn confirm_twice(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.pending_confirm.as_deref() == Some(key) {
            self.pending_confirm = None;
            true
        } else {
            self.pending_confirm = Some(key.to_string());
            cx.notify();
            false
        }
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
                .overflow_hidden()
                .child(
                    gpui_kit::img(path)
                        .w_full()
                        .h(px(120.))
                        .object_fit(gpui_kit::ObjectFit::Cover)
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
                .w_full()
                .h(px(160.))
                .bg(gpui_color(palette.bg))
                .border_1()
                .border_color(gpui_color(palette.line))
                .child(
                    gpui_kit::img(img_path)
                        .w_full()
                        .h_full()
                        .object_fit(gpui_kit::ObjectFit::Cover),
                )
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
                .w_full()
                .h(px(160.))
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
            .flex_1()
            .min_w(px(200.))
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

    #[allow(clippy::too_many_lines)] // галерея одним экраном: группы+карточки+пустое
    fn results_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        let mut col = div().flex().flex_col().gap(step(3));
        let mut index = 0usize;
        let mut any = false;
        let mut groups = div().flex().flex_col().gap(step(4));
        // Группы-папки по теме: строки одной темы сливаются в одну группу
        // (несколько задач с одной темой — одна папка результатов).
        let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
        for row in &snapshot.rows {
            for file in &row.files {
                match grouped.iter_mut().find(|(topic, _)| *topic == row.topic) {
                    Some((_, files)) => files.push(file.clone()),
                    None => grouped.push((row.topic.clone(), vec![file.clone()])),
                }
            }
        }
        for (topic, files) in &grouped {
            any = true;
            let group_count = files.len();
            let mut group = div().flex().flex_col().gap(step(2)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .px(step(3))
                    .py(step(2))
                    .bg(gpui_color(palette.bg2))
                    .border_1()
                    .border_color(gpui_color(palette.line_strong))
                    .child(chrome::icon(Icon::Results, palette.accent, palette.bg2))
                    .child(div().text_size(font(2)).child(topic.clone()))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child(format!(
                                "{} {}",
                                group_count,
                                plural_ru(group_count, "файл", "файла", "файлов")
                            )),
                    ),
            );
            let mut grid = div().flex().flex_wrap().gap(step(2));
            for file in files {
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
                let meta = if status_kind == results::FileStatus::Ok {
                    topic.clone()
                } else {
                    format!("{topic} · {status}")
                };
                let mut card = div()
                    .id(format!("result-{index}"))
                    .test_support()
                    .aria_label(label)
                    .flex()
                    .flex_col()
                    .w(px(if bp == layout::Breakpoint::Narrow {
                        320.
                    } else {
                        240.
                    }))
                    .bg(gpui_color(palette.surface))
                    .border_1()
                    .border_color(gpui_color(palette.line_strong))
                    .overflow_hidden()
                    .cursor_pointer()
                    // Клик по карточке — просмотрщик файла (P0 UI-аудита,
                    // пункт 5): открыть в системной программе, скопировать путь,
                    // штамп избранного; reveal/open — чипы под карточкой.
                    .on_click(cx.listener({
                        let picked = file.clone();
                        move |this, _, window, cx| {
                            this.open_viewer(&picked, window, cx);
                        }
                    }));
                card = card.child(self.result_preview(index, &name, file, &status_kind, palette));
                let mut body = div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .child(div().text_size(font(1)).text_ellipsis().child(name))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(meta),
                    );
                // Действия с файлом — только когда файл на месте (иначе фасад честно
                // откажет; кнопка ради отказа не нужна). «В корзину» нет по правилам.
                let file_reveal = file.clone();
                let file_open = file.clone();
                body = body.when(status_kind == results::FileStatus::Ok, |body| {
                    body.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(step(1))
                            .pt(step(1))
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
                grid = grid.child(card.child(body));
                index += 1;
            }
            group = group.child(grid);
            groups = groups.child(group);
        }
        col = col.child(Self::screen_title(
            palette,
            "ais / NO. 04",
            "Результаты",
            format!(
                "{} {} · открываются только из папок результатов",
                index,
                plural_ru(index, "файл", "файла", "файлов")
            ),
        ));
        if any {
            col = col.child(groups);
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
                            this.create_section = CreateSection::Editor;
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

    /// Просмотрщик результата (P0 UI-аудита, пункт 5): модальный слой с
    /// действиями файла — открыть в системной программе, скопировать путь,
    /// штамп избранного (keep), показать в папке. Минимальная версия: без
    /// встроенного превью (полировка P1); Esc закрывает (стек оверлеев).
    #[allow(clippy::too_many_lines)] // оверлей одним экраном: подложка + панель + действия.
    fn result_viewer(&self, file: &str, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let name = std::path::Path::new(file).file_name().map_or_else(
            || file.to_string(),
            |name| name.to_string_lossy().to_string(),
        );
        let status_kind = results::file_status(&self.facade, file);
        let status = match status_kind {
            results::FileStatus::Ok => "файл на месте",
            results::FileStatus::Missing => "файла нет",
            results::FileStatus::OutsideSandbox => "вне песочницы",
        };
        let stamped = self.is_stamped(file);
        let file_open = file.to_string();
        let file_copy = file.to_string();
        let file_reveal = file.to_string();
        let file_keep = file.to_string();
        div()
            .id("viewer-overlay")
            .test_support()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .px(step(3))
            // Подложка — как у палитры: клик мимо панели закрывает просмотрщик.
            .child(
                div()
                    .id("viewer-backdrop")
                    .test_support()
                    .absolute()
                    .top(px(0.))
                    .left(px(0.))
                    .size_full()
                    .bg(gpui_color(palette.bg).opacity(tokens::SCRIM_OPACITY))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_viewer(window, cx);
                    })),
            )
            .child(
                div()
                    .id("viewer-panel")
                    .role(gpui_kit::Role::Dialog)
                    .test_support()
                    .aria_label("Просмотр результата")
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
                    // Панель гасит клик (как палитра): подложка слышит только
                    // клики мимо панели.
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
                    .child(div().text_size(font(2)).text_ellipsis().child(name))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child(file.to_string()),
                    )
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child(if stamped {
                                format!("{status} · в избранном")
                            } else {
                                status.to_string()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(step(1))
                            .pt(step(1))
                            // Действия с файлом — только когда файл на месте
                            // (иначе фасад честно откажет); путь копируется всегда.
                            .when(status_kind == results::FileStatus::Ok, |row| {
                                row.child(chip_button(
                                    "viewer-open",
                                    "Открыть",
                                    palette,
                                    &self.alloc_focus(cx, "viewer-open"),
                                    cx,
                                    move |this, _, cx| {
                                        this.open_result(&file_open, cx);
                                    },
                                ))
                                .child(chip_button(
                                    "viewer-reveal",
                                    "Показать в папке",
                                    palette,
                                    &self.alloc_focus(cx, "viewer-reveal"),
                                    cx,
                                    move |this, _, cx| {
                                        this.reveal_result(&file_reveal, cx);
                                    },
                                ))
                                .child(chip_button(
                                    "viewer-keep",
                                    if stamped {
                                        "Убрать из избранного"
                                    } else {
                                        "В избранное"
                                    },
                                    palette,
                                    &self.alloc_focus(cx, "viewer-keep"),
                                    cx,
                                    move |this, _, cx| {
                                        this.keep_toggle(&file_keep, cx);
                                    },
                                ))
                            })
                            .child(chip_button(
                                "viewer-copy",
                                "Скопировать путь",
                                palette,
                                &self.alloc_focus(cx, "viewer-copy"),
                                cx,
                                move |this, _, cx| {
                                    this.copy_result_path(&file_copy, cx);
                                },
                            ))
                            .child(chip_button(
                                "viewer-close",
                                "Закрыть",
                                palette,
                                &self.alloc_focus(cx, "viewer-close"),
                                cx,
                                |this, window, cx| {
                                    this.close_viewer(window, cx);
                                },
                            )),
                    ),
            )
    }

    // ── «Сравнить» ──

    /// Вердикт пары (Reviews `SetPair`): ошибка — дословно в статус экрана.
    fn compare_set_pair(
        &mut self,
        file: &str,
        index: usize,
        verdict: &'static str,
        expect_a: &str,
        expect_b: &str,
        cx: &mut Context<Self>,
    ) {
        let body = serde_json::json!({
            "verdict": verdict, "expectA": expect_a, "expectB": expect_b
        });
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
    fn compare_screen(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let cards = self.facade.reviews();
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(Self::screen_title(
                palette,
                "ais / NO. 04",
                "Сравнить",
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
        // Список карточек (v6): компактная строка — превью-бокс 48px,
        // заголовок, статус точкой+текстом; выбранная — акцентная рамка.
        // Деталь — справа в две колонки (на узком окне — под списком).
        let split = self.compare_selected.is_some() && bp != layout::Breakpoint::Narrow;
        let mut list = div().flex().flex_col().gap(step(2));
        if split {
            list = list.w(px(320.)).flex_shrink_0();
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
            let selected = self.compare_selected.as_deref() == Some(card.file.as_str());
            let dot = if card.broken.is_some() {
                Status::Err.color(self.theme)
            } else if card.decided {
                Status::Ok.color(self.theme)
            } else {
                palette.accent
            };
            let file_pick = card.file.clone();
            let review_stop = self.alloc_focus(cx, &format!("review:{file_pick}"));
            list = list.child(
                div()
                    .id(format!("review-{i}"))
                    .role(gpui_kit::Role::Button)
                    .test_support()
                    .track_focus(&review_stop.handle)
                    .aria_label(aria)
                    .flex()
                    .items_center()
                    .gap(step(2))
                    .p(step(2))
                    .border_1()
                    .border_color(gpui_color(if selected {
                        palette.accent
                    } else {
                        palette.line_strong
                    }))
                    .bg(gpui_color(palette.surface))
                    .cursor_pointer()
                    .hover(|style| style.border_color(gpui_color(palette.muted)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.compare_selected = Some(file_pick.clone());
                        cx.notify();
                    }))
                    .when(review_stop.focused, |item| {
                        item.border_2().border_color(gpui_color(palette.accent))
                    })
                    .child(
                        div()
                            .w(px(48.))
                            .h(px(48.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(gpui_color(palette.bg))
                            .border_1()
                            .border_color(gpui_color(palette.line))
                            .child(chrome::glyph(
                                Icon::Results.mask(),
                                palette.muted,
                                palette.bg,
                                4.0,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(step(1))
                            .child(
                                div()
                                    .text_size(font(2))
                                    .text_ellipsis()
                                    .child(card.title.clone()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(step(1))
                                    .child(
                                        div()
                                            .w(px(8.))
                                            .h(px(8.))
                                            .flex_shrink_0()
                                            .bg(gpui_color(dot)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .text_size(font(0))
                                            .text_color(gpui_color(palette.muted))
                                            .text_ellipsis()
                                            .child(status),
                                    ),
                            ),
                    ),
            );
        }
        if let Some(file) = &self.compare_selected {
            let detail = self.compare_detail(file, palette, cx);
            if split {
                col = col.child(
                    div()
                        .flex()
                        .items_start()
                        .gap(step(3))
                        .child(list)
                        .child(div().flex_1().min_w(px(0.)).child(detail)),
                );
            } else {
                col = col.child(list).child(detail);
            }
        } else {
            col = col.child(list);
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
    #[allow(clippy::too_many_lines)] // Экран сравнения: список пар + вердикты + деталь.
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
                // Идентичность показанной пары: ядро сверит её под замком перед записью,
                // чтобы вердикт не ушёл другой паре после изменения файла.
                let (expect_a, expect_b) = (pair_part("a"), pair_part("b"));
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
                    let (expect_a, expect_b) = (expect_a.clone(), expect_b.clone());
                    verdicts = verdicts.child(button(
                        format!("cmp-pair-{index}-{verdict}"),
                        label,
                        palette,
                        current.as_deref() == Some(verdict),
                        false,
                        &self.alloc_focus(cx, &format!("cmp-pair-{pair_key}-{verdict}")),
                        cx,
                        move |this, _, cx| {
                            this.compare_set_pair(
                                &file_verdict,
                                index,
                                verdict,
                                &expect_a,
                                &expect_b,
                                cx,
                            );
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
                "ais / NO. 04",
                "Хочу",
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
            // Панель списка (v6): строки hairline, чекбокс-пиксель 16px
            // (сделано — акцентный квадрат внутри), текст, «Удалить» чипом.
            let mut panel = div()
                .flex()
                .flex_col()
                .bg(gpui_color(palette.bg))
                .border_1()
                .border_color(gpui_color(palette.line_strong))
                .p(step(2));
            for (i, item) in items.iter().enumerate() {
                let toggle_id = item.id.clone();
                let remove_id = item.id.clone();
                // Ключ подтверждения: удаление идеи - в два шага, как у очереди.
                let wish_key = format!("wish:{remove_id}");
                let done = item.done;
                let toggle_stop = self.alloc_focus(cx, &format!("wish-toggle:{toggle_id}"));
                let mut text_div = div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(font(2))
                    .text_color(gpui_color(if done { palette.muted } else { palette.text }))
                    .text_ellipsis()
                    .child(item.text.clone());
                if done {
                    text_div = text_div.line_through();
                }
                panel = panel.child(
                    div()
                        .id(format!("wish-item-{i}"))
                        .test_support()
                        .aria_label(wishlist_view::item_label(item))
                        .flex()
                        .items_center()
                        .gap(step(2))
                        .px(step(2))
                        .py(step(2))
                        .border_b_1()
                        .border_color(gpui_color(palette.line))
                        .child(
                            div()
                                .id(format!("wish-toggle-{i}"))
                                .role(gpui_kit::Role::Button)
                                .test_support()
                                .track_focus(&toggle_stop.handle)
                                .aria_label(if done {
                                    "Снять отметку"
                                } else {
                                    "Отметить сделанным"
                                })
                                .w(px(16.))
                                .h(px(16.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(gpui_color(palette.surface))
                                .border_1()
                                .border_color(gpui_color(if done {
                                    palette.accent
                                } else {
                                    palette.line
                                }))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.wish_toggle(&toggle_id, cx);
                                }))
                                .when(toggle_stop.focused, |box_| {
                                    box_.border_2().border_color(gpui_color(palette.accent))
                                })
                                .when(done, |box_| {
                                    box_.child(
                                        div()
                                            .w(px(8.))
                                            .h(px(8.))
                                            .flex_shrink_0()
                                            .bg(gpui_color(palette.accent)),
                                    )
                                }),
                        )
                        .child(text_div)
                        .child(chip_button(
                            format!("wish-remove-{i}"),
                            if self.pending_confirm.as_deref() == Some(wish_key.as_str()) {
                                "Точно?"
                            } else {
                                "Удалить"
                            },
                            palette,
                            &self.alloc_focus(cx, &format!("wish-remove:{remove_id}")),
                            cx,
                            move |this, _, cx| {
                                if this.confirm_twice(&wish_key, cx) {
                                    this.wish_remove(&remove_id, cx);
                                }
                            },
                        )),
                );
            }
            col = col.child(panel);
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
    #[allow(clippy::too_many_lines)] // экран здоровья: подзаголовок + две панели
    fn health_screen(&self, palette: Palette) -> impl IntoElement {
        let snapshot = self.facade.health_snapshot();
        let sub = snapshot.as_ref().map(|snap| {
            let mut parts: Vec<String> = vec![if snap.comfy_alive {
                "ComfyUI работает".to_string()
            } else if snap.comfy_proc_visible {
                "ComfyUI запускается".to_string()
            } else {
                "ComfyUI недоступен".to_string()
            }];
            parts.push(if snap.ollama_alive {
                "Ollama работает".to_string()
            } else {
                "Ollama выключен".to_string()
            });
            if let Some(gpu) = snap.gpu {
                let gb = |mb: u64| f64::from(u32::try_from(mb).unwrap_or(u32::MAX)) / 1024.0;
                parts.push(format!(
                    "VRAM {:.1} / {:.1} ГБ",
                    gb(gpu.used_mb),
                    gb(gpu.total_mb)
                ));
            }
            parts.join(" · ")
        });
        let mut col = div().flex().flex_col().gap(step(3)).child(
            div()
                .flex()
                .flex_col()
                .gap(step(1))
                .child(
                    div()
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child("ais / NO. 04"),
                )
                .child(div().text_size(font(5)).child("Что работает")),
        );
        if let Some(sub) = sub {
            col = col.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(sub),
            );
        }
        let indicators = self.facade.health_indicators();
        if indicators.is_empty() {
            return col.child(
                div()
                    .id("health-empty")
                    .test_support()
                    .aria_label(health::no_data_text())
                    .flex()
                    .flex_col()
                    .gap(step(2))
                    .p(step(4))
                    .bg(gpui_color(palette.bg2))
                    .border_1()
                    .border_color(gpui_color(palette.line_strong))
                    .child(div().text_size(font(2)).child("Нет данных"))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(health::no_data_text()),
                    ),
            );
        }
        // Панель показателей ПК (v6): лампа, подпись, порог приглушённо,
        // значение справа; строки hairline внутри рамки.
        let mut rows = div()
            .flex()
            .flex_col()
            .bg(gpui_color(palette.bg))
            .border_1()
            .border_color(gpui_color(palette.line_strong))
            .child(
                div()
                    .px(step(3))
                    .py(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.line))
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("ПК · ПОРОГИ ИЗ НАСТРОЕК"),
            );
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
                    .items_center()
                    .gap(step(2))
                    .px(step(3))
                    .py(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.line))
                    .child(
                        div()
                            .w(px(8.))
                            .h(px(8.))
                            .flex_shrink_0()
                            .bg(gpui_color(lamp_color)),
                    )
                    .child(div().text_size(font(1)).child(indicator.label))
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(indicator.tip.clone()),
                    )
                    .child(div().text_size(font(1)).child(indicator.value.clone())),
            );
        }
        col = col.child(rows);
        if let Some(snapshot) = &snapshot {
            col = col.child(self.health_services_list(snapshot, palette));
        }
        col
    }

    /// Экран «Расходы» (BACKLOG «Цена модели + учёт денег в UI», срез 3):
    /// агрегация по задачам и месяцам из ТЕХ ЖЕ данных (телеметрия прогонов
    /// `runs\*.json` + цены реестра `Models`), без нового хранилища. Прогонов
    /// нет — честная пустота (UIX §5), не выдумка.
    fn spend_screen(&self, palette: Palette) -> impl IntoElement {
        let report = self.facade.spend_report();
        let sub = if report.totals.runs == 0 {
            "прогонов пока нет — расходы появятся после первого запуска задачи".to_owned()
        } else {
            let money = spend_money_text(report.totals.cost_micro, "нет цен в реестре");
            format!(
                "{} {} · {} ток · {money}",
                report.totals.runs,
                plural_ru(report.totals.runs, "прогон", "прогона", "прогонов"),
                report.totals.tokens_total()
            )
        };
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(3))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child("ais / NO. 04"),
                    )
                    .child(div().text_size(font(5)).child("Расходы")),
            )
            .child(
                div()
                    .id("spend-summary")
                    .test_support()
                    .aria_label(sub.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(sub),
            );
        if report.totals.runs == 0 {
            return col.child(
                div()
                    .id("spend-empty")
                    .test_support()
                    .aria_label("Нет данных")
                    .flex()
                    .flex_col()
                    .gap(step(2))
                    .p(step(4))
                    .bg(gpui_color(palette.bg2))
                    .border_1()
                    .border_color(gpui_color(palette.line_strong))
                    .child(div().text_size(font(2)).child("Нет данных"))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("Телеметрия прогонов пуста: расходы появятся после первого запуска задачи"),
                    ),
            );
        }
        col = col
            .child(Self::spend_panel(
                palette,
                "ПО ЗАДАЧАМ · ТЕМА ИЗ ТЕЛЕМЕТРИИ ПРОГОНОВ",
                "spend-by-topic",
                &report.by_topic,
            ))
            .child(Self::spend_panel(
                palette,
                "ПО МЕСЯЦАМ · ВРЕМЯ ПРОГОНОВ",
                "spend-by-month",
                &report.by_month,
            ));
        col
    }

    /// Панель «Расходов»: строки «ключ: токены · деньги» (ключ — тема задачи
    /// или месяц «ГГГГ-ММ»); деньги — по ценам реестра, нет цен — «нет цен».
    fn spend_panel(
        palette: Palette,
        title: &'static str,
        id: &'static str,
        rows: &[(String, studio_core::spend::SpendTotals)],
    ) -> impl IntoElement {
        let mut panel = div()
            .flex()
            .flex_col()
            .bg(gpui_color(palette.bg))
            .border_1()
            .border_color(gpui_color(palette.line_strong))
            .child(
                div()
                    .px(step(3))
                    .py(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.line))
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(title),
            );
        for (key, totals) in rows {
            let money = spend_money_text(totals.cost_micro, "нет цен");
            let line = format!("{key}: {} ток · {money}", totals.tokens_total());
            panel = panel.child(
                div()
                    .id(format!("{id}-{key}"))
                    .test_support()
                    .aria_label(line.clone())
                    .text_size(font(1))
                    .px(step(3))
                    .py(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.line))
                    .child(line),
            );
        }
        panel
    }

    /// Панель служб «Что работает» (v6 «ДВИЖКИ»): имя, мета приглушённо,
    /// лампа+состояние текстом (состояния текстом, кнопок нет).
    fn health_services_list(
        &self,
        snapshot: &studio_api::health::HealthSnapshot,
        palette: Palette,
    ) -> impl IntoElement {
        let settings = self.facade.settings();
        let cards = studio_api::health::service_cards(snapshot, &settings);
        let mut head = div()
            .flex()
            .items_center()
            .gap(step(2))
            .px(step(3))
            .py(step(2))
            .border_b_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("ДВИЖКИ"),
            )
            .child(div().flex_1());
        if !snapshot.processes.is_empty() {
            head = head.child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(format!("процессов: {}", snapshot.processes.len())),
            );
        }
        let mut services = div()
            .flex()
            .flex_col()
            .bg(gpui_color(palette.bg))
            .border_1()
            .border_color(gpui_color(palette.line_strong))
            .child(head);
        for card in &cards {
            let state_color = if card.state_text.to_lowercase().contains("готов") {
                Status::Ok.color(self.theme)
            } else if card.state_text.to_lowercase().contains("ошиб") {
                Status::Err.color(self.theme)
            } else {
                palette.muted
            };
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
                    .px(step(3))
                    .py(step(2))
                    .border_b_1()
                    .border_color(gpui_color(palette.line))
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
                            .w(px(8.))
                            .h(px(8.))
                            .flex_shrink_0()
                            .bg(gpui_color(state_color)),
                    )
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(state_color))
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
                "ais / NO. 04",
                "Настройки",
                "Значения из settings.json; правятся только два поля ниже — остальные read-only",
            ));
        // Группы — панелями v6: заголовок + строки hairline внутри рамки.
        let mut panels = div().flex().flex_col().gap(step(4));
        let mut groups: Vec<(&'static str, Vec<settings::SettingRow>)> = Vec::new();
        for row in settings::rows(&view) {
            match groups.last_mut() {
                Some((group, rows)) if *group == row.group => rows.push(row),
                _ => groups.push((row.group, vec![row])),
            }
        }
        for (group_index, (group, rows)) in groups.iter().enumerate() {
            let mut panel = div()
                .id(format!("settings-group-{group_index}"))
                .test_support()
                .aria_label(group.to_string())
                .flex()
                .flex_col()
                .bg(gpui_color(palette.surface))
                .border_1()
                .border_color(gpui_color(palette.line_strong))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px(step(3))
                        .py(step(2))
                        .border_b_1()
                        .border_color(gpui_color(palette.line))
                        .child(div().text_size(font(2)).child(group.to_string())),
                );
            let mut body = div().flex().flex_col().px(step(3));
            for row in rows {
                body = body.child(self.settings_row_item(row, palette, bp, cx));
            }
            panel = panel.child(body);
            panels = panels.child(panel);
        }
        col = col.child(panels);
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
            .py(step(2))
            .border_b_1()
            .border_color(gpui_color(palette.line));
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
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child(row.label),
                    )
                    .child(div().w(px(360.)).flex_shrink_0().child(edit_row));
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
                        .flex_shrink_0()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child(row.label),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .min_w(px(0.))
                        .text_size(font(1))
                        .text_right()
                        .text_ellipsis()
                        .child(row.value.clone()),
                );
        }
        item
    }
    // ── Инспектор ──

    /// Инспектор: «что будет использовано» — модель, лицензия, VRAM, время.
    #[allow(clippy::too_many_lines)]
    fn inspector(&self, palette: Palette, snapshot: &QueueSnapshot) -> impl IntoElement {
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
            .overflow_y_scroll()
            .bg(gpui_color(palette.bg2))
            .border_l_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("ЧТО БУДЕТ ИСПОЛЬЗОВАНО"),
            );
        // Блок выбранного рецепта — на всех разделах (витрина v6: инспектор
        // один и тот же); строки первого компонента + цепочка остальных.
        if let Some(recipe) = self.selected_recipe_info() {
            col = col.child(Self::kv_row(
                palette,
                "рецепт",
                clean_title(&recipe.title),
                true,
            ));
            if let Some(first) = recipe.uses.first() {
                col = col
                    .child(Self::kv_row(palette, "модель", first.name.clone(), false))
                    .child(Self::kv_row(
                        palette,
                        "лицензия",
                        first.license.clone(),
                        false,
                    ))
                    .child(Self::kv_row(palette, "VRAM", first.vram.clone(), false));
            }
            if !recipe.eta.trim().is_empty() {
                col = col.child(Self::kv_row(palette, "время", recipe.eta.clone(), false));
            }
            // Компонент — три строки: роль, модель, «лицензия · VRAM» (первый
            // компонент уже развёрнут строками выше — цепочка со второго).
            for use_ in recipe.uses.iter().skip(1) {
                col = col.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(step(1))
                        .pt(step(2))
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
        }
        match self.tab {
            Tab::Create => {
                let count = self.facade.settings_view().default_count;
                col = col.child(Self::kv_row(palette, "вариантов", count.to_string(), false));
                if self.selected_recipe_info().is_none() {
                    col = col.child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .child("Рецепт не выбран."),
                    );
                }
            }
            Tab::Queue => {
                let row = self
                    .selected_row
                    .as_deref()
                    .and_then(|id| snapshot.rows.iter().find(|row| row.id == id))
                    .or_else(|| snapshot.rows.first());
                match row {
                    Some(row) => {
                        col = col
                            .child(
                                div()
                                    .text_size(font(2))
                                    .pt(step(3))
                                    .child(row.topic.clone()),
                            )
                            .child(Self::kv(
                                palette,
                                "статус",
                                queue::status_label(&row.status),
                            ))
                            .child(Self::kv(palette, "группа", row.group.clone()))
                            .child(Self::kv(palette, "рецепт", clean_title(&row.recipe_title)))
                            .child(Self::kv(
                                palette,
                                "ETA",
                                row.eta.clone().unwrap_or_else(|| "—".to_string()),
                            ))
                            .child(Self::kv(palette, "добавлено", row.added.clone()));
                        if row.status == QueueStatus::Known(KnownQueueStatus::Running) {
                            let progress = loader::Progress::from_snapshot(
                                row.total,
                                row.expected_sec,
                                row.left_sec,
                            );
                            col = col.child(Self::kv(palette, "прогресс", progress.readout().1));
                        }
                    }
                    None => {
                        col = col.child(
                            div()
                                .text_size(font(1))
                                .pt(step(3))
                                .text_color(gpui_color(palette.muted))
                                .child("Очередь пуста."),
                        );
                    }
                }
            }
            Tab::Wishlist => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("Идеи хранятся в app/wishlist.json. Отметка «сделано» не ставит задачу в очередь."),
                );
            }
            Tab::Results => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child(
                            "Файлы показываются только из папок результатов (песочница студии).",
                        ),
                );
            }
            Tab::Compare => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("Карточки лежат в app/reviews. Решение принимает владелец."),
                );
            }
            Tab::Health => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("Состояние движков придёт от демона — в этом срезе данных нет."),
                );
            }
            Tab::Spend => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("Расходы считаются из телеметрии прогонов и цен реестра — без нового хранилища."),
                );
            }
            Tab::Docs => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("База знаний: выбери документ слева; текст читается справа."),
                );
            }
            Tab::Settings => {
                col = col.child(
                    div()
                        .text_size(font(1))
                        .text_color(gpui_color(palette.muted))
                        .child("Правка настроек — отдельная задача: валидация и атомарная запись."),
                );
            }
        }
        col.child(Self::inspector_state(palette, snapshot))
    }

    /// Секция «СОСТОЯНИЕ» инспектора (витрина v6): ридаут местных часов,
    /// очередь и идущая задача. Часы живые — оболочка перерендеривается
    /// секундным циклом (`Shell::new`), который держит ридаут свежим.
    fn inspector_state(palette: Palette, snapshot: &QueueSnapshot) -> impl IntoElement {
        let counts = snapshot.counts;
        let running = snapshot.rows.iter().find(|row| {
            row.status == studio_api::QueueStatus::Known(studio_api::KnownQueueStatus::Running)
        });
        let mut col = div()
            .flex()
            .flex_col()
            .gap(step(2))
            .pt(step(4))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("СОСТОЯНИЕ"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(step(1))
                    .p(step(2))
                    .border_1()
                    .border_color(gpui_color(palette.line))
                    .child(
                        div()
                            .text_size(font(0))
                            .text_color(gpui_color(palette.muted))
                            .child("МЕСТНОЕ ВРЕМЯ"),
                    )
                    .child(div().text_size(font(4)).child(local_time_hms())),
            )
            .child(Self::kv_row(
                palette,
                "очередь",
                format!("{} ждут ▶", counts.waiting),
                false,
            ));
        if let Some(row) = running {
            let progress =
                loader::Progress::from_snapshot(row.total, row.expected_sec, row.left_sec);
            let label = format!("{} · {}", clean_title(&row.topic), progress.readout().1);
            col = col.child(
                div()
                    .id("inspector-progress")
                    .test_support()
                    .role(gpui_kit::Role::Status)
                    .aria_label(label.clone())
                    .child(Self::kv_row(palette, "идёт", label, true)),
            );
        }
        col
    }

    /// Строка инспектора v6: подпись слева приглушённо, значение справа
    /// (акцент — у рецепта и идущей задачи), hairline под строкой.
    fn kv_row(
        palette: Palette,
        key: &str,
        value: impl Into<SharedString>,
        accent_value: bool,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(step(2))
            .py(step(1))
            .border_b_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(key.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(font(1))
                    .text_right()
                    .text_ellipsis()
                    .text_color(gpui_color(if accent_value {
                        palette.accent
                    } else {
                        palette.text
                    }))
                    .child(value.into()),
            )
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
    /// Модальный слой: `role=dialog` + Esc-стек (P0 UI-аудита, пункт 2).
    fn inspector_sheet(
        &self,
        palette: Palette,
        cx: &Context<Self>,
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        div()
            .id("inspector-sheet")
            .role(gpui_kit::Role::Dialog)
            .test_support()
            .aria_label("Инспектор")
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
                        |this, window, cx| {
                            this.close_inspector_sheet(window, cx);
                        },
                    )),
            )
            .child(self.inspector_body(palette, snapshot))
    }

    /// Тело инспектора без рамки (для листа).
    fn inspector_body(&self, palette: Palette, snapshot: &QueueSnapshot) -> impl IntoElement {
        let full = self.inspector(palette, snapshot);
        div().flex().flex_col().gap(step(2)).child(full)
    }

    // ── Статус-строка ──

    /// Статус-строка 28 px: очередь слева, раздел и тема справа.
    fn status_bar(
        &self,
        palette: Palette,
        bp: layout::Breakpoint,
        snapshot: &QueueSnapshot,
    ) -> impl IntoElement {
        let counts = snapshot.counts;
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
        // Статус-строка v6 (.status): сегменты 12px — «N задач ждут ▶»
        // акцентом, VRAM, расход и тема приглушённо; справа — раздел и тема
        // (`status_text`, её читает headless-тест).
        let waiting = format!(
            "{} {} ждут ▶",
            counts.waiting,
            plural_ru(counts.waiting, "задача", "задачи", "задач")
        );
        // Расход студии (факт из телеметрии прогонов `runs\*.json`): токены и
        // деньги по ценам реестра `Models`; прогонов нет — «нет данных»
        // (BACKLOG «Цена модели + учёт денег», не выдумка).
        let spend_text = spend_status_text(&self.facade.spend_totals());
        let theme_word = match self.theme {
            Theme::Dark => "тёмная",
            Theme::Light => "светлая",
        };
        let status = self.status_text();
        div()
            .id("status-bar")
            .test_support()
            .flex()
            .items_center()
            .justify_between()
            .h(px(layout::STATUS_PX))
            .px(step(4))
            .bg(gpui_color(palette.bg2))
            .border_t_1()
            .border_color(gpui_color(palette.line))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(step(4))
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.accent))
                            .child(waiting),
                    )
                    .child(
                        div()
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(vram),
                    )
                    .child(
                        div()
                            .id("status-spend")
                            .test_support()
                            .aria_label(spend_text.clone())
                            .text_size(font(1))
                            .text_color(gpui_color(palette.muted))
                            .text_ellipsis()
                            .child(spend_text),
                    )
                    .when(bp != layout::Breakpoint::Narrow, |row| {
                        row.child(
                            div()
                                .text_size(font(1))
                                .text_color(gpui_color(palette.muted))
                                .child(format!("тема: {theme_word}")),
                        )
                    }),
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
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .when(bp != layout::Breakpoint::Narrow, |el| el.child(status)),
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
            // Подложка (v6 `.cmdk-back`, P0 UI-аудита): затемняет фон под
            // оверлеем; клик мимо панели закрывает палитру. Соседний слой под
            // панелью — клик по панели в подложку не попадает.
            .child(
                div()
                    .id("command-backdrop")
                    .test_support()
                    .absolute()
                    .top(px(0.))
                    .left(px(0.))
                    .size_full()
                    .bg(gpui_color(palette.bg).opacity(tokens::SCRIM_OPACITY))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_palette(window, cx);
                    })),
            )
            .child(
                div()
                    .id("command-panel")
                    .role(gpui_kit::Role::Dialog)
                    .test_support()
                    .aria_label("Палитра команд")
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
                    // GPUI шлёт клик всем hitbox-ам под курсором (не только
                    // переднему): без остановки всплытия клик по панели доходит
                    // до подложки и закрывает палитру. Панель гасит клик —
                    // подложка слышит только клики мимо неё.
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.stop_propagation();
                    }))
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
                            .child("Esc — закрыть · Ctrl+K — переключить · ↑↓ — выбор · Enter — перейти"),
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

    // ── Пошаговый диалог-интервью ──

    /// Диалог интервью: режим и прогресс, вопрос с вариантами, поле ответа,
    /// кнопки «Назад»/«Пропустить»/«Завершить» (BACKLOG §2, скилл
    /// `harness-interview`). Подложка и роль диалога — как у палитры (00a044d).
    fn interview_panel(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("interview-overlay")
            .test_support()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .flex()
            .justify_center()
            .pt(px(96.))
            .px(step(3))
            .child(Self::interview_backdrop(palette, cx))
            .child(self.interview_card(palette, cx))
    }

    /// Подложка диалога: затемняет фон, клик мимо панели закрывает диалог
    /// (паттерн подложки палитры, 00a044d).
    fn interview_backdrop(palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        div()
            .id("interview-backdrop")
            .test_support()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .bg(gpui_color(palette.bg).opacity(tokens::SCRIM_OPACITY))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_interview(window, cx);
            }))
    }

    /// Панель диалога: заголовок, вопрос, поле ответа, кнопки, статус, подсказка.
    fn interview_card(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let question = self.interview_question();
        let options = if question.options.is_empty() {
            SharedString::from("Свободный ответ.")
        } else {
            SharedString::from(format!(
                "{} (первая — рекомендация)",
                question.options.join(" / ")
            ))
        };
        div()
            .id("interview-panel")
            .role(gpui_kit::Role::Dialog)
            .test_support()
            .aria_label("Интервью")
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
            // Панель гасит клик — подложка слышит только клики мимо неё.
            .on_click(cx.listener(|_, _, _, cx| {
                cx.stop_propagation();
            }))
            .child(self.interview_header(palette))
            .child(
                div()
                    .id("interview-question")
                    .test_support()
                    .aria_label(question.text)
                    .text_size(font(2))
                    .child(question.text),
            )
            .child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(options),
            )
            .child(field(
                &self.interview_input,
                "interview-answer",
                "Ответ владельца",
                palette,
            ))
            .child(self.interview_buttons(palette, cx))
            .child(
                div()
                    .id("interview-status")
                    .role(gpui_kit::Role::Status)
                    .test_support()
                    .aria_label(self.interview_status.clone())
                    .text_size(font(1))
                    .text_color(gpui_color(palette.muted))
                    .child(self.interview_status.clone()),
            )
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child("Enter — следующий вопрос · Esc — закрыть (диалог восстановится при следующем запуске)"),
            )
    }

    /// Заголовок диалога: режим (общий с панелью harness) и прогресс вопросов.
    fn interview_header(&self, palette: Palette) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(step(2))
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(format!(
                        "ИНТЕРВЬЮ · режим {}",
                        HARNESS_MODES[self.harness_mode].0
                    )),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(font(0))
                    .text_color(gpui_color(palette.muted))
                    .child(format!(
                        "Вопрос {} из {}",
                        self.interview_index + 1,
                        self.interview_questions().len()
                    )),
            )
    }

    /// Ряд кнопок диалога: «Назад»/«Пропустить» слева, «Завершить» справа.
    fn interview_buttons(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(step(2))
            .child(button(
                "interview-back",
                "Назад",
                palette,
                false,
                false,
                &self.alloc_focus(cx, "interview-back"),
                cx,
                Self::interview_back,
            ))
            .child(button(
                "interview-skip",
                "Пропустить",
                palette,
                false,
                false,
                &self.alloc_focus(cx, "interview-skip"),
                cx,
                Self::interview_skip,
            ))
            .child(div().flex_1())
            .child(button(
                "interview-finish",
                "Завершить",
                palette,
                true,
                false,
                &self.alloc_focus(cx, "interview-finish"),
                cx,
                Self::interview_finish,
            ))
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Видимый фокус (P0 UI-аудита, пункт 1): ключ контрола в фокусе
        // считается до сборки дерева — хелперы читают флаг из остановок.
        self.refresh_focus_key(window);
        let palette = self.palette();
        let width = f32::from(window.viewport_size().width);
        let bp = layout::Breakpoint::from_width(width);
        let mut root = div()
            .id("shell")
            .flex()
            .flex_col()
            .size_full()
            .bg(gpui_color(palette.bg))
            // Fira Code везде (design-v6 styles.css:71): гарнитура корня
            // наследуется всеми div-текстами; компоненту gpui-kit тему
            // красит `app::register_font` при запуске окна.
            .font_family(tokens::FONT_FAMILY)
            .text_color(gpui_color(palette.text))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_key(event, window, cx);
            }))
            .on_action(cx.listener(|_, _: &FocusNextField, window, cx| {
                window.focus_next(cx);
            }))
            .on_action(cx.listener(|_, _: &FocusPrevField, window, cx| {
                window.focus_prev(cx);
            }));
        // Экран выбора хранилища (ROOT R2.3): пока хранилище не привязано или
        // недоступно (или показывается предложение раскладки после привязки) —
        // экран ЗАМЕНЯЕТ основной каркас (шапка/навигация/статус скрыты): до
        // выбора папки в хранилище записей нет, и делать в окне нечего.
        if let Some(gate) = self.storage_gate_screen(palette, bp, cx) {
            return root.child(gate);
        }
        // Один снимок на кадр для всех панелей. Обработчики действий читают свежую очередь.
        let snapshot = &self.facade.queue_snapshot();
        root = root.child(self.header(palette, bp, cx));
        let mut body = div().flex().flex_1().min_h(px(0.));
        if bp.shows_sidebar() {
            // Ручное сворачивание на Wide = рейл Compact (v6 200→56).
            let side_bp = if self.nav_collapsed && bp == layout::Breakpoint::Wide {
                layout::Breakpoint::Compact
            } else {
                bp
            };
            body = body.child(self.sidebar(palette, side_bp, cx, snapshot));
        }
        body = body.child(self.work_area(palette, bp, width, cx, snapshot));
        if bp.shows_inspector() && !self.inspector_hidden {
            body = body.child(self.inspector(palette, snapshot));
        }
        root = root.child(body);
        if bp == layout::Breakpoint::Narrow {
            root = root.child(self.bottom_nav(palette, cx));
        }
        root = root.child(self.status_bar(palette, bp, snapshot));
        // Оверлеи: лист ниже просмотрщика, просмотрщик ниже палитры (каждый
        // следующий накрывает предыдущий; порядок кадра = порядок стека).
        if self.overlay_open(&Overlay::InspectorSheet) && !bp.shows_inspector() {
            root = root.child(self.inspector_sheet(palette, cx, snapshot));
        }
        if let Some(file) = self.overlay_stack.iter().find_map(|overlay| match overlay {
            Overlay::Viewer(file) => Some(file.clone()),
            _ => None,
        }) {
            root = root.child(self.result_viewer(&file, palette, cx));
        }
        // Диалог интервью ниже палитры (Ctrl+K поверх — Esc закрывает палитру).
        if self.overlay_open(&Overlay::Interview) {
            root = root.child(self.interview_panel(palette, cx));
        }
        if self.overlay_open(&Overlay::Palette) {
            root = root.child(self.command_palette(palette, cx));
        }
        root
    }
}

/// «Документы» при старте: список `docs\*.md`, первый выбранный и его текст.
/// Читается один раз при открытии окна (в кадре I/O нет).
fn docs_init(facade: &ReadFacade) -> (Vec<String>, Option<String>, String) {
    let list = facade.docs_list().unwrap_or_default();
    let first = list.first().cloned();
    let text = first.as_deref().map_or_else(String::new, |name| {
        facade.docs_read(name).unwrap_or_default()
    });
    (list, first, text)
}

/// Читает локальный каталог или рекомендации поставки при подключении,
/// просмотре состава и подтверждении. Отрисовка не обращается к диску.
fn photo_init(facade: &ReadFacade) -> (Option<CatalogData>, SharedString) {
    match facade.catalog_json() {
        Err(err) => (None, SharedString::from(err.to_string())),
        Ok(text) => match CatalogData::parse(&text) {
            Ok(catalog) => (Some(catalog), SharedString::new("")),
            Err(err) => (None, SharedString::from(err.to_string())),
        },
    }
}

/// Стартовый тост об инцидентах прошлых запусков: (сколько учтено, тост).
fn incidents_toast(facade: &ReadFacade) -> (usize, Option<(String, std::time::Instant)>) {
    let total = facade.incidents_health().total;
    let toast = (total > 0).then(|| {
        (
            format!(
                "Инцидентов watchdog из прошлых запусков: {total} - журнал logs/incidents.jsonl"
            ),
            std::time::Instant::now(),
        )
    });
    (total, toast)
}

/// Режимы «Подробно»: подпись для кнопки и `kind` генератора промптов.
const HARNESS_MODES: [(&str, &str); 4] = [
    ("план", "plan"),
    ("задача", "task"),
    ("фича", "feature"),
    ("очистка", "clean"),
];

/// Следующий индекс режима «Подробно» по кругу (план → задача → фича → очистка).
const fn next_mode(current: usize) -> usize {
    (current + 1) % HARNESS_MODES.len()
}

/// Мини-разбор Markdown для вкладки «Документы» (v1): заголовки, блоки кода,
/// списки, таблицы, цитаты, пустые строки. Инлайн-маркеры (жирный, обратные
/// кавычки) снимаются - это читаемый вид, а не полный Markdown.
fn md_blocks(text: &str, palette: Palette) -> impl IntoElement {
    let mut col = div().flex().flex_col().gap(step(1));
    let mut in_code = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let shown = line.replace("**", "").replace('`', "");
        let mut row = div();
        if in_code {
            row = row
                .text_size(font(0))
                .text_color(gpui_color(palette.accent));
        } else if line.starts_with("###") || line.starts_with("####") {
            row = row.text_size(font(2)).text_color(gpui_color(palette.text));
        } else if line.starts_with("##") {
            row = row
                .text_size(font(3))
                .text_color(gpui_color(palette.accent));
        } else if line.starts_with('#') {
            row = row
                .text_size(font(4))
                .text_color(gpui_color(palette.accent));
        } else if line.starts_with('|') {
            row = row.text_size(font(0)).text_color(gpui_color(palette.muted));
        } else if line.starts_with("> ") {
            row = row.text_size(font(1)).text_color(gpui_color(palette.muted));
        } else if line.trim().is_empty() {
            row = row.h(px(4.));
        } else {
            row = row.text_size(font(1));
        }
        col = col.child(row.child(shown));
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Порядок разделов замкнут в обе стороны и совпадает с `ALL`.
    #[test]
    fn modes_cycle_through_all_and_wrap() {
        assert_eq!(next_mode(0), 1);
        assert_eq!(
            next_mode(HARNESS_MODES.len() - 1),
            0,
            "после последнего - первый"
        );
        let mut seen = std::collections::BTreeSet::new();
        let mut i = 0;
        for _ in 0..HARNESS_MODES.len() {
            seen.insert(HARNESS_MODES[i].1);
            i = next_mode(i);
        }
        assert_eq!(i, 0, "круг замкнулся");
        assert_eq!(
            seen,
            ["plan", "task", "feature", "clean"].into_iter().collect(),
            "все четыре режима достижимы"
        );
    }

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

    /// Ведущий эмодзи рецепта срезается, обычный заголовок — без изменений.
    #[test]
    fn clean_title_strips_leading_emoji() {
        assert_eq!(
            clean_title("📷 Фото — FLUX.2 klein 4B"),
            "Фото — FLUX.2 klein 4B"
        );
        assert_eq!(clean_title("✏️ Изменить фото"), "Изменить фото");
        assert_eq!(clean_title("Обычный заголовок"), "Обычный заголовок");
        assert_eq!(clean_title("3D-предмет"), "3D-предмет");
    }

    /// Ридаут часов — формат HH:MM:SS.
    #[test]
    fn local_time_is_hms() {
        let value = local_time_hms();
        assert_eq!(value.len(), 8, "{value}");
        assert_eq!(&value[2..3], ":");
        assert_eq!(&value[5..6], ":");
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
