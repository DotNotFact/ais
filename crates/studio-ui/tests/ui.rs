//! Headless UI-тест оболочки (задача 6.0): рендер кадра, клик по вкладке, клик по
//! переключателю темы, чтение строки статуса через AccessKit-элемент.
//!
//! Правило `crates/studio-ui/AGENTS.md`: тест ведёт себя как человек (клик по элементу),
//! а не вызывает обработчики напрямую.

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Bounds, TestAppContext, WindowBounds, WindowOptions, px, size};
use studio_ui::Shell;

fn open_shell(cx: &mut TestAppContext) -> gpui_kit::AnyWindowHandle {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    gpui_kit::Point::default(),
                    size(px(1280.), px(800.)),
                ))),
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|_| Shell::new("Общий")),
        )
        .expect("окно оболочки")
        .0
    })
}

#[gpui_kit::test]
fn shell_switches_tab_and_theme_through_ui(cx: &mut TestAppContext) {
    let handle = open_shell(cx);

    let _ = cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Создать · Тёмная"),
            "стартовое состояние"
        );

        window.click("tab-queue", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Тёмная"),
            "клик по вкладке «Очередь»"
        );

        window.click("theme-toggle", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Очередь · Светлая"),
            "клик по переключателю темы"
        );

        // Негатив: вкладка остаётся прежней после переключения темы, а не сбрасывается.
        window.click("tab-settings", cx);
        window.render_frame(cx);
        assert_eq!(
            window.find("status").label(),
            Some("Настройки · Светлая"),
            "вкладка «Настройки» на светлой теме"
        );
    });
}
