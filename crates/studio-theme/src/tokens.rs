//! Токены темы — зеркало `theme/pixel.json` (единственный источник правды).
//!
//! Схема — `RUST-STUDIO-ПРОМПТ.md` C.5, строки 557–590; правила —
//! `<design_system>` §1 (строки 173–185) и бриф «Котик» (`Котик.txt`).
//! Каждое число снабжено якорем `файл:строка`. Рассинхрон зеркала с
//! `pixel.json` ловит тест `pixel_json_*` (структурная сверка через
//! `crate::minijson` — только для тестов).
//!
//! HEX в этом крейте разрешён (`crates/studio-theme/AGENTS.md`); в
//! `crates/studio-ui` запрещён (verify hex-gate).

use crate::color::Color;

// ---------------------------------------------------------------------------
// Тема и палитры
// ---------------------------------------------------------------------------

/// Версия схемы `pixel.json` (`RUST-STUDIO-ПРОМПТ.md:560`, `"version": 2`).
pub const SCHEMA_VERSION: u32 = 2;

/// Тема. По умолчанию — тёмная (`RUST-STUDIO-ПРОМПТ.md:560`
/// `"theme_default": "dark"`; `<design_system>` §1, строка 175:
/// «Тема по умолчанию — тёмная… светлая равноправна»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Theme {
    /// «tessl»: почти-чёрный нейтрал `#0a0a0c/#131316/#1a1a1e` +
    /// rust-акцент `#f5531d` (дизайн `docs/reviews/design-v6` v4.3, DESIGN.md
    /// «Палитра»: только пара владельца).
    #[default]
    Dark,
    /// Светлая пара той же витрины: `#f4f2ef/#eae7e2/#ffffff`, rust темнее
    /// `#bd3a06` (AA на бумаге; v6 DESIGN.md Colors).
    Light,
}

/// Тема по умолчанию (тёмная) — `RUST-STUDIO-ПРОМПТ.md:560`, `:175`.
pub const THEME_DEFAULT: Theme = Theme::Dark;

/// Палитра: роли из `pixel.json palettes.*` + акцент темы (v6: шесть
/// нейтральных ролей + `line_strong`; акцент — per-theme поля ниже).
///
/// Палитра следует за состоянием: вся страница (фон, текст, линии)
/// меняет цвет с переключателем (`<design_system>` §3, строка 46 брифа
/// «Котик»; `Котик.txt:1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Palette {
    /// Фон страницы (`pixel.json palettes.*.bg`).
    pub bg: Color,
    /// Второй слой фона (`pixel.json palettes.*.bg2`).
    pub bg2: Color,
    /// Поверхность карточек/панелей (`pixel.json palettes.*.surface`).
    pub surface: Color,
    /// Основной текст (`pixel.json palettes.*.text`).
    pub text: Color,
    /// Приглушённый текст (`pixel.json palettes.*.muted`).
    pub muted: Color,
    /// Линии/границы (`pixel.json palettes.*.line`).
    pub line: Color,
    /// Сильные линии — границы поверх `surface` (v6 `--c-line-strong`:
    /// dark `#6a6a76` 3.25 ≥ 3 на surface; light = `line`).
    pub line_strong: Color,
    /// Акцент темы (v6: dark rust `#f5531d`, light `#bd3a06`) —
    /// `pixel.json accent.primary` per-theme.
    pub accent: Color,
    /// Тень акцента для дизер-прогресса (`pixel.json accent.deep`).
    pub accent_deep: Color,
    /// Текст на акцентной заливке (`pixel.json accent.on_accent`;
    /// dark = `bg`, light = `surface`).
    pub on_accent: Color,
}

impl Palette {
    /// Тёмная палитра «tessl» — v6 `styles.css :root`.
    pub const DARK: Self = Self {
        bg: Color::rgb(0x0a, 0x0a, 0x0c),
        bg2: Color::rgb(0x13, 0x13, 0x16),
        surface: Color::rgb(0x1a, 0x1a, 0x1e),
        text: Color::rgb(0xf2, 0xf2, 0xef),
        muted: Color::rgb(0x96, 0x96, 0x9e),
        line: Color::rgb(0x65, 0x65, 0x70),
        line_strong: Color::rgb(0x6a, 0x6a, 0x76),
        accent: Color::rgb(0xf5, 0x53, 0x1d),
        accent_deep: Color::rgb(0xc1, 0x3e, 0x12),
        on_accent: Color::rgb(0x0a, 0x0a, 0x0c),
    };

    /// Светлая палитра — v6 `[data-theme=light]`.
    pub const LIGHT: Self = Self {
        bg: Color::rgb(0xf4, 0xf2, 0xef),
        bg2: Color::rgb(0xea, 0xe7, 0xe2),
        surface: Color::rgb(0xff, 0xff, 0xff),
        text: Color::rgb(0x1d, 0x1d, 0x22),
        muted: Color::rgb(0x67, 0x67, 0x6f),
        line: Color::rgb(0x83, 0x7f, 0x78),
        line_strong: Color::rgb(0x83, 0x7f, 0x78),
        accent: Color::rgb(0xbd, 0x3a, 0x06),
        accent_deep: Color::rgb(0x8a, 0x2c, 0x05),
        on_accent: Color::rgb(0xff, 0xff, 0xff),
    };

    /// Палитра темы (`RUST-STUDIO-ПРОМПТ.md:175`: тёмная по умолчанию).
    #[must_use]
    pub const fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self::DARK,
            Theme::Light => Self::LIGHT,
        }
    }

    /// Цвет по имени роли (`bg`/`bg2`/`surface`/`text`/`muted`/`line`/
    /// `line_strong`/`accent`/`accent_deep`/`on_accent`);
    /// `None` — имя вне палитры.
    #[must_use]
    pub fn role(&self, name: &str) -> Option<Color> {
        match name {
            "bg" => Some(self.bg),
            "bg2" => Some(self.bg2),
            "surface" => Some(self.surface),
            "text" => Some(self.text),
            "muted" => Some(self.muted),
            "line" => Some(self.line),
            "line_strong" => Some(self.line_strong),
            "accent" => Some(self.accent),
            "accent_deep" => Some(self.accent_deep),
            "on_accent" => Some(self.on_accent),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Статусы очереди/задач
// ---------------------------------------------------------------------------

/// Статус очереди/задачи — `pixel.json status` (`RUST-STUDIO-ПРОМПТ.md:565–571`;
/// `<design_system>` §1, строка 176).
///
/// Один цвет = один смысл
/// (`docs/DESIGN.md` правило 3 текущей студии); статус передаётся иконкой +
/// цветом + текстом, не только цветом (`RUST-STUDIO-ПРОМПТ.md:176`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Status {
    /// Ожидание — нейтральный (`RUST-STUDIO-ПРОМПТ.md:176`, `:566`).
    Pending,
    /// Генерация — акцент + дизер-анимация (`RUST-STUDIO-ПРОМПТ.md:176`, `:567`).
    Generating,
    /// Успех (`RUST-STUDIO-ПРОМПТ.md:568`).
    Ok,
    /// Ошибка (`RUST-STUDIO-ПРОМПТ.md:569`).
    Err,
    /// Отменено — нейтральный приглушённый (`RUST-STUDIO-ПРОМПТ.md:176`, `:570`).
    Cancelled,
}

impl Status {
    /// Все статусы в порядке `pixel.json status` (`RUST-STUDIO-ПРОМПТ.md:565–571`).
    pub const ALL: [Self; 5] = [
        Self::Pending,
        Self::Generating,
        Self::Ok,
        Self::Err,
        Self::Cancelled,
    ];

    /// Ключ как в `pixel.json` (`pending`/`generating`/`ok`/`err`/`cancelled`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Generating => "generating",
            Self::Ok => "ok",
            Self::Err => "err",
            Self::Cancelled => "cancelled",
        }
    }

    /// Цвет статуса в теме (`RUST-STUDIO-ПРОМПТ.md:565–570`):
    /// pending/cancelled → `muted` палитры; generating → `accent.primary`;
    /// ok/err — свои hex по темам (`:568–569`).
    #[must_use]
    pub const fn color(self, theme: Theme) -> Color {
        let palette = Palette::for_theme(theme);
        match self {
            Self::Pending | Self::Cancelled => palette.muted,
            Self::Generating => palette.accent,
            Self::Ok => match theme {
                Theme::Dark => Color::rgb(0x4f, 0xbf, 0x6e), // pixel.json status.ok.dark (v6)
                Theme::Light => Color::rgb(0x16, 0x6f, 0x2c), // pixel.json status.ok.light (v6)
            },
            Self::Err => match theme {
                Theme::Dark => Color::rgb(0xef, 0x53, 0x50), // pixel.json status.err.dark (v6)
                Theme::Light => Color::rgb(0xc5, 0x22, 0x1f), // pixel.json status.err.light (v6)
            },
        }
    }

    /// Дизер-анимация статуса: только `generating`
    /// (`pixel.json status.generating.dither: true`, `RUST-STUDIO-ПРОМПТ.md:567`;
    /// `<design_system>` §1, строка 176 «генерация — акцент + дизер-анимация»).
    #[must_use]
    pub const fn dither(self) -> bool {
        matches!(self, Self::Generating)
    }
}

// ---------------------------------------------------------------------------
// Акценты
// ---------------------------------------------------------------------------

/// Decor-акценты из комнаты «Котика» — `pixel.json accent.decor`
/// (`RUST-STUDIO-ПРОМПТ.md:574`).
///
/// Только декор в иллюстрациях, на экран
/// по одному акценту (`RUST-STUDIO-ПРОМПТ.md:177`, `:588`: decor-акценты
/// гейт контраста не проходят).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecorAccents {
    /// butter-yellow (`RUST-STUDIO-ПРОМПТ.md:574`; `Котик.txt:15`).
    pub butter_yellow: Color,
    /// cream-shade — оттенок кота светлой масти (v6 `--d-cream-shade`).
    pub cream_shade: Color,
    /// teal (`RUST-STUDIO-ПРОМПТ.md:574`; `Котик.txt:15`).
    pub teal: Color,
    /// mint (`RUST-STUDIO-ПРОМПТ.md:574`; `Котик.txt:18`).
    pub mint: Color,
    /// indigo (`RUST-STUDIO-ПРОМПТ.md:574`).
    pub indigo: Color,
}

/// Акценты: главный один — rust (`RUST-STUDIO-ПРОМПТ.md:177`; значение —
/// v6: dark `#f5531d`, light `#bd3a06`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Accent {
    /// Главный акцент темы — `pixel.json accent.primary` per-theme;
    /// «Главный акцент — один; остальные — только декор»
    /// (`RUST-STUDIO-ПРОМПТ.md:177`).
    pub primary: Color,
    /// Тень акцента (`pixel.json accent.deep`) — дизер-прогресс v6.
    pub deep: Color,
    /// Текст на акцентной заливке (`pixel.json accent.on_accent`).
    pub on_accent: Color,
    /// Decor-палитра — только иллюстрации (`RUST-STUDIO-ПРОМПТ.md:574`).
    pub decor: DecorAccents,
}

impl Accent {
    /// Акцент темы: `primary/deep/on_accent` из палитры темы, декор общий.
    #[must_use]
    pub const fn for_theme(theme: Theme) -> Self {
        let palette = Palette::for_theme(theme);
        Self {
            primary: palette.accent,
            deep: palette.accent_deep,
            on_accent: palette.on_accent,
            decor: ACCENT_DECOR,
        }
    }
}

/// Decor-значения — `pixel.json accent.decor` (общие для тем).
pub const ACCENT_DECOR: DecorAccents = DecorAccents {
    butter_yellow: Color::rgb(0xf2, 0xd1, 0x6c),
    cream_shade: Color::rgb(0xe2, 0xbd, 0x58),
    teal: Color::rgb(0x2a, 0x9d, 0x8f),
    mint: Color::rgb(0x94, 0xd2, 0xbd),
    indigo: Color::rgb(0x5e, 0x60, 0xce),
};

/// Значения акцентов — `pixel.json accent` (тёмная тема; для светлой —
/// [`Accent::for_theme`]).
pub const ACCENT: Accent = Accent {
    primary: Color::rgb(0xf5, 0x53, 0x1d),
    deep: Color::rgb(0xc1, 0x3e, 0x12),
    on_accent: Color::rgb(0x0a, 0x0a, 0x0c),
    decor: ACCENT_DECOR,
};

/// Реестр всех легальных цветов токенов.
///
/// (26 = палитры 9+8 с акцентами тем,
/// статусы ok/err 2+2, decor 5; `on_accent` = `bg` dark / `surface` light и
/// `line_strong` light = `line` light — уже в реестре, дубли не заводим). Гейт «в resolved-стилях нет выдуманных
/// цветов»: phase 6 ui-qa сверяет вычисленные стили vs токены
/// (`RUST-STUDIO-ПРОМПТ.md:223`). pending/cancelled резолвятся в `muted`,
/// generating — в акцент темы (`RUST-STUDIO-ПРОМПТ.md:566`, `:567`, `:570`).
/// Decor-акценты легальны как цвета, но гейт контраста по ним не проходит
/// (`RUST-STUDIO-ПРОМПТ.md:588`).
pub const LEGAL_TOKEN_COLORS: [Color; 26] = [
    // Палитра dark — pixel.json palettes.dark + accent (v6 tessl+rust).
    Palette::DARK.bg,
    Palette::DARK.bg2,
    Palette::DARK.surface,
    Palette::DARK.text,
    Palette::DARK.muted,
    Palette::DARK.line,
    Palette::DARK.line_strong,
    Palette::DARK.accent,
    Palette::DARK.accent_deep,
    // Палитра light — pixel.json palettes.light + accent (v6).
    Palette::LIGHT.bg,
    Palette::LIGHT.bg2,
    Palette::LIGHT.surface,
    Palette::LIGHT.text,
    Palette::LIGHT.muted,
    Palette::LIGHT.line, // = line_strong light в v6 (дубль не заводим)
    Palette::LIGHT.accent,
    Palette::LIGHT.accent_deep,
    // Статусы ok/err — pixel.json status (v6).
    Color::rgb(0x4f, 0xbf, 0x6e), // ok.dark
    Color::rgb(0x16, 0x6f, 0x2c), // ok.light
    Color::rgb(0xef, 0x53, 0x50), // err.dark
    Color::rgb(0xc5, 0x22, 0x1f), // err.light
    // Decor — pixel.json accent.decor (v6: + cream-shade).
    ACCENT.decor.butter_yellow,
    ACCENT.decor.cream_shade,
    ACCENT.decor.teal,
    ACCENT.decor.mint,
    ACCENT.decor.indigo,
];

/// Цвет легален, если входит в реестр `LEGAL_TOKEN_COLORS` (гейт «в
/// resolved-стилях нет выдуманных цветов»; phase 6 ui-qa: вычисленные стили
/// vs токены, `RUST-STUDIO-ПРОМПТ.md:223`).
#[must_use]
pub fn legal_check(color: Color) -> bool {
    LEGAL_TOKEN_COLORS.contains(&color)
}

// ---------------------------------------------------------------------------
// Отступы, границы, тени
// ---------------------------------------------------------------------------

/// Сетка пикселя: 2 px (`RUST-STUDIO-ПРОМПТ.md:178`, `:577`
/// `spacing.grid_px`).
pub const SPACING_GRID_PX: u16 = 2;

/// Шаг отступов: 2/4/8/12/16/24/32 — «шаблоны отступов» владельца
/// (`RUST-STUDIO-ПРОМПТ.md:178`, `:577` `spacing.steps_px`; 32 — край региона,
/// `docs/UIX.md` §3).
pub const SPACING_STEPS_PX: [u16; 7] = [2, 4, 8, 12, 16, 24, 32];

/// Обводка спрайтов/блоков: 1 px (`RUST-STUDIO-ПРОМПТ.md:179`, `:578`
/// `border.outline_px`; `Котик.txt:14` — automatic 1-px outline).
pub const OUTLINE_PX: u8 = 1;

/// Масштаб интерфейса из `pixel.json ui_scale_percent`, отдельно от DPI монитора.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum UiScale {
    #[default]
    P100 = 100,
    P125 = 125,
    P150 = 150,
}

impl UiScale {
    pub const ALL: [Self; 3] = [Self::P100, Self::P125, Self::P150];

    /// База 1 rem — шаг 16 из `spacing.steps_px`, в логических пикселях.
    #[must_use]
    pub fn rem_px(self) -> f64 {
        f64::from(SPACING_STEPS_PX[4]) * f64::from(self as u8) / 100.0
    }
}

/// Радиусы D1 из `pixel.json border`. Для pill и circle нужны размеры элемента.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    Xs,
    Sm,
    Md,
    Lg,
    Pill,
    Circle,
}

impl Radius {
    const PILL_PX: u16 = 999;
    const CIRCLE_RATIO: f64 = 0.5;

    #[must_use]
    pub const fn rem(self) -> Option<f64> {
        match self {
            Self::Xs => Some(0.125),
            Self::Sm => Some(0.25),
            Self::Md => Some(0.5),
            Self::Lg => Some(0.75),
            Self::Pill | Self::Circle => None,
        }
    }

    /// Радиус в физических пикселях после применения UI-масштаба и DPI.
    /// Короткая сторона уже измерена в физических пикселях. На нечётной
    /// стороне выбираем целый радиус, который помещается в элемент.
    /// Невалидный коэффициент DPI даёт `None`.
    #[must_use]
    pub fn device_px(self, ui: UiScale, dpi: f64, short_side_px: u32) -> Option<u32> {
        if !dpi.is_finite() || dpi <= 0.0 {
            return None;
        }
        let radius = match self {
            Self::Pill => f64::from(Self::PILL_PX) * dpi,
            Self::Circle => f64::from(short_side_px) * Self::CIRCLE_RATIO,
            _ => self.rem()? * ui.rem_px() * dpi,
        };
        // D1: 2,5 → 2. Округление один раз, уже после DPI.
        let px = radius.round_ties_even().min(f64::from(short_side_px / 2));
        // Оба множителя положительны, сверху ограничено половиной u32.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Some(px as u32)
    }
}

/// Внутренняя тень по верхней границе (bezel переключателя «Котика») —
/// `RUST-STUDIO-ПРОМПТ.md:180`, `:579` `shadow.inner_top: true`;
/// `Котик.txt:3` — slight inner shadow along the top of the track.
pub const SHADOW_INNER_TOP: bool = true;

/// Тени — только на всплывающих слоях — `RUST-STUDIO-ПРОМПТ.md:180`, `:579`
/// `shadow.apply_to: "popup_only"`.
///
/// `docs/DESIGN.md` правило 6 текущей
/// студии (тень только у всплывающих слоёв: просмотр, лайтбокс, тост).
pub const SHADOW_POPUP_ONLY: bool = true;

// ---------------------------------------------------------------------------
// Типографика
// ---------------------------------------------------------------------------

/// Гарнитура везде: Fira Code (asset, OFL-1.1) — `RUST-STUDIO-ПРОМПТ.md:36`,
/// `:165`, `:181`, `:580` `type.family`; правило владельца (строка 36).
pub const FONT_FAMILY: &str = "Fira Code";

/// Шкала кеглей: 10/12/14/16/20/24/32 px — `RUST-STUDIO-ПРОМПТ.md:181`, `:580`
/// `type.scale_px`; ступени зафиксированы в токенах и проверяются тестом.
pub const TYPE_SCALE_PX: [u16; 7] = [10, 12, 14, 16, 20, 24, 32];

/// Интерлайн: диапазон 1.0–1.5 — `RUST-STUDIO-ПРОМПТ.md:181`, `:580`
/// `type.line_height: [1.0, 1.5]`.
pub const LINE_HEIGHT_MIN: f32 = 1.0;
pub const LINE_HEIGHT_MAX: f32 = 1.5;

/// Цифры и ридауты — tabular-nums — `RUST-STUDIO-ПРОМПТ.md:181`, `:580`
/// `type.numerals`; `docs/DESIGN.md` правило 4 текущей студии.
pub const NUMERALS_TABULAR: bool = true;

// ---------------------------------------------------------------------------
// Фокус, курсоры, скроллбар, disabled
// ---------------------------------------------------------------------------

/// Фокус-ринг: 2 px акцентом темы — `RUST-STUDIO-ПРОМПТ.md:182`, `:581`
/// `focus.ring_px`; цвет — `Palette::accent` темы (`:581` `focus.color`).
pub const FOCUS_RING_PX: u8 = 2;

/// Смещение фокус-ринга: 2 px — `RUST-STUDIO-ПРОМПТ.md:182`, `:581`
/// `focus.offset_px`.
pub const FOCUS_OFFSET_PX: u8 = 2;

/// Курсоры: default / pointer / text / grab (drag) — `RUST-STUDIO-ПРОМПТ.md:183`,
/// `:582` `cursor`; дефолтные стили gpui-kit запрещены (`:184`, анти-слоп `:220`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    Grab,
}

impl Cursor {
    /// Все курсоры в порядке `pixel.json cursor` (`RUST-STUDIO-ПРОМПТ.md:582`).
    pub const ALL: [Self; 4] = [Self::Default, Self::Pointer, Self::Text, Self::Grab];

    /// Имя курсора как в `pixel.json` (`default`/`pointer`/`text`/`grab`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Pointer => "pointer",
            Self::Text => "text",
            Self::Grab => "grab",
        }
    }
}

/// Трек пиксельного скроллбара: 8 px — `RUST-STUDIO-ПРОМПТ.md:184`, `:583`
/// `scrollbar.track_px`.
pub const SCROLLBAR_TRACK_PX: u16 = 8;

/// Ползунок квадратный с 1-px обводкой — `RUST-STUDIO-ПРОМПТ.md:184`, `:583`
/// `scrollbar.thumb: "square"`, `scrollbar.outline_px: 1`.
pub const SCROLLBAR_THUMB_SQUARE: bool = true;
pub const SCROLLBAR_OUTLINE_PX: u8 = 1;

/// Дефолтный стиль gpui-kit (фокус/курсор/скроллбар) запрещён —
/// `RUST-STUDIO-ПРОМПТ.md:184`, `:583` `scrollbar.stock_gpui_kit: false`;
/// `crates/studio-ui/AGENTS.md`.
pub const SCROLLBAR_STOCK_GPUI_KIT: bool = false;

/// Disabled: содержимое 50% прозрачности — `RUST-STUDIO-ПРОМПТ.md:185`, `:584`
/// `disabled.opacity: 0.5`.
pub const DISABLED_OPACITY: f32 = 0.5;

/// Disabled: без акцента (`RUST-STUDIO-ПРОМПТ.md:185`, `:584`
/// `disabled.accent: false`).
pub const DISABLED_NO_ACCENT: bool = true;

/// Disabled: без hover (`RUST-STUDIO-ПРОМПТ.md:185`, `:584`
/// `disabled.hover: false`).
pub const DISABLED_NO_HOVER: bool = true;

/// Подложка модальных слоёв (палитра, просмотрщик): `palette.bg` с этой
/// непрозрачностью (v6 `.cmdk-back`/`.dlg-back`, P0 UI-аудита).
///
/// Значение точно представимо в f32/f64 (5/8) — сверка с `pixel.json` при EPS 1e-9.
pub const SCRIM_OPACITY: f32 = 0.625;

// ---------------------------------------------------------------------------
// Дизер
// ---------------------------------------------------------------------------

/// Паттерн дизера: bayer4x4 — `RUST-STUDIO-ПРОМПТ.md:576`
/// `dither.pattern`; `<design_system>` §3, строка 193: «Дизер —
/// предрассчитанные паттерны/спрайты, не шейдер».
pub const DITHER_PATTERN: &str = "bayer4x4";

/// Где используется дизер — `RUST-STUDIO-ПРОМПТ.md:576`
/// `dither.use: ["progress", "skeleton", "generating"]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DitherUse {
    /// Пиксельный прогресс-бар: заполнение дизером 4×4 Bayer
    /// (`RUST-STUDIO-ПРОМПТ.md:188`).
    Progress,
    /// Скелетон-загрузка: дизер 4×4 вместо спиннера
    /// (`RUST-STUDIO-ПРОМПТ.md:188`).
    Skeleton,
    /// Генерация: дизер-анимация статуса (`RUST-STUDIO-ПРОМПТ.md:176`, `:567`).
    Generating,
}

impl DitherUse {
    /// Все места применения дизера в порядке `pixel.json dither.use`.
    pub const ALL: [Self; 3] = [Self::Progress, Self::Skeleton, Self::Generating];

    /// Ключ как в `pixel.json` (`progress`/`skeleton`/`generating`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Progress => "progress",
            Self::Skeleton => "skeleton",
            Self::Generating => "generating",
        }
    }
}

// ---------------------------------------------------------------------------
// Контраст (пороги WCAG)
// ---------------------------------------------------------------------------

/// Порог контраста для текста: ≥ 4.5 — `RUST-STUDIO-ПРОМПТ.md:586`
/// `contrast.text_min`; `<design_system>` §1, строка 175; `docs/DESIGN.md`
/// правило 10 текущей студии (контраст AA).
pub const CONTRAST_TEXT_MIN: f64 = 4.5;

/// Порог контраста для границ/крупного/фокуса: ≥ 3 — `RUST-STUDIO-ПРОМПТ.md:586`
/// `contrast.border_and_focus_min`; `<design_system>` §1, строка 175.
pub const CONTRAST_BORDER_FOCUS_MIN: f64 = 3.0;

/// Пара контраста вида `левая/правая` из `contrast.pairs`
/// (`RUST-STUDIO-ПРОМПТ.md:587`). Разрешение пар в цвет —
/// `crate::contrast::resolve_pair`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContrastPair<'a> {
    /// Исходная строка (`text/bg`).
    pub raw: &'a str,
    /// Левая половина: роль fg (`text`/`muted`/`line`/`accent`/`ok`/`err`).
    pub left: &'a str,
    /// Правая половина: фон (`bg`/`surface`).
    pub right: &'a str,
}

impl<'a> ContrastPair<'a> {
    /// Разбор `левая/правая`; `None` — нет разделителя или пустая половина.
    /// Смысл половин не проверяется здесь — неизвестная роль отсечётся
    /// при резолве (`crate::contrast::resolve_pair`).
    #[must_use]
    pub fn parse(raw: &'a str) -> Option<Self> {
        let (left, right) = raw.split_once('/')?;
        if left.is_empty() || right.is_empty() {
            return None;
        }
        Some(Self { raw, left, right })
    }
}

/// Пары, проверяемые тестом, — `RUST-STUDIO-ПРОМПТ.md:587`
/// `contrast.pairs` + v6 `line-strong/*` (12 пар; × 2 темы = 24 проверки).
///
/// Статусные пары резолвятся per-theme; decor-акценты гейт не проходят
/// (`:588`).
pub const CONTRAST_PAIRS: [&str; 12] = [
    "text/bg",
    "text/surface",
    "muted/bg",
    "muted/surface",
    "line/bg",
    "line/surface",
    "line-strong/surface",
    "line-strong/bg",
    "accent/bg",
    "accent/surface",
    "ok/surface",
    "err/surface",
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Точность сравнения float-токенов с JSON.
    const EPS: f64 = 1e-9;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < EPS
    }

    // -------------------------------------------------------------------------
    // Числовые токены (шкалы — только из спецификации)
    // -------------------------------------------------------------------------

    #[test]
    fn spacing_grid_and_steps() {
        // RUST-STUDIO-ПРОМПТ.md:178, :577 — «сетка 2 px, шаг 2/4/8/12/16/24».
        assert_eq!(SPACING_GRID_PX, 2);
        assert_eq!(SPACING_STEPS_PX, [2, 4, 8, 12, 16, 24, 32]);
    }

    #[test]
    fn border_and_outline() {
        // D1 меняет геометрию углов, сохраняя обводку 1 px.
        assert_eq!(OUTLINE_PX, 1);
        for (ui, sizes) in
            UiScale::ALL
                .into_iter()
                .zip([[2, 4, 8, 12], [2, 5, 10, 15], [3, 6, 12, 18]])
        {
            for (radius, size) in [Radius::Xs, Radius::Sm, Radius::Md, Radius::Lg]
                .into_iter()
                .zip(sizes)
            {
                assert_eq!(radius.device_px(ui, 1.0, 100), Some(size));
            }
        }
        assert_eq!(Radius::Xs.device_px(UiScale::P125, 2.0, 40), Some(5));
        assert_eq!(Radius::Md.device_px(UiScale::P125, 1.5, 40), Some(15));
        assert_eq!(Radius::Circle.device_px(UiScale::P150, 2.0, 25), Some(12));
        assert_eq!(Radius::Pill.device_px(UiScale::P150, 1.0, 3000), Some(999));
        assert_eq!(Radius::Lg.device_px(UiScale::P150, 1.0, 0), Some(0));
        for dpi in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Radius::Md.device_px(UiScale::P100, dpi, 40), None);
        }
        const { assert!(SHADOW_INNER_TOP) };
        const { assert!(SHADOW_POPUP_ONLY) };
    }

    #[test]
    fn type_scale_and_family() {
        // RUST-STUDIO-ПРОМПТ.md:181, :580 — Fira Code; шкала 10/12/14/16/20/24/32.
        assert_eq!(FONT_FAMILY, "Fira Code");
        assert_eq!(TYPE_SCALE_PX, [10, 12, 14, 16, 20, 24, 32]);
        assert!(near(f64::from(LINE_HEIGHT_MIN), 1.0));
        assert!(near(f64::from(LINE_HEIGHT_MAX), 1.5));
        const { assert!(NUMERALS_TABULAR) };
    }

    #[test]
    fn focus_cursor_scrollbar_disabled() {
        // RUST-STUDIO-ПРОМПТ.md:182–185, :581–584.
        assert_eq!(FOCUS_RING_PX, 2);
        assert_eq!(FOCUS_OFFSET_PX, 2);
        assert_eq!(Cursor::ALL.len(), 4);
        assert_eq!(
            Cursor::ALL.map(Cursor::as_str),
            ["default", "pointer", "text", "grab"]
        );
        assert_eq!(SCROLLBAR_TRACK_PX, 8);
        const { assert!(SCROLLBAR_THUMB_SQUARE) };
        assert_eq!(SCROLLBAR_OUTLINE_PX, 1);
        const { assert!(!SCROLLBAR_STOCK_GPUI_KIT) };
        assert!(near(f64::from(DISABLED_OPACITY), 0.5));
        const { assert!(DISABLED_NO_ACCENT) };
        const { assert!(DISABLED_NO_HOVER) };
    }

    // -------------------------------------------------------------------------
    // Палитры, статусы, акценты
    // -------------------------------------------------------------------------

    #[test]
    fn palette_hex_values() {
        // v6 tessl+rust (pixel.json palettes; DESIGN.md «Палитра»).
        assert_eq!(Palette::DARK.bg.to_hex(), "#0a0a0c");
        assert_eq!(Palette::DARK.bg2.to_hex(), "#131316");
        assert_eq!(Palette::DARK.surface.to_hex(), "#1a1a1e");
        assert_eq!(Palette::DARK.text.to_hex(), "#f2f2ef");
        assert_eq!(Palette::DARK.muted.to_hex(), "#96969e");
        assert_eq!(Palette::DARK.line.to_hex(), "#656570");
        assert_eq!(Palette::DARK.line_strong.to_hex(), "#6a6a76");
        assert_eq!(Palette::LIGHT.bg.to_hex(), "#f4f2ef");
        assert_eq!(Palette::LIGHT.bg2.to_hex(), "#eae7e2");
        assert_eq!(Palette::LIGHT.surface.to_hex(), "#ffffff");
        assert_eq!(Palette::LIGHT.text.to_hex(), "#1d1d22");
        assert_eq!(Palette::LIGHT.muted.to_hex(), "#67676f");
        assert_eq!(Palette::LIGHT.line.to_hex(), "#837f78");
        assert_eq!(Palette::LIGHT.line_strong.to_hex(), "#837f78");
    }

    #[test]
    fn default_theme_is_dark() {
        // RUST-STUDIO-ПРОМПТ.md:560, :175 — тема по умолчанию тёмная.
        assert_eq!(THEME_DEFAULT, Theme::Dark);
        assert_eq!(Theme::default(), Theme::Dark);
    }

    #[test]
    fn status_colors_per_theme() {
        // RUST-STUDIO-ПРОМПТ.md:565–570 (pixel.json status).
        for theme in [Theme::Dark, Theme::Light] {
            let palette = Palette::for_theme(theme);
            assert_eq!(Status::Pending.color(theme), palette.muted);
            assert_eq!(Status::Cancelled.color(theme), palette.muted);
            assert_eq!(Status::Generating.color(theme), palette.accent);
        }
        assert_eq!(Status::Ok.color(Theme::Dark).to_hex(), "#4fbf6e");
        assert_eq!(Status::Ok.color(Theme::Light).to_hex(), "#166f2c");
        assert_eq!(Status::Err.color(Theme::Dark).to_hex(), "#ef5350");
        assert_eq!(Status::Err.color(Theme::Light).to_hex(), "#c5221f");
    }

    #[test]
    fn dither_only_on_generating() {
        // RUST-STUDIO-ПРОМПТ.md:567 — dither: true только у generating.
        assert!(Status::Generating.dither());
        for status in Status::ALL {
            assert_eq!(status.dither(), status == Status::Generating);
        }
        assert_eq!(
            DitherUse::ALL.map(DitherUse::as_str),
            ["progress", "skeleton", "generating"]
        );
        assert_eq!(DITHER_PATTERN, "bayer4x4");
    }

    #[test]
    fn accent_values() {
        // v6 rust per-theme (pixel.json accent): dark — канон ACCENT.
        assert_eq!(ACCENT.primary.to_hex(), "#f5531d");
        assert_eq!(ACCENT.deep.to_hex(), "#c13e12");
        assert_eq!(ACCENT.on_accent.to_hex(), "#0a0a0c");
        let light = Accent::for_theme(Theme::Light);
        assert_eq!(light.primary.to_hex(), "#bd3a06");
        assert_eq!(light.deep.to_hex(), "#8a2c05");
        assert_eq!(light.on_accent.to_hex(), "#ffffff");
        assert_eq!(Accent::for_theme(Theme::Dark), ACCENT);
        assert_eq!(ACCENT.decor.butter_yellow.to_hex(), "#f2d16c");
        assert_eq!(ACCENT.decor.cream_shade.to_hex(), "#e2bd58");
        assert_eq!(ACCENT.decor.teal.to_hex(), "#2a9d8f");
        assert_eq!(ACCENT.decor.mint.to_hex(), "#94d2bd");
        assert_eq!(ACCENT.decor.indigo.to_hex(), "#5e60ce");
    }

    #[test]
    fn palette_role_lookup() {
        let dark = Palette::DARK;
        assert_eq!(dark.role("bg"), Some(Palette::DARK.bg));
        assert_eq!(dark.role("line"), Some(Palette::DARK.line));
        assert_eq!(dark.role("line_strong"), Some(Palette::DARK.line_strong));
        assert_eq!(dark.role("accent"), Some(Palette::DARK.accent));
        assert_eq!(dark.role("nope"), None);
    }

    // -------------------------------------------------------------------------
    // Сверка зеркала с theme/pixel.json (структурная, через minijson)
    // -------------------------------------------------------------------------

    const PIXEL_JSON: &str = include_str!("../theme/pixel.json");

    fn pixel_json() -> crate::minijson::Value {
        crate::minijson::parse(PIXEL_JSON).expect("pixel.json валиден — иначе сборка теста красна")
    }

    fn json_hex(json: &crate::minijson::Value, path: &[&str]) -> Color {
        Color::from_hex(
            json.path(path)
                .and_then(|v| v.as_str())
                .expect("hex в pixel.json"),
        )
        .expect("валидный #rrggbb в pixel.json")
    }

    #[test]
    fn pixel_json_version_and_default() {
        let json = pixel_json();
        // RUST-STUDIO-ПРОМПТ.md:560.
        assert_eq!(
            json.path(&["version"])
                .and_then(super::super::minijson::Value::as_f64),
            Some(f64::from(SCHEMA_VERSION))
        );
        assert_eq!(
            json.path(&["theme_default"]).and_then(|v| v.as_str()),
            Some("dark")
        );
    }

    #[test]
    fn pixel_json_palettes_match_tokens() {
        let json = pixel_json();
        for (theme, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
            let palette = Palette::for_theme(theme);
            let pal = json
                .path(&["palettes", name])
                .expect("палитра есть в pixel.json");
            let token_colors = [
                ("bg", palette.bg),
                ("bg2", palette.bg2),
                ("surface", palette.surface),
                ("text", palette.text),
                ("muted", palette.muted),
                ("line", palette.line),
                ("line_strong", palette.line_strong),
            ];
            for (role, color) in token_colors {
                let hex = pal
                    .get(role)
                    .and_then(|v| v.as_str())
                    .expect("роль есть в палитре");
                assert_eq!(
                    Color::from_hex(hex).expect("валидный #rrggbb в pixel.json"),
                    color,
                    "palettes.{name}.{role}"
                );
            }
        }
    }

    #[test]
    fn pixel_json_status_match_tokens() {
        let json = pixel_json();
        for status in Status::ALL {
            let key = status.as_str();
            // pending/cancelled → ссылка "muted"; generating → "accent.primary".
            for theme_name in ["dark", "light"] {
                let theme = match theme_name {
                    "dark" => Theme::Dark,
                    _ => Theme::Light,
                };
                let expected = match status {
                    Status::Pending | Status::Cancelled => "muted".to_owned(),
                    Status::Generating => "accent.primary".to_owned(),
                    _ => status.color(theme).to_hex(),
                };
                let path = ["status", key, theme_name];
                assert_eq!(
                    json.path(&path).and_then(|v| v.as_str()),
                    Some(expected.as_str())
                );
            }
        }
        assert_eq!(
            json.path(&["status", "generating", "dither"])
                .and_then(super::super::minijson::Value::as_bool),
            Some(Status::Generating.dither())
        );
    }

    #[test]
    fn pixel_json_accent_match_tokens() {
        let json = pixel_json();
        // v6: accent.primary/deep/on_accent — per-theme словари.
        for (theme_name, theme) in [("dark", Theme::Dark), ("light", Theme::Light)] {
            let accent = Accent::for_theme(theme);
            assert_eq!(
                json_hex(&json, &["accent", "primary", theme_name]),
                accent.primary,
                "accent.primary.{theme_name}"
            );
            assert_eq!(
                json_hex(&json, &["accent", "deep", theme_name]),
                accent.deep,
                "accent.deep.{theme_name}"
            );
            assert_eq!(
                json_hex(&json, &["accent", "on_accent", theme_name]),
                accent.on_accent,
                "accent.on_accent.{theme_name}"
            );
        }
        let decor = [
            ("butter-yellow", ACCENT.decor.butter_yellow),
            ("cream-shade", ACCENT.decor.cream_shade),
            ("teal", ACCENT.decor.teal),
            ("mint", ACCENT.decor.mint),
            ("indigo", ACCENT.decor.indigo),
        ];
        for (key, color) in decor {
            assert_eq!(
                json_hex(&json, &["accent", "decor", key]),
                color,
                "accent.decor.{key}"
            );
        }
    }

    #[test]
    #[allow(clippy::too_many_lines)] // сверка всех числовых токенов с pixel.json одним тестом.
    fn pixel_json_numeric_tokens_match() {
        let json = pixel_json();
        // spacing (:577)
        assert!(near(
            json.path(&["spacing", "grid_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("grid_px"),
            f64::from(SPACING_GRID_PX)
        ));
        let steps = json
            .path(&["spacing", "steps_px"])
            .and_then(|v| v.as_arr())
            .expect("steps_px");
        assert_eq!(steps.len(), SPACING_STEPS_PX.len());
        for (item, step) in steps.iter().zip(SPACING_STEPS_PX) {
            assert!(near(item.as_f64().expect("число в шагах"), f64::from(step)));
        }
        // border (:578)
        assert!(near(
            json.path(&["border", "outline_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("outline_px"),
            f64::from(OUTLINE_PX)
        ));
        let scales = json
            .path(&["ui_scale_percent"])
            .and_then(|v| v.as_arr())
            .expect("ui_scale_percent");
        assert_eq!(scales.len(), UiScale::ALL.len());
        for (value, ui) in scales.iter().zip(UiScale::ALL) {
            assert_eq!(value.as_f64(), Some(f64::from(ui as u8)));
        }
        for (key, radius) in [
            ("xs", Radius::Xs),
            ("sm", Radius::Sm),
            ("md", Radius::Md),
            ("lg", Radius::Lg),
        ] {
            assert_eq!(
                json.path(&["border", "radius_rem", key])
                    .and_then(super::super::minijson::Value::as_f64),
                radius.rem()
            );
        }
        assert_eq!(
            json.path(&["border", "pill_px"])
                .and_then(super::super::minijson::Value::as_f64),
            Some(f64::from(Radius::PILL_PX))
        );
        assert_eq!(
            json.path(&["border", "circle_ratio"])
                .and_then(super::super::minijson::Value::as_f64),
            Some(Radius::CIRCLE_RATIO)
        );
        // shadow (:579)
        assert_eq!(
            json.path(&["shadow", "outer"]).and_then(|v| v.as_str()),
            Some("soft")
        );
        assert_eq!(
            json.path(&["shadow", "inner_top"])
                .and_then(super::super::minijson::Value::as_bool),
            Some(SHADOW_INNER_TOP)
        );
        assert_eq!(
            json.path(&["shadow", "apply_to"]).and_then(|v| v.as_str()),
            Some("popup_only")
        );
        // focus (:581)
        assert!(near(
            json.path(&["focus", "ring_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("ring_px"),
            f64::from(FOCUS_RING_PX)
        ));
        assert!(near(
            json.path(&["focus", "offset_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("offset_px"),
            f64::from(FOCUS_OFFSET_PX)
        ));
        assert_eq!(
            json.path(&["focus", "color"]).and_then(|v| v.as_str()),
            Some("accent.primary")
        );
        // scrollbar (:583)
        assert!(near(
            json.path(&["scrollbar", "track_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("track_px"),
            f64::from(SCROLLBAR_TRACK_PX)
        ));
        assert_eq!(
            json.path(&["scrollbar", "thumb"]).and_then(|v| v.as_str()),
            Some("square")
        );
        assert!(near(
            json.path(&["scrollbar", "outline_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("sb outline"),
            f64::from(SCROLLBAR_OUTLINE_PX)
        ));
        assert_eq!(
            json.path(&["scrollbar", "stock_gpui_kit"])
                .and_then(super::super::minijson::Value::as_bool),
            Some(SCROLLBAR_STOCK_GPUI_KIT)
        );
        // disabled (:584)
        assert!(near(
            json.path(&["disabled", "opacity"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("opacity"),
            f64::from(DISABLED_OPACITY)
        ));
        assert_eq!(
            json.path(&["disabled", "accent"])
                .and_then(super::super::minijson::Value::as_bool),
            Some(!DISABLED_NO_ACCENT)
        );
        assert_eq!(
            json.path(&["disabled", "hover"])
                .and_then(super::super::minijson::Value::as_bool),
            Some(!DISABLED_NO_HOVER)
        );
        // scrim (подложка модальных слоёв)
        assert!(near(
            json.path(&["scrim", "opacity"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("scrim opacity"),
            f64::from(SCRIM_OPACITY)
        ));
        assert_eq!(
            json.path(&["scrim", "color"]).and_then(|v| v.as_str()),
            Some("bg")
        );
    }

    #[test]
    fn pixel_json_type_tokens_match() {
        let json = pixel_json();
        // type (:580)
        assert_eq!(
            json.path(&["type", "family"]).and_then(|v| v.as_str()),
            Some(FONT_FAMILY)
        );
        let scale = json
            .path(&["type", "scale_px"])
            .and_then(|v| v.as_arr())
            .expect("scale_px");
        assert_eq!(scale.len(), TYPE_SCALE_PX.len());
        for (item, step) in scale.iter().zip(TYPE_SCALE_PX) {
            assert!(near(item.as_f64().expect("число в шкале"), f64::from(step)));
        }
        let line_height = json
            .path(&["type", "line_height"])
            .and_then(|v| v.as_arr())
            .expect("line_height");
        assert_eq!(line_height.len(), 2);
        assert!(near(
            line_height[0].as_f64().expect("line_height min"),
            f64::from(LINE_HEIGHT_MIN)
        ));
        assert!(near(
            line_height[1].as_f64().expect("line_height max"),
            f64::from(LINE_HEIGHT_MAX)
        ));
        assert_eq!(
            json.path(&["type", "numerals"]).and_then(|v| v.as_str()),
            Some("tabular-nums")
        );
        // dither (:576)
        assert_eq!(
            json.path(&["dither", "pattern"]).and_then(|v| v.as_str()),
            Some(DITHER_PATTERN)
        );
        let use_list = json
            .path(&["dither", "use"])
            .and_then(|v| v.as_arr())
            .expect("dither.use");
        assert_eq!(use_list.len(), DitherUse::ALL.len());
        for (item, use_) in use_list.iter().zip(DitherUse::ALL) {
            assert_eq!(item.as_str(), Some(use_.as_str()));
        }
        // cursor (:582)
        for cursor in Cursor::ALL {
            assert_eq!(
                json.path(&["cursor", cursor.as_str()])
                    .and_then(|v| v.as_str()),
                Some(cursor.as_str())
            );
        }
    }

    #[test]
    fn pixel_json_prose_fields_present() {
        // NIT-1 (TODO 130): минипарсер не сверяет prose-поля; пустые
        // dither.impl/contrast.note молча теряли бы пояснения стиля.
        let json = pixel_json();
        for keys in [&["dither", "impl"][..], &["contrast", "note"][..]] {
            let v = json.path(keys).and_then(|v| v.as_str()).unwrap_or("");
            assert!(
                !v.trim().is_empty(),
                "pixel.json: {keys:?} пуст или отсутствует"
            );
        }
    }

    #[test]
    fn pixel_json_contrast_tokens_match() {
        let json = pixel_json();
        // contrast (:585–589)
        assert!(near(
            json.path(&["contrast", "text_min"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("text_min"),
            CONTRAST_TEXT_MIN
        ));
        assert!(near(
            json.path(&["contrast", "border_and_focus_min"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("border_min"),
            CONTRAST_BORDER_FOCUS_MIN
        ));
        let pairs = json
            .path(&["contrast", "pairs"])
            .and_then(|v| v.as_arr())
            .expect("pairs");
        assert_eq!(pairs.len(), CONTRAST_PAIRS.len());
        for (item, pair) in pairs.iter().zip(CONTRAST_PAIRS) {
            assert_eq!(item.as_str(), Some(pair));
        }
    }
}
