//! Akasha as a hook of Gate's: turns what Gate asks into an action, and what
//! is decided on it into an answer.

use super::{
    Action, ActsAs, Answer, Caller, Consent, Directory, Event, Facts, Happened, Keeps, Limits,
    Origin, Place, Reach, Said, State, Target,
};
use crate::error::{Error, Result};
use crate::judge::Judgment;
use crate::places::Places;
use akasha_gate::{
    self as gate, About, Author, Call, Ended, EventKind, EventMark, HeldEvent, Hook, Task,
};
use jiff::Timestamp;
use serde_json::Value;
use std::future::pending;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

/// How long the model waits for what was said before the action. The person is
/// asked then, who knows what they said.
const CATCHING_UP: Duration = Duration::from_secs(60);

/// What deciding needs of the rest of Akasha and of Gate.
pub trait Around: Directory + Send + Sync + 'static {
    /// Ends once Akasha took every event up to the mark. Names those another
    /// hook still holds.
    fn caught_up(&self, mark: EventMark) -> Task<'_, Result<Vec<HeldEvent>>>;

    /// What the model says about an action, going by the person's policy. It
    /// may take as long as it needs.
    fn judge(&self, shown: &Value, policy: &str) -> Judgment;

    /// More or fewer actions than before wait for the person.
    fn changed(&self) {}

    fn now(&self) -> Timestamp {
        Timestamp::now()
    }
}

/// Gate's `Waiting`, which only Gate can end.
trait Wait: Sync {
    fn later(&self);

    fn ended(&self) -> impl Future<Output = Ended> + Send;
}

impl Wait for gate::Waiting {
    fn later(&self) {
        self.later();
    }

    async fn ended(&self) -> Ended {
        self.ended().await
    }
}

/// It holds nothing open between two steps. While one question waits for the
/// person or the model, others are answered, Akasha's own among them.
pub struct Akasha<A> {
    around: Arc<A>,
    places: Places,
    limits: Limits,
    decided: watch::Sender<()>,
}

impl<A: Around> Akasha<A> {
    pub fn new(around: A, places: Places, limits: Limits) -> Self {
        Self {
            around: Arc::new(around),
            places,
            limits,
            decided: watch::Sender::new(()),
        }
    }

    /// The accounts and places, as this hook knows them.
    pub fn around(&self) -> Arc<A> {
        self.around.clone()
    }

    /// The person decided on something, or it was withdrawn. Every question
    /// that waits looks whether it was about it.
    pub fn look_again(&self) {
        self.decided.send_replace(());
    }

    /// Takes an event before Akasha stores it, and says whether it may.
    pub async fn take(&self, event: &gate::Event) -> Result<Keeps> {
        // What Gate itself tells was said nowhere.
        if matches!(event.kind, EventKind::Gap | EventKind::Outcome) {
            return Ok(Keeps::Yes);
        }
        if let Some(event) = said_in(event) {
            return self
                .with(move |consent, around| consent.take(&event, around, around.now()))
                .await;
        }
        let account = event.account.clone();
        let target = place_in(&event.body);
        self.with(move |consent, around| {
            let place = Place {
                account: &account.name,
                connection: account.id.as_str(),
                target: Some(&target),
            };
            consent.keeps(&place, around, around.now())
        })
        .await
    }

    /// Runs one step where it may block. Each opens the records for itself, so
    /// that none waits for the model of another.
    async fn with<T: Send + 'static>(
        &self,
        step: impl FnOnce(&mut Consent, &A) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (around, places, limits) = (self.around.clone(), self.places.clone(), self.limits);
        let step = move || step(&mut Consent::open(&places, limits)?, &around);
        let done = tokio::task::spawn_blocking(step).await;
        done.unwrap_or_else(|_| Err(Error::Unusable("the judgement of an action".into())))
    }

    async fn answer(&self, question: &gate::Question, wait: &impl Wait) -> gate::Answer {
        let gate::Asked::Out(call) = &question.about else {
            return gate::Answer::Pass;
        };
        let Some(action) = action_of(call, question) else {
            return stop("unknown_caller");
        };
        match self.decide(action, question.heard, wait).await {
            Ok(Answer::Pass) => gate::Answer::Pass,
            Ok(Answer::Rewrite { arguments }) => gate::Answer::Rewrite {
                value: arguments,
                say: None,
            },
            Ok(Answer::Stop { why }) => stop(&why),
            Ok(Answer::Waiting) | Err(_) => stop("judge_failed"),
        }
    }

    async fn decide(&self, action: Action, heard: EventMark, wait: &impl Wait) -> Result<Answer> {
        let mut decided = self.decided.subscribe();
        loop {
            decided.borrow_and_update();
            let answer = {
                let action = action.clone();
                self.with(move |consent, around| consent.ask(&action, around, around.now()))
                    .await?
            };
            if answer != Answer::Waiting {
                return Ok(answer);
            }
            let asked = {
                let id = action.id.clone();
                self.with(move |consent, _| consent.asked(&id)).await?
            };
            let asked = asked.ok_or(Error::Unknown("action"))?;
            let step = async {
                match asked.state {
                    State::Judging => self.judge(&asked.action, asked.round, heard).await,
                    State::Waiting => {
                        wait.later();
                        self.around.changed();
                        self.wait_for_person(&action.id, asked.expires, &mut decided)
                            .await
                    }
                    _ => Ok(()),
                }
            };
            // Only here: left while it is being asked, the action would be
            // written down after it was withdrawn.
            tokio::select! {
                biased;
                why = is_over(wait) => return self.withdraw(&action, why).await,
                done = step => done?,
            }
        }
    }

    async fn withdraw(&self, action: &Action, why: String) -> Result<Answer> {
        let (subject, id, round) = (action.subject.clone(), action.id.clone(), action.round);
        self.with(move |consent, around| {
            consent.withdraw(&subject, (&id, round), Some(&why), around.now())
        })
        .await?;
        self.around.changed();
        Ok(super::stop("withdrawn"))
    }

    async fn judge(&self, action: &Action, round: u32, heard: EventMark) -> Result<()> {
        let caught_up = tokio::time::timeout(CATCHING_UP, self.around.caught_up(heard)).await;
        let (id, subject) = (action.id.clone(), action.subject.clone());
        self.with(move |consent, around| {
            let rests_on = consent.rests_on(&subject)?;
            let is_missing = |one: &HeldEvent| match &one.conversation {
                Some(conversation) => rests_on.contains(&subject_of(conversation)),
                None => true,
            };
            let is_all_heard = match caught_up {
                Ok(Ok(held)) => !held.iter().any(is_missing),
                Ok(Err(_)) | Err(_) => false,
            };
            match is_all_heard {
                true => consent.put_before(
                    &id,
                    || around.now(),
                    |shown, policy| around.judge(shown, policy),
                ),
                false => consent.leave_to_person(&id, round, around.now()),
            }
        })
        .await?;
        Ok(())
    }

    /// Asking about it in full each time would end the question over a rule
    /// the person is just writing.
    async fn wait_for_person(
        &self,
        id: &str,
        expires: Timestamp,
        decided: &mut watch::Receiver<()>,
    ) -> Result<()> {
        loop {
            let left = expires.duration_since(self.around.now());
            let left = Duration::try_from(left).unwrap_or_default();
            if left.is_zero() {
                return Ok(());
            }
            // The sender lives as long as this hook, so this ends only by news.
            let _ = tokio::time::timeout(left, decided.changed()).await;
            let id = id.to_owned();
            let asked = self.with(move |consent, _| consent.asked(&id)).await?;
            if asked.is_none_or(|one| one.state != State::Waiting) {
                return Ok(());
            }
        }
    }
}

impl<A: Around> Hook for Akasha<A> {
    fn name(&self) -> &str {
        "akasha"
    }

    /// What comes in passes: nothing of it is an act of anybody's.
    fn about(&self) -> &[About] {
        &[About::Out]
    }

    fn ask<'a>(
        &'a self,
        question: &'a gate::Question,
        wait: &'a gate::Waiting,
    ) -> Task<'a, gate::Answer> {
        Box::pin(self.answer(question, wait))
    }
}

/// Ends once nobody needs the answer. What waits when Gate only stops is asked
/// about again, and the person may answer it until then.
async fn is_over(wait: &impl Wait) -> String {
    let why = match wait.ended().await {
        Ended::Stopping => pending().await,
        Ended::Withdrawn => "withdrawn",
        Ended::Expired => "expired",
        Ended::Gone => "gone",
        _ => "ended",
    };
    why.into()
}

fn stop(code: &str) -> gate::Answer {
    gate::Answer::Stop {
        code: code.parse().expect("a bare word of Akasha's own"),
        say: None,
    }
}

/// The name of the work a conversation is.
pub(crate) fn subject_of(conversation: &str) -> String {
    format!("conversation:{conversation}")
}

fn action_of(call: &Call, question: &gate::Question) -> Option<Action> {
    let (caller, subject, run) = match &call.caller {
        gate::Caller::Run { id, subject } => {
            let run = Some(id.to_string());
            (Caller::Secretary, subject.clone(), run)
        }
        gate::Caller::Akasha => (Caller::Akasha, "akasha".into(), None),
        gate::Caller::Ai { id, name } => {
            let (id, name) = (id.to_string(), name.clone());
            let subject = format!("ai:{id}");
            (Caller::Ai { id, name }, subject, None)
        }
        // Akasha gives the person no way to act through Gate by hand, so
        // somebody else uses their name.
        _ => return None,
    };
    let known = call.known.clone().unwrap_or_default();
    let targets = known.targets.unwrap_or_default();
    let replies_in = targets.iter().find_map(|one| {
        let place = format!("{}/{}", call.account.name, one.id);
        Some(subject_of(&format!("{place}/{}", one.thread.as_ref()?)))
    });
    Some(Action {
        id: call.id.to_string(),
        round: question.round,
        caller,
        service: call.service.clone(),
        account: call.account.name.clone(),
        connection: call.account.id.to_string(),
        tool: call.tool.clone(),
        arguments: call.arguments.clone(),
        targets: targets.into_iter().map(target_of).collect(),
        facts: Facts {
            only_reads: known.reads_only,
            reaches_others: known.reaches_others,
            can_be_undone: known.undo,
        },
        claims_to_read: call.claimed.reads_only == Some(true),
        reach: known.reach.map(|reach| Reach {
            kind: reach.kind,
            public: reach.public,
            people: reach.people,
            outside: reach.outside,
            apps: reach.apps,
            members: reach.members,
        }),
        notifies: known.notifies.map(|all| {
            let names = all.into_iter().map(|one| match one.name {
                Some(name) => format!("{name} ({})", one.id),
                None => one.id,
            });
            names.collect()
        }),
        acts_as: known.acts_as.map(|one| match one {
            gate::ActsAs::Person => ActsAs::Person,
            gate::ActsAs::App => ActsAs::App,
        }),
        summary: known.summary,
        shows: known.shows,
        wording: known.text_at,
        subject,
        run,
        replies_in,
        reason: call.said.reason.clone(),
        until: Some(question.until),
        may_have_happened: call.earlier.is_some(),
    })
}

fn target_of(target: gate::Target) -> Target {
    Target {
        id: target.id,
        name: target.name,
        within: target.within,
        unsure: target.unsure,
    }
}

/// What an event says of a message, or nothing where it is about something
/// else or lacks what names the message.
fn said_in(event: &gate::Event) -> Option<Event> {
    let happened = match event.kind {
        EventKind::Message => Happened::New,
        EventKind::Edit => Happened::Edited,
        EventKind::Delete => Happened::Deleted,
        _ => return None,
    };
    let field = |name: &str| event.body[name].as_str().map(str::to_owned);
    let (channel, ts) = (field("channel")?, field("ts")?);
    let direct = event.body["direct"] == true;
    let provenance = &event.provenance;
    let by_person = provenance.who == Author::Person;
    let by = match provenance.who {
        // Another hook is a program, and what it wrote nobody consented to.
        _ if !provenance.rewritten_by.is_empty() => Origin::Program,
        Author::Person => Origin::Person,
        Author::Other => Origin::Other,
        Author::Program | Author::Ai => Origin::Program,
        Author::Gate => Origin::Secretary,
        _ => Origin::Unknown,
    };
    let said = Said {
        source: format!("{}:{channel}:{ts}", event.account.id),
        account: event.account.name.clone(),
        connection: event.account.id.to_string(),
        conversation: None,
        target: (!direct || !by_person).then(|| Target {
            id: channel,
            name: field("channel_name").unwrap_or_default(),
            ..Target::default()
        }),
        at: event.at,
        by,
        name: provenance.name.clone(),
        text: field("text").unwrap_or_default(),
        named: event.body["named"] == true,
    };
    Some(Event {
        n: event.n,
        happened,
        conversation: subject_of(&field("conversation")?),
        direct,
        said,
    })
}

/// Where something changed, with what that lies in. What an event does not say
/// of it counts as unsure, so that a rule for the place or around it holds.
fn place_in(body: &Value) -> Target {
    let place = &body["place"];
    let text = |name: &str| place[name].as_str().unwrap_or_default().to_owned();
    let id = text("id");
    let within = place["within"].as_array().and_then(|all| {
        let ids = all.iter().map(|one| one.as_str().map(str::to_owned));
        ids.collect::<Option<Vec<_>>>()
    });
    Target {
        unsure: id.is_empty() || within.is_none() || place["unsure"] == true,
        id,
        name: text("name"),
        within: within.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests;
