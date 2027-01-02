//! Applies the real confinement. See the `confinement` recipe for where to
//! run this.

mod programs;

use akasha::config::{Config, Role};
use akasha::confine::{self, Door, Policy};
use akasha::places::Places;
use akasha::program::find;
use akasha::proxy::{Desk, Hosts, Proxy};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;

const AKASHA: &str = env!("CARGO_BIN_EXE_akasha");

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn no_way_out_is_open() {
    check(Path::new(AKASHA));
}

/// Nix installs programs this way.
#[test]
#[ignore = "needs a machine outside any sandbox"]
fn akasha_runs_confined_from_a_linked_folder() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let dir = dir.path();
    std::fs::create_dir_all(dir.join("store/bin")).unwrap();
    symlink(AKASHA, dir.join("store/bin/akasha")).unwrap();
    symlink("store", dir.join("profile")).unwrap();
    check(&dir.join("profile/bin/akasha"));
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn an_agent_runs_confined_from_a_linked_folder() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let dir = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(dir.join("store/bin")).unwrap();
    let akasha = std::fs::File::open(AKASHA).unwrap();
    programs::put(&dir.join("store/agent"), akasha);
    symlink("../agent", dir.join("store/bin/agent")).unwrap();
    symlink("store", dir.join("profile")).unwrap();
    let agent = find(&dir.join("profile/bin/agent")).unwrap();

    let (file, _) = policy(&dir);
    let mut policy: Policy = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    policy.read.extend(agent.reads);
    std::fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
    let out = Command::new(AKASHA)
        .arg("__confine")
        .arg(&file)
        .arg(&agent.path)
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.stdout.starts_with(b"akasha "), "{out:?}");
}

fn check(akasha: &Path) {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (well, answer) = checked(akasha, dir.path(), &[], &[]);
    assert_eq!(answer["confined"], true, "{answer:#}");
    assert!(well, "{answer:#}");
}

/// What `akasha check` says with the data in `data`, where the person opened
/// the folders in `write` and has the programs in `programs`.
fn checked(akasha: &Path, data: &Path, write: &[&Path], programs: &[PathBuf]) -> (bool, Value) {
    let config = format!(
        "models.secretary = {{ kind = \"claude\", program = \"/bin/sh\" }}\nfolders.write = {write:?}"
    );
    std::fs::write(data.join("config.toml"), config).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = programs.iter().cloned().chain(std::env::split_paths(&path));
    let out = Command::new(akasha)
        .arg("check")
        .env("AKASHA_DIR", data)
        .env("PATH", std::env::join_paths(path).unwrap())
        .output()
        .unwrap();
    let answer = serde_json::from_slice(&out.stdout).unwrap();
    (out.status.success(), answer)
}

/// Writes where Cortex does, and into a folder only the person can open.
const CORTEX: &str = r#"#!/bin/sh
fail() { echo "{\"error\":{\"code\":\"$1\"}}"; exit 1; }
for folder in data cache; do
  mkdir -p "$AKASHA_DIR/cortex/$folder" && echo x > "$AKASHA_DIR/cortex/$folder/file" ||
    fail storage_error
done
echo x >> 'SHARED/journal' || fail closed
echo '{"items":[]}'
"#;

/// Writes where Archive does, and reads the documents of a reference.
const ARCHIVE: &str = r#"#!/bin/sh
for folder in DOCUMENTS "$AKASHA_DIR/archive/cache" "$AKASHA_DIR/archive/local"; do
  mkdir -p "$folder/inner" && echo x > "$folder/inner/file" ||
    { echo '{"error":{"code":"io_error"}}'; exit 1; }
done
grep -q home "$AKASHA_DIR/archive/config.toml" && cat 'HOME_RECORD/document.md' > /dev/null ||
  { echo '{"error":{"code":"unread"}}'; exit 1; }
# Asked outside as well, where nothing holds it back.
[ -z "$HTTP_PROXY" ] && { echo '{"documents":0}'; exit; }
echo x 2> /dev/null > 'HOME_RECORD/planted' && { echo '{"error":{"code":"wrote"}}'; exit 1; }
echo x 2> /dev/null >> "$AKASHA_DIR/archive/config.toml" && { echo '{"error":{"code":"wrote"}}'; exit 1; }
echo '{"documents":0}'
"#;

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn components_work_confined_from_their_first_start() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let dir = dir.path().canonicalize().unwrap();
    for folder in [
        "bin",
        "home",
        "data/archive",
        "synchronized/shared/.git",
        "synchronized/documents",
    ] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    // A short way to a folder that a service synchronizes.
    symlink("synchronized", dir.join("short")).unwrap();
    let shared = dir.join("short/shared");
    std::fs::write(dir.join("home/document.md"), "x").unwrap();
    let documents = dir.join("short/documents");
    let settings = format!(
        "data = {documents:?}\nreferences.home = {:?}",
        dir.join("home")
    );
    let file = dir.join("data/archive/config.toml");
    std::fs::write(&file, &settings).unwrap();
    for (name, text) in [("akasha-cortex", CORTEX), ("akasha-archive", ARCHIVE)] {
        let text = text
            .replace("SHARED", shared.to_str().unwrap())
            .replace("DOCUMENTS", documents.to_str().unwrap())
            .replace("HOME_RECORD", dir.join("home").to_str().unwrap());
        programs::put(&dir.join("bin").join(name), text.as_bytes());
    }
    symlink(AKASHA, dir.join("bin/akasha")).unwrap();
    let programs = [dir.join("bin")];
    let results = |answer: &Value| -> Vec<String> {
        let components = answer["components"].as_array().unwrap().iter();
        components
            .map(|asked| asked["result"].as_str().unwrap().to_owned())
            .collect()
    };

    let akasha = Path::new(AKASHA);
    let (well, answer) = checked(akasha, &dir.join("data"), &[], &programs);
    assert_eq!(results(&answer), ["works", "closed", "works"], "{answer:#}");
    assert!(!well && answer["confined"] == true);
    assert_eq!(answer["error"]["code"], "component_failed");

    let (well, answer) = checked(akasha, &dir.join("data"), &[&shared], &programs);
    assert_eq!(results(&answer), ["works"; 3], "{answer:#}");
    assert!(well && documents.join("inner/file").exists());
    assert_eq!(std::fs::read_to_string(file).unwrap(), settings);
}

/// A policy with one folder to write to, in a file.
fn policy(dir: &Path) -> (PathBuf, PathBuf) {
    let dir = dir.canonicalize().unwrap();
    for folder in ["work", "tmp"] {
        std::fs::create_dir(dir.join(folder)).unwrap();
    }
    let door = if cfg!(target_os = "linux") {
        std::fs::write(dir.join("door"), "").unwrap();
        Door::Socket(dir.join("door"))
    } else {
        Door::Port(1)
    };
    let policy = Policy {
        work: dir.join("work"),
        read: vec![AKASHA.into()],
        write: vec![dir.join("work")],
        protect: Vec::new(),
        tmp: dir.join("tmp"),
        door,
        record: dir.join("processes"),
    };
    let file = dir.join("policy.json");
    std::fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
    (file, dir.join("work/started"))
}

/// Starts a program that leaves `marker`, through the wrapper.
fn start(mut wrapper: Command, policy: &Path, marker: &Path) -> bool {
    let status = wrapper
        .arg("__confine")
        .arg(policy)
        .args(["/usr/bin/env", "touch"])
        .arg(marker)
        .status()
        .unwrap();
    assert_eq!(status.success(), marker.exists());
    marker.exists()
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn an_agent_that_cannot_be_confined_is_not_started() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (policy, marker) = policy(dir.path());

    let mut without = if cfg!(target_os = "macos") {
        // The system refuses to apply a second confinement inside a first.
        let mut outer = Command::new("/usr/bin/sandbox-exec");
        outer.args(["-p", "(version 1)(allow default)", AKASHA]);
        outer
    } else {
        Command::new(AKASHA)
    };
    without.env("PATH", "/nowhere");
    assert!(!start(without, &policy, &marker));

    assert!(start(Command::new(AKASHA), &policy, &marker));
    std::fs::remove_file(&marker).unwrap();

    std::fs::write(&policy, "{}").unwrap();
    assert!(!start(Command::new(AKASHA), &policy, &marker));
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn the_agent_cannot_forget_the_passkeys_of_the_person() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (file, _) = policy(dir.path());
    let data = dir.path().canonicalize().unwrap().join("data");
    std::fs::create_dir_all(data.join("data/task")).unwrap();
    let config = "models.secretary.kind = \"claude\"";
    std::fs::write(data.join("config.toml"), config).unwrap();
    let mut opened: Policy = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    opened.read.push(data.join("config.toml"));
    opened.write.push(data.join("data/task"));
    std::fs::write(&file, serde_json::to_vec(&opened).unwrap()).unwrap();

    let web = |mut command: Command, args: &[&str]| {
        command.args(["web", "login"]).args(args);
        command.env("AKASHA_DIR", &data).output().unwrap()
    };
    let kept = || {
        let held = |name: &str| std::fs::read(data.join("local").join(name)).unwrap_or_default();
        (held("web.sqlite3"), held("web.sqlite3-wal"))
    };
    assert!(web(Command::new(AKASHA), &[]).status.success());
    let before = kept();
    for args in [&["--forget-passkeys"][..], &[]] {
        let mut confined = Command::new(AKASHA);
        confined.arg("__confine").arg(&file).arg(AKASHA);
        let out = web(confined, args);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(said.contains("io_error"), "{out:?}");
        assert!(!out.status.success() && kept() == before);
    }
    // Without the command as well.
    let by_hand = "cd \"$0\"; rm -f local/web.sqlite3; echo > local/web.sqlite3; mv local moved";
    let mut confined = Command::new(AKASHA);
    confined.arg("__confine").arg(&file);
    confined.args(["/bin/sh", "-c", by_hand]).arg(&data);
    confined.output().unwrap();
    assert!(kept() == before);
    let free = web(Command::new(AKASHA), &["--forget-passkeys"]);
    assert!(free.status.success() && kept() != before);
}

/// What a secretary that was misled leaves behind must not be there when an
/// agent of the same kind judges what it does.
#[test]
#[ignore = "needs a machine outside any sandbox"]
fn who_judges_finds_nothing_the_secretary_left() {
    for kind in ["claude", "codex", "pi"] {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let root = dir.path().canonicalize().unwrap();
        let places = Places::at(root.join("data")).unwrap();
        let text = format!("models.secretary = {{ kind = {kind:?}, program = \"/bin/sh\" }}");
        std::fs::write(places.config(), &text).unwrap();
        let config = Config::parse(&text).unwrap();
        let agent = &config.models.secretary;
        let door = |name: &str| {
            let socket = root.join(name);
            std::fs::write(&socket, "").unwrap();
            match cfg!(target_os = "linux") {
                true => Door::Socket(socket),
                false => Door::Port(1),
            }
        };
        let (of_gate, own) = (
            places.agent(Role::Gate, agent.kind),
            places.agent(Role::Secretary, agent.kind),
        );
        let confined = |mut policy: Policy, script: &str| {
            // A policy opens the program that made it, which is this test, and
            // on Linux `akasha` starts itself once more inside.
            policy.read.push(AKASHA.into());
            let file = root.join("policy.json");
            std::fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
            let mut command = Command::new(AKASHA);
            command
                .arg("__confine")
                .arg(&file)
                .args(["/bin/sh", "-c", script]);
            let out = command.arg(&own).arg(&of_gate).output().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let tmp = |name: &str| {
            let tmp = root.join(name);
            std::fs::create_dir(&tmp).unwrap();
            tmp
        };
        let gate = places.work().join("gate");
        confine::prepare(&places, Role::Gate, agent.kind, &gate).unwrap();
        let run = places.work().join("task-1");
        confine::prepare(&places, Role::Secretary, agent.kind, &run).unwrap();
        std::fs::write(of_gate.join("kept"), "OF-GATE").unwrap();

        let (opened, record) = (tmp("run"), root.join("processes"));
        let policy = Policy::of_run(&places, &config, &run, &opened, door("a"), record.clone());
        let plant = "echo LEFT > \"$0/left\"; cat \"$0/left\"
            echo LEFT > \"$1/left\"; ln -s \"$0/left\" \"$1/link\"
            mv \"$1\" \"$1-gone\"; cat \"$1/kept\"";
        let said = confined(policy.unwrap(), plant);
        assert_eq!(
            said.trim(),
            "LEFT",
            "{kind}: it writes its own and nothing of Gate's"
        );

        let opened = tmp("answer");
        let policy = Policy::of_answer(
            &places,
            Role::Gate,
            agent,
            &gate,
            &opened,
            door("b"),
            record,
        );
        let look = "cat \"$1/kept\"; cat \"$0/left\"
            find \"$1\" -name left -o -name link";
        let said = confined(policy.unwrap(), look);
        assert_eq!(
            said.trim(),
            "OF-GATE",
            "{kind}: it reads its own and nothing that was left"
        );
    }
}

/// Each of these could name a program for the next run on Pi, or tell it what
/// to do.
#[test]
#[ignore = "needs a machine outside any sandbox"]
fn a_run_on_pi_leaves_nothing_that_the_next_one_would_load() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let root = dir.path().canonicalize().unwrap();
    let places = Places::at(root.join("data")).unwrap();
    let text = "models.secretary = { kind = \"pi\", program = \"/bin/sh\" }";
    std::fs::write(places.config(), text).unwrap();
    let config = Config::parse(text).unwrap();
    let agent = &config.models.secretary;
    let work = places.work().join("task-1");
    confine::prepare(&places, Role::Secretary, agent.kind, &work).unwrap();
    let state = places.agent(Role::Secretary, agent.kind);
    std::fs::write(state.join("AGENTS.md"), "Be brief.").unwrap();
    let held = || {
        let mut all: Vec<_> = std::fs::read_dir(&state)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .map(|path| {
                (
                    std::fs::read(&path).ok(),
                    std::fs::read_dir(&path).map(Iterator::count).ok(),
                    path,
                )
            })
            .collect();
        all.sort();
        all
    };
    let before = held();

    let tmp = root.join("tmp");
    std::fs::create_dir(&tmp).unwrap();
    let door = match cfg!(target_os = "linux") {
        true => {
            std::fs::write(root.join("door"), "").unwrap();
            Door::Socket(root.join("door"))
        }
        false => Door::Port(1),
    };
    let record = root.join("processes");
    let mut policy = Policy::of_run(&places, &config, &work, &tmp, door, record).unwrap();
    policy.read.push(AKASHA.into());
    let file = root.join("policy.json");
    std::fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
    let plant = "cd \"$0\" && echo LEFT > auth.json && cat auth.json && rm auth.json
        for name in mcp.json trust.json settings.json models.json AGENTS.md AGENTS.override.md \\
            CLAUDE.md SYSTEM.md APPEND_SYSTEM.md extensions skills prompts themes bin npm git; do
            echo LEFT > $name; echo LEFT > $name/left; mv $name gone; rm -rf $name
        done";
    let out = Command::new(AKASHA)
        .arg("__confine")
        .arg(&file)
        .args(["/bin/sh", "-c", plant])
        .arg(&state)
        .output()
        .unwrap();
    assert_eq!(out.stdout, b"LEFT\n", "it writes beside them: {out:?}");
    assert_eq!(held(), before);
}

/// A Gate that lets no account use a board. It hands on the head of each
/// request. Its answer has a code nothing on the way there gives.
fn gate() -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert!(stream.read_line(&mut head).unwrap() > 0, "{head}");
            }
            head.make_ascii_lowercase();
            let (_, length) = head.split_once("content-length:").unwrap();
            let length = length.lines().next().unwrap().trim().parse().unwrap();
            stream.read_exact(&mut vec![0; length]).unwrap();
            tell.send(head).unwrap();
            let answer =
                r#"{"result":{"structuredContent":{"error":{"code":"missing_permission"}}}}"#;
            write!(
                stream.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap();
        }
    });
    (port, told)
}

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn a_task_reaches_its_board_from_inside_only_through_the_proxy_of_its_run() {
    let dir = confine::temporary().unwrap();
    let dir = dir.path().canonicalize().unwrap();
    let (port, asked) = gate();
    let places = Places::at(dir.join("data")).unwrap();
    let config = format!(
        r#"
        models.secretary = {{ kind = "claude", program = {AKASHA:?} }}
        web.port = {port}
        tasks.tracker = {{ kind = "github-project", account = "hub", board = "Studio", repository = "rin/desk" }}
        "#
    );
    std::fs::create_dir_all(places.root()).unwrap();
    std::fs::write(places.config(), &config).unwrap();
    let config = Config::parse(&config).unwrap();
    let work = places.work().join("items");
    confine::prepare(
        &places,
        Role::Secretary,
        config.models.secretary.kind,
        &work,
    )
    .unwrap();
    std::fs::create_dir(dir.join("tmp")).unwrap();

    let runtime = tokio::runtime::Runtime::new().unwrap();
    let proxy = Proxy::new(Hosts::new(&[]).unwrap(), Desk::of(&config.web));
    let door = runtime.block_on(confine::open(&proxy, &dir)).unwrap();
    let (tmp, record) = (dir.join("tmp"), dir.join("processes"));
    let policy = Policy::of_run(&places, &config, &work, &tmp, door, record).unwrap();
    let file = dir.join("policy.json");
    std::fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
    let add = |at: Option<String>| {
        let mut confined = Command::new(AKASHA);
        confined.arg("__confine").arg(&file);
        if let Some(at) = at {
            confined.arg("/usr/bin/env").arg(at);
        }
        let out = confined
            .args([AKASHA, "task", "add", "Dry the proofs", "--brief"])
            .env("AKASHA_DIR", places.root())
            .output()
            .unwrap();
        let answer: Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{out:?}"));
        answer["error"]["code"].as_str().unwrap().to_owned()
    };

    assert_eq!(add(None), "tracker_unreachable", "no run is let in");
    assert!(asked.try_recv().is_err());
    proxy.lead_as(Some("of-the-run".into()));
    assert_eq!(add(None), "missing_permission");
    let head = asked.try_recv().unwrap();
    assert!(head.starts_with("post /mcp "), "{head}");
    assert!(
        head.contains("authorization: bearer of-the-run\r\n"),
        "{head}"
    );
    // Gate itself is closed to it.
    let past = format!("AKASHA_GATE_AT=http://127.0.0.1:{port}/mcp");
    assert_ne!(add(Some(past)), "missing_permission");
    assert!(asked.try_recv().is_err());
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs a machine outside any sandbox"]
fn what_lost_its_parent_is_found_and_ended() {
    use akasha::confine::{end_strays, strays};
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let (policy, _) = policy(dir.path());
    let status = Command::new(AKASHA)
        .arg("__confine")
        .arg(&policy)
        .args(["/usr/bin/env", "-i", "/bin/sh", "-c"])
        .arg("(/bin/sh -c '/bin/sleep 60; :' >/dev/null 2>&1 &)")
        .status()
        .unwrap();
    assert!(status.success());
    let dir = dir.path().canonicalize().unwrap();
    assert!(!strays(&dir.join("tmp")).is_empty());
    assert!(strays(&dir.join("work")).is_empty());
    end_strays(&dir.join("tmp"));
    assert!(strays(&dir.join("tmp")).is_empty());
}
