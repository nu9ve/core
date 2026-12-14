//! nu9ve-words-v1 in Rust against data/words-examples-v1.json, written by the Python reference.

use nu9ve_words::{LIST, LIST_SHA256, Problem, fingerprint_words, from_words, to_words};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

fn examples() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/words-examples-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn strings(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect()
}

#[test]
fn the_list_is_the_one_of_the_contract() {
    assert_eq!(hex(&Sha256::digest(LIST.as_bytes())), LIST_SHA256);
    assert_eq!(examples()["list_sha256"], LIST_SHA256);
}

#[test]
fn keys_become_their_words_and_back() {
    for key in examples()["keys"].as_array().unwrap() {
        let data = unhex(key["hex"].as_str().unwrap());
        let words = strings(&key["words"]);
        assert_eq!(to_words(&data).unwrap(), words);
        assert_eq!(from_words(&words.join(" ")).unwrap(), data);
    }
    assert!(to_words(&[0; 31]).is_none());
}

#[test]
fn what_a_person_writes_reads_as_the_key() {
    for case in examples()["readable"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let got =
            from_words(case["text"].as_str().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(hex(&got), case["hex"], "{name}");
    }
}

#[test]
fn what_is_not_a_key_says_why() {
    for case in examples()["unreadable"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let problem = from_words(case["text"].as_str().unwrap()).unwrap_err();
        assert_eq!(problem.code(), case["problem"], "{name}");
        if let Some(position) = case.get("position") {
            assert_eq!(
                problem,
                Problem::UnknownWord(position.as_u64().unwrap() as usize),
                "{name}"
            );
        }
    }
}

#[test]
fn fingerprints_are_six_words() {
    for case in examples()["fingerprints"].as_array().unwrap() {
        let data = unhex(case["hex"].as_str().unwrap());
        assert_eq!(fingerprint_words(&data).to_vec(), strings(&case["words"]));
    }
}
