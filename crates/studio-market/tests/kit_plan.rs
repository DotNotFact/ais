use studio_market::{
    Catalog, Measure,
    checks::{Blocker, PlanError, review_plan},
    load_catalog,
};

const PHOTO: &str = "ais.photo.flux2-klein";

fn fixture() -> Catalog {
    let mut catalog = load_catalog(include_str!("../data/catalog.json")).unwrap();
    catalog.kits.truncate(1);
    let kit = &mut catalog.kits[0];
    let mut base = kit.components[1].clone();
    base.id = "base".into();
    base.depends_on.clear();
    base.version = Measure::known("1.2.3".into());
    base.source = Measure::known(format!(
        "https://huggingface.co/test/weights/resolve/{}/vae/model.safetensors",
        "c".repeat(40)
    ));
    base.sha256 = Measure::known("a".repeat(64));
    base.size_bytes = Measure::known(12);
    let mut adapter = base.clone();
    adapter.id = "adapter".into();
    adapter.depends_on = vec!["base".into()];
    adapter.source = Measure::known(base.source.get().unwrap().replace("model.", "adapter."));
    adapter.sha256 = Measure::known("b".repeat(64));
    adapter.size_bytes = Measure::known(5);
    kit.components = vec![adapter, base];
    catalog
}

#[test]
fn bundled_photo_catalog_accounts_for_four_pins_but_requires_manual_install() {
    let catalog = load_catalog(include_str!("../data/catalog.json")).unwrap();
    let plan = review_plan(&catalog, PHOTO).unwrap();
    assert_eq!(plan.updated, catalog.updated);
    assert_eq!(plan.cold_bytes, Some(18_057_503_560));
    assert!(plan.missing_evidence.is_empty());
    assert_eq!(plan.steps.len(), 4);
    assert_eq!(plan.steps[0].component.id, "engine.comfyui");
    assert_eq!(plan.steps[0].blockers, [Blocker::ManualInstall]);
    assert!(plan.steps[1..].iter().all(|step| step.blockers.is_empty()));
    assert!(plan.has_blockers());
}

#[test]
fn alternate_or_mismatched_comfyui_release_is_blocked() {
    let mut catalog = load_catalog(include_str!("../data/catalog.json")).unwrap();
    let source = catalog.kits[0].components[0].source.get().unwrap().clone();
    for unsupported in [
        source.replace("v0.37.0", "v0.36.0"),
        source.replace("_nvidia.7z", "_nvidia_cu126.7z"),
        source.replace("Comfy-Org/ComfyUI", "someone/ComfyUI"),
    ] {
        catalog.kits[0].components[0].source = Measure::known(unsupported);
        let plan = review_plan(&catalog, PHOTO).unwrap();
        assert_eq!(
            plan.steps[0].blockers,
            [Blocker::ManualInstall, Blocker::Source]
        );
    }
}

#[test]
fn cold_plan_follows_dependencies_and_accounts_once_per_digest() {
    let mut catalog = fixture();
    let plan = review_plan(&catalog, PHOTO).unwrap();
    assert_eq!(plan.cold_bytes, Some(17));
    assert!(!plan.has_blockers());
    assert_eq!(plan.steps[0].component.id, "base");
    assert_eq!(plan.steps[1].component.id, "adapter");
    let mut shared = catalog.kits[0].clone();
    shared.id = "shared".into();
    shared.components.remove(0);
    shared.components[0].id = "common".into();
    shared.components[0].sha256 = Measure::known("A".repeat(64));
    shared.components[0].license = "unknown".into();
    catalog.kits[0].requires = vec![shared.id.clone()];
    catalog.kits.push(shared);
    let plan = review_plan(&catalog, PHOTO).unwrap();
    assert_eq!(plan.kits[0].id, "shared");
    assert_eq!(plan.kits[1].id, PHOTO);
    assert_eq!(plan.steps[1].same_content_as, Some("common"));
    assert_eq!(plan.steps[0].blockers, [Blocker::License]);
    assert_eq!(plan.cold_bytes, Some(17));
}

#[test]
fn duplicate_id_cannot_conceal_rights_or_platform_conflicts() {
    let mut catalog = fixture();
    let mut shared = catalog.kits[0].clone();
    shared.id = "shared".into();
    catalog.kits[0].requires = vec![shared.id.clone()];
    catalog.kits.push(shared);
    assert_eq!(review_plan(&catalog, PHOTO).unwrap().steps.len(), 2);
    catalog.kits[0].components[0].license = "unknown".into();
    assert!(matches!(
        review_plan(&catalog, PHOTO),
        Err(PlanError::Graph(_))
    ));
    catalog.kits[0].components[0].license = catalog.kits[1].components[0].license.clone();
    catalog.kits[0].components[0].platforms = vec!["unsupported".into()];
    assert!(matches!(
        review_plan(&catalog, PHOTO),
        Err(PlanError::Graph(_))
    ));
}

#[test]
fn size_conflict_and_total_overflow_are_not_silently_counted() {
    let mut catalog = fixture();
    catalog.kits[0].components[0].sha256 = Measure::known("a".repeat(64));
    assert!(matches!(
        review_plan(&catalog, PHOTO),
        Err(PlanError::ConflictingSize(..))
    ));
    catalog.kits[0].components[0].sha256 = Measure::known("b".repeat(64));
    catalog.kits[0].components[0].size_bytes = Measure::known(u64::MAX);
    assert!(matches!(
        review_plan(&catalog, PHOTO),
        Err(PlanError::Overflow(_))
    ));
}

#[test]
fn metadata_blockers_name_each_failed_check() {
    let mut catalog = fixture();
    let base = &mut catalog.kits[0].components[1];
    base.license = "CC-BY-NC".into();
    base.version = Measure::known("main".into());
    base.size_bytes = Measure::known(0);
    base.sha256 = Measure::unknown();
    let source = base.source.get().unwrap().clone();
    for invalid in [
        source.replace("resolve", "tree"),
        source.replace(&"c".repeat(40), "main"),
        source.replace("vae/", "../"),
        source.replace("huggingface.co", "huggingface.co.example.org"),
        source.replace(".safetensors", ".zip"),
        source.replace("https:", "http:"),
    ] {
        catalog.kits[0].components[1].source = Measure::known(invalid);
        let plan = review_plan(&catalog, PHOTO).unwrap();
        assert_eq!(plan.cold_bytes, None);
        assert_eq!(
            plan.steps[0].blockers,
            [
                Blocker::Version,
                Blocker::Source,
                Blocker::SizeBytes,
                Blocker::Sha256,
                Blocker::License
            ]
        );
    }
}

#[test]
fn unresolved_dependency_and_cycle_prevent_a_partial_plan() {
    let mut catalog = fixture();
    catalog.kits[0].components[1].depends_on = vec!["removed".into()];
    let error = review_plan(&catalog, PHOTO).unwrap_err().to_string();
    assert!(error.contains("removed") && error.contains("base"));
    catalog.kits[0].components[1].depends_on = vec!["adapter".into()];
    assert!(matches!(
        review_plan(&catalog, PHOTO),
        Err(PlanError::Graph(_))
    ));
    assert!(matches!(
        review_plan(&catalog, "missing"),
        Err(PlanError::Missing(_))
    ));
}

#[test]
fn one_immutable_source_cannot_provide_two_different_digests() {
    let mut catalog = fixture();
    let files = &mut catalog.kits[0].components;
    files[0].source = files[1].source.clone();
    files[0].size_bytes = Measure::unknown();
    assert!(matches!(
        review_plan(&catalog, PHOTO),
        Err(PlanError::ConflictingSource(..))
    ));
}

#[test]
fn missing_catalog_evidence_names_each_declaration_even_when_files_are_shared() {
    let mut catalog = fixture();
    let mut shared = catalog.kits[0].clone();
    shared.id = "shared".into();
    catalog.kits[0].requires = vec![shared.id.clone()];
    catalog.kits[0].evidence = " unknown ".into();
    catalog.kits[0].components[0].evidence = "UNKNOWN".into();
    catalog.kits.push(shared);

    let plan = review_plan(&catalog, PHOTO).unwrap();
    assert_eq!(plan.steps.len(), 2);
    assert!(plan.steps.iter().all(|step| step.blockers.is_empty()));
    assert!(plan.has_blockers());
    assert_eq!(
        serde_json::to_value(plan).unwrap()["missing_evidence"],
        serde_json::json!([
            {"kit_id": PHOTO, "component_id": null},
            {"kit_id": PHOTO, "component_id": "adapter"}
        ])
    );
}
