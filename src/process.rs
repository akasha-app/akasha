use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// A process and when it started, as its number alone may belong to another
/// one by the time it is looked at again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Process {
    pub pid: i32,
    pub started: u64,
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    process: Process,
    parent: i32,
}

impl Process {
    pub fn current() -> Option<Self> {
        Self::of(std::process::id() as i32)
    }

    pub fn of(pid: i32) -> Option<Self> {
        entry(pid).map(|entry| entry.process)
    }

    /// Whether it still runs. One that ended and was not collected by its
    /// parent does not.
    pub fn runs(self) -> bool {
        Self::of(self.pid) == Some(self)
    }

    /// Tells a process that stays that there is news for it. It ends any other.
    pub(crate) fn wake(self) {
        self.signal(libc::SIGUSR1);
    }

    fn signal(self, signal: i32) {
        if self.runs() {
            // SAFETY: kill only sends a signal to the process it names.
            unsafe { libc::kill(self.pid, signal) };
        }
    }
}

/// `roots` and everything they started that still runs.
///
/// A process whose parent ended belongs to nobody here, so whoever wants to
/// end everything has to look while the parents still run.
pub fn descendants(roots: &[Process]) -> Vec<Process> {
    let all: Vec<Entry> = pids().into_iter().filter_map(entry).collect();
    let mut found: Vec<Process> = roots.iter().copied().filter(|root| root.runs()).collect();
    let mut seen: HashSet<i32> = found.iter().map(|process| process.pid).collect();
    let mut next = 0;
    while next < found.len() {
        let parent = found[next].pid;
        for child in all.iter().filter(|entry| entry.parent == parent) {
            if seen.insert(child.process.pid) {
                found.push(child.process);
            }
        }
        next += 1;
    }
    found
}

/// Ends the processes and everything they started: asks first, then forces.
pub fn end(roots: &[Process]) {
    let all = descendants(roots);
    for process in &all {
        process.signal(libc::SIGTERM);
    }
    let patience = Instant::now() + Duration::from_secs(2);
    while all.iter().any(|process| process.runs()) && Instant::now() < patience {
        std::thread::sleep(Duration::from_millis(20));
    }
    // What was started in the meantime is found below what still runs.
    for process in descendants(&all) {
        process.signal(libc::SIGKILL);
    }
}

/// The processes of this user that were started with `path` among their
/// arguments or in their environment. macOS does not show the environment of
/// its own programs.
pub fn that_name(path: &std::path::Path) -> Vec<Process> {
    use std::os::unix::ffi::OsStrExt;
    let path = path.as_os_str().as_bytes();
    let names = |pid: &i32| {
        let told = arguments_and_environment(*pid).unwrap_or_default();
        told.windows(path.len()).any(|window| window == path)
    };
    let named = pids().into_iter().filter(names);
    named.filter_map(Process::of).collect()
}

/// The processes whose confinement lets them look up the service `name` and
/// not every service. No process can leave its confinement, or hide it.
///
/// Their environment would tell less: macOS does not show that of its own
/// programs, such as a shell.
#[cfg(target_os = "macos")]
pub fn confined_to(name: &std::ffi::CStr) -> Vec<Process> {
    // <sandbox/private.h>, as browsers use it too.
    const GLOBAL_NAME: libc::c_int = 2;
    unsafe extern "C" {
        fn sandbox_check(
            pid: libc::pid_t,
            operation: *const libc::c_char,
            filter: libc::c_int,
            ...
        ) -> libc::c_int;
    }
    let allowed = |pid: i32, name: &std::ffi::CStr| {
        // SAFETY: both strings end with a zero byte and outlive the call.
        let denied =
            unsafe { sandbox_check(pid, c"mach-lookup".as_ptr(), GLOBAL_NAME, name.as_ptr()) };
        denied == 0
    };
    pids()
        .into_iter()
        .filter(|pid| allowed(*pid, name) && !allowed(*pid, c"akasha.none"))
        .filter_map(Process::of)
        .collect()
}

/// What the system tells about a process of this user, its strings divided
/// by zero bytes.
#[cfg(target_os = "macos")]
pub fn arguments_and_environment(pid: i32) -> Option<Vec<u8>> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut got = vec![0u8; 1 << 20];
    let mut size = got.len();
    // SAFETY: the call writes at most `size` bytes into the buffer.
    let failed = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            3,
            got.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (failed == 0).then(|| {
        got.truncate(size);
        got
    })
}

/// What the system tells about a process of this user, its strings divided
/// by zero bytes.
#[cfg(target_os = "linux")]
pub fn arguments_and_environment(pid: i32) -> Option<Vec<u8>> {
    let mut told = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    told.extend(std::fs::read(format!("/proc/{pid}/environ")).ok()?);
    Some(told)
}

#[cfg(target_os = "macos")]
fn pids() -> Vec<i32> {
    // SAFETY: with no buffer the call only counts, and then it writes at most
    // as many bytes as the buffer has.
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize;
        let mut pids = vec![0i32; count + 64];
        let bytes = std::mem::size_of_val(pids.as_slice()) as i32;
        let count = libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes).max(0) as usize;
        pids.truncate(count);
        pids
    }
}

#[cfg(target_os = "macos")]
fn entry(pid: i32) -> Option<Entry> {
    // SAFETY: the structure is plain data, and the call is told its size.
    let info = unsafe {
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        let got = libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            std::ptr::from_mut(&mut info).cast(),
            size,
        );
        (got == size).then_some(info)?
    };
    (info.pbi_status != libc::SZOMB).then_some(Entry {
        process: Process {
            pid,
            started: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
        },
        parent: info.pbi_ppid as i32,
    })
}

#[cfg(target_os = "linux")]
fn pids() -> Vec<i32> {
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect()
}

#[cfg(target_os = "linux")]
fn entry(pid: i32) -> Option<Entry> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The program's name comes before and may itself hold a parenthesis.
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    if matches!(*fields.first()?, "Z" | "X") {
        return None;
    }
    Some(Entry {
        process: Process {
            pid,
            started: fields.get(19)?.parse().ok()?,
        },
        parent: fields.get(1)?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};

    fn shell(script: &str) -> Child {
        Command::new("/bin/sh")
            .args(["-c", script])
            .spawn()
            .unwrap()
    }

    fn until(what: impl Fn() -> bool) {
        let patience = Instant::now() + Duration::from_secs(5);
        while !what() {
            assert!(Instant::now() < patience, "it did not happen");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn ending_a_process_ends_what_it_started_even_if_that_ignores_being_asked() {
        let mut child = shell("trap '' TERM; (trap '' TERM; sleep 60 & wait) & wait");
        let root = Process::of(child.id() as i32).unwrap();
        until(|| descendants(&[root]).len() >= 3);
        let all = descendants(&[root]);
        end(&[root]);
        child.wait().unwrap();
        until(|| !all.iter().any(|process| process.runs()));
    }

    #[test]
    fn a_process_that_ended_does_not_run_even_before_it_is_collected() {
        let mut child = shell("exec sleep 60");
        let process = Process::of(child.id() as i32).unwrap();
        assert!(process.runs());
        child.kill().unwrap();
        until(|| !process.runs());
        child.wait().unwrap();
    }

    #[test]
    fn another_process_under_the_same_number_is_left_alone() {
        let mut child = shell("exec sleep 60");
        let process = Process::of(child.id() as i32).unwrap();
        let other = Process {
            started: process.started - 1,
            ..process
        };
        assert!(!other.runs());
        end(&[other]);
        assert!(process.runs());
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
