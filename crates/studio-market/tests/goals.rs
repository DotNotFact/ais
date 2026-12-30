use studio_market::{
    HardwareProfile, Measure, Verdict,
    goals::{cards, goals},
    load_catalog, select_kits,
};

fn capable_windows() -> HardwareProfile {
    let mut profile = HardwareProfile::new("windows-x64", true);
    profile.vram_gb = Measure::known(64.);
    profile.ram_gb = Measure::known(128.);
    profile.free_disk_gb = Measure::known(1000.);
    profile
}

#[test]
fn nested_voice_alternatives_exclude_compatible_music() {
    let catalog = load_catalog(include_str!("../data/catalog.json")).unwrap();
    let definitions = goals().unwrap();
    let profile = capable_windows();
    let music = "ais.audio.ace-step";
    assert!(
        select_kits(&catalog, &profile)
            .iter()
            .any(|v| v.kit_id == music && matches!(v.verdict, Verdict::Compatible { .. }))
    );
    let view = cards(&definitions, &catalog, &profile);
    let voice = &view[5];
    for candidate in &voice.candidates {
        let Verdict::Compatible { alternatives, .. } =
            &candidate.hardware.as_ref().unwrap().verdict
        else {
            panic!("expected compatible voice kit");
        };
        assert_eq!(alternatives.len(), 1);
        assert!(alternatives.iter().all(
            |other| other.kit_id != candidate.id && definitions[5].kits.contains(&other.kit_id)
        ));
    }
}

#[test]
fn inherited_download_gaps_are_reported_once_per_component() {
    let mut catalog = load_catalog(include_str!("../data/catalog.json")).unwrap();
    let definitions = goals().unwrap();
    let profile = capable_windows();
    let mut base = catalog.kits[0].clone();
    base.components.truncate(1);
    base.components[0].depends_on.clear();
    base.components[0].source = Measure::known("https://example.org/model".to_owned());
    base.components[0].size_bytes = Measure::known(512);
    base.components[0].sha256 = Measure::known("a".repeat(64));
    base.requires = vec!["bridge".into(), "second".into()];
    let mut bridge = base.clone();
    bridge.id = "bridge".into();
    bridge.components[0].id = "intermediate".into();
    bridge.requires = vec!["leaf".into()];
    let mut second = bridge.clone();
    second.id = "second".into();
    second.components[0].id = "intermediate2".into();
    let mut leaf = bridge.clone();
    leaf.id = "leaf".into();
    leaf.components[0].id = "missing-hash".into();
    leaf.components[0].sha256 = Measure::unknown();
    leaf.requires.clear();
    catalog.kits = vec![base, bridge, second, leaf];
    let view = cards(&definitions, &catalog, &profile);
    assert_eq!(view[0].candidates[0].incomplete, ["missing-hash"]);
}
#[test]
fn six_goals_keep_missing_kits_visible_and_never_substitute_music() {
    let mut catalog = load_catalog(include_str!("../data/catalog.json")).unwrap();
    let definitions = goals().unwrap();
    let profile = HardwareProfile::new("windows-x64", false);
    let view = cards(&definitions, &catalog, &profile);
    assert_eq!(
        view.iter().map(|g| g.name).collect::<Vec<_>>(),
        ["Фото", "SVG", "Видео", "Моушен", "3D", "Голос"]
    );
    // K07 заменяет две пустые карточки кандидатами с непроверенным окружением.
    for (index, id) in [(1, "ais.svg.editable"), (3, "ais.motion.local")] {
        assert_eq!(view[index].candidates.len(), 1);
        let candidate = &view[index].candidates[0];
        assert_eq!(candidate.id, id);
        assert!(matches!(
            candidate.hardware.as_ref().unwrap().verdict,
            Verdict::Unknown { .. }
        ));
        let expected = if index == 1 {
            vec!["check.svg"]
        } else {
            vec!["decoder.ffmpeg", "renderer.remotion"]
        };
        assert_eq!(candidate.incomplete, expected);
    }
    assert_eq!(view[5].candidates.len(), 2);
    assert!(
        view[5]
            .candidates
            .iter()
            .all(|c| c.id.starts_with("ais.voice."))
    );
    assert!(
        view.iter()
            .flat_map(|g| &g.candidates)
            .all(|c| c.hardware.is_some())
    );
    let first = &definitions[0].kits[0];
    let kit = catalog.kits.iter_mut().find(|k| k.id == *first).unwrap();
    kit.components[0].sha256 = studio_market::Measure::unknown();
    let bad_id = kit.components[0].id.clone();
    assert!(
        cards(&definitions, &catalog, &profile)[0].candidates[0]
            .incomplete
            .contains(&bad_id.as_str())
    );
    catalog.kits.retain(|k| k.id != *first);
    assert!(
        cards(&definitions, &catalog, &profile)[0].candidates[0]
            .hardware
            .is_none()
    );
}
