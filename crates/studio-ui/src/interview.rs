//! Пошаговый диалог-интервью в окне (BACKLOG §2, скилл `harness-interview`):
//! банк вопросов и сборка брифа из ответов.
//!
//! Правила скилла (`.agents/skills/harness-interview/SKILL.md`): один вопрос за
//! раз, у вопроса 2–3 варианта, рекомендация — первая в списке; сухие факты;
//! не больше 12 вопросов на режим; нет ответа — «неизвестно», а не догадка.
//! Банк — `reference.md` скилла; режимы план/задача/фича/очистка — те же, что
//! у кнопки «Режим» панели harness (коммит 200a1b2, `HARNESS_MODES`).

use std::collections::BTreeMap;

/// Один вопрос интервью: ключ ответа (`id`), текст и варианты.
///
/// Первый вариант — рекомендация; пустой список — свободный ответ. `Copy`:
/// поля только ссылки, наборы режимов собираются индексацией общего блока.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// Режимные вопросы «план» (структура `PROMPT_SYSTEM_PLAN`: цель, контекст,
/// шаги, критерии, риски и откат). Свободные ответы — без вариантов.
const PLAN_EXTRA: [InterviewQuestion; 3] = [
    InterviewQuestion {
        id: "plan-steps",
        text: "Из каких шагов состоит план?",
        options: &[],
    },
    InterviewQuestion {
        id: "plan-acceptance",
        text: "Критерии приёмки плана?",
        options: &[],
    },
    InterviewQuestion {
        id: "plan-rollback",
        text: "Риски и откат?",
        options: &[],
    },
];

/// Режимные вопросы «задача» (банк №3 главный результат, №5 границы,
/// №10 горизонт года).
const TASK_EXTRA: [InterviewQuestion; 3] = [
    InterviewQuestion {
        id: "task-outcome",
        text: "Главный результат через месяц?",
        options: &[],
    },
    InterviewQuestion {
        id: "task-scope",
        text: "Что точно НЕ входит?",
        options: &[],
    },
    InterviewQuestion {
        id: "task-horizon",
        text: "Что будет через год?",
        options: &["поддерживать", "заморозить", "выбросить"],
    },
];

/// Режимные вопросы «фича» (структура `PROMPT_SYSTEM_FEATURE`: сценарий,
/// поведение, границы).
const FEATURE_EXTRA: [InterviewQuestion; 3] = [
    InterviewQuestion {
        id: "feature-scenario",
        text: "Пользователь и сценарий?",
        options: &[],
    },
    InterviewQuestion {
        id: "feature-behavior",
        text: "Поведение: шаги пользователя и ответ системы?",
        options: &[],
    },
    InterviewQuestion {
        id: "feature-boundaries",
        text: "Границы фичи (что вне скоупа)?",
        options: &[],
    },
];

/// Режимные вопросы «очистка» (структура `PROMPT_SYSTEM_CLEAN`: сохранить все
/// факты, числа, имена; не добавить своего).
const CLEAN_EXTRA: [InterviewQuestion; 3] = [
    InterviewQuestion {
        id: "clean-text",
        text: "Какой текст чистим?",
        options: &[],
    },
    InterviewQuestion {
        id: "clean-keep",
        text: "Что сохранить невредимым (факты, числа, имена)?",
        options: &[],
    },
    InterviewQuestion {
        id: "clean-structure",
        text: "Можно ли менять структуру?",
        options: &[
            "сохранить структуру",
            "разрешить перестановку",
            "можно переписать",
        ],
    },
];

/// Набор вопросов режима «план»: общий блок + режимные (8 ≤ 12 — правило скилла).
pub const PLAN_QUESTIONS: [InterviewQuestion; 8] = [
    CORE_QUESTIONS[0],
    CORE_QUESTIONS[1],
    CORE_QUESTIONS[2],
    CORE_QUESTIONS[3],
    CORE_QUESTIONS[4],
    PLAN_EXTRA[0],
    PLAN_EXTRA[1],
    PLAN_EXTRA[2],
];

/// Набор вопросов режима «задача»: общий блок + режимные.
pub const TASK_QUESTIONS: [InterviewQuestion; 8] = [
    CORE_QUESTIONS[0],
    CORE_QUESTIONS[1],
    CORE_QUESTIONS[2],
    CORE_QUESTIONS[3],
    CORE_QUESTIONS[4],
    TASK_EXTRA[0],
    TASK_EXTRA[1],
    TASK_EXTRA[2],
];

/// Набор вопросов режима «фича»: общий блок + режимные.
pub const FEATURE_QUESTIONS: [InterviewQuestion; 8] = [
    CORE_QUESTIONS[0],
    CORE_QUESTIONS[1],
    CORE_QUESTIONS[2],
    CORE_QUESTIONS[3],
    CORE_QUESTIONS[4],
    FEATURE_EXTRA[0],
    FEATURE_EXTRA[1],
    FEATURE_EXTRA[2],
];

/// Набор вопросов режима «очистка»: общий блок + режимные.
pub const CLEAN_QUESTIONS: [InterviewQuestion; 8] = [
    CORE_QUESTIONS[0],
    CORE_QUESTIONS[1],
    CORE_QUESTIONS[2],
    CORE_QUESTIONS[3],
    CORE_QUESTIONS[4],
    CLEAN_EXTRA[0],
    CLEAN_EXTRA[1],
    CLEAN_EXTRA[2],
];

/// Банк вопросов режима: общий блок + режимные (план/задача/фича/очистка).
/// Неизвестный режим сворачивается в «задача» (как `prompt_system` фасада).
#[must_use]
pub fn questions_for(mode: &str) -> &'static [InterviewQuestion] {
    match mode.trim().to_ascii_lowercase().as_str() {
        "plan" => &PLAN_QUESTIONS,
        "feature" => &FEATURE_QUESTIONS,
        "clean" => &CLEAN_QUESTIONS,
        _ => &TASK_QUESTIONS,
    }
}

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

/// Бриф из ответов диалога: вопрос → ответ, без ответа — «неизвестно».
///
/// Скилл: неизвестное честно неизвестно, не подменяем догадкой. Выход — текст
/// идеи для существующего переписывания брифа (фасад `generate_prompt`).
#[must_use]
pub fn assemble_brief(
    mode: &str,
    questions: &[InterviewQuestion],
    answers: &BTreeMap<String, String>,
) -> String {
    let mut lines = vec![format!("Режим: {mode}")];
    let mut unknown = 0;
    for question in questions {
        match answers.get(question.id) {
            Some(answer) if !answer.trim().is_empty() => {
                lines.push(format!("{} {}", question.text, answer.trim()));
            }
            _ => {
                lines.push(format!("{} неизвестно", question.text));
                unknown += 1;
            }
        }
    }
    if unknown > 0 {
        lines.push(format!("Неизвестно: {unknown} пунктов"));
    }
    lines.join("\n")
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

    /// Каждый режим (план/задача/фича/очистка) — свой набор: общий блок +
    /// режимные, id уникальны, не больше 12 (правило скилла), режимные
    /// отличаются от общего блока.
    #[test]
    fn each_mode_has_own_question_set() {
        let modes = [
            ("plan", &PLAN_QUESTIONS),
            ("task", &TASK_QUESTIONS),
            ("feature", &FEATURE_QUESTIONS),
            ("clean", &CLEAN_QUESTIONS),
        ];
        for (mode, questions) in modes {
            assert!(questions.len() <= 12, "режим {mode}: не больше 12 вопросов");
            let ids: BTreeSet<&str> = questions.iter().map(|q| q.id).collect();
            assert_eq!(ids.len(), questions.len(), "режим {mode}: id уникальны");
            // Общий блок (purpose/audience/success/risks/language) входит в каждый режим.
            for core in &CORE_QUESTIONS {
                assert!(
                    questions.iter().any(|q| q.id == core.id),
                    "режим {mode}: общий вопрос «{}» на месте",
                    core.id
                );
            }
            // Режимный вопрос (отличный от общего блока) есть у каждого режима.
            assert!(
                questions
                    .iter()
                    .any(|q| !CORE_QUESTIONS.iter().any(|c| c.id == q.id)),
                "режим {mode}: есть свой режимный вопрос"
            );
        }
        // Наборы режимов различаются режимной частью.
        assert_ne!(PLAN_QUESTIONS[5].id, TASK_QUESTIONS[5].id);
        assert_ne!(TASK_QUESTIONS[5].id, FEATURE_QUESTIONS[5].id);
        assert_ne!(FEATURE_QUESTIONS[5].id, CLEAN_QUESTIONS[5].id);
    }

    /// `questions_for` по строке режима: план/фича/очистка — свои наборы,
    /// неизвестный режим сворачивается в «задача» (как `prompt_system` фасада).
    #[test]
    fn questions_for_maps_mode_to_set() {
        assert_eq!(questions_for("plan").len(), PLAN_QUESTIONS.len());
        assert_eq!(
            questions_for("PLAN").len(),
            PLAN_QUESTIONS.len(),
            "регистр не важен"
        );
        assert_eq!(questions_for("feature").len(), FEATURE_QUESTIONS.len());
        assert_eq!(questions_for("clean").len(), CLEAN_QUESTIONS.len());
        assert_eq!(questions_for("task").len(), TASK_QUESTIONS.len());
        assert_eq!(
            questions_for("нет-такого").len(),
            TASK_QUESTIONS.len(),
            "неизвестный режим — задача"
        );
        assert_eq!(questions_for("plan")[5].id, "plan-steps");
        assert_eq!(questions_for("clean")[5].id, "clean-text");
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

    /// Бриф: ответ → строка «вопрос ответ»; без ответа — «неизвестно» и сводка
    /// «Неизвестно: N пунктов» (скилл: неизвестное не подменяем догадкой).
    #[test]
    fn assemble_brief_marks_unknowns() {
        let mut answers = BTreeMap::new();
        answers.insert("purpose".to_string(), "десктоп".to_string());
        let brief = assemble_brief("plan", &PLAN_QUESTIONS, &answers);
        assert!(brief.starts_with("Режим: plan"), "режим первой строкой");
        assert!(
            brief.contains("Что ты делаешь? десктоп"),
            "ответ на месте: {brief}"
        );
        assert!(brief.contains("неизвестно"), "без ответа — неизвестно");
        assert!(
            brief.contains("Неизвестно:"),
            "сводка неизвестных есть: {brief}"
        );
        // Все ответы — сводки «Неизвестно» нет.
        let mut full = BTreeMap::new();
        for question in &PLAN_QUESTIONS {
            full.insert(question.id.to_string(), "ок".to_string());
        }
        let complete = assemble_brief("plan", &PLAN_QUESTIONS, &full);
        assert!(!complete.contains("Неизвестно:"), "полный бриф без сводки");
    }
}
