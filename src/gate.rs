//! Akasha's side of Gate. Each request is one line on Gate's entrance for
//! Akasha, and each answer another.

use crate::error::{Error, Result};
use crate::places::Places;
use crate::progress::Line;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Names a run's own entrance to the `akasha-gate` it calls.
pub const SOCKET: &str = "AKASHA_GATE_SOCKET";

/// How long an answer may take that does not wait for anything.
const PATIENCE: Duration = Duration::from_secs(30);
/// What only shows something holds nobody up for longer.
const GLIMPSE: Duration = Duration::from_secs(2);

/// The longest answer that is read.
const LONGEST: u64 = 64 << 20;

#[derive(Clone, Debug)]
pub struct Gate {
    socket: PathBuf,
}

/// What a run needs to reach Gate.
#[derive(Clone, Debug, Deserialize)]
pub struct Entrance {
    pub id: String,
    pub socket: PathBuf,
    pub directory: PathBuf,
}

/// What waits for a verdict, and what for the person.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct Pending {
    pub revision: u64,
    #[serde(default)]
    pub judge: Vec<Value>,
    #[serde(default)]
    pub waiting: Vec<Value>,
}

impl Gate {
    /// Nothing where no Gate was ever set up, which is no failure.
    pub fn there(places: &Places) -> Option<Self> {
        Self::at(&places.component("gate"))
    }

    pub fn at(dir: &Path) -> Option<Self> {
        dir.is_dir().then(|| Self {
            socket: dir.join("local/entrances/akasha.sock"),
        })
    }

    pub fn ask(&self, request: &Value) -> Result<Value> {
        self.ask_within(request, PATIENCE)
    }

    fn ask_within(&self, request: &Value, patience: Duration) -> Result<Value> {
        let failed = |code: &str| Error::Component {
            command: format!("akasha-gate {}", request["op"].as_str().unwrap_or("")),
            code: code.into(),
        };
        let answer = (|| {
            let mut stream = UnixStream::connect(&self.socket)?;
            stream.set_read_timeout(Some(patience))?;
            stream.set_write_timeout(Some(patience.min(PATIENCE)))?;
            stream.write_all(format!("{request}\n").as_bytes())?;
            let mut answer = Vec::new();
            stream.take(LONGEST).read_to_end(&mut answer)?;
            Ok(answer)
        })();
        let answer = answer.map_err(|error: std::io::Error| match error.kind() {
            ErrorKind::NotFound | ErrorKind::ConnectionRefused => failed("not_running"),
            ErrorKind::WouldBlock | ErrorKind::TimedOut => failed("no_answer"),
            _ => failed("io_error"),
        })?;
        // Nothing comes back when Gate stopped in between.
        let answer: Value = serde_json::from_slice(&answer).map_err(|_| failed("not_running"))?;
        match answer["error"]["code"].as_str() {
            Some(code) => Err(failed(code)),
            None => Ok(answer),
        }
    }

    /// What arrived and was not confirmed, or nothing after a while.
    pub fn arrivals(&self, wait: Duration) -> Result<Vec<Value>> {
        let request = json!({ "op": "arrivals", "limit": 100, "wait": wait.as_secs() });
        let mut answer = self.ask_within(&request, wait + PATIENCE)?;
        match answer["arrivals"].take() {
            Value::Array(arrivals) => Ok(arrivals),
            _ => Ok(Vec::new()),
        }
    }

    pub fn confirm(&self, ids: &[&str]) -> Result<()> {
        self.ask(&json!({ "op": "confirm", "ids": ids })).map(drop)
    }

    /// What waits, once it is not what was seen before.
    pub fn pending(&self, seen: Option<u64>, wait: Duration) -> Result<Pending> {
        let mut request = json!({ "op": "pending", "wait": wait.as_secs() });
        if let Some(seen) = seen {
            request["seen"] = seen.into();
        }
        let answer = self.ask_within(&request, wait + PATIENCE)?;
        Ok(serde_json::from_value(answer)?)
    }

    pub fn policy(&self) -> Result<String> {
        let answer = self.ask(&json!({ "op": "policy" }))?;
        Ok(answer["policy"].as_str().unwrap_or_default().into())
    }

    pub fn judge(&self, request: &str, passes: bool, why: &str) -> Result<()> {
        let verdict = if passes { "pass" } else { "ask" };
        let request = json!({ "op": "judge", "request": request, "verdict": verdict, "why": why });
        self.ask(&request).map(drop)
    }

    /// Opens an entrance for a run about a `task` or a `conversation`.
    pub fn open_run(&self, about: &str, name: &str) -> Result<Entrance> {
        let mut answer = self.ask(&json!({ "op": "open-run", about: name }))?;
        Ok(serde_json::from_value(answer["run"].take())?)
    }

    pub fn close_run(&self, run: &str) -> Result<()> {
        self.ask(&json!({ "op": "close-run", "run": run }))
            .map(drop)
    }

    /// Shows in a conversation what is done for it, to everybody who reads it.
    pub fn show(&self, conversation: &str, language: Option<&str>, line: &Line) -> Result<()> {
        let mut request = json!({
            "op": "notify", "notice": "thinking", "conversation": conversation,
            "doing": line.doing,
        });
        let further = [("language", language), ("words", line.words.as_deref())];
        for (name, value) in further {
            if let Some(value) = value {
                request[name] = value.into();
            }
        }
        self.ask_within(&request, GLIMPSE).map(drop)
    }

    /// Says how much waits for the person, and where.
    pub fn tell_waiting(&self, count: usize, link: &str) -> Result<()> {
        let request = json!({ "op": "notify", "notice": "waiting", "count": count, "link": link });
        self.ask(&request).map(drop)
    }

    /// Says one of the things Gate has words for, once for each key.
    pub fn notify(&self, notice: &str, conversation: &str, key: &str) -> Result<()> {
        let request =
            json!({ "op": "notify", "notice": notice, "conversation": conversation, "key": key });
        self.ask(&request).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::os::unix::net::UnixListener;

    fn answering(
        answer: &'static str,
    ) -> (tempfile::TempDir, Gate, std::thread::JoinHandle<String>) {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let entrances = dir.path().join("local/entrances");
        std::fs::create_dir_all(&entrances).unwrap();
        let listener = UnixListener::bind(entrances.join("akasha.sock")).unwrap();
        let heard = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            (&stream).write_all(answer.as_bytes()).unwrap();
            line
        });
        let gate = Gate::at(dir.path()).unwrap();
        (dir, gate, heard)
    }

    #[test]
    fn a_refusal_is_told_by_its_code_alone() {
        let (_dir, gate, _) = answering(r#"{"error":{"code":"stale_version","message":"SECRET"}}"#);
        let error = gate.judge("12@1", true, "fits").unwrap_err().to_string();
        assert_eq!(error, "akasha-gate judge failed (stale_version)");
    }

    #[test]
    fn what_is_shown_goes_to_gate_with_the_language_of_the_person() {
        let (_dir, gate, heard) = answering("{}");
        let line = Line {
            words: Some("納期の決定を探しています".into()),
            ..Line::of("thinking")
        };
        gate.show("studio/D1/1.5", Some("ja"), &line).unwrap();
        let asked: Value = serde_json::from_str(&heard.join().unwrap()).unwrap();
        let expected = json!({
            "op": "notify", "notice": "thinking", "conversation": "studio/D1/1.5",
            "doing": "thinking", "words": "納期の決定を探しています", "language": "ja",
        });
        assert_eq!(asked, expected);
    }

    #[test]
    fn an_entrance_is_opened_for_one_matter() {
        let (_dir, gate, heard) = answering(
            r#"{"run":{"id":"r1","subject":"task:12","socket":"/g/r1/gate.sock","directory":"/g/r1"}}"#,
        );
        let entrance = gate.open_run("task", "12").unwrap();
        assert_eq!(entrance.directory, Path::new("/g/r1"));
        let asked: Value = serde_json::from_str(&heard.join().unwrap()).unwrap();
        assert_eq!(asked, json!({ "op": "open-run", "task": "12" }));
    }

    #[test]
    fn a_gate_that_does_not_run_is_no_absent_gate() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Gate::at(&dir.path().join("none")).is_none());
        let error = Gate::at(dir.path()).unwrap().policy().unwrap_err();
        assert!(error.to_string().contains("not_running"));
    }
}
