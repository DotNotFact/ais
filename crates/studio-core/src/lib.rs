//! studio-core — чистый домен AIS: recipes, settings, projects,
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
//! Задача 3.4 — настройки: [`Settings`] (дефолты дословно из `Settings.cs`, имена полей —
//! `PascalCase`-`settings.json` через json5, производные пути, загрузка/сохранение: занятый/битый
//! файл → дефолты + [`Settings::load_warning`]); ВСЕ числа студии — из конфига (порт демона,
//! таймауты, пороги VRAM/Health, лимит bulk очереди 500), не хардкод в коде (AGENTS.md:30).
//!
//! Задача 3.5 — реестр проектов: [`projects`] (Projects.cs, 195 строк; parity-map:106,153):
//! записи реестра (`projects::Project`), Seed («никакого Project в коде ядра»), резолв
//! ([`projects::find`]/[`projects::resolve`]/[`projects::state`]), корни для окна
//! ([`projects::roots`]), бренды/стили/голоса, мутации ([`projects::add`]/[`projects::update`]/
//! [`projects::activate`]/[`projects::delete`] — сообщения дословно C#). [`projects::prompt_path`]
//! (Projects.cs:98–104) — резолв промптов 3.1 (`Recipe.prompt` — голые имена): `promptsDir`
//! проекта важнее `app\prompts`. Граница I/O — образец 3.2: 0 I/O в src (текст файла параметром,
//! [`sandbox::FsFacts`] — факты существования); запись на диск — вызывающая сторона.
//!
//! Зависимости от других задач (НЕ реализовано здесь): `Component::size_mb` (диск +
//! 30-секундный кэш, Recipes.cs:310–327) — вызывающая сторона (урок 3.2: I/O вне studio-core);
//! обход папки плагинов (`Plugins.Append`) — отложен; `Plugins.Check` — чистая часть
//! (файлы/ноды `object_info`/лицензии) в [`build_job`], VRAM/диск — 3.4+. Чтение/запись
//! `projects.json` на диске — вызывающая сторона (CLI/api; [`projects::load_registry`]).

pub mod budget;
pub mod build_job;
pub mod custom_graph;
pub mod dict;
pub mod filelock;
pub mod graph;
pub mod harness;
pub mod keep;
pub mod lab;
pub mod lesson;
pub mod license;
pub mod load;
pub mod models;
pub mod photo_edit;
pub mod plugins;
pub mod projects;
pub mod recipe;
pub mod refine;
pub mod reviews;
pub mod sandbox;
pub mod settings;
pub mod spend;
pub mod telemetry;
pub mod timefmt;
pub mod voices;
pub mod workflow_patch;

pub use build_job::{
    BuildContext, BuildError, BuildRequest, BuiltJob, FileTexts, ProjectEntry, SIZES, build_job,
};
pub use license::license_ok;
pub use load::{BrokenEntry, LoadedRecipes, load_recipes};
pub use plugins::{PluginRejection, validate_plugin_manifest};
pub use recipe::{Component, Engine, Kind, MeshLevel, PluginRequires, Recipe, resolve_recipe_path};
pub use sandbox::{FsFacts, Project, Sandbox, current_dir, full_path, under};
pub use settings::{Settings, SettingsError};
pub use workflow_patch::{
    PatchError, Workflow, class_types, coerce, parse_workflow, set_by_title, set_everywhere,
    set_image, set_prompt, try_set_by_title,
};
