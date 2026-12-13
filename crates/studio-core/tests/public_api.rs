//! Задача 3.1 — публичный API studio-core глазами потребителя (крейт вне studio-core):
//! загрузка реального `recipes.json` (снимок `D:\AI\app\recipes.json`, 11 рецептов,
//! `//`-комментарии — parity-map:121), таблица истинности `license_ok`, валидация
//! манифеста плагина. Юнит-тесты модулей — в `src/`; здесь — только внешний контур.

use studio_core::projects::{Project, brand, parse_registry, prompt_path, resolve, roots, seed};
use studio_core::sandbox::FsFacts;
use studio_core::settings::Settings;
use studio_core::{Engine, Kind, license_ok, load_recipes, validate_plugin_manifest};

const REAL: &str = include_str!("data/recipes.json");

/// Снимок реального `D:\AI\app\projects.json` (06.12.2026) — как `data/settings.json` в 3.4.
const REAL_PROJECTS: &str = include_str!("data/projects.json");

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

/// Факты диска для внешнего контура: существование — реальный ФС (временный каталог);
/// симлинков нет. Мок НЕ подменяет логику — только факты диска (как `TmpFacts` в sandbox.rs).
struct PathFacts;

impl FsFacts for PathFacts {
    fn exists(&self, path: &std::path::Path) -> bool {
        path.exists()
    }
    fn resolve_link_target(&self, _path: &std::path::Path) -> Option<std::path::PathBuf> {
        None
    }
}

#[test]
fn real_projects_json_via_public_api() {
    // Реальный app\projects.json (parity-map:153) разбирается публичным API и равен Seed при
    // дефолтных настройках («всё в реестре», C# Root()Projects.cs:41–43).
    let reg = parse_registry(REAL_PROJECTS).expect("реальный projects.json разбирается");
    assert_eq!(reg, seed(&Settings::default()));
    // Резолв — SelfTest.cs:438–440.
    assert_eq!(resolve(&reg, None, "Ponial").id, "ponial");
    let project = resolve(&reg, None, "Brand/Реклама");
    assert_eq!(project.id, "brand");
    assert!(brand(Some(project.as_ref())));
    assert_eq!(resolve(&reg, Some("ponial"), "Brand").id, "ponial");
    // Корни окна (Projects.cs:107–113): в реальном реестре outputRoot пуст у всех — общая
    // OutputRoot.
    assert_eq!(
        roots(&Settings::default(), &reg),
        [r"D:\AI\output".to_string()]
    );
}

#[test]
fn prompt_path_via_public_api() {
    // PromptPath (Projects.cs:98–104): promptsDir проекта важнее app\prompts; rooted-имя
    // (кандидат labs/плагин) — как есть; чтение файла — вызывающая сторона (Program.cs:1270).
    let dir = std::env::temp_dir().join(format!("studio-core-api-prompt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("временный каталог создаётся");
    std::fs::write(dir.join("clean.md"), "бриф").expect("файл создаётся");
    let mut s = Settings::default();
    s.ai_root = dir.to_string_lossy().into_owned();
    let facts = PathFacts;
    let p = Project {
        prompts_dir: dir.to_string_lossy().into_owned(),
        ..Project::default()
    };
    assert_eq!(
        prompt_path(&facts, &s, Some(&p), "clean.md"),
        dir.join("clean.md")
    );
    assert_eq!(
        prompt_path(&facts, &s, Some(&p), "no-such.md"),
        s.data_dir().join("prompts").join("no-such.md")
    );
    assert_eq!(
        prompt_path(&facts, &s, None, r"D:\labs\c.md"),
        std::path::Path::new(r"D:\labs\c.md")
    );
    let _ = std::fs::remove_dir_all(&dir);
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
