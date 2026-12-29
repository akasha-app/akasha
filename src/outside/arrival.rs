//! An event of Gate's in the form the Inbox keeps, which is older than events.

use akasha_gate::{Author, Event, EventKind};
use serde_json::{Map, Value, json};

/// What the Inbox keeps of an event, or nothing where the secretary has no use
/// for it: what came of what Akasha or another AI asked for.
pub fn arrival(event: &Event) -> Option<Value> {
    let mut arrival = match event.kind {
        EventKind::Outcome => outcome(&event.body)?,
        EventKind::Gap => gap(event),
        EventKind::Message | EventKind::Edit | EventKind::Delete => said(event),
        EventKind::Change => happened(event),
        _ => return None,
    };
    for (name, value) in [
        ("id", json!(event.id)),
        ("kind", json!(event.kind)),
        ("account", json!(event.account.name)),
        ("service", json!(event.service)),
        ("arrived", json!(event.arrived)),
        ("at", json!(event.at)),
    ] {
        arrival.insert(name.into(), value);
    }
    Some(arrival.into())
}

fn fields(body: &Value) -> Map<String, Value> {
    body.as_object().cloned().unwrap_or_default()
}

fn said(event: &Event) -> Map<String, Value> {
    let mut fields = from(event);
    // What a hook wrote anew nobody typed.
    let typed = event.provenance.rewritten_by.is_empty();
    let who = typed.then_some(event.provenance.who);
    fields.insert("person".into(), json!(who == Some(Author::Person)));
    fields.insert(
        "by".into(),
        match who {
            Some(Author::Person) => "person".into(),
            Some(Author::Other) => "other".into(),
            _ => Value::Null,
        },
    );
    fields
}

/// Who did it stays as Gate tells it. It is never taken for the person's
/// word, since a program can use their account.
fn happened(event: &Event) -> Map<String, Value> {
    let mut fields = from(event);
    fields.insert("person".into(), false.into());
    fields.insert("direct".into(), false.into());
    fields
}

fn from(event: &Event) -> Map<String, Value> {
    let mut fields = fields(&event.body);
    let provenance = &event.provenance;
    fields.insert("user".into(), json!(provenance.user));
    fields.insert("user_name".into(), json!(provenance.name));
    // Its absence says that it is somebody else's.
    if provenance.who == Author::Gate {
        let call = provenance.call.as_ref().map(|call| json!(call));
        fields.insert("own".into(), call.unwrap_or(true.into()));
    }
    fields
}

fn outcome(body: &Value) -> Option<Map<String, Value>> {
    if body["caller"]["kind"] != "run" {
        return None;
    }
    let code = body["code"].as_str();
    let state = match (body["state"].as_str(), code) {
        (Some("stopped"), Some("person" | "refused_before")) => "refused",
        (Some("stopped" | "failed"), Some(code @ ("expired" | "withdrawn"))) => code,
        (Some(state), _) => state,
        (None, _) => "unknown",
    };
    let mut kept = Map::new();
    for (name, value) in [
        ("request", &body["call"]),
        ("action", &body["tool"]),
        ("state", &json!(state)),
        ("why", &body["code"]),
    ] {
        kept.insert(name.into(), value.clone());
    }
    for name in [
        "subject",
        "target",
        "goes_on",
        "changed",
        "reference",
        "withheld",
        "text_before",
        "text_sent",
    ] {
        if let Some(value) = body.get(name) {
            kept.insert(name.into(), value.clone());
        }
    }
    Some(kept)
}

fn gap(event: &Event) -> Map<String, Value> {
    let mut fields = fields(&event.body);
    let why = match event.body["why"].as_str() {
        Some("dropped") => "more arrived than could be kept",
        Some("unreadable") => "the service did not let it be read",
        _ => "nothing listened there",
    };
    let text = |name: &str| event.body[name].as_str().unwrap_or("an unknown time");
    let told = format!(
        "Something in {} can have been missed between {} and {}, since {why}.",
        event.account.name,
        text("from"),
        text("to"),
    );
    fields.insert("text".into(), told.into());
    fields
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use akasha_gate::{AccountRef, Provenance};

    pub fn event(kind: EventKind, who: Author, body: Value) -> Event {
        Event {
            id: "e1".into(),
            n: 1,
            arrived: "2026-12-29T09:00:01Z".parse().unwrap(),
            at: "2026-12-29T09:00:00Z".parse().unwrap(),
            service: "slack".into(),
            account: AccountRef {
                id: "c1".into(),
                name: "studio".into(),
            },
            kind,
            provenance: Provenance {
                who,
                user: Some("U1".into()),
                name: Some("mika".into()),
                call: None,
                rewritten_by: Vec::new(),
            },
            body,
        }
    }

    fn message(who: Author) -> Event {
        let body = json!({
            "conversation": "studio/C1/1.5", "channel": "C1", "ts": "1.5", "thread": "1.5",
            "channel_name": "#proofs", "direct": false, "mentions": true, "text": "Is it dry?",
        });
        event(EventKind::Message, who, body)
    }

    #[test]
    fn a_message_is_kept_with_who_typed_it() {
        let kept = arrival(&message(Author::Person)).unwrap();
        let expected = json!({
            "id": "e1", "kind": "message", "account": "studio", "service": "slack",
            "arrived": "2026-12-29T09:00:01Z", "at": "2026-12-29T09:00:00Z",
            "conversation": "studio/C1/1.5", "channel": "C1", "ts": "1.5", "thread": "1.5",
            "channel_name": "#proofs", "direct": false, "mentions": true, "text": "Is it dry?",
            "person": true, "by": "person", "user": "U1", "user_name": "mika",
        });
        assert_eq!(kept, expected);
        let by = |who| arrival(&message(who)).unwrap()["by"].clone();
        assert_eq!(by(Author::Other), "other");
        for nobody_typed in [Author::Program, Author::Ai, Author::Unknown] {
            assert_eq!(by(nobody_typed), Value::Null);
        }
    }

    #[test]
    fn what_a_hook_wrote_anew_is_not_the_persons_word() {
        let mut event = message(Author::Person);
        event.provenance.rewritten_by = vec!["filter".into()];
        let kept = arrival(&event).unwrap();
        assert_eq!(
            (&kept["person"], &kept["by"]),
            (&json!(false), &Value::Null)
        );
    }

    #[test]
    fn only_what_gate_brought_about_is_the_secretarys_own() {
        let mut event = message(Author::Gate);
        event.provenance.call = Some(12.into());
        assert_eq!(arrival(&event).unwrap()["own"], "12");
        assert!(
            arrival(&message(Author::Other))
                .unwrap()
                .get("own")
                .is_none()
        );
    }

    #[test]
    fn a_change_in_the_persons_name_is_not_their_word() {
        let body = json!({ "what": "commented", "by": "person", "text": "Done" });
        let kept = arrival(&event(EventKind::Change, Author::Unknown, body)).unwrap();
        assert_eq!(
            (&kept["by"], &kept["person"]),
            (&json!("person"), &json!(false))
        );
    }

    #[test]
    fn an_outcome_says_what_became_of_it_in_the_words_the_inbox_knows() {
        let came = |state: &str, code: Option<&str>| {
            let body = json!({
                "call": "12", "subject": "task:3", "caller": { "kind": "run" },
                "tool": "message.post", "state": state, "code": code, "changed": false,
            });
            let kept = arrival(&event(EventKind::Outcome, Author::Gate, body)).unwrap();
            assert_eq!(
                (&kept["request"], &kept["subject"]),
                (&json!("12"), &json!("task:3"))
            );
            kept["state"].as_str().unwrap().to_owned()
        };
        assert_eq!(came("done", None), "done");
        assert_eq!(came("stopped", Some("person")), "refused");
        assert_eq!(came("stopped", Some("rule")), "stopped");
        assert_eq!(came("failed", Some("expired")), "expired");
        assert_eq!(came("failed", Some("withdrawn")), "withdrawn");
        assert_eq!(came("failed", Some("channel_not_found")), "failed");
        assert_eq!(came("unknown", None), "unknown");
    }

    #[test]
    fn what_came_of_the_wish_of_somebody_else_is_not_for_the_secretary() {
        for caller in ["akasha", "ai"] {
            let body = json!({ "call": "12", "caller": { "kind": caller }, "state": "failed" });
            assert_eq!(
                arrival(&event(EventKind::Outcome, Author::Gate, body)),
                None
            );
        }
    }

    #[test]
    fn a_time_in_which_something_can_be_missing_is_told_in_words() {
        let body = json!({
            "from": "2026-12-29T01:00:00Z", "to": "2026-12-29T09:00:00Z", "why": "dropped",
        });
        let kept = arrival(&event(EventKind::Gap, Author::Gate, body)).unwrap();
        assert_eq!(
            kept["text"],
            "Something in studio can have been missed between 2026-12-29T01:00:00Z and 2026-12-29T09:00:00Z, since more arrived than could be kept."
        );
    }
}
