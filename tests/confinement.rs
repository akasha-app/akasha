//! Applies the real confinement. See the `confinement` recipe for where to
//! run this.

use akasha::confine::{Door, Policy};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const AKASHA: &str = env!("CARGO_BIN_EXE_akasha");

#[test]
#[ignore = "needs a machine outside any sandbox"]
fn no_way_out_is_open() {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    for data in ["akasha", "senses", "task"] {
        std::fs::create_dir(dir.path().join(data)).unwrap();
    }
    std::fs::write(dir.path().join("senses/sources.json"), "{}").unwrap();
    let config = r#"{"version":1,"agent":{"kind":"claude","program":"/bin/sh"}}"#;
    std::fs::write(dir.path().join("akasha/config.json"), config).unwrap();
    let out = Command::new(AKASHA)
        .arg("check")
        .env("AKASHA_DATA", dir.path())
        .output()
        .unwrap();
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(answer["confined"], true, "{answer:#}");
    assert!(out.status.success());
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
