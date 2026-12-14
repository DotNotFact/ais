//! `models`: реестр моделей и корней студии (`GET /api/models`).
//!
//! Клиент демона: только читает, ничего не пишет. Печатает корни и модели
//! человеческими строками (`--json` не нужен: полный ответ - в API).

use std::path::Path;

use anyhow::{Result, bail};
use serde_json::Value;
use studio_core::Settings;

use crate::client::{Client, ClientError, ensure_daemon};

pub fn run(settings_path: &Path) -> u8 {
    match dispatch(settings_path) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("ERROR {err:#}");
            1
        }
    }
}

fn dispatch(settings_path: &Path) -> Result<u8> {
    let settings = Settings::load(settings_path);
    let api = Client::new(&settings);
    ensure_daemon(&api).map_err(|e| anyhow::anyhow!(e))?;
    let (status, body) = api.get_json("/api/models").map_err(|e| match e {
        ClientError::NotRunning => anyhow::anyhow!("демон AIS не отвечает - запусти START.bat"),
        other => anyhow::anyhow!(other),
    })?;
    if status != 200 {
        bail!(
            "демон вернул HTTP {status}: {}",
            body.get("error").and_then(Value::as_str).unwrap_or("")
        );
    }
    let roots = body
        .get("roots")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    println!("корни ({}):", roots.len());
    for (name, path) in &roots {
        println!("  {name:<8} {}", path.as_str().unwrap_or(""));
    }
    let models = body
        .get("models")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    println!("модели ({}):", models.len());
    for m in &models {
        println!(
            "  {:<28} {}/{}",
            m.get("id").and_then(Value::as_str).unwrap_or(""),
            m.get("root").and_then(Value::as_str).unwrap_or(""),
            m.get("path").and_then(Value::as_str).unwrap_or("")
        );
    }
    Ok(0)
}
