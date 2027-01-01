//! Consent for the rest of one task. It is the person's as a rule is, and ends
//! with the task, so it lies in the records and not in their file.

use super::action::{Action, Caller, Class, Target};
use super::{Asked, Decided, Directory, allowed_since};
use crate::error::Result;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Transaction, params};
use serde::Serialize;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS granted(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task INTEGER NOT NULL,
  connection TEXT NOT NULL,
  body TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS granted_task ON granted(task);
";

/// A task until it ends the next time. Opened again it is other work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Work {
    task: i64,
    endings: usize,
}

impl Work {
    pub fn of(action: &Action, directory: &(impl Directory + ?Sized)) -> Option<Self> {
        let task = action.grantable()?;
        let endings = directory.endings(task)?;
        Some(Self { task, endings })
    }
}

/// What passes unasked until the task ends.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Granted {
    pub id: i64,
    pub task: i64,
    /// How often the task had ended when it was given.
    pub endings: usize,
    pub account: String,
    pub action: String,
    /// Empty where nobody knows what the action is done to.
    pub to: Vec<Place>,
    pub per_day: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, serde::Deserialize)]
struct Body {
    endings: usize,
    account: String,
    action: String,
    to: Vec<Place>,
    per_day: u32,
}

impl Granted {
    /// It in one line, for the person.
    pub fn describe(&self) -> String {
        let to: Vec<&str> = self.to.iter().map(|one| one.name.as_str()).collect();
        let to = match to.is_empty() {
            true => "targets nobody knows".into(),
            false => to.join(", "),
        };
        format!(
            "allow {} to {to} on {} until task {} ends, {} in a day",
            self.action, self.account, self.task, self.per_day
        )
    }

    fn covers(&self, action: &Action) -> bool {
        let is_named = |target: &Target| self.to.iter().any(|one| one.id == target.id);
        self.action == action.tool
            && self.to.is_empty() == action.targets.is_empty()
            && action.targets.iter().all(is_named)
    }
}

impl Action {
    /// The task the person can let the like of it pass for. What cannot be
    /// undone, or hides what it says, they look at each time.
    pub(super) fn grantable(&self) -> Option<i64> {
        let may = self.caller == Caller::Secretary
            && self.class() != Class::Final
            && !self.hides_something()
            && self.targets.iter().all(|one| !one.id.is_empty());
        self.task().filter(|_| may)
    }

    fn task(&self) -> Option<i64> {
        self.subject.strip_prefix("task:")?.parse().ok()
    }
}

/// Keeps it once, however often the person says it.
pub(super) fn add(tx: &Transaction, action: &Action, work: Work, per_day: u32) -> Result<Granted> {
    let same = |one: &Granted| one.covers(action) && one.to.len() == action.targets.len();
    if let Some(there) = of(tx, work, &action.connection)?.into_iter().find(same) {
        return Ok(there);
    }
    let place = |one: &Target| Place {
        id: one.id.clone(),
        name: one.name.clone(),
    };
    let Work { task, endings } = work;
    let body = Body {
        endings,
        account: action.account.clone(),
        action: action.tool.clone(),
        to: action.targets.iter().map(place).collect(),
        per_day,
    };
    let sql = "INSERT INTO granted(task,connection,body) VALUES(?,?,?)";
    let text = serde_json::to_string(&body).expect("it is plain data");
    tx.execute(sql, params![task, action.connection, text])?;
    Ok(granted(tx.last_insert_rowid(), task, body))
}

/// Whether the person let the like of it pass for its task, and not as many
/// passed within the day.
pub(super) fn lets_pass(
    tx: &Transaction,
    action: &Action,
    work: Option<Work>,
    now: Timestamp,
) -> Result<bool> {
    let Some(work) = work else {
        return Ok(false);
    };
    let since = now - SignedDuration::from_hours(24);
    let for_it = |one: &Asked| {
        one.action.subject == action.subject && matches!(one.decided, Some(Decided::Task))
    };
    for one in of(tx, work, &action.connection)? {
        let to: Vec<String> = one.to.iter().map(|place| place.id.clone()).collect();
        if one.covers(action)
            && allowed_since(tx, action, &to, since, for_it)? < one.per_day as usize
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn all(tx: &Transaction) -> Result<Vec<Granted>> {
    let mut found = tx.prepare("SELECT id,task,body FROM granted ORDER BY id")?;
    let rows = found.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    read(rows)
}

fn of(tx: &Transaction, work: Work, connection: &str) -> Result<Vec<Granted>> {
    let sql = "SELECT id,task,body FROM granted WHERE task=? AND connection=? ORDER BY id";
    let mut found = tx.prepare(sql)?;
    let rows = found.query_map(params![work.task, connection], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    })?;
    let mut found = read(rows)?;
    found.retain(|one| one.endings == work.endings);
    Ok(found)
}

fn read(rows: impl Iterator<Item = rusqlite::Result<(i64, i64, String)>>) -> Result<Vec<Granted>> {
    rows.map(|row| {
        let (id, task, body) = row?;
        Ok(granted(id, task, serde_json::from_str(&body)?))
    })
    .collect()
}

fn granted(id: i64, task: i64, body: Body) -> Granted {
    let Body {
        endings,
        account,
        action,
        to,
        per_day,
    } = body;
    Granted {
        id,
        task,
        endings,
        account,
        action,
        to,
        per_day,
    }
}
