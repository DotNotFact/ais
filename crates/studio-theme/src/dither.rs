//! Дизер 4×4 Bayer — предрассчитанный паттерн, не шейдер
//! (`RUST-STUDIO-ПРОМПТ.md:193`, `:576` `dither.pattern: "bayer4x4"`;
//! `Котик.txt:23` — «The edge dissolves in a 4×4 Bayer dither»).
//!
//! Матрица — стандартная ordered-dither матрица Бейера (рекурсивная
//! конструкция `B1 → B2 → B4`, `B_{2n} = [[4B+0, 4B+2], [4B+3, 4B+1]]`).
//! В брифе «Котик» задано только имя паттерна (чисел там нет — ASSUMPTION
//! в отчёте фазы 5); рекурсивная конструкция Бейера единственна и
//! воспроизводима. Порог ячейки — `(value + 0.5) / 16` (стандартная
//! формула ordered dithering: 16 уровней, центр интервала).

use crate::color::Color;

/// Матрица Бейера 4×4 — значения 0..15, стандартная рекурсивная конструкция
/// (`RUST-STUDIO-ПРОМПТ.md:193`, `:576`; `Котик.txt:23`).
pub const BAYER_4X4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Число уровней дизера: 4×4 = 16 (производно от размера матрицы).
pub const LEVELS: usize = 16;

/// Порог ячейки `(x, y)`: `(BAYER[y % 4][x % 4] + 0.5) / 16` — стандартная
/// формула ordered dithering; тайлится по модулю 4.
#[must_use]
pub fn threshold(x: usize, y: usize) -> f64 {
    let value = f64::from(BAYER_4X4[y % 4][x % 4]);
    (value + 0.5) / 16.0 // LEVELS = 4×4 = 16
}

/// Зазначена ли клетка `(x, y)` при покрытии `coverage ∈ [0.0, 1.0]`.
///
/// `coverage` — доля закрашенных клеток тайла (0 → ничего, 1 → всё);
/// сравнение строгое: `threshold < coverage`. Максимум порога
/// `(15 + 0.5) / 16 = 0.96875 < 1`, поэтому при `coverage = 1`
/// закрашивается всё — свойство полного покрытия.
#[must_use]
pub fn filled(x: usize, y: usize, coverage: f64) -> bool {
    threshold(x, y) < coverage
}

/// Дизер-переход между двумя цветами.
///
/// Клетка принимает РОВНО один из
/// цветов (`from` при `t ≤ threshold`, иначе `to`) — смешшивания нет,
/// «никогда не сглаживать» (`RUST-STUDIO-ПРОМПТ.md:191`; край растворяется
/// дизером, `Котик.txt:23`).
#[must_use]
pub fn transition(from: Color, to: Color, x: usize, y: usize, t: f64) -> Color {
    if filled(x, y, t) { to } else { from }
}

/// Число закрашенных клеток в тайле 4×4 при покрытии `coverage`
/// (предрассчитанная статистика для тестов и прогресс-баров).
#[must_use]
pub fn filled_count(coverage: f64) -> usize {
    let mut count = 0;
    for y in 0..4 {
        for x in 0..4 {
            if filled(x, y, coverage) {
                count += 1;
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_is_exact_standard_bayer4x4() {
        // Значения = стандартная рекурсивная конструкция Бейера (Котик.txt:23
        // задаёт только имя паттерна; см. ASSUMPTIONS в отчёте).
        assert_eq!(
            BAYER_4X4,
            [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5],]
        );
        // Все значения 0..15 встречаются ровно один раз.
        let mut seen = [false; 16];
        for row in BAYER_4X4 {
            for cell in row {
                seen[usize::from(cell)] = true;
            }
        }
        assert!(seen.iter().all(|&used| used));
    }

    #[test]
    fn threshold_formula_and_tiling() {
        // (0 + 0.5) / 16 = 0.03125; BAYER[3][3] = 5 → (5 + 0.5) / 16 = 0.34375.
        assert!((threshold(0, 0) - 0.03125).abs() < 1e-12);
        assert!((threshold(3, 3) - (5.5 / 16.0)).abs() < 1e-12);
        // Тайлинг по модулю 4.
        assert!((threshold(4, 1) - threshold(0, 1)).abs() < 1e-12);
        assert!((threshold(1, 5) - threshold(1, 1)).abs() < 1e-12);
        // Максимум порога < 1 (иначе coverage=1 не закрасил бы всё).
        let mut max = 0.0f64;
        for y in 0..4 {
            for x in 0..4 {
                max = max.max(threshold(x, y));
            }
        }
        assert!(max < 1.0);
        assert!((max - 0.96875).abs() < 1e-12);
    }

    #[test]
    fn coverage_endpoints() {
        // coverage = 0 → ничего; coverage = 1 → всё.
        for y in 0..8 {
            for x in 0..8 {
                assert!(!filled(x, y, 0.0));
                assert!(filled(x, y, 1.0));
            }
        }
    }

    #[test]
    fn each_tile_has_exact_k_cells_at_k_over_16() {
        // Свойство Бейера: при coverage = k/16 ровно k клеток тайла.
        for k in 0..=16u32 {
            let coverage = f64::from(k) / 16.0;
            assert_eq!(
                filled_count(coverage),
                usize::try_from(k).expect("k ≤ 16 в тесте"),
                "k = {k}"
            );
        }
    }

    #[test]
    fn filled_set_is_monotone_in_coverage() {
        // Вложенность: если клетка залита при c1, она залита и при c2 ≥ c1.
        for y in 0..4 {
            for x in 0..4 {
                let mut prev = false;
                for step in 0..=16u32 {
                    let coverage = f64::from(step) / 16.0;
                    let now = filled(x, y, coverage);
                    assert!(
                        !prev || now,
                        "монотонность нарушена при ({x}, {y}), k = {step}"
                    );
                    prev = now;
                }
            }
        }
    }

    #[test]
    fn transition_uses_exactly_two_colors() {
        // Дизер — не сглаживание: на выходе РОВНО from или to.
        let from = Color::rgb(0x17, 0x17, 0x2b); // ночной индиго (pixel.json palettes.dark.bg)
        let to = Color::rgb(0xf4, 0xf2, 0xf7); // дневной бледно-лавандовый (palettes.light.bg)
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for y in 0..4 {
                for x in 0..4 {
                    let cell = transition(from, to, x, y, t);
                    assert!(cell == from || cell == to);
                }
            }
        }
        // t = 0 → всё from; t = 1 → всё to.
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(transition(from, to, x, y, 0.0), from);
                assert_eq!(transition(from, to, x, y, 1.0), to);
            }
        }
    }
}
