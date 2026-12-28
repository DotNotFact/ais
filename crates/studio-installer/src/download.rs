//! Выборка файла из тестового локального источника во временную загрузку
//! (PHOTO.1; тикет 4.5, файлы `download.rs`/`verify.rs` плана).
//!
//! H-план (строка PHOTO): «Временная загрузка… отмена, докачка». Границы раунда:
//! СЕТЕВЫХ скачиваний нет — источник только локальный (каталог/файлы фикстуры;
//! реальные URL — куратор 7.x/владелец); UI-прогресс — раунд PHOTO.2.
//!
//! Семантика (решения PHOTO.1 — `docs/decisions.md`, UIX-2.0.md §8.5:650–662):
//! - частичный файл — ТОЛЬКО в `<data>\partial\` (вне лимита cache < 10 МБ —
//!   scoped-правило studio-installer; план 4.5/8.3);
//! - отмена на шаге «Скачивание» СОХРАНЯЕТ частичный файл для докачки
//!   (единая политика отмены — UIX §8.5:660–661); отмена на остальных шагах
//!   откатывает установку и чистит временные файлы — это [`crate::install`];
//! - докачка продолжает с длины частичного файла (не с нуля); частичный файл
//!   больше источника — мусор (не префикс): удалён и выборка заново (честно,
//!   проверка хеша после — [`crate::verify`]);
//! - имя файла компонента = его id в каталоге (у полей каталога нет имени
//!   файла — вопрос conductora'у в отчёте PHOTO.1; реальные источники URL —
//!   решение куратора 7.x).
//!
//! Паник в либах нет (AGENTS.md корня); ошибки — thiserror.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use thiserror::Error;

/// Размер блока копирования: технический параметр, НЕ параметр студии.
///
/// Числа только в конфиге — AGENTS.md корня (о параметрах студии); прецедент
/// констант-реализации — `SCHEMA_VERSION` studio-market, `VERIFY_CHUNK`
/// `studio-installer::verify`.
const COPY_CHUNK: usize = 64 * 1024;

/// Флаг отмены: проверка на входе и на границе блока копирования (детерминированно
/// для тестов; UI-поток PHOTO.2 выставляет из обработчика отмены).
#[derive(Debug, Default)]
pub struct CancelFlag(AtomicBool);

impl CancelFlag {
    /// Флаг не активирован.
    #[must_use]
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// Отменить (идемпотентно): флажок ставится, активная выборка остановится
    /// на границе блока.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Активирован ли флаг отмены.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Ошибки выборки: «что случилось + что сделать» (правила крейта studio-installer).
#[derive(Debug, Error)]
pub enum DownloadError {
    /// Файл источника не открывается: проверить источник и права (сеть — не
    /// предмет PHOTO.1: источник только локальный).
    #[error("файл источника {name} не открывается в {dir}: {reason}")]
    SourceOpen {
        /// Имя файла компонента (= id).
        name: String,
        /// Каталог источника.
        dir: String,
        /// Причина ОС.
        reason: String,
    },
    /// Чтение источника оборвалось: повторить выборку (докачка продолжит частичный файл).
    #[error("чтение источника {name} оборвалось на смещении {offset}: {reason}")]
    SourceRead {
        /// Имя файла компонента.
        name: String,
        /// Смещение, на котором чтение не удалось.
        offset: u64,
        /// Причина ОС.
        reason: String,
    },
    /// Частичный файл не создаётся/не открывается: проверить каталог `<data>\partial\` и права.
    #[error("частичный файл {path} не открывается: {reason}")]
    PartialOpen {
        /// Путь частичного файла.
        path: String,
        /// Причина ОС.
        reason: String,
    },
    /// Запись оборвалась (диск полон? права?): повторить выборку (докачка продолжит).
    #[error("запись частичного файла {path} оборвалась: {reason}")]
    Write {
        /// Путь частичного файла.
        path: String,
        /// Причина ОС.
        reason: String,
    },
    /// Журнал installers-clean не пишется: проверить каталог `<data>` и права.
    #[error("журнал installers-clean {path} не пишется: {reason}")]
    LogWrite {
        /// Путь журнала.
        path: String,
        /// Причина ОС.
        reason: String,
    },
}

/// Источник выборки: локальный каталог с файлами компонентов (PHOTO.1 — только
/// локальный; сетевые источники — тикеты 4.5 (Range) / куратор 7.x).
#[derive(Debug, Clone)]
pub struct LocalSource {
    /// Каталог источника (фикстура теста или папка владельца — путь выдаёт вызывающая сторона).
    pub dir: PathBuf,
}

impl LocalSource {
    fn validate_name(&self, name: &str) -> Result<(), DownloadError> {
        crate::plan::file_id(name).map_err(|err| DownloadError::SourceOpen {
            name: name.to_owned(),
            dir: self.dir.display().to_string(),
            reason: err.to_string(),
        })
    }

    /// Источник над каталогом `dir`.
    #[must_use]
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// Открыть файл источника по имени компонента (имя файла = id компонента —
    /// решение PHOTO.1; см. модульную документацию).
    ///
    /// # Errors
    /// [`DownloadError::SourceOpen`] — файла нет или не читается.
    pub fn open_file(&self, file_name: &str) -> Result<File, DownloadError> {
        self.validate_name(file_name)?;
        File::open(self.dir.join(file_name)).map_err(|e| DownloadError::SourceOpen {
            name: file_name.to_owned(),
            dir: self.dir.display().to_string(),
            reason: e.to_string(),
        })
    }
}

/// Результат выборки в частичный файл.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchOutcome {
    /// Выборка завершена: частичный файл содержит весь файл источника.
    Completed {
        /// Итоговый размер частичного файла, байт.
        bytes_total: u64,
    },
    /// Отмена на шаге «Скачивание»: частичный файл СОХРАНЁН для докачки
    /// (единая политика отмены — UIX §8.5:660–661); уже записанные байты не потеряны.
    Cancelled {
        /// Размер сохранённого частичного файла, байт (с этого смещения — докачка).
        bytes_kept: u64,
    },
}

/// Путь частичного файла компонента: `<partial_dir>\<file_name>.part`.
///
/// Суффикс `.part` — честность назначения: в `partial/` лежит НЕЛЬЗЯ поставить
/// как итоговый файл (итог — только после проверки и атомарного размещения,
/// [`crate::place`]).
#[must_use]
pub fn partial_path(partial_dir: &Path, file_name: &str) -> PathBuf {
    partial_dir.join(format!("{file_name}.part"))
}

/// Выборка файла источника в частичный файл с докачкой и отменой.
///
/// Порядок: отмена на входе → частичный файл не создаётся и не трогается;
/// иначе — открыт частичный файл (создаётся при необходимости), смещение = его
/// текущая длина (докачка: продолжение НЕ с нуля); источник читается со смещения
/// и дописывается блоками; отмена на границе блока → [`FetchOutcome::Cancelled`]
/// (частичный файл сохранён); конец источника → [`FetchOutcome::Completed`].
///
/// `on_chunk` — наблюдаемый хук: вызывается ПОСЛЕ записи каждого
/// блока с текущим смещением (детерминированная отмена ВНУТРИ копирования —
/// ревью PHOTO.1 находка 3: без него тест ставил флаг до вызова и проверял
/// ветку входа, а не цикл); пайплайн [`crate::install::install_component`]
/// передаёт хук запроса ([`crate::install::InstallRequest::on_chunk`] —
/// additive PHOTO.2 по решению conductora'а: хук принят именно под UI-прогресс,
/// вызывающая сторона передаёт его из своего кода); `None` — прогресс не
/// наблюдается (тесты ядра, вызов без UI).
///
/// Частичный файл больше источника быть префиксом не может (мусор старой
/// версии/битая докачка): удаляется, выборка начинается заново — честно, без
/// молчаливой подмены результата.
///
/// # Errors
/// [`DownloadError`] — источник не открывается/не читается, частичный файл не
/// создаётся, запись или журнал не пишутся.
pub fn fetch_to_partial(
    source: &LocalSource,
    file_name: &str,
    partial_dir: &Path,
    cancel: &CancelFlag,
    on_chunk: Option<&dyn Fn(u64)>,
) -> Result<FetchOutcome, DownloadError> {
    source.validate_name(file_name)?;
    if cancel.is_cancelled() {
        // Отмена до начала: частичный файл не создаётся и существующий не трогается
        // (материал докачки сохранён — UIX §8.5); bytes_kept — длина существующего
        // частичного файла (смещение дальней докачки), 0 — файла нет.
        let bytes_kept =
            std::fs::metadata(partial_path(partial_dir, file_name)).map_or(0, |m| m.len());
        return Ok(FetchOutcome::Cancelled { bytes_kept });
    }
    std::fs::create_dir_all(partial_dir).map_err(|e| DownloadError::PartialOpen {
        path: partial_dir.display().to_string(),
        reason: e.to_string(),
    })?;
    let path = partial_path(partial_dir, file_name);
    let mut source_file = source.open_file(file_name)?;
    let source_len = source_file
        .metadata()
        .map_err(|e| DownloadError::SourceRead {
            name: file_name.to_owned(),
            offset: 0,
            reason: e.to_string(),
        })?
        .len();
    let mut offset: u64 = std::fs::metadata(&path).map_or(0, |m| m.len());
    if offset > source_len {
        // Частичный файл не может быть префиксом источника — мусор: удалить и
        // начать заново (честно; итоговую целостность проверит verify/place).
        remove_partial_quietly(&path);
        offset = 0;
    }
    source_file
        .seek(SeekFrom::Start(offset))
        .map_err(|e| DownloadError::SourceRead {
            name: file_name.to_owned(),
            offset,
            reason: e.to_string(),
        })?;
    let mut partial = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| DownloadError::PartialOpen {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
    let mut buffer = vec![0u8; COPY_CHUNK];
    loop {
        if cancel.is_cancelled() {
            // Отмена на шаге «Скачивание»: файл сохранён для докачки (UIX §8.5).
            partial.sync_all().map_err(|e| DownloadError::Write {
                path: path.display().to_string(),
                reason: e.to_string(),
            })?;
            let bytes_kept = partial.metadata().map_or(offset, |m| m.len());
            return Ok(FetchOutcome::Cancelled { bytes_kept });
        }
        let read = source_file
            .read(&mut buffer)
            .map_err(|e| DownloadError::SourceRead {
                name: file_name.to_owned(),
                offset,
                reason: e.to_string(),
            })?;
        if read == 0 {
            break;
        }
        partial
            .write_all(&buffer[..read])
            .map_err(|e| DownloadError::Write {
                path: path.display().to_string(),
                reason: e.to_string(),
            })?;
        offset += read as u64;
        if let Some(on_chunk) = on_chunk {
            on_chunk(offset);
        }
    }
    partial.sync_all().map_err(|e| DownloadError::Write {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    let bytes_total = partial.metadata().map_or(offset, |m| m.len());
    Ok(FetchOutcome::Completed { bytes_total })
}

/// Удалить частичный файл, не падая на отсутствии (уборка мусора best-effort).
fn remove_partial_quietly(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// Журнал чистки installers-clean: что и почему удалено.
///
/// План 4.5/4.6: «откат + чистка по installers-clean», «провал → удаление с
/// логом». Накапливается в памяти; на диск — [`append_cleanup_log`]
/// (вызывающая сторона решает, куда: `<data>\installers-clean.log`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupLog {
    entries: Vec<String>,
}

/// Исход удаления с записью в журнал: причина провала собирается ПО ФАКТУ
/// (ревью PHOTO.1 находка 2 — «удалён с логом» в причине не должен
/// противоречить журналу и факту).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveOutcome {
    /// Файл удалён: в журнале есть запись «удалён».
    Removed,
    /// Файла нет: уже чисто — записи в журнале НЕТ (отсутствие не ошибка).
    Absent,
    /// Удаление не удалось: в журнале есть запись «не удалён» с причиной ОС.
    Failed,
}

impl CleanupLog {
    /// Пустой журнал.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Записи журнала (строки «эпоха действие путь — причина»).
    #[must_use]
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Журнал пуст.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Удалить файл с записью в журнал; исход — [`RemoveOutcome`] (факт для
    /// причины провала: «удалён» / «уже чисто» / «не удалён»). Честность:
    /// молчаливых удалений нет; отсутствие файла — не ошибка (записи нет).
    pub fn remove_logged(&mut self, path: &Path) -> RemoveOutcome {
        let entry = |action: &str, reason: &str| {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            format!("{secs} {action} {} — {reason}", path.display())
        };
        match std::fs::remove_file(path) {
            Ok(()) => {
                self.entries
                    .push(entry("удалён", "чистка installers-clean"));
                RemoveOutcome::Removed
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => RemoveOutcome::Absent,
            Err(e) => {
                self.entries
                    .push(entry("не удалён", &format!("чистка installers-clean: {e}")));
                RemoveOutcome::Failed
            }
        }
    }
}

/// Дописать журнал чистки на диск: `<log_dir>\installers-clean.log`.
///
/// Одна строка на запись; каталог создаётся. Вызывающая сторона (пайплайн
/// [`crate::install`] или UI PHOTO.2) передаёт `<data>` — путь журнала из
/// раскладки, не хардкод.
///
/// # Errors
/// [`DownloadError::LogWrite`] — каталог/файл не создаётся или не пишется.
pub fn append_cleanup_log(log_dir: &Path, log: &CleanupLog) -> Result<(), DownloadError> {
    if log.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(log_dir).map_err(|e| DownloadError::LogWrite {
        path: log_dir.display().to_string(),
        reason: e.to_string(),
    })?;
    let path = log_dir.join("installers-clean.log");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| DownloadError::LogWrite {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
    for entry in log.entries() {
        writeln!(file, "{entry}").map_err(|e| DownloadError::LogWrite {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
    }
    file.sync_all().map_err(|e| DownloadError::LogWrite {
        path: path.display().to_string(),
        reason: e.to_string(),
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    /// Временный каталог фикстуры: свежий, не трогает данные владельца (идиома
    /// тестов репозитория; личные пути в коде запрещены — vendor-gate).
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "studio-installer-dl-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("временный каталог создаётся");
        dir
    }

    fn write_file(path: &Path, bytes: &[u8]) {
        let mut file = File::create(path).expect("запись фикстуры");
        file.write_all(bytes).expect("байты фикстуры");
        file.sync_all().expect("синхронизация");
    }

    #[test]
    fn cancel_before_start_keeps_existing_partial_untouched() {
        // Отмена на входе: частичный файл НЕ создаётся и существующий НЕ трогается
        // (материал докачки сохранён — UIX §8.5).
        let dir = temp_dir("cancel-entry");
        let partial_dir = dir.join("partial");
        std::fs::create_dir_all(&partial_dir).expect("каталог partial");
        let path = partial_path(&partial_dir, "model.x");
        write_file(&path, b"prefix-bytes");
        let cancel = CancelFlag::new();
        cancel.cancel();
        let source = LocalSource::new(dir.join("source"));
        std::fs::create_dir_all(source.dir.clone()).expect("каталог источника");
        write_file(&source.dir.join("model.x"), b"full-source-bytes");
        let outcome = fetch_to_partial(&source, "model.x", &partial_dir, &cancel, None)
            .expect("отмена — не ошибка");
        // bytes_kept — длина существующего частичного файла (материал докачки).
        assert_eq!(outcome, FetchOutcome::Cancelled { bytes_kept: 12 });
        assert_eq!(
            std::fs::read(&path).expect("чтение"),
            b"prefix-bytes",
            "существующий частичный файл не тронут"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fetch_completes_partial_from_empty() {
        let dir = temp_dir("complete");
        let source = LocalSource::new(dir.join("source"));
        std::fs::create_dir_all(&source.dir).expect("каталог источника");
        write_file(&source.dir.join("model.x"), b"12345");
        let outcome = fetch_to_partial(
            &source,
            "model.x",
            &dir.join("partial"),
            &CancelFlag::new(),
            None,
        )
        .expect("выборка");
        assert_eq!(outcome, FetchOutcome::Completed { bytes_total: 5 });
        assert_eq!(
            std::fs::read(partial_path(&dir.join("partial"), "model.x")).expect("чтение"),
            b"12345"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_source_file_is_an_error() {
        // Файла источника нет — ошибка «что случилось + что сделать»; каталог
        // partial создаётся до открытия источника (семантика описана в функции).
        let dir = temp_dir("missing");
        let source = LocalSource::new(dir.join("source"));
        std::fs::create_dir_all(&source.dir).expect("каталог источника");
        let err = fetch_to_partial(
            &source,
            "model.gone",
            &dir.join("partial"),
            &CancelFlag::new(),
            None,
        )
        .unwrap_err();
        assert!(matches!(err, DownloadError::SourceOpen { .. }), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_log_records_removal_and_tolerates_missing_file() {
        let dir = temp_dir("cleanup-log");
        let victim = dir.join("garbage.part");
        write_file(&victim, b"x");
        let mut log = CleanupLog::new();
        assert!(log.is_empty());
        // Исход удаления — факт для причины (ревью PHOTO.1 находка 2).
        assert_eq!(log.remove_logged(&victim), RemoveOutcome::Removed);
        assert!(!victim.exists(), "файл удалён");
        assert_eq!(log.entries().len(), 1, "успех записан");
        assert!(log.entries()[0].contains("удалён"), "{:?}", log.entries());
        // Повторное удаление отсутствующего — не ошибка, записи НЕТ (уже чисто).
        assert_eq!(log.remove_logged(&victim), RemoveOutcome::Absent);
        assert_eq!(log.entries().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_log_failed_removal_is_recorded_as_not_deleted() {
        // Провал удаления (путь — КАТАЛОГ: remove_file на каталоге падает на
        // Windows и Unix детерминированно) — запись «не удалён» и исход Failed:
        // причина провала не скажет «удалён» (ревью PHOTO.1 находка 2).
        let dir = temp_dir("cleanup-failed");
        let victim = dir.join("locked.part");
        std::fs::create_dir(&victim).expect("каталог вместо файла");
        let mut log = CleanupLog::new();
        assert_eq!(log.remove_logged(&victim), RemoveOutcome::Failed);
        assert!(victim.exists(), "путь на месте (удаление не удалось)");
        assert!(
            log.entries().iter().any(|e| e.contains("не удалён")),
            "журнал: {:?}",
            log.entries()
        );
        std::fs::remove_dir(&victim).expect("уборка");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cleanup_log_appends_to_disk() {
        let dir = temp_dir("cleanup-disk");
        let victim = dir.join("garbage.part");
        write_file(&victim, b"x");
        let mut log = CleanupLog::new();
        log.remove_logged(&victim);
        let log_dir = dir.join("data");
        append_cleanup_log(&log_dir, &log).expect("журнал пишется");
        let text = std::fs::read_to_string(log_dir.join("installers-clean.log")).expect("чтение");
        assert!(text.contains("удалён"), "{text}");
        assert!(text.contains("garbage.part"), "{text}");
        // Пустой журнал — файл не создаётся (мусора нет).
        let empty_dir = dir.join("empty");
        append_cleanup_log(&empty_dir, &CleanupLog::new()).expect("пустой — ок");
        assert!(!empty_dir.exists(), "пустой журнал каталог не создаёт");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
