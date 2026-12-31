//! A stand-in for GitHub's tools as Gate hands them on, with one board. What it
//! answers has the shape that github/github-mcp-server gives a client of the MCP
//! version 2026-07-28, or, where a test wants that, the one it gives older ones.

use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

pub const OWNER: &str = "rin";
pub const REPOSITORY: &str = "rin/desk";
const PAGE: usize = 50;

/// What becomes of a call.
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
    Done(Value),
    /// The service says no.
    Failed,
    /// The account may not do it, so nothing was tried.
    NotAllowed,
    /// The person has to be asked.
    Waiting,
    Stopped,
    Unknown,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: u64,
    /// The number of its issue. A draft has none.
    pub issue: Option<u64>,
    pub kind: &'static str,
    pub title: String,
    pub body: String,
    pub status: Option<String>,
    pub archived: bool,
    pub comments: Vec<(String, String)>,
}

#[derive(Default)]
pub struct Room {
    pub entries: Vec<Entry>,
    /// Issues that are on no board yet.
    loose: Vec<Entry>,
    pub last: u64,
    /// Every call that was made, and with which key.
    pub calls: Vec<(String, Map<String, Value>, Option<String>)>,
    /// What becomes of the next calls of a tool that changes something.
    pub next: Vec<(&'static str, Came)>,
    /// What came of a call, by its key.
    kept: HashMap<String, Came>,
    pub is_away: bool,
    /// It answers as it does a client of an older version of MCP.
    pub speaks_older: bool,
    /// The owner is an organization.
    pub is_organization: bool,
    /// There is another open board of the same name.
    pub has_twin: bool,
}

#[derive(Clone, Default)]
pub struct Hub(Arc<Mutex<Room>>);

impl Hub {
    pub fn room(&self) -> MutexGuard<'_, Room> {
        self.0.lock().unwrap()
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.room().entries.clone()
    }

    /// Has the next call of the tool come to this.
    pub fn next(&self, tool: &'static str, came: Came) {
        self.room().next.push((tool, came));
    }

    /// The person lets pass what waits.
    pub fn decide(&self) {
        self.room().kept.retain(|_, came| *came != Came::Waiting);
    }

    /// The tools that were called since this was asked last.
    pub fn called(&self) -> Vec<String> {
        let calls = std::mem::take(&mut self.room().calls);
        let name = |(tool, arguments, _): (String, Map<String, Value>, _)| match arguments
            .get("method")
            .and_then(Value::as_str)
        {
            Some(method) => format!("{tool} {method}"),
            None => tool,
        };
        calls.into_iter().map(name).collect()
    }

    /// Calls a tool. What was done under a key is not done again.
    pub fn call(&self, tool: &str, given: &Map<String, Value>, key: Option<&str>) -> Came {
        let mut room = self.room();
        let call = (tool.to_owned(), given.clone(), key.map(str::to_owned));
        room.calls.push(call);
        if let Some(came) = key.and_then(|key| room.kept.get(key)) {
            return came.clone();
        }
        let at = room.next.iter().position(|(name, _)| *name == tool);
        let came = match at {
            Some(at) => room.next.remove(at).1,
            None => match room.answer(tool, given) {
                Some(answer) if room.speaks_older => Came::Done(answer),
                Some(answer) => Came::Done(named(given, answer)),
                None => Came::Failed,
            },
        };
        if let Some(key) = key {
            room.kept.insert(key.into(), came.clone());
        }
        came
    }
}

impl Room {
    fn answer(&mut self, tool: &str, given: &Map<String, Value>) -> Option<Value> {
        let text = |name: &str| given.get(name).and_then(Value::as_str);
        let number = |name: &str| given.get(name).and_then(Value::as_u64);
        let kind = if self.is_organization { "org" } else { "user" };
        if given.contains_key("project_number") {
            assert_eq!(text("owner"), Some(OWNER));
            assert_eq!(number("project_number"), Some(4));
            // It asks for the fields of a board by the kind of its owner.
            if text("owner_type") != Some(kind) {
                return None;
            }
        }
        let in_repository = || {
            let named = (text("owner").unwrap(), text("repo").unwrap());
            assert_eq!(format!("{}/{}", named.0, named.1), REPOSITORY);
        };
        match (tool, text("method")) {
            ("get_me", None) => Some(json!({ "login": OWNER, "id": 7 })),
            ("projects_list", Some("list_projects")) => self.boards(given),
            ("projects_list", Some("list_project_items")) => {
                let from: usize = text("after").map_or(0, |after| after.parse().unwrap());
                let to = (from + PAGE).min(self.entries.len());
                let shown: Vec<Value> = self.entries[from..to]
                    .iter()
                    .map(|one| shown(one, given))
                    .collect();
                Some(json!({ "items": shown, "pageInfo": {
                    "hasNextPage": to < self.entries.len(), "nextCursor": to.to_string() } }))
            }
            ("projects_get", Some("get_project_item")) => {
                let found = self
                    .entries
                    .iter()
                    .find(|one| Some(one.id) == number("item_id"));
                found.map(|one| shown(one, given))
            }
            ("projects_write", Some("update_project_item")) => {
                assert_eq!(given["updated_field"]["name"], "Status");
                let status = given["updated_field"]["value"].as_str().unwrap();
                let known = ["Todo", "In Progress", "Review", "Done"];
                let id = number("item_id");
                let entry = self.entries.iter_mut().find(|one| Some(one.id) == id)?;
                entry.status = Some(known.contains(&status).then(|| status.to_owned())?);
                Some(shown(entry, given))
            }
            ("projects_write", Some("add_project_item")) => {
                assert_eq!(
                    format!("{}/{}", text("item_owner")?, text("item_repo")?),
                    REPOSITORY
                );
                let issue = number("issue_number");
                let at = self.loose.iter().position(|one| one.issue == issue)?;
                let entry = self.loose.remove(at);
                let id = entry.id;
                self.entries.push(entry);
                Some(
                    json!({ "id": format!("PVTI_{id}"), "message": "Successfully added",
                             "full_database_id": id.to_string(), "item_id": id }),
                )
            }
            ("issue_write", Some("create")) => {
                in_repository();
                self.last += 1;
                let (id, issue) = (1000 + self.last, self.last);
                self.loose.push(Entry {
                    id,
                    issue: Some(issue),
                    kind: "Issue",
                    title: text("title").unwrap().into(),
                    body: text("body").unwrap_or_default().into(),
                    status: None,
                    archived: false,
                    comments: Vec::new(),
                });
                Some(json!({ "id": id.to_string(), "url": address(issue) }))
            }
            ("issue_write", Some("update")) => {
                in_repository();
                let issue = number("issue_number");
                let entry = self.entries.iter_mut().find(|one| one.issue == issue)?;
                if let Some(title) = text("title") {
                    entry.title = title.into();
                }
                // It takes an empty one for none.
                if let Some(body) = text("body").filter(|body| !body.is_empty()) {
                    entry.body = body.into();
                }
                Some(json!({ "id": entry.id.to_string(), "url": address(issue?) }))
            }
            ("add_issue_comment", None) => {
                in_repository();
                let issue = number("issue_number");
                let entry = self.entries.iter_mut().find(|one| one.issue == issue)?;
                entry.comments.push((OWNER.into(), text("body")?.into()));
                Some(json!({ "id": "1", "html_url": address(issue?) }))
            }
            ("issue_read", Some("get")) => {
                in_repository();
                let issue = number("issue_number");
                let entry = self.entries.iter().find(|one| one.issue == issue)?;
                let mut shown = json!({ "number": issue, "title": plain(&entry.title), "state": "open",
                                        "html_url": address(issue?) });
                if !entry.body.is_empty() {
                    shown["body"] = visible(&entry.body).into();
                }
                if !entry.comments.is_empty() {
                    shown["comments"] = entry.comments.len().into();
                }
                Some(shown)
            }
            ("issue_read", Some("get_comments")) => {
                in_repository();
                let issue = number("issue_number");
                let entry = self.entries.iter().find(|one| one.issue == issue)?;
                let per_page = number("perPage").unwrap() as usize;
                let from = (number("page").unwrap() as usize - 1) * per_page;
                let shown = entry.comments.iter().skip(from).take(per_page);
                let shown = shown.map(|(by, text)| {
                    json!({ "id": 1, "body": visible(text), "user": { "login": by },
                            "html_url": address(issue.unwrap()),
                            "created_at": "2026-12-20T09:00:00Z" })
                });
                Some(shown.collect())
            }
            other => panic!("nobody calls {other:?}"),
        }
    }
}

/// The answer below the name of what it is, beside the method asked for.
fn named(given: &Map<String, Value>, answer: Value) -> Value {
    let Some(method) = given.get("method").and_then(Value::as_str) else {
        return answer;
    };
    let name = match method {
        "list_projects" => "projects",
        "list_project_items" => "items",
        "get_project_item" | "update_project_item" => "item",
        "add_project_item" => "added",
        "create" | "update" | "get" => "issue",
        "get_comments" => "comments",
        other => panic!("nobody knows what {other} answers"),
    };
    json!({ "method": method, name: answer })
}

impl Room {
    /// The boards of an owner. An organization is found as a person as well,
    /// and its boards are then named after the kind that was asked for. Without
    /// a kind the server looks for both, and says so.
    fn boards(&self, given: &Map<String, Value>) -> Option<Value> {
        // A date that is not set is one all the same.
        const NEVER: &str = "0001-01-01T00:00:00Z";
        let board = |kind: &str, number: u64, title: &str, closed: &str| {
            let owner = json!({ "login": OWNER, "id": 7 });
            json!({ "id": number, "node_id": format!("PVT_{number}"), "number": number,
                    "title": title, "description": "", "public": false, "owner_type": kind,
                    "owner": owner, "creator": owner,
                    "created_at": "2026-10-01T00:00:00Z", "updated_at": "2026-12-01T00:00:00Z",
                    "closed_at": closed, "deleted_at": NEVER })
        };
        let of = |kind: &str| {
            let mut all = vec![
                board(kind, 3, "Studio", "2026-11-01T00:00:00Z"),
                board(kind, 4, "Studio", NEVER),
                board(kind, 5, "Garden", NEVER),
            ];
            if self.has_twin {
                all.push(board(kind, 6, "Studio", NEVER));
            }
            all
        };
        let is_theirs = given["owner"] == OWNER;
        let pages = json!({ "hasNextPage": false, "hasPreviousPage": false });
        let note = "Results include both user and org projects.";
        Some(match given.get("owner_type").and_then(Value::as_str) {
            // Nobody but an organization is found as one.
            Some("org") if !self.is_organization => return None,
            Some(kind) if is_theirs => json!({ "projects": of(kind), "pageInfo": pages }),
            Some(_) => json!({ "projects": [], "pageInfo": pages }),
            None if is_theirs => {
                let mut all = of("user");
                if self.is_organization {
                    all.extend(of("org"));
                }
                json!({ "projects": all, "pageInfo": pages, "note": note })
            }
            None => json!({ "projects": null, "pageInfo": pages, "note": note }),
        })
    }
}

/// A text without some of the characters nobody sees, which the server leaves
/// out.
fn visible(text: &str) -> String {
    text.replace(['\u{200b}', '\u{ad}', '\u{feff}'], "")
}

/// A title as the server gives it: without tags, and with what could be read as
/// one or as an entity escaped.
fn plain(title: &str) -> String {
    let title = visible(title);
    let mut text = String::new();
    let mut rest = title.as_str();
    while let Some(at) = rest.find('<') {
        let is_tag = rest[at + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
        text.push_str(&rest[..at]);
        rest = match (is_tag, rest[at..].find('>')) {
            (true, Some(end)) => &rest[at + end + 1..],
            (true, None) => "",
            (false, _) => {
                text.push('<');
                &rest[at + 1..]
            }
        };
    }
    text.push_str(rest);
    let mut text = text
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    for name in ["amp;", "lt;", "gt;"] {
        text = text.replace(&format!("&{name}"), &format!("&amp;{name}"));
    }
    text.replace('<', "&lt;").replace('>', "&gt;")
}

fn address(issue: u64) -> String {
    format!("https://github.example/{REPOSITORY}/issues/{issue}")
}

fn shown(entry: &Entry, given: &Map<String, Value>) -> Value {
    let mut content = json!({ "title": plain(&entry.title) });
    if let Some(issue) = entry.issue {
        content["number"] = issue.into();
        content["state"] = "open".into();
        content["repository"] = REPOSITORY.into();
        content["html_url"] = address(issue).into();
    }
    let mut shown = json!({ "id": entry.id, "content_type": entry.kind, "content": content });
    // Without this GitHub says nothing of any field.
    if given.get("field_names") == Some(&json!(["Status"])) {
        shown["fields"] = json!([{ "id": 9, "name": "Status", "data_type": "single_select",
            "value": entry.status.as_ref().map(|name| json!({ "id": "o1", "name": name })) }]);
    }
    if entry.archived {
        shown["archived_at"] = "2026-12-01T00:00:00Z".into();
    }
    shown
}
