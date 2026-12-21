use akasha::config;
use akasha::inbox::{Inbox, State, Verdict};
use akasha::senses::{Change, Config, Engine, SourceResult};
use jiff::Timestamp;
use std::fs::{self, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use tempfile::TempDir;

pub const NOTES: &str = r#"
[[sources]]
id = "studio"
kind = "markdown"
root = "DIR/notes"
"#;
pub const NOTES_WITH_EXCLUSIONS: &str = r#"
senses.exclude.paths = ["DIR/notes/private"]
senses.exclude.text = ["CLIENT-PRIVATE"]
[[sources]]
id = "studio"
kind = "markdown"
root = "DIR/notes"
"#;
pub const ARCHIVE: &str = r#"
[[sources]]
id = "archive"
kind = "archive"
"#;
pub const CLAUDE: &str = r#"
[[sources]]
id = "claude"
kind = "claude"
root = "DIR/claude"
"#;

const NINE_O_CLOCK: i64 = 1_797_584_400; // 2026-12-18T09:00:00Z

const STAND_IN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/stand-ins/akasha-archive"
);

pub struct Fixture {
    dir: TempDir,
    config: String,
    now: i64,
}

impl Fixture {
    pub fn new(config: &str) -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
            config: String::new(),
            now: NINE_O_CLOCK,
        };
        fs::create_dir(fixture.path("data")).unwrap();
        symlink(STAND_IN, fixture.path("akasha-archive")).unwrap();
        Self {
            config: fixture.expand(config),
            ..fixture
        }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    pub fn expand(&self, text: &str) -> String {
        text.replace("DIR", self.dir.path().to_str().unwrap())
    }

    pub fn configure(&mut self, config: &str) {
        self.config = self.expand(config);
    }

    pub fn pass(&mut self, seconds: i64) {
        self.now += seconds;
    }

    /// Gives every item that Triage has not seen this state.
    pub fn decide(&self, state: State) {
        let inbox = self.inbox();
        for item in inbox.in_state(&[State::Unread]).unwrap() {
            let verdict = Verdict::rule(state, "");
            inbox
                .decide(item.n, &verdict, Timestamp::UNIX_EPOCH)
                .unwrap();
        }
    }

    pub fn mkdir(&self, rel: &str) {
        fs::create_dir_all(self.path(rel)).unwrap();
    }

    pub fn write(&self, rel: &str, content: impl AsRef<[u8]>) {
        let path = self.path(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn append(&self, rel: &str, content: &str) {
        let mut file = OpenOptions::new()
            .append(true)
            .open(self.path(rel))
            .unwrap();
        file.write_all(content.as_bytes()).unwrap();
    }

    pub fn remove(&self, rel: &str) {
        fs::remove_file(self.path(rel)).unwrap();
    }

    pub fn link(&self, target: &str, link: &str) {
        symlink(self.path(target), self.path(link)).unwrap();
    }

    pub fn chmod(&self, rel: &str, mode: u32) {
        fs::set_permissions(self.path(rel), Permissions::from_mode(mode)).unwrap();
    }

    /// What the next refresh of Archive reports, once.
    pub fn archive_reports(&self, report: serde_json::Value) {
        self.write("refresh.json", report.to_string());
    }

    /// What Archive reads for the reference.
    pub fn archive_holds(&self, reference: &str, text: &str) {
        self.write(&format!("documents/{reference}"), text);
    }

    /// What Archive was asked to do, in order.
    pub fn archive_asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.path("asked")).unwrap_or_default();
        asked.lines().map(String::from).collect()
    }

    pub fn inbox(&self) -> Inbox {
        Inbox::open(&self.path("data/inbox.sqlite3")).unwrap()
    }

    /// Opens everything anew, as each start does.
    pub fn engine(&self) -> Engine {
        let now = self.now;
        Engine {
            inbox: self.inbox(),
            config: config(&self.config)
                .unwrap()
                .with_archive(&self.path("archive")),
            now: Box::new(move || now),
            during: Box::new(|_, _| None),
            of_crew: Box::new(|name| name.contains("crew")),
            archive: self.path("akasha-archive"),
        }
    }

    pub fn sync(&self) -> Vec<SourceResult> {
        self.engine().sync().unwrap()
    }

    pub fn unread(&self) -> Vec<Change> {
        let items = self.inbox().in_state(&[State::Unread]).unwrap();
        items.into_iter().map(|item| item.change).collect()
    }

    /// What is new after another look at the sources.
    pub fn sync_and_read(&self) -> Vec<Change> {
        self.sync();
        let inbox = self.inbox();
        let items = inbox.in_state(&[State::Unread]).unwrap();
        self.decide(State::Skipped);
        items.into_iter().map(|item| item.change).collect()
    }

    pub fn count(&self, from: &str) -> i64 {
        rusqlite::Connection::open(self.path("data/inbox.sqlite3"))
            .unwrap()
            .query_row(&format!("SELECT COUNT(*) FROM {from}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }
}

/// What `config.toml` says about the sources, with a model named before.
pub fn config(text: &str) -> akasha::error::Result<Config> {
    let model = "models.secretary.kind = \"claude\"\n";
    Ok(config::Config::parse(&(model.to_owned() + text))?.senses())
}

pub fn one(changes: Vec<Change>) -> Change {
    let [change] = <[Change; 1]>::try_from(changes).expect("exactly one change");
    change
}

pub fn claude(role: &str, cwd: &str, time: &str, content: &str) -> String {
    format!(
        r#"{{"type":"{role}","cwd":"{cwd}","timestamp":"{time}","message":{{"role":"{role}","content":{content}}}}}"#
    ) + "\n"
}
