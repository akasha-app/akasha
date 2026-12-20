//! Finds and removes for good what was recorded and must not be kept, from
//! everything the `akasha` command itself holds.

use crate::crew::Crew;
use crate::error::{Error, Result};
use crate::inbox::Inbox;
use crate::journal::Journal;
use crate::places::Places;
use crate::records::Records;
use crate::tasks::Tasks;
use serde_json::{Value, json};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// How long an agent may take to leave.
const PATIENCE: Duration = Duration::from_secs(20);

/// The login of the agent. Nobody's text is in them, and without them the
/// agent is signed out.
const LOGINS: [&str; 2] = [".credentials.json", "auth.json"];

/// Programs the agents fetched for themselves, which hold no word of anybody.
const PLUGINS: &str = "plugins";

pub fn erase(places: &Places, request: &Value) -> Result<Value> {
    let known = |map: &serde_json::Map<String, Value>| map.len() == 1;
    if !request.as_object().is_some_and(known) {
        return Err(wrong());
    }
    if let Some(text) = request["find"].as_str().filter(|text| !text.is_empty()) {
        return find(places, text);
    }
    let ids = request["ids"].as_array().filter(|ids| !ids.is_empty());
    let ids: Option<Vec<&str>> = ids.and_then(|ids| ids.iter().map(Value::as_str).collect());
    remove(places, &ids.ok_or_else(wrong)?)
}

fn wrong() -> Error {
    Error::Malformed("erase takes either find with a text or ids".into())
}

/// Names what holds the text, and does not repeat it.
fn find(places: &Places, text: &str) -> Result<Value> {
    let inbox = Inbox::open(&places.inbox())?;
    let mut ids = Vec::new();
    for n in inbox.find(text)? {
        ids.push(format!("inbox:{n}"));
    }
    for task in Tasks::open(&places.tasks())?.find(text)? {
        ids.push(format!("task:{task}"));
    }
    for errand in Crew::open(places)?.find(text)? {
        ids.push(format!("errand:{errand}"));
    }
    for run in Journal::open(places)?.find(text)? {
        ids.push(format!("run:{run}"));
    }
    let escaped = Value::from(text).to_string();
    let forms = [text, escaped.trim_matches('"')];
    for path in files(places)? {
        if holds(&path, &forms) {
            let name = path
                .strip_prefix(places.local())
                .ok()
                .and_then(Path::to_str);
            ids.extend(name.map(|name| format!("file:{name}")));
        }
    }
    let items: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
    let mut answer = json!({ "items": items });
    // Senses would find the text there again.
    let sources = inbox.sources_with(text)?;
    if !sources.is_empty() {
        answer["still_in"] = sources.into();
    }
    Ok(answer)
}

fn remove(places: &Places, ids: &[&str]) -> Result<Value> {
    let records = Records::open(places)?;
    let in_use = |id: &&str| id.starts_with("run:") || id.starts_with("file:");
    if ids.iter().any(in_use) {
        // A run would write again what is removed under it.
        let runs = records.open_ended()?;
        if runs.iter().any(|run| run.process.is_some_and(|p| p.runs())) {
            return Err(Error::Busy);
        }
        send_away(&records)?;
    }
    let inbox = Inbox::open(&places.inbox())?;
    let journal = Journal::open(places)?;
    let crew = Crew::open(places)?;
    let mut tasks = Tasks::open(&places.tasks())?;
    let (mut erased, mut unknown) = (Vec::new(), Vec::new());
    for &id in ids {
        let (kind, name) = id.split_once(':').unwrap_or(("", id));
        let number = name.parse::<i64>().ok();
        let found = match (kind, number) {
            ("inbox", Some(n)) => inbox.erase(n)?,
            ("task", Some(task)) => tasks.erase(task)?,
            ("errand", Some(errand)) => crew.erase(errand)?,
            ("run", Some(run)) => journal.erase(run)?,
            ("file", _) => remove_file(places, &records, name)?,
            _ => false,
        };
        if found { &mut erased } else { &mut unknown }.push(id);
    }
    inbox.flush()?;
    Ok(json!({ "erased": erased, "unknown": unknown }))
}

/// Has the agents leave that only stay for the next message.
fn send_away(records: &Records) -> Result<()> {
    let staying = records.standing_by()?;
    for one in &staying {
        records.leave(one.run)?;
    }
    let patience = Instant::now() + PATIENCE;
    while staying.iter().any(|one| one.process.runs()) {
        if Instant::now() > patience {
            return Err(Error::Busy);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// What the agent keeps and what it worked on.
fn folders(places: &Places) -> [PathBuf; 2] {
    [places.agents(), places.work()]
}

fn files(places: &Places) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut open = folders(places).to_vec();
    while let Some(dir) = open.pop() {
        // It may have gone, and a run may have left one it cannot read.
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                if entry.file_name() != PLUGINS {
                    open.push(entry.path());
                }
            } else if kind.is_file() && !LOGINS.iter().any(|login| entry.file_name() == *login) {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    Ok(found)
}

fn holds(path: &Path, forms: &[&str]) -> bool {
    std::fs::read(path).is_ok_and(|held| {
        let mut forms = forms.iter().map(|form| form.as_bytes());
        forms.any(|form| held.windows(form.len()).any(|window| window == form))
    })
}

fn remove_file(places: &Places, records: &Records, name: &str) -> Result<bool> {
    let name = Path::new(name);
    let plain = name
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let path = places.local().join(name);
    // The whole list is asked, so that no link on the way leads elsewhere.
    if !plain || !files(places)?.contains(&path) {
        return Ok(false);
    }
    std::fs::remove_file(&path)?;
    if let Some(session) = path.file_stem().and_then(|stem| stem.to_str()) {
        records.forget_session(session)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::Kind;
    use crate::tasks::Moment;

    const SECRET: &str = "9999 \"pine\"";

    fn filled() -> (tempfile::TempDir, Places) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let sessions = places.agents().join("claude/projects/x");
        std::fs::create_dir_all(&sessions).unwrap();
        let line = json!({ "text": format!("the code is {SECRET}") }).to_string();
        std::fs::write(sessions.join("s-1.jsonl"), line).unwrap();
        std::fs::write(places.agents().join("claude/auth.json"), SECRET).unwrap();
        let plugins = places.agents().join("codex/plugins");
        std::fs::create_dir_all(&plugins).unwrap();
        std::fs::write(plugins.join("guide.md"), SECRET).unwrap();
        let journal = Journal::open(&places).unwrap();
        journal
            .add(4, Kind::Message, &json!({ "text": SECRET }))
            .unwrap();
        journal
            .add(5, Kind::Message, &json!({ "text": "x" }))
            .unwrap();
        let add = json!({ "title": "Call the florist", "why": SECRET, "next": "Call", "key": "k" });
        let Value::Object(add) = add else {
            unreachable!()
        };
        let done = json!({ "task": "2@1", "report": SECRET, "key": "r" });
        let order = json!({ "add": { "task": 1, "text": SECRET } });
        let order = serde_json::from_value(order).unwrap();
        let crew = Crew::open(&places).unwrap();
        crew.take(4, false, &[order], jiff::Timestamp::UNIX_EPOCH)
            .unwrap();
        let mut tasks = Tasks::open(&places.tasks()).unwrap();
        tasks.handle("add", add, Moment::current).unwrap();
        for (op, request) in [
            ("add", json!({ "title": "Dust", "brief": true })),
            ("done", done),
        ] {
            let request = request.as_object().unwrap().clone();
            tasks.handle(op, request, Moment::current).unwrap();
        }
        (dir, places)
    }

    fn ids(answer: &Value) -> Vec<&str> {
        let items = answer["items"].as_array().unwrap().iter();
        items.map(|item| item["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn what_was_found_is_gone_everywhere_once_it_is_erased() {
        let (_dir, places) = filled();
        let found = erase(&places, &json!({ "find": SECRET })).unwrap();
        let expected = [
            "task:1",
            "task:2",
            "errand:1",
            "run:4",
            "file:agent/claude/projects/x/s-1.jsonl",
        ];
        assert_eq!(ids(&found), expected);
        assert!(!found.to_string().contains("9999"));

        let gone = erase(&places, &json!({ "ids": expected })).unwrap();
        assert_eq!(gone, json!({ "erased": expected, "unknown": [] }));
        let again = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert_eq!(again, json!({ "items": [] }));
        for file in [
            "data/crew.sqlite3",
            "data/crew.sqlite3-wal",
            "data/journal.sqlite3",
            "data/journal.sqlite3-wal",
            "data/task/task.sqlite3",
        ] {
            let held = std::fs::read(places.root().join(file)).unwrap_or_default();
            assert!(!held.windows(4).any(|window| window == b"9999"), "{file}");
        }
    }

    #[test]
    fn only_what_an_agent_left_is_removed_as_a_file() {
        let (_dir, places) = filled();
        std::fs::write(places.config(), "").unwrap();
        let link = places.agents().join("link");
        std::os::unix::fs::symlink(places.config(), &link).unwrap();
        let wrong = [
            "file:../config.toml",
            "file:agent/../../config.toml",
            "file:agent/link",
            "file:agent/claude/auth.json",
            "inbox:1",
            "other",
        ];
        let answer = erase(&places, &json!({ "ids": wrong })).unwrap();
        assert_eq!(answer, json!({ "erased": [], "unknown": wrong }));
        assert!(places.config().exists() && link.exists());
    }

    #[test]
    fn a_request_names_one_of_the_two() {
        let (_dir, places) = filled();
        for wrong in [
            json!({}),
            json!({ "find": "" }),
            json!({ "ids": [] }),
            json!({ "find": "x", "ids": ["run:4"] }),
            json!([]),
        ] {
            assert!(
                matches!(erase(&places, &wrong), Err(Error::Malformed(_))),
                "{wrong}"
            );
        }
    }
}
