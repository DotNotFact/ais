//! studio-installer — очередь загрузок и установка моделей/плагинов AIS 2.0.
//!
//! Реализовано (PHOTO.1, H-план, строка PHOTO; 26.12.2026): ядро установки —
//! [`plan`] (разрешение зависимостей фото + план состава и объёма), [`download`]
//! (выборка из локального источника в `<data>\partial\`, докачка, отмена),
//! [`verify`] (SHA-256 + размер, честное «неизвестно»), [`place`] (атомарное
//! размещение, повтор без дублей), [`install`] (пайплайн компонента/комплекта:
//! ретрай ≤ [`install::MAX_VERIFY_RETRIES`], отмена, идемпотентность, журнал
//! installers-clean). Решения раунда — запись PHOTO.1 в `docs/decisions.md`.
//!
//! Границы PHOTO.1: сетевых скачиваний нет (источник только локальный; реальные
//! URL — куратор 7.x/владелец); UI-поток и приёмка после перезапуска — раунд
//! PHOTO.2.
//!
//! Скелет: тикет 0.8 плана AIS 2.0 (`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`).
//! Открыты: 4.5 `queue.rs` (очередь загрузок с приоритетами — контракт строки
//! PHOTO её не требует, отложена с обоснованием в decisions), 4.6 `unpack.rs`
//! (распаковка zip/tar.gz/7z — фото-кандидаты однофайловые; движки — многофайловые,
//! честная ошибка размещения до распаковки), 7.2 (гейт `LicenseOk` — точка вставки
//! задокументирована в [`install`]), 7.3 (пайплайн установки — [`install`] его
//! основа), 8.3 (installers-clean в объёме cache-лимитов).
//!
//! Границы крейта: зависит от `studio-core` (Kind функций, `license_ok` — для
//! вставки 7.2); НЕ зависит от `studio-market` (каталог читается как ДАННЫЕ
//! проекцией [`plan`]: ребро market → installer зарезервировано 7.3,
//! `docs/dep-graph.md`) и от `studio-ui`. Правила крейта — `AGENTS.md` рядом.

pub mod download;
pub mod install;
pub mod place;
pub mod plan;
pub mod verify;

pub use download::{
    CancelFlag, CleanupLog, DownloadError, FetchOutcome, LocalSource, append_cleanup_log,
    fetch_to_partial, partial_path,
};
pub use install::{
    ComponentOutcome, InstallError, InstallOutcome, InstallRequest, MAX_VERIFY_RETRIES,
    install_component, install_kit,
};
pub use place::{InstallDirs, PlaceError, PlaceOutcome, place_file};
pub use plan::{
    CatalogData, ComponentKind, DataComponent, DataKit, InstallPlan, PlanComponent, PlanError,
    SUPPORTED_CATALOG_VERSION, plan_for_kit,
};
pub use verify::{HashStatus, SizeStatus, Verification, VerifyError, verify_file};
