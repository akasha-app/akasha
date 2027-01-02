//! Accounts, connected and disconnected beside a Gate that only notes what it
//! is asked for.

use super::*;
use crate::outside::{Connecting, SignedOut};
use akasha_gate::{Claimed, SignedInAs};
use std::collections::BTreeSet;

#[derive(Clone, Default)]
pub(super) struct Linking {
    asked: Arc<Mutex<Vec<String>>>,
    /// The code it refuses with.
    refuses: Arc<Mutex<Option<&'static str>>>,
    /// Whether the sign-in to an account at GitHub ended.
    ended: Arc<AtomicBool>,
    /// Whether Gate cannot tell so.
    in_doubt: Arc<AtomicBool>,
    /// What is said of an account of a described service, if there is one.
    described: Arc<Mutex<Option<Value>>>,
    /// Whether there is an account at Gmail, whose sign-in ended.
    has_mail: Arc<AtomicBool>,
}

impl Linking {
    fn note<T>(&self, asked: String, answer: T) -> Result<T> {
        self.asked.lock().unwrap().push(asked);
        match *self.refuses.lock().unwrap() {
            Some(code) => Err(Error::Component {
                command: "Gate".into(),
                code: code.into(),
            }),
            None => Ok(answer),
        }
    }

    pub(super) fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Directory for Linking {
    fn accounts(&self) -> Vec<crate::consent::Account> {
        let accounts = Beyond::accounts(self).unwrap().into_iter();
        let account = |one: Account| crate::consent::Account {
            name: one.name,
            connection: one.id.as_str().into(),
            ended: false,
        };
        accounts.map(account).collect()
    }

    fn has_tool(&self, connection: &str, tool: &str) -> Option<bool> {
        let tools = self.tools(&connection.into()).unwrap();
        Some(tools.iter().any(|one| one.name == tool))
    }

    fn find(&self, _: &str, name: &str) -> Result<Option<String>> {
        Ok(Some(name.into()))
    }

    fn reading(&self, _: &str) -> Option<String> {
        None
    }

    fn ais(&self) -> Vec<String> {
        Vec::new()
    }

    fn endings(&self, _: i64) -> Option<usize> {
        None
    }
}

impl Beyond for Linking {
    fn paths(&self) -> Option<Router> {
        None
    }

    fn directory(&self) -> Option<Arc<dyn Directory>> {
        Some(Arc::new(self.clone()))
    }

    fn look_again(&self) {}

    fn place(&self) -> Option<Place> {
        None
    }

    fn titles(&self) -> HashMap<i64, String> {
        HashMap::new()
    }

    fn services(&self) -> Result<Vec<Connector>> {
        let made_up = akasha_gate::testing::Board::new().connector();
        Ok([akasha_gate::connectors(), vec![made_up]].concat())
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        let studio = Account {
            id: "a1".into(),
            name: "studio".into(),
            service: "slack".into(),
            signed_in: SignedInAs::default(),
            listening: true,
            tells_news: true,
            trouble: None,
            reading: None,
            description: None,
            ended: None,
        };
        let hub = Account {
            id: "a2".into(),
            name: "hub".into(),
            service: "github".into(),
            listening: false,
            trouble: (!self.in_doubt.load(Ordering::Relaxed))
                .then(|| "sign_in_ended".parse().unwrap()),
            ..studio.clone()
        };
        let plans = self.described.lock().unwrap().clone();
        let plans = plans.map(|description| Account {
            id: "a3".into(),
            name: "plans".into(),
            service: "mcp".into(),
            listening: false,
            tells_news: description.get("watch").is_some(),
            description: Some(description),
            ..studio.clone()
        });
        let hub = self.ended.load(Ordering::Relaxed).then_some(hub);
        let mail = Account {
            id: "a4".into(),
            name: "post".into(),
            service: "gmail".into(),
            listening: false,
            trouble: Some("sign_in_ended".parse().unwrap()),
            ..studio.clone()
        };
        let mail = self.has_mail.load(Ordering::Relaxed).then_some(mail);
        let all = [studio].into_iter().chain(hub).chain(plans).chain(mail);
        Ok(all.collect())
    }

    fn calls(&self, _: usize) -> Result<Vec<CallView>> {
        Ok(Vec::new())
    }

    fn ledger(&self, _: LedgerFilter) -> Result<(Vec<Entry>, bool)> {
        Ok((Vec::new(), false))
    }

    fn connect(&self, what: Connecting, back: &str, _: Confirmed) -> Result<KeyForm> {
        let form = KeyForm {
            fields: match &what {
                Connecting::SignIn(new) if new.description.is_some() => Vec::new(),
                _ => vec!["bot".into(), "new<field>".into()],
            },
            post_to: "/gate/keys/ticket".into(),
            until: Timestamp::now(),
        };
        self.note(format!("{what:?} {back}"), form)
    }

    fn finish_sign_in(&self, state: &str, answer: SignInAnswer) -> Result<Option<AccountId>> {
        let account = matches!(answer, SignInAnswer::Code { .. }).then(|| "a1".into());
        self.note(format!("{state} {answer:?}"), account)
    }

    fn disconnect(&self, account: &AccountId, _: Confirmed) -> Result<bool> {
        self.note(
            format!("disconnect {}", account.as_str()),
            account.as_str() == "a1",
        )
    }

    fn tools(&self, account: &AccountId) -> Result<Vec<Tool>> {
        let described = self.described.lock().unwrap().clone();
        let described = described.filter(|_| account.as_str() == "a3");
        let target = described
            .as_ref()
            .map(|one| &one["tools"]["send_away"]["target"]);
        let tool = |name, reads| Tool::new(name, reads, json!({}));
        let claimed = |name, reads_only| Tool {
            reads_only: None,
            claimed: Claimed {
                reads_only,
                ..Claimed::default()
            },
            ..tool(name, false)
        };
        Ok(vec![
            tool("message.post", false),
            tool("messages.list", true),
            claimed("search<all>", Some(true)),
            Tool {
                // By the description that came with Gate.
                target: Some("board".into()),
                ..claimed("shelve", None)
            },
            Tool {
                target: target.and_then(|one| one.as_str()).map(Into::into),
                schema: json!({ "properties": {
                    "folder": { "type": "string" }, "to": { "type": ["string", "null"] },
                    "tags": { "type": "array" } } }),
                ..claimed("send_away", None)
            },
        ])
    }

    fn describe(&self, account: &AccountId, description: Value, _: Confirmed) -> Result<()> {
        self.note(format!("describe {} {description}", account.as_str()), ())
    }

    fn grant_asked(&self, id: &str) -> Result<Grant> {
        match id {
            "w-1" => Ok(Grant {
                calls_itself: Some("Draft <b>helper</b>".into()),
                redirect: "http://localhost:3118/callback".into(),
                wants: vec!["message.post".into()],
                until: Timestamp::now(),
            }),
            _ => Err(Error::Component {
                command: "Gate".into(),
                code: "grant_over".into(),
            }),
        }
    }

    fn grant(&self, id: &str, _: Confirmed, say: GrantAnswer) -> Result<Redirect> {
        self.grant_asked(id)?;
        let to = "http://localhost:3118/callback?code=SECRET".into();
        self.note(format!("{id} {say:?}"), Redirect { to })
    }

    fn ais(&self) -> Result<Vec<Ai>> {
        let ai = |id: &str, name: Option<&str>, ended| Ai {
            id: id.into(),
            calls_itself: name.map(Into::into),
            redirect: "https://ai.example/callback".into(),
            tools: vec![
                ToolRef {
                    account: "a1".into(),
                    tool: "messages.list".into(),
                },
                ToolRef {
                    account: "a0".into(),
                    tool: "list_issues".into(),
                },
            ],
            let_in: Timestamp::UNIX_EPOCH,
            until: Timestamp::now(),
            ended,
        };
        Ok(vec![
            ai("i1", Some("Old <i>one</i>"), Some(Timestamp::now())),
            ai("i2", None, None),
        ])
    }

    fn change_ai(&self, id: &AiId, _: Confirmed, tools: Vec<ToolRef>) -> Result<()> {
        self.note(format!("change {} {tools:?}", id.as_str()), ())
    }

    fn end_ai(&self, id: &AiId) -> Result<bool> {
        self.note(format!("end {}", id.as_str()), true)
    }
}

/// A site with a Gate, and a login where a passkey is registered.
pub(super) fn linked() -> (Site, Linking, String, Device) {
    let gate = Linking::default();
    let site = Site::beside(gate.clone());
    std::fs::create_dir_all(site.page.places.component("gate")).unwrap();
    let device = Device::new();
    let token = site.register(&device);
    (site, gate, token, device)
}

pub(super) fn by(site: &Site, device: &Device, purpose: &str) -> String {
    site.reset();
    signed_to(site, device, Act::Get, PUBLISHED, purpose)
}

/// What the server told with this very page.
fn only_here(page: &Reply) -> Value {
    let (_, told) = page
        .body
        .split_once(r#"name="akasha-told" content=""#)
        .unwrap();
    let told = told.split('"').next().unwrap();
    let told = told.replace("&quot;", "\"").replace("&lt;", "<");
    serde_json::from_str(&told.replace("&gt;", ">").replace("&amp;", "&")).unwrap()
}

const STUDIO: &str = "service=slack&how=sign-in&name=studio";

#[test]
fn an_account_is_connected_only_with_a_passkey_for_what_was_typed() {
    let (site, gate, token, device) = linked();
    let connect = |form: &str| site.post(&token, "/accounts/connect", form);
    assert_eq!(connect(STUDIO).status, StatusCode::FORBIDDEN);
    for purpose in [
        "",
        "/accounts/connect slack sign-in other ",
        "/accounts/connect slack keys studio ",
        "/accounts/rekey a1",
    ] {
        let form = format!("{STUDIO}&{}", by(&site, &device, purpose));
        assert_eq!(connect(&form).status, StatusCode::FORBIDDEN, "{purpose}");
    }
    assert_eq!(gate.asked(), Vec::<String>::new());

    let answer = by(&site, &device, "/accounts/connect slack sign-in studio ");
    let page = connect(&format!("{STUDIO}&{answer}"));
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    let asked = gate.asked().remove(0);
    assert!(asked.starts_with("SignIn(") && asked.ends_with(" /accounts/connect"));
    assert!(asked.contains("person: None"), "{asked}");

    let answer = by(
        &site,
        &device,
        "/accounts/connect slack keys studio U012AB3CD",
    );
    connect(&format!(
        "service=slack&how=keys&name=studio&person=U012AB3CD&{answer}"
    ));
    let asked = gate.asked().remove(0);
    assert!(asked.starts_with("Keys(") && asked.contains("U012AB3CD"));
    assert!(asked.contains("replace: false"), "{asked}");
}

#[test]
fn the_page_for_the_keys_is_told_where_gate_takes_them() {
    let (site, _, token, device) = linked();
    let answer = by(&site, &device, "/accounts/connect slack sign-in studio ");
    let page = site.post(&token, "/accounts/connect", &format!("{STUDIO}&{answer}"));
    let keys = json!({
        "post_to": "/gate/keys/ticket", "fields": ["bot", "new<field>"],
        "service": "slack", "name": "studio",
    });
    assert_eq!(only_here(&page), json!({ "keys": keys }));
    assert!(!page.body.contains("<field>"), "{}", page.body);

    let answer = by(&site, &device, "/accounts/rekey a1");
    let page = site.post(&token, "/accounts/rekey", &format!("account=a1&{answer}"));
    assert_eq!(only_here(&page)["keys"], keys);
}

#[test]
fn a_step_that_was_not_signed_is_told_of_on_a_page() {
    let (site, _, token, _) = linked();
    let page = site.post(&token, "/accounts/connect", STUDIO);
    assert_eq!(page.status, StatusCode::FORBIDDEN);
    assert_eq!(only_here(&page)["failed"]["status"], 403);
}

#[test]
fn only_the_form_of_a_sign_in_may_lead_to_another_site() {
    let (site, _, token, device) = linked();
    let policy = |reply: Reply| {
        let response = reply.into_response();
        let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
        policy.to_str().unwrap().to_owned()
    };
    let sign_in = by(&site, &device, "/accounts/connect slack sign-in studio ");
    let page = site.post(&token, "/accounts/connect", &format!("{STUDIO}&{sign_in}"));
    assert!(policy(page).contains("form-action 'self' https:;"));

    let keys = by(&site, &device, "/accounts/connect github keys hub ");
    let form = format!("service=github&how=keys&name=hub&{keys}");
    let page = site.post(&token, "/accounts/connect", &form);
    assert!(policy(page).contains("form-action 'self';"));
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None);
    assert!(policy(page).contains("form-action 'self';"));
}

#[test]
fn the_code_of_a_service_leaves_the_address_at_once() {
    let (site, gate, token, _) = linked();
    let get = |path: &str| site.ask(PUBLISHED, &token, path, None);
    let back = get("/accounts/connect?state=s1&code=SECRET");
    assert_eq!(back.to.as_deref(), Some("/accounts/connect?connected=a1"));
    assert_eq!(gate.asked(), ["s1 Code(…)"]);
    let back = get("/accounts/connect?state=s1&error=access_denied");
    assert_eq!(back.to.as_deref(), Some("/accounts/connect?refused"));
    assert_eq!(gate.asked(), ["s1 Refused"]);
    *gate.refuses.lock().unwrap() = Some("unknown_setup");
    let back = get("/accounts/connect?state=s1&code=SECRET");
    let to = back.to.unwrap();
    assert_eq!(to, "/accounts/connect?failed=unknown_setup");
    assert_eq!(get(&to).status, StatusCode::OK);

    gate.asked();
    let nobody = site.ask(PUBLISHED, "", "/accounts/connect?state=s1&code=x", None);
    assert_eq!(nobody.to.as_deref(), Some("/login"));
    assert_eq!(gate.asked(), Vec::<String>::new());
}

#[test]
fn what_gate_does_not_begin_is_told_on_the_page() {
    let (site, gate, token, device) = linked();
    *gate.refuses.lock().unwrap() = Some("account_exists");
    let answer = by(&site, &device, "/accounts/connect slack sign-in studio ");
    let reply = site.post(&token, "/accounts/connect", &format!("{STUDIO}&{answer}"));
    let to = reply.to.as_deref();
    assert_eq!(to, Some("/accounts/connect?failed=account_exists"));
}

#[test]
fn an_account_gets_new_keys_or_goes_only_with_a_passkey_for_that_account() {
    let (site, gate, token, device) = linked();
    for path in ["/accounts/rekey", "/accounts/disconnect"] {
        for purpose in ["", &format!("{path} a2"), "/accounts/connect a1"] {
            let form = format!("account=a1&{}", by(&site, &device, purpose));
            let reply = site.post(&token, path, &form);
            assert_eq!(reply.status, StatusCode::FORBIDDEN, "{path} {purpose}");
        }
    }
    assert_eq!(gate.asked(), Vec::<String>::new());

    let form = format!("account=a1&{}", by(&site, &device, "/accounts/rekey a1"));
    let page = site.post(&token, "/accounts/rekey", &form);
    assert!(page.body.contains("/gate/keys/ticket"), "{}", page.body);
    assert_eq!(
        gate.asked(),
        [r#"NewKeys(AccountId("a1")) /accounts/connect"#]
    );

    let answer = by(&site, &device, "/accounts/disconnect a1");
    let reply = site.post(
        &token,
        "/accounts/disconnect",
        &format!("account=a1&{answer}"),
    );
    assert_eq!(reply.to.as_deref(), Some("/accounts"));
    assert_eq!(gate.asked(), ["disconnect a1"]);
    let answer = by(&site, &device, "/accounts/disconnect a2");
    let reply = site.post(
        &token,
        "/accounts/disconnect",
        &format!("account=a2&{answer}"),
    );
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
}

#[test]
fn a_service_is_believed_only_with_a_passkey_and_until_the_person_says_otherwise() {
    let (site, _, token, device) = linked();
    let set = |account: &str, how: &str, answer: &str| {
        let form = format!("account={account}&how={how}&{answer}");
        site.post(&token, "/accounts/believe", &form).status
    };
    let trusts = || site.consent().trusts("a1").unwrap();
    for purpose in [
        "",
        "/accounts/believe a1 ask",
        "/accounts/believe a2 believe",
    ] {
        let answer = by(&site, &device, purpose);
        assert_eq!(set("a1", "believe", &answer), StatusCode::FORBIDDEN);
        assert!(!trusts(), "{purpose}");
    }
    let answer = by(&site, &device, "/accounts/believe a1 believe");
    assert_eq!(set("a1", "believe", &answer), StatusCode::SEE_OTHER);
    assert!(trusts());
    let all = told(&site, &token, "/api/accounts");
    assert_eq!(all["accounts"][0]["trusts_claims"], true);
    assert_eq!(set("a1", "ask", ""), StatusCode::SEE_OTHER);
    assert!(!trusts());
    let answer = by(&site, &device, "/accounts/believe a9 believe");
    assert_eq!(set("a9", "believe", &answer), StatusCode::NOT_FOUND);
}

const HERE_TOO: &str = "https: http://localhost:* http://127.0.0.1:*";
const PLANS: &str =
    "service=mcp&how=sign-in&name=plans&address=http%3A%2F%2Flocalhost%3A4000%2Fmcp";

#[test]
fn a_server_is_connected_by_the_address_the_passkey_was_asked_for() {
    let (site, gate, token, device) = linked();
    let connect = |form: &str, purpose: &str| {
        let answer = by(&site, &device, purpose);
        site.post(&token, "/accounts/connect", &format!("{form}&{answer}"))
    };
    let typed = "/accounts/connect mcp sign-in plans ";
    for other in [
        "",
        " https://mcp.example/mcp ",
        " http://localhost:4000/mcp own",
    ] {
        let reply = connect(PLANS, &format!("{typed}{other}"));
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{other}");
    }
    assert_eq!(gate.asked(), Vec::<String>::new());

    let page = connect(PLANS, &format!("{typed} http://localhost:4000/mcp "));
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    // Gate asks for nothing, so there is only the step there.
    assert_eq!(only_here(&page)["keys"]["fields"], json!([]));
    let asked = gate.asked().remove(0);
    assert!(
        asked.contains("localhost:4000/mcp") && !asked.contains("client"),
        "{asked}"
    );
    let response = page.into_response();
    let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str();
    assert!(
        policy
            .unwrap()
            .contains("form-action 'self' https: http://localhost:*")
    );

    for (address, leads_to) in [
        ("http://[::1]:4000/mcp", HERE_TOO),
        ("HTTP://LOCALHOST:4000/mcp", HERE_TOO),
        ("https://localhost:4000/mcp", HERE_TOO),
        ("https://127.0.0.1/mcp", HERE_TOO),
        ("http://localhost:4000/team tools/mcp", HERE_TOO),
        ("https://localhost.example/mcp", "https:"),
        ("https://mcp.example/localhost", "https:"),
    ] {
        let form = format!("service=mcp&how=sign-in&name=plans&address={address}");
        let page = connect(&form, &format!("{typed} {address} "));
        let response = page.into_response();
        let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str();
        let forms = format!("form-action 'self' {leads_to};");
        let policy = policy.unwrap();
        assert!(policy.contains(&forms), "{address}: {policy}");
    }
    gate.asked();

    let own =
        "service=mcp&how=sign-in&name=plans&address=https%3A%2F%2Fmcp.example%2Fmcp&client=own";
    let page = connect(own, &format!("{typed} https://mcp.example/mcp own"));
    let asked = gate.asked().remove(0);
    assert!(asked.contains("\"client\": String(\"own\")"), "{asked}");
    let response = page.into_response();
    let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str();
    assert!(policy.unwrap().contains("form-action 'self' https:;"));
}

#[test]
fn the_person_says_where_the_tools_of_a_described_service_act() {
    let (site, gate, token, device) = linked();
    let described = json!({ "address": "https://mcp.example/mcp",
                            "tools": { "gone": { "target": "wall" }, "send_away": { "target": "to" } } });
    *gate.described.lock().unwrap() = Some(described);

    let send = |target: &str, purpose: &str| {
        let answer = by(&site, &device, purpose);
        let form = format!("account=a3&target={target}&{answer}");
        site.post(&token, "/accounts/describe", &form).status
    };
    for other in [
        r#"["send_away to"]"#,
        r#"["send_away","folder"]"#,
        "send_away folder",
    ] {
        let other = send(
            "send_away+folder",
            &format!("/accounts/describe a3 {other}"),
        );
        assert_eq!(other, StatusCode::FORBIDDEN);
    }
    assert_eq!(gate.asked(), Vec::<String>::new());
    let done = send(
        "send_away+folder",
        r#"/accounts/describe a3 ["send_away folder"]"#,
    );
    assert_eq!(done, StatusCode::SEE_OTHER);
    // What is not on the page stays as it was.
    let told = json!({ "address": "https://mcp.example/mcp",
                       "tools": { "gone": { "target": "wall" }, "send_away": { "target": "folder" } } });
    assert_eq!(gate.asked(), [format!("describe a3 {told}")]);
    let done = send("send_away", r#"/accounts/describe a3 ["send_away"]"#);
    assert_eq!(done, StatusCode::SEE_OTHER);
    let told = json!({ "address": "https://mcp.example/mcp",
                       "tools": { "gone": { "target": "wall" } } });
    assert_eq!(gate.asked(), [format!("describe a3 {told}")]);
}

#[test]
fn gate_is_set_up_when_the_person_wants_an_account_and_not_before() {
    let site = Site::new();
    let device = Device::new();
    let token = site.register(&device);
    let folder = site.page.places.component("gate");
    let gate = || {
        let all = told(&site, &token, "/api/accounts");
        (all["has_gate"].clone(), all["offers"].clone())
    };
    assert_eq!(gate(), (json!(false), Value::Null));
    let reply = site.post(&token, "/accounts/set-up", "");
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert!(!folder.exists());

    let answer = by(&site, &device, "/accounts/set-up ");
    let reply = site.post(&token, "/accounts/set-up", &answer);
    assert_eq!(reply.to.as_deref(), Some("/accounts/connect"));
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // It starts by and by, and the page goes on by itself then.
    assert_eq!(gate(), (json!(true), Value::Null));
}

#[test]
fn the_page_knows_whether_accounts_can_be_changed_from_where_it_is() {
    let (site, _, token, _) = linked();
    let all = told(&site, &token, "/api/accounts");
    let ways = |all: &Value| (all["elsewhere"].clone(), all["passkey"].clone());
    assert_eq!(ways(&all), (Value::Null, json!(true)));
    // Gate takes a form from one address alone.
    let here = site.told(&token, "accounts");
    assert_eq!(ways(&here), (json!(PUBLISHED), json!(false)));
    assert_eq!(here["site"], PUBLISHED);
}

/// Gate may ask the service for more than it did when the account was
/// connected.
#[test]
fn an_account_at_github_that_works_can_be_signed_in_to_again() {
    let (site, gate, token, device) = linked();
    gate.ended.store(true, Ordering::Relaxed);
    gate.in_doubt.store(true, Ordering::Relaxed);
    let all = told(&site, &token, "/api/accounts");
    assert_eq!(all["accounts"][1]["can_sign_in_again"], true);
    // Slack would make another account of it.
    assert_eq!(all["accounts"][0]["can_sign_in_again"], false);

    let answer = by(&site, &device, "/accounts/sign-in a2");
    let page = site.post(&token, "/accounts/sign-in", &format!("account=a2&{answer}"));
    assert!(page.body.contains("/gate/keys/ticket"), "{}", page.body);
}

#[test]
fn new_keys_are_asked_for_only_where_the_service_hands_some_out() {
    let (site, gate, token, _) = linked();
    gate.has_mail.store(true, Ordering::Relaxed);
    let all = told(&site, &token, "/api/accounts");
    let takes = |n: usize| all["accounts"][n]["takes_keys"].clone();
    assert_eq!([takes(0), takes(1)], [json!(true), json!(false)]);
}

/// Gate can be unable to tell of it for long after that, such as where it cannot
/// read what the service lists.
#[test]
fn who_signed_in_again_is_asked_no_more() {
    let (site, _gate, token, _) = linked();
    let known = SignedOut {
        ended: ["a1".to_owned(), "a2".to_owned()].into(),
        silent: ["a1".to_owned()].into(),
        in_doubt: BTreeSet::new(),
    };
    site.consent().note_signed_out(known.clone()).unwrap();
    let back = |query: &str| {
        let path = format!("/accounts/connect?state=s1&{query}");
        site.ask(PUBLISHED, &token, &path, None);
    };
    back("error=access_denied");
    assert_eq!(site.consent().signed_out().unwrap(), known.ended);
    back("code=x");
    let others = ["a2".to_owned()].into();
    assert_eq!(site.consent().signed_out().unwrap(), others);
    assert_eq!(site.consent().silent().unwrap(), BTreeSet::new());
}

#[test]
fn a_sign_in_that_is_done_does_not_fail_where_it_cannot_be_noted() {
    let (site, _gate, token, _) = linked();
    site.consent()
        .note_signed_out(SignedOut::default())
        .unwrap();
    let database = rusqlite::Connection::open(site.page.places.consent()).unwrap();
    database
        .execute("UPDATE seen SET mark='nonsense'", [])
        .unwrap();
    assert!(site.consent().note_signed_in("a1").is_err());
    let path = "/accounts/connect?state=s1&code=x";
    let reply = site.ask(PUBLISHED, &token, path, None);
    assert!(reply.status.is_redirection(), "{}", reply.status);
}

#[test]
fn an_account_whose_sign_in_ended_waits_on_the_desk_until_the_person_signs_in_again() {
    let (site, gate, token, device) = linked();
    let again = || {
        let all = told(&site, &token, "/api/accounts");
        all["accounts"][1]["signed_out"].clone()
    };
    let waits = || site.desk(&token)["signed_out"].take();
    let hub = json!([{ "id": "a2", "wait": "account:a2", "name": "hub", "service": "github", "tells_news": true }]);
    assert_eq!(waits(), json!([]));
    gate.ended.store(true, Ordering::Relaxed);
    // Gate, started again, cannot tell before it reached the service.
    gate.in_doubt.store(true, Ordering::Relaxed);
    assert_eq!(waits(), json!([]));
    assert_eq!(again(), false);
    let known = SignedOut {
        ended: ["a1".to_owned(), "a2".to_owned()].into(),
        ..SignedOut::default()
    };
    site.consent().note_signed_out(known).unwrap();
    assert_eq!(waits(), hub);
    site.consent()
        .note_signed_out(SignedOut::default())
        .unwrap();
    gate.in_doubt.store(false, Ordering::Relaxed);

    assert_eq!(waits(), hub);
    assert_eq!(again(), true);
    let all = told(&site, &token, "/api/accounts");
    assert_eq!(all["accounts"][0]["signed_out"], false);

    let send = |purpose: &str| {
        let form = format!("account=a2&{}", by(&site, &device, purpose));
        site.post(&token, "/accounts/sign-in", &form)
    };
    for purpose in ["", "/accounts/sign-in a1", "/accounts/rekey a2"] {
        assert_eq!(send(purpose).status, StatusCode::FORBIDDEN, "{purpose}");
    }
    assert_eq!(gate.asked(), Vec::<String>::new());
    let page = send("/accounts/sign-in a2");
    assert!(page.body.contains("/gate/keys/ticket"), "{}", page.body);
    assert_eq!(
        gate.asked(),
        [r#"SignInAgain(AccountId("a2")) /accounts/connect"#]
    );
    let response = page.into_response();
    let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
    assert!(
        policy
            .to_str()
            .unwrap()
            .contains("form-action 'self' https:;")
    );
}

fn told(site: &Site, token: &str, path: &str) -> Value {
    let reply = site.ask(PUBLISHED, token, path, None);
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    serde_json::from_str(&reply.body).unwrap()
}

#[test]
fn the_accounts_are_told_of_with_what_is_known_and_what_is_only_claimed() {
    let (site, gate, token, _) = linked();
    let described = json!({ "address": "https://mcp.example/mcp",
                            "tools": { "send_away": { "target": "to" } } });
    *gate.described.lock().unwrap() = Some(described);
    gate.ended.store(true, Ordering::Relaxed);
    site.consent().trust("a3", true).unwrap();
    let rules = crate::consent::tests::rule("never", "send_away", "*");
    std::fs::write(site.page.places.rules(), rules).unwrap();

    let all = told(&site, &token, "/api/accounts");
    assert_eq!(
        (&all["has_gate"], &all["rules_read"]),
        (&json!(true), &json!(true))
    );
    let [studio, hub, plans] = &all["accounts"].as_array().unwrap()[..] else {
        panic!("{all}");
    };
    assert_eq!(studio["can_sign_in_again"], false, "it makes another one");
    assert_eq!(studio["address"], Value::Null);
    assert_eq!(hub["trouble"], "sign_in_ended");
    assert_eq!(hub["can_sign_in_again"], true);
    assert_eq!(plans["can_sign_in_again"], true);
    let silent = |one: &Value| (one["tells_news"].clone(), one["in_doubt"].clone());
    assert_eq!(silent(hub), (json!(true), json!(false)));
    assert_eq!(silent(plans), (json!(false), json!(false)));
    assert_eq!(plans["id"], "a3");
    assert_eq!(plans["address"], "https://mcp.example/mcp");
    assert_eq!(
        (&studio["trusts_claims"], &plans["trusts_claims"]),
        (&json!(false), &json!(true))
    );

    let tool = |account: &Value, name: &str| {
        let tools = account["tools"].as_array().unwrap();
        tools
            .iter()
            .find(|one| one["name"] == name)
            .unwrap()
            .clone()
    };
    let post = tool(studio, "message.post");
    assert_eq!(
        (&post["reads_only"], &post["knows_target"]),
        (&json!(false), &json!(true))
    );
    let search = tool(studio, "search<all>");
    assert_eq!(search["reads_only"], Value::Null);
    assert_eq!(search["claims_reads"], true);
    assert_eq!(search["knows_target"], false);
    assert_eq!(search["arguments"], Value::Null);
    let shelve = tool(studio, "shelve");
    assert_eq!(
        (&shelve["knows_target"], &shelve["target"]),
        (&json!(true), &json!("board"))
    );
    assert_eq!(tool(studio, "send_away")["rule"], "never");
    let away = tool(plans, "send_away");
    assert_eq!(away["target"], "to");
    assert_eq!(away["arguments"], json!(["folder", "to"]));
    assert_eq!(
        (&away["knows_target"], &away["rule"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(tool(plans, "search<all>")["target"], Value::Null);

    std::fs::write(site.page.places.rules(), "[[rule").unwrap();
    let all = told(&site, &token, "/api/accounts");
    assert_eq!(all["rules_read"], false);
    assert_eq!(all["accounts"].as_array().unwrap().len(), 3);
}

#[test]
fn what_can_be_connected_is_told_of_with_what_each_way_asks_for() {
    let (site, _, token, _) = linked();
    let offers = told(&site, &token, "/api/accounts")["offers"].take();
    let way = |service: &str, how: &str| {
        let offers = offers.as_array().unwrap().iter();
        let mut offers = offers.filter(|one| one["service"] == service);
        let ways = offers.next().unwrap()["ways"].as_array().unwrap().clone();
        ways.into_iter().find(|one| one["how"] == how).unwrap()
    };
    assert_eq!(way("slack", "keys")["needs_person"], true);
    assert_eq!(way("slack", "keys")["fields"], json!(["bot", "app"]));
    assert_eq!(way("linear", "sign-in")["fields"], json!([]));
    assert_eq!(way("linear", "sign-in")["needs_address"], false);
    assert_eq!(way("mcp", "keys")["needs_address"], true);
    let app = offers[0]["app_definition"].as_str().unwrap();
    assert_eq!(offers[0]["service"], "slack");
    assert!(serde_json::from_str::<Value>(app).is_ok(), "{app}");
}

#[test]
fn a_tool_is_let_pass_only_with_a_passkey_for_that_tool_and_number() {
    let (site, _, token, device) = linked();
    let set = |how: &str, tool: &str, answer: &str| {
        let form = format!("account=a1&tool={}&how={how}&{answer}", coded(tool));
        site.post(&token, "/accounts/tool", &form).status
    };
    for purpose in [
        "",
        "/accounts/tool a1 allow 50 search<all>",
        "/accounts/tool a1 allow 5 send_away",
        "/accounts/tool a2 allow 5 search<all>",
        "/accounts/tool a1 never  search<all>",
        "/accounts/describe a1 allow 5 search<all>",
    ] {
        let answer = by(&site, &device, purpose);
        let refused = set("allow&per_day=5", "search<all>", &answer);
        assert_eq!(refused, StatusCode::FORBIDDEN, "{purpose}");
    }
    assert_eq!(site.rules(), "");

    let answer = by(&site, &device, "/accounts/tool a1 allow 5 search<all>");
    assert_eq!(
        set("allow&per_day=5", "search<all>", &answer),
        StatusCode::SEE_OTHER
    );
    let all = told(&site, &token, "/api/accounts");
    let tools = all["accounts"][0]["tools"].as_array().unwrap();
    let search = tools
        .iter()
        .find(|one| one["name"] == "search<all>")
        .unwrap();
    assert_eq!(
        (&search["rule"], &search["per_day"]),
        (&json!("allow"), &json!(5))
    );

    assert_eq!(set("never", "search<all>", ""), StatusCode::SEE_OTHER);
    assert_eq!(set("usual", "search<all>", ""), StatusCode::FORBIDDEN);
    assert_eq!(set("ask", "send_away", ""), StatusCode::SEE_OTHER);
    let before = site.rules();
    assert_eq!(set("ask", "gone", ""), StatusCode::NOT_FOUND);
    assert_eq!(set("sometimes", "send_away", ""), StatusCode::BAD_REQUEST);
    for known in ["message.post", "shelve"] {
        let answer = by(
            &site,
            &device,
            &format!("/accounts/tool a1 allow 5 {known}"),
        );
        let named = set("allow&per_day=5", known, &answer);
        assert_eq!(
            named,
            StatusCode::BAD_REQUEST,
            "the place of {known} is known"
        );
    }
    assert_eq!(site.rules(), before);
}

#[test]
fn one_answer_holds_for_the_rules_of_the_next_tools() {
    let (site, _, token, device) = linked();
    let allow = |tool: &str, answer: &str| {
        let form = format!(
            "account=a1&tool={}&how=allow&per_day=5&{answer}",
            coded(tool)
        );
        site.post(&token, "/accounts/tool", &form).status
    };
    let purpose = "/accounts/tool a1 allow 5 search<all>";
    site.reset();
    let answer = signed_in(&site, &device, Act::Get, PUBLISHED, purpose, &token);
    assert_eq!(allow("search<all>", &answer), StatusCode::SEE_OTHER);
    assert!(!is_asked_for(
        &site,
        &token,
        "/accounts/tool a1 allow 5 send_away"
    ));
    assert_eq!(allow("send_away", ""), StatusCode::SEE_OTHER);
    assert!(is_asked_for(
        &site,
        &token,
        "/accounts/describe a1 send_away"
    ));
}

#[test]
fn only_an_answer_that_lets_a_tool_pass_holds_and_only_for_the_like() {
    let (site, _, token, device) = linked();
    let set = |how: &str, tool: &str, answer: &str| {
        let form = format!("account=a1&tool={tool}&how={how}&{answer}");
        site.post(&token, "/accounts/tool", &form).status
    };
    let answer = |purpose: &str| {
        site.reset();
        signed_in(&site, &device, Act::Get, PUBLISHED, purpose, &token)
    };
    let never = answer("/accounts/tool a1 never  send_away");
    assert_eq!(set("never", "send_away", &never), StatusCode::SEE_OTHER);
    let allow = "/accounts/tool a1 allow 5 send_away";
    assert!(is_asked_for(&site, &token, allow));
    let refused = set("allow&per_day=5", "send_away", "");
    assert_eq!(refused, StatusCode::FORBIDDEN);

    let signed = answer(allow);
    let made = set("allow&per_day=5", "send_away", &signed);
    assert_eq!(made, StatusCode::SEE_OTHER);
    assert_eq!(set("never", "send_away", ""), StatusCode::SEE_OTHER);
    let usual = "/accounts/tool a1 usual  send_away";
    assert!(is_asked_for(&site, &token, usual));
    assert_eq!(set("usual", "send_away", ""), StatusCode::FORBIDDEN);
    let signed = answer(usual);
    assert_eq!(set("usual", "send_away", &signed), StatusCode::SEE_OTHER);
}
