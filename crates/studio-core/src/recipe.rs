//! Доменная модель рецептов (Recipes.cs:10–110, 281–328) — задача 3.1.
//!
//! «Что создать» — одна строка в `recipes.json`. Новая модель добавляется новым рецептом:
//! воркфлоу `ComfyUI` (API-формат) + файл системного промпта, без перекомпиляции.
//!
//! Чистый домен: без I/O. Поля хранят значения как в C# (голые имена промптов/воркфлоу);
//! резолв промптов через проекты (`PromptPath`, Projects.cs:98–104) —
//! [`crate::projects::prompt_path`] (задача 3.5);
//! `Component::full_path` (нужен `ComfyRoot` из настроек) — реализован в 3.4;
//! `Component::size_mb` (диск + 30-секундный кэш) — вызывающая сторона (3.2 урок: I/O вне
//! studio-core).

use std::path::{Path, PathBuf};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use crate::license::license_ok;
use crate::settings::Settings;

/// Kind рецепта — подпапка `output\` (Recipes.cs:20–21; parity-map:63).
///
/// В C# — строка с дефолтом «Images»; здесь строгий enum (см. deviation-заметку в отчёте 3.1:
/// неизвестное значение в `recipes.json` → рецепт уходит в Broken, студия стартует).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Images,
    Videos,
    Audio,
    /// 3D-предмет (подпапка `output\3d`). В JSON — «3d».
    #[serde(rename = "3d")]
    ThreeD,
    Text,
}

impl Default for Kind {
    /// C#: `public string Kind { get; set; } = "Images";` (Recipes.cs:21).
    fn default() -> Self {
        Self::Images
    }
}

/// Engine рецепта (Recipes.cs:22–23; parity-map:63): comfy | tts | film | mesh | none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    /// `ComfyUI` (генерация картинок/видео/3D-концепта).
    Comfy,
    /// Озвучка (`tools\tts_say.py` и аналоги).
    Tts,
    /// Многошаговый ролик-урок (C# Film.cs / Lesson.cs).
    Film,
    /// 3D-предмет: концепт → `Pixal3D` → Blender.
    Mesh,
    /// Без движка (например, «только почистить текст»).
    None,
}

impl Default for Engine {
    /// C#: `public string Engine { get; set; } = "comfy";` (Recipes.cs:23).
    fn default() -> Self {
        Self::Comfy
    }
}

/// Уровень детализации 3D-предмета (Recipes.cs:281–287): подпись, треугольников после
/// упрощения, сторона текстур, бюджет GLB.
///
/// Дефолты — как инициализаторы C# (данные модели,
/// не рантайм-числа: AGENTS.md «числа из конфига» касается портов/таймаутов/порогов).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeshLevel {
    pub label: String,
    /// Треугольников после упрощения (C# default 20000, Recipes.cs:284).
    pub faces: i32,
    /// Сторона текстур (C# default 1024, Recipes.cs:285).
    pub tex: i32,
    /// Бюджет GLB, МБ (C# default 3, Recipes.cs:286).
    pub mb: f64,
}

impl Default for MeshLevel {
    fn default() -> Self {
        Self {
            label: String::new(),
            faces: 20_000,
            tex: 1_024,
            mb: 3.0,
        }
    }
}

/// Одна деталь конвейера: модель или программа (Recipes.cs:290–328).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Component {
    /// Роль: «рисует», «понимает текст», «декодер», «голос»…
    pub role: String,
    pub name: String,
    /// Путь относительно `ComfyUI\ComfyUI\models` или абсолютный; пусто — не файл.
    pub file: Option<String>,
    pub license: String,
    pub vram: String,
}

impl Component {
    /// Лицензия в списке разрешённых (правило 3) — производная величина (Recipes.cs:300;
    /// решение владельца 05.12.2026, C7): флага «commercial» в `recipes.json` БОЛЬШЕ НЕТ —
    /// `Commercial` вычисляется из `License`, а не парсится из данных.
    ///
    /// C#-паритет: `public bool Commercial => Plugins.LicenseOk(License);`.
    #[must_use]
    pub fn commercial(&self) -> bool {
        license_ok(&self.license)
    }

    /// Полный путь файла модели (Recipes.cs:303–304): пустой `file` → `None`;
    /// абсолютный — как есть; иначе — `ComfyRoot\models\<file>`.
    ///
    /// C#-паритет: `string.IsNullOrEmpty(File) ? null : Path.IsPathRooted(File) ? File :
    /// Path.Combine(s.ComfyRoot, "models", File)`. Различие `IsPathRooted`/`is_absolute`
    /// (UNC/«\foo») — как в [`resolve_recipe_path`].
    ///
    /// `size_mb` (Recipes.cs:310–327: 30-секундный кэш + обход диска) — вне studio-core
    /// (I/O кроме settings запрещён, AGENTS.md крейта): вызывающая сторона реализует его
    /// трейтом (урок 3.2: `FileTexts`/`FsFacts`).
    #[must_use]
    pub fn full_path(&self, s: &Settings) -> Option<PathBuf> {
        let file = self.file.as_deref().filter(|f| !f.is_empty())?;
        Some(resolve_recipe_path(file, &s.comfy_root().join("models")))
    }
}

/// Требования плагина: ноды `ComfyUI` и видеопамять — проверяются до запуска
/// (Recipes.cs:113–117). `min_vram_gb` — «влезет ли» (не VRAM-мьютекс; parity-map:132).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PluginRequires {
    pub comfy_nodes: Vec<String>,
    /// Минимальная видеопамять, ГБ (C# default 0).
    pub min_vram_gb: f64,
}

/// «Что создать» — одна строка `recipes.json` (Recipes.cs:10–110).
///
/// Отсутствующие поля получают дефолты C# (контейнерный `#[serde(default)]` →
/// `Recipe::default()` — инициализаторы Recipes.cs:12–72). Имена полей — camelCase
/// (`rename_all`; реальные данные `recipes.json` — camelCase; C# — `PropertyNameCaseInsensitive`).
/// Неизвестные поля JSON игнорируются (как System.Text.Json по умолчанию) — в т.ч.
/// устаревший флаг «commercial» (решение C7: его больше нет, `commercial()` производна).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Recipe {
    pub key: String,
    /// Короткое имя модели — начало имени файла результата (`FLUX2klein_…`, `Qwen3TTS_…`).
    /// C# default «AI» (Recipes.cs:14).
    pub short: String,
    pub title: String,
    /// Короткая подпись плитки в окне и строка под ней.
    pub label: String,
    pub sub: String,
    pub note: String,
    /// Images | Videos | Audio | 3d | Text — подпапка `output\`.
    pub kind: Kind,
    /// comfy | tts | film | mesh | none.
    pub engine: Engine,
    /// film: шаги по порядку. Примечание: реально шаги даёт `LessonFilm.Steps()`
    /// (Lesson.cs:422–430); `Recipe.Steps` — только UI (parity-map:58).
    pub steps: Vec<String>,
    /// Голос из библиотеки по умолчанию (id файла в `app\voices`).
    pub voice: Option<String>,
    /// Дублей голоса по умолчанию (0 — как у озвучки, 4).
    pub takes: i32,
    /// Пакетная задача: встаёт в очередь и ждёт ▶ у группы (урок ≈ час), а не стартует сразу.
    pub batch: bool,
    pub workflow: Option<String>,
    /// Воркфлоу, когда пользователь дал картинку (картинка → видео, редактирование).
    pub workflow_with_image: Option<String>,
    /// mesh: граф «текст → картинка-концепт», когда своей картинки нет.
    pub image_workflow: Option<String>,
    /// mesh: скрипт Blender после `ComfyUI` (путь от `app\`).
    pub post_script: Option<String>,
    /// mesh: уровни детализации (ключ → грани, текстура, бюджет веса).
    /// Порядок ключей — порядок файла (`IndexMap`; паритет C# Dictionary — обход в порядке записи).
    pub levels: IndexMap<String, MeshLevel>,
    pub default_level: Option<String>,
    /// Системный промпт переписчика под эту модель (`app\prompts\*.md`). Голие имена —
    /// резолв (`PromptPath`: `promptsDir` проекта → `app\prompts`) —
    /// [`crate::projects::prompt_path`] (задача 3.5).
    pub prompt: Option<String>,
    /// Системный промпт, когда дана картинка (переписчик видит сам кадр).
    pub prompt_with_image: Option<String>,
    /// Озвучка другим движком: python окружения и скрипт (пути от `D:\AI`) и доп. аргументы
    /// ({ai} → `D:\AI`).
    pub tts_python: Option<String>,
    pub tts_script: Option<String>,
    pub tts_args: Vec<String>,
    /// Как движок понимает ударение (если у голоса не задано): plain (Qwen3) | acute
    /// (`CosyVoice`, Chatterbox) — `docs\MODELS\TTS.md`.
    pub tts_stress: Option<String>,
    /// Картинка обязательна (редактирование) и вопрос о ней.
    pub image_required: bool,
    pub image_ask: String,
    /// Какие вопросы задать: aspect, count, duration, image, takes.
    pub options: Vec<String>,
    /// Точечные значения: `Заголовок_или_класс_ноды.поле` → значение, можно с {aspect},
    /// {duration}, `{aspect_ltx}` (применяет `workflow_patch::set_by_title`).
    pub set: IndexMap<String, String>,
    /// Примерное время одной генерации — показывается в меню.
    pub eta: String,
    /// Что именно работает: модели, файлы, лицензии — для таблицы «Что используется».
    pub uses: Vec<Component>,
    /// Папка плагина (`app\plugins\<id>`); null у базовых рецептов `recipes.json`.
    /// Относительные пути считаются от неё. Выставляется при загрузке (обход папок плагинов —
    /// задача 3.2/3.4; в `recipes.json` не встречается).
    pub plugin_dir: Option<String>,
    pub version: String,
    /// Плагин-кандидат: работает, но ещё не проверен владельцем сравнением «до/после».
    pub experimental: bool,
    pub requires: PluginRequires,
    /// Чего не хватает плагину (файлы, ноды, модели) — пусто, если всё на месте.
    /// В C# `[JsonIgnore]` (Recipes.cs:71–72) — вычисляет Plugins.Check (задача 3.2+).
    #[serde(skip)]
    pub problems: Vec<String>,
}

impl Default for Recipe {
    /// Дефолты — инициализаторы C# Recipe (Recipes.cs:12–72), дословно.
    fn default() -> Self {
        Self {
            key: String::new(),
            short: "AI".to_string(),
            title: String::new(),
            label: String::new(),
            sub: String::new(),
            note: String::new(),
            kind: Kind::Images,
            engine: Engine::Comfy,
            steps: Vec::new(),
            voice: None,
            takes: 0,
            batch: false,
            workflow: None,
            workflow_with_image: None,
            image_workflow: None,
            post_script: None,
            levels: IndexMap::new(),
            default_level: None,
            prompt: None,
            prompt_with_image: None,
            tts_python: None,
            tts_script: None,
            tts_args: Vec::new(),
            tts_stress: None,
            image_required: false,
            image_ask:
                "Оживить картинку? Перетащи файл в окно или вставь путь (Enter — видео с нуля):"
                    .to_string(),
            options: Vec::new(),
            set: IndexMap::new(),
            eta: String::new(),
            uses: Vec::new(),
            plugin_dir: None,
            version: String::new(),
            experimental: false,
            requires: PluginRequires::default(),
            problems: Vec::new(),
        }
    }
}

/// Путь из рецепта: абсолютный — как есть, иначе от базовой папки (чистая часть
/// `Recipe.Resolve`, Recipes.cs:109).
///
/// Полный C#-Resolve = `PluginDir ?? s.AppDir` +
/// `Path.GetFullPath` (нормализация) — `AppDir` из настроек (задача 3.4), нормализация — 3.2.
///
/// Отличие от C#: `Path.IsPathRooted` шире Rust `is_absolute` (UNC/«\foo»); в рецептах
/// пути — относительные («workflows/…») или абсолютные («D:\AI\…»), такой edge не встречается.
#[must_use]
pub fn resolve_recipe_path(p: &str, base_dir: &Path) -> PathBuf {
    if Path::new(p).is_absolute() {
        PathBuf::from(p)
    } else {
        base_dir.join(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use serde_json::json;

    #[test]
    fn empty_recipe_gets_csharp_defaults() {
        // Инициализаторы C# Recipe (Recipes.cs:12–72): отсутствующие поля в JSON → дефолты C#.
        let r: Recipe = serde_json::from_str("{}").expect("{} — валидный рецепт с дефолтами");
        assert_eq!(r.key, "");
        assert_eq!(r.short, "AI");
        assert_eq!(r.title, "");
        assert_eq!(r.kind, Kind::Images);
        assert_eq!(r.engine, Engine::Comfy);
        assert_eq!(
            r.image_ask,
            "Оживить картинку? Перетащи файл в окно или вставь путь (Enter — видео с нуля):"
        );
        assert!(r.steps.is_empty(), "у рецепта нет шагов");
        assert!(r.uses.is_empty(), "у рецепта нет uses");
        assert_eq!(r.takes, 0);
        assert!(!r.batch);
        assert!(!r.image_required);
        assert_eq!(r.levels, IndexMap::new());
        assert_eq!(r.requires.comfy_nodes, Vec::<String>::new());
        // Значения точно представимы в f64 (0.0/3.0/1.5/12.5); допуск — float_cmp-линт.
        assert!((r.requires.min_vram_gb - 0.0).abs() < f64::EPSILON);
    }

    #[test]
    fn camel_case_fields_parse() {
        // Имена полей в recipes.json — camelCase (Settings.cs PropertyNameCaseInsensitive;
        // реальные данные: workflowWithImage, ttsPython, defaultLevel, promptWithImage…).
        let r: Recipe = serde_json::from_value(json!({
            "key": "x",
            "workflowWithImage": "wf_img.json",
            "imageWorkflow": "wf_concept.json",
            "postScript": "scripts/prop3d_post.py",
            "promptWithImage": "edit.md",
            "ttsPython": "venv\\Scripts\\python.exe",
            "ttsScript": "tools\\tts_chatterbox.py",
            "ttsArgs": ["--ref", "a.wav"],
            "ttsStress": "acute",
            "defaultLevel": "mid",
            "imageRequired": true,
            "imageAsk": "Вопрос?",
            "takes": 4,
            "batch": true,
            "experimental": true,
            "requires": { "comfyNodes": ["DecimateMesh"], "minVramGb": 12.5 },
        }))
        .expect("camelCase-рецепт должен разбираться");
        assert_eq!(r.workflow_with_image.as_deref(), Some("wf_img.json"));
        assert_eq!(r.image_workflow.as_deref(), Some("wf_concept.json"));
        assert_eq!(r.post_script.as_deref(), Some("scripts/prop3d_post.py"));
        assert_eq!(r.prompt_with_image.as_deref(), Some("edit.md"));
        assert_eq!(r.tts_python.as_deref(), Some("venv\\Scripts\\python.exe"));
        assert_eq!(r.tts_script.as_deref(), Some("tools\\tts_chatterbox.py"));
        assert_eq!(r.tts_args, vec!["--ref", "a.wav"]);
        assert_eq!(r.tts_stress.as_deref(), Some("acute"));
        assert_eq!(r.default_level.as_deref(), Some("mid"));
        assert!(r.image_required);
        assert_eq!(r.image_ask, "Вопрос?");
        assert_eq!(r.takes, 4);
        assert!(r.batch);
        assert!(r.experimental);
        assert_eq!(r.requires.comfy_nodes, vec!["DecimateMesh"]);
        assert!((r.requires.min_vram_gb - 12.5).abs() < f64::EPSILON);
    }

    #[test]
    fn commercial_is_derived_not_parsed() {
        // C7 (решение владельца 05.12.2026; Recipes.cs:298–300): флага «commercial» в
        // recipes.json нет — Commercial производен от License (LicenseOk).
        let ok: Component =
            serde_json::from_value(json!({ "license": "Apache-2.0" })).expect("component");
        assert!(ok.commercial());
        let no: Component =
            serde_json::from_value(json!({ "license": "CC-BY-NC" })).expect("component");
        assert!(!no.commercial());
        // Устаревший флаг в данных игнорируется — на Commercial не влияет (в обе стороны).
        let lying: Component =
            serde_json::from_value(json!({ "license": "Apache-2.0", "commercial": false }))
                .expect("неизвестное поле игнорируется");
        assert!(
            lying.commercial(),
            "Commercial ≠ флаг, а LicenseOk(License)"
        );
        let lying2: Component =
            serde_json::from_value(json!({ "license": "CC-BY-NC", "commercial": true }))
                .expect("неизвестное поле игнорируется");
        assert!(!lying2.commercial());
    }

    #[test]
    fn kind_engine_variants_match_parity_map() {
        // parity-map:63: Kind=Images|Videos|Audio|3d|Text; Engine=comfy|tts|film|mesh|none.
        let r: Recipe = serde_json::from_str(r#"{"kind": "3d", "engine": "mesh"}"#).expect("3d");
        assert_eq!(r.kind, Kind::ThreeD);
        assert_eq!(r.engine, Engine::Mesh);
        let r2: Recipe =
            serde_json::from_str(r#"{"kind": "Text", "engine": "none"}"#).expect("text");
        assert_eq!(r2.kind, Kind::Text);
        assert_eq!(r2.engine, Engine::None);
        let r3: Recipe =
            serde_json::from_str(r#"{"kind": "Images", "engine": "comfy"}"#).expect("images");
        assert_eq!(r3.kind, Kind::Images);
        assert_eq!(r3.engine, Engine::Comfy);
        let r4: Recipe =
            serde_json::from_str(r#"{"kind": "Videos", "engine": "tts"}"#).expect("videos");
        assert_eq!(r4.kind, Kind::Videos);
        assert_eq!(r4.engine, Engine::Tts);
        let r5: Recipe =
            serde_json::from_str(r#"{"kind": "Videos", "engine": "film"}"#).expect("film");
        assert_eq!(r5.engine, Engine::Film);
    }

    #[test]
    fn unknown_kind_or_engine_rejected() {
        // Deviation от C# (строки без валидации): enum строг — неизвестный Kind/Engine →
        // ошибка десериализации → рецепт уйдёт в Broken (load_recipes), студия стартует.
        let err = serde_json::from_str::<Recipe>(r#"{"kind": "ImagesX"}"#).unwrap_err();
        assert!(
            err.to_string().contains("unknown variant"),
            "получено: {err}"
        );
        let err2 = serde_json::from_str::<Recipe>(r#"{"engine": "sql"}"#).unwrap_err();
        assert!(
            err2.to_string().contains("unknown variant"),
            "получено: {err2}"
        );
    }

    #[test]
    fn mesh_level_defaults_match_csharp() {
        // C# MeshLevel (Recipes.cs:281–287): Faces=20000, Tex=1024, Mb=3.
        let m: MeshLevel = serde_json::from_str("{}").expect("mesh level");
        assert_eq!(m.label, "");
        assert_eq!(m.faces, 20_000);
        assert_eq!(m.tex, 1_024);
        assert!((m.mb - 3.0).abs() < f64::EPSILON);
        // Частичное заполнение: отсутствующие → дефолты C#.
        let m2: MeshLevel = serde_json::from_str(r#"{"faces": 5000, "mb": 1.5}"#).expect("partial");
        assert_eq!(m2.faces, 5_000);
        assert_eq!(m2.tex, 1_024);
        assert!((m2.mb - 1.5).abs() < f64::EPSILON);
    }

    #[test]
    fn recipe_levels_keep_file_order() {
        // Порядок уровней — порядок файла (preserve_order; фолбэк Job.Level в C# берёт
        // первый элемент Dictionary — порядок записи).
        let r: Recipe = serde_json::from_str(
            r#"{"levels": {"high": {"faces": 60000}, "low": {"faces": 5000}, "mid": {}}}"#,
        )
        .expect("levels");
        let keys: Vec<&str> = r.levels.keys().map(String::as_str).collect();
        assert_eq!(keys, ["high", "low", "mid"]);
        assert_eq!(r.levels["mid"].faces, 20_000, "дефолты внутри уровня");
    }

    #[test]
    fn resolve_recipe_path_absolute_and_relative() {
        let base = Path::new(r"D:\AI\app");
        // Абсолютный — как есть (C#: Path.IsPathRooted → GetFullPath).
        assert_eq!(
            resolve_recipe_path(r"D:\AI\other\wf.json", base),
            PathBuf::from(r"D:\AI\other\wf.json")
        );
        // Относительный — от базовой папки (C#: Path.Combine(PluginDir ?? AppDir, p)).
        assert_eq!(
            resolve_recipe_path("workflows\\flux2.json", base),
            PathBuf::from(r"D:\AI\app\workflows\flux2.json")
        );
    }

    #[test]
    fn component_full_path_resolves_against_comfy_root() {
        // Recipes.cs:303–304: пусто — None; абсолютный — как есть; иначе ComfyRoot\models\<file>.
        let s = Settings::default(); // ai_root = D:\AI → comfy_root = D:\AI\ComfyUI\ComfyUI
        let none: Component = serde_json::from_value(json!({})).expect("component");
        assert!(none.full_path(&s).is_none(), "file отсутствует — None");
        let empty: Component = serde_json::from_value(json!({ "file": "" })).expect("component");
        assert!(
            empty.full_path(&s).is_none(),
            "пустая строка — None (C# IsNullOrEmpty)"
        );
        let rel: Component =
            serde_json::from_value(json!({ "file": "checkpoints\\flux2klein.safetensors" }))
                .expect("component");
        assert_eq!(
            rel.full_path(&s),
            Some(PathBuf::from(
                r"D:\AI\ComfyUI\ComfyUI\models\checkpoints\flux2klein.safetensors"
            ))
        );
        let abs: Component =
            serde_json::from_value(json!({ "file": "D:\\other\\model.safetensors" }))
                .expect("component");
        assert_eq!(
            abs.full_path(&s),
            Some(PathBuf::from(r"D:\other\model.safetensors"))
        );
        // Производный путь следует за ai_root (настройки — источник, не хардкод):
        let mut s2 = Settings::default();
        s2.ai_root = r"E:\Studio".to_string();
        assert_eq!(
            rel.full_path(&s2),
            Some(PathBuf::from(
                r"E:\Studio\ComfyUI\ComfyUI\models\checkpoints\flux2klein.safetensors"
            ))
        );
    }
}
