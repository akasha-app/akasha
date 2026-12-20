//! Applies the real confinement. See the `confinement` recipe for where to
//! run this.

use akasha::confine::{Door, Policy};
use akasha::program::find;
use serde_json::{Value, json};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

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
    std::fs::copy(AKASHA, dir.join("store/agent")).unwrap();
    symlink("../agent", dir.join("store/bin/agent")).unwrap();
    symlink("store", dir.join("profile")).unwrap();
    let agent = dir.join("profile/bin/agent");

    let (file, _) = policy(&dir);
    let mut policy: Policy = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    policy.read.extend(find(&agent).unwrap().reads);
    std::fs::write(&file, serde_json::to_vec(&policy).unwrap()).unwrap();
    let out = Command::new(AKASHA)
        .arg("__confine")
        .arg(&file)
        .arg(&agent)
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
    let config = json!({
        "version": 1,
        "models": { "secretary": { "kind": "claude", "program": "/bin/sh" } },
        "folders": { "write": write },
    });
    std::fs::create_dir_all(data.join("akasha")).unwrap();
    std::fs::write(data.join("akasha/config.json"), config.to_string()).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = programs.iter().cloned().chain(std::env::split_paths(&path));
    let out = Command::new(akasha)
        .arg("check")
        .env("AKASHA_DATA", data)
        .env_remove("AKASHA_ARCHIVE")
        .env("PATH", std::env::join_paths(path).unwrap())
        .output()
        .unwrap();
    let answer = serde_json::from_slice(&out.stdout).unwrap();
    (out.status.success(), answer)
}

/// Writes where Cortex does: below the root, and into the folder it shares.
const CORTEX: &str = r#"#!/bin/sh
fail() { echo "{\"error\":{\"code\":\"$1\"}}"; exit 1; }
mkdir -p "$AKASHA_DATA/cortex" && echo x > "$AKASHA_DATA/cortex/graph" || fail storage_error
mkdir -p 'SHARED' && echo x >> 'SHARED/journal' || fail sharing_error
echo '{"items":[]}'
"#;

/// Writes where Archive does, and reads the documents of another secretary.
const ARCHIVE: &str = r#"#!/bin/sh
for folder in archive archive-index archive-state archive-records; do
  mkdir -p "$AKASHA_DATA/$folder/inner" && echo x > "$AKASHA_DATA/$folder/inner/file" ||
    { echo '{"error":{"code":"io_error"}}'; exit 1; }
done
grep -q home "$AKASHA_DATA/records.json" && cat 'HOME_RECORD/document.md' > /dev/null ||
  { echo '{"error":{"code":"unread"}}'; exit 1; }
echo x 2> /dev/null > 'HOME_RECORD/planted' && { echo '{"error":{"code":"wrote"}}'; exit 1; }
echo '{"documents":0}'
"#;

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn components_work_confined_from_their_first_start() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let dir = dir.path().canonicalize().unwrap();
    for folder in ["bin", "home", "data", "synchronized/shared"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    // A short way to a folder that a service synchronizes.
    symlink("synchronized", dir.join("short")).unwrap();
    let shared = dir.join("short/shared");
    std::fs::write(dir.join("home/document.md"), "x").unwrap();
    let others = json!({
        "version": 1, "name": "work", "read": { "home": { "archive": dir.join("home") } },
    });
    std::fs::write(dir.join("data/records.json"), others.to_string()).unwrap();
    for (name, text) in [("akasha-cortex", CORTEX), ("akasha-archive", ARCHIVE)] {
        let text = text
            .replace("SHARED", shared.to_str().unwrap())
            .replace("HOME_RECORD", dir.join("home").to_str().unwrap());
        let program = dir.join("bin").join(name);
        std::fs::write(&program, text).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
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
    assert_eq!(
        results(&answer),
        ["works", "sharing_error", "works"],
        "{answer:#}"
    );
    assert!(!well && answer["confined"] == true);
    assert_eq!(answer["error"]["code"], "component_failed");

    let (well, answer) = checked(akasha, &dir.join("data"), &[&shared], &programs);
    assert_eq!(results(&answer), ["works"; 3], "{answer:#}");
    assert!(well && shared.join("journal").exists());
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
        gate: None,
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
