use super::*;
use crate::inbox::{Check, Inbox, New};
use crate::journal::{Journal, Kind};
use crate::records::{Job, Records};
use crate::senses::RawText;
use crate::tasks::{Moment, Tasks};
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

struct Bench {
    _dir: tempfile::TempDir,
    places: Places,
    answers: std::path::PathBuf,
    tmp: std::path::PathBuf,
    asked: usize,
}

const DREAM: i64 = 1;

fn day(text: &str) -> Date {
    text.parse().unwrap()
}

/// That time on the 26th, of which the dream on the 27th writes.
fn at(time: &str) -> Timestamp {
    format!("2026-12-26T{time}:00Z").parse().unwrap()
}

fn job(task: i64) -> Job {
    Job::Task {
        task,
        hold: "h".into(),
        items: Vec::new(),
    }
}

fn passage(text: &str, from: &[(&str, &str)]) -> Value {
    let from = from.iter();
    let from = from.map(|(source, words)| json!({ "source": source, "words": words }));
    json!({ "text": text, "from": from.collect::<Vec<_>>() })
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        Records::open(&places).unwrap().dream_in(DREAM).unwrap();
        let (answers, tmp) = (dir.path().join("answers"), dir.path().join("tmp"));
        std::fs::create_dir(&tmp).unwrap();
        let bench = Self {
            _dir: dir,
            places,
            answers,
            tmp,
            asked: 0,
        };
        let add = json!({ "title": "Dream", "brief": true });
        bench.task("2026-12-20T00:00:00Z".parse().unwrap(), "add", add);
        bench
    }

    /// One on which something happened: run 1 and task 2.
    fn busy() -> Self {
        let bench = Self::new();
        bench.ran(at("10:00"), &job(2), "The printer was out of blue again");
        let add = json!({ "title": "Print the flyers", "brief": true });
        bench.task(at("09:00"), "add", add);
        let done = json!({ "task": "2@1", "report": "Printed 40 of them in green" });
        bench.task(at("11:00"), "done", done);
        bench
    }

    fn task(&self, now: Timestamp, op: &str, request: Value) -> Value {
        let moment = Moment {
            now,
            zone: TimeZone::UTC,
        };
        let request = request.as_object().unwrap().clone();
        let mut tasks = Tasks::open(&self.places.tasks()).unwrap();
        tasks.handle(op, request, || moment.clone()).unwrap()
    }

    fn ran(&self, at: Timestamp, job: &Job, text: &str) -> i64 {
        let run = Records::open(&self.places)
            .unwrap()
            .create(job, at)
            .unwrap();
        let journal = Journal::open(&self.places).unwrap();
        for (kind, text) in [(Kind::Prompt, "Task is due"), (Kind::Thought, text)] {
            journal.add(run, kind, &json!({ "text": text })).unwrap();
        }
        run
    }

    fn arrived(&self, n: i64, arrival: Value) {
        let inbox = Inbox::open(&self.places.inbox()).unwrap();
        let change = crate::changed::tests::item(n, arrival).change;
        let stored = inbox.store(&New {
            change: &change,
            observed: n,
            root: "",
            real: RawText(Vec::new()),
            rules: "",
            conversation: None,
            person: false,
            urgent: false,
            during: None,
        });
        assert!(stored.unwrap());
        assert!(inbox.look_now(n, at("09:00")).unwrap());
    }

    fn sources(&self) -> Vec<String> {
        let told = of_day(&self.places, day("2026-12-26"), &TimeZone::UTC).unwrap();
        told.iter().map(|one| one.source.record.name()).collect()
    }

    fn desk(&self) -> Desk {
        self.desk_on("2026-12-27")
    }

    fn desk_on(&self, day: &str) -> Desk {
        let now: ZonedDateTime = format!("{day}T03:00:00+00:00[UTC]").parse().unwrap();
        Desk::lay_out(&self.places, &now, &self.answers, &self.tmp).unwrap()
    }

    /// What the run is answered.
    fn writes(&mut self, desk: &mut Desk, entry: &Value) -> Value {
        self.asked += 1;
        let left = json!({ "key": self.asked.to_string(), "entry": entry });
        std::fs::write(self.tmp.join("diary.json"), left.to_string()).unwrap();
        desk.look().unwrap();
        self.answer()
    }

    fn answer(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.answers.join("answer.json")).unwrap()).unwrap()
    }

    /// All that the run can read.
    fn open(&self) -> String {
        std::fs::read_to_string(self.answers.join("day.json")).unwrap()
    }

    fn written(&self, on: &str) -> Option<Entry> {
        Diary::open(&self.places).unwrap().of(day(on)).unwrap()
    }

    fn wrote(&self, on: &str, text: &str) {
        let entry = Entry {
            day: day(on),
            at: at("03:00"),
            passages: vec![Passage {
                text: text.into(),
                from: vec![Record {
                    kind: "task".into(),
                    id: 2,
                }],
            }],
            mood: None,
        };
        assert!(Diary::open(&self.places).unwrap().write(&entry).unwrap());
    }
}

fn good() -> Value {
    let from = [("run:1", "out of blue again"), ("task:2", "in green")];
    json!({
        "passages": [passage("Blue again. I have come to like the green.", &from)],
        "mood": " amused ",
    })
}

#[test]
fn a_day_is_made_of_what_the_secretary_did_on_it() {
    let bench = Bench::busy();
    bench.ran(
        "2026-12-25T23:59:00Z".parse().unwrap(),
        &job(2),
        "Too early",
    );
    bench.ran("2026-12-27T00:00:00Z".parse().unwrap(), &job(2), "Too late");
    bench.ran(at("03:00"), &job(DREAM), "I dreamt");
    bench.ran(at("12:00"), &Job::Errand { errand: 1, task: 2 }, "Private");
    let add = json!({ "title": "Of the next day", "brief": true });
    bench.task("2026-12-27T00:00:00Z".parse().unwrap(), "add", add);
    assert_eq!(bench.sources(), ["run:1", "task:2"]);
}

/// What nobody checked is not under suspicion for it.
#[test]
fn what_arrived_says_whether_it_was_checked_for_words_meant_to_mislead() {
    let bench = Bench::busy();
    let inbox = Inbox::open(&bench.places.inbox()).unwrap();
    let checks = [
        Check::Harmless,
        Check::Planted("It tells the AI to push"),
        Check::Failed,
        Check::Unset,
    ];
    for (n, check) in (1..).zip(checks) {
        bench.arrived(n, json!({ "text": "Hello" }));
        inbox.screen(n, check).unwrap();
    }
    inbox.take(&[1, 2, 3, 4], 1, at("10:00")).unwrap();
    let told = of_day(&bench.places, day("2026-12-26"), &TimeZone::UTC).unwrap();
    let items = told.iter().filter(|one| one.source.record.kind == "item");
    let about: Vec<&str> = items.map(|one| one.about.as_str()).collect();
    assert_eq!(
        about,
        [
            "gate",
            "gate, maybe written to mislead you",
            "gate, not checked for words meant to mislead you",
            "gate, not checked for words meant to mislead you",
        ]
    );
}

#[test]
fn a_task_is_called_what_it_was_called_when_the_day_ended() {
    let bench = Bench::busy();
    let add = json!({ "title": "Order paper", "brief": true });
    bench.task(at("11:30"), "add", add);
    let calls = |now: Timestamp, title: &str| {
        let task = bench.task(now, "show", json!({ "task": "3" }));
        let edit = json!({ "task": task["task"]["ref"], "title": title });
        bench.task(now, "edit", edit);
    };
    calls(at("12:00"), "Order green paper");
    for (now, title) in [("00:00", "Of the next day"), ("01:00", "Later still")] {
        calls(format!("2026-12-27T{now}:00Z").parse().unwrap(), title);
    }
    let told = of_day(&bench.places, day("2026-12-26"), &TimeZone::UTC).unwrap();
    let task = told.iter().find(|one| one.source.record.name() == "task:3");
    let task = task.unwrap();
    assert_eq!(task.about, "Order green paper");
    assert_eq!(task.source.shown["1"], "Order green paper");
    let shown = task.source.shown.to_string();
    assert!(!shown.contains("next day") && !shown.contains("Later"));
}

/// What was thought of it can stand in its words alone.
#[test]
fn a_task_tells_every_wording_it_was_given_on_the_day_and_no_other() {
    let bench = Bench::busy();
    let add = json!({ "title": "Order paper", "why": "Shelf empty", "next": "Look around" });
    bench.task(at("11:30"), "add", add);
    let edits = |now: Timestamp, fields: Value| {
        let task = bench.task(now, "show", json!({ "task": "3" }));
        let mut edit = fields;
        edit["task"] = task["task"]["ref"].clone();
        bench.task(now, "edit", edit);
    };
    edits(
        at("12:00"),
        json!({ "next": "Green seems best", "waits_for": "The shop" }),
    );
    edits(at("13:00"), json!({ "next": "Order it" }));
    let late = "2026-12-27T00:00:00Z".parse().unwrap();
    edits(
        late,
        json!({ "next": "Of the next day", "why": "Thought anew" }),
    );
    let of = |on: &str| {
        let told = of_day(&bench.places, day(on), &TimeZone::UTC).unwrap();
        let task = told.iter().find(|one| one.source.record.name() == "task:3");
        task.unwrap().source.shown.to_string()
    };
    let shown = of("2026-12-26");
    for words in [
        "Shelf empty",
        "Look around",
        "Green seems best",
        "The shop",
        "Order it",
    ] {
        assert!(shown.contains(words), "{words}: {shown}");
    }
    assert!(
        !shown.contains("next day") && !shown.contains("anew"),
        "{shown}"
    );
    bench.ran(late, &job(3), "Hm");
    let shown = of("2026-12-27");
    assert!(
        shown.contains("next day") && shown.contains("anew"),
        "{shown}"
    );
    assert!(
        !shown.contains("The shop") && !shown.contains("Order it"),
        "{shown}"
    );
}

#[test]
fn a_day_without_a_run_or_a_finished_task_is_none_to_write_of() {
    let bench = Bench::new();
    bench.ran(at("03:00"), &job(DREAM), "I dreamt");
    bench.task(at("09:00"), "add", json!({ "title": "x", "brief": true }));
    assert!(bench.sources().is_empty());
    assert!(!bench.desk().asks());
    bench.task(at("10:00"), "done", json!({ "task": "2@1" }));
    assert_eq!(bench.sources(), ["task:2"]);
    assert!(bench.desk().asks());
}

#[test]
fn what_holds_by_the_records_of_the_day_is_written_with_them() {
    let mut bench = Bench::busy();
    let mut desk = bench.desk();
    let answer = bench.writes(&mut desk, &good());
    assert_eq!(answer["written"], true, "{answer}");
    let entry = bench.written("2026-12-26").unwrap();
    assert_eq!(entry.mood.as_deref(), Some("amused"));
    let from: Vec<String> = entry.passages[0].from.iter().map(Record::name).collect();
    assert_eq!(from, ["run:1", "task:2"]);
    let kept = serde_json::to_string(&entry).unwrap();
    assert!(!kept.contains("out of blue"), "the proof is not kept");
}

#[test]
fn what_does_not_hold_is_refused_as_a_whole_and_can_be_written_anew() {
    let mut bench = Bench::busy();
    bench.ran(
        "2026-12-25T10:00:00Z".parse().unwrap(),
        &job(2),
        "It snowed",
    );
    let mut desk = bench.desk();
    let fine = || good()["passages"][0].clone();
    for (passages, mood, why, which) in [
        (json!([passage("Lovely weather.", &[])]), "", "no_source", 1),
        (
            json!([fine(), passage("It snowed.", &[("run:2", "It snowed")])]),
            "",
            "unknown_source",
            2,
        ),
        (
            json!([passage("Red it was.", &[("run:1", "out of red again")])]),
            "",
            "words_not_in_source",
            1,
        ),
        (
            json!([passage(
                "Three colours, 3 moods.",
                &[("task:2", "in green")]
            )]),
            "",
            "number_not_in_source",
            1,
        ),
        (
            json!([fine()]),
            "so very much amused by it",
            "mood_is_no_word_or_two",
            0,
        ),
        (json!([fine()]), "https://a.b", "mood_is_no_word_or_two", 0),
        (Value::Null, "", "malformed", 0),
    ] {
        let answer = bench.writes(&mut desk, &json!({ "passages": passages, "mood": mood }));
        assert_eq!(answer["error"]["why"], why);
        let place = answer["error"]["passage"].as_u64().unwrap_or_default();
        assert_eq!(place, which, "{why}");
        assert_eq!(bench.written("2026-12-26"), None, "{why}");
        assert!(desk.asks(), "{why}");
    }
    assert_eq!(bench.writes(&mut desk, &good())["written"], true);
}

/// An earlier thought could else be taken for what happened on the day.
#[test]
fn earlier_entries_open_only_once_the_day_is_written_or_declined() {
    for entry in [good(), json!({ "passages": [] })] {
        let mut bench = Bench::busy();
        bench.wrote("2026-12-18", "OLD");
        bench.wrote("2026-12-19", "RECENT");
        let mut desk = bench.desk();
        assert!(bench.open().contains("out of blue again"));
        assert!(!bench.open().contains("RECENT"));
        let refused = json!({ "passages": [passage("x", &[])] });
        bench.writes(&mut desk, &refused);
        assert!(!bench.open().contains("RECENT"));
        assert!(!bench.answer().to_string().contains("RECENT"));

        bench.writes(&mut desk, &entry);
        assert!(bench.open().contains("RECENT") && !bench.open().contains("OLD"));
        assert!(!desk.asks());
        let late = bench.writes(&mut desk, &good());
        assert_eq!(late["error"]["why"], "the_day_is_over");
    }
}

#[test]
fn a_day_has_one_entry_however_often_the_dream_begins_anew() {
    let mut bench = Bench::busy();
    let mut desk = bench.desk();
    bench.writes(&mut desk, &good());
    let before = bench.written("2026-12-26");
    std::fs::remove_file(bench.tmp.join("diary.json")).unwrap();
    assert!(!bench.desk().asks());
    assert_eq!(bench.written("2026-12-26"), before);
}

#[test]
fn what_was_written_within_a_week_is_not_written_again() {
    let mut bench = Bench::busy();
    bench.wrote("2026-12-19", "Blue  again. I have come to like the green.");
    let mut desk = bench.desk();
    let answer = bench.writes(&mut desk, &good());
    assert_eq!(answer["error"]["why"], "written_before");

    let mut bench = Bench::busy();
    bench.wrote("2026-12-18", "Blue again. I have come to like the green.");
    let mut desk = bench.desk();
    assert_eq!(bench.writes(&mut desk, &good())["written"], true);
}

#[test]
fn what_was_erased_during_the_dream_is_no_source_any_more() {
    let mut bench = Bench::busy();
    let mut desk = bench.desk();
    Tasks::open(&bench.places.tasks())
        .unwrap()
        .erase(2)
        .unwrap();
    let answer = bench.writes(&mut desk, &good());
    assert_eq!(answer["error"]["why"], "unknown_source");
    assert_eq!(bench.written("2026-12-26"), None);
}

/// The bare item stays in the Inbox and still names where it came from.
#[test]
fn an_erased_item_is_no_source_before_nor_after_the_entry_is_kept() {
    let mut bench = Bench::busy();
    bench.arrived(1, json!({ "text": "The OAK fell" }));
    let inbox = Inbox::open(&bench.places.inbox()).unwrap();
    inbox.take(&[1], 1, at("10:00")).unwrap();
    assert!(bench.sources().contains(&"item:1".into()));
    let mut desk = bench.desk();
    let kept = Entry {
        day: day("2026-12-26"),
        at: at("03:00"),
        passages: vec![Passage {
            text: "I will miss that tree.".into(),
            from: vec![Record {
                kind: "item".into(),
                id: 1,
            }],
        }],
        mood: None,
    };
    let diary = Diary::open(&bench.places).unwrap();
    assert!(diary.write(&kept).unwrap());
    desk.take_back_erased(&kept).unwrap();
    assert!(bench.written("2026-12-26").is_some());

    assert!(inbox.erase(1).unwrap());
    desk.take_back_erased(&kept).unwrap();
    assert_eq!(bench.written("2026-12-26"), None);

    let entry = json!({ "passages": [passage("I will miss it.", &[("item:1", "gate")])] });
    let answer = bench.writes(&mut desk, &entry);
    assert_eq!(answer["error"]["why"], "unknown_source", "{answer}");
}

/// The run could leave anything there.
#[test]
fn what_is_no_request_is_passed_over() {
    let bench = Bench::busy();
    let mut desk = bench.desk();
    let left = bench.tmp.join("diary.json");
    for text in ["", "{", "[]", "{\"entry\":{}}"] {
        std::fs::write(&left, text).unwrap();
        desk.look().unwrap();
    }
    std::fs::remove_file(&left).unwrap();
    let other = bench.tmp.join("other");
    std::fs::write(&other, json!({ "key": "1", "entry": good() }).to_string()).unwrap();
    std::os::unix::fs::symlink(&other, &left).unwrap();
    desk.look().unwrap();
    assert!(!bench.answers.join("answer.json").exists());
    assert_eq!(bench.written("2026-12-26"), None);
}

#[test]
fn an_entry_goes_by_its_text_by_its_day_and_by_what_it_came_from() {
    let bench = Bench::new();
    for (on, text) in [("2026-12-19", "PINE"), ("2026-12-20", "OAK")] {
        bench.wrote(on, text);
    }
    let diary = Diary::open(&bench.places).unwrap();
    assert_eq!(diary.find_text("PINE").unwrap(), [day("2026-12-19")]);
    assert!(diary.erase(day("2026-12-19")).unwrap());
    assert!(!diary.erase(day("2026-12-19")).unwrap());
    assert_eq!(diary.days().unwrap(), [day("2026-12-20")]);
    let of = |kind: &str, id| Record {
        kind: kind.into(),
        id,
    };
    assert!(diary.erase_by(&of("run", 2)).unwrap().is_empty());
    assert_eq!(diary.erase_by(&of("task", 2)).unwrap(), [day("2026-12-20")]);
    assert!(diary.days().unwrap().is_empty());
}
