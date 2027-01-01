//! A stand-in for the tools of Linear's MCP server as Gate hands them on, with
//! one team and one project. What it answers has the shape the server gave in
//! December 2026.

use akasha_task::{Calls, Result, TaskError, Trouble};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The most the server gives at once.
pub const PAGE: usize = 250;

/// The states of the team in the order it has them, with the kind of each.
const STATES: [(&str, &str); 9] = [
    ("Triage", "triage"),
    ("Backlog", "backlog"),
    ("Todo", "unstarted"),
    ("In Review", "started"),
    ("In Progress", "started"),
    ("Done", "completed"),
    ("Shipped", "completed"),
    ("Canceled", "canceled"),
    ("Duplicate", "duplicate"),
];

/// What becomes of the next call that changes something, but to be done.
#[derive(Clone, Copy, PartialEq)]
pub enum Came {
    Waiting,
}

#[derive(Clone)]
pub struct Issue {
    uuid: String,
    pub number: String,
    pub title: String,
    pub description: String,
    pub state: &'static str,
    pub project: Option<String>,
    pub is_archived: bool,
    pub comments: Vec<String>,
}

#[derive(Default)]
struct Room {
    issues: Vec<Issue>,
    called: Vec<String>,
    next: Option<Came>,
    waiting: Vec<(String, String, Map<String, Value>)>,
    kept: HashMap<String, Value>,
}

#[derive(Clone, Default)]
pub struct Workspace(Arc<Mutex<Room>>);

impl Workspace {
    fn room(&self) -> MutexGuard<'_, Room> {
        self.0.lock().unwrap()
    }

    pub fn issues(&self) -> Vec<Issue> {
        self.room().issues.clone()
    }

    pub fn only(&self) -> Issue {
        let issues = self.issues();
        assert_eq!(issues.len(), 1);
        issues[0].clone()
    }

    /// Somebody writes an issue for the team.
    pub fn put(&self, title: &str, state: &str) {
        self.room().enter(title, "", known(state).unwrap());
    }

    /// Somebody changes one in Linear.
    pub fn alter(&self, at: usize, how: impl FnOnce(&mut Issue)) {
        how(&mut self.room().issues[at]);
    }

    /// The tools that were called since this was asked last.
    pub fn called(&self) -> Vec<String> {
        std::mem::take(&mut self.room().called)
    }

    pub fn next(&self, came: Came) {
        self.room().next = Some(came);
    }

    /// The person lets pass what waits, and nothing was done yet.
    pub fn decide(&self) {
        self.room().waiting.clear();
    }

    /// The person lets pass what waits, and it is done at once.
    pub fn carry_out(&self) {
        let mut room = self.room();
        for (key, tool, given) in std::mem::take(&mut room.waiting) {
            let answer = room.answer(&tool, &given).unwrap();
            room.kept.insert(key, answer);
        }
    }
}

impl Calls for Workspace {
    fn call(&self, tool: &str, given: Map<String, Value>, key: Option<&str>) -> Result<Value> {
        let mut room = self.room();
        room.called.push(tool.into());
        assert_eq!(key.is_some(), tool.starts_with("save"), "{tool}");
        if let Some(key) = key {
            if let Some(kept) = room.kept.get(key) {
                return Ok(kept.clone());
            }
            if let Some(Came::Waiting) = room.next.take() {
                room.waiting.push((key.into(), tool.into(), given));
                return Err(TaskError::tracker(Trouble::Waiting));
            }
        }
        let answer = room.answer(tool, &given);
        let answer = answer.ok_or_else(|| TaskError::tracker(Trouble::Failed))?;
        if let Some(key) = key {
            room.kept.insert(key.into(), answer.clone());
        }
        Ok(answer)
    }
}

/// A state by its kind, its name or its id. A kind stands for the first there is.
fn known(state: &str) -> Option<&'static str> {
    let found = STATES
        .iter()
        .find(|(name, kind)| *kind == state || *name == state);
    found.map(|(name, _)| *name)
}

/// The Markdown the server writes for a text it was given.
fn spelled(text: &str) -> String {
    let lines = text
        .trim()
        .lines()
        .map(|line| match line.strip_prefix("- ") {
            Some(rest) => format!("* {rest}"),
            None => line.to_owned(),
        });
    let mut text = String::new();
    for line in lines {
        // A list is set off from what comes before it.
        if line.starts_with("* ") && !text.is_empty() {
            let last = text
                .trim_end_matches('\n')
                .lines()
                .last()
                .unwrap_or_default();
            if !last.starts_with("* ") && !text.ends_with("\n\n") {
                text.push('\n');
            }
        }
        text.push_str(&line);
        text.push('\n');
    }
    text.trim().replace("__", "**").replace("1_0", "1\\_0")
}

impl Room {
    fn enter(&mut self, title: &str, description: &str, state: &'static str) -> usize {
        let n = self.issues.len() + 1;
        self.issues.push(Issue {
            uuid: format!("00000000-0000-4000-8000-{n:012}"),
            number: format!("STU-{n}"),
            title: title.into(),
            description: spelled(description),
            state,
            project: None,
            is_archived: false,
            comments: Vec::new(),
        });
        n - 1
    }

    fn at(&self, id: &str) -> Option<usize> {
        let is = |one: &Issue| one.uuid == id || one.number == id;
        self.issues.iter().position(is)
    }

    fn answer(&mut self, tool: &str, given: &Map<String, Value>) -> Option<Value> {
        let allowed: &[&str] = match tool {
            "get_team" | "get_project" => &["query"],
            "list_issues" => &["limit", "cursor", "orderBy", "team", "project", "fields"],
            "get_issue" => &["id", "fields"],
            "save_issue" => &["id", "title", "description", "team", "project", "state"],
            "list_comments" => &["issueId", "limit", "orderBy"],
            "save_comment" => &["issueId", "body"],
            other => panic!("nobody calls {other}"),
        };
        for name in given.keys() {
            assert!(allowed.contains(&name.as_str()), "{tool} takes no {name}");
        }
        let text = |name: &str| given.get(name).and_then(Value::as_str);
        match tool {
            "get_team" => {
                let is_it = ["Studio", "STU", "t1"].contains(&text("query")?);
                is_it.then(|| json!({ "id": "t1", "name": "Studio", "key": "STU" }))
            }
            "get_project" => {
                let is_it = ["Spring show", "p1"].contains(&text("query")?);
                is_it.then(|| json!({ "id": "p1", "name": "Spring show" }))
            }
            "list_issues" => {
                let limit = given["limit"].as_u64().unwrap() as usize;
                assert!(limit <= PAGE);
                // What changes while it is read must not move between pages.
                assert_eq!(text("orderBy"), Some("createdAt"));
                let from: usize = text("cursor").map_or(0, |at| at.parse().unwrap());
                let is_there = |one: &&Issue| {
                    text("team") == Some("t1")
                        && !one.is_archived
                        && text("project").is_none_or(|id| one.project.as_deref() == Some(id))
                };
                let found: Vec<_> = self.issues.iter().filter(is_there).collect();
                let to = (from + limit).min(found.len());
                let page = found[from..to].iter().map(|one| shown(one, given));
                let mut answer =
                    json!({ "issues": page.collect::<Value>(), "hasNextPage": to < found.len() });
                if to < found.len() {
                    answer["cursor"] = to.to_string().into();
                }
                Some(answer)
            }
            "get_issue" => Some(shown(&self.issues[self.at(text("id")?)?], given)),
            "save_issue" => {
                let state = match text("state") {
                    Some(state) => Some(known(state)?),
                    None => None,
                };
                let at = match text("id") {
                    Some(id) => self.at(id)?,
                    None => {
                        assert_eq!(text("team"), Some("t1"));
                        self.enter(text("title")?, "", "Backlog")
                    }
                };
                let issue = &mut self.issues[at];
                if let Some(title) = text("title") {
                    issue.title = title.into();
                }
                if let Some(description) = text("description") {
                    issue.description = spelled(description);
                }
                if let Some(project) = text("project") {
                    issue.project = Some(project.into());
                }
                issue.state = state.unwrap_or(issue.state);
                Some(shown(issue, &Map::new()))
            }
            "list_comments" => {
                let issue = &self.issues[self.at(text("issueId")?)?];
                let limit = given["limit"].as_u64().unwrap() as usize;
                let newest_first = issue.comments.iter().enumerate().rev().take(limit);
                let shown = newest_first.map(|(n, body)| {
                    json!({ "id": format!("c{n}"), "body": body,
                            "createdAt": format!("2026-12-20T09:{:02}:{:02}.000Z", n / 60, n % 60),
                            "author": { "id": "u1", "name": "Rin" } })
                });
                Some(json!({ "comments": shown.collect::<Value>(),
                             "hasNextPage": issue.comments.len() > limit }))
            }
            "save_comment" => {
                let at = self.at(text("issueId")?)?;
                self.issues[at].comments.push(text("body")?.into());
                Some(json!({ "id": "c", "body": text("body") }))
            }
            _ => unreachable!("refused above"),
        }
    }
}

/// An issue with the fields that were asked for, or with what is given
/// without any.
fn shown(issue: &Issue, given: &Map<String, Value>) -> Value {
    let kind = STATES
        .iter()
        .find(|(name, _)| *name == issue.state)
        .unwrap()
        .1;
    let all = json!({
        "id": issue.number, "uuid": issue.uuid, "title": issue.title,
        "description": issue.description, "status": issue.state, "statusType": kind,
        "url": format!("https://linear.example/issue/{}", issue.number),
        "archivedAt": issue.is_archived.then_some("2026-12-20T09:00:00.000Z"),
        "team": "Studio", "teamId": "t1",
    });
    let Some(fields) = given.get("fields").and_then(Value::as_array) else {
        return all;
    };
    let mut picked = json!({ "id": issue.number });
    for field in fields {
        picked[field.as_str().unwrap()] = all[field.as_str().unwrap()].clone();
    }
    picked
}
