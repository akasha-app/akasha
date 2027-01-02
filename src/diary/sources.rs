//! The records of one day, which is all that day's entry can rest on.

use crate::dream::{stood, until};
use crate::error::Result;
use crate::inbox::Inbox;
use crate::journal::{Journal, Kind, shown_words};
use crate::places::Places;
use crate::records::{Job, Records};
use crate::reports::Reports;
use crate::status::about;
use crate::tasks::{Moment, TaskError, Tasks};
use crate::words::{Record, Source};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A record of the day with a line that tells it from the others.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Told {
    #[serde(flatten)]
    pub source: Source,
    pub about: String,
}

/// What the secretary did and saw on the day. The crew is left out, as it is
/// from the copy of the Journal, and so are the dreams, with which a diary
/// would go on about itself. Nothing where no run and no finished task is among
/// it: then there is nothing to think of.
pub fn of_day(places: &Places, day: Date, zone: &TimeZone) -> Result<Vec<Told>> {
    let Some((from, to)) = span(day, zone) else {
        return Ok(Vec::new());
    };
    let is_within = |at: Timestamp| from <= at && at < to;
    let records = Records::open(places)?;
    let dream = records.dreams()?;
    let is_dream = |task: i64| Some(task) == dream;
    let (journal, inbox) = (Journal::open(places)?, Inbox::open(&places.inbox())?);
    let mut told = Vec::new();
    let mut items = Vec::new();
    for run in records.since(from)? {
        let is_left_out = match &run.job {
            Job::Errand { .. } => true,
            Job::Task { task, .. } => is_dream(*task),
            _ => false,
        };
        if is_left_out || !is_within(run.created) {
            continue;
        }
        let said = journal.of_run(run.id, 1)?.into_iter();
        // What Akasha itself says stands in every run.
        let said = said.filter(|entry| {
            !matches!(
                entry.kind,
                Kind::Prompt | Kind::Usage | Kind::End | Kind::Host
            )
        });
        let said: Vec<String> = said.map(|entry| shown_words(&entry)).collect();
        if !said.is_empty() {
            told.push(one("run", run.id, about(&run.job), said));
        }
        for item in inbox.of_run(run.id)? {
            // The name of an erased one still stands there.
            if item.change.is_bare() {
                continue;
            }
            let mut said = Vec::new();
            texts(&serde_json::to_value(&item.change)?, &mut said);
            let mark = match (&item.planted, item.unchecked) {
                (Some(_), _) => ", maybe written to mislead you",
                (None, Some(_)) => ", not checked for words meant to mislead you",
                (None, None) => "",
            };
            let about = format!("{}{mark}", item.change.source);
            items.push(one("item", item.n, about, said));
        }
    }
    let mut tasks = Tasks::open(&places.tasks())?;
    let done = tasks.done_since(from)?;
    let is_done = |(task, at): &(i64, Timestamp)| is_within(*at) && !is_dream(*task);
    if told.is_empty() && !done.iter().any(is_done) {
        return Ok(Vec::new());
    }
    for task in tasks.changed_within(from, to)? {
        if is_dream(task) {
            continue;
        }
        if let Some(shown) = of_task(&mut tasks, task, (from, to))? {
            told.push(shown);
        }
    }
    for report in Reports::open(places)?.planned_within(from, to)? {
        let said = report.passages.into_iter().flatten().map(|one| one.text);
        let said: Vec<String> = said.collect();
        if !said.is_empty() {
            told.push(one("report", report.id, report.kind.name().into(), said));
        }
    }
    told.extend(items);
    Ok(told)
}

fn span(day: Date, zone: &TimeZone) -> Option<(Timestamp, Timestamp)> {
    let begins = |day: Date| {
        let midnight = day.to_zoned_datetime(zone.clone()).ok()?;
        Some(midnight.timestamp())
    };
    Some((begins(day)?, begins(day.tomorrow().ok()?)?))
}

/// What the task was called in the end, and what was written into it on the day.
fn of_task(
    tasks: &mut Tasks,
    task: i64,
    (from, to): (Timestamp, Timestamp),
) -> Result<Option<Told>> {
    let request = json!({ "task": task.to_string(), "log": u32::MAX });
    let request = request.as_object().cloned().unwrap_or_default();
    let shown = match tasks.handle("show", request, Moment::current) {
        Ok(shown) => shown,
        // It was erased since.
        Err(TaskError::UnknownTask) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let title = stood(&shown, "title", |at| at >= to);
    let title = title.as_str().unwrap_or_default();
    let mut said = vec![title.to_owned()];
    let log = shown["log"].as_array().map_or(&[][..], Vec::as_slice);
    for (entry, later) in log.iter().zip(1..) {
        let at = entry["at"].as_str().and_then(|at| at.parse().ok());
        if !at.is_some_and(|at| from <= at && at < to) {
            continue;
        }
        let words = ["at", "text", "note", "because"];
        let words = words.iter().filter_map(|name| entry[*name].as_str());
        said.extend(words.map(String::from));
        // The history keeps only what was replaced.
        let is_new = entry["event"] == "add";
        let wording = ["why", "next", "waits_for"].into_iter();
        let wording = wording.filter(|name| is_new || entry["before"].get(name).is_some());
        let wording = wording.filter_map(|name| until(&shown, name, log[later..].iter()).as_str());
        said.extend(wording.map(String::from));
    }
    Ok(Some(one("task", task, title.into(), said)))
}

fn one(kind: &str, id: i64, about: String, said: Vec<String>) -> Told {
    let said = said.into_iter().filter(|text| !text.is_empty());
    let said = said.zip(1..).map(|(text, n)| (n.to_string(), text.into()));
    Told {
        source: Source {
            record: Record {
                kind: kind.into(),
                id,
            },
            shown: Value::Object(said.collect::<Map<_, _>>()),
        },
        about,
    }
}

fn texts(of: &Value, into: &mut Vec<String>) {
    match of {
        Value::String(text) => into.push(text.clone()),
        Value::Array(all) => all.iter().for_each(|one| texts(one, into)),
        Value::Object(all) => all.values().for_each(|one| texts(one, into)),
        _ => {}
    }
}
