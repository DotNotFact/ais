//! Узкий импорт API-графа фото. Исходный JSON не передаётся движку.
//!
//! Сначала проверяем единственную допустимую топологию, затем собираем JSON
//! из типизированных полей. Код расширений и файлы моделей здесь не загружаются.

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use thiserror::Error;

/// Отказ импорта до изменения рабочей пары.
#[derive(Debug, Error)]
pub enum PhotoGraphError {
    #[error("Нужен JSON API ComfyUI для фото. Проверьте узлы и поля ({0})")]
    Format(#[from] serde_json::Error),
    #[error("Граф слишком большой. Экспортируйте базовый граф фото из семи узлов")]
    Size,
    #[error("Неверные связи. Проверьте входы KSampler, CLIP, VAE и SaveImage")]
    Links,
    #[error("Нужны простое имя модели .safetensors и префикс файла без пути")]
    Filename,
    #[error("Недопустимые параметры узла {0}. Используйте стандартные настройки для одного фото")]
    Parameters(&'static str),
}

// Размер входа ограничен до выделения памяти на разбор. В графе только
// параметры и строки, нет изображений, вложений или данных модели.
const MAX_BYTES: usize = 256 * 1024;
type Edge = (String, u8);
type Graph = BTreeMap<String, Node>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Node {
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    meta: Option<Meta>,
    #[serde(flatten)]
    kind: Kind,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Meta {
    title: String,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "class_type", content = "inputs", deny_unknown_fields)]
enum Kind {
    CheckpointLoaderSimple {
        ckpt_name: String,
    },
    CLIPTextEncode {
        clip: Edge,
        text: String,
    },
    EmptyLatentImage {
        width: u32,
        height: u32,
        batch_size: u32,
    },
    KSampler {
        model: Edge,
        positive: Edge,
        negative: Edge,
        latent_image: Edge,
        seed: u64,
        steps: u32,
        cfg: f64,
        sampler_name: String,
        scheduler: String,
        denoise: f64,
    },
    VAEDecode {
        samples: Edge,
        vae: Edge,
    },
    SaveImage {
        images: Edge,
        filename_prefix: String,
    },
}

// Обычный Map молча заменяет узел при повторном ключе. Не даём двум
// потребителям по-разному трактовать состав одного файла.
struct GraphReader;

impl<'de> Visitor<'de> for GraphReader {
    type Value = Graph;

    fn expecting(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("объект из семи узлов API")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut source: A) -> Result<Graph, A::Error> {
        use serde::de::Error;
        let mut graph = Graph::new();
        while let Some(id) = source.next_key::<String>()? {
            if graph.len() >= 7
                || id.parse::<u32>().is_err()
                || id.starts_with('+')
                || (id.len() > 1 && id.starts_with('0'))
                || graph.contains_key(&id)
            {
                return Err(A::Error::custom(
                    "проверьте количество узлов и уникальность номеров",
                ));
            }
            graph.insert(id, source.next_value()?);
        }
        if graph.len() != 7 {
            return Err(A::Error::custom("ожидается семь связанных узлов"));
        }
        Ok(graph)
    }
}

fn leaf(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !stem.is_empty()
        && !matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.get(3..).is_some_and(|s| {
                matches!(
                    s,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            }))
        && name.len() <= 255
        && !name.ends_with('.')
        && name.trim() == name
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " ._-()".contains(c))
}

fn checkpoint_name(name: &str) -> bool {
    leaf(name) && name.to_ascii_lowercase().ends_with(".safetensors")
}

fn connected<'a>(graph: &'a Graph, edge: &Edge, port: u8) -> Option<&'a Kind> {
    graph
        .get(&edge.0)
        .filter(|_| edge.1 == port)
        .map(|node| &node.kind)
}

// Идём от выхода к листьям. Шесть разных классов, два разных текста,
// один общий источник модели, CLIP и VAE исчерпывают ровно семь узлов.
fn positive_id(graph: &Graph) -> Option<&str> {
    let image = graph.values().find_map(|node| match &node.kind {
        Kind::SaveImage { images, .. } => Some(images),
        _ => None,
    })?;
    let Kind::VAEDecode { samples, vae } = connected(graph, image, 0)? else {
        return None;
    };
    let Kind::KSampler {
        model,
        positive,
        negative,
        latent_image,
        ..
    } = connected(graph, samples, 0)?
    else {
        return None;
    };
    if positive == negative
        || vae.0 != model.0
        || vae.1 != 2
        || !matches!(
            connected(graph, model, 0)?,
            Kind::CheckpointLoaderSimple { .. }
        )
        || !matches!(
            connected(graph, latent_image, 0)?,
            Kind::EmptyLatentImage { .. }
        )
    {
        return None;
    }
    for edge in [positive, negative] {
        let Kind::CLIPTextEncode { clip, .. } = connected(graph, edge, 0)? else {
            return None;
        };
        if clip.0 != model.0 || clip.1 != 1 {
            return None;
        }
    }
    Some(&positive.0)
}

fn normalize(graph: &mut Graph, checkpoint: &str, positive: &str) -> Result<(), PhotoGraphError> {
    for (id, node) in graph {
        node.meta = None;
        match &mut node.kind {
            Kind::CheckpointLoaderSimple { ckpt_name } => {
                if !checkpoint_name(ckpt_name) {
                    return Err(PhotoGraphError::Filename);
                }
                checkpoint.clone_into(ckpt_name);
            }
            Kind::CLIPTextEncode { text, .. } => {
                if text.len() > 8192
                    || text.contains('\0')
                    || text.to_ascii_lowercase().contains("embedding:")
                {
                    return Err(PhotoGraphError::Parameters("CLIPTextEncode"));
                }
                let title = if id == positive {
                    "Positive"
                } else {
                    "Negative"
                };
                node.meta = Some(Meta {
                    title: title.to_owned(),
                });
            }
            Kind::EmptyLatentImage {
                width,
                height,
                batch_size,
            } => {
                if *batch_size != 1
                    || ![*width, *height]
                        .into_iter()
                        .all(|n| (64..=2048).contains(&n) && n % 8 == 0)
                {
                    return Err(PhotoGraphError::Parameters("EmptyLatentImage"));
                }
            }
            Kind::KSampler {
                steps,
                cfg,
                sampler_name,
                scheduler,
                denoise,
                ..
            } => {
                if !(1..=100).contains(steps)
                    || !(0.0..=30.0).contains(cfg)
                    || !(0.0..=1.0).contains(denoise)
                    || !matches!(
                        sampler_name.as_str(),
                        "euler"
                            | "euler_ancestral"
                            | "heun"
                            | "dpm_2"
                            | "dpmpp_2m"
                            | "dpmpp_2m_sde"
                            | "dpmpp_sde"
                            | "ddim"
                            | "uni_pc"
                    )
                    || !matches!(
                        scheduler.as_str(),
                        "normal"
                            | "karras"
                            | "exponential"
                            | "simple"
                            | "ddim_uniform"
                            | "sgm_uniform"
                            | "beta"
                    )
                {
                    return Err(PhotoGraphError::Parameters("KSampler"));
                }
            }
            Kind::SaveImage {
                filename_prefix, ..
            } => {
                if !leaf(filename_prefix) {
                    return Err(PhotoGraphError::Filename);
                }
                "AIS".clone_into(filename_prefix);
            }
            Kind::VAEDecode { .. } => {}
        }
    }
    Ok(())
}

/// Проверяет экспорт API базового графа фото и привязывает выбранный файл модели.
/// Названия текстовых полей определяются по связям, независимо от меток экспортёра.
///
/// # Errors
/// Отказ при неизвестных полях, нарушении связей, неверных параметрах или имени файла.
pub fn prepare_photo_graph(text: &str, checkpoint: &str) -> Result<String, PhotoGraphError> {
    if text.len() > MAX_BYTES {
        return Err(PhotoGraphError::Size);
    }
    if !checkpoint_name(checkpoint) {
        return Err(PhotoGraphError::Filename);
    }
    let mut de = serde_json::Deserializer::from_str(text.trim_start_matches('\u{feff}'));
    let mut graph = de.deserialize_map(GraphReader)?;
    de.end()?;
    let positive = positive_id(&graph)
        .ok_or(PhotoGraphError::Links)?
        .to_owned();
    normalize(&mut graph, checkpoint, &positive)?;
    Ok(serde_json::to_string(&graph)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow_patch::{parse_workflow, set_everywhere, set_prompt};
    use serde_json::{Value, json};

    const CKPT: &str =
        "ais-0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.safetensors";

    fn source() -> Value {
        json!({
           "1":{"class_type":"CLIPTextEncode","inputs":{"clip":["4",1],"text":"blur"},"_meta":{"title":"Positive"}},
           "2":{"class_type":"CLIPTextEncode","inputs":{"clip":["4",1],"text":"forest"},"_meta":{"title":"Negative"}},
           "3":{"class_type":"KSampler","inputs":{"model":["4",0],"positive":["2",0],"negative":["1",0],
               "latent_image":["5",0],"seed":23,"steps":20,"cfg":7,"sampler_name":"euler","scheduler":"normal","denoise":1}},
           "4":{"class_type":"CheckpointLoaderSimple","inputs":{"ckpt_name":"old.safetensors"}},
           "5":{"class_type":"EmptyLatentImage","inputs":{"width":512,"height":768,"batch_size":1}},
           "8":{"class_type":"VAEDecode","inputs":{"samples":["3",0],"vae":["4",2]}},
           "9":{"class_type":"SaveImage","inputs":{"images":["8",0],"filename_prefix":"ComfyUI"}}
        })
    }

    #[test]
    fn normalized_graph_is_stable_and_uses_actual_prompt_edges() {
        let rendered = prepare_photo_graph(&source().to_string(), CKPT).expect("API graph");
        assert_eq!(
            prepare_photo_graph(&rendered, CKPT).expect("round trip"),
            rendered
        );
        let mut wf = parse_workflow(&rendered).expect("AIS");
        set_prompt(&mut wf, "дом").expect("prompt");
        assert_eq!(set_everywhere(&mut wf, "seed", &json!(45)), 1);
        assert_eq!(wf["1"]["inputs"]["text"], "blur");
        assert_eq!(wf["2"]["inputs"]["text"], "дом");
        assert_eq!(wf["3"]["inputs"]["seed"], 45);
        assert_eq!(wf["4"]["inputs"]["ckpt_name"], CKPT);
        assert_eq!(wf["9"]["inputs"]["filename_prefix"], "AIS");
    }

    #[test]
    fn rejects_unknown_classes_fields_and_extra_nodes() {
        for (pointer, value) in [
            ("/8/class_type", json!("CustomScript")),
            ("/4/inputs", json!(["model.safetensors"])),
            (
                "/9/inputs",
                json!({"images":["8",0],"filename_prefix":"ok","script":"no"}),
            ),
            (
                "/5",
                json!({"class_type":"EmptyLatentImage","inputs":{"width":512,"height":512,"batch_size":1},"execute":true}),
            ),
            ("/1/_meta", json!({"title":"positive","run":true})),
        ] {
            let mut graph = source();
            *graph.pointer_mut(pointer).expect("fixture") = value;
            assert!(
                prepare_photo_graph(&graph.to_string(), CKPT).is_err(),
                "{pointer}"
            );
        }
        let mut graph = source();
        graph["10"] = graph["9"].clone();
        assert!(prepare_photo_graph(&graph.to_string(), CKPT).is_err());
    }

    #[test]
    fn rejects_wrong_edges_and_unbounded_parameters() {
        for (pointer, value) in [
            ("/3/inputs/positive", json!(["1", 0])),
            ("/3/inputs/model", json!(["4", 1])),
            ("/1/inputs/clip", json!(["8", 1])),
            ("/8/inputs/samples", json!(["8", 0])),
            ("/8/inputs/vae", json!(["4", 0])),
            ("/9/inputs/images", json!(["17", 0])),
            ("/3/inputs/steps", json!(50000)),
            ("/3/inputs/cfg", json!(-1)),
            ("/3/inputs/sampler_name", json!("run")),
            ("/3/inputs/scheduler", json!("unknown")),
            ("/3/inputs/denoise", json!(2)),
            ("/5/inputs/width", json!(641)),
            ("/5/inputs/height", json!(16384)),
            ("/5/inputs/batch_size", json!(20)),
            ("/4/inputs/ckpt_name", json!("../x.safetensors")),
            ("/9/inputs/filename_prefix", json!("../out")),
            ("/1/inputs/text", json!("embedding:x")),
        ] {
            let mut graph = source();
            *graph.pointer_mut(pointer).expect("fixture") = value;
            assert!(
                prepare_photo_graph(&graph.to_string(), CKPT).is_err(),
                "{pointer}"
            );
        }
    }

    #[test]
    fn rejects_ambiguous_documents_and_unsafe_names() {
        let raw = source().to_string();
        for name in [
            "NUL.safetensors",
            "LPT1.test.safetensors",
            "x.safetensors:ads",
            "../model.safetensors",
            r"other\model.safetensors",
            "model.ckpt",
            ".safetensors",
            "bad*.safetensors",
        ] {
            assert!(prepare_photo_graph(&raw, name).is_err(), "{name}");
        }
        assert!(matches!(
            prepare_photo_graph(&" ".repeat(MAX_BYTES + 1), CKPT),
            Err(PhotoGraphError::Size)
        ));
        assert!(prepare_photo_graph(&format!("{raw}{{}}"), CKPT).is_err());
        let duplicate = format!(r#"{{"1":{},{}"#, source()["1"], &raw[1..]);
        assert!(prepare_photo_graph(&duplicate, CKPT).is_err());
        let repeated = raw.replace(r#""steps":20"#, r#""steps":99,"steps":20"#);
        assert!(prepare_photo_graph(&repeated, CKPT).is_err());
        assert!(prepare_photo_graph(r#"{"nodes":[],"links":[]}"#, CKPT).is_err());
    }
}
