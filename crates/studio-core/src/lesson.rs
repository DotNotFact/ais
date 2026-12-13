//! Урок (Lesson.cs) — чистая часть: сжатие конспекта (`CondenseDoc`),
//! сообщение модели со сценарным бюджетом (`UserMessage`), файлы проекта
//! описываются данными (`SourceFile`).
//!
//! Чтение каталога проекта — фасад.

use std::path::Path;

use serde_json::{Map, Value};

/// Типы сцен урока (`Lesson.Types`, Lesson.cs:15).
pub const TYPES: [&str; 6] = ["title", "code", "compare", "output", "diagram", "recap"];

/// Схемы диаграмм (`Lesson.Diagrams`, Lesson.cs:18).
pub const DIAGRAMS: [&str; 5] = ["lanes", "counter", "blocks", "slots", "beforeafter"];

/// Больше строк кода на экран 1920×1080 крупно не влезает (`MaxCodeLines`).
pub const MAX_CODE_LINES: usize = 16;

/// Файл проекта урока с пронумерованными строками (`SourceFile`, Lesson.cs:22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    /// Относительный путь с «/» (как в C# Path.GetRelativePath + Replace).
    pub rel: String,
    /// Строки файла (табуляция раскрыта в 4 пробела, хвост обрезан).
    pub lines: Vec<String>,
}

fn char_len(text: &str) -> usize {
    text.chars().count()
}

fn take_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// Обрезка текста с маркером (C# `Cut`, Lesson.cs:110).
#[must_use]
pub fn cut(text: &str, limit: usize) -> String {
    if char_len(text) <= limit {
        text.to_string()
    } else {
        format!("{}\n…", take_chars(text, limit))
    }
}

/// Заголовок раздела конспекта: 1–3 символа «#» и пробел (regex `(?m)^(?=#{1,3} )`).
fn is_heading_line(line: &str) -> bool {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    (1..=3).contains(&hashes) && line.chars().nth(hashes) == Some(' ')
}

/// Разделы конспекта по заголовкам (`Regex.Split` с lookahead, Lesson.cs:91).
fn split_parts(doc: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for line in doc.split_inclusive('\n') {
        let bare = line.strip_suffix('\n').unwrap_or(line);
        if is_heading_line(bare) && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        current.push_str(line);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts.into_iter().filter(|part| !part.is_empty()).collect()
}

/// Раздел сохраняется целиком: сценарий/итог/вывод/шпаргалка в заголовке (Lesson.cs:92).
fn keep_part(part: &str) -> bool {
    let first_line = part.lines().next().unwrap_or("").to_lowercase();
    ["сценари", "итог", "вывод", "шпаргал"]
        .iter()
        .any(|needle| first_line.contains(needle))
}

/// Последний индекс подстроки needle, старт которой не позже start; -1, если нет
/// (C# `LastIndexOf` с startIndex, Lesson.cs:102–104; индексы — в символах).
fn last_index_before(chars: &[char], needle: &[char], start: usize) -> i64 {
    if needle.is_empty() || chars.is_empty() {
        return -1;
    }
    let mut pos = start.min(chars.len().saturating_sub(needle.len()));
    loop {
        if chars[pos..].starts_with(needle) {
            return i64::try_from(pos).unwrap_or(-1);
        }
        if pos == 0 {
            return -1;
        }
        pos -= 1;
    }
}

/// Конспект длиннее лимита сжимается по разделам: заголовки остаются все,
/// сценарий/итог/вывод/шпаргалка — целиком, остальные пропорционально
/// по границе абзаца (`CondenseDoc`, Lesson.cs:84–108).
///
/// Длины — в символах
/// (C# Length в UTF-16 единицах; для BMP-текстов совпадают).
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)] // Длины в символах малы; (int) как C#.
pub fn condense_doc_limited(doc: &str, limit: usize) -> String {
    if char_len(doc) <= limit {
        return doc.to_string();
    }
    let parts = split_parts(doc);
    let kept_chars: usize = parts
        .iter()
        .filter(|part| keep_part(part))
        .map(|part| char_len(part))
        .sum();
    let rest_chars: usize = parts
        .iter()
        .filter(|part| !keep_part(part))
        .map(|part| char_len(part))
        .sum();
    let rest = rest_chars.max(1);
    let budget = (limit as i64 - kept_chars as i64).max(2000);
    let ratio = (budget as f64 / rest as f64).min(1.0);
    let mut out = String::new();
    for part in &parts {
        if keep_part(part) || ratio >= 1.0 {
            out.push_str(part);
            continue;
        }
        let part_len = char_len(part);
        let n = ((part_len as f64 * ratio) as usize).max(400);
        if part_len <= n {
            out.push_str(part);
            continue;
        }
        let chars: Vec<char> = part.chars().collect();
        let mut cut_at = last_index_before(&chars, &['\n', '\n'], n);
        if cut_at < i64::try_from(n / 2).unwrap_or(i64::MAX) {
            cut_at = last_index_before(&chars, &['\n'], n);
        }
        if cut_at < i64::try_from(n / 3).unwrap_or(i64::MAX) {
            cut_at = i64::try_from(n).unwrap_or(i64::MAX);
        }
        let cut_usize = usize::try_from(cut_at.max(0)).unwrap_or(0);
        out.push_str(&take_chars(part, cut_usize));
        out.push_str("\n\n…(раздел сокращён)\n\n");
    }
    out
}

/// Конспект с дефолтным лимитом 22000 (`CondenseDoc` без явного limit).
#[must_use]
pub fn condense_doc(doc: &str) -> String {
    condense_doc_limited(doc, 22_000)
}

/// Вход модели: конспект, файлы проекта с номерами строк, вывод демо, исследование
/// (`UserMessage`, Lesson.cs:63–82; бюджет файлов 40000 символов).
#[must_use]
pub fn user_message(
    title: &str,
    doc: &str,
    files: &[SourceFile],
    demo_bad: &str,
    demo_good: &str,
    extra: &str,
) -> String {
    use std::fmt::Write as _;
    let mut out = format!(
        "Урок «{title}».

## КОНСПЕКТ (doc.md)

"
    );
    out.push_str(&condense_doc(doc));
    out.push_str(
        "

## ФАЙЛЫ ПРОЕКТА УРОКА (номер строки | текст) — ссылайся только на них
",
    );
    let mut budget: i64 = 40_000;
    for file in files {
        let mut block = format!(
            "
### FILE {} ({} строк)
",
            file.rel,
            file.lines.len()
        );
        for (index, line) in file.lines.iter().enumerate() {
            let _ = writeln!(block, "{:4}| {line}", index + 1);
        }
        if i64::try_from(char_len(&block)).unwrap_or(i64::MAX) > budget {
            let _ = write!(
                out,
                "
### FILE {} — не показан (лимит длины)
",
                file.rel
            );
            continue;
        }
        budget -= i64::try_from(char_len(&block)).unwrap_or(i64::MAX);
        out.push_str(&block);
    }
    if !demo_bad.trim().is_empty() {
        out.push_str(
            "
## ВЫВОД ДЕМО: dotnet run -- bad (настоящий запуск)
",
        );
        out.push_str(&cut(demo_bad, 4000));
    }
    if !demo_good.trim().is_empty() {
        out.push_str(
            "
## ВЫВОД ДЕМО: dotnet run -- good (настоящий запуск)
",
        );
        out.push_str(&cut(demo_good, 4000));
    }
    if !extra.trim().is_empty() {
        out.push_str(
            "

## ДОП. МАТЕРИАЛ (исследование, проверенные факты)

",
        );
        out.push_str(&cut(extra, 10_000));
    }
    out
}

/// Потолок слов в одной реплике (`MaxVoiceWords`, Lesson.cs:148).
pub const MAX_VOICE_WORDS: usize = 22;

/// Убирает обёртки тройными кавычками и кавычки, которые модели любят добавлять
/// (`Llm.Clean`, Llm.cs:101–111).
#[must_use]
pub fn clean_llm_answer(text: &str) -> String {
    let trimmed = text.trim();
    let fence = "```";
    let unwrapped = if let Some(rest) = trimmed.strip_prefix(fence) {
        let after_fence = match rest.find('\n') {
            Some(pos) if pos > 0 => &rest[pos + 1..],
            _ => rest,
        };
        after_fence.strip_suffix(fence).unwrap_or(after_fence)
    } else {
        trimmed
    };
    unwrapped.trim().trim_matches('"').trim().to_string()
}

/// Транслитерация латиницы для голоса одним словом (`Speakable`, Lesson.cs:361–374):
/// аббревиатуры капсом — по буквам через дефис, иначе диграфы, затем буквы.
#[must_use]
#[allow(clippy::too_many_lines)] // Таблицы транслита + скан слов одним проходом (Lesson.cs:361-374).
pub fn speakable(text: &str) -> String {
    const DIGRAPHS: [(&str, &str); 15] = [
        ("tion", "шн"),
        ("sh", "ш"),
        ("ch", "ч"),
        ("th", "т"),
        ("ph", "ф"),
        ("ck", "к"),
        ("oo", "у"),
        ("ee", "и"),
        ("ea", "и"),
        ("qu", "кв"),
        ("ce", "се"),
        ("ci", "си"),
        ("cy", "си"),
        ("ge", "дже"),
        ("gi", "джи"),
    ];
    const LETTERS: [(char, &str); 26] = [
        ('a', "а"),
        ('b', "б"),
        ('c', "к"),
        ('d', "д"),
        ('e', "е"),
        ('f', "ф"),
        ('g', "г"),
        ('h', "х"),
        ('i', "и"),
        ('j', "дж"),
        ('k', "к"),
        ('l', "л"),
        ('m', "м"),
        ('n', "н"),
        ('o', "о"),
        ('p', "п"),
        ('q', "к"),
        ('r', "р"),
        ('s', "с"),
        ('t', "т"),
        ('u', "у"),
        ('v', "в"),
        ('w', "в"),
        ('x', "кс"),
        ('y', "и"),
        ('z', "з"),
    ];
    const NAMES: [(char, &str); 26] = [
        ('a', "эй"),
        ('b', "би"),
        ('c', "си"),
        ('d', "ди"),
        ('e', "и"),
        ('f', "эф"),
        ('g', "джи"),
        ('h', "эйч"),
        ('i', "ай"),
        ('j', "джей"),
        ('k', "кей"),
        ('l', "эл"),
        ('m', "эм"),
        ('n', "эн"),
        ('o', "оу"),
        ('p', "пи"),
        ('q', "кью"),
        ('r', "ар"),
        ('s', "эс"),
        ('t', "ти"),
        ('u', "ю"),
        ('v', "ви"),
        ('w', "дабл-ю"),
        ('x', "икс"),
        ('y', "уай"),
        ('z', "зед"),
    ];
    fn lookup(table: &'static [(char, &'static str)], ch: char) -> &'static str {
        table
            .iter()
            .find(|(key, _)| *key == ch)
            .map_or("", |(_, value)| value)
    }
    let mut out = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let run_len = rest
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .map(char::len_utf8)
            .sum::<usize>();
        if run_len == 0 {
            let Some(ch) = rest.chars().next() else {
                break;
            };
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
            continue;
        }
        let (word, tail) = rest.split_at(run_len);
        let lower = word.to_ascii_lowercase();
        if word.chars().count() <= 3 && word.bytes().all(|b| b.is_ascii_uppercase()) {
            let parts: Vec<&str> = lower.chars().map(|ch| lookup(&NAMES, ch)).collect();
            out.push_str(&parts.join("-"));
        } else {
            let mut pos = 0_usize;
            while pos < lower.len() {
                let remaining = &lower[pos..];
                if let Some((en, ru)) = DIGRAPHS.iter().find(|(en, _)| remaining.starts_with(en)) {
                    out.push_str(ru);
                    pos += en.len();
                } else {
                    let Some(ch) = remaining.chars().next() else {
                        break;
                    };
                    out.push_str(lookup(&LETTERS, ch));
                    pos += ch.len_utf8();
                }
            }
        }
        rest = tail;
    }
    out
}

/// JSON Schema ответа модели: все поля у всех сцен, лишние — пустые
/// (`Lesson.Schema`, Lesson.cs:113–141).
#[must_use]
pub fn schema(min: usize, max: usize) -> Value {
    use serde_json::json;
    let str_type = |extra: &[(&str, Value)]| {
        let mut obj = Map::new();
        obj.insert("type".to_string(), Value::String("string".to_string()));
        for (key, value) in extra {
            obj.insert((*key).to_string(), value.clone());
        }
        Value::Object(obj)
    };
    let arr_of = |item: Value| json!({ "type": "array", "items": item });
    let int_type = json!({ "type": "integer" });
    let mut props = Map::new();
    props.insert(
        "type".to_string(),
        str_type(&[(
            "enum",
            Value::Array(
                TYPES
                    .iter()
                    .map(|t| Value::String((*t).to_string()))
                    .collect(),
            ),
        )]),
    );
    for name in ["voice", "caption", "title", "file"] {
        props.insert(name.to_string(), str_type(&[]));
    }
    props.insert("from".to_string(), int_type.clone());
    props.insert("to".to_string(), int_type.clone());
    props.insert("highlight".to_string(), arr_of(int_type.clone()));
    props.insert("focus".to_string(), str_type(&[]));
    props.insert("file2".to_string(), str_type(&[]));
    props.insert("from2".to_string(), int_type.clone());
    props.insert("to2".to_string(), int_type.clone());
    props.insert("highlight2".to_string(), arr_of(int_type));
    props.insert(
        "demo".to_string(),
        str_type(&[("enum", json!(["", "bad", "good", "both"]))]),
    );
    let mut diagram_enum: Vec<Value> = vec![Value::String(String::new())];
    diagram_enum.extend(DIAGRAMS.iter().map(|d| Value::String((*d).to_string())));
    props.insert(
        "diagram".to_string(),
        str_type(&[("enum", Value::Array(diagram_enum))]),
    );
    props.insert("labels".to_string(), arr_of(str_type(&[])));
    props.insert("values".to_string(), arr_of(str_type(&[])));
    let required: Vec<Value> = props.keys().map(|key| Value::String(key.clone())).collect();
    json!({
        "type": "object",
        "required": ["title", "scenes"],
        "properties": {
            "title": str_type(&[]),
            "scenes": {
                "type": "array",
                "minItems": min,
                "maxItems": max,
                "items": {
                    "type": "object",
                    "required": required,
                    "properties": Value::Object(props),
                },
            },
        },
    })
}

/// Фрагмент файла дословно: {file, from, to, lines, highlight} (`Lesson.Ref`,
/// Lesson.cs:179–197). None — ссылка неверна (why — почему; warn — замечания).
pub fn ref_fragment(
    files: &[SourceFile],
    file: Option<&str>,
    from: i64,
    to: i64,
    highlight: &[i64],
    warn: &mut Vec<String>,
) -> (Option<Value>, Option<String>) {
    let name = file.unwrap_or("").trim().replace('\\', "/");
    let found = files
        .iter()
        .find(|candidate| candidate.rel.to_lowercase() == name.to_lowercase())
        .or_else(|| {
            let wanted_name = Path::new(&name)
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            files.iter().find(|candidate| {
                Path::new(&candidate.rel).file_name().is_some_and(|n| {
                    n.to_string_lossy().to_lowercase() == wanted_name.to_lowercase()
                })
            })
        });
    let Some(found) = found else {
        let available: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
        return (
            None,
            Some(format!(
                "нет файла «{name}» (есть: {})",
                available.join(", ")
            )),
        );
    };
    let total = i64::try_from(found.lines.len()).unwrap_or(i64::MAX);
    if from < 1 || from > total {
        return (
            None,
            Some(format!("в {} нет строки {from} (всего {total})", found.rel)),
        );
    }
    let mut to = to;
    if to < from {
        to = from;
    }
    if to > total {
        to = total;
    }
    let max_lines = i64::try_from(MAX_CODE_LINES).unwrap_or(i64::MAX);
    if to - from + 1 > max_lines {
        warn.push(format!(
            "{} {from}–{to}: больше {MAX_CODE_LINES} строк, показаны первые",
            found.rel
        ));
        to = from + max_lines - 1;
    }
    let mut highlighted: Vec<i64> = highlight
        .iter()
        .copied()
        .filter(|h| *h >= from && *h <= to)
        .collect();
    highlighted.sort_unstable();
    highlighted.dedup();
    let start = usize::try_from(from - 1).unwrap_or(0);
    let end = usize::try_from(to).unwrap_or(found.lines.len());
    (
        Some(serde_json::json!({
            "file": found.rel,
            "from": from,
            "to": to,
            "lines": found.lines[start.min(found.lines.len())..end.min(found.lines.len())],
            "highlight": highlighted,
        })),
        None,
    )
}

/// Размеченные строки вывода демо (`DemoLines`, Lesson.cs:45–59):
/// header по рамке ═, section ──, bad ✗, good ✓, measure ⏱, error !, info.
///
/// # Panics
///
/// Только если статичный regex не скомпилируется (для литеральной строки невозможно).
#[must_use]
pub fn demo_lines(raw: &str) -> Vec<Value> {
    let ansi = regex::Regex::new(r"\x1B\[[0-9;?]*[A-Za-z]").expect("статический regex");
    let cleaned = ansi.replace_all(raw, "").replace('\r', "");
    let mut in_header = false;
    let mut out = Vec::new();
    for line in cleaned.split('\n') {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        if text.trim_matches('═').is_empty() {
            in_header = !in_header;
            continue;
        }
        let kind = if in_header {
            "header"
        } else if text.starts_with("──") {
            "section"
        } else if text.starts_with('✗') {
            "bad"
        } else if text.starts_with('✓') {
            "good"
        } else if text.starts_with('⏱') {
            "measure"
        } else if text.starts_with("! ") {
            "error"
        } else {
            "info"
        };
        out.push(serde_json::json!({ "kind": kind, "text": text }));
    }
    out
}

/// Сценарий урока (`Script`, Lesson.cs:23): заголовок, сцены-объекты, предупреждения.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// Заголовок урока.
    pub title: String,
    /// Сцены (`JsonObject` по контракту film.json).
    pub scenes: Vec<Value>,
    /// Предупреждения второго ответа (транслит, заголовки вместо битых ссылок).
    pub warnings: Vec<String>,
}

/// Текст узла как C# `JsonNode.ToString()` для скаляров (bool — True/False).
fn node_str(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => {
            if *flag {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

/// Поле строки сцены: trim, обрезка длиннее max до max-1 + «…» (`Str`, Lesson.cs:212).
fn scene_str(value: Option<&Value>, max: usize) -> String {
    let text = node_str(value).trim().to_string();
    if text.chars().count() > max {
        format!(
            "{}…",
            text.chars().take(max.saturating_sub(1)).collect::<String>()
        )
    } else {
        text
    }
}

/// Целое поле сцены (`Int`, Lesson.cs:211): не число — 0, дробное — отсечение.
#[allow(clippy::cast_possible_truncation)] // (int)d как C# для дробных полей сцен.
fn scene_int(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Number(number)) => number
            .as_i64()
            .or_else(|| number.as_f64().map(|d| d as i64))
            .unwrap_or(0),
        _ => 0,
    }
}

/// Список положительных целых полей (`Ints`, Lesson.cs:213).
fn scene_ints(value: Option<&Value>) -> Vec<i64> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| scene_int(Some(item)))
            .filter(|x| *x > 0)
            .collect(),
        _ => Vec::new(),
    }
}

/// Список строк полей с лимитами (`Strs`, Lesson.cs:214).
fn scene_strs(value: Option<&Value>, take: usize, max: usize) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| scene_str(Some(item), max))
            .filter(|text| !text.is_empty())
            .take(take)
            .collect(),
        _ => Vec::new(),
    }
}

/// Разобрать ответ модели в сцены (`Lesson.Parse`, Lesson.cs:203–296).
///
/// problems — повод переспросить; strict=false — второй ответ чиним сами
/// (транслит голоса, битая ссылка → заголовок), отказ только при пустом сценарии.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::too_many_lines)] // (int)d как C#; разбор сцен одним проходом (Lesson.cs:203-296).
pub fn parse_script(
    answer: &str,
    files: &[SourceFile],
    has_demo: bool,
    min: usize,
    max: usize,
    strict: bool,
) -> (Option<Script>, Vec<String>) {
    let doc: Value = match serde_json::from_str(&clean_llm_answer(answer)) {
        Ok(value) => value,
        Err(err) => return (None, vec![format!("ответ — не JSON: {err}")]),
    };
    let Some(arr) = doc
        .get("scenes")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    else {
        return (None, vec!["нет сцен".to_string()]);
    };
    let mut problems: Vec<String> = Vec::new();
    let mut warn: Vec<String> = Vec::new();
    let mut scenes: Vec<Value> = Vec::new();

    for (index0, scene_node) in arr.iter().enumerate() {
        let idx = index0 + 1;
        let field = |key: &str| scene_node.get(key);
        let scene_type = scene_str(field("type"), 200);
        let mut voice = scene_str(field("voice"), 400);
        if voice.is_empty() {
            problems.push(format!("сцена {idx}: пустой voice"));
            continue;
        }
        if voice.chars().any(|c| c.is_ascii_alphabetic()) {
            problems.push(format!("сцена {idx}: латиница в voice («{voice}»)"));
            if !strict {
                voice = speakable(&voice);
                warn.push(format!(
                    "сцена {idx}: латиница в голосе переписана русскими буквами"
                ));
            }
        }
        let words = voice.split(' ').filter(|w| !w.is_empty()).count();
        if words > MAX_VOICE_WORDS {
            problems.push(format!(
                "сцена {idx}: voice {words} слов (нужно 8–{MAX_VOICE_WORDS})"
            ));
        }
        let caption = scene_str(field("caption"), 48);
        let mut sc = Map::new();
        sc.insert("type".to_string(), Value::String(scene_type.clone()));
        sc.insert("voice".to_string(), Value::String(voice.clone()));
        sc.insert("caption".to_string(), Value::String(caption.clone()));
        let mut bad: Option<String> = None;
        match scene_type.as_str() {
            "title" => {
                let title = scene_str(field("title"), 60);
                let title = if title.is_empty() {
                    caption.clone()
                } else {
                    title
                };
                sc.insert("title".to_string(), Value::String(title));
            }
            "code" => {
                let (found, _why) = ref_fragment(
                    files,
                    Some(&scene_str(field("file"), 200)),
                    scene_int(field("from")),
                    scene_int(field("to")),
                    &scene_ints(field("highlight")),
                    &mut warn,
                );
                if let Some(mut code) = found {
                    if let Some(obj) = code.as_object_mut() {
                        obj.insert(
                            "focus".to_string(),
                            Value::String(scene_str(field("focus"), 60)),
                        );
                    }
                    sc.insert("code".to_string(), code);
                }
            }
            "compare" => {
                let (a_found, why_a) = ref_fragment(
                    files,
                    Some(&scene_str(field("file"), 200)),
                    scene_int(field("from")),
                    scene_int(field("to")),
                    &scene_ints(field("highlight")),
                    &mut warn,
                );
                let (b_found, why_b) = ref_fragment(
                    files,
                    Some(&scene_str(field("file2"), 200)),
                    scene_int(field("from2")),
                    scene_int(field("to2")),
                    &scene_ints(field("highlight2")),
                    &mut warn,
                );
                if a_found.is_none() || b_found.is_none() {
                    bad = Some(format!("compare: {}", why_a.or(why_b).unwrap_or_default()));
                } else if let (Some(a_value), Some(b_value)) = (a_found, b_found) {
                    sc.insert("a".to_string(), a_value);
                    sc.insert("b".to_string(), b_value);
                    let labels = scene_strs(field("labels"), 2, 24);
                    if labels.len() == 2 {
                        sc.insert(
                            "labels".to_string(),
                            Value::Array(labels.into_iter().map(Value::String).collect()),
                        );
                    }
                }
            }
            "output" => {
                if !has_demo {
                    bad = Some("output без вывода демо (проект не запустился)".to_string());
                }
                let demo_raw = scene_str(field("demo"), 200);
                let demo = match demo_raw.as_str() {
                    "bad" | "good" | "both" => demo_raw,
                    _ => "both".to_string(),
                };
                sc.insert("demo".to_string(), Value::String(demo));
                sc.insert(
                    "focus".to_string(),
                    Value::String(scene_str(field("focus"), 60)),
                );
            }
            "diagram" => {
                let mut diagram = scene_str(field("diagram"), 200);
                if !DIAGRAMS.contains(&diagram.as_str()) {
                    warn.push(format!(
                        "сцена {idx}: схема «{diagram}» неизвестна — blocks"
                    ));
                    diagram = "blocks".to_string();
                }
                sc.insert("diagram".to_string(), Value::String(diagram));
                sc.insert(
                    "labels".to_string(),
                    Value::Array(
                        scene_strs(field("labels"), 8, 40)
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                );
                sc.insert(
                    "values".to_string(),
                    Value::Array(
                        scene_strs(field("values"), 8, 24)
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                );
            }
            "recap" => {
                let points = scene_strs(field("labels"), 5, 70);
                if points.len() < 2 {
                    bad = Some("recap: нужно 3–5 пунктов в labels".to_string());
                }
                sc.insert(
                    "labels".to_string(),
                    Value::Array(points.into_iter().map(Value::String).collect()),
                );
                sc.insert(
                    "title".to_string(),
                    Value::String(scene_str(field("title"), 60)),
                );
            }
            _ => {
                bad = Some(format!("неизвестный тип «{scene_type}»"));
            }
        }
        if let Some(bad_text) = bad {
            problems.push(format!("сцена {idx}: {bad_text}"));
            if strict {
                continue;
            }
            // Второй ответ: голос остаётся, на экране — заголовок сцены (Lesson.cs:280-282).
            let mut title_scene = Map::new();
            title_scene.insert("type".to_string(), Value::String("title".to_string()));
            title_scene.insert("voice".to_string(), Value::String(voice.clone()));
            title_scene.insert("caption".to_string(), Value::String(caption.clone()));
            title_scene.insert("title".to_string(), Value::String(caption.clone()));
            sc = title_scene;
            warn.push(format!("сцена {idx}: {bad_text} — показан заголовок"));
        }
        scenes.push(Value::Object(sc));
    }

    if scenes.len() < min || scenes.len() > max {
        problems.push(format!("сцен {}, нужно {min}–{max}", scenes.len()));
    }
    if !strict {
        if scenes.len() > max {
            scenes.truncate(max);
        }
        if scenes.len() < min {
            warn.push(format!("сцен {} — меньше {min}", scenes.len()));
        }
    }
    if scenes.is_empty() {
        return (None, problems);
    }
    let mut title = scene_str(doc.get("title"), 60);
    if title.is_empty() {
        title = scenes
            .first()
            .and_then(|scene| scene.get("caption"))
            .map_or_else(String::new, |value| node_str(Some(value)));
    }
    (
        Some(Script {
            title,
            scenes,
            warnings: warn,
        }),
        problems,
    )
}

/// Сценарий в film.json (`Lesson.ToJson`, Lesson.cs:298–303).
#[must_use]
pub fn to_json(script: &Script, model: &str, created: &str) -> Value {
    serde_json::json!({
        "title": script.title,
        "model": model,
        "created": created,
        "warnings": script.warnings,
        "scenes": script.scenes,
    })
}

/// Кадров в секунду шаблона урока (`Fps`, Lesson.cs:307).
pub const FPS: i64 = 30;

/// Props шаблона lesson-video (`Lesson.Props`, Lesson.cs:313–347):
/// сцены со своими кадрами (from, dur, voiceDur), главы по сценам title, вывод демо.
/// timing=None — прикидка по числу слов (превью).
#[must_use]
#[allow(clippy::cast_possible_truncation)] // (int)Math.Round как C#.
pub fn props(
    film: &Value,
    lesson: &str,
    timing: Option<&[(f64, f64, f64)]>,
    demo: Option<&Value>,
) -> Value {
    let scenes_in: Vec<Value> = film
        .get("scenes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let owned_timing: Vec<(f64, f64, f64)>;
    let timing_ref: &[(f64, f64, f64)] = if let Some(given) = timing {
        given
    } else {
        let mut estimated = Vec::new();
        let mut start = 0.0_f64;
        for scene in &scenes_in {
            let voice_words = node_str(scene.get("voice"))
                .split(' ')
                .filter(|w| !w.is_empty())
                .count();
            let voice_dur =
                (f64::from(i32::try_from(voice_words).unwrap_or(i32::MAX)) * 0.42).max(2.0);
            estimated.push((start, voice_dur + 0.45, voice_dur));
            start += voice_dur + 0.45;
        }
        owned_timing = estimated;
        &owned_timing
    };
    let round_frame = |seconds: f64| {
        (seconds * f64::from(i32::try_from(FPS).unwrap_or(30))).round_ties_even() as i64
    };
    let mut res: Vec<Value> = Vec::new();
    let mut chapters: Vec<Value> = Vec::new();
    for (index, scene) in scenes_in.iter().enumerate() {
        let mut obj = scene.as_object().cloned().unwrap_or_default();
        let (start, scene_dur, voice_dur) =
            timing_ref.get(index).copied().unwrap_or((0.0, 1.0, 1.0));
        let from = round_frame(start);
        let next = if index + 1 < timing_ref.len() {
            round_frame(timing_ref[index + 1].0)
        } else {
            round_frame(start + scene_dur)
        };
        obj.insert("from".to_string(), serde_json::json!(from));
        obj.insert("dur".to_string(), serde_json::json!((next - from).max(1)));
        obj.insert(
            "voiceDur".to_string(),
            serde_json::json!(round_frame(voice_dur)),
        );
        if node_str(obj.get("type")) == "title" {
            let chapter_title = obj
                .get("title")
                .filter(|value| !value.is_null())
                .map_or_else(
                    || node_str(obj.get("caption")),
                    |value| node_str(Some(value)),
                );
            chapters.push(serde_json::json!({ "title": chapter_title, "from": from }));
        }
        res.push(Value::Object(obj));
    }
    let total = res.last().map_or(1, |last| {
        last.get("from").and_then(Value::as_i64).unwrap_or(0)
            + last.get("dur").and_then(Value::as_i64).unwrap_or(0)
    });
    let title = film
        .get("title")
        .filter(|value| !value.is_null())
        .map_or_else(|| lesson.to_string(), |value| node_str(Some(value)));
    serde_json::json!({
        "title": title,
        "lesson": lesson,
        "fps": FPS,
        "durationInFrames": total,
        "chapters": chapters,
        "scenes": res,
        "demo": demo.cloned().unwrap_or_else(|| serde_json::json!({ "bad": [], "good": [] })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson_doc() -> String {
        let mut doc = String::from(
            "# Урок

",
        );
        for i in 1..=12 {
            use std::fmt::Write as _;
            write!(doc, "## Раздел {i}\n\n").expect("строка заголовка");
            let paragraphs: Vec<String> = (0..20).map(|_| "я".repeat(380)).collect();
            doc.push_str(&paragraphs.join(
                "

",
            ));
            doc.push_str(
                "

",
            );
        }
        doc.push_str(
            "## Сценарий для видео

КОНЕЦ-СЦЕНАРИЯ
",
        );
        doc
    }

    #[test]
    fn condense_keeps_headings_and_scenario() {
        // SelfTest.cs:455-461: 60 000+ знаков сжимаются с сохранением заголовков и сценария.
        let doc = lesson_doc();
        assert!(
            char_len(&doc) > 60_000,
            "длина исходника: {}",
            char_len(&doc)
        );
        let cut = condense_doc(&doc);
        assert!(char_len(&cut) < 30_000, "сжато до: {}", char_len(&cut));
        assert!(cut.contains("КОНЕЦ-СЦЕНАРИЯ"), "конец сценария потерян");
        assert!(cut.contains("## Раздел 12"), "последний раздел потерян");
        assert_eq!(condense_doc("коротко"), "коротко");
    }

    fn scenario() -> (String, Vec<SourceFile>) {
        // SelfTest.cs:557-571: Program.cs проекта и ответ модели с огрехами.
        let files = vec![SourceFile {
            rel: "Program.cs".to_string(),
            lines: [
                "var counter = 0;",
                "RunParallel(() => counter++);",
                "",
                "var gate = new Lock();",
                "lock (gate)",
                "{",
                "    counter++;",
                "}",
            ]
            .iter()
            .map(|line| (*line).to_string())
            .collect(),
        }];
        let answer = serde_json::json!({
            "title": "Тест",
            "scenes": [
                {
                    "type": "code",
                    "voice": "Счётчик увеличивают сразу несколько потоков.",
                    "caption": "counter++", "title": "",
                    "file": "Program.cs", "from": 1, "to": 2, "highlight": [2, 9],
                    "focus": "counter++", "file2": "", "from2": 0, "to2": 0,
                    "highlight2": [], "demo": "", "diagram": "", "labels": [], "values": []
                },
                {
                    "type": "compare",
                    "voice": "Слева без замка, справа под lock.",
                    "caption": "было / стало", "title": "",
                    "file": "Program.cs", "from": 2, "to": 2, "highlight": [],
                    "focus": "", "file2": "Other.cs", "from2": 1, "to2": 3,
                    "highlight2": [], "demo": "", "diagram": "", "labels": [], "values": []
                },
                {
                    "type": "output",
                    "voice": "Запускаем и видим потери.",
                    "caption": "вывод", "title": "",
                    "file": "", "from": 0, "to": 0, "highlight": [],
                    "focus": "5", "file2": "", "from2": 0, "to2": 0,
                    "highlight2": [], "demo": "bad", "diagram": "", "labels": [], "values": []
                },
                {
                    "type": "recap",
                    "voice": "Запомним главное.",
                    "caption": "итог", "title": "Итог",
                    "file": "", "from": 0, "to": 0, "highlight": [],
                    "focus": "", "file2": "", "from2": 0, "to2": 0,
                    "highlight2": [], "demo": "", "diagram": "",
                    "labels": ["Одна переменная — Interlocked", "Несколько полей — lock", "Без await внутри"],
                    "values": []
                }
            ]
        })
        .to_string();
        (answer, files)
    }

    #[test]
    fn parse_strict_collects_problems() {
        // SelfTest.cs:572-573: латиница (lock), неверный файл, всего 3 сцены из 4.
        let (answer, files) = scenario();
        let (script, problems) = parse_script(&answer, &files, true, 4, 4, true);
        // strict: частичный скрипт возвращается с проблемами (WriteAsync переспрашивает при problems>0).
        assert_eq!(
            script.as_ref().expect("частичный скрипт").scenes.len(),
            3,
            "сцена 2 пропущена в strict: {problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("латиница")),
            "латиница не замечена: {problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("Other.cs")),
            "неверный файл не замечен: {problems:?}"
        );
        assert!(
            problems.iter().any(|p| p.contains("сцен 3")),
            "число сцен не замечено: {problems:?}"
        );
        assert_eq!(problems.len(), 3, "{problems:?}");
    }

    #[test]
    fn parse_nonstrict_repairs_and_trims() {
        // SelfTest.cs:574-581: битая сцена → заголовок, латиница → транслит, код дословно.
        let (answer, files) = scenario();
        let (script, _problems) = parse_script(&answer, &files, true, 4, 4, false);
        let script = script.expect("второй ответ починен");
        assert_eq!(script.scenes.len(), 4);
        let code = &script.scenes[0]["code"];
        assert_eq!(
            code["lines"],
            serde_json::json!(["var counter = 0;", "RunParallel(() => counter++);"])
        );
        assert_eq!(code["highlight"].as_array().expect("highlight").len(), 1);
        assert_eq!(script.scenes[1]["type"], "title");
        let voice2 = script.scenes[1]["voice"].as_str().expect("voice");
        assert!(
            !voice2.chars().any(|c| c.is_ascii_alphabetic()),
            "латиница осталась: {voice2}"
        );
        assert_eq!(
            script.scenes[3]["labels"].as_array().expect("labels").len(),
            3
        );
    }

    #[test]
    fn demo_lines_and_props_frames() {
        // SelfTest.cs:582-586: разметка демо и props на 300 кадров, одна глава.
        let bad = demo_lines(
            "═════\n  lock\n═════\n── [bad] без lock ──\n  Ожидали 10\n  ✗ Потеряно 5\n",
        );
        let kinds: Vec<&str> = bad
            .iter()
            .filter_map(|line| line["kind"].as_str())
            .collect();
        assert_eq!(kinds, ["header", "section", "info", "bad"], "{bad:?}");

        let (answer, files) = scenario();
        let (script, _) = parse_script(&answer, &files, true, 4, 4, false);
        let script = script.expect("сценарий");
        let film = to_json(&script, "test", "2026-01-01T00:00:00");
        let demo = serde_json::json!({ "bad": bad, "good": [] });
        let props = props(
            &film,
            "T/L",
            Some(&[
                (0.0, 3.0, 2.5),
                (3.0, 2.0, 1.5),
                (5.0, 2.0, 1.5),
                (7.0, 3.0, 2.5),
            ]),
            Some(&demo),
        );
        assert_eq!(props["durationInFrames"], 300, "{props}");
        assert_eq!(props["scenes"][1]["from"], 90, "{props}");
        assert_eq!(
            props["chapters"].as_array().expect("chapters").len(),
            1,
            "{props}"
        );
    }

    #[test]
    fn clean_and_speakable_basics() {
        assert_eq!(clean_llm_answer("  x  "), "x");
        assert_eq!(clean_llm_answer("\"x\""), "x");
        assert_eq!(speakable("lock"), "лок");
        assert_eq!(speakable("GC"), "джи-си");
        assert_eq!(speakable("counter"), "коунтер");
    }

    #[test]
    fn schema_shape() {
        let schema = schema(4, 4);
        assert_eq!(schema["required"], serde_json::json!(["title", "scenes"]));
        assert_eq!(schema["properties"]["scenes"]["minItems"], 4);
        let props = &schema["properties"]["scenes"]["items"]["properties"];
        assert!(
            props.get("voice").is_some() && props.get("highlight2").is_some(),
            "{props}"
        );
        assert_eq!(
            props["demo"]["enum"],
            serde_json::json!(["", "bad", "good", "both"])
        );
    }

    #[test]
    fn user_message_budget_and_cut() {
        let files = vec![
            SourceFile {
                rel: "A.cs".to_string(),
                lines: vec!["один".to_string(), "два".to_string()],
            },
            SourceFile {
                rel: "Big.cs".to_string(),
                lines: vec!["я".repeat(50_000)],
            },
        ];
        let message = user_message("Тема", "конспект", &files, "", "хорошо", "");
        assert!(message.contains("### FILE A.cs (2 строк)"), "{message}");
        assert!(message.contains("   1| один"), "{message}");
        assert!(
            message.contains("### FILE Big.cs — не показан (лимит длины)"),
            "{message}"
        );
        assert!(
            message.contains("ВЫВОД ДЕМО: dotnet run -- good"),
            "{message}"
        );
        assert!(
            !message.contains("dotnet run -- bad"),
            "пустое демо не печатается: {message}"
        );
    }
}
