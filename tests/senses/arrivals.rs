use super::fixture::{Fixture, NOTES_WITH_EXCLUSIONS};
use akasha::inbox::State;
use serde_json::{Value, json};

fn message(id: &str, text: &str, person: bool) -> Value {
    json!({
        "id": id, "kind": "message", "account": "studio-slack", "channel": "C1",
        "ts": "1.5", "conversation": "studio-slack/C1/1.5", "person": person, "text": text,
    })
}

#[test]
fn a_message_that_is_delivered_twice_is_one_item() {
    let f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    let engine = f.engine();
    assert!(
        engine
            .receive(&message("a", "Is the proof ready?", true))
            .unwrap()
    );
    assert!(
        !engine
            .receive(&message("a", "Is the proof ready?", true))
            .unwrap()
    );
    let items = f.inbox().in_state(&[State::Unread]).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].change.entity, "studio-slack/C1/1.5");
    assert_eq!(
        items[0].conversation.as_deref(),
        Some("studio-slack/C1/1.5")
    );
    assert!(items[0].person);
}

#[test]
fn excluded_text_is_not_stored_unless_the_person_said_it() {
    let mut f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    let text = "About CLIENT-PRIVATE";
    assert!(!f.engine().receive(&message("a", text, false)).unwrap());
    assert!(f.engine().receive(&message("b", text, true)).unwrap());
    assert!(
        f.engine()
            .receive(&message("c", "Blue paper", false))
            .unwrap()
    );
    f.configure(r#"{"version":1,"sources":[],"exclude":{"text":["Blue", "About"]}}"#);
    f.sync();
    let left: Vec<String> = f.unread().into_iter().map(|change| change.id).collect();
    assert_eq!(left, ["gate-b"], "also when it is excluded later");
}

#[test]
fn an_arrival_without_an_identity_is_refused() {
    let f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    assert!(f.engine().receive(&json!({ "text": "x" })).is_err());
}
