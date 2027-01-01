use super::{
    Calls, Columns, GITHUB_PROJECT, GithubProject, LINEAR, Linear, Place, Project, States,
    TaskError, Team, Tracker,
};
use crate::config::span;
use serde::Deserialize;
use std::path::Path;
use std::time::Duration;

/// Where the items of tasks live. Without a tracker they live here.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default)]
    pub tracker: Option<Board>,
}

/// The one tracker, by its kind.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Board {
    GithubProject(OnGithub),
    Linear(InLinear),
}

/// A board of GitHub Projects.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnGithub {
    account: String,
    board: String,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    repository: Option<String>,
    #[serde(default)]
    columns: Columns,
    #[serde(default = "often", deserialize_with = "span::deserialize")]
    every: Duration,
}

/// The issues of a team in Linear.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InLinear {
    account: String,
    team: String,
    #[serde(default)]
    project: Option<String>,
    #[serde(default)]
    states: States,
    #[serde(default = "often", deserialize_with = "span::deserialize")]
    every: Duration,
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
        self.tracker.as_ref().map_or(Ok(()), Board::check)
    }

    pub fn board(&self) -> Option<&Board> {
        self.tracker.as_ref()
    }

    pub fn place(&self) -> Option<Place> {
        self.board().map(Board::place)
    }
}

impl Board {
    /// The account of Gate it is reached with.
    pub fn account(&self) -> &str {
        match self {
            Self::GithubProject(one) => &one.account,
            Self::Linear(one) => &one.account,
        }
    }

    /// How long lies between two readings of it.
    pub fn every(&self) -> Duration {
        match self {
            Self::GithubProject(one) => one.every,
            Self::Linear(one) => one.every,
        }
    }

    pub fn place(&self) -> Place {
        match self {
            Self::GithubProject(one) => {
                Place::new(GITHUB_PROJECT, format!("{}/{}", one.account, one.board))
            }
            Self::Linear(one) => {
                let parts = [Some(&one.account), Some(&one.team), one.project.as_ref()];
                let parts: Vec<&str> = parts.into_iter().flatten().map(String::as_str).collect();
                Place::new(LINEAR, parts.join("/"))
            }
        }
    }

    pub fn tracker(&self, calls: impl Calls + Send + 'static) -> Box<dyn Tracker + Send> {
        let calls = Box::new(calls);
        match self {
            Self::GithubProject(one) => Box::new(GithubProject::new(one.project(), calls)),
            Self::Linear(one) => Box::new(Linear::new(one.team(), calls)),
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        match self {
            Self::GithubProject(one) => one.check()?,
            Self::Linear(one) => one.check()?,
        }
        if self.every() < Duration::from_secs(1) {
            return Err("tasks.tracker.every must be at least 1s");
        }
        Ok(())
    }
}

fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

impl OnGithub {
    fn project(&self) -> Project {
        Project {
            board: self.board.clone(),
            owner: self.owner.clone(),
            repository: self.repository.clone(),
            columns: self.columns.clone(),
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        if is_blank(&self.account) || is_blank(&self.board) {
            return Err("tasks.tracker needs the account and the board");
        }
        if self.owner.as_ref().is_some_and(|text| is_blank(text)) {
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
        Ok(())
    }
}

impl InLinear {
    fn team(&self) -> Team {
        Team {
            team: self.team.clone(),
            project: self.project.clone(),
            states: self.states.clone(),
        }
    }

    fn check(&self) -> Result<(), &'static str> {
        if is_blank(&self.account) || is_blank(&self.team) {
            return Err("tasks.tracker needs the account and the team");
        }
        if self.project.as_ref().is_some_and(|text| is_blank(text)) {
            return Err("tasks.tracker.project must be a project of the team");
        }
        let States {
            not_started,
            in_progress,
            done,
        } = &self.states;
        let names = [not_started, in_progress, done].into_iter().flatten();
        let mut names: Vec<String> = names.map(|name| name.trim().to_lowercase()).collect();
        names.sort();
        if names.iter().any(|name| is_blank(name)) || names.windows(2).any(|two| two[0] == two[1]) {
            return Err("tasks.tracker.states must be different states of the team");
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

    fn on_github(set: &Settings) -> &OnGithub {
        match set.board() {
            Some(Board::GithubProject(one)) => one,
            other => panic!("{other:?}"),
        }
    }

    fn in_linear(rest: &str) -> String {
        format!(
            "[tasks]\ntracker = {{ kind = \"linear\", account = \"linear\", team = \"Studio\"{rest} }}"
        )
    }

    #[test]
    fn a_team_in_linear_can_be_named_and_narrowed_to_a_project() {
        let set = read(&in_linear("")).unwrap();
        assert_eq!(set.place(), Some(Place::new("linear", "linear/Studio")));
        assert_eq!(set.board().unwrap().every(), Duration::from_secs(180));
        let rest = ", project = \"Spring show\", every = \"10m\", states = { done = \"Shipped\" }";
        let set = read(&in_linear(rest)).unwrap();
        let place = Place::new("linear", "linear/Studio/Spring show");
        assert_eq!(set.place(), Some(place));
        let Some(Board::Linear(one)) = set.board() else {
            panic!("{set:?}");
        };
        let team = one.team();
        assert_eq!(team.project.as_deref(), Some("Spring show"));
        assert_eq!(team.states.done.as_deref(), Some("Shipped"));
        assert_eq!(team.states.in_progress, None);
    }

    #[test]
    fn one_line_names_the_board() {
        let set = read(&tracker("")).unwrap();
        assert_eq!(
            set.place(),
            Some(Place::new("github-project", "github/Studio"))
        );
        assert_eq!(set.board().unwrap().every(), Duration::from_secs(180));
        let project = on_github(&set).project();
        assert_eq!(project.repository, None);
        assert_eq!(project.columns, Columns::default());
    }

    #[test]
    fn the_columns_and_the_repository_can_be_named() {
        let rest = ", owner = \"rin\", repository = \"rin/desk\", every = \"10m\", columns = { done = \"Shipped\" }";
        let set = read(&tracker(rest)).unwrap();
        assert_eq!(set.board().unwrap().every(), Duration::from_secs(600));
        let project = on_github(&set).project();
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
            in_linear(", board = \"secret\""),
            in_linear(", project = \" \""),
            in_linear(", every = \"0s\""),
            in_linear(", states = { done = \" \" }"),
            in_linear(", states = { done = \"Secret\", in_progress = \"secret\" }"),
            in_linear("").replace("Studio", " "),
        ];
        for text in wrong {
            let error = read(&text).expect_err(&text);
            assert_eq!(error.code(), "invalid_configuration", "{text}");
            assert!(!error.to_string().contains("secret"), "{error}");
        }
    }
}
