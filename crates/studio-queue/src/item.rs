//! Элемент очереди — `QueueItem`/`StepState` (Queue.cs:5–53): что, о чём, на каком шаге.
//!
//! Формат queue.json — паритет с C# (camelCase-ключи; `added`/`started`/`finished` — строки
//! формата «s» ISO 8601). `Auto` НЕ сериализуется (Queue.cs:38–39; parity-map:57): после
//! перезапуска даже одиночные ждут ▶.

use std::path::PathBuf;

use serde_json::Value;

/// Статус элемента очереди (Queue.cs:36–37): waiting | running | paused | done | error | cancelled.
pub const STATUS_WAITING: &str = "waiting";
pub const STATUS_RUNNING: &str = "running";
pub const STATUS_PAUSED: &str = "paused";
pub const STATUS_DONE: &str = "done";
pub const STATUS_ERROR: &str = "error";
pub const STATUS_CANCELLED: &str = "cancelled";

/// Один шаг многошаговой задачи (Queue.cs:5–25 `StepState`): имя, подпись, статус, деталь, файл.
///
/// NIT-8: derive `Serialize`/`Deserialize` убран — используются ручные `to_json`/`from_json`;
/// случайное использование через derive молча потеряло бы file (#[serde(skip)]).
#[derive(Debug, Clone, PartialEq)]
pub struct StepState {
    pub name: String,
    pub label: String,
    /// waiting | running | done | skipped | paused | error (Queue.cs:9–10).
    pub status: String,
    /// Подробность шага текстом: «3/24 кадров», «17 сцен» (Queue.cs:11–12).
    pub detail: String,
    /// Файл, который дал шаг (итоговый ролик у «монтажа»), — отдельно от текста.
    /// C# пишет null при отсутствии (`Queue.cs:18`); ручная сериализация через `to_json()`.
    pub file: Option<String>,
    /// Секунды шага. C# округляет до 1 знака (Queue.cs:18 `Math.Round(Sec, 1)`).
    pub sec: f64,
    pub gpu: bool,
}

impl Default for StepState {
    fn default() -> Self {
        Self {
            name: String::new(),
            label: String::new(),
            status: STATUS_WAITING.to_string(),
            detail: String::new(),
            file: None,
            sec: 0.0,
            gpu: false,
        }
    }
}

impl StepState {
    /// JSON-представление шага (Queue.cs:18 `ToJson`): file=null при None, sec округлён до 1 знака.
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "name": self.name,
            "label": self.label,
            "status": self.status,
            "detail": self.detail,
            "file": self.file,
            "sec": (self.sec * 10.0).round() / 10.0,
            "gpu": self.gpu,
        })
    }

    /// Разбор шага из JSON (Queue.cs:20–24): отсутствующие поля → дефолты C#.
    #[must_use]
    pub fn from_json(v: &Value) -> Self {
        let s = |key: &str| v.get(key).and_then(Value::as_str).map(String::from);
        Self {
            name: s("name").unwrap_or_default(),
            label: s("label").unwrap_or_default(),
            status: s("status").unwrap_or_else(|| STATUS_WAITING.to_string()),
            detail: s("detail").unwrap_or_default(),
            file: s("file"),
            sec: v.get("sec").and_then(Value::as_f64).unwrap_or(0.0),
            gpu: v.get("gpu").and_then(Value::as_bool).unwrap_or(false),
        }
    }
}

/// Одна задача в очереди окна (Queue.cs:27–53 `QueueItem`).
///
/// `auto` — стартует сама без ▶ (одиночная генерация из «Создать» / make); НЕ сохраняется
/// на диск (Queue.cs:38–39): после перезапуска всё ждёт ▶. `payload` — для «Повторить» и
/// восстановления после перезапуска (Queue.cs:33); входные файлы НЕ снапшотятся (parity-map п.2).
#[derive(Debug, Clone, PartialEq)]
pub struct QueueItem {
    /// Метаданные приёма неизменны при редактировании payload.
    pub request_id: Option<String>,
    pub request_digest: Option<String>,
    pub retry_of: Option<String>,
    /// 8 hex-символов — `Guid` "N"[..8] (Queue.cs:30; parity-map:56). Создаёт ОЧЕРЕДЬ, не `BuildJob`.
    pub id: String,
    /// Что создать — результат `BuildJob` (studio-core); при Load восстанавливается из payload.
    pub job: Option<studio_core::BuiltJob>,
    /// local | raw (Queue.cs:32).
    pub mode: String,
    /// Payload задачи — для «Повторить» и восстановления после перезапуска (Queue.cs:33).
    pub payload: Value,
    /// Группа в окне: «Ponial / 03-Threading»; у одиночных генераций — тема (Queue.cs:34–35).
    pub group: String,
    /// waiting | running | paused | done | error | cancelled (Queue.cs:36–37).
    pub status: String,
    /// Стартует сама без ▶; НЕ сериализуется (Queue.cs:38–39; parity-map:57).
    pub auto: bool,
    /// Когда добавлена (ISO «s», Queue.cs:127).
    pub added: String,
    pub started: Option<String>,
    pub finished: Option<String>,
    pub error: Option<String>,
    pub files: Vec<String>,
    /// Шаги многошаговой задачи (пусто у одиночных генераций; Queue.cs:44–45).
    pub steps: Vec<StepState>,
    /// Рабочая папка многошаговой задачи (Queue.cs:46–47).
    pub work_dir: Option<PathBuf>,
}

impl QueueItem {
    /// Новый элемент: id — 8 hex (создаёт очередь, Queue.cs:30); статус waiting; auto — параметр.
    #[must_use]
    pub fn new(
        id: String,
        job: Option<studio_core::BuiltJob>,
        mode: String,
        payload: Value,
        group: String,
        auto: bool,
        added: String,
    ) -> Self {
        Self {
            request_id: None,
            request_digest: None,
            retry_of: None,
            id,
            job,
            mode,
            payload,
            group,
            status: STATUS_WAITING.to_string(),
            auto,
            added,
            started: None,
            finished: None,
            error: None,
            files: Vec::new(),
            steps: Vec::new(),
            work_dir: None,
        }
    }

    /// JSON-представление для queue.json (Queue.cs:124–131): camelCase-ключи; `auto` НЕ входит.
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "requestId": self.request_id,
            "requestDigest": self.request_digest,
            "retryOf": self.retry_of,
            "id": self.id,
            "group": self.group,
            "status": self.status,
            "mode": self.mode,
            "added": self.added,
            "started": self.started,
            "finished": self.finished,
            "error": self.error,
            "files": self.files,
            "workDir": self.work_dir.as_ref().map(|p| p.to_string_lossy().to_string()),
            "steps": self.steps.iter().map(StepState::to_json).collect::<Vec<_>>(),
            "payload": self.payload,
        })
    }

    /// Разбор элемента из queue.json (Queue.cs:91–102): отсутствующие поля → дефолты C#.
    /// `id` при отсутствии генерируется через `gen_id` (Queue.cs:93: `?? Guid.NewGuid()…[..8]`).
    #[must_use]
    pub fn from_json(v: &Value, gen_id: impl Fn() -> String) -> Self {
        let s = |key: &str| v.get(key).and_then(Value::as_str).map(String::from);
        Self {
            request_id: s("requestId"),
            request_digest: s("requestDigest"),
            retry_of: s("retryOf"),
            id: s("id").unwrap_or_else(gen_id),
            job: None, // восстанавливает restore-колбэк при Load (Queue.cs:89)
            mode: s("mode").unwrap_or_else(|| "local".to_string()),
            payload: v.get("payload").cloned().unwrap_or(Value::Null),
            group: s("group").unwrap_or_default(),
            status: s("status").unwrap_or_else(|| STATUS_WAITING.to_string()),
            auto: false, // НЕ сериализуется — после перезапуска всё ждёт ▶ (parity-map:57)
            added: s("added").unwrap_or_default(),
            started: s("started"),
            finished: s("finished"),
            error: s("error"),
            files: v
                .get("files")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default(),
            steps: v
                .get("steps")
                .and_then(Value::as_array)
                .map(|a| a.iter().map(StepState::from_json).collect())
                .unwrap_or_default(),
            work_dir: s("workDir").map(PathBuf::from),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_is_not_serialized() {
        // parity-map:57 / Queue.cs:38–39: Auto НЕ сериализуется — после перезапуска всё ждёт ▶.
        let item = QueueItem::new(
            "abcd1234".to_string(),
            None,
            "local".to_string(),
            serde_json::json!({"recipe": "photo"}),
            "тема".to_string(),
            true, // auto = true
            "2026-12-06T10:00:00".to_string(),
        );
        let json = item.to_json();
        assert!(
            json.get("auto").is_none(),
            "auto не должен попадать в queue.json: {json}"
        );
        // Round-trip: auto=false после разбора (даже если в файле кто-то записал «auto»).
        let back = QueueItem::from_json(&json, || "00000000".to_string());
        assert!(
            !back.auto,
            "auto не сериализуется — после Load всегда false"
        );
    }

    #[test]
    fn json_keys_are_camel_case_parity() {
        // Формат queue.json C# (Queue.cs:124–131).
        let item = QueueItem::new(
            "abcd1234".to_string(),
            None,
            "local".to_string(),
            serde_json::json!({"recipe": "photo"}),
            "тема".to_string(),
            false,
            "2026-12-06T10:00:00".to_string(),
        );
        let json = item.to_json();
        for key in [
            "id", "group", "status", "mode", "added", "started", "finished", "error", "files",
            "workDir", "steps", "payload",
        ] {
            assert!(
                json.get(key).is_some(),
                "ключ {key} отсутствует в queue.json"
            );
        }
    }

    #[test]
    fn from_json_defaults_match_csharp() {
        // Queue.cs:93–101: mode → «local», status → «waiting», files/steps → [].
        let v = serde_json::json!({"id": "abcd1234", "payload": {"recipe": "photo"}});
        let item = QueueItem::from_json(&v, || "00000000".to_string());
        assert_eq!(item.mode, "local");
        assert_eq!(item.status, STATUS_WAITING);
        assert!(item.files.is_empty(), "нет файлов: files пусто");
        assert!(item.steps.is_empty(), "нет шагов: steps пусто");
        assert!(!item.auto);
    }

    #[test]
    fn step_state_file_null_and_sec_rounding() {
        // Queue.cs:18: file=null при None, sec = Math.Round(Sec, 1).
        let s = StepState {
            name: "voice".to_string(),
            label: "Голос".to_string(),
            status: STATUS_DONE.to_string(),
            detail: "3/24 кадров".to_string(),
            file: None,
            sec: 12.34567,
            gpu: true,
        };
        let v = s.to_json();
        assert_eq!(v["file"], Value::Null, "file=null при None (Queue.cs:18)");
        assert_eq!(v["sec"].as_f64(), Some(12.3), "sec округлён до 1 знака");

        let s2 = StepState {
            file: Some(r"D:\AI\output\x.mp4".to_string()),
            sec: 5.0,
            ..StepState::default()
        };
        let v2 = s2.to_json();
        assert_eq!(v2["file"].as_str(), Some(r"D:\AI\output\x.mp4"));
    }

    #[test]
    fn step_state_round_trip() {
        // Queue.cs:18/20–24: полное равенство после round-trip.
        let s = StepState {
            name: "voice".to_string(),
            label: "Голос".to_string(),
            status: STATUS_DONE.to_string(),
            detail: "3/24 кадров".to_string(),
            file: Some(r"D:\AI\output\x.mp4".to_string()),
            sec: 12.3,
            gpu: true,
        };
        let v = s.to_json();
        let back = StepState::from_json(&v);
        // Полное равенство: sec=12.3 round-trip точен (round(12.3*10)/10 = 12.3).
        assert_eq!(
            back, s,
            "round-trip StepState должен давать полное равенство"
        );
    }

    #[test]
    fn missing_id_generates_new() {
        // Queue.cs:93: отсутствующий id → новый Guid (не пустая строка).
        let v = serde_json::json!({"payload": {"recipe": "photo"}});
        let item = QueueItem::from_json(&v, || "deadbeef".to_string());
        assert_eq!(item.id, "deadbeef", "отсутствующий id → сгенерированный");
    }
}
