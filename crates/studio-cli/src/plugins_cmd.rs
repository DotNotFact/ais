//! Команда `plugins` (паритет C# `Plugins.Report`, Recipes.cs:271–285):
//! список загруженных плагинов с проверкой и битые — с причинами.
//! Код возврата 1, если есть проблемы или битые (как C#).

use std::path::Path;

use studio_core::Settings;
use studio_core::load::BrokenEntry;
use studio_core::recipe::{Engine, Kind, Recipe};

/// Имя движка как в recipes.json (C# строка; enum serde lowercase).
const fn engine_label(engine: Engine) -> &'static str {
    match engine {
        Engine::Comfy => "comfy",
        Engine::Tts => "tts",
        Engine::Film => "film",
        Engine::Mesh => "mesh",
        Engine::None => "none",
    }
}

/// Kind как подпапка output (C# строка kind, 3d — строчными).
const fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Images => "Images",
        Kind::Videos => "Videos",
        Kind::Audio => "Audio",
        Kind::ThreeD => "3d",
        Kind::Text => "Text",
    }
}

/// Отчёт текстом + код возврата (чистая часть — тестируется без диска).
#[must_use]
pub fn format_report(
    recipes: &[Recipe],
    broken: &[BrokenEntry],
    root: &Path,
) -> (Vec<String>, i32) {
    let plugins: Vec<&Recipe> = recipes.iter().filter(|r| r.plugin_dir.is_some()).collect();
    let mut lines = vec![format!(
        "Плагины: {} загружено, {} не загрузилось — {}",
        plugins.len(),
        broken.len(),
        root.display()
    )];
    for recipe in &plugins {
        let experimental = if recipe.experimental {
            " [экспериментальный]"
        } else {
            ""
        };
        lines.push(format!(
            "\n{} {}{} — {}",
            recipe.key, recipe.version, experimental, recipe.title
        ));
        lines.push(format!(
            "  {} · {}/{} · граф: {} · промпт: {}",
            recipe.short,
            engine_label(recipe.engine),
            kind_label(recipe.kind),
            recipe.workflow.as_deref().unwrap_or("-"),
            recipe.prompt.as_deref().unwrap_or("-")
        ));
        for component in &recipe.uses {
            let commercial = if component.commercial() {
                ""
            } else {
                " (некоммерческая)"
            };
            lines.push(format!(
                "  модель: {} — {}{}, {}",
                component.name, component.license, commercial, component.vram
            ));
        }
        if recipe.problems.is_empty() {
            lines.push("  проверка: всё на месте".to_owned());
        } else {
            lines.push(format!(
                "  НЕ ХВАТАЕТ:\n{}",
                recipe
                    .problems
                    .iter()
                    .map(|problem| format!("    - {problem}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
    }
    for entry in broken {
        lines.push(format!("\n{}: НЕ ЗАГРУЗИЛСЯ — {}", entry.what, entry.why));
    }
    let code = i32::from(plugins.iter().any(|r| !r.problems.is_empty()) || !broken.is_empty());
    (lines, code)
}

/// `plugins`: загрузить рецепты с диска (+ плагины) и напечатать отчёт.
#[must_use]
pub fn run(settings_path: &Path) -> i32 {
    let settings = Settings::load(settings_path);
    // C# Settings.cs:120-121 (в Load): каталоги logs/runs — CLI-стартап обязан (TODO 3.4).
    if let Err(err) = settings.ensure_dirs() {
        eprintln!("ERROR {err}");
        return 1;
    }
    let (mut recipes, mut broken) = crate::make::load_recipes_from_disk(&settings);
    studio_api::read::append_plugins(&settings, &mut recipes, &mut broken);
    let root = settings.data_dir().join("plugins");
    let (lines, code) = format_report(&recipes, &broken, &root);
    for line in lines {
        println!("{line}");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(key: &str, problems: Vec<String>) -> Recipe {
        Recipe {
            key: key.to_owned(),
            version: "1.0".to_owned(),
            title: "Тест".to_owned(),
            plugin_dir: Some("app/plugins/x".to_owned()),
            problems,
            ..Recipe::default()
        }
    }

    #[test]
    fn report_clean_exit_zero() {
        let recipes = vec![plugin("plug", vec![])];
        let (lines, code) = format_report(&recipes, &[], Path::new("app/plugins"));
        assert_eq!(code, 0);
        assert!(
            lines[0].starts_with("Плагины: 1 загружено, 0 не загрузилось"),
            "{}",
            lines[0]
        );
        assert!(
            lines.iter().any(|l| l.contains("проверка: всё на месте")),
            "{lines:?}"
        );
    }

    #[test]
    fn report_problems_and_broken_exit_one() {
        let mut bad = plugin("plug", vec!["нет файла граф: wf.json".to_owned()]);
        let (lines, code) = format_report(
            &[bad.clone()],
            &[BrokenEntry {
                what: "broken1".to_owned(),
                why: "нет plugin.json — манифест плагина потерялся".to_owned(),
            }],
            Path::new("app/plugins"),
        );
        assert_eq!(code, 1);
        assert!(lines.iter().any(|l| l.contains("НЕ ХВАТАЕТ")), "{lines:?}");
        assert!(
            lines.iter().any(|l| l.contains("НЕ ЗАГРУЗИЛСЯ")),
            "{lines:?}"
        );
        bad.problems.clear();
        assert_eq!(format_report(&[bad], &[], Path::new("x")).1, 0);
    }
}
