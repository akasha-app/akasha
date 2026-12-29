//! What was said that an action can rest on, with who said it as Gate marked
//! it. Only the person's own words are grounds for consent; the rest is
//! material for whoever judges.

use super::action::Target;
use crate::error::Result;
use jiff::Timestamp;
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS words(
  subject TEXT NOT NULL,
  source TEXT NOT NULL,
  at INTEGER NOT NULL,
  person INTEGER NOT NULL,
  kept INTEGER NOT NULL,
  body TEXT NOT NULL,
  PRIMARY KEY(subject,source));
CREATE TABLE IF NOT EXISTS heard(
  source TEXT PRIMARY KEY,
  n INTEGER NOT NULL,
  kept INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS followed(
  conversation TEXT NOT NULL,
  subject TEXT NOT NULL,
  kept INTEGER NOT NULL,
  PRIMARY KEY(conversation,subject));
";

/// How much whoever judges is shown, of the person and of others each.
const MOST: usize = 20;
const LONGEST: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Person,
    /// Somebody else typed it.
    Other,
    /// A program may have written it, whoever's name it has.
    Program,
    Secretary,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// Names the message at the service, whichever subjects it counts for.
    pub source: String,
    /// The account it was said in and where, so that a rule that forbids
    /// reading there takes it back.
    pub account: String,
    pub connection: String,
    /// The conversation it was said in, also where it counts for other work.
    pub conversation: Option<String>,
    /// Unset in the direct conversation, which no rule keeps from the
    /// secretary.
    pub target: Option<Target>,
    pub at: Timestamp,
    pub by: Origin,
    pub name: Option<String>,
    pub text: String,
    /// Whether it named the secretary.
    pub named: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happened {
    New,
    Edited,
    Deleted,
}

/// Something that happened to a message.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// Grows with each event of an account.
    pub n: u64,
    pub happened: Happened,
    /// The piece of work it was said for.
    pub conversation: String,
    /// Whether it is in the direct conversation of the person and the
    /// secretary.
    pub direct: bool,
    /// The message as it is now.
    pub said: Said,
}

/// Whether this event is later than all that was heard of the message. One
/// that comes again, or after a later one, has nothing to say any more.
pub(super) fn is_news(tx: &Transaction, event: &Event, now: Timestamp) -> Result<bool> {
    let changed = tx.execute(
        "INSERT INTO heard(source,n,kept) VALUES(?1,?2,?3)
         ON CONFLICT(source) DO UPDATE SET n=?2, kept=?3 WHERE n<?2",
        params![event.said.source, event.n as i64, now.as_millisecond()],
    )?;
    Ok(changed > 0)
}

/// Adds it to what was said for the subject.
pub(super) fn add(tx: &Transaction, subject: &str, said: &Said, now: Timestamp) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO words(subject,source,at,person,kept,body) VALUES(?,?,?,?,?,?)",
        params![
            subject,
            said.source,
            said.at.as_millisecond(),
            said.by == Origin::Person,
            now.as_millisecond(),
            serde_json::to_string(said)?,
        ],
    )?;
    Ok(())
}

/// What the person said for the subject, or what everybody else did, oldest
/// first. Of very much, the latest.
pub(super) fn of(tx: &Transaction, subject: &str, person: bool) -> Result<Vec<Said>> {
    let mut statement = tx.prepare(
        "SELECT body FROM words WHERE subject=? AND person=?
         ORDER BY at DESC, source DESC LIMIT ?",
    )?;
    let rows = statement.query_map(params![subject, person, MOST as i64], |row| {
        row.get::<_, String>(0)
    })?;
    let mut found: Vec<Said> = Vec::new();
    let mut length = 0;
    for body in rows {
        let said: Said = serde_json::from_str(&body?)?;
        length += said.text.chars().count();
        // The latest always stays whole: half an instruction can say
        // something else.
        if length > LONGEST && !found.is_empty() {
            break;
        }
        found.push(said);
    }
    found.reverse();
    Ok(found)
}

/// Every message once.
pub(super) fn all(tx: &Transaction) -> Result<Vec<Said>> {
    let mut statement = tx.prepare("SELECT body FROM words GROUP BY source")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|body| Ok(serde_json::from_str(&body?)?)).collect()
}

/// The messages that hold the text, or whose writer or place is called so.
pub(super) fn holding_text(tx: &Transaction, text: &str) -> Result<BTreeSet<String>> {
    let mut statement = tx.prepare("SELECT body FROM words")?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    let mut found = BTreeSet::new();
    for body in rows {
        let said: Said = serde_json::from_str(&body?)?;
        let place = said.target.map(|one| one.name).unwrap_or_default();
        let name = said.name.unwrap_or_default();
        if [said.text, name, place]
            .iter()
            .any(|one| one.contains(text))
        {
            found.insert(said.source);
        }
    }
    Ok(found)
}

/// Whoever wrote the message wrote it anew. Returns the subjects it changed
/// something for. Words of one speaker never become another's: where that
/// differs, they are taken out.
pub(super) fn change(
    tx: &Transaction,
    source: &str,
    (text, named, by): (&str, bool, Origin),
) -> Result<BTreeSet<String>> {
    let mut changed = BTreeSet::new();
    for (subject, mut said) in holding(tx, source)? {
        if (said.by == Origin::Person) != (by == Origin::Person) {
            tx.execute(
                "DELETE FROM words WHERE subject=? AND source=?",
                [&subject, source],
            )?;
        } else if said.text != text || said.named != named {
            said.text = text.into();
            said.named = named;
            tx.execute(
                "UPDATE words SET body=?3 WHERE subject=?1 AND source=?2",
                [&subject, source, &serde_json::to_string(&said)?],
            )?;
        } else {
            continue;
        }
        changed.insert(subject);
    }
    Ok(changed)
}

/// The message is gone. Returns the subjects that had it.
pub(super) fn remove(tx: &Transaction, source: &str) -> Result<BTreeSet<String>> {
    let subjects = holding(tx, source)?;
    tx.execute("DELETE FROM words WHERE source=?", [source])?;
    Ok(subjects.into_iter().map(|(subject, _)| subject).collect())
}

/// Has the subject rest on what the person says in the conversation from now
/// on. Words cannot tell of it: they may all be taken back.
pub(super) fn follow(
    tx: &Transaction,
    conversation: &str,
    subject: &str,
    now: Timestamp,
) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO followed(conversation,subject,kept) VALUES(?,?,?)",
        params![conversation, subject, now.as_millisecond()],
    )?;
    Ok(())
}

/// The subjects that follow the conversation.
pub(super) fn following(tx: &Transaction, conversation: &str) -> Result<BTreeSet<String>> {
    texts(
        tx,
        "SELECT subject FROM followed WHERE conversation=?",
        conversation,
    )
}

/// The conversations the subject follows.
pub(super) fn followed(tx: &Transaction, subject: &str) -> Result<BTreeSet<String>> {
    texts(
        tx,
        "SELECT conversation FROM followed WHERE subject=?",
        subject,
    )
}

fn texts(tx: &Transaction, sql: &str, of: &str) -> Result<BTreeSet<String>> {
    let mut statement = tx.prepare(sql)?;
    let rows = statement.query_map([of], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(super) fn drop_subject(tx: &Transaction, subject: &str) -> Result<()> {
    tx.execute("DELETE FROM words WHERE subject=?", [subject])?;
    Ok(())
}

pub(super) fn holding(tx: &Transaction, source: &str) -> Result<Vec<(String, Said)>> {
    let mut statement = tx.prepare("SELECT subject,body FROM words WHERE source=?")?;
    let rows = statement.query_map([source], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    rows.map(|row| {
        let (subject, body) = row?;
        Ok((subject, serde_json::from_str(&body)?))
    })
    .collect()
}
