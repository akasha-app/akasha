//! Who may open the page: one-time codes, passkeys and the sessions they
//! begin. Of codes and sessions only a digest is kept.

use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::time::Duration;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS codes(digest TEXT PRIMARY KEY,expires INTEGER NOT NULL,wrong INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS sessions(digest TEXT PRIMARY KEY,used INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS passkeys(id TEXT PRIMARY KEY,host TEXT NOT NULL,key TEXT NOT NULL,counter INTEGER NOT NULL,created INTEGER NOT NULL);
";

/// How long a code opens the page.
pub const CODE: i64 = 10 * 60;
/// How many wrong codes may be tried before the right one is void.
const TRIES: i64 = 10;
/// How long a session lasts that nobody uses.
pub const SESSION: i64 = 30 * 24 * 3600;
/// How exactly the last use of a session is noted.
const NOTED: i64 = 3600;

/// Letters and digits nobody takes for each other.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

pub struct Passkey {
    pub id: String,
    /// The address it belongs to.
    pub host: String,
    pub key: Vec<u8>,
    pub counter: u32,
    pub created: Timestamp,
}

pub struct Doors(Connection);

impl Doors {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.web())?;
        connection.busy_timeout(Duration::from_secs(20))?;
        create_schema(&connection, SCHEMA)?;
        Ok(Self(connection))
    }

    /// A code that opens the page once. An earlier one is void.
    pub fn new_code(&self, now: Timestamp) -> Result<String> {
        let code: String = random::<10>()
            .iter()
            .map(|byte| char::from(LETTERS[usize::from(byte % 32)]))
            .collect();
        self.0.execute("DELETE FROM codes", [])?;
        self.0.execute(
            "INSERT INTO codes(digest,expires) VALUES(?,?)",
            params![digest(&code), now.as_second() + CODE],
        )?;
        Ok(format!("{}-{}", &code[..5], &code[5..]))
    }

    /// Takes a code and begins a session.
    pub fn enter(&self, code: &str, now: Timestamp) -> Result<Option<String>> {
        let plain = |c: &char| c.is_ascii_alphanumeric();
        let code: String = code.to_ascii_uppercase().chars().filter(plain).collect();
        let sql = "DELETE FROM codes WHERE digest=? AND expires>?";
        let taken = self
            .0
            .execute(sql, params![digest(&code), now.as_second()])?;
        if taken == 0 {
            self.0.execute("UPDATE codes SET wrong=wrong+1", [])?;
            self.0
                .execute("DELETE FROM codes WHERE wrong>=?", [TRIES])?;
            return Ok(None);
        }
        self.begin(now).map(Some)
    }

    pub fn begin(&self, now: Timestamp) -> Result<String> {
        let token = hex(&random::<32>());
        self.0.execute(
            "DELETE FROM sessions WHERE used<?",
            [now.as_second() - SESSION],
        )?;
        self.0.execute(
            "INSERT INTO sessions(digest,used) VALUES(?,?)",
            params![digest(&token), now.as_second()],
        )?;
        Ok(token)
    }

    pub fn lasts(&self, token: &str, now: Timestamp) -> Result<bool> {
        let digest = digest(token);
        let sql = "SELECT used FROM sessions WHERE digest=?";
        let used: Option<i64> = self
            .0
            .query_row(sql, [&digest], |row| row.get(0))
            .optional()?;
        let age = used.map(|used| now.as_second() - used);
        if age.is_some_and(|age| age > NOTED) {
            let sql = "UPDATE sessions SET used=? WHERE digest=?";
            self.0.execute(sql, params![now.as_second(), digest])?;
        }
        Ok(age.is_some_and(|age| age <= SESSION))
    }

    pub fn leave(&self, token: &str) -> Result<()> {
        self.0
            .execute("DELETE FROM sessions WHERE digest=?", [digest(token)])?;
        Ok(())
    }

    /// Ends every session, such as that of a lost phone.
    pub fn leave_all(&self) -> Result<()> {
        self.0.execute("DELETE FROM sessions", [])?;
        Ok(())
    }

    pub fn passkeys(&self) -> Result<Vec<Passkey>> {
        let sql = "SELECT id,host,key,counter,created FROM passkeys ORDER BY created";
        let mut statement = self.0.prepare(sql)?;
        let rows = statement.query_map([], |row| {
            Ok(Passkey {
                id: row.get(0)?,
                host: row.get(1)?,
                key: unhex(&row.get::<_, String>(2)?).unwrap_or_default(),
                counter: row.get(3)?,
                created: Timestamp::from_second(row.get(4)?).unwrap_or(Timestamp::UNIX_EPOCH),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn keep_passkey(&self, passkey: &Passkey) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO passkeys(id,host,key,counter,created) VALUES(?,?,?,?,?)",
            params![
                passkey.id,
                passkey.host,
                hex(&passkey.key),
                passkey.counter,
                passkey.created.as_second()
            ],
        )?;
        Ok(())
    }

    /// Keeps the first passkey, and none where there is one already.
    pub fn keep_first_passkey(&self, passkey: &Passkey) -> Result<bool> {
        let kept = self.0.execute(
            "INSERT INTO passkeys(id,host,key,counter,created)
             SELECT ?,?,?,?,? WHERE NOT EXISTS(SELECT 1 FROM passkeys)",
            params![
                passkey.id,
                passkey.host,
                hex(&passkey.key),
                passkey.counter,
                passkey.created.as_second()
            ],
        )?;
        Ok(kept > 0)
    }

    pub fn remove_passkey(&self, id: &str) -> Result<()> {
        self.0.execute("DELETE FROM passkeys WHERE id=?", [id])?;
        Ok(())
    }
}

/// What a form has to carry to prove that it came from the session's page.
pub fn proof(token: &str) -> String {
    digest(&format!("form {token}"))
}

pub fn digest(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has randomness");
    bytes
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let pairs = bytes.chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doors() -> (tempfile::TempDir, Doors) {
        let dir = tempfile::tempdir().unwrap();
        let doors = Doors::open(&Places::at(dir.path()).unwrap()).unwrap();
        (dir, doors)
    }

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    #[test]
    fn a_code_opens_once_and_for_a_while() {
        let (_dir, doors) = doors();
        let code = doors.new_code(at(0)).unwrap();
        assert!(doors.enter(&code, at(CODE)).unwrap().is_none());
        let typed = code.to_lowercase().replace('-', " ");
        assert!(doors.enter(&typed, at(CODE - 1)).unwrap().is_some());
        assert!(doors.enter(&code, at(1)).unwrap().is_none());

        let earlier = doors.new_code(at(0)).unwrap();
        doors.new_code(at(0)).unwrap();
        assert!(doors.enter(&earlier, at(1)).unwrap().is_none());
    }

    #[test]
    fn a_code_cannot_be_guessed_for_long() {
        let (_dir, doors) = doors();
        let code = doors.new_code(at(0)).unwrap();
        for _ in 0..TRIES {
            assert!(doors.enter("AAAAA-AAAAA", at(1)).unwrap().is_none());
        }
        assert!(doors.enter(&code, at(1)).unwrap().is_none());
    }

    #[test]
    fn a_session_lasts_while_it_is_used() {
        let (_dir, doors) = doors();
        let token = doors.begin(at(0)).unwrap();
        assert!(doors.lasts(&token, at(SESSION)).unwrap());
        assert!(doors.lasts(&token, at(2 * SESSION)).unwrap());
        assert!(!doors.lasts(&token, at(3 * SESSION + 1)).unwrap());
        assert!(!doors.lasts("other", at(0)).unwrap());
        let (one, other) = (doors.begin(at(0)).unwrap(), doors.begin(at(0)).unwrap());
        doors.leave(&one).unwrap();
        assert!(!doors.lasts(&one, at(0)).unwrap() && doors.lasts(&other, at(0)).unwrap());
        doors.leave_all().unwrap();
        assert!(!doors.lasts(&other, at(0)).unwrap());
    }
}
