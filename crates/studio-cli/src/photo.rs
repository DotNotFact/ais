//! Локальный импорт выполняется в процессе CLI. Движок и демон не запускаются.
use anyhow::{Result, bail};
use std::path::Path;
use std::process::ExitCode;
use studio_api::custom_photo::{self, Selection};
use studio_core::Settings;

const HELP:&str="ais photo check|apply [--model <путь.safetensors> --license <MIT|Apache-2.0|CC0|свой|OpenRAIL++-M>] [--workflow <граф.json>] [--expect <код проверки>]
ais photo status|rollback
check проверяет файлы без записи, apply подключает их после проверки.
Для первой модели без графа используется базовый граф фото. Затем можно менять любой файл отдельно.
OpenRAIL++-M доступна только для SDXL Base 1.0 после проверки SHA-256. Условия лицензии сохраняются.
Укажите реальную лицензию модели. После смены пары перезапустите уже открытый AIS.";

fn execute(args: &[String], s: &Settings) -> Result<Selection> {
    let Some((action, flags)) = args.split_first() else {
        bail!("{HELP}")
    };
    match action.as_str() {
        "status" if flags.is_empty() => return Ok(custom_photo::status(s)?),
        "rollback" if flags.is_empty() => return Ok(custom_photo::rollback(s)?),
        "check" | "apply" => {}
        _ => bail!("{HELP}"),
    }
    let mut model = None;
    let mut workflow = None;
    let mut license = None;
    let mut expected = None;
    for pair in flags.chunks(2) {
        let [flag, value] = pair else { bail!("{HELP}") };
        if value.trim().is_empty() || value.starts_with("--") {
            bail!("{HELP}");
        }
        match flag.as_str() {
            "--model" if model.is_none() => model = Some(Path::new(value)),
            "--workflow" if workflow.is_none() => workflow = Some(Path::new(value)),
            "--expect" if action == "apply" && expected.is_none() => {
                expected = Some(value.as_str());
            }
            "--license" if license.is_none() => license = Some(value.as_str()),
            _ => bail!("Неизвестный или повторный аргумент {flag}\n{HELP}"),
        }
    }
    if let Some(id) = expected {
        return Ok(custom_photo::apply_checked(
            s, model, workflow, license, id,
        )?);
    }
    Ok(custom_photo::select(
        s,
        model,
        workflow,
        license,
        action == "apply",
    )?)
}

pub fn run(args: &[String], settings_path: &Path) -> ExitCode {
    if args.is_empty() || matches!(args,[flag] if flag=="--help"||flag=="help") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match execute(args, &Settings::load(settings_path)) {
        Ok(report) => {
            println!(
                "Рецепт {}\nМодель {}\nГраф {}\nЛицензия {}",
                report.key, report.checkpoint, report.workflow, report.license
            );
            if args[0] == "check" {
                println!("Код проверки для apply --expect {}", report.preview_id);
            }
            match args[0].as_str() {
                "check" => println!(
                    "Проверка файлов и подстановка прошли. Генерация не запускалась, выбор не изменён."
                ),
                "apply" | "rollback" => println!(
                    "Выбор сохранён. Чтобы обновить список рецептов, перезапустите уже открытый AIS."
                ),
                _ => {}
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("ERROR {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_commands_are_rejected_before_accessing_storage() {
        for line in [
            "status --model x",
            "check --workflow",
            "apply --workflow a --workflow b",
            "apply --run true",
            "rollback --force",
            "apply --model --workflow",
        ] {
            let args: Vec<_> = line.split_whitespace().map(str::to_owned).collect();
            assert!(
                execute(&args, &Settings::default())
                    .unwrap_err()
                    .to_string()
                    .contains("ais photo"),
                "{line}"
            );
        }
    }
}
