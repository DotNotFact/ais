//! Экран выбора хранилища и переподключения (ROOT R2.3, 26.12.2026).
//!
//! Контракт ROOT: «Чистый AIS открывается без моделей, обязательного движка и
//! скачиваний. До выбора функции и папки никаких записей в хранилище». Пока
//! хранилище недоступно, экран ЗАМЕНЯЕТ основной каркас окна (шапка/навигация/
//! статус-строка скрыты): делать в окне нечего, а записи до выбора нет.
//!
//! Два состояния ([`StorageStatus`], R2.2) — два экрана выбора:
//! - `Unbound` — «хранилище не привязано»: чистый старт, папка ещё не выбрана;
//! - `Unavailable` — «хранилище недоступно» (смена буквы диска и т.п.):
//!   «что случилось» (`reason`) и «что сделать» (`hint`) — дословно из ядра.
//!
//! После успешной привязки чистого старта — шаг предложения раскладки
//! ([`studio_core::settings::suggest_layout`]: четыре относительных пути
//! `AIS\modules/models/workflows/cache`). Создание подпапок — только по явному
//! подтверждению владельца (кнопка «Создать папки» или Enter); «Пропустить»
//! (или Esc) не создаёт ничего. Переподключение (Unavailable) после привязки
//! сразу возвращает основной Shell: раскладка у восстановленного хранилища
//! своя, повторное предложение — шум.
//!
//! Модуль ЧИСТЫЙ: текст и структура, без I/O и без gpui (образец — `settings.rs`
//! и `suggest_layout` в ядре). Вид — [`Shell`](crate::Shell) в lib.rs.

use studio_core::settings::StorageStatus;

/// Шаг экрана выбора хранилища.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Step {
    /// Выбор/переподключение: ввод пути + кнопка привязки.
    #[default]
    Choose,
    /// Предложение раскладки после успешной привязки чистого старта:
    /// четыре относительных пути + «Создать папки»/«Пропустить».
    Layout,
}

/// Текст шага выбора: заголовок (состояние), «что случилось», «что сделать»
/// и подпись главной кнопки.
pub struct ChooseView {
    /// Заголовок — состояние хранилища (без точки: короткий статус).
    pub title: &'static str,
    /// Что случилось: для [`StorageStatus::Unavailable`] — `reason` дословно.
    pub happened: String,
    /// Что сделать: для [`StorageStatus::Unavailable`] — `hint` дословно.
    pub action: String,
    /// Подпись главной кнопки: первый выбор — «Привязать», повтор после
    /// потери корня — «Переподключить» (действие одно — [`crate::Shell`]).
    pub bind_label: &'static str,
}

/// Экран выбора по состоянию хранилища: `None` — хранилище доступно,
/// экран не нужен (основной каркас окна).
#[must_use]
pub fn choose_view(status: &StorageStatus) -> Option<ChooseView> {
    match status {
        StorageStatus::Unbound => Some(ChooseView {
            title: "хранилище не привязано",
            happened:
                "settings.json отсутствует — чистый старт: папка хранилища студии ещё не выбрана."
                    .to_owned(),
            action: "Выбери папку хранилища — привязка сохранит settings.json с этим путём."
                .to_owned(),
            bind_label: "Привязать",
        }),
        StorageStatus::Unavailable { reason, hint } => Some(ChooseView {
            title: "хранилище недоступно",
            happened: reason.clone(),
            action: hint.clone(),
            bind_label: "Переподключить",
        }),
        StorageStatus::Available => None,
    }
}

/// Шаг предложения раскладки: заголовок с выбранным корнем и относительные
/// пути — дословно из ядра.
///
/// Имена папок — контракт ROOT, разделитель — формат Windows (R2.1). UI пути
/// не выдумывает и не форматирует.
#[must_use]
pub fn layout_view(root: &str) -> (String, Vec<&'static str>) {
    let entries = studio_core::settings::suggest_layout(std::path::Path::new(root));
    let heading = format!("Корень привязан: {root}. Студия предлагает четыре папки:");
    (
        heading,
        entries.iter().map(|entry| entry.relative).collect(),
    )
}

/// Подсказка горячих клавиш экрана (UIX: строка подсказки с горячими
/// клавишами): шаг → подпись.
#[must_use]
pub const fn hotkey_hint(step: Step) -> &'static str {
    match step {
        Step::Choose => "Enter — привязать · Esc — отмена",
        Step::Layout => "Enter — создать папки · Esc — пропустить",
    }
}

/// Обычный запуск получает обработчик от приложения. После выбора папки
/// обработчик создаётся по первому запросу владельца в этой сессии.
#[derive(Default)]
pub(crate) enum WorkerStart {
    #[default]
    Managed,
    Deferred,
}

impl WorkerStart {
    pub(crate) fn ensure(
        &mut self,
        start: impl FnOnce() -> std::io::Result<()>,
    ) -> std::io::Result<()> {
        if matches!(self, Self::Deferred) {
            start()?;
            *self = Self::Managed;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_worker_retries_a_failed_claim_and_never_starts_twice() {
        let mut managed = WorkerStart::default();
        managed
            .ensure(|| panic!("already managed"))
            .expect("no call");
        let mut start = WorkerStart::Deferred;
        let mut calls = 0;
        assert!(
            start
                .ensure(|| {
                    calls += 1;
                    Err(std::io::Error::other("busy"))
                })
                .is_err()
        );
        start
            .ensure(|| {
                calls += 1;
                Ok(())
            })
            .expect("retry");
        start.ensure(|| panic!("duplicate")).expect("single worker");
        assert_eq!(calls, 2);
    }

    /// Unbound — «что случилось» + «что сделать»: чистый старт, не поломка.
    #[test]
    fn unbound_view_explains_clean_start() {
        let view = choose_view(&StorageStatus::Unbound).expect("выбор нужен");
        assert_eq!(view.title, "хранилище не привязано");
        assert!(view.happened.contains("settings.json"), "{}", view.happened);
        assert!(!view.action.is_empty(), "«что сделать» есть");
        assert_eq!(view.bind_label, "Привязать");
    }

    /// Unavailable — reason и hint ДОСЛОВО из ядра (R2.2): UI не переписывает
    /// причину потери хранилища.
    #[test]
    fn unavailable_view_is_verbatim_from_core() {
        let reason = "папка хранилища не найдена: диск сменил букву".to_owned();
        let hint = "переподключи хранилище: выбери доступную папку".to_owned();
        let view = choose_view(&StorageStatus::Unavailable {
            reason: reason.clone(),
            hint: hint.clone(),
        })
        .expect("переподключение нужно");
        assert_eq!(view.title, "хранилище недоступно");
        assert_eq!(view.happened, reason);
        assert_eq!(view.action, hint);
        assert_eq!(view.bind_label, "Переподключить");
    }

    /// Available — экрана выбора нет (основной каркас).
    #[test]
    fn available_view_is_none() {
        assert!(choose_view(&StorageStatus::Available).is_none());
    }

    /// Предложение раскладки — четыре относительных пути дословно из ядра
    /// (контракт ROOT: AIS/modules, AIS/models, AIS/workflows, AIS/cache).
    #[test]
    fn layout_view_is_core_relative_paths() {
        let chosen = std::env::temp_dir().join("Хранилище");
        let folder = chosen.to_string_lossy();
        let (heading, paths) = layout_view(&folder);
        assert!(heading.contains(folder.as_ref()), "{heading}");
        assert_eq!(
            paths,
            studio_core::settings::AIS_LAYOUT_DIRS,
            "пути — дословно из ядра"
        );
        assert_eq!(paths.len(), 4);
    }

    /// Подсказка клавиш меняется по шагу.
    #[test]
    fn hotkey_hint_per_step() {
        assert!(hotkey_hint(Step::Choose).contains("Esc"));
        assert!(hotkey_hint(Step::Layout).contains("Enter"));
    }
}
