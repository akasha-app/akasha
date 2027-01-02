//! Accounts, as the person connects and disconnects them on the Desk.

use crate::calls::posted;
use crate::desk::{Browser, between};
use crate::lab::{Lab, until, until_within};
use crate::wire::Answer;
use akasha_gate::testing::Speaker;
use serde_json::json;
use std::time::Duration;

/// Goes on to the page the keys are typed on. With keys the service wants to be
/// told who the person is.
fn begin(desk: &Browser, name: &str, how: &str) -> Answer {
    let mut fields = vec![("service", "made-up"), ("how", how), ("name", name)];
    let person = if how == "keys" { "haru" } else { "" };
    if how == "keys" {
        fields.push(("person", person));
    }
    let signs = format!("made-up {how} {name} {person}");
    let asked = desk.step("/accounts/connect", &fields, &signs);
    assert_eq!(asked.status, 200, "{}", asked.body);
    asked
}

fn of(desk: &Browser, path: &str, id: &str) -> Answer {
    desk.step(path, &[("account", id)], id)
}

/// The id of an account there is.
fn id_of(desk: &Browser, name: &str) -> String {
    let account = desk.account(name).expect(name);
    account["id"].as_str().unwrap().to_owned()
}

#[test]
fn an_account_is_connected_with_keys_gets_new_ones_and_is_disconnected() {
    let lab = Lab::new();
    let desk = lab.desk();

    let asked = begin(&desk, "print", "keys");
    let wrong = desk.hand_over(&asked, &[("pin", "wrong")]);
    assert_eq!(wrong.status, 303, "{}", wrong.body);
    let why = "/accounts/connect?failed=service_refused&why=wrong_key";
    assert!(wrong.to().ends_with(why), "{}", wrong.to());
    assert!(desk.account("print").is_none());

    let asked = begin(&desk, "print", "keys");
    let done = desk.hand_over(&asked, &[("pin", "1234")]);
    let account = desk.account("print").expect("it is connected");
    assert_eq!(account["signed_in"]["person"], "haru");
    let id = account["id"].as_str().unwrap();
    let connected = format!("/accounts/connect?connected={id}");
    assert!(done.to().ends_with(&connected), "{}", done.to());

    let asked = of(&desk, "/accounts/rekey", id);
    let done = desk.hand_over(&asked, &[("pin", "4321")]);
    assert!(done.to().ends_with(&connected), "{}", done.to());
    assert_eq!(
        desk.account("print").unwrap()["signed_in"]["person"],
        "haru"
    );

    let gone = of(&desk, "/accounts/disconnect", id);
    assert_eq!(gone.to(), "/accounts");
    assert!(desk.account("print").is_none() && desk.account("studio").is_some());
}

/// Whether the page of that answer may lead to this address by a form.
fn lets_go_to(page: &Answer, to: &str) -> bool {
    let policy = page.header("content-security-policy").unwrap();
    let mut rules = policy.split("; ");
    let sites = rules.find_map(|rule| rule.strip_prefix("form-action "));
    let mut sites = sites.unwrap().split(' ');
    sites.any(|site| site != "'self'" && to.starts_with(site))
}

#[test]
fn an_account_is_connected_by_signing_in_at_the_service() {
    let lab = Lab::new();
    let desk = lab.desk();
    // The studio is the person's own account there already.
    of(&desk, "/accounts/disconnect", &id_of(&desk, "studio"));

    let asked = begin(&desk, "print", "sign-in");
    let led = desk.hand_over(&asked, &[("setup", "any")]);
    assert_eq!(led.status, 303, "{}", led.body);
    let to = led.to();
    assert!(to.starts_with("https://made-up.example/allow?"), "{to}");
    assert!(lets_go_to(&asked, to) && !lets_go_to(&desk.open("/accounts"), to));
    let state = between(to, "state=", "&").to_owned();
    let back = to.split("back=").nth(1).unwrap();
    let back = back.replace("%3A", ":").replace("%2F", "/");
    assert_eq!(
        back,
        format!("http://localhost:{}/accounts/connect", lab.port)
    );

    let done = desk.open(&format!("{back}?state={state}&code=allowed"));
    let id = id_of(&desk, "print");
    let connected = format!("/accounts/connect?connected={id}");
    assert_eq!(done.to(), connected);
    // The link is good for once.
    let again = desk.open(&format!("{back}?state={state}&code=allowed"));
    assert!(
        again.to().ends_with("failed=unknown_setup"),
        "{}",
        again.to()
    );

    // One who signs in again has the same account as before.
    let asked = of(&desk, "/accounts/sign-in", &id);
    let led = desk.hand_over(&asked, &[("setup", "any")]);
    let state = between(led.to(), "state=", "&").to_owned();
    let done = desk.open(&format!("{back}?state={state}&code=allowed"));
    assert_eq!(done.to(), connected);
    assert_eq!(desk.accounts().len(), 1);

    let asked = begin(&desk, "press", "sign-in");
    let led = desk.hand_over(&asked, &[("setup", "any")]);
    let state = between(led.to(), "state=", "&").to_owned();
    let refused = desk.open(&format!("{back}?state={state}&error=access_denied"));
    assert_eq!(refused.to(), "/accounts/connect?refused");
    assert!(desk.account("press").is_none());
}

#[test]
fn a_sign_in_that_ended_is_told_of_once_and_waits_until_the_person_signs_in_again() {
    let lab = Lab::new();
    let desk = lab.desk();
    let id = id_of(&desk, "studio");
    // It comes after the studio, and the message has to go through it.
    let asked = begin(&desk, "yard", "keys");
    desk.hand_over(&asked, &[("pin", "1234")]);
    assert_eq!(desk.desk()["signed_out"], json!([]));

    lab.board.end_sign_in("studio");
    // More may come in a moment, so a minute goes by first.
    let patience = Duration::from_secs(120);
    let notice = until_within(patience, "the person is told", || {
        posted(&lab, "person").into_iter().next()
    });
    let begins = "One thing on the Desk cannot wait.";
    assert!(notice.text.starts_with(begins), "{}", notice.text);
    let told = desk.desk()["signed_out"].take();
    assert_eq!(
        told,
        json!([{
            "id": id, "wait": format!("account:{id}"), "name": "studio",
            "service": "made-up", "tells_news": true,
        }])
    );
    let signed_out =
        || ["studio", "yard"].map(|one| desk.account(one).unwrap()["signed_out"].take());
    assert_eq!(signed_out(), [json!(true), json!(false)]);

    let asked = of(&desk, "/accounts/sign-in", &id);
    let led = desk.hand_over(&asked, &[("setup", "any")]);
    let state = between(led.to(), "state=", "&");
    let done = desk.open(&format!("/accounts/connect?state={state}&code=allowed"));
    assert!(
        done.to().ends_with(&format!("connected={id}")),
        "{}",
        done.to()
    );
    until("nothing waits any more", || {
        posted(&lab, "person").is_empty().then_some(())
    });
    assert_eq!(desk.desk()["signed_out"], json!([]));
    assert_eq!(signed_out(), [json!(false), json!(false)]);
    // One taken back would leave no trace on the board.
    let sent = desk.open("/api/sent").body;
    assert_eq!(sent.matches("message.post").count(), 1, "{sent}");
}

#[test]
fn a_clerk_that_does_not_know_a_new_account_leaves_and_the_next_one_does() {
    let lab = Lab::new();
    lab.board
        .say(Speaker::Person, "person", None, "Good morning.");
    let clerk = lab.run();
    clerk.stand_by();
    lab.board
        .say(Speaker::Person, "person", None, "Did it rain?");
    let same = lab.run();
    assert_eq!(same.process, clerk.process, "it takes the next turn");
    assert!(!same.tools().contains(&"print__message_post".to_owned()));
    same.stand_by();

    let desk = lab.desk();
    let asked = begin(&desk, "print", "keys");
    desk.hand_over(&asked, &[("pin", "1234")]);
    crate::lab::until("the clerk left", || (!clerk.process.runs()).then_some(()));
    lab.board.say(Speaker::Person, "person", None, "And today?");
    let next = lab.run();
    assert_ne!(next.process, clerk.process);
    assert!(next.tools().contains(&"print__message_post".to_owned()));
}
