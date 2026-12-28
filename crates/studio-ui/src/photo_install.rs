//! Панель установки фото-комплекта (PHOTO.2, H-план строка PHOTO).
//!
//! Текст и структура, без I/O и без gpui (прецедент чистого модуля —
//! [`storage_gate`](crate::storage_gate), ROOT R2.3). Вид — [`Shell`](crate::Shell)
//! в lib.rs; пайплайн — [`studio_installer::install`].
//!
//! Контракт (строка PHOTO): «Выбрать папку, показать состав и объём,
//! подтвердить, получить только зависимости фото...». Числа и хеши — из
//! проекции каталога ([`InstallPlan`]); `None` — честное «неизвестно»
//! («размер неизвестен», «хеш не проверен: неизвестен»), числа не выдумываются
//! (PACK-INVENTORY: у реальных кандидатов хеши/размеры не доказаны — решение
//! conductora'а PHOTO.2: UI обязан показать «хеш не проверен»).
//!
//! Состояния — план 6.3 (:837 «доступно / загрузка / ошибка»): [`Phase::Idle`]
//! (состав показан, ждёт подтверждения) / [`Phase::Downloading`] (выборка
//! идёт; прогресс — хук `on_chunk` [`studio_installer::download::fetch_to_partial`]
//! через [`studio_installer::install::InstallRequest::on_chunk`], additive
//! PHOTO.2 по решению conductora'а) / [`Phase::Done`] / [`Phase::Error`]
//! (причина дословно из ядра).

use studio_core::recipe::Kind;
use studio_installer::install::{ComponentOutcome, InstallOutcome};
use studio_installer::plan::{CatalogData, ComponentKind, InstallPlan, PlanComponent};
use studio_installer::verify::{HashStatus, SizeStatus, Verification};

/// Состояние панели установки (план :837: доступно / загрузка / ошибка).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Phase {
    /// Ожидание подтверждения: состав показан (или панель ещё пуста).
    #[default]
    Idle,
    /// Загрузка: выборка идёт (прогресс — хук `on_chunk`).
    Downloading,
    /// Итог: комплект установлен (включая «уже установлен» — повтор без дублей).
    Done,
    /// Ошибка: причина дословно из ядра (каталог / план / пайплайн).
    Error,
}

/// Фото-комплект каталога (функция `Images`) — выбор в панели.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitOption {
    /// Id комплекта: проекция [`studio_installer::plan::DataKit`] имени для
    /// человека не несёт — показывается id дословно (поле в ядро не добавляется
    /// ради показа; решение PHOTO.2 в decisions.md).
    pub id: String,
    /// Версия комплекта (semver из каталога).
    pub version: String,
}

/// Фото-комплекты (`Images`) в порядке каталога.
#[must_use]
pub fn photo_kits(catalog: &CatalogData) -> Vec<KitOption> {
    catalog
        .kits
        .iter()
        .filter(|kit| kit.function == Kind::Images)
        .map(|kit| KitOption {
            id: kit.id.clone(),
            version: kit.version.clone(),
        })
        .collect()
}

/// Строка состава для «показать состав и объём»: честный текст по компоненту.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRow {
    /// Имя для человека (каталог).
    pub name: String,
    /// Тип: модель / плагин / движок / скрипт.
    pub kind: &'static str,
    /// Версия или «версия неизвестна».
    pub version: String,
    /// Размер в байтах или «размер неизвестен».
    pub size: String,
    /// Хеш: сокращённый sha256 или «хеш не проверен: неизвестен».
    pub hash: String,
}

/// Префикс хеша для показа: 16 hex-символов достаточно, чтобы отличать
/// кандидатов; техническая константа отображения, НЕ параметр студии (правило
/// «числа только в конфиге» — о параметрах студии; прецедент констант-реализации
/// — `VERIFY_CHUNK` studio-installer, `AIS_LAYOUT_DIRS` studio-core).
const HASH_PREFIX: usize = 16;

/// Подпись типа компонента (русские имена — как в каталоге/плане).
#[must_use]
pub const fn kind_label(kind: ComponentKind) -> &'static str {
    match kind {
        ComponentKind::Model => "модель",
        ComponentKind::Plugin => "плагин",
        ComponentKind::Engine => "движок",
        ComponentKind::Script => "скрипт",
    }
}

/// Текст размера: честное «неизвестен», число не выдумывается.
#[must_use]
pub fn size_text(bytes: Option<u64>) -> String {
    bytes.map_or_else(|| "размер неизвестен".to_owned(), |n| format!("{n} байт"))
}

/// Текст хеша: сокращённый sha256 или честное «хеш не проверен: неизвестен»
/// (решение conductora'а PHOTO.2: неизвестный хеш — флаг в UI, не «проверено»).
#[must_use]
pub fn hash_text(sha256: Option<&str>) -> String {
    match sha256 {
        Some(hash) => {
            let end = HASH_PREFIX.min(hash.len());
            format!("sha256: {}…", &hash[..end])
        }
        None => "хеш не проверен: неизвестен".to_owned(),
    }
}

/// Строки состава в порядке плана (топологический — [`studio_installer::plan::plan_for_kit`]).
#[must_use]
pub fn plan_rows(plan: &InstallPlan) -> Vec<PlanRow> {
    plan.components.iter().map(row_of).collect()
}

fn row_of(component: &PlanComponent) -> PlanRow {
    PlanRow {
        name: component.name.clone(),
        kind: kind_label(component.kind),
        version: component
            .version
            .clone()
            .unwrap_or_else(|| "версия неизвестна".to_owned()),
        size: size_text(component.size_bytes),
        hash: hash_text(component.sha256.as_deref()),
    }
}

/// Итоговый объём.
///
/// Сумма заявляется ТОЛЬКО когда размеры известны у всех
/// ([`InstallPlan::total_size_bytes`]); иначе честная оговорка
/// ([`InstallPlan::unknown_size_ids`] — частичная сумма не заявляется как итог).
#[must_use]
pub fn total_text(plan: &InstallPlan) -> String {
    match plan.total_size_bytes {
        Some(total) => format!("Итого: {total} байт"),
        None if plan.unknown_size_ids.is_empty() => "Итог неизвестен".to_owned(),
        None => format!(
            "Итог неизвестен (размер не указан у: {})",
            plan.unknown_size_ids.join(", ")
        ),
    }
}

/// Строки результата установки: итог комплекта + по каждому компоненту факт
/// (установлен / уже установлен / отменён / провален) с честными флагами
/// проверки хеша и размера (молчаливого «проверено» нет).
#[must_use]
pub fn outcome_lines(outcome: &InstallOutcome) -> Vec<String> {
    let mut lines = vec![if outcome.cancelled {
        format!(
            "Комплект «{}»: отменён — остаток плана не начинался",
            outcome.kit_id
        )
    } else if outcome.failed {
        format!(
            "Комплект «{}»: провал компонента — остаток плана не начинался",
            outcome.kit_id
        )
    } else {
        format!("Комплект «{}»: установка завершена", outcome.kit_id)
    }];
    lines.extend(outcome.results.iter().map(result_line));
    lines
}

fn result_line(result: &ComponentOutcome) -> String {
    match result {
        ComponentOutcome::Installed {
            id, verification, ..
        } => {
            format!("{id} — установлен · {}", verification_text(verification))
        }
        ComponentOutcome::AlreadyInstalled { id, .. } => {
            format!("{id} — уже установлен: повтор без дублей")
        }
        ComponentOutcome::Cancelled { id, partial } => match partial {
            Some(_) => format!("{id} — отменён: частичный файл сохранён для докачки"),
            None => format!("{id} — отменён: откат с чисткой"),
        },
        ComponentOutcome::Failed { id, reason } => format!("{id} — провален: {reason}"),
    }
}

/// Что именно проверено в установленном компоненте: честные статусы
/// ([`Verification`] — хеш/размер могли быть неизвестны, флаг — в результат).
#[must_use]
pub fn verification_text(verification: &Verification) -> String {
    let hash = match verification.hash {
        HashStatus::Verified => "хеш проверен (sha256)",
        HashStatus::Unknown => "хеш не проверен: неизвестен",
    };
    let size = match verification.size {
        SizeStatus::Verified => "размер проверен",
        SizeStatus::Unknown => "размер не проверен: неизвестен",
    };
    format!("{hash} · {size} · файл {} байт", verification.actual_bytes)
}

/// Текст прогресса выборки.
///
/// Хук `on_chunk` вызывается после записи каждого блока с ТЕКУЩИМ смещением
/// ([`studio_installer::download::fetch_to_partial`]); смещение каждого
/// компонента начинается с нуля — подпись честна про то, что именно показывает
/// число (текущий файл / последняя выборка).
#[must_use]
pub fn progress_text(bytes: u64, downloading: bool) -> String {
    if downloading {
        format!("Загрузка: {bytes} байт (смещение текущего файла)")
    } else {
        format!("Выбрано из источника: {bytes} байт (последняя выборка)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_installer::download::CleanupLog;
    use studio_installer::install::InstallOutcome;
    use studio_installer::plan::CatalogData;
    use studio_installer::verify::{HashStatus, SizeStatus, Verification};

    /// Каталог-фикстура (тестовый код): фото-комплект + аудио-комплект.
    fn catalog_two_kits() -> CatalogData {
        let text = r#"{
            "catalog_version": 1,
            "updated": "2026-12-27",
            "kits": [
                { "id": "ais.photo.fixture", "function": "Images", "version": "1.0.0",
                  "requires": [], "components": [
                    { "id": "model.a", "name": "A", "type": "model", "version": "1.0",
                      "size_bytes": 10, "sha256": "unknown" } ] },
                { "id": "ais.audio.fixture", "function": "Audio", "version": "1.0.0",
                  "requires": [], "components": [
                    { "id": "model.b", "name": "B", "type": "model", "version": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown" } ] }
            ] }"#;
        CatalogData::parse(text).expect("фикстура валидна")
    }

    fn plan_known_total() -> InstallPlan {
        InstallPlan {
            kit_id: "ais.photo.fixture".to_owned(),
            kit_version: "1.0.0".to_owned(),
            function: Kind::Images,
            components: vec![PlanComponent {
                id: "model.a".to_owned(),
                name: "A".to_owned(),
                kind: ComponentKind::Model,
                version: Some("1.0".to_owned()),
                source: None,
                size_bytes: Some(10),
                sha256: Some("a".repeat(64)),
                depends_on: Vec::new(),
            }],
            total_size_bytes: Some(10),
            unknown_size_ids: Vec::new(),
        }
    }

    /// Фото-комплекты: только `Images`, id/версия дословно из каталога.
    #[test]
    fn photo_kits_filters_images_function() {
        let kits = photo_kits(&catalog_two_kits());
        assert_eq!(kits.len(), 1, "аудио-комплект не фото: {kits:?}");
        assert_eq!(kits[0].id, "ais.photo.fixture");
        assert_eq!(kits[0].version, "1.0.0");
    }

    /// Состав: неизвестные размер/версия/хеш — честный текст, числа не
    /// выдумываются; известный хеш — сокращённый префикс.
    #[test]
    fn plan_rows_show_honest_unknowns() {
        let plan = plan_known_total();
        let rows = plan_rows(&plan);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "A");
        assert_eq!(rows[0].kind, "модель");
        assert_eq!(rows[0].version, "1.0");
        assert_eq!(rows[0].size, "10 байт");
        assert!(
            rows[0].hash.starts_with("sha256: aaaa"),
            "префикс хеша: {}",
            rows[0].hash
        );
        assert!(rows[0].hash.ends_with('…'), "многоточие: {}", rows[0].hash);
        assert_eq!(hash_text(None), "хеш не проверен: неизвестен");
        assert_eq!(size_text(None), "размер неизвестен");
    }

    /// Итог: сумма — только когда все размеры известны; иначе оговорка
    /// (частичная сумма НЕ заявляется как итог — контракт [`InstallPlan`]).
    #[test]
    fn total_text_sum_only_when_all_known() {
        assert_eq!(total_text(&plan_known_total()), "Итого: 10 байт");
        let mut partial = plan_known_total();
        partial.total_size_bytes = None;
        partial.unknown_size_ids = vec!["model.a".to_owned(), "model.b".to_owned()];
        let text = total_text(&partial);
        assert!(text.contains("Итог неизвестен"), "{text}");
        assert!(text.contains("model.a, model.b"), "{text}");
    }

    /// Результат: факт по каждому компоненту + честный флаг «хеш не проверен»
    /// (решение conductora'а PHOTO.2); провал — причина дословно.
    #[test]
    fn outcome_lines_fact_and_flags() {
        let outcome = InstallOutcome {
            kit_id: "ais.photo.fixture".to_owned(),
            results: vec![
                ComponentOutcome::Installed {
                    id: "model.a".to_owned(),
                    target: "models\\model.a".into(),
                    verification: Verification {
                        hash: HashStatus::Unknown,
                        size: SizeStatus::Verified,
                        actual_bytes: 10,
                    },
                },
                ComponentOutcome::AlreadyInstalled {
                    id: "model.b".to_owned(),
                    target: "models\\model.b".into(),
                },
                ComponentOutcome::Failed {
                    id: "engine.comfyui".to_owned(),
                    reason: "причина ядра".to_owned(),
                },
            ],
            cancelled: false,
            failed: true,
            cleanup: CleanupLog::new(),
        };
        let lines = outcome_lines(&outcome);
        assert!(lines[0].contains("провал компонента"), "{}", lines[0]);
        assert!(lines[1].contains("установлен"), "{}", lines[1]);
        assert!(
            lines[1].contains("хеш не проверен: неизвестен"),
            "флаг неизвестного хеша: {}",
            lines[1]
        );
        assert!(lines[1].contains("размер проверен"), "{}", lines[1]);
        assert!(
            lines[2].contains("уже установлен: повтор без дублей"),
            "{}",
            lines[2]
        );
        assert!(lines[3].contains("провален: причина ядра"), "{}", lines[3]);
    }

    /// Прогресс: подпись честна про то, что показывает число (смещение
    /// текущей выборки; на каждом компоненте оно начинается с нуля).
    #[test]
    fn progress_text_labels_offset_honestly() {
        assert!(progress_text(64, true).starts_with("Загрузка: 64 байт"));
        assert!(progress_text(64, false).starts_with("Выбрано из источника: 64 байт"));
    }
}
