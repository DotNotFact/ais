//! Каркас окна: брейкпоинты и регионы (`docs/UIX.md` §2).
//!
//! Числа регионов — из спецификации UIX (навигация 200/56, инспектор 320, рабочая
//! область ≥ 320, шапка 48, статус 28); шаг сетки и кегли — из `studio_theme::tokens`.
//! Тесты держат границы брейкпоинтов: 375 — узко, 768 — компактно, 1280 — широко.

/// Ширина навигации в широком окне (UIX §2).
pub const NAV_WIDE_PX: f32 = 200.0;

/// Ширина навигации-рейла (только иконки) в компактном окне.
pub const NAV_RAIL_PX: f32 = 56.0;

/// Ширина инспектора (UIX §2: 280 минимум, 320 по умолчанию).
pub const INSPECTOR_PX: f32 = 320.0;

/// Минимум рабочей области (UIX §2).
pub const WORK_MIN_PX: f32 = 320.0;

/// Минимальная ширина списка или деталей задачи.
pub const QUEUE_PANEL_MIN_PX: f32 = 280.0;

/// Высота шапки окна.
pub const HEADER_PX: f32 = 48.0;

/// Высота статус-строки.
pub const STATUS_PX: f32 = 28.0;

/// Минимальная цель касания на узком окне (UIX §3).
pub const TOUCH_MIN_PX: f32 = 44.0;

/// Граница «узко»: ≤ 480 px — нижняя навигация, инспектор листом.
pub const NARROW_MAX_PX: f32 = 480.0;

/// Граница «компактно»: ≤ 1024 px — рейл без инспектора.
pub const COMPACT_MAX_PX: f32 = 1024.0;

/// Три состояния ширины окна (UIX §2: 375 / 768 / 1280).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breakpoint {
    /// ≤ 480 px: одна колонка, нижняя навигация, инспектор листом.
    Narrow,
    /// ≤ 1024 px: рейл 56 px, инспектор скрыт (кнопка «Что будет использовано»).
    Compact,
    /// > 1024 px: навигация 200 px, инспектор 320 px.
    Wide,
}

impl Breakpoint {
    /// Брейкпоинт по ширине окна в px.
    #[must_use]
    pub fn from_width(width: f32) -> Self {
        if width <= NARROW_MAX_PX {
            Self::Narrow
        } else if width <= COMPACT_MAX_PX {
            Self::Compact
        } else {
            Self::Wide
        }
    }

    /// Навигация слева видна (на узком окне её заменяет нижняя полоса).
    #[must_use]
    pub const fn shows_sidebar(self) -> bool {
        !matches!(self, Self::Narrow)
    }

    /// Инспектор виден постоянно (на узком и компактном — по кнопке).
    #[must_use]
    pub const fn shows_inspector(self) -> bool {
        matches!(self, Self::Wide)
    }

    /// Учитываем реальную ширину после раскрытия боковых панелей. На границе
    /// Wide рабочая область может быть уже, чем у окна Compact.
    #[must_use]
    pub fn queue_stacks(self, width: f32, collapsed: bool, hidden: bool) -> bool {
        if !self.shows_sidebar() {
            return true;
        }
        let nav = if collapsed {
            NAV_RAIL_PX
        } else {
            self.nav_width()
        };
        let inspector = if self.shows_inspector() && !hidden {
            INSPECTOR_PX
        } else {
            0.0
        };
        let gap = f32::from(studio_theme::tokens::SPACING_STEPS_PX[3]);
        width - nav - inspector - 2.0 * self.pad() < 2.0 * QUEUE_PANEL_MIN_PX + gap
    }

    /// Ширина навигации в этом брейкпоинте.
    #[must_use]
    pub const fn nav_width(self) -> f32 {
        match self {
            Self::Wide => NAV_WIDE_PX,
            Self::Narrow | Self::Compact => NAV_RAIL_PX,
        }
    }

    /// Отступ края рабочей области: 24 / 16 / 12 (шаги шкалы).
    #[must_use]
    pub const fn pad(self) -> f32 {
        match self {
            Self::Wide => 24.0,
            Self::Compact => 16.0,
            Self::Narrow => 12.0,
        }
    }

    /// Колонок в сетке результатов: 3 / 2 / 1 (UIX §4.3).
    #[must_use]
    pub const fn result_columns(self) -> usize {
        match self {
            Self::Wide => 3,
            Self::Compact => 2,
            Self::Narrow => 1,
        }
    }

    /// Клеток дизер-линейки под навигацией: ширина рейла / 2 − 4 (декор).
    #[must_use]
    pub const fn dither_cells(self) -> usize {
        match self {
            Self::Wide => 96,
            Self::Narrow | Self::Compact => 24,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_stacks_when_sidebar_and_inspector_consume_panel_space() {
        let stacked = |width| Breakpoint::from_width(width).queue_stacks(width, false, false);
        assert!(stacked(375.0));
        assert!(stacked(520.0));
        assert!(!stacked(768.0));
        assert!(stacked(1025.0));
        assert!(!Breakpoint::Wide.queue_stacks(1025.0, true, false));
        assert!(!Breakpoint::Wide.queue_stacks(1025.0, false, true));
        assert!(!stacked(1280.0));
    }

    #[test]
    fn breakpoints_match_the_three_target_widths() {
        assert_eq!(Breakpoint::from_width(375.0), Breakpoint::Narrow);
        assert_eq!(Breakpoint::from_width(768.0), Breakpoint::Compact);
        assert_eq!(Breakpoint::from_width(1280.0), Breakpoint::Wide);
    }

    #[test]
    fn breakpoint_edges_are_inclusive() {
        assert_eq!(Breakpoint::from_width(NARROW_MAX_PX), Breakpoint::Narrow);
        assert_eq!(
            Breakpoint::from_width(NARROW_MAX_PX + 1.0),
            Breakpoint::Compact
        );
        assert_eq!(Breakpoint::from_width(COMPACT_MAX_PX), Breakpoint::Compact);
        assert_eq!(
            Breakpoint::from_width(COMPACT_MAX_PX + 1.0),
            Breakpoint::Wide
        );
    }

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn regions_keep_their_minimums() {
        // Рабочая область + навигация + инспектор помещаются в 1280.
        let wide = Breakpoint::from_width(1280.0).nav_width() + WORK_MIN_PX + INSPECTOR_PX;
        assert!(wide <= 1280.0);
        // В 768 инспектор скрыт, рейл и рабочая область помещаются.
        let compact = NAV_RAIL_PX + WORK_MIN_PX;
        assert!(compact <= 768.0);
        // На узком окне рабочая область занимает всю ширину 375.
        assert!(WORK_MIN_PX <= 375.0);
        assert!((TOUCH_MIN_PX - 44.0).abs() < f32::EPSILON);
    }
}
