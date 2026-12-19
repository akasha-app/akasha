//! Notices what changed in the person's sources and puts it into the Inbox.

mod config;
mod feed;
mod json;
mod paths;
mod raw;
mod sessions;
mod textdiff;
mod time;
mod watch;

pub use config::*;
pub use feed::*;
pub use raw::*;
pub use sessions::*;
pub use watch::*;
