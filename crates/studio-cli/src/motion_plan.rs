//! Pre-production only. The board contains no paths and never enqueues work.
use serde_json::{Value, json};
use std::process::ExitCode;

const PRESET: &str = include_str!("saas-board.json");

fn plan(args: &[String]) -> Result<Value, &'static str> {
    if !(4..=5).contains(&args.len())
        || args[..4].iter().any(|text| {
            text.trim().is_empty()
                || text.chars().count() > 80
                || text.chars().any(char::is_control)
        })
    {
        return Err("Нужны продукт, задача, результат и призыв. Каждая строка до 80 символов.");
    }
    let mut board: Value = serde_json::from_str(PRESET).map_err(|_| "Повреждён пресет")?;
    let fps = board["fps"].as_u64().ok_or("Нет частоты кадров")?;
    let base = board["frames"].as_u64().ok_or("Нет длительности")?;
    let total = if let Some(raw) = args.get(4) {
        let seconds = raw.parse::<u64>().map_err(|_| "Нужны целые секунды")?;
        if !(12..=60).contains(&seconds) {
            return Err("Длительность от 12 до 60 секунд");
        }
        seconds * fps
    } else {
        base
    };
    if base == 0 || total == 0 {
        return Err("Пустой таймлайн");
    }
    let mut start = 0;
    for shot in board["shots"].as_array_mut().ok_or("Нет сцен")? {
        let text = shot["field"].as_u64().ok_or("Ошибка титра")?;
        let source = shot["end"].as_u64().ok_or("Ошибка тайминга")?;
        let end = (source * total + base / 2) / base;
        if end <= start || end > total || text >= 4 {
            return Err("Ошибка границ сцены");
        }
        let index = usize::try_from(text).map_err(|_| "Ошибка титра")?;
        shot["caption"] = json!(args[index].trim());
        shot["start"] = json!(start);
        shot["end"] = json!(end);
        shot["keyframes"] = json!([start, start + (end - start) / 3, end - 1]);
        start = end;
    }
    if start != total {
        return Err("Таймлайн не заполнен");
    }
    board["frames"] = json!(total);
    Ok(board)
}

fn attach(board: &mut Value, data: &str) -> Result<(), &'static str> {
    let choice: Value = serde_json::from_str(data.trim_start_matches('\u{feff}'))
        .map_err(|_| "Ошибка JSON выбора")?;
    let items = choice["items"].as_array().ok_or("Нет выбранных кадров")?;
    let shots = board["shots"].as_array_mut().ok_or("Нет сцен")?;
    let mut ids = std::collections::BTreeSet::new();
    if !(2..=shots.len() * 3).contains(&items.len()) {
        return Err("Выберите как минимум два кадра");
    }
    for shot in &mut *shots {
        shot["references"] = json!([]);
    }
    for item in items {
        let id = item["id"].as_str().ok_or("Нет номера")?;
        let n = id
            .strip_prefix('r')
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("Некорректный номер")?;
        let note = item["note"].as_str().unwrap_or("").trim();
        if !(1..=shots.len() * 3).contains(&n)
            || format!("r{n:02}") != id
            || !ids.insert(n)
            || note.is_empty()
            || note.chars().count() > 500
        {
            return Err("Повтор кадра, неверный номер или нет краткого комментария");
        }
        let shot = &mut shots[(n - 1) / 3];
        let index = (n - 1) % 3;
        let key = shot["keyframes"][index].clone();
        shot["references"]
            .as_array_mut()
            .ok_or("Ошибка ссылок")?
            .push(json!({
                "id":id, "note":note, "target_frame":key, "usage":"reference_only"
            }));
    }
    board["status"] = json!("ready_for_still_design");
    board["queued"] = json!(false);
    Ok(())
}

fn prepare(args: &[String]) -> Result<Value, &'static str> {
    use std::io::Read;
    if let Some((flag, fields)) = args.split_last()
        && flag == "--selection-stdin"
    {
        let mut board = plan(fields)?;
        let mut data = String::new();
        std::io::stdin()
            .take(65537)
            .read_to_string(&mut data)
            .map_err(|_| "Не удалось прочитать выбор")?;
        if data.len() > 65536 {
            return Err("Слишком большой файл выбора");
        }
        attach(&mut board, &data)?;
        Ok(board)
    } else {
        plan(args)
    }
}

pub fn run(args: &[String]) -> ExitCode {
    match prepare(args) {
        Ok(board) => {
            println!("{board}");
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("ERROR {msg}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_is_contiguous_and_owner_gated() {
        let mut args = vec![
            "AIS".to_owned(),
            "Идея".to_owned(),
            "Монтаж".to_owned(),
            "Начать".to_owned(),
        ];
        for seconds in [None, Some("12"), Some("31"), Some("60")] {
            args.truncate(4);
            if let Some(s) = seconds {
                args.push(s.to_string());
            }
            let board = plan(&args).unwrap();
            let shots = board["shots"].as_array().unwrap();
            assert_eq!(board["status"], "awaiting_owner");
            assert_eq!(shots[0]["start"], 0);
            assert_eq!(shots.last().unwrap()["end"], board["frames"]);
            assert_eq!(shots.last().unwrap()["caption"], "Начать");
            for shot in shots {
                let keys = shot["keyframes"].as_array().unwrap();
                assert_eq!(keys[0], shot["start"]);
                assert!(keys[0].as_u64() < keys[1].as_u64());
                assert!(keys[1].as_u64() < keys[2].as_u64());
                assert!(keys[2].as_u64() < shot["end"].as_u64());
            }
            let mut selected = board.clone();
            for invalid in [
                r#"{"items":[]}"#,
                r#"{"items":[{"id":"r01","note":"a"},{"id":"r01","note":"b"}]}"#,
                r#"{"items":[{"id":"r00","note":"a"},{"id":"r28","note":"b"}]}"#,
            ] {
                assert!(attach(&mut selected, invalid).is_err());
            }
            attach(
                &mut selected,
                r#"{"items":[{"id":"r01","note":"a"},{"id":"r27","note":"b"}]}"#,
            )
            .unwrap();
            assert_eq!(
                selected["shots"][8]["references"][0]["target_frame"],
                shots[8]["keyframes"][2]
            );
            assert_eq!(selected["queued"], false);
            for w in shots.windows(2) {
                assert_eq!(w[0]["end"], w[1]["start"]);
                assert!(w[0]["keyframes"][2].as_u64() < w[1]["start"].as_u64());
            }
        }
        args[4] = "0".into();
        assert!(plan(&args).is_err());
        assert!(plan(&[]).is_err());
    }
}
