//! Тесты TTS-адаптера: командная строка `tts_say.py` дословно (Tts.cs:40–52), разбор
//! вывода («PROGRESS i/n», `.wav`-строки, «PREP») на настоящих temp-файлах, план
//! переименования, ошибка падения. СКРИПТ НЕ ЗАПУСКАЕТСЯ (правило 2) — только сборка
//! команды и разбор строк.

use std::path::{Path, PathBuf};

use studio_media::tts::{
    PrepCard, TtsJob, TtsLine, TtsRecipe, build_command, build_prep_command, exit_error,
    parse_line, parse_prep_json, prep_done_report, progress_report, python_path, rename_targets,
    script_path, voice_txt_path, zero_wav, zero_wav_error,
};

mod common;

fn strs(args: &[std::ffi::OsString]) -> Vec<String> {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn script_and_python_paths() {
    let ai = Path::new(r"D:\AI");
    // Tts.cs:17: пустой r.TtsScript → AiRoot\tools\tts_say.py
    assert_eq!(script_path(ai, None), ai.join("tools").join("tts_say.py"));
    assert_eq!(
        script_path(ai, Some("")),
        ai.join("tools").join("tts_say.py")
    );
    assert_eq!(
        script_path(ai, Some(r"tools\my_tts.py")),
        ai.join(r"tools\my_tts.py")
    );
    // Tts.cs:39: r.TtsPython (относительный → AiRoot\), иначе s.TtsPython
    let settings_py = ai.join(r"tts-venv\Scripts\python.exe");
    assert_eq!(python_path(ai, &settings_py, None), settings_py);
    assert_eq!(python_path(ai, &settings_py, Some("")), settings_py);
    assert_eq!(
        python_path(ai, &settings_py, Some(r"other\py.exe")),
        ai.join(r"other\py.exe")
    );
    // C# Path.Combine с абсолютным вторым аргументом даёт его же
    assert_eq!(
        python_path(ai, &settings_py, Some(r"C:\py\python.exe")),
        Path::new(r"C:\py\python.exe")
    );
    // Tts.cs:14: {stamp}_{Name}_voice.txt в RunsDir
    assert_eq!(
        voice_txt_path(Path::new(r"D:\AI\output\runs"), "20260206-150000", "Котик"),
        Path::new(r"D:\AI\output\runs\20260206-150000_Котик_voice.txt")
    );
}

#[test]
fn build_command_verbatim_order() {
    // Tts.cs:40–52, дословный порядок:
    // python -I <script> --file <txt> --topic <t> --name <n> --takes <N> [r.TtsArgs]
    // [j.VoiceArgs] [--instruct <i>] [--prep <stress>]
    let ai = Path::new(r"D:\AI");
    let python = ai.join(r"tts-venv\Scripts\python.exe");
    let script = script_path(ai, None);
    let txt = Path::new(r"D:\AI\output\runs\20260206-150000_demo_voice.txt");
    let tts_args = vec![
        String::from("--extra"),
        String::from(concat!("{ai}", "\\cfg.json")),
    ];
    let voice_args = vec![String::from("--voice"), String::from("anna")];
    let job = TtsJob {
        topic: "demo",
        name: "Котик",
        takes: 3,
        voice_lines: &["привет".to_string()],
        voice_args: &voice_args,
        voice_instruct: Some("спокойно"),
        stress: None,
    };
    let recipe = TtsRecipe {
        tts_python: None,
        tts_script: None,
        tts_args: &tts_args,
        tts_stress: Some("recipe_stress"),
    };
    let args = build_command(&python, &script, txt, &job, &recipe, r"D:\AI", true);
    let a = strs(&args);
    assert_eq!(a[0], python.to_string_lossy());
    assert_eq!(a[1], "-I");
    assert_eq!(a[2], script.to_string_lossy());
    assert_eq!(&a[3..5], ["--file", txt.to_string_lossy().as_ref()]);
    assert_eq!(&a[5..7], ["--topic", "demo"]);
    assert_eq!(&a[7..9], ["--name", "Котик"]);
    assert_eq!(&a[9..11], ["--takes", "3"]);
    // r.TtsArgs: {ai} → AiRoot (Tts.cs:48)
    assert_eq!(&a[11..13], ["--extra", r"D:\AI\cfg.json"]);
    // j.VoiceArgs (Tts.cs:49)
    assert_eq!(&a[13..15], ["--voice", "anna"]);
    // --instruct (Tts.cs:50)
    let idx = a
        .iter()
        .position(|s| s == "--instruct")
        .expect("--instruct");
    assert_eq!(a[idx + 1], "спокойно");
    // --prep: inProc (s.TtsPrep && tts_say.py), stress = j.Stress ?? r.TtsStress ?? plain
    let idx = a.iter().position(|s| s == "--prep").expect("--prep");
    assert_eq!(a[idx + 1], "recipe_stress");
}

#[test]
fn build_command_stress_precedence() {
    // j.Stress важнее r.TtsStress (Tts.cs:18: j.Stress ?? r.TtsStress ?? "plain")
    let ai = Path::new(r"D:\AI");
    let python = ai.join("python.exe");
    let script = script_path(ai, None);
    let txt = Path::new("voice.txt");
    let job_base = TtsJob {
        topic: "t",
        name: "n",
        takes: 1,
        voice_lines: &[],
        voice_args: &[],
        voice_instruct: None,
        stress: None,
    };
    let recipe_base = TtsRecipe {
        tts_python: None,
        tts_script: None,
        tts_args: &[],
        tts_stress: None,
    };

    let job = TtsJob {
        stress: Some("job_stress"),
        ..job_base.clone()
    };
    let recipe = TtsRecipe {
        tts_stress: Some("recipe_stress"),
        ..recipe_base.clone()
    };
    let a = strs(&build_command(
        &python, &script, txt, &job, &recipe, r"D:\AI", true,
    ));
    let idx = a.iter().position(|s| s == "--prep").expect("--prep");
    assert_eq!(a[idx + 1], "job_stress", "j.Stress важнее r.TtsStress");

    // Ни там, ни там → "plain"
    let a = strs(&build_command(
        &python,
        &script,
        txt,
        &job_base,
        &recipe_base,
        r"D:\AI",
        true,
    ));
    let idx = a.iter().position(|s| s == "--prep").expect("--prep");
    assert_eq!(a[idx + 1], "plain");
}

#[test]
fn build_command_prep_and_instruct_guards() {
    // --prep только inProc (s.TtsPrep && tts_say.py, без учёта регистра, Tts.cs:21);
    // --instruct только при непустой инструкции (C# IsNullOrWhiteSpace, Tts.cs:50).
    let ai = Path::new(r"D:\AI");
    let python = ai.join("python.exe");
    let script = script_path(ai, None);
    let txt = Path::new("voice.txt");
    let job_base = TtsJob {
        topic: "t",
        name: "n",
        takes: 1,
        voice_lines: &[],
        voice_args: &[],
        voice_instruct: None,
        stress: None,
    };
    let recipe_base = TtsRecipe {
        tts_python: None,
        tts_script: None,
        tts_args: &[],
        tts_stress: None,
    };

    // s.TtsPrep=false → нет --prep
    let a = strs(&build_command(
        &python,
        &script,
        txt,
        &job_base,
        &recipe_base,
        r"D:\AI",
        false,
    ));
    assert!(
        !a.iter().any(|s| s == "--prep"),
        "tts_prep=false → нет --prep"
    );

    // Чужой скрипт → нет --prep
    let other = ai.join(r"tools\other_tts.py");
    let a = strs(&build_command(
        &python,
        &other,
        txt,
        &job_base,
        &recipe_base,
        r"D:\AI",
        true,
    ));
    assert!(
        !a.iter().any(|s| s == "--prep"),
        "чужой скрипт → нет --prep"
    );

    // TTS_SAY.PY без учёта регистра — inProc
    let upper = ai.join(r"tools\TTS_SAY.PY");
    let a = strs(&build_command(
        &python,
        &upper,
        txt,
        &job_base,
        &recipe_base,
        r"D:\AI",
        true,
    ));
    assert!(
        a.iter().any(|s| s == "--prep"),
        "TTS_SAY.PY без учёта регистра — inProc"
    );

    // Пустая инструкция → нет --instruct
    let job = TtsJob {
        voice_instruct: Some("   "),
        ..job_base
    };
    let a = strs(&build_command(
        &python,
        &script,
        txt,
        &job,
        &recipe_base,
        r"D:\AI",
        false,
    ));
    assert!(
        !a.iter().any(|s| s == "--instruct"),
        "пустая инструкция → нет флага"
    );
}

#[test]
fn build_prep_command_verbatim() {
    // Tts.cs:107,113: python -I <AiRoot>\tools\tts_prep.py --file <f> --format <fmt>
    // --json <f.prep.json>
    let ai = Path::new(r"D:\AI");
    let python = ai.join(r"tts-venv\Scripts\python.exe");
    let file = Path::new(r"D:\AI\output\runs\demo.txt");
    let a = strs(&build_prep_command(&python, ai, file, "episode"));
    assert_eq!(a[0], python.to_string_lossy());
    assert_eq!(a[1], "-I");
    assert_eq!(a[2], ai.join("tools").join("tts_prep.py").to_string_lossy());
    assert_eq!(
        &a[3..7],
        [
            "--file",
            r"D:\AI\output\runs\demo.txt",
            "--format",
            "episode"
        ]
    );
    assert_eq!(&a[7..9], ["--json", r"D:\AI\output\runs\demo.prep.json"]);
}

#[test]
fn parse_progress_lines() {
    // Tts.cs:10: ^PROGRESS (\d+)/(\d+) — якорь в начале, хвост произвольный
    assert_eq!(
        parse_line("PROGRESS 3/10"),
        Some(TtsLine::Progress { done: 3, total: 10 })
    );
    assert_eq!(
        parse_line("PROGRESS 0/0"),
        Some(TtsLine::Progress { done: 0, total: 0 })
    );
    assert_eq!(
        parse_line("PROGRESS 12/12 дубль готов"),
        Some(TtsLine::Progress {
            done: 12,
            total: 12
        })
    );
    assert_eq!(
        parse_line("PROGRESS 3/10"),
        Some(TtsLine::Progress { done: 3, total: 10 })
    );
    // Не разбирается: якорь, не-цифры, переполнение
    assert_eq!(parse_line("xPROGRESS 3/10"), None);
    assert_eq!(parse_line("PROGRESS abc/3"), None);
    assert_eq!(parse_line("PROGRESS 3/"), None);
    assert_eq!(parse_line("PROGRESS /3"), None);
    assert_eq!(parse_line("PROGRESS 99999999999/1"), None);
    assert_eq!(parse_line("просто текст"), None);
}

#[test]
fn parse_prep_and_wav_lines_real_files() {
    // PREP (Tts.cs:63): файл существует
    let tmp = common::temp_dir("tstprep");
    let prep = tmp.join("prepared.txt");
    std::fs::write(&prep, b"tekst").expect("prep записан");
    assert_eq!(
        parse_line(&format!("PREP {}", prep.to_string_lossy())),
        Some(TtsLine::Prep(prep))
    );
    assert_eq!(parse_line("PREP нет-такого-файла.txt"), None);

    // wav (Tts.cs:66–67): первая часть по двойному пробелу, файл существует
    let wav = tmp.join("p01.wav");
    std::fs::write(&wav, b"RIFF").expect("wav записан");
    assert_eq!(
        parse_line(&format!(
            "{}  двойной пробел и хвост",
            wav.to_string_lossy()
        )),
        Some(TtsLine::Wav(wav.clone()))
    );
    // Один пробел — часть пути «файл хвост» не .wav → нет
    assert_eq!(
        parse_line(&format!("{} хвост", wav.to_string_lossy())),
        None
    );
    // Несуществующий файл → нет
    assert_eq!(parse_line("p99.wav  готово"), None);
    common::cleanup(&tmp);
}

#[test]
fn progress_report_verbatim() {
    // Tts.cs:65: «фраза/дубль i из n», 100·i/max(1,n)
    assert_eq!(
        progress_report(3, 10),
        ("фраза/дубль 3 из 10".to_string(), 30.0)
    );
    assert_eq!(
        progress_report(0, 0),
        ("фраза/дубль 0 из 0".to_string(), 0.0),
        "max(1,n) — ноль не делит"
    );
    assert!((progress_report(7, 7).1 - 100.0).abs() < 1e-9);
}

#[test]
fn exit_error_last_three_lines() {
    // Tts.cs:72: «Озвучка упала: » + последние 3 непустые строки stderr через « | »
    assert_eq!(
        exit_error("л1\nл2\nл3\nл4\nл5"),
        "Озвучка упала: л3 | л4 | л5"
    );
    assert_eq!(exit_error("л1\n\nл2\n"), "Озвучка упала: л1 | л2");
    assert_eq!(exit_error(""), "Озвучка упала: ");
    assert_eq!(
        zero_wav_error(),
        "Озвучка отработала без ошибок, но не дала ни одного .wav — см. data\\logs\\tts.log"
    );
}

#[test]
fn zero_wav_predicate() {
    // Tts.cs:74: скрипт чист, но .wav нет — провал; путь исходного текста тоже считается
    assert!(zero_wav(0, 2, 0));
    assert!(zero_wav(0, 0, 100));
    assert!(!zero_wav(1, 0, 0));
    assert!(!zero_wav(0, 0, 0));
}

#[test]
fn rename_plan_pnn() {
    // Tts.cs:76–84: ^p\d+\.wav$ (IgnoreCase) → {Name}_pNN.wav; своё имя — не трогаем
    let files = vec![
        PathBuf::from(r"D:\AI\output\runs\p01.wav"),
        PathBuf::from(r"D:\AI\output\runs\P2.WAV"),
        PathBuf::from(r"D:\AI\output\runs\voice_anna.wav"),
        PathBuf::from(r"D:\AI\output\runs\p.wav"),
    ];
    let plan = rename_targets(&files, "Котик");
    assert_eq!(
        plan[0],
        (
            files[0].clone(),
            PathBuf::from(r"D:\AI\output\runs\Котик_p01.wav")
        )
    );
    assert_eq!(
        plan[1],
        (
            files[1].clone(),
            PathBuf::from(r"D:\AI\output\runs\Котик_P2.WAV")
        ),
        "регистр исходного имени сохранён"
    );
    assert_eq!(
        plan[2],
        (files[2].clone(), files[2].clone()),
        "своё имя — как есть"
    );
    assert_eq!(
        plan[3],
        (files[3].clone(), files[3].clone()),
        "p.wav без цифр — как есть"
    );
}

#[test]
fn prep_card_parsing() {
    // Tts.cs:93–95: lines[].out, risk[]
    let card = parse_prep_json(r#"{"lines":[{"out":"привет"},{"out":"мир"}],"risk":["кош","ш"]}"#)
        .expect("валидный prep.json");
    assert_eq!(
        card,
        PrepCard {
            lines: vec!["привет".to_string(), "мир".to_string()],
            risk: vec!["кош".to_string(), "ш".to_string()],
        }
    );
    assert!(parse_prep_json("битый json").is_none());
    assert!(
        parse_prep_json(r#"{"risk":[]}"#).is_none(),
        "нет lines — None"
    );
    assert_eq!(
        prep_done_report(),
        ("текст готов, загрузка модели голоса".to_string(), 0.0)
    );
}
