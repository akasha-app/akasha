//! Who may open the page: one-time codes, passkeys and the sessions they
//! begin. Of codes and sessions only a digest is kept.

use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use jiff::Timestamp;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::time::Duration;

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS codes(digest TEXT PRIMARY KEY,expires INTEGER NOT NULL,wrong INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS invites(digest TEXT PRIMARY KEY,expires INTEGER NOT NULL,wrong INTEGER NOT NULL DEFAULT 0,session TEXT);
CREATE TABLE IF NOT EXISTS sessions(digest TEXT PRIMARY KEY,used INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS held(session TEXT PRIMARY KEY,at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS forgotten(n INTEGER PRIMARY KEY AUTOINCREMENT,at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS passkeys(id TEXT PRIMARY KEY,host TEXT NOT NULL,key TEXT NOT NULL,counter INTEGER NOT NULL,created INTEGER NOT NULL);
";

/// How long a code opens the page.
pub const CODE: i64 = 10 * 60;
/// How many wrong codes may be tried before the right one is void.
const TRIES: i64 = 10;
/// How long a session lasts that nobody uses.
pub const SESSION: i64 = 30 * 24 * 3600;
/// How long the answer of a passkey holds in the login it was given in.
pub const HOLDS: i64 = 10 * 60;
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

/// What lets a new passkey in.
pub enum By<'a> {
    /// The login alone, where there is none yet.
    First,
    /// The answer of the one with this id.
    Passkey(&'a str),
    /// The code this session gave.
    Invite,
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
        self.issue("codes", now)
    }

    /// A code that is good for one passkey more, at any address, and that opens
    /// the page there as well. An earlier one is void.
    /// Nothing where the passkey that answered, or the login, ended meanwhile.
    pub fn invite(&self, by: &str, token: &str, now: Timestamp) -> Result<Option<String>> {
        let tx = self.step()?;
        if !self.knows(by)? || !self.lasts(token, now)? {
            return Ok(None);
        }
        let code = self.issue("invites", now)?;
        tx.commit()?;
        Ok(Some(code))
    }

    /// What is looked at and written as one, whatever else ends meanwhile.
    fn step(&self) -> Result<Transaction<'_>> {
        let how = TransactionBehavior::Immediate;
        Ok(Transaction::new_unchecked(&self.0, how)?)
    }

    fn knows(&self, passkey: &str) -> Result<bool> {
        Ok(self.passkeys()?.iter().any(|key| key.id == passkey))
    }

    /// Has the answer this passkey just gave hold for a while in this login.
    /// False where the passkey, or the login, ended meanwhile.
    pub fn hold(&self, by: &str, token: &str, now: Timestamp) -> Result<bool> {
        let tx = self.step()?;
        if !self.knows(by)? || !self.lasts(token, now)? {
            return Ok(false);
        }
        let over = now.as_second() - HOLDS;
        tx.execute("DELETE FROM held WHERE at<=?", [over])?;
        tx.execute(
            "INSERT OR REPLACE INTO held(session,at) VALUES(?,?)",
            params![digest(token), now.as_second()],
        )?;
        tx.commit()?;
        Ok(true)
    }

    /// Whether one still holds. Relying on it makes it last no longer.
    pub fn holds(&self, token: &str, now: Timestamp) -> Result<bool> {
        let sql = "SELECT at FROM held WHERE session=?";
        let at: Option<i64> = self
            .0
            .query_row(sql, [digest(token)], |row| row.get(0))
            .optional()?;
        let age = at.map(|at| now.as_second() - at);
        Ok(age.is_some_and(|age| (0..HOLDS).contains(&age)))
    }

    /// Removes every passkey and ends every login. Returns the code for the
    /// first passkey anew.
    pub fn forget_passkeys(&self, now: Timestamp) -> Result<String> {
        let tx = self.step()?;
        for table in ["passkeys", "sessions", "invites", "held"] {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
        }
        tx.execute("INSERT INTO forgotten(at) VALUES(?)", [now.as_second()])?;
        let code = self.new_code(now)?;
        tx.commit()?;
        Ok(code)
    }

    /// When that happened, as far as the person did not read of it, with what
    /// names each.
    pub fn forgotten(&self) -> Result<Vec<(i64, Timestamp)>> {
        let sql = "SELECT n,at FROM forgotten ORDER BY n";
        let mut statement = self.0.prepare(sql)?;
        let rows = statement.query_map([], |row| {
            let at = Timestamp::from_second(row.get(1)?);
            Ok((row.get(0)?, at.unwrap_or(Timestamp::UNIX_EPOCH)))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The person read of it up to this one.
    pub fn read_forgotten(&self, n: i64) -> Result<()> {
        self.0.execute("DELETE FROM forgotten WHERE n<=?", [n])?;
        Ok(())
    }

    fn issue(&self, table: &str, now: Timestamp) -> Result<String> {
        let code: String = random::<10>()
            .iter()
            .map(|byte| char::from(LETTERS[usize::from(byte % 32)]))
            .collect();
        self.0.execute(&format!("DELETE FROM {table}"), [])?;
        self.0.execute(
            &format!("INSERT INTO {table}(digest,expires) VALUES(?,?)"),
            params![digest(&code), now.as_second() + CODE],
        )?;
        Ok(format!("{}-{}", &code[..5], &code[5..]))
    }

    /// Takes a code and begins a session.
    pub fn enter(&self, code: &str, now: Timestamp) -> Result<Option<String>> {
        let tx = self.step()?;
        let token = self.begin(now)?;
        let sql = "DELETE FROM codes WHERE digest=? AND expires>?";
        let of_code = params![digest(&plain(code)), now.as_second()];
        let is_let_in = self.0.execute(sql, of_code)? > 0 || {
            self.miss("codes")?;
            self.claim(code, &token, now)?
        };
        if !is_let_in {
            self.leave(&token)?;
        }
        tx.commit()?;
        Ok(is_let_in.then_some(token))
    }

    /// Begins a session for the passkey that answered, if it is still there.
    pub fn begin_by(&self, passkey: &str, now: Timestamp) -> Result<Option<String>> {
        let tx = self.step()?;
        if !self.knows(passkey)? {
            return Ok(None);
        }
        let token = self.begin(now)?;
        tx.commit()?;
        Ok(Some(token))
    }

    /// Gives this session, and no other, the passkey the code is good for.
    pub fn claim(&self, code: &str, token: &str, now: Timestamp) -> Result<bool> {
        let sql = "UPDATE invites SET session=? WHERE digest=? AND expires>? AND session IS NULL";
        let of_code = params![digest(token), digest(&plain(code)), now.as_second()];
        if self.0.execute(sql, of_code)? > 0 {
            return Ok(true);
        }
        self.miss("invites")?;
        Ok(false)
    }

    fn miss(&self, table: &str) -> Result<()> {
        self.0
            .execute(&format!("UPDATE {table} SET wrong=wrong+1"), [])?;
        self.0
            .execute(&format!("DELETE FROM {table} WHERE wrong>=?"), [TRIES])?;
        Ok(())
    }

    /// Whether this session may register one passkey more.
    pub fn is_invited(&self, token: &str, now: Timestamp) -> Result<bool> {
        let sql = "SELECT count(*) FROM invites WHERE session=? AND expires>?";
        let of_session = params![digest(token), now.as_second()];
        let found: i64 = self.0.query_row(sql, of_session, |row| row.get(0))?;
        Ok(found > 0)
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
        let digest = digest(token);
        self.0
            .execute("DELETE FROM sessions WHERE digest=?", [&digest])?;
        self.0
            .execute("DELETE FROM held WHERE session=?", [&digest])?;
        Ok(())
    }

    /// Ends every session, such as that of a lost phone.
    pub fn leave_all(&self) -> Result<()> {
        for table in ["sessions", "invites", "held"] {
            self.0.execute(&format!("DELETE FROM {table}"), [])?;
        }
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

    /// Keeps a new passkey, if what lets it in still does. All of it is one
    /// step: the login or the passkey may be ended meanwhile.
    pub fn register(&self, new: &Passkey, by: By, token: &str, now: Timestamp) -> Result<bool> {
        let tx = self.step()?;
        let is_let_in = match by {
            By::First => self.passkeys()?.is_empty(),
            By::Passkey(id) => self.knows(id)?,
            By::Invite => {
                let sql = "DELETE FROM invites WHERE session=? AND expires>?";
                tx.execute(sql, params![digest(token), now.as_second()])? > 0
            }
        };
        if !is_let_in || !self.lasts(token, now)? {
            return Ok(false);
        }
        let kept = tx.execute(
            "INSERT OR IGNORE INTO passkeys(id,host,key,counter,created) VALUES(?,?,?,?,?)",
            params![
                new.id,
                new.host,
                hex(&new.key),
                new.counter,
                new.created.as_second()
            ],
        )?;
        tx.commit()?;
        Ok(kept > 0)
    }

    /// Notes how often a passkey answered. False where it was removed.
    pub fn note_counter(&self, id: &str, counter: u32) -> Result<bool> {
        let sql = "UPDATE passkeys SET counter=? WHERE id=?";
        Ok(self.0.execute(sql, params![counter, id])? > 0)
    }

    /// What it may just have let in, and what it answered, ends with it.
    pub fn remove_passkey(&self, id: &str) -> Result<()> {
        self.0.execute("DELETE FROM passkeys WHERE id=?", [id])?;
        self.0.execute("DELETE FROM invites", [])?;
        self.0.execute("DELETE FROM held", [])?;
        Ok(())
    }
}

/// The code as it was made, however it was typed.
fn plain(code: &str) -> String {
    let code = code.to_ascii_uppercase();
    code.chars().filter(char::is_ascii_alphanumeric).collect()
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

    fn key(id: &str) -> Passkey {
        Passkey {
            id: id.into(),
            host: "localhost".into(),
            key: vec![1],
            counter: 1,
            created: at(0),
        }
    }

    #[test]
    fn a_way_to_one_passkey_is_short_and_ends_with_any_that_is_removed() {
        let (_dir, doors) = doors();
        let token = doors.begin(at(0)).unwrap();
        let register =
            |id: &str, by: By, now: i64| doors.register(&key(id), by, &token, at(now)).unwrap();
        assert!(!register("b", By::Passkey("a"), 0));
        assert!(!register("a", By::First, SESSION + 1), "the login is over");
        assert!(register("a", By::First, 0) && !register("b", By::First, 0));

        let claim = |code: &str, now: i64| doors.claim(code, &token, at(now)).unwrap();
        let code = doors.invite("a", &token, at(0)).unwrap().unwrap();
        assert!(!claim(&code, CODE) && !doors.is_invited(&token, at(0)).unwrap());
        assert!(claim(&code, 1) && !claim(&code, 1));
        assert!(!register("b", By::Invite, CODE), "over");
        assert!(register("b", By::Invite, 2) && !register("c", By::Invite, 2));

        let code = doors.invite("a", &token, at(0)).unwrap().unwrap();
        doors.remove_passkey("b").unwrap();
        assert!(!claim(&code, 1));
        let code = doors.invite("a", &token, at(0)).unwrap().unwrap();
        for _ in 0..TRIES {
            assert!(!claim("AAAAA-AAAAA", 1));
        }
        assert!(!claim(&code, 1));
        let code = doors.invite("a", &token, at(0)).unwrap().unwrap();
        doors.leave_all().unwrap();
        let entered = doors.enter(&code, at(1)).unwrap();
        assert!(entered.is_none());
    }

    #[test]
    fn an_answer_lets_nothing_in_once_its_passkey_or_login_is_gone() {
        let (_dir, doors) = doors();
        let token = doors.begin(at(0)).unwrap();
        doors.register(&key("a"), By::First, &token, at(0)).unwrap();
        doors
            .register(&key("b"), By::Passkey("a"), &token, at(0))
            .unwrap();
        let invite = |by: &str| doors.invite(by, &token, at(0)).unwrap();
        assert!(invite("a").is_some() && doors.begin_by("a", at(0)).unwrap().is_some());
        doors.remove_passkey("a").unwrap();
        assert!(invite("a").is_none() && doors.begin_by("a", at(0)).unwrap().is_none());
        assert!(invite("b").is_some());
        doors.leave_all().unwrap();
        assert!(invite("b").is_none());
    }

    #[test]
    fn a_removed_passkey_is_not_written_anew_by_its_last_answer() {
        let (_dir, doors) = doors();
        let token = doors.begin(at(0)).unwrap();
        doors.register(&key("a"), By::First, &token, at(0)).unwrap();
        assert!(doors.note_counter("a", 5).unwrap());
        assert_eq!(doors.passkeys().unwrap()[0].counter, 5);
        doors.remove_passkey("a").unwrap();
        assert!(!doors.note_counter("a", 6).unwrap());
        assert!(doors.passkeys().unwrap().is_empty());
    }

    #[test]
    fn an_answer_holds_for_a_while_in_the_login_it_was_given_in() {
        let (_dir, doors) = doors();
        let (one, other) = (doors.begin(at(0)).unwrap(), doors.begin(at(0)).unwrap());
        doors.register(&key("a"), By::First, &one, at(0)).unwrap();
        let holds = |token: &str, now: i64| doors.holds(token, at(now)).unwrap();
        assert!(!holds(&one, 0));
        assert!(!doors.hold("b", &one, at(0)).unwrap(), "no such passkey");
        assert!(!doors.hold("a", "none", at(0)).unwrap(), "no such login");
        assert!(doors.hold("a", &one, at(0)).unwrap());
        assert!(holds(&one, 0) && !holds(&other, 0));
        assert!(holds(&one, HOLDS - 1), "however often it was relied on");
        assert!(!holds(&one, HOLDS));
        assert!(!holds(&one, -1), "the clock was set back");

        assert!(doors.hold("a", &one, at(HOLDS)).unwrap());
        assert!(holds(&one, 2 * HOLDS - 1), "it was given anew");
    }

    #[test]
    fn an_answer_ends_with_its_login_and_with_any_passkey_that_is_removed() {
        for end in [
            |doors: &Doors, token: &str| doors.leave(token).unwrap(),
            |doors: &Doors, _: &str| doors.leave_all().unwrap(),
            |doors: &Doors, _: &str| doors.remove_passkey("a").unwrap(),
            |doors: &Doors, _: &str| drop(doors.forget_passkeys(at(1)).unwrap()),
        ] {
            let (_dir, doors) = doors();
            let token = doors.begin(at(0)).unwrap();
            doors.register(&key("a"), By::First, &token, at(0)).unwrap();
            assert!(doors.hold("a", &token, at(0)).unwrap());
            end(&doors, &token);
            assert!(!doors.holds(&token, at(1)).unwrap());
        }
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
