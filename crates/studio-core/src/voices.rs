//! Библиотека голосов владельца — чистая часть C# `Voices.cs`:
//! модель голоса (`app\voices\<id>.json`), аргументы движка (`Args`),
//! дедупликация (`FindSame`) и slug-id.
//!
//! Файловый CRUD — вызывающая сторона
//! (studio-api): core без I/O кроме settings.

use serde::{Deserialize, Serialize};

/// Голос из библиотеки владельца (`app\voices\<id>.json`, Voices.cs:5–13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    /// Имя («Тёплая Аня»).
    pub name: String,
    /// Рецепт озвучки (`voice` — Qwen3, `voice-cosy` — `CosyVoice` 3…).
    pub recipe: String,
    /// Подпись движка («Qwen3 · по описанию»).
    pub engine: String,
    /// Описание голоса (`VoiceDesign`).
    pub instruct: String,
    /// Образец для клона (.wav).
    #[serde(rename = "ref")]
    pub ref_path: String,
    /// Текст образца.
    #[serde(rename = "refText")]
    pub ref_text: String,
    /// Режим движка (например xl-rl).
    pub mode: String,
    /// Пример звучания (.wav) послушать.
    pub sample: String,
    /// ⭐ в избранном.
    pub favorite: Option<bool>,
    /// Заметки (что нравится/нет).
    pub notes: String,
    /// Как писать ударения: plain|acute|plus|caps|respell (пусто — plain).
    pub stress: String,
    /// Что поправить при доработке (читают нейросети).
    pub wishes: String,
    /// Когда добавлен (ISO «s»).
    pub created: String,
    /// Статус: draft (черновик) / утверждён владельцем.
    pub status: String,
    /// Extra-аргументы скрипта («--temperature 0.65»…).
    pub args: Vec<String>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            name: String::new(),
            recipe: "voice".to_owned(),
            engine: String::new(),
            instruct: String::new(),
            ref_path: String::new(),
            ref_text: String::new(),
            mode: String::new(),
            sample: String::new(),
            favorite: None,
            notes: String::new(),
            stress: String::new(),
            wishes: String::new(),
            created: String::new(),
            status: String::new(),
            args: Vec::new(),
        }
    }
}

/// Аргументы скрипта озвучки для голоса (Voices.cs:82–95 `Args`):
/// клон — `--voice clone --ref … [--ref-text …]`, режим — `--mode …`,
/// extra из поля `args` — как есть.
#[must_use]
pub fn voice_args(voice: &Voice) -> Vec<String> {
    let mut args = Vec::new();
    let recipe = if voice.recipe.is_empty() {
        "voice"
    } else {
        voice.recipe.as_str()
    };
    if !voice.ref_path.is_empty() {
        if recipe == "voice" {
            args.push("--voice".to_owned());
            args.push("clone".to_owned());
        }
        args.push("--ref".to_owned());
        args.push(voice.ref_path.clone());
        if !voice.ref_text.is_empty() {
            args.push("--ref-text".to_owned());
            args.push(voice.ref_text.clone());
        }
    }
    if !voice.mode.is_empty() {
        args.push("--mode".to_owned());
        args.push(voice.mode.clone());
    }
    args.extend(voice.args.iter().cloned());
    args
}

/// Тот же голос уже в библиотеке? (`FindSame`, Voices.cs:37–48): совпал
/// образец звучания, или (движок с дефолтом voice, описание, образец клона
/// регистронезависимо, режим) при непустом описании/образце.
#[must_use]
pub fn find_same<'a>(list: &'a [(String, Voice)], candidate: &Voice) -> Option<&'a str> {
    fn recipe_of(v: &Voice) -> &str {
        if v.recipe.is_empty() {
            "voice"
        } else {
            v.recipe.as_str()
        }
    }
    for (id, existing) in list {
        if !candidate.sample.is_empty()
            && existing
                .sample
                .eq_ignore_ascii_case(candidate.sample.trim())
        {
            return Some(id.as_str());
        }
        if recipe_of(existing) == recipe_of(candidate)
            && existing.instruct == candidate.instruct
            && existing
                .ref_path
                .eq_ignore_ascii_case(candidate.ref_path.trim())
            && existing.mode == candidate.mode
            && (!candidate.instruct.is_empty() || !candidate.ref_path.is_empty())
        {
            return Some(id.as_str());
        }
    }
    None
}

/// Поиск по id или имени регистронезависимо (`Find`, Voices.cs:33–34;
/// сравнение имени — `OrdinalIgnoreCase` ≈ lowercase для кириллицы через Unicode).
#[must_use]
pub fn find_voice<'a>(
    list: &'a [(String, Voice)],
    id_or_name: &str,
) -> Option<&'a (String, Voice)> {
    let folded = id_or_name.to_lowercase();
    list.iter()
        .find(|(id, voice)| id == id_or_name || voice.name.to_lowercase() == folded)
}

/// Slug id голоса (Voices.cs:55–56): буквы/цифры как есть, прочее — `-`,
/// trim `-`, до 40 символов, суффикс `-xxxx` от вызывающей стороны.
///
/// Возвращает пустую строку для имени без единого alphanumeric — вызывающий
/// обязан валидировать имя до этого (ошибка «у голоса нужно имя»).
#[must_use]
pub fn slug_id(name: &str, suffix4: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let trimmed = slug.trim_matches('-');
    let truncated: String = trimmed.chars().take(40).collect();
    format!("{truncated}-{suffix4}")
}

/// Валидация имени при добавлении (Voices.cs:52–53).
///
/// # Errors
/// Причина дословно C#: «у голоса нужно имя».
pub fn validate_new_voice(voice: &Voice) -> Result<(), String> {
    if voice.name.trim().is_empty() {
        return Err("у голоса нужно имя".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_clone_mode_and_extra() {
        let voice = Voice {
            name: "Аня".to_owned(),
            ref_path: "ref.wav".to_owned(),
            ref_text: "текст образца".to_owned(),
            mode: "xl-rl".to_owned(),
            args: vec!["--temperature".to_owned(), "0.65".to_owned()],
            ..Voice::default()
        };
        assert_eq!(
            voice_args(&voice),
            vec![
                "--voice",
                "clone",
                "--ref",
                "ref.wav",
                "--ref-text",
                "текст образца",
                "--mode",
                "xl-rl",
                "--temperature",
                "0.65"
            ]
        );
        // CosyVoice: --voice clone НЕ добавляется (только --ref).
        let cosy = Voice {
            recipe: "voice-cosy".to_owned(),
            ref_path: "ref.wav".to_owned(),
            ..Voice::default()
        };
        assert_eq!(voice_args(&cosy), vec!["--ref", "ref.wav"]);
        // Без образца — пусто (описание уходит своим контрактом tts).
        assert!(
            voice_args(&Voice::default()).is_empty(),
            "без образца: аргументов нет"
        );
    }

    #[test]
    fn find_same_by_sample_and_by_params() {
        let existing = Voice {
            name: "Аня".to_owned(),
            sample: "D:\\s.wav".to_owned(),
            instruct: "тёплая".to_owned(),
            ..Voice::default()
        };
        let list = vec![("anya-1".to_owned(), existing)];
        let by_sample = Voice {
            sample: "d:\\S.WAV".to_owned(),
            ..Voice::default()
        };
        assert_eq!(
            find_same(&list, &by_sample),
            Some("anya-1"),
            "образец регистронезависимо"
        );
        let by_params = Voice {
            instruct: "тёплая".to_owned(),
            ..Voice::default()
        };
        assert_eq!(find_same(&list, &by_params), Some("anya-1"));
        let other = Voice::default();
        assert_eq!(find_same(&list, &other), None, "пустой кандидат не дубль");
    }

    #[test]
    fn slug_and_name_validation() {
        assert_eq!(slug_id("Тёплая Аня!", "ab12"), "Тёплая-Аня-ab12");
        assert_eq!(slug_id("---", "ab12"), "-ab12");
        assert!(slug_id(&"я".repeat(50), "ab12").starts_with(&"я".repeat(40)));
        assert_eq!(
            validate_new_voice(&Voice::default()).unwrap_err(),
            "у голоса нужно имя"
        );
        assert!(
            validate_new_voice(&Voice {
                name: "  ".to_owned(),
                ..Voice::default()
            })
            .is_err()
        );
    }

    #[test]
    fn find_by_id_or_name_case_insensitive() {
        let list = vec![(
            "anya-1".to_owned(),
            Voice {
                name: "Тёплая Аня".to_owned(),
                ..Voice::default()
            },
        )];
        assert!(find_voice(&list, "anya-1").is_some());
        assert!(find_voice(&list, "тёплая аня").is_some());
        assert!(find_voice(&list, "Боря").is_none());
    }
}
