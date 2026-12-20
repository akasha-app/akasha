//! `akasha serve` as a program. The secretary is one that fails at once, so
//! each of its runs ends without moving anything. The crew is a stand-in.

use akasha::crew::{Crew, Errand, Order, Stage, Wish};
use akasha::inbox::{Inbox, New, State};
use akasha::places::Places;
use akasha::records::Outcome;
use akasha::senses::{Change, ChangeKind, Kind, RawText};
use akasha::tasks::{Moment, Tasks};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

const AKASHA: &str = env!("CARGO_BIN_EXE_akasha");
const STAND_IN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stand-ins/pi");

struct Lab {
    dir: tempfile::TempDir,
    akasha: PathBuf,
    serve: Option<Child>,
}

impl Lab {
    fn new(per_day: u32) -> Self {
        Self::below(&std::env::temp_dir(), per_day)
    }

    fn below(folder: &Path, per_day: u32) -> Self {
        let secretary = format!(
            r#"secretary = {{ kind = "pi", program = "/usr/bin/false", per_day = {per_day} }}"#
        );
        Self::with(folder, &secretary)
    }

    fn with_crew(secretary: &str) -> Self {
        let models = format!(
            r#"
            secretary = {{ kind = "pi", program = {secretary:?} }}
            crew = {{ kind = "pi", program = {STAND_IN:?} }}
            "#
        );
        Self::with(&std::env::temp_dir(), &models)
    }

    fn with(folder: &Path, models: &str) -> Self {
        let dir = tempfile::tempdir_in(folder).unwrap();
        let lab = Self {
            dir,
            akasha: AKASHA.into(),
            serve: None,
        };
        std::fs::create_dir(lab.path("data")).unwrap();
        std::fs::create_dir(lab.path("home")).unwrap();
        let config = format!(
            r#"
            web.port = 0
            runs = {{ retry = "0s", attempts = 2, limit = "10s", parallel = 1 }}
            [models]
            {models}
            "#
        );
        std::fs::write(lab.path("data/config.toml"), config).unwrap();
        lab
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Puts the version of the programs in place as Nix does, which keeps all
    /// of them behind one link.
    fn install(&self, version: &str) {
        symlink(format!("profiles/{version}"), self.path("new")).unwrap();
        std::fs::rename(self.path("new"), self.path("profile")).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(&self.akasha);
        command
            .args(args)
            .env("AKASHA_DIR", self.path("data"))
            .env("HOME", self.path("home"))
            .env(
                "PATH",
                format!(
                    "{0}:{0}/profile/bin:/usr/bin:/bin",
                    self.dir.path().display()
                ),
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
        self.add_task_at("now");
    }

    fn add_task_at(&self, at: &str) {
        let add = json!({ "title": "SECRET", "why": "x", "next": "y", "at": at });
        let Value::Object(add) = add else {
            unreachable!()
        };
        let mut tasks = Tasks::open(&self.path("data/data/task")).unwrap();
        tasks.handle("add", add, Moment::current).unwrap();
    }

    fn task(&self, id: &str) -> Value {
        self.answer(&["task", "show", id])
    }

    fn crew(&self) -> Crew {
        Crew::open(&Places::at(self.path("data")).unwrap()).unwrap()
    }

    /// Writes an errand down for a task of tomorrow.
    fn hand_out(&self, text: &str, others: bool) {
        self.add_task_at("+1d");
        let wish = Wish {
            task: 1,
            folder: "~".into(),
            text: text.into(),
            about: None,
            continues: None,
        };
        let orders = [Order::Add(wish)];
        let taken = self.crew().take(1, others, &orders, Timestamp::now());
        taken.unwrap();
    }

    fn until_errand(&self, state: Stage) -> Errand {
        let errand = || self.crew().errand(1).unwrap();
        self.until(|_| errand().is_some_and(|errand| errand.state == state));
        errand().unwrap()
    }

    /// How often the task came up for the errand.
    fn reminders(&self) -> usize {
        let task = self.task("1");
        let log = task["log"].as_array().unwrap().iter();
        log.filter(|entry| entry.to_string().contains("The crew is done with errand 1"))
            .count()
    }

    fn inbox(&self) -> Inbox {
        Inbox::open(&self.path("data/data/inbox.sqlite3")).unwrap()
    }

    /// Puts an item into the Inbox as Senses does.
    fn receive(&self, person: bool) {
        self.receive_by(person, None);
    }

    fn receive_by(&self, person: bool, arrival: Option<Value>) {
        let urgent = arrival.is_some();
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
            arrival,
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
            urgent,
            during: None,
        };
        assert!(self.inbox().store(&new).unwrap());
    }

    /// Stands in for Gate, where nothing ever arrives. Returns what it is
    /// asked to show or to say.
    fn open_gate(&self) -> Receiver<Value> {
        let entrances = self.path("data/gate/local/entrances");
        std::fs::create_dir_all(&entrances).unwrap();
        let gate = UnixListener::bind(entrances.join("akasha.sock")).unwrap();
        let (told, received) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in gate.incoming().flatten() {
                let told = told.clone();
                std::thread::spawn(move || {
                    let mut line = String::new();
                    BufReader::new(&stream).read_line(&mut line).unwrap();
                    let asked: Value = serde_json::from_str(&line).unwrap();
                    if ["arrivals", "pending"].contains(&asked["op"].as_str().unwrap()) {
                        // They wait for news, and there is none.
                        std::thread::sleep(Duration::from_secs(60));
                    }
                    if asked["op"] == "notify" {
                        let _ = told.send(asked);
                    }
                    let _ = (&stream).write_all(b"{}");
                });
            }
        });
        received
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
fn no_run_starts_while_a_component_cannot_make_its_folders() {
    let lab = Lab::new(1);
    let refuses = lab.path("akasha-cortex");
    let script = "#!/bin/sh\ncase $1 in install) echo '{}';; *) exit 1;; esac\n";
    std::fs::write(&refuses, script).unwrap();
    std::fs::set_permissions(refuses, std::fs::Permissions::from_mode(0o755)).unwrap();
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
    let mut tasks = Tasks::open(&lab.path("data/data/task")).unwrap();
    assert!(tasks.erase(1).unwrap());
    lab.until(|status| status["latest"][0]["outcome"] == "failed");
    // The first would still take the only place.
    lab.add_task();
    let status = lab.until(|status| *runs(status) == 2);
    assert_eq!(status["problems"]["follow_up"], Value::Null);
}

#[test]
fn the_person_is_told_once_gate_is_back() {
    // The system limits the length of a socket's path.
    let lab = Lab::below(Path::new("/tmp"), 1);
    std::fs::create_dir_all(lab.path("data/gate")).unwrap();
    let mut tasks = Tasks::open(&lab.path("data/data/task")).unwrap();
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
    let waiting = lab.open_gate();
    let told: Value = waiting.recv_timeout(Duration::from_secs(30)).unwrap();
    assert_eq!(
        (&told["notice"], &told["count"]),
        (&json!("waiting"), &json!(1))
    );
}

#[test]
fn the_person_sees_at_once_that_their_words_are_worked_on() {
    let lab = Lab::below(Path::new("/tmp"), 1);
    let config = lab.path("data/config.toml");
    let settings = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("language = \"ja\"\n{settings}")).unwrap();
    let shown = lab.open_gate();
    lab.receive(true);
    let _lab = lab.start();
    let patience = Duration::from_secs(30);
    let first = std::iter::from_fn(|| shown.recv_timeout(patience).ok())
        .find(|asked| asked["notice"] == "thinking");
    let expected = json!({
        "op": "notify", "notice": "thinking", "conversation": "chat/D1/1",
        "doing": "thinking", "language": "ja",
    });
    assert_eq!(first.unwrap(), expected);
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

#[test]
fn an_errand_is_carried_out_where_it_says_and_its_task_comes_up() {
    let lab = Lab::with_crew("/usr/bin/false");
    lab.hand_out("Print the proofs", false);
    let lab = lab.start();
    let errand = lab.until_errand(Stage::Ended);
    assert_eq!(errand.outcome, Some(Outcome::Finished));
    assert!(lab.path("home/carried-out").exists());
    let shown = lab.answer(&["errand", "show", "1"]);
    assert_eq!(shown["errand"]["result"], "Carried out");
    let status = lab.until(|status| *runs(status) == 2);
    assert_eq!(status["today"]["crew"]["used"], 1);
    assert_eq!(lab.reminders(), 1);
    assert!(!status.to_string().contains("proofs"));
}

#[test]
fn a_task_somebody_works_on_comes_up_for_its_errand_once_they_let_go() {
    let lab = Lab::with_crew("/usr/bin/false");
    lab.hand_out("Print the proofs", false);
    let held = lab.answer(&["task", "hold", "1@1", "--until", "+1h"]);
    let lab = lab.start();
    lab.until_errand(Stage::Ended);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(lab.reminders(), 0);
    let (task, hold) = (&held["task"]["ref"], &held["task"]["hold"]["id"]);
    let (task, hold) = (task.as_str().unwrap(), hold.as_str().unwrap());
    let release = ["task", "release", task, "--hold", hold, "--at", "+1d"];
    lab.answer(&release);
    lab.until(|_| lab.reminders() == 1);
}

#[test]
fn an_errand_somebody_else_caused_waits_for_the_person() {
    let lab = Lab::with_crew("/usr/bin/false");
    lab.hand_out("Print the proofs", true);
    let lab = lab.start();
    lab.until(|status| status["waiting"][0]["why"] == "consent");
    assert!(lab.crew().agree(1, Timestamp::now()).unwrap());
    let errand = lab.until_errand(Stage::Ended);
    assert_eq!(errand.outcome, Some(Outcome::Finished));
}

#[test]
fn the_crew_waits_for_the_persons_answer() {
    let lab = Lab::with_crew("/usr/bin/false");
    lab.hand_out("ask", false);
    let lab = lab.start();
    lab.until(|_| lab.crew().asking().unwrap() == 1);
    let asked = lab.crew().questions().unwrap().remove(0);
    assert_eq!(asked.question.what, "print proofs");
    let options = asked.question.options;
    let yes = options.iter().find(|choice| choice.allows).unwrap();
    assert!(lab.crew().answer(asked.id, &yes.id).unwrap());
    lab.until_errand(Stage::Ended);
    let shown = lab.answer(&["errand", "show", "1"]);
    assert_eq!(shown["errand"]["result"], "Carried out");
}

#[test]
fn an_errand_goes_on_across_a_restart_and_can_be_stopped() {
    let lab = Lab::with_crew("/usr/bin/false");
    lab.hand_out("wait", false);
    let mut lab = lab.start();
    let before = lab.until_errand(Stage::Running);
    let session = |lab: &Lab| {
        let out = lab.command(&["log", "1"]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().contains("wait")
    };
    lab.until(|_| session(&lab));
    lab.stop();
    let lab = lab.start();
    lab.until(|status| status["serving"] != Value::Null);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(lab.until_errand(Stage::Running).run, before.run);
    lab.answer(&["errand", "stop", "1"]);
    let errand = lab.until_errand(Stage::Ended);
    assert_eq!(errand.outcome, Some(Outcome::Stopped));
    lab.until(|_| lab.reminders() == 1);
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn a_confined_secretary_hands_work_out_and_checks_it() {
    let lab = Lab::with_crew(STAND_IN);
    lab.add_task();
    let lab = lab.start();
    let status = lab.until(|_| lab.task("1")["task"]["state"] == "done");
    assert_eq!(*runs(&status), 2);
    assert_eq!(status["today"]["crew"]["used"], 1);
    assert!(lab.path("home/carried-out").exists());
    assert_eq!(lab.crew().latest(9).unwrap().len(), 1);
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn work_that_rests_on_a_message_from_somebody_else_is_asked_about() {
    let lab = Lab::with_crew(STAND_IN);
    lab.add_task_at("+1d");
    lab.receive_by(false, Some(json!({ "kind": "message" })));
    let lab = lab.start();
    let errand = lab.until_errand(Stage::Asking);
    assert!(errand.others);
    assert!(!lab.path("home/carried-out").exists());
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn a_run_goes_on_when_its_programs_are_updated() {
    let mut lab = Lab::with_crew("pi");
    std::fs::create_dir(lab.path("profiles")).unwrap();
    for version in ["1", "2"] {
        let programs = lab.path("store").join(version).join("bin");
        std::fs::create_dir_all(&programs).unwrap();
        symlink(AKASHA, programs.join("akasha")).unwrap();
        symlink(STAND_IN, programs.join("pi")).unwrap();
        let profile = lab.path("profiles").join(version);
        symlink(Path::new("../store").join(version), profile).unwrap();
    }
    lab.install("1");
    lab.akasha = lab.path("profile/bin/akasha");
    lab.add_task();
    let wait = lab.path("data/data/task/wait");
    std::fs::write(&wait, "").unwrap();
    let lab = lab.start();
    lab.until(|_| lab.path("data/data/task/begun").exists());
    lab.install("2");
    std::fs::remove_file(wait).unwrap();
    let status = lab.until(|_| lab.task("1")["task"]["state"] == "done");
    assert_eq!(*runs(&status), 2, "{status:#}");
}
