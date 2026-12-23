//! How Python writes numbers and strings, and `round`.
use crate::json::truthy;
use serde_json::Value;

/// `repr(float)` and `json.dumps(float)` for finite values.
pub fn float_repr(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(
            if value.is_sign_negative() {
                "-0.0"
            } else {
                "0.0"
            }
            .into(),
        );
    }
    let scientific = shortest_scientific(value.abs());
    let (mantissa, exponent) = scientific.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let sign = if value < 0.0 { "-" } else { "" };
    if !(-4..16).contains(&exponent) {
        let (head, tail) = digits.split_at(1);
        let mantissa = if tail.is_empty() {
            head.to_string()
        } else {
            format!("{head}.{tail}")
        };
        let sign_e = if exponent < 0 { '-' } else { '+' };
        return Some(format!("{sign}{mantissa}e{sign_e}{:02}", exponent.abs()));
    }
    let point = exponent + 1;
    let text = if point <= 0 {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    } else if point as usize >= digits.len() {
        format!("{digits}{}.0", "0".repeat(point as usize - digits.len()))
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    };
    Some(format!("{sign}{text}"))
}

/// The shortest round-trip digits of a finite float, as CPython picks them: "1.2345e-7", "1e16".
fn shortest_scientific(value: f64) -> String {
    let shortest = format!("{value:e}");
    let mantissa = shortest.split('e').next().unwrap_or_default();
    let digits = mantissa.bytes().filter(u8::is_ascii_digit).count();
    // `{:e}` finds how many digits are enough, but between two texts of that length at the same distance it may take
    // the odd one. A fixed number of digits rounds the exact value, ties to even. Next to a power of two that rounding
    // may read back as another float: there `{:e}` is right.
    let nearest = format!("{value:.*e}", digits.saturating_sub(1));
    match nearest.parse::<f64>() {
        Ok(back) if back.to_bits() == value.to_bits() => nearest,
        _ => shortest,
    }
}

/// `format(value, "g")`: six significant digits, trailing zeros removed.
pub fn format_g(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(if value.is_sign_negative() { "-0" } else { "0" }.into());
    }
    let scientific = format!("{value:.5e}");
    let (mantissa, exponent) = scientific.split_once('e')?;
    let exponent: i32 = exponent.parse().ok()?;
    if !(-4..6).contains(&exponent) {
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        let sign = if exponent < 0 { '-' } else { '+' };
        return Some(format!("{mantissa}e{sign}{:02}", exponent.abs()));
    }
    let decimals = (5 - exponent).max(0) as usize;
    let text = format!("{value:.decimals$}");
    Some(if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    })
}

/// `repr(str)` for text without control characters other than `\n`, `\r` and `\t`.
pub fn repr_str(text: &str) -> Option<String> {
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(text.len() + 2);
    out.push(quote);
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => return None,
            // repr escapes what str.isprintable rejects; outside the pinned tables, Python decides.
            c if !c.is_ascii() && !crate::unicode::printable(c)? => return None,
            c => out.push(c),
        }
    }
    out.push(quote);
    Some(out)
}

/// `round(value, digits)` with CPython's correctly rounded result.
pub fn round_to(value: f64, digits: usize) -> Option<f64> {
    if !value.is_finite() {
        return None;
    }
    // Rust formats the exact binary value rounded half to even, like CPython's dtoa.
    format!("{value:.digits$}").parse().ok()
}

/// `round(value)` to an integer: half to even on the exact value.
pub fn round_int(value: f64) -> Option<i64> {
    if !value.is_finite() || value.abs() > 9.0e15 {
        return None;
    }
    let floor = value.floor();
    let diff = value - floor;
    let rounded = if diff > 0.5 || (diff == 0.5 && floor % 2.0 != 0.0) {
        floor + 1.0
    } else {
        floor
    };
    Some(rounded as i64)
}

/// `float(text)` for the plain decimal forms only (no `inf`, `nan`, underscores or non-ASCII digits).
pub fn parse_float(text: &str) -> Option<f64> {
    let text = crate::text::strip(text);
    let body = text.strip_prefix(['+', '-']).unwrap_or(text);
    let plain = !body.is_empty()
        && body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
        && body
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.');
    if !plain {
        return None;
    }
    text.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Whether a loaded JSON number is a Python `int` (no fraction or exponent in its text).
pub fn is_int_text(number: &serde_json::Number) -> bool {
    !number.to_string().contains(['.', 'e', 'E'])
}

/// `str(value)` for a loaded JSON scalar; containers are refused.
pub fn str_of(value: &Value) -> Option<String> {
    match value {
        Value::Null => Some("None".into()),
        Value::Bool(true) => Some("True".into()),
        Value::Bool(false) => Some("False".into()),
        Value::String(text) => Some(text.clone()),
        Value::Number(number) if is_int_text(number) => Some(
            number
                .as_i64()
                .map(|n| n.to_string())
                .unwrap_or_else(|| number.to_string().trim_start_matches('+').to_string()),
        ),
        Value::Number(number) => float_repr(number.as_f64()?),
        _ => None,
    }
}

/// `str(value or "")`.
pub fn str_or_empty(value: &Value) -> Option<String> {
    if truthy(value) {
        str_of(value)
    } else {
        Some(String::new())
    }
}
