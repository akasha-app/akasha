//! What was started, what came of it and which session belongs to what.
//! The resident program and each run write here, so a restart of either forgets nothing.

use crate::config::{AgentKind, Role};
use crate::error::{Error, Result};
use crate::places::Places;
use crate::process::Process;
use crate::standing::{self, CREW};
use jiff::{SignedDuration, Timestamp};
use rusqlite::{
    Connection, ErrorCode, OptionalExtension, Params, Row, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(5);

/// What a run is started for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "for", rename_all = "lowercase")]
pub enum Job {
    /// Items of the Inbox from these sources, which a clerk reads together.
    Items {
        items: Vec<i64>,
        sources: Vec<String>,
    },
    /// What is new in a conversation, as Gate names it, for a clerk to answer.
    Conversation {
        conversation: String,
        items: Vec<i64>,
        /// Whether the person said something in it to the secretary.
        person: bool,
        /// The last untold report of each task to tell there, such as
        /// `12.5`: one that came later is told in a turn of its own.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        reports: Vec<String>,
    },
    /// A task for a worker, with the hold the run works under and what was
    /// given up and left to it.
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
            Self::Items { .. } | Self::Conversation { .. } => CLERK.into(),
            Self::Task { task, .. } => task_subject(*task),
            Self::Errand { errand, .. } => errand_subject(*errand),
        }
    }

    /// Whether a clerk takes it, rather than a worker or the crew.
    pub fn is_clerks(&self) -> bool {
        matches!(self, Self::Items { .. } | Self::Conversation { .. })
    }

    pub fn items(&self) -> &[i64] {
        match self {
            Self::Items { items, .. }
            | Self::Conversation { items, .. }
            | Self::Task { items, .. } => items,
            Self::Errand { .. } => &[],
        }
    }

    /// Whether the next run about the same goes on with the session that was
    /// kept. A clerk keeps its own in its process, and a new one begins anew.
    pub fn continues(&self) -> bool {
        matches!(self, Self::Task { .. })
    }
}

/// The subject of every turn of a clerk.
const CLERK: &str = "clerk";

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
    /// Whether it did something before it ended, which trying again repeats.
    #[serde(default)]
    pub used_tools: bool,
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
    /// Whether the agent could not begin, for a reason that trying again soon
    /// does not change.
    pub fn kept_out(&self) -> bool {
        let lasts = self.error.as_deref().is_some_and(standing::lasts);
        !self.used_tools && (self.outcome == Outcome::SignedOut || lasts)
    }

    pub fn with(outcome: Outcome) -> Self {
        Self {
            outcome,
            error: None,
            refused: 0,
            hosts: Vec::new(),
            used_tools: false,
        }
    }
}

/// How an agent stands, by what came of starting it.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub who: String,
    /// By which settings it was started, if that was noted.
    pub settings: Option<String>,
    pub worked: Option<Timestamp>,
    /// What keeps it from working since then.
    pub failure: Option<Failure>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: String,
    pub since: Timestamp,
    pub last: Timestamp,
    pub times: u32,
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

/// A clerk: a process that carried out a turn and stays, with its agent and
/// its session, for the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Clerk {
    /// The run it was started for, which names it.
    pub run: i64,
    pub process: Process,
    /// The program and the settings it was started with.
    pub stamp: String,
    /// The run that was handed to it, until that has ended.
    pub next: Option<i64>,
    /// It takes no more and ends.
    pub leaves: bool,
    /// When it last ended a run.
    pub since: Timestamp,
    /// When it was started.
    pub begun: Timestamp,
}

pub struct Records(Connection);

/// How much of the agent's usage limits was spent, as its last session told.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    pub at: Timestamp,
    pub limits: Vec<Limit>,
}

/// One window of the usage limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limit {
    /// How much is spent, from 0 to 100, and above once it is passed.
    pub percent: f64,
    /// When the window starts again, where the agent says.
    pub resets: Option<Timestamp>,
}

/// The task Akasha added to dream, by which it knows that it did.
const DREAM: &str = "dream";

/// Whose usage limits a reading is of. The crew is the person's own agent,
/// which may be signed in to another account than the secretary's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Secretary,
    Crew,
}

fn usage_mark(whose: Whose, agent: AgentKind) -> String {
    match whose {
        Whose::Secretary => format!("usage:{}", agent.name()),
        Whose::Crew => format!("usage:crew:{}", agent.name()),
    }
}

/// Under which name the calls of this model of a role's are counted. Those of
/// the secretary count with its runs, which do not tell its model.
fn seat(role: Role, model: &str) -> String {
    match role {
        Role::Secretary => role.name().into(),
        Role::Triage | Role::Gate => format!("{} {model}", role.name()),
    }
}

/// How long a model of a role is passed over, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Pause {
    /// The digest of its settings.
    pub model: String,
    pub code: String,
    /// When it first failed since it last answered.
    pub since: Timestamp,
    /// When it last failed, or was last tried.
    pub last: Timestamp,
    pub until: Timestamp,
    /// How often in a row it failed.
    pub times: u32,
}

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
CREATE TABLE IF NOT EXISTS standby (
  run INTEGER PRIMARY KEY,
  subject TEXT NOT NULL,
  process TEXT NOT NULL,
  stamp TEXT NOT NULL,
  next INTEGER,
  leaves INTEGER NOT NULL DEFAULT 0,
  since INTEGER NOT NULL,
  gone INTEGER
);
CREATE TABLE IF NOT EXISTS holds (flow TEXT PRIMARY KEY, clerk INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS ways (
  run INTEGER PRIMARY KEY,
  gate TEXT NOT NULL,
  closed INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS standings (
  who TEXT PRIMARY KEY,
  worked INTEGER,
  code TEXT,
  since INTEGER,
  last INTEGER,
  times INTEGER NOT NULL DEFAULT 0,
  settings TEXT,
  changed INTEGER
);
CREATE TABLE IF NOT EXISTS pauses (
  role TEXT NOT NULL,
  model TEXT NOT NULL,
  code TEXT NOT NULL,
  since INTEGER NOT NULL,
  last INTEGER NOT NULL,
  until INTEGER NOT NULL,
  times INTEGER NOT NULL,
  PRIMARY KEY (role, model)
);
CREATE TABLE IF NOT EXISTS marks (name TEXT PRIMARY KEY, value TEXT NOT NULL);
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
        let changed = self.0.execute(
            "UPDATE runs SET ended = ?2, ended_at = ?3 WHERE id = ?1 AND ended IS NULL",
            params![id, json(ended), now.as_millisecond()],
        )?;
        match self.run(id)? {
            Some(run) if changed > 0 => self.note_end(&run, ended, now),
            _ => Ok(()),
        }
    }

    /// What the end of a run tells of its agent.
    fn note_end(&self, run: &Run, ended: &Ended, now: Timestamp) -> Result<()> {
        let is_crews = matches!(run.job, Job::Errand { .. });
        let who = if is_crews { CREW } else { standing::SECRETARY };
        let code = match (ended.outcome, ended.error.as_deref()) {
            // Whoever stops an errand can do so before its agent was started.
            (Outcome::Stopped, _) if is_crews => return Ok(()),
            (Outcome::Finished | Outcome::Stopped, _) => {
                return self.note_works(who, run.created, now);
            }
            // It may have worked until then.
            (Outcome::TimedOut, _) => return Ok(()),
            (Outcome::SignedOut | Outcome::Died, _) | (_, None) => ended.outcome.name(),
            (Outcome::Failed, Some(code)) => code,
        };
        // An errand can also fail for what it asks, such as a folder that is
        // gone.
        let of_agent = Error::Agent(String::new()).code();
        if is_crews && !standing::lasts(code) && ![of_agent, Outcome::Died.name()].contains(&code) {
            return Ok(());
        }
        self.note_failure(who, code, run.created, now)
    }

    /// Notes that an agent that was started at `began` did what it was started
    /// for. Runs end beside each other, so a failure after `now` can be known
    /// already, and stays.
    pub fn note_works(&self, who: &str, began: Timestamp, now: Timestamp) -> Result<()> {
        self.0.execute(
            "INSERT INTO standings (who, worked) VALUES (?1, ?2)
             ON CONFLICT (who) DO UPDATE SET worked = max(coalesce(worked, ?2), ?2),
               code = iif(last > ?2, code, NULL), since = iif(last > ?2, since, NULL),
               last = iif(last > ?2, last, NULL), times = iif(last > ?2, times, 0)
             WHERE changed IS NULL OR changed <= ?3",
            params![who, now.as_millisecond(), began.as_millisecond()],
        )?;
        Ok(())
    }

    /// Notes that an agent that was started at `began` failed. Those that were
    /// under way at the first failure count as one with it.
    pub fn note_failure(
        &self,
        who: &str,
        code: &str,
        began: Timestamp,
        now: Timestamp,
    ) -> Result<()> {
        self.0.execute(
            "INSERT INTO standings (who, code, since, last, times) VALUES (?1, ?2, ?4, ?4, 1)
             ON CONFLICT (who) DO UPDATE SET code = iif(last > ?4, code, ?2),
               since = min(coalesce(since, ?4), ?4),
               times = times + (since IS NULL OR since <= ?3),
               last = max(coalesce(last, ?4), ?4)
             WHERE (worked IS NULL OR worked <= ?4) AND (changed IS NULL OR changed <= ?3)",
            params![who, code, began.as_millisecond(), now.as_millisecond()],
        )?;
        Ok(())
    }

    /// Notes by which settings an agent is started from now on. What came of
    /// other settings says nothing of it, also where that still is to end.
    pub fn note_settings(&self, who: &str, settings: &str, now: Timestamp) -> Result<()> {
        self.0.execute(
            "INSERT INTO standings (who, settings) VALUES (?1, ?2)
             ON CONFLICT (who) DO UPDATE SET settings = ?2,
               changed = iif(settings IS NULL, changed, ?3),
               worked = iif(settings IS NULL, worked, NULL),
               code = iif(settings IS NULL, code, NULL),
               since = iif(settings IS NULL, since, NULL),
               last = iif(settings IS NULL, last, NULL),
               times = iif(settings IS NULL, times, 0)
             WHERE settings IS NOT ?2",
            params![who, settings, now.as_millisecond()],
        )?;
        Ok(())
    }

    /// Forgets how an agent fails, unless it failed again after `last`.
    pub fn forget_failure(&self, who: &str, last: Timestamp) -> Result<()> {
        self.0.execute(
            "UPDATE standings SET code = NULL, since = NULL, last = NULL, times = 0
             WHERE who = ?1 AND last = ?2",
            params![who, last.as_millisecond()],
        )?;
        Ok(())
    }

    /// How each agent that was started stands.
    pub fn standings(&self) -> Result<Vec<Standing>> {
        let sql =
            "SELECT who, worked, code, since, last, times, settings FROM standings ORDER BY who";
        let mut statement = self.0.prepare(sql)?;
        let rows = statement.query_map([], |row| {
            let code: Option<String> = row.get(2)?;
            let failure = match code {
                Some(code) => Some(Failure {
                    code,
                    since: time(row, 3)?,
                    last: time(row, 4)?,
                    times: row.get(5)?,
                }),
                None => None,
            };
            let worked: Option<i64> = row.get(1)?;
            Ok(Standing {
                who: row.get(0)?,
                settings: row.get(6)?,
                worked: worked.and_then(|at| Timestamp::from_millisecond(at).ok()),
                failure,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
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

    /// The runs created from the time on, the oldest first.
    pub fn since(&self, since: Timestamp) -> Result<Vec<Run>> {
        self.runs("WHERE created >= ?1 ORDER BY id", [since.as_millisecond()])
    }

    /// The runs that were under way between the two times, the oldest first.
    pub fn between(&self, from: Timestamp, to: Timestamp) -> Result<Vec<Run>> {
        self.runs(
            "WHERE created<?2 AND (ended_at IS NULL OR ended_at>=?1) ORDER BY id",
            [from.as_millisecond(), to.as_millisecond()],
        )
    }

    /// When the latest run of the task that ended did so.
    pub fn ended_last(&self, task: i64) -> Result<Option<Timestamp>> {
        let sql = "SELECT max(ended_at) FROM runs WHERE subject = ?1 AND ended IS NOT NULL";
        let at: Option<i64> = self
            .0
            .query_row(sql, [task_subject(task)], |row| row.get(0))?;
        Ok(at.and_then(|at| Timestamp::from_millisecond(at).ok()))
    }

    /// The task Akasha added to dream, once it did.
    pub fn dreams(&self) -> Result<Option<i64>> {
        let value = self.mark(DREAM)?;
        Ok(value.and_then(|value| value.parse().ok()))
    }

    pub fn dream_in(&self, task: i64) -> Result<()> {
        self.set_mark(DREAM, &task.to_string())
    }

    pub fn usage(&self, whose: Whose, agent: AgentKind) -> Result<Option<Usage>> {
        let value = self.mark(&usage_mark(whose, agent))?;
        Ok(value.and_then(|value| serde_json::from_str(&value).ok()))
    }

    pub fn note_usage(&self, whose: Whose, agent: AgentKind, usage: &Usage) -> Result<()> {
        self.set_mark(&usage_mark(whose, agent), &json(usage))
    }

    fn mark(&self, name: &str) -> Result<Option<String>> {
        let sql = "SELECT value FROM marks WHERE name = ?1";
        Ok(self.0.query_row(sql, [name], |row| row.get(0)).optional()?)
    }

    fn set_mark(&self, name: &str, value: &str) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO marks (name, value) VALUES (?1, ?2)";
        self.0.execute(sql, [name, value])?;
        Ok(())
    }

    pub fn last_of_task(&self, task: i64) -> Result<Option<Run>> {
        let which = "WHERE subject = ?1 ORDER BY id DESC LIMIT 1";
        Ok(self.runs(which, [task_subject(task)])?.pop())
    }

    /// How often the secretary was started since then: its runs, without those
    /// whose agent was kept from working and did nothing, and what it was asked
    /// beside them.
    pub fn created_since(&self, time: Timestamp) -> Result<u32> {
        Ok(self.count_since(SECRETARY, time)? + self.calls_since(Role::Secretary, "", time)?)
    }

    /// As `created_since`, of the crew.
    pub fn errands_since(&self, time: Timestamp) -> Result<u32> {
        self.count_since(&format!("NOT ({SECRETARY})"), time)
    }

    fn count_since(&self, which: &str, time: Timestamp) -> Result<u32> {
        let sql = format!("SELECT ended FROM runs WHERE created >= ?1 AND {which}");
        let mut statement = self.0.prepare(&sql)?;
        let ended = statement.query_map([time.as_millisecond()], |row| row.get(0))?;
        let mut count = 0;
        for ended in ended {
            let ended: Option<String> = ended?;
            let ended: Option<Ended> = ended
                .map(|ended| serde_json::from_str(&ended))
                .transpose()?;
            count += u32::from(!ended.is_some_and(|ended| ended.kept_out()));
        }
        Ok(count)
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

    /// Notes that the clerk waits for its next turn. One that was told to
    /// leave meanwhile still has to.
    pub fn stand_by(&self, run: i64, process: Process, stamp: &str, now: Timestamp) -> Result<()> {
        let sql = "INSERT INTO standby (run, subject, process, stamp, since)
                   VALUES (?1, ?2, ?3, ?4, ?5)
                   ON CONFLICT (run) DO UPDATE SET next = NULL, since = excluded.since";
        let now = now.as_millisecond();
        self.0
            .execute(sql, params![run, CLERK, json(&process), stamp, now])?;
        Ok(())
    }

    /// All clerks that stay, the one that was used last at the end.
    pub fn clerks(&self) -> Result<Vec<Clerk>> {
        let sql = "SELECT s.run, s.process, s.stamp, s.next, s.leaves, s.since,
                          coalesce(r.created, s.since)
                   FROM standby s LEFT JOIN runs r ON r.id = s.run
                   WHERE s.gone IS NULL ORDER BY s.since, s.run";
        let mut statement = self.0.prepare(sql)?;
        let rows = statement.query_map([], |row| {
            Ok(Clerk {
                run: row.get(0)?,
                process: parsed(row, 1)?,
                stamp: row.get(2)?,
                next: row.get(3)?,
                leaves: row.get(4)?,
                since: time(row, 5)?,
                begun: time(row, 6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn clerk(&self, run: i64) -> Result<Option<Clerk>> {
        let all = self.clerks()?;
        Ok(all.into_iter().find(|one| one.run == run))
    }

    /// Hands a turn to the clerk, if it waits and is as it would be started
    /// now.
    pub fn hand_over(&self, id: i64, clerk: i64, stamp: &str) -> Result<bool> {
        let sql = "UPDATE standby SET next = ?1
                   WHERE run = ?2 AND stamp = ?3 AND next IS NULL AND leaves = 0 AND gone IS NULL
                   RETURNING process";
        self.tell(sql, params![id, clerk, stamp])
    }

    /// Has a clerk take no more. Nothing if it was handed a turn before.
    pub fn leave(&self, run: i64) -> Result<bool> {
        let sql = "UPDATE standby SET leaves = 1 WHERE run = ?1 AND next IS NULL
                   RETURNING process";
        self.tell(sql, params![run])
    }

    /// Has every clerk leave, after its turn where it has one.
    pub fn dismiss(&self) -> Result<()> {
        let sql = "UPDATE standby SET leaves = 1 WHERE run = ?1 RETURNING process";
        for one in self.clerks()? {
            self.tell(sql, params![one.run])?;
        }
        Ok(())
    }

    /// Wakes the process whose entry was changed, if there was one.
    fn tell(&self, sql: &str, params: impl Params) -> Result<bool> {
        let process: Option<String> = self.0.query_row(sql, params, |row| row.get(0)).optional()?;
        let Some(process) = process else {
            return Ok(false);
        };
        serde_json::from_str::<Process>(&process)?.wake();
        Ok(true)
    }

    /// Notes that the clerk is gone. Until when it stayed is kept, as its
    /// agent can have written something all the time.
    pub fn forget_clerk(&self, run: i64, now: Timestamp) -> Result<()> {
        let sql = "UPDATE standby SET gone = ?2 WHERE run = ?1";
        self.0.execute(sql, [run, now.as_millisecond()])?;
        Ok(())
    }

    /// Notes that the clerk holds these flows: their next turns are its.
    pub fn hold(&self, flows: &[String], clerk: i64) -> Result<()> {
        let sql = "INSERT OR REPLACE INTO holds (flow, clerk) VALUES (?1, ?2)";
        for flow in flows {
            self.0.execute(sql, params![flow, clerk])?;
        }
        Ok(())
    }

    /// Which clerk holds each flow that one holds.
    pub fn holds(&self) -> Result<HashMap<String, i64>> {
        let mut statement = self.0.prepare("SELECT flow, clerk FROM holds")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Lets go of the flows of the clerks that are gone, which are all but
    /// these.
    pub fn release_holds(&self, alive: &[i64]) -> Result<()> {
        let sql = "DELETE FROM holds WHERE clerk NOT IN (SELECT value FROM json_each(?1))";
        self.0.execute(sql, [json(&alive)])?;
        Ok(())
    }

    /// Gives what one clerk held to another, which carries out its turn.
    pub fn pass_holds(&self, from: i64, to: i64) -> Result<()> {
        let sql = "UPDATE holds SET clerk = ?2 WHERE clerk = ?1";
        self.0.execute(sql, [from, to])?;
        Ok(())
    }

    /// Notes that the run is let in at Gate, and under what identity there.
    pub fn note_way(&self, run: i64, gate: &str) -> Result<()> {
        let sql = "INSERT INTO ways (run, gate) VALUES (?1, ?2)";
        self.0.execute(sql, params![run, gate])?;
        Ok(())
    }

    /// Whether the run was let in at Gate, also after it ended.
    pub fn has_way(&self, run: i64) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM ways WHERE run = ?1)";
        Ok(self.0.query_row(sql, [run], |row| row.get(0))?)
    }

    /// The runs that ended and are still let in at Gate, with their identity
    /// there.
    pub fn ways_left(&self) -> Result<Vec<(i64, String)>> {
        let sql = "SELECT w.run, w.gate FROM ways w JOIN runs r ON r.id = w.run
                   WHERE w.closed = 0 AND r.ended IS NOT NULL ORDER BY w.run";
        let mut statement = self.0.prepare(sql)?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn close_way(&self, run: i64) -> Result<()> {
        let sql = "UPDATE ways SET closed = 1 WHERE run = ?1";
        self.0.execute(sql, [run])?;
        Ok(())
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

    /// Whether somebody else's words were behind a turn the clerk had, which
    /// its session still holds.
    pub fn clerk_heard_others(&self, clerk: i64) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM runs JOIN others ON run = id
                   WHERE process = (SELECT process FROM runs WHERE id = ?1))";
        Ok(self.0.query_row(sql, [clerk], |row| row.get(0))?)
    }

    /// Whether what was written into the task in that second can come from
    /// somebody else's words. Any run under way can have written it, and so can
    /// what the agent of a clerk left running after a turn, unless it named
    /// the hold, which the task's own run has.
    pub fn others_wrote(&self, task: i64, at: Timestamp, hold: bool) -> Result<bool> {
        let from = at.as_second() * 1000;
        let sql = format!(
            "SELECT id IN (SELECT run FROM others) AS foreign_words FROM runs
             WHERE created < ?1 + 1000 AND {SECRETARY} AND (ended_at IS NULL OR ended_at >= ?1
               OR EXISTS (SELECT 1 FROM standby WHERE standby.process = runs.process
                 AND (gone IS NULL OR gone >= ?1)))
             ORDER BY (?3 AND subject = ?2) DESC, foreign_words DESC LIMIT 1"
        );
        let params = params![from, task_subject(task), hold];
        let found = self.0.query_row(&sql, params, |row| row.get(0));
        Ok(found.optional()?.unwrap_or(false))
    }

    /// Counts one question to the model of a role that has this digest, unless
    /// it was started as often as it may be since then.
    pub fn call(
        &self,
        role: Role,
        model: &str,
        limit: u32,
        since: Timestamp,
        now: Timestamp,
    ) -> Result<bool> {
        let alone = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        alone.execute("DELETE FROM calls WHERE at < ?1", [since.as_millisecond()])?;
        let used = match role {
            Role::Secretary => self.created_since(since)?,
            Role::Triage | Role::Gate => self.calls_since(role, model, since)?,
        };
        let may = used < limit;
        if may {
            let sql = "INSERT INTO calls (role, at) VALUES (?1, ?2)";
            alone.execute(sql, params![seat(role, model), now.as_millisecond()])?;
        }
        alone.commit()?;
        Ok(may)
    }

    pub fn calls_since(&self, role: Role, model: &str, time: Timestamp) -> Result<u32> {
        // An earlier version counted the calls of a role under its name alone.
        let sql = "SELECT count(*) FROM calls WHERE role IN (?1, ?2) AND at >= ?3";
        let params = params![seat(role, model), role.name(), time.as_millisecond()];
        Ok(self.0.query_row(sql, params, |row| row.get(0))?)
    }

    /// Until when a model of the role is passed over, if it is.
    pub fn pause_of(&self, role: Role, model: &str) -> Result<Option<Pause>> {
        let sql = "SELECT model, code, since, last, until, times FROM pauses
                   WHERE role = ?1 AND model = ?2";
        let row = self.0.query_row(sql, [role.name(), model], |row| {
            Ok(Pause {
                model: row.get(0)?,
                code: row.get(1)?,
                since: time(row, 2)?,
                last: time(row, 3)?,
                until: time(row, 4)?,
                times: row.get(5)?,
            })
        });
        Ok(row.optional()?)
    }

    /// Has a model of the role be passed over that was asked at `began` and
    /// could not answer, for as long as `length` says for so many times in a
    /// row. Those that were asked side by side count as one.
    pub fn pause(
        &self,
        role: Role,
        model: &str,
        code: &str,
        began: Timestamp,
        now: Timestamp,
        length: impl Fn(u32) -> SignedDuration,
    ) -> Result<()> {
        let alone = Transaction::new_unchecked(&self.0, TransactionBehavior::Immediate)?;
        let before = self.pause_of(role, model)?;
        if before.as_ref().is_some_and(|before| before.last > began) {
            return Ok(());
        }
        let times = before.as_ref().map_or(1, |before| before.times + 1);
        let since = before.map_or(now, |before| before.since);
        alone.execute(
            "INSERT OR REPLACE INTO pauses (role, model, code, since, last, until, times)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                role.name(),
                model,
                code,
                since.as_millisecond(),
                now.as_millisecond(),
                (now + length(times)).as_millisecond(),
                times,
            ],
        )?;
        Ok(alone.commit()?)
    }

    /// Leaves it to the caller to look whether the model answers again, unless
    /// somebody else does since `pause` was read.
    pub fn claim(
        &self,
        role: Role,
        pause: &Pause,
        now: Timestamp,
        length: SignedDuration,
    ) -> Result<bool> {
        let sql = "UPDATE pauses SET until = ?3, last = ?4
                   WHERE role = ?1 AND model = ?2 AND until = ?5 AND last = ?6";
        let until = (now + length).as_millisecond();
        let (read_until, read_last) = (pause.until.as_millisecond(), pause.last.as_millisecond());
        let changed = self.0.execute(
            sql,
            params![
                role.name(),
                pause.model,
                until,
                now.as_millisecond(),
                read_until,
                read_last
            ],
        )?;
        Ok(changed > 0)
    }

    /// Passes the model over no longer.
    pub fn resume(&self, role: Role, model: &str) -> Result<()> {
        let sql = "DELETE FROM pauses WHERE role = ?1 AND model = ?2";
        self.0.execute(sql, [role.name(), model])?;
        Ok(())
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
        let failed = |code: &str| Ended {
            error: Some(code.into()),
            ..Ended::with(Outcome::Failed)
        };
        let id = records.create(&task(1), from).unwrap();
        records.end(id, &failed("unpaid"), from).unwrap();
        assert_eq!(records.created_since(from).unwrap(), 1);
        let id = records.create(&task(1), from).unwrap();
        records.end(id, &failed("agent_failed"), from).unwrap();
        assert_eq!(records.created_since(from).unwrap(), 2);
        // The limit was reached halfway.
        let halfway = Ended {
            used_tools: true,
            ..failed("usage_limit")
        };
        let id = records.create(&task(1), from).unwrap();
        records.end(id, &halfway, from).unwrap();
        assert_eq!(records.created_since(from).unwrap(), 3);
    }

    #[test]
    fn the_last_failure_is_known_even_of_one_that_began_before_the_first() {
        let (_dir, _, records) = records();
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let fail = |began, now| {
            records
                .note_failure("secretary", "agent_failed", at(began), at(now))
                .unwrap();
            let failure = records.standings().unwrap().remove(0).failure.unwrap();
            (failure.since, failure.last, failure.times)
        };
        assert_eq!(fail(10, 50), (at(50), at(50), 1));
        assert_eq!(fail(20, 60), (at(50), at(60), 1), "under way at once");
        assert_eq!(fail(55, 70), (at(50), at(70), 2), "begun after a failure");
    }

    #[test]
    fn what_ended_last_counts_in_whatever_order_it_is_noted() {
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        for (worked, failed) in [(20, 10), (10, 20)] {
            for works_first in [true, false] {
                let (_dir, _, records) = records();
                let works = || {
                    records
                        .note_works("secretary", at(worked), at(worked))
                        .unwrap()
                };
                if works_first {
                    works();
                }
                records
                    .note_failure("secretary", "unpaid", at(1), at(failed))
                    .unwrap();
                if !works_first {
                    works();
                }
                let standing = records.standings().unwrap().remove(0);
                let last = standing.failure.map(|failure| failure.last);
                assert_eq!(last, (failed > worked).then(|| at(failed)));
                assert_eq!(standing.worked, Some(at(worked)));
            }
        }
    }

    #[test]
    fn a_failure_is_named_by_the_last_in_whatever_order_they_are_noted() {
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let both = [("agent_failed", 10), ("usage_limit", 20)];
        for order in [[0, 1], [1, 0]] {
            let (_dir, _, records) = records();
            for (code, ended) in order.map(|n| both[n]) {
                records
                    .note_failure("secretary", code, at(1), at(ended))
                    .unwrap();
            }
            let expected = Failure {
                code: "usage_limit".into(),
                since: at(10),
                last: at(20),
                times: 1,
            };
            let standing = records.standings().unwrap().remove(0);
            assert_eq!(standing.failure, Some(expected));
        }
    }

    #[test]
    fn a_role_is_called_only_as_often_as_it_may() {
        let (_dir, _, records) = records();
        let at = |ms| Timestamp::from_millisecond(ms).unwrap();
        let call = |role, since, now| records.call(role, "near", 2, at(since), at(now)).unwrap();
        assert!(call(Role::Triage, 10, 11));
        assert!(call(Role::Triage, 10, 12));
        assert!(!call(Role::Triage, 10, 13));
        assert!(call(Role::Gate, 10, 13), "each role has its own count");
        assert_eq!(
            records.calls_since(Role::Triage, "near", at(10)).unwrap(),
            2
        );
        assert!(call(Role::Triage, 20, 21), "the next day");
        records.create(&task(1), at(30)).unwrap();
        assert!(call(Role::Secretary, 30, 31));
        assert!(!call(Role::Secretary, 30, 32), "its runs count as well");
        assert_eq!(records.created_since(at(30)).unwrap(), 2);
    }

    #[test]
    fn what_was_counted_for_a_role_alone_counts_for_its_model() {
        let (_dir, _, records) = records();
        let now = Timestamp::now();
        let sql = "INSERT INTO calls (role, at) VALUES ('triage', ?1)";
        records.0.execute(sql, [now.as_millisecond()]).unwrap();
        let may = |role| records.call(role, "near", 1, now, now).unwrap();
        assert!(!may(Role::Triage));
        assert!(may(Role::Gate));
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
        let first = run(&talk("studio/C1/1.5"), 10, 20, true);
        run(&task(1), 15, 30, false);
        assert!(records.is_by_others(first).unwrap() && !records.is_by_others(2).unwrap());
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

    fn talk(conversation: &str) -> Job {
        Job::Conversation {
            conversation: conversation.into(),
            items: vec![1],
            person: false,
            reports: Vec::new(),
        }
    }

    const OTHER: Process = Process { pid: 3, started: 4 };

    /// A clerk in this process that had one turn, which ended at 20.
    fn clerk(records: &Records, process: Process, others: bool) -> i64 {
        let at = |second| Timestamp::from_second(second).unwrap();
        let id = records.create(&talk("studio/C1/1.5"), at(10)).unwrap();
        records.begin(id, process).unwrap();
        if others {
            records.rests_on_others(id).unwrap();
        }
        records.stand_by(id, process, "v1", at(20)).unwrap();
        let ended = Ended::with(Outcome::Finished);
        records.end(id, &ended, at(20)).unwrap();
        id
    }

    #[test]
    fn a_clerk_can_write_after_its_turn_ended() {
        let (_dir, _, records) = records();
        let at = |second| Timestamp::from_second(second).unwrap();
        let wrote = |second, hold| records.others_wrote(1, at(second), hold).unwrap();
        let alone = clerk(&records, ME, false);
        assert!(!wrote(30, false), "only the person spoke with it");
        assert!(!records.clerk_heard_others(alone).unwrap());
        let heard = clerk(&records, OTHER, true);
        assert!(wrote(30, false) && records.clerk_heard_others(heard).unwrap());
        let later = records.create(&talk("studio/C1/2.5"), at(25)).unwrap();
        records.begin(later, ME).unwrap();
        assert!(
            !records.clerk_heard_others(alone).unwrap(),
            "turn {later} heard nobody else"
        );
        records.forget_clerk(heard, at(40)).unwrap();
        assert!(wrote(30, false) && wrote(40, false) && !wrote(41, false));
    }

    #[test]
    fn a_turn_is_handed_to_the_clerk_named_if_it_is_as_it_would_start_now() {
        let (_dir, _, records) = records();
        records
            .stand_by(1, ME, "v1", Timestamp::UNIX_EPOCH)
            .unwrap();
        for (clerk, stamp) in [(5, "v1"), (1, "v2")] {
            assert!(!records.hand_over(2, clerk, stamp).unwrap());
        }
        assert!(records.hand_over(2, 1, "v1").unwrap());
        assert_eq!(records.clerk(1).unwrap().unwrap().next, Some(2));
        assert!(!records.hand_over(3, 1, "v1").unwrap(), "it has one");
        assert!(!records.leave(1).unwrap(), "what it has must not be lost");
        records
            .stand_by(1, ME, "v1", Timestamp::UNIX_EPOCH)
            .unwrap();
        assert!(records.leave(1).unwrap());
        assert!(!records.hand_over(3, 1, "v1").unwrap());
        records
            .stand_by(1, ME, "v1", Timestamp::UNIX_EPOCH)
            .unwrap();
        assert!(records.clerk(1).unwrap().unwrap().leaves);
        records.forget_clerk(1, Timestamp::now()).unwrap();
        assert!(records.clerks().unwrap().is_empty());
    }

    #[test]
    fn a_clerk_is_known_since_its_first_turn_began() {
        let (_dir, _, records) = records();
        let id = clerk(&records, ME, false);
        let clerk = records.clerk(id).unwrap().unwrap();
        assert_eq!(clerk.begun, Timestamp::from_second(10).unwrap());
        assert_eq!(clerk.since, Timestamp::from_second(20).unwrap());
    }

    #[test]
    fn a_flow_is_held_by_one_clerk_while_it_lives() {
        let (_dir, _, records) = records();
        let flows = |names: &[&str]| {
            names
                .iter()
                .map(|name| name.to_string())
                .collect::<Vec<_>>()
        };
        records
            .hold(&flows(&["studio/D1", "notes:px17.md"]), 1)
            .unwrap();
        records.hold(&flows(&["studio/C1/1.5"]), 2).unwrap();
        records.hold(&flows(&["notes:px17.md"]), 2).unwrap();
        let held = records.holds().unwrap();
        assert_eq!(held.get("studio/D1"), Some(&1));
        assert_eq!(held.get("notes:px17.md"), Some(&2), "the last turn had it");
        records.pass_holds(2, 3).unwrap();
        assert_eq!(records.holds().unwrap().get("studio/C1/1.5"), Some(&3));
        records.release_holds(&[3]).unwrap();
        let held = records.holds().unwrap();
        assert_eq!(held.len(), 2);
        assert!(!held.contains_key("studio/D1"));
        records.release_holds(&[]).unwrap();
        assert!(records.holds().unwrap().is_empty());
    }

    #[test]
    fn the_turns_of_clerks_share_a_folder_and_keep_no_session_and_a_task_its_own() {
        let items = Job::Items {
            items: vec![1],
            sources: vec!["notes".into()],
        };
        let talk = talk("studio/C1/1.5");
        assert_eq!(items.subject(), talk.subject());
        assert!(items.is_clerks() && talk.is_clerks() && !task(1).is_clerks());
        assert!(!items.continues() && !talk.continues() && task(1).continues());
        assert_ne!(task(1).subject(), task(2).subject());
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

    #[test]
    fn what_akasha_did_once_is_remembered_for_good() {
        let (_dir, places, records) = records();
        assert_eq!(records.dreams().unwrap(), None);
        records.dream_in(12).unwrap();
        assert_eq!(Records::open(&places).unwrap().dreams().unwrap(), Some(12));
    }

    #[test]
    fn the_end_of_the_latest_run_of_a_task_is_when_it_was_last_carried_out() {
        let (_dir, _places, records) = records();
        let at = |second| Timestamp::from_second(second).unwrap();
        assert_eq!(records.ended_last(4).unwrap(), None);
        let first = records.create(&task(4), at(10)).unwrap();
        records
            .end(first, &Ended::with(Outcome::Finished), at(20))
            .unwrap();
        let second = records.create(&task(4), at(30)).unwrap();
        records.create(&task(5), at(40)).unwrap();
        assert_eq!(records.ended_last(4).unwrap(), Some(at(20)));
        records
            .end(second, &Ended::with(Outcome::Died), at(50))
            .unwrap();
        assert_eq!(records.ended_last(4).unwrap(), Some(at(50)));
    }

    #[test]
    fn the_latest_reading_of_the_usage_limits_replaces_the_one_before() {
        let (_dir, _places, records) = records();
        let at = |second| Timestamp::from_second(second).unwrap();
        assert_eq!(
            records.usage(Whose::Secretary, AgentKind::Codex).unwrap(),
            None
        );
        let reading = |percent| Usage {
            at: at(10),
            limits: vec![Limit {
                percent,
                resets: Some(at(3600)),
            }],
        };
        records
            .note_usage(Whose::Secretary, AgentKind::Codex, &reading(20.0))
            .unwrap();
        records
            .note_usage(Whose::Secretary, AgentKind::Codex, &reading(60.0))
            .unwrap();
        assert_eq!(
            records.usage(Whose::Secretary, AgentKind::Codex).unwrap(),
            Some(reading(60.0))
        );
        assert_eq!(
            records.usage(Whose::Secretary, AgentKind::Claude).unwrap(),
            None
        );
    }
}
