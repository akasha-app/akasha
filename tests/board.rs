//! `akasha task` where the items live on a board: what it asks of the address
//! its run gives it, and what it does without one.

#[path = "../crates/akasha-task/tests/support/hub.rs"]
mod hub;

use hub::{Came, Hub};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Command, Stdio};

const TRACKER: &str = "[tasks]\ntracker = { kind = \"github-project\", account = \"hub\", board = \"Studio\", repository = \"rin/desk\" }\n";

/// How a door answers instead of leading to Gate.
#[derive(Clone, Copy, PartialEq)]
enum Door {
    Open,
    /// It hangs up on whoever changes something.
    Lost,
}

struct Lab {
    dir: tempfile::TempDir,
    hub: Hub,
    at: Option<String>,
}

impl Lab {
    fn new(door: Door) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("config.toml"), TRACKER).unwrap();
        let hub = Hub::default();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/mcp", listener.local_addr().unwrap());
        {
            let hub = hub.clone();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    answer(stream.unwrap(), &hub, door);
                }
            });
        }
        Self {
            dir,
            hub,
            at: Some(at),
        }
    }

    fn set(&self, config: &str) {
        std::fs::write(self.dir.path().join("config.toml"), config).unwrap();
    }

    fn task(&self, args: &[&str]) -> Value {
        run(self.dir.path(), self.at.as_deref(), args)
    }
}

fn run(data: &Path, at: Option<&str>, args: &[&str]) -> Value {
    let mut command = Command::new(env!("CARGO_BIN_EXE_akasha"));
    command
        .arg("task")
        .args(args)
        .env("AKASHA_DIR", data)
        // It would lead everything else astray.
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("http_proxy", "http://127.0.0.1:9")
        .env_remove("AKASHA_GATE_AT")
        .stdin(Stdio::null());
    if let Some(at) = at {
        command.env("AKASHA_GATE_AT", at);
    }
    let output = command.output().unwrap();
    serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"))
}

/// Answers as Gate does at the proxy of a run.
fn answer(mut stream: TcpStream, hub: &Hub, door: Door) {
    let (head, body) = read(&mut stream);
    assert!(head.starts_with("POST /mcp HTTP/1.1\r\n"), "{head}");
    let asked: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(asked["method"], "tools/call");
    let name = asked["params"]["name"].as_str().unwrap();
    let mut given = asked["params"]["arguments"].as_object().unwrap().clone();
    let said = given.remove("gate");
    let (status, told) = if hub.room().is_away {
        ("503 Service Unavailable", String::new())
    } else if door == Door::Lost && said.is_some() {
        return;
    } else {
        // Whoever decides reads this, and nothing of the task.
        if let Some(said) = &said {
            assert_eq!(said["goes_on"], true);
            assert!(!said["reason"].as_str().unwrap().is_empty());
        }
        let key = said.as_ref().map(|said| said["key"].as_str().unwrap());
        let told = match name.strip_prefix("hub__") {
            Some(tool) => json!({ "result": tell(hub.call(tool, &given, key)) }),
            None => {
                json!({ "error": { "code": -32602, "message": "there is no tool of this name" } })
            }
        };
        ("200 OK", told.to_string())
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{told}",
        told.len()
    );
}

fn tell(came: Came) -> Value {
    if came == Came::NotAllowed {
        let why = json!({ "code": "missing_permission", "message": "project" });
        return json!({ "content": [], "isError": true, "structuredContent": { "error": why } });
    }
    let (gate, result) = match came {
        Came::Done(answer) => (
            json!({ "state": "done", "withheld": false }),
            json!({ "answer": answer }),
        ),
        Came::Failed => (json!({ "state": "failed", "code": "refused" }), Value::Null),
        Came::Waiting => (json!({ "state": "waiting" }), Value::Null),
        Came::Stopped => (
            json!({ "state": "stopped", "code": "dropped" }),
            Value::Null,
        ),
        Came::Unknown => (json!({ "state": "unknown" }), Value::Null),
        Came::NotAllowed => unreachable!(),
    };
    let mut gate = gate;
    gate["call"] = "7".into();
    json!({ "content": [], "structuredContent": { "gate": gate, "result": result } })
}

fn read(stream: &mut TcpStream) -> (String, String) {
    let mut got = Vec::new();
    let mut part = [0; 4096];
    loop {
        let n = stream.read(&mut part).unwrap();
        assert_ne!(n, 0, "it hung up");
        got.extend(&part[..n]);
        let text = String::from_utf8_lossy(&got);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let length = head.lines().find_map(|line| {
            let (name, value) = line.split_once(": ")?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.parse::<usize>().unwrap())
        });
        if body.len() >= length.unwrap() {
            return (head.into(), body.into());
        }
    }
}

#[test]
fn a_run_works_with_an_item_on_the_board() {
    let lab = Lab::new(Door::Open);
    let added = lab.task(&[
        "add",
        "Dry the proofs",
        "--why",
        "They curl",
        "--next",
        "Hang them",
    ]);
    let task = &added["task"];
    assert_eq!(task["title"], "Dry the proofs", "{added}");
    assert_eq!(task["item"]["tracker"], "github-project");
    let there = &lab.hub.entries()[0];
    assert_eq!(there.title, "Dry the proofs");
    assert_eq!(there.status.as_deref(), Some("Todo"));

    let reference = task["ref"].as_str().unwrap();
    let moved = lab.task(&["edit", reference, "--stage", "in_progress"]);
    assert_eq!(moved["task"]["item"]["stage"], "in_progress", "{moved}");
    lab.task(&["comment", "1", "All nine hang."]);
    let shown = lab.task(&["show", "1"]);
    assert_eq!(shown["task"]["why"], "They curl");
    assert_eq!(shown["task"]["next"], "Hang them");
    assert_eq!(shown["comments"][0]["text"], "All nine hang.");

    let reference = shown["task"]["ref"].as_str().unwrap();
    let done = lab.task(&["done", reference]);
    assert_eq!(done["task"]["state"], "done", "{done}");
    assert_eq!(lab.hub.entries()[0].status.as_deref(), Some("Done"));

    let db = std::fs::read(lab.dir.path().join("data/task/task.sqlite3")).unwrap();
    for words in ["Dry the proofs", "They curl", "Hang them", "All nine hang."] {
        let is_kept = db.windows(words.len()).any(|part| part == words.as_bytes());
        assert!(!is_kept, "{words}");
    }
}

#[test]
fn a_change_that_waits_goes_on_under_its_key() {
    let lab = Lab::new(Door::Open);
    lab.hub.next("issue_write", Came::Waiting);
    let add = ["add", "Dry the proofs", "--brief"];
    let waits = lab.task(&add)["error"].clone();
    assert_eq!(waits["code"], "waiting", "{waits}");
    assert_eq!(waits["call"], "7");
    lab.hub.decide();
    let key = waits["key"].as_str().unwrap();
    let added = lab.task(&[&add[..], &["--key", key]].concat());
    assert_eq!(added["task"]["title"], "Dry the proofs", "{added}");
    assert_eq!(lab.hub.entries().len(), 1);
}

#[test]
fn what_is_refused_fails_or_is_lost_is_told_apart() {
    for (came, code) in [
        (Came::Stopped, "refused"),
        (Came::Failed, "tracker_failed"),
        (Came::Unknown, "outcome_unknown"),
        (Came::NotAllowed, "missing_permission"),
    ] {
        let lab = Lab::new(Door::Open);
        lab.hub.next("issue_write", came);
        let failed = lab.task(&["add", "Dry the proofs", "--brief"]);
        assert_eq!(failed["error"]["code"], code, "{failed}");
        assert_eq!(lab.task(&["list"])["tasks"], json!([]));
    }
    let lab = Lab::new(Door::Lost);
    let lost = lab.task(&["add", "Dry the proofs", "--brief"]);
    assert_eq!(lost["error"]["code"], "outcome_unknown", "{lost}");
}

#[test]
fn an_account_without_these_tools_fails_and_a_shut_door_is_no_way() {
    let lab = Lab::new(Door::Open);
    lab.set(&TRACKER.replace("\"hub\"", "\"other\""));
    let failed = lab.task(&["add", "Dry the proofs", "--brief"]);
    assert_eq!(failed["error"]["code"], "tracker_failed", "{failed}");

    let lab = Lab::new(Door::Open);
    lab.hub.room().is_away = true;
    let failed = lab.task(&["add", "Dry the proofs", "--brief"]);
    assert_eq!(failed["error"]["code"], "tracker_unreachable", "{failed}");
}

/// A person has no run of their own that Gate could answer.
#[test]
fn outside_a_run_the_work_goes_on_but_the_board_stays_as_it_is() {
    let mut lab = Lab::new(Door::Open);
    lab.task(&["add", "Dry the proofs", "--brief"]);
    lab.at = None;
    lab.hub.called();

    let shown = lab.task(&["show", "1"]);
    assert_eq!(shown["task"]["title"], Value::Null);
    assert_eq!(shown["task"]["item"]["problem"], "tracker_unreachable");
    assert!(shown["task"]["item"]["url"].is_string(), "{shown}");
    let reference = shown["task"]["ref"].as_str().unwrap();
    let later = lab.task(&["edit", reference, "--at", "+3d"]);
    assert_eq!(later["task"]["state"], "later", "{later}");
    let reference = later["task"]["ref"].as_str().unwrap();
    for refused in [
        lab.task(&["edit", reference, "--title", "Dry them"]),
        lab.task(&["done", reference]),
        lab.task(&["add", "Buy ink", "--brief"]),
    ] {
        assert_eq!(refused["error"]["code"], "tracker_unreachable", "{refused}");
    }
    assert!(lab.hub.called().is_empty());
}

#[test]
fn without_the_line_everything_is_as_it_was() {
    let lab = Lab::new(Door::Open);
    lab.set("");
    lab.task(&["add", "Buy ink", "--brief"]);
    lab.set(TRACKER);
    lab.task(&["add", "Dry the proofs", "--brief"]);
    lab.hub.called();
    lab.set("");
    let listed = lab.task(&["list"]);
    let titles: Vec<&Value> = listed["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| &task["title"])
        .collect();
    assert_eq!(titles, ["Buy ink"]);
    let added = lab.task(&["add", "Buy paper", "--brief"]);
    assert_eq!(added["task"]["item"], Value::Null);
    assert!(lab.hub.called().is_empty());

    lab.set(TRACKER);
    let listed = lab.task(&["list"]);
    assert_eq!(listed["tasks"].as_array().unwrap().len(), 3);
}

#[test]
fn settings_that_cannot_be_read_are_not_taken_for_none() {
    let lab = Lab::new(Door::Open);
    lab.set("[tasks]\ntracker = { kind = \"wall\" }");
    let failed = lab.task(&["add", "Buy ink", "--brief"]);
    assert_eq!(failed["error"]["code"], "invalid_configuration");
}
