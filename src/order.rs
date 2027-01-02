//! Which of several models of a role answers. They are tried in the order the
//! person named them, and one is passed over only when something other than
//! the question at hand shows that it cannot answer now: whoever writes what a
//! model fails at must not choose who judges it.

use crate::ask::{self, Answer, failed};
use crate::config::{Agent, Config, Role};
use crate::error::{Error, Result};
use crate::places::Places;
use crate::records::{Pause, Records};
use crate::serve::code;
use crate::standing;
use jiff::{SignedDuration, Timestamp};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// How long all of them together may take to answer one question.
const TOTAL: SignedDuration = SignedDuration::from_secs(300);
/// With less time than this left beside that of the probe, no other one is
/// asked.
const LEAST: SignedDuration = SignedDuration::from_secs(10);

/// Asked where a question failed, to learn whether the model answers at all.
const PROBE: &str = "Answer with the one word: ready";
const PROBE_LIMIT: SignedDuration = SignedDuration::from_secs(30);

/// How long one is passed over after it failed once, twice and so on.
const PAUSES: [SignedDuration; 4] = [
    SignedDuration::from_mins(5),
    SignedDuration::from_mins(10),
    SignedDuration::from_mins(20),
    SignedDuration::from_mins(30),
];
/// The same where its login, its plan or its usage limit is the reason.
const OF_LOGIN: SignedDuration = SignedDuration::from_hours(1);
/// How long a probe may be under way before another one begins.
const CLAIM: SignedDuration = SignedDuration::from_secs(60);

/// How models are asked, and what time it is meanwhile.
trait Reach: Send + Sync {
    fn put(&self, agent: &Agent, question: &str, limit: Duration) -> Result<String>;
    fn now(&self) -> Timestamp;
}

struct Processes {
    places: Places,
    role: Role,
}

impl Reach for Processes {
    fn put(&self, agent: &Agent, question: &str, limit: Duration) -> Result<String> {
        ask::put(&self.places, self.role, agent, question, limit)
    }

    fn now(&self) -> Timestamp {
        Timestamp::now()
    }
}

/// The answer of the first model that can give one, each within `limit`.
pub(crate) fn ask(
    places: &Places,
    config: &Config,
    role: Role,
    question: &str,
    limit: Duration,
) -> Result<Answer> {
    let reach = Processes {
        places: places.clone(),
        role,
    };
    let order = Order {
        places: places.clone(),
        config: config.clone(),
        role,
        limit,
        reach: Arc::new(reach),
    };
    order.ask(question)
}

#[derive(Clone)]
struct Order {
    places: Places,
    config: Config,
    role: Role,
    /// How long each may take.
    limit: Duration,
    reach: Arc<dyn Reach>,
}

enum Tried {
    /// The question went to this model and to no other, also without an
    /// answer.
    Settled(Result<Answer>),
    Unable(String),
}

enum Probed {
    Answers,
    Spent,
    Fails(String),
}

impl Order {
    fn models(&self) -> &[Agent] {
        self.config.models.of(self.role)
    }

    fn ask(&self, question: &str) -> Result<Answer> {
        let records = Records::open(&self.places)?;
        let ends = self.reach.now() + TOTAL;
        let (mut codes, mut probes) = (Vec::new(), Vec::new());
        for (place, agent) in self.models().iter().enumerate() {
            if let Some(pause) = records.pause_of(self.role, &standing::digest_of(agent))? {
                // The question itself never tries one out that may still be
                // away: whoever wrote it would wait for that.
                if ends.duration_since(self.reach.now()) >= PROBE_LIMIT
                    && self.is_due(agent, &pause)
                    && records.claim(self.role, &pause, self.reach.now(), CLAIM)?
                {
                    probes.push((place, self.probe_beside(place)));
                }
                codes.push(pause.code);
                continue;
            }
            match self.try_one(&records, place, question, ends)? {
                Tried::Settled(done) => return done,
                Tried::Unable(code) => codes.push(code),
            }
        }
        for (place, probe) in probes {
            if !probe.join().unwrap_or(false) {
                continue;
            }
            match self.try_one(&records, place, question, ends)? {
                Tried::Settled(done) => return done,
                Tried::Unable(code) => codes.push(code),
            }
        }
        Err(failed(self.role, reason(&codes)))
    }

    fn is_due(&self, agent: &Agent, pause: &Pause) -> bool {
        pause.until <= self.reach.now()
            || standing::is_renewed(&self.places, self.role, agent, &pause.code, pause.last)
    }

    fn try_one(
        &self,
        records: &Records,
        place: usize,
        question: &str,
        ends: Timestamp,
    ) -> Result<Tried> {
        let agent = &self.models()[place];
        let began = self.reach.now();
        let left = ends.duration_since(began) - PROBE_LIMIT;
        if left < LEAST {
            return Ok(Tried::Settled(Err(failed(self.role, "no_answer"))));
        }
        if !ask::count(records, agent, self.role)? {
            return Ok(Tried::Unable(ask::SPENT.into()));
        }
        let limit = self.limit.min(left.unsigned_abs());
        // Another question may have had it passed over meanwhile.
        let works = || records.resume(self.role, &standing::digest_of(agent));
        let why = match self.reach.put(agent, question, limit) {
            Ok(text) if !text.trim().is_empty() => {
                works()?;
                let by = agent.name();
                return Ok(Tried::Settled(Ok(Answer { text, by })));
            }
            Ok(_) => "no_answer".to_owned(),
            Err(error) if is_answer(&error) => {
                works()?;
                return Ok(Tried::Settled(Err(error)));
            }
            Err(error) => code(&error),
        };
        if standing::lasts(&why) {
            self.pause(records, agent, &why, began)?;
            return Ok(Tried::Unable(why));
        }
        match self.probe(records, place)? {
            Probed::Answers => Ok(Tried::Settled(Err(failed(self.role, &why)))),
            Probed::Spent => Ok(Tried::Unable(ask::SPENT.into())),
            Probed::Fails(code) => {
                let why = if standing::lasts(&code) { code } else { why };
                self.pause(records, agent, &why, began)?;
                Ok(Tried::Unable(why))
            }
        }
    }

    fn probe(&self, records: &Records, place: usize) -> Result<Probed> {
        let agent = &self.models()[place];
        if !ask::count(records, agent, self.role)? {
            return Ok(Probed::Spent);
        }
        let limit = PROBE_LIMIT.unsigned_abs();
        Ok(match self.reach.put(agent, PROBE, limit) {
            Ok(text) if text.trim().is_empty() => Probed::Fails("no_answer".into()),
            Ok(_) => Probed::Answers,
            Err(error) if is_answer(&error) => Probed::Answers,
            Err(error) => Probed::Fails(code(&error)),
        })
    }

    /// Learns beside the question whether one that was passed over answers
    /// again. Returns whether it does.
    fn probe_beside(&self, place: usize) -> JoinHandle<bool> {
        let order = self.clone();
        std::thread::spawn(move || order.look_again(place).unwrap_or(false))
    }

    fn look_again(&self, place: usize) -> Result<bool> {
        let records = Records::open(&self.places)?;
        let (agent, began) = (&self.models()[place], self.reach.now());
        match self.probe(&records, place)? {
            Probed::Answers => records.resume(self.role, &standing::digest_of(agent))?,
            Probed::Spent => return Ok(false),
            Probed::Fails(code) => {
                self.pause(&records, agent, &code, began)?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Passes the model over for a while, and with it those that would fail
    /// for the same login. A usage limit can be that of one model alone.
    fn pause(&self, records: &Records, agent: &Agent, code: &str, began: Timestamp) -> Result<()> {
        let now = self.reach.now();
        let is_of_login = standing::is_of_login(code);
        let pause = |agent: &Agent| {
            let length = |times: u32| match is_of_login {
                true => OF_LOGIN,
                false => PAUSES[(times as usize).clamp(1, PAUSES.len()) - 1],
            };
            let model = standing::digest_of(agent);
            records.pause(self.role, &model, code, began, now, length)
        };
        pause(agent)?;
        let own = standing::digest_of(agent);
        let shares = |other: &&Agent| {
            standing::needs_login(code)
                && standing::digest_of(other) != own
                && standing::share_login(self.role, agent, other)
        };
        self.models().iter().filter(shares).try_for_each(pause)
    }
}

/// Whether the model did answer, though with nothing to be read.
fn is_answer(error: &Error) -> bool {
    code(error) == ask::UNREADABLE
}

/// What is told where none could answer: first what may pass soon, then what
/// keeps one of them for long, and that no calls are left only where nothing
/// else is wrong.
fn reason(codes: &[String]) -> &str {
    let passes = |code: &&String| *code != ask::SPENT && !standing::lasts(code);
    let found = codes.iter().find(passes);
    let found = found.or_else(|| codes.iter().find(|code| *code != ask::SPENT));
    found.map_or(ask::SPENT, String::as_str)
}

#[cfg(test)]
mod tests;
