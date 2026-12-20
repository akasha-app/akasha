use serde_json::{Value, json};

/// Why a request failed. The messages name what was wrong with a request and
/// never quote it: they end up in logs the person did not choose to fill.
#[derive(Debug, thiserror::Error)]
pub enum TaskError {
    #[error("malformed request: {0}")]
    Malformed(String),
    #[error("no task has this number")]
    UnknownTask,
    #[error("the task changed since the version named; read it again")]
    Stale,
    #[error("the task is held; only its holder can do this until the hold ends")]
    Held,
    #[error("the hold named is not the task's last one")]
    HoldLost,
    #[error("the task is done or dropped")]
    Closed,
    #[error("the task is still open")]
    NotClosed,
    #[error("the task has no open question")]
    NoQuestion,
    #[error("no unread report has this name")]
    UnknownReport,
    #[error("the key was used for a different request")]
    KeyReused,
    #[error("invalid configuration: {0}")]
    Configuration(&'static str),
    #[error("a newer version of Akasha wrote the tasks")]
    UnsupportedData,
    #[error("the database failed ({0})")]
    Storage(String),
    #[error("a file operation failed ({0})")]
    Io(std::io::ErrorKind),
}

impl TaskError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Malformed(_) => "malformed_request",
            Self::UnknownTask => "unknown_task",
            Self::Stale => "stale_version",
            Self::Held => "held",
            Self::HoldLost => "hold_lost",
            Self::Closed => "closed",
            Self::NotClosed => "not_closed",
            Self::NoQuestion => "no_question",
            Self::UnknownReport => "unknown_report",
            Self::KeyReused => "key_reused",
            Self::Configuration(_) => "invalid_configuration",
            Self::UnsupportedData => "unsupported_data",
            Self::Storage(_) => "storage_error",
            Self::Io(_) => "io_error",
        }
    }

    pub fn to_response(&self) -> Value {
        json!({ "error": { "code": self.code(), "message": self.to_string() } })
    }

    pub(crate) fn malformed(message: impl Into<String>) -> Self {
        Self::Malformed(message.into())
    }
}

impl From<rusqlite::Error> for TaskError {
    fn from(error: rusqlite::Error) -> Self {
        // SQLite's own messages can contain paths and values.
        Self::Storage(match error.sqlite_error_code() {
            Some(code) => format!("{code:?}"),
            None => "unexpected result".into(),
        })
    }
}

impl From<std::io::Error> for TaskError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.kind())
    }
}

pub type Result<T, E = TaskError> = std::result::Result<T, E>;
