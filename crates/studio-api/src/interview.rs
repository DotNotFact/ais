//! Состояние пошагового диалога-интервью (`data\interview.json`).
//!
//! Правило «состояние живёт в файлах» (`personal-wiki rules state-owner`):
//! прерванный диалог восстанавливается при следующем запуске студии. Тип —
//! файловое состояние (Deserialize нужен для чтения с диска), а не снапшот
//! UI-модели (те — только `Serialize`; см. scoped AGENTS.md studio-api).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Режим диалога по умолчанию (первый в `HARNESS_MODES` студии).
const DEFAULT_MODE: &str = "plan";

/// Состояние диалога-интервью: открытость, режим, индекс вопроса и ответы
/// владельца (ключ — id вопроса из банка скилла `harness-interview`).
///
/// Пустые поля дополняются serde-дефолтами: частичный файл не роняет чтение,
/// но явный отказ на не-объекте — на стороне фасада (образец keep.json).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterviewState {
    /// Диалог был открыт при прошлом запуске (восстановить при старте).
    #[serde(default)]
    pub open: bool,
    /// Режим интервью (`plan`/`task`/`feature`/`clean`).
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Индекс текущего вопроса (клампится банком вопросов на стороне UI).
    #[serde(default)]
    pub index: usize,
    /// Ответы владельца: id вопроса → текст (пустой ответ не хранится).
    #[serde(default)]
    pub answers: BTreeMap<String, String>,
}

fn default_mode() -> String {
    DEFAULT_MODE.to_string()
}

impl Default for InterviewState {
    fn default() -> Self {
        Self {
            open: false,
            mode: default_mode(),
            index: 0,
            answers: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Дефолт — закрытый диалог в режиме «план» на первом вопросе.
    #[test]
    fn default_state_is_closed_plan_first() {
        let state = InterviewState::default();
        assert!(!state.open, "по умолчанию диалог закрыт");
        assert_eq!(state.mode, "plan");
        assert_eq!(state.index, 0);
        assert!(state.answers.is_empty());
    }

    /// Частичный JSON дополняется дефолтами (битый хвост файла не роняет чтение).
    #[test]
    fn partial_json_fills_defaults() {
        let state: InterviewState = serde_json::from_str(r#"{"open": true}"#).expect("читается");
        assert!(state.open);
        assert_eq!(state.mode, "plan", "режим — дефолт");
        assert_eq!(state.index, 0, "индекс — дефолт");
        assert!(state.answers.is_empty(), "ответы — дефолт");
    }

    /// Круг сериализации: состояние переживает запись и чтение.
    #[test]
    fn state_roundtrips_through_json() {
        let mut answers = BTreeMap::new();
        answers.insert("purpose".to_string(), "десктоп".to_string());
        let state = InterviewState {
            open: true,
            mode: "feature".to_string(),
            index: 3,
            answers,
        };
        let text = serde_json::to_string(&state).expect("сериализуется");
        let back: InterviewState = serde_json::from_str(&text).expect("десериализуется");
        assert_eq!(back, state, "состояние кругом не меняется");
    }
}
