//! When somebody is to be woken. Alarm keeps nothing of its own: it is told
//! the times that those who own them name, the Inbox and Triage, the Tasks
//! and the record of turns, and rings at the first. "Now" is a time like any
//! other. The time is an argument.

use crate::wake::Waiting;
use jiff::civil::Time;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use std::time::Duration;

/// The longest sleep. Nobody tells when the list of tasks was edited, also
/// by the person while Akasha was not running, and looking at it costs less
/// than a millisecond.
pub const LONGEST: Duration = Duration::from_secs(5);

/// The first of the times it was told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Alarm {
    at: Option<Timestamp>,
}

impl Alarm {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rings at `at` too, if it is told one.
    pub fn ring_at(&mut self, at: Option<Timestamp>) {
        self.at = match (self.at, at) {
            (Some(one), Some(other)) => Some(one.min(other)),
            (one, other) => one.or(other),
        };
    }

    /// Rings when the first reason for waiting ends by itself.
    pub fn ring_when_over(&mut self, waiting: &[Waiting]) {
        for one in waiting {
            self.ring_at(one.until);
        }
    }

    /// When to look again if nothing happens, or nothing to ring for.
    pub fn next(&self) -> Option<Timestamp> {
        self.at
    }

    /// How long to sleep from `now`. Never longer than it takes to notice
    /// an edit of the Tasks.
    pub fn sleep(&self, now: Timestamp) -> Duration {
        let Some(at) = self.at else {
            return LONGEST;
        };
        Duration::try_from(at.duration_since(now))
            .unwrap_or_default()
            .min(LONGEST)
    }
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

/// So long after `from`, or the end of time.
pub fn after(from: Timestamp, span: Duration) -> Timestamp {
    SignedDuration::try_from(span)
        .ok()
        .and_then(|span| from.checked_add(span).ok())
        .unwrap_or(Timestamp::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wake::Why;

    fn at(time: &str) -> Timestamp {
        format!("2026-12-21T{time}Z").parse().unwrap()
    }

    fn until(time: &str) -> Waiting {
        Waiting {
            why: Some(Why::RetryLater),
            until: Some(at(time)),
            ..Waiting::default()
        }
    }

    #[test]
    fn an_alarm_told_nothing_rings_for_nothing_and_still_looks_at_the_tasks() {
        let alarm = Alarm::new();
        assert_eq!(alarm.next(), None);
        assert_eq!(alarm.sleep(at("09:00:00")), LONGEST);
    }

    #[test]
    fn the_first_of_the_times_it_was_told_rings() {
        let mut alarm = Alarm::new();
        alarm.ring_at(Some(at("09:00:03")));
        alarm.ring_at(None);
        alarm.ring_at(Some(at("09:00:01")));
        alarm.ring_at(Some(at("09:00:02")));
        assert_eq!(alarm.next(), Some(at("09:00:01")));
        assert_eq!(alarm.sleep(at("09:00:00")), Duration::from_secs(1));
    }

    #[test]
    fn what_is_due_now_or_was_due_before_rings_at_once() {
        let mut alarm = Alarm::new();
        alarm.ring_at(Some(at("08:59:00")));
        assert_eq!(alarm.sleep(at("09:00:00")), Duration::ZERO);
    }

    #[test]
    fn a_time_further_away_than_a_look_at_the_tasks_is_slept_towards_in_steps() {
        let mut alarm = Alarm::new();
        alarm.ring_at(Some(at("10:00:00")));
        assert_eq!(alarm.sleep(at("09:00:00")), LONGEST);
    }

    #[test]
    fn a_reason_for_waiting_that_ends_by_itself_rings_when_it_ends() {
        let mut alarm = Alarm::new();
        let forever = Waiting {
            why: Some(Why::ParallelLimit),
            ..Waiting::default()
        };
        alarm.ring_when_over(&[forever, until("09:05:00"), until("09:02:00")]);
        assert_eq!(alarm.next(), Some(at("09:02:00")));
    }

    #[test]
    fn what_can_wait_is_read_at_the_set_time_of_the_same_day_or_the_next() {
        let eight = Time::constant(8, 0, 0, 0);
        assert_eq!(
            next_reading(at("07:00:00"), eight, &TimeZone::UTC),
            at("08:00:00")
        );
        let tomorrow: Timestamp = "2026-12-22T08:00:00Z".parse().unwrap();
        assert_eq!(
            next_reading(at("08:00:00"), eight, &TimeZone::UTC),
            tomorrow
        );
    }

    #[test]
    fn a_span_past_the_end_of_time_ends_there() {
        assert_eq!(
            after(Timestamp::MAX, Duration::from_secs(1)),
            Timestamp::MAX
        );
        assert_eq!(
            after(at("09:00:00"), Duration::from_secs(60)),
            at("09:01:00")
        );
    }
}
