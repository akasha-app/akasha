use crate::fixture::{Fixture, text};
use akasha::tasks::{Moment, Tasks};
use serde_json::{Value, json};
use std::sync::Barrier;

#[test]
fn a_held_task_is_not_due_and_not_taken_by_a_second_run() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.change(
        "hold",
        json!({ "task": task["ref"], "until": "+30m", "by": "run-a" }),
    );
    assert_eq!(held["state"], "held");
    assert_eq!(held["hold"]["by"], "run-a");
    assert_eq!(held["hold"]["until"], "2026-12-21T00:30:00Z");
    assert!(f.due().is_empty());
    // With the version it read before, and with the current one.
    for version in [&task, &held] {
        assert_eq!(
            f.code("hold", json!({ "task": version["ref"], "until": "+30m" })),
            "held"
        );
    }
}

#[test]
fn a_run_that_dies_leaves_the_task_due_when_its_time_passes() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let before = f.due_ids();
    let held = f.hold(&task, "+30m");
    f.clock("2026-12-21T09:29:59+09:00");
    assert!(f.due().is_empty());
    f.clock("2026-12-21T09:30+09:00");
    let due = f.due();
    assert_eq!(due[0]["reason"], "hold_expired");
    assert_eq!(due[0]["since"], "2026-12-21T00:30:00Z");
    assert_eq!(due[0]["attempts"], 1);
    assert_ne!(text(&due[0]["id"]), before[0]);
    assert_eq!(f.due(), due);
    assert_eq!(f.show(&held)["state"], "due");
    assert_eq!(
        f.hold(&held, "+30m")["hold"]["until"],
        "2026-12-21T01:00:00Z"
    );
}

#[test]
fn every_expired_hold_has_an_identity_of_its_own() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let mut seen = f.due_ids();
    let mut task = f.hold(&task, "+1h");
    for hour in 10..13 {
        f.clock(&format!("2026-12-21T{hour}:00+09:00"));
        let id = f.due_ids().remove(0);
        assert!(!seen.contains(&id), "{id} was used before");
        seen.push(id);
        task = f.hold(&task, "+1h");
    }
}

#[test]
fn only_the_holder_finishes_releases_or_asks_while_the_hold_lasts() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let task = held["ref"].clone();
    for hold in [None, Some("1.99")] {
        for (op, mut request) in [
            ("done", json!({ "task": task })),
            ("ask", json!({ "task": task, "question": "Which one?" })),
            ("release", json!({ "task": task, "hold": "1.99" })),
        ] {
            if let Some(hold) = hold {
                request["hold"] = json!(hold);
            }
            assert_eq!(f.code(op, request), "held", "{op}");
        }
    }
    let done = f.change("done", json!({ "task": task, "hold": held["hold"]["id"] }));
    assert_eq!(done["state"], "done");
}

#[test]
fn a_release_leaves_the_next_step_and_the_time_to_look_again() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let open = f.change(
        "release",
        json!({
            "task": held["ref"], "hold": held["hold"]["id"], "at": "2026-12-28",
            "next": "Ask again", "waits_for": "the gallery",
        }),
    );
    assert_eq!(open["state"], "later");
    assert_eq!(open["hold"], Value::Null);
    assert_eq!(open["at"], "2026-12-27T15:00:00Z");
    assert_eq!(open["next"], "Ask again");
    assert_eq!(open["waits_for"], "the gallery");
}

#[test]
fn a_release_without_a_time_goes_back_to_the_old_one() {
    let mut f = Fixture::new();
    let due = f.add(json!({}));
    let before = f.due_ids();
    let later = f.add(json!({ "at": "2026-12-28" }));
    for task in [&due, &later] {
        let held = f.hold(task, "+30m");
        f.change(
            "release",
            json!({ "task": held["ref"], "hold": held["hold"]["id"] }),
        );
    }
    assert_eq!(f.show(&later)["state"], "later");
    // Due again is news to a caller that already saw it due.
    let after = f.due_ids();
    assert_eq!(after.len(), 1);
    assert_ne!(after, before);
}

#[test]
fn a_late_run_can_still_finish_until_another_takes_the_task() {
    let mut f = Fixture::new();
    for taken in [false, true] {
        f.clock("2026-12-21T09:00+09:00");
        let task = f.add(json!({}));
        let held = f.hold(&task, "+30m");
        f.clock("2026-12-21T10:00+09:00");
        let finish = json!({ "task": held["ref"], "hold": held["hold"]["id"] });
        if taken {
            let other = f.hold(&held, "+30m");
            assert_eq!(f.code("done", finish.clone()), "held");
            f.change(
                "release",
                json!({ "task": other["ref"], "hold": other["hold"]["id"] }),
            );
            assert_eq!(f.code("done", finish), "hold_lost");
        } else {
            assert_eq!(f.change("done", finish)["state"], "done");
        }
    }
}

#[test]
fn a_hold_can_be_prolonged_by_its_holder() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let longer = f.change(
        "hold",
        json!({ "task": held["ref"], "hold": held["hold"]["id"], "until": "+2h" }),
    );
    assert_eq!(longer["hold"]["until"], "2026-12-21T02:00:00Z");
    assert_eq!(longer["attempts"], 1);
    // The old hold may have been reported as run out, so the new one must
    // not run out under the same identity.
    assert_ne!(longer["hold"]["id"], held["hold"]["id"]);
    f.clock("2026-12-21T10:00+09:00");
    assert!(f.due().is_empty());
}

#[test]
fn a_hold_needs_a_time_to_come() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    for until in ["now", "never", "+0m", "2026-12-21T09:00", "2026-12-20"] {
        assert_eq!(
            f.code("hold", json!({ "task": task["ref"], "until": until })),
            "malformed_request",
            "{until}"
        );
    }
    assert_eq!(
        f.code("hold", json!({ "task": task["ref"] })),
        "malformed_request"
    );
}

#[test]
fn a_task_that_is_not_due_can_be_held() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-28" }));
    assert_eq!(f.hold(&task, "+30m")["state"], "held");
}

#[test]
fn the_person_can_edit_or_drop_a_held_task_and_the_run_notices() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let edited = f.change("edit", json!({ "task": held["ref"], "next": "Write" }));
    assert_eq!(edited["state"], "held");
    assert_eq!(edited["hold"], held["hold"]);
    let release = |task: &Value| json!({ "task": task["ref"], "hold": held["hold"]["id"] });
    assert_eq!(f.code("release", release(&held)), "stale_version");
    let dropped = f.change("drop", json!({ "task": edited["ref"] }));
    assert_eq!(dropped["hold"], Value::Null);
    assert_eq!(f.code("release", release(&edited)), "closed");
}

#[test]
fn postponing_a_task_whose_hold_ran_out_settles_it() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    f.clock("2026-12-21T10:00+09:00");
    let later = f.change("edit", json!({ "task": held["ref"], "at": "+1d" }));
    assert_eq!(later["state"], "later");
    assert!(f.due().is_empty());
}

#[test]
fn a_new_time_does_not_end_a_hold() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let edited = f.change("edit", json!({ "task": held["ref"], "at": "now" }));
    assert_eq!(edited["state"], "held");
    assert!(f.due().is_empty());
}

#[test]
fn attempts_count_holds_until_the_task_moves() {
    let moves = [
        ("release", json!({ "next": "Call them" })),
        ("release", json!({ "waits_for": "a reply" })),
        ("release", json!({ "at": "+1d" })),
        ("release", json!({ "at": "never" })),
        ("ask", json!({ "question": "Which day?" })),
    ];
    let stays = [
        ("release", json!({})),
        ("release", json!({ "note": "No luck" })),
        ("release", json!({ "at": "now" })),
        ("release", json!({ "next": "Ask the gallery for a time" })),
    ];
    for (expected, cases) in [(0, moves.to_vec()), (2, stays.to_vec())] {
        for (op, extra) in cases {
            let mut f = Fixture::new();
            let task = f.add(json!({}));
            let held = f.hold(&task, "+30m");
            f.clock("2026-12-21T10:00+09:00");
            let held = f.hold(&held, "+30m");
            assert_eq!(held["attempts"], 2);
            let mut request = json!({ "task": held["ref"], "hold": held["hold"]["id"] });
            crate::fixture::merge(&mut request, extra.clone());
            assert_eq!(f.change(op, request)["attempts"], expected, "{op} {extra}");
        }
    }
}

#[test]
fn runs_that_reach_for_a_task_at_the_same_instant_get_one_hold_and_clear_refusals() {
    const RUNS: usize = 8;
    let dir = tempfile::tempdir().unwrap();
    let request = |request: Value| request.as_object().unwrap().clone();
    let mut tasks = Tasks::open(dir.path()).unwrap();
    for round in 1..=10 {
        let added = request(json!({ "title": "Contested", "brief": true }));
        tasks.handle("add", added, Moment::current).unwrap();
        let start = Barrier::new(RUNS);
        let outcomes: Vec<&str> = std::thread::scope(|scope| {
            let runs: Vec<_> = (0..RUNS)
                .map(|_| {
                    scope.spawn(|| {
                        let mut tasks = Tasks::open(dir.path()).unwrap();
                        let hold = json!({ "task": format!("{round}@1"), "until": "+1h" });
                        start.wait();
                        match tasks.handle("hold", request(hold), Moment::current) {
                            Ok(_) => "won",
                            Err(error) => error.code(),
                        }
                    })
                })
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        let count = |wanted| outcomes.iter().filter(|code| **code == wanted).count();
        assert_eq!((count("won"), count("held")), (1, RUNS - 1), "{outcomes:?}");
    }
}

#[test]
fn postponing_again_and_again_without_a_change_is_counted() {
    let mut f = Fixture::new();
    let mut task = f.add(json!({}));
    let mut release = |f: &mut Fixture, extra: Value| {
        let held = f.hold(&task, "+30m");
        let mut request = json!({ "task": held["ref"], "hold": held["hold"]["id"] });
        crate::fixture::merge(&mut request, extra);
        task = f.change("release", request);
        task.clone()
    };
    assert_eq!(release(&mut f, json!({ "at": "+1d" }))["postponed"], 1);
    let again = json!({ "at": "+2d", "note": "Nothing yet" });
    assert_eq!(release(&mut f, again)["postponed"], 2);
    // A run that gave the task back still due did not postpone it.
    assert_eq!(release(&mut f, json!({ "at": "now" }))["postponed"], 2);
    assert_eq!(f.due()[0]["postponed"], 2);
    let moved = json!({ "at": "+1d", "next": "Call them" });
    assert_eq!(release(&mut f, moved)["postponed"], 0);
    assert_eq!(release(&mut f, json!({ "at": "never" }))["postponed"], 1);
    let held = f.show(&json!({ "id": 1 }));
    let asking = f.change("ask", json!({ "task": held["ref"], "question": "Go on?" }));
    assert_eq!(asking["postponed"], 0);
}

#[test]
fn the_person_moving_the_time_does_not_count_as_postponing() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let task = f.change("edit", json!({ "task": task["ref"], "at": "+1d" }));
    assert_eq!(task["postponed"], 0);
}

#[test]
fn a_run_that_names_its_hold_in_an_edit_learns_when_it_lost_the_task() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let edit = |task: &Value, hold: &Value| json!({ "task": task["ref"], "next": "Call", "hold": hold["hold"]["id"] });
    let edited = f.change("edit", edit(&held, &held));
    assert_eq!(edited["hold"], held["hold"]);
    f.clock("2026-12-21T10:00+09:00");
    let other = f.hold(&edited, "+30m");
    assert_eq!(f.code("edit", edit(&other, &held)), "held");
    f.clock("2026-12-21T11:00+09:00");
    assert_eq!(f.code("edit", edit(&other, &held)), "hold_lost");
    let only = json!({ "task": other["ref"], "hold": other["hold"]["id"] });
    assert_eq!(f.code("edit", only), "malformed_request");
}

#[test]
fn naming_the_time_the_task_already_has_is_not_movement() {
    let mut f = Fixture::new();
    let task = f.add(json!({ "at": "2026-12-28" }));
    let held = f.hold(&task, "+30m");
    let open = f.change(
        "release",
        json!({ "task": held["ref"], "hold": held["hold"]["id"], "at": "2026-12-28" }),
    );
    assert_eq!(open["attempts"], 1);
    assert_eq!(open["postponed"], 0);
}

#[test]
fn the_time_of_a_change_is_read_after_waiting_for_others() {
    let dir = tempfile::tempdir().unwrap();
    let mut tasks = Tasks::open(dir.path()).unwrap();
    let add = json!({ "title": "Contested", "brief": true });
    let mut alone = false;
    tasks
        .handle("add", add.as_object().unwrap().clone(), || {
            // Nobody else can write any more, so the waiting is over.
            let other = rusqlite::Connection::open(dir.path().join("task.sqlite3")).unwrap();
            other.busy_timeout(std::time::Duration::ZERO).unwrap();
            alone = other.execute_batch("BEGIN IMMEDIATE").is_err();
            Moment::current()
        })
        .unwrap();
    assert!(alone);
}

#[test]
fn bringing_a_task_forward_does_not_count_as_postponing() {
    for (before, after, expected) in [
        ("2026-12-28", "2026-12-27", 0),
        ("never", "2026-12-27", 0),
        ("2026-12-28", "2026-12-29", 1),
        ("2026-12-28", "never", 1),
    ] {
        let mut f = Fixture::new();
        let task = f.add(json!({ "at": before }));
        let held = f.hold(&task, "+30m");
        let open = f.change(
            "release",
            json!({ "task": held["ref"], "hold": held["hold"]["id"], "at": after }),
        );
        assert_eq!(open["postponed"], expected, "{before} {after}");
    }
}
