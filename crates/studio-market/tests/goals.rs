use studio_market::{
    HardwareProfile,
    goals::{cards, goals},
    load_catalog,
};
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
    assert!(view[1].candidates.is_empty() && view[3].candidates.is_empty());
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
