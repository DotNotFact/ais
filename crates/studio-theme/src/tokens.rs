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
    /// «dusk»: глубокий индиго → графит (`RUST-STUDIO-ПРОМПТ.md:175`, `:562`;
    /// `Котик.txt:1` — night dark dusk-indigo).
    #[default]
    Dark,
    /// «morning paper»: бледный лавандово-серый → тёплая бумага
    /// (`RUST-STUDIO-ПРОМПТ.md:175`, `:563`; `Котик.txt:1`, `:46` —
    /// pale lavender-grey by day).
    Light,
}

/// Тема по умолчанию (тёмная) — `RUST-STUDIO-ПРОМПТ.md:560`, `:175`.
pub const THEME_DEFAULT: Theme = Theme::Dark;

/// Палитра: шесть ролей из `pixel.json palettes.*`
/// (`RUST-STUDIO-ПРОМПТ.md:561–564`). Палитра следует за состоянием:
/// вся страница (фон, текст, линии) меняет цвет с переключателем
/// (`<design_system>` §3, строка 46 брифа «Котик»; `Котик.txt:1`).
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
}

impl Palette {
    /// Тёмная палитра «dusk» — `RUST-STUDIO-ПРОМПТ.md:562`.
    pub const DARK: Self = Self {
        bg: Color::rgb(0x17, 0x17, 0x2b),
        bg2: Color::rgb(0x1e, 0x1e, 0x38),
        surface: Color::rgb(0x26, 0x26, 0x4a),
        text: Color::rgb(0xe8, 0xe8, 0xf0),
        muted: Color::rgb(0x9a, 0x9a, 0xc0),
        line: Color::rgb(0x74, 0x74, 0xb0),
    };

    /// Светлая палитра «morning paper» — `RUST-STUDIO-ПРОМПТ.md:563`.
    pub const LIGHT: Self = Self {
        bg: Color::rgb(0xf4, 0xf2, 0xf7),
        bg2: Color::rgb(0xec, 0xe8, 0xf2),
        surface: Color::rgb(0xff, 0xff, 0xff),
        text: Color::rgb(0x26, 0x26, 0x3a),
        muted: Color::rgb(0x6c, 0x6c, 0x84),
        line: Color::rgb(0x84, 0x7f, 0x9c),
    };

    /// Палитра темы (`RUST-STUDIO-ПРОМПТ.md:175`: тёмная по умолчанию).
    #[must_use]
    pub const fn for_theme(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Self::DARK,
            Theme::Light => Self::LIGHT,
        }
    }

    /// Цвет по имени роли (`bg`/`bg2`/`surface`/`text`/`muted`/`line`);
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
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Статусы очереди/задач
// ---------------------------------------------------------------------------

/// Статус очереди/задачи — `pixel.json status` (`RUST-STUDIO-ПРОМПТ.md:565–571`;
/// `<design_system>` §1, строка 176). Один цвет = один смысл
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
            Self::Generating => ACCENT.primary,
            Self::Ok => match theme {
                Theme::Dark => Color::rgb(0x6f, 0xbf, 0x73), // pixel.json status.ok.dark (:568)
                Theme::Light => Color::rgb(0x2e, 0x7d, 0x32), // pixel.json status.ok.light (:568)
            },
            Self::Err => match theme {
                Theme::Dark => Color::rgb(0xe8, 0x75, 0x75), // pixel.json status.err.dark (:569)
                Theme::Light => Color::rgb(0xc6, 0x28, 0x28), // pixel.json status.err.light (:569)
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
/// (`RUST-STUDIO-ПРОМПТ.md:574`); только декор в иллюстрациях, на экран
/// по одному акценту (`RUST-STUDIO-ПРОМПТ.md:177`, `:588`: decor-акценты
/// гейт контраста не проходят).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DecorAccents {
    /// butter-yellow (`RUST-STUDIO-ПРОМПТ.md:574`; `Котик.txt:15`).
    pub butter_yellow: Color,
    /// teal (`RUST-STUDIO-ПРОМПТ.md:574`; `Котик.txt:15`).
    pub teal: Color,
    /// mint (`RUST-STUDIO-ПРОМПТ.md:574`; `Котик.txt:18`).
    pub mint: Color,
    /// indigo (`RUST-STUDIO-ПРОМПТ.md:574`).
    pub indigo: Color,
}

/// Акценты: главный один — coral (`RUST-STUDIO-ПРОМПТ.md:177`, `:573`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Accent {
    /// Главный акцент (coral) — `RUST-STUDIO-ПРОМПТ.md:573`;
    /// «Главный акцент — один (например coral); остальные — только декор»
    /// (`RUST-STUDIO-ПРОМПТ.md:177`).
    pub primary: Color,
    /// Decor-палитра — только иллюстрации (`RUST-STUDIO-ПРОМПТ.md:574`).
    pub decor: DecorAccents,
}

/// Значения акцентов — `pixel.json accent` (`RUST-STUDIO-ПРОМПТ.md:572–575`).
pub const ACCENT: Accent = Accent {
    primary: Color::rgb(0xd4, 0x65, 0x4a),
    decor: DecorAccents {
        butter_yellow: Color::rgb(0xf2, 0xd1, 0x6c),
        teal: Color::rgb(0x2a, 0x9d, 0x8f),
        mint: Color::rgb(0x94, 0xd2, 0xbd),
        indigo: Color::rgb(0x5e, 0x60, 0xce),
    },
};

/// Реестр всех легальных цветов токенов (21 = палитры 6+6, статусы ok/err
/// 2+2, акцент 1 + decor 4). Гейт «в resolved-стилях нет выдуманных
/// цветов»: phase 6 ui-qa сверяет вычисленные стили vs токены
/// (`RUST-STUDIO-ПРОМПТ.md:223`). pending/cancelled резолвятся в `muted`,
/// generating — в `ACCENT.primary` (уже в реестре; `RUST-STUDIO-ПРОМПТ.md:566`,
/// `:567`, `:570`). Decor-акценты легальны как цвета, но гейт контраста по
/// ним не проходит (`RUST-STUDIO-ПРОМПТ.md:588`).
pub const LEGAL_TOKEN_COLORS: [Color; 21] = [
    // Палитра dark — pixel.json palettes.dark (RUST-STUDIO-ПРОМПТ.md:562).
    Palette::DARK.bg,
    Palette::DARK.bg2,
    Palette::DARK.surface,
    Palette::DARK.text,
    Palette::DARK.muted,
    Palette::DARK.line,
    // Палитра light — pixel.json palettes.light (RUST-STUDIO-ПРОМПТ.md:563).
    Palette::LIGHT.bg,
    Palette::LIGHT.bg2,
    Palette::LIGHT.surface,
    Palette::LIGHT.text,
    Palette::LIGHT.muted,
    Palette::LIGHT.line,
    // Статусы ok/err — pixel.json status (RUST-STUDIO-ПРОМПТ.md:568–569).
    Color::rgb(0x6f, 0xbf, 0x73), // ok.dark
    Color::rgb(0x2e, 0x7d, 0x32), // ok.light
    Color::rgb(0xe8, 0x75, 0x75), // err.dark
    Color::rgb(0xc6, 0x28, 0x28), // err.light
    // Акценты — pixel.json accent (RUST-STUDIO-ПРОМПТ.md:573–574).
    ACCENT.primary,
    ACCENT.decor.butter_yellow,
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

/// Шаг отступов: 2/4/8/12/16/24 — «шаблоны отступов» владельца
/// (`RUST-STUDIO-ПРОМПТ.md:178`, `:577` `spacing.steps_px`).
pub const SPACING_STEPS_PX: [u16; 6] = [2, 4, 8, 12, 16, 24];

/// Обводка спрайтов/блоков: 1 px (`RUST-STUDIO-ПРОМПТ.md:179`, `:578`
/// `border.outline_px`; `Котик.txt:14` — automatic 1-px outline).
pub const OUTLINE_PX: u8 = 1;

/// Максимальный радиус: 4 px (пиксель-стиль вместо скруглений ≤ 8 px
/// старой студии) — `RUST-STUDIO-ПРОМПТ.md:179`, `:578`
/// `border.radius_max_px`; анти-слоп: скругления > 4 px — бан
/// (`RUST-STUDIO-ПРОМПТ.md:220`). Исключение — пилюли
/// (`docs/DESIGN.md` правило 5 текущей студии; bezel pill-switch,
/// `Котик.txt:3`).
pub const RADIUS_MAX_PX: u8 = 4;

/// Внутренняя тень по верхней границе (bezel переключателя «Котика») —
/// `RUST-STUDIO-ПРОМПТ.md:180`, `:579` `shadow.inner_top: true`;
/// `Котик.txt:3` — slight inner shadow along the top of the track.
pub const SHADOW_INNER_TOP: bool = true;

/// Тени — только на всплывающих слоях — `RUST-STUDIO-ПРОМПТ.md:180`, `:579`
/// `shadow.apply_to: "popup_only"`; `docs/DESIGN.md` правило 6 текущей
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

/// Фокус-ринг: 2 px акцентом — `RUST-STUDIO-ПРОМПТ.md:182`, `:581`
/// `focus.ring_px`; цвет — `ACCENT.primary` (`:581` `focus.color`).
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
/// `contrast.pairs` (10 пар; × 2 темы = 20 проверок, `:592`).
/// Статусные пары резолвятся per-theme; decor-акценты гейт не проходят
/// (`:588`).
pub const CONTRAST_PAIRS: [&str; 10] = [
    "text/bg",
    "text/surface",
    "muted/bg",
    "muted/surface",
    "line/bg",
    "line/surface",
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
        assert_eq!(SPACING_STEPS_PX, [2, 4, 8, 12, 16, 24]);
    }

    #[test]
    fn border_and_outline() {
        // RUST-STUDIO-ПРОМПТ.md:179, :578 — 1-px обводка, радиус 0–4.
        assert_eq!(OUTLINE_PX, 1);
        assert_eq!(RADIUS_MAX_PX, 4);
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
        // RUST-STUDIO-ПРОМПТ.md:562–563 (pixel.json palettes).
        assert_eq!(Palette::DARK.bg.to_hex(), "#17172b");
        assert_eq!(Palette::DARK.bg2.to_hex(), "#1e1e38");
        assert_eq!(Palette::DARK.surface.to_hex(), "#26264a");
        assert_eq!(Palette::DARK.text.to_hex(), "#e8e8f0");
        assert_eq!(Palette::DARK.muted.to_hex(), "#9a9ac0");
        assert_eq!(Palette::DARK.line.to_hex(), "#7474b0");
        assert_eq!(Palette::LIGHT.bg.to_hex(), "#f4f2f7");
        assert_eq!(Palette::LIGHT.bg2.to_hex(), "#ece8f2");
        assert_eq!(Palette::LIGHT.surface.to_hex(), "#ffffff");
        assert_eq!(Palette::LIGHT.text.to_hex(), "#26263a");
        assert_eq!(Palette::LIGHT.muted.to_hex(), "#6c6c84");
        assert_eq!(Palette::LIGHT.line.to_hex(), "#847f9c");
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
            assert_eq!(Status::Generating.color(theme), ACCENT.primary);
        }
        assert_eq!(Status::Ok.color(Theme::Dark).to_hex(), "#6fbf73");
        assert_eq!(Status::Ok.color(Theme::Light).to_hex(), "#2e7d32");
        assert_eq!(Status::Err.color(Theme::Dark).to_hex(), "#e87575");
        assert_eq!(Status::Err.color(Theme::Light).to_hex(), "#c62828");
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
        // RUST-STUDIO-ПРОМПТ.md:572–575 (pixel.json accent).
        assert_eq!(ACCENT.primary.to_hex(), "#d4654a"); // coral — главный (:177, :573)
        assert_eq!(ACCENT.decor.butter_yellow.to_hex(), "#f2d16c");
        assert_eq!(ACCENT.decor.teal.to_hex(), "#2a9d8f");
        assert_eq!(ACCENT.decor.mint.to_hex(), "#94d2bd");
        assert_eq!(ACCENT.decor.indigo.to_hex(), "#5e60ce");
    }

    #[test]
    fn palette_role_lookup() {
        let dark = Palette::DARK;
        assert_eq!(dark.role("bg"), Some(Palette::DARK.bg));
        assert_eq!(dark.role("line"), Some(Palette::DARK.line));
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
        assert_eq!(
            json_hex(&json, &["accent", "primary"]),
            ACCENT.primary,
            "accent.primary"
        );
        let decor = [
            ("butter-yellow", ACCENT.decor.butter_yellow),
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
        assert!(near(
            json.path(&["border", "radius_max_px"])
                .and_then(super::super::minijson::Value::as_f64)
                .expect("radius_max_px"),
            f64::from(RADIUS_MAX_PX)
        ));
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
