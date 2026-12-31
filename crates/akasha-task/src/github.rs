//! A board of GitHub Projects, through the tools of GitHub's own MCP server.

use super::content::hash;
use super::error::{Result, TaskError, Trouble};
use super::tracker::{Comment, Edit, Item, Stage, Tracker};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;

pub const GITHUB_PROJECT: &str = "github-project";

/// The field of a board its columns are the options of.
const STATUS: &str = "Status";
/// The most GitHub gives at once.
const PAGE: u64 = 50;
const COMMENT_PAGE: u64 = 100;
const COMMENTS: usize = 20;
/// So many pages end any reading: one without an end must not go on for ever.
const PAGES: usize = 200;

/// Calls a tool of the account the board is reached with, and returns what the
/// service answered. A key goes with every call that changes something.
pub trait Calls {
    fn call(&self, tool: &str, arguments: Map<String, Value>, key: Option<&str>) -> Result<Value>;
}

/// The board as the person set it.
#[derive(Debug, Clone)]
pub struct Project {
    /// Its title.
    pub board: String,
    /// The person or organization it belongs to; without one, whose account it
    /// is.
    pub owner: Option<String>,
    /// Where new items become issues, as `owner/name`. The tools make no item
    /// that is only on the board.
    pub repository: Option<String>,
    pub columns: Columns,
}

/// What the board calls each stage.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Columns {
    pub not_started: String,
    pub in_progress: String,
    pub done: String,
}

impl Default for Columns {
    fn default() -> Self {
        Self {
            not_started: "Todo".into(),
            in_progress: "In Progress".into(),
            done: "Done".into(),
        }
    }
}

impl Columns {
    fn name(&self, stage: Stage) -> &str {
        match stage {
            Stage::NotStarted => &self.not_started,
            Stage::InProgress => &self.in_progress,
            Stage::Done => &self.done,
        }
    }

    /// A column the settings do not name lies somewhere between the others.
    fn stage(&self, column: Option<&str>) -> Stage {
        let is = |stage| {
            let name = self.name(stage).trim().to_lowercase();
            column.is_none_or(|column| column.trim().to_lowercase() == name)
        };
        [Stage::NotStarted, Stage::Done]
            .into_iter()
            .find(|stage| is(*stage))
            .unwrap_or(Stage::InProgress)
    }
}

/// The board as GitHub names it.
struct Board {
    owner: String,
    owner_type: &'static str,
    number: u64,
}

/// The issue behind an item.
#[derive(Clone)]
struct Issue {
    owner: String,
    name: String,
    number: u64,
}

pub struct GithubProject {
    project: Project,
    calls: Box<dyn Calls + Send>,
    board: OnceCell<Board>,
    /// The issues of the items read so far. A draft has none.
    issues: RefCell<HashMap<String, Option<Issue>>>,
}

impl GithubProject {
    pub fn new(project: Project, calls: Box<dyn Calls + Send>) -> Self {
        Self {
            project,
            calls,
            board: OnceCell::new(),
            issues: RefCell::default(),
        }
    }

    fn call(&self, tool: &str, arguments: Value, key: Option<String>) -> Result<Value> {
        let Value::Object(arguments) = arguments else {
            return Err(unreadable());
        };
        let method = arguments.get("method").and_then(Value::as_str);
        let method = method.map(str::to_owned);
        let answer = self.calls.call(tool, arguments, key.as_deref())?;
        Ok(inner(method.as_deref(), answer))
    }

    fn board(&self) -> Result<&Board> {
        if self.board.get().is_none() {
            let found = self.find_board()?;
            let _ = self.board.set(found);
        }
        self.board.get().ok_or_else(unreadable)
    }

    fn find_board(&self) -> Result<Board> {
        let (owner, owner_type) = match &self.project.owner {
            Some(owner) => {
                // Whether that is a person or an organization is known only
                // from their boards. GitHub finds an organization as a person
                // too, with the same boards, but works on none of them then.
                let shown = self.boards(owner, None, None)?;
                let shown = list(&shown, "projects")?;
                let is_organization = |one| text(one, "owner_type") == Some("org");
                match shown.iter().any(is_organization) {
                    true => (owner.clone(), "org"),
                    false => (owner.clone(), "user"),
                }
            }
            None => {
                let me = self.call("get_me", json!({}), None)?;
                (
                    text(&me, "login").ok_or_else(unreadable)?.to_owned(),
                    "user",
                )
            }
        };
        match self.boards_named(&owner, owner_type)?[..] {
            [number] => Ok(Board {
                owner,
                owner_type,
                number,
            }),
            [] => Err(TaskError::UnknownBoard),
            _ => Err(TaskError::SeveralBoards),
        }
    }

    fn boards(&self, owner: &str, kind: Option<&str>, after: Option<&str>) -> Result<Value> {
        let mut asked = json!({ "method": "list_projects", "owner": owner, "perPage": PAGE });
        for (name, value) in [("owner_type", kind), ("after", after)] {
            if let Some(value) = value {
                asked[name] = value.into();
            }
        }
        self.call("projects_list", asked, None)
    }

    /// The numbers of the open boards with the name in the settings.
    fn boards_named(&self, owner: &str, kind: &str) -> Result<Vec<u64>> {
        let read = |after: Option<&str>| self.boards(owner, Some(kind), after);
        let mut found = Vec::new();
        for one in pages("projects", read)? {
            if is_open(&one) && text(&one, "title") == Some(&self.project.board) {
                found.push(one["number"].as_u64().ok_or_else(unreadable)?);
            }
        }
        Ok(found)
    }

    /// The arguments that name the board, with these besides.
    fn on_board(&self, method: &str, more: Value) -> Result<Value> {
        let board = self.board()?;
        let mut asked = json!({
            "method": method, "owner": board.owner, "owner_type": board.owner_type,
            "project_number": board.number,
        });
        for (name, value) in more.as_object().into_iter().flatten() {
            asked[name] = value.clone();
        }
        Ok(asked)
    }

    /// What the board says of an item, without its text. Nothing for a pull
    /// request, which is no open work of its own, for what was archived and for
    /// what this account may not see.
    fn item(&self, shown: &Value) -> Result<Option<Item>> {
        let kind = plain(text(shown, "content_type").unwrap_or_default());
        let content = &shown["content"];
        let is_away = !shown["archived_at"].is_null() || content.is_null();
        if is_away || !["issue", "draftissue"].contains(&kind.as_str()) {
            return Ok(None);
        }
        let issue = match kind.as_str() {
            "issue" => Some(Issue::of(content).ok_or_else(unreadable)?),
            _ => None,
        };
        let id = shown["id"].as_u64().ok_or_else(unreadable)?.to_string();
        let takes_words = issue.is_some();
        self.issues.borrow_mut().insert(id.clone(), issue);
        let fields = shown["fields"].as_array();
        let mut fields = fields.into_iter().flatten();
        let status = fields.find(|one| text(one, "name") == Some(STATUS));
        let status = status.and_then(|one| text(&one["value"], "name"));
        Ok(Some(Item {
            id,
            url: text(content, "html_url").map(str::to_owned),
            title: title(content).unwrap_or_default(),
            body: None,
            stage: self.project.columns.stage(status),
            takes_words,
            comments: Vec::new(),
            comments_more: false,
        }))
    }

    fn get(&self, id: &str) -> Result<Value> {
        let id: u64 = id.parse().map_err(|_| unreadable())?;
        let more = json!({ "item_id": id, "field_names": [STATUS] });
        let asked = self.on_board("get_project_item", more)?;
        self.call("projects_get", asked, None)
    }

    fn issue(&self, id: &str) -> Result<Option<Issue>> {
        let known = self.issues.borrow().get(id).cloned();
        match known {
            Some(issue) => Ok(issue),
            None => {
                self.item(&self.get(id)?)?.ok_or_else(gone)?;
                Ok(self.issues.borrow().get(id).cloned().flatten())
            }
        }
    }

    fn issue_to_write(&self, id: &str) -> Result<Issue> {
        self.issue(id)?.ok_or(TaskError::Unsupported(
            "a draft on the board takes no words from here; make it an issue first",
        ))
    }

    fn put(&self, id: u64, stage: Stage, key: &str) -> Result<()> {
        let column = self.project.columns.name(stage);
        let field = json!({ "name": STATUS, "value": column });
        let more = json!({ "item_id": id, "updated_field": field });
        let asked = self.on_board("update_project_item", more)?;
        self.call("projects_write", asked, Some(step(key, "stage")))
            .map(drop)
    }

    fn latest_comments(&self, issue: &Issue, total: u64) -> Result<Vec<Comment>> {
        let last = total.div_ceil(COMMENT_PAGE).max(1);
        // The last page can hold fewer than are shown.
        let from = match total % COMMENT_PAGE {
            rest if rest != 0 && rest < COMMENTS as u64 && last > 1 => last - 1,
            _ => last,
        };
        let mut found = Vec::new();
        for page in from..=last {
            let more = json!({ "method": "get_comments", "page": page, "perPage": COMMENT_PAGE });
            let shown = self.call("issue_read", issue.arguments(more), None)?;
            let shown = shown.as_array().ok_or_else(unreadable)?;
            found.extend(shown.iter().map(|one| Comment {
                by: text(&one["user"], "login").map(str::to_owned),
                at: text(one, "created_at").map(str::to_owned),
                text: text(one, "body").unwrap_or_default().to_owned(),
            }));
        }
        let more = found.len().saturating_sub(COMMENTS);
        Ok(found.split_off(more))
    }
}

impl Tracker for GithubProject {
    fn list_open(&self) -> Result<Vec<Item>> {
        let read = |after: Option<&str>| {
            let mut more = json!({ "perPage": PAGE, "field_names": [STATUS] });
            if let Some(after) = after {
                more["after"] = after.into();
            }
            let asked = self.on_board("list_project_items", more)?;
            self.call("projects_list", asked, None)
        };
        let mut found = Vec::new();
        for shown in pages("items", read)? {
            found.extend(self.item(&shown)?);
        }
        found.retain(|item| item.stage != Stage::Done);
        Ok(found)
    }

    fn read(&self, id: &str, comments: bool) -> Result<Item> {
        let mut item = self.item(&self.get(id)?)?.ok_or_else(gone)?;
        item.body = Some(String::new());
        let Some(issue) = self.issue(id)? else {
            return Ok(item);
        };
        let shown = issue.arguments(json!({ "method": "get" }));
        let shown = self.call("issue_read", shown, None)?;
        item.title = title(&shown).ok_or_else(unreadable)?;
        item.body = Some(text(&shown, "body").unwrap_or_default().to_owned());
        let total = shown["comments"].as_u64().unwrap_or_default();
        if comments && total > 0 {
            item.comments = self.latest_comments(&issue, total)?;
            item.comments_more = total > item.comments.len() as u64;
        }
        Ok(item)
    }

    fn create(&self, title: &str, body: &str, key: &str) -> Result<Item> {
        let repository = self.project.repository.as_deref();
        let repository = repository.and_then(|name| name.split_once('/'));
        let (owner, name) = repository.ok_or(TaskError::Configuration(
            "the tracker names no repository for new items",
        ))?;
        // Before there is an issue that would then lie on no board.
        self.board()?;
        let mut asked = json!({ "method": "create", "owner": owner, "repo": name, "title": title });
        if !body.is_empty() {
            asked["body"] = body.into();
        }
        let made = self.call("issue_write", asked, Some(step(key, "issue")))?;
        let number = text(&made, "url")
            .and_then(|url| url.rsplit('/').next())
            .and_then(|number| number.parse::<u64>().ok())
            .ok_or_else(unreadable)?;
        let more = json!({ "item_type": "issue", "item_owner": owner, "item_repo": name,
                           "issue_number": number });
        let asked = self.on_board("add_project_item", more)?;
        let added = self.call("projects_write", asked, Some(step(key, "board")))?;
        let id = added["item_id"].as_u64().ok_or_else(unreadable)?;
        // A board can put what is new into a column by itself.
        let shown = self.get(&id.to_string())?;
        let mut item = self.item(&shown)?.ok_or_else(gone)?;
        let column = self.project.columns.name(Stage::NotStarted);
        let fields = shown["fields"].as_array().into_iter().flatten();
        let has_one = fields
            .into_iter()
            .any(|one| text(one, "name") == Some(STATUS) && !one["value"].is_null());
        if !has_one && !column.is_empty() {
            self.put(id, Stage::NotStarted, key)?;
        }
        item.title = title_once_there(title);
        item.body = Some(visible(body));
        Ok(item)
    }

    fn once_there(&self, edit: Edit) -> Edit {
        Edit {
            title: edit.title.map(|title| title_once_there(&title)),
            body: edit.body.map(|body| visible(&body)),
            ..edit
        }
    }

    fn change(&self, id: &str, edit: &Edit, key: &str) -> Result<()> {
        if edit.has_words() {
            let issue = self.issue_to_write(id)?;
            let mut asked = issue.arguments(json!({ "method": "update" }));
            for (name, value) in [("title", &edit.title), ("body", &edit.body)] {
                if let Some(value) = value {
                    asked[name] = value.as_str().into();
                }
            }
            self.call("issue_write", asked, Some(step(key, "words")))?;
        }
        if let Some(stage) = edit.stage {
            self.put(id.parse().map_err(|_| unreadable())?, stage, key)?;
        }
        Ok(())
    }

    fn comment(&self, id: &str, text: &str, key: &str) -> Result<()> {
        let asked = self.issue_to_write(id)?.arguments(json!({ "body": text }));
        self.call("add_issue_comment", asked, Some(step(key, "comment")))
            .map(drop)
    }
}

impl Issue {
    fn of(content: &Value) -> Option<Self> {
        let (owner, name) = text(content, "repository")?.split_once('/')?;
        Some(Self {
            owner: owner.into(),
            name: name.into(),
            number: content["number"].as_u64()?,
        })
    }

    fn arguments(&self, mut more: Value) -> Value {
        more["owner"] = self.owner.as_str().into();
        more["repo"] = self.name.as_str().into();
        more["issue_number"] = self.number.into();
        more
    }
}

/// What all pages hold together. One that is missing is an error.
fn pages(field: &str, read: impl Fn(Option<&str>) -> Result<Value>) -> Result<Vec<Value>> {
    let mut found = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..PAGES {
        let page = read(after.as_deref())?;
        found.extend(list(&page, field)?.iter().cloned());
        if page["pageInfo"]["hasNextPage"] != true {
            return Ok(found);
        }
        let next = text(&page["pageInfo"], "nextCursor").ok_or_else(unreadable)?;
        after = Some(next.to_owned());
    }
    Err(unreadable())
}

/// What the service answered to a method. To a client of the MCP version
/// 2026-07-28 or later it names the method, and puts the answer it gives older
/// ones below the name of what it is.
fn inner(method: Option<&str>, mut answer: Value) -> Value {
    let name = match method {
        Some("list_projects") => "projects",
        Some("list_project_items") => "items",
        Some("get_project_item") => "item",
        Some("add_project_item") => "added",
        Some("create" | "get") => "issue",
        Some("get_comments") => "comments",
        _ => return answer,
    };
    match answer["method"].is_string() {
        true => answer[name].take(),
        false => answer,
    }
}

/// Whether a board is open. The service gives one that never was closed the
/// first day there is.
fn is_open(board: &Value) -> bool {
    text(board, "closed_at").is_none_or(|closed| closed.starts_with("0001-"))
}

fn list<'a>(shown: &'a Value, field: &str) -> Result<&'a [Value]> {
    match shown.get(field) {
        Some(Value::Array(all)) => Ok(all),
        // The service says so where it looked for both kinds of owners and
        // found nothing.
        Some(Value::Null) => Ok(&[]),
        _ => Err(unreadable()),
    }
}

fn text<'a>(value: &'a Value, field: &str) -> Option<&'a str> {
    value[field].as_str()
}

/// The title of an item, which the service escapes.
fn title(shown: &Value) -> Option<String> {
    text(shown, "title").map(unescaped)
}

fn unescaped(text: &str) -> String {
    let marks = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
    ];
    let text = marks.iter().fold(text.to_owned(), |text, (name, mark)| {
        text.replace(name, mark)
    });
    // Last, or what was escaped twice would be read as escaped once.
    text.replace("&amp;", "&")
}

/// What [`title`] reads once this was written: the service hands titles out
/// without tags.
fn title_once_there(title: &str) -> String {
    let title = visible(title);
    let mut found = String::new();
    let mut rest = title.as_str();
    while let Some((before, after)) = rest.split_once('<') {
        found.push_str(before);
        let begins_tag = |c: char| c.is_ascii_alphabetic() || "/!?".contains(c);
        rest = match after.starts_with(begins_tag) {
            true => after.split_once('>').map_or("", |(_, rest)| rest),
            false => {
                found.push('<');
                after
            }
        };
    }
    unescaped(&(found + rest))
}

/// A text as the service hands it out: without most of the characters nobody
/// sees. One that joins others to a single sign stays.
fn visible(text: &str) -> String {
    let is_hidden = |c: char| {
        matches!(c,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200c}' | '\u{200e}'
            | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{e0001}' | '\u{e0020}'..='\u{e007f}')
    };
    text.chars().filter(|c| !is_hidden(*c)).collect()
}

/// A name of the service's without what only its spelling adds.
fn plain(name: &str) -> String {
    name.replace('_', "").to_lowercase()
}

/// The key of one step. That of the whole may be longer than Gate takes.
fn step(key: &str, name: &str) -> String {
    format!("task:{}:{name}", hash(key))
}

/// The service answered something else than it is known to.
fn unreadable() -> TaskError {
    TaskError::tracker(Trouble::Failed)
}

fn gone() -> TaskError {
    TaskError::tracker(Trouble::Gone)
}
