use crate::config::AgentKind;
use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// Where everything is. Only the folders of the work and of the agent's
/// state are open to the agent; the settings, the records and the runs lie
/// beside them and stay closed, since they hold the agent's limits.
#[derive(Clone, Debug)]
pub struct Places {
    root: PathBuf,
}

impl Places {
    /// The places the environment names.
    pub fn from_env() -> Result<Self> {
        match std::env::var_os("AKASHA_DATA") {
            Some(root) => Self::at(root),
            None => Self::at(
                std::env::home_dir()
                    .ok_or_else(|| Error::configuration("there is no home directory"))?
                    .join(".local/share/akasha"),
            ),
        }
    }

    pub fn at(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if !root.is_absolute() {
            return Err(Error::configuration(
                "AKASHA_DATA must be an absolute directory",
            ));
        }
        make_private(&root.join("akasha"))?;
        // Both confinements compare paths after following links.
        Ok(Self {
            root: root.canonicalize()?,
        })
    }

    /// The root all components share.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn own(&self) -> PathBuf {
        self.root.join("akasha")
    }

    pub fn config(&self) -> PathBuf {
        self.own().join("config.json")
    }

    pub fn records(&self) -> PathBuf {
        self.own().join("records.sqlite3")
    }

    /// Which sources Senses reads. Whoever changes it has any file read.
    pub fn sources(&self) -> PathBuf {
        self.own().join("sources.json")
    }

    pub fn inbox(&self) -> PathBuf {
        self.own().join("inbox.sqlite3")
    }

    pub fn journal(&self) -> PathBuf {
        self.own().join("journal.sqlite3")
    }

    /// What the crew was asked to do, and what it asks.
    pub fn crew(&self) -> PathBuf {
        self.own().join("crew.sqlite3")
    }

    /// Who may open the Web page.
    pub fn web(&self) -> PathBuf {
        self.own().join("web.sqlite3")
    }

    /// The records of other secretaries that this one may read.
    pub fn others(&self) -> PathBuf {
        self.root.join("records.json")
    }

    pub fn tasks(&self) -> PathBuf {
        self.root.join("task")
    }

    /// What the resident program last said about itself.
    pub fn report(&self) -> PathBuf {
        self.own().join("serve.json")
    }

    pub fn lock(&self) -> PathBuf {
        self.own().join("serve.lock")
    }

    /// Where Gate keeps its keys and its entrances.
    pub fn gate() -> Option<PathBuf> {
        match std::env::var_os("AKASHA_GATE_DIR") {
            Some(dir) => Some(dir.into()),
            None => Some(std::env::home_dir()?.join(".local/share/akasha-gate")),
        }
    }

    pub fn runs(&self) -> PathBuf {
        self.own().join("runs")
    }

    pub fn run(&self, id: i64) -> PathBuf {
        self.runs().join(id.to_string())
    }

    /// Everything unattended runs work in, which is never news.
    pub fn work(&self) -> PathBuf {
        self.own().join("work")
    }

    /// The one program that writes here all the time.
    pub fn everything(&self) -> PathBuf {
        self.own()
    }

    pub fn agents(&self) -> PathBuf {
        self.own().join("agent")
    }

    /// The agent's own state: its login and sessions, apart from the
    /// person's, whose agent would otherwise load what a confined one left.
    pub fn agent(&self, kind: AgentKind) -> PathBuf {
        self.agents().join(kind.name())
    }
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
    fn the_folder_with_the_limits_is_closed_to_other_accounts() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let own = places.config().parent().unwrap().to_owned();
        assert_eq!(own.metadata().unwrap().permissions().mode() & 0o777, 0o700);
    }
}
