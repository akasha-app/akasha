//! Other AIs, let in beside a Gate that only notes what it is asked for.

use super::connecting::{by, linked};
use super::*;

const ASK: &str = "/ais/ask?id=w-1";
const POST: &str = "tool=a1%2Fmessage.post";

fn policy(reply: Reply) -> String {
    let response = reply.into_response();
    let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
    policy.to_str().unwrap().to_owned()
}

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

#[test]
fn what_an_ai_says_is_shown_as_text_and_marks_nothing() {
    let (site, _, token, _) = linked();
    let reply = site.ask(PUBLISHED, &token, ASK, None);
    let page = reply.body.clone();
    assert!(page.contains("calls itself <q>Draft &lt;b&gt;helper&lt;/b&gt;</q>"));
    assert!(page.contains("<code>http://localhost:3118/callback</code>"));
    assert!(page.contains("any program there"), "{page}");
    assert!(!page.contains(r#"href="http://localhost"#), "{page}");
    assert!(page.contains(r#"value="a1/message.post""#), "{page}");
    assert!(!page.contains(r#"" checked"#), "{page}");
    // Browsers hold the page also to where the answer leads.
    let policy = policy(reply);
    assert!(policy.contains("form-action 'self' https: http://localhost:3118;"));
    assert!(policy.contains("frame-ancestors 'none'"));
}

#[test]
fn a_question_that_is_over_is_told_and_answers_nothing() {
    let (site, gate, token, device) = linked();
    let page = site.ask(PUBLISHED, &token, "/ais/ask?id=w-9", None);
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(page.body.contains("ask again"), "{}", page.body);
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
    let page = get("", "/login?asks=w-1").body;
    assert!(page.contains(r#"data-then="/ais/ask?id=w-1""#), "{page}");
    assert!(page.contains(r#"name="asks" value="w-1""#), "{page}");

    let post = |form: &str| site.ask(PUBLISHED, "", "/login", Some(form));
    let wrong = post("code=AAAAA-AAAAA&asks=w-1");
    assert_eq!(to(wrong), "/login?wrong&asks=w-1");
    let code = login(&site.page.places).unwrap();
    let code = code["code"].as_str().unwrap();
    let reply = post(&format!("code={code}&asks=w-1"));
    let token = token(&reply);
    assert_eq!(to(reply), ASK);
    assert_eq!(to(get(&token, "/login?asks=w-1")), ASK);

    // Only to a question Gate knows, and to nothing else.
    for other in ["w-9", "//evil.example", "https:%2F%2Fevil.example", ""] {
        assert_eq!(to(get("", &format!("/ais/ask?id={other}"))), "/login");
        let page = get("", &format!("/login?asks={other}")).body;
        assert!(page.contains(r#"data-then="/""#), "{page}");
        assert!(!page.contains("evil") && !page.contains("w-9"), "{page}");
        let code = login(&site.page.places).unwrap();
        let code = code["code"].as_str().unwrap();
        assert_eq!(to(post(&format!("code={code}&asks={other}"))), "/");
    }
}

#[test]
fn what_an_ai_is_shown_changes_only_with_a_passkey_in_either_direction() {
    let (site, gate, token, device) = linked();
    let page = site.ask(PUBLISHED, &token, "/ais", None).body;
    assert!(
        page.contains(r#"value="a1/messages.list" checked"#),
        "{page}"
    );
    assert!(page.contains(r#"value="a1/message.post">"#), "{page}");
    // What it is shown of an account that is gone is not lost in silence.
    assert!(page.contains(r#"value="a0/issues.list" checked"#), "{page}");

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
    let page = site.ask(PUBLISHED, &token, "/ais", None).body;
    let (there, ended) = page.split_once(r#"<details id="ended">"#).unwrap();
    assert!(there.contains(r#"name="ai" value="i2""#) && !there.contains("i1"));
    assert!(ended.contains("Old &lt;i&gt;one&lt;/i&gt;") && ended.contains("i1"));
    assert!(!ended.contains(r#"name="ai""#), "{ended}");
}

#[test]
fn ais_are_let_in_and_changed_only_where_gate_and_a_passkey_can_be_had() {
    let (site, _, token, _) = linked();
    for path in [ASK, "/ais"] {
        let page = site.ask(HERE, &token, path, None).body;
        assert!(!page.contains("data-signs"), "{page}");
        assert!(page.contains(&format!("{PUBLISHED}/ais")), "{page}");
    }
}

#[test]
fn a_rule_for_an_ai_is_shown_with_what_it_calls_itself() {
    let (site, _, token, _) = linked();
    let rule = "[[rule]]\naccount = \"studio\"\naction = \"message.post\"\ndecision = \"never\"\nwho = \"i1\"\n";
    std::fs::write(site.page.places.rules(), rule).unwrap();
    let page = site.ask(PUBLISHED, &token, "/settings", None).body;
    assert!(page.contains("for i1"), "{page}");
    assert!(page.contains("It calls itself <q>Old &lt;i&gt;one&lt;/i&gt;</q>"));
    assert!(page.contains("One is let in."), "{page}");
}
