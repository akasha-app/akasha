//! A run without an agent: it takes the way it was given to Gate, opens the
//! proxy every run has, and calls nothing itself.

use crate::lab::until;
use crate::wire;
use akasha::config::Config;
use akasha::outside::take_way;
use akasha::places::Places;
use akasha::process::{self, Process};
use akasha::proxy::{Desk, Hosts, Proxy};
use akasha::records::{Ended, Job, Outcome, Records};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::os::unix::process::parent_id;
use std::sync::LazyLock;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};

/// Written by the run in its folder.
const PORT: &str = "port";
/// Written by the test in the folder of the run.
const OVER: &str = "over";
/// What is written there to one that waits for its next turn.
const STAY: &str = "stay";

/// Written below the folder of Akasha once a model is asked.
pub const ASKED: &str = "asked";

/// Whether the tests are over. This has another parent then, which on Linux
/// need not be the first process.
pub fn is_given_up() -> bool {
    static STARTED_BY: LazyLock<u32> = LazyLock::new(parent_id);
    let started_by = *STARTED_BY;
    parent_id() != started_by
}

/// `akasha serve` starts a run as this program with these arguments, by which
/// the test harness finds this function alone. The names of the other tests
/// hold no digit for that reason: the number of the run is one of them.
#[test]
fn __run() {
    let mut args = std::env::args().skip(1);
    let Some("__run") = args.next().as_deref() else {
        return;
    };
    let mut id = args.next().unwrap().parse().unwrap();
    let (home, stamp) = (id, args.next().unwrap());
    let places = Places::from_env().unwrap();
    let records = Records::open(&places).unwrap();
    let me = Process::current().unwrap();
    let config = Config::read(&places.config()).unwrap();
    let proxy = Proxy::new(Hosts::new(&[]).unwrap(), Desk::of(&config.web));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _within = runtime.enter();
    // It is sent to a clerk when there is something new for it.
    let _woken = signal(SignalKind::user_defined1()).unwrap();
    let port = runtime.block_on(proxy.listen()).unwrap();

    loop {
        if records.begin(id, me).unwrap().is_none() {
            return;
        }
        proxy.lead_as(take_way(&places, id));
        let dir = places.run(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("new"), port.to_string()).unwrap();
        std::fs::rename(dir.join("new"), dir.join(PORT)).unwrap();
        let stays = loop {
            match std::fs::read_to_string(dir.join(OVER)) {
                Ok(how) => break how == STAY,
                Err(_) if is_given_up() => return,
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        proxy.lead_as(None);
        let now = Timestamp::now();
        if stays {
            records.stand_by(home, me, &stamp, now).unwrap();
        }
        records
            .end(id, &Ended::with(Outcome::Finished), now)
            .unwrap();
        if !stays {
            return;
        }
        id = loop {
            let clerk = records.clerk(home).unwrap();
            match clerk {
                Some(clerk) if !clerk.leaves => {
                    if let Some(next) = clerk.next {
                        break next;
                    }
                }
                _ => return,
            }
            if is_given_up() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
    }
}

/// A question to a model is asked the same way. Nobody answers it.
#[test]
fn __ask() {
    let mut args = std::env::args().skip(1);
    let Some("__ask") = args.next().as_deref() else {
        return;
    };
    let outer = args.nth(1).unwrap();
    let places = Places::from_env().unwrap();
    std::fs::write(places.root().join(ASKED), "").unwrap();
    while !is_given_up() {
        std::thread::sleep(Duration::from_millis(20));
    }
    // Who asked would have removed it.
    std::fs::remove_dir_all(outer).unwrap();
}

/// One as the test sees it.
pub struct Run {
    pub id: i64,
    pub job: Job,
    pub process: Process,
    places: Places,
    pub port: u16,
}

impl Run {
    /// Nothing while it has not begun.
    pub fn of(places: &Places, id: i64) -> Option<Self> {
        let port = std::fs::read_to_string(places.run(id).join(PORT)).ok()?;
        let run = Records::open(places).unwrap().run(id).unwrap()?;
        Some(Self {
            id,
            job: run.job,
            process: run.process?,
            places: places.clone(),
            port: port.parse().unwrap(),
        })
    }

    /// The conversation it is for, and what it was started for there.
    pub fn conversation(&self) -> (&str, &[i64]) {
        match &self.job {
            Job::Conversation {
                conversation,
                items,
                ..
            } => (conversation, items),
            other => panic!("{other:?}"),
        }
    }

    /// Has its process end, and waits until it was followed up.
    pub fn end(&self) {
        self.over("");
    }

    /// Has it end and its process wait for the next turn.
    pub fn stand_by(&self) {
        self.over(STAY);
    }

    fn over(&self, how: &str) {
        let dir = self.places.run(self.id);
        std::fs::write(dir.join("next"), how).unwrap();
        std::fs::rename(dir.join("next"), dir.join(OVER)).unwrap();
        let records = Records::open(&self.places).unwrap();
        until("the run is followed up", || {
            let open = records.open_ended().unwrap();
            let ended = records.run(self.id).unwrap()?.ended.is_some();
            (ended && open.iter().all(|one| one.id != self.id)).then_some(())
        });
    }

    pub fn call(&self, tool: &str, arguments: Value) -> Value {
        wire::call(self.port, None, tool, arguments)
    }

    /// A call the run does not live to see answered.
    pub fn is_cut_off_in(&self, tool: &str, arguments: Value) {
        let params = json!({ "name": tool, "arguments": arguments });
        wire::unanswered(self.port, "tools/call", params);
    }

    /// Ends its process as a crash would.
    pub fn kill(&self) {
        process::end(&[self.process]);
    }

    /// The names of the tools it is shown.
    pub fn tools(&self) -> Vec<String> {
        wire::tools(self.port, None)
    }
}
