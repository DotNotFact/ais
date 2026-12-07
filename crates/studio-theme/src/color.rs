//! Цвет: RGB-структура + разбор/сборка hex.
//!
//! HEX РАЗРЕШЁН только в этом крейте (`theme/pixel.json` и зеркало в `tokens.rs`);
//! в `crates/studio-ui` hex-литералы запрещены — verify hex-gate
//! (`RUST-STUDIO-ПРОМПТ.md:220`, `crates/studio-ui/AGENTS.md`).

/// Непрозрачный цвет (sRGB, 8 бит на канал).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    /// Цвет из каналов.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Разбор `#rrggbb` (ровно 6 hex-цифр после `#`).
    ///
    /// `None` при любом отклонении от формата — парсер строгий, без пробелов
    /// и без 3-символьных сокращений (в `pixel.json` их нет).
    #[must_use]
    pub fn from_hex(hex: &str) -> Option<Self> {
        let rest = hex.strip_prefix('#')?;
        let bytes = rest.as_bytes();
        if bytes.len() != 6 || !bytes.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        let r = u8::from_str_radix(&rest[0..2], 16).ok()?;
        let g = u8::from_str_radix(&rest[2..4], 16).ok()?;
        let b = u8::from_str_radix(&rest[4..6], 16).ok()?;
        Some(Self::rgb(r, g, b))
    }

    /// Сборка `#rrggbb` (нижний регистр — формат `pixel.json`).
    #[must_use]
    pub fn to_hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Каналы как `[r, g, b]`.
    #[must_use]
    pub const fn channels(&self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_hex_parses_lowercase_and_uppercase() {
        assert_eq!(
            Color::from_hex("#d4654a"),
            Some(Color::rgb(0xd4, 0x65, 0x4a))
        );
        assert_eq!(
            Color::from_hex("#D4654A"),
            Some(Color::rgb(0xd4, 0x65, 0x4a))
        );
    }

    #[test]
    fn from_hex_rejects_malformed() {
        assert_eq!(Color::from_hex("d4654a"), None); // без '#'
        assert_eq!(Color::from_hex("#d4654"), None); // 5 цифр
        assert_eq!(Color::from_hex("#d4654ZZ"), None); // не-hex
        assert_eq!(Color::from_hex("#d4654a5"), None); // 7 цифр
        assert_eq!(Color::from_hex(""), None);
    }

    #[test]
    fn to_hex_roundtrip() {
        for hex in ["#17172b", "#f4f2f7", "#000000", "#ffffff", "#a1b2c3"] {
            let color = Color::from_hex(hex).expect("валидный hex в тесте");
            assert_eq!(color.to_hex(), hex);
        }
    }
}
