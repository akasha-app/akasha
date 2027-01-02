//! The issues of a team in Linear, through the tools of Linear's own MCP server.

mod answers;
mod layout;

use super::calls::{COMMENTS, Calls, PAGES, gone, step, unknown_answer, unreadable};
use super::error::Result;
use super::tracker::{Comment, Edit, Item, Stage, Tracker};
use answers::{id, is_id, window};
use layout::Said;
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::OnceCell;

pub const LINEAR: &str = "linear";

/// The team as the person set it.
#[derive(Debug, Clone)]
pub struct Team {
    /// Its name, its key or its id.
    pub team: String,
    /// One of its projects, if only the issues of that are meant.
    pub project: Option<String>,
    pub states: States,
}

/// The states issues are moved to. Without a name it is the one Linear takes for
/// the kind, of which a team can have several.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct States {
    pub not_started: Option<String>,
    pub in_progress: Option<String>,
    pub done: Option<String>,
}

impl States {
    /// The state as a call names it.
    fn of(&self, stage: Stage) -> Value {
        let (name, kind) = match stage {
            Stage::NotStarted => (&self.not_started, "unstarted"),
            Stage::InProgress => (&self.in_progress, "started"),
            Stage::Done => (&self.done, "completed"),
        };
        match name {
            Some(name) => json!({ "name": name }),
            None => json!({ "type": kind }),
        }
    }
}

/// The ids of the team and of its project.
struct Found {
    team: String,
    project: Option<String>,
}

pub struct Linear {
    team: Team,
    calls: Box<dyn Calls + Send>,
    found: OnceCell<Found>,
}

impl Linear {
    pub fn new(team: Team, calls: Box<dyn Calls + Send>) -> Self {
        Self {
            team,
            calls,
            found: OnceCell::new(),
        }
    }

    fn ask(&self, tool: &str, arguments: Value, key: Option<String>) -> Result<Said> {
        let Value::Object(arguments) = arguments else {
            return Err(unreadable());
        };
        match self.calls.call(tool, arguments, key.as_deref())? {
            Value::String(answer) => Said::parse(&answer),
            _ => Err(unknown_answer()),
        }
    }

    /// Everything a tool lists under this name. Its pages are counted from the start, so that one
    /// that goes meanwhile moves the next ones past the reader. So each page
    /// begins with the last of the one before, or all is read anew.
    fn all(&self, tool: &str, name: &str, mut asked: Value) -> Result<Vec<Said>> {
        asked["limit"] = answers::PAGE.into();
        let mut found: Vec<Said> = Vec::new();
        for _ in 0..PAGES {
            let from = found.len().saturating_sub(1);
            asked["skip"] = from.into();
            let page = self.ask(tool, asked.clone(), None)?;
            let (items, has_more) = window(&page, name, from)?;
            let new = match found.last() {
                None => items,
                Some(last) => match items.split_first() {
                    Some((first, new)) if id(first)? == id(last)? => new,
                    _ => {
                        found.clear();
                        continue;
                    }
                },
            };
            if has_more && new.is_empty() {
                break;
            }
            found.extend_from_slice(new);
            if !has_more {
                return Ok(found);
            }
        }
        Err(unreadable())
    }

    /// The one entity with this id, with these of its fields.
    fn retrieve(&self, kind: &str, id: &str, select: Value) -> Result<Said> {
        let asked = json!({
            "entities": [{ "type": kind, "id": id }],
            "selectByType": { kind: select },
        });
        let shown = self.ask("RetrieveEntities", asked, None)?;
        answers::entity(&shown, id)?.cloned().ok_or_else(gone)
    }

    /// Nothing says what a list of a team that is not there looks like, and an
    /// empty one would end every task. So both are looked up first.
    fn found(&self) -> Result<&Found> {
        if self.found.get().is_none() {
            let team = self.find_team(&self.team.team)?;
            let project = self.team.project.as_deref();
            let project = project.map(|name| self.find_project(&team, name));
            let _ = self.found.set(Found {
                project: project.transpose()?,
                team,
            });
        }
        self.found.get().ok_or_else(unreadable)
    }

    fn find_team(&self, name: &str) -> Result<String> {
        // Teams are looked for by name and by key only.
        if is_id(name) {
            let team = self.retrieve("Team", name, answers::of_a_team());
            return Ok(id(&team?)?.to_owned());
        }
        let select = answers::of_a_team();
        let teams = self.all(
            "ListTeams",
            "teams",
            json!({ "query": name, "select": select }),
        )?;
        let mut named = Vec::new();
        for team in &teams {
            let (its_name, key) = answers::team(team)?;
            if key.eq_ignore_ascii_case(name) {
                return Ok(id(team)?.to_owned());
            }
            if its_name == name {
                named.push(id(team)?);
            }
        }
        only(&named)
    }

    fn find_project(&self, team: &str, name: &str) -> Result<String> {
        let projects = json!({
            "view": { "type": "Team", "teamId": team },
            "orderBy": "createdAt", "orderDirection": "ASC",
            "select": answers::of_a_project(),
        });
        let projects = self.all("ListProjects", "projects", projects)?;
        let mut named = Vec::new();
        for project in &projects {
            let id = id(project)?;
            if answers::project(project)? == name || id == name {
                named.push(id);
            }
        }
        only(&named)
    }

    /// The latest comments, and whether there are more. Nothing says in which
    /// order they come.
    fn comments(&self, id: &str) -> Result<(Vec<Comment>, bool)> {
        let mut found: Vec<Comment> = Vec::new();
        let mut from = 0;
        let mut lacks_some = false;
        for _ in 0..PAGES {
            let shown = self.retrieve("Issue", id, answers::of_its_comments(from))?;
            let read = answers::comments(&shown, from)?;
            if read.has_more && read.threads == 0 {
                break;
            }
            lacks_some |= read.lacks_replies;
            from += read.threads;
            found.extend(read.all);
            if !read.has_more {
                found.sort_by(|a, b| a.at.cmp(&b.at));
                let more = found.len().saturating_sub(COMMENTS);
                return Ok((found.split_off(more), more > 0 || lacks_some));
            }
        }
        Err(unreadable())
    }
}

/// The one id there is. Names can be there twice.
fn only(named: &[&str]) -> Result<String> {
    match named {
        [one] => Ok((*one).to_owned()),
        _ => Err(unreadable()),
    }
}

/// The line with one mark for emphasis and without escapes. An underscore
/// inside a word belongs to the word.
fn same_marks(line: &str) -> String {
    let mut plain = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let escaped = chars.next_if(|next| c == '\\' && next.is_ascii_punctuation());
        plain.push(escaped.unwrap_or(c));
    }
    let is_letter = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let mut kept = String::new();
    for run in plain.chunk_by(|a, b| (*a == '_') == (*b == '_')) {
        let before = kept.chars().last();
        let after = plain.get(kept.chars().count() + run.len());
        match run[0] == '_' && !(is_letter(before.as_ref()) && is_letter(after)) {
            true => kept.extend(run.iter().map(|_| '*')),
            false => kept.extend(run),
        }
    }
    kept
}

impl Tracker for Linear {
    fn list_open(&self) -> Result<Vec<Item>> {
        let Found { team, project } = self.found()?;
        // An issue that changes while the pages are read keeps its place only in
        // the order they were made in.
        let asked = json!({
            "view": { "type": "Team", "teamId": team, "facet": "all",
                      "includeSubTeams": false },
            "filter": answers::open_ones(project.as_deref()),
            "orderBy": "createdAt", "orderDirection": "ASC",
            "select": answers::of_a_listed_issue(),
        });
        let shown = self.all("ListIssues", "issues", asked)?;
        // An issue of another project would come up as a task.
        let is_meant =
            |one: &Said| project.is_none() || answers::project_of(one) == project.as_deref();
        if !shown.iter().all(is_meant) {
            return Err(unknown_answer());
        }
        let items = shown.iter().map(answers::listed_issue);
        let mut items = items.collect::<Result<Vec<_>>>()?;
        items.retain(|item| item.stage != Stage::Done);
        Ok(items)
    }

    fn read(&self, id: &str, comments: bool) -> Result<Item> {
        let shown = self.retrieve("Issue", id, answers::of_its_state())?;
        if answers::is_gone(&shown)? {
            return Err(gone());
        }
        let words = self.retrieve("Issue", id, answers::of_its_words())?;
        let (title, body) = answers::words(&words)?;
        let mut item = answers::item(&shown, title)?;
        item.body = Some(body.to_owned());
        if comments {
            (item.comments, item.comments_more) = self.comments(id)?;
        }
        Ok(item)
    }

    fn create(&self, title: &str, body: &str, key: &str) -> Result<Item> {
        let Found { team, project } = self.found()?;
        let mut asked = json!({ "title": title, "team": { "id": team } });
        if !body.is_empty() {
            asked["description"] = body.into();
        }
        if let Some(project) = project {
            asked["project"] = json!({ "id": project });
        }
        // Without one the team puts it where its new issues begin.
        if self.team.states.not_started.is_some() {
            asked["state"] = self.team.states.of(Stage::NotStarted);
        }
        let made = self.ask("CreateIssue", asked, Some(step(key, "issue")))?;
        self.read(answers::made(&made)?, false)
    }

    fn once_there(&self, edit: Edit) -> Edit {
        edit
    }

    /// Nothing says that a long description is not cut. One that was asked for in
    /// part said so in lines of its own, which a text can hold as well, and no such
    /// line tells whether another one came whole.
    fn reads_whole(&self) -> bool {
        false
    }

    fn respells(&self) -> bool {
        true
    }

    /// Linear writes the Markdown anew from a form of its own: with other marks
    /// for lists and emphasis, other blank lines and more escapes.
    fn compared(&self, body: &str) -> String {
        let line = |line: &str| {
            let line = line.trim_start();
            let marks = ["- ", "* ", "+ "];
            let rest = marks.iter().find_map(|mark| line.strip_prefix(mark));
            same_marks(rest.unwrap_or(line))
        };
        let text: Vec<String> = body.lines().map(line).collect();
        let text = text.join(" ");
        let words: Vec<&str> = text.split_whitespace().collect();
        words.join(" ")
    }

    fn change(&self, id: &str, edit: &Edit, key: &str) -> Result<()> {
        let mut asked = json!({ "issue": { "id": id } });
        for (name, value) in [("title", &edit.title), ("description", &edit.body)] {
            if let Some(value) = value {
                asked[name] = value.as_str().into();
            }
        }
        if let Some(stage) = edit.stage {
            asked["state"] = self.team.states.of(stage);
        }
        let answer = self.ask("UpdateIssue", asked, Some(step(key, "issue")))?;
        answers::changed(&answer, id)
    }

    fn comment(&self, id: &str, text: &str, key: &str) -> Result<()> {
        let asked = json!({ "target": { "type": "Issue", "id": id }, "body": text });
        let answer = self.ask("PostComment", asked, Some(step(key, "comment")))?;
        answers::commented(&answer)
    }
}
