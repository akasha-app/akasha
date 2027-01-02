use super::*;

struct Bench {
    dir: tempfile::TempDir,
    reports: Reports,
    times: Times,
    zone: TimeZone,
    now: Timestamp,
    facts: Facts,
    /// What was written, as its kind and when.
    written: Vec<String>,
}

/// A time in Tokyo, of Monday the 21st unless a day is named.
fn at(text: &str) -> Timestamp {
    let (day, time) = text.split_once(' ').unwrap_or(("21", text));
    format!("2026-12-{day}T{time}:00+09:00").parse().unwrap()
}

fn times(at: &[&str], daily: &[&str]) -> Times {
    let read = |times: &[&str]| times.iter().map(|time| time.parse().unwrap()).collect();
    Times {
        at: read(at),
        daily: read(daily),
    }
}

impl Bench {
    fn new(at_: &[&str], daily: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut bench = Self {
            reports: Reports::open(&Places::at(dir.path()).unwrap()).unwrap(),
            dir,
            times: times(at_, daily),
            zone: TimeZone::get("Asia/Tokyo").unwrap(),
            now: at("08:00"),
            facts: Facts::default(),
            written: Vec::new(),
        };
        bench.acts();
        bench
    }

    fn restarts(&mut self) {
        self.reports = Reports::open(&Places::at(self.dir.path()).unwrap()).unwrap();
    }

    fn acts(&mut self) {
        for kind in Kind::ALL {
            let due = self.reports.due(kind, &self.times, self.now, &self.zone);
            let Some(planned) = due.unwrap() else {
                continue;
            };
            let wrote = self
                .reports
                .write(kind, planned, &self.facts, self.now, &self.zone);
            if wrote.unwrap().is_some() {
                let now = self.now.to_zoned_datetime(self.zone.clone());
                self.written
                    .push(format!("{} {}", kind.name(), now.strftime("%d %H:%M")));
            }
        }
    }

    /// Lets the time pass the way the resident program does.
    fn until(&mut self, text: &str) {
        let end = at(text);
        while self.now < end {
            self.now += SignedDuration::from_secs(30);
            self.acts();
        }
    }

    fn sleeps_until(&mut self, text: &str) {
        self.now = at(text);
        self.acts();
    }

    fn settles(&mut self, id: &str) {
        self.facts.waits.retain(|one| one != id);
        self.reports.keep_asked(&self.facts.waits).unwrap();
    }

    /// Something new to tell.
    fn does(&mut self, task: i64) {
        self.facts.done.push((task, self.now));
    }

    fn asks(&mut self, id: &str) {
        self.facts.waits.push(id.into());
    }

    fn last(&self, kind: Kind) -> Written {
        self.reports.last(kind).unwrap().unwrap()
    }
}

fn tasks(steps: &[Step]) -> Vec<(i64, bool)> {
    steps.iter().map(|step| (step.task, step.seen)).collect()
}

#[test]
fn each_kind_is_written_at_its_own_times_however_many() {
    let mut bench = Bench::new(&["18:00", "08:30"], &["12:00", "18:00"]);
    for (task, until) in [(1, "11:00"), (2, "17:00"), (3, "23:00")] {
        bench.does(task);
        bench.until(until);
    }
    assert_eq!(
        bench.written,
        [
            "report 21 08:30",
            "daily 21 12:00",
            "report 21 18:00",
            "daily 21 18:00"
        ]
    );
}

#[test]
fn as_many_are_written_on_a_day_as_it_has_times() {
    let of_day = |minute: &str| (9..24).map(|hour| format!("{hour:02}:{minute}")).collect();
    let (full, half): (Vec<String>, Vec<String>) = (of_day("00"), of_day("30"));
    let all: Vec<&str> = full.iter().chain(&half).map(String::as_str).collect();
    let mut bench = Bench::new(&all, &all);
    for (task, time) in (1..).zip(full.iter().zip(&half).flat_map(|(a, b)| [a, b])) {
        bench.does(task);
        bench.until(time);
    }
    for kind in Kind::ALL {
        let of_kind = |one: &&String| one.starts_with(kind.name());
        assert_eq!(bench.written.iter().filter(of_kind).count(), all.len());
    }
}

#[test]
fn nothing_is_written_without_a_time_or_without_anything_new() {
    let mut bench = Bench::new(&[], &[]);
    bench.does(1);
    bench.asks("a");
    bench.until("23:00");
    assert!(bench.written.is_empty());

    let mut bench = Bench::new(&["08:30", "12:30", "18:00"], &["21:00"]);
    bench.asks("a");
    bench.until("23:00");
    assert_eq!(bench.written, ["report 21 08:30"], "it only still waits");
}

#[test]
fn a_report_tells_what_was_done_since_the_last_one_and_asks_again() {
    let mut bench = Bench::new(&["08:30", "12:30"], &[]);
    bench.does(1);
    bench.asks("a");
    bench.until("08:45");
    let first = bench.last(Kind::Report);
    assert_eq!(first.since, at("00:00"));
    assert_eq!(tasks(&first.body.done), [(1, false)]);
    assert_eq!((first.body.waits.len(), first.body.carried.len()), (1, 0));

    bench.does(2);
    bench.asks("b");
    bench.until("13:00");
    let second = bench.last(Kind::Report);
    assert_eq!(second.since, at("08:30"));
    assert_eq!(tasks(&second.body.done), [(2, false)]);
    assert_eq!(second.body.waits, ["b"]);
    assert_eq!(second.body.carried, ["a"]);
    assert!(second.body.tomorrow.is_empty() && second.body.ahead.is_empty());
}

#[test]
fn a_daily_report_tells_of_the_whole_day_and_asks_nothing() {
    let mut bench = Bench::new(&[], &["12:00", "21:00"]);
    bench.asks("a");
    bench.does(1);
    bench.facts.planned = vec![(7, at("22 09:00")), (8, at("25 09:00")), (9, at("15:00"))];
    bench.until("12:10");
    bench.does(2);
    bench.until("21:10");
    let daily = bench.last(Kind::Daily);
    assert_eq!(daily.since, at("00:00"));
    assert_eq!(tasks(&daily.body.done), [(1, true), (2, false)]);
    assert_eq!(tasks(&daily.body.tomorrow), [(7, false)]);
    assert_eq!(tasks(&daily.body.ahead), [(8, false)]);
    assert!(daily.body.waits.is_empty());
    let all = bench.reports.latest(9).unwrap();
    assert_eq!(tasks(&all[1].body.ahead), [(9, false), (8, false)]);
}

#[test]
fn a_second_daily_report_of_the_day_needs_something_new() {
    let mut bench = Bench::new(&[], &["12:00", "15:00", "21:00"]);
    bench.facts.planned = vec![(7, at("22 09:00"))];
    bench.until("15:30");
    assert_eq!(
        bench.written,
        ["daily 21 12:00"],
        "tomorrow alone is enough"
    );
    bench.facts.planned.push((8, at("23 09:00")));
    bench.until("23:00");
    assert_eq!(bench.written, ["daily 21 12:00", "daily 21 21:00"]);
}

#[test]
fn what_was_done_after_the_last_daily_report_is_in_that_of_the_next_day() {
    let mut bench = Bench::new(&[], &["21:00"]);
    bench.does(1);
    bench.until("22:00");
    bench.does(2);
    bench.until("22 21:10");
    let daily = bench.last(Kind::Daily);
    assert_eq!(daily.since, at("21:00"));
    assert_eq!(tasks(&daily.body.done), [(2, false)]);
}

#[test]
fn what_is_done_in_the_second_of_the_writing_is_told_once() {
    let mut bench = Bench::new(&["08:30", "12:30"], &[]);
    bench.does(1);
    bench.until("08:30");
    assert_eq!(bench.written.len(), 1);
    // The one it knew of, and one that it could not.
    bench.facts.done.push((2, at("08:30")));
    bench.until("13:00");
    assert_eq!(tasks(&bench.last(Kind::Report).body.done), [(2, false)]);
}

#[test]
fn a_restart_neither_repeats_nor_loses_one() {
    let mut bench = Bench::new(&["08:30", "12:30"], &[]);
    bench.does(1);
    bench.until("08:30");
    bench.restarts();
    bench.does(2);
    bench.until("12:00");
    assert_eq!(bench.written, ["report 21 08:30"]);
    bench.restarts();
    bench.sleeps_until("12:31");
    assert_eq!(bench.written, ["report 21 08:30", "report 21 12:31"]);
}

#[test]
fn whatever_number_was_slept_through_it_is_one_of_each() {
    let mut bench = Bench::new(&["08:30", "12:30", "18:00"], &["21:00"]);
    bench.does(1);
    bench.sleeps_until("23 10:00");
    bench.until("23 12:00");
    assert_eq!(bench.written, ["report 23 10:00", "daily 23 10:00"]);
    assert_eq!(bench.last(Kind::Daily).planned, at("22 21:00"));
}

#[test]
fn one_that_was_missed_is_left_to_the_next_that_comes_soon() {
    let mut bench = Bench::new(&["08:30", "12:30"], &[]);
    bench.does(1);
    bench.sleeps_until("11:45");
    bench.until("12:45");
    assert_eq!(bench.written, ["report 21 12:30"]);
}

#[test]
fn times_that_are_close_to_each_other_are_each_kept() {
    let mut bench = Bench::new(&["08:30", "08:50"], &[]);
    bench.does(1);
    bench.until("08:40");
    bench.does(2);
    bench.until("09:30");
    assert_eq!(bench.written, ["report 21 08:30", "report 21 08:50"]);
}

#[test]
fn a_time_that_was_over_when_the_person_set_it_is_for_the_next_day() {
    let mut bench = Bench::new(&["08:30"], &[]);
    bench.does(1);
    bench.until("11:00");
    bench.does(2);
    bench.times = times(&["08:30", "10:00"], &[]);
    bench.until("22 10:30");
    assert_eq!(bench.written, ["report 21 08:30", "report 22 08:30"]);
}

#[test]
fn a_clock_set_back_writes_nothing_twice() {
    let mut bench = Bench::new(&["08:30"], &[]);
    bench.does(1);
    bench.until("08:31");
    bench.now = at("08:20");
    bench.until("09:00");
    assert_eq!(bench.written, ["report 21 08:30"]);
}

#[test]
fn only_a_report_says_until_when_something_can_wait() {
    let zone = TimeZone::get("Asia/Tokyo").unwrap();
    let until = |times: Times, now| cannot_wait_until(&times, at(now), &zone);
    let set = || times(&["08:30", "18:00"], &["12:00"]);
    assert_eq!(until(set(), "09:00"), at("19:00"));
    assert_eq!(until(set(), "18:00"), at("22 09:30"));
    assert_eq!(until(times(&[], &["12:00"]), "09:00"), at("22 09:00"));
}

#[test]
fn what_comes_is_the_rest_of_today_or_the_first_after_it() {
    let zone = TimeZone::get("Asia/Tokyo").unwrap();
    let set = times(&["18:00", "08:30", "18:00"], &["18:00", "21:00"]);
    let at_ = |now| {
        let upcoming = upcoming(&set, at(now), &zone).into_iter();
        let named = upcoming.map(|(kind, at)| (kind.name(), at));
        named.collect::<Vec<_>>()
    };
    let evening = [
        ("report", at("18:00")),
        ("daily", at("18:00")),
        ("daily", at("21:00")),
    ];
    assert_eq!(at_("09:00"), evening);
    // The next report is known while only a daily one is left of today.
    let night = [("daily", at("21:00")), ("report", at("22 08:30"))];
    assert_eq!(at_("19:00"), night);
    let over = [("report", at("22 08:30")), ("daily", at("22 18:00"))];
    assert_eq!(at_("21:00"), over);
    let both = upcoming(&times(&["18:00"], &["18:00"]), at("19:00"), &zone);
    let next = at("22 18:00");
    assert_eq!(both, [(Kind::Report, next), (Kind::Daily, next)]);
    assert!(upcoming(&times(&[], &[]), at("09:00"), &zone).is_empty());
}

#[test]
fn those_planned_close_to_each_other_wait_for_each_other() {
    let mut bench = Bench::new(&["18:00"], &["18:20", "21:00"]);
    let more = |bench: &Bench, after| {
        let more = bench
            .reports
            .is_more_to_come(at(after), &bench.times, &bench.zone);
        more.unwrap()
    };
    bench.until("18:05");
    assert!(more(&bench, "18:00"));
    bench.until("18:25");
    assert!(!more(&bench, "18:00"));
}

#[test]
fn one_that_was_read_stays() {
    let mut bench = Bench::new(&["08:30"], &[]);
    bench.does(1);
    bench.until("09:00");
    assert!(!bench.last(Kind::Report).is_read);
    let read = bench.reports.read(1, bench.now).unwrap().unwrap();
    assert!(read.is_read && bench.last(Kind::Report).is_read);
    assert!(bench.reports.read(9, bench.now).unwrap().is_none());
    let day = bench.reports.planned_within(at("00:00"), at("22 00:00"));
    assert_eq!(day.unwrap(), [read]);
}

#[test]
fn what_was_settled_and_waits_again_is_asked_anew() {
    let mut bench = Bench::new(&["08:30", "12:30", "18:00"], &[]);
    bench.asks("account:hub");
    bench.until("09:00");
    bench.settles("account:hub");
    bench.restarts();
    bench.asks("account:hub");
    bench.until("20:00");
    assert_eq!(bench.written, ["report 21 08:30", "report 21 12:30"]);
    let last = bench.last(Kind::Report).body;
    assert_eq!((last.waits.len(), last.carried.len()), (1, 0));
}

#[test]
fn what_was_newly_planned_for_later_is_worth_a_daily_report_once() {
    let mut bench = Bench::new(&[], &["21:00"]);
    bench.facts.planned = vec![(8, at("28 10:00"))];
    bench.until("23 08:00");
    assert_eq!(bench.written, ["daily 21 21:00"]);
    bench.facts.planned.push((9, at("29 10:00")));
    bench.until("25 08:00");
    assert_eq!(bench.written[1..], ["daily 23 21:00"]);
}

#[test]
fn one_nobody_read_is_listed_however_many_came_after_it() {
    let mut bench = Bench::new(&["08:30", "12:30", "18:00"], &[]);
    for task in 0..3 {
        bench.does(task);
        bench.until(["09:00", "13:00", "19:00"][usize::try_from(task).unwrap()]);
    }
    for id in [2, 3] {
        bench.reports.read(id, bench.now).unwrap();
    }
    let listed = |limit| {
        let all = bench.reports.listed(limit).unwrap().into_iter();
        all.map(|one| one.id).collect::<Vec<_>>()
    };
    assert_eq!(listed(1), [3, 1]);
    assert_eq!(listed(9), [3, 2, 1]);
}

fn passage(text: &str) -> Passage {
    let record = crate::words::Record {
        kind: "task".into(),
        id: 1,
    };
    Passage {
        text: text.into(),
        from: vec![record],
    }
}

/// One report that was just written.
fn written() -> Bench {
    let mut bench = Bench::new(&["08:30"], &[]);
    bench.does(1);
    bench.until("08:30");
    bench
}

#[test]
fn the_first_that_is_said_to_a_report_stands() {
    let mut bench = written();
    let id = bench.last(Kind::Report).id;
    assert_eq!(bench.reports.to_be_worded().unwrap().len(), 1);
    let said = [passage("Chairs first.")];
    bench.reports.word(id, Ok(&said)).unwrap();
    bench.reports.word(id, Err("too_late")).unwrap();
    bench.restarts();
    assert_eq!(bench.reports.to_be_worded().unwrap(), []);
    let last = bench.last(Kind::Report);
    assert_eq!((last.passages, last.unwritten), (Some(said.into()), None));
}

#[test]
fn what_the_person_was_told_within_a_week_is_not_said_again() {
    let mut bench = written();
    let (known, new) = (passage("Chairs  first."), passage("Then the hall."));
    let first = bench.last(Kind::Report).id;
    bench
        .reports
        .word(first, Ok(&[passage("Chairs first.")]))
        .unwrap();
    bench.does(2);
    bench.until("22 08:30");
    let second = bench.last(Kind::Report).id;
    let said = [known.clone(), new.clone(), new.clone()];
    bench.reports.word(second, Ok(&said)).unwrap();
    assert_eq!(bench.last(Kind::Report).passages, Some(vec![new]));
    bench.does(3);
    bench.sleeps_until("30 08:31");
    let third = bench.last(Kind::Report).id;
    assert!(third > second);
    bench
        .reports
        .word(third, Ok(std::slice::from_ref(&known)))
        .unwrap();
    assert_eq!(bench.last(Kind::Report).passages, Some(vec![known]));
}

#[test]
fn a_report_that_stays_without_words_says_why() {
    let bench = written();
    let id = bench.last(Kind::Report).id;
    bench.reports.word(id, Err("signed_out")).unwrap();
    let last = bench.last(Kind::Report);
    assert!(!last.is_to_be_worded() && last.passages.is_none());
    assert_eq!(last.unwritten.as_deref(), Some("signed_out"));
}

/// Words that came afterwards would stand where nobody looks, and could not be
/// said again for a week.
#[test]
fn what_was_read_already_gets_no_words() {
    let mut bench = written();
    let id = bench.last(Kind::Report).id;
    let now = bench.last(Kind::Report).at;
    bench.reports.read(id, now).unwrap();
    bench
        .reports
        .word(id, Ok(&[passage("The chairs are here.")]))
        .unwrap();
    let last = bench.last(Kind::Report);
    assert_eq!(last.passages, None);
    assert_eq!(last.unwritten.as_deref(), Some("read_already"));
}

#[test]
fn erased_words_are_gone_and_the_report_stays() {
    let bench = written();
    let id = bench.last(Kind::Report).id;
    let said = [passage("The secret chairs.")];
    bench.reports.word(id, Ok(&said)).unwrap();
    assert_eq!(bench.reports.find_text("secret").unwrap(), [id]);
    assert!(bench.reports.erase(id).unwrap());
    assert!(!bench.reports.erase(id).unwrap());
    assert!(bench.reports.find_text("secret").unwrap().is_empty());
    assert_eq!(bench.last(Kind::Report).body.done.len(), 1);
    assert_eq!(
        bench.reports.to_be_worded().unwrap(),
        [],
        "nor asked for anew"
    );
    for file in std::fs::read_dir(bench.dir.path().join("data")).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap_or_default();
        assert!(!bytes.windows(6).any(|part| part == b"secret"));
    }
}

#[test]
fn reports_of_a_version_without_words_are_read_and_not_worded_afterwards() {
    let mut bench = written();
    let without = "ALTER TABLE reports DROP COLUMN passages;
                   ALTER TABLE reports DROP COLUMN unwritten;";
    bench.reports.0.execute_batch(without).unwrap();
    for _ in 0..2 {
        bench.restarts();
        assert_eq!(bench.reports.to_be_worded().unwrap(), []);
        assert_eq!(tasks(&bench.last(Kind::Report).body.done), [(1, false)]);
    }
    bench.does(2);
    bench.until("22 08:30");
    assert_eq!(bench.reports.to_be_worded().unwrap().len(), 1);
}
