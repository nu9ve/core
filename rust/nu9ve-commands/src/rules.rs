//! §1 and §2 on the bytes of a reply: a port of `catalog_problem` in scripts/commands-examples.py.

use crate::{CONTRACT, Kind, Level, MAX_BYTES, MAX_COMMANDS, tool_name};
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::fmt;

/// The first problem of a catalog (§2), with the codes of the reference. `TooLarge` and `NotJson` come before
/// the contract's list, as there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Problem {
    TooLarge,
    NotJson,
    NotObject,
    MissingField,
    WrongType,
    UnknownContract,
    BadRevision,
    TooMany,
    BadId,
    DuplicateId,
    BadTitle,
    BadGroup,
    BadKind,
    BadLevel,
    BadShort,
    BadSchema,
    BadArguments,
    BadRun,
    BadOrigin,
    GestureRuns,
    McpWithoutRun,
    IrreversibleNotAct,
    NameCollision,
}

impl Problem {
    /// Every code, in the order the validator looks for them.
    pub const ALL: [Problem; 23] = [
        Problem::TooLarge,
        Problem::NotJson,
        Problem::NotObject,
        Problem::MissingField,
        Problem::WrongType,
        Problem::UnknownContract,
        Problem::BadRevision,
        Problem::TooMany,
        Problem::BadId,
        Problem::DuplicateId,
        Problem::BadTitle,
        Problem::BadGroup,
        Problem::BadKind,
        Problem::BadLevel,
        Problem::BadShort,
        Problem::BadSchema,
        Problem::BadArguments,
        Problem::BadRun,
        Problem::BadOrigin,
        Problem::GestureRuns,
        Problem::McpWithoutRun,
        Problem::IrreversibleNotAct,
        Problem::NameCollision,
    ];

    /// The code of §2 (`bad_id`).
    pub fn code(self) -> &'static str {
        match self {
            Problem::TooLarge => "too_large",
            Problem::NotJson => "not_json",
            Problem::NotObject => "not_object",
            Problem::MissingField => "missing_field",
            Problem::WrongType => "wrong_type",
            Problem::UnknownContract => "unknown_contract",
            Problem::BadRevision => "bad_revision",
            Problem::TooMany => "too_many",
            Problem::BadId => "bad_id",
            Problem::DuplicateId => "duplicate_id",
            Problem::BadTitle => "bad_title",
            Problem::BadGroup => "bad_group",
            Problem::BadKind => "bad_kind",
            Problem::BadLevel => "bad_level",
            Problem::BadShort => "bad_short",
            Problem::BadSchema => "bad_schema",
            Problem::BadArguments => "bad_arguments",
            Problem::BadRun => "bad_run",
            Problem::BadOrigin => "bad_origin",
            Problem::GestureRuns => "gesture_runs",
            Problem::McpWithoutRun => "mcp_without_run",
            Problem::IrreversibleNotAct => "irreversible_not_act",
            Problem::NameCollision => "name_collision",
        }
    }

    /// The problem with this code, if it is one.
    pub fn from_code(code: &str) -> Option<Problem> {
        Problem::ALL.into_iter().find(|p| p.code() == code)
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid command catalog: {}", self.code())
    }
}

impl std::error::Error for Problem {}

/// §2: `None` when the data of a `commands` reply is valid, otherwise its first problem. Takes the text or its
/// bytes; bytes that are not UTF-8 are `not_json`.
pub fn problem(bytes: impl AsRef<[u8]>) -> Option<Problem> {
    let bytes = bytes.as_ref();
    if bytes.len() > MAX_BYTES {
        return Some(Problem::TooLarge);
    }
    // serde_json rejects NaN and Infinity, as the reference's parse_constant does, and bytes that are not UTF-8.
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return Some(Problem::NotJson);
    };
    catalog_problem(&value)
}

#[derive(Clone, Copy)]
enum Type {
    String,
    Bool,
    Object,
    Array,
}

fn has(value: &Value, kind: Type) -> bool {
    match kind {
        Type::String => value.is_string(),
        Type::Bool => value.is_boolean(),
        Type::Object => value.is_object(),
        Type::Array => value.is_array(),
    }
}

const REQUIRED: [(&str, Type); 5] = [
    ("id", Type::String),
    ("title", Type::String),
    ("group", Type::String),
    ("kind", Type::String),
    ("level", Type::String),
];

const OPTIONAL: [(&str, Type); 10] = [
    ("irreversible", Type::Bool),
    ("short", Type::String),
    ("keys", Type::String),
    ("input_schema", Type::Object),
    ("output_schema", Type::Object),
    ("arguments", Type::Array),
    ("long", Type::Bool),
    ("run", Type::Object),
    ("mcp", Type::Bool),
    ("origin", Type::String),
];

fn catalog_problem(value: &Value) -> Option<Problem> {
    let Some(catalog) = value.as_object() else {
        return Some(Problem::NotObject);
    };
    for (name, kind) in [
        ("contract", Type::String),
        ("revision", Type::String),
        ("commands", Type::Array),
    ] {
        match catalog.get(name) {
            None => return Some(Problem::MissingField),
            Some(field) if !has(field, kind) => return Some(Problem::WrongType),
            Some(_) => {}
        }
    }
    if catalog["contract"] != CONTRACT {
        return Some(Problem::UnknownContract);
    }
    if !text_ok(&catalog["revision"], 64) {
        return Some(Problem::BadRevision);
    }
    let commands = catalog["commands"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if commands.len() > MAX_COMMANDS {
        return Some(Problem::TooMany);
    }
    let mut seen = BTreeSet::new();
    for command in commands {
        if let Some(problem) = command_problem(command, &seen) {
            return Some(problem);
        }
        seen.insert(str_of(command, "id"));
    }
    let names: Vec<String> = commands
        .iter()
        .filter(|c| c.get("mcp") == Some(&Value::Bool(true)))
        .map(|c| tool_name(str_of(c, "id")))
        .collect();
    if names.len() != names.iter().collect::<BTreeSet<_>>().len() {
        return Some(Problem::NameCollision);
    }
    None
}

fn str_of<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn command_problem(value: &Value, seen: &BTreeSet<&str>) -> Option<Problem> {
    let Some(command) = value.as_object() else {
        return Some(Problem::WrongType);
    };
    for (name, kind) in REQUIRED {
        match command.get(name) {
            None => return Some(Problem::MissingField),
            Some(field) if !has(field, kind) => return Some(Problem::WrongType),
            Some(_) => {}
        }
    }
    if OPTIONAL
        .iter()
        .any(|(name, kind)| command.get(*name).is_some_and(|field| !has(field, *kind)))
    {
        return Some(Problem::WrongType);
    }
    let id = str_of(value, "id");
    if id.chars().count() > 64 || !id_ok(id) {
        return Some(Problem::BadId);
    }
    if seen.contains(id) {
        return Some(Problem::DuplicateId);
    }
    if !text_ok(&command["title"], 120) {
        return Some(Problem::BadTitle);
    }
    if !text_ok(&command["group"], 64) {
        return Some(Problem::BadGroup);
    }
    let kind = str_of(value, "kind");
    if !Kind::ALL.iter().any(|k| k.as_str() == kind) {
        return Some(Problem::BadKind);
    }
    let level = str_of(value, "level");
    if !Level::ALL.iter().any(|l| l.as_str() == level) {
        return Some(Problem::BadLevel);
    }
    if command
        .get("short")
        .is_some_and(|short| !text_ok(short, 24))
    {
        return Some(Problem::BadShort);
    }
    for name in ["input_schema", "output_schema"] {
        if command
            .get(name)
            .is_some_and(|schema| schema.get("type") != Some(&Value::from("object")))
        {
            return Some(Problem::BadSchema);
        }
    }
    if command.get("arguments").is_some_and(|a| !arguments_ok(a)) {
        return Some(Problem::BadArguments);
    }
    if let Some(run) = command.get("run")
        && !run
            .get("method")
            .and_then(Value::as_str)
            .is_some_and(method_ok)
    {
        return Some(Problem::BadRun);
    }
    if let Some(origin) = command.get("origin").and_then(Value::as_str)
        && origin != "app"
        && !origin.strip_prefix("extension:").is_some_and(extension_ok)
    {
        return Some(Problem::BadOrigin);
    }
    let runs = command.contains_key("run");
    let mcp = is_true(command, "mcp");
    if kind == Kind::Gesture.as_str() && (runs || mcp) {
        return Some(Problem::GestureRuns);
    }
    if mcp && !runs {
        return Some(Problem::McpWithoutRun);
    }
    if is_true(command, "irreversible") && level != Level::Act.as_str() {
        return Some(Problem::IrreversibleNotAct);
    }
    None
}

fn is_true(command: &Map<String, Value>, name: &str) -> bool {
    command.get(name) == Some(&Value::Bool(true))
}

/// 1 to `longest` code points, none of them a C0 or C1 control or DEL.
fn text_ok(value: &Value, longest: usize) -> bool {
    value.as_str().is_some_and(|text| {
        (1..=longest).contains(&text.chars().count())
            && !text
                .chars()
                .any(|c| (c as u32) < 0x20 || (0x7f..0xa0).contains(&(c as u32)))
    })
}

/// `[a-z][a-z0-9_]*`
fn word_ok(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// `[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+`
fn id_ok(id: &str) -> bool {
    id.split('.').count() >= 2 && id.split('.').all(word_ok)
}

/// `[a-z][a-z0-9_]{0,63}`
fn method_ok(method: &str) -> bool {
    method.len() <= 64 && word_ok(method)
}

/// `[a-z0-9][a-z0-9.-]{0,63}`, after `extension:`.
fn extension_ok(rest: &str) -> bool {
    let mut chars = rest.chars();
    rest.len() <= 64
        && chars
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

fn arguments_ok(value: &Value) -> bool {
    value.as_array().is_some_and(|list| {
        list.len() <= 128
            && list.iter().all(|argument| {
                argument
                    .get("value")
                    .and_then(Value::as_str)
                    .is_some_and(|v| !v.is_empty())
                    && argument.get("title").is_some_and(|t| text_ok(t, 120))
            })
    })
}
