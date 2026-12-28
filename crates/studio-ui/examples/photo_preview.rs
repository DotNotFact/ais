//! Изолированный экран «Создать» для визуальных проверок. Не подключает очередь владельца.
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use studio_ui::Shell;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let width: f32 = args[1].parse()?;
    let light = args[2] == "light";
    let height: f32 = args[3].parse()?;
    let dir = std::env::temp_dir().join(format!(
        "photo-preview-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    std::fs::create_dir(&dir)?;
    let path = dir.join("settings.json");
    std::fs::write(
        &path,
        serde_json::to_string(&serde_json::json!({"AiRoot":dir}))?,
    )?;
    let facade = studio_api::read::open_app(&path);
    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        let _ = cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/FiraCodeVF.ttf").as_slice(),
        )]);
        let bounds = Bounds::new(gpui_kit::Point::default(), size(px(width), px(height)));
        let opened = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("AIS photo preview".into()),
                    ..TitlebarOptions::default()
                }),
                focus: false,
                ..WindowOptions::default()
            },
            cx,
            |window, cx| {
                cx.new(|cx| {
                    let mut view = Shell::new(facade, window, cx);
                    view.show_custom_photo();
                    if light {
                        view.set_theme(studio_theme::Theme::Light);
                    }
                    view
                })
            },
        );
        if let Err(err) = opened {
            eprintln!("{err}");
            cx.quit();
        }
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
