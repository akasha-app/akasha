use super::fixture::{Fixture, NOTES_WITH_EXCLUSIONS};
use akasha::inbox::State;
use serde_json::{Value, json};

/// A message in a channel, by the person when `person` is true, and naming the
/// secretary when `mentions` is true.
fn message(id: &str, text: &str, person: bool, mentions: bool) -> Value {
    json!({
        "id": id, "kind": "message", "account": "studio-slack", "channel": "C1",
        "ts": "1.5", "conversation": "studio-slack/C1/1.5", "direct": false,
        "person": person, "mentions": mentions,
        "by": if person { "person" } else { "other" }, "text": text,
    })
}

#[test]
fn a_message_that_is_delivered_twice_is_one_item() {
    let f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    let engine = f.engine();
    let asked = message("a", "Is the proof ready?", true, true);
    assert!(engine.receive(&asked).unwrap());
    assert!(!engine.receive(&asked).unwrap());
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
fn excluded_text_is_not_stored_unless_the_person_said_it_to_the_secretary() {
    let mut f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    let text = "About CLIENT-PRIVATE";
    assert!(
        !f.engine()
            .receive(&message("a", text, false, true))
            .unwrap()
    );
    assert!(f.engine().receive(&message("b", text, true, true)).unwrap());
    let to_somebody = message("c", text, true, false);
    assert!(!f.engine().receive(&to_somebody).unwrap());
    let blue = |id: &str, person: bool, mentions: bool| {
        f.engine()
            .receive(&message(id, "Blue paper", person, mentions))
            .unwrap()
    };
    assert!(blue("d", false, false) && blue("e", true, false));
    f.configure(
        r#"
senses.exclude.text = ["Blue", "About"]
"#,
    );
    f.sync();
    let left: Vec<String> = f.unread().into_iter().map(|change| change.id).collect();
    assert_eq!(left, ["gate-b"], "also when it is excluded later");
}

/// Something that happened to an issue, as Gate hands it over.
fn change(id: &str, account: &str, issue: &str, title: &str) -> Value {
    json!({
        "id": id, "kind": "change", "account": account, "service": "github",
        "what": "commented", "at": "2026-12-21T08:10:00Z", "user_name": "mika",
        "item": { "id": issue, "kind": "issue", "name": "acme/press#12", "title": title,
                  "assignees": [{ "id": "7", "name": "rin", "is_the_person": true }] },
        "place": { "id": "repo:3", "name": "acme/press" }, "by": "person", "text": "Torn.",
        "about": { "request": 9, "subject": "conversation:studio-slack/C1/1.5" },
        "for_person": true, "person": false, "direct": false,
    })
}

#[test]
fn what_happens_to_one_thing_in_a_service_belongs_together_and_to_no_conversation() {
    let f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    let engine = f.engine();
    for (id, account, issue) in [
        ("work:comment:1", "work", "issue:55"),
        ("work:comment:2", "work", "issue:55"),
        ("work:comment:3", "work", "issue:56"),
        ("home:comment:4", "home", "issue:55"),
    ] {
        assert!(
            engine
                .receive(&change(id, account, issue, "PX-17"))
                .unwrap()
        );
    }
    let items = f.inbox().in_state(&[State::Unread]).unwrap();
    let flows: Vec<&str> = items.iter().map(|item| item.flow.as_str()).collect();
    assert_eq!(flows[0], flows[1]);
    assert_ne!(flows[0], flows[2], "another issue");
    assert_ne!(flows[0], flows[3], "an issue of another account");
    for item in &items {
        assert_eq!(item.conversation, None);
        assert_eq!(f.inbox().conversation_of(&item.flow).unwrap(), None);
        assert!(!item.person, "a program can use the person's account");
    }
}

#[test]
fn what_happens_to_an_excluded_thing_or_place_is_not_stored() {
    let mut f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    let titled = |id: &str, title: &str| change(id, "work", "issue:55", title);
    assert!(!f.engine().receive(&titled("a", "CLIENT-PRIVATE")).unwrap());
    assert!(f.engine().receive(&titled("b", "PX-17")).unwrap());
    f.configure("senses.exclude.text = [\"acme/press\"]\n");
    f.sync();
    assert!(f.unread().is_empty(), "also when it is excluded later");
}

#[test]
fn an_arrival_without_an_identity_is_refused() {
    let f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    assert!(f.engine().receive(&json!({ "text": "x" })).is_err());
}
