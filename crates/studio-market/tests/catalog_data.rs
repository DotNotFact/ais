//! Тесты PACK.1 на РЕАЛЬНЫХ данных каталога (`data/catalog.json`).
//!
//! Пять гейтов из H-плана (строка PACK): (а) схема валидна на реальных данных;
//! (б) «без личных путей» — regex `[A-Z]:\\` и `C:\Users` по файлу каталога пуст;
//! (в) формат версии комплекта (semver); (д) неизвестные поля явны (`unknown`,
//! не null-заглушки); (е) зависимости/лицензии не пустые у кандидатов.
//!
//! Паттерны путей в этом файле — единственное законное место (тест-гейт: он ПРОВЕРЯЕТ
//! отсутствие личных путей в данных). Мутационная проверка гейта (б): добавить в
//! `data/catalog.json` путь вида «диск:\папка» — тест краснеет.

use std::path::PathBuf;
use std::sync::LazyLock;

use regex::Regex;
use studio_market::catalog::{
    KitStatus, SCHEMA_VERSION, load_catalog, load_catalog_file, validate_catalog,
};

fn catalog_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("catalog.json")
}

fn real_catalog_text() -> String {
    std::fs::read_to_string(catalog_path()).expect("data/catalog.json читается")
}

/// (а) Схема валидна на реальных данных каталога.
#[test]
fn real_catalog_data_is_valid() {
    let catalog = load_catalog_file(&catalog_path()).expect("реальный каталог грузится");
    assert_eq!(catalog.catalog_version, SCHEMA_VERSION);
    assert!(!catalog.kits.is_empty(), "каталог непустой");
    // Кандидаты PACK.1: фото×2, видео, 3D, озвучка×2, музыка, текст-LLM.
    // K07 добавляет два независимых назначения к восьми PACK.1.
    assert_eq!(catalog.kits.len(), 10);
    for id in [
        "ais.photo.flux2-klein",
        "ais.photo.z-image-turbo",
        "ais.video.ltx25",
        "ais.threed.pixal3d",
        "ais.voice.qwen3-tts",
        "ais.voice.chatterbox",
        "ais.audio.ace-step",
        "ais.text.llm-ollama",
        "ais.svg.editable",
        "ais.motion.local",
    ] {
        assert!(catalog.kits.iter().any(|k| k.id == id), "missing {id}");
    }
    validate_catalog(&catalog).expect("валидатор принимает реальные данные");
    for kit in &catalog.kits {
        assert!(!kit.components.is_empty(), "комплект {} непустой", kit.id);
        assert!(
            !kit.evidence.trim().is_empty(),
            "у {} есть источник-доказательство",
            kit.id
        );
    }
}

/// (б) Гейт «без личных путей»: в файле каталога нет абсолютных путей машины.
#[test]
fn no_personal_paths_in_catalog_file() {
    static DRIVE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[A-Z]:\\").unwrap_or_else(|e| {
            unreachable!("статический паттерн [A-Z]:\\\\ — литерал; не компилируется: {e}")
        })
    });
    static USERS_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)c:\\users").unwrap_or_else(|e| {
            unreachable!("статический паттерн (?i)c:\\users — литерал; не компилируется: {e}")
        })
    });
    let text = real_catalog_text();
    let hits: Vec<&str> = DRIVE_RE.find_iter(&text).map(|m| m.as_str()).collect();
    assert!(hits.is_empty(), "личный путь в каталоге: {hits:?}");
    let users: Vec<&str> = USERS_RE.find_iter(&text).map(|m| m.as_str()).collect();
    assert!(
        users.is_empty(),
        "путь профиля владельца в каталоге: {users:?}"
    );
}

/// (в) Формат версии комплекта: строгий semver MAJOR.MINOR.PATCH без ведущих
/// нулей (тот же паттерн, что в `is_semver` загрузчика — ревью R1 находка 4).
#[test]
fn kit_versions_are_semver() {
    static SEMVER_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$").unwrap_or_else(|e| {
            unreachable!(
                "статический паттерн ^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)$ — литерал; не компилируется: {e}"
            )
        })
    });
    let catalog = load_catalog_file(&catalog_path()).expect("реальный каталог грузится");
    for kit in &catalog.kits {
        assert!(
            SEMVER_RE.is_match(&kit.version),
            "версия комплекта {} не semver: {}",
            kit.id,
            kit.version
        );
    }
}

/// (д) Неизвестные поля явны: литерал `unknown`, а не null-заглушка.
#[test]
fn unknown_fields_are_explicit_not_null() {
    let text = real_catalog_text();
    // Ни одного null в JSON каталога: неизвестное — строка "unknown".
    assert!(
        !text.contains("null"),
        "null-заглушка в каталоге — неизвестное должно быть \"unknown\""
    );
    // Явное «неизвестно» в данных есть (размеры/хеши не выдуманы).
    assert!(
        text.contains("\"unknown\""),
        "в каталоге есть честные unknown"
    );
    // Мутационная проверка семантики: null в поле величины — ошибка разбора.
    let with_null = text.replace("\"size_bytes\": \"unknown\"", "\"size_bytes\": null");
    assert_ne!(with_null, text, "подстановка должна сработать на данных");
    let err = load_catalog(&with_null).unwrap_err();
    assert!(
        err.to_string().contains("null") || err.to_string().contains("unknown"),
        "null отклонён загрузчиком: {err}"
    );
}

/// (е) Зависимости и лицензии не пустые у кандидатов; поля hardware-совместимости
/// (GPU/VRAM/RAM/место/ОС — фундамент PACK.2) присутствуют в схеме каждого компонента.
#[test]
fn dependencies_and_licenses_are_not_empty() {
    let catalog = load_catalog_file(&catalog_path()).expect("реальный каталог грузится");
    for kit in &catalog.kits {
        assert!(!kit.components.is_empty(), "{}: компоненты есть", kit.id);
        for component in &kit.components {
            assert!(
                !component.license.trim().is_empty(),
                "{}: лицензия не пустая",
                component.id
            );
            assert!(
                !component.evidence.trim().is_empty(),
                "{}: источник-доказательство компонента есть",
                component.id
            );
            assert!(
                !component.platforms.is_empty(),
                "{}: ОС указана",
                component.id
            );
            // Поля обязательны в схеме (serde-сериализация) — значения могут быть
            // честным unknown; отсутствие поля = поломка схемы, а не «пусто».
            let value = serde_json::to_value(component).expect("сериализация компонента");
            let obj = value.as_object().expect("компонент — объект JSON");
            for key in [
                "gpu_min",
                "gpu_recommended",
                "vram_gb",
                "ram_gb",
                "disk_gb",
                "platforms",
            ] {
                assert!(
                    obj.contains_key(key),
                    "{}: поле {key} присутствует в схеме",
                    component.id
                );
            }
        }
    }
    // Реальные связи зависимостей: у видео- и 3D-комплектов есть рёбра depends_on
    // (мутация: очистить depends_on у LTX-2.5 — тест краснеет).
    let video = catalog
        .kits
        .iter()
        .find(|k| k.id == "ais.video.ltx25")
        .expect("видео-комплект в каталоге");
    assert!(
        video.components.iter().any(|c| !c.depends_on.is_empty()),
        "у LTX-2.5 есть зависимости компонентов"
    );
    let threed = catalog
        .kits
        .iter()
        .find(|k| k.id == "ais.threed.pixal3d")
        .expect("3D-комплект в каталоге");
    let pixal = threed
        .components
        .iter()
        .find(|c| c.id == "model.pixal3d-int8")
        .expect("Pixal3D в 3D-комплекте");
    assert!(
        pixal.depends_on.len() >= 2,
        "Pixal3D зависит от энкодера и VAE: {:?}",
        pixal.depends_on
    );
}

/// Честный статус: озвучка-кандидаты помечены «отсутствует-ныне» (tts-venv /
/// tts-chatterbox отсутствуют на диске — docs/deferred.md:6-32, инвентаризация
/// docs/PACK-INVENTORY.md). Каталог не скрывает статус.
#[test]
fn voice_kits_carry_honest_absent_status() {
    let catalog = load_catalog_file(&catalog_path()).expect("реальный каталог грузится");
    for id in ["ais.voice.qwen3-tts", "ais.voice.chatterbox"] {
        let kit = catalog.kits.iter().find(|k| k.id == id).expect(id);
        assert_eq!(kit.status, KitStatus::AbsentNow, "{id}: статус честный");
    }
}
