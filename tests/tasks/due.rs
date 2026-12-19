use crate::fixture::Fixture;
use serde_json::{Value, json};

#[test]
fn a_new_task_is_due_at_once_unless_it_names_a_time() {
    let mut f = Fixture::new();
    let now = f.add(json!({}));
    let later = f.add(json!({ "at": "2026-12-22T09:00" }));
    let parked = f.add(json!({ "at": "never" }));
    assert_eq!(now["state"], "due");
    assert_eq!(later["state"], "later");
    assert_eq!(parked["state"], "parked");
    let due = f.due();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0]["task"], now["id"]);
    assert_eq!(due[0]["ref"], now["ref"]);
    assert_eq!(due[0]["title"], "Confirm the gallery pickup");
    assert_eq!(due[0]["reason"], "time");
    assert_eq!(due[0]["since"], "2026-12-21T00:00:00Z");
    assert_eq!(due[0]["attempts"], 0);
}

#[test]
fn a_task_becomes_due_exactly_when_its_time_arrives() {
    let mut f = Fixture::new();
    f.add(json!({ "at": "2026-12-22T09:00" }));
    f.clock("2026-12-22T08:59:59+09:00");
    assert!(f.due().is_empty());
    f.clock("2026-12-22T09:00:00+09:00");
    assert_eq!(f.due()[0]["since"], "2026-12-22T00:00:00Z");
}

#[test]
fn a_due_task_keeps_its_identity_however_often_it_is_asked_for() {
    let mut f = Fixture::new();
    f.add(json!({}));
    let first = f.due_ids();
    f.clock("2027-03-01T09:00+09:00");
    assert_eq!(f.due_ids(), first);
}

#[test]
fn edits_that_leave_the_time_alone_do_not_look_like_a_new_occurrence() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let before = f.due_ids();
    f.change(
        "edit",
        json!({ "task": task["ref"], "next": "Call", "title": "Confirm it", "note": "No mail" }),
    );
    assert_eq!(f.due_ids(), before);
}

#[test]
fn a_new_time_gives_a_new_identity() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let first = f.due_ids();
    let task = f.change("edit", json!({ "task": task["ref"], "at": "+1h" }));
    assert!(f.due().is_empty());
    f.clock("2026-12-21T10:00+09:00");
    let second = f.due_ids();
    assert_ne!(second, first);
    f.change("edit", json!({ "task": task["ref"], "at": "now" }));
    let third = f.due_ids();
    assert!(third != second && third != first);
}

#[test]
fn the_answer_says_when_the_next_task_comes_up() {
    let mut f = Fixture::new();
    assert_eq!(f.ok("due", json!({}))["next"], Value::Null);
    f.add(json!({}));
    f.add(json!({ "at": "never" }));
    assert_eq!(f.ok("due", json!({}))["next"], Value::Null);
    let later = f.add(json!({ "at": "2026-12-23T09:00" }));
    f.add(json!({ "at": "2026-12-24T09:00" }));
    assert_eq!(f.ok("due", json!({}))["next"], "2026-12-23T00:00:00Z");
    // A held task comes up when the hold ends, not at its own time.
    f.hold(&later, "2026-12-30T09:00");
    assert_eq!(f.ok("due", json!({}))["next"], "2026-12-24T00:00:00Z");
}

#[test]
fn the_longest_due_comes_first() {
    let mut f = Fixture::new();
    let second = f.add(json!({ "at": "2026-12-21T11:00" }));
    let first = f.add(json!({ "at": "2026-12-21T10:00" }));
    f.clock("2026-12-21T12:00+09:00");
    let tasks: Vec<Value> = f.due().iter().map(|due| due["task"].clone()).collect();
    assert_eq!(tasks, [first["id"].clone(), second["id"].clone()]);
}
