//! nu9ve-commands-v1 in Rust against data/commands-examples-v1.json, written by the Python reference
//! (scripts/commands-examples.py): the same codes for every invalid catalog and the same faces for every valid one.

use nu9ve_commands::{
    Argument, CONTRACT, Catalog, Command, Kind, Level, MAX_BYTES, Problem, REVISION_LEN, Run,
    problem,
};
use serde_json::{Value, json};

fn examples() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/commands-examples-v1.json"
    );
    let text = std::fs::read_to_string(path).expect("data/commands-examples-v1.json");
    serde_json::from_str(&text).expect("the examples are JSON")
}

fn cases(key: &str) -> Vec<(String, String, Value)> {
    examples()[key]
        .as_array()
        .expect("a list of cases")
        .iter()
        .map(|case| {
            let name = case["name"].as_str().expect("name").to_owned();
            let text = case["text"].as_str().expect("text").to_owned();
            (name, text, case.clone())
        })
        .collect()
}

#[test]
fn valid_catalogs_have_no_problem_and_the_same_faces() {
    let cases = cases("valid");
    assert!(cases.len() >= 3);
    for (name, text, case) in cases {
        assert_eq!(problem(&text), None, "{name}");
        let catalog = Catalog::parse(&text).unwrap_or_else(|p| panic!("{name}: {p}"));
        let faces = serde_json::to_value(catalog.faces()).expect("faces as JSON");
        assert_eq!(faces, case["faces"], "{name}");
    }
}

#[test]
fn invalid_catalogs_name_the_same_problem() {
    let cases = cases("invalid");
    assert!(cases.len() >= 26);
    for (name, text, case) in cases {
        let want = case["problem"].as_str().expect("problem");
        assert_eq!(problem(&text).map(Problem::code), Some(want), "{name}");
        assert_eq!(
            Catalog::parse(text.as_bytes()).err().map(Problem::code),
            Some(want),
            "{name}"
        );
    }
}

#[test]
fn catalogs_go_back_out_as_they_came() {
    for (name, text, _) in cases("valid") {
        let catalog = Catalog::parse(&text).expect("valid");
        let written: Value = serde_json::from_slice(&catalog.encoded()).expect("encoded is JSON");
        // The catalog's own unknown fields are ignored; each command's are kept.
        let mut original: Value = serde_json::from_str(&text).expect("JSON");
        original
            .as_object_mut()
            .expect("an object")
            .retain(|k, _| ["contract", "revision", "commands"].contains(&k.as_str()));
        assert_eq!(written, original, "{name}");
        assert_eq!(catalog.problem(), None, "{name}");
        assert_eq!(Catalog::parse(catalog.encoded()), Ok(catalog), "{name}");
    }
}

#[test]
fn unknown_fields_of_a_command_are_kept() {
    let (_, text, _) = cases("valid")
        .into_iter()
        .find(|(_, text, _)| text.contains("agent_hint"))
        .expect("the case with agent_hint");
    let catalog = Catalog::parse(&text).expect("valid");
    let mut command = catalog.commands[0].clone();
    assert_eq!(
        Value::Object(command.extra.clone()),
        json!({"agent_hint": "x"})
    );
    command.extra.insert("scope".into(), json!("document"));
    let again: Command =
        serde_json::from_value(serde_json::to_value(&command).expect("JSON")).expect("a command");
    assert_eq!(again.extra["scope"], json!("document"));
    assert_eq!(again, command);
}

#[test]
fn an_extra_key_named_by_the_contract_is_not_written() {
    let mut command = Command::new("file.open", "Abrir", "Archivo", Kind::Trigger, Level::Show);
    command.extra.insert("title".into(), json!("Otro"));
    command.extra.insert("scope".into(), json!("global"));
    let written = serde_json::to_string(&command).expect("JSON");
    assert_eq!(written.matches("\"title\"").count(), 1, "{written}");
    let again: Command = serde_json::from_str(&written).expect("a command");
    assert_eq!(again.title, "Abrir");
    assert_eq!(Value::Object(again.extra), json!({"scope": "global"}));
}

/// Written by `Nu9veCommands` in Swift: `CommandCatalog(revision: "1", commands: [odd]).encoded()`.
const SWIFT_ODD: &str = r#"{"commands":[{"a_flag":false,"arguments":[{"title":"Equis","value":"x"}],"group":"Archivo","id":"file.open","input_schema":{"properties":{"n":{"maximum":10,"type":"integer"}},"required":["n"],"type":"object"},"irreversible":true,"keys":"⌥⌘O","kind":"continuous","level":"act","long":true,"mcp":true,"origin":"extension:a.b","run":{"method":"file_open"},"scope":"global","short":"Ab","title":"Abrir a/b \"c\" \\ é ⌘","z":null}],"contract":"nu9ve-commands/1","revision":"1"}"#;

fn play() -> Command {
    Command::new(
        "transport.play",
        "Reproducir",
        "Reproducción",
        Kind::Trigger,
        Level::Edit,
    )
}

fn stop() -> Command {
    Command::new(
        "transport.stop",
        "Parar",
        "Reproducción",
        Kind::Trigger,
        Level::Edit,
    )
}

fn odd() -> Command {
    let mut odd = Command::new(
        "file.open",
        "Abrir a/b \"c\" \\ é ⌘",
        "Archivo",
        Kind::Continuous,
        Level::Act,
    );
    odd.irreversible = Some(true);
    odd.short = Some("Ab".into());
    odd.keys = Some("⌥⌘O".into());
    odd.input_schema = json!({"type": "object", "properties": {"n": {"type": "integer", "maximum": 10}}, "required": ["n"]})
        .as_object()
        .cloned();
    odd.arguments = Some(vec![Argument {
        value: "x".into(),
        title: "Equis".into(),
    }]);
    odd.long = Some(true);
    odd.run = Some(Run::new("file_open"));
    odd.mcp = Some(true);
    odd.origin = Some("extension:a.b".into());
    for (k, v) in [
        ("scope", json!("global")),
        ("z", Value::Null),
        ("a_flag", json!(false)),
    ] {
        odd.extra.insert(k.into(), v);
    }
    odd
}

#[test]
fn encoded_is_the_same_bytes_as_swift() {
    let catalog = Catalog::with_revision("1", vec![odd()]);
    assert_eq!(
        String::from_utf8(catalog.encoded()).expect("UTF-8"),
        SWIFT_ODD
    );
    let mut open = Command::new(
        "file.open",
        "Abrir a/b",
        "Archivo",
        Kind::Trigger,
        Level::Show,
    );
    open.run = Some(Run::new("file_open"));
    open.mcp = Some(true);
    let written = Catalog::with_revision("1", vec![open]).encoded();
    assert_eq!(
        String::from_utf8(written).expect("UTF-8"),
        r#"{"commands":[{"group":"Archivo","id":"file.open","kind":"trigger","level":"show","mcp":true,"run":{"method":"file_open"},"title":"Abrir a/b"}],"contract":"nu9ve-commands/1","revision":"1"}"#
    );
}

#[test]
fn revision_is_the_one_swift_gives() {
    // CommandCatalog.revision(of:) in Swift, for the same commands.
    assert_eq!(Catalog::revision_of(&[play(), stop()]), "3934e5d9992d5d30");
    assert_eq!(Catalog::revision_of(&[odd(), play()]), "edac27757c288502");
    let swift = ["12ab767472e1a6a9", "4f53cda18c2baa0c", "27f7358b4d1b25be"];
    let valid = cases("valid");
    assert_eq!(valid.len(), swift.len());
    for ((name, text, _), want) in valid.iter().zip(swift) {
        let catalog = Catalog::parse(text).expect("valid");
        assert_eq!(Catalog::revision_of(&catalog.commands), want, "{name}");
    }
}

#[test]
fn revision_follows_the_commands() {
    let revision = Catalog::revision_of(&[play(), stop()]);
    assert_eq!(revision.len(), REVISION_LEN);
    assert!(
        revision
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    );
    assert_ne!(revision, Catalog::revision_of(&[stop(), play()]));
    let mut renamed = play();
    renamed.title = "Tocar".into();
    assert_ne!(revision, Catalog::revision_of(&[renamed, stop()]));
    let catalog = Catalog::new(vec![play(), stop()]);
    assert_eq!(catalog.revision, revision);
    assert_eq!(catalog.contract, CONTRACT);
    assert_eq!(catalog.problem(), None);
}

#[test]
fn types_are_strict() {
    let catalog = |command: &str| {
        format!(r#"{{"contract":"nu9ve-commands/1","revision":"1","commands":[{command}]}}"#)
    };
    let base = r#""id":"a.b","group":"G","kind":"trigger","level":"act""#;
    let titled = format!(r#"{base},"title":"T""#);
    let check = |command: String| problem(catalog(&command));
    assert_eq!(
        check(format!(r#"{{{titled},"run":{{"method":"m"}},"mcp":1}}"#)),
        Some(Problem::WrongType)
    );
    assert_eq!(
        check(format!(r#"{{{titled},"irreversible":"true"}}"#)),
        Some(Problem::WrongType)
    );
    assert_eq!(
        check(format!(r#"{{{base},"title":"a\u0007b"}}"#)),
        Some(Problem::BadTitle)
    );
    assert_eq!(
        check(format!(r#"{{{base},"title":"a\u0085b"}}"#)),
        Some(Problem::BadTitle)
    );
    assert_eq!(
        check(format!(r#"{{{titled},"origin":"extension:a.b-c"}}"#)),
        None
    );
    assert_eq!(
        check(format!(r#"{{{titled},"origin":"extension:"}}"#)),
        Some(Problem::BadOrigin)
    );
    let long = "m".repeat(65);
    assert_eq!(
        check(format!(r#"{{{titled},"run":{{"method":"{long}"}}}}"#)),
        Some(Problem::BadRun)
    );
    assert_eq!(
        check(format!(
            r#"{{{titled},"run":{{"method":"{}"}}}}"#,
            &long[1..]
        )),
        None
    );
    // Code points, not bytes: a title of 120 accented letters is still valid.
    assert_eq!(
        check(format!(r#"{{{base},"title":"{}"}}"#, "é".repeat(120))),
        None
    );
    assert_eq!(problem([0xFF, 0xFE]), Some(Problem::NotJson));
    assert_eq!(problem(" ".repeat(MAX_BYTES + 1)), Some(Problem::TooLarge));
    assert_eq!(
        problem(r#"{"contract":"nu9ve-commands/1","revision":"1","commands":[],"x":Infinity}"#),
        Some(Problem::NotJson)
    );
}

#[test]
fn codes_name_their_problem() {
    for p in Problem::ALL {
        assert_eq!(Problem::from_code(p.code()), Some(p));
    }
    assert_eq!(Problem::from_code("nope"), None);
    assert_eq!(
        Problem::BadId.to_string(),
        "invalid command catalog: bad_id"
    );
}
