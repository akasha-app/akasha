//! The rules by which something that waits becomes a turn of a clerk or of a
//! worker. Nothing here judges, starts or asks anything, and the time is an
//! argument.

use crate::alarm::{after, next_reading};
use crate::config::{self, Runs};
use crate::crew::{Errand, Stage};
use crate::inbox::{State, Waiting as Item};
use crate::records::Usage;
use jiff::Timestamp;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

/// The most items one turn reads. The rest waits for the next one.
const BATCH: usize = 50;

/// One task that is due.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Due {
    /// The occasion. It is another one each time the task comes up.
    pub id: String,
    pub task: i64,
    /// The task with its version.
    #[serde(rename = "ref")]
    pub reference: String,
    pub since: Timestamp,
    /// Holds since the task last moved.
    pub attempts: u32,
}

/// A clerk as the rules see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Clerk {
    /// The run it was started for, which names it.
    pub id: i64,
    /// It has a turn, or leaves, and takes nothing now.
    pub busy: bool,
    /// The flows whose next turn is its own.
    pub holds: Vec<String>,
}

/// What keeps the agent from working.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeptOut {
    /// Whether it needs a login. That a new one is there is noticed; whether
    /// anything else is over shows only when the agent is started.
    pub signed_out: bool,
    /// When it is tried again by itself.
    pub until: Timestamp,
}

/// Everything the rules look at.
#[derive(Clone, Debug)]
pub struct Situation {
    /// Items with a verdict, the oldest first.
    pub items: Vec<Item>,
    /// What is due, the longest due first.
    pub due: Vec<Due>,
    /// When the last run for each task ended.
    pub tasks_ended: HashMap<i64, Timestamp>,
    /// The clerks there are, those that waited longest first.
    pub clerks: Vec<Clerk>,
    /// How many clerks may have a turn at once.
    pub most_clerks: usize,
    /// The tasks a worker has.
    pub working_on: HashSet<i64>,
    /// How many runs started on this day, and when the next day begins.
    pub today: u32,
    /// How many may start on one day, if any number is set.
    pub per_day: Option<u32>,
    pub tomorrow: Timestamp,
    /// When the items that could wait are read.
    pub later: Time,
    pub zone: TimeZone,
    /// Nothing can start, since the agent is kept from working.
    pub kept_out: Option<KeptOut>,
    /// The reports that wait to be told in the flow their task came from.
    pub untold: Vec<Untold>,
    /// The task that dreams, which waits for quiet.
    pub dream: Option<i64>,
    /// Until when more than the person's share of a usage limit is spent, and
    /// only the person's words to the secretary are worth a turn.
    pub spent: Option<Timestamp>,
}

/// A task with a report that nobody told in the flow it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Untold {
    pub task: i64,
    /// The last report untold when it was seen, which is told up to.
    pub report: String,
    pub flow: String,
    /// Where in the flow it is told, as Gate names it.
    pub conversation: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It can wait for the time of the day the person set.
    Later,
    /// Another run is busy with the same.
    Running,
    /// As many tasks as allowed are being worked on.
    ParallelLimit,
    /// As many clerks as allowed have a turn.
    Clerks,
    DailyLimit,
    /// The last run moved nothing.
    RetryLater,
    SignedOut,
    /// Something else than a missing login keeps the agent from working.
    Unable,
    NoCrew,
    /// It waits until no flow with the person's words to the secretary waits.
    Quiet,
    /// More than the share of a usage limit the person set is spent.
    UsageShare,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errand: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
    /// How many items, unless it is a task.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub items: usize,
    pub why: Option<Why>,
    /// When this reason ends by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Who takes a turn: the clerk named, or a new one.
pub type Seat = Option<i64>;

#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub name: String,
    pub items: Vec<i64>,
    /// Whether the person said something in it to the secretary.
    pub person: bool,
    pub seat: Seat,
    /// What the turn follows on, which the clerk holds from then on.
    pub flows: Vec<String>,
    /// The last untold report of each task the clerk tells there.
    pub reports: Vec<String>,
}

/// Items that need no answer, read together.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub items: Vec<i64>,
    pub seat: Seat,
    pub flows: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// A turn for each of these.
    pub readings: Vec<Reading>,
    pub conversations: Vec<Conversation>,
    pub tasks: Vec<Due>,
    /// Ask the person about each of these instead.
    pub ask: Vec<Due>,
    /// Tell the person that these were tried in vain.
    pub give_up: Vec<i64>,
    pub waiting: Vec<Waiting>,
}

type Held = (Why, Option<Timestamp>);

/// The flow of what came of an action asked for in a task.
pub fn task_flow(task: i64) -> String {
    format!("task:{task}")
}

/// Which clerk takes which turn. One clerk holds a flow, and its next turn
/// waits for that clerk however busy it is: another one would lack what was
/// said before.
struct Seats<'a> {
    holders: HashMap<&'a str, i64>,
    busy: HashSet<i64>,
    /// Those that wait for a turn, the one that waited longest first.
    free: Vec<i64>,
    /// Those that hold a flow with something that waits for them.
    wanted: HashSet<i64>,
    /// How many more may have a turn.
    room: usize,
    /// The flows that got a turn in this plan.
    taken: HashSet<String>,
}

impl<'a> Seats<'a> {
    fn new(clerks: &'a [Clerk], most: usize, items: &[Item]) -> Self {
        let mut holders = HashMap::new();
        for clerk in clerks {
            for flow in &clerk.holds {
                holders.insert(flow.as_str(), clerk.id);
            }
        }
        let busy: HashSet<i64> = clerks.iter().filter(|c| c.busy).map(|c| c.id).collect();
        let free = clerks.iter().filter(|c| !c.busy).map(|c| c.id).collect();
        let wanted = items
            .iter()
            .filter_map(|item| holders.get(item.flow.as_str()));
        let wanted = wanted.copied().collect();
        Self {
            wanted,
            holders,
            room: most.saturating_sub(busy.len()),
            busy,
            free,
            taken: HashSet::new(),
        }
    }

    /// Whether a turn of the flow is under way or was just given out.
    fn is_busy_with(&self, flow: &str) -> bool {
        let holder = self.holders.get(flow);
        self.taken.contains(flow) || holder.is_some_and(|clerk| self.busy.contains(clerk))
    }

    /// The clerk that holds the flow, unless it has to be waited for.
    fn holder(&self, flow: &str) -> Result<Option<i64>, Why> {
        match self.is_busy_with(flow) {
            true => Err(Why::Running),
            false => Ok(self.holders.get(flow).copied()),
        }
    }

    fn take(&mut self, flows: &[String]) -> Result<Seat, Why> {
        let mut holder = None;
        for flow in flows {
            match (self.holder(flow)?, holder) {
                (Some(one), Some(other)) if one != other => return Err(Why::Running),
                (Some(one), _) => holder = Some(one),
                (None, _) => {}
            }
        }
        if self.room == 0 {
            return Err(Why::Clerks);
        }
        // One that a flow of its own waits for is left to that.
        let unwanted = self.free.iter().find(|clerk| !self.wanted.contains(clerk));
        let seat = holder.or_else(|| unwanted.or(self.free.first()).copied());
        if let Some(clerk) = seat {
            self.free.retain(|&free| free != clerk);
            self.busy.insert(clerk);
        }
        self.room -= 1;
        self.taken.extend(flows.iter().cloned());
        Ok(seat)
    }
}

/// Whether a clerk answers it in its conversation. What came of an action for
/// a task belongs to the task, whatever conversation Gate names.
fn is_said(item: &Item) -> bool {
    item.conversation.is_some() && !item.flow.starts_with("task:")
}

fn flows<'a>(items: impl IntoIterator<Item = &'a &'a Item>) -> Vec<String> {
    let mut flows: Vec<String> = items.into_iter().map(|item| item.flow.clone()).collect();
    flows.sort();
    flows.dedup();
    flows
}

/// A plan while it is made.
struct Turns<'a> {
    plan: Plan,
    /// How many runs may still start today.
    left: u32,
    seats: Seats<'a>,
    /// What waits for the next turn of its flow, by flow.
    kept: BTreeMap<&'a str, Vec<&'a Item>>,
}

impl Turns<'_> {
    /// The numbers of the items, with what was kept for one of the flows.
    fn along(&mut self, items: &[&Item], flows: &[String]) -> Vec<i64> {
        let kept = flows
            .iter()
            .filter_map(|flow| self.kept.remove(flow.as_str()));
        let kept: Vec<&Item> = kept.flatten().collect();
        items.iter().chain(&kept).map(|item| item.n).collect()
    }
}

impl Situation {
    pub fn plan(&self, limits: &Runs, now: Timestamp) -> Plan {
        let mut plan = Plan::default();

        // A worker learns what came of an action from its task, which a clerk
        // cannot change while the worker holds it.
        let mut working: BTreeMap<i64, usize> = BTreeMap::new();
        let mut waiting: Vec<&Item> = Vec::new();
        for item in &self.items {
            if item.state == State::Running {
                continue;
            }
            if let Some(&task) = self
                .working_on
                .iter()
                .find(|&&task| item.flow == task_flow(task))
            {
                *working.entry(task).or_default() += 1;
                continue;
            }
            match item.tried >= limits.attempts {
                true => plan.give_up.push(item.n),
                false => waiting.push(item),
            }
        }
        for (task, items) in working {
            plan.waiting.push(Waiting {
                task: Some(task),
                items,
                why: Some(Why::Running),
                ..Waiting::default()
            });
        }

        let mut rest = Vec::new();
        let mut kept = BTreeMap::new();
        let mut found = conversations(waiting, &mut rest, &mut kept);
        let mut turns = Turns {
            plan,
            left: self
                .per_day
                .map_or(u32::MAX, |limit| limit.saturating_sub(self.today)),
            seats: Seats::new(&self.clerks, self.most_clerks, &self.items),
            kept,
        };
        // The person's words to the secretary go first: they wait for the answer.
        found.sort_by_key(|(_, items)| {
            (!items.iter().any(|item| item.said_to_secretary), items[0].n)
        });
        for (name, items) in found {
            let person = items.iter().any(|item| item.said_to_secretary);
            let flows = flows(&items);
            let reason = self
                .held(&items, limits, now)
                .or_else(|| self.spent(now).filter(|_| !person))
                .or_else(|| (turns.left == 0 && !person).then_some(self.daily_limit()));
            let seat = match reason {
                Some(reason) => Err(reason),
                None => turns.seats.take(&flows).map_err(|why| (why, None)),
            };
            match seat {
                Ok(seat) => {
                    turns.left = turns.left.saturating_sub(1);
                    let items = turns.along(&items, &flows);
                    turns.plan.conversations.push(Conversation {
                        name: name.to_owned(),
                        items,
                        person,
                        seat,
                        flows,
                        reports: Vec::new(),
                    });
                }
                Err((why, until)) => turns.plan.waiting.push(Waiting {
                    conversation: Some(name.to_owned()),
                    items: items.len(),
                    why: Some(why),
                    until,
                    ..Waiting::default()
                }),
            }
        }

        self.plan_reports(now, &mut turns);
        self.plan_readings(&rest, limits, now, &mut turns);
        let Turns {
            mut plan,
            mut left,
            seats,
            ..
        } = turns;

        let mut free = limits.parallel.saturating_sub(self.working_on.len());
        for due in &self.due {
            // The list can be older than the hold of the run.
            if self.working_on.contains(&due.task) {
                continue;
            }
            if due.attempts >= limits.attempts {
                plan.ask.push(due.clone());
                continue;
            }
            let again = self.tasks_ended.get(&due.task).and_then(|&ended| {
                // What came up after the run is new and not a failure of it.
                let at = after(ended, limits.retry.saturating_mul(due.attempts.max(1)));
                (due.since <= ended && at > now).then_some(at)
            });
            let reason = if let Some(at) = again {
                Some((Why::RetryLater, Some(at)))
            } else if let Some(held) = self.kept_out(now).or_else(|| self.spent(now)) {
                Some(held)
            } else if self.dream == Some(due.task) && self.person_waits() {
                Some((Why::Quiet, None))
            } else if seats.is_busy_with(&task_flow(due.task)) {
                // A clerk writes into it what came of an action.
                Some((Why::Running, None))
            } else if free == 0 {
                Some((Why::ParallelLimit, None))
            } else if left == 0 {
                Some(self.daily_limit())
            } else {
                None
            };
            match reason {
                None => {
                    plan.tasks.push(due.clone());
                    free -= 1;
                    left -= 1;
                }
                Some((why, until)) => plan.waiting.push(Waiting {
                    task: Some(due.task),
                    why: Some(why),
                    until,
                    ..Waiting::default()
                }),
            }
        }
        plan
    }

    /// Items that need no answer. Those of a flow go to the clerk that holds
    /// it, and those of flows nobody holds to any one, together.
    fn plan_readings<'a>(
        &self,
        items: &[&'a Item],
        limits: &Runs,
        now: Timestamp,
        turns: &mut Turns<'a>,
    ) {
        let mut ready = Vec::new();
        let mut urgent = false;
        let mut retry: Option<Timestamp> = None;
        let mut oldest: Option<Timestamp> = None;
        for &item in items {
            let again = after(item.since, limits.retry.saturating_mul(item.tried));
            if item.tried > 0 && again > now {
                retry = Some(retry.map_or(again, |at| at.min(again)));
                continue;
            }
            match item.state {
                State::Now => urgent = true,
                _ => oldest = Some(oldest.map_or(item.since, |at| at.min(item.since))),
            }
            ready.push(item);
        }
        let pausing = items.len() - ready.len();
        if pausing > 0 {
            turns.plan.waiting.push(Waiting {
                items: pausing,
                why: Some(Why::RetryLater),
                until: retry,
                ..Waiting::default()
            });
        }
        if ready.is_empty() {
            return;
        }
        let at = oldest.map(|oldest| next_reading(oldest, self.later, &self.zone));
        let reason = if !urgent && at.is_some_and(|at| at > now) {
            Some((Why::Later, at))
        } else {
            self.kept_out(now).or_else(|| self.spent(now))
        };
        if let Some((why, until)) = reason {
            turns.plan.waiting.push(Waiting {
                items: ready.len(),
                why: Some(why),
                until,
                ..Waiting::default()
            });
            return;
        }
        let mut by_holder: BTreeMap<Option<i64>, Vec<&Item>> = BTreeMap::new();
        let mut running = 0;
        for item in ready {
            match turns.seats.holder(&item.flow) {
                Ok(holder) => by_holder.entry(holder).or_default().push(item),
                Err(_) => running += 1,
            }
        }
        if running > 0 {
            turns.plan.waiting.push(Waiting {
                items: running,
                why: Some(Why::Running),
                ..Waiting::default()
            });
        }
        // Those that hold their flows first, so that the rest goes elsewhere.
        let (unheld, held): (Vec<_>, Vec<_>) = by_holder
            .into_iter()
            .partition(|(holder, _)| holder.is_none());
        for (_, mut items) in held.into_iter().chain(unheld) {
            items.truncate(BATCH);
            let flows = flows(&items);
            let seat = match turns.left {
                0 => Err(self.daily_limit()),
                _ => turns.seats.take(&flows).map_err(|why| (why, None)),
            };
            match seat {
                Ok(seat) => {
                    turns.left -= 1;
                    let items = turns.along(&items, &flows);
                    turns.plan.readings.push(Reading { items, seat, flows });
                }
                Err((why, until)) => turns.plan.waiting.push(Waiting {
                    items: items.len(),
                    why: Some(why),
                    until,
                    ..Waiting::default()
                }),
            }
        }
    }

    /// A clerk's turn in each flow whose tasks have reports nobody told
    /// there, or the next turn of that flow where it has one already.
    fn plan_reports(&self, now: Timestamp, turns: &mut Turns<'_>) {
        let mut by_flow: BTreeMap<&str, Vec<&Untold>> = BTreeMap::new();
        for one in &self.untold {
            by_flow.entry(one.flow.as_str()).or_default().push(one);
        }
        for (flow, untold) in by_flow {
            let reports: Vec<String> = untold.iter().map(|one| one.report.clone()).collect();
            let planned = turns.plan.conversations.iter_mut();
            if let Some(talk) = planned
                .into_iter()
                .find(|talk| talk.flows.iter().any(|f| f == flow))
            {
                talk.reports.extend(reports);
                continue;
            }
            let flows = vec![flow.to_owned()];
            let reason = self
                .kept_out(now)
                .or_else(|| self.spent(now))
                .or_else(|| (turns.left == 0).then_some(self.daily_limit()));
            let seat = match reason {
                Some(reason) => Err(reason),
                None => turns.seats.take(&flows).map_err(|why| (why, None)),
            };
            let name = untold[0].conversation.clone();
            match seat {
                Ok(seat) => {
                    turns.left = turns.left.saturating_sub(1);
                    let items = turns.along(&[], &flows);
                    turns.plan.conversations.push(Conversation {
                        name,
                        items,
                        person: false,
                        seat,
                        flows,
                        reports,
                    });
                }
                Err((why, until)) => turns.plan.waiting.push(Waiting {
                    task: Some(untold[0].task),
                    conversation: Some(name),
                    why: Some(why),
                    until,
                    ..Waiting::default()
                }),
            }
        }
    }

    /// Whether the person's words to the secretary wait for an answer, or get
    /// one now.
    fn person_waits(&self) -> bool {
        self.items.iter().any(|item| item.said_to_secretary)
    }

    fn spent(&self, now: Timestamp) -> Option<Held> {
        let until = self.spent.filter(|&until| until > now)?;
        Some((Why::UsageShare, Some(until)))
    }

    /// What keeps a conversation waiting. Something new in it is worth
    /// another try at once.
    fn held(&self, items: &[&Item], limits: &Runs, now: Timestamp) -> Option<Held> {
        // The person may write because they paid, and a start that fails at once
        // costs nothing.
        let may_be_over = self.kept_out.is_some_and(|out| !out.signed_out)
            && items
                .iter()
                .any(|item| item.said_to_secretary && item.is_new);
        if let Some(held) = self.kept_out(now).filter(|_| !may_be_over) {
            return Some(held);
        }
        let items = items.iter().filter(|item| item.state != State::Kept);
        let again = items
            .clone()
            .map(|item| after(item.since, limits.retry.saturating_mul(item.tried)));
        let new = items.clone().any(|item| item.tried == 0);
        let at = again.max().filter(|_| !new)?;
        (at > now).then_some((Why::RetryLater, Some(at)))
    }

    fn kept_out(&self, now: Timestamp) -> Option<Held> {
        let out = self.kept_out.filter(|out| out.until > now)?;
        let why = match out.signed_out {
            true => Why::SignedOut,
            false => Why::Unable,
        };
        Some((why, Some(out.until)))
    }

    fn daily_limit(&self) -> Held {
        (Why::DailyLimit, Some(self.tomorrow))
    }
}

/// How long a window that does not say when it turns counts as spent after
/// the reading. A later turn of the person's reads it again.
const UNTIL_READ_AGAIN: Duration = Duration::from_secs(3600);

/// Until when more than `share` of a window of the usage limits is spent,
/// by the latest reading, or none when every window has room or turned.
pub fn spent_until(usage: Option<&Usage>, share: f64, now: Timestamp) -> Option<Timestamp> {
    let usage = usage?;
    let spent = usage
        .limits
        .iter()
        .filter(|limit| limit.percent > share * 100.0);
    let until = spent.map(|limit| {
        limit
            .resets
            .unwrap_or_else(|| after(usage.at, UNTIL_READ_AGAIN))
    });
    until.max().filter(|&until| until > now)
}

/// Which errands start now, the oldest first, and why the others wait.
/// `spent` is until when the crew's usage limits are spent past the share.
pub fn plan_errands(
    open: &[Errand],
    limits: Option<&config::Crew>,
    today: u32,
    tomorrow: Timestamp,
    spent: Option<Timestamp>,
) -> (Vec<i64>, Vec<Waiting>) {
    let running = open.iter().filter(|one| one.state == Stage::Running);
    // Two at a time in one conversation would each miss what the other did.
    let mut talks: Vec<i64> = running.map(|one| one.talk).collect();
    let running = talks.len();
    let is_open = |id: i64| open.iter().any(|one| one.id == id);
    let (mut start, mut waiting) = (Vec::new(), Vec::new());
    for errand in open.iter().filter(|one| one.state != Stage::Running) {
        let mut until = None;
        let why = match limits {
            None => Why::NoCrew,
            Some(_) if errand.wish.continues.is_some_and(is_open) => Why::Running,
            Some(_) if talks.contains(&errand.talk) => Why::Running,
            Some(limits) if running + start.len() >= limits.parallel => Why::ParallelLimit,
            Some(_) if spent.is_some() => {
                until = spent;
                Why::UsageShare
            }
            Some(limits)
                if limits
                    .per_day
                    .is_some_and(|limit| today as usize + start.len() >= limit as usize) =>
            {
                until = Some(tomorrow);
                Why::DailyLimit
            }
            Some(_) => {
                start.push(errand.id);
                talks.push(errand.talk);
                continue;
            }
        };
        waiting.push(Waiting {
            errand: Some(errand.id),
            why: Some(why),
            until,
            ..Waiting::default()
        });
    }
    (start, waiting)
}

/// The conversations with something that cannot wait, the oldest first. What
/// else waits in one of them comes along, and the remaining items are put
/// into `rest`, except those kept for the next turn of their flow, which go
/// into `kept` when nothing in their conversation cannot wait.
fn conversations<'a>(
    items: Vec<&'a Item>,
    rest: &mut Vec<&'a Item>,
    kept: &mut BTreeMap<&'a str, Vec<&'a Item>>,
) -> Vec<(&'a str, Vec<&'a Item>)> {
    let mut by_name: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for item in items {
        match &item.conversation {
            Some(name) if is_said(item) => by_name.entry(name).or_default().push(item),
            _ if item.state == State::Kept => {}
            _ => rest.push(item),
        }
    }
    let mut found = Vec::new();
    for (name, items) in by_name {
        match items.iter().any(|item| item.state == State::Now) {
            true => found.push((name, items)),
            false => {
                let (waits, others): (Vec<&Item>, Vec<&Item>) = items
                    .into_iter()
                    .partition(|item| item.state == State::Kept);
                rest.extend(others);
                for item in waits {
                    kept.entry(item.flow.as_str()).or_default().push(item);
                }
            }
        }
    }
    rest.sort_by_key(|item| item.n);
    found.sort_by_key(|(_, items)| items[0].n);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::Limit;

    fn at(time: &str) -> Timestamp {
        format!("2026-12-21T{time}Z").parse().unwrap()
    }

    /// Items are tried three times with pauses of five minutes.
    fn limits() -> Runs {
        Runs::default()
    }

    fn situation(items: Vec<Item>) -> Situation {
        Situation {
            items,
            due: Vec::new(),
            tasks_ended: HashMap::new(),
            clerks: Vec::new(),
            most_clerks: 5,
            working_on: HashSet::new(),
            today: 0,
            per_day: Some(10),
            tomorrow: "2026-12-22T00:00:00Z".parse().unwrap(),
            later: Time::constant(8, 0, 0, 0),
            zone: TimeZone::UTC,
            kept_out: None,
            untold: Vec::new(),
            dream: None,
            spent: None,
        }
    }

    fn item(n: i64, state: State, since: &str) -> Item {
        Item {
            n,
            source: "notes".into(),
            conversation: None,
            flow: format!("notes:{n}.md"),
            said_to_secretary: false,
            state,
            tried: 0,
            is_new: true,
            since: at(since),
        }
    }

    /// A message in the conversation `name`, by the person to the secretary
    /// when `to_secretary` is true.
    fn message(n: i64, state: State, name: &str, to_secretary: bool) -> Item {
        Item {
            conversation: Some(name.into()),
            flow: name.into(),
            said_to_secretary: to_secretary,
            ..item(n, state, "09:00:00")
        }
    }

    /// A message outside a thread, whose flow is the conversation `flow`.
    fn outside(n: i64, flow: &str) -> Item {
        Item {
            flow: flow.into(),
            ..message(n, State::Now, &format!("{flow}/{n}.5"), true)
        }
    }

    fn clerk(id: i64, busy: bool, holds: &[&str]) -> Clerk {
        let holds = holds.iter().map(|flow| flow.to_string()).collect();
        Clerk { id, busy, holds }
    }

    fn due(task: i64, attempts: u32, since: &str) -> Due {
        Due {
            id: format!("{task}.1"),
            task,
            reference: format!("{task}@1"),
            since: at(since),
            attempts,
        }
    }

    fn why(plan: &Plan) -> Vec<(Why, Option<Timestamp>)> {
        let reasons = plan.waiting.iter();
        reasons.map(|w| (w.why.unwrap(), w.until)).collect()
    }

    /// The items each reading has, with who reads them.
    fn readings(plan: &Plan) -> Vec<(Seat, Vec<i64>)> {
        let readings = plan.readings.iter();
        readings.map(|one| (one.seat, one.items.clone())).collect()
    }

    fn seats(plan: &Plan) -> Vec<(&str, Seat)> {
        let talks = plan.conversations.iter();
        talks.map(|talk| (talk.name.as_str(), talk.seat)).collect()
    }

    #[test]
    fn nothing_that_waits_starts_nothing() {
        let plan = situation(Vec::new()).plan(&limits(), at("09:00:00"));
        assert_eq!(plan, Plan::default());
    }

    #[test]
    fn what_can_wait_is_read_at_the_next_set_time() {
        let items = vec![
            item(1, State::Later, "07:00:00"),
            item(2, State::Later, "08:30:00"),
        ];
        let situation = situation(items);
        let plan = situation.plan(&limits(), at("07:59:00"));
        assert_eq!(why(&plan), [(Why::Later, Some(at("08:00:00")))]);
        let plan = situation.plan(&limits(), at("08:40:00"));
        assert_eq!(readings(&plan), [(None, vec![1, 2])]);
        assert_eq!(plan.readings[0].flows, ["notes:1.md", "notes:2.md"]);
    }

    #[test]
    fn what_arrived_after_the_set_time_waits_until_the_next_day() {
        let situation = situation(vec![item(1, State::Later, "08:30:00")]);
        let plan = situation.plan(&limits(), at("09:00:00"));
        let tomorrow: Timestamp = "2026-12-22T08:00:00Z".parse().unwrap();
        assert_eq!(why(&plan), [(Why::Later, Some(tomorrow))]);
    }

    #[test]
    fn something_that_cannot_wait_takes_the_rest_along() {
        let items = vec![
            item(1, State::Later, "08:30:00"),
            item(2, State::Now, "09:00:00"),
        ];
        let plan = situation(items).plan(&limits(), at("09:00:00"));
        assert_eq!(readings(&plan), [(None, vec![1, 2])]);
        assert!(plan.waiting.is_empty());
    }

    #[test]
    fn what_arrives_goes_to_a_clerk_that_waits_before_a_new_one_is_started() {
        let mut situation = situation(vec![item(1, State::Now, "09:00:00")]);
        situation.clerks = vec![clerk(7, true, &[]), clerk(8, false, &["notes:9.md"])];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(readings(&plan), [(Some(8), vec![1])]);
        situation.clerks[1].busy = true;
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(readings(&plan), [(None, vec![1])], "a new one");
    }

    #[test]
    fn the_items_of_a_flow_wait_for_the_clerk_that_holds_it_however_busy() {
        let items = vec![
            item(1, State::Now, "09:00:00"),
            item(2, State::Now, "09:00:00"),
            item(3, State::Now, "09:00:00"),
        ];
        let mut situation = situation(items);
        situation.clerks = vec![
            clerk(7, true, &["notes:1.md"]),
            clerk(8, false, &["notes:2.md"]),
            clerk(9, false, &[]),
        ];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(readings(&plan), [(Some(8), vec![2]), (Some(9), vec![3])]);
        assert_eq!(why(&plan), [(Why::Running, None)]);
        assert_eq!(plan.waiting[0].items, 1);
    }

    #[test]
    fn no_more_clerks_than_allowed_have_a_turn_at_once() {
        let items = vec![
            message(1, State::Now, "a", true),
            message(2, State::Now, "b", true),
            item(3, State::Now, "09:00:00"),
        ];
        let mut situation = situation(items);
        situation.most_clerks = 2;
        situation.clerks = vec![clerk(7, true, &[])];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(seats(&plan), [("a", None)]);
        assert!(plan.readings.is_empty());
        assert_eq!(why(&plan), [(Why::Clerks, None); 2]);
    }

    #[test]
    fn the_persons_words_go_first() {
        let items = vec![
            message(1, State::Now, "a", false),
            message(2, State::Now, "b", true),
        ];
        let mut situation = situation(items);
        situation.most_clerks = 1;
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(seats(&plan), [("b", None)]);
        assert_eq!(plan.waiting[0].conversation.as_deref(), Some("a"));
    }

    #[test]
    fn conversations_of_one_flow_take_their_turns_one_after_the_other() {
        let mut situation = situation(vec![outside(1, "s/D1"), outside(2, "s/D1")]);
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(seats(&plan), [("s/D1/1.5", None)]);
        assert_eq!(plan.conversations[0].flows, ["s/D1"]);
        assert_eq!(why(&plan), [(Why::Running, None)]);
        situation.items.remove(0);
        situation.clerks = vec![clerk(7, false, &[]), clerk(8, false, &["s/D1"])];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(seats(&plan), [("s/D1/2.5", Some(8))], "it holds the flow");
        situation.clerks[1].busy = true;
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert!(plan.conversations.is_empty(), "it is not given to 7");
        assert_eq!(why(&plan), [(Why::Running, None)]);
    }

    #[test]
    fn each_conversation_has_its_own_turn() {
        let items = vec![
            message(1, State::Now, "a", true),
            message(2, State::Later, "b", false),
            message(3, State::Later, "a", false),
            message(4, State::Now, "c", false),
            message(5, State::Now, "d", false),
        ];
        let mut situation = situation(items);
        situation.clerks = vec![clerk(7, true, &["d", "notes:9.md"])];
        let plan = situation.plan(&limits(), at("09:00:00"));
        let a = Conversation {
            name: "a".into(),
            items: vec![1, 3],
            person: true,
            seat: None,
            flows: vec!["a".into()],
            reports: Vec::new(),
        };
        let c = Conversation {
            name: "c".into(),
            items: vec![4],
            person: false,
            seat: None,
            flows: vec!["c".into()],
            reports: Vec::new(),
        };
        assert_eq!(plan.conversations, [a, c]);
        let waiting: Vec<_> = plan
            .waiting
            .iter()
            .map(|w| w.conversation.as_deref())
            .collect();
        assert_eq!(waiting, [Some("d"), None], "b waits with the other items");
    }

    #[test]
    fn what_is_kept_goes_only_with_a_turn_of_its_flow() {
        let kept = |n, name| message(n, State::Kept, name, false);
        let lone = Item {
            conversation: None,
            ..kept(3, "c")
        };
        let items = vec![kept(1, "a"), kept(2, "b"), lone];
        let alone = situation(items.clone()).plan(&limits(), at("23:00:00"));
        assert_eq!(alone, Plan::default(), "nothing starts and nothing waits");
        let mut items = items;
        items.push(message(4, State::Now, "a", true));
        items.push(message(5, State::Later, "b", false));
        let plan = situation(items).plan(&limits(), at("23:00:00"));
        assert_eq!(plan.conversations.len(), 1);
        assert_eq!(plan.conversations[0].items, [1, 4]);
        assert_eq!(
            why(&plan),
            [(Why::Later, Some("2026-12-22T08:00:00Z".parse().unwrap()))]
        );
        assert_eq!(
            plan.waiting[0].items, 1,
            "the reading of the day has 5 alone"
        );
    }

    #[test]
    fn what_is_kept_goes_with_a_turn_of_another_conversation_of_its_flow() {
        let earlier = Item {
            state: State::Kept,
            ..outside(1, "s/D1")
        };
        let plan = situation(vec![earlier, outside(2, "s/D1")]).plan(&limits(), at("09:00:00"));
        assert_eq!(seats(&plan), [("s/D1/2.5", None)]);
        assert_eq!(plan.conversations[0].items, [2, 1]);
        assert!(plan.waiting.is_empty());
    }

    #[test]
    fn what_is_kept_does_not_end_the_pause_of_its_conversation() {
        let failed = Item {
            tried: 1,
            ..message(1, State::Now, "a", true)
        };
        let items = vec![failed, message(2, State::Kept, "a", false)];
        let plan = situation(items).plan(&limits(), at("09:01:00"));
        assert!(plan.conversations.is_empty());
        assert_eq!(why(&plan), [(Why::RetryLater, Some(at("09:05:00")))]);
    }

    #[test]
    fn the_persons_words_do_not_count_against_the_day() {
        let mut situation = situation(vec![
            message(1, State::Now, "a", true),
            message(2, State::Now, "b", false),
            item(3, State::Now, "09:00:00"),
        ]);
        situation.today = 10;
        situation.due = vec![due(7, 0, "09:00:00")];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(plan.conversations.len(), 1);
        assert_eq!(plan.conversations[0].name, "a");
        assert!(plan.readings.is_empty() && plan.tasks.is_empty());
        assert_eq!(why(&plan), [(Why::DailyLimit, Some(situation.tomorrow)); 3]);
    }

    #[test]
    fn a_pause_grows_with_each_try_and_ends_with_the_person() {
        let tried = |tried| Item {
            tried,
            ..item(1, State::Now, "09:00:00")
        };
        let plan = |tries| situation(vec![tried(tries)]).plan(&limits(), at("09:01:00"));
        assert_eq!(readings(&plan(0)), [(None, vec![1])]);
        assert_eq!(why(&plan(1)), [(Why::RetryLater, Some(at("09:05:00")))]);
        assert_eq!(why(&plan(2)), [(Why::RetryLater, Some(at("09:10:00")))]);
        assert_eq!(plan(3).give_up, [1]);
        assert!(plan(3).waiting.is_empty());
    }

    #[test]
    fn a_failed_item_does_not_hold_up_a_new_one() {
        let failed = Item {
            tried: 1,
            ..item(1, State::Now, "09:00:00")
        };
        let plan = situation(vec![failed, item(2, State::Now, "09:01:00")])
            .plan(&limits(), at("09:01:00"));
        assert_eq!(readings(&plan), [(None, vec![2])]);
        assert_eq!(why(&plan), [(Why::RetryLater, Some(at("09:05:00")))]);
    }

    #[test]
    fn a_new_message_ends_the_pause_of_its_conversation() {
        let failed = Item {
            tried: 1,
            ..message(1, State::Now, "a", true)
        };
        let now = at("09:01:00");
        assert!(
            situation(vec![failed.clone()])
                .plan(&limits(), now)
                .conversations
                .is_empty()
        );
        let both = vec![failed, message(2, State::Now, "a", true)];
        assert_eq!(
            situation(both).plan(&limits(), now).conversations[0].items,
            [1, 2]
        );
    }

    #[test]
    fn what_came_of_an_action_for_a_task_is_read_by_a_clerk_while_no_worker_has_it() {
        let outcome = Item {
            flow: task_flow(7),
            ..message(1, State::Now, "s/D1/1.5", false)
        };
        let mut situation = situation(vec![outcome]);
        situation.due = vec![due(7, 0, "09:00:00")];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert!(plan.conversations.is_empty(), "it answers nobody");
        assert_eq!(readings(&plan), [(None, vec![1])]);
        assert!(
            plan.tasks.is_empty(),
            "the worker waits for what the clerk writes"
        );
        assert_eq!(why(&plan), [(Why::Running, None)]);
        situation.due.clear();
        situation.working_on.insert(7);
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert!(plan.readings.is_empty());
        assert_eq!(plan.waiting[0].task, Some(7));
        assert_eq!(why(&plan), [(Why::Running, None)]);
    }

    #[test]
    fn tasks_run_beside_each_other_up_to_a_number_apart_from_clerks() {
        let mut situation = situation(vec![item(9, State::Now, "09:00:00")]);
        situation.due = (1..=4).map(|task| due(task, 0, "08:00:00")).collect();
        situation.working_on.insert(1);
        situation.most_clerks = 1;
        let plan = situation.plan(&limits(), at("09:00:00"));
        let started: Vec<i64> = plan.tasks.iter().map(|due| due.task).collect();
        assert_eq!(started, [2]);
        assert_eq!(plan.readings.len(), 1);
        assert_eq!(why(&plan), [(Why::ParallelLimit, None); 2]);
    }

    #[test]
    fn a_task_that_does_not_move_is_paused_and_then_asked_about() {
        let mut situation = situation(Vec::new());
        situation.due = vec![due(1, 2, "08:00:00")];
        situation.tasks_ended.insert(1, at("09:00:00"));
        let plan = situation.plan(&limits(), at("09:01:00"));
        assert_eq!(why(&plan), [(Why::RetryLater, Some(at("09:10:00")))]);
        situation.due = vec![due(1, 1, "09:00:30")];
        assert_eq!(
            situation.plan(&limits(), at("09:01:00")).tasks.len(),
            1,
            "it came up anew"
        );
        situation.due = vec![due(1, 3, "08:00:00")];
        assert_eq!(situation.plan(&limits(), at("09:01:00")).ask.len(), 1);
    }

    fn errand(id: i64, state: Stage, continues: Option<i64>) -> Errand {
        Errand {
            id,
            wish: crate::crew::Wish {
                task: 1,
                folder: "~".into(),
                text: "x".into(),
                about: None,
                continues,
            },
            state,
            author: 1,
            others: false,
            created: at("08:00:00"),
            run: None,
            outcome: None,
            error: None,
            talk: continues.unwrap_or(id),
            stopped: false,
            updated: at("08:00:00"),
        }
    }

    #[test]
    fn errands_start_up_to_their_own_limits() {
        let crew = |parallel, per_day| -> config::Crew {
            let text = format!(r#"{{"kind":"codex","parallel":{parallel},"per_day":{per_day}}}"#);
            serde_json::from_str(&text).unwrap()
        };
        let open = [
            errand(1, Stage::Running, None),
            errand(3, Stage::Waiting, Some(1)),
            errand(4, Stage::Waiting, None),
            errand(5, Stage::Waiting, Some(99)),
            errand(6, Stage::Waiting, None),
            errand(7, Stage::Waiting, Some(99)),
        ];
        let tomorrow = at("23:59:59");
        let plan = |crew: Option<config::Crew>, today| {
            let (start, waiting) = plan_errands(&open, crew.as_ref(), today, tomorrow, None);
            let why: Vec<_> = waiting
                .iter()
                .map(|one| (one.errand.unwrap(), one.why.unwrap()))
                .collect();
            (start, why)
        };
        let (start, why) = plan(Some(crew(3, 20)), 1);
        assert_eq!(start, [4, 5]);
        assert_eq!(
            why,
            [
                (3, Why::Running),
                (6, Why::ParallelLimit),
                (7, Why::Running),
            ]
        );
        let (start, why) = plan(Some(crew(9, 2)), 1);
        assert_eq!(start, [4]);
        assert_eq!(why[1..], [5, 6, 7].map(|id| (id, Why::DailyLimit)));
        let unset: config::Crew = serde_json::from_str(r#"{"kind":"codex","parallel":9}"#).unwrap();
        let (start, _) = plan(Some(unset), 1_000);
        assert_eq!(start, [4, 5, 6], "no number holds them unless one is set");
        let spent = at("15:00:00");
        let (start, waiting) = plan_errands(&open, Some(&crew(9, 20)), 1, tomorrow, Some(spent));
        assert!(start.is_empty(), "past the share none starts");
        let held: Vec<_> = waiting
            .iter()
            .filter(|one| one.why == Some(Why::UsageShare))
            .map(|one| (one.errand.unwrap(), one.until))
            .collect();
        assert_eq!(held, [4, 5, 6, 7].map(|id| (id, Some(spent))));
        let (start, why) = plan(None, 0);
        assert!(start.is_empty());
        assert_eq!(why, [3, 4, 5, 6, 7].map(|id| (id, Why::NoCrew)));
    }

    #[test]
    fn new_words_of_the_person_try_an_agent_again_that_cannot_work() {
        let message = |n, name: &str, person, is_new| Item {
            is_new,
            ..message(n, State::Now, name, person)
        };
        let mut situation = situation(vec![
            message(1, "a", true, false),
            message(2, "b", true, true),
            message(3, "c", false, true),
        ]);
        situation.due = vec![due(1, 0, "08:00:00")];
        let until = at("09:30:00");
        let out = |signed_out| Some(KeptOut { signed_out, until });
        situation.kept_out = out(false);
        let plan = situation.plan(&limits(), at("09:00:00"));
        let started: Vec<&str> = plan.conversations.iter().map(|one| &*one.name).collect();
        assert_eq!(started, ["b"]);
        assert_eq!(why(&plan), [(Why::Unable, Some(until)); 3]);
        // A new login would be noticed.
        situation.kept_out = out(true);
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert!(plan.conversations.is_empty());
    }

    #[test]
    fn nothing_starts_while_the_agent_is_signed_out() {
        let items = vec![
            message(1, State::Now, "a", true),
            item(2, State::Now, "09:00:00"),
        ];
        let mut situation = situation(items);
        situation.due = vec![due(1, 0, "08:00:00")];
        situation.kept_out = Some(KeptOut {
            signed_out: true,
            until: at("09:30:00"),
        });
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(why(&plan), [(Why::SignedOut, Some(at("09:30:00"))); 3]);
        let plan = situation.plan(&limits(), at("09:30:00"));
        assert_eq!(
            (
                plan.conversations.len(),
                plan.readings.len(),
                plan.tasks.len()
            ),
            (1, 1, 1)
        );
    }

    fn untold(task: i64, flow: &str) -> Untold {
        Untold {
            task,
            report: format!("{task}.2"),
            flow: flow.into(),
            conversation: format!("{flow}/1.5"),
        }
    }

    /// Each conversation's name and seat, with its items and the tasks whose
    /// reports are told there.
    fn reports(plan: &Plan) -> Vec<(&str, Seat, Vec<i64>, Vec<String>)> {
        let talks = plan.conversations.iter();
        let talks = talks.map(|talk| (talk.name.as_str(), talk.seat, &talk.items, &talk.reports));
        let talks =
            talks.map(|(name, seat, items, reports)| (name, seat, items.clone(), reports.clone()));
        talks.collect()
    }

    #[test]
    fn a_report_nobody_told_goes_to_the_clerk_of_the_flow_its_task_came_from() {
        let mut situation = situation(Vec::new());
        situation.clerks = vec![clerk(7, false, &[]), clerk(8, false, &["slack:C1"])];
        situation.untold = vec![untold(3, "slack:C1"), untold(4, "slack:C1")];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(
            reports(&plan),
            [(
                "slack:C1/1.5",
                Some(8),
                vec![],
                vec!["3.2".to_owned(), "4.2".to_owned()]
            )]
        );
        assert_eq!(plan.conversations[0].flows, ["slack:C1"]);
        assert!(!plan.conversations[0].person);
    }

    #[test]
    fn a_report_nobody_told_comes_along_with_the_next_turn_of_its_flow() {
        let mut situation = situation(vec![message(1, State::Now, "slack:C1", true)]);
        situation.untold = vec![untold(3, "slack:C1")];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(
            reports(&plan),
            [("slack:C1", None, vec![1], vec!["3.2".to_owned()])]
        );
    }

    #[test]
    fn a_report_waits_while_the_clerk_of_its_flow_is_busy() {
        let mut situation = situation(Vec::new());
        situation.clerks = vec![clerk(8, true, &["slack:C1"])];
        situation.untold = vec![untold(3, "slack:C1")];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert!(plan.conversations.is_empty());
        assert_eq!(why(&plan), [(Why::Running, None)]);
        assert_eq!(plan.waiting[0].task, Some(3));
    }

    #[test]
    fn the_dream_waits_while_the_person_s_words_wait_for_an_answer() {
        let mut situation = situation(vec![message(1, State::Now, "a", true)]);
        situation.due = vec![due(5, 0, "03:00:00"), due(6, 0, "03:00:00")];
        situation.dream = Some(5);
        situation.most_clerks = 0;
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(plan.tasks, [due(6, 0, "03:00:00")]);
        let dream = plan.waiting.iter().find(|one| one.task == Some(5)).unwrap();
        assert_eq!(dream.why, Some(Why::Quiet));

        situation.items = vec![message(1, State::Now, "a", false)];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(plan.tasks.len(), 2);
    }

    #[test]
    fn past_the_share_of_the_usage_limits_only_the_person_s_words_get_a_turn() {
        let items = vec![
            message(1, State::Now, "a", true),
            message(2, State::Now, "b", false),
            item(3, State::Now, "09:00:00"),
        ];
        let mut situation = situation(items);
        situation.due = vec![due(5, 0, "08:00:00")];
        situation.untold = vec![untold(6, "c")];
        situation.spent = Some(at("10:00:00"));
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(seats(&plan), [("a", None)]);
        assert!(plan.readings.is_empty() && plan.tasks.is_empty());
        let held = (Why::UsageShare, Some(at("10:00:00")));
        assert_eq!(why(&plan), [held; 4]);

        let plan = situation.plan(&limits(), at("10:00:00"));
        assert_eq!(plan.conversations.len(), 3);
        assert_eq!((plan.readings.len(), plan.tasks.len()), (1, 1));
    }

    fn reading(at: Timestamp, limits: &[(f64, Option<Timestamp>)]) -> Usage {
        let limits = limits
            .iter()
            .map(|&(percent, resets)| Limit { percent, resets });
        Usage {
            at,
            limits: limits.collect(),
        }
    }

    #[test]
    fn a_window_spent_past_the_share_holds_back_until_it_turns() {
        let now = at("09:00:00");
        let (ten, eleven) = (Some(at("10:00:00")), Some(at("11:00:00")));
        let usage = reading(at("08:50:00"), &[(40.0, ten), (75.0, eleven), (51.0, ten)]);
        assert_eq!(spent_until(Some(&usage), 0.5, now), eleven);
        assert_eq!(spent_until(Some(&usage), 0.8, now), None);
        assert_eq!(spent_until(Some(&usage), 0.5, at("11:00:00")), None);
        assert_eq!(spent_until(None, 0.5, now), None);
    }

    #[test]
    fn a_window_that_does_not_say_when_it_turns_holds_back_for_a_while_after_the_reading() {
        let usage = reading(at("08:50:00"), &[(90.0, None)]);
        assert_eq!(
            spent_until(Some(&usage), 0.5, at("09:00:00")),
            Some(at("09:50:00"))
        );
    }
}
