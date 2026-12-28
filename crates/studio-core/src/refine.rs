//! «Доработать» 3D-предмет — чистая часть C# Refine.cs: таблица правок вида,
//! имя предмета из имени файла, текст для переписчика, советы по отчёту Blender.
//!
//! Файловый слой (GLB, inputs, runs) — фасад studio-api.

/// Правки вида: id → (подпись на кнопке, что сказать переписчику) (Refine.cs:18–26).
pub const FIXES: [(&str, &str, &str); 6] = [
    (
        "light",
        "Ровный свет без бликов",
        "ровный рассеянный матовый свет, без бликов и глянцевых отсветов на предмете — свет запекается в текстуру",
    ),
    (
        "color",
        "Чистые цвета",
        "чистые нейтральные цвета без желтизны и бурых разводов, белое — чисто-белое",
    ),
    (
        "alone",
        "Только сам предмет",
        "только сам предмет, без подставки, тарелки и любых лишних вещей",
    ),
    (
        "bold",
        "Детали крупнее",
        "мелкие детали крупнее, их меньше и они не слипаются между собой",
    ),
    (
        "count",
        "Ровно как в описании",
        "число частей строго как в описании, каждая часть отчётливо отделена",
    ),
    (
        "solid",
        "Один цельный предмет",
        "один цельный монолитный предмет без отдельно висящих кусков",
    ),
];

/// Начало суффикса-штампа вида `_NNNN_NNNN(_N)` в конце строки (regex Refine.cs:82):
/// первая позиция «_», от которой остаток — ровно такие группы цифр до конца.
fn stamp_suffix_start(s: &str) -> Option<usize> {
    let digits = |part: &str, len: usize| -> bool {
        part.len() == len && part.bytes().all(|b| b.is_ascii_digit())
    };
    for (i, ch) in s.char_indices() {
        if ch != '_' {
            continue;
        }
        let parts: Vec<&str> = s[i..].split('_').collect();
        let tail_ok = parts.len() == 3
            || (parts.len() == 4
                && !parts[3].is_empty()
                && parts[3].bytes().all(|b| b.is_ascii_digit()));
        if tail_ok && digits(parts[1], 4) && digits(parts[2], 4) {
            return Some(i);
        }
    }
    None
}

/// Имя предмета из имени файла («`Pixal3D_three_tier_round_1102_0127_2`» →
/// «three tier round»): срез префикса до первого «_» и суффикса-штампа,
/// «_» → пробелы (Refine.cs:81–82).
#[must_use]
pub fn title_from_stem(stem: &str) -> String {
    let without_prefix = stem
        .find('_')
        .filter(|pos| *pos > 0)
        .map_or(stem, |pos| &stem[pos + 1..]);
    let cut = stamp_suffix_start(without_prefix).unwrap_or(without_prefix.len());
    without_prefix[..cut].replace('_', " ").trim().to_string()
}

/// Уровень детализации по бюджету tris из отчёта: ключ уровня с таким faces
/// (Refine.cs:46). Нет совпадения — None.
#[must_use]
pub fn level_of(max_tris: Option<i64>, levels: &[(String, i64)]) -> Option<String> {
    let max_tris = max_tris?;
    levels
        .iter()
        .find(|(_, faces)| *faces == max_tris)
        .map(|(key, _)| key.clone())
}

/// Текст для переписчика: прошлый промпт + правки (Refine.cs:84–90):
/// замечание владельца — первым, известные fixes — по id, неизвестные пропускаются.
#[must_use]
pub fn compose(name: &str, prompt: Option<&str>, remark: &str, fix_ids: &[String]) -> String {
    let mut fixes: Vec<&str> = Vec::new();
    let remark = remark.trim();
    if !remark.is_empty() {
        fixes.push(remark);
    }
    for id in fix_ids {
        if let Some((_, _, text)) = FIXES.iter().find(|(fid, _, _)| *fid == id.as_str()) {
            if !text.is_empty() {
                fixes.push(text);
            }
        }
    }
    let was = prompt.filter(|p| !p.trim().is_empty()).unwrap_or(name);
    format!(
        "Название: {name}\nБыло: {was}\nИсправить: {}",
        fixes.join("; ")
    )
}

/// Вход [advice]: цифры отчёта Blender и контекст (Refine.cs:63–68).
#[derive(Debug, Clone, Default)]
pub struct AdviceInput<'a> {
    /// Размер предмета, см (округлён до 0.1).
    pub size_cm: f64,
    /// Треугольников в модели (отчёт: `tris`).
    pub tris: Option<i64>,
    /// Бюджет треугольников уровня (отчёт: `budget.max_tris`).
    pub max_tris: Option<i64>,
    /// Уровень по бюджету (если совпал с `faces` какого-то уровня).
    pub level: Option<&'a str>,
    /// Последний уровень рецепта в порядке файла.
    pub last_level: Option<&'a str>,
    /// Предупреждения отчёта одной строкой каждое.
    pub warnings: &'a [String],
    /// Концепт-картинка из inputs, если есть.
    pub concept: Option<&'a str>,
    /// Промпт прошлого запуска.
    pub prompt: Option<&'a str>,
}

/// Советы по отчёту Blender (Refine.cs:63–68): что исправить, судя по цифрам.
#[must_use]
pub fn advice(input: &AdviceInput<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if (input.size_cm - 100.0).abs() < 0.5 {
        out.push("size".to_string());
    }
    if let (Some(t), Some(m)) = (input.tris, input.max_tris) {
        // tris >= max*0.95 — точно в i128 (без каста в f64).
        if i128::from(t) * 100 >= i128::from(m) * 95 && input.level != input.last_level {
            out.push("detail".to_string());
        }
    }
    if input
        .warnings
        .iter()
        .any(|w| w.to_lowercase().contains("кус"))
    {
        out.push("solid".to_string());
    }
    if input
        .concept
        .is_some_and(|c| c.to_lowercase().ends_with("_concept.png"))
    {
        out.push("light".to_string());
        out.push("color".to_string());
    }
    // Подставка срастается с предметом: слова plate|…|platter с опциональным s (Refine.cs:68).
    if let Some(prompt) = input.prompt {
        const STAND_WORDS: [&str; 8] = [
            "plate", "saucer", "dish", "tray", "board", "stand", "pedestal", "platter",
        ];
        let found = prompt
            .to_lowercase()
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| {
                STAND_WORDS
                    .iter()
                    .any(|base| word == *base || word == format!("{base}s"))
            });
        if found {
            out.push("alone".to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_from_stem_matches_examples() {
        assert_eq!(
            title_from_stem("Pixal3D_three_tier_round_1102_0127_2"),
            "three tier round"
        );
        assert_eq!(title_from_stem("cat"), "cat");
        assert_eq!(title_from_stem("a_b"), "b");
        assert_eq!(title_from_stem("x_y_1102_0127"), "y");
        assert_eq!(title_from_stem("x_y_1102_0127_3"), "y");
        // Дата-время вида 20260101_120000 формату _NNNN_NNNN не соответствует — не срезается.
        assert_eq!(title_from_stem("x_y_20260101_120000"), "y 20260101 120000");
    }

    #[test]
    fn compose_puts_remark_first_and_skips_unknown_fixes() {
        let text = compose(
            "торт",
            Some("было так"),
            "добавь ягоды",
            &["light".to_string(), "bogus".to_string()],
        );
        assert!(
            text.starts_with("Название: торт\nБыло: было так\nИсправить: добавь ягоды; "),
            "{text}"
        );
        assert!(text.contains("ровный рассеянный"), "{text}");
        let text = compose("торт", None, "", &[]);
        assert_eq!(text, "Название: торт\nБыло: торт\nИсправить: ");
    }

    #[test]
    fn advice_rules() {
        let warnings = vec!["кусочки отвалились".to_string()];
        let got = advice(&AdviceInput {
            size_cm: 100.0,
            tris: Some(950),
            max_tris: Some(1000),
            level: Some("low"),
            last_level: Some("high"),
            warnings: &warnings,
            concept: Some("in/cat_concept.png"),
            prompt: Some("a plate under cake"),
        });
        assert_eq!(
            got,
            vec!["size", "detail", "solid", "light", "color", "alone"]
        );
        assert!(
            advice(&AdviceInput::default()).is_empty(),
            "дефолтный вход: советов нет"
        );
    }

    #[test]
    fn level_lookup_by_faces() {
        let levels = vec![
            ("low".to_string(), 5000_i64),
            ("high".to_string(), 60000_i64),
        ];
        assert_eq!(level_of(Some(60000), &levels).as_deref(), Some("high"));
        assert_eq!(level_of(Some(1), &levels), None);
        assert_eq!(level_of(None, &levels), None);
    }
}
