use crate::fixture::{Fixture, place, project};
use crate::hub::{Came, Hub};
use akasha_task::{Calls, GithubProject, Moment, Result, Tasks, Tracker};
use serde_json::{Map, Value, json};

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
    f.hub.next("projects_get", Came::Failed);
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

/// A task of a flow, if one is named, that a run reported on with a `done` the
/// person has not decided about yet. Returns the item and the request under its
/// key.
fn waiting_report(f: &mut Fixture, flow: Option<&str>) -> (u64, Value) {
    let mut wanted = json!({ "title": "Frames", "brief": true });
    if let Some(flow) = flow {
        wanted["flow"] = flow.into();
    }
    let task = f.change("add", wanted);
    let held = f.change("hold", json!({ "task": task["ref"], "until": "+1h" }));
    let hold = held["hold"]["id"].clone();
    let mut done = json!({ "task": held["ref"], "hold": hold, "by": "worker", "note": "Asked Rin",
        "report": "Oak it is", "until": "+2h", "because": "The shop closes" });
    f.hub.next("projects_write", Came::Waiting);
    let waits = f.call("done", done.clone());
    assert_eq!(waits["error"]["code"], "waiting");
    done["key"] = waits["error"]["key"].clone();
    let release = json!({ "task": held["ref"], "hold": hold, "at": "+1d" });
    f.change("release", release);
    (f.hub.entries()[0].id, done)
}

/// Gate carries out what the person let pass, and the board is read after it.
fn pass(f: &mut Fixture, item: u64) {
    f.hub.alter(item, |one| one.status = Some("Done".into()));
    f.hub.decide();
    f.clock("2026-12-21T09:05+09:00");
    assert!(f.follow().is_changed);
}

#[test]
fn a_report_that_waited_for_the_person_is_given_once_the_item_is_done() {
    let mut f = Fixture::new();
    let (item, _) = waiting_report(&mut f, None);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"], json!([]), "the work is not done yet");
    pass(&mut f, item);
    let shown = f.ok("show", json!({ "task": "1" }));
    let (task, last) = (&shown["task"], shown["log"].as_array().unwrap().last());
    assert_eq!(task["state"], "done");
    let unread = &task["unread"][0];
    assert_eq!(unread["text"], "Oak it is");
    assert_eq!(unread["until"], "2026-12-21T02:00:00Z");
    assert_eq!(unread["because"], "The shop closes");
    let last = last.unwrap();
    assert_eq!(last["event"], "done");
    assert_eq!(last["by"], "worker");
    assert_eq!(last["note"], "Asked Rin");
    assert_eq!(last["text"], "Oak it is");
    assert_eq!(last["report"], unread["id"]);
}

#[test]
fn a_report_that_waited_is_told_in_the_flow_of_its_task() {
    let mut f = Fixture::new();
    let (item, _) = waiting_report(&mut f, Some("slack:C1"));
    pass(&mut f, item);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["untold"][0]["text"], "Oak it is");
    assert_eq!(task["unread"], json!([]));
}

#[test]
fn whoever_repeats_a_done_that_waited_gives_no_second_report() {
    let mut f = Fixture::new();
    let (item, done) = waiting_report(&mut f, None);
    pass(&mut f, item);
    let again = f.ok("done", done);
    assert_eq!(again["repeat"], true);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"].as_array().unwrap().len(), 1);
}

#[test]
fn a_report_the_board_was_read_in_the_middle_of_is_given_once() {
    /// The board on which a change is read before whoever made it hears of it.
    struct Meanwhile(Hub, std::path::PathBuf, Moment);
    impl Calls for Meanwhile {
        fn call(&self, tool: &str, given: Map<String, Value>, key: Option<&str>) -> Result<Value> {
            let answer = Calls::call(&self.0, tool, given, key);
            if tool == "projects_write" {
                let board = GithubProject::new(project(), Box::new(self.0.clone()));
                let mut tasks = Tasks::open(&self.1).unwrap().with_items_at(place(), None);
                let listed = board.list_open().unwrap();
                tasks.follow(&listed, self.2.now, self.2.now).unwrap();
            }
            answer
        }
    }
    let mut f = Fixture::new();
    f.hub.put("Frames", "", None);
    f.follow();
    f.clock("2026-12-21T09:05+09:00");
    let there = Meanwhile(f.hub.clone(), f.path.clone(), f.moment());
    let there = GithubProject::new(project(), Box::new(there));
    let tasks = Tasks::open(&f.path).unwrap();
    let mut tasks = tasks.with_items_at(place(), Some(Box::new(there)));
    let done = json!({ "task": "1@1", "report": "Oak it is" });
    let done = f.call_on(&mut tasks, "done", done);
    assert_eq!(done["task"]["state"], "done", "{done}");
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"].as_array().unwrap().len(), 1);
}

#[test]
fn a_report_the_person_did_not_let_pass_is_not_given_later() {
    let mut f = Fixture::new();
    let id = f.hub.put("Frames", "", None);
    f.follow();
    f.hub.next("projects_write", Came::Stopped);
    let done = json!({ "task": "1@1", "report": "Oak it is" });
    assert_eq!(f.code("done", done), "refused");
    pass(&mut f, id);
    assert_eq!(f.show(&json!({ "id": 1 }))["unread"], json!([]));
}

#[test]
fn a_report_that_waits_survives_another_done_that_was_refused() {
    let mut f = Fixture::new();
    let (item, _) = waiting_report(&mut f, None);
    let task = f.show(&json!({ "id": 1 }));
    f.hub.next("projects_write", Came::Stopped);
    let other = json!({ "task": task["ref"], "report": "Pine it is", "key": "other" });
    assert_eq!(f.code("done", other), "refused");
    pass(&mut f, item);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"].as_array().unwrap().len(), 1);
    assert_eq!(task["unread"][0]["text"], "Oak it is");
}

#[test]
fn a_report_that_waited_does_not_outlast_the_end_of_its_task() {
    let mut f = Fixture::new();
    let (item, _) = waiting_report(&mut f, None);
    let task = f.show(&json!({ "id": 1 }));
    let dropped = f.change("drop", json!({ "task": task["ref"] }));
    f.change("reopen", json!({ "task": dropped["ref"] }));
    pass(&mut f, item);
    assert_eq!(f.show(&json!({ "id": 1 }))["unread"], json!([]));
}

#[test]
fn a_report_that_waited_is_the_only_one_of_its_task() {
    let mut f = Fixture::new();
    let (item, _) = waiting_report(&mut f, None);
    pass(&mut f, item);
    let task = f.show(&json!({ "id": 1 }));
    let more = json!({ "task": task["ref"], "report": "Pine it is", "key": "other" });
    assert_eq!(f.code("done", more), "closed");
}

#[test]
fn a_report_that_waits_survives_a_later_one_that_waited_and_was_refused() {
    let mut f = Fixture::new();
    let (item, _) = waiting_report(&mut f, None);
    let task = f.show(&json!({ "id": 1 }));
    let other = json!({ "task": task["ref"], "report": "Pine it is", "key": "other" });
    f.hub.next("projects_write", Came::Waiting);
    assert_eq!(f.code("done", other.clone()), "waiting");
    f.hub.decide();
    f.hub.next("projects_write", Came::Stopped);
    assert_eq!(f.code("done", other), "refused");
    pass(&mut f, item);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"].as_array().unwrap().len(), 1);
    assert_eq!(task["unread"][0]["text"], "Oak it is");
}

#[test]
fn the_latest_of_the_reports_that_wait_is_given_and_no_request_gives_another() {
    let mut f = Fixture::new();
    let (item, first) = waiting_report(&mut f, None);
    let task = f.show(&json!({ "id": 1 }));
    let later = json!({ "task": task["ref"], "report": "Pine it is", "key": "other" });
    f.hub.next("projects_write", Came::Waiting);
    assert_eq!(f.code("done", later.clone()), "waiting");
    pass(&mut f, item);
    for request in [first, later] {
        assert_eq!(f.ok("done", request)["repeat"], true);
    }
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"].as_array().unwrap().len(), 1);
    assert_eq!(task["unread"][0]["text"], "Pine it is");
}

#[test]
fn a_report_that_waits_survives_a_repeat_that_did_not_get_through() {
    let mut f = Fixture::new();
    let task = f.change("add", json!({ "title": "Frames", "brief": true }));
    let item = f.hub.entries()[0].id;
    let done = json!({ "task": task["ref"], "report": "Oak it is", "key": "k1" });
    f.hub.next("projects_write", Came::Waiting);
    assert_eq!(f.code("done", done.clone()), "waiting");
    f.hub.decide();
    f.hub.next("projects_write", Came::NotAllowed);
    assert_eq!(f.code("done", done), "missing_permission");
    pass(&mut f, item);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"][0]["text"], "Oak it is");
}

#[test]
fn repeating_an_earlier_done_does_not_make_its_report_the_latest() {
    let mut f = Fixture::new();
    let (item, first) = waiting_report(&mut f, None);
    let task = f.show(&json!({ "id": 1 }));
    let later = json!({ "task": task["ref"], "report": "Pine it is", "key": "other" });
    f.hub.next("projects_write", Came::Waiting);
    assert_eq!(f.code("done", later), "waiting");
    let mut first = first;
    first["task"] = task["ref"].clone();
    first.as_object_mut().unwrap().remove("hold");
    assert_eq!(f.code("done", first), "waiting");
    pass(&mut f, item);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"][0]["text"], "Pine it is");
}

#[test]
fn a_report_under_a_key_whose_answer_is_no_longer_kept_is_given() {
    let mut f = Fixture::new();
    let task = f.change("add", json!({ "title": "Frames", "brief": true }));
    let later = json!({ "task": task["ref"], "at": "+1d", "key": "k1" });
    let task = f.change("edit", later);
    let item = f.hub.entries()[0].id;
    f.clock("2027-02-21T09:00+09:00");
    f.hub.next("projects_write", Came::Waiting);
    let done = json!({ "task": task["ref"], "report": "Oak it is", "key": "k1" });
    assert_eq!(f.code("done", done), "waiting");
    f.hub.alter(item, |one| one.status = Some("Done".into()));
    f.clock("2027-02-21T09:05+09:00");
    assert!(f.follow().is_changed);
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["unread"][0]["text"], "Oak it is");
}
