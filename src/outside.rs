//! What leads outside: Gate, run within `akasha serve` with Akasha as its hook.
//! Without that hook nobody would judge what goes out, so there is no Gate
//! then.

mod arrival;
mod board;
mod desk;
mod notice;
mod pump;
mod way;

pub use board::*;
pub use desk::*;
pub use notice::*;
pub use pump::take_arrivals;
pub use way::*;

use crate::config::Config;
use crate::consent::{self, Akasha, Around, Consent, Directory, Limits};
use crate::error::{Error, Result};
use crate::judge::{self, Judgment};
use crate::places::Places;
use crate::serve::{Event, Events, code, with_memories};
use crate::tasks::Tasks;
use akasha_gate::{
    Account, AccountId, Connector, EventMark, Gate, HeldEvent, Hook, KeySource, MasterKey,
    ReceiverName, Settings, Task, Web,
};
use axum::Router;
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::watch;

/// The variable that holds Gate's key where the system has no keychain.
const KEY: &str = "AKASHA_GATE_KEY";

/// What Akasha is called by Gate, as a hook and as who gets what arrives.
const NAME: &str = "akasha";

/// The page on which the person lets an AI in.
pub const ASKED_AT: &str = "/ais/ask";

/// The part of `akasha serve` its problems are told of under.
pub const PART: &str = "gate";

/// While it starts, which can take until the person answered the system.
pub const STARTING: &str = "starting";
/// It has waited for its key so long that the system is probably asking the
/// person about it.
pub const ASKS: &str = "asks_for_key";
/// Something in Gate ended that should not have.
pub const PART_ENDED: &str = "part_ended";

/// How often is looked whether Gate still runs, or was set up by now.
const LOOK: Duration = Duration::from_secs(5);
/// How long Gate starts before the person is told to answer the system. The
/// keychain does not tell that it asks.
const ASKED: Duration = Duration::from_secs(10);
const SHORTEST: Duration = Duration::from_secs(1);
const LONGEST: Duration = Duration::from_secs(120);
/// Gate lets what is being sent finish for ten seconds.
const PATIENCE: Duration = Duration::from_secs(12);

/// Where the key of Gate's vault comes from.
#[derive(Clone, Debug)]
pub enum Key {
    Keychain,
    Given(MasterKey),
    /// One was given that must not be used.
    Unfit,
}

impl Key {
    /// Takes the key out of the environment, so that no program started from
    /// here gets it.
    ///
    /// # Safety
    ///
    /// No other thread may run yet.
    pub unsafe fn take() -> Self {
        let given = std::env::var_os(KEY);
        // SAFETY: as the caller promises.
        unsafe { std::env::remove_var(KEY) };
        // On macOS every program of the account can read the environment of
        // every other one, also what was taken out of it.
        Self::read(given, cfg!(target_os = "macos"))
    }

    fn read(given: Option<OsString>, seen_by_others: bool) -> Self {
        let Some(given) = given else {
            return Self::Keychain;
        };
        let key = given.to_str().and_then(|text| MasterKey::parse(text).ok());
        match key {
            Some(key) if !seen_by_others => Self::Given(key),
            _ => Self::Unfit,
        }
    }

    fn source(&self) -> Option<KeySource> {
        match self {
            Self::Keychain => Some(KeySource::Keychain),
            Self::Given(key) => Some(KeySource::Given(key.clone())),
            Self::Unfit => None,
        }
    }
}

/// A Gate that runs, with the hook it asks.
#[derive(Clone)]
pub struct Up {
    pub gate: Gate,
    pub hook: Arc<Akasha<Reaching>>,
    services: Vec<Connector>,
    /// The paths of this Gate, made once: what they count of the calls under
    /// way is theirs.
    paths: Router,
    runtime: Handle,
}

impl Up {
    /// Waits for something of Gate's. Never to be called where a runtime waits
    /// already.
    pub fn wait<T>(&self, what: impl Future<Output = T>) -> T {
        self.runtime.block_on(what)
    }
}

#[derive(Default)]
struct Stand {
    up: Option<Up>,
    read: board::Read,
    /// Akasha is about to end.
    over: bool,
}

/// The way to the Gate that runs within this process, if one does.
#[derive(Clone, Default)]
pub struct Outside(Arc<(Mutex<Stand>, Condvar)>);

impl Outside {
    pub fn up(&self) -> Option<Up> {
        self.stand().up.clone()
    }

    /// Waits for a Gate that runs, or returns nothing once Akasha is about to
    /// end.
    pub fn there(&self) -> Option<Up> {
        let missing = |stand: &mut Stand| stand.up.is_none() && !stand.over;
        let stand = self.0.1.wait_while(self.stand(), missing);
        let stand = stand.unwrap_or_else(PoisonError::into_inner);
        stand.up.clone().filter(|_| !stand.over)
    }

    /// Has Gate run until [`Self::stop`], beginning anew where it ended. There
    /// is none before Gate was set up: starting one would leave a key in the
    /// keychain of a person who never asked for it.
    pub fn keep(&self, places: &Places, events: &Events, key: &Key, services: &[Connector]) {
        let tell = |problem: Option<String>| {
            let _ = events.blocking_send(Event::Works(PART, problem));
        };
        let mut pause = SHORTEST;
        let mut has_failed = false;
        while !self.stand().over {
            if !places.component("gate").is_dir() {
                self.pause(LOOK);
                continue;
            }
            // Each new attempt would hide why the last one failed.
            if !has_failed {
                tell(Some(STARTING.into()));
            }
            let started = while_asking(
                key,
                ASKED,
                || tell(Some(ASKS.into())),
                || start(places, events, key, services),
            );
            has_failed = started.is_err();
            match started {
                Ok((runtime, up)) => {
                    pause = SHORTEST;
                    self.stand().up = Some(up.clone());
                    self.0.1.notify_all();
                    self.watch(&up, tell, |now| {
                        let _ = events.blocking_send(Event::SignedOut(now));
                    });
                    up.wait(up.gate.stop());
                    self.stand().up = None;
                    self.0.1.notify_all();
                    runtime.shutdown_background();
                }
                Err(error) => {
                    eprintln!("akasha: {error}");
                    let code = code(&error);
                    let is_key = code == "master_key";
                    tell(Some(code));
                    // The system would ask the person again and again.
                    if is_key {
                        return;
                    }
                    self.pause(pause);
                    pause = (pause * 2).min(LONGEST);
                }
            }
        }
    }

    /// Returns once Gate ended or is to end.
    fn watch(&self, up: &Up, tell: impl Fn(Option<String>), signed_out: impl Fn(SignedOut)) {
        let mut told = Some(STARTING.to_owned());
        let (mut sent, mut known) = (None, BTreeSet::new());
        loop {
            let status = up.gate.status();
            if !status.running {
                return;
            }
            let now = SignedOut::of(&status.accounts, &mut known);
            if sent.as_ref() != Some(&now) {
                signed_out(now.clone());
                sent = Some(now);
            }
            let problem = (!status.broken.is_empty()).then(|| PART_ENDED.to_owned());
            if problem != told {
                tell(problem.clone());
                told = problem;
            }
            self.pause(LOOK);
            if self.stand().over {
                return;
            }
        }
    }

    /// Has Gate end, and gives what is being sent the time it needs. One that
    /// still waits for its key has sent nothing, and nobody waits for it.
    pub fn stop(&self) {
        let mut stand = self.stand();
        stand.over = true;
        self.0.1.notify_all();
        let ended = &self.0.1;
        let _ = ended.wait_timeout_while(stand, PATIENCE, |stand| stand.up.is_some());
    }

    fn pause(&self, length: Duration) {
        let stand = self.stand();
        let _ = self
            .0
            .1
            .wait_timeout_while(stand, length, |stand| !stand.over);
    }

    fn stand(&self) -> MutexGuard<'_, Stand> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Starts Gate, and tells once when that took longer than `after` with a key
/// the system may ask the person about.
fn while_asking<T>(
    key: &Key,
    after: Duration,
    asks: impl FnOnce() + Send,
    start: impl FnOnce() -> T,
) -> T {
    if !matches!(key, Key::Keychain) {
        return start();
    }
    thread::scope(|scope| {
        let (started, waits) = mpsc::channel::<()>();
        scope.spawn(move || {
            if waits.recv_timeout(after) == Err(RecvTimeoutError::Timeout) {
                asks();
            }
        });
        let done = start();
        drop(started);
        done
    })
}

fn start(
    places: &Places,
    events: &Events,
    key: &Key,
    services: &[Connector],
) -> Result<(Runtime, Up)> {
    let failed = |code: &str| Error::Component {
        command: "Gate".into(),
        code: code.into(),
    };
    let key = key.source().ok_or_else(|| failed("master_key"))?;
    let origin = Config::read(&places.config())?.web.origin();
    let limits = Limits::default();
    // First: a Gate without rules removes what it still knew of them.
    Consent::open(places, limits)?.carry_over()?;
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("gate")
        .enable_all()
        .build()?;
    let (reaches, gate) = watch::channel(None);
    let around = Reaching {
        places: places.clone(),
        events: events.clone(),
        gate,
        runtime: runtime.handle().clone(),
    };
    let hook = Arc::new(Akasha::new(around, places.clone(), limits));
    let settings = Settings {
        dir: places.component("gate"),
        key,
        connectors: services.to_vec(),
        hooks: vec![hook.clone()],
        receivers: vec![receiver()],
        web: Web {
            origin,
            grant_page: ASKED_AT.into(),
        },
    };
    let started = runtime.block_on(async {
        let gate = Gate::start(settings).await?;
        if gate.status().hooks.iter().any(|name| name == hook.name()) {
            return Ok(gate);
        }
        gate.stop().await;
        Err(failed("hook_missing"))
    });
    match started {
        Ok(gate) => {
            reaches.send_replace(Some(gate.clone()));
            let runtime_of = runtime.handle().clone();
            Ok((
                runtime,
                Up {
                    paths: gate.router(),
                    gate,
                    hook,
                    services: services.to_vec(),
                    runtime: runtime_of,
                },
            ))
        }
        Err(error) => {
            // Before `reaches` is dropped: a question that waits for it must
            // find nobody any more who would take a refusal down.
            runtime.shutdown_background();
            Err(error)
        }
    }
}

/// Gate also tells of accounts that were disconnected, and nothing goes there
/// or comes from there.
fn connected(gate: &Gate) -> Vec<Account> {
    let mut accounts = gate.accounts();
    accounts.retain(|one| one.ended.is_none());
    accounts
}

/// How the accounts stand with their sign-ins, by identity.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignedOut {
    /// The person has to sign in to these again.
    pub ended: BTreeSet<String>,
    /// Those of them from which nothing arrives until then.
    pub silent: BTreeSet<String>,
    /// Since Gate started, it could not tell of these yet.
    pub in_doubt: BTreeSet<String>,
}

impl SignedOut {
    /// `known` gathers the accounts Gate could tell of.
    fn of(accounts: &[Account], known: &mut BTreeSet<String>) -> Self {
        let those = |which: fn(&Account) -> bool| -> BTreeSet<String> {
            let those = accounts.iter().filter(|one| which(one));
            those.map(|one| one.id.as_str().to_owned()).collect()
        };
        known.extend(those(|one| !is_in_doubt(one)));
        let in_doubt = those(is_in_doubt);
        Self {
            ended: those(is_signed_out),
            silent: those(|one| is_signed_out(one) && one.tells_news),
            in_doubt: in_doubt.difference(known).cloned().collect(),
        }
    }
}

pub fn receiver() -> ReceiverName {
    NAME.into()
}

/// Gate as its own hook sees it. Gate can ask about what was open before its
/// start is over, and is waited for then.
pub struct Reaching {
    places: Places,
    events: Events,
    gate: watch::Receiver<Option<Gate>>,
    runtime: Handle,
}

impl Reaching {
    async fn there(&self) -> Result<Gate> {
        let mut gate = self.gate.clone();
        let there = gate.wait_for(Option::is_some).await;
        let there = there.ok().and_then(|gate| gate.clone());
        there.ok_or_else(|| Error::Unusable("Gate".into()))
    }

    fn gate(&self) -> Result<Gate> {
        self.runtime.block_on(self.there())
    }

    fn known(&self) -> Vec<Account> {
        self.gate().map(|gate| connected(&gate)).unwrap_or_default()
    }
}

impl Directory for Reaching {
    fn accounts(&self) -> Vec<consent::Account> {
        let known = self.gate().map(|gate| gate.accounts()).unwrap_or_default();
        let known = known.into_iter().map(|one| consent::Account {
            name: one.name,
            connection: one.id.as_str().to_owned(),
            ended: one.ended.is_some(),
        });
        known.collect()
    }

    /// Of an account that is out of order nobody can tell, and a rule for it
    /// is not wrong for that.
    fn has_tool(&self, connection: &str, tool: &str) -> Option<bool> {
        let tools = self.gate().ok()?.tools(&AccountId::from(connection));
        Some(tools.ok()?.iter().any(|one| one.name == tool))
    }

    fn find(&self, connection: &str, name: &str) -> Result<Option<String>> {
        let gate = self.gate()?;
        let id = AccountId::from(connection);
        let target = self.runtime.block_on(gate.target(&id, name))?;
        Ok(target.map(|one| one.id))
    }

    fn reading(&self, connection: &str) -> Option<String> {
        let mut known = self.known().into_iter();
        known
            .find(|one| one.id.as_str() == connection)
            .and_then(|one| one.reading)
    }

    /// Those that ended too, so that a rule for one stays a rule.
    fn ais(&self) -> Vec<String> {
        let known = self.gate().map(|gate| gate.ais()).unwrap_or_default();
        let ids = known.into_iter().map(|one| one.id.as_str().to_owned());
        ids.collect()
    }

    fn endings(&self, task: i64) -> Option<usize> {
        let mut tasks = Tasks::open(&self.places.tasks()).ok()?;
        tasks.endings(task).ok()?
    }
}

impl Around for Reaching {
    fn caught_up(&self, mark: EventMark) -> Task<'_, Result<Vec<HeldEvent>>> {
        Box::pin(async move {
            let gate = self.there().await?;
            Ok(gate.caught_up(&receiver(), mark).await?.held)
        })
    }

    fn judge(&self, shown: &Value, policy: &str) -> Judgment {
        let config = match Config::read(&self.places.config()) {
            Ok(config) => config,
            Err(error) => {
                return Judgment {
                    passes: false,
                    why: format!("The settings could not be read: {error}"),
                };
            }
        };
        with_memories(&self.places, &self.events, |recall| {
            judge::judge(&self.places, &config, shown, policy, recall)
        })
    }

    fn changed(&self) {
        // Where the loop has more to do than fits, it looks anyway.
        let _ = self.events.try_send(Event::Changed);
    }
}

#[cfg(test)]
pub(crate) mod tests;
