//! Python numbers with `int` and `float` kept apart, as answers that print `2` or `2.0` need.
//!
//! Integers stay within ±2**53, where every comparison with a float and every product here is exact;
//! an operation that would leave that range returns `None`.
use crate::repr::{is_int_text, round_int};
use crate::text::strip;
use serde_json::Value;

/// The largest integer every `f64` comparison and product here keeps exact.
pub const EXACT: i64 = 1 << 53;

/// A Python `int` or `float`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num {
    Int(i64),
    Float(f64),
}

fn exact(value: i64) -> Option<Num> {
    (value.unsigned_abs() <= EXACT.unsigned_abs()).then_some(Num::Int(value))
}

impl Num {
    /// A loaded JSON number (`type(x) in (int, float)`: a `bool` is refused). `None` for an `int` past
    /// ±2**53 or a float that is not finite.
    pub fn of(value: &Value) -> Option<Num> {
        let number = value.as_number()?;
        if is_int_text(number) {
            number.as_i64().and_then(exact)
        } else {
            number
                .as_f64()
                .filter(|value| value.is_finite())
                .map(Num::Float)
        }
    }

    /// Like [`Num::of`], with `True` and `False` as `1` and `0`, as Python's arithmetic takes them.
    pub fn of_number_or_bool(value: &Value) -> Option<Num> {
        match value {
            Value::Bool(flag) => Some(Num::Int(i64::from(*flag))),
            _ => Num::of(value),
        }
    }

    /// `float(self)`.
    pub fn f(self) -> f64 {
        match self {
            Num::Int(value) => value as f64,
            Num::Float(value) => value,
        }
    }

    /// The JSON Python would write: the `int`, or `repr(float)`.
    pub fn value(self) -> Option<Value> {
        match self {
            Num::Int(value) => Some(Value::from(value)),
            Num::Float(value) => crate::json::float_value(value),
        }
    }

    pub fn checked_add(self, other: Num) -> Option<Num> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a.checked_add(b).and_then(exact),
            _ => Some(Num::Float(self.f() + other.f())),
        }
    }

    pub fn checked_sub(self, other: Num) -> Option<Num> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a.checked_sub(b).and_then(exact),
            _ => Some(Num::Float(self.f() - other.f())),
        }
    }

    pub fn checked_mul(self, other: Num) -> Option<Num> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a.checked_mul(b).and_then(exact),
            _ => Some(Num::Float(self.f() * other.f())),
        }
    }

    /// `self / other`, always a float. `None` for a division by zero (Python raises).
    pub fn checked_div(self, other: Num) -> Option<Num> {
        (other.f() != 0.0).then(|| Num::Float(self.f() / other.f()))
    }

    /// `self // other`, floored. `None` for a division by zero.
    pub fn checked_floordiv(self, other: Num) -> Option<Num> {
        match (self, other) {
            (_, Num::Int(0)) => None,
            (Num::Int(a), Num::Int(b)) => {
                exact(a.div_euclid(b) - i64::from(b < 0 && a.rem_euclid(b) != 0))
            }
            _ if other.f() == 0.0 => None,
            _ => Some(Num::Float((self.f() / other.f()).floor())),
        }
    }

    pub fn negated(self) -> Num {
        match self {
            Num::Int(a) => Num::Int(-a),
            Num::Float(a) => Num::Float(-a),
        }
    }

    /// `self < other`, exact because integers stay within ±2**53.
    pub fn lt(self, other: Num) -> bool {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a < b,
            _ => self.f() < other.f(),
        }
    }

    pub fn gt(self, other: Num) -> bool {
        other.lt(self)
    }

    pub fn is_zero(self) -> bool {
        self.f() == 0.0
    }

    /// `round(self)`: an `int` stays, a float rounds half to even.
    pub fn round(self) -> Option<Num> {
        match self {
            Num::Int(_) => Some(self),
            Num::Float(value) => round_int(value).and_then(exact),
        }
    }

    /// `int(self)`: truncates toward zero.
    pub fn int(self) -> Option<Num> {
        match self {
            Num::Int(_) => Some(self),
            Num::Float(value) if value.is_finite() && value.abs() < 9.0e15 => {
                Some(Num::Int(value.trunc() as i64))
            }
            Num::Float(_) => None,
        }
    }
}

/// `max(values)`: the first maximal argument. `None` when empty (Python raises).
pub fn max(values: &[Num]) -> Option<Num> {
    let (&first, rest) = values.split_first()?;
    Some(
        rest.iter()
            .fold(first, |best, &v| if v.gt(best) { v } else { best }),
    )
}

/// `min(values)`: the first minimal argument. `None` when empty.
pub fn min(values: &[Num]) -> Option<Num> {
    let (&first, rest) = values.split_first()?;
    Some(
        rest.iter()
            .fold(first, |best, &v| if v.lt(best) { v } else { best }),
    )
}

/// `sum(values)`, CPython 3.12+: an exact `int` sum until the first float, then Neumaier's compensated
/// sum, adding the compensation only when it is non-zero and finite.
pub fn sum(items: impl IntoIterator<Item = Num>) -> Option<Num> {
    let mut items = items.into_iter();
    let mut integer: i64 = 0;
    let mut start = None;
    for item in items.by_ref() {
        match item {
            Num::Int(value) => integer = integer.checked_add(value)?,
            Num::Float(value) => {
                start = Some(integer as f64 + value);
                break;
            }
        }
    }
    let Some(mut high) = start else {
        return exact(integer);
    };
    let mut low = 0.0;
    for item in items {
        let value = item.f();
        let total = high + value;
        if high.abs() >= value.abs() {
            low += (high - total) + value;
        } else {
            low += (value - total) + high;
        }
        high = total;
    }
    Some(Num::Float(if low != 0.0 && low.is_finite() {
        high + low
    } else {
        high
    }))
}

/// `sum(values)` over floats only (`0` when empty, as Python's `int` start).
pub fn fsum(items: impl IntoIterator<Item = f64>) -> f64 {
    sum(items.into_iter().map(Num::Float)).map_or(0.0, Num::f)
}

/// `int(text)` in base 10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Literal {
    Int(i128),
    /// Python raises `ValueError`.
    Invalid,
    /// Valid only under rules Rust does not reproduce (non-ASCII digits, values past `i128`).
    Unsupported,
}

pub fn int_literal(text: &str) -> Literal {
    let body = strip(text);
    if !body.is_ascii() {
        return Literal::Unsupported;
    }
    let (negative, digits) = match body.as_bytes().first() {
        Some(b'-') => (true, &body[1..]),
        Some(b'+') => (false, &body[1..]),
        _ => (false, body),
    };
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
        || !digits
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'_')
    {
        return Literal::Invalid;
    }
    let clean: String = digits.chars().filter(|c| *c != '_').collect();
    match clean.parse::<i128>() {
        Ok(value) => Literal::Int(if negative { -value } else { value }),
        Err(_) => Literal::Unsupported,
    }
}
