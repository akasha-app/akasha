//! Accounts, as the person connects and disconnects them on the Desk.

use crate::calls::posted;
use crate::desk::{Browser, between};
use crate::lab::{Lab, until};
use crate::wire::Answer;
use akasha_gate::testing::Speaker;
use serde_json::json;

/// Goes on to the page the keys are typed on. With keys the service wants to be
/// told who the person is.
fn begin(desk: &Browser, name: &str, how: &str) -> Answer {
    let page = desk.open("/accounts/connect").body;
    let signs = format!("data-signs=\"made-up {how}\"");
    let typed = [("name", name), ("person", "haru")];
    let typed = match how {
        "keys" => &typed[..],
        _ => &typed[..1],
    };
    let asked = desk.send(&page, &[&signs], typed);
    assert_eq!(asked.status, 200, "{}", asked.body);
    asked
}

fn accounts(desk: &Browser) -> String {
    let page = desk.open("/settings").body;
    let from = page.find("id=\"accounts\"").expect(&page);
    page[from..].split("<h2").next().unwrap().into()
}

#[test]
fn an_account_is_connected_with_keys_gets_new_ones_and_is_disconnected() {
    let lab = Lab::new();
    let desk = lab.desk();

    let asked = begin(&desk, "print", "keys");
    let wrong = desk.send(&asked.body, &["/gate/"], &[("pin", "wrong")]);
    assert_eq!(wrong.status, 303, "{}", wrong.body);
    let told = desk.open(wrong.to()).body;
    assert!(
        told.contains("The service refused. It said: wrong_key"),
        "{told}"
    );
    assert!(!accounts(&desk).contains("print"));

    let asked = begin(&desk, "print", "keys");
    let done = desk.send(&asked.body, &["/gate/"], &[("pin", "1234")]);
    let told = desk.open(done.to()).body;
    assert!(told.contains("print is connected."), "{told}");
    let there = accounts(&desk);
    assert!(there.contains("for haru"), "{there}");
    let id = between(there.split("print").nth(1).unwrap(), "id=\"account-", "\"").to_owned();

    let holds = ["/accounts/rekey", id.as_str()];
    let asked = desk.send(&there, &holds, &[]);
    let done = desk.send(&asked.body, &["/gate/"], &[("pin", "4321")]);
    assert!(
        done.to().ends_with(&format!("connected={id}")),
        "{}",
        done.to()
    );

    let there = accounts(&desk);
    assert!(there.contains("for haru"), "{there}");
    let holds = ["/accounts/disconnect", id.as_str()];
    let gone = desk.send(&there, &holds, &[]);
    assert_eq!(gone.to(), "/settings#accounts");
    let there = accounts(&desk);
    assert!(
        !there.contains("print") && there.contains("studio"),
        "{there}"
    );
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
    let there = accounts(&desk);
    desk.send(&there, &["/accounts/disconnect"], &[]);

    let asked = begin(&desk, "print", "sign-in");
    let led = desk.send(&asked.body, &["/gate/"], &[("setup", "any")]);
    assert_eq!(led.status, 303, "{}", led.body);
    let to = led.to();
    assert!(to.starts_with("https://made-up.example/allow?"), "{to}");
    assert!(lets_go_to(&asked, to) && !lets_go_to(&desk.open("/settings"), to));
    let state = between(to, "state=", "&").to_owned();
    let back = to.split("back=").nth(1).unwrap();
    let back = back.replace("%3A", ":").replace("%2F", "/");
    assert_eq!(
        back,
        format!("http://localhost:{}/accounts/connect", lab.port)
    );

    let done = desk.open(&format!("{back}?state={state}&code=allowed"));
    let told = desk.open(done.to()).body;
    assert!(told.contains("print is connected."), "{told}");
    // The link is good for once.
    let again = desk.open(&format!("{back}?state={state}&code=allowed"));
    assert!(
        again.to().ends_with("failed=unknown_setup"),
        "{}",
        again.to()
    );

    // One who signs in again has the same account as before.
    let there = accounts(&desk);
    let id = between(&there, "id=\"account-", "\"").to_owned();
    let asked = desk.send(&there, &["/accounts/sign-in", &id], &[]);
    let led = desk.send(&asked.body, &["/gate/"], &[("setup", "any")]);
    let state = between(led.to(), "state=", "&").to_owned();
    let done = desk.open(&format!("{back}?state={state}&code=allowed"));
    assert!(
        done.to().ends_with(&format!("connected={id}")),
        "{}",
        done.to()
    );
    assert_eq!(accounts(&desk).matches("id=\"account-").count(), 1);

    let asked = begin(&desk, "press", "sign-in");
    let led = desk.send(&asked.body, &["/gate/"], &[("setup", "any")]);
    let state = between(led.to(), "state=", "&").to_owned();
    let refused = desk.open(&format!("{back}?state={state}&error=access_denied"));
    assert_eq!(refused.to(), "/accounts/connect?refused");
    assert!(!accounts(&desk).contains("press"));
}

#[test]
fn a_sign_in_that_ended_is_told_of_once_and_waits_until_the_person_signs_in_again() {
    let lab = Lab::new();
    let desk = lab.desk();
    let id = between(&accounts(&desk), "id=\"account-", "\"").to_owned();
    // It comes after the studio, and the message has to go through it.
    let asked = begin(&desk, "yard", "keys");
    desk.send(&asked.body, &["/gate/"], &[("pin", "1234")]);
    assert_eq!(desk.desk()["signed_out"], json!([]));

    lab.board.end_sign_in("studio");
    let notice = until("the person is told", || {
        posted(&lab, "person").into_iter().next()
    });
    let begins = "Something waits for you on the Desk.";
    assert!(notice.text.starts_with(begins), "{}", notice.text);
    let told = desk.desk()["signed_out"].take();
    assert_eq!(
        told,
        json!([{ "id": id, "name": "studio", "service": "made-up" }])
    );
    let page = desk.open("/accounts/again").body;
    assert!(page.contains("Sign in to studio again"), "{page}");
    assert!(!page.contains("Sign in to yard again"), "{page}");

    let asked = desk.send(&page, &["/accounts/sign-in", &id], &[]);
    let led = desk.send(&asked.body, &["/gate/"], &[("setup", "any")]);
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
    let page = desk.open("/accounts/again").body;
    assert!(page.contains("Every account is signed in"), "{page}");
    assert!(!page.contains("/accounts/sign-in"), "{page}");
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
    desk.send(&asked.body, &["/gate/"], &[("pin", "1234")]);
    crate::lab::until("the clerk left", || (!clerk.process.runs()).then_some(()));
    lab.board.say(Speaker::Person, "person", None, "And today?");
    let next = lab.run();
    assert_ne!(next.process, clerk.process);
    assert!(next.tools().contains(&"print__message_post".to_owned()));
}
