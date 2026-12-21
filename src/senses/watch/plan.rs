use crate::senses::config::Kind;
use crate::senses::time;
use std::time::{Duration, Instant};

/// How often a source is read that may change without notice.
const ASK_EVERY: Duration = Duration::from_secs(30);

/// How often a source is read although it gives notice, because notices can be
/// missed.
const COMPARE_EVERY: Duration = Duration::from_secs(5 * 60);

/// A source rests this many times as long as reading it took, so that steady
/// edits in a large one cannot occupy the machine.
const REST: u32 = 10;
const REST_AT_MOST: Duration = Duration::from_secs(30);

/// A moment on a clock that never jumps and on the one people read. Only the
/// latter goes on while the machine sleeps.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub steady: Instant,
    /// Milliseconds since the Unix epoch.
    pub wall: i64,
}

impl Now {
    pub fn get() -> Self {
        Self {
            steady: Instant::now(),
            wall: time::now_millis(),
        }
    }
}

/// How long edits are gathered: until none came for a while, but not forever.
#[derive(Debug, Clone, Copy)]
pub struct Pace {
    quiet: Duration,
    at_most: Duration,
}

impl Pace {
    pub const URGENT: Self = Self {
        quiet: Duration::from_millis(300),
        at_most: Duration::from_secs(2),
    };
    pub const CALM: Self = Self {
        quiet: Duration::from_secs(2),
        at_most: Duration::from_secs(15),
    };

    /// `settle` is how long a note is left alone before it counts as written.
    pub fn of(kind: Kind, urgent: bool, settle: Duration) -> Self {
        match (urgent, kind) {
            (true, _) => Self::URGENT,
            (false, Kind::Markdown | Kind::Archive) => Self {
                quiet: settle,
                at_most: settle * 15,
            },
            (false, _) => Self::CALM,
        }
    }
}

/// When to read one source next.
#[derive(Debug)]
pub struct Plan {
    pace: Pace,
    /// The first and the last notice since the source was read.
    noticed: Option<(Instant, Instant)>,
    /// When the source was last read, on the wall clock.
    read: Option<i64>,
    every: Duration,
    resting_until: Option<Instant>,
}

impl Plan {
    pub fn new(pace: Pace) -> Self {
        Self {
            pace,
            noticed: None,
            read: None,
            every: ASK_EVERY,
            resting_until: None,
        }
    }

    pub fn notice(&mut self, at: Instant) {
        let first = self.noticed.map_or(at, |(first, _)| first);
        self.noticed = Some((first, at));
    }

    /// What is noticed from now on may have come too late for this reading.
    pub fn start(&mut self, now: Now, gives_notice: bool) {
        self.noticed = None;
        self.read = Some(now.wall);
        self.every = if gives_notice {
            COMPARE_EVERY
        } else {
            ASK_EVERY
        };
    }

    pub fn finish(&mut self, started: Now, ended: Now) {
        let took = ended.steady.saturating_duration_since(started.steady);
        self.resting_until = Some(ended.steady + (took * REST).min(REST_AT_MOST));
    }

    /// How long not to read the source yet.
    pub fn wait(&self, now: Now) -> Duration {
        let Some(read) = self.read else {
            return Duration::ZERO;
        };
        // A wall clock set back would otherwise postpone everything.
        let Ok(since) = u64::try_from(now.wall - read).map(Duration::from_millis) else {
            return Duration::ZERO;
        };
        let wait = match self.noticed {
            // Not cut short by a comparison that falls due, which would find
            // a note half written.
            Some((first, last)) => (last + self.pace.quiet)
                .min(first + self.pace.at_most)
                .saturating_duration_since(now.steady),
            None => self.every.saturating_sub(since),
        };
        let rest = self.resting_until.unwrap_or(now.steady);
        wait.max(rest.saturating_duration_since(now.steady))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn at(start: Now, after: Duration) -> Now {
        Now {
            steady: start.steady + after,
            wall: start.wall + after.as_millis() as i64,
        }
    }

    /// A source read in no time.
    fn read(gives_notice: bool) -> (Plan, Now) {
        let now = Now::get();
        let mut plan = Plan::new(Pace::CALM);
        plan.start(now, gives_notice);
        plan.finish(now, now);
        (plan, now)
    }

    #[test]
    fn a_source_is_read_at_the_start() {
        assert_eq!(Plan::new(Pace::CALM).wait(Now::get()), Duration::ZERO);
    }

    #[test]
    fn a_source_without_notices_is_asked_more_often() {
        let (plan, now) = read(false);
        assert_eq!(plan.wait(now), ASK_EVERY);
        assert_eq!(plan.wait(at(now, ASK_EVERY)), Duration::ZERO);
        let (plan, now) = read(true);
        assert_eq!(plan.wait(at(now, ASK_EVERY)), COMPARE_EVERY - ASK_EVERY);
        assert_eq!(plan.wait(at(now, COMPARE_EVERY)), Duration::ZERO);
    }

    #[test]
    fn edits_are_gathered_until_they_pause() {
        let (mut plan, now) = read(true);
        plan.notice(now.steady);
        assert_eq!(plan.wait(now), Pace::CALM.quiet);
        let later = at(now, ms(1500));
        plan.notice(later.steady);
        assert_eq!(plan.wait(later), Pace::CALM.quiet);
        assert_eq!(plan.wait(at(later, Pace::CALM.quiet)), Duration::ZERO);
    }

    #[test]
    fn a_note_that_is_being_written_is_read_once() {
        let now = Now::get();
        let settle = ms(20_000);
        let mut plan = Plan::new(Pace::of(Kind::Markdown, false, settle));
        plan.start(now, true);
        plan.finish(now, now);
        // The comparison falls due while the note is being written.
        let mut last = at(now, COMPARE_EVERY - ms(10_000));
        plan.notice(last.steady);
        for pause in [3, 6, 2, 12, 5] {
            last = at(last, ms(pause * 1000));
            assert!(plan.wait(last) > Duration::ZERO);
            plan.notice(last.steady);
        }
        assert_eq!(plan.wait(last), settle);
        assert_eq!(plan.wait(at(last, settle)), Duration::ZERO);
    }

    #[test]
    fn only_notes_that_are_not_urgent_wait_for_the_writer() {
        let quiet = |kind, urgent| Pace::of(kind, urgent, ms(20_000)).quiet;
        assert_eq!(quiet(Kind::Markdown, true), Pace::URGENT.quiet);
        assert_eq!(quiet(Kind::Claude, false), Pace::CALM.quiet);
        assert_eq!(quiet(Kind::Codex, false), Pace::CALM.quiet);
    }

    #[test]
    fn edits_that_never_pause_are_not_gathered_forever() {
        let (mut plan, now) = read(true);
        let mut later = now;
        while plan.wait(later) > Duration::ZERO {
            later = at(later, ms(500));
            plan.notice(later.steady);
        }
        assert_eq!(
            later.steady - now.steady,
            Pace::CALM.at_most + ms(500) // The first notice came after 500 ms.
        );
    }

    #[test]
    fn an_edit_during_a_reading_leads_to_another() {
        let (mut plan, now) = read(true);
        plan.notice(now.steady);
        plan.start(now, true);
        plan.finish(now, now);
        assert_eq!(plan.wait(now), COMPARE_EVERY);
        plan.notice(now.steady);
        assert_eq!(plan.wait(now), Pace::CALM.quiet);
    }

    #[test]
    fn a_source_that_takes_long_to_read_rests() {
        let (mut plan, now) = read(true);
        plan.start(now, true);
        plan.finish(now, at(now, ms(500)));
        let ended = at(now, ms(500));
        plan.notice(ended.steady);
        assert_eq!(plan.wait(ended), ms(5000));
        plan.finish(now, at(now, ms(60_000)));
        assert_eq!(plan.wait(at(now, ms(60_000))), REST_AT_MOST);
    }

    #[test]
    fn time_the_machine_slept_counts() {
        let (plan, now) = read(true);
        let woken = Now {
            wall: now.wall + 3_600_000,
            ..now
        };
        assert_eq!(plan.wait(woken), Duration::ZERO);
    }

    #[test]
    fn a_clock_set_back_does_not_postpone_reading() {
        let (plan, now) = read(true);
        let earlier = Now {
            wall: now.wall - 3_600_000,
            ..now
        };
        assert_eq!(plan.wait(earlier), Duration::ZERO);
    }
}
