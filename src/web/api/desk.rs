//! What waits for the person.

use super::Names;
use crate::attention;
use crate::consent::{self, Consent, State};
use crate::crew::{Asked, Crew, Errand, Stage};
use crate::error::Result;
use crate::markdown;
use crate::outside;
use crate::status;
use crate::tasks::Tasks;
use crate::wake::Waiting;
use crate::web::doors::Doors;
use crate::web::pages::{PER_DAY, unseen};
use crate::web::{Visit, with_title};
use jiff::Timestamp;
use serde_json::{Value, json};

impl Visit<'_> {
    pub(super) fn desk(&self, doors: &Doors) -> Result<Value> {
        let now = Timestamp::now();
        let mut names = Names::default();
        let mut consent = self.consent()?;
        consent.tidy(now)?;
        let mut actions = Vec::new();
        for action in consent.pending(State::Waiting)? {
            let task = action["subject"].as_str().unwrap_or_default();
            let task = task.strip_prefix("task:").and_then(|n| n.parse().ok());
            names.tasks.extend(task);
            actions.push(told(action, task, &mut consent)?);
        }
        let mut asking = self.task("list", json!({ "unanswered": true }))?["tasks"].take();
        for task in asking.as_array_mut().into_iter().flatten() {
            task["wait"] = attention::question(task).into();
        }
        let crew = Crew::open(&self.page.places)?;
        let errands = crew.open_ones()?;
        let mut questions = Vec::new();
        for asked in crew.questions()? {
            if let Some(errand) = errands.iter().find(|one| one.id == asked.errand) {
                names.errands.insert(errand.id);
                questions.push(question(errand, &asked));
            }
        }
        let report = status::report(&self.page.places);
        let gate = report
            .as_ref()
            .and_then(|report| report.problems.get(outside::PART))
            .map(|code| {
                let words = status::trouble(outside::PART, code);
                json!({ "what": outside::PART, "code": code, "words": words })
            });
        let waiting = report.map(|report| report.waiting).unwrap_or_default();
        let held = held(&waiting, &errands, &mut names);
        let flaws = self.flaws(&mut consent)?;
        let signed_out = self.signed_out(&consent.signed_out()?);
        let signed_out = signed_out
            .iter()
            .map(|one| json!({ "id": one.id, "wait": format!("account:{}", one.id), "name": one.name, "service": one.service, "tells_news": one.tells_news }));
        let mut told = json!({
            "passkey": self.has_passkey(doors)?,
            "holds": doors.holds(&self.token, now)?,
            "per_day": PER_DAY,
            "gate": gate,
            "stops": flaws.stops,
            "lost": lost(&flaws.lost, &mut consent)?,
            "news": self.news(&mut consent, doors)?,
            "signed_out": signed_out.collect::<Vec<_>>(),
            "actions": actions,
            "asking": asking,
            "crew": questions,
            "reports": self.reports(now)?,
            "held": held,
        });
        self.tell_names(names, &mut told)?;
        Ok(told)
    }

    fn reports(&self, now: Timestamp) -> Result<Vec<Value>> {
        let mut reported = Tasks::open(&self.page.places.tasks())?.unread(now)?;
        let titles = self.page.outside.titles();
        let mut told = Vec::new();
        for task in &mut reported {
            with_title(task, &titles);
            for report in task["unread"].as_array().into_iter().flatten() {
                let text = report["text"].as_str().unwrap_or_default();
                told.push(json!({
                    "id": report["id"],
                    "wait": format!("report:{}", report["id"].as_str().unwrap_or_default()),
                    "task": task["id"],
                    "title": task["title"],
                    "at": report["at"],
                    "until": report["until"],
                    "because": report["because"],
                    "text": text,
                    "html": markdown::html(text),
                }));
            }
        }
        Ok(told)
    }

    /// What changed in the person's limits and in who may open the page, until
    /// they have read it.
    fn news(&self, consent: &mut Consent, doors: &Doors) -> Result<Value> {
        let news = consent.news()?;
        let forgotten = doors.forgotten()?;
        let rules = news.rules.map(|(mark, rules)| {
            let rules: Vec<String> = rules.iter().map(consent::Named::describe).collect();
            json!({ "mark": mark, "rules": rules })
        });
        let forgotten = forgotten.last().map(|(mark, _)| {
            let times: Vec<Timestamp> = forgotten.iter().map(|(_, at)| *at).collect();
            json!({ "mark": mark.to_string(), "at": times })
        });
        Ok(json!({
            "rules": rules,
            "policy": news.policy.map(|mark| json!({ "mark": mark })),
            "forgotten": forgotten,
        }))
    }
}

/// An action as the person decides on it, with all that it hands over.
fn told(mut action: Value, task: Option<i64>, consent: &mut Consent) -> Result<Value> {
    let id = action["id"].as_str().unwrap_or_default().to_owned();
    let asked = consent.asked(&id)?;
    let handed = asked.map(|asked| format!("{:#}", asked.action.arguments));
    let all = [
        action["shows"].as_str(),
        action["text"].as_str(),
        handed.as_deref(),
    ];
    let all: String = all.into_iter().flatten().collect();
    let reference = format!("{id}@{}", action["round"]);
    action["wait"] = format!("action:{reference}").into();
    action["ref"] = reference.into();
    action["until_done"] = action["task"].take();
    action["task"] = json!(task);
    action["unseen"] = json!(unseen(&all));
    action["handed"] = json!(handed);
    Ok(action)
}

fn question(errand: &Errand, asked: &Asked) -> Value {
    let question = &asked.question;
    json!({
        "id": asked.id,
        "wait": format!("crew:{}", asked.id),
        "errand": errand.id,
        "run": errand.run,
        "task": errand.wish.task,
        "folder": errand.wish.folder,
        "what": question.what,
        "detail": question.detail,
        "unseen": unseen(&format!("{}{}", question.what, question.detail)),
        "options": question.options,
        "at": asked.at,
    })
}

/// The rules whose action is gone.
fn lost(places: &[usize], consent: &mut Consent) -> Result<Vec<Value>> {
    if places.is_empty() {
        return Ok(Vec::new());
    }
    let today = jiff::ZonedDateTime::now().date();
    let rules = consent.rules_named()?;
    let rules = places.iter().filter_map(|at| rules.get(*at));
    let rules = rules.filter(|one| one.rule.until.is_none_or(|until| today <= until));
    Ok(rules
        .map(|named| {
            json!({
                "rule": named.describe(),
                "decision": named.rule.decision.name(),
                "everywhere": named.rule.account == "*",
            })
        })
        .collect())
}

/// The errands no work under way will let start, so that the person does not
/// take the silence for progress. They are asked for nothing by it.
fn held(waiting: &[Waiting], open: &[Errand], names: &mut Names) -> Vec<Value> {
    // The report can be a moment older than what the person just stopped.
    let waits = |id| {
        let mut open = open.iter().filter(|one| one.state == Stage::Waiting);
        open.any(|one| one.id == id)
    };
    let waiting = waiting.iter().filter(|one| one.errand.is_some_and(waits));
    let waiting: Vec<Waiting> = waiting.cloned().collect();
    let held = status::held_errands(&waiting);
    for one in &held {
        names.errands.extend(&one.errands);
    }
    let held = held.iter();
    held.map(|one| json!({ "why": one.why, "until": one.until, "errands": one.errands }))
        .collect()
}
