//! Пайплайн установки компонента и комплекта (PHOTO.1; ядро тикетов 4.5–4.6).
//!
//! H-план (строка PHOTO): «Временная загрузка, проверка хеша, атомарное
//! подключение… отмена, докачка, битый файл, повтор без дублей». Модуль связывает
//! шаги в один headless-сценарий: выборка в `<data>\partial\`
//! ([`crate::download`]) → проверка SHA-256+размера ([`crate::verify`]) →
//! атомарное размещение ([`crate::place`]); ретрай, отмена, идемпотентность и
//! чистка installers-clean — здесь. Пайплайн установки с прогрессом/ErrorCard —
//! тикет 7.3 (`studio-market/src/install_pipeline.rs`): этот модуль — его основа
//! (PHOTO.1 — ядро, UI-поток — PHOTO.2).
//!
//! Точка вставки гейта `LicenseOk` (тикеты 7.2/7.3, план
//! `docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`:884 «LicenseOk-гейт ДО скачивания
//! и запуска»): проверка [`studio_core::license::license_ok`] по лицензии
//! компонента вставляется В НАЧАЛЕ [`install_component`] — ДО первого вызова
//! [`crate::download::fetch_to_partial`]. Сам гейт в PHOTO.1 НЕ реализован
//! (зона тикета 7.2, `checks.rs` studio-market); лицензия берётся из каталога
//! вызывающей стороной — проекция [`crate::plan`] лицензию не несёт (механике
//! установки она не нужна).
//!
//! Политика неизвестного хеша (решение PHOTO.1 — `docs/decisions.md`): хеш и
//! размер — данные каталога; `unknown` — честное «неизвестно» (PACK-INVENTORY:
//! у реальных кандидатов не доказано НИГДЕ). Движок хеш НЕ выдумывает:
//! неизвестный хеш — не ошибка и НЕ «проверено»: [`crate::verify::HashStatus::Unknown`]
//! входит в результат, установка продолжается (блок по лицензии — гейт 7.2, не
//! хеш), а UI (PHOTO.2) обязан показать «хеш не проверен: неизвестен».
//! Известный хеш — строго: mismatch → ошибка → ретрай.
//!
//! Семантика отмены (решение PHOTO.1 — `docs/decisions.md`, единая политика
//! UIX-2.0.md §8.5:660–661): отмена на шаге «Скачивание» СОХРАНЯЕТ частичный
//! файл для докачки ([`ComponentOutcome::Cancelled`] с путём partial); отмена на
//! остальных шагах откатывает установку компонента и чистит временные файлы с
//! логом installers-clean. Успешно размещённые компоненты предыдущих шагов НЕ
//! удаляются (это валидная установка; «откат» — про текущий компонент, таблица
//! шагов UIX §8.5).
//!
//! Провал компонента (ретраи исчерпаны) ОСТАНАВЛИВАЕТ комплект: остаток плана
//! не начинается — зависимые проваленного компонента ставиться нечему
//! ([`InstallOutcome::failed`]); уже размещённые компоненты остаются валидной
//! установкой (повтор без дублей — [`ComponentOutcome::AlreadyInstalled`]).
//! Причина [`ComponentOutcome::Failed`] собирается ПО ФАКТУ: удаление partial'а
//! описано как реально произошло и записано в журнал (ревью PHOTO.1 находка 2 —
//! «удалён с логом» не должен противоречить факту). Инфраструктурная ошибка
//! (размещение/каталог) прерывает комплект, но накопленный журнал чистки
//! записывается на диск ДО передачи ошибки (находка 4 — записи чистки не
//! «теряются» вместе с ошибкой).
//!
//! Лимит ретраев (решение PHOTO.1 — `docs/decisions.md`): [`MAX_VERIFY_RETRIES`] —
//! единственный документированный лимит ретраев в объёме инсталлятора (план 4.6:
//! «≤ 3 ретрая, потом удаление с логом» — зона распаковки; план 4.5 для SHA
//! mismatch говорит «ошибка, ретрай» без числа). Примён к битому файлу: до 3
//! циклов «выборка+проверка»; РЕТРАЙ = ПОВТОРНАЯ выборка источника с нуля —
//! partial при mismatch удаляется с логом (продолжение докачки битых данных
//! бессмысленно: та же проверка повторилась бы, исправленный источник между
//! попытками не помог бы — ревью PHOTO.1 находка 1); затем partial удаляется
//! с логом (исход — по факту: удалён / уже чисто / не удалён).
//!
//! Паник в либах нет (AGENTS.md корня); ошибки — thiserror.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::download::{
    CancelFlag, CleanupLog, DownloadError, FetchOutcome, LocalSource, RemoveOutcome,
    append_cleanup_log, fetch_to_partial, partial_path,
};
use crate::place::{InstallDirs, PlaceError, PlaceOutcome, place_file};
use crate::plan::{InstallPlan, PlanComponent};
use crate::verify::{HashStatus, Verification, VerifyError, verify_file};

/// Лимит циклов «выборка+проверка» для битого файла.
///
/// После исчерпания — удаление частичного файла с логом installers-clean
/// (план 4.6: «≤ 3 ретрая, потом удаление с логом»; применение и обоснование —
/// модульная документация выше).
pub const MAX_VERIFY_RETRIES: usize = 3;

/// Запрос установки комплекта: план + источники/приёмники + отмена.
/// Пути выдаёт вызывающая сторона (раскладка AiRoot/выбранного корня —
/// `studio-core::settings`): библиотека корней не решает.
pub struct InstallRequest<'a> {
    /// План установки (состав и порядок — [`crate::plan::plan_for_kit`]).
    pub plan: &'a InstallPlan,
    /// Локальный источник файлов (PHOTO.1 — только локальный; сеть — 4.5/куратор 7.x).
    pub source: &'a LocalSource,
    /// Каталог временной загрузки: `<data>\partial\` (единственное место частичных файлов).
    pub partial_dir: &'a Path,
    /// Корни размещения (`models\`, `plugins\`).
    pub dirs: &'a InstallDirs,
    /// Каталог журнала installers-clean (`<data>`); `None` — журнал только в памяти.
    pub log_dir: Option<&'a Path>,
    /// Флаг отмены (проверяется на входе компонента, при выборке и перед размещением).
    pub cancel: &'a CancelFlag,
    /// Хук прогресса выборки: вызывается после записи каждого блока с текущим
    /// смещением ([`crate::download::fetch_to_partial`]). Additive-расширение
    /// PHOTO.2 (решение conductora'а: хук `on_chunk` принят именно под UI-прогресс
    /// — боевой код передаёт хук из UI); [`None`] — прогресс не наблюдается
    /// (боевой путь без UI, тесты ядра).
    pub on_chunk: Option<&'a dyn Fn(u64)>,
}

/// Результат установки одного компонента.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ComponentOutcome {
    /// Компонент установлен: файл проверен (или честно неизвестен — см.
    /// [`Verification::hash`] и [`Verification::size`] и политику модуля) и
    /// атомарно размещён; `target` — итоговый путь.
    Installed {
        /// Id компонента.
        id: String,
        /// Итоговый путь файла.
        target: PathBuf,
        /// Что именно проверено (честный статус хеша/размера).
        verification: Verification,
    },
    /// Уже установлено: повтор без дублей (идемпотентность — контракт PHOTO);
    /// целевой файл не тронут, частичный файл убран с логом.
    AlreadyInstalled {
        /// Id компонента.
        id: String,
        /// Путь существующего файла.
        target: PathBuf,
    },
    /// Отмена: `partial` — Some, если частичный файл сохранён для докачки
    /// (шаг «Скачивание», UIX §8.5); None — отмена на другом шаге, временные
    /// файлы удалены с логом installers-clean (откат).
    Cancelled {
        /// Id компонента.
        id: String,
        /// Сохранённый частичный файл (докачка) или `None` (откат с чисткой).
        partial: Option<PathBuf>,
    },
    /// Конфликт существующего файла либо провал выборки. После исчерпания ретраев битый
    /// файл удалён с логом installers-clean; `reason` — что случилось (материал
    /// `ErrorCard`: UIX §8.5 — своя причина на каждый шаг).
    Failed {
        /// Id компонента.
        id: String,
        /// Причина провала («что случилось + что сделать»).
        reason: String,
    },
}

/// Результат установки комплекта: порядок плана соблюдён; при отмене или
/// провале компонента остаток плана не начинался (`cancelled`/`failed`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallOutcome {
    /// Id комплекта.
    pub kit_id: String,
    /// Результаты по обработанным компонентам (в порядке плана).
    pub results: Vec<ComponentOutcome>,
    /// Сработала отмена: остаток плана не начинался.
    pub cancelled: bool,
    /// Провал компонента (конфликт или исчерпаны ретраи): остаток плана не начинался —
    /// ставиться нечему (зависимые компоненты проваленного не устанавливаются).
    pub failed: bool,
    /// Журнал чистки installers-clean (что и почему удалено).
    pub cleanup: CleanupLog,
}

/// Ошибки уровня пайплайна (инфраструктура: каталоги/журнал/размещение).
///
/// Ошибки шагов компонента (выборка/проверка) не прерывают комплект молча:
/// компонент уходит в [`ComponentOutcome::Failed`] с причиной.
#[derive(Debug, Error)]
pub enum InstallError {
    /// Каталог временной загрузки не создаётся: проверить `<data>` и права.
    #[error("каталог временной загрузки {dir} не создаётся: {reason}")]
    PartialDir {
        /// Путь каталога.
        dir: String,
        /// Причина ОС.
        reason: String,
    },
    /// Размещение провалилось (атомарный перенос или целевой каталог):
    /// инфраструктурная проблема — ретрай компонента не поможет; проверь один
    /// том для `partial\` и цели, права, свободное место.
    #[error("размещение компонента не удалось: {reason}")]
    Place {
        /// Причина («что случилось + что сделать» из [`PlaceError`]).
        reason: String,
    },
    /// Журнал installers-clean не пишется: проверить каталог `<data>` и права.
    #[error("журнал installers-clean не пишется ({path}): {reason}")]
    Log {
        /// Путь журнала.
        path: String,
        /// Причина ОС.
        reason: String,
    },
}

/// При неизвестном хеше сравниваем с реальным источником. Локальная сверка
/// не подтверждает происхождение файла и не меняет статус каталога.
fn check_contents(
    path: &Path,
    component: &PlanComponent,
    source: &LocalSource,
) -> Result<Verification, String> {
    if let Some(hash) = &component.sha256 {
        return verify_file(path, Some(hash), component.size_bytes).map_err(|e| e.to_string());
    }
    let mut input = source.open_file(&component.id).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    std::io::copy(&mut input, &mut hash)
        .map_err(|e| format!("не удалось прочитать источник {} — {e}", component.id))?;
    let expected = format!("{:x}", hash.finalize());
    let mut checked =
        verify_file(path, Some(&expected), component.size_bytes).map_err(|e| match e {
            VerifyError::HashMismatch { .. } => format!(
                "байты {} отличаются от локального источника",
                path.display()
            ),
            other => other.to_string(),
        })?;
    checked.hash = HashStatus::Unknown;
    Ok(checked)
}

/// Занятое имя ещё не доказывает, что в нём лежит запрошенная модель.
fn check_existing(
    request: &InstallRequest<'_>,
    component: &PlanComponent,
    target: PathBuf,
    cleanup: &mut CleanupLog,
) -> ComponentOutcome {
    let id = component.id.clone();
    let result = check_contents(&target, component, request.source);
    cleanup.remove_logged(&partial_path(request.partial_dir, &id));
    if request.cancel.is_cancelled() {
        return ComponentOutcome::Cancelled { id, partial: None };
    }
    match result {
        Ok(_) => ComponentOutcome::AlreadyInstalled { id, target },
        Err(reason) => ComponentOutcome::Failed {
            id,
            reason: format!(
                "Файл {} сохранён без изменений. Проверьте источник и выберите другую папку. {reason}",
                target.display()
            ),
        },
    }
}

/// Установка одного компонента: ретраи «выборка+проверка», отмена, размещение.
///
/// Атомарное размещение, идемпотентность. Точка вставки `LicenseOk` (тикет 7.2) —
/// начало функции, ДО первой выборки (модульная документация выше; план :884).
///
/// # Errors
/// [`InstallError`] — инфраструктура (каталог partial/журнал/размещение);
/// провалы выборки/проверки — в [`ComponentOutcome::Failed`].
pub fn install_component(
    request: &InstallRequest<'_>,
    component: &crate::plan::PlanComponent,
    cleanup: &mut CleanupLog,
) -> Result<ComponentOutcome, InstallError> {
    // Точка вставки LicenseOk (7.2): studio_core::license::license_ok по лицензии
    // компонента — ДО скачивания. Гейт не реализован здесь (зона checks.rs 7.2).
    // Отмена до начала компонента ловится на входе выборки ([`fetch_to_partial`]):
    // partial, существующий с предыдущего запуска, сохраняется для докачки.
    let id = component.id.as_str();
    crate::plan::file_id(id).map_err(|e| InstallError::Place {
        reason: e.to_string(),
    })?;
    // Повтор при отключённом источнике допустим при наличии хеша в каталоге.
    if !request.cancel.is_cancelled() {
        if let Some(dir) = request.dirs.dir_for(component.kind) {
            let target = dir.join(id);
            if target.is_file() {
                return Ok(check_existing(request, component, target, cleanup));
            }
        }
    }
    let mut last_reason = String::new();
    for _ in 0..MAX_VERIFY_RETRIES {
        // Шаг «Скачивание»: выборка в partial с докачкой и отменой.
        match fetch_to_partial(
            request.source,
            id,
            request.partial_dir,
            request.cancel,
            request.on_chunk,
        ) {
            Ok(FetchOutcome::Cancelled { .. }) => {
                // Отмена на шаге «Скачивание»: partial сохранён для докачки (UIX §8.5).
                // Some — только если файл реально существует (честность: ссылки нет).
                let partial = partial_path(request.partial_dir, id);
                let kept = partial.is_file().then_some(partial);
                return Ok(ComponentOutcome::Cancelled {
                    id: id.to_owned(),
                    partial: kept,
                });
            }
            Ok(FetchOutcome::Completed { .. }) => {}
            Err(e) => {
                last_reason = e.to_string();
                continue;
            }
        }
        if request.cancel.is_cancelled() {
            // Отмена после выборки (шаги проверки/размещения): откат — временные
            // файлы удалены с логом (единая политика UIX §8.5:660–661).
            cleanup.remove_logged(&partial_path(request.partial_dir, id));
            return Ok(ComponentOutcome::Cancelled {
                id: id.to_owned(),
                partial: None,
            });
        }
        // Шаг «Проверка SHA + размер»: хеш/размер из каталога; unknown — честно
        // ( HashStatus::Unknown в результате, молчаливого «проверено» нет).
        match check_contents(
            &partial_path(request.partial_dir, id),
            component,
            request.source,
        ) {
            Ok(verification) => {
                if request.cancel.is_cancelled() {
                    cleanup.remove_logged(&partial_path(request.partial_dir, id));
                    return Ok(ComponentOutcome::Cancelled {
                        id: id.to_owned(),
                        partial: None,
                    });
                }
                // Шаг «Размещение»: атомарное подключение проверенного файла.
                match place_file(request.partial_dir, request.dirs, id, component.kind) {
                    Ok(PlaceOutcome::Placed { target }) => {
                        return Ok(ComponentOutcome::Installed {
                            id: id.to_owned(),
                            target,
                            verification,
                        });
                    }
                    Ok(PlaceOutcome::AlreadyInstalled { target }) => {
                        // Файл мог появиться уже во время копирования.
                        return Ok(check_existing(request, component, target, cleanup));
                    }
                    Err(e @ (PlaceError::Move { .. } | PlaceError::CreateDir { .. })) => {
                        // Инфраструктура размещения: ретрай не поможет — комплект прерван.
                        return Err(InstallError::Place {
                            reason: e.to_string(),
                        });
                    }
                    Err(other) => {
                        // Проблема компонента (нет partial / тип вне объёма PHOTO.1):
                        // Failed с причиной, остаток комплекта — по своему сценарию.
                        return Ok(ComponentOutcome::Failed {
                            id: id.to_owned(),
                            reason: other.to_string(),
                        });
                    }
                }
            }
            Err(e) => {
                // Битый файл: ошибка → ретрай (план 4.5 DoD). Ретрай = ПОВТОРНАЯ
                // выборка источника с нуля: partial удаляется (с логом) —
                // продолжение докачки битых данных бессмысленно: та же проверка
                // повторилась бы, а исправленный источник между попытками не
                // помог бы (ревью PHOTO.1 находка 1).
                cleanup.remove_logged(&partial_path(request.partial_dir, id));
                last_reason = e;
            }
        }
    }
    // Ретраи исчерпаны: удаление с логом installers-clean (план 4.6: «потом
    // удаление с логом»). Причина — ПО ФАКТУ: что реально удалено/записано в
    // журнал (ревью PHOTO.1 находка 2 — «удалён с логом» не должен
    // противоречить журналу: Absent/Failed — отдельные формулировки).
    let cleanup_note = match cleanup.remove_logged(&partial_path(request.partial_dir, id)) {
        RemoveOutcome::Removed => "; частичный файл удалён с логом installers-clean",
        RemoveOutcome::Absent => "",
        RemoveOutcome::Failed => "; частичный файл НЕ удалён (см. журнал installers-clean)",
    };
    Ok(ComponentOutcome::Failed {
        id: id.to_owned(),
        reason: format!("{last_reason} (ретраи исчерпаны: {MAX_VERIFY_RETRIES}{cleanup_note})"),
    })
}

/// Установка комплекта: компоненты в порядке плана; при отмене остаток не
/// начинается. Журнал чистки — в [`InstallOutcome::cleanup`] и (если задан
/// `log_dir`) на диск `<log_dir>\installers-clean.log`.
///
/// # Errors
/// [`InstallError::PartialDir`] — каталог временной загрузки не создаётся;
/// [`InstallError::Place`] — атомарный перенос/целевой каталог;
/// [`InstallError::Log`] — журнал не пишется.
pub fn install_kit(request: &InstallRequest<'_>) -> Result<InstallOutcome, InstallError> {
    if !request.cancel.is_cancelled()
        && let Some(component) = request.plan.requires_unpack()
    {
        let reason = PlaceError::KindNotPlaced {
            kind: component.kind,
        }
        .to_string();
        return Ok(InstallOutcome {
            kit_id: request.plan.kit_id.clone(),
            results: vec![ComponentOutcome::Failed {
                id: component.id.clone(),
                reason,
            }],
            cancelled: false,
            failed: true,
            cleanup: CleanupLog::new(),
        });
    }
    let mut names = std::collections::HashSet::new();
    for component in &request.plan.components {
        crate::plan::file_id(&component.id).map_err(|e| InstallError::Place {
            reason: e.to_string(),
        })?;
        if !names.insert(component.id.to_ascii_lowercase()) {
            return Err(InstallError::Place {
                reason: "повтор имени файла в плане".into(),
            });
        }
    }
    std::fs::create_dir_all(request.partial_dir).map_err(|e| InstallError::PartialDir {
        dir: request.partial_dir.display().to_string(),
        reason: e.to_string(),
    })?;
    let mut cleanup = CleanupLog::new();
    let mut results = Vec::with_capacity(request.plan.components.len());
    let mut cancelled = false;
    let mut failed = false;
    // Инфраструктурная ошибка прерывает комплект, но НЕ распространяется сразу:
    // накопленный журнал чистки записывается на диск ДО передачи ошибки
    // (ревью PHOTO.1 находка 4 — иначе записи чистки «терялись» вместе с ошибкой).
    let mut kit_error: Option<InstallError> = None;
    for component in &request.plan.components {
        if request.cancel.is_cancelled() {
            // Отмена между компонентами: остаток плана не начинается; уже
            // размещённые компоненты — валидная установка (модульная документация).
            cancelled = true;
            break;
        }
        match install_component(request, component, &mut cleanup) {
            Ok(outcome) => {
                // Провал компонента (ретраи исчерпаны) останавливает комплект:
                // остаток плана не начинается — зависимые проваленного ставиться
                // нечему.
                let stop = match &outcome {
                    ComponentOutcome::Cancelled { .. } => {
                        cancelled = true;
                        true
                    }
                    ComponentOutcome::Failed { .. } => {
                        failed = true;
                        true
                    }
                    ComponentOutcome::Installed { .. }
                    | ComponentOutcome::AlreadyInstalled { .. } => false,
                };
                results.push(outcome);
                if stop {
                    break;
                }
            }
            Err(e) => {
                // Ошибка уровня комплекта (размещение/каталог): остаток не
                // начинается; накопленные записи чистки доходят до диска прежде
                // чем ошибка распространится (ревью PHOTO.1 находка 4 — иначе
                // записи AlreadyInstalled-чистки «терялись» вместе с ошибкой).
                kit_error = Some(e);
                break;
            }
        }
    }
    if let Some(log_dir) = request.log_dir {
        append_cleanup_log(log_dir, &cleanup).map_err(|e| match e {
            DownloadError::LogWrite { path, reason } => InstallError::Log { path, reason },
            other => InstallError::Log {
                path: log_dir.display().to_string(),
                reason: other.to_string(),
            },
        })?;
    }
    if let Some(e) = kit_error {
        return Err(e);
    }
    Ok(InstallOutcome {
        kit_id: request.plan.kit_id.clone(),
        results,
        cancelled,
        failed,
        cleanup,
    })
}
