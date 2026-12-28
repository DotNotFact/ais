//! Render the actual GPUI component in hidden windows. No app data or queue.
//! Run from the workspace with `cargo run -p studio-ui --example loader_frames`.

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Context, Window, WindowBounds, WindowOptions, div, px, size};
use studio_theme::Palette;
use studio_ui::{gpui_color, loader};

struct Gallery(Palette);

impl Render for Gallery {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.0;
        div()
            .flex()
            .flex_col()
            .size_full()
            .gap(px(16.))
            .p(px(16.))
            .font_family(studio_theme::tokens::FONT_FAMILY)
            .bg(gpui_color(p.bg))
            .text_color(gpui_color(p.text))
            .child(loader::conveyor(
                p,
                "#1 · Город на рассвете",
                "Генерация",
                loader::Progress::Live(0.81),
                false,
            ))
            .child(loader::conveyor(
                p,
                "#2 · Титры",
                "Загрузка модели",
                loader::Progress::Unknown,
                false,
            ))
            .child(loader::loader(p, "Экспорт", Some(1.0), true))
            .child(loader::conveyor(
                p,
                "#4 · Переход",
                "Рендер кадра",
                loader::Progress::Estimate(0.42),
                true,
            ))
    }
}

fn main() {
    let dest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/loader-frames");
    std::fs::create_dir_all(&dest).expect("create output");
    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        cx.text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!(
                "../assets/fonts/FiraCodeVF.ttf"
            ))])
            .expect("font");
        let mut frames = Vec::new();
        for width in [375_u16, 768, 1280] {
            for (name, palette) in [("dark", Palette::DARK), ("light", Palette::LIGHT)] {
                let bounds = Bounds::centered(None, size(px(f32::from(width)), px(440.)), cx);
                let win = gpui_kit::open_window(
                    WindowOptions {
                        show: false,
                        focus: false,
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        ..WindowOptions::default()
                    },
                    cx,
                    |_, cx| cx.new(|_| Gallery(palette)),
                )
                .expect("open window");
                win.0
                    .update(cx, |_, window, _| {
                        window.resize(size(px(f32::from(width)), px(450.)));
                    })
                    .expect("resize");
                frames.push((width, name, win.0));
            }
        }
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(300))
                .await;
            cx.update(|cx| {
                for (width, name, handle) in frames {
                    handle
                        .update(cx, |_, window, cx| {
                            window.bounds_changed(cx);
                            window.draw(cx).clear(cx);
                            let img = window.render_to_image().expect("offscreen renderer");
                            assert!(
                                img.width() >= u32::from(width),
                                "renderer at {:?} / {:?}",
                                img.dimensions(),
                                window.viewport_size()
                            );
                            img.save(dest.join(format!("{width}-{name}.png")))
                                .expect("save PNG");
                        })
                        .expect("draw");
                }
                cx.quit();
            });
        })
        .detach();
    });
}
