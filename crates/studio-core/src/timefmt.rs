//! Единый ISO-штамп «s» (C# `DateTime.Now.ToString("s")`, UTC) на весь workspace.
//!
//! Раньше алгоритм жил тремя копиями (studio-queue, studio-api `read`, studio-cli `lab`) —
//! NIT-2 фазы 6.0b: унификация здесь, потребители зовут [`now_iso`]. Форматирование одно —
//! [`crate::keep::format_iso`] (тот же алгоритм Hinnant, тест на известной дате в keep).

use std::time::SystemTime;

/// Текущее время в формате «s» ISO 8601 (Queue.cs:127 `Added = DateTime.Now` → «s»).
#[must_use]
pub fn now_iso() -> String {
    crate::keep::format_iso(unix_now())
}

/// UNIX-секунды сейчас (0 при системных часах раньше эпохи).
#[must_use]
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// ISO-штамп «s» из произвольного системного времени (для `created` карточки из метаданных файла).
#[must_use]
pub fn format_iso_at(at: SystemTime) -> String {
    let secs = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    crate::keep::format_iso(i64::try_from(secs).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn now_iso_shape_is_s_format() {
        let s = now_iso();
        assert_eq!(s.len(), 19, "формат «s»: {s}");
        assert_eq!(s.as_bytes()[4], b'-');
        assert_eq!(s.as_bytes()[10], b'T');
        assert!(unix_now() > 0);
        assert_eq!(format_iso_at(SystemTime::UNIX_EPOCH), "1970-01-01T00:00:00");
    }
}
