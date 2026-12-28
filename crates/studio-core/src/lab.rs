//! Песочница промптов — чистая часть C# `Lab.cs`: разбор имени кандидата
//! (`<цель>.v<N>.md`), счёт вердиктов по карточкам, разбор `cases.json`,
//! SHA-256 содержимого.
//!
//! Файловый слой (скан каталогов, копирование, бэкапы) —
//! фасад studio-api, как у keep/reviews.

use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

/// Кандидат промпта (`Lab.Candidate`, Lab.cs:18): файл в `labs\\prompts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Имя без расширения («image.v9») — ключ CLI/MCP-команд.
    pub name: String,
    /// Целевой файл («image.md»).
    pub target: String,
    /// Номер версии из имени (не распарсился в `i64` — 0, как `int.TryParse` в C#).
    pub version: i64,
    /// Полный путь к файлу кандидата.
    pub path: PathBuf,
}

/// Разбор имени файла кандидата — эквивалент regex `^(?<t>.+)\\.v(?<v>\\d+)\\.md$`
/// (Lab.cs:16): `(имя без .md, цель, версия)`. Не кандидат — `None`.
#[must_use]
pub fn parse_candidate_name(file_name: &str) -> Option<(String, String, i64)> {
    let stem = file_name.strip_suffix(".md")?;
    let pos = stem.rfind(".v")?;
    let (target_base, version_text) = stem.split_at(pos);
    if target_base.is_empty() || version_text.len() < 3 {
        return None;
    }
    let digits = &version_text[2..];
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let version = digits.parse::<i64>().unwrap_or(0);
    Some((stem.to_owned(), format!("{target_base}.md"), version))
}

/// Кандидат по пути к файлу (`Lab.Parse`, Lab.cs:31–35).
#[must_use]
pub fn parse_candidate(path: &Path) -> Option<Candidate> {
    let file_name = path.file_name()?.to_string_lossy();
    let (name, target, version) = parse_candidate_name(&file_name)?;
    Some(Candidate {
        name,
        target,
        version,
        path: path.to_path_buf(),
    })
}

/// Файл — кандидат на замену промпта `target` (`Lab.IsCandidateOf`, Lab.cs:38–39):
/// `clean.v2.md` — кандидат для `clean.md`.
#[must_use]
pub fn is_candidate_of(path: &Path, target: &str) -> bool {
    parse_candidate(path).is_some_and(|c| c.target == target)
}

/// Счёт кандидата по карточкам «Сравнить» (`Lab.Tally`, Lab.cs:167–184):
/// вердикты пар `a` — текущий, `b` — кандидат.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    /// Лучше текущий (`a`).
    pub a: i64,
    /// Лучше кандидата (`b`).
    pub b: i64,
    /// Одинаково (`equal`).
    pub equal: i64,
    /// Оба плохо (`both-bad`).
    pub bad: i64,
    /// Карточек кандидата всего.
    pub reviews: i64,
}

/// Подсчёт по документам карточек (только объекты с `lab.candidate == cand`).
#[must_use]
pub fn tally(docs: &[Value], cand: &str) -> Tally {
    let mut total = Tally::default();
    for doc in docs.iter().filter(|d| d.is_object()) {
        let marked = doc
            .get("lab")
            .and_then(|lab| lab.get("candidate"))
            .and_then(Value::as_str);
        if marked != Some(cand) {
            continue;
        }
        total.reviews += 1;
        if let Some(pairs) = doc.get("pairs").and_then(Value::as_array) {
            for pair in pairs {
                match pair.get("verdict").and_then(Value::as_str) {
                    Some("a") => total.a += 1,
                    Some("b") => total.b += 1,
                    Some("equal") => total.equal += 1,
                    Some("both-bad") => total.bad += 1,
                    _ => {}
                }
            }
        }
    }
    total
}

/// Разбор `cases.json` (`Lab.Cases`, Lab.cs:76–87, чистая часть): только объекты,
/// битый JSON или не массив — пустой список (песочница «пустая», не ошибка).
#[must_use]
pub fn parse_cases(text: &str) -> Vec<Value> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    value.as_array().map_or_else(Vec::new, |arr| {
        arr.iter()
            .filter(|item| item.is_object())
            .cloned()
            .collect()
    })
}

/// SHA-256 содержимого — hex строчными (`Lab.Sha256`, Lab.cs:73).
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Короткий SHA для консоли (`Lab.Short`, Lab.cs:74): первые 12 символов.
#[must_use]
pub fn short_sha(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn candidate_name_parsing() {
        assert_eq!(
            parse_candidate_name("image.v9.md"),
            Some(("image.v9".to_owned(), "image.md".to_owned(), 9))
        );
        assert_eq!(
            parse_candidate_name("clean.v2.md"),
            Some(("clean.v2".to_owned(), "clean.md".to_owned(), 2))
        );
        // Цель с точками: версия — последняя (regex `.+` жадный).
        assert_eq!(
            parse_candidate_name("a.b.v12.md"),
            Some(("a.b.v12".to_owned(), "a.b.md".to_owned(), 12))
        );
        assert_eq!(
            parse_candidate_name("image.md"),
            None,
            "без версии — не кандидат"
        );
        assert_eq!(parse_candidate_name("image.v.md"), None, "версия пуста");
        assert_eq!(parse_candidate_name("image.vx.md"), None, "версия не цифры");
        assert_eq!(parse_candidate_name("image.v9.txt"), None, "не .md");
        assert_eq!(parse_candidate_name(".v9.md"), None, "цель пуста");
    }

    #[test]
    fn candidate_of_path() {
        assert!(is_candidate_of(
            Path::new("labs/prompts/clean.v2.md"),
            "clean.md"
        ));
        assert!(!is_candidate_of(
            Path::new("labs/prompts/clean.v2.md"),
            "image.md"
        ));
        assert!(!is_candidate_of(
            Path::new("app/prompts/clean.md"),
            "clean.md"
        ));
        let cand = parse_candidate(Path::new("labs/prompts/image.v9.md")).expect("кандидат");
        assert_eq!(cand.name, "image.v9");
        assert_eq!(cand.target, "image.md");
        assert_eq!(cand.version, 9);
    }

    #[test]
    fn tally_counts_only_candidate_cards() {
        let docs = vec![
            json!({
                "lab": { "candidate": "clean.v2" },
                "pairs": [{ "verdict": "b" }, { "verdict": "a" }, { "verdict": "equal" }, { "verdict": "both-bad" }, { "verdict": "b" }]
            }),
            json!({
                "lab": { "candidate": "clean.v2" },
                "pairs": [{ "verdict": "b" }]
            }),
            json!({
                "lab": { "candidate": "image.v9" },
                "pairs": [{ "verdict": "b" }]
            }),
            json!({ "title": "без lab" }),
            json!("строка не объект"),
        ];
        let total = tally(&docs, "clean.v2");
        assert_eq!(
            total,
            Tally {
                a: 1,
                b: 3,
                equal: 1,
                bad: 1,
                reviews: 2
            }
        );
        assert_eq!(tally(&docs, "нет-такого"), Tally::default());
    }

    #[test]
    fn cases_parsing_tolerant() {
        let mixed = parse_cases("[{\"id\":\"x\"}, 42, \"строка\"]");
        assert_eq!(mixed.len(), 1, "только объекты: {mixed:?}");
        assert_eq!(mixed[0]["id"], "x");
        assert!(parse_cases("{битый").is_empty(), "битый JSON: кейсов нет");
        assert!(
            parse_cases("{\"id\":\"x\"}").is_empty(),
            "не массив — пусто"
        );
        assert!(parse_cases("").is_empty(), "пустая строка: кейсов нет");
    }

    #[test]
    fn sha256_known_vectors() {
        // Стандартные SHA-256 тест-векторы (пустая строка и "abc").
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(short_sha("ba7816bf8f01cfea"), "ba7816bf8f01");
        assert_eq!(short_sha("abc"), "abc", "короче 12 — как есть");
    }
}
