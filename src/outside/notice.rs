//! What Akasha says itself, in messages that Gate posts for it.

use super::{Outside, Up};
use crate::error::{Error, Result};
use crate::progress::is_japanese;
use akasha_gate::{AccountId, Request, Said, State};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const POST: &str = "message.post";
const REMOVE: &str = "message.remove";
pub(super) const STATUS: &str = "status.show";

/// How long is waited for what becomes of a message. It goes on after that.
const PATIENCE: Duration = Duration::from_secs(30);
/// The same for a line that says what is done at the moment.
const FOR_A_LINE: Duration = Duration::from_secs(5);

/// A message Akasha posted, by which it can be changed later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posted {
    pub account: String,
    /// As Gate names it, such as `C1/1.5`.
    pub message: String,
}

/// What became of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Posting {
    At(Posted),
    /// Nobody can say which it is, or whether it arrived, and it is not sent
    /// again.
    Lost,
    /// It certainly did not arrive and has to be tried again.
    Not,
}

pub trait Tells: Send + Sync {
    /// Tells the person that something waits for them there.
    fn waits(&self, link: &str, language: Option<&str>) -> Posting;

    /// Takes a message away. False when it has to be tried again.
    fn takes_back(&self, posted: &Posted) -> bool;

    /// Tells a conversation that what was said last in it could not be handled.
    /// `key` stands for what was said, so that it is told once.
    fn stuck(&self, conversation: &str, language: Option<&str>, key: &str);

    /// Shows in a conversation what is done for it at the moment, or takes
    /// that away.
    fn shows(&self, conversation: &str, line: Option<&str>);
}

impl Tells for Outside {
    fn waits(&self, link: &str, language: Option<&str>) -> Posting {
        let Some(up) = self.up() else {
            return Posting::Not;
        };
        let accounts = up.gate.accounts();
        // Without a place it goes to the person themselves.
        let Some(account) = accounts.iter().find(|one| has(&up, &one.id, POST)) else {
            return Posting::Not;
        };
        let text = waits(link, language);
        let state = post(&up, &account.name, json!({ "text": text }), None);
        posting(&account.name, &state)
    }

    fn takes_back(&self, posted: &Posted) -> bool {
        let (Some(up), Some(arguments)) = (self.up(), at(posted)) else {
            return false;
        };
        let tool = (posted.account.as_str(), REMOVE);
        is_settled(&call(&up, tool, arguments, None, PATIENCE))
    }

    fn stuck(&self, conversation: &str, language: Option<&str>, key: &str) {
        if let Some(up) = self.up()
            && let Some((account, arguments)) = stuck(conversation, language)
        {
            let _ = post(&up, account, arguments, Some(key.into()));
        }
    }

    fn shows(&self, conversation: &str, line: Option<&str>) {
        let (Some(up), Some((account, arguments))) = (self.up(), status(conversation, line)) else {
            return;
        };
        let accounts = up.gate.accounts();
        let known = accounts.iter().find(|one| one.name == account);
        if known.is_some_and(|one| has(&up, &one.id, STATUS)) {
            // It is worth no delay, and one that failed is not missed.
            let _ = call(&up, (account, STATUS), arguments, None, FOR_A_LINE);
        }
    }
}

fn post(up: &Up, account: &str, arguments: Value, key: Option<String>) -> Result<State> {
    call(up, (account, POST), arguments, key, PATIENCE)
}

fn call(
    up: &Up,
    (account, tool): (&str, &str),
    arguments: Value,
    key: Option<String>,
    patience: Duration,
) -> Result<State> {
    let request = Request {
        account: account.into(),
        tool: tool.into(),
        arguments,
        said: Said {
            key,
            ..Said::default()
        },
    };
    Ok(up.wait(up.gate.call(&up.gate.akasha(), request, patience))?)
}

fn has(up: &Up, account: &AccountId, tool: &str) -> bool {
    let tools = up.gate.tools(account).unwrap_or_default();
    tools.iter().any(|one| one.name == tool)
}

/// The account, the place and the thread a conversation is in.
fn place(conversation: &str) -> Option<(&str, &str, &str)> {
    let mut parts = conversation.splitn(3, '/');
    Some((parts.next()?, parts.next()?, parts.next()?))
}

/// Where a message that was posted is, as the tools that change one want it.
fn at(posted: &Posted) -> Option<Value> {
    let (channel, _) = posted.message.split_once('/')?;
    Some(json!({ "in": channel, "message": posted.message }))
}

fn posting(account: &str, state: &Result<State>) -> Posting {
    match state {
        Ok(State::Done { result, .. }) => match result["id"].as_str() {
            Some(message) => Posting::At(Posted {
                account: account.into(),
                message: message.into(),
            }),
            None => Posting::Lost,
        },
        state if is_settled(state) => Posting::Lost,
        _ => Posting::Not,
    }
}

/// Whether nothing is left to be done about a call. One that may have arrived
/// is not sent twice, one that a rule forbids is not wanted, and a message
/// that is gone cannot be changed.
fn is_settled(state: &Result<State>) -> bool {
    match state {
        Ok(State::Done { .. } | State::Unknown | State::Waiting) => true,
        Ok(State::Stopped { code, .. }) => code.as_str() == "rule",
        Err(Error::Component { code, .. }) => {
            matches!(code.as_str(), "unknown_target" | "not_allowed")
        }
        _ => false,
    }
}

fn waits(link: &str, language: Option<&str>) -> String {
    match is_japanese(language) {
        true => format!("デスクであなたの判断を待っているものがあります。\n{link}"),
        false => format!("Something waits for you on the Desk.\n{link}"),
    }
}

/// The account of a conversation, and what shows the line there. Without one
/// the last is taken away.
fn status<'a>(conversation: &'a str, line: Option<&str>) -> Option<(&'a str, Value)> {
    let (account, channel, thread) = place(conversation)?;
    let mut arguments = json!({ "in": channel, "thread": thread });
    if let Some(line) = line {
        arguments["text"] = line.into();
    }
    Some((account, arguments))
}

/// The account of a conversation, and what to post there.
fn stuck<'a>(conversation: &'a str, language: Option<&str>) -> Option<(&'a str, Value)> {
    let (account, channel, thread) = place(conversation)?;
    let text = match is_japanese(language) {
        true => "何度か試しましたが進められなかったので、止めました。見ていただけますか。",
        false => {
            "I tried several times and did not get on, so I stopped trying. Please have a look."
        }
    };
    let arguments = json!({ "to": channel, "thread": thread, "text": text });
    Some((account, arguments))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_person_is_told_where_it_waits_in_their_language() {
        let link = "https://desk.example";
        assert!(waits(link, Some("ja-JP")).starts_with("デスクで"));
        for language in [None, Some("en"), Some("jam")] {
            let text = waits(link, language);
            assert_eq!(
                text,
                "Something waits for you on the Desk.\nhttps://desk.example"
            );
        }
    }

    #[test]
    fn a_conversation_is_told_in_its_own_thread() {
        let (account, arguments) = stuck("studio/C1/1.5", None).unwrap();
        assert_eq!(account, "studio");
        assert_eq!(
            (&arguments["to"], &arguments["thread"]),
            (&json!("C1"), &json!("1.5"))
        );
        assert!(stuck("studio", None).is_none());
    }

    #[test]
    fn a_line_stands_in_the_thread_until_it_is_taken_away() {
        let line = status("studio/C1/1.5", Some("is thinking…")).unwrap();
        let expected = json!({ "in": "C1", "thread": "1.5", "text": "is thinking…" });
        assert_eq!(line, ("studio", expected));
        let none = status("studio/C1/1.5", None).unwrap();
        assert_eq!(none, ("studio", json!({ "in": "C1", "thread": "1.5" })));
    }

    #[test]
    fn a_message_that_was_posted_can_be_found_again() {
        let done = |result| {
            Ok(State::Done {
                result,
                withheld: false,
            })
        };
        let posted = Posted {
            account: "studio".into(),
            message: "D1/1.5".into(),
        };
        let state = done(json!({ "id": "D1/1.5", "link": null }));
        assert_eq!(posting("studio", &state), Posting::At(posted.clone()));
        let arguments = json!({ "in": "D1", "message": "D1/1.5" });
        assert_eq!(at(&posted), Some(arguments));
        assert_eq!(posting("studio", &done(json!({}))), Posting::Lost);
    }

    #[test]
    fn only_what_certainly_did_not_arrive_is_tried_again() {
        let stopped = |code: &str| State::Stopped {
            hook: "akasha".into(),
            code: code.parse().unwrap(),
            say: None,
        };
        for (state, settled) in [
            (State::Unknown, true),
            (State::Waiting, true),
            (stopped("rule"), true),
            (stopped("rules_unusable"), false),
            (
                State::Failed {
                    code: "service_unreachable".parse().unwrap(),
                },
                false,
            ),
        ] {
            let expected = if settled { Posting::Lost } else { Posting::Not };
            assert_eq!(posting("studio", &Ok(state.clone())), expected, "{state:?}");
        }
        let refused = |code: &str| Error::Component {
            command: "Gate".into(),
            code: code.into(),
        };
        for (code, settled) in [("unknown_target", true), ("service_unreachable", false)] {
            assert_eq!(is_settled(&Err(refused(code))), settled, "{code}");
        }
    }
}
