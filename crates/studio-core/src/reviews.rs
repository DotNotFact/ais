//! Сравнения «на глаз и на слух» — чистая логика C# `Reviews.cs`
//! (карточки `app\reviews\<id>.json`: пары A/B и наборы с викториной Elo).
//!
//! Сообщения ошибок — дословно C# (`ArgumentException` тексты). Запись на
//! диск — вызывающая сторона (studio-api): здесь только документы `Value`
//! и мутации по образцу `SetPair`/`SetItem`/`Match`/`Decide` (Reviews.cs:170–360).

use serde_json::{Value, json};

/// Вердикты элемента набора (Reviews.cs:42).
pub const VERDICTS: [&str; 4] = ["take", "process", "improve", "no"];
/// Вердикты пары (Reviews.cs:43).
pub const PAIR_VERDICTS: [&str; 4] = ["a", "b", "equal", "both-bad"];
/// Решения набора (Reviews.cs:44).
pub const DECISIONS: [&str; 4] = ["done", "more", "viewed", "reject-all"];
/// Решения пар (Reviews.cs:45).
pub const PAIR_DECISIONS: [&str; 6] = [
    "approve-a",
    "approve-b",
    "reject-all",
    "more",
    "viewed",
    "equal",
];

/// Вид файла по расширению (Reviews.cs:102–110 `KindOf`); для показа в окне.
#[must_use]
pub fn kind_of(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if [".png", ".jpg", ".jpeg", ".webp"]
        .iter()
        .any(|e| lower.ends_with(e))
    {
        "image"
    } else if [".mp4", ".webm", ".mov"].iter().any(|e| lower.ends_with(e)) {
        "video"
    } else if [".wav", ".mp3", ".ogg", ".flac"]
        .iter()
        .any(|e| lower.ends_with(e))
    {
        "audio"
    } else if [".glb", ".gltf", ".blend", ".fbx", ".obj"]
        .iter()
        .any(|e| lower.ends_with(e))
    {
        "3d"
    } else if [".html", ".htm"].iter().any(|e| lower.ends_with(e)) {
        "html"
    } else {
        "other"
    }
}

/// Набор это или пары (Reviews.cs:48 `IsSet`: есть массив items).
#[must_use]
pub fn is_set(doc: &Value) -> bool {
    doc.get("items").is_some_and(Value::is_array)
}

fn items(doc: &Value) -> Vec<&Value> {
    doc.get("items")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |arr| arr.iter().collect())
}

/// id элемента с фолбэком по порядку «00» (Reviews.cs:80,191–197).
fn item_id(item: &Value, index: usize) -> String {
    item.get("id")
        .and_then(Value::as_str)
        .map_or_else(|| format!("{:02}", index + 1), ToOwned::to_owned)
}

/// Валидация создания карточки (`Create`, Reviews.cs:114–141) — сообщения
/// дословно; при успехе в `req` нормализуются id элементов и scale (10 иначе 5).
///
/// # Errors
///
/// Причина отказа текстом C# (`ArgumentException`).
pub fn validate_create(req: &mut Value) -> Result<(), String> {
    let has_pairs = req
        .get("pairs")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    let has_items = req
        .get("items")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty());
    if !has_pairs && !has_items {
        return Err("Нужен хотя бы один элемент в pairs (пары) или items (набор)".to_owned());
    }
    if has_items {
        let mut seen: Vec<String> = Vec::new();
        let Some(items) = req.get_mut("items").and_then(Value::as_array_mut) else {
            return Ok(());
        };
        for (index, item) in items.iter_mut().enumerate() {
            let i = index + 1;
            if !item.is_object() {
                return Err(format!("items[{i}] — не объект"));
            }
            if item.get("path").is_none()
                && item.get("poster").is_none()
                && item.get("link").is_none()
            {
                return Err(format!("items[{i}]: нужен path, poster или link"));
            }
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("{i:02}"), ToOwned::to_owned);
            if seen.contains(&id) {
                return Err(format!("items[{i}]: id «{id}» повторяется"));
            }
            seen.push(id.clone());
            item["id"] = json!(id);
        }
        let scale = req.get("scale").and_then(Value::as_i64).unwrap_or(5);
        req["scale"] = json!(if scale == 10 { 10 } else { 5 });
    }
    Ok(())
}

/// Идентичность стороны пары для сверки с показанным: `id` → `path` → `label`.
///
/// Тот же порядок, что у ключа фокуса UI (`pair_key`): одна правда об имени --
/// иначе UI и ядро разойдутся в том, что считать «той же парой».
fn side_key(pair: &Value, side: &str) -> String {
    let side_value = pair.get(side);
    for key in ["id", "path", "label"] {
        if let Some(text) = side_value.and_then(|v| v.get(key)).and_then(Value::as_str) {
            return text.to_owned();
        }
    }
    String::new()
}

/// Оценка одной пары (`SetPair`, Reviews.cs:170–189): likeA/likeB/comment --
/// что пришло, verdict -- из словаря (null стирает).
///
/// `expectA`/`expectB` (если пришли) -- идентичность показанной пары: файл
/// мог измениться, пока владелец смотрел, и запись по индексу попала бы в
/// ЧУЖУЮ пару. Не совпало -- отказ.
///
/// # Errors
///
/// Причина текстом C#: индекс вне pairs / verdict вне словаря; наша:
/// пара изменилась с момента показа.
pub fn set_pair(doc: &mut Value, index: usize, body: &Value, at_iso: &str) -> Result<(), String> {
    let pair = doc
        .get_mut("pairs")
        .and_then(Value::as_array_mut)
        .and_then(|arr| arr.get_mut(index))
        .ok_or_else(|| "нет такой пары".to_owned())?;
    if !pair.is_object() {
        return Err("нет такой пары".to_owned());
    }
    // Сверка идентичности ДО любой мутации: индекс мог сдвинуться после удаления соседа.
    for (field, side) in [("expectA", "a"), ("expectB", "b")] {
        if let Some(expected) = body.get(field).and_then(Value::as_str) {
            let now = side_key(pair, side);
            if expected != now {
                return Err(format!(
                    "пара изменилась: показана {field} «{expected}», а в файле «{now}»: перечитайте и повторите"
                ));
            }
        }
    }
    for key in ["likeA", "likeB", "comment"] {
        if let Some(value) = body.get(key) {
            pair[key] = value.clone();
        }
    }
    if let Some(verdict) = body.get("verdict") {
        if verdict.is_null() {
            pair.as_object_mut().map(|o| o.remove("verdict"));
        } else {
            let v = verdict.as_str().unwrap_or("");
            if !PAIR_VERDICTS.contains(&v) {
                return Err(format!("verdict «{v}»: нужно a | b | equal | both-bad"));
            }
            pair["verdict"] = json!(v);
        }
    }
    pair["ratedAt"] = json!(at_iso);
    Ok(())
}

/// Оценка элемента набора (`SetItem`, Reviews.cs:205–236): rating в шкале,
/// verdict из словаря, how/comment/tags (пустое стирает).
///
/// # Errors
///
/// Причина текстом C#: нет элемента / rating вне шкалы / verdict вне словаря.
pub fn set_item(
    doc: &mut Value,
    item_id_wanted: &str,
    body: &Value,
    at_iso: &str,
) -> Result<(), String> {
    let scale = doc.get("scale").and_then(Value::as_i64).unwrap_or(5);
    let arr = doc
        .get_mut("items")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "нет элемента".to_owned())?;
    let mut found = None;
    for (index, item) in arr.iter_mut().enumerate() {
        if item_id(item, index) == item_id_wanted {
            item["id"] = json!(item_id_wanted);
            found = Some(item);
            break;
        }
    }
    let it = found.ok_or_else(|| format!("нет элемента «{item_id_wanted}»"))?;
    if let Some(rating) = body.get("rating") {
        if rating.is_null() {
            it.as_object_mut().map(|o| o.remove("rating"));
        } else {
            let r = rating.as_i64().unwrap_or(0);
            if r < 1 || r > scale {
                return Err(format!("оценка {r} вне шкалы 1..{scale}"));
            }
            it["rating"] = json!(r);
        }
    }
    if let Some(verdict) = body.get("verdict") {
        if verdict.is_null() {
            it.as_object_mut().map(|o| o.remove("verdict"));
        } else {
            let v = verdict.as_str().unwrap_or("");
            if !VERDICTS.contains(&v) {
                return Err(format!(
                    "verdict «{v}»: нужно take | process | improve | no"
                ));
            }
            it["verdict"] = json!(v);
        }
    }
    for key in ["how", "comment"] {
        if let Some(value) = body.get(key) {
            let text = value.as_str().unwrap_or("");
            if text.is_empty() {
                it.as_object_mut().map(|o| o.remove(key));
            } else {
                it[key] = json!(text);
            }
        }
    }
    if let Some(tags) = body.get("tags") {
        let cleaned: Vec<String> = tags.as_array().map_or_else(Vec::new, |arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        });
        let mut unique: Vec<String> = Vec::new();
        for tag in cleaned {
            if !unique.contains(&tag) {
                unique.push(tag);
            }
        }
        if unique.is_empty() {
            it.as_object_mut().map(|o| o.remove("tags"));
        } else {
            it["tags"] = json!(unique);
        }
    }
    it["ratedAt"] = json!(at_iso);
    Ok(())
}

/// Сырое состояние Эло одного элемента (Reviews.cs:261–291).
#[derive(Clone, Copy)]
struct Elo {
    score: f64,
    wins: i64,
    losses: i64,
    ties: i64,
    both_bad: i64,
}

/// Рейтинг викторины (`Ranking`, Reviews.cs:261–291): Эло K=32 старт 1000 по
/// порядку `matches`; «both-bad» Эло не двигает, но считается игрой обоим.
///
/// Порядок: elo ↓, wins ↓, bothBad ↑. Только сыгравшие (>0 игр).
#[must_use]
pub fn ranking(doc: &Value) -> Value {
    let items = items(doc);
    let mut elo: Vec<Elo> = vec![
        Elo {
            score: 1000.0,
            wins: 0,
            losses: 0,
            ties: 0,
            both_bad: 0,
        };
        items.len()
    ];
    let index_of = |id: &str| -> Option<usize> {
        items.iter().position(|it| {
            it.get("id")
                .and_then(Value::as_str)
                .is_some_and(|existing| existing == id)
        })
    };
    if let Some(matches) = doc.get("matches").and_then(Value::as_array) {
        for m in matches {
            let (Some(a), Some(b)) = (
                m.get("a").and_then(Value::as_str),
                m.get("b").and_then(Value::as_str),
            ) else {
                continue;
            };
            let (Some(ai), Some(bi)) = (index_of(a), index_of(b)) else {
                continue;
            };
            let winner = m.get("winner").and_then(Value::as_str).unwrap_or("");
            if winner == "both-bad" {
                elo[ai].both_bad += 1;
                elo[bi].both_bad += 1;
                continue;
            }
            let sa = if winner == "a" {
                1.0
            } else if winner == "b" {
                0.0
            } else {
                0.5
            };
            let ea = 1.0 / (1.0 + 10f64.powf((elo[bi].score - elo[ai].score) / 400.0));
            elo[ai].score += 32.0 * (sa - ea);
            elo[bi].score += 32.0 * ((1.0 - sa) - (1.0 - ea));
            match winner {
                "a" => {
                    elo[ai].wins += 1;
                    elo[bi].losses += 1;
                }
                "b" => {
                    elo[bi].wins += 1;
                    elo[ai].losses += 1;
                }
                _ => {
                    elo[ai].ties += 1;
                    elo[bi].ties += 1;
                }
            }
        }
    }
    let mut rows: Vec<(usize, Elo)> = elo
        .iter()
        .enumerate()
        .filter(|(_, e)| e.wins + e.losses + e.ties + e.both_bad > 0)
        .map(|(i, e)| (i, *e))
        .collect();
    rows.sort_by(|a, b| {
        b.1.score
            .partial_cmp(&a.1.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.1.wins.cmp(&a.1.wins))
            .then(a.1.both_bad.cmp(&b.1.both_bad))
    });
    Value::Array(
        rows.iter()
            .map(|(i, e)| {
                let it = items[*i];
                json!({
                    "id": item_id(it, *i),
                    "label": it.get("label"),
                    "elo": e.score.round(),
                    "wins": e.wins,
                    "losses": e.losses,
                    "ties": e.ties,
                    "bothBad": e.both_bad,
                    "games": e.wins + e.losses + e.ties + e.both_bad,
                    "rating": it.get("rating"),
                    "verdict": it.get("verdict"),
                })
            })
            .collect(),
    )
}

/// Ответ викторины (`Match`, Reviews.cs:241–259): {a,b,winner} добавить,
/// {undo} убрать последний, {reset} начать заново. Возвращает {matches, ranking}.
///
/// # Errors
///
/// Причина текстом C#: нет элемента / пара из одного / winner вне словаря.
pub fn apply_match(doc: &mut Value, body: &Value, at_iso: &str) -> Result<Value, String> {
    let mut matches = doc
        .get("matches")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if body.get("reset").and_then(Value::as_bool) == Some(true) {
        matches.clear();
    } else if body.get("undo").and_then(Value::as_bool) == Some(true) {
        matches.pop();
    } else {
        let a = body.get("a").and_then(Value::as_str).unwrap_or("");
        let b = body.get("b").and_then(Value::as_str).unwrap_or("");
        let w = body.get("winner").and_then(Value::as_str).unwrap_or("");
        let ids: Vec<String> = items(doc)
            .iter()
            .enumerate()
            .map(|(i, it)| item_id(it, i))
            .collect();
        if !ids.iter().any(|id| id == a) {
            return Err(format!("нет элемента «{a}»"));
        }
        if !ids.iter().any(|id| id == b) {
            return Err(format!("нет элемента «{b}»"));
        }
        if a == b {
            return Err("пара из одного элемента".to_owned());
        }
        if !PAIR_VERDICTS.contains(&w) {
            return Err("winner: a | b | equal | both-bad".to_owned());
        }
        matches.push(json!({"a": a, "b": b, "winner": w, "at": at_iso}));
    }
    doc["matches"] = Value::Array(matches.clone());
    let ranking = ranking(doc);
    doc["ranking"] = ranking.clone();
    Ok(json!({"matches": matches.len(), "ranking": ranking}))
}

/// Сводка набора (`Summary`, Reviews.cs:330–350).
#[must_use]
pub fn summary(doc: &Value) -> Value {
    let items = items(doc);
    let brief = |it: &Value, index: usize| -> Value {
        let mut x = json!({
            "id": item_id(it, index),
            "label": it.get("label"),
            "path": it.get("path"),
        });
        for key in ["rating", "how", "comment", "tags", "group"] {
            if let Some(value) = it.get(key) {
                if !value.is_null() {
                    x[key] = value.clone();
                }
            }
        }
        x
    };
    let of = |verdict: &str| -> Value {
        let mut rows: Vec<(i64, Value)> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.get("verdict").and_then(Value::as_str) == Some(verdict))
            .map(|(i, it)| {
                (
                    it.get("rating").and_then(Value::as_i64).unwrap_or(0),
                    brief(it, i),
                )
            })
            .collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.0));
        Value::Array(rows.into_iter().map(|(_, brief)| brief).collect())
    };
    let ratings: Vec<i64> = items
        .iter()
        .filter_map(|it| it.get("rating").and_then(Value::as_i64))
        .collect();
    let avg = if ratings.is_empty() {
        Value::Null
    } else {
        let sum: i64 = ratings.iter().sum();
        let avg = f64::from(i32::try_from(sum).unwrap_or(i32::MAX))
            / f64::from(u32::try_from(ratings.len()).unwrap_or(u32::MAX));
        json!((avg * 100.0).round() / 100.0)
    };
    json!({
        "take": of("take"),
        "process": of("process"),
        "improve": of("improve"),
        "no": of("no"),
        "unmarked": items.iter().filter(|it| it.get("verdict").is_none_or(Value::is_null)).count(),
        "avgRating": avg,
        "scale": doc.get("scale").cloned().unwrap_or_else(|| json!(5)),
    })
}

/// Сводка пар (`tally`, Reviews.cs:321–325): сколько выиграла каждая сторона.
#[must_use]
pub fn tally(doc: &Value) -> Value {
    let count = |verdict: &str| -> usize {
        doc.get("pairs")
            .and_then(Value::as_array)
            .map_or(0, |pairs| {
                pairs
                    .iter()
                    .filter(|p| p.get("verdict").and_then(Value::as_str) == Some(verdict))
                    .count()
            })
    };
    json!({
        "a": count("a"),
        "b": count("b"),
        "equal": count("equal"),
        "bothBad": count("both-bad"),
    })
}

/// Итоговое решение (`Decide`, Reviews.cs:296–327): словарь зависит от вида;
/// наборы получают summary+ranking, пары — tally; `viewed` без отметок
/// оставляет статус `viewed`, иначе `done`.
///
/// # Errors
///
/// Причина текстом C# при decision вне словаря вида.
pub fn decide(doc: &mut Value, body: &Value, at_iso: &str) -> Result<(), String> {
    let allowed: &[&str] = if is_set(doc) {
        &DECISIONS
    } else {
        &PAIR_DECISIONS
    };
    let decision = body.get("decision").and_then(Value::as_str);
    if let Some(decision) = decision {
        if !allowed.contains(&decision) {
            return Err(format!(
                "decision «{decision}»: нужно {}",
                allowed.join(" | ")
            ));
        }
    }
    doc["decision"] = json!(decision);
    doc["approved"] = body.get("approved").cloned().unwrap_or(Value::Null);
    doc["comment"] = json!(body.get("comment").and_then(Value::as_str).unwrap_or(""));
    doc["improveChosen"] = body
        .get("improveChosen")
        .cloned()
        .unwrap_or_else(|| Value::Array(Vec::new()));
    doc["decidedAt"] = json!(at_iso);
    if is_set(doc) {
        let marked = items(doc).iter().any(|it| {
            it.get("verdict").is_some_and(|v| !v.is_null())
                || it.get("rating").is_some_and(|v| !v.is_null())
        });
        doc["status"] = json!(if decision == Some("viewed") && !marked {
            "viewed"
        } else {
            "done"
        });
        let summary = summary(doc);
        doc["summary"] = summary;
        let ranking = ranking(doc);
        doc["ranking"] = ranking;
    } else {
        let all_null = doc
            .get("pairs")
            .and_then(Value::as_array)
            .is_some_and(|pairs| {
                pairs
                    .iter()
                    .all(|p| p.get("verdict").is_none_or(Value::is_null))
            });
        doc["status"] = json!(if decision == Some("viewed") && all_null {
            "viewed"
        } else {
            "done"
        });
        let tally = tally(doc);
        doc["tally"] = tally;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_of_by_extension() {
        assert_eq!(kind_of("a.PNG"), "image");
        assert_eq!(kind_of("b.mp4"), "video");
        assert_eq!(kind_of("c.wav"), "audio");
        assert_eq!(kind_of("d.glb"), "3d");
        assert_eq!(kind_of("e.html"), "html");
        assert_eq!(kind_of("f.txt"), "other");
    }

    #[test]
    fn create_validation_messages() {
        let mut empty = json!({});
        assert_eq!(
            validate_create(&mut empty).unwrap_err(),
            "Нужен хотя бы один элемент в pairs (пары) или items (набор)"
        );
        let mut dup = json!({"items": [{"id":"x","path":"a.png"},{"id":"x","path":"b.png"}]});
        assert!(
            validate_create(&mut dup)
                .unwrap_err()
                .contains("повторяется")
        );
        let mut nopath = json!({"items": [{"id":"x"}]});
        assert!(
            validate_create(&mut nopath)
                .unwrap_err()
                .contains("нужен path")
        );
        let mut ok = json!({"items": [{"path":"a.png"}], "scale": 7});
        validate_create(&mut ok).expect("валидно");
        assert_eq!(ok["scale"], json!(5), "scale не 10 → 5 (Reviews.cs:133)");
        assert_eq!(ok["items"][0]["id"], json!("01"), "id по порядку");
    }

    #[test]
    fn pair_verdict_validation_and_tally() {
        let mut doc = json!({"pairs": [{"a":{"path":"a.wav"},"b":{"path":"b.wav"}}]});
        let err = set_pair(
            &mut doc,
            0,
            &json!({"verdict": "maybe"}),
            "2026-12-12T10:00:00",
        )
        .unwrap_err();
        assert_eq!(err, "verdict «maybe»: нужно a | b | equal | both-bad");
        set_pair(
            &mut doc,
            0,
            &json!({"verdict": "a", "likeA": true}),
            "2026-12-12T10:00:00",
        )
        .expect("a");
        decide(
            &mut doc,
            &json!({"decision": "approve-a"}),
            "2026-12-12T10:00:00",
        )
        .expect("decide");
        assert_eq!(doc["status"], json!("done"));
        assert_eq!(doc["tally"]["a"], json!(1));
        assert_eq!(doc["tally"]["b"], json!(0));
    }

    #[test]
    fn pair_identity_mismatch_is_refused() {
        let mut doc = json!({"pairs": [
            {"a": {"id": "A"}, "b": {"id": "B"}},
            {"a": {"id": "C"}, "b": {"id": "D"}}
        ]});
        // Владелец видел пару A/B на индексе 1, но файл изменился (A убрали).
        let err = set_pair(
            &mut doc,
            1,
            &json!({"verdict": "a", "expectA": "A", "expectB": "B"}),
            "2026-12-12T10:00:00",
        )
        .unwrap_err();
        assert!(err.contains("пара изменилась"), "{err}");
        assert!(
            doc["pairs"][1].get("verdict").is_none(),
            "чужая пара не тронута"
        );
        // Совпадающая идентичность - обычная запись.
        set_pair(
            &mut doc,
            1,
            &json!({"verdict": "a", "expectA": "C", "expectB": "D"}),
            "2026-12-12T10:00:00",
        )
        .expect("идентичность совпала");
        assert_eq!(doc["pairs"][1]["verdict"], json!("a"));
    }

    #[test]
    fn item_rating_range_and_verdict() {
        let mut doc = json!({"scale": 5, "items": [{"id": "01", "path": "a.png"}]});
        let err =
            set_item(&mut doc, "01", &json!({"rating": 9}), "2026-12-12T10:00:00").unwrap_err();
        assert_eq!(err, "оценка 9 вне шкалы 1..5");
        set_item(
            &mut doc,
            "01",
            &json!({"rating": 4, "verdict": "take", "tags": [" x ", "x", ""]}),
            "2026-12-12T10:00:00",
        )
        .expect("ok");
        assert_eq!(doc["items"][0]["tags"], json!(["x"]), "tags trim+distinct");
        let err =
            set_item(&mut doc, "99", &json!({"rating": 1}), "2026-12-12T10:00:00").unwrap_err();
        assert_eq!(err, "нет элемента «99»");
    }

    #[test]
    fn ranking_elo_and_both_bad() {
        let mut doc = json!({
            "items": [{"id":"01","label":"A"},{"id":"02","label":"B"}],
            "matches": [
                {"a":"01","b":"02","winner":"a"},
                {"a":"01","b":"02","winner":"both-bad"}
            ]
        });
        let ranked = ranking(&doc);
        let first = &ranked[0];
        assert_eq!(first["id"], json!("01"));
        assert_eq!(first["wins"], json!(1));
        assert_eq!(first["bothBad"], json!(1));
        assert_eq!(first["games"], json!(2));
        // После одной победы над равным (1000): 1000+32*(1-0.5)=1016.
        assert_eq!(first["elo"], json!(1016.0));
        // match добавляет третью игру b побеждает — ranking пересчитан.
        apply_match(
            &mut doc,
            &json!({"a":"01","b":"02","winner":"b"}),
            "2026-12-12T10:00:00",
        )
        .expect("match");
        let ranked = ranking(&doc);
        assert_eq!(ranked[0]["id"], json!("02"), "B вышел вперёд");
    }

    #[test]
    fn decide_sets_summary_for_sets() {
        let mut doc = json!({
            "scale": 5,
            "items": [
                {"id":"01","label":"A","path":"a.png","rating":5,"verdict":"take"},
                {"id":"02","label":"B","path":"b.png"}
            ]
        });
        decide(
            &mut doc,
            &json!({"decision": "done"}),
            "2026-12-12T10:00:00",
        )
        .expect("decide");
        assert_eq!(doc["status"], json!("done"));
        assert_eq!(doc["summary"]["take"][0]["id"], json!("01"));
        assert_eq!(doc["summary"]["unmarked"], json!(1));
        assert_eq!(doc["summary"]["avgRating"], json!(5.0));
        // viewed без отметок — статус viewed, с отметками — done (Reviews.cs:312).
        let mut fresh = json!({"items": [{"id":"01","path":"a.png"}]});
        decide(
            &mut fresh,
            &json!({"decision": "viewed"}),
            "2026-12-12T10:00:00",
        )
        .expect("viewed");
        assert_eq!(fresh["status"], json!("viewed"));
    }
}
