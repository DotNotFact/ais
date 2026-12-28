//! Атомарное размещение проверенного файла в целевое место (PHOTO.1; тикет 4.6).
//!
//! H-план (строка PHOTO): «атомарное подключение… повтор без дублей». Тикет 4.6
//! (`docs/AIS-2.0-IMPLEMENTATION-PLAN-2.0.md`:643–649): «Размещение по корням
//! реестра (models/, plugins/)»; прецедент PACK.1 (`docs/decisions.md`):
//! «`models\` занимает инсталлятор 4.6». Целевое место файл занимает ЦЕЛИКОМ
//! после полной проверки ([`crate::verify`]): rename — единственный атомарный
//! шаг; провал проверки (или отмена) оставляет целевое место нетронутым.
//!
//! Границы размещения (решение PHOTO.1 — `docs/decisions.md`):
//! - `models\` — модели (тикет 4.6, PACK.1), `plugins\` — плагины
//!   (прецедент `docs/AIS-2.0-README-2.0.md`:106 «<папка данных>/plugins/»);
//!   корни передаёт вызывающая сторона ([`InstallDirs`]) — библиотека НЕ решает
//!   раскладку AiRoot/выбранного корня (домен `studio-core::settings`, ROOT);
//! - движки/скрипты — многофайловые компоненты (`ComfyUI` portable — архив): их
//!   разбор — распаковка `unpack.rs` (тикет 4.6, ОТЛОЖЕН вне PHOTO.1); честная
//!   ошибка [`PlaceError::KindNotPlaced`], а не молчаливое «куда-то положили»;
//! - идемпотентность «повтор без дублей»: файл уже на месте — `AlreadyInstalled`
//!   (пропуск честно; замена с версиями — тикеты 7.3/8.4 old-versions-rot, не
//!   PHOTO.1); частичный файл в этом случае удаляет пайплайн с логом
//!   installers-clean;
//! - атомарность = rename: внутри одного тома Windows (`MoveFileEx`) — атомарно;
//!   между томами rename невозможен — честная ошибка [`PlaceError::Move`]
//!   (молчаливый copy+delete атомарным подключением НЕ является).
//!
//! Паник в либах нет (AGENTS.md корня); ошибки — thiserror.

use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::download::partial_path;
use crate::plan::ComponentKind;

/// Корни размещения реестра инсталлятора: куда кладутся файлы компонентов.
///
/// Корни задаёт вызывающая сторона (раскладка AiRoot/выбранного корня —
/// `studio-core::settings`, ROOT раунды); библиотека раскладку не решает.
#[derive(Debug, Clone)]
pub struct InstallDirs {
    /// Корень `models\` — модели (тикет 4.6; «`models\` занимает инсталлятор» — PACK.1).
    pub models: PathBuf,
    /// Корень `plugins\` — плагины (`docs/AIS-2.0-README-2.0.md`:106).
    pub plugins: PathBuf,
}

impl InstallDirs {
    /// Целевой каталог для типа компонента: `None` — размещение типа вне объёма
    /// PHOTO.1 (многофайловые компоненты — распаковка, тикет 4.6 отложен).
    #[must_use]
    pub fn dir_for(&self, kind: ComponentKind) -> Option<&Path> {
        match kind {
            ComponentKind::Model => Some(&self.models),
            ComponentKind::Plugin => Some(&self.plugins),
            ComponentKind::Engine | ComponentKind::Script => None,
        }
    }
}

/// Ошибки размещения: «что случилось + что сделать» (правила крейта studio-installer).
#[derive(Debug, Error)]
pub enum PlaceError {
    /// Имя файла не прошло проверку до обращения к диску.
    #[error("недопустимое имя файла компонента")]
    InvalidName,
    /// Проверенный частичный файл не найден: сначала выборка
    /// (`crate::download::fetch_to_partial`), затем проверка, затем размещение.
    #[error("частичный файл {path} не найден: выборка не выполнена или уже убрана")]
    SourceMissing {
        /// Путь частичного файла.
        path: String,
    },
    /// Тип компонента не размещается в PHOTO.1: многофайловые компоненты
    /// (движок/скрипт) — распаковка `unpack.rs` (тикет 4.6, отложен).
    #[error(
        "размещение компонента типа {kind:?} не определено в объёме PHOTO.1: многофайловые компоненты — распаковка (тикет 4.6, отложен)"
    )]
    KindNotPlaced {
        /// Тип компонента.
        kind: ComponentKind,
    },
    /// Целевой каталог не создаётся: проверить права и занятость пути файлом.
    #[error("целевой каталог {dir} не создаётся: {reason}")]
    CreateDir {
        /// Путь каталога.
        dir: String,
        /// Причина ОС.
        reason: String,
    },
    /// Атомарный перенос не удался: проверить, что `partial\` и целевой каталог
    /// на одном томе (rename атомарен только внутри тома); диск полон? права?
    #[error(
        "атомарный перенос {from} → {to} не удался: {reason} (проверьте один том для partial и цели, права, свободное место)"
    )]
    Move {
        /// Откуда (частичный файл).
        from: String,
        /// Куда (итоговый путь).
        to: String,
        /// Причина ОС.
        reason: String,
    },
}

/// Результат размещения.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceOutcome {
    /// Файл атомарно перенесён в целевое место (частичный файл больше не существует).
    Placed {
        /// Итоговый путь файла.
        target: PathBuf,
    },
    /// Файл уже на месте: повтор установки НЕ дублирует (идемпотентность — контракт
    /// PHOTO «повтор без дублей»); целевой файл не тронут; частичный файл удаляет
    /// пайплайн с логом installers-clean.
    AlreadyInstalled {
        /// Путь существующего файла.
        target: PathBuf,
    },
}

/// Атомарное размещение проверенного частичного файла в целевой каталог типа.
///
/// Целевое место файл занимает ЦЕЛИКОМ (rename): проверка выполняется ДО этого
/// вызова пайплайном ([`crate::install::install_component`]); провал проверки —
/// размещение не вызывается, целевое место не тронуто. Целевой каталог создаётся
/// при необходимости. Файл уже на месте — [`PlaceOutcome::AlreadyInstalled`]
/// (повтор без дублей; частичный файл остаётся — его удаляет пайплайн с логом).
///
/// # Errors
/// [`PlaceError::SourceMissing`], [`PlaceError::KindNotPlaced`],
/// [`PlaceError::CreateDir`] или [`PlaceError::Move`].
pub fn place_file(
    partial_dir: &Path,
    dirs: &InstallDirs,
    file_name: &str,
    kind: ComponentKind,
) -> Result<PlaceOutcome, PlaceError> {
    crate::plan::file_id(file_name).map_err(|_| PlaceError::InvalidName)?;
    let partial = partial_path(partial_dir, file_name);
    if !partial.is_file() {
        return Err(PlaceError::SourceMissing {
            path: partial.display().to_string(),
        });
    }
    let dir = dirs
        .dir_for(kind)
        .ok_or(PlaceError::KindNotPlaced { kind })?;
    fs::create_dir_all(dir).map_err(|e| PlaceError::CreateDir {
        dir: dir.display().to_string(),
        reason: e.to_string(),
    })?;
    let target = dir.join(file_name);
    if target.is_file() {
        // Повтор без дублей: уже установлено — пропуск честно (замена с версиями — 7.3/8.4).
        return Ok(PlaceOutcome::AlreadyInstalled { target });
    }
    fs::rename(&partial, &target).map_err(|e| PlaceError::Move {
        from: partial.display().to_string(),
        to: target.display().to_string(),
        reason: e.to_string(),
    })?;
    Ok(PlaceOutcome::Placed { target })
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    /// Временный каталог фикстуры: свежий, не трогает данные владельца (идиома
    /// тестов репозитория; личные пути в коде запрещены — vendor-gate).
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "studio-installer-place-{tag}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("временный каталог создаётся");
        dir
    }

    fn dirs_under(root: &Path) -> InstallDirs {
        InstallDirs {
            models: root.join("models"),
            plugins: root.join("plugins"),
        }
    }

    fn write_partial(partial_dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        std::fs::create_dir_all(partial_dir).expect("каталог partial");
        let path = partial_path(partial_dir, name);
        let mut file = std::fs::File::create(&path).expect("создание partial");
        file.write_all(bytes).expect("байты");
        file.sync_all().expect("синхронизация");
        path
    }

    #[test]
    fn place_moves_verified_partial_atomically() {
        // Атомарное подключение: файл появляется в целевом месте ЦЕЛИКОМ
        // (rename); частичного файла после размещения нет.
        let root = temp_dir("placed");
        let partial_dir = root.join("data").join("partial");
        write_partial(&partial_dir, "model.x", b"weights-bytes");
        let outcome = place_file(
            &partial_dir,
            &dirs_under(&root),
            "model.x",
            ComponentKind::Model,
        )
        .expect("размещение");
        assert_eq!(
            outcome,
            PlaceOutcome::Placed {
                target: root.join("models").join("model.x")
            }
        );
        assert_eq!(
            std::fs::read(root.join("models").join("model.x")).expect("чтение цели"),
            b"weights-bytes"
        );
        assert!(
            !partial_path(&partial_dir, "model.x").exists(),
            "partial перенесён"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn repeat_install_does_not_duplicate_files() {
        // Контракт PHOTO «повтор без дублей»: повтор — AlreadyInstalled, целевой
        // файл НЕ тронут (canary цел), дублей нет.
        let root = temp_dir("repeat");
        let partial_dir = root.join("data").join("partial");
        write_partial(&partial_dir, "model.x", b"first");
        place_file(
            &partial_dir,
            &dirs_under(&root),
            "model.x",
            ComponentKind::Model,
        )
        .expect("первое размещение");
        // Второй прогон: новый partial (старый перенесён) — цель занята.
        write_partial(&partial_dir, "model.x", b"second");
        let outcome = place_file(
            &partial_dir,
            &dirs_under(&root),
            "model.x",
            ComponentKind::Model,
        )
        .expect("повтор");
        assert_eq!(
            outcome,
            PlaceOutcome::AlreadyInstalled {
                target: root.join("models").join("model.x")
            },
            "повтор — пропуск честно"
        );
        assert_eq!(
            std::fs::read(root.join("models").join("model.x")).expect("чтение"),
            b"first",
            "целевой файл не подменён молча"
        );
        let entries: Vec<_> = std::fs::read_dir(root.join("models"))
            .expect("каталог целей")
            .collect();
        assert_eq!(entries.len(), 1, "дублей нет");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_partial_leaves_target_untouched() {
        // Провал выборки/проверки: размещение не выполняется, целевое место не тронуто.
        let root = temp_dir("missing-partial");
        let partial_dir = root.join("data").join("partial");
        std::fs::create_dir_all(&partial_dir).expect("каталог partial");
        let err = place_file(
            &partial_dir,
            &dirs_under(&root),
            "model.x",
            ComponentKind::Model,
        )
        .unwrap_err();
        assert!(matches!(err, PlaceError::SourceMissing { .. }), "{err}");
        assert!(!root.join("models").exists(), "каталог целей не создан");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn engine_kind_is_an_honest_error_not_silent_placement() {
        // Движок/скрипт — многофайловые компоненты (распаковка 4.6 отложен):
        // честная ошибка, а не «куда-то положили».
        let root = temp_dir("engine");
        let partial_dir = root.join("data").join("partial");
        write_partial(&partial_dir, "engine.comfyui", b"zip-bytes");
        let err = place_file(
            &partial_dir,
            &dirs_under(&root),
            "engine.comfyui",
            ComponentKind::Engine,
        )
        .unwrap_err();
        assert!(matches!(err, PlaceError::KindNotPlaced { .. }), "{err}");
        assert!(
            partial_path(&partial_dir, "engine.comfyui").is_file(),
            "partial не тронут"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn blocked_target_directory_is_an_error() {
        // Путь целей занят файлом: create_dir_all проваливается — ошибка
        // «что случилось + что сделать», а не паника.
        let root = temp_dir("blocked");
        let partial_dir = root.join("data").join("partial");
        write_partial(&partial_dir, "model.x", b"bytes");
        std::fs::write(root.join("models"), b"not a dir").expect("файл вместо каталога");
        let err = place_file(
            &partial_dir,
            &dirs_under(&root),
            "model.x",
            ComponentKind::Model,
        )
        .unwrap_err();
        assert!(matches!(err, PlaceError::CreateDir { .. }), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
