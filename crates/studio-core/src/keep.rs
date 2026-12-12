//! Штамп «★ Важно» и автоуборка — чистая часть C# `Keep.cs`:
//! видимость галереи, тема `inputs\`, сроки по датам штампов.
//! Файловый слой (keep.json, план, переносы) — studio-api.

use std::path::{Component, Path, PathBuf};

/// Медиа-расширения галереи (`Keep.MediaExt`, Keep.cs:24).
pub const MEDIA_EXTS: [&str; 9] = [
    ".png", ".jpg", ".jpeg", ".webp", ".mp4", ".webm", ".wav", ".mp3", ".glb",
];

/// Аудио-расширения: в `inputs\` не уходят никогда (Keep.cs:25).
pub const AUDIO_EXTS: [&str; 3] = [".wav", ".mp3", ".webm"];

/// Сколько файлов показывает «Результаты» (Keep.cs:27 `Shown`).
pub const SHOWN: usize = 3000;

/// Видимость в Галерее (`Visible`, Keep.cs:112–114): медиа, без `_` в имени
/// и в сегментах относительного пути.
#[must_use]
pub fn visible(ext_lower: &str, file_name: &str, rel_segments: &[String]) -> bool {
    MEDIA_EXTS.contains(&ext_lower)
        && !file_name.starts_with('_')
        && rel_segments.iter().all(|seg| !seg.starts_with('_'))
}

/// Папка «inputs» на пути к файлу и тема над ней (`InputsTopic`, Keep.cs:117–122):
/// не во входах — `None`.
#[must_use]
pub fn inputs_topic(dir: &Path) -> Option<PathBuf> {
    let mut current = Some(dir);
    while let Some(part) = current {
        // C#: Path.GetFileName(d).Equals("inputs", Ci) — имя папки, не весь путь.
        if part
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("inputs"))
        {
            return part.parent().map(Path::to_path_buf);
        }
        current = part.parent();
        // C#: цикл до корня диска (Length > 3) — родитель корня даёт None сам.
        if current.is_none() {
            break;
        }
    }
    None
}

/// Тема файла: папка входов или сама папка файла (`TopicDir`, Keep.cs:124).
#[must_use]
pub fn topic_dir(dir: &Path) -> PathBuf {
    inputs_topic(dir).unwrap_or_else(|| dir.to_path_buf())
}

/// Срок ухода файла (`Due`, Keep.cs:201–208): рождение = поздняя из
/// mtime/creation, не раньше `since`, дальше — возвраты из мусорки.
#[must_use]
pub fn due_at(
    born_unix: i64,
    since_unix: i64,
    cleaned: Option<i64>,
    returned: Option<i64>,
    days: i64,
) -> i64 {
    let mut born = born_unix.max(since_unix);
    if let Some(back) = cleaned {
        born = born.max(back);
    }
    if let Some(again) = returned {
        born = born.max(again);
    }
    born + days * 86_400
}

/// Парсинг ISO8601 «s» (`yyyy-MM-ddTHH:mm:ss`) в unix-секунды (обратная
/// сторона civil-алгоритма api). `None` — формат не тот.
#[must_use]
pub fn parse_iso_secs(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 19 || bytes.get(10) != Some(&b'T') {
        return None;
    }
    let num = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let year = num(0..4)?;
    let month = num(5..7)?;
    let day = num(8..10)?;
    let hour = num(11..13)?;
    let min = num(14..16)?;
    let sec = num(17..19)?;
    let days = days_from_civil(year, month, day)?;
    Some(days * 86_400 + hour * 3600 + min * 60 + sec)
}

fn days_from_civil(y_in: i64, m: i64, d: i64) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y_in - 1 } else { y_in };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Формат ISO8601 «s» из unix-секунд (UTC; `DateTime.ToString("s")` в штампах).
#[must_use]
pub fn format_iso(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_from_days(z_in: i64) -> (i64, u32, u32) {
    let z = z_in + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Сегменты относительного пути как строки (для `visible` и библиотеки).
#[must_use]
pub fn path_segments(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_port() {
        assert!(visible(".png", "a.png", &["Images".into(), "T".into()]));
        assert!(!visible(".txt", "a.txt", &["Images".into()]));
        assert!(!visible(".png", "_draft.png", &["Images".into()]));
        assert!(!visible(
            ".png",
            "a.png",
            &["Images".into(), "_takes".into()]
        ));
    }

    #[test]
    fn inputs_topic_finds_segment() {
        let dir = Path::new("D:\\AI\\output\\Images\\T\\inputs\\sub");
        assert_eq!(
            inputs_topic(dir).map(|p| p.to_string_lossy().replace('\\', "/")),
            Some("D:/AI/output/Images/T".to_owned())
        );
        assert_eq!(inputs_topic(Path::new("D:\\AI\\output\\Images\\T")), None);
        let case = Path::new("D:\\AI\\output\\Images\\T\\INPUTS");
        assert!(inputs_topic(case).is_some());
    }

    #[test]
    fn due_at_uses_latest_birth() {
        // born позже since; cleaned позже born — неделя с возврата.
        assert_eq!(due_at(100, 50, None, None, 7), 100 + 7 * 86_400);
        assert_eq!(due_at(100, 500, None, None, 7), 500 + 7 * 86_400);
        assert_eq!(due_at(100, 50, Some(1000), None, 7), 1000 + 7 * 86_400);
        assert_eq!(
            due_at(100, 50, Some(1000), Some(2000), 7),
            2000 + 7 * 86_400
        );
    }

    #[test]
    fn iso_roundtrip() {
        let secs = parse_iso_secs("2026-12-12T10:00:00").expect("парсится");
        assert_eq!(format_iso(secs), "2026-12-12T10:00:00");
        assert_eq!(parse_iso_secs("битый"), None);
        assert_eq!(parse_iso_secs("2026-13-01T00:00:00"), None);
        assert_eq!(parse_iso_secs(&format_iso(0)), Some(0));
    }
}
