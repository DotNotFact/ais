//! Задача 3.1 — публичный API studio-core глазами потребителя (крейт вне studio-core):
//! загрузка реального `recipes.json` (снимок `D:\AI\app\recipes.json`, 11 рецептов,
//! `//`-комментарии — parity-map:121), таблица истинности `license_ok`, валидация
//! манифеста плагина. Юнит-тесты модулей — в `src/`; здесь — только внешний контур.

use studio_core::{Engine, Kind, license_ok, load_recipes, validate_plugin_manifest};

const REAL: &str = include_str!("data/recipes.json");

#[test]
fn real_recipes_json_loads_via_public_api() {
    let loaded = load_recipes(REAL);
    assert!(loaded.broken.is_empty(), "битые: {:?}", loaded.broken);
    assert_eq!(loaded.recipes.len(), 11);
    // Kind/Engine — строгие enum (parity-map:63); реальные данные во все варианты попадают.
    let kinds: std::collections::HashSet<Kind> = loaded.recipes.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Images,
            Kind::Videos,
            Kind::Audio,
            Kind::ThreeD,
            Kind::Text
        ]
        .into_iter()
        .collect()
    );
    let engines: std::collections::HashSet<Engine> =
        loaded.recipes.iter().map(|r| r.engine).collect();
    assert_eq!(
        engines,
        [
            Engine::Comfy,
            Engine::Tts,
            Engine::Film,
            Engine::Mesh,
            Engine::None
        ]
        .into_iter()
        .collect()
    );
}

#[test]
fn real_recipes_licenses_pass_license_ok() {
    // Правило 3: все лицензии «uses» реального файла — в allowlist (LicenseOk).
    let loaded = load_recipes(REAL);
    let mut n = 0;
    for r in &loaded.recipes {
        for u in &r.uses {
            assert!(license_ok(&u.license), "«{}»: «{}»", r.key, u.license);
            assert!(u.commercial());
            n += 1;
        }
    }
    assert!(n >= 10, "ожидались uses из снимка, проверено: {n}");
}

#[test]
fn license_ok_spot_table_via_public_api() {
    // Дословно Recipes.cs:254–261 (полная таблица — в src/license.rs).
    assert!(license_ok("Apache-2.0"));
    assert!(license_ok("MIT"));
    assert!(!license_ok(""));
    assert!(!license_ok("   "));
    assert!(!license_ok("CC-BY-NC 4.0"));
    assert!(!license_ok("не свой"), "«свой» — StartsWith, не Contains");
    assert!(license_ok("  свой  "));
}

#[test]
fn plugin_manifest_via_public_api() {
    // Валидный манифест плагина принимается; занятый ключ — отказ дословно как C#.
    let ok = validate_plugin_manifest(
        "myplug",
        r#"{ "key": "myplug", "version": "1.0" }"#,
        &["photo".to_string()],
    )
    .expect("валидный манифест");
    assert_eq!(ok.key, "myplug");
    let taken = validate_plugin_manifest(
        "myplug",
        r#"{ "key": "myplug", "version": "1.0" }"#,
        &["myplug".to_string()],
    )
    .unwrap_err();
    assert_eq!(taken.to_string(), "ключ «myplug» уже занят рецептом");
}
