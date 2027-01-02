use super::*;
use crate::records::{Ended, Outcome};
use crate::reports::{Kind, Reports};
use jiff::SignedDuration;
use jiff::tz::TimeZone;

impl Site {
    /// Writes one that is planned for now from the tasks that were done and the
    /// things that wait. Returns its number.
    fn reports(&self, kind: Kind, waits: &[&str]) -> i64 {
        let now = Timestamp::now();
        let mut tasks = Tasks::open(&self.page.places.tasks()).unwrap();
        let planned = [(2, now + SignedDuration::from_hours(24 * 9))];
        let facts = crate::reports::Facts {
            done: tasks.done_since(Timestamp::UNIX_EPOCH).unwrap(),
            waits: waits.iter().map(|one| (*one).to_owned()).collect(),
            planned: planned.into(),
            ..Default::default()
        };
        let mut reports = Reports::open(&self.page.places).unwrap();
        let written = reports.write(kind, now, &facts, now, &TimeZone::system());
        written.unwrap().expect("worth it")
    }

    fn done(&self, title: &str, report: &str) {
        let added = self.tasks("add", json!({ "title": title, "brief": true }));
        let done = json!({ "task": added["task"]["ref"], "report": report });
        self.tasks("done", done);
    }

    fn sends(&self, token: &str, path: &str, fields: &str) -> Reply {
        let form = format!("proof={}&{fields}", proof(token));
        self.ask(HERE, token, path, Some(&form))
    }
}

fn today() -> String {
    let now = Timestamp::now().to_zoned_datetime(TimeZone::system());
    now.date().to_string()
}

#[test]
fn a_report_and_a_daily_report_name_what_they_tell_of() {
    let site = Site::new();
    let token = site.enter();
    site.done("Count <b>", "Two crates.");
    let add = json!({ "title": "Order paper", "why": "x", "next": "y" });
    site.tasks("add", add);
    let ask = json!({ "task": "2@1", "question": "Blue?" });
    site.tasks("ask", ask);
    let question = site.desk(&token)["asking"][0]["wait"].clone();
    let report = site.reports(Kind::Report, &[question.as_str().unwrap()]);
    let daily = site.reports(Kind::Daily, &[]);

    let told = site.told(&token, "briefs");
    let briefs = told["briefs"].as_array().unwrap();
    let ids: Vec<&Value> = briefs.iter().map(|one| &one["id"]).collect();
    assert_eq!(ids, [daily, report], "the newest first");
    let [daily, report] = &briefs[..] else {
        unreachable!()
    };
    assert_eq!(
        (&daily["kind"], &report["kind"]),
        (&json!("daily"), &json!("report"))
    );
    assert_eq!(report["ended"], json!([1]));
    assert_eq!(report["waits"], json!([question]));
    assert_eq!(
        (&report["carried"], &report["plan"]),
        (&json!([]), &Value::Null)
    );
    assert_eq!(
        (&report["by"], &report["read"]),
        (&json!("records"), &json!(false))
    );
    assert_eq!(told["tasks"]["1"], "Count <b>");
    let plan = &daily["plan"];
    assert_eq!(plan["done"][0]["words"], "Count <b>");
    assert_eq!(plan["done"][0]["seen"], false);
    assert_eq!(plan["ahead"][0]["words"], "Order paper");
    assert_eq!(plan["ahead"][0]["task"], 2);
    assert_eq!(daily["waits"], json!([]));
}

#[test]
fn what_the_secretary_says_to_a_report_names_what_it_rests_on() {
    let site = Site::new();
    let token = site.enter();
    site.done("Count", "Two crates.");
    let id = site.reports(Kind::Report, &[]);
    let told = || site.told(&token, "briefs")["briefs"][0].take();
    let to_come = told();
    assert_eq!(
        (&to_come["by"], &to_come["unwritten"]),
        (&json!("records"), &json!("to_come"))
    );
    assert_eq!(to_come["passages"], json!([]));
    let from = json!([{ "kind": "task", "id": 1 }]);
    let said = json!([{ "text": "Two *crates*.", "from": from }]);
    let reports = Reports::open(&site.page.places).unwrap();
    let passages: Vec<crate::words::Passage> = serde_json::from_value(said).unwrap();
    reports.word(id, Ok(&passages)).unwrap();
    let worded = told();
    assert_eq!(
        (&worded["by"], &worded["unwritten"]),
        (&json!("secretary"), &Value::Null)
    );
    let passage = &worded["passages"][0];
    assert_eq!(
        (&passage["text"], &passage["from"]),
        (&json!("Two *crates*."), &from)
    );
    assert!(
        passage["html"]
            .as_str()
            .unwrap()
            .contains("<em>crates</em>")
    );
    assert!(reports.erase(id).unwrap());
    let erased = told();
    assert_eq!(
        (&erased["by"], &erased["unwritten"]),
        (&json!("records"), &Value::Null)
    );
}

#[test]
fn what_was_erased_is_gone_from_the_reports() {
    let site = Site::new();
    let token = site.enter();
    site.done("A secret", "Two crates.");
    site.done("Count", "Three.");
    site.reports(Kind::Daily, &[]);
    let mut tasks = Tasks::open(&site.page.places.tasks()).unwrap();
    assert!(tasks.erase(1).unwrap());
    let reply = site.get(&token, "/api/briefs").body;
    assert!(reply.contains("Count") && !reply.contains("A secret"));
    let plan = site.told(&token, "briefs")["briefs"][0]["plan"].take();
    assert_eq!(plan["done"].as_array().unwrap().len(), 1);
}

#[test]
fn who_read_a_report_read_what_it_tells_of() {
    let site = Site::new();
    let token = site.enter();
    site.done("Count", "Two crates.");
    let id = site.reports(Kind::Report, &[]);
    site.done("Dust", "Done.");
    assert_eq!(site.desk(&token)["reports"].as_array().unwrap().len(), 2);
    for _ in 0..2 {
        let reply = site.sends(&token, "/reports", &format!("do=read&report={id}"));
        assert_eq!(reply.to.as_deref(), Some("/"));
    }
    assert_eq!(site.told(&token, "briefs")["briefs"][0]["read"], true);
    let left = site.desk(&token)["reports"].take();
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["title"], "Dust", "it came later");
    for wrong in ["do=read&report=99", "do=read&report=x", "do=burn&report=1"] {
        assert!(
            site.sends(&token, "/reports", wrong)
                .status
                .is_client_error()
        );
    }
}

#[test]
fn a_day_shows_its_reports_and_what_was_done() {
    let site = Site::new();
    let token = site.enter();
    site.done("Count", "Two crates.");
    site.reports(Kind::Report, &[]);
    let job = Job::Conversation {
        conversation: "studio/C1/1.5".into(),
        items: Vec::new(),
        person: false,
        reports: Vec::new(),
    };
    let records = Records::open(&site.page.places).unwrap();
    let run = records.create(&job, Timestamp::now()).unwrap();
    let day = site.told(&token, &format!("day/{}", today()));
    assert_eq!(day["briefs"].as_array().unwrap().len(), 1);
    assert_eq!(day["done"][0]["task"], 1);
    assert_eq!(day["runs"][0]["run"], run);
    assert_eq!(day["sent"], json!([]));
    assert_eq!(day["tasks"]["1"], "Count");

    let before = site.told(&token, "day/2026-12-24");
    for of in ["briefs", "done", "arrived", "runs", "sent"] {
        assert_eq!(before[of], json!([]), "{of}");
    }
    for wrong in ["day", "day/x", "day/2026-13-01", "day/1"] {
        let reply = site.get(&token, &format!("/api/{wrong}"));
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{wrong}");
    }
}

#[test]
fn a_report_comes_with_what_was_recorded_in_its_time() {
    let site = Site::new();
    let token = site.enter();
    // A report tells the time in whole seconds.
    let now = Timestamp::from_second(Timestamp::now().as_second()).unwrap();
    let ago = |minutes: i64| now - SignedDuration::from_mins(minutes);
    let run = |at: Timestamp| {
        let records = Records::open(&site.page.places).unwrap();
        let job = Job::Conversation {
            conversation: "studio/C1/1.5".into(),
            items: Vec::new(),
            person: false,
            reports: Vec::new(),
        };
        let id = records.create(&job, at).unwrap();
        let ended = Ended::with(Outcome::Finished);
        records.end(id, &ended, at).unwrap();
        id
    };
    let (early, late) = (run(ago(60)), run(ago(30)));
    let facts = crate::reports::Facts {
        waits: vec!["question:1".into()],
        ..Default::default()
    };
    let mut reports = Reports::open(&site.page.places).unwrap();
    let mut write = |at: Timestamp, facts: &crate::reports::Facts| {
        let written = reports.write(Kind::Report, at, facts, at, &TimeZone::UTC);
        written.unwrap().expect("worth it")
    };
    let first = write(ago(60), &facts);
    site.done("Dust", "Done.");
    let second = site.reports(Kind::Report, &[]);
    let rests_on = crate::words::Record {
        kind: "task".into(),
        id: 1,
    };
    let said = crate::words::Passage {
        text: "All is well.".into(),
        from: vec![rests_on],
    };
    reports.word(first, Ok(&[said])).unwrap();

    let told = |id: i64| site.told(&token, &format!("briefs/{id}"));
    let titles = |told: &Value| {
        let done = told["done"].as_array().unwrap().iter();
        done.map(|one| one["task"].clone()).collect::<Vec<_>>()
    };
    let (one, other) = (told(first), told(second));
    assert_eq!(one["briefs"][0]["id"], first);
    assert_eq!((titles(&one), titles(&other)), (vec![], vec![json!(1)]));
    assert_eq!(
        (&one["runs"][0]["run"], &other["runs"][0]["run"]),
        (&json!(early), &json!(late))
    );
    assert_eq!(other["runs"].as_array().unwrap().len(), 1);
    assert_eq!(
        one["tasks"]["1"], "Dust",
        "a word of the secretary rests on it"
    );
    assert_eq!(other["tasks"]["1"], "Dust");
    assert_eq!(other["arrived"], json!([]));
    assert_eq!(one["after"], Value::Null, "there is a later one");
    assert_eq!(other["after"], json!({ "done": 0, "arrived": 0 }));
    for gone in ["briefs/99", "briefs/x"] {
        let reply = site.get(&token, &format!("/api/{gone}"));
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{gone}");
    }
}

#[test]
fn a_moment_is_told_by_the_report_it_ends_and_by_the_first_one_it_begins() {
    let site = Site::new();
    let token = site.enter();
    let records = Records::open(&site.page.places).unwrap();
    let mut reports = Reports::open(&site.page.places).unwrap();
    let mut write = |at: Timestamp| {
        let facts = crate::reports::Facts {
            waits: vec![format!("question:{at}")],
            ..Default::default()
        };
        let written = reports.write(Kind::Report, at, &facts, at, &TimeZone::UTC);
        written.unwrap().expect("worth it")
    };
    let at = |hour: i64| {
        let midnight = "2027-01-02T00:00:00Z".parse::<Timestamp>().unwrap();
        midnight + SignedDuration::from_hours(hour)
    };
    let (first, second) = (write(at(8)), write(at(12)));
    let job = Job::Conversation {
        conversation: "studio/C1/1.5".into(),
        items: Vec::new(),
        person: false,
        reports: Vec::new(),
    };
    let [midnight, morning] = [0, 8].map(|hour| {
        let id = records.create(&job, at(hour)).unwrap();
        let ended = Ended::with(Outcome::Finished);
        records.end(id, &ended, at(hour)).unwrap();
        id
    });
    let runs = |id: i64| {
        let told = site.told(&token, &format!("briefs/{id}"))["runs"].take();
        let told = told.as_array().unwrap().iter();
        told.map(|run| run["run"].as_i64().unwrap())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(runs(first), [midnight, morning].into());
    assert_eq!(runs(second), [].into());
}

#[test]
fn the_times_of_the_reports_are_changed_on_the_page() {
    let site = Site::new();
    let token = site.enter();
    let times = || site.told(&token, "settings")["times"].take();
    let before = times();
    assert_eq!(before["report"], json!(["08:30", "12:30", "18:00"]));
    assert_eq!(before["daily"], json!(["21:00"]));
    assert_eq!(before["writable"], true);
    let version = before["version"].as_str().unwrap();
    let set = |fields: &str| {
        let fields = format!("{fields}&version={version}");
        site.sends(&token, "/settings/times", &fields)
    };
    for wrong in ["report=25:00", "report=8:00", "daily="] {
        assert_eq!(set(wrong).status, StatusCode::BAD_REQUEST, "{wrong}");
    }
    assert_eq!(times(), before);
    let reply = set("daily=22:00&daily=12:00&daily=22:00");
    assert_eq!(reply.to.as_deref(), Some("/settings"));
    let after = times();
    assert_eq!(after["report"], json!([]), "none was sent");
    assert_eq!(after["daily"], json!(["12:00", "22:00"]));
    // It is not that version any more.
    assert_eq!(set("report=07:00").status, StatusCode::NOT_FOUND);
    assert_eq!(times(), after);
    let next = site.told(&token, "briefs")["next"].take();
    let next = next.as_array().unwrap();
    assert!(!next.is_empty() && next.iter().all(|one| one["kind"] == "daily"));
}

#[test]
fn all_that_waits_on_the_desk_goes_by_the_name_it_is_set_aside_by() {
    let site = Site::new();
    let token = site.enter();
    site.done("Count", "Two crates.");
    let desk = site.desk(&token);
    let report = desk["reports"][0]["id"].as_str().unwrap();
    assert_eq!(desk["reports"][0]["wait"], format!("report:{report}"));
}

#[test]
fn what_a_report_asked_too_late_is_kept_for_the_secretary() {
    let site = Site::new();
    let token = site.enter();
    let add = json!({ "title": "Order paper", "why": "x", "next": "y" });
    site.tasks("add", add);
    site.tasks("ask", json!({ "task": "1@1", "question": "Blue?" }));
    let question = site.desk(&token)["asking"][0]["wait"].clone();
    let question = question.as_str().unwrap();
    let report = site.reports(Kind::Report, &[question]);
    let corrects = |report: i64, wait: &str| {
        let form = format!("do=sooner&report={report}&wait={wait}");
        site.sends(&token, "/reports", &form).status
    };
    assert!(corrects(report, question).is_redirection());
    for (report, wait) in [(report, "question:9.9"), (report + 1, question)] {
        assert!(corrects(report, wait).is_client_error());
    }
    let attention = crate::attention::Attention::open(&site.page.places).unwrap();
    let kept = attention.corrections(Timestamp::UNIX_EPOCH).unwrap();
    let kept: Vec<_> = kept
        .iter()
        .map(|one| (one.wait.as_str(), one.task))
        .collect();
    assert_eq!(kept, [(question, Some(1))]);
}

/// Its question is gone with the errand by then.
#[test]
fn a_question_of_the_crew_that_came_too_late_is_kept_with_its_task() {
    let site = Site::new();
    let token = site.enter();
    site.tasks("add", json!({ "title": "Count", "brief": true }));
    let written = {
        let now = Timestamp::now();
        let facts = crate::reports::Facts {
            waits: vec!["crew:7".into(), "crew:8".into()],
            tasks: [("crew:7".to_owned(), 1)].into(),
            ..Default::default()
        };
        let mut reports = Reports::open(&site.page.places).unwrap();
        let written = reports.write(Kind::Report, now, &facts, now, &TimeZone::system());
        written.unwrap().unwrap()
    };
    for wait in ["crew:7", "crew:8"] {
        let form = format!("do=sooner&report={written}&wait={wait}");
        assert!(
            site.sends(&token, "/reports", &form)
                .status
                .is_redirection()
        );
    }
    let attention = crate::attention::Attention::open(&site.page.places).unwrap();
    let kept = attention.corrections(Timestamp::UNIX_EPOCH).unwrap();
    let kept: Vec<_> = kept.iter().map(|one| one.task).collect();
    assert_eq!(kept, [Some(1), None]);
}

#[test]
fn the_diary_of_a_day_names_what_each_thought_came_from() {
    let site = Site::new();
    let token = site.enter();
    assert_eq!(site.told(&token, "briefs")["diary"], json!([]));
    let from = json!([{ "kind": "run", "id": 3 }]);
    let entry = json!({
        "day": "2026-12-26", "at": Timestamp::UNIX_EPOCH, "mood": "amused",
        "passages": [{ "text": "So *green*.", "from": from }],
    });
    let entry = serde_json::from_value(entry).unwrap();
    let diary = crate::diary::Diary::open(&site.page.places).unwrap();
    assert!(diary.write(&entry).unwrap());
    assert_eq!(site.told(&token, "briefs")["diary"], json!(["2026-12-26"]));
    let told = site.told(&token, "diary/2026-12-26");
    assert_eq!(told["mood"], "amused");
    let passage = &told["passages"][0];
    assert_eq!(
        (&passage["text"], &passage["from"]),
        (&json!("So *green*."), &from)
    );
    assert!(passage["html"].as_str().unwrap().contains("<em>green</em>"));
    let empty = json!({ "passages": [], "mood": null });
    assert_eq!(site.told(&token, "diary/2026-12-25"), empty);
    let wrong = site.ask(HERE, &token, "/api/diary/soon", None).status;
    assert!(wrong.is_client_error());
}

#[test]
fn a_task_is_told_of_as_it_was_when_the_report_was_written() {
    let site = Site::new();
    let token = site.enter();
    site.done("Dust", "Done.");
    let hour = SignedDuration::from_hours(1);
    let told = |until: Timestamp| site.told(&token, &format!("tasks/1?until={until}"));
    let (before, after) = (told(Timestamp::now() - hour), told(Timestamp::now() + hour));
    assert_eq!(
        (&before["report"], &before["log"]),
        (&Value::Null, &json!([]))
    );
    assert_eq!(after["report"]["text"], "Done.");
    assert_eq!(after["log"].as_array().unwrap().len(), 2);
}
