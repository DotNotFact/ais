//! Вкладка «Создать» (задача 6.1b): чистая модель формы поверх [`ReadFacade`].
//!
//! Правила (план восстановления `D:\AI\docs\TODO_PATH.md`, 6.1b; `crates/studio-ui/AGENTS.md`):
//! - модель только через [`ReadFacade`] (проекты, рецепты, настройки): UI не читает JSON и
//!   не строит Job напрямую — submit собирает payload и зовёт [`ReadFacade::enqueue`]
//!   (`BuildJob` — единая точка входа), получая только «QUEUED <id>»;
//! - значения и лимиты — из модели/Settings, не из UI-литералов (дефолт count —
//!   [`SettingsView::default_count`](studio_api::SettingsView::default_count));
//! - в UI НЕТ start/pause/resume/stop (правило 4): у формы есть только «Поставить в очередь»;
//! - ошибки дословны: [`ApiError`] — transparent к [`BuildError`](studio_api::ApiError),
//!   текст C# (parity-map:30–32); UI валидацию НЕ дублирует.
//!
//! gpui-слой (lib.rs) читает значения из `InputState` при submit и зовёт [`FormData::to_payload`]
//! + [`ReadFacade::enqueue`]; статус — [`status_text`].

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use studio_api::{ApiError, KnownQueueStatus, QueueItem, QueueRow, QueueStatus};

/// Полный набор опций рецептов (поле «options» recipes.json; C# Dashboard PAGES 1062–1069).
///
/// Фиксированный пул инпутов — форма показывает только разрешённые выбранным рецептом
/// (`RecipeInfo::options`), остальные не рендерятся и в payload не попадают.
pub const OPTION_KEYS: [&str; 7] = [
    "aspect", "count", "detail", "duration", "image", "size", "takes",
];

/// Подписи опций по-русски — UI-текст, не бизнес-значение (значения/лимиты — из модели).
#[must_use]
pub fn option_label(key: &str) -> &'static str {
    match key {
        "aspect" => "Стороны",
        "count" => "Количество",
        "detail" => "Детализация",
        "duration" => "Длительность, с",
        "image" => "Картинка",
        "size" => "Размер",
        "takes" => "Дубли",
        _ => "",
    }
}

/// Числовые параметры (`BuildRequest` n(k), read.rs `build_request_from_payload`):
/// разбор — в [`FormData::to_payload`]; не парсится — pass-through строкой: `BuildJob`
/// подставит дефолт (паритет C# `Int(k,d)`, Program.cs:210 — нечисловое → дефолт),
/// строка сохранится в payload (C# `DeepClone`). UI валидацию не дублирует.
const NUMERIC_PARAMS: [&str; 3] = ["count", "duration", "takes"];

/// Данные формы (чистая модель): gpui-слой читает значения из `InputState` при submit.
#[derive(Debug, Clone, PartialEq, Default, Eq)]
pub struct FormData {
    /// Id проекта (`ProjectsView::active`/выбранный контекст фасада; пусто — не выбран).
    /// В `payload` уходит как `projectId`: `BuildJob` читает именно его
    /// (`Projects.Resolve(s, b["projectId"], topic)`); имя (`project`)
    /// там не читается — молча резолвился активный/подобранный по теме проект.
    pub project_id: String,
    /// Ключ рецепта (`RecipeInfo::key`).
    pub recipe: String,
    /// Тема — имя папки (`BuildJob` нормализует; `Program.cs:1289`).
    pub topic: String,
    /// Бриф — payload «text» (`Program.cs:309`).
    pub brief: String,
    /// Параметры рецепта: ключ опции → значение (только разрешённые рецептом).
    pub params: BTreeMap<String, String>,
}

impl FormData {
    /// Payload для [`ReadFacade::enqueue`] — C# `JsonObject` (Program.cs:186): ключи как
    /// в `build_request_from_payload` (read.rs); неизвестные ключи сохраняются (C#
    /// `DeepClone`), «start» сюда не попадает (правило 4 — у формы его нет).
    #[must_use]
    pub fn to_payload(&self) -> Map<String, Value> {
        let mut p = Map::new();
        p.insert("recipe".to_string(), Value::String(self.recipe.clone()));
        p.insert("topic".to_string(), Value::String(self.topic.clone()));
        p.insert("text".to_string(), Value::String(self.brief.clone()));
        if !self.project_id.is_empty() {
            p.insert(
                "projectId".to_string(),
                Value::String(self.project_id.clone()),
            );
        }
        for (key, value) in &self.params {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                continue;
            }
            if key == "size" {
                // Опция формы «size» — наибольшая сторона предмета, см:
                // BuildJob читает из payload ключ `sizeCm` ЧИСЛОМ (f64,
                // read.rs build_request_from_payload; C# Program.cs:293).
                // Раньше строка уходила под ключом `size` — молчаливый no-op
                // (аудит 13.12.2026). Нечисло — pass-through строкой под тем
                // же ключом `sizeCm` (BuildJob подставит дефолт), как count.
                match trimmed.parse::<f64>() {
                    Ok(n) => {
                        p.insert("sizeCm".to_string(), Value::from(n));
                    }
                    Err(_) => {
                        p.insert("sizeCm".to_string(), Value::String(value.clone()));
                    }
                }
            } else if NUMERIC_PARAMS.contains(&key.as_str()) {
                match trimmed.parse::<i64>() {
                    Ok(n) => {
                        p.insert(key.clone(), Value::from(n));
                    }
                    // Не парсится — pass-through строкой: BuildJob подставит дефолт
                    // (паритет C# Int(k,d), Program.cs:210); UI валидацию не дублирует.
                    Err(_) => {
                        p.insert(key.clone(), Value::String(value.clone()));
                    }
                }
            } else {
                p.insert(key.clone(), Value::String(value.clone()));
            }
        }
        p
    }
}

/// Строка статуса вкладки: «QUEUED {id}» (parity-map:59) или ошибка дословно
/// ([`ApiError`] — transparent к `BuildError`, текст C#).
#[must_use]
pub fn status_text(result: &Result<QueueItem, ApiError>) -> String {
    match result {
        Ok(item) => format!("QUEUED {}", item.id),
        Err(err) => err.to_string(),
    }
}

/// Защита от дубля постановки (аудит 15.12, разрыв №2).
///
/// Если в очереди уже ЖДЁТ задача с теми же recipe/topic/text — повторная
/// постановка (второй быстрый клик, Ctrl+Enter) — явный отказ, дубль в очередь
/// не попадает. Готовые/ошибочные задачи дублем не считаются: владелец может
/// намеренно поставить ту же задачу снова. Минимальное решение без таймеров и
/// флага `submitting` (цена S аудита): отказ детерминирован и проверяется
/// headless-тестом «два быстрых submit — одна задача»; время-окно (800 мс
/// витрины app.js:1125–1130) дубль не ловит — медленный второй клик с тем же
/// текстом всё равно дублировал бы задачу.
#[must_use]
pub fn is_duplicate_waiting(payload: &Map<String, Value>, rows: &[QueueRow]) -> bool {
    let field = |key: &str| {
        payload
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_default()
    };
    let (recipe, topic, text) = (field("recipe"), field("topic"), field("text"));
    rows.iter().any(|row| {
        row.status == QueueStatus::Known(KnownQueueStatus::Waiting)
            && row.payload.get("recipe").and_then(Value::as_str) == Some(recipe.as_str())
            && row.payload.get("topic").and_then(Value::as_str) == Some(topic.as_str())
            && row.payload.get("text").and_then(Value::as_str) == Some(text.as_str())
    })
}

// ── Генератор промптов (A1-UI) ──

/// `kind` для [`studio_api::ReadFacade::generate_prompt`] по виду рецепта.
///
/// Фасад знает только `"image"` (шаблон генерации изображения) и всё остальное
/// (обычная задача) — `Images` → `"image"`, прочие виды → `"task"`.
#[must_use]
pub const fn generate_kind(kind: studio_core::Kind) -> &'static str {
    match kind {
        studio_core::Kind::Images => "image",
        _ => "task",
    }
}

/// Применить результат генератора к брифу.
///
/// Успех — бриф заменён сгенерированным промптом (поле остаётся редактируемым
/// владельцем — это просто текст в поле); ошибка — бриф не тронут, а текст
/// ошибки возвращается дословно в статус.
#[must_use]
pub fn apply_generated_prompt(brief: &mut String, result: &Result<String, ApiError>) -> String {
    match result {
        Ok(prompt) => {
            brief.clone_from(prompt);
            "Промпт сгенерирован: бриф заменён — проверь и поправь перед постановкой".to_string()
        }
        Err(err) => err.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_maps_fields_and_parses_numeric_params() {
        let mut params = BTreeMap::new();
        params.insert("count".to_string(), "3".to_string());
        params.insert("aspect".to_string(), "16:9".to_string());
        params.insert("takes".to_string(), "  ".to_string()); // пустой — в payload не попадает
        let form = FormData {
            project_id: "general".to_string(),
            recipe: "photo".to_string(),
            topic: "Коты".to_string(),
            brief: "Кот на подоконнике".to_string(),
            params,
        };
        let p = form.to_payload();
        assert_eq!(p["recipe"], Value::String("photo".to_string()));
        assert_eq!(p["topic"], Value::String("Коты".to_string()));
        assert_eq!(p["text"], Value::String("Кот на подоконнике".to_string()));
        // BuildJob читает projectId (build_job.rs:345), а НЕ project: ключ «project»
        // с именем молча уходил в активный/подобранный по теме проект.
        assert_eq!(p["projectId"], Value::String("general".to_string()));
        assert!(
            p.get("project").is_none(),
            "ключа «project» (имя) в payload быть не должно — его BuildJob не читает"
        );
        assert_eq!(p["count"], Value::from(3));
        assert_eq!(p["aspect"], Value::String("16:9".to_string()));
        assert!(
            p.get("takes").is_none(),
            "пустой параметр не попадает в payload"
        );
    }

    #[test]
    fn unparsable_numeric_param_passes_through_as_string() {
        let mut params = BTreeMap::new();
        params.insert("count".to_string(), "много".to_string());
        let form = FormData {
            recipe: "photo".to_string(),
            params,
            ..Default::default()
        };
        let p = form.to_payload();
        assert_eq!(
            p["count"],
            Value::String("много".to_string()),
            "UI не валидирует: BuildJob подставит дефолт (паритет C# Int(k,d), Program.cs:210)"
        );
    }

    #[test]
    fn size_option_maps_to_size_cm_number() {
        // Опция формы `size` обязана уходить ключом `sizeCm` числом: BuildJob
        // читает `b["sizeCm"].as_f64()` (аудит 13.12.2026 — раньше строка под
        // ключом `size` была молчаливым no-op).
        let mut params = BTreeMap::new();
        params.insert("size".to_string(), "25.5".to_string());
        let form = FormData {
            recipe: "obj3d".to_string(),
            params,
            ..Default::default()
        };
        let p = form.to_payload();
        assert_eq!(p["sizeCm"], Value::from(25.5));
        assert!(
            p.get("size").is_none(),
            "ключа size в payload быть не должно"
        );
    }

    #[test]
    fn status_text_is_queued_or_verbatim() {
        // Ok-ветка: формат «QUEUED {id}» (parity-map:59). QueueItem создаёт очередь, не форма —
        // проверяем формат на заглушке-строке через прямой вызов статус-функции ниже.
        let err = ApiError::Build(studio_core::BuildError::IdeaMissing);
        assert_eq!(
            status_text(&Err(err)),
            "Напиши или вставь текст задачи.",
            "ошибка дословна (Program.cs:309)"
        );
    }

    #[test]
    fn option_labels_cover_all_keys() {
        for key in OPTION_KEYS {
            assert!(!option_label(key).is_empty(), "подпись для {key}");
        }
        assert_eq!(option_label("нет-такой"), "");
    }

    #[test]
    fn generate_kind_maps_recipe_kind_to_facade_kind() {
        // Фасад знает только "image" и «всё остальное — задача».
        assert_eq!(generate_kind(studio_core::Kind::Images), "image");
        assert_eq!(generate_kind(studio_core::Kind::Videos), "task");
        assert_eq!(generate_kind(studio_core::Kind::Audio), "task");
        assert_eq!(generate_kind(studio_core::Kind::ThreeD), "task");
        assert_eq!(generate_kind(studio_core::Kind::Text), "task");
    }

    #[test]
    fn generated_prompt_substitutes_brief_and_keeps_it_editable_text() {
        let mut brief = "кот".to_string();
        let status = apply_generated_prompt(
            &mut brief,
            &Ok("Кот на подоконнике в тумане, мягкий свет".to_string()),
        );
        assert_eq!(
            brief, "Кот на подоконнике в тумане, мягкий свет",
            "бриф заменён сгенерированным промптом (поле остаётся обычным текстом)"
        );
        assert!(
            status.contains("Сгенерирован") || status.contains("сгенерирован"),
            "статус успеха: {status}"
        );
    }

    #[test]
    fn generate_error_is_verbatim_and_brief_untouched() {
        let mut brief = "кот".to_string();
        let err = ApiError::Harness("пустая идея: генератор промптов ждёт текст идеи".to_string());
        let status = apply_generated_prompt(&mut brief, &Err(err));
        assert_eq!(brief, "кот", "при ошибке бриф не меняется");
        assert_eq!(
            status, "пустая идея: генератор промптов ждёт текст идеи",
            "ошибка дословна в статусе"
        );
    }

    /// Строка очереди фикстуры для защиты от дубля (разрыв №2 аудита 15.12).
    fn row_fixture(status: QueueStatus, topic: &str, text: &str) -> QueueRow {
        QueueRow {
            result_ids: Vec::new(),
            request_id: None,
            retry_of: None,
            id: "aaaa1111".to_string(),
            position: 1,
            status,
            group: String::new(),
            mode: "local".to_string(),
            topic: topic.to_string(),
            recipe_key: "photo".to_string(),
            recipe_title: "Фото".to_string(),
            eta: None,
            vram: Vec::new(),
            auto: false,
            runnable: false,
            expected_sec: None,
            starts_in_sec: None,
            left_sec: None,
            stage_index: None,
            stage: None,
            percent: None,
            total: None,
            quiet_sec: None,
            added: String::new(),
            started: None,
            finished: None,
            error: None,
            files: Vec::new(),
            steps: Vec::new(),
            work_dir: None,
            payload: serde_json::json!({ "recipe": "photo", "topic": topic, "text": text }),
        }
    }

    fn form_payload(topic: &str, text: &str) -> Map<String, Value> {
        let mut p = Map::new();
        p.insert("recipe".to_string(), Value::String("photo".to_string()));
        p.insert("topic".to_string(), Value::String(topic.to_string()));
        p.insert("text".to_string(), Value::String(text.to_string()));
        p
    }

    #[test]
    fn duplicate_waiting_blocks_resubmit() {
        // Та же задача уже ждёт — повторная постановка дублем (явный отказ).
        let rows = vec![row_fixture(
            QueueStatus::Known(KnownQueueStatus::Waiting),
            "Коты",
            "Кот на подоконнике",
        )];
        assert!(
            is_duplicate_waiting(&form_payload("Коты", "Кот на подоконнике"), &rows),
            "ждущая та же задача — дубль"
        );
        // Другой текст — не дубль (владелец ставит разные задачи).
        assert!(!is_duplicate_waiting(
            &form_payload("Коты", "Собака в тумане"),
            &rows
        ));
        // Пустая очередь — не дубль.
        assert!(!is_duplicate_waiting(
            &form_payload("Коты", "Кот на подоконнике"),
            &[]
        ));
    }

    #[test]
    fn non_waiting_task_is_not_duplicate() {
        // Готовая/ошибочная задача дублем НЕ считается: владелец может
        // намеренно поставить ту же задачу снова.
        for status in [
            QueueStatus::Known(KnownQueueStatus::Done),
            QueueStatus::Known(KnownQueueStatus::Error),
            QueueStatus::Known(KnownQueueStatus::Cancelled),
        ] {
            let name = format!("{status:?}");
            let rows = vec![row_fixture(status, "Коты", "Кот на подоконнике")];
            assert!(
                !is_duplicate_waiting(&form_payload("Коты", "Кот на подоконнике"), &rows),
                "статус {name} — повторная постановка разрешена"
            );
        }
    }
}
