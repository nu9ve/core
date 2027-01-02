//! nu9ve-updates-v1 against `data/updates-examples-v1.json`, and what the checker does around it, with the cases of
//! Swift and C#.

use nu9ve_updates::*;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;

fn examples() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/updates-examples-v1.json"
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn feed(case: &Value) -> GitHubFeed {
    let text = |key: &str| case["machine"][key].as_str().unwrap().to_owned();
    let machine = Machine {
        platform: text("platform"),
        arch: text("arch"),
        system: text("system"),
    };
    GitHubFeed::new("owner", "app", "demo", machine)
}

fn release(version: &str, day: &str) -> AvailableRelease {
    AvailableRelease {
        version: version.into(),
        build_date: day.into(),
    }
}

fn expected(case: &Value) -> Answer {
    if case["readable"] == false {
        return Answer::Failed;
    }
    Answer::Newest(
        case["newest"]
            .as_str()
            .map(|v| release(v, case["build_date"].as_str().unwrap())),
    )
}

#[test]
fn versions_compare_as_the_examples_say() {
    for case in examples()["versions"].as_array().unwrap() {
        let read = |key: &str| ReleaseVersion::parse(case[key].as_str().unwrap());
        let order = read("a").zip(read("b")).map(|(a, b)| a.cmp(&b) as i64);
        assert_eq!(order, case["order"].as_i64(), "{case}");
    }
}

#[test]
fn github_gives_the_release_the_examples_say() {
    for case in examples()["github"].as_array().unwrap() {
        let mut asked = Vec::new();
        let answer = feed(case).newest(case["reply"].to_string().as_bytes(), |path| {
            asked.push(path.to_owned());
            case["manifests"][path]
                .as_str()
                .map(|text| text.as_bytes().to_vec())
        });
        assert_eq!(answer, expected(case), "{}", case["name"]);
        assert_eq!(serde_json::json!(asked), case["asked"], "{}", case["name"]);
    }
    let big = vec![b' '; MAX_LIST_BYTES + 1];
    assert_eq!(
        feed(&examples()["github"][0]).newest(&big, |_| None),
        Answer::Failed
    );
}

#[test]
fn the_notice_appears_when_the_examples_say() {
    for case in examples()["notices"].as_array().unwrap() {
        let state = State {
            found: case["state"]["found"]
                .as_str()
                .map(|v| release(v, "2027-01-10")),
            skipped: case["state"]["skipped"].as_str().map(str::to_owned),
            later_until: case["state"]["later_until"].as_f64(),
            ..State::default()
        };
        let notice = state.notice(
            case["installed"].as_str().unwrap(),
            case["now"].as_f64().unwrap(),
        );
        assert_eq!(
            notice.map(|r| r.version.as_str()),
            case["notice"].as_str(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn one_redirection_is_followed() {
    let all = examples();
    let case = &all["github"][0];
    let path = case["asked"][0].as_str().unwrap();
    let list = "https://api.github.com/repos/owner/app/releases?per_page=100".to_owned();
    let manifest = format!("https://github.com/owner/app/releases/download/{path}");
    let storage = "https://release-assets.githubusercontent.com/x?sig=1".to_owned();
    let ok = |body: &str| Reply {
        status: 200,
        body: body.as_bytes().to_vec(),
        ..Reply::default()
    };
    let moved = |status: u16, location: &str| Reply {
        status,
        location: Some(location.to_owned()),
        ..Reply::default()
    };
    let good = HashMap::from([
        (list.clone(), ok(&case["reply"].to_string())),
        (manifest.clone(), moved(302, &storage)),
        (
            storage.clone(),
            ok(case["manifests"][path].as_str().unwrap()),
        ),
    ]);
    let ask = |change: Option<(&String, Reply)>| {
        let mut replies = good.clone();
        if let Some((address, reply)) = change {
            replies.insert(address.clone(), reply);
        }
        let asked = RefCell::new(Vec::new());
        let answer = feed(case).fetch_with(|address, _| {
            asked.borrow_mut().push(address.to_owned());
            replies.get(address).cloned()
        });
        (answer, asked.into_inner())
    };
    assert_eq!(
        ask(None),
        (
            expected(case),
            vec![list.clone(), manifest.clone(), storage.clone()]
        )
    );
    for location in [
        "https://example.test/x",
        "http://release-assets.githubusercontent.com/x",
        "https://githubusercontent.com.example.test/x",
        "https://user@release-assets.githubusercontent.com/x",
        "https://example.test\\.githubusercontent.com/x",
        "/x",
    ] {
        let (answer, asked) = ask(Some((&manifest, moved(302, location))));
        assert_eq!((answer, asked.len()), (Answer::Failed, 2), "{location}");
    }
    assert_eq!(
        ask(Some((&storage, moved(302, &storage)))).0,
        Answer::Failed,
        "only once"
    );
    assert_eq!(
        ask(Some((&list, moved(301, &storage)))).0,
        Answer::Failed,
        "the list is not redirected"
    );
    assert_eq!(
        ask(Some((&list, moved(403, "")))).0,
        Answer::Failed,
        "the request limit"
    );
}

#[test]
fn it_asks_once_a_day_and_remembers() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("app/updates.json");
    let open =
        |installed: &str, automatic: bool| Checker::new(installed, Some(file.clone()), automatic);
    let (time, new) = (1_800_000_000.0, release("1.2.0", "2027-01-10"));

    let mut first = open("1.0.0", true);
    assert!(first.start_if_due(time) && !first.start_if_due(time));
    first.finish(&Answer::Failed, time);
    assert_eq!(first.state(), &State::default(), "a failure says nothing");
    assert!(
        !first.start_if_due(time + RETRY_INTERVAL - 1.0),
        "and waits an hour"
    );
    assert!(first.start_if_due(time + RETRY_INTERVAL));
    first.finish(&Answer::Newest(Some(new.clone())), time);
    assert_eq!(first.notice(time), Some(&new));

    // Another launch the same day says it without asking again.
    let mut second = open("1.0.0", true);
    assert_eq!(second.notice(time), Some(&new));
    assert!(!second.start_if_due(time + CHECK_INTERVAL - 1.0));
    assert!(
        !open("1.0.0", false).start_if_due(time + CHECK_INTERVAL),
        "a QA copy never asks alone"
    );
    assert_eq!(
        open("1.2.0", true).notice(time),
        None,
        "once installed there is nothing to say"
    );

    second.later(time);
    assert_eq!(
        (second.notice(time), second.available()),
        (None, Some(&new))
    );
    assert_eq!(second.notice(time + LATER_INTERVAL), Some(&new));
    second.skip();
    assert_eq!(open("1.0.0", true).notice(time + LATER_INTERVAL), None);
    let newer = release("1.3.0", "2027-02-10");
    second.finish(&Answer::Newest(Some(newer.clone())), time);
    assert_eq!(
        second.notice(time),
        Some(&newer),
        "one after the skipped, without the wait of the other"
    );
    second.finish(&Answer::Newest(None), time);
    assert_eq!(
        second.available(),
        None,
        "a release withdrawn is no longer announced"
    );
    second.set_automatic(false);
    assert!(!open("1.0.0", true).start_if_due(time + CHECK_INTERVAL));
}

#[test]
fn the_state_is_the_file_of_swift_and_c_sharp() {
    let text = r#"{"automatic":true,"found":{"build_date":"2027-01-10","version":"1.2.0"},"last_check":1800000000.5,"later_until":1800000060,"skipped":"1.1.0"}"#;
    let state = State::parse(text.as_bytes());
    assert_eq!(state.found, Some(release("1.2.0", "2027-01-10")));
    assert_eq!(
        (state.last_check, state.later_until),
        (Some(1_800_000_000.5), Some(1_800_000_060.0))
    );
    assert_eq!(State::parse(state.to_json().as_bytes()), state);
    for broken in [
        "{",
        "[]",
        r#"{"automatic":"no"}"#,
        r#"{"found":{"version":"1.2.0"}}"#,
    ] {
        assert_eq!(
            State::parse(broken.as_bytes()),
            State::default(),
            "{broken}"
        );
    }
}

#[test]
fn this_machine_says_its_system() {
    let machine = Machine::current();
    if cfg!(any(target_os = "macos", windows)) {
        assert!(
            ReleaseVersion::parse(&machine.system) > ReleaseVersion::parse("10"),
            "{machine:?}"
        );
    }
}
