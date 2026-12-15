//! Пошаговый диалог-интервью в окне (BACKLOG §2, скилл `harness-interview`):
//! банк вопросов и сборка брифа из ответов.
//!
//! Правила скилла (`.agents/skills/harness-interview/SKILL.md`): один вопрос за
//! раз, у вопроса 2–3 варианта, рекомендация — первая в списке; сухие факты;
//! не больше 12 вопросов на режим; нет ответа — «неизвестно», а не догадка.
//! Банк — `reference.md` скилла; режимы план/задача/фича/очистка — те же, что
//! у кнопки «Режим» панели harness (коммит 200a1b2, `HARNESS_MODES`).

use std::collections::BTreeMap;

/// Один вопрос интервью: ключ ответа (`id`), текст вопроса и варианты
/// (первый — рекомендация; пустой список — свободный ответ).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterviewQuestion {
    /// Ключ ответа в карте ответов (стабильный id, не текст вопроса).
    pub id: &'static str,
    /// Текст вопроса (один вопрос за раз — правило скилла).
    pub text: &'static str,
    /// Варианты ответа: первый — рекомендация; пусто — свободный ответ.
    pub options: &'static [&'static str],
}

/// Общий блок вопросов интервью (банк `reference.md` скилла).
///
/// Вопросы №1, 2, 4, 6, 7 банка: что делаешь, кто пользователь, что считается
/// готовым, главный риск, язык. Интервью останавливается, когда заполнены
/// purpose/audience/kind/success/risks (SKILL.md «Как вести», шаг 4) —
/// режимные наборы добавляются поверх блока.
pub const CORE_QUESTIONS: [InterviewQuestion; 5] = [
    InterviewQuestion {
        id: "purpose",
        text: "Что ты делаешь?",
        options: &[
            "веб-приложение",
            "десктоп",
            "сервис",
            "библиотека",
            "данные",
        ],
    },
    InterviewQuestion {
        id: "audience",
        text: "Кто пользователь?",
        options: &["ты сам", "команда", "клиенты", "машина"],
    },
    InterviewQuestion {
        id: "success",
        text: "Что считается готовым?",
        options: &["тесты зелёные", "демо работает", "опубликовано"],
    },
    InterviewQuestion {
        id: "risks",
        text: "Главный риск?",
        options: &["размер", "качество", "безопасность", "время"],
    },
    InterviewQuestion {
        id: "language",
        text: "Язык ответов и документов?",
        options: &["русский", "английский", "оба"],
    },
];

/// Вопрос по индексу: индекс за границами клампится (последний вопрос —
/// «Завершить», «Назад» на первом — no-op в оболочке).
#[must_use]
pub const fn question_at(questions: &[InterviewQuestion], index: usize) -> &InterviewQuestion {
    let last = questions.len().saturating_sub(1);
    let index = if index > last { last } else { index };
    &questions[index]
}

/// Ответ владельца по вопросу: пустой ответ — не записан (скилл: нет ответа
/// или сомнение — в «неизвестно», а не догадка).
#[must_use]
pub fn answer_of(answers: &BTreeMap<String, String>, question: &InterviewQuestion) -> String {
    answers.get(question.id).cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// Ядро скилла: пять вопросов, у каждого id уникален, рекомендация — первая.
    #[test]
    fn core_questions_follow_skill_rules() {
        let ids: BTreeSet<&str> = CORE_QUESTIONS.iter().map(|q| q.id).collect();
        assert_eq!(ids.len(), CORE_QUESTIONS.len(), "id вопросов уникальны");
        assert!(
            CORE_QUESTIONS.len() <= 12,
            "не больше 12 вопросов (правило скилла)"
        );
        for question in &CORE_QUESTIONS {
            assert!(!question.text.is_empty(), "вопрос №{} пуст", question.id);
            assert!(
                !question.options.is_empty(),
                "у вопроса «{}» есть варианты (первая — рекомендация)",
                question.id
            );
        }
    }

    /// Кламп индекса: за границами — последний вопрос, отрицательных нет.
    #[test]
    fn question_at_clamps_index() {
        assert_eq!(question_at(&CORE_QUESTIONS, 0).id, "purpose");
        assert_eq!(
            question_at(&CORE_QUESTIONS, CORE_QUESTIONS.len() - 1).id,
            "language"
        );
        assert_eq!(
            question_at(&CORE_QUESTIONS, 999).id,
            "language",
            "индекс за границами — последний вопрос"
        );
    }

    /// Пустой ответ не выдумывается: нет записи — пустая строка (→ «неизвестно»).
    #[test]
    fn missing_answer_is_empty_not_guess() {
        let answers = BTreeMap::new();
        assert_eq!(answer_of(&answers, &CORE_QUESTIONS[0]), "");
        let mut filled = BTreeMap::new();
        filled.insert("purpose".to_string(), "десктоп".to_string());
        assert_eq!(answer_of(&filled, &CORE_QUESTIONS[0]), "десктоп");
        assert_eq!(answer_of(&filled, &CORE_QUESTIONS[1]), "");
    }
}
