//! Мини-парсер JSON — ТОЛЬКО для тестов (`#[cfg(test)]` в `lib.rs`).
//!
//! Зачем самописный, если serde есть в экосистеме: `serde/serde_json` не
//! подключены на уровне workspace (в корневом `Cargo.toml` нет
//! `[workspace.dependencies]`; правило фазы 5 — не добавлять самому). Парсер
//! строгий и маленький: без комментариев, без trailing commas, без ведущих
//! нулей у чисел, с UTF-8 и экранированиями — ровно то, что кладёт в
//! `theme/pixel.json` человек. Используется тестом сверки токенов с
//! `pixel.json` («генерация токенов из JSON + проверка в тестах»,
//! `RUST-STUDIO-ПРОМПТ.md:174`).

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    /// Значение ключа объекта.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Цепочка ключей: `json.path(&["palettes", "dark", "bg"])`.
    #[must_use]
    pub fn path(&self, keys: &[&str]) -> Option<&Value> {
        let mut cur = self;
        for key in keys {
            cur = cur.get(key)?;
        }
        Some(cur)
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Self::Arr(items) => Some(items),
            _ => None,
        }
    }
}

/// Разбор полного документа; ошибка содержит позицию байта.
pub fn parse(src: &str) -> Result<Value, String> {
    let mut p = Parser {
        b: src.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i != p.b.len() {
        return Err(format!("хвост после значения на байте {}", p.i));
    }
    Ok(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.peek() == Some(byte) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("ожидался байт {:#04x} на позиции {}", byte, self.i))
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, String> {
        if self.b[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            Ok(value)
        } else {
            Err(format!("ожидался литерал `{word}` на позиции {}", self.i))
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(Value::Str(self.string()?)),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'n') => self.literal("null", Value::Null),
            Some(c) if c == b'-' || c.is_ascii_digit() => self.number(),
            _ => Err(format!(
                "ожидалось значение, найден байт {:?} на позиции {}",
                self.peek(),
                self.i
            )),
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.expect(b'{')?;
        let mut entries: Vec<(String, Value)> = Vec::new();
        self.ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            return Ok(Value::Obj(entries));
        }
        loop {
            self.ws();
            let key = self.string()?;
            self.ws();
            self.expect(b':')?;
            self.ws();
            let value = self.value()?;
            entries.push((key, value));
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Value::Obj(entries));
                }
                _ => return Err(format!("ожидался ',' или '}}' на позиции {}", self.i)),
            }
        }
    }

    fn array(&mut self) -> Result<Value, String> {
        self.expect(b'[')?;
        let mut items: Vec<Value> = Vec::new();
        self.ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            return Ok(Value::Arr(items));
        }
        loop {
            self.ws();
            items.push(self.value()?);
            self.ws();
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b']') => {
                    self.i += 1;
                    return Ok(Value::Arr(items));
                }
                _ => return Err(format!("ожидался ',' или ']' на позиции {}", self.i)),
            }
        }
    }

    /// Строка с экранированиями; побайтовые UTF-8-хвосты копируются как есть.
    fn string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        let mut run_start = self.i;
        loop {
            match self.peek() {
                None => return Err("незакрытая строка".to_owned()),
                Some(b'"') => {
                    self.push_run(&mut out, run_start, self.i)?;
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.push_run(&mut out, run_start, self.i)?;
                    self.i += 1;
                    self.escape(&mut out)?;
                    run_start = self.i;
                }
                Some(_) => self.i += 1,
            }
        }
    }

    /// Копирует UTF-8-сегмент `[start, end)` в `out` (без экранированных символов).
    fn push_run(&self, out: &mut String, start: usize, end: usize) -> Result<(), String> {
        if end > start {
            let segment = std::str::from_utf8(&self.b[start..end])
                .map_err(|e| format!("не-UTF8 в строке: {e}"))?;
            out.push_str(segment);
        }
        Ok(())
    }

    fn escape(&mut self, out: &mut String) -> Result<(), String> {
        let Some(esc) = self.peek() else {
            return Err("незакрытый экранированный символ".to_owned());
        };
        self.i += 1;
        match esc {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{0008}'),
            b'f' => out.push('\u{000C}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let hex = self
                    .b
                    .get(self.i..self.i + 4)
                    .and_then(|s| std::str::from_utf8(s).ok());
                let Some(hex) = hex else {
                    return Err("ожидались 4 hex-цифры после \\u".to_owned());
                };
                let code = u32::from_str_radix(hex, 16)
                    .map_err(|_| format!("не-hex последовательность \\u{hex}"))?;
                let Some(ch) = char::from_u32(code) else {
                    return Err(format!("недопустимый код \\u{code:#x}"));
                };
                out.push(ch);
                self.i += 4;
            }
            other => return Err(format!("неизвестный экранированный символ {other:#04x}")),
        }
        Ok(())
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let int_start = self.i;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == int_start {
            return Err(format!("ожидались цифры на позиции {}", self.i));
        }
        // JSON-строгость: ведущих нулей нет («01» — ошибка; «0» и «0.x» — можно).
        if self.i - int_start > 1 && self.b[int_start] == b'0' {
            return Err(format!("ведущий ноль в числе на позиции {int_start}"));
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            let frac_start = self.i;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
            if self.i == frac_start {
                return Err(format!("ожидались цифры после '.' на позиции {}", self.i));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            let exp_start = self.i;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.i += 1;
            }
            if self.i == exp_start {
                return Err(format!("ожидались цифры экспоненты на позиции {}", self.i));
            }
        }
        let raw = std::str::from_utf8(&self.b[start..self.i])
            .map_err(|e| format!("не-UTF8 в числе: {e}"))?;
        raw.parse::<f64>()
            .map(Value::Num)
            .map_err(|e| format!("некорректное число `{raw}`: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scalars() {
        assert_eq!(parse("null").unwrap(), Value::Null);
        assert_eq!(parse("true").unwrap(), Value::Bool(true));
        assert_eq!(parse("42").unwrap(), Value::Num(42.0));
        assert_eq!(parse("-1.5").unwrap(), Value::Num(-1.5));
        assert_eq!(parse("2e3").unwrap(), Value::Num(2000.0));
        assert_eq!(parse("\"текст\"").unwrap(), Value::Str("текст".to_owned()));
    }

    #[test]
    fn parses_nested_object_and_array() {
        let v = parse(r#"{"a": {"b": [1, 2, "x"]}, "c": false}"#).unwrap();
        assert_eq!(
            v.path(&["a", "b"])
                .and_then(Value::as_arr)
                .map(<[Value]>::len),
            Some(3)
        );
        assert_eq!(
            v.path(&["a", "b"]),
            Some(&Value::Arr(vec![
                Value::Num(1.0),
                Value::Num(2.0),
                Value::Str("x".to_owned()),
            ]))
        );
        assert_eq!(v.get("c"), Some(&Value::Bool(false)));
    }

    #[test]
    fn parses_escapes_and_utf8() {
        let v = parse(r#"{"s": "a\"b\\c\nd\u0041", "r": "привет"}"#).unwrap();
        assert_eq!(v.path(&["s"]).and_then(Value::as_str), Some("a\"b\\c\ndA"));
        assert_eq!(v.path(&["r"]).and_then(Value::as_str), Some("привет"));
    }

    #[test]
    fn rejects_malformed() {
        assert!(parse("").is_err());
        assert!(parse("{").is_err());
        assert!(parse("{\"a\":}").is_err());
        assert!(parse("[1,]").is_err());
        assert!(parse("01").is_err()); // ведущий ноль запрещён JSON
        assert!(parse("-").is_err());
        assert!(parse("true trailing").is_err());
        assert!(parse("\"unterminated").is_err());
    }
}
