use crate::fixture::{Fixture, code};
use crate::hub::Came;
use serde_json::json;

#[test]
fn a_new_task_becomes_an_item_on_the_board() {
    let f = Fixture::new();
    let task = f.change(
        "add",
        json!({
            "title": "Confirm the gallery pickup", "why": "The proofs must leave on Thursday",
            "next": "Ask the gallery for a time", "waits_for": "a reply", "at": "+1d",
            "flow": "gate:studio/C1/1.5",
        }),
    );
    let entries = f.hub.entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].title, "Confirm the gallery pickup");
    assert_eq!(
        entries[0].body,
        "The proofs must leave on Thursday\n\n## Next step\n\nAsk the gallery for a time"
    );
    assert_eq!(entries[0].status.as_deref(), Some("Todo"));
    assert_eq!(task["title"], "Confirm the gallery pickup");
    assert_eq!(task["why"], "The proofs must leave on Thursday");
    assert_eq!(task["next"], "Ask the gallery for a time");
    assert_eq!(task["waits_for"], "a reply");
    assert_eq!(task["state"], "later");
    assert_eq!(task["flow"], "gate:studio/C1/1.5");
    assert_eq!(task["item"]["stage"], "not_started");
    assert_eq!(
        task["item"]["url"],
        "https://github.example/rin/desk/issues/1"
    );
    assert_eq!(f.show(&task)["ref"], task["ref"]);
}

#[test]
fn a_new_item_goes_into_the_column_the_settings_name() {
    let mut f = Fixture::new();
    f.project.columns.not_started = "Backlog".into();
    // The board has no such column, so naming it would fail.
    assert_eq!(
        f.code("add", json!({ "title": "Buy glue", "brief": true })),
        "tracker_failed"
    );
    f.project.columns.not_started = "Todo".into();
    f.change("add", json!({ "title": "Buy glue", "brief": true }));
}

#[test]
fn what_is_wrong_with_a_request_is_said_before_anything_goes_out() {
    let f = Fixture::new();
    for request in [
        json!({ "title": "Buy glue" }),
        json!({ "title": "Buy\nglue", "brief": true }),
        json!({ "title": "Buy glue", "brief": true, "at": "soon" }),
    ] {
        assert_eq!(f.code("add", request), "malformed_request");
    }
    assert!(f.hub.called().is_empty());
    let task = f.add();
    f.hub.called();
    assert_eq!(
        f.code("edit", json!({ "task": task["ref"], "stage": "done" })),
        "malformed_request"
    );
    assert_eq!(
        f.code("edit", json!({ "task": "1@9", "next": "Call" })),
        "stale_version"
    );
    assert!(!f.hub.called().iter().any(|call| call.contains("write")));
}

#[test]
fn without_a_repository_nothing_can_be_added() {
    let mut f = Fixture::new();
    f.project.repository = None;
    assert_eq!(
        f.code("add", json!({ "title": "Buy glue", "brief": true })),
        "invalid_configuration"
    );
}

#[test]
fn an_edit_changes_the_item_and_leaves_the_rest_of_it_alone() {
    let f = Fixture::new();
    let id = f.hub.put("Frames", "From the shop.\r\n\r\n- oak", None);
    f.follow();
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["why"], "From the shop.\n\n- oak");
    let edited = f.change(
        "edit",
        json!({ "task": task["ref"], "next": "Measure them" }),
    );
    assert_eq!(
        f.hub.entry(id).body,
        "From the shop.\n\n- oak\n\n## Next step\n\nMeasure them"
    );
    assert_eq!(edited["next"], "Measure them");
    assert_ne!(edited["ref"], task["ref"]);
    let edited = f.change(
        "edit",
        json!({ "task": edited["ref"], "title": "Oak frames" }),
    );
    assert_eq!(f.hub.entry(id).title, "Oak frames");
    assert_eq!(edited["why"], "From the shop.\n\n- oak");
    // What only concerns the work on it goes nowhere.
    f.hub.called();
    f.change("edit", json!({ "task": edited["ref"], "at": "+2d" }));
    assert!(f.hub.called().is_empty());
}

#[test]
fn an_item_moves_on_the_board_and_ends_there() {
    let f = Fixture::new();
    let task = f.add();
    let id = f.hub.entries()[0].id;
    let moved = f.change(
        "edit",
        json!({ "task": task["ref"], "stage": "in_progress" }),
    );
    assert_eq!(f.hub.entry(id).status.as_deref(), Some("In Progress"));
    assert_eq!(moved["item"]["stage"], "in_progress");
    let done = f.change(
        "done",
        json!({ "task": moved["ref"], "report": "They come on Wednesday" }),
    );
    assert_eq!(f.hub.entry(id).status.as_deref(), Some("Done"));
    assert_eq!(done["state"], "done");
    assert_eq!(done["item"]["stage"], "done");
    assert_eq!(done["unread"][0]["text"], "They come on Wednesday");
    let open = f.change("reopen", json!({ "task": done["ref"] }));
    assert_eq!(f.hub.entry(id).status.as_deref(), Some("Todo"));
    assert_eq!(open["state"], "due");
}

#[test]
fn a_dropped_task_leaves_the_item_to_others() {
    let f = Fixture::new();
    let id = f.hub.put("Frames", "", Some("In Progress"));
    f.follow();
    let task = f.show(&json!({ "id": 1 }));
    f.hub.called();
    let dropped = f.change("drop", json!({ "task": task["ref"] }));
    assert_eq!(dropped["state"], "dropped");
    assert!(f.hub.called().is_empty());
    assert_eq!(f.hub.entry(id).status.as_deref(), Some("In Progress"));
    assert!(f.follow().came.is_empty());
    assert!(f.due().is_empty());
    let open = f.change("reopen", json!({ "task": dropped["ref"] }));
    assert_eq!(open["state"], "due");
    assert_eq!(f.hub.entry(id).status.as_deref(), Some("In Progress"));
}

#[test]
fn a_comment_goes_to_the_item_and_gives_the_task_no_new_version() {
    let f = Fixture::new();
    let task = f.add();
    let id = f.hub.entries()[0].id;
    let after = f.change(
        "comment",
        json!({ "task": "1", "text": "They open at ten" }),
    );
    assert_eq!(after["ref"], task["ref"]);
    let comments = f.hub.entry(id).comments;
    assert_eq!(comments, [("rin".into(), "They open at ten".into())]);
    let shown = f.ok("show", json!({ "task": "1" }));
    let comment = &shown["comments"][0];
    assert_eq!(comment["text"], "They open at ten");
    assert_eq!(comment["by"], "rin");
    // The history tells that there was one, and not what it said.
    let log = shown["log"].as_array().unwrap();
    assert_eq!(log[1]["event"], "comment");
    assert!(!log.iter().any(|one| one.to_string().contains("ten")));
}

#[test]
fn work_on_an_item_stays_here() {
    let f = Fixture::new();
    let task = f.add();
    f.hub.called();
    let held = f.change("hold", json!({ "task": task["ref"], "until": "+1h" }));
    let hold = &held["hold"]["id"];
    let asked = f.change(
        "ask",
        json!({ "task": held["ref"], "hold": hold, "question": "Matte or gloss?",
                "note": "Asked the gallery" }),
    );
    assert_eq!(asked["state"], "asking");
    let answered = f.change("answer", json!({ "task": asked["ref"], "answer": "Matte" }));
    assert_eq!(answered["state"], "due");
    assert!(f.hub.called().is_empty());
    assert!(f.hub.entries()[0].comments.is_empty());
}

#[test]
fn a_release_can_leave_the_next_step_on_the_board() {
    let f = Fixture::new();
    let task = f.add();
    let held = f.change("hold", json!({ "task": task["ref"], "until": "+1h" }));
    let hold = &held["hold"]["id"];
    let free = f.change(
        "release",
        json!({ "task": held["ref"], "hold": hold, "next": "Call them", "at": "+1d" }),
    );
    assert_eq!(free["next"], "Call them");
    assert_eq!(free["attempts"], 0, "the work moved");
    let body = f.hub.entries()[0].body.clone();
    assert!(body.ends_with("## Next step\n\nCall them"), "{body}");
}

#[test]
fn what_waits_for_the_person_changes_nothing_here_and_goes_on_under_its_key() {
    let f = Fixture::new();
    let task = f.add();
    let request = json!({ "task": task["ref"], "report": "Settled" });
    f.hub.next("projects_write", Came::Waiting);
    let waits = f.call("done", request.clone());
    assert_eq!(code(&waits), "waiting");
    assert_eq!(waits["error"]["call"], "c7");
    assert_eq!(f.show(&task), task);
    f.hub.decide();
    let mut again = request;
    again["key"] = waits["error"]["key"].clone();
    assert_eq!(f.change("done", again)["state"], "done");
    assert_eq!(f.hub.entries()[0].status.as_deref(), Some("Done"));
}

#[test]
fn an_item_half_made_is_finished_and_not_made_twice() {
    let f = Fixture::new();
    let request = json!({ "title": "Buy glue", "brief": true, "key": "k1" });
    f.hub.next("projects_write", Came::Waiting);
    let waits = f.call("add", request.clone());
    assert_eq!(code(&waits), "waiting");
    assert_eq!(waits["error"]["key"], "k1");
    assert!(f.hub.entries().is_empty());
    // The person let it pass.
    f.hub.decide();
    let task = f.change("add", request.clone());
    assert_eq!(f.hub.entries().len(), 1);
    let again = f.ok("add", request);
    assert_eq!(again["repeat"], true);
    assert_eq!(again["task"]["id"], task["id"]);
    assert_eq!(f.hub.entries().len(), 1);
}

#[test]
fn how_a_step_ended_is_told_apart() {
    for (came, expected) in [
        (Came::Stopped, "refused"),
        (Came::Failed, "tracker_failed"),
        (Came::Unknown, "outcome_unknown"),
        (Came::NotAllowed, "missing_permission"),
    ] {
        let f = Fixture::new();
        let task = f.add();
        f.hub.next("projects_write", came);
        assert_eq!(f.code("done", json!({ "task": task["ref"] })), expected);
        assert_eq!(f.show(&task), task);
    }
}

#[test]
fn a_change_somebody_made_on_the_board_makes_what_was_read_old() {
    let f = Fixture::new();
    let task = f.add();
    let id = f.hub.entries()[0].id;
    f.hub
        .alter(id, |one| one.body = "It moved to Friday".into());
    let edit = |task: &serde_json::Value| json!({ "task": task["ref"], "next": "Call" });
    assert_eq!(f.code("edit", edit(&task)), "stale_version");
    assert_eq!(f.hub.entry(id).body, "It moved to Friday");
    let now = f.show(&task);
    assert_eq!(now["why"], "It moved to Friday");
    assert_ne!(now["ref"], task["ref"]);
    f.change("edit", edit(&now));
}

#[test]
fn a_draft_moves_but_takes_no_words() {
    let f = Fixture::new();
    let id = f.hub.enter("DraftIssue", "Frames", "", None);
    f.follow();
    let task = f.show(&json!({ "id": 1 }));
    assert_eq!(task["title"], "Frames");
    let edit = json!({ "task": task["ref"], "next": "Measure them" });
    assert_eq!(f.code("edit", edit), "unsupported_by_item");
    let comment = json!({ "task": "1", "text": "Oak" });
    assert_eq!(f.code("comment", comment), "unsupported_by_item");
    f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(f.hub.entry(id).status.as_deref(), Some("Done"));
}

#[test]
fn an_item_does_not_repeat() {
    let f = Fixture::new();
    let task = f.add();
    let edit = json!({ "task": task["ref"], "every": "day", "at": "+1d" });
    assert_eq!(f.code("edit", edit), "unsupported_by_item");
}

/// What the first step wrote is the caller's own and nobody else's change.
#[test]
fn a_change_goes_on_after_only_its_words_were_written() {
    let f = Fixture::new();
    let task = f.add();
    let request = json!({ "task": task["ref"], "title": "Dry them all", "stage": "in_progress", "key": "k1" });
    f.hub.next("projects_write", Came::Waiting);
    assert_eq!(code(&f.call("edit", request.clone())), "waiting");
    let entry = f.hub.entries().remove(0);
    assert_eq!(entry.title, "Dry them all");
    assert_eq!(entry.status.as_deref(), Some("Todo"));
    assert_eq!(f.show(&task)["ref"], task["ref"]);
    f.hub.decide();
    let edited = f.change("edit", request);
    assert_eq!(edited["title"], "Dry them all");
    assert_eq!(edited["item"]["stage"], "in_progress");
}

#[test]
fn words_half_a_change_wrote_are_new_to_another_caller() {
    let f = Fixture::new();
    let task = f.add();
    let request = json!({ "task": task["ref"], "title": "Dry them all", "stage": "in_progress" });
    f.hub.next("projects_write", Came::Waiting);
    assert_eq!(code(&f.call("edit", request)), "waiting");
    let other = json!({ "task": task["ref"], "title": "Dry some" });
    assert_eq!(code(&f.call("edit", other)), "stale_version");
    assert_eq!(f.hub.entries()[0].title, "Dry them all");
}

#[test]
fn a_title_that_changed_since_the_item_came_up_is_not_written_over() {
    let f = Fixture::new();
    let id = f.hub.put("Dry the proofs", "", Some("Todo"));
    f.follow();
    let listed = f.call("list", json!({}))["tasks"][0].clone();
    f.hub.alter(id, |one| one.title = "Dry the prints".into());
    let edit = json!({ "task": listed["ref"], "title": "Dry all proofs" });
    assert_eq!(code(&f.call("edit", edit)), "stale_version");
    assert_eq!(f.hub.entry(id).title, "Dry the prints");
}

#[test]
fn what_the_service_leaves_out_of_words_is_no_change_of_somebody_s() {
    let f = Fixture::new();
    for (title, shown) in [
        ("Frames < 3 & > 1", "Frames < 3 & > 1"),
        ("R&amp;D of &lt;Glue&gt;", "R&D of <Glue>"),
        ("Read <Glue> twice", "Read  twice"),
        ("Glue\u{200b} &amp;lt; oak", "Glue &lt; oak"),
    ] {
        let add = json!({ "title": title, "why": "Oak\u{200b}\u{ad}", "next": "Ask" });
        let task = f.change("add", add);
        let there = f.show(&task);
        assert_eq!(there["title"], shown);
        assert_eq!(there["ref"], task["ref"], "{title}");
        let edit = json!({ "task": task["ref"], "next": "Ask\u{feff} again" });
        let edited = f.change("edit", edit);
        assert_eq!(f.show(&task)["ref"], edited["ref"], "{title}");
    }
}

#[test]
fn a_change_of_what_only_looks_like_a_tag_or_joins_a_sign_is_noticed() {
    for (before, after) in [
        (("Use &lt;old&gt;", "Oak"), ("Use &lt;new&gt;", "Oak")),
        (
            ("Frames", "\u{1f469}\u{200d}\u{1f4bb}"),
            ("Frames", "\u{1f469}\u{1f4bb}"),
        ),
    ] {
        let f = Fixture::new();
        let id = f.hub.put(before.0, before.1, None);
        f.follow();
        let task = f.show(&json!({ "id": 1 }));
        f.hub.alter(id, |one| {
            (one.title, one.body) = (after.0.into(), after.1.into());
        });
        let edit = json!({ "task": task["ref"], "title": "Glue" });
        assert_eq!(f.code("edit", edit), "stale_version");
    }
}
