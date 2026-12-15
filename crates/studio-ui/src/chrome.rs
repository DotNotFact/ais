//! Пиксельные детали оболочки: логотип, иконки навигации, дизер-линейка, лампа.
//!
//! Рисуются из масок (`&[&str]`) клетками 2 px — без картинок и эмодзи (UIX §1).
//! Цвета — только из `studio_theme` (hex-гейт `verify.ps1`).

use gpui_kit::prelude::*;
use gpui_kit::{div, px};
use studio_theme::{Palette, Status, Theme, tokens};

use crate::gpui_color;

/// Клетка пиксельной графики, px (шаг сетки 2).
const CELL_PX: f32 = 2.0;

/// Логотип студии: котик-слизень 10×8. `#` — текст (белая голова в тёмной
/// теме, как `logo-head` витрины v6), `+` — текст, `.` — фон.
pub const LOGO: [&str; 8] = [
    "..#....#..",
    "..##..##..",
    "..######..",
    ".########.",
    ".##.##.##.",
    ".########.",
    "..######..",
    "...####...",
];

/// Иконка раздела навигации (5×5, `#` — закрашено).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// «Создать» — плюс.
    Create,
    /// «Очередь» — строки списка.
    Queue,
    /// «Результаты» — сетка файлов.
    Results,
    /// «Сравнить» — две панели.
    Compare,
    /// «Хочу» — звезда.
    Wish,
    /// «Что работает» — крест-пульс.
    Health,
    /// «Расходы» — монета с насечкой.
    Spend,
    /// «Настройки» — шестерня.
    Settings,
    /// «Документы» — лист.
    Docs,
    /// Сворачивание навигации (v6 `#railBtn`): полоса слева.
    Rail,
    /// Сворачивание инспектора (v6 `#inspBtn`): полоса справа.
    Inspector,
    /// Сетка 2×2 (v6 `#inspBtn` — иконка `results` витрины).
    Grid,
    /// Буква «H» панели (v6 `#railBtn` — иконка `compare` витрины).
    PanelH,
}

impl Icon {
    /// Маска 5×5: `#` — закрашено, `.` — пусто.
    #[must_use]
    pub const fn mask(self) -> [&'static str; 5] {
        match self {
            Self::Create => ["..#..", "..#..", "#####", "..#..", "..#.."],
            Self::Queue => ["###..", ".....", "###..", ".....", "###.."],
            Self::Results | Self::Grid => ["##.##", "##.##", ".....", "##.##", "##.##"],
            Self::Compare | Self::PanelH => ["#...#", "#...#", "#####", "#...#", "#...#"],
            Self::Wish => [".#.#.", "#####", "#####", ".###.", "..#.."],
            Self::Health => ["#...#", ".#.#.", "..#..", ".#.#.", "#...#"],
            Self::Spend => [".###.", "#...#", "#.#.#", "#...#", ".###."],
            Self::Settings => [".###.", "#.#.#", "#####", "#.#.#", ".###."],
            Self::Docs => ["####.", "#..#.", "#.##.", "#..#.", "####."],
            Self::Rail => ["##.#.", "##.#.", "##.#.", "##.#.", "##.#."],
            Self::Inspector => [".#.##", ".#.##", ".#.##", ".#.##", ".#.##"],
        }
    }
}

/// Логотип студии (пиксельный котик-слизень) — 20×16 px.
#[must_use]
pub fn logo(palette: Palette) -> impl IntoElement {
    let mut col = div().flex().flex_col().flex_shrink_0();
    for row in LOGO {
        let mut line = div().flex();
        for cell in row.chars() {
            let color = match cell {
                '#' | '+' => palette.text,
                _ => palette.bg,
            };
            line = line.child(div().w(px(CELL_PX)).h(px(CELL_PX)).bg(gpui_color(color)));
        }
        col = col.child(line);
    }
    col
}

/// Иконка раздела: 10×10 px. `color` — закрашенные клетки (акцент у выбранного),
/// `bg` — фон родителя (пустые клетки не рисуют чужой цвет).
#[must_use]
pub fn icon(kind: Icon, color: studio_theme::Color, bg: studio_theme::Color) -> impl IntoElement {
    glyph(kind.mask(), color, bg, CELL_PX)
}

/// Пиксель-глиф 5×5 из маски с заданной клеткой (превью рецепта — 4 px).
#[must_use]
pub fn glyph(
    mask: [&'static str; 5],
    color: studio_theme::Color,
    bg: studio_theme::Color,
    cell_px: f32,
) -> impl IntoElement {
    let mut col = div().flex().flex_col().flex_shrink_0();
    for row in &mask {
        let mut line = div().flex();
        for cell in row.chars() {
            let cell_color = if cell == '#' { color } else { bg };
            line = line.child(
                div()
                    .w(px(cell_px))
                    .h(px(cell_px))
                    .bg(gpui_color(cell_color)),
            );
        }
        col = col.child(line);
    }
    col
}

/// Иконка рецепта по виду (kind): превью витрины — пикселем, не эмодзи
/// из заголовка recipes.json (бан эмодзи-иконок).
#[must_use]
pub fn kind_glyph(
    kind: studio_core::Kind,
    color: studio_theme::Color,
    bg: studio_theme::Color,
) -> impl IntoElement {
    let mask: [&str; 5] = match kind {
        studio_core::Kind::Images => ["#####", "#...#", "##.##", "#...#", "#####"],
        studio_core::Kind::Videos => ["#...#", "#..##", "#.###", "#..##", "#...#"],
        studio_core::Kind::ThreeD => [".###.", "#...#", "#.#.#", "#...#", ".###."],
        studio_core::Kind::Audio => ["#.#.#", "#.#.#", "#####", "#.#.#", "#.#.#"],
        studio_core::Kind::Text => ["#####", ".....", "#####", ".....", "#####"],
    };
    glyph(mask, color, bg, CELL_PX * 2.0)
}

/// Лампа статуса: 8 px, цвет — из [`Status`] (один цвет — один смысл).
#[must_use]
pub fn lamp(status: Status, theme: Theme) -> impl IntoElement {
    div()
        .w(px(8.))
        .h(px(8.))
        .flex_shrink_0()
        .bg(gpui_color(status.color(theme)))
}

/// Дизер-линейка: 2 px высотой, клетки по 2 px (декор, не данные).
#[must_use]
pub fn dither_rule(palette: Palette, cells: usize) -> impl IntoElement {
    let mut row = div().flex().h(px(CELL_PX)).flex_shrink_0();
    for x in 0..cells {
        let on = studio_theme::dither::filled(x, 0, 0.5);
        let color = if on { palette.line } else { palette.bg2 };
        row = row.child(div().w(px(CELL_PX)).h(px(CELL_PX)).bg(gpui_color(color)));
    }
    row
}

/// Подсказка клавиши: рамка 1 px, отступы и кегль — из шкал темы.
#[must_use]
pub fn kbd(label: impl Into<gpui_kit::SharedString>, palette: Palette) -> impl IntoElement {
    div()
        .px(px(f32::from(tokens::SPACING_STEPS_PX[1])))
        .py(px(f32::from(tokens::SPACING_STEPS_PX[0])))
        .border_1()
        .border_color(gpui_color(palette.line))
        .text_size(px(f32::from(tokens::TYPE_SCALE_PX[0])))
        .text_color(gpui_color(palette.muted))
        .child(label.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_are_five_by_five() {
        for icon in [
            Icon::Create,
            Icon::Queue,
            Icon::Results,
            Icon::Compare,
            Icon::Wish,
            Icon::Health,
            Icon::Spend,
            Icon::Settings,
            Icon::Rail,
            Icon::Inspector,
            Icon::Grid,
            Icon::PanelH,
        ] {
            let mask = icon.mask();
            assert_eq!(mask.len(), 5);
            for row in mask {
                assert_eq!(row.chars().count(), 5, "{icon:?}: строка 5 клеток");
            }
        }
    }

    #[test]
    fn logo_is_ten_by_eight() {
        assert_eq!(LOGO.len(), 8);
        for row in LOGO {
            assert_eq!(row.chars().count(), 10);
        }
    }
}
