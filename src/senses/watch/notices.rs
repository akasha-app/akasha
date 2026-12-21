use crate::senses::config::{Kind, Source};
use crate::senses::paths;
use notify::event::{EventKind, ModifyKind};
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Instant;

/// Something happened in the source at this position.
pub struct Notice {
    pub source: usize,
    pub at: Instant,
}

/// The notices the file system gives of one source. Where it gives none, the
/// source is read at an interval instead.
#[derive(Default)]
pub struct Notices {
    active: Option<Active>,
}

struct Active {
    /// Gives notice for as long as it is kept.
    _watcher: RecommendedWatcher,
    /// Which folder is watched, as opposed to one put in its place later.
    folder: (u64, u64),
    lost: Arc<AtomicBool>,
    /// Some part cannot be watched. Trying again would fail the same way.
    partial: Arc<AtomicBool>,
}

impl Notices {
    /// Whether the file system tells about every part of the source.
    pub fn are_complete(&self) -> bool {
        let active = self.active.as_ref();
        active.is_some_and(|active| !active.partial.load(Ordering::Relaxed))
    }

    /// Whether the watched folder is no longer the one the source names, or
    /// the file system stopped telling everything about it.
    pub fn are_outdated(&self, source: &Source) -> bool {
        self.active.as_ref().is_some_and(|active| {
            active.lost.load(Ordering::Relaxed) || identity(source.root()) != Some(active.folder)
        })
    }

    pub fn renew(&mut self, source: &Source, at: usize, own: &Path, sender: &Sender<Notice>) {
        let ending = match source.kind {
            Kind::Markdown | Kind::Archive => ".md",
            Kind::Claude | Kind::Codex => ".jsonl",
            Kind::Gate => return,
        };
        if self.active.is_none() || self.are_outdated(source) {
            let sender = sender.clone();
            // Archive keeps its folder inside Akasha's unless the person
            // named another, and writes nothing there that is news.
            let quiet: Box<dyn Fn(&Path) -> bool + Send> = match source.kind {
                Kind::Archive => {
                    let root = paths::resolve_existing(source.root());
                    Box::new(move |path| of_archive(path, &root))
                }
                _ => {
                    let own = own.to_owned();
                    Box::new(move |path| paths::is_within(path, &own))
                }
            };
            self.active = None;
            self.active = watch(source.root(), move |path| {
                let matters = path.is_none_or(|path| matters(path, ending, &*quiet));
                if matters {
                    let _ = sender.send(Notice {
                        source: at,
                        at: Instant::now(),
                    });
                }
            });
        }
    }
}

/// Calls `notice` for every path something happened to, or with none when the
/// file system cannot say what did.
fn watch(root: &Path, notice: impl Fn(Option<&Path>) + Send + 'static) -> Option<Active> {
    let folder = identity(root)?;
    let root = paths::resolve(root).ok()?;
    let lost = Arc::new(AtomicBool::new(false));
    let partial = Arc::new(AtomicBool::new(false));
    let handler = {
        let (root, lost, partial) = (root.clone(), lost.clone(), partial.clone());
        move |event: notify::Result<Event>| {
            let Ok(event) = event else {
                partial.store(true, Ordering::Relaxed);
                return notice(None);
            };
            if event.need_rescan() || ends(&event, &root) {
                lost.store(true, Ordering::Relaxed);
                return notice(None);
            }
            for path in &event.paths {
                notice(Some(path));
            }
        }
    };
    // Reading a source must not count as something happening to it, so access
    // is left out of the notices; links are not followed by the reader either.
    let config = Config::default()
        .with_event_kinds(notify::EventKindMask::CORE)
        .with_follow_symlinks(false);
    let mut watcher = RecommendedWatcher::new(handler, config).ok()?;
    watcher.watch(&root, RecursiveMode::Recursive).ok()?;
    Some(Active {
        _watcher: watcher,
        folder,
        lost,
        partial,
    })
}

/// Whether the watched folder itself went away. One put in its place can have
/// the same identity.
fn ends(event: &Event, root: &PathBuf) -> bool {
    matches!(
        event.kind,
        EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    ) && event.paths.contains(root)
}

fn matters(path: &Path, ending: &str, quiet: &dyn Fn(&Path) -> bool) -> bool {
    let is_other_file = || {
        !paths::bytes(path).ends_with(ending.as_bytes())
            && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
    };
    !quiet(path) && !is_other_file()
}

/// What Archive writes in the archive for itself: the pages it generates for
/// browsing, and what it keeps hidden.
fn of_archive(path: &Path, root: &Path) -> bool {
    let Ok(inside) = path.strip_prefix(root) else {
        return false;
    };
    let mut parts = inside.components().map(|part| part.as_os_str().as_bytes());
    let first = parts.next();
    first == Some(BROWSE)
        || first
            .into_iter()
            .chain(parts)
            .any(|part| part.starts_with(b"."))
}

/// The folder of the pages Archive generates for browsing.
const BROWSE: &[u8] = b"Browse";

fn identity(root: &Path) -> Option<(u64, u64)> {
    let metadata = fs::metadata(root).ok()?;
    Some((metadata.dev(), metadata.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_archive_writes_for_itself_is_no_notice() {
        let root = Path::new("/documents");
        for own in [
            "/documents/Browse/Index.md",
            "/documents/Browse/Topics/frost.md",
            "/documents/.akasha/rules.json",
            "/documents/winter/.akasha-write-1a2b",
        ] {
            assert!(of_archive(Path::new(own), root), "{own}");
        }
        for news in [
            "/documents/winter/frost.md",
            "/documents/Browsing.md",
            "/elsewhere/.a",
        ] {
            assert!(!of_archive(Path::new(news), root), "{news}");
        }
    }
}
