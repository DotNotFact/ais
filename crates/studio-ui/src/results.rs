//! Вкладка «Результаты» (задача 6.3): галерея файлов результата через песочницу фасада.
//!
//! Правила (план восстановления `D:\AI\docs\TODO_PATH.md`, 6.3;
//! `crates/studio-ui/AGENTS.md`):
//! - файлы только через песочницу фасада ([`ReadFacade::allowed_output_file`]), произвольные
//!   пути НЕ допускаются;
//! - отсутствующий файл явно помечен (удалён после генерации / генерация ещё идёт), вне
//!   песочницы — не показывается;
//! - превью отложены (нет image-зависимости — честный плейсхолдер; визуальная приёмка 6.5).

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
}
