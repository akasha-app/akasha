//! What the run that dreams reads of the Journal, and what the person said
//! about when they were asked. Both stay closed to every run, so this one gets
//! a copy of the last day, which goes with the run's temporary folder.

use crate::attention::{Attention, Correction};
use crate::consent::{Consent, Limits};
use crate::error::{Error, Result};
use crate::journal::{Entry, Journal, shown};
use crate::places::{Places, write_anew};
use crate::records::{Job, Records};
use crate::status::about;
use crate::tasks::{Moment, TaskError, Tasks};
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;

/// Where the run that dreams finds its copy. No other run has it.
pub const JOURNAL: &str = "AKASHA_JOURNAL";

#[derive(Debug, Serialize, Deserialize)]
struct Day {
    /// What the person said about when they were asked, with what that was.
    corrections: Vec<Value>,
    pages: Vec<Page>,
}

/// One run of the day.
#[derive(Debug, Serialize, Deserialize)]
struct Page {
    run: i64,
    created: Timestamp,
    about: String,
    entries: Vec<Entry>,
}

/// Whether the job is to dream.
pub fn is(records: &Records, job: &Job) -> Result<bool> {
    let Job::Task { task, .. } = job else {
        return Ok(false);
    };
    Ok(records.dreams()? == Some(*task))
}

/// Writes the copy: what the secretary's runs since the beginning of
/// yesterday left. A whole day was there to read however late the last dream
/// began.
///
/// The crew is left out, since it is not confined: what it read would open
/// to the secretary what its own confinement keeps closed. So are the dreams,
/// which would carry each day on into the next.
pub fn copy(
    places: &Places,
    records: &Records,
    dream: &Job,
    now: &ZonedDateTime,
    path: &Path,
) -> Result<()> {
    let since = now
        .checked_sub(1.day())
        .and_then(|day| day.start_of_day())
        .map_err(|_| Error::Malformed("the clock tells no day".into()))?;
    let journal = Journal::open(places)?;
    let mut pages = Vec::new();
    for run in records.since(since.timestamp())? {
        let left_out = matches!(run.job, Job::Errand { .. });
        if left_out || run.job.subject() == dream.subject() {
            continue;
        }
        let entries = journal.of_run(run.id, 1)?;
        if !entries.is_empty() {
            pages.push(Page {
                run: run.id,
                created: run.created,
                about: about(&run.job),
                entries,
            });
        }
    }
    let corrections = Attention::open(places)?.corrections(since.timestamp())?;
    let corrections = corrections.iter().map(|one| corrected(places, one));
    let corrections = corrections.collect::<Result<_>>()?;
    write_anew(path, &serde_json::to_string(&Day { corrections, pages })?)
}

/// The correction with what it is about, as far as that is still there.
fn corrected(places: &Places, one: &Correction) -> Result<Value> {
    let mut told = json!({ "corrected": one.said, "at": one.at });
    let (kind, name) = one.wait.split_once(':').unwrap_or_default();
    let number = |name: &str| name.parse::<i64>().ok();
    told["about"] = kind.into();
    let by_name = match kind {
        "question" | "report" => name.split_once('.').and_then(|(task, _)| number(task)),
        "action" => {
            let mut consent = Consent::open(places, Limits::default())?;
            let named = name.rsplit_once('@');
            let named = named.and_then(|(id, round)| Some((id, round.parse().ok()?)));
            let asked = match named {
                Some((id, round)) => consent.asked_in(id, round)?,
                None => None,
            };
            asked.and_then(|asked| {
                let action = asked.action;
                let targets = action.targets.into_iter().map(|one| one.name);
                told["action"] = json!({
                    "tool": action.tool,
                    "targets": targets.collect::<Vec<_>>(),
                    "until": action.until,
                });
                number(action.subject.strip_prefix("task:")?)
            })
        }
        "account" => {
            told["account"] = name.into();
            None
        }
        _ => None,
    };
    if let Some(task) = one.task.or(by_name) {
        let report = (kind == "report").then_some(name);
        told["task"] = then(places, task, report, one.seen)?;
    }
    Ok(told)
}

/// What the task, or that report of it, said at that time, or nothing where it
/// was erased.
fn then(places: &Places, task: i64, report: Option<&str>, at: Timestamp) -> Result<Value> {
    let request = json!({ "task": task.to_string(), "log": u32::MAX });
    let Value::Object(request) = request else {
        unreachable!("it was written as one")
    };
    let mut tasks = Tasks::open(&places.tasks())?;
    let shown = match tasks.handle("show", request, Moment::current) {
        Ok(shown) => shown,
        Err(TaskError::UnknownTask) => return Ok(Value::Null),
        Err(error) => return Err(error.into()),
    };
    let is_later = |when| when > at;
    let title = stood(&shown, "title", is_later);
    if let Some(report) = report {
        let told = told(&shown, report, at);
        let field = |name: &str| told.map(|told| &told[name]);
        return Ok(json!({
            "id": task,
            "title": title,
            "report": field("text"),
            "until": field("until"),
            "because": field("because"),
        }));
    }
    let mut asked = shown["log"].as_array().into_iter().flatten();
    let asked = asked.rfind(|entry| entry["event"] == "ask" && !when(entry).is_some_and(is_later));
    Ok(json!({
        "id": task,
        "title": title,
        "question": asked.map(|entry| &entry["text"]),
        "until": stood(&shown, "until", is_later),
        "because": stood(&shown, "because", is_later),
    }))
}

/// The report while it is unread, or what the history keeps of it. An earlier
/// version did not note there which one it was, so it has to be the only one.
fn told<'a>(shown: &'a Value, report: &str, at: Timestamp) -> Option<&'a Value> {
    let mut unread = shown["task"]["unread"].as_array().into_iter().flatten();
    if let Some(unread) = unread.find(|one| one["id"] == report) {
        return Some(unread);
    }
    let log = shown["log"].as_array().into_iter().flatten();
    let told = log.filter(|entry| entry["event"] == "done" && !entry["text"].is_null());
    if let Some(told) = told.clone().find(|entry| entry["report"] == report) {
        return Some(told);
    }
    let is_before = |entry: &&Value| when(entry).is_some_and(|when| when <= at);
    let mut unnamed = told.filter(|entry| entry["report"].is_null() && is_before(entry));
    unnamed.next().filter(|_| unnamed.next().is_none())
}

/// What the field of a task held before the changes that came later. The task
/// is shown with its whole history.
pub(crate) fn stood(shown: &Value, name: &str, is_later: impl Fn(Timestamp) -> bool) -> Value {
    let log = shown["log"].as_array().into_iter().flatten();
    let later = log.filter(|entry| when(entry).is_some_and(&is_later));
    until(shown, name, later).clone()
}

/// What it held until the first of these entries that changed it.
pub(crate) fn until<'a>(
    shown: &'a Value,
    name: &str,
    mut later: impl Iterator<Item = &'a Value>,
) -> &'a Value {
    let replaced = later.find_map(|entry| entry["before"].get(name));
    replaced.unwrap_or(&shown["task"][name])
}

fn when(entry: &Value) -> Option<Timestamp> {
    entry["at"].as_str()?.parse().ok()
}

/// What the copy says about one run, or which runs it holds.
pub fn read(copy: &Path, run: Option<i64>) -> Result<String> {
    let Day { corrections, pages } = serde_json::from_slice(&std::fs::read(copy)?)?;
    let Some(run) = run else {
        let pages = pages.iter();
        let pages = pages.map(|page| format!("{}  {}  {}", page.run, page.created, page.about));
        let corrections = corrections.iter().map(Value::to_string);
        // A name in the list must not control the terminal.
        let bare = |line: String| line.chars().filter(|c| !c.is_control()).collect::<String>();
        let lines: Vec<String> = corrections.chain(pages).map(bare).collect();
        return Ok(match lines.is_empty() {
            true => "Nothing ran.".into(),
            false => lines.join("\n"),
        });
    };
    let page = pages.iter().find(|page| page.run == run);
    let page = page.ok_or(Error::Unknown("run of the day"))?;
    let entries: Vec<String> = page.entries.iter().map(shown).collect();
    Ok(entries.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attention::Corrected;
    use crate::consent::tests::{Studio, post};
    use crate::journal::Kind;

    fn task(task: i64) -> Job {
        Job::Task {
            task,
            hold: "h".into(),
            items: Vec::new(),
        }
    }

    /// A Journal in which each of the jobs said its text at its time.
    fn day(jobs: &[(&str, Job, &str)]) -> (tempfile::TempDir, Places, Records) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let records = Records::open(&places).unwrap();
        records.dream_in(1).unwrap();
        let journal = Journal::open(&places).unwrap();
        for (at, job, text) in jobs {
            let at: ZonedDateTime = at.parse().unwrap();
            let run = records.create(job, at.timestamp()).unwrap();
            journal
                .add(run, Kind::Message, &json!({ "text": text }))
                .unwrap();
        }
        (dir, places, records)
    }

    fn copied(places: &Places, records: &Records, now: &str) -> std::path::PathBuf {
        let path = places.root().join("copy.json");
        copy(places, records, &task(1), &now.parse().unwrap(), &path).unwrap();
        path
    }

    #[test]
    fn a_dream_finds_what_the_secretary_did_since_the_beginning_of_yesterday() {
        let talk = Job::Conversation {
            conversation: "studio/D1/0.5".into(),
            items: vec![1],
            person: true,
            reports: Vec::new(),
        };
        let (_dir, places, records) = day(&[
            ("2026-12-25T23:59:00+09:00[Asia/Tokyo]", task(2), "Too old"),
            (
                "2026-12-26T00:01:00+09:00[Asia/Tokyo]",
                talk,
                "Not that one",
            ),
            ("2026-12-27T01:00:00+09:00[Asia/Tokyo]", task(3), "Dried"),
        ]);
        let path = copied(&places, &records, "2026-12-27T03:00:00+09:00[Asia/Tokyo]");
        let listed = read(&path, None).unwrap();
        let lines: Vec<&str> = listed.lines().collect();
        assert_eq!(lines.len(), 2, "{listed}");
        assert!(lines[0].starts_with("2  ") && lines[0].ends_with("conversation studio/D1/0.5"));
        assert!(lines[1].starts_with("3  ") && lines[1].ends_with("task 3"));
        assert!(read(&path, Some(2)).unwrap().contains("Not that one"));
        assert!(matches!(read(&path, Some(1)), Err(Error::Unknown(_))));
    }

    /// What the person said of when they were asked.
    fn corrects(places: &Places, wait: &str, said: Corrected, seen: &str) {
        let at = "2026-12-26T12:00:00+09:00".parse().unwrap();
        let one = Correction {
            wait: wait.into(),
            task: None,
            said,
            seen: seen.parse().unwrap(),
            at,
        };
        let mut attention = Attention::open(places).unwrap();
        attention.note_corrected(&one).unwrap();
    }

    fn told(path: &Path) -> Vec<Value> {
        let listed = read(path, None).unwrap();
        let lines = listed.lines().filter(|line| line.starts_with('{'));
        lines
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn a_dream_finds_what_did_not_press_as_it_stood_when_the_person_saw_it() {
        let (_dir, places, records) = day(&[]);
        let mut tasks = Tasks::open(&places.tasks()).unwrap();
        let mut handle = |at: &str, op: &str, request: Value| {
            let moment = Moment {
                now: at.parse().unwrap(),
                zone: jiff::tz::TimeZone::UTC,
            };
            let request = request.as_object().unwrap().clone();
            tasks.handle(op, request, || moment.clone()).unwrap()
        };
        let add = json!({ "title": "Flyer", "why": "x", "next": "y" });
        handle("2026-12-26T01:00:00Z", "add", add);
        let ask = json!({
            "task": "1@1", "question": "Blue?",
            "until": "2026-12-26T05:00:00Z", "because": "The printer closes",
        });
        handle("2026-12-26T02:00:00Z", "ask", ask);
        let again = json!({
            "task": "1@2", "question": "Red?",
            "until": "2026-12-28T05:00:00Z", "because": "The fair opens",
        });
        handle("2026-12-26T04:00:00Z", "ask", again);
        let seen = "2026-12-26T03:00:00Z";
        corrects(&places, "question:1.2", Corrected::CanWait, seen);
        corrects(&places, "question:9.1", Corrected::Sooner, seen);

        let path = copied(&places, &records, "2026-12-27T03:00:00+09:00[Asia/Tokyo]");
        let told = told(&path);
        assert_eq!(told.len(), 2);
        assert_eq!(told[0]["corrected"], "can_wait");
        assert_eq!(
            told[0]["task"],
            json!({
                "id": 1, "title": "Flyer", "question": "Blue?",
                "until": "2026-12-26T05:00:00Z", "because": "The printer closes",
            })
        );
        assert_eq!(told[1]["corrected"], "sooner");
        assert_eq!(told[1]["task"], Value::Null, "it was erased");

        let path = copied(&places, &records, "2026-12-28T03:00:00+09:00[Asia/Tokyo]");
        assert_eq!(read(&path, None).unwrap(), "Nothing ran.");
    }

    /// Two of them can wait to be read at once, where the task repeats.
    #[test]
    fn a_dream_finds_the_report_that_did_not_press_with_its_own_deadline() {
        let (_dir, places, records) = day(&[]);
        let mut tasks = Tasks::open(&places.tasks()).unwrap();
        let mut handle = |at: &str, op: &str, request: Value| {
            let moment = Moment {
                now: at.parse().unwrap(),
                zone: jiff::tz::TimeZone::UTC,
            };
            let request = request.as_object().unwrap().clone();
            tasks.handle(op, request, || moment.clone()).unwrap()
        };
        let add = json!({
            "title": "Flyer", "why": "x", "next": "y",
            "at": "2026-12-26T01:05:00Z", "every": "day",
        });
        let mut task = handle("2026-12-26T01:00:00Z", "add", add);
        for (at, report, until) in [
            (
                "2026-12-26T01:10:00Z",
                "Blue ran out",
                "2026-12-26T05:00:00Z",
            ),
            (
                "2026-12-26T02:10:00Z",
                "Red ran out",
                "2026-12-28T05:00:00Z",
            ),
        ] {
            let done = json!({
                "task": task["task"]["ref"], "report": report,
                "until": until, "because": format!("{report} today"),
            });
            task = handle(at, "done", done);
        }
        let first = task["task"]["unread"][0]["id"].as_str().unwrap();
        let wait = format!("report:{first}");
        let read = json!({ "report": first }).as_object().unwrap().clone();
        corrects(&places, &wait, Corrected::CanWait, "2026-12-26T03:00:00Z");

        let blue = json!({
            "id": 1, "title": "Flyer", "report": "Blue ran out",
            "until": "2026-12-26T05:00:00Z", "because": "Blue ran out today",
        });
        let now = "2026-12-27T03:00:00+09:00[Asia/Tokyo]";
        assert_eq!(told(&copied(&places, &records, now))[0]["task"], blue);

        // An earlier version did not note which report it was.
        let db = rusqlite::Connection::open(places.tasks().join("task.sqlite3")).unwrap();
        let sql = "UPDATE log SET entry=json_remove(entry,'$.report')";
        assert!(db.execute(sql, []).unwrap() > 0);
        assert_eq!(told(&copied(&places, &records, now))[0]["task"], blue);
        tasks.handle("read", read, Moment::current).unwrap();
        let unknown = told(&copied(&places, &records, now));
        let unknown = &unknown[0]["task"];
        assert_eq!(unknown["report"], Value::Null, "it can be either of them");
    }

    #[test]
    fn a_dream_finds_the_action_of_the_round_the_person_was_asked_in() {
        let (_dir, places, records) = day(&[]);
        let mut consent = Consent::open(&places, Limits::default()).unwrap();
        let seen = "2026-12-26T03:00:00Z";
        for (round, place) in [(1, "#proofs"), (2, "#lobby")] {
            let mut action = post("a");
            action.round = round;
            action.targets[0].name = place.into();
            let now = seen.parse().unwrap();
            consent.ask(&action, &Studio::default(), now).unwrap();
        }
        corrects(&places, "action:a@1", Corrected::CanWait, seen);
        corrects(&places, "action:a@7", Corrected::Sooner, seen);

        let path = copied(&places, &records, "2026-12-27T03:00:00+09:00[Asia/Tokyo]");
        let told = told(&path);
        assert_eq!(told[0]["action"]["targets"], json!(["#proofs"]));
        assert_eq!(told[1].get("action"), None, "nobody knows what it was");
    }

    /// What the crew read lies outside of what the secretary may.
    #[test]
    fn a_dream_finds_neither_what_the_crew_did_nor_an_earlier_dream() {
        let errand = Job::Errand { errand: 1, task: 2 };
        let (_dir, places, records) = day(&[
            ("2026-12-26T10:00:00+09:00[Asia/Tokyo]", errand, "PRIVATE"),
            ("2026-12-26T03:00:00+09:00[Asia/Tokyo]", task(1), "DREAMT"),
        ]);
        let path = copied(&places, &records, "2026-12-27T03:00:00+09:00[Asia/Tokyo]");
        assert_eq!(read(&path, None).unwrap(), "Nothing ran.");
        assert!(read(&path, Some(1)).is_err());
        let copy = std::fs::read_to_string(&path).unwrap();
        assert!(!copy.contains("PRIVATE") && !copy.contains("DREAMT"));
    }

    #[test]
    fn only_the_task_akasha_added_to_dream_is_a_dream() {
        let (_dir, _places, records) = day(&[]);
        assert!(is(&records, &task(1)).unwrap());
        assert!(!is(&records, &task(2)).unwrap());
        let errand = Job::Errand { errand: 1, task: 1 };
        assert!(!is(&records, &errand).unwrap());
    }
}
