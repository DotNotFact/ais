//! Окно студии (задача 6.1a «запуск окна»): настоящий `gpui-kit` Application с оболочкой
//! [`crate::Shell`].
//!
//! Один и тот же запуск дают два входа: бинарник `aistudio-rs-ui` (этот крейт,
//! `src/bin/aistudio-rs-ui.rs`) и субкоманда `aistudio-rs ui` (studio-cli, D-P6-5). Окно и
//! поведение у них одни — второго кода окна нет.
//!
//! Библиотека не паникует (studio-rs/AGENTS.md): [`run`] возвращает типизированный [`RunError`];
//! преобразование в пользовательское сообщение происходит только в бинарнике/CLI. Начальная
//! геометрия окна — формально утверждённое исключение из правила «числа — только из config»
//! (studio-rs/docs/decisions.md 09.12.2026): это не визуальный токен и не бизнес-константа,
//! значение закреплено тестом. Шаг сетки, кегли и все цвета по-прежнему только из `studio-theme`.

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use studio_api::read;

use crate::Shell;

/// Гарнитура Fira Code (OFL-1.1, `assets/fonts/OFL.txt`) — встраивается в exe:
/// на машине пользователя шрифт может отсутствовать, а дизайн требует mono везде
/// (design-v6 `styles.css:71`, токен `studio_theme::tokens::FONT_FAMILY`).
const FIRA_CODE_VF: &[u8] = include_bytes!("../assets/fonts/FiraCodeVF.ttf");

/// Зарегистрировать Fira Code в текстовой системе и назначить её темой
/// gpui-kit (свои div-ы красятся `.font_family` в корне, компоненты кита —
/// через тему). Ошибка регистрации не фатальна: платформа подставит fallback.
fn register_font(cx: &mut App) {
    let _ = cx
        .text_system()
        .add_fonts(vec![std::borrow::Cow::Borrowed(FIRA_CODE_VF)]);
    if cx.try_global::<gpui_kit::component::Theme>().is_some() {
        let theme = cx.global_mut::<gpui_kit::component::Theme>();
        theme.font_family = studio_theme::tokens::FONT_FAMILY.into();
        theme.mono_font_family = studio_theme::tokens::FONT_FAMILY.into();
    }
}

/// Ширина окна, px. Начальная геометрия — утверждённое исключение (decisions.md 09.12.2026);
/// смена значения требует обновления решения и теста `window_geometry_is_approved_exception`.
pub const WINDOW_WIDTH_PX: f32 = 1280.0;

/// Высота окна, px. То же исключение, что и у [`WINDOW_WIDTH_PX`].
pub const WINDOW_HEIGHT_PX: f32 = 800.0;

/// Ошибка запуска окна оболочки. Библиотека не паникует: причина возвращается вызывающей
/// стороне, пользовательское сообщение делает бинарник/CLI.
#[derive(Clone, Debug, thiserror::Error)]
pub enum RunError {
    /// Окно не открылось (нет драйвера/дисплея): причина платформы встроена дословно.
    #[error("окно оболочки не открылось: {0} — проверь дисплей/драйвер и запусти снова")]
    WindowOpen(String),
    /// Запуск завершился, не открыв окно (окно не создано и приложение не завершилось с ошибкой).
    #[error("окно оболочки не открылось: запуск завершился без окна")]
    WindowNotOpened,
}

/// Открыть окно оболочки и держать его, пока пользователь не закроет.
///
/// Поток блокируется до закрытия окна — это цикл событий платформы.
/// Окно не открылось — [`RunError`], без паники: приложение завершается с ошибкой.
///
/// # Errors
///
/// [`RunError::WindowOpen`] — платформа не смогла открыть окно (причина дословно);
/// [`RunError::WindowNotOpened`] — защитная ветка: цикл завершился без замыкания запуска.
/// Замыкание `Application::run` требует `'static`, поэтому исход несётся в общем
/// [`OnceLock`](std::sync::OnceLock), а не в мутируемой локальной переменной.
pub fn run() -> Result<(), RunError> {
    // Модель вкладки «Создать» (задача 6.1b): фасад собирается одной сборкой приложения
    // (паритет старта демона, studio-cli daemon.rs:49–66); путь settings.json общий
    // с CLI (studio_api::read::default_settings_path — единственный источник).
    let facade = read::open_app(&read::default_settings_path());
    run_with_facade(facade)
}

/// Тот же запуск окна с готовым фасадом (cli-слой кладёт сюда фасад демона
/// и refresher health поверх studio-proc: граница ui→proc запрещена).
///
/// # Errors
///
/// Те же, что у [`run`].
pub fn run_with_facade(facade: Arc<studio_api::ReadFacade>) -> Result<(), RunError> {
    let outcome = std::sync::Arc::new(std::sync::OnceLock::new());
    let outcome_for_app = std::sync::Arc::clone(&outcome);
    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        register_font(cx);
        let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH_PX), px(WINDOW_HEIGHT_PX)), cx);
        match gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Проект называется «ais» (аббревиатура AI Studio): заголовок окна.
                titlebar: Some(TitlebarOptions {
                    title: Some("ais".into()),
                    ..TitlebarOptions::default()
                }),
                ..WindowOptions::default()
            },
            cx,
            |window, cx| cx.new(|cx| Shell::new(Arc::clone(&facade), window, cx)),
        ) {
            Ok(_) => {
                // set() после первой записи возвращает ошибку — её намеренно нет:
                // исход один, первым и остаётся.
                let _ = outcome_for_app.set(Ok(()));
                cx.activate(true);
            }
            Err(err) => {
                let _ = outcome_for_app.set(Err(RunError::WindowOpen(err.to_string())));
                cx.quit();
            }
        }
    });
    match outcome.get() {
        Some(Ok(())) => Ok(()),
        Some(Err(err)) => Err(err.clone()),
        // Защитная ветка: цикл платформы завершился, не выполнив замыкание запуска.
        None => Err(RunError::WindowNotOpened),
    }
}
