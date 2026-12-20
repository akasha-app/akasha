//! The rules by which something that waits becomes a run. Nothing here
//! judges, starts or asks anything, and the time is an argument.

use crate::config::{self, Runs};
use crate::crew::{Errand, Stage};
use crate::inbox::{State, Waiting as Item};
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Duration;

/// The most items one run reads. The rest waits for the next one.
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

/// Everything the rules look at.
#[derive(Clone, Debug)]
pub struct Situation {
    /// Items with a verdict, the oldest first.
    pub items: Vec<Item>,
    /// What is due, the longest due first.
    pub due: Vec<Due>,
    /// When the last run for each task ended.
    pub tasks_ended: HashMap<i64, Timestamp>,
    pub reading_items: bool,
    /// The conversation each goes on with, where it is another one.
    pub talks: HashMap<String, String>,
    /// The conversations and the tasks that have a run.
    pub talking: HashSet<String>,
    pub working_on: HashSet<i64>,
    /// How many runs started on this day, and when the next day begins.
    pub today: u32,
    pub per_day: u32,
    pub tomorrow: Timestamp,
    /// When the items that could wait are read.
    pub later: Time,
    pub zone: TimeZone,
    /// Nothing can start before that time, since the agent is signed out.
    pub signed_out: Option<Timestamp>,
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
    DailyLimit,
    /// The last run moved nothing.
    RetryLater,
    SignedOut,
    /// Somebody else's words are behind it, and the person has to agree.
    Consent,
    NoCrew,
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

#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub name: String,
    pub items: Vec<i64>,
    /// Whether the person themselves wrote in it.
    pub person: bool,
    /// The conversation it goes on with, where it is another one.
    pub talk: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Start one run that reads these items, if there are any.
    pub items: Vec<i64>,
    /// Start a run for each of these.
    pub conversations: Vec<Conversation>,
    pub tasks: Vec<Due>,
    /// Ask the person about each of these instead.
    pub ask: Vec<Due>,
    /// Tell the person that these were tried in vain.
    pub give_up: Vec<i64>,
    pub waiting: Vec<Waiting>,
}

impl Plan {
    /// When the rules have to be looked at again if nothing happens.
    pub fn next(&self) -> Option<Timestamp> {
        self.waiting
            .iter()
            .filter_map(|waiting| waiting.until)
            .min()
    }
}

type Held = (Why, Option<Timestamp>);

impl Situation {
    pub fn plan(&self, limits: &Runs, now: Timestamp) -> Plan {
        let mut plan = Plan::default();
        let mut left = self.per_day.saturating_sub(self.today);

        let mut waiting: Vec<&Item> = Vec::new();
        for item in &self.items {
            if item.state == State::Running || item.task.is_some_and(|task| self.has_a_run(task)) {
                continue;
            }
            match item.tried >= limits.attempts {
                true => plan.give_up.push(item.n),
                false => waiting.push(item),
            }
        }

        // Conversations go first: somebody waits for an answer.
        let mut rest = Vec::new();
        // Two runs cannot go on with the same session at once.
        let mut talking: HashSet<&str> = self.talking.iter().map(String::as_str).collect();
        let mut by_name = BTreeMap::new();
        let found = conversations(waiting, &mut rest, &mut by_name);
        // What waits for a conversation goes with any run of its session.
        let mut kept: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
        for (name, items) in by_name {
            let talk = self.talks.get(name).map_or(name, String::as_str);
            kept.entry(talk).or_default().extend(items);
        }
        for (name, items) in found {
            let person = items.iter().any(|item| item.person);
            let goes_on = self.talks.get(name);
            let talk = goes_on.map_or(name, String::as_str);
            let reason = if talking.contains(talk) {
                Some((Why::Running, None))
            } else {
                self.held(&items, limits, now)
                    .or_else(|| (left == 0 && !person).then_some(self.daily_limit()))
            };
            match reason {
                None => {
                    left = left.saturating_sub(1);
                    talking.insert(talk);
                    let earlier = kept.remove(talk);
                    let items = items.iter().chain(earlier.iter().flatten());
                    plan.conversations.push(Conversation {
                        name: name.to_owned(),
                        items: items.map(|item| item.n).collect(),
                        person,
                        talk: goes_on.cloned(),
                    });
                }
                Some((why, until)) => plan.waiting.push(Waiting {
                    conversation: Some(name.to_owned()),
                    items: items.len(),
                    why: Some(why),
                    until,
                    ..Waiting::default()
                }),
            }
        }

        self.plan_items(&rest, limits, now, &mut left, &mut plan);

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
            } else if let Some(held) = self.signed_out(now) {
                Some(held)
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

    /// Whether the task takes its items along itself.
    fn has_a_run(&self, task: i64) -> bool {
        self.working_on.contains(&task) || self.due.iter().any(|due| due.task == task)
    }

    fn plan_items(
        &self,
        items: &[&Item],
        limits: &Runs,
        now: Timestamp,
        left: &mut u32,
        plan: &mut Plan,
    ) {
        let mut ready = Vec::new();
        let mut urgent = false;
        let mut retry: Option<Timestamp> = None;
        let mut oldest: Option<Timestamp> = None;
        for item in items {
            let again = after(item.since, limits.retry.saturating_mul(item.tried));
            if item.tried > 0 && again > now {
                retry = Some(retry.map_or(again, |at| at.min(again)));
                continue;
            }
            match item.state {
                State::Now => urgent = true,
                _ => oldest = Some(oldest.map_or(item.since, |at| at.min(item.since))),
            }
            ready.push(item.n);
        }
        let pausing = items.len() - ready.len();
        if pausing > 0 {
            plan.waiting.push(Waiting {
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
        let reason = if self.reading_items {
            Some((Why::Running, None))
        } else if !urgent && at.is_some_and(|at| at > now) {
            Some((Why::Later, at))
        } else if let Some(held) = self.signed_out(now) {
            Some(held)
        } else if *left == 0 {
            Some(self.daily_limit())
        } else {
            None
        };
        match reason {
            None => {
                *left -= 1;
                ready.truncate(BATCH);
                plan.items = ready;
            }
            Some((why, until)) => plan.waiting.push(Waiting {
                items: ready.len(),
                why: Some(why),
                until,
                ..Waiting::default()
            }),
        }
    }

    /// What keeps a conversation waiting. Something new in it is worth
    /// another try at once.
    fn held(&self, items: &[&Item], limits: &Runs, now: Timestamp) -> Option<Held> {
        if let Some(held) = self.signed_out(now) {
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

    fn signed_out(&self, now: Timestamp) -> Option<Held> {
        let until = self.signed_out.filter(|&until| until > now)?;
        Some((Why::SignedOut, Some(until)))
    }

    fn daily_limit(&self) -> Held {
        (Why::DailyLimit, Some(self.tomorrow))
    }
}

/// Which errands start now, the oldest first, and why the others wait.
pub fn plan_errands(
    open: &[Errand],
    limits: Option<&config::Crew>,
    today: u32,
    tomorrow: Timestamp,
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
            _ if errand.state == Stage::Asking => Why::Consent,
            None => Why::NoCrew,
            Some(_) if errand.wish.continues.is_some_and(is_open) => Why::Running,
            Some(_) if talks.contains(&errand.talk) => Why::Running,
            Some(limits) if running + start.len() >= limits.parallel => Why::ParallelLimit,
            Some(limits) if today as usize + start.len() >= limits.per_day as usize => {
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

/// The first time after `since` at which items that can wait are read, which
/// is `later` on each day.
pub fn next_reading(since: Timestamp, later: Time, zone: &TimeZone) -> Timestamp {
    let day = since.to_zoned_datetime(zone.clone()).date();
    let at = |date: jiff::civil::Date| {
        date.to_datetime(later)
            .to_zoned_datetime(zone.clone())
            .map_or(Timestamp::MAX, |at| at.timestamp())
    };
    match at(day) {
        today if today > since => today,
        _ => day.tomorrow().map_or(Timestamp::MAX, at),
    }
}

/// The conversations with something that cannot wait, the oldest first. What
/// else waits in one of them comes along, and the remaining items are put
/// into `rest`, except those kept for a run of their conversation, which go
/// into `kept` when nothing in their conversation cannot wait: a run that goes
/// on with it may take them.
fn conversations<'a>(
    items: Vec<&'a Item>,
    rest: &mut Vec<&'a Item>,
    kept: &mut BTreeMap<&'a str, Vec<&'a Item>>,
) -> Vec<(&'a str, Vec<&'a Item>)> {
    let mut by_name: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
    for item in items {
        match &item.conversation {
            Some(name) => by_name.entry(name).or_default().push(item),
            None if item.state == State::Kept => {}
            None => rest.push(item),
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
                kept.insert(name, waits);
            }
        }
    }
    rest.sort_by_key(|item| item.n);
    found.sort_by_key(|(_, items)| items[0].n);
    found
}

pub(crate) fn after(from: Timestamp, span: Duration) -> Timestamp {
    SignedDuration::try_from(span)
        .ok()
        .and_then(|span| from.checked_add(span).ok())
        .unwrap_or(Timestamp::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            reading_items: false,
            talks: HashMap::new(),
            talking: HashSet::new(),
            working_on: HashSet::new(),
            today: 0,
            per_day: 10,
            tomorrow: "2026-12-22T00:00:00Z".parse().unwrap(),
            later: Time::constant(8, 0, 0, 0),
            zone: TimeZone::UTC,
            signed_out: None,
        }
    }

    fn item(n: i64, state: State, since: &str) -> Item {
        Item {
            n,
            source: "notes".into(),
            conversation: None,
            person: false,
            state,
            task: None,
            tried: 0,
            since: at(since),
        }
    }

    fn message(n: i64, state: State, name: &str, person: bool) -> Item {
        Item {
            conversation: Some(name.into()),
            person,
            ..item(n, state, "09:00:00")
        }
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

    #[test]
    fn nothing_that_waits_starts_nothing() {
        let plan = situation(Vec::new()).plan(&limits(), at("09:00:00"));
        assert_eq!(plan, Plan::default());
        assert_eq!(plan.next(), None);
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
        assert_eq!(situation.plan(&limits(), at("08:40:00")).items, [1, 2]);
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
        assert_eq!(plan.items, [1, 2]);
        assert!(plan.waiting.is_empty());
    }

    #[test]
    fn items_are_read_by_one_run_at_a_time() {
        let mut situation = situation(vec![item(1, State::Now, "09:00:00")]);
        situation.reading_items = true;
        assert_eq!(
            why(&situation.plan(&limits(), at("09:00:00"))),
            [(Why::Running, None)]
        );
    }

    #[test]
    fn what_goes_on_with_another_conversation_waits_for_it() {
        let items = vec![
            message(1, State::Now, "a", true),
            message(2, State::Now, "b", true),
            message(3, State::Now, "c", true),
        ];
        let mut situation = situation(items);
        for name in ["b", "c"] {
            situation.talks.insert(name.into(), "a".into());
        }
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(plan.conversations.len(), 1, "they share a session");
        assert_eq!(plan.conversations[0].name, "a");
        assert_eq!(why(&plan), [(Why::Running, None), (Why::Running, None)]);
        situation.items.remove(0);
        let plan = situation.plan(&limits(), at("09:00:00"));
        let started = &plan.conversations[0];
        assert_eq!(
            (started.name.as_str(), started.talk.as_deref()),
            ("b", Some("a"))
        );
        situation.talking.insert("a".into());
        assert!(
            situation
                .plan(&limits(), at("09:00:00"))
                .conversations
                .is_empty()
        );
    }

    #[test]
    fn each_conversation_has_its_own_run() {
        let items = vec![
            message(1, State::Now, "a", true),
            message(2, State::Later, "b", false),
            message(3, State::Later, "a", false),
            message(4, State::Now, "c", false),
            message(5, State::Now, "d", false),
        ];
        let mut situation = situation(items);
        situation.reading_items = true;
        situation.talking.insert("d".into());
        let plan = situation.plan(&limits(), at("09:00:00"));
        let a = Conversation {
            name: "a".into(),
            items: vec![1, 3],
            person: true,
            talk: None,
        };
        let c = Conversation {
            name: "c".into(),
            items: vec![4],
            person: false,
            talk: None,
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
    fn what_is_kept_goes_only_with_a_run_of_its_conversation() {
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
    fn what_is_kept_goes_with_a_run_that_goes_on_with_its_conversation() {
        let items = vec![
            message(1, State::Kept, "a", false),
            message(2, State::Now, "b", true),
        ];
        let mut alone = situation(items);
        alone.talks.insert("b".into(), "a".into());
        let plan = alone.plan(&limits(), at("09:00:00"));
        assert_eq!(plan.conversations.len(), 1);
        assert_eq!(plan.conversations[0].name, "b");
        assert_eq!(plan.conversations[0].items, [2, 1]);
        assert!(plan.waiting.is_empty());
        let items = vec![
            message(1, State::Kept, "b", false),
            message(2, State::Now, "c", true),
        ];
        let mut situation = situation(items);
        for name in ["b", "c"] {
            situation.talks.insert(name.into(), "a".into());
        }
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(plan.conversations[0].items, [2, 1], "both go on with a");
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
        assert!(plan.items.is_empty() && plan.tasks.is_empty());
        assert_eq!(why(&plan), [(Why::DailyLimit, Some(situation.tomorrow)); 3]);
    }

    #[test]
    fn a_pause_grows_with_each_try_and_ends_with_the_person() {
        let tried = |tried| Item {
            tried,
            ..item(1, State::Now, "09:00:00")
        };
        let plan = |tries| situation(vec![tried(tries)]).plan(&limits(), at("09:01:00"));
        assert_eq!(plan(0).items, [1]);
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
        assert_eq!(plan.items, [2]);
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
    fn an_item_goes_with_its_task_as_long_as_that_gets_a_run() {
        let linked = Item {
            task: Some(7),
            ..item(1, State::Now, "09:00:00")
        };
        let mut situation = situation(vec![linked]);
        situation.due = vec![due(7, 0, "09:00:00")];
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert!(plan.items.is_empty());
        assert_eq!(plan.tasks.len(), 1);
        situation.due.clear();
        assert_eq!(situation.plan(&limits(), at("09:00:00")).items, [1]);
    }

    #[test]
    fn tasks_run_beside_each_other_up_to_a_number() {
        let mut situation = situation(Vec::new());
        situation.due = (1..=4).map(|task| due(task, 0, "08:00:00")).collect();
        situation.working_on.insert(1);
        let plan = situation.plan(&limits(), at("09:00:00"));
        let started: Vec<i64> = plan.tasks.iter().map(|due| due.task).collect();
        assert_eq!(started, [2]);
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
            errand(2, Stage::Asking, None),
            errand(3, Stage::Waiting, Some(1)),
            errand(4, Stage::Waiting, None),
            errand(5, Stage::Waiting, Some(99)),
            errand(6, Stage::Waiting, None),
            errand(7, Stage::Waiting, Some(99)),
        ];
        let tomorrow = at("23:59:59");
        let plan = |crew: Option<config::Crew>, today| {
            let (start, waiting) = plan_errands(&open, crew.as_ref(), today, tomorrow);
            let why: Vec<_> = waiting
                .iter()
                .map(|one| (one.errand.unwrap(), one.why.unwrap()))
                .collect();
            (start, why)
        };
        let (start, why) = plan(Some(crew(3, 20)), 1);
        assert_eq!(start, [4, 5]);
        let consent = (2, Why::Consent);
        assert_eq!(
            why,
            [
                consent,
                (3, Why::Running),
                (6, Why::ParallelLimit),
                (7, Why::Running),
            ]
        );
        let (start, why) = plan(Some(crew(9, 2)), 1);
        assert_eq!(start, [4]);
        assert_eq!(why[2..], [5, 6, 7].map(|id| (id, Why::DailyLimit)));
        let (start, why) = plan(None, 0);
        assert!(start.is_empty());
        assert_eq!(why[1..], [3, 4, 5, 6, 7].map(|id| (id, Why::NoCrew)));
    }

    #[test]
    fn nothing_starts_while_the_agent_is_signed_out() {
        let items = vec![
            message(1, State::Now, "a", true),
            item(2, State::Now, "09:00:00"),
        ];
        let mut situation = situation(items);
        situation.due = vec![due(1, 0, "08:00:00")];
        situation.signed_out = Some(at("09:30:00"));
        let plan = situation.plan(&limits(), at("09:00:00"));
        assert_eq!(why(&plan), [(Why::SignedOut, Some(at("09:30:00"))); 3]);
        let plan = situation.plan(&limits(), at("09:30:00"));
        assert_eq!(
            (plan.conversations.len(), plan.items.len(), plan.tasks.len()),
            (1, 1, 1)
        );
    }
}
