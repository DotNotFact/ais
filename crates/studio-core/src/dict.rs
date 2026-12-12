//! Словарь озвучки владельца — чистая часть C# `Dict.cs`: ударения
//! («сенсорный» → «сенс+орный») и замены, валидация и `ToPlus`.
//! Файловый слой (`tools\<StressDictFile>`, `tts_replace.json`) — studio-api.
//! Ключи с `_` — комментарии: не трогаются и не показываются.

/// Гласные русского алфавита (Dict.cs:15 `Vowels`).
const VOWELS: &str = "аеёиоуыэюя";

/// «сенсОрный» / «сенсо́рный» (U+0301) / «сенс+орный» → «сенс+орный»;
//  `None` — ударение не отмечено (Dict.cs:77–95 `ToPlus`).
#[must_use]
pub fn to_plus(value: &str) -> Option<String> {
    let mut v: Vec<char> = value.chars().collect();
    if let Some(pos) = v.iter().position(|c| *c == '\u{301}') {
        // Acute: «сенсо́рный» — ударение ПОСЛЕ гласной; позиция 0 недопустима.
        // Плюс ставится ПЕРЕД гласной (на место самой гласной перед acute).
        if pos == 0 {
            return None;
        }
        v.remove(pos);
        v.insert(pos - 1, '+');
    } else if !v.contains(&'+') {
        // CAPS: заглавные гласные; >1 — оставляем не первую («ИстОк»: первая
        // заглавная — начало предложения, не ударение).
        let mut caps: Vec<usize> = v
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.is_uppercase() && VOWELS.contains(c.to_lowercase().next().unwrap_or(' '))
            })
            .map(|(i, _)| i)
            .collect();
        if caps.len() > 1 {
            caps.retain(|&i| i > 0);
        }
        if caps.len() != 1 {
            return None;
        }
        v.insert(caps[0], '+');
    }
    let lowered: String = v.iter().collect::<String>().to_lowercase();
    // Индекс СИМВОЛЬНЫЙ (не байтовый find: кириллица — 2 байта на символ).
    let plus = lowered.chars().position(|c| c == '+')?;
    let after = lowered.chars().nth(plus + 1)?;
    if plus + 1 < lowered.chars().count()
        && VOWELS.contains(after)
        && lowered.matches('+').count() == 1
    {
        Some(lowered)
    } else {
        None
    }
}

fn is_russian_word(marked: &str) -> bool {
    // Regex ^[а-яё+-]+$ (Dict.cs:44): строчные после ToPlus нижнего регистра.
    !marked.is_empty()
        && marked
            .chars()
            .all(|c| ('а'..='я').contains(&c) || c == 'ё' || c == '+' || c == '-')
}

/// Валидация `Set` (Dict.cs:34–55): возвращает нормализованные (слово, значение)
/// или причину отказа дословно C#.
///
/// # Errors
/// Тексты: «Нужно слово и как его сказать.» / «Отметь ударную гласную: …» /
/// «Одно русское слово, без пробелов и латиницы.».
pub fn validate_set(kind: &str, word: &str, value: &str) -> Result<(String, String), String> {
    let mut word = word.trim().to_owned();
    let mut value = value.trim().to_owned();
    if kind == "stress" && word.is_empty() {
        word.clone_from(&value); // «сенсОрный» без слова — слово из него же
    }
    if word.is_empty() || value.is_empty() {
        return Err("Нужно слово и как его сказать.".to_owned());
    }
    if kind == "stress" {
        word = word.replace(['+', '\u{301}'], "").to_lowercase();
        let marked = to_plus(&value)
            .ok_or_else(|| "Отметь ударную гласную: «сенс+орный» или «сенсОрный».".to_owned())?;
        if marked.replace('+', "") != word {
            word = marked.replace('+', "");
        }
        if !is_russian_word(&marked) {
            return Err("Одно русское слово, без пробелов и латиницы.".to_owned());
        }
        value = marked;
    }
    Ok((word, value))
}

/// Чистый список словаря для показа (`List`, Dict.cs:25–31): без ключей `_`,
/// сортировка `OrdinalIgnoreCase` (≈ lowercase), значения — строками.
#[must_use]
pub fn clean_list(entries: &[(String, String)]) -> Vec<(String, String)> {
    let mut cleaned: Vec<(String, String)> = entries
        .iter()
        .filter(|(key, _)| !key.starts_with('_'))
        .cloned()
        .collect();
    cleaned.sort_by_key(|a| a.0.to_lowercase());
    cleaned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_plus_all_three_forms() {
        assert_eq!(to_plus("сенс+орный").as_deref(), Some("сенс+орный"));
        assert_eq!(to_plus("сенсОрный").as_deref(), Some("сенс+орный"));
        assert_eq!(to_plus("сенсо\u{301}рный").as_deref(), Some("сенс+орный"));
        // Без ударения — None; две заглавные в начале («ИстОк» первая — начало).
        assert_eq!(to_plus("сенсорный"), None);
        assert_eq!(to_plus("ИстОк").as_deref(), Some("ист+ок"));
        assert_eq!(
            to_plus("АКАДЕМИЯ"),
            None,
            "все заглавные — caps>1 после фильтра i>0"
        );
        // Ударение на негласную (+проверка) — None.
        assert_eq!(to_plus("сенс+рн"), None);
        assert_eq!(
            to_plus("+сенсорный"),
            None,
            "i=0 acute-позиция/плюс в начале"
        );
    }

    #[test]
    fn validate_set_stress_normalizes() {
        let (word, value) = validate_set("stress", "сенсорный", "сенсОрный").expect("валидно");
        assert_eq!(word, "сенсорный");
        assert_eq!(value, "сенс+орный");
        // Без слова — из значения.
        let (word, _) = validate_set("stress", "", "сенс+орный").expect("валидно");
        assert_eq!(word, "сенсорный");
        // Не отмечено ударение.
        assert_eq!(
            validate_set("stress", "сенсорный", "сенсорный").unwrap_err(),
            "Отметь ударную гласную: «сенс+орный» или «сенсОрный»."
        );
        // Латиница/пробелы.
        assert_eq!(
            validate_set("stress", "сенсорный", "sens+орный").unwrap_err(),
            "Одно русское слово, без пробелов и латиницы."
        );
        // Пустые.
        assert_eq!(
            validate_set("replace", "", "").unwrap_err(),
            "Нужно слово и как его сказать."
        );
        // Replace проходит как есть.
        let (word, value) = validate_set("replace", "GPT", "джи пи ти").expect("валидно");
        assert_eq!((word.as_str(), value.as_str()), ("GPT", "джи пи ти"));
    }

    #[test]
    fn clean_list_drops_comments_and_sorts() {
        let entries = vec![
            ("_комментарий".to_owned(), "x".to_owned()),
            ("бета".to_owned(), "1".to_owned()),
            ("Альфа".to_owned(), "2".to_owned()),
        ];
        assert_eq!(
            clean_list(&entries),
            vec![
                ("Альфа".to_owned(), "2".to_owned()),
                ("бета".to_owned(), "1".to_owned())
            ]
        );
    }
}
