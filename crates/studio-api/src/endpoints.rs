//! Задача 7.3 (фаза 7 «API и мосты») — HTTP-эндпоинты демона студии: бизнес-обработчики
//! поверх [`ReadFacade`] ([`crate::read`]) и HTTP-ядра 7.2 ([`crate::http`]).
//!
//! Скоуп (`phase7_plan.txt`:11–18; parity-map.md:71/73/83):
//!
//! - GET (10): `/api/state?w=1`, `/api/recipes`, `/api/settings`, `/api/queue`,
//!   `/api/queue/state`, `/api/projects`, `/api/version`, `/api/health`, `/api/file?path=`,
//!   `/api/thumb?path=` — данные ТОЛЬКО через фасад (REST не дублирует логику: очередь —
//!   [`studio_queue::JobQueue`], генерация — [`studio_core::build_job`], studio-api/AGENTS.md);
//! - POST (4): `/api/run`, `/api/queue/cancel`, `/api/bye`, `/api/queue/bulk`;
//! - ОБЯЗАНЫ exposed: `/api/queue/bulk` + `/api/bye` (parity-map:73 — два FINDING: в
//!   известном whitelist C# их не значилось, но index.html дёргает — 1960/3095);
//! - НЕ выставляются (правило 4, decisions:76–77; ▶ только владелец):
//!   `/api/queue/{start,pause,stopnow,retry,remove,move}`, `/api/webtask`, `/api/free`,
//!   `/api/launch`, `/api/action` и прочие C# action-эндпоинты — НЕ регистрируются в
//!   [`Router`] → 405 (GET, whitelist Dashboard.cs:132) / 404 (POST, Dashboard.cs:387–389)
//!   автоматически (router.rs:111–124); Origin-гейт и таймауты — уже в ядре 7.2 (D-P7-2).
//!
//! Тело запроса → [`Request::json_object`] (`serde_json::Map` — паритет C# `JsonObject`,
//! Dashboard.cs:422–427); ответ — [`Response::json`] (Cache-Control no-store — 7.2) либо
//! [`Response::bytes`] для файлов. Ошибки — только [`HttpError`]: отказ фасада/BuildJob →
//! 409 (`/api/run`, Dashboard.cs:302–306), ошибка записи очереди — 500 (дефолт,
//! Dashboard.cs:396–398). Query-параметры хендлеры парсят сами из сырой строки
//! [`Request::query`] (router.rs:30: маршруты — точные строки).
//!
//! Файлы (`/api/file`, `/api/thumb`) — ТОЛЬКО из песочницы studio-core
//! ([`ReadFacade::allowed_output_file`]: корни результатов + runs, `Under` Program.cs:220
//! дословно; `Inside` Dashboard.cs:405–409): вне песочницы → 404 (Dashboard.cs:376–377 —
//! без оракула существования путей). WebSocket ВООБЩЕ нет (parity-map:67/83) — только опрос.
//!
//! Демон-интеграция (`run_daemon` studio-cli) — задача 7.4; [`router`] принимает готовый
//! [`Arc`] фасада и годится для теста на ephemeral-порту ([`crate::http::HttpServer::bind`]).

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};
use studio_queue::BulkOp;

use crate::guard::Guard;
use crate::http::{HttpError, Request, Response, Router};
use crate::read::{ApiError, ReadFacade};

/// Таблица маршрутов 7.3: 10 GET + 4 POST (см. модуль-док). Обработчики — замыкания над
/// [`Arc<ReadFacade>`] (фасад Send+Sync: очередь — [`Arc<JobQueue>`], мьютекс studio-queue).
/// Ссылка на `Arc` — владелец (демон 7.4) остаётся владельцем фасада; замыкания клонируют
/// `Arc` себе (`'static` для потоков обработчиков).
#[must_use]
pub fn router(facade: &Arc<ReadFacade>) -> Router {
    // Охрана вызовов (7.9): один слой на роутер — watchdog/политика/аудит HTTP-действий.
    let guard = Arc::new(Guard::new(facade.settings()));
    Router::new()
        // ── GET (чтение; Origin-гейт не применяется — D-P7-2) ──
        .get("/api/state", {
            let f = Arc::clone(facade);
            move |req| handle_snapshot(&f, req)
        })
        .get("/api/recipes", {
            let f = Arc::clone(facade);
            move |req| handle_recipes(&f, req)
        })
        .get("/api/settings", {
            let f = Arc::clone(facade);
            move |req| handle_settings(&f, req)
        })
        .get("/api/queue", {
            let f = Arc::clone(facade);
            move |req| handle_snapshot(&f, req)
        })
        .get("/api/queue/state", {
            let f = Arc::clone(facade);
            move |req| handle_snapshot(&f, req)
        })
        .get("/api/projects", {
            let f = Arc::clone(facade);
            move |req| handle_projects(&f, req)
        })
        .get("/api/version", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_version(&f, req))
        })
        .get("/api/health", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_health(&f, req))
        })
        .get("/api/file", {
            let f = Arc::clone(facade);
            move |req| handle_file(&f, req)
        })
        .get("/api/thumb", {
            let f = Arc::clone(facade);
            move |req| handle_thumb(&f, req)
        })
        // ── POST (действия; Origin-гейт — в Router, D-P7-2) ──
        .post("/api/run", {
            let f = Arc::clone(facade);
            let g = Arc::clone(&guard);
            move |req| handle_run(&f, &g, req)
        })
        .post("/api/queue/cancel", {
            let f = Arc::clone(facade);
            move |req| handle_cancel(&f, req)
        })
        .post("/api/bye", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_bye(&f, req))
        })
        .post("/api/queue/bulk", {
            let f = Arc::clone(facade);
            move |req| handle_bulk(&f, req)
        })
}

// ─────────────────────────────── GET-обработчики ───────────────────────────────

/// `/api/state` + `/api/queue` + `/api/queue/state` — снимок очереди ([`ReadFacade::queue_snapshot`]).
///
/// C# `/api/state?w=1` (Dashboard.cs:135): `w=1` — пульс опроса из окна (Live.LastSeen;
/// 700/2000 мс, parity-map:67) — метка для САМОЗАКРЫТИЯ по простою (120/150 с,
/// parity-map:52). Rust-демон персистентный (D-P7-4) — метка не нужна, ответ одинаковый.
/// Форма снимка ([`QueueSnapshot`](crate::read::QueueSnapshot)) отличается от C# `Queue()`/
/// `QueueState()` (Dashboard.cs:527/588: нет Live-процента/ETA-расчёта/procs/gpu — движковый
/// воркер не реализован, открытый вопрос G8; ETA/VRAM — pass-through recipes.json) —
/// зафиксировано в отчёте 7.3.
fn handle_snapshot(f: &ReadFacade, _req: &Request) -> Result<Response, HttpError> {
    json_response(&f.queue_snapshot())
}

/// `/api/recipes` — рецепты вкладки «Создать» (+ `problems` — блок «Плагины», parity-map:79;
/// C# Dashboard.cs:490–504). Битые записи recipes.json C# в ответ НЕ отдаёт (Recipes.cs:74–75 —
/// пропуск при загрузке); [`ReadFacade::broken_recipes`] — для диагностики/демона, не эндпоинт.
fn handle_recipes(f: &ReadFacade, _req: &Request) -> Result<Response, HttpError> {
    json_response(&f.recipes())
}

/// `/api/settings` — настройки для вкладки «Настройки» (все значения — из конфига).
/// Форма [`SettingsView`](crate::read::SettingsView) шире C# (5 ключей, Dashboard.cs:272) —
/// зафиксировано в отчёте 7.3; POST /api/settings (сохранение) в scope 7.3 НЕТ.
fn handle_settings(f: &ReadFacade, _req: &Request) -> Result<Response, HttpError> {
    json_response(&f.settings_view())
}

/// `/api/projects` — реестр проектов ([`ReadFacade::projects`]; C# Dashboard.cs:183).
fn handle_projects(f: &ReadFacade, _req: &Request) -> Result<Response, HttpError> {
    json_response(&f.projects())
}

/// `/api/version` — версия сборки. C# (Dashboard.cs:230) отдаёт `{build: MVID, busy}`;
/// у Rust версии нет MVID-аналога, «busy» — без движкового воркера (G8) состояние очереди
/// видно через `/api/health`. Отдаём `{version}` (версия workspace — не «число студии»,
/// а метрика сборки); расхождение формы — в отчёте 7.3.
///
/// Возврат — не `Result` (ошибок у хендлера нет): обёртка `Ok(...)` — в замыкании роутера
/// (иначе `clippy::unnecessary_wraps`).
fn handle_version(_f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &json!({ "version": env!("CARGO_PKG_VERSION") }))
}

/// `/api/health` — МИНИМАЛЬНЫЙ health демона: жив + состояние очереди. Полный health
/// движков (C# Dashboard.cs:202–208 — массив индикаторов GPU/CPU/диск/прогресс, Health.cs)
/// требует studio-proc — api НЕ может звать proc (decisions:85–87) → отложен в 7.4
/// (демон-владелец); UNKNOWN/deferred — в отчёте 7.3. Возврат — не `Result` (см. `handle_version`).
fn handle_health(f: &ReadFacade, _req: &Request) -> Response {
    let snap = f.queue_snapshot();
    Response::json(
        200,
        &json!({
            "ok": true,
            "queue": {
                "running": snap.running,
                "waiting": snap.counts.waiting,
                "paused": snap.counts.paused,
                "items": snap.rows.len(),
            },
        }),
    )
}

/// `/api/file?path=` — показать результат в галерее (Dashboard.cs:374–377): файл из
/// песочницы результатов (output-корни + runs; [`ReadFacade::allowed_output_file`]),
/// вне песочницы / не существует → 404.
fn handle_file(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    serve_result_file(f, req, true, "no-store")
}

/// `/api/thumb?path=` — превью плитки галереи (Dashboard.cs:211–221).
///
/// ASSUMPTION (7.3): генерация миниатюр — C# `Gallery.ThumbAsync` (кэш
/// `D:\dev-cache\aistudio-thumbs`, Gallery.cs:17); в studio-api нет зависимостей
/// обработки изображений (D-P7-1: нулевые новые пакеты) и домен Gallery отложен.
/// Отдаём БАЙТЫ ИСХОДНОГО файла (плитка UI уменьшит сама); `Cache-Control: max-age=86400` —
/// паритет Dashboard.cs:216. Корни песочницы — как у C# thumb (Dashboard.cs:214: runs НЕ
/// разрешён, в отличие от `/api/file`).
fn handle_thumb(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    serve_result_file(f, req, false, "max-age=86400")
}

/// Общая выдача файла: query `path` → песочница → байты + Content-Type по расширению.
/// 404 — и вне песочницы, и нет файла (паритет Dashboard.cs:376–377: `File.Exists`-гейт
/// в одном условии — оракула «путь существует, но вне песочницы» нет).
fn serve_result_file(
    f: &ReadFacade,
    req: &Request,
    include_runs: bool,
    cache_control: &str,
) -> Result<Response, HttpError> {
    // C# `q["path"] ?? ""` (Dashboard.cs:375/213): нет параметра → пустая строка →
    // песочница/существование не проходят → 404.
    let path = query_param(req.query(), "path").unwrap_or_default();
    let Some(full) = f.allowed_output_file(&path, include_runs) else {
        return Err(HttpError::NotFound(path));
    };
    if !full.is_file() {
        // Паритет C# `File.Exists(f)` (Dashboard.cs:376): нет файла или каталог → 404.
        return Err(HttpError::NotFound(path));
    }
    let body = std::fs::read(&full)
        .map_err(|e| HttpError::Internal(format!("не удалось прочитать файл: {e}")))?;
    Ok(Response::bytes(
        200,
        content_type_for(&full),
        cache_control,
        body,
    ))
}

/// Content-Type по расширению — паритет Dashboard.cs:442–448 (расширение регистронезависимо —
/// C# `ToLowerInvariant`); неизвестное — `application/octet-stream` (дефолт C#).
fn content_type_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("wav") => "audio/wav",
        Some("mp3") => "audio/mpeg",
        Some("glb") => "model/gltf-binary",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

// ─────────────────────────────── POST-обработчики ───────────────────────────────

/// `/api/run` — постановка задачи (Dashboard.cs:302–306): тело → `serde_json::Map` →
/// [`ReadFacade::enqueue`] (`BuildJob` — единая точка входа; фасад НЕ дублирует песочницу/
/// лицензии). Успех → 200 `{error: null, id, group}` (id = `LastId`, 8 hex — Queue.cs:30,149);
/// отказ `BuildJob` → 409 `{error, id: null, group: null}` (текст дословно C#, parity-map:30–32);
/// ошибка записи очереди → 500 (C#: исключение Add → catch, Dashboard.cs:396–398).
/// G10: auto-политика — как в фасаде (decisions:148 п.4 ПРИНЯТ: одиночная auto=true,
/// «▶» — только владелец); новая политика не выдумана.
///
/// Охрана 7.9: одинаковые тела `WatchdogRepeatLimit` раз за окно либо `ToolPolicy: deny` →
/// 429 `{error}` (задача в очередь НЕ встаёт); каждое решение — строка в аудите.
fn handle_run(f: &ReadFacade, guard: &Guard, req: &Request) -> Result<Response, HttpError> {
    let payload = req.json_object()?;
    let audit_args = Value::Object(payload.clone());
    if let Err(block) = guard.check("http", "dashboard", "run", &audit_args, true) {
        return Ok(Response::json(
            429,
            &json!({
                "error": block.to_string(),
                "id": Value::Null,
                "group": Value::Null,
            }),
        ));
    }
    match f.enqueue(&payload) {
        Ok(item) => {
            guard.record("http", "dashboard", "run", &audit_args, "ok");
            Ok(Response::json(
                200,
                &json!({ "error": Value::Null, "id": item.id, "group": item.group }),
            ))
        }
        Err(ApiError::Build(err)) => {
            guard.record("http", "dashboard", "run", &audit_args, "refused");
            Ok(Response::json(
                409,
                &json!({ "error": err.to_string(), "id": Value::Null, "group": Value::Null }),
            ))
        }
        Err(ApiError::Queue(err)) => Err(HttpError::Internal(format!("очередь: {err}"))),
    }
}

/// `/api/queue/cancel` — отмена задачи до старта (Dashboard.cs:198): id — query-параметр
/// (`q["id"] ?? ""`); неизвестный id — no-op (Queue.cs:297, C# void). Ответ — `{}` (200).
/// Семантика waiting/paused → cancelled ([`ReadFacade::cancel`]; Queue.cs:295–306).
fn handle_cancel(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = query_param(req.query(), "id").unwrap_or_default();
    match f.cancel(&id) {
        Ok(()) => Ok(Response::json(200, &json!({}))),
        Err(err) => Err(HttpError::Internal(format!("очередь: {err}"))),
    }
}

/// `/api/bye` — sendBeacon при pagehide (index.html:3095; parity-map:67/73 — ОБЯЗАН exposed).
/// C# (Dashboard.cs:136): `Live.ByeAt = DateTime.Now` → `{}` — метка для самозакрытия по
/// простою; Rust-демон персистентный (D-P7-4) — метка не нужна. Тело НЕ разбирается как
/// JSON: sendBeacon шлёт не-JSON (`"bye"`, text/plain). Возврат — не `Result` (см. `handle_version`).
fn handle_bye(_f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &json!({}))
}

/// `/api/queue/bulk` — массовая правка не начатых задач (Dashboard.cs:182; QueueOps.cs:11–72):
/// тело `{ op: "pause"|"unpause"|"voice", ids: [...], voiceId: "" }` → [`ReadFacade::bulk`]
/// (`ops::bulk`, лимит — `Settings::queue_bulk_limit`). Ответ — форма C#
/// `{ changed, skipped:[{id,name,reason}], voice?, error? }`; ошибки (пусто ids / лимит /
/// неизвестная операция) — 200 + `error` в теле (C# статус не меняет, QueueOps.cs:18–19,39).
fn handle_bulk(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let op = match body.get("op").and_then(Value::as_str).unwrap_or("") {
        "pause" => BulkOp::Pause,
        "unpause" => BulkOp::Unpause,
        "voice" => BulkOp::Voice,
        // QueueOps.cs:39: неизвестная операция → ошибка в теле (статус 200 — паритет C#).
        _ => {
            return Ok(Response::json(
                200,
                &json!({ "changed": 0, "skipped": [], "error": "Неизвестная операция." }),
            ));
        }
    };
    // QueueOps.cs:16: ids — массив строк, пустые отфильтрованы.
    let ids: Vec<String> = body
        .get("ids")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    // QueueOps.cs:27: voiceId — trim; пустой → «по умолчанию» (QueueOps.cs:36; ops.rs:59–66).
    let voice_id = body
        .get("voiceId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    match f.bulk(op, &ids, &voice_id) {
        Ok(outcome) => {
            let value = serde_json::to_value(&outcome)
                .map_err(|e| HttpError::Internal(format!("сериализация результата: {e}")))?;
            Ok(Response::json(200, &value))
        }
        Err(err) => Err(HttpError::Internal(format!("очередь: {err}"))),
    }
}

// ─────────────────────────────── Утилиты запроса ───────────────────────────────

/// Сериализовать снапшот-тип фасада как есть (read.rs:33–35: Serialize only — фаза 7
/// сериализует эти типы как есть) → 200 JSON.
fn json_response<T: Serialize>(value: &T) -> Result<Response, HttpError> {
    let v = serde_json::to_value(value)
        .map_err(|e| HttpError::Internal(format!("сериализация ответа: {e}")))?;
    Ok(Response::json(200, &v))
}

/// Query-параметр из сырой строки [`Request::query`] (без `?`): первое совпадение имени;
/// значение без `=` — пустая строка. Маршруты — точные строки (router.rs:30), query-параметры
/// хендлеры парсят сами.
fn query_param(query: &str, name: &str) -> Option<String> {
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        if percent_decode(key) == name {
            return Some(percent_decode(value));
        }
    }
    None
}

/// URL-decode (C# `QueryString`/`Uri.UnescapeDataString`): `%XX` → байт (UTF-8 lossy),
/// остальное — как есть. Кривой escape (`%` не с двумя hex-цифрами) — литерал (образец:
/// .NET оставляет некорректные последовательности нетронутыми). `+` пробелом НЕ считается
/// (C# `QueryString` — form-кодирование в контракте не используется; index.html кодирует
/// `encodeURIComponent`, index.html:1027). Работаем по байтам: срез `&str` по байтовым
/// индексам паникует на не-char-boundary (урок sandbox.rs M1), в либе паник нет.
///
/// `pub(crate)` — общий percent-dekod: query-строки HTTP-эндпоинтов и `file://` URI
/// ACP-клиентов (Zed/Cursor кодируют не-ASCII пути, например кириллицу, — `%D0%9A…`);
/// баг-хант 10.12.2026: ACP раньше декодировал только `%20`, не-ASCII пути ломались.
pub(crate) fn percent_decode(s: &str) -> String {
    let hex_nibble = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h1), Some(h2)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                // Нибблы 0..=15: h1*16 + h2 ≤ 255 — переполнения u8 нет; saturating —
                // страховка от паники (либа: unwrap/expect/panic запрещены).
                out.push(h1.saturating_mul(16).saturating_add(h2));
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::HttpServer;
    use std::fmt::Write as _;
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{SocketAddr, TcpStream};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use serde_json::Map;
    use studio_core::Settings;
    use studio_queue::JobQueue;

    /// Тестовый recipes.json (реальный файл на диске): рецепт фикстуры для постановки.
    const RECIPES_JSON: &str = r#"[
  {
    "key": "photo-test",
    "title": "Тест-фото",
    "kind": "Images",
    "engine": "comfy",
    "uses": [
      { "role": "рисует картинку", "name": "TestModel", "license": "Apache-2.0", "vram": "≈1 ГБ" }
    ]
  }
]"#;

    /// Тестовый projects.json (реестр с активным p2).
    const PROJECTS_JSON: &str = r#"{
  "active": "p2",
  "projects": [
    { "id": "p1", "name": "Первый" },
    { "id": "p2", "name": "Второй", "brand": true }
  ]
}"#;

    static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

    /// Уникальный временный каталог (параллельные тесты не мешают друг другу; настоящий
    /// диск — мок-тесты banned, AGENTS.md корня; идиома read.rs:917–927).
    fn tmp_dir(tag: &str) -> PathBuf {
        let n = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "studio-api-endpoints-{}-{tag}-{n}",
            std::process::id()
        ));
        // Остатки прошлого прогона не должны влиять на тест (идиома settings.rs studio-core;
        // тот же класс — found verify 7.3 в read.rs): PID переиспользуется, counter
        // недетерминирован — каталог с тем же именем мог остаться с прошлым queue.json.
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("временный каталог создаётся");
        dir
    }

    /// Полный контур 7.3: `AiRoot` (temp) + settings.json + рецепты + проекты + очередь
    /// (поднята владельцем с restore-колбэком фасада — Program.cs:56).
    struct Fixture {
        ai_root: String,
        settings: Settings,
        queue: Arc<JobQueue>,
        facade: Arc<ReadFacade>,
    }

    impl Fixture {
        fn new(tag: &str, settings_extra: &str) -> Self {
            let dir = tmp_dir(tag);
            fs::create_dir_all(dir.join("app")).expect("app-каталог");
            fs::create_dir_all(dir.join("output")).expect("output-каталог");
            let ai_root = dir.to_string_lossy().replace('\\', "/");
            let settings_path = dir.join("settings.json");
            fs::write(
                &settings_path,
                format!("{{ \"AiRoot\": \"{ai_root}\", \"DaemonPort\": 9911, {settings_extra} }}"),
            )
            .expect("settings.json пишется");
            fs::write(dir.join("app").join("recipes.json"), RECIPES_JSON)
                .expect("recipes.json пишется");
            fs::write(dir.join("app").join("projects.json"), PROJECTS_JSON)
                .expect("projects.json пишется");
            let settings = Settings::load(&settings_path);
            let queue = Arc::new(JobQueue::default_with_file(settings.queue_file()));
            let facade = Arc::new(ReadFacade::open(settings.clone(), Arc::clone(&queue)));
            // Владелец при старте: Load с restore-колбэком фасада (Queue.cs:73/89).
            queue
                .load(&|v| facade.restore(v))
                .expect("очередь поднимается с диска");
            Self {
                ai_root,
                settings,
                queue,
                facade,
            }
        }

        /// Сервер на ephemeral-порту с роутером 7.3 (тесты НЕ трогают 8191 —
        /// прецедент server.rs:248–256).
        fn spawn_server(&self) -> SocketAddr {
            let server = HttpServer::bind(0, router(&self.facade), &self.settings)
                .expect("bind на ephemeral-порт");
            let addr = server.local_addr();
            server.spawn().expect("поток сервера создаётся");
            addr
        }
    }

    /// Валидный payload постановки (рецепт фикстуры; `BuildJob` проходит — Program.cs:204+).
    fn valid_payload() -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("recipe".into(), Value::String("photo-test".into()));
        m.insert("topic".into(), Value::String("Тест Тема".into()));
        m.insert(
            "text".into(),
            Value::String("нормальный текст задачи".into()),
        );
        m
    }

    /// Свой Origin для тест-сервера (порт — забиненный, D-P7-2).
    fn origin(addr: SocketAddr, host: &str) -> String {
        format!("http://{host}:{}", addr.port())
    }

    /// encodeURIComponent (тестовая сторона): unreserved — как есть, остальное — %XX.
    fn url_encode(s: &str) -> String {
        let mut out = String::new();
        for b in s.as_bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(char::from(*b));
                }
                _ => {
                    let _ = write!(out, "%{b:02X}");
                }
            }
        }
        out
    }

    /// Прочитать ответ (статусная строка + заголовки + тело по Content-Length) —
    /// клиентская сторона НЕЗАВИСИМА от серверного парсера (тест — настоящий провод;
    /// идиома server.rs:263–296).
    fn read_response<R: Read>(reader: &mut BufReader<R>) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut status_line = String::new();
        reader
            .read_line(&mut status_line)
            .expect("статусная строка");
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|token| token.parse().ok())
            .expect("статус — число");
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            let n = reader.read_line(&mut line).expect("заголовки читаются");
            if n == 0 || line == "\r\n" || line == "\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_lowercase(), value.trim().to_string()));
            }
        }
        let length: usize = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0_u8; length];
        if length > 0 {
            reader.read_exact(&mut body).expect("тело читается целиком");
        }
        (status, headers, body)
    }

    /// GET одним соединением (Connection: close).
    fn get(addr: SocketAddr, path: &str) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        reader
            .get_mut()
            .write_all(request.as_bytes())
            .expect("запрос отправлен");
        reader.get_mut().flush().expect("flush");
        read_response(&mut reader)
    }

    /// POST одним соединением с необязательным Origin и телом.
    fn post(
        addr: SocketAddr,
        path: &str,
        origin_header: Option<&str>,
        body: &[u8],
    ) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let mut request = format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
        if let Some(value) = origin_header {
            let _ = write!(request, "Origin: {value}\r\n");
        }
        let _ = write!(request, "Content-Length: {}\r\n\r\n", body.len());
        reader
            .get_mut()
            .write_all(request.as_bytes())
            .expect("заголовки отправлены");
        if !body.is_empty() {
            reader.get_mut().write_all(body).expect("тело отправлено");
        }
        reader.get_mut().flush().expect("flush");
        read_response(&mut reader)
    }

    /// Найти заголовок (имена в `read_response` — в нижнем регистре).
    fn header<'h>(headers: &'h [(String, String)], name: &str) -> Option<&'h str> {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Тело ответа как JSON-объект.
    fn json_body(body: &[u8]) -> Value {
        serde_json::from_slice(body).expect("JSON-тело ответа")
    }

    #[test]
    fn get_read_endpoints_return_facade_shapes() {
        // Все 10 GET-эндпоинтов 7.3: статус + форма тела (данные — через фасад, не хардкод).
        let f = Fixture::new("get-shapes", "");
        f.facade.enqueue(&valid_payload()).expect("постановка");
        let addr = f.spawn_server();

        // /api/state?w=1 — снимок очереди; query-параметр не ломает маршрут (w=1 — пульс
        // опроса C#, Dashboard.cs:135; Rust-демон персистентный, ответ тот же).
        for path in [
            "/api/state",
            "/api/state?w=1",
            "/api/queue",
            "/api/queue/state",
        ] {
            let (status, headers, body) = get(addr, path);
            assert_eq!(status, 200, "{path}");
            assert_eq!(
                header(&headers, "content-type"),
                Some("application/json; charset=utf-8"),
                "{path}"
            );
            let v = json_body(&body);
            assert_eq!(v["running"], false, "{path}: ▶ не запущено");
            assert_eq!(v["rows"].as_array().map_or(0, Vec::len), 1, "{path}");
            assert_eq!(v["counts"]["waiting"], 1, "{path}");
            assert_eq!(v["rows"][0]["topic"], "Тест Тема", "{path}");
        }

        // /api/recipes — рецепты (форма RecipeInfo + problems — parity-map:79).
        let (status, _, body) = get(addr, "/api/recipes");
        assert_eq!(status, 200);
        let v = json_body(&body);
        let arr = v.as_array().expect("массив рецептов");
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["key"], "photo-test");
        assert_eq!(arr[0]["title"], "Тест-фото");
        assert!(
            arr[0]["problems"].is_array(),
            "problems — ключ C# (Dashboard.cs:498)"
        );
        assert!(
            arr[0]["uses"][0]["license_ok"] == true,
            "лицензия — производная"
        );

        // /api/settings — значения ИЗ КОНФИГА (порт 9911 ≠ дефолт 8191).
        let (status, _, body) = get(addr, "/api/settings");
        assert_eq!(status, 200);
        let v = json_body(&body);
        assert_eq!(v["daemon_port"], 9911, "порт из конфига");
        assert_eq!(v["rewrite_mode"], "auto", "дефолт режима переписчика");

        // /api/projects — реестр с диска (активный p2).
        let (status, _, body) = get(addr, "/api/projects");
        assert_eq!(status, 200);
        let v = json_body(&body);
        assert_eq!(v["active"], "p2");
        assert_eq!(v["projects"].as_array().map_or(0, Vec::len), 2);

        // /api/version — {version} (форма 7.3; C# {build, busy} — в отчёте).
        let (status, _, body) = get(addr, "/api/version");
        assert_eq!(status, 200);
        let v = json_body(&body);
        assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));

        // /api/health — минимальный health демона (движки — 7.4, decisions:85–87).
        let (status, _, body) = get(addr, "/api/health");
        assert_eq!(status, 200);
        let v = json_body(&body);
        assert_eq!(v["ok"], true);
        assert_eq!(v["queue"]["running"], false);
        assert_eq!(v["queue"]["waiting"], 1);
        assert_eq!(v["queue"]["items"], 1);
    }

    #[test]
    fn run_returns_id_and_group_or_409() {
        // /api/run: 200 {error:null, id, group} (Dashboard.cs:302–306) / 409 при отказе.
        let f = Fixture::new("run", "");
        let addr = f.spawn_server();

        // Успех: тело → Map → фасад.enqueue → очередь НА ДИСКЕ (реальный queue.json).
        let payload = serde_json::to_vec(&valid_payload()).expect("json");
        let (status, _, body) = post(addr, "/api/run", Some(&origin(addr, "localhost")), &payload);
        assert_eq!(status, 200, "успешная постановка");
        let v = json_body(&body);
        assert!(v["error"].is_null(), "error: null при успехе (форма C#)");
        let id = v["id"].as_str().expect("id");
        assert_eq!(id.len(), 8, "id = 8 hex (Queue.cs:30; parity-map:56)");
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()), "id — hex: {id}");
        assert_eq!(
            v["group"], "Тест Тема",
            "DefaultGroup не-урока = тема (Program.cs:200)"
        );
        // Реальный queue.json: элемент с этим id, статус waiting.
        let text = fs::read_to_string(f.settings.queue_file()).expect("queue.json читается");
        let q: Value = serde_json::from_str(&text).expect("валидный JSON");
        assert_eq!(q["items"].as_array().map_or(0, Vec::len), 1);
        assert_eq!(q["items"][0]["id"], id);
        assert_eq!(q["items"][0]["status"], "waiting");

        // Отказ BuildJob: пустой payload → 409 + {error, id:null, group:null} (дословно C#).
        let (status, _, body) = post(addr, "/api/run", Some(&origin(addr, "localhost")), b"{}");
        assert_eq!(status, 409, "отказ BuildJob — конфликт");
        let v = json_body(&body);
        assert_eq!(
            v["error"], "Не выбрано, что создать.",
            "текст дословно C# (Program.cs:207)"
        );
        assert!(v["id"].is_null() && v["group"].is_null());
        // Очередь не засорена отказом (правило studio-queue: отказ ДО постановки).
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let q: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(
            q["items"].as_array().map_or(0, Vec::len),
            1,
            "отказ не добавил элемент"
        );

        // Неизвестный рецепт — тоже 409.
        let mut payload = valid_payload();
        payload.insert("recipe".into(), Value::String("gone-recipe".into()));
        let payload = serde_json::to_vec(&payload).expect("json");
        let (status, _, body) = post(addr, "/api/run", Some(&origin(addr, "127.0.0.1")), &payload);
        assert_eq!(status, 409);
        assert!(json_body(&body)["error"].is_string());
    }

    #[test]
    fn guard_stops_run_spam_and_denied_policy() {
        // 7.9: одинаковые /api/run сверх порога → 429 (watchdog), политика deny — тоже 429.
        let f = Fixture::new("guard", "\"WatchdogRepeatLimit\": 2");
        let addr = f.spawn_server();
        let payload = serde_json::to_vec(&valid_payload()).expect("json");
        let orig = origin(addr, "localhost");
        let (status, _, _) = post(addr, "/api/run", Some(&orig), &payload);
        assert_eq!(status, 200, "первый вызов проходит");
        let (status, _, body) = post(addr, "/api/run", Some(&orig), &payload);
        assert_eq!(status, 429, "второй тот же вызов — стоп");
        let body = json_body(&body);
        assert!(
            body["error"]
                .as_str()
                .unwrap_or_default()
                .contains("watchdog"),
            "объяснение клиенту: {body}"
        );
        let text = fs::read_to_string(f.settings.queue_file()).expect("queue.json");
        let q: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(
            q["items"].as_array().map_or(0, Vec::len),
            1,
            "заблокированный вызов очередь не тронул"
        );
        // Политика deny: опасное действие отказывается без подсчёта повторов.
        let deny = Fixture::new("guard-deny", "\"ToolPolicy\": \"deny\"");
        let addr = deny.spawn_server();
        let (status, _, body) = post(
            addr,
            "/api/run",
            Some(&origin(addr, "localhost")),
            &serde_json::to_vec(&valid_payload()).expect("json"),
        );
        assert_eq!(status, 429, "deny — отказ");
        assert!(
            json_body(&body)["error"]
                .as_str()
                .unwrap_or_default()
                .contains("запрещено"),
            "объяснение политики"
        );
    }

    #[test]
    fn run_bad_json_body_gives_400() {
        // Тело — не JSON-объект → 400 (BadJsonBody; Rust строже C#: catch → 500).
        let f = Fixture::new("run-badjson", "");
        let addr = f.spawn_server();
        let (status, _, _) = post(addr, "/api/run", Some(&origin(addr, "localhost")), b"[1,2]");
        assert_eq!(status, 400);
    }

    #[test]
    fn cancel_cancels_waiting_and_noops_unknown() {
        // /api/queue/cancel?id= (Dashboard.cs:198): waiting → cancelled на диске;
        // неизвестный id / отсутствие id — no-op 200 {} (Queue.cs:297, C# void).
        let f = Fixture::new("cancel", "");
        let addr = f.spawn_server();
        let a = f.facade.enqueue(&valid_payload()).expect("a");
        let b = f.facade.enqueue(&valid_payload()).expect("b");

        let (status, _, body) = post(
            addr,
            &format!("/api/queue/cancel?id={}", a.id),
            Some(&origin(addr, "localhost")),
            b"{}",
        );
        assert_eq!(status, 200);
        assert_eq!(
            body, b"{}",
            "ответ — пустой объект (паритет Dashboard.cs:198)"
        );
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let q: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(q["items"][0]["status"], "cancelled", "a — отменена");
        assert_eq!(q["items"][1]["id"], b.id, "порядок очереди сохранён");
        assert_eq!(q["items"][1]["status"], "waiting", "b — не тронута");

        // Неизвестный id — no-op, всё ещё 200 {}.
        let (status, _, body) = post(
            addr,
            "/api/queue/cancel?id=zzzz0000",
            Some(&origin(addr, "localhost")),
            b"{}",
        );
        assert_eq!(status, 200);
        assert_eq!(body, b"{}");
        // Без id — no-op (C# `q["id"] ?? ""`).
        let (status, _, _) = post(
            addr,
            "/api/queue/cancel",
            Some(&origin(addr, "localhost")),
            b"{}",
        );
        assert_eq!(status, 200);
    }

    #[test]
    fn bulk_pause_edits_unstarted_and_skips_running() {
        // QueueOps.cs:24 (pause): только не начатые; идущая — skipped с причиной (дословно
        // queue.rs:495); запись на диск через ops::bulk → JobQueue::edit.
        let fix = Fixture::new("bulk-pause", "");
        let addr = fix.spawn_server();
        let first = fix.facade.enqueue(&valid_payload()).expect("a");
        let second = fix.facade.enqueue(&valid_payload()).expect("b");
        // Идущая задача — через API владельца (движкового воркера нет, G8; mark_running —
        // операция цикла владельца, read.rs:1276 образец).
        fix.queue.mark_running(&second.id).expect("mark_running");

        let body = serde_json::to_vec(&serde_json::json!({
            "op": "pause",
            "ids": [first.id, second.id],
        }))
        .expect("json");
        let (status, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        assert_eq!(status, 200);
        let res = json_body(&body);
        assert_eq!(res["changed"], 1, "только A поставлен на паузу");
        let skipped = res["skipped"].as_array().expect("skipped");
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0]["id"], second.id);
        assert_eq!(
            skipped[0]["reason"], "идёт сейчас — править нельзя",
            "причина дословно C#"
        );
        assert_eq!(
            skipped[0]["name"], "Тест Тема",
            "name = Title (QueueOps.cs:52)"
        );
        assert!(
            res.get("voice").is_none(),
            "voice — только для op=voice (C#)"
        );
        assert!(res.get("error").is_none(), "error — нет");
        // Диск: A — paused, B — running (не тронута).
        let text = fs::read_to_string(fix.settings.queue_file()).expect("читается");
        let disk: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(disk["items"][0]["status"], "paused");
        assert_eq!(disk["items"][1]["status"], "running");

        // unpause: A → waiting.
        let body = serde_json::to_vec(&serde_json::json!({ "op": "unpause", "ids": [first.id] }))
            .expect("json");
        let (status, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        assert_eq!(status, 200);
        let res = json_body(&body);
        assert_eq!(res["changed"], 1);
        let text = fs::read_to_string(fix.settings.queue_file()).expect("читается");
        let disk: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(disk["items"][0]["status"], "waiting");
    }

    #[test]
    fn bulk_voice_writes_voice_id_and_errors_are_in_body() {
        // QueueOps.cs:26–38 (voice): voiceId в payload; пустой → «по умолчанию»;
        // ошибки (пусто ids / неизвестная операция) — 200 + error в теле (C# статус не меняет).
        let f = Fixture::new("bulk-voice", "");
        let addr = f.spawn_server();
        let a = f.facade.enqueue(&valid_payload()).expect("a");

        // voice с voiceId.
        let body = serde_json::to_vec(&serde_json::json!({
            "op": "voice", "ids": [a.id], "voiceId": "gemma",
        }))
        .expect("json");
        let (status, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        assert_eq!(status, 200);
        let v = json_body(&body);
        assert_eq!(v["changed"], 1);
        assert_eq!(v["voice"], "gemma");
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let q: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(
            q["items"][0]["payload"]["voiceId"], "gemma",
            "voiceId в payload (QueueOps.cs:63)"
        );

        // voice без voiceId → «по умолчанию» (QueueOps.cs:36).
        let body =
            serde_json::to_vec(&serde_json::json!({ "op": "voice", "ids": [a.id] })).expect("json");
        let (_, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        let v = json_body(&body);
        assert_eq!(v["voice"], "по умолчанию");
        assert_eq!(v["changed"], 1);

        // unpause не на паузе → skipped «не на паузе» (Queue.cs:347).
        let body = serde_json::to_vec(&serde_json::json!({
            "op": "unpause", "ids": [a.id],
        }))
        .expect("json");
        let (_, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        let v = json_body(&body);
        assert_eq!(v["changed"], 0);
        assert_eq!(v["skipped"][0]["reason"], "не на паузе");

        // Пустой ids → «Не выбрано ни одной задачи.» (QueueOps.cs:18).
        let body =
            serde_json::to_vec(&serde_json::json!({ "op": "pause", "ids": [] })).expect("json");
        let (_, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        let v = json_body(&body);
        assert_eq!(v["error"], "Не выбрано ни одной задачи.");
        assert_eq!(v["changed"], 0);

        // Неизвестная операция → «Неизвестная операция.» (QueueOps.cs:39).
        let body =
            serde_json::to_vec(&serde_json::json!({ "op": "bogus", "ids": [a.id] })).expect("json");
        let (status, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        assert_eq!(status, 200, "ошибка операции — 200 + error (паритет C#)");
        let v = json_body(&body);
        assert_eq!(v["error"], "Неизвестная операция.");
    }

    #[test]
    fn bulk_limit_comes_from_settings_not_hardcoded() {
        // D-P7-8 / AGENTS.md «числа из конфига»: лимит — Settings::queue_bulk_limit
        // (QueueOps.cs:19 — в C# хардкод 500; здесь конфиг). Фикстура: QueueBulkLimit=2.
        let f = Fixture::new("bulk-limit", "\"QueueBulkLimit\": 2");
        assert_eq!(f.settings.queue_bulk_limit, 2, "лимит прочитан из конфига");
        let addr = f.spawn_server();
        let ids: Vec<String> = (0..3)
            .map(|_| f.facade.enqueue(&valid_payload()).expect("постановка").id)
            .collect();

        let body =
            serde_json::to_vec(&serde_json::json!({ "op": "pause", "ids": ids })).expect("json");
        let (_, _, body) = post(
            addr,
            "/api/queue/bulk",
            Some(&origin(addr, "localhost")),
            &body,
        );
        let v = json_body(&body);
        assert_eq!(
            v["error"], "За раз — не больше 2 задач.",
            "лимит — из Settings (2), а не хардкод 500"
        );
        // Ничего не изменено (гейт лимита — до правок, QueueOps.cs:19).
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let q: Value = serde_json::from_str(&text).expect("валидный");
        assert_eq!(q["items"][0]["status"], "waiting");
    }

    #[test]
    fn origin_gate_on_all_post_endpoints() {
        // D-P7-2 (Rust СТРОЖЕ C#): все POST — нет Origin / чужой Origin → 403;
        // свой Origin — гейт пройден (не 403). Origin-гейт — в Router (7.2), эндпоинты
        // 7.3 получают его автоматически.
        let f = Fixture::new("origin", "");
        let addr = f.spawn_server();
        let paths = [
            "/api/run",
            "/api/queue/bulk",
            "/api/queue/cancel?id=x",
            "/api/bye",
        ];
        for path in paths {
            // Нет Origin — 403 (C# пропускал, parity-map:53 — осознанное расхождение).
            assert_eq!(post(addr, path, None, b"{}").0, 403, "{path}: нет Origin");
            // Чужой Origin — 403.
            assert_eq!(
                post(addr, path, Some("http://evil.example"), b"{}").0,
                403,
                "{path}: чужой Origin"
            );
            // Свой Origin (localhost / 127.0.0.1) — гейт пройден: не 403
            // (run/bulk/cancel/bye отвечают 200/409 по содержимому).
            assert_ne!(
                post(addr, path, Some(&origin(addr, "localhost")), b"{}").0,
                403,
                "{path}: свой Origin localhost"
            );
            assert_ne!(
                post(addr, path, Some(&origin(addr, "127.0.0.1")), b"{}").0,
                403,
                "{path}: свой Origin 127.0.0.1"
            );
        }
        // GET — read-only: Origin не требуется (D-P7-2; studio-api/AGENTS.md:5).
        assert_eq!(get(addr, "/api/state").0, 200);
    }

    #[test]
    fn not_exposed_endpoints_give_405_and_404() {
        // Правило 4 (decisions:76–77; phase7_plan:15–17): owner-action эндпоинты НЕ
        // регистрируются → 405 (GET, whitelist Dashboard.cs:132) / 404 (POST,
        // Dashboard.cs:387–389) автоматически.
        let f = Fixture::new("not-exposed", "");
        let addr = f.spawn_server();
        let hidden = [
            "/api/queue/start",
            "/api/queue/pause",
            "/api/queue/stopnow",
            "/api/queue/retry",
            "/api/queue/remove",
            "/api/queue/move",
            "/api/webtask",
            "/api/free",
            "/api/launch",
            "/api/action",
        ];
        for path in hidden {
            assert_eq!(get(addr, path).0, 405, "GET {path} — не в whitelist");
            assert_eq!(
                post(addr, path, Some(&origin(addr, "localhost")), b"{}").0,
                404,
                "POST {path} — не зарегистрирован"
            );
        }
        // POST-only эндпоинты 7.3 на GET → 405 (не в GET-whitelist).
        for path in ["/api/run", "/api/queue/bulk", "/api/bye"] {
            assert_eq!(get(addr, path).0, 405, "GET {path}");
        }
        // GET-only эндпоинты 7.3 на POST → 404.
        for path in ["/api/recipes", "/api/settings", "/api/health"] {
            assert_eq!(
                post(addr, path, Some(&origin(addr, "localhost")), b"{}").0,
                404,
                "POST {path}"
            );
        }
        // ОБЯЗАНЫ exposed (parity-map:73): bulk + bye зарегистрированы (не 404/405).
        assert_ne!(
            post(
                addr,
                "/api/queue/bulk",
                Some(&origin(addr, "localhost")),
                b"{}"
            )
            .0,
            404,
            "/api/queue/bulk — exposed (parity-map:73)"
        );
        assert_ne!(
            post(addr, "/api/bye", Some(&origin(addr, "localhost")), b"{}").0,
            404,
            "/api/bye — exposed (parity-map:73)"
        );
    }

    #[test]
    fn file_endpoint_serves_sandbox_and_rejects_outside() {
        // /api/file (Dashboard.cs:374–377): внутри output — 200 + байты + Content-Type;
        // вне песочницы / нет файла / нет path — 404; `..` нормализуется ДО проверки
        // (иначе префикс «output» пропускал бы выход наверх — песочница studio-core).
        let f = Fixture::new("file", "");
        let addr = f.spawn_server();

        // Файл ВНУТРИ output (в т.ч. кириллица + пробел в имени — percent-encoding).
        let img = f
            .settings
            .output_root()
            .join("Images")
            .join("коты")
            .join("котик.png");
        fs::create_dir_all(img.parent().expect("родитель")).expect("каталог картинки");
        fs::write(&img, b"fake-png-bytes").expect("запись файла");
        let (status, headers, body) = get(
            addr,
            &format!("/api/file?path={}", url_encode(&img.to_string_lossy())),
        );
        assert_eq!(status, 200, "файл в песочнице — отдаётся");
        assert_eq!(body, b"fake-png-bytes");
        assert_eq!(header(&headers, "content-type"), Some("image/png"));
        assert_eq!(header(&headers, "cache-control"), Some("no-store"));

        // Пробелы в пути (encodeURIComponent — %20; index.html:1027).
        let spaced = f.settings.output_root().join("Images").join("my file.png");
        fs::write(&spaced, b"spaced").expect("запись");
        let (status, _, body) = get(
            addr,
            &format!("/api/file?path={}", url_encode(&spaced.to_string_lossy())),
        );
        assert_eq!(status, 200, "percent-decode пути");
        assert_eq!(body, b"spaced");

        // runs (загрузки) — /api/file разрешает (Dashboard.cs:376: Inside(f, s.RunsDir)).
        let upload = f.settings.runs_dir().join("uploads").join("x.png");
        fs::create_dir_all(upload.parent().expect("родитель")).expect("каталог uploads");
        fs::write(&upload, b"upload").expect("запись");
        let (status, _, _) = get(
            addr,
            &format!("/api/file?path={}", url_encode(&upload.to_string_lossy())),
        );
        assert_eq!(status, 200, "runs — корень /api/file");

        // ФАЙЛ ВНЕ песочницы (другой temp-каталог) — 404 (не 403: оракула нет).
        let outside = tmp_dir("file-outside");
        let secret = outside.join("secret.txt");
        fs::write(&secret, b"secret").expect("запись");
        let (status, _, _) = get(
            addr,
            &format!("/api/file?path={}", url_encode(&secret.to_string_lossy())),
        );
        assert_eq!(status, 404, "вне песочницы — 404 (Dashboard.cs:377)");

        // Обход через `..`: путь НАЧИНАЕТСЯ с output-корня, но сворачивается ВНЕ —
        // 404. Без нормализации full_path (мутация) префикс совпал бы → 200.
        let base = outside
            .file_name()
            .and_then(|s| s.to_str())
            .expect("basename");
        let traversal = format!("{}/output/../../{base}/secret.txt", f.ai_root);
        let (status, _, _) = get(addr, &format!("/api/file?path={}", url_encode(&traversal)));
        assert_eq!(status, 404, "обход песочницы через .. — 404");

        // Внутри, но нет файла → 404 (File.Exists-гейт, Dashboard.cs:376).
        let missing = f.settings.output_root().join("Images/nonexistent.png");
        let (status, _, _) = get(
            addr,
            &format!("/api/file?path={}", url_encode(&missing.to_string_lossy())),
        );
        assert_eq!(status, 404);

        // Без path — 404 (C# `q["path"] ?? ""` → песочница не проходит).
        assert_eq!(get(addr, "/api/file").0, 404);
    }

    #[test]
    fn thumb_endpoint_serves_original_with_cache_header() {
        // /api/thumb (Dashboard.cs:211–221): ASSUMPTION 7.3 — миниатюры не генерируются
        // (Gallery.ThumbAsync отложена; нет image-зависимостей, D-P7-1): отдаётся БАЙТЫ
        // ИСХОДНОГО файла; Cache-Control max-age=86400 — паритет Dashboard.cs:216.
        // Корни — как у C# thumb (Dashboard.cs:214: runs НЕ разрешён).
        let f = Fixture::new("thumb", "");
        let addr = f.spawn_server();
        let img = f.settings.output_root().join("Images").join("tile.png");
        fs::create_dir_all(img.parent().expect("родитель")).expect("каталог");
        fs::write(&img, b"png-bytes").expect("запись");

        let (status, headers, body) = get(
            addr,
            &format!("/api/thumb?path={}", url_encode(&img.to_string_lossy())),
        );
        assert_eq!(status, 200);
        assert_eq!(
            body, b"png-bytes",
            "исходный файл — миниатюра отложена (ASSUMPTION)"
        );
        assert_eq!(header(&headers, "cache-control"), Some("max-age=86400"));
        assert_eq!(header(&headers, "content-type"), Some("image/png"));

        // Вне песочницы → 404.
        let outside = tmp_dir("thumb-outside");
        let secret = outside.join("secret.png");
        fs::write(&secret, b"x").expect("запись");
        let (status, _, _) = get(
            addr,
            &format!("/api/thumb?path={}", url_encode(&secret.to_string_lossy())),
        );
        assert_eq!(status, 404);

        // runs у thumb НЕ разрешён (паритет Dashboard.cs:214 — в отличие от /api/file).
        let upload = f.settings.runs_dir().join("uploads").join("y.png");
        fs::create_dir_all(upload.parent().expect("родитель")).expect("каталог");
        fs::write(&upload, b"y").expect("запись");
        let (status, _, _) = get(
            addr,
            &format!("/api/thumb?path={}", url_encode(&upload.to_string_lossy())),
        );
        assert_eq!(status, 404, "runs — не корень thumb (Dashboard.cs:214)");
    }

    #[test]
    fn bye_accepts_sendbeacon_non_json_body() {
        // /api/bye (parity-map:73 — ОБЯЗАН exposed; index.html:3095 sendBeacon):
        // тело — НЕ JSON («bye», text/plain) — хендлер не разбирает тело как JSON.
        let f = Fixture::new("bye", "");
        let addr = f.spawn_server();
        let (status, _, body) = post(addr, "/api/bye", Some(&origin(addr, "localhost")), b"bye");
        assert_eq!(status, 200);
        assert_eq!(body, b"{}", "ответ — пустой объект (Dashboard.cs:136)");
        // Без Origin — 403 (POST — D-P7-2; браузерный sendBeacon Origin шлёт).
        assert_eq!(post(addr, "/api/bye", None, b"bye").0, 403);
    }

    #[test]
    fn percent_decode_edge_cases() {
        // Query-парсинг: %XX → байт; кривой escape — литерал; + не пробел; UTF-8 lossy.
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("%D0%BA%D0%BE%D1%82"), "кот");
        assert_eq!(percent_decode("%zz"), "%zz", "кривой escape — литерал");
        assert_eq!(percent_decode("100%"), "100%", "% в конце — литерал");
        assert_eq!(percent_decode("a+b"), "a+b", "+ не пробел (QueryString C#)");
        assert_eq!(percent_decode("%F0%9F%90%88"), "🐈", "многобайтовый UTF-8");
        // query_param: имя/значение, повтор, отсутствие.
        assert_eq!(
            query_param("path=%2Fa%20b&w=1", "path").as_deref(),
            Some("/a b")
        );
        assert_eq!(query_param("w=1", "path"), None);
        assert_eq!(
            query_param("path", "path").as_deref(),
            Some(""),
            "значение без = — пусто"
        );
        assert_eq!(query_param("id=abc123", "id").as_deref(), Some("abc123"));
    }
}
