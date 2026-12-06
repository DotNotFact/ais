//! studio-core — чистый домен AI Studio: recipes, settings, projects,
//! песочница (`InProject`), лицензии (`LicenseOk`), модели.
//!
//! Без I/O кроме settings; без зависимостей от соседних крейтов.
//! Правила крейта — `AGENTS.md` рядом. Реализация: фазы 1–3.
//!
//! Задача 3.1 — доменные модели и рецепты: [`Recipe`]/[`Kind`]/[`Engine`],
//! [`license_ok`] (7 условий дословно, Recipes.cs:254–261), производный `Commercial`
//! (решение C7), плагины (валидация манифеста), [`workflow_patch`] и загрузка
//! `recipes.json` (JSON с `//` комментариями — json5).
//!
//! Зависимости от других задач (НЕ реализовано здесь): резолв промптов `PromptPath`
//! (Projects.cs:98–104) — 3.5; `Component::full_path`/`size_mb` и пути из настроек — 3.4;
//! обход папки плагинов (`Plugins.Append`) — отложен; `Plugins.Check` — чистая часть
//! (файлы/ноды `object_info`/лицензии) в [`build_job`], VRAM/диск — 3.4.

pub mod build_job;
pub mod license;
pub mod load;
pub mod plugins;
pub mod recipe;
pub mod sandbox;
pub mod workflow_patch;

pub use build_job::{
    BuildContext, BuildError, BuildRequest, BuiltJob, FileTexts, ProjectEntry, SIZES, build_job,
};
pub use license::license_ok;
pub use load::{BrokenEntry, LoadedRecipes, load_recipes};
pub use plugins::{PluginRejection, validate_plugin_manifest};
pub use recipe::{Component, Engine, Kind, MeshLevel, PluginRequires, Recipe, resolve_recipe_path};
pub use sandbox::{FsFacts, Project, Sandbox, current_dir, full_path, under};
pub use workflow_patch::{
    PatchError, Workflow, class_types, coerce, parse_workflow, set_by_title, set_everywhere,
    set_image, set_prompt, try_set_by_title,
};
