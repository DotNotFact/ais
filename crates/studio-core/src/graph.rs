//! Граф воркфлоу `ComfyUI` для холста — чистая часть C# `GraphUi.cs`:
//! перенумерация нод API-формата в 1..N и сборка UI-формата по колонкам
//! глубины (связи, виджеты, выходы, заметка с задачей).
//!
//! Файловый слой
//! (`object_info` с диска, запись `_последний.json`) — studio-media/api.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

/// Типы виджетов `object_info` (GraphUi.cs:12).
const WIDGET_TYPES: [&str; 5] = ["INT", "FLOAT", "STRING", "BOOLEAN", "COMBO"];

/// Текст JSON-узла как в C# `JsonNode.ToString()` для скаляров.
fn node_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Перенумеровать ноды в 1..N и переписать ссылки (GraphUi.cs:15–30).
#[must_use]
pub fn renumber(api: &Map<String, Value>) -> Map<String, Value> {
    let mut map: HashMap<String, String> = HashMap::new();
    for (index, key) in api.keys().enumerate() {
        map.insert(key.clone(), (index + 1).to_string());
    }
    let mut res = Map::new();
    for (key, node_value) in api {
        let mut node = node_value.clone();
        if let Some(inputs) = node.get_mut("inputs").and_then(Value::as_object_mut) {
            for input in inputs.values_mut() {
                let rewrite = match input {
                    Value::Array(pair) if pair.len() == 2 => {
                        let mapped = pair[0].as_str().and_then(|src| map.get(src));
                        mapped.map(|new_id| {
                            Value::Array(vec![Value::String(new_id.clone()), pair[1].clone()])
                        })
                    }
                    _ => None,
                };
                if let Some(new_value) = rewrite {
                    *input = new_value;
                }
            }
        }
        res.insert(map[key].clone(), node);
    }
    res
}

/// Глубина ноды = длиннейший путь от источников (GraphUi.cs:42–51).
fn depth_of(
    id: &str,
    api: &Map<String, Value>,
    cache: &mut HashMap<String, i64>,
    seen: &mut HashSet<String>,
) -> i64 {
    if let Some(depth) = cache.get(id) {
        return *depth;
    }
    if !seen.insert(id.to_string()) {
        return 0;
    }
    let mut best = 0_i64;
    if let Some(inputs) = api
        .get(id)
        .and_then(|node| node.get("inputs"))
        .and_then(Value::as_object)
    {
        for value in inputs.values() {
            if let Value::Array(pair) = value {
                if pair.len() == 2 {
                    if let Some(src) = pair[0].as_str() {
                        if api.contains_key(src) {
                            best = best.max(depth_of(src, api, cache, seen) + 1);
                        }
                    }
                }
            }
        }
    }
    cache.insert(id.to_string(), best);
    best
}

/// Тип выхода ноды по `object_info` (GraphUi.cs:171–176): массив → COMBO, нет слота → *.
fn output_type(object_info: &Value, api: &Map<String, Value>, src: &str, slot: i64) -> String {
    let cls = api
        .get(src)
        .and_then(|node| node.get("class_type"))
        .and_then(Value::as_str);
    let outs = cls.and_then(|cls| {
        object_info
            .get(cls)
            .and_then(|info| info.get("output"))
            .and_then(Value::as_array)
    });
    match outs {
        Some(outs) if usize::try_from(slot).is_ok_and(|index| index < outs.len()) => {
            let entry = &outs[usize::try_from(slot).unwrap_or(0)];
            if entry.is_array() {
                "COMBO".to_string()
            } else {
                node_text(entry)
            }
        }
        _ => "*".to_string(),
    }
}

/// Входы класса из `object_info`: required, затем optional, в порядке файла
/// (GraphUi.cs:163–169).
fn input_defs(info: Option<&Value>) -> Vec<(&str, &Value)> {
    let mut out = Vec::new();
    if let Some(inputs) = info.and_then(|value| value.get("input")) {
        for part in ["required", "optional"] {
            if let Some(obj) = inputs.get(part).and_then(Value::as_object) {
                for (name, def) in obj {
                    out.push((name.as_str(), def));
                }
            }
        }
    }
    out
}

/// `control_after_generate`: bool как есть; прочие непустые — да (GraphUi.cs:86).
fn control_after_generate(value: &Value) -> bool {
    match value {
        Value::Bool(flag) => *flag,
        Value::Null => false,
        other => !node_text(other).is_empty(),
    }
}

/// Собрать UI-граф для холста из API-формата (GraphUi.cs:32–161).
/// api должен быть уже перенумерован (renumber): id на холсте — целые 1..N.
#[must_use]
#[allow(clippy::too_many_lines)] // Дословный порт GraphUi.Build (GraphUi.cs:32–161): геометрия/виджеты/связи по порядку.
pub fn build(
    api: &Map<String, Value>,
    object_info: &Value,
    note_title: &str,
    note_text: &str,
) -> Value {
    let mut nodes: Vec<Value> = Vec::new();
    let mut links: Vec<Value> = Vec::new();
    let mut link_id: i64 = 0;
    let mut out_links: HashMap<(String, i64), Vec<i64>> = HashMap::new();
    let mut depth_cache: HashMap<String, i64> = HashMap::new();
    let mut depths: HashMap<String, i64> = HashMap::new();
    for id in api.keys() {
        let depth = depth_of(id, api, &mut depth_cache, &mut HashSet::new());
        depths.insert(id.clone(), depth);
    }
    let mut col_y: HashMap<i64, i64> = HashMap::new();
    let mut node_index: HashMap<String, usize> = HashMap::new();

    for (id, node_value) in api {
        let cls = node_value
            .get("class_type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let info = object_info.get(&cls);
        let api_inputs = node_value
            .get("inputs")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut inputs_ui: Vec<Value> = Vec::new();
        let mut widgets: Vec<Value> = Vec::new();

        for (name, def) in input_defs(info) {
            let (type_name, opts) = match def {
                Value::Array(items) if !items.is_empty() => {
                    let first = &items[0];
                    let type_name = if first.is_array() {
                        "COMBO".to_string()
                    } else {
                        node_text(first)
                    };
                    let opts = items.get(1).and_then(Value::as_object).cloned();
                    (type_name, opts)
                }
                _ => ("*".to_string(), None),
            };
            let is_widget = WIDGET_TYPES.contains(&type_name.as_str())
                || (opts.as_ref().is_some_and(|o| o.contains_key("options"))
                    && type_name == "COMBO");
            let val = api_inputs.get(name);
            let linked_pair = val
                .filter(|v| matches!(v, Value::Array(pair) if pair.len() == 2))
                .and_then(Value::as_array);
            if let Some(pair) = linked_pair {
                let src = node_text(&pair[0]);
                let slot = pair[1].as_i64().unwrap_or(0);
                let out_type = output_type(object_info, api, &src, slot);
                link_id += 1;
                links.push(serde_json::json!([
                    link_id,
                    src.parse::<i64>().unwrap_or(0),
                    slot,
                    id.parse::<i64>().unwrap_or(0),
                    i64::try_from(inputs_ui.len()).unwrap_or(0),
                    out_type,
                ]));
                out_links.entry((src, slot)).or_default().push(link_id);
                let mut inp = Map::new();
                inp.insert("name".to_string(), Value::String(name.to_string()));
                inp.insert(
                    "type".to_string(),
                    Value::String(if is_widget {
                        type_name.clone()
                    } else {
                        output_type(object_info, api, &node_text(&pair[0]), slot)
                    }),
                );
                inp.insert("link".to_string(), serde_json::json!(link_id));
                if is_widget {
                    inp.insert("widget".to_string(), serde_json::json!({ "name": name }));
                }
                inputs_ui.push(Value::Object(inp));
            } else if !is_widget {
                inputs_ui.push(serde_json::json!({
                    "name": name, "type": type_name, "link": Value::Null
                }));
            }
            if is_widget {
                let widget_value = if linked_pair.is_some() || val.is_none() {
                    opts.as_ref()
                        .and_then(|o| o.get("default"))
                        .cloned()
                        .unwrap_or_else(|| Value::String(String::new()))
                } else {
                    val.cloned().unwrap_or(Value::Null)
                };
                widgets.push(widget_value);
                if let Some(cag) = opts.as_ref().and_then(|o| o.get("control_after_generate")) {
                    if control_after_generate(cag) {
                        widgets.push(Value::String("fixed".to_string()));
                    }
                }
            }
        }
        // Поля вида "format.codec" (динамические комбо) — как есть (GraphUi.cs:89-91).
        for (name, val) in &api_inputs {
            if name.contains('.') && !val.is_array() {
                widgets.push(val.clone());
            }
        }

        let col = depths.get(id).copied().unwrap_or(0);
        let extra = if cls.contains("Text") || cls.contains("String") {
            120
        } else {
            0
        };
        let height = 46 + 24 * i64::try_from(inputs_ui.len() + widgets.len()).unwrap_or(0) + extra;
        let y = col_y.get(&col).copied().unwrap_or(120);
        col_y.insert(col, y + height + 40);
        let mut ui_node = Map::new();
        ui_node.insert(
            "id".to_string(),
            serde_json::json!(id.parse::<i64>().unwrap_or(0)),
        );
        ui_node.insert("type".to_string(), Value::String(cls.clone()));
        ui_node.insert("pos".to_string(), serde_json::json!([40 + col * 380, y]));
        ui_node.insert("size".to_string(), serde_json::json!([340, height]));
        ui_node.insert("flags".to_string(), Value::Object(Map::new()));
        ui_node.insert("order".to_string(), serde_json::json!(col));
        ui_node.insert("mode".to_string(), serde_json::json!(0));
        ui_node.insert("inputs".to_string(), Value::Array(inputs_ui));
        ui_node.insert("outputs".to_string(), Value::Array(Vec::new()));
        ui_node.insert(
            "properties".to_string(),
            serde_json::json!({ "Node name for S&R": cls }),
        );
        ui_node.insert("widgets_values".to_string(), Value::Array(widgets));
        if let Some(title) = node_value
            .get("_meta")
            .and_then(|meta| meta.get("title"))
            .map(node_text)
            .filter(|title| title != &cls)
        {
            ui_node.insert("title".to_string(), Value::String(title));
        }
        node_index.insert(id.clone(), nodes.len());
        nodes.push(Value::Object(ui_node));
    }

    // Выходы нод — после того, как известны все связи (GraphUi.cs:116-134).
    for id in api.keys() {
        let Some(&index) = node_index.get(id) else {
            continue;
        };
        let cls = api
            .get(id)
            .and_then(|node| node.get("class_type"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let info = object_info.get(cls);
        let types = info
            .and_then(|value| value.get("output"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let names = info
            .and_then(|value| value.get("output_name"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut outs: Vec<Value> = Vec::new();
        for (slot, entry) in types.iter().enumerate() {
            let type_name = if entry.is_array() {
                "COMBO".to_string()
            } else {
                node_text(entry)
            };
            let slot_i64 = i64::try_from(slot).unwrap_or(0);
            let linked_ids = out_links
                .get(&(id.clone(), slot_i64))
                .cloned()
                .unwrap_or_default();
            let out_name = names.get(slot).map_or_else(|| type_name.clone(), node_text);
            outs.push(serde_json::json!({
                "name": out_name,
                "type": type_name,
                "links": linked_ids,
                "slot_index": slot_i64,
            }));
        }
        if let Some(outputs) = nodes[index]
            .get_mut("outputs")
            .and_then(Value::as_array_mut)
        {
            *outputs = outs;
        }
    }

    // Заметка с задачей — видна в левом верхнем углу холста (GraphUi.cs:136-146).
    let note_id = i64::try_from(api.len()).unwrap_or(0) + 1;
    nodes.push(serde_json::json!({
        "id": note_id,
        "type": "MarkdownNote",
        "title": note_title,
        "pos": [40, -420],
        "size": [760, 380],
        "flags": {},
        "order": 0,
        "mode": 0,
        "inputs": [],
        "outputs": [],
        "properties": {},
        "widgets_values": [note_text],
        "color": "#432",
        "bgcolor": "#653",
    }));

    let guid = pseudo_guid();
    serde_json::json!({
        "id": guid,
        "revision": 0,
        "last_node_id": note_id,
        "last_link_id": link_id,
        "nodes": nodes,
        "links": links,
        "groups": [],
        "config": {},
        "extra": { "ds": { "scale": 0.6, "offset": [60, 480] } },
        "version": 0.4,
    })
}

/// Случайный id графа в формате Guid (GraphUi.cs:150) — из времени и pid.
#[allow(clippy::cast_possible_truncation)] // Низкие/высокие 64 бита специально (формат Guid, не значение).
fn pseudo_guid() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mixed = nanos ^ (u128::from(std::process::id()) << 64) ^ (nanos.rotate_left(37));
    let hi = (mixed >> 64) as u64;
    let lo = mixed as u64;
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (hi >> 32) as u32,
        (hi >> 16) as u16,
        hi as u16 & 0x0fff,
        (lo >> 48) as u16 & 0x3fff | 0x8000,
        lo & 0xffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_api() -> Map<String, Value> {
        json!({
            "10": { "class_type": "CheckpointLoaderSimple",
                    "inputs": { "ckpt_name": "model.safetensors" } },
            "7": { "class_type": "CLIPTextEncode",
                   "inputs": { "clip": ["10", 1], "text": "кот" } }
        })
        .as_object()
        .expect("api object")
        .clone()
    }

    fn sample_info() -> Value {
        json!({
            "CheckpointLoaderSimple": {
                "input": { "required": {
                    "ckpt_name": [["a.safetensors", "b.safetensors"], { "default": "a.safetensors" }]
                } },
                "output": ["MODEL", "CLIP"],
                "output_name": ["model", "clip"]
            },
            "CLIPTextEncode": {
                "input": { "required": {
                    "text": ["STRING", { "multiline": true, "default": "" }],
                    "clip": ["CLIP"]
                } },
                "output": ["CONDITIONING"],
                "output_name": ["cond"]
            }
        })
    }

    #[test]
    fn renumber_rewrites_links_in_order() {
        let api = sample_api();
        let renumbered = renumber(&api);
        let keys: Vec<&str> = renumbered.keys().map(String::as_str).collect();
        assert_eq!(keys, ["1", "2"]);
        assert_eq!(renumbered["2"]["inputs"]["clip"], json!(["1", 1]));
        assert_eq!(renumbered["1"]["inputs"]["ckpt_name"], "model.safetensors");
    }

    #[test]
    fn build_places_columns_links_and_note() {
        let api = renumber(&sample_api());
        let ui = build(&api, &sample_info(), "Задача", "привет");
        let nodes = ui["nodes"].as_array().expect("nodes");
        assert_eq!(nodes.len(), 3, "2 ноды + заметка");
        assert_eq!(ui["links"], json!([[1, 1, 1, 2, 0, "CLIP"]]));
        assert_eq!(ui["last_node_id"], 3);
        assert_eq!(ui["last_link_id"], 1);
        assert_eq!(ui["version"], json!(0.4));
        // CLIPTextEncode: колонка глубины 1 → x = 40 + 380.
        assert_eq!(nodes[1]["pos"], json!([420, 120]));
        assert_eq!(nodes[1]["widgets_values"], json!(["кот"]));
        // Выходы checkpoint: clip со ссылкой 1.
        assert_eq!(nodes[0]["outputs"][1]["links"], json!([1]));
        assert_eq!(nodes[0]["outputs"][1]["name"], "clip");
        // Заметка последней.
        assert_eq!(nodes[2]["type"], "MarkdownNote");
        assert_eq!(nodes[2]["widgets_values"], json!(["привет"]));
        assert_eq!(nodes[2]["pos"], json!([40, -420]));
    }
}
