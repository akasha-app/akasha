//! What was started, what came of it and which session belongs to what.
//! The resident program and each run write here, so a restart of either forgets nothing.

use crate::config::{AgentKind, Role};
use crate::error::Result;
use crate::places::Places;
use crate::process::Process;
use jiff::Timestamp;
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(5);

/// What a run is started for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "for", rename_all = "lowercase")]
pub enum Job {
    /// Items of the Inbox from these sources.
    Items {
        items: Vec<i64>,
        sources: Vec<String>,
    },
    /// What is new in a conversation, as Gate names it.
    Conversation {
        conversation: String,
        items: Vec<i64>,
        /// Whether the person themselves wrote in it.
        person: bool,
    },
    /// A task, with the hold the run works under and the items about it.
    Task {
        task: i64,
        hold: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        items: Vec<i64>,
    },
    /// Work for the crew, which belongs to a task.
    Errand { errand: i64, task: i64 },
}

impl Job {
    /// What it is about, as the name of its folder and of its session.
    pub fn subject(&self) -> String {
        match self {
            Self::Items { .. } => ITEMS.into(),
            // Its name holds characters that a folder cannot have.
            Self::Conversation { conversation, .. } => {
                let digest = Sha256::digest(conversation.as_bytes());
                let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
                format!("talk-{hex}")
            }
            Self::Task { task, .. } => task_subject(*task),
            Self::Errand { errand, .. } => errand_subject(*errand),
        }
    }

    pub fn items(&self) -> &[i64] {
        match self {
            Self::Items { items, .. }
            | Self::Conversation { items, .. }
            | Self::Task { items, .. } => items,
            Self::Errand { .. } => &[],
        }
    }

    /// Whether the next run about the same goes on with the session. Items
    /// have none to continue: each small one would pay for rereading all
    /// before it.
    pub fn continues(&self) -> bool {
        !matches!(self, Self::Items { .. })
    }
}

/// The subject of every run for items.
const ITEMS: &str = "items";

fn task_subject(task: i64) -> String {
    format!("task-{task}")
}

pub(crate) fn errand_subject(errand: i64) -> String {
    format!("errand-{errand}")
}

/// Tells the runs of the secretary from those of the crew.
const SECRETARY: &str = "subject NOT LIKE 'errand-%'";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The agent ended its turn. What it achieved, the Tasks tell.
    Finished,
    /// The agent ended for another reason, such as a full context.
    Stopped,
    TimedOut,
    /// The agent needs a new login.
    SignedOut,
    Failed,
    /// The run's own process ended without a word.
    Died,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ended {
    pub outcome: Outcome,
    /// The code of the error behind a failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How many permission requests no rule covered.
    #[serde(default)]
    pub refused: u32,
    /// The hosts the agent was not let through to.
    #[serde(default)]
    pub hosts: Vec<String>,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::Finished => "finished",
            Self::Stopped => "stopped",
            Self::TimedOut => "timed_out",
            Self::SignedOut => "signed_out",
            Self::Failed => "failed",
            Self::Died => "died",
        }
    }
}

impl Ended {
    pub fn with(outcome: Outcome) -> Self {
        Self {
            outcome,
            error: None,
            refused: 0,
            hosts: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Run {
    pub id: i64,
    pub job: Job,
    pub created: Timestamp,
    /// The run's process, once it began.
    pub process: Option<Process>,
    pub ended: Option<(Timestamp, Ended)>,
}

pub struct Records(Connection);

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS runs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  subject TEXT NOT NULL,
  job TEXT NOT NULL,
  created INTEGER NOT NULL,
  process TEXT,
  ended_at INTEGER,
  ended TEXT,
  settled INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS unsettled ON runs (id) WHERE settled = 0;
CREATE INDEX IF NOT EXISTS created ON runs (created);
CREATE INDEX IF NOT EXISTS subject ON runs (subject);
CREATE TABLE IF NOT EXISTS sessions (
  subject TEXT NOT NULL,
  agent TEXT NOT NULL,
  session TEXT NOT NULL,
  PRIMARY KEY (subject, agent)
);
CREATE TABLE IF NOT EXISTS calls (role TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS calls_at ON calls (at);
CREATE TABLE IF NOT EXISTS others (run INTEGER PRIMARY KEY);
";

const COLUMNS: &str = "id, job, created, process, ended_at, ended";

impl Records {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.records())?;
        connection.busy_timeout(PATIENCE)?;
        let patience = Instant::now() + PATIENCE;
        loop {
            match connection.pragma_update(None, "journal_mode", "wal") {
                // SQLite itself does not wait for this change.
                Err(error)
                    if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy)
                        && Instant::now() < patience =>
                {
                    std::thread::sleep(Duration::from_millis(20));
                }
                changed => break changed?,
            }
        }
        connection.execute_batch(SCHEMA)?;
        Ok(Self(connection))
    }

    pub fn create(&self, job: &Job, now: Timestamp) -> Result<i64> {
        self.0.execute(
            "INSERT INTO runs (subject, job, created) VALUES (?1, ?2, ?3)",
            params![job.subject(), json(job), now.as_millisecond()],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    /// Takes a run for this process. Nothing if it was taken or ended
    /// before.
    pub fn begin(&self, id: i64, process: Process) -> Result<Option<Job>> {
        let sql = "UPDATE runs SET process = ?2
                   WHERE id = ?1 AND process IS NULL AND ended IS NULL RETURNING job";
        let row = self
            .0
            .query_row(sql, params![id, json(&process)], |row| parsed(row, 0));
        Ok(row.optional()?)
    }

    /// Notes how a run ended. What was noted first stays.
    pub fn end(&self, id: i64, ended: &Ended, now: Timestamp) -> Result<()> {
        self.0.execute(
            "UPDATE runs SET ended = ?2, ended_at = ?3 WHERE id = ?1 AND ended IS NULL",
            params![id, json(ended), now.as_millisecond()],
        )?;
        Ok(())
    }

    /// Marks that everything that follows from the run's end was done.
    pub fn settle(&self, id: i64) -> Result<()> {
        self.0
            .execute("UPDATE runs SET settled = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    /// The runs that were created and not settled, the oldest first.
    pub fn unsettled(&self) -> Result<Vec<Run>> {
        self.runs("WHERE settled = 0 ORDER BY id", [])
    }

    /// The runs that did not note their end, the newest first.
    pub fn open_ended(&self) -> Result<Vec<Run>> {
        self.runs("WHERE settled = 0 AND ended IS NULL ORDER BY id DESC", [])
    }

    /// The latest runs that ended, the newest first.
    pub fn latest(&self, limit: u32) -> Result<Vec<Run>> {
        self.runs("WHERE ended IS NOT NULL ORDER BY id DESC LIMIT ?1", [limit])
    }

    pub fn run(&self, id: i64) -> Result<Option<Run>> {
        Ok(self.runs("WHERE id = ?1", [id])?.pop())
    }

    /// The run that was created last.
    pub fn newest(&self) -> Result<Option<Run>> {
        Ok(self.runs("ORDER BY id DESC LIMIT 1", [])?.pop())
    }

    /// The runs before `before`, the newest first.
    pub fn before(&self, before: Option<i64>, limit: u32) -> Result<Vec<Run>> {
        let which = "WHERE ?1 IS NULL OR id < ?1 ORDER BY id DESC LIMIT ?2";
        self.runs(which, params![before, limit])
    }

    pub fn last_of_task(&self, task: i64) -> Result<Option<Run>> {
        let which = "WHERE subject = ?1 ORDER BY id DESC LIMIT 1";
        Ok(self.runs(which, [task_subject(task)])?.pop())
    }

    /// How many runs of the secretary started since then, without those that
    /// found the agent signed out and did nothing.
    pub fn created_since(&self, time: Timestamp) -> Result<u32> {
        self.count_since(SECRETARY, time)
    }

    /// As `created_since`, of the crew.
    pub fn errands_since(&self, time: Timestamp) -> Result<u32> {
        self.count_since(&format!("NOT ({SECRETARY})"), time)
    }

    fn count_since(&self, which: &str, time: Timestamp) -> Result<u32> {
        let sql = format!(
            "SELECT count(*) FROM runs WHERE created >= ?1 AND {which}
             AND (ended IS NULL OR json_extract(ended, '$.outcome') <> 'signed_out')"
        );
        Ok(self
            .0
            .query_row(&sql, [time.as_millisecond()], |row| row.get(0))?)
    }

    /// The run of the secretary that ended last.
    pub fn last_ended(&self) -> Result<Option<Run>> {
        let which = format!(
            "WHERE ended IS NOT NULL AND {SECRETARY} ORDER BY ended_at DESC, id DESC LIMIT 1"
        );
        Ok(self.runs(&which, [])?.pop())
    }

    /// The latest run of the secretary that was under way at some moment
    /// since then.
    pub fn during(&self, since: Timestamp) -> Result<Option<i64>> {
        let sql = format!(
            "SELECT max(id) FROM runs WHERE (ended_at IS NULL OR ended_at >= ?1) AND {SECRETARY}"
        );
        Ok(self
            .0
            .query_row(&sql, [since.as_millisecond()], |row| row.get(0))?)
    }

    /// Notes that somebody else's words are behind the run.
    pub fn rests_on_others(&self, id: i64) -> Result<()> {
        let sql = "INSERT OR IGNORE INTO others (run) VALUES (?1)";
        self.0.execute(sql, [id])?;
        Ok(())
    }

    pub fn is_by_others(&self, id: i64) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM others WHERE run = ?1)";
        Ok(self.0.query_row(sql, [id], |row| row.get(0))?)
    }

    /// Whether somebody else's words were behind an earlier run of the subject.
    pub fn has_heard_others(&self, subject: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM runs JOIN others ON run = id WHERE subject = ?1)";
        Ok(self.0.query_row(sql, [subject], |row| row.get(0))?)
    }

    /// Whether what was written into the task in that second can come from
    /// somebody else's words. Any run under way can have written it, unless
    /// it named the hold, which the task's own run has.
    pub fn others_wrote(&self, task: i64, at: Timestamp, hold: bool) -> Result<bool> {
        let from = at.as_second() * 1000;
        let sql = format!(
            "SELECT id IN (SELECT run FROM others) AS foreign_words FROM runs
             WHERE created < ?1 + 1000 AND (ended_at IS NULL OR ended_at >= ?1) AND {SECRETARY}
             ORDER BY (?3 AND subject = ?2) DESC, foreign_words DESC LIMIT 1"
        );
        let params = params![from, task_subject(task), hold];
        let found = self.0.query_row(&sql, params, |row| row.get(0));
        Ok(found.optional()?.unwrap_or(false))
    }

    /// Counts one call of a role that only answers, unless it had as many as
    /// it may since then.
    pub fn call(&self, role: Role, limit: u32, since: Timestamp, now: Timestamp) -> Result<bool> {
        let sql = "INSERT INTO calls (role, at) SELECT ?1, ?2
                   WHERE (SELECT count(*) FROM calls WHERE role = ?1 AND at >= ?3) < ?4";
        let params = params![
            role.name(),
            now.as_millisecond(),
            since.as_millisecond(),
            limit
        ];
        self.0
            .execute("DELETE FROM calls WHERE at < ?1", [since.as_millisecond()])?;
        Ok(self.0.execute(sql, params)? > 0)
    }

    pub fn calls_since(&self, role: Role, time: Timestamp) -> Result<u32> {
        let sql = "SELECT count(*) FROM calls WHERE role = ?1 AND at >= ?2";
        let params = params![role.name(), time.as_millisecond()];
        Ok(self.0.query_row(sql, params, |row| row.get(0))?)
    }

    fn runs(&self, which: &str, params: impl rusqlite::Params) -> Result<Vec<Run>> {
        let sql = format!("SELECT {COLUMNS} FROM runs {which}");
        let mut statement = self.0.prepare(&sql)?;
        let rows = statement.query_map(params, run)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn session(&self, subject: &str, agent: AgentKind) -> Result<Option<String>> {
        let sql = "SELECT session FROM sessions WHERE subject = ?1 AND agent = ?2";
        let row = self
            .0
            .query_row(sql, [subject, agent.name()], |row| row.get(0));
        Ok(row.optional()?)
    }

    pub fn keep_session(&self, subject: &str, agent: AgentKind, session: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO sessions (subject, agent, session) VALUES (?1, ?2, ?3)",
            [subject, agent.name(), session],
        )?;
        Ok(())
    }

    /// Whether the file with this name holds a session of the crew.
    pub fn is_of_crew(&self, name: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM sessions
                   WHERE subject LIKE 'errand-%' AND instr(?1, session) > 0)";
        Ok(self.0.query_row(sql, [name], |row| row.get(0))?)
    }

    /// Forgets the session whose transcript had this name. Agents put
    /// further words around the session's own.
    pub fn forget_session(&self, name: &str) -> Result<()> {
        self.0
            .execute("DELETE FROM sessions WHERE instr(?1, session) > 0", [name])?;
        Ok(())
    }
}

fn run(row: &Row) -> rusqlite::Result<Run> {
    let ended = match row.get::<_, Option<String>>(5)? {
        Some(_) => Some((time(row, 4)?, parsed(row, 5)?)),
        None => None,
    };
    let process = match row.get::<_, Option<String>>(3)? {
        Some(_) => Some(parsed(row, 3)?),
        None => None,
    };
    Ok(Run {
        id: row.get(0)?,
        job: parsed(row, 1)?,
        created: time(row, 2)?,
        process,
        ended,
    })
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("plain data")
}

fn parsed<T: for<'de> Deserialize<'de>>(row: &Row, column: usize) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, error.into())
    })
}

fn time(row: &Row, column: usize) -> rusqlite::Result<Timestamp> {
    Timestamp::from_millisecond(row.get(column)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Integer,
            error.into(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records() -> (tempfile::TempDir, Places, Records) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let records = Records::open(&places).unwrap();
        (dir, places, records)
    }

    fn task(task: i64) -> Job {
        let hold = format!("{task}.1");
        let items = Vec::new();
        Job::Task { task, hold, items }
    }

    #[test]
    fn many_can_open_new_records_at_the_same_time() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let places = Places::at(dir.path()).unwrap();
            std::thread::scope(|scope| {
                for _ in 0..8 {
                    scope.spawn(|| Records::open(&places).map(drop).unwrap());
                }
            });
        }
    }

    const ME: Process = Process { pid: 1, started: 2 };

    #[test]
    fn a_run_that_goes_on_is_not_pushed_out_by_later_ones() {
        let (_dir, _, records) = records();
        let first = records.create(&task(1), Timestamp::UNIX_EPOCH).unwrap();
        for other in 2..5 {
            let id = records.create(&task(other), Timestamp::UNIX_EPOCH).unwrap();
            let ended = Ended::with(Outcome::Finished);
            records.end(id, &ended, Timestamp::UNIX_EPOCH).unwrap();
        }
        assert_eq!(records.latest(2).unwrap().len(), 2);
        let open: Vec<i64> = records.open_ended().unwrap().iter().map(|r| r.id).collect();
        assert_eq!(open, [first]);
    }

    #[test]
    fn a_run_is_taken_once() {
        let (_dir, places, records) = records();
        let id = records.create(&task(12), Timestamp::UNIX_EPOCH).unwrap();
        let other = Records::open(&places).unwrap();
        assert_eq!(other.begin(id, ME).unwrap(), Some(task(12)));
        assert_eq!(records.begin(id, ME).unwrap(), None);
        assert_eq!(records.unsettled().unwrap()[0].process, Some(ME));
    }

    #[test]
    fn a_run_given_up_before_it_began_never_begins() {
        let (_dir, _, records) = records();
        let id = records.create(&task(12), Timestamp::UNIX_EPOCH).unwrap();
        let died = Ended::with(Outcome::Died);
        records.end(id, &died, Timestamp::UNIX_EPOCH).unwrap();
        assert_eq!(records.begin(id, ME).unwrap(), None);
    }

    #[test]
    fn the_first_end_stays_and_a_settled_run_is_not_looked_at_again() {
        let (_dir, _, records) = records();
        let id = records.create(&task(12), Timestamp::UNIX_EPOCH).unwrap();
        let mut finished = Ended::with(Outcome::Finished);
        finished.hosts = vec!["example.com:443".into()];
        let now = Timestamp::from_millisecond(5).unwrap();
        records.end(id, &finished, now).unwrap();
        records.end(id, &Ended::with(Outcome::Died), now).unwrap();
        let run = records.unsettled().unwrap().remove(0);
        assert_eq!(run.ended, Some((now, finished)));
        records.settle(id).unwrap();
        assert!(records.unsettled().unwrap().is_empty());
        assert_eq!(records.latest(5).unwrap().len(), 1);
    }

    #[test]
    fn runs_are_counted_from_a_time_on() {
        let (_dir, _, records) = records();
        for ms in [1, 2, 3] {
            let time = Timestamp::from_millisecond(ms).unwrap();
            records.create(&task(1), time).unwrap();
        }
        let from = Timestamp::from_millisecond(2).unwrap();
        assert_eq!(records.created_since(from).unwrap(), 2);
        let signed_out = Ended::with(Outcome::SignedOut);
        records.end(3, &signed_out, from).unwrap();
        assert_eq!(records.created_since(from).unwrap(), 1);
    }

    #[test]
    fn a_role_is_called_only_as_often_as_it_may() {
        let (_dir, _, records) = records();
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let call = |role, since, now| records.call(role, 2, at(since), at(now)).unwrap();
        assert!(call(Role::Triage, 10, 11));
        assert!(call(Role::Triage, 10, 12));
        assert!(!call(Role::Triage, 10, 13));
        assert!(call(Role::Gate, 10, 13), "each role has its own count");
        assert_eq!(records.calls_since(Role::Triage, at(10)).unwrap(), 2);
        assert!(call(Role::Triage, 20, 21), "the next day");
    }

    #[test]
    fn a_change_is_traced_to_a_run_that_was_under_way() {
        let (_dir, _, records) = records();
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let first = records.create(&task(1), at(1)).unwrap();
        records
            .end(first, &Ended::with(Outcome::Finished), at(5))
            .unwrap();
        assert_eq!(records.during(at(5)).unwrap(), Some(first));
        assert_eq!(records.during(at(6)).unwrap(), None);
        let second = records.create(&task(2), at(9)).unwrap();
        assert_eq!(records.during(at(6)).unwrap(), Some(second));
    }

    #[test]
    fn the_crew_is_counted_apart_from_the_secretary() {
        let (_dir, _, records) = records();
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let errand = Job::Errand { errand: 3, task: 1 };
        let id = records.create(&errand, at(1)).unwrap();
        assert_eq!(records.created_since(at(0)).unwrap(), 0);
        assert_eq!(records.errands_since(at(0)).unwrap(), 1);
        assert_eq!(records.during(at(5)).unwrap(), None);
        records
            .end(id, &Ended::with(Outcome::SignedOut), at(5))
            .unwrap();
        assert!(records.last_ended().unwrap().is_none());
        let kind = AgentKind::Claude;
        records.keep_session("errand-3", kind, "ab-12").unwrap();
        records.keep_session("task-1", kind, "cd-34").unwrap();
        assert!(records.is_of_crew("p/ab-12/agents/x.jsonl").unwrap());
        assert!(!records.is_of_crew("p/cd-34.jsonl").unwrap());
    }

    #[test]
    fn what_a_run_wrote_is_traced_to_whose_words_it_had() {
        let (_dir, _, records) = records();
        let at = |second| Timestamp::from_second(second).unwrap();
        let run = |job: &Job, from, until, others| {
            let id = records.create(job, at(from)).unwrap();
            if others {
                records.rests_on_others(id).unwrap();
            }
            records
                .end(id, &Ended::with(Outcome::Finished), at(until))
                .unwrap();
            id
        };
        let talk = Job::Conversation {
            conversation: "studio/C1/1.5".into(),
            items: vec![1],
            person: false,
        };
        let first = run(&talk, 10, 20, true);
        run(&task(1), 15, 30, false);
        assert!(records.is_by_others(first).unwrap() && !records.is_by_others(2).unwrap());
        assert!(records.has_heard_others(&talk.subject()).unwrap());
        assert!(!records.has_heard_others(&task(1).subject()).unwrap());
        let wrote = |task, second, hold| records.others_wrote(task, at(second), hold).unwrap();
        for hold in [false, true] {
            assert!(wrote(2, 10, hold) && wrote(2, 17, hold) && wrote(2, 20, hold));
            assert!(!wrote(2, 9, hold) && !wrote(2, 25, hold));
            assert!(wrote(1, 12, hold));
        }
        assert!(!wrote(1, 17, true), "its own run wrote it");
        assert!(wrote(1, 17, false), "the conversation can have written it");
    }

    #[test]
    fn the_folder_of_a_conversation_has_a_plain_name() {
        let talk = |name: &str| Job::Conversation {
            conversation: name.into(),
            items: vec![1],
            person: true,
        };
        let subject = talk("studio/C1/1.5").subject();
        assert!(
            subject
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        );
        assert_ne!(subject, talk("studio/C1/1.6").subject());
    }

    #[test]
    fn each_task_keeps_a_session_for_each_agent() {
        let (_dir, _, records) = records();
        let session = |subject: &str, kind| records.session(subject, kind).unwrap();
        records.keep_session("task-1", AgentKind::Pi, "a").unwrap();
        records.keep_session("task-1", AgentKind::Pi, "b").unwrap();
        assert_eq!(session("task-1", AgentKind::Pi).as_deref(), Some("b"));
        assert_eq!(session("task-1", AgentKind::Codex), None);
        assert_eq!(session("task-2", AgentKind::Pi), None);
    }
}
