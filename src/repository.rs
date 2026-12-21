//! The person's folders that a run may write in, each kept in jj or Git, and
//! what Akasha records of them around a run so that nothing a run overwrote
//! is lost.

use crate::components::answer;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::places::Places;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long one command of jj or Git may take.
const PATIENCE: Duration = Duration::from_secs(120);

/// Who the commits of Git are by, which are Akasha's records and no work of
/// the person's.
const AUTHOR: (&str, &str) = ("Akasha", "akasha@localhost");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Repository {
    /// The folder that holds `.jj`.
    Jj(PathBuf),
    /// The folder that holds `.git`.
    Git(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Before,
    After,
}

impl Moment {
    fn name(self) -> &'static str {
        match self {
            Self::Before => "before",
            Self::After => "after",
        }
    }
}

impl Repository {
    /// What keeps the folder. jj comes first where both do, as it records the
    /// working copy by itself.
    pub fn of(folder: &Path) -> Option<Self> {
        let folder = folder.canonicalize().ok()?;
        folder.ancestors().find_map(|dir| {
            if dir.join(".jj").is_dir() {
                Some(Self::Jj(dir.to_owned()))
            } else if dir.join(".git").exists() {
                Some(Self::Git(dir.to_owned()))
            } else {
                None
            }
        })
    }

    /// Records the folder with what nobody committed. Nothing the person
    /// works with moves: no branch, no index, no checkout.
    pub fn record(&self, run: i64, moment: Moment) -> Result<()> {
        match self {
            Self::Jj(top) => {
                let mut jj = Command::new("jj");
                jj.arg("--repository").arg(top).args(["util", "snapshot"]);
                ran(jj, "jj util snapshot").map(drop)
            }
            Self::Git(top) => record_in_git(top, run, moment),
        }
    }
}

/// The ref of Akasha's own that keeps what a run found or left in Git.
pub fn reference(run: i64, moment: Moment) -> String {
    format!("refs/akasha/runs/{run}/{}", moment.name())
}

/// Refuses a folder to write in that nothing would let the person bring
/// back.
pub fn check(folders: &[PathBuf]) -> Result<()> {
    if folders
        .iter()
        .all(|folder| Repository::of(folder).is_some())
    {
        return Ok(());
    }
    Err(Error::configuration(
        "every folder in folders.write must lie in a jj or Git repository",
    ))
}

/// Records each folder a run of the secretary may write in. One that cannot
/// be recorded is told in the log, and the run goes on.
pub fn record_all(places: &Places, run: i64, moment: Moment) {
    let Ok(config) = Config::read(&places.config()) else {
        // The run fails on the same settings before it touches anything.
        return;
    };
    for error in record_folders(&config.folders.write, run, moment) {
        eprintln!(
            "akasha: a folder to write in was not recorded {}: {error}",
            moment.name()
        );
    }
}

fn record_folders(folders: &[PathBuf], run: i64, moment: Moment) -> Vec<Error> {
    let mut failed = Vec::new();
    let mut recorded = Vec::new();
    for folder in folders {
        let Some(repository) = Repository::of(folder) else {
            failed.push(Error::configuration(
                "a folder to write in lies in no repository",
            ));
            continue;
        };
        if recorded.contains(&repository) {
            continue;
        }
        if let Err(error) = repository.record(run, moment) {
            failed.push(error);
        }
        recorded.push(repository);
    }
    failed
}

fn record_in_git(top: &Path, run: i64, moment: Moment) -> Result<()> {
    let git = |args: &[&str]| {
        let mut command = Command::new("git");
        command.arg("-C").arg(top).args(args);
        command
    };
    let head = git(&["rev-parse", "--verify", "-q", "HEAD^{commit}"]);
    let parent = ran(head, "git rev-parse").ok();
    let scratch = tempfile::tempdir()?;
    let index = scratch.path().join("index");
    // A copy keeps what Git knows of each file, so that the files nobody
    // changed are not read again.
    let own = ran(git(&["rev-parse", "--git-path", "index"]), "git rev-parse")?;
    let own = top.join(own);
    if own.is_file() {
        std::fs::copy(own, &index)?;
    }
    let mut add = git(&["add", "--all"]);
    add.env("GIT_INDEX_FILE", &index);
    ran(add, "git add")?;
    let mut write = git(&["write-tree"]);
    write.env("GIT_INDEX_FILE", &index);
    let tree = ran(write, "git write-tree")?;
    let message = format!("akasha: run {run}, {}", moment.name());
    let mut commit = git(&["commit-tree", "--no-gpg-sign", &tree, "-m", &message]);
    if let Some(parent) = &parent {
        commit.args(["-p", parent]);
    }
    for who in ["AUTHOR", "COMMITTER"] {
        commit.env(format!("GIT_{who}_NAME"), AUTHOR.0);
        commit.env(format!("GIT_{who}_EMAIL"), AUTHOR.1);
    }
    let commit = ran(commit, "git commit-tree")?;
    let update = git(&["update-ref", &reference(run, moment), &commit]);
    ran(update, "git update-ref").map(drop)
}

/// What the command printed, once it ended well.
fn ran(mut command: Command, name: &str) -> Result<String> {
    let failed = |code: &str| Error::Component {
        command: name.into(),
        code: code.into(),
    };
    // What `akasha serve` was started with must not lead Git elsewhere.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed("not_installed"))?;
    let (well, out) = answer(child, "", PATIENCE).ok_or_else(|| failed("no_answer"))?;
    if !well {
        return Err(failed("failed"));
    }
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) -> String {
        let out = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=A", "-c", "user.email=a@example.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    fn repository() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap().join("studio");
        std::fs::create_dir(&top).unwrap();
        git(&top, &["init", "-q", "-b", "main"]);
        std::fs::write(top.join("plan.md"), "Proofs on Friday.\n").unwrap();
        git(&top, &["add", "plan.md"]);
        git(&top, &["commit", "-q", "-m", "plan"]);
        (dir, top)
    }

    #[test]
    fn a_folder_kept_by_neither_has_no_repository_and_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Repository::of(dir.path()), None);
        let refused = check(&[dir.path().to_owned()]).unwrap_err();
        assert!(!refused.to_string().contains(dir.path().to_str().unwrap()));
        assert!(check(&[]).is_ok());
    }

    #[test]
    fn a_folder_below_the_top_belongs_to_the_repository_above() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(top.join(".git")).unwrap();
        std::fs::create_dir_all(top.join("notes/winter")).unwrap();
        let below = top.join("notes/winter");
        assert_eq!(Repository::of(&below), Some(Repository::Git(top)));
        assert!(check(&[below]).is_ok());
    }

    #[test]
    fn jj_comes_first_where_both_keep_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        for kept in [".git", ".jj"] {
            std::fs::create_dir(top.join(kept)).unwrap();
        }
        assert_eq!(Repository::of(&top), Some(Repository::Jj(top)));
    }

    #[test]
    fn git_keeps_what_nobody_committed_under_a_ref_of_akashas_own() {
        let (_dir, top) = repository();
        std::fs::write(top.join("plan.md"), "Proofs on Thursday.\n").unwrap();
        std::fs::write(top.join("new.md"), "Blue paper.\n").unwrap();
        let status = git(&top, &["status", "--porcelain"]);
        let head = git(&top, &["rev-parse", "HEAD"]);
        let branches = git(&top, &["branch", "--list"]);

        Repository::Git(top.clone())
            .record(7, Moment::Before)
            .unwrap();

        let kept = |file: &str| {
            git(
                &top,
                &["show", &format!("refs/akasha/runs/7/before:{file}")],
            )
        };
        assert_eq!(kept("plan.md"), "Proofs on Thursday.\n");
        assert_eq!(kept("new.md"), "Blue paper.\n");
        let parent = git(&top, &["rev-parse", "refs/akasha/runs/7/before^"]);
        assert_eq!(parent, head);
        assert_eq!(git(&top, &["status", "--porcelain"]), status);
        assert_eq!(git(&top, &["rev-parse", "HEAD"]), head);
        assert_eq!(git(&top, &["branch", "--list"]), branches);
    }

    #[test]
    fn git_keeps_a_folder_before_its_first_commit() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        git(&top, &["init", "-q"]);
        std::fs::write(top.join("first.md"), "x\n").unwrap();
        Repository::Git(top.clone())
            .record(3, Moment::After)
            .unwrap();
        let kept = git(&top, &["show", "refs/akasha/runs/3/after:first.md"]);
        assert_eq!(kept, "x\n");
    }

    #[test]
    fn jj_keeps_the_working_copy_in_its_operation_log() {
        if Command::new("jj").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let jj = |args: &[&str]| {
            let out = Command::new("jj")
                .arg("--repository")
                .arg(&top)
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "jj {args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        let init = Command::new("jj")
            .args(["git", "init"])
            .arg(&top)
            .output()
            .unwrap();
        assert!(init.status.success(), "{init:?}");
        std::fs::write(top.join("plan.md"), "Proofs on Friday.\n").unwrap();

        Repository::Jj(top.clone())
            .record(1, Moment::Before)
            .unwrap();

        let ignore = "--ignore-working-copy";
        assert_eq!(
            jj(&[ignore, "file", "show", "-r", "@", "root:plan.md"]),
            "Proofs on Friday.\n"
        );
    }

    #[test]
    fn each_repository_is_recorded_once_and_a_failure_stops_none_of_the_rest() {
        let (_dir, top) = repository();
        std::fs::create_dir(top.join("notes")).unwrap();
        let broken = tempfile::tempdir().unwrap();
        std::fs::create_dir(broken.path().join(".git")).unwrap();
        let folders = [broken.path().to_owned(), top.join("notes"), top.clone()];

        let failed = record_folders(&folders, 9, Moment::After);

        assert_eq!(failed.len(), 1);
        assert!(
            !failed[0]
                .to_string()
                .contains(broken.path().to_str().unwrap())
        );
        git(&top, &["rev-parse", "--verify", "refs/akasha/runs/9/after"]);
        let all = git(&top, &["for-each-ref", "refs/akasha"]);
        assert_eq!(all.lines().count(), 1);
    }
}
