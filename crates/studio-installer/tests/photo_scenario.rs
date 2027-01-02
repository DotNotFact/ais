//! Тесты контракта строки PHOTO (PHOTO.1): headless-сценарии ядра установки.
//!
//! Пункты контракта (H-план, строка PHOTO) — имена тестов по ним: «Временная
//! загрузка, проверка хеша, атомарное подключение. Тестовый локальный источник,
//! отмена, докачка, битый файл, повтор без дублей» + «только зависимости фото»
//! + «показать состав и объём» (данные плана для UI PHOTO.2).
//!
//! Источники данных — два (идиома `studio-market/tests/catalog_data.rs`):
//! - РЕАЛЬНЫЙ каталог (`crates/studio-market/data/catalog.json`) — для
//!   инварианта «только зависимости фото», закреплённых размеров и хешей
//!   FLUX.2 klein и неизвестного объёма Z-Image Turbo;
//! - ФИКСТУРЫ (тестовый код, не data-файлы) с ИЗВЕСТНЫМИ размерами/хешами —
//!   для чисел и сценариев установки; временные каталоги — идиома репозитория
//!   (`std::env::temp_dir` + наноcекунды + тег), живые пути не мутируются,
//!   личных путей в коде нет (vendor-gate).
//!
//! СЕТЕВЫХ скачиваний нет: источник — только локальный (граница PHOTO.1;
//! реальные URL — куратор 7.x/владелец). UI-поток и приёмка после перезапуска —
//! PHOTO.2 (здесь — данные движка).

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use studio_core::recipe::Kind;
use studio_installer::download::{
    CancelFlag, CleanupLog, FetchOutcome, LocalSource, fetch_to_partial, partial_path,
};
use studio_installer::install::{
    ComponentOutcome, InstallError, InstallOutcome, InstallRequest, MAX_VERIFY_RETRIES,
    install_component, install_kit,
};
use studio_installer::place::InstallDirs;
use studio_installer::plan::{CatalogData, InstallPlan, plan_for_kit};
use studio_installer::verify::{HashStatus, SizeStatus};

/// Реальный каталог PACK.1: путь от манифеста крейта (crates/studio-installer →
/// crates/studio-market; данные читаются, НЕ меняются — граница раунда).
fn real_catalog_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../studio-market/data/catalog.json")
}

fn real_catalog() -> CatalogData {
    CatalogData::load(&real_catalog_path()).expect("реальный каталог грузится проекцией")
}

/// Свежий временный корень прогона: идиома тестов репозитория (`temp_dir` +
/// наноcекунды + тег + PID); личные пути в коде запрещены (vendor-gate).
fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let root = std::env::temp_dir().join(format!(
        "studio-installer-photo-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&root).expect("временный каталог создаётся");
    root
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

/// Битый файл фикстуры: ТОТ ЖЕ размер, другое содержимое — mismatch именно
/// хеша (размер проверен и совпал), как в сценарии «битый файл» контракта.
fn corrupted_alpha() -> Vec<u8> {
    let mut bytes = ALPHA.to_vec();
    bytes[0] = b'Z';
    bytes[1] = b'Z';
    bytes
}

/// Фикстуры источников: содержимое файлов компонентов (известный размер/хеш).
const ALPHA: &[u8] = b"alpha-weights-fixture";
const BETA: &[u8] = b"beta-weights-fixture-longer";
const GAMMA: &[u8] = b"gamma-voice-fixture";

/// Фикстура каталога (тестовый код): фото-комплект Images с двумя моделями
/// (известные размеры/хеши, `depends_on`: beta ← alpha) и аудио-комплект Audio
/// (для инварианта «только зависимости фото»).
fn fixture_catalog_text() -> String {
    let component = |id: &str, kind: &str, bytes: &[u8], deps: &str| {
        format!(
            r#"{{"id": "{id}", "name": "{id}", "type": "{kind}", "version": "1.0",
                "license": "MIT", "source": "https://example.invalid/{id}",
                "size_bytes": {}, "sha256": "{}", "platforms": ["windows-x64"],
                "depends_on": [{deps}], "evidence": "тест PHOTO.1"}}"#,
            bytes.len(),
            sha256_hex(bytes)
        )
    };
    format!(
        r#"{{"catalog_version": 1, "updated": "2026-12-26", "kits": [
            {{"id": "ais.photo.fixture", "function": "Images", "version": "1.0.0",
              "name": "Фото-фикстура", "requires": [], "evidence": "тест PHOTO.1",
              "status": "verified-before", "components": [
                {},
                {}
            ]}},
            {{"id": "ais.audio.fixture", "function": "Audio", "version": "1.0.0",
              "name": "Аудио-фикстура", "requires": [], "evidence": "тест PHOTO.1",
              "status": "verified-before", "components": [
                {}
            ]}}
        ]}}"#,
        component("model.alpha", "model", ALPHA, ""),
        component("model.beta", "model", BETA, "\"model.alpha\""),
        component("model.gamma", "model", GAMMA, ""),
    )
}

#[test]
fn component_ids_are_single_portable_file_names() {
    for invalid in [
        "",
        ".",
        "..",
        "folder/model",
        "NUL.bin",
        "D:weights",
        "model.",
    ] {
        let text = fixture_catalog_text().replace("model.alpha", invalid);
        assert!(CatalogData::parse(&text).is_err(), "{invalid:?}");
    }
    let sc = Scenario::new("invalid-plan");
    let mut plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("plan");
    plan.components[1].id = "nested/model".to_owned();
    let cancel = CancelFlag::new();
    assert!(install_kit(&sc.request(&plan, &cancel)).is_err());
    assert!(!sc.partial_dir.exists());
    assert!(!sc.models_dir.exists());
}

fn fixture_catalog() -> CatalogData {
    CatalogData::parse(&fixture_catalog_text()).expect("фикстура валидна")
}

/// Сценарий: временный корень с источником, partial, целями размещения и журналом.
struct Scenario {
    root: PathBuf,
    source: LocalSource,
    partial_dir: PathBuf,
    models_dir: PathBuf,
    plugins_dir: PathBuf,
    log_dir: PathBuf,
    dirs: InstallDirs,
}

impl Scenario {
    fn new(tag: &str) -> Self {
        let root = temp_root(tag);
        let source_dir = root.join("source");
        let partial_dir = root.join("data").join("partial");
        let models_dir = root.join("root").join("AIS").join("models");
        let plugins_dir = root.join("root").join("AIS").join("plugins");
        let log_dir = root.join("data");
        fs::create_dir_all(&source_dir).expect("каталог источника");
        fs::write(source_dir.join("model.alpha"), ALPHA).expect("фикстура alpha");
        fs::write(source_dir.join("model.beta"), BETA).expect("фикстура beta");
        fs::write(source_dir.join("model.gamma"), GAMMA).expect("фикстура gamma");
        let dirs = InstallDirs {
            models: models_dir.clone(),
            plugins: plugins_dir.clone(),
        };
        Self {
            root,
            source: LocalSource::new(source_dir),
            partial_dir,
            models_dir,
            plugins_dir,
            log_dir,
            dirs,
        }
    }

    fn request<'a>(&'a self, plan: &'a InstallPlan, cancel: &'a CancelFlag) -> InstallRequest<'a> {
        InstallRequest {
            plan,
            source: &self.source,
            partial_dir: &self.partial_dir,
            dirs: &self.dirs,
            log_dir: Some(&self.log_dir),
            cancel,
            // PHOTO.2: хук прогресса — для тестов ядра прогресс не нужен.
            on_chunk: None,
        }
    }
}

/// Id установленных компонентов (порядок плана).
fn installed_ids(outcome: &InstallOutcome) -> Vec<String> {
    outcome
        .results
        .iter()
        .filter_map(|r| match r {
            ComponentOutcome::Installed { id, .. } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// Причина провала первого failed-компонента.
fn failed_reason(outcome: &InstallOutcome) -> Option<String> {
    outcome.results.iter().find_map(|r| match r {
        ComponentOutcome::Failed { reason, .. } => Some(reason.clone()),
        _ => None,
    })
}

/// Контракт: «только зависимости фото» — РЕАЛЬНЫЙ каталог. План фото-комплекта
/// не содержит аудио/видео/LLM-компонентов других связок.
#[test]
fn photo_dependencies_only_real_catalog() {
    let catalog = real_catalog();
    for kit_id in ["ais.photo.flux2-klein", "ais.photo.z-image-turbo"] {
        let plan = plan_for_kit(&catalog, kit_id).expect("фото-комплект разрешается");
        assert_eq!(plan.function, Kind::Images, "{kit_id}: функция плана");
        let root_kit = catalog
            .kits
            .iter()
            .find(|k| k.id == kit_id)
            .expect("комплект в каталоге");
        let plan_ids: Vec<&str> = plan.components.iter().map(|c| c.id.as_str()).collect();
        let kit_ids: Vec<&str> = root_kit.components.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            plan_ids, kit_ids,
            "{kit_id}: план = компоненты комплекта (порядок — зависимости раньше)"
        );
        // Конкретные чужие компоненты связок отсутствуют в фото-плане.
        for foreign in [
            "model.qwen3-tts-12hz-1.7b-voicedesign",
            "model.chatterbox-multilingual",
            "model.faster-whisper-large-v3",
            "model.ace-step-1.5-turbo-aio",
            "model.ltx-2.5-22b-distilled-nvfp4",
            "model.gemma4-12b",
            "engine.ollama",
            "engine.tts-venv",
        ] {
            assert!(
                !plan_ids.contains(&foreign),
                "{kit_id}: чужой компонент {foreign} в фото-плане"
            );
        }
    }
}

/// Для Z-Image Turbo в каталоге отсутствуют размеры и хеши всех компонентов.
#[test]
fn plan_volume_unknown_is_honest_on_real_catalog() {
    let catalog = real_catalog();
    let kit_id = "ais.photo.z-image-turbo";
    let plan = plan_for_kit(&catalog, kit_id).expect("план строится");
    assert_eq!(
        plan.total_size_bytes, None,
        "{kit_id}: объём не заявляется (размеры не доказаны)"
    );
    let mut expected_unknown: Vec<String> = plan.components.iter().map(|c| c.id.clone()).collect();
    let mut sorted_unknown = plan.unknown_size_ids.clone();
    expected_unknown.sort();
    sorted_unknown.sort();
    assert_eq!(
        sorted_unknown, expected_unknown,
        "{kit_id}: неизвестный объём назван по каждому компоненту"
    );
    for component in &plan.components {
        assert_eq!(
            component.sha256, None,
            "{}: хеш реального кандидата — честное unknown",
            component.id
        );
        assert_eq!(
            component.size_bytes, None,
            "{}: размер — unknown",
            component.id
        );
    }
}

/// План FLUX.2 klein переносит метаданные издателей и требует распаковки движка.
#[test]
fn flux2_plan_preserves_pinned_sizes_hashes_and_unpack_requirement() {
    let catalog = real_catalog();
    let plan = plan_for_kit(&catalog, "ais.photo.flux2-klein").expect("план строится");
    let expected = [
        (
            "engine.comfyui",
            1_925_204_508,
            "7805f634fab51f63a238aaf0cfe2a9833bb7c86ddfc8400a60919f44460d7d65",
        ),
        (
            "model.flux2-klein-4b",
            7_751_105_712,
            "ec3d4e733a771f61c052fb4856c48b336c55eaf2c65487c2a1faeb9bbda7a343",
        ),
        (
            "model.qwen3-4b-text-encoder",
            8_044_982_048,
            "6c671498573ac2f7a5501502ccce8d2b08ea6ca2f661c458e708f36b36edfc5a",
        ),
        (
            "model.flux2-vae",
            336_211_292,
            "868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3",
        ),
    ];
    assert_eq!(plan.total_size_bytes, Some(18_057_503_560));
    assert_eq!(plan.unknown_size_ids, Vec::<String>::new());
    assert_eq!(plan.components.len(), expected.len());
    for (component, (id, size, hash)) in plan.components.iter().zip(expected) {
        assert_eq!(component.id, id);
        assert_eq!(component.size_bytes, Some(size), "{id}: размер");
        assert_eq!(component.sha256.as_deref(), Some(hash), "{id}: SHA-256");
    }
    assert_eq!(
        plan.requires_unpack()
            .map(|component| component.id.as_str()),
        Some("engine.comfyui")
    );
}

/// Контракт: «объём считается» — ФИКСТУРА с известными размерами: сумма полная.
#[test]
fn plan_volume_sums_known_sizes_on_fixture() {
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план строится");
    assert_eq!(
        plan.total_size_bytes,
        Some((ALPHA.len() + BETA.len()) as u64),
        "сумма известных размеров"
    );
    assert!(plan.unknown_size_ids.is_empty(), "неизвестных размеров нет");
    let ids: Vec<&str> = plan.components.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids,
        ["model.alpha", "model.beta"],
        "порядок: зависимости раньше"
    );
}

/// Контракт: «тестовый локальный источник… временная загрузка… атомарное
/// подключение» — полный сценарий установки фикстурного фото-комплекта: файлы
/// на месте ЦЕЛИКОМ, partial пуст, хеши проверены, порядок плана соблюдён.
#[test]
fn local_source_temp_load_then_atomic_placement() {
    let sc = Scenario::new("full-install");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert_eq!(installed_ids(&outcome), ["model.alpha", "model.beta"]);
    assert!(!outcome.cancelled && !outcome.failed);
    for (name, bytes) in [("model.alpha", ALPHA), ("model.beta", BETA)] {
        let target = sc.models_dir.join(name);
        assert_eq!(
            fs::read(&target).expect("целевой файл"),
            bytes,
            "{name} на месте"
        );
        assert!(
            !partial_path(&sc.partial_dir, name).exists(),
            "{name}: partial перенесён атомарно"
        );
    }
    for r in &outcome.results {
        let ComponentOutcome::Installed { verification, .. } = r else {
            panic!("ожидался Installed, получено: {r:?}");
        };
        assert_eq!(verification.hash, HashStatus::Verified, "хеш проверен");
        assert_eq!(verification.size, SizeStatus::Verified, "размер проверен");
    }
    assert!(outcome.cleanup.is_empty(), "чистить нечего");
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «атомарное подключение… проверка хеша» — при провале проверки
/// целевое место НЕ тронуто (битый файл не появляется в цели целиком/частично);
/// провал останавливает комплект: зависимый компонент не ставится.
#[test]
fn atomic_placement_target_untouched_on_verify_failure() {
    let sc = Scenario::new("verify-fail");
    // Битый источник: содержимое не соответствует хешу каталога (размер тот же —
    // провал именно по хешу).
    fs::write(sc.source.dir.join("model.alpha"), corrupted_alpha()).expect("порча");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert!(
        !sc.models_dir.join("model.alpha").exists(),
        "битый файл в целевое место не попал"
    );
    assert!(
        !sc.models_dir.join("model.beta").exists(),
        "зависимый компонент не установлен после провала"
    );
    assert!(outcome.failed, "провал зафиксирован в результате");
    let failed: Vec<String> = outcome
        .results
        .iter()
        .filter_map(|r| match r {
            ComponentOutcome::Failed { id, .. } => Some(id.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(failed, ["model.alpha"], "провал — у битого компонента");
    assert!(
        !partial_path(&sc.partial_dir, "model.alpha").exists(),
        "битый partial удалён"
    );
    assert!(!outcome.cleanup.is_empty(), "удаление записано в журнал");
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «битый файл» — ретрай до лимита, затем удаление с логом
/// installers-clean (план 4.5 `DoD`: SHA mismatch → ошибка, ретрай; 4.6: ≤ 3,
/// потом удаление с логом).
#[test]
fn corrupt_file_retries_then_deletes_with_log() {
    let sc = Scenario::new("corrupt-retry");
    fs::write(sc.source.dir.join("model.alpha"), corrupted_alpha()).expect("порча");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    let reason = failed_reason(&outcome).expect("Failed с причиной");
    assert!(
        reason.contains(&format!("ретраи исчерпаны: {MAX_VERIFY_RETRIES}")),
        "причина ссылается на лимит ретраев: {reason}"
    );
    assert!(
        reason.contains("хеш"),
        "причина — про хеш (ErrorCard-материал): {reason}"
    );
    // Журнал на диске: <data>\installers-clean.log содержит удаление partial'а.
    let log_text = fs::read_to_string(sc.log_dir.join("installers-clean.log")).expect("журнал");
    assert!(log_text.contains("model.alpha.part"), "журнал: {log_text}");
    assert!(
        log_text.contains("удалён"),
        "журнал — об удалении: {log_text}"
    );
    assert!(
        outcome
            .cleanup
            .entries()
            .iter()
            .any(|e| e.contains("model.alpha")),
        "журнал в памяти: {:?}",
        outcome.cleanup.entries()
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Ревью PHOTO.1 находка 1: ретрай ПРИ НЕСОВПАДЕНИИ ХЕША перечитывает источник.
/// Старый битый partial того же размера + ВАЛИДНЫЙ источник → установка
/// успешна (mismatch удаляет partial — следующая попытка выбирает заново).
/// Мутация-контроль: вернуть старую семантику (partial остаётся при mismatch)
/// → тест красен (три цикла повторяли бы одну и ту же проверку).
#[test]
fn retry_rereads_source_after_corrupt_partial() {
    let sc = Scenario::new("retry-reread");
    // Битый partial: ТОТ ЖЕ размер, что у источника (иначе сработала бы
    // ветка «мусор больше источника»), содержимое — не хеш каталога.
    fs::create_dir_all(&sc.partial_dir).expect("каталог partial");
    let partial = partial_path(&sc.partial_dir, "model.alpha");
    fs::write(&partial, corrupted_alpha()).expect("битый partial");
    // Источник — ВАЛИДНЫЙ (фикстура не тронута): ретрай обязан его перечитать.
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert!(
        !outcome.failed,
        "исправленный источник помогает ретраю: {:?}",
        outcome.results
    );
    assert_eq!(installed_ids(&outcome), ["model.alpha", "model.beta"]);
    assert_eq!(
        fs::read(sc.models_dir.join("model.alpha")).expect("цель"),
        ALPHA,
        "на месте валидное содержимое источника"
    );
    // Честность: удаление битого partial'а записано в журнал installers-clean.
    assert!(
        outcome
            .cleanup
            .entries()
            .iter()
            .any(|e| e.contains("model.alpha.part") && e.contains("удалён")),
        "битый partial удалён с логом: {:?}",
        outcome.cleanup.entries()
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Ревью PHOTO.1 находка 2: причина `Failed` — ПО ФАКТУ. Отсутствующий
/// источник: partial никогда не создавался — причина НЕ утверждает «удалён с
/// логом», журнал пуст (иначе утверждение противоречило бы факту и журналу).
/// Мутация-контроль: вернуть «всегда удалён с логом» → тест красен.
#[test]
fn missing_source_failed_reason_matches_facts() {
    let sc = Scenario::new("missing-source-reason");
    fs::remove_file(sc.source.dir.join("model.alpha")).expect("источник убран");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert!(outcome.failed);
    let reason = failed_reason(&outcome).expect("Failed с причиной");
    assert!(
        !reason.contains("удалён"),
        "причина не утверждает удаление, которого не было: {reason}"
    );
    assert!(
        outcome.cleanup.is_empty(),
        "журнал пуст — удалять было нечего: {:?}",
        outcome.cleanup.entries()
    );
    assert!(
        !partial_path(&sc.partial_dir, "model.alpha").exists(),
        "partial не создавался (источник не открылся)"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «отмена… докачка» — отмена на шаге «Скачивание» СОХРАНЯЕТ partial
/// для докачки (единая политика UIX-2.0.md §8.5:660–661); следующий запуск
/// продолжает с сохранённого смещения.
///
/// Покрывает ВЕТКУ ВХОДА выборки (флаг поставлен до вызова): существующий
/// partial сохранён и не удалён. Ветку отмены ВНУТРИ цикла копирования
/// покрывает отдельно `cancel_mid_copy_keeps_partial_and_resumes`
/// (ревью PHOTO.1 находка 3: тест с флагом до вызова проверяет только вход).
#[test]
fn cancel_at_download_entry_keeps_partial_for_resume() {
    let sc = Scenario::new("cancel-resume");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    // Частичный файл «от прерванной загрузки» (префикс источника) — материал докачки.
    fs::create_dir_all(&sc.partial_dir).expect("каталог partial");
    let partial = partial_path(&sc.partial_dir, "model.alpha");
    fs::write(&partial, &ALPHA[..6]).expect("префикс");
    // Отмена на шаге «Скачивание»: компонентный уровень — partial сохранён.
    let cancelled = CancelFlag::new();
    cancelled.cancel();
    let mut cleanup = CleanupLog::new();
    let outcome = install_component(
        &sc.request(&plan, &cancelled),
        &plan.components[0],
        &mut cleanup,
    )
    .expect("компонент");
    match outcome {
        ComponentOutcome::Cancelled { id, partial: kept } => {
            assert_eq!(id, "model.alpha");
            assert_eq!(
                kept.as_ref(),
                Some(&partial),
                "partial сохранён для докачки"
            );
        }
        other => panic!("ожидался Cancelled с partial, получено: {other:?}"),
    }
    assert_eq!(
        fs::read(&partial).expect("чтение"),
        &ALPHA[..6],
        "материал докачки цел"
    );
    assert!(cleanup.is_empty(), "отмена на скачивании НЕ чистит partial");
    // Докачка: флаг снят — выборка продолжает с длины partial (не с нуля).
    let fresh = CancelFlag::new();
    let fetch = fetch_to_partial(&sc.source, "model.alpha", &sc.partial_dir, &fresh, None)
        .expect("докачка");
    assert_eq!(
        fetch,
        FetchOutcome::Completed {
            bytes_total: ALPHA.len() as u64
        }
    );
    assert_eq!(
        fs::read(&partial).expect("чтение"),
        ALPHA,
        "файл собран из partial"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Ревью PHOTO.1 находка 3: отмена ВНУТРИ выборки — не ветка входа, а цикл
/// копирования. Хук `on_chunk` выставляет флаг после первого записанного
/// блока; источник заведомо крупнее блока копирования (`COPY_CHUNK` в
/// download.rs), чтобы цикл реально выполнился до срабатывания флага.
/// Мутация-контроль: удалить возврат/sync внутри цикла копирования → тест
/// красен (отмена «проглотилась» бы — Completed вместо Cancelled).
#[test]
fn cancel_mid_copy_keeps_partial_and_resumes() {
    let sc = Scenario::new("cancel-mid-copy");
    let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(sc.source.dir.join("model.alpha"), &big).expect("крупный источник");
    let cancel = CancelFlag::new();
    let outcome = fetch_to_partial(
        &sc.source,
        "model.alpha",
        &sc.partial_dir,
        &cancel,
        Some(&|written: u64| {
            // Отмена ВНУТРИ копирования: после первого записанного блока.
            if written > 0 {
                cancel.cancel();
            }
        }),
    )
    .expect("отмена — не ошибка");
    let FetchOutcome::Cancelled { bytes_kept } = outcome else {
        panic!("ожидалась отмена ВНУТРИ цикла копирования, получено: {outcome:?}");
    };
    assert!(
        bytes_kept > 0,
        "блок уже записан — отмена сработала в цикле"
    );
    let kept_len = usize::try_from(bytes_kept).expect("смещение в пределах фикстуры");
    assert!(
        kept_len < big.len(),
        "источник прочитан не весь: {bytes_kept}"
    );
    let partial = partial_path(&sc.partial_dir, "model.alpha");
    let kept = fs::read(&partial).expect("чтение");
    assert_eq!(
        kept,
        &big[..kept_len],
        "сохранён префикс — материал докачки"
    );
    // Докачка после отмены: продолжает с сохранённого смещения, не с нуля.
    let fresh = CancelFlag::new();
    let done = fetch_to_partial(&sc.source, "model.alpha", &sc.partial_dir, &fresh, None)
        .expect("докачка");
    assert_eq!(
        done,
        FetchOutcome::Completed {
            bytes_total: big.len() as u64
        }
    );
    assert_eq!(
        fs::read(&partial).expect("чтение"),
        big,
        "файл собран из partial"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «докачка» — продолжение с длины partial, НЕ с нуля (canary:
/// чужой префикс выживает в итоговом файле — перезапись с нуля бы его стёрла).
#[test]
fn resume_appends_to_existing_partial_not_from_zero() {
    let sc = Scenario::new("resume-canary");
    fs::create_dir_all(&sc.partial_dir).expect("каталог partial");
    let partial = partial_path(&sc.partial_dir, "model.alpha");
    fs::write(&partial, b"XXXX").expect("canary");
    let fetch = fetch_to_partial(
        &sc.source,
        "model.alpha",
        &sc.partial_dir,
        &CancelFlag::new(),
        None,
    )
    .expect("докачка");
    assert_eq!(
        fetch,
        FetchOutcome::Completed {
            bytes_total: ALPHA.len() as u64
        }
    );
    let content = fs::read(&partial).expect("чтение");
    assert_eq!(
        content,
        [b"XXXX".to_vec(), ALPHA[4..].to_vec()].concat(),
        "докачка дописала с смещения, canary выжил (не с нуля)"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «докачка» на уровне пайплайна — partial с префиксом + проверка
/// хеша цельного файла: установка завершается успехом (докачка не ломает verify).
#[test]
fn pipeline_resume_from_prefix_partial_installs() {
    let sc = Scenario::new("resume-pipeline");
    fs::create_dir_all(&sc.partial_dir).expect("каталог partial");
    let partial = partial_path(&sc.partial_dir, "model.alpha");
    fs::write(&partial, &ALPHA[..6]).expect("префикс");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert_eq!(installed_ids(&outcome), ["model.alpha", "model.beta"]);
    assert_eq!(
        fs::read(sc.models_dir.join("model.alpha")).expect("цель"),
        ALPHA,
        "докачка + проверка + размещение — успех"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «повтор без дублей» — повторная установка того же комплекта не
/// дублирует файлы: `AlreadyInstalled`, цели не тронуты, лишних файлов нет.
#[test]
fn repeat_install_does_not_duplicate_files() {
    let sc = Scenario::new("repeat");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let first = install_kit(&sc.request(&plan, &cancel)).expect("первая установка");
    assert_eq!(installed_ids(&first), ["model.alpha", "model.beta"]);
    // После успешного размещения мог остаться partial от другого запуска.
    // Проверяем чистку реального остатка без повторного копирования модели.
    fs::write(partial_path(&sc.partial_dir, "model.alpha"), b"stale").expect("остаток");
    let cancel2 = CancelFlag::new();
    let second = install_kit(&sc.request(&plan, &cancel2)).expect("повтор");
    assert!(!second.failed && !second.cancelled);
    let second_ids: Vec<String> = second
        .results
        .iter()
        .map(|r| match r {
            ComponentOutcome::AlreadyInstalled { id, .. } => id.clone(),
            other => panic!("повтор: ожидался AlreadyInstalled, получено: {other:?}"),
        })
        .collect();
    assert_eq!(second_ids, ["model.alpha", "model.beta"]);
    assert_eq!(
        fs::read_dir(&sc.models_dir).expect("каталог целей").count(),
        2,
        "дублей нет"
    );
    assert_eq!(
        fs::read(sc.models_dir.join("model.alpha")).expect("цель"),
        ALPHA
    );
    assert_eq!(
        fs::read(sc.models_dir.join("model.beta")).expect("цель"),
        BETA
    );
    assert!(
        second
            .cleanup
            .entries()
            .iter()
            .any(|e| e.contains("model.alpha")),
        "неиспользованные partial'ы убраны с логом: {:?}",
        second.cleanup.entries()
    );
    assert!(!partial_path(&sc.partial_dir, "model.alpha").exists());
    let _ = fs::remove_dir_all(&sc.root);
}

/// Ревью PHOTO.1 находка 4: журнал чистки ДОЖИВАЕТ до диска, даже если
/// комплект прерван инфраструктурной ошибкой размещения. Сценарий: цель alpha
/// занята (`AlreadyInstalled` — частичный файл убирается с логом), затем
/// каталог плагинов заблокирован файлом → ошибка размещения прерывает
/// комплект; `installers-clean.log` содержит запись чистки.
/// Мутация-контроль: вернуть передачу ошибки через `?` до записи журнала
/// на диск → тест красен (журнал не записан).
#[test]
fn cleanup_log_persisted_before_place_error() {
    let sc = Scenario::new("cleanup-before-error");
    // Цель alpha уже занята (предустановлена): place → AlreadyInstalled.
    fs::create_dir_all(&sc.models_dir).expect("каталог целей");
    fs::write(sc.models_dir.join("model.alpha"), ALPHA).expect("цель-канарейка");
    // При повторе не создаём новый partial ради чистки, имитируем прежний остаток.
    fs::create_dir_all(&sc.partial_dir).expect("каталог partial");
    fs::write(partial_path(&sc.partial_dir, "model.alpha"), b"stale").expect("остаток");
    // Каталог плагинов заблокирован ФАЙЛОМ: create_dir_all провалится —
    // инфраструктурная ошибка размещения (PlaceError::CreateDir).
    fs::write(&sc.plugins_dir, b"blocker").expect("блокировка каталога плагинов");
    // Источник плагина: имя файла = id компонента (решение PHOTO.1).
    fs::write(sc.source.dir.join("plugin.gamma"), GAMMA).expect("фикстура gamma-плагина");
    // Фикстура: модель alpha (цель занята) + плагин gamma (размещение упадёт).
    let text = format!(
        r#"{{"catalog_version": 1, "updated": "2026-12-26", "kits": [
            {{"id": "ais.photo.cleanup", "function": "Images", "version": "1.0.0",
              "name": "Чистка перед ошибкой", "requires": [], "evidence": "тест PHOTO.1",
              "status": "verified-before", "components": [
                {{"id": "model.alpha", "name": "Alpha", "type": "model", "version": "1.0",
                  "license": "MIT", "source": "https://example.invalid/alpha",
                  "size_bytes": {}, "sha256": "{}", "platforms": ["windows-x64"],
                  "depends_on": [], "evidence": "тест"}},
                {{"id": "plugin.gamma", "name": "Gamma", "type": "plugin", "version": "1.0",
                  "license": "MIT", "source": "https://example.invalid/gamma",
                  "size_bytes": {}, "sha256": "{}", "platforms": ["windows-x64"],
                  "depends_on": [], "evidence": "тест"}}
              ]}}
        ]}}"#,
        ALPHA.len(),
        sha256_hex(ALPHA),
        GAMMA.len(),
        sha256_hex(GAMMA),
    );
    let catalog = CatalogData::parse(&text).expect("фикстура валидна");
    let plan = plan_for_kit(&catalog, "ais.photo.cleanup").expect("план");
    let cancel = CancelFlag::new();
    let err =
        install_kit(&sc.request(&plan, &cancel)).expect_err("ошибка размещения прерывает комплект");
    assert!(matches!(err, InstallError::Place { .. }), "{err}");
    // Журнал чистки записан на диск ДО передачи ошибки (находка 4).
    let log_text = fs::read_to_string(sc.log_dir.join("installers-clean.log"))
        .expect("журнал записан до передачи ошибки");
    assert!(log_text.contains("model.alpha.part"), "журнал: {log_text}");
    assert!(
        log_text.contains("удалён"),
        "журнал — об удалении: {log_text}"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Контракт: «отмена» на уровне пайплайна — флаг до установки: план не
/// начинается, временные и целевые файлы не создаются.
#[test]
fn cancel_before_install_touches_nothing() {
    let sc = Scenario::new("cancel-entry");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    cancel.cancel();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert!(outcome.cancelled);
    assert!(
        outcome.results.is_empty(),
        "отмена до результатов: результатов нет"
    );
    assert!(
        outcome.cleanup.is_empty(),
        "чистить нечего — ничего не создано"
    );
    let parts = match fs::read_dir(&sc.partial_dir) {
        Ok(entries) => entries.count(),
        Err(_) => 0,
    };
    assert_eq!(parts, 0, "частичных файлов нет");
    assert!(!sc.models_dir.exists(), "цели не создавались");
    let _ = fs::remove_dir_all(&sc.root);
}

/// Граница PHOTO.1: движок — многофайловый компонент (распаковка 4.6 отложена):
/// честный Failed с причиной, а не молчаливое «куда-то положили».
#[test]
fn engine_component_fails_honestly_until_unpack() {
    let sc = Scenario::new("engine-boundary");
    let text = fixture_catalog_text().replace(
        r#"{"id": "model.alpha", "name": "model.alpha", "type": "model","#,
        r#"{"id": "model.alpha", "name": "model.alpha", "type": "engine","#,
    );
    assert_ne!(text, fixture_catalog_text(), "подстановка должна сработать");
    let catalog = CatalogData::parse(&text).expect("фикстура валидна");
    let plan = plan_for_kit(&catalog, "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert!(outcome.failed);
    let reason = failed_reason(&outcome).expect("движок — честный провал");
    assert!(
        !sc.partial_dir.exists(),
        "неподдерживаемая распаковка должна выявляться до выборки"
    );
    assert!(
        reason.contains("4.6") || reason.contains("распаков"),
        "причина: {reason}"
    );
    assert!(
        !sc.models_dir.join("model.alpha").exists(),
        "никуда не положен"
    );
    assert!(
        !sc.models_dir.join("model.beta").exists(),
        "зависимый провалившегося движка не ставился"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Политика неизвестного хеша (решение PHOTO.1): хеш «unknown» — установка
/// продолжается, но результат честно помечен (не «проверено»); размер известен —
/// проверен.
#[test]
fn unknown_hash_installs_with_honest_flag() {
    let sc = Scenario::new("unknown-hash");
    let text = fixture_catalog_text().replace(
        &format!("\"sha256\": \"{}\"", sha256_hex(ALPHA)),
        "\"sha256\": \"unknown\"",
    );
    assert_ne!(text, fixture_catalog_text(), "подстановка должна сработать");
    let catalog = CatalogData::parse(&text).expect("фикстура валидна");
    let plan = plan_for_kit(&catalog, "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let outcome = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert_eq!(installed_ids(&outcome), ["model.alpha", "model.beta"]);
    let alpha = outcome
        .results
        .iter()
        .find_map(|r| match r {
            ComponentOutcome::Installed {
                id, verification, ..
            } if id == "model.alpha" => Some(verification.clone()),
            _ => None,
        })
        .expect("alpha установлен");
    assert_eq!(
        alpha.hash,
        HashStatus::Unknown,
        "хеш не проверен — статус честный, не Verified"
    );
    assert_eq!(
        alpha.size,
        SizeStatus::Verified,
        "размер из каталога проверен"
    );
    let _ = fs::remove_dir_all(&sc.root);
}

/// Фикстура источника: файлы компонентов лежат в каталоге источника по id
/// компонента (имя файла = id — решение PHOTO.1; у полей каталога нет имени
/// файла — вопрос conductora'у в отчёте).
#[test]
fn local_source_fixture_layout_is_by_component_id() {
    let sc = Scenario::new("source-layout");
    for name in ["model.alpha", "model.beta", "model.gamma"] {
        assert!(
            sc.source.dir.join(name).is_file(),
            "файл источника {name} на месте"
        );
    }
    let _ = fs::remove_dir_all(&sc.root);
}

#[test]
fn repeat_checked_models_need_no_source_or_transfer() {
    let sc = Scenario::new("offline-repeat");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let first = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert_eq!(installed_ids(&first), ["model.alpha", "model.beta"]);
    fs::rename(&sc.source.dir, sc.root.join("disconnected")).expect("источник отключён");
    let second = install_kit(&sc.request(&plan, &cancel)).expect("повтор");
    assert_eq!(second.results.len(), 2);
    assert!(
        second
            .results
            .iter()
            .all(|o| matches!(o, ComponentOutcome::AlreadyInstalled { .. }))
    );
    assert!(second.cleanup.is_empty());
    let _ = fs::remove_dir_all(&sc.root);
}

#[test]
fn repeat_checked_conflict_preserves_target_and_stops_dependents() {
    for known in [true, false] {
        let sc = Scenario::new("repeat-conflict");
        let mut plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
        if !known {
            plan.components[0].sha256 = None;
        }
        let target = sc.models_dir.join("model.alpha");
        fs::create_dir_all(&sc.models_dir).expect("каталог");
        let mut other = ALPHA.to_vec();
        other[0] ^= 1;
        fs::write(&target, &other).expect("чужой файл того же размера");
        let cancel = CancelFlag::new();
        let outcome = install_kit(&sc.request(&plan, &cancel)).expect("повтор");
        assert!(outcome.failed && !outcome.cancelled, "{outcome:?}");
        assert!(
            matches!(&outcome.results[..], [ComponentOutcome::Failed {id, reason}]
            if id == "model.alpha" && reason.contains("model.alpha"))
        );
        assert_eq!(fs::read(&target).expect("цель"), other);
        assert!(!sc.models_dir.join("model.beta").exists());
        assert!(!partial_path(&sc.partial_dir, "model.alpha").exists());
        let _ = fs::remove_dir_all(&sc.root);
    }
}

#[test]
fn repeat_checked_target_appearing_during_transfer_must_match() {
    let sc = Scenario::new("repeat-during");
    let plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    let cancel = CancelFlag::new();
    let mut request = sc.request(&plan, &cancel);
    let target = sc.models_dir.join("model.alpha");
    fs::create_dir_all(&sc.models_dir).expect("каталог");
    let publish = |_| fs::write(&target, b"other").expect("параллельная запись");
    request.on_chunk = Some(&publish);
    let outcome = install_kit(&request).expect("установка");
    assert!(outcome.failed);
    assert_eq!(fs::read(&target).expect("цель"), b"other");
    assert!(!sc.models_dir.join("model.beta").exists());
    let _ = fs::remove_dir_all(&sc.root);
}

#[test]
fn repeat_checked_unknown_hash_compares_local_source_even_after_resume() {
    let sc = Scenario::new("repeat-unknown");
    let mut plan = plan_for_kit(&fixture_catalog(), "ais.photo.fixture").expect("план");
    plan.components[0].sha256 = None;
    plan.components[0].size_bytes = None;
    let cancel = CancelFlag::new();
    fs::create_dir_all(&sc.partial_dir).expect("каталог partial");
    let mut old = ALPHA.to_vec();
    old[0] ^= 1;
    fs::write(partial_path(&sc.partial_dir, "model.alpha"), old).expect("устаревший partial");
    let first = install_kit(&sc.request(&plan, &cancel)).expect("установка");
    assert!(!first.failed);
    assert_eq!(
        fs::read(sc.models_dir.join("model.alpha")).expect("цель"),
        ALPHA
    );
    let second = install_kit(&sc.request(&plan, &cancel)).expect("повтор");
    assert!(matches!(
        second.results.first(),
        Some(ComponentOutcome::AlreadyInstalled { .. })
    ));
    fs::write(sc.source.dir.join("model.alpha"), b"changed").expect("замена источника");
    assert!(
        install_kit(&sc.request(&plan, &cancel))
            .expect("повтор")
            .failed
    );
    assert_eq!(
        fs::read(sc.models_dir.join("model.alpha")).expect("цель"),
        ALPHA
    );
    let _ = fs::remove_dir_all(&sc.root);
}
