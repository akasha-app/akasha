//! Services that Gate knows only by a description: connected from the Desk,
//! judged by what the person chose, and the home of tasks.

use crate::calls::asked_in;
use crate::desk::Browser;
use crate::lab::{Beside, Lab, until};
use crate::run::Run;
use akasha::inbox::Inbox;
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
    mails: Arc<Mutex<Vec<Value>>>,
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
            "CreateIssue" => {
                issues.push(json!({ "title": given["title"] }));
                json!({ "issue": { "id": "1" } })
            }
            "list_issues" => json!({ "issues": *issues, "hasNextPage": false }),
            "search_threads" => json!({ "threads": *self.mails.lock().unwrap() }),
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
        tool("search_threads", true, &["query", "pageSize", "view"]),
        tool("save_issue", false, &["title", "team", "description"]),
        json!({ "name": "CreateIssue", "annotations": { "readOnlyHint": false },
                "inputSchema": { "type": "object", "properties": {
                    "title": { "type": "string" },
                    "team": { "anyOf": [
                        { "type": "object", "properties": { "id": { "type": "string" } } },
                        { "type": "object", "properties": { "key": { "type": "string" } } } ] } } } }),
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

/// The id of the account that is made for these tests.
fn id(desk: &Browser) -> String {
    let account = desk.account("plans").expect("it is connected");
    account["id"].as_str().unwrap().to_owned()
}

/// Says that the team is the place an issue is saved at.
fn say_the_team(desk: &Browser) {
    let (id, target) = (id(desk), "save_issue team");
    let fields = [("account", id.as_str()), ("target", target)];
    let signed = format!("{id} {}", json!([target]));
    let said = desk.step("/accounts/describe", &fields, &signed);
    assert_eq!(said.status, 303, "{}", said.body);
}

/// Connects the service under the name `plans`, as the person does on the Desk.
fn connected(settings: &str) -> (Lab, Run, Browser, Plans) {
    let plans = Plans::open();
    let (lab, run) = asked_in(Lab::with(settings));
    let desk = lab.desk();
    let address = format!("http://127.0.0.1:{}/mcp", plans.port);
    let fields = [
        ("service", "mcp"),
        ("how", "sign-in"),
        ("name", "plans"),
        ("address", &address),
    ];
    let signs = format!("mcp sign-in plans  {address} ");
    let asked = desk.step("/accounts/connect", &fields, &signs);
    assert_eq!(asked.status, 200, "{}", asked.body);
    let done = desk.hand_over(&asked, &[]);
    assert!(done.to().ends_with(&id(&desk)), "{}", done.to());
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
    let sent = desk.settle(title, &[("do", "send"), ("again", "1")]);
    assert_eq!(sent.status, 303, "{}", sent.body);
    crate::calls::comes_to(run, waits, "done");
}

fn believe(desk: &Browser) {
    let id = id(desk);
    let fields = [("account", id.as_str()), ("how", "believe")];
    let believed = desk.step("/accounts/believe", &fields, &format!("{id} believe"));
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
    assert!(desk.action("Dry the proofs")["target"].is_null());
    let_pass(&desk, &run, &waits, "Dry the proofs");
    let passes = save(&run, "Order paper", "OPS");
    assert_eq!(state(&passes), "done", "{passes}");
    assert_eq!(plans.titles(), ["Dry the proofs", "Order paper"]);

    // Once the place is known, only a rule for that place holds.
    say_the_team(&desk);
    let waits = save(&run, "Cut the mats", "ENG");
    assert_eq!(state(&waits), "waiting", "{waits}");
    let_pass(&desk, &run, &waits, "Cut the mats");
    assert_eq!(state(&save(&run, "Hang the prints", "ENG")), "done");
    assert_eq!(state(&save(&run, "Call the bank", "OPS")), "waiting");
}

/// Nobody can tell whether another word means the same place.
#[test]
fn a_place_the_person_forbids_is_not_reached_by_another_name_for_it() {
    let (lab, run, desk, plans) = connected("");
    say_the_team(&desk);
    let rule = |to: &str, decision: &str| {
        format!(
            "[[rule]]\naccount = \"plans\"\naction = \"save_issue\"\nto = [\"team:{to}\"]\ndecision = \"{decision}\"\n"
        )
    };
    let says = |rules: &[String]| std::fs::write(lab.places.rules(), rules.concat()).unwrap();

    says(&[rule("ENG", "never")]);
    for team in ["ENG", "Engineering", "OPS"] {
        let stopped = save(&run, "Dry the proofs", team);
        assert_eq!(stopped["gate"]["code"], "rule", "{stopped}");
    }
    let nowhere = json!({ "title": "Dry the proofs" });
    let stopped = run.call("plans__save_issue", nowhere);
    assert_eq!(stopped["gate"]["code"], "rule", "{stopped}");
    let allows = rule("OPS", "allow") + "per_day = 9\n";
    says(&[rule("ENG", "ask"), allows.clone()]);
    let waits = save(&run, "Order paper", "OPS");
    assert_eq!(state(&waits), "waiting", "{waits}");
    says(&[allows]);
    assert_eq!(state(&save(&run, "Cut the mats", "OPS")), "done");
    assert_eq!(state(&save(&run, "Cut the mats", "Operations")), "waiting");
    assert_eq!(plans.titles(), ["Cut the mats"]);
}

/// Linear takes a team by its id or by its key, and says nowhere that both are one.
#[test]
fn a_team_of_linear_is_allowed_only_as_it_was_named() {
    const POTTERY: &str = "00000000-0000-4000-8000-00000000000a";
    const PRINTS: &str = "00000000-0000-4000-8000-00000000000b";
    let plans = Plans::open();
    let service = Beside::Described {
        service: "linear",
        port: plans.port,
    };
    let (lab, run) = asked_in(Lab::beside("", &[service]));
    let desk = lab.desk();
    let create = |title: &str, team: Value| {
        let mut given = json!({ "title": title });
        if !team.is_null() {
            given["team"] = team;
        }
        run.call("linear__CreateIssue", given)
    };

    let waits = create("Fire the bowls", json!({ "id": POTTERY }));
    assert_eq!(state(&waits), "waiting", "{waits}");
    let_pass(&desk, &run, &waits, "Fire the bowls");
    let rules = std::fs::read_to_string(lab.places.rules()).unwrap();
    assert!(rules.contains(&format!("team:{POTTERY}")), "{rules}");
    let passes = create("Mix the glaze", json!({ "id": POTTERY }));
    assert_eq!(state(&passes), "done", "{passes}");
    for elsewhere in [
        json!({ "id": PRINTS }),
        json!({ "key": "POT" }),
        json!({ "id": POTTERY, "key": "PRI" }),
        Value::Null,
    ] {
        let waits = create("Order paper", elsewhere.clone());
        assert_eq!(state(&waits), "waiting", "{elsewhere}: {waits}");
    }
    let made = ["Fire the bowls", "Mix the glaze"];
    assert_eq!(plans.titles(), made);

    // What forbids the one team could be got around by another word for it, so
    // it stops what goes to the allowed one too.
    let never = format!(
        "{rules}\n[[rule]]\naccount = \"linear\"\naction = \"CreateIssue\"\nto = [\"team:{PRINTS}\"]\ndecision = \"never\"\n"
    );
    std::fs::write(lab.places.rules(), never).unwrap();
    for team in [json!({ "id": PRINTS }), json!({ "id": POTTERY })] {
        let stopped = create("Hang the prints", team);
        assert_eq!(stopped["gate"]["code"], "rule", "{stopped}");
    }
    assert_eq!(plans.titles(), made);
}

#[test]
fn a_mail_that_comes_reaches_the_inbox() {
    let mailbox = Plans::open();
    // What is older than a day is no news when it first shows up.
    let now = jiff::Timestamp::now().to_string();
    let mail = |id: &str, subject: &str| {
        json!({
            "id": id, "viewUrl": format!("https://mail.example/{id}"),
            "messages": [{ "date": now, "subject": subject,
                           "snippet": "The glaze is dry.", "sender": "mika@pottery.example" }],
        })
    };
    mailbox.mails.lock().unwrap().push(mail("m1", "An old one"));
    let service = Beside::Described {
        service: "gmail",
        port: mailbox.port,
    };
    let lab = Lab::beside("", &[service]);
    let desk = lab.desk();
    until("Gate looks there", || {
        let accounts = desk.open("/api/accounts").body;
        let accounts: Value = serde_json::from_str(&accounts).ok()?;
        let accounts = accounts["accounts"].as_array()?;
        let mail = accounts.iter().find(|one| one["name"] == "gmail")?;
        (mail["listening"] == true).then_some(())
    });
    // To forbid one of its tools says nothing of what may come in.
    let rule = "[[rule]]\naccount = \"gmail\"\naction = \"save_issue\"\nto = [\"*\"]\ndecision = \"never\"\n";
    std::fs::write(lab.places.rules(), rule).unwrap();
    mailbox.mails.lock().unwrap().insert(0, mail("m2", "Bowls"));
    let inbox = Inbox::open(&lab.places.inbox()).unwrap();
    let all = until("the mail is there", || {
        let all = inbox.latest(&[], 9).unwrap();
        (!all.is_empty()).then_some(all)
    });
    assert_eq!(all.len(), 1, "what was there before is no news");
    let arrived = all[0].change.arrival.as_ref().unwrap();
    assert_eq!(arrived["item"]["title"], "Bowls");
    assert_eq!(arrived["text"], "The glaze is dry.");
    assert_eq!(arrived["cut"], true, "the service gives no more of it");
    assert_eq!(arrived["user_name"], "mika@pottery.example");
    assert!(!all[0].person, "the service alone says who wrote it");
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
    desk.settle("Dry the proofs", &[("do", "send")]);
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
