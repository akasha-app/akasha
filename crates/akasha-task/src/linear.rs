//! The issues of a team in Linear, through the tools of Linear's own MCP server.

use super::calls::{COMMENTS, Calls, PAGES, gone, step, text, unreadable};
use super::error::Result;
use super::tracker::{Comment, Edit, Item, Stage, Tracker};
use serde::Deserialize;
use serde_json::{Value, json};
use std::cell::OnceCell;

pub const LINEAR: &str = "linear";

/// The most Linear gives at once.
const PAGE: usize = 250;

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
    fn of(&self, stage: Stage) -> &str {
        let (name, kind) = match stage {
            Stage::NotStarted => (&self.not_started, "unstarted"),
            Stage::InProgress => (&self.in_progress, "started"),
            Stage::Done => (&self.done, "completed"),
        };
        name.as_deref().unwrap_or(kind)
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

    fn call(&self, tool: &str, arguments: Value, key: Option<String>) -> Result<Value> {
        let Value::Object(arguments) = arguments else {
            return Err(unreadable());
        };
        self.calls.call(tool, arguments, key.as_deref())
    }

    /// A name that fits nothing gives an empty list of issues instead of an
    /// error, and every task would end. So it is looked up first.
    fn found(&self) -> Result<&Found> {
        if self.found.get().is_none() {
            let id = |tool: &str, name: &str| {
                let shown = self.call(tool, json!({ "query": name }), None)?;
                let id = text(&shown, "id").filter(|id| !id.is_empty());
                id.map(str::to_owned).ok_or_else(unreadable)
            };
            let project = self.team.project.as_deref();
            let _ = self.found.set(Found {
                team: id("get_team", &self.team.team)?,
                project: project.map(|name| id("get_project", name)).transpose()?,
            });
        }
        self.found.get().ok_or_else(unreadable)
    }

    fn save(&self, id: &str, edit: &Edit, key: String) -> Result<()> {
        let state = edit.stage.map(|stage| self.team.states.of(stage));
        let mut asked = json!({ "id": id });
        let given = [
            ("title", edit.title.as_deref()),
            ("description", edit.body.as_deref()),
            ("state", state),
        ];
        for (name, value) in given {
            if let Some(value) = value {
                asked[name] = value.into();
            }
        }
        self.call("save_issue", asked, Some(key)).map(drop)
    }

    fn comments(&self, id: &str) -> Result<(Vec<Comment>, bool)> {
        let asked = json!({ "issueId": id, "limit": PAGE, "orderBy": "createdAt" });
        let shown = self.call("list_comments", asked, None)?;
        let all = shown["comments"].as_array().ok_or_else(unreadable)?;
        let mut found: Vec<Comment> = all
            .iter()
            .map(|one| Comment {
                by: text(&one["author"], "name").map(str::to_owned),
                at: text(one, "createdAt").map(str::to_owned),
                text: text(one, "body").unwrap_or_default().to_owned(),
            })
            .collect();
        found.sort_by(|a, b| a.at.cmp(&b.at));
        let more = found.len().saturating_sub(COMMENTS);
        let has_more = more > 0 || shown["hasNextPage"] == true;
        Ok((found.split_off(more), has_more))
    }
}

/// An issue without its text, which a list shortens. Its number changes with its
/// team, so it goes by the id that never does.
fn item(shown: &Value) -> Result<Item> {
    let field = |name| text(shown, name).map(str::to_owned).ok_or_else(unreadable);
    Ok(Item {
        id: field("uuid")?,
        url: text(shown, "url").map(str::to_owned),
        title: field("title")?,
        body: None,
        stage: match field("statusType")?.as_str() {
            "triage" | "backlog" | "unstarted" => Stage::NotStarted,
            "completed" | "canceled" | "duplicate" => Stage::Done,
            _ => Stage::InProgress,
        },
        takes_words: true,
        comments: Vec::new(),
        comments_more: false,
    })
}

fn whole_item(shown: &Value) -> Result<Item> {
    Ok(Item {
        body: Some(text(shown, "description").unwrap_or_default().to_owned()),
        ..item(shown)?
    })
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
        let mut asked = json!({
            "team": team, "limit": PAGE, "orderBy": "createdAt",
            "fields": ["uuid", "title", "url", "statusType"],
        });
        if let Some(project) = project {
            asked["project"] = project.as_str().into();
        }
        let mut found = Vec::new();
        for _ in 0..PAGES {
            let page = self.call("list_issues", asked.clone(), None)?;
            for shown in page["issues"].as_array().ok_or_else(unreadable)? {
                found.push(item(shown)?);
            }
            match page["hasNextPage"].as_bool().ok_or_else(unreadable)? {
                true => asked["cursor"] = text(&page, "cursor").ok_or_else(unreadable)?.into(),
                false => {
                    found.retain(|item| item.stage != Stage::Done);
                    return Ok(found);
                }
            }
        }
        Err(unreadable())
    }

    fn read(&self, id: &str, comments: bool) -> Result<Item> {
        let fields = [
            "uuid",
            "title",
            "description",
            "url",
            "statusType",
            "archivedAt",
        ];
        let shown = self.call("get_issue", json!({ "id": id, "fields": fields }), None)?;
        if !shown["archivedAt"].is_null() {
            return Err(gone());
        }
        let mut item = whole_item(&shown)?;
        if comments {
            (item.comments, item.comments_more) = self.comments(id)?;
        }
        Ok(item)
    }

    fn create(&self, title: &str, body: &str, key: &str) -> Result<Item> {
        let Found { team, project } = self.found()?;
        let mut asked = json!({ "title": title, "team": team });
        if !body.is_empty() {
            asked["description"] = body.into();
        }
        // Without one the team puts it where its new issues begin.
        let state = &self.team.states.not_started;
        for (name, value) in [("project", project), ("state", state)] {
            if let Some(value) = value {
                asked[name] = value.as_str().into();
            }
        }
        whole_item(&self.call("save_issue", asked, Some(step(key, "issue")))?)
    }

    fn once_there(&self, edit: Edit) -> Edit {
        edit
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
        self.save(id, edit, step(key, "issue"))
    }

    fn comment(&self, id: &str, text: &str, key: &str) -> Result<()> {
        let asked = json!({ "issueId": id, "body": text });
        self.call("save_comment", asked, Some(step(key, "comment")))
            .map(drop)
    }
}
