//! Версионный каталог комплектов по функции — схема, загрузчик и валидатор (PACK.1).
//!
//! H-план (строка PACK): «Версионный каталог комплектов по функции с зависимостями,
//! лицензией, источником, размером, хешем, ОС, GPU, VRAM, RAM и местом». Комплект =
//! набор компонентов (модель/движок/плагин/скрипт) для одной функции; функции —
//! [`studio_core::recipe::Kind`] (единственный источник имён: Images/Videos/Audio/3d/Text).
//!
//! Решения PACK.1 (подробно — `docs/decisions.md` и `docs/catalog-format.md`):
//! - место: этот крейт (scoped-правило studio-market — «каталог плагинов», фаза 7.1
//!   `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`: `crates/studio-market/src/catalog.rs`
//!   и `docs/catalog-format.md`); встроенные данные — `data/catalog.json` крейта;
//! - рантайм-раскладка офлайн-кэша — `<AiRoot>\data\` (прецедент `data\models.json`,
//!   settings.rs:591–595) — реализация фаза 7.1, здесь только спецификация;
//! - формат: JSON, `catalog_version: 1`; неизвестные поля игнорируются (forward-compat,
//!   прецедент BLK-5 — docs/AIS-2.0-README-2.0.md:147);
//! - «без личных путей»: ни в данных, ни в комментариях-примерах каталога абсолютных
//!   путей машины нет (гейт: [`CatalogError::PersonalPath`], тесты PACK.1 (б));
//! - неизвестное — честное: [`Measure`] сериализует неизвестное литералом `unknown`,
//!   `null` — ошибка разбора (тест PACK.1 (д)).
//!
//! Ошибки — thiserror (AGENTS.md корня); паник в либах нет.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use studio_core::recipe::Kind;
use thiserror::Error;

/// Версия схемы каталога. Инкремент — только при несовместимых изменениях формата;
/// читатель обязан отклонять непонятную версию (forward-compat — только для ПОЛЕЙ).
pub const SCHEMA_VERSION: u32 = 1;

/// Литерал явного «неизвестно». `null` неизвестным НЕ является: `null` — ошибка разбора
/// (честное «неизвестно» вместо null-заглушки, PACK.1 тест (д)).
pub const UNKNOWN: &str = "unknown";

/// Числовая/строковая величина с честным «неизвестно».
///
/// [`Measure::get`] Some — значение, None — литерал `unknown` в JSON.
/// Серилиализация и десериализация ручные: untagged-enum сериализовал бы unit-вариант
/// в `null`, что запрещено правилом (поэтому без derive).
// Eq не выводим: T может быть f64 (vram_gb/ram_gb/disk_gb) — PartialEq без Eq.
#[allow(clippy::derive_partial_eq_without_eq)]
#[derive(Debug, Clone, PartialEq)]
pub struct Measure<T>(pub Option<T>);

impl<T> Measure<T> {
    /// Известное значение.
    #[must_use]
    pub const fn known(value: T) -> Self {
        Self(Some(value))
    }

    /// Явное «неизвестно».
    #[must_use]
    pub const fn unknown() -> Self {
        Self(None)
    }

    /// Значение, если оно известно.
    #[must_use]
    pub const fn get(&self) -> Option<&T> {
        self.0.as_ref()
    }

    /// Известно ли значение.
    #[must_use]
    pub const fn is_known(&self) -> bool {
        self.0.is_some()
    }
}

impl<T: Serialize> Serialize for Measure<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            Some(value) => value.serialize(serializer),
            None => serializer.serialize_str(UNKNOWN),
        }
    }
}

impl<'de, T> Deserialize<'de> for Measure<T>
where
    T: Deserialize<'de>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Промежуточный serde_json::Value допустим: крейт читает только JSON-каталог.
        let value = serde_json::Value::deserialize(deserializer)?;
        if value.is_null() {
            return Err(serde::de::Error::custom(
                "null недопустим: неизвестное пишется литералом \"unknown\"",
            ));
        }
        if value.as_str() == Some(UNKNOWN) {
            return Ok(Self(None));
        }
        T::deserialize(value).map(|t| Self(Some(t))).map_err(|e| {
            serde::de::Error::custom(format!("ожидалось значение или \"{UNKNOWN}\": {e}"))
        })
    }
}

/// Ошибки каталога: «что случилось + что сделать» (scoped-правило studio-market).
#[derive(Debug, Error)]
pub enum CatalogError {
    /// Файл не читается: проверить путь и права.
    #[error("каталог не читается ({path}): {reason}")]
    Io {
        /// Путь файла.
        path: String,
        /// Причина ОС.
        reason: String,
    },
    /// JSON не разбирается: исправить синтаксис файла.
    #[error("каталог не разбирается как JSON: {0}")]
    Parse(String),
    /// Версия схемы не поддерживается: обновить студию или каталог.
    #[error("непонятная версия схемы каталога: {0} (поддерживается {SCHEMA_VERSION})")]
    UnsupportedVersion(u32),
    /// В каталоге нет комплектов: добавить хотя бы один комплект.
    #[error("каталог пуст: нужен хотя бы один комплект")]
    Empty,
    /// Дубликат id комплекта: id должен быть уникален (дедупликация — фаза 7.1).
    #[error("дубликат id комплекта: {0}")]
    DuplicateKitId(String),
    /// Версия комплекта не semver: формат MAJOR.MINOR.PATCH (например 1.0.0).
    #[error("версия комплекта {kit} не semver (MAJOR.MINOR.PATCH): {version}")]
    BadKitVersion {
        /// Id комплекта.
        kit: String,
        /// Неправильная версия.
        version: String,
    },
    /// Пустое поле: дополнить запись данными.
    #[error("пустое поле {field} у комплекта {kit}: заполнить")]
    EmptyField {
        /// Id комплекта.
        kit: String,
        /// Имя поля.
        field: &'static str,
    },
    /// Пустое поле каталога (уровень корня, не комплекта): заполнить.
    #[error("пустое поле {field} каталога: заполнить")]
    EmptyCatalogField {
        /// Имя поля.
        field: &'static str,
    },
    /// Дубликат id компонента внутри комплекта.
    #[error("дубликат id компонента {component} в комплекте {kit}")]
    DuplicateComponentId {
        /// Id комплекта.
        kit: String,
        /// Id компонента-дубликата.
        component: String,
    },
    /// Ссылка зависимости не разрешается: исправить id в `requires`/`depends_on`.
    #[error("зависимость {dependency} у {owner} не разрешается в каталоге")]
    UnresolvedDependency {
        /// Id зависимости (комплекта или компонента).
        dependency: String,
        /// Кто ссылается.
        owner: String,
    },
    /// Хеш не sha256: 64 шестнадцатеричных символа или явное `unknown`.
    #[error("хеш {hash} у {owner} не sha256 (64 hex-символа) и не \"unknown\"")]
    BadHash {
        /// Неправильный хеш.
        hash: String,
        /// Владелец хеша (id компонента).
        owner: String,
    },
    /// Абсолютный путь машины в данных каталога: заменить на относительный или URL
    /// (правило PACK.1 «без личных путей»; гейт — тест (б)).
    #[error(
        "личный абсолютный путь в каталоге ({context}): заменить на относительный путь или URL"
    )]
    PersonalPath {
        /// Где найден путь (поле/запись).
        context: String,
    },
}

/// Проверка на абсолютный путь машины: паттерн `[A-Za-z]:\\` (диск Windows) или
/// `C:\Users` (профиль владельца).UNC (`\\server\...`) не блокируется: UNC — сетевой
/// путь, не личный.
fn has_personal_path(text: &str) -> bool {
    static DRIVE_RE: LazyLock<Regex> = LazyLock::new(|| {
        // Паттерн — литерал, заведомо валиден; ошибка компиляции возможна только при
        // defect в самом коде. `unreachable!` с обоснованием — исключение из запрета
        // unwrap/expect (AGENTS.md корня; прецедент license.rs:22).
        Regex::new(r"[A-Za-z]:\\").unwrap_or_else(|e| {
            unreachable!("статический паттерн [A-Za-z]:\\\\ — литерал; не компилируется: {e}")
        })
    });
    DRIVE_RE.is_match(text) || text.to_lowercase().contains("c:\\users")
}

/// Все строки каталога для сканирования: контекст «где искать» + сама строка.
/// Ключи — String (контекст компонента содержит индекс), значения — заимствованные.
fn string_fields(kit: &Kit) -> Vec<(String, &str)> {
    let mut out = vec![
        ("kit.id".to_owned(), kit.id.as_str()),
        ("kit.version".to_owned(), kit.version.as_str()),
        ("kit.name".to_owned(), kit.name.as_str()),
        ("kit.evidence".to_owned(), kit.evidence.as_str()),
    ];
    for dep in &kit.requires {
        out.push(("kit.requires".to_owned(), dep.as_str()));
    }
    for (i, component) in kit.components.iter().enumerate() {
        let base = format!("kit.components[{i}]");
        let mut fields = vec![
            (format!("{base}.id"), component.id.as_str()),
            (format!("{base}.name"), component.name.as_str()),
            (format!("{base}.license"), component.license.as_str()),
            (format!("{base}.evidence"), component.evidence.as_str()),
        ];
        if let Some(version) = component.version.get() {
            fields.push((format!("{base}.version"), version.as_str()));
        }
        if let Some(source) = component.source.get() {
            fields.push((format!("{base}.source"), source.as_str()));
        }
        if let Some(hash) = component.sha256.get() {
            fields.push((format!("{base}.sha256"), hash.as_str()));
        }
        for (i, platform) in component.platforms.iter().enumerate() {
            fields.push((format!("{base}.platforms[{i}]"), platform.as_str()));
        }
        if let Some(gpu) = component.gpu_min.get() {
            fields.push((format!("{base}.gpu_min"), gpu.as_str()));
        }
        if let Some(gpu) = component.gpu_recommended.get() {
            fields.push((format!("{base}.gpu_recommended"), gpu.as_str()));
        }
        for (i, dep) in component.depends_on.iter().enumerate() {
            fields.push((format!("{base}.depends_on[{i}]"), dep.as_str()));
        }
        out.append(&mut fields);
    }
    out
}

/// Комплект — набор компонентов для одной функции (H-план PACK).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kit {
    /// Уникальный id: `ais.<функция>.<имя>` (прецедент манифеста `vendor.photo-quick`,
    /// docs/AIS-2.0-README-2.0.md:122).
    pub id: String,
    /// Функция комплекта — [`Kind`] studio-core (единственный источник имён функций).
    pub function: Kind,
    /// Версия комплекта — строгий semver MAJOR.MINOR.PATCH (сравнение версий нужно
    /// 7.3: обновление/откат/old-versions-rot).
    pub version: String,
    /// Человекочитаемое имя.
    pub name: String,
    /// Зависимости от ДРУГИХ комплектов каталога (id). Пустой список — комплект
    /// автономен.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Компоненты комплекта.
    pub components: Vec<KitComponent>,
    /// Источник-доказательство: `файл:строка` или docs-ссылка (PACK.1: каждая запись
    /// несёт доказательство).
    pub evidence: String,
    /// Статус проверки кандидата (PACK.1: честно, не скрывать).
    pub status: KitStatus,
}

/// Тип компонента комплекта.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// Статус кандидата каталога (PACK.1: «проверена-ранее / отсутствует-ныне /
/// неизвестен-размер»; неизвестное — честный статус, а не молчаливый пропуск).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KitStatus {
    /// Проверена ранее (история сессий/docs репозитория).
    VerifiedBefore,
    /// Отсутствует ныне (среда владельца; напр. tts-venv — docs/deferred.md:6–32).
    AbsentNow,
    /// Размер/состав не доказаны — числа не выдуманы.
    UnknownSize,
}

/// Компонент комплекта: модель, движок, плагин или скрипт.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KitComponent {
    /// Уникальный id внутри комплекта (ссылки `depends_on` — только сюда).
    pub id: String,
    /// Имя для человека.
    pub name: String,
    /// Тип компонента.
    #[serde(rename = "type")]
    pub kind: ComponentKind,
    /// Версия компонента: строка upstream («0.37», «large-v3») или `unknown`.
    /// Semver НЕ требуется: upstream-именование моделей не semver (вынужденный semver
    /// — ложь; версионируется комплект — [`Kit::version`]).
    #[serde(default = "default_unknown_string")]
    pub version: Measure<String>,
    /// Лицензия: SPDX-подобная строка (не пустая; `unknown` — честно) + источник в
    /// [`KitComponent::source`]. Гейт `LicenseOk` (правило 3, `studio_core::license::license_ok`)
    /// — фаза 7.2 (`checks.rs`), ДО скачивания/запуска, не загрузчик.
    pub license: String,
    /// Источник: URL/репозиторий или `unknown`. Личных путей нет (гейт PACK.1 (б)).
    #[serde(default = "default_unknown_string")]
    pub source: Measure<String>,
    /// Размер в байтах; `unknown`, если не доказан из docs/истории.
    #[serde(default = "default_unknown_u64")]
    pub size_bytes: Measure<u64>,
    /// sha256 (64 hex) или `unknown`.
    #[serde(default = "default_unknown_string")]
    pub sha256: Measure<String>,
    /// Платформы: `windows-x64` и т.п. (прецедент `compatibility.platforms`,
    /// docs/AIS-2.0-README-2.0.md:129). Пустой список запрещён.
    pub platforms: Vec<String>,
    /// GPU минимум (описание).
    #[serde(default = "default_unknown_string")]
    pub gpu_min: Measure<String>,
    /// GPU рекомендация (описание).
    #[serde(default = "default_unknown_string")]
    pub gpu_recommended: Measure<String>,
    /// VRAM, ГБ (агрегат по очереди — VRAM-мьютекс, AGENTS.md корня:29).
    #[serde(default = "default_unknown_f64")]
    pub vram_gb: Measure<f64>,
    /// RAM, ГБ.
    #[serde(default = "default_unknown_f64")]
    pub ram_gb: Measure<f64>,
    /// Место на диске, ГБ.
    #[serde(default = "default_unknown_f64")]
    pub disk_gb: Measure<f64>,
    /// Зависимости от ДРУГИХ компонентов этого же комплекта (id).
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Источник-доказательство компонента: `файл:строка` или docs-ссылка.
    pub evidence: String,
}

const fn default_unknown_string() -> Measure<String> {
    Measure::unknown()
}

const fn default_unknown_u64() -> Measure<u64> {
    Measure::unknown()
}

const fn default_unknown_f64() -> Measure<f64> {
    Measure::unknown()
}

/// Каталог комплектов: версия схемы + комплекты.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    /// Версия схемы (см. [`SCHEMA_VERSION`]).
    pub catalog_version: u32,
    /// Дата обновления каталога (ISO) или `unknown`.
    pub updated: String,
    /// Комплекты.
    pub kits: Vec<Kit>,
}

/// Семвер MAJOR.MINOR.PATCH: три числа БЕЗ ведущих нулей (каждое — `0|[1-9]\d*`),
/// без префиксов и хвостов. Ведущие нули отвергаются дословно semver.org (раздел
/// «Versioning and Visibility»: numeric identifiers must not include leading zeros) —
/// «01.2.3»/«007.0.0» — ошибка; иначе запатченный номер уронит парсер сравнения
/// версий 7.3 (обновить/откатить). Формат манифеста v2 — «1.0.0»,
/// docs/AIS-2.0-README-2.0.md:123.
pub(crate) fn is_semver(text: &str) -> bool {
    static SEMVER_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$").unwrap_or_else(|e| {
            unreachable!(
                "статический паттерн ^(0|[1-9]\\d*)\\.(0|[1-9]\\d*)\\.(0|[1-9]\\d*)$ — литерал; не компилируется: {e}"
            )
        })
    });
    SEMVER_RE.is_match(text)
}

/// sha256: ровно 64 шестнадцатеричных символа.
fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Загрузчик: путь к JSON-файлу каталога → [`Catalog`] или ошибка.
///
/// # Errors
/// [`CatalogError::Io`], [`CatalogError::Parse`] или провал [`validate_catalog`].
pub fn load_catalog_file(path: &Path) -> Result<Catalog, CatalogError> {
    let text = std::fs::read_to_string(path).map_err(|e| CatalogError::Io {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    load_catalog(&text)
}

/// Загрузчик: текст JSON → [`Catalog`] или ошибка.
///
/// # Errors
/// [`CatalogError::Parse`] или провал [`validate_catalog`].
pub fn load_catalog(text: &str) -> Result<Catalog, CatalogError> {
    let catalog: Catalog =
        serde_json::from_str(text).map_err(|e| CatalogError::Parse(e.to_string()))?;
    validate_catalog(&catalog)?;
    Ok(catalog)
}

/// Валидация каталога: правила схемы и гейт «без личных путей».
///
/// Проверяет: версию схемы; непустой `updated` и его скан путей; уникальность id;
/// строгий semver версии комплекта (без ведущих нулей); разрешение зависимостей;
/// непустую лицензию; формат хешей; личные пути во всех строках записей.
/// `LicenseOk` — НЕ здесь (гейт 7.2 `checks.rs`). Чистая функция — без I/O.
///
/// # Errors
/// Любое нарушение правила схемы — конкретный [`CatalogError`] с «что делать».
pub fn validate_catalog(catalog: &Catalog) -> Result<(), CatalogError> {
    if catalog.catalog_version != SCHEMA_VERSION {
        return Err(CatalogError::UnsupportedVersion(catalog.catalog_version));
    }
    if catalog.updated.trim().is_empty() {
        return Err(CatalogError::EmptyCatalogField { field: "updated" });
    }
    if has_personal_path(&catalog.updated) {
        return Err(CatalogError::PersonalPath {
            context: "catalog.updated".to_owned(),
        });
    }
    if catalog.kits.is_empty() {
        return Err(CatalogError::Empty);
    }
    let kit_ids: Vec<&str> = catalog.kits.iter().map(|kit| kit.id.as_str()).collect();
    let mut seen: Vec<&str> = Vec::with_capacity(kit_ids.len());
    for kit in &catalog.kits {
        if seen.contains(&kit.id.as_str()) {
            return Err(CatalogError::DuplicateKitId(kit.id.clone()));
        }
        seen.push(&kit.id);
        validate_kit(kit, &kit_ids)?;
    }
    Ok(())
}

fn validate_kit(kit: &Kit, all_kit_ids: &[&str]) -> Result<(), CatalogError> {
    if !is_semver(&kit.version) {
        return Err(CatalogError::BadKitVersion {
            kit: kit.id.clone(),
            version: kit.version.clone(),
        });
    }
    if kit.name.trim().is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "name",
        });
    }
    if kit.evidence.trim().is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "evidence",
        });
    }
    // Зависимости комплектов: id ДРУГОГО комплекта каталога (порядок объявлений не
    // важен — слияние источников в 7.1 может переставить записи; само-ссылка — ошибка).
    for dep in &kit.requires {
        if dep == &kit.id || !all_kit_ids.contains(&dep.as_str()) {
            return Err(CatalogError::UnresolvedDependency {
                dependency: dep.clone(),
                owner: kit.id.clone(),
            });
        }
    }
    // Гейт «без личных путей» — по всем строкам записи (PACK.1 правило данных).
    for (context, text) in string_fields(kit) {
        if has_personal_path(text) {
            return Err(CatalogError::PersonalPath { context });
        }
    }
    if kit.components.is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "components",
        });
    }
    let mut component_ids: Vec<&str> = Vec::with_capacity(kit.components.len());
    for component in &kit.components {
        if component.id.trim().is_empty() {
            return Err(CatalogError::EmptyField {
                kit: kit.id.clone(),
                field: "id",
            });
        }
        if component_ids.contains(&component.id.as_str()) {
            return Err(CatalogError::DuplicateComponentId {
                kit: kit.id.clone(),
                component: component.id.clone(),
            });
        }
        component_ids.push(&component.id);
        validate_component(kit, component)?;
    }
    // depends_on компонента разрешается среди компонентов того же комплекта
    // (порядок внутри комплекта не важен).
    for component in &kit.components {
        for dep in &component.depends_on {
            if dep == &component.id || !component_ids.contains(&dep.as_str()) {
                return Err(CatalogError::UnresolvedDependency {
                    dependency: dep.clone(),
                    owner: format!("{}:{}", kit.id, component.id),
                });
            }
        }
    }
    Ok(())
}

fn validate_component(kit: &Kit, component: &KitComponent) -> Result<(), CatalogError> {
    if component.name.trim().is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "name",
        });
    }
    if component.license.trim().is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "license",
        });
    }
    // LicenseOk (правило 3, `studio_core::license::license_ok`) — гейт 7.2 (checks.rs):
    // «лицензия не OK → блок» ДО скачивания/запуска. Загрузчик каталога лицензию
    // НЕ блокирует: каталог вправе перечислять и заблокированные лицензии (и честное
    // `unknown`), иначе PACK.1 превзял бы дизайн 7.2 раньше времени.
    if component.platforms.is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "platforms",
        });
    }
    if let Some(hash) = component.sha256.get() {
        if !is_sha256(hash) {
            return Err(CatalogError::BadHash {
                hash: hash.clone(),
                owner: format!("{}:{}", kit.id, component.id),
            });
        }
    }
    if component.evidence.trim().is_empty() {
        return Err(CatalogError::EmptyField {
            kit: kit.id.clone(),
            field: "evidence",
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Минимальный валидный каталог для мутационных тестов валидатора.
    fn minimal_kit() -> Kit {
        Kit {
            id: "ais.test.kit".to_owned(),
            function: Kind::Images,
            version: "1.0.0".to_owned(),
            name: "Тест".to_owned(),
            requires: Vec::new(),
            components: vec![KitComponent {
                id: "engine.test".to_owned(),
                name: "Тестовый движок".to_owned(),
                kind: ComponentKind::Engine,
                version: Measure::known("1.0".to_owned()),
                license: "MIT".to_owned(),
                source: Measure::known("https://example.com/repo".to_owned()),
                size_bytes: Measure::unknown(),
                sha256: Measure::unknown(),
                platforms: vec!["windows-x64".to_owned()],
                gpu_min: Measure::unknown(),
                gpu_recommended: Measure::unknown(),
                vram_gb: Measure::known(4.0),
                ram_gb: Measure::unknown(),
                disk_gb: Measure::known(10.0),
                depends_on: Vec::new(),
                evidence: "docs/PACK-INVENTORY.md (тест)".to_owned(),
            }],
            evidence: "docs/PACK-INVENTORY.md (тест)".to_owned(),
            status: KitStatus::VerifiedBefore,
        }
    }

    fn minimal_catalog() -> Catalog {
        Catalog {
            catalog_version: SCHEMA_VERSION,
            updated: "2026-12-26".to_owned(),
            kits: vec![minimal_kit()],
        }
    }

    #[test]
    fn measure_renders_unknown_as_literal_not_null() {
        // PACK.1 (д): неизвестное — литерал "unknown", null-заглушек нет.
        let json = serde_json::to_string(&Measure::<u64>::unknown()).expect("сериализация");
        assert_eq!(json, "\"unknown\"");
        let json = serde_json::to_string(&Measure::known(42u64)).expect("сериализация");
        assert_eq!(json, "42");
    }

    #[test]
    fn measure_rejects_null_on_deserialize() {
        // null — не «неизвестно», а ошибка: честность полей (PACK.1 (д)).
        let err = serde_json::from_str::<Measure<u64>>("null").unwrap_err();
        assert!(err.to_string().contains("unknown"), "null-сообщение: {err}");
        let parsed: Measure<u64> = serde_json::from_str("\"unknown\"").expect("unknown");
        assert!(!parsed.is_known());
        let parsed = serde_json::from_str::<Measure<f64>>("3.5").expect("число");
        assert_eq!(parsed.get(), Some(&3.5));
    }

    #[test]
    fn minimal_catalog_validates() {
        validate_catalog(&minimal_catalog()).expect("минимальный каталог валиден");
    }

    #[test]
    fn rejects_unknown_schema_version() {
        let mut catalog = minimal_catalog();
        catalog.catalog_version = SCHEMA_VERSION + 1;
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(matches!(err, CatalogError::UnsupportedVersion(_)), "{err}");
    }

    #[test]
    fn rejects_empty_catalog() {
        let mut catalog = minimal_catalog();
        catalog.kits.clear();
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(matches!(err, CatalogError::Empty), "{err}");
    }

    #[test]
    fn rejects_duplicate_kit_id() {
        let mut catalog = minimal_catalog();
        catalog.kits.push(minimal_kit());
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(matches!(err, CatalogError::DuplicateKitId(_)), "{err}");
    }

    #[test]
    fn rejects_non_semver_kit_version() {
        // PACK.1 (в): версия комплекта — строгий MAJOR.MINOR.PATCH.
        let mut catalog = minimal_catalog();
        catalog.kits[0].version = "1.0".to_owned();
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(
            matches!(err, CatalogError::BadKitVersion { .. }),
            "ожидался BadKitVersion, получено: {err}"
        );
        catalog.kits[0].version = "v1.0.0".to_owned();
        assert!(validate_catalog(&catalog).is_err());
        // Ревью R1 находка 4: ведущие нули — НЕ semver (semver.org; парсер 7.3
        // сравнения должен получить корректные числа). Мутация: паттерн
        // ^\d+\.\d+\.\d+$ пропускал бы эти cases — тест краснел бы на unfixed-коде.
        catalog.kits[0].version = "01.2.3".to_owned();
        assert!(
            matches!(
                validate_catalog(&catalog).unwrap_err(),
                CatalogError::BadKitVersion { .. }
            ),
            "ведущий нуль отвергнут: 01.2.3"
        );
        catalog.kits[0].version = "007.0.0".to_owned();
        assert!(
            matches!(
                validate_catalog(&catalog).unwrap_err(),
                CatalogError::BadKitVersion { .. }
            ),
            "ведущий нуль отвергнут: 007.0.0"
        );
        // «0» как число допустимо (semver разрешает одиночный ноль), «0.0.0» — валидна.
        catalog.kits[0].version = "0.0.0".to_owned();
        assert!(validate_catalog(&catalog).is_ok());
        catalog.kits[0].version = "1.0.0".to_owned();
        assert!(validate_catalog(&catalog).is_ok());
    }

    #[test]
    fn updated_field_is_scanned_and_required() {
        // Ревью R1 находка 5: `updated` — свободная строка, но гейт «без личных
        // путей» и непустота обязательны (обещание §8 спецификации — истина).
        // Мутация: без скана/проверки PersonalPath и EmptyCatalogField не
        // конструируются — тест краснел бы на unfixed-коде.
        let mut catalog = minimal_catalog();
        validate_catalog(&catalog).expect("валидный updated проходит");
        catalog.updated = "2026-12-26 (отчёт D:\\папка)".to_owned();
        assert!(
            matches!(
                validate_catalog(&catalog).unwrap_err(),
                CatalogError::PersonalPath { .. }
            ),
            "личный путь в updated отклонён"
        );
        catalog.updated = "  ".to_owned();
        assert!(
            matches!(
                validate_catalog(&catalog).unwrap_err(),
                CatalogError::EmptyCatalogField { field: "updated" }
            ),
            "пустой updated отклонён"
        );
    }

    #[test]
    fn unknown_function_is_a_parse_error() {
        // Ревью R1 находка 3 (решение: BadFunction УДАЛЁН как мёртвый вариант):
        // неизвестная строка function отклоняется serde на разборе — Parse с
        // списком ожидаемых вариантов Kind. Пре-валидация String→Kind потребовала
        // бы промежуточного представления и дала бы только id комплекта в
        // контексте; сообщение serde уже исчерпывающее («unknown variant ...
        // expected one of ...»). Тест фиксирует фактическое поведение API.
        let json = r#"{"catalog_version": 1, "updated": "2026-12-26", "kits": [{"id": "ais.test.kit", "function": "Music", "version": "1.0.0", "name": "Т", "components": [], "evidence": "docs/PACK-INVENTORY.md", "status": "verified-before"}]}"#;
        let err = load_catalog(json).unwrap_err();
        assert!(
            matches!(err, CatalogError::Parse(_)),
            "неизвестная функция — Parse, получено: {err}"
        );
        assert!(
            err.to_string().contains("Music"),
            "сообщение содержит найденный вариант: {err}"
        );
    }

    #[test]
    fn gate_rejects_personal_paths_in_data() {
        // PACK.1 (б): гейт «без личных путей» — мутация: добавляем путь в поле —
        // валидатор краснеет. Паттерны здесь — единственное законное место (тест-гейт).
        let mut catalog = minimal_catalog();
        catalog.kits[0].components[0].source = Measure::known("D:\\secret-dir\\repo".to_owned());
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(matches!(err, CatalogError::PersonalPath { .. }), "{err}");
        //Lowercase-диск и профиль владельца — тоже.
        catalog.kits[0].components[0].source =
            Measure::known("c:\\users\\someone\\repo".to_owned());
        assert!(matches!(
            validate_catalog(&catalog).unwrap_err(),
            CatalogError::PersonalPath { .. }
        ));
        // UNC и относительные пути — НЕ личный путь (сетевой/раскладка корня).
        catalog.kits[0].components[0].source = Measure::known("\\\\server\\share\\repo".to_owned());
        assert!(validate_catalog(&catalog).is_ok());
        catalog.kits[0].components[0].source =
            Measure::known("models/flux-2-klein-4b.safetensors".to_owned());
        assert!(validate_catalog(&catalog).is_ok());
    }

    #[test]
    fn gate_rejects_personal_path_in_kit_fields() {
        let mut catalog = minimal_catalog();
        catalog.kits[0].name = "Отчёт C:\\Users\\owner\\desktop".to_owned();
        assert!(matches!(
            validate_catalog(&catalog).unwrap_err(),
            CatalogError::PersonalPath { .. }
        ));
    }

    #[test]
    fn rejects_unresolved_kit_dependency() {
        let mut catalog = minimal_catalog();
        catalog.kits[0]
            .requires
            .push("ais.other.missing".to_owned());
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(
            matches!(err, CatalogError::UnresolvedDependency { .. }),
            "{err}"
        );
        // Зависимость на себя — тоже ошибка.
        let own_id = catalog.kits[0].id.clone();
        catalog.kits[0].requires.push(own_id);
        assert!(matches!(
            validate_catalog(&catalog).unwrap_err(),
            CatalogError::UnresolvedDependency { .. }
        ));
    }

    #[test]
    fn kit_dependency_resolves_against_any_kit() {
        // requires ссылается на ЛЮБОЙ комплект каталога: порядок объявлений не важен
        // (слияние источников в 7.1 может переставить записи).
        let mut catalog = minimal_catalog();
        let mut second = minimal_kit();
        second.id = "ais.test.second".to_owned();
        second.requires.push("ais.test.kit".to_owned());
        catalog.kits.push(second);
        validate_catalog(&catalog).expect("зависимость вперёд по списку допустима");
        let second = catalog.kits.pop().expect("второй комплект");
        catalog.kits.insert(0, second);
        validate_catalog(&catalog).expect("и обратный порядок допустим");
    }

    #[test]
    fn rejects_unresolved_component_dependency() {
        let mut catalog = minimal_catalog();
        catalog.kits[0].components[0]
            .depends_on
            .push("component.missing".to_owned());
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(
            matches!(err, CatalogError::UnresolvedDependency { .. }),
            "{err}"
        );
    }

    #[test]
    fn license_boundary_is_ticket_72_not_the_loader() {
        // Граница PACK.1/7.2: загрузчик НЕ проверяет license_ok (это checks.rs фазы 7.2,
        // «LicenseOk-гейт ДО скачивания»). Каталог вправе перечислять лицензии вне
        // allowlist и честное `unknown` — блок на установке, не на загрузке.
        let mut catalog = minimal_catalog();
        catalog.kits[0].components[0].license = "GPL-3.0".to_owned();
        validate_catalog(&catalog).expect("лицензия вне allowlist грузится (блок — 7.2)");
        catalog.kits[0].components[0].license = "unknown".to_owned();
        validate_catalog(&catalog).expect("честное unknown грузится (блок — 7.2)");
        // А пустая лицензия — ошибка формата уже здесь.
        catalog.kits[0].components[0].license = "  ".to_owned();
        assert!(matches!(
            validate_catalog(&catalog).unwrap_err(),
            CatalogError::EmptyField { .. }
        ));
    }

    #[test]
    fn rejects_bad_sha256() {
        let mut catalog = minimal_catalog();
        catalog.kits[0].components[0].sha256 = Measure::known("abc123".to_owned());
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(matches!(err, CatalogError::BadHash { .. }), "{err}");
        // 64 hex — валидно; "unknown" — валидно (явное неизвестное).
        let hash = "a".repeat(64);
        catalog.kits[0].components[0].sha256 = Measure::known(hash);
        assert!(validate_catalog(&catalog).is_ok());
        catalog.kits[0].components[0].sha256 = Measure::unknown();
        assert!(validate_catalog(&catalog).is_ok());
    }

    #[test]
    fn rejects_empty_platforms_and_components() {
        let mut catalog = minimal_catalog();
        catalog.kits[0].components[0].platforms.clear();
        assert!(validate_catalog(&catalog).is_err());
        catalog.kits.clear();
        catalog.kits.push(minimal_kit());
        catalog.kits[0].components.clear();
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(matches!(err, CatalogError::EmptyField { .. }), "{err}");
    }

    #[test]
    fn rejects_duplicate_component_id() {
        let mut catalog = minimal_catalog();
        let mut twin = minimal_kit().components[0].clone();
        twin.id = catalog.kits[0].components[0].id.clone();
        catalog.kits[0].components.push(twin);
        let err = validate_catalog(&catalog).unwrap_err();
        assert!(
            matches!(err, CatalogError::DuplicateComponentId { .. }),
            "{err}"
        );
    }

    #[test]
    fn parse_error_is_reported() {
        let err = load_catalog("{ не json").unwrap_err();
        assert!(matches!(err, CatalogError::Parse(_)), "{err}");
    }

    #[test]
    fn unknown_top_level_fields_are_ignored() {
        // Forward-compat (BLK-5, docs/AIS-2.0-README-2.0.md:147): неизвестные поля
        // каталога не ломают загрузку.
        let text = format!(
            r#"{{"catalog_version": {SCHEMA_VERSION}, "updated": "2026-12-26",
                "future_field": {{"x": 1}}, "kits": []}}"#
        );
        let err = load_catalog(&text).unwrap_err();
        assert!(
            matches!(err, CatalogError::Empty),
            "поля проигнорированы: {err}"
        );
    }
}
