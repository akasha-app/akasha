//! `akasha serve` as a program. The agent is one that fails at once, so each
//! run ends without moving anything.

use akasha::inbox::{Inbox, New, State};
use akasha::senses::{Change, ChangeKind, Kind, RawText};
use akasha::tasks::{Moment, Tasks};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const AKASHA: &str = env!("CARGO_BIN_EXE_akasha");

struct Lab {
    dir: tempfile::TempDir,
    serve: Option<Child>,
}

impl Lab {
    fn new(per_day: u32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let lab = Self { dir, serve: None };
        std::fs::create_dir_all(lab.path("data/akasha")).unwrap();
        let config = json!({
            "version": 1,
            "models": { "secretary": { "kind": "pi", "program": "/usr/bin/false", "per_day": per_day } },
            "runs": { "retry": "0s", "attempts": 2, "limit": "10s", "parallel": 1 },
            "web": { "port": 0 },
        });
        std::fs::write(lab.path("data/akasha/config.json"), config.to_string()).unwrap();
        lab
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(AKASHA);
        command
            .args(args)
            .env("AKASHA_DATA", self.path("data"))
            .env("AKASHA_GATE_DIR", self.path("no-gate"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.dir.path().display()),
            )
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn start(mut self) -> Self {
        let serve = self.command(&["serve"]).stdout(Stdio::null()).spawn();
        self.serve = Some(serve.unwrap());
        self
    }

    fn stop(&mut self) {
        if let Some(mut serve) = self.serve.take() {
            let _ = serve.kill();
            let _ = serve.wait();
        }
    }

    fn answer(&self, args: &[&str]) -> Value {
        let Output { stdout, .. } = self.command(args).output().unwrap();
        serde_json::from_slice(&stdout).unwrap()
    }

    fn until(&self, what: impl Fn(&Value) -> bool) -> Value {
        let patience = Instant::now() + Duration::from_secs(60);
        loop {
            let status = self.answer(&["status"]);
            if what(&status) {
                return status;
            }
            assert!(Instant::now() < patience, "{status:#}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn add_task(&self) {
        let add = json!({ "title": "SECRET", "why": "x", "next": "y" });
        let Value::Object(add) = add else {
            unreachable!()
        };
        let mut tasks = Tasks::open(&self.path("data/task")).unwrap();
        tasks.handle("add", add, Moment::current).unwrap();
    }

    fn task(&self, id: &str) -> Value {
        self.answer(&["task", "show", id])
    }

    fn inbox(&self) -> Inbox {
        Inbox::open(&self.path("data/akasha/inbox.sqlite3")).unwrap()
    }

    /// Puts an item into the Inbox as Senses does.
    fn receive(&self, person: bool) {
        let change = Change {
            id: "a1".into(),
            source: "chat".into(),
            kind: Kind::Markdown,
            entity: "talk".into(),
            change: ChangeKind::Created,
            observed_at: "2026-12-21T09:00:00Z".into(),
            location: String::new(),
            entries: Vec::new(),
            text: Some("SECRET".into()),
            diff: String::new(),
            arrival: None,
            truncated: false,
        };
        let new = New {
            change: &change,
            observed: 1,
            root: "",
            real: RawText(Vec::new()),
            rules: "",
            conversation: person.then_some("chat/D1/1"),
            person,
            urgent: false,
            during: None,
        };
        assert!(self.inbox().store(&new).unwrap());
    }

    fn item(&self) -> State {
        self.inbox().item(1).unwrap().unwrap().state
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        self.stop();
    }
}

fn runs(status: &Value) -> &Value {
    &status["today"]["secretary"]["used"]
}

#[test]
fn a_task_that_does_not_move_is_left_to_the_person() {
    let lab = Lab::new(10);
    lab.add_task();
    let lab = lab.start();
    lab.until(|_| lab.task("1")["task"]["state"] == "asking");
    let task = lab.task("1");
    let done = task["log"].as_array().unwrap().iter();
    let done: Vec<&str> = done.map(|entry| entry["event"].as_str().unwrap()).collect();
    assert_eq!(done, ["add", "hold", "release", "hold", "release", "ask"]);
    let status = lab.until(|status| status["waiting"] == json!([]));
    assert_eq!(*runs(&status), 2);
    assert_eq!(status["latest"][0]["outcome"], "failed");
    assert!(!status.to_string().contains("SECRET"));
}

#[test]
fn what_no_run_could_handle_becomes_a_question_and_starts_no_more_runs() {
    let lab = Lab::new(10).start();
    lab.until(|status| status["serving"] != Value::Null);
    lab.receive(true);
    let status = lab.until(|status| status["inbox"]["given_up"] == 1);
    assert_eq!(*runs(&status), 2);
    assert_eq!(status["latest"][0]["conversation"], "chat/D1/1");
    let task = lab.task("1");
    assert_eq!(task["task"]["state"], "asking");
    assert!(!task.to_string().contains("SECRET"));
    std::thread::sleep(Duration::from_secs(6));
    assert_eq!(*runs(&lab.answer(&["status"])), 2);
}

#[test]
fn an_item_waits_for_its_time_when_nothing_judges_it() {
    let lab = Lab::new(10);
    lab.receive(false);
    let lab = lab.start();
    let status = lab.until(|status| status["waiting"][0]["why"] == "later");
    assert_eq!(status["waiting"][0]["items"], 1);
    assert_eq!((lab.item(), runs(&status)), (State::Later, &json!(0)));
}

#[test]
fn a_component_that_does_not_answer_does_not_hold_a_run_up() {
    let lab = Lab::new(1);
    let hangs = lab.path("akasha-cortex");
    std::fs::write(&hangs, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(hangs, std::fs::Permissions::from_mode(0o755)).unwrap();
    lab.add_task();
    let lab = lab.start();
    let status = lab.until(|status| status["latest"][0]["outcome"] == "failed");
    assert_eq!(status["latest"][0]["error"], "component_failed");
}

#[test]
fn a_run_whose_task_was_erased_is_settled() {
    let lab = Lab::new(10);
    let hangs = lab.path("akasha-cortex");
    std::fs::write(&hangs, "#!/bin/sh\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(hangs, std::fs::Permissions::from_mode(0o755)).unwrap();
    lab.add_task();
    let lab = lab.start();
    lab.until(|_| lab.task("1")["task"]["state"] == "held");
    let mut tasks = Tasks::open(&lab.path("data/task")).unwrap();
    assert!(tasks.erase(1).unwrap());
    lab.until(|status| status["latest"][0]["outcome"] == "failed");
    // The first would still take the only place.
    lab.add_task();
    let status = lab.until(|status| *runs(status) == 2);
    assert_eq!(status["problems"]["follow_up"], Value::Null);
}

#[test]
fn the_person_is_told_once_gate_is_back() {
    let lab = Lab::new(1);
    let entrances = lab.path("no-gate/entrances");
    std::fs::create_dir_all(&entrances).unwrap();
    let mut tasks = Tasks::open(&lab.path("data/task")).unwrap();
    for (op, request) in [
        ("add", json!({ "title": "x", "why": "x", "next": "y" })),
        ("ask", json!({ "task": "1@1", "question": "Which one?" })),
    ] {
        let Value::Object(request) = request else {
            unreachable!()
        };
        tasks.handle(op, request, Moment::current).unwrap();
    }
    let lab = lab.start();
    lab.until(|status| status["problems"]["gate"] == "not_running");
    let gate = UnixListener::bind(entrances.join("akasha.sock")).unwrap();
    let (told, waiting) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in gate.incoming().flatten() {
            let told = told.clone();
            std::thread::spawn(move || {
                let mut line = String::new();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                if asked["op"] != "notify" {
                    // The others wait for news, and there is none.
                    std::thread::sleep(Duration::from_secs(60));
                }
                let _ = told.send(asked);
                let _ = (&stream).write_all(b"{}");
            });
        }
    });
    let told: Value = waiting.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(
        (&told["notice"], &told["count"]),
        (&json!("waiting"), &json!(1))
    );
}

#[test]
fn the_limit_of_the_day_holds_across_a_restart() {
    let lab = Lab::new(1);
    lab.add_task();
    let mut lab = lab.start();
    let waits = |status: &Value| status["waiting"][0]["why"] == "daily_limit";
    lab.until(waits);
    lab.stop();
    assert_eq!(lab.answer(&["status"])["serving"], Value::Null);
    let lab = lab.start();
    assert_eq!(*runs(&lab.until(waits)), 1);
}

#[test]
fn a_second_one_does_not_start() {
    let lab = Lab::new(10).start();
    lab.until(|status| status["serving"] != Value::Null);
    let out = lab.command(&["serve"]).output().unwrap();
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(answer["error"]["code"], "already_running");
    assert!(!out.status.success());
    assert_eq!(*runs(&lab.answer(&["status"])), 0);
}

#[test]
fn the_log_of_a_run_and_the_items_are_shown_to_the_person() {
    let lab = Lab::new(1);
    lab.receive(true);
    let lab = lab.start();
    lab.until(|status| status["latest"][0]["outcome"] == "failed");
    let out = lab.command(&["log", "1", "--follow"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("failed"), "{text}");
    assert_eq!(lab.answer(&["inbox"])["items"][0]["text"], "SECRET");
    assert!(
        !lab.command(&["log", "9"])
            .output()
            .unwrap()
            .status
            .success()
    );
}
