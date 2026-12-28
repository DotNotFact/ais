//! Разрешение зависимостей фото и план установки (PHOTO.1; тикеты 4.5–4.6).
//!
//! H-план (строка PHOTO): «Выбрать папку, показать состав и объём, подтвердить,
//! получить только зависимости фото». На уровне библиотеки (UI-поток — раунд
//! PHOTO.2) это два шага:
//! - разрешение: комплект фото → компоненты, которые НУЖНО скачать (комплект →
//!   `components` → `depends_on`/`requires` из каталога); компоненты других
//!   функций (аудио/видео/LLM) в план не попадают;
//! - план: состав (имя/версия/размер/хеш/источник) + суммарный объём; неизвестное
//!   — честное `unknown` (PACK-INVENTORY: размеры/хеши реальных кандидатов не
//!   доказаны НИГДЕ — числа не выдумываются).
//!
//! Граница каталога: владелец схемы — `studio-market` (`docs/catalog-format.md`);
//! installer НЕ зависит от этого крейта (граница installer → core только,
//! `docs/dep-graph.md`; ребро market → installer зарезервировано тикетом 7.3),
//! поэтому модуль — проекция (адаптер) JSON каталога: читает только поля, нужные
//! для установки. Правила схемы дублируются лишь там, где без них установка
//! невозможна: литерал `unknown` / null — ошибка разбора (PACK.1 (д)) и sha256 —
//! 64 hex или `unknown`. Полная валидация (`validate_catalog`) — работа market.
//!
//! Чистые функции без I/O (кроме [`CatalogData::load`]); паник в либах нет
//! (AGENTS.md корня). Ошибки — thiserror, «что случилось + что сделать».

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Deserialize;
use studio_core::recipe::Kind;
use thiserror::Error;

/// Версия схемы каталога, которую поддерживает проекция installer'а.
///
/// Владелец — `studio-market` (`SCHEMA_VERSION`, `docs/catalog-format.md`);
/// несоответствие — честная ошибка (читатель отклоняет непонятную версию, PACK.1).
pub const SUPPORTED_CATALOG_VERSION: u32 = 1;

/// Литерал явного «неизвестно» (PACK.1: неизвестное — `"unknown"`, null — ошибка).
const UNKNOWN: &str = "unknown";

/// Ошибки плана: «что случилось + что сделать» (правила крейта studio-installer).
#[derive(Debug, Error)]
pub enum PlanError {
    /// Файл не читается: проверить путь и права.
    #[error("каталог не читается ({path}): {reason}")]
    Io {
        /// Путь файла.
        path: String,
        /// Причина ОС.
        reason: String,
    },
    /// JSON не разбирается (в т.ч. null в поле, где допустимо только значение
    /// или `"unknown"`): исправить файл каталога.
    #[error(
        "каталог не разбирается как JSON (null недопустим — неизвестное пишется литералом \"unknown\"): {0}"
    )]
    Parse(String),
    /// Версия схемы не поддерживается: обновить студию или каталог.
    #[error(
        "непонятная версия схемы каталога: {0} (проекция installer поддерживает {SUPPORTED_CATALOG_VERSION})"
    )]
    UnsupportedVersion(u32),
    /// Комплекта нет в каталоге: проверить id (данные каталога — не предмет этого крейта).
    #[error("комплект {0} не найден в каталоге: проверить id комплекта")]
    KitNotFound(String),
    /// Ссылка зависимости не разрешается: исправить id в `requires`/`depends_on`.
    #[error(
        "зависимость {dependency} у {owner} не разрешается в каталоге: исправить id (формат — docs/catalog-format.md)"
    )]
    UnresolvedDependency {
        /// Id зависимости (комплекта или компонента).
        dependency: String,
        /// Кто ссылается.
        owner: String,
    },
    /// Цикл зависимостей: порядок установки не построить — исправить данные каталога.
    #[error("цикл зависимостей ({0}): порядок установки не построить; исправить данные каталога")]
    DependencyCycle(String),
    /// Зависимость ведёт в комплект ДРУГОЙ функции: план берёт компоненты одной
    /// функции («только зависимости фото») — исправить данные каталога.
    #[error(
        "комплект {kit} (функция {function:?}) зависит от комплекта {other} другой функции ({other_function:?}): в план входит одна функция; исправить данные каталога"
    )]
    CrossFunctionDependency {
        /// Комплект-корень (функция плана).
        kit: String,
        /// Комплект-зависимость другой функции.
        other: String,
        /// Функция корня.
        function: Kind,
        /// Функция чужого комплекта.
        other_function: Kind,
    },
    /// Хеш не sha256: исправить данные каталога (64 hex-символа или `unknown`).
    #[error(
        "хеш {hash} у {owner} не sha256 (64 hex-символа) и не \"unknown\": исправить данные каталога"
    )]
    BadHash {
        /// Неправильный хеш.
        hash: String,
        /// Владелец хеша (id компонента).
        owner: String,
    },
}

/// Поле «значение или неизвестно»: `None` — литерал `"unknown"`. Семантика
/// десериализации повторяет PACK.1 (null — ошибка разбора): `Measure<T>` market
/// не заимствуется — граница installer → market запрещена (владелец схемы —
/// market, `docs/catalog-format.md` §4); дубль минимален и задокументирован
/// в `docs/decisions.md` (запись PHOTO.1).
fn deser_unknown_or<'de, T, D>(deserializer: D) -> Result<Option<T>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    // Промежуточный serde_json::Value допустим: крейт читает только JSON-каталог
    // (прецедент — ручные serde-импл `Measure` в studio-market).
    let value = serde_json::Value::deserialize(deserializer)?;
    if value.is_null() {
        return Err(serde::de::Error::custom(
            "null недопустим: неизвестное пишется литералом \"unknown\"",
        ));
    }
    if value.as_str() == Some(UNKNOWN) {
        return Ok(None);
    }
    T::deserialize(value)
        .map(Some)
        .map_err(|e| serde::de::Error::custom(format!("ожидалось значение или \"{UNKNOWN}\": {e}")))
}

/// Тип компонента — проекция поля `type` схемы каталога (владелец — studio-market).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ComponentKind {
    /// Модель (веса).
    Model,
    /// Движок (`ComfyUI`, TTS, Blender, Ollama).
    Engine,
    /// Плагин/нода.
    Plugin,
    /// Скрипт студии.
    Script,
}

/// Компонент каталога — проекция: только поля, нужные для установки.
///
/// Hardware-поля (GPU/VRAM/RAM/место/ОС) и `license` в план не входят:
/// подбор совместимости — `studio-market::selection` (PACK.2), гейт `LicenseOk` —
/// тикет 7.2 (`checks.rs`), точка вставки — [`crate::install::install_component`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DataComponent {
    /// Уникальный id внутри комплекта (цели ссылок `depends_on`).
    pub id: String,
    /// Имя для человека.
    pub name: String,
    /// Тип компонента.
    #[serde(rename = "type")]
    pub kind: ComponentKind,
    /// Версия upstream («0.37», «large-v3») или `unknown`.
    #[serde(default, deserialize_with = "deser_unknown_or")]
    pub version: Option<String>,
    /// Источник: URL/репозиторий или `unknown` (личных путей в данных нет — PACK.1 (б)).
    #[serde(default, deserialize_with = "deser_unknown_or")]
    pub source: Option<String>,
    /// Размер в байтах или `unknown` (числа не выдумываются — PACK-INVENTORY).
    #[serde(default, deserialize_with = "deser_unknown_or")]
    pub size_bytes: Option<u64>,
    /// sha256 (64 hex) или `unknown`.
    #[serde(default, deserialize_with = "deser_unknown_or")]
    pub sha256: Option<String>,
    /// Зависимости от ДРУГИХ компонентов этого же комплекта (id).
    #[serde(default)]
    pub depends_on: Vec<String>,
}

/// Комплект каталога — проекция: только поля, нужные для плана установки.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DataKit {
    /// Уникальный id: `ais.<функция>.<имя>`.
    pub id: String,
    /// Функция комплекта — [`Kind`] studio-core (единственный источник имён).
    pub function: Kind,
    /// Версия комплекта (semver; сравнение версий — тикет 7.3, здесь только данные).
    pub version: String,
    /// Зависимости от ДРУГИХ комплектов каталога (id).
    #[serde(default)]
    pub requires: Vec<String>,
    /// Компоненты комплекта.
    pub components: Vec<DataComponent>,
}

/// Каталог как данные для установщика: проекция JSON (владелец схемы — market).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogData {
    /// Версия схемы (см. [`SUPPORTED_CATALOG_VERSION`]).
    pub catalog_version: u32,
    /// Комплекты.
    pub kits: Vec<DataKit>,
}

/// Компонент плана установки: состав для «показать состав и объём» (PHOTO.2 — UI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanComponent {
    /// Id компонента каталога (он же имя файла в источнике и в целевом месте).
    pub id: String,
    /// Имя для человека.
    pub name: String,
    /// Тип компонента (размещение — [`crate::place::target_dir_for`]).
    pub kind: ComponentKind,
    /// Версия upstream или `None` (честное «неизвестно»).
    pub version: Option<String>,
    /// Источник (URL/репозиторий) или `None`.
    pub source: Option<String>,
    /// Размер в байтах или `None` (неизвестен — числа не выдумываются).
    pub size_bytes: Option<u64>,
    /// sha256 (64 hex) или `None`: проверка — [`crate::verify::verify_file`],
    /// политика неизвестного хеша — [`crate::install`] (решение PHOTO.1 в decisions.md).
    pub sha256: Option<String>,
    /// Зависимости от компонентов того же плана (порядок установки — топологический).
    pub depends_on: Vec<String>,
}

/// План установки комплекта: состав + суммарный объём (для UI PHOTO.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallPlan {
    /// Id комплекта-корня.
    pub kit_id: String,
    /// Версия комплекта (semver из каталога).
    pub kit_version: String,
    /// Функция плана (единственная в замыкании — [`plan_for_kit`]).
    pub function: Kind,
    /// Компоненты в порядке установки: сначала комплекты `requires`, затем
    /// компоненты в топологическом порядке `depends_on` (стабильно: при равенстве
    /// — порядок объявления каталога).
    pub components: Vec<PlanComponent>,
    /// Суммарный объём: `Some` — только если размеры ИЗВЕСТНЫ у всех компонентов
    /// (сумма); `None` — хотя бы у одного компонент размер неизвестен. Частичная
    /// сумма НЕ заявляется как итог: UI не должен показывать нижнюю оценку как
    /// «объём» (оговорка — [`InstallPlan::unknown_size_ids`]).
    pub total_size_bytes: Option<u64>,
    /// Id компонентов с неизвестным размером (честная оговорка для UI: объём
    /// неполный; у реальных кандидатов PACK-INVENTORY размеры не доказаны).
    pub unknown_size_ids: Vec<String>,
}

/// sha256: ровно 64 шестнадцатеричных символа (правило схемы — `docs/catalog-format.md` §3;
/// проверка дословно как `is_sha256` загрузчика studio-market).
fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Один переносимый идентификатор файла. Запрещены также имена устройств Windows.
pub(crate) fn file_id(id: &str) -> Result<(), PlanError> {
    let stem = id
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|suffix| {
                suffix.len() == 1 && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        });
    if id.is_empty()
        || id.starts_with('.')
        || id.ends_with('.')
        || device
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(PlanError::Parse("недопустимое имя файла компонента".into()));
    }
    Ok(())
}

impl InstallPlan {
    /// Компонент, для которого недостаточно копирования одного файла.
    #[must_use]
    pub fn requires_unpack(&self) -> Option<&PlanComponent> {
        self.components
            .iter()
            .find(|item| matches!(item.kind, ComponentKind::Engine | ComponentKind::Script))
    }
}

impl CatalogData {
    /// Загрузчик: путь к JSON-файлу каталога → [`CatalogData`] или ошибка.
    ///
    /// # Errors
    /// [`PlanError::Io`], [`PlanError::Parse`], [`PlanError::UnsupportedVersion`]
    /// или [`PlanError::BadHash`] (хеши проверяются при разборе — fail-fast).
    pub fn load(path: &Path) -> Result<Self, PlanError> {
        let text = std::fs::read_to_string(path).map_err(|e| PlanError::Io {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        Self::parse(&text)
    }

    /// Загрузчик: текст JSON → [`CatalogData`] или ошибка.
    ///
    /// # Errors
    /// [`PlanError::Parse`], [`PlanError::UnsupportedVersion`] или [`PlanError::BadHash`].
    pub fn parse(text: &str) -> Result<Self, PlanError> {
        let catalog: Self =
            serde_json::from_str(text).map_err(|e| PlanError::Parse(e.to_string()))?;
        if catalog.catalog_version != SUPPORTED_CATALOG_VERSION {
            return Err(PlanError::UnsupportedVersion(catalog.catalog_version));
        }
        for kit in &catalog.kits {
            let mut ids = std::collections::HashSet::new();
            for component in &kit.components {
                file_id(&component.id)?;
                if !ids.insert(component.id.to_ascii_lowercase()) {
                    return Err(PlanError::Parse("повтор имени файла в комплекте".into()));
                }
                if let Some(hash) = &component.sha256 {
                    if !is_sha256(hash) {
                        return Err(PlanError::BadHash {
                            hash: hash.clone(),
                            owner: format!("{}:{}", kit.id, component.id),
                        });
                    }
                }
            }
        }
        Ok(catalog)
    }
}

/// Замыкание комплектов: корень + `requires` (транзитивно, в порядке обхода).
///
/// `requires` на комплект ДРУГОЙ функции — ошибка данных
/// ([`PlanError::CrossFunctionDependency`]): инвариант «в план входит одна
/// функция» («только зависимости фото» — H-план PHOTO), а не молчаливое
/// включение чужих компонентов.
fn closure_kits<'a>(
    catalog: &'a CatalogData,
    root: &'a DataKit,
) -> Result<Vec<&'a DataKit>, PlanError> {
    let mut closure: Vec<&DataKit> = vec![root];
    let mut seen: HashSet<&str> = HashSet::from([root.id.as_str()]);
    // Граница обхода растёт при добавлении транзитивных зависимостей.
    let mut i = 0;
    while i < closure.len() {
        for dep in &closure[i].requires {
            let other = catalog
                .kits
                .iter()
                .find(|kit| kit.id == *dep)
                .ok_or_else(|| PlanError::UnresolvedDependency {
                    dependency: (*dep).clone(),
                    owner: closure[i].id.clone(),
                })?;
            if other.function != root.function {
                return Err(PlanError::CrossFunctionDependency {
                    kit: closure[i].id.clone(),
                    other: other.id.clone(),
                    function: root.function,
                    other_function: other.function,
                });
            }
            if seen.insert(other.id.as_str()) {
                closure.push(other);
            }
        }
        i += 1;
    }
    Ok(closure)
}

/// Топологический порядок комплектов (Kahn): требуемый комплект — раньше
/// зависящего; при равенстве — порядок объявления каталога (детерминизм).
/// Цикл `requires` (валидатор market его не отвергает) — честная ошибка,
/// а не вечный цикл.
fn order_kits<'a>(closure: &[&'a DataKit]) -> Result<Vec<&'a DataKit>, PlanError> {
    let mut order: Vec<&DataKit> = Vec::with_capacity(closure.len());
    let mut placed: HashSet<&str> = HashSet::new();
    while order.len() < closure.len() {
        let mut progressed = false;
        for kit in closure {
            if placed.contains(kit.id.as_str()) {
                continue;
            }
            if kit.requires.iter().all(|dep| placed.contains(dep.as_str())) {
                placed.insert(kit.id.as_str());
                order.push(*kit);
                progressed = true;
            }
        }
        if !progressed {
            let stuck: Vec<&str> = closure
                .iter()
                .map(|kit| kit.id.as_str())
                .filter(|id| !placed.contains(id))
                .collect();
            return Err(PlanError::DependencyCycle(stuck.join(", ")));
        }
    }
    Ok(order)
}

/// Компоненты комплекта в порядке установки: валидация ссылок `depends_on`
/// (в рамках своего комплекта) + топологический порядок (Kahn; при равенстве —
/// порядок объявления каталога). Цикл — [`PlanError::DependencyCycle`].
fn order_components(kit: &DataKit) -> Result<Vec<&DataComponent>, PlanError> {
    for component in &kit.components {
        for dep in &component.depends_on {
            if dep == &component.id || !kit.components.iter().any(|c| &c.id == dep) {
                return Err(PlanError::UnresolvedDependency {
                    dependency: dep.clone(),
                    owner: format!("{}:{}", kit.id, component.id),
                });
            }
        }
    }
    let mut ordered: Vec<&DataComponent> = Vec::with_capacity(kit.components.len());
    let mut done: HashSet<&str> = HashSet::new();
    while ordered.len() < kit.components.len() {
        let mut progressed = false;
        for component in &kit.components {
            if done.contains(component.id.as_str()) {
                continue;
            }
            if component
                .depends_on
                .iter()
                .all(|dep| done.contains(dep.as_str()))
            {
                done.insert(component.id.as_str());
                ordered.push(component);
                progressed = true;
            }
        }
        if !progressed {
            // Продвижения нет, а компоненты остались — цикл depends_on.
            let stuck: Vec<&str> = kit
                .components
                .iter()
                .map(|c| c.id.as_str())
                .filter(|id| !done.contains(id))
                .collect();
            return Err(PlanError::DependencyCycle(stuck.join(", ")));
        }
    }
    Ok(ordered)
}

/// Компонент каталога → компонент плана (перенос данных без изменений).
fn plan_component(component: &DataComponent) -> PlanComponent {
    PlanComponent {
        id: component.id.clone(),
        name: component.name.clone(),
        kind: component.kind,
        version: component.version.clone(),
        source: component.source.clone(),
        size_bytes: component.size_bytes,
        sha256: component.sha256.clone(),
        depends_on: component.depends_on.clone(),
    }
}

/// Разрешение зависимостей: комплект → компоненты плана установки.
///
/// Замыкание: комплект-корень + комплекты `requires` (транзитивно) + компоненты
/// `depends_on` (внутри комплекта) — [`closure_kits`]/[`order_components`].
/// Инвариант «только зависимости фото»: в план входят компоненты комплектов
/// ОДНОЙ функции — `requires` на комплект другой функции есть ошибка данных
/// ([`PlanError::CrossFunctionDependency`]), а не молчаливое включение чужих
/// компонентов. Порядок установки: комплекты `requires` — раньше зависящего;
/// компоненты — топологически по `depends_on` (цикл —
/// [`PlanError::DependencyCycle`]; валидатор market циклы не отвергает).
///
/// # Errors
/// [`PlanError::KitNotFound`], [`PlanError::UnresolvedDependency`],
/// [`PlanError::CrossFunctionDependency`] или [`PlanError::DependencyCycle`].
pub fn plan_for_kit(catalog: &CatalogData, kit_id: &str) -> Result<InstallPlan, PlanError> {
    let root = catalog
        .kits
        .iter()
        .find(|kit| kit.id == kit_id)
        .ok_or_else(|| PlanError::KitNotFound(kit_id.to_owned()))?;
    let kit_order = order_kits(&closure_kits(catalog, root)?)?;
    let mut components: Vec<PlanComponent> = Vec::new();
    let mut unknown_size_ids: Vec<String> = Vec::new();
    let mut total: Option<u64> = None;
    let mut all_sizes_known = true;
    let mut files: HashMap<&str, &DataComponent> = HashMap::new();
    for kit in &kit_order {
        for component in order_components(kit)? {
            file_id(&component.id)?;
            // В источнике и на диске id задаёт один файл. Названия карточек
            // могут отличаться, но две разные версии нельзя тихо объединить.
            if let Some(first) = files.insert(&component.id, component) {
                if first.kind != component.kind
                    || first.version != component.version
                    || first.source != component.source
                    || first.sha256 != component.sha256
                    || first.size_bytes != component.size_bytes
                    || first.depends_on != component.depends_on
                {
                    return Err(PlanError::UnresolvedDependency {
                        dependency: format!("{} (конфликт описаний файла)", component.id),
                        owner: kit.id.clone(),
                    });
                }
                continue;
            }
            if let Some(size) = component.size_bytes {
                total = Some(total.unwrap_or(0).checked_add(size).ok_or_else(|| {
                    PlanError::Parse(format!("объём комплекта {kit_id} превышает диапазон u64"))
                })?);
            } else {
                all_sizes_known = false;
                unknown_size_ids.push(component.id.clone());
            }
            components.push(plan_component(component));
        }
    }
    Ok(InstallPlan {
        kit_id: root.id.clone(),
        kit_version: root.version.clone(),
        function: root.function,
        components,
        // Честный итог: частичная сумма НЕ заявляется как объём (см. документацию
        // поля): неизвестен хотя бы один размер — total_size_bytes = None.
        total_size_bytes: all_sizes_known.then_some(total.unwrap_or(0)),
        unknown_size_ids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Фикстура с рёбрами `depends_on` (тестовый код, НЕ данные каталога):
    /// порядок объявления — model.b, engine.test, model.a; рёбра: b → a → engine.
    /// Ожидаемый порядок установки: engine.test, model.a, model.b.
    fn fixture_with_edges() -> String {
        format!(
            r#"{{"catalog_version": {SUPPORTED_CATALOG_VERSION}, "updated": "2026-12-26", "kits": [
                {{"id": "ais.photo.test", "function": "Images", "version": "1.0.0", "name": "Фото-тест",
                  "requires": [], "evidence": "тест", "status": "verified-before", "components": [
                    {{"id": "model.b", "name": "B", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": 300, "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": ["model.a"], "evidence": "тест"}},
                    {{"id": "engine.test", "name": "E", "type": "engine", "version": "0.1", "source": "unknown",
                      "size_bytes": 100, "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}},
                    {{"id": "model.a", "name": "A", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": ["engine.test"], "evidence": "тест"}}
                  ]}}
            ]}}"#
        )
    }

    /// Минимальный каталог для тестов «комплект не найден» и разбора.
    fn minimal_catalog() -> CatalogData {
        CatalogData::parse(&fixture_with_edges()).expect("фикстура валидна")
    }

    #[test]
    fn plan_lists_components_in_dependency_order() {
        // Порядок установки: зависимости — раньше зависимого; при равенстве —
        // порядок объявления каталога (стабильность: повтор даёт тот же порядок).
        let catalog = minimal_catalog();
        let plan = plan_for_kit(&catalog, "ais.photo.test").expect("план строится");
        let ids: Vec<&str> = plan.components.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            ["engine.test", "model.a", "model.b"],
            "порядок: {ids:?}"
        );
        let plan2 = plan_for_kit(&catalog, "ais.photo.test").expect("повтор");
        assert_eq!(plan, plan2, "разрешение детерминировано");
    }

    #[test]
    fn total_size_sums_known_and_reports_unknown_honestly() {
        // Неизвестный размер — честная оговорка; частичная сумма НЕ заявлена
        // как итог (числа не выдумываются — PACK-INVENTORY).
        let catalog = minimal_catalog();
        let plan = plan_for_kit(&catalog, "ais.photo.test").expect("план строится");
        assert_eq!(
            plan.unknown_size_ids,
            ["model.a"],
            "неизвестный размер назван по id"
        );
        assert_eq!(
            plan.total_size_bytes, None,
            "хотя бы один размер неизвестен — итог не заявляется"
        );
        // Все размеры известны — сумма полная (100 + 300 + 7).
        let text = fixture_with_edges().replace("\"size_bytes\": \"unknown\"", "\"size_bytes\": 7");
        assert_ne!(text, fixture_with_edges(), "подстановка должна сработать");
        let catalog = CatalogData::parse(&text).expect("валиден");
        let plan = plan_for_kit(&catalog, "ais.photo.test").expect("план строится");
        assert_eq!(plan.total_size_bytes, Some(407), "100+300+7");
        assert!(plan.unknown_size_ids.is_empty(), "неизвестных размеров нет");
    }

    #[test]
    fn requires_to_unknown_kit_is_an_error() {
        // Ссылка requires в несуществующий комплект — ошибка данных, а не тихий пропуск.
        let text = fixture_with_edges().replace(
            r#""requires": [], "evidence": "тест""#,
            r#""requires": ["ais.video.missing"], "evidence": "тест""#,
        );
        assert_ne!(text, fixture_with_edges(), "подстановка должна сработать");
        let catalog = CatalogData::parse(&text).expect("синтаксис валиден");
        assert!(matches!(
            plan_for_kit(&catalog, "ais.photo.test").unwrap_err(),
            PlanError::UnresolvedDependency { .. }
        ));
    }

    #[test]
    fn requires_of_other_function_is_rejected() {
        // «Только зависимости фото»: requires на Videos-комплект — ошибка
        // данных, а не молчаливое включение чужих компонентов в план.
        let text = format!(
            r#"{{"catalog_version": {SUPPORTED_CATALOG_VERSION}, "updated": "2026-12-26", "kits": [
                {{"id": "ais.photo.test", "function": "Images", "version": "1.0.0", "name": "Фото",
                  "requires": ["ais.video.test"], "evidence": "тест", "status": "verified-before",
                  "components": [{{"id": "m", "name": "M", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}}]}},
                {{"id": "ais.video.test", "function": "Videos", "version": "1.0.0", "name": "Видео",
                  "requires": [], "evidence": "тест", "status": "verified-before",
                  "components": [{{"id": "v", "name": "V", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}}]}}
            ]}}"#
        );
        let catalog = CatalogData::parse(&text).expect("валиден");
        let err = plan_for_kit(&catalog, "ais.photo.test").unwrap_err();
        assert!(
            matches!(err, PlanError::CrossFunctionDependency { .. }),
            "ожидался CrossFunctionDependency, получено: {err}"
        );
    }

    #[test]
    fn requires_closure_pulls_components_of_required_kit() {
        // requires (той же функции) — компоненты также входят в план; порядок:
        // требуемый комплект раньше зависящего; объём суммируется.
        let text = format!(
            r#"{{"catalog_version": {SUPPORTED_CATALOG_VERSION}, "updated": "2026-12-26", "kits": [
                {{"id": "ais.photo.test", "function": "Images", "version": "1.0.0", "name": "Фото",
                  "requires": ["ais.photo.base"], "evidence": "тест", "status": "verified-before",
                  "components": [{{"id": "m.top", "name": "Top", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": 5, "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}}]}},
                {{"id": "ais.photo.base", "function": "Images", "version": "1.0.0", "name": "База",
                  "requires": [], "evidence": "тест", "status": "verified-before",
                  "components": [{{"id": "m.base", "name": "Base", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": 7, "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}}]}}
            ]}}"#
        );
        let catalog = CatalogData::parse(&text).expect("валиден");
        let plan = plan_for_kit(&catalog, "ais.photo.test").expect("план строится");
        let ids: Vec<&str> = plan.components.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["m.base", "m.top"], "база раньше зависящего: {ids:?}");
        assert_eq!(plan.total_size_bytes, Some(12));
    }

    #[test]
    fn dependency_cycle_is_an_error() {
        // validate_catalog market циклы depends_on НЕ отвергает — установщик
        // обязан построить порядок или честно ошибиться (иначе вечный цикл).
        let text = format!(
            r#"{{"catalog_version": {SUPPORTED_CATALOG_VERSION}, "updated": "2026-12-26", "kits": [
                {{"id": "ais.photo.test", "function": "Images", "version": "1.0.0", "name": "Фото",
                  "requires": [], "evidence": "тест", "status": "verified-before", "components": [
                    {{"id": "a", "name": "A", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": ["b"], "evidence": "тест"}},
                    {{"id": "b", "name": "B", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": ["a"], "evidence": "тест"}}
                  ]}}
            ]}}"#
        );
        let catalog = CatalogData::parse(&text).expect("синтаксис валиден");
        let err = plan_for_kit(&catalog, "ais.photo.test").unwrap_err();
        assert!(
            matches!(err, PlanError::DependencyCycle(_)),
            "ожидался DependencyCycle, получено: {err}"
        );
    }

    #[test]
    fn requires_cycle_is_an_error_not_a_hang() {
        // Цикл requires (a ↔ b) — та же честная ошибка, а не бесконечный цикл
        // в топологической сортировке комплектов.
        let text = format!(
            r#"{{"catalog_version": {SUPPORTED_CATALOG_VERSION}, "updated": "2026-12-26", "kits": [
                {{"id": "ais.photo.a", "function": "Images", "version": "1.0.0", "name": "A",
                  "requires": ["ais.photo.b"], "evidence": "тест", "status": "verified-before",
                  "components": [{{"id": "m", "name": "M", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}}]}},
                {{"id": "ais.photo.b", "function": "Images", "version": "1.0.0", "name": "B",
                  "requires": ["ais.photo.a"], "evidence": "тест", "status": "verified-before",
                  "components": [{{"id": "m", "name": "M", "type": "model", "version": "unknown", "source": "unknown",
                      "size_bytes": "unknown", "sha256": "unknown", "platforms": ["windows-x64"],
                      "depends_on": [], "evidence": "тест"}}]}}
            ]}}"#
        );
        let catalog = CatalogData::parse(&text).expect("синтаксис валиден");
        let err = plan_for_kit(&catalog, "ais.photo.a").unwrap_err();
        assert!(
            matches!(err, PlanError::DependencyCycle(_)),
            "ожидался DependencyCycle, получено: {err}"
        );
    }

    #[test]
    fn unknown_kit_is_an_error() {
        let catalog = minimal_catalog();
        assert!(matches!(
            plan_for_kit(&catalog, "ais.nope").unwrap_err(),
            PlanError::KitNotFound(_)
        ));
    }

    #[test]
    fn null_in_measure_field_is_a_parse_error() {
        // PACK.1 (д): неизвестное — литерал "unknown"; null — ошибка разбора.
        let text = fixture_with_edges().replace("\"size_bytes\": 300", "\"size_bytes\": null");
        assert_ne!(text, fixture_with_edges(), "подстановка должна сработать");
        let err = CatalogData::parse(&text).unwrap_err();
        assert!(
            matches!(err, PlanError::Parse(_)),
            "null — ошибка разбора, получено: {err}"
        );
        assert!(
            err.to_string().contains("unknown"),
            "сообщение объясняет: {err}"
        );
    }

    #[test]
    fn unsupported_schema_version_is_rejected() {
        let text = fixture_with_edges().replace("\"catalog_version\": 1", "\"catalog_version\": 2");
        assert_ne!(text, fixture_with_edges(), "подстановка должна сработать");
        assert!(matches!(
            CatalogData::parse(&text).unwrap_err(),
            PlanError::UnsupportedVersion(2)
        ));
    }

    #[test]
    fn bad_sha256_is_rejected_at_parse() {
        // Хеш не 64-hex — ошибка разбора (fail-fast; не «мистический mismatch» на verify).
        let text =
            fixture_with_edges().replace("\"sha256\": \"unknown\"", "\"sha256\": \"abc123\"");
        assert_ne!(text, fixture_with_edges(), "подстановка должна сработать");
        let err = CatalogData::parse(&text).unwrap_err();
        assert!(matches!(err, PlanError::BadHash { .. }), "{err}");
        // 64 hex — валидно; "unknown" — валидно (явное неизвестное).
        let text = fixture_with_edges().replace(
            "\"sha256\": \"unknown\"",
            &format!("\"sha256\": \"{}\"", "a".repeat(64)),
        );
        assert!(CatalogData::parse(&text).is_ok());
    }

    #[test]
    fn unresolved_component_dependency_is_an_error() {
        let text = fixture_with_edges().replace(
            "\"depends_on\": [\"model.a\"]",
            "\"depends_on\": [\"model.missing\"]",
        );
        assert_ne!(text, fixture_with_edges(), "подстановка должна сработать");
        let catalog = CatalogData::parse(&text).expect("синтаксис валиден");
        assert!(matches!(
            plan_for_kit(&catalog, "ais.photo.test").unwrap_err(),
            PlanError::UnresolvedDependency { .. }
        ));
    }

    #[test]
    fn closure_diamond_counts_shared_files_once_and_rejects_conflicts() {
        let mut catalog = minimal_catalog();
        let make = |id: &str, deps: &[&str], size: u64| {
            let mut k = catalog.kits[0].clone();
            k.id = id.to_owned();
            k.requires = deps.iter().map(|d| (*d).to_owned()).collect();
            k.components.truncate(1);
            k.components[0].id = format!("model.{id}");
            k.components[0].size_bytes = Some(size);
            k.components[0].depends_on.clear();
            k
        };
        let top = make("top", &["left", "right", "right"], 1);
        let mut left = make("left", &["base"], 2);
        let mut right = make("right", &["base"], 3);
        let base = make("base", &[], 4);
        let shared = make("shared", &[], 5).components[0].clone();
        for k in [&mut left, &mut right] {
            k.components[0].depends_on.push(shared.id.clone());
            k.components.push(shared.clone());
        }
        catalog.kits = vec![top, left, right, base];
        let plan = plan_for_kit(&catalog, "top").expect("ромб");
        assert_eq!(plan.total_size_bytes, Some(15));
        assert_eq!(
            plan.components
                .iter()
                .map(|c| c.id.as_str())
                .collect::<Vec<_>>(),
            [
                "model.base",
                "model.shared",
                "model.left",
                "model.right",
                "model.top"
            ]
        );
        catalog.kits[2].components[1].version = Some("2".into());
        let err = plan_for_kit(&catalog, "top").expect_err("две версии общей модели");
        assert!(err.to_string().contains("model.shared"));
    }
}
