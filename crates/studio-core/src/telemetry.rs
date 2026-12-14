//! Телеметрия прогонов — порт C# `Telemetry.cs` (история `app\runs\*.json`).
//!
//! Чистые функции: классификация сбоя [`kind`] (порядок проверок — дословно
//! C#, `Telemetry.cs:14–30`), [`retryable`], построение записи [`record`]
//! (схема `Record`, Telemetry.cs:61–83) и чтение истории ([`is_run`],
//! [`no_files_note`]). Запись на диск — вызывающая сторона (I/O в core только
//! settings): воркер пишет файл сам, best-effort (`catch {}` в C# `Write`).

use serde_json::{Value, json};

/// Вид сбоя по тексту ошибки (Telemetry.cs:14–30, дословно; порядок важен:
/// disk раньше llm, oom раньше всего).
#[must_use]
pub fn kind(msg: &str) -> &'static str {
    let m = msg.to_lowercase();
    if m.contains("out of memory")
        || m.contains("allocation on device")
        || m.contains("memory allocation")
        || m.contains("не хватило памяти")
    {
        return "oom";
    }
    if m.contains("оборвал связь")
        || m.contains("websocket")
        || m.contains("connection reset")
        || m.contains("connection refused")
        || m.contains("соединение")
        || m.contains("завершился с ошибкой")
    {
        return "disconnected";
    }
    if m.contains("отверг воркфлоу")
        || m.contains("value not in list")
        || m.contains("required input is missing")
        || m.contains("return type mismatch")
        || m.contains("validation")
    {
        return "reject";
    }
    if m.contains("ошибка в comfyui") || m.contains("cuda error") || m.contains("hip error")
    {
        return "node";
    }
    if m.contains("нет места") || m.contains("disk") || m.contains("диск") {
        return "disk";
    }
    if m.contains("ollama")
        || m.contains("переписчик")
        || m.contains("claude")
        || m.contains("модель не")
    {
        return "llm";
    }
    if m.contains("ffmpeg") {
        return "ffmpeg";
    }
    if m.contains("blender") {
        return "blender";
    }
    if m.contains("timeout")
        || m.contains("timed out")
        || m.contains("время ожидания")
        || m.contains("завис")
    {
        return "timeout";
    }
    "other"
}

/// Повторить имеет смысл при внешнем сбое (Telemetry.cs:33).
#[must_use]
pub fn retryable(kind: &str) -> bool {
    matches!(kind, "oom" | "disconnected" | "timeout")
}

/// Запись — запуск, а не служебный файл: у запуска есть рецепт
/// (`*.prep.json` от Tts.PrepareAsync — не запуск).
#[must_use]
pub fn is_run(rec: &Value) -> bool {
    rec.get("recipe")
        .and_then(Value::as_str)
        .is_some_and(|recipe| !recipe.is_empty())
}

/// Что показать в «Запусках» вместо ложного «файлов 0» (Telemetry.cs:40–46).
/// Пустая строка — файлы есть.
#[must_use]
pub fn no_files_note(rec: &Value) -> &'static str {
    if rec
        .get("files")
        .and_then(Value::as_array)
        .is_some_and(|files| !files.is_empty())
    {
        return "";
    }
    let error = rec.get("error").and_then(Value::as_str).unwrap_or("");
    if !error.is_empty() {
        return "сбой — файлов нет";
    }
    match rec.get("recipe").and_then(Value::as_str) {
        Some("voice-compare" | "voice-lab") => "файлы — во вкладке «Сравнить»",
        _ => "файлов нет — результат удалён или задача снята",
    }
}

/// Слаг имени файла (Telemetry.cs:85–91): недопустимые для имени файлы →
/// `_`, обрезка до 60 символов.
#[must_use]
pub fn slug(topic: &str) -> String {
    let cleaned: String = topic
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned.chars().take(60).collect()
}

/// Вход записи телеметрии: что воркер знает про прогон (поля, которых у
/// воркера пока нет — пустые/нули честно; наполнит реальный sink).
#[derive(Debug, Clone, Default)]
pub struct TelemetryInput {
    /// Ключ рецепта (`recipe`).
    pub recipe: String,
    /// Тема задачи.
    pub topic: String,
    /// Сырая идея владельца.
    pub idea: String,
    /// Бриф переписчика (пусто, пока sink не сообщает).
    pub brief: String,
    /// Готовый промпт (пусто, пока sink не сообщает).
    pub prompt: String,
    /// Текстовые строки озвучки.
    pub voice_lines: Vec<String>,
    /// Созданные файлы (пути строками).
    pub files: Vec<String>,
    /// Длительность прогона, секунд.
    pub seconds: u64,
    /// Токены входа LLM-стадий (0 - LLM не было или usage неизвестен).
    pub tokens_in: u64,
    /// Токены выхода LLM-стадий.
    pub tokens_out: u64,
    /// Текст сбоя (None — успех).
    pub error: Option<String>,
    /// Этап сбоя (C# stage; None — JSON null как в C#).
    pub stage: Option<String>,
    /// Использованный сид (None — не задан: JSON null).
    pub seed: Option<i64>,
    /// Режим переписчика как его записала очередь (`mode`).
    pub mode: String,
    /// Кем переписан текст (`rewriter`).
    pub rewriter: String,
    /// Вариантов (`params.count`).
    pub count: i64,
    /// Вариативность (`params.vary`) — та же шкала, что `count` у одиночных.
    pub vary: i64,
    /// Аспект.
    pub aspect: String,
    /// Длительность, с.
    pub duration: i64,
    /// Детализация (`params.detail`).
    pub detail: String,
    /// Пик видеопамяти, ГБ (0.0 — sink не мерял: честный ноль, не выдумка).
    pub vram_peak_gb: f64,
    /// Всего видеопамяти, ГБ.
    pub vram_total_gb: f64,
    /// Сколько задача стояла в очереди до старта (None — не пишем, как C#).
    pub wait_sec: Option<f64>,
    /// Все промпты варианта (только если >1, как C#).
    pub prompts: Vec<String>,
    /// Плагин `ключ@версия` (если рецепт плагинный).
    pub plugin: Option<String>,
    /// Файл переопределения промпта (если задан).
    pub prompt_override: Option<String>,
    /// Предупреждения движка.
    pub warnings: Vec<String>,
}

/// Запись истории (Telemetry.cs:61–83): одна схема успеха и сбоя; `kind` —
/// только у сбоя. `time` — ISO8601 «s» от вызывающей стороны (часы — не core).
#[must_use]
pub fn record(input: &TelemetryInput, time_iso_s: &str) -> Value {
    let mut rec = json!({
        "time": time_iso_s,
        "recipe": input.recipe,
        "topic": input.topic,
        "idea": input.idea,
        "brief": input.brief,
        "prompt": input.prompt,
        "voice": input.voice_lines,
        "files": input.files,
        "seconds": input.seconds,
        "tokensIn": input.tokens_in,
        "tokensOut": input.tokens_out,
        "ok": input.error.is_none(),
        "seed": input.seed,
        "rewriter": input.rewriter,
        "mode": input.mode,
        "params": {
            "count": input.count,
            "vary": input.vary,
            "aspect": input.aspect,
            "duration": input.duration,
            "detail": input.detail,
        },
        "vramPeakGb": (input.vram_peak_gb * 10.0).round() / 10.0,
        "vramTotalGb": (input.vram_total_gb * 10.0).round() / 10.0,
    });
    if let Some(wait) = input.wait_sec {
        rec["waitSec"] = json!((wait * 10.0).round() / 10.0);
    }
    if input.prompts.len() > 1 {
        rec["prompts"] = json!(input.prompts);
    }
    if let Some(plugin) = &input.plugin {
        rec["plugin"] = json!(plugin);
    }
    if let Some(override_file) = &input.prompt_override {
        rec["promptFile"] = json!(override_file);
    }
    if !input.warnings.is_empty() {
        rec["warnings"] = json!(input.warnings);
    }
    if let Some(error) = &input.error {
        rec["kind"] = json!(kind(error));
        rec["error"] = json!(error);
        rec["stage"] = json!(input.stage);
    }
    rec
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_order_matches_csharp() {
        // «нет места» раньше llm: диск с «модель» в тексте — всё равно disk.
        assert_eq!(kind("нет места: модель не влезла"), "disk");
        assert_eq!(kind("CUDA out of memory"), "oom");
        assert_eq!(kind("Ollama: модель не загрузилась"), "llm");
        assert_eq!(kind("Connection reset by peer"), "disconnected");
        assert_eq!(kind("required input is missing"), "reject");
        assert_eq!(kind("ffmpeg упал"), "ffmpeg");
        assert_eq!(kind("превышено время ожидания"), "timeout");
        assert_eq!(kind("что-то иное"), "other");
        assert!(retryable("oom") && retryable("timeout") && !retryable("node"));
    }

    #[test]
    fn record_schema_success_and_failure() {
        let mut input = TelemetryInput {
            recipe: "photo".to_owned(),
            topic: "Коты".to_owned(),
            mode: "raw".to_owned(),
            count: 2,
            ..TelemetryInput::default()
        };
        let ok = record(&input, "2026-12-12T10:00:00");
        assert_eq!(ok["ok"], json!(true));
        assert_eq!(ok["recipe"], json!("photo"));
        assert!(ok.get("kind").is_none(), "kind только у сбоя");
        assert!(ok.get("waitSec").is_none(), "waitSec только при wait>=0");
        input.error = Some("CUDA out of memory".to_owned());
        let bad = record(&input, "2026-12-12T10:01:00");
        assert_eq!(bad["ok"], json!(false));
        assert_eq!(bad["kind"], json!("oom"));
        assert_eq!(bad["stage"], Value::Null);
    }

    #[test]
    fn is_run_and_no_files_note() {
        assert!(is_run(&json!({"recipe": "photo"})));
        assert!(!is_run(&json!({"recipe": ""})));
        assert!(!is_run(&json!({"text": "подготовленный"})));
        assert_eq!(no_files_note(&json!({"files": ["a.png"]})), "");
        assert_eq!(
            no_files_note(&json!({"files": [], "error": "boom"})),
            "сбой — файлов нет"
        );
        assert_eq!(
            no_files_note(&json!({"files": [], "recipe": "voice-lab"})),
            "файлы — во вкладке «Сравнить»"
        );
        assert_eq!(
            no_files_note(&json!({"files": [], "recipe": "photo"})),
            "файлов нет — результат удалён или задача снята"
        );
    }

    #[test]
    fn slug_sanitizes_and_truncates() {
        assert_eq!(slug("  а/б:в  "), "а_б_в");
        assert_eq!(slug(&"я".repeat(70)).chars().count(), 60);
    }
}
