use super::archive::{entry, report};
use super::fixture::{Fixture, config as parsed, one};
use akasha::senses::Watch;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Long enough for a slow machine, but shorter than the interval at which a
/// source is read without notices, so that a test fails when none arrive.
const PATIENCE: Duration = Duration::from_secs(20);

/// Longer than any urgent edit is gathered.
const SILENCE: Duration = Duration::from_secs(3);

const URGENT: &str = r#"
[[sources]]
id = "studio"
kind = "markdown"
root = "DIR/notes"
urgent = true
"#;

/// Longer than a writer pauses in these tests and than it takes to find that
/// a folder was replaced.
const SETTLE: Duration = Duration::from_secs(7);

struct Watching {
    news: Receiver<()>,
    config: Arc<Mutex<String>>,
    listening: Arc<AtomicBool>,
    ended: Receiver<bool>,
}

impl Watching {
    /// Starts watching and waits until the first comparison is over, so that a
    /// following edit is noticed and not merely found.
    fn settled(f: &Fixture, config: &str) -> Self {
        let mut engine = f.engine();
        let config = Arc::new(Mutex::new(f.expand(config)));
        let listening = Arc::new(AtomicBool::new(true));
        let ((tell, news), (end, ended)) = (channel(), channel());
        let own = f.path("data");
        let archive = f.path("archive");
        let (shared, heard) = (config.clone(), listening.clone());
        std::thread::spawn(move || {
            let load = || {
                let mut config = parsed(&shared.lock().unwrap())?.with_archive(&archive);
                config.settle = SETTLE;
                Ok(config)
            };
            engine.config = load().unwrap();
            let new = || tell.send(()).is_ok() && heard.load(Ordering::Relaxed);
            let mut watch = Watch {
                engine,
                own,
                load: &load,
                new: &new,
            };
            let _ = end.send(watch.run().is_ok());
        });
        let started = Instant::now();
        while f.inbox().sources().unwrap().is_empty() {
            assert!(started.elapsed() < PATIENCE);
            std::thread::sleep(Duration::from_millis(20));
        }
        Self {
            news,
            config,
            listening,
            ended,
        }
    }

    fn tells(&self) {
        self.news.recv_timeout(PATIENCE).expect("news in time");
    }

    fn is_silent(&self) -> bool {
        self.news.recv_timeout(SILENCE).is_err()
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.listening.store(false, Ordering::Relaxed);
    }
}

#[test]
fn an_edit_in_the_archive_has_archive_refresh_it_and_what_archive_writes_does_not() {
    let urgent = "[[sources]]\nid = \"archive\"\nkind = \"archive\"\nurgent = true\n";
    let f = Fixture::new(urgent);
    f.mkdir("archive/Browse");
    let watching = Watching::settled(&f, urgent);
    let asked = f.archive_asked().len();

    f.write("archive/Browse/Index.md", "- [First frost](../frost.md)\n");
    f.write("archive/.akasha/rules.json", "{}");
    assert!(watching.is_silent());
    assert_eq!(f.archive_asked().len(), asked);

    f.archive_reports(report("added", &[entry("frost.md", "01a")]));
    f.archive_holds("01a", "First frost.\n");
    f.write("archive/frost.md", "First frost.\n");
    watching.tells();
    assert_eq!(one(f.unread()).text.as_deref(), Some("First frost.\n"));
}

#[test]
fn an_edit_is_stored_before_it_is_told() {
    let f = Fixture::new(URGENT);
    f.mkdir("notes");
    let watching = Watching::settled(&f, URGENT);
    f.write("notes/px17.md", "Pickup on Thursday.\n");
    watching.tells();
    let change = one(f.unread());
    assert_eq!(change.text.as_deref(), Some("Pickup on Thursday.\n"));
}

#[test]
fn edits_in_quick_succession_are_gathered() {
    let f = Fixture::new(URGENT);
    f.mkdir("notes");
    let watching = Watching::settled(&f, URGENT);
    for text in ["one\n", "two\n", "three\n"] {
        f.write("notes/px17.md", text);
        std::thread::sleep(Duration::from_millis(50));
    }
    watching.tells();
    assert!(watching.is_silent());
    assert_eq!(one(f.unread()).text.as_deref(), Some("three\n"));
}

#[test]
fn a_note_is_read_once_it_is_written() {
    let calm = URGENT.replace("true", "false");
    let f = Fixture::new(&calm);
    f.mkdir("notes");
    let watching = Watching::settled(&f, &calm);
    f.write("notes/untitled.md", "Pick\n");
    std::thread::sleep(SILENCE);
    std::fs::rename(f.path("notes/untitled.md"), f.path("notes/px17.md")).unwrap();
    f.write("notes/px17.md", "Pickup on\n");
    std::thread::sleep(SILENCE);
    f.write("notes/px17.md", "Pickup on Thursday.\n");
    watching.tells();
    let change = one(f.unread());
    assert_eq!(change.text.as_deref(), Some("Pickup on Thursday.\n"));
}

#[test]
fn a_folder_that_was_replaced_is_still_watched() {
    for config in [URGENT, &URGENT.replace("true", "false")] {
        let f = Fixture::new(config);
        f.mkdir("notes");
        let watching = Watching::settled(&f, config);
        std::fs::rename(f.path("notes"), f.path("old")).unwrap();
        f.mkdir("notes");
        f.write("notes/a.md", "a\n");
        watching.tells();
        f.write("notes/b.md", "b\n");
        watching.tells();
    }
}

#[test]
fn a_changed_configuration_is_taken_up() {
    let f = Fixture::new(URGENT);
    f.mkdir("notes");
    f.mkdir("other");
    let watching = Watching::settled(&f, URGENT);
    let both = r#"
[[sources]]
id = "studio"
kind = "markdown"
root = "DIR/notes"
urgent = true
[[sources]]
id = "other"
kind = "markdown"
root = "DIR/other"
urgent = true
"#;
    *watching.config.lock().unwrap() = f.expand(both);
    let started = Instant::now();
    while f.inbox().sources().unwrap().len() < 2 {
        assert!(started.elapsed() < PATIENCE);
        std::thread::sleep(Duration::from_millis(20));
    }
    f.write("other/a.md", "a\n");
    watching.tells();
}

#[test]
fn a_configuration_that_stays_invalid_ends_watching_with_the_error() {
    let f = Fixture::new(URGENT);
    f.mkdir("notes");
    let watching = Watching::settled(&f, URGENT);
    *watching.config.lock().unwrap() = "{".into();
    assert!(!watching.ended.recv_timeout(PATIENCE).unwrap());
}
