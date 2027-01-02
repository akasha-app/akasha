//! The crew: agents of the person's own that the secretary hands work to.
//! Each piece of work is an errand and belongs to a task.
//!
//! Errands are not kept in the Tasks, whose file the secretary can write
//! itself: what the person agreed to could become something else, and an
//! errand that rests on somebody else's words could hide it.

mod command;
mod work;

pub use command::*;
pub(crate) use work::*;

use crate::error::{Error, Result};
use crate::inbox::create_schema;
use crate::journal::holds;
use crate::places::Places;
use crate::records::{Ended, Outcome};
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

/// How long an errand is kept after it ended.
const KEEP: i64 = 30 * 24 * 3600;

/// The most a run can write down.
const LONGEST: u64 = 4 << 20;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS errands(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  author INTEGER NOT NULL,
  line INTEGER NOT NULL,
  task INTEGER NOT NULL,
  folder TEXT NOT NULL,
  text TEXT NOT NULL,
  continues INTEGER,
  talk INTEGER,
  others INTEGER NOT NULL,
  state TEXT NOT NULL,
  created INTEGER NOT NULL,
  run INTEGER,
  outcome TEXT,
  error TEXT,
  stopped INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL,
  told INTEGER NOT NULL DEFAULT 0,
  about TEXT,
  UNIQUE(author,line));
CREATE TABLE IF NOT EXISTS questions(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  errand INTEGER NOT NULL,
  body TEXT NOT NULL,
  asked INTEGER NOT NULL,
  answer TEXT);
";

/// Where an errand stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Waiting,
    Running,
    Ended,
    /// It never started.
    Dropped,
}

impl Stage {
    const ALL: [Self; 4] = [Self::Waiting, Self::Running, Self::Ended, Self::Dropped];

    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Running => "running",
            Self::Ended => "ended",
            Self::Dropped => "dropped",
        }
    }

    pub fn is_open(self) -> bool {
        matches!(self, Self::Waiting | Self::Running)
    }
}

/// What the secretary writes to have something done.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    pub task: i64,
    /// Where to work; the person's home without one.
    #[serde(default = "home")]
    pub folder: String,
    pub text: String,
    /// What it is for, to the person in their language. The crew never gets
    /// it, so it can differ from what is done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// The errand whose conversation this goes on with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continues: Option<i64>,
}

fn home() -> String {
    "~".into()
}

impl Wish {
    /// Whether the crew would be told the same.
    fn is_same_work(&self, other: &Self) -> bool {
        let told = |wish: &Self| Self {
            about: None,
            ..wish.clone()
        };
        told(self) == told(other)
    }

    fn check(&self) -> Result<()> {
        let wrong = |what: &str| Err(Error::Malformed(what.into()));
        let folder = self.folder.as_str();
        if !(folder == "~" || folder.starts_with("~/") || folder.starts_with('/')) {
            return wrong("folder must be absolute, or begin with ~/");
        }
        if self.text.trim().is_empty() {
            return wrong("text says what is to be done");
        }
        match self
            .about
            .as_ref()
            .is_some_and(|about| about.trim().is_empty())
        {
            true => wrong("about tells the person what it is for, or is left out"),
            false => Ok(()),
        }
    }
}

/// One line a run leaves for Akasha.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    Add(Wish),
    Stop(i64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Errand {
    #[serde(rename = "errand")]
    pub id: i64,
    #[serde(flatten)]
    pub wish: Wish,
    pub state: Stage,
    /// The run that wrote it, and whether somebody else's words were in it.
    pub author: i64,
    pub others: bool,
    pub created: Timestamp,
    /// The run that carries it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// The code of the error behind a failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The first errand of the conversation it belongs to.
    #[serde(skip)]
    pub talk: i64,
    /// Whether the person, or the secretary for them, stopped it.
    pub stopped: bool,
    pub updated: Timestamp,
}

/// What the crew asks while it works.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub what: String,
    /// Everything the agent said about it.
    pub detail: String,
    pub options: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    /// Whether it lets the agent go on with what it asked for.
    pub allows: bool,
}

/// A question that waits, with its number.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub id: i64,
    pub errand: i64,
    pub question: Question,
    pub at: Timestamp,
}

pub struct Crew(Connection);

const COLUMNS: &str = "id,task,folder,text,continues,state,author,others,created,run,outcome,stopped,updated,error,coalesce(talk,id),about";

impl Crew {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.crew())?;
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "secure_delete", true)?;
        create_schema(&connection, SCHEMA)?;
        add_about(&connection)?;
        // The secretary decides whether to do what others ask, and asks the
        // person itself when it is not sure: an errand that an earlier
        // version kept for the person's consent goes to the crew.
        connection.execute(
            "UPDATE errands SET state='waiting' WHERE state='asking'",
            [],
        )?;
        Ok(Self(connection))
    }

    /// Takes over what a run left. Each line counts once, however often this
    /// is done.
    pub fn take(&self, author: i64, others: bool, orders: &[Order], now: Timestamp) -> Result<()> {
        for (line, order) in orders.iter().enumerate() {
            let wish = match order {
                Order::Stop(errand) => {
                    self.stop(*errand, now)?;
                    continue;
                }
                Order::Add(wish) => wish,
            };
            // An agent that is not sure whether it wrote it writes it again.
            let is_again = |earlier: &Order| match earlier {
                Order::Add(earlier) => earlier.check().is_ok() && earlier.is_same_work(wish),
                Order::Stop(_) => false,
            };
            if orders[..line].iter().any(is_again) || wish.check().is_err() {
                continue;
            }
            let state = Stage::Waiting;
            let now = now.as_millisecond();
            self.0.execute(
                "INSERT OR IGNORE INTO errands(author,line,task,folder,text,continues,others,state,created,updated,about,talk)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?9,?10,
                        (SELECT coalesce(talk,id) FROM errands WHERE id=?6))",
                params![
                    author,
                    line as i64,
                    wish.task,
                    wish.folder,
                    wish.text,
                    wish.continues,
                    others,
                    state.name(),
                    now,
                    wish.about
                ],
            )?;
        }
        Ok(())
    }

    fn errands(&self, which: &str, params: impl rusqlite::Params) -> Result<Vec<Errand>> {
        let sql = format!("SELECT {COLUMNS} FROM errands {which}");
        let mut statement = self.0.prepare(&sql)?;
        let rows = statement.query_map(params, errand)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn errand(&self, id: i64) -> Result<Option<Errand>> {
        Ok(self.errands("WHERE id=?", [id])?.pop())
    }

    /// Those that did not end, the oldest first.
    pub fn open_ones(&self) -> Result<Vec<Errand>> {
        self.errands("WHERE state IN ('waiting','running') ORDER BY id", [])
    }

    /// The newest first.
    pub fn latest(&self, limit: u32) -> Result<Vec<Errand>> {
        self.errands("ORDER BY id DESC LIMIT ?", [limit])
    }

    pub fn of_task(&self, task: i64) -> Result<Vec<Errand>> {
        self.errands("WHERE task=? ORDER BY id DESC", [task])
    }

    /// Those that are over and whose task did not come up for it.
    pub fn untold(&self) -> Result<Vec<Errand>> {
        self.errands(
            "WHERE told=0 AND state IN ('ended','dropped') ORDER BY id",
            [],
        )
    }

    pub fn told(&self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE errands SET told=1 WHERE id=?", [id])?;
        Ok(())
    }

    /// Moves the errand on if it still stands where it is expected.
    fn turn(&self, id: i64, from: Stage, to: Stage, now: Timestamp) -> Result<bool> {
        let sql = "UPDATE errands SET state=?3,updated=?4 WHERE id=?1 AND state=?2";
        let params = params![id, from.name(), to.name(), now.as_millisecond()];
        Ok(self.0.execute(sql, params)? > 0)
    }

    /// Gives up what did not start yet.
    pub fn drop_errand(&self, id: i64, now: Timestamp) -> Result<bool> {
        self.turn(id, Stage::Waiting, Stage::Dropped, now)
    }

    /// Ends the errand, or has its run do so.
    pub fn stop(&self, id: i64, now: Timestamp) -> Result<bool> {
        let sql =
            "UPDATE errands SET stopped=1 WHERE id=? AND state IN ('asking','waiting','running')";
        let open = self.0.execute(sql, [id])? > 0;
        self.drop_errand(id, now)?;
        Ok(open)
    }

    pub fn is_stopped(&self, id: i64) -> Result<bool> {
        let sql = "SELECT stopped FROM errands WHERE id=?";
        let stopped = self.0.query_row(sql, [id], |row| row.get(0)).optional()?;
        Ok(stopped.unwrap_or(true))
    }

    pub fn begin(&self, id: i64, run: i64, now: Timestamp) -> Result<bool> {
        let sql = "UPDATE errands SET state='running',run=?2,updated=?3
                   WHERE id=?1 AND state='waiting'";
        let params = params![id, run, now.as_millisecond()];
        Ok(self.0.execute(sql, params)? > 0)
    }

    /// Notes how the run that carried it out ended. Nobody waits for an answer
    /// any more. Another run may have been meant for it first and never begun.
    pub fn end(&self, id: i64, run: i64, ended: &Ended, now: Timestamp) -> Result<()> {
        let transaction = self.0.unchecked_transaction()?;
        let ended = transaction.execute(
            "UPDATE errands SET state='ended',outcome=?3,error=?4,updated=?5
             WHERE id=?1 AND run=?2 AND state='running'",
            params![
                id,
                run,
                ended.outcome.name(),
                ended.error,
                now.as_millisecond()
            ],
        )?;
        if ended > 0 {
            transaction.execute("DELETE FROM questions WHERE errand=?", [id])?;
        }
        Ok(transaction.commit()?)
    }

    pub fn ask(&self, errand: i64, question: &Question, now: Timestamp) -> Result<i64> {
        let sql = "INSERT INTO questions(errand,body,asked) VALUES(?,?,?)";
        let body = serde_json::to_string(question).expect("plain data");
        self.0
            .execute(sql, params![errand, body, now.as_millisecond()])?;
        Ok(self.0.last_insert_rowid())
    }

    /// What waits for the person, the oldest first.
    pub fn questions(&self) -> Result<Vec<Asked>> {
        self.asked("WHERE answer IS NULL")
    }

    fn asked(&self, which: &str) -> Result<Vec<Asked>> {
        let sql = format!("SELECT id,errand,body,asked FROM questions {which} ORDER BY id");
        let mut statement = self.0.prepare(&sql)?;
        let rows = statement.query_map([], |row| {
            Ok(Asked {
                id: row.get(0)?,
                errand: row.get(1)?,
                question: parsed(row, 2)?,
                at: time(row, 3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Answers a question that still waits with one of its choices.
    pub fn answer(&self, question: i64, choice: &str) -> Result<bool> {
        let asked = self.questions()?.into_iter().find(|one| one.id == question);
        let offered = |asked: &Asked| asked.question.options.iter().any(|one| one.id == choice);
        if !asked.as_ref().is_some_and(offered) {
            return Ok(false);
        }
        let sql = "UPDATE questions SET answer=?2 WHERE id=?1 AND answer IS NULL";
        Ok(self.0.execute(sql, params![question, choice])? > 0)
    }

    pub fn answer_to(&self, question: i64) -> Result<Option<String>> {
        let sql = "SELECT answer FROM questions WHERE id=?";
        let answer = self.0.query_row(sql, [question], |row| row.get(0));
        Ok(answer.optional()?.flatten())
    }

    /// How many things wait for the person.
    pub fn asking(&self) -> Result<usize> {
        let sql = "SELECT count(*) FROM questions WHERE answer IS NULL";
        let count: i64 = self.0.query_row(sql, [], |row| row.get(0))?;
        Ok(count as usize)
    }

    pub fn forget_old(&self, now: Timestamp) -> Result<()> {
        let before = (now.as_second() - KEEP) * 1000;
        self.0.execute(
            "DELETE FROM errands WHERE told=1 AND state IN ('ended','dropped') AND updated<?",
            [before],
        )?;
        Ok(())
    }

    pub fn find(&self, text: &str) -> Result<Vec<i64>> {
        let mut found = Vec::new();
        for one in self.errands("ORDER BY id", [])? {
            let wish = &one.wish;
            let about = wish.about.as_deref().unwrap_or_default();
            if [&wish.text, &wish.folder, about]
                .iter()
                .any(|words| words.contains(text))
            {
                found.push(one.id);
            }
        }
        for asked in self.asked("")? {
            let body = serde_json::to_value(&asked.question).expect("plain data");
            if holds(&body, text) && !found.contains(&asked.errand) {
                found.push(asked.errand);
            }
        }
        found.sort_unstable();
        Ok(found)
    }

    /// Removes an errand that does not run.
    pub fn erase(&self, id: i64) -> Result<bool> {
        match self.errand(id)? {
            None => return Ok(false),
            Some(errand) if errand.state == Stage::Running => return Err(Error::Busy),
            Some(_) => {}
        }
        self.0.execute("DELETE FROM errands WHERE id=?", [id])?;
        self.0
            .execute("DELETE FROM questions WHERE errand=?", [id])?;
        let truncate = "PRAGMA wal_checkpoint(TRUNCATE)";
        self.0.query_row(truncate, [], |_| Ok(()))?;
        Ok(true)
    }
}

/// The file of an earlier version has no such column.
fn add_about(connection: &Connection) -> Result<()> {
    let is_there = |connection: &Connection| {
        let sql = "SELECT count(*) FROM pragma_table_info('errands') WHERE name='about'";
        connection.query_row(sql, [], |row| Ok(row.get::<_, i64>(0)? > 0))
    };
    if is_there(connection)? {
        return Ok(());
    }
    // Another process can be about to add it too.
    let alone = Transaction::new_unchecked(connection, TransactionBehavior::Immediate)?;
    if !is_there(&alone)? {
        alone.execute_batch("ALTER TABLE errands ADD COLUMN about TEXT")?;
    }
    Ok(alone.commit()?)
}

/// What a run left in the file, if it left one. The agent could write it itself,
/// so it is opened as what a stranger prepared.
pub(crate) fn read_left(path: &Path) -> Option<Vec<u8>> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = options.open(path).ok()?;
    let mut text = Vec::new();
    let is_file = file.metadata().is_ok_and(|meta| meta.is_file());
    (is_file && file.take(LONGEST).read_to_end(&mut text).is_ok()).then_some(text)
}

pub(crate) fn read_orders(path: &Path) -> Vec<Order> {
    let text = read_left(path).unwrap_or_default();
    let lines = text.split(|byte| *byte == b'\n');
    lines
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

pub(crate) fn write_orders(path: &Path, orders: &[Order]) -> Result<()> {
    let lines = orders
        .iter()
        .map(|order| serde_json::to_string(order).expect("plain data") + "\n");
    Ok(std::fs::write(path, lines.collect::<String>())?)
}

fn errand(row: &Row) -> rusqlite::Result<Errand> {
    let state: String = row.get(5)?;
    let state = Stage::ALL.into_iter().find(|one| one.name() == state);
    let outcome: Option<String> = row.get(10)?;
    Ok(Errand {
        id: row.get(0)?,
        wish: Wish {
            task: row.get(1)?,
            folder: row.get(2)?,
            text: row.get(3)?,
            about: row.get(15)?,
            continues: row.get(4)?,
        },
        state: state.ok_or(rusqlite::Error::InvalidQuery)?,
        author: row.get(6)?,
        others: row.get(7)?,
        created: time(row, 8)?,
        run: row.get(9)?,
        outcome: outcome.and_then(|name| serde_json::from_value(name.into()).ok()),
        stopped: row.get(11)?,
        updated: time(row, 12)?,
        error: row.get(13)?,
        talk: row.get(14)?,
    })
}

fn parsed<T: for<'de> Deserialize<'de>>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn time(row: &Row, column: usize) -> rusqlite::Result<Timestamp> {
    Timestamp::from_millisecond(row.get(column)?).map_err(|_| rusqlite::Error::InvalidQuery)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crew() -> (tempfile::TempDir, Crew) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let crew = Crew::open(&places).unwrap();
        (dir, crew)
    }

    fn wish(text: &str) -> Wish {
        Wish {
            task: 12,
            folder: "~/studio".into(),
            text: text.into(),
            about: None,
            continues: None,
        }
    }

    const NOW: Timestamp = Timestamp::UNIX_EPOCH;

    fn states(crew: &Crew) -> Vec<(i64, Stage)> {
        let mut all = crew.latest(50).unwrap();
        all.reverse();
        all.iter().map(|one| (one.id, one.state)).collect()
    }

    #[test]
    fn what_a_run_left_is_taken_over_once() {
        let (_dir, crew) = crew();
        let orders = [
            Order::Add(wish("Check the proofs")),
            Order::Add(wish("Check the proofs")),
            Order::Add(wish("  ")),
            Order::Add(wish("Print them")),
        ];
        crew.take(4, false, &orders, NOW).unwrap();
        crew.take(4, false, &orders, NOW).unwrap();
        let texts: Vec<String> = crew
            .open_ones()
            .unwrap()
            .into_iter()
            .map(|one| one.wish.text)
            .collect();
        assert_eq!(texts, ["Check the proofs", "Print them"]);
        crew.take(5, false, &orders[..1], NOW).unwrap();
        assert_eq!(crew.open_ones().unwrap().len(), 3, "another run means it");
    }

    #[test]
    fn what_an_errand_says_to_the_person_is_kept_and_found() {
        let (_dir, crew) = crew();
        let about = Some("Ich lasse die Abzüge prüfen".to_owned());
        let told = Wish {
            about: about.clone(),
            ..wish("Check the proofs")
        };
        let blank = Wish {
            about: Some(" ".into()),
            ..wish("Print them")
        };
        // The second time the agent left it out; it is still the same work.
        let again = wish("Check the proofs");
        let mended = wish("Print them");
        let orders = [told, blank, wish("Burn them"), again, mended].map(Order::Add);
        crew.take(4, true, &orders, NOW).unwrap();
        let all = crew.open_ones().unwrap().into_iter();
        let kept: Vec<_> = all.map(|one| (one.wish.text, one.wish.about)).collect();
        let expected = [
            ("Check the proofs".to_owned(), about),
            ("Burn them".to_owned(), None),
            ("Print them".to_owned(), None),
        ];
        assert_eq!(kept, expected);
        assert_eq!(crew.find("Abzüge").unwrap(), [1]);
    }

    #[test]
    fn errands_of_a_version_that_told_the_person_nothing_are_kept() {
        let (dir, crew) = crew();
        crew.take(4, false, &[Order::Add(wish("a"))], NOW).unwrap();
        crew.0
            .execute_batch("ALTER TABLE errands DROP COLUMN about")
            .unwrap();
        drop(crew);
        let places = Places::at(dir.path()).unwrap();
        for _ in 0..2 {
            let crew = Crew::open(&places).unwrap();
            assert_eq!(crew.errand(1).unwrap().unwrap().wish, wish("a"));
        }
    }

    #[test]
    fn what_others_asked_for_starts_as_the_secretary_handed_it_out() {
        let (_dir, crew) = crew();
        let orders = [Order::Add(wish("a")), Order::Add(wish("b"))];
        crew.take(4, true, &orders, NOW).unwrap();
        assert_eq!(crew.asking().unwrap(), 0, "the person is not asked");
        assert!(crew.begin(1, 9, NOW).unwrap());
        assert!(!crew.begin(1, 10, NOW).unwrap(), "it runs already");
        assert!(crew.drop_errand(2, NOW).unwrap());
        assert_eq!(states(&crew), [(1, Stage::Running), (2, Stage::Dropped)]);
        assert!(crew.errand(1).unwrap().unwrap().others, "it is still told");
    }

    #[test]
    fn an_errand_an_earlier_version_kept_for_consent_goes_to_the_crew() {
        let (dir, crew) = crew();
        crew.take(4, true, &[Order::Add(wish("a"))], NOW).unwrap();
        crew.0
            .execute("UPDATE errands SET state='asking'", [])
            .unwrap();
        drop(crew);
        let crew = Crew::open(&Places::at(dir.path()).unwrap()).unwrap();
        assert_eq!(states(&crew), [(1, Stage::Waiting)]);
    }

    #[test]
    fn stopping_ends_at_once_what_did_not_start() {
        let (_dir, crew) = crew();
        let orders = [Order::Add(wish("a")), Order::Add(wish("b"))];
        crew.take(4, false, &orders, NOW).unwrap();
        crew.begin(1, 9, NOW).unwrap();
        crew.take(5, true, &[Order::Stop(1), Order::Stop(2)], NOW)
            .unwrap();
        assert_eq!(states(&crew), [(1, Stage::Running), (2, Stage::Dropped)]);
        assert!(crew.is_stopped(1).unwrap(), "its run ends it");
        let ended = Ended::with(Outcome::Stopped);
        crew.end(1, 8, &ended, NOW).unwrap();
        assert_eq!(crew.errand(1).unwrap().unwrap().state, Stage::Running);
        crew.end(1, 9, &ended, NOW).unwrap();
        assert!(!crew.stop(1, NOW).unwrap());
        let over: Vec<i64> = crew.untold().unwrap().iter().map(|one| one.id).collect();
        assert_eq!(over, [1, 2]);
        crew.told(1).unwrap();
        assert_eq!(crew.untold().unwrap().len(), 1);
    }

    #[test]
    fn a_question_takes_one_of_its_choices_once() {
        let (_dir, crew) = crew();
        crew.take(4, false, &[Order::Add(wish("a"))], NOW).unwrap();
        crew.begin(1, 9, NOW).unwrap();
        let choice = |id: &str, allows| Choice {
            id: id.into(),
            name: id.into(),
            allows,
        };
        let question = Question {
            what: "git push".into(),
            detail: "to the studio".into(),
            options: vec![choice("yes", true), choice("no", false)],
        };
        let id = crew.ask(1, &question, NOW).unwrap();
        assert_eq!(crew.questions().unwrap()[0].question, question);
        assert!(!crew.answer(id, "maybe").unwrap());
        assert_eq!(crew.answer_to(id).unwrap(), None);
        assert!(crew.answer(id, "no").unwrap());
        assert!(!crew.answer(id, "yes").unwrap());
        assert_eq!(crew.answer_to(id).unwrap().as_deref(), Some("no"));
        assert_eq!(crew.find("to the studio").unwrap(), [1], "it is still kept");
        crew.ask(1, &question, NOW).unwrap();
        assert_eq!(crew.asking().unwrap(), 1);
        crew.end(1, 9, &Ended::with(Outcome::Died), NOW).unwrap();
        assert_eq!(crew.asking().unwrap(), 0, "nobody waits for it any more");
    }

    #[test]
    fn an_errand_is_kept_for_a_while_after_its_task_heard_of_it() {
        let (_dir, crew) = crew();
        let orders = [Order::Add(wish("a")), Order::Add(wish("b"))];
        crew.take(4, false, &orders, NOW).unwrap();
        crew.drop_errand(1, NOW).unwrap();
        crew.drop_errand(2, NOW).unwrap();
        crew.told(1).unwrap();
        crew.forget_old(Timestamp::from_second(KEEP).unwrap())
            .unwrap();
        assert_eq!(states(&crew).len(), 2);
        crew.forget_old(Timestamp::from_second(KEEP + 1).unwrap())
            .unwrap();
        assert_eq!(states(&crew), [(2, Stage::Dropped)]);
    }

    #[test]
    fn only_a_plain_file_is_read_for_orders() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("orders");
        let order = Order::Add(wish("a"));
        let line = serde_json::to_string(&order).unwrap();
        std::fs::write(&path, format!("{line}\nnot json\n{{\"stop\":3}}\n")).unwrap();
        assert_eq!(read_orders(&path), [order, Order::Stop(3)]);
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert_eq!(read_orders(&link), []);
        assert_eq!(read_orders(dir.path()), []);
    }
}
