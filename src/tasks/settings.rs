use super::{Columns, GITHUB_PROJECT, Place, Project, TaskError};
use crate::config::span;
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

/// Where the items of tasks live. Without a tracker they live here.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default)]
    pub tracker: Option<Kind>,
}

/// The one tracker, by its kind.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Kind {
    GithubProject(Board),
}

/// A board of GitHub Projects.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    /// The account of Gate it is reached with.
    pub account: String,
    board: String,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    columns: Columns,
    /// How long lies between two readings of it.
    #[serde(default = "often", deserialize_with = "span::deserialize")]
    pub every: Duration,
}

fn often() -> Duration {
    Duration::from_secs(180)
}

/// `akasha task` reads no other part of the settings: a mistake there is not
/// a reason to lose sight of the tasks.
#[derive(Deserialize)]
struct Part {
    #[serde(default)]
    tasks: Settings,
}

impl Settings {
    pub(super) fn read(path: &Path) -> Result<Self, TaskError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(error.into()),
        };
        let part: Part = toml::from_str(&text)
            .map_err(|_| TaskError::Configuration("[tasks] in config.toml cannot be read"))?;
        part.tasks.check().map_err(TaskError::Configuration)?;
        Ok(part.tasks)
    }

    pub(crate) fn check(&self) -> Result<(), &'static str> {
        match &self.tracker {
            None => Ok(()),
            Some(Kind::GithubProject(board)) => board.check(),
        }
    }

    pub fn board(&self) -> Option<&Board> {
        self.tracker
            .as_ref()
            .map(|Kind::GithubProject(board)| board)
    }

    pub fn place(&self) -> Option<Place> {
        self.board().map(Board::place)
    }
}

impl Board {
    pub fn place(&self) -> Place {
        Place::new(GITHUB_PROJECT, format!("{}/{}", self.account, self.board))
    }

    pub fn project(&self) -> Project {
        Project {
            board: self.board.clone(),
            owner: self.owner.clone(),
            repository: self.repository.clone(),
            columns: self.columns.clone(),
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        let is_blank = |text: &String| text.trim().is_empty();
        if is_blank(&self.account) || is_blank(&self.board) {
            return Err("tasks.tracker needs the account and the board");
        }
        if self.owner.as_ref().is_some_and(is_blank) {
            return Err("tasks.tracker.owner must be a login of GitHub");
        }
        let is_repository = |text: &String| {
            let parts: Vec<&str> = text.split('/').collect();
            let plain = |part: &&str| !part.is_empty() && !part.contains(char::is_whitespace);
            parts.len() == 2 && parts.iter().all(plain)
        };
        if self
            .repository
            .as_ref()
            .is_some_and(|text| !is_repository(text))
        {
            return Err("tasks.tracker.repository must be written as owner/name");
        }
        let Columns {
            not_started,
            in_progress,
            done,
        } = &self.columns;
        let mut names = [not_started, in_progress, done].map(|name| name.trim().to_lowercase());
        names.sort();
        if names[0].is_empty() || names[0] == names[1] || names[1] == names[2] {
            return Err("tasks.tracker.columns must be three columns of the board");
        }
        if self.every < Duration::from_secs(1) {
            return Err("tasks.tracker.every must be at least 1s");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Settings, TaskError> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, text).unwrap();
        Settings::read(&path)
    }

    fn tracker(rest: &str) -> String {
        format!(
            "[tasks]\ntracker = {{ kind = \"github-project\", account = \"github\", board = \"Studio\"{rest} }}"
        )
    }

    #[test]
    fn one_line_names_the_board() {
        let set = read(&tracker("")).unwrap();
        assert_eq!(
            set.place(),
            Some(Place::new("github-project", "github/Studio"))
        );
        let board = set.board().unwrap();
        assert_eq!(board.every, Duration::from_secs(180));
        let project = board.project();
        assert_eq!(project.repository, None);
        assert_eq!(project.columns, Columns::default());
    }

    #[test]
    fn the_columns_and_the_repository_can_be_named() {
        let rest = ", owner = \"rin\", repository = \"rin/desk\", every = \"10m\", columns = { done = \"Shipped\" }";
        let set = read(&tracker(rest)).unwrap();
        let board = set.board().unwrap();
        assert_eq!(board.every, Duration::from_secs(600));
        let project = board.project();
        assert_eq!(project.owner.as_deref(), Some("rin"));
        assert_eq!(project.repository.as_deref(), Some("rin/desk"));
        assert_eq!(project.columns.done, "Shipped");
        assert_eq!(project.columns.not_started, "Todo");
    }

    #[test]
    fn without_the_line_or_the_file_tasks_live_here() {
        assert!(
            read("models.secretary.kind = \"claude\"")
                .unwrap()
                .board()
                .is_none()
        );
        let dir = tempfile::tempdir().unwrap();
        let none = Settings::read(&dir.path().join("config.toml")).unwrap();
        assert!(none.board().is_none());
    }

    #[test]
    fn what_cannot_be_meant_is_refused_without_quoting_it() {
        let wrong = [
            "[tasks]\ntracker = { kind = \"secret-kind\" }".to_owned(),
            "[tasks]\ntrackers = { kind = \"github-project\" }".to_owned(),
            "[tasks".to_owned(),
            tracker(", color = \"secret\""),
            tracker(", repository = \"secret\""),
            tracker(", repository = \"a/secret/b\""),
            tracker(", owner = \"\""),
            tracker(", every = \"0s\""),
            tracker(", columns = { done = \"todo\" }"),
            tracker(", columns = { done = \"\" }"),
            tracker("").replace("Studio", " "),
            tracker("").replace("\"github\"", "\"\""),
        ];
        for text in wrong {
            let error = read(&text).expect_err(&text);
            assert_eq!(error.code(), "invalid_configuration", "{text}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
    }
}
