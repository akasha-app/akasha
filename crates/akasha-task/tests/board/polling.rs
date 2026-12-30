use crate::fixture::Fixture;
use akasha_task::Tracker;
use serde_json::json;

#[test]
fn a_new_item_comes_up_once() {
    let mut f = Fixture::new();
    f.hub.put("Frames", "Oak", Some("Todo"));
    f.hub.put("Glue", "", Some("Done"));
    f.hub.enter("PullRequest", "Fix the site", "", Some("Todo"));
    let archived = f.hub.put("Old", "", None);
    f.hub.alter(archived, |one| one.archived = true);
    assert_eq!(f.follow().came, [1]);
    let due = f.due();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0]["title"], "Frames");
    assert_eq!(due[0]["reason"], "time");
    f.clock("2026-12-21T09:05+09:00");
    let followed = f.follow();
    assert!(followed.came.is_empty() && !followed.is_changed);
    assert_eq!(f.due(), due);
}

#[test]
fn the_kind_of_an_item_is_known_however_it_is_spelled() {
    let f = Fixture::new();
    for kind in ["ISSUE", "issue", "DRAFT_ISSUE", "PULL_REQUEST"] {
        f.hub.enter(kind, kind, "", None);
    }
    let listed = f.tracker().list_open().unwrap();
    let found: Vec<_> = listed
        .iter()
        .map(|one| (one.title.as_str(), one.takes_words))
        .collect();
    assert_eq!(
        found,
        [("ISSUE", true), ("issue", true), ("DRAFT_ISSUE", false)]
    );
}

#[test]
fn every_page_of_a_board_is_read() {
    let f = Fixture::new();
    for n in 0..120 {
        f.hub.put(&format!("Frame {n}"), "", None);
    }
    assert_eq!(f.follow().came.len(), 120);
}

#[test]
fn an_item_the_secretary_made_is_not_taken_for_a_new_one() {
    let mut f = Fixture::new();
    f.add();
    f.clock("2026-12-21T09:05+09:00");
    assert!(f.follow().came.is_empty());
}

#[test]
fn an_item_that_was_read_before_its_task_was_written_down_is_still_one_task() {
    let f = Fixture::new();
    // The board is read between the last step there and the record here.
    let request = json!({ "title": "Buy glue", "brief": true, "key": "k1", "at": "+1d" });
    f.hub.next("projects_get", crate::hub::Came::Failed);
    assert_eq!(f.code("add", request.clone()), "tracker_failed");
    assert_eq!(f.follow().came, [1]);
    let task = f.change("add", request);
    assert_eq!(task["id"], 1);
    assert_eq!(task["state"], "later");
    assert_eq!(
        f.ok("list", json!({}))["tasks"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn an_item_somebody_finished_or_took_away_ends_its_task() {
    let mut f = Fixture::new();
    let ids = [f.hub.put("Frames", "", None), f.hub.put("Glue", "", None)];
    f.follow();
    f.clock("2026-12-21T09:05+09:00");
    f.hub.alter(ids[0], |one| one.status = Some("Done".into()));
    f.hub.take(ids[1]);
    let followed = f.follow();
    assert!(followed.came.is_empty() && followed.is_changed);
    assert!(f.due().is_empty());
    assert_eq!(
        f.ok("list", json!({ "state": "done" }))["tasks"][1]["id"],
        2
    );
    f.clock("2026-12-21T09:10+09:00");
    f.hub.alter(ids[0], |one| one.status = Some("Todo".into()));
    assert_eq!(f.follow().came, [1]);
    assert_eq!(f.due().len(), 1);
}

#[test]
fn what_changed_here_while_the_board_was_read_is_left_alone() {
    let f = Fixture::new();
    let id = f.hub.put("Frames", "", None);
    f.follow();
    f.hub.alter(id, |one| one.status = Some("Done".into()));
    // The clock stands still: the task is as old as the reading.
    assert!(!f.follow().is_changed);
    assert_eq!(f.due().len(), 1);
}

#[test]
fn a_run_can_still_report_on_an_item_that_was_finished_meanwhile() {
    let mut f = Fixture::new();
    let id = f.hub.put("Frames", "", None);
    f.follow();
    let task = f.show(&json!({ "id": 1 }));
    let held = f.change("hold", json!({ "task": task["ref"], "until": "+1h" }));
    f.hub.alter(id, |one| one.status = Some("Done".into()));
    f.clock("2026-12-21T09:05+09:00");
    f.follow();
    f.hub.called();
    let done = json!({ "task": held["ref"], "hold": held["hold"]["id"], "report": "Oak it is" });
    let done = f.change("done", done);
    assert_eq!(done["unread"][0]["text"], "Oak it is");
    assert_eq!(f.code("done", json!({ "task": done["ref"] })), "closed");
}
