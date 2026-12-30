//! Takes over what Gate kept of the person's limits before they were
//! Akasha's. The originals stay as they are.

use super::{Pins, read, replace, rules};
use crate::error::{self, Error};
use crate::places::Places;
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction};
use serde::Deserialize;
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS carried(done INTEGER PRIMARY KEY CHECK(done=1));
";

const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub(super) struct Before {
    folder: PathBuf,
    files: [(PathBuf, PathBuf); 2],
}

/// Why it is not here yet, for the person. Nothing in it is theirs.
type Trouble = &'static str;

const UNREADABLE: Trouble = "what Gate kept of them cannot be read";
const FAILED: Trouble = "what Gate kept of them cannot be copied";
const DIFFER: Trouble = "there is a rules.toml or policy.md beside another one in the folder gate; \
    put everything into the first and remove the one in gate";

const NAMELESS: Trouble = "nobody knows any more what the names in the rules in the folder gate stood \
    for; check the rules.toml beside that folder and remove the one in gate";

/// A name as a Gate without rules of its own wrote it down.
#[derive(Deserialize)]
struct Name {
    connection: String,
    name: String,
    id: String,
}

impl Before {
    pub fn new(places: &Places) -> Self {
        let folder = places.component("gate");
        let files = [
            (folder.join("rules.toml"), places.rules()),
            (folder.join("policy.md"), places.policy()),
        ];
        Self { folder, files }
    }

    /// Keeps a Gate from starting. One that runs still goes by its own files,
    /// and what the person changes there would be left behind.
    pub fn alone(&self) -> error::Result<Option<File>> {
        let lock = match File::open(self.folder.join("local").join("lock")) {
            Ok(lock) => lock,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(TryLockError::WouldBlock) => Err(Error::Component {
                command: "Gate".into(),
                code: "already_running".into(),
            }),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    /// Takes everything over, once. Done again after it stopped halfway, it
    /// goes on: what counts is the mark, and that is set last.
    pub fn carry(&self, tx: &Transaction) -> Result<(), Trouble> {
        if is_done(tx).map_err(|_| FAILED)? {
            return Ok(());
        }
        if is_there(&self.folder)? {
            for (from, to) in &self.files {
                copy(from, to)?;
            }
            for ((connection, name), id) in self.pins()? {
                let sql = "INSERT OR REPLACE INTO pins(connection,name,id) VALUES(?,?,?)";
                tx.execute(sql, [connection, name, id])
                    .map_err(|_| FAILED)?;
            }
        }
        tx.execute("INSERT INTO carried VALUES(1)", [])
            .map_err(|_| FAILED)?;
        Ok(())
    }

    /// What the names in the rules stood for. Looked up anew, one could mean
    /// another place by now, and a rule would forbid that instead.
    fn pins(&self) -> Result<Pins, Trouble> {
        let written = self.folder.join("rules-names.json");
        // The table can still be there beside it, and is older then.
        if is_there(&written)? {
            return names(&written).ok_or(UNREADABLE);
        }
        match self.table()? {
            Some(pins) => Ok(pins),
            None if self.has_rules()? => Err(NAMELESS),
            None => Ok(Pins::new()),
        }
    }

    fn has_rules(&self) -> Result<bool, Trouble> {
        let (rules, _) = &self.files[0];
        let text = read(rules).map_err(|_| UNREADABLE)?;
        // What is not understood may hold some.
        Ok(rules::parse(&text).map_or(true, |rules| !rules.is_empty()))
    }

    /// The names an earlier Gate kept in its database, or nothing where they
    /// cannot be had from it.
    fn table(&self) -> Result<Option<Pins>, Trouble> {
        let path = self.folder.join("data").join("gate.sqlite3");
        if !is_there(&path)? {
            return Ok(None);
        }
        let found = || -> rusqlite::Result<Pins> {
            let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
            let database = Connection::open_with_flags(&path, flags)?;
            database.busy_timeout(PATIENCE)?;
            let mut statement = database.prepare("SELECT connection,name,target FROM pins")?;
            let rows =
                statement.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
            rows.collect()
        };
        Ok(found().ok())
    }
}

/// The names in the file, or nothing where it is not whole.
fn names(path: &Path) -> Option<Pins> {
    let all: Vec<Name> = serde_json::from_str(&read(path).ok()?).ok()?;
    let mut found = Pins::new();
    for one in all {
        if one.id.is_empty() {
            return None;
        }
        let before = found.insert((one.connection, one.name), one.id.clone());
        if before.is_some_and(|before| before != one.id) {
            return None;
        }
    }
    Some(found)
}

pub(super) fn is_done(connection: &Connection) -> rusqlite::Result<bool> {
    let done: Option<i64> = connection
        .query_row("SELECT done FROM carried", [], |row| row.get(0))
        .optional()?;
    Ok(done.is_some())
}

/// Copies a file unless there is none.
fn copy(from: &Path, to: &Path) -> Result<(), Trouble> {
    if !is_there(from)? {
        return Ok(());
    }
    let text = read(from).map_err(|_| UNREADABLE)?;
    match is_there(to)? {
        false => replace(to, &text).map_err(|_| FAILED),
        // Left by a copy that stopped after it.
        true if read(to).is_ok_and(|there| there == text) => Ok(()),
        true => Err(DIFFER),
    }
}

/// Whether something has this name, also a link that leads nowhere.
fn is_there(path: &Path) -> Result<bool, Trouble> {
    match path.symlink_metadata() {
        Ok(_) => match path.metadata() {
            Ok(_) => Ok(true),
            Err(_) => Err(UNREADABLE),
        },
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(_) => Err(UNREADABLE),
    }
}
