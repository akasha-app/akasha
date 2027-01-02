use crate::fixture::Fixture;
use akasha_task::{Moment, Tasks};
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

/// A task that asks about two people at once.
fn asking_in_parts(f: &mut Fixture) -> Value {
    let task = f.add(json!({}));
    f.change(
        "ask",
        json!({
            "task": task["ref"], "question": "What about the two who were away?",
            "until": "+1d", "because": "The hall is paid then",
            "parts": [
                { "ask": "Rin", "choices": ["Another day", "Money back"], "advised": "Another day" },
                { "ask": "Mika" },
            ],
        }),
    )
}

#[test]
fn a_question_can_have_parts_with_choices() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    assert_eq!(
        asking["parts"],
        json!([
            { "id": "1", "ask": "Rin", "choices": ["Another day", "Money back"],
              "advised": "Another day", "answer": null },
            { "id": "2", "ask": "Mika", "choices": [], "advised": null, "answer": null },
        ])
    );
    let text = f.log(&asking)[1]["text"].as_str().unwrap().to_owned();
    for part in ["two who were away", "Rin", "Money back", "Mika"] {
        assert!(text.contains(part), "{text}");
    }
    let again = f.change(
        "ask",
        json!({ "task": asking["ref"], "question": "Which day?" }),
    );
    assert_eq!(again["parts"], json!([]));
}

/// As an earlier version wrote it, and as it still reads it.
#[test]
fn a_question_without_parts_is_stored_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let mut tasks = Tasks::open(dir.path()).unwrap();
    let mut call = |op: &'static str, request: Value| {
        let request = request.as_object().unwrap().clone();
        tasks.handle(op, request, Moment::current).unwrap()
    };
    call("add", json!({ "title": "Kiln", "brief": true }));
    call("ask", json!({ "task": "1@1", "question": "Which day?" }));
    let db = rusqlite::Connection::open(dir.path().join("task.sqlite3")).unwrap();
    let stored: String = db
        .query_row("SELECT body FROM tasks", [], |row| row.get(0))
        .unwrap();
    assert!(stored.contains("Which day?") && !stored.contains("parts"));
    let shown = call("show", json!({ "task": "1" }));
    assert_eq!(shown["task"]["parts"], json!([]));
    let answered = call("answer", json!({ "task": "1@2", "answer": "Friday" }));
    assert_eq!(answered["task"]["answer"], "Friday");
}

#[test]
fn an_answer_to_one_part_sets_the_task_going_while_the_rest_waits() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let asked = asking["asked"].clone();
    let some = f.change(
        "answer",
        json!({ "task": asking["ref"], "part": "1", "answer": "Money back" }),
    );
    assert_eq!(f.due()[0]["reason"], "answered");
    assert_eq!(some["parts"][0]["answer"], "Money back");
    assert_eq!((&some["answer"], &some["asked"]), (&Value::Null, &asked));
    assert_eq!(some["because"], "The hall is paid then");
    assert_eq!(
        f.ok("list", json!({ "unanswered": true }))["tasks"][0]["id"],
        some["id"]
    );

    // Whoever did what follows from it gives the task back, and it rests.
    let held = f.hold(&some, "+30m");
    let release = json!({ "task": held["ref"], "hold": held["hold"]["id"], "next": "Ask Mika" });
    let rests = f.change("release", release);
    assert_eq!(rests["state"], "asking");
    assert!(f.due().is_empty());

    let all = f.change(
        "answer",
        json!({ "task": rests["ref"], "part": "2", "answer": "Another day" }),
    );
    assert_eq!(all["answer"], "Rin: Money back\nMika: Another day");
    assert_eq!(f.due()[0]["reason"], "answered");
    assert_eq!(
        f.ok("list", json!({ "unanswered": true }))["tasks"],
        json!([])
    );
}

/// Whoever held it did not get to what follows from the answer.
#[test]
fn work_on_some_answers_that_was_not_done_comes_up_again() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let part = json!({ "task": asking["ref"], "part": "1", "answer": "Money back" });
    let mut some = f.change("answer", part);
    for attempts in 1..=2 {
        let held = f.hold(&some, "+30m");
        let release = json!({ "task": held["ref"], "hold": held["hold"]["id"], "again": true });
        some = f.change("release", release);
        assert_eq!(f.due()[0]["reason"], "answered");
        assert_eq!(some["attempts"], attempts);
    }
    let held = f.hold(&some, "+30m");
    f.change(
        "release",
        json!({ "task": held["ref"], "hold": held["hold"]["id"] }),
    );
    assert!(f.due().is_empty());
}

#[test]
fn an_answer_to_a_part_during_a_hold_makes_the_task_due_after_it() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let part =
        |task: &Value, part: &str| json!({ "task": task["ref"], "part": part, "answer": "Yes" });
    let some = f.change("answer", part(&asking, "1"));
    let held = f.hold(&some, "+30m");
    let all = f.change("answer", part(&held, "2"));
    f.change(
        "release",
        json!({ "task": all["ref"], "hold": held["hold"]["id"] }),
    );
    assert_eq!(f.due()[0]["reason"], "answered");
}

#[test]
fn several_parts_are_answered_at_once_or_the_question_as_a_whole() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let answers = json!([{ "part": "2", "answer": "Call her" }, { "part": "1", "answer": "No" }]);
    let all = f.change(
        "answer",
        json!({ "task": asking["ref"], "answers": answers }),
    );
    assert_eq!(all["answer"], "Rin: No\nMika: Call her");
    assert_eq!(f.log(&all)[2]["text"], "Rin: No\nMika: Call her");

    let asking = asking_in_parts(&mut f);
    let all = f.change(
        "answer",
        json!({ "task": asking["ref"], "answer": "Nothing for either" }),
    );
    assert_eq!(all["answer"], "Nothing for either");
    assert_eq!(all["parts"][0]["answer"], Value::Null);
}

#[test]
fn an_answer_names_parts_that_are_there_and_open() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let task = &asking["ref"];
    for (wrong, code) in [
        (
            json!({ "task": task, "part": "3", "answer": "Yes" }),
            "no_question",
        ),
        (json!({ "task": task, "part": "1" }), "malformed_request"),
        (json!({ "task": task, "answers": [] }), "malformed_request"),
        (
            json!({ "task": task, "answers": [{ "part": "1" }] }),
            "malformed_request",
        ),
        (
            json!({ "task": task, "answers": [{ "part": "1", "answer": " " }] }),
            "malformed_request",
        ),
        (
            json!({ "task": task, "answer": "x", "answers": [{ "part": "1", "answer": "x" }] }),
            "malformed_request",
        ),
        (
            json!({ "task": task, "answers": [{ "part": "1", "answer": "x" }, { "part": "1", "answer": "y" }] }),
            "no_question",
        ),
    ] {
        assert_eq!(f.code("answer", wrong.clone()), code, "{wrong}");
    }
    assert_eq!(
        f.show(&asking)["parts"],
        asking["parts"],
        "nothing was kept"
    );
    let some = f.change(
        "answer",
        json!({ "task": task, "part": "1", "answer": "Yes" }),
    );
    let twice = json!({ "task": some["ref"], "part": "1", "answer": "No" });
    assert_eq!(f.code("answer", twice), "no_question");
}

#[test]
fn parts_that_cannot_be_answered_are_refused() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    for parts in [
        json!([]),
        json!("Rin"),
        json!([{}]),
        json!([{ "ask": " " }]),
        json!([{ "ask": "Rin\nMika" }]),
        json!([{ "ask": "Rin", "choices": ["Yes", "Yes"] }]),
        json!([{ "ask": "Rin", "choices": [""] }]),
        json!([{ "ask": "Rin", "choices": ["Yes"], "advised": "No" }]),
        json!([{ "ask": "Rin", "advise": "No" }]),
        json!([{ "ask": "Rin", "beside": "work" }]),
    ] {
        let ask = json!({ "task": task["ref"], "question": "Now?", "parts": parts });
        assert_eq!(f.code("ask", ask), "malformed_request", "{parts}");
    }
}

fn beside(f: &mut Fixture, task: &Value, question: &str) -> Value {
    let ask = json!({ "task": task["ref"], "question": question, "beside": "work" });
    f.change("ask", ask)
}

fn asks(task: &Value) -> Vec<&str> {
    let parts = task["parts"].as_array().unwrap().iter();
    parts.map(|part| part["ask"].as_str().unwrap()).collect()
}

#[test]
fn what_is_asked_beside_an_open_question_leaves_all_of_it_to_be_answered() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let part = json!({ "task": asking["ref"], "part": "1", "answer": "Money back" });
    let some = f.change("answer", part);
    let both = beside(&mut f, &some, "It was refused.\nTry again?");
    assert_eq!(both["question"], "What about the two who were away?");
    assert_eq!(asks(&both), ["Rin", "Mika", "It was refused. Try again?"]);
    assert_eq!(both["parts"][0]["answer"], "Money back");
    assert_eq!(both["because"], "The hall is paid then");
    assert_ne!(both["asked"]["id"], asking["asked"]["id"], "it is news");
    assert!(f.due().is_empty(), "nothing goes on before an answer");

    let answers = json!([
        { "part": "2", "answer": "Another day" }, { "part": "3", "answer": "Yes" },
    ]);
    let all = f.change("answer", json!({ "task": both["ref"], "answers": answers }));
    assert_eq!(
        all["answer"],
        "Rin: Money back\nMika: Another day\nIt was refused. Try again?: Yes"
    );
}

#[test]
fn an_open_question_without_parts_stays_one_to_answer() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let asking = f.change("ask", json!({ "task": task["ref"], "question": "Matte?" }));
    let both = beside(&mut f, &asking, "Try again?");
    assert_eq!(both["question"], "Matte?");
    assert_eq!(asks(&both), ["The question itself", "Try again?"]);
}

/// Else one line more would wait after each answer that changes nothing.
#[test]
fn what_is_asked_beside_takes_the_place_of_an_open_one_of_its_name_alone() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let first = beside(&mut f, &asking, "Run 1 was refused.");
    let other = json!({
        "task": first["ref"], "question": "Which hall?", "beside": "work", "by": "other",
    });
    let other = f.change("ask", other);
    let second = beside(&mut f, &other, "Run 2 was refused.");
    assert_eq!(
        asks(&second),
        ["Rin", "Mika", "Run 2 was refused.", "Which hall?"]
    );
    let answer = json!({ "task": second["ref"], "part": "3", "answer": "Go on" });
    let answered = f.change("answer", answer);
    let third = beside(&mut f, &answered, "Run 3 was refused.");
    assert_eq!(
        asks(&third)[2..],
        ["Run 2 was refused.", "Which hall?", "Run 3 was refused."]
    );
    assert_eq!(third["parts"][2]["answer"], "Go on");
}

#[test]
fn without_an_open_question_there_is_nothing_to_ask_beside() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let asking = beside(&mut f, &task, "Try again?");
    assert_eq!(
        (&asking["question"], &asking["parts"]),
        (&json!("Try again?"), &json!([]))
    );
    let answer = json!({ "task": asking["ref"], "answer": "Yes" });
    let answered = f.change("answer", answer);
    let again = beside(&mut f, &answered, "And now?");
    assert_eq!(
        (&again["question"], &again["parts"]),
        (&json!("And now?"), &json!([]))
    );
    let parts = json!({
        "task": again["ref"], "question": "Who?", "beside": "work", "parts": [{ "ask": "Rin" }],
    });
    assert_eq!(f.code("ask", parts), "malformed_request");
}

/// Nobody else asked anything, so what no longer holds has nowhere to stay.
#[test]
fn what_was_asked_beside_nothing_gives_way_to_another_one_of_its_name_too() {
    let mut f = Fixture::new();
    let task = f.add(json!({}));
    let first = beside(&mut f, &task, "Run 1 was refused.");
    let second = beside(&mut f, &first, "Run 2 was refused.");
    assert_eq!(
        (&second["question"], &second["parts"]),
        (&json!("Run 2 was refused."), &json!([]))
    );

    let other = json!({ "task": second["ref"], "question": "Which hall?", "beside": "hall" });
    let both = f.change("ask", other);
    let third = beside(&mut f, &both, "Run 3 was refused.");
    assert_eq!(third["question"], "Run 3 was refused.");
    assert_eq!(asks(&third), ["The question itself", "Which hall?"]);

    let answer = json!({ "task": third["ref"], "part": "1", "answer": "Go on" });
    let mut latest = f.change("answer", answer);
    for question in ["Run 4 was refused.", "Run 5 was refused."] {
        latest = beside(&mut f, &latest, question);
        assert_eq!(latest["question"], "Run 3 was refused.");
        assert_eq!(
            asks(&latest),
            ["The question itself", "Which hall?", question]
        );
        assert_eq!(latest["parts"][0]["answer"], "Go on");
    }

    let asked = json!({ "task": latest["ref"], "question": "Matte?" });
    let asked = f.change("ask", asked);
    let kept = beside(&mut f, &asked, "Run 6 was refused.");
    assert_eq!(
        kept["question"], "Matte?",
        "it was not asked under the name"
    );
    assert_eq!(asks(&kept), ["The question itself", "Run 6 was refused."]);
}

#[test]
fn what_is_done_has_no_parts_left() {
    let mut f = Fixture::new();
    let asking = asking_in_parts(&mut f);
    let done = f.change("done", json!({ "task": asking["ref"] }));
    assert_eq!(done["parts"], json!([]));
}
