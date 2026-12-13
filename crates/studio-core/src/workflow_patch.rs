//! Подстановка значений в воркфлоу API-формата `ComfyUI` — те же правила, что у
//! `tools\run_workflow.py` (Recipes.cs:427–497 `WorkflowPatch`) — задача 3.1.
//!
//! C# работает на `JsonObject`; здесь — `serde_json::Map` с `preserve_order`:
//! порядок обхода = порядок файла (паритет C# Dictionary/JsonObject — «первый `LoadImage`»,
//! «pos[0]» кандидатов, обход нод).
//!
//! Отличия от C# (везде, где C# падал необработанным исключением — Rust возвращает
//! [`PatchError`], либы не паникуют):
//! - ключ без точки в `set_by_title` — C# `ArgumentOutOfRangeException` (Recipes.cs:471);
//! - нода без `inputs` — C# `KeyNotFoundException` (Recipes.cs:476, 496);
//! - все кандидаты negative в `set_prompt` — C# `ArgumentOutOfRangeException` на `pos[0]`
//!   (Recipes.cs:451).

use serde_json::{Map, Value};
use thiserror::Error;

/// Граф `ComfyUI` в API-формате: плоский, id ноды → нода (Recipes.cs:221–223).
pub type Workflow = Map<String, Value>;

/// Ошибка подстановки в воркфлоу (сообщения — дословно C#, кроме случаев, где C# падал
/// исключением: там Rust возвращает ошибку — см. заметку модуля).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PatchError {
    /// C#: `InvalidOperationException("В воркфлоу нет поля промпта (prompt/text/value)")`
    /// (Recipes.cs:447).
    #[error("В воркфлоу нет поля промпта (prompt/text/value)")]
    NoPromptField,
    /// C#: `InvalidOperationException("В воркфлоу нет ноды «{who}»")` (Recipes.cs:475).
    #[error("В воркфлоу нет ноды «{who}»")]
    NoNode { who: String },
    /// C#: `InvalidOperationException("В воркфлоу нет LoadImage")` (Recipes.cs:495).
    #[error("В воркфлоу нет LoadImage")]
    NoLoadImage,
    /// Нет `LoadVideo` (`SeedVR2`-апскейл; в C# — текст «В `seedvr2_upscale.json` нет `LoadVideo`»).
    #[error("В воркфлоу нет LoadVideo")]
    NoLoadVideo,
    /// C#: `ArgumentOutOfRangeException` на `pos[0]` при пустом pos (Recipes.cs:451).
    #[error(
        "в воркфлоу нет промпт-нода: все кандидаты — negative (нужен узел с positive/prompt в заголовке)"
    )]
    NoUsablePromptNode,
    /// C#: `ArgumentOutOfRangeException` при `key.LastIndexOf('.') == -1` (Recipes.cs:471).
    #[error("ключ «{key}» без точки — ожидается «Нода.поле» (например «Duration.value»)")]
    NoDot { key: String },
    /// C#: `KeyNotFoundException` у `n["inputs"]![field]` (Recipes.cs:476, 496).
    #[error("нода «{who}» без поля inputs — граф битый")]
    NoInputs { who: String },
}

/// Классы промпт-нод (Recipes.cs:429); сопоставление по префиксу (C# `StartsWith`).
const PROMPT_CLASSES: [&str; 4] = [
    "CLIPTextEncode",
    "TextEncodeQwenImage21",
    "PrimitiveStringMultiline",
    "PrimitiveString",
];

/// Поля промпта в порядке приоритета (Recipes.cs:443): первое — строковое значение.
const PROMPT_FIELDS: [&str; 3] = ["prompt", "text", "value"];

/// Разобрать граф (аналог `WorkflowPatch.Load`, Recipes.cs:431 — без I/O: текст на входе).
///
/// # Errors
///
/// [`serde_json::Error`] — файл битый или это не JSON-объект (C#: `AsObject()` бросает).
pub fn parse_workflow(text: &str) -> Result<Workflow, serde_json::Error> {
    serde_json::from_str(text)
}

/// `class_type` ноды (C#: `Class`, Recipes.cs:434 — нет/пусто → "").
fn class_of(node: &Value) -> &str {
    node.get("class_type").and_then(Value::as_str).unwrap_or("")
}

/// `_meta.title` ноды (C#: `Title`, Recipes.cs:433 — нет → "").
fn title_of(node: &Value) -> &str {
    node.get("_meta")
        .and_then(|m| m.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

/// Поставить промпт в воркфлоу (C#: `SetPrompt`, Recipes.cs:436–453).
///
/// Кандидаты — ноды с классом из `PROMPT_CLASSES` и строковым полем prompt/text/value;
/// приоритет — заголовок с positive/prompt, иначе первый не-negative.
///
/// # Errors
///
/// [`PatchError::NoPromptField`] — кандидатов нет (сообщение дословно C#);
/// [`PatchError::NoUsablePromptNode`] — все кандидаты negative (C# падал на `pos[0]`).
pub fn set_prompt(wf: &mut Workflow, text: &str) -> Result<(), PatchError> {
    // Кандидаты: (&mut inputs, поле, заголовок в нижнем регистре) — порядок файла.
    struct Cand<'a> {
        inputs: &'a mut Map<String, Value>,
        field: &'static str,
        title: String,
    }
    let mut cands: Vec<Cand<'_>> = Vec::new();
    for node in wf.values_mut() {
        // Заголовок читаем до мутабельного заимствования inputs (borrow-checker).
        let title = title_of(node).to_lowercase();
        // C#: node is null || не класс из PromptClasses → continue.
        let Some(obj) = node.as_object_mut() else {
            continue;
        };
        let class = obj.get("class_type").and_then(Value::as_str).unwrap_or("");
        if !PROMPT_CLASSES.iter().any(|c| class.starts_with(c)) {
            continue;
        }
        // C#: node["inputs"]!.AsObject() — нет inputs: C# упал бы; здесь пропуск (граф битый).
        let Some(inputs) = obj.get_mut("inputs").and_then(Value::as_object_mut) else {
            continue;
        };
        // C#: первое из ["prompt","text","value"], где значение — строка (TryGetValue<string>).
        let Some(field) = PROMPT_FIELDS
            .iter()
            .copied()
            .find(|f| inputs.get(*f).is_some_and(Value::is_string))
        else {
            continue;
        };
        cands.push(Cand {
            inputs,
            field,
            title,
        });
    }
    if cands.is_empty() {
        return Err(PatchError::NoPromptField);
    }
    // C#: neg = title.Contains("negative"); pos = Contains("positive") || title == "prompt"
    // || title == "positive"; если pos пуст — всё кроме neg; берётся pos[0].
    let neg: Vec<usize> = cands
        .iter()
        .enumerate()
        .filter(|(_, c)| c.title.contains("negative"))
        .map(|(i, _)| i)
        .collect();
    let mut pos: Vec<usize> = cands
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            c.title.contains("positive") || c.title == "prompt" || c.title == "positive"
        })
        .map(|(i, _)| i)
        .collect();
    if pos.is_empty() {
        pos = cands
            .iter()
            .enumerate()
            .filter(|(i, _)| !neg.contains(i))
            .map(|(i, _)| i)
            .collect();
    }
    let Some(idx) = pos.first().copied() else {
        return Err(PatchError::NoUsablePromptNode);
    };
    let c = &mut cands[idx];
    c.inputs
        .insert(c.field.to_string(), Value::String(text.to_string()));
    Ok(())
}

/// Поставить `field` во inputs всех нод; вернуть число правок (C#: `SetEverywhere`,
/// Recipes.cs:455–466). Массив не трогаем — массив = связь (Recipes.cs:461).
pub fn set_everywhere(wf: &mut Workflow, field: &str, value: &Value) -> usize {
    let mut hit = 0;
    for node in wf.values_mut() {
        let Some(inputs) = node
            .as_object_mut()
            .and_then(|o| o.get_mut("inputs"))
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        // C#: нет поля → continue; JsonArray → continue (связь).
        let Some(existing) = inputs.get_mut(field) else {
            continue;
        };
        if existing.is_array() {
            continue;
        }
        *existing = value.clone();
        hit += 1;
    }
    hit
}

/// «Duration.value» = 5: нода ищется по заголовку, затем по классу; ставится во все
/// найденные (C#: `SetByTitle`, Recipes.cs:469–477). Значение — [`coerce`].
///
/// # Errors
///
/// [`PatchError::NoDot`] — ключ без точки (C# падал); [`PatchError::NoNode`] — нода не
/// найдена (дословно C#); [`PatchError::NoInputs`] — у ноды нет inputs (C# падал).
pub fn set_by_title(wf: &mut Workflow, key: &str, raw: &str) -> Result<(), PatchError> {
    // C#: key.LastIndexOf('.') — «Заголовок_или_класс_ноды.поле».
    let dot = key.rfind('.').ok_or_else(|| PatchError::NoDot {
        key: key.to_string(),
    })?;
    let (who, field) = (&key[..dot], &key[dot + 1..]);
    let value = coerce(raw);
    // C#: сначала по заголовку (_meta.title), если нет — по классу (class_type).
    let mut nodes: Vec<&mut Value> = wf
        .values_mut()
        .filter(|n| n.is_object() && title_of(n) == who)
        .collect();
    if nodes.is_empty() {
        nodes = wf
            .values_mut()
            .filter(|n| n.is_object() && class_of(n) == who)
            .collect();
    }
    if nodes.is_empty() {
        return Err(PatchError::NoNode {
            who: who.to_string(),
        });
    }
    for n in nodes {
        // C#: n["inputs"]![field] = Coerce(raw) — нет inputs: C# KeyNotFound; здесь ошибка.
        let inputs = n
            .get_mut("inputs")
            .and_then(Value::as_object_mut)
            .ok_or_else(|| PatchError::NoInputs {
                who: who.to_string(),
            })?;
        inputs.insert(field.to_string(), value.clone());
    }
    Ok(())
}

/// Как [`set_by_title`], но молча пропускает, если такой ноды нет
/// (C#: `TrySetByTitle`, Recipes.cs:480–483; C# ловил `InvalidOperationException`).
///
/// Отличие: C# при ключе без точки не ловил исключение (`ArgumentOutOfRangeException`
/// пролетал наверх); здесь — false.
pub fn try_set_by_title(wf: &mut Workflow, key: &str, raw: &str) -> bool {
    set_by_title(wf, key, raw).is_ok()
}

/// Приведение строкового значения к типу JSON (C#: `Coerce`, Recipes.cs:485–489):
/// bool → целое → дробное → строка.
///
/// C# — инвариантная культура; `TryParse` допускает
/// обрамляющие пробелы. Отличие: Rust-парсинг f64 принимает «inf»/«NaN», C#
/// `NumberStyles.Float` — нет; здесь такие значения остаются строками (паритет).
#[must_use]
pub fn coerce(raw: &str) -> Value {
    let t = raw.trim();
    // C#: bool.TryParse — без учёта регистра.
    if t.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if t.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    // C#: long.TryParse (NumberStyles.Integer).
    if let Ok(i) = t.parse::<i64>() {
        return Value::from(i);
    }
    // C#: double.TryParse(NumberStyles.Float, InvariantCulture) — без inf/NaN.
    if let Ok(f) = t.parse::<f64>() {
        if let Some(n) = serde_json::Number::from_f64(f) {
            return Value::Number(n);
        }
    }
    // C#: JsonValue.Create(v) — исходная строка (без trim).
    Value::String(raw.to_string())
}

/// Картинку — в первую `LoadImage` (файл уже скопирован в `ComfyUI\input`;
/// C#: `SetImage`, Recipes.cs:492–497). «Первая» — первая в порядке файла
/// (`preserve_order`; паритет обхода Dictionary C#).
///
/// # Errors
///
/// [`PatchError::NoLoadImage`] — загрузчика нет (дословно C#);
/// [`PatchError::NoInputs`] — у загрузчика нет inputs (C# падал).
pub fn set_image(wf: &mut Workflow, file_name: &str) -> Result<(), PatchError> {
    let loader = wf
        .values_mut()
        .find(|n| n.is_object() && class_of(n) == "LoadImage")
        .ok_or(PatchError::NoLoadImage)?;
    let inputs = loader
        .get_mut("inputs")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| PatchError::NoInputs {
            who: "LoadImage".to_string(),
        })?;
    inputs.insert("image".to_string(), Value::String(file_name.to_string()));
    Ok(())
}

/// Входное видео в первую `LoadVideo` (поле `file`, SeedVR2-апскейл; аналог C#
/// Program.cs:791–796 — там нет текстовых нод, видео идёт через `inputs.file`).
///
/// # Errors
///
/// [`PatchError::NoLoadVideo`] — загрузчика нет;
/// [`PatchError::NoInputs`] — у загрузчика нет inputs.
pub fn set_video_file(wf: &mut Workflow, file_name: &str) -> Result<(), PatchError> {
    let loader = wf
        .values_mut()
        .find(|n| n.is_object() && class_of(n) == "LoadVideo")
        .ok_or(PatchError::NoLoadVideo)?;
    let inputs = loader
        .get_mut("inputs")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| PatchError::NoInputs {
            who: "LoadVideo".to_string(),
        })?;
    inputs.insert("file".to_string(), Value::String(file_name.to_string()));
    Ok(())
}

/// Все `class_type` из графа в API-формате (плоский: id ноды → нода); без дублей, в порядке
/// первого вхождения (C#: `ClassTypes`, Recipes.cs:222–234).
///
/// Пустой список — граф не
/// читается. Нужен `Plugins.Check` («каждая нода графа должна быть в `ComfyUI`») — 3.2+.
#[must_use]
pub fn class_types(wf: &Workflow) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for node in wf.values() {
        if let Some(t) = node.get("class_type").and_then(Value::as_str) {
            if !t.is_empty() && !list.iter().any(|x| x == t) {
                list.push(t.to_string());
            }
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn wf(text: &str) -> Workflow {
        parse_workflow(text).expect("тестовый воркфлоу должен разбираться")
    }

    #[test]
    fn parse_workflow_requires_object() {
        // C#: JsonNode.Parse(...).AsObject() — не объект → исключение.
        assert!(parse_workflow("[1,2]").is_err());
        assert!(parse_workflow("{").is_err());
        let w = parse_workflow(r#"{"1": {"class_type": "X"}}"#).expect("object");
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn set_prompt_picks_positive_not_negative() {
        let mut w = wf(r#"{
              "3": { "class_type": "CLIPTextEncode", "_meta": { "title": "Positive" },
                     "inputs": { "text": "old", "width": 512 } },
              "4": { "class_type": "CLIPTextEncode", "_meta": { "title": "Negative" },
                     "inputs": { "text": "bad" } }
            }"#);
        set_prompt(&mut w, "new prompt").expect("промпт-нода есть");
        assert_eq!(w["3"]["inputs"]["text"], json!("new prompt"));
        assert_eq!(
            w["4"]["inputs"]["text"],
            json!("bad"),
            "negative не трогаем"
        );
        assert_eq!(
            w["3"]["inputs"]["width"],
            json!(512),
            "прочие поля не трогаем"
        );
    }

    #[test]
    fn set_prompt_field_priority_prompt_text_value() {
        // C#: field = первое из ["prompt","text","value"] со строковым значением
        // (Recipes.cs:443) — приоритет prompt.
        let mut w = wf(
            r#"{ "1": { "class_type": "PrimitiveString", "_meta": { "title": "prompt" },
                "inputs": { "value": "v", "text": "t", "prompt": "p" } } }"#,
        );
        set_prompt(&mut w, "NEW").expect("промпт-нода есть");
        assert_eq!(w["1"]["inputs"]["prompt"], json!("NEW"));
        assert_eq!(w["1"]["inputs"]["text"], json!("t"));
        assert_eq!(w["1"]["inputs"]["value"], json!("v"));
    }

    #[test]
    fn set_prompt_title_prompt_or_positive_exact() {
        // C#: title == "prompt" || title == "positive" — точное совпадение (Recipes.cs:449).
        let mut w = wf(r#"{
              "1": { "class_type": "CLIPTextEncode", "_meta": { "title": "Other" },
                     "inputs": { "text": "other" } },
              "2": { "class_type": "CLIPTextEncode", "_meta": { "title": "prompt" },
                     "inputs": { "text": "chosen" } }
            }"#);
        // Позитивных по contains нет; «prompt» точным заголовком — выбирается он.
        set_prompt(&mut w, "X").expect("промпт-нода есть");
        assert_eq!(w["2"]["inputs"]["text"], json!("X"));
        assert_eq!(w["1"]["inputs"]["text"], json!("other"));
    }

    #[test]
    fn set_prompt_fallback_first_non_negative() {
        // C#: если pos пуст — cands.Except(neg), берётся pos[0] (Recipes.cs:450–451);
        // порядок кандидатов — порядок файла.
        let mut w = wf(r#"{
              "1": { "class_type": "CLIPTextEncode", "_meta": { "title": "Negative" }, "inputs": { "text": "neg" } },
              "2": { "class_type": "TextEncodeQwenImage21", "_meta": { "title": "system" }, "inputs": { "prompt": "sys" } },
              "3": { "class_type": "PrimitiveStringMultiline", "_meta": { "title": "anything" }, "inputs": { "value": "v" } }
            }"#);
        set_prompt(&mut w, "FALLBACK").expect("кандидаты есть");
        assert_eq!(w["2"]["inputs"]["prompt"], json!("FALLBACK"));
        assert_eq!(w["1"]["inputs"]["text"], json!("neg"));
        assert_eq!(w["3"]["inputs"]["value"], json!("v"));
    }

    #[test]
    fn set_prompt_no_candidate_error() {
        // C#: «В воркфлоу нет поля промпта (prompt/text/value)» (Recipes.cs:447).
        let mut w = wf(r#"{ "1": { "class_type": "KSampler", "inputs": { "seed": 1 } } }"#);
        let e = set_prompt(&mut w, "x").unwrap_err();
        assert_eq!(
            e.to_string(),
            "В воркфлоу нет поля промпта (prompt/text/value)"
        );
    }

    #[test]
    fn set_prompt_skips_non_string_field() {
        // C#: поле считается промптом, только если значение — строка (Recipes.cs:443):
        // массив (связь) — не Kandidat.
        let mut w = wf(
            r#"{ "1": { "class_type": "CLIPTextEncode", "_meta": { "title": "prompt" },
                "inputs": { "prompt": ["link"] } } }"#,
        );
        let e = set_prompt(&mut w, "x").unwrap_err();
        assert_eq!(
            e.to_string(),
            "В воркфлоу нет поля промпта (prompt/text/value)"
        );
    }

    #[test]
    fn set_prompt_all_negative_is_error_not_panic() {
        // C#: pos пуст даже после Except → ArgumentOutOfRangeException на pos[0]
        // (Recipes.cs:451). Rust — ошибка (либы не паникуют).
        let mut w = wf(
            r#"{ "1": { "class_type": "CLIPTextEncode", "_meta": { "title": "Negative" },
                "inputs": { "text": "x" } } }"#,
        );
        let e = set_prompt(&mut w, "y").unwrap_err();
        assert!(
            matches!(e, PatchError::NoUsablePromptNode),
            "получено: {e:?}"
        );
    }

    #[test]
    fn set_everywhere_sets_all_but_arrays_and_counts() {
        // C#: SetEverywhere — ставит везде, кроме массивов (связи); считает правки
        // (Recipes.cs:455–466).
        let mut w = wf(r#"{
              "1": { "class_type": "KSampler", "inputs": { "seed": 1, "cfg": ["2","3"] } },
              "2": { "class_type": "KSampler", "inputs": { "seed": 2 } },
              "3": { "class_type": "EmptyLatent", "inputs": { "width": 512 } },
              "4": { "class_type": "Note" }
            }"#);
        let hits = set_everywhere(&mut w, "seed", &json!(42));
        assert_eq!(hits, 2, "правим только ноды с полем seed");
        assert_eq!(w["1"]["inputs"]["seed"], json!(42));
        assert_eq!(w["2"]["inputs"]["seed"], json!(42));
        // Массив — связь, не трогаем (проверяем через set_everywhere по cfg).
        let hits2 = set_everywhere(&mut w, "cfg", &json!(7));
        assert_eq!(hits2, 0);
        assert_eq!(w["1"]["inputs"]["cfg"], json!(["2", "3"]));
        // Нет поля inputs (нода 4) — не падаем и не добавляем.
        assert_eq!(w["4"], json!({ "class_type": "Note" }));
    }

    #[test]
    fn set_by_title_prefers_title_then_class() {
        // C#: «Duration.value» = 5 — нода по заголовку, затем по классу (Recipes.cs:468–477).
        let mut w = wf(r#"{
              "5": { "class_type": "SomethingElse", "_meta": { "title": "Duration" }, "inputs": { "value": 3 } },
              "6": { "class_type": "Duration", "_meta": { "title": "Other" }, "inputs": { "value": 9 } }
            }"#);
        set_by_title(&mut w, "Duration.value", "5").expect("нода найдётся по заголовку");
        assert_eq!(
            w["5"]["inputs"]["value"],
            json!(5),
            "по заголовку — ставится"
        );
        assert_eq!(
            w["6"]["inputs"]["value"],
            json!(9),
            "по классу — не трогаем"
        );
    }

    #[test]
    fn set_by_title_class_fallback_and_coerce() {
        let mut w = wf(r#"{ "6": { "class_type": "Duration", "inputs": { "value": 9 } } }"#);
        set_by_title(&mut w, "Duration.value", "7.5").expect("нода найдётся по классу");
        assert_eq!(
            w["6"]["inputs"]["value"],
            json!(7.5),
            "«7.5» → число (coerce)"
        );
    }

    #[test]
    fn set_by_title_sets_all_matching_nodes() {
        // C#: foreach nodes — ставится во все найденные (Recipes.cs:476).
        let mut w = wf(r#"{
              "1": { "class_type": "X", "_meta": { "title": "D" }, "inputs": { "v": 1 } },
              "2": { "class_type": "X", "_meta": { "title": "D" }, "inputs": { "v": 2 } }
            }"#);
        set_by_title(&mut w, "D.v", "3").expect("ноды найдутся");
        assert_eq!(w["1"]["inputs"]["v"], json!(3));
        assert_eq!(w["2"]["inputs"]["v"], json!(3));
    }

    #[test]
    fn set_by_title_unknown_node_error() {
        // C#: «В воркфлоу нет ноды «{who}»» (Recipes.cs:475).
        let mut w = wf(r#"{"1": { "class_type": "X", "inputs": {} }}"#);
        let e = set_by_title(&mut w, "Ghost.v", "1").unwrap_err();
        assert_eq!(e.to_string(), "В воркфлоу нет ноды «Ghost»");
    }

    #[test]
    fn set_by_title_key_without_dot_is_error() {
        // C#: ArgumentOutOfRangeException на key.LastIndexOf('.') == -1 (Recipes.cs:471);
        // Rust — ошибка (либы не паникуют).
        let mut w = wf(r#"{"1": { "class_type": "X", "inputs": {} }}"#);
        let e = set_by_title(&mut w, "nodot", "1").unwrap_err();
        assert!(matches!(e, PatchError::NoDot { .. }), "получено: {e:?}");
    }

    #[test]
    fn set_by_title_last_dot_splits() {
        // C#: LastIndexOf('.') — «A.B.value» → who «A.B», field «value».
        let mut w = wf(r#"{ "1": { "class_type": "A.B", "inputs": { "value": 0 } } }"#);
        set_by_title(&mut w, "A.B.value", "9").expect("нода по классу");
        assert_eq!(w["1"]["inputs"]["value"], json!(9));
    }

    #[test]
    fn try_set_by_title_silent() {
        // C#: TrySetByTitle — молча пропускает, если ноды нет (Recipes.cs:480–483).
        let mut w = wf(r#"{"1": { "class_type": "X", "inputs": {} }}"#);
        assert!(!try_set_by_title(&mut w, "Ghost.v", "1"));
        assert!(try_set_by_title(&mut w, "X.v", "1"));
        assert_eq!(w["1"]["inputs"]["v"], json!(1));
    }

    #[test]
    fn coerce_types() {
        // C#: Coerce — bool → long → double → строка (Recipes.cs:485–489).
        assert_eq!(coerce("true"), json!(true));
        assert_eq!(
            coerce("TRUE"),
            json!(true),
            "bool.TryParse без учёта регистра"
        );
        assert_eq!(coerce("False"), json!(false));
        assert_eq!(coerce(" 5 "), json!(5), "TryParse допускает пробелы");
        assert_eq!(coerce("-3"), json!(-3));
        assert_eq!(coerce("1.7"), json!(1.7));
        assert_eq!(coerce("0.9"), json!(0.9));
        assert_eq!(coerce("abc"), json!("abc"));
        // Плейсхолдеры рецепта («{faces}») остаются строками.
        assert_eq!(coerce("{faces}"), json!("{faces}"));
        // C# NumberStyles.Float НЕ принимает inf/NaN — остаются строками (паритет).
        assert_eq!(coerce("inf"), json!("inf"));
        assert_eq!(coerce("NaN"), json!("NaN"));
        // Переполнение long → double (как C#: long.TryParse fail → double.TryParse ok).
        assert_eq!(coerce("1e20"), json!(1e20));
        // Исходная строка сохраняется без trim (C#: JsonValue.Create(v)).
        assert_eq!(coerce("  mixed  "), json!("  mixed  "));
    }

    #[test]
    fn set_image_first_loader_in_file_order() {
        // C#: SetImage — в первую LoadImage (Recipes.cs:492–497); «первая» — в порядке
        // файла (preserve_order; C# Dictionary — порядок записи). Node «9» ПЕРВЫЙ в файле,
        // хотя «5» меньше лексикографически.
        let mut w = wf(r#"{
              "9": { "class_type": "LoadImage", "inputs": { "image": "old.png" } },
              "5": { "class_type": "LoadImage", "inputs": { "image": "other.png" } }
            }"#);
        set_image(&mut w, "new.png").expect("LoadImage есть");
        assert_eq!(w["9"]["inputs"]["image"], json!("new.png"));
        assert_eq!(w["5"]["inputs"]["image"], json!("other.png"));
    }

    #[test]
    fn set_video_file_sets_first_load_video() {
        // SeedVR2: вход — видео в первую LoadVideo, поле file (паритет C# Program.cs:791–796).
        let mut w = wf(r#"{
              "9": { "class_type": "LoadVideo", "inputs": { "file": "old.mp4" } },
              "5": { "class_type": "LoadVideo", "inputs": { "file": "other.mp4" } }
            }"#);
        set_video_file(&mut w, "new.mp4").expect("LoadVideo есть");
        assert_eq!(w["9"]["inputs"]["file"], json!("new.mp4"));
        assert_eq!(w["5"]["inputs"]["file"], json!("other.mp4"));
        // Граф без LoadVideo — честная ошибка своим вариантом.
        let mut w2 = wf(r#"{"1": { "class_type": "KSampler", "inputs": {} }}"#);
        let e = set_video_file(&mut w2, "x.mp4").unwrap_err();
        assert_eq!(e.to_string(), "В воркфлоу нет LoadVideo");
    }

    #[test]
    fn set_image_no_loader_error() {
        // C#: «В воркфлоу нет LoadImage» (Recipes.cs:495).
        let mut w = wf(r#"{"1": { "class_type": "KSampler", "inputs": {} }}"#);
        let e = set_image(&mut w, "x.png").unwrap_err();
        assert_eq!(e.to_string(), "В воркфлоу нет LoadImage");
    }

    #[test]
    fn class_types_dedup_first_occurrence() {
        // C#: ClassTypes (Recipes.cs:222–234) — все class_type, без дублей, порядок файла;
        // пустые class_type — пропускаются.
        let w = wf(r#"{
              "1": { "class_type": "KSampler", "inputs": {} },
              "2": { "class_type": "CLIPTextEncode", "inputs": {} },
              "3": { "class_type": "KSampler", "inputs": {} },
              "4": { "class_type": "", "inputs": {} },
              "5": { "inputs": {} }
            }"#);
        assert_eq!(
            class_types(&w),
            vec!["KSampler".to_string(), "CLIPTextEncode".to_string()]
        );
    }
}
