//! What Gate's library asks a hook, as far as Akasha uses it. These types are
//! that library's: once it is a dependency, it takes the place of this file,
//! and nothing here may do more than hold what is asked.

use jiff::Timestamp;
use serde_json::Value;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::watch;

pub type Task<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait Hook: Send + Sync {
    fn name(&self) -> &str;

    fn about(&self) -> &[About] {
        &[About::Out, About::Result, About::Event]
    }

    fn ask<'a>(&'a self, question: &'a Question, wait: &'a Waiting) -> Task<'a, Answer>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    Out,
    Result,
    Event,
}

#[derive(Clone, Debug)]
pub struct Question {
    /// Names the question together with the call or the event.
    pub round: u32,
    pub about: Asked,
    pub until: Timestamp,
    /// The last event Gate had when it asked.
    pub heard: EventMark,
}

#[derive(Clone, Debug)]
pub enum Asked {
    Out(Call),
    Result(Call, Value),
    Event(Event),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EventMark(pub u64);

#[derive(Clone, Debug)]
pub struct Call {
    pub id: String,
    pub caller: Caller,
    pub service: String,
    pub account: AccountRef,
    pub tool: String,
    pub arguments: Value,
    /// The reason whoever calls gives. Nobody checked it.
    pub reason: Option<String>,
    /// Unset where the connector does not know the tool.
    pub known: Option<Known>,
    /// The same was called before, and nobody can tell what became of it.
    pub earlier: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Caller {
    Run { id: String, subject: String },
    Akasha,
    Ai { id: String, name: String },
    Person,
}

#[derive(Clone, Debug)]
pub struct AccountRef {
    /// Another account under the same name has another one.
    pub id: String,
    pub name: String,
}

/// What is unset is not known, and never harmless.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub reads_only: Option<bool>,
    pub reaches_others: Option<bool>,
    pub undo: Option<bool>,
    pub targets: Option<Vec<Target>>,
    pub reach: Option<Reach>,
    pub acts_as: Option<ActsAs>,
    pub notifies: Option<Vec<Who>>,
    pub summary: Option<String>,
    pub shows: Option<String>,
    /// A JSON pointer to the text in the arguments the person may write anew.
    pub text_at: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub within: Vec<String>,
    pub unsure: bool,
    pub thread: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Reach {
    pub kind: String,
    pub public: bool,
    pub people: usize,
    pub outside: usize,
    pub apps: usize,
    pub members: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum ActsAs {
    Person,
    App,
}

#[derive(Clone, Debug)]
pub struct Who {
    pub id: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Event {
    pub id: String,
    pub n: u64,
    pub at: Timestamp,
    pub account: AccountRef,
    pub kind: EventKind,
    pub provenance: Provenance,
    pub body: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventKind {
    Message,
    Edit,
    Delete,
    Change,
    Gap,
    Outcome,
}

#[derive(Clone, Debug)]
pub struct Provenance {
    pub who: Author,
    pub name: Option<String>,
    /// The hooks that wrote it anew.
    pub rewritten_by: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    Person,
    Other,
    Program,
    Gate,
    Unknown,
}

/// An event a hook has not let through yet.
#[derive(Clone, Debug)]
pub struct HeldEvent {
    pub id: String,
    pub conversation: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Pass,
    Rewrite { value: Value, say: Option<String> },
    Stop { code: String, say: Option<String> },
}

/// Why Gate does not wait for the answer any more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Nobody needs it, for this reason as a bare code.
    Question(String),
    /// Gate stops, and asks the same again after it started.
    Stopping,
}

/// Lets a hook say that its answer will take long, and tells it when nobody
/// waits for it any more. A hook that waits for that is given the time to end.
#[derive(Debug, Default)]
pub struct Waiting {
    later: AtomicBool,
    ended: watch::Sender<Option<Ended>>,
}

impl Waiting {
    pub fn later(&self) {
        self.later.store(true, Ordering::Relaxed);
    }

    pub fn is_later(&self) -> bool {
        self.later.load(Ordering::Relaxed)
    }

    pub fn end(&self, why: Ended) {
        self.ended.send_replace(Some(why));
    }

    pub async fn ended(&self) -> Ended {
        let mut ended = self.ended.subscribe();
        let why = ended.wait_for(Option::is_some).await;
        match why.ok().and_then(|why| why.clone()) {
            Some(why) => why,
            None => std::future::pending().await,
        }
    }
}
