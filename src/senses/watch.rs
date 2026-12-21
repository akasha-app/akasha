//! Reads each source when something happened there and tells when it put
//! something into the Inbox.

mod notices;
mod plan;

use crate::error::Result;
use crate::senses::config::{Config, Kind, Source};
use crate::senses::feed::Engine;
use notices::{Notice, Notices};
use plan::{Now, Pace, Plan};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// How often to look for what gives no notice: an edited configuration, a
/// folder put in the place of another.
const ROUND: Duration = Duration::from_secs(5);

/// How long the configuration may be unusable, as it is while being edited.
const INVALID_FOR: Duration = Duration::from_secs(5);

pub struct Watch<'a> {
    pub engine: Engine,
    /// Where Akasha writes itself, which is no news.
    pub own: PathBuf,
    /// Reads the configuration anew. Reading a source by outdated exclusions
    /// would store what they exclude.
    pub load: &'a dyn Fn() -> Result<Config>,
    /// Tells that something is new in the Inbox. Nobody listens any more when
    /// it returns false.
    pub new: &'a dyn Fn() -> bool,
}

struct Watched {
    source: Source,
    plan: Plan,
    notices: Notices,
}

impl Watch<'_> {
    /// Returns when it cannot go on or nobody listens.
    pub fn run(&mut self) -> Result<()> {
        let (mut sender, mut receiver) = mpsc::channel();
        let mut sources = self.sources();
        loop {
            let config = self.load_patiently()?;
            if config != self.engine.config {
                self.engine.config = config;
                // Notices under way refer to sources by their old position.
                (sender, receiver) = mpsc::channel();
                sources = self.sources();
                // Also for a change that leaves no source to read.
                self.engine.sync_these(&[])?;
            }
            for (at, watched) in sources.iter_mut().enumerate() {
                let Watched {
                    source,
                    plan,
                    notices,
                } = watched;
                if notices.are_outdated(source) {
                    // At once: noticed again in each round, the source would
                    // never count as left alone.
                    notices.renew(source, at, &self.own, &sender);
                    plan.notice(Instant::now());
                }
            }
            if let Some(at) = next_ready(&sources)
                && self.read(at, &mut sources[at], &sender)? > 0
                && !(self.new)()
            {
                return Ok(());
            }
            wait(&mut sources, &receiver);
        }
    }

    fn sources(&self) -> Vec<Watched> {
        let settle = self.engine.config.settle;
        let sources = self.engine.config.sources.iter();
        sources
            .map(|source| Watched {
                source: source.clone(),
                plan: Plan::new(Pace::of(source.kind, source.urgent, settle)),
                notices: Notices::default(),
            })
            .collect()
    }

    fn load_patiently(&self) -> Result<Config> {
        let started = Instant::now();
        loop {
            match (self.load)() {
                Err(_) if started.elapsed() < INVALID_FOR => {
                    thread::sleep(Duration::from_millis(200));
                }
                result => return result,
            }
        }
    }

    /// Returns how much is new.
    fn read(&self, at: usize, watched: &mut Watched, sender: &Sender<Notice>) -> Result<usize> {
        let Watched {
            source,
            plan,
            notices,
        } = watched;
        // Notices come first, so that nothing can happen between reading the
        // source and being told of it.
        notices.renew(source, at, &self.own, sender);
        // An agent may keep its session open while it writes, which macOS
        // announces only when the file is closed.
        let announced =
            notices.are_complete() && matches!(source.kind, Kind::Markdown | Kind::Archive);
        let started = Now::get();
        plan.start(started, announced);
        let results = self.engine.sync_these(&[source])?;
        plan.finish(started, Now::get());
        Ok(results.iter().map(|result| result.changes).sum())
    }
}

/// Finds a source to read now, an urgent one first.
fn next_ready(sources: &[Watched]) -> Option<usize> {
    let now = Now::get();
    let ready = |&at: &usize| sources[at].plan.wait(now).is_zero();
    (0..sources.len())
        .filter(ready)
        .min_by_key(|&at| !sources[at].source.urgent)
}

/// Takes notices until a source is to be read or a round is over.
fn wait(sources: &mut [Watched], receiver: &Receiver<Notice>) {
    let until = Instant::now() + ROUND;
    loop {
        for Notice { source, at } in receiver.try_iter() {
            sources[source].plan.notice(at);
        }
        let now = Now::get();
        let round = until.saturating_duration_since(now.steady);
        let waits = sources.iter().map(|watched| watched.plan.wait(now));
        let wait = waits.fold(round, Duration::min);
        if wait.is_zero() {
            return;
        }
        if let Ok(Notice { source, at }) = receiver.recv_timeout(wait) {
            sources[source].plan.notice(at);
        }
    }
}
