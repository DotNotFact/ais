//! Реестр моделей и их корней: где физически лежат веса.
//!
//! Один машинно-читаемый файл (`data\models.json`) вместо путей, разбросанных по
//! коду: модели живут в разных местах (`D:\dev-cache\huggingface`, `...\ollama`,
//! `D:\AI\ComfyUI\...\models`, `...\tts-venv`), и «где что» должно знать ОДНО место.
//! Код спрашивает модель по id, корни задаются один раз.
//!
//! Формат:
//! ```json
//! {
//!   "roots": { "hf": "D:/dev-cache/huggingface", "comfy": "D:/AI/ComfyUI/ComfyUI/models" },
//!   "models": [
//!     { "id": "flux2-klein", "root": "comfy", "path": "diffusion_models/flux2-klein.safetensors",
//!       "license": "Apache-2.0", "usedBy": ["recipe:photo"] }
//!   ]
//! }
//! ```

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Модель в реестре.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RegistryModel {
    /// Уникальный id (`flux2-klein`, `qwen4-35b-a3b`).
    pub id: String,
    /// Имя корня из [`ModelsRegistry::roots`].
    pub root: String,
    /// Путь внутри корня (с подкаталогами).
    pub path: String,
    /// Лицензия (записывается ДО скачивания).
    pub license: String,
    /// Кто использует: `recipe:photo`, `llm:rewrite`, `tts:qwen3`…
    pub used_by: Vec<String>,
}

/// Реестр корней и моделей.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ModelsRegistry {
    /// Имя корня → абсолютный путь (прямые слэши допустимы).
    pub roots: BTreeMap<String, String>,
    /// Модели.
    pub models: Vec<RegistryModel>,
}

impl ModelsRegistry {
    /// Разбор JSON реестра.
    ///
    /// # Errors
    ///
    /// Текст причины: не JSON, повтор id, модель ссылается на неизвестный корень.
    pub fn parse(text: &str) -> Result<Self, String> {
        let reg: Self = serde_json::from_str(text).map_err(|e| format!("models.json: {e}"))?;
        reg.validate()?;
        Ok(reg)
    }

    /// Чтение файла реестра.
    ///
    /// # Errors
    ///
    /// Текст причины: файла нет, не читается, невалиден.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::parse(&text)
    }

    /// Инварианты: id уникальны, корень каждой модели объявлен.
    ///
    /// # Errors
    ///
    /// Текст причины.
    pub fn validate(&self) -> Result<(), String> {
        let mut seen = std::collections::BTreeSet::new();
        for m in &self.models {
            if m.id.trim().is_empty() {
                return Err("модель без id".to_owned());
            }
            if !seen.insert(m.id.to_lowercase()) {
                return Err(format!("повтор id модели: «{}»", m.id));
            }
            if !self.roots.contains_key(&m.root) {
                return Err(format!(
                    "модель «{}» ссылается на неизвестный корень «{}»",
                    m.id, m.root
                ));
            }
        }
        Ok(())
    }

    /// Абсолютный путь модели по id; ошибка - если id нет или корень не объявлен.
    ///
    /// # Errors
    ///
    /// Текст причины: неизвестная модель/корень.
    pub fn path_of(&self, id: &str) -> Result<PathBuf, String> {
        let m = self
            .models
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(id))
            .ok_or_else(|| format!("модель «{id}» не в реестре"))?;
        let root = self
            .roots
            .get(&m.root)
            .ok_or_else(|| format!("корень «{}» модели «{id}» не объявлен", m.root))?;
        Ok(Path::new(root).join(m.path.replace('/', std::path::MAIN_SEPARATOR_STR)))
    }

    /// Существует ли файл модели на диске.
    #[must_use]
    pub fn exists(&self, id: &str) -> bool {
        self.path_of(id).is_ok_and(|p| p.exists())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "roots": { "comfy": "D:/AI/ComfyUI/models", "hf": "D:/dev-cache/huggingface" },
        "models": [
            { "id": "flux2-klein", "root": "comfy", "path": "diffusion_models/flux2.safetensors",
              "license": "Apache-2.0", "usedBy": ["recipe:photo"] }
        ]
    }"#;

    #[test]
    fn parse_paths_and_checks() {
        let reg = ModelsRegistry::parse(SAMPLE).expect("валидный");
        assert_eq!(reg.models.len(), 1);
        let path = reg.path_of("FLUX2-KLEIN").expect("по id без регистра");
        assert!(path.ends_with("flux2.safetensors"));
        assert!(path.to_string_lossy().contains("ComfyUI"));
        assert_eq!(
            reg.path_of("nope").unwrap_err(),
            "модель «nope» не в реестре"
        );
        assert!(!reg.exists("flux2-klein"), "весов по тестовому пути нет");
    }

    #[test]
    fn validation_catches_duplicates_and_unknown_root() {
        let dup = r#"{"roots": {"a": "x"}, "models": [
            {"id": "m", "root": "a", "path": "p"},
            {"id": "M", "root": "a", "path": "q"}]}"#;
        assert!(
            ModelsRegistry::parse(dup)
                .unwrap_err()
                .contains("повтор id")
        );
        let orphan = r#"{"roots": {}, "models": [{"id": "m", "root": "nope", "path": "p"}]}"#;
        assert!(
            ModelsRegistry::parse(orphan)
                .unwrap_err()
                .contains("неизвестный корень")
        );
    }
}
