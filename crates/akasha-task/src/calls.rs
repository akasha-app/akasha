//! What the trackers that are reached through tools have in common.

use super::content::hash;
use super::error::{Result, TaskError, Trouble};
use serde_json::{Map, Value};

/// So many pages end any reading: one without an end must not go on for ever.
pub(crate) const PAGES: usize = 200;

/// The latest comments that are shown of an item.
pub(crate) const COMMENTS: usize = 20;

/// Calls a tool of the account the tracker is reached with, and returns what
/// the service answered. A key goes with every call that changes something.
pub trait Calls {
    fn call(&self, tool: &str, arguments: Map<String, Value>, key: Option<&str>) -> Result<Value>;
}

/// The key of one step. That of the whole may be longer than Gate takes.
pub(crate) fn step(key: &str, name: &str) -> String {
    format!("task:{}:{name}", hash(key))
}

pub(crate) fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value[field].as_str()
}

/// The service answered something else than it is known to.
pub(crate) fn unreadable() -> TaskError {
    TaskError::tracker(Trouble::Failed)
}

/// The answer came in a form that nobody here knows.
pub(crate) fn unknown_answer() -> TaskError {
    TaskError::tracker(Trouble::UnknownAnswer)
}

pub(crate) fn gone() -> TaskError {
    TaskError::tracker(Trouble::Gone)
}
