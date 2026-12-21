//! Indentar y reducir JSON sin cambiar ningún valor: cada cadena, número y palabra se copia tal
//! cual (`2.50` sigue siendo `2.50`, y las claves repetidas siguen ahí). Un JSON no válido no se
//! formatea: se dice qué falla y en qué línea.

use crate::fmtcss::{FormatError, FormatProblem, MAX_DEPTH};

enum Value<'a> {
    /// Una cadena, un número, `true`, `false` o `null`, escrito como está.
    Atom(&'a str),
    Array(Vec<Value<'a>>),
    Object(Vec<(&'a str, Value<'a>)>),
}

struct Reader<'a> {
    src: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn line(&self, at: usize) -> usize {
        self.src[..at.min(self.src.len())].matches('\n').count() + 1
    }

    fn fail<T>(&self, at: usize, problem: FormatProblem) -> Result<T, FormatError> {
        Err(FormatError { line: self.line(at), problem })
    }

    fn skip_ws(&mut self) {
        let b = self.src.as_bytes();
        while self.at < b.len() && matches!(b[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.src[self.at..].chars().next()
    }

    /// Lo que hay en `at` no cabe ahí (o el texto se acabó, si `open` dice dónde empezó el bloque).
    fn unexpected<T>(&self, open: Option<usize>) -> Result<T, FormatError> {
        match (self.peek(), open) {
            (Some(c), _) => self.fail(self.at, FormatProblem::Unexpected(c)),
            (None, Some(o)) => self.fail(o, FormatProblem::UnclosedBrace),
            (None, None) => self.fail(self.at, FormatProblem::Empty),
        }
    }

    fn string(&mut self) -> Result<&'a str, FormatError> {
        let b = self.src.as_bytes();
        let start = self.at;
        let mut j = start + 1;
        while j < b.len() {
            match b[j] {
                b'\\' => j += 2,
                b'"' => {
                    self.at = j + 1;
                    return Ok(&self.src[start..self.at]);
                }
                b'\n' => break,
                _ => j += 1,
            }
        }
        self.fail(start, FormatProblem::UnclosedString)
    }

    fn atom(&mut self) -> Result<&'a str, FormatError> {
        let b = self.src.as_bytes();
        let start = self.at;
        while self.at < b.len() && (b[self.at].is_ascii_alphanumeric() || matches!(b[self.at], b'+' | b'-' | b'.')) {
            self.at += 1;
        }
        let word = &self.src[start..self.at];
        if matches!(word, "true" | "false" | "null") || is_number(word) {
            Ok(word)
        } else {
            self.at = start;
            self.unexpected(None)
        }
    }

    /// `depth` es cuántos `[` y `{` rodean el valor.
    fn value(&mut self, depth: usize) -> Result<Value<'a>, FormatError> {
        self.skip_ws();
        if matches!(self.peek(), Some('[' | '{')) && depth == MAX_DEPTH {
            return self.fail(self.at, FormatProblem::TooDeep);
        }
        match self.peek() {
            Some('"') => Ok(Value::Atom(self.string()?)),
            Some('[') => {
                let open = self.at;
                self.at += 1;
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.at += 1;
                    return Ok(Value::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    if self.after_item(']', open)? {
                        return Ok(Value::Array(items));
                    }
                }
            }
            Some('{') => {
                let open = self.at;
                self.at += 1;
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.at += 1;
                    return Ok(Value::Object(items));
                }
                loop {
                    self.skip_ws();
                    if self.peek() != Some('"') {
                        return self.unexpected(Some(open));
                    }
                    let key = self.string()?;
                    self.skip_ws();
                    if self.peek() != Some(':') {
                        return self.unexpected(Some(open));
                    }
                    self.at += 1;
                    items.push((key, self.value(depth + 1)?));
                    if self.after_item('}', open)? {
                        return Ok(Value::Object(items));
                    }
                }
            }
            Some(_) => Ok(Value::Atom(self.atom()?)),
            None => self.unexpected(None),
        }
    }

    /// Tras un elemento: `true` si `close` cierra el bloque, `false` si sigue otro tras una coma.
    fn after_item(&mut self, close: char, open: usize) -> Result<bool, FormatError> {
        self.skip_ws();
        match self.peek() {
            Some(c) if c == close => {
                self.at += 1;
                Ok(true)
            }
            Some(',') => {
                self.at += 1;
                self.skip_ws();
                if matches!(self.peek(), Some(']' | '}')) {
                    return self.fail(self.at, FormatProblem::TrailingComma);
                }
                Ok(false)
            }
            _ => self.unexpected(Some(open)),
        }
    }
}

/// ¿Es un número de JSON? `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`
fn is_number(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - start
    };
    let int_start = i;
    let int = digits(&mut i);
    if int == 0 || (int > 1 && b[int_start] == b'0') {
        return false;
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        if digits(&mut i) == 0 {
            return false;
        }
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        if digits(&mut i) == 0 {
            return false;
        }
    }
    i == b.len()
}

fn read(src: &str) -> Result<Value<'_>, FormatError> {
    let mut r = Reader { src, at: 0 };
    let v = r.value(0)?;
    r.skip_ws();
    if r.at < src.len() {
        return r.unexpected(None);
    }
    Ok(v)
}

fn write(v: &Value, level: Option<usize>, out: &mut String) {
    let open_item = |out: &mut String, n: usize| {
        if n > 0 {
            out.push(',');
        }
        if let Some(l) = level {
            out.push('\n');
            out.push_str(&"\t".repeat(l + 1));
        }
    };
    let close = |out: &mut String, c: char| {
        if let Some(l) = level {
            out.push('\n');
            out.push_str(&"\t".repeat(l));
        }
        out.push(c);
    };
    let deeper = level.map(|l| l + 1);
    match v {
        Value::Atom(a) => out.push_str(a),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Object(items) if items.is_empty() => out.push_str("{}"),
        Value::Array(items) => {
            out.push('[');
            for (n, item) in items.iter().enumerate() {
                open_item(out, n);
                write(item, deeper, out);
            }
            close(out, ']');
        }
        Value::Object(items) => {
            out.push('{');
            for (n, (key, item)) in items.iter().enumerate() {
                open_item(out, n);
                out.push_str(key);
                out.push_str(if level.is_some() { ": " } else { ":" });
                write(item, deeper, out);
            }
            close(out, '}');
        }
    }
}

/// Indenta con una tabulación por nivel, un elemento por línea; `{}` y `[]` vacíos quedan así.
/// El resultado usa `\n` y acaba en salto de línea.
pub fn indent_json(src: &str) -> Result<String, FormatError> {
    let mut out = String::new();
    write(&read(src)?, Some(0), &mut out);
    out.push('\n');
    Ok(out)
}

/// Reduce a una línea, sin espacios fuera de las cadenas.
pub fn minify_json(src: &str) -> Result<String, FormatError> {
    let mut out = String::new();
    write(&read(src)?, None, &mut out);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indents_with_tabs_and_keeps_tokens() {
        let src = "{\"a\":[1,2.50,{}],\"b\" : null,\"c\":[ ],\"d\":\"x \\\" y\"}";
        assert_eq!(
            indent_json(src).unwrap(),
            "{\n\t\"a\": [\n\t\t1,\n\t\t2.50,\n\t\t{}\n\t],\n\t\"b\": null,\n\t\"c\": [],\n\t\"d\": \"x \\\" y\"\n}\n"
        );
        assert_eq!(minify_json(src).unwrap(), "{\"a\":[1,2.50,{}],\"b\":null,\"c\":[],\"d\":\"x \\\" y\"}");
        assert_eq!(indent_json(" 1e+5 ").unwrap(), "1e+5\n");
        assert_eq!(minify_json("[ true ,false ]").unwrap(), "[true,false]");
    }

    #[test]
    fn duplicate_keys_stay() {
        assert_eq!(minify_json("{\"a\": 1, \"a\": 2}").unwrap(), "{\"a\":1,\"a\":2}");
    }

    #[test]
    fn invalid_json_is_refused_with_its_line() {
        let err = |s: &str| indent_json(s).unwrap_err();
        assert_eq!(err("[1,\n2,\n]"), FormatError { line: 3, problem: FormatProblem::TrailingComma });
        assert_eq!(err("{\"a\":\n\"b}"), FormatError { line: 2, problem: FormatProblem::UnclosedString });
        assert_eq!(err("{\"a\": 1 // nota\n}").problem, FormatProblem::Unexpected('/'));
        assert_eq!(err("{\"a\": hola}").problem, FormatProblem::Unexpected('h'));
        assert_eq!(err("{\"a\": 1\n").problem, FormatProblem::UnclosedBrace);
        assert_eq!(err("[1]]").problem, FormatProblem::Unexpected(']'));
        assert_eq!(err("  ").problem, FormatProblem::Empty);
        assert_eq!(err("{1:2}").problem, FormatProblem::Unexpected('1'));
        assert_eq!(err("[1 2]").problem, FormatProblem::Unexpected('2'));
    }

    #[test]
    fn too_deep_is_an_error_not_a_crash() {
        let run = std::thread::Builder::new().stack_size(1 << 20).spawn(|| {
            let nest = |n: usize| format!("{}1{}", "[\n".repeat(n), "]".repeat(n));
            let ok = nest(MAX_DEPTH);
            assert!(indent_json(&ok).is_ok() && minify_json(&ok).is_ok());
            let want = FormatError { line: MAX_DEPTH + 1, problem: FormatProblem::TooDeep };
            assert_eq!(indent_json(&nest(MAX_DEPTH + 1)), Err(want));
            let objects = format!("{}1{}", "{\"a\":".repeat(MAX_DEPTH + 1), "}".repeat(MAX_DEPTH + 1));
            assert_eq!(minify_json(&objects).unwrap_err().problem, FormatProblem::TooDeep);
            assert_eq!(minify_json(&"[".repeat(100_000)).unwrap_err().problem, FormatProblem::TooDeep);
        });
        run.unwrap().join().unwrap();
    }

    struct Random(u64);
    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    fn value(r: &mut Random, depth: usize) -> String {
        const ATOMS: &[&str] = &["0", "-1.50", "1e+3", "true", "false", "null", "\"a\"", "\"x\\\"y \\\\ z\"", "\"ñandú\"", "\"\""];
        const WS: &[&str] = &["", " ", "\n", "\t\r\n "];
        let ws = |r: &mut Random| WS[(r.next() % WS.len() as u64) as usize];
        match r.next() % 4 {
            0 if depth < 3 => {
                let items: Vec<String> = (0..r.next() % 4).map(|_| format!("{}{}{}", ws(r), value(r, depth + 1), ws(r))).collect();
                format!("[{}{}]", items.join(","), ws(r))
            }
            1 if depth < 3 => {
                let items: Vec<String> =
                    (0..r.next() % 4).map(|k| format!("{}\"k{}\"{}:{}{}", ws(r), k % 2, ws(r), ws(r), value(r, depth + 1))).collect();
                format!("{{{}{}}}", items.join(","), ws(r))
            }
            _ => ATOMS[(r.next() % ATOMS.len() as u64) as usize].to_string(),
        }
    }

    #[test]
    fn same_value_before_and_after() {
        let mut r = Random(0x2026_1224);
        for _ in 0..1000 {
            let s = value(&mut r, 0);
            let read = |t: &str| serde_json::from_str::<serde_json::Value>(t).unwrap();
            let (i, m) = (indent_json(&s).unwrap(), minify_json(&s).unwrap());
            assert_eq!(read(&i), read(&s), "{s:?}");
            assert_eq!(read(&m), read(&s), "{s:?}");
            assert_eq!(indent_json(&i).unwrap(), i, "{s:?}");
            assert_eq!(minify_json(&i).unwrap(), m, "{s:?}");
        }
    }
}
