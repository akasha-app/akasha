//! What Akasha says itself, in messages that Gate posts for it.

use super::{Outside, Up, connected};
use crate::consent::{Came, Notice, Stands};
use crate::error::{Error, Result};
use crate::progress::is_japanese;
use crate::reports::Kind;
use akasha_gate::{Account, AccountId, CallId, Caller, Filter, Request, Said, State};
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

const POST: &str = "message.post";
const UPDATE: &str = "message.update";
const REMOVE: &str = "message.remove";
pub(super) const STATUS: &str = "status.show";

/// How long is waited for what becomes of a message. It goes on after that.
const PATIENCE: Duration = Duration::from_secs(30);
/// The same for a line that says what is done at the moment.
const FOR_A_LINE: Duration = Duration::from_secs(5);

/// A name longer than this says no more of where something goes.
const LONGEST_NAME: usize = 80;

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
    /// Asked for by the same key later, it says what became of it.
    Later,
    /// It certainly did not arrive. Its key stands for that, so it has to be
    /// tried again by another one.
    Not,
}

/// Whether a conversation learned how an action settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settling {
    Told,
    /// Nobody knows yet what came of it.
    NotYet,
    /// It has to be tried again.
    Not,
}

/// Whether a message was changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changing {
    /// It is, or nothing more can be done about it.
    Done,
    Failed,
    /// Nothing was tried, as Gate does not run.
    Away,
}

pub trait Tells: Send + Sync {
    /// Tells the person that something waits for them there.
    fn waits(&self, link: &str, language: Option<&str>) -> Posting;

    /// Interrupts the person with a text. The same key stands for the same
    /// message. One that may be out is looked for and not sent. None when
    /// nothing was sent.
    fn interrupts(&self, text: &str, key: &str, may_be_out: bool) -> Option<Posting>;

    /// Has a message say something else.
    fn rewords(&self, posted: &Posted, text: &str) -> Changing;

    fn takes_back(&self, posted: &Posted) -> Changing;

    /// Tells a conversation that an action asked for in it waits for the
    /// person.
    fn asks(&self, notice: &Notice, link: &str, language: Option<&str>) -> Posting;

    /// Changes that message, now that the action settled.
    fn settles(
        &self,
        notice: &Notice,
        came: Came,
        posted: &Posted,
        language: Option<&str>,
    ) -> Settling;

    /// Tells a conversation that what was said last in it could not be handled.
    /// `key` stands for what was said, so that it is told once.
    fn stuck(&self, conversation: &str, language: Option<&str>, key: &str);

    /// Tells a conversation that the secretary cannot work, and nobody there
    /// why. `link` leads to the reason, for one that only the person reads.
    /// `key` stands for the message, so that it is told once.
    fn unable(
        &self,
        conversation: &str,
        link: Option<&str>,
        language: Option<&str>,
        key: &str,
    ) -> Posting;

    /// Shows in a conversation what is done for it at the moment, or takes
    /// that away.
    fn shows(&self, conversation: &str, line: Option<&str>);
}

impl Tells for Outside {
    fn waits(&self, link: &str, language: Option<&str>) -> Posting {
        let Some(up) = self.up() else {
            return Posting::Not;
        };
        let Some(account) = speaks(&up) else {
            return Posting::Not;
        };
        let text = waits(link, language);
        let state = post(&up, &account.name, json!({ "text": text }), None);
        match state {
            // Without a key nobody could ask what became of it.
            Ok(State::Waiting) => Posting::Lost,
            state => posting(&account.name, &state),
        }
    }

    fn interrupts(&self, text: &str, key: &str, may_be_out: bool) -> Option<Posting> {
        let Some(up) = self.up() else {
            return may_be_out.then_some(Posting::Later);
        };
        if may_be_out {
            return sent(&up, key);
        }
        let Some(account) = speaks(&up) else {
            return Some(Posting::Not);
        };
        let arguments = json!({ "text": text });
        let state = post(&up, &account.name, arguments, Some(key.into()));
        Some(posting(&account.name, &state))
    }

    fn rewords(&self, posted: &Posted, text: &str) -> Changing {
        let text = |arguments: &mut Value| arguments["text"] = text.into();
        self.change(posted, UPDATE, text)
    }

    fn takes_back(&self, posted: &Posted) -> Changing {
        self.change(posted, REMOVE, |_| {})
    }

    fn asks(&self, notice: &Notice, link: &str, language: Option<&str>) -> Posting {
        let Some((account, channel, thread)) = place(&notice.conversation) else {
            return Posting::Lost;
        };
        let Some(up) = self.up() else {
            return Posting::Not;
        };
        let text = asks(notice, link, is_japanese(language));
        let arguments = json!({ "to": channel, "thread": thread, "text": text });
        // It can have been posted without being written down.
        let tries = match notice.stands {
            Stands::Untold { tries } => tries,
            Stands::Settled { .. } => return Posting::Lost,
        };
        let key = format!("notice-{}-{tries}", notice.action);
        posting(account, &post(&up, account, arguments, Some(key)))
    }

    fn settles(
        &self,
        notice: &Notice,
        came: Came,
        posted: &Posted,
        language: Option<&str>,
    ) -> Settling {
        let (Some(up), Some(mut arguments)) = (self.up(), at(posted)) else {
            return Settling::Not;
        };
        let id = CallId::from(notice.action.clone());
        let state = || Ok(up.gate.call_state(&up.gate.akasha(), id)?.state);
        let end = match end(came, state) {
            Ok(Some(end)) => end,
            Ok(None) => return Settling::NotYet,
            Err(_) => return Settling::Not,
        };
        arguments["text"] = settled(notice, end, is_japanese(language)).into();
        let tool = (posted.account.as_str(), UPDATE);
        match is_settled(&call(&up, tool, arguments, None, PATIENCE)) {
            true => Settling::Told,
            false => Settling::Not,
        }
    }

    fn stuck(&self, conversation: &str, language: Option<&str>, key: &str) {
        if let Some(up) = self.up()
            && let Some((account, arguments)) = stuck(conversation, language)
        {
            let _ = post(&up, account, arguments, Some(key.into()));
        }
    }

    fn unable(
        &self,
        conversation: &str,
        link: Option<&str>,
        language: Option<&str>,
        key: &str,
    ) -> Posting {
        let Some((account, arguments)) = unable(conversation, link, language) else {
            return Posting::Lost;
        };
        let Some(up) = self.up() else {
            return Posting::Later;
        };
        posting(account, &post(&up, account, arguments, Some(key.into())))
    }

    fn shows(&self, conversation: &str, line: Option<&str>) {
        let (Some(up), Some((account, arguments))) = (self.up(), status(conversation, line)) else {
            return;
        };
        let accounts = connected(&up.gate);
        let known = accounts.iter().find(|one| one.name == account);
        if known.is_some_and(|one| has(&up, &one.id, STATUS)) {
            // It is worth no delay, and one that failed is not missed.
            let _ = call(&up, (account, STATUS), arguments, None, FOR_A_LINE);
        }
    }
}

impl Outside {
    fn change(&self, posted: &Posted, tool: &str, with: impl FnOnce(&mut Value)) -> Changing {
        let Some(mut arguments) = at(posted) else {
            return Changing::Done;
        };
        let Some(up) = self.up() else {
            return Changing::Away;
        };
        with(&mut arguments);
        let tool = (posted.account.as_str(), tool);
        changing(&call(&up, tool, arguments, None, PATIENCE))
    }
}

/// What became of the message Akasha sent under a key, if it did.
fn sent(up: &Up, key: &str) -> Option<Posting> {
    let filter = Filter {
        key: Some(key.into()),
        ..Filter::default()
    };
    let Ok(calls) = up.gate.calls(&up.gate.akasha(), filter) else {
        return Some(Posting::Later);
    };
    // A run can use the same key.
    let mut calls = calls.into_iter();
    let call = calls.find(|one| one.call.caller == Caller::Akasha)?;
    Some(posting(&call.call.account.name, &Ok(call.state)))
}

/// The account through which a message without a place reaches the person. One
/// in trouble may be the very thing that waits.
fn speaks(up: &Up) -> Option<Account> {
    let mut accounts = connected(&up.gate).into_iter();
    accounts.find(|one| one.trouble.is_none() && has(up, &one.id, POST))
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
        Ok(State::Failed { .. }) => Posting::Not,
        state if is_settled(state) => Posting::Lost,
        Ok(State::Stopped { .. }) => Posting::Not,
        _ => Posting::Later,
    }
}

fn changing(state: &Result<State>) -> Changing {
    match is_settled(state) {
        true => Changing::Done,
        false => Changing::Failed,
    }
}

/// Whether nothing is left to be done about a call. One that may have arrived
/// is not sent twice, one that a rule forbids is not wanted, and a message
/// that is gone cannot be changed.
fn is_settled(state: &Result<State>) -> bool {
    match state {
        Ok(State::Done { .. } | State::Unknown) => true,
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

/// Tells that so many things cannot wait, the first of which is over at
/// `first`. What they are is read on the Desk.
pub fn urgent(
    (count, first): (usize, Option<Timestamp>),
    now: &ZonedDateTime,
    link: &str,
    language: Option<&str>,
) -> String {
    let first = first.map(|first| first.to_zoned_datetime(now.time_zone().clone()));
    let time = |at: &ZonedDateTime| at.strftime("%H:%M").to_string();
    let is_today = |at: &ZonedDateTime| at.date() == now.date();
    let text = if is_japanese(language) {
        let first = first.map(|at| match is_today(&at) {
            true => time(&at),
            false => format!("明日の{}", time(&at)),
        });
        let first = match (count, first) {
            (_, None) => String::new(),
            (1, Some(at)) => format!("{at}までです。"),
            (_, Some(at)) => format!("いちばん早いものは{at}までです。"),
        };
        format!("急ぎの確認が{count}件あります。{first}")
    } else {
        let first = first.map(|at| match is_today(&at) {
            true => time(&at),
            false => format!("{} tomorrow", time(&at)),
        });
        match (count, first) {
            (1, None) => "One thing on the Desk cannot wait.".into(),
            (1, Some(at)) => format!("One thing on the Desk cannot wait, only until {at}."),
            (_, None) => format!("{count} things on the Desk cannot wait."),
            (_, Some(at)) => {
                format!("{count} things on the Desk cannot wait, the first only until {at}.")
            }
        }
    };
    format!("{text}\n{link}")
}

/// Tells that reports of these kinds can be read.
pub fn written(kinds: &[Kind], link: &str, language: Option<&str>) -> String {
    let text = match (kinds, is_japanese(language)) {
        ([Kind::Report], true) => "報告ができました。",
        ([Kind::Report], false) => "Your report is ready.",
        ([Kind::Daily], true) => "日報ができました。",
        ([Kind::Daily], false) => "Your daily report is ready.",
        (_, true) => "報告と日報ができました。",
        (_, false) => "Your report and your daily report are ready.",
    };
    format!("{text}\n{link}")
}

/// How an action ended, as far as a conversation is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Done,
    /// With a text the person wrote.
    Reworded,
    Refused,
    Expired,
    Unneeded,
    Failed,
    Unknown,
}

/// None while it is being carried out. `state` tells how the call stands,
/// which only Gate knows of one that was agreed to.
fn end(came: Came, state: impl FnOnce() -> Result<State>) -> Result<Option<End>> {
    let changed = match came {
        Came::Agreed { changed } => changed,
        Came::Refused => return Ok(Some(End::Refused)),
        Came::Expired => return Ok(Some(End::Expired)),
        Came::Unneeded => return Ok(Some(End::Unneeded)),
    };
    Ok(match state()? {
        State::Waiting => None,
        State::Done { .. } if changed => Some(End::Reworded),
        State::Done { .. } => Some(End::Done),
        State::Stopped { .. } => Some(End::Refused),
        State::Failed { code } => Some(match code.as_str() {
            "expired" => End::Expired,
            "withdrawn" => End::Unneeded,
            _ => End::Failed,
        }),
        _ => Some(End::Unknown),
    })
}

/// In a channel others read along, so nothing is said there of what waits.
fn asks(notice: &Notice, link: &str, japanese: bool) -> String {
    match (notice.direct, japanese) {
        (true, true) => format!(
            "あなたの承認を待っています: {}\n{link}",
            what(notice, japanese)
        ),
        (true, false) => format!(
            "This waits for your consent: {}\n{link}",
            what(notice, japanese)
        ),
        (false, true) => "確認を待っています。".into(),
        (false, false) => "This waits for confirmation.".into(),
    }
}

/// What stands there instead once it ended. Why something did not go ahead is
/// between the person and the secretary.
fn settled(notice: &Notice, end: End, japanese: bool) -> String {
    if !notice.direct {
        let text = match (end, japanese) {
            (End::Done | End::Reworded, true) => "確認されました。",
            (End::Done | End::Reworded, false) => "This was confirmed.",
            (End::Unknown, true) => "確認されましたが、届いたかどうか分かりません。",
            (End::Unknown, false) => "This was confirmed, but it is not known whether it went out.",
            (_, true) => "見送りになりました。",
            (_, false) => "This did not go ahead.",
        };
        return text.into();
    }
    let came = match (end, japanese) {
        (End::Done, true) => "実行しました",
        (End::Done, false) => "Done",
        (End::Reworded, true) => "あなたの文面で実行しました",
        (End::Reworded, false) => "Done with your text",
        (End::Refused, true) => "実行しませんでした",
        (End::Refused, false) => "Not done",
        (End::Expired, true) => "判断がないまま期限が切れました",
        (End::Expired, false) => "Expired before you decided",
        (End::Unneeded, true) => "不要になりました",
        (End::Unneeded, false) => "No longer needed",
        (End::Failed, true) => "失敗しました",
        (End::Failed, false) => "Failed",
        (End::Unknown, true) => "実行できたかどうか分かりません",
        (End::Unknown, false) => "Not known whether it was done",
    };
    format!("{came}: {}", what(notice, japanese))
}

/// The kind of action and the name of what it is done to, never its text.
fn what(notice: &Notice, japanese: bool) -> String {
    let kind = match (notice.tool.as_str(), japanese) {
        (POST, true) => "メッセージの投稿",
        (POST, false) => "a message",
        (UPDATE, true) => "メッセージの変更",
        (UPDATE, false) => "a change to a message",
        (REMOVE, true) => "メッセージの削除",
        (REMOVE, false) => "the removal of a message",
        (tool, _) => &plain(tool),
    };
    let names: Vec<String> = notice.targets.iter().map(|name| plain(name)).collect();
    match names.is_empty() {
        true => kind.into(),
        false => format!("{kind} ({})", names.join(", ")),
    }
}

/// Somebody else chose the name, also of a tool, so it must neither notify anybody nor lead
/// anywhere.
fn plain(name: &str) -> String {
    let is_plain = |one: &char| !one.is_control() && !"<>&@".contains(*one);
    let name: String = name.replace("://", ":").chars().filter(is_plain).collect();
    match name.chars().count() > LONGEST_NAME {
        true => name.chars().take(LONGEST_NAME).chain(['…']).collect(),
        false => name,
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

fn unable<'a>(
    conversation: &'a str,
    link: Option<&str>,
    language: Option<&str>,
) -> Option<(&'a str, Value)> {
    let (account, channel, thread) = place(conversation)?;
    let (mut text, why) = match is_japanese(language) {
        true => (
            "いまは動けないので、返事ができません。動けるようになったら、ここで答えます。"
                .to_owned(),
            "理由と直し方：",
        ),
        false => (
            "I cannot work at the moment. I will answer here once I can.".to_owned(),
            "Why, and what to do: ",
        ),
    };
    if let Some(link) = link {
        text.push_str(&format!("\n{why}{link}"));
    }
    let arguments = json!({ "to": channel, "thread": thread, "text": text });
    Some((account, arguments))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_wrote_is_told_that_the_secretary_cannot_work_and_only_the_person_where_it_says_why() {
        let (account, arguments) = unable("studio/C1/1.5", None, Some("ja")).unwrap();
        assert_eq!(account, "studio");
        assert_eq!(
            (&arguments["to"], &arguments["thread"]),
            (&json!("C1"), &json!("1.5"))
        );
        let text = arguments["text"].as_str().unwrap();
        assert!(text.contains("いまは動けない") && !text.contains("http"));
        let link = "https://desk.example/now";
        let (_, arguments) = unable("studio/D1/1.5", Some(link), None).unwrap();
        let text = arguments["text"].as_str().unwrap();
        assert!(text.starts_with("I cannot work") && text.ends_with(link));
        assert!(unable("studio", None, None).is_none());
    }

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
    fn what_cannot_wait_is_told_by_number_and_time_alone() {
        let now = "2026-12-21T18:00+09:00[Asia/Tokyo]".parse().unwrap();
        let at = |at: &str| Some(at.parse().unwrap());
        let (today, tomorrow) = (at("2026-12-21T19:30+09:00"), at("2026-12-22T09:00+09:00"));
        let expected = [
            (
                (1, today),
                "急ぎの確認が1件あります。19:30までです。",
                "One thing on the Desk cannot wait, only until 19:30.",
            ),
            (
                (2, tomorrow),
                "急ぎの確認が2件あります。いちばん早いものは明日の09:00までです。",
                "2 things on the Desk cannot wait, the first only until 09:00 tomorrow.",
            ),
            (
                (1, None),
                "急ぎの確認が1件あります。",
                "One thing on the Desk cannot wait.",
            ),
            (
                (2, None),
                "急ぎの確認が2件あります。",
                "2 things on the Desk cannot wait.",
            ),
        ];
        let link = "https://desk.example";
        for (of, japanese, english) in expected {
            assert_eq!(
                urgent(of, &now, link, Some("ja")),
                format!("{japanese}\n{link}")
            );
            assert_eq!(urgent(of, &now, link, None), format!("{english}\n{link}"));
        }
    }

    #[test]
    fn a_message_about_reports_says_which_kinds_there_are_and_nothing_of_them() {
        let link = "https://desk.example";
        let expected = [
            (
                &[Kind::Report][..],
                "報告ができました。",
                "Your report is ready.",
            ),
            (
                &[Kind::Daily],
                "日報ができました。",
                "Your daily report is ready.",
            ),
            (
                &Kind::ALL,
                "報告と日報ができました。",
                "Your report and your daily report are ready.",
            ),
        ];
        for (kinds, japanese, english) in expected {
            assert_eq!(
                written(kinds, link, Some("ja")),
                format!("{japanese}\n{link}")
            );
            assert_eq!(written(kinds, link, None), format!("{english}\n{link}"));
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

    fn post_to(direct: bool, targets: &[&str]) -> Notice {
        Notice {
            action: "12".into(),
            conversation: "studio/D1/1.5".into(),
            direct,
            tool: "message.post".into(),
            targets: targets.iter().map(|&name| name.into()).collect(),
            stands: Stands::Untold { tries: 0 },
        }
    }

    #[test]
    fn the_direct_conversation_names_what_waits_and_a_channel_does_not() {
        let link = "https://desk.example";
        let private = post_to(true, &["#proofs"]);
        assert_eq!(
            asks(&private, link, false),
            "This waits for your consent: a message (#proofs)\nhttps://desk.example"
        );
        assert_eq!(
            asks(&private, link, true),
            "あなたの承認を待っています: メッセージの投稿 (#proofs)\nhttps://desk.example"
        );
        let open = post_to(false, &["#payroll"]);
        let ends = [
            End::Done,
            End::Reworded,
            End::Refused,
            End::Expired,
            End::Unneeded,
            End::Failed,
            End::Unknown,
        ];
        for japanese in [true, false] {
            let mut told = vec![asks(&open, link, japanese)];
            told.extend(ends.map(|end| settled(&open, end, japanese)));
            for text in told {
                assert!(!text.contains("payroll") && !text.contains("://"), "{text}");
            }
            // Nobody there learns that the person said no, or wrote it anew.
            let is_same = |a, b| settled(&open, a, japanese) == settled(&open, b, japanese);
            assert!(is_same(End::Done, End::Reworded));
            assert!(is_same(End::Refused, End::Failed) && is_same(End::Refused, End::Expired));
        }
        assert_eq!(
            settled(&private, End::Reworded, false),
            "Done with your text: a message (#proofs)"
        );
    }

    #[test]
    fn a_name_somebody_chose_calls_nobody_and_leads_nowhere() {
        let bait = post_to(
            true,
            &["<!here> @all https://bait.example\nx", &"é".repeat(90)],
        );
        let text = asks(&bait, "", false);
        let (named, _) = text.rsplit_once('\n').unwrap();
        assert_eq!(
            named,
            format!(
                "This waits for your consent: a message (!here all https:bait.examplex, {}…)",
                "é".repeat(80)
            )
        );
    }

    #[test]
    fn what_was_agreed_to_ends_as_gate_says() {
        let agreed = |changed, state: State| {
            let end = end(Came::Agreed { changed }, || Ok(state));
            end.unwrap()
        };
        let done = || State::Done {
            result: json!({}),
            withheld: false,
        };
        let failed = |code: &str| State::Failed {
            code: code.parse().unwrap(),
        };
        assert_eq!(agreed(false, State::Waiting), None);
        assert_eq!(agreed(false, done()), Some(End::Done));
        assert_eq!(agreed(true, done()), Some(End::Reworded));
        assert_eq!(agreed(false, State::Unknown), Some(End::Unknown));
        assert_eq!(agreed(false, failed("not_found")), Some(End::Failed));
        assert_eq!(agreed(false, failed("expired")), Some(End::Expired));
        assert_eq!(agreed(false, failed("withdrawn")), Some(End::Unneeded));
        // Gate need not be asked about what never went to it.
        let unasked = || Err(Error::Unusable("Gate".into()));
        assert_eq!(end(Came::Refused, unasked).unwrap(), Some(End::Refused));
        assert!(end(Came::Agreed { changed: false }, unasked).is_err());
    }

    #[test]
    fn only_what_certainly_did_not_arrive_is_tried_again() {
        let stopped = |code: &str| State::Stopped {
            hook: "akasha".into(),
            code: code.parse().unwrap(),
            say: None,
        };
        for (state, expected) in [
            (State::Unknown, Posting::Lost),
            (State::Waiting, Posting::Later),
            (stopped("rule"), Posting::Lost),
            (stopped("rules_unusable"), Posting::Not),
            (
                State::Failed {
                    code: "service_unreachable".parse().unwrap(),
                },
                Posting::Not,
            ),
        ] {
            assert_eq!(posting("studio", &Ok(state.clone())), expected, "{state:?}");
        }
        let refused = |code: &str| Error::Component {
            command: "Gate".into(),
            code: code.into(),
        };
        for (code, expected) in [
            ("unknown_target", Posting::Lost),
            ("service_unreachable", Posting::Later),
        ] {
            assert_eq!(posting("studio", &Err(refused(code))), expected, "{code}");
        }
        // Gate can still fail at one under way, and the same again only joins it.
        assert_eq!(changing(&Ok(State::Waiting)), Changing::Failed);
        assert_eq!(changing(&Err(refused("unknown_target"))), Changing::Done);
    }
}
