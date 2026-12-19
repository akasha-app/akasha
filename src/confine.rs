//! What one run may touch, and the wrapper that applies it.
//!
//! The wrapper is started in place of the agent, applies the confinement and
//! becomes the agent. Everything is allowed by list: forbidding single paths
//! left a way out each time it was tried, such as renaming a parent folder.

#[cfg(target_os = "linux")]
mod bubblewrap;
#[cfg(target_os = "macos")]
mod seatbelt;

#[cfg(target_os = "linux")]
use bubblewrap as system;
#[cfg(target_os = "macos")]
use seatbelt as system;

use crate::config::{AgentKind, Config};
use crate::error::{Error, Result};
use crate::places::{Places, make_private};
use crate::process::{self, Process};
use crate::program;
use crate::proxy::Proxy;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "linux")]
pub use bubblewrap::inside;

/// The commands of the components, which the agent may run.
pub const COMPONENTS: [&str; 5] = [
    "akasha-senses",
    "akasha-task",
    "akasha-cortex",
    "akasha-archive",
    "akasha-gate",
];

/// What the components keep below the shared root.
const DATA: [&str; 5] = ["senses", "task", "cortex", "archive", "archive-index"];

/// Marks every process of a run with the run's temporary folder.
const RUN: &str = "AKASHA_RUN";

/// How the agent reaches the proxy: by a port where it shares this machine's
/// network, by a socket file where it has a network of its own.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Door {
    Port(u16),
    Socket(PathBuf),
}

/// What one run may touch. Everything else is closed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Policy {
    /// Where the agent works, one of the folders to write.
    pub work: PathBuf,
    pub read: Vec<PathBuf>,
    /// Folders to read and write. They cannot be moved away themselves.
    pub write: Vec<PathBuf>,
    /// What stays read-only inside them.
    pub protect: Vec<PathBuf>,
    /// The run's own temporary folder, also writable.
    pub tmp: PathBuf,
    pub door: Door,
    /// Where each process the wrapper becomes is written down.
    pub record: PathBuf,
}

impl Policy {
    /// What a run in `work` with the temporary folder `tmp` may touch.
    pub fn of_run(
        places: &Places,
        config: &Config,
        work: &Path,
        tmp: &Path,
        door: Door,
        record: PathBuf,
    ) -> Result<Self> {
        let state = places.agent(config.agent.kind);
        let mut read = vec![std::env::current_exe()?];
        read.extend(program::find(&config.agent.program())?.reads);
        for name in COMPONENTS {
            if let Ok(found) = program::find(Path::new(name)) {
                read.extend(found.reads);
            }
        }
        for folder in &config.folders.read {
            read.push(existing(folder)?);
        }

        let work = work.canonicalize()?;
        let mut write = vec![work.clone(), state.canonicalize()?];
        let data = DATA.map(|name| places.root().join(name));
        let archive = std::env::var_os("AKASHA_ARCHIVE").map(PathBuf::from);
        for folder in data
            .into_iter()
            .chain(archive)
            .filter(|folder| folder.is_dir())
        {
            // The person may keep one elsewhere and leave a link here.
            let real = folder.canonicalize()?;
            if real != folder {
                read.push(folder);
            }
            write.push(real);
        }
        for folder in &config.folders.write {
            write.push(existing(folder)?);
        }

        let mut protect = settings(config.agent.kind, &state);
        // Senses runs outside the confinement. Whoever changes its sources
        // has it read any file and hand over the text.
        let senses = places.root().join("senses");
        if senses.is_dir() {
            protect.push(senses.join("sources.json"));
        }

        let policy = Self {
            work,
            read,
            write,
            protect,
            tmp: tmp.canonicalize()?,
            door,
            record,
        };
        policy.keep_closed(&closed(places))?;
        Ok(policy)
    }

    /// Refuses a policy that opens one of `closed`.
    fn keep_closed(&self, closed: &[PathBuf]) -> Result<()> {
        let opened = |path: &&PathBuf| closed.iter().any(|closed| closed.starts_with(path));
        match self.read.iter().chain(&self.write).find(opened) {
            Some(_) => Err(Error::configuration(
                "a folder that is opened to the agent holds the home directory, the limits of Akasha or the keys of Gate",
            )),
            None => Ok(()),
        }
    }

    /// Writes the program to start in place of the agent: it applies this
    /// policy and becomes `agent`.
    pub fn write_wrapper(&self, dir: &Path, agent: &Path) -> Result<PathBuf> {
        let policy = dir.join("policy.json");
        std::fs::write(
            &policy,
            serde_json::to_vec_pretty(self).expect("plain data"),
        )?;
        let script = dir.join("agent");
        // acp-adapter takes one program without arguments.
        let text = format!(
            "#!/bin/sh\nexec {} __confine {} {} \"$@\"\n",
            quoted(&std::env::current_exe()?)?,
            quoted(&policy)?,
            quoted(agent)?,
        );
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o700)
            .open(&script)?
            .write_all(text.as_bytes())?;
        Ok(script)
    }

    /// The command that runs `command` confined.
    pub fn command(&self, command: &[OsString]) -> Result<Command> {
        let mut confined = system::command(self, command)?;
        confined
            .current_dir(&self.work)
            .env("TMPDIR", &self.tmp)
            .env(RUN, &self.tmp)
            // Claude Code puts the output of its commands elsewhere otherwise.
            .env("CLAUDE_CODE_TMPDIR", &self.tmp)
            // zsh puts here-documents elsewhere otherwise.
            .env("TMPPREFIX", self.tmp.join("zsh"))
            .env("NODE_USE_ENV_PROXY", "1");
        let proxy = format!("http://127.0.0.1:{}", system::port(self));
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            confined.env(name, &proxy);
        }
        for name in ["NO_PROXY", "no_proxy", "ALL_PROXY", "all_proxy"] {
            confined.env_remove(name);
        }
        Ok(confined)
    }
}

/// Applies the policy in the file and becomes the command. Returns only when
/// that failed: the agent is never started without its confinement.
pub fn become_confined(policy: &Path, command: &[OsString]) -> Error {
    use std::os::unix::process::CommandExt;
    let prepared = (|| {
        let policy: Policy = serde_json::from_slice(&std::fs::read(policy)?)
            .map_err(|_| Error::NotConfined("its policy cannot be read".into()))?;
        record(&policy.record)?;
        policy.command(command)
    })();
    match prepared {
        Ok(mut confined) => {
            Error::NotConfined(format!("{} did not start", system::NAME) + reason(&confined.exec()))
        }
        Err(error) => error,
    }
}

fn reason(error: &std::io::Error) -> &'static str {
    match error.kind() {
        std::io::ErrorKind::NotFound => " because it is missing",
        _ => "",
    }
}

/// Notes this process, which is about to become the agent.
fn record(path: &Path) -> Result<()> {
    let process = Process::current().ok_or(Error::Io(std::io::ErrorKind::NotFound))?;
    let line = serde_json::to_string(&process).expect("plain data") + "\n";
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(line.as_bytes())?;
    Ok(())
}

/// The processes noted in the file.
pub fn recorded(path: &Path) -> Vec<Process> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// What still runs of the run with the temporary folder `tmp`, although the
/// process that started it ended before it was noted.
///
/// A process that hides its environment is not found. It stays confined, and
/// without the proxy it reaches no network.
pub fn strays(tmp: &Path) -> Vec<Process> {
    process::with_variable(&format!("{RUN}={}", tmp.display()))
}

/// Opens the proxy the way this system's confinement reaches it.
pub async fn open(proxy: &Proxy, dir: &Path) -> Result<Door> {
    if cfg!(target_os = "linux") {
        let socket = dir.join("proxy.sock");
        proxy.listen_at(&socket)?;
        Ok(Door::Socket(socket))
    } else {
        Ok(Door::Port(proxy.listen().await?))
    }
}

/// A temporary folder for one run. Its path is short, since acp-adapter puts
/// sockets into it and the system limits the length of their paths.
pub fn temporary() -> Result<tempfile::TempDir> {
    Ok(tempfile::Builder::new()
        .prefix("akasha-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")?)
}

/// Creates the folders a run needs, and the settings that are protected in
/// them, since a file that does not exist cannot be covered on Linux.
pub fn prepare(places: &Places, kind: AgentKind, work: &Path) -> Result<()> {
    make_private(work)?;
    let state = places.agent(kind);
    make_private(&state)?;
    for path in settings(kind, &state) {
        if path.exists() {
            continue;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match name.rsplit_once('.').map(|(_, extension)| extension) {
            Some("json") if name == "models.json" => std::fs::write(path, "{\"providers\":{}}\n")?,
            Some("json") => std::fs::write(path, "{}\n")?,
            Some(_) => std::fs::write(path, "")?,
            None => std::fs::create_dir(path)?,
        }
    }
    Ok(())
}

/// What the agent would load at its next start and what may name programs or
/// instructions. A run must not leave anything there for a later one.
fn settings(kind: AgentKind, state: &Path) -> Vec<PathBuf> {
    let names: &[&str] = match kind {
        AgentKind::Claude => &[
            "settings.json",
            "CLAUDE.md",
            "hooks",
            "skills",
            "agents",
            "commands",
            "rules",
        ],
        AgentKind::Codex => &["config.toml", "AGENTS.md", "rules", "prompts"],
        AgentKind::Pi => &[
            "settings.json",
            "models.json",
            "AGENTS.md",
            "extensions",
            "skills",
            "prompts",
        ],
    };
    names.iter().map(|name| state.join(name)).collect()
}

/// What no folder that is opened may hold.
fn closed(places: &Places) -> Vec<PathBuf> {
    let mut closed = vec![places.config(), places.records(), places.runs()];
    if let Some(home) = std::env::home_dir() {
        closed.push(home.join(".local/share/akasha-gate"));
        closed.push(home);
    }
    closed.extend(std::env::var_os("AKASHA_GATE_DIR").map(PathBuf::from));
    let settled = closed.iter().filter_map(|path| path.canonicalize().ok());
    let settled: Vec<PathBuf> = settled.collect();
    closed.extend(settled);
    closed
}

fn existing(folder: &Path) -> Result<PathBuf> {
    folder.canonicalize().map_err(|_| {
        Error::configuration(format!(
            "{} cannot be opened to the agent",
            folder.display()
        ))
    })
}

fn quoted(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .ok_or_else(|| Error::configuration("paths must be UTF-8"))?;
    Ok(format!("'{}'", text.replace('\'', r"'\''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(read: &[&str], write: &[&str]) -> Policy {
        Policy {
            work: "/w".into(),
            read: read.iter().map(PathBuf::from).collect(),
            write: write.iter().map(PathBuf::from).collect(),
            protect: Vec::new(),
            tmp: "/tmp/akasha-x".into(),
            door: Door::Port(1),
            record: "/r".into(),
        }
    }

    #[test]
    fn a_folder_that_holds_something_closed_is_refused() {
        let closed = [PathBuf::from("/home/me/data/akasha/config.json")];
        for (read, write) in [
            (vec!["/home/me/data"], vec![]),
            (vec![], vec!["/home"]),
            (vec!["/"], vec![]),
            (vec![], vec!["/home/me/data/akasha/config.json"]),
        ] {
            let opened = policy(&read, &write).keep_closed(&closed);
            assert!(matches!(opened, Err(Error::Configuration(_))));
        }
        let beside = policy(&["/home/me/dat"], &["/home/me/data/akasha/work"]);
        assert!(beside.keep_closed(&closed).is_ok());
    }

    fn places() -> (tempfile::TempDir, Places, Config) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let config =
            Config::parse(br#"{"version":1,"agent":{"kind":"claude","program":"/bin/sh"}}"#)
                .unwrap();
        (dir, places, config)
    }

    #[test]
    fn a_run_may_change_neither_its_limits_nor_what_a_later_run_loads() {
        let (_dir, places, config) = places();
        std::fs::create_dir(places.root().join("senses")).unwrap();
        std::fs::create_dir(places.root().join("other")).unwrap();
        let work = places.work().join("changes");
        prepare(&places, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let policy =
            Policy::of_run(&places, &config, &work, tmp.path(), door, "/r".into()).unwrap();

        let writes = |path: &Path| policy.write.iter().any(|folder| path.starts_with(folder));
        assert!(writes(&work));
        assert!(writes(&places.root().join("senses")));
        assert!(!writes(&places.config()));
        assert!(!writes(&places.records()));
        assert!(!writes(&places.runs()));
        assert!(!writes(&places.root().join("other")));
        let state = places.agent(AgentKind::Claude);
        assert!(policy.protect.contains(&state.join("settings.json")));
        let sources = places.root().join("senses/sources.json");
        assert!(policy.protect.contains(&sources));
        for path in settings(AgentKind::Claude, &state) {
            assert!(path.exists(), "{}", path.display());
        }
    }

    #[test]
    fn settings_the_person_wrote_are_kept() {
        let (_dir, places, _) = places();
        let work = places.work().join("changes");
        prepare(&places, AgentKind::Claude, &work).unwrap();
        let settings = places.agent(AgentKind::Claude).join("settings.json");
        std::fs::write(&settings, "{\"a\":1}").unwrap();
        prepare(&places, AgentKind::Claude, &work).unwrap();
        assert_eq!(std::fs::read_to_string(settings).unwrap(), "{\"a\":1}");
    }

    #[test]
    fn a_path_cannot_break_out_of_the_wrapper() {
        assert_eq!(
            quoted(Path::new("/a b/$(c)'d")).unwrap(),
            r"'/a b/$(c)'\''d'"
        );
    }
}
