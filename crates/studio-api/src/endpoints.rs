//! Задача 7.3 (фаза 7 «API и мосты») — HTTP-эндпоинты демона студии: бизнес-обработчики
//! поверх [`ReadFacade`] ([`crate::read`]) и HTTP-ядра 7.2 ([`crate::http`]).
//!
//! Скоуп (`phase7_plan.txt`:11–18; parity-map.md:71/73/83):
//!
//! - GET (10): `/api/state?w=1`, `/api/recipes`, `/api/settings`, `/api/queue`,
//!   `/api/queue/state`, `/api/projects`, `/api/version`, `/api/health`, `/api/file?path=`,
//!   `/api/thumb?path=` — данные ТОЛЬКО через фасад (REST не дублирует логику: очередь —
//!   [`studio_queue::JobQueue`], генерация — [`studio_core::build_job`], studio-api/AGENTS.md);
//! - POST (4 на 7.3 + срезы доменов + `/api/free` 7.5): `/api/run`, `/api/queue/cancel`,
//!   `/api/bye`, `/api/queue/bulk`, …, `/api/free`;
//! - ОБЯЗАНЫ exposed: `/api/queue/bulk` + `/api/bye` (parity-map:73 — два FINDING: в
//!   известном whitelist C# их не значилось, но index.html дёргает — 1960/3095);
//! - НЕ выставляются (правило 4, decisions:76–77; ▶ только владелец):
//!   `/api/queue/{start,pause,stopnow,retry,remove,move}`, `/api/webtask`,
//!   `/api/launch`, `/api/action` и прочие C# action-эндпоинты — НЕ регистрируются в
//!   [`Router`] → 405 (GET, whitelist Dashboard.cs:132) / 404 (POST, Dashboard.cs:387–389)
//!   автоматически (router.rs:111–124); Origin-гейт и таймауты — уже в ядре 7.2 (D-P7-2).
//! - ИСКЛЮЧЕНИЕ из правила 4 (задача 7.5, осознанное изменение границы — TODO 7.5):
//!   `POST /api/free` зарегистрирован: C# Mcp.cs:295–297 зовёт его из `free_pc`, а без
//!   action-пути владельца инструмент не портируется. Это НЕ запуск генерации (▶ нет):
//!   отмена идущего прогона + выгрузка + proc-kill по ролям; Origin-гейт POST — как у
//!   всех (D-P7-2). В routes-gate плана маршрут переехал FORBID → POST (гейт читает
//!   FORBID из плана — verify.ps1 не тронут).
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
//! `/api/file` поддерживает один `Range: bytes=…` (A2/B): 206 + `Content-Range`
//! (кусок seek+take, файл целиком не читается) / 416 `bytes */size`; песочница — первой.
//!
//! HTTP-ask-канал (A2-минимум, только бэкенд): `POST /api/ask` ставит pending в
//! [`Guard`] (только [`is_protected`](crate::guard::is_protected); срок — из Settings,
//! кап pending; 202 — без poll-wait), `GET /api/ask[?id=]` — опрос/список,
//! `POST /api/ask/resolve` — решение владельца (Origin-гейт Router, как все POST).
//! Политика deny → 403, never → 200 approved без pending.
//!
//! A2-гейтинг защищённых действий (`/api/run` — действие `run`, `/api/free` —
//! `free_pc`): при политике `ask` без валидного заголовка `X-Ask-Id` (id в статусе
//! `approved`, не истёк, хеш аргументов = телу) действие НЕ выполняется — ставится
//! pending (`actor=http`) и возвращается 202 `{askId, status:"pending", expiresAtMs}`.
//! С валидным заголовком одобрение одноразово consumed
//! ([`Guard::consume_approved_match`]) и действие выполняется как раньше;
//! невалидный/просроченный/отказанный id — 403 без создания нового pending.
//! Политика `never` — без гейта; `deny` — прежний отказ guard check (429).
//! MCP/ACP-мосты гейт не трогает (у них свои ask-пути: elicitation/permission).
//!
//! Демон-интеграция (`run_daemon` studio-cli) — задача 7.4; [`router`] принимает готовый
//! [`Arc`] фасада и годится для теста на ephemeral-порту ([`crate::http::HttpServer::bind`]).

use std::path::Path;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Value, json};
use studio_queue::BulkOp;

use crate::guard::{Block, Guard, PendingAsk, PendingError, Policy, is_protected};
use crate::http::{HttpError, Request, Response, Router};
use crate::read::{ApiError, ReadFacade};

/// Таблица маршрутов 7.3 + health/reviews/voices/dashboard/keep срезы + `/api/free` (7.5) + генератор харнеса (MVP) + HTTP-ask-канал A2: 21 GET + 33 POST = 54 (см. модуль-док).
///
/// Обработчики — замыкания над
/// [`Arc<ReadFacade>`] (фасад Send+Sync: очередь — [`Arc<JobQueue>`], мьютекс studio-queue).
/// Ссылка на `Arc` — владелец (демон 7.4) остаётся владельцем фасада; замыкания клонируют
/// `Arc` себе (`'static` для потоков обработчиков).
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn router(facade: &Arc<ReadFacade>) -> Router {
    // Охрана вызовов (7.9): Guard фасада (один слой на процесс демона — счётчик сбоев
    // аудита виден health-снимку; раньше роутер создавал свой экземпляр).
    let guard = facade.guard();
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
        .get("/api/services", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_services(&f, req))
        })
        .get("/api/reviews", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_reviews_list(&f, req))
        })
        .get("/api/voices", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_voices_list(&f, req))
        })
        .get("/api/dict", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_dict_list(&f, req))
        })
        .get("/api/history", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_history(&f, req))
        })
        .get("/api/library", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_library(&f, req))
        })
        .get("/api/keep/info", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_keep_info(&f, req))
        })
        .get("/api/cleanup", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_cleanup(&f, req))
        })
        .get("/api/meta", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_meta(&f, req))
        })
        .get("/api/refine/info", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_refine_info(&f, req))
        })
        .get("/api/file", {
            let f = Arc::clone(facade);
            move |req| handle_file(&f, req)
        })
        .get("/api/thumb", {
            let f = Arc::clone(facade);
            move |req| handle_thumb(&f, req)
        })
        // ── HTTP-ask-канал (A2-минимум, бэкенд): опрос статуса/список pending.
        // GET — без Origin-гейта, как все GET (D-P7-2); resolve — POST ниже.
        .get("/api/ask", {
            let g = Arc::clone(&guard);
            move |req| handle_ask_status(&g, req)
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
        .post("/api/reviews/create", {
            let f = Arc::clone(facade);
            move |req| handle_review_create(&f, req)
        })
        .post("/api/reviews/pair", {
            let f = Arc::clone(facade);
            move |req| handle_review_pair(&f, req)
        })
        .post("/api/reviews/item", {
            let f = Arc::clone(facade);
            move |req| handle_review_item(&f, req)
        })
        .post("/api/reviews/match", {
            let f = Arc::clone(facade);
            move |req| handle_review_match(&f, req)
        })
        .post("/api/reviews/decide", {
            let f = Arc::clone(facade);
            move |req| handle_review_decide(&f, req)
        })
        .post("/api/reviews/reopen", {
            let f = Arc::clone(facade);
            move |req| handle_review_reopen(&f, req)
        })
        .post("/api/voices/add", {
            let f = Arc::clone(facade);
            move |req| handle_voice_add(&f, req)
        })
        .post("/api/voices/update", {
            let f = Arc::clone(facade);
            move |req| handle_voice_update(&f, req)
        })
        .post("/api/voices/delete", {
            let f = Arc::clone(facade);
            move |req| handle_voice_delete(&f, req)
        })
        .post("/api/dict/set", {
            let f = Arc::clone(facade);
            move |req| handle_dict_set(&f, req)
        })
        .post("/api/dict/delete", {
            let f = Arc::clone(facade);
            move |req| handle_dict_delete(&f, req)
        })
        .post("/api/dict/prepare", {
            let f = Arc::clone(facade);
            move |req| handle_dict_prepare(&f, req)
        })
        .post("/api/settings", {
            let f = Arc::clone(facade);
            move |req| handle_settings_post(&f, req)
        })
        .post("/api/projects/add", {
            let f = Arc::clone(facade);
            move |req| handle_project_add(&f, req)
        })
        .post("/api/projects/update", {
            let f = Arc::clone(facade);
            move |req| handle_project_update(&f, req)
        })
        .post("/api/projects/activate", {
            let f = Arc::clone(facade);
            move |req| handle_project_activate(&f, req)
        })
        .post("/api/projects/delete", {
            let f = Arc::clone(facade);
            move |req| handle_project_delete(&f, req)
        })
        .post("/api/upload", {
            let f = Arc::clone(facade);
            move |req| handle_upload(&f, req)
        })
        .post("/api/open", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_open(&f, req))
        })
        .post("/api/keep", {
            let f = Arc::clone(facade);
            move |req| handle_keep_set(&f, req)
        })
        .post("/api/trash", {
            let f = Arc::clone(facade);
            move |req| Ok(handle_trash(&f, req))
        })
        .post("/api/cleanup/apply", {
            let f = Arc::clone(facade);
            move |req| handle_cleanup_apply(&f, req)
        })
        .post("/api/refine", {
            let f = Arc::clone(facade);
            move |req| handle_refine(&f, req)
        })
        // ── 7.5: /api/free — осознанное исключение из FORBID правила 4 (см. модуль-док):
        // путь инструмента free_pc (Mcp.cs:295–297), НЕ запуск. Origin — гейт Router.
        .post("/api/free", {
            let f = Arc::clone(facade);
            let g = Arc::clone(&guard);
            move |req| handle_free(&f, &g, req)
        })
        // ── Генератор харнеса (MVP, без C#-аналога): промпт по идее, манифест,
        // запись только apply-вызовом внутри AiRoot. Origin-гейт — Router (D-P7-2).
        .get("/api/harness-skills", {
            let f = Arc::clone(facade);
            move |_req| harness_result(f.harness_skills(), |skills| json!({ "skills": skills }))
        })
        .get("/api/models", {
            let f = Arc::clone(facade);
            move |_req| harness_result(f.models_registry(), |registry| json!(registry))
        })
        .post("/api/prompt-generate", {
            let f = Arc::clone(facade);
            move |req| handle_prompt_generate(&f, req)
        })
        .post("/api/harness-manifest", {
            let f = Arc::clone(facade);
            move |req| handle_harness_manifest(&f, req)
        })
        .post("/api/harness-apply", {
            let f = Arc::clone(facade);
            move |req| handle_harness_apply(&f, req)
        })
        .post("/api/harness-export", {
            let f = Arc::clone(facade);
            move |req| handle_harness_export(&f, req)
        })
        .post("/api/file/write", {
            let f = Arc::clone(facade);
            move |req| handle_file_write(&f, req)
        })
        // ── HTTP-ask-канал (A2-минимум): постановка pending + решение владельца.
        // Оба POST — Origin-гейт Router (D-P7-2), как у всех POST.
        .post("/api/ask", {
            let g = Arc::clone(&guard);
            move |req| handle_ask_create(&g, req)
        })
        .post("/api/ask/resolve", {
            let g = Arc::clone(&guard);
            move |req| handle_ask_resolve(&g, req)
        })
}

/// Ответ генератора харнеса: невалид/LLM недоступен — 400 `{error}` (как соседние
/// 400 review/dict), конфликт файлов без force — 409 `{error, conflicts}`.
fn harness_result<T: serde::Serialize>(
    result: Result<T, crate::read::ApiError>,
    ok_body: impl Fn(T) -> Value,
) -> Result<Response, HttpError> {
    match result {
        Ok(value) => Ok(Response::json(200, &ok_body(value))),
        Err(crate::read::ApiError::HarnessConflict(conflicts)) => Ok(Response::json(
            409,
            &json!({
                "error": format!("файлы уже существуют (нужен force): {}", conflicts.join(", ")),
                "conflicts": conflicts,
            }),
        )),
        Err(crate::read::ApiError::Harness(message)) => {
            Ok(Response::json(400, &json!({ "error": message })))
        }
        Err(err) => Err(HttpError::Internal(format!("генератор харнеса: {err}"))),
    }
}

/// `POST /api/prompt-generate` {idea, kind?} → {prompt} (MVP; LLM недоступен — 400
/// с причиной, в очередь ничего не ставится).
fn handle_prompt_generate(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let idea = body.get("idea").and_then(Value::as_str).unwrap_or_default();
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or("task");
    harness_result(
        f.generate_prompt(idea, kind),
        |prompt| json!({ "prompt": prompt }),
    )
}

/// `POST /api/harness-manifest` `{project_kind, skills[]}` → `{files:[{path,content}]}`.
fn handle_harness_manifest(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let project_kind = body
        .get("project_kind")
        .and_then(Value::as_str)
        .unwrap_or("generic");
    let mut skills: Vec<String> = Vec::new();
    if let Some(items) = body.get("skills").and_then(Value::as_array) {
        for item in items {
            let Some(name) = item.as_str() else {
                return Ok(Response::json(
                    400,
                    &json!({ "error": "skills — массив строк с именами скиллов" }),
                ));
            };
            skills.push(name.to_string());
        }
    }
    harness_result(f.harness_manifest(project_kind, &skills), |files| {
        json!({
            "files": files
                .iter()
                .map(|(path, content)| json!({ "path": path, "content": content }))
                .collect::<Vec<_>>(),
        })
    })
}

/// `POST /api/harness-apply` `{target_dir, files, force}` → `{written:[...]}`
/// (запись только внутри `AiRoot` — песочница фасада; конфликт без `force` — 409).
fn handle_harness_apply(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let target_dir = body
        .get("target_dir")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let force = body.get("force").and_then(Value::as_bool).unwrap_or(false);
    let files = match manifest_files(&body) {
        Ok(files) => files,
        Err(response) => return Ok(response),
    };
    harness_result(
        f.apply_harness(target_dir, &files, force),
        |written| json!({ "written": written }),
    )
}

/// `POST /api/harness-export` `{target_dir, name, files}` → `{path, bytes}`:
/// детерминированный zip манифеста внутри `AiRoot` (H7).
fn handle_harness_export(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let target_dir = body
        .get("target_dir")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("harness");
    let files = match manifest_files(&body) {
        Ok(files) => files,
        Err(response) => return Ok(response),
    };
    harness_result(
        f.export_harness(target_dir, name, &files),
        |(path, bytes)| json!({ "path": path, "bytes": bytes }),
    )
}

/// `POST /api/file/write` `{path, content, force}` → `{path, bytes}`:
/// «создать любой файл» текстового типа внутри `AiRoot` (H10).
fn handle_file_write(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let path = body.get("path").and_then(Value::as_str).unwrap_or_default();
    let content = body
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let force = body.get("force").and_then(Value::as_bool).unwrap_or(false);
    harness_result(
        f.write_any_file(path, content, force),
        |bytes| json!({ "path": path, "bytes": bytes }),
    )
}

/// Пары `{path, content}` из тела запроса (общий разбор `apply`/`export`);
/// ошибка формы — готовый ответ 400.
fn manifest_files(
    body: &serde_json::Map<String, Value>,
) -> Result<Vec<(String, String)>, Response> {
    let mut files: Vec<(String, String)> = Vec::new();
    if let Some(items) = body.get("files").and_then(Value::as_array) {
        for item in items {
            match (
                item.get("path").and_then(Value::as_str),
                item.get("content").and_then(Value::as_str),
            ) {
                (Some(path), Some(content)) => files.push((path.to_string(), content.to_string())),
                _ => {
                    return Err(Response::json(
                        400,
                        &json!({ "error": "files — массив объектов {path, content}" }),
                    ));
                }
            }
        }
    }
    Ok(files)
}

/// `/api/refine/info?path=` — «Доработать» 3D: из чего сделан GLB и что советуем
/// поправить (Dashboard.cs:307–308; ошибки — объектом {error}, статус всегда 200).
fn handle_refine_info(f: &ReadFacade, req: &Request) -> Response {
    let path = query_param(req.query(), "path").unwrap_or_default();
    Response::json(200, &f.refine_info(&path))
}

/// `POST /api/refine` — задача доработки в очередь: только размер / детализация /
/// правки вида (Dashboard.cs:310–355; ошибка ветки — 409 + {error, how, id}).
fn handle_refine(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let out = f.refine_task(&body);
    let status = if out.error.is_none() { 200 } else { 409 };
    Ok(Response::json(
        status,
        &serde_json::json!({ "error": out.error, "how": out.how, "id": out.id }),
    ))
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

/// `/api/health` — жив + очередь + (если cli-refresher уже наполнил снимок)
/// индикаторы ПК/движков по Health.cs. Снимок приносит cli поверх studio-proc
/// (граница api→proc запрещена — decisions:85–87); нет снимка — только
/// минимальный ответ 7.3 (совместимость формы). Не `Result` (см. `handle_version`).
fn handle_health(f: &ReadFacade, _req: &Request) -> Response {
    let snap = f.queue_snapshot();
    let mut body = json!({
        "ok": true,
        "queue": {
            "running": snap.running,
            "waiting": snap.counts.waiting,
            "paused": snap.counts.paused,
            "items": snap.rows.len(),
        },
    });
    if let Some(health) = f.health_snapshot() {
        let settings = f.settings();
        let indicators = crate::health::indicators(&health, &settings, snap.running);
        body["indicators"] = serde_json::to_value(&indicators).unwrap_or(serde_json::Value::Null);
        body["snapshot"] = serde_json::to_value(&health).unwrap_or(serde_json::Value::Null);
    }
    Response::json(200, &body)
}

/// `/api/services` — карточки служб «Что работает» (C# `ServicesAsync`):
/// генератор/переписчик/голос/прочие процессы по снимку health.
/// Нет снимка — карточки-состояния `nodata` (честно, не выдуманные данные).
fn handle_services(f: &ReadFacade, _req: &Request) -> Response {
    let settings = f.settings();
    let value = match f.health_snapshot() {
        Some(snapshot) => serde_json::to_value(crate::health::service_cards(&snapshot, &settings))
            .unwrap_or(serde_json::Value::Null),
        None => serde_json::Value::Array(
            ["Генератор · ComfyUI", "Переписчик", "Голос · Qwen3-TTS"]
                .iter()
                .map(|name| {
                    json!({
                        "key": "nodata", "name": name, "state": "nodata",
                        "stateText": "нет данных", "detail": "Снимок health ещё не собран — демон наполняет его по расписанию health_cache_sec.",
                        "pid": null, "ramMb": null,
                    })
                })
                .collect(),
        ),
    };
    Response::json(200, &value)
}

/// Результат review-операции: отказ фасада — 400 с причиной дословно
/// (C# `ArgumentException` → тело ошибки Dashboard), успех — тело `value`.
fn review_result(result: Result<Value, crate::read::ApiError>) -> Result<Response, HttpError> {
    match result {
        Ok(value) => Ok(Response::json(200, &value)),
        Err(crate::read::ApiError::Review(message)) => {
            Ok(Response::json(400, &json!({ "error": message })))
        }
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

fn review_id_param(req: &Request) -> Result<String, HttpError> {
    query_param(req.query(), "id")
        .filter(|id| !id.is_empty())
        .ok_or_else(|| HttpError::BadRequest("нужен параметр id".to_owned()))
}

/// `GET /api/reviews` — полные документы карточек (C# `Reviews.List`):
/// открытые сверху, внутри — новые первыми; битые файлы пропускаются (catch).
fn handle_reviews_list(f: &ReadFacade, _req: &Request) -> Response {
    let mut docs: Vec<Value> = Vec::new();
    for card in f.reviews() {
        if card.broken.is_some() {
            continue;
        }
        if let Ok(doc) = f.review_detail(&card.file) {
            docs.push(doc);
        }
    }
    docs.sort_by(|a, b| {
        let open = |doc: &Value| doc.get("status").and_then(Value::as_str) == Some("open");
        open(b).cmp(&open(a)).then_with(|| {
            b.get("created")
                .and_then(Value::as_str)
                .unwrap_or("")
                .cmp(a.get("created").and_then(Value::as_str).unwrap_or(""))
        })
    });
    Response::json(200, &Value::Array(docs))
}

/// `POST /api/reviews/create` — создать карточку (Dashboard.cs:165); ответ `{id}`.
fn handle_review_create(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = Value::Object(req.json_object()?);
    review_result(f.review_create(body).map(|id| json!({ "id": id })))
}

/// `POST /api/reviews/pair?id=&i=` — оценка пары (Dashboard.cs:166).
fn handle_review_pair(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    let index: usize = query_param(req.query(), "i")
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(0);
    let body = Value::Object(req.json_object()?);
    review_result(f.review_set_pair(&id, index, &body).map(|()| json!({})))
}

/// `POST /api/reviews/item?id=&item=` — оценка элемента набора (Dashboard.cs:170).
fn handle_review_item(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    let item_id = query_param(req.query(), "item")
        .filter(|item| !item.is_empty())
        .ok_or_else(|| HttpError::BadRequest("нужен параметр item".to_owned()))?;
    let body = Value::Object(req.json_object()?);
    review_result(f.review_set_item(&id, &item_id, &body).map(|()| json!({})))
}

/// `POST /api/reviews/match?id=` — ответ викторины (Dashboard.cs:171).
fn handle_review_match(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    let body = Value::Object(req.json_object()?);
    review_result(f.review_match(&id, &body))
}

/// `POST /api/reviews/decide?id=` — итоговое решение (Dashboard.cs:167).
fn handle_review_decide(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    let body = Value::Object(req.json_object()?);
    review_result(f.review_decide(&id, &body).map(|()| json!({})))
}

/// `POST /api/reviews/reopen?id=` — вернуть в работу (Dashboard.cs:168).
fn handle_review_reopen(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    review_result(f.review_reopen(&id).map(|()| json!({})))
}

/// `GET /api/history` — история запусков (Dashboard.cs:138,506–520).
fn handle_history(f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &Value::Array(f.history()))
}

/// `GET /api/library` — галерея файлов output (Dashboard.cs:139,633–670;
/// штампы Keep — после домена Keep, пока keep=false).
fn handle_library(f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &Value::Array(f.library()))
}

/// `POST /api/settings` — сохранить подмножество настроек (Dashboard.cs:270–272,481–488);
/// ответ — то же подмножество после сохранения.
fn handle_settings_post(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = Value::Object(req.json_object()?);
    match f.save_settings_subset(&body) {
        Ok(subset) => Ok(Response::json(200, &subset)),
        Err(crate::read::ApiError::Settings(message)) => Ok(Response::json(
            500,
            &json!({ "error": message.to_string() }),
        )),
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `POST /api/projects/add` — {error, id} (Dashboard.cs:184).
fn handle_project_add(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = Value::Object(req.json_object()?);
    match f.project_add(&body) {
        Ok((error, id)) => Ok(Response::json(200, &json!({ "error": error, "id": id }))),
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `POST /api/projects/update?id=` — {error} (Dashboard.cs:185).
fn handle_project_update(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = query_param(req.query(), "id").unwrap_or_default();
    let body = Value::Object(req.json_object()?);
    match f.project_update(&id, &body) {
        Ok(error) => Ok(Response::json(200, &json!({ "error": error }))),
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `POST /api/projects/activate?id=` — {error} (Dashboard.cs:186).
fn handle_project_activate(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = query_param(req.query(), "id").unwrap_or_default();
    match f.project_activate(&id) {
        Ok(error) => Ok(Response::json(200, &json!({ "error": error }))),
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `POST /api/projects/delete?id=` — {error} (Dashboard.cs:187–189).
fn handle_project_delete(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = query_param(req.query(), "id").unwrap_or_default();
    match f.project_delete(&id) {
        Ok(error) => Ok(Response::json(200, &json!({ "error": error }))),
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `POST /api/upload?name=` — тело запроса → `runs\uploads\<stamp>_<name>` (Dashboard.cs:366–373).
fn handle_upload(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let name = query_param(req.query(), "name").unwrap_or_else(|| "image.png".to_owned());
    match f.save_upload(&name, req.body()) {
        Ok(path) => Ok(Response::json(
            200,
            &json!({ "path": path.to_string_lossy() }),
        )),
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `POST /api/open?path=` — открыть в Проводнике (Dashboard.cs:361–365):
/// только внутри output или файлы своих библиотек (песочница); ответ всегда `{}`.
fn handle_open(f: &ReadFacade, req: &Request) -> Response {
    let target = query_param(req.query(), "path")
        .unwrap_or_else(|| f.settings().output_root().to_string_lossy().into_owned());
    if f.open_allowed(&target) {
        let arg = if Path::new(&target).exists() {
            format!("/select,\"{target}\"")
        } else {
            format!("\"{target}\"")
        };
        let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
    }
    Response::json(200, &json!({}))
}

/// `GET /api/keep/info` — сводка штампов (Dashboard.cs:252–259).
fn handle_keep_info(f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &f.keep_info())
}

/// `POST /api/keep` — штамп «★ Важно»: {path, on} → {ok} / {ok:false,error} (Dashboard.cs:245–251).
fn handle_keep_set(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let path = body.get("path").and_then(Value::as_str).unwrap_or("");
    let on = body.get("on").and_then(Value::as_bool).unwrap_or(true);
    match f.keep_set(path, on) {
        Ok(ok) => Ok(Response::json(200, &json!({ "ok": ok }))),
        Err(err) => Ok(Response::json(
            200,
            &json!({ "ok": false, "error": err.to_string() }),
        )),
    }
}

/// `POST /api/trash?path=` — «в Корзину» из галереи (Dashboard.cs:260–269);
/// в Rust — перенос в `_trash-auto` (восстановимо, галерея скрывает).
fn handle_trash(f: &ReadFacade, req: &Request) -> Response {
    let path = query_param(req.query(), "path").unwrap_or_default();
    let trashed = f.gallery_trash(&[path]) > 0;
    Response::json(200, &json!({ "ok": trashed }))
}

/// `GET /api/cleanup` — кандидаты уборки (Dashboard.cs:229, Gallery.Cleanup).
fn handle_cleanup(f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &f.gallery_cleanup())
}

/// `POST /api/cleanup/apply` — убрать выбранное (Dashboard.cs:238–244) → {trashed}.
fn handle_cleanup_apply(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let paths: Vec<String> =
        body.get("paths")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, |arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            });
    let trashed = f.gallery_trash(&paths);
    Ok(Response::json(200, &json!({ "trashed": trashed })))
}

/// `GET /api/meta?path=` — промпт/описание файла (Dashboard.cs:222–228).
fn handle_meta(f: &ReadFacade, req: &Request) -> Response {
    let path = query_param(req.query(), "path").unwrap_or_default();
    let allowed = f.allowed_output_file(&path, false).is_some()
        || f.voice_allows(&path)
        || f.review_allows(&path);
    let (text, source) = if allowed {
        f.gallery_meta(&path).map_or_else(
            || (Value::Null, Value::Null),
            |(text, source)| (json!(text), json!(source)),
        )
    } else {
        (Value::Null, Value::Null)
    };
    Response::json(200, &json!({ "text": text, "source": source }))
}

/// Результат dict-операции: отказ — 400 с причиной дословно (см. `review_result`).
fn dict_result(result: Result<Value, crate::read::ApiError>) -> Result<Response, HttpError> {
    match result {
        Ok(value) => Ok(Response::json(200, &value)),
        Err(crate::read::ApiError::Dict(message)) => {
            Ok(Response::json(400, &json!({ "error": message })))
        }
        Err(err) => Err(HttpError::Internal(err.to_string())),
    }
}

/// `GET /api/voices` — библиотека голосов (Voices.List): документы + id из имени файла.
fn handle_voices_list(f: &ReadFacade, _req: &Request) -> Response {
    let docs: Vec<Value> = f
        .voices_list()
        .iter()
        .map(|(id, voice)| {
            let mut doc = serde_json::to_value(voice).unwrap_or(Value::Null);
            if let Some(obj) = doc.as_object_mut() {
                obj.insert("id".to_owned(), json!(id));
            }
            doc
        })
        .collect();
    Response::json(200, &Value::Array(docs))
}

/// `POST /api/voices/add` — добавить голос (Dashboard.cs:142–148: дубль отдаёт существующий id).
fn handle_voice_add(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = Value::Object(req.json_object()?);
    dict_result(
        f.voice_add(body)
            .map(|(id, existed)| json!({ "id": id, "existed": existed })),
    )
}

/// `POST /api/voices/update?id=` — правка голоса из окна (Voices.Update).
fn handle_voice_update(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    let body = Value::Object(req.json_object()?);
    dict_result(f.voice_update(&id, &body).map(|()| json!({})))
}

/// `POST /api/voices/delete?id=` — убрать голос (Voices.Delete).
fn handle_voice_delete(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let id = review_id_param(req)?;
    dict_result(f.voice_delete(&id).map(|()| json!({})))
}

/// `GET /api/dict` — словарь озвучки (Dict.List): stress + replace отсортированно.
fn handle_dict_list(f: &ReadFacade, _req: &Request) -> Response {
    Response::json(200, &f.dict_list())
}

/// `POST /api/dict/set` — добавить слово (Dashboard.cs:152–157: всегда 200, error в теле).
fn handle_dict_set(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let kind = body.get("kind").and_then(Value::as_str).unwrap_or("stress");
    let word = body.get("word").and_then(Value::as_str).unwrap_or("");
    let value = body.get("value").and_then(Value::as_str).unwrap_or("");
    let error = match f.dict_set(kind, word, value) {
        Ok(()) => Value::Null,
        Err(crate::read::ApiError::Dict(message)) => json!(message),
        Err(err) => return Err(HttpError::Internal(err.to_string())),
    };
    Ok(Response::json(200, &json!({ "error": error })))
}

/// `POST /api/dict/delete?kind=&word=` — удалить слово (Dict.Delete).
fn handle_dict_delete(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let kind = query_param(req.query(), "kind").unwrap_or_else(|| "stress".to_owned());
    let word = query_param(req.query(), "word").unwrap_or_default();
    dict_result(f.dict_delete(&kind, &word).map(|()| json!({})))
}

/// `POST /api/dict/prepare` — как диктор прочитает текст (Dict.PrepareAsync).
fn handle_dict_prepare(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let text = body.get("text").and_then(Value::as_str).unwrap_or("");
    let format = body.get("format").and_then(Value::as_str).unwrap_or("plus");
    dict_result(f.dict_prepare(text, format))
}

/// `/api/file?path=` — показать результат в галерее (Dashboard.cs:374–377): файл из
/// песочницы результатов (output-корни + runs; [`ReadFacade::allowed_output_file`]),
/// вне песочницы / не существует → 404.
fn handle_file(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    serve_result_file(f, req, true, "no-store")
}

/// `/api/thumb?path=` — превью плитки галереи (Dashboard.cs:211–221).
///
/// Миниатюра — `Gallery.ThumbAsync` (`ReadFacade::gallery_thumb`): JPEG 360px
/// картинкам, WebP — видео, волна — звуку, кэш в `<AiRoot>/scratch/ais-thumbs`
/// по пути+mtime; нет файла или ffmpeg не сделал — 404. `Cache-Control: max-age=86400` —
/// паритет Dashboard.cs:216. Корни песочницы — как у C# thumb (Dashboard.cs:214: runs НЕ
/// разрешён, в отличие от `/api/file`).
fn handle_thumb(f: &ReadFacade, req: &Request) -> Result<Response, HttpError> {
    // Миниатюра галереи: разрешён (output/голоса/сравнения) → Gallery.ThumbAsync
    // (кэш в dev-cache), иначе 404 (Dashboard.cs:211–221).
    let path = query_param(req.query(), "path").unwrap_or_default();
    let allowed = f.allowed_output_file(&path, false).is_some()
        || f.voice_allows(&path)
        || f.review_allows(&path);
    if !allowed {
        return Err(HttpError::NotFound(path));
    }
    let Some(thumb) = f.gallery_thumb(&path) else {
        return Err(HttpError::NotFound(path));
    };
    let body = std::fs::read(&thumb)
        .map_err(|e| HttpError::Internal(format!("не удалось прочитать миниатюру: {e}")))?;
    Ok(Response::bytes(
        200,
        content_type_for(&thumb),
        "max-age=86400",
        body,
    ))
}

// ─────────────────────────────── HTTP-ask-канал (A2-минимум) ───────────────────────────────
//
// Схема (бэкенд; UI-промпт — волна интегратора; CLI-poll — studio-cli `ask`):
// гейт ask встроен в защищённые действия `/api/run`/`/api/free` ([`ask_gate`]):
//   POST /api/ask {actor?, action, args?}  → 202 {id, status:"pending", ...} (политика ask)
//                                          → 200 {id:null, status:"approved"} (never)
//                                          → 403 {error} (deny) / 400 (не protected) / 429 (кап)
//   GET  /api/ask?id=                      → 200 снимок статуса / 404
//   GET  /api/ask                          → 200 {pending:[...]} (список владельцу)
//   POST /api/ask/resolve {id, decision}   → 200 снимок / 404 / 409 (уже решён/истёк)
// Постановка НЕ ждёт решения (202 сразу): срок ожидания (120 с по умолчанию) больше
// бюджета обработчика — синхронный poll-wait в handler-потоке дал бы 503.

/// Снимок ask-запроса → JSON (форма [`PendingAsk`]).
fn ask_json(ask: &PendingAsk) -> Result<Value, HttpError> {
    serde_json::to_value(ask).map_err(|e| HttpError::Internal(format!("сериализация ask: {e}")))
}

/// Гейт политики `ask` для защищённого HTTP-действия (A2): `Ok(None)` — действие
/// можно выполнять; `Ok(Some(resp))` — готовый ответ вместо выполнения.
/// Политика `never` — пропуск; `deny` здесь не виден (отсечён прежним guard check
/// вызывающего хендлера — 429, не ломаем). Заголовок `X-Ask-Id` пуст/отсутствует →
/// новый pending (`actor=http`) + 202 `{askId, status:"pending", expiresAtMs}`;
/// заголовок есть → одноразовая проверка одобрения
/// [`Guard::consume_approved_match`] (approved + срок + действие + хеш аргументов):
/// валиден — пропуск (одобрение consumed), нет — 403 `{error, askId, status}`
/// без создания нового pending и без выполнения.
fn ask_gate(
    guard: &Guard,
    req: &Request,
    action: &str,
    args: &Value,
) -> Result<Option<Response>, HttpError> {
    if !is_protected(action) || guard.policy() != Policy::Ask {
        return Ok(None);
    }
    if let Some(id) = req
        .header("x-ask-id")
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return match guard.consume_approved_match("http", id, action, args) {
            Ok(_) => Ok(None),
            Err(err) => Ok(Some(Response::json(
                403,
                &json!({
                    "error": err.to_string(),
                    "askId": id,
                    "status": err.status_str(),
                }),
            ))),
        };
    }
    match guard.create_pending("http", "http", action, args) {
        Ok(ask) => Ok(Some(Response::json(
            202,
            &json!({
                "askId": ask.id,
                "status": "pending",
                "expiresAtMs": ask.expires_at_ms,
            }),
        ))),
        Err(PendingError::Full) => Ok(Some(Response::json(
            429,
            &json!({ "error": PendingError::Full.to_string() }),
        ))),
        Err(err) => Err(HttpError::Internal(format!("ask: {err}"))),
    }
}

/// `POST /api/ask` {actor?, action, args?} — поставить запрос разрешения (только
/// защищённые действия [`is_protected`]; незащищённые — без канала, 400).
fn handle_ask_create(guard: &Guard, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let action = body
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if action.is_empty() {
        return Ok(Response::json(
            400,
            &json!({ "error": "action обязателен" }),
        ));
    }
    if !is_protected(&action) {
        return Ok(Response::json(
            400,
            &json!({ "error": format!("действие «{action}» не защищённое — канал ask не нужен") }),
        ));
    }
    let actor = body
        .get("actor")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .unwrap_or("http")
        .to_owned();
    let args = body.get("args").cloned().unwrap_or_else(|| json!({}));
    match guard.policy() {
        Policy::Deny => Ok(Response::json(
            403,
            &json!({ "error": Block::Denied.to_string(), "status": "denied" }),
        )),
        Policy::Never => Ok(Response::json(
            200,
            &json!({ "id": Value::Null, "status": "approved", "action": action }),
        )),
        Policy::Ask => match guard.create_pending("http", &actor, &action, &args) {
            Ok(ask) => Ok(Response::json(202, &ask_json(&ask)?)),
            Err(PendingError::Full) => Ok(Response::json(
                429,
                &json!({ "error": PendingError::Full.to_string() }),
            )),
            Err(err) => Err(HttpError::Internal(format!("ask: {err}"))),
        },
    }
}

/// `GET /api/ask?id=` — опрос статуса одного запроса; без id — список висящих
/// (`{pending:[...]}`) для окна владельца. GET — как все GET без Origin-гейта (D-P7-2).
fn handle_ask_status(guard: &Guard, req: &Request) -> Result<Response, HttpError> {
    match query_param(req.query(), "id") {
        Some(id) if !id.is_empty() => match guard.pending_ask(&id) {
            Some(ask) => Ok(Response::json(200, &ask_json(&ask)?)),
            None => Ok(Response::json(
                404,
                &json!({ "error": format!("запроса разрешения «{id}» нет"), "id": id }),
            )),
        },
        _ => {
            let pending: Result<Vec<Value>, HttpError> =
                guard.list_pending_asks().iter().map(ask_json).collect();
            Ok(Response::json(200, &json!({ "pending": pending? })))
        }
    }
}

/// `POST /api/ask/resolve` {id, decision:"allow"|"deny"} — решение владельца.
/// Origin-гейт — Router (D-P7-2); окно владельца ходит с localhost-Origin allowlist.
/// Истёкший запрос одобрить нельзя (409 + `expired`, fail-closed).
fn handle_ask_resolve(guard: &Guard, req: &Request) -> Result<Response, HttpError> {
    let body = req.json_object()?;
    let id = body
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if id.is_empty() {
        return Ok(Response::json(400, &json!({ "error": "id обязателен" })));
    }
    let allow = match body.get("decision").and_then(Value::as_str) {
        Some("allow" | "approve" | "approved" | "yes") => true,
        Some("deny" | "reject" | "denied" | "no") => false,
        _ => {
            return Ok(Response::json(
                400,
                &json!({ "error": "decision — allow или deny" }),
            ));
        }
    };
    match guard.resolve_pending("http", &id, allow) {
        Ok(ask) => Ok(Response::json(200, &ask_json(&ask)?)),
        Err(PendingError::NotFound) => Ok(Response::json(
            404,
            &json!({ "error": PendingError::NotFound.to_string(), "id": id }),
        )),
        Err(PendingError::AlreadyResolved(status)) => Ok(Response::json(
            409,
            &json!({
                "error": PendingError::AlreadyResolved(status).to_string(),
                "id": id,
                "status": status.as_str(),
            }),
        )),
        Err(PendingError::Expired) => Ok(Response::json(
            409,
            &json!({
                "error": PendingError::Expired.to_string(),
                "id": id,
                "status": "expired",
            }),
        )),
        Err(err) => Err(HttpError::Internal(format!("ask resolve: {err}"))),
    }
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
    // Range (A2/B): один диапазон `bytes=…` — seek+take только кусок (весь файл в
    // память не читается); без Range — прежняя отдача целиком. Песочница выше — общая.
    let size = std::fs::metadata(&full)
        .map_err(|e| HttpError::Internal(format!("размер файла: {e}")))?
        .len();
    if let Some(range) = req.header("range") {
        return serve_file_range(&full, size, range, cache_control);
    }
    let body = std::fs::read(&full)
        .map_err(|e| HttpError::Internal(format!("не удалось прочитать файл: {e}")))?;
    Ok(
        Response::bytes(200, content_type_for(&full), cache_control, body)
            .with_header("Accept-Ranges", "bytes"),
    )
}

/// Отдача одного диапазона файла: 206 + `Content-Range` (кусок — seek+take, не весь
/// файл) либо 416 + `Content-Range: bytes */size` на невалидный/неудовлетворимый Range.
fn serve_file_range(
    full: &Path,
    size: u64,
    range: &str,
    cache_control: &str,
) -> Result<Response, HttpError> {
    use std::io::{Read, Seek, SeekFrom};
    let Some((start, end)) = parse_range(range, size) else {
        let body = serde_json::to_vec(&json!({
            "error": format!("диапазон «{range}» вне файла или некорректен"),
        }))
        .unwrap_or_default();
        return Ok(
            Response::bytes(416, "application/json; charset=utf-8", "no-store", body)
                .with_header("Content-Range", &format!("bytes */{size}"))
                .with_header("Accept-Ranges", "bytes"),
        );
    };
    let count = end - start + 1;
    let mut file = std::fs::File::open(full)
        .map_err(|e| HttpError::Internal(format!("не удалось открыть файл: {e}")))?;
    file.seek(SeekFrom::Start(start))
        .map_err(|e| HttpError::Internal(format!("позиционирование в файле: {e}")))?;
    let mut body = Vec::new();
    file.take(count)
        .read_to_end(&mut body)
        .map_err(|e| HttpError::Internal(format!("не удалось прочитать диапазон: {e}")))?;
    if body.len() as u64 != count {
        // Файл усох между metadata и чтением — честная ошибка вместо битого Content-Range.
        return Err(HttpError::Internal(
            "файл изменился во время чтения диапазона".to_owned(),
        ));
    }
    Ok(
        Response::bytes(206, content_type_for(full), cache_control, body)
            .with_header("Content-Range", &format!("bytes {start}-{end}/{size}"))
            .with_header("Accept-Ranges", "bytes"),
    )
}

/// Разбор одного `Range: bytes=…` в включительные `(start, end)` для файла размером
/// `size`: `start-end`, `start-` (открытый конец), `-suffix` (последние N байт).
/// `None` — невалиден/неудовлетворим (→ 416): чужая единица, несколько диапазонов,
/// нечисла, `end < start`, `start >= size`, суффикс 0, пустой файл.
fn parse_range(raw: &str, size: u64) -> Option<(u64, u64)> {
    let text = raw.trim();
    let (unit, spec) = text.split_once('=')?;
    if !unit.trim().eq_ignore_ascii_case("bytes") {
        return None;
    }
    let spec = spec.trim();
    if spec.contains(',') {
        return None; // один диапазон (multi-range не поддержан — 416, не молча 200)
    }
    let (a, b) = spec.split_once('-')?;
    let (a, b) = (a.trim(), b.trim());
    if a.is_empty() && b.is_empty() {
        return None;
    }
    let number = |s: &str| -> Option<u64> {
        if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        s.parse::<u64>().ok()
    };
    if size == 0 {
        return None; // пустой файл: удовлетворимого диапазона нет
    }
    if a.is_empty() {
        let suffix = number(b)?;
        if suffix == 0 {
            return None;
        }
        return Some((size.saturating_sub(suffix), size - 1));
    }
    let start = number(a)?;
    if start >= size {
        return None;
    }
    let end = if b.is_empty() {
        size - 1
    } else {
        let end = number(b)?;
        if end < start {
            return None;
        }
        end.min(size - 1) // конец за файлом — кламп по RFC, не 416
    };
    Some((start, end))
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
///
/// A2-гейт ask ([`ask_gate`], после check — deny/watchdog прежние): без валидного
/// `X-Ask-Id` при политике ask — 202 pending, задача НЕ ставится; с одобренным id —
/// постановка как раньше.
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
    if let Some(resp) = ask_gate(guard, req, "run", &audit_args)? {
        return Ok(resp);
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
        Err(ApiError::Queue(
            err @ (studio_queue::QueueError::RequestConflict
            | studio_queue::QueueError::InvalidRequestId),
        )) => {
            guard.record("http", "dashboard", "run", &audit_args, "refused");
            let code = if matches!(err, studio_queue::QueueError::RequestConflict) {
                409
            } else {
                400
            };
            Ok(Response::json(
                code,
                &json!({"error":err.to_string(),"id":Value::Null,"group":Value::Null}),
            ))
        }
        Err(ApiError::Queue(err)) => Err(HttpError::Internal(format!("очередь: {err}"))),
        Err(ApiError::Settings(err)) => Err(HttpError::Internal(format!("настройки: {err}"))),
        Err(ApiError::Review(err)) => Err(HttpError::Internal(format!("сравнение: {err}"))),
        Err(ApiError::Dict(err)) => Err(HttpError::Internal(format!("словарь: {err}"))),
        Err(ApiError::Harness(err)) => {
            Err(HttpError::Internal(format!("генератор харнеса: {err}")))
        }
        Err(ApiError::HarnessConflict(conflicts)) => Err(HttpError::Internal(format!(
            "генератор харнеса: файлы уже существуют: {}",
            conflicts.join(", ")
        ))),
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

/// `POST /api/free` — освободить ПК (C# Dashboard.cs:393: `Live.Cancel` + `FreeAll`;
/// зовёт инструмент `free_pc`, Mcp.cs:295–297; задача 7.5 — осознанное исключение
/// из FORBID правила 4, см. модуль-док). Ответ `{stopped, freed, killed}` — что
/// реально сделано (богаче C# `{}`: MCP-мост показывает сводку дословно, а не
/// фиксированную строку).
///
/// A2-гейт: действие `free_pc` защищено ([`is_protected`]) — та же схема, что
/// `/api/run`: guard check (watchdog/`deny` → 429 `{error}`), затем [`ask_gate`]
/// (202 pending без валидного `X-Ask-Id` при политике ask; `never` — пропуск).
/// Тело (пустое/`{}` у MCP-моста) разбирается в аргументы для хеша одобрения:
/// не-JSON-объект — прежний 400 [`Request::json_object`], как у прочих POST.
fn handle_free(f: &ReadFacade, guard: &Guard, req: &Request) -> Result<Response, HttpError> {
    let args = Value::Object(req.json_object()?);
    if let Err(block) = guard.check("http", "dashboard", "free_pc", &args, true) {
        return Ok(Response::json(429, &json!({ "error": block.to_string() })));
    }
    if let Some(resp) = ask_gate(guard, req, "free_pc", &args)? {
        return Ok(resp);
    }
    let summary = f.free_pc();
    guard.record("http", "dashboard", "free_pc", &args, "ok");
    Ok(Response::json(
        200,
        &json!({
            "stopped": summary.stopped,
            "freed": summary.freed,
            "killed": summary.killed,
        }),
    ))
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
            fs::create_dir_all(dir.join("data")).expect("app-каталог");
            fs::create_dir_all(dir.join("output")).expect("output-каталог");
            let ai_root = dir.to_string_lossy().replace('\\', "/");
            let settings_path = dir.join("settings.json");
            fs::write(
                &settings_path,
                format!("{{ \"AiRoot\": \"{ai_root}\", \"DaemonPort\": 9911, {settings_extra} }}"),
            )
            .expect("settings.json пишется");
            fs::write(dir.join("data").join("recipes.json"), RECIPES_JSON)
                .expect("recipes.json пишется");
            fs::write(dir.join("data").join("projects.json"), PROJECTS_JSON)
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

    /// GET с одним дополнительным заголовком (Range для /api/file).
    fn get_with_header(
        addr: SocketAddr,
        path: &str,
        name: &str,
        value: &str,
    ) -> (u16, Vec<(String, String)>, Vec<u8>) {
        let mut stream = TcpStream::connect(addr).expect("соединение");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("таймаут");
        let mut reader = BufReader::new(&mut stream);
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{name}: {value}\r\nConnection: close\r\n\r\n"
        );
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
        post_with_ask_id(addr, path, origin_header, None, body)
    }

    /// POST с необязательным заголовком `X-Ask-Id` (A2-гейт: повтор с одобренным id).
    fn post_with_ask_id(
        addr: SocketAddr,
        path: &str,
        origin_header: Option<&str>,
        ask_id: Option<&str>,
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
        if let Some(value) = ask_id {
            let _ = write!(request, "X-Ask-Id: {value}\r\n");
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
    fn reviews_http_roundtrip_create_pair_decide() {
        // POST /api/reviews/create → pair → decide → GET /api/reviews (C# Dashboard.cs:165–171).
        let f = Fixture::new("reviews-http", "");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let create_body =
            r#"{"title":"Голос","pairs":[{"a":{"path":"a.wav"},"b":{"path":"b.wav"}}]}"#.as_bytes();
        let (status, _, body) = post(addr, "/api/reviews/create", Some(&orig), create_body);
        assert_eq!(status, 200, "create: {}", String::from_utf8_lossy(&body));
        let id = json_body(&body)["id"]
            .as_str()
            .expect("id карточки")
            .to_owned();

        let pair_path = format!("/api/reviews/pair?id={id}&i=0");
        let (status, _, body) = post(addr, &pair_path, Some(&orig), br#"{"verdict":"a"}"#);
        assert_eq!(status, 200, "pair: {}", String::from_utf8_lossy(&body));

        // Неверный verdict — 400 с причиной дословно.
        let (status, _, body) = post(addr, &pair_path, Some(&orig), br#"{"verdict":"zzz"}"#);
        assert_eq!(
            status,
            400,
            "bad verdict: {}",
            String::from_utf8_lossy(&body)
        );
        assert!(
            String::from_utf8_lossy(&body).contains("zzz"),
            "причина в ответе: {}",
            String::from_utf8_lossy(&body)
        );

        let decide_path = format!("/api/reviews/decide?id={id}");
        let (status, _, body) = post(
            addr,
            &decide_path,
            Some(&orig),
            br#"{"decision":"approve-a"}"#,
        );
        assert_eq!(status, 200, "decide: {}", String::from_utf8_lossy(&body));

        let (status, _, body) = get(addr, "/api/reviews");
        assert_eq!(status, 200);
        let docs = json_body(&body);
        let doc = docs
            .as_array()
            .expect("массив")
            .iter()
            .find(|d| d["id"] == json!(id))
            .expect("карточка в списке");
        assert_eq!(doc["tally"]["a"], json!(1));
        assert_eq!(doc["status"], json!("done"));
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
        // Политика never: форма ответа без A2-гейта ask (гейт — ask_gate_* тесты ниже).
        let f = Fixture::new("run", "\"ToolPolicy\": \"never\"");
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
        // never: считаем выполненные вызовы (без A2-гейта ask первый был бы 202).
        let f = Fixture::new(
            "guard",
            "\"ToolPolicy\": \"never\", \"WatchdogRepeatLimit\": 2",
        );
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
    fn refine_endpoints_without_mesh_recipe() {
        // Dashboard.cs:307-308/353-354: нет mesh-рецепта — info error-объект (200),
        // refine — 409 {error, how: null, id: null}. Успешные ветки — фасадные тесты.
        let f = Fixture::new("refine-ep", "");
        let addr = f.spawn_server();
        let (status, _, body) = get(addr, "/api/refine/info?path=C%3A%5Cx.glb");
        assert_eq!(status, 200);
        let v = json_body(&body);
        assert_eq!(v["error"], "нет рецепта 3D");
        let body = serde_json::to_vec(&serde_json::json!({ "path": "x.glb" })).expect("json");
        let (status, _, body) = post(addr, "/api/refine", Some(&origin(addr, "localhost")), &body);
        assert_eq!(status, 409);
        let v = json_body(&body);
        assert_eq!(v["error"], "нет рецепта 3D");
        assert_eq!(v["how"], Value::Null);
        assert_eq!(v["id"], Value::Null);
    }

    #[test]
    fn bulk_voice_writes_voice_id_and_errors_are_in_body() {
        // QueueOps.cs:26–38 (voice): voiceId в payload; пустой → «по умолчанию»;
        // ошибки (пусто ids / неизвестная операция) — 200 + error в теле (C# статус не меняет).
        let f = Fixture::new("bulk-voice", "");
        let addr = f.spawn_server();
        let a = f.facade.enqueue(&valid_payload()).expect("a");

        // voice с неизвестным voiceId → общая ошибка до правок (QueueOps.cs:29–35, SetVoice).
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
        assert_eq!(v["error"], "Такого голоса нет в библиотеке.");
        assert_eq!(v["changed"], 0);
        let text = fs::read_to_string(f.settings.queue_file()).expect("читается");
        let q: Value = serde_json::from_str(&text).expect("валидный");
        assert!(
            q["items"][0]["payload"].get("voiceId").is_none(),
            "voiceId не записан при ошибке валидации: {q}"
        );

        // voice без voiceId («по умолчанию») на фото-задаче → skip по SetVoice (QueueOps.cs:60).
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
        assert_eq!(v["changed"], 0);
        assert_eq!(v["skipped"][0]["reason"], "у этого вида задач нет голоса");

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
    fn free_pc_http_origin_gate_and_empty_summary_on_dead_engines() {
        // Задача 7.5, тест (в): POST /api/free без Origin → 403 (гейт POST как у всех,
        // D-P7-2); со своим Origin на мёртвых портах движков (:9) → 200 и пустая
        // сводка {stopped: null, freed: [], killed: []} — free/unload = no-op пути.
        // Отдельный фикстур с :9 обязателен: фикстур по умолчанию смотрит в живые
        // порты владельца — тест не должен выгружать его модели.
        // never: сводка свободного пути без A2-гейта ask (гейт free_pc — ask_gate_* ниже).
        let f = Fixture::new(
            "free-pc",
            "\"ToolPolicy\": \"never\", \"ComfyUrl\": \"http://127.0.0.1:9\", \"OllamaUrl\": \"http://127.0.0.1:9\"",
        );
        let addr = f.spawn_server();
        assert_eq!(
            post(addr, "/api/free", None, b"").0,
            403,
            "без Origin — 403 (тест 7.5в)"
        );
        assert_eq!(
            post(addr, "/api/free", Some("http://evil.example"), b"").0,
            403,
            "чужой Origin — 403"
        );
        let (status, _, body) = post(addr, "/api/free", Some(&origin(addr, "localhost")), b"");
        assert_eq!(status, 200, "свой Origin — гейт пройден");
        let v = json_body(&body);
        assert_eq!(v["stopped"], Value::Null, "идущей задачи нет: {v}");
        assert_eq!(
            v["freed"],
            json!([]),
            "движки мертвы — выгружать нечего: {v}"
        );
        assert_eq!(
            v["killed"],
            json!([]),
            "proc-kill не инжектится тестовым фасадом: {v}"
        );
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
    fn harness_endpoints_origin_gate_apply_and_conflict() {
        // Генератор харнеса (MVP): Origin-гейт на трёх новых POST — Router (D-P7-2);
        // манифест без скиллов → apply под AiRoot фикстуры → повтор без force = 409.
        let f = Fixture::new("harness-http", "");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        for path in [
            "/api/prompt-generate",
            "/api/harness-manifest",
            "/api/harness-apply",
        ] {
            assert_eq!(post(addr, path, None, b"{}").0, 403, "{path}: нет Origin");
            assert_eq!(
                post(addr, path, Some("http://evil.example"), b"{}").0,
                403,
                "{path}: чужой Origin"
            );
        }
        // Пустая идея со своим Origin — гейт пройден, handler отвечает 400 (LLM не зовётся).
        let (status, _, body) = post(addr, "/api/prompt-generate", Some(&orig), b"{}");
        assert_eq!(
            status,
            400,
            "пустая идея: {}",
            String::from_utf8_lossy(&body)
        );
        // Манифест (generic, без скиллов) — три шаблонных файла.
        let (status, _, body) = post(
            addr,
            "/api/harness-manifest",
            Some(&orig),
            br#"{"project_kind":"generic","skills":[]}"#,
        );
        assert_eq!(status, 200, "манифест: {}", String::from_utf8_lossy(&body));
        // GET списка скиллов канона для панели харнеса: канон фикстуры создаётся тут же.
        std::fs::create_dir_all(
            std::path::Path::new(&f.ai_root)
                .join("studio-rs")
                .join(".agents")
                .join("skills")
                .join("demo-skill"),
        )
        .expect("канон скиллов");
        std::fs::write(
            std::path::Path::new(&f.ai_root).join("studio-rs/.agents/skills/demo-skill/SKILL.md"),
            "---\nname: demo-skill\ndescription: демо\n---\n",
        )
        .expect("SKILL.md");
        let (hstatus, _, hbody) = get(addr, "/api/harness-skills");
        assert_eq!(
            hstatus,
            200,
            "скиллы канона: {}",
            String::from_utf8_lossy(&hbody)
        );
        assert_eq!(
            json_body(&hbody)["skills"][0],
            "demo-skill",
            "канон отдаётся списком имён"
        );
        let manifest = json_body(&body);
        let files = manifest["files"].as_array().expect("files — массив");
        assert_eq!(files.len(), 3, "AGENTS/README/verify без скиллов");
        // Apply полученного манифеста под AiRoot фикстуры.
        let apply_body = json!({
            "target_dir": "harness-http-proj",
            "files": manifest["files"],
            "force": false,
        })
        .to_string();
        let (status, _, body) = post(
            addr,
            "/api/harness-apply",
            Some(&orig),
            apply_body.as_bytes(),
        );
        assert_eq!(status, 200, "apply: {}", String::from_utf8_lossy(&body));
        assert_eq!(
            json_body(&body)["written"]
                .as_array()
                .expect("written")
                .len(),
            3
        );
        // Повтор без force — 409 с конфликтами.
        let (status, _, body) = post(
            addr,
            "/api/harness-apply",
            Some(&orig),
            apply_body.as_bytes(),
        );
        assert_eq!(status, 409, "конфликт: {}", String::from_utf8_lossy(&body));
        assert_eq!(
            json_body(&body)["conflicts"]
                .as_array()
                .expect("conflicts")
                .len(),
            3
        );
    }

    #[test]
    fn harness_export_writes_deterministic_zip() {
        // Экспорт манифеста в zip: тот же манифест - те же байты (H7).
        let f = Fixture::new("harness-export", "");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let (status, _, body) = post(
            addr,
            "/api/harness-manifest",
            Some(&orig),
            br#"{"project_kind":"generic","skills":[]}"#,
        );
        assert_eq!(status, 200, "манифест: {}", String::from_utf8_lossy(&body));
        let manifest = json_body(&body);
        let export_body = json!({
            "target_dir": "harness-export-out",
            "name": "demo",
            "files": manifest["files"],
        })
        .to_string();
        let (status, _, body) = post(
            addr,
            "/api/harness-export",
            Some(&orig),
            export_body.as_bytes(),
        );
        assert_eq!(status, 200, "export: {}", String::from_utf8_lossy(&body));
        let path = json_body(&body)["path"].as_str().expect("path").to_string();
        let first = std::fs::read(&path).expect("zip на диске");
        let (status, _, _) = post(
            addr,
            "/api/harness-export",
            Some(&orig),
            export_body.as_bytes(),
        );
        assert_eq!(status, 200);
        let second = std::fs::read(&path).expect("zip повторно");
        assert_eq!(first, second, "экспорт детерминирован");
        assert_eq!(&first[..2], b"PK", "это ZIP");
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
            // /api/free здесь НЕТ (задача 7.5): осознанно exposed как путь free_pc —
            // см. тест free_pc_http_*_on_dead_engines ниже; в routes-gate плана
            // маршрут переехал FORBID → POST.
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
        for path in ["/api/run", "/api/queue/bulk", "/api/bye", "/api/free"] {
            assert_eq!(get(addr, path).0, 405, "GET {path}");
        }
        // GET-only эндпоинты на POST → 404 (/api/settings — GET+POST в C#, не здесь).
        for path in ["/api/recipes", "/api/health"] {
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
        assert_ne!(
            post(
                addr,
                "/api/settings",
                Some(&origin(addr, "localhost")),
                b"{}"
            )
            .0,
            404,
            "POST /api/settings — exposed (SaveSettings, Dashboard.cs:270)"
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
    fn thumb_endpoint_serves_generated_jpeg_with_cache_header() {
        // /api/thumb (Dashboard.cs:211–221): Gallery.ThumbAsync — JPEG-миниатюра
        // через ffmpeg. Кэш должен оставаться внутри временного корня этой студии.
        const PNG_1X1: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let f = Fixture::new("thumb", "");
        let addr = f.spawn_server();
        let img = f.settings.output_root().join("Images").join("tile.png");
        fs::create_dir_all(img.parent().expect("родитель")).expect("каталог");
        fs::write(&img, PNG_1X1).expect("запись");
        if !Path::new(&f.settings.ffmpeg).exists() {
            // Нет ffmpeg в окружении — миниатюры нет (C# тот же 404).
            let (status, _, _) = get(
                addr,
                &format!("/api/thumb?path={}", url_encode(&img.to_string_lossy())),
            );
            assert_eq!(status, 404, "без ffmpeg — 404");
            return;
        }
        let (status, headers, body) = get(
            addr,
            &format!("/api/thumb?path={}", url_encode(&img.to_string_lossy())),
        );
        assert_eq!(status, 200);
        assert!(
            body.starts_with(&[0xff, 0xd8]),
            "миниатюра — JPEG (первые байты {:02x?})",
            &body[..body.len().min(4)]
        );
        assert_eq!(header(&headers, "cache-control"), Some("max-age=86400"));
        assert_eq!(header(&headers, "content-type"), Some("image/jpeg"));
        let cache = Path::new(&f.ai_root).join("scratch").join("ais-thumbs");
        assert!(
            fs::read_dir(cache)
                .expect("кэш текущей студии")
                .flatten()
                .any(|entry| fs::read(entry.path()).is_ok_and(|bytes| bytes == body))
        );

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
    fn ask_channel_pending_confirm_deny_and_origin_gate() {
        // A2-минимум, живой контур: POST /api/ask → 202 pending; GET-опрос;
        // POST /api/ask/resolve владельцем (Origin-гейт Router). Confirm → approved,
        // deny → статус denied + повторный resolve 409; незащищённое действие — 400
        // без канала. Действие при этом НЕ выполняется (канал — только бэкенд).
        let f = Fixture::new("ask-http", "");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let ask_body = r#"{"actor":"tester","action":"run","args":{"text":"привет"}}"#.as_bytes();

        // Origin-гейт на постановке и на resolve (нет/чужой — 403, гейт Router D-P7-2).
        assert_eq!(post(addr, "/api/ask", None, ask_body).0, 403, "нет Origin");
        assert_eq!(
            post(addr, "/api/ask", Some("http://evil.example"), ask_body).0,
            403,
            "чужой Origin"
        );
        // Незащищённое действие — без канала (400).
        let (status, _, body) = post(
            addr,
            "/api/ask",
            Some(&orig),
            br#"{"action":"queue_status","args":{}}"#,
        );
        assert_eq!(
            status,
            400,
            "не protected: {}",
            String::from_utf8_lossy(&body)
        );
        // Без action — 400.
        assert_eq!(post(addr, "/api/ask", Some(&orig), b"{}").0, 400);

        // Постановка: 202 pending + id; очередь не тронута (действие не выполняется).
        let (status, _, body) = post(addr, "/api/ask", Some(&orig), ask_body);
        assert_eq!(status, 202, "pending: {}", String::from_utf8_lossy(&body));
        let created = json_body(&body);
        assert_eq!(created["status"], "pending");
        assert_eq!(created["action"], "run");
        assert_eq!(created["actor"], "tester");
        let id = created["id"].as_str().expect("id запроса").to_owned();

        // GET-опрос статуса.
        let (status, _, body) = get(addr, &format!("/api/ask?id={id}"));
        assert_eq!(status, 200);
        assert_eq!(json_body(&body)["status"], "pending");
        // Список владельцу — запрос виден.
        let (status, _, body) = get(addr, "/api/ask");
        assert_eq!(status, 200);
        let list = json_body(&body);
        assert!(
            list["pending"]
                .as_array()
                .expect("pending — массив")
                .iter()
                .any(|a| a["id"] == json!(id)),
            "список содержит запрос: {list}"
        );
        // Неизвестный id — 404.
        assert_eq!(get(addr, "/api/ask?id=ask-неттакого").0, 404);

        // Resolve без Origin — 403 и НЕ решает запрос.
        let resolve = format!(r#"{{"id":"{id}","decision":"allow"}}"#);
        assert_eq!(
            post(addr, "/api/ask/resolve", None, resolve.as_bytes()).0,
            403,
            "resolve без Origin"
        );
        let (_, _, body) = get(addr, &format!("/api/ask?id={id}"));
        assert_eq!(
            json_body(&body)["status"],
            "pending",
            "гейт не решил запрос"
        );
        // Плохой decision — 400.
        let bad = format!(r#"{{"id":"{id}","decision":"может быть"}}"#);
        assert_eq!(
            post(addr, "/api/ask/resolve", Some(&orig), bad.as_bytes()).0,
            400
        );
        // Confirm владельцем → approved; повторный resolve — 409 (решение не перетирается).
        let (status, _, body) = post(addr, "/api/ask/resolve", Some(&orig), resolve.as_bytes());
        assert_eq!(status, 200, "confirm: {}", String::from_utf8_lossy(&body));
        assert_eq!(json_body(&body)["status"], "approved");
        let (status, _, body) = post(
            addr,
            "/api/ask/resolve",
            Some(&orig),
            format!(r#"{{"id":"{id}","decision":"deny"}}"#).as_bytes(),
        );
        assert_eq!(
            status,
            409,
            "повторный resolve: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(json_body(&body)["status"], "approved");

        // Deny-ветка: новый запрос → отказ владельца → статус denied по опросу.
        let (status, _, body) = post(addr, "/api/ask", Some(&orig), ask_body);
        assert_eq!(status, 202);
        let id2 = json_body(&body)["id"].as_str().expect("id 2").to_owned();
        let deny = format!(r#"{{"id":"{id2}","decision":"deny"}}"#);
        let (status, _, body) = post(addr, "/api/ask/resolve", Some(&orig), deny.as_bytes());
        assert_eq!(status, 200);
        assert_eq!(json_body(&body)["status"], "denied");
        let (_, _, body) = get(addr, &format!("/api/ask?id={id2}"));
        assert_eq!(json_body(&body)["status"], "denied", "опрос после отказа");

        // Resolve неизвестного id — 404.
        assert_eq!(
            post(
                addr,
                "/api/ask/resolve",
                Some(&orig),
                r#"{"id":"ask-неттакого","decision":"allow"}"#.as_bytes()
            )
            .0,
            404
        );
    }

    #[test]
    fn ask_channel_timeout_fail_closed_and_policies() {
        // Истечение (срок 1 с из AcpPermissionTimeoutSec): опрос → expired, поздний
        // confirm — 409 и статус не оживает (fail-closed). Политики: deny → 403 на
        // постановке, never → 200 approved без pending.
        let f = Fixture::new("ask-timeout", "\"AcpPermissionTimeoutSec\": 1");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let (status, _, body) = post(
            addr,
            "/api/ask",
            Some(&orig),
            br#"{"action":"verify","args":{}}"#,
        );
        assert_eq!(status, 202, "pending: {}", String::from_utf8_lossy(&body));
        let id = json_body(&body)["id"].as_str().expect("id").to_owned();
        std::thread::sleep(Duration::from_millis(1300));
        let (_, _, body) = get(addr, &format!("/api/ask?id={id}"));
        assert_eq!(
            json_body(&body)["status"],
            "expired",
            "без ответа — expired"
        );
        let (status, _, body) = post(
            addr,
            "/api/ask/resolve",
            Some(&orig),
            format!(r#"{{"id":"{id}","decision":"allow"}}"#).as_bytes(),
        );
        assert_eq!(
            status,
            409,
            "поздний confirm: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(json_body(&body)["status"], "expired");
        let (_, _, body) = get(addr, &format!("/api/ask?id={id}"));
        assert_eq!(
            json_body(&body)["status"],
            "expired",
            "поздний resolve не разрешил (fail-closed)"
        );

        // Политика deny: постановка защищённого действия — 403 сразу, pending нет.
        let deny = Fixture::new("ask-deny", "\"ToolPolicy\": \"deny\"");
        let addr = deny.spawn_server();
        let (status, _, body) = post(
            addr,
            "/api/ask",
            Some(&origin(addr, "localhost")),
            br#"{"action":"run","args":{}}"#,
        );
        assert_eq!(status, 403, "deny: {}", String::from_utf8_lossy(&body));
        let (_, _, body) = get(addr, "/api/ask");
        assert_eq!(
            json_body(&body)["pending"].as_array().map_or(0, Vec::len),
            0,
            "deny не создаёт pending"
        );

        // Политика never: канал не нужен — сразу approved, хранилище пусто.
        let never = Fixture::new("ask-never", "\"ToolPolicy\": \"never\"");
        let addr = never.spawn_server();
        let (status, _, body) = post(
            addr,
            "/api/ask",
            Some(&origin(addr, "localhost")),
            br#"{"action":"run","args":{}}"#,
        );
        assert_eq!(status, 200, "never: {}", String::from_utf8_lossy(&body));
        let v = json_body(&body);
        assert_eq!(v["status"], "approved");
        assert!(v["id"].is_null());
    }

    /// Число задач в реальном queue.json фикстуры (гейт не должен ставить без одобрения).
    fn queued_count(f: &Fixture) -> usize {
        let text = fs::read_to_string(f.settings.queue_file()).expect("queue.json читается");
        let q: Value = serde_json::from_str(&text).expect("валидный JSON");
        q["items"].as_array().map_or(0, Vec::len)
    }

    /// Решение владельца по ask-запросу одним POST (Origin — свой).
    fn ask_resolve(addr: SocketAddr, orig: &str, id: &str, decision: &str) {
        let body = format!(r#"{{"id":"{id}","decision":"{decision}"}}"#);
        let (status, _, resp) = post(addr, "/api/ask/resolve", Some(orig), body.as_bytes());
        assert_eq!(
            status,
            200,
            "resolve {decision}: {}",
            String::from_utf8_lossy(&resp)
        );
    }

    #[test]
    fn ask_gate_run_pending_allow_retry_consumed_deny() {
        // A2-гейт живьём: /api/run под политикой ask без X-Ask-Id → 202 pending,
        // задача НЕ в очереди; resolve allow → повтор с тем же телом и заголовком
        // проходит (задача в очереди), одобрение consumed (повтор — 403);
        // deny → повтор отклоняется. Mismatch/unknown/never — следующий тест;
        // deny-политика — прежний 429 (guard_stops_* тест).
        let f = Fixture::new("ask-gate-run", "");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let payload = serde_json::to_vec(&valid_payload()).expect("json");

        // Без заголовка: 202 {askId, status:pending, expiresAtMs}, очередь пуста.
        let (status, _, body) = post(addr, "/api/run", Some(&orig), &payload);
        assert_eq!(
            status,
            202,
            "без одобрения: {}",
            String::from_utf8_lossy(&body)
        );
        let created = json_body(&body);
        assert_eq!(created["status"], "pending");
        assert!(created["expiresAtMs"].as_u64().is_some_and(|v| v > 0));
        let id_allow = created["askId"].as_str().expect("askId").to_owned();
        assert_eq!(queued_count(&f), 0, "действие не выполнено до одобрения");

        // Пока pending: повтор с заголовком (ещё не approved) — 403, не выполнено.
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id_allow), &payload);
        assert_eq!(
            status,
            403,
            "pending не одобрен: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(json_body(&body)["status"], "pending");
        assert_eq!(queued_count(&f), 0);

        // Одобрили → повтор с X-Ask-Id проходит: задача в очереди.
        ask_resolve(addr, &orig, &id_allow, "allow");
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id_allow), &payload);
        assert_eq!(
            status,
            200,
            "одобренный повтор: {}",
            String::from_utf8_lossy(&body)
        );
        let done = json_body(&body);
        assert!(done["error"].is_null(), "форма успеха run: {done}");
        assert_eq!(
            done["id"].as_str().map(str::len),
            Some(8),
            "id задачи 8 hex"
        );
        assert_eq!(queued_count(&f), 1, "задача поставлена");

        // То же одобрение повторно — consumed, повторно не принимается.
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id_allow), &payload);
        assert_eq!(status, 403, "consumed: {}", String::from_utf8_lossy(&body));
        assert_eq!(json_body(&body)["status"], "consumed");
        assert_eq!(queued_count(&f), 1, "дубль не поставлен");

        // Deny: новый pending, отказ владельца → повтор отклоняется, очередь та же.
        let (status, _, body) = post(addr, "/api/run", Some(&orig), &payload);
        assert_eq!(status, 202);
        let id_deny = json_body(&body)["askId"]
            .as_str()
            .expect("askId")
            .to_owned();
        ask_resolve(addr, &orig, &id_deny, "deny");
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id_deny), &payload);
        assert_eq!(status, 403, "denied: {}", String::from_utf8_lossy(&body));
        assert_eq!(json_body(&body)["status"], "denied");
        assert_eq!(queued_count(&f), 1, "отказанное не выполнено");
    }

    #[test]
    fn ask_gate_run_args_mismatch_keeps_approval_unknown_and_never() {
        // Чужие аргументы под одобренный id — args_mismatch, одобрение не потрачено:
        // с верным телом тот же id проходит после этого. Неизвестный id — 403
        // not_found. Политика never: без заголовка задача ставится сразу (без гейта).
        let f = Fixture::new("ask-gate-mismatch", "");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let payload = serde_json::to_vec(&valid_payload()).expect("json");

        let (status, _, body) = post(addr, "/api/run", Some(&orig), &payload);
        assert_eq!(status, 202);
        let id_mismatch = json_body(&body)["askId"]
            .as_str()
            .expect("askId")
            .to_owned();
        ask_resolve(addr, &orig, &id_mismatch, "allow");
        let mut other = valid_payload();
        other.insert("topic".into(), Value::String("Другая Тема".into()));
        let other = serde_json::to_vec(&other).expect("json");
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id_mismatch), &other);
        assert_eq!(
            status,
            403,
            "чужие аргументы: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(json_body(&body)["status"], "args_mismatch");
        assert_eq!(queued_count(&f), 0, "чужое тело не поставлено");
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id_mismatch), &payload);
        assert_eq!(
            status,
            200,
            "верное тело проходит: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(queued_count(&f), 1);

        // Неизвестный id — 403 not_found, без создания pending мимо владельца.
        let (status, _, body) = post_with_ask_id(
            addr,
            "/api/run",
            Some(&orig),
            Some("ask-неттакого"),
            &payload,
        );
        assert_eq!(status, 403, "unknown: {}", String::from_utf8_lossy(&body));
        assert_eq!(json_body(&body)["status"], "not_found");
        assert_eq!(queued_count(&f), 1);

        // Политика never: без заголовка задача ставится сразу (без гейта).
        let never = Fixture::new("ask-gate-never", "\"ToolPolicy\": \"never\"");
        let addr = never.spawn_server();
        let (status, _, body) = post(addr, "/api/run", Some(&origin(addr, "localhost")), &payload);
        assert_eq!(
            status,
            200,
            "never без гейта: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(queued_count(&never), 1);
    }

    #[test]
    fn ask_gate_run_expired_approved_rejected() {
        // Протухший approved не проходит (fail-closed): одобрили вовремя,
        // использовали после срока (1 с из AcpPermissionTimeoutSec) — 403 expired.
        let f = Fixture::new("ask-gate-expired", "\"AcpPermissionTimeoutSec\": 1");
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let payload = serde_json::to_vec(&valid_payload()).expect("json");
        let (status, _, body) = post(addr, "/api/run", Some(&orig), &payload);
        assert_eq!(status, 202, "pending: {}", String::from_utf8_lossy(&body));
        let id = json_body(&body)["askId"]
            .as_str()
            .expect("askId")
            .to_owned();
        ask_resolve(addr, &orig, &id, "allow");
        std::thread::sleep(Duration::from_millis(1300));
        let (status, _, body) =
            post_with_ask_id(addr, "/api/run", Some(&orig), Some(&id), &payload);
        assert_eq!(status, 403, "протухло: {}", String::from_utf8_lossy(&body));
        assert_eq!(json_body(&body)["status"], "expired");
        assert_eq!(
            queued_count(&f),
            0,
            "действие не выполнено по протухшему одобрению"
        );
    }

    #[test]
    fn ask_gate_free_pending_allow_then_executes_and_deny_rejected() {
        // Тот же гейт на /api/free (действие free_pc): без заголовка — 202 и сводки
        // нет; allow → повтор с X-Ask-Id выполняет (пустая сводка на мёртвых :9);
        // deny → повтор 403. Фикстура с мёртвыми движками — как free_pc тест 7.5.
        let f = Fixture::new(
            "ask-gate-free",
            "\"ComfyUrl\": \"http://127.0.0.1:9\", \"OllamaUrl\": \"http://127.0.0.1:9\"",
        );
        let addr = f.spawn_server();
        let orig = origin(addr, "localhost");
        let (status, _, body) = post(addr, "/api/free", Some(&orig), b"{}");
        assert_eq!(
            status,
            202,
            "free без одобрения: {}",
            String::from_utf8_lossy(&body)
        );
        let id_allow = json_body(&body)["askId"]
            .as_str()
            .expect("askId")
            .to_owned();
        ask_resolve(addr, &orig, &id_allow, "allow");
        let (status, _, body) =
            post_with_ask_id(addr, "/api/free", Some(&orig), Some(&id_allow), b"{}");
        assert_eq!(
            status,
            200,
            "одобренный free: {}",
            String::from_utf8_lossy(&body)
        );
        let v = json_body(&body);
        assert_eq!(v["stopped"], Value::Null, "сводка выполнена: {v}");
        assert_eq!(v["freed"], json!([]));

        let (status, _, body) = post(addr, "/api/free", Some(&orig), b"{}");
        assert_eq!(status, 202);
        let id_deny = json_body(&body)["askId"]
            .as_str()
            .expect("askId")
            .to_owned();
        ask_resolve(addr, &orig, &id_deny, "deny");
        let (status, _, body) =
            post_with_ask_id(addr, "/api/free", Some(&orig), Some(&id_deny), b"{}");
        assert_eq!(
            status,
            403,
            "denied free: {}",
            String::from_utf8_lossy(&body)
        );
        assert_eq!(json_body(&body)["status"], "denied");
    }

    #[test]
    fn file_range_partial_206_and_416() {
        // B: /api/file Range — 206 кусок (seek+take) + Content-Range; открытый конец
        // и суффикс; конец за файлом клампится; невалидный/вне файла — 416 с
        // Content-Range: bytes */size. Песочница — до Range (вне — 404 даже с Range).
        let f = Fixture::new("file-range", "");
        let addr = f.spawn_server();
        let file = f.settings.output_root().join("Videos/range.bin");
        fs::create_dir_all(file.parent().expect("родитель")).expect("каталог");
        fs::write(&file, b"0123456789ABCDEF").expect("файл (16 байт)");
        let url = format!("/api/file?path={}", url_encode(&file.to_string_lossy()));

        // Закрытый диапазон.
        let (status, headers, body) = get_with_header(addr, &url, "Range", "bytes=4-9");
        assert_eq!(status, 206, "диапазон: {}", String::from_utf8_lossy(&body));
        assert_eq!(body, b"456789");
        assert_eq!(header(&headers, "content-range"), Some("bytes 4-9/16"));
        assert_eq!(header(&headers, "content-length"), Some("6"));
        assert_eq!(header(&headers, "accept-ranges"), Some("bytes"));

        // Открытый конец.
        let (status, headers, body) = get_with_header(addr, &url, "Range", "bytes=10-");
        assert_eq!(status, 206);
        assert_eq!(body, b"ABCDEF");
        assert_eq!(header(&headers, "content-range"), Some("bytes 10-15/16"));

        // Суффикс (последние 4 байта) и кламп конца за файлом.
        let (status, headers, body) = get_with_header(addr, &url, "Range", "bytes=-4");
        assert_eq!(status, 206);
        assert_eq!(body, b"CDEF");
        assert_eq!(header(&headers, "content-range"), Some("bytes 12-15/16"));
        let (status, headers, body) = get_with_header(addr, &url, "Range", "bytes=0-999");
        assert_eq!(status, 206);
        assert_eq!(body, b"0123456789ABCDEF");
        assert_eq!(header(&headers, "content-range"), Some("bytes 0-15/16"));

        // Неудовлетворимые/невалидные → 416 + Content-Range: bytes */16.
        for bad in [
            "bytes=16-20",
            "bytes=9-4",
            "bytes=garbage",
            "items=0-1",
            "bytes=0-1,3-4",
            "bytes=-0",
        ] {
            let (status, headers, _) = get_with_header(addr, &url, "Range", bad);
            assert_eq!(status, 416, "{bad}");
            assert_eq!(
                header(&headers, "content-range"),
                Some("bytes */16"),
                "{bad}"
            );
        }

        // Без Range — прежние 200 + Accept-Ranges.
        let (status, headers, body) = get(addr, &url);
        assert_eq!(status, 200);
        assert_eq!(body, b"0123456789ABCDEF");
        assert_eq!(header(&headers, "accept-ranges"), Some("bytes"));

        // Вне песочницы с Range — всё ещё 404 (песочница проверяется первой).
        let outside = tmp_dir("file-range-outside");
        let secret = outside.join("secret.bin");
        fs::write(&secret, b"s3cr3t").expect("запись");
        let out_url = format!("/api/file?path={}", url_encode(&secret.to_string_lossy()));
        let (status, _, _) = get_with_header(addr, &out_url, "Range", "bytes=0-1");
        assert_eq!(status, 404, "Range не обходит песочницу");

        // Юнит парсера (границы без сети).
        assert_eq!(parse_range("bytes=0-0", 16), Some((0, 0)));
        assert_eq!(parse_range("bytes=15-", 16), Some((15, 15)));
        assert_eq!(
            parse_range("bytes=-99", 16),
            Some((0, 15)),
            "суффикс > файла"
        );
        assert_eq!(parse_range("bytes=0-1", 0), None, "пустой файл");
        assert_eq!(parse_range("bytes= 3 - 5 ", 16), Some((3, 5)), "пробелы");
        assert_eq!(
            parse_range("BYTES=3-5", 16),
            Some((3, 5)),
            "единица регистронезависима"
        );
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
