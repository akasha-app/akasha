//! What waits for the person and cannot wait for long: which of it that is,
//! and when they are told. Who tells them is not decided here, and the time is
//! an argument.

use crate::consent;
use crate::crew::{self, Errand};
use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

/// How far off a deadline is that the person is interrupted for.
const SOON: SignedDuration = SignedDuration::from_hours(24);
/// How long is waited for more before the person is told.
const GATHERED: SignedDuration = SignedDuration::from_mins(1);
/// How long a message has to itself, unless something is over before that.
const APART: SignedDuration = SignedDuration::from_mins(15);
/// How long before a deadline the person is reminded at the earliest.
const REMINDED: SignedDuration = SignedDuration::from_hours(1);
/// With less time than this left, being reminded later helps nobody.
const WORTH_IT: SignedDuration = SignedDuration::from_mins(20);

/// How long after a message could not be changed that is tried again, with
/// twice the pause each time.
const AGAIN: SignedDuration = SignedDuration::from_mins(1);
const TRIES: u32 = 5;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS pressing(
  id TEXT PRIMARY KEY,
  seen INTEGER NOT NULL,
  told INTEGER,
  off INTEGER,
  reminded INTEGER,
  can_wait INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS notices(
  kind TEXT PRIMARY KEY,
  body TEXT NOT NULL);
";

/// Something that waits for the person.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Waits {
    /// Another question of the same task has another one.
    pub id: String,
    /// Until when what the person does about it is of use.
    pub until: Option<Timestamp>,
    pub because: Option<String>,
    /// Why it cannot wait whatever the hour, as a bare code.
    pub code: Option<&'static str>,
    /// Whether they learn of it in the conversation it belongs to.
    pub heard: bool,
    /// Whether it asks something of them, and is not only to be read.
    pub asks: bool,
}

/// One that cannot wait, as it is shown.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Pressing {
    pub wait: String,
    pub why: Option<String>,
    pub code: Option<&'static str>,
    pub due: Option<Timestamp>,
    /// When the person would be told once more if they put it off now.
    pub remind: Option<Timestamp>,
    /// Whether it is back after they did.
    pub again: bool,
}

/// One the person set aside.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Later {
    pub wait: String,
    pub why: Aside,
    pub again: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Aside {
    /// To be told of once more in time.
    PutOff,
    /// It did not press in the first place.
    CanWait,
}

#[derive(Debug, Default, PartialEq)]
pub struct View {
    /// What is over first comes first.
    pub urgent: Vec<Pressing>,
    pub later: Vec<Later>,
    /// How many others ask something of a person who was not told of them.
    pub rest: usize,
}

/// What is to be done about the one message that tells of it all. It comes
/// again until it is noted what became of it.
#[derive(Debug, PartialEq)]
pub enum Step {
    Nothing,
    /// The same key stands for the same message, however often it is sent.
    Tell {
        key: String,
        text: String,
        /// Whether an earlier try can have sent it.
        may_be_out: bool,
    },
    /// Changes what a message says without a sound.
    Reword {
        mark: String,
        text: String,
    },
    TakeBack {
        mark: String,
    },
}

#[derive(Clone, Debug, Default)]
struct Row {
    seen: Timestamp,
    told: Option<Timestamp>,
    off: Option<Timestamp>,
    reminded: bool,
    can_wait: bool,
}

impl Notice {
    fn begin_anew(&mut self) {
        (self.tries, self.again) = (0, None);
    }
}

/// The message that stands, and the one on its way.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Notice {
    /// Counts the messages, for their keys.
    n: u64,
    draft: Option<Draft>,
    mark: Option<String>,
    text: String,
    at: Option<Timestamp>,
    /// Those that another took the place of.
    gone: Vec<String>,
    /// How often the next change failed, and when it is tried again.
    tries: u32,
    again: Option<Timestamp>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Draft {
    key: String,
    text: String,
    told: Vec<String>,
    reminded: Vec<String>,
    /// An earlier start can have sent it and ended before it learned what
    /// became of it.
    may_be_out: bool,
}

pub struct Attention(Connection);

/// When the person is told once more of what they were told of, or put off, at
/// `from`.
fn remind_at(from: Timestamp, until: Timestamp) -> Option<Timestamp> {
    let left = until.duration_since(from);
    (left >= WORTH_IT).then(|| (from + left / 2).max(until - REMINDED))
}

impl Row {
    /// Only once for each.
    fn reminds_at(&self, until: Option<Timestamp>) -> Option<Timestamp> {
        let from = self.off.or(self.told).filter(|_| !self.reminded)?;
        remind_at(from, until?)
    }

    /// When the person is to hear of it, if nothing else was told just now.
    fn rings_at(&self, until: Option<Timestamp>) -> Option<Timestamp> {
        match self.told.or(self.off) {
            None => Some(self.seen + GATHERED),
            Some(_) => self.reminds_at(until),
        }
    }
}

impl Waits {
    fn presses(&self, row: &Row, now: Timestamp) -> bool {
        let is_soon = |until| until > now && until < now + SOON;
        !row.can_wait && (self.code.is_some() || self.until.is_some_and(is_soon))
    }

    /// Until when it is out of the person's sight.
    fn is_off_until(&self, row: &Row, now: Timestamp) -> Option<Timestamp> {
        row.off
            .and_then(|_| row.reminds_at(self.until))
            .filter(|at| *at > now)
    }

    fn shown(&self, row: &Row, now: Timestamp) -> Pressing {
        let once_more = !row.reminded && row.off.is_none();
        let remind = self.until.filter(|_| once_more);
        Pressing {
            wait: self.id.clone(),
            why: self.because.clone(),
            code: self.code,
            due: self.until,
            remind: remind.and_then(|until| remind_at(now, until)),
            again: row.off.is_some(),
        }
    }
}

fn view(waits: &[Waits], rows: &HashMap<String, Row>, now: Timestamp) -> View {
    let mut view = View::default();
    for one in waits {
        let fresh = Row {
            seen: now,
            ..Row::default()
        };
        let row = rows.get(&one.id).unwrap_or(&fresh);
        if row.can_wait {
            view.later.push(Later {
                wait: one.id.clone(),
                why: Aside::CanWait,
                again: None,
            });
        } else if !one.presses(row, now) {
            let is_known = one.heard || row.told.or(row.off).is_some();
            view.rest += usize::from(one.asks && !is_known);
        } else if let Some(at) = one.is_off_until(row, now) {
            view.later.push(Later {
                wait: one.id.clone(),
                why: Aside::PutOff,
                again: Some(at),
            });
        } else {
            view.urgent.push(one.shown(row, now));
        }
    }
    let due = |one: &Pressing| one.due.unwrap_or(Timestamp::MIN);
    view.urgent.sort_by_key(due);
    view
}

impl Attention {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.attention())?;
        connection.busy_timeout(PATIENCE)?;
        create_schema(&connection, SCHEMA)?;
        Ok(Self(connection))
    }

    pub fn view(&self, waits: &[Waits], now: Timestamp) -> Result<View> {
        Ok(view(waits, &rows(&self.0)?, now))
    }

    /// The person wants to hear of them once more in time. False, and nothing
    /// is put off, where that cannot be for one: it has no deadline, it is too
    /// close, or they were reminded.
    pub fn put_off(&mut self, chosen: &[&Waits], now: Timestamp) -> Result<bool> {
        let tx = self.begin()?;
        let mut rows = rows(&tx)?;
        for one in chosen {
            let row = rows.remove(&one.id).unwrap_or_default();
            if !one.presses(&row, now) || one.shown(&row, now).remind.is_none() {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO pressing(id,seen,off) VALUES(?1,?2,?2)
                 ON CONFLICT(id) DO UPDATE SET off=?2",
                params![one.id, now.as_millisecond()],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    /// The person says that they did not press.
    pub fn let_wait(&mut self, chosen: &[&Waits], now: Timestamp) -> Result<()> {
        let tx = self.begin()?;
        for one in chosen {
            tx.execute(
                "INSERT INTO pressing(id,seen,can_wait) VALUES(?1,?2,1)
                 ON CONFLICT(id) DO UPDATE SET can_wait=1",
                params![one.id, now.as_millisecond()],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// Notes what waits now and returns what is to be done about it. `words`
    /// writes the message for so many, the first of which is over at a time.
    pub fn step(
        &mut self,
        waits: &[Waits],
        now: Timestamp,
        words: impl Fn(usize, Option<Timestamp>) -> String,
    ) -> Result<Step> {
        let tx = self.begin()?;
        let mut rows = rows(&tx)?;
        for id in rows.keys() {
            if !waits.iter().any(|one| one.id == *id) {
                tx.execute("DELETE FROM pressing WHERE id=?", [id])?;
            }
        }
        for one in waits {
            let is_new = !rows.contains_key(&one.id);
            let row = rows.entry(one.id.clone()).or_insert_with(|| Row {
                seen: now,
                ..Row::default()
            });
            if is_new && one.presses(row, now) {
                let sql = "INSERT INTO pressing(id,seen) VALUES(?1,?2)";
                tx.execute(sql, params![one.id, row.seen.as_millisecond()])?;
            }
            // Not written down: where the conversation cannot be told after
            // all, this has to ring.
            if one.heard {
                row.told = row.told.or(Some(row.seen));
            }
        }
        let urgent = view(waits, &rows, now).urgent;
        let first = urgent.iter().filter_map(|one| one.due).min();
        let text = words(urgent.len(), first);
        let mut notice = notice(&tx)?;
        if let Some(draft) = &mut notice.draft {
            draft.may_be_out = true;
        } else if rings(&urgent, &rows, notice.at, now) {
            let is_untold =
                |one: &&Pressing| rows[&one.wait].told.or(rows[&one.wait].off).is_none();
            let (untold, told): (Vec<&Pressing>, Vec<&Pressing>) =
                urgent.iter().partition(is_untold);
            let is_due = |one: &&&Pressing| {
                let at = rows[&one.wait].reminds_at(one.due);
                at.is_some_and(|at| at <= now)
            };
            let names = |of: &[&Pressing]| -> Vec<String> {
                of.iter().map(|one| one.wait.clone()).collect()
            };
            let reminded: Vec<&Pressing> = told.iter().filter(is_due).copied().collect();
            notice.draft = Some(Draft {
                // The time keeps it apart from those of a file that is gone.
                key: format!("pressing-{}-{}", notice.n, now.as_millisecond()),
                text: text.clone(),
                told: names(&untold),
                reminded: names(&reminded),
                may_be_out: false,
            });
        }
        let step = if let Some(draft) = &notice.draft {
            Step::Tell {
                key: draft.key.clone(),
                text: draft.text.clone(),
                may_be_out: draft.may_be_out,
            }
        } else {
            if urgent.is_empty() {
                notice.gone.extend(notice.mark.take());
            }
            if notice.tries >= TRIES {
                match notice.gone.is_empty() {
                    true => notice.text.clone_from(&text),
                    false => drop(notice.gone.remove(0)),
                }
                notice.begin_anew();
            }
            match (notice.gone.first(), &notice.mark) {
                _ if notice.again.is_some_and(|again| again > now) => Step::Nothing,
                (Some(mark), _) => Step::TakeBack { mark: mark.clone() },
                (None, Some(mark)) if notice.text != text => Step::Reword {
                    mark: mark.clone(),
                    text,
                },
                _ => Step::Nothing,
            }
        };
        save(&tx, &notice)?;
        tx.commit()?;
        Ok(step)
    }

    /// The message is out. Without a mark nobody can change it later.
    pub fn note_told(&mut self, mark: Option<String>, now: Timestamp) -> Result<()> {
        let tx = self.begin()?;
        let mut notice = notice(&tx)?;
        let Some(draft) = notice.draft.take() else {
            return Ok(());
        };
        for id in &draft.told {
            let sql = "UPDATE pressing SET told=?2 WHERE id=?1";
            tx.execute(sql, params![id, now.as_millisecond()])?;
        }
        for id in &draft.reminded {
            let sql = "UPDATE pressing SET reminded=?2 WHERE id=?1";
            tx.execute(sql, params![id, now.as_millisecond()])?;
        }
        notice.n += 1;
        notice.gone.extend(notice.mark.take());
        notice.mark = mark;
        notice.text = draft.text;
        notice.at = Some(now);
        notice.begin_anew();
        save(&tx, &notice)?;
        Ok(tx.commit()?)
    }

    /// Nothing was sent, not by an earlier try either.
    pub fn note_unsent(&mut self) -> Result<()> {
        self.change(|notice| {
            notice.draft = None;
        })
    }

    /// It certainly did not arrive. Its key stands for that, so the next one
    /// has another.
    pub fn note_untold(&mut self) -> Result<()> {
        self.change(|notice| {
            notice.n += 1;
            notice.draft = None;
        })
    }

    pub fn note_reworded(&mut self, text: &str) -> Result<()> {
        self.change(|notice| {
            notice.text = text.into();
            notice.begin_anew();
        })
    }

    pub fn note_taken_back(&mut self, mark: &str) -> Result<()> {
        self.change(|notice| {
            notice.gone.retain(|one| one != mark);
            notice.begin_anew();
        })
    }

    /// The change failed. After several tries that count, the message is left
    /// as it is.
    pub fn note_unchanged(&mut self, counts: bool, now: Timestamp) -> Result<()> {
        self.change(|notice| {
            notice.again = Some(now + AGAIN * 2_i32.pow(notice.tries));
            notice.tries += u32::from(counts);
        })
    }

    fn change(&mut self, how: impl FnOnce(&mut Notice)) -> Result<()> {
        let tx = self.begin()?;
        let mut notice = notice(&tx)?;
        how(&mut notice);
        save(&tx, &notice)?;
        Ok(tx.commit()?)
    }

    fn begin(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

/// Whether a message goes out now. One that was told a moment ago holds back
/// the next, but not past the end of what it is about.
fn rings(
    urgent: &[Pressing],
    rows: &HashMap<String, Row>,
    last: Option<Timestamp>,
    now: Timestamp,
) -> bool {
    // One from the future was told before the clock was set back.
    let next = last.filter(|last| *last <= now).map(|last| last + APART);
    urgent.iter().any(|one| {
        let at = rows[&one.wait].rings_at(one.due);
        // Told at the very end, it would come too late.
        let is_over = |next| one.due.is_some_and(|due| due <= next + GATHERED);
        let is_held = next.is_some_and(|next| next > now && !is_over(next));
        at.is_some_and(|at| at <= now) && !is_held
    })
}

fn rows(connection: &Connection) -> Result<HashMap<String, Row>> {
    let sql = "SELECT id,seen,told,off,reminded IS NOT NULL,can_wait FROM pressing";
    let mut statement = connection.prepare_cached(sql)?;
    let time = |at: Option<i64>| at.and_then(|at| Timestamp::from_millisecond(at).ok());
    let rows = statement.query_map([], |row| {
        let read = Row {
            seen: time(row.get(1)?).unwrap_or_default(),
            told: time(row.get(2)?),
            off: time(row.get(3)?),
            reminded: row.get(4)?,
            can_wait: row.get(5)?,
        };
        Ok((row.get(0)?, read))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn notice(connection: &Connection) -> Result<Notice> {
    let sql = "SELECT body FROM notices WHERE kind='pressing'";
    let body: Option<String> = connection.query_row(sql, [], |row| row.get(0)).optional()?;
    Ok(body.map_or_else(|| Ok(Notice::default()), |body| serde_json::from_str(&body))?)
}

fn save(connection: &Connection, notice: &Notice) -> Result<()> {
    let body = serde_json::to_string(notice)?;
    // It is looked at every few seconds and seldom changes.
    let sql = "INSERT INTO notices VALUES('pressing',?1)
               ON CONFLICT(kind) DO UPDATE SET body=?1 WHERE body<>?1";
    connection.execute(sql, [body])?;
    Ok(())
}

/// All that waits for the person, from where it is kept.
pub struct Found {
    /// The open tasks.
    pub open: Vec<Value>,
    /// Those with a report nobody read, open or not.
    pub reported: Vec<Value>,
    pub actions: Vec<consent::Asked>,
    /// The actions of which the person learns in the direct conversation.
    pub heard: BTreeSet<String>,
    pub questions: Vec<crew::Asked>,
    /// Those under way.
    pub errands: Vec<Errand>,
    /// The accounts to sign in to again, and those of them from which nothing
    /// arrives until then.
    pub signed_out: BTreeSet<String>,
    pub silent: BTreeSet<String>,
}

impl Found {
    pub fn waits(&self) -> Vec<Waits> {
        let accounts = self.signed_out.iter().map(|id| Waits {
            id: format!("account:{id}"),
            code: self.silent.contains(id).then_some("signed_out"),
            asks: true,
            ..Waits::default()
        });
        let actions = self.actions.iter().map(|asked| {
            let action = &asked.action;
            let task = action.subject.strip_prefix("task:");
            let of_task = self.deadline_of(task.and_then(|task| task.parse().ok()));
            let own = (action.until, None);
            let (until, because) = match (action.until, of_task.0) {
                (_, None) => own,
                (Some(until), Some(of_task)) if until <= of_task => own,
                _ => of_task,
            };
            Waits {
                // Asked anew, it is another question.
                id: format!("action:{}@{}", action.id, asked.round),
                until,
                because,
                heard: self.heard.contains(&action.id),
                asks: true,
                ..Waits::default()
            }
        });
        let crew = self.questions.iter().map(|asked| {
            let errand = self.errands.iter().find(|one| one.id == asked.errand);
            let (until, because) = self.deadline_of(errand.map(|errand| errand.wish.task));
            Waits {
                id: format!("crew:{}", asked.id),
                until,
                because,
                asks: true,
                ..Waits::default()
            }
        });
        let asking = self.open.iter().filter(|task| is_unanswered(task));
        let questions = asking.map(|task| {
            let (until, because) = deadline(task);
            Waits {
                id: question(task),
                until,
                because,
                asks: true,
                ..Waits::default()
            }
        });
        let reports = self.reported.iter();
        let reports = reports.flat_map(|task| task["unread"].as_array().into_iter().flatten());
        let reports = reports.map(|report| {
            let (until, because) = deadline(report);
            Waits {
                id: format!("report:{}", report["id"].as_str().unwrap_or_default()),
                until,
                because,
                ..Waits::default()
            }
        });
        let all = accounts.chain(actions).chain(crew);
        all.chain(questions).chain(reports).collect()
    }

    /// That of an open task.
    fn deadline_of(&self, task: Option<i64>) -> (Option<Timestamp>, Option<String>) {
        let task = task.and_then(|id| self.open.iter().find(|task| task["id"] == id));
        task.map(deadline).unwrap_or_default()
    }
}

fn is_unanswered(task: &Value) -> bool {
    task["question"].is_string() && task["answer"].is_null()
}

fn deadline(of: &Value) -> (Option<Timestamp>, Option<String>) {
    let until = of["until"].as_str().and_then(|until| until.parse().ok());
    (until, of["because"].as_str().map(String::from))
}

/// Names the question a task asks now.
pub fn question(task: &Value) -> String {
    format!(
        "question:{}",
        task["asked"]["id"].as_str().unwrap_or_default()
    )
}

#[cfg(test)]
mod tests;
