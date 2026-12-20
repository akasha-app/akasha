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
use crate::config::{Agent, AgentKind, Config};
use crate::error::{Error, Result};
use crate::others::Others;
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
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
pub use bubblewrap::inside;

/// What the components write below the shared root, besides the documents of
/// Archive.
const DATA: [&str; 5] = [
    "task",
    "cortex",
    "archive-index",
    "archive-state",
    "archive-records",
];

/// What they only read there. The person installs it, and it is loaded by the
/// commands they start unconfined.
const INSTALLED: &str = "archive-models";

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
    /// Where the agent works, one of the folders that are opened.
    pub work: PathBuf,
    pub read: Vec<PathBuf>,
    /// Folders to read and write. They cannot be moved away themselves.
    pub write: Vec<PathBuf>,
    /// What stays read-only inside them.
    pub protect: Vec<PathBuf>,
    /// The run's own temporary folder, also writable.
    pub tmp: PathBuf,
    /// A folder with the entrance to Gate that belongs to this run.
    #[serde(default)]
    pub gate: Option<PathBuf>,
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
        gate: Option<PathBuf>,
        door: Door,
        record: PathBuf,
    ) -> Result<Self> {
        let agent = &config.models.secretary;
        let state = places.agent(agent.kind);
        let mut read = program::own()?.reads;
        read.extend(program::find(&agent.program())?.reads);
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
        let installed = places.root().join(INSTALLED);
        if installed.is_dir() {
            read.extend(program::links(&installed));
            read.push(installed.canonicalize()?);
        }
        let archive = std::env::var_os("AKASHA_ARCHIVE").map(PathBuf::from);
        for folder in data(places, archive)?.iter().chain(&config.folders.write) {
            // The person may keep one elsewhere and leave a link here, or
            // have told a component the way through a link.
            read.extend(program::links(folder));
            write.push(existing(folder)?);
        }

        let mut protect = settings(agent.kind, &state);
        if let Some(others) = Others::read(places)? {
            // Covered as well, since one can lie inside a folder that is
            // opened for writing.
            let others = others.open(places)?;
            read.push(places.others());
            read.extend(others.iter().cloned());
            protect.extend(others);
        }

        let policy = Self {
            work,
            read,
            write,
            protect,
            tmp: tmp.canonicalize()?,
            gate,
            door,
            record,
        };
        policy.keep_closed(&closed(places))?;
        Ok(policy)
    }

    /// What a role that only answers may touch: its program and its login.
    pub fn of_answer(
        places: &Places,
        agent: &Agent,
        work: &Path,
        tmp: &Path,
        door: Door,
        record: PathBuf,
    ) -> Result<Self> {
        let state = places.agent(agent.kind);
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
            gate: None,
            door,
            record,
        };
        policy.keep_closed(&closed(places))?;
        Ok(policy)
    }

    /// Refuses a policy that opens one of `closed`.
    fn keep_closed(&self, closed: &[PathBuf]) -> Result<()> {
        let opened = |path: &&PathBuf| closed.iter().any(|closed| closed.starts_with(path));
        // A link to read opens itself alone and not what it leads to.
        let read = self.read.iter().filter(|path| !path.is_symlink());
        match read.chain(&self.write).find(opened) {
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
    closed.extend(std::env::home_dir());
    closed.extend(Places::gate());
    let settled = closed.iter().filter_map(|path| path.canonicalize().ok());
    let settled: Vec<PathBuf> = settled.collect();
    closed.extend(settled);
    closed
}

/// The folders of the components. Those that are missing are created, since a
/// confined component cannot do it.
fn data(places: &Places, archive: Option<PathBuf>) -> Result<Vec<PathBuf>> {
    let root = places.root();
    let missing = |folder: &Path| folder.symlink_metadata().is_err();
    let archive = match archive {
        // It may lie on a disk that is away, so it is never created.
        Some(folder) => existing(&folder).map(|_| folder)?,
        None => {
            let folder = root.join("archive");
            let known = std::fs::read_dir(root.join("archive-index"));
            if missing(&folder) && known.is_ok_and(|mut known| known.next().is_some()) {
                return Err(Error::configuration(
                    "Archive was used with a folder elsewhere; set AKASHA_ARCHIVE where Akasha is started, or create the folder archive in the data root",
                ));
            }
            folder
        }
    };
    let mut folders = DATA.map(|name| root.join(name)).to_vec();
    folders.push(archive);
    for folder in folders.iter().filter(|folder| missing(folder)) {
        make_private(folder)?;
    }
    // Finds a link whose end is away.
    for folder in &folders {
        existing(folder)?;
    }
    Ok(folders)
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
            gate: None,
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

    #[test]
    fn a_link_around_something_closed_opens_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(dir.join("real/me")).unwrap();
        std::os::unix::fs::symlink("real", dir.join("home")).unwrap();
        let closed = [dir.join("home/me"), dir.join("real/me")];
        let opens = |folder: &str| {
            let folder = dir.join(folder);
            policy(&[folder.to_str().unwrap()], &[]).keep_closed(&closed)
        };
        assert!(opens("home").is_ok());
        assert!(opens("real").is_err());
    }

    fn places() -> (tempfile::TempDir, Places, Config) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let config = Config::parse(
            br#"{"version":1,"models":{"secretary":{"kind":"claude","program":"/bin/sh"}}}"#,
        )
        .unwrap();
        (dir, places, config)
    }

    #[test]
    fn a_run_may_change_neither_its_limits_nor_what_a_later_run_loads() {
        let (dir, places, config) = places();
        for folder in ["data/task", "data/other", "data/cortex", "home"] {
            std::fs::create_dir(dir.path().join(folder)).unwrap();
        }
        let home = dir.path().join("home").canonicalize().unwrap();
        let others = format!(
            r#"{{"version":1,"name":"work","read":{{"home":{{"cortex":"{}"}}}}}}"#,
            home.display()
        );
        std::fs::write(places.others(), others).unwrap();
        let work = places.work().join("items");
        prepare(&places, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let policy =
            Policy::of_run(&places, &config, &work, tmp.path(), None, door, "/r".into()).unwrap();

        let writes = |path: &Path| policy.write.iter().any(|folder| path.starts_with(folder));
        assert!(writes(&work));
        assert!(writes(&places.root().join("task")));
        assert!(!writes(&places.config()));
        assert!(!writes(&places.sources()));
        assert!(!writes(&places.inbox()));
        assert!(!writes(&places.others()));
        assert!(!writes(&home));
        assert!(policy.read.contains(&home) && policy.read.contains(&places.others()));
        assert!(
            policy.protect.contains(&home),
            "also inside a folder to write"
        );
        assert!(!writes(&places.records()));
        assert!(!writes(&places.runs()));
        assert!(!writes(&places.root().join("other")));
        let state = places.agent(AgentKind::Claude);
        assert!(policy.protect.contains(&state.join("settings.json")));
        for path in settings(AgentKind::Claude, &state) {
            assert!(path.exists(), "{}", path.display());
        }
    }

    #[test]
    fn a_component_finds_its_folders_before_its_first_start() {
        use std::os::unix::fs::PermissionsExt;
        let (_dir, places, _) = places();
        let root = places.root();
        let open = data(&places, None).unwrap();
        for name in [
            "task",
            "cortex",
            "archive",
            "archive-index",
            "archive-state",
            "archive-records",
        ] {
            let folder = root.join(name);
            assert!(open.contains(&folder), "{name}");
            let mode = folder.metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "{name}");
        }
        assert!(data(&places, None).is_ok(), "also at the next start");
    }

    #[test]
    fn no_second_archive_is_begun_where_the_first_is_out_of_sight() {
        let (dir, places, _) = places();
        let root = places.root();
        let begun = || root.join("archive").exists();

        let away = dir.path().join("away");
        assert!(data(&places, Some(away.clone())).is_err());
        assert!(!away.exists() && !begun());

        std::fs::create_dir(&away).unwrap();
        assert!(data(&places, Some(away.clone())).unwrap().contains(&away));
        assert!(!begun());

        // What Archive leaves here once it was used with the folder above.
        std::fs::create_dir(root.join("archive-index/of-away")).unwrap();
        assert!(matches!(data(&places, None), Err(Error::Configuration(_))));
        assert!(!begun());
        std::fs::create_dir(root.join("archive")).unwrap();
        assert!(data(&places, None).is_ok());

        std::fs::remove_dir(root.join("cortex")).unwrap();
        std::os::unix::fs::symlink(dir.path().join("gone"), root.join("cortex")).unwrap();
        assert!(
            data(&places, None).is_err(),
            "a link to a disk that is away"
        );
    }

    #[test]
    fn a_folder_the_person_names_is_also_reached_through_its_link() {
        let (dir, places, mut config) = places();
        let dir = dir.path().canonicalize().unwrap();
        std::fs::create_dir(dir.join("real")).unwrap();
        std::fs::create_dir_all(places.root().join("archive-models")).unwrap();
        std::os::unix::fs::symlink("real", dir.join("link")).unwrap();
        config.folders.write = vec![dir.join("link")];
        let work = places.work().join("items");
        prepare(&places, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let door = Door::Port(1);
        let policy =
            Policy::of_run(&places, &config, &work, tmp.path(), None, door, "/r".into()).unwrap();
        assert!(policy.write.contains(&dir.join("real")));
        assert!(policy.read.contains(&dir.join("link")));
        let models = places.root().join("archive-models");
        assert!(policy.read.contains(&models) && !policy.write.contains(&models));
    }

    #[test]
    fn a_role_that_only_answers_gets_its_login_alone() {
        let (_dir, places, config) = places();
        std::fs::create_dir(places.root().join("task")).unwrap();
        let work = places.work().join("triage");
        prepare(&places, AgentKind::Claude, &work).unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let agent = &config.models.secretary;
        let door = Door::Port(1);
        let policy =
            Policy::of_answer(&places, agent, &work, tmp.path(), door, "/r".into()).unwrap();
        assert_eq!(policy.write, [places.agent(AgentKind::Claude)]);
        let reads = |path: &Path| policy.read.iter().any(|opened| path.starts_with(opened));
        assert!(reads(&work) && !reads(&places.root().join("task")));
    }

    #[test]
    fn settings_the_person_wrote_are_kept() {
        let (_dir, places, _) = places();
        let work = places.work().join("items");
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
