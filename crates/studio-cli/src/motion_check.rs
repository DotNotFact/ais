//! Validate an offline Drama 3 installation without opening a service or copying audio.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;

fn file(root: &Path, rel: &str) -> Result<u64> {
    let path = root
        .join(rel)
        .canonicalize()
        .with_context(|| format!("Нет файла {rel}"))?;
    ensure!(path.starts_with(root), "Ссылка за пределы AiRoot");
    let info = path.metadata()?;
    ensure!(info.is_file() && info.len() > 0, "Пустой файл {rel}");
    Ok(info.len())
}

fn model_name<'a>(graph: &'a Value, node: &str, key: &str) -> Result<&'a str> {
    let name = graph[node]["inputs"][key]
        .as_str()
        .context("Нет имени модели")?;
    ensure!(
        name.ends_with(".safetensors")
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
        "Недопустимое имя файла"
    );
    Ok(name)
}

fn inspect(root: &Path) -> Result<Value> {
    let root = root.canonicalize()?;
    let graph_file = "tools/workflows/drama3_clone_api.json";
    ensure!(file(&root, graph_file)? < 1_048_576, "Слишком большой граф");
    let source = std::fs::read_to_string(root.join(graph_file))?;
    let g: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))?;
    for (node, kind) in [
        ("2", "Drama3Loader"),
        ("3", "Drama3CodecLoader"),
        ("4", "LoadAudio"),
        ("5", "Drama3EncodeVoice"),
        ("6", "Drama3Generate"),
        ("7", "Drama3Decode"),
        ("8", "SaveAudio"),
    ] {
        ensure!(g[node]["class_type"] == kind, "Ожидается узел {kind}");
    }
    for (node, slot, from) in [
        ("5", "codec", "3"),
        ("5", "audio", "4"),
        ("6", "model", "2"),
        ("6", "voices.voice0", "5"),
        ("7", "codec", "3"),
        ("7", "codes", "6"),
        ("8", "audio", "7"),
    ] {
        ensure!(
            g[node]["inputs"][slot] == json!([from, 0]),
            "Разрыв графа в {node}.{slot}"
        );
    }
    let base = "ComfyUI-Drama3/ComfyUI";
    for part in [
        "ComfyUI-Drama3/python_embeded/python.exe",
        "ComfyUI-Drama3/ComfyUI/main.py",
        "ComfyUI-Drama3/ComfyUI/custom_nodes/ComfyUI-Drama3/__init__.py",
    ] {
        file(&root, part)?;
    }
    let weights = model_name(&g, "2", "model_name")?;
    let codec = model_name(&g, "3", "codec_name")?;
    let model_bytes = file(&root, &format!("{base}/models/diffusion_models/{weights}"))?;
    let codec_bytes = file(&root, &format!("{base}/models/vae/{codec}"))?;
    Ok(
        json!({"engine":"Drama3","graph":"connected","model_bytes":model_bytes,
              "codec_bytes":codec_bytes,"inference_tested":false,"queued":false,
              "film_supported":false,"requires":["authorized_voice_sample","transcript","owner_start"]}),
    )
}

pub fn run(settings_path: &Path) -> ExitCode {
    let settings = studio_core::Settings::load(settings_path);
    if settings.load_warning().is_some() {
        eprintln!("ERROR Проверьте конфигурацию AIS");
        return ExitCode::FAILURE;
    }
    match inspect(Path::new(&settings.ai_root)) {
        Ok(info) => {
            println!("{info}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ERROR {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_model_path_escape() {
        for name in [
            "../bad.safetensors",
            "path/file.safetensors",
            "bad.bin",
            "C:\\bad.safetensors",
        ] {
            let g = json!({"2":{"inputs":{"model_name":name}}});
            assert!(model_name(&g, "2", "model_name").is_err());
        }
    }
}
