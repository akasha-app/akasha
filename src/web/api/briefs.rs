//! What cannot wait, what the person set aside, and the reports.

use super::Names;
use super::records::listed;
use crate::attention::{Aside, Attention, Corrected, Correction, Found, Waits};
use crate::crew::Crew;
use crate::diary::Diary;
use crate::error::{Error, Result};
use crate::markdown;
use crate::records::Records;
use crate::reports::{self, Kind, Reports, Step, Written};
use crate::status::Shown;
use crate::tasks::Tasks;
use crate::web::{Reply, Visit};
use crate::words::Passage;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde_json::{Map, Value, json};

/// How many of the reports a page is told of besides those nobody read.
const LATEST: u32 = 20;
/// Among how many of the latest actions those of a day are looked for.
const SENT: usize = 1000;

impl Visit<'_> {
    pub(super) fn briefs(&self) -> Result<Value> {
        let now = Timestamp::now();
        let view = self
            .attention()?
            .view(&self.waits(now)?, now, self.soon(now))?;
        let next = reports::upcoming(&self.config.reports, now, &TimeZone::system());
        let next = next
            .iter()
            .map(|(kind, at)| json!({ "kind": kind, "planned": at }));
        let mut told = json!({
            "urgent": { "at": now, "waits": view.urgent },
            "later": view.later,
            "next": next.collect::<Vec<_>>(),
            "diary": Diary::open(&self.page.places)?.days()?,
        });
        self.tell_reports(
            &self.written()?.listed(LATEST)?,
            Names::default(),
            &mut told,
        )?;
        Ok(told)
    }

    /// Adds the reports with the names of what they, and `names`, speak of.
    fn tell_reports(&self, of: &[Written], mut names: Names, told: &mut Value) -> Result<()> {
        for one in of {
            let body = &one.body;
            let steps = body.done.iter().chain(&body.tomorrow).chain(&body.ahead);
            names.tasks.extend(steps.map(|step| step.task));
            let said = one.passages.iter().flatten();
            let rests_on = said.flat_map(|passage| &passage.from);
            let tasks = rests_on.filter(|record| record.kind == "task");
            names.tasks.extend(tasks.map(|record| record.id));
        }
        self.tell_names(names, told)?;
        let titles = told["tasks"].as_object().cloned().unwrap_or_default();
        told["briefs"] = of.iter().map(|one| brief(one, &titles)).collect();
        Ok(())
    }

    /// What the secretary wrote for itself of a day, which can be nothing.
    pub(super) fn diary(&self, day: &str) -> Result<Value> {
        let day: Date = day.parse().map_err(|_| Error::Unknown("page"))?;
        let entry = Diary::open(&self.page.places)?.of(day)?;
        let (said, mood) = entry.map_or_else(Default::default, |one| (one.passages, one.mood));
        Ok(json!({ "passages": passages(&said), "mood": mood }))
    }

    /// One report, with what was recorded in the time it tells of.
    pub(super) fn one_brief(&self, id: i64) -> Result<Value> {
        let written = self.written()?;
        let report = written.one(id)?.ok_or(Error::Unknown("report"))?;
        // It tells of what came after the one before it, up to itself.
        let just_after = |at: Timestamp| at + SignedDuration::from_millis(1);
        let from = match written.goes_on(&report)? {
            true => just_after(report.since),
            false => report.since,
        };
        let to = just_after(report.at);
        let (mut told, names) = self.recorded(from, to)?;
        // What was done in the second of the one before it is in only one of them.
        let done = report.body.done.iter();
        told["done"] = done
            .map(|step| json!({ "task": step.task, "at": step.at }))
            .collect();
        let last = written.last(Kind::Report)?;
        if last.is_some_and(|last| last.id == id) {
            told["after"] = self.came_since(report.at)?;
        }
        self.tell_reports(&[report], names, &mut told)?;
        Ok(told)
    }

    /// How much the next report has to tell of so far.
    fn came_since(&self, at: Timestamp) -> Result<Value> {
        let places = &self.page.places;
        let dream = Records::open(places)?.dreams()?;
        let mut done = Tasks::open(&places.tasks())?.done_since(at)?;
        done.retain(|(task, then)| *then > at && Some(*task) != dream);
        let from = at + SignedDuration::from_millis(1);
        let arrived = self.inbox()?.arrived(from, Timestamp::MAX)?;
        Ok(json!({ "done": done.len(), "arrived": arrived.len() }))
    }

    /// What was on a day: its reports and what was recorded.
    pub(super) fn day(&self, day: &str) -> Result<Value> {
        let unknown = |_| Error::Unknown("page");
        let date: Date = day.parse().map_err(unknown)?;
        let begins = |date: Date| {
            let midnight = date.to_zoned_datetime(TimeZone::system());
            midnight.map(|at| at.timestamp()).map_err(unknown)
        };
        let (from, to) = (begins(date)?, begins(date.tomorrow().map_err(unknown)?)?);
        let (mut told, names) = self.recorded(from, to)?;
        told["date"] = json!(date);
        let reports = self.written()?.planned_within(from, to)?;
        self.tell_reports(&reports, names, &mut told)?;
        Ok(told)
    }

    /// The tasks that were done from `from` on and before `to`, what arrived and
    /// left then, and the runs under way.
    fn recorded(&self, from: Timestamp, to: Timestamp) -> Result<(Value, Names)> {
        let is_within = |at: Timestamp| from <= at && at < to;
        let places = &self.page.places;
        let records = Records::open(places)?;
        let dream = records.dreams()?;
        let mut done = Tasks::open(&places.tasks())?.done_since(from)?;
        done.retain(|(task, at)| is_within(*at) && Some(*task) != dream);
        let runs = records.between(from, to)?;
        let runs: Vec<Shown> = runs.into_iter().map(Into::into).collect();
        let mut names = Names::default();
        runs.iter().for_each(|run| names.add(&run.job));
        names.tasks.extend(done.iter().map(|(task, _)| task));
        let sent = match self.has_gate() {
            true => self.page.outside.calls(SENT)?,
            false => Vec::new(),
        };
        let sent = sent.iter().filter(|view| is_within(view.updated));
        let done = done.iter();
        let arrived = self.inbox()?.arrived(from, to)?;
        names
            .tasks
            .extend(arrived.iter().filter_map(|item| item.task));
        let told = json!({
            "done": done.map(|(task, at)| json!({ "task": task, "at": at })).collect::<Vec<_>>(),
            "arrived": arrived.iter().map(listed).collect::<Vec<_>>(),
            "sent": self.told_calls(sent)?,
            "runs": runs,
        });
        Ok((told, names))
    }

    /// The person read a report, and with it those of the tasks it tells of.
    pub(in crate::web) fn read_report(&self, id: i64, now: Timestamp) -> Result<Reply> {
        let report = self.written()?.read(id, now)?;
        let report = report.ok_or(Error::Unknown("report"))?;
        let is_told = |task: &Value| {
            let mut done = report.body.done.iter();
            done.any(|step| task["id"] == step.task)
        };
        let mut tasks = Tasks::open(&self.page.places.tasks())?.unread(now)?;
        tasks.retain(is_told);
        for one in tasks
            .iter()
            .flat_map(|task| task["unread"].as_array())
            .flatten()
        {
            let at = one["at"].as_str().and_then(|at| at.parse().ok());
            if at.is_some_and(|at: Timestamp| at <= report.at) {
                self.read_outcome(&one["id"])?;
            }
        }
        Ok(Reply::go("/"))
    }

    /// The person would have been asked about it before the report came.
    pub(in crate::web) fn wants_sooner(
        &self,
        id: i64,
        wait: &str,
        now: Timestamp,
    ) -> Result<Reply> {
        let report = self.written()?.one(id)?;
        let report = report.ok_or(Error::Unknown("report"))?;
        let mut asked = report.body.waits.iter().chain(&report.body.carried);
        if !asked.any(|one| one == wait) {
            return Err(Error::Unknown("question in the report"));
        }
        let task = match report.body.tasks.get(wait) {
            Some(&task) => Some(task),
            // An earlier version wrote the report.
            None => {
                let waits = self.waits(now)?;
                let task = waits.iter().find(|one| one.id == wait);
                task.and_then(|one| one.task)
            }
        };
        self.attention()?.note_corrected(&Correction {
            wait: wait.into(),
            task,
            said: Corrected::Sooner,
            seen: report.at,
            at: now,
        })?;
        Ok(Reply::go("/"))
    }

    /// The person read how a task ended.
    pub(in crate::web) fn read_outcome(&self, report: &Value) -> Result<()> {
        let request = json!({ "report": report, "by": "person" });
        match self.task("read", request) {
            // It was read in another browser.
            Err(Error::Component { code, .. }) if code == "unknown_report" => Ok(()),
            other => other.map(drop),
        }
    }

    /// Sets aside what the person chose, or nothing of it where one cannot be.
    pub(in crate::web) fn set_aside(&self, why: &str, now: Timestamp) -> Result<Reply> {
        let why: Aside = serde_json::from_value(why.into())
            .map_err(|_| Error::Malformed("why is put_off or can_wait".into()))?;
        let waits = self.waits(now)?;
        let find = |id: &str| waits.iter().find(|one| one.id == id);
        let chosen = self.form.all("wait");
        let chosen: Option<Vec<&Waits>> = chosen.iter().map(|id| find(id)).collect();
        let chosen = chosen.filter(|chosen| !chosen.is_empty());
        let chosen = chosen.ok_or(Error::Unknown("thing that waits any more"))?;
        let is_possible = match why {
            Aside::PutOff => self.attention()?.put_off(&chosen, now, self.soon(now))?,
            Aside::CanWait => {
                self.attention()?.let_wait(&chosen, now)?;
                true
            }
        };
        match is_possible {
            true => Ok(Reply::go("/")),
            false => Err(Error::Unknown("time left to be told once more")),
        }
    }

    /// What is over before this cannot wait.
    fn soon(&self, now: Timestamp) -> Timestamp {
        reports::cannot_wait_until(&self.config.reports, now, &TimeZone::system())
    }

    fn attention(&self) -> Result<Attention> {
        Attention::open(&self.page.places)
    }

    fn written(&self) -> Result<Reports> {
        Reports::open(&self.page.places)
    }

    fn waits(&self, now: Timestamp) -> Result<Vec<Waits>> {
        let crew = Crew::open(&self.page.places)?;
        let mut consent = self.consent()?;
        let mut open = self.task("list", json!({ "limit": u32::MAX }))?;
        let found = Found {
            report: self.written()?.last(reports::Kind::Report)?,
            open: serde_json::from_value(open["tasks"].take())?,
            reported: Tasks::open(&self.page.places.tasks())?.unread(now)?,
            actions: consent.waiting(now)?,
            heard: consent.told_in_private()?,
            questions: crew.questions()?,
            errands: crew.open_ones()?,
            signed_out: consent.signed_out()?,
            silent: consent.silent()?,
        };
        Ok(found.waits())
    }
}

fn passages(said: &[Passage]) -> Vec<Value> {
    let said = said.iter();
    let said = said.map(
        |one| json!({ "text": one.text, "html": markdown::html(&one.text), "from": one.from }),
    );
    said.collect()
}

fn brief(of: &Written, titles: &Map<String, Value>) -> Value {
    let body = &of.body;
    // One that was erased has no title any more.
    let step = |step: &Step| {
        let words = titles.get(&step.task.to_string())?;
        Some(json!({ "words": words, "task": step.task, "at": step.at, "seen": step.seen }))
    };
    let steps = |of: &[Step]| of.iter().filter_map(step).collect::<Vec<_>>();
    let plan = (of.kind == Kind::Daily).then(|| {
        json!({
            "done": steps(&body.done),
            "tomorrow": steps(&body.tomorrow),
            "ahead": steps(&body.ahead),
        })
    });
    let unwritten = match of.is_to_be_worded() {
        true => Some("to_come"),
        false => of.unwritten.as_deref().filter(|code| !code.is_empty()),
    };
    json!({
        "id": of.id,
        "kind": of.kind,
        "planned": of.planned,
        "since": of.since,
        "at": of.at,
        "by": if of.passages.is_some() { "secretary" } else { "records" },
        "unwritten": unwritten,
        "passages": passages(of.passages.as_deref().unwrap_or_default()),
        "plan": plan,
        "ended": body.done.iter().map(|step| step.task).collect::<Vec<_>>(),
        "waits": body.waits,
        "carried": body.carried,
        "read": of.is_read,
    })
}
