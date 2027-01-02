use super::*;

struct Bench {
    dir: tempfile::TempDir,
    attention: Attention,
    now: Timestamp,
    waits: Vec<Waits>,
    /// The reports to come, if the person has any.
    reports: Vec<Timestamp>,
    /// What the person heard, with when.
    rung: Vec<(String, String)>,
    /// What stands in the chat.
    stands: Vec<(String, String)>,
}

fn at(text: &str) -> Timestamp {
    format!("2026-12-21T{text}:00Z").parse().unwrap()
}

fn words(count: usize, first: Option<Timestamp>) -> String {
    let first = first.map(|at| at.strftime("%H:%M").to_string());
    format!("{count} by {}", first.as_deref().unwrap_or("-"))
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        Self {
            attention: Attention::open(&places).unwrap(),
            dir,
            now: at("09:00"),
            waits: Vec::new(),
            reports: Vec::new(),
            rung: Vec::new(),
            stands: Vec::new(),
        }
    }

    fn soon(&self) -> Timestamp {
        let next = self.reports.iter().find(|at| **at > self.now);
        next.map_or(self.now + SignedDuration::from_hours(24), |at| {
            *at + SignedDuration::from_hours(1)
        })
    }

    fn restarts(&mut self) {
        let places = Places::at(self.dir.path()).unwrap();
        self.attention = Attention::open(&places).unwrap();
    }

    fn asks(&mut self, id: &str, until: &str) {
        self.waits.push(Waits {
            id: id.into(),
            until: (!until.is_empty()).then(|| at(until)),
            because: Some("The courier leaves".into()),
            asks: true,
            ..Waits::default()
        });
    }

    fn settles(&mut self, id: &str) {
        self.waits.retain(|one| one.id != id);
    }

    fn look(&mut self) -> Step {
        self.attention
            .step(&self.waits, self.now, self.soon(), words)
            .unwrap()
    }

    /// Does everything there is to do now.
    fn acts(&mut self) {
        loop {
            match self.look() {
                Step::Nothing => return,
                Step::Tell { key, text, .. } => {
                    let when = self.now.strftime("%H:%M").to_string();
                    self.rung.push((when, text.clone()));
                    self.stands.push((key.clone(), text));
                    self.attention
                        .note_told(Topic::Pressing, Some(key), self.now)
                        .unwrap();
                }
                Step::Reword { mark, text } => {
                    let one = self.stands.iter_mut().find(|one| one.0 == mark);
                    one.expect("it stands").1.clone_from(&text);
                    self.attention
                        .note_reworded(Topic::Pressing, &text)
                        .unwrap();
                }
                Step::TakeBack { mark } => {
                    self.stands.retain(|one| one.0 != mark);
                    self.attention
                        .note_taken_back(Topic::Pressing, &mark)
                        .unwrap();
                }
            }
        }
    }

    /// Lets the time pass the way the resident program does, looking again and
    /// again.
    fn until(&mut self, text: &str) {
        let end = at(text);
        while self.now < end {
            self.now += SignedDuration::from_secs(5);
            self.acts();
        }
    }

    /// The machine sleeps, so nobody looks meanwhile.
    fn sleeps_until(&mut self, text: &str) {
        self.now = at(text);
        self.acts();
    }

    fn rung(&self) -> Vec<(&str, &str)> {
        let rung = self.rung.iter();
        rung.map(|(at, text)| (at.as_str(), text.as_str()))
            .collect()
    }

    fn stands(&self) -> Vec<&str> {
        self.stands.iter().map(|one| one.1.as_str()).collect()
    }

    fn one(&self, id: &str) -> Waits {
        let one = self.waits.iter().find(|one| one.id == id);
        one.unwrap().clone()
    }

    fn puts_off(&mut self, id: &str) -> bool {
        let one = self.one(id);
        self.attention
            .put_off(&[&one], self.now, self.soon())
            .unwrap()
    }

    fn urgent(&self) -> Vec<String> {
        let view = self
            .attention
            .view(&self.waits, self.now, self.soon())
            .unwrap();
        view.urgent.into_iter().map(|one| one.wait).collect()
    }
}

#[test]
fn what_begins_to_press_within_a_minute_is_told_in_one_message() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.acts();
    bench.now += SignedDuration::from_secs(40);
    bench.asks("b", "12:00");
    bench.acts();
    assert_eq!(bench.rung(), []);
    bench.until("09:30");
    assert_eq!(bench.rung(), [("09:01", "2 by 12:00")]);
}

#[test]
fn what_was_answered_within_the_minute_is_told_to_nobody() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.acts();
    bench.settles("a");
    bench.until("10:00");
    assert_eq!(bench.rung(), []);
}

#[test]
fn nobody_is_interrupted_for_what_can_wait() {
    let mut bench = Bench::new();
    bench.asks("open", "");
    bench.waits.push(Waits {
        until: Some(at("09:00") + SignedDuration::from_hours(72)),
        ..bench.one("open")
    });
    bench.waits[1].id = "far".into();
    bench.until("12:00");
    assert_eq!(bench.rung(), []);
    let view = bench
        .attention
        .view(&bench.waits, bench.now, bench.soon())
        .unwrap();
    assert_eq!((view.urgent, view.rest), (vec![], 2));
}

#[test]
fn a_deadline_that_comes_near_begins_to_press() {
    let mut bench = Bench::new();
    bench.asks("a", "09:00");
    bench.waits[0].until = Some(at("10:00") + SignedDuration::from_hours(24));
    bench.until("09:59");
    assert_eq!(bench.rung(), []);
    bench.until("10:05");
    assert_eq!(bench.rung().len(), 1);
}

#[test]
fn a_second_message_keeps_its_distance_and_takes_the_place_of_the_first() {
    let mut bench = Bench::new();
    bench.asks("a", "18:00");
    bench.until("09:05");
    bench.asks("b", "18:00");
    bench.until("09:08");
    bench.asks("c", "18:00");
    bench.until("10:00");
    assert_eq!(
        bench.rung(),
        [("09:01", "1 by 18:00"), ("09:16", "3 by 18:00")]
    );
    assert_eq!(bench.stands(), ["3 by 18:00"]);
}

#[test]
fn what_is_over_before_that_does_not_wait_for_the_distance() {
    let mut bench = Bench::new();
    bench.asks("a", "18:00");
    bench.until("09:05");
    bench.asks("b", "09:14");
    bench.until("09:10");
    assert_eq!(
        bench.rung(),
        [("09:01", "1 by 18:00"), ("09:06", "2 by 09:14")]
    );
}

#[test]
fn whoever_does_not_answer_is_reminded_once_an_hour_before() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.until("23:00");
    assert_eq!(
        bench.rung(),
        [("09:01", "1 by 15:00"), ("14:00", "1 by 15:00")]
    );
    assert_eq!(bench.stands(), [""; 0], "nothing that is over stands");
}

#[test]
fn with_little_time_left_the_reminder_comes_half_way() {
    let mut bench = Bench::new();
    bench.asks("a", "09:41");
    bench.until("10:00");
    assert_eq!(
        bench.rung(),
        [("09:01", "1 by 09:41"), ("09:21", "1 by 09:41")]
    );
    let mut bench = Bench::new();
    bench.asks("a", "09:20");
    bench.until("10:00");
    assert_eq!(bench.rung().len(), 1, "too close to remind of");
}

#[test]
fn what_was_put_off_is_out_of_sight_until_it_is_told_once_more() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.until("09:30");
    assert!(bench.puts_off("a"));
    bench.acts();
    assert_eq!(bench.stands(), [""; 0]);
    let view = bench
        .attention
        .view(&bench.waits, bench.now, bench.soon())
        .unwrap();
    assert_eq!((view.urgent, view.rest), (vec![], 0));
    let later = Later {
        wait: "a".into(),
        why: Aside::PutOff,
        again: Some(at("14:00")),
    };
    assert_eq!(view.later, [later]);

    bench.until("14:30");
    assert_eq!(
        bench.rung(),
        [("09:01", "1 by 15:00"), ("14:00", "1 by 15:00")]
    );
    let view = bench
        .attention
        .view(&bench.waits, bench.now, bench.soon())
        .unwrap();
    assert!(view.urgent[0].again);
    assert_eq!(view.urgent[0].remind, None);
    assert!(!bench.puts_off("a"), "only once");
    bench.until("23:00");
    assert_eq!(bench.rung().len(), 2);
}

#[test]
fn nothing_is_put_off_that_has_no_time_left_or_no_end() {
    let mut bench = Bench::new();
    bench.asks("close", "09:19");
    bench.asks("open", "");
    bench.waits.push(Waits {
        id: "account".into(),
        code: Some("signed_out"),
        asks: true,
        ..Waits::default()
    });
    for id in ["close", "open", "account"] {
        assert!(!bench.puts_off(id), "{id}");
    }
}

#[test]
fn what_the_person_says_can_wait_does_not_come_back() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.asks("b", "16:00");
    bench.until("09:30");
    let one = bench.one("a");
    bench.attention.let_wait(&[&one], bench.now).unwrap();
    bench.acts();
    assert_eq!(bench.stands(), ["1 by 16:00"]);
    assert_eq!(bench.urgent(), ["b"]);
    bench.until("15:30");
    let rung = [("09:01", "2 by 15:00"), ("15:00", "1 by 16:00")];
    assert_eq!(bench.rung(), rung);
}

#[test]
fn the_message_says_what_still_waits_without_a_sound() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.asks("b", "16:00");
    bench.until("09:30");
    bench.settles("a");
    bench.until("09:40");
    assert_eq!(bench.stands(), ["1 by 16:00"]);
    bench.settles("b");
    bench.until("09:50");
    assert_eq!(bench.stands(), [""; 0]);
    assert_eq!(bench.rung().len(), 1);
}

#[test]
fn a_machine_that_slept_tells_once_of_all_that_is_still_of_use() {
    let mut bench = Bench::new();
    bench.asks("over", "12:00");
    bench.asks("a", "18:00");
    bench.asks("b", "18:10");
    bench.until("09:30");
    bench.asks("new", "19:00");
    bench.sleeps_until("17:30");
    bench.until("17:59");
    // Both reminders had come meanwhile, and the new one goes with them.
    let rung = [("09:01", "3 by 12:00"), ("17:30", "3 by 18:00")];
    assert_eq!(bench.rung(), rung);
    assert_eq!(bench.stands(), ["3 by 18:00"]);
}

#[test]
fn a_restart_repeats_nothing() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    for minute in [
        "09:00", "09:01", "09:02", "10:00", "13:59", "14:00", "14:01", "14:30",
    ] {
        bench.until(minute);
        bench.restarts();
        bench.acts();
        bench.restarts();
    }
    assert_eq!(
        bench.rung(),
        [("09:01", "1 by 15:00"), ("14:00", "1 by 15:00")]
    );
}

#[test]
fn a_message_nobody_knows_of_is_sent_again_as_the_same() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.look();
    bench.now = at("09:01");
    let sent = bench.look();
    let Step::Tell { key, .. } = &sent else {
        panic!("{sent:?}");
    };
    let key = key.clone();
    // It ended while it was under way, and more came meanwhile.
    bench.restarts();
    bench.asks("b", "12:00");
    bench.now = at("09:02");
    let again = Step::Tell {
        key: key.clone(),
        text: "1 by 15:00".into(),
        may_be_out: true,
    };
    assert_eq!(bench.look(), again);
    bench.attention.note_untold(Topic::Pressing).unwrap();
    let Step::Tell {
        key: anew, text, ..
    } = bench.look()
    else {
        panic!("one that did not arrive is written anew");
    };
    assert_eq!(text, "2 by 12:00");
    assert_ne!(anew, key, "Gate would answer with what became of the first");
}

#[test]
fn what_was_never_sent_is_written_anew_and_what_may_be_out_is_looked_for() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.look();
    bench.now = at("09:01");
    assert!(matches!(bench.look(), Step::Tell { .. }));
    bench.attention.note_unsent(Topic::Pressing).unwrap();
    bench.settles("a");
    assert_eq!(bench.look(), Step::Nothing, "it was settled meanwhile");

    bench.asks("b", "15:00");
    bench.look();
    bench.now = at("09:02");
    let sent = bench.look();
    let Step::Tell { key, text, .. } = sent else {
        panic!("{sent:?}");
    };
    bench.restarts();
    let looked_for = Step::Tell {
        key,
        text,
        may_be_out: true,
    };
    bench.settles("b");
    assert_eq!(
        bench.look(),
        looked_for,
        "an earlier start may have sent it"
    );
    bench.attention.note_unsent(Topic::Pressing).unwrap();
    assert_eq!(bench.look(), Step::Nothing);
}

#[test]
fn a_message_that_cannot_be_changed_is_tried_less_and_less_and_then_left() {
    let mut bench = Bench::new();
    bench.asks("a", "18:00");
    bench.asks("b", "19:00");
    bench.until("09:05");
    bench.settles("a");
    let mut tries = |counts: bool, for_minutes: i64| {
        let mut tried = Vec::new();
        for minute in 0..for_minutes {
            if let Step::Reword { .. } = bench.look() {
                tried.push(minute);
                bench
                    .attention
                    .note_unchanged(Topic::Pressing, counts, bench.now)
                    .unwrap();
            }
            bench.now += SignedDuration::from_mins(1);
        }
        tried
    };
    assert_eq!(tries(false, 10).len(), 10, "Gate does not run");
    assert_eq!(tries(true, 60), [0, 1, 3, 7, 15]);
    // The next change has tries of its own.
    bench.settles("b");
    assert!(matches!(bench.look(), Step::TakeBack { .. }));
    bench
        .attention
        .note_unchanged(Topic::Pressing, true, bench.now)
        .unwrap();
    assert_eq!(bench.look(), Step::Nothing);
    bench.until("10:30");
    assert_eq!(bench.stands(), [""; 0]);
}

#[test]
fn what_the_conversation_told_of_is_not_told_again_but_reminded_of() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.waits[0].heard = true;
    bench.until("13:00");
    assert_eq!(bench.rung(), []);
    assert_eq!(bench.urgent(), ["a"]);
    bench.until("16:00");
    assert_eq!(bench.rung(), [("14:00", "1 by 15:00")]);
}

#[test]
fn what_the_conversation_could_not_be_told_after_all_rings() {
    let mut bench = Bench::new();
    bench.asks("a", "09:15");
    bench.waits[0].heard = true;
    bench.until("09:02");
    bench.waits[0].heard = false;
    bench.until("09:05");
    assert_eq!(bench.rung().len(), 1);
}

#[test]
fn what_is_over_as_the_distance_ends_does_not_wait_for_it_either() {
    for until in ["09:16", "09:17"] {
        let mut bench = Bench::new();
        bench.asks("a", "18:00");
        bench.until("09:05");
        bench.asks("b", until);
        bench.until("09:20");
        let times: Vec<String> = bench.rung().iter().map(|(at, _)| at.to_string()).collect();
        assert_eq!(times, ["09:01", "09:06"], "{until}");
    }
}

#[test]
fn what_keeps_news_away_presses_at_any_hour() {
    let mut bench = Bench::new();
    bench.waits.push(Waits {
        id: "account:a1".into(),
        code: Some("signed_out"),
        asks: true,
        ..Waits::default()
    });
    bench.until("23:00");
    assert_eq!(bench.rung(), [("09:01", "1 by -")]);
    assert_eq!(bench.stands(), ["1 by -"]);
}

#[test]
fn a_clock_set_back_does_not_silence_anything() {
    let mut bench = Bench::new();
    bench.now = at("12:00");
    bench.asks("a", "18:00");
    bench.until("12:05");
    bench.now = at("09:10");
    bench.asks("b", "18:00");
    bench.until("09:15");
    assert_eq!(bench.rung().last(), Some(&("09:11", "2 by 18:00")));
}

#[test]
fn everything_takes_the_deadline_of_the_work_it_belongs_to() {
    use crate::consent::tests::{Studio, post};
    use crate::consent::{Consent, Limits, Verdict};
    use crate::crew::{Choice, Crew, Order, Question, Wish};
    use crate::records::{Job, Records};

    let dir = tempfile::tempdir().unwrap();
    let places = Places::at(dir.path()).unwrap();
    let now = at("09:00");
    let task = |id: i64, until: Option<&str>, question: bool| {
        serde_json::json!({
            "id": id, "until": until.map(at), "because": until.map(|_| "The courier leaves"),
            "question": question.then_some("Which one?"), "answer": null,
            "asked": question.then(|| serde_json::json!({ "id": format!("{id}.3") })),
        })
    };
    let mut consent = Consent::open(&places, Limits::default()).unwrap();
    let mut asks = |id: &str, subject: &str, until: Option<&str>| {
        let action = consent::Action {
            subject: subject.into(),
            until: until.map(at),
            arguments: serde_json::json!({ "channel": "C1", "text": id }),
            ..post(id)
        };
        consent.ask(&action, &Studio::default(), now).unwrap();
        consent.verdict(id, 1, Verdict::Ask, "so", now).unwrap();
    };
    asks("sooner", "task:1", Some("11:00"));
    asks("later", "task:1", Some("20:00"));
    asks("alone", "task:2", None);

    let crew = Crew::open(&places).unwrap();
    let wish = Wish {
        task: 1,
        folder: "~/studio".into(),
        text: "Print it".into(),
        about: None,
        continues: None,
    };
    crew.take(1, true, &[Order::Add(wish)], now).unwrap();
    let errand = crew.open_ones().unwrap()[0].id;
    let job = Job::Errand { errand, task: 1 };
    let run = Records::open(&places).unwrap().create(&job, now).unwrap();
    crew.begin(errand, run, now).unwrap();
    let question = Question {
        what: "git push".into(),
        detail: String::new(),
        options: vec![Choice {
            id: "allow".into(),
            name: "Allow".into(),
            allows: true,
        }],
    };
    crew.ask(errand, &question, now).unwrap();

    let report =
        |id: &str, until: Option<&str>| serde_json::json!({ "id": id, "until": until.map(at) });
    let found = Found {
        report: None,
        open: vec![task(1, Some("15:00"), true), task(2, None, false)],
        reported: vec![serde_json::json!({
            "unread": [report("7.1", Some("10:00")), report("7.2", None)],
        })],
        actions: consent.waiting(now).unwrap(),
        heard: ["alone".to_owned()].into(),
        questions: crew.questions().unwrap(),
        errands: crew.open_ones().unwrap(),
        signed_out: ["a1".to_owned(), "a2".to_owned()].into(),
        silent: ["a2".to_owned()].into(),
    };
    let told: Vec<String> = found
        .waits()
        .iter()
        .map(|one| {
            let until = one.until.map(|at| at.strftime("%H:%M").to_string());
            let until = until.as_deref().or(one.code).unwrap_or("-");
            let why = one.because.as_deref().map_or("", |_| " because");
            let heard = if one.heard { " heard" } else { "" };
            let asks = if one.asks { "" } else { " to read" };
            format!("{} {until}{why}{heard}{asks}", one.id)
        })
        .collect();
    let expected = [
        "account:a1 -",
        "account:a2 signed_out",
        "action:sooner@1 11:00",
        "action:later@1 15:00 because",
        "action:alone@1 - heard",
        "crew:1 15:00 because",
        "question:1.3 15:00 because",
        "report:7.1 10:00 to read",
        "report:7.2 - to read",
    ];
    assert_eq!(told, expected);
}

#[test]
fn what_can_wait_for_the_next_report_does_not_ring() {
    let mut bench = Bench::new();
    bench.reports = vec![at("12:30"), at("18:00"), at("23:00")];
    bench.asks("a", "13:30");
    bench.asks("b", "13:00");
    bench.until("09:05");
    assert_eq!(bench.rung(), [("09:01", "1 by 13:00")]);
    bench.settles("b");
    bench.until("12:30");
    assert_eq!(bench.rung().len(), 1);
    // The report asked, and the next one comes too late.
    bench.reads_of_reports(1);
    bench.until("12:55");
    assert_eq!(bench.rung().len(), 1, "it was just asked about");
    assert_eq!(bench.urgent(), ["a"]);
    bench.until("13:30");
    assert_eq!(bench.rung()[1..], [("13:00", "1 by 13:30")]);
}

impl Bench {
    /// The person is told that there is this report, which asks about the first
    /// of what waits.
    fn reads_of_reports(&mut self, id: i64) {
        self.waits[0].asked = Some(id);
        let all: Vec<Written> = (written(&[Kind::Report; 9]).into_iter())
            .filter(|one| one.id == id)
            .collect();
        let told = self
            .attention
            .step_reports(&all, |_| Ok(false), self.now, named);
        assert!(matches!(told, Ok(Step::Tell { .. })));
        self.attention
            .note_told(Topic::Reports, None, self.now)
            .unwrap();
    }
}

#[test]
fn a_report_the_person_was_not_told_of_yet_silences_nothing() {
    let mut bench = Bench::new();
    bench.reports = vec![at("20:45"), at("23:00")];
    bench.sleeps_until("20:44");
    bench.asks("a", "20:55");
    // It is written and waits for the daily report at nine.
    bench.waits[0].asked = Some(1);
    bench.until("20:55");
    assert_eq!(bench.rung(), [("20:45", "1 by 20:55")]);
}

#[test]
fn what_a_report_asked_about_and_comes_again_rings_again() {
    let mut bench = Bench::new();
    let silent = Waits {
        id: "account:hub".into(),
        code: Some("signed_out"),
        asks: true,
        ..Waits::default()
    };
    bench.waits.push(silent.clone());
    bench.reads_of_reports(1);
    bench.until("10:00");
    assert_eq!(bench.rung(), [], "the report asked about it");
    bench.restarts();
    bench.settles("account:hub");
    bench.until("10:30");
    bench.waits.push(Waits {
        asked: Some(1),
        ..silent
    });
    bench.until("11:00");
    assert_eq!(bench.rung(), [("10:31", "1 by -")]);
}

/// Reports with these kinds, numbered from one.
fn written(kinds: &[Kind]) -> Vec<Written> {
    let all = (1..).zip(kinds);
    let all = all.map(|(id, kind)| Written {
        id,
        kind: *kind,
        planned: at("08:30"),
        since: at("00:00"),
        at: at("08:30"),
        body: crate::reports::Body::default(),
        is_read: false,
        passages: None,
        unwritten: Some(String::new()),
    });
    all.collect()
}

fn named(kinds: &[Kind]) -> String {
    let names: Vec<&str> = kinds.iter().map(|kind| kind.name()).collect();
    names.join(" and ")
}

#[test]
fn reports_are_told_of_once_and_together_when_they_come_close() {
    let mut bench = Bench::new();
    let now = bench.now;
    let attention = &mut bench.attention;
    let two = written(&[Kind::Report, Kind::Daily]);
    let waits = attention
        .step_reports(&two[..1], |_| Ok(true), now, named)
        .unwrap();
    assert_eq!(waits, Step::Nothing);
    let told = attention
        .step_reports(&two, |_| Ok(false), now, named)
        .unwrap();
    let Step::Tell { key, text, .. } = told else {
        panic!("{told:?}");
    };
    assert_eq!(text, "report and daily");
    // Gate was away, so the same is tried again under its key.
    attention.note_unsent(Topic::Reports).unwrap();
    let again = attention
        .step_reports(&two, |_| Ok(false), now, named)
        .unwrap();
    assert!(matches!(again, Step::Tell { key: again, .. } if again == key));
    attention
        .note_told(Topic::Reports, Some("m1".into()), now)
        .unwrap();
    bench.restarts();
    let attention = &mut bench.attention;
    let quiet = attention
        .step_reports(&two, |_| Ok(false), now, named)
        .unwrap();
    assert_eq!(quiet, Step::Nothing);
}

#[test]
fn a_message_about_reports_goes_when_they_were_read_or_others_are_told_of() {
    let mut bench = Bench::new();
    let now = bench.now;
    let attention = &mut bench.attention;
    let mut all = written(&[Kind::Report, Kind::Daily, Kind::Report]);
    let tell = |attention: &mut Attention, of: &[Written], mark: &str| {
        let told = attention
            .step_reports(of, |_| Ok(false), now, named)
            .unwrap();
        assert!(matches!(told, Step::Tell { .. }), "{told:?}");
        attention
            .note_told(Topic::Reports, Some(mark.into()), now)
            .unwrap();
    };
    let back = |mark: &str| Step::TakeBack { mark: mark.into() };
    tell(attention, &all[..1], "m1");
    tell(attention, &all[..2], "m2");
    let next = attention.step_reports(&all[..2], |_| Ok(false), now, named);
    assert_eq!(next.unwrap(), back("m1"));
    attention.note_taken_back(Topic::Reports, "m1").unwrap();
    // The first was never read, but another message took its place.
    all[1].is_read = true;
    let next = attention.step_reports(&all[..2], |_| Ok(false), now, named);
    assert_eq!(next.unwrap(), back("m2"));
    attention.note_taken_back(Topic::Reports, "m2").unwrap();
    all[2].is_read = true;
    let next = attention.step_reports(&all, |_| Ok(false), now, named);
    assert_eq!(next.unwrap(), Step::Nothing, "it was read before");
}

fn sooner(wait: &str, seen: Timestamp, at: Timestamp) -> Correction {
    Correction {
        wait: wait.into(),
        task: None,
        said: Corrected::Sooner,
        seen,
        at,
    }
}

#[test]
fn what_the_person_corrects_is_kept_for_the_secretary_and_once() {
    let mut bench = Bench::new();
    bench.asks("a", "11:00");
    bench.acts();
    let one = bench.one("a");
    for _ in 0..2 {
        bench.attention.let_wait(&[&one], bench.now).unwrap();
    }
    bench.now = at("09:30");
    for _ in 0..2 {
        let sooner = sooner("b", at("09:10"), bench.now);
        bench.attention.note_corrected(&sooner).unwrap();
    }
    bench.settles("a");
    bench.acts();
    bench.restarts();
    let since = |from| bench.attention.corrections(from).unwrap();
    let sooner = sooner("b", at("09:10"), at("09:30"));
    let can_wait = Correction {
        wait: "a".into(),
        said: Corrected::CanWait,
        seen: at("09:00"),
        at: at("09:00"),
        ..sooner.clone()
    };
    assert_eq!(
        since(at("08:00")),
        [can_wait, sooner.clone()],
        "also once it was answered"
    );
    assert_eq!(since(at("09:10")), [sooner]);
}

#[test]
fn putting_something_off_corrects_nothing() {
    let mut bench = Bench::new();
    bench.asks("a", "15:00");
    bench.acts();
    assert!(bench.puts_off("a"));
    assert_eq!(bench.attention.corrections(at("00:00")).unwrap(), []);
}

#[test]
fn a_correction_goes_when_the_journal_of_its_day_does() {
    let mut bench = Bench::new();
    let one = sooner("a", bench.now, bench.now);
    bench.attention.note_corrected(&one).unwrap();
    let after = |days| bench.now + SignedDuration::from_hours(24 * days);
    for (days, left) in [(29_i64, 1_usize), (31, 0)] {
        bench.attention.forget_old(after(days)).unwrap();
        let kept = bench.attention.corrections(at("00:00")).unwrap();
        assert_eq!(kept.len(), left, "{days}");
    }
}
