//! Загрузка `recipes.json` (Recipes.cs:77–106 `Recipe.Load`) — задача 3.1.
//!
//! Формат: JSON С `//`-комментариями (parity-map:121; C# Settings.Json:
//! `ReadCommentHandling.Skip` + `AllowTrailingCommas`) — парсер json5.
//!
//! Чистая часть C# `Load` (текст на входе): чтение файла с диска, обход папки плагинов
//! (`Plugins.Append`) и `Plugins.Check` — задачи 3.2/3.4 (нужны пути из настроек).
//!
//! Паритет поведения (Recipes.cs:84–103): пустой текст → пустой список без broken;
//! Whole-file parse → при успехе список возвращается БЕЗ проверки key (дословно C#);
//! при ошибке — разбор поштучно: битые записи пропускаются с причиной, рабочие собираются
//! («Один битый рецепт не должен ронять старт студии» — Recipes.cs:88).

use serde_json::Value;

use crate::recipe::Recipe;

/// Битая запись `recipes.json`, пропущенная при загрузке: запись → причина
/// (Recipes.cs:74–75 `Recipe.Broken`). Студия стартует без них, консоль сообщает.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenEntry {
    /// «recipes.json» (файл целиком) или «рецепт #N» (N — 1-based позиция в массиве).
    pub what: String,
    pub why: String,
}

/// Итог загрузки: принятые рецепты + пропущенные записи с причинами.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LoadedRecipes {
    pub recipes: Vec<Recipe>,
    pub broken: Vec<BrokenEntry>,
}

/// Загрузить `recipes.json` из текста (JSON с комментариями — json5).
///
/// # Паритет (Recipes.cs:77–106)
///
/// 1. Пустой текст → пустой список, без broken (C#: `text.Length > 0`, Recipes.cs:84).
/// 2. Попытка разобрать весь файл как `Vec<Recipe>` (C#: `Deserialize<List<Recipe>>`).
///    Keyless-фильтр ПОСЛЕ обоих путей (Recipes.cs:104–111, аудит C1).
/// 3. Ошибка → разбор поштучно (Recipes.cs:88–103): элемент без key → «нет key — пропущен»
///    (`IsNullOrWhiteSpace`); ошибка разбора элемента → сообщение десериализации;
///    не массив → «это не массив рецептов — студия стартует без рецептов»;
///    файл не разбирается целиком и поштучно → «файл битый целиком и поштучно не разобрался».
#[must_use]
pub fn load_recipes(text: &str) -> LoadedRecipes {
    let mut out = LoadedRecipes::default();
    if text.is_empty() {
        return out;
    }
    // Целиком (C#: JsonSerializer.Deserialize<List<Recipe>>(text, Settings.Json)).
    // Keyless-фильтр — ПОСЛЕ обоих путей разбора (Recipes.cs:104–111, аудит C1):
    // рецепт без key нельзя выбрать и запустить — пропускаем с предупреждением,
    // номер в предупреждении — исходный индекс в файле.
    if let Ok(list) = json5::from_str::<Vec<Recipe>>(text) {
        for (i, recipe) in list.into_iter().enumerate() {
            if recipe.key.trim().is_empty() {
                let _ = i;
                out.broken.push(BrokenEntry {
                    what: format!("рецепт #{}", i + 1),
                    why: "нет key — пропущен".to_owned(),
                });
            } else {
                out.recipes.push(recipe);
            }
        }
        return out;
    }
    // Поштучно (C#: Recipes.cs:88–103) — один битый рецепт не роняет старт студии.
    match json5::from_str::<Value>(text) {
        Err(e) => out.broken.push(BrokenEntry {
            what: "recipes.json".to_string(),
            why: format!("файл битый целиком и поштучно не разобрался: {e}"),
        }),
        Ok(Value::Array(arr)) => {
            for (i, item) in arr.iter().enumerate() {
                match serde_json::from_value::<Recipe>(item.clone()) {
                    Ok(r) if !r.key.trim().is_empty() => out.recipes.push(r),
                    // C#: r is null || string.IsNullOrWhiteSpace(r.Key) → «нет key — пропущен».
                    Ok(_) => out.broken.push(BrokenEntry {
                        what: format!("рецепт #{}", i + 1),
                        why: "нет key — пропущен".to_string(),
                    }),
                    Err(e) => out.broken.push(BrokenEntry {
                        what: format!("рецепт #{}", i + 1),
                        why: e.to_string(),
                    }),
                }
            }
        }
        // C#: JsonNode.Parse(text) is not JsonArray.
        Ok(_) => out.broken.push(BrokenEntry {
            what: "recipes.json".to_string(),
            why: "это не массив рецептов — студия стартует без рецептов".to_string(),
        }),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::license::license_ok;
    use crate::recipe::{Engine, Kind};

    /// Снимок `D:\AI\app\recipes.json` (06.12.2026, 11 рецептов) — начинается с `//`
    /// комментариев (parity-map:121). Копия в tests/data (read-only оригинал не трогаем).
    const REAL: &str = include_str!("../tests/data/recipes.json");

    #[test]
    fn loads_real_recipes_json_with_line_comments() {
        // Файл НАЧИНАЕТСЯ с // комментариев (parity-map:121) — разбор их обязателен.
        let loaded = load_recipes(REAL);
        assert!(loaded.broken.is_empty(), "битые: {:?}", loaded.broken);
        assert_eq!(loaded.recipes.len(), 11, "parity-map:121 — 11 рецептов");
        let keys: Vec<&str> = loaded.recipes.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "photo",
                "photo-z",
                "photo-edit",
                "video",
                "3d",
                "voice",
                "voice-chatterbox",
                "voice-compare",
                "voice-lab",
                "text",
                "lesson"
            ]
        );
    }

    #[test]
    fn real_recipes_kinds_and_engines() {
        // parity-map:63: Kind=Images|Videos|Audio|3d|Text; Engine=comfy|tts|film|mesh|none.
        let loaded = load_recipes(REAL);
        let by_key = |k: &str| {
            loaded
                .recipes
                .iter()
                .find(|r| r.key == k)
                .unwrap_or_else(|| panic!("рецепт {k} не найден"))
        };
        assert_eq!(by_key("photo").kind, Kind::Images);
        assert_eq!(by_key("photo").engine, Engine::Comfy);
        assert_eq!(by_key("video").kind, Kind::Videos);
        assert_eq!(by_key("3d").kind, Kind::ThreeD);
        assert_eq!(by_key("3d").engine, Engine::Mesh);
        assert_eq!(by_key("voice").kind, Kind::Audio);
        assert_eq!(by_key("voice").engine, Engine::Tts);
        assert_eq!(by_key("lesson").kind, Kind::Videos);
        assert_eq!(by_key("lesson").engine, Engine::Film);
        assert!(
            by_key("lesson").batch,
            "урок — пакетная задача (Recipes.cs:30–31)"
        );
        assert_eq!(by_key("text").kind, Kind::Text);
        assert_eq!(by_key("text").engine, Engine::None);
    }

    #[test]
    fn real_recipes_licenses_all_allowed() {
        // Правило 3: лицензии всех «uses» — в allowlist (иначе Plugins.Check сообщил бы).
        let loaded = load_recipes(REAL);
        let mut checked = 0;
        for r in &loaded.recipes {
            for u in &r.uses {
                assert!(
                    license_ok(&u.license),
                    "рецепт «{}»: лицензия «{}» не разрешена",
                    r.key,
                    u.license
                );
                assert!(
                    u.commercial(),
                    "рецепт «{}»: Commercial производен (C7)",
                    r.key
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "в снимке должны быть uses");
    }

    #[test]
    fn real_recipe_3d_levels_and_set() {
        // Рецепт 3D: уровни детализации + точечные значения (Recipes.cs:39–41, 57–58).
        let loaded = load_recipes(REAL);
        let r3d = loaded
            .recipes
            .iter()
            .find(|r| r.key == "3d")
            .expect("рецепт 3d");
        assert_eq!(r3d.default_level.as_deref(), Some("mid"));
        assert_eq!(r3d.levels.len(), 3);
        assert_eq!(r3d.levels["low"].faces, 5_000);
        assert_eq!(r3d.levels["high"].faces, 60_000);
        assert!((r3d.levels["mid"].mb - 3.0).abs() < f64::EPSILON);
        assert_eq!(
            r3d.set
                .get("DecimateMesh.target_face_count")
                .map(String::as_str),
            Some("{faces}")
        );
        // Плагин-поле не из JSON (базовый рецепт).
        assert_eq!(r3d.plugin_dir, None);
        assert!(
            r3d.problems.is_empty(),
            "рецепт без plugin-полей: проблем нет"
        );
    }

    #[test]
    fn line_block_comments_and_trailing_commas() {
        // C# Settings.Json: ReadCommentHandling.Skip (// и /* */) + AllowTrailingCommas.
        let text = r#"
        // строчный комментарий
        [
          /* блочный комментарий */
          { "key": "a", "uses": [] },  // после объекта
        ]
        "#;
        let loaded = load_recipes(text);
        assert!(loaded.broken.is_empty(), "{:?}", loaded.broken);
        assert_eq!(loaded.recipes.len(), 1);
        assert_eq!(loaded.recipes[0].key, "a");
    }

    #[test]
    fn comments_inside_strings_survive() {
        // «//» внутри строки — не комментарий (поэтому парсер, а не вырезание регуляркой).
        let text = r#"[ { "key": "a//b", "note": "http://x" } ]"#;
        let loaded = load_recipes(text);
        assert!(loaded.broken.is_empty(), "{:?}", loaded.broken);
        assert_eq!(loaded.recipes[0].key, "a//b");
    }

    #[test]
    fn broken_item_skipped_others_load() {
        // «Один битый рецепт не должен ронять старт студии» (Recipes.cs:88): whole-parse
        // падает из-за элемента #2 → поштучный разбор: битый — в broken, рабочие — в список.
        let text = r#"
        [
          { "key": "good", "uses": [] },
          { "key": "bad", "takes": "not-a-number" },
          { "key": "good2", "uses": [] }
        ]
        "#;
        let loaded = load_recipes(text);
        assert_eq!(loaded.recipes.len(), 2);
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].what, "рецепт #2");
        assert!(
            !loaded.broken[0].why.is_empty(),
            "причина — сообщение десериализации"
        );
    }

    #[test]
    fn missing_key_reported_only_in_per_item_path() {
        // Аудит C1 (Recipes.cs:104–111): проверка key — ПОСЛЕ обоих путей разбора:
        // рецепт без key пропускается с «нет key — пропущен» и в whole-parse пути.
        let silent = load_recipes(r#"[ { "uses": [] } ]"#);
        assert_eq!(
            silent.recipes.len(),
            0,
            "без key рецепт не должен попадать в список"
        );
        assert_eq!(silent.broken.len(), 1);
        assert_eq!(silent.broken[0].why, "нет key — пропущен");

        let reported = load_recipes(r#"[ { "uses": [] }, { "takes": "x" } ]"#);
        // "takes": "x" ломает whole-parse → поштучно: #1 — нет key; #2 — ошибка типа.
        assert!(
            reported.recipes.is_empty(),
            "оба рецепта сломаны: recipes пусто"
        );
        assert_eq!(reported.broken.len(), 2);
        assert_eq!(reported.broken[0].what, "рецепт #1");
        assert_eq!(reported.broken[0].why, "нет key — пропущен");
        assert_eq!(reported.broken[1].what, "рецепт #2");
    }

    #[test]
    fn whitespace_key_counts_as_missing() {
        // C#: string.IsNullOrWhiteSpace(r.Key) — key из пробелов = нет key.
        // Элемент #1 (key «  ») разбирается, но key пуст → «нет key»; #2 ломает whole-parse.
        let text = r#"[ { "key": "  ", "uses": [] }, { "takes": "x" } ]"#;
        let loaded = load_recipes(text);
        assert_eq!(loaded.recipes.len(), 0);
        assert_eq!(loaded.broken.len(), 2);
        assert_eq!(loaded.broken[0].what, "рецепт #1");
        assert_eq!(loaded.broken[0].why, "нет key — пропущен");
        assert_eq!(loaded.broken[1].what, "рецепт #2");
    }

    #[test]
    fn not_an_array_reported() {
        // C#: JsonNode.Parse(text) is not JsonArray → «это не массив рецептов…» (Recipes.cs:100).
        let loaded = load_recipes(r#"{"key": "photo"}"#);
        assert!(loaded.recipes.is_empty(), "не массив: recipes пусто");
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].what, "recipes.json");
        assert_eq!(
            loaded.broken[0].why,
            "это не массив рецептов — студия стартует без рецептов"
        );
    }

    #[test]
    fn wholly_broken_file_reported() {
        // C#: JsonNode.Parse падает → «файл битый целиком и поштучно не разобрался» (Recipes.cs:102).
        let loaded = load_recipes("this is not json at all {{{");
        assert!(loaded.recipes.is_empty(), "битый файл: recipes пусто");
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].what, "recipes.json");
        assert!(
            loaded.broken[0]
                .why
                .starts_with("файл битый целиком и поштучно не разобрался:"),
            "получено: {}",
            loaded.broken[0].why
        );
    }

    #[test]
    fn empty_text_no_recipes_no_broken() {
        // C#: text.Length > 0 (Recipes.cs:84) — пустой файл → пустой список, без broken.
        let loaded = load_recipes("");
        assert!(loaded.recipes.is_empty(), "пустой текст: recipes пусто");
        assert!(loaded.broken.is_empty(), "пустой текст: broken пусто");
    }

    #[test]
    fn unknown_kind_recipe_goes_to_broken() {
        // Deviation от C# (C# принял бы любую строку Kind): enum строг → битый рецепт
        // в broken, остальные загружаются, студия стартует (поведение Load сохранено).
        let text = r#"[ { "key": "good", "uses": [] }, { "key": "alien", "kind": "Holograms" } ]"#;
        let loaded = load_recipes(text);
        assert_eq!(loaded.recipes.len(), 1);
        assert_eq!(loaded.recipes[0].key, "good");
        assert_eq!(loaded.broken.len(), 1);
        assert_eq!(loaded.broken[0].what, "рецепт #2");
        assert!(
            loaded.broken[0].why.contains("unknown variant"),
            "получено: {}",
            loaded.broken[0].why
        );
    }
}
