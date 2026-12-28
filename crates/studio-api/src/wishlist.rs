//! «Хочу» — список идей владельца (CRUD, файл `AppDir\wishlist.json`).
//!
//! Зачем: идея, которую владелец не хочет потерять, но и не готов ставить в очередь.
//! Хранилище — один JSON-файл рядом с `queue.json`; запись атомарная (tmp + rename),
//! битый файл не роняет окно: причина видна владельцу ([`Wishlist::warning`]).
//!
//! Граница: список — данные студии, поэтому живёт в api, а не в UI (ui → core+theme+api).
//! Операции — только владельца: add/remove/toggle; ▶ и запуск движков сюда не входят
//! (правило 4).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Одна идея списка «Хочу».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WishItem {
    /// Стабильный id (`w1`, `w2`, …) — по нему идут toggle/remove.
    pub id: String,
    /// Текст идеи (обрезан по краям, не пустой).
    pub text: String,
    /// Сделано (идея стала задачей) — флаг владельца.
    #[serde(default)]
    pub done: bool,
}

/// Файл на диске: элементы списка.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct WishFile {
    #[serde(default)]
    items: Vec<WishItem>,
}

/// Ошибка операции списка «Хочу»: что случилось + что сделать.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WishError {
    /// Пустой текст: добавлять нечего.
    #[error("идея пустая — напиши хотя бы слово")]
    Empty,
    /// Нет идеи с таким id (её уже удалили).
    #[error("идеи {0} нет — список обновился")]
    NotFound(String),
    /// Файл не записался: причина платформы дословно.
    #[error("wishlist.json не записался: {0} — проверь права на папку app")]
    Io(String),
}

/// Список идей владельца: файл + элементы в памяти.
#[derive(Debug)]
pub struct Wishlist {
    path: PathBuf,
    items: Vec<WishItem>,
    warning: Option<String>,
}

impl Wishlist {
    pub(crate) fn detached() -> Self {
        Self {
            path: PathBuf::new(),
            items: Vec::new(),
            warning: None,
        }
    }

    /// Открыть список: файла нет — пустой список (не ошибка); битый — пустой + причина.
    #[must_use]
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let (items, warning) = match std::fs::read_to_string(&path) {
            Ok(text) => {
                let body = text.strip_prefix('\u{FEFF}').unwrap_or(text.as_str());
                match serde_json::from_str::<WishFile>(body) {
                    Ok(file) => (file.items, None),
                    Err(err) => (
                        Vec::new(),
                        Some(format!(
                            "wishlist.json не разобрался: {err} — список начат пустым"
                        )),
                    ),
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
            Err(err) => (
                Vec::new(),
                Some(format!(
                    "wishlist.json не читается: {err} — список начат пустым"
                )),
            ),
        };
        Self {
            path,
            items,
            warning,
        }
    }

    /// Элементы в порядке добавления.
    #[must_use]
    pub fn items(&self) -> &[WishItem] {
        &self.items
    }

    /// Причина, почему список начат пустым (битый/нечитаемый файл) — дословно.
    #[must_use]
    pub fn warning(&self) -> Option<&str> {
        self.warning.as_deref()
    }

    /// Добавить идею: текст обрезается; пустой — [`WishError::Empty`].
    ///
    /// # Errors
    ///
    /// [`WishError::Empty`] — пустой текст; [`WishError::Io`] — файл не записался.
    pub fn add(&mut self, text: &str) -> Result<WishItem, WishError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(WishError::Empty);
        }
        let item = WishItem {
            id: self.next_id(),
            text: text.to_string(),
            done: false,
        };
        self.items.push(item.clone());
        self.save()?;
        Ok(item)
    }

    /// Удалить идею по id.
    ///
    /// # Errors
    ///
    /// [`WishError::NotFound`] — идеи нет; [`WishError::Io`] — файл не записался.
    pub fn remove(&mut self, id: &str) -> Result<(), WishError> {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        if self.items.len() == before {
            return Err(WishError::NotFound(id.to_string()));
        }
        self.save()
    }

    /// Переключить «сделано»; возвращает новое значение.
    ///
    /// # Errors
    ///
    /// [`WishError::NotFound`] — идеи нет; [`WishError::Io`] — файл не записался.
    pub fn toggle(&mut self, id: &str) -> Result<bool, WishError> {
        let item = self
            .items
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| WishError::NotFound(id.to_string()))?;
        item.done = !item.done;
        let done = item.done;
        self.save()?;
        Ok(done)
    }

    /// Следующий свободный id: `w{max+1}` (удаление id не переиспользует).
    fn next_id(&self) -> String {
        let max = self
            .items
            .iter()
            .filter_map(|item| item.id.strip_prefix('w'))
            .filter_map(|n| n.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("w{}", max + 1)
    }

    /// Атомарная запись: tmp-файл рядом, затем rename (частичный файл не остаётся).
    fn save(&self) -> Result<(), WishError> {
        if self.path.as_os_str().is_empty() {
            return Err(WishError::Io("Сначала подключите хранилище AIS".into()));
        }
        let file = WishFile {
            items: self.items.clone(),
        };
        let text =
            serde_json::to_string_pretty(&file).map_err(|err| WishError::Io(err.to_string()))?;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|err| WishError::Io(err.to_string()))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|err| WishError::Io(err.to_string()))?;
        std::fs::rename(&tmp, &self.path).map_err(|err| WishError::Io(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        std::env::temp_dir()
            .join(format!("studio-wish-{nanos}-{tag}"))
            .join("wishlist.json")
    }

    #[test]
    fn add_remove_toggle_persist() {
        let path = temp_path("crud");
        let mut list = Wishlist::open(&path);
        assert!(list.items().is_empty(), "новый список: пусто");
        let a = list.add("  котик-слизень  ").expect("add");
        assert_eq!(a.text, "котик-слизень");
        assert_eq!(a.id, "w1");
        let b = list.add("логотип").expect("add");
        assert_eq!(b.id, "w2");
        assert!(list.toggle("w1").expect("toggle"));
        assert!(list.items()[0].done);
        list.remove("w2").expect("remove");
        // Перезагрузка с диска: состояние то же (запись реальная).
        let again = Wishlist::open(&path);
        assert_eq!(again.items().len(), 1);
        assert_eq!(again.items()[0].text, "котик-слизень");
        assert!(again.items()[0].done);
        assert!(again.warning().is_none());
    }

    #[test]
    fn empty_text_and_missing_id_are_errors() {
        let path = temp_path("errors");
        let mut list = Wishlist::open(&path);
        assert_eq!(list.add("   "), Err(WishError::Empty));
        assert_eq!(
            list.remove("w9"),
            Err(WishError::NotFound("w9".to_string()))
        );
        assert_eq!(
            list.toggle("w9"),
            Err(WishError::NotFound("w9".to_string()))
        );
    }

    #[test]
    fn broken_file_starts_empty_with_reason() {
        let path = temp_path("broken");
        std::fs::create_dir_all(path.parent().expect("dir")).expect("dir");
        std::fs::write(&path, "{ не json").expect("write");
        let list = Wishlist::open(&path);
        assert!(list.items().is_empty(), "битый файл: список пуст");
        assert!(list.warning().is_some(), "причина видна владельцу");
    }
}
