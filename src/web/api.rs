//! What the pages that are drawn in the browser read.

use super::{Reply, Visit, front};
use crate::crew::Crew;
use crate::error::{Error, Result};
use crate::records::Job;
use crate::status::{self, Status};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// Every address here is under it.
pub const UNDER: &str = "/api/";

impl Visit<'_> {
    pub(super) fn tell(&self, path: &str) -> Result<Reply> {
        let told = match &path[UNDER.len()..] {
            "now" => self.now(),
            "accounts" => self.accounts_json(),
            "offers" => self.offers_json(),
            _ => Err(Error::Unknown("page")),
        };
        told.map(|told| Reply::json(&told))
    }

    /// What runs, what waits and why nothing happens, with the names of it all.
    fn now(&self) -> Result<Value> {
        let status = status::status(&self.page.places)?;
        let (mut tasks, errands) = named(&status);
        let crew = Crew::open(&self.page.places)?;
        let mut wishes = Map::new();
        for id in errands {
            let Some(errand) = crew.errand(id)? else {
                continue;
            };
            let about = errand.wish.about.as_ref().unwrap_or(&errand.wish.text);
            let wish = json!({ "task": errand.wish.task, "about": about });
            wishes.insert(id.to_string(), wish);
            tasks.insert(errand.wish.task);
        }
        let mut titles = Map::new();
        for id in tasks {
            // One that was erased has none any more.
            if let Ok(shown) = self.task("show", json!({ "task": id.to_string(), "log": 1 })) {
                titles.insert(id.to_string(), shown["task"]["title"].clone());
            }
        }
        let problems = status.problems.iter();
        let problems: Vec<Value> = problems
            .map(|(what, code)| {
                json!({ "what": what, "code": code, "words": status::trouble(what, code) })
            })
            .collect();
        let mut told = serde_json::to_value(&status).expect("a status is plain data");
        told["problems"] = problems.into();
        told["tasks"] = titles.into();
        told["errands"] = wishes.into();
        told["page"] = front::VERSION.as_str().into();
        Ok(told)
    }
}

/// The numbers of the tasks and of the errands that are spoken of.
fn named(status: &Status) -> (BTreeSet<i64>, BTreeSet<i64>) {
    let (mut tasks, mut errands) = (BTreeSet::new(), BTreeSet::new());
    for run in status.running.iter().chain(&status.latest) {
        match &run.job {
            Job::Task { task, .. } => drop(tasks.insert(*task)),
            Job::Errand { errand, .. } => drop(errands.insert(*errand)),
            Job::Items { .. } | Job::Conversation { .. } => {}
        }
    }
    for waiting in &status.waiting {
        tasks.extend(waiting.task);
        errands.extend(waiting.errand);
    }
    (tasks, errands)
}
