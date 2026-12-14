//! Python's string properties for one pinned Unicode version, 15.0 (Python 3.12).
//!
//! `scripts/py-unicode-tables.py` exports the tables and checks that a later Python still agrees on
//! every code point 15.0 assigns. A code point 15.0 leaves unassigned returns `None`, so the engine
//! answers `not_ported` and Python decides it with its own Unicode version.
use serde_json::Value;
use std::sync::OnceLock;

const TABLES: &str = include_str!("../data/unicode-15.0.json");

fn tables() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(TABLES).expect("embedded Unicode tables"))
}

fn within(key: &str, c: char) -> bool {
    let n = u64::from(u32::from(c));
    let Some(ranges) = tables()[key].as_array() else {
        return false;
    };
    let i = ranges.partition_point(|row| row[1].as_u64().is_some_and(|high| high < n));
    ranges
        .get(i)
        .and_then(|row| row[0].as_u64())
        .is_some_and(|low| low <= n)
}

/// Whether Unicode 15.0 assigns `c`.
pub fn assigned(c: char) -> bool {
    within("assigned", c)
}

/// `str.isprintable()` for one character.
pub fn printable(c: char) -> Option<bool> {
    assigned(c).then(|| within("printable", c))
}

/// Whether `c` is a titlecase letter (category Lt, such as `ǅ`), which Python counts as cased.
pub fn titlecase(c: char) -> Option<bool> {
    assigned(c).then(|| within("titlecase", c))
}

/// `str.isalnum()` for one character.
pub fn alnum(c: char) -> Option<bool> {
    assigned(c).then(|| within("alnum", c))
}

/// The outer `None`: unassigned in 15.0. The inner `None`: the character maps to itself.
pub type Mapping = Option<Option<&'static str>>;

fn mapped(key: &str, c: char) -> Mapping {
    if !assigned(c) {
        return None;
    }
    let mut buf = [0; 4];
    Some(
        tables()[key]
            .get(&*c.encode_utf8(&mut buf))
            .map(|value| value.as_str().expect("Unicode table text")),
    )
}

/// `c.casefold()`.
pub fn casefold(c: char) -> Mapping {
    mapped("casefold", c)
}

/// `c.title()` where it differs from `c.upper()`.
pub fn title(c: char) -> Mapping {
    mapped("title", c)
}

/// NFKD of `c.casefold()` without combining marks; a lone mark folds to `""`.
pub fn fold(c: char) -> Mapping {
    mapped("fold", c)
}
