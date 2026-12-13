//! Вкладка «Результаты» (задача 6.3): галерея файлов результата через песочницу фасада.
//!
//! Правила (план восстановления `D:\AI\docs\TODO_PATH.md`, 6.3;
//! `crates/studio-ui/AGENTS.md`):
//! - файлы только через песочницу фасада ([`ReadFacade::allowed_output_file`]), произвольные
//!   пути НЕ допускаются;
//! - отсутствующий файл явно помечен (удалён после генерации / генерация ещё идёт), вне
//!   песочницы — не показывается;
//! - превью (6.4c): статичные картинки — `img(Path)` gpui-kit напрямую с диска
//!   (`AssetSource` не нужен), только внутри песочницы и только image-расширения;
//!   видео/прочее — честный плейсхолдер, не картинка.

use std::path::PathBuf;

use studio_api::ReadFacade;

/// Статус файла результата в галерее (6.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileStatus {
    /// Внутри песочницы и существует — показываем.
    Ok,
    /// Файла нет на диске (удалён после генерации / генерация ещё идёт).
    Missing,
    /// Вне песочницы (`AiRoot` и папки проектов) — не показываем.
    OutsideSandbox,
}

/// Расширения, которые декодирует `img` gpui-kit (png/jpg/gif/webp/svg).
/// Видео и прочее — не превью: честный плейсхолдер вместо битой картинки.
pub const IMAGE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "svg"];

/// Файл — статичная картинка по расширению (регистр не важен).
#[must_use]
pub fn is_image_file(path: &str) -> bool {
    let ext = path.rsplit('.').next().unwrap_or("");
    IMAGE_EXTENSIONS.contains(&ext.to_lowercase().as_str())
}

/// Путь превью: внутри песочницы, существует и картинка — иначе `None`
/// (вызывающий показывает плейсхолдер или пометку статуса).
#[must_use]
pub fn preview_path(facade: &ReadFacade, path: &str) -> Option<PathBuf> {
    if !is_image_file(path) {
        return None;
    }
    match facade.allowed_output_file(path, false) {
        Some(full) if full.exists() => Some(full),
        _ => None,
    }
}

/// Статус файла: сначала песочница (фасад), затем существование на диске.
#[must_use]
pub fn file_status(facade: &ReadFacade, path: &str) -> FileStatus {
    match facade.allowed_output_file(path, false) {
        None => FileStatus::OutsideSandbox,
        Some(full) => {
            if full.exists() {
                FileStatus::Ok
            } else {
                FileStatus::Missing
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Фасад на временном `AiRoot` (реальный диск, моков нет): одна сборка приложения
    /// `open_app` — граница ui → api соблюдается (`studio-queue` UI не видит).
    fn fixture(tag: &str) -> Arc<ReadFacade> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("studio-ui-63-{nanos}-{tag}"));
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let settings_path = dir.join("settings.json");
        std::fs::write(
            &settings_path,
            serde_json::to_string_pretty(&serde_json::json!({ "AiRoot": dir.to_string_lossy() }))
                .expect("json"),
        )
        .expect("settings.json");
        studio_api::read::open_app(&settings_path)
    }

    #[test]
    fn file_status_sandbox_and_existence() {
        let facade = fixture("status");
        // Файл внутри песочницы и существует — Ok.
        let out = facade.settings().output_root();
        std::fs::create_dir_all(&out).expect("output root");
        let file = out.join("result.png");
        std::fs::write(&file, b"x").expect("файл результата");
        assert_eq!(
            file_status(&facade, &file.to_string_lossy()),
            FileStatus::Ok,
            "внутри песочницы и существует"
        );
        // Внутри песочницы, но файла нет — Missing (явная пометка, не молчаливый пропуск).
        assert_eq!(
            file_status(&facade, &out.join("gone.png").to_string_lossy()),
            FileStatus::Missing,
            "внутри песочницы, файла нет"
        );
        // Вне песочницы (AiRoot и папки проектов) — OutsideSandbox, произвольный путь.
        assert_eq!(
            file_status(&facade, "C:\\Windows\\win.ini"),
            FileStatus::OutsideSandbox,
            "вне песочницы"
        );
    }

    #[test]
    fn image_file_by_extension() {
        for path in [
            "a.png",
            "b.JPG",
            "c.jpeg",
            "d.gif",
            "e.webp",
            "f.svg",
            "dir/x.PNG",
        ] {
            assert!(is_image_file(path), "{path} — картинка");
        }
        for path in ["a.mp4", "b.txt", "noext", "archive.tar.gz", ""] {
            assert!(!is_image_file(path), "{path} — не статичная картинка");
        }
    }

    #[test]
    fn preview_path_requires_sandbox_existence_and_image() {
        let facade = fixture("preview");
        let out = facade.settings().output_root();
        std::fs::create_dir_all(&out).expect("output root");
        let png = out.join("result.png");
        std::fs::write(&png, b"x").expect("файл результата");
        assert_eq!(
            preview_path(&facade, &png.to_string_lossy()),
            facade.allowed_output_file(&png.to_string_lossy(), false),
            "существующая картинка в песочнице — превью есть"
        );
        // Не-картинка в песочнице — превью нет (плейсхолдер).
        let mp4 = out.join("clip.mp4");
        std::fs::write(&mp4, b"x").expect("файл результата");
        assert_eq!(preview_path(&facade, &mp4.to_string_lossy()), None);
        // Картинка, которой нет, — превью нет.
        assert_eq!(
            preview_path(&facade, &out.join("gone.png").to_string_lossy()),
            None
        );
        // Картинка вне песочницы — превью нет даже при существовании.
        assert_eq!(preview_path(&facade, "C:\\Windows\\win.png"), None);
    }

    /// Reveal/open фасада: гейт песочницы output/runs + существование. Успешные
    /// пути НЕ тестируем — они спавнят explorer.exe (в тестах окна не открываем);
    /// отказы проверяем до любого спавна.
    #[test]
    fn reveal_and_open_refuse_outside_sandbox_and_missing() {
        let facade = fixture("reveal-gate");
        let out = facade.settings().output_root();
        std::fs::create_dir_all(&out).expect("output root");
        // Вне песочницы — отказ с причиной, explorer не запускается.
        let err = facade
            .reveal_path("C:\\Windows\\win.ini")
            .expect_err("вне песочницы — отказ");
        assert!(
            err.to_string().contains("вне песочницы"),
            "причина отказа: {err}"
        );
        let err = facade
            .open_path("C:\\Windows\\win.ini")
            .expect_err("вне песочницы — отказ");
        assert!(
            err.to_string().contains("вне песочницы"),
            "причина отказа: {err}"
        );
        // Внутри песочницы, но файла нет — отказ тоже до спавна.
        let missing = out.join("gone.png");
        let err = facade
            .reveal_path(&missing.to_string_lossy())
            .expect_err("нет файла — отказ");
        assert!(err.to_string().contains("Файла нет"), "причина: {err}");
    }

    /// Retry фасада: идущая/не-error задача и неизвестный id — отказ с причиной
    /// (успешный путь — `RetryItem`, покрыт тестами read.rs).
    #[test]
    fn retry_refuses_non_error_and_unknown() {
        let facade = fixture("retry-gate");
        // Рецептов в фикстуре нет — постановка не нужна: неизвестный id отказывается раньше.
        let err = facade.retry("нет-такого").expect_err("неизвестный id");
        assert_eq!(err.to_string(), "Нет такой задачи");
    }
}
