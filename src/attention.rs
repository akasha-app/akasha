//! What waits for the person and cannot wait for long: which of it that is,
//! and when they are told. Who tells them is not decided here, and the time is
//! an argument.

use crate::consent;
use crate::crew::{self, Errand};
use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use crate::reports::{Kind, Written};
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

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
/// How long a correction is kept, which is as long as the Journal.
const KEEP: SignedDuration = SignedDuration::from_hours(30 * 24);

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
CREATE TABLE IF NOT EXISTS corrections(
  wait TEXT NOT NULL,
  said TEXT NOT NULL,
  task INTEGER,
  seen INTEGER NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY(wait,said));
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
    /// The last report, where that asks about it.
    pub asked: Option<i64>,
    /// The task it is about.
    pub task: Option<i64>,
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

/// What the person says about when they were asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corrected {
    /// It was no reason to interrupt them.
    CanWait,
    /// A report was too late for it.
    Sooner,
}

impl Corrected {
    fn name(self) -> &'static str {
        match self {
            Self::CanWait => "can_wait",
            Self::Sooner => "sooner",
        }
    }
}

/// It names what it is about and quotes nothing of it, so that what is erased
/// there is not left here.
#[derive(Clone, Debug, PartialEq)]
pub struct Correction {
    pub wait: String,
    /// The task it was about, where that was known.
    pub task: Option<i64>,
    pub said: Corrected,
    /// When what the person saw was written.
    pub seen: Timestamp,
    pub at: Timestamp,
}

#[derive(Debug, Default, PartialEq)]
pub struct View {
    /// What is over first comes first.
    pub urgent: Vec<Pressing>,
    pub later: Vec<Later>,
    /// How many others ask something of a person who was not told of them.
    pub rest: usize,
}

/// What one message tells of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    /// What cannot wait.
    Pressing,
    /// The reports and daily reports.
    Reports,
}

impl Topic {
    fn name(self) -> &'static str {
        match self {
            Self::Pressing => "pressing",
            Self::Reports => "reports",
        }
    }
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

    fn draft(&self, of: Topic, text: String, now: Timestamp) -> Draft {
        Draft {
            // The time keeps it apart from those of a file that is gone.
            key: format!("{}-{}-{}", of.name(), self.n, now.as_millisecond()),
            text,
            told: Vec::new(),
            reminded: Vec::new(),
            named: Vec::new(),
            may_be_out: false,
        }
    }

    /// What is next, where `draft` is a message that goes out now and `text`
    /// what the one that stands is to say, if any is to.
    fn go_on(&mut self, draft: Option<Draft>, text: Option<String>, now: Timestamp) -> Step {
        if let Some(draft) = &mut self.draft {
            draft.may_be_out = true;
        } else {
            self.draft = draft;
        }
        if let Some(draft) = &self.draft {
            return Step::Tell {
                key: draft.key.clone(),
                text: draft.text.clone(),
                may_be_out: draft.may_be_out,
            };
        }
        if text.is_none() {
            self.gone.extend(self.mark.take());
        }
        let text = text.unwrap_or_default();
        if self.tries >= TRIES {
            match self.gone.is_empty() {
                true => self.text.clone_from(&text),
                false => drop(self.gone.remove(0)),
            }
            self.begin_anew();
        }
        match (self.gone.first(), &self.mark) {
            _ if self.again.is_some_and(|again| again > now) => Step::Nothing,
            (Some(mark), _) => Step::TakeBack { mark: mark.clone() },
            (None, Some(mark)) if self.text != text => Step::Reword {
                mark: mark.clone(),
                text,
            },
            _ => Step::Nothing,
        }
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
    /// The reports it tells of.
    #[serde(default)]
    named: Vec<i64>,
    /// What those ask about is not noted as told yet.
    #[serde(default)]
    is_news: bool,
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
    #[serde(default)]
    named: Vec<i64>,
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
    /// What is over before `soon` cannot wait.
    fn presses(&self, row: &Row, now: Timestamp, soon: Timestamp) -> bool {
        let is_soon = |until| until > now && until < soon;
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

fn view(waits: &[Waits], rows: &HashMap<String, Row>, now: Timestamp, soon: Timestamp) -> View {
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
        } else if !one.presses(row, now, soon) {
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

    /// What is over before `soon` cannot wait.
    pub fn view(&self, waits: &[Waits], now: Timestamp, soon: Timestamp) -> Result<View> {
        Ok(view(waits, &rows(&self.0)?, now, soon))
    }

    /// The person wants to hear of them once more in time. False, and nothing
    /// is put off, where that cannot be for one: it has no deadline, it is too
    /// close, or they were reminded.
    pub fn put_off(&mut self, chosen: &[&Waits], now: Timestamp, soon: Timestamp) -> Result<bool> {
        let tx = self.begin()?;
        let mut rows = rows(&tx)?;
        for one in chosen {
            let row = rows.remove(&one.id).unwrap_or_default();
            if !one.presses(&row, now, soon) || one.shown(&row, now).remind.is_none() {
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
            let of = Correction {
                wait: one.id.clone(),
                task: one.task,
                said: Corrected::CanWait,
                seen: now,
                at: now,
            };
            correct(&tx, &of)?;
        }
        Ok(tx.commit()?)
    }

    /// Keeps what the person said of a report, also where what it asked about
    /// is over by now.
    pub fn note_corrected(&mut self, correction: &Correction) -> Result<()> {
        let tx = self.begin()?;
        correct(&tx, correction)?;
        Ok(tx.commit()?)
    }

    pub fn forget_old(&self, now: Timestamp) -> Result<()> {
        let sql = "DELETE FROM corrections WHERE at<?1";
        self.0.execute(sql, [(now - KEEP).as_millisecond()])?;
        Ok(())
    }

    /// What the person corrected from then on, the first one first.
    pub fn corrections(&self, from: Timestamp) -> Result<Vec<Correction>> {
        let sql = "SELECT wait,said,seen,at,task FROM corrections WHERE at>=?1 ORDER BY at,rowid";
        let mut statement = self.0.prepare(sql)?;
        let time = |at| Timestamp::from_millisecond(at).unwrap_or_default();
        let rows = statement.query_map([from.as_millisecond()], |row| {
            let said: String = row.get(1)?;
            Ok(Correction {
                wait: row.get(0)?,
                said: match said == Corrected::Sooner.name() {
                    true => Corrected::Sooner,
                    false => Corrected::CanWait,
                },
                seen: time(row.get(2)?),
                at: time(row.get(3)?),
                task: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Notes what waits now and returns what is to be done about it. `words`
    /// writes the message for so many, the first of which is over at a time.
    pub fn step(
        &mut self,
        waits: &[Waits],
        now: Timestamp,
        soon: Timestamp,
        words: impl Fn(usize, Option<Timestamp>) -> String,
    ) -> Result<Step> {
        let tx = self.begin()?;
        let mut rows = rows(&tx)?;
        let mut reports = notice(&tx, Topic::Reports)?;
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
            if is_new && one.presses(row, now, soon) {
                let sql = "INSERT INTO pressing(id,seen) VALUES(?1,?2)";
                tx.execute(sql, params![one.id, row.seen.as_millisecond()])?;
            }
            // Only once the message is out. A report that is written can still
            // wait for another one, past the end of what it asks about.
            let is_named = one.asked.is_some_and(|id| reports.named.contains(&id));
            if let Some(told) = reports.at.filter(|_| reports.is_news && is_named)
                && row.told.is_none()
            {
                tx.execute(
                    "INSERT INTO pressing(id,seen,told) VALUES(?1,?2,?3)
                     ON CONFLICT(id) DO UPDATE SET told=?3",
                    params![one.id, row.seen.as_millisecond(), told.as_millisecond()],
                )?;
                row.told = Some(told);
            }
            // Not written down: where the conversation cannot be told after
            // all, this has to ring.
            let heard = one.heard.then_some(row.seen);
            row.told = row.told.or(heard);
        }
        // What is gone and waits again was not asked about.
        reports.is_news = false;
        save(&tx, Topic::Reports, &reports)?;
        let urgent = view(waits, &rows, now, soon).urgent;
        let first = urgent.iter().filter_map(|one| one.due).min();
        let text = words(urgent.len(), first);
        let mut notice = notice(&tx, Topic::Pressing)?;
        let rings = notice.draft.is_none() && rings(&urgent, &rows, notice.at, now);
        let draft = rings.then(|| {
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
            Draft {
                told: names(&untold),
                reminded: names(&reminded),
                ..notice.draft(Topic::Pressing, text.clone(), now)
            }
        });
        let text = (!urgent.is_empty()).then_some(text);
        let step = notice.go_on(draft, text, now);
        save(&tx, Topic::Pressing, &notice)?;
        tx.commit()?;
        Ok(step)
    }

    /// The same for the reports, of which `written` holds the latest. Nobody is
    /// told of one they read, nor while another `is_to_come` so soon after the
    /// time of the first that both are told of together.
    pub fn step_reports(
        &mut self,
        written: &[Written],
        is_to_come: impl FnOnce(Timestamp) -> Result<bool>,
        now: Timestamp,
        words: impl Fn(&[Kind]) -> String,
    ) -> Result<Step> {
        let tx = self.begin()?;
        let mut notice = notice(&tx, Topic::Reports)?;
        let last = notice.named.iter().max().copied().unwrap_or_default();
        let untold = written.iter().filter(|one| one.id > last && !one.is_read);
        let untold: Vec<&Written> = untold.collect();
        let first = untold.iter().map(|one| one.planned).min();
        let first = first.filter(|_| notice.draft.is_none());
        let rings = match first {
            Some(first) => !is_to_come(first)?,
            None => false,
        };
        let draft = rings.then(|| {
            let is_among = |kind: &Kind| untold.iter().any(|one| one.kind == *kind);
            let kinds: Vec<Kind> = Kind::ALL.into_iter().filter(is_among).collect();
            Draft {
                named: untold.iter().map(|one| one.id).collect(),
                ..notice.draft(Topic::Reports, words(&kinds), now)
            }
        });
        let is_unread = |id: &i64| written.iter().any(|one| one.id == *id && !one.is_read);
        let stands = notice.named.iter().any(is_unread);
        let text = stands.then(|| notice.text.clone());
        let step = notice.go_on(draft, text, now);
        save(&tx, Topic::Reports, &notice)?;
        tx.commit()?;
        Ok(step)
    }

    /// The message is out. Without a mark nobody can change it later.
    pub fn note_told(&mut self, of: Topic, mark: Option<String>, now: Timestamp) -> Result<()> {
        let tx = self.begin()?;
        let mut notice = notice(&tx, of)?;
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
        notice.is_news = !draft.named.is_empty();
        notice.named = draft.named;
        notice.at = Some(now);
        notice.begin_anew();
        save(&tx, of, &notice)?;
        Ok(tx.commit()?)
    }

    /// Nothing was sent, not by an earlier try either.
    pub fn note_unsent(&mut self, of: Topic) -> Result<()> {
        self.change(of, |notice| {
            notice.draft = None;
        })
    }

    /// It certainly did not arrive. Its key stands for that, so the next one
    /// has another.
    pub fn note_untold(&mut self, of: Topic) -> Result<()> {
        self.change(of, |notice| {
            notice.n += 1;
            notice.draft = None;
        })
    }

    pub fn note_reworded(&mut self, of: Topic, text: &str) -> Result<()> {
        self.change(of, |notice| {
            notice.text = text.into();
            notice.begin_anew();
        })
    }

    pub fn note_taken_back(&mut self, of: Topic, mark: &str) -> Result<()> {
        self.change(of, |notice| {
            notice.gone.retain(|one| one != mark);
            notice.begin_anew();
        })
    }

    /// The change failed. After several tries that count, the message is left
    /// as it is.
    pub fn note_unchanged(&mut self, of: Topic, counts: bool, now: Timestamp) -> Result<()> {
        self.change(of, |notice| {
            notice.again = Some(now + AGAIN * 2_i32.pow(notice.tries));
            notice.tries += u32::from(counts);
        })
    }

    fn change(&mut self, of: Topic, how: impl FnOnce(&mut Notice)) -> Result<()> {
        let tx = self.begin()?;
        let mut notice = notice(&tx, of)?;
        how(&mut notice);
        save(&tx, of, &notice)?;
        Ok(tx.commit()?)
    }

    fn begin(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

/// What the person says twice counts once.
fn correct(tx: &Transaction, one: &Correction) -> Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO corrections(wait,said,seen,at,task) VALUES(?1,?2,?3,?4,?5)",
        params![
            one.wait,
            one.said.name(),
            one.seen.as_millisecond(),
            one.at.as_millisecond(),
            one.task
        ],
    )?;
    Ok(())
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

fn notice(connection: &Connection, of: Topic) -> Result<Notice> {
    let sql = "SELECT body FROM notices WHERE kind=?1";
    let body: Option<String> = connection
        .query_row(sql, [of.name()], |row| row.get(0))
        .optional()?;
    Ok(body.map_or_else(|| Ok(Notice::default()), |body| serde_json::from_str(&body))?)
}

fn save(connection: &Connection, of: Topic, notice: &Notice) -> Result<()> {
    let body = serde_json::to_string(notice)?;
    // It is looked at every few seconds and seldom changes.
    let sql = "INSERT INTO notices VALUES(?1,?2)
               ON CONFLICT(kind) DO UPDATE SET body=?2 WHERE body<>?2";
    connection.execute(sql, [of.name(), &body])?;
    Ok(())
}

/// All that waits for the person, from where it is kept.
pub struct Found {
    /// The last one that asked about what waits.
    pub report: Option<Written>,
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
            let task = task.and_then(|task| task.parse().ok());
            let of_task = self.deadline_of(task);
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
                task,
                ..Waits::default()
            }
        });
        let crew = self.questions.iter().map(|asked| {
            let errand = self.errands.iter().find(|one| one.id == asked.errand);
            let task = errand.map(|errand| errand.wish.task);
            let (until, because) = self.deadline_of(task);
            Waits {
                id: format!("crew:{}", asked.id),
                until,
                because,
                asks: true,
                task,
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
                task: task["id"].as_i64(),
                ..Waits::default()
            }
        });
        let reports = self.reported.iter().flat_map(|task| {
            let unread = task["unread"].as_array().into_iter().flatten();
            unread.map(|report| (task["id"].as_i64(), report))
        });
        let reports = reports.map(|(task, report)| {
            let (until, because) = deadline(report);
            Waits {
                id: format!("report:{}", report["id"].as_str().unwrap_or_default()),
                until,
                because,
                task,
                ..Waits::default()
            }
        });
        let all = accounts.chain(actions).chain(crew);
        let mut all: Vec<Waits> = all.chain(questions).chain(reports).collect();
        if let Some(report) = &self.report {
            for one in &mut all {
                let body = &report.body;
                let is_asked = body.waits.contains(&one.id) || body.carried.contains(&one.id);
                one.asked = is_asked.then_some(report.id);
            }
        }
        all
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
