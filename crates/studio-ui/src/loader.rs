//! Лоадер конвейера: стадии задачи, пиксель-куб по треку, пилюли этапов.
//!
//! Анимация привязана к состоянию (прогресс задачи), не «ради красоты»
//! (скилл pixel-motion, slop-checklist п.1-2): рендер — функция прогресса,
//! перерисовка — от опросов снапшота. При reduced-motion куб квантуется
//! на границы стадий (статичные шаги), дизер-«рассвет» без нарастания.

use gpui_kit::prelude::*;
use gpui_kit::{div, px};
use std::time::Duration;
use studio_theme::Palette;

use crate::{font, gpui_color, step};

/// Задержка тика окна (`plans/12-loader-conveyor.md`, «Тик и бюджет»).
///
/// Пока идёт задача и анимации разрешены — 250 мс: конвейер и прогресс
/// двигаются живо. Иначе 1 с: тосты и health дешёвы и без спешки.
/// Неактивное окно опрашивается раз в 2 с (не будить систему зря),
/// reduced-motion — 1 с (движение выключено по вкусу системы).
#[must_use]
pub const fn repaint_delay(
    running: bool,
    animations_enabled: bool,
    window_active: bool,
) -> Duration {
    if !running {
        return Duration::from_secs(1);
    }
    if !window_active {
        return Duration::from_secs(2);
    }
    if animations_enabled {
        Duration::from_millis(250)
    } else {
        Duration::from_secs(1)
    }
}

/// Стадии конвейера задачи (пилюли сверху вниз по референсу владельца).
pub const STAGES: [&str; 4] = ["Очередь", "Генерация", "Проверка", "Готово"];

/// Число клеток трека.
pub const TRACK_CELLS: usize = 44;

/// Длина шлейфа за кубом (клетки, гаснущие позади него).
pub const TRAIL_CELLS: usize = 3;

/// Вид клетки трека: сам куб, шлейф за ним, пройденное, впереди.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellKind {
    Cube,
    Trail,
    Done,
    Ahead,
}

/// Клетки трека по позиции куба: куб, до `trail` клеток шлейфа за ним,
/// пройденные и оставшиеся. Чистая функция (тестируется без окна).
#[must_use]
pub const fn track_cell_kind(cell: usize, cube: usize, trail: usize) -> CellKind {
    if cell == cube {
        CellKind::Cube
    } else if cell < cube && cube - cell <= trail {
        CellKind::Trail
    } else if cell < cube {
        CellKind::Done
    } else {
        CellKind::Ahead
    }
}

/// Индекс стадии по прогрессу 0..1 (1.0 — последняя, «Готово»).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Прогресс клампится в 0..1, стадий 4.
#[must_use]
pub fn stage_for(progress: f64) -> usize {
    if progress >= 1.0 {
        return STAGES.len() - 1;
    }
    let clamped = progress.clamp(0.0, 1.0);
    ((clamped * STAGES.len() as f64) as usize).min(STAGES.len() - 1)
}

/// Клетка куба на треке: шаг по клеткам (пиксель-сетка не сглаживается);
/// при reduced — только границы стадий.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Прогресс клампится в 0..1, трек мал.
#[must_use]
pub fn cube_cell(progress: f64, reduced: bool, track_cells: usize) -> usize {
    if track_cells == 0 {
        return 0;
    }
    if reduced {
        let stage = stage_for(progress);
        return (stage * track_cells / STAGES.len()).min(track_cells - 1);
    }
    let cell = (progress.clamp(0.0, 1.0) * track_cells as f64) as usize;
    cell.min(track_cells - 1)
}

/// Пиксель-куб (маска 8×7): T — верхняя грань (акцент), L — левая (линия),
/// R — правая (bg2). Заглушка GLB без превью в библиотеке.
pub const CUBE_MASK: [&str; 7] = [
    "...TT...", "..TTTT..", ".LTTTTR.", "LLLTTRRR", ".LLTTRR.", "..LTTR..", "...RR...",
];

/// Пиксель-куб по маске `CUBE_MASK` клетками `cell_px`.
#[must_use]
pub fn cube_glyph(palette: Palette, cell_px: f32) -> impl IntoElement {
    let mut col = div().flex().flex_col().flex_shrink_0();
    for row in CUBE_MASK {
        let mut line = div().flex();
        for cell in row.chars() {
            let color = match cell {
                'T' => palette.accent,
                'L' => palette.line,
                'R' => palette.bg2,
                _ => palette.bg,
            };
            line = line.child(div().w(px(cell_px)).h(px(cell_px)).bg(gpui_color(color)));
        }
        col = col.child(line);
    }
    col
}

/// Панель лоадера: заголовок + процент, трек с кубом, пилюли стадий.
/// progress=None — неопределённая загрузка (дизер-трек, куб в середине).
#[must_use]
#[allow(clippy::too_many_lines)] // Панель: заголовок+трек+пилюли собираются последовательно.
pub fn loader(
    palette: Palette,
    title: &str,
    progress: Option<f64>,
    reduced: bool,
) -> impl IntoElement {
    let (stage, cube, percent) = match progress {
        Some(value) => (
            stage_for(value),
            cube_cell(value, reduced, TRACK_CELLS),
            Some(value.clamp(0.0, 1.0)),
        ),
        None => (0, TRACK_CELLS / 2, None),
    };
    let mut track = div().flex().items_center().gap(px(1.));
    let stage_cells = TRACK_CELLS / STAGES.len();
    for cell in 0..TRACK_CELLS {
        // Границы стадий: короткая засечка каждые stage_cells клеток.
        if cell > 0 && cell % stage_cells == 0 {
            track = track.child(
                div()
                    .w(px(2.))
                    .h(px(10.))
                    .flex_shrink_0()
                    .bg(gpui_color(palette.line)),
            );
        }
        let kind = track_cell_kind(cell, cube, TRAIL_CELLS);
        let filled = match progress {
            Some(_) => kind != CellKind::Ahead,
            None => studio_theme::dither::filled(cell, 0, 0.5),
        };
        let color = match kind {
            CellKind::Cube => palette.accent,
            CellKind::Trail => palette.muted,
            CellKind::Done | CellKind::Ahead if filled => palette.accent,
            CellKind::Done | CellKind::Ahead => palette.bg2,
        };
        let cell_el = div()
            .w(px(4.))
            .h(px(6.))
            .flex_shrink_0()
            .border_1()
            .border_color(gpui_color(palette.line))
            .bg(gpui_color(color))
            .flex()
            .items_center()
            .justify_center();
        track = if kind == CellKind::Cube {
            track.child(cell_el.child(div().w(px(2.)).h(px(2.)).bg(gpui_color(palette.bg))))
        } else {
            track.child(cell_el)
        };
    }
    let mut pills = div().flex().gap(step(1));
    for (index, label) in STAGES.iter().enumerate() {
        let pill_kind = if index < stage || percent == Some(1.0) {
            2 // пройдена (или всё готово)
        } else {
            i32::from(index == stage) // 1 — текущая, 0 — впереди
        };
        let (border, bg, fg) = match pill_kind {
            2 => (palette.accent, palette.accent, palette.bg),
            1 => (palette.accent, palette.bg2, palette.accent),
            _ => (palette.line, palette.bg2, palette.muted),
        };
        pills = pills.child(
            div()
                .px(step(2))
                .py(step(0))
                .border_1()
                .border_color(gpui_color(border))
                .bg(gpui_color(bg))
                .text_size(font(0))
                .text_color(gpui_color(fg))
                .child((*label).to_string()),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(step(2))
        .p(step(2))
        .border_1()
        .border_color(gpui_color(palette.line))
        .bg(gpui_color(palette.bg2))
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
                        .bg(gpui_color(palette.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(font(1))
                        .text_ellipsis()
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(font(0))
                        .text_color(gpui_color(palette.muted))
                        .child(match percent {
                            Some(value) => format!("{:.0}%", value * 100.0),
                            None => String::new(),
                        }),
                ),
        )
        .child(track)
        .child(pills)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_boundaries() {
        assert_eq!(stage_for(0.0), 0);
        assert_eq!(stage_for(0.24), 0);
        assert_eq!(stage_for(0.25), 1);
        assert_eq!(stage_for(0.99), 3);
        assert_eq!(stage_for(1.0), 3);
        assert_eq!(stage_for(1.5), 3);
        assert_eq!(stage_for(-1.0), 0);
    }

    #[test]
    fn cube_steps_and_reduced_snap() {
        assert_eq!(cube_cell(0.0, false, TRACK_CELLS), 0);
        assert_eq!(cube_cell(0.5, false, TRACK_CELLS), TRACK_CELLS / 2);
        assert_eq!(cube_cell(1.0, false, TRACK_CELLS), TRACK_CELLS - 1);
        assert_eq!(cube_cell(0.3, true, TRACK_CELLS), TRACK_CELLS / 4);
        assert_eq!(cube_cell(0.9, true, TRACK_CELLS), 3 * TRACK_CELLS / 4);
        assert_eq!(cube_cell(0.9, true, 0), 0);
    }

    #[test]
    fn cube_mask_rows_uniform() {
        assert!(
            CUBE_MASK.iter().all(|row| row.chars().count() == 8),
            "{CUBE_MASK:?}"
        );
    }

    #[test]
    fn tokens_hold_stage_labels() {
        assert_eq!(STAGES, ["Очередь", "Генерация", "Проверка", "Готово"]);
    }

    #[test]
    fn track_cells_mark_cube_trail_and_stages() {
        assert_eq!(track_cell_kind(10, 10, 3), CellKind::Cube);
        assert_eq!(track_cell_kind(9, 10, 3), CellKind::Trail);
        assert_eq!(
            track_cell_kind(7, 10, 3),
            CellKind::Trail,
            "ровно trail клеток"
        );
        assert_eq!(track_cell_kind(6, 10, 3), CellKind::Done);
        assert_eq!(track_cell_kind(11, 10, 3), CellKind::Ahead);
        assert_eq!(track_cell_kind(0, 0, 3), CellKind::Cube);
    }

    #[test]
    fn repaint_delay_policy() {
        assert_eq!(
            repaint_delay(false, true, true),
            Duration::from_secs(1),
            "покой — раз в секунду"
        );
        assert_eq!(
            repaint_delay(true, true, true),
            Duration::from_millis(250),
            "идёт задача — живо"
        );
        assert_eq!(
            repaint_delay(true, false, true),
            Duration::from_secs(1),
            "reduced-motion — реже"
        );
        assert_eq!(
            repaint_delay(true, true, false),
            Duration::from_secs(2),
            "окно неактивно — реже всех"
        );
    }
}
