//! Until when an answer, or reading a report, is of use.

use crate::fixture::Fixture;
use serde_json::{Value, json};

const BECAUSE: &str = "The courier leaves at six";

fn timed(f: &mut Fixture) -> Value {
    f.add(json!({ "until": "2026-12-21T17:00", "because": BECAUSE }))
}

#[test]
fn a_task_says_until_when_an_answer_is_of_use_and_why() {
    let mut f = Fixture::new();
    let task = timed(&mut f);
    assert_eq!(task["until"], "2026-12-21T08:00:00Z");
    assert_eq!(task["because"], BECAUSE);
    let plain = f.add(json!({}));
    assert_eq!(
        (&plain["until"], &plain["because"]),
        (&Value::Null, &Value::Null)
    );
}

#[test]
fn a_deadline_makes_nothing_come_up() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "never", "until": "+1h", "because": BECAUSE }));
    f.clock("2026-12-21T12:00+09:00");
    assert!(f.due().is_empty());
    assert_eq!(f.show(&task)["state"], "parked");
}

#[test]
fn a_deadline_outlasts_questions_answers_and_holds() {
    let mut f = Fixture::new();
    let task = timed(&mut f);
    let held = f.hold(&task, "+30m");
    assert_eq!(held["until"], "2026-12-21T08:00:00Z");
    let asked = f.change(
        "ask",
        json!({ "task": held["ref"], "hold": held["hold"]["id"], "question": "Matte?",
                "until": "+3h", "because": "The shop closes at noon" }),
    );
    assert_eq!(asked["until"], "2026-12-21T03:00:00Z");
    assert_eq!(asked["because"], "The shop closes at noon");
    let answered = f.change("answer", json!({ "task": asked["ref"], "answer": "Yes" }));
    assert_eq!(answered["until"], "2026-12-21T03:00:00Z");
    let log = f.log(&task);
    assert_eq!(log[2]["before"]["until"], "2026-12-21T08:00:00Z");
    assert_eq!(log[2]["before"]["because"], BECAUSE);
}

#[test]
fn a_deadline_needs_its_reason_and_lies_ahead() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    for wrong in [
        json!({ "until": "+1h" }),
        json!({ "because": BECAUSE }),
        json!({ "until": "2026-12-21T08:00", "because": BECAUSE }),
        json!({ "until": "now", "because": BECAUSE }),
        json!({ "until": "never", "because": BECAUSE }),
        json!({ "until": "+1h", "because": "Two\nlines" }),
    ] {
        let mut request = json!({ "task": task["ref"] });
        crate::fixture::merge(&mut request, wrong.clone());
        assert_eq!(f.code("edit", request), "malformed_request", "{wrong}");
    }
    assert_eq!(f.show(&task)["until"], Value::Null);
}

#[test]
fn a_deadline_moves_under_its_reason_and_can_be_taken_away() {
    let mut f = Fixture::new();
    let task = timed(&mut f);
    let moved = f.change("edit", json!({ "task": task["ref"], "until": "+1d" }));
    assert_eq!(moved["until"], "2026-12-22T00:00:00Z");
    assert_eq!(moved["because"], BECAUSE);
    let worded = f.change(
        "edit",
        json!({ "task": moved["ref"], "because": "They close" }),
    );
    assert_eq!(worded["until"], "2026-12-22T00:00:00Z");
    assert_eq!(worded["because"], "They close");
    let freed = f.change("edit", json!({ "task": worded["ref"], "until": "never" }));
    assert_eq!(
        (&freed["until"], &freed["because"]),
        (&Value::Null, &Value::Null)
    );
}

#[test]
fn setting_a_deadline_is_not_getting_on_with_the_work() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+1h");
    let edited = f.change(
        "edit",
        json!({ "task": held["ref"], "hold": held["hold"]["id"], "until": "+5h", "because": BECAUSE }),
    );
    assert_eq!(edited["attempts"], 1);
}

#[test]
fn a_zone_goes_with_a_deadline_as_well() {
    let mut f = Fixture::new();
    let task = f.add(json!({
        "until": "2026-12-21T17:00", "because": BECAUSE, "zone": "Europe/Berlin",
    }));
    assert_eq!(task["until"], "2026-12-21T16:00:00Z");
}

#[test]
fn a_deadline_ends_with_the_work_and_a_report_has_its_own() {
    let mut f = Fixture::new();
    let task = f.add(json!({
        "at": "2026-12-21T09:00", "every": "day", "until": "+2h", "because": BECAUSE,
    }));
    let first = f.change("done", json!({ "task": task["ref"], "report": "Monday" }));
    assert_eq!(
        (&first["until"], &first["because"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(first["unread"][0]["until"], Value::Null);
    let second = f.change(
        "done",
        json!({ "task": first["ref"], "report": "The train is cancelled",
                "until": "+4h", "because": "You leave at one" }),
    );
    assert_eq!(second["until"], Value::Null);
    assert_eq!(second["unread"][1]["until"], "2026-12-21T04:00:00Z");
    assert_eq!(second["unread"][1]["because"], "You leave at one");
    f.change("read", json!({ "report": second["unread"][1]["id"] }));
    let log = f.log(&task);
    assert_eq!(log[2]["text"], "The train is cancelled");
    assert_eq!(log[2]["until"], "2026-12-21T04:00:00Z");
    assert_eq!(log[2]["because"], "You leave at one");
    assert_eq!(log[1]["until"], Value::Null);
    let silent = json!({ "task": second["ref"], "until": "+4h", "because": BECAUSE });
    assert_eq!(f.code("done", silent), "malformed_request");
}
