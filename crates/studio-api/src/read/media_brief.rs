//! Queue payloads carry the source, never a trusted client-generated prompt.
use super::{BuildError, BuildRequest, Engine, Kind, Map, Value};
use std::collections::{HashMap, HashSet};

fn invalid(field: &str) -> BuildError {
    BuildError::MediaBrief(field.into())
}

fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str, BuildError> {
    let s = v[key].as_str().ok_or_else(|| invalid(key))?.trim();
    if s.chars().count() < 2
        || s.contains(['<', '>'])
        || s.chars().any(char::is_control)
        || s.chars().all(|c| matches!(c, '?' | '—' | '-'))
        || matches!(s.to_lowercase().as_str(), "todo" | "tbd" | "потом")
    {
        return Err(invalid(key));
    }
    Ok(s)
}

fn interval(
    value: &Value,
    left_index: usize,
    right_index: usize,
) -> Result<(f64, f64), BuildError> {
    let left = value[left_index]
        .as_f64()
        .ok_or_else(|| invalid("interval"))?;
    let right = value[right_index]
        .as_f64()
        .ok_or_else(|| invalid("interval"))?;
    if left < 0. || left >= right {
        return Err(invalid("interval"));
    }
    Ok((left, right))
}

struct Envelope<'a> {
    media_brief: &'a Value,
    job: &'a Value,
    kind: Kind,
    engine: Engine,
    features: [&'static str; 3],
}

fn parse_envelope<'a>(
    payload: &'a Map<String, Value>,
    req: &BuildRequest,
) -> Result<Option<Envelope<'a>>, BuildError> {
    let Some(media_brief) = payload.get("mediaBrief") else {
        return Ok(None);
    };
    let job = &media_brief["job"];
    if payload.get("enqueue") != Some(&Value::Bool(true))
        || payload.get("mode").and_then(Value::as_str) != Some("raw")
        || req.recipe.as_deref() != Some(field(job, "recipe")?)
        || req.topic.as_deref() != Some(field(job, "topic")?)
        || [
            "text",
            "voice",
            "textFile",
            "promptFile",
            "voiceId",
            "force",
            "image",
            "rawMesh",
        ]
        .iter()
        .any(|key| payload.contains_key(*key))
    {
        return Err(invalid("job / enqueue / raw"));
    }
    let (kind, engine, features) = match field(media_brief, "kind")? {
        "photo" => (Kind::Images, Engine::Comfy, ["surface", "light", "optics"]),
        "video" => (
            Kind::Videos,
            Engine::Comfy,
            ["continuity", "camera", "beats"],
        ),
        "mesh" => (
            Kind::ThreeD,
            Engine::Comfy,
            ["scale", "geometry", "surface"],
        ),
        "music" => (Kind::Audio, Engine::Comfy, ["form", "tempo", "mix"]),
        "voice" => (Kind::Audio, Engine::Tts, ["identity", "delivery", "mix"]),
        _ => return Err(invalid("kind")),
    };
    Ok(Some(Envelope {
        media_brief,
        job,
        kind,
        engine,
        features,
    }))
}

fn apply_prompt(
    req: &mut BuildRequest,
    job: &Value,
    engine: Engine,
    parts: &[String],
) -> Result<(), BuildError> {
    let prompt = parts.join(". ");
    if engine == Engine::Tts {
        req.text = Some(field(job, "text")?.to_owned());
        req.voice = Some(prompt);
    } else {
        req.text = Some(prompt);
    }
    Ok(())
}

pub(super) fn prepare(
    p: &Map<String, Value>,
    req: &mut BuildRequest,
) -> Result<Option<(Kind, Engine)>, BuildError> {
    let Some(envelope) = parse_envelope(p, req)? else {
        return Ok(None);
    };
    let Envelope {
        media_brief: b,
        job,
        kind,
        engine,
        features,
    } = envelope;
    let mut parts = vec![field(b, "goal")?.to_owned(), field(b, "output")?.to_owned()];
    let objects = b["objects"]
        .as_array()
        .filter(|a| (1..=100).contains(&a.len()))
        .ok_or_else(|| invalid("objects"))?;
    let mut links = HashMap::new();
    if let Some(joins) = b.get("joins") {
        for link in joins.as_array().ok_or_else(|| invalid("joins"))? {
            let index = |k: &str| {
                link[k]
                    .as_u64()
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or_else(|| invalid(k))
            };
            let pair = (index("a")?, index("b")?);
            if links.insert(pair, field(link, "reason")?).is_some() {
                return Err(invalid("duplicate join"));
            }
        }
    }
    let mut seen = HashSet::new();
    let mut boxes: Vec<Vec<(f64, f64)>> = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        for key in ["name", "role"] {
            let s = field(obj, key)?;
            if !seen.insert((
                key,
                s.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase(),
            )) {
                return Err(invalid(key));
            }
            parts.push(s.to_owned());
        }
        for key in features {
            parts.push(field(obj, key)?.to_owned());
        }
        let mut zones = HashSet::new();
        for zone in obj["zones"]
            .as_array()
            .filter(|a| (1..=64).contains(&a.len()))
            .ok_or_else(|| invalid("zones"))?
        {
            let name = field(zone, "part")?;
            if !zones.insert(name.to_lowercase()) {
                return Err(invalid("part"));
            }
            field(zone, "check")?;
            parts.push(format!("{name} — {}", field(zone, "detail")?));
        }
        let mut axes = Vec::new();
        if kind != Kind::Audio {
            let v = &obj["box"];
            if v.as_array().is_none_or(|a| a.len() != 4) {
                return Err(invalid("box"));
            }
            axes.extend([interval(v, 0, 2)?, interval(v, 1, 3)?]);
            if axes.iter().any(|(_, r)| *r > 1.) {
                return Err(invalid("box"));
            }
            parts.push(format!("box {v}"));
        }
        if matches!(kind, Kind::Videos | Kind::Audio) {
            let v = &obj["time"];
            if v.as_array().is_none_or(|a| a.len() != 2) {
                return Err(invalid("time"));
            }
            axes.push(interval(v, 0, 1)?);
            parts.push(format!("time {v} s"));
        }
        for (j, prev) in boxes.iter().enumerate() {
            if axes.iter().zip(prev).all(|((l, r), (a, b))| l < b && r > a) {
                parts.push(
                    links
                        .remove(&(j + 1, i + 1))
                        .ok_or_else(|| invalid("overlap"))?
                        .to_owned(),
                );
            }
        }
        boxes.push(axes);
    }
    if !links.is_empty() {
        return Err(invalid("unused joins"));
    }
    apply_prompt(req, job, engine, &parts)?;
    Ok(Some((kind, engine)))
}
