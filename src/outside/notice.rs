//! What Akasha says itself, in messages that Gate posts for it.

use super::{Outside, Up};
use crate::error::Result;
use crate::progress::Line;
use akasha_gate::{Request, Said, State};
use serde_json::{Value, json};
use std::time::Duration;

const POST: &str = "message.post";

/// How long is waited for what becomes of a message. It goes on after that.
const PATIENCE: Duration = Duration::from_secs(30);

pub trait Tells: Send + Sync {
    /// Tells the person that something waits for them there. False when they
    /// were not told and it has to be tried again.
    fn waits(&self, link: &str, language: Option<&str>) -> bool;

    /// Tells a conversation that what was said last in it could not be handled.
    /// `key` stands for what was said, so that it is told once.
    fn stuck(&self, conversation: &str, language: Option<&str>, key: &str);
}

impl Tells for Outside {
    fn waits(&self, link: &str, language: Option<&str>) -> bool {
        let Some(up) = self.up() else {
            return false;
        };
        let accounts = up.gate.accounts();
        let posts = |id| {
            let tools = up.gate.tools(id).unwrap_or_default();
            tools.iter().any(|tool| tool.name == POST)
        };
        // Without a place it goes to the person themselves.
        let Some(account) = accounts.iter().find(|one| posts(&one.id)) else {
            return false;
        };
        let text = waits(link, language);
        is_told(&post(&up, &account.name, json!({ "text": text }), None))
    }

    fn stuck(&self, conversation: &str, language: Option<&str>, key: &str) {
        if let Some(up) = self.up()
            && let Some((account, arguments)) = stuck(conversation, language)
        {
            let _ = post(&up, account, arguments, Some(key.into()));
        }
    }
}

/// Shows in a conversation what is being done for it. A message cannot be
/// written anew or taken back through Gate yet, and every line would stay
/// there for good, so none is shown until it can. A run is a process of its
/// own, and will have to go through `akasha serve` for it.
pub fn show(_conversation: &str, _language: Option<&str>, _line: &Line) {}

fn post(up: &Up, account: &str, arguments: Value, key: Option<String>) -> Result<State> {
    let request = Request {
        account: account.into(),
        tool: POST.into(),
        arguments,
        said: Said {
            key,
            ..Said::default()
        },
    };
    Ok(up.wait(up.gate.call(&up.gate.akasha(), request, PATIENCE))?)
}

/// Whether nothing is left to be done about a message. One that may have
/// arrived is not sent twice, and one that a rule forbids is not wanted.
fn is_told(state: &Result<State>) -> bool {
    match state {
        Ok(State::Done { .. } | State::Unknown | State::Waiting) => true,
        Ok(State::Stopped { code, .. }) => code.as_str() == "rule",
        _ => false,
    }
}

fn is_japanese(language: Option<&str>) -> bool {
    language.and_then(|language| language.split('-').next()) == Some("ja")
}

fn waits(link: &str, language: Option<&str>) -> String {
    match is_japanese(language) {
        true => format!("デスクであなたの判断を待っているものがあります。\n{link}"),
        false => format!("Something waits for you on the Desk.\n{link}"),
    }
}

/// The account of a conversation, and what to post there.
fn stuck<'a>(conversation: &'a str, language: Option<&str>) -> Option<(&'a str, Value)> {
    let mut parts = conversation.splitn(3, '/');
    let (account, channel, thread) = (parts.next()?, parts.next()?, parts.next()?);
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
    use crate::error::Error;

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
    fn only_what_certainly_did_not_arrive_is_tried_again() {
        let stopped = |code: &str| State::Stopped {
            hook: "akasha".into(),
            code: code.parse().unwrap(),
            say: None,
        };
        for (state, told) in [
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
            assert_eq!(is_told(&Ok(state.clone())), told, "{state:?}");
        }
        assert!(!is_told(&Err(Error::Unusable("Gate".into()))));
    }
}
