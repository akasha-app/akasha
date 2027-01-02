//! What is kept of the work: the tasks, what arrived, the runs, and what went
//! out through Gate. The server tells the codes and the facts; the page puts
//! them into words.

use super::Names;
use crate::changed::{Changed, host};
use crate::crew::{Crew, Errand};
use crate::error::{Error, Result};
use crate::inbox::{Item, State};
use crate::journal::{Entry, Journal, Kind};
use crate::markdown;
use crate::records::{Job, Records};
use crate::status::Shown;
use crate::triage;
use crate::web::Visit;
use crate::web::pages::words;
use akasha_gate::{CallView, Caller, LedgerFilter};
use jiff::Timestamp;
use serde_json::{Value, json};

/// How many entries of its history a task is told with.
const HISTORY: usize = 200;
/// How many a list begins with. The page asks for more of them.
const LISTED: u32 = 50;
/// How much of a text a list tells.
const EXCERPT: usize = 280;

impl Visit<'_> {
    fn limit(&self) -> u32 {
        let limit = self.query.get("limit").and_then(|n| n.parse().ok());
        limit.unwrap_or(LISTED)
    }

    pub(super) fn tasks(&self) -> Result<Value> {
        let limit = self.limit();
        let asked = match self.query.get("closed") {
            Some(_) => json!({ "state": "all", "limit": u32::MAX }),
            None => json!({ "limit": limit }),
        };
        let mut told = self.task("list", asked)?;
        if self.query.get("closed").is_some()
            && let Some(tasks) = told["tasks"].as_array_mut()
        {
            tasks.retain(is_closed);
            let more = tasks.len() > limit as usize;
            tasks.truncate(limit as usize);
            told["more"] = more.into();
        }
        Ok(told)
    }

    pub(super) fn one_task(&self, id: i64) -> Result<Value> {
        let mut shown = self
            .task("show", json!({ "task": id.to_string(), "log": u32::MAX }))
            .map_err(|_| Error::Unknown("task"))?;
        let task = shown["task"].take();
        let log = shown["log"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        // A report that lies back tells of the task as it was then.
        let until = self.query.get("until");
        let until = until.and_then(|at| at.parse::<Timestamp>().ok());
        let log = match until {
            Some(until) => &log[..log.partition_point(|entry| is_by(entry, until))],
            None => log,
        };
        let reported = |entry: &&Value| entry["event"] == "done" && entry["text"].is_string();
        let report = log.iter().rfind(reported);
        let report = report.and_then(|entry| Some((entry, entry["text"].as_str()?)));
        let report = report.map(|(entry, text)| {
            json!({ "at": entry["at"], "text": text, "html": markdown::html(text) })
        });
        let history: Vec<&Value> = log.iter().rev().take(HISTORY).collect();
        let run = Records::open(&self.page.places)?.last_of_task(id)?;
        let errands = Crew::open(&self.page.places)?.of_task(id)?;
        Ok(json!({
            "link": task["item"]["url"].as_str().and_then(host).map(leads),
            "task": task,
            "report": report,
            "log": history,
            "log_more": log.len() > HISTORY,
            "run": run.map(|run| run.id),
            "errands": errands.iter().map(errand).collect::<Vec<_>>(),
        }))
    }

    pub(super) fn items(&self) -> Result<Value> {
        let states = self.query.get("state").unwrap_or("").split(',');
        let states: Vec<State> = states.filter_map(State::parse).collect();
        let limit = self.limit();
        // One more tells whether there are any.
        let mut items = self.inbox()?.latest(&states, limit.saturating_add(1))?;
        let more = items.len() > limit as usize;
        items.truncate(limit as usize);
        let items: Vec<Value> = items.iter().map(listed).collect();
        Ok(json!({ "items": items, "more": more }))
    }

    pub(super) fn item(&self, n: i64) -> Result<Value> {
        let item = self.inbox()?.item(n)?.ok_or(Error::Unknown("item"))?;
        let mut record = json!(item.change);
        if let Some(arrival) = record["arrival"].as_object_mut() {
            for shown in ["text", "material"] {
                arrival.remove(shown);
            }
        }
        let arrival = item.change.arrival.as_ref();
        let text = text(&item);
        // Neither the marks of a chat nor those of a diff are Markdown.
        let is_markdown = match arrival {
            Some(arrival) => Changed::of(arrival).is_some(),
            None => item.change.diff.is_empty(),
        };
        let mut told = brief(&item);
        told["html"] = json!(is_markdown.then(|| markdown::html(&text)).flatten());
        told["text"] = text.into();
        told["material"] = json!(arrival.map(|arrival| words(&arrival["material"])));
        told["said"] = json!(item.said);
        told["record"] = json!(serde_json::to_string_pretty(&record).unwrap_or_default());
        Ok(told)
    }

    pub(super) fn runs(&self) -> Result<Value> {
        let limit = self.limit();
        let mut runs = Records::open(&self.page.places)?.before(None, limit.saturating_add(1))?;
        let more = runs.len() > limit as usize;
        runs.truncate(limit as usize);
        let runs: Vec<Shown> = runs.into_iter().map(Into::into).collect();
        let mut names = Names::default();
        runs.iter().for_each(|run| names.add(&run.job));
        let mut told = json!({ "runs": runs, "more": more });
        self.tell_names(names, &mut told)?;
        Ok(told)
    }

    pub(super) fn run(&self, id: i64) -> Result<Value> {
        let places = &self.page.places;
        let run = Records::open(places)?
            .run(id)?
            .ok_or(Error::Unknown("run"))?;
        let entries = Journal::open(places)?.of_run(id, 1)?;
        let items = self.inbox()?.of_run(id)?;
        let mut names = Names::default();
        names.add(&run.job);
        let task = match run.job {
            Job::Task { task, .. } | Job::Errand { task, .. } => Some(task),
            _ => None,
        };
        let mut told = json!({
            "run": Shown::from(run),
            "task": task,
            "items": items.iter().map(|item| item.n).collect::<Vec<_>>(),
            "entries": entries.iter().map(entry).collect::<Vec<_>>(),
        });
        self.tell_names(names, &mut told)?;
        Ok(told)
    }

    pub(super) fn calls(&self) -> Result<Value> {
        if !self.has_gate() {
            return Ok(json!({ "gate": false, "calls": [], "more": false }));
        }
        let limit = self.limit() as usize;
        let mut calls = self.page.outside.calls(limit.saturating_add(1))?;
        let more = calls.len() > limit;
        calls.truncate(limit);
        let told = self.told_calls(calls.iter())?;
        Ok(json!({ "gate": true, "calls": told, "more": more }))
    }

    pub(super) fn told_calls<'a>(
        &self,
        calls: impl Iterator<Item = &'a CallView>,
    ) -> Result<Vec<Value>> {
        let mut consent = self.consent()?;
        let mut told = Vec::new();
        for view in calls {
            // What was decided before Akasha judged is not known here.
            let asked = consent.asked(view.call.id.as_str())?;
            let asked = asked.as_ref();
            let mut one = call(view);
            one["decided"] = json!(asked.and_then(|asked| asked.decided.as_ref()));
            one["before"] = json!(asked.and_then(|asked| asked.shown_before()));
            told.push(one);
        }
        Ok(told)
    }

    pub(super) fn entries(&self) -> Result<Value> {
        if !self.has_gate() {
            return Ok(json!({ "gate": false, "entries": [], "more": false }));
        }
        let call = self.query.get("call").and_then(|n| n.parse::<u64>().ok());
        let filter = LedgerFilter {
            call: call.map(|n| n.to_string().into()),
            before: None,
            limit: Some(self.limit() as usize),
        };
        let (entries, more) = self.page.outside.ledger(filter)?;
        let entries: Vec<Value> = entries
            .iter()
            .rev()
            .map(|entry| {
                json!({
                    "n": entry.n, "at": entry.at, "event": entry.event,
                    "call": entry.call, "words": words(&entry.detail),
                })
            })
            .collect();
        Ok(json!({ "gate": true, "entries": entries, "more": more }))
    }
}

fn is_by(entry: &Value, until: Timestamp) -> bool {
    let at = entry["at"].as_str().and_then(|at| at.parse().ok());
    at.is_some_and(|at: Timestamp| at <= until)
}

fn is_closed(task: &Value) -> bool {
    matches!(task["state"].as_str(), Some("done" | "dropped"))
}

fn leads((to, host): (&str, String)) -> Value {
    json!({ "to": to, "host": host })
}

fn excerpt(text: &str) -> String {
    match text.char_indices().nth(EXCERPT) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.into(),
    }
}

fn errand(errand: &Errand) -> Value {
    json!({
        "errand": errand.id,
        "folder": errand.wish.folder,
        "about": errand.wish.about,
        "text": errand.wish.text,
        "state": errand.state,
        "run": errand.run,
        "outcome": errand.outcome,
        "error": errand.error,
        "stopped": errand.stopped,
        "updated": errand.updated,
    })
}

/// What an item says, without the name of the thing it is about.
fn text(item: &Item) -> String {
    let change = &item.change;
    match change.arrival.as_ref() {
        Some(arrival) => match Changed::of(arrival) {
            Some(changed) => changed.written().into(),
            None => triage::cue(item),
        },
        None => {
            let cue = triage::cue(item);
            let text = cue.strip_prefix(change.entity.as_str());
            text.map_or(cue.as_str(), str::trim_start).into()
        }
    }
}

fn brief(item: &Item) -> Value {
    let change = &item.change;
    let arrival = change.arrival.as_ref();
    let changed = arrival.and_then(Changed::of);
    let field = |name: &str| arrival.map(|arrival| &arrival[name]);
    json!({
        "n": item.n,
        "state": item.state,
        "why": item.why,
        "by": item.decided,
        "at": change.observed_at,
        "source": change.source,
        "entity": change.entity,
        "service": field("service"),
        "account": field("account"),
        "place": field("channel_name"),
        "direct": field("direct"),
        "who": field("user_name"),
        "person": item.person,
        "what": changed.map(Changed::what),
        "thing": changed.map(Changed::thing),
        "cut": changed.is_some_and(Changed::is_cut),
        "link": changed.as_ref().and_then(|changed| changed.link()).map(leads),
        "run": item.run,
        "task": item.task,
        "planted": item.planted,
        "unchecked": item.unchecked,
    })
}

/// An item as a list tells of it, by the beginning of its text.
pub(super) fn listed(item: &Item) -> Value {
    let mut told = brief(item);
    told["text"] = excerpt(&text(item)).into();
    told
}

fn entry(entry: &Entry) -> Value {
    let mut told = json!(entry);
    // The pages of today show what was thought and asked as it was written.
    let is_drawn = entry.kind == Kind::Message
        || cfg!(feature = "new-pages") && matches!(entry.kind, Kind::Prompt | Kind::Thought);
    if is_drawn && let Some(text) = entry.body["text"].as_str() {
        told["html"] = json!(markdown::html(text));
    }
    told
}

fn call(view: &CallView) -> Value {
    let (call, known) = (&view.call, view.call.known.as_ref());
    let targets = known.and_then(|known| known.targets.as_deref());
    let targets = targets.unwrap_or_default().iter();
    let subject = match &call.caller {
        Caller::Run { subject, .. } => subject.strip_prefix("task:"),
        _ => None,
    };
    json!({
        "call": call.id,
        "service": call.service,
        "account": call.account.name,
        "tool": call.tool,
        "targets": targets.map(|one| &one.name).collect::<Vec<_>>(),
        "state": view.state.name(),
        "created": view.created,
        "at": view.updated,
        "summary": known.and_then(|known| known.summary.as_deref()),
        "text": known.and_then(|known| known.shows.as_deref()),
        "task": subject.and_then(|task| task.parse::<i64>().ok()),
        "ai": match &call.caller {
            Caller::Ai { name, .. } => Some(name),
            _ => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changed;
    use crate::inbox::Unchecked;

    fn told(with: Value) -> Value {
        brief(&changed::tests::item(7, with))
    }

    #[test]
    fn the_inbox_tells_what_happened_to_what_and_leads_there() {
        let shown = told(json!({}));
        assert_eq!(shown["thing"], "acme/press#12 · Proof PX-17 is torn");
        assert_eq!(
            (&shown["what"], &shown["who"]),
            (&json!("commented"), &json!("mika"))
        );
        let link = json!({
            "to": "https://github.example/acme/press/issues/12#issuecomment-991",
            "host": "github.example",
        });
        assert_eq!(shown["link"], link);
        assert_eq!(shown["cut"], false);
        assert_eq!(told(json!({ "cut": true }))["cut"], true);

        let thing = json!({ "id": "task:9", "kind": "task", "title": "Order paper",
                            "link": "https://tasks.example/9" });
        let shown = told(
            json!({ "what": "transferred", "user_name": null, "link": null,
                                 "item": thing, "place": { "id": "l:1", "name": "Print queue" } }),
        );
        assert_eq!(shown["thing"], "Print queue · Order paper");
        assert_eq!(shown["link"]["to"], "https://tasks.example/9");
        assert_eq!(shown["what"], "changed", "a word the service added");
    }

    #[test]
    fn the_inbox_tells_what_the_check_before_the_secretary_came_to() {
        let mut item = changed::tests::item(7, json!({}));
        let told = brief(&item);
        assert_eq!(
            (&told["planted"], &told["unchecked"]),
            (&Value::Null, &Value::Null)
        );
        item.unchecked = Some(Unchecked::Failed);
        assert_eq!(brief(&item)["unchecked"], "failed");
        item.planted = Some("It gives orders".into());
        assert_eq!(brief(&item)["planted"], "It gives orders");
    }

    #[test]
    fn the_inbox_leads_nowhere_by_a_link_that_is_not_what_it_seems() {
        for link in [
            "javascript:alert(1)",
            "http://github.example/1",
            "https://github.example@evil.example/1",
            "https://github.example\\@evil.example/1",
            "https:///1",
            "//evil.example/1",
            " https://github.example/1",
            "",
        ] {
            let shown = told(json!({ "link": link, "item": { "id": "issue:55" } }));
            assert_eq!(shown["link"], Value::Null, "{link}");
        }
    }

    #[test]
    fn only_what_was_written_is_told_as_the_text() {
        let item = changed::tests::item(7, json!({}));
        assert_eq!(text(&item), "It tears at the fold.");
    }
}
