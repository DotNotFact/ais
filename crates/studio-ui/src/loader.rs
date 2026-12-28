//! Лоадер конвейера: движение по треку и подтверждённая стадия из снимка.
//!
//! Анимация привязана к состоянию (прогресс задачи), не «ради красоты»
//! (скилл pixel-motion, slop-checklist п.1-2): рендер — функция прогресса,
//! перерисовка — от опросов снапшота. При reduced-motion у шкалы нет
//! движущейся головки и шлейфа, но сохраняется точная доля заполнения.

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

/// Словарь этапов. Номер четверти прогресса не определяет состояние задачи.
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

/// Индекс четверти трека. Не использовать как статус задачи.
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
    if reduced && progress < 1.0 {
        let stage = stage_for(progress);
        return (stage * track_cells / STAGES.len()).min(track_cells - 1);
    }
    let cell = (progress.clamp(0.0, 1.0) * track_cells as f64) as usize;
    cell.min(track_cells - 1)
}

/// Пиксель-куб (маска 8×7). Светлая грань сверху, две боковые грани в цветах темы.
pub const CUBE_MASK: [&str; 7] = [
    "...TT...", ".TTTTTT.", "LLTTTTRR", "LLLLRRRR", "LLLLRRRR", ".LLLRRR.", "...LR...",
];

/// Пиксель-куб по маске `CUBE_MASK` клетками `cell_px`.
#[must_use]
pub fn cube_glyph(palette: Palette, cell_px: f32) -> impl IntoElement {
    let mut col = div().flex().flex_col().flex_shrink_0();
    for row in CUBE_MASK {
        let mut line = div().flex();
        for cell in row.chars() {
            let color = match cell {
                'T' => palette.text,
                'L' => palette.accent,
                'R' => palette.accent_deep,
                _ => palette.bg,
            };
            line = line.child(div().w(px(cell_px)).h(px(cell_px)).bg(gpui_color(color)));
        }
        col = col.child(line);
    }
    col
}

/// Общий прогресс. Процент этапа не является общим процентом.
/// При отсутствии live-данных оставляем явную пометку об оценке по времени.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Progress {
    Live(f64),
    Estimate(f64),
    Unknown,
}

impl Progress {
    #[must_use]
    pub fn from_snapshot(total: Option<f64>, expected: Option<i64>, left: Option<i64>) -> Self {
        if let Some(value) = total.filter(|n| n.is_finite() && (0.0..=100.0).contains(n)) {
            return Self::Live(value / 100.0);
        }
        let seconds = |n: Option<i64>| n.and_then(|v| u32::try_from(v).ok()).map(f64::from);
        match (seconds(expected), seconds(left)) {
            (Some(duration), Some(remaining)) if duration > 0.0 && remaining > 0.0 => {
                Self::Estimate((1.0 - remaining / duration).max(0.0))
            }
            _ => Self::Unknown,
        }
    }

    pub(super) fn readout(self) -> (Option<f64>, String) {
        match self {
            Self::Live(v) => (Some(v), format!("{:.0}%", (v * 100.0).round())),
            Self::Estimate(v) => (Some(v), format!("≈{:.0}%", (v * 100.0).round().min(99.0))),
            Self::Unknown => (None, "Без оценки".to_owned()),
        }
    }
}

/// Результат загрузки библиотеки и других операций без очереди.
#[must_use]
pub fn loader(
    palette: Palette,
    title: &str,
    progress: Option<f64>,
    reduced: bool,
) -> impl IntoElement {
    let source = progress
        .filter(|n| n.is_finite())
        .map_or(Progress::Unknown, |v| Progress::Live(v.clamp(0.0, 1.0)));
    conveyor(palette, title, "", source, reduced)
}

/// Конвейер очереди. Этап предоставляет движок. Завершение определяет только статус.
/// Трек заполняет доступную ширину, в неизвестном состоянии не указывает позицию.
#[must_use]
pub fn conveyor(
    p: Palette,
    title: &str,
    stage: &str,
    source: Progress,
    reduced: bool,
) -> impl IntoElement {
    let (progress, readout) = source.readout();
    let cube = progress.map(|v| cube_cell(v, false, TRACK_CELLS));
    let trail = if reduced { 0 } else { TRAIL_CELLS };
    let mut track = div().flex().w_full().h(px(16.)).items_center().gap(px(2.));
    for cell in 0..TRACK_CELLS {
        let kind = cube.map(|i| track_cell_kind(cell, i, trail));
        let color = match kind {
            Some(CellKind::Cube) if progress == Some(0.0) => p.line,
            Some(CellKind::Cube | CellKind::Done) => p.accent,
            Some(CellKind::Trail) => p.accent_deep,
            None if studio_theme::dither::filled(cell, 0, 0.5) => p.line_strong,
            _ => p.line,
        };
        let height = if !reduced && kind == Some(CellKind::Cube) {
            16.
        } else if cell % (TRACK_CELLS / 4) == 0 {
            12.
        } else {
            8.
        };
        track = track.child(div().flex_1().h(px(height)).bg(gpui_color(color)));
    }
    let stage = stage.trim();
    div()
        .flex()
        .flex_col()
        .gap(step(2))
        .p(step(3))
        .min_w(px(0.))
        .border_1()
        .border_color(gpui_color(p.line))
        .bg(gpui_color(p.bg))
        .child(
            div()
                .flex()
                .items_center()
                .gap(step(2))
                .child(cube_glyph(p, 3.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(font(2))
                        .text_ellipsis()
                        .child(title.to_owned()),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(font(1))
                        .text_color(gpui_color(p.text))
                        .child(readout),
                ),
        )
        .child(track)
        .when(!stage.is_empty(), |panel| {
            panel.child(
                div()
                    .text_size(font(1))
                    .text_color(gpui_color(p.muted))
                    .text_ellipsis()
                    .child(stage.to_owned()),
            )
        })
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
        // Старый reduced-трек останавливался на 75 % даже после завершения.
        assert_eq!(cube_cell(1.0, true, TRACK_CELLS), TRACK_CELLS - 1);
    }

    #[test]
    fn live_progress_beats_eta_and_silence_is_explicit() {
        let from = Progress::from_snapshot;
        assert_eq!(from(Some(81.0), Some(60), Some(30)), Progress::Live(0.81));
        assert_eq!(from(Some(0.0), None, None), Progress::Live(0.0));
        assert_eq!(from(None, Some(60), Some(30)), Progress::Estimate(0.5));
        assert_eq!(from(None, None, None), Progress::Unknown);
        assert_eq!(from(None, Some(60), Some(0)), Progress::Unknown);
        assert_eq!(from(Some(f64::NAN), Some(0), Some(30)), Progress::Unknown);
        assert_eq!(from(Some(101.0), None, None), Progress::Unknown);
        assert_eq!(from(None, Some(1000), Some(1)).readout().1, "≈99%");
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
