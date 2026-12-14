//! nu9ve-sealed-v1 in Rust against data/sealed-examples-v1.json, written by the Python reference: every valid object
//! opens to its contents and seals back to the same bytes; every invalid one fails with its problem.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nu9ve_sealed::{Header, object_id, open, open_stream, seal, seal_stream};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

fn examples() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/sealed-examples-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn bytes(v: &Value) -> Vec<u8> {
    URL_SAFE_NO_PAD.decode(v.as_str().unwrap()).unwrap()
}

fn keys(examples: &Value) -> HashMap<(String, u64), [u8; 32]> {
    examples["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| {
            let key: [u8; 32] = bytes(&k["key"]).try_into().unwrap();
            (
                (
                    k["keyring"].as_str().unwrap().to_owned(),
                    k["epoch"].as_u64().unwrap(),
                ),
                key,
            )
        })
        .collect()
}

#[test]
fn valid_objects_open_and_seal_back_to_the_same_bytes() {
    let examples = examples();
    let keys = keys(&examples);
    let lookup = |keyring: &str, epoch: u64| keys.get(&(keyring.to_owned(), epoch)).copied();
    for case in examples["valid"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let sealed = bytes(&case["sealed"]);
        let plain = bytes(&case["plaintext"]);
        let (header, back) = open(&sealed, lookup).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(back, plain, "{name}");
        assert_eq!(header.epoch, case["epoch"].as_u64().unwrap(), "{name}");
        assert_eq!(object_id(&sealed), case["object_id"], "{name}");

        let salt: [u8; 32] = bytes(&case["salt"]).try_into().unwrap();
        let again = Header::with(
            &header.keyring,
            header.epoch,
            case["chunk"].as_u64().unwrap() as u32,
            salt,
        )
        .unwrap();
        assert_eq!(again, header, "{name}");
        let mut out = Vec::new();
        seal_stream(
            &lookup(&header.keyring, header.epoch).unwrap(),
            &again,
            plain.as_slice(),
            &mut out,
        )
        .unwrap();
        assert_eq!(out, sealed, "{name}: sealing gives other bytes");
    }
}

#[test]
fn invalid_objects_fail_with_their_problem() {
    let examples = examples();
    let keys = keys(&examples);
    let lookup = |keyring: &str, epoch: u64| keys.get(&(keyring.to_owned(), epoch)).copied();
    for case in examples["invalid"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        match open(&bytes(&case["sealed"]), lookup) {
            Ok(_) => panic!("{name}: opened"),
            Err(e) => assert_eq!(e.code(), case["problem"], "{name}"),
        }
    }
}

/// A reader that hands out one byte at a time: the opener must not depend on how reads are cut.
struct Drip<'a>(&'a [u8]);

impl Read for Drip<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.is_empty() || buf.is_empty() {
            return Ok(0);
        }
        buf[0] = self.0[0];
        self.0 = &self.0[1..];
        Ok(1)
    }
}

#[test]
fn streams_with_any_read_size_and_large_contents() {
    let key = [9u8; 32];
    let plain: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let sealed = seal(&key, "keyring", 4, &plain).unwrap();
    let lookup = |k: &str, e: u64| (k == "keyring" && e == 4).then_some(key);
    let mut out = Vec::new();
    let header = open_stream(Drip(&sealed), &mut out, lookup).unwrap();
    assert_eq!((header.chunk, out.len()), (65536, plain.len()));
    assert_eq!(out, plain);
    // Two seals of the same contents are different objects.
    assert_ne!(
        object_id(&seal(&key, "keyring", 4, &plain).unwrap()),
        object_id(&sealed)
    );
}

#[test]
fn headers_out_of_their_form_are_refused() {
    let salt = [1u8; 32];
    for (keyring, epoch, chunk) in [
        ("", 1, 65536),
        ("a/b", 1, 65536),
        ("k", 0, 65536),
        ("k", 1 << 53, 65536),
        ("k", 1, 1000),
    ] {
        assert_eq!(
            Header::with(keyring, epoch, chunk, salt)
                .unwrap_err()
                .code(),
            "bad_header"
        );
    }
    assert!(seal(&[0; 32], "a b", 1, b"x").is_err());
}
