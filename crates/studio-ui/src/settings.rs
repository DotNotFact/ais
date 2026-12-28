//! Вкладка «Настройки» (задача 6.4 + правка 6.4b): числа и пути из [`SettingsView`].
//!
//! Правила (план восстановления `D:\AI\docs\TODO_PATH.md`, 6.4;
//! `crates/studio-ui/AGENTS.md`):
//! - все числа и пути — ТОЛЬКО из конфига ([`SettingsView`] — модель фасада); UI их не
//!   вычисляет и не дублирует (числа — только из config, AGENTS.md);
//! - правка (6.4b): только `default_count` и `rewrite_mode` — через фасад
//!   (`update_default_count`/`update_rewrite_mode`): валидация ядра → атомарная
//!   запись → замена в памяти; отказ дословно в статус-строку. Остальные поля
//!   read-only (пути производны, порт занят демоном);
//! - `load_warning` показывается дословно: владелец видит причину, почему настройки взяты
//!   по умолчанию, а не с диска (честность — не молчаливый фолбэк, Settings.cs:85).

use studio_api::SettingsView;

/// Одна строка «Настройки» только для чтения: ключ (id элемента), подпись, значение
/// (из модели фасада — UI не вычисляет).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingRow {
    /// Стабильный id элемента (`settings-row-<key>`) — headless-тесты и хоткеи.
    pub key: &'static str,
    /// Группа экрана (v6: секции-карточки) — только заголовок-разделитель,
    /// значения остаются read-only до задачи 6.4b.
    pub group: &'static str,
    /// Подпись по-русски (как в C#-студии); это текст UI, не число из конфига.
    pub label: &'static str,
    /// Значение из модели (конфиг); UI его не вычисляет и не форматирует сверх `ToString`.
    pub value: String,
}

/// Строки «Настройки» только для чтения: 10 полей [`SettingsView`] (все, кроме
/// `load_warning` — он отдельным баннером `settings-warning`, не строкой), порядок
/// детерминированный.
///
/// Числа (порт демона, число вариантов по умолчанию) — из конфига;
/// UI их не дублирует.
#[must_use]
pub fn rows(view: &SettingsView) -> Vec<SettingRow> {
    vec![
        SettingRow {
            key: "ai-root",
            group: "Пути",
            label: "Корень AI",
            value: view.ai_root.clone(),
        },
        SettingRow {
            key: "app-dir",
            group: "Пути",
            label: "Папка app",
            value: view.data_dir.clone(),
        },
        SettingRow {
            key: "output-root",
            group: "Пути",
            label: "Корень результатов",
            value: view.output_root.clone(),
        },
        SettingRow {
            key: "queue-file",
            group: "Пути",
            label: "Файл очереди",
            value: view.queue_file.clone(),
        },
        SettingRow {
            key: "comfy-url",
            group: "Движки и демон",
            label: "ComfyUI",
            value: view.comfy_url.clone(),
        },
        SettingRow {
            key: "ollama-url",
            group: "Движки и демон",
            label: "Ollama",
            value: view.ollama_url.clone(),
        },
        SettingRow {
            key: "daemon-port",
            group: "Движки и демон",
            label: "Порт демона",
            value: view.daemon_port.to_string(),
        },
        SettingRow {
            key: "llm-model",
            group: "Модели",
            label: "Модель LLM",
            value: view.llm_model.clone(),
        },
        SettingRow {
            key: "rewrite-mode",
            group: "Модели",
            label: "Режим переписчика",
            value: view.rewrite_mode.clone(),
        },
        SettingRow {
            key: "default-count",
            group: "Модели",
            label: "Вариантов по умолчанию",
            value: view.default_count.to_string(),
        },
    ]
}

/// Причина, почему настройки взяты по умолчанию, а не с диска
/// (`Settings::load_warning`, Settings.cs:85) — дословно; `None` — настройки с диска.
#[must_use]
pub fn load_warning(view: &SettingsView) -> Option<&str> {
    view.load_warning.as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Фасад на временном `AiRoot` (реальный диск, моков нет): одна сборка приложения
    /// `open_app` — граница ui → api соблюдается (образец — фикстура 6.3 в results.rs).
    fn fixture(tag: &str, settings_json: &serde_json::Value) -> Arc<studio_api::ReadFacade> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("studio-ui-64-{nanos}-{tag}"));
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let settings_path = dir.join("settings.json");
        std::fs::write(
            &settings_path,
            serde_json::to_string_pretty(&settings_json).expect("json"),
        )
        .expect("settings.json");
        studio_api::read::open_app(&settings_path)
    }

    /// Строки покрывают ВСЕ поля модели: значения совпадают с [`SettingsView`] фикстуры
    /// (числа и пути — из конфига, не из UI-литералов); порядок детерминированный.
    #[test]
    fn rows_mirror_settings_view_from_real_disk() {
        let root = std::env::temp_dir();
        let facade = fixture(
            "rows",
            &serde_json::json!({ "AiRoot": root.to_string_lossy() }),
        );
        let view = facade.settings_view();
        let rows = rows(&view);
        // 10 из 11 полей SettingsView — строками (load_warning — отдельный баннер
        // settings-warning); полнота, не выборочность.
        assert_eq!(rows.len(), 10);
        let keys: Vec<&str> = rows.iter().map(|r| r.key).collect();
        assert_eq!(
            keys,
            [
                "ai-root",
                "app-dir",
                "output-root",
                "queue-file",
                "comfy-url",
                "ollama-url",
                "daemon-port",
                "llm-model",
                "rewrite-mode",
                "default-count",
            ],
            "порядок строк детерминированный"
        );
        // Значения — из модели (конфиг), а не UI-литералы.
        let ai_root = rows.iter().find(|r| r.key == "ai-root").expect("ai-root");
        assert_eq!(ai_root.value, view.ai_root);
        let port = rows.iter().find(|r| r.key == "daemon-port").expect("port");
        assert_eq!(port.value, view.daemon_port.to_string());
        let count = rows
            .iter()
            .find(|r| r.key == "default-count")
            .expect("count");
        assert_eq!(count.value, view.default_count.to_string());
    }

    /// Чистые настройки с диска — предупреждения НЕТ (`load_warning` = None): не
    /// показываем фантомную причину.
    #[test]
    fn no_warning_for_clean_settings() {
        let root = std::env::temp_dir();
        let facade = fixture(
            "clean",
            &serde_json::json!({ "AiRoot": root.to_string_lossy() }),
        );
        let view = facade.settings_view();
        assert!(
            load_warning(&view).is_none(),
            "настройки с диска — без причины"
        );
    }

    /// Битый settings.json — причина дословно (`load_warning` Some): владелец видит,
    /// почему настройки взяты по умолчанию (честность, Settings.cs:109–111).
    #[test]
    fn warning_verbatim_for_corrupt_settings() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("studio-ui-64-{nanos}-corrupt"));
        std::fs::create_dir_all(&dir).expect("временный каталог");
        let settings_path = dir.join("settings.json");
        // Битый JSON (не закрывается) → Settings::load откладывает файл + дефолты + причина.
        std::fs::write(&settings_path, "{ не валидный json").expect("settings.json");
        let facade = studio_api::read::open_app(&settings_path);
        let view = facade.settings_view();
        let warning = load_warning(&view).expect("битый файл — причина есть");
        assert!(!warning.is_empty(), "битый файл: предупреждение не пустое");
        // Причина — не пустая и не «здоровый» текст: она объясняет фолбэк.
        assert!(
            warning.contains("settings.json"),
            "причина называет файл: {warning}"
        );
    }
}
