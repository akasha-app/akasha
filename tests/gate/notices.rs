//! What Akasha says itself, in messages Gate posts for it.

use crate::calls::{TEXT, asked, comes_to, posted, waits_for_all};
use crate::lab::{Lab, until, until_within};
use akasha::progress;
use akasha::tasks::{Moment, Tasks};
use akasha_gate::testing::{Next, Posted, Speaker};
use serde_json::{Value, json};
use std::time::Duration;

/// The same once it settled.
const OF: &str = "a message (#proofs)";
const WAITS: &str = "Something waits for you on the Desk.";
const ASKS: &str = "This waits for your consent: a message (#proofs)";

/// The message in the direct conversation that begins so.
fn there(lab: &Lab, begins: &str) -> Option<Posted> {
    let mut there = posted(lab, "person").into_iter();
    there.find(|one| one.text.starts_with(begins))
}

/// The same once it is there.
fn told(lab: &Lab, begins: &str) -> Posted {
    until(begins, || there(lab, begins))
}

fn tasks(lab: &Lab, op: &str, request: Value) {
    let Value::Object(request) = request else {
        unreachable!()
    };
    let mut tasks = Tasks::open(&lab.places.tasks()).unwrap();
    tasks.handle(op, request, Moment::current).unwrap();
}

#[test]
fn a_question_of_a_task_is_told_as_something_that_waits() {
    let lab = Lab::new();
    tasks(
        &lab,
        "add",
        json!({ "title": "Order", "why": "x", "next": "y", "at": "+8h" }),
    );
    tasks(
        &lab,
        "ask",
        json!({ "task": "1@1", "question": "Blue or red?" }),
    );
    let told = told(&lab, WAITS);
    assert_eq!(told.thread, None);
    let link = format!("http://localhost:{}", lab.port);
    assert!(told.text.contains(&link), "{}", told.text);
    assert!(!told.text.contains("Blue"), "{}", told.text);

    let answer = json!({ "task": "1@2", "answer": "Blue" });
    tasks(&lab, "answer", answer);
    until("nothing waits any more", || {
        posted(&lab, "person").is_empty().then_some(())
    });
}

#[test]
fn an_action_asked_for_in_private_is_told_there_and_nowhere_else() {
    let (lab, run) = asked();
    let waits = waits_for_all(&run);
    let notice = told(&lab, ASKS);
    let ts = run.conversation().0.rsplit('/').next().unwrap();
    assert_eq!(notice.thread.as_deref(), Some(ts), "in its thread");
    assert!(!notice.text.contains(TEXT), "{}", notice.text);
    let desk = lab.desk();
    let page = desk.open("/").body;
    desk.send(&page, &["/actions", TEXT], &[("do", "send")]);
    comes_to(&run, &waits, "done");
    // Whatever else there was to tell came with the same look at what waits.
    run.end();
    let settled = Posted {
        text: format!("Done: {OF}"),
        ..notice
    };
    until("it says how it ended", || {
        (posted(&lab, "person") == [settled.clone()]).then_some(())
    });
}

/// Has something wait that was asked for in private, lets `then` settle it, and
/// returns once the message about it says so.
fn settles(then: impl Fn(&Lab), says: &str) {
    let (lab, run) = asked();
    waits_for_all(&run);
    told(&lab, ASKS);
    then(&lab);
    let says = format!("{says}: {OF}");
    until(&says, || {
        let there = posted(&lab, "person");
        (there.len() == 1 && there[0].text == says).then_some(())
    });
}

fn answers(lab: &Lab, typed: &[(&str, &str)]) {
    let desk = lab.desk();
    let page = desk.open("/").body;
    desk.send(&page, &["/actions", TEXT], typed);
}

#[test]
fn a_notice_says_how_what_waited_was_settled() {
    let own = [("do", "send"), ("text", "The proofs are dry.")];
    settles(|lab| answers(lab, &own), "Done with your text");
    settles(|lab| answers(lab, &[("do", "drop")]), "Not done");
    let lost = |lab: &Lab| {
        lab.board.next(Next::Lost);
        answers(lab, &[("do", "send")]);
    };
    settles(lost, "Not known whether it was done");
}

/// Others read along there.
#[test]
fn in_a_channel_a_notice_says_nothing_of_what_waits() {
    let lab = Lab::new();
    let words = "Tell them that the proofs are dry.";
    let ts = lab.board.mention(Speaker::Person, "#proofs", None, words);
    let run = lab.run();
    waits_for_all(&run);
    let says = |text: &str| {
        until(text, || {
            let there = posted(&lab, "#proofs");
            let is_it = |one: &Posted| one.text == text && one.thread.as_ref() == Some(&ts);
            (there.len() == 1 && is_it(&there[0])).then_some(())
        });
    };
    says("This waits for confirmation.");
    // The person learns of it in private, and only while it waits.
    let notice = told(&lab, WAITS);
    assert!(!notice.text.contains(TEXT), "{}", notice.text);
    answers(&lab, &[("do", "drop")]);
    says("This did not go ahead.");
    until("nothing waits any more", || {
        posted(&lab, "person").is_empty().then_some(())
    });
}

#[test]
fn a_line_says_what_is_done_until_the_run_answered_or_ended() {
    let (lab, run) = asked();
    let ts = run.conversation().0.rsplit('/').next().unwrap();
    let shows = |text: Option<&str>| {
        until(text.unwrap_or("nothing"), || {
            let there = lab.board.shown();
            let lines: Vec<&str> = there.iter().map(|one| one.text.as_str()).collect();
            let is_there = there
                .iter()
                .all(|one| one.place == "person" && one.thread == ts);
            (is_there && lines == text.as_slice()).then_some(())
        });
    };
    let leaves = |line: Option<&str>| progress::leave(&lab.places, run.id, line).unwrap();
    shows(Some("is thinking…"));
    leaves(Some("I look it up."));
    shows(Some("I look it up."));
    // An answer takes it away, there as in Slack.
    run.call("studio__message_post", json!({ "text": "One moment." }));
    leaves(None);
    shows(None);
    leaves(Some("I count them."));
    shows(Some("I count them."));
    run.end();
    shows(None);
}

/// It is tried again after a minute, and this takes as long.
#[test]
fn a_notice_that_could_not_be_posted_is_posted_again() {
    let (lab, run) = asked();
    lab.board.next(Next::Refused);
    waits_for_all(&run);
    // Until it is there the person learns that something waits.
    let instead = told(&lab, WAITS);
    assert_eq!(posted(&lab, "person"), std::slice::from_ref(&instead));
    let notice = until_within(Duration::from_secs(120), ASKS, || there(&lab, ASKS));
    // Then it stands alone: what it took the place of is taken back.
    until("only the notice is left", || {
        (posted(&lab, "person") == std::slice::from_ref(&notice)).then_some(())
    });
}
