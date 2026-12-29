//! What Akasha says itself, in messages Gate posts for it.

use crate::calls::{TEXT, asked, comes_to, posted, waits_for_all};
use crate::lab::{Lab, until, until_within};
use akasha::tasks::{Moment, Tasks};
use akasha_gate::testing::{Next, Posted};
use serde_json::{Value, json};
use std::time::Duration;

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
    assert_eq!(posted(&lab, "person"), [notice]);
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
