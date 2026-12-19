use crate::fixture::Fixture;
use serde_json::{Value, json};

fn titles(answer: &Value) -> Vec<&str> {
    answer["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["title"].as_str().unwrap())
        .collect()
}

fn one_of_each(f: &mut Fixture) {
    f.add(json!({ "title": "parked", "at": "never" }));
    f.add(json!({ "title": "later", "at": "+2d" }));
    f.add(json!({ "title": "sooner", "at": "+1d" }));
    let task = f.add(json!({ "title": "asking" }));
    f.change("ask", json!({ "task": task["ref"], "question": "Now?" }));
    let task = f.add(json!({ "title": "held" }));
    f.hold(&task, "+1h");
    f.add(json!({ "title": "due" }));
    let task = f.add(json!({ "title": "done" }));
    f.change("done", json!({ "task": task["ref"] }));
    let task = f.add(json!({ "title": "dropped" }));
    f.change("drop", json!({ "task": task["ref"] }));
}

#[test]
fn the_list_shows_open_tasks_with_what_needs_attention_first() {
    let mut f = Fixture::new();
    one_of_each(&mut f);
    let answer = f.ok("list", json!({}));
    assert_eq!(
        titles(&answer),
        ["due", "asking", "held", "sooner", "later", "parked"]
    );
    assert_eq!(answer["more"], false);
}

#[test]
fn the_list_can_be_narrowed_to_a_state() {
    let mut f = Fixture::new();
    one_of_each(&mut f);
    for state in ["due", "asking", "held", "parked", "done", "dropped"] {
        assert_eq!(titles(&f.ok("list", json!({ "state": state }))), [state]);
    }
    assert_eq!(
        titles(&f.ok("list", json!({ "state": "later" }))),
        ["sooner", "later"]
    );
    let all = f.ok("list", json!({ "state": "all" }));
    assert_eq!(titles(&all).len(), 8);
    assert_eq!(titles(&all)[0], "due");
}

#[test]
fn a_list_cut_short_says_so() {
    let mut f = Fixture::new();
    one_of_each(&mut f);
    let answer = f.ok("list", json!({ "limit": 5 }));
    assert_eq!(titles(&answer).len(), 5);
    assert_eq!(answer["more"], true);
    assert_eq!(f.ok("list", json!({ "limit": 6 }))["more"], false);
}

#[test]
fn closed_tasks_come_latest_first() {
    let mut f = Fixture::new();
    for (title, hour) in [("first", 10), ("second", 11)] {
        let task = f.add(json!({ "title": title }));
        f.clock(&format!("2026-12-21T{hour}:00+09:00"));
        f.change("done", json!({ "task": task["ref"] }));
    }
    assert_eq!(
        titles(&f.ok("list", json!({ "state": "done" }))),
        ["second", "first"]
    );
}
