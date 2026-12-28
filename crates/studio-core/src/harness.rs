//! Чистые строительные блоки генератора harness: упаковка манифеста в ZIP.
//!
//! Свой минимальный ZIP (метод STORED, без сжатия) потому, что zip-крейта в
//! зависимостях workspace нет, а нужен ровно набор текстовых файлов. Формат:
//! локальные заголовки + центральный каталог + end-of-central-directory.
//!
//! **Детерминизм обязателен:** тот же манифест даёт байт-в-байт тот же архив.
//! Поэтому дата/время фиксированы (1980-01-01, минимум ZIP), extra-полей нет,
//! порядок файлов задаёт вызывающий (манифест уже отсортирован по пути).

use thiserror::Error;

/// Ошибка сборки архива: манифест не влезает в лимиты `ZIP32`.
#[derive(Debug, Error)]
pub enum ZipError {
    /// Файл или архив целиком больше `ZIP32` (4 ГБ) либо файлов > 65535.
    #[error("манифест слишком большой для ZIP: {0}")]
    TooLarge(String),
}

/// Сигнатуры ZIP (little-endian: «PK» + байты).
const SIG_LOCAL: u32 = 0x0403_4B50;
const SIG_CENTRAL: u32 = 0x0201_4B50;
const SIG_END: u32 = 0x0605_4B50;
/// Версия ZIP 2.0: метод STORED поддерживает любой разборщик.
const VERSION: u16 = 20;
/// Флаг UTF-8 в именах (бит 11).
const FLAG_UTF8: u16 = 0x0800;
/// Дата DOS: 1980-01-01 = ((1980-1980)<<9) | (1<<5) | 1.
const DOS_DATE: u16 = 0x0021;

fn push_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// CRC-32 (IEEE 802.3, отражённый полином 0xEDB88320) — обязательная сумма ZIP.
#[must_use]
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Собирает ZIP (STORED) из пар «путь в архиве → текст».
///
/// Порядок записей = порядок входа; вызывающий передаёт уже отсортированный
/// манифест. Пустой список даёт валидный пустой архив.
///
/// # Errors
///
/// [`ZipError::TooLarge`] — файл, архив или число файлов превышают лимиты ZIP32.
pub fn zip_store(files: &[(String, String)]) -> Result<Vec<u8>, ZipError> {
    let count = u16::try_from(files.len())
        .map_err(|_| ZipError::TooLarge(format!("файлов больше 65535: {}", files.len())))?;
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, content) in files {
        let data = content.as_bytes();
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len())
            .map_err(|_| ZipError::TooLarge(format!("имя файла длиннее 65535 байт: {name}")))?;
        let size = u32::try_from(data.len())
            .map_err(|_| ZipError::TooLarge(format!("файл больше 4 ГиБ: {name}")))?;
        let offset = u32::try_from(out.len())
            .map_err(|_| ZipError::TooLarge(format!("архив больше 4 ГиБ после {name}")))?;
        let crc = crc32(data);

        push_u32(&mut out, SIG_LOCAL);
        push_u16(&mut out, VERSION);
        push_u16(&mut out, FLAG_UTF8);
        push_u16(&mut out, 0); // метод: STORED
        push_u16(&mut out, 0); // время
        push_u16(&mut out, DOS_DATE);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, name_len);
        push_u16(&mut out, 0); // extra
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);

        push_u32(&mut central, SIG_CENTRAL);
        push_u16(&mut central, VERSION); // кем создан
        push_u16(&mut central, VERSION); // нужен для чтения
        push_u16(&mut central, FLAG_UTF8);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, DOS_DATE);
        push_u32(&mut central, crc);
        push_u32(&mut central, size);
        push_u32(&mut central, size);
        push_u16(&mut central, name_len);
        push_u16(&mut central, 0); // extra
        push_u16(&mut central, 0); // comment
        push_u16(&mut central, 0); // диск
        push_u16(&mut central, 0); // внутренние атрибуты
        push_u32(&mut central, 0); // внешние атрибуты
        push_u32(&mut central, offset);
        central.extend_from_slice(name_bytes);
    }
    let central_offset = u32::try_from(out.len())
        .map_err(|_| ZipError::TooLarge("архив больше 4 ГиБ".to_string()))?;
    let central_size = u32::try_from(central.len())
        .map_err(|_| ZipError::TooLarge("каталог архива больше 4 ГиБ".to_string()))?;
    out.extend_from_slice(&central);
    push_u32(&mut out, SIG_END);
    push_u16(&mut out, 0); // номер диска
    push_u16(&mut out, 0); // диск каталога
    push_u16(&mut out, count); // записей на диске
    push_u16(&mut out, count); // записей всего
    push_u32(&mut out, central_size);
    push_u32(&mut out, central_offset);
    push_u16(&mut out, 0); // комментарий
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Минимальный читатель: идёт по центральному каталогу и возвращает
    /// (имя, содержимое) в порядке записей.
    fn unzip(bytes: &[u8]) -> Vec<(String, String)> {
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let end = bytes.len() - 22;
        assert_eq!(u32_at(end), SIG_END, "end-of-central-directory на конце");
        let count = u16_at(end + 10);
        let mut at = u32_at(end + 16) as usize;
        let mut out = Vec::new();
        for _ in 0..count {
            assert_eq!(u32_at(at), SIG_CENTRAL);
            let crc = u32_at(at + 16);
            let size = u32_at(at + 24) as usize;
            let name_len = u16_at(at + 28) as usize;
            let offset = u32_at(at + 42) as usize;
            let name =
                String::from_utf8(bytes[at + 46..at + 46 + name_len].to_vec()).expect("utf8");
            let local_name = u16_at(offset + 26) as usize;
            let start = offset + 30 + local_name;
            let data = &bytes[start..start + size];
            assert_eq!(crc, crc32(data), "crc сходится у {name}");
            out.push((name, String::from_utf8(data.to_vec()).expect("utf8")));
            at += 46 + name_len;
        }
        out
    }

    #[test]
    fn crc32_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn zip_roundtrip_and_order() {
        let files = vec![
            ("AGENTS.md".to_string(), "# правила\n".to_string()),
            (
                "skills/a/SKILL.md".to_string(),
                "---\nname: a\n---\n".to_string(),
            ),
        ];
        let bytes = zip_store(&files).expect("архив собирается");
        assert_eq!(&bytes[..2], b"PK", "сигнатура ZIP");
        assert_eq!(unzip(&bytes), files, "содержимое и порядок сохраняются");
    }

    #[test]
    fn zip_is_deterministic() {
        let files = vec![("a.md".to_string(), "текст".to_string())];
        let first = zip_store(&files).expect("архив");
        let second = zip_store(&files).expect("архив повторно");
        assert_eq!(first, second, "тот же манифест - те же байты");
    }

    #[test]
    fn empty_manifest_is_a_valid_empty_zip() {
        let bytes = zip_store(&[]).expect("пустой архив");
        assert_eq!(bytes.len(), 22, "только end-of-central-directory");
        assert!(unzip(&bytes).is_empty(), "пустой архив: извлечение пусто");
    }
}
