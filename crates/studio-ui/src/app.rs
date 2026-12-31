//! Окно студии (задача 6.1a «запуск окна»): настоящий `gpui-kit` Application с оболочкой
//! [`crate::Shell`].
//!
//! Один и тот же запуск дают два входа: бинарник `ais-ui` (этот крейт,
//! `src/bin/ais-ui.rs`) и субкоманда `ais ui` (studio-cli, D-P6-5). Окно и
//! поведение у них одни — второго кода окна нет.
//!
//! Библиотека не паникует (AGENTS.md): [`run`] возвращает типизированный [`RunError`];
//! преобразование в пользовательское сообщение происходит только в бинарнике/CLI. Начальная
//! геометрия окна — формально утверждённое исключение из правила «числа — только из config»
//! (docs/decisions.md 09.12.2026): это не визуальный токен и не бизнес-константа,
//! значение закреплено тестом. Шаг сетки, кегли и все цвета по-прежнему только из `studio-theme`.

use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use studio_api::read;

use crate::Shell;

// Сначала занимаем порт. При ошибке сохранения профиля отправитель
// уничтожается и слушатель закрывается, не приняв ни одного запроса.
struct PendingApi {
    gate: std::sync::mpsc::Sender<()>,
    #[cfg(test)]
    port: u16,
}
impl PendingApi {
    fn start(self) {
        let _ = self.gate.send(());
    }
}

fn prepare_api(facade: &Arc<studio_api::ReadFacade>) -> Result<PendingApi, RunError> {
    let settings = facade.settings();
    let server = studio_api::http::HttpServer::bind(
        settings.daemon_port,
        studio_api::endpoints::router(facade),
        &settings,
    )
    .map_err(|err| RunError::WindowOpen(err.to_string()))?;
    #[cfg(test)]
    let port = server.local_addr().port();
    let (gate, ready) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("ais-desktop-http".into())
        .spawn(move || {
            if ready.recv().is_ok()
                && let Err(err) = server.serve()
            {
                eprintln!("API окна недоступен: {err}");
            }
        })
        .map_err(|err| RunError::WindowOpen(err.to_string()))?;
    Ok(PendingApi {
        gate,
        #[cfg(test)]
        port,
    })
}

pub fn connect(
    facade: &studio_api::ReadFacade,
    root: &std::path::Path,
    desktop: bool,
) -> Result<Arc<studio_api::ReadFacade>, String> {
    let mut pending = None;
    let active = facade
        .connect_storage_checked(root, |active| {
            if desktop {
                pending = Some(prepare_api(active).map_err(|err| {
                    studio_core::SettingsError::BindRoot {
                        path: root.display().to_string(),
                        reason: err.to_string(),
                        hint: "Проверьте порт API и закройте второй экземпляр AIS".into(),
                    }
                })?);
            }
            Ok(())
        })
        .map_err(|err| err.to_string())?;
    if let Some(api) = pending {
        api.start();
    }
    Ok(active)
}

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
    // Both desktop entry points use this facade. Do not leave an inert Start button.
    // ROOT (26.12.2026, docs/decisions.md): непривязанный профиль — без воркер-цикла:
    // claim_queue создаёт data\queue и queue.json.worker.lock (запись в хранилище).
    // Окно открывается без записей; воркер поднимется после привязки (выбор папки — раунд 2).
    let _worker = if matches!(
        facade.storage_status(),
        studio_core::settings::StorageStatus::Available
    ) {
        let api = prepare_api(&facade)?;
        let worker = studio_api::worker::spawn_loop(Arc::clone(&facade))
            .map_err(|e| RunError::WindowOpen(e.to_string()))?;
        api.start();
        Some(worker)
    } else {
        None
    };
    let outcome = std::sync::Arc::new(std::sync::OnceLock::new());
    let outcome_for_app = std::sync::Arc::clone(&outcome);
    gpui_kit::application().run(move |cx: &mut App| {
        gpui_kit::init(cx);
        register_font(cx);
        let bounds = Bounds::centered(None, size(px(WINDOW_WIDTH_PX), px(WINDOW_HEIGHT_PX)), cx);
        match gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Заголовок окна AIS.
                titlebar: Some(TitlebarOptions {
                    title: Some("ais".into()),
                    ..TitlebarOptions::default()
                }),
                ..WindowOptions::default()
            },
            cx,
            |window, cx| {
                cx.new(|cx| {
                    let mut shell = Shell::new(Arc::clone(&facade), window, cx);
                    shell.desktop_api = true;
                    shell
                })
            },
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};
    use studio_api::{KnownQueueStatus, QueueStatus, http::Client};

    fn temp() -> PathBuf {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("ais-desktop-{}-{nonce}", std::process::id()));
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(
            root.join("data/recipes.json"),
            r#"[{"key":"photo","engine":"comfy","kind":"Images"}]"#,
        )
        .unwrap();
        root
    }

    #[test]
    fn desktop_http_shared_queue_on_start_and_after_binding() {
        for bound in [true, false] {
            let root = temp();
            let path = root.join("settings.json");
            let mut profile = serde_json::json!({"ToolPolicy":"never","DaemonPort":0});
            if bound {
                profile["AiRoot"] = serde_json::json!(root);
            }
            fs::write(&path, profile.to_string()).unwrap();
            let facade = read::open_app(&path);
            let mut listener = None;
            let facade = if bound {
                listener = Some(prepare_api(&facade).unwrap());
                facade
            } else {
                assert!(!facade.settings().is_bound());
                facade
                    .connect_storage_checked(&root, |new| {
                        listener = Some(prepare_api(new).unwrap());
                        Ok(())
                    })
                    .unwrap()
            };
            let listener = listener.unwrap();
            let mut settings = facade.settings();
            settings.daemon_port = listener.port;
            listener.start();
            let cli = Client::new(&settings);
            let (code, body) = cli
                .post_json(
                    "/api/run",
                    &serde_json::json!({"recipe":"photo","topic":"Коты","text":"Тихий двор"}),
                )
                .unwrap();
            assert_eq!(code, 200, "{body}");
            let snap = facade.queue_snapshot();
            assert!(!snap.running);
            assert_eq!(snap.rows.len(), 1);
            assert_eq!(snap.rows[0].id, body["id"].as_str().unwrap());
            assert_eq!(
                snap.rows[0].status,
                QueueStatus::Known(KnownQueueStatus::Waiting)
            );
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn desktop_http_occupied_port_keeps_profile_unchanged() {
        let root = temp();
        let path = root.join("settings.json");
        let pending_root = root.join("pending");
        let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = taken.local_addr().unwrap();
        // Keep the unbound profile inside the fixture, including its initial AiRoot.
        let original = serde_json::json!({
            "AiRoot": pending_root,
            "StoragePending": true,
            "DaemonPort": addr.port(),
        })
        .to_string();
        fs::write(&path, &original).unwrap();
        let facade = read::open_app(&path);
        let settings = facade.settings();
        assert_eq!(settings.file_path(), Some(path.as_path()));
        assert_eq!(std::path::Path::new(&settings.ai_root), pending_root);
        assert_eq!(settings.daemon_port, addr.port());
        assert!(!settings.is_bound());
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes(), "open_app");

        let reason = connect(&facade, &root, true)
            .err()
            .expect("an occupied HTTP port must reject storage binding");
        assert!(reason.contains(&addr.to_string()), "{reason}");
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes(), "connect");
        let settings = facade.settings();
        assert!(!settings.is_bound());
        assert_eq!(std::path::Path::new(&settings.ai_root), pending_root);
        fs::remove_dir_all(root).unwrap();
    }
}
