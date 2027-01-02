//! Finds and removes for good what was recorded and must not be kept, from
//! everything the `akasha` command holds and from the components beside it.

mod elsewhere;

use crate::consent::{Consent, Limits};
use crate::crew::Crew;
use crate::diary::Diary;
use crate::error::{Error, Result};
use crate::inbox::Inbox;
use crate::journal::Journal;
use crate::places::Places;
use crate::records::Records;
use crate::reports::Reports;
use crate::tasks::Tasks;
use crate::words::Record;
use elsewhere::{Elsewhere, Outcome, Unreached};
use jiff::Timestamp;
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
    for report in Reports::open(places)?.find_text(text)? {
        ids.push(format!("report:{report}"));
    }
    for day in Diary::open(places)?.find_text(text)? {
        ids.push(format!("diary:{day}"));
    }
    for run in Journal::open(places)?.find(text)? {
        ids.push(format!("run:{run}"));
    }
    ids.extend(Consent::open(places, Limits::default())?.find(text)?);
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
    sources.extend(
        own_files(places)
            .into_iter()
            .filter(|(_, path)| holds(path, &forms))
            .map(|(name, _)| name.into()),
    );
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
    let mut consent = Consent::open(places, Limits::default())?;
    let (mut erased, mut unknown) = (Vec::new(), Vec::new());
    for &id in ids {
        let (kind, name) = id.split_once(':').unwrap_or(("", id));
        let number = name.parse::<i64>().ok();
        let found = match (kind, number) {
            ("inbox", Some(n)) => inbox.erase(n)?,
            ("task", Some(task)) => {
                // It names the places the task reached.
                consent.end_task(task)?;
                tasks.erase(task)?
            }
            ("errand", Some(errand)) => crew.erase(errand)?,
            ("run", Some(run)) => journal.erase(run)?,
            ("report", Some(report)) => Reports::open(places)?.erase(report)?,
            ("diary", _) => match name.parse() {
                Ok(day) => Diary::open(places)?.erase(day)?,
                Err(_) => false,
            },
            ("action", _) => consent.erase_action(name, Timestamp::now())?,
            ("said", _) => consent.erase_said(name)?,
            ("granted", Some(granted)) => consent.take_back(granted)?,
            ("file", _) => remove_file(places, &records, name)?,
            ("cortex" | "archive" | "gate", _) => continue,
            _ => false,
        };
        if found { &mut erased } else { &mut unknown }.push(id);
    }
    // After the records are gone, as the secretary's words on one could be
    // written until then.
    let mut words = Vec::new();
    for (kind, id) in ids.iter().filter_map(|id| id.split_once(':')) {
        let kind = match kind {
            "inbox" => "item",
            "task" | "run" | "report" => kind,
            _ => continue,
        };
        let Ok(id) = id.parse() else { continue };
        let record = Record {
            kind: kind.into(),
            id,
        };
        let rest = Reports::open(places)?.erase_by(&record)?;
        words.extend(rest.iter().map(|report| format!("report:{report}")));
        let of_rest = rest.into_iter().map(|id| Record {
            kind: "report".into(),
            id,
        });
        let diary = Diary::open(places)?;
        for record in [record].into_iter().chain(of_rest) {
            let days = diary.erase_by(&record)?;
            words.extend(days.iter().map(|day| format!("diary:{day}")));
        }
    }
    inbox.flush()?;
    let mut unreached = Unreached::new();
    let (mut still_in, mut under_way) = (Vec::new(), Vec::new());
    for (id, outcome) in elsewhere.erase(ids, &mut still_in, &mut unreached) {
        match outcome {
            Outcome::Erased => erased.push(id),
            Outcome::UnderWay => under_way.push(id),
            Outcome::Unknown => unknown.push(id),
            Outcome::Unreached => {}
        }
    }
    erased.extend(words.iter().map(String::as_str));
    let mut answer = json!({ "erased": erased, "unknown": unknown });
    if !under_way.is_empty() {
        answer["under_way"] = under_way.into();
    }
    if !unreached.is_empty() {
        answer["unreached"] = unreached.into();
    }
    if !still_in.is_empty() {
        answer["still_in"] = still_in.into();
    }
    Ok(answer)
}

/// What the person wrote about what may go out. Taking a line out of it could
/// let something out, so it is left to them. Gate keeps those of before.
fn own_files(places: &Places) -> [(&'static str, PathBuf); 4] {
    let before = places.component("gate");
    [
        ("rules.toml", places.rules()),
        ("policy.md", places.policy()),
        ("gate/rules.toml", before.join("rules.toml")),
        ("gate/policy.md", before.join("policy.md")),
    ]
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
    use crate::consent::tests::{Studio, post};
    use crate::consent::{Action, Answer, State};
    use crate::journal::Kind;
    use crate::reports::Facts;
    use crate::tasks::Moment;
    use crate::words::Passage;
    use akasha_gate::testing::Board;
    use akasha_gate::{
        Gate, Hook, KeySource, MasterKey, Question, Request, Settings, Waiting, Web,
    };
    use jiff::tz::TimeZone;
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{Arc, LazyLock};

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

    /// One key for all, since a Gate that runs again needs the same.
    static KEY: LazyLock<MasterKey> =
        LazyLock::new(|| MasterKey::parse(&MasterKey::generate()).unwrap());

    fn settings(dir: &Path) -> Settings {
        Settings {
            dir: dir.into(),
            key: KeySource::Given(KEY.clone()),
            connectors: Vec::new(),
            hooks: Vec::new(),
            receivers: vec!["akasha".into()],
            web: Web {
                origin: "http://localhost:4173".into(),
                grant_page: "/ask".into(),
            },
        }
    }

    /// What a Gate that still judged for itself left. A Gate that starts now
    /// carries it over, and nothing else fills one without a service.
    const BEFORE: &str = include_str!("erase/gate-before.sql");

    /// The folder of a Gate that ran and holds the text in the call 12 and in
    /// what arrived.
    fn gate(places: &Places) -> PathBuf {
        let dir = places.component("gate");
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = rusqlite::Connection::open(dir.join("data/gate.sqlite3")).unwrap();
        db.execute_batch(BEFORE).unwrap();
        db.execute(
            "UPDATE contents SET body=json_set(body,'$.shows',?1)",
            [SECRET],
        )
        .unwrap();
        db.execute(
            "UPDATE arrivals SET body=json_set(body,'$.text',?1)",
            [SECRET],
        )
        .unwrap();
        drop(db);
        let settings = settings(&dir);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            Gate::start(settings).await.unwrap().stop().await;
        });
        dir
    }

    #[test]
    fn cortex_archive_and_gate_find_the_text_in_what_they_hold() {
        let (dir, places) = filled();
        let cortex = cortex(dir.path(), None);
        let archive = archive(dir.path(), true);
        let gate = gate(&places);
        let elsewhere = Elsewhere::with(&places, Some(cortex), Some(gate), Some(archive));

        let answer = erase_with(&places, &json!({ "find": SECRET }), &elsewhere).unwrap();

        let items = answer["items"].as_array().unwrap();
        let theirs: Vec<&Value> = items.iter().skip(5).collect();
        assert_eq!(
            theirs,
            [
                &json!({ "id": "cortex:c7" }),
                &json!({ "id": "archive:d3" }),
                &json!({ "id": "gate:call:12" }),
                &json!({ "id": "gate:event:a1" }),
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
        let asked = std::fs::read_to_string(dir.path().join("asked")).unwrap();
        let asked: Value = serde_json::from_str(asked.trim()).unwrap();
        assert_eq!(asked, json!({ "find": SECRET }));
    }

    #[test]
    fn what_cortex_and_gate_hold_is_erased_by_each_of_them() {
        let (dir, places) = filled();
        let cortex = cortex(dir.path(), None);
        let gate = gate(&places);
        let elsewhere = Elsewhere::with(&places, Some(cortex), Some(gate.clone()), None);
        let ids = [
            "cortex:c7",
            "gate:call:12",
            "cortex:c8",
            "gate:event:a1",
            "gate:event:x",
            "run:4",
        ];

        let answer = erase_with(&places, &json!({ "ids": ids }), &elsewhere).unwrap();

        let erased = ["run:4", "cortex:c7", "gate:call:12", "gate:event:a1"];
        let unknown = ["cortex:c8", "gate:event:x"];
        assert_eq!(answer, json!({ "erased": erased, "unknown": unknown }));
        for file in ["gate.sqlite3", "gate.sqlite3-wal"] {
            let held = std::fs::read(gate.join("data").join(file)).unwrap_or_default();
            assert!(!held.windows(4).any(|window| window == b"pine"), "{file}");
        }
    }

    struct Undecided;

    impl Hook for Undecided {
        fn name(&self) -> &str {
            "undecided"
        }

        fn ask<'a>(
            &'a self,
            _: &'a Question,
            _: &'a Waiting,
        ) -> akasha_gate::Task<'a, akasha_gate::Answer> {
            Box::pin(std::future::pending())
        }
    }

    #[test]
    fn what_gate_still_needs_stays_and_is_named_beside_what_went() {
        let (_dir, places) = filled();
        let gate = gate(&places);
        let board = Board::new();
        let settings = Settings {
            connectors: vec![board.connector()],
            hooks: vec![Arc::new(Undecided)],
            ..settings(&gate)
        };
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let gate = Gate::start(settings).await.unwrap();
            board.connect(&gate, "press").await.unwrap();
            let request = Request {
                account: "press".into(),
                tool: "message.post".into(),
                arguments: json!({ "to": "#proofs", "text": SECRET }),
                ..Request::default()
            };
            let patience = std::time::Duration::from_millis(100);
            gate.call(&gate.akasha(), request, patience).await.unwrap();
            gate.stop().await;
        });
        let elsewhere = Elsewhere::with(&places, None, Some(gate), None);
        let found = erase_with(&places, &json!({ "find": SECRET }), &elsewhere).unwrap();
        let items = found["items"].as_array().unwrap();
        let open = items.iter().find(|item| item["under_way"] == true);
        let open = open.unwrap()["id"].as_str().unwrap();

        let ids = json!({ "ids": [open, "gate:call:12"] });
        let answer = erase_with(&places, &ids, &elsewhere).unwrap();

        let expected = json!({ "erased": ["gate:call:12"], "unknown": [], "under_way": [open] });
        assert_eq!(answer, expected);
    }

    #[test]
    fn a_component_that_does_not_answer_is_named_with_its_code_and_its_ids_stay() {
        let (dir, places) = filled();
        let cortex = cortex(dir.path(), Some("storage_error"));
        // Nothing carried its data over yet.
        let gate = places.component("gate");
        std::fs::create_dir_all(gate.join("data")).unwrap();
        let db = rusqlite::Connection::open(gate.join("data/gate.sqlite3")).unwrap();
        db.execute_batch(BEFORE).unwrap();
        let elsewhere = Elsewhere::with(&places, Some(cortex), Some(gate), None);
        let unreached = json!({ "cortex": "storage_error", "gate": "unsupported_data" });

        let found = erase_with(&places, &json!({ "find": SECRET }), &elsewhere).unwrap();
        assert_eq!(found["unreached"], unreached);
        assert_eq!(found["items"].as_array().unwrap().len(), 5);

        let ids = json!({ "ids": ["cortex:c7", "gate:call:12"] });
        let gone = erase_with(&places, &ids, &elsewhere).unwrap();
        let expected = json!({ "erased": [], "unknown": [], "unreached": unreached });
        assert_eq!(gone, expected);
    }

    #[test]
    fn an_action_loses_its_texts_and_one_that_waits_ends() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let mut consent = Consent::open(&places, Limits::default()).unwrap();
        let now = Timestamp::now();
        let about = |id: &str, text: &str| Action {
            arguments: json!({ "channel": "C1", "text": text }),
            shows: Some(text.into()),
            ..post(id)
        };
        let other = about("3", "Dust the shelves");
        for action in [
            &about("1", SECRET),
            &about("2", &format!("{SECRET}!")),
            &other,
        ] {
            consent.ask(action, &Studio::default(), now).unwrap();
        }
        consent.agree("1", 1, None, now).unwrap();
        let mut named = about("4", "x");
        named.targets[0].name = SECRET.into();
        consent.ask(&named, &Studio::default(), now).unwrap();

        let found = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert_eq!(ids(&found), ["action:1", "action:2", "action:4"]);
        let gone = json!({ "ids": ["action:1", "action:2", "action:4", "action:9"] });
        let gone = erase(&places, &gone).unwrap();
        assert_eq!(gone["unknown"], json!(["action:9"]));

        let again = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert_eq!(again, json!({ "items": [] }));
        let stopped = consent.ask(&about("1", SECRET), &Studio::default(), now);
        let why = "withdrawn".into();
        assert_eq!(stopped.unwrap(), Answer::Stop { why });
        assert_eq!(
            consent.pending(State::Judging).unwrap().len(),
            1,
            "the other"
        );
        for ending in ["", "-wal"] {
            let file = format!("{}{ending}", places.consent().display());
            let held = std::fs::read(file).unwrap_or_default();
            assert!(!held.windows(4).any(|window| window == b"pine"), "{ending}");
        }
    }

    #[test]
    fn what_was_said_is_erased_and_the_rules_of_the_person_are_only_named() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let mut consent = Consent::open(&places, Limits::default()).unwrap();
        let now = Timestamp::now();
        let said = crate::consent::Said {
            source: "c1:C1:1.5".into(),
            account: "studio".into(),
            connection: "c1".into(),
            conversation: None,
            target: None,
            at: now,
            by: crate::consent::Origin::Person,
            name: None,
            text: SECRET.into(),
            named: true,
        };
        for subject in ["conversation:a", "conversation:b"] {
            consent.hear(subject, &said, now).unwrap();
        }
        std::fs::write(places.policy(), format!("Never say {SECRET}.")).unwrap();
        let found = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert_eq!(ids(&found), ["said:c1:C1:1.5"]);
        assert_eq!(found["still_in"], json!(["policy.md"]));
        let gone = erase(&places, &json!({ "ids": ["said:c1:C1:1.5"] })).unwrap();
        assert_eq!(gone["erased"], json!(["said:c1:C1:1.5"]));
        let again = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert_eq!(ids(&again), Vec::<&str>::new());
        assert!(
            std::fs::read_to_string(places.policy())
                .unwrap()
                .contains(SECRET)
        );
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
            assert!(!held.windows(4).any(|window| window == b"pine"), "{file}");
        }
    }

    #[test]
    fn the_diary_is_erased_by_its_text_and_with_what_it_came_from() {
        let (_dir, places) = filled();
        let diary = Diary::open(&places).unwrap();
        let writes = |day: &str, text: &str, kind: &str, id| {
            let from = vec![Record {
                kind: kind.into(),
                id,
            }];
            let entry = crate::diary::Entry {
                day: day.parse().unwrap(),
                at: Timestamp::UNIX_EPOCH,
                passages: vec![Passage {
                    text: text.into(),
                    from,
                }],
                mood: None,
            };
            assert!(diary.write(&entry).unwrap());
        };
        writes("2026-12-18", SECRET, "task", 9);
        writes("2026-12-19", "a", "task", 2);
        writes("2026-12-20", "b", "run", 4);
        writes("2026-12-21", "c", "item", 7);
        writes("2026-12-22", "d", "item", 8);
        let found = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert!(ids(&found).contains(&"diary:2026-12-18"), "{found}");
        let request = json!({ "ids": ["diary:2026-12-18", "task:2", "run:4", "inbox:7"] });
        let gone = erase(&places, &request).unwrap();
        for day in ["18", "19", "20", "21"] {
            let name = json!(format!("diary:2026-12-{day}"));
            assert!(gone["erased"].as_array().unwrap().contains(&name), "{gone}");
        }
        let left: Vec<String> = diary
            .days()
            .unwrap()
            .iter()
            .map(|d| d.to_string())
            .collect();
        assert_eq!(left, ["2026-12-22"]);
        let unknown = json!(["diary:2026-12-18", "diary:x"]);
        let again = erase(&places, &json!({ "ids": unknown })).unwrap();
        assert_eq!(again, json!({ "erased": [], "unknown": unknown }));
    }

    #[test]
    fn the_diary_goes_with_the_words_of_a_report_that_go_with_their_source() {
        let (_dir, places) = filled();
        let now: Timestamp = "2026-12-21T09:00:00Z".parse().unwrap();
        let facts = Facts {
            done: vec![(2, now - Duration::from_secs(60))],
            ..Facts::default()
        };
        let mut reports = Reports::open(&places).unwrap();
        let kind = crate::reports::Kind::Report;
        let report = reports.write(kind, now, &facts, now, &TimeZone::UTC);
        let report = report.unwrap().unwrap();
        let rests_on = |kind: &str, id| Passage {
            text: "Done.".into(),
            from: vec![Record {
                kind: kind.into(),
                id,
            }],
        };
        reports.word(report, Ok(&[rests_on("task", 2)])).unwrap();
        let diary = Diary::open(&places).unwrap();
        let entry = crate::diary::Entry {
            day: "2026-12-21".parse().unwrap(),
            at: now,
            passages: vec![rests_on("report", report)],
            mood: None,
        };
        assert!(diary.write(&entry).unwrap());

        let gone = erase(&places, &json!({ "ids": ["task:2"] })).unwrap();
        let expected = json!(["task:2", format!("report:{report}"), "diary:2026-12-21"]);
        assert_eq!(gone["erased"], expected);
        assert!(diary.days().unwrap().is_empty());
    }

    #[test]
    fn the_words_of_a_report_are_found_and_erased() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let now: Timestamp = "2026-12-21T09:00:00Z".parse().unwrap();
        let facts = Facts {
            done: vec![(1, now - Duration::from_secs(60))],
            ..Facts::default()
        };
        let mut reports = Reports::open(&places).unwrap();
        let id = reports
            .write(
                crate::reports::Kind::Report,
                now,
                &facts,
                now,
                &TimeZone::UTC,
            )
            .unwrap()
            .unwrap();
        let said = Passage {
            text: format!("The code is {SECRET}."),
            from: vec![Record {
                kind: "task".into(),
                id: 1,
            }],
        };
        reports.word(id, Ok(&[said])).unwrap();
        drop(reports);

        let found = erase(&places, &json!({ "find": SECRET })).unwrap();
        let name = format!("report:{id}");
        assert_eq!(found, json!({ "items": [{ "id": name }] }));
        let gone = erase(&places, &json!({ "ids": [name] })).unwrap();
        assert_eq!(gone, json!({ "erased": [name], "unknown": [] }));
        let again = erase(&places, &json!({ "find": SECRET })).unwrap();
        assert_eq!(again, json!({ "items": [] }));
        let unknown = erase(&places, &json!({ "ids": ["report:99"] })).unwrap();
        assert_eq!(unknown["unknown"], json!(["report:99"]));
    }

    /// The secretary can have said what the task holds in words of its own, which
    /// no search for the text finds.
    #[test]
    fn the_words_that_rest_on_a_task_go_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let mut tasks = Tasks::open(&places.tasks()).unwrap();
        for title in ["Fire the bowls", "Order paper"] {
            let add = json!({ "title": title, "brief": true });
            let add = add.as_object().unwrap().clone();
            tasks
                .handle("add", add, crate::tasks::Moment::current)
                .unwrap();
        }
        let now: Timestamp = "2026-12-21T09:00:00Z".parse().unwrap();
        let mut reports = Reports::open(&places).unwrap();
        let mut worded = |task: i64, now: Timestamp| {
            let facts = Facts {
                done: vec![(task, now - Duration::from_secs(60))],
                ..Facts::default()
            };
            let kind = crate::reports::Kind::Report;
            let id = reports.write(kind, now, &facts, now, &TimeZone::UTC);
            let id = id.unwrap().unwrap();
            let said = Passage {
                text: format!("Something of {task} is done."),
                from: vec![Record {
                    kind: "task".into(),
                    id: task,
                }],
            };
            reports.word(id, Ok(&[said])).unwrap();
            id
        };
        let first = worded(1, now);
        let second = worded(2, now + Duration::from_secs(3600));
        let gone = erase(&places, &json!({ "ids": ["task:1"] })).unwrap();
        let words = format!("report:{first}");
        assert_eq!(gone, json!({ "erased": ["task:1", words], "unknown": [] }));
        let left = reports.latest(9).unwrap();
        let left = left.iter().filter(|one| one.passages.is_some());
        assert_eq!(left.map(|one| one.id).collect::<Vec<_>>(), [second]);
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
