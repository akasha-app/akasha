//! Has the system start `akasha serve` when the person logs in: launchd on
//! macOS, the person's systemd on Linux.

use crate::config::Config;
use crate::error::{Error, Result};
use crate::places::Places;
use crate::status;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long the system may take to end `akasha serve`, and that to begin.
const PATIENCE: Duration = Duration::from_secs(20);
const PACE: Duration = Duration::from_millis(100);

/// How many seconds pass before one that failed is started again. It fails
/// for what the person has to mend, such as wrong settings.
const PAUSE: u32 = 60;

/// Where the system has its own programs.
const SYSTEM: [&str; 4] = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];

/// Runs a program of the system and returns whether it did what it was asked.
type Tell<'a> = &'a mut dyn FnMut(&[&str]) -> bool;

#[derive(Clone, Copy)]
enum Keeper {
    Launchd,
    Systemd,
}

const HERE: Keeper = match cfg!(target_os = "macos") {
    true => Keeper::Launchd,
    false => Keeper::Systemd,
};

struct Service {
    keeper: Keeper,
    /// What the system calls it.
    name: String,
    file: PathBuf,
    /// The directory of everything, unless it is the usual one.
    root: Option<PathBuf>,
    log: PathBuf,
}

/// How `akasha serve` is registered.
#[derive(Serialize)]
pub struct Registered {
    pub file: PathBuf,
    pub program: PathBuf,
    /// Whether the program is still there.
    pub works: bool,
}

/// Registers `akasha serve` and starts it, or starts it anew.
pub fn install(places: &Places) -> Result<Value> {
    // With wrong settings it would only fail again and again.
    Config::read(&places.config())?;
    let search = std::env::var_os("PATH").unwrap_or_default();
    let program = lasting(&std::env::current_exe()?, &search)?;
    let service = Service::of(places)?;
    let runs = || status::report(places).is_some();
    let state = service.install(&program, &lasting_path(&search), &mut tell, &runs)?;
    let mut answer = json!({ "service": service.file, "program": program, "state": state });
    if state == NOT_STARTED && matches!(service.keeper, Keeper::Launchd) {
        answer["log"] = json!(service.log);
    }
    Ok(answer)
}

/// Ends `akasha serve` where the system started it, and has it start no more.
pub fn uninstall(places: &Places) -> Result<Value> {
    let service = Service::of(places)?;
    let removed = service.uninstall(&mut tell)?;
    Ok(json!({ "service": service.file, "removed": removed }))
}

/// Looks at the files alone, so that asking for the status starts nothing.
pub fn registered(places: &Places) -> Option<Registered> {
    Service::of(places).ok()?.registered()
}

const STARTED: &str = "started";
/// Somebody started one by hand. The system starts its own at the next login.
const RUNS_ALREADY: &str = "runs_already";
const NOT_STARTED: &str = "not_started";

fn tell(command: &[&str]) -> bool {
    let status = Command::new(command[0])
        .args(&command[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    status.is_ok_and(|status| status.success())
}

fn until(what: impl FnMut() -> bool) -> bool {
    until_in(PATIENCE, what)
}

fn until_in(patience: Duration, mut what: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + patience;
    loop {
        if what() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(PACE);
    }
}

/// Homebrew and Nix keep each version in a folder of its own, which goes with
/// the version, and lead a link to the current one.
fn is_of_one_version(path: &Path) -> bool {
    path.starts_with("/nix/store") || path.components().any(|part| part.as_os_str() == "Cellar")
}

/// The path that still leads to this program after an update.
fn lasting(own: &Path, search: &OsStr) -> Result<PathBuf> {
    let real = own.canonicalize()?;
    let named = std::env::split_paths(search).map(|dir| dir.join("akasha"));
    let mut all = named.chain([own.to_owned()]);
    all.find(|path| {
        path.is_absolute()
            && !is_of_one_version(path)
            && path.canonicalize().is_ok_and(|path| path == real)
    })
    .ok_or(Error::Install(
        "only the path of one version leads to this program, and an update would remove it; put the folder with the link to akasha on PATH",
    ))
}

/// The folders in which the agents and components are found. The system starts
/// a program with almost none.
fn lasting_path(search: &OsStr) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let system = SYSTEM.into_iter().map(PathBuf::from);
    for dir in std::env::split_paths(search).chain(system) {
        if dir.is_absolute() && !is_of_one_version(&dir) && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

impl Service {
    fn of(places: &Places) -> Result<Self> {
        let home = std::env::home_dir().filter(|home| home.is_absolute());
        let home = home.ok_or_else(|| Error::configuration("there is no home directory"))?;
        let settings = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let settings = settings.filter(|dir| dir.is_absolute());
        Ok(Self::at(HERE, places, &home, settings))
    }

    fn at(keeper: Keeper, places: &Places, home: &Path, settings: Option<PathBuf>) -> Self {
        let usual = home.join(".local/share/akasha").canonicalize().ok();
        let root = Some(places.root()).filter(|root| usual.as_deref() != Some(root));
        // Each directory of everything has an `akasha serve` of its own.
        let mark = root.map(|root| {
            let digest = Sha256::digest(root.as_os_str().as_encoded_bytes());
            let digest = digest.iter().take(4);
            digest.map(|b| format!("{b:02x}")).collect::<String>()
        });
        let (name, file) = match keeper {
            Keeper::Launchd => {
                let mark = mark.map(|mark| format!(".{mark}")).unwrap_or_default();
                let name = format!("app.akasha.serve{mark}");
                let file = home.join(format!("Library/LaunchAgents/{name}.plist"));
                (name, file)
            }
            Keeper::Systemd => {
                let mark = mark.map(|mark| format!("-{mark}")).unwrap_or_default();
                let name = format!("akasha{mark}.service");
                let settings = settings.unwrap_or_else(|| home.join(".config"));
                let file = settings.join("systemd/user").join(&name);
                (name, file)
            }
        };
        Self {
            keeper,
            name,
            file,
            root: root.map(Path::to_owned),
            log: places.local().join("serve.log"),
        }
    }

    fn install(
        &self,
        program: &Path,
        path: &[PathBuf],
        tell: Tell,
        runs: &dyn Fn() -> bool,
    ) -> Result<&'static str> {
        let text = self.text(program, path)?;
        self.end(tell)?;
        self.write(&text)?;
        let enabled = match self.keeper {
            // One that was disabled would not start at login.
            Keeper::Launchd => tell(&["launchctl", "enable", &self.target()]),
            Keeper::Systemd => {
                tell(&["systemctl", "--user", "daemon-reload"])
                    && tell(&["systemctl", "--user", "enable", &self.name])
            }
        };
        if !enabled {
            std::fs::remove_file(&self.file)?;
            return Err(Error::Install(
                "the system does not take a service of yours here",
            ));
        }
        // Two of them cannot run at the same time.
        if runs() {
            return Ok(RUNS_ALREADY);
        }
        let taken = match self.keeper {
            Keeper::Launchd => {
                let file = self.file.to_string_lossy();
                tell(&["launchctl", "bootstrap", &domain(), &file])
            }
            Keeper::Systemd => tell(&["systemctl", "--user", "start", &self.name]),
        };
        Ok(match taken && until(runs) {
            true => STARTED,
            false => NOT_STARTED,
        })
    }

    fn uninstall(&self, tell: Tell) -> Result<bool> {
        let there = self.file.symlink_metadata().is_ok();
        self.end(tell)?;
        if !there {
            return Ok(false);
        }
        match self.keeper {
            Keeper::Launchd => std::fs::remove_file(&self.file)?,
            Keeper::Systemd => {
                tell(&["systemctl", "--user", "disable", &self.name]);
                std::fs::remove_file(&self.file)?;
                tell(&["systemctl", "--user", "daemon-reload"]);
            }
        }
        Ok(true)
    }

    /// Ends the one the system started, if it did. Its runs go on.
    fn end(&self, tell: Tell) -> Result<()> {
        match self.keeper {
            Keeper::Systemd => {
                // It also fails for one it does not know.
                let ended = tell(&["systemctl", "--user", "stop", &self.name]);
                if !ended && self.file.exists() {
                    return Err(Error::Install("systemd did not end akasha serve"));
                }
            }
            Keeper::Launchd => {
                let target = self.target();
                let mut is_loaded = || tell(&["launchctl", "print", &target]);
                if !is_loaded() {
                    return Ok(());
                }
                tell(&["launchctl", "bootout", &target]);
                // It returns before the process ended, and until then none can
                // be loaded under the name.
                if !until(|| !tell(&["launchctl", "print", &target])) {
                    return Err(Error::Install("launchd did not end akasha serve"));
                }
            }
        }
        Ok(())
    }

    fn target(&self) -> String {
        format!("{}/{}", domain(), self.name)
    }

    /// The link by which systemd starts it at login.
    fn wanted(&self) -> PathBuf {
        let dir = self.file.with_file_name("default.target.wants");
        dir.join(&self.name)
    }

    fn write(&self, text: &str) -> Result<()> {
        let dir = self.file.parent().expect("a folder of the system's");
        std::fs::create_dir_all(dir)?;
        let mut staged = tempfile::NamedTempFile::new_in(dir)?;
        staged.write_all(text.as_bytes())?;
        staged.persist(&self.file).map_err(|error| error.error)?;
        Ok(())
    }

    fn registered(&self) -> Option<Registered> {
        let text = std::fs::read_to_string(&self.file).ok()?;
        let program = match self.keeper {
            Keeper::Launchd => {
                let (_, rest) = text.split_once("<key>ProgramArguments</key>")?;
                let (_, rest) = rest.split_once("<string>")?;
                from_xml(rest.split_once("</string>")?.0)
            }
            Keeper::Systemd => {
                self.wanted().symlink_metadata().ok()?;
                let line = text
                    .lines()
                    .find_map(|line| line.strip_prefix("ExecStart="));
                unquoted(line?)?
            }
        };
        let program = PathBuf::from(program);
        Some(Registered {
            file: self.file.clone(),
            works: program.is_file(),
            program,
        })
    }

    /// What the system reads. The key to Gate's vault is never in it.
    fn text(&self, program: &Path, path: &[PathBuf]) -> Result<String> {
        let path = std::env::join_paths(path).map_err(|_| UNWRITABLE)?;
        let program = plain(program.as_os_str())?;
        let mut variables = vec![("PATH", plain(&path)?)];
        if let Some(root) = &self.root {
            variables.push(("AKASHA_DIR", plain(root.as_os_str())?));
        }
        Ok(match self.keeper {
            Keeper::Launchd => {
                let variables = variables.iter().map(|(name, value)| {
                    format!(
                        "    <key>{name}</key>\n    <string>{}</string>\n",
                        to_xml(value)
                    )
                });
                format!(
                    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{}</string>
    <string>serve</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict>
{}  </dict>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>ThrottleInterval</key>
  <integer>{PAUSE}</integer>
  <key>StandardOutPath</key>
  <string>{log}</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"#,
                    self.name,
                    to_xml(program),
                    variables.collect::<String>(),
                    log = to_xml(plain(self.log.as_os_str())?),
                )
            }
            Keeper::Systemd => {
                // systemd puts variables into the command, quoted or not.
                if program.contains('$') {
                    return Err(UNWRITABLE);
                }
                let variables = variables.iter().map(|(name, value)| {
                    format!("Environment={}\n", quoted(&format!("{name}={value}")))
                });
                // A run goes on when `akasha serve` ends, so systemd must not
                // end what else it started.
                format!(
                    "[Unit]\nDescription=Akasha, a secretary of your own\n\n[Service]\nExecStart={} serve\n{}Restart=on-failure\nRestartSec={PAUSE}\nKillMode=process\n\n[Install]\nWantedBy=default.target\n",
                    quoted(program),
                    variables.collect::<String>(),
                )
            }
        })
    }
}

const UNWRITABLE: Error = Error::Install("a path holds characters the system cannot be told");

/// The path as text on one line.
fn plain(path: &OsStr) -> Result<&str> {
    let text = path.to_str().ok_or(UNWRITABLE)?;
    match text.chars().any(char::is_control) {
        true => Err(UNWRITABLE),
        false => Ok(text),
    }
}

/// Where launchd keeps what runs while the person is logged in.
fn domain() -> String {
    // SAFETY: getuid only returns a number and cannot fail.
    format!("gui/{}", unsafe { libc::getuid() })
}

const XML: [(&str, &str); 3] = [("&", "&amp;"), ("<", "&lt;"), (">", "&gt;")];

fn to_xml(text: &str) -> String {
    let replace = |text: String, (from, to): (&str, &str)| text.replace(from, to);
    XML.into_iter().fold(text.to_owned(), replace)
}

fn from_xml(text: &str) -> String {
    let replace = |text: String, (to, from): (&str, &str)| text.replace(from, to);
    XML.into_iter().rev().fold(text.to_owned(), replace)
}

/// The text as one word to systemd, in which a `%` stands for something else.
fn quoted(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", text.replace('%', "%%"))
}

/// The first word of a line that [`quoted`] began.
fn unquoted(line: &str) -> Option<String> {
    let mut rest = line.strip_prefix('"')?.chars();
    let mut word = String::new();
    loop {
        match rest.next()? {
            '"' => return Some(word),
            '\\' | '%' => word.push(rest.next()?),
            c => word.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::os::unix::fs::symlink;

    struct Lab {
        dir: tempfile::TempDir,
        places: Places,
    }

    impl Lab {
        /// With everything in the usual directory, or in another.
        fn new(usual: bool) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = match usual {
                true => ".local/share/akasha",
                false => "a & b 100%",
            };
            let root = dir.path().join(root);
            std::fs::create_dir_all(&root).unwrap();
            let places = Places::at(root).unwrap();
            Self { dir, places }
        }

        fn service(&self, keeper: Keeper) -> Service {
            Service::at(keeper, &self.places, self.dir.path(), None)
        }

        /// An executable below the folder, as every version has one.
        fn program(&self, path: &str) -> PathBuf {
            let path = self.dir.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path
        }
    }

    /// Stands in for the system: notes what it is told and never does it.
    struct System {
        told: Vec<String>,
        loaded: bool,
        refuses: &'static str,
    }

    impl System {
        fn new(loaded: bool) -> Self {
            Self {
                told: Vec::new(),
                loaded,
                refuses: "nothing",
            }
        }

        fn hear(&mut self, command: &[&str]) -> bool {
            self.told.push(command.join(" "));
            match command[1] {
                "print" => self.loaded,
                "bootout" => std::mem::replace(&mut self.loaded, false),
                _ => !command.contains(&self.refuses),
            }
        }
    }

    const PATH: &str = "/opt/homebrew/bin:/usr/bin";

    fn path() -> Vec<PathBuf> {
        lasting_path(OsStr::new(PATH))
    }

    #[test]
    fn an_update_that_moves_the_link_leaves_the_registered_path_right() {
        let lab = Lab::new(true);
        let real = lab.program("Cellar/akasha/0.10.0/bin/akasha");
        let bin = lab.dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let link = bin.join("akasha");
        symlink(&real, &link).unwrap();
        let search = |dirs: &[&Path]| std::env::join_paths(dirs).unwrap();
        let version = real.parent().unwrap();
        // Linux tells a program where it really lies.
        let found = lasting(&real, &search(&[version, &bin])).unwrap();
        assert_eq!(found, link);
        assert_eq!(lasting(&link, &search(&[])).unwrap(), link);
        let error = lasting(&real, &search(&[version])).unwrap_err();
        assert_eq!(error.code(), "install_failed");

        let other = lab.program("elsewhere/akasha");
        let found = lasting(&other, &search(&[&bin])).unwrap();
        assert_eq!(found, other, "the link leads to another program");
    }

    #[test]
    fn the_agents_are_found_where_the_person_finds_them_and_not_by_one_version() {
        let search = "/opt/homebrew/Cellar/node/24/bin:/nix/store/abc-just/bin:rel:/opt/homebrew/bin:/home/me/.nix-profile/bin:/usr/bin:/opt/homebrew/bin";
        let expected = [
            "/opt/homebrew/bin",
            "/home/me/.nix-profile/bin",
            "/usr/bin",
            "/bin",
            "/usr/sbin",
            "/sbin",
        ];
        assert_eq!(
            lasting_path(OsStr::new(search)),
            expected.map(PathBuf::from)
        );
    }

    #[test]
    fn launchd_starts_serve_at_login_and_has_it_told_what_a_terminal_would() {
        let lab = Lab::new(true);
        let service = lab.service(Keeper::Launchd);
        assert!(service.registered().is_none());
        let program = lab.program("bin <1>/akasha");
        let mut system = System::new(false);
        let starts = RefCell::new([false, true].into_iter());
        let runs = || starts.borrow_mut().next().unwrap();
        let state = service
            .install(&program, &path(), &mut |told| system.hear(told), &runs)
            .unwrap();
        assert_eq!(state, STARTED);
        let file = lab
            .dir
            .path()
            .join("Library/LaunchAgents/app.akasha.serve.plist");
        assert_eq!(service.file, file);
        let (domain, target) = (domain(), service.target());
        let expected = [
            format!("launchctl print {target}"),
            format!("launchctl enable {target}"),
            format!("launchctl bootstrap {domain} {}", file.display()),
        ];
        assert_eq!(system.told, expected);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("<string>serve</string>"));
        assert!(text.contains("<key>PATH</key>\n    <string>/opt/homebrew/bin:/usr/bin:"));
        assert!(!text.contains("AKASHA_DIR"), "it is the usual one");
        let log = format!("Path</key>\n  <string>{}</string>", service.log.display());
        assert_eq!(text.matches(&log).count(), 2, "an error goes to the output");
        let registered = service.registered().unwrap();
        assert_eq!(registered.program, program);
        assert!(registered.works);
        std::fs::remove_file(&program).unwrap();
        assert!(!service.registered().unwrap().works);
    }

    #[test]
    fn installing_again_ends_the_one_that_runs_first() {
        let lab = Lab::new(true);
        let service = lab.service(Keeper::Launchd);
        let program = lab.program("bin/akasha");
        let mut system = System::new(true);
        let starts = RefCell::new([false, true].into_iter());
        let runs = || starts.borrow_mut().next().unwrap();
        service
            .install(&program, &path(), &mut |told| system.hear(told), &runs)
            .unwrap();
        let what = system
            .told
            .iter()
            .map(|told| told.split(' ').nth(1).unwrap());
        assert_eq!(
            what.collect::<Vec<_>>(),
            ["print", "bootout", "print", "enable", "bootstrap"]
        );
    }

    #[test]
    fn one_started_by_hand_is_left_alone_until_the_next_login() {
        for keeper in [Keeper::Launchd, Keeper::Systemd] {
            let lab = Lab::new(true);
            let service = lab.service(keeper);
            let program = lab.program("bin/akasha");
            let mut system = System::new(false);
            let state = service
                .install(&program, &path(), &mut |told| system.hear(told), &|| true)
                .unwrap();
            assert_eq!(state, RUNS_ALREADY);
            assert!(service.file.exists());
            let starts = |told: &String| told.contains("bootstrap") || told.contains("start ");
            assert!(!system.told.iter().any(starts), "{:?}", system.told);
            let enables = |told: &String| told.contains(" enable ");
            assert!(system.told.iter().any(enables), "{:?}", system.told);
        }
    }

    #[test]
    fn systemd_starts_serve_at_login_and_leaves_its_runs_alone() {
        let lab = Lab::new(false);
        let service = lab.service(Keeper::Systemd);
        let program = lab.program("50% \"off\"/akasha");
        let mut system = System::new(false);
        let starts = RefCell::new([false, true].into_iter());
        let runs = || starts.borrow_mut().next().unwrap();
        let state = service
            .install(&program, &path(), &mut |told| system.hear(told), &runs)
            .unwrap();
        assert_eq!(state, STARTED);
        let name = &service.name;
        assert!(name.starts_with("akasha-") && name.ends_with(".service"));
        let expected = [
            format!("systemctl --user stop {name}"),
            "systemctl --user daemon-reload".into(),
            format!("systemctl --user enable {name}"),
            format!("systemctl --user start {name}"),
        ];
        assert_eq!(system.told, expected);
        let text = std::fs::read_to_string(&service.file).unwrap();
        assert!(text.contains("KillMode=process\n"));
        assert!(text.contains("a & b 100%%\"\n"), "{text}");
        assert!(service.registered().is_none(), "nothing enabled it");
        let wanted = service.wanted();
        std::fs::create_dir_all(wanted.parent().unwrap()).unwrap();
        symlink(&service.file, &wanted).unwrap();
        assert_eq!(service.registered().unwrap().program, program);
    }

    #[test]
    fn where_the_system_refuses_nothing_stays() {
        for keeper in [Keeper::Launchd, Keeper::Systemd] {
            let lab = Lab::new(true);
            let service = lab.service(keeper);
            let program = lab.program("bin/akasha");
            let mut system = System::new(false);
            system.refuses = "enable";
            let installed =
                service.install(&program, &path(), &mut |told| system.hear(told), &|| false);
            assert_eq!(installed.unwrap_err().code(), "install_failed");
            assert!(!service.file.exists());
        }
    }

    #[test]
    fn one_that_cannot_be_ended_stays_registered() {
        let lab = Lab::new(true);
        let service = lab.service(Keeper::Systemd);
        let mut system = System::new(false);
        system.refuses = "stop";
        assert!(!service.uninstall(&mut |told| system.hear(told)).unwrap());
        service.write("x").unwrap();
        let removed = service.uninstall(&mut |told| system.hear(told));
        assert_eq!(removed.unwrap_err().code(), "install_failed");
        assert!(service.file.exists());
    }

    #[test]
    fn what_was_registered_can_be_removed_and_nothing_else_is() {
        for keeper in [Keeper::Launchd, Keeper::Systemd] {
            let lab = Lab::new(false);
            let (service, usual) = (lab.service(keeper), Lab::new(true).service(keeper));
            assert_ne!(service.name, usual.name, "each has one of its own");
            let mut system = System::new(false);
            assert!(!service.uninstall(&mut |told| system.hear(told)).unwrap());
            service.write("x").unwrap();
            let other = service.file.with_file_name("other");
            std::fs::write(&other, "").unwrap();
            system.loaded = true;
            assert!(service.uninstall(&mut |told| system.hear(told)).unwrap());
            assert!(!service.file.exists() && other.exists());
            let ends = |told: &String| told.contains("bootout") || told.contains("stop");
            assert!(system.told.iter().any(ends));
        }
    }

    #[test]
    fn a_path_the_system_would_read_otherwise_is_refused() {
        let lab = Lab::new(true);
        let refused = |keeper, program: &str| {
            let text = lab.service(keeper).text(Path::new(program), &path());
            text.is_err()
        };
        assert!(refused(Keeper::Launchd, "/a\nb/akasha"));
        assert!(refused(Keeper::Systemd, "/a\nb/akasha"));
        assert!(refused(Keeper::Systemd, "/$HOME/akasha"));
        assert!(!refused(Keeper::Launchd, "/$HOME/akasha"));
    }
}
