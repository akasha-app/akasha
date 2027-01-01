use crate::error::{Error, Result};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// A program, and what has to be readable to run it.
#[derive(Debug)]
pub struct Program {
    pub path: PathBuf,
    pub reads: Vec<PathBuf>,
}

/// Finds a program as a shell does: by its path, or by its name on `PATH`.
pub fn find(program: &Path) -> Result<Program> {
    find_in(program, &std::env::var_os("PATH").unwrap_or_default())
}

/// This program itself.
pub fn own() -> Result<Program> {
    let own = std::env::current_exe()?;
    // Not the program of an agent, which is what this error tells of.
    find(&own).map_err(|error| match error {
        Error::NoProgram(_) => Error::Io(std::io::ErrorKind::NotFound),
        error => error,
    })
}

/// Has this process, and what it starts, keep the versions of the programs it
/// began with: `PATH` and `SHELL` name the folders where they really lie, so
/// an update that moves a link to them changes nothing. `akasha` itself is
/// found first on `PATH` from here on.
///
/// # Safety
///
/// Nothing else may run in this process yet.
pub unsafe fn settle() -> Result<()> {
    let set = settled_environment(&own()?.path, |name| std::env::var_os(name));
    for (name, value) in set {
        // SAFETY: the caller says so.
        unsafe { std::env::set_var(name, value) };
    }
    Ok(())
}

fn settled_environment(
    own: &Path,
    now: impl Fn(&str) -> Option<OsString>,
) -> Vec<(&'static str, OsString)> {
    let search = now("PATH").unwrap_or_default();
    let dirs = std::env::split_paths(&search).map(|dir| dir.canonicalize().unwrap_or(dir));
    let dirs = own.parent().map(Path::to_owned).into_iter().chain(dirs);
    let path = std::env::join_paths(dirs).ok();
    let shell = now("SHELL").and_then(|shell| settled(Path::new(&shell)).ok());
    let path = path.map(|path| ("PATH", path));
    let shell = shell.map(|shell| ("SHELL", shell.into()));
    path.into_iter().chain(shell).collect()
}

fn find_in(program: &Path, search: &std::ffi::OsStr) -> Result<Program> {
    let path = if program.components().count() > 1 {
        Some(program.to_owned()).filter(|path| runs(path))
    } else {
        std::env::split_paths(search)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(program))
            .find(|path| runs(path))
    };
    // A program's name is the person's setting, not their text.
    let path = path.ok_or_else(|| Error::NoProgram(program.display().to_string()))?;
    let path = settled(&path)?;
    let mut reads = links(&path);
    let real = path.canonicalize()?;
    reads.push(package(&real));
    // A script needs the program that reads it.
    if let Some(interpreter) = interpreter(&real)
        && interpreter != program
        && let Ok(found) = find_in(&interpreter, search)
    {
        reads.extend(found.reads);
        if interpreter.is_absolute() {
            // The system follows it as the script names it.
            reads.extend(links(&interpreter));
        }
    }
    reads.sort();
    reads.dedup();
    Ok(Program { path, reads })
}

/// The program in the folder where it really lies. It keeps its name, since
/// some programs go by the name they are started with.
fn settled(path: &Path) -> Result<PathBuf> {
    let name = path.file_name().unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new("/"));
    Ok(dir.canonicalize()?.join(name))
}

fn runs(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// Every link passed on the way to the real file, those among its folders
/// too. Each is named by where it really lies.
pub fn links(path: &Path) -> Vec<PathBuf> {
    let parts = |path: &Path| -> Vec<OsString> {
        let parts = path.components().rev();
        parts.map(|part| part.as_os_str().to_owned()).collect()
    };
    let mut found = Vec::new();
    let mut at = PathBuf::new();
    let mut left = parts(path);
    while let Some(part) = left.pop() {
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(part);
        match std::fs::read_link(&next) {
            // More links than the system follows.
            Ok(_) if found.len() == 40 => break,
            Ok(target) => {
                left.extend(parts(&target));
                found.push(next);
            }
            Err(_) => at = next,
        }
    }
    found
}

/// The package a file belongs to when Node installed it, since its program
/// loads the rest of the package; else the file alone.
fn package(real: &Path) -> PathBuf {
    let mut package = PathBuf::new();
    let mut parts = real.components();
    while let Some(part) = parts.next() {
        package.push(part);
        if part == Component::Normal("node_modules".as_ref()) {
            let Some(name) = parts.next() else { break };
            package.push(name);
            if name.as_os_str().as_encoded_bytes().starts_with(b"@")
                && let Some(name) = parts.next()
            {
                package.push(name);
            }
            return package;
        }
    }
    real.to_owned()
}

/// What the first line of a script names.
fn interpreter(real: &Path) -> Option<PathBuf> {
    use std::io::Read;
    let mut start = Vec::new();
    let file = std::fs::File::open(real).ok()?;
    file.take(256).read_to_end(&mut start).ok()?;
    let line = start.strip_prefix(b"#!")?.split(|b| *b == b'\n').next()?;
    let mut words = std::str::from_utf8(line).ok()?.split_whitespace();
    let first = words.next()?;
    if Path::new(first).file_name()? != "env" {
        return Some(first.into());
    }
    words
        .find(|word| !word.starts_with('-') && !word.contains('='))
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_script_of_a_node_package_needs_the_links_the_package_and_node() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        let package = dir.join("lib/node_modules/@maker/agent");
        write(&package.join("dist/cli.js"), "#!/usr/bin/env -S node --x\n");
        write(&package.join("node_modules/dep/index.js"), "");
        write(&dir.join("bin/node"), "\x7fELF");
        symlink(package.join("dist/cli.js"), dir.join("bin/agent")).unwrap();
        let found = find_in(Path::new("agent"), dir.join("bin").as_os_str()).unwrap();
        assert_eq!(found.path, dir.join("bin/agent"));
        assert_eq!(
            found.reads,
            [dir.join("bin/agent"), dir.join("bin/node"), package]
        );
    }

    #[test]
    fn a_program_of_its_own_needs_itself_and_not_its_neighbours() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        write(&dir.join("versions/1"), "\x7fELF");
        symlink("versions/1", dir.join("agent")).unwrap();
        let found = find(&dir.join("agent")).unwrap();
        assert_eq!(found.reads, [dir.join("agent"), dir.join("versions/1")]);
    }

    #[test]
    fn a_program_in_a_linked_folder_is_named_where_it_really_lies() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        write(&dir.join("store/agent/bin/agent"), "\x7fELF");
        std::fs::create_dir_all(dir.join("store/profile/bin")).unwrap();
        std::fs::create_dir(dir.join("profiles")).unwrap();
        symlink(
            dir.join("store/agent/bin/agent"),
            dir.join("store/profile/bin/agent"),
        )
        .unwrap();
        symlink("../store/profile", dir.join("profiles/1")).unwrap();
        symlink("1", dir.join("profiles/current")).unwrap();
        symlink(dir.join("profiles/current"), dir.join("mine")).unwrap();
        let found = find_in(Path::new("agent"), dir.join("mine/bin").as_os_str()).unwrap();
        assert_eq!(found.path, dir.join("store/profile/bin/agent"));
        assert_eq!(
            found.reads,
            [
                dir.join("store/agent/bin/agent"),
                dir.join("store/profile/bin/agent"),
            ]
        );
    }

    #[test]
    fn the_links_to_an_interpreter_are_needed_as_the_script_names_it() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        write(&dir.join("store/node"), "\x7fELF");
        symlink("store", dir.join("profile")).unwrap();
        let interpreter = dir.join("profile/node");
        write(
            &dir.join("agent"),
            &format!("#!{}\n", interpreter.display()),
        );
        let found = find(&dir.join("agent")).unwrap();
        assert_eq!(
            found.reads,
            [
                dir.join("agent"),
                dir.join("profile"),
                dir.join("store/node")
            ]
        );
    }

    #[test]
    fn what_is_started_finds_the_programs_where_they_really_lie() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        write(&dir.join("store/bin/zsh-5"), "\x7fELF");
        symlink("zsh-5", dir.join("store/bin/zsh")).unwrap();
        symlink("store", dir.join("profile")).unwrap();
        let at = dir.display();
        let now = |name: &str| match name {
            "PATH" => Some(format!("{at}/profile/bin:{at}/away").into()),
            "SHELL" => Some(format!("{at}/profile/bin/zsh").into()),
            _ => None,
        };
        let set = settled_environment(&dir.join("own/akasha"), now);
        let expected = [
            ("PATH", format!("{at}/own:{at}/store/bin:{at}/away").into()),
            ("SHELL", format!("{at}/store/bin/zsh").into()),
        ];
        assert_eq!(set, expected);
        let without = settled_environment(&dir.join("own/akasha"), |_| None);
        assert!(without.iter().all(|(name, _)| *name != "SHELL"));
    }

    #[test]
    fn what_cannot_be_run_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("agent"), "text").unwrap();
        assert!(find_in(Path::new("agent"), dir.path().as_os_str()).is_err());
        assert!(find(&dir.path().join("missing")).is_err());
    }
}
