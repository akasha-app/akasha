use super::error::{Result, TaskError};
use super::root::make_private;
use super::task::Task;
use jiff::{SignedDuration, Timestamp};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

const FORMAT: i64 = 1;
/// Written once an item lives elsewhere. A version that does not know of that
/// would show a task without words.
const LINKED: i64 = 2;
const RECEIPTS_KEPT: SignedDuration = SignedDuration::from_hours(30 * 24);

pub(crate) struct Store {
    db: Connection,
}

/// What one transaction can read and write.
pub(crate) struct Session<'a> {
    tx: Transaction<'a>,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        make_private(dir)?;
        let mut db = Connection::open(dir.join("task.sqlite3"))?;
        // What is erased must not stay readable in the file.
        db.pragma_update(None, "secure_delete", true)?;
        // Every command is short, so waiting for others beats failing.
        db.busy_timeout(Duration::from_secs(20))?;
        if ![FORMAT, LINKED].contains(&format(&db)?) {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // Another command may have created the tables in the meantime.
            match format(&tx)? {
                FORMAT | LINKED => {}
                0 => tx.execute_batch(
                    "CREATE TABLE tasks (
                         id INTEGER PRIMARY KEY AUTOINCREMENT, open INTEGER NOT NULL,
                         body TEXT NOT NULL);
                     CREATE INDEX open_tasks ON tasks (open);
                     CREATE TABLE log (
                         n INTEGER PRIMARY KEY, task INTEGER NOT NULL, entry TEXT NOT NULL);
                     CREATE INDEX log_of_task ON log (task, n);
                     CREATE TABLE receipts (
                         key TEXT PRIMARY KEY, request TEXT NOT NULL, answer TEXT NOT NULL,
                         created INTEGER NOT NULL);
                     PRAGMA user_version = 1;",
                )?,
                _ => return Err(TaskError::UnsupportedData),
            }
            tx.commit()?;
        }
        Ok(Self { db })
    }

    pub fn read<T>(&mut self, work: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        work(&Session {
            tx: self.db.transaction()?,
        })
    }

    /// Tells whether `work` would succeed, and keeps nothing of it.
    pub fn rehearse(&mut self, work: impl FnOnce(&Session) -> Result<()>) -> Result<()> {
        work(&Session {
            tx: self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?,
        })
    }

    /// Runs `work` alone and keeps what it wrote only if it succeeds.
    pub fn write<T>(&mut self, work: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        let session = Session {
            tx: self
                .db
                .transaction_with_behavior(TransactionBehavior::Immediate)?,
        };
        let result = work(&session)?;
        session.tx.commit()?;
        Ok(result)
    }
}

fn format(db: &Connection) -> Result<i64> {
    Ok(db.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}

fn decode<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|_| TaskError::Storage("unreadable record".into()))
}

fn encode(value: &impl serde::Serialize) -> Result<String> {
    serde_json::to_string(value).map_err(|_| TaskError::Storage("unwritable record".into()))
}

fn task(id: i64, body: &str) -> Result<Task> {
    let mut task: Task = decode(body)?;
    task.id = id;
    Ok(task)
}

impl Session<'_> {
    /// Reserves the number of a new task.
    pub fn create(&self) -> Result<i64> {
        self.tx
            .execute("INSERT INTO tasks (open, body) VALUES (1, '')", [])?;
        Ok(self.tx.last_insert_rowid())
    }

    pub fn find(&self, id: i64) -> Result<Task> {
        let body: Option<String> = self
            .tx
            .query_row("SELECT body FROM tasks WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?;
        task(id, &body.ok_or(TaskError::UnknownTask)?)
    }

    /// The task of an item elsewhere.
    pub fn linked(&self, tracker: &str, item: &str) -> Result<Option<Task>> {
        let found: Option<(i64, String)> = self
            .tx
            .query_row(
                "SELECT id, body FROM tasks WHERE json_extract(body, '$.item.id') = ?2
                 AND json_extract(body, '$.item.tracker') = ?1",
                [tracker, item],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        found.map(|(id, body)| task(id, &body)).transpose()
    }

    /// A key nobody used.
    pub fn new_key(&self) -> Result<String> {
        let key = "SELECT lower(hex(randomblob(16)))";
        Ok(self.tx.query_row(key, [], |row| row.get(0))?)
    }

    pub fn tasks(&self, closed_too: bool) -> Result<Vec<Task>> {
        let mut statement = self
            .tx
            .prepare("SELECT id, body FROM tasks WHERE open = 1 OR ?1 ORDER BY id")?;
        let rows = statement.query_map([closed_too], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut tasks = Vec::new();
        for row in rows {
            let (id, body): (i64, String) = row?;
            tasks.push(task(id, &body)?);
        }
        Ok(tasks)
    }

    /// Removes everything of a task. Its number is not given out again.
    pub fn erase(&self, id: i64) -> Result<bool> {
        self.tx.execute(
            "DELETE FROM receipts WHERE json_extract(answer, '$.task.id') = ?1",
            [id],
        )?;
        self.tx.execute("DELETE FROM log WHERE task = ?1", [id])?;
        Ok(self.tx.execute("DELETE FROM tasks WHERE id = ?1", [id])? > 0)
    }

    pub fn save(&self, task: &Task, entry: &Value) -> Result<()> {
        self.put(task)?;
        self.tx.execute(
            "INSERT INTO log (task, entry) VALUES (?1, ?2)",
            params![task.id, encode(entry)?],
        )?;
        Ok(())
    }

    /// Writes the task without a word in its history.
    pub fn put(&self, task: &Task) -> Result<()> {
        if task.item.is_some() && format(&self.tx)? != LINKED {
            self.tx.pragma_update(None, "user_version", LINKED)?;
        }
        self.tx.execute(
            "UPDATE tasks SET open = ?2, body = ?3 WHERE id = ?1",
            params![task.id, task.closed.is_none(), encode(task)?],
        )?;
        Ok(())
    }

    /// The latest entries, oldest first, and whether there are older ones.
    pub fn log(&self, id: i64, limit: usize) -> Result<(Vec<Value>, bool)> {
        let mut statement = self
            .tx
            .prepare("SELECT entry FROM log WHERE task = ?1 ORDER BY n DESC LIMIT ?2")?;
        let ask_for = i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1);
        let rows = statement.query_map([id, ask_for], |row| row.get::<_, String>(0))?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(decode(&row?)?);
        }
        let more = entries.len() > limit;
        entries.truncate(limit);
        entries.reverse();
        Ok((entries, more))
    }

    pub fn done_since(&self, from: Timestamp) -> Result<Vec<(i64, Timestamp)>> {
        let mut statement = self.tx.prepare(
            "SELECT task, json_extract(entry, '$.event') = 'done', json_extract(entry, '$.at')
             FROM log WHERE json_extract(entry, '$.event') IN ('done', 'reopen')
             ORDER BY n DESC",
        )?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        let (mut found, mut reopened) = (Vec::new(), HashSet::new());
        for row in rows {
            let (task, is_done, at): (i64, bool, String) = row?;
            if !is_done {
                reopened.insert(task);
            } else if !reopened.contains(&task) {
                let wrong = |_| TaskError::Storage("unreadable record".into());
                found.push((task, at.parse().map_err(wrong)?));
            }
        }
        found.retain(|(_, at)| *at >= from);
        found.reverse();
        Ok(found)
    }

    pub fn changed_within(&self, from: Timestamp, to: Timestamp) -> Result<Vec<i64>> {
        let mut statement = self
            .tx
            .prepare("SELECT task, json_extract(entry, '$.at') FROM log ORDER BY n")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut found = Vec::new();
        for row in rows {
            let (task, at): (i64, String) = row?;
            let wrong = |_| TaskError::Storage("unreadable record".into());
            let at: Timestamp = at.parse().map_err(wrong)?;
            if from <= at && at < to && !found.contains(&task) {
                found.push(task);
            }
        }
        Ok(found)
    }

    /// The answer an earlier request got under this key. `requests` are the ways
    /// this one can have been written down.
    pub fn receipt(&self, key: &str, requests: &[String], now: Timestamp) -> Result<Option<Value>> {
        self.tx.execute(
            "DELETE FROM receipts WHERE created < ?1",
            [now.as_second() - RECEIPTS_KEPT.as_secs()],
        )?;
        let found: Option<(String, String)> = self
            .tx
            .query_row(
                "SELECT request, answer FROM receipts WHERE key = ?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match found {
            None => Ok(None),
            Some((earlier, answer)) if requests.contains(&earlier) => Ok(Some(decode(&answer)?)),
            Some(_) => Err(TaskError::KeyReused),
        }
    }

    /// Whether there is an answer under this key, to whichever request.
    pub fn has_receipt(&self, key: &str, now: Timestamp) -> Result<bool> {
        let kept = "SELECT EXISTS (SELECT 1 FROM receipts WHERE key = ?1 AND created >= ?2)";
        let since = now.as_second() - RECEIPTS_KEPT.as_secs();
        Ok(self
            .tx
            .query_row(kept, params![key, since], |row| row.get(0))?)
    }

    pub fn keep_receipt(
        &self,
        key: &str,
        request: &str,
        answer: &Value,
        now: Timestamp,
    ) -> Result<()> {
        self.tx.execute(
            "INSERT INTO receipts (key, request, answer, created) VALUES (?1, ?2, ?3, ?4)",
            params![key, request, encode(answer)?, now.as_second()],
        )?;
        Ok(())
    }
}
