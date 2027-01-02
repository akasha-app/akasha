//! The secretary's diary: what it thought of a day, which it writes for
//! itself. Each passage names records of that day it came from, and one that
//! does not hold by them has all of it refused.

mod desk;
mod sources;

pub use desk::*;
pub use sources::*;

use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use crate::words::{Passage, Record};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use rusqlite::{Connection, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

/// For how many days nothing is said twice, and how many the secretary reads
/// again.
const RECENT: i32 = 7;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS diary(
  day TEXT PRIMARY KEY,
  at INTEGER NOT NULL,
  passages TEXT NOT NULL,
  mood TEXT);
";

/// What was written of one day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub day: Date,
    pub at: Timestamp,
    pub passages: Vec<Passage>,
    pub mood: Option<String>,
}

pub struct Diary(Connection);

impl Diary {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.reports())?;
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "secure_delete", true)?;
        create_schema(&connection, SCHEMA)?;
        Ok(Self(connection))
    }

    /// The days something was written of, the latest first.
    pub fn days(&self) -> Result<Vec<Date>> {
        let mut statement = self.0.prepare("SELECT day FROM diary ORDER BY day DESC")?;
        let days = statement.query_map([], |row| row.get::<_, String>(0))?;
        let days = days.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(days.iter().filter_map(|day| day.parse().ok()).collect())
    }

    pub fn of(&self, day: Date) -> Result<Option<Entry>> {
        let day = day.to_string();
        Ok(self.find("WHERE day=?1", [day])?.pop())
    }

    /// What was written of the days just before that one, the first one first.
    pub fn before(&self, day: Date) -> Result<Vec<Entry>> {
        let from = day.saturating_sub(RECENT.days());
        let which = "WHERE day>=?1 AND day<?2 ORDER BY day";
        self.find(which, [from.to_string(), day.to_string()])
    }

    /// False where a passage was written within the days before, or this day
    /// has its entry already. Nothing is kept then.
    pub fn write(&self, entry: &Entry) -> Result<bool> {
        let alone = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let before = self.before(entry.day)?;
        let mut told = before.iter().flat_map(|one| &one.passages);
        if told.any(|one| entry.passages.iter().any(|new| new.says_the_same(one))) {
            return Ok(false);
        }
        let written = alone.execute(
            "INSERT OR IGNORE INTO diary(day,at,passages,mood) VALUES(?1,?2,?3,?4)",
            params![
                entry.day.to_string(),
                entry.at.as_millisecond(),
                serde_json::to_string(&entry.passages)?,
                entry.mood
            ],
        )?;
        alone.commit()?;
        Ok(written > 0)
    }

    /// The days whose entry holds the text.
    pub fn find_text(&self, text: &str) -> Result<Vec<Date>> {
        let holds = |one: &Entry| {
            let mut texts = one.passages.iter().map(|passage| &passage.text);
            texts.any(|held| held.contains(text)) || one.mood.iter().any(|mood| mood.contains(text))
        };
        let all = self.find("ORDER BY day", [])?;
        Ok(all
            .iter()
            .filter(|one| holds(one))
            .map(|one| one.day)
            .collect())
    }

    /// Removes what was written of the day for good.
    pub fn erase(&self, day: Date) -> Result<bool> {
        let sql = "DELETE FROM diary WHERE day=?1";
        let is_erased = self.0.execute(sql, [day.to_string()])? > 0;
        let truncate = "PRAGMA wal_checkpoint(TRUNCATE)";
        self.0.query_row(truncate, [], |_| Ok(()))?;
        Ok(is_erased)
    }

    /// Removes the entries with a passage that came from the record, and names
    /// their days.
    pub fn erase_by(&self, record: &Record) -> Result<Vec<Date>> {
        let mut erased = Vec::new();
        for one in self.find("ORDER BY day", [])? {
            let mut from = one.passages.iter().flat_map(|passage| &passage.from);
            if from.any(|other| other == record) && self.erase(one.day)? {
                erased.push(one.day);
            }
        }
        Ok(erased)
    }

    fn find(&self, which: &str, values: impl rusqlite::Params) -> Result<Vec<Entry>> {
        let sql = format!("SELECT day,at,passages,mood FROM diary {which}");
        let mut statement = self.0.prepare(&sql)?;
        let rows = statement.query_map(values, entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn entry(row: &Row) -> rusqlite::Result<Entry> {
    let unreadable = |column| {
        move |error: Box<dyn std::error::Error + Send + Sync>| {
            rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, error)
        }
    };
    let (day, passages): (String, String) = (row.get(0)?, row.get(2)?);
    Ok(Entry {
        day: day
            .parse()
            .map_err(|error: jiff::Error| unreadable(0)(error.into()))?,
        at: Timestamp::from_millisecond(row.get(1)?).unwrap_or_default(),
        passages: serde_json::from_str(&passages).map_err(|error| unreadable(2)(error.into()))?,
        mood: row.get(3)?,
    })
}

#[cfg(test)]
mod tests;
