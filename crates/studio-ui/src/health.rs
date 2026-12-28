//! Вкладка «Что работает»: индикаторы движков и ПК из снимка фасада.
//!
//! Источник данных — инъекция: снимок наполняет cli-refresher поверх
//! studio-proc (граница ui → core+theme+api; api → proc запрещён, decisions
//! 08.12). В окне, запущенном бинарником `ais-ui` без cli, продюсера
//! снимка нет — тогда честное «нет данных», не выдуманные значения.
//! Кнопок действий нет: запуск/остановка движков — действие владельца (правило 4).

use studio_api::ReadFacade;

/// Состояние вкладки «Что работает».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HealthState {
    /// Снимка нет (продюсер не наполнил): значения не выдумываются.
    NoData,
    /// Снимок есть — индикаторы считаются фасадой по порогам конфига.
    Live,
}

/// Состояние вкладки по снимку фасада.
#[must_use]
pub fn state(facade: &ReadFacade) -> HealthState {
    if facade.health_snapshot().is_some() {
        HealthState::Live
    } else {
        HealthState::NoData
    }
}

/// Текст честного «нет данных»: чего нет и почему.
#[must_use]
pub const fn no_data_text() -> &'static str {
    "Нет данных о движках и ПК. Снимок ещё не собран: его наполняет cli-refresher поверх studio-proc (запуск через `ais ui` или демон). Пустое состояние — не показатель здоровья."
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Фасад на временном `AiRoot` (реальный диск, моков нет).
    fn fixture(tag: &str) -> Arc<ReadFacade> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("studio-ui-health-{nanos}-{tag}"));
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
    fn no_snapshot_is_no_data() {
        let facade = fixture("nodata");
        assert_eq!(state(&facade), HealthState::NoData);
        assert!(
            facade.health_indicators().is_empty(),
            "нет снимка: индикаторов нет"
        );
    }

    #[test]
    fn injected_snapshot_is_live() {
        let facade = fixture("live");
        facade.set_health_snapshot(studio_api::health::HealthSnapshot {
            gpu: None,
            free_ram_gb: Some(16.0),
            disk_free_gb: Some(100.0),
            disk_name: "D:\\".to_owned(),
            comfy_alive: false,
            comfy_proc_visible: false,
            ollama_alive: false,
            llm_loaded_gb: 0.0,
            llm_loaded_names: Vec::new(),
            net_ok: Some(true),
            processes: Vec::new(),
            incidents: studio_api::health::IncidentsHealth::default(),
            audit_write_failures: 0,
        });
        assert_eq!(state(&facade), HealthState::Live);
        let indicators = facade.health_indicators();
        assert!(
            indicators
                .iter()
                .any(|i| i.key == "ram" && i.value.contains("16")),
            "RAM-индикатор из снимка: {indicators:?}"
        );
    }

    #[test]
    fn no_data_text_is_honest() {
        let text = no_data_text();
        assert!(text.contains("Нет данных"), "явное «нет данных»: {text}");
        assert!(!text.contains("всё в порядке"), "не здоровый статус");
        assert!(text.contains("cli-refresher"), "называет продюсера: {text}");
    }
}
