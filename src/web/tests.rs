use super::passkey::tests::Device;
use super::*;
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use tokio::sync::mpsc;

struct Site {
    _dir: tempfile::TempDir,
    page: Page,
    _events: mpsc::Receiver<Event>,
}

const HERE: &str = "http://localhost:4173";
const PUBLISHED: &str = "https://desk.example.ts.net";

impl Site {
    fn new() -> Self {
        Self::within(tempfile::tempdir().unwrap())
    }

    fn within(dir: tempfile::TempDir) -> Self {
        let places = Places::at(dir.path()).unwrap();
        let config = format!("models.secretary.kind = \"claude\"\nweb.link = \"{PUBLISHED}\"");
        std::fs::write(places.config(), config).unwrap();
        let (events, received) = mpsc::channel(64);
        let page = Page {
            places,
            events,
            challenges: Mutex::default(),
        };
        Self {
            _dir: dir,
            page,
            _events: received,
        }
    }

    fn ask(&self, origin: &str, token: &str, path: &str, form: Option<&str>) -> Reply {
        let (_, host) = origin.split_once("://").unwrap();
        let mut request = http::Request::builder()
            .uri(path)
            .header(header::HOST, host)
            .header(header::COOKIE, format!("other=1; {COOKIE}={token}"));
        if form.is_some() {
            request = request
                .method(http::Method::POST)
                .header(header::ORIGIN, origin);
        }
        let (parts, ()) = request.body(()).unwrap().into_parts();
        self.page.answer(&parts, form.unwrap_or("").as_bytes())
    }

    fn get(&self, token: &str, path: &str) -> Reply {
        self.ask(HERE, token, path, None)
    }

    fn enter(&self) -> String {
        let code = login(&self.page.places).unwrap();
        let form = format!("code={}", code["code"].as_str().unwrap());
        token(&self.ask(HERE, "", "/login", Some(&form)))
    }

    fn tasks(&self, op: &str, request: Value) -> Value {
        let Value::Object(request) = request else {
            unreachable!()
        };
        let mut tasks = Tasks::open(&self.page.places.tasks()).unwrap();
        tasks.handle(op, request, Moment::current).unwrap()
    }
}

fn token(reply: &Reply) -> String {
    let cookie = reply.cookie.as_ref().expect("let in");
    let token = cookie.strip_prefix("akasha=").unwrap();
    token.split(';').next().unwrap().to_owned()
}

const PAGES: [&str; 8] = [
    "/",
    "/now",
    "/inbox",
    "/tasks",
    "/journal",
    "/settings",
    "/erase",
    "/style.css",
];

#[test]
fn nobody_sees_a_page_without_a_login() {
    let site = Site::new();
    for path in &PAGES[..7] {
        let reply = site.get("", path);
        assert_eq!(reply.to.as_deref(), Some("/login"), "{path}");
    }
    let token = site.enter();
    for path in PAGES {
        assert_eq!(site.get(&token, path).status, StatusCode::OK, "{path}");
    }
    let wrong = site.ask(HERE, "", "/login", Some("code=AAAAA-AAAAA"));
    assert!(wrong.cookie.is_none());
    assert_eq!(site.get(&token, "/nowhere").status, StatusCode::NOT_FOUND);
    assert_eq!(site.get(&token, "/journal/7").status, StatusCode::NOT_FOUND);
}

#[test]
fn a_page_under_a_foreign_name_stays_closed() {
    let site = Site::new();
    let token = site.enter();
    for foreign in [
        "http://evil.example:4173",
        "http://localhost:80",
        "http://localhost",
    ] {
        let reply = site.ask(foreign, &token, "/", None);
        assert_eq!(reply.status, StatusCode::MISDIRECTED_REQUEST, "{foreign}");
    }
    for own in [PUBLISHED, "http://127.0.0.1:4173"] {
        assert_eq!(site.ask(own, &token, "/", None).status, StatusCode::OK);
    }
}

#[test]
fn a_change_needs_a_proof_from_the_page_itself() {
    let site = Site::new();
    let token = site.enter();
    let add = json!({ "title": "Order paper", "why": "None is left", "next": "Order" });
    site.tasks("add", add);
    let ours = proof(&token);
    let form = format!("proof={ours}&task=1%401&do=drop");
    let state = || site.tasks("show", json!({ "task": "1" }))["task"]["state"].clone();

    for wrong in ["task=1%401&do=drop", "proof=x&task=1%401&do=drop"] {
        let reply = site.ask(HERE, &token, "/tasks", Some(wrong));
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }
    let mut request = http::Request::post("/tasks").header(header::HOST, "localhost:4173");
    request = request
        .header(header::COOKIE, format!("{COOKIE}={token}"))
        .header(header::ORIGIN, "https://evil.example");
    let (parts, ()) = request.body(()).unwrap().into_parts();
    let reply = site.page.answer(&parts, form.as_bytes());
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(state(), "due");

    let reply = site.ask(HERE, &token, "/tasks", Some(&form));
    assert_eq!(reply.to.as_deref(), Some("/tasks"));
    assert_eq!(state(), "dropped");
}

#[test]
fn an_answer_reaches_the_task_and_its_words_stay_text() {
    let site = Site::new();
    let token = site.enter();
    let add = json!({ "title": "<script>x</script>", "why": "y", "next": "z" });
    site.tasks("add", add);
    site.tasks(
        "ask",
        json!({ "task": "1@1", "question": "Blue or <b>red</b>?" }),
    );
    let desk = site.get(&token, "/").body;
    assert!(
        desk.contains("&lt;script&gt;x") && desk.contains("&lt;b&gt;red"),
        "{desk}"
    );
    assert!(!desk.contains("<script>x") && !desk.contains("<b>red"));

    let form = format!(
        "proof={}&task=1%402&do=answer&answer=Blue&back=%2F",
        proof(&token)
    );
    let reply = site.ask(HERE, &token, "/tasks", Some(&form));
    assert_eq!(reply.to.as_deref(), Some("/"));
    let task = site.tasks("show", json!({ "task": "1" }));
    assert_eq!(task["task"]["answer"], "Blue");
    assert!(site.get(&token, "/").body.contains("Nothing waits"));
}

#[test]
fn a_report_stays_on_the_desk_until_the_person_read_it() {
    let site = Site::new();
    let token = site.enter();
    for title in ["Count the <b>paper</b>", "Dust the shelves"] {
        let add = json!({ "title": title, "why": "y", "next": "z" });
        site.tasks("add", add);
    }
    let report = "Two boxes are left.\n<b>Order</b> on Friday.";
    site.tasks("done", json!({ "task": "1@1", "report": report }));
    site.tasks("done", json!({ "task": "2@1", "note": "As always" }));
    let page = |path: &str| site.get(&token, path).body;
    let shown = "Two boxes are left.\n&lt;b&gt;Order&lt;/b&gt; on Friday.";
    for _ in 0..2 {
        let desk = page("/");
        assert!(
            desk.contains(shown) && desk.contains("&lt;b&gt;paper"),
            "{desk}"
        );
        assert!(!desk.contains("Nothing waits") && !desk.contains("Dust the shelves"));
    }

    let task = site.tasks("show", json!({ "task": "1" }))["task"].clone();
    let id = task["unread"][0]["id"].as_str().unwrap().to_owned();
    let form = format!("proof={}&do=read&report={id}", proof(&token));
    // Another browser may still show one that was read here.
    for _ in 0..2 {
        let reply = site.ask(HERE, &token, "/tasks", Some(&form));
        assert_eq!(reply.to.as_deref(), Some("/"));
    }
    let desk = page("/");
    assert!(desk.contains("Nothing waits") && !desk.contains("Two boxes"));
    assert!(page("/tasks/1").contains(shown), "it can be read again");
}

#[test]
fn the_last_report_can_be_read_again_after_a_long_history() {
    let site = Site::new();
    let token = site.enter();
    let add = json!({ "title": "Count", "brief": true, "at": "now", "every": "day" });
    site.tasks("add", add);
    let done = json!({ "task": "1@1", "report": "Two crates." });
    let task = site.tasks("done", done)["task"].clone();
    site.tasks("read", json!({ "report": task["unread"][0]["id"] }));
    for version in 2..=202 {
        let edit = json!({ "task": format!("1@{version}"), "note": "Looked" });
        site.tasks("edit", edit);
    }
    let page = site.get(&token, "/tasks/1").body;
    assert!(page.contains("Two crates."));
    assert_eq!(page.matches("Looked").count(), 200);
}

#[test]
fn no_report_is_left_out_however_many_there_are() {
    let site = Site::new();
    let token = site.enter();
    for n in 1..=101 {
        site.tasks("add", json!({ "title": "Count", "brief": true }));
        let done = json!({ "task": format!("{n}@1"), "report": format!("Shelf {n}.") });
        site.tasks("done", done);
    }
    let desk = site.get(&token, "/").body;
    for n in 1..=101 {
        assert!(desk.contains(&format!("Shelf {n}.")), "{n}");
    }
}

#[test]
fn the_person_decides_on_the_desk_what_the_crew_may_do() {
    use crate::crew::{Choice, Crew, Question, Stage};
    let site = Site::new();
    let token = site.enter();
    let add = json!({ "title": "Torn pages", "why": "y", "next": "z" });
    site.tasks("add", add);
    let crew = Crew::open(&site.page.places).unwrap();
    let orders = [
        json!({ "task": 1, "text": "Print <b>all</b>", "about": "Alles <i>drucken</i>" }),
        json!({ "task": 1, "text": "Burn all" }),
    ]
    .map(|wish| serde_json::from_value(json!({ "add": wish })).unwrap());
    let now = Timestamp::now();
    crew.take(3, true, &orders, now).unwrap();
    let post = |rest: &str| {
        let form = format!("proof={}&{rest}", proof(&token));
        site.ask(HERE, &token, "/crew", Some(&form)).status
    };
    let desk = || site.get(&token, "/").body;
    // What the secretary handed out is the secretary's to decide.
    assert!(desk().contains("Nothing waits") && !desk().contains("Burn all"));
    assert_eq!(post("do=drop&errand=2"), StatusCode::SEE_OTHER);
    assert_eq!(post("do=drop&errand=2"), StatusCode::NOT_FOUND);
    let state = |id| crew.errand(id).unwrap().unwrap().state;
    assert_eq!((state(1), state(2)), (Stage::Waiting, Stage::Dropped));

    let records = crate::records::Records::open(&site.page.places).unwrap();
    let job = crate::records::Job::Errand { errand: 1, task: 1 };
    let run = records.create(&job, now).unwrap();
    crew.begin(1, run, now).unwrap();
    let question = Question {
        what: "git push".into(),
        detail: "to the studio".into(),
        options: vec![Choice {
            id: "allow".into(),
            name: "Allow".into(),
            allows: true,
        }],
    };
    let id = crew.ask(1, &question, now).unwrap();
    assert!(desk().contains("git push") && desk().contains(">Allow<"));
    assert_eq!(
        post(&format!("do=answer&question={id}&choice=other")),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(&format!("do=answer&question={id}&choice=allow")),
        StatusCode::SEE_OTHER
    );
    assert_eq!(crew.answer_to(id).unwrap().as_deref(), Some("allow"));

    let page = site.get(&token, &format!("/journal/{run}")).body;
    assert!(page.contains("Stop it"));
    assert!(site.get(&token, "/tasks/1").body.contains("Errand 2"));
    assert_eq!(
        post(&format!("do=stop&errand=1&run={run}")),
        StatusCode::SEE_OTHER
    );
    assert!(crew.is_stopped(1).unwrap());
}

fn signed(site: &Site, device: &Device, act: Act, origin: &str) -> String {
    let challenge: Value =
        serde_json::from_str(&site.ask(origin, "", "/passkey/challenge", Some("")).body).unwrap();
    let challenge = challenge["challenge"].as_str().unwrap().to_owned();
    let (answer, signature) = device.answer(
        &Expected {
            act,
            challenge: &unhex(&challenge).unwrap(),
            origin,
            host: "desk.example.ts.net",
        },
        5,
    );
    format!(
        "challenge={challenge}&id=ab&client_data={}&authenticator_data={}&signature={}&key={}",
        hex(&answer.client_data),
        hex(&answer.authenticator_data),
        hex(&signature),
        hex(&device.key()),
    )
}

#[test]
fn a_registered_device_opens_the_page_once_for_each_challenge() {
    let site = Site::new();
    let device = Device::new();
    let get = || signed(&site, &device, Act::Get, PUBLISHED);
    let login = |form: &str| site.ask(PUBLISHED, "", "/passkey/login", Some(form));
    assert_eq!(
        login(&get()).status,
        StatusCode::FORBIDDEN,
        "not registered"
    );

    let token = site.enter();
    let create = signed(&site, &device, Act::Create, PUBLISHED);
    let register = |token: &str| {
        let form = format!("{create}&proof={}", proof(token));
        site.ask(PUBLISHED, token, "/passkey/register", Some(&form))
    };
    assert_eq!(register("").to.as_deref(), Some("/login"));
    assert_eq!(register(&token).to.as_deref(), Some("/settings"));
    assert_eq!(register(&token).status, StatusCode::FORBIDDEN, "used");

    // The device of the test counts no further, as a copied one would not.
    let doors = Doors::open(&site.page.places).unwrap();
    let back = || {
        let key = doors.passkeys().unwrap().pop().unwrap();
        doors.keep_passkey(&Passkey { counter: 1, ..key }).unwrap();
    };
    back();
    let form = get();
    let reply = login(&form);
    let cookie = reply.cookie.as_ref().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("Secure"));
    let inside = site.ask(PUBLISHED, &self::token(&reply), "/", None);
    assert_eq!(inside.status, StatusCode::OK);
    assert_eq!(
        login(&get()).status,
        StatusCode::FORBIDDEN,
        "the counter stands"
    );
    back();
    assert_eq!(login(&form).status, StatusCode::FORBIDDEN, "replayed");
    let elsewhere = signed(&site, &device, Act::Get, HERE);
    assert_eq!(login(&elsewhere).status, StatusCode::FORBIDDEN);
}

#[test]
fn logging_out_everywhere_closes_every_browser() {
    let site = Site::new();
    let (here, phone) = (site.enter(), site.enter());
    let form = format!("proof={}&do=all", proof(&here));
    site.ask(HERE, &here, "/leave", Some(&form));
    for token in [here, phone] {
        assert_eq!(site.get(&token, "/").to.as_deref(), Some("/login"));
    }
}

/// A page beside a Gate that answers each operation as told, and what that
/// Gate was asked about accounts.
fn beside_gate(answers: fn(&str) -> Value) -> (Site, Arc<Mutex<Vec<Value>>>) {
    // The path of a socket has to be short.
    let site = Site::within(tempfile::tempdir_in("/tmp").unwrap());
    let entrances = site.page.places.component("gate").join("local/entrances");
    std::fs::create_dir_all(&entrances).unwrap();
    let listener = UnixListener::bind(entrances.join("akasha.sock")).unwrap();
    let asked: Arc<Mutex<Vec<Value>>> = Arc::default();
    let heard = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            let request: Value = serde_json::from_str(&line).unwrap();
            let op = request["op"].as_str().unwrap().to_owned();
            if op.starts_with("set-up") || op == "disconnect" {
                heard.lock().unwrap().push(request);
            }
            writeln!(&stream, "{}", answers(&op)).unwrap();
        }
    });
    (site, asked)
}

fn no_account(op: &str) -> Value {
    match op {
        "accounts" => json!({ "accounts": [] }),
        "set-up" => json!({ "link": "https://slack.com/oauth/v2/authorize?client_id=1&state=s1" }),
        _ => json!({}),
    }
}

#[test]
fn the_person_is_told_whose_name_an_action_goes_out_in_and_whom_it_reaches() {
    let (site, _) = beside_gate(|op| match op {
        "pending" => json!({ "waiting": [{
            "ref": "9@1", "action": "task.comment", "account": "work-tasks",
            "summary": "Comment on a task", "as": "person",
            "target": { "id": "task:9", "name": "Order paper" },
            "notifies": ["Mika", "everyone who has the <public> link"],
            "shows": "It is ordered.", "created": "2026-12-21T09:00:00Z",
        }], "revision": 1 }),
        _ => json!({}),
    });
    let desk = site.get(&site.enter(), "/").body;
    for part in [
        "Comment on a task",
        "It goes out in your name",
        "It also reaches Mika, everyone who has the &lt;public&gt; link",
    ] {
        assert!(desk.contains(part), "{part}: {desk}");
    }
}

#[test]
fn an_action_in_the_secretarys_name_is_not_said_to_be_in_the_persons() {
    let (site, _) = beside_gate(|op| {
        let action = |reference: &str, named: Value| {
            json!({
                "ref": reference, "action": "message.post", "account": "studio", "as": named,
                "target": { "id": "C1", "name": "#proofs" }, "notifies": [],
                "shows": "It is here.", "created": "2026-12-21T09:00:00Z",
            })
        };
        let waiting = [action("9@1", json!("app")), action("10@1", Value::Null)];
        match op {
            "pending" => json!({ "waiting": waiting, "revision": 1 }),
            _ => json!({}),
        }
    });
    let desk = site.get(&site.enter(), "/").body;
    assert_eq!(desk.matches("It is here.").count(), 2, "{desk}");
    assert!(!desk.contains("in your name") && !desk.contains("It also reaches"));
}

fn paste(site: &Site, origin: &str, token: &str) -> Reply {
    let form = format!("proof={}&setup=xoxe.xoxp-1", proof(token));
    site.ask(origin, token, "/connect/slack", Some(&form))
}

#[test]
fn slack_is_connected_with_one_token_and_the_consent_given_at_slack() {
    let (site, asked) = beside_gate(no_account);
    let token = site.enter();
    let settings = site.get(&token, "/settings").body;
    assert!(settings.contains(r#"action="/connect/slack""#));

    let page = paste(&site, HERE, &token).body;
    let link = "https://slack.com/oauth/v2/authorize?client_id=1&amp;state=s1";
    assert!(page.contains(&format!(r#"href="{link}""#)), "{page}");
    assert!(!page.contains("xoxp-1"));

    let back = site.get(&token, "/connect/slack?code=c%2E1&state=s1");
    assert_eq!(back.to.as_deref(), Some("/settings#slack"));
    let expected = [
        json!({
            "op": "set-up", "account": "slack", "kind": "slack",
            "back": "http://localhost:4173/connect/slack",
            "keys": { "setup": "xoxe.xoxp-1" },
        }),
        json!({ "op": "set-up-done", "state": "s1", "code": "c.1" }),
    ];
    assert_eq!(*asked.lock().unwrap(), expected);
}

#[test]
fn slack_leads_back_to_the_address_the_page_was_opened_under() {
    let (site, asked) = beside_gate(no_account);
    let token = site.enter();
    paste(&site, PUBLISHED, &token);
    let back = asked.lock().unwrap()[0]["back"].clone();
    assert_eq!(back, format!("{PUBLISHED}/connect/slack"));

    // The login of this address does not hold for `localhost`, the only
    // address without HTTPS that Slack leads back to.
    let settings = site
        .ask("http://127.0.0.1:4173", &token, "/settings", None)
        .body;
    assert!(!settings.contains(r#"action="/connect/slack""#));
    assert!(settings.contains(r#"href="http://localhost:4173/settings#slack""#));
}

#[test]
fn nobody_connects_slack_without_a_login() {
    let (site, asked) = beside_gate(no_account);
    let back = site.get("", "/connect/slack?code=c1&state=s1");
    assert_eq!(back.to.as_deref(), Some("/login"));
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn a_consent_that_was_refused_ends_the_attempt() {
    let (site, asked) = beside_gate(no_account);
    let token = site.enter();
    let back = site.get(&token, "/connect/slack?error=access_denied&state=s1");
    let to = back.to.unwrap();
    assert!(site.get(&token, &to).body.contains("not allowed in Slack"));
    let expected = json!({ "op": "set-up-done", "state": "s1", "refused": "access_denied" });
    assert_eq!(*asked.lock().unwrap(), [expected]);
}

#[test]
fn why_slack_was_not_connected_is_told_beside_the_form() {
    let (site, _) = beside_gate(|op| match op {
        "accounts" => json!({ "accounts": [] }),
        "set-up" => json!({ "error": { "code": "service_refused", "message": "x" } }),
        _ => json!({ "error": { "code": "unknown_setup", "message": "x" } }),
    });
    let token = site.enter();
    let shown = |reply: Reply| site.get(&token, &reply.to.unwrap()).body;
    let refused = shown(paste(&site, HERE, &token));
    assert!(refused.contains("did not accept the token"));
    assert!(refused.contains(r#"action="/connect/slack""#));
    let over = shown(site.get(&token, "/connect/slack?code=c1&state=old"));
    assert!(over.contains("This attempt is over"));
    let foreign = site.get(&token, "/settings?slack=Call+me").body;
    assert!(!foreign.contains("Call me"));
}

fn studio(op: &str) -> Value {
    match op {
        "accounts" => json!({ "accounts": [{
            "name": "studio", "kind": "slack", "listening": true,
            "signed_in": {
                "workspace": "Paper Studio", "app": "akasha",
                "person": { "id": "U1", "name": "haru" },
            },
        }] }),
        op => no_account(op),
    }
}

#[test]
fn a_connected_slack_is_shown_with_whom_it_is_signed_in_as() {
    let (site, _) = beside_gate(studio);
    let token = site.enter();
    let settings = site.get(&token, "/settings").body;
    assert!(settings.contains("Connected to Paper Studio as akasha, for haru."));
}

#[test]
fn a_connected_slack_is_connected_again_in_place_of_itself() {
    let (site, asked) = beside_gate(studio);
    let token = site.enter();
    let settings = site.get(&token, "/settings").body;
    assert!(settings.contains(r#"action="/connect/slack""#));
    assert!(settings.contains(r#"<input type="hidden" name="account" value="studio">"#));
    assert!(settings.contains("The rules of Gate stay."));

    let form = format!("proof={}&account=studio&setup=xoxe.xoxp-1", proof(&token));
    site.ask(HERE, &token, "/connect/slack", Some(&form));
    let expected = json!({
        "op": "set-up", "account": "studio", "kind": "slack", "replace": true,
        "back": "http://localhost:4173/connect/slack",
        "keys": { "setup": "xoxe.xoxp-1" },
    });
    assert_eq!(*asked.lock().unwrap(), [expected]);
}

#[test]
fn why_slack_was_not_connected_again_is_told_beside_what_stays() {
    let (site, _) = beside_gate(studio);
    let token = site.enter();
    let settings = site.get(&token, "/settings?slack=refused").body;
    assert!(settings.contains("not allowed in Slack"));
    assert!(settings.contains("Connected to Paper Studio"));
}

#[test]
fn slack_is_disconnected_on_the_page() {
    let (site, asked) = beside_gate(studio);
    let token = site.enter();
    let settings = site.get(&token, "/settings").body;
    assert!(settings.contains(r#"action="/disconnect/slack""#));

    let form = format!("proof={}&account=studio", proof(&token));
    let done = site.ask(HERE, &token, "/disconnect/slack", Some(&form));
    assert_eq!(done.to.as_deref(), Some("/settings#slack"));
    let expected = json!({ "op": "disconnect", "account": "studio" });
    assert_eq!(*asked.lock().unwrap(), [expected]);
}

#[test]
fn slack_is_not_disconnected_by_another_site_or_without_a_login() {
    let (site, asked) = beside_gate(studio);
    let token = site.enter();
    site.ask(HERE, &token, "/disconnect/slack", Some("account=studio"));
    let form = format!("proof={}&account=studio", proof(&token));
    site.ask(HERE, "", "/disconnect/slack", Some(&form));
    site.get(&token, "/disconnect/slack?account=studio");
    assert!(asked.lock().unwrap().is_empty());
}

#[test]
fn a_gate_that_does_not_let_the_page_disconnect_is_told_of() {
    let (site, _) = beside_gate(|op| match op {
        "disconnect" => json!({ "error": { "code": "not_allowed", "message": "x" } }),
        op => studio(op),
    });
    let token = site.enter();
    let form = format!("proof={}&account=studio", proof(&token));
    let done = site.ask(HERE, &token, "/disconnect/slack", Some(&form));
    let settings = site.get(&token, &done.to.unwrap()).body;
    assert!(settings.contains("update akasha-gate"), "{settings}");
}

#[test]
fn a_gate_that_does_not_say_who_is_signed_in_leaves_no_gaps() {
    let (site, _) = beside_gate(|op| match op {
        "accounts" => {
            json!({ "accounts": [{ "name": "studio", "kind": "slack", "listening": true }] })
        }
        _ => json!({}),
    });
    let token = site.enter();
    let settings = site.get(&token, "/settings").body;
    assert!(settings.contains(">Connected.<"), "{settings}");
}
