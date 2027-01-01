//! Another AI of the person's, which finds Gate on the Desk.

use crate::desk::between;
use crate::lab::{Lab, until};
use crate::wire::{self, Answer};
use akasha_gate::testing::Speaker;
use serde_json::{Value, json};

const BACK: &str = "http://localhost:3118/callback";
const VERIFIER: &str = "a-verifier-that-nobody-guesses-0123456789-abcdef";
/// The digest of the verifier.
const CHALLENGE: &str = "r5c162ClwYJQD9LwCjNLW5Som074GoDcm-9z_KU7a9I";

const POST: &str = "studio__message_post";
const READ: &str = "studio__messages_list";

fn send(lab: &Lab, path: &str, kind: &str, body: &str) -> Answer {
    let head = format!("POST {path} HTTP/1.1\r\nContent-Type: {kind}");
    wire::ask(lab.port, &head, body)
}

/// Asks to be let in. What it is known by, and the address the person opens.
fn asks(lab: &Lab) -> (String, String) {
    let ai = json!({
        "client_name": "Draft helper", "redirect_uris": [BACK],
        "token_endpoint_auth_method": "none",
    });
    let known = send(lab, "/oauth/register", "application/json", &ai.to_string());
    let client = between(&known.body, r#""client_id":""#, "\"").to_owned();
    let head = format!(
        "GET /oauth/authorize?response_type=code&client_id={client}&redirect_uri={BACK}&state=s1&code_challenge={CHALLENGE}&code_challenge_method=S256&resource={} HTTP/1.1",
        resource(lab)
    );
    let asked = wire::ask(lab.port, &head, "");
    (client, asked.to().to_owned())
}

fn resource(lab: &Lab) -> String {
    format!("http://localhost:{}/mcp", lab.port)
}

/// What it proves itself with, once the browser came back to it.
fn redeemed(lab: &Lab, client: &str, came_to: &str) -> String {
    let code = between(came_to, "code=", "&");
    let form = format!(
        "grant_type=authorization_code&client_id={client}&code={code}&code_verifier={VERIFIER}&redirect_uri={BACK}&resource={}",
        resource(lab)
    );
    let kind = "application/x-www-form-urlencoded";
    let answer = send(lab, "/oauth/token", kind, &form);
    between(&answer.body, r#""access_token":""#, "\"").to_owned()
}

#[test]
fn an_ai_reads_at_once_and_waits_for_the_person_with_everything_else() {
    let lab = Lab::new();
    lab.board
        .say(Speaker::Other, "#proofs", None, "They are wet.");
    let desk = lab.desk();
    let (client, to) = asks(&lab);
    let told = |page: &str| -> Value { serde_json::from_str(&desk.open(page).body).unwrap() };
    let asks = to.split_once("id=").unwrap().1;
    let asked = told(&format!("/api/ask?id={asks}"));
    assert_eq!(asked["asks"]["calls_itself"], "Draft helper");
    let tool = |name: &str| {
        let accounts = asked["accounts"].as_array().unwrap().iter();
        let mut tools = accounts.flat_map(|one| one["tools"].as_array().unwrap());
        let tool = tools.find(|one| one["name"] == name).expect(name);
        tool["id"].as_str().unwrap().to_owned()
    };
    let (reads, posts) = (tool("messages.list"), tool("message.post"));
    let led = desk.show_ai("/ais/let-in", "asks", asks, &[&reads, &posts]);
    let token = redeemed(&lab, &client, led.to());
    let call = |tool: &str, arguments| wire::call(lab.port, Some(&token), tool, arguments);
    let post = |text: &str| call(POST, json!({ "to": "#proofs", "text": text }));

    let read = call(READ, json!({ "in": "#proofs" }));
    assert_eq!(read["result"]["messages"][0]["text"], "They are wet.");

    let stands = |asked: &Value| {
        let told = call("gate__call", json!({ "call": asked["gate"]["call"] }));
        told["call"]["state"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    let waits = post("Turn them.");
    assert_eq!(stands(&waits), "waiting", "{waits}");
    assert_eq!(desk.action("Turn them.")["caller"]["is"], "ai");
    desk.settle("Turn them.", &[("do", "send")]);
    until("it is posted", || (stands(&waits) == "done").then_some(()));

    // What it asked for goes with the tool.
    let waits = post("Dry them.");
    assert!(desk.is_asked("Dry them."));
    let ai = told("/api/ais")["ais"][0].take();
    let shown = ai["tools"].as_array().unwrap();
    assert_eq!(shown.len(), 2);
    assert!(shown.contains(&json!(reads)) && shown.contains(&json!(posts)));
    let id = ai["id"].as_str().unwrap();
    let changed = desk.show_ai("/ais/change", "ai", id, &[&reads]);
    assert_eq!(changed.to(), "/ais");
    until("it is taken back", || {
        (stands(&waits) == "failed").then_some(())
    });
    let tools = wire::tools(lab.port, Some(&token));
    assert!(tools.contains(&READ.to_owned()) && !tools.contains(&POST.to_owned()));
    let is_gone = |text: &str| {
        until("nothing waits any more", || {
            (!desk.is_asked(text)).then_some(())
        });
    };
    is_gone("Dry them.");

    let changed = desk.show_ai("/ais/change", "ai", id, &[&reads, &posts]);
    assert_eq!(changed.to(), "/ais");
    post("Burn them.");
    assert!(desk.is_asked("Burn them."));
    let end = [("proof", &*desk.proof()), ("ai", id)];
    assert_eq!(desk.post("/ais/end", &end).to(), "/ais");
    is_gone("Burn them.");
    let refused = wire::rpc(lab.port, Some(&token), "tools/list", json!({}));
    assert_eq!(refused.status, 401);
    let posted = lab.board.posted();
    let texts: Vec<_> = posted.iter().filter(|one| one.place == "#proofs").collect();
    assert_eq!(texts.len(), 1, "{texts:?}");
}
