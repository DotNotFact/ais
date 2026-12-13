//! Пиксельные примитивы (пиксель-правила «Котика», principles 1–2:
//! `RUST-STUDIO-ПРОМПТ.md:191–192`; `Котик.txt:4`, `Котик.txt:14`).
//!
//! - Вся пиксель-графика: nearest sampling, целое число device-пикселей на
//!   scene-пиксель, никогда не сглаживать (`RUST-STUDIO-ПРОМПТ.md:191`,
//!   `Котик.txt:4` — «Whole device pixels per scene pixel where there is
//!   room»). Нецелое масштабирование пиксель-сетки — мыло, анти-слоп бан
//!   (`RUST-STUDIO-ПРОМПТ.md:220`).
//! - Спрайты: автоматическая 1-px обводка, свет сверху / тень снизу
//!   (`RUST-STUDIO-ПРОМПТ.md:192`; `Котик.txt:14` — «filled shapes stamped
//!   with an automatic 1-px outline and a light top / dark bottom»).
//!
//! Примитивы — чистая математика (без GPUI: gpui не подключён на уровне
//! workspace; решение — в отчёте фазы 5). Пружинная физика и дизер-волна
//! — язык движения (фаза 6 / `pixel-motion`), здесь не зеркалится.

use crate::color::Color;

/// Пиксельная сетка (row-major). Границы проверяются — паник нет.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid<T> {
    pub w: usize,
    pub h: usize,
    cells: Vec<T>,
}

impl<T: Copy> Grid<T> {
    /// Сетка `w × h`, залитая одним значением.
    #[must_use]
    pub fn new(w: usize, h: usize, fill: T) -> Self {
        Self {
            w,
            h,
            cells: vec![fill; w.saturating_mul(h)],
        }
    }

    /// Значение клетки; `None` — координата вне сетки.
    #[must_use]
    pub fn get(&self, x: usize, y: usize) -> Option<T> {
        // Тотальность: bounds-check отсекает wrap-around, checked-арифметика —
        // overflow; .get() — рассогласование len (saturating_mul в new).
        if x >= self.w || y >= self.h {
            return None;
        }
        let idx = y.checked_mul(self.w).and_then(|i| i.checked_add(x))?;
        self.cells.get(idx).copied()
    }

    /// Установка клетки; `false` — координата вне сетки.
    pub fn set(&mut self, x: usize, y: usize, value: T) -> bool {
        if x >= self.w || y >= self.h {
            return false;
        }
        let Some(idx) = y.checked_mul(self.w).and_then(|i| i.checked_add(x)) else {
            return false;
        };
        match self.cells.get_mut(idx) {
            Some(cell) => {
                *cell = value;
                true
            }
            None => false,
        }
    }
}

/// Целый масштаб device-пикселей на scene-пиксель: `Some(k)`, когда
/// `device == scene * k`, `k ≥ 1` (`RUST-STUDIO-ПРОМПТ.md:191`,
/// `Котик.txt:4`).
///
/// `None` — масштаб дробный или пустой: такое
/// масштабирование запрещает анти-слоп-бан («нецелое масштабирование
/// пиксель-сетки — мыло», `RUST-STUDIO-ПРОМПТ.md:220`).
#[must_use]
pub const fn integer_scale(device_px: usize, scene_px: usize) -> Option<usize> {
    if scene_px == 0 || device_px % scene_px != 0 {
        return None;
    }
    let k = device_px / scene_px;
    if k >= 1 { Some(k) } else { None }
}

/// Nearest sampling при целом масштабе `k`.
///
/// Каждый scene-пиксель
/// становится блоком `k × k` device-пикселей; интерполяции нет
/// (`RUST-STUDIO-ПРОМПТ.md:191`, `Котик.txt:4` — «nearest sampling,
/// never smoothed»).
#[must_use]
pub fn scale_nearest(src: &Grid<Color>, k: usize) -> Grid<Color> {
    if k == 0 || src.w == 0 || src.h == 0 {
        return Grid::new(0, 0, Color::rgb(0, 0, 0));
    }
    let mut dst = Grid::new(src.w * k, src.h * k, Color::rgb(0, 0, 0));
    for y in 0..src.h {
        for x in 0..src.w {
            if let Some(color) = src.get(x, y) {
                for dy in 0..k {
                    for dx in 0..k {
                        dst.set(x * k + dx, y * k + dy, color);
                    }
                }
            }
        }
    }
    dst
}

/// Бинарная маска (для спрайтов/фигур).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    cells: Vec<bool>,
}

impl Mask {
    /// Пустая маска `w × h`.
    #[must_use]
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cells: vec![false; w.saturating_mul(h)],
        }
    }

    /// Заполненность клетки; `false` — вне сетки.
    #[must_use]
    pub fn get(&self, x: usize, y: usize) -> bool {
        if x >= self.w || y >= self.h {
            return false;
        }
        let Some(idx) = y.checked_mul(self.w).and_then(|i| i.checked_add(x)) else {
            return false;
        };
        self.cells.get(idx).is_some_and(|&b| b)
    }

    /// Заполнить клетку; `false` — вне сетки.
    pub fn set(&mut self, x: usize, y: usize) -> bool {
        if x >= self.w || y >= self.h {
            return false;
        }
        let Some(idx) = y.checked_mul(self.w).and_then(|i| i.checked_add(x)) else {
            return false;
        };
        match self.cells.get_mut(idx) {
            Some(cell) => {
                *cell = true;
                true
            }
            None => false,
        }
    }

    /// Залить прямоугольник `[x, x+rw) × [y, y+rh)` целиком (частичное
    /// пересечение с границей отклоняется — `false`).
    pub fn fill_rect(&mut self, x: usize, y: usize, rw: usize, rh: usize) -> bool {
        let fits_x = x.checked_add(rw).is_some_and(|end| end <= self.w);
        let fits_y = y.checked_add(rh).is_some_and(|end| end <= self.h);
        if rw == 0 || rh == 0 || !fits_x || !fits_y {
            return false;
        }
        for dy in 0..rh {
            for dx in 0..rw {
                let Some(idx) = (y + dy)
                    .checked_mul(self.w)
                    .and_then(|i| i.checked_add(x + dx))
                else {
                    return false;
                };
                if let Some(cell) = self.cells.get_mut(idx) {
                    *cell = true;
                }
            }
        }
        true
    }
}

/// Класс клетки после 1-px обводки.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cell {
    /// Пусто (фон).
    Empty,
    /// Внутренняя клетка фигуры.
    Fill,
    /// Клетка 1-px обводки (пустая клетка, соседняя с фигурой).
    Outline,
}

/// Автоматическая 1-px обводка (`RUST-STUDIO-ПРОМПТ.md:192`, `:578`;
/// `Котик.txt:14`).
///
/// Соседство — ортогональное (4-соседи): «1-px обводка»
/// в брифе не уточняет диагонали (UNKNOWN в отчёте); ортогональные соседи —
/// минимальное прочтение. Обводка обрезается границами сетки.
#[must_use]
pub fn outline_1px(mask: &Mask) -> Grid<Cell> {
    let mut out = Grid::new(mask.w, mask.h, Cell::Empty);
    for y in 0..mask.h {
        for x in 0..mask.w {
            let cell = if mask.get(x, y) {
                Cell::Fill
            } else if has_filled_neighbor(mask, x, y) {
                Cell::Outline
            } else {
                Cell::Empty
            };
            out.set(x, y, cell);
        }
    }
    out
}

fn has_filled_neighbor(mask: &Mask, x: usize, y: usize) -> bool {
    // 4-соседи; выход за границу сетки отсечён (checked_add + Mask::get).
    (x > 0 && mask.get(x - 1, y))
        || x.checked_add(1).is_some_and(|nx| mask.get(nx, y))
        || (y > 0 && mask.get(x, y - 1))
        || y.checked_add(1).is_some_and(|ny| mask.get(x, ny))
}

/// Оттенок спрайта: свет сверху / тень снизу (`RUST-STUDIO-ПРОМПТ.md:192`;
/// `Котик.txt:14` — «a light top / dark bottom»).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shade {
    /// Пустая клетка.
    None,
    /// Верхняя кромка фигуры в столбце — свет.
    Light,
    /// Промежуточная клетка — базовый тон.
    Base,
    /// Нижняя кромка фигуры в столбце — тень.
    Dark,
}

/// Оттенки по столбцам: верхняя заполненная клетка столбца — `Light`,
/// нижняя — `Dark`, промежуточные — `Base`; пустые клетки — `None`.
///
/// Высокостолбец из одной клетки (верх == низ) получает `Light`
/// (свет приоритетнее).
#[must_use]
pub fn sprite_shade(mask: &Mask) -> Grid<Shade> {
    let mut out = Grid::new(mask.w, mask.h, Shade::None);
    for x in 0..mask.w {
        // Верхняя и нижняя заполненные клетки столбца.
        let mut top: Option<usize> = None;
        let mut bottom: Option<usize> = None;
        for y in 0..mask.h {
            if mask.get(x, y) {
                top.get_or_insert(y);
                bottom = Some(y);
            }
        }
        let (Some(top), Some(bottom)) = (top, bottom) else {
            continue;
        };
        for y in top..=bottom {
            // Пустые клетки столбца (разрывы фигуры) остаются None.
            if !mask.get(x, y) {
                continue;
            }
            let shade = if y == top {
                Shade::Light
            } else if y == bottom {
                Shade::Dark
            } else {
                Shade::Base
            };
            out.set(x, y, shade);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red() -> Color {
        Color::rgb(0xd4, 0x65, 0x4a) // произвольный красный — фикстура, не токен
    }

    fn mask_3x3_with_rect() -> Mask {
        let mut mask = Mask::new(3, 3);
        assert!(mask.fill_rect(0, 0, 2, 2));
        mask
    }

    #[test]
    fn integer_scale_exact_only() {
        // Целый масштаб разрешён.
        assert_eq!(integer_scale(352, 176), Some(2)); // комната 176×50 (Котик.txt:4) × 2
        assert_eq!(integer_scale(176, 176), Some(1));
        assert_eq!(integer_scale(528, 176), Some(3));
        // Дробный — мыло, запрещён (RUST-STUDIO-ПРОМПТ.md:220).
        assert_eq!(integer_scale(177, 176), None);
        assert_eq!(integer_scale(100, 33), None);
        // Меньше scene — нет.
        assert_eq!(integer_scale(10, 176), None);
        // Ноль scene — делить нельзя.
        assert_eq!(integer_scale(100, 0), None);
    }

    #[test]
    fn scale_nearest_blocks_without_blending() {
        let mut src = Grid::new(2, 1, Color::rgb(0, 0, 0));
        assert!(src.set(0, 0, red()));
        assert!(src.set(1, 0, Color::rgb(0xf4, 0xf2, 0xf7)));
        let dst = scale_nearest(&src, 2);
        assert_eq!(dst.w, 4);
        assert_eq!(dst.h, 2);
        // Каждый scene-пиксель → блок 2×2 ОДНОГО цвета (интерполяции нет).
        assert_eq!(dst.get(0, 0), Some(red()));
        assert_eq!(dst.get(1, 0), Some(red()));
        assert_eq!(dst.get(0, 1), Some(red()));
        assert_eq!(dst.get(1, 1), Some(red()));
        assert_eq!(dst.get(2, 0), Some(Color::rgb(0xf4, 0xf2, 0xf7)));
        assert_eq!(dst.get(3, 1), Some(Color::rgb(0xf4, 0xf2, 0xf7)));
        // k = 0 и пустая сетка — безопасный отказ (пустая сетка, не паника).
        assert_eq!(scale_nearest(&src, 0).w, 0);
        assert_eq!(scale_nearest(&Grid::new(0, 0, red()), 2).w, 0);
    }

    #[test]
    fn grid_bounds_are_safe() {
        let grid = Grid::new(2, 2, red());
        assert_eq!(grid.get(1, 1), Some(red()));
        assert_eq!(grid.get(2, 0), None);
        assert_eq!(grid.get(0, 5), None);
        let mut grid = grid;
        assert!(!grid.set(9, 9, red()));
        assert!(grid.set(0, 0, Color::rgb(0, 0, 0)));
        assert_eq!(grid.get(0, 0), Some(Color::rgb(0, 0, 0)));
    }

    #[test]
    fn mask_fill_rect_rejects_overflow() {
        let mut mask = Mask::new(3, 3);
        assert!(mask.fill_rect(0, 0, 3, 3));
        assert!(!mask.fill_rect(2, 2, 2, 2)); // вылезает за границу
        assert!(!mask.fill_rect(0, 0, 0, 3)); // пустой прямоугольник
        assert!(!mask.fill_rect(0, 0, 4, 1));
        assert!(mask.get(2, 2));
        assert!(!mask.get(3, 0));
    }

    #[test]
    fn outline_1px_ring_around_fill() {
        let mask = mask_3x3_with_rect(); // fill_rect(0,0,2,2)
        let grid = outline_1px(&mask);
        // Внутренние клетки фигуры.
        assert_eq!(grid.get(0, 0), Some(Cell::Fill));
        assert_eq!(grid.get(1, 0), Some(Cell::Fill));
        assert_eq!(grid.get(0, 1), Some(Cell::Fill));
        assert_eq!(grid.get(1, 1), Some(Cell::Fill));
        // Ортогональные соседи пустых клеток — обводка.
        assert_eq!(grid.get(2, 0), Some(Cell::Outline)); // справа от (1,0)
        assert_eq!(grid.get(2, 1), Some(Cell::Outline)); // справа от (1,1)
        assert_eq!(grid.get(0, 2), Some(Cell::Outline)); // снизу от (0,1)
        assert_eq!(grid.get(1, 2), Some(Cell::Outline)); // снизу от (1,1)
        // Диагональный сосед НЕ обводится (4-соседство).
        assert_eq!(grid.get(2, 2), Some(Cell::Empty));
        // Дальние клетки — пусто.
        let mut mask = Mask::new(5, 5);
        assert!(mask.set(2, 2));
        let grid = outline_1px(&mask);
        assert_eq!(grid.get(2, 2), Some(Cell::Fill));
        assert_eq!(grid.get(1, 2), Some(Cell::Outline));
        assert_eq!(grid.get(3, 2), Some(Cell::Outline));
        assert_eq!(grid.get(2, 1), Some(Cell::Outline));
        assert_eq!(grid.get(2, 3), Some(Cell::Outline));
        assert_eq!(grid.get(0, 0), Some(Cell::Empty));
    }

    #[test]
    fn sprite_shade_light_top_dark_bottom() {
        let mask = mask_3x3_with_rect(); // столбцы 0..1 заполнены в строках 0..1
        let grid = sprite_shade(&mask);
        // Верх заполненных клеток столбца 0: y=0 → Light; y=1 → Dark.
        assert_eq!(grid.get(0, 0), Some(Shade::Light));
        assert_eq!(grid.get(0, 1), Some(Shade::Dark));
        assert_eq!(grid.get(1, 0), Some(Shade::Light));
        assert_eq!(grid.get(1, 1), Some(Shade::Dark));
        // Пустой столбец — None.
        assert_eq!(grid.get(2, 0), Some(Shade::None));
        // Промежуточные клетки — Base.
        let mut tall = Mask::new(1, 4);
        assert!(tall.fill_rect(0, 0, 1, 4));
        let grid = sprite_shade(&tall);
        assert_eq!(grid.get(0, 0), Some(Shade::Light));
        assert_eq!(grid.get(0, 1), Some(Shade::Base));
        assert_eq!(grid.get(0, 2), Some(Shade::Base));
        assert_eq!(grid.get(0, 3), Some(Shade::Dark));
        // Одноклеточный столбец: Light (приоритет света).
        let mut single = Mask::new(1, 1);
        assert!(single.set(0, 0));
        assert_eq!(sprite_shade(&single).get(0, 0), Some(Shade::Light));
    }

    #[test]
    fn sprite_shade_skips_gaps_in_column() {
        // Столбец: fill в y=0 и y=3, между ними пусто → Light, None, None, Dark.
        let mut mask = Mask::new(1, 4);
        assert!(mask.set(0, 0));
        assert!(mask.set(0, 3));
        let grid = sprite_shade(&mask);
        assert_eq!(grid.get(0, 0), Some(Shade::Light));
        assert_eq!(grid.get(0, 1), Some(Shade::None));
        assert_eq!(grid.get(0, 2), Some(Shade::None));
        assert_eq!(grid.get(0, 3), Some(Shade::Dark));
    }
}
