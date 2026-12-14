//! `harness` CLI: канон скиллов, сборка манифеста и запись набора.
//!
//! Клиент демона (контракт studio-access): сам ничего не пишет и не читает
//! состояние студии; ходит в маршруты `GET /api/harness-skills`,
//! `POST /api/harness-manifest`, `POST /api/harness-apply`. Из диска читает
//! только файл манифеста, который владелец передал явно (`--manifest`).
//! `ensure_daemon` поднимает демон в фоне, как `make`/`ask`/`lab`.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use studio_core::Settings;

use crate::client::{Client, ClientError, ensure_daemon};

/// Справка `harness`.
const USAGE: &str = "\
ais harness skills [--json]                    — скиллы канона (что можно включить в набор)
ais harness manifest [--kind rust|cs|generic] [--skill имя]... [--out FILE]
                                                   — собрать манифест набора (JSON)
ais harness apply --dir ПУТЬ --manifest FILE [--force]
                                                   — записать набор в каталог (внутри корня студии)
ais harness export --dir ПУТЬ --manifest FILE [--name ИМЯ]
                                                   — собрать детерминированный zip набора
ais harness file --path ПУТЬ [--text ТЕКСТ | --text-file ФАЙЛ] [--force]
                                                   — создать любой текстовый файл в корне студии";

/// Команда `harness`: код возврата — по исходу подкоманды.
pub fn run(args: &[String], settings_path: &Path) -> u8 {
    match dispatch(args, settings_path) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("ERROR {err:#}");
            1
        }
    }
}

fn dispatch(args: &[String], settings_path: &Path) -> Result<u8> {
    let settings = Settings::load(settings_path);
    let api = Client::new(&settings);
    match args.first().map(String::as_str) {
        Some("skills") => {
            ensure(&api)?;
            skills(&api, args)
        }
        Some("manifest") => {
            ensure(&api)?;
            manifest(&api, args)
        }
        Some("apply") => {
            ensure(&api)?;
            apply(&api, args)
        }
        Some("export") => {
            ensure(&api)?;
            export(&api, args)
        }
        Some("file") => {
            ensure(&api)?;
            file(&api, args)
        }
        _ => {
            println!("{USAGE}");
            Ok(2)
        }
    }
}

/// Демон поднят или поднят сейчас; иначе — «что случилось + что сделать».
fn ensure(api: &Client) -> Result<()> {
    ensure_daemon(api)
        .map_err(|err| anyhow::anyhow!(err))
        .with_context(|| {
            "ais не поднялась в фоне — открой окно ais или запусти START.bat, затем повтори команду"
                .to_string()
        })
}

/// Ошибка связи с демоном → контекст «что случилось + что сделать».
fn client_context(err: ClientError) -> anyhow::Error {
    match err {
        ClientError::NotRunning => anyhow::anyhow!(
            "демон ais не отвечает — открой окно ais или запусти START.bat, затем повтори команду"
        ),
        other => anyhow::anyhow!(other)
            .context("не удалось поговорить с демоном — попробуй ещё раз, если демон жив"),
    }
}

/// Первое значение опции (`--kind rust`): нет опции или значения — пусто.
fn opt<'a>(args: &'a [String], key: &str) -> &'a str {
    args.iter()
        .position(|arg| arg == key)
        .and_then(|i| args.get(i + 1))
        .map_or("", String::as_str)
}

/// Все значения повторяемой опции (`--skill a --skill b` → `["a","b"]`).
fn all<'a>(args: &'a [String], key: &str) -> Vec<&'a str> {
    args.iter()
        .enumerate()
        .filter(|(_, arg)| *arg == key)
        .filter_map(|(i, _)| args.get(i + 1))
        .map(String::as_str)
        .collect()
}

/// Текст ошибки демона из `{error}` либо пусто.
fn error_text(body: &Value) -> String {
    body.get("error")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// `skills`: имена канона по строке (или сырой JSON с `--json`).
fn skills(api: &Client, args: &[String]) -> Result<u8> {
    let (status, body) = api
        .get_json("/api/harness-skills")
        .map_err(client_context)?;
    if status != 200 {
        bail!("демон вернул HTTP {status}: {}", error_text(&body));
    }
    if args.iter().any(|arg| arg == "--json") {
        println!("{}", serde_json::to_string_pretty(&body)?);
        return Ok(0);
    }
    let skills = body
        .get("skills")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if skills.is_empty() {
        println!("Канон скиллов пуст — проверь папку studio-rs/.agents/skills.");
        return Ok(0);
    }
    for skill in skills {
        println!("{}", skill.as_str().unwrap_or_default());
    }
    Ok(0)
}

/// `manifest`: собрать набор; печать или запись в `--out`.
fn manifest(api: &Client, args: &[String]) -> Result<u8> {
    let kind = opt(args, "--kind");
    let kind = if kind.is_empty() { "generic" } else { kind };
    let skills = all(args, "--skill");
    let payload = json!({ "project_kind": kind, "skills": skills });
    let (status, body) = api
        .post_json("/api/harness-manifest", &payload)
        .map_err(client_context)?;
    if status != 200 {
        bail!("демон вернул HTTP {status}: {}", error_text(&body));
    }
    let text = serde_json::to_string_pretty(&body)?;
    let out = opt(args, "--out");
    if out.is_empty() {
        println!("{text}");
    } else {
        std::fs::write(out, text.as_bytes())
            .with_context(|| format!("не удалось записать манифест в {out}"))?;
        println!("манифест: {out}");
    }
    Ok(0)
}

/// `apply`: записать набор из файла манифеста в каталог (внутри корня студии).
fn apply(api: &Client, args: &[String]) -> Result<u8> {
    let dir = opt(args, "--dir");
    if dir.is_empty() {
        bail!("нужен --dir ПУТЬ (куда записать набор)");
    }
    let manifest_file = opt(args, "--manifest");
    if manifest_file.is_empty() {
        bail!("нужен --manifest FILE (вывод `harness manifest --out FILE`)");
    }
    let files = manifest_files(manifest_file)?;
    let force = args.iter().any(|arg| arg == "--force");
    let payload = json!({ "target_dir": dir, "files": files, "force": force });
    let (status, body) = api
        .post_json("/api/harness-apply", &payload)
        .map_err(client_context)?;
    if status != 200 {
        bail!("демон вернул HTTP {status}: {}", error_text(&body));
    }
    let written = body
        .get("written")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    println!("Записано файлов: {} → {dir}", written.len());
    Ok(0)
}

/// `files` из файла манифеста (общий разбор `apply`/`export`).
fn manifest_files(path: &str) -> Result<Value> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("не удалось прочитать манифест {path}"))?;
    let doc: Value =
        serde_json::from_str(&text).with_context(|| format!("{path} — не JSON-манифест"))?;
    Ok(doc
        .get("files")
        .cloned()
        .unwrap_or(Value::Array(Vec::new())))
}

/// `export`: манифест из файла → детерминированный zip в каталог.
fn export(api: &Client, args: &[String]) -> Result<u8> {
    let dir = opt(args, "--dir");
    if dir.is_empty() {
        bail!("нужен --dir ПУТЬ (куда записать zip)");
    }
    let manifest_file = opt(args, "--manifest");
    if manifest_file.is_empty() {
        bail!("нужен --manifest FILE (вывод `harness manifest --out FILE`)");
    }
    let files = manifest_files(manifest_file)?;
    let name = {
        let value = opt(args, "--name");
        if value.is_empty() { "harness" } else { value }
    };
    let payload = json!({ "target_dir": dir, "name": name, "files": files });
    let (status, body) = api
        .post_json("/api/harness-export", &payload)
        .map_err(client_context)?;
    if status != 200 {
        bail!("демон вернул HTTP {status}: {}", error_text(&body));
    }
    println!(
        "ZIP: {} ({} байт)",
        body.get("path").and_then(Value::as_str).unwrap_or(""),
        body.get("bytes").and_then(Value::as_u64).unwrap_or(0)
    );
    Ok(0)
}

/// `file`: создать любой текстовый файл внутри корня студии (H10).
fn file(api: &Client, args: &[String]) -> Result<u8> {
    let path = opt(args, "--path");
    if path.is_empty() {
        bail!("нужен --path ПУТЬ (относительно корня студии, текстовое расширение)");
    }
    let from_file = opt(args, "--text-file");
    let text = if from_file.is_empty() {
        opt(args, "--text").to_string()
    } else {
        std::fs::read_to_string(from_file)
            .with_context(|| format!("не удалось прочитать текст {from_file}"))?
    };
    let force = args.iter().any(|arg| arg == "--force");
    let payload = json!({ "path": path, "content": text, "force": force });
    let (status, body) = api
        .post_json("/api/file/write", &payload)
        .map_err(client_context)?;
    if status != 200 {
        bail!("демон вернул HTTP {status}: {}", error_text(&body));
    }
    println!(
        "Записано: {} ({} байт)",
        body.get("path").and_then(Value::as_str).unwrap_or(path),
        body.get("bytes").and_then(Value::as_u64).unwrap_or(0)
    );
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn repeated_skill_option_collects_all_values() {
        let args = argv(&["manifest", "--kind", "rust", "--skill", "a", "--skill", "b"]);
        assert_eq!(all(&args, "--skill"), vec!["a", "b"]);
        assert_eq!(opt(&args, "--kind"), "rust");
        assert_eq!(opt(&args, "--нет"), "");
        assert!(all(&args, "--нет").is_empty());
    }

    #[test]
    fn skill_option_without_value_is_ignored() {
        let args = argv(&["--skill"]);
        assert!(
            all(&args, "--skill").is_empty(),
            "без значения опция ничего не добавляет"
        );
    }
}
