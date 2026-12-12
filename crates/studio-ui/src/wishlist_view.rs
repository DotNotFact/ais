//! Экран «Хочу»: подписи и сводка списка идей (рендер — в `lib.rs`).
//!
//! Список — данные студии ([`studio_api::ReadFacade`]); здесь только текст, который
//! читает владелец. Пустое состояние объясняет следующий шаг (UIX §5).

use studio_api::WishItem;

/// Пустое состояние: что сделать, а не «нет данных».
#[must_use]
pub const fn empty_text() -> &'static str {
    "Пока пусто. Запиши идею — она останется здесь, пока не станет задачей."
}

/// Сводка: сколько идей и сколько сделано (число склоняется по-русски).
#[must_use]
pub fn summary(items: &[WishItem]) -> String {
    let done = items.iter().filter(|item| item.done).count();
    let count = items.len();
    format!(
        "{count} {} · {done} сделано",
        crate::plural_ru(count, "идея", "идеи", "идей")
    )
}

/// Подпись строки: состояние словом (не только цветом) и текст идеи.
#[must_use]
pub fn item_label(item: &WishItem) -> String {
    let state = if item.done {
        "сделано"
    } else {
        "идея"
    };
    format!("{state} · {}", item.text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, text: &str, done: bool) -> WishItem {
        WishItem {
            id: id.to_string(),
            text: text.to_string(),
            done,
        }
    }

    #[test]
    fn summary_counts_done() {
        let items = [item("w1", "котик", false), item("w2", "логотип", true)];
        assert_eq!(summary(&items), "2 идеи · 1 сделано");
    }

    #[test]
    fn label_says_state_in_words() {
        assert_eq!(item_label(&item("w1", "котик", false)), "идея · котик");
        assert_eq!(item_label(&item("w1", "котик", true)), "сделано · котик");
    }

    #[test]
    fn empty_state_names_the_next_step() {
        assert!(empty_text().contains("Запиши идею"));
    }
}
