//! Other AIs, let in beside a Gate that only notes what it is asked for.

use super::connecting::{by, linked};
use super::*;

const ASK: &str = "/ais/ask?id=w-1";
const POST: &str = "tool=a1%2Fmessage.post";

#[test]
fn an_ai_is_let_in_only_with_a_passkey_for_what_was_marked() {
    let (site, gate, token, device) = linked();
    let let_in = |form: &str| site.post(&token, "/ais/let-in", form);
    let wish = format!("asks=w-1&{POST}");
    assert_eq!(let_in(&wish).status, StatusCode::FORBIDDEN);
    for purpose in [
        "",
        "/ais/let-in w-1 ",
        "/ais/let-in w-2 a1/message.post",
        "/ais/let-in w-1 a1/messages.list",
        "/ais/change w-1 a1/message.post",
    ] {
        let form = format!("{wish}&{}", by(&site, &device, purpose));
        assert_eq!(let_in(&form).status, StatusCode::FORBIDDEN, "{purpose}");
    }
    assert_eq!(gate.asked(), Vec::<String>::new());

    let both = "/ais/let-in w-1 a1/message.post a1/messages.list";
    let form = format!(
        "{wish}&tool=a1%2Fmessages.list&{}",
        by(&site, &device, both)
    );
    let reply = let_in(&form);
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    let to = "http://localhost:3118/callback?code=SECRET";
    assert_eq!(reply.to.as_deref(), Some(to));
    assert!(!reply.body.contains("SECRET"));
    let asked = gate.asked().remove(0);
    assert!(asked.starts_with("w-1 Allow"), "{asked}");
    assert!(asked.contains("message.post") && asked.contains("messages.list"));

    let reply = site.post(&token, "/ais/refuse", "asks=w-1");
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(gate.asked(), ["w-1 Refuse"]);
}

/// What is told at the address the page is published under.
fn told(site: &Site, token: &str, page: &str) -> Value {
    let reply = site.ask(PUBLISHED, token, &format!("/api/{page}"), None);
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    serde_json::from_str(&reply.body).unwrap()
}

#[test]
fn an_ai_that_asks_is_told_of_with_where_the_answer_goes() {
    let (site, _, token, _) = linked();
    let told = told(&site, &token, "ask?id=w-1");
    let asks = &told["asks"];
    assert_eq!(asks["calls_itself"], "Draft <b>helper</b>");
    assert_eq!(asks["redirect"], "http://localhost:3118/callback");
    assert_eq!(asks["is_here"], true);
    assert!(told["elsewhere"].is_null() && told["passkey"] == true);
    let tools = told["accounts"][0]["tools"].as_array().unwrap();
    let ids: Vec<&Value> = tools.iter().map(|one| &one["id"]).collect();
    assert!(ids.contains(&&json!("a1/message.post")), "{ids:?}");
}

#[test]
fn a_question_that_is_over_is_told_and_answers_nothing() {
    let (site, gate, token, device) = linked();
    let over = site.ask(PUBLISHED, &token, "/api/ask?id=w-9", None);
    assert_eq!(over.status, StatusCode::NOT_FOUND);
    assert!(over.body.contains("ask again"), "{}", over.body);
    let answer = by(&site, &device, "/ais/let-in w-9 ");
    let reply = site.post(&token, "/ais/let-in", &format!("asks=w-9&{answer}"));
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(gate.asked(), Vec::<String>::new());
}

#[test]
fn whoever_has_to_open_the_desk_first_comes_back_to_the_question() {
    let (site, ..) = linked();
    let get = |token: &str, path: &str| site.ask(PUBLISHED, token, path, None);
    let to = |reply: Reply| reply.to.unwrap();
    assert_eq!(to(get("", ASK)), "/login?asks=w-1");
    let then = |asks: &str| {
        let told = get("", &format!("/api/login?asks={asks}")).body;
        let told: Value = serde_json::from_str(&told).unwrap();
        told["then"].as_str().unwrap().to_owned()
    };
    assert_eq!(then("w-1"), ASK);

    let post = |form: &str| site.ask(PUBLISHED, "", "/login", Some(form));
    let wrong = post("code=AAAAA-AAAAA&asks=w-1");
    assert_eq!(wrong.status, StatusCode::FORBIDDEN);
    let code = login(&site.page.places).unwrap();
    let code = code["code"].as_str().unwrap();
    let reply = post(&format!("code={code}&asks=w-1"));
    let token = token(&reply);
    assert_eq!(to(reply), ASK);
    assert_eq!(to(get(&token, "/login?asks=w-1")), ASK);

    // Only to a question Gate knows, and to nothing else.
    for other in ["w-9", "//evil.example", "https:%2F%2Fevil.example", ""] {
        assert_eq!(to(get("", &format!("/ais/ask?id={other}"))), "/login");
        assert_eq!(then(other), "/");
        let code = login(&site.page.places).unwrap();
        let code = code["code"].as_str().unwrap();
        assert_eq!(to(post(&format!("code={code}&asks={other}"))), "/");
    }
}

#[test]
fn what_an_ai_is_shown_changes_only_with_a_passkey_in_either_direction() {
    let (site, gate, token, device) = linked();
    // What it is shown of an account that is gone is not lost in silence.
    let shown = told(&site, &token, "ais")["ais"][0]["tools"].take();
    assert_eq!(shown, json!(["a1/messages.list", "a0/list_issues"]));

    let change = |form: &str| site.post(&token, "/ais/change", form);
    for (form, purpose) in [
        (format!("ai=i2&{POST}"), "/ais/change i2 a1/message.post"),
        ("ai=i2".to_owned(), "/ais/change i2 "),
    ] {
        assert_eq!(change(&form).status, StatusCode::FORBIDDEN);
        for other in ["", "/ais/change i2 a1/messages.list", "/ais/change i1 "] {
            let form = format!("{form}&{}", by(&site, &device, other));
            assert_eq!(change(&form).status, StatusCode::FORBIDDEN, "{other}");
        }
        assert_eq!(gate.asked(), Vec::<String>::new());
        let form = format!("{form}&{}", by(&site, &device, purpose));
        assert_eq!(change(&form).to.as_deref(), Some("/ais"));
        assert_eq!(gate.asked().len(), 1);
    }
}

#[test]
fn an_ai_is_ended_at_once_and_stays_in_the_list_of_those_that_ended() {
    let (site, gate, token, _) = linked();
    let reply = site.post(&token, "/ais/end", "ai=i2");
    assert_eq!(reply.to.as_deref(), Some("/ais"));
    assert_eq!(gate.asked(), ["end i2"]);
    let ais = told(&site, &token, "ais")["ais"].take();
    assert_eq!((&ais[0]["id"], &ais[1]["id"]), (&json!("i2"), &json!("i1")));
    assert!(ais[0]["ended"].is_null() && ais[1]["ended"].is_string());
}

#[test]
fn the_page_names_the_address_where_ais_can_be_let_in() {
    let (site, _, token, _) = linked();
    for page in ["/api/ask?id=w-1", "/api/ais"] {
        let told = site.ask(HERE, &token, page, None).body;
        let told: Value = serde_json::from_str(&told).unwrap();
        assert_eq!(told["elsewhere"], PUBLISHED);
        assert_eq!(told["address"], format!("{PUBLISHED}/mcp"));
    }
    let site = Site::new();
    let told = site.told(&site.enter(), "ais");
    assert_eq!(
        (&told["has_gate"], &told["ais"]),
        (&json!(false), &json!([]))
    );
}

#[test]
fn a_rule_for_an_ai_is_shown_with_what_it_calls_itself() {
    let (site, _, token, _) = linked();
    let rule = "[[rule]]\naccount = \"studio\"\naction = \"message.post\"\ndecision = \"never\"\nwho = \"i1\"\n";
    std::fs::write(site.page.places.rules(), rule).unwrap();
    let told = site.told(&token, "rules")["rules"][0].take();
    assert_eq!(
        (&told["who"], &told["calls_itself"]),
        (&json!("i1"), &json!("Old <i>one</i>"))
    );
    assert_eq!(told["service"], "slack");
}
