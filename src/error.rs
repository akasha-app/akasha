use crate::tasks::TaskError;
use serde_json::{Value, json};

/// Why something failed. The messages never quote a person's text, a source
/// or an agent: they end up in logs the person did not choose to fill.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("malformed request: {0}")]
    Malformed(String),
    #[error("invalid configuration: {0}")]
    Configuration(String),
    #[error("the installed skill was edited and is left as it is")]
    SkillConflict,
    #[error("the agent cannot be confined: {0}")]
    NotConfined(String),
    #[error("akasha serve is already running")]
    AlreadyRunning,
    #[error("the confinement let something through")]
    Leaks,
    #[error("the agent failed: {0}")]
    Agent(String),
    #[error("the agent is signed out")]
    SignedOut,
    #[error("no login was kept, and one from before stays: {0}")]
    NoLogin(&'static str),
    #[error("the plan of the agent has ended, or a payment is due")]
    Unpaid,
    #[error("the usage limit of the agent is reached")]
    UsageLimit,
    #[error("there is no program {0}")]
    NoProgram(String),
    #[error("the local model {0}")]
    Prefilter(&'static str),
    #[error("cannot install: {0}")]
    Install(&'static str),
    #[error(
        "the model is under the LFM Open License v1.0 ({0}); read it, and run again with --accept-license to accept it"
    )]
    LicenseNotAccepted(&'static str),
    #[error("{command} failed ({code})")]
    Component { command: String, code: String },
    #[error(
        "{0} does not work under the confinement; if it keeps or shares something outside the data root, name that folder under folders.write"
    )]
    Unusable(String),
    #[error("the record of another secretary cannot be opened: {0}")]
    ForeignRecord(String),
    #[error("a run is under way; ask again when it has ended")]
    Busy,
    #[error("there is no such {0}")]
    Unknown(&'static str),
    #[error("the records failed ({0})")]
    Storage(String),
    #[error("a file or program could not be used ({0})")]
    Io(std::io::ErrorKind),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed_request",
            Self::Configuration(_) => "invalid_configuration",
            Self::SkillConflict => "skill_conflict",
            Self::NotConfined(_) => "not_confined",
            Self::AlreadyRunning => "already_running",
            Self::Leaks => "confinement_leaks",
            Self::Agent(_) => "agent_failed",
            Self::SignedOut => "signed_out",
            Self::NoLogin(_) => "no_login",
            Self::Unpaid => "unpaid",
            Self::UsageLimit => "usage_limit",
            Self::NoProgram(_) => "no_program",
            Self::Prefilter(_) => "prefilter_failed",
            Self::Install(_) => "install_failed",
            Self::LicenseNotAccepted(_) => "license_not_accepted",
            Self::Component { .. } | Self::Unusable(_) => "component_failed",
            Self::ForeignRecord(_) => "foreign_record",
            Self::Busy => "busy",
            Self::Unknown(_) => "unknown_id",
            Self::Storage(_) => "storage_error",
            Self::Io(_) => "io_error",
        }
    }

    pub fn to_response(&self) -> Value {
        json!({ "error": { "code": self.code(), "message": self.to_string() } })
    }

    pub(crate) fn configuration(message: impl Into<String>) -> Self {
        Self::Configuration(message.into())
    }
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        // SQLite's own messages can contain paths and values.
        Self::Storage(match error.sqlite_error_code() {
            Some(code) => format!("{code:?}"),
            None => "unexpected result".into(),
        })
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.kind())
    }
}

impl From<serde_json::Error> for Error {
    fn from(_: serde_json::Error) -> Self {
        Self::Storage("unreadable record".into())
    }
}

impl From<TaskError> for Error {
    fn from(error: TaskError) -> Self {
        Self::Component {
            command: "akasha task".into(),
            code: error.code().into(),
        }
    }
}

impl From<akasha_gate::GateError> for Error {
    fn from(error: akasha_gate::GateError) -> Self {
        Self::Component {
            command: "Gate".into(),
            code: error.code().into(),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
