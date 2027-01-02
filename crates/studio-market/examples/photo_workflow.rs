use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{self, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use studio_core::{Recipe, Workflow, load_recipes, parse_workflow};

// Subset of the pinned schema used by the two kit recipes. See docs/KIT-PLAN.md.
const COMFY_COMMIT: &str = "73c9bad4d21e7addbe1d13bc92eee0f1431b017d";
const SCHEMA: &str = include_str!("photo_workflow_schema.json");
const RECIPES: &str = include_str!("../../studio-core/tests/data/recipes.json");
const WEIGHTS: [(&str, &str, &str); 3] = [
    ("UNETLoader", "unet_name", "diffusion_models"),
    ("CLIPLoader", "clip_name", "text_encoders"),
    ("VAELoader", "vae_name", "vae"),
];
const REQUIRED_CLASSES: &[&str] = &[
    "SaveImage",
    "KSamplerSelect",
    "SamplerCustomAdvanced",
    "VAEDecode",
    "EmptyFlux2LatentImage",
    "RandomNoise",
    "CFGGuider",
    "ConditioningZeroOut",
    "CLIPTextEncode",
    "Flux2Scheduler",
];
const EDIT_CLASSES: &[&str] = &[
    "LoadImage",
    "VAEEncode",
    "ReferenceLatent",
    "ImageScaleToTotalPixels",
    "GetImageSize",
];

#[derive(Deserialize)]
#[serde(untagged)]
enum InputKind {
    Type(String),
    Choices(Vec<String>),
}

impl InputKind {
    fn accepts_literal(&self, value: &Value) -> bool {
        match self {
            Self::Choices(choices) => value
                .as_str()
                .is_some_and(|s| choices.iter().any(|c| c == s)),
            Self::Type(kind) => match kind.as_str() {
                // Weight literals are checked against the recipe separately.
                "STRING" | "WEIGHT" => value.is_string(),
                "INPUT_IMAGE" => value.as_str().is_some_and(|s| !s.trim().is_empty()),
                "OUTPUT_PREFIX" => value.as_str().is_some_and(safe_output_prefix),
                "INT" => value.as_i64().is_some(),
                "UINT" => value.as_u64().is_some(),
                "FLOAT" => value.is_number(),
                _ => false,
            },
        }
    }

    fn accepts_output(&self, output: &str) -> bool {
        matches!(self, Self::Type(kind) if kind == output)
    }
}

fn safe_output_prefix(prefix: &str) -> bool {
    !prefix.contains([':', '\0'])
        && prefix
            .split(['/', '\\'])
            .all(|part| !part.trim_matches([' ', '.']).is_empty())
}

#[derive(Deserialize)]
struct NodeSchema {
    required: BTreeMap<String, InputKind>,
    #[serde(default)]
    optional: BTreeMap<String, InputKind>,
    output: Vec<String>,
}

#[derive(Serialize, Default)]
struct Report<'a> {
    recipe: &'a str,
    comfy_source_commit: &'static str,
    nodes: usize,
    links: usize,
    class_types: BTreeSet<&'a str>,
    weights: BTreeSet<&'a str>,
    unsupported_classes: BTreeSet<&'a str>,
    missing_classes: Vec<&'static str>,
    missing_weight_loaders: Vec<&'static str>,
    invalid_weight_loaders: Vec<&'static str>,
    invalid_inputs: Vec<String>,
    invalid_links: Vec<String>,
    invalid_edit_outputs: Vec<&'a str>,
    disconnected_nodes: Vec<&'a str>,
    cycle: bool,
    missing_model_files: Option<Vec<&'a str>>,
    runtime_inputs: Vec<&'static str>,
}

impl Report<'_> {
    fn has_blockers(&self) -> bool {
        !self.unsupported_classes.is_empty()
            || !self.missing_classes.is_empty()
            || !self.missing_weight_loaders.is_empty()
            || !self.invalid_weight_loaders.is_empty()
            || !self.invalid_inputs.is_empty()
            || !self.invalid_links.is_empty()
            || !self.invalid_edit_outputs.is_empty()
            || !self.disconnected_nodes.is_empty()
            || self.cycle
            || self
                .missing_model_files
                .as_ref()
                .is_some_and(|files| !files.is_empty())
    }
}

fn node_class(node: &Value) -> Option<&str> {
    node.get("class_type")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

fn linked_class<'a>(
    graph: &'a Workflow,
    node: &Value,
    input: &str,
    expected_class: &str,
) -> Option<&'a Value> {
    let [source, _slot] = node.get("inputs")?.get(input)?.as_array()?.as_slice() else {
        return None;
    };
    let source_node = graph.get(source.as_str()?)?;
    (node_class(source_node)? == expected_class).then_some(source_node)
}

fn edit_reference_for_output(graph: &Workflow, save: &Value) -> Option<()> {
    let decoded = linked_class(graph, save, "images", "VAEDecode")?;
    let sampler = linked_class(graph, decoded, "samples", "SamplerCustomAdvanced")?;
    let guider = linked_class(graph, sampler, "guider", "CFGGuider")?;
    let positive = linked_class(graph, guider, "positive", "ReferenceLatent")?;
    let latent = linked_class(graph, positive, "latent", "VAEEncode")?;
    let scaled = linked_class(graph, latent, "pixels", "ImageScaleToTotalPixels")?;
    linked_class(graph, scaled, "image", "LoadImage")?;
    Some(())
}

fn inspect_inputs<'a>(
    graph: &'a Workflow,
    schema: &BTreeMap<String, NodeSchema>,
    report: &mut Report<'a>,
) -> BTreeMap<&'a str, Vec<&'a str>> {
    let mut dependencies = BTreeMap::new();
    for (id, node) in graph {
        let sources = dependencies.entry(id.as_str()).or_insert_with(Vec::new);
        let Some(class) = node_class(node) else {
            report.invalid_inputs.push(format!("{id}: class_type"));
            continue;
        };
        report.class_types.insert(class);
        let Some(spec) = schema.get(class) else {
            report.unsupported_classes.insert(class);
            continue;
        };
        let Some(inputs) = node.get("inputs").and_then(Value::as_object) else {
            report.invalid_inputs.push(format!("{id}: inputs"));
            continue;
        };
        for field in spec
            .required
            .keys()
            .filter(|field| !inputs.contains_key(*field))
        {
            report.invalid_inputs.push(format!("{id}.{field}: missing"));
        }
        for (field, value) in inputs {
            let Some(kind) = spec
                .required
                .get(field)
                .or_else(|| spec.optional.get(field))
            else {
                report
                    .invalid_inputs
                    .push(format!("{id}.{field}: unsupported"));
                continue;
            };
            if let Some(pair) = value.as_array() {
                let [source, slot] = pair.as_slice() else {
                    report
                        .invalid_links
                        .push(format!("{id}.{field}: expected [node, slot]"));
                    continue;
                };
                let output = source.as_str().and_then(|source| {
                    let source_id = graph.get_key_value(source)?.0.as_str();
                    sources.push(source_id);
                    let class = node_class(graph.get(source)?)?;
                    let slot = usize::try_from(slot.as_u64()?).ok()?;
                    schema.get(class)?.output.get(slot)
                });
                if output.is_some_and(|output| kind.accepts_output(output)) {
                    report.links += 1;
                } else {
                    report
                        .invalid_links
                        .push(format!("{id}.{field}: source, slot or type mismatch"));
                }
            } else if !kind.accepts_literal(value) {
                report
                    .invalid_inputs
                    .push(format!("{id}.{field}: invalid literal"));
            }
        }
    }
    dependencies
}

fn inspect_topology<'a>(
    graph: &'a Workflow,
    dependencies: &BTreeMap<&'a str, Vec<&'a str>>,
    report: &mut Report<'a>,
) {
    let mut incoming = BTreeMap::new();
    let mut consumers = BTreeMap::<_, Vec<_>>::new();
    for (&id, sources) in dependencies {
        incoming.insert(id, sources.len());
        for &source in sources {
            consumers.entry(source).or_default().push(id);
        }
    }
    let mut ready: VecDeque<_> = incoming
        .iter()
        .filter_map(|(&id, &n)| (n == 0).then_some(id))
        .collect();
    let mut visited = 0;
    while let Some(id) = ready.pop_front() {
        visited += 1;
        for consumer in consumers.get(id).into_iter().flatten() {
            if let Some(n) = incoming.get_mut(consumer) {
                *n -= 1;
                if *n == 0 {
                    ready.push_back(*consumer);
                }
            }
        }
    }
    report.cycle = visited != graph.len();

    let mut pending = Vec::new();
    for (id, node) in graph {
        if node_class(node) == Some("SaveImage") {
            pending.push(id.as_str());
        }
    }
    let mut reachable = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if reachable.insert(id) {
            pending.extend(dependencies.get(id).into_iter().flatten().copied());
        }
    }
    report.disconnected_nodes = dependencies
        .keys()
        .copied()
        .filter(|id| !reachable.contains(id))
        .collect();
}

fn inspect_weights<'a>(
    graph: &Workflow,
    recipe: &'a Recipe,
    report: &mut Report<'a>,
) -> Result<(), String> {
    for (class, field, directory) in WEIGHTS {
        let prefix = format!("{directory}/");
        let mut files = recipe.uses.iter().filter_map(|asset| {
            let relative = asset.file.as_deref()?;
            let name = relative.strip_prefix(&prefix)?;
            (name.ends_with(".safetensors") && !name.contains(['/', '\\', ':']))
                .then_some((relative, name))
        });
        let (relative, filename) = files
            .next()
            .ok_or_else(|| format!("В рецепте отсутствует вес в {directory}"))?;
        if files.next().is_some() {
            return Err(format!("В рецепте несколько весов в {directory}"));
        }
        let mut loaders = graph
            .values()
            .filter(|node| node_class(node) == Some(class));
        match loaders.next() {
            None => report.missing_weight_loaders.push(class),
            Some(node)
                if loaders.next().is_none()
                    && node
                        .get("inputs")
                        .and_then(|inputs| inputs.get(field))
                        .and_then(Value::as_str)
                        == Some(filename) =>
            {
                report.weights.insert(relative);
            }
            Some(_) => report.invalid_weight_loaders.push(class),
        }
    }
    Ok(())
}

fn inspect<'a>(
    graph: &'a Workflow,
    schema: &BTreeMap<String, NodeSchema>,
    recipe: &'a Recipe,
    models: Option<&Path>,
) -> Result<Report<'a>, String> {
    let mut report = Report {
        recipe: &recipe.key,
        comfy_source_commit: COMFY_COMMIT,
        nodes: graph.len(),
        ..Report::default()
    };
    let dependencies = inspect_inputs(graph, schema, &mut report);
    inspect_topology(graph, &dependencies, &mut report);
    inspect_weights(graph, recipe, &mut report)?;
    let mut required = REQUIRED_CLASSES.to_vec();
    if recipe.key == "photo-edit" {
        required.extend(EDIT_CLASSES);
        report.runtime_inputs.push("reference_image");
        // AIS patches the first LoadImage. The kit has one reference image.
        let image_loaders = graph
            .values()
            .filter(|node| node_class(node) == Some("LoadImage"))
            .count();
        if image_loaders > 1 {
            report
                .invalid_inputs
                .push("LoadImage: expected one reference loader for photo-edit".to_owned());
        }
        report.invalid_edit_outputs = graph
            .iter()
            .filter_map(|(id, node)| {
                (node_class(node) == Some("SaveImage")
                    && edit_reference_for_output(graph, node).is_none())
                .then_some(id.as_str())
            })
            .collect();
    } else {
        for class in EDIT_CLASSES {
            if report.class_types.contains(class) {
                report
                    .invalid_inputs
                    .push(format!("{class}: expected photo-edit"));
            }
        }
    }
    report.missing_classes = required
        .into_iter()
        .filter(|class| !report.class_types.contains(class))
        .collect();
    report.missing_model_files = models.map(|root| {
        report
            .weights
            .iter()
            .copied()
            .filter(|path| !root.join(path).is_file())
            .collect()
    });
    Ok(report)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let usage =
        "Укажите photo или photo-edit, путь к API JSON или '-' и необязательный каталог models.";
    let key = args.next().ok_or(usage)?;
    let input = args.next().ok_or(usage)?;
    let models = args.next();
    if !matches!(key.to_str(), Some("photo" | "photo-edit")) || args.next().is_some() {
        return Err(usage.into());
    }
    let mut text = String::new();
    if input == "-" {
        io::stdin().read_to_string(&mut text)?;
    } else {
        text = std::fs::read_to_string(input)?;
    }
    let graph = parse_workflow(text.strip_prefix('\u{feff}').unwrap_or(&text))?;
    let schema = serde_json::from_str(SCHEMA)?;
    let loaded = load_recipes(RECIPES);
    if !loaded.broken.is_empty() {
        return Err("Не удалось прочитать встроенные тестовые рецепты.".into());
    }
    let mut recipes = loaded.recipes.iter().filter(|r| key == r.key.as_str());
    let recipe = recipes.next().ok_or("Рецепт отсутствует.")?;
    if recipes.next().is_some() {
        return Err("Ключ рецепта повторяется.".into());
    }
    let report = inspect(&graph, &schema, recipe, models.as_deref().map(Path::new))?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.has_blockers() {
        std::process::exit(2);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> BTreeMap<String, NodeSchema> {
        serde_json::from_str(SCHEMA).unwrap()
    }

    fn recipe(key: &str) -> Recipe {
        load_recipes(RECIPES)
            .recipes
            .into_iter()
            .find(|r| r.key == key)
            .unwrap()
    }

    fn synthetic_photo() -> Workflow {
        json!({
            "model": {"class_type": "UNETLoader", "inputs": {"unet_name": "flux-2-klein-4b.safetensors", "weight_dtype": "default"}},
            "clip": {"class_type": "CLIPLoader", "inputs": {"clip_name": "qwen_3_4b.safetensors", "type": "flux2"}},
            "vae": {"class_type": "VAELoader", "inputs": {"vae_name": "flux2-vae.safetensors"}},
            "text": {"class_type": "CLIPTextEncode", "inputs": {"clip": ["clip", 0], "text": "a blue cube"}},
            "zero": {"class_type": "ConditioningZeroOut", "inputs": {"conditioning": ["text", 0]}},
            "guide": {"class_type": "CFGGuider", "inputs": {"model": ["model", 0], "positive": ["text", 0], "negative": ["zero", 0], "cfg": 1}},
            "sampler": {"class_type": "KSamplerSelect", "inputs": {"sampler_name": "euler"}},
            "schedule": {"class_type": "Flux2Scheduler", "inputs": {"width": 256, "height": 256, "steps": 4}},
            "noise": {"class_type": "RandomNoise", "inputs": {"noise_seed": 1}},
            "latent": {"class_type": "EmptyFlux2LatentImage", "inputs": {"width": 256, "height": 256, "batch_size": 1}},
            "sample": {"class_type": "SamplerCustomAdvanced", "inputs": {"noise": ["noise", 0], "guider": ["guide", 0], "sampler": ["sampler", 0], "sigmas": ["schedule", 0], "latent_image": ["latent", 0]}},
            "decode": {"class_type": "VAEDecode", "inputs": {"vae": ["vae", 0], "samples": ["sample", 1]}},
            "save": {"class_type": "SaveImage", "inputs": {"filename_prefix": "test", "images": ["decode", 0]}}
        }).as_object().unwrap().clone()
    }

    fn synthetic_edit() -> Workflow {
        let mut graph = synthetic_photo();
        let edit_nodes = json!({
            "image": {"class_type": "LoadImage", "inputs": {"image": "cube.png"}},
            "scaled": {"class_type": "ImageScaleToTotalPixels", "inputs": {"image": ["image", 0], "upscale_method": "nearest-exact", "megapixels": 1, "resolution_steps": 1}},
            "dimensions": {"class_type": "GetImageSize", "inputs": {"image": ["scaled", 0]}},
            "encoded": {"class_type": "VAEEncode", "inputs": {"pixels": ["scaled", 0], "vae": ["vae", 0]}},
            "positive": {"class_type": "ReferenceLatent", "inputs": {"conditioning": ["text", 0], "latent": ["encoded", 0]}},
            "negative": {"class_type": "ReferenceLatent", "inputs": {"conditioning": ["zero", 0], "latent": ["encoded", 0]}}
        });
        graph.extend(edit_nodes.as_object().unwrap().clone());
        graph["latent"]["inputs"]["width"] = json!(["dimensions", 0]);
        graph["latent"]["inputs"]["height"] = json!(["dimensions", 1]);
        graph["guide"]["inputs"]["positive"] = json!(["positive", 0]);
        graph["guide"]["inputs"]["negative"] = json!(["negative", 0]);
        graph
    }

    #[test]
    fn rejects_reference_image_used_only_by_negative_conditioning() {
        let mut graph = synthetic_edit();
        let schema = schema();
        let recipe = recipe("photo-edit");
        let report = inspect(&graph, &schema, &recipe, None).unwrap();
        assert!(!report.has_blockers());
        graph["positive"]["inputs"]["latent"] = json!(["latent", 0]);
        let report = inspect(&graph, &schema, &recipe, None).unwrap();
        assert!(report.has_blockers());
        assert_eq!(report.invalid_links, [] as [String; 0]);
        assert_eq!(report.disconnected_nodes, [] as [&str; 0]);
        assert_eq!(report.invalid_edit_outputs, ["save"]);
    }

    #[test]
    fn rejects_a_second_reference_loader_even_when_both_are_connected() {
        let mut graph = synthetic_edit();
        let earlier_loader = json!({"class_type": "LoadImage", "inputs": {"image": "earlier.png"}});
        graph = std::iter::once(("earlier".to_owned(), earlier_loader))
            .chain(graph)
            .collect();
        // The size branch uses the first loader, but the edit itself uses the second.
        graph["dimensions"]["inputs"]["image"] = json!(["earlier", 0]);
        let schema = schema();
        let recipe = recipe("photo-edit");
        let report = inspect(&graph, &schema, &recipe, None).unwrap();
        assert!(report.has_blockers());
        assert_eq!(report.invalid_edit_outputs, [] as [&str; 0]);
        assert_eq!(report.invalid_links, [] as [String; 0]);
        assert_eq!(report.disconnected_nodes, [] as [&str; 0]);
        assert_eq!(
            report.invalid_inputs,
            ["LoadImage: expected one reference loader for photo-edit"]
        );
    }

    #[test]
    fn rejects_output_prefixes_that_can_escape_the_output_directory() {
        let mut graph = synthetic_photo();
        let schema = schema();
        let recipe = recipe("photo");
        graph["save"]["inputs"]["filename_prefix"] = json!("photos/test");
        assert!(
            !inspect(&graph, &schema, &recipe, None)
                .unwrap()
                .has_blockers()
        );
        for prefix in [
            "../outside",
            "photos\\..\\outside",
            "/outside",
            "C:outside",
            "\\outside",
        ] {
            graph["save"]["inputs"]["filename_prefix"] = json!(prefix);
            let report = inspect(&graph, &schema, &recipe, None).unwrap();
            assert!(report.has_blockers(), "{prefix}");
            assert_eq!(
                report.invalid_inputs,
                ["save.filename_prefix: invalid literal"]
            );
        }
    }

    #[test]
    fn recipe_weights_and_engine_match_the_builtin_kit() {
        let schema = schema();
        let catalog = studio_market::load_catalog(include_str!("../data/catalog.json")).unwrap();
        let kit = catalog
            .kits
            .iter()
            .find(|kit| kit.id == "ais.photo.flux2-klein")
            .unwrap();
        let engine = kit
            .components
            .iter()
            .find(|component| component.id == "engine.comfyui")
            .unwrap();
        assert_eq!(engine.version.get().map(String::as_str), Some("0.37.0"));

        for key in ["photo", "photo-edit"] {
            let recipe = recipe(key);
            let graph = synthetic_photo();
            let report = inspect(&graph, &schema, &recipe, None).unwrap();
            assert_eq!(report.weights.len(), 3);
            let model_sources: BTreeSet<_> = kit
                .components
                .iter()
                .filter_map(|component| {
                    component
                        .source
                        .get()?
                        .split_once("/split_files/")
                        .map(|(_, path)| path)
                })
                .collect();
            assert_eq!(report.weights, model_sources);
            if key == "photo" {
                assert!(!report.has_blockers());
                assert_eq!(report.links, 13);
            } else {
                assert!(report.has_blockers());
                assert_eq!(report.runtime_inputs, ["reference_image"]);
                assert_eq!(report.missing_classes, EDIT_CLASSES);
            }
        }
    }

    #[test]
    fn missing_and_mismatched_weights_are_reported_separately() {
        let mut graph = synthetic_photo();
        let schema = schema();
        let recipe = recipe("photo");
        graph["clip"]["inputs"]["clip_name"] = json!("QWEN_3_4B.safetensors");
        graph.swap_remove("vae");
        let report = inspect(&graph, &schema, &recipe, Some(Path::new(file!()))).unwrap();
        assert!(report.has_blockers());
        assert_eq!(report.invalid_weight_loaders, ["CLIPLoader"]);
        assert_eq!(report.missing_weight_loaders, ["VAELoader"]);
        assert_eq!(
            report.missing_model_files,
            Some(vec!["diffusion_models/flux-2-klein-4b.safetensors"])
        );
        assert_eq!(
            report.invalid_links,
            ["decode.vae: source, slot or type mismatch"]
        );
    }

    #[test]
    fn rejects_bad_link_shapes_slots_types_and_cycles() {
        let mut graph = synthetic_photo();
        let schema = schema();
        let recipe = recipe("photo");
        graph["decode"]["inputs"]["samples"] = json!(["sample", 2]);
        graph["save"]["inputs"]["images"] = json!(["text", 0]);
        graph["zero"]["inputs"]["conditioning"] = json!(["zero", 0]);
        graph["sample"]["inputs"]["noise"] = json!(["noise"]);
        graph.insert(
            "unknown".to_owned(),
            json!({"class_type": "CustomNode", "inputs": {}}),
        );
        let report = inspect(&graph, &schema, &recipe, None).unwrap();
        assert!(report.has_blockers());
        assert!(report.cycle);
        assert_eq!(report.invalid_links.len(), 3);
        assert!(report.disconnected_nodes.contains(&"unknown"));
        assert_eq!(report.unsupported_classes, BTreeSet::from(["CustomNode"]));
    }
}
