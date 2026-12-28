//! Палитра команд (Ctrl+K): список действий окна и фильтр по подстроке.
//!
//! Зачем: у владельца один вход ко всем разделам и к переключению темы — без поиска
//! по вкладкам. Модель чистая (без gpui), поэтому фильтр проверяется юнит-тестами.

use crate::Tab;

/// Действие команды.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Перейти в раздел.
    Go(Tab),
    /// Переключить тему.
    ToggleTheme,
}

/// Одна команда палитры.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// Стабильный id элемента (`command-<id>`).
    pub id: &'static str,
    /// Подпись (то, что читает владелец).
    pub label: &'static str,
    /// Пояснение одной строкой.
    pub hint: &'static str,
    /// Что произойдёт.
    pub action: Action,
}

/// Все команды окна: разделы и тема.
pub const COMMANDS: [Command; 10] = [
    Command {
        id: "create",
        label: "Создать",
        hint: "новая задача",
        action: Action::Go(Tab::Create),
    },
    Command {
        id: "queue",
        label: "Очередь",
        hint: "задачи и статусы",
        action: Action::Go(Tab::Queue),
    },
    Command {
        id: "results",
        label: "Результаты",
        hint: "файлы задач",
        action: Action::Go(Tab::Results),
    },
    Command {
        id: "compare",
        label: "Сравнить",
        hint: "карточки вкуса",
        action: Action::Go(Tab::Compare),
    },
    Command {
        id: "wishlist",
        label: "Хочу",
        hint: "идеи на потом",
        action: Action::Go(Tab::Wishlist),
    },
    Command {
        id: "health",
        label: "Что работает",
        hint: "движки и ПК",
        action: Action::Go(Tab::Health),
    },
    Command {
        id: "spend",
        label: "Расходы",
        hint: "токены и деньги прогонов",
        action: Action::Go(Tab::Spend),
    },
    Command {
        id: "settings",
        label: "Настройки",
        hint: "пути и числа",
        action: Action::Go(Tab::Settings),
    },
    Command {
        id: "docs",
        label: "Документы",
        hint: "база знаний",
        action: Action::Go(Tab::Docs),
    },
    Command {
        id: "theme",
        label: "Сменить тему",
        hint: "тёмная / светлая",
        action: Action::ToggleTheme,
    },
];

/// Команды, подходящие под запрос: пустой запрос — все; иначе fuzzy-ранг
/// (v6 палитра): префикс подписи > начало слова > подстрока > подпоследовательность.
///
/// Регистр не важен; совпавшие команды сортируются по рангу (стабильно).
#[must_use]
pub fn filter(query: &str) -> Vec<Command> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return COMMANDS.to_vec();
    }
    let mut scored: Vec<(u32, Command)> = COMMANDS
        .iter()
        .copied()
        .filter_map(|command| fuzzy_score(&needle, &command).map(|score| (score, command)))
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(_, command)| command).collect()
}

/// Ранг совпадения запроса с командой: `Some(ранг)` — команда подходит,
/// `None` — нет. Подпись весит больше пояснения. Запрос тримится здесь,
/// чтобы прямой вызов не расходился с [`filter`].
#[must_use]
pub fn fuzzy_score(needle: &str, command: &Command) -> Option<u32> {
    // Нормализация здесь, а не только в filter: label/hint ниже в нижнем
    // регистре, прямой вызов с « РЕЗ » обязан совпасть с путём через filter.
    let needle = needle.trim().to_lowercase();
    let label = command.label.to_lowercase();
    let hint = command.hint.to_lowercase();
    if label.starts_with(&needle) {
        return Some(4);
    }
    // Начало слова в подписи («Что работает» по запросу «раб»).
    if label
        .split_whitespace()
        .any(|word| word.starts_with(&needle))
    {
        return Some(3);
    }
    if label.contains(&needle) || hint.contains(&needle) {
        return Some(2);
    }
    if is_subsequence(&needle, &label) || is_subsequence(&needle, &hint) {
        return Some(1);
    }
    None
}

/// Индексы символов подписи, совпавших с запросом (для подсветки букв в
/// палитре, v6 `.cmd mark`): подстрока — её диапазон; иначе жадная
/// подпоследовательность по подписи. Пустой запрос — без подсветки.
#[must_use]
pub fn matched_indices(label: &str, query: &str) -> Vec<usize> {
    let needle: Vec<char> = query.trim().to_lowercase().chars().collect();
    if needle.is_empty() {
        return Vec::new();
    }
    // lowercase может менять число символов (İ → i̇): индексы разъедутся
    // с оригиналом — подсветку не рисуем вовсе, чем кривую (ревью NIT).
    if label.to_lowercase().chars().count() != label.chars().count() {
        return Vec::new();
    }
    let hay: Vec<char> = label.to_lowercase().chars().collect();
    // Подстрока: диапазон первого вхождения.
    if hay.len() >= needle.len() {
        for start in 0..=(hay.len() - needle.len()) {
            if hay[start..start + needle.len()] == needle[..] {
                return (start..start + needle.len()).collect();
            }
        }
    }
    // Жадная подпоследовательность.
    let mut out = Vec::new();
    let mut next_want = 0usize;
    for (index, ch) in hay.iter().enumerate() {
        if needle.get(next_want) == Some(ch) {
            out.push(index);
            next_want += 1;
        }
    }
    if out.len() == needle.len() {
        out
    } else {
        Vec::new()
    }
}

/// Подпоследовательность: все символы запроса идут по порядку (не подряд).
fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut rest = haystack.chars();
    needle
        .chars()
        .all(|want| rest.by_ref().any(|got| got == want))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_shows_every_command() {
        assert_eq!(filter("").len(), COMMANDS.len());
        assert_eq!(filter("   ").len(), COMMANDS.len());
    }

    #[test]
    fn query_filters_by_label_and_hint() {
        let found = filter("очеред");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].action, Action::Go(Tab::Queue));
        // Подстрока в пояснении тоже находит команду.
        assert_eq!(filter("идеи")[0].action, Action::Go(Tab::Wishlist));
        assert!(
            filter("нет-такого").is_empty(),
            "нет совпадений: список пуст"
        );
    }

    #[test]
    fn fuzzy_finds_by_subsequence_and_ranks_prefix_first() {
        // v6: «задч» находит «Очередь» (подпоследовательность в подсказке
        // «задачи…»); заодно — «задача»/«задач» соседей тем же рангом.
        let found = filter("задч");
        assert!(
            found.iter().any(|c| c.action == Action::Go(Tab::Queue)),
            "задч → Очередь"
        );
        assert_eq!(found.len(), 3);
        // Префикс — высший ранг: «рез» → «Результаты» первой.
        assert_eq!(filter("рез")[0].action, Action::Go(Tab::Results));
        // Начало слова: «раб» находит «Что работает».
        assert_eq!(filter("раб")[0].action, Action::Go(Tab::Health));
    }

    #[test]
    fn matched_indices_mark_substring_and_subsequence() {
        assert_eq!(matched_indices("Очередь", "черед"), vec![1, 2, 3, 4, 5]);
        assert_eq!(matched_indices("Очередь", "очр"), vec![0, 1, 3]);
        assert!(
            matched_indices("Очередь", "").is_empty(),
            "пустой запрос: подсветки нет"
        );
        assert!(
            matched_indices("Очередь", "zzz").is_empty(),
            "нет букв запроса: подсветки нет"
        );
        // «задч» в подписи нет (з) — подсветки нет, команду находит подсказка.
        assert!(
            matched_indices("Очередь", "задч").is_empty(),
            "в подписи нет: подсветки нет"
        );
        // lowercase расширяет İ в i̇ — индексы разъедутся с оригиналом,
        // честно без подсветки (не кривая проекция на чужие символы).
        assert!(
            matched_indices("İstanbul", "s").is_empty(),
            "проекция разъезжается: подсветки нет"
        );
    }

    #[test]
    fn fuzzy_score_direct_call_normalizes_case_and_space() {
        let results = COMMANDS
            .iter()
            .find(|c| c.id == "results")
            .expect("results в COMMANDS");
        assert_eq!(fuzzy_score(" РЕЗ ", results), Some(4));
        assert_eq!(fuzzy_score("Результаты", results), Some(4));
        assert_eq!(fuzzy_score("нет-такого", results), None);
    }

    #[test]
    fn every_tab_has_a_command() {
        for tab in Tab::ALL {
            assert!(
                COMMANDS
                    .iter()
                    .any(|command| command.action == Action::Go(tab)),
                "{:?} есть в палитре",
                tab.label()
            );
        }
    }
}
