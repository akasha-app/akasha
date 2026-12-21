//! What Akasha asks of the commands beside it: their skills, and what Cortex
//! recalls.

use crate::error::{Error, Result};
use crate::folders::Folders;
use crate::places::Places;
use crate::program;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(60);

/// How many memories are recalled for one text.
const RECALLED: u32 = 4;

/// The longest cue. More of a text finds nothing better.
const CUE: usize = 600;

/// What shows that a component works and changes nothing a person keeps.
const QUESTIONS: [(&str, &[&str], &str); 3] = [
    ("akasha", &["task", "list"], "{}"),
    (
        "akasha-cortex",
        &["inspect"],
        r#"{"limit":1,"fields":["id"]}"#,
    ),
    ("akasha-archive", &["status"], "{}"),
];

/// The commands of the components, which the agent may run.
pub const COMPONENTS: [&str; 4] = ["akasha", "akasha-cortex", "akasha-archive", "akasha-gate"];

#[derive(Clone)]
pub struct Components {
    places: Places,
}

impl Components {
    pub fn new(places: &Places) -> Self {
        Self {
            places: places.clone(),
        }
    }

    /// Has each component that is installed write its skills below `dir`.
    pub fn install_skills(&self, dir: &Path, patience: Duration) -> Result<()> {
        let there = dir
            .to_str()
            .ok_or_else(|| Error::configuration("paths must be UTF-8"))?;
        for name in COMPONENTS.into_iter().skip(1) {
            if program::find(Path::new(name)).is_ok() {
                let args = ["install", "skills", there];
                self.ask(name, &args, "", patience.min(PATIENCE))?;
            }
        }
        Ok(())
    }

    /// Has each component make its folders. A run cannot: what is opened to it
    /// has to exist before, and on Linux what it wrote elsewhere would be lost
    /// without an error.
    pub fn make_folders(&self) -> Result<()> {
        for (name, command) in [("cortex", "inspect"), ("archive", "status")] {
            let program = format!("akasha-{name}");
            if program::find(Path::new(&program)).is_ok() && !self.has_folders(name)? {
                self.ask(&program, &[command], r#"{"limit":1}"#, PATIENCE)?;
            }
        }
        Ok(())
    }

    fn has_folders(&self, name: &str) -> Result<bool> {
        let own = self.places.component(name);
        let mut needed = vec![own.join("cache"), Folders::of(&self.places, name)?.data];
        if name == "archive" {
            needed.push(own.join("local"));
        }
        Ok(needed.iter().all(|folder| folder.is_dir()))
    }

    /// What Cortex recalls for the text, the record it comes from before
    /// what it says. Nothing where there is no Cortex.
    pub fn recall(&self, cue: &str) -> Vec<(Option<String>, String)> {
        let cue: String = cue.chars().take(CUE).collect();
        if cue.trim().is_empty() || program::find(Path::new("akasha-cortex")).is_err() {
            return Vec::new();
        }
        let request = json!({ "cue": cue, "limit": RECALLED, "fields": ["text"] });
        // A memory that cannot be recalled is a clue less and no failure.
        let answer = self
            .ask("akasha-cortex", &["recall"], &request.to_string(), PATIENCE)
            .unwrap_or_default();
        let items = answer["items"].as_array();
        let memory = |item: &Value| {
            let record = item["record"].as_str().map(String::from);
            Some((record, item["text"].as_str()?.to_owned()))
        };
        items.into_iter().flatten().filter_map(memory).collect()
    }

    pub(crate) fn ask(
        &self,
        name: &str,
        args: &[&str],
        stdin: &str,
        patience: Duration,
    ) -> Result<Value> {
        let mut command = Command::new(name);
        command.args(args);
        self.answered(command, &format!("{name} {}", args[0]), stdin, patience)
    }

    /// Asks each installed component one question, through the command that
    /// `confined` makes of it.
    pub fn try_each(
        &self,
        confined: impl Fn(&[OsString]) -> Result<Command>,
    ) -> Result<Vec<(&'static str, Result<Value>)>> {
        let mut tried = Vec::new();
        for (name, args, question) in QUESTIONS {
            let Ok(program) = program::find(Path::new(name)) else {
                continue;
            };
            let mut command = vec![program.path.into_os_string()];
            command.extend(args.iter().map(OsString::from));
            let answer = self.answered(confined(&command)?, name, question, PATIENCE);
            tried.push((name, answer));
        }
        Ok(tried)
    }

    fn answered(
        &self,
        mut command: Command,
        name: &str,
        stdin: &str,
        patience: Duration,
    ) -> Result<Value> {
        let failed = |code: &str| Error::Component {
            command: name.into(),
            code: code.into(),
        };
        let child = command
            .env("AKASHA_DIR", self.places.root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| failed("not installed"))?;
        let (status, out) = answer(child, stdin, patience).ok_or_else(|| failed("no answer"))?;
        let answer: Option<Value> = serde_json::from_slice(&out).ok();
        if !status {
            let code = answer
                .as_ref()
                .and_then(|answer| answer["error"]["code"].as_str());
            return Err(failed(code.filter(|code| plain(code)).unwrap_or("failed")));
        }
        answer.ok_or_else(|| failed("unexpected answer"))
    }
}

/// Gives the program its input and waits for its output, but not for ever.
/// Nothing when it did not end in time.
pub(crate) fn answer(mut child: Child, stdin: &str, patience: Duration) -> Option<(bool, Vec<u8>)> {
    let until = Instant::now() + patience;
    let mut to = child.stdin.take().expect("piped");
    let mut from = child.stdout.take().expect("piped");
    let stdin = stdin.to_owned();
    std::thread::spawn(move || {
        // A program that does not read its input ends this.
        let _ = to.write_all(stdin.as_bytes());
    });
    let reading = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = from.read_to_end(&mut out);
        out
    });
    let mut pause = Duration::from_millis(2);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some((status.success(), reading.join().ok()?)),
            Ok(None) if Instant::now() < until => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(100));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Whether the text is a code and cannot carry a message.
fn plain(text: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    (1..=64).contains(&text.len()) && text.bytes().all(allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shell(script: &str) -> Child {
        Command::new("/bin/sh")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    }

    #[test]
    fn a_component_that_only_installed_its_model_has_folders_to_make() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("akasha")).unwrap();
        let components = Components::new(&places);
        let has = |name: &str| components.has_folders(name).unwrap();
        for (name, folders) in [
            ("cortex", &["cache/models", "data"][..]),
            ("archive", &["cache/models", "data", "local"]),
        ] {
            for folder in folders {
                assert!(!has(name), "{name} without {folder}");
                std::fs::create_dir_all(places.component(name).join(folder)).unwrap();
            }
            assert!(has(name));
        }
        std::fs::remove_dir(places.component("cortex").join("data")).unwrap();
        let elsewhere = format!(
            "data = {:?}",
            dir.path().canonicalize().unwrap().join("shared")
        );
        std::fs::create_dir(dir.path().join("shared")).unwrap();
        std::fs::write(places.component("cortex").join("config.toml"), elsewhere).unwrap();
        assert!(has("cortex"));
    }

    #[test]
    fn a_program_is_given_its_input_and_answers() {
        let patience = Duration::from_secs(10);
        let long = "x".repeat(200_000);
        let (well, out) = answer(shell("cat"), &long, patience).unwrap();
        assert!(well && out == long.as_bytes());
        assert!(!answer(shell("exit 3"), "", patience).unwrap().0);
    }

    #[test]
    fn a_program_that_does_not_end_is_ended() {
        let started = Instant::now();
        assert!(answer(shell("exec sleep 60"), "", Duration::from_millis(50)).is_none());
        assert!(started.elapsed() < Duration::from_secs(30));
    }
}
