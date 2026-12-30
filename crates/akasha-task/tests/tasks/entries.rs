use crate::fixture::Fixture;
use serde_json::{Value, json};

#[test]
fn a_task_says_what_why_and_the_next_step() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "waits_for": "a reply from the gallery" }));
    let read = f.show(&task);
    assert_eq!(read["title"], "Confirm the gallery pickup");
    assert_eq!(read["why"], "The proofs must leave on Thursday");
    assert_eq!(read["next"], "Ask the gallery for a time");
    assert_eq!(read["waits_for"], "a reply from the gallery");
    assert_eq!(read["created"], "2026-12-21T00:00:00Z");
}

#[test]
fn a_task_without_the_reason_or_the_next_step_is_refused_unless_it_is_brief() {
    let mut f = Fixture::new();
    assert_eq!(
        f.code("add", json!({ "title": "Buy paper", "why": "It ran out" })),
        "malformed_request"
    );
    assert_eq!(
        f.code("add", json!({ "title": "Buy paper", "next": "Order it" })),
        "malformed_request"
    );
    let task = f.change("add", json!({ "title": "Buy paper", "brief": true }));
    assert_eq!(task["why"], Value::Null);
    assert_eq!(task["next"], Value::Null);
}

#[test]
fn what_an_entry_says_cannot_be_emptied_but_waiting_can_end() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "waits_for": "a reply" }));
    for field in ["title", "why", "next"] {
        assert_eq!(
            f.code("edit", json!({ "task": task["ref"], field: " " })),
            "malformed_request",
            "{field}"
        );
    }
    let task = f.change("edit", json!({ "task": task["ref"], "waits_for": "" }));
    assert_eq!(task["waits_for"], Value::Null);
}

#[test]
fn a_title_is_one_line() {
    let mut f = Fixture::new();
    assert_eq!(
        f.code("add", json!({ "title": "Two\nlines", "brief": true })),
        "malformed_request"
    );
}

#[test]
fn numbers_are_not_given_twice() {
    let mut f = Fixture::new();
    let first = f.add(json!({}));
    f.change("drop", json!({ "task": first["ref"] }));
    let second = f.add(json!({}));
    assert_eq!(first["id"], 1);
    assert_eq!(second["id"], 2);
}

#[test]
fn done_and_dropped_tasks_stay_readable_and_refuse_changes() {
    let mut f = Fixture::new();
    for (op, state) in [("done", "done"), ("drop", "dropped")] {
        let task = f.add(json!({}));
        let closed = f.change(op, json!({ "task": task["ref"] }));
        assert_eq!(closed["state"], state);
        assert_eq!(closed["due"], Value::Null);
        assert_eq!(f.show(&task)["title"], "Confirm the gallery pickup");
        let task = closed["ref"].clone();
        for (op, request) in [
            ("edit", json!({ "task": task, "next": "More" })),
            ("hold", json!({ "task": task, "until": "+1h" })),
            ("ask", json!({ "task": task, "question": "Really?" })),
            ("answer", json!({ "task": task, "answer": "Yes" })),
            ("done", json!({ "task": task })),
            ("drop", json!({ "task": task })),
        ] {
            assert_eq!(f.code(op, request), "closed", "{op}");
        }
    }
    assert!(f.due().is_empty());
}

#[test]
fn a_closed_task_can_be_reopened_and_is_due_at_once() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-25" }));
    assert_eq!(
        f.code("reopen", json!({ "task": task["ref"] })),
        "not_closed"
    );
    let done = f.change("done", json!({ "task": task["ref"] }));
    let open = f.change(
        "reopen",
        json!({ "task": done["ref"], "next": "Call instead" }),
    );
    assert_eq!(open["state"], "due");
    assert_eq!(open["next"], "Call instead");
}

#[test]
fn a_reopened_task_can_wait_for_a_time() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let done = f.change("done", json!({ "task": task["ref"] }));
    let open = f.change("reopen", json!({ "task": done["ref"], "at": "+1d" }));
    assert_eq!(open["state"], "later");
    assert_eq!(open["at"], "2026-12-22T00:00:00Z");
}

#[test]
fn an_unknown_task_is_reported_as_such() {
    let mut f = Fixture::new();
    assert_eq!(f.code("show", json!({ "task": "7" })), "unknown_task");
    assert_eq!(f.code("done", json!({ "task": "7@1" })), "unknown_task");
}
