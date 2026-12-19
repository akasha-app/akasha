use super::change::digest;
use crate::error::Result;
use crate::senses::config::{EntryType, Exclude};
use crate::senses::sessions::Entry;
use crate::senses::{json, paths};
use std::path::{Path, PathBuf};

/// Fingerprints the exclusions a change was recorded under, so a reader can
/// tell which changes were never checked against the current ones.
pub fn rules(exclude: &Exclude) -> Result<String> {
    Ok(digest(json::to_string(exclude)?.as_bytes()))
}

/// The excluded paths as written and with their links resolved, so a path
/// reached through another link still matches.
pub struct Places {
    paths: Vec<PathBuf>,
}

impl Places {
    pub fn new(exclude: &Exclude) -> Self {
        let written = exclude.paths().map(Path::to_owned);
        let resolved = exclude.paths().filter_map(|path| paths::resolve(path).ok());
        Self {
            paths: written.chain(resolved).collect(),
        }
    }

    pub fn cover(&self, path: &Path) -> bool {
        self.paths
            .iter()
            .any(|excluded| paths::is_within(path, excluded))
    }

    /// Also compares the path with its own links resolved, so a directory
    /// recorded or configured under another name stays excluded.
    pub fn cover_resolved(&self, path: &Path) -> bool {
        !self.paths.is_empty() && (self.cover(path) || self.cover(&paths::resolve_existing(path)))
    }
}

/// Treats a result whose tool is unknown as possibly excluded, because its
/// call may lie outside what Senses still remembers.
pub fn covers_entry(exclude: &Exclude, entry: &Entry) -> bool {
    let tool = if entry.tool.is_empty() {
        entry.kind == EntryType::ToolResult && exclude.has_tools()
    } else {
        exclude.covers_tool(&entry.tool)
    };
    tool || exclude.covers_text(&entry.text)
}
