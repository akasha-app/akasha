//! Paths are cleaned and resolved by name alone, unlike `fs::canonicalize`,
//! which on macOS also rewrites letter case. Recorded changes carry paths
//! resolved this way, and exclusions are compared with them.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

const MAX_LINKS: usize = 255;

pub fn bytes(path: &Path) -> &[u8] {
    path.as_os_str().as_bytes()
}

pub fn from_bytes(bytes: Vec<u8>) -> PathBuf {
    OsString::from_vec(bytes).into()
}

/// Removes `.`, `..` and repeated separators without looking at the disk.
pub fn clean(path: &Path) -> PathBuf {
    let path = bytes(path);
    let rooted = path.starts_with(b"/");
    let mut parts: Vec<&[u8]> = Vec::new();
    for part in path.split(|&b| b == b'/') {
        match part {
            b"" | b"." => {}
            b".." if parts.last().is_some_and(|&last| last != b"..") => {
                parts.pop();
            }
            b".." if rooted => {}
            _ => parts.push(part),
        }
    }
    let joined = parts.join(&b'/');
    from_bytes(match (rooted, joined.is_empty()) {
        (true, _) => [b"/", joined.as_slice()].concat(),
        (false, true) => b".".to_vec(),
        (false, false) => joined,
    })
}

pub fn join(base: &Path, rest: impl AsRef<Path>) -> PathBuf {
    let rest = rest.as_ref();
    match (bytes(base), bytes(rest)) {
        (b"", _) => clean(rest),
        (base, rest) => clean(&from_bytes([base, b"/", rest].concat())),
    }
}

/// Resolves every symbolic link of a path that exists.
pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    let mut rest: Vec<Vec<u8>> = Vec::new();
    let mut done = PathBuf::new();
    enter(&mut done, &mut rest, bytes(path));
    let mut links = 0;
    while let Some(part) = rest.pop() {
        if part == b".." {
            if done.file_name().is_some() {
                done.pop();
            } else if !done.is_absolute() {
                done.push("..");
            }
            continue;
        }
        let next = done.join(from_bytes(part));
        let kind = fs::symlink_metadata(&next)?.file_type();
        if kind.is_symlink() {
            links += 1;
            if links > MAX_LINKS {
                return Err(io::ErrorKind::Other.into());
            }
            enter(&mut done, &mut rest, bytes(&fs::read_link(&next)?));
        } else if !kind.is_dir() && !rest.is_empty() {
            return Err(io::ErrorKind::NotADirectory.into());
        } else {
            done = next;
        }
    }
    Ok(clean(&done))
}

fn enter(done: &mut PathBuf, rest: &mut Vec<Vec<u8>>, path: &[u8]) {
    if path.starts_with(b"/") {
        *done = PathBuf::from("/");
    }
    let parts = path.split(|&b| b == b'/').rev();
    rest.extend(
        parts
            .filter(|&part| !matches!(part, b"" | b"."))
            .map(<[u8]>::to_vec),
    );
}

/// Resolves a path that may no longer exist through its nearest existing
/// ancestor.
pub fn resolve_existing(path: &Path) -> PathBuf {
    if let Ok(resolved) = resolve(path) {
        return resolved;
    }
    let mut trimmed = bytes(path);
    while let Some(shorter) = trimmed.strip_suffix(b"/") {
        trimmed = shorter;
    }
    let split = trimmed
        .iter()
        .rposition(|&b| b == b'/')
        .map_or(0, |i| i + 1);
    let parent = clean(&from_bytes(trimmed[..split].to_vec()));
    if trimmed.is_empty() || parent == path {
        return path.to_owned();
    }
    join(
        &resolve_existing(&parent),
        from_bytes(trimmed[split..].to_vec()),
    )
}

/// Whether `path` is `ancestor` or lies below it.
pub fn is_within(path: &Path, ancestor: &Path) -> bool {
    let (path, ancestor) = (bytes(path), bytes(ancestor));
    let below = ancestor.strip_suffix(b"/").unwrap_or(ancestor);
    path == ancestor
        || path
            .strip_prefix(below)
            .is_some_and(|rest| rest.starts_with(b"/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn cleaning_works_on_names_alone() {
        for (path, want) in [
            ("/logs/", "/logs"),
            ("/a//b/./c", "/a/b/c"),
            ("/a/../b", "/b"),
            ("/../a", "/a"),
            ("/", "/"),
            ("", "."),
            ("a/..", "."),
            ("../../a", "../../a"),
        ] {
            assert_eq!(clean(Path::new(path)), Path::new(want), "{path}");
        }
    }

    #[test]
    fn joining_ignores_an_empty_base() {
        assert_eq!(join(Path::new(""), "a/b"), Path::new("a/b"));
        assert_eq!(join(Path::new("/"), "a"), Path::new("/a"));
        assert_eq!(join(Path::new("./x/"), "a"), Path::new("x/a"));
    }

    #[test]
    fn links_are_resolved_wherever_they_appear() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve(dir.path()).unwrap();
        fs::create_dir_all(root.join("real/deep")).unwrap();
        fs::write(root.join("real/file"), "").unwrap();
        symlink("real/deep", root.join("relative")).unwrap();
        symlink(root.join("real"), root.join("absolute")).unwrap();
        symlink("loop", root.join("loop")).unwrap();

        assert_eq!(
            resolve(&root.join("relative/..")).unwrap(),
            root.join("real")
        );
        assert_eq!(
            resolve(&root.join("absolute/deep")).unwrap(),
            root.join("real/deep")
        );
        assert!(resolve(&root.join("loop")).is_err());
        assert!(resolve(&root.join("real/file/below")).is_err());
        assert!(resolve(&root.join("missing")).is_err());
    }

    #[test]
    fn a_missing_path_is_resolved_through_its_existing_ancestor() {
        let dir = tempfile::tempdir().unwrap();
        let root = resolve(dir.path()).unwrap();
        fs::create_dir(root.join("real")).unwrap();
        symlink("real", root.join("alias")).unwrap();
        assert_eq!(
            resolve_existing(&root.join("alias/gone/a.md")),
            root.join("real/gone/a.md")
        );
        assert_eq!(resolve_existing(Path::new("gone")), Path::new("gone"));
    }

    #[test]
    fn a_path_is_within_itself_and_its_ancestors_only() {
        let private = Path::new("/notes/private");
        for (path, want) in [
            ("/notes/private", true),
            ("/notes/private/a.md", true),
            ("/notes/private-plans/a.md", false),
            ("/notes/a.md", false),
        ] {
            assert_eq!(is_within(Path::new(path), private), want, "{path}");
        }
        assert!(is_within(Path::new("/a"), Path::new("/")));
    }
}
