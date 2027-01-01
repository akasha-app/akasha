//! Services that Gate knows only by a description: connected from the Desk,
//! judged by what the person chose, and the home of tasks.

use crate::calls::asked_in;
use crate::desk::Browser;
use crate::lab::{Lab, until};
use crate::run::Run;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::{Arc, Mutex};

/// What stands in for a server of tools that asks nobody to sign in. Its tools
/// are some of those of Linear, for one team.
#[derive(Clone, Default)]
struct Plans {
    port: u16,
    issues: Arc<Mutex<Vec<Value>>>,
}

impl Plans {
    fn open() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let plans = Self {
            port: listener.local_addr().unwrap().port(),
            ..Self::default()
        };
        let router = axum::Router::new()
            .fallback(answer)
            .with_state(plans.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                axum::serve(listener, router).await.unwrap();
            });
        });
        plans
    }

    fn titles(&self) -> Vec<String> {
        let issues = self.issues.lock().unwrap();
        let titles = issues.iter().map(|one| one["title"].as_str().unwrap());
        titles.map(str::to_owned).collect()
    }

    fn call(&self, tool: &str, given: &Value) -> Value {
        let mut issues = self.issues.lock().unwrap();
        match tool {
            "get_team" => json!({ "id": "t1", "name": "Studio" }),
            "list_issues" => json!({ "issues": *issues, "hasNextPage": false }),
            "save_issue" => {
                let n = issues.len() + 1;
                let issue = json!({
                    "id": format!("STU-{n}"), "uuid": format!("u{n}"), "title": given["title"],
                    "description": given["description"], "status": "Backlog",
                    "statusType": "backlog", "url": format!("https://linear.example/issue/STU-{n}"),
                });
                issues.push(issue.clone());
                issue
            }
            other => panic!("nobody calls {other}"),
        }
    }
}

fn tools() -> Value {
    let tool = |name: &str, reads: bool, takes: &[&str]| {
        let takes = takes.iter().map(|one| (*one, json!({ "type": "string" })));
        let takes: serde_json::Map<_, _> =
            takes.map(|(name, kind)| (name.to_owned(), kind)).collect();
        json!({ "name": name, "annotations": { "readOnlyHint": reads },
                "inputSchema": { "type": "object", "properties": takes } })
    };
    json!([
        tool("get_team", true, &["query"]),
        tool("list_issues", true, &["team"]),
        tool("save_issue", false, &["title", "team", "description"]),
    ])
}

async fn answer(State(plans): State<Plans>, method: Method, uri: Uri, body: Bytes) -> Response {
    if method != Method::POST || uri.path() != "/mcp" {
        return StatusCode::NOT_FOUND.into_response();
    }
    let sent: Value = serde_json::from_slice(&body).unwrap();
    let head = json!({ "resultType": "complete", "ttlMs": 0, "cacheScope": "private" });
    let more = match sent["method"].as_str().unwrap() {
        "server/discover" => {
            json!({ "supportedVersions": ["2026-07-28"], "capabilities": { "tools": {} } })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let params = &sent["params"];
            let made = plans.call(params["name"].as_str().unwrap(), &params["arguments"]);
            json!({ "isError": false, "content": [{ "type": "text", "text": made.to_string() }] })
        }
        other => panic!("nobody asks for {other}"),
    };
    let mut result = head;
    for (name, value) in more.as_object().unwrap() {
        result[name] = value.clone();
    }
    let message = json!({ "jsonrpc": "2.0", "id": sent["id"], "result": result });
    let head = [("content-type", "text/event-stream")];
    (head, format!("event: message\ndata: {message}\n\n")).into_response()
}

fn settings(desk: &Browser) -> String {
    desk.open("/settings").body
}

/// Connects the service under the name `plans`, as the person does on the Desk.
fn connected(settings: &str) -> (Lab, Run, Browser, Plans) {
    let plans = Plans::open();
    let (lab, run) = asked_in(Lab::with(settings));
    let desk = lab.desk();
    let page = desk.open("/accounts/connect").body;
    let address = format!("http://127.0.0.1:{}/mcp", plans.port);
    let typed = [("name", "plans"), ("address", &address)];
    let asked = desk.send(&page, &["data-signs=\"mcp sign-in\""], &typed);
    assert_eq!(asked.status, 200, "{}", asked.body);
    let done = desk.send(&asked.body, &["/gate/"], &[]);
    let told = desk.open(done.to()).body;
    assert!(told.contains("plans is connected."), "{told}");
    (lab, run, desk, plans)
}

fn state(answered: &Value) -> &str {
    answered["gate"]["state"].as_str().expect("a state")
}

fn save(run: &Run, title: &str, team: &str) -> Value {
    run.call("plans__save_issue", json!({ "title": title, "team": team }))
}

/// Lets pass what waits with this title, and everything like it from now on.
fn let_pass(desk: &Browser, run: &Run, waits: &Value, title: &str) {
    let page = desk.open("/").body;
    let pressed = [("do", "send"), ("again", "1")];
    let sent = desk.send(&page, &["/actions", title], &pressed);
    assert_eq!(sent.status, 303, "{}", sent.body);
    crate::calls::comes_to(run, waits, "done");
}

fn believe(desk: &Browser) {
    let believed = desk.send(&settings(desk), &["/accounts/believe"], &[]);
    assert_eq!(believed.status, 303, "{}", believed.body);
}

#[test]
fn a_service_gate_knows_nothing_of_is_used_as_far_as_the_person_says() {
    let (_lab, run, desk, plans) = connected("");
    let waits = run.call("plans__list_issues", json!({ "team": "t1" }));
    assert_eq!(state(&waits), "waiting", "{waits}");
    believe(&desk);
    let read = run.call("plans__list_issues", json!({ "team": "t2" }));
    assert_eq!(state(&read), "done", "{read}");

    let waits = save(&run, "Dry the proofs", "ENG");
    assert_eq!(state(&waits), "waiting", "{waits}");
    assert!(desk.open("/").body.contains("cannot be narrowed"));
    let_pass(&desk, &run, &waits, "Dry the proofs");
    let passes = save(&run, "Order paper", "OPS");
    assert_eq!(state(&passes), "done", "{passes}");
    assert_eq!(plans.titles(), ["Dry the proofs", "Order paper"]);

    // Once the place is known, only a rule for that place holds.
    let typed = [("target", "save_issue team")];
    let said = desk.send(&settings(&desk), &["/accounts/describe"], &typed);
    assert_eq!(said.status, 303, "{}", said.body);
    let waits = save(&run, "Cut the mats", "ENG");
    assert_eq!(state(&waits), "waiting", "{waits}");
    let_pass(&desk, &run, &waits, "Cut the mats");
    assert_eq!(state(&save(&run, "Hang the prints", "ENG")), "done");
    assert_eq!(state(&save(&run, "Call the bank", "OPS")), "waiting");
}

#[test]
fn a_task_becomes_an_issue_once_the_person_let_it_pass() {
    let tracker = "tasks.tracker = { kind = \"linear\", account = \"plans\", team = \"Studio\", every = \"1s\" }";
    let (lab, run, desk, plans) = connected(tracker);
    believe(&desk);
    let add = || {
        let output = Command::new(env!("CARGO_BIN_EXE_akasha"))
            .args(["task", "add", "Dry the proofs", "--brief", "--key", "k1"])
            .env("AKASHA_DIR", lab.places.root())
            .env(
                "AKASHA_GATE_AT",
                format!("http://127.0.0.1:{}/mcp", run.port),
            )
            .output()
            .unwrap();
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    assert_eq!(add()["error"]["code"], "waiting");
    let page = desk.open("/").body;
    desk.send(&page, &["/actions", "Dry the proofs"], &[("do", "send")]);
    until("the issue is there", || {
        (plans.titles().len() == 1).then_some(())
    });
    let task = add()["task"].clone();
    assert_eq!(task["item"]["url"], "https://linear.example/issue/STU-1");
    assert_eq!(plans.titles(), ["Dry the proofs"]);

    // What somebody else writes there comes up by itself.
    plans.call("save_issue", &json!({ "title": "Order paper" }));
    until("it came up", || {
        desk.open("/api/tasks")
            .body
            .contains("Order paper")
            .then_some(())
    });
}
