//! nu9ve-brand-v1 against data/brand-examples-v1.json, the cases any other implementation must also pass.

use nu9ve_brand::{Dna, resolve};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

fn examples() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/brand-examples-v1.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn library(case: &Value) -> Vec<Dna> {
    serde_json::from_value(case["library"].clone()).unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    serde_json::from_value(v.clone()).unwrap()
}

#[test]
fn validate_cases() {
    for case in examples()["validate"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let dna: Dna = serde_json::from_value(case["dna"].clone()).unwrap();
        let got: BTreeSet<&str> = dna.validate().iter().map(|i| i.code).collect();
        let want: BTreeSet<String> = strings(&case["codes"]).into_iter().collect();
        let got: BTreeSet<String> = got.into_iter().map(String::from).collect();
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn resolve_cases() {
    for case in examples()["resolve"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let r = resolve(case["id"].as_str().unwrap(), &library(case)).unwrap();
        assert_eq!(r.chain, strings(&case["chain"]), "{name}: chain");
        assert_eq!(r.partners, strings(&case["partners"]), "{name}: partners");
        let codes: Vec<&str> = r.issues.iter().map(|i| i.code).collect();
        assert_eq!(codes, strings(&case["codes"]), "{name}: codes");
        for (id, value) in case["colors"].as_object().unwrap() {
            assert_eq!(
                r.dna.colors.get(id).map(|c| c.value.as_str()),
                value.as_str(),
                "{name}: color {id}"
            );
        }
        let rules = serde_json::to_value(&r.dna.rules).unwrap();
        for (id, want) in case["rules"].as_object().unwrap() {
            let got = rules
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == id.as_str())
                .unwrap_or_else(|| panic!("{name}: no rule {id}"));
            for (field, value) in want.as_object().unwrap() {
                let same = match (got[field].as_f64(), value.as_f64()) {
                    (Some(g), Some(w)) => (g - w).abs() < 1e-12,
                    _ => &got[field] == value,
                };
                assert!(same, "{name}: rule {id} {field}: {} vs {value}", got[field]);
            }
        }
        let valid = r.dna.validate().is_empty();
        assert_eq!(
            valid,
            case["resolved_valid"].as_bool().unwrap(),
            "{name}: {:?}",
            r.dna.validate()
        );
        assert_eq!(r.dna.id, case["id"].as_str().unwrap());
        assert!(r.dna.extends.is_none(), "{name}: resolved keeps no extends");
    }
}

#[test]
fn error_cases() {
    for case in examples()["error"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let err = resolve(case["id"].as_str().unwrap(), &library(case)).unwrap_err();
        assert_eq!(err.code, case["code"].as_str().unwrap(), "{name}");
    }
}
