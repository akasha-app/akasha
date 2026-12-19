//! The rules by which something that waits becomes a run. Nothing here
//! judges, starts or asks anything, and the time is an argument.

use crate::components::Due;
use crate::config::Runs;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

/// Changes that were signalled and not handled.
#[derive(Clone, Debug, PartialEq)]
pub struct Changes {
    pub sources: BTreeSet<String>,
    pub urgent: bool,
    pub since: Timestamp,
}

/// Everything the rules look at.
#[derive(Clone, Debug, Default)]
pub struct Situation {
    pub changes: Option<Changes>,
    /// How often changes were read and none was acknowledged, in a row.
    pub unmoved: u32,
    /// When the last run for changes ended.
    pub changes_ended: Option<Timestamp>,
    /// What Task says is due, the longest due first.
    pub due: Vec<Due>,
    /// When the last run for each task ended.
    pub tasks_ended: HashMap<i64, Timestamp>,
    pub reading_changes: bool,
    pub working_on: HashSet<i64>,
    /// How many runs started on this day, and when the next day begins.
    pub today: u32,
    pub tomorrow: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// More changes may come that can be handled together.
    Gathering,
    /// Another run handles changes.
    Running,
    /// As many tasks as allowed are being worked on.
    ParallelLimit,
    DailyLimit,
    /// The last run moved nothing.
    RetryLater,
    /// As `RetryLater`, as often as is allowed. Only a new change starts
    /// another run.
    GivenUp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    /// The task, or nothing for changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    pub why: Why,
    /// When this reason ends by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Timestamp>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Start a run for the changes.
    pub changes: bool,
    /// Start a run for each of these.
    pub tasks: Vec<Due>,
    /// Ask the person about each of these instead.
    pub ask: Vec<Due>,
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

impl Situation {
    pub fn plan(&self, limits: &Runs, now: Timestamp) -> Plan {
        let mut plan = Plan::default();
        let mut left = limits.per_day.saturating_sub(self.today);

        // Changes go first: somebody may wait for an answer, and handling
        // them is short.
        if let Some(changes) = &self.changes {
            let reason = self
                .holds_back(changes, limits, now)
                .or_else(|| (left == 0).then_some((Why::DailyLimit, Some(self.tomorrow))));
            match reason {
                None => {
                    plan.changes = true;
                    left -= 1;
                }
                Some((why, until)) => plan.waiting.push(Waiting {
                    task: None,
                    sources: changes.sources.iter().cloned().collect(),
                    why,
                    until,
                }),
            }
        }

        let mut free = limits.parallel.saturating_sub(self.working_on.len());
        for due in &self.due {
            // Between a hold and its end Task does not report it, but the
            // answer can be older than the hold.
            if self.working_on.contains(&due.task) {
                continue;
            }
            if due.attempts >= limits.attempts {
                plan.ask.push(due.clone());
                continue;
            }
            let again = self.tasks_ended.get(&due.task).and_then(|&ended| {
                // What came up after the run is new and not a failure of it.
                let at = later(ended, limits.retry, due.attempts.max(1));
                (due.since <= ended && at > now).then_some(at)
            });
            let reason = if let Some(at) = again {
                Some((Why::RetryLater, Some(at)))
            } else if free == 0 {
                Some((Why::ParallelLimit, None))
            } else if left == 0 {
                Some((Why::DailyLimit, Some(self.tomorrow)))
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
                    sources: Vec::new(),
                    why,
                    until,
                }),
            }
        }
        plan
    }

    fn holds_back(
        &self,
        changes: &Changes,
        limits: &Runs,
        now: Timestamp,
    ) -> Option<(Why, Option<Timestamp>)> {
        if self.reading_changes {
            return Some((Why::Running, None));
        }
        if self.unmoved > 0
            && let Some(ended) = self.changes_ended
        {
            if self.unmoved >= limits.attempts && changes.since <= ended {
                return Some((Why::GivenUp, None));
            }
            let at = later(ended, limits.retry, self.unmoved.min(limits.attempts));
            if at > now {
                return Some((Why::RetryLater, Some(at)));
            }
        }
        let gathered = later(changes.since, limits.gather, 1);
        (!changes.urgent && gathered > now).then_some((Why::Gathering, Some(gathered)))
    }
}

fn later(from: Timestamp, span: std::time::Duration, times: u32) -> Timestamp {
    SignedDuration::try_from(span.saturating_mul(times))
        .ok()
        .and_then(|span| from.checked_add(span).ok())
        .unwrap_or(Timestamp::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(minutes: i64) -> Timestamp {
        Timestamp::from_second(minutes * 60).unwrap()
    }

    fn limits() -> Runs {
        Runs {
            per_day: 10,
            attempts: 3,
            parallel: 2,
            gather: Duration::from_secs(120),
            retry: Duration::from_secs(300),
            ..Runs::default()
        }
    }

    fn due(task: i64, attempts: u32) -> Due {
        Due {
            id: format!("{task}.1"),
            task,
            reference: format!("{task}@1"),
            since: at(0),
            attempts,
        }
    }

    fn changes(urgent: bool) -> Situation {
        Situation {
            changes: Some(Changes {
                sources: BTreeSet::from(["notes".into()]),
                urgent,
                since: at(10),
            }),
            tomorrow: at(1000),
            ..Situation::default()
        }
    }

    fn tasks(due: Vec<Due>) -> Situation {
        Situation {
            due,
            tomorrow: at(1000),
            ..Situation::default()
        }
    }

    fn why(plan: &Plan) -> Vec<(Why, Option<Timestamp>)> {
        plan.waiting.iter().map(|w| (w.why, w.until)).collect()
    }

    #[test]
    fn nothing_waits_nothing_starts() {
        let plan = Situation::default().plan(&limits(), at(500));
        assert_eq!(plan, Plan::default());
        assert_eq!(plan.next(), None);
    }

    #[test]
    fn changes_are_gathered_and_urgent_ones_start_at_once() {
        let plan = changes(false).plan(&limits(), at(11));
        assert!(!plan.changes);
        assert_eq!(plan.next(), Some(at(12)));
        assert!(changes(false).plan(&limits(), at(12)).changes);
        assert!(changes(true).plan(&limits(), at(10)).changes);
    }

    #[test]
    fn a_long_task_does_not_delay_changes() {
        let mut busy = changes(true);
        busy.working_on = HashSet::from([1, 2]);
        assert!(busy.plan(&limits(), at(10)).changes);
    }

    #[test]
    fn one_run_at_a_time_reads_changes() {
        let mut reading = changes(true);
        reading.reading_changes = true;
        let plan = reading.plan(&limits(), at(50));
        assert!(!plan.changes);
        assert_eq!(why(&plan), [(Why::Running, None)]);
    }

    #[test]
    fn changes_that_nobody_acknowledged_are_tried_again_later_and_then_given_up() {
        let mut situation = changes(true);
        situation.changes_ended = Some(at(20));
        situation.unmoved = 2;
        let plan = situation.plan(&limits(), at(29));
        assert_eq!(why(&plan), [(Why::RetryLater, Some(at(30)))]);
        assert!(situation.plan(&limits(), at(30)).changes);
        situation.unmoved = 3;
        let plan = situation.plan(&limits(), at(900));
        assert_eq!(why(&plan), [(Why::GivenUp, None)]);
        situation.changes.as_mut().unwrap().since = at(21);
        assert!(!situation.plan(&limits(), at(34)).changes);
        assert!(situation.plan(&limits(), at(35)).changes);
    }

    #[test]
    fn as_many_tasks_as_allowed_are_worked_on_the_longest_due_first() {
        let mut situation = tasks(vec![due(1, 0), due(2, 0), due(3, 0)]);
        situation.working_on = HashSet::from([9]);
        let plan = situation.plan(&limits(), at(1));
        assert_eq!(plan.tasks, [due(1, 0)]);
        assert_eq!(why(&plan), [(Why::ParallelLimit, None); 2]);
    }

    #[test]
    fn a_task_in_work_is_not_taken_again() {
        let mut situation = tasks(vec![due(1, 0)]);
        situation.working_on = HashSet::from([1]);
        assert_eq!(situation.plan(&limits(), at(1)), Plan::default());
    }

    #[test]
    fn a_task_that_did_not_move_waits_longer_each_time_and_then_for_the_person() {
        let mut situation = tasks(vec![due(1, 1)]);
        situation.tasks_ended.insert(1, at(10));
        let plan = situation.plan(&limits(), at(14));
        assert_eq!(why(&plan), [(Why::RetryLater, Some(at(15)))]);
        assert_eq!(situation.plan(&limits(), at(15)).tasks.len(), 1);
        situation.due = vec![due(1, 2)];
        assert_eq!(situation.plan(&limits(), at(15)).next(), Some(at(20)));
        situation.due = vec![due(1, 3)];
        let plan = situation.plan(&limits(), at(11));
        assert_eq!((plan.ask.len(), plan.tasks.len()), (1, 0));
    }

    #[test]
    fn a_task_that_moves_but_stays_due_does_not_start_runs_without_a_pause() {
        let mut situation = tasks(vec![due(1, 0)]);
        situation.tasks_ended.insert(1, at(10));
        assert!(situation.plan(&limits(), at(11)).tasks.is_empty());
        // An answer or a time that arrived after the run is worth one at once.
        situation.due[0].since = at(11);
        assert_eq!(situation.plan(&limits(), at(11)).tasks.len(), 1);
    }

    #[test]
    fn the_daily_limit_counts_every_run_and_ends_with_the_day() {
        let mut situation = changes(true);
        situation.due = vec![due(1, 0)];
        situation.today = 9;
        let plan = situation.plan(&limits(), at(10));
        assert!(plan.changes && plan.tasks.is_empty());
        assert_eq!(why(&plan), [(Why::DailyLimit, Some(at(1000)))]);
        situation.today = 11;
        let plan = situation.plan(&limits(), at(10));
        assert!(!plan.changes);
        assert_eq!(plan.next(), Some(at(1000)));
    }
}
