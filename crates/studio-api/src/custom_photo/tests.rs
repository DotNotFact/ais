use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

struct Env {
    root: PathBuf,
    s: Settings,
    m: PathBuf,
    w: PathBuf,
}
impl Env {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "ais-фото-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let mut s = Settings::load(&root.join("settings.json"));
        s.bind_root(&root).unwrap();
        let m = root.join("мой файл.safetensors");
        let w = root.join("граф.json");
        fs::write(&w, DEFAULT_GRAPH).unwrap();
        let mut header = serde_json::json!({});
        let mut offset = 0usize;
        for (key, shape) in [
            (
                "model.diffusion_model.input_blocks.0.0.weight",
                vec![320, 4, 3, 3],
            ),
            ("model.diffusion_model.out.2.weight", vec![4, 320, 3, 3]),
            (
                "first_stage_model.decoder.conv_in.weight",
                vec![512, 4, 3, 3],
            ),
            (
                "first_stage_model.decoder.conv_out.weight",
                vec![3, 128, 3, 3],
            ),
            (
                "cond_stage_model.transformer.text_model.final_layer_norm.weight",
                vec![768],
            ),
        ] {
            let end = offset + shape.iter().product::<usize>() * 2;
            header[key] =
                serde_json::json!({"dtype":"F16","shape":shape,"data_offsets":[offset,end]});
            offset = end;
        }
        let mut bytes = header.to_string().into_bytes();
        bytes.resize(bytes.len().next_multiple_of(8), b' ');
        let mut file = (bytes.len() as u64).to_le_bytes().to_vec();
        file.extend(bytes);
        file.resize(file.len() + offset, 0);
        fs::write(&m, file).unwrap();
        Self { root, s, m, w }
    }
    fn install(&self) -> String {
        select(&self.s, Some(&self.m), None, Some("MIT"), true)
            .unwrap()
            .key
    }
}
impl Drop for Env {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn preview_then_model_and_graph_independently_with_rollback() {
    let e = Env::new();
    let before = fs::read(&e.m).unwrap();
    let preview = select(&e.s, Some(&e.m), Some(&e.w), Some("MIT"), false).unwrap();
    assert!(!e.s.comfy_root().exists());
    assert!(!e.s.data_dir().join("custom-photo").exists());
    let first = e.install();
    assert_eq!(first, preview.key);
    assert_eq!(first, e.install());
    assert!(rollback(&e.s).is_err());
    let mut wf: serde_json::Value = serde_json::from_str(DEFAULT_GRAPH).unwrap();
    wf["3"]["inputs"]["steps"] = 22.into();
    fs::write(&e.w, wf.to_string()).unwrap();
    let second = select(&e.s, None, Some(&e.w), None, true).unwrap().key;
    assert_ne!(first, second);
    let s = Settings::load(&e.root.join("settings.json"));
    let facade = crate::read::open_app(&e.root.join("settings.json"));
    assert!(facade.recipes().iter().any(|r| r.key == second));
    let payload = serde_json::json!({"recipe":first,"text":"Дерево","topic":"Фото"});
    let old = facade.restore(&payload).unwrap();
    assert_eq!(old.recipe.key, first);
    assert_eq!(rollback(&s).unwrap().key, first);
    assert_eq!(status(&s).unwrap().key, first);
    assert_eq!(before, fs::read(&e.m).unwrap());
    assert_eq!(fs::read_to_string(e.w.as_path()).unwrap(), wf.to_string());
}

#[test]
fn failures_preserve_pair_and_refuse_changed_bytes() {
    let e = Env::new();
    let key = e.install();
    fs::write(&e.w, DEFAULT_GRAPH.replace("KSampler", "RunScript")).unwrap();
    assert!(select(&e.s, None, Some(&e.w), None, true).is_err());
    assert_eq!(status(&e.s).unwrap().key, key);
    let path = checkpoints(&e.s).join(status(&e.s).unwrap().checkpoint);
    let mut bytes = fs::read(&path).unwrap();
    *bytes.last_mut().unwrap() = 1;
    fs::write(&path, &bytes).unwrap();
    assert!(select(&e.s, Some(&e.m), None, Some("MIT"), true).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(verified_graph(&e.s, &key).is_err());
}

#[test]
fn rejects_bad_model_and_missing_rights_before_writing() {
    let e = Env::new();
    assert!(select(&e.s, Some(&e.m), None, None, true).is_err());
    assert!(select(&e.s, Some(&e.m), None, Some("unknown"), true).is_err());
    for data in [
        vec![0; 4],
        u64::MAX.to_le_bytes().to_vec(),
        fs::read(&e.m).unwrap()[..20].to_vec(),
    ] {
        fs::write(&e.m, data).unwrap();
        assert!(select(&e.s, Some(&e.m), None, Some("MIT"), true).is_err());
    }
    assert!(!e.s.comfy_dir().exists());
}

#[test]
fn invalid_offsets_and_lora_cannot_pass_as_a_checkpoint() {
    let mut header = serde_json::json!({});
    for (i, key) in [
        "model.diffusion_model.a",
        "first_stage_model.b",
        "cond_stage_model.c",
    ]
    .into_iter()
    .enumerate()
    {
        header[key] = serde_json::json!({"dtype":"F32","shape":[1],"data_offsets":[4*i,4*i+4]});
    }
    assert!(checkpoint::validate_header(&header, 12).is_err());
    assert!(checkpoint::validate_header(&header, 13).is_err());
    for (k, v) in [
        ("shape", serde_json::json!([u64::MAX, 8])),
        ("dtype", serde_json::json!("XX")),
        ("data_offsets", serde_json::json!([3, 7])),
        ("data_offsets", serde_json::json!([5, 9])),
    ] {
        let mut copy = header.clone();
        copy["first_stage_model.b"][k] = v;
        assert!(checkpoint::validate_header(&copy, 12).is_err());
    }
    let lora = serde_json::json!({"lora_unet_a":header["model.diffusion_model.a"]});
    assert!(checkpoint::validate_header(&lora, 4).is_err());
}

#[test]
fn stale_preview_cannot_replace_another_choice_or_import_changed_files() {
    let e = Env::new();
    let check = || select(&e.s, Some(&e.m), Some(&e.w), Some("MIT"), false).unwrap();
    let apply = |id: &str| apply_checked(&e.s, Some(&e.m), Some(&e.w), Some("MIT"), id);
    let initial = check();
    let changed = DEFAULT_GRAPH.replace("\"steps\": 20", "\"steps\": 30");
    assert_ne!(changed, DEFAULT_GRAPH);
    fs::write(&e.w, changed).unwrap();
    assert!(apply(&initial.preview_id).is_err());
    assert!(!base(&e.s).exists());
    let pending = check();
    let before = fs::read(&e.m).unwrap();
    let mut other = before.clone();
    *other.last_mut().unwrap() = 5;
    fs::write(&e.m, other).unwrap();
    assert!(apply(&pending.preview_id).is_err());
    fs::write(&e.m, before).unwrap();
    let first = e.install();
    assert!(apply(&pending.preview_id).is_err());
    assert_eq!(status(&e.s).unwrap().key, first);
    let confirmed = check();
    assert_eq!(apply(&confirmed.preview_id).unwrap().key, confirmed.key);
}

#[test]
fn legacy_key_is_not_a_managed_pair() {
    let r = Recipe {
        key: "custom-photo-studio".into(),
        workflow: Some("workflow.json".into()),
        ..Recipe::default()
    };
    assert!(!managed(&r));
}

#[test]
fn damaged_previous_pair_cannot_replace_current() {
    let e = Env::new();
    let first = e.install();
    let path = checkpoints(&e.s).join(status(&e.s).unwrap().checkpoint);
    let mut bytes = fs::read(&e.m).unwrap();
    *bytes.last_mut().unwrap() = 3;
    fs::write(&e.m, bytes).unwrap();
    let next = e.install();
    assert_ne!(first, next);
    fs::write(path, "damaged").unwrap();
    assert!(rollback(&e.s).is_err());
    assert_eq!(status(&e.s).unwrap().key, next);
}

#[test]
fn sdxl_requires_the_exact_digest_and_does_not_grant_commercial_use() {
    let pair = Pair {
        model: SDXL_SHA.to_owned(),
        graph: "1".repeat(64),
        license: SDXL_LICENSE.into(),
    };
    assert!(pair_license_ok(&pair.license, &pair.model));
    assert!(!pair_license_ok("MIT", &pair.model));
    assert!(!pair_license_ok("свой", &pair.model));
    assert!(!pair_license_ok(SDXL_LICENSE, &"2".repeat(64)));
    assert!(!studio_core::license_ok(SDXL_LICENSE));
    let recipe = pair.recipe();
    assert!(recipe.plugin_dir.is_none());
    assert_eq!(
        recipe.uses[0].file.as_deref(),
        Some("checkpoints/sd_xl_base_1.0.safetensors")
    );
    let text = prepare_photo_graph(DEFAULT_GRAPH, &pair.checkpoint()).unwrap();
    let mut wf = studio_core::parse_workflow(&text).unwrap();
    studio_core::set_prompt(&mut wf, "Дерево").unwrap();
    assert!(text.contains("sd_xl_base_1.0.safetensors"));
}

#[test]
fn sdxl_rejects_an_impostor_and_skips_stale_cache() {
    let e = Env::new();
    let local = checkpoints(&e.s).join(SDXL_FILE);
    fs::create_dir_all(checkpoints(&e.s)).unwrap();
    fs::copy(&e.m, &local).unwrap();
    let before = fs::read(&local).unwrap();
    assert!(select(&e.s, Some(&local), None, Some(SDXL_LICENSE), true).is_err());
    let pair = Pair {
        model: SDXL_SHA.to_owned(),
        graph: "1".repeat(64),
        license: SDXL_LICENSE.into(),
    };
    let meta = local.metadata().unwrap();
    let key = (local.clone(), meta.len(), meta.modified().ok());
    cache_lock().insert(key.clone(), pair.model.clone());
    assert!(verify_model(&e.s, &pair).is_err());
    cache_lock().remove(&key);
    assert_eq!(fs::read(&local).unwrap(), before);
    assert_eq!(fs::read_dir(checkpoints(&e.s)).unwrap().count(), 1);
    assert!(!base(&e.s).join("index.json").exists());
}

#[test]
fn publish_never_overwrites_a_concurrent_install() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("model");
    let staged = dir.path().join("candidate");
    fs::write(&staged, b"new").unwrap();
    fs::write(&dest, b"other").unwrap();
    assert!(publish_new(tempfile::TempPath::try_from_path(&staged).unwrap(), &dest).is_err());
    assert_eq!(fs::read(dest).unwrap(), b"other");
    assert!(!staged.exists());
}

#[test]
fn publish_into_long_profile_preserves_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut profile = dir.path().to_owned();
    while profile.as_os_str().len() < 280 {
        profile.push("Длинный профиль студии");
    }
    fs::create_dir_all(&profile).unwrap();
    let dest = profile.join("model");
    let staged = profile.join("candidate");
    for content in [b"first", b"other"] {
        fs::write(&staged, content).unwrap();
        let temp = tempfile::TempPath::try_from_path(publish_path(&staged).unwrap()).unwrap();
        assert_eq!(publish_new(temp, &dest).is_ok(), content == b"first");
        assert_eq!(fs::read(&dest).unwrap(), b"first");
        assert!(!staged.exists());
    }
}
