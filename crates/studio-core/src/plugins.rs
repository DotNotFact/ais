//! Плагины готовых workflow: `app\plugins\<id>\plugin.json` (+ workflows\, prompts\)
//! (Recipes.cs:119–149 `Plugins.Append`) — чистая часть валидации манифеста, задача 3.1.
//!
//! Обход папок плагина (I/O) и `Plugins.Check` (файлы, ноды `ComfyUI` по `object_info`,
//! видеопамять — Recipes.cs:152–202; нужны настройки/`object_info`/GPU) — задачи 3.2/3.4.
//! Здесь — правила приёма манифеста: причины отказа дословно как C# `Plugins.Broken`
//! (Recipes.cs:123, 135–147), порядок проверок — как в C#.

use thiserror::Error;

use crate::recipe::Recipe;

/// Почему плагин не загрузился: id → причина (Recipes.cs:123 `Plugins.Broken`;
/// сообщения дословно).
///
/// «нет plugin.json — манифест плагина потерялся» (Recipes.cs:135)
/// — решение об отсутствии файла принимает вызывающая сторона (обход диска, 3.2/3.4).
#[derive(Debug, Clone, PartialEq, Error)]
pub enum PluginRejection {
    /// C#: `r is null || string.IsNullOrWhiteSpace(r.Key)` → «в plugin.json нет key»
    /// (Recipes.cs:139).
    #[error("в plugin.json нет key")]
    NoKey,
    /// C#: «key «{r.Key}» не совпадает с папкой» (Recipes.cs:140).
    #[error("key «{key}» не совпадает с папкой")]
    KeyMismatch { key: String },
    /// C#: «ключ «{r.Key}» уже занят рецептом» (Recipes.cs:141).
    #[error("ключ «{key}» уже занят рецептом")]
    KeyTaken { key: String },
    /// C#: `string.IsNullOrWhiteSpace(r.Version)` → «в plugin.json нет version»
    /// (Recipes.cs:142).
    #[error("в plugin.json нет version")]
    NoVersion,
    /// Ошибка разбора манифеста (C#: ex.Message, Recipes.cs:147).
    #[error(transparent)]
    Parse(#[from] json5::Error),
}

/// Проверить манифест плагина (`plugin.json`) по id папки и занятым ключам рецептов
/// (Recipes.cs:136–147; порядок проверок — как в C#: key → совпадение с папкой →
/// занятость ключа → version).
///
/// Возвращает [`Recipe`] — `plugin_dir` (полный путь папки) выставляет вызывающая сторона
/// после обхода диска; `problems` заполняет `Plugins.Check` (задача 3.2+).
///
/// # Errors
///
/// [`PluginRejection`] — причина дословно как C# `Plugins.Broken` (id → почему).
pub fn validate_plugin_manifest(
    folder_id: &str,
    manifest_text: &str,
    existing_keys: &[String],
) -> Result<Recipe, PluginRejection> {
    // C#: JsonSerializer.Deserialize<Recipe>(File.ReadAllText(file), Settings.Json)
    // → исключение → Broken (id, ex.Message).
    let r: Recipe = json5::from_str(manifest_text)?;
    // C#: r is null || string.IsNullOrWhiteSpace(r.Key) (Recipes.cs:139).
    if r.key.trim().is_empty() {
        return Err(PluginRejection::NoKey);
    }
    // C#: r.Key != id (Recipes.cs:140) — ordinal-сравнение, как == строк в C#.
    if r.key != folder_id {
        return Err(PluginRejection::KeyMismatch { key: r.key });
    }
    // C#: recipes.Any(x => x.Key == r.Key) (Recipes.cs:141) — ключ уже занят рецептом
    // (в т.ч. ранее принятым плагином: вызывающая сторона передаёт растущий список).
    if existing_keys.iter().any(|k| k == &r.key) {
        return Err(PluginRejection::KeyTaken { key: r.key });
    }
    // C#: string.IsNullOrWhiteSpace(r.Version) (Recipes.cs:142).
    if r.version.trim().is_empty() {
        return Err(PluginRejection::NoVersion);
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{ "key": "myplug", "version": "1.0", "uses": [] }"#;

    #[test]
    fn valid_manifest_accepted() {
        let r = validate_plugin_manifest("myplug", GOOD, &[]).expect("валидный манифест");
        assert_eq!(r.key, "myplug");
        assert_eq!(r.version, "1.0");
        // plugin_dir/problems выставляет вызывающая сторона (обход диска / Check — 3.2+).
        assert_eq!(r.plugin_dir, None);
        assert!(r.problems.is_empty(), "валидный манифест: проблем нет");
    }

    #[test]
    fn no_key_rejected() {
        // C#: «в plugin.json нет key» (Recipes.cs:139); key из пробелов — то же
        // (IsNullOrWhiteSpace).
        let e = validate_plugin_manifest("p", r#"{ "version": "1" }"#, &[]).unwrap_err();
        assert_eq!(e.to_string(), "в plugin.json нет key");
        let e2 =
            validate_plugin_manifest("p", r#"{ "key": "   ", "version": "1" }"#, &[]).unwrap_err();
        assert_eq!(e2.to_string(), "в plugin.json нет key");
    }

    #[test]
    fn key_must_match_folder() {
        // C#: «key «{r.Key}» не совпадает с папкой» (Recipes.cs:140).
        let e = validate_plugin_manifest("folder", GOOD, &[]).unwrap_err();
        assert_eq!(e.to_string(), "key «myplug» не совпадает с папкой");
    }

    #[test]
    fn key_must_be_free() {
        // C#: «ключ «{r.Key}» уже занят рецептом» (Recipes.cs:141) — в т.ч. ключом
        // ранее принятого плагина (existing_keys растёт по ходу Append).
        let e =
            validate_plugin_manifest("myplug", GOOD, &["myplug".to_string(), "other".to_string()])
                .unwrap_err();
        assert_eq!(e.to_string(), "ключ «myplug» уже занят рецептом");
        // Свободный ключ — ок.
        assert!(validate_plugin_manifest("myplug", GOOD, &["other".to_string()]).is_ok());
    }

    #[test]
    fn version_required() {
        // C#: «в plugin.json нет version» (Recipes.cs:142); version из пробелов — то же.
        let e = validate_plugin_manifest("p", r#"{ "key": "p" }"#, &[]).unwrap_err();
        assert_eq!(e.to_string(), "в plugin.json нет version");
        let e2 =
            validate_plugin_manifest("p", r#"{ "key": "p", "version": "  " }"#, &[]).unwrap_err();
        assert_eq!(e2.to_string(), "в plugin.json нет version");
    }

    #[test]
    fn check_order_matches_csharp() {
        // Порядок проверок C# (Recipes.cs:139–142): key → папка → занятость → version.
        // Нет key И нет version → сначала сообщение про key; ключ занят И version нет →
        // сначала занятость.
        let e = validate_plugin_manifest("p", "{}", &["p".to_string()]).unwrap_err();
        assert_eq!(e.to_string(), "в plugin.json нет key");
        let e2 =
            validate_plugin_manifest("p", r#"{ "key": "p" }"#, &["p".to_string()]).unwrap_err();
        assert_eq!(e2.to_string(), "ключ «p» уже занят рецептом");
    }

    #[test]
    fn broken_json_is_rejection() {
        // C#: исключение десериализации → Broken (id, ex.Message) (Recipes.cs:147).
        let e = validate_plugin_manifest("p", "{not json", &[]).unwrap_err();
        assert!(!e.to_string().is_empty(), "отказ без пустого описания");
        assert!(matches!(e, PluginRejection::Parse(_)));
    }
}
