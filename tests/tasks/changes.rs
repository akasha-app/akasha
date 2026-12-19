use crate::fixture::Fixture;
use serde_json::{Value, json};

#[test]
fn a_change_based_on_an_old_version_is_refused_and_writes_nothing() {
    let mut f = Fixture::new();
    let old = f.add(json!({}));
    let new = f.change("edit", json!({ "task": old["ref"], "next": "Call" }));
    assert_ne!(old["ref"], new["ref"]);
    for (op, request) in [
        ("edit", json!({ "task": old["ref"], "next": "Write" })),
        ("hold", json!({ "task": old["ref"], "until": "+1h" })),
        ("ask", json!({ "task": old["ref"], "question": "Now?" })),
        ("answer", json!({ "task": old["ref"], "answer": "Yes" })),
        ("done", json!({ "task": old["ref"] })),
        ("drop", json!({ "task": old["ref"] })),
    ] {
        assert_eq!(f.code(op, request), "stale_version", "{op}");
    }
    assert_eq!(f.show(&old), new);
    assert_eq!(f.log(&old).len(), 2);
}

#[test]
fn a_change_has_to_name_the_version_it_read() {
    let mut f = Fixture::new();
    f.add(json!({}));
    for task in [
        "1",
        "1@",
        "@1",
        "1@x",
        "1@1@1",
        "one",
        "",
        "-1@1",
        "99999999999999999999@1",
    ] {
        assert_eq!(
            f.code("done", json!({ "task": task })),
            "malformed_request",
            "{task}"
        );
    }
    assert_eq!(f.code("done", json!({ "task": "1@2" })), "stale_version");
}

#[test]
fn a_repeated_request_returns_the_first_answer_and_changes_nothing() {
    let mut f = Fixture::new();
    let request = json!({ "title": "Buy paper", "brief": true, "at": "+1h", "key": "a" });
    let first = f.ok("add", request.clone());
    assert_eq!(first.get("repeat"), None);
    // Later, and after the task moved on.
    f.change(
        "edit",
        json!({ "task": first["task"]["ref"], "next": "Order" }),
    );
    f.clock("2026-12-22T09:00+09:00");
    let again = f.ok("add", request);
    assert_eq!(again["repeat"], true);
    assert_eq!(again["task"], first["task"]);
    assert_eq!(
        f.ok("list", json!({}))["tasks"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn a_repeated_change_is_recognized_before_its_version_looks_stale() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let request = json!({ "task": task["ref"], "until": "+1h", "key": "take" });
    let first = f.ok("hold", request.clone());
    let again = f.ok("hold", request);
    assert_eq!(again["task"], first["task"]);
    assert_eq!(f.show(&task)["attempts"], 1);
}

#[test]
fn a_key_is_refused_for_anything_else() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "key": "a" }));
    for (op, request) in [
        (
            "add",
            json!({ "title": "Other", "brief": true, "key": "a" }),
        ),
        ("drop", json!({ "task": task["ref"], "key": "a" })),
    ] {
        assert_eq!(f.code(op, request), "key_reused", "{op}");
    }
    f.change("done", json!({ "task": task["ref"], "key": "b" }));
    assert_eq!(
        f.code("drop", json!({ "task": task["ref"], "key": "b" })),
        "key_reused"
    );
}

#[test]
fn a_refused_request_leaves_its_key_free() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let stale = json!({ "task": "1@9", "key": "a" });
    assert_eq!(f.code("done", stale), "stale_version");
    f.change("done", json!({ "task": task["ref"], "key": "a" }));
}

#[test]
fn a_key_is_forgotten_after_thirty_days() {
    let mut f = Fixture::new();
    let request = json!({ "title": "Buy paper", "brief": true, "key": "a" });
    f.ok("add", request.clone());
    f.clock("2027-01-20T08:59+09:00");
    assert_eq!(f.ok("add", request.clone())["task"]["id"], 1);
    f.clock("2027-01-20T09:01+09:00");
    assert_eq!(f.ok("add", request)["task"]["id"], 2);
}

#[test]
fn the_history_tells_what_happened_who_did_it_and_what_was_replaced() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "by": "mika" }));
    let task = f.change(
        "edit",
        json!({ "task": task["ref"], "next": "Call", "note": "No mail address", "by": "run-a" }),
    );
    let task = f.change("ask", json!({ "task": task["ref"], "question": "Now?" }));
    f.clock("2026-12-21T10:00+09:00");
    let task = f.change("answer", json!({ "task": task["ref"], "answer": "Yes" }));
    let log = f.log(&task);
    let events: Vec<&Value> = log.iter().map(|entry| &entry["event"]).collect();
    assert_eq!(events, ["add", "edit", "ask", "answer"]);
    assert_eq!(log[0]["by"], "mika");
    assert_eq!(log[1]["by"], "run-a");
    assert_eq!(log[1]["note"], "No mail address");
    assert_eq!(
        log[1]["before"],
        json!({ "next": "Ask the gallery for a time" })
    );
    assert_eq!(log[2]["text"], "Now?");
    assert_eq!(log[3]["text"], "Yes");
    assert_eq!(log[3]["at"], "2026-12-21T01:00:00Z");
}

#[test]
fn a_long_history_shows_its_latest_entries_and_says_so() {
    let mut f = Fixture::new();
    let mut task = f.add(json!({}));
    for n in 1..=20 {
        let note = format!("step {n}");
        task = f.change("edit", json!({ "task": task["ref"], "note": note }));
    }
    let short = f.ok("show", json!({ "task": "1" }));
    assert_eq!(short["log"].as_array().unwrap().len(), 20);
    assert_eq!(short["log"][0]["note"], "step 1");
    assert_eq!(short["log_more"], true);
    let full = f.ok("show", json!({ "task": "1", "log": 21 }));
    assert_eq!(full["log"][0]["event"], "add");
    assert_eq!(full["log_more"], false);
}

#[test]
fn an_edit_has_to_change_something() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    assert_eq!(
        f.code("edit", json!({ "task": task["ref"], "by": "mika" })),
        "malformed_request"
    );
}

#[test]
fn requests_with_wrong_fields_are_refused() {
    let mut f = Fixture::new();
    for (op, request) in [
        (
            "add",
            json!({ "title": "A", "brief": true, "priority": "high" }),
        ),
        ("add", json!({ "title": 7, "brief": true })),
        ("add", json!({ "title": "A", "brief": "yes" })),
        ("add", json!({ "brief": true })),
        ("add", json!({ "title": "A", "brief": true, "note": null })),
        ("add", json!({ "title": "A", "brief": true, "key": "" })),
        ("list", json!({ "limit": 0 })),
        ("list", json!({ "limit": "5" })),
        ("list", json!({ "state": "urgent" })),
        ("fly", json!({})),
    ] {
        assert_eq!(
            f.code(op, request.clone()),
            "malformed_request",
            "{request}"
        );
    }
}
