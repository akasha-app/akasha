//! What the pages that are drawn in the browser read.

mod ais;
mod archive;
mod briefs;
mod desk;
mod devices;
mod records;
mod settings;

use super::doors::Doors;
use super::{Reply, Visit, front};
use crate::crew::Crew;
use crate::error::{Error, Result};
use crate::records::Job;
use crate::status::{self, Status};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Every address here is under it.
pub const UNDER: &str = "/api/";

/// The numbers of the tasks and of the errands that are spoken of.
#[derive(Default)]
struct Names {
    tasks: BTreeSet<i64>,
    errands: BTreeSet<i64>,
}

impl Names {
    fn add(&mut self, job: &Job) {
        match job {
            Job::Task { task, .. } => drop(self.tasks.insert(*task)),
            Job::Errand { errand, .. } => drop(self.errands.insert(*errand)),
            Job::Items { .. } | Job::Conversation { .. } => {}
        }
    }

    fn of(status: &Status) -> Self {
        let mut names = Self::default();
        for run in status.running.iter().chain(&status.latest) {
            names.add(&run.job);
        }
        for waiting in &status.waiting {
            names.tasks.extend(waiting.task);
            names.errands.extend(waiting.errand);
        }
        names
    }
}

impl Visit<'_> {
    pub(super) fn tell(&self, path: &str, doors: &Doors) -> Result<Reply> {
        let (page, one) = match path[UNDER.len()..].split_once('/') {
            Some((page, one)) => (page, Some(one)),
            None => (&path[UNDER.len()..], None),
        };
        if let ("day", Some(day)) = (page, one) {
            return self.day(day).map(|told| Reply::json(&told));
        }
        if let ("diary", Some(day)) = (page, one) {
            return self.diary(day).map(|told| Reply::json(&told));
        }
        if cfg!(feature = "new-pages") && page == "archive" {
            return self.archive(one).map(|told| Reply::json(&told));
        }
        let one = one.map(|n| n.parse::<i64>().map_err(|_| Error::Unknown("page")));
        let told = match (page, one.transpose()?) {
            ("briefs", None) => self.briefs(),
            ("briefs", Some(id)) => self.one_brief(id),
            ("desk", None) => self.desk(doors),
            ("devices", None) => self.devices(doors),
            ("now", None) => self.now(),
            ("tasks", None) => self.tasks(),
            ("tasks", Some(id)) => self.one_task(id),
            ("inbox", None) => self.items(),
            ("inbox", Some(n)) => self.item(n),
            ("journal", None) => self.runs(),
            ("journal", Some(id)) => self.run(id),
            ("sent", None) => self.calls(),
            ("ledger", None) => self.entries(),
            ("rules", None) => self.rules(doors),
            ("settings", None) => self.settings(),
            ("ais", None) => self.ais(doors),
            ("ask", None) => self.asked(doors),
            ("accounts", None) => self.accounts_json(doors),
            _ => Err(Error::Unknown("page")),
        };
        told.map(|told| Reply::json(&told))
    }

    /// What runs, what waits and why nothing happens, with the names of it all.
    fn now(&self) -> Result<Value> {
        let status = status::status(&self.page.places)?;
        let problems = status.problems.iter();
        // The page tells of an agent that cannot work apart, above each page.
        let problems = problems.filter(|(what, _)| !status.is_unable(what));
        let problems: Vec<Value> = problems
            .map(|(what, code)| {
                json!({ "what": what, "code": code, "words": status::trouble(what, code) })
            })
            .collect();
        let mut told = serde_json::to_value(&status).expect("a status is plain data");
        told["problems"] = problems.into();
        told["page"] = front::VERSION.as_str().into();
        self.tell_names(Names::of(&status), &mut told)?;
        Ok(told)
    }

    /// Adds the titles of the tasks and what the errands are for.
    fn tell_names(&self, mut names: Names, told: &mut Value) -> Result<()> {
        let crew = Crew::open(&self.page.places)?;
        let mut wishes = Map::new();
        for id in names.errands {
            let Some(errand) = crew.errand(id)? else {
                continue;
            };
            let about = errand.wish.about.as_ref().unwrap_or(&errand.wish.text);
            let wish = json!({ "task": errand.wish.task, "about": about });
            wishes.insert(id.to_string(), wish);
            names.tasks.insert(errand.wish.task);
        }
        // A title only goes beside what the page is about, which stays without it.
        let mut tasks = self.open_tasks().ok();
        let mut titles = Map::new();
        for id in names.tasks {
            // One that was erased has none any more.
            let asked = json!({ "task": id.to_string(), "log": 1 });
            if let Some(Ok(shown)) = tasks.as_mut().map(|tasks| tasks.ask("show", asked)) {
                titles.insert(id.to_string(), shown["task"]["title"].clone());
            }
        }
        told["tasks"] = titles.into();
        told["errands"] = wishes.into();
        Ok(())
    }
}
