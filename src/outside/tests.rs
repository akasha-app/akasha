use super::*;
use akasha_gate::Request;
use akasha_gate::testing::Board;
use serde_json::json;
use std::fs::File;
use std::path::PathBuf;
use std::thread::JoinHandle;
use tokio::sync::mpsc;

pub(crate) struct Lab {
    _dir: tempfile::TempDir,
    pub places: Places,
    pub outside: Outside,
    pub events: Events,
    told: mpsc::Receiver<Event>,
    key: Key,
    services: Vec<Connector>,
}

fn key() -> Key {
    Key::Given(MasterKey::parse(&MasterKey::generate()).unwrap())
}

/// A Gate for whoever has places of their own.
pub(crate) fn run_in(places: &Places, events: &Events) -> Outside {
    std::fs::create_dir_all(places.component("gate")).unwrap();
    let outside = Outside::default();
    {
        let (outside, places, events) = (outside.clone(), places.clone(), events.clone());
        std::thread::spawn(move || {
            outside.keep(&places, &events, &key(), &akasha_gate::connectors())
        });
    }
    outside.there().unwrap();
    outside
}

impl Lab {
    fn new() -> Self {
        // The system limits the length of a socket's path.
        let dir = tempfile::tempdir_in("/tmp").unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        std::fs::create_dir_all(places.root().join("data")).unwrap();
        std::fs::write(places.config(), "models.secretary.kind = \"claude\"\n").unwrap();
        let (events, told) = mpsc::channel(64);
        Self {
            _dir: dir,
            places,
            outside: Outside::default(),
            events,
            told,
            key: key(),
            services: akasha_gate::connectors(),
        }
    }

    pub fn set_up() -> Self {
        let lab = Self::new();
        std::fs::create_dir_all(lab.gate()).unwrap();
        lab
    }

    fn gate(&self) -> PathBuf {
        self.places.component("gate")
    }

    pub fn start(&self) -> JoinHandle<()> {
        let (outside, places) = (self.outside.clone(), self.places.clone());
        let (events, key) = (self.events.clone(), self.key.clone());
        let services = self.services.clone();
        std::thread::spawn(move || outside.keep(&places, &events, &key, &services))
    }

    /// Returns once this is told of Gate, and what was told before.
    pub fn until(&mut self, problem: Option<&str>) -> Vec<Option<String>> {
        let mut before = Vec::new();
        loop {
            match self.told.blocking_recv().unwrap() {
                Event::Works(PART, told) if told.as_deref() == problem => return before,
                Event::Works(PART, told) => before.push(told),
                _ => {}
            }
        }
    }

    /// As another Gate would.
    fn lock(&self) -> File {
        std::fs::create_dir_all(self.gate().join("local")).unwrap();
        let lock = File::create(self.gate().join("local/lock")).unwrap();
        lock.lock().unwrap();
        lock
    }
}

#[test]
fn gate_runs_with_akasha_as_its_hook_until_akasha_ends() {
    let mut lab = Lab::set_up();
    let kept = lab.start();
    assert_eq!(lab.until(None), [Some(STARTING.to_owned())]);
    let up = lab.outside.up().unwrap();
    assert_eq!(up.gate.status().hooks, [NAME]);
    let none = up.wait(up.gate.events(&receiver(), 10, Duration::ZERO));
    assert!(none.unwrap().is_empty(), "Akasha gets what arrives");

    lab.outside.stop();
    assert!(!up.gate.status().running && lab.outside.up().is_none());
    kept.join().unwrap();

    lab.outside = Outside::default();
    lab.start();
    lab.until(None);
    lab.outside.stop();
}

#[test]
fn who_never_set_gate_up_gets_none() {
    let mut lab = Lab::new();
    let kept = lab.start();
    std::thread::sleep(Duration::from_millis(200));
    assert!(lab.told.try_recv().is_err() && !lab.gate().exists());
    lab.outside.stop();
    kept.join().unwrap();
}

#[test]
fn a_gate_that_cannot_start_is_told_of_and_starts_once_it_can() {
    let mut lab = Lab::set_up();
    let lock = lab.lock();
    lab.start();
    lab.until(Some("already_running"));
    assert!(lab.outside.up().is_none());
    let meanwhile = lab.until(Some("already_running"));
    assert!(meanwhile.is_empty(), "why it does not run stays known");
    drop(lock);
    lab.until(None);
    assert!(lab.outside.up().is_some());
    lab.outside.stop();
}

#[test]
fn without_the_persons_rules_there_is_no_gate() {
    let mut lab = Lab::set_up();
    std::fs::write(lab.places.rules(), "# mine\n").unwrap();
    std::fs::write(lab.gate().join("rules.toml"), "# another\n").unwrap();
    lab.start();
    lab.until(Some("invalid_configuration"));
    assert!(!lab.gate().join("data").exists(), "Gate was started");
    lab.outside.stop();
}

#[test]
fn what_only_reads_is_not_shown_as_sent() {
    let board = Board::new();
    let mut lab = Lab::set_up();
    lab.services = vec![board.connector()];
    lab.start();
    lab.until(None);
    let up = lab.outside.up().unwrap();
    up.wait(board.connect(&up.gate, "studio")).unwrap();
    let call = |tool: &str, arguments| {
        let request = Request {
            account: "studio".into(),
            tool: tool.into(),
            arguments,
            ..Request::default()
        };
        let asker = up.gate.akasha();
        up.wait(up.gate.call(&asker, request, LONGEST)).unwrap();
    };
    call("message.post", json!({ "text": "Good morning." }));
    call("messages.list", json!({ "in": "#proofs" }));
    let sent = lab.outside.calls(9).unwrap();
    let sent: Vec<&str> = sent.iter().map(|one| &*one.call.tool).collect();
    assert_eq!(sent, ["message.post"]);
    lab.outside.stop();
}

#[test]
fn a_key_that_cannot_be_had_is_asked_for_once() {
    let mut lab = Lab::set_up();
    lab.key = Key::Unfit;
    let kept = lab.start();
    lab.until(Some("master_key"));
    kept.join().unwrap();
    assert!(lab.outside.up().is_none());
}

#[test]
fn the_person_is_told_of_a_question_only_while_gate_waits_for_the_keychain() {
    let told = |key: &Key, after, wait: Duration| {
        let (tell, told) = std::sync::mpsc::channel();
        let asks = || tell.send(()).unwrap();
        // Answered once the person was told, or after `wait`.
        let answer = while_asking(key, after, asks, || told.recv_timeout(wait).is_ok());
        assert!(told.try_recv().is_err(), "told once at most");
        answer
    };
    let (soon, late) = (Duration::from_millis(1), Duration::from_secs(60));
    assert!(told(&Key::Keychain, soon, late));
    assert!(!told(&Key::Keychain, late, soon));
    assert!(!told(&key(), soon, Duration::from_millis(50)));
}

#[test]
fn a_key_in_the_environment_counts_only_where_others_cannot_read_it() {
    let given = || Some(MasterKey::generate().into());
    assert!(matches!(Key::read(None, true), Key::Keychain));
    assert!(matches!(Key::read(given(), false), Key::Given(_)));
    assert!(matches!(Key::read(given(), true), Key::Unfit));
    assert!(matches!(Key::read(Some("x".into()), false), Key::Unfit));
}

#[test]
fn an_account_is_in_doubt_until_something_was_known_of_it() {
    let account = |id: &str, listening, trouble: Option<&str>| Account {
        id: id.into(),
        name: "hub".into(),
        service: "github".into(),
        signed_in: akasha_gate::SignedInAs::default(),
        listening,
        tells_news: id != "mute",
        trouble: trouble.map(|code| code.parse().unwrap()),
        reading: None,
        description: None,
        ended: None,
    };
    let mut known = BTreeSet::new();
    let accounts = [
        account("well", true, None),
        account("silent", false, None),
        account("out", false, Some("sign_in_ended")),
        account("locked", false, Some("keys_missing")),
        // Nothing ever arrives from it, so its silence says nothing.
        account("mute", false, None),
    ];
    let expected = SignedOut {
        ended: ["out".to_owned()].into(),
        silent: ["out".to_owned()].into(),
        in_doubt: ["silent".to_owned()].into(),
    };
    assert_eq!(SignedOut::of(&accounts, &mut known), expected);
    // Signed in to again, it is not heard of at once.
    let accounts = [account("out", false, None), account("silent", false, None)];
    let expected = SignedOut {
        ended: BTreeSet::new(),
        silent: BTreeSet::new(),
        ..expected
    };
    assert_eq!(SignedOut::of(&accounts, &mut known), expected);
}

#[test]
fn a_message_that_may_be_out_is_looked_for_and_not_sent_again() {
    let board = Board::new();
    let mut lab = Lab::set_up();
    assert_eq!(lab.outside.interrupts("One", "k", false), None);
    assert_eq!(
        lab.outside.interrupts("One", "k", true),
        Some(Posting::Later)
    );
    lab.services = vec![board.connector()];
    lab.start();
    lab.until(None);
    let up = lab.outside.up().unwrap();
    up.wait(board.connect(&up.gate, "studio")).unwrap();

    assert_eq!(lab.outside.interrupts("One", "k", true), None, "it is not");
    let sent = lab.outside.interrupts("One", "k", false);
    assert!(matches!(sent, Some(Posting::At(_))), "{sent:?}");
    // Another account would be the first choice now.
    up.wait(board.connect(&up.gate, "attic")).unwrap();
    assert_eq!(lab.outside.interrupts("Two", "k", true), sent);
    assert_eq!(lab.outside.calls(9).unwrap().len(), 1);
    lab.outside.stop();
}
