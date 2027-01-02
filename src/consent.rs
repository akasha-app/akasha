//! Decides whether an action may happen: by the person's rules, by a model
//! that compares it with what the person said, and by the person's answer.
//! What waits for one of them is kept, and settled once.
//!
//! It knows an action only as whoever carries it out describes it, and never
//! carries one out.

mod action;
mod carried;
mod erasing;
mod granted;
mod hook;
mod notices;
mod rules;
#[cfg(test)]
pub(crate) mod tests;
mod words;

use action::Agreed;
pub(crate) use action::is_unseen;
pub use action::{Action, ActsAs, Caller, Class, Facts, Reach, Target};
pub use granted::{Granted, Place as GrantedPlace};
pub(crate) use hook::subject_of;
pub use hook::{Akasha, Around};
pub use notices::{Came, Notice, Stands};
pub use rules::{Decision, Named, OfTool, Rule};
pub use words::{Event, Happened, Origin, Said};

use crate::error::{Error, Result};
use crate::inbox::create_schema;
use crate::judge::Judgment;
use crate::outside::SignedOut;
use crate::places::Places;
use carried::Before;
use granted::{Says, Work};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use rules::{Act, Pinned};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(20);

/// How long an action waits for the model before the person is asked.
const JUDGING: SignedDuration = SignedDuration::from_mins(2);

const LONGEST_WHY: usize = 1_000;

/// Far more than work needs, and little enough that a run in a loop neither
/// buries the person nor does much harm.
const ACTIONS_AN_HOUR: usize = 60;
const READINGS_AN_HOUR: usize = 600;

const HEADING: &str = "# What may go out without asking you, and what never may.\n\n";

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS actions(
  id TEXT NOT NULL,
  round INTEGER NOT NULL,
  subject TEXT NOT NULL,
  digest TEXT NOT NULL,
  connection TEXT NOT NULL,
  state TEXT NOT NULL,
  updated INTEGER NOT NULL,
  passed INTEGER,
  body TEXT NOT NULL,
  PRIMARY KEY(id,round));
CREATE INDEX IF NOT EXISTS actions_state ON actions(state);
CREATE INDEX IF NOT EXISTS actions_digest ON actions(subject,digest);
CREATE TABLE IF NOT EXISTS pins(
  connection TEXT NOT NULL,
  name TEXT NOT NULL,
  id TEXT NOT NULL,
  PRIMARY KEY(connection,name));
CREATE TABLE IF NOT EXISTS had(
  connection TEXT NOT NULL,
  action TEXT NOT NULL,
  lost INTEGER NOT NULL,
  PRIMARY KEY(connection,action));
CREATE TABLE IF NOT EXISTS spent(
  id TEXT PRIMARY KEY,
  subject TEXT NOT NULL,
  reads INTEGER NOT NULL,
  at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS trusted(
  connection TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS seen(
  what TEXT PRIMARY KEY,
  mark TEXT NOT NULL);
";

/// What whoever asked about an action is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Pass,
    /// It may happen with these arguments in the place of its own.
    Rewrite {
        arguments: Value,
    },
    /// It must not happen, for this reason as a bare code.
    Stop {
        why: String,
    },
    /// Nobody has decided yet. Asked again, it is told what came of it.
    Waiting,
}

fn stop(why: &str) -> Answer {
    Answer::Stop { why: why.into() }
}

/// The accounts and places the rules name, as the services know them.
pub trait Directory {
    /// Those that were disconnected too.
    fn accounts(&self) -> Vec<Account>;

    /// Whether the account has a tool of this name. None where nobody can tell
    /// now.
    fn has_tool(&self, connection: &str, tool: &str) -> Option<bool>;

    /// The identity a name in a rule stands for, or none when the account
    /// knows no such place. An error says that this cannot be told now.
    fn find(&self, connection: &str, name: &str) -> Result<Option<String>>;

    /// The tool that reads what is said there. A rule that forbids it for a
    /// place keeps back what was said there as well. None where nobody can tell,
    /// as for an account that was disconnected.
    fn reading(&self, connection: &str) -> Option<String>;

    /// The ids of the AIs the person let in.
    fn ais(&self) -> Vec<String>;

    /// How often an open task ended so far. None while it is closed, and where
    /// nobody can tell.
    fn endings(&self, task: i64) -> Option<usize>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    /// Another account under the same name has another one.
    pub connection: String,
    /// It was disconnected, or another one took its place.
    pub ended: bool,
}

/// Where something was said.
#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub account: &'a str,
    pub connection: &'a str,
    /// Unset for what the person said in the direct conversation.
    pub target: Option<&'a Target>,
}

/// Whether what arrives may be stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    Yes,
    /// The person forbade to read there.
    No,
    /// The rules do not tell now. It has to be asked again.
    NotKnown,
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long an action waits for a decision.
    pub patience: SignedDuration,
    /// How many wait at once. One piece of work can take half of them.
    pub waiting: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            patience: SignedDuration::from_hours(72),
            waiting: 30,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Waits for the model.
    Judging,
    /// Waits for the person.
    Waiting,
    /// Agreed to. It is looked at once more when it is asked about again.
    Approved,
    /// Whoever asked was told that it may happen.
    Passed,
    Refused,
    Expired,
    Withdrawn,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Judging => "judging",
            Self::Waiting => "waiting",
            Self::Approved => "approved",
            Self::Passed => "passed",
            Self::Refused => "refused",
            Self::Expired => "expired",
            Self::Withdrawn => "withdrawn",
        }
    }

    fn is_undecided(self) -> bool {
        matches!(self, Self::Judging | Self::Waiting)
    }
}

/// What settled whether an action may happen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum Decided {
    /// Only the person sees it, and it can be undone.
    Class,
    Rule {
        rule: String,
    },
    /// The service says that it only reads, and the person trusts it in that.
    /// Only earlier versions wrote it down, and their records are still read.
    Claim,
    /// The person let the like of it pass until the task ends.
    Task,
    Model {
        why: String,
    },
    Person {
        yes: bool,
        /// Whether they wrote the text anew.
        changed: bool,
    },
    /// The person refused the same for the same work before.
    EarlierAnswer {
        action: String,
    },
}

/// An action that was asked about, as it stands.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Asked {
    /// With the person's text, where they wrote one.
    pub action: Action,
    /// Its text and arguments before that.
    before: Option<(Option<String>, Value)>,
    pub state: State,
    /// Why it stands so, as a bare code.
    pub why: Option<String>,
    pub decided: Option<Decided>,
    /// What the model has against it, for the person who decides instead.
    doubt: Option<String>,
    /// Marks the policy the model went by.
    policy: Option<String>,
    /// Grows when what there is to decide on changes, also where whoever
    /// carries it out does not ask anew. Whoever decides names the one they
    /// saw.
    pub round: u32,
    pub created: Timestamp,
    pub updated: Timestamp,
    pub expires: Timestamp,
    /// The person took the refusal back.
    lifted: bool,
    /// It is known not to have happened after all.
    failed: bool,
    /// Its texts were removed.
    forgotten: bool,
    /// What was known when it was agreed to, where it was asked about again.
    /// Earlier versions did not write it down.
    agreed_to: Option<Agreed>,
}

/// What the model or the person says about an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Ask,
    /// It is meant to harm. The person is not asked: one consent given in
    /// haste could do what nobody can undo.
    Refuse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    Yes,
    /// It changed since. Whoever decided has to look again.
    Stale,
    /// It does not wait for that.
    TooLate,
}

/// What changed in the person's limits since they read it last. Each names
/// what it is about by a mark, so that nothing counts as read that changed
/// meanwhile.
#[derive(Default)]
pub struct News {
    /// The rules that hold now.
    pub rules: Option<(String, Vec<Named>)>,
    pub policy: Option<String>,
}

/// What the person has to change in their rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flaws {
    /// Why nothing goes out until then.
    pub stops: Option<String>,
    /// The places in the file of those that name an action the account does not
    /// have. One that forbids or asks holds for every action until then, and one
    /// that allows for none.
    pub lost: Vec<usize>,
}

/// Why there are no rules to go by.
enum Trouble {
    /// The person has to mend the file.
    File(String),
    /// A name could not be looked up now.
    Away,
    Failed(Error),
}

impl Trouble {
    /// It for the person who makes a rule just now.
    fn told(self) -> Error {
        match self {
            Self::File(why) => Error::Malformed(why),
            Self::Away => Error::Malformed("the service cannot be reached".into()),
            Self::Failed(error) => error,
        }
    }
}

impl<E: Into<Error>> From<E> for Trouble {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

pub struct Consent {
    connection: Connection,
    rules: PathBuf,
    policy: PathBuf,
    limits: Limits,
    before: Before,
}

impl Consent {
    pub fn open(places: &Places, limits: Limits) -> Result<Self> {
        let mut connection = Connection::open(places.consent())?;
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "secure_delete", true)?;
        create_schema(&connection, SCHEMA)?;
        create_schema(&connection, words::SCHEMA)?;
        create_schema(&connection, carried::SCHEMA)?;
        create_schema(&connection, notices::SCHEMA)?;
        create_schema(&connection, granted::SCHEMA)?;
        granted::complete(&mut connection)?;
        Ok(Self {
            connection,
            rules: places.rules(),
            policy: places.policy(),
            limits,
            before: Before::new(places),
        })
    }

    /// Makes sure that what Gate kept of the person's limits is here. Until
    /// then the files here say less than the person did, so nothing may go by
    /// them.
    pub fn carry_over(&mut self) -> Result<()> {
        if carried::is_done(&self.connection)? {
            return Ok(());
        }
        let before = self.before.clone();
        let tx = self.begin()?;
        // Until it is written down that this is done.
        let _alone = before.alone()?;
        before.carry(&tx).map_err(Error::configuration)?;
        Ok(tx.commit()?)
    }

    fn begin(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }

    /// Whether the action may happen. The same action can be asked about
    /// again at any time: it is decided on once.
    pub fn ask(
        &mut self,
        action: &Action,
        directory: &impl Directory,
        now: Timestamp,
    ) -> Result<Answer> {
        let rules = match self.rules(directory) {
            Ok(rules) => rules,
            Err(Trouble::File(_)) => return Ok(stop("rules_unusable")),
            Err(Trouble::Away) => return Ok(stop("rules_unreachable")),
            Err(Trouble::Failed(error)) => return Err(error),
        };
        // The names in the rules stand for what they mean at the account that
        // is connected now, so they say nothing about one it replaced.
        let known = directory.accounts().iter().any(|one| {
            !one.ended && one.name == action.account && one.connection == action.connection
        });
        if !known {
            return Ok(stop("unknown_account"));
        }
        let limits = self.limits;
        // Outside the transaction: what tells it can be slow.
        let work = Work::of(action, directory);
        // One that cannot be read is not the one the model went by.
        let policy = self.policy().ok().map(|text| digest(&text));
        let tx = self.begin()?;
        let answer = if action.caller == Caller::Akasha {
            // It can neither wait nor ask: the question may be about how the
            // person is told of another one.
            match judge(&tx, &rules, action, now)? {
                Some(_) => stop("rule"),
                None => Answer::Pass,
            }
        } else if action.class() == Class::Read {
            // Reading cannot wait for an answer, so `ask` keeps it back too.
            match judge(&tx, &rules, action, now)? {
                _ if !spend(&tx, action, true, now)? => stop("too_often"),
                Some(rule) if rule.decision != Decision::Allow => stop("rule"),
                _ => Answer::Pass,
            }
        } else {
            forget_forbidden(&tx, &rules, directory, now)?;
            let asked = find(&tx, &action.id)?;
            // What was asked already is the person's to answer.
            let passes = asked.is_none() && passes_by_claim(&tx, &rules, action, now)?;
            match asked {
                None if passes && !spend(&tx, action, true, now)? => stop("too_often"),
                None if passes => Answer::Pass,
                Some(asked) if asked.action.round == action.round => {
                    again(&tx, &rules, (policy, work), asked, action, now)?
                }
                Some(asked) if asked.action.round > action.round => stop("asked_anew"),
                Some(asked) => {
                    let agreed_to = asked.last_agreed();
                    let worse = agreed_to.as_ref().and_then(|it| asked.worse(it, action));
                    let anew = Anew {
                        round: supersede(&tx, asked, action)?,
                        agreed_to,
                        worse,
                    };
                    first(&tx, &rules, action, (anew, work), limits, now)?
                }
                None if !spend(&tx, action, false, now)? => stop("too_often"),
                None => {
                    let anew = Anew {
                        round: 1,
                        agreed_to: None,
                        worse: None,
                    };
                    first(&tx, &rules, action, (anew, work), limits, now)?
                }
            }
        };
        tx.commit()?;
        Ok(answer)
    }

    /// Whether what arrives from a place may be stored. A rule that forbids to
    /// read there keeps it back as well.
    pub fn keeps(
        &mut self,
        place: &Place,
        directory: &impl Directory,
        now: Timestamp,
    ) -> Result<Keeps> {
        if place.target.is_none() {
            return Ok(Keeps::Yes);
        }
        let rules = match self.rules(directory) {
            Ok(rules) => rules,
            Err(Trouble::File(_) | Trouble::Away) => return Ok(Keeps::NotKnown),
            Err(Trouble::Failed(error)) => return Err(error),
        };
        keeps(&rules, place, directory, now)
    }

    /// Shows what waits for the model or the person, oldest first.
    pub fn pending(&mut self, state: State) -> Result<Vec<Value>> {
        let tx = self.begin()?;
        let mut shown = Vec::new();
        for asked in in_state(&tx, state)? {
            shown.push(show(&tx, &asked)?);
        }
        Ok(shown)
    }

    /// The actions that wait for the person, once what waited too long is
    /// ended.
    pub fn waiting(&mut self, now: Timestamp) -> Result<Vec<Asked>> {
        self.tidy(now)?;
        in_state(&self.begin()?, State::Waiting)
    }

    pub fn asked(&mut self, id: &str) -> Result<Option<Asked>> {
        find(&self.begin()?, id)
    }

    /// The action as it was asked about in that round. Nothing where it changed
    /// within its own round since.
    pub fn asked_in(&mut self, id: &str, round: u32) -> Result<Option<Asked>> {
        let rounds = select(&self.begin()?, "id=?", [id])?;
        Ok(rounds.into_iter().find(|asked| asked.round == round))
    }

    /// Puts an action before the model and takes what it says.
    pub fn put_before(
        &mut self,
        id: &str,
        now: impl Fn() -> Timestamp,
        model: impl FnOnce(&Value, &str) -> Judgment,
    ) -> Result<Taken> {
        let policy = self.policy()?;
        let (shown, round) = {
            let tx = self.begin()?;
            match find(&tx, id)?.filter(|asked| asked.state == State::Judging) {
                Some(asked) => (show(&tx, &asked)?, asked.round),
                None => return Ok(Taken::TooLate),
            }
        };
        // It takes long, and what it is about can change meanwhile.
        let judgment = model(&shown, &policy);
        let verdict = match judgment.passes {
            true => Verdict::Pass,
            false => Verdict::Ask,
        };
        self.verdict_by(&policy, (id, round), verdict, &judgment.why, now())
    }

    /// Takes the model's verdict on what no rule decides.
    pub fn verdict(
        &mut self,
        id: &str,
        round: u32,
        verdict: Verdict,
        why: &str,
        now: Timestamp,
    ) -> Result<Taken> {
        let policy = self.policy()?;
        self.verdict_by(&policy, (id, round), verdict, why, now)
    }

    fn verdict_by(
        &mut self,
        policy: &str,
        (id, round): (&str, u32),
        verdict: Verdict,
        why: &str,
        now: Timestamp,
    ) -> Result<Taken> {
        let why: String = why.chars().take(LONGEST_WHY).collect();
        self.settle(id, round, now, |asked| {
            if asked.state != State::Judging {
                return false;
            }
            asked.policy = Some(digest(policy));
            match verdict {
                Verdict::Pass => asked.put(State::Approved, None, Some(Decided::Model { why })),
                Verdict::Ask => {
                    asked.put(State::Waiting, Some("model"), None);
                    asked.doubt = Some(why);
                }
                Verdict::Refuse => {
                    asked.put(State::Refused, Some("model"), Some(Decided::Model { why }));
                }
            }
            true
        })
    }

    /// Takes the person's yes, with a text of their own in the place of the
    /// first where they wrote one.
    pub fn agree(
        &mut self,
        id: &str,
        round: u32,
        text: Option<&str>,
        now: Timestamp,
    ) -> Result<Taken> {
        let mut fixed = false;
        let taken = self.settle(id, round, now, |asked| {
            let changed = match text.map(|text| asked.reword(text)) {
                Some(false) => {
                    fixed = true;
                    return false;
                }
                _ => asked.before.is_some(),
            };
            let decided = Decided::Person { yes: true, changed };
            asked.put(State::Approved, None, Some(decided));
            true
        })?;
        match fixed {
            true => Err(Error::Malformed("the text of this action is fixed".into())),
            false => Ok(taken),
        }
    }

    pub fn refuse(&mut self, id: &str, round: u32, now: Timestamp) -> Result<Taken> {
        self.settle(id, round, now, |asked| {
            let decided = Decided::Person {
                yes: false,
                changed: false,
            };
            asked.put(State::Refused, Some("person"), Some(decided));
            true
        })
    }

    /// Lets one decision through on an action nobody decided on yet.
    fn settle(
        &mut self,
        id: &str,
        round: u32,
        now: Timestamp,
        decide: impl FnOnce(&mut Asked) -> bool,
    ) -> Result<Taken> {
        let tx = self.begin()?;
        let mut asked = find(&tx, id)?.ok_or(Error::Unknown("action"))?;
        if !asked.state.is_undecided() {
            return Ok(Taken::TooLate);
        }
        if asked.round != round {
            return Ok(Taken::Stale);
        }
        let in_time = now < asked.expires;
        if in_time {
            if !decide(&mut asked) {
                return Ok(Taken::TooLate);
            }
        } else {
            asked.put(State::Expired, None, None);
        }
        save(&tx, &mut asked, now)?;
        tx.commit()?;
        Ok(if in_time { Taken::Yes } else { Taken::TooLate })
    }

    /// Whoever asked does not want it any more. Only the work it belongs to
    /// can say so, and only for the round that was asked: a later one is
    /// another question. `why` is a bare code.
    pub fn withdraw(
        &mut self,
        subject: &str,
        (id, round): (&str, u32),
        why: Option<&str>,
        now: Timestamp,
    ) -> Result<bool> {
        let tx = self.begin()?;
        let Some(mut asked) = find(&tx, id)?.filter(|one| one.action.subject == subject) else {
            return Err(Error::Unknown("action"));
        };
        let is_open = asked.state.is_undecided() || asked.state == State::Approved;
        if !is_open || asked.action.round != round {
            return Ok(false);
        }
        asked.put(State::Withdrawn, why, None);
        save(&tx, &mut asked, now)?;
        tx.commit()?;
        Ok(true)
    }

    /// The person takes a refusal back, so that the same can be asked again.
    pub fn lift(&mut self, id: &str, now: Timestamp) -> Result<bool> {
        let tx = self.begin()?;
        let asked = find(&tx, id)?.ok_or(Error::Unknown("action"))?;
        // It can be one that was refused for an earlier answer.
        let digest = digest_of(&tx, &asked)?;
        let Some(mut refusal) = refusal(&tx, &asked.action.subject, &digest)? else {
            return Ok(false);
        };
        refusal.lifted = true;
        save(&tx, &mut refusal, now)?;
        tx.commit()?;
        Ok(true)
    }

    /// Whoever carries it out is done with it, so nobody needs a decision any
    /// more. One that passed and certainly did not happen takes nothing of the
    /// number a rule allows.
    pub fn ended(&mut self, id: &str, happened: bool, now: Timestamp) -> Result<()> {
        let tx = self.begin()?;
        let Some(mut asked) = find(&tx, id)? else {
            return Ok(());
        };
        match asked.state {
            State::Judging | State::Waiting | State::Approved => {
                asked.put(State::Withdrawn, Some("ended"), None);
            }
            State::Passed if !happened => asked.failed = true,
            _ => return Ok(()),
        }
        save(&tx, &mut asked, now)?;
        Ok(tx.commit()?)
    }

    /// Ends what waited too long, for the model or for anybody. Returns what
    /// changed.
    pub fn tidy(&mut self, now: Timestamp) -> Result<Vec<String>> {
        let tx = self.begin()?;
        let mut changed = Vec::new();
        for state in [State::Judging, State::Waiting, State::Approved] {
            for mut asked in in_state(&tx, state)? {
                if overdue(&mut asked, now) {
                    save(&tx, &mut asked, now)?;
                    changed.push(asked.action.id);
                }
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Lets the like of an action pass from now on, as a rule in the person's
    /// file. It is refused where a stricter rule would hold all the same.
    pub fn allow_always(
        &mut self,
        id: &str,
        per_day: u32,
        until: Option<Date>,
        directory: &(impl Directory + ?Sized),
        now: Timestamp,
    ) -> Result<Rule> {
        let wrong = |why: &str| Error::Malformed(why.into());
        let action = self.asked(id)?.ok_or(Error::Unknown("action"))?.action;
        if action.targets.iter().any(|one| one.id.is_empty()) {
            return Err(wrong("nobody knows what this action is done to"));
        }
        let who = match &action.caller {
            Caller::Ai { id, .. } => Some(id.clone()),
            Caller::Secretary | Caller::Akasha => None,
        };
        let rule = Rule {
            who,
            account: action.account.clone(),
            action: action.tool.clone(),
            // A name could mean another place by the time it is looked up.
            to: action.targets.iter().map(|one| one.id.clone()).collect(),
            decision: Decision::Allow,
            per_day: Some(per_day),
            until,
        };
        let before = self.rules_text()?;
        // Several that are let pass at once can need the same one.
        let is_there = rules::parse(&before).is_ok_and(|rules| rules.contains(&rule));
        let names: Vec<&str> = action.targets.iter().map(|one| one.name.as_str()).collect();
        let text = match is_there {
            true => before.clone(),
            false => with_rule(&before, &rule, &names.join(", ")),
        };
        self.check_allowed(&text, act(&action), &action.targets, directory, now)?;
        if !is_there {
            self.rewrite_rules(&before, &text)?;
        }
        Ok(rule)
    }

    /// Refuses a file in which something stricter holds than the consent that
    /// was just written into it.
    fn check_allowed(
        &mut self,
        text: &str,
        act: Act,
        targets: &[Target],
        directory: &(impl Directory + ?Sized),
        now: Timestamp,
    ) -> Result<()> {
        let (pinned, ..) = self.pin(text, directory).map_err(Trouble::told)?;
        let unused = |_: &Pinned| Ok::<_, Error>(false);
        let found = rules::judge(&pinned, act, targets, day_of(now), unused)?;
        match found.is_some_and(|one| one.rule.decision == Decision::Allow) {
            true => Ok(()),
            false => Err(Error::Malformed(
                "a stricter rule holds for this action".into(),
            )),
        }
    }

    /// Has one rule about this tool alone, wherever it acts, in place of those
    /// there are, or none. What allows holds only while nobody knows where the
    /// tool acts. False, and nothing changed, where less would be asked and the
    /// person did not sign for it.
    pub fn settle_tool(
        &mut self,
        (account, tool): (&str, &str),
        to: Option<(Decision, Option<u32>)>,
        is_signed: bool,
        directory: Option<&dyn Directory>,
        now: Timestamp,
    ) -> Result<bool> {
        // It would be a rule about every tool.
        if tool == "*" {
            return Err(Error::Malformed("no rule can be about this tool".into()));
        }
        let before = self.rules_text()?;
        let mut left = rules::parse(&before).map_err(Error::Malformed)?;
        let found = OfTool::find(&left, account, tool, now);
        if found.is_widened_by(to.map(|(decision, _)| decision)) && !is_signed {
            return Ok(false);
        }
        let by_hand = || Error::Malformed("the rules have to be changed by hand".into());
        let mut text = before.clone();
        for at in (0..left.len()).rev() {
            if left[at].is_of_tool(account, tool) {
                left.remove(at);
                text = rules::without(&text, at).ok_or_else(by_hand)?;
            }
        }
        if let Some((decision, per_day)) = to {
            let rule = Rule {
                who: None,
                account: account.into(),
                action: tool.into(),
                to: Vec::new(),
                decision,
                per_day,
                until: None,
            };
            text = with_rule(&text, &rule, "");
            left.push(rule);
        }
        if rules::parse(&text).map_err(Error::Malformed)? != left {
            return Err(by_hand());
        }
        if let Some((Decision::Allow, _)) = to {
            let directory = directory.ok_or_else(crate::outside::not_running)?;
            let accounts = directory.accounts().into_iter();
            let mut accounts = accounts.filter(|one| one.name == account && !one.ended);
            let connection = accounts.next().ok_or(Error::Unknown("account any more"))?;
            let act = Act {
                caller: &Caller::Secretary,
                account,
                connection: &connection.connection,
                tool: Some(tool),
            };
            self.check_allowed(&text, act, &[], directory, now)?;
        }
        self.rewrite_rules(&before, &text)?;
        Ok(true)
    }

    /// Lets the like of an action pass until the task it is for ends, as long as
    /// it goes no further than this one. It is
    /// refused where a rule would have the person asked all the same.
    pub fn allow_for_task(
        &mut self,
        id: &str,
        per_day: u32,
        directory: &(impl Directory + ?Sized),
        now: Timestamp,
    ) -> Result<Granted> {
        let wrong = |why: &str| Error::Malformed(why.into());
        let action = self.asked(id)?.ok_or(Error::Unknown("action"))?.action;
        let work = Work::of(&action, directory);
        let work = work.ok_or_else(|| wrong("this has to be asked about each time"))?;
        let rules = self.rules(directory).map_err(Trouble::told)?;
        let tx = self.begin()?;
        if judge(&tx, &rules, &action, now)?.is_some_and(|one| one.decision != Decision::Allow) {
            return Err(wrong("a stricter rule holds for this action"));
        }
        let granted = granted::add(&tx, &action, work, per_day)?;
        tx.commit()?;
        Ok(granted)
    }

    /// What passes until a task ends, the oldest first.
    pub fn granted(&mut self) -> Result<Vec<Granted>> {
        granted::all(&self.begin()?)
    }

    /// Has the person asked again. False when it was gone already.
    pub fn take_back(&mut self, granted: i64) -> Result<bool> {
        let sql = "DELETE FROM granted WHERE id=?";
        let is_gone = self.connection.execute(sql, [granted])? > 0;
        self.flush()?;
        Ok(is_gone)
    }

    /// Nothing passes for the task any more, also if it is opened again.
    pub fn end_task(&mut self, task: i64) -> Result<()> {
        let sql = "DELETE FROM granted WHERE task=?";
        self.connection.execute(sql, [task])?;
        self.flush()
    }

    /// The rules as the person wrote them, in the order of the file. It shows
    /// them also where one names a place nobody knows any more.
    pub fn rules_written(&mut self) -> Result<Vec<Rule>> {
        rules::parse(&self.rules_text()?).map_err(Error::Malformed)
    }

    /// The same, with what the file calls the places beside their ids.
    pub fn rules_named(&mut self) -> Result<Vec<Named>> {
        rules::named(&self.rules_text()?).map_err(Error::Malformed)
    }

    /// Takes a rule out of the file. `at` is its place in the list, and `rule`
    /// what the person saw there. False when the file says something else by
    /// now, so that no other rule goes in its place.
    pub fn drop_rule(&mut self, at: usize, rule: &Rule) -> Result<bool> {
        let text = self.rules_text()?;
        let mut left = rules::parse(&text).map_err(Error::Malformed)?;
        if left.get(at) != Some(rule) {
            return Ok(false);
        }
        left.remove(at);
        let after = rules::without(&text, at)
            .filter(|text| rules::parse(text).is_ok_and(|rules| rules == left))
            .ok_or_else(|| Error::Malformed("the rules have to be changed by hand".into()))?;
        self.rewrite_rules(&text, &after)?;
        Ok(true)
    }

    /// What the person changes here they know of, and nothing else. Refused
    /// where the file is not `before` any more: writing over it could lose a
    /// rule that forbids.
    fn rewrite_rules(&mut self, before: &str, after: &str) -> Result<()> {
        // Every change from the Desk comes through here.
        static WRITING: Mutex<()> = Mutex::new(());
        let _alone = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        if self.rules_text()? != before {
            return Err(Error::Malformed("the rules changed meanwhile".into()));
        }
        let is_known = !self.is_new("rules", &digest(before), is_empty(before))?;
        replace(&self.rules, after)?;
        match is_known {
            true => self.note_seen("rules", &digest(after)),
            false => Ok(()),
        }
    }

    /// Whether what the service of this account says only reads passes unasked.
    /// The person says so for the account there is, and not for the next one
    /// under its name.
    pub fn trust(&mut self, connection: &str, trusts: bool) -> Result<()> {
        let sql = match trusts {
            true => "INSERT OR IGNORE INTO trusted VALUES(?)",
            false => "DELETE FROM trusted WHERE connection=?",
        };
        self.connection.execute(sql, [connection])?;
        Ok(())
    }

    pub fn trusts(&mut self, connection: &str) -> Result<bool> {
        is_trusted(&self.begin()?, connection)
    }

    fn rules_text(&mut self) -> Result<String> {
        self.carry_over()?;
        read(&self.rules).map_err(|_| Error::Malformed("the rules cannot be read".into()))
    }

    /// Keeps what was said for a subject.
    pub fn hear(&mut self, subject: &str, said: &Said, now: Timestamp) -> Result<()> {
        let tx = self.begin()?;
        words::add(&tx, subject, said, now)?;
        Ok(tx.commit()?)
    }

    /// Whoever said it wrote it anew.
    pub fn rewritten(&mut self, source: &str, text: &str, named: bool, by: Origin) -> Result<()> {
        let tx = self.begin()?;
        let subjects = words::change(&tx, source, (text, named, by))?;
        reconsider(&tx, &subjects)?;
        Ok(tx.commit()?)
    }

    /// Whoever said it took it back.
    pub fn taken_back(&mut self, source: &str) -> Result<()> {
        let tx = self.begin()?;
        let subjects = words::remove(&tx, source)?;
        reconsider(&tx, &subjects)?;
        Ok(tx.commit()?)
    }

    /// Takes what happened to a message, and says whether it may be stored.
    /// The same event can come again at any time: it counts once.
    pub fn take(
        &mut self,
        event: &Event,
        directory: &impl Directory,
        now: Timestamp,
    ) -> Result<Keeps> {
        let said = &event.said;
        let keeps = self.keeps(&said.place(), directory, now)?;
        if keeps == Keeps::NotKnown {
            return Ok(keeps);
        }
        let tx = self.begin()?;
        if words::is_news(&tx, event, now)? {
            let by_person = said.by == Origin::Person;
            let says = keeps == Keeps::Yes
                && event.happened != Happened::Deleted
                && !said.text.is_empty()
                // In the direct conversation nobody else speaks.
                && (by_person || !event.direct);
            let had: BTreeSet<String> = {
                let holding = words::holding(&tx, &said.source)?;
                holding.into_iter().map(|(subject, _)| subject).collect()
            };
            let mut changed = match says {
                true => words::change(&tx, &said.source, (&said.text, said.named, said.by))?,
                false => words::remove(&tx, &said.source)?,
            };
            if says && !had.contains(&event.conversation) {
                let said = Said {
                    conversation: Some(event.conversation.clone()),
                    ..said.clone()
                };
                let mut subjects = BTreeSet::from([event.conversation.clone()]);
                if by_person {
                    subjects.extend(words::following(&tx, &event.conversation)?);
                }
                for subject in &subjects {
                    words::add(&tx, subject, &said, now)?;
                }
                let joined = join_grounds(&tx, &subjects, &said, now)?;
                // The question came before it: the model is shown it, and what it
                // said already stands.
                if by_person {
                    changed.extend(joined);
                }
            }
            reconsider(&tx, &changed)?;
        }
        tx.commit()?;
        Ok(keeps)
    }

    /// The conversations in which was said what a piece of work rests on.
    pub fn rests_on(&mut self, subject: &str) -> Result<BTreeSet<String>> {
        let tx = self.begin()?;
        let mut found = words::followed(&tx, subject)?;
        found.insert(subject.to_owned());
        for person in [true, false] {
            let said = words::of(&tx, subject, person)?;
            found.extend(said.into_iter().filter_map(|one| one.conversation));
        }
        Ok(found)
    }

    /// Something said where an action comes from cannot be read yet, so the
    /// model would judge without it.
    pub fn leave_to_person(&mut self, id: &str, round: u32, now: Timestamp) -> Result<Taken> {
        self.settle(id, round, now, |asked| {
            let judging = asked.state == State::Judging;
            if judging {
                asked.put(State::Waiting, Some("unheard"), None);
            }
            judging
        })
    }

    /// Lets one piece of work rest on what the person said for another, and on
    /// what they say there later: it can take back what they asked for. What
    /// others said is never passed on. Returns how much there was.
    pub fn pass_on(&mut self, from: &str, to: &str, now: Timestamp) -> Result<usize> {
        let tx = self.begin()?;
        let said = words::of(&tx, from, true)?;
        for one in &said {
            let mut one = one.clone();
            one.conversation.get_or_insert_with(|| from.into());
            words::add(&tx, to, &one, now)?;
        }
        words::follow(&tx, from, to, now)?;
        tx.commit()?;
        Ok(said.len())
    }

    /// Removes the texts of what ended before, and what was said before.
    pub fn forget(&mut self, before: Timestamp) -> Result<()> {
        let tx = self.begin()?;
        for state in [
            State::Passed,
            State::Refused,
            State::Expired,
            State::Withdrawn,
        ] {
            for mut asked in in_state(&tx, state)? {
                if asked.updated < before && !asked.forgotten {
                    asked.forget_texts();
                    let since = asked.updated;
                    save(&tx, &mut asked, since)?;
                }
            }
        }
        let before = before.as_millisecond();
        tx.execute("DELETE FROM words WHERE kept<?", [before])?;
        tx.execute("DELETE FROM heard WHERE kept<?", [before])?;
        tx.execute("DELETE FROM followed WHERE kept<?", [before])?;
        notices::forget(&tx, before)?;
        Ok(tx.commit()?)
    }

    /// What the person has to be told about their rules and policy, also of
    /// what changed while nothing ran.
    pub fn news(&mut self) -> Result<News> {
        let mut news = News::default();
        if let Ok(text) = self.rules_text()
            && let Ok(rules) = rules::named(&text)
            && self.is_new("rules", &digest(&text), rules.is_empty())?
        {
            news.rules = Some((digest(&text), rules));
        }
        if let Ok(policy) = self.policy()
            && self.is_new("policy", &digest(&policy), policy.is_empty())?
        {
            news.policy = Some(digest(&policy));
        }
        Ok(news)
    }

    /// The person read it.
    pub fn read_news(&mut self, rules: Option<&str>, policy: Option<&str>) -> Result<()> {
        for (what, mark) in [("rules", rules), ("policy", policy)] {
            if let Some(mark) = mark {
                self.note_seen(what, mark)?;
            }
        }
        Ok(())
    }

    /// What is wrong with the rules. Without a directory it does not look whether
    /// the names in them are known.
    pub fn flaws(&mut self, directory: Option<&dyn Directory>) -> Result<Flaws> {
        let found = match directory {
            Some(directory) => self.rules(directory),
            None => self.usable_text().and_then(|text| {
                let read = rules::parse(&text).map_err(Trouble::File);
                read.map(|_| Vec::new())
            }),
        };
        let mut flaws = Flaws::default();
        match found {
            Ok(rules) => {
                let lost = rules
                    .iter()
                    .enumerate()
                    .filter(|(_, one)| !one.lost.is_empty());
                flaws.lost = lost.map(|(at, _)| at).collect();
            }
            Err(Trouble::Away) => {}
            Err(Trouble::File(why)) => flaws.stops = Some(why),
            Err(Trouble::Failed(error)) => return Err(error),
        }
        Ok(flaws)
    }

    /// What was noted when the person was told that something waits for them.
    /// None when nobody told them since nothing did.
    pub fn waiting_told(&mut self) -> Result<Option<String>> {
        let sql = "SELECT mark FROM seen WHERE what='waiting'";
        let found = self.connection.query_row(sql, [], |row| row.get(0));
        Ok(found.optional()?)
    }

    pub fn note_waiting(&mut self, told: Option<&str>) -> Result<()> {
        if let Some(told) = told {
            return self.note_seen("waiting", told);
        }
        (self.connection).execute("DELETE FROM seen WHERE what='waiting'", [])?;
        Ok(())
    }

    /// The accounts the person has to sign in to again, as was known last.
    pub fn signed_out(&mut self) -> Result<BTreeSet<String>> {
        accounts_seen(&self.connection, "signed_out")
    }

    /// Those of them that would tell of what arrives there.
    pub fn silent(&mut self) -> Result<BTreeSet<String>> {
        accounts_seen(&self.connection, "silent")
    }

    /// Of one in doubt, what was known before stands.
    pub fn note_signed_out(&mut self, now: SignedOut) -> Result<()> {
        let tx = self.begin()?;
        for (what, ended) in [("signed_out", now.ended), ("silent", now.silent)] {
            let before = accounts_seen(&tx, what)?;
            let still = before.intersection(&now.in_doubt).cloned();
            let all: BTreeSet<String> = ended.into_iter().chain(still).collect();
            note_seen(&tx, what, &serde_json::to_string(&all)?)?;
        }
        Ok(tx.commit()?)
    }

    /// The person signed in to it again. Gate may not be able to tell for long.
    pub fn note_signed_in(&mut self, account: &str) -> Result<()> {
        let tx = self.begin()?;
        for what in ["signed_out", "silent"] {
            let mut still = accounts_seen(&tx, what)?;
            if still.remove(account) {
                note_seen(&tx, what, &serde_json::to_string(&still)?)?;
            }
        }
        Ok(tx.commit()?)
    }

    /// An empty file at the first look is no change.
    fn is_new(&mut self, what: &str, mark: &str, empty: bool) -> Result<bool> {
        let sql = "SELECT mark FROM seen WHERE what=?";
        let before: Option<String> = self
            .connection
            .query_row(sql, [what], |row| row.get(0))
            .optional()?;
        Ok(match before {
            Some(before) => before != mark,
            None => !empty,
        })
    }

    fn note_seen(&mut self, what: &str, mark: &str) -> Result<()> {
        note_seen(&self.connection, what, mark)
    }

    /// The sentences the person wrote for the model.
    pub fn policy(&mut self) -> Result<String> {
        self.carry_over()?;
        read(&self.policy).map_err(|_| Error::configuration("policy.md cannot be read"))
    }

    /// The rules now in force. An older copy could be looser than what the
    /// person just wrote, so the file is read each time.
    fn rules(&mut self, directory: &(impl Directory + ?Sized)) -> Result<Vec<Pinned>, Trouble> {
        let text = self.usable_text()?;
        let (rules, used, having) = self.pin(&text, directory)?;
        let tx = self.begin()?;
        if used != pins(&tx)? || having != had(&tx)? {
            tx.execute("DELETE FROM had", [])?;
            for ((connection, action), lost) in &having {
                let row = params![connection, action, lost];
                tx.execute("INSERT INTO had VALUES(?,?,?)", row)?;
            }
            tx.execute("DELETE FROM pins", [])?;
            for ((connection, name), id) in &used {
                tx.execute("INSERT INTO pins VALUES(?,?,?)", [connection, name, id])?;
            }
            tx.commit()?;
        }
        Ok(rules)
    }

    fn usable_text(&mut self) -> Result<String, Trouble> {
        self.carry_over().map_err(|error| match error {
            Error::Configuration(why) => Trouble::File(why),
            Error::Component { .. } => Trouble::File("another Gate still goes by them".into()),
            other => Trouble::Failed(other),
        })?;
        read(&self.rules).map_err(|_| Trouble::File("it cannot be read".into()))
    }

    /// Finds the service's identity for every name. One that was found before
    /// keeps meaning the same place, whatever that is called now. Tells too which
    /// accounts have or had the actions named.
    fn pin(
        &mut self,
        text: &str,
        directory: &(impl Directory + ?Sized),
    ) -> Result<(Vec<Pinned>, Pins, Had), Trouble> {
        let tx = self.begin()?;
        let (known, had) = (pins(&tx)?, had(&tx)?);
        drop(tx);
        let mut having = Had::new();
        let accounts = directory.accounts();
        let mut used = Pins::new();
        let ais = directory.ais();
        let mut found = Vec::new();
        let rules = rules::parse(text).map_err(Trouble::File)?;
        for (at, rule) in rules.into_iter().enumerate() {
            let wrong = |why: &str| Trouble::File(format!("rule {}: {why}", at + 1));
            // Of a `never` for it the person would believe that it holds.
            if rule.ai().is_some_and(|who| !ais.iter().any(|id| id == who)) {
                return Err(wrong("no AI that was let in has the id in `who`"));
            }
            let any = rule.account == "*";
            let named = accounts
                .iter()
                .filter(|one| any || one.name == rule.account);
            let (gone, meant): (Vec<&Account>, Vec<&Account>) = named.partition(|one| one.ended);
            let connection = |one: &Account| one.connection.clone();
            let gone: Vec<String> = gone.into_iter().map(connection).collect();
            let meant: Vec<String> = meant.into_iter().map(connection).collect();
            if meant.is_empty() && gone.is_empty() && !any {
                return Err(wrong("no account has this name"));
            }
            // The rule waits for the next account of this name.
            let waits = meant.is_empty() && !any;
            let mut lost = Vec::new();
            if rule.action != "*" {
                let has = |one: &String| directory.has_tool(one, &rule.action);
                let has: Vec<Option<bool>> = meant.iter().map(has).collect();
                let nowhere = has.iter().all(|has| *has == Some(false));
                for (connection, has) in meant.iter().zip(has) {
                    let key = (connection.clone(), rule.action.clone());
                    let is_lost = match (has, had.get(&key)) {
                        (Some(true), _) => false,
                        (Some(false), Some(_)) => true,
                        (None, Some(before)) => *before,
                        (Some(false), None) if nowhere => true,
                        // One that never had it is no part of what was meant.
                        (_, None) => continue,
                    };
                    having.insert(key, is_lost);
                    if is_lost {
                        lost.push(connection.clone());
                    }
                }
            }
            let mut targets = Vec::new();
            for name in &rule.to {
                let before = targets.len();
                for connection in &meant {
                    let key = (connection.clone(), name.clone());
                    let id = match known.get(&key) {
                        Some(id) => Some(id.clone()),
                        None => directory
                            .find(connection, name)
                            .map_err(|_| Trouble::Away)?
                            .filter(|id| !id.is_empty()),
                    };
                    if let Some(id) = id {
                        used.insert(key, id.clone());
                        targets.push(id);
                    }
                }
                // The service cannot be asked about these any more.
                for connection in gone.iter().filter(|_| waits || any) {
                    let key = (connection.clone(), name.clone());
                    if let Some(id) = known.get(&key) {
                        used.insert(key, id.clone());
                        targets.push(id.clone());
                    }
                }
                if targets.len() == before && waits {
                    // Without any target it would stand for every one.
                    targets.push(name.clone());
                }
                // Passing over a `never` in silence would leave the person
                // believing that it holds.
                if targets.len() == before {
                    return Err(wrong("the service knows no target of this name"));
                }
            }
            found.push(Pinned {
                rule,
                targets,
                lost,
            });
        }
        Ok((found, used, having))
    }
}

fn is_empty(rules: &str) -> bool {
    rules::parse(rules).is_ok_and(|rules| rules.is_empty())
}

type Pins = BTreeMap<(String, String), String>;

/// Connections and the actions of rules that hold for them, and whether the
/// action is gone there.
type Had = BTreeMap<(String, String), bool>;

fn note_seen(connection: &Connection, what: &str, mark: &str) -> Result<()> {
    let sql = "INSERT OR REPLACE INTO seen VALUES(?,?)";
    connection.execute(sql, [what, mark])?;
    Ok(())
}

fn accounts_seen(connection: &Connection, what: &str) -> Result<BTreeSet<String>> {
    let sql = "SELECT mark FROM seen WHERE what=?";
    let found = connection.query_row(sql, [what], |row| row.get(0));
    let mark: Option<String> = found.optional()?;
    Ok(mark.map_or_else(|| Ok(BTreeSet::new()), |mark| serde_json::from_str(&mark))?)
}

fn had(tx: &Transaction) -> Result<Had> {
    let mut statement = tx.prepare("SELECT connection,action,lost FROM had")?;
    let rows = statement.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn pins(tx: &Transaction) -> Result<Pins> {
    let mut statement = tx.prepare("SELECT connection,name,id FROM pins")?;
    let rows = statement.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

impl Said {
    fn place(&self) -> Place<'_> {
        Place {
            account: &self.account,
            connection: &self.connection,
            target: self.target.as_ref(),
        }
    }
}

impl Asked {
    /// What was shown before the person who agreed wrote the text anew.
    pub fn shown_before(&self) -> Option<&str> {
        let by_person = matches!(self.decided, Some(Decided::Person { yes: true, .. }));
        let (shows, _) = self.before.as_ref().filter(|_| by_person)?;
        shows.as_deref()
    }

    fn put(&mut self, state: State, why: Option<&str>, decided: Option<Decided>) {
        self.state = state;
        self.why = why.map(Into::into);
        self.decided = decided;
        self.doubt = None;
    }

    /// Puts the person's text in the place of the first. False where the text
    /// cannot be exchanged.
    fn reword(&mut self, text: &str) -> bool {
        let action = &mut self.action;
        let Some(pointer) = &action.wording else {
            return false;
        };
        let first = (action.shows.clone(), action.arguments.clone());
        let place = action.arguments.pointer_mut(pointer);
        let Some(place) = place.filter(|place| place.is_string()) else {
            return false;
        };
        if *place == text {
            return true;
        }
        *place = text.into();
        // Asked twice, it can be changed twice. What counts is the text it was
        // asked with.
        let (shows, arguments) = self.before.take().unwrap_or(first);
        if arguments == action.arguments {
            action.shows = shows;
        } else {
            // What shows more than the text stays as it is: the rest can stand
            // nowhere else.
            let was = arguments.pointer(pointer).and_then(Value::as_str);
            action.shows = match shows.as_deref() == was {
                true => Some(text.into()),
                false => shows.clone(),
            };
            self.before = Some((shows, arguments));
        }
        true
    }

    fn answer(&self) -> Answer {
        match self.state {
            State::Passed if self.forgotten => stop("forgotten"),
            State::Passed => match self.before {
                Some(_) => Answer::Rewrite {
                    arguments: self.action.arguments.clone(),
                },
                None => Answer::Pass,
            },
            State::Judging | State::Waiting | State::Approved => Answer::Waiting,
            State::Refused => stop(self.why.as_deref().unwrap_or("refused")),
            State::Expired => stop("expired"),
            State::Withdrawn => stop("withdrawn"),
        }
    }

    fn forget_texts(&mut self) {
        self.forgotten = true;
        self.before = None;
        self.action.arguments = Value::Null;
        self.action.shows = None;
        self.action.summary = None;
        self.action.reason = None;
        if let Some(Decided::Model { why }) = &mut self.decided {
            why.clear();
        }
    }
}

/// Counts an action for the work it belongs to, however many runs that has.
/// False when it did as many within the hour. One that is asked about again
/// was counted already.
fn spend(tx: &Transaction, action: &Action, reads: bool, now: Timestamp) -> Result<bool> {
    let hour_ago = (now - SignedDuration::from_hours(1)).as_millisecond();
    tx.execute("DELETE FROM spent WHERE at<=?", [hour_ago])?;
    let sql = "SELECT count(*), coalesce(sum(id=?3),0) FROM spent WHERE subject=?1 AND reads=?2";
    let most = match reads {
        true => READINGS_AN_HOUR,
        false => ACTIONS_AN_HOUR,
    };
    let values = params![action.subject, reads, action.id];
    let (spent, again): (i64, i64) =
        tx.query_row(sql, values, |row| Ok((row.get(0)?, row.get(1)?)))?;
    if again > 0 {
        return Ok(true);
    }
    if spent as usize >= most {
        return Ok(false);
    }
    tx.execute(
        "INSERT OR REPLACE INTO spent(id,subject,reads,at) VALUES(?,?,?,?)",
        params![action.id, action.subject, reads, now.as_millisecond()],
    )?;
    Ok(true)
}

/// Ends the round before, whatever was decided in it: its answer is about
/// another question. Returns the round in which decisions on the new one count.
fn supersede(tx: &Transaction, mut before: Asked, action: &Action) -> Result<u32> {
    let is_same =
        before.action.subject == action.subject && before.action.caller.is(&action.caller);
    if !is_same {
        return Err(another());
    }
    match before.state {
        // It is asked about again, so it did not happen in that round.
        State::Passed => before.failed = true,
        State::Judging | State::Waiting | State::Approved => {
            before.put(State::Withdrawn, None, None);
        }
        State::Refused | State::Expired | State::Withdrawn => {}
    }
    let since = before.updated;
    save(tx, &mut before, since)?;
    words::drop_subject(tx, &grounds(&action.id))?;
    Ok(before.round + 1)
}

fn is_trusted(tx: &Transaction, connection: &str) -> Result<bool> {
    let sql = "SELECT 1 FROM trusted WHERE connection=?";
    let found = tx.query_row(sql, [connection], |_| Ok(())).optional()?;
    Ok(found.is_some())
}

fn another() -> Error {
    Error::Malformed("the id names another action".into())
}

/// Decides on a question nobody asked before.
fn first(
    tx: &Transaction,
    rules: &[Pinned],
    action: &Action,
    (anew, work): (Anew, Option<Work>),
    limits: Limits,
    now: Timestamp,
) -> Result<Answer> {
    let latest = now + limits.patience;
    let mut asked = Asked {
        action: action.clone(),
        before: None,
        state: State::Judging,
        why: None,
        decided: None,
        doubt: None,
        policy: None,
        round: anew.round,
        created: now,
        updated: now,
        expires: action.until.map_or(latest, |until| until.min(latest)),
        lifted: false,
        failed: false,
        forgotten: false,
        agreed_to: anew.agreed_to,
    };
    let digest = action.digest();
    let subject = &action.subject;
    let by_ai = matches!(action.caller, Caller::Ai { .. });
    let asks = by_ai || action.class() > Class::Private;
    let rule = judge(tx, rules, action, now)?;
    let by_rule = |rule: &Rule| {
        Some(Decided::Rule {
            rule: rule.describe(),
        })
    };
    let granted = granted::says(tx, action, work, now)?;
    match (rule, refusal(tx, subject, &digest)?) {
        (Some(rule), _) if rule.decision == Decision::Never => {
            asked.put(State::Refused, Some("rule"), by_rule(&rule));
        }
        (_, Some(before)) => {
            let decided = Decided::EarlierAnswer {
                action: before.action.id,
            };
            asked.put(State::Refused, Some("refused_before"), Some(decided));
        }
        _ if now >= asked.expires => asked.put(State::Expired, None, None),
        // The question about it already stands.
        _ if is_open(tx, subject, &digest)? => return Ok(stop("already_waiting")),
        (Some(rule), None) if rule.decision == Decision::Ask => {
            asked.put(State::Waiting, Some("rule"), None);
        }
        // Only the person sees it, and they are not asked about it.
        (_, None) if action.may_have_happened && !asks => {
            return Ok(stop("may_have_happened"));
        }
        // Only the person can say whether it is there already.
        (_, None) if action.may_have_happened => {
            asked.put(State::Waiting, Some("may_have_happened"), None);
        }
        (Some(rule), None) => asked.put(State::Passed, None, by_rule(&rule)),
        (None, None) if !asks => asked.put(State::Passed, None, Some(Decided::Class)),
        (None, None) if granted == Says::Pass => {
            asked.put(State::Passed, None, Some(Decided::Task));
        }
        // The person agreed to something else, and no model speaks for them.
        (None, None) if anew.worse.is_some() => {
            asked.put(State::Waiting, anew.worse, None);
        }
        (None, None) if granted == Says::Beyond => {
            asked.put(State::Waiting, Some("beyond_consent"), None);
        }
        // The model compares with what was said to the secretary, and that is
        // no consent for another AI.
        (None, None) if by_ai => asked.put(State::Waiting, Some("another_ai"), None),
        (None, None) if action.is_unknown() => {
            asked.put(State::Waiting, Some("unknown"), None);
        }
        (None, None) => {}
    }
    if asked.state.is_undecided() {
        // One piece of work leaves room for the questions of others.
        let count = |subject: Option<&str>| undecided(tx, subject);
        if count(None)? >= limits.waiting || count(Some(subject))? >= limits.waiting.div_ceil(2) {
            return Ok(stop("too_many_waiting"));
        }
        let grounds = grounds(&action.id);
        for person in [true, false] {
            for said in words::of(tx, subject, person)? {
                words::add(tx, &grounds, &said, now)?;
            }
        }
    }
    save(tx, &mut asked, now)?;
    Ok(asked.answer())
}

/// Tells how an action stands that was asked about before. Between a yes and
/// the act the world can move, so what was agreed to is looked at once more.
fn again(
    tx: &Transaction,
    rules: &[Pinned],
    (policy, work): (Option<String>, Option<Work>),
    mut asked: Asked,
    action: &Action,
    now: Timestamp,
) -> Result<Answer> {
    if digest_of(tx, &asked)? != action.digest() || asked.action.subject != action.subject {
        return Err(another());
    }
    if overdue(&mut asked, now) {
        save(tx, &mut asked, now)?;
    }
    if asked.state != State::Approved {
        return Ok(asked.answer());
    }
    let grew = asked.is_outgrown_by(action);
    let by_person = matches!(asked.decided, Some(Decided::Person { .. }));
    let rule = judge(tx, rules, action, now)?;
    let before = asked.action.agreed();
    let mut worse = asked.worse(&before, action);
    if !grew && worse.is_some() {
        // What the person allows beforehand holds whatever the action does.
        let is_allowed = match &rule {
            Some(rule) => rule.decision == Decision::Allow,
            None => granted::says(tx, action, work, now)? == Says::Pass,
        };
        worse = worse.filter(|_| !is_allowed);
    }
    match rule {
        Some(rule) if rule.decision == Decision::Never => {
            let decided = Decided::Rule {
                rule: rule.describe(),
            };
            asked.put(State::Refused, Some("rule"), Some(decided));
        }
        // The rule wants the person, and only the model has agreed.
        Some(rule) if rule.decision == Decision::Ask && !by_person => {
            asked.put(State::Waiting, Some("rule"), None);
        }
        _ if grew || worse.is_some() => {
            asked.agreed_to = match worse {
                Some(_) => Some(before),
                None => asked.last_agreed(),
            };
            asked.look_at(action);
            asked.round += 1;
            asked.put(State::Waiting, worse.or(Some("it_changed")), None);
        }
        // The person wrote another one since, which can forbid it.
        _ if !by_person && asked.policy != policy => {
            asked.round += 1;
            asked.put(State::Judging, None, None);
        }
        _ => asked.state = State::Passed,
    }
    save(tx, &mut asked, now)?;
    Ok(asked.answer())
}

/// A round of an action, and what the person said to it before.
struct Anew {
    round: u32,
    agreed_to: Option<Agreed>,
    /// Why they are asked again, where it is worse than what they agreed to.
    worse: Option<&'static str>,
}

impl Asked {
    /// Whether it does more now than what was shown.
    fn is_outgrown_by(&self, action: &Action) -> bool {
        let shown = match &self.before {
            Some((shows, _)) => shows,
            None => &self.action.shows,
        };
        action.grew_since(&self.action.agreed()) || action.shows != *shown
    }

    /// How far it went when the person last agreed, which stands until they
    /// answer again. That a model or a rule let it pass since is no answer.
    /// Where they were asked since it got worse than what a model had let pass,
    /// it is what the model knew: no model takes that question back from them.
    fn last_agreed(&self) -> Option<Agreed> {
        match self.decided {
            Some(Decided::Person { yes: true, .. }) => Some(self.action.agreed()),
            Some(Decided::Person { yes: false, .. }) => None,
            _ => {
                let agreed_to = self.agreed_to.clone()?;
                Some(agreed_to.completed_by(&self.action))
            }
        }
    }

    /// Why it is asked about again, as a bare code, where it does more or can be
    /// undone less than when it was agreed to.
    fn worse(&self, agreed_to: &Agreed, action: &Action) -> Option<&'static str> {
        if action.grew_since(agreed_to) || action.turned_out_worse_since(agreed_to) {
            return Some("it_changed");
        }
        if !action.lost_undo_since(agreed_to.facts) {
            return None;
        }
        // Asked anew, it comes with the text the person wrote.
        let is_theirs = action.shows == self.action.shows;
        let says_else = !is_theirs && self.is_outgrown_by(action);
        Some(if says_else { "it_changed" } else { "undo_lost" })
    }

    /// Takes the action as it is now, and keeps the person's text.
    fn look_at(&mut self, action: &Action) {
        let mut now = action.clone();
        if let Some((shows, _)) = &mut self.before {
            shows.clone_from(&now.shows);
            if now.shows.is_some() && now.shows.as_deref() == now.text() {
                now.shows = self.action.text().map(str::to_owned);
            }
            now.arguments = self.action.arguments.take();
        }
        self.action = now;
    }
}

/// Moves on what waited too long. True when it did.
fn overdue(asked: &mut Asked, now: Timestamp) -> bool {
    let is_open = asked.state.is_undecided() || asked.state == State::Approved;
    if is_open && now >= asked.expires {
        asked.put(State::Expired, None, None);
        return true;
    }
    let unjudged = asked.state == State::Judging && now >= asked.updated + JUDGING;
    if unjudged {
        asked.put(State::Waiting, Some("not_judged"), None);
    }
    unjudged
}

fn day_of(now: Timestamp) -> Date {
    now.to_zoned_datetime(TimeZone::system()).date()
}

fn act(action: &Action) -> Act<'_> {
    Act {
        caller: &action.caller,
        account: &action.account,
        connection: &action.connection,
        tool: Some(&action.tool),
    }
}

/// The file with one more rule at its end. `named` is told beside its targets.
fn with_rule(text: &str, rule: &Rule, named: &str) -> String {
    let start = match text {
        "" => HEADING.to_owned(),
        text if text.ends_with('\n') => text.to_owned(),
        text => format!("{text}\n"),
    };
    format!("{start}\n{}", rule.written(named))
}

/// The strictest rule that matches the action now.
fn judge(
    tx: &Transaction,
    rules: &[Pinned],
    action: &Action,
    now: Timestamp,
) -> Result<Option<Rule>> {
    let used_up = |pinned: &Pinned| {
        let since = now - SignedDuration::from_hours(24);
        let by_rule = |one: &Asked| matches!(one.decided, Some(Decided::Rule { .. }));
        let used = allowed_since(tx, action, &pinned.targets, since, by_rule)?;
        Ok::<_, Error>(used >= pinned.rule.per_day.unwrap_or(0) as usize)
    };
    let found = rules::judge(rules, act(action), &action.targets, day_of(now), used_up)?;
    Ok(found.map(|pinned| pinned.rule.clone()))
}

/// Whether it goes by the word of a service the person trusts. What a rule asks
/// about waits for the person, which what is known to read cannot do.
fn passes_by_claim(
    tx: &Transaction,
    rules: &[Pinned],
    action: &Action,
    now: Timestamp,
) -> Result<bool> {
    if !action.is_claimed_to_read() || !is_trusted(tx, &action.connection)? {
        return Ok(false);
    }
    // Believing the service takes back no refusal, and its word does not make it
    // harmless to do a second time what may have been done.
    let is_refused = refusal(tx, &action.subject, &action.digest())?.is_some();
    if action.may_have_happened || is_refused {
        return Ok(false);
    }
    let rule = judge(tx, rules, action, now)?;
    Ok(rule.is_none_or(|rule| rule.decision == Decision::Allow))
}

/// How many actions like it passed for these targets since then, of those that
/// passed for this reason.
fn allowed_since(
    tx: &Transaction,
    action: &Action,
    targets: &[String],
    since: Timestamp,
    is_why: impl Fn(&Asked) -> bool,
) -> Result<usize> {
    let which = "connection=?1 AND passed>?2";
    let since = since.as_millisecond();
    let passed = select(tx, which, params![action.connection, since])?;
    let counts = |one: &&Asked| {
        let to = &one.action.targets;
        let is_there = match targets.is_empty() {
            // A rule for a target nobody knows.
            true => to.is_empty() || to.iter().any(|target| target.id.is_empty()),
            false => to.iter().any(|target| targets.contains(&target.id)),
        };
        !one.failed
            && one.action.caller.is(&action.caller)
            && one.action.tool == action.tool
            && is_there
            && is_why(one)
    };
    Ok(passed.iter().filter(counts).count())
}

/// Forgets what was said where a rule now forbids to read. It can have been
/// kept before the rule was written. Nothing goes for a rule whose action is
/// lost: that can have been another one, and what is gone does not come back.
fn forget_forbidden(
    tx: &Transaction,
    rules: &[Pinned],
    directory: &impl Directory,
    now: Timestamp,
) -> Result<()> {
    for said in words::all(tx)? {
        if keeps(rules, &said.place(), directory, now)? == Keeps::No {
            reconsider(tx, &words::remove(tx, &said.source)?)?;
        }
    }
    Ok(())
}

/// What the rules say to reading there, for the secretary.
fn keeps(
    rules: &[Pinned],
    place: &Place,
    directory: &impl Directory,
    now: Timestamp,
) -> Result<Keeps> {
    let Some(target) = place.target else {
        return Ok(Keeps::Yes);
    };
    let mut target = target.clone();
    // The names in the rules stand for places of the account connected now, so
    // of one it replaced nobody can tell which it was.
    let accounts = directory.accounts();
    target.unsure |= !accounts
        .iter()
        .any(|one| !one.ended && one.connection == place.connection);
    let tool = directory.reading(place.connection);
    let act = Act {
        caller: &Caller::Secretary,
        account: place.account,
        connection: place.connection,
        tool: tool.as_deref(),
    };
    let unused = |_: &Pinned| Ok::<_, Error>(false);
    let found = rules::judge(rules, act, &[target], day_of(now), unused)?;
    Ok(match found {
        Some(one) if one.rule.decision == Decision::Never => match one.is_lost(place.connection) {
            true => Keeps::NotKnown,
            false => Keeps::No,
        },
        _ => Keeps::Yes,
    })
}

/// Lets what the model has yet to judge rest on what was said since.
/// Returns the subjects it was added to.
fn join_grounds(
    tx: &Transaction,
    subjects: &BTreeSet<String>,
    said: &Said,
    now: Timestamp,
) -> Result<BTreeSet<String>> {
    let mut changed = BTreeSet::new();
    for asked in with_the_model(tx)? {
        if subjects.contains(&asked.action.subject) {
            let grounds = grounds(&asked.action.id);
            words::add(tx, &grounds, said, now)?;
            changed.insert(grounds);
        }
    }
    Ok(changed)
}

/// What the model has yet to judge, or let pass while nobody was told yet.
fn with_the_model(tx: &Transaction) -> Result<Vec<Asked>> {
    let mut found = in_state(tx, State::Judging)?;
    let approved = in_state(tx, State::Approved)?;
    let by_model = |one: &Asked| matches!(one.decided, Some(Decided::Model { .. }));
    found.extend(approved.into_iter().filter(by_model));
    Ok(found)
}

/// What the person said is no longer what it was. A verdict on an action that
/// rested on it is then one about something else, while the person knows what
/// they said.
fn reconsider(tx: &Transaction, subjects: &BTreeSet<String>) -> Result<()> {
    for mut asked in with_the_model(tx)? {
        if subjects.contains(&grounds(&asked.action.id)) {
            asked.put(State::Judging, None, None);
            asked.round += 1;
            let since = asked.updated;
            save(tx, &mut asked, since)?;
        }
    }
    Ok(())
}

/// The subject under which is kept what an action rests on.
fn grounds(id: &str) -> String {
    format!("action:{id}")
}

/// An action with what was said, for whoever decides on it.
fn show(tx: &Transaction, asked: &Asked) -> Result<Value> {
    let action = &asked.action;
    let grounds = grounds(&action.id);
    let words = words::of(tx, &grounds, true)?;
    let others = words::of(tx, &grounds, false)?;
    let answers = action.replies_in.as_ref() == Some(&action.subject);
    // What a run for a conversation was given was said in it, unless it was
    // passed on from another one.
    let is_here = |one: &Said| {
        let elsewhere = one.conversation.as_ref();
        answers && elsewhere.is_none_or(|one| *one == action.subject)
    };
    // Who typed last there is whom an answer replies to.
    let asker = answers.then(|| {
        let everybody = words.iter().chain(&others);
        let latest = everybody
            .filter(|one| one.by != Origin::Secretary && is_here(one))
            .max_by_key(|one| one.at);
        json!({
            "by": latest.map(|one| one.by),
            "user_name": latest.and_then(|one| one.name.as_deref()),
        })
    });
    let words = words.iter().map(
        |one| json!({ "at": one.at, "text": one.text, "to_secretary": one.named, "here": is_here(one) }),
    );
    let others = others.iter().map(|one| {
        json!({ "at": one.at, "text": one.text, "by": one.by, "user_name": one.name, "here": is_here(one) })
    });
    let mut shown = action.shown();
    shown["words"] = words.collect();
    shown["others"] = others.collect();
    shown["asker"] = json!(asker);
    shown["state"] = json!(asked.state);
    shown["changed"] = asked.before.is_some().into();
    shown["why"] = json!(asked.why);
    shown["undo_lost"] = (asked.agreed_to.as_ref())
        .is_some_and(|before| action.lost_undo_since(before.facts))
        .into();
    shown["doubt"] = json!(asked.doubt);
    shown["created"] = json!(asked.created);
    shown["round"] = asked.round.into();
    shown["expires"] = json!(asked.expires);
    shown["task"] = json!(action.grantable());
    Ok(shown)
}

fn save(tx: &Transaction, asked: &mut Asked, now: Timestamp) -> Result<()> {
    asked.updated = now;
    let passed = (asked.state == State::Passed).then_some(now.as_millisecond());
    // The first digest stays: it names what was asked, and not what the
    // person made of it.
    tx.execute(
        "INSERT INTO actions(id,round,subject,digest,connection,state,updated,passed,body)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id,round) DO UPDATE SET
           state=?6, updated=?7, passed=coalesce(passed,?8), body=?9",
        params![
            asked.action.id,
            asked.action.round,
            asked.action.subject,
            asked.action.digest(),
            asked.action.connection,
            asked.state.name(),
            now.as_millisecond(),
            passed,
            serde_json::to_string(asked)?,
        ],
    )?;
    Ok(())
}

fn select(tx: &Transaction, which: &str, values: impl rusqlite::Params) -> Result<Vec<Asked>> {
    let sql = format!("SELECT body FROM actions WHERE {which} ORDER BY rowid");
    let mut statement = tx.prepare(&sql)?;
    let rows = statement.query_map(values, |row| row.get::<_, String>(0))?;
    rows.map(|body| Ok(serde_json::from_str(&body?)?)).collect()
}

/// The latest round of an action.
fn find(tx: &Transaction, id: &str) -> Result<Option<Asked>> {
    let latest = "id=?1 AND round=(SELECT max(round) FROM actions WHERE id=?1)";
    Ok(select(tx, latest, [id])?.pop())
}

fn in_state(tx: &Transaction, state: State) -> Result<Vec<Asked>> {
    select(tx, "state=?", [state.name()])
}

fn digest_of(tx: &Transaction, asked: &Asked) -> Result<String> {
    let sql = "SELECT digest FROM actions WHERE id=? AND round=?";
    let named = params![asked.action.id, asked.action.round];
    Ok(tx.query_row(sql, named, |row| row.get(0))?)
}

/// The action in which the person refused the same, unless they took that
/// back.
fn refusal(tx: &Transaction, subject: &str, digest: &str) -> Result<Option<Asked>> {
    let which = "subject=?1 AND digest=?2 AND state='refused'";
    let refused = select(tx, which, [subject, digest])?;
    let by_person = |one: &Asked| matches!(one.decided, Some(Decided::Person { .. }));
    Ok(refused
        .into_iter()
        .rfind(|one| by_person(one) && !one.lifted))
}

fn is_open(tx: &Transaction, subject: &str, digest: &str) -> Result<bool> {
    let which = "subject=?1 AND digest=?2 AND state IN ('judging','waiting','approved')";
    Ok(!select(tx, which, [subject, digest])?.is_empty())
}

fn undecided(tx: &Transaction, subject: Option<&str>) -> Result<usize> {
    let sql = "SELECT count(*) FROM actions
               WHERE state IN ('judging','waiting') AND (?1 IS NULL OR subject=?1)";
    let count: i64 = tx.query_row(sql, [subject], |row| row.get(0))?;
    Ok(count as usize)
}

fn digest(text: &str) -> String {
    let bytes = Sha256::digest(text.as_bytes());
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The text of a file the person may not have written yet.
fn read(path: &Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        // A link that leads nowhere is no file the person never wrote.
        Err(error) if error.kind() == ErrorKind::NotFound && path.symlink_metadata().is_err() => {
            Ok(String::new())
        }
        text => text,
    }
}

/// Puts the text in the place of the file at once: half of the rules could
/// lack the one that forbids.
fn replace(path: &Path, text: &str) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    staged.write_all(text.as_bytes())?;
    staged.as_file().sync_all()?;
    staged.persist(path).map_err(|error| error.error)?;
    Ok(())
}
