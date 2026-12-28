//! Проверка загруженного файла: SHA-256 + размер (PHOTO.1; тикет 4.5).
//!
//! Тикет 4.5 (`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`:634), дословно:
//! «Проверка: SHA-256 + размер файла после скачивания». Хеш и размер берутся
//! из каталога; `None` — честное «неизвестно» (у реальных кандидатов
//! PACK-INVENTORY хеши/размеры не доказаны НИГДЕ): движок хеш НЕ выдумывает и
//! НЕ молча пропускает — статус проверки входит в результат
//! ([`Verification::hash`]), политику установки без проверенного хеша
//! определяет [`crate::install`] (решение PHOTO.1 в `docs/decisions.md`).
//!
//! SHA-256 — `sha2::Sha256` (та же библиотека, что studio-core: Lab.Promote).
//! Чистая функция на файле; паник в либах нет (AGENTS.md корня).

use std::fs::File;
use std::io::Read;
use std::path::Path;

use sha2::{Digest, Sha256};
use thiserror::Error;

/// Размер блока чтения: технический параметр копирования, НЕ параметр студии
/// (правило «числа только в конфиге» — AGENTS.md корня: о параметрах студии:
/// порты, таймауты, пороги; прецедент констант-реализации — `SCHEMA_VERSION`
/// studio-market, `AIS_LAYOUT_DIRS` studio-core).
const VERIFY_CHUNK: usize = 64 * 1024;

/// Статус проверки хеша: честный итог «проверен / неизвестен» (mismatch — ошибка).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HashStatus {
    /// Хеш из каталога совпал с вычисленным.
    Verified,
    /// Хеш в каталоге неизвестен (`unknown`): проверка НЕ выполнялась.
    /// Установка без проверенного хеша — политика [`crate::install::install_component`]
    /// (решение PHOTO.1: флаг в результате, молчаливого пропуска нет).
    Unknown,
}

/// Статус проверки размера.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SizeStatus {
    /// Размер файла совпал с каталогом.
    Verified,
    /// Размер в каталоге неизвестен (`unknown`): проверка НЕ выполнялась.
    Unknown,
}

/// Результат проверки файла: что именно проверено, а что честно неизвестно.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verification {
    /// Статус хеша.
    pub hash: HashStatus,
    /// Статус размера.
    pub size: SizeStatus,
    /// Фактический размер файла в байтах (файл прочитан полностью — факт,
    /// не оценка; для UI-прогресса и отчёта).
    pub actual_bytes: u64,
}

/// Ошибки проверки: «что случилось + что сделать» (правила крейта).
/// Мismatch — ошибка (тикет 4.5 `DoD`: «SHA mismatch → ошибка, ретрай»);
/// ретрай и лимит — [`crate::install::MAX_VERIFY_RETRIES`].
#[derive(Debug, Error)]
pub enum VerifyError {
    /// Файл не читается: проверить путь и права (диск полон? файл удалён?).
    #[error("проверяемый файл не читается ({path}): {reason}")]
    Io {
        /// Путь файла.
        path: String,
        /// Причина ОС.
        reason: String,
    },
    /// Размер не совпал с каталогом: файл повреждён или докачка дала мусор —
    /// скачать заново (ретрай — [`crate::install`]).
    #[error("размер файла {path} не совпал: фактически {actual} байт, каталог требует {expected}")]
    SizeMismatch {
        /// Путь файла.
        path: String,
        /// Фактический размер.
        actual: u64,
        /// Ожидаемый размер (каталог).
        expected: u64,
    },
    /// Хеш не совпал с каталогом: файл повреждён — скачать заново (ретрай —
    /// [`crate::install`]); UIX §8.5: `ErrorCard` «Контрольная сумма не совпадает.
    /// Файл повреждён. [Скачать заново]».
    #[error(
        "хеш файла {path} не совпал: вычислен {actual}, каталог требует {expected} — файл повреждён"
    )]
    HashMismatch {
        /// Путь файла.
        path: String,
        /// Фактический sha256 (hex).
        actual: String,
        /// Ожидаемый sha256 (каталог).
        expected: String,
    },
}

/// Проверка файла: sha256 + размер против ожиданий каталога.
///
/// `expected_sha256`/`expected_size` — `None`, когда каталог честен («unknown»):
/// соответствующая проверка не выполняется, а статус — [`HashStatus::Unknown`] /
/// [`SizeStatus::Unknown`] (молчаливого «прошено» нет). Ошибки — только при
/// ИЗВЕСТНЫХ ожиданиях и несовпадении; файл читается один раз (стриминг:
/// большой файл не загружается в память целиком).
///
/// # Errors
/// [`VerifyError::Io`] (файл не читается), [`VerifyError::SizeMismatch`] или
/// [`VerifyError::HashMismatch`] — при известных ожиданиях и несовпадении.
pub fn verify_file(
    path: &Path,
    expected_sha256: Option<&str>,
    expected_size: Option<u64>,
) -> Result<Verification, VerifyError> {
    let mut file = File::open(path).map_err(|e| VerifyError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; VERIFY_CHUNK];
    let mut actual_bytes: u64 = 0;
    loop {
        let read = file.read(&mut buffer).map_err(|e| VerifyError::Io {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        actual_bytes += read as u64;
    }
    if let Some(expected) = expected_size {
        if actual_bytes != expected {
            return Err(VerifyError::SizeMismatch {
                path: path.display().to_string(),
                actual: actual_bytes,
                expected,
            });
        }
    }
    let hash = if let Some(expected) = expected_sha256 {
        let actual = format!("{:x}", hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            return Err(VerifyError::HashMismatch {
                path: path.display().to_string(),
                actual,
                expected: expected.to_owned(),
            });
        }
        HashStatus::Verified
    } else {
        HashStatus::Unknown
    };
    let size = if expected_size.is_some() {
        SizeStatus::Verified
    } else {
        SizeStatus::Unknown
    };
    Ok(Verification {
        hash,
        size,
        actual_bytes,
    })
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// Временный файл проверки: свежий, не трогает данные владельца (идиома
    /// тестов репозитория — `std::env::temp_dir` + уникальное имя).
    fn temp_file(tag: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "studio-installer-verify-{tag}-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let mut file = std::fs::File::create(&path).expect("временный файл создаётся");
        file.write_all(bytes).expect("запись фикстуры");
        file.sync_all().expect("синхронизация");
        path
    }

    #[test]
    fn known_hash_and_size_verify_to_verified() {
        // Хеш и размер из каталога совпадают — Verification::Verified (тикет 4.5).
        let bytes = b"flux2-klein fixture".to_vec();
        let expected = format!("{:x}", Sha256::digest(&bytes));
        let path = temp_file("ok", &bytes);
        let v = verify_file(&path, Some(&expected), Some(bytes.len() as u64)).expect("проверка");
        assert_eq!(v.hash, HashStatus::Verified);
        assert_eq!(v.size, SizeStatus::Verified);
        assert_eq!(v.actual_bytes, bytes.len() as u64);
        std::fs::remove_file(&path).expect("уборка");
    }

    #[test]
    fn hash_mismatch_is_an_error_with_both_hashes() {
        // SHA mismatch → ошибка (тикет 4.5 DoD); сообщение — «что случилось».
        let bytes = b"corrupted fixture".to_vec();
        let expected = format!("{:x}", Sha256::digest(b"other bytes"));
        let path = temp_file("mismatch", &bytes);
        let err = verify_file(&path, Some(&expected), None).unwrap_err();
        match err {
            VerifyError::HashMismatch {
                actual,
                expected: e,
                ..
            } => {
                assert_eq!(actual, format!("{:x}", Sha256::digest(&bytes)));
                assert_eq!(e, expected);
            }
            other => panic!("ожидался HashMismatch, получено: {other:?}"),
        }
        std::fs::remove_file(&path).expect("уборка");
    }

    #[test]
    fn size_mismatch_is_an_error() {
        // Размер не совпал (хеш неизвестен) — ошибка; докачка дала мусор.
        let bytes = vec![7u8; 10];
        let path = temp_file("size", &bytes);
        let err = verify_file(&path, None, Some(999)).unwrap_err();
        assert!(
            matches!(err, VerifyError::SizeMismatch { actual, expected, .. }
                if actual == 10 && expected == 999),
            "ожидался SizeMismatch, получено: {err}"
        );
        std::fs::remove_file(&path).expect("уборка");
    }

    #[test]
    fn unknown_hash_and_size_are_honest_not_verified() {
        // Ни хеш, ни размер не известны — ничего не «проверено», но статус честный
        // Unknown, а не молчаливый «прошено»: хеш не выдуман и не подменён.
        let bytes = b"unknown expectations".to_vec();
        let path = temp_file("unknown", &bytes);
        let v = verify_file(&path, None, None).expect("проверка без ожиданий");
        assert_eq!(
            v.hash,
            HashStatus::Unknown,
            "хеш не выдуман и не «проверен»"
        );
        assert_eq!(v.size, SizeStatus::Unknown);
        assert_eq!(v.actual_bytes, bytes.len() as u64, "факт размера — есть");
        std::fs::remove_file(&path).expect("уборка");
    }

    #[test]
    fn missing_file_is_an_io_error() {
        let path = std::env::temp_dir().join(format!(
            "studio-installer-verify-missing-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let err = verify_file(&path, None, None).unwrap_err();
        assert!(matches!(err, VerifyError::Io { .. }), "{err}");
    }
}
