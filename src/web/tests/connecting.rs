//! Accounts, connected and disconnected beside a Gate that only notes what it
//! is asked for.

use super::*;
use crate::outside::{Connecting, SignedOut};
use akasha_gate::{By, Claimed, SignedInAs};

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
fn the_keys_are_typed_into_a_form_that_goes_to_gate_alone() {
    let (site, _, token, device) = linked();
    let answer = by(&site, &device, "/accounts/connect slack sign-in studio ");
    let page = site.post(&token, "/accounts/connect", &format!("{STUDIO}&{answer}"));
    let form = page.body.split("<form").nth(1).unwrap();
    let form = form.split("</form>").next().unwrap();
    assert!(form.contains(r#"action="/gate/keys/ticket""#), "{form}");
    assert!(form.contains(r#"type="password" id="key-0" name="bot""#));
    assert!(form.contains(r#"name="new&lt;field&gt;""#));
    // Gate refuses a form with anything else in it, and whoever could open the
    // Desk has no business there.
    assert_eq!(form.matches("name=").count(), 2, "{form}");
    assert!(!form.contains(&proof(&token)));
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
fn what_came_of_it_is_told_in_words_and_nothing_else_is_repeated() {
    let (site, gate, token, _) = linked();
    let get = |path: &str| site.ask(PUBLISHED, &token, path, None);
    let done = get("/accounts/connect?connected=a1").body;
    assert!(done.contains("studio is connected"), "{done}");
    let failed = get("/accounts/connect?failed=service_refused&why=invalid_auth").body;
    assert!(failed.contains("invalid_auth"), "{failed}");
    let made_up = get("/accounts/connect?failed=Send+money&why=to+me+now").body;
    assert!(!made_up.contains("money") && !made_up.contains("to me now"));
    assert!(made_up.contains("did not work"), "{made_up}");

    let back = get("/accounts/connect?state=s1&code=SECRET");
    assert_eq!(back.to.as_deref(), Some("/accounts/connect?connected=a1"));
    assert_eq!(gate.asked(), ["s1 Code(…)"]);
    let back = get("/accounts/connect?state=s1&error=access_denied");
    assert_eq!(back.to.as_deref(), Some("/accounts/connect?refused"));
    assert_eq!(gate.asked(), ["s1 Refused"]);
    assert!(
        get("/accounts/connect?refused")
            .body
            .contains("not allowed")
    );
    *gate.refuses.lock().unwrap() = Some("unknown_setup");
    let back = get("/accounts/connect?state=s1&code=SECRET");
    let to = back.to.unwrap();
    assert_eq!(to, "/accounts/connect?failed=unknown_setup");
    assert!(get(&to).body.contains("over"));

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
    let to = reply.to.unwrap();
    assert_eq!(to, "/accounts/connect?failed=account_exists");
    let page = site.ask(PUBLISHED, &token, &to, None).body;
    assert!(page.contains("already has this name"), "{page}");
}

#[test]
fn an_account_gets_new_keys_or_goes_only_with_a_passkey_for_that_account() {
    let (site, gate, token, device) = linked();
    let accounts = site.ask(PUBLISHED, &token, "/accounts", None).body;
    for path in ["/accounts/rekey", "/accounts/disconnect"] {
        assert!(accounts.contains(path), "{accounts}");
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
    let accounts = || site.ask(PUBLISHED, &token, "/accounts", None).body;
    let page = accounts();
    assert!(page.contains("search&lt;all&gt;"), "{page}");
    assert!(!page.contains("send_away"), "it claims nothing: {page}");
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
    assert!(accounts().contains("Ask me again"));
    assert_eq!(set("a1", "ask", ""), StatusCode::SEE_OTHER);
    assert!(!trusts());
    let answer = by(&site, &device, "/accounts/believe a9 believe");
    assert_eq!(set("a9", "believe", &answer), StatusCode::NOT_FOUND);
}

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
    assert!(page.body.contains("Go there") && !page.body.contains("type=\"password\""));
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

    let here = PLANS.replace("localhost", "%5B%3A%3A1%5D");
    let page = connect(&here, &format!("{typed} http://[::1]:4000/mcp "));
    let response = page.into_response();
    let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str();
    assert!(policy.unwrap().contains("form-action 'self' https: http:;"));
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
fn whoever_has_to_register_a_client_is_told_with_which_address() {
    let (site, _, token, _) = linked();
    let path = "/accounts/connect?failed=service_refused&why=registration_needed";
    let page = site.ask(PUBLISHED, &token, path, None).body;
    let told = page.split("role=\"alert\">").nth(1).unwrap();
    let told = told.split("</p>").next().unwrap();
    assert!(
        told.contains(&format!("{PUBLISHED}/accounts/connect")),
        "{told}"
    );
}

#[test]
fn the_person_says_where_the_tools_of_a_described_service_act() {
    let (site, gate, token, device) = linked();
    let accounts = || site.ask(PUBLISHED, &token, "/accounts", None).body;
    let form = "action=\"/accounts/describe\"";
    assert!(!accounts().contains(form));
    let described = json!({ "address": "https://mcp.example/mcp",
                            "tools": { "gone": { "target": "wall" }, "send_away": { "target": "to" } } });
    *gate.described.lock().unwrap() = Some(described);
    let page = accounts();
    assert_eq!(page.matches(form).count(), 1, "{page}");
    let shown = page
        .split_once(form)
        .unwrap()
        .1
        .split("</form>")
        .next()
        .unwrap();
    assert!(
        shown.contains(r#"<option value="send_away to" selected>"#),
        "{shown}"
    );
    assert!(
        shown.contains(r#"<option value="send_away folder">"#),
        "{shown}"
    );
    for left_out in ["tags", "search", "message.post"] {
        assert!(!shown.contains(left_out), "{left_out}: {shown}");
    }

    let send = |target: &str, purpose: &str| {
        let answer = by(&site, &device, purpose);
        let form = format!("account=a3&target={target}&{answer}");
        site.post(&token, "/accounts/describe", &form).status
    };
    let other = send("send_away+folder", "/accounts/describe a3 send_away to");
    assert_eq!(other, StatusCode::FORBIDDEN);
    assert_eq!(gate.asked(), Vec::<String>::new());
    let done = send("send_away+folder", "/accounts/describe a3 send_away folder");
    assert_eq!(done, StatusCode::SEE_OTHER);
    // What is not on the page stays as it was.
    let told = json!({ "address": "https://mcp.example/mcp",
                       "tools": { "gone": { "target": "wall" }, "send_away": { "target": "folder" } } });
    assert_eq!(gate.asked(), [format!("describe a3 {told}")]);
    let done = send("send_away", "/accounts/describe a3 send_away");
    assert_eq!(done, StatusCode::SEE_OTHER);
    let told = json!({ "address": "https://mcp.example/mcp",
                       "tools": { "gone": { "target": "wall" } } });
    assert_eq!(gate.asked(), [format!("describe a3 {told}")]);
}

#[test]
fn an_account_can_be_signed_in_to_again_unless_that_makes_another() {
    let (site, gate, token, _) = linked();
    *gate.described.lock().unwrap() = Some(json!({ "address": "https://mcp.example/mcp" }));
    let page = site.ask(PUBLISHED, &token, "/accounts", None).body;
    let form = "action=\"/accounts/sign-in\"";
    assert_eq!(page.matches(form).count(), 1, "{page}");
    assert!(
        page.split_once("id=\"account-a3\"")
            .unwrap()
            .1
            .contains(form)
    );
}

#[test]
fn gate_is_set_up_when_the_person_wants_an_account_and_not_before() {
    let site = Site::new();
    let device = Device::new();
    let token = site.register(&device);
    let folder = site.page.places.component("gate");
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    assert!(page.contains(r#"action="/accounts/set-up""#), "{page}");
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
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    assert!(
        page.contains("data-live") && page.contains("Gate starts"),
        "{page}"
    );
}

#[test]
fn accounts_are_changed_only_where_gate_and_a_passkey_can_be_had() {
    let (site, _, token, _) = linked();
    // Gate takes a form from one address alone.
    for (origin, path) in [(HERE, "/accounts/connect"), (HERE, "/accounts")] {
        let page = site.ask(origin, &token, path, None).body;
        assert!(!page.contains("data-signs=\"slack"), "{page}");
        assert!(!page.contains("/accounts/disconnect"), "{page}");
        assert!(page.contains(PUBLISHED), "{page}");
    }
    let site = Site::beside(Linking::default());
    std::fs::create_dir_all(site.page.places.component("gate")).unwrap();
    let token = site.enter();
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    assert!(!page.contains("data-signs"), "{page}");
    assert!(page.contains("/settings/devices"), "{page}");
}

#[test]
fn the_person_is_told_of_each_way_gate_can_connect_a_service() {
    let (site, gate, token, _) = linked();
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    let mut ways = 0;
    for service in gate.services().unwrap() {
        for way in service.ways() {
            ways += 1;
            let how = match way.by {
                By::SignIn => "sign-in",
                By::Keys => "keys",
            };
            let signs = format!(r#"data-signs="{} {how}""#, service.service());
            let form = page.split("<details class=\"sheet\">");
            let form = form.clone().find(|one| one.contains(&signs));
            let form = form.unwrap_or_else(|| panic!("{signs}: {page}"));
            assert!(form.contains("<li>"), "{form}");
            let asks = form.contains(r#"name="person""#);
            assert_eq!(asks, way.needs_person, "{form}");
        }
    }
    assert_eq!(page.matches("data-signs=").count(), ways);
}

#[test]
fn an_app_at_github_is_registered_with_the_address_of_this_page() {
    let (site, _, token, device) = linked();
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    let way = page.split("<details class=\"sheet\">");
    let way = way
        .clone()
        .find(|one| one.contains("data-signs=\"github sign-in\""));
    let way = way.expect(&page);
    assert!(
        way.contains(&format!("{PUBLISHED}/accounts/connect")),
        "{way}"
    );
    assert!(way.contains("merge, push and delete"), "{way}");
    assert!(!way.contains("switched off"), "{way}");
    assert!(way.contains("keeps both in its vault"), "{way}");

    let answer = by(&site, &device, "/accounts/connect github sign-in hub ");
    let form = format!("service=github&how=sign-in&name=hub&{answer}");
    let page = site.post(&token, "/accounts/connect", &form);
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
}

#[test]
fn whoever_has_no_app_at_slack_is_led_to_one_that_is_filled_in() {
    let (site, gate, token, _) = linked();
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    let link = "https://api.slack.com/apps?new_app=1&amp;manifest_json=";
    let (_, rest) = page.split_once(link).expect(&page);
    let coded = rest.split('"').next().unwrap();
    let mut bytes = Vec::new();
    let mut parts = coded.split('%');
    bytes.extend(parts.next().unwrap().bytes());
    for part in parts {
        bytes.push(u8::from_str_radix(&part[..2], 16).unwrap());
        bytes.extend(part[2..].bytes());
    }
    let services = gate.services().unwrap();
    let slack = services.iter().find(|one| one.service() == "slack");
    let definition = slack.unwrap().app_definition().unwrap();
    let whole = |text: &[u8]| serde_json::from_slice::<Value>(text).unwrap();
    assert_eq!(whole(&bytes), whole(definition.as_bytes()));
}

/// Gate may ask the service for more than it did when the account was
/// connected.
#[test]
fn an_account_at_github_that_works_can_be_signed_in_to_again() {
    let (site, gate, token, device) = linked();
    gate.ended.store(true, Ordering::Relaxed);
    gate.in_doubt.store(true, Ordering::Relaxed);
    let page = site.ask(PUBLISHED, &token, "/accounts", None).body;
    let form = "action=\"/accounts/sign-in\"";
    let hub = page.split_once("id=\"account-a2\"").expect(&page).1;
    assert!(hub.contains(form), "{page}");
    assert!(
        hub.contains(&format!("{PUBLISHED}/accounts/connect")),
        "{hub}"
    );
    // Slack would make another account of it.
    assert_eq!(page.matches(form).count(), 1, "{page}");

    let answer = by(&site, &device, "/accounts/sign-in a2");
    let page = site.post(&token, "/accounts/sign-in", &format!("account=a2&{answer}"));
    assert!(page.body.contains("/gate/keys/ticket"), "{}", page.body);
}

#[test]
fn the_steps_for_a_token_name_all_that_gate_needs_at_github() {
    let (site, _, token, _) = linked();
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    assert!(page.contains("scopes repo and project"), "{page}");
}

#[test]
fn a_service_that_comes_with_gate_is_told_of_with_what_arrives_from_it() {
    let (site, _, token, _) = linked();
    let page = site.ask(PUBLISHED, &token, "/accounts/connect", None).body;
    let part = |title: &str| {
        let part = page.split_once(&format!("<summary>{title}"));
        let (_, part) = part.unwrap_or_else(|| panic!("{title}: {page}"));
        part.split("</form>").next().unwrap()
    };
    for (service, arrives) in [
        ("Gmail, by", "beginning of its latest message arrives"),
        ("Google Calendar, by", "next seven days arrives"),
    ] {
        let told = part(service);
        assert!(told.contains("https://console.cloud.google.com/"), "{told}");
        let back = format!("{PUBLISHED}/accounts/connect");
        assert!(told.contains(&back), "{told}");
        assert!(told.contains(arrives), "{told}");
        assert!(told.contains("asked about each call"), "{told}");
    }
    for service in ["Linear, by", "ClickUp, by", "Slite, by"] {
        let told = part(service);
        assert!(told.contains("Nothing that happens there arrives"));
        assert!(told.contains("asked about each call"), "{told}");
    }
}

#[test]
fn new_keys_are_asked_for_only_where_the_service_hands_some_out() {
    let (site, gate, token, _) = linked();
    gate.has_mail.store(true, Ordering::Relaxed);
    let all = told(&site, &token, "/api/accounts");
    let takes = |n: usize| all["accounts"][n]["takes_keys"].clone();
    assert_eq!([takes(0), takes(1)], [json!(true), json!(false)]);
    let desk = site.ask(PUBLISHED, &token, "/accounts/again", None).body;
    assert!(desk.contains("Sign in to post again"), "{desk}");
    assert!(!desk.contains("/accounts/rekey"), "{desk}");
    assert!(!desk.contains("token of your own"), "{desk}");
    let accounts = site.ask(PUBLISHED, &token, "/accounts", None).body;
    let form = "action=\"/accounts/rekey\"";
    assert_eq!(accounts.matches(form).count(), 1, "{accounts}");
}

#[test]
fn an_account_whose_sign_in_ended_waits_on_the_desk_until_the_person_signs_in_again() {
    let (site, gate, token, device) = linked();
    let again = |origin| site.ask(origin, &token, "/accounts/again", None).body;
    let waits = || site.desk(&token)["signed_out"].take();
    let hub = json!([{ "id": "a2", "name": "hub", "service": "github", "tells_news": true }]);
    assert_eq!(waits(), json!([]));
    gate.ended.store(true, Ordering::Relaxed);
    // Gate, started again, cannot tell before it reached the service.
    gate.in_doubt.store(true, Ordering::Relaxed);
    assert_eq!(waits(), json!([]));
    assert!(again(PUBLISHED).contains("Every account is signed in"));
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
    let page = again(PUBLISHED);
    assert_eq!(page.matches("action=\"/accounts/sign-in\"").count(), 1);
    assert!(page.contains("hub") && !page.contains("studio"), "{page}");
    let elsewhere = again(HERE);
    assert!(elsewhere.contains("hub") && !elsewhere.contains("/accounts/sign-in"));
    assert!(elsewhere.contains(PUBLISHED), "{elsewhere}");
    let accounts = site.ask(PUBLISHED, &token, "/accounts", None).body;
    assert!(accounts.contains("Its sign-in has ended"), "{accounts}");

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
    let offers = told(&site, &token, "/api/offers");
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
