//! Подбор совместимых комплектов под профиль железа — PACK.2 (H-план, строка PACK).
//!
//! Контракт (дословно из H-плана): «Показать совместимые альтернативы и причины
//! отказа. Тесты слабого GPU, CPU, неизвестного железа, офлайна и нехватки места».
//! «Показать» на уровне библиотеки (UI — отдельный раунд) = данные движка:
//! вердикты по каждому комплекту каталога + причины отказа + список
//! совместимых альтернатив функции.
//!
//! Семантика (решения PACK.2 — `docs/decisions.md`):
//! - профиль [`HardwareProfile`]: ОС обязательна; VRAM/RAM/место — [`Measure`]
//!   (неизвестное ≠ ноль: неизвестное НЕ отвергает комплект, а помечает
//!   dimension как непроверенную); `online` — флаг сети.
//! - вердикт: `Rejected` (жёсткие провалы: ОС, X<Y по числам, offline×absent-now),
//!   `Unknown` (нет жёстких провалов, но какая-то dimension профиля неизвестна —
//!   комплект НЕ отвергается и НЕ рекомендуется), `Compatible` (всё проверено;
//!   `alternatives` — другие совместимые комплекты той же функции).
//! - честные оговорки (`notes`) — неизвестные требования каталога и статус
//!   absent-now при online: статус виден всегда, молчаливых вердиктов нет.
//! - VRAM — пик по очереди (VRAM-мьютекс, AGENTS.md корня:29); место на диске —
//!   сумма (файлы сосуществуют); RAM — максимум.
//!
//! Чистая функция без I/O; паник в либах нет (AGENTS.md корня).

use std::collections::{HashMap, HashSet};

use studio_core::recipe::Kind;

use crate::catalog::{Catalog, Kit, KitComponent, KitStatus, Measure};

/// Железо владельца: что студия знает (или честно НЕ знает) о машине.
///
/// Неизвестное поле — [`Measure::unknown`]: оно НЕ ноль и НЕ отказ, а
/// «проверка невозможна» (dimension уходит в [`Verdict::Unknown`]).
#[derive(Debug, Clone, PartialEq)]
pub struct HardwareProfile {
    /// Платформа студии-клиента (например `windows-x64`) — поле обязательное:
    /// сверяется с `platforms` каждого компонента.
    pub platform: String,
    /// VRAM видеокарты, ГБ (пик по очереди — VRAM-мьютекс).
    pub vram_gb: Measure<f64>,
    /// RAM, ГБ.
    pub ram_gb: Measure<f64>,
    /// Свободное место на диске, ГБ.
    pub free_disk_gb: Measure<f64>,
    /// Сеть доступна (скачивание возможно).
    pub online: bool,
}

impl HardwareProfile {
    /// Профиль с заданной ОС и флагом сети; числа — честное «неизвестно»
    /// (заполняет вызывающая сторона; неизвестное ≠ ноль).
    #[must_use]
    pub fn new(platform: &str, online: bool) -> Self {
        Self {
            platform: platform.to_owned(),
            vram_gb: Measure::unknown(),
            ram_gb: Measure::unknown(),
            free_disk_gb: Measure::unknown(),
            online,
        }
    }
}

/// Совместимая альтернатива той же функции (характеристики для выбора).
#[derive(Debug, Clone, PartialEq)]
pub struct Alternative {
    /// Id комплекта.
    pub kit_id: String,
    /// Имя комплекта.
    pub name: String,
    /// Версия комплекта (semver).
    pub version: String,
    /// Пик VRAM по очереди (known-компоненты; если ни одного — неизвестен).
    pub peak_vram_gb: Measure<f64>,
    /// Сумма места на диске (known-компоненты; если ни одного — неизвестна).
    pub disk_sum_gb: Measure<f64>,
}

/// Вердикт по комплекту: совместим / отказан с причинами / неизвестно.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// Совместим: все проверенные dimension прошли; `alternatives` — другие
    /// совместимые комплекты той же функции (контракт: «совместимые
    /// альтернативы»); `notes` — честные оговорки (неизвестные требования
    /// каталога, статус absent-now при online).
    Compatible {
        /// Альтернативы функции (пусто, если других совместимых нет).
        alternatives: Vec<Alternative>,
        /// Оговорки (могут быть пустыми — тогда совместимость полная).
        notes: Vec<String>,
    },
    /// Отказ: `reasons` — НЕПУСТЫЙ список человекочитаемых причин с числами
    /// профиля и каталога («VRAM не хватает X<Y ГБ», «ОС не совпадает»,
    /// «офлайн — скачать нельзя»); `notes` — оговорки.
    Rejected {
        /// Причины отказа (инвариант: непустой — проверяется тестами).
        reasons: Vec<String>,
        /// Оговорки.
        notes: Vec<String>,
    },
    /// Неизвестное железо: комплект НЕ отвергнут и НЕ рекомендован;
    /// `unverified` — какие измерения не удалось проверить (числа профиля
    /// неизвестны); `notes` — оговорки.
    Unknown {
        /// Непроверенные dimension с пояснением.
        unverified: Vec<String>,
        /// Оговорки.
        notes: Vec<String>,
    },
}

/// Вердикт по одному комплекту каталога.
#[derive(Debug, Clone, PartialEq)]
pub struct KitVerdict {
    /// Id комплекта.
    pub kit_id: String,
    /// Функция комплекта (Kind studio-core).
    pub function: Kind,
    /// Статус кандидата каталога (verified-before = «проверена ранее» —
    /// локальное присутствие предполагается; absent-now — отсутствует ныне;
    /// unknown-size — состав/размер не доказаны).
    pub status: KitStatus,
    /// Вердикт.
    pub verdict: Verdict,
}

/// Результат одного dimension-сверения.
enum DimOutcome {
    /// Жёсткий провал — причина отказа с числами.
    Fail(String),
    /// Проверка невозможна (профиль неизвестен) — в `unverified`.
    Unverified(String),
    /// Оговорка (неизвестно в каталоге) — в `notes`.
    Note(String),
    /// Dimension прошла.
    Ok,
}

/// Сверение числовой dimension: `profile` против нижней оценки требования
/// каталога (`kit`: пик/сумма/максимум по known-компонентам); `unknown_ids` —
/// компоненты с неизвестным значением (оговорка, не отказ).
fn check_dimension(
    dim: &str,
    profile: &Measure<f64>,
    kit: &Measure<f64>,
    unknown_ids: &[&str],
) -> DimOutcome {
    let unknowns = if unknown_ids.is_empty() {
        String::new()
    } else {
        format!("; неизвестно у компонентов: {}", unknown_ids.join(", "))
    };
    match (profile.get(), kit.get()) {
        (None, _) => DimOutcome::Unverified(format!(
            "{dim}: профиль неизвестен — проверка невозможна{}",
            match kit.get() {
                Some(p) => format!(" (требование каталога ≥ {p} ГБ)"),
                None => " (требование каталога неизвестно)".to_owned(),
            }
        )),
        (Some(x), Some(p)) if x < p => DimOutcome::Fail(format!(
            "{dim} не хватает: профиль {x} ГБ < требование {p} ГБ{unknowns}"
        )),
        (Some(x), Some(_)) => {
            if unknown_ids.is_empty() {
                DimOutcome::Ok
            } else {
                DimOutcome::Note(format!(
                    "{dim}: профиль {x} ГБ ≥ известному требованию;{unknowns} — итог может измениться"
                ))
            }
        }
        (Some(x), None) => DimOutcome::Note(format!(
            "{dim}: требование каталога неизвестно{unknowns}; профиль {x} ГБ — сравнение невозможно"
        )),
    }
}

/// Требования включают все обязательные комплекты той же функции.
/// Повтор ссылки и ромб зависимостей не увеличивают место на диске.
pub(crate) struct Requirements<'a> {
    pub(crate) kits: Vec<&'a Kit>,
    pub(crate) components: Vec<&'a KitComponent>,
}

pub(crate) fn requirements<'a>(
    root: &'a Kit,
    catalog: &'a Catalog,
) -> Result<Requirements<'a>, String> {
    let mut kits = Vec::new();
    let mut active = HashSet::new();
    let mut done = HashSet::new();
    let mut stack = vec![(root, false)];
    while let Some((kit, leaving)) = stack.pop() {
        if leaving {
            active.remove(&kit.id);
            done.insert(&kit.id);
            kits.push(kit);
            continue;
        }
        if done.contains(&kit.id) {
            continue;
        }
        if !active.insert(&kit.id) {
            return Err(format!("Цикл requires у {}. Проверьте каталог.", kit.id));
        }
        stack.push((kit, true));
        for id in kit.requires.iter().rev() {
            let other =
                catalog.kits.iter().find(|k| k.id == *id).ok_or_else(|| {
                    format!("Нет комплекта {id}. Проверьте requires у {}.", kit.id)
                })?;
            if other.function != root.function {
                return Err(format!(
                    "Комплект {id} относится к другой функции. Проверьте requires у {}.",
                    kit.id
                ));
            }
            stack.push((other, false));
        }
    }

    let mut files: HashMap<&str, &KitComponent> = HashMap::new();
    let mut components = Vec::new();
    for kit in &kits {
        // depends_on разрешается только внутри своего комплекта.
        let mut ready = HashSet::new();
        while ready.len() < kit.components.len() {
            let before = ready.len();
            for c in &kit.components {
                if ready.contains(&c.id) || !c.depends_on.iter().all(|dep| ready.contains(dep)) {
                    continue;
                }
                ready.insert(&c.id);
                if let Some(first) = files.insert(&c.id, c) {
                    if first.kind != c.kind
                        || first.license != c.license
                        || first.platforms != c.platforms
                        || first.version != c.version
                        || first.source != c.source
                        || first.sha256 != c.sha256
                        || first.size_bytes != c.size_bytes
                        || first.depends_on != c.depends_on
                        || first.disk_gb != c.disk_gb
                        || first.ram_gb != c.ram_gb
                        || first.vram_gb != c.vram_gb
                    {
                        return Err(format!(
                            "Разные описания файла {}. Проверьте комплект {}.",
                            c.id, kit.id
                        ));
                    }
                } else {
                    components.push(c);
                }
            }
            if ready.len() == before {
                return Err(format!(
                    "Не удалось упорядочить компоненты {}. Проверьте depends_on.",
                    kit.id
                ));
            }
        }
    }
    Ok(Requirements { kits, components })
}

/// Пик VRAM комплекта: максимум по известным `vram_gb` (модели грузятся по
/// очереди — VRAM-мьютекс) + id компонентов с неизвестным значением.
fn peak_vram<'a>(kit: &Requirements<'a>) -> (Measure<f64>, Vec<&'a str>) {
    let mut peak: Option<f64> = None;
    let mut unknown = Vec::new();
    for c in &kit.components {
        match c.vram_gb.get() {
            Some(v) => peak = Some(peak.map_or(*v, |cur| cur.max(*v))),
            None => unknown.push(c.id.as_str()),
        }
    }
    (peak.map_or_else(Measure::unknown, Measure::known), unknown)
}

/// Сумма места на диске: файлы сосуществуют, поэтому суммируем известное
/// (нижняя оценка) + id неизвестных.
fn disk_sum<'a>(kit: &Requirements<'a>) -> (Measure<f64>, Vec<&'a str>) {
    let mut sum: Option<f64> = None;
    let mut unknown = Vec::new();
    for c in &kit.components {
        match c.disk_gb.get() {
            Some(v) => sum = Some(sum.map_or(*v, |cur| cur + *v)),
            None => unknown.push(c.id.as_str()),
        }
    }
    (sum.map_or_else(Measure::unknown, Measure::known), unknown)
}

/// Максимум RAM: по известным `ram_gb` + id неизвестных.
fn ram_max<'a>(kit: &Requirements<'a>) -> (Measure<f64>, Vec<&'a str>) {
    let mut peak: Option<f64> = None;
    let mut unknown = Vec::new();
    for c in &kit.components {
        match c.ram_gb.get() {
            Some(v) => peak = Some(peak.map_or(*v, |cur| cur.max(*v))),
            None => unknown.push(c.id.as_str()),
        }
    }
    (peak.map_or_else(Measure::unknown, Measure::known), unknown)
}

/// Проверка ОС: платформа профиля должна быть в `platforms` каждого компонента.
fn check_platform(kit: &Kit, profile: &HardwareProfile, reasons: &mut Vec<String>) {
    for c in &kit.components {
        if !c.platforms.iter().any(|p| p == &profile.platform) {
            reasons.push(format!(
                "ОС не совпадает: компонент {} не объявляет платформу {} (объявлены: {})",
                c.id,
                profile.platform,
                c.platforms.join(", ")
            ));
        }
    }
}

/// Статус × онлайн: absent-now без сети — отказ (скачать нельзя); absent-now
/// с сетью — НЕ отказ (скачаем при установке), но статус виден в оговорках.
fn check_status(
    kit: &Kit,
    profile: &HardwareProfile,
    reasons: &mut Vec<String>,
    notes: &mut Vec<String>,
) {
    match kit.status {
        KitStatus::AbsentNow if !profile.online => reasons.push(
            "офлайн: статус комплекта absent-now — компоненты сейчас отсутствуют \
             локально, скачать при online=false нельзя"
                .to_owned(),
        ),
        KitStatus::AbsentNow => notes.push(
            "статус absent-now: компоненты сейчас отсутствуют локально — \
             загрузка произойдёт при установке"
                .to_owned(),
        ),
        KitStatus::UnknownSize => notes.push(
            "статус unknown-size: состав/размер не доказаны — числа каталога \
             могут быть неполными"
                .to_owned(),
        ),
        KitStatus::VerifiedBefore => {}
    }
}

/// Сборка вердикта по одному комплекту (альтернативы — вторым проходом
/// [`select_kits`], там нужны вердикты всех комплектов).
fn verdict_for(kit: &Requirements<'_>, profile: &HardwareProfile) -> Verdict {
    let mut reasons: Vec<String> = Vec::new();
    let mut unverified: Vec<String> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    for required in &kit.kits {
        check_platform(required, profile, &mut reasons);
        check_status(required, profile, &mut reasons, &mut notes);
    }

    let (vram, vram_unknown) = peak_vram(kit);
    let (ram, ram_unknown) = ram_max(kit);
    let (disk, disk_unknown) = disk_sum(kit);

    for outcome in [
        check_dimension("VRAM", &profile.vram_gb, &vram, &vram_unknown),
        check_dimension("RAM", &profile.ram_gb, &ram, &ram_unknown),
        check_dimension(
            "место на диске",
            &profile.free_disk_gb,
            &disk,
            &disk_unknown,
        ),
    ] {
        match outcome {
            DimOutcome::Fail(r) => reasons.push(r),
            DimOutcome::Unverified(u) => unverified.push(u),
            DimOutcome::Note(n) => notes.push(n),
            DimOutcome::Ok => {}
        }
    }

    if !reasons.is_empty() {
        Verdict::Rejected { reasons, notes }
    } else if !unverified.is_empty() {
        Verdict::Unknown { unverified, notes }
    } else {
        Verdict::Compatible {
            alternatives: Vec::new(),
            notes,
        }
    }
}

fn alternative_for(kit: &Kit, needs: &Requirements<'_>) -> Alternative {
    let (vram, _) = peak_vram(needs);
    let (disk, _) = disk_sum(needs);
    Alternative {
        kit_id: kit.id.clone(),
        name: kit.name.clone(),
        version: kit.version.clone(),
        peak_vram_gb: vram,
        disk_sum_gb: disk,
    }
}

/// Подбор: вердикт по КАЖДОМУ комплекту каталога + совместимые альтернативы
/// функции. Чистая функция — без I/O и без состояния.
///
/// Инварианты (проверяются тестами): у [`Verdict::Rejected`] `reasons` непуст;
/// у [`Verdict::Compatible`] `alternatives` — все совместимые комплекты той же
/// функции; у [`Verdict::Unknown`] `unverified` — какие измерения не проверены.
#[must_use]
pub fn select_kits(catalog: &Catalog, profile: &HardwareProfile) -> Vec<KitVerdict> {
    let mut verdicts: Vec<KitVerdict> = Vec::with_capacity(catalog.kits.len());
    let mut compatible = Vec::new();
    for kit in &catalog.kits {
        let verdict = match requirements(kit, catalog) {
            Ok(needs) => {
                let v = verdict_for(&needs, profile);
                if matches!(v, Verdict::Compatible { .. }) {
                    compatible.push((kit.function, alternative_for(kit, &needs)));
                }
                v
            }
            Err(reason) => Verdict::Rejected {
                reasons: vec![reason],
                notes: Vec::new(),
            },
        };
        verdicts.push(KitVerdict {
            kit_id: kit.id.clone(),
            function: kit.function,
            status: kit.status,
            verdict,
        });
    }
    for result in &mut verdicts {
        if let Verdict::Compatible { alternatives, .. } = &mut result.verdict {
            *alternatives = compatible
                .iter()
                .filter(|(function, alt)| {
                    *function == result.function && alt.kit_id != result.kit_id
                })
                .map(|(_, alt)| alt.clone())
                .collect();
        }
    }
    verdicts
}
