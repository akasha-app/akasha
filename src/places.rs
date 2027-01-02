use crate::config::{AgentKind, Role};
use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// Where everything is. Of Akasha's own folders only the work, the agent's
/// state and the tasks are open to the agent; what holds its limits and what
/// it did lies beside them.
#[derive(Clone, Debug)]
pub struct Places {
    root: PathBuf,
}

/// The directory of everything, as the environment names it.
pub fn directory() -> Result<PathBuf> {
    let root = match std::env::var_os("AKASHA_DIR") {
        Some(root) => PathBuf::from(root),
        None => std::env::home_dir()
            .ok_or_else(|| Error::configuration("there is no home directory"))?
            .join(".local/share/akasha"),
    };
    absolute(root)
}

fn absolute(root: PathBuf) -> Result<PathBuf> {
    let wrong = || Error::configuration("AKASHA_DIR must be an absolute directory");
    root.is_absolute().then_some(root).ok_or_else(wrong)
}

/// Names the home directory of the person to a program that is started with
/// another one.
pub const HOME: &str = "AKASHA_HOME";

/// The home directory of the person, which `~` stands for in the settings.
pub fn home() -> Option<PathBuf> {
    let home = std::env::var_os(HOME).map(PathBuf::from);
    home.or_else(std::env::home_dir)
        .filter(|home| home.is_absolute())
}

/// A path as it is written in the settings: absolute, or below the home
/// directory.
pub fn expand(path: &str, home: Option<&Path>) -> Option<PathBuf> {
    match path.strip_prefix("~/") {
        Some(rest) => Some(home?.join(rest)),
        None => Some(PathBuf::from(path)).filter(|path| path.is_absolute()),
    }
}

impl Places {
    /// The places the environment names.
    pub fn from_env() -> Result<Self> {
        Self::at(directory()?)
    }

    pub fn at(root: impl Into<PathBuf>) -> Result<Self> {
        let root = absolute(root.into())?;
        for folder in ["", "data", "local"] {
            make_private(&root.join(folder))?;
        }
        // Both confinements compare paths after following links.
        Ok(Self {
            root: root.canonicalize()?,
        })
    }

    /// The directory all components share.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of another component.
    pub fn component(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn config(&self) -> PathBuf {
        config(&self.root)
    }

    /// What the person lets pass in advance, and what they forbid.
    pub fn rules(&self) -> PathBuf {
        self.root.join("rules.toml")
    }

    /// What the person tells the model that judges actions.
    pub fn policy(&self) -> PathBuf {
        self.root.join("policy.md")
    }

    /// The actions that were asked about, and what they rest on.
    pub fn consent(&self) -> PathBuf {
        self.root.join("data/consent.sqlite3")
    }

    /// What the person was told of, and what they set aside.
    pub fn attention(&self) -> PathBuf {
        self.root.join("data/attention.sqlite3")
    }

    /// The reports and daily reports that were written.
    pub fn reports(&self) -> PathBuf {
        self.root.join("data/reports.sqlite3")
    }

    /// The variables the person sets for the agents, with their tokens.
    pub fn variables(&self) -> PathBuf {
        self.root.join(".env")
    }

    pub fn inbox(&self) -> PathBuf {
        self.root.join("data/inbox.sqlite3")
    }

    pub fn journal(&self) -> PathBuf {
        self.root.join("data/journal.sqlite3")
    }

    pub fn tasks(&self) -> PathBuf {
        tasks(&self.root)
    }

    /// What means something on this computer alone.
    pub fn local(&self) -> PathBuf {
        self.root.join("local")
    }

    pub fn records(&self) -> PathBuf {
        self.local().join("records.sqlite3")
    }

    /// What the crew was asked to do, and what it asks.
    pub fn crew(&self) -> PathBuf {
        self.root.join("data/crew.sqlite3")
    }

    /// Who may open the Web page.
    pub fn web(&self) -> PathBuf {
        self.local().join("web.sqlite3")
    }

    /// What the resident program last said about itself.
    pub fn report(&self) -> PathBuf {
        self.local().join("serve.json")
    }

    pub fn lock(&self) -> PathBuf {
        self.local().join("serve.lock")
    }

    pub fn runs(&self) -> PathBuf {
        self.local().join("runs")
    }

    pub fn run(&self, id: i64) -> PathBuf {
        self.runs().join(id.to_string())
    }

    /// Everything unattended runs work in.
    pub fn work(&self) -> PathBuf {
        self.local().join("work")
    }

    pub fn agents(&self) -> PathBuf {
        self.local().join("agent")
    }

    /// The state of an agent that serves the role: its login and sessions,
    /// apart from the person's, whose agent would otherwise load what a
    /// confined one left.
    ///
    /// Those that judge have one apart from the secretary's for the same
    /// reason. They share it, as neither has a tool to leave anything with.
    pub fn agent(&self, role: Role, kind: AgentKind) -> PathBuf {
        let states = match role {
            Role::Secretary => self.agents(),
            Role::Triage | Role::Gate => self.judges(),
        };
        states.join(kind.name())
    }

    /// Where the states of those that judge lie, which no run may open.
    pub fn judges(&self) -> PathBuf {
        self.agents().join("judges")
    }
}

/// Where the settings are below the directory of everything.
pub fn config(root: &Path) -> PathBuf {
    root.join("config.toml")
}

/// Where the tasks are below the directory of everything.
pub fn tasks(root: &Path) -> PathBuf {
    root.join("data/task")
}

/// Creates the directory for this account alone, or closes it to others.
pub fn make_private(path: &Path) -> Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)?;
    if std::fs::metadata(path)?.permissions().mode() & 0o077 != 0 {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Writes a file where a confined agent may write as well. Whatever it left
/// under the name is taken away rather than written to, since a link would lead
/// to what is closed to the agent.
pub(crate) fn write_anew(path: &Path, text: &str) -> Result<()> {
    use std::io::{ErrorKind, Write};
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    let mut file = std::fs::File::create_new(path)?;
    Ok(file.write_all(text.as_bytes())?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_relative_root_is_refused() {
        assert!(matches!(Places::at("data"), Err(Error::Configuration(_))));
        assert!(matches!(Places::at(""), Err(Error::Configuration(_))));
    }

    #[test]
    fn a_path_in_the_settings_starts_at_the_root_or_at_home() {
        let home = Some(Path::new("/home/me"));
        assert_eq!(expand("~/notes", home), Some("/home/me/notes".into()));
        assert_eq!(expand("/notes", None), Some("/notes".into()));
        for wrong in ["", "~", "notes", "~other/notes", "./notes"] {
            assert_eq!(expand(wrong, home), None, "{wrong}");
        }
        assert_eq!(expand("~/notes", None), None);
    }

    #[test]
    fn the_folder_with_the_limits_is_closed_to_other_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        for own in [places.root(), &places.local()] {
            assert_eq!(own.metadata().unwrap().permissions().mode() & 0o777, 0o700);
        }
    }
}
