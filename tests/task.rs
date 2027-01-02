//! The built command, as a person, an agent and another program call it.

use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn command(data: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_akasha"));
    command
        .arg("task")
        .env("AKASHA_DIR", data)
        .env("TZ", "Asia/Tokyo");
    command
}

fn run(data: &Path, args: &[&str]) -> Output {
    command(data)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn send(data: &Path, op: &str, request: &str) -> Output {
    let mut child = command(data)
        .args([op, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(request.as_bytes()).unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

/// The one JSON object a call prints, whatever its outcome.
fn answer(output: &Output) -> Value {
    let stdout = std::str::from_utf8(&output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1, "{output:?}");
    let answer: Value = serde_json::from_str(stdout).unwrap();
    assert_eq!(output.status.success(), answer.get("error").is_none());
    answer
}

fn code(output: &Output) -> String {
    let answer = answer(output);
    assert!(!answer["error"]["message"].as_str().unwrap().is_empty());
    answer["error"]["code"].as_str().unwrap().to_string()
}

#[test]
fn options_and_json_write_the_same_task() {
    let dir = tempfile::tempdir().unwrap();
    let typed = answer(&run(
        dir.path(),
        &[
            "add",
            "Check the paper",
            "--why",
            "It ran out twice",
            "--next=Count it",
            "--waits-for",
            "the delivery",
            "--at",
            "2026-12-21T09:00",
            "--every",
            "mon",
        ],
    ));
    let sent = answer(&send(
        dir.path(),
        "add",
        &json!({
            "title": "Check the paper", "why": "It ran out twice", "next": "Count it",
            "waits_for": "the delivery", "at": "2026-12-21T09:00", "every": "mon",
        })
        .to_string(),
    ));
    assert_eq!(typed["task"]["at"], "2026-12-21T00:00:00Z");
    for field in ["title", "why", "next", "waits_for", "at", "every"] {
        assert_eq!(typed["task"][field], sent["task"][field], "{field}");
    }
}

#[test]
fn text_survives_quotes_line_breaks_and_dashes() {
    let dir = tempfile::tempdir().unwrap();
    let why = "She said \"don't\".\n\n- `$HOME` 日本語\n";
    let sent = send(
        dir.path(),
        "add",
        &json!({ "title": "Quote", "why": why, "next": "--read it" }).to_string(),
    );
    assert_eq!(answer(&sent)["task"]["why"], why);
    let typed = run(
        dir.path(),
        &["add", "--brief", "--", "--title like an option"],
    );
    assert_eq!(answer(&typed)["task"]["title"], "--title like an option");
}

#[test]
fn every_failure_is_one_json_object_with_a_code() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["fly"],
        &["add"],
        &["add", "One", "Two", "--brief"],
        &["add", "One", "--brief", "--brief"],
        &["add", "One", "--why"],
        &["add", "One", "--brief=yes"],
        &["add", "One", "--nope", "x"],
        &["add", "One", "-x"],
        &["add", "-", "--why", "x"],
        &["list", "--limit", "many"],
    ] {
        assert_eq!(
            code(&run(dir.path(), args)),
            "malformed_request",
            "{args:?}"
        );
    }
    for request in ["", "{", "[]", "7", "{} {}"] {
        assert_eq!(
            code(&send(dir.path(), "due", request)),
            "malformed_request",
            "{request}"
        );
    }
    assert_eq!(code(&run(dir.path(), &["show", "7"])), "unknown_task");
}

#[test]
fn errors_never_repeat_what_the_person_wrote() {
    let dir = tempfile::tempdir().unwrap();
    let secret = "surprise-party";
    run(dir.path(), &["add", secret, "--brief", "--key", "k"]);
    for output in [
        run(dir.path(), &["add", secret, secret]),
        run(dir.path(), &["add", secret, "--brief", "--at", secret]),
        run(
            dir.path(),
            &["add", secret, "--brief", "--at", "now", "--every", secret],
        ),
        run(dir.path(), &["add", "Other", "--brief", "--key", "k"]),
        run(dir.path(), &["add", "One", "--surprise-party", "x"]),
        run(dir.path(), &["edit", secret, "--next", "x"]),
        run(dir.path(), &["list", "--state", secret]),
        run(dir.path(), &["surprise-party"]),
        run(dir.path(), &["add", secret, "--text"]),
        send(
            dir.path(),
            "add",
            r#"{"title":"surprise-party","surprise-party":1}"#,
        ),
        send(dir.path(), "add", r#"{"title": surprise-party}"#),
    ] {
        assert!(!output.status.success(), "{output:?}");
        for stream in [&output.stdout, &output.stderr] {
            assert!(
                !String::from_utf8_lossy(stream).contains(secret),
                "{output:?}"
            );
        }
    }
}

#[test]
fn the_data_root_must_be_an_absolute_path() {
    for root in ["", "relative/path"] {
        let output = command(Path::new(root)).arg("due").output().unwrap();
        assert_eq!(code(&output), "invalid_configuration", "{root:?}");
    }
}

#[test]
fn without_a_setting_tasks_live_below_the_home_directory() {
    let home = tempfile::tempdir().unwrap();
    let output = command(home.path())
        .env_remove("AKASHA_DIR")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .arg("due")
        .output()
        .unwrap();
    answer(&output);
    assert!(home.path().join(".local/share/akasha/data/task").is_dir());
}

#[cfg(unix)]
#[test]
fn the_data_is_closed_to_other_accounts() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("root");
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    answer(&run(&data, &["due"]));
    assert_eq!(mode(&data), 0o700);
    assert_eq!(mode(&data.join("data/task")), 0o700);
    // A directory left open by something else is closed again.
    std::fs::set_permissions(
        data.join("data/task"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    answer(&run(&data, &["due"]));
    assert_eq!(mode(&data.join("data/task")), 0o700);
}

#[test]
fn data_from_a_newer_version_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    answer(&run(dir.path(), &["due"]));
    let db = rusqlite::Connection::open(dir.path().join("data/task/task.sqlite3")).unwrap();
    db.pragma_update(None, "user_version", 99).unwrap();
    assert_eq!(code(&run(dir.path(), &["due"])), "unsupported_data");
}

#[test]
fn exactly_one_of_many_simultaneous_holds_wins() {
    let dir = tempfile::tempdir().unwrap();
    answer(&run(dir.path(), &["add", "Contested", "--brief"]));
    let children: Vec<_> = (0..12)
        .map(|n| {
            command(dir.path())
                .args(["hold", "1@1", "--until", "+1h", "--by", &format!("run-{n}")])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let answers: Vec<Value> = children
        .into_iter()
        .map(|child| answer(&child.wait_with_output().unwrap()))
        .collect();
    let won: Vec<&Value> = answers.iter().filter(|a| a.get("task").is_some()).collect();
    assert_eq!(won.len(), 1, "{answers:?}");
    assert!(
        answers
            .iter()
            .filter(|a| a.get("task").is_none())
            .all(|a| a["error"]["code"] == "held"),
        "{answers:?}"
    );
    let shown = answer(&run(dir.path(), &["show", "1"]));
    assert_eq!(shown["task"]["hold"], won[0]["task"]["hold"]);
    assert_eq!(shown["task"]["attempts"], 1);
}

#[test]
fn many_callers_can_start_an_empty_list_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let children: Vec<_> = (0..12)
        .map(|n| {
            command(dir.path())
                .args(["add", &format!("Task {n}"), "--brief"])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    for child in children {
        answer(&child.wait_with_output().unwrap());
    }
    let listed = answer(&run(dir.path(), &["list"]));
    assert_eq!(listed["tasks"].as_array().unwrap().len(), 12);
}

#[test]
fn a_person_can_ask_for_readable_text() {
    let dir = tempfile::tempdir().unwrap();
    run(
        dir.path(),
        &[
            "add",
            "Check the paper",
            "--why",
            "It ran out",
            "--next",
            "Count \u{1b}[31mit",
            "--at",
            "2030-01-07T09:00",
        ],
    );
    for args in [
        &["list", "--text"][..],
        &["show", "1", "--text"],
        &["edit", "1@1", "--note", "Two boxes left", "--text"],
        &["show", "1", "--text"],
    ] {
        let output = run(dir.path(), args);
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success());
        assert!(
            text.contains("1@") && text.contains("Check the paper"),
            "{text}"
        );
        // The local time, not the one programs get.
        assert!(text.contains("2030-01-07 09:00"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text:?}");
        assert!(!text.contains('{'), "{text}");
    }
    let failed = run(dir.path(), &["done", "1", "--text"]);
    assert!(!failed.status.success());
    assert!(failed.stdout.is_empty());
    assert!(String::from_utf8(failed.stderr).unwrap().contains("12@3"));
}

#[test]
fn help_is_for_people() {
    let dir = tempfile::tempdir().unwrap();
    let help = run(dir.path(), &["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    for op in [
        "add", "list", "due", "show", "edit", "hold", "release", "ask", "answer", "done", "drop",
        "reopen",
    ] {
        assert!(text.contains(op), "{op}");
    }
    assert!(!dir.path().join("task").exists());
}

#[test]
fn a_value_that_looks_like_the_text_option_stays_a_value() {
    let dir = tempfile::tempdir().unwrap();
    let typed = run(dir.path(), &["add", "One", "--brief", "--next", "--text"]);
    assert_eq!(answer(&typed)["task"]["next"], "--text");
    for args in [
        &["list", "--limit", "5", "--text"][..],
        &["--text", "list"],
        &["edit", "1@1", "--next", "--text", "--text"],
    ] {
        let output = run(dir.path(), args);
        assert!(output.stdout.starts_with(b"1@"), "{output:?}");
    }
}

/// A clerk's turn finds the items it was started for in a copy of its own.
fn in_a_turn(data: &Path, items: Value, args: &[&str]) -> Value {
    let copy = data.join("items.json");
    std::fs::write(&copy, json!({ "items": items }).to_string()).unwrap();
    let output = command(data)
        .env("AKASHA_ITEMS", &copy)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    answer(&output)
}

fn said(n: i64, flow: &str) -> Value {
    json!({ "n": n, "id": format!("gate-{n}"), "conversation": format!("{flow}/9.1"), "flow": flow })
}

#[test]
fn a_task_added_for_an_item_comes_from_the_flow_of_that_item() {
    let dir = tempfile::tempdir().unwrap();
    let items = json!([said(4, "slack:C1"), said(5, "slack:C2")]);
    let add = [
        "add",
        "Book the room",
        "--why",
        "Asked for",
        "--next",
        "Book it",
    ];
    let keyed = [&add[..], &["--key", "akasha:gate-5"]].concat();
    let added = in_a_turn(dir.path(), items.clone(), &keyed);
    assert_eq!(added["task"]["flow"], "slack:C2");
    let chosen = [&add[..], &["--key", "akasha:gate-4", "--flow", "mail:7"]].concat();
    let added = in_a_turn(dir.path(), items, &chosen);
    assert_eq!(added["task"]["flow"], "mail:7");
}

#[test]
fn a_task_added_in_a_turn_about_one_conversation_comes_from_its_flow() {
    let dir = tempfile::tempdir().unwrap();
    let add = [
        "add",
        "Book the room",
        "--why",
        "Asked for",
        "--next",
        "Book it",
    ];
    let one = json!([said(4, "slack:C1"), said(6, "slack:C1")]);
    assert_eq!(in_a_turn(dir.path(), one, &add)["task"]["flow"], "slack:C1");
    let two = json!([said(4, "slack:C1"), said(5, "slack:C2")]);
    assert_eq!(
        in_a_turn(dir.path(), two, &add)["task"]["flow"],
        Value::Null
    );
}

#[test]
fn what_needs_no_answer_and_what_came_of_a_task_give_a_task_no_flow() {
    let dir = tempfile::tempdir().unwrap();
    let add = [
        "add",
        "File the note",
        "--why",
        "It changed",
        "--next",
        "File it",
    ];
    let note = json!([{ "n": 4, "flow": "notes:px17.md" }]);
    assert_eq!(
        in_a_turn(dir.path(), note, &add)["task"]["flow"],
        Value::Null
    );
    let change = json!([{ "n": 6, "id": "gate-work-github:comment:991", "flow": "gate:work-github/issue:55" }]);
    let keyed = [&add[..], &["--key", "akasha:gate-work-github:comment:991"]].concat();
    assert_eq!(
        in_a_turn(dir.path(), change, &keyed)["task"]["flow"],
        Value::Null
    );
    let outcome =
        json!([{ "n": 5, "id": "gate-5", "conversation": "slack:C1/9.1", "flow": "task:3" }]);
    let keyed = [&add[..], &["--key", "akasha:gate-5"]].concat();
    assert_eq!(
        in_a_turn(dir.path(), outcome, &keyed)["task"]["flow"],
        Value::Null
    );
}

/// What the version before deadlines wrote, as it left it on the disk.
#[test]
fn tasks_written_before_there_were_deadlines_are_read_and_changed() {
    const WRITTEN: &str = r#"{"version":3,"title":"Cover","why":"w","next":"n","waits_for":null,"question":"Blue?","answer":null,"at":null,"at_mark":4,"answered":false,"every":{"rule":"day","zone":"Asia/Tokyo","first":"2026-12-21T00:00:00Z","start":"2026-12-21T09:00:00","planned":"2027-01-03T00:00:00Z","next":"n"},"hold":null,"marks":4,"attempts":0,"postponed":0,"closed":null,"unread":[{"mark":2,"at":"2027-01-02T04:09:57Z","text":"Printed"}],"created":"2027-01-02T04:09:57Z","updated":"2027-01-02T04:09:57Z"}"#;
    let dir = tempfile::tempdir().unwrap();
    answer(&run(dir.path(), &["due"]));
    let db = rusqlite::Connection::open(dir.path().join("data/task/task.sqlite3")).unwrap();
    db.execute("INSERT INTO tasks (open, body) VALUES (1, ?1)", [WRITTEN])
        .unwrap();
    let listed = answer(&run(dir.path(), &["list", "--unanswered"]));
    let task = &listed["tasks"][0];
    assert_eq!(
        (&task["ref"], &task["until"]),
        (&json!("1@3"), &Value::Null)
    );
    assert_eq!(task["unread"][0]["text"], "Printed");
    assert_eq!(task["unread"][0]["until"], Value::Null);
    let args = [
        "edit",
        "1@3",
        "--until",
        "+2h",
        "--because",
        "The printer closes",
    ];
    let edited = answer(&run(dir.path(), &args));
    assert_eq!(edited["task"]["because"], "The printer closes");
    assert_eq!(edited["task"]["question"], "Blue?");
    let shown = run(dir.path(), &["show", "1", "--text"]);
    let shown = String::from_utf8(shown.stdout).unwrap();
    assert!(shown.contains("The printer closes"), "{shown}");
    let args = ["done", "1@4", "--report", "Cancelled", "--until", "+4h"];
    let args = [&args[..], &["--because", "You leave at one"]].concat();
    answer(&run(dir.path(), &args));
    let listed = run(dir.path(), &["list", "--unread", "--text"]);
    let listed = String::from_utf8(listed.stdout).unwrap();
    assert!(listed.contains("You leave at one"), "{listed}");
}
