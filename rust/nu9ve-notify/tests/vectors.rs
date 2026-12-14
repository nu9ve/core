//! data/notify-vectors-v1.json, the same file the Swift tests of Nu9veNotify run.
use nu9ve_notify::{Fault, Gate, Limits, Permission, Plan, Queue, clean};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};

fn vectors() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/notify-vectors-v1.json"
    );
    let text = std::fs::read_to_string(path).expect("data/notify-vectors-v1.json");
    serde_json::from_str(&text).unwrap()
}
fn seconds(value: &Value) -> Duration {
    Duration::from_secs(value.as_u64().unwrap())
}
fn at(step: &Value) -> SystemTime {
    SystemTime::UNIX_EPOCH + step.get("t").map(seconds).unwrap_or_default()
}
fn limits(defaults: &Value, case: &Value) -> Limits {
    let pick = |key: &str| {
        case.get("limits")
            .and_then(|l| l.get(key))
            .unwrap_or(&defaults[key])
    };
    Limits {
        per_window: pick("per_window").as_u64().unwrap() as usize,
        window: seconds(pick("window_s")),
        expiry: seconds(pick("expiry_s")),
        retries: pick("retries_s")
            .as_array()
            .unwrap()
            .iter()
            .map(seconds)
            .collect(),
        history: pick("history").as_u64().unwrap() as usize,
    }
}
fn text(value: &Value) -> Option<&str> {
    value.as_str()
}

#[test]
fn the_defaults_are_the_contracts() {
    let v = vectors();
    assert_eq!(limits(&v["defaults"], &json!({})), Limits::default());
}

#[test]
fn queue() {
    let v = vectors();
    for case in v["queue"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let mut q = Queue::new(limits(&v["defaults"], case));
        for (i, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let now = at(step);
            let place = format!("{name}, step {i}");
            match step["op"].as_str().unwrap() {
                "offer" => {
                    let plan = Plan::new(
                        step["id"].as_str().unwrap(),
                        step["title"].as_str().unwrap(),
                        "b",
                        true,
                    );
                    let kind = text(&step["kind"]);
                    let offered = match step.get("gate") {
                        Some(g) => q.offer(
                            plan,
                            kind,
                            Gate {
                                enabled: g["enabled"].as_bool().unwrap(),
                                wanted: g["wanted"].as_bool().unwrap(),
                                frontmost: g["frontmost"].as_bool().unwrap(),
                            },
                            now,
                        ),
                        None => q.enqueue(plan, kind, now),
                    };
                    assert_eq!(
                        serde_json::to_value(offered).unwrap(),
                        step["expect"],
                        "{place}"
                    );
                }
                "due" => {
                    let got = q.due(now).map(|p| json!({"id": p.id, "title": p.title}));
                    assert_eq!(got.unwrap_or(Value::Null), step["expect"], "{place}");
                }
                "finish" => {
                    let result = match &step["fault"] {
                        Value::Null => Ok(()),
                        f => Err(Fault {
                            code: f["code"].as_str().unwrap().into(),
                            retryable: f["retryable"].as_bool().unwrap(),
                        }),
                    };
                    q.finish(step["id"].as_str().unwrap(), result, now);
                }
                "withhold" => q.withhold(
                    step["id"].as_str().unwrap(),
                    step["reason"].as_str().unwrap(),
                ),
                "withhold_waiting" => q.withhold_waiting(step["reason"].as_str().unwrap()),
                "next_due" => {
                    let got = q
                        .next_due()
                        .map(|t| t.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs());
                    assert_eq!(
                        got.map(Value::from).unwrap_or(Value::Null),
                        step["expect"],
                        "{place}"
                    );
                }
                "withheld_in_window" => {
                    let got = q.withheld_in_window(now, step["reason"].as_str().unwrap());
                    assert_eq!(Value::from(got), step["expect"], "{place}");
                }
                "state" => {
                    let got: Vec<Value> = q
                        .deliveries()
                        .map(|d| serde_json::to_value(d).unwrap())
                        .collect();
                    assert_eq!(Value::from(got), step["expect"], "{place}");
                }
                other => panic!("{place}: unknown op {other}"),
            }
        }
    }
}

#[test]
fn clean_observed_text() {
    let v = vectors();
    for case in v["clean"].as_array().unwrap() {
        let got = clean(
            case["text"].as_str().unwrap(),
            case["limit"].as_u64().unwrap() as usize,
        );
        assert_eq!(got, case["expect"].as_str().unwrap(), "{case}");
    }
}

#[test]
fn plan() {
    let v = vectors();
    for case in v["plan"].as_array().unwrap() {
        let p = &case["plan"];
        let plan = Plan {
            version: p["version"].as_u64().unwrap() as u32,
            id: p["id"].as_str().unwrap().into(),
            title: p["title"].as_str().unwrap().into(),
            body: p["body"].as_str().unwrap().into(),
            sound: p["sound"].as_bool().unwrap(),
        };
        let got = plan.check().err().map(|f| {
            assert!(!f.retryable, "{}", case["name"]);
            f.code
        });
        assert_eq!(got.as_deref(), text(&case["expect"]), "{}", case["name"]);
    }
}

#[test]
fn permission() {
    let v = vectors();
    for case in v["permission"].as_array().unwrap() {
        let permission = match case["permission"].as_str().unwrap() {
            "granted" => Permission::Granted,
            "denied" => Permission::Denied,
            "not_determined" => Permission::NotDetermined,
            "unavailable" => Permission::Unavailable,
            other => panic!("unknown permission {other}"),
        };
        assert_eq!(
            serde_json::to_value(permission).unwrap(),
            case["permission"]
        );
        assert_eq!(permission.withhold_reason(), text(&case["expect"]));
    }
}
