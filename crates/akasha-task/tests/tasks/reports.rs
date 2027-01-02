use crate::fixture::{Fixture, text};
use serde_json::{Value, json};

const REPORT: &str = "Pickup is on Friday at ten.\n\nThe proofs are packed.";

fn unread(task: &Value) -> Vec<String> {
    let reports = task["unread"].as_array().unwrap().iter();
    reports.map(|report| text(&report["text"])).collect()
}

#[test]
fn a_report_stands_until_it_was_read() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let done = f.change("done", json!({ "task": task["ref"], "report": REPORT }));
    assert_eq!(done["state"], "done");
    assert_eq!(unread(&done), [REPORT]);
    assert_eq!(done["unread"][0]["at"], "2026-12-21T00:00:00Z");

    f.clock("2027-06-01T09:00+09:00");
    let report = done["unread"][0]["id"].clone();
    assert_eq!(unread(&f.show(&task)), [REPORT]);
    let read = f.change("read", json!({ "report": report, "by": "person" }));
    assert_eq!((&read["state"], &read["id"]), (&json!("done"), &task["id"]));
    assert!(unread(&f.show(&task)).is_empty());
    assert_eq!(
        f.code("read", json!({ "report": report })),
        "unknown_report"
    );

    let log = f.log(&task);
    assert_eq!(log[1]["text"], REPORT);
    assert_eq!(log[1]["report"], report);
    assert_eq!(
        (&log[2]["event"], &log[2]["by"]),
        (&json!("read"), &json!("person"))
    );
}

#[test]
fn work_that_ends_without_a_report_leaves_nothing_to_read() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let done = f.change(
        "done",
        json!({ "task": task["ref"], "note": "Nothing new" }),
    );
    assert!(unread(&done).is_empty());
    let listed = f.ok("list", json!({ "unread": true }));
    assert_eq!(listed["tasks"], json!([]));
}

#[test]
fn each_time_of_a_repeating_task_leaves_a_report_of_its_own() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    let first = f.change("done", json!({ "task": task["ref"], "report": "Monday" }));
    let second = f.change("done", json!({ "task": first["ref"], "report": "Tuesday" }));
    assert_eq!(unread(&second), ["Monday", "Tuesday"]);
    f.change("read", json!({ "report": first["unread"][0]["id"] }));
    assert_eq!(unread(&f.show(&task)), ["Tuesday"]);
    // Giving up the rest does not take away what was already done.
    let dropped = f.change("drop", json!({ "task": second["ref"] }));
    assert_eq!(unread(&dropped), ["Tuesday"]);
}

#[test]
fn reading_does_not_disturb_who_works_on_the_next_time() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    let done = f.change("done", json!({ "task": task["ref"], "report": "Monday" }));
    f.clock("2026-12-22T09:00+09:00");
    let held = f.hold(&done, "+30m");
    f.change("read", json!({ "report": done["unread"][0]["id"] }));
    let finish = json!({ "task": held["ref"], "hold": held["hold"]["id"] });
    assert!(unread(&f.change("done", finish)).is_empty());
}

#[test]
fn the_unread_ones_are_found_whatever_became_of_their_task() {
    let mut f = Fixture::new();
    f.add(json!({ "title": "Open" }));
    let one = f.add(json!({ "title": "Reopened" }));
    let one = f.change("done", json!({ "task": one["ref"], "report": "One" }));
    f.change("reopen", json!({ "task": one["ref"] }));
    let two = f.add(json!({ "title": "Closed" }));
    f.change("done", json!({ "task": two["ref"], "report": "Two" }));
    let titles = |answer: Value| -> Vec<String> {
        let tasks = answer["tasks"].as_array().unwrap().iter();
        tasks.map(|task| text(&task["title"])).collect()
    };
    let listed = f.ok("list", json!({ "unread": true }));
    assert_eq!(titles(listed), ["Reopened", "Closed"]);
    let closed = f.ok("list", json!({ "unread": true, "state": "done" }));
    assert_eq!(titles(closed), ["Closed"]);
}

#[test]
fn what_names_no_report_is_refused() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let empty = json!({ "task": task["ref"], "report": " " });
    assert_eq!(f.code("done", empty), "malformed_request");
    for wrong in ["1", "1@1", "x.1", "1.", "+1.1", "-1.1"] {
        let code = f.code("read", json!({ "report": wrong }));
        assert_eq!(code, "malformed_request", "{wrong}");
    }
    assert_eq!(f.code("read", json!({ "report": "1.1" })), "unknown_report");
    assert_eq!(f.code("read", json!({ "report": "7.1" })), "unknown_task");
}

#[test]
fn a_repeated_request_leaves_one_report() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    let done = json!({ "task": task["ref"], "report": "Monday", "key": "k" });
    f.change("done", done.clone());
    assert_eq!(f.ok("done", done)["repeat"], true);
    assert_eq!(unread(&f.show(&task)), ["Monday"]);
}

fn untold(task: &Value) -> Vec<String> {
    let reports = task["untold"].as_array().unwrap().iter();
    reports.map(|report| text(&report["text"])).collect()
}

#[test]
fn a_report_of_a_task_from_a_flow_is_told_there_and_not_put_on_the_desk() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "flow": "slack:C1/1.5" }));
    assert_eq!(task["flow"], "slack:C1/1.5");
    let done = f.change("done", json!({ "task": task["ref"], "report": REPORT }));
    assert_eq!(untold(&done), [REPORT]);
    assert!(unread(&done).is_empty());
    let listed = f.ok("list", json!({ "untold": true }));
    assert_eq!(listed["tasks"][0]["id"], task["id"]);

    let told = f.change(
        "told",
        json!({ "task": task["id"].to_string(), "by": "clerk" }),
    );
    assert!(untold(&told).is_empty());
    assert!(unread(&told).is_empty());
    assert_eq!(told["ref"], done["ref"]);
    assert_eq!(f.log(&task).last().unwrap()["event"], "told");
    assert_eq!(f.ok("list", json!({ "untold": true }))["tasks"], json!([]));
    assert_eq!(f.ok("list", json!({ "unread": true }))["tasks"], json!([]));
}

#[test]
fn a_report_that_could_not_be_told_in_its_flow_goes_to_the_desk() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "flow": "slack:C1/1.5" }));
    let first = f.change("done", json!({ "task": task["ref"], "report": "First" }));
    let seen = first["untold"][0]["id"].clone();
    let open = f.change("reopen", json!({ "task": first["ref"] }));
    f.change("done", json!({ "task": open["ref"], "report": "Second" }));

    let unreached = f.change("told", json!({ "task": seen, "unreached": true }));
    assert_eq!(untold(&unreached), ["Second"]);
    assert_eq!(unread(&unreached), ["First"]);
    let listed = f.ok("list", json!({ "unread": true }));
    assert_eq!(unread(&listed["tasks"][0]), ["First"]);
    let read = f.change("read", json!({ "report": seen }));
    assert!(unread(&read).is_empty());
}

#[test]
fn telling_up_to_a_report_leaves_the_reports_that_came_after_it_untold() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "flow": "slack:C1/1.5" }));
    let first = f.change("done", json!({ "task": task["ref"], "report": "First" }));
    let seen = first["untold"][0]["id"].clone();
    let open = f.change("reopen", json!({ "task": first["ref"] }));
    f.change("done", json!({ "task": open["ref"], "report": "Second" }));

    let told = f.change("told", json!({ "task": seen }));
    assert_eq!(untold(&told), ["Second"]);
    assert_eq!(f.code("told", json!({ "task": seen })), "unknown_report");
    let other = json!({ "task": format!("{}.1", task["id"].as_i64().unwrap() + 1) });
    assert_eq!(f.code("told", other), "unknown_task");
}

#[test]
fn a_report_of_a_task_from_no_flow_is_for_the_desk_alone() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    assert_eq!(task["flow"], Value::Null);
    let done = f.change("done", json!({ "task": task["ref"], "report": REPORT }));
    assert!(untold(&done).is_empty());
    assert_eq!(unread(&done), [REPORT]);
}

#[test]
fn telling_a_task_with_nothing_untold_is_refused() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "flow": "mail:thread-4" }));
    assert_eq!(
        f.code("told", json!({ "task": task["id"].to_string() })),
        "unknown_report"
    );
}

#[test]
fn what_was_done_since_a_time_is_told_with_each_time_of_what_repeats() {
    let mut f = Fixture::new();
    let early = f.add(json!({}));
    f.change("done", json!({ "task": early["ref"] }));
    f.clock("2026-12-21T12:30+09:00");
    let daily = f.add(json!({ "at": "2026-12-21T09:00", "every": "day" }));
    let daily = f.change("done", json!({ "task": daily["ref"] }));
    let dropped = f.add(json!({}));
    f.change("drop", json!({ "task": dropped["ref"] }));
    let again = f.add(json!({}));
    let again = f.change("done", json!({ "task": again["ref"] }));
    f.clock("2026-12-22T10:00+09:00");
    f.change("done", json!({ "task": daily["ref"] }));
    f.change("reopen", json!({ "task": again["ref"] }));

    let done = f
        .tasks
        .done_since("2026-12-21T12:30+09:00".parse().unwrap());
    let done: Vec<(i64, String)> = done
        .unwrap()
        .iter()
        .map(|(task, at)| (*task, at.to_string()))
        .collect();
    let daily = daily["id"].as_i64().unwrap();
    assert_eq!(
        done,
        [
            (daily, "2026-12-21T03:30:00Z".into()),
            (daily, "2026-12-22T01:00:00Z".into()),
        ]
    );
}

#[test]
fn what_was_written_into_within_a_time_is_named_once() {
    let mut f = Fixture::new();
    let early = f.add(json!({}));
    f.clock("2026-12-21T12:30+09:00");
    let worked = f.add(json!({}));
    f.change("comment", json!({ "task": worked["ref"], "text": "x" }));
    f.change("edit", json!({ "task": early["ref"], "next": "y" }));
    f.clock("2026-12-22T00:00+09:00");
    f.add(json!({}));
    let time = |text: &str| text.parse().unwrap();
    let changed = f.tasks.changed_within(
        time("2026-12-21T12:30+09:00"),
        time("2026-12-22T00:00+09:00"),
    );
    let named = [&worked, &early].map(|task| task["id"].as_i64().unwrap());
    assert_eq!(changed.unwrap(), named);
}
