//! Consent for the rest of one task. It is the person's as a rule is, and ends
//! with the task, so it lies in the records and not in their file.

use super::action::{Action, ActsAs, Caller, Class, Target};
use super::{Asked, Decided, Directory, allowed_since, select};
use crate::error::Result;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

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
    #[serde(skip)]
    seen: Vec<Seen>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
}

/// How far an action went that the person looked at as they let the like of it
/// pass. Who exactly sees it is not kept, as one more of their own is no news.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    reach: Option<Seers>,
    notifies: Option<Vec<String>>,
    acts_as: Option<ActsAs>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Seers {
    public: bool,
    outside: usize,
}

impl Seen {
    fn of(action: &Action) -> Self {
        Self {
            reach: action.reach.as_ref().map(|reach| Seers {
                public: reach.public,
                outside: reach.outside,
            }),
            notifies: action.notifies.clone(),
            acts_as: action.acts_as,
        }
    }

    /// As far as both went. Nothing where they were done in different names.
    fn in_common(self, other: Self) -> Option<Self> {
        let reach = match (self.reach, other.reach) {
            (None, None) => None,
            (one, two) => {
                let (one, two) = (one.unwrap_or_default(), two.unwrap_or_default());
                Some(match (one.public, two.public) {
                    (true, _) => two,
                    (_, true) => one,
                    _ => Seers {
                        public: false,
                        outside: one.outside.min(two.outside),
                    },
                })
            }
        };
        let notifies = match (self.notifies, other.notifies) {
            (None, None) => None,
            (one, two) => {
                let (mut one, two) = (one.unwrap_or_default(), two.unwrap_or_default());
                one.retain(|it| two.contains(it));
                Some(one)
            }
        };
        (self.acts_as == other.acts_as).then_some(Self {
            reach,
            notifies,
            acts_as: self.acts_as,
        })
    }

    /// Whether the action goes no further. What nobody knows of it goes further
    /// than what was known. What nobody knew then covers what is harmless alone.
    fn covers(&self, action: &Action) -> bool {
        let now = Self::of(action);
        let reach = match (self.reach, now.reach) {
            (None, None) => true,
            (Some(_), None) => false,
            (seen, Some(now)) => {
                let seen = seen.unwrap_or_default();
                // Of what is public nobody is counted.
                seen.public || !now.public && now.outside <= seen.outside
            }
        };
        let notifies = match (&self.notifies, &now.notifies) {
            (None, None) => true,
            (Some(_), None) => false,
            (seen, Some(now)) => {
                let seen = seen.as_deref().unwrap_or_default();
                now.iter().all(|one| seen.contains(one))
            }
        };
        reach && notifies && self.acts_as == now.acts_as
    }
}

#[derive(Serialize, Deserialize)]
struct Body {
    endings: usize,
    account: String,
    action: String,
    to: Vec<Place>,
    per_day: u32,
    /// Each of it by itself: to have seen two is not to have seen them at once.
    #[serde(default)]
    seen: Vec<Seen>,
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

    /// Everything in it that somebody wrote.
    pub(super) fn texts(&self) -> Vec<&str> {
        let places = self.to.iter().map(|place| place.name.as_str());
        let told = self.seen.iter().filter_map(|one| one.notifies.as_ref());
        places.chain(told.flatten().map(String::as_str)).collect()
    }

    /// Whether it goes no further than what the person saw.
    fn has_seen(&self, action: &Action) -> bool {
        self.seen.iter().any(|one| one.covers(action))
    }

    /// Whether it is for the same account, action and targets.
    fn is_for(&self, action: &Action) -> bool {
        let is_named = |target: &Target| self.to.iter().any(|one| one.id == target.id);
        self.action == action.tool
            && self.to.is_empty() == action.targets.is_empty()
            && action.targets.iter().all(is_named)
    }

    /// As far as all of its like went. Nothing where a record does not tell any
    /// more, or they have nothing in common.
    fn common_to(&self, asked: &[Asked]) -> Option<Seen> {
        let is_like =
            |one: &&Asked| self.is_for(&one.action) && self.to.len() == one.action.targets.len();
        // Asked anew, a record can have taken on what came later.
        let seen = |one: &Asked| {
            let tells = one.round == 1 && !one.is_erased();
            tells.then(|| Seen::of(&one.action))
        };
        let mut all = asked.iter().filter(is_like).map(seen);
        let first = all.next()??;
        all.try_fold(first, |common, one| common.in_common(one?))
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

/// Keeps it once, however often the person says it. Said again of what goes
/// further, it holds for that as well.
pub(super) fn add(tx: &Transaction, action: &Action, work: Work, per_day: u32) -> Result<Granted> {
    let same = |one: &Granted| one.is_for(action) && one.to.len() == action.targets.len();
    if let Some(mut there) = of(tx, work, &action.connection)?.into_iter().find(same) {
        if !there.has_seen(action) {
            there.seen.push(Seen::of(action));
            write_seen(tx, there.id, &there.seen)?;
        }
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
        seen: vec![Seen::of(action)],
    };
    let sql = "INSERT INTO granted(task,connection,body) VALUES(?,?,?)";
    let text = serde_json::to_string(&body).expect("it is plain data");
    tx.execute(sql, params![task, action.connection, text])?;
    Ok(granted(tx.last_insert_rowid(), task, body))
}

fn write_seen(tx: &Transaction, id: i64, seen: &[Seen]) -> Result<()> {
    let sql = "UPDATE granted SET body=json_set(body,'$.seen',json(?)) WHERE id=?";
    let seen = serde_json::to_string(seen).expect("it is plain data");
    tx.execute(sql, params![seen, id])?;
    Ok(())
}

/// Earlier versions let pass whatever was done there, and wrote down neither
/// what the person saw nor which action they said it of. What was decided on
/// one can have been written over since, so nothing tells which it was. But it
/// is among the records, and what they all have in common goes no further than
/// any. Where that leaves nothing to go by the consent ends, and the person is
/// asked once.
pub(super) fn complete(connection: &mut Connection) -> Result<()> {
    const LACKING: &str = "SELECT id,task,body,connection FROM granted
        WHERE json_type(body,'$.seen') IS NULL";
    if !connection.prepare(LACKING)?.exists([])? {
        return Ok(());
    }
    let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let lacking: Vec<(i64, i64, String, String)> = tx
        .prepare(LACKING)?
        .query_map([], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for (id, task, body, connection) in lacking {
        let one = granted(id, task, serde_json::from_str(&body)?);
        let which = "subject=?1 AND connection=?2";
        let asked = select(&tx, which, params![format!("task:{task}"), connection])?;
        match one.common_to(&asked) {
            Some(seen) => write_seen(&tx, id, &[seen])?,
            None => {
                tx.execute("DELETE FROM granted WHERE id=?", [id])?;
            }
        }
    }
    Ok(tx.commit()?)
}

/// What consent for its task says to an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Says {
    Pass,
    /// It is for the like of it, which did not go as far when the person saw it.
    Beyond,
    /// There is none, or as many passed within the day.
    Nothing,
}

pub(super) fn says(
    tx: &Transaction,
    action: &Action,
    work: Option<Work>,
    now: Timestamp,
) -> Result<Says> {
    let Some(work) = work else {
        return Ok(Says::Nothing);
    };
    let since = now - SignedDuration::from_hours(24);
    let for_it = |one: &Asked| {
        one.action.subject == action.subject && matches!(one.decided, Some(Decided::Task))
    };
    let mut all = of(tx, work, &action.connection)?;
    all.retain(|one| one.is_for(action));
    let (seen, beyond): (Vec<_>, Vec<_>) = all.iter().partition(|one| one.has_seen(action));
    for one in &seen {
        let to: Vec<String> = one.to.iter().map(|place| place.id.clone()).collect();
        if allowed_since(tx, action, &to, since, for_it)? < one.per_day as usize {
            return Ok(Says::Pass);
        }
    }
    Ok(match seen.is_empty() && !beyond.is_empty() {
        true => Says::Beyond,
        false => Says::Nothing,
    })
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
        seen,
    } = body;
    Granted {
        id,
        task,
        endings,
        account,
        action,
        to,
        per_day,
        seen,
    }
}
