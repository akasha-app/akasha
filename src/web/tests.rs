use super::passkey::tests::Device;
use super::*;
use crate::consent::tests::{Studio, issue, post};
use crate::consent::{Action, Answer as Told, Caller, Directory, Facts, State, Verdict};
use crate::crew::{Order, Wish};
use crate::journal::{Journal, Kind};
use crate::outside::Connecting;
use crate::process::Process;
use crate::records::{Job, Records};
use crate::tasks::{Item, Place, Stage};
use akasha_gate::{
    Account, AccountId, AccountRef, Ai, AiId, Author, Call, CallView, Claimed, Confirmed,
    Connector, Entry, Grant, GrantAnswer, KeyForm, Known, LedgerFilter, Provenance, Redirect, Said,
    SignInAnswer, Tool, ToolRef,
};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::mpsc;

mod ais;
#[cfg(feature = "new-pages")]
mod archive;
mod connecting;
mod reports;

struct Site {
    _dir: tempfile::TempDir,
    page: Page,
    _events: mpsc::Receiver<Event>,
}

/// What a Gate answers about other AIs that does not know any.
macro_rules! lets_nobody_in {
    () => {
        fn place(&self) -> Option<Place> {
            None
        }

        fn titles(&self) -> HashMap<i64, String> {
            HashMap::new()
        }

        fn tools(&self, _: &AccountId) -> Result<Vec<Tool>> {
            Err(outside::not_running())
        }

        fn describe(&self, _: &AccountId, _: Value, _: Confirmed) -> Result<()> {
            Err(outside::not_running())
        }

        fn grant_asked(&self, _: &str) -> Result<Grant> {
            Err(outside::not_running())
        }

        fn grant(&self, _: &str, _: Confirmed, _: GrantAnswer) -> Result<Redirect> {
            Err(outside::not_running())
        }

        fn ais(&self) -> Result<Vec<Ai>> {
            Err(outside::not_running())
        }

        fn change_ai(&self, _: &AiId, _: Confirmed, _: Vec<ToolRef>) -> Result<()> {
            Err(outside::not_running())
        }

        fn end_ai(&self, _: &AiId) -> Result<bool> {
            Err(outside::not_running())
        }
    };
}

/// A Gate that does not run.
struct Away;

impl Beyond for Away {
    fn paths(&self) -> Option<Router> {
        None
    }

    fn directory(&self) -> Option<Arc<dyn Directory>> {
        None
    }

    fn look_again(&self) {}

    fn services(&self) -> Result<Vec<Connector>> {
        Err(outside::not_running())
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        Err(outside::not_running())
    }

    fn calls(&self, _: usize) -> Result<Vec<CallView>> {
        Err(outside::not_running())
    }

    fn ledger(&self, _: LedgerFilter) -> Result<(Vec<Entry>, bool)> {
        Err(outside::not_running())
    }

    fn connect(&self, _: Connecting, _: &str, _: Confirmed) -> Result<KeyForm> {
        Err(outside::not_running())
    }

    fn finish_sign_in(&self, _: &str, _: SignInAnswer) -> Result<Option<AccountId>> {
        Err(outside::not_running())
    }

    fn disconnect(&self, _: &AccountId, _: Confirmed) -> Result<bool> {
        Err(outside::not_running())
    }
    lets_nobody_in!();
}

/// A Gate that knows the studio, and counts how often its hook looks again.
#[derive(Clone, Default)]
struct Near(Arc<AtomicUsize>, Arc<AtomicUsize>, Vec<CallView>);

/// The studio, which counts how often it is asked for a name.
struct Asked(Studio, Arc<AtomicUsize>);

impl Directory for Asked {
    fn accounts(&self) -> Vec<crate::consent::Account> {
        self.0.accounts()
    }

    fn has_tool(&self, connection: &str, tool: &str) -> Option<bool> {
        self.0.has_tool(connection, tool)
    }

    fn find(&self, connection: &str, name: &str) -> Result<Option<String>> {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.find(connection, name)
    }

    fn reading(&self, connection: &str) -> Option<String> {
        self.0.reading(connection)
    }

    fn ais(&self) -> Vec<String> {
        self.0.ais()
    }

    fn endings(&self, task: i64) -> Option<usize> {
        self.0.endings(task)
    }
}

impl Beyond for Near {
    fn paths(&self) -> Option<Router> {
        None
    }

    fn directory(&self) -> Option<Arc<dyn Directory>> {
        Some(Arc::new(Asked(Studio::default(), self.1.clone())))
    }

    fn look_again(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    fn services(&self) -> Result<Vec<Connector>> {
        Ok(Vec::new())
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        Ok(Vec::new())
    }

    fn calls(&self, _: usize) -> Result<Vec<CallView>> {
        Ok(self.2.clone())
    }

    fn ledger(&self, filter: LedgerFilter) -> Result<(Vec<Entry>, bool)> {
        let entry = |n| Entry {
            n,
            at: Timestamp::UNIX_EPOCH,
            event: "called".into(),
            call: Some("12".into()),
            detail: json!({ "why": "<b>" }),
        };
        let first = filter.before.unwrap_or(9) - 2;
        Ok((vec![entry(first), entry(first + 1)], first > 1))
    }

    fn connect(&self, _: Connecting, _: &str, _: Confirmed) -> Result<KeyForm> {
        Err(outside::not_running())
    }

    fn finish_sign_in(&self, _: &str, _: SignInAnswer) -> Result<Option<AccountId>> {
        Err(outside::not_running())
    }

    fn disconnect(&self, _: &AccountId, _: Confirmed) -> Result<bool> {
        Err(outside::not_running())
    }
    lets_nobody_in!();
}

const HERE: &str = "http://localhost:4173";
const PUBLISHED: &str = "https://desk.example.ts.net";

impl Site {
    fn new() -> Self {
        Self::beside(Away)
    }

    fn beside(outside: impl Beyond + 'static) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let config = format!("models.secretary.kind = \"claude\"\nweb.link = \"{PUBLISHED}\"");
        std::fs::write(places.config(), config).unwrap();
        let (events, received) = mpsc::channel(64);
        let page = Page {
            places,
            events,
            outside: Box::new(outside),
            challenges: Mutex::default(),
            checked: Mutex::default(),
            archive: "no such program".into(),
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

    fn now(&self, token: &str) -> Value {
        self.told(token, "now")
    }

    /// What a page that is drawn in the browser reads.
    /// What waits for the person, as the page under its public address reads it.
    fn desk(&self, token: &str) -> Value {
        let reply = self.ask(PUBLISHED, token, "/api/desk", None);
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        serde_json::from_str(&reply.body).unwrap()
    }

    fn told(&self, token: &str, page: &str) -> Value {
        let told = self.get(token, &format!("/api/{page}"));
        assert_eq!(told.status, StatusCode::OK, "{}", told.body);
        serde_json::from_str(&told.body).unwrap()
    }

    fn enter(&self) -> String {
        let code = login(&self.page.places).unwrap();
        let form = format!("code={}", code["code"].as_str().unwrap());
        token(&self.ask(HERE, "", "/login", Some(&form)))
    }

    fn sets(&self, line: &str) {
        let config = self.page.places.config();
        let text = std::fs::read_to_string(&config).unwrap();
        std::fs::write(config, format!("{text}\n{line}\n")).unwrap();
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

const PAGES: [&str; 11] = [
    "/",
    "/now",
    "/inbox",
    "/tasks",
    "/journal",
    "/settings",
    "/settings/erase",
    "/rules",
    "/accounts",
    "/ais",
    "/app.css",
];

#[test]
fn nobody_sees_a_page_without_a_login() {
    let site = Site::new();
    for path in PAGES.iter().filter(|path| !path.ends_with(".css")) {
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
    for gone in ["tasks/7", "inbox/7", "journal/7", "journal/x", "now/7"] {
        let reply = site.get(&token, &format!("/api/{gone}"));
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{gone}");
    }
}

#[test]
fn what_a_page_reads_is_told_to_nobody_without_a_login() {
    let site = Site::new();
    let refused = site.get("", "/api/now");
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    assert!(refused.to.is_none() && !refused.body.contains("serving"));
    let token = site.enter();
    let unknown = site.get(&token, "/api/nowhere");
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.kind, "application/json");
}

#[test]
fn a_page_drawn_in_the_browser_knows_the_language_and_what_served_it() {
    let site = Site::new();
    let token = site.enter();
    let index = site.get(&token, "/now").body;
    assert!(index.contains("<html>"), "{index}");
    let told = site.now(&token);
    let version = told["page"].as_str().unwrap();
    assert!(index.contains(&format!(r#"name="akasha-page" content="{version}""#)));
    for file in ["/app.js", "/app.css"] {
        assert!(index.contains(&format!(r#""{file}""#)), "{index}");
        assert_eq!(site.get("", file).status, StatusCode::OK);
    }
    let config = site.page.places.config();
    let rest = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, format!("language = \"ja\"\n{rest}")).unwrap();
    let index = site.get(&token, "/now").body;
    assert!(index.contains(r#"<html lang="ja">"#), "{index}");
}

fn policy(reply: Reply) -> String {
    let response = reply.into_response();
    let policy = &response.headers()[header::CONTENT_SECURITY_POLICY];
    policy.to_str().unwrap().into()
}

#[cfg(feature = "new-pages")]
#[test]
fn the_frame_of_a_text_shares_nothing_and_reaches_nothing() {
    let site = Site::new();
    let token = site.enter();
    for (frame, scripts) in [
        ("/frame/reader", "script-src 'self'"),
        ("/frame/chat", "script-src 'self' 'wasm-unsafe-eval'"),
    ] {
        let frame = site.get("", frame);
        assert_eq!(frame.status, StatusCode::OK);
        assert_eq!(frame.kind, "text/html; charset=utf-8");
        let policy = policy(frame);
        let said: Vec<&str> = policy.split("; ").collect();
        for needed in [
            // Without `allow-same-origin` it has no origin of its own.
            "sandbox allow-scripts",
            "default-src 'none'",
            scripts,
            "connect-src 'none'",
            "form-action 'none'",
            "base-uri 'none'",
            "frame-ancestors 'self'",
        ] {
            assert!(said.contains(&needed), "{needed}: {policy}");
        }
    }
    for file in [
        "/frame/arto.js",
        "/frame/chat.css",
        "/frame/chat.js",
        "/frame/hljs-common.js",
        "/frame/math.js",
        "/frame/mermaid.js",
        "/frame/reader.js",
        "/frame/reader.css",
    ] {
        let file_of = site.get("", file);
        assert_eq!(file_of.status, StatusCode::OK, "{file}");
        // The page is set in the letters that the computer has.
        assert!(!file_of.body.contains("data:font"), "{file}");
    }
    // A page holds no frame but those, and is never held itself.
    let page = policy(site.get(&token, "/now"));
    assert!(page.contains("; frame-src 'self'"), "{page}");
    assert!(page.contains("frame-ancestors 'none'"), "{page}");
}

#[test]
fn a_page_that_only_the_new_ones_have_is_none_of_the_others() {
    let site = Site::new();
    let token = site.enter();
    let expected = match cfg!(feature = "new-pages") {
        true => StatusCode::OK,
        false => StatusCode::NOT_FOUND,
    };
    for page in [
        "/day/2027-01-02",
        "/report/1",
        "/diary",
        "/diary/2027-01-02",
        "/archive",
        "/archive/0a1b",
        "/api/archive",
    ] {
        assert_eq!(site.get(&token, page).status, expected, "{page}");
    }
}

#[test]
fn a_browser_keeps_the_files_of_a_page_and_nothing_of_the_person() {
    let site = Site::new();
    let token = site.enter();
    let ask = |path: &str, tag: &str| {
        let request = http::Request::builder()
            .uri(path)
            .header(header::HOST, "localhost:4173")
            .header(header::COOKIE, format!("{COOKIE}={token}"))
            .header(header::IF_NONE_MATCH, tag);
        let (parts, ()) = request.body(()).unwrap().into_parts();
        site.page.answer(&parts, b"").into_response()
    };
    let first = ask("/app.js", "\"another\"");
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(first.headers()[header::CACHE_CONTROL], "no-cache");
    let tag = first.headers()[header::ETAG].to_str().unwrap();
    assert_eq!(ask("/app.js", tag).status(), StatusCode::NOT_MODIFIED);
    for page in ["/now", "/api/now"] {
        let told = ask(page, tag);
        assert_eq!(told.status(), StatusCode::OK, "{page}");
        assert_eq!(told.headers()[header::CACHE_CONTROL], "no-store", "{page}");
        assert!(!told.headers().contains_key(header::ETAG), "{page}");
    }
}

#[cfg(not(feature = "new-pages"))]
#[test]
fn a_page_holds_no_frame() {
    let site = Site::new();
    let token = site.enter();
    for file in ["/frame/reader", "/frame/reader.js"] {
        assert_eq!(site.get(&token, file).status, StatusCode::NOT_FOUND);
    }
    let page = policy(site.get(&token, "/now"));
    assert!(!page.contains("frame-src"), "{page}");
}

#[test]
fn settings_that_cannot_be_read_still_leave_a_page_that_says_so() {
    let site = Site::new();
    let token = site.enter();
    std::fs::write(site.page.places.config(), "web = nonsense").unwrap();
    let index = site.get(&token, "/now");
    assert_eq!(index.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(
        index.body.contains("config.toml is wrong"),
        "{}",
        index.body
    );
    for file in ["/app.js", "/app.css"] {
        assert_eq!(site.get("", file).status, StatusCode::OK, "{file}");
    }
}

#[test]
fn what_ran_is_told_without_titles_where_the_tasks_cannot_be_opened() {
    let site = Site::new();
    let token = site.enter();
    site.tasks(
        "add",
        json!({ "title": "Sort", "brief": true, "at": "now" }),
    );
    let places = &site.page.places;
    let job = Job::Task {
        task: 1,
        hold: "1.1".into(),
        items: Vec::new(),
    };
    let now = Timestamp::now();
    Records::open(places).unwrap().create(&job, now).unwrap();
    assert_eq!(site.told(&token, "journal")["tasks"]["1"], "Sort");

    std::fs::remove_dir_all(places.tasks()).unwrap();
    std::fs::write(places.tasks(), "no directory").unwrap();
    for page in ["journal", "journal/1"] {
        let told = site.told(&token, page);
        assert_eq!(told["tasks"], json!({}), "{page}");
    }
    assert_eq!(site.told(&token, "journal")["runs"][0]["run"], 1);
}

#[test]
fn what_runs_and_waits_is_told_with_its_names() {
    let site = Site::new();
    let token = site.enter();
    for title in ["Count <b>", "Sort"] {
        site.tasks("add", json!({ "title": title, "brief": true, "at": "now" }));
    }
    let places = &site.page.places;
    let now = Timestamp::now();
    let crew = Crew::open(places).unwrap();
    let wish = |about: Option<&str>| {
        Order::Add(Wish {
            task: 2,
            folder: "~".into(),
            text: "Look at the shelves".into(),
            about: about.map(Into::into),
            continues: None,
        })
    };
    crew.take(1, false, &[wish(None)], now).unwrap();
    let report = json!({
        "process": Process::current().unwrap(),
        "since": now,
        "problems": { "gate": "starting" },
        "waiting": [{ "errand": 1, "why": "no_crew" }, { "task": 99, "why": "running" }],
    });
    std::fs::write(places.report(), report.to_string()).unwrap();
    let job = Job::Task {
        task: 1,
        hold: "1.1".into(),
        items: Vec::new(),
    };
    Records::open(places).unwrap().create(&job, now).unwrap();

    let told = site.now(&token);
    assert_eq!(
        told["tasks"],
        json!({ "1": "Count <b>", "2": "Sort" }),
        "a task that is gone has no title"
    );
    let errands = json!({ "1": { "task": 2, "about": "Look at the shelves" } });
    assert_eq!(told["errands"], errands);
    assert_eq!(told["unable"], json!([]));
    assert_eq!(told["problems"][0]["what"], "gate");
    assert_eq!(told["problems"][0]["code"], "starting");
    let words = told["problems"][0]["words"].as_str().unwrap();
    assert!(words.starts_with("Gate is starting"), "{words}");

    let records = Records::open(places).unwrap();
    let failed = records.note_failure("secretary", "unpaid", now, now);
    failed.unwrap();
    let told = site.now(&token);
    assert_eq!(told["unable"][0]["code"], "unpaid");
    let problems = told["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "it is not told twice");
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
fn a_page_drawn_in_the_browser_is_answered_in_json() {
    let site = Site::new();
    let token = site.enter();
    site.tasks("add", json!({ "title": "Order paper", "brief": true }));
    let index = site.get(&token, "/tasks/1").body;
    let carried = format!(r#"name="akasha-proof" content="{}""#, proof(&token));
    assert!(index.contains(&carried), "{index}");
    let ask = |form: String| {
        let request = http::Request::post("/tasks")
            .header(header::HOST, "localhost:4173")
            .header(header::ORIGIN, HERE)
            .header(header::ACCEPT, "application/json")
            .header(header::COOKIE, format!("{COOKIE}={token}"));
        let (parts, ()) = request.body(()).unwrap().into_parts();
        let reply = site.page.answer(&parts, form.as_bytes());
        assert!(reply.to.is_none(), "`fetch` would follow it");
        let told: Value = serde_json::from_str(&reply.body).unwrap();
        (reply.status, told)
    };
    let (status, told) = ask("task=1%401&do=drop".into());
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(told["error"], "Not from this page");
    let form = |task: &str| format!("proof={}&task={task}&do=drop", proof(&token));
    let (status, told) = ask(form("1%401"));
    assert_eq!((status, told), (StatusCode::OK, json!({ "go": "/tasks" })));
    let (status, told) = ask(form("1%401"));
    assert!(!status.is_success() && told["error"].is_string(), "{told}");
}

#[test]
fn a_list_begins_with_the_latest_and_tells_whether_there_is_more() {
    let site = Site::new();
    let token = site.enter();
    for n in 1..=3 {
        site.tasks(
            "add",
            json!({ "title": format!("Shelf {n}"), "brief": true }),
        );
    }
    site.tasks("drop", json!({ "task": "1@1" }));
    let titles = |page: &str| {
        let told = site.told(&token, page);
        let tasks = told["tasks"].as_array().unwrap();
        let titles = tasks.iter().map(|task| task["title"].clone());
        (titles.collect::<Vec<_>>(), told["more"].clone())
    };
    let all = (vec![json!("Shelf 2"), json!("Shelf 3")], json!(false));
    assert_eq!(titles("tasks"), all);
    assert_eq!(
        titles("tasks?limit=1"),
        (vec![json!("Shelf 2")], json!(true))
    );
    assert_eq!(
        titles("tasks?closed"),
        (vec![json!("Shelf 1")], json!(false))
    );

    let records = Records::open(&site.page.places).unwrap();
    for _ in 0..3 {
        let job = Job::Errand { errand: 1, task: 2 };
        records.create(&job, Timestamp::now()).unwrap();
    }
    let told = site.told(&token, "journal?limit=2");
    assert_eq!(
        (&told["runs"][0]["run"], &told["more"]),
        (&json!(3), &json!(true))
    );
    let told = site.told(&token, "journal?limit=3");
    assert_eq!(
        (&told["runs"][2]["run"], &told["more"]),
        (&json!(1), &json!(false))
    );
}

#[test]
fn what_was_said_in_a_run_is_told_as_it_was_typed_and_drawn() {
    let site = Site::new();
    let token = site.enter();
    let places = &site.page.places;
    let job = Job::Errand { errand: 1, task: 2 };
    let run = Records::open(places).unwrap();
    let run = run.create(&job, Timestamp::now()).unwrap();
    let journal = Journal::open(places).unwrap();
    for text in ["One", "**Two**"] {
        journal
            .add(run, Kind::Message, &json!({ "text": text }))
            .unwrap();
    }
    for kind in [Kind::Prompt, Kind::Thought, Kind::Result] {
        let body = json!({ "text": "**Three**" });
        journal.add(run, kind, &body).unwrap();
    }
    let told = site.told(&token, &format!("journal/{run}"));
    let entries = told["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 5);
    for (entry, is_drawn) in [
        (&entries[2], cfg!(feature = "new-pages")),
        (&entries[3], cfg!(feature = "new-pages")),
        (&entries[4], false),
    ] {
        assert_eq!(entry["html"].is_string(), is_drawn, "{entry}");
    }
    assert_eq!(entries[1]["body"]["text"], "**Two**");
    let html = entries[1]["html"].as_str().unwrap();
    assert!(html.contains("<strong>Two</strong>"), "{html}");
}

#[test]
fn an_answer_reaches_the_task_that_asked() {
    let site = Site::new();
    let token = site.enter();
    let add = json!({ "title": "<script>x</script>", "why": "y", "next": "z" });
    site.tasks("add", add);
    site.tasks(
        "ask",
        json!({ "task": "1@1", "question": "Blue or <b>red</b>?" }),
    );
    let asking = site.desk(&token)["asking"].take();
    assert_eq!(asking[0]["title"], "<script>x</script>");
    assert_eq!(asking[0]["question"], "Blue or <b>red</b>?");
    assert_eq!(asking[0]["ref"], "1@2");

    let form = format!(
        "proof={}&task=1%402&do=answer&answer=Blue&back=%2F",
        proof(&token)
    );
    let reply = site.ask(HERE, &token, "/tasks", Some(&form));
    assert_eq!(reply.to.as_deref(), Some("/"));
    let task = site.tasks("show", json!({ "task": "1" }));
    assert_eq!(task["task"]["answer"], "Blue");
    assert!(none_waits(&site.desk(&token)));
}

#[test]
fn the_person_answers_some_parts_of_a_question_with_one_request() {
    let site = Site::new();
    let token = site.enter();
    site.tasks("add", json!({ "title": "Away", "brief": true }));
    let parts = json!([{ "ask": "Rin" }, { "ask": "Mika" }, { "ask": "Sora" }]);
    let ask = json!({ "task": "1@1", "question": "What now?", "parts": parts });
    site.tasks("ask", ask);
    let post = |fields: &str| {
        let form = format!("proof={}&do=answer&back=%2F&{fields}", proof(&token));
        site.ask(HERE, &token, "/tasks", Some(&form)).status
    };
    for wrong in ["part=1", "part=1&part=2&answer=Yes"] {
        assert!(
            post(&format!("task=1%402&{wrong}")).is_client_error(),
            "{wrong}"
        );
    }
    // One that is not there takes the others with it.
    post("task=1%402&part=1&answer=Yes&part=9&answer=Yes");
    assert_eq!(site.desk(&token)["asking"][0]["ref"], "1@2");
    post("task=1%402&part=1&answer=Yes&part=3&answer=No");
    let asking = site.desk(&token)["asking"][0].take();
    let answers = asking["parts"].as_array().unwrap().iter();
    let answers: Vec<&Value> = answers.map(|part| &part["answer"]).collect();
    assert_eq!(answers, [&json!("Yes"), &Value::Null, &json!("No")]);
    post("task=1%403&part=2&answer=Later");
    assert!(none_waits(&site.desk(&token)));
}

/// A question can name a time to come back to it unanswered.
#[test]
fn a_question_whose_time_came_still_waits_for_the_person() {
    let site = Site::new();
    let token = site.enter();
    site.tasks("add", json!({ "title": "Cover", "brief": true }));
    let asked = json!({ "task": "1@1", "question": "Blue?", "at": "now" });
    let asked = site.tasks("ask", asked);
    assert_eq!(asked["task"]["state"], "due");
    let asking = site.desk(&token)["asking"].take();
    assert_eq!(asking[0]["question"], "Blue?");
}

/// Whether the Desk has nothing for the person to answer or to read.
fn none_waits(desk: &Value) -> bool {
    let lists = ["signed_out", "actions", "asking", "crew", "reports"];
    lists.iter().all(|list| desk[list] == json!([]))
        && desk["news"] == json!({ "rules": null, "policy": null, "forgotten": null })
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
    let done = json!({
        "task": "1@1", "report": report, "until": "+2h", "because": "The shop closes",
    });
    site.tasks("done", done);
    site.tasks("done", json!({ "task": "2@1", "note": "As always" }));
    for _ in 0..2 {
        let reports = site.desk(&token)["reports"].take();
        assert_eq!(reports.as_array().unwrap().len(), 1, "{reports}");
        let told = &reports[0];
        assert_eq!(told["text"], report);
        assert_eq!(told["title"], "Count the <b>paper</b>");
        assert_eq!(told["task"], 1);
        assert!(told["until"].is_string());
        assert_eq!(told["because"], "The shop closes");
        let html = told["html"].as_str().unwrap();
        assert!(html.contains("&lt;b&gt;Order"), "{html}");
    }

    let task = site.tasks("show", json!({ "task": "1" }))["task"].clone();
    let id = task["unread"][0]["id"].as_str().unwrap().to_owned();
    let form = format!("proof={}&do=read&report={id}", proof(&token));
    // Another browser may still show one that was read here.
    for _ in 0..2 {
        let reply = site.ask(HERE, &token, "/tasks", Some(&form));
        assert_eq!(reply.to.as_deref(), Some("/"));
    }
    assert!(none_waits(&site.desk(&token)));
    let told = site.told(&token, "tasks/1")["report"].clone();
    assert_eq!(told["text"], report, "it can be read again");
    let html = told["html"].as_str().unwrap();
    assert!(html.contains("&lt;b&gt;Order"), "{html}");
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
    let told = site.told(&token, "tasks/1");
    assert_eq!(told["report"]["text"], "Two crates.");
    let log = told["log"].as_array().unwrap();
    assert_eq!((log.len(), &told["log_more"]), (200, &json!(true)));
    assert_eq!(log[0]["note"], "Looked", "the newest comes first");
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
    let reports = site.desk(&token)["reports"].take();
    let mut told: Vec<&str> = reports
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["text"].as_str().unwrap())
        .collect();
    told.sort_by_key(|text| text.len());
    assert_eq!(
        (told.len(), told[0], told[100]),
        (101, "Shelf 1.", "Shelf 101.")
    );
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
    // What the secretary handed out is the secretary's to decide.
    assert!(none_waits(&site.desk(&token)));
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
    let desk = site.desk(&token);
    let asked = &desk["crew"][0];
    assert_eq!(asked["id"], id);
    assert_eq!(
        (
            &asked["what"],
            &asked["detail"],
            &asked["run"],
            &asked["task"]
        ),
        (
            &json!("git push"),
            &json!("to the studio"),
            &json!(run),
            &json!(1)
        )
    );
    assert_eq!(asked["options"][0]["name"], "Allow");
    assert_eq!(desk["errands"]["1"]["about"], "Alles <i>drucken</i>");
    assert_eq!(
        post(&format!("do=answer&question={id}&choice=other")),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        post(&format!("do=answer&question={id}&choice=allow")),
        StatusCode::SEE_OTHER
    );
    assert_eq!(crew.answer_to(id).unwrap().as_deref(), Some("allow"));

    let told = site.told(&token, &format!("journal/{run}"));
    assert_eq!(
        (&told["run"]["errand"], &told["task"]),
        (&json!(1), &json!(1))
    );
    assert!(told["run"]["outcome"].is_null(), "it can be stopped");
    assert_eq!(told["errands"]["1"]["about"], "Alles <i>drucken</i>");
    let errands = site.told(&token, "tasks/1")["errands"].clone();
    assert_eq!(
        (&errands[0]["errand"], &errands[0]["state"]),
        (&json!(2), &json!("dropped"))
    );
    assert_eq!(
        post(&format!("do=stop&errand=1&run={run}")),
        StatusCode::SEE_OTHER
    );
    assert!(crew.is_stopped(1).unwrap());
}

#[test]
fn the_desk_tells_which_errands_wait_and_until_when() {
    use crate::crew::Crew;
    use crate::serve::Report;
    use crate::wake::{Waiting, Why};
    let site = Site::new();
    let token = site.enter();
    let crew = Crew::open(&site.page.places).unwrap();
    let orders = [
        json!({ "task": 1, "text": "Print <b>all</b>", "about": "Alles <i>drucken</i>" }),
        json!({ "task": 1, "text": "Burn all" }),
        json!({ "task": 1, "text": "Sweep" }),
    ]
    .map(|wish| serde_json::from_value(json!({ "add": wish })).unwrap());
    let now = Timestamp::now();
    crew.take(3, false, &orders, now).unwrap();
    let until = now + jiff::SignedDuration::from_hours(3);
    let waits = |errand, why, until| Waiting {
        errand: Some(errand),
        why: Some(why),
        until,
        ..Waiting::default()
    };
    let report = |waiting| {
        let report = Report {
            process: crate::process::Process::current().unwrap(),
            since: now,
            problems: Default::default(),
            waiting,
            questions: None,
        };
        let report = serde_json::to_vec(&report).unwrap();
        std::fs::write(site.page.places.report(), report).unwrap();
    };
    let held = || site.desk(&token)["held"].take();
    report(vec![
        waits(1, Why::UsageShare, Some(until)),
        waits(2, Why::UsageShare, Some(until)),
        waits(3, Why::ParallelLimit, None),
    ]);
    // The crew comes to the third by itself.
    let share =
        |errands: &[i64]| json!([{ "why": "usage_share", "until": until, "errands": errands }]);
    assert_eq!(held(), share(&[1, 2]));
    let about = site.desk(&token)["errands"].take();
    assert_eq!(about["1"]["about"], "Alles <i>drucken</i>");
    assert_eq!(about["2"]["about"], "Burn all");
    crew.stop(1, now).unwrap();
    assert_eq!(held(), share(&[2]));
    crew.stop(2, now).unwrap();
    assert_eq!(held(), json!([]));
}

fn signed(site: &Site, device: &Device, act: Act, origin: &str) -> String {
    signed_to(site, device, act, origin, "")
}

fn signed_to(site: &Site, device: &Device, act: Act, origin: &str, purpose: &str) -> String {
    signed_in(site, device, act, origin, purpose, "")
}

/// The same, asked for in that login.
fn signed_in(
    site: &Site,
    device: &Device,
    act: Act,
    origin: &str,
    purpose: &str,
    token: &str,
) -> String {
    let form = format!("purpose={}", coded(purpose));
    let asked = site.ask(origin, token, "/passkey/challenge", Some(&form));
    let challenge: Value = serde_json::from_str(&asked.body).unwrap();
    let challenge = challenge["challenge"].as_str().unwrap().to_owned();
    let (answer, signature) = device.answer(
        &Expected {
            act,
            challenge: &unhex(&challenge).unwrap(),
            origin,
            host: origin
                .split("://")
                .nth(1)
                .unwrap()
                .split(':')
                .next()
                .unwrap(),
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
    assert_eq!(register(&token).to.as_deref(), Some(DEVICES));
    assert_eq!(register(&token).status, StatusCode::FORBIDDEN, "used");

    // The device of the test counts no further, as a copied one would not.
    let doors = Doors::open(&site.page.places).unwrap();
    let back = || {
        let key = doors.passkeys().unwrap().pop().unwrap();
        doors.note_counter(&key.id, 1).unwrap();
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

#[test]
fn only_a_passkey_lets_another_one_in_or_removes_one() {
    let site = Site::new();
    let (mine, theirs) = (Device::new(), Device::another());
    let token = site.register(&mine);
    let kept = || {
        let doors = Doors::open(&site.page.places).unwrap();
        doors.passkeys().unwrap().into_iter().map(|key| key.id)
    };
    let new = || {
        let form = signed(&site, &theirs, Act::Create, PUBLISHED);
        form.replace("id=ab", "id=cd")
    };
    let by = |device: &Device, purpose: &str| {
        let form = signed_to(&site, device, Act::Get, PUBLISHED, purpose);
        let fields = form.split('&').map(|field| format!("by_{field}"));
        fields.collect::<Vec<_>>().join("&")
    };
    let register = |form: String| site.post(&token, "/passkey/register", &form).status;
    let purpose = "/passkey/register";

    assert_eq!(register(new()), StatusCode::FORBIDDEN, "a login alone");
    let same = signed(&site, &theirs, Act::Create, PUBLISHED);
    assert_eq!(register(same), StatusCode::FORBIDDEN, "in its place");
    let own = format!("{}&{}", new(), by(&theirs, purpose));
    assert_eq!(register(own), StatusCode::FORBIDDEN, "by itself");
    let other = format!("{}&{}", new(), by(&mine, ""));
    assert_eq!(register(other), StatusCode::FORBIDDEN, "given to log in");
    // Those that belong to another address count as well.
    let here = signed(&site, &theirs, Act::Create, HERE);
    let here = format!("proof={}&{}", proof(&token), here.replace("id=ab", "id=cd"));
    let elsewhere = site.ask(HERE, &token, "/passkey/register", Some(&here));
    assert_eq!(elsewhere.status, StatusCode::FORBIDDEN);
    assert_eq!(kept().collect::<Vec<_>>(), ["ab"]);

    let both = format!("{}&{}", new(), by(&mine, purpose));
    assert_eq!(register(both), StatusCode::SEE_OTHER);
    assert_eq!(kept().collect::<Vec<_>>(), ["ab", "cd"]);

    let count = |device: &Device, purpose: &str| {
        let doors = Doors::open(&site.page.places).unwrap();
        for key in doors.passkeys().unwrap() {
            doors.note_counter(&key.id, 1).unwrap();
        }
        signed_to(&site, device, Act::Get, PUBLISHED, purpose)
    };
    let remove = |answer: &str| {
        let form = format!("key=cd&{answer}");
        site.post(&token, "/passkey/remove", &form).status
    };
    assert_eq!(remove(""), StatusCode::FORBIDDEN);
    let another = count(&mine, "/passkey/remove ab");
    assert_eq!(remove(&another), StatusCode::FORBIDDEN);
    assert_eq!(kept().count(), 2);
    let answer = count(&mine, "/passkey/remove cd");
    assert_eq!(remove(&answer), StatusCode::SEE_OTHER);
    assert_eq!(kept().collect::<Vec<_>>(), ["ab"]);
}

#[test]
fn a_passkey_at_one_address_lets_in_one_at_another_and_a_login_does_not() {
    let site = Site::new();
    let (here, phone) = (Device::new(), Device::another());
    let token = site.register(&here);
    let ask = |origin: &str, token: &str, path: &str, form: &str| {
        let form = format!("proof={}&{form}", proof(token));
        site.ask(origin, token, path, Some(&form))
    };
    let new = |id: &str| {
        let form = signed(&site, &phone, Act::Create, HERE);
        form.replace("id=ab", &format!("id={id}"))
    };
    let register = |token: &str, id: &str| ask(HERE, token, "/passkey/register", &new(id)).status;

    let refused = ask(PUBLISHED, &token, "/passkey/invite", "");
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "a login alone");
    let other = signed(&site, &here, Act::Get, PUBLISHED);
    let refused = ask(PUBLISHED, &token, "/passkey/invite", &other);
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "given to log in");

    let invite = || {
        site.reset();
        let answer = signed_to(&site, &here, Act::Get, PUBLISHED, "/passkey/invite ");
        let told = ask(PUBLISHED, &token, "/passkey/invite", &answer).body;
        let told: Value = serde_json::from_str(&told).unwrap();
        told["code"].as_str().expect("a code").to_owned()
    };
    // Where nobody is logged in it does that as well.
    let code = invite();
    let entered = site.ask(HERE, "", "/login", Some(&format!("code={code}")));
    assert_eq!(entered.to.as_deref(), Some(DEVICES));
    let there = self::token(&entered);
    assert_eq!(site.told(&there, "devices")["is_invited"], true);
    let again = site.ask(HERE, "", "/login", Some(&format!("code={code}")));
    assert_eq!(again.status, StatusCode::FORBIDDEN);
    assert_eq!(
        register(&token, "cd"),
        StatusCode::FORBIDDEN,
        "another login"
    );
    assert_eq!(register(&there, "cd"), StatusCode::SEE_OTHER);
    assert_eq!(register(&there, "ef"), StatusCode::FORBIDDEN, "only one");

    let doors = Doors::open(&site.page.places).unwrap();
    let keys = || doors.passkeys().unwrap().into_iter().map(|key| key.host);
    assert_eq!(
        keys().collect::<Vec<_>>(),
        ["desk.example.ts.net", "localhost"]
    );
    doors.remove_passkey("cd").unwrap();

    // Whoever is logged in there types it on the page of the devices.
    let there = site.enter();
    let claim = |code: &str| ask(HERE, &there, "/passkey/claim", &format!("code={code}")).to;
    assert_eq!(register(&there, "cd"), StatusCode::FORBIDDEN);
    assert_eq!(site.told(&there, "devices")["is_invited"], false);
    assert_eq!(claim("AAAAA-AAAAA"), None);
    assert_eq!(claim(&invite()).as_deref(), Some(DEVICES));
    assert_eq!(register(&there, "cd"), StatusCode::SEE_OTHER);
}

#[test]
fn who_lost_every_passkey_begins_anew_and_the_desk_tells_of_it() {
    let site = Site::new();
    let device = Device::new();
    let old = site.register(&device);
    let told = |token: &str| site.desk(token)["news"]["forgotten"].take();
    assert!(told(&old).is_null());

    let doors = Doors::open(&site.page.places).unwrap();
    let invited = doors.invite("ab", &old, Timestamp::now()).unwrap().unwrap();
    let login = forget_passkeys(&site.page.places).unwrap();
    assert_eq!(site.get(&old, "/").to.as_deref(), Some("/login"));
    let form = signed(&site, &device, Act::Get, PUBLISHED);
    let refused = site.ask(PUBLISHED, "", "/passkey/login", Some(&form));
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    let enter = |code: &str| site.ask(PUBLISHED, "", "/login", Some(&format!("code={code}")));
    assert_eq!(enter(&invited).status, StatusCode::FORBIDDEN);

    let token = token(&enter(login["code"].as_str().unwrap()));
    let form = signed(&site, &Device::another(), Act::Create, PUBLISHED);
    let first = site.post(&token, "/passkey/register", &form);
    assert_eq!(first.to.as_deref(), Some(DEVICES), "by the login alone");
    let first = told(&token);
    let mark = first["mark"].as_str().unwrap();

    // It happens again before the person read of the first.
    doors.forget_passkeys(Timestamp::now()).unwrap();
    let token = site.enter();
    let times = || told(&token)["at"].as_array().unwrap().len();
    assert_eq!(times(), 2, "each of them");
    let read = |mark: &str| site.post(&token, "/news", &format!("forgotten={mark}"));
    assert_eq!(read(mark).to.as_deref(), Some("/"));
    assert_eq!(times(), 1);
    read("2");
    assert!(told(&token).is_null());
}

#[test]
fn the_page_of_the_devices_knows_what_can_be_done_at_its_address() {
    let site = Site::new();
    let at = |origin: &str, token: &str| -> Value {
        let told = site.ask(origin, token, "/api/devices", None).body;
        serde_json::from_str(&told).unwrap()
    };
    let none = at(PUBLISHED, &site.enter());
    assert_eq!(none["passkeys"], json!([]));
    assert_eq!(none["is_known"], false);

    let token = site.register(&Device::new());
    let known = at(PUBLISHED, &token);
    assert_eq!(known["passkeys"][0]["host"], "desk.example.ts.net");
    assert_eq!(known["is_known"], true);
    assert!(!known.to_string().contains("\"key\""), "{known}");
    let elsewhere = at(HERE, &token);
    assert_eq!(elsewhere["here"], "localhost");
    assert_eq!(elsewhere["is_known"], false);
}

#[test]
fn the_page_of_the_login_tells_no_more_than_how_to_get_in() {
    let site = Site::new();
    let told = |origin: &str| -> Value {
        let told = site.ask(origin, "", "/api/login", None);
        assert_eq!(told.status, StatusCode::OK);
        serde_json::from_str(&told.body).unwrap()
    };
    assert_eq!(told(HERE), json!({ "passkey": false, "then": "/" }));
    site.register(&Device::new());
    assert_eq!(told(PUBLISHED), json!({ "passkey": true, "then": "/" }));
    assert_eq!(told(HERE)["passkey"], false, "it belongs to an address");
    let page = site.ask(PUBLISHED, "", "/login", None);
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains(r#"name="akasha-proof" content="""#));
}

/// A value as a browser puts it into a form.
fn coded(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02x}")).collect()
}

impl Site {
    fn consent(&self) -> Consent {
        Consent::open(&self.page.places, Limits::default()).unwrap()
    }

    /// Has the action wait for the person, whom the model left it to.
    fn waits(&self, action: &Action) {
        let (mut consent, now) = (self.consent(), Timestamp::now());
        let asked = consent.ask(action, &Studio::default(), now).unwrap();
        assert_eq!(asked, Told::Waiting);
        let why = "Nobody asked for <it>";
        consent
            .verdict(&action.id, 1, Verdict::Ask, why, now)
            .unwrap();
    }

    fn ask_again(&self, action: &Action) -> Told {
        let mut consent = self.consent();
        let answer = consent.ask(action, &Studio::default(), Timestamp::now());
        answer.unwrap()
    }

    fn post(&self, token: &str, path: &str, form: &str) -> Reply {
        let form = format!("proof={}&{form}", proof(token));
        self.ask(PUBLISHED, token, path, Some(&form))
    }

    /// Registers the device, and returns a login.
    fn register(&self, device: &Device) -> String {
        let token = self.enter();
        let form = signed(self, device, Act::Create, PUBLISHED);
        let done = self.post(&token, "/passkey/register", &form);
        assert_eq!(done.to.as_deref(), Some(DEVICES));
        self.reset();
        token
    }

    /// The device of the tests counts no further.
    fn reset(&self) {
        let doors = Doors::open(&self.page.places).unwrap();
        let key = doors.passkeys().unwrap().pop().unwrap();
        doors.note_counter(&key.id, 1).unwrap();
    }

    fn rules(&self) -> String {
        std::fs::read_to_string(self.page.places.rules()).unwrap_or_default()
    }
}

fn saying(id: &str, text: &str) -> Action {
    Action {
        arguments: json!({ "channel": "C1", "text": text }),
        shows: Some(text.into()),
        ..post(id)
    }
}

#[test]
fn the_person_sees_all_there_is_to_decide_on() {
    let site = Site::new();
    let token = site.enter();
    let by_other = Action {
        caller: Caller::Ai {
            id: "ai1".into(),
            name: "Draft <helper>".into(),
        },
        acts_as: Some(crate::consent::ActsAs::Person),
        notifies: Some(vec![
            "Mika".into(),
            "everyone with the <public> link".into(),
        ]),
        reach: None,
        ..post("9")
    };
    let mut consent = site.consent();
    let now = Timestamp::now();
    let asked = consent.ask(&by_other, &Studio::default(), now).unwrap();
    assert_eq!(asked, Told::Waiting);
    let action = site.desk(&token)["actions"][0].take();
    for (name, told) in [
        ("ref", json!("9@1")),
        ("account", json!("studio")),
        ("action", json!("message.post")),
        (
            "target",
            json!({ "id": "C1", "name": "#proofs", "within": [], "unsure": false }),
        ),
        ("shows", json!("The proofs are dry.")),
        (
            "caller",
            json!({ "is": "ai", "id": "ai1", "name": "Draft <helper>" }),
        ),
        ("as", json!("person")),
        (
            "notifies",
            json!(["Mika", "everyone with the <public> link"]),
        ),
        ("unknown", json!(["reach"])),
        ("why", json!("another_ai")),
        ("until_done", Value::Null),
        ("unseen", json!([])),
    ] {
        assert_eq!(action[name], told, "{name}: {action}");
    }
    let handed: Value = serde_json::from_str(action["handed"].as_str().unwrap()).unwrap();
    assert_eq!(handed["text"], "The proofs are dry.");
    consent.refuse("9", 1, now).unwrap();

    site.waits(&saying("10", "One."));
    site.waits(&saying("11", "Two\u{202e}."));
    let actions = site.desk(&token)["actions"].take();
    let doubts: Vec<&Value> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["doubt"])
        .collect();
    assert_eq!(doubts, ["Nobody asked for <it>"; 2]);
    assert_eq!(actions[1]["unseen"], json!(["U+202E"]));
}

#[test]
fn what_the_person_decides_is_what_happens_also_while_gate_is_away() {
    let near = Near::default();
    let site = Site::beside(near.clone());
    let token = site.enter();
    let actions = [saying("a", "One.\nTwo."), saying("b", "Three."), post("c")];
    actions.iter().for_each(|action| site.waits(action));

    // A browser sends the ends of lines as two characters.
    let form = format!("ref=a%401&do=send&text:a%401={}", coded("One.\r\nTwo."));
    assert_eq!(
        site.post(&token, "/actions", &form).to.as_deref(),
        Some("/")
    );
    let form = format!("ref=b%401&do=send&text:b%401={}", coded("Four."));
    assert_eq!(
        site.post(&token, "/actions", &form).to.as_deref(),
        Some("/")
    );
    site.post(&token, "/actions", "ref=c%401&do=drop");

    assert_eq!(near.0.load(Ordering::Relaxed), 3, "each at once");
    assert_eq!(site.ask_again(&actions[0]), Told::Pass);
    let arguments = json!({ "channel": "C1", "text": "Four." });
    assert_eq!(site.ask_again(&actions[1]), Told::Rewrite { arguments });
    assert!(matches!(site.ask_again(&actions[2]), Told::Stop { .. }));
    assert!(none_waits(&site.desk(&token)));
}

#[test]
fn the_text_is_changed_apart_from_what_is_shown_with_it() {
    let site = Site::new();
    site.waits(&issue("a"));
    let token = site.enter();
    let told = || site.desk(&token)["actions"][0].take();
    assert_eq!(told()["shows"], "title: Paper\nbody: Order 90 g.");
    assert_eq!(told()["text"], "Order 90 g.");

    let mut consent = site.consent();
    let now = Timestamp::now();
    consent.agree("a", 1, Some("Order 80 g."), now).unwrap();
    let mut wider = issue("a");
    wider.reach.as_mut().unwrap().public = true;
    assert_eq!(site.ask_again(&wider), Told::Waiting);
    assert_eq!(told()["changed"], true);
    assert_eq!(told()["text"], "Order 80 g.");

    // The browser sends the text along whether it was changed or not.
    let send = |text: &str| {
        let site = Site::new();
        site.waits(&issue("a"));
        let form = format!("ref=a%401&do=send&text:a%401={}", coded(text));
        site.post(&site.enter(), "/actions", &form);
        site.ask_again(&issue("a"))
    };
    assert_eq!(send("Order 90 g."), Told::Pass);
    let arguments = json!({ "title": "Paper", "body": "Order 80 g." });
    assert_eq!(send("Order 80 g."), Told::Rewrite { arguments });
}

#[test]
fn nothing_goes_out_that_the_person_did_not_see_so() {
    let site = Site::new();
    let token = site.enter();
    site.waits(&post("a"));
    for form in [
        "ref=a%402&do=send",
        "ref=a&do=send",
        "ref=b%401&do=send",
        "ref=a%401&do=else",
    ] {
        let reply = site.post(&token, "/actions", form);
        assert!(reply.status.is_client_error(), "{form}");
        let state = site.consent().asked("a").unwrap().unwrap().state;
        assert_eq!(state, State::Waiting, "{form}");
    }
}

#[test]
fn several_that_were_marked_are_settled_and_a_stale_one_is_told_of() {
    let site = Site::new();
    let token = site.enter();
    let actions = [
        saying("a", "One."),
        saying("b", "Two."),
        saying("c", "Six."),
    ];
    actions.iter().for_each(|action| site.waits(action));
    let reply = site.post(&token, "/actions", "ref=a%401&ref=b%407&ref=c%401&do=send");
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    let answers = actions.each_ref().map(|action| site.ask_again(action));
    assert_eq!(answers, [Told::Pass, Told::Waiting, Told::Pass]);
}

#[test]
fn each_of_several_goes_out_with_its_own_text_whatever_comes_of_the_others() {
    let site = Site::new();
    let token = site.enter();
    let actions = [saying("a", "One."), saying("b", "Two.")];
    actions.iter().for_each(|action| site.waits(action));
    let text = coded("Three.");
    let form = format!("ref=gone%401&ref=a%401&ref=b%401&text:b%401={text}&do=send");
    let reply = site.post(&token, "/actions", &form);
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(site.ask_again(&actions[0]), Told::Pass);
    let arguments = json!({ "channel": "C1", "text": "Three." });
    assert_eq!(site.ask_again(&actions[1]), Told::Rewrite { arguments });
}

#[test]
fn the_like_of_several_passes_by_one_answer_for_all_of_them() {
    let (site, device, token) = two_that_wait();
    site.waits(&saying("c", "The covers are dry."));
    let form = "ref=a%401&ref=b%401&ref=c%401&do=send&again=1";
    let post = |answer: &str| {
        let form = format!("{form}&{answer}");
        site.post(&token, "/actions", &form).status
    };
    let signed = |purpose: &str| {
        let answer = signed_to(&site, &device, Act::Get, PUBLISHED, purpose);
        site.reset();
        answer
    };
    for purpose in ["/actions a@1", "/actions a@1 b@1", "/actions b@1 a@1 c@1"] {
        assert_eq!(post(&signed(purpose)), StatusCode::FORBIDDEN, "{purpose}");
    }
    assert_eq!(site.rules(), "");
    assert_eq!(post(&signed("/actions a@1 b@1 c@1")), StatusCode::SEE_OTHER);
    // Two of them are alike.
    assert_eq!(
        site.rules().matches("[[rule]]").count(),
        2,
        "{}",
        site.rules()
    );
    assert_eq!(site.ask_again(&saying("d", "Another.")), Told::Pass);
}

#[test]
fn the_like_passes_from_now_on_only_by_a_passkey_answered_for_that_action() {
    let site = Site::beside(Near::default());
    let device = Device::new();
    site.waits(&post("a"));
    let token = site.register(&device);
    let again = |answer: &str| {
        let form = format!("ref=a%401&do=send&again=1&{answer}");
        site.post(&token, "/actions", &form).status
    };
    let signed = |purpose: &str| signed_to(&site, &device, Act::Get, PUBLISHED, purpose);
    for answer in [
        String::new(),
        signed(""),
        signed("/actions b@1"),
        signed("/rules a@1"),
    ] {
        assert_eq!(again(&answer), StatusCode::FORBIDDEN);
        assert_eq!(site.rules(), "");
        assert_eq!(site.ask_again(&post("a")), Told::Waiting);
    }
    let answer = signed("/actions a@1");
    assert_eq!(again(&answer), StatusCode::SEE_OTHER);
    assert!(site.rules().contains("per_day = 20"));
    assert_eq!(site.ask_again(&post("a")), Told::Pass);
    assert_eq!(site.ask_again(&saying("b", "Another.")), Told::Pass);
    site.reset();
    assert_eq!(again(&answer), StatusCode::FORBIDDEN, "used");
}

#[test]
fn a_tool_whose_target_nobody_knows_is_let_pass_as_a_whole() {
    let site = Site::beside(Near::default());
    let device = Device::new();
    let search = |id: &str, text: &str| Action {
        targets: Vec::new(),
        facts: Facts::default(),
        claims_to_read: true,
        ..saying(id, text)
    };
    site.waits(&search("a", "paper"));
    site.waits(&post("b"));
    let token = site.register(&device);
    let actions = site.desk(&token)["actions"].take();
    assert_eq!(
        (&actions[0]["target"], &actions[0]["claims_to_read"]),
        (&Value::Null, &json!(true))
    );
    assert_eq!(actions[1]["claims_to_read"], false);

    let answer = signed_to(&site, &device, Act::Get, PUBLISHED, "/actions a@1");
    let reply = site.post(&token, "/actions", &always("a", &answer));
    assert_eq!(reply.status, StatusCode::SEE_OTHER);
    assert_eq!(site.ask_again(&search("a", "paper")), Told::Pass);
    assert_eq!(site.ask_again(&search("c", "ink")), Told::Pass);
    assert_eq!(site.ask_again(&post("b")), Told::Waiting);
}

/// A site with two actions that wait, a device and its login.
fn two_that_wait() -> (Site, Device, String) {
    let site = Site::beside(Near::default());
    let device = Device::new();
    for (id, tool) in [("a", "message.post"), ("b", "messages.list")] {
        site.waits(&Action {
            tool: tool.into(),
            ..post(id)
        });
    }
    let token = site.register(&device);
    (site, device, token)
}

fn always(id: &str, answer: &str) -> String {
    format!("ref={id}%401&do=send&again=1&{answer}")
}

#[test]
fn the_like_passes_until_the_task_ends_only_by_a_passkey_and_is_taken_back_without() {
    let site = Site::beside(Near::default());
    let device = Device::new();
    let of_task = |id: &str| Action {
        subject: "task:4".into(),
        ..post(id)
    };
    site.waits(&of_task("a"));
    site.waits(&post("z"));
    let token = site.register(&device);
    let actions = site.desk(&token)["actions"].take();
    let of = |at: usize| (&actions[at]["task"], &actions[at]["until_done"]);
    assert_eq!(of(0), (&json!(4), &json!(4)));
    assert_eq!(of(1), (&Value::Null, &Value::Null));
    let send = |id: &str, answer: &str| {
        let form = format!("ref={id}%401&do=send&again=task&{answer}");
        site.post(&token, "/actions", &form).status
    };
    assert_eq!(send("a", ""), StatusCode::FORBIDDEN);
    assert!(site.consent().granted().unwrap().is_empty());
    let answer = signed_to(&site, &device, Act::Get, PUBLISHED, "/actions a@1");
    assert_eq!(send("a", &answer), StatusCode::SEE_OTHER);
    assert_eq!(site.rules(), "");
    let granted = site.consent().granted().unwrap();
    assert_eq!(granted.len(), 1);
    assert_ne!(send("z", ""), StatusCode::SEE_OTHER, "it is for no task");
    assert_eq!(site.ask_again(&post("z")), Told::Waiting);

    let shown = || site.told(&token, "rules")["granted"].take();
    let to = json!([{ "id": "C1", "name": "#proofs" }]);
    assert_eq!((&shown()[0]["task"], &shown()[0]["to"]), (&json!(4), &to));
    let form = format!("granted={}", granted[0].id);
    let take_back = || site.post(&token, "/rules/granted", &form).status;
    assert_eq!(take_back(), StatusCode::SEE_OTHER);
    assert_eq!(shown(), json!([]));
    assert_eq!(take_back(), StatusCode::NOT_FOUND);
}

/// Whether the page would ask this browser for the passkey.
fn is_asked_for(site: &Site, token: &str, purpose: &str) -> bool {
    let form = format!("purpose={}", coded(purpose));
    let asked = site.ask(PUBLISHED, token, "/passkey/challenge", Some(&form));
    let asked: Value = serde_json::from_str(&asked.body).unwrap();
    assert_ne!(asked["challenge"].is_string(), asked["holds"] == true);
    asked["challenge"].is_string()
}

#[test]
fn after_one_answer_the_same_login_makes_further_rules_without_the_passkey() {
    let (site, device, token) = two_that_wait();
    let other = site.enter();
    let post = |token: &str, form: String| site.post(token, "/actions", &form).status;
    assert!(is_asked_for(&site, &token, "/actions a@1"));
    let purpose = "/actions a@1";
    let answer = signed_in(&site, &device, Act::Get, PUBLISHED, purpose, &token);
    assert_eq!(post(&token, always("a", &answer)), StatusCode::SEE_OTHER);

    assert_eq!(post(&other, always("b", "")), StatusCode::FORBIDDEN);
    assert!(is_asked_for(&site, &other, "/actions b@1"));
    assert!(is_asked_for(&site, "", "/actions b@1"));
    site.reset();
    let wrong = signed_to(&site, &device, Act::Get, PUBLISHED, "/actions a@1");
    assert!(!is_asked_for(&site, &token, "/actions b@1"));
    let refused = post(&token, always("b", &wrong));
    assert_eq!(
        refused,
        StatusCode::FORBIDDEN,
        "an answer to something else"
    );

    let doors = Doors::open(&site.page.places).unwrap();
    let ago = |seconds| Timestamp::now() - jiff::SignedDuration::from_secs(seconds);
    assert!(doors.hold("ab", &token, ago(doors::HOLDS)).unwrap());
    assert_eq!(post(&token, always("b", "")), StatusCode::FORBIDDEN, "over");
    assert!(is_asked_for(&site, &token, "/actions b@1"));

    assert!(doors.hold("ab", &token, ago(doors::HOLDS / 2)).unwrap());
    assert!(!is_asked_for(&site, &token, "/actions b@1"));
    assert_eq!(post(&token, always("b", "")), StatusCode::SEE_OTHER);
    assert_eq!(site.rules().matches("[[rule]]").count(), 2);
}

#[test]
fn an_answer_holds_for_nothing_but_the_rules_made_from_questions() {
    let (site, device, token) = two_that_wait();
    let purpose = "/actions a@1";
    let answer = signed_in(&site, &device, Act::Get, PUBLISHED, purpose, &token);
    let made = site.post(&token, "/actions", &always("a", &answer));
    assert_eq!(made.status, StatusCode::SEE_OTHER);
    let rules = site.rules();
    for (path, form) in [
        ("/rules", "at=0&rule=x"),
        ("/passkey/invite", "id=ab"),
        ("/passkey/remove", "key=ab"),
        ("/accounts/set-up", ""),
        (
            "/accounts/connect",
            "service=slack&way=keys&name=studio&person=",
        ),
        ("/accounts/rekey", "account=x"),
        ("/accounts/sign-in", "account=x"),
        ("/accounts/disconnect", "account=x"),
        ("/ais/let-in", "id=x"),
        ("/ais/change", "id=x"),
    ] {
        let refused = site.post(&token, path, form);
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{path}");
        assert!(is_asked_for(&site, &token, &format!("{path} x")), "{path}");
    }
    assert!(is_asked_for(&site, &token, "/passkey/register"));
    assert!(is_asked_for(&site, &token, ""), "a login");
    assert_eq!(site.rules(), rules);
}

#[test]
fn an_answer_asked_for_in_another_login_holds_in_neither() {
    let (site, device, earlier) = two_that_wait();
    let purpose = "/actions a@1";
    let answer = signed_in(&site, &device, Act::Get, PUBLISHED, purpose, &earlier);
    let token = site.enter();
    let made = site.post(&token, "/actions", &always("a", &answer));
    assert_eq!(made.status, StatusCode::SEE_OTHER, "it was for this action");
    for token in [token, earlier] {
        assert!(is_asked_for(&site, &token, "/actions b@1"));
        let refused = site.post(&token, "/actions", &always("b", ""));
        assert_eq!(refused.status, StatusCode::FORBIDDEN);
    }
}

#[test]
fn an_answer_to_something_else_holds_for_no_rule() {
    let (site, device, token) = two_that_wait();
    let answer = signed_to(&site, &device, Act::Get, PUBLISHED, "/passkey/invite ");
    let invited = site.post(&token, "/passkey/invite", &answer);
    assert_eq!(invited.status, StatusCode::OK);
    site.reset();
    let answer = signed(&site, &device, Act::Get, PUBLISHED);
    let entered = site.ask(PUBLISHED, "", "/passkey/login", Some(&answer));
    for token in [token, self::token(&entered)] {
        assert!(is_asked_for(&site, &token, "/actions a@1"));
        let refused = site.post(&token, "/actions", &always("a", ""));
        assert_eq!(refused.status, StatusCode::FORBIDDEN);
    }
    assert_eq!(site.rules(), "");
}

#[test]
fn where_no_rule_can_be_made_nothing_is_sent_either() {
    let site = Site::new();
    let device = Device::new();
    site.waits(&post("a"));
    let token = site.register(&device);
    let answer = signed_to(&site, &device, Act::Get, PUBLISHED, "/actions a@1");
    let form = format!("ref=a%401&do=send&again=1&{answer}");
    let reply = site.post(&token, "/actions", &form);
    assert!(reply.body.contains("not_running"), "{}", reply.body);
    assert_eq!(site.rules(), "");
    assert_eq!(site.ask_again(&post("a")), Told::Waiting);
}

#[test]
fn a_rule_is_shown_and_taken_back_only_with_a_passkey() {
    let site = Site::new();
    let rule = |to: &str| {
        format!(
            "[[rule]]\naccount = \"studio\"\naction = \"*\"\nto = [\"{to}\"]\ndecision = \"never\"\n"
        )
    };
    let payroll = rule("C9").replace("\"C9\"]", "\"C9\"] # pay & roll\u{200b}");
    let both = format!("{}\n{payroll}", rule("#proofs"));
    std::fs::write(site.page.places.rules(), &both).unwrap();
    std::fs::write(site.page.places.policy(), "Never <promise> a date.").unwrap();
    let before = site.told(&site.enter(), "rules");
    let seen = "never * to C9 on studio";
    assert_eq!(before["rules"][1]["line"], seen);
    assert_eq!(before["rules"][1]["called"], "pay & roll\u{200b}");
    assert_eq!(before["rules"][1]["unseen"], json!(["U+200B"]));
    assert_eq!(before["rules"][0]["unseen"], json!([]));
    assert_eq!(before["policy"]["text"], "Never <promise> a date.");
    assert_eq!(before["passkey"], false, "it could not be done here");

    let device = Device::new();
    let token = site.register(&device);
    let drop = |at: usize, answer: &str| {
        let form = format!("at={at}&rule={}&{answer}", coded(seen));
        site.post(&token, "/rules", &form).status
    };
    let signed = || {
        let answer = signed_to(
            &site,
            &device,
            Act::Get,
            PUBLISHED,
            &format!("/rules {seen}"),
        );
        site.reset();
        answer
    };
    assert_eq!(drop(1, ""), StatusCode::FORBIDDEN);
    assert_eq!(drop(0, &signed()), StatusCode::NOT_FOUND, "another rule");
    assert_eq!(site.rules(), both);
    site.reset();
    assert_eq!(drop(1, &signed()), StatusCode::SEE_OTHER);
    assert_eq!(site.rules().trim_end(), rule("#proofs").trim_end());
}

#[test]
fn a_rule_keeps_its_address_when_another_is_taken_back() {
    let site = Site::new();
    let token = site.enter();
    let rule = crate::consent::tests::rule;
    let ids = |rules: &[String]| {
        std::fs::write(site.page.places.rules(), rules.concat()).unwrap();
        let rules = site.told(&token, "rules")["rules"].take();
        let rules = rules.as_array().unwrap().clone();
        let ids = rules
            .iter()
            .map(|one| one["id"].as_str().unwrap().to_owned());
        ids.collect::<Vec<_>>()
    };
    let (first, last) = (rule("never", "*", "#a"), rule("ask", "*", "#b"));
    let all = ids(&[first, last.clone(), last.clone()]);
    assert_eq!(
        all.iter().collect::<std::collections::HashSet<_>>().len(),
        3
    );
    assert_eq!(ids(&[last.clone(), last]), all[1..]);
}

#[test]
fn what_is_set_on_the_computer_is_told_with_the_files_it_stands_in() {
    let site = Site::new();
    let told = site.told(&site.enter(), "settings");
    let models = told["models"].as_array().unwrap();
    let roles: Vec<_> = models
        .iter()
        .map(|one| one["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["secretary", "triage", "gate", "crew"]);
    assert!(models[0]["kind"].is_string() && models[3]["kind"].is_null());
    let files = told["files"].as_array().unwrap();
    let text = |name: &str| &files.iter().find(|one| one["name"] == name).unwrap()["text"];
    assert!(text("config.toml").as_str().unwrap().contains("secretary"));
    assert_eq!(text("rules.toml"), &Value::Null);
}

#[test]
fn each_of_several_models_of_a_role_is_told_in_its_place() {
    let site = Site::new();
    let config = r#"
        [models]
        secretary.kind = "claude"
        triage = [{ kind = "pi", model = "near" }, { kind = "claude", per_day = 9 }]
    "#;
    std::fs::write(site.page.places.config(), config).unwrap();
    let told = site.told(&site.enter(), "settings");
    let models = told["models"].as_array().unwrap();
    let of_triage = models.iter().filter(|one| one["role"] == "triage");
    let of_triage: Vec<_> = of_triage.cloned().collect();
    assert_eq!(
        of_triage,
        [
            json!({ "role": "triage", "place": 1, "kind": "pi", "model": "near", "per_day": null }),
            json!({ "role": "triage", "place": 2, "kind": "claude", "model": null, "per_day": 9 }),
        ]
    );
    assert!(models[0]["place"].is_null(), "the secretary has one");
}

#[test]
fn rules_that_are_wrong_are_told_of_and_the_page_still_opens() {
    let site = Site::new();
    std::fs::write(site.page.places.rules(), "[[rule]]\nsecret = 1\n").unwrap();
    let told = site.told(&site.enter(), "rules");
    assert!(told["stops"].as_str().unwrap().contains("line"), "{told}");
    assert_eq!(told["rules"], json!([]));
}

#[test]
fn a_change_of_the_rules_or_the_policy_stays_on_the_desk_until_it_is_read() {
    let site = Site::new();
    let token = site.enter();
    assert!(none_waits(&site.desk(&token)));
    let rules = crate::consent::tests::rule("never", "*", "<b>");
    std::fs::write(site.page.places.rules(), rules).unwrap();
    std::fs::write(site.page.places.policy(), "Never a price.").unwrap();
    let news = || site.desk(&token)["news"].take();
    for _ in 0..2 {
        assert_eq!(
            news()["rules"]["rules"],
            json!(["never * to <b> on studio"])
        );
        assert!(news()["policy"]["mark"].is_string());
    }
    let told = news();
    let mark = |name: &str| told[name]["mark"].as_str().unwrap();
    let (rules, policy) = (mark("rules"), mark("policy"));
    std::fs::write(site.page.places.policy(), "Never a date.").unwrap();
    let form = format!("rules={rules}&policy={policy}");
    assert_eq!(site.post(&token, "/news", &form).to.as_deref(), Some("/"));
    assert!(news()["rules"].is_null() && news()["policy"].is_object());
}

#[test]
fn the_desk_says_why_nothing_goes_out_and_asks_the_service_once_for_the_same() {
    let near = Near::default();
    let site = Site::beside(near.clone());
    let token = site.enter();
    let stops = || site.desk(&token)["stops"].take();
    let gone = crate::consent::tests::rule("never", "*", "#gone");
    std::fs::write(site.page.places.rules(), &gone).unwrap();
    for _ in 0..3 {
        let why = stops();
        let why = why.as_str().unwrap();
        assert!(why.contains("the service knows no target of this name"));
    }
    assert_eq!(near.1.load(Ordering::Relaxed), 1);
    std::fs::write(site.page.places.rules(), "").unwrap();
    assert!(stops().is_null());
}

#[test]
fn of_an_action_nobody_knows_the_person_sees_all_that_was_asked_for() {
    let site = Site::new();
    let action = post("a");
    site.waits(&Action {
        tool: "stock.burn".into(),
        arguments: json!({ "sheets": 90 }),
        targets: Vec::new(),
        facts: Default::default(),
        reach: None,
        notifies: None,
        acts_as: None,
        summary: None,
        shows: None,
        wording: None,
        ..action
    });
    let told = site.desk(&site.enter())["actions"][0].take();
    assert_eq!(told["action"], "stock.burn");
    assert!(told["shows"].as_str().unwrap().contains("\"sheets\": 90"));
    let unknown = told["unknown"].as_array().unwrap();
    assert!(unknown.contains(&json!("only_reads")) && unknown.contains(&json!("target")));
}

#[test]
fn a_rule_whose_action_is_gone_is_told_of() {
    let site = Site::beside(Near::default());
    let token = site.enter();
    let lost = |rules: &str| {
        std::fs::write(site.page.places.rules(), rules).unwrap();
        let desk = site.desk(&token);
        assert!(desk["stops"].is_null(), "{desk}");
        let rules = site.told(&token, "rules")["rules"].take();
        assert_eq!(rules[0]["lost"], rules[0]["action"] == "message.burn");
        assert_eq!(rules[0]["over"], rules[0]["until"].is_string());
        desk["lost"].clone()
    };
    let rule = crate::consent::tests::rule;
    assert_eq!(lost(&rule("never", "message.post", "#proofs")), json!([]));
    let burn = rule("never", "message.burn", "#proofs");
    let told = json!([{
        "rule": "never message.burn to #proofs on studio",
        "decision": "never",
        "everywhere": false,
    }]);
    assert_eq!(lost(&burn), told);
    assert_eq!(lost(&format!("{burn}until = 2026-01-01\n")), json!([]));
}

#[test]
fn the_page_says_that_gate_does_not_run() {
    let site = Site::new();
    let token = site.enter();
    let gate = || site.told(&token, "accounts")["has_gate"].clone();
    assert_eq!(gate(), false);
    assert_eq!(site.told(&token, "sent")["gate"], false);
    std::fs::create_dir_all(site.page.places.component("gate")).unwrap();
    assert_eq!(gate(), true);
    assert_eq!(site.told(&token, "accounts")["offers"], Value::Null);
    for path in ["/api/sent", "/api/ledger"] {
        let reply = site.get(&token, path);
        assert!(reply.body.contains("not_running"), "{path}");
    }
}

#[test]
fn what_gate_did_is_told_latest_first() {
    let site = Site::beside(Near::default());
    std::fs::create_dir_all(site.page.places.component("gate")).unwrap();
    let token = site.enter();
    let told = site.told(&token, "ledger?call=12");
    let (latest, before) = (&told["entries"][0], &told["entries"][1]);
    assert_eq!((&latest["n"], &before["n"]), (&json!(8), &json!(7)));
    assert_eq!(
        (&latest["call"], &latest["words"]),
        (&json!("12"), &json!("why: <b>"))
    );
    assert_eq!(told["more"], true);
    let sent = site.told(&token, "sent");
    assert_eq!((&sent["gate"], &sent["calls"]), (&json!(true), &json!([])));
}

/// What the service was sent in the end, as Gate tells of it.
fn went_out(action: &Action, shows: &str) -> CallView {
    let now = Timestamp::now();
    CallView {
        call: Call {
            id: action.id.as_str().into(),
            caller: akasha_gate::Caller::Akasha,
            provenance: Provenance {
                who: Author::Ai,
                user: None,
                name: None,
                call: None,
                rewritten_by: Vec::new(),
            },
            service: "slack".into(),
            account: AccountRef {
                id: "1".into(),
                name: "studio".into(),
            },
            tool: action.tool.clone(),
            arguments: Value::Null,
            said: Said::default(),
            known: Some(Known {
                shows: Some(shows.into()),
                ..Known::default()
            }),
            claimed: Claimed::default(),
            earlier: None,
        },
        state: akasha_gate::State::Done {
            result: Value::Null,
            withheld: false,
        },
        round: 1,
        waits_for: None,
        notes: Vec::new(),
        created: now,
        updated: now,
    }
}

#[test]
fn what_was_sent_tells_what_stood_there_before_the_person_changed_it() {
    let (theirs, whole) = ("title: 1\nbody: Order 80 g.", "title: 1\nbody: Order 90 g.");
    let paper = |id: &str| Action {
        arguments: json!({ "title": id, "body": "Order 90 g." }),
        shows: Some(format!("title: {id}\nbody: Order 90 g.")),
        ..issue(id)
    };
    let sent = vec![
        went_out(&paper("1"), theirs),
        went_out(&paper("2"), "title: 2\nbody: Order 90 g."),
        went_out(&paper("3"), "title: 3\nbody: Order 90 g."),
        went_out(&paper("4"), "title: 4\nbody: Order 90 g."),
    ];
    let site = Site::beside(Near(Arc::default(), Arc::default(), sent));
    std::fs::create_dir_all(site.page.places.component("gate")).unwrap();
    ["1", "2", "3"].iter().for_each(|id| site.waits(&paper(id)));
    let (mut consent, now) = (site.consent(), Timestamp::now());
    consent.agree("1", 1, Some("Order 80 g."), now).unwrap();
    // The browser sends the text along whether it was changed or not.
    consent.agree("2", 1, Some("Order 90 g."), now).unwrap();
    consent.refuse("3", 1, now).unwrap();

    let token = site.enter();
    let told = site.told(&token, "sent")["calls"].take();
    assert_eq!(told[0]["text"], theirs);
    assert_eq!(told[0]["before"], whole, "whole, as the text is");
    for n in 1..4 {
        assert_eq!(told[n].get("before"), Some(&Value::Null), "{n}");
    }

    consent
        .forget(now + jiff::SignedDuration::from_hours(1))
        .unwrap();
    let told = site.told(&token, "sent")["calls"].take();
    assert_eq!(told[0]["before"], whole, "it is still to be sent");
    assert!(matches!(site.ask_again(&paper("1")), Told::Rewrite { .. }));
    consent
        .forget(now + jiff::SignedDuration::from_hours(1))
        .unwrap();
    let told = site.told(&token, "sent")["calls"].take();
    assert_eq!(told[0]["before"], Value::Null, "it was forgotten");
}

/// The page asks nobody for what a task is called: it was read a while ago.
#[test]
fn a_task_on_the_board_is_shown_as_it_was_read_last_and_leads_there() {
    let config = "models.secretary.kind = \"claude\"\ntasks.tracker = { kind = \"github-project\", account = \"github\", board = \"Studio\" }";
    let config = Config::parse(config).unwrap();
    let board = config.tasks.board().unwrap();
    let outside = Outside::default();
    outside.set_board(Some(board));
    let site = Site::beside(outside.clone());
    let items = ["https://github.example/1", "javascript:alert(1)"].map(|url| Item {
        id: url.into(),
        url: Some(url.into()),
        title: "never kept".into(),
        body: None,
        stage: Stage::NotStarted,
        takes_words: true,
        comments: Vec::new(),
        comments_more: false,
    });
    let now = Timestamp::now();
    let mut tasks = Tasks::open(&site.page.places.tasks()).unwrap();
    tasks.show_items_at(Some(board.place()));
    tasks.follow(&items, now, now).unwrap();
    let title = "Dry <the> proofs".to_owned();
    outside.note_read(board, HashMap::from([(1, title)]));

    let token = site.enter();
    let listed = site.told(&token, "tasks")["tasks"].clone();
    assert_eq!(listed[0]["title"], "Dry <the> proofs");
    assert_eq!(listed[1]["title"], "A task on the board");
    let one = site.told(&token, "tasks/1");
    assert_eq!(one["task"]["title"], "Dry <the> proofs");
    let link = json!({ "to": "https://github.example/1", "host": "github.example" });
    assert_eq!(one["link"], link);
    assert_eq!(site.told(&token, "tasks/2")["link"], Value::Null);

    outside.set_board(None);
    assert_eq!(site.told(&token, "tasks")["tasks"], json!([]));
}

#[test]
fn what_cannot_wait_is_named_with_its_reason_and_can_be_set_aside() {
    let site = Site::new();
    site.sets("reports.at = []");
    let token = site.enter();
    for (n, until) in [(1, "+5h"), (2, "+2h"), (3, "+15m"), (4, "+3d")] {
        let add = json!({ "title": "x", "why": "y", "next": "z" });
        site.tasks("add", add);
        let ask = json!({
            "task": format!("{n}@1"), "question": "Matte?", "until": until,
            "because": format!("Reason {n}"),
        });
        site.tasks("ask", ask);
    }
    let asked = |n: i64| {
        let task = site.tasks("show", json!({ "task": n.to_string() }));
        let id = task["task"]["asked"]["id"].as_str().unwrap();
        format!("question:{id}")
    };
    let urgent = || -> Vec<Value> {
        let told = site.told(&token, "briefs")["urgent"]["waits"].take();
        serde_json::from_value(told).unwrap()
    };
    let waits = |all: &[Value]| -> Vec<String> {
        let ids = all.iter().map(|one| one["wait"].as_str().unwrap().into());
        ids.collect()
    };
    let told = urgent();
    assert_eq!(
        waits(&told),
        [asked(3), asked(2), asked(1)],
        "the first over"
    );
    assert_eq!(told[0]["why"], "Reason 3");
    assert!(told[0]["due"].is_string() && told[0]["remind"].is_null());
    assert!(told[1]["remind"].is_string() && told[1]["again"] == false);

    let later = |ids: &[&str], why: &str| {
        let ids: String = ids.iter().map(|id| format!("&wait={id}")).collect();
        let form = format!("proof={}&why={why}{ids}", proof(&token));
        site.ask(HERE, &token, "/later", Some(&form)).status
    };
    let refused = later(&[&asked(2), &asked(3)], "put_off");
    assert!(!refused.is_success() && !refused.is_redirection());
    assert_eq!(urgent().len(), 3, "none of them where one cannot be");
    for (ids, why) in [(vec!["question:9.9"], "put_off"), (vec![], "can_wait")] {
        assert!(later(&ids, why).is_client_error());
    }
    assert!(later(&[&asked(1)], "never").is_client_error());

    assert!(later(&[&asked(2)], "put_off").is_redirection());
    assert!(later(&[&asked(1), &asked(3)], "can_wait").is_redirection());
    assert!(urgent().is_empty());
    let set_aside = site.told(&token, "briefs")["later"].take();
    let set_aside: Vec<Value> = serde_json::from_value(set_aside).unwrap();
    let why: Vec<&Value> = set_aside.iter().map(|one| &one["why"]).collect();
    assert_eq!(why, ["can_wait", "put_off", "can_wait"]);
    assert!(set_aside[1]["again"].is_string() && set_aside[0]["again"].is_null());
    let asking = site.desk(&token)["asking"].take();
    assert_eq!(asking.as_array().unwrap().len(), 4, "all can be answered");

    // Asked anew it is another question.
    let ask = json!({
        "task": "1@2", "question": "Gloss?", "until": "+5h", "because": "Reason 1",
    });
    site.tasks("ask", ask);
    assert_eq!(waits(&urgent()), [asked(1)]);
}
