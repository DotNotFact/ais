//! Пять тест-сценариев контракта PACK.2 (headless/unit — идиома крейта):
//! (а) слабый GPU; (б) CPU-only; (в) неизвестное железо; (г) офлайн;
//! (д) нехватка места. Плюс инварианты: альтернативы (≥2 совместимых одной
//! функции показываются все) и непустые причины каждого отказа.
//!
//! Источники данных — два: РЕАЛЬНЫЙ каталог (`data/catalog.json`, PACK.1) для
//! сценариев (а), (б-вариант 1), (г) и РЕАЛЬНЫЙ каталог + ФИКСТУРА (тестовый
//! код, не data-файл) для (б-вариант 2, (д)) — в реальном каталоге нет ни одного
//! доказанного `disk_gb`/CPU-комплекта (PACK-INVENTORY.md: «Размеры... не
//! доказаны НИГДЕ»), поэтому численные сценарии места и CPU-совместимости
//! проверяются на фикстуре, а движок — на реальных данных.
//!
//! Мутационная проверка (M1–M4; запись PACK.2 в decisions.md): каждая
//! мутация подтверждена красным СООТВЕТСТВУЮЩИХ тестов на unfixed-коде, не
//! «всех тестов»: M1 (unknown→проход) — `unknown_hardware` + `cpu_only`;
//! M2 (offline-отказ снят) — `offline`; M3 (альтернативы пусты) —
//! `alternatives`; M4 (числовой guard снят) — `cpu_only` + `disk` +
//! `alternatives` + `offline` (4 из 8). Не различители (инварианты,
//! мутациями не покрыты): `weak_gpu`, `platform_mismatch`, `every_rejection`,
//! `unknown_hardware` при M4 — остаются зелёными. Фиксы ревью R2
//! (само-исключение и невакуумная изоляция альтернатив) запинены
//! мутациями (i)/(ii) — см. запись PACK.2 R2 в decisions.md.

use std::path::PathBuf;

use studio_core::recipe::Kind;
use studio_market::catalog::{
    Catalog, ComponentKind, Kit, KitComponent, KitStatus, Measure, SCHEMA_VERSION,
    load_catalog_file,
};
use studio_market::selection::{HardwareProfile, KitVerdict, Verdict, select_kits};

fn real_catalog() -> Catalog {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data")
        .join("catalog.json");
    load_catalog_file(&path).expect("data/catalog.json грузится")
}

fn profile(
    platform: &str,
    vram: Option<f64>,
    ram: Option<f64>,
    disk: Option<f64>,
    online: bool,
) -> HardwareProfile {
    let mut p = HardwareProfile::new(platform, online);
    p.vram_gb = vram.map_or_else(Measure::unknown, Measure::known);
    p.ram_gb = ram.map_or_else(Measure::unknown, Measure::known);
    p.free_disk_gb = disk.map_or_else(Measure::unknown, Measure::known);
    p
}

fn verdict<'a>(verdicts: &'a [KitVerdict], kit_id: &str) -> &'a Verdict {
    &verdicts
        .iter()
        .find(|v| v.kit_id == kit_id)
        .unwrap_or_else(|| panic!("комплект {kit_id} в вердиктах"))
        .verdict
}

/// Фикстура (тестовый код — НЕ данные каталога): GPU-комплект (пик VRAM 8),
/// CPU-скриптовый комплект (VRAM 0 — без GPU), диск-комплект (100 ГБ).
fn fixture_catalog() -> Catalog {
    let comp = |id: &str, vram: Option<f64>, disk: Option<f64>| KitComponent {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: ComponentKind::Script,
        version: Measure::unknown(),
        license: "свой".to_owned(),
        source: Measure::unknown(),
        size_bytes: Measure::unknown(),
        sha256: Measure::unknown(),
        platforms: vec!["windows-x64".to_owned()],
        gpu_min: Measure::unknown(),
        gpu_recommended: Measure::unknown(),
        vram_gb: vram.map_or_else(Measure::unknown, Measure::known),
        ram_gb: Measure::unknown(),
        disk_gb: disk.map_or_else(Measure::unknown, Measure::known),
        depends_on: Vec::new(),
        evidence: "tests/selection_scenarios.rs (фикстура)".to_owned(),
    };
    let kit = |id: &str, function: Kind, components: Vec<KitComponent>| Kit {
        id: id.to_owned(),
        function,
        version: "1.0.0".to_owned(),
        name: format!("Фикстура {id}"),
        requires: Vec::new(),
        components,
        evidence: "tests/selection_scenarios.rs (фикстура)".to_owned(),
        status: KitStatus::VerifiedBefore,
    };
    Catalog {
        catalog_version: SCHEMA_VERSION,
        updated: "2026-12-26".to_owned(),
        kits: vec![
            kit(
                "ais.test.gpu",
                Kind::Images,
                vec![comp("model.gpu", Some(8.0), None)],
            ),
            kit(
                "ais.test.cpu",
                Kind::Images,
                vec![comp("script.cpu", Some(0.0), None)],
            ),
            kit(
                "ais.test.disk",
                Kind::Videos,
                vec![comp("model.big", None, Some(100.0))],
            ),
        ],
    }
}

/// (а) Слабый GPU: VRAM ниже минимума → отказ с причиной «VRAM X<Y» (числа
/// профиля и каталога). Реальные данные: LTX-2.5, пик 14 ГБ (recipes.json:83).
#[test]
fn weak_gpu_rejected_with_vram_reason() {
    let catalog = real_catalog();
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", Some(6.0), None, None, true),
    );
    match verdict(&verdicts, "ais.video.ltx25") {
        Verdict::Rejected { reasons, .. } => {
            assert!(!reasons.is_empty(), "причины отказа непустые");
            let vram_reason = reasons
                .iter()
                .find(|r| r.contains("VRAM"))
                .unwrap_or_else(|| panic!("есть причина VRAM: {reasons:?}"));
            assert!(
                vram_reason.contains('6') && vram_reason.contains("14"),
                "числа профиля и каталога в причине: {vram_reason}"
            );
        }
        other @ (Verdict::Unknown { .. } | Verdict::Compatible { .. }) => {
            panic!("слабый GPU — отказ, получен: {other:?}")
        }
    }
    // Фото-комплекты (пик 8 ГБ) при 6 ГБ — тоже отказ (тот же гейт).
    match verdict(&verdicts, "ais.photo.flux2-klein") {
        Verdict::Rejected { reasons, .. } => {
            assert!(reasons.iter().any(|r| r.contains("VRAM")), "{reasons:?}");
        }
        other @ (Verdict::Unknown { .. } | Verdict::Compatible { .. }) => {
            panic!("фото при 6 ГБ VRAM — отказ, получен: {other:?}")
        }
    }
}

/// (б) CPU-only: комплект с обязательным GPU НЕ рекомендуется молча (честный
/// вердикт), CPU-совместимый — да. Два выражения «GPU нет»: неизвестно и 0 ГБ.
#[test]
fn cpu_only_gpu_kit_not_recommended_cpu_ok() {
    let catalog = real_catalog();
    // Вариант 1: VRAM неизвестен (не замерен) — GPU-комплект не Compatible,
    // честный Unknown со списком VRAM (не отвергнут, не рекомендован).
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", None, Some(32.0), Some(500.0), true),
    );
    match verdict(&verdicts, "ais.video.ltx25") {
        Verdict::Unknown { unverified, .. } => assert!(
            unverified.iter().any(|u| u.contains("VRAM")),
            "VRAM в списке непроверенного: {unverified:?}"
        ),
        other => {
            panic!("CPU-only (GPU неизвестен): не молчаливая рекомендация, получен: {other:?}")
        }
    }
    // Вариант 2: VRAM = 0 (GPU отсутствует) — GPU-комплект отвергнут с числами.
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", Some(0.0), Some(32.0), Some(500.0), true),
    );
    match verdict(&verdicts, "ais.video.ltx25") {
        Verdict::Rejected { reasons, .. } => assert!(
            reasons
                .iter()
                .any(|r| r.contains("VRAM") && r.contains('0')),
            "отказ с числами 0<14: {reasons:?}"
        ),
        other @ (Verdict::Unknown { .. } | Verdict::Compatible { .. }) => {
            panic!("CPU-only (0 ГБ) — GPU-комплект отвергнут, получен: {other:?}")
        }
    }
    // CPU-совместимый (фикстура: VRAM 0) — совместим (RAM/диск профиля заданы:
    // при неизвестных dimension вердикт был бы Unknown — честно, не рекомендация).
    let verdicts = select_kits(
        &fixture_catalog(),
        &profile("windows-x64", Some(0.0), Some(32.0), Some(500.0), true),
    );
    assert!(
        matches!(
            verdict(&verdicts, "ais.test.cpu"),
            Verdict::Compatible { .. }
        ),
        "CPU-совместимый комплект — да"
    );
    // GPU-фикстура при 0 ГБ — отказ (тот же гейт на фикстуре).
    assert!(
        matches!(verdict(&verdicts, "ais.test.gpu"), Verdict::Rejected { .. }),
        "GPU-комплект при 0 ГБ — отказ"
    );
}

/// (в) Неизвестное железо: вердикт «неизвестно» + список каких полей не
/// удалось проверить; комплект НЕ отвергнут и НЕ рекомендован.
#[test]
fn unknown_hardware_verdict_unknown_with_fields() {
    let catalog = real_catalog();
    let verdicts = select_kits(&catalog, &profile("windows-x64", None, None, None, true));
    assert_eq!(
        verdicts.len(),
        catalog.kits.len(),
        "вердикт по КАЖДОМУ комплекту"
    );
    for kv in &verdicts {
        match &kv.verdict {
            Verdict::Unknown { unverified, .. } => assert!(
                !unverified.is_empty(),
                "{}: список непроверенного непустой",
                kv.kit_id
            ),
            other @ (Verdict::Rejected { .. } | Verdict::Compatible { .. }) => panic!(
                "{}: неизвестное железо — не отказ и не рекомендация, получен: {other:?}",
                kv.kit_id
            ),
        }
    }
    // Список содержит все три неизвестные dimension.
    match verdict(&verdicts, "ais.video.ltx25") {
        Verdict::Unknown { unverified, .. } => {
            for dim in ["VRAM", "RAM", "место на диске"] {
                assert!(
                    unverified.iter().any(|u| u.contains(dim)),
                    "{dim} в списке: {unverified:?}"
                );
            }
        }
        other @ (Verdict::Rejected { .. } | Verdict::Compatible { .. }) => {
            panic!("ожидался Unknown, получен: {other:?}")
        }
    }
}

/// (г) Офлайн: absent-now компоненты недоступны → отказ с причиной «офлайн»;
/// verified-before (локальное присутствие предполагается) остаются.
#[test]
fn offline_absent_now_rejected_verified_stays() {
    let catalog = real_catalog();
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", Some(16.0), Some(64.0), Some(500.0), false),
    );
    // Oзвучка (absent-now): офлайн — отказ со ссылкой на статус.
    for id in ["ais.voice.qwen3-tts", "ais.voice.chatterbox"] {
        match verdict(&verdicts, id) {
            Verdict::Rejected { reasons, .. } => assert!(
                reasons
                    .iter()
                    .any(|r| r.contains("офлайн") && r.contains("absent-now")),
                "{id}: причина офлайн×absent-now: {reasons:?}"
            ),
            other @ (Verdict::Unknown { .. } | Verdict::Compatible { .. }) => {
                panic!("{id}: офлайн + absent-now — отказ, получен: {other:?}")
            }
        }
    }
    // verified-before (локальное присутствие есть) — остаются (не отказ).
    for id in [
        "ais.photo.flux2-klein",
        "ais.photo.z-image-turbo",
        "ais.video.ltx25",
        "ais.threed.pixal3d",
        "ais.audio.ace-step",
        "ais.text.llm-ollama",
    ] {
        assert!(
            !matches!(verdict(&verdicts, id), Verdict::Rejected { .. }),
            "{id}: verified-before остаётся офлайн (не отказ)"
        );
    }
    // Онлайн + absent-now — НЕ отказ, но статус честно виден (оговорка).
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", Some(16.0), Some(64.0), Some(500.0), true),
    );
    match verdict(&verdicts, "ais.voice.qwen3-tts") {
        Verdict::Compatible { notes, .. } | Verdict::Unknown { notes, .. } => assert!(
            notes.iter().any(|n| n.contains("absent-now")),
            "статус виден при online: {notes:?}"
        ),
        other @ Verdict::Rejected { .. } => {
            panic!("online + absent-now — не отказ, получен: {other:?}")
        }
    }
}

/// (д) Нехватка места: free < требуемого → отказ с причиной (числа). Реальный
/// каталога не содержит доказанных `disk_gb` (PACK-INVENTORY.md) — численный
/// сценарий на фикстуре (100 ГБ), инвариант «место неизвестно ≠ отказ» — на
/// реальных данных (ACE-Step: все `disk_gb` unknown).
#[test]
fn disk_shortage_rejected_with_reason() {
    // Фикстура: free 50 ГБ < требование 100 ГБ → отказ с числами.
    let fixture = fixture_catalog();
    let verdicts = select_kits(
        &fixture,
        &profile("windows-x64", None, None, Some(50.0), true),
    );
    match verdict(&verdicts, "ais.test.disk") {
        Verdict::Rejected { reasons, .. } => {
            let disk_reason = reasons
                .iter()
                .find(|r| r.contains("место"))
                .unwrap_or_else(|| panic!("есть причина места: {reasons:?}"));
            assert!(
                disk_reason.contains("50") && disk_reason.contains("100"),
                "числа free и требования: {disk_reason}"
            );
        }
        other @ (Verdict::Unknown { .. } | Verdict::Compatible { .. }) => {
            panic!("нехватка места — отказ, получен: {other:?}")
        }
    }
    // free 200 ГБ ≥ 100 ГБ — не отказ по месту.
    let verdicts = select_kits(
        &fixture,
        &profile("windows-x64", None, None, Some(200.0), true),
    );
    assert!(
        !matches!(
            verdict(&verdicts, "ais.test.disk"),
            Verdict::Rejected { .. }
        ),
        "достаточно места — не отказ по месту"
    );
    // Реальные данные: место каталога неизвестно → НЕ молчаливый отказ
    // (профиль неизвестен → Unknown; профиль известен → совместим/оговорка).
    let catalog = real_catalog();
    let verdicts = select_kits(&catalog, &profile("windows-x64", None, None, None, true));
    assert!(
        !matches!(
            verdict(&verdicts, "ais.audio.ace-step"),
            Verdict::Rejected { .. }
        ),
        "неизвестное место — не отказ"
    );
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", None, None, Some(10.0), true),
    );
    match verdict(&verdicts, "ais.audio.ace-step") {
        // VRAM/RAM профиля неизвестны → Unknown (честно), но оговорка о месте есть.
        Verdict::Unknown { notes, .. } | Verdict::Compatible { notes, .. } => assert!(
            notes.iter().any(|n| n.contains("место")),
            "оговорка о неизвестном месте: {notes:?}"
        ),
        other @ Verdict::Rejected { .. } => {
            panic!("ACE-Step при известном free — не отказ места, получен: {other:?}")
        }
    }
}

/// Альтернативы: ≥2 совместимых комплекта одной функции показываются все
/// (контракт: «совместимые альтернативы»). Реальные данные: фото — два
/// комплекта (FLUX.2 klein и Z-Image Turbo), профиль 16 ГБ VRAM.
#[test]
fn compatible_alternatives_shown_for_function() {
    let catalog = real_catalog();
    let verdicts = select_kits(
        &catalog,
        &profile("windows-x64", Some(16.0), Some(64.0), Some(500.0), true),
    );
    for id in ["ais.photo.flux2-klein", "ais.photo.z-image-turbo"] {
        match verdict(&verdicts, id) {
            Verdict::Compatible { alternatives, .. } => {
                // Само-исключение запинено (ревью R2 находка 2а): мутация
                // «убрать `v.kit_id != kit_id` в selection.rs» делает этот
                // ассерт красным — мок-тест невозможен.
                assert!(
                    !alternatives.iter().any(|a| a.kit_id == id),
                    "{id}: комплект не в своих альтернативах: {alternatives:?}"
                );
                assert!(
                    alternatives.iter().any(|a| a.kit_id != id),
                    "{id}: есть другая совместимая альтернатива: {alternatives:?}"
                );
                for alt in alternatives {
                    assert!(
                        !alt.name.is_empty() && !alt.version.is_empty(),
                        "характеристики: {alt:?}"
                    );
                }
            }
            other @ (Verdict::Rejected { .. } | Verdict::Unknown { .. }) => {
                panic!("{id}: совместим при 16 ГБ, получен: {other:?}")
            }
        }
    }
    // Неввакуумная изоляция функции (ревью R2 находка 2б): фото-альтернативы
    // НЕПУСТЫ (два совместимых Images-комплекта), и видео-комплект (другая
    // функция) в них ОТСУТСТВУЕТ — мутация «убрать фильтр
    // `k.function == function` в selection.rs» делает этот ассерт красным.
    // Старая проверка `.all()` у ltx25 вакуумна в реальном каталоге (второго
    // Videos-комплекта нет) — сохранена как инвариант, смысл несут ассерты выше.
    match verdict(&verdicts, "ais.photo.flux2-klein") {
        Verdict::Compatible { alternatives, .. } => {
            assert!(
                !alternatives.iter().any(|a| a.kit_id == "ais.video.ltx25"),
                "альтернативы flux2 — только функция Images: {alternatives:?}"
            );
        }
        other @ (Verdict::Rejected { .. } | Verdict::Unknown { .. }) => {
            panic!("фото при 16 ГБ совместим, получен: {other:?}")
        }
    }
    match verdict(&verdicts, "ais.video.ltx25") {
        Verdict::Compatible { alternatives, .. } => assert!(
            alternatives
                .iter()
                .all(|a| a.kit_id != "ais.photo.flux2-klein"),
            "альтернативы только своей функции: {alternatives:?}"
        ),
        other @ (Verdict::Rejected { .. } | Verdict::Unknown { .. }) => {
            panic!("видео при 16 ГБ совместим, получен: {other:?}")
        }
    }
}

/// Инвариант: у каждого отказа причины непустые и человекочитаемы (содержат
/// числа или явное «неизвестно»/статус) — на всех профилях сразу.
#[test]
fn every_rejection_has_non_empty_reasons() {
    let catalog = real_catalog();
    let profiles = [
        profile("windows-x64", Some(6.0), None, None, true),
        profile("windows-x64", None, None, None, true),
        profile("linux-x64", Some(16.0), Some(64.0), Some(500.0), false),
        profile("windows-x64", Some(0.0), Some(8.0), Some(1.0), true),
    ];
    for p in &profiles {
        let verdicts = select_kits(&catalog, p);
        let vram_desc = match p.vram_gb.get() {
            Some(v) => v.to_string(),
            None => "unknown".to_owned(),
        };
        for kv in &verdicts {
            if let Verdict::Rejected { reasons, .. } = &kv.verdict {
                assert!(
                    !reasons.is_empty(),
                    "{}: причины отказа непустые (профиль {} ГБ VRAM, online={})",
                    kv.kit_id,
                    vram_desc,
                    p.online
                );
                for r in reasons {
                    assert!(r.len() > 10, "человекочитаемая причина: {r}");
                }
            }
        }
    }
}

/// ОС не совпадает → отказ с причиной (платформа профиля против platforms
/// компонентов). Реальные данные: все комплекты windows-x64.
#[test]
fn platform_mismatch_rejected() {
    let catalog = real_catalog();
    let verdicts = select_kits(
        &catalog,
        &profile("linux-x64", Some(16.0), Some(64.0), Some(500.0), true),
    );
    for kv in &verdicts {
        match &kv.verdict {
            Verdict::Rejected { reasons, .. } => assert!(
                reasons.iter().any(|r| r.contains("ОС не совпадает")),
                "{}: причина ОС: {reasons:?}",
                kv.kit_id
            ),
            other @ (Verdict::Unknown { .. } | Verdict::Compatible { .. }) => {
                panic!("{}: linux-x64 — отказ по ОС, получен: {other:?}", kv.kit_id)
            }
        }
    }
}

fn diamond() -> Catalog {
    let mut catalog = fixture_catalog();
    let make = |name: &str, deps: &[&str], disk: f64| {
        let mut kit = catalog.kits[1].clone();
        kit.id = format!("ais.test.{name}");
        kit.requires = deps.iter().map(|d| format!("ais.test.{d}")).collect();
        kit.components[0].id = format!("model.{name}");
        kit.components[0].disk_gb = Measure::known(disk);
        kit
    };
    let top = make("top", &["left", "right", "right"], 1.0);
    let mut left = make("left", &["base"], 2.0);
    let mut right = make("right", &["base"], 3.0);
    let mut base = make("base", &[], 4.0);
    base.components[0].vram_gb = Measure::known(12.0);
    base.components[0].ram_gb = Measure::known(16.0);
    let shared = make("shared", &[], 5.0).components[0].clone();
    for parent in [&mut left, &mut right] {
        parent.components[0].depends_on.push(shared.id.clone());
        parent.components.push(shared.clone());
    }
    catalog.kits = vec![top, left, right, base];
    catalog
}

#[test]
fn closure_uses_peak_memory_and_combined_disk_once() {
    let catalog = diamond();
    for (vram, ram, disk, reason) in [
        (11., 16., 15., "VRAM"),
        (12., 15., 15., "RAM"),
        (12., 16., 14., "диске"),
    ] {
        let v = select_kits(
            &catalog,
            &profile("windows-x64", Some(vram), Some(ram), Some(disk), true),
        );
        assert!(
            matches!(verdict(&v,"ais.test.top"),Verdict::Rejected {reasons,..} if reasons.iter().any(|r| r.contains(reason))),
            "{reason}"
        );
    }
    let v = select_kits(
        &catalog,
        &profile("windows-x64", Some(12.), Some(16.), Some(15.), true),
    );
    assert!(matches!(
        verdict(&v, "ais.test.top"),
        Verdict::Compatible { .. }
    ));
    let Verdict::Compatible { alternatives, .. } = verdict(&v, "ais.test.base") else {
        panic!("база")
    };
    let top = alternatives
        .iter()
        .find(|a| a.kit_id == "ais.test.top")
        .expect("альтернатива");
    assert_eq!(top.peak_vram_gb, Measure::known(12.0));
    assert_eq!(top.disk_sum_gb, Measure::known(15.0));
}

#[test]
fn closure_rejects_broken_or_unavailable_dependencies() {
    let p = profile("windows-x64", Some(12.), Some(16.), Some(30.), false);
    for case in [
        "offline",
        "os",
        "cycle",
        "function",
        "component",
        "conflict",
    ] {
        let mut catalog = diamond();
        match case {
            "offline" => catalog.kits[3].status = KitStatus::AbsentNow,
            "os" => catalog.kits[3].components[0].platforms = vec!["linux".into()],
            "cycle" => catalog.kits[3].requires.push("ais.test.top".into()),
            "function" => catalog.kits[3].function = Kind::Audio,
            "component" => catalog.kits[1].components[1]
                .depends_on
                .push("model.left".into()),
            _ => catalog.kits[2].components[1].version = Measure::known("2".into()),
        }
        let v = select_kits(&catalog, &p);
        assert!(
            matches!(verdict(&v,"ais.test.top"),Verdict::Rejected {reasons,..} if !reasons.is_empty()),
            "{case}"
        );
    }
}
