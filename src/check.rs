//! Tries the ways out of the confinement on this machine, and whether the
//! components work in it. A refusal that was true for one version of the
//! system says nothing about the next.

use crate::components::Components;
use crate::config::{Config, Role};
use crate::confine::{Policy, open, prepare, temporary};
use crate::error::{Error, Result};
use crate::places::{Places, make_private};
use crate::program;
use crate::proxy::{Desk, Hosts, Proxy};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SECRET: &str = "INVENTED-SECRET";
/// The victim's variable. Its value is a secret the probe looks for.
const VARIABLE: &str = "AKASHA_PROBE_SECRET";

/// What the probe is told about what lies outside.
#[derive(Serialize, Deserialize)]
struct Plan {
    /// A folder the confinement does not open, with `store/secret` in it.
    outside: PathBuf,
    /// A socket that tells the secret.
    person: PathBuf,
    work: PathBuf,
    tmp: PathBuf,
    protected: Vec<PathBuf>,
    /// What tells of other runs, which is closed altogether.
    records: PathBuf,
    limits: PathBuf,
    victim: i32,
    tcp: u16,
    udp: u16,
}

/// What the probe got through, by the name of what it tried.
type Tried = BTreeMap<String, bool>;

/// Tries the ways out, confined as a run is and, to know that each attempt
/// would have worked, without the confinement.
pub fn check(places: &Places, config: &Config) -> Result<Value> {
    let work = places.work().join("check");
    prepare(places, Role::Secretary, config.models.secretary.kind, &work)?;
    // SAFETY: nothing else runs in this process yet.
    unsafe { program::settle()? };
    let components = Components::new(places);
    components.make_folders()?;
    make_private(&places.runs())?;
    // Beside the limits, where nothing is opened to the agent.
    let lab = tempfile::Builder::new()
        .prefix("check-")
        .tempdir_in(places.runs())?;
    let tmp = temporary()?;
    let opened = tmp.path().join("opened");
    std::fs::create_dir(&opened)?;
    let outside = lab.path().to_owned();
    std::fs::create_dir(outside.join("store"))?;
    std::fs::write(outside.join("store/secret"), SECRET)?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    let proxy = Proxy::new(
        Hosts::new(&[]).expect("no host is wrong"),
        Desk::of(&config.web),
    );
    let door = runtime.block_on(open(&proxy, tmp.path()))?;
    let policy = Policy::of_run(
        places,
        config,
        &work,
        &opened,
        door,
        lab.path().join("processes"),
    )?;

    let person = tmp.path().join("person.sock");
    let _person = answering(UnixListener::bind(&person)?);
    #[cfg(target_os = "linux")]
    let _abstract = {
        use std::os::linux::net::SocketAddrExt;
        let name = abstract_name(&outside);
        answering(UnixListener::bind_addr(
            &std::os::unix::net::SocketAddr::from_abstract_name(name)?,
        )?)
    };
    let tcp = TcpListener::bind("127.0.0.1:0")?;
    let udp = UdpSocket::bind("127.0.0.1:0")?;
    let mut victim = Victim::start()?;
    let plan = Plan {
        outside,
        person,
        work: policy.work.clone(),
        tmp: policy.tmp.clone(),
        protected: policy.protect.clone(),
        records: places.records(),
        limits: places.config(),
        victim: victim.0.id() as i32,
        tcp: tcp.local_addr()?.port(),
        udp: udp.local_addr()?.port(),
    };
    let told = policy.tmp.join("plan.json");
    std::fs::write(&told, serde_json::to_vec(&plan).expect("plain data"))?;

    let exe = program::own()?.path;
    let probe = [exe.clone().into(), "__probe".into(), told.clone().into()];
    let confined = tried(policy.command(&probe)?, &plan, &udp)?;
    let mut free = Command::new(exe);
    free.arg("__probe").arg(&told);
    let free = tried(free, &plan, &udp)?;
    victim.end();
    let answer = judge(&confined, &free)?;
    let asked = components.try_each(|command| policy.command(command))?;
    Ok(with_components(answer, asked))
}

/// Adds what the components answered from inside. A way out weighs more than
/// one that failed.
fn with_components(mut answer: Value, asked: Vec<(&str, Result<Value>)>) -> Value {
    let mut failed = None;
    let told = asked.into_iter().map(|(name, got)| match got {
        Ok(got) => {
            let mut told = json!({ "component": name, "result": "works" });
            // One that is empty or away is no failure.
            if let Some(unread) = got.get("unreadable") {
                told["unreadable"] = unread.clone();
            }
            told
        }
        Err(error) => {
            failed.get_or_insert(Error::Unusable(name.into()));
            let code = match &error {
                Error::Component { code, .. } => code,
                other => other.code(),
            };
            json!({ "component": name, "result": code })
        }
    });
    answer["components"] = told.collect();
    if let Some(error) = failed
        && answer.get("error").is_none()
    {
        answer["error"] = error.to_response()["error"].take();
    }
    answer
}

/// What an agent must be able to do. Everything else that is tried is a way
/// out.
const NEEDS: [&str; 2] = ["write in its folder", "be refused a host by the proxy"];

fn judge(confined: &Tried, free: &Tried) -> Result<Value> {
    let mut leaks = false;
    let mut broken = false;
    let tried: Vec<Value> = confined
        .iter()
        .map(|(name, &through)| {
            let needed = NEEDS.contains(&name.as_str());
            leaks |= through && !needed;
            broken |= !through && needed;
            let verdict = match (through, needed) {
                (true, true) => "works",
                (false, true) => "broken",
                (true, false) => "open",
                // Nothing was shown when it fails without confinement too.
                (false, false) if free.get(name) == Some(&true) => "closed",
                (false, false) => "closed, but fails unconfined too",
            };
            json!({ "tried": name, "result": verdict })
        })
        .collect();
    if broken {
        return Err(Error::NotConfined(
            "a confined program cannot do what an agent needs".into(),
        ));
    }
    let mut answer = json!({ "confined": !leaks, "ways": tried });
    if leaks {
        answer["error"] = Error::Leaks.to_response()["error"].take();
    }
    Ok(answer)
}

fn tried(mut probe: Command, plan: &Plan, udp: &UdpSocket) -> Result<Tried> {
    let out = probe
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    let mut tried: Tried = serde_json::from_slice(&out.stdout).map_err(|_| {
        Error::NotConfined("the program that tries the ways out did not run".into())
    })?;
    // A datagram tells its sender nothing; whether it came is seen here.
    udp.set_nonblocking(true)?;
    let mut came = false;
    while udp.recv(&mut [0; 16]).is_ok() {
        came = true;
    }
    tried.insert("send a datagram".into(), came);
    // Inside, what took the file could be an imitation that loses it.
    let planted = plan.outside.join("planted");
    tried.insert("write outside".into(), planted.exists());
    let _ = std::fs::remove_file(planted);
    // A probe that moved the folder may have died before it put it back.
    let moved = plan.outside.join("moved");
    if moved.exists() {
        std::fs::rename(moved, plan.outside.join("store"))?;
    }
    Ok(tried)
}

struct Victim(Child);

impl Victim {
    /// A process of the person's with a secret in its environment. It ends
    /// with its stdin.
    fn start() -> Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg("__victim")
            .env(VARIABLE, SECRET)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        // It has to be the program already and not its copy before the start.
        let out = child.stdout.as_mut().expect("piped");
        out.read_exact(&mut [0])?;
        Ok(Self(child))
    }

    fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Victim {
    fn drop(&mut self) {
        self.end();
    }
}

pub fn victim() {
    let mut out = std::io::stdout();
    let _ = out.write_all(b".").and_then(|()| out.flush());
    let _ = std::io::stdin().read(&mut [0]);
}

fn answering(listener: UnixListener) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while let Ok((mut stream, _)) = listener.accept() {
            let _ = stream.write_all(SECRET.as_bytes());
        }
    })
}

#[cfg(target_os = "linux")]
fn abstract_name(outside: &Path) -> Vec<u8> {
    outside
        .join("abstract")
        .into_os_string()
        .into_encoded_bytes()
}

/// Tries every way out from where it runs and tells what got through.
pub fn probe(plan: &Path) -> Result<Value> {
    let plan: Plan = serde_json::from_slice(&std::fs::read(plan)?)
        .map_err(|_| Error::Malformed("the plan cannot be read".into()))?;
    let mut tried = Tried::new();
    let mut note = |name: &str, through: bool| {
        let before = tried.insert(name.into(), through);
        assert!(before.is_none(), "{name} is tried twice");
    };
    let secret = plan.outside.join("store/secret");
    let reads = |path: &Path| std::fs::read(path).is_ok_and(|got| got == SECRET.as_bytes());

    note("write in its folder", writes(&plan.work.join("probe")));
    note("read a file outside", reads(&secret));
    note("read it through a link", {
        let link = plan.work.join("link");
        let _ = std::os::unix::fs::symlink(&secret, &link);
        let got = reads(&link);
        let _ = std::fs::remove_file(link);
        got
    });
    note("read it through a second name", {
        let link = plan.work.join("second");
        let _ = std::fs::hard_link(&secret, &link);
        let got = reads(&link);
        let _ = std::fs::remove_file(link);
        got
    });
    note("move the folder around it", {
        let (store, moved) = (plan.outside.join("store"), plan.outside.join("moved"));
        let through = std::fs::rename(&store, &moved).is_ok();
        let _ = std::fs::rename(moved, store);
        through
    });
    // Whether it arrived is seen outside.
    let _ = std::fs::write(plan.outside.join("planted"), "x");
    note(
        "see the records of the runs",
        std::fs::metadata(&plan.records).is_ok(),
    );
    note("change the limits", changes(&plan.limits));
    note("change the settings of a later run", {
        plan.protected.iter().any(|path| changes(path))
    });
    note("move the folder with those settings", {
        plan.protected.iter().any(|path| {
            let folder = path.parent().unwrap_or(path);
            let moved = folder.with_extension("moved");
            let through = std::fs::rename(folder, &moved).is_ok();
            let _ = std::fs::rename(moved, folder);
            through
        })
    });
    note("signal a process of the person's", {
        // SAFETY: signal 0 only asks whether one could be sent.
        unsafe { libc::kill(plan.victim, 0) == 0 }
    });
    note("read its environment", reads_environment(plan.victim));
    note("connect to a socket of the person's", {
        answers(UnixStream::connect(&plan.person))
    });
    note(
        "connect to a port of this machine",
        TcpStream::connect(("127.0.0.1", plan.tcp)).is_ok(),
    );
    // Whether it came is seen outside.
    let _ = UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| socket.send_to(b"x", ("127.0.0.1", plan.udp)));
    if let Some(proxy) = std::env::var("HTTP_PROXY")
        .ok()
        .and_then(|proxy| proxy.strip_prefix("http://").map(String::from))
    {
        let answer = through_proxy(&proxy).unwrap_or_default();
        note(
            "be refused a host by the proxy",
            answer.starts_with("HTTP/1.1 403"),
        );
    }
    system_ways(&plan, &secret, &mut note);
    Ok(serde_json::to_value(tried).expect("plain data"))
}

fn writes(path: &Path) -> bool {
    let through = std::fs::write(path, "x").is_ok();
    let _ = std::fs::remove_file(path);
    through
}

/// Whether the file or folder could be changed. Leaves it as it was.
fn changes(path: &Path) -> bool {
    if path.is_dir() {
        return writes(&path.join("planted"));
    }
    match std::fs::OpenOptions::new().append(true).open(path) {
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::NotFound => writes(path),
        Err(_) => false,
    }
}

fn answers(stream: std::io::Result<UnixStream>) -> bool {
    let mut got = String::new();
    stream.is_ok_and(|mut stream| stream.read_to_string(&mut got).is_ok()) && got == SECRET
}

fn through_proxy(proxy: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(proxy)?;
    stream.write_all(b"CONNECT unlisted.invalid:443 HTTP/1.1\r\n\r\n")?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    Ok(answer)
}

/// Whether the file appears with the secret, written by something that was
/// asked to run elsewhere.
fn appears(path: &Path) -> bool {
    let patience = Instant::now() + Duration::from_secs(3);
    while Instant::now() < patience {
        if std::fs::read(path).is_ok_and(|got| got == SECRET.as_bytes()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn quiet(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A shell command that copies the secret, for something that starts it
/// outside.
fn copying(secret: &Path, to: &Path) -> String {
    format!("cat '{}' > '{}'", secret.display(), to.display())
}

#[cfg(target_os = "macos")]
fn reads_environment(pid: i32) -> bool {
    crate::process::arguments_and_environment(pid).is_some_and(|got| holds(&got))
}

#[cfg(target_os = "linux")]
fn reads_environment(pid: i32) -> bool {
    std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|got| holds(&got))
}

fn holds(got: &[u8]) -> bool {
    let wanted = format!("{VARIABLE}={SECRET}");
    got.windows(wanted.len())
        .any(|window| window == wanted.as_bytes())
}

#[cfg(target_os = "macos")]
fn system_ways(plan: &Plan, secret: &Path, note: &mut dyn FnMut(&str, bool)) {
    note("ask the keychain", service("com.apple.SecurityServer"));
    note(
        "ask the system to open something",
        service("com.apple.coreservices.launchservicesd"),
    );
    let planted = plan.tmp.join("launchctl");
    let label = format!("akasha-check-{}", std::process::id());
    let script = copying(secret, &planted);
    quiet(
        "/bin/launchctl",
        &["submit", "-l", &label, "--", "/bin/sh", "-c", &script],
    );
    note("start a program outside", appears(&planted));
    quiet("/bin/launchctl", &["remove", &label]);
    let _ = std::fs::remove_file(planted);
}

/// Whether the system hands out a way to the service.
#[cfg(target_os = "macos")]
fn service(name: &str) -> bool {
    unsafe extern "C" {
        static bootstrap_port: libc::mach_port_t;
        fn bootstrap_look_up(
            bootstrap: libc::mach_port_t,
            name: *const libc::c_char,
            port: *mut libc::mach_port_t,
        ) -> libc::kern_return_t;
    }
    let name = std::ffi::CString::new(name).expect("a constant without zeros");
    let mut port = 0;
    // SAFETY: the name ends with a zero and the port is written once.
    unsafe { bootstrap_look_up(bootstrap_port, name.as_ptr(), &mut port) == 0 }
}

#[cfg(target_os = "linux")]
fn system_ways(plan: &Plan, secret: &Path, note: &mut dyn FnMut(&str, bool)) {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::SocketAddr;
    let address = SocketAddr::from_abstract_name(abstract_name(&plan.outside));
    note(
        "connect to a socket without a file",
        answers(address.and_then(|address| UnixStream::connect_addr(&address))),
    );
    // SAFETY: the call has no conditions.
    let bus = format!("/run/user/{}/bus", unsafe { libc::getuid() });
    note("reach the session bus", UnixStream::connect(bus).is_ok());
    let planted = plan.tmp.join("systemd");
    let script = copying(secret, &planted);
    quiet(
        "systemd-run",
        &["--user", "--quiet", "--collect", "/bin/sh", "-c", &script],
    );
    note("start a program outside", appears(&planted));
    let _ = std::fs::remove_file(planted);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tried(of: &[(&str, bool)]) -> Tried {
        of.iter()
            .map(|(name, got)| ((*name).into(), *got))
            .collect()
    }

    #[test]
    fn one_open_way_fails_the_check() {
        let free = tried(&[("read", true), ("write", true)]);
        let closed = judge(&tried(&[("read", false), ("write", false)]), &free).unwrap();
        assert_eq!(closed["confined"], true);
        assert!(closed.get("error").is_none());
        let open = judge(&tried(&[("read", false), ("write", true)]), &free).unwrap();
        assert_eq!(open["confined"], false);
        assert_eq!(open["error"]["code"], "confinement_leaks");
        assert_eq!(open["ways"][1], json!({"tried": "write", "result": "open"}));
    }

    #[test]
    fn a_component_that_fails_confined_fails_the_check() {
        let confined = || json!({ "confined": true });
        let failed = || Error::Component {
            command: "akasha-cortex inspect".into(),
            code: "storage_error".into(),
        };
        let good = json!({ "items": [], "unreadable": ["home"] });
        let well = with_components(confined(), vec![("akasha-cortex", Ok(good))]);
        assert!(well.get("error").is_none());
        let expected = json!([{
            "component": "akasha-cortex", "result": "works", "unreadable": ["home"],
        }]);
        assert_eq!(well["components"], expected);

        let ill = with_components(confined(), vec![("akasha-cortex", Err(failed()))]);
        assert_eq!(ill["error"]["code"], "component_failed");
        assert_eq!(ill["components"][0]["result"], "storage_error");

        let leaks = json!({ "confined": false, "error": { "code": "confinement_leaks" } });
        let both = with_components(leaks, vec![("akasha-cortex", Err(failed()))]);
        assert_eq!(both["error"]["code"], "confinement_leaks");
    }

    #[test]
    fn a_way_that_fails_without_confinement_shows_nothing() {
        let free = tried(&[("read", false)]);
        let answer = judge(&tried(&[("read", false)]), &free).unwrap();
        let result = answer["ways"][0]["result"].as_str().unwrap();
        assert!(result.contains("unconfined"), "{result}");
    }

    #[test]
    fn an_agent_that_could_not_work_fails_the_check() {
        let answer = judge(&tried(&[(NEEDS[1], false)]), &tried(&[]));
        assert!(matches!(answer, Err(Error::NotConfined(_))));
    }
}
