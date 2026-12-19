//! Reflex as a program, beside stand-ins for Senses and Task. The agent is
//! one that fails at once, so each run ends without moving anything.

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const AKASHA: &str = env!("CARGO_BIN_EXE_akasha");

/// Task with one task. It notes what it was asked in `asked`.
const TASK: &str = r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
n=$(cat attempts 2>/dev/null || echo 0)
task() { echo "{\"task\":{\"id\":1,\"ref\":\"1@$n\",\"state\":\"$1\",\"hold\":$2}}"; }
case $1 in
install) [ -e hang ] && exec sleep 60; mkdir -p "$3/akasha-task"; printf -- '---\ndescription: x\n---\n' >"$3/akasha-task/SKILL.md" ;;
due)
  if [ -e due ]; then
    echo "{\"due\":[{\"id\":\"1.$n\",\"task\":1,\"ref\":\"1@$n\",\"since\":\"2026-01-01T00:00:00Z\",\"attempts\":$n,\"title\":\"SECRET\"}],\"next\":null}"
  else echo '{"due":[],"next":null}'; fi ;;
hold) echo hold >>asked; rm due; n=$((n + 1)); echo $n >attempts; task held "{\"id\":\"1.$n\"}" ;;
show) if [ -e due ]; then task due null; else task held "{\"id\":\"1.$n\"}"; fi ;;
release) echo release >>asked; touch due; task due null ;;
ask) echo ask >>asked; rm due; task asking null ;;
esac
"#;

/// Senses with one source that nobody ever acknowledges, once `changed`
/// exists.
const SENSES: &str = r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
case $1 in
install) mkdir -p "$3/akasha-senses"; printf -- '---\ndescription: x\n---\n' >"$3/akasha-senses/SKILL.md" ;;
status) echo '{"sources":[{"source":"notes","kind":"markdown"},{"source":"tasks","kind":"task"}],"consumers":[{"consumer":"akasha","acked":4,"waiting":1}]}' ;;
watch)
  [ -e changed ] && echo '{"signal":{"source":"notes","urgent":true}}'
  echo '{"signal":{"source":"tasks","urgent":false}}'
  cat >/dev/null ;;
esac
"#;

struct Lab {
    dir: tempfile::TempDir,
    reflex: Option<Child>,
}

impl Lab {
    fn new(files: &[&str], per_day: u32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let lab = Self { dir, reflex: None };
        for (name, text) in [("akasha-task", TASK), ("akasha-senses", SENSES)] {
            let path = lab.path(name);
            std::fs::write(&path, text).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        for name in files {
            std::fs::write(lab.path(name), "").unwrap();
        }
        std::fs::create_dir_all(lab.path("data/akasha")).unwrap();
        let config = format!(
            r#"{{"version":1,"agent":{{"kind":"pi","program":"/usr/bin/false"}},
                "runs":{{"retry":"0s","attempts":2,"limit":"1s","per_day":{per_day}}}}}"#
        );
        std::fs::write(lab.path("data/akasha/config.json"), config).unwrap();
        lab
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn command(&self, arg: &str) -> Command {
        let mut command = Command::new(AKASHA);
        command
            .arg(arg)
            .env("AKASHA_DATA", self.path("data"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.dir.path().display()),
            )
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn start(mut self) -> Self {
        let reflex = self.command("reflex").stdout(Stdio::null()).spawn();
        self.reflex = Some(reflex.unwrap());
        self
    }

    fn status(&self) -> Value {
        let Output { stdout, .. } = self.command("status").output().unwrap();
        serde_json::from_slice(&stdout).unwrap()
    }

    fn until(&self, what: impl Fn(&Value) -> bool) -> Value {
        let patience = Instant::now() + Duration::from_secs(30);
        loop {
            let status = self.status();
            if what(&status) {
                return status;
            }
            assert!(Instant::now() < patience, "{status:#}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn asked(&self) -> Vec<String> {
        let asked = std::fs::read_to_string(self.path("asked")).unwrap_or_default();
        asked.lines().map(String::from).collect()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        if let Some(reflex) = &mut self.reflex {
            let _ = reflex.kill();
            let _ = reflex.wait();
        }
    }
}

#[test]
fn a_task_that_does_not_move_is_left_to_the_person() {
    let lab = Lab::new(&["due"], 10).start();
    lab.until(|_| lab.asked().last().is_some_and(|last| last == "ask"));
    assert_eq!(lab.asked(), ["hold", "release", "hold", "release", "ask"]);
    let status = lab.until(|status| status["waiting"] == Value::Array(Vec::new()));
    assert_eq!(status["today"]["runs"], 2);
    assert_eq!(status["latest"][0]["outcome"], "failed");
    assert!(!status.to_string().contains("SECRET"));
}

#[test]
fn changes_that_nobody_handles_do_not_start_runs_for_ever() {
    let mut lab = Lab::new(&["changed"], 10).start();
    let given_up = |status: &Value| status["waiting"][0]["why"] == "given_up";
    let status = lab.until(given_up);
    assert_eq!(
        status["waiting"][0]["sources"],
        serde_json::json!(["notes"])
    );
    assert_eq!(status["today"]["runs"], 2);

    // The person may have mended something, so a restart tries once more,
    // and not as often as at first.
    let mut first = lab.reflex.take().unwrap();
    first.kill().unwrap();
    first.wait().unwrap();
    let lab = lab.start();
    let status = lab.until(|status| given_up(status) && status["today"]["runs"] != 2);
    assert_eq!(status["today"]["runs"], 3);
}

#[test]
fn a_component_that_does_not_answer_does_not_hold_a_run_up() {
    let lab = Lab::new(&["due", "hang"], 10).start();
    lab.until(|_| lab.asked().last().is_some_and(|last| last == "ask"));
    assert_eq!(lab.status()["latest"][0]["outcome"], "failed");
}

#[test]
fn nothing_starts_when_nothing_waits() {
    let lab = Lab::new(&[], 10).start();
    lab.until(|status| status["watching"] == true);
    std::thread::sleep(Duration::from_secs(1));
    let status = lab.status();
    assert_eq!(status["today"]["runs"], 0);
    assert_eq!(status["problems"], serde_json::json!({}));
}

#[test]
fn the_limit_of_the_day_holds_across_a_restart() {
    let mut lab = Lab::new(&["due"], 1).start();
    let waits = |status: &Value| status["waiting"][0]["why"] == "daily_limit";
    lab.until(waits);
    let mut first = lab.reflex.take().unwrap();
    first.kill().unwrap();
    first.wait().unwrap();
    assert_eq!(lab.status()["reflex"], Value::Null);
    let lab = lab.start();
    assert_eq!(lab.until(waits)["today"]["runs"], 1);
}

#[test]
fn a_second_reflex_does_not_start() {
    let lab = Lab::new(&[], 10).start();
    lab.until(|status| status["reflex"] != Value::Null);
    let out = lab.command("reflex").output().unwrap();
    let answer: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(answer["error"]["code"], "already_running");
    assert!(!out.status.success());
}
