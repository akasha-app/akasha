//! Finds and removes for good what was recorded and must not be kept, from
//! everything the `akasha` command holds and from the components beside it.

mod elsewhere;

use crate::crew::Crew;
use crate::error::{Error, Result};
use crate::inbox::Inbox;
use crate::journal::Journal;
use crate::places::Places;
use crate::records::Records;
use crate::tasks::Tasks;
use elsewhere::{Elsewhere, Outcome, Unreached};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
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
    erase_with(places, request, &Elsewhere::of(places))
}

fn erase_with(places: &Places, request: &Value, elsewhere: &Elsewhere) -> Result<Value> {
    let known = |map: &serde_json::Map<String, Value>| map.len() == 1;
    if !request.as_object().is_some_and(known) {
        return Err(wrong());
    }
    if let Some(text) = request["find"].as_str().filter(|text| !text.is_empty()) {
        return find(places, text, elsewhere);
    }
    let ids = request["ids"].as_array().filter(|ids| !ids.is_empty());
    let ids: Option<Vec<&str>> = ids.and_then(|ids| ids.iter().map(Value::as_str).collect());
    remove(places, &ids.ok_or_else(wrong)?, elsewhere)
}

fn wrong() -> Error {
    Error::Malformed("erase takes either find with a text or ids".into())
}

/// Names what holds the text, and does not repeat it.
fn find(places: &Places, text: &str, elsewhere: &Elsewhere) -> Result<Value> {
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
            ids.extend(
                name.map(|name| match forms.iter().any(|form| name.contains(form)) {
                    true => format!("file:#{}", hidden(name)),
                    false => format!("file:{name}"),
                }),
            );
        }
    }
    let mut items: Vec<Value> = ids.iter().map(|id| json!({ "id": id })).collect();
    let mut unreached = Unreached::new();
    // Senses would find the text there again.
    let mut sources = inbox.sources_with(text)?;
    elsewhere.find(text, &mut items, &mut sources, &mut unreached);
    let mut answer = json!({ "items": items });
    if !unreached.is_empty() {
        answer["unreached"] = unreached.into();
    }
    if !sources.is_empty() {
        answer["still_in"] = sources.into();
    }
    Ok(answer)
}

fn remove(places: &Places, ids: &[&str], elsewhere: &Elsewhere) -> Result<Value> {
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
            ("cortex" | "archive" | "gate", _) => continue,
            _ => false,
        };
        if found { &mut erased } else { &mut unknown }.push(id);
    }
    inbox.flush()?;
    let mut unreached = Unreached::new();
    let mut still_in = Vec::new();
    for (id, outcome) in elsewhere.erase(ids, &mut still_in, &mut unreached) {
        match outcome {
            Outcome::Erased => erased.push(id),
            Outcome::Unknown => unknown.push(id),
            Outcome::Unreached => {}
        }
    }
    let mut answer = json!({ "erased": erased, "unknown": unknown });
    if !unreached.is_empty() {
        answer["unreached"] = unreached.into();
    }
    if !still_in.is_empty() {
        answer["still_in"] = still_in.into();
    }
    Ok(answer)
}

/// Has the clerks leave, since they remember what they read.
fn send_away(records: &Records) -> Result<()> {
    let staying = records.clerks()?;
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

/// What stands for a file whose name holds the text, so that the name is
/// not repeated.
fn hidden(name: &str) -> String {
    let digest = Sha256::digest(name.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn remove_file(places: &Places, records: &Records, name: &str) -> Result<bool> {
    // The whole list is asked, so that no link on the way leads elsewhere.
    let files = files(places)?;
    let path = match name.strip_prefix('#') {
        Some(digest) => {
            let named = |path: &&PathBuf| {
                let name = path
                    .strip_prefix(places.local())
                    .ok()
                    .and_then(Path::to_str);
                name.is_some_and(|name| hidden(name) == digest)
            };
            match files.iter().find(named) {
                Some(path) => path.clone(),
                None => return Ok(false),
            }
        }
        None => {
            let name = Path::new(name);
            let plain = name
                .components()
                .all(|part| matches!(part, Component::Normal(_)));
            let path = places.local().join(name);
            if !plain || !files.contains(&path) {
                return Ok(false);
            }
            path
        }
    };
    std::fs::remove_file(&path)?;
    if let Some(session) = path.file_stem().and_then(|stem| stem.to_str()) {
        records.forget_session(session)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::Gate;
    use crate::journal::Kind;
    use crate::tasks::Moment;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    const SECRET: &str = "9999 \"pine\"";

    /// Asks none of the components, which on this computer hold real text.
    fn erase(places: &Places, request: &Value) -> Result<Value> {
        erase_with(places, request, &Elsewhere::with(places, None, None, None))
    }

    /// A Cortex that holds the memory `c7`, writes down what it is asked and
    /// answers `failing` with its code.
    fn cortex(dir: &Path, failing: Option<&str>) -> PathBuf {
        let asked = dir.join("asked");
        let failed = failing.map_or(String::new(), |code| {
            format!("echo '{{\"error\":{{\"code\":\"{code}\",\"message\":\"x\"}}}}'; exit 1\n")
        });
        let script = format!(
            r#"#!/bin/sh
[ "$1" = erase ] || exit 2
input=$(cat)
printf "%s\n" "$input" >> '{asked}'
{failed}case "$input" in
  *'"find"'*) echo '{{"version":"a","items":[{{"id":"c7","current":true}}]}}' ;;
  *'["c7"]'*) echo '{{"version":"b"}}' ;;
  *) echo '{{"error":{{"code":"missing_entry","message":"x"}}}}'; exit 1 ;;
esac
"#,
            asked = asked.display()
        );
        let program = dir.join("akasha-cortex");
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// A Gate that gives each question in turn one of the answers, and hands
    /// back the questions.
    fn gate(
        answers: &[&'static str],
    ) -> (tempfile::TempDir, Gate, std::thread::JoinHandle<Vec<Value>>) {
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let entrances = dir.path().join("local/entrances");
        std::fs::create_dir_all(&entrances).unwrap();
        let listener = UnixListener::bind(entrances.join("akasha.sock")).unwrap();
        let answers = answers.to_vec();
        let heard = std::thread::spawn(move || {
            let mut heard = Vec::new();
            for answer in answers {
                let (stream, _) = listener.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                (&stream).write_all(answer.as_bytes()).unwrap();
                heard.push(serde_json::from_str(&line).unwrap());
            }
            heard
        });
        let gate = Gate::at(dir.path()).unwrap();
        (dir, gate, heard)
    }

    #[test]
    fn cortex_archive_and_gate_find_the_text_in_what_they_hold() {
        let (dir, places) = filled();
        let cortex = cortex(dir.path(), None);
        let archive = archive(dir.path(), true);
        let found = r#"{"items":[{"id":"request:12","under_way":true},{"id":"arrival:a1"}]}"#;
        let (_gate_dir, gate, heard) = gate(&[found]);
        let elsewhere = Elsewhere::with(&places, Some(cortex), Some(gate), Some(archive));

        let answer = erase_with(&places, &json!({ "find": SECRET }), &elsewhere).unwrap();

        let items = answer["items"].as_array().unwrap();
        let theirs: Vec<&Value> = items.iter().skip(5).collect();
        assert_eq!(
            theirs,
            [
                &json!({ "id": "cortex:c7" }),
                &json!({ "id": "archive:d3" }),
                &json!({ "id": "gate:request:12", "under_way": true }),
                &json!({ "id": "gate:arrival:a1" }),
            ]
        );
        assert_eq!(answer.get("unreached"), None);
        assert_eq!(
            answer["still_in"],
            json!([
                "archive: a name, topic or tag of notes/px17.md",
                "archive: a name, topic or tag",
                "archive: plates/p2.md, of a reference",
                "archive: a document of a reference",
                "archive: notes/old.md, which could not be read",
                "archive: a file that could not be read",
                "archive: a name, topic or tag",
                "archive: the reference plates, which could not be read",
                "archive: a reference that could not be read",
            ])
        );
        assert!(!answer.to_string().contains("9999"));
        assert_eq!(
            heard.join().unwrap(),
            [json!({ "op": "erase", "find": SECRET })]
        );
        let asked = std::fs::read_to_string(dir.path().join("asked")).unwrap();
        let asked: Value = serde_json::from_str(asked.trim()).unwrap();
        assert_eq!(asked, json!({ "find": SECRET }));
    }

    #[test]
    fn what_cortex_and_gate_hold_is_erased_by_each_of_them() {
        let (dir, places) = filled();
        let cortex = cortex(dir.path(), None);
        let (_gate_dir, gate, heard) =
            gate(&[r#"{"erased":["request:12"],"unknown":["arrival:x"]}"#]);
        let elsewhere = Elsewhere::with(&places, Some(cortex), Some(gate), None);
        let ids = [
            "cortex:c7",
            "gate:request:12",
            "cortex:c8",
            "gate:arrival:x",
            "run:4",
        ];

        let answer = erase_with(&places, &json!({ "ids": ids }), &elsewhere).unwrap();

        let erased = ["run:4", "cortex:c7", "gate:request:12"];
        let unknown = ["cortex:c8", "gate:arrival:x"];
        assert_eq!(answer, json!({ "erased": erased, "unknown": unknown }));
        let asked = json!({ "op": "erase", "ids": ["request:12", "arrival:x"] });
        assert_eq!(heard.join().unwrap(), [asked]);
    }

    #[test]
    fn a_component_that_does_not_answer_is_named_with_its_code_and_its_ids_stay() {
        let (dir, places) = filled();
        let cortex = cortex(dir.path(), Some("storage_error"));
        let away = tempfile::tempdir_in("/tmp").unwrap();
        let gate = Gate::at(away.path());
        let elsewhere = Elsewhere::with(&places, Some(cortex), gate, None);
        let unreached = json!({ "cortex": "storage_error", "gate": "not_running" });

        let found = erase_with(&places, &json!({ "find": SECRET }), &elsewhere).unwrap();
        assert_eq!(found["unreached"], unreached);
        assert_eq!(found["items"].as_array().unwrap().len(), 5);

        let ids = json!({ "ids": ["cortex:c7", "gate:request:12"] });
        let gone = erase_with(&places, &ids, &elsewhere).unwrap();
        let expected = json!({ "erased": [], "unknown": [], "unreached": unreached });
        assert_eq!(gone, expected);
    }

    /// An Archive that holds the passage `d3`, writes down what it is asked,
    /// and names a document whose name holds the text. An older one knows no
    /// `erase`.
    fn archive(dir: &Path, erases: bool) -> PathBuf {
        let asked = dir.join("asked-archive");
        let script = match erases {
            true => format!(
                r#"#!/bin/sh
[ "$1" = erase ] || exit 2
input=$(cat)
printf "%s\n" "$input" >> '{asked}'
case "$input" in
  *'"find"'*) echo '{{"items":[{{"id":"d3","in":"document","reference":"notes/px17.md"}}],"still_in":[{{"in":"name","reference":"notes/px17.md"}},{{"in":"name"}},{{"in":"reference","reference":"plates/p2.md"}},{{"in":"reference"}},{{"in":"unreadable","reference":"notes/old.md"}},{{"in":"unreadable"}},{{"in":"name","reference":"9999 \"pine\".md"}}],"unreadable":["plates","old 9999 \"pine\""]}}' ;;
  *) echo '{{"erased":["d3"],"unknown":["d4"],"browse":{{"error":{{"code":"io","message":"x"}}}}}}' ;;
esac
"#,
                asked = asked.display()
            ),
            false => "#!/bin/sh\necho '{\"error\":{\"code\":\"invalid_command\",\"message\":\"x\"}}'; exit 1\n".into(),
        };
        let program = dir.join("akasha-archive");
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    #[test]
    fn what_archive_holds_is_erased_by_it_in_one_request() {
        let (dir, places) = filled();
        let archive = archive(dir.path(), true);
        let elsewhere = Elsewhere::with(&places, None, None, Some(archive));

        let ids = json!({ "ids": ["archive:d3", "archive:d4", "run:4"] });
        let answer = erase_with(&places, &ids, &elsewhere).unwrap();

        let expected = json!({
            "erased": ["run:4", "archive:d3"],
            "unknown": ["archive:d4"],
            "still_in": ["archive: its Browse pages"],
        });
        assert_eq!(answer, expected);
        let asked = std::fs::read_to_string(dir.path().join("asked-archive")).unwrap();
        let asked: Value = serde_json::from_str(asked.trim()).unwrap();
        assert_eq!(asked, json!({ "ids": ["d3", "d4"] }));
    }

    #[test]
    fn an_archive_that_cannot_erase_a_text_is_named_unsupported() {
        let (dir, places) = filled();
        let archive = archive(dir.path(), false);
        let elsewhere = Elsewhere::with(&places, None, None, Some(archive));

        let found = erase_with(&places, &json!({ "find": SECRET }), &elsewhere).unwrap();
        assert_eq!(found["unreached"], json!({ "archive": "unsupported" }));
        let gone = erase_with(&places, &json!({ "ids": ["archive:d3"] }), &elsewhere).unwrap();
        let expected =
            json!({ "erased": [], "unknown": [], "unreached": { "archive": "unsupported" } });
        assert_eq!(gone, expected);
    }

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
    fn a_file_whose_name_holds_the_text_is_named_without_it() {
        let (_dir, places) = filled();
        let named = places
            .agents()
            .join(format!("claude/projects/x/{SECRET}.jsonl"));
        std::fs::write(&named, SECRET).unwrap();

        let found = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert!(!found.to_string().contains("9999"), "{found}");
        let hidden: Vec<&str> = ids(&found)
            .into_iter()
            .filter(|id| id.starts_with("file:#"))
            .collect();
        assert_eq!(hidden.len(), 1, "{found}");

        let gone = erase(&places, &json!({ "ids": hidden })).unwrap();
        assert_eq!(gone, json!({ "erased": hidden, "unknown": [] }));
        assert!(!named.exists());
        let unknown = erase(&places, &json!({ "ids": ["file:#0000"] })).unwrap();
        assert_eq!(unknown["unknown"], json!(["file:#0000"]));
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
