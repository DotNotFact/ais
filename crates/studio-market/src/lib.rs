//! studio-market — каталог плагинов AIS 2.0.
//!
//! Реализовано (PACK.1, H-план, строка PACK; 26.12.2026): версионный каталог
//! комплектов по функции — схема, загрузчик и валидатор ([`catalog`]), встроенные
//! данные-кандидаты (`data/catalog.json`), спецификация формата
//! (`docs/catalog-format.md`), инвентаризация (`docs/PACK-INVENTORY.md`).
//! PACK.2 (26.12.2026): движок подбора ([`selection`]) — чистая функция
//! `HardwareProfile` → вердикты по всем комплектам (совместим + альтернативы /
//! отказ + причины / неизвестно + список непроверенного); UI-рендеринг «показать»
//! — отдельный раунд.
//!
//! Скелет: тикет 0.7 плана AIS 2.0 (`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`).
//! Реализация — тикеты 7.1–7.3 (источники и слияние каталогов, офлайн-кэш, проверки
//! и конфликты, пайплайн установки), 8.4 (old-versions-rot) — открыты; PACK.1/2 их
//! не дублируют: формат, валидатор и подбор — фундамент под 7.1–7.3.
//!
//! Границы: зависит от `studio-core` (Kind функций, `license_ok`) и `studio-installer`
//! (когда появится первая зависимость); не зависит от `studio-ui`. Правила крейта —
//! `AGENTS.md` рядом.

pub mod catalog;
pub mod checks;
pub mod goals;
pub mod selection;

pub use catalog::{
    Catalog, CatalogError, ComponentKind, Kit, KitComponent, KitStatus, Measure, SCHEMA_VERSION,
    UNKNOWN, load_catalog, load_catalog_file, validate_catalog,
};
pub use selection::{Alternative, HardwareProfile, KitVerdict, Verdict, select_kits};
