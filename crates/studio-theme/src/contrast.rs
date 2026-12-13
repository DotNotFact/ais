//! Контраст по WCAG 2.1: относительная яркость и коэффициент контраста.
//!
//! Пороги — `pixel.json contrast` (`RUST-STUDIO-ПРОМПТ.md:585–589`):
//! текст ≥ 4.5, границы/крупный/фокус ≥ 3.0; все пары × 2 темы проверяются
//! тестом. Палитра и акцент — v6 (tessl+rust; гейт витрины `tools/audit.py`,
//! 37 пар PASS, минимум текста 4.41→пары ниже).

use crate::color::Color;
use crate::tokens::{
    CONTRAST_BORDER_FOCUS_MIN, CONTRAST_TEXT_MIN, ContrastPair, Palette, Status, Theme,
};

/// Относительная яркость sRGB-цвета (WCAG 2.1, формула relative luminance:
/// sRGB → линейный канал, веса 0.2126/0.7152/0.0722).
#[must_use]
pub fn luminance(color: Color) -> f64 {
    fn linear(channel: u8) -> f64 {
        let s = f64::from(channel) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// Коэффициент контраста (WCAG 2.1): `(L_ярче + 0.05) / (L_темнее + 0.05)`.
#[must_use]
pub fn contrast_ratio(a: Color, b: Color) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Роль пары для порога: `Text` → `CONTRAST_TEXT_MIN` (4.5),
/// `BorderOrFocus` → `CONTRAST_BORDER_FOCUS_MIN` (3.0).
///
/// Текст/приглушённый текст — текст; линии, акценты, статусы — границы
/// и крупный текст (`RUST-STUDIO-ПРОМПТ.md:586`, `<design_system>` §1,
/// строка 175).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PairRole {
    Text,
    BorderOrFocus,
}

/// Роль пары по её левой половине (`text`/`muted` → Text;
/// `line`/`accent`/`ok`/`err` → `BorderOrFocus`).
#[must_use]
pub fn pair_role(pair: &ContrastPair<'_>) -> PairRole {
    match pair.left {
        "text" | "muted" => PairRole::Text,
        _ => PairRole::BorderOrFocus,
    }
}

/// Разрешение пары в конкретную тему (`RUST-STUDIO-ПРОМПТ.md:588`:
/// «пары статусов резолвятся per-theme»).
///
/// Левая половина: палитра
/// (`text`/`muted`/`line`) или токен (`accent`/`ok`/`err`); правая:
/// `bg`/`surface` палитры. `None` — половина неизвестна.
#[must_use]
pub fn resolve_pair(pair: &ContrastPair<'_>, theme: Theme) -> Option<(Color, Color)> {
    let palette = Palette::for_theme(theme);
    let fg = match pair.left {
        "text" => palette.text,
        "muted" => palette.muted,
        "line" => palette.line,
        "line-strong" => palette.line_strong,
        "accent" => palette.accent,
        "ok" => Status::Ok.color(theme),
        "err" => Status::Err.color(theme),
        _ => return None,
    };
    let bg = match pair.right {
        "bg" => palette.bg,
        "surface" => palette.surface,
        _ => return None,
    };
    Some((fg, bg))
}

/// Результат проверки одной пары в одной теме.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairCheck<'a> {
    pub pair: &'a str,
    pub theme: Theme,
    pub role: PairRole,
    pub ratio: f64,
    pub min: f64,
}

impl PairCheck<'_> {
    /// Пара прошла порог своей роли.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.ratio >= self.min
    }
}

/// Проверка одной пары (`RUST-STUDIO-ПРОМПТ.md:587`).
#[must_use]
pub fn check_pair<'a>(pair: &'a ContrastPair<'_>, theme: Theme) -> Option<PairCheck<'a>> {
    let (fg, bg) = resolve_pair(pair, theme)?;
    let role = pair_role(pair);
    let min = match role {
        PairRole::Text => CONTRAST_TEXT_MIN,
        PairRole::BorderOrFocus => CONTRAST_BORDER_FOCUS_MIN,
    };
    Some(PairCheck {
        pair: pair.raw,
        theme,
        role,
        ratio: contrast_ratio(fg, bg),
        min,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::CONTRAST_PAIRS;

    /// Точность сравнения float-коэффициентов.
    const EPS: f64 = 1e-6;

    #[test]
    fn luminance_endpoints() {
        // WCAG: чистый чёрный → 0, чистый белый → 1.
        assert!(luminance(Color::rgb(0, 0, 0)).abs() < EPS);
        assert!((luminance(Color::rgb(255, 255, 255)) - 1.0).abs() < EPS);
    }

    #[test]
    fn contrast_ratio_black_white_is_21() {
        let ratio = contrast_ratio(Color::rgb(0, 0, 0), Color::rgb(255, 255, 255));
        assert!((ratio - 21.0).abs() < 1e-4);
        // Симметричность и единичная граница.
        let reversed = contrast_ratio(Color::rgb(255, 255, 255), Color::rgb(0, 0, 0));
        assert!((reversed - ratio).abs() < EPS);
        let same = contrast_ratio(Color::rgb(0x17, 0x17, 0x2b), Color::rgb(0x17, 0x17, 0x2b));
        assert!((same - 1.0).abs() < EPS);
    }

    #[test]
    fn known_wcag_example() {
        // #767676 на белом — классический минимум AA 4.54:1.
        let gray = Color::from_hex("#767676").expect("hex в тесте");
        let ratio = contrast_ratio(gray, Color::rgb(255, 255, 255));
        assert!((ratio - 4.54).abs() < 0.01);
    }

    #[test]
    fn all_pairs_pass_in_both_themes() {
        // v6: 12 пар × 2 темы = 24 проверки, 0 падений (audit.py 37 пар PASS).
        let mut total = 0;
        for raw in CONTRAST_PAIRS {
            let pair = ContrastPair::parse(raw).expect("пара из contrast.pairs валидна");
            for theme in [Theme::Dark, Theme::Light] {
                let check = check_pair(&pair, theme).expect("пара резолвится");
                assert!(
                    check.passed(),
                    "{} в {:?}: {:.3} < {:.1}",
                    check.pair,
                    check.theme,
                    check.ratio,
                    check.min
                );
                total += 1;
            }
        }
        assert_eq!(total, CONTRAST_PAIRS.len() * 2);
    }

    #[test]
    fn minimum_ratio_matches_v6_claim() {
        // v6 DESIGN.md: on-accent/rust 5.78 (dark) / 5.57 (light на белом);
        // accent/bg светлой темы на #f4f2ef обязан оставаться ≥ 4.5.
        let pair = ContrastPair::parse("accent/bg").expect("валидная пара");
        let check = check_pair(&pair, Theme::Light).expect("резолвится");
        assert!(
            check.ratio >= 4.5,
            "light accent/bg = {:.4}, ожидается ≥ 4.5 (v6)",
            check.ratio
        );
        assert!(
            (check.min - CONTRAST_BORDER_FOCUS_MIN).abs() < EPS,
            "порог границ = {}, ожидается {}",
            check.min,
            CONTRAST_BORDER_FOCUS_MIN
        );
    }

    #[test]
    fn text_pairs_use_text_threshold() {
        for raw in ["text/bg", "muted/surface"] {
            let pair = ContrastPair::parse(raw).expect("валидная пара");
            let check = check_pair(&pair, Theme::Dark).expect("резолвится");
            assert_eq!(check.role, PairRole::Text);
            assert!((check.min - CONTRAST_TEXT_MIN).abs() < EPS);
        }
    }

    #[test]
    fn unknown_halves_resolve_to_none() {
        // Формат валиден, но правая половина неизвестна → резолв отказывает.
        let pair = ContrastPair::parse("text/nope").expect("формат пары валиден");
        assert!(resolve_pair(&pair, Theme::Dark).is_none());
        // Невалидный формат (нет '/' или пустая половина) → parse отказывает.
        assert!(ContrastPair::parse("textbg").is_none());
        assert!(ContrastPair::parse("/bg").is_none());
        assert!(ContrastPair::parse("text/").is_none());
    }
}
