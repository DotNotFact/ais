//! Озвучка через `tools\tts_say.py` (Tts.cs, 146 строк; parity-map:107).
//!
//! СКРИПТ НЕ ЗАПУСКАЕТСЯ (правило 2 + чистое окружение фазы 4): адаптер собирает командную
//! строку контракта скрипта (`--file --topic --name --takes [--instruct]`, Tts.cs:38,46–51)
//! и разбирает его вывод — «PROGRESS i/n» (Tts.cs:10,64–65), строки с путём `.wav`
//! (Tts.cs:66–67), «PREP <файл>» (Tts.cs:63). Запуск процесса, чтение stdout и kill по
//! отмене — волна студия процессов (studio-proc; C# `Process.Start` + `ct.Register(Kill)`,
//! Tts.cs:55–56).
//!
//! Подготовка текста (`tts_prep.py`, Tts.cs:105–145) — командная строка портирована
//! ([`build_prep_command`]); запуск — там же (studio-proc).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Рецепт в TTS-части (поля C# `Job.Recipe`, используемые Tts.cs).
#[derive(Debug, Clone, Default)]
pub struct TtsRecipe<'a> {
    /// `r.TtsPython` — пустой → `s.TtsPython` (`AiRoot\tts-venv\Scripts\python.exe`,
    /// Tts.cs:39; Settings.cs:48).
    pub tts_python: Option<&'a str>,
    /// `r.TtsScript` — пустой → `AiRoot\tools\tts_say.py` (Tts.cs:17).
    pub tts_script: Option<&'a str>,
    /// `r.TtsArgs` — доп. флаги; `{ai}` заменяется на `AiRoot` (Tts.cs:48).
    pub tts_args: &'a [String],
    /// `r.TtsStress` — формат ударений (Tts.cs:18).
    pub tts_stress: Option<&'a str>,
}

/// Задача озвучки (поля C# `Job`, используемые Tts.cs).
#[derive(Debug, Clone, Default)]
pub struct TtsJob<'a> {
    pub topic: &'a str,
    pub name: &'a str,
    pub takes: i32,
    /// `j.VoiceLines` — строки скрипта (пишутся в `*_voice.txt`, Tts.cs:14–15; запись —
    /// вызывающая сторона).
    pub voice_lines: &'a [String],
    /// `j.VoiceArgs` — аргументы голоса (Tts.cs:49).
    pub voice_args: &'a [String],
    /// `j.VoiceInstruct` — голосовая инструкция (`--instruct`, непустая — Tts.cs:50).
    pub voice_instruct: Option<&'a str>,
    /// `j.Stress` — важнее рецепта (`j.Stress ?? r.TtsStress ?? "plain"`, Tts.cs:18).
    pub stress: Option<&'a str>,
}

/// Путь скрипта озвучки (Tts.cs:17): пустой `r.TtsScript` → `AiRoot\tools\tts_say.py`,
/// иначе `AiRoot\<r.TtsScript>`.
#[must_use]
pub fn script_path(ai_root: &Path, recipe_script: Option<&str>) -> PathBuf {
    match recipe_script.filter(|s| !s.is_empty()) {
        None => ai_root.join("tools").join("tts_say.py"),
        Some(s) => ai_root.join(s),
    }
}

/// Путь Python-движка озвучки (Tts.cs:39): `r.TtsPython` (относительный → `AiRoot\<путь>`,
/// C# `Path.Combine` с абсолютным вторым аргументом даёт его же), иначе `s.TtsPython`.
#[must_use]
pub fn python_path(ai_root: &Path, settings_python: &Path, recipe_python: Option<&str>) -> PathBuf {
    match recipe_python.filter(|s| !s.is_empty()) {
        None => settings_python.to_path_buf(),
        Some(s) => ai_root.join(s),
    }
}

/// Путь файла текста озвучки (Tts.cs:14: `{yyyyMMdd-HHmmss}_{Name}_voice.txt` в `RunsDir`;
/// штамп ставит вызывающая сторона).
#[must_use]
pub fn voice_txt_path(runs_dir: &Path, stamp: &str, name: &str) -> PathBuf {
    runs_dir.join(format!("{stamp}_{name}_voice.txt"))
}

/// Командная строка запуска (Tts.cs:40–52, дословный порядок).
///
/// `python -I <script> --file <txt> --topic <topic> --name <name> --takes <n>`
/// \+ `r.TtsArgs` (с `{ai}` → `AiRoot`) \+ `j.VoiceArgs` \+ `--instruct <instruct>` (если
/// непустая) \+ `--prep <stress>` (только inProc: `s.TtsPrep` и имя скрипта `tts_say.py`
/// без учёта регистра, Tts.cs:21).
///
/// `PYTHONIOENCODING=utf-8` (Tts.cs:52) ставит вызывающая сторона (окружение процесса —
/// studio-proc).
#[must_use]
pub fn build_command(
    python: &Path,
    script: &Path,
    txt: &Path,
    job: &TtsJob<'_>,
    recipe: &TtsRecipe<'_>,
    ai_root: &str,
    tts_prep: bool,
) -> Vec<OsString> {
    let in_proc = tts_prep
        && script
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("tts_say.py"));
    let stress = job.stress.or(recipe.tts_stress).unwrap_or("plain");
    let mut args: Vec<OsString> = vec![
        python.as_os_str().to_owned(),
        OsString::from("-I"),
        script.as_os_str().to_owned(),
        OsString::from("--file"),
        txt.as_os_str().to_owned(),
        OsString::from("--topic"),
        OsString::from(job.topic),
        OsString::from("--name"),
        OsString::from(job.name),
        OsString::from("--takes"),
        OsString::from(job.takes.to_string()),
    ];
    for a in recipe.tts_args {
        args.push(OsString::from(a.replace("{ai}", ai_root)));
    }
    for a in job.voice_args {
        args.push(OsString::from(a));
    }
    if job.voice_instruct.is_some_and(|s| !s.trim().is_empty())
    // C# IsNullOrWhiteSpace
    {
        args.push(OsString::from("--instruct"));
        args.push(OsString::from(job.voice_instruct.unwrap_or_default()));
    }
    if in_proc {
        args.push(OsString::from("--prep"));
        args.push(OsString::from(stress));
    }
    args
}

/// Команда подготовки текста `tts_prep.py` (Tts.cs:113):
/// `python -I <AiRoot>\tools\tts_prep.py --file <файл> --format <формат> --json <file.prep.json>`.
///
/// Запуск и таймаут 2 мин (Tts.cs:118, [`crate::config::MediaConfig::tts_prep_timeout_s`]) —
/// studio-proc.
#[must_use]
pub fn build_prep_command(
    python: &Path,
    ai_root: &Path,
    file: &Path,
    format: &str,
) -> Vec<OsString> {
    // Tts.cs:107: Path.ChangeExtension(file, ".prep.json")
    let json_out = file.with_extension("prep.json");
    let args: Vec<OsString> = vec![
        python.as_os_str().to_owned(),
        OsString::from("-I"),
        ai_root.join("tools").join("tts_prep.py").into_os_string(),
        OsString::from("--file"),
        file.as_os_str().to_owned(),
        OsString::from("--format"),
        OsString::from(format),
        OsString::from("--json"),
        json_out.into_os_string(),
    ];
    args
}

/// Строка вывода скрипта озвучки (контракт Tts.cs:38,60–67).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TtsLine {
    /// «PREP <путь>» — подготовленный текст; файл существует (Tts.cs:63).
    Prep(PathBuf),
    /// «PROGRESS i/n» (Tts.cs:10,64–65).
    Progress { done: u32, total: u32 },
    /// Строка с путём готового `.wav`: первая часть по двойному пробелу, файл существует
    /// (Tts.cs:66–67).
    Wav(PathBuf),
}

/// «PROGRESS i/n» (Tts.cs:10: `^PROGRESS (\d+)/(\d+)` — якорь в начале, хвост произвольный).
/// Рукописно, без regex: `\d+` — аски-цифры (в .NET `\d` юникод-decimal; для вывода скрипта
/// это ASCII — расхождение пренебрежимо, UNKNOWN в отчёте). Переполнение u32 (в C#
/// `int.Parse` бросил бы) — не разбирается.
fn parse_progress(line: &str) -> Option<(u32, u32)> {
    let rest = line.strip_prefix("PROGRESS ")?;
    let slash = rest.find('/')?;
    let done_s = &rest[..slash];
    if done_s.is_empty() || !done_s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let tail = &rest[slash + 1..];
    let end = tail
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(tail.len());
    let total_s = &tail[..end];
    if total_s.is_empty() {
        return None;
    }
    Some((done_s.parse().ok()?, total_s.parse().ok()?))
}

/// Имя файла `^p\d+\.wav$` без учёта регистра (Tts.cs:80; `IgnoreCase` — ASCII-имена).
fn is_named_p_wav(file_name: &str) -> bool {
    let lower = file_name.to_lowercase();
    let Some(stripped) = lower.strip_prefix('p') else {
        return false;
    };
    let Some(body) = stripped.strip_suffix(".wav") else {
        return false;
    };
    !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit())
}

/// Разбор строки вывода (Tts.cs:63–67: PREP → PROGRESS → wav, независимо).
///
/// Строка, которая одновременно PROGRESS и `.wav`, в контракте невозможна — возвращается
/// первое совпадение. Числа «PROGRESS» с переполнением u32 (в C# `int.Parse` бросил бы) —
/// не разбираются.
#[must_use]
pub fn parse_line(line: &str) -> Option<TtsLine> {
    if let Some(rest) = line.strip_prefix("PREP ") {
        let p = Path::new(rest.trim());
        if p.exists() {
            return Some(TtsLine::Prep(p.to_path_buf()));
        }
    }
    if let Some((done, total)) = parse_progress(line) {
        return Some(TtsLine::Progress { done, total });
    }
    // C# line.Split("  ")[0].Trim() — разделитель ровно два пробела
    let mut parts = line.split("  ");
    let first = parts.next().unwrap_or_default().trim();
    if first.to_ascii_lowercase().ends_with(".wav") {
        let p = Path::new(first);
        if p.exists() {
            return Some(TtsLine::Wav(p.to_path_buf()));
        }
    }
    None
}

/// Отчёт прогресса фразы/дубля (Tts.cs:65: «фраза/дубль i из n», `100·i/max(1,n)`).
#[must_use]
pub fn progress_report(done: u32, total: u32) -> (String, f64) {
    (
        format!("фраза/дубль {done} из {total}"),
        100.0 * f64::from(done) / f64::from(total.max(1)),
    )
}

/// Текст ошибки падения озвучки (Tts.cs:72: «Озвучка упала: » + последние 3 непустые строки
/// stderr через « | »).
#[must_use]
pub fn exit_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let last3: Vec<&str> = lines.iter().rev().take(3).rev().copied().collect();
    format!("Озвучка упала: {}", last3.join(" | "))
}

/// Текст ошибки «тихий ноль» (Tts.cs:74–75; аудит C4).
#[must_use]
pub fn zero_wav_error() -> String {
    "Озвучка отработала без ошибок, но не дала ни одного .wav — см. data\\logs\\tts.log".to_string()
}

/// Тихий ноль — провал (Tts.cs:74): скрипт отработал чисто, но `.wav` не дал; считается и
/// на пути исходного текста (подготовка не вышла): `voice_lines` непусты или файл текста
/// непуст.
#[must_use]
pub const fn zero_wav(files: usize, voice_lines: usize, txt_len: u64) -> bool {
    files == 0 && (voice_lines > 0 || txt_len > 0)
}

/// Переименование `pNN.wav` → `{Name}_pNN.wav` (Tts.cs:76–84): по имени файла видно, чем
/// и о чём он сделан.
///
/// Файлы, уже имеющие своё имя (лаборатория голоса; `^p\d+\.wav$` без
/// учёта регистра не совпадает), остаются как есть. Возвращает пары «было → станет»
/// (переносит вызывающая сторона — `File.Move` с overwrite).
#[must_use]
pub fn rename_targets(files: &[PathBuf], name: &str) -> Vec<(PathBuf, PathBuf)> {
    files
        .iter()
        .map(|f| {
            let file_name = f
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if is_named_p_wav(&file_name) {
                let dst = f.with_file_name(format!("{name}_{file_name}"));
                (f.clone(), dst)
            } else {
                (f.clone(), f.clone())
            }
        })
        .collect()
}

/// Карточка подготовленного текста (Tts.cs:89–100 `ShowPrep`): что прочитает диктор
/// и слова риска.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrepCard {
    pub lines: Vec<String>,
    pub risk: Vec<String>,
}

/// Разбор `.prep.json` (Tts.cs:93–95: `lines[].out`, `risk[]`). Битый JSON — `None`
/// (C#: catch — «показать не вышло — озвучка всё равно идёт», Tts.cs:99).
#[must_use]
pub fn parse_prep_json(json_text: &str) -> Option<PrepCard> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    let lines = v
        .get("lines")
        .and_then(serde_json::Value::as_array)?
        .iter()
        .filter_map(|l| l.get("out").and_then(serde_json::Value::as_str))
        .map(String::from)
        .collect();
    let risk = v
        .get("risk")
        .and_then(serde_json::Value::as_array)?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(String::from)
        .collect();
    Some(PrepCard { lines, risk })
}

/// Отчёт «текст готов» (Tts.cs:97: onProgress("текст готов, загрузка модели голоса", 0)).
#[must_use]
pub fn prep_done_report() -> (String, f64) {
    ("текст готов, загрузка модели голоса".to_string(), 0.0)
}
