// Miudezas de texto. Os tamanhos contam-se como o JavaScript os conta (em unidades de UTF-16): é o que o resto do Folio espera.
use regex::{Captures, Regex};
use serde_json::Value;

/** Uma expressão regular compilada uma vez só. `\d` e `\w` valem o que valem em JavaScript: só ASCII. */
#[macro_export]
macro_rules! re {
    ($e:expr) => {{
        static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        R.get_or_init(|| $crate::texto::como_js($e))
    }};
}
pub fn como_js(e: &str) -> Regex {
    let mut out = String::new();
    let mut classe = false;
    let mut it = e.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some('d') => out.push_str(if classe { "0-9" } else { "[0-9]" }),
                Some('w') => out.push_str(if classe { "0-9A-Za-z_" } else { "[0-9A-Za-z_]" }),
                Some('W') => out.push_str(r"[^0-9A-Za-z_]"),
                Some('b') => out.push_str(r"(?-u:\b)"),
                Some(x) => out.extend(['\\', x]),
                None => {}
            },
            '[' if !classe => { classe = true; out.push('['); }
            ']' if classe => { classe = false; out.push(']'); }
            _ => out.push(c),
        }
    }
    Regex::new(&out).unwrap_or_else(|x| panic!("{e}: {x}"))
}

pub fn tam(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}
/** slice(0, n) */
pub fn corta(s: &str, n: usize) -> &str {
    let mut k = 0;
    for (i, c) in s.char_indices() {
        k += c.len_utf16();
        if k > n {
            return &s[..i];
        }
    }
    s
}
pub fn espacos(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut antes = false;
    for c in s.chars() {
        let e = c.is_whitespace() || c == '\u{feff}';
        if !e {
            out.push(c);
        } else if !antes {
            out.push(' ');
        }
        antes = e;
    }
    out
}
pub fn entidades(s: &str, nbsp: bool) -> String {
    re!(r"(?i)&(?:#x([\da-f]+)|#(\d+)|(\w+));")
        .replace_all(s, |c: &Captures| {
            let n = c.get(1).map(|x| u32::from_str_radix(x.as_str(), 16)).or(c.get(2).map(|x| x.as_str().parse()));
            let r = match (n, c.get(3).map(|x| x.as_str())) {
                (Some(n), _) => n.ok().and_then(char::from_u32).map(String::from),
                (_, Some("amp")) => Some("&".into()),
                (_, Some("lt")) => Some("<".into()),
                (_, Some("gt")) => Some(">".into()),
                (_, Some("quot")) => Some("\"".into()),
                (_, Some("apos")) => Some("'".into()),
                (_, Some("nbsp")) if nbsp => Some(" ".into()),
                _ => None,
            };
            r.unwrap_or_else(|| c[0].to_string())
        })
        .into_owned()
}
pub fn sem_tags(s: &str) -> std::borrow::Cow<'_, str> {
    re!(r"<[^>]+>").replace_all(s, "")
}

// ------------------------------------------------------------------ o que vem de fora em JSON, sem confiar na forma
pub fn txt(v: &Value, max: usize) -> String {
    corta(espacos(v.as_str().unwrap_or("")).trim(), max).to_string()
}
pub fn num(v: &Value, a: f64, b: f64) -> f64 {
    let n = match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().parse().unwrap_or(0.0),
        Value::Bool(true) => 1.0,
        _ => 0.0,
    };
    (if n.is_nan() { 0.0 } else { n }).max(a).min(b)
}
pub fn redondo(n: f64) -> i64 {
    (n + 0.5).floor() as i64
}
pub fn lista(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}
pub fn unicos<T: PartialEq>(l: impl IntoIterator<Item = T>) -> Vec<T> {
    let mut out = Vec::new();
    for x in l {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}
