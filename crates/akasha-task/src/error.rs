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
    #[error("the item of the task cannot do this: {0}")]
    Unsupported(&'static str),
    #[error("{}", .trouble.message())]
    Tracker {
        trouble: Trouble,
        /// The call that Gate knows it by.
        call: Option<String>,
        /// Under it the same request goes on where it stopped.
        key: Option<String>,
    },
    #[error("invalid configuration: {0}")]
    Configuration(&'static str),
    #[error("no open board of the owner has the title in the settings")]
    UnknownBoard,
    #[error("several open boards of the owner have the title in the settings")]
    SeveralBoards,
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
            Self::Unsupported(_) => "unsupported_by_item",
            Self::Tracker { trouble, .. } => trouble.code(),
            Self::Configuration(_) => "invalid_configuration",
            Self::UnknownBoard => "unknown_board",
            Self::SeveralBoards => "several_boards",
            Self::UnsupportedData => "unsupported_data",
            Self::Storage(_) => "storage_error",
            Self::Io(_) => "io_error",
        }
    }

    pub fn to_response(&self) -> Value {
        let mut error = json!({ "code": self.code(), "message": self.to_string() });
        if let Self::Tracker { call, key, .. } = self {
            for (name, value) in [("call", call), ("key", key)] {
                if let Some(value) = value {
                    error[name] = value.as_str().into();
                }
            }
        }
        json!({ "error": error })
    }

    pub fn tracker(trouble: Trouble) -> Self {
        Self::Tracker {
            trouble,
            call: None,
            key: None,
        }
    }

    /// Names the call a step came to.
    pub fn of_call(mut self, id: impl Into<String>) -> Self {
        if let Self::Tracker { call, .. } = &mut self {
            *call = Some(id.into());
        }
        self
    }

    /// Names the key to go on under, unless nothing was tried.
    pub(crate) fn under(mut self, used: &str) -> Self {
        if let Self::Tracker { trouble, key, .. } = &mut self
            && *trouble != Trouble::Unreachable
        {
            *key = Some(used.into());
        }
        self
    }

    /// Whether a step at the tracker can have been done, or still be.
    pub(crate) fn can_be_done_yet(&self) -> bool {
        use Trouble::{Unknown, UnknownAnswer, Waiting};
        matches!(self, Self::Tracker { trouble, .. }
            if matches!(trouble, Waiting | Unknown | UnknownAnswer))
    }

    /// Whether nothing was tried, so that an earlier try stands as it did.
    pub(crate) fn is_untried(&self) -> bool {
        use Trouble::{NotAllowed, Unreachable};
        matches!(self, Self::Tracker { trouble, .. }
            if matches!(trouble, NotAllowed | Unreachable))
    }

    pub fn malformed(message: impl Into<String>) -> Self {
        Self::Malformed(message.into())
    }
}

/// Why a step at a tracker was not done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// No way leads there from here.
    Unreachable,
    /// The person, or who decides for them, has not answered yet.
    Waiting,
    Refused,
    Failed,
    /// It answered in another form than is known, so that nobody can tell what it
    /// said. A change can have been made.
    UnknownAnswer,
    /// The account lacks the permission, and nothing was tried.
    NotAllowed,
    Unknown,
    Gone,
}

impl Trouble {
    pub fn code(self) -> &'static str {
        match self {
            Self::Unreachable => "tracker_unreachable",
            Self::Waiting => "waiting",
            Self::Refused => "refused",
            Self::Failed => "tracker_failed",
            Self::UnknownAnswer => "unknown_answer",
            Self::NotAllowed => "missing_permission",
            Self::Unknown => "outcome_unknown",
            Self::Gone => "item_gone",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::Unreachable => {
                "the item is on a board that only a run of the secretary reaches; change it there"
            }
            Self::Waiting => {
                "a step waits for a decision; repeat the same request under the same key after it"
            }
            Self::Refused => "a step at the board was refused",
            Self::Failed => "the board did not do a step; look at the item before trying again",
            Self::UnknownAnswer => {
                "the board answered in a form this version does not know; look at the item before trying again"
            }
            Self::NotAllowed => {
                "the account may not use the board; once the person signed in to it again, repeat the same request under the same key"
            }
            Self::Unknown => "nobody can tell whether a step was done; look at the item first",
            Self::Gone => "the item is not on the board any more",
        }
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
