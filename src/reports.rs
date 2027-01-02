//! The reports and the daily reports: when each is written, and what of the
//! records goes into it. They name tasks and what waits by number, so the only
//! words kept here are those the secretary adds. The time is an argument.

use crate::alarm::next_reading;
use crate::config::Times;
use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use crate::words::{Passage, Record};
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);
/// Why there are no words where the person was done with it before they came.
pub const READ_ALREADY: &str = "read_already";
const WEEK: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How much later than planned one counts as missed.
const MISSED: SignedDuration = SignedDuration::from_mins(10);
/// One that was missed is left to the next if that comes so soon.
const SOON: SignedDuration = SignedDuration::from_hours(1);
/// Those planned so close to each other are told of together.
const TOGETHER: SignedDuration = SignedDuration::from_mins(30);
/// How long the person and the secretary need to act on a report.
const TO_ACT: SignedDuration = SignedDuration::from_hours(1);
/// How near a deadline is that cannot wait where no report will ask.
const NEAR: SignedDuration = SignedDuration::from_hours(24);

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS plans(
  kind TEXT PRIMARY KEY,
  times TEXT NOT NULL,
  settled INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS reports(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL,
  planned INTEGER NOT NULL,
  since INTEGER NOT NULL,
  at INTEGER NOT NULL,
  body TEXT NOT NULL,
  read INTEGER,
  passages TEXT,
  unwritten TEXT);
CREATE TABLE IF NOT EXISTS asked(
  id TEXT PRIMARY KEY);
";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Asks about what waits, and tells what was done since the last one.
    Report,
    /// Tells what was done on the day and what comes next. It asks nothing.
    Daily,
}

impl Kind {
    pub const ALL: [Self; 2] = [Self::Report, Self::Daily];

    pub fn name(self) -> &'static str {
        match self {
            Self::Report => "report",
            Self::Daily => "daily",
        }
    }

    fn times(self, of: &Times) -> &[Time] {
        match self {
            Self::Report => &of.at,
            Self::Daily => &of.daily,
        }
    }
}

/// One thing that was or will be done, with when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub task: i64,
    pub at: Timestamp,
    /// Whether the one before told of it already.
    #[serde(default)]
    pub seen: bool,
}

/// What the records tell at the moment.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The tasks that were done and when, at least since `Reports::since`.
    pub done: Vec<(i64, Timestamp)>,
    /// All that waits for an answer, by its name.
    pub waits: Vec<String>,
    /// The tasks of those, as far as they have one.
    pub tasks: BTreeMap<String, i64>,
    /// The open tasks that come up at a time.
    pub planned: Vec<(i64, Timestamp)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Body {
    pub done: Vec<Step>,
    /// What is asked about for the first time, and what was asked before.
    pub waits: Vec<String>,
    pub carried: Vec<String>,
    /// The tasks of both, as their names outlive what would tell.
    pub tasks: BTreeMap<String, i64>,
    /// Of a daily report: what comes on the next day, and what comes at any
    /// other time.
    pub tomorrow: Vec<Step>,
    pub ahead: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub id: i64,
    pub kind: Kind,
    pub planned: Timestamp,
    /// What it tells of was done after this.
    pub since: Timestamp,
    pub at: Timestamp,
    pub body: Body,
    pub is_read: bool,
    /// What the secretary says to it, which can be nothing. Before it was
    /// asked, and where it could not, there is none.
    pub passages: Option<Vec<Passage>>,
    /// Why there are no words of the secretary, as a bare code, or an empty
    /// one where nobody asked it for any.
    pub unwritten: Option<String>,
}

impl Written {
    /// Whether the secretary's words are still to come.
    pub fn is_to_be_worded(&self) -> bool {
        self.passages.is_none() && self.unwritten.is_none()
    }
}

pub struct Reports(Connection);

/// The first of the times after `after`.
fn next(times: &[Time], after: Timestamp, zone: &TimeZone) -> Option<Timestamp> {
    times.iter().map(|at| next_reading(after, *at, zone)).min()
}

/// The last of the times that is over at `now`.
fn last(times: &[Time], now: Timestamp, zone: &TimeZone) -> Option<Timestamp> {
    let today = now.to_zoned_datetime(zone.clone()).date();
    let days = [Some(today), today.yesterday().ok()];
    let all = days.into_iter().flatten().flat_map(|day| {
        let at = move |time: &Time| day.to_datetime(*time).to_zoned_datetime(zone.clone());
        times.iter().filter_map(move |time| at(time).ok())
    });
    all.map(|at| at.timestamp()).filter(|at| *at <= now).max()
}

fn midnight(of: Timestamp, zone: &TimeZone) -> Timestamp {
    let day = of.to_zoned_datetime(zone.clone()).start_of_day();
    day.map_or(of, |day| day.timestamp())
}

/// What is over before this cannot wait to be asked about in a report. A daily
/// report asks nothing, so it does not count.
pub fn cannot_wait_until(times: &Times, now: Timestamp, zone: &TimeZone) -> Timestamp {
    match next(&times.at, now, zone) {
        Some(next) => next + TO_ACT,
        None => now + NEAR,
    }
}

/// Of each kind what is still to be written today, or else the first after
/// today.
pub fn upcoming(times: &Times, now: Timestamp, zone: &TimeZone) -> Vec<(Kind, Timestamp)> {
    let day = |at: Timestamp| at.to_zoned_datetime(zone.clone()).date();
    let mut all = Vec::new();
    for kind in Kind::ALL {
        let times = kind.times(times).iter();
        let of: Vec<Timestamp> = times.map(|time| next_reading(now, *time, zone)).collect();
        let first = of.iter().min().copied();
        let is_near = |at: &Timestamp| day(*at) == day(now) || Some(*at) == first;
        all.extend(of.into_iter().filter(is_near).map(|at| (kind, at)));
    }
    all.sort_by_key(|(_, at)| *at);
    all.dedup();
    all
}

fn body(facts: &Facts, before: Option<&Written>, asked: &BTreeSet<String>, of: &Plan) -> Body {
    let told = |task, at| {
        let mut told = before.iter().flat_map(|before| &before.body.done);
        told.any(|step| step.task == task && step.at == at)
    };
    let done = facts.done.iter().filter(|(_, at)| *at >= of.since);
    let done = done.map(|&(task, at)| Step {
        task,
        at,
        seen: told(task, at),
    });
    let mut body = Body::default();
    match of.kind {
        Kind::Report => {
            body.done = done.filter(|step| !step.seen).collect();
            let waits = facts.waits.iter().cloned();
            (body.carried, body.waits) = waits.partition(|one| asked.contains(one));
            body.tasks = facts.tasks.clone();
        }
        Kind::Daily => {
            body.done = done.collect();
            let day = of.planned.to_zoned_datetime(of.zone.clone()).date();
            let mut planned = facts.planned.clone();
            planned.retain(|(_, at)| *at > of.now);
            planned.sort_by_key(|(task, at)| (*at, *task));
            let steps = planned.into_iter().map(|(task, at)| Step {
                task,
                at,
                seen: false,
            });
            let is_next = |step: &Step| {
                let at = step.at.to_zoned_datetime(of.zone.clone()).date();
                day.tomorrow().is_ok_and(|next| at == next)
            };
            (body.tomorrow, body.ahead) = steps.partition(is_next);
        }
    }
    body
}

/// Whether there is anything in it that the one before did not say.
fn is_worth_it(body: &Body, before: Option<&Written>, of: &Plan) -> bool {
    let is_new = body.done.iter().any(|step| !step.seen) || !body.waits.is_empty();
    let day = |at: Timestamp| midnight(at, &of.zone);
    let is_first = before.is_none_or(|before| day(before.planned) != day(of.planned));
    let told = |step: &Step| {
        let before = before.iter().map(|before| &before.body);
        let mut steps = before.flat_map(|body| body.tomorrow.iter().chain(&body.ahead));
        steps.any(|other| other == step)
    };
    let mut comes = body.tomorrow.iter().chain(&body.ahead);
    // What comes tomorrow is told again on the evening before.
    let comes = (is_first && !body.tomorrow.is_empty()) || comes.any(|step| !told(step));
    is_new || comes
}

/// One that is being written.
struct Plan {
    kind: Kind,
    planned: Timestamp,
    since: Timestamp,
    now: Timestamp,
    zone: TimeZone,
}

impl Reports {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.reports())?;
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "secure_delete", true)?;
        create_schema(&connection, SCHEMA)?;
        add_words(&connection)?;
        Ok(Self(connection))
    }

    /// The time for which one is to be written now. Whatever number was missed,
    /// it is one, and the times before the person set them do not count.
    pub fn due(
        &self,
        kind: Kind,
        times: &Times,
        now: Timestamp,
        zone: &TimeZone,
    ) -> Result<Option<Timestamp>> {
        let times = kind.times(times);
        let written: Vec<String> = times.iter().map(Time::to_string).collect();
        let written = written.join(",");
        let known = self.plan(kind)?;
        let settled = match known {
            // One from the future was settled before the clock was set back.
            Some((known, settled)) if known == written && settled <= now => settled,
            _ => {
                self.0.execute(
                    "INSERT INTO plans VALUES(?1,?2,?3)
                     ON CONFLICT(kind) DO UPDATE SET times=?2, settled=?3",
                    params![kind.name(), written, now.as_millisecond()],
                )?;
                return Ok(None);
            }
        };
        let Some(planned) = last(times, now, zone).filter(|last| *last > settled) else {
            return Ok(None);
        };
        let is_missed = now.duration_since(planned) > MISSED;
        let is_soon = next(times, now, zone).is_some_and(|next| next < now + SOON);
        Ok((!is_missed || !is_soon).then_some(planned))
    }

    /// From when on one that is planned for then tells.
    pub fn since(&self, kind: Kind, planned: Timestamp, zone: &TimeZone) -> Result<Timestamp> {
        let before = self.last(kind)?.map(|before| before.at);
        let midnight = midnight(planned, zone);
        Ok(match (kind, before) {
            // Nothing was worth telling until then.
            (_, None) => {
                let settled = self.plan(kind)?.map(|(_, settled)| settled);
                settled.map_or(midnight, |settled| settled.min(midnight))
            }
            (Kind::Report, Some(before)) => before,
            // What was done late in the evening is in no other.
            (Kind::Daily, Some(before)) => before.min(midnight),
        })
    }

    /// Writes the one that is due from the records, unless it would say nothing
    /// new, and tells which it is.
    pub fn write(
        &mut self,
        kind: Kind,
        planned: Timestamp,
        facts: &Facts,
        now: Timestamp,
        zone: &TimeZone,
    ) -> Result<Option<i64>> {
        let before = self.last(kind)?;
        let plan = Plan {
            kind,
            planned,
            since: self.since(kind, planned, zone)?,
            now,
            zone: zone.clone(),
        };
        let body = body(facts, before.as_ref(), &self.asked()?, &plan);
        let is_worth_it = is_worth_it(&body, before.as_ref(), &plan);
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if is_worth_it {
            tx.execute(
                "INSERT INTO reports(kind,planned,since,at,body) VALUES(?1,?2,?3,?4,?5)",
                params![
                    kind.name(),
                    planned.as_millisecond(),
                    plan.since.as_millisecond(),
                    // The tasks tell the time in whole seconds.
                    now.as_second() * 1000,
                    serde_json::to_string(&body)?,
                ],
            )?;
        }
        let id = is_worth_it.then(|| tx.last_insert_rowid());
        for one in &body.waits {
            tx.execute("INSERT OR IGNORE INTO asked VALUES(?1)", [one])?;
        }
        tx.execute(
            "UPDATE plans SET settled=?2 WHERE kind=?1",
            params![kind.name(), planned.as_millisecond()],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Forgets what a report asked about and does not wait any more.
    pub fn keep_asked(&mut self, waits: &[String]) -> Result<()> {
        let asked = self.asked()?;
        for gone in asked.iter().filter(|one| !waits.contains(one)) {
            self.0.execute("DELETE FROM asked WHERE id=?1", [gone])?;
        }
        Ok(())
    }

    /// What a report asked about and still waits.
    fn asked(&self) -> Result<BTreeSet<String>> {
        let mut statement = self.0.prepare_cached("SELECT id FROM asked")?;
        let asked = statement.query_map([], |row| row.get(0))?;
        Ok(asked.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether another one comes so soon after one planned for then that both
    /// are told of together.
    pub fn is_more_to_come(
        &self,
        after: Timestamp,
        times: &Times,
        zone: &TimeZone,
    ) -> Result<bool> {
        for kind in Kind::ALL {
            let settled = self.plan(kind)?.map(|(_, settled)| settled);
            let next = settled.and_then(|settled| next(kind.times(times), settled, zone));
            if next.is_some_and(|next| next <= after + TOGETHER) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The latest first.
    pub fn latest(&self, limit: u32) -> Result<Vec<Written>> {
        self.find("ORDER BY id DESC LIMIT ?1", [limit])
    }

    /// The latest, and those before them that nobody read. The latest first.
    pub fn listed(&self, limit: u32) -> Result<Vec<Written>> {
        let latest = "SELECT id FROM reports ORDER BY id DESC LIMIT ?1";
        let which = format!("WHERE read IS NULL OR id IN ({latest}) ORDER BY id DESC");
        self.find(&which, [limit])
    }

    pub fn one(&self, id: i64) -> Result<Option<Written>> {
        Ok(self.find("WHERE id=?1", [id])?.pop())
    }

    pub fn last(&self, kind: Kind) -> Result<Option<Written>> {
        let which = "WHERE kind=?1 ORDER BY id DESC LIMIT 1";
        Ok(self.find(which, [kind.name()])?.pop())
    }

    /// Whether it begins where one before it ended, which told of that moment.
    pub fn goes_on(&self, of: &Written) -> Result<bool> {
        let which = "WHERE kind=?1 AND at=?2 AND id<?3";
        let since = of.since.as_millisecond();
        let before = self.find(which, params![of.kind.name(), since, of.id])?;
        Ok(!before.is_empty())
    }

    /// Those planned from `from` on and before `to`, the first one first.
    pub fn planned_within(&self, from: Timestamp, to: Timestamp) -> Result<Vec<Written>> {
        let which = "WHERE planned>=?1 AND planned<?2 ORDER BY planned, id";
        self.find(which, [from.as_millisecond(), to.as_millisecond()])
    }

    /// The person read it. Tells which it is, or nothing where there is none.
    pub fn read(&mut self, id: i64, now: Timestamp) -> Result<Option<Written>> {
        let sql = "UPDATE reports SET read=?2 WHERE id=?1 AND read IS NULL";
        self.0.execute(sql, params![id, now.as_millisecond()])?;
        self.one(id)
    }

    /// Those the secretary is still to be asked for words to, the first one
    /// first.
    pub fn to_be_worded(&self) -> Result<Vec<Written>> {
        self.find(
            "WHERE passages IS NULL AND unwritten IS NULL ORDER BY id",
            [],
        )
    }

    /// Keeps what the secretary says to it without what it said within the week
    /// before, or the code of why it says nothing. The first answer stands. What
    /// the person read already gets no words, as they would not see them.
    pub fn word(&self, id: i64, said: std::result::Result<&[Passage], &str>) -> Result<()> {
        let alone = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let told = self.find(
            "WHERE passages IS NOT NULL AND at>=(SELECT at FROM reports WHERE id=?1)-?2",
            [id, WEEK.as_millis().try_into().unwrap_or(i64::MAX)],
        )?;
        let is_read = self.find("WHERE id=?1 AND read IS NOT NULL", [id])?;
        let said = match is_read.is_empty() {
            true => said,
            false => said.and(Err(READ_ALREADY)),
        };
        let told: Vec<Passage> = told
            .into_iter()
            .filter_map(|one| one.passages)
            .flatten()
            .collect();
        let news = said.ok().map(|said| {
            let mut news: Vec<&Passage> = Vec::new();
            for one in said {
                let mut before = told.iter().chain(news.iter().copied());
                if !before.any(|other| other.says_the_same(one)) {
                    news.push(one);
                }
            }
            news
        });
        let passages = news.as_ref().map(serde_json::to_string).transpose()?;
        alone.execute(
            "UPDATE reports SET passages=?2, unwritten=?3
             WHERE id=?1 AND passages IS NULL AND unwritten IS NULL",
            params![id, passages, said.err()],
        )?;
        Ok(alone.commit()?)
    }

    /// Those in which the secretary's words hold the text.
    pub fn find_text(&self, text: &str) -> Result<Vec<i64>> {
        let worded = self.find("WHERE passages IS NOT NULL ORDER BY id", [])?;
        let holds = |one: &Written| {
            let mut passages = one.passages.iter().flatten();
            passages.any(|passage| passage.text.contains(text))
        };
        Ok(worded
            .iter()
            .filter(|one| holds(one))
            .map(|one| one.id)
            .collect())
    }

    /// Removes the secretary's words for good. The rest holds no text, and
    /// says what was told already.
    pub fn erase(&self, id: i64) -> Result<bool> {
        let sql =
            "UPDATE reports SET passages=NULL, unwritten='' WHERE id=?1 AND passages IS NOT NULL";
        let is_erased = self.0.execute(sql, [id])? > 0;
        let truncate = "PRAGMA wal_checkpoint(TRUNCATE)";
        self.0.query_row(truncate, [], |_| Ok(()))?;
        Ok(is_erased)
    }

    /// Removes the words of every report that rest on the record, and names those
    /// reports.
    pub fn erase_by(&self, record: &Record) -> Result<Vec<i64>> {
        let mut erased = Vec::new();
        for one in self.find("WHERE passages IS NOT NULL ORDER BY id", [])? {
            let mut passages = one.passages.iter().flatten();
            if passages.any(|passage| passage.from.contains(record)) && self.erase(one.id)? {
                erased.push(one.id);
            }
        }
        Ok(erased)
    }

    fn plan(&self, kind: Kind) -> Result<Option<(String, Timestamp)>> {
        let sql = "SELECT times,settled FROM plans WHERE kind=?1";
        let plan = self
            .0
            .query_row(sql, [kind.name()], |row| Ok((row.get(0)?, time(row, 1)?)));
        Ok(plan.optional()?)
    }

    fn find(&self, which: &str, values: impl rusqlite::Params) -> Result<Vec<Written>> {
        let sql = format!(
            "SELECT id,kind,planned,since,at,body,read IS NOT NULL,unwritten,passages
             FROM reports {which}"
        );
        let mut statement = self.0.prepare_cached(&sql)?;
        let rows = statement.query_map(values, |row| {
            let kind: String = row.get(1)?;
            let body: String = row.get(5)?;
            let written = Written {
                id: row.get(0)?,
                kind: match kind == Kind::Daily.name() {
                    true => Kind::Daily,
                    false => Kind::Report,
                },
                planned: time(row, 2)?,
                since: time(row, 3)?,
                at: time(row, 4)?,
                body: Body::default(),
                is_read: row.get(6)?,
                unwritten: row.get(7)?,
                passages: None,
            };
            Ok((written, body, row.get::<_, Option<String>>(8)?))
        })?;
        let mut found = Vec::new();
        for row in rows {
            let (written, body, passages) = row?;
            found.push(Written {
                body: serde_json::from_str(&body)?,
                passages: passages
                    .map(|said| serde_json::from_str(&said))
                    .transpose()?,
                ..written
            });
        }
        Ok(found)
    }
}

/// Adds what the secretary says to reports that were written without it.
fn add_words(connection: &Connection) -> Result<()> {
    let is_there = |connection: &Connection| -> Result<bool> {
        let sql = "SELECT count(*) FROM pragma_table_info('reports') WHERE name='passages'";
        Ok(connection.query_row(sql, [], |row| row.get::<_, i64>(0))? > 0)
    };
    if is_there(connection)? {
        return Ok(());
    }
    // Another process can be about to add it too.
    let alone = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    if !is_there(&alone)? {
        alone.execute_batch(
            "ALTER TABLE reports ADD COLUMN passages TEXT;
             ALTER TABLE reports ADD COLUMN unwritten TEXT;
             UPDATE reports SET unwritten='';",
        )?;
    }
    Ok(alone.commit()?)
}

fn time(row: &Row, at: usize) -> rusqlite::Result<Timestamp> {
    Ok(Timestamp::from_millisecond(row.get(at)?).unwrap_or_default())
}

#[cfg(test)]
mod tests;
