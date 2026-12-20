use super::{Door, Policy};
use crate::error::{Error, Result};
use crate::process::Process;
use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const NAME: &str = "bwrap";

/// Where the relay listens in the agent's own network.
const PORT: u16 = 8788;

/// What the system's programs need, where it exists.
const SYSTEM: &[&str] = &["/usr", "/etc", "/opt", "/nix", "/run/current-system"];
const LINKS: &[&str] = &["/bin", "/lib", "/lib64", "/sbin"];

/// Nothing: a run has a process namespace, which ends as a whole with the
/// wrapper.
pub fn strays(_tmp: &Path) -> Vec<Process> {
    Vec::new()
}

pub fn port(_policy: &Policy) -> u16 {
    PORT
}

pub fn command(policy: &Policy, command: &[OsString]) -> Result<Command> {
    let Door::Socket(door) = &policy.door else {
        return Err(Error::NotConfined("the proxy has no socket".into()));
    };
    let program = match option_env!("AKASHA_BWRAP") {
        Some(path) if !path.is_empty() => path,
        _ => NAME,
    };
    let mut confined = Command::new(program);
    confined.args(arguments(policy, door, &|path| {
        path.symlink_metadata().is_ok()
    })?);
    let exe = std::env::current_exe()?;
    confined
        .arg("--")
        .arg(exe)
        .arg("__inside")
        .arg(door)
        .args(command);
    Ok(confined)
}

fn arguments(
    policy: &Policy,
    door: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<Vec<OsString>> {
    let mut args: Vec<OsString> = [
        "--die-with-parent",
        "--unshare-user",
        "--unshare-ipc",
        "--unshare-pid",
        "--unshare-uts",
        "--unshare-cgroup-try",
        "--unshare-net",
        // Keeps the agent from typing into the terminal it was started from.
        "--new-session",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
        "--dir",
        "/run",
    ]
    .map(OsString::from)
    .into();
    let mut bind = |how: &str, path: &Path| {
        args.extend([OsStr::new(how), path.as_os_str(), path.as_os_str()].map(OsString::from));
    };
    for path in SYSTEM.iter().map(Path::new).filter(|path| exists(path)) {
        bind("--ro-bind", path);
    }
    // Binding below one of the links would turn it into a folder.
    let there = |path: &&PathBuf| {
        let mut system = SYSTEM.iter().chain(LINKS);
        system.any(|dir| path.starts_with(dir))
    };
    let mut links = Vec::new();
    for path in policy.read.iter().filter(|path| !there(path)) {
        // Bound, a link would become the file it leads to, and a program
        // would look for its parts in the wrong folder.
        match std::fs::read_link(path) {
            Ok(target) => links.push((target, path)),
            Err(_) => bind("--ro-bind", path),
        }
    }
    let writable: Vec<&PathBuf> = policy.write.iter().chain([&policy.tmp]).collect();
    for path in writable {
        bind("--bind", path);
    }
    for path in &policy.protect {
        // What does not exist cannot be covered, and the agent could create it.
        if !exists(path) {
            return Err(Error::NotConfined(format!(
                "{} must exist to be protected",
                path.display()
            )));
        }
        bind("--ro-bind", path);
    }
    bind("--ro-bind", door);
    if let Some(gate) = &policy.gate {
        bind("--ro-bind", gate);
    }
    for (target, path) in links {
        args.extend(["--symlink".into(), target.into(), path.into()]);
    }
    for path in LINKS.iter().map(Path::new).filter(|path| exists(path)) {
        match std::fs::read_link(path) {
            Ok(target) => {
                args.extend(["--symlink".into(), target.into(), path.into()]);
            }
            Err(_) => args.extend(["--ro-bind".into(), path.into(), path.into()]),
        }
    }
    // The folders on the way to something opened are imitations. One that takes
    // a file and loses it would let a component believe that it was kept.
    args.extend(["--remount-ro".into(), "/".into()]);
    args.extend(["--chdir".into(), policy.work.clone().into()]);
    Ok(args)
}

/// Runs inside, where the only network is the agent's own: opens a port that
/// leads to the proxy outside, then becomes the command.
pub fn inside(door: &Path, command: &[OsString]) -> Error {
    use std::os::unix::process::CommandExt;
    let Some((program, args)) = command.split_first() else {
        return Error::NotConfined("there is nothing to start".into());
    };
    let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) {
        Ok(listener) => listener,
        Err(error) => return error.into(),
    };
    // SAFETY: there is one thread, so the child may go on as a copy of it.
    match unsafe { libc::fork() } {
        -1 => std::io::Error::last_os_error().into(),
        0 => {
            // Keeping the agent's streams would hide from the adapter that
            // the agent ended.
            // SAFETY: they are not used after this.
            unsafe {
                for stream in 0..3 {
                    libc::close(stream);
                }
            }
            relay(&listener, door);
            std::process::exit(1)
        }
        _ => {
            drop(listener);
            Command::new(program).args(args).exec().into()
        }
    }
}

fn relay(listener: &TcpListener, door: &Path) {
    while let Ok((client, _)) = listener.accept() {
        let Ok(server) = UnixStream::connect(door) else {
            continue;
        };
        let (Ok(client_too), Ok(server_too)) = (client.try_clone(), server.try_clone()) else {
            continue;
        };
        std::thread::spawn(move || {
            pass(client, server);
        });
        std::thread::spawn(move || {
            pass(server_too, client_too);
        });
    }
}

trait End {
    fn end(&self);
}

impl End for TcpStream {
    fn end(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
}

impl End for UnixStream {
    fn end(&self) {
        let _ = self.shutdown(Shutdown::Write);
    }
}

fn pass(mut from: impl Read, mut to: impl Write + End) {
    let _ = std::io::copy(&mut from, &mut to);
    to.end();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> Policy {
        Policy {
            work: "/home/me/state".into(),
            read: vec!["/home/me/bin/agent".into()],
            write: vec!["/home/me/state".into()],
            protect: vec!["/home/me/state/settings.json".into()],
            tmp: "/tmp/akasha-x".into(),
            gate: None,
            door: Door::Socket("/run/door".into()),
            record: "/r".into(),
        }
    }

    #[test]
    fn what_is_protected_is_covered_after_the_folder_around_it() {
        let args = arguments(&policy(), Path::new("/d"), &|_| true).unwrap();
        let at = |path: &str| args.iter().position(|arg| arg == path).unwrap();
        assert_eq!(args[at("/home/me/state") - 1], "--bind");
        assert_eq!(args[at("/home/me/state/settings.json") - 1], "--ro-bind");
        assert!(at("/home/me/state") < at("/home/me/state/settings.json"));
        assert!(at("/tmp") < at("/tmp/akasha-x"));
    }

    /// Otherwise what is written beside an opened folder seems to be kept.
    #[test]
    fn the_imitated_folders_take_nothing_once_they_are_built() {
        let args = arguments(&policy(), Path::new("/d"), &|_| true).unwrap();
        let sealed = args.iter().position(|arg| arg == "--remount-ro").unwrap();
        assert_eq!(args[sealed + 1], "/");
        let builds = ["--bind", "--ro-bind", "--symlink", "--dir"];
        assert!(
            !args[sealed..]
                .iter()
                .any(|arg| builds.iter().any(|b| arg == b))
        );
    }

    #[test]
    fn a_program_of_the_system_leaves_the_links_to_it_alone() {
        let mut policy = policy();
        policy.read = vec!["/bin/sh".into(), "/usr/bin/dash".into()];
        let args = arguments(&policy, Path::new("/d"), &|_| true).unwrap();
        assert!(!args.iter().any(|arg| arg == "/bin/sh"));
    }

    #[test]
    fn a_link_to_a_program_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("agent");
        std::os::unix::fs::symlink("../lib/agent", &link).unwrap();
        let mut policy = policy();
        policy.read = vec![link.clone()];
        let args = arguments(&policy, Path::new("/d"), &|_| true).unwrap();
        let at = args.iter().position(|arg| *arg == link).unwrap();
        assert_eq!(args[at - 2..at], ["--symlink", "../lib/agent"]);
    }

    #[test]
    fn what_cannot_be_covered_keeps_the_agent_from_starting() {
        let missing = |path: &Path| !path.ends_with("settings.json");
        let args = arguments(&policy(), Path::new("/d"), &missing);
        assert!(matches!(args, Err(Error::NotConfined(_))));
    }

    #[test]
    fn an_agent_without_a_proxy_is_not_started() {
        let mut policy = policy();
        policy.door = Door::Port(1);
        assert!(matches!(command(&policy, &[]), Err(Error::NotConfined(_))));
    }
}
