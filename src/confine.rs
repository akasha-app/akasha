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

use crate::components::COMPONENTS;
use crate::config::{Agent, AgentKind, Config, Role};
use crate::error::{Error, Result};
use crate::folders::{self, Folders, WITH_REFERENCES};
use crate::places::{Places, make_private};
use crate::process::{self, Process};
use crate::program;
use crate::proxy::Proxy;
use crate::repository;
use crate::run::address_of_gate;
use crate::tasks::GATE;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
pub use bubblewrap::inside;

/// How the agent reaches the proxy: by a port where it shares this machine's
/// network, by a socket file where it has a network of its own.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Door {
    Port(u16),
    Socket(PathBuf),
}

impl Door {
    /// Where the agent finds the proxy on its own computer.
    pub fn port(&self) -> u16 {
        system::port(self)
    }
}

/// What one run may touch. Everything else is closed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Policy {
    /// Where the agent works, one of the folders that are opened.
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
        let agent = &config.models.secretary;
        let state = places.agent(Role::Secretary, agent.kind);
        let mut read = program::own()?.reads;
        read.extend(program::find(&agent.program())?.reads);
        for name in COMPONENTS {
            if let Ok(found) = program::find(Path::new(name)) {
                read.extend(found.reads);
            }
        }
        for folder in &config.folders.read {
            read.push(existing(folder, "folders.read")?);
        }

        let work = work.canonicalize()?;
        let mut write = vec![work.clone(), state.canonicalize()?];
        let mut protect = settings(agent.kind, &state);
        let mut data = vec![places.tasks()];
        // Inside, `akasha task` could not.
        make_private(&data[0])?;
        read.push(places.config());
        for component in WITH_REFERENCES {
            let folders = Folders::of(places, component)?;
            let own = places.component(component);
            data.extend([folders.data, own.join("cache"), own.join("local")]);
            // A model that a run could change would be loaded by the next one.
            let models = own.join("cache/models");
            if own.join("cache").is_dir() {
                // One that is missing could not be closed to a run.
                make_private(&models)?;
            }
            for path in [models, folders::settings(places, component)] {
                if path.exists() {
                    protect.push(path.clone());
                    read.push(path);
                }
            }
            for reference in folders.references.values() {
                // Covered as well, since one can lie inside a folder that is
                // opened for writing. One on a disk that is away is left out,
                // as the component does.
                if let Ok(real) = reference.canonicalize() {
                    read.extend(program::links(reference));
                    read.push(real.clone());
                    protect.push(real);
                }
            }
        }
        for folder in data.into_iter().filter(|folder| folder.is_dir()) {
            read.extend(program::links(&folder));
            write.push(folder.canonicalize()?);
        }
        repository::check(&config.folders.write)?;
        for folder in &config.folders.write {
            // A component may have been told the way through a link.
            read.extend(program::links(folder));
            write.push(existing(folder, "folders.write")?);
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
        policy.keep_closed(&Closed::of(places))?;
        // Not among what is closed to every role, since those that judge open
        // their own state in there.
        if let Ok(judges) = places.judges().canonicalize() {
            let mut opened = policy.read.iter().chain(&policy.write);
            if opened.any(|path| path.starts_with(&judges)) {
                return Err(Error::configuration(
                    "a folder that is opened to the agent belongs to the agents that judge",
                ));
            }
        }
        Ok(policy)
    }

    /// What a role that only answers may touch: its program and its login.
    pub fn of_answer(
        places: &Places,
        role: Role,
        agent: &Agent,
        work: &Path,
        tmp: &Path,
        door: Door,
        record: PathBuf,
    ) -> Result<Self> {
        let state = places.agent(role, agent.kind);
        let work = work.canonicalize()?;
        let mut read = vec![work.clone()];
        read.extend(program::own()?.reads);
        read.extend(program::find(&agent.program())?.reads);
        let policy = Self {
            work,
            read,
            write: vec![state.canonicalize()?],
            protect: settings(agent.kind, &state),
            tmp: tmp.canonicalize()?,
            door,
            record,
        };
        policy.keep_closed(&Closed::of(places))?;
        Ok(policy)
    }

    /// Refuses a policy that opens one of `closed`.
    fn keep_closed(&self, closed: &Closed) -> Result<()> {
        let holds =
            |path: &Path, closed: &[PathBuf]| closed.iter().any(|one| one.starts_with(path));
        // A link to read opens itself alone and not what it leads to.
        let mut read = self.read.iter().filter(|path| !path.is_symlink());
        let mut write = self.write.iter();
        if read.any(|path| holds(path, &closed.to_both))
            || write.any(|path| holds(path, &closed.to_both) || holds(path, &closed.to_writing))
        {
            return Err(Error::configuration(
                "a folder that is opened to the agent holds the home directory, the limits of Akasha or the keys of Gate",
            ));
        }
        Ok(())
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
            quoted(&program::own()?.path)?,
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
            // Claude Code puts the output of its commands elsewhere otherwise.
            .env("CLAUDE_CODE_TMPDIR", &self.tmp)
            // zsh puts here-documents elsewhere otherwise.
            .env("TMPPREFIX", self.tmp.join("zsh"))
            .env("NODE_USE_ENV_PROXY", "1");
        let proxy = format!("http://127.0.0.1:{}", self.door.port());
        for name in ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"] {
            confined.env(name, &proxy);
        }
        confined.env(GATE, address_of_gate(self.door.port()));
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
pub fn strays(tmp: &Path) -> Vec<Process> {
    system::strays(tmp)
}

/// Ends the strays, and those they started while they were being ended.
pub fn end_strays(tmp: &Path) {
    let patience = Instant::now() + Duration::from_secs(10);
    loop {
        let left = strays(tmp);
        if left.is_empty() || Instant::now() >= patience {
            return;
        }
        process::end(&left);
    }
}

/// Opens the proxy the way this system's confinement reaches it.
pub async fn open(proxy: &Proxy, dir: &Path) -> Result<Door> {
    let door = if cfg!(target_os = "linux") {
        let socket = dir.join("proxy.sock");
        proxy.listen_at(&socket)?;
        Door::Socket(socket)
    } else {
        Door::Port(proxy.listen().await?)
    };
    proxy.is_known_as(door.port());
    Ok(door)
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
pub fn prepare(places: &Places, role: Role, kind: AgentKind, work: &Path) -> Result<()> {
    make_private(work)?;
    let state = places.agent(role, kind);
    make_private(&state)?;
    for path in settings(kind, &state) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Not looked for first: a run and a question to another role often
        // start together with the same kind of agent, and what one found
        // missing the other may make in between.
        let made = match name.rsplit_once('.').map(|(_, extension)| extension) {
            _ if name == INSTEAD_OF_AGENTS => std::fs::create_dir(&path),
            Some("json") if name == "models.json" => create_new(&path, "{\"providers\":{}}\n"),
            Some("json") => create_new(&path, "{}\n"),
            Some(_) => create_new(&path, ""),
            None => std::fs::create_dir(&path),
        };
        match made {
            Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
                return Err(error.into());
            }
            _ => {}
        }
    }
    Ok(())
}

/// Writes a file that does not exist yet, and leaves one that does as it is.
fn create_new(path: &Path, text: &str) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(text.as_bytes())
}

/// Pi reads this file in the place of `AGENTS.md`, also when it is empty. It
/// passes over a folder of the name.
const INSTEAD_OF_AGENTS: &str = "AGENTS.override.md";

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
            INSTEAD_OF_AGENTS,
            "CLAUDE.md",
            "SYSTEM.md",
            "APPEND_SYSTEM.md",
            "mcp.json",
            "trust.json",
            "extensions",
            "skills",
            "prompts",
            "themes",
            "bin",
            // Where it keeps the packages that its settings name.
            "npm",
            "git",
        ],
    };
    names.iter().map(|name| state.join(name)).collect()
}

/// What no folder that is opened may hold.
struct Closed {
    to_both: Vec<PathBuf>,
    /// What the person set. It says what is opened.
    to_writing: Vec<PathBuf>,
}

impl Closed {
    fn of(places: &Places) -> Self {
        let mut to_both = vec![
            places.variables(),
            places.rules(),
            places.policy(),
            places.consent(),
            places.attention(),
            places.reports(),
            places.inbox(),
            places.crew(),
            places.journal(),
            places.records(),
            places.web(),
            places.runs(),
            places.judges(),
            places.component("gate"),
        ];
        to_both.extend(std::env::home_dir());
        to_both.extend(crate::places::home());
        let mut to_writing = vec![places.config()];
        to_writing.extend(WITH_REFERENCES.map(|component| folders::settings(places, component)));
        for closed in [&mut to_both, &mut to_writing] {
            let settled = closed.iter().filter_map(|path| path.canonicalize().ok());
            let settled: Vec<PathBuf> = settled.collect();
            closed.extend(settled);
        }
        Self {
            to_both,
            to_writing,
        }
    }
}

/// The error names the setting and not the folder, whose path is the person's.
fn existing(folder: &Path, setting: &str) -> Result<PathBuf> {
    folder.canonicalize().map_err(|_| {
        Error::configuration(format!(
            "a folder in {setting} cannot be opened to the agent"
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
        let closed = Closed {
            to_both: vec!["/home/me/data/inbox".into()],
            to_writing: vec!["/home/me/data/config.toml".into()],
        };
        for (read, write) in [
            (vec!["/home/me/data"], vec![]),
            (vec![], vec!["/home"]),
            (vec!["/"], vec![]),
            (vec!["/home/me/data/inbox"], vec![]),
            (vec![], vec!["/home/me/data/config.toml"]),
        ] {
            let opened = policy(&read, &write).keep_closed(&closed);
            assert!(matches!(opened, Err(Error::Configuration(_))));
        }
        let beside = policy(
            &["/home/me/dat", "/home/me/data/config.toml"],
            &["/home/me/data/work"],
        );
        assert!(beside.keep_closed(&closed).is_ok());
    }

    /// An errand that could be changed would no longer be what the person
    /// agreed to.
    #[test]
    fn the_person_cannot_open_the_errands_by_mistake() {
        let (_dir, places, _) = places();
        std::fs::write(places.crew(), "").unwrap();
        let errands = places.crew();
        let errands = errands.to_str().unwrap();
        for (read, write) in [(vec![errands], vec![]), (vec![], vec![errands])] {
            let opened = policy(&read, &write).keep_closed(&Closed::of(&places));
            assert!(matches!(opened, Err(Error::Configuration(_))));
        }
    }

    #[test]
    fn a_link_around_something_closed_opens_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("real/me")).unwrap();
        std::os::unix::fs::symlink("real", dir.join("home")).unwrap();
        let closed = Closed {
            to_both: vec![dir.join("home/me"), dir.join("real/me")],
            to_writing: Vec::new(),
        };
        let opens = |folder: &str| {
            let folder = dir.join(folder);
            policy(&[folder.to_str().unwrap()], &[]).keep_closed(&closed)
        };
        assert!(opens("home").is_ok());
        assert!(opens("real").is_err());
    }

    #[test]
    fn a_folder_that_holds_the_variables_through_a_link_is_not_opened() {
        let (dir, places, _) = places();
        let dir = dir.path().canonicalize().unwrap();
        std::fs::create_dir(dir.join("keys")).unwrap();
        std::fs::write(dir.join("keys/env"), "").unwrap();
        std::os::unix::fs::symlink(dir.join("keys/env"), places.variables()).unwrap();
        let folder = dir.join("keys");
        let opened = policy(&[folder.to_str().unwrap()], &[]);
        assert!(opened.keep_closed(&Closed::of(&places)).is_err());
    }

    fn places() -> (tempfile::TempDir, Places, Config) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let config = "models.secretary = { kind = \"claude\", program = \"/bin/sh\" }";
        std::fs::write(places.config(), config).unwrap();
        let config = Config::parse(config).unwrap();
        (dir, places, config)
    }

    #[test]
    fn a_run_may_change_neither_its_limits_nor_what_a_later_run_loads() {
        let (dir, places, config) = places();
        let root = places.root();
        for folder in [
            "data/task",
            "cortex/cache",
            "archive/data",
            "archive/local",
            "gate/data",
            "other",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        let dir = dir.path().canonicalize().unwrap();
        for folder in ["shared", "private"] {
            std::fs::create_dir(dir.join(folder)).unwrap();
        }
        let cortex = format!(
            "data = \"{0}/shared\"\n[references]\nprivate = \"{0}/private\"\naway = \"{0}/away\"",
            dir.display()
        );
        std::fs::write(root.join("cortex/config.toml"), cortex).unwrap();
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let policy =
            Policy::of_run(&places, &config, &work, tmp.path(), door, "/r".into()).unwrap();

        let within = |path: &Path, folders: &[PathBuf]| {
            folders.iter().any(|folder| path.starts_with(folder))
        };
        let writes = |path: &Path| within(path, &policy.write) && !within(path, &policy.protect);
        let reads = |path: &Path| within(path, &policy.read) || within(path, &policy.write);
        for path in [
            work.clone(),
            places.tasks(),
            dir.join("shared"),
            root.join("cortex/cache"),
            root.join("archive/data"),
            root.join("archive/local"),
        ] {
            assert!(writes(&path), "{}", path.display());
        }
        for path in [
            places.config(),
            root.join("cortex/config.toml"),
            root.join("cortex/cache/models"),
            dir.join("private"),
        ] {
            assert!(reads(&path) && !writes(&path), "{}", path.display());
        }
        assert!(
            policy.protect.contains(&dir.join("private")),
            "also inside a folder to write"
        );
        for path in [
            places.variables(),
            places.rules(),
            places.policy(),
            places.consent(),
            places.attention(),
            places.reports(),
            places.inbox(),
            places.crew(),
            places.journal(),
            places.records(),
            places.web(),
            places.runs(),
            root.join("gate/data"),
            root.join("other"),
            dir.join("away"),
        ] {
            assert!(!reads(&path), "{}", path.display());
        }
        // A run that could write beside it could put another in its place, and
        // forget the person's passkeys.
        assert!(!writes(&places.local()));
        let state = places.agent(Role::Secretary, AgentKind::Claude);
        assert!(policy.protect.contains(&state.join("settings.json")));
        for path in settings(AgentKind::Claude, &state) {
            assert!(path.exists(), "{}", path.display());
        }
    }

    #[test]
    fn a_folder_the_person_names_is_also_reached_through_its_link() {
        let (dir, places, mut config) = places();
        let dir = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("real/.git")).unwrap();
        std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
        config.folders.write = vec![dir.join("link")];
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let policy =
            Policy::of_run(&places, &config, &work, tmp.path(), door, "/r".into()).unwrap();
        assert!(policy.write.contains(&dir.join("real")));
        assert!(policy.read.contains(&dir.join("link")));
        assert!(places.tasks().is_dir(), "before the first task");
    }

    #[test]
    fn a_folder_to_write_in_that_no_repository_keeps_is_refused() {
        let (dir, places, mut config) = places();
        let plain = dir.path().canonicalize().unwrap().join("plain");
        std::fs::create_dir(&plain).unwrap();
        config.folders.write = vec![plain];
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let refused = Policy::of_run(&places, &config, &work, tmp.path(), door, "/r".into());
        assert!(matches!(refused, Err(Error::Configuration(_))));
    }

    #[test]
    fn a_folder_that_is_not_there_is_refused_without_its_path() {
        let (dir, places, mut config) = places();
        let gone = dir.path().join("mira-private-letters");
        config.folders.read = vec![gone];
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let refused = Policy::of_run(&places, &config, &work, tmp.path(), door, "/r".into());
        let Err(Error::Configuration(message)) = refused else {
            panic!("a missing folder is a configuration error");
        };
        assert!(message.contains("folders.read"), "{message}");
        assert!(!message.contains("mira"), "{message}");
    }

    #[test]
    fn a_role_that_only_answers_gets_its_login_alone() {
        let (_dir, places, config) = places();
        std::fs::create_dir(places.tasks()).unwrap();
        let work = places.work().join("triage");
        prepare(&places, Role::Triage, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let agent = &config.models.secretary;
        let door = Door::Port(1);
        let role = Role::Triage;
        let policy =
            Policy::of_answer(&places, role, agent, &work, tmp.path(), door, "/r".into()).unwrap();
        assert_eq!(policy.write, [places.agent(role, AgentKind::Claude)]);
        let reads = |path: &Path| policy.read.iter().any(|opened| path.starts_with(opened));
        assert!(reads(&work) && !reads(&places.tasks()));
    }

    #[test]
    fn who_judges_and_the_secretary_reach_nothing_of_each_other() {
        for kind in [AgentKind::Claude, AgentKind::Codex, AgentKind::Pi] {
            let (_dir, places, mut config) = places();
            config.models.secretary.kind = kind;
            let agent = &config.models.secretary;
            let tmp = tempfile::tempdir().unwrap();
            let door = || Door::Port(1);
            let reaches = |policy: &Policy, path: &Path| {
                let mut opened = policy.read.iter().chain(&policy.write);
                opened.any(|opened| path.starts_with(opened) || opened.starts_with(path))
            };
            let run = places.work().join("task-1");
            prepare(&places, Role::Secretary, kind, &run).unwrap();
            let secretary =
                Policy::of_run(&places, &config, &run, tmp.path(), door(), "/r".into()).unwrap();
            let its_state = places.agent(Role::Secretary, kind);
            assert!(reaches(&secretary, &its_state));

            for role in [Role::Triage, Role::Gate] {
                let work = places.work().join(role.name());
                prepare(&places, role, kind, &work).unwrap();
                let state = places.agent(role, kind);
                let policy =
                    Policy::of_answer(&places, role, agent, &work, tmp.path(), door(), "/r".into());
                let policy = policy.unwrap();
                assert!(reaches(&policy, &state));
                for own in [&its_state, &run] {
                    assert!(!reaches(&policy, own), "{kind:?} {role:?}");
                }
                for judges in [&state, &work] {
                    assert!(!reaches(&secretary, judges), "{kind:?} {role:?}");
                }
            }
        }
    }

    #[test]
    fn the_state_of_who_judges_cannot_be_opened_to_the_secretary() {
        let (_dir, places, mut config) = places();
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        prepare(
            &places,
            Role::Gate,
            AgentKind::Codex,
            &places.work().join("gate"),
        )
        .unwrap();
        let state = places.agent(Role::Gate, AgentKind::Codex);
        let inside = state.join("sessions");
        std::fs::create_dir(&inside).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        for folder in [state.parent().unwrap(), &state, &inside] {
            config.folders.read = vec![folder.to_owned()];
            let door = Door::Port(1);
            let opened = Policy::of_run(&places, &config, &work, tmp.path(), door, "/r".into());
            assert!(matches!(opened, Err(Error::Configuration(_))));
        }
    }

    /// `akasha task` asks there, and the proxy says as which run.
    #[test]
    fn the_programs_of_a_run_are_told_where_its_own_proxy_leads_to_gate() {
        let (dir, places, config) = places();
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        let door = match cfg!(target_os = "macos") {
            true => Door::Port(4173),
            false => Door::Socket(dir.path().join("door")),
        };
        let port = door.port();
        let policy = Policy::of_run(&places, &config, &work, dir.path(), door, "/r".into());
        let command = policy.unwrap().command(&["true".into()]).unwrap();
        let told = command
            .get_envs()
            .find(|(name, _)| *name == "AKASHA_GATE_AT");
        let address = format!("http://127.0.0.1:{port}/mcp");
        assert_eq!(told.unwrap().1, Some(std::ffi::OsStr::new(&address)));
    }

    #[test]
    fn what_pi_would_load_next_is_kept_from_a_run_and_hides_nothing() {
        let (_dir, places, _) = places();
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Pi, &work).unwrap();
        let state = places.agent(Role::Secretary, AgentKind::Pi);
        let kept = settings(AgentKind::Pi, &state);
        for name in [
            "mcp.json",
            "trust.json",
            "SYSTEM.md",
            "APPEND_SYSTEM.md",
            "AGENTS.override.md",
            "CLAUDE.md",
            "themes",
            "bin",
            "npm",
            "git",
        ] {
            let path = state.join(name);
            assert!(kept.contains(&path) && path.exists(), "{name}");
        }
        // Pi reads `AGENTS.md` only where this is no file.
        assert!(state.join("AGENTS.override.md").is_dir());
        assert!(state.join("AGENTS.md").is_file());
        for name in ["mcp.json", "trust.json"] {
            assert_eq!(std::fs::read_to_string(state.join(name)).unwrap(), "{}\n");
        }
    }

    #[test]
    fn settings_the_person_wrote_are_kept() {
        let (_dir, places, _) = places();
        let work = places.work().join("items");
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        let settings = places
            .agent(Role::Secretary, AgentKind::Claude)
            .join("settings.json");
        std::fs::write(&settings, "{\"a\":1}").unwrap();
        prepare(&places, Role::Secretary, AgentKind::Claude, &work).unwrap();
        assert_eq!(std::fs::read_to_string(settings).unwrap(), "{\"a\":1}");
    }

    #[test]
    fn runs_that_start_together_prepare_the_same_settings() {
        // A run of the secretary and a question to Triage often begin at the
        // same moment with the same kind of agent.
        for _ in 0..50 {
            let (_dir, places, _) = places();
            let starts = 8;
            let together = std::sync::Barrier::new(starts);
            std::thread::scope(|scope| {
                let prepared: Vec<_> = (0..starts)
                    .map(|n| {
                        let (places, together) = (&places, &together);
                        scope.spawn(move || {
                            let work = places.work().join(format!("w{n}"));
                            together.wait();
                            prepare(places, Role::Secretary, AgentKind::Pi, &work)
                        })
                    })
                    .collect();
                for one in prepared {
                    one.join().unwrap().unwrap();
                }
            });
        }
    }

    #[test]
    fn a_path_cannot_break_out_of_the_wrapper() {
        assert_eq!(
            quoted(Path::new("/a b/$(c)'d")).unwrap(),
            r"'/a b/$(c)'\''d'"
        );
    }
}
