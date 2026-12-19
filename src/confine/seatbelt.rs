use super::{Door, Policy};
use crate::error::{Error, Result};
use crate::process::{self, Process};
use std::collections::BTreeSet;
use std::ffi::{CString, OsString};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const NAME: &str = "sandbox-exec";

/// What the system's programs need to read. The rest of the disk, the home
/// folder above all, is closed unless the policy opens it.
const SYSTEM: &[&str] = &[
    "/System",
    "/usr",
    "/bin",
    "/sbin",
    "/opt",
    "/nix",
    "/Applications/Xcode.app",
    "/Library/Apple",
    "/Library/Developer",
    "/Library/Frameworks",
    "/Library/Java",
    "/Library/Perl",
    "/Library/Preferences/Logging",
    "/private/etc",
    "/private/var/db/dyld",
    "/private/var/db/timezone",
    "/private/var/db/xcode_select_link",
    "/private/var/select",
];

/// The services the agents need. The keychain's is not among them: it opens
/// as a whole, with every password of the person. Neither are those that
/// start programs.
const SERVICES: &[&str] = &[
    "com.apple.system.opendirectoryd.libinfo",
    "com.apple.system.opendirectoryd.membership",
    "com.apple.system.notification_center",
    "com.apple.system.logger",
    "com.apple.logd",
    "com.apple.trustd.agent",
    "com.apple.SystemConfiguration.configd",
];

const BASE: &str = r#"(version 1)
(deny default)
; Denying by default leaves some operations open, so those are named.
(deny process-info* signal job-creation appleevent-send lsopen)
(allow process-fork)
(allow signal (target same-sandbox))
(allow process-info* (target same-sandbox))
(allow process-info-codesignature)
(allow mach-priv-task-port mach-task-name (target same-sandbox))
(allow sysctl-read)
; kern.procargs2 gives the environment of every process of the user. Only the
; prefix form matches it, and only together with denying process-info*.
(deny sysctl-read (sysctl-name-prefix "kern.procargs"))
(allow ipc-posix-sem)
(allow ipc-posix-shm-read* (ipc-posix-name "apple.shm.notification_center"))
(allow file-read* (literal "/") (literal "/dev") (subpath "/dev/fd")
  (literal "/dev/null") (literal "/dev/zero") (literal "/dev/random") (literal "/dev/urandom")
  (literal "/dev/autofs_nowait") (literal "/dev/dtracehelper") (literal "/dev/tty"))
(allow file-write-data (literal "/dev/null") (literal "/dev/zero") (literal "/dev/dtracehelper")
  (literal "/dev/tty") (subpath "/dev/fd"))
(allow file-ioctl (literal "/dev/dtracehelper") (literal "/dev/tty"))
; Terminals the agent opened itself, not those the person works in.
(allow pseudo-tty)
(allow file-read* file-write* file-ioctl (literal "/dev/ptmx"))
(allow file-read* file-write* file-ioctl
  (require-all (regex #"^/dev/ttys[0-9]+$") (extension "com.apple.sandbox.pty")))
(allow file-read-metadata (literal "/tmp") (literal "/var") (literal "/etc") (literal "/home"))
; Claude Code notes its folder there after each command, and takes every
; command for failed when it cannot.
(allow file-read* file-write* (regex #"^/private/tmp/claude-[0-9a-f]+-cwd$"))
"#;

pub fn command(policy: &Policy, command: &[OsString]) -> Result<Command> {
    let mut confined = Command::new("/usr/bin/sandbox-exec");
    confined
        .arg("-p")
        .arg(profile(policy)?)
        .arg("--")
        .args(command)
        // Codex asks the keychain for certificates otherwise.
        .env("SSL_CERT_FILE", "/etc/ssl/cert.pem");
    Ok(confined)
}

/// The name of a service that does not exist and that only the processes of
/// one run may look up. They are found by it.
fn mark(tmp: &Path) -> String {
    format!("akasha.run:{}", tmp.display())
}

pub fn strays(tmp: &Path) -> Vec<Process> {
    CString::new(mark(tmp)).map_or_else(|_| Vec::new(), |mark| process::confined_to(&mark))
}

pub fn port(policy: &Policy) -> u16 {
    match policy.door {
        Door::Port(port) => port,
        Door::Socket(_) => 0,
    }
}

fn profile(policy: &Policy) -> Result<String> {
    let Door::Port(port) = policy.door else {
        return Err(Error::NotConfined("the proxy has no port".into()));
    };
    let mut text = String::from(BASE);
    let mut rule = |operations: &str, filters: &[String]| {
        if !filters.is_empty() {
            writeln!(text, "({operations}\n  {})", filters.join("\n  ")).expect("into a string");
        }
    };

    let mark = mark(&policy.tmp);
    let services = SERVICES.iter().copied().chain([mark.as_str()]);
    let services = filters("global-name", services)?;
    rule("allow mach-lookup", &services);

    let writable: Vec<&PathBuf> = policy.write.iter().chain([&policy.tmp]).collect();
    let mut open = Vec::new();
    for path in SYSTEM.iter().map(Path::new) {
        open.push(filter("subpath", path)?);
    }
    let readable = || policy.read.iter().chain(&policy.gate);
    for path in readable().chain(writable.iter().copied()) {
        open.push(filter("subpath", path)?);
    }
    rule("allow file-read* file-map-executable process-exec", &open);

    let writes = filters("subpath", writable.iter().copied())?;
    rule("allow file-write* file-link", &writes);

    // Programs look at each folder on the way to a file.
    let above: BTreeSet<&Path> = readable()
        .chain(writable.iter().copied())
        .flat_map(|path| path.ancestors().skip(1))
        .collect();
    rule("allow file-read-metadata", &filters("literal", above)?);

    // A folder that can be moved takes what is protected in it along.
    let mut fixed: BTreeSet<&Path> = writable.iter().map(|path| path.as_path()).collect();
    for path in &policy.protect {
        let inside = |above: &&Path| writable.iter().any(|folder| above.starts_with(folder));
        fixed.extend(path.ancestors().skip(1).filter(inside));
    }
    rule("deny file-write-unlink", &filters("literal", fixed)?);
    rule(
        "deny file-write* file-link",
        &filters("subpath", &policy.protect)?,
    );

    let own = filter("subpath", &policy.tmp)?;
    let mut outbound = vec![format!("(remote ip \"localhost:{port}\")"), own.clone()];
    outbound.extend(filters("subpath", &policy.gate)?);
    rule("allow network-outbound", &outbound);
    rule(
        "allow network-bind network-inbound",
        &[format!("(local unix-socket {own})")],
    );
    rule("allow system-socket", &["(socket-domain AF_UNIX)".into()]);
    Ok(text)
}

fn filters<'a>(
    kind: &str,
    paths: impl IntoIterator<Item = impl AsRef<Path> + 'a>,
) -> Result<Vec<String>> {
    paths
        .into_iter()
        .map(|path| filter(kind, path.as_ref()))
        .collect()
}

fn filter(kind: &str, path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .filter(|text| !text.chars().any(char::is_control))
        .ok_or_else(|| Error::NotConfined("a path cannot be written in its profile".into()))?;
    let text = text.replace('\\', r"\\").replace('"', "\\\"");
    Ok(format!("({kind} \"{text}\")"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> Policy {
        Policy {
            work: "/Users/me/state".into(),
            read: vec!["/Users/me/bin/agent".into()],
            write: vec!["/Users/me/state".into()],
            protect: vec!["/Users/me/state/a/settings.json".into()],
            tmp: "/private/tmp/akasha-x".into(),
            gate: Some("/Users/me/gate/entrances/runs/r1".into()),
            door: Door::Port(4242),
            record: "/r".into(),
        }
    }

    #[test]
    fn a_path_cannot_add_a_rule() {
        let mut policy = policy();
        policy.read = vec!["/a\")(allow default)(\"".into()];
        let profile = profile(&policy).unwrap();
        assert!(profile.contains(r#"(subpath "/a\")(allow default)(\"")"#));
        policy.read = vec!["/a\nb".into()];
        assert!(super::profile(&policy).is_err());
    }

    #[test]
    fn folders_that_hold_something_protected_cannot_be_moved() {
        let profile = profile(&policy()).unwrap();
        let fixed = profile.split("deny file-write-unlink").nth(1).unwrap();
        let fixed = fixed.split("(deny").next().unwrap();
        assert!(fixed.contains(r#"(literal "/Users/me/state")"#));
        assert!(fixed.contains(r#"(literal "/Users/me/state/a")"#));
        assert!(!fixed.contains(r#"(literal "/Users/me")"#));
    }

    #[test]
    fn the_entrance_to_gate_can_be_reached_and_not_replaced() {
        let profile = profile(&policy()).unwrap();
        let entrance = r#"(subpath "/Users/me/gate/entrances/runs/r1")"#;
        let rule = |name: &str| {
            profile
                .split(name)
                .nth(1)
                .unwrap()
                .split("\n(")
                .next()
                .unwrap()
        };
        assert!(rule("(allow network-outbound").contains(entrance));
        assert!(!rule("(allow file-write* file-link").contains(entrance));
    }

    #[test]
    fn an_agent_without_a_proxy_is_not_started() {
        let mut policy = policy();
        policy.door = Door::Socket("/s".into());
        assert!(matches!(command(&policy, &[]), Err(Error::NotConfined(_))));
    }
}
