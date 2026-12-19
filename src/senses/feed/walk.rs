use crate::error::Result;
use crate::senses::paths;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub enum Found<'a> {
    /// A regular file: where to read it and its path below the root.
    File(&'a Path, &'a Path),
    /// A directory below the root that could not be listed.
    Unlisted(&'a Path),
}

/// Visits regular files below `root` in name order without following links,
/// except that `root` itself may be one. `skip` sees both the resolved path
/// and the one below `root`, so a link cannot alias an excluded directory.
pub fn walk(
    root: &Path,
    skip: &dyn Fn(&Path, &Path) -> bool,
    visit: &mut dyn FnMut(Found) -> Result<()>,
) -> Result<()> {
    let resolved = paths::resolve(root)?;
    if skip(&resolved, root) {
        return Ok(());
    }
    let entries = list(&resolved)?;
    Walk {
        root,
        resolved,
        skip,
        visit,
    }
    .entries(Path::new(""), entries)
}

struct Walk<'a> {
    root: &'a Path,
    resolved: PathBuf,
    skip: &'a dyn Fn(&Path, &Path) -> bool,
    visit: &'a mut dyn FnMut(Found) -> Result<()>,
}

impl Walk<'_> {
    fn entries(&mut self, dir: &Path, entries: Vec<(OsString, fs::FileType)>) -> Result<()> {
        for (name, kind) in entries {
            let rel = dir.join(name);
            let resolved = self.resolved.join(&rel);
            let path = self.root.join(&rel);
            if (self.skip)(&resolved, &path) {
                continue;
            }
            if kind.is_file() {
                (self.visit)(Found::File(&path, &rel))?;
            } else if kind.is_dir() {
                match list(&resolved) {
                    Ok(entries) => self.entries(&rel, entries)?,
                    Err(_) => (self.visit)(Found::Unlisted(&rel))?,
                }
            }
        }
        Ok(())
    }
}

fn list(dir: &Path) -> io::Result<Vec<(OsString, fs::FileType)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        match entry.file_type() {
            Ok(kind) => entries.push((entry.file_name(), kind)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(entries)
}
