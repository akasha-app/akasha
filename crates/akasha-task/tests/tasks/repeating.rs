use crate::fixture::Fixture;
use serde_json::{Value, json};

/// Finishes the task at `now` and returns when it comes up again.
fn done_at(f: &mut Fixture, task: &Value, now: &str) -> Value {
    f.clock(now);
    let current = f.show(task);
    f.change("done", json!({ "task": current["ref"] }))["at"].clone()
}

#[test]
fn a_repeating_task_that_is_done_comes_up_at_its_next_time() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "week" }));
    let first = f.due_ids();
    let done = f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(done["state"], "later");
    assert_eq!(done["at"], "2026-12-28T00:00:00Z");
    assert!(f.due().is_empty());
    f.clock("2026-12-28T09:00+09:00");
    assert_ne!(f.due_ids(), first);
}

#[test]
fn times_missed_while_the_machine_was_off_count_once() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    f.clock("2027-01-10T12:00+09:00");
    let due = f.due();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0]["since"], "2026-12-21T00:00:00Z");
    assert_eq!(
        done_at(&mut f, &task, "2027-01-10T12:00+09:00"),
        "2027-01-11T00:00:00Z"
    );
}

#[test]
fn each_rule_keeps_its_rhythm() {
    // rule, first, done at, next
    let cases = [
        (
            "day",
            "2026-12-21T09:00",
            "2026-12-21T09:00",
            "2026-12-22T09:00",
        ),
        (
            "3 days",
            "2026-12-21T09:00",
            "2026-12-25T10:00",
            "2026-12-27T09:00",
        ),
        (
            "2 weeks",
            "2026-12-21T09:00",
            "2026-12-29T10:00",
            "2027-01-04T09:00",
        ),
        (
            "month",
            "2027-01-31T09:00",
            "2027-01-31T10:00",
            "2027-02-28T09:00",
        ),
        (
            "month",
            "2027-01-31T09:00",
            "2027-02-28T10:00",
            "2027-03-31T09:00",
        ),
        (
            "3 months",
            "2027-01-15T09:00",
            "2027-04-15T08:59",
            "2027-04-15T09:00",
        ),
        (
            "3 months",
            "2027-01-15T09:00",
            "2027-04-15T09:00",
            "2027-07-15T09:00",
        ),
        (
            "year",
            "2028-02-29T09:00",
            "2028-03-01T09:00",
            "2029-02-28T09:00",
        ),
        (
            "mon,thu",
            "2026-12-21T09:00",
            "2026-12-21T10:00",
            "2026-12-24T09:00",
        ),
        (
            "mon,thu",
            "2026-12-21T09:00",
            "2026-12-24T10:00",
            "2026-12-28T09:00",
        ),
        (
            "mon,tue,wed,thu,fri",
            "2026-12-21T09:00",
            "2026-12-25T10:00",
            "2026-12-28T09:00",
        ),
        (
            "sun",
            "2026-12-21T09:00",
            "2026-12-21T10:00",
            "2026-12-27T09:00",
        ),
    ];
    for (rule, first, done, next) in cases {
        let mut f = Fixture::new();
        let task = f.add(json!({ "at": first, "every": rule }));
        let next: jiff::Timestamp = format!("{next}+09:00").parse().unwrap();
        assert_eq!(
            done_at(&mut f, &task, &format!("{done}+09:00")),
            next.to_string(),
            "every {rule} from {first}, done {done}"
        );
    }
}

#[test]
fn the_clock_on_the_wall_stays_the_same_across_summer_time() {
    let mut f = Fixture::new();
    let task = f.add(json!({
        "at": "2027-03-27T09:00", "every": "day", "zone": "Europe/Berlin",
    }));
    assert_eq!(task["every"]["zone"], "Europe/Berlin");
    assert_eq!(task["at"], "2027-03-27T08:00:00Z");
    assert_eq!(
        done_at(&mut f, &task, "2027-03-27T09:00+01:00"),
        "2027-03-28T07:00:00Z"
    );
}

#[test]
fn a_time_skipped_by_summer_time_moves_that_one_day_only() {
    let mut f = Fixture::new();
    let task = f.add(json!({
        "at": "2027-03-27T02:30", "every": "day", "zone": "Europe/Berlin",
    }));
    assert_eq!(
        done_at(&mut f, &task, "2027-03-27T09:00+01:00"),
        "2027-03-28T01:30:00Z"
    );
    assert_eq!(
        done_at(&mut f, &task, "2027-03-28T09:00+02:00"),
        "2027-03-29T00:30:00Z"
    );
}

#[test]
fn a_task_keeps_its_zone_when_the_machine_travels() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    assert_eq!(task["every"]["zone"], "Asia/Tokyo");
    f.travel("America/New_York");
    assert_eq!(
        done_at(&mut f, &task, "2026-12-21T10:00+09:00"),
        "2026-12-22T00:00:00Z"
    );
}

#[test]
fn doing_it_early_settles_the_time_it_was_planned_for() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-28T09:00", "every": "week" }));
    assert_eq!(
        done_at(&mut f, &task, "2026-12-25T09:00+09:00"),
        "2027-01-04T00:00:00Z"
    );
    // The next one too, early again.
    assert_eq!(
        done_at(&mut f, &task, "2027-01-01T09:00+09:00"),
        "2027-01-11T00:00:00Z"
    );
}

#[test]
fn a_question_in_between_does_not_bring_back_an_occurrence_done_early() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-28T09:00", "every": "week" }));
    let task = f.change("ask", json!({ "task": task["ref"], "question": "A4?" }));
    f.change("answer", json!({ "task": task["ref"], "answer": "Yes" }));
    assert_eq!(
        done_at(&mut f, &task, "2026-12-25T09:00+09:00"),
        "2027-01-04T00:00:00Z"
    );
}

#[test]
fn postponing_one_occurrence_leaves_the_rhythm_alone() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "week" }));
    f.change(
        "edit",
        json!({ "task": task["ref"], "at": "2026-12-29T09:00" }),
    );
    assert_eq!(
        done_at(&mut f, &task, "2026-12-23T09:00+09:00"),
        "2026-12-28T00:00:00Z"
    );
}

#[test]
fn each_occurrence_starts_with_the_step_the_repetition_was_given() {
    let mut f = Fixture::new();
    let task = f.add(json!({
        "at": "2026-12-21T09:00", "every": "week", "next": "Count the sheets",
    }));
    assert_eq!(task["every"]["next"], "Count the sheets");
    let held = f.hold(&task, "+30m");
    let open = f.change(
        "release",
        json!({
            "task": held["ref"], "hold": held["hold"]["id"], "at": "now",
            "next": "Pay the invoice", "waits_for": "the supplier",
        }),
    );
    let asking = f.change(
        "ask",
        json!({ "task": open["ref"], "question": "Pay now?" }),
    );
    let open = f.change("answer", json!({ "task": asking["ref"], "answer": "Yes" }));
    let done = f.change("done", json!({ "task": open["ref"] }));
    assert_eq!(done["next"], "Count the sheets");
    for cleared in ["waits_for", "question", "answer", "due", "hold"] {
        assert_eq!(done[cleared], Value::Null, "{cleared}");
    }
    assert_eq!(done["attempts"], 0);
}

#[test]
fn a_repetition_can_be_changed_and_ended() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "week" }));
    let task = f.change(
        "edit",
        json!({ "task": task["ref"], "every": "month", "at": "2027-01-05T10:00" }),
    );
    assert_eq!(task["every"]["rule"], "month");
    assert_eq!(task["every"]["first"], "2027-01-05T01:00:00Z");
    let task = f.change("edit", json!({ "task": task["ref"], "every": "once" }));
    assert_eq!(task["every"], Value::Null);
    assert_eq!(task["at"], "2027-01-05T01:00:00Z");
    let done = f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(done["state"], "done");
}

#[test]
fn dropping_ends_a_repeating_task() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "week" }));
    let dropped = f.change("drop", json!({ "task": task["ref"] }));
    assert_eq!(dropped["state"], "dropped");
    f.clock("2027-12-21T09:00+09:00");
    assert!(f.due().is_empty());
}

#[test]
fn a_repetition_needs_a_first_time_and_a_rule_it_knows() {
    let mut f = Fixture::new();
    let mut refused = vec![
        json!({ "every": "week" }),
        json!({ "every": "week", "at": "never" }),
        json!({ "every": "week", "at": "2026-12-21", "zone": "Moon/Base" }),
    ];
    for rule in [
        "fortnight",
        "0 days",
        "-1 days",
        "1.5 weeks",
        "mon,",
        "mon,mon",
        "2 mon",
        "",
    ] {
        refused.push(json!({ "every": rule, "at": "2026-12-21" }));
    }
    for extra in refused {
        let mut request = json!({ "title": "Check", "brief": true });
        crate::fixture::merge(&mut request, extra.clone());
        assert_eq!(f.code("add", request), "malformed_request", "{extra}");
    }
}

#[test]
fn a_rule_of_old_is_found_quickly() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "0001-01-02T09:00", "every": "day" }));
    let started = std::time::Instant::now();
    let next = done_at(&mut f, &task, "2026-12-21T09:30+09:00");
    assert!(next.as_str().unwrap().starts_with("2026-12-2"), "{next}");
    assert!(started.elapsed().as_secs() < 2);
}

#[test]
fn a_first_time_skipped_by_summer_time_does_not_move_the_later_ones() {
    let mut f = Fixture::new();
    let task = f.add(json!({
        "at": "2027-03-28T02:30", "every": "day", "zone": "Europe/Berlin",
    }));
    assert_eq!(task["every"]["first"], "2027-03-28T01:30:00Z");
    assert_eq!(
        done_at(&mut f, &task, "2027-03-28T09:00+02:00"),
        "2027-03-29T00:30:00Z"
    );
}

#[test]
fn a_step_added_to_a_brief_repeating_task_is_kept_for_each_occurrence() {
    let mut f = Fixture::new();
    let brief = json!({ "title": "Check", "brief": true, "at": "2026-12-21", "every": "day" });
    let task = f.change("add", brief);
    let task = f.change("edit", json!({ "task": task["ref"], "next": "Count" }));
    let task = f.change("edit", json!({ "task": task["ref"], "next": "Order" }));
    let done = f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(done["next"], "Count");
}

#[test]
fn the_history_keeps_the_whole_rhythm_that_was_replaced() {
    let mut f = Fixture::new();
    let at = "2026-12-28T09:00+09:00";
    let task = f.add(json!({ "at": at, "every": "day" }));
    f.change(
        "edit",
        json!({ "task": task["ref"], "at": at, "every": "day", "zone": "Europe/Berlin" }),
    );
    let log = f.log(&task);
    assert_eq!(log[1]["before"], json!({ "every": task["every"] }));
}

#[test]
fn each_time_a_task_ends_is_counted_and_nothing_while_it_is_closed() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    let id = task["id"].as_i64().unwrap();
    assert_eq!(f.tasks.endings(id).unwrap(), Some(0));
    let noted = f.change("comment", json!({ "task": id.to_string(), "text": "done" }));
    assert_eq!(f.tasks.endings(id).unwrap(), Some(0));
    let again = f.change("done", json!({ "task": noted["ref"] }));
    assert_eq!(f.tasks.endings(id).unwrap(), Some(1), "it repeats");
    let dropped = f.change("drop", json!({ "task": again["ref"] }));
    assert_eq!(f.tasks.endings(id).unwrap(), None);
    f.change("reopen", json!({ "task": dropped["ref"] }));
    assert_eq!(f.tasks.endings(id).unwrap(), Some(2));
    f.tasks.erase(id).unwrap();
    assert_eq!(f.tasks.endings(id).unwrap(), None);
}
