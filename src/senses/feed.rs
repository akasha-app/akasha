//! Compares the sources with what was seen of them last and puts what
//! differs into the Inbox.

mod archive;
mod change;
mod exclusion;
mod notes;
mod recheck;
mod streams;
mod sync;
mod walk;

pub use change::*;
pub use sync::*;

use super::config::Config;
use crate::inbox::Inbox;
use std::path::{Path, PathBuf};

const UNREADABLE: &str = "unreadable";
const TOO_LARGE: &str = "too_large";

/// The largest note or session line that is read.
const MAX_SOURCE_BYTES: usize = 16 << 20;

/// The run, if any, that could write to a path at some time since then.
pub type During = Box<dyn Fn(&Path, i64) -> Option<i64> + Send>;

pub struct Engine {
    pub inbox: Inbox,
    pub config: Config,
    /// The current time in seconds since the Unix epoch.
    pub now: Box<dyn Fn() -> i64 + Send>,
    pub during: During,
    /// Whether the session file with this name tells what the crew did, which
    /// is the secretary's own work and no news.
    pub of_crew: Box<dyn Fn(&str) -> bool + Send>,
    /// The program of Archive, whose refresh tells what changed in the archive.
    pub archive: PathBuf,
}
