//! A stand-in for the tools of Linear's MCP server as Gate hands them on, with
//! one team and one project. It takes what the schemas of the server take, and
//! answers in its words.

use crate::linear_tools::{refused, said, tools};
use akasha_task::{Calls, Result, TaskError, Trouble};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The most the server gives at once.
pub const PAGE: usize = 50;

const TEAM: &str = "00000000-0000-4000-8000-00000000000a";
pub const PROJECT: &str = "00000000-0000-4000-8000-00000000000b";
/// A team of the same name, but for what follows it.
const OTHER: &str = "00000000-0000-4000-8000-00000000000c";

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
    pub is_trashed: bool,
    pub comments: Vec<String>,
    /// What was replied to the comment at this place.
    pub replies: Vec<(usize, String)>,
}

#[derive(Default)]
struct Room {
    issues: Vec<Issue>,
    called: Vec<String>,
    next: Option<Came>,
    loses_one: bool,
    told_as: Option<(&'static str, &'static str)>,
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

    /// Somebody deletes the oldest for good.
    pub fn delete(&self) {
        self.room().issues.remove(0);
    }

    /// Somebody changes one in Linear.
    pub fn alter(&self, at: usize, how: impl FnOnce(&mut Issue)) {
        how(&mut self.room().issues[at]);
    }

    /// The tools that were called since this was asked last.
    pub fn called(&self) -> Vec<String> {
        std::mem::take(&mut self.room().called)
    }

    /// The oldest issue goes once a part of the list was read.
    pub fn lose_one_midway(&self) {
        self.room().loses_one = true;
    }

    /// From now on the server words this part of its answers in another way.
    pub fn tell(&self, part: &'static str, otherwise: &'static str) {
        self.room().told_as = Some((part, otherwise));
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
        assert_eq!(refused(tool, &given), None);
        let reads = tools()
            .iter()
            .any(|one| one["name"] == tool && one["reads"] == true);
        assert_eq!(key.is_none(), reads, "{tool}");
        if let Some(key) = key {
            if let Some(kept) = room.kept.get(key) {
                return Ok(said(kept));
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
        let told = said(&answer);
        Ok(match room.told_as {
            Some((part, otherwise)) => told.as_str().unwrap().replace(part, otherwise).into(),
            None => told,
        })
    }
}

fn known(state: &str) -> Option<&'static str> {
    let found = STATES.iter().find(|(name, _)| *name == state);
    found.map(|(name, _)| *name)
}

/// The state a call names. A kind stands for the first there is.
fn asked(state: &Value) -> Option<&'static str> {
    match state["type"].as_str() {
        Some(asked) => {
            let found = STATES.iter().find(|(_, kind)| *kind == asked);
            found.map(|(name, _)| *name)
        }
        None => known(state["name"].as_str()?),
    }
}

fn underlined(text: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        match lines.last_mut() {
            Some(last) if line.trim() == "-" && !last.is_empty() => {
                *last = format!("## {last}\n");
            }
            _ => lines.push(line.to_owned()),
        }
    }
    lines.join("\n")
}

/// The Markdown the server writes for a text it was given.
fn spelled(text: &str) -> String {
    // A line above a lone mark is a heading.
    let text = underlined(text.trim());
    let lines = text.lines().map(|line| match line.strip_prefix("- ") {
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
            is_trashed: false,
            comments: Vec::new(),
            replies: Vec::new(),
        });
        n - 1
    }

    fn at(&self, id: &Value) -> Option<usize> {
        let is = |one: &Issue| *id == one.uuid || *id == one.number;
        self.issues.iter().position(is)
    }

    /// Writes what a call gives into an issue.
    fn write(&mut self, at: usize, given: &Map<String, Value>) -> Option<Value> {
        let state = match given.get("state") {
            Some(state) => Some(asked(state)?),
            None => None,
        };
        let text = |name: &str| given.get(name).and_then(Value::as_str);
        let issue = &mut self.issues[at];
        if let Some(title) = text("title") {
            issue.title = title.into();
        }
        if let Some(description) = text("description") {
            issue.description = spelled(description);
        }
        if let Some(project) = given.get("project") {
            issue.project = Some(project["id"].as_str()?.into());
        }
        issue.state = state.unwrap_or(issue.state);
        Some(json!({ "issue": { "id": issue.uuid, "title": issue.title,
                                 "identifier": issue.number } }))
    }

    fn answer(&mut self, tool: &str, given: &Map<String, Value>) -> Option<Value> {
        let select = given.get("select");
        match tool {
            "ListTeams" => {
                let query = given["query"].as_str()?.to_lowercase();
                let teams = [(OTHER, "Studio Annex", "ANX"), (TEAM, "Studio", "STU")];
                let fits = |(_, name, key): &(&str, &str, &str)| {
                    name.to_lowercase().contains(&query) || key.to_lowercase().contains(&query)
                };
                let teams = teams.into_iter().filter(fits);
                let teams =
                    teams.map(|(id, name, key)| json!({ "id": id, "name": name, "key": key }));
                let (all, mut page) = listed(teams.collect(), given, select?);
                let total = page["totalCount"].take();
                page.as_object_mut()?.remove("totalCount");
                Some(json!({ "totalCount": total, "page": page, "teams": all }))
            }
            "ListProjects" => {
                assert_eq!(given["view"], json!({ "type": "Team", "teamId": TEAM }));
                let names = [(OTHER, "Spring show, later"), (PROJECT, "Spring show")];
                let all = names.map(|(id, name)| json!({ "id": id, "name": name }));
                let (all, page) = listed(all.into(), given, select?);
                Some(json!({ "totalCount": page["totalCount"], "projects": all,
                             "page": { "offset": page["offset"], "count": page["count"] } }))
            }
            "ListIssues" => {
                let view = json!({ "type": "Team", "teamId": TEAM, "facet": "all",
                                   "includeSubTeams": false });
                assert_eq!(given["view"], view);
                // What changes while it is read must not move between pages.
                assert_eq!(
                    (&given["orderBy"], &given["orderDirection"]),
                    (&"createdAt".into(), &"ASC".into())
                );
                let there = self
                    .issues
                    .iter()
                    .filter(|one| !one.is_archived && !one.is_trashed);
                let is_meant = |one: &Value| meant(&given["filter"], one);
                let there = there.map(shown).filter(is_meant).collect();
                let (all, mut page) = listed(there, given, select?);
                page.as_object_mut()?.remove("totalCount");
                let answer = json!({ "generatedFilter": understood(&given["filter"]),
                                     "page": page, "issues": all });
                if std::mem::take(&mut self.loses_one) {
                    self.issues[0].is_archived = true;
                }
                Some(answer)
            }
            "RetrieveEntities" => {
                let asked = &given["entities"][0];
                let select = &given["selectByType"][asked["type"].as_str()?];
                let one = match asked["type"].as_str()? {
                    "Team" => (asked["id"] == TEAM)
                        .then(|| json!({ "id": TEAM, "name": "Studio", "key": "STU" })),
                    "Issue" => self.at(&asked["id"]).map(|at| shown(&self.issues[at])),
                    other => panic!("nobody asks for a {other}"),
                };
                let one = one.map(|one| picked(&one, select));
                let one = one.map(|mut one| {
                    one["type"] = asked["type"].clone();
                    one["entityName"] = asked["type"].clone();
                    one
                });
                Some(json!({ "entities": one.into_iter().collect::<Value>() }))
            }
            "CreateIssue" => {
                assert_eq!(given["team"], json!({ "id": TEAM }));
                let at = self.enter("", "", "Backlog");
                self.write(at, given)
            }
            "UpdateIssue" => self.write(self.at(&given["issue"]["id"])?, given),
            "PostComment" => {
                let target = &given["target"];
                assert_eq!(target["type"], "Issue");
                let at = self.at(&target["id"])?;
                self.issues[at]
                    .comments
                    .push(given["body"].as_str()?.into());
                Some(
                    json!({ "comment": { "type": "Comment", "id": "00000000-0000-4000-9000-00000000000c",
                                         "parent": { "type": "Issue", "id": target["id"] } } }),
                )
            }
            other => panic!("nobody calls {other}"),
        }
    }
}

fn replies(issue: &Issue, to: usize) -> Value {
    let all = issue.replies.iter().filter(|(at, _)| *at == to).enumerate();
    let all = all.map(|(n, (_, body))| {
        json!({ "id": format!("00000000-0000-4000-a000-{n:012}"), "body": body,
                "createdAt": format!("2026-12-21T09:00:{n:02}.000Z"),
                "author": { "id": "u2", "type": "User", "name": "Mika" },
                "replies": [] })
    });
    all.collect()
}

/// All the server says of an issue, its latest comment first.
fn shown(issue: &Issue) -> Value {
    let kind = STATES.iter().find(|(name, _)| *name == issue.state);
    let comments = issue.comments.iter().enumerate().rev().map(|(n, body)| {
        json!({ "id": format!("00000000-0000-4000-9000-{n:012}"), "body": body,
                "createdAt": format!("2026-12-20T09:{:02}:{:02}.000Z", n / 60, n % 60),
                "author": { "id": "u1", "type": "User", "name": "Rin" },
                "replies": replies(issue, n) })
    });
    let mut all = json!({
        "id": issue.uuid, "title": issue.title,
        "description": (!issue.description.is_empty()).then_some(&issue.description),
        "statusType": kind.unwrap().1, "comments": comments.collect::<Value>(),
        "project": issue.project.as_ref().map(|id| json!({ "id": id, "name": "Spring show" })),
        "url": format!("https://linear.example/issue/{}", issue.number),
        "archivedAt": issue.is_archived.then_some("2026-12-20T09:00:00.000Z"),
    });
    if issue.is_trashed {
        all["trashed"] = true.into();
    }
    all
}

/// Whether an issue is of those a filter is for. The values are those the server
/// tells of for each field.
fn meant(filter: &Value, issue: &Value) -> bool {
    filter.as_object().unwrap().iter().all(|(field, how)| {
        let has = match field.as_str() {
            "statusType" => &issue["statusType"],
            "project" => &issue["project"]["id"],
            other => panic!("nobody filters by {other}"),
        };
        match &how["$is"] {
            Value::Array(all) => all.contains(has),
            one => one == has,
        }
    })
}

/// What the server says it made of a filter, on one line.
fn understood(filter: &Value) -> String {
    let mut all = vec![json!({ "state": { "type": { "in": filter["statusType"]["$is"] } } })];
    if let Some(project) = filter.get("project") {
        all.push(json!({ "project": { "id": { "eq": project["$is"] } } }));
    }
    json!({ "and": all }).to_string()
}

/// The fields that were asked for, and those that always come along. The server
/// refuses a field it does not know.
fn picked(all: &Value, select: &Value) -> Value {
    let mut picked = json!({ "id": all["id"] });
    if all["trashed"] == true {
        picked["trashed"] = true.into();
    }
    // These come along wherever they are.
    for name in ["type", "replies"] {
        if let Some(value) = all.get(name) {
            picked[name] = value.clone();
        }
    }
    for (field, how) in select.as_object().expect("it says which fields") {
        let value = all
            .get(field)
            .unwrap_or_else(|| panic!("there is no field {field}"));
        picked[field] = match (how, value) {
            (Value::Object(how), Value::Array(all)) => {
                window(all, how.get("offset"), how.get("limit"), &how["select"])
            }
            (Value::Object(_), Value::Null) => Value::Null,
            (Value::Object(how), one) => self::picked(one, &how["select"]),
            _ => value.clone(),
        };
    }
    picked
}

/// The items of a page, and what is said of it.
fn listed(all: Vec<Value>, given: &Map<String, Value>, select: &Value) -> (Value, Value) {
    let mut listed = window(&all, given.get("skip"), given.get("limit"), select);
    (listed["items"].take(), listed["page"].take())
}

fn window(all: &[Value], from: Option<&Value>, limit: Option<&Value>, select: &Value) -> Value {
    let number = |value: Option<&Value>| value.and_then(Value::as_u64).map(|n| n as usize);
    let from = number(from).unwrap_or(0).min(all.len());
    let to = (from + number(limit).expect("it says how many")).min(all.len());
    let items: Vec<Value> = all[from..to]
        .iter()
        .map(|one| picked(one, select))
        .collect();
    json!({
        "page": { "offset": from, "count": items.len(), "totalCount": all.len(),
                  "hasMore": to < all.len() },
        "items": items,
    })
}
