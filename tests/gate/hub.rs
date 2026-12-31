//! What stands in for GitHub: a board and a repository of an organization, and
//! the tools that write to them. It answers as GitHub does where the connector
//! looks, and keeps what it was asked to do.

use akasha_gate::testing;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub const TOKEN: &str = "ghp_4711";

#[derive(Clone, Default)]
pub struct Hub {
    port: u16,
    called: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Hub {
    pub fn open() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let hub = Self {
            port: listener.local_addr().unwrap().port(),
            ..Self::default()
        };
        let router = axum::Router::new().fallback(answer).with_state(hub.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                axum::serve(listener, router).await.unwrap();
            });
        });
        hub
    }

    pub fn service(&self) -> testing::Hub {
        testing::Hub::at(self.port)
    }

    /// The arguments a tool was called with, each time.
    pub fn called(&self, tool: &str) -> Vec<Value> {
        let called = self.called.lock().unwrap();
        let of_it = called.iter().filter(|(name, _)| name == tool);
        of_it.map(|(_, given)| given.clone()).collect()
    }

    fn speak_mcp(&self, sent: &Value) -> Value {
        match sent["method"].as_str().unwrap() {
            "server/discover" => json!({
                "resultType": "complete", "supportedVersions": ["2026-07-28"],
                "capabilities": { "tools": {} }, "ttlMs": 0, "cacheScope": "private",
            }),
            "tools/list" => {
                let tools: Value = serde_json::from_str(include_str!("hub-tools.json")).unwrap();
                json!({ "resultType": "complete", "ttlMs": 0, "cacheScope": "private",
                        "tools": tools })
            }
            "tools/call" => {
                let name = sent["params"]["name"].as_str().unwrap();
                let given = sent["params"]["arguments"].clone();
                let made = match name {
                    "issue_write" => {
                        json!({ "id": "31", "url": "https://github.example/acme/press/issues/31" })
                    }
                    "projects_write" => {
                        json!({ "id": "PVTI_41", "message": "Successfully added",
                                "full_database_id": "41", "item_id": 41 })
                    }
                    other => panic!("nobody calls {other}"),
                };
                self.called.lock().unwrap().push((name.into(), given));
                json!({ "resultType": "complete", "isError": false,
                        "content": [{ "type": "text", "text": made.to_string() }] })
            }
            other => panic!("nobody asks for {other}"),
        }
    }
}

/// Only what is there: whatever else is asked for is not found.
fn look_up(path: &[&str]) -> Option<Value> {
    let acme = json!({ "id": 100, "login": "acme", "type": "Organization" });
    let rin = json!({ "id": 7, "login": "rin", "type": "User" });
    let found = match path {
        ["user"] | ["users", "rin"] | ["user", "7"] => rin,
        ["users", "acme"] | ["user", "100"] => acme,
        ["repos", "acme", "press"] | ["repositories", "3"] => json!({
            "id": 3, "name": "press", "full_name": "acme/press", "private": true,
            "visibility": "private", "owner": acme, "permissions": { "push": true },
        }),
        ["repos", "acme", "press", "collaborators"] => json!([rin]),
        ["repos", "acme", "press", "issues", number] => json!({
            "id": number.parse::<u64>().unwrap() + 1000, "number": number.parse::<u64>().unwrap(),
            "title": "Paper", "body": "", "state": "open", "user": rin,
            "html_url": format!("https://github.example/acme/press/issues/{number}"),
        }),
        ["notifications"] | ["issues"] | ["repos", "acme", "press", "issues"] => json!([]),
        _ => return None,
    };
    Some(found)
}

/// Looks a board up by the owner and its number, or by its node id.
fn query(sent: &Value) -> Value {
    let given = &sent["variables"];
    let board = json!({
        "id": "PVT_79", "title": "Printing", "public": false,
        "url": "https://github.example/orgs/acme/projects/1",
        "owner": { "databaseId": 100 }, "fields": { "nodes": [] },
    });
    if given["id"] == "PVT_79" {
        return json!({ "data": { "node": board } });
    }
    if given["owner"] == "acme" && given["number"] == 1 {
        return json!({ "data": { "repositoryOwner": { "projectV2": board } } });
    }
    json!({ "data": null, "errors": [{ "type": "NOT_FOUND", "message": "no" }] })
}

async fn answer(State(hub): State<Hub>, method: Method, uri: Uri, body: Bytes) -> Response {
    let sent = || serde_json::from_slice::<Value>(&body).unwrap();
    let path: Vec<&str> = uri.path().trim_matches('/').split('/').collect();
    let found = match path[..] {
        ["mcp"] if method == Method::POST => {
            let sent = sent();
            let result = hub.speak_mcp(&sent);
            let message = json!({ "jsonrpc": "2.0", "id": sent["id"], "result": result });
            let head = [("content-type", "text/event-stream")];
            return (head, format!("event: message\ndata: {message}\n\n")).into_response();
        }
        ["mcp"] => return axum::http::StatusCode::METHOD_NOT_ALLOWED.into_response(),
        ["graphql"] => Some(query(&sent())),
        _ => look_up(&path),
    };
    let head = [("x-oauth-scopes", "repo, project, read:org")];
    match found {
        Some(found) => (head, found.to_string()).into_response(),
        None => (axum::http::StatusCode::NOT_FOUND, head, "{}").into_response(),
    }
}
