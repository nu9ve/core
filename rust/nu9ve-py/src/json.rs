//! `json.dumps`, truthiness and `==` of values loaded with `json.loads`.
use crate::num::Num;
use crate::repr::{float_repr, is_int_text};
use serde_json::{Number, Value};

/// The options of `json.dumps` that change its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// `indent=`; `None` writes everything on one line.
    pub indent: Option<usize>,
    pub sort_keys: bool,
    pub ensure_ascii: bool,
    /// `separators=(",", ":")`. Without it: `", "` and `": "` on one line, `","` and `": "` with an indent.
    pub compact: bool,
}

impl Style {
    /// `json.dumps(value)`.
    pub const DEFAULT: Style = Style {
        indent: None,
        sort_keys: false,
        ensure_ascii: true,
        compact: false,
    };
    /// `json.dumps(value, separators=(",", ":"))`.
    pub const COMPACT: Style = Style {
        compact: true,
        ..Style::DEFAULT
    };
    /// `json.dumps(value, sort_keys=True, separators=(",", ":"))`: keys and hashes.
    pub const SORTED_COMPACT: Style = Style {
        sort_keys: true,
        compact: true,
        ..Style::DEFAULT
    };
    /// `json.dumps(value, indent=2, ensure_ascii=False)`: a file a person reads.
    pub const FILE: Style = Style {
        indent: Some(2),
        sort_keys: false,
        ensure_ascii: false,
        compact: false,
    };

    pub const fn sorted(self) -> Self {
        Style {
            sort_keys: true,
            ..self
        }
    }

    pub const fn utf8(self) -> Self {
        Style {
            ensure_ascii: false,
            ..self
        }
    }

    pub const fn indent(self, width: usize) -> Self {
        Style {
            indent: Some(width),
            ..self
        }
    }
}

/// `json.dumps(value, ...)` with `style`; `None` for a float Python would write as `NaN` or `Infinity`.
pub fn dumps(value: &Value, style: Style) -> Option<String> {
    let mut out = String::new();
    write(value, style, 1, &mut out)?;
    Some(out)
}

fn newline(style: Style, level: usize, out: &mut String) {
    if let Some(width) = style.indent {
        out.push('\n');
        out.push_str(&" ".repeat(width * level));
    }
}

fn separator(style: Style, out: &mut String) {
    out.push_str(if style.indent.is_some() || style.compact {
        ","
    } else {
        ", "
    });
}

fn write(value: &Value, style: Style, level: usize, out: &mut String) -> Option<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => out.push_str(&number_text(number)?),
        Value::String(text) => escape(text, style.ensure_ascii, out),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    separator(style, out);
                }
                newline(style, level, out);
                write(item, style, level + 1, out)?;
            }
            newline(style, level - 1, out);
            out.push(']');
        }
        Value::Object(map) if map.is_empty() => out.push_str("{}"),
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            if style.sort_keys {
                keys.sort();
            }
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    separator(style, out);
                }
                newline(style, level, out);
                escape(key, style.ensure_ascii, out);
                out.push_str(if style.compact { ":" } else { ": " });
                write(&map[key], style, level + 1, out)?;
            }
            newline(style, level - 1, out);
            out.push('}');
        }
    }
    Some(())
}

/// How Python writes back a loaded JSON number: its `int` text, or `repr(float)`.
fn number_text(number: &Number) -> Option<String> {
    if is_int_text(number) {
        Some(match (number.as_i64(), number.as_u64()) {
            (Some(value), _) => value.to_string(),
            (None, Some(value)) => value.to_string(),
            _ => number.to_string().trim_start_matches('+').to_string(),
        })
    } else {
        float_repr(number.as_f64()?)
    }
}

/// A JSON string as `json.dumps` writes it.
pub fn escape(text: &str, ensure_ascii: bool, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c if ensure_ascii && !c.is_ascii() => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// A JSON number holding `repr(value)`, as Python would answer it.
pub fn float_value(value: f64) -> Option<Value> {
    serde_json::from_str(&float_repr(value)?).ok()
}

/// Python truthiness of a loaded value.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// Python `a == b` for loaded values (`True == 1`, `1 == 1.0`); `None` when Rust cannot tell exactly.
pub fn py_eq(a: &Value, b: &Value) -> Option<bool> {
    let numeric = |value: &Value| match value {
        Value::Bool(flag) => Some(Some(Num::Int(i64::from(*flag)))),
        Value::Number(_) => Some(Num::of(value)),
        _ => None,
    };
    if let (Some(left), Some(right)) = (numeric(a), numeric(b)) {
        return match (left, right) {
            (Some(Num::Int(x)), Some(Num::Int(y))) => Some(x == y),
            (Some(x), Some(y)) => Some(x.f() == y.f()),
            _ => match (a, b) {
                (Value::Number(x), Value::Number(y)) if is_int_text(x) && is_int_text(y) => {
                    Some(x.to_string() == y.to_string())
                }
                _ => None,
            },
        };
    }
    match (a, b) {
        (Value::Null, Value::Null) => Some(true),
        (Value::String(x), Value::String(y)) => Some(x == y),
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(false);
            }
            for (left, right) in x.iter().zip(y) {
                if !py_eq(left, right)? {
                    return Some(false);
                }
            }
            Some(true)
        }
        (Value::Object(x), Value::Object(y)) => {
            if x.len() != y.len() {
                return Some(false);
            }
            for (key, left) in x {
                let Some(right) = y.get(key) else {
                    return Some(false);
                };
                if !py_eq(left, right)? {
                    return Some(false);
                }
            }
            Some(true)
        }
        _ => Some(false),
    }
}
