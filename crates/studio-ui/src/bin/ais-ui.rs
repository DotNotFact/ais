//! `ais-ui` — отдельный исполняемый файл окна AIS.
//!
//! Тот же запуск делает субкоманда `ais ui` (studio-cli): окно одно, код один —
//! [`studio_ui::run`]. Бинарник — место, где типизированная ошибка становится сообщением
//! пользователю (в библиотеке паник нет).

#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    if let Err(err) = studio_ui::run() {
        studio_ui::show_startup_error(&err.to_string());
        std::process::exit(1);
    }
}
