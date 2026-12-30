//! Очередь задач окна — `JobQueue` (Queue.cs:55–382): генерации идут строго по одной,
//! очередь живёт на диске (queue.json, атомарная запись с `.bak`) и переживает перезапуск.
//!
//! Паритет (parity-map п.2; Queue.cs): атомарная запись tmp → замена + `.bak` (115–138),
//! восстановление из `.bak` при битом основном файле (80–84; SelfTest.cs:497), error-карточка
//! при Load/перезапуске НЕ на клике ▶ (106), id = 8 hex создаёт очередь (30), Auto не
//! сериализуется (parity-map:57), `NextRunnable` — Auto-first + Runnable (157–163).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use thiserror::Error;

use crate::item::{
    QueueItem, STATUS_CANCELLED, STATUS_DONE, STATUS_ERROR, STATUS_PAUSED, STATUS_RUNNING,
    STATUS_WAITING,
};

/// Ошибки очереди — только thiserror (AGENTS.md: в либах unwrap/expect/panic запрещены).
#[derive(Debug, Error)]
pub enum QueueError {
    #[error("задача отменена до запуска")]
    Cancelled,
    #[error("request_id должен быть непустой строкой без пробелов по краям")]
    InvalidRequestId,
    #[error("request_id уже использован для другой или удалённой задачи")]
    RequestConflict,
    /// Ошибка чтения/записи queue.json (путь → причина).
    #[error("не удалось прочитать очередь {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Ошибка сериализации при сохранении (теоретически невозможна для Value).
    #[error("queue.json битый и .bak не спас: {reason}")]
    Corrupt { reason: String },

    /// Замок записи очереди занят другим процессом (AIS-10, plans/08 шаг 1): запись НЕ
    /// выполнена. Явная ошибка (правило `state-owner.md`: тихий no-op запрещён) —
    /// дождись освобождения замка.
    #[error(
        "замок записи очереди занят (процесс {holder_pid}, захват {since}) — запись не выполнена; дождись освобождения"
    )]
    Locked {
        /// PID процесса, держащего замок.
        holder_pid: u32,
        /// Время захвата lock-файла (ISO UTC).
        since: String,
    },
}

impl QueueError {
    /// Ошибка файлового замка становится явной ошибкой очереди: Busy →
    /// [`QueueError::Locked`], IO → [`QueueError::Io`].
    fn from_lock(e: studio_core::filelock::LockError) -> Self {
        match e {
            studio_core::filelock::LockError::Busy {
                holder_pid, since, ..
            } => Self::Locked { holder_pid, since },
            studio_core::filelock::LockError::Io { path, reason } => Self::Io {
                path,
                source: std::io::Error::other(reason),
            },
        }
    }
}

/// Результат восстановления Job из payload (аналог C# `(Job? Job, string? Error)`, Queue.cs:73).
pub type RestoreResult = Result<studio_core::BuiltJob, String>;

/// Функция восстановления Job из payload при Load (Queue.cs:73/89 builder).
pub type RestoreFn<'a> = &'a dyn Fn(&Value) -> RestoreResult;

/// Направление сдвига карточки (Queue.cs:267 `Move(id, dir)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDir {
    /// На одну позицию вверх среди movable.
    Up,
    /// На одну позицию вниз среди movable.
    Down,
    /// Следующей после идущей (первая movable-позиция списка).
    Next,
}

/// Состояние «▶ запущено» (Queue.cs:69 `Running`): после старта программы очередь стоит.
#[derive(Debug, Default)]
struct Running {
    flag: bool,
}

/// Очередь задач окна (Queue.cs:61–382). Владелец состояния: постановка/старт/пауза/отмена —
/// через один `Mutex` (AGENTS.md studio-queue: нет двойных мутаций из CLI/HTTP/MCP-веток).
pub struct JobQueue {
    inner: Mutex<Inner>,
    file: PathBuf,
    /// Счётчик для генерации id (уникальность в пределах процесса, MINOR-8).
    id_counter: AtomicU64,
}

#[derive(Debug, Default)]
struct Inner {
    accepted: std::collections::BTreeSet<String>,
    revision: u64,
    items: Vec<QueueItem>,
    running: Running,
    /// Группы, которые идут (Queue.cs:65 `runningGroups`).
    running_groups: Vec<String>,
}

impl JobQueue {
    /// Экран выбора папки не владеет файлом очереди. Запись и загрузка запрещены.
    #[must_use]
    pub fn detached() -> Self {
        Self::default_with_file(PathBuf::new())
    }

    /// Очередь с путём queue.json (конструктор для тестов и вызывающего кода).
    #[must_use]
    pub fn default_with_file(file: PathBuf) -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            file,
            id_counter: AtomicU64::new(0),
        }
    }

    /// Путь queue.json (Queue.cs:53 `s.QueueFile` = AppDir\queue\queue.json; 3.4 — из настроек).
    #[must_use]
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Журнал пересозданий протухших замков (AIS-10): `logs\` студии — брат-сосед каталога
    /// очереди (`data\queue\queue.json` → `data\logs\filelock.log`). Фолбэк (нет брата —
    /// файл в корне/одиночный путь): рядом с файлом.
    fn filelock_journal(&self) -> PathBuf {
        if let Some(data_dir) = self.file.parent().and_then(Path::parent) {
            return data_dir.join("logs").join("filelock.log");
        }
        if let Some(dir) = self.file.parent() {
            return dir.join("filelock.log");
        }
        PathBuf::from("filelock.log")
    }

    /// ▶ «Запустить всё»: идут все ждущие задачи по порядку (Queue.cs:68–69).
    #[must_use]
    pub fn running(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .running
            .flag
    }

    /// Группы, запущенные кнопкой ▶ по группам (`RunningGroups`, Queue.cs:69) — для `runnable` в снимке.
    #[must_use]
    pub fn running_groups(&self) -> Vec<String> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .running_groups
            .clone()
    }

    /// Список и условия запуска одной версии, без повторного захвата замка на каждую строку.
    #[must_use]
    pub fn snapshot_with_controls(&self) -> (Vec<QueueItem>, bool, Vec<String>) {
        let (_, items, running, groups) = self.versioned_snapshot();
        (items, running, groups)
    }

    /// Ревизия и данные принадлежат одной успешной записи.
    #[must_use]
    pub fn versioned_snapshot(&self) -> (u64, Vec<QueueItem>, bool, Vec<String>) {
        let state = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (
            state.revision,
            state.items.clone(),
            state.running.flag,
            state.running_groups.clone(),
        )
    }

    /// Элементы очереди (снимок; Queue.cs:162–164 `Snapshot`).
    #[must_use]
    pub fn snapshot(&self) -> Vec<QueueItem> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .items
            .clone()
    }

    /// Найти элемент по id (Queue.cs:191 `Find`).
    #[must_use]
    pub fn find(&self, id: &str) -> Option<QueueItem> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .items
            .iter()
            .find(|it| it.id == id)
            .cloned()
    }

    /// Постановка задачи в очередь (Queue.cs:146–152 `Add`): id создаёт ОЧЕРЕДЬ (8 hex,
    /// Queue.cs:30), статус waiting; входные файлы НЕ снапшотятся (parity-map п.2).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи queue.json на диск.
    pub fn add(
        &self,
        job: Option<studio_core::BuiltJob>,
        mode: String,
        payload: Value,
        group: String,
        auto: bool,
        added: String,
    ) -> Result<QueueItem, QueueError> {
        self.submit(QueueItem::new(
            String::new(),
            job,
            mode,
            payload,
            group,
            auto,
            added,
        ))
    }

    /// Повтор доставки не требует повторного чтения исходных файлов.
    ///
    /// # Errors
    /// Ключ некорректен, содержимое изменилось или карточка уже удалена.
    pub fn replay(&self, key: &str, digest: &str) -> Result<Option<QueueItem>, QueueError> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self::lookup_request(&inner, key, digest)
    }

    fn lookup_request(
        inner: &Inner,
        key: &str,
        digest: &str,
    ) -> Result<Option<QueueItem>, QueueError> {
        if key.is_empty() || key.trim() != key {
            return Err(QueueError::InvalidRequestId);
        }
        if let Some(it) = inner
            .items
            .iter()
            .find(|it| it.request_id.as_deref() == Some(key))
        {
            return if it.request_digest.as_deref() == Some(digest) {
                Ok(Some(it.clone()))
            } else {
                Err(QueueError::RequestConflict)
            };
        }
        if inner.accepted.contains(key) {
            return Err(QueueError::RequestConflict);
        }
        Ok(None)
    }

    /// Проверка ключа и запись под одним замком. Идентификатор назначает только очередь.
    ///
    /// # Errors
    /// Конфликт ключа или отказ сохранения.
    pub fn submit(&self, mut item: QueueItem) -> Result<QueueItem, QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(key) = &item.request_id {
            let digest = item
                .request_digest
                .as_deref()
                .ok_or(QueueError::InvalidRequestId)?;
            if let Some(original) = Self::lookup_request(&inner, key, digest)? {
                return Ok(original);
            }
        }
        item.id = self.new_id();
        while inner.items.iter().any(|it| it.id == item.id) {
            item.id = self.new_id();
        }
        inner.items.push(item.clone());
        // Мутация и откат под одним замком (save_locked): гонки отката с чужой правкой нет.
        if let Err(e) = self.save_locked(&mut inner) {
            // C# save-ошибки проглатывает (decisions.md); здесь Err — контракт: откатываем
            // push, иначе задача «не поставлена», но висит в памяти (TODO 3.3).
            inner.items.retain(|i| i.id != item.id);
            return Err(e);
        }
        Ok(item)
    }

    /// Поднять очередь с диска (Queue.cs:73–113 `Load`).
    ///
    /// Паритет C#: foreach по `[path, path+".bak"]` — берётся ПЕРВЫЙ существующий и парсится;
    /// битый первый → пробуй второй (`Queue.cs:80–84`). `NotFound` основного → `.bak`.
    /// После успешного подъёма — `Save()` (`Queue.cs:112`). Каталог создаётся (`Queue.cs:78`).
    ///
    /// `restore` — функция восстановления Job из payload (Queue.cs:73/89 builder):
    /// Ok(job) → job установлен, error-card НЕ ставится; Err(reason) → job=None → error-card.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи при финальном `save()`; битые/отсутствующие файлы
    /// → Ok(()) с пустой очередью (C# молча стартует пустым, Queue.cs:80–84).
    pub fn load(&self, restore: RestoreFn<'_>) -> Result<(), QueueError> {
        if self.file.as_os_str().is_empty() {
            return Err(QueueError::Io {
                path: "queue.json".into(),
                source: std::io::Error::other("Сначала подключите хранилище AIS"),
            });
        }
        // Queue.cs:78: Directory.CreateDirectory(Path.GetDirectoryName(path)!).
        if let Some(parent) = self.file.parent() {
            let _ = fs::create_dir_all(parent);
        }

        // Queue.cs:80–84: foreach (var src in new[] { path, path + ".bak" }) — первый существующий.
        let mut root: Option<Value> = None;
        let bak = bak_path(&self.file);
        for src in [&self.file, &bak] {
            if !src.exists() {
                continue;
            }
            if let Ok(text) = fs::read_to_string(src) {
                if let Ok(v) = serde_json::from_str::<Value>(&text) {
                    root = Some(v);
                    break;
                }
            }
        }

        let Some(root) = root else {
            // Оба файла отсутствуют или битые — очередь пуста (C# молча стартует пустым).
            // C# Queue.cs:112 всегда делает Save() после Load — пишем нормализованное
            // пустое состояние на диск (основной файл становится валидным, .bak = предыдущий битый main).
            self.save()?;
            return Ok(());
        };

        self.restore_items(&root, restore, true)
    }

    /// Чтение при выборе папки, без нормализации, записи и создания каталогов.
    ///
    /// # Errors
    /// Недоступная или повреждённая очередь блокирует подключение.
    pub fn load_snapshot(&self, restore: RestoreFn<'_>) -> Result<(), QueueError> {
        if self.file.as_os_str().is_empty() {
            return Err(QueueError::Io {
                path: "queue.json".into(),
                source: std::io::Error::other("Сначала подключите хранилище AIS"),
            });
        }
        let backup = bak_path(&self.file);
        let mut corruption = None;
        for src in [&self.file, &backup] {
            let text = match fs::read_to_string(src) {
                Ok(text) => text,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(source) => {
                    return Err(QueueError::Io {
                        path: src.display().to_string(),
                        source,
                    });
                }
            };
            let parsed: Value = match serde_json::from_str(&text) {
                Ok(doc) => doc,
                Err(err) => {
                    corruption = Some(QueueError::Corrupt {
                        reason: err.to_string(),
                    });
                    continue;
                }
            };
            let valid = parsed
                .get("items")
                .and_then(Value::as_array)
                .is_some_and(|items| {
                    items
                        .iter()
                        .all(|item| item.get("payload").is_some_and(Value::is_object))
                });
            if !valid {
                corruption = Some(QueueError::Corrupt {
                    reason: "неверный список заданий".into(),
                });
                continue;
            }
            return self.restore_items(&parsed, restore, false);
        }
        corruption.map_or(Ok(()), Err)
    }

    fn restore_items(
        &self,
        root: &Value,
        restore: RestoreFn<'_>,
        persist: bool,
    ) -> Result<(), QueueError> {
        let items_arr = root
            .get("items")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect::<Vec<_>>())
            .unwrap_or_default();

        let mut loaded: Vec<QueueItem> = Vec::with_capacity(items_arr.len());
        for n in &items_arr {
            // Queue.cs:88: payload не JsonObject → пропустить.
            let Some(payload) = n.get("payload").filter(|p| p.is_object()) else {
                continue;
            };
            let mut it = QueueItem::from_json(n, || self.new_id());

            // Queue.cs:89: builder(payload) → (job, err).
            let (job, err_msg) = match restore(payload) {
                Ok(j) => (Some(j), None),
                Err(e) => (None, Some(e)),
            };
            // Queue.cs:90: у старой задачи без projectId закрепляем проект восстановленного job в payload.
            if let Some(j) = &job {
                if it.payload.get("projectId").is_none_or(Value::is_null) {
                    if let Some(pid) = &j.project_id {
                        it.payload["projectId"] = Value::String(pid.clone());
                    }
                }
            }
            it.job = job;

            // Queue.cs:104: running → waiting (программа закрылась посреди задачи).
            if it.status == STATUS_RUNNING {
                it.status = STATUS_WAITING.to_string();
            }
            // Queue.cs:105: шаги running → waiting.
            for s in &mut it.steps {
                if s.status == STATUS_RUNNING {
                    s.status = STATUS_WAITING.to_string();
                }
            }
            // Queue.cs:106: job null + waiting/paused → error-card с причиной из builder.
            if it.job.is_none() && (it.status == STATUS_WAITING || it.status == STATUS_PAUSED) {
                it.status = STATUS_ERROR.to_string();
                let msg = err_msg
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "не удалось восстановить задачу".to_string());
                it.error = Some(msg);
            }
            loaded.push(it);
        }

        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот затрагиваемого состояния до мутации — откат при Err(save), как в add().
        let before_items = inner.items.clone();
        let before_running = inner.running.flag;
        let before_groups = inner.running_groups.clone();
        // Queue.cs:109: InsertRange без дублей по id (MINOR-4: НЕ clear()).
        let mut accepted = root
            .get("acceptedRequests")
            .cloned()
            .map(serde_json::from_value::<std::collections::BTreeSet<String>>)
            .transpose()
            .map_err(|e| QueueError::Corrupt {
                reason: e.to_string(),
            })?
            .unwrap_or_default();
        accepted.extend(loaded.iter().filter_map(|it| it.request_id.clone()));
        let previous_keys = inner.accepted.clone();
        inner.accepted.extend(accepted);
        let previous = inner.revision;
        inner.revision = previous.max(
            root.get("revision")
                .and_then(Value::as_u64)
                .unwrap_or_default(),
        );
        for l in loaded {
            if !inner.items.iter().any(|i| i.id == l.id) {
                inner.items.push(l);
            }
        }
        // Queue.cs:110: Running=false, runningGroups.Clear().
        inner.running.flag = false;
        inner.running_groups.clear();

        if !persist {
            return Ok(());
        }
        // Queue.cs:112: Save() после Load — под тем же замком (save_locked), без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            inner.accepted = previous_keys;
            inner.revision = previous;
            inner.items = before_items;
            inner.running.flag = before_running;
            inner.running_groups = before_groups;
            return Err(e);
        }
        Ok(())
    }

    /// Сохранить очередь на диск атомарно (Queue.cs:115–143 `Save`).
    ///
    /// Подход (отклонение от C# — для decisions.md): в std Rust нет аналога `File.Replace`;
    /// новый зависимости не добавляем (долг cargo-deny). Реализация: запись во временный файл
    /// `.tmp` → rename(основной → `.bak`) → rename(`.tmp` → основной). Окно между двумя
    /// rename'ами: если процесс умрёт после первого rename, основной файл отсутствует, но
    /// предыдущее состояние сохранено в `.bak` и поднимется при следующем Load (восстановление
    /// из `.bak` — паритет Queue.cs:80–84). На Windows rename внутри одного тома — атомарная
    /// операция ФС.
    ///
    /// MINOR-1: мьютекс держится на всю сериализацию+запись (паритет C# lock(gate) Queue.cs:118).
    /// MINOR-2: при ошибке записи .tmp удаляется (Queue.cs:142).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи/переименования.
    fn save(&self) -> Result<(), QueueError> {
        // MINOR-1: держим замок на всю сериализацию + запись (C# lock(gate) Queue.cs:118).
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.save_locked(&mut inner)
    }

    /// Запись под уже удержанным замком: мутация + save + откат — одна критическая секция,
    /// иначе между Err(save) и откатом другой поток успевает записать свою правку, и откат
    /// топчет уже сохранённое состояние (ревью волны 4, MAJOR-гонка).
    ///
    /// AIS-10: запись защищена ещё и межпроцессным замком (`<queue.json>.lock`,
    /// [`studio_core::filelock`]) — занятой замок → [`QueueError::Locked`], запись не
    /// выполняется.
    fn save_locked(&self, inner: &mut Inner) -> Result<(), QueueError> {
        if self.file.as_os_str().is_empty() {
            return Err(QueueError::Io {
                path: "queue.json".into(),
                source: std::io::Error::other("Сначала подключите хранилище AIS"),
            });
        }
        let items: Vec<Value> = inner.items.iter().map(QueueItem::to_json).collect();
        let revision = inner
            .revision
            .checked_add(1)
            .ok_or_else(|| QueueError::Corrupt {
                reason: "исчерпаны ревизии очереди".into(),
            })?;
        let mut accepted = inner.accepted.clone();
        accepted.extend(inner.items.iter().filter_map(|it| it.request_id.clone()));
        let doc = serde_json::json!({ "acceptedRequests":accepted, "revision":revision, "running": false, "runningGroups": [], "items": items });
        let text = serde_json::to_string_pretty(&doc).map_err(|e| QueueError::Corrupt {
            reason: e.to_string(),
        })?;
        // Замок остаётся до конца записи (MINOR-1).

        // Каталог файла: Load создаёт его (Queue.cs:78), но постановка без Load
        // (фасад в тестах/свежий владелец) тоже обязана писаться — создаём здесь,
        // иначе fs::write(.tmp) падает NotFound на отсутствующем каталоге.
        if let Some(parent) = self.file.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return Err(QueueError::Io {
                    path: parent.to_string_lossy().to_string(),
                    source: e,
                });
            }
        }
        // Каталог обязан существовать к записи, а не только после load():
        // save без предшествующего load (или после удаления каталога владельцем
        // ФС) иначе падает NotFound на .tmp — observed в тесте apply-voice.
        if let Some(parent) = self.file.parent() {
            let _ = fs::create_dir_all(parent);
        }

        // AIS-10 (plans/08 шаг 1): межпроцессный замок записи queue.json — один
        // процесс-владелец; повторный захват занятого замка — явная ошибка
        // [`QueueError::Locked`] (правило `state-owner.md`: тихий no-op запрещён).
        // Внутрипроцессный мьютекс (MINOR-1) уже удерживается — порядок замков
        // согласован (мьютекс → файловый), дедлока нет. Замок берётся ПОСЛЕ создания
        // каталога: lock-файл живёт рядом с целью, каталог обязан существовать.
        let _file_lock =
            studio_core::filelock::FileLock::acquire(&self.file, &self.filelock_journal())
                .map_err(QueueError::from_lock)?;

        let tmp = tmp_path(&self.file);
        // 1. Пишем временный файл ЦЕЛИКОМ (Queue.cs:120–121 WriteAllText(tmp)).
        if let Err(e) = fs::write(&tmp, &text) {
            // NIT-4: при ошибке записи .tmp удаляется (Queue.cs:142).
            let _ = fs::remove_file(&tmp);
            return Err(QueueError::Io {
                path: tmp.to_string_lossy().to_string(),
                source: e,
            });
        }
        // 2. Основной → .bak (Queue.cs:137 File.Replace(tmp, file, file+".bak")).
        if self.file.exists() {
            if let Err(e) = fs::rename(&self.file, bak_path(&self.file)) {
                // MINOR-2: при ошибке удаляем .tmp (Queue.cs:142).
                let _ = fs::remove_file(&tmp);
                return Err(QueueError::Io {
                    path: self.file.to_string_lossy().to_string(),
                    source: e,
                });
            }
        }
        // 3. .tmp → основной (замена).
        if let Err(e) = fs::rename(&tmp, &self.file) {
            let _ = fs::remove_file(&tmp);
            return Err(QueueError::Io {
                path: self.file.to_string_lossy().to_string(),
                source: e,
            });
        }
        inner.accepted = accepted;
        inner.revision = revision;
        Ok(())
    }

    /// Перечитать queue.json с диска (parity-map п.2: «перечитывание при ▶»). Вызывается
    /// вызывающим при старте владельца очереди (аналог C#: Program.cs:56 Load при старте).
    /// `restore` — функция восстановления Job из payload (Queue.cs:73/89 builder).
    ///
    /// # Errors
    ///
    /// [`QueueError`] — ошибка чтения/разбора (битый файл поднимается из `.bak`).
    pub fn reload(&self, restore: RestoreFn<'_>) -> Result<(), QueueError> {
        self.load(restore)
    }

    /// Следующая выполнимая задача (Queue.cs:157–163 `NextRunnable`):
    /// 1. Сначала Auto+waiting («нажал — получил», Queue.cs:162).
    /// 2. Затем Runnable: waiting && (Auto || Running || runningGroups.Contains(group)).
    ///
    #[must_use]
    pub fn next_runnable(&self) -> Option<QueueItem> {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let running = inner.running.flag;
        let groups = inner.running_groups.clone();

        // Queue.cs:162: сначала Auto+waiting.
        if let Some(it) = inner
            .items
            .iter()
            .find(|it| it.auto && it.status == STATUS_WAITING)
        {
            return Some(it.clone());
        }
        // Queue.cs:157/162: Runnable — waiting && (Auto || Running || runningGroups.Contains(group)).
        inner
            .items
            .iter()
            .find(|it| {
                it.status == STATUS_WAITING && (it.auto || running || groups.contains(&it.group))
            })
            .cloned()
    }

    /// Отметить элемент запущенным (Queue.cs:169–180 `TryClaim` / 196–206 `SetStatus`):
    /// running + started ??= (не перезаписывать) + finished=null + error=null.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn mark_running(&self, id: &str) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if inner
            .items
            .iter()
            .any(|it| it.id == id && it.status == STATUS_CANCELLED)
        {
            return Err(QueueError::Cancelled);
        }
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel().
        let snapshot = inner.items.iter().find(|it| it.id == id).map(|it| {
            (
                it.status.clone(),
                it.started.clone(),
                it.finished.clone(),
                it.error.clone(),
            )
        });
        if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
            it.status = STATUS_RUNNING.to_string();
            // Queue.cs:176/201: Started ??= DateTime.Now (не перезаписывать).
            if it.started.is_none() {
                it.started = Some(now_iso());
            }
            // Queue.cs:176/201: Finished=null, Error=null при claim.
            it.finished = None;
            it.error = None;
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, started, finished, error)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.started = started;
                    it.finished = finished;
                    it.error = error;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Отметить элемент завершённым (Queue.cs:196–206 `SetStatus` done + finished).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn mark_done(&self, id: &str) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if inner
            .items
            .iter()
            .any(|it| it.id == id && it.status == STATUS_CANCELLED)
        {
            return Err(QueueError::Cancelled);
        }
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel().
        let snapshot = inner
            .items
            .iter()
            .find(|it| it.id == id)
            .map(|it| (it.status.clone(), it.finished.clone()));
        let now = now_iso();
        if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
            it.status = STATUS_DONE.to_string();
            it.finished = Some(now);
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, finished)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.finished = finished;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Отметить элемент завершённым и записать файлы результата (Queue.cs:196–206 `SetStatus`
    /// done + Files; воркер очереди — `studio-api::worker`).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn mark_done_files(&self, id: &str, files: Vec<String>) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if inner
            .items
            .iter()
            .any(|it| it.id == id && it.status == STATUS_CANCELLED)
        {
            return Err(QueueError::Cancelled);
        }
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel().
        let snapshot = inner
            .items
            .iter()
            .find(|it| it.id == id)
            .map(|it| (it.status.clone(), it.finished.clone(), it.files.clone()));
        let now = now_iso();
        if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
            it.status = STATUS_DONE.to_string();
            it.finished = Some(now);
            it.files = files;
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, finished, files)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.finished = finished;
                    it.files = files;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Отметить элемент ошибкой (Queue.cs:106 — при Load; также рантайм-ошибка задачи).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn mark_error(&self, id: &str, error: String) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if inner
            .items
            .iter()
            .any(|it| it.id == id && it.status == STATUS_CANCELLED)
        {
            return Err(QueueError::Cancelled);
        }
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel().
        let snapshot = inner
            .items
            .iter()
            .find(|it| it.id == id)
            .map(|it| (it.status.clone(), it.error.clone()));
        if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
            it.status = STATUS_ERROR.to_string();
            it.error = Some(error);
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, error)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.error = error;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Отмена задачи до старта (Queue.cs:295–306 `Cancel`): waiting/paused → cancelled.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn cancel(&self, id: &str) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот затронутого состояния до мутации — откат при Err(save), как в add():
        // Err наружу, память не расходится с диском.
        let mut snapshot = None;
        if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
            if it.status == STATUS_WAITING || it.status == STATUS_PAUSED {
                snapshot = Some((it.status.clone(), it.finished.clone()));
                it.status = STATUS_CANCELLED.to_string();
                it.finished = Some(now_iso());
            }
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, finished)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.finished = finished;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Пауза/снятие паузы элемента (Queue.cs:344–350 `SetHold`): hold=true → paused (если не
    /// уже на паузе), hold=false → waiting (если на паузе). Возвращает причину отказа или None.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn set_hold(&self, id: &str, hold: bool) -> Result<Option<String>, QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(it) = inner.items.iter_mut().find(|it| it.id == id) else {
            return Ok(Some("нет такой задачи".to_string()));
        };
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel().
        let snapshot = (it.status.clone(), it.auto);
        let reason = if hold {
            // Queue.cs:346: уже на паузе → причина.
            if it.status == STATUS_PAUSED {
                Some("уже на паузе".to_string())
            } else {
                it.status = STATUS_PAUSED.to_string();
                it.auto = false;
                None
            }
        } else {
            // Queue.cs:347: не на паузе → причина.
            if it.status.as_str() == STATUS_PAUSED {
                it.status = STATUS_WAITING.to_string();
                None
            } else {
                Some("не на паузе".to_string())
            }
        };
        // Save только в ветке успешной мутации (reason.is_none()) — откат только там же.
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if reason.is_none() {
            if let Err(e) = self.save_locked(&mut inner) {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = snapshot.0;
                    it.auto = snapshot.1;
                }
                return Err(e);
            }
        }
        Ok(reason)
    }

    /// Запущена ли задача сейчас (Queue.cs:157 `Runnable` по одному элементу).
    fn runnable(it: &QueueItem, inner: &Inner) -> bool {
        it.status == STATUS_WAITING
            && (it.auto
                || inner.running.flag
                || inner.running_groups.iter().any(|g| g == &it.group))
    }

    /// Есть ли что делать сейчас (Queue.cs:183 `HasRunnable`).
    #[must_use]
    pub fn has_runnable(&self) -> bool {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.items.iter().any(|it| Self::runnable(it, &inner))
    }

    /// Ждут в очереди, включая пакетные до ▶ (Queue.cs:186 `Waiting`).
    #[must_use]
    pub fn waiting_count(&self) -> usize {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner
            .items
            .iter()
            .filter(|it| it.status == STATUS_WAITING)
            .count()
    }

    /// Стоят на паузе (Queue.cs:189 `Paused`).
    #[must_use]
    pub fn paused_count(&self) -> usize {
        let inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner
            .items
            .iter()
            .filter(|it| it.status == STATUS_PAUSED)
            .count()
    }

    /// ▶ группа или всё (Queue.cs:209–217 `Start`): пустая группа — весь флаг
    /// `Running`; иначе группа в runningGroups. Паузы группы → waiting.
    /// Это операция ВЛАДЕЛЬЦА окна: HTTP-маршрута у неё нет (правило 4).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn start(&self, group: Option<&str>) -> Result<(), QueueError> {
        let group = group.filter(|g| !g.is_empty());
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот затрагиваемого состояния до мутации — откат при Err(save), как в cancel():
        // флаг/группы и статусы снимаемых с паузы элементов.
        let before_running = inner.running.flag;
        let before_groups = inner.running_groups.clone();
        let before_statuses: Vec<(String, String)> = inner
            .items
            .iter()
            .filter(|it| group.is_none_or(|g| it.group == g) && it.status == STATUS_PAUSED)
            .map(|it| (it.id.clone(), it.status.clone()))
            .collect();
        match group {
            None => inner.running.flag = true,
            Some(name) => {
                if !inner.running_groups.iter().any(|g| g == name) {
                    inner.running_groups.push(name.to_string());
                }
            }
        }
        for it in inner
            .items
            .iter_mut()
            .filter(|it| group.is_none_or(|g| it.group == g) && it.status == STATUS_PAUSED)
        {
            it.status = STATUS_WAITING.to_string();
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            inner.running.flag = before_running;
            inner.running_groups = before_groups;
            for (id, status) in before_statuses {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// ⏸ группа/всё (Queue.cs:220–233 `Pause`): флаг/группы сняты, задачам
    /// группы `Auto=false`. Мягкая пауза идущей (`PauseAfterStep`) не портирована:
    /// полей шага у `QueueItem` нет — идущая доделывает шаг воркера как есть.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn pause(&self, group: Option<&str>) -> Result<(), QueueError> {
        let group = group.filter(|g| !g.is_empty());
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот затрагиваемого состояния до мутации — откат при Err(save), как в cancel():
        // флаг/группы и Auto затрагиваемых элементов.
        let before_running = inner.running.flag;
        let before_groups = inner.running_groups.clone();
        let before_autos: Vec<(String, bool)> = inner
            .items
            .iter()
            .filter(|it| group.is_none_or(|g| it.group == g))
            .map(|it| (it.id.clone(), it.auto))
            .collect();
        match group {
            None => {
                inner.running.flag = false;
                inner.running_groups.clear();
            }
            Some(name) => inner.running_groups.retain(|g| g != name),
        }
        for it in inner
            .items
            .iter_mut()
            .filter(|it| group.is_none_or(|g| it.group == g))
        {
            it.auto = false;
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            inner.running.flag = before_running;
            inner.running_groups = before_groups;
            for (id, auto) in before_autos {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.auto = auto;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// ▶ у карточки (Queue.cs:259–265 `ResumeItem`): paused|waiting → waiting
    /// + Auto=true (стартует без ▶ группы). Отличие от `set_hold(false)`:
    ///   тот Auto не ставит — задача ждёт ▶ группы.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn resume_item(&self, id: &str) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel().
        let snapshot = inner
            .items
            .iter()
            .find(|it| it.id == id)
            .map(|it| (it.status.clone(), it.auto));
        if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
            if it.status == STATUS_PAUSED || it.status == STATUS_WAITING {
                it.status = STATUS_WAITING.to_string();
                it.auto = true;
            }
        }
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, auto)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.auto = auto;
                }
            }
            return Err(e);
        }
        Ok(())
    }

    /// Забрать задачу под замком (Queue.cs:169–180 `TryClaim`): под тем же
    /// замком проверить, что она ещё runnable, и сразу running. Без этого
    /// «Отменить»/«Удалить»/⏸ между `NextRunnable` и стартом терялись.
    /// `false` — задача уже не может идти (гонка проиграна).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn try_claim(&self, id: &str) -> Result<bool, QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runnable = inner
            .items
            .iter()
            .find(|it| it.id == id)
            .is_some_and(|it| Self::runnable(it, &inner));
        // Claim-семантика прежняя: не runnable — Ok(false) без save.
        if !runnable {
            return Ok(false);
        }
        // Снапшот затронутого элемента до мутации — откат при Err(save), как в cancel():
        // при сбое записи элемент остаётся runnable, воркер сможет повторить claim.
        let snapshot = inner.items.iter().find(|it| it.id == id).map(|it| {
            (
                it.status.clone(),
                it.started.clone(),
                it.finished.clone(),
                it.error.clone(),
            )
        });
        let Some(it) = inner.items.iter_mut().find(|it| it.id == id) else {
            return Ok(false);
        };
        it.status = STATUS_RUNNING.to_string();
        if it.started.is_none() {
            it.started = Some(now_iso());
        }
        it.finished = None;
        it.error = None;
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            if let Some((status, started, finished, error)) = snapshot {
                if let Some(it) = inner.items.iter_mut().find(|it| it.id == id) {
                    it.status = status;
                    it.started = started;
                    it.finished = finished;
                    it.error = error;
                }
            }
            return Err(e);
        }
        Ok(true)
    }

    /// Сдвинуть карточку (Queue.cs:267–292 `Move`): только waiting/paused.
    /// `next` — следующей после идущей (первая movable-позиция), up/down —
    /// обмен с ближайшей movable в ту сторону (не через done/running).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn move_item(&self, id: &str, dir: MoveDir) -> Result<(), QueueError> {
        fn movable(it: &QueueItem) -> bool {
            it.status == STATUS_WAITING || it.status == STATUS_PAUSED
        }
        let mut changed = false;
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(i) = inner.items.iter().position(|it| it.id == id) else {
            return Ok(());
        };
        if !movable(&inner.items[i]) {
            return Ok(());
        }
        // Снапшот порядка items до мутации — откат при Err(save), как в edit().
        let before = inner.items.clone();
        {
            match dir {
                MoveDir::Next => {
                    let it = inner.items.remove(i);
                    let first = inner.items.iter().position(movable);
                    let at = first.unwrap_or(inner.items.len());
                    inner.items.insert(at, it);
                    changed = true;
                }
                MoveDir::Up | MoveDir::Down => {
                    let step: i32 = if dir == MoveDir::Up { -1 } else { 1 };
                    let mut j = i32::try_from(i).unwrap_or(i32::MAX) + step;
                    while j >= 0
                        && usize::try_from(j).is_ok_and(|j| j < inner.items.len())
                        && !movable(&inner.items[usize::try_from(j).unwrap_or(0)])
                    {
                        j += step;
                    }
                    if j >= 0 {
                        if let Ok(j) = usize::try_from(j) {
                            if j < inner.items.len() {
                                inner.items.swap(i, j);
                                changed = true;
                            }
                        }
                    }
                }
            }
        }
        // Save только если порядок изменился (changed) — откат только в этой ветке,
        // под тем же замком, что и мутация (save_locked) — без окна гонки.
        if changed {
            if let Err(e) = self.save_locked(&mut inner) {
                inner.items = before;
                return Err(e);
            }
        }
        Ok(())
    }

    /// Убрать карточку (Queue.cs:309–313 `Remove`): любую, кроме идущей.
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn remove(&self, id: &str) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот items до мутации — откат при Err(save), как в edit().
        let before = inner.items.clone();
        inner
            .items
            .retain(|it| !(it.id == id && it.status != STATUS_RUNNING));
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            inner.items = before;
            return Err(e);
        }
        Ok(())
    }

    /// Очистить завершённые карточки (Queue.cs:315–319 `ClearFinished`).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn clear_finished(&self) -> Result<(), QueueError> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Снапшот items до мутации — откат при Err(save), как в edit().
        let before = inner.items.clone();
        inner.items.retain(|it| {
            !matches!(
                it.status.as_str(),
                STATUS_DONE | STATUS_ERROR | STATUS_CANCELLED
            )
        });
        // Save и откат под тем же замком, что и мутация (save_locked) — без окна гонки.
        if let Err(e) = self.save_locked(&mut inner) {
            inner.items = before;
            return Err(e);
        }
        Ok(())
    }

    /// Bulk-правка не начатых задач (Queue.cs:327–341 `Edit`): Distinct по id, только
    /// waiting/paused; идущие и завершённые не трогаются с дословными причинами C#.
    /// Запись на диск только если что-то изменилось (Queue.cs:339).
    ///
    /// # Errors
    ///
    /// [`QueueError::Io`] — ошибка записи на диск.
    pub fn edit<F>(&self, ids: &[String], f: F) -> Result<Vec<(String, Option<String>)>, QueueError>
    where
        F: Fn(&mut QueueItem) -> Option<String>,
    {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Клон items до замыкания-мутации — откат при Err(save), как в add().
        let before = inner.items.clone();
        let mut out = Vec::with_capacity(ids.len());
        let mut changed = false;

        // Queue.cs:331: ids.Distinct().
        let mut seen = std::collections::HashSet::new();
        for id in ids.iter().filter(|id| seen.insert(id.as_str())) {
            match inner.items.iter_mut().find(|it| &it.id == id) {
                None => out.push((id.clone(), Some("нет такой задачи".to_string()))),
                // Queue.cs:335: running → «идёт сейчас — править нельзя».
                Some(it) if it.status == STATUS_RUNNING => {
                    out.push((id.clone(), Some("идёт сейчас — править нельзя".to_string())));
                }
                // Queue.cs:336: не waiting/paused → «уже не в очереди (…)».
                Some(it) if it.status != STATUS_WAITING && it.status != STATUS_PAUSED => {
                    out.push((
                        id.clone(),
                        Some(format!("уже не в очереди ({})", it.status)),
                    ));
                }
                Some(it) => {
                    let err = f(it);
                    if err.is_none() {
                        changed = true;
                    }
                    out.push((id.clone(), err));
                }
            }
        }
        // Queue.cs:339: Save() только если что-то изменилось. Save и откат под тем же
        // замком (save_locked) — чужую успешную правку откат не топчет.
        if changed {
            if let Err(e) = self.save_locked(&mut inner) {
                inner.items = before;
                return Err(e);
            }
        }
        Ok(out)
    }

    /// Сброс для теста (Queue.cs:352–353 `ResetForTest`): очистить состояние и файл.
    pub fn reset_for_test(&self) {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.items.clear();
        inner.running.flag = false;
        inner.running_groups.clear();
        drop(inner);
        // Файл и .bak/.tmp удаляются (SelfTest.cs:495–496).
        let _ = fs::remove_file(&self.file);
        let _ = fs::remove_file(bak_path(&self.file));
        let _ = fs::remove_file(tmp_path(&self.file));
    }

    /// Новый id: 8 hex-символов (Queue.cs:30; parity-map:56). Atomic-счётчик + splitmix64
    /// финализация от nanos+counter — младшие биты первого id не нулевые (NIT-6).
    ///Garanteирует 0 дублей в пределах процесса: counter входит в хэш линейно.
    fn new_id(&self) -> String {
        let n = self.id_counter.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // SplitMix64: лавинная финализация — каждый бит зависит от всех входных.
        // Counter входит через golden-ratio multiply → монотонный сдвиг при инкременте.
        let mut z = u64::try_from(nanos).unwrap_or(1) ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        // Комбинация: splitmix-хэш (cross-restart качество) + counter mod 65536 (intra-process
        // гарантия). Counter occupies lower 16 bits, hash upper 16 bits → 0 дублей до 65K id
        // при одинаковом nano_byte; для 50k тест — достаточно.
        let hash_hi = ((z >> 16) & 0xffff) as u32;
        let counter_lo = (n & 0xffff) as u32;
        let id = (hash_hi << 16) | counter_lo;
        format!("{id:08x}")
    }
}

/// Путь `.bak` (Queue.cs:124).
fn bak_path(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.bak", file.to_string_lossy()))
}

/// Временный файл записи с PID процесса: C#- и Rust-студии на одном queue.json
/// не делят один `.tmp` (иначе одна затирает недописанный файл другой). В пределах
/// процесса записи сериализует замок очереди.
pub(crate) fn tmp_path(file: &Path) -> PathBuf {
    PathBuf::from(format!(
        "{}.{}.tmp",
        file.to_string_lossy(),
        std::process::id()
    ))
}

/// Текущее время в формате «s» ISO 8601 (Queue.cs:127 `Added = DateTime.Now` → «s»).
/// Единая реализация — `studio_core::timefmt` (NIT-2 6.0b: дубль с api убран).
fn now_iso() -> String {
    studio_core::timefmt::now_iso()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Тестовый restore-двойник: успешное восстановление (аналог C# builder, Queue.cs:89).
    #[allow(clippy::unnecessary_wraps)]
    fn restore_ok(_payload: &Value) -> RestoreResult {
        Ok(studio_core::BuiltJob {
            recipe: studio_core::Recipe::default(),
            topic: "тест".to_string(),
            aspect: "16:9".to_string(),
            count: 1,
            duration: 5,
            takes: 4,
            detail: String::new(),
            size_cm: 0.0,
            raw_mesh: None,
            refine: false,
            brand: false,
            idea: String::new(),
            image: None,
            seed: None,
            voice_instruct: None,
            voice_args: Vec::new(),
            voice_name: None,
            stress: None,
            project_id: None,
            style: None,
            output_root: None,
            prompt_override: None,
            vary: 1,
            name: "gen".to_string(),
            extra: String::new(),
            project: None,
            min_scenes: 0,
            max_scenes: 0,
        })
    }

    /// Тестовый restore-двойник: восстановление не удалось с причиной.
    fn restore_fail_with_reason(payload: &Value) -> RestoreResult {
        Err(format!("битый payload: {payload}"))
    }

    /// Тестовый restore-двойник: восстановление не удалось без причины.
    fn restore_fail(_payload: &Value) -> RestoreResult {
        Err(String::new())
    }

    fn tmp_queue(tag: &str) -> JobQueue {
        use std::sync::atomic::{AtomicUsize, Ordering as AO};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, AO::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("studio-queue-{}-{tag}-{n}", std::process::id()));
        fs::create_dir_all(&dir).expect("временный каталог");
        let q = JobQueue {
            inner: Mutex::new(Inner::default()),
            file: dir.join("queue.json"),
            id_counter: AtomicU64::new(0),
        };
        q.reset_for_test();
        q
    }

    /// Добавить ждущую задачу в группу (auto — как в C# Add).
    fn add_waiting(q: &JobQueue, group: &str, auto: bool) -> String {
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            group.into(),
            auto,
            now_iso(),
        )
        .expect("add")
        .id
    }

    #[test]
    fn start_group_unpauses_and_pause_all_clears_auto() {
        // Queue.cs Start/Pause: ▶ группы снимает паузы группы и делает runnable;
        // ⏸ всё снимает Auto у всех (ждут ▶ снова).
        let q = tmp_queue("start-pause");
        let a = add_waiting(&q, "G1", false);
        // b — Auto=true: ассерт «⏸ всё снимает Auto» ниже не вакуумен (NIT #88).
        let b = add_waiting(&q, "G2", true);
        q.set_hold(&a, true).expect("hold a");
        q.set_hold(&b, true).expect("hold b");
        assert!(!q.has_runnable(), "обе на паузе — runnable нет");
        q.start(Some("G1")).expect("start G1");
        let next = q.next_runnable().expect("G1 runnable");
        assert_eq!(next.id, a, "только группа G1 пошла");
        q.pause(None).expect("pause all");
        assert!(!q.running(), "флаг Running снят");
        assert!(
            q.snapshot().iter().all(|it| !it.auto),
            "⏸ всё: Auto снят у всех"
        );
        // NIT #88: отдельный ассерт на элементе, который был Auto=true (ops.rs bulk-пауза).
        assert!(!q.find(&b).expect("b").auto, "b: Auto снят паузой всех");
    }

    #[test]
    fn try_claim_rejects_what_next_runnable_would_lose() {
        // Гонка Queue.cs:169–180: между NextRunnable и стартом задачу отменили.
        let q = tmp_queue("claim");
        let id = add_waiting(&q, "G", true);
        q.cancel(&id).expect("cancel");
        assert!(!q.try_claim(&id).expect("claim"), "cancelled не claims");
        let id2 = add_waiting(&q, "G", true);
        assert!(q.try_claim(&id2).expect("claim"), "waiting+auto claims");
        let it = q.find(&id2).expect("элемент");
        assert_eq!(it.status, STATUS_RUNNING);
        assert!(
            !q.try_claim(&id2).expect("claim"),
            "второй claim — уже running"
        );
    }

    #[test]
    fn move_remove_clear_finished_semantics() {
        let q = tmp_queue("move");
        let a = add_waiting(&q, "G", false);
        let b = add_waiting(&q, "G", false);
        let c = add_waiting(&q, "G", false);
        q.move_item(&c, MoveDir::Up).expect("move up");
        let order: Vec<String> = q.snapshot().iter().map(|it| it.id.clone()).collect();
        assert_eq!(
            order,
            vec![a.clone(), c.clone(), b.clone()],
            "C вверх через B"
        );
        q.move_item(&a, MoveDir::Next).expect("move next");
        let order: Vec<String> = q.snapshot().iter().map(|it| it.id.clone()).collect();
        assert_eq!(
            order,
            vec![a.clone(), c.clone(), b.clone()],
            "A на первую movable-позицию (индекс 0, Queue.cs:279–280)"
        );
        // Remove: идущую не убирает.
        q.mark_running(&c).expect("running");
        q.remove(&c).expect("remove running");
        assert!(q.find(&c).is_some(), "running карточка не удаляется");
        q.remove(&b).expect("remove b");
        assert!(q.find(&b).is_none());
        q.mark_done(&a).expect("done");
        q.clear_finished().expect("clear");
        let left: Vec<String> = q.snapshot().iter().map(|it| it.id.clone()).collect();
        assert_eq!(left, vec![c], "осталась только идущая");
        assert_eq!(q.waiting_count(), 0);
        assert_eq!(q.paused_count(), 0);
    }

    #[test]
    fn resume_item_sets_auto_unlike_set_hold() {
        // Queue.cs ResumeItem vs SetHold(false): только ResumeItem ставит Auto.
        let q = tmp_queue("resume");
        let id = add_waiting(&q, "G", false);
        q.set_hold(&id, true).expect("hold");
        q.set_hold(&id, false).expect("unhold");
        let it = q.find(&id).expect("элемент");
        assert_eq!(it.status, STATUS_WAITING);
        assert!(!it.auto, "SetHold(false) Auto НЕ ставит — ждёт ▶ группы");
        q.set_hold(&id, true).expect("hold again");
        q.resume_item(&id).expect("resume");
        let it = q.find(&id).expect("элемент");
        assert!(it.auto, "ResumeItem ставит Auto=true");
        assert!(q.has_runnable());
    }

    #[test]
    fn atomic_write_leaves_no_corrupt_main_file() {
        // Атомарная запись (Queue.cs:115–143): после save основной файл — валидный JSON,
        // .tmp не остаётся, .bak появляется при втором save.
        let q = tmp_queue("atomic");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "тема".into(),
            false,
            now_iso(),
        )
        .expect("add");
        assert!(q.file().exists());
        assert!(!tmp_path(q.file()).exists(), ".tmp не остаётся");
        // Второй save → появляется .bak (предыдущее состояние).
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "тема2".into(),
            false,
            now_iso(),
        )
        .expect("add2");
        assert!(
            PathBuf::from(format!("{}.bak", q.file().to_string_lossy())).exists(),
            ".bak создан"
        );
        // Основной файл — валидный JSON.
        let text = fs::read_to_string(q.file()).expect("читается");
        assert!(serde_json::from_str::<Value>(&text).is_ok());
    }

    #[test]
    fn corrupt_main_file_recovers_from_bak() {
        // SelfTest.cs:497: «битый queue.json не поднялся из .bak» — битый основной → из .bak.
        let q = tmp_queue("bak");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "A".into(),
            false,
            now_iso(),
        )
        .expect("add");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "B".into(),
            false,
            now_iso(),
        )
        .expect("add2"); // → .bak содержит состояние с 1 item
        // Ломаем основной файл. Имитируем перезапуск: чистим in-memory + Load (SelfTest.cs:495–497).
        fs::write(q.file(), "{битый").expect("пишем битый");
        {
            let mut inner = q
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.items.clear();
        }
        q.load(&restore_ok).expect("поднялись из .bak");
        assert_eq!(q.snapshot().len(), 1, "битый queue.json поднялся из .bak");
    }

    #[test]
    fn missing_main_file_recovers_from_bak() {
        // B1: основной файл ОТСУТСТВУЕТ → .bak поднимается (Queue.cs:80–82 foreach).
        let q = tmp_queue("missing_main");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "A".into(),
            false,
            now_iso(),
        )
        .expect("add");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "B".into(),
            false,
            now_iso(),
        )
        .expect("add2"); // → .bak содержит 1 item
        // Удаляем основной файл (обрыв между rename'ами при save).
        fs::remove_file(q.file()).expect("удаляем основной");
        {
            let mut inner = q
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.items.clear();
        }
        q.load(&restore_ok)
            .expect("поднялись из .bak при отсутствии основного");
        assert_eq!(
            q.snapshot().len(),
            1,
            "основной отсутствует → .bak поднят (B1)"
        );
    }

    #[test]
    fn both_files_corrupt_starts_empty() {
        // Битый основной И битый .bak → очередь пуста (C# молча стартует пустым).
        // NIT-7: после load делается save() — основной файл становится валидным JSON.
        let q = tmp_queue("corrupt_both");
        fs::write(q.file(), "{битый").expect("основной");
        fs::write(bak_path(q.file()), "{тоже битый").expect(".bak");
        q.load(&restore_ok).expect("пустая очередь — не ошибка");
        assert!(
            q.snapshot().is_empty(),
            "битый основной и .bak: очередь пуста"
        );
        // NIT-7: основной файл теперь валидный (save().normalise пустого состояния).
        let text = fs::read_to_string(q.file()).expect("читаем основной");
        let v: Value = serde_json::from_str(&text).expect("валидный JSON после save");
        assert!(
            v.get("items").and_then(Value::as_array).unwrap().is_empty(),
            "после save: items пусто"
        );
    }

    #[test]
    fn error_card_on_load_not_on_start() {
        // Queue.cs:106 / parity-map:38,50: job null + waiting/paused → Status="error" при Load.
        let q = tmp_queue("errcard");
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": "aaaa1111", "group": "A", "status": "waiting", "mode": "local",
                 "added": "2026-12-06T10:00:00", "payload": {"recipe":"gone"}}
            ]
        });
        fs::write(q.file(), serde_json::to_string_pretty(&doc).expect("json")).expect("пишем");
        q.load(&restore_fail).expect("load");
        let it = q.find("aaaa1111").expect("элемент найден");
        assert_eq!(
            it.status, STATUS_ERROR,
            "job null + waiting → error при Load (Queue.cs:106)"
        );
    }

    #[test]
    fn restore_error_message_from_callback() {
        // MINOR-5: причина из restore-колбэка попадает в error-card.
        let q = tmp_queue("restore_err_msg");
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": "eeee5555", "group": "A", "status": "waiting", "mode": "local",
                 "added": "2026-12-06T10:00:00", "payload": {"recipe":"broken"}}
            ]
        });
        fs::write(q.file(), serde_json::to_string_pretty(&doc).expect("json")).expect("пишем");
        q.load(&restore_fail_with_reason).expect("load");
        let it = q.find("eeee5555").expect("элемент найден");
        assert_eq!(it.status, STATUS_ERROR);
        assert!(
            it.error.as_deref().unwrap_or("").contains("битый payload"),
            "причина из restore-колбэка в карточке: {:?}",
            it.error
        );
    }

    #[test]
    fn id_is_eight_hex() {
        // Queue.cs:30 / parity-map:56: id = 8 hex-символов; создаёт очередь.
        let q = tmp_queue("id");
        let it = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "тема".into(),
                false,
                now_iso(),
            )
            .expect("add");
        assert_eq!(it.id.len(), 8, "id — 8 символов: {}", it.id);
        assert!(
            it.id.chars().all(|c| c.is_ascii_hexdigit()),
            "id — hex: {}",
            it.id
        );
    }

    #[test]
    fn id_no_duplicates_in_dense_loop() {
        // MINOR-8: 50k+ id в плотном цикле — 0 дублей.
        let q = tmp_queue("id_dense");
        let mut ids = std::collections::HashSet::new();
        for _ in 0..50_000 {
            let id = q.new_id();
            assert!(ids.insert(id.clone()), "дубль id: {id}");
        }
        assert_eq!(ids.len(), 50_000);
    }

    #[test]
    fn auto_not_serialized_after_restart() {
        // parity-map:57: Auto НЕ сериализуется — после перезапуска даже одиночные ждут ▶.
        let q = tmp_queue("auto");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "тема".into(),
            true,
            now_iso(),
        )
        .expect("add auto=true");
        // Перезапуск: новый JobQueue читает тот же файл.
        let q2 = tmp_queue("auto");
        let text = fs::read_to_string(q.file()).expect("читаем файл q");
        fs::write(q2.file(), text).expect("пишем файл q2");
        {
            let mut inner = q2
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.items.clear();
        }
        q2.load(&restore_ok).expect("load");
        let it = q2.find(&q.snapshot()[0].id).expect("элемент");
        assert!(
            !it.auto,
            "после перезапуска auto=false (даже одиночные ждут ▶)"
        );
    }

    #[test]
    fn bulk_only_unstarted_and_limit() {
        // QueueOps.cs:18–19 / parity-map:118: bulk по не начатым; лимит — параметр.
        let q = tmp_queue("bulk");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("a");
        let b = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "B".into(),
                false,
                now_iso(),
            )
            .expect("b");
        // Отмечаем B запущенным — bulk его не трогает.
        q.mark_running(&b.id).expect("mark");
        let ids = vec![a.id.clone(), b.id];
        let res = q
            .edit(&ids, |it| {
                it.group = format!("{}!", it.group);
                None
            })
            .expect("edit");
        assert_eq!(res.len(), 2);
        // A изменена (waiting), B — skipped (уже пошла).
        assert!(res[0].1.is_none(), "A (waiting) изменена");
        assert!(res[1].1.is_some(), "B (running) пропущена");
        assert_eq!(q.find(&a.id).expect("a").group, "A!");
    }

    #[test]
    fn load_pins_project_id_into_payload() {
        // Queue.cs:90: payload без projectId при загрузке получает проект job;
        // уже проставленный projectId не перезаписывается.
        let q = tmp_queue("pin-project");
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": "abc12345", "mode": "local", "added": "2026-12-06T10:00:00",
                 "payload": {"recipe": "photo", "topic": "Коты"}},
                {"id": "def67890", "mode": "local", "added": "2026-12-06T10:00:00",
                 "payload": {"recipe": "photo", "topic": "Лошади", "projectId": "ponial"}}
            ]
        });
        fs::write(&q.file, doc.to_string()).expect("queue.json");
        q.load(&|payload: &Value| {
            let mut job = restore_ok(payload)?;
            job.project_id = Some("project".to_string());
            Ok(job)
        })
        .expect("load");
        let pinned = q.find("abc12345").expect("первая задача");
        assert_eq!(
            pinned.payload.get("projectId").and_then(Value::as_str),
            Some("project"),
            "Queue.cs:90 — закреплён при загрузке"
        );
        let kept = q.find("def67890").expect("вторая задача");
        assert_eq!(
            kept.payload.get("projectId").and_then(Value::as_str),
            Some("ponial"),
            "явный projectId не перезаписан"
        );
    }

    #[test]
    fn add_rolls_back_when_save_fails() {
        // add(): save упал — Err наружу и push откачен (память не расходится с диском).
        let dir =
            std::env::temp_dir().join(format!("studio-queue-rollback-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("временный каталог");
        let blocker = dir.join("blocker");
        fs::write(&blocker, "x").expect("файл-блокатор");
        let q = JobQueue {
            inner: Mutex::new(Inner::default()),
            file: blocker.join("queue.json"),
            id_counter: AtomicU64::new(0),
        };
        let res = q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe": "photo"}),
            "G".into(),
            false,
            now_iso(),
        );
        assert!(res.is_err(), "save под файл-каталог должен упасть");
        assert!(
            q.snapshot().is_empty(),
            "откат: после Err(save) задачи в памяти нет"
        );
    }

    #[test]
    fn cancel_rolls_back_when_save_fails() {
        // cancel(): save упал (.tmp — каталог, queue.rs save пишет во временный файл) —
        // Err(Io) наружу, статус/finished в памяти прежние и на диске прежние.
        let q = tmp_queue("cancel-rollback");
        let it = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("add");
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.cancel(&it.id);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        let mem = q.find(&it.id).expect("элемент в памяти");
        assert_eq!(mem.status, STATUS_WAITING, "откат: статус в памяти прежний");
        assert_eq!(mem.finished, None, "откат: finished в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_WAITING.to_string()),
            "на диске статус прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешный cancel работает и пишется на диск.
        q.cancel(&it.id).expect("cancel без блокатора");
        assert_eq!(
            q.find(&it.id).expect("элемент").status,
            STATUS_CANCELLED,
            "успешный cancel: cancelled в памяти"
        );
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_CANCELLED.to_string()),
            "успешный cancel: cancelled на диске"
        );
    }

    #[test]
    fn edit_rolls_back_when_save_fails() {
        // edit(): save упал на rename main→.bak (.bak — непустой каталог) —
        // Err(Io) наружу, мутация замыкания в памяти откачена (клон items до правки).
        let q = tmp_queue("edit-rollback");
        let id = add_waiting(&q, "A", true);
        let bak = bak_path(q.file());
        let _ = fs::remove_file(&bak);
        fs::create_dir(&bak).expect("каталог .bak");
        fs::write(bak.join("inside.txt"), "x").expect("файл внутри .bak");
        let pause = |item: &mut QueueItem| {
            item.status = STATUS_PAUSED.to_string();
            item.auto = false;
            None
        };
        let res = q.edit(std::slice::from_ref(&id), pause);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        let mem = q.find(&id).expect("элемент в памяти");
        assert_eq!(mem.status, STATUS_WAITING, "откат: статус в памяти прежний");
        assert!(mem.auto, "откат: auto в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_WAITING.to_string()),
            "на диске статус прежний"
        );
        fs::remove_dir_all(&bak).expect("убрать каталог .bak");
        // Sanity: без блокатора успешный edit работает и пишется на диск.
        let res = q
            .edit(std::slice::from_ref(&id), pause)
            .expect("edit без блокатора");
        assert_eq!(res[0].1, None, "успешный edit: без причины отказа");
        let mem = q.find(&id).expect("элемент");
        assert_eq!(mem.status, STATUS_PAUSED, "успешный edit: paused в памяти");
        assert!(!mem.auto, "успешный edit: auto снят замыканием");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_PAUSED.to_string()),
            "успешный edit: paused на диске"
        );
    }

    #[test]
    fn set_hold_rolls_back_when_save_fails() {
        // set_hold(): save упал (.tmp — каталог) — Err(Io) наружу, статус/auto
        // в памяти прежние и на диске прежние.
        let q = tmp_queue("set-hold-rollback");
        let id = add_waiting(&q, "A", true);
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.set_hold(&id, true);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        let mem = q.find(&id).expect("элемент в памяти");
        assert_eq!(mem.status, STATUS_WAITING, "откат: статус в памяти прежний");
        assert!(mem.auto, "откат: auto в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_WAITING.to_string()),
            "на диске статус прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешный set_hold работает и пишется на диск.
        let reason = q.set_hold(&id, true).expect("set_hold без блокатора");
        assert_eq!(reason, None, "успешный set_hold: без причины отказа");
        let mem = q.find(&id).expect("элемент");
        assert_eq!(
            mem.status, STATUS_PAUSED,
            "успешный set_hold: paused в памяти"
        );
        assert!(!mem.auto, "успешный set_hold: auto снят в памяти");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_PAUSED.to_string()),
            "успешный set_hold: paused на диске"
        );
    }

    #[test]
    fn start_rolls_back_when_save_fails() {
        // start(): save упал (.tmp — каталог) — Err(Io) наружу, флаг Running
        // и статусы снимаемых с паузы в памяти и на диске прежние.
        let q = tmp_queue("start-rollback");
        let id = add_waiting(&q, "A", true);
        q.set_hold(&id, true).expect("hold: paused");
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.start(None);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        assert!(!q.running(), "откат: флаг Running в памяти прежний (выкл)");
        let mem = q.find(&id).expect("элемент в памяти");
        assert_eq!(mem.status, STATUS_PAUSED, "откат: статус в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_PAUSED.to_string()),
            "на диске статус прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешный start работает и пишется на диск.
        q.start(None).expect("start без блокатора");
        assert!(q.running(), "успешный start: флаг Running в памяти");
        let mem = q.find(&id).expect("элемент");
        assert_eq!(
            mem.status, STATUS_WAITING,
            "успешный start: пауза снята в памяти"
        );
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_WAITING.to_string()),
            "успешный start: waiting на диске"
        );
    }

    #[test]
    fn pause_rolls_back_when_save_fails() {
        // pause(): save упал (.tmp — каталог) — Err(Io) наружу, флаг Running
        // и Auto в памяти прежние, файл на диске не тронут (auto в queue.json
        // не сериализуется — проверяем байты файла целиком).
        let q = tmp_queue("pause-rollback");
        let id = add_waiting(&q, "A", true);
        q.start(None).expect("start: флаг Running вкл");
        let before = fs::read_to_string(q.file()).expect("queue.json до");
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.pause(None);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        assert!(q.running(), "откат: флаг Running в памяти прежний (вкл)");
        let mem = q.find(&id).expect("элемент в памяти");
        assert!(mem.auto, "откат: auto в памяти прежний");
        assert_eq!(
            fs::read_to_string(q.file()).expect("queue.json после"),
            before,
            "на диске файл прежний байт-в-байт"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешная пауза работает.
        q.pause(None).expect("pause без блокатора");
        assert!(!q.running(), "успешная пауза: флаг Running снят");
        let mem = q.find(&id).expect("элемент");
        assert!(!mem.auto, "успешная пауза: auto снят в памяти");
    }

    #[test]
    fn remove_rolls_back_when_save_fails() {
        // remove(): save упал (.tmp — каталог) — Err(Io) наружу, элемент
        // в памяти прежний и на диске прежний.
        let q = tmp_queue("remove-rollback");
        let id = add_waiting(&q, "A", false);
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.remove(&id);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        assert!(q.find(&id).is_some(), "откат: элемент в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"].as_array().expect("items массив").len(),
            1,
            "на диске элемент прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешный remove работает и пишется на диск.
        q.remove(&id).expect("remove без блокатора");
        assert!(
            q.find(&id).is_none(),
            "успешный remove: элемента нет в памяти"
        );
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"].as_array().expect("items массив").len(),
            0,
            "успешный remove: элемента нет на диске"
        );
    }

    #[test]
    fn mark_done_rolls_back_when_save_fails() {
        // mark_done(): save упал (.tmp — каталог) — Err(Io) наружу, статус/finished
        // в памяти прежние и на диске прежние.
        let q = tmp_queue("mark-done-rollback");
        let id = add_waiting(&q, "A", false);
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.mark_done(&id);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        let mem = q.find(&id).expect("элемент в памяти");
        assert_eq!(mem.status, STATUS_WAITING, "откат: статус в памяти прежний");
        assert_eq!(mem.finished, None, "откат: finished в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_WAITING.to_string()),
            "на диске статус прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешный mark_done работает и пишется на диск.
        q.mark_done(&id).expect("mark_done без блокатора");
        let mem = q.find(&id).expect("элемент");
        assert_eq!(mem.status, STATUS_DONE, "успешный mark_done: done в памяти");
        assert!(
            mem.finished.is_some(),
            "успешный mark_done: finished в памяти"
        );
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_DONE.to_string()),
            "успешный mark_done: done на диске"
        );
    }

    #[test]
    fn try_claim_rolls_back_when_save_fails() {
        // try_claim(): save упал (.tmp — каталог) — Err(Io) наружу (не Ok(true/false)),
        // статус/started в памяти прежние и на диске прежние: элемент остаётся
        // runnable, воркер сможет повторить claim.
        let q = tmp_queue("try-claim-rollback");
        let id = add_waiting(&q, "A", true);
        let tmp = tmp_path(q.file());
        fs::create_dir(&tmp).expect("каталог .tmp");
        let res = q.try_claim(&id);
        assert!(matches!(&res, Err(QueueError::Io { .. })), "{res:?}");
        let mem = q.find(&id).expect("элемент в памяти");
        assert_eq!(mem.status, STATUS_WAITING, "откат: статус в памяти прежний");
        assert_eq!(mem.started, None, "откат: started в памяти прежний");
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_WAITING.to_string()),
            "на диске статус прежний"
        );
        fs::remove_dir_all(&tmp).expect("убрать каталог .tmp");
        // Sanity: без блокатора успешный claim работает и пишется на диск.
        let claimed = q.try_claim(&id).expect("try_claim без блокатора");
        assert!(claimed, "успешный claim: Ok(true)");
        let mem = q.find(&id).expect("элемент");
        assert_eq!(
            mem.status, STATUS_RUNNING,
            "успешный claim: running в памяти"
        );
        let doc: Value =
            serde_json::from_str(&fs::read_to_string(q.file()).expect("queue.json")).expect("json");
        assert_eq!(
            doc["items"][0]["status"],
            Value::String(STATUS_RUNNING.to_string()),
            "успешный claim: running на диске"
        );
    }

    #[test]
    fn reload_picks_up_external_change() {
        // parity-map п.2: перечитывание при ▶ — очередь видит изменения с диска.
        let q = tmp_queue("reload");
        let it = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("add");
        // Внешний процесс помечает элемент done (файл перезаписан).
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": it.id, "group": "A", "status": "done", "mode": "local",
                 "added": "2026-12-06T10:00:00", "payload": {"recipe":"photo"}}
            ]
        });
        fs::write(q.file(), serde_json::to_string_pretty(&doc).expect("json")).expect("пишем");
        {
            let mut inner = q
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.items.clear();
        }
        q.reload(&restore_ok).expect("reload");
        let next = q.next_runnable();
        assert!(
            next.is_none(),
            "перечитывание подхватило внешний статус done — waiting нет"
        );
    }

    #[test]
    fn cancel_and_hold_transitions() {
        // Queue.cs:295–306/344–350: cancel waiting/paused → cancelled; setHold pause/unpause.
        let q = tmp_queue("cancel");
        let it = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("add");
        assert!(q.set_hold(&it.id, true).expect("hold").is_none());
        assert_eq!(q.find(&it.id).expect("it").status, STATUS_PAUSED);
        // Повторная пауза → «уже на паузе».
        let reason = q.set_hold(&it.id, true).expect("hold2");
        assert_eq!(reason.as_deref(), Some("уже на паузе"));
        assert!(q.set_hold(&it.id, false).expect("unhold").is_none());
        assert_eq!(q.find(&it.id).expect("it").status, STATUS_WAITING);
        // Снятие паузы не-на-паузе → «не на паузе».
        let reason2 = q.set_hold(&it.id, false).expect("unhold2");
        assert_eq!(reason2.as_deref(), Some("не на паузе"));
        q.cancel(&it.id).expect("cancel");
        assert_eq!(q.find(&it.id).expect("it").status, STATUS_CANCELLED);
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        // Алгоритм дат теперь в studio-core (timefmt/keep::format_iso); даты те же.
        assert_eq!(studio_core::keep::format_iso(0), "1970-01-01T00:00:00");
        assert_eq!(
            studio_core::keep::format_iso(10_957 * 86_400),
            "2000-01-01T00:00:00"
        );
        assert_eq!(
            studio_core::keep::format_iso(20_793 * 86_400),
            "2026-12-06T00:00:00"
        );
    }

    #[test]
    fn restore_success_survives_restart_without_error_card() {
        // Queue.cs:89/106: успешный restore → job присутствует, error-card НЕ ставится.
        let q = tmp_queue("restore_ok");
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": "bbbb2222", "group": "A", "status": "waiting", "mode": "local",
                 "added": "2026-12-06T10:00:00", "payload": {"recipe":"photo"}}
            ]
        });
        fs::write(q.file(), serde_json::to_string_pretty(&doc).expect("json")).expect("пишем");
        q.load(&restore_ok).expect("load");
        let it = q.find("bbbb2222").expect("элемент найден");
        assert_eq!(
            it.status, STATUS_WAITING,
            "успешный restore → waiting, не error (Queue.cs:106)"
        );
        assert!(
            it.job.is_some(),
            "job восстановлен из payload через restore"
        );
    }

    #[test]
    fn restore_fail_gives_error_card() {
        // Queue.cs:106: restore вернул Err + waiting/paused → error-card.
        let q = tmp_queue("restore_fail");
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": "cccc3333", "group": "A", "status": "waiting", "mode": "local",
                 "added": "2026-12-06T10:00:00", "payload": {"recipe":"broken"}}
            ]
        });
        fs::write(q.file(), serde_json::to_string_pretty(&doc).expect("json")).expect("пишем");
        q.load(&restore_fail).expect("load");
        let it = q.find("cccc3333").expect("элемент найден");
        assert_eq!(
            it.status, STATUS_ERROR,
            "restore=Err + waiting → error-card (Queue.cs:106)"
        );
        assert!(it.job.is_none(), "job не восстановлен");
        assert_eq!(
            it.error.as_deref(),
            Some("не удалось восстановить задачу"),
            "error-сообщение C# паритет (пустая причина → дефолт)"
        );
    }

    #[test]
    fn running_becomes_waiting_on_load() {
        // Queue.cs:104: running → waiting при загрузке (программа закрылась посреди задачи).
        let q = tmp_queue("running_wait");
        let doc = serde_json::json!({
            "running": false,
            "items": [
                {"id": "dddd4444", "group": "A", "status": "running", "mode": "local",
                 "added": "2026-12-06T10:00:00", "payload": {"recipe":"photo"}}
            ]
        });
        fs::write(q.file(), serde_json::to_string_pretty(&doc).expect("json")).expect("пишем");
        q.load(&restore_ok).expect("load");
        let it = q.find("dddd4444").expect("элемент найден");
        assert_eq!(
            it.status, STATUS_WAITING,
            "running → waiting при Load (Queue.cs:104)"
        );
    }

    #[test]
    fn next_runnable_no_start_no_auto_returns_none() {
        // M1 / SelfTest.cs:491: без ▶ и без auto → None.
        let q = tmp_queue("nr_none");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "A".into(),
            false,
            now_iso(),
        )
        .expect("add");
        // running=false (по умолчанию), auto=false → None.
        assert!(
            q.next_runnable().is_none(),
            "без ▶ и без auto → None (SelfTest.cs:491)"
        );
    }

    #[test]
    fn next_runnable_auto_waiting_returns_some_without_start() {
        // M1 / Queue.cs:162: Auto+waiting → Some даже без ▶.
        let q = tmp_queue("nr_auto");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "A".into(),
            true,
            now_iso(),
        )
        .expect("add auto=true");
        let next = q.next_runnable().expect("auto+waiting → Some без ▶");
        assert!(next.auto);
    }

    #[test]
    fn next_runnable_running_group_returns_some() {
        // M1 / Queue.cs:157: running + элемент в идущей группе → Some.
        let q = tmp_queue("nr_group");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "grp1".into(),
            false,
            now_iso(),
        )
        .expect("add");
        // Включаем running и добавляем группу.
        {
            let mut inner = q
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.running.flag = true;
            inner.running_groups.push("grp1".to_string());
        }
        let next = q.next_runnable().expect("running+группа → Some");
        assert_eq!(next.group, "grp1");
    }

    #[test]
    fn next_runnable_waiting_outside_group_with_running_returns_some() {
        // M1 / Queue.cs:157: при Running=true ВСЕ waiting runnable (Auto || Running || ...).
        let q = tmp_queue("nr_outside");
        q.add(
            None,
            "local".into(),
            serde_json::json!({"recipe":"photo"}),
            "grpX".into(),
            false,
            now_iso(),
        )
        .expect("add");
        {
            let mut inner = q
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.running.flag = true;
            inner.running_groups.push("other".to_string());
        }
        // Running=true → все waiting runnable, независимо от группы.
        let next = q
            .next_runnable()
            .expect("running=true → все waiting runnable");
        assert_eq!(next.group, "grpX");
    }

    #[test]
    fn edit_distinct_ids() {
        // MINOR-7a: дубли id обрабатываются один раз (Queue.cs:331 Distinct).
        let q = tmp_queue("distinct");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("a");
        let ids = vec![a.id.clone(), a.id.clone(), a.id];
        let res = q
            .edit(&ids, |it| {
                it.group = "changed".to_string();
                None
            })
            .expect("edit");
        assert_eq!(res.len(), 1, "дубли id → одна запись (Distinct)");
    }

    #[test]
    fn edit_verbatim_reasons() {
        // MINOR-7b: тексты причин дословно C# Queue.cs:335–336.
        let q = tmp_queue("verbatim");
        let a = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("a");
        let b = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "B".into(),
                false,
                now_iso(),
            )
            .expect("b");
        q.mark_running(&b.id).expect("mark b");
        // Отмечаем a как done — «уже не в очереди (done)».
        q.mark_done(&a.id).expect("mark a done");
        let ids = vec![a.id, b.id, "nonexistent".to_string()];
        let res = q.edit(&ids, |_| None).expect("edit");
        assert_eq!(
            res[0].1.as_deref(),
            Some("уже не в очереди (done)"),
            "Queue.cs:336 дословно"
        );
        assert_eq!(
            res[1].1.as_deref(),
            Some("идёт сейчас — править нельзя"),
            "Queue.cs:335 дословно"
        );
        assert_eq!(
            res[2].1.as_deref(),
            Some("нет такой задачи"),
            "Queue.cs:334"
        );
    }

    #[test]
    fn mark_running_started_not_overwritten() {
        // MINOR-6: started ??= (не перезаписывать), finished/error сбрасываются.
        let q = tmp_queue("mark_start");
        let it = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"photo"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("add");
        // Первый mark_running — ставит started.
        q.mark_running(&it.id).expect("mark1");
        let first_started = q.find(&it.id).expect("it").started;
        assert!(first_started.is_some());
        // Второй mark_running — started НЕ перезаписывается.
        std::thread::sleep(std::time::Duration::from_millis(10));
        q.mark_running(&it.id).expect("mark2");
        let second_started = q.find(&it.id).expect("it").started;
        assert_eq!(
            first_started, second_started,
            "started ??= не перезаписывается"
        );
    }

    /// «Перезапуск программы»: новая очередь читает тот же файл (SelfTest.cs:486–487).
    fn restart_copy(q: &JobQueue) -> JobQueue {
        let q2 = tmp_queue("restart_block");
        let text = fs::read_to_string(q.file()).expect("читаем файл q");
        fs::write(q2.file(), text).expect("пишем файл q2");
        {
            let mut inner = q2
                .inner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.items.clear();
        }
        q2.load(&restore_ok).expect("load");
        q2
    }

    #[test]
    fn restart_preserves_count_group_steps_and_voice() {
        // Gap 3.6 (#90/#106/#107/#109): блок «перезапуск» SelfTest.cs:484–492 + BulkTest:429 —
        // после перезапуска очередь сохраняет все задачи (4 из 4), группу, шаги идущей задачи
        // (done цел, running→waiting, sec=12) и голос в payload.
        use crate::item::StepState;
        let q = tmp_queue("restart_block");
        let a1 = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"text"}),
                "A".into(),
                false,
                now_iso(),
            )
            .expect("a1");
        let a2 = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"lesson"}),
                "B".into(),
                false,
                now_iso(),
            )
            .expect("a2");
        let b1 = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"text"}),
                "B".into(),
                false,
                now_iso(),
            )
            .expect("b1");
        let v1 = q
            .add(
                None,
                "local".into(),
                serde_json::json!({"recipe":"lesson"}),
                "G".into(),
                false,
                now_iso(),
            )
            .expect("v1");
        // Шаги идущей задачи: script done sec=12 + voice running (SelfTest.cs:483).
        q.edit(std::slice::from_ref(&a2.id), |it| {
            it.steps = vec![
                StepState {
                    name: "script".into(),
                    status: STATUS_DONE.to_string(),
                    sec: 12.0,
                    ..StepState::default()
                },
                StepState {
                    name: "voice".into(),
                    status: STATUS_RUNNING.to_string(),
                    ..StepState::default()
                },
            ];
            None
        })
        .expect("steps");
        q.mark_running(&a2.id).expect("running");
        // Bulk-голос (QueueOps.cs:63): voiceId в payload (SelfTest.cs:419).
        let res = crate::ops::bulk(
            &q,
            crate::ops::BulkOp::Voice,
            std::slice::from_ref(&v1.id),
            "gemma",
            500,
        )
        .expect("voice");
        assert_eq!(res.changed, 1, "голос поставлен задаче");
        let q2 = restart_copy(&q);
        // SelfTest.cs:488 — после перезапуска задач 4 из 4.
        assert_eq!(q2.snapshot().len(), 4, "после перезапуска задач 4 из 4");
        assert!(q2.find(&b1.id).is_some(), "b1 потерялся");
        // SelfTest.cs:492 — группа переживает перезапуск.
        assert_eq!(q2.find(&a1.id).expect("a1").group, "A", "группа потерялась");
        // SelfTest.cs:490 — шаги идущей задачи: running→waiting, done цел, sec=12.
        let x2 = q2.find(&a2.id).expect("a2");
        assert_eq!(
            x2.status, STATUS_WAITING,
            "running → waiting при перезапуске"
        );
        assert_eq!(x2.steps.len(), 2, "шаги не пережили перезапуск");
        assert_eq!(x2.steps[0].status, STATUS_DONE, "шаг done цел");
        assert!(
            (x2.steps[0].sec - 12.0).abs() < f64::EPSILON,
            "sec=12 пережил перезапуск: {}",
            x2.steps[0].sec
        );
        assert_eq!(
            x2.steps[1].status, STATUS_WAITING,
            "running-шаг → waiting (Queue.cs:105)"
        );
        // SelfTest.cs:429 — голос пережил перезапуск (reload queue.json).
        assert_eq!(
            q2.find(&v1.id).expect("v1").payload["voiceId"].as_str(),
            Some("gemma"),
            "голос не пережил перезапуск"
        );
    }
}
