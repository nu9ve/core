//! nu9ve-py against data/py-vectors-v1.json, written by CPython 3.14 (scripts/py-vectors.py).
use nu9ve_py::json::{Style, dumps, py_eq, truthy};
use nu9ve_py::num::{self, Literal, Num};
use nu9ve_py::random::Random;
use nu9ve_py::{math, paths, repr, text};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../../data/py-vectors-v1.json")).unwrap()
}

fn float(hex: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(hex.as_str().unwrap(), 16).unwrap())
}

fn hex(value: f64) -> String {
    format!("{:016x}", value.to_bits())
}

fn cases<'a>(v: &'a Value, path: &[&str]) -> &'a Vec<Value> {
    let mut node = v;
    for key in path {
        node = &node[*key];
    }
    node.as_array().unwrap()
}

fn str_of(v: &Value) -> &str {
    v.as_str().unwrap()
}

fn number(v: &Value) -> Num {
    match v.get("int") {
        Some(int) => Num::Int(int.as_i64().unwrap()),
        None => Num::Float(float(&v["float"])),
    }
}

fn same(a: Num, b: Num) -> bool {
    match (a, b) {
        (Num::Int(x), Num::Int(y)) => x == y,
        (Num::Float(x), Num::Float(y)) => x.to_bits() == y.to_bits(),
        _ => false,
    }
}

#[test]
fn floats() {
    let v = vectors();
    for case in cases(&v, &["float", "repr"]) {
        assert_eq!(
            repr::float_repr(float(&case["bits"])).unwrap(),
            str_of(&case["repr"]),
            "{case}"
        );
        // The JSON number of a float is that same float.
        let number = nu9ve_py::json::float_value(float(&case["bits"])).unwrap();
        assert_eq!(
            hex(number.as_f64().unwrap()),
            str_of(&case["bits"]),
            "{case}"
        );
    }
    for case in cases(&v, &["float", "format_g"]) {
        assert_eq!(
            repr::format_g(float(&case["bits"])).unwrap(),
            str_of(&case["text"]),
            "{case}"
        );
    }
    for case in cases(&v, &["float", "round_to"]) {
        let digits = case["digits"].as_u64().unwrap() as usize;
        let got = repr::round_to(float(&case["bits"]), digits).unwrap();
        assert_eq!(hex(got), str_of(&case["result"]), "{case}");
    }
    for case in cases(&v, &["float", "round_int"]) {
        assert_eq!(
            repr::round_int(float(&case["bits"])),
            case["result"].as_i64(),
            "{case}"
        );
    }
    for case in cases(&v, &["float", "parse_float"]) {
        let got = repr::parse_float(str_of(&case["text"]));
        if case["refused"] == true {
            assert_eq!(got, None, "{case}");
        } else {
            assert_eq!(hex(got.unwrap()), str_of(&case["bits"]), "{case}");
        }
    }
}

#[test]
fn strings() {
    let v = vectors();
    for case in cases(&v, &["text", "repr"]) {
        let got = repr::repr_str(str_of(&case["text"]));
        if case["refused"] == true {
            assert_eq!(got, None, "{case}");
        } else {
            assert_eq!(got.as_deref(), Some(str_of(&case["repr"])), "{case}");
        }
    }
    for case in cases(&v, &["text", "strip"]) {
        assert_eq!(
            text::strip(str_of(&case["text"])),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["text", "collapse"]) {
        assert_eq!(
            text::collapse_spaces(str_of(&case["text"])),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["text", "lower"]) {
        assert_eq!(
            text::lower(str_of(&case["text"])),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["text", "casefold"]) {
        // Every vector text is assigned in Unicode 15.0, so none is refused.
        assert_eq!(
            text::casefold(str_of(&case["text"])).unwrap(),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["text", "title"]) {
        assert_eq!(
            text::title(str_of(&case["text"])).unwrap(),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["text", "splitlines"]) {
        let want: Vec<&str> = case["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(str_of)
            .collect();
        assert_eq!(text::splitlines(str_of(&case["text"])), want, "{case}");
    }
}

#[test]
fn json_values() {
    let v = vectors();
    let mut run = 0;
    for case in cases(&v, &["json", "dumps"]) {
        if case["needs_order"] == true && !cfg!(feature = "preserve_order") {
            continue;
        }
        let style = &case["style"];
        let style = Style {
            indent: style["indent"].as_u64().map(|width| width as usize),
            sort_keys: style["sort_keys"] == true,
            ensure_ascii: style["ensure_ascii"] == true,
            compact: style["compact"] == true,
        };
        let value: Value = serde_json::from_str(str_of(&case["value"])).unwrap();
        assert_eq!(
            dumps(&value, style).unwrap(),
            str_of(&case["text"]),
            "{case}"
        );
        run += 1;
    }
    assert!(run >= 80, "{run}");
    for case in cases(&v, &["json", "eq"]) {
        let a: Value = serde_json::from_str(str_of(&case["a"])).unwrap();
        let b: Value = serde_json::from_str(str_of(&case["b"])).unwrap();
        match py_eq(&a, &b) {
            Some(got) => assert_eq!(Value::Bool(got), case["result"], "{case}"),
            // Rust may decline only for integers past 2**53, which the vectors compare as text.
            None => panic!("declined {case}"),
        }
    }
    for case in cases(&v, &["json", "truthy"]) {
        let value: Value = serde_json::from_str(str_of(&case["value"])).unwrap();
        assert_eq!(Value::Bool(truthy(&value)), case["result"], "{case}");
    }
}

#[test]
fn numbers() {
    let v = vectors();
    for case in cases(&v, &["num", "sum"]) {
        let items: Vec<Num> = case["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(number)
            .collect();
        let got = num::sum(items).unwrap();
        assert!(same(got, number(&case["result"])), "{case} got {got:?}");
    }
    for case in cases(&v, &["num", "extremes"]) {
        let items: Vec<Num> = case["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(number)
            .collect();
        assert!(
            same(num::max(&items).unwrap(), number(&case["max"])),
            "{case}"
        );
        assert!(
            same(num::min(&items).unwrap(), number(&case["min"])),
            "{case}"
        );
    }
    for case in cases(&v, &["num", "floordiv"]) {
        let got = number(&case["a"])
            .checked_floordiv(number(&case["b"]))
            .unwrap();
        assert!(same(got, number(&case["result"])), "{case} got {got:?}");
    }
    for case in cases(&v, &["num", "int_literal"]) {
        let want = match str_of(&case["result"]) {
            "invalid" => Literal::Invalid,
            "unsupported" => Literal::Unsupported,
            value => Literal::Int(value.parse().unwrap()),
        };
        assert_eq!(num::int_literal(str_of(&case["text"])), want, "{case}");
    }
}

#[test]
fn pathlib() {
    let v = vectors();
    for case in cases(&v, &["paths", "normalize"]) {
        assert_eq!(
            paths::normalize(str_of(&case["text"])),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["paths", "name"]) {
        assert_eq!(
            paths::name(&paths::normalize(str_of(&case["text"]))),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["paths", "parent"]) {
        assert_eq!(
            paths::parent(str_of(&case["text"])),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["paths", "join"]) {
        assert_eq!(
            paths::join(str_of(&case["base"]), str_of(&case["child"])),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["paths", "with_suffix"]) {
        let got = paths::with_suffix(str_of(&case["text"]), str_of(&case["suffix"]));
        assert_eq!(got.as_deref(), case["result"].as_str(), "{case}");
    }
}

#[test]
fn random_streams() {
    let v = vectors();
    for case in v["random"].as_array().unwrap() {
        let seed = &case["seed"];
        let fresh = || match seed.as_u64() {
            Some(n) => Random::from_u64(n),
            None => Random::from_text(seed.as_str().unwrap()),
        };
        let mut r = fresh();
        for draw in case["random"].as_array().unwrap() {
            assert_eq!(hex(r.random()), str_of(draw), "{seed}");
        }
        let mut r = fresh();
        for (n, want) in [1, 2, 3, 10, 1000, 1 << 31]
            .into_iter()
            .zip(case["randbelow"].as_array().unwrap())
        {
            assert_eq!(
                u64::from(r.randbelow(n)),
                want.as_u64().unwrap(),
                "{seed} {n}"
            );
        }
        let mut r = fresh();
        let mut items: Vec<u64> = (0..10).collect();
        r.shuffle(&mut items);
        let want: Vec<u64> = case["shuffle"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap())
            .collect();
        assert_eq!(items, want, "{seed}");
        let mut r = fresh();
        let letters: Vec<char> = "abcdefgh".chars().collect();
        for want in case["choice"].as_array().unwrap() {
            assert_eq!(
                r.choice(&letters).unwrap().to_string(),
                str_of(want),
                "{seed}"
            );
        }
        let mut r = fresh();
        let population: Vec<u64> = (0..21).collect();
        let want: Vec<u64> = case["sample"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap())
            .collect();
        assert_eq!(r.sample(&population, 5).unwrap(), want, "{seed}");
        let mut r = fresh();
        assert_eq!(
            hex(r.uniform(-3.0, 7.0)),
            str_of(&case["uniform"]),
            "{seed}"
        );
    }
}

#[test]
fn math_functions() {
    let v = vectors();
    for case in cases(&v, &["math", "hypot"]) {
        let got = math::hypot(&[float(&case["x"]), float(&case["y"])]);
        assert_eq!(hex(got), str_of(&case["result"]), "{case}");
    }
    for case in cases(&v, &["math", "hypot_n"]) {
        let values: Vec<f64> = case["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(float)
            .collect();
        assert_eq!(hex(math::hypot(&values)), str_of(&case["result"]), "{case}");
    }
    for case in cases(&v, &["math", "pow"]) {
        assert_eq!(
            hex(math::pow(float(&case["x"]), float(&case["y"]))),
            str_of(&case["result"]),
            "{case}"
        );
    }
    for case in cases(&v, &["math", "sha1"]) {
        let words = math::sha1_words(str_of(&case["text"]).as_bytes());
        let got: String = words.iter().map(|w| format!("{w:08x}")).collect();
        assert_eq!(got, str_of(&case["hex"]), "{case}");
    }
}
