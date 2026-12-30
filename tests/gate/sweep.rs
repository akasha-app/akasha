//! Removes what the tests leave, once they are over.

use crate::run::is_given_up;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

const PAUSE: Duration = Duration::from_millis(100);
/// How often it has to be gone in a row, since a run writes until it notices
/// that the tests are over.
const GONE: u32 = 10;

#[expect(
    clippy::zombie_processes,
    reason = "it goes on after this process, which therefore cannot wait for it"
)]
pub fn after_this(all: &Path) {
    Command::new(std::env::current_exe().unwrap())
        .arg("__sweep")
        .arg(all)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
}

#[test]
fn __sweep() {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_none_or(|name| name != "__sweep") {
        return;
    }
    let Some(all) = args.next() else {
        return;
    };
    while !is_given_up() {
        std::thread::sleep(PAUSE);
    }
    let mut gone = 0;
    while gone < GONE {
        match Path::new(&all).exists() {
            true => {
                gone = 0;
                remove(Path::new(&all));
            }
            false => gone += 1,
        }
        std::thread::sleep(PAUSE);
    }
}

/// With the folders Akasha made elsewhere for its runs, which each run links
/// to.
fn remove(all: &Path) {
    for lab in std::fs::read_dir(all).into_iter().flatten().flatten() {
        let runs = std::fs::read_dir(lab.path().join("data/local/runs"));
        for run in runs.into_iter().flatten().flatten() {
            if let Ok(outer) = std::fs::read_link(run.path().join("tmp")) {
                let _ = std::fs::remove_dir_all(outer);
            }
        }
    }
    let _ = std::fs::remove_dir_all(all);
}
