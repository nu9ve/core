//! nu9ve-settings-v1 against data/settings-examples-v1.json, case by case, and the writer on a real folder.

use nu9ve_settings::{
    CATALOG, Entries, Kind, Layer, WriteError, directory_for, keys_under, layer, layer_file,
    layer_files, read_layer, read_layers, resolve, split_key, write,
};
use serde_json::{Map, Value, json};

fn examples() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/settings-examples-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn cases<'a>(root: &'a Value, key: &str) -> &'a Vec<Value> {
    root[key].as_array().unwrap()
}

#[test]
fn the_catalog_is_the_one_of_the_examples() {
    let root = examples();
    let mut got = Map::new();
    for spec in &CATALOG {
        let mut entry = match spec.kind {
            Kind::Language => json!({"type": "language"}),
            Kind::Text { max } => json!({"type": "string", "max": max}),
        };
        if let Some(default) = spec.default {
            entry["default"] = json!(default);
        }
        got.insert(spec.key.into(), entry);
    }
    assert_eq!(Value::Object(got), root["catalog"]);
}

#[test]
fn folders_follow_the_examples_on_both_systems() {
    let root = examples();
    for case in cases(&root, "folders") {
        let env = case["env"].as_object().unwrap();
        let lookup = |k: &str| env.get(k).and_then(Value::as_str).map(str::to_owned);
        let dir = directory_for(
            case["platform"] == "windows",
            &lookup,
            case["qa_root"].as_str(),
        );
        assert_eq!(
            dir.map(|d| d.to_string_lossy().into_owned()).as_deref(),
            case["dir"].as_str(),
            "{case}"
        );
    }
}

#[test]
fn layer_files_follow_the_examples() {
    let root = examples();
    for case in cases(&root, "files") {
        let got: Vec<Value> =
            layer_files(case["app"].as_str().unwrap(), case["profile_id"].as_str())
                .into_iter()
                .map(|(l, p)| json!({"layer": l.as_str(), "path": p}))
                .collect();
        assert_eq!(Value::Array(got), case["files"], "{case}");
    }
    assert_eq!(layer_file(Layer::Profile, "example-app", None), None);
    assert_eq!(layer_file(Layer::Clip, "example-app", Some("e64")), None);
}

#[test]
fn keys_split_as_the_examples_say() {
    let root = examples();
    for case in cases(&root, "keys") {
        let key = case["key"].as_str().unwrap();
        let got = split_key(key);
        assert_eq!(got.map(|g| g.0), case["base"].as_str(), "{key}");
        assert_eq!(got.and_then(|g| g.1), case["qualifier"].as_str(), "{key}");
    }
}

#[test]
fn files_read_as_the_examples_say() {
    let root = examples();
    for case in cases(&root, "records") {
        let pad = "x".repeat(case["pad"].as_u64().unwrap() as usize);
        let text = case["text"].as_str().unwrap().replace("@PAD@", &pad);
        let read = read_layer(text.as_bytes());
        let name = &case["name"];
        assert_eq!(read.problem, case["problem"].as_str(), "{name}");
        let entries: Map<String, Value> = read.entries.into_iter().collect();
        assert_eq!(Value::Object(entries), case["entries"], "{name}");
        let problems: Vec<Value> = read
            .problems
            .iter()
            .map(|p| json!({"key": p.key, "problem": p.problem}))
            .collect();
        assert_eq!(Value::Array(problems), case["problems"], "{name}");
    }
}

fn layers_of(case: &Value) -> Vec<(Layer, Entries)> {
    case["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            let name = Layer::parse(l["layer"].as_str().unwrap()).unwrap();
            (name, layer(l["values"].as_object().unwrap()).0)
        })
        .collect()
}

#[test]
fn keys_resolve_as_the_examples_say() {
    let root = examples();
    for case in cases(&root, "resolves") {
        let owned = layers_of(case);
        let layers: Vec<(Layer, &Entries)> = owned.iter().map(|(l, e)| (*l, e)).collect();
        let qualifiers: Vec<&str> = case["qualifiers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| q.as_str().unwrap())
            .collect();
        let got = resolve(&layers, case["key"].as_str().unwrap(), &qualifiers)
            .map(|r| json!({"layer": r.layer.as_str(), "key": r.key, "value": r.value}))
            .unwrap_or(Value::Null);
        assert_eq!(got, case["result"], "{}", case["name"]);
    }
}

#[test]
fn keys_under_a_prefix_as_the_examples_say() {
    let root = examples();
    for case in cases(&root, "prefixes") {
        let owned = layers_of(case);
        let layers: Vec<(Layer, &Entries)> = owned.iter().map(|(l, e)| (*l, e)).collect();
        let got = keys_under(&layers, case["prefix"].as_str().unwrap());
        assert_eq!(json!(got), case["keys"], "{}", case["name"]);
    }
}

fn changes(value: Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

#[test]
fn the_writer_sets_keeps_and_removes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("settings");
    let machine = layer_file(Layer::Machine, "example-app", None).unwrap();
    let profile = layer_file(Layer::Profile, "example-app", Some("e64")).unwrap();
    write(
        &root,
        &machine,
        &changes(json!({"speech.language": "en", "models.asr": "a"})),
    )
    .unwrap();
    write(&root, &profile, &changes(json!({"speech.language": "fr"}))).unwrap();
    write(
        &root,
        &machine,
        &changes(json!({"models.asr": null, "example_app.grid": {"cols": 3}})),
    )
    .unwrap();

    let read = read_layers(&root, "example-app", Some("e64"));
    let names: Vec<&str> = read.iter().map(|(l, _, _)| l.as_str()).collect();
    assert_eq!(names, ["profile_app", "profile", "app", "machine"]);
    let layers: Vec<(Layer, &Entries)> = read.iter().map(|(l, _, r)| (*l, &r.entries)).collect();
    let language = resolve(&layers, "speech.language", &[]).unwrap();
    assert_eq!(
        (language.layer, language.value),
        (Layer::Profile, json!("fr"))
    );
    assert_eq!(resolve(&layers, "models.asr", &[]), None, "null removed it");
    assert_eq!(
        resolve(&layers, "example_app.grid", &[]).unwrap().value,
        json!({"cols": 3})
    );

    // Without the profile, the machine answers.
    let read = read_layers(&root, "example-app", None);
    let layers: Vec<(Layer, &Entries)> = read.iter().map(|(l, _, r)| (*l, &r.entries)).collect();
    assert_eq!(
        resolve(&layers, "speech.language", &[]).unwrap().value,
        json!("en")
    );
}

#[test]
fn the_writer_refuses_bad_entries_and_bad_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(matches!(
        write(
            root,
            "machine.json",
            &changes(json!({"speech.language": "Spanish"}))
        ),
        Err(WriteError::Entry {
            problem: "bad_value",
            ..
        })
    ));
    assert!(matches!(
        write(root, "machine.json", &changes(json!({"Speech": 1}))),
        Err(WriteError::Entry {
            problem: "bad_key",
            ..
        })
    ));
    std::fs::write(root.join("machine.json"), "{ a mano").unwrap();
    assert!(matches!(
        write(root, "machine.json", &changes(json!({"models.asr": "a"}))),
        Err(WriteError::File("not_json"))
    ));
    assert_eq!(
        std::fs::read_to_string(root.join("machine.json")).unwrap(),
        "{ a mano"
    );
    let read = read_layers(root, "example-app", None);
    assert_eq!(read.last().unwrap().2.problem, Some("not_json"));
}

#[test]
fn the_writer_keeps_fields_it_does_not_know() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    std::fs::write(
        root.join("machine.json"),
        r#"{"contract": "nu9ve-settings/1", "note": "a mano", "values": {"z.z": [1]}}"#,
    )
    .unwrap();
    write(root, "machine.json", &changes(json!({"models.llm": "b"}))).unwrap();
    let doc: Value =
        serde_json::from_slice(&std::fs::read(root.join("machine.json")).unwrap()).unwrap();
    assert_eq!(doc["note"], "a mano");
    assert_eq!(doc["values"], json!({"z.z": [1], "models.llm": "b"}));
}

#[cfg(unix)]
#[test]
fn folders_and_files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("settings");
    let rel = layer_file(Layer::ProfileApp, "example-app", Some("e64")).unwrap();
    write(&root, &rel, &changes(json!({"models.asr": "a"}))).unwrap();
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&root), 0o700);
    assert_eq!(mode(&root.join("profiles/e64")), 0o700);
    assert_eq!(mode(&root.join(rel)), 0o600);
    assert_eq!(mode(&root.join("settings.lock")), 0o600);
}
