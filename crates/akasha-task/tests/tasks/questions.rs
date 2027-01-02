use crate::fixture::Fixture;
use serde_json::{Value, json};

#[test]
fn a_question_lets_the_task_rest_until_it_is_answered() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let held = f.hold(&task, "+30m");
    let asking = f.change(
        "ask",
        json!({
            "task": held["ref"], "hold": held["hold"]["id"],
            "question": "Matte or gloss?", "next": "Order in the finish chosen",
        }),
    );
    assert_eq!(asking["state"], "asking");
    assert_eq!(asking["question"], "Matte or gloss?");
    assert_eq!(asking["hold"], Value::Null);
    f.clock("2027-06-01T09:00+09:00");
    assert!(f.due().is_empty());

    let answered = f.change(
        "answer",
        json!({ "task": asking["ref"], "answer": "Matte" }),
    );
    assert_eq!(answered["state"], "due");
    assert_eq!(answered["question"], "Matte or gloss?");
    assert_eq!(answered["answer"], "Matte");
    let due = f.due();
    assert_eq!(due[0]["reason"], "answered");
    assert_eq!(due[0]["since"], "2027-06-01T00:00:00Z");
}

#[test]
fn an_unanswered_question_can_come_up_again_at_a_time() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    f.change(
        "ask",
        json!({ "task": task["ref"], "question": "Which day?", "at": "+3d" }),
    );
    assert!(f.due().is_empty());
    f.clock("2026-12-24T09:00+09:00");
    assert_eq!(f.due()[0]["reason"], "time");
    assert_eq!(f.show(&task)["question"], "Which day?");
}

#[test]
fn only_an_open_question_can_be_answered() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let answer = |task: &Value| json!({ "task": task["ref"], "answer": "Yes" });
    assert_eq!(f.code("answer", answer(&task)), "no_question");
    let asking = f.change("ask", json!({ "task": task["ref"], "question": "Now?" }));
    let answered = f.change("answer", answer(&asking));
    assert_eq!(f.code("answer", answer(&answered)), "no_question");
}

#[test]
fn a_second_question_replaces_the_first_and_its_answer() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let task = f.change("ask", json!({ "task": task["ref"], "question": "Matte?" }));
    let task = f.change("answer", json!({ "task": task["ref"], "answer": "Yes" }));
    let task = f.change("ask", json!({ "task": task["ref"], "question": "A3?" }));
    assert_eq!(task["state"], "asking");
    assert_eq!(task["question"], "A3?");
    assert_eq!(task["answer"], Value::Null);
}

#[test]
fn an_answer_during_a_hold_reaches_the_run_that_holds_the_task() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let asking = f.change("ask", json!({ "task": task["ref"], "question": "Now?" }));
    let held = f.hold(&asking, "+30m");
    let answered = f.change("answer", json!({ "task": held["ref"], "answer": "Yes" }));
    assert_eq!(answered["state"], "held");
    let release = |task: &Value| json!({ "task": task["ref"], "hold": held["hold"]["id"] });
    assert_eq!(f.code("release", release(&held)), "stale_version");
    f.change("release", release(&answered));
    assert_eq!(f.due()[0]["reason"], "answered");
}

#[test]
fn giving_up_on_a_task_is_asking_about_it_and_the_answer_starts_anew() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let mut task = f.hold(&task, "+1h");
    for hour in [10, 11] {
        f.clock(&format!("2026-12-21T{hour}:00+09:00"));
        task = f.hold(&task, "+1h");
    }
    f.clock("2026-12-21T12:00+09:00");
    assert_eq!(f.due()[0]["attempts"], 3);
    let asking = f.change(
        "ask",
        json!({ "task": task["ref"], "question": "Three attempts failed. Go on?", "by": "starter" }),
    );
    assert!(f.due().is_empty());
    let answered = f.change(
        "answer",
        json!({ "task": asking["ref"], "answer": "Call them" }),
    );
    assert_eq!(answered["state"], "due");
    assert_eq!(answered["attempts"], 0);
}

#[test]
fn a_task_that_is_done_has_no_question_left_to_answer_when_it_is_reopened() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let task = f.change("ask", json!({ "task": task["ref"], "question": "Now?" }));
    let done = f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(done["question"], Value::Null);
    let open = f.change("reopen", json!({ "task": done["ref"], "at": "+1d" }));
    assert_eq!(open["state"], "later");
    let answer = json!({ "task": open["ref"], "answer": "Yes" });
    assert_eq!(f.code("answer", answer), "no_question");
    assert_eq!(f.log(&open)[1]["text"], "Now?");
}

#[test]
fn a_question_is_listed_as_unanswered_until_somebody_answers_it() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    f.add(json!({ "title": "Another" }));
    let unanswered = |now: &str, f: &mut Fixture| {
        f.clock(now);
        let tasks = f.ok("list", json!({ "unanswered": true }))["tasks"].take();
        let tasks = tasks.as_array().unwrap().clone();
        let told = tasks
            .iter()
            .map(|task| crate::fixture::text(&task["state"]));
        told.collect::<Vec<_>>()
    };
    let asked = json!({ "task": task["ref"], "question": "Which day?", "at": "+3d" });
    let asked = f.change("ask", asked);
    assert_eq!(unanswered("2026-12-21T09:00+09:00", &mut f), ["asking"]);
    assert_eq!(unanswered("2026-12-25T09:00+09:00", &mut f), ["due"]);
    let held = f.hold(&asked, "+1h");
    assert_eq!(unanswered("2026-12-25T09:00+09:00", &mut f), ["held"]);
    f.change("answer", json!({ "task": held["ref"], "answer": "Friday" }));
    assert!(unanswered("2026-12-25T09:00+09:00", &mut f).is_empty());
}

#[test]
fn a_question_of_a_dropped_task_waits_for_nobody() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let asked = f.change("ask", json!({ "task": task["ref"], "question": "Now?" }));
    f.change("drop", json!({ "task": asked["ref"] }));
    let all = json!({ "unanswered": true, "state": "all" });
    for request in [json!({ "unanswered": true }), all] {
        assert_eq!(f.ok("list", request)["tasks"], json!([]));
    }
}

#[test]
fn each_question_has_a_name_of_its_own_and_the_time_it_was_asked() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    assert_eq!(task["asked"], Value::Null);
    let first = f.change("ask", json!({ "task": task["ref"], "question": "Which?" }));
    assert_eq!(first["asked"]["at"], first["updated"]);
    let edited = f.change("edit", json!({ "task": first["ref"], "next": "Order" }));
    assert_eq!(edited["asked"], first["asked"]);
    let second = f.change(
        "ask",
        json!({ "task": edited["ref"], "question": "Which?" }),
    );
    assert_ne!(second["asked"]["id"], first["asked"]["id"]);
    let done = f.change(
        "done",
        json!({ "task": second["ref"], "report": "Ordered." }),
    );
    assert_eq!(done["asked"], Value::Null);
}
