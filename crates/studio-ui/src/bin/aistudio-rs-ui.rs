//! `aistudio-rs-ui` — окно оболочки студии отдельным бинарником (задача 6.1a «запуск окна»).
//!
//! Тот же запуск делает субкоманда `aistudio-rs ui` (studio-cli): окно одно, код один —
//! [`studio_ui::run`]. Бинарник — место, где типизированная ошибка становится сообщением
//! пользователю (в библиотеке паник нет).

fn main() {
    if let Err(err) = studio_ui::run(studio_ui::DEFAULT_PROJECT) {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
