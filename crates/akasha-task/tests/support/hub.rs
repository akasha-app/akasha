//! A stand-in for GitHub's tools as Gate hands them on, with one board. What it
//! answers has the shape of GitHub's own MCP server.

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
            None => room.answer(tool, given).map_or(Came::Failed, Came::Done),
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
        let on_board = || {
            assert_eq!(text("owner"), Some(OWNER));
            assert_eq!(text("owner_type"), Some("user"));
            assert_eq!(number("project_number"), Some(4));
        };
        let in_repository = || {
            let named = (text("owner").unwrap(), text("repo").unwrap());
            assert_eq!(format!("{}/{}", named.0, named.1), REPOSITORY);
        };
        match (tool, text("method")) {
            ("get_me", None) => Some(json!({ "login": OWNER, "id": 7 })),
            ("projects_list", Some("list_projects")) => Some(json!({
                "projects": [
                    { "id": 1, "number": 3, "title": "Studio", "owner_type": "user",
                      "closed_at": "2026-11-01T00:00:00Z" },
                    { "id": 2, "number": 4, "title": "Studio", "owner_type": "user" },
                    { "id": 3, "number": 5, "title": "Garden", "owner_type": "user" },
                ],
                "pageInfo": { "hasNextPage": false, "hasPreviousPage": false },
            })),
            ("projects_list", Some("list_project_items")) => {
                on_board();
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
                on_board();
                let found = self
                    .entries
                    .iter()
                    .find(|one| Some(one.id) == number("item_id"));
                found.map(|one| shown(one, given))
            }
            ("projects_write", Some("update_project_item")) => {
                on_board();
                assert_eq!(given["updated_field"]["name"], "Status");
                let status = given["updated_field"]["value"].as_str().unwrap();
                let known = ["Todo", "In Progress", "Review", "Done"];
                let id = number("item_id");
                let entry = self.entries.iter_mut().find(|one| Some(one.id) == id)?;
                entry.status = Some(known.contains(&status).then(|| status.to_owned())?);
                Some(json!({ "id": entry.id }))
            }
            ("projects_write", Some("add_project_item")) => {
                on_board();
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
                if let Some(body) = text("body") {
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
                let mut shown = json!({ "number": issue, "title": entry.title, "state": "open",
                                        "html_url": address(issue?) });
                if !entry.body.is_empty() {
                    shown["body"] = entry.body.as_str().into();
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
                    json!({ "id": 1, "body": text, "user": { "login": by },
                            "html_url": address(issue.unwrap()),
                            "created_at": "2026-12-20T09:00:00Z" })
                });
                Some(shown.collect())
            }
            other => panic!("nobody calls {other:?}"),
        }
    }
}

fn address(issue: u64) -> String {
    format!("https://github.example/{REPOSITORY}/issues/{issue}")
}

fn shown(entry: &Entry, given: &Map<String, Value>) -> Value {
    let mut content = json!({ "title": entry.title });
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
