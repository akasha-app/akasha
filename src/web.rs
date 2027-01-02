//! The page where the person sees what their secretary does and answers what
//! it asks. It keeps nothing but who may open it.

mod accounts;
mod ais;
mod api;
mod connect;
mod doors;
mod entrance;
mod front;
mod pages;
mod passkey;
mod request;

use crate::config::Config;
use crate::consent::{Consent, Flaws, Limits, Taken};
use crate::crew::Crew;
use crate::error::{Error, Result};
use crate::inbox::Inbox;
use crate::outside::{self, Beyond, Outside};
use crate::places::Places;
use crate::serve::{Event, Events};
use crate::tasks::{Moment, Tasks};
use crate::{erase, library, serve};
use axum::Router;
use axum::body::{Body, Bytes, HttpBody};
use axum::http::{self, HeaderMap, StatusCode, header};
use doors::{By, Doors, Passkey, digest, hex, proof, random, unhex};
use jiff::Timestamp;
use passkey::{Act, Answer, Expected};
use request::Form;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

/// The longest form that is read.
const LONGEST: usize = 4 << 20;

/// How long somebody is heard out who is refused whatever they send.
const COURTESY: Duration = Duration::from_secs(1);

/// How long the browser may take to ask the person for their passkey.
const PATIENCE: Duration = Duration::from_secs(300);

/// How long the names in the same rules count as looked up. The Desk is read
/// again every few seconds, and a name nobody knows is asked for at the service.
const CHECKED: Duration = Duration::from_secs(5 * 60);

/// How many questions for a passkey are open at once.
const ASKED: usize = 64;

/// Where the actions that wait are settled.
const ACTIONS: &str = "/actions";
/// Where what cannot wait is set aside.
const LATER: &str = "/later";

/// Where a browser is let in.
const LOGIN: &str = "/login";

/// Where the passkeys are registered and removed.
const DEVICES: &str = "/settings/devices";

/// Where the rule for one tool is made.
const TOOL: &str = "/accounts/tool";

/// What the form for a tool says where the tool is to pass.
const ALLOW: &str = "allow";

/// Whether an earlier answer of a passkey holds for this too. That is only for
/// a rule that lets something pass, and not for taking back one that forbids.
fn is_held(purpose: &str) -> bool {
    let mut words = purpose.split(' ');
    match words.next() {
        Some(ACTIONS) => true,
        Some(TOOL) => words.nth(1) == Some(ALLOW),
        _ => false,
    }
}

const COOKIE: &str = "akasha";

const JSON: &str = "application/json";

/// Gives a task the title of its item, which only the board and what was read
/// of it know.
fn with_title(task: &mut Value, titles: &HashMap<i64, String>) {
    if task["item"].is_object() && task["title"].is_null() {
        let title = task["id"].as_i64().and_then(|id| titles.get(&id));
        task["title"] = title.map_or("A task on the board", String::as_str).into();
    }
}

/// The tasks, with the titles of those whose items a board keeps.
struct Titled {
    tasks: Tasks,
    titles: HashMap<i64, String>,
}

impl Titled {
    fn ask(&mut self, op: &str, request: Value) -> Result<Value> {
        let Value::Object(request) = request else {
            return Err(Error::Malformed("a request is an object".into()));
        };
        let mut answer = self.tasks.handle(op, request, Moment::current)?;
        with_title(&mut answer["task"], &self.titles);
        for task in answer["tasks"].as_array_mut().into_iter().flatten() {
            with_title(task, &self.titles);
        }
        Ok(answer)
    }
}

/// Prints a code that opens the page once.
pub fn login(places: &Places) -> Result<Value> {
    with_code(places, Doors::new_code)
}

/// Removes every passkey, ends every login, and prints a code to begin anew.
pub fn forget_passkeys(places: &Places) -> Result<Value> {
    with_code(places, Doors::forget_passkeys)
}

fn with_code(
    places: &Places,
    issue: impl Fn(&Doors, Timestamp) -> Result<String>,
) -> Result<Value> {
    // First: a code nobody is told where to type is of no use.
    let config = Config::read(&places.config())?;
    let code = issue(&Doors::open(places)?, Timestamp::now())?;
    Ok(json!({
        "code": code,
        "url": format!("{}{LOGIN}", config.web.origin()),
        "minutes": doors::CODE / 60,
    }))
}

/// Serves the page for as long as it can be.
pub fn listen(outside: &Outside, places: &Places, events: &Events) {
    serve::keep_at("web", events, || {
        let config = Config::read(&places.config())?;
        let page = Arc::new(Page::new(outside, places, events));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            let address = (Ipv4Addr::LOCALHOST, config.web.port);
            let listener = tokio::net::TcpListener::bind(address).await?;
            let _ = events.send(Event::Works("web", None)).await;
            Ok(axum::serve(listener, app(page)).await?)
        })
    });
}

fn app(page: Arc<Page>) -> Router {
    Router::new().fallback(move |request| answer(page.clone(), request))
}

async fn answer(page: Arc<Page>, request: http::Request<Body>) -> http::Response<Body> {
    // Asked for each time: another Gate may run by now, or none.
    if entrance::leads_to_gate(request.uri().path()) {
        return match page.outside.paths() {
            Some(paths) => {
                let Ok(answered) = paths.oneshot(request).await;
                answered
            }
            None => {
                hear_out(request.into_body()).await;
                Reply::words(StatusCode::SERVICE_UNAVAILABLE, "Gate does not run").into_response()
            }
        };
    }
    let (parts, body) = request.into_parts();
    let answered = match read(body).await {
        // It asks databases and Gate, and waits for them.
        Some(body) => tokio::task::spawn_blocking(move || page.answer(&parts, &body)).await,
        None => Ok(Reply::words(StatusCode::PAYLOAD_TOO_LARGE, "Too long")),
    };
    let reply = answered.unwrap_or_else(|_| {
        Reply::words(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong")
    });
    reply.into_response()
}

/// What was sent, unless it is too long or breaks off.
async fn read(mut body: Body) -> Option<Vec<u8>> {
    let mut form = Vec::new();
    while let Some(part) = next(&mut body).await {
        let part = part.ok()?;
        if form.len() + part.len() > LONGEST {
            hear_out(body).await;
            return None;
        }
        form.extend_from_slice(&part);
    }
    Some(form)
}

/// Takes in what nobody wants and keeps none of it. A connection closed on
/// something unread is reset, and whoever sent it may not see the answer.
async fn hear_out(mut body: Body) {
    let all = async { while let Some(Ok(_)) = next(&mut body).await {} };
    let _ = tokio::time::timeout(COURTESY, all).await;
}

/// The next part of what is being sent.
async fn next(body: &mut Body) -> Option<std::result::Result<Bytes, axum::Error>> {
    let frame = std::future::poll_fn(|context| Pin::new(&mut *body).poll_frame(context)).await?;
    // What is no data is a trailer, which nobody here asks for.
    Some(frame.map(|frame| frame.into_data().unwrap_or_default()))
}

/// What a page answers with.
struct Reply {
    status: StatusCode,
    kind: &'static str,
    body: String,
    to: Option<String>,
    cookie: Option<String>,
    /// The other sites a form on the page may be answered by leading to.
    leads_to: Option<String>,
    /// For what stands in a page and shows what others wrote: what its scripts
    /// may do beside running.
    framed: Option<&'static str>,
    /// What names its content, for a browser that keeps it. All that is the
    /// person's has none, and is never kept.
    tag: Option<String>,
}

/// A frame shares nothing with the page it stands in, loads nothing of others
/// and reaches nothing, whatever the text in it comes to hold.
fn framed(may: &str) -> String {
    format!(
        "sandbox allow-scripts; default-src 'none'; script-src 'self'{may}; style-src 'self' 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'self'"
    )
}

impl Reply {
    fn new(status: StatusCode, kind: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            body: body.into(),
            to: None,
            cookie: None,
            leads_to: None,
            framed: None,
            tag: None,
        }
    }

    fn words(status: StatusCode, words: &str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", words)
    }

    fn json(value: &Value) -> Self {
        Self::new(StatusCode::OK, JSON, value.to_string())
    }

    fn go(to: &str) -> Self {
        Self {
            to: Some(to.into()),
            ..Self::words(StatusCode::SEE_OTHER, "")
        }
    }

    /// The same for a page drawn in the browser, which goes on by itself.
    /// `fetch` would follow a redirect and not tell where it led.
    fn into_json(self) -> Self {
        let told = match &self.to {
            Some(to) => json!({ "go": to }),
            None if self.kind == JSON => return self,
            None => json!({ "error": self.body }),
        };
        let status = match self.to {
            Some(_) => StatusCode::OK,
            None => self.status,
        };
        Self {
            status,
            cookie: self.cookie,
            ..Self::json(&told)
        }
    }

    fn into_response(self) -> http::Response<Body> {
        // A browser holds what a form is answered with to it as well.
        let forms = match self.leads_to {
            Some(sites) => format!("'self' {sites}"),
            None => "'self'".into(),
        };
        let policy = match self.framed {
            Some(may) => framed(may),
            None => format!(
                "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; form-action {forms}; base-uri 'none'; frame-ancestors 'none'{}",
                front::HOLDS
            ),
        };
        let mut response = http::Response::builder()
            .status(self.status)
            .header(header::CONTENT_TYPE, self.kind)
            .header(header::CONTENT_SECURITY_POLICY, policy)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .header(header::REFERRER_POLICY, "same-origin");
        response = match self.tag {
            Some(tag) => response
                .header(header::CACHE_CONTROL, "no-cache")
                .header(header::ETAG, tag),
            None => response.header(header::CACHE_CONTROL, "no-store"),
        };
        if let Some(to) = self.to {
            response = response.header(header::LOCATION, to);
        }
        if let Some(cookie) = self.cookie {
            response = response.header(header::SET_COOKIE, cookie);
        }
        let response = response.body(Body::from(self.body));
        response.unwrap_or_else(|_| http::Response::new(Body::empty()))
    }
}

/// The address the browser opened the page under.
#[derive(Clone, Debug, PartialEq)]
struct Address {
    origin: String,
    host: String,
}

impl Address {
    /// Nothing for an address that is not the page's: a foreign name that
    /// leads here would share what the browser keeps for that name.
    fn of(headers: &HeaderMap, config: &Config) -> Option<Self> {
        let asked = headers
            .get(header::HOST)?
            .to_str()
            .ok()?
            .to_ascii_lowercase();
        let published = config.web.origin();
        let name = |host: &str| match host.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name.to_owned(),
            _ => host.to_owned(),
        };
        let (_, host) = published.split_once("://")?;
        if asked == host {
            return Some(Self {
                host: name(host),
                origin: published,
            });
        }
        let here = ["localhost", "127.0.0.1"].map(|name| format!("{name}:{}", config.web.port));
        here.contains(&asked).then(|| Self {
            host: name(&asked),
            origin: format!("http://{asked}"),
        })
    }

    fn cookie(&self, token: &str, seconds: i64) -> String {
        // Safari keeps none that is marked so from http, even locally.
        let secure = match self.origin.starts_with("https:") {
            true => "; Secure",
            false => "",
        };
        // Lax, since the person comes here from a link in the chat.
        format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={seconds}{secure}")
    }
}

struct Page {
    places: Places,
    events: Events,
    outside: Box<dyn Beyond>,
    /// What the passkeys were asked to sign, each for one answer.
    challenges: Mutex<Vec<Challenge>>,
    checked: Mutex<Option<Checked>>,
    /// The program of Archive.
    archive: PathBuf,
}

/// What came of looking whether the names in the rules are known.
struct Checked {
    /// The rules and accounts it was about.
    about: String,
    at: Instant,
    flaws: Flaws,
}

struct Challenge {
    challenge: String,
    /// What the answer is good for. An answer that was given to open the page
    /// must not let anything out.
    purpose: String,
    /// The login it was asked in, if any.
    login: Option<String>,
    at: Instant,
}

/// One question of somebody who was let in.
struct Visit<'a> {
    page: &'a Page,
    config: Config,
    address: Address,
    token: String,
    query: Form,
    form: Form,
}

impl Page {
    fn new(outside: &Outside, places: &Places, events: &Events) -> Self {
        Self {
            places: places.clone(),
            events: events.clone(),
            outside: Box::new(outside.clone()),
            challenges: Mutex::default(),
            checked: Mutex::default(),
            archive: library::PROGRAM.into(),
        }
    }

    fn answer(&self, parts: &http::request::Parts, body: &[u8]) -> Reply {
        let accept = parts.headers.get(header::ACCEPT);
        let wants_json = accept.is_some_and(|kind| kind == JSON);
        match self.route(parts, body) {
            Ok(reply) if wants_json => reply.into_json(),
            // The browser shows it in place of the page that sent the form.
            Ok(reply) if reply.status == StatusCode::FORBIDDEN => {
                let told = json!({ "error": reply.body });
                failed(reply.status, told)
            }
            Ok(reply) => reply,
            Err(error) => {
                let status = match error {
                    Error::Unknown(_) => StatusCode::NOT_FOUND,
                    Error::Malformed(_) => StatusCode::BAD_REQUEST,
                    _ => StatusCode::INTERNAL_SERVER_ERROR,
                };
                let told = json!({ "error": error.to_string(), "code": error.code() });
                if wants_json || parts.uri.path().starts_with(api::UNDER) {
                    return Reply {
                        status,
                        ..Reply::json(&told)
                    };
                }
                failed(status, told)
            }
        }
    }

    fn route(&self, parts: &http::request::Parts, body: &[u8]) -> Result<Reply> {
        let path = parts.uri.path();
        let post = parts.method == http::Method::POST;
        // The page that tells what is wrong with the settings needs them too.
        if parts.method == http::Method::GET
            && let Some(file) = front::file(path)
        {
            let kept = parts.headers.get(header::IF_NONE_MATCH);
            let kept = kept.and_then(|tag| tag.to_str().ok());
            let is_same = kept.is_some() && kept == file.tag.as_deref();
            return Ok(match is_same {
                true => Reply {
                    status: StatusCode::NOT_MODIFIED,
                    body: String::new(),
                    ..file
                },
                false => file,
            });
        }
        let config = Config::read(&self.places.config())?;
        let Some(address) = Address::of(&parts.headers, &config) else {
            let words = "This page does not know the address it was opened under. Set it as `link` below `web` in config.toml, such as https://desk.example.ts.net, and restart `akasha serve`.";
            return Ok(Reply::words(StatusCode::MISDIRECTED_REQUEST, words));
        };
        if !post && parts.method != http::Method::GET {
            return Ok(Reply::words(StatusCode::METHOD_NOT_ALLOWED, "Not here"));
        }
        // Another site in the same browser can send a form here, but not
        // say that it came from here.
        let from = parts.headers.get(header::ORIGIN);
        if post && from.is_none_or(|from| from.as_bytes() != address.origin.as_bytes()) {
            return Ok(Reply::words(StatusCode::FORBIDDEN, "Not from this page"));
        }
        let form = Form::read(body);
        let query = Form::read(parts.uri.query().unwrap_or("").as_bytes());
        let token = cookie(&parts.headers);
        let doors = Doors::open(&self.places)?;
        let now = Timestamp::now();
        let token = match token {
            Some(token) if doors.lasts(&token, now)? => Some(token),
            _ => None,
        };
        match (post, path) {
            (false, LOGIN) => {
                return Ok(match token {
                    Some(_) => Reply::go(&self.after_login(query.get("asks"))),
                    None => front::index(config.language(), "", &Value::Null),
                });
            }
            (false, "/api/login") => {
                let keys = doors.passkeys()?;
                return Ok(Reply::json(&json!({
                    "passkey": keys.iter().any(|key| key.host == address.host),
                    "then": self.after_login(query.get("asks")),
                })));
            }
            (true, LOGIN) => {
                let code = form.get("code").unwrap_or("");
                return Ok(match doors.enter(code, now)? {
                    Some(token) if doors.is_invited(&token, now)? => {
                        self.let_in(&address, &token, DEVICES)
                    }
                    Some(token) => {
                        let to = self.after_login(form.get("asks"));
                        self.let_in(&address, &token, &to)
                    }
                    None => wrong_code(),
                });
            }
            (true, "/passkey/challenge") => {
                let purpose = form.get("purpose").unwrap_or("");
                if let Some(token) = token.as_ref().filter(|_| is_held(purpose))
                    && doors.holds(token, now)?
                {
                    return Ok(Reply::json(&json!({ "holds": true })));
                }
                return Ok(Reply::json(
                    &json!({ "challenge": self.challenge(purpose, token.as_deref()) }),
                ));
            }
            (true, "/passkey/login") => {
                let token = match self.recognizes(&doors, &address, &form, "")? {
                    true => doors.begin_by(form.get("id").unwrap_or(""), now)?,
                    false => None,
                };
                return Ok(
                    token.map_or_else(not_accepted, |token| self.let_in(&address, &token, "/"))
                );
            }
            _ => {}
        }
        let Some(token) = token else {
            if path.starts_with(api::UNDER) {
                let told = json!({ "error": "This browser is not logged in" });
                return Ok(Reply {
                    status: StatusCode::UNAUTHORIZED,
                    ..Reply::json(&told)
                });
            }
            let id = query.get("id").filter(|_| path == outside::ASKED_AT);
            return Ok(Reply::go(&match ais::asked(&*self.outside, id) {
                Some(id) => format!("{LOGIN}?asks={id}"),
                None => LOGIN.into(),
            }));
        };
        if post && form.get("proof") != Some(proof(&token).as_str()) {
            return Ok(Reply::words(StatusCode::FORBIDDEN, "Not from this page"));
        }
        let visit = Visit {
            page: self,
            config,
            address,
            token,
            query,
            form,
        };
        let reply = match post {
            true => visit.act(path, &doors, now)?,
            false => visit.show(path, &doors)?,
        };
        if post {
            let _ = self.events.blocking_send(Event::Changed);
        }
        Ok(reply)
    }

    /// Where the person wanted to go: to the question of another AI that led
    /// them here, or to the Desk.
    fn after_login(&self, asks: Option<&str>) -> String {
        let asks = ais::asked(&*self.outside, asks);
        asks.map_or("/".into(), |id| ais::question(&id))
    }

    fn let_in(&self, address: &Address, token: &str, to: &str) -> Reply {
        Reply {
            cookie: Some(address.cookie(token, doors::SESSION)),
            ..Reply::go(to)
        }
    }

    fn challenge(&self, purpose: &str, token: Option<&str>) -> String {
        let challenge = hex(&random::<32>());
        let mut open = self.challenges.lock().unwrap();
        open.retain(|one| one.at.elapsed() < PATIENCE);
        if open.len() >= ASKED {
            open.remove(0);
        }
        open.push(Challenge {
            challenge: challenge.clone(),
            purpose: digest(purpose),
            login: token.map(digest),
            at: Instant::now(),
        });
        challenge
    }

    /// Whether that was asked in this login, and still waits for its answer.
    fn asked_in(&self, token: &str, challenge: &str) -> bool {
        let login = Some(digest(token));
        let open = self.challenges.lock().unwrap();
        let asked = open.iter().find(|one| one.challenge == challenge);
        asked.is_some_and(|one| one.login == login)
    }

    /// The answer of a passkey with its counter, if this page asked for it to
    /// that purpose.
    fn heard(
        &self,
        address: &Address,
        form: &Form,
        act: Act,
        purpose: &str,
    ) -> Option<(Answer, u32)> {
        let challenge = form.get("challenge")?;
        {
            let mut open = self.challenges.lock().unwrap();
            open.retain(|one| one.at.elapsed() < PATIENCE);
            let at = open.iter().position(|one| one.challenge == challenge)?;
            if open.remove(at).purpose != digest(purpose) {
                return None;
            }
        }
        let answer = Answer {
            client_data: unhex(form.get("client_data")?)?,
            authenticator_data: unhex(form.get("authenticator_data")?)?,
        };
        let counter = answer.check(&Expected {
            act,
            challenge: &unhex(challenge)?,
            origin: &address.origin,
            host: &address.host,
        })?;
        Some((answer, counter))
    }

    /// Whether a registered passkey answered to that purpose.
    fn recognizes(
        &self,
        doors: &Doors,
        address: &Address,
        form: &Form,
        purpose: &str,
    ) -> Result<bool> {
        let Some((answer, counter)) = self.heard(address, form, Act::Get, purpose) else {
            return Ok(false);
        };
        let id = form.get("id").unwrap_or("");
        let signature = form.get("signature").and_then(unhex).unwrap_or_default();
        let known = doors.passkeys()?.into_iter().find(|key| key.id == id);
        let Some(key) = known.filter(|key| key.host == address.host) else {
            return Ok(false);
        };
        if !answer.signed(&key.key, &signature) || !passkey::advances(key.counter, counter) {
            return Ok(false);
        }
        doors.note_counter(&key.id, counter)
    }
}

/// The page that tells why there is no other. It is there also where the
/// settings cannot be read, so it goes by the browser.
fn failed(status: StatusCode, mut told: Value) -> Reply {
    told["status"] = status.as_u16().into();
    Reply {
        status,
        ..front::index(None, "", &json!({ "failed": told }))
    }
}

fn wrong_code() -> Reply {
    Reply::words(StatusCode::FORBIDDEN, "That code is wrong or over")
}

fn not_accepted() -> Reply {
    Reply::words(StatusCode::FORBIDDEN, "The passkey was not accepted")
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get_all(header::COOKIE).iter();
    let mut pairs = cookies
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='));
    pairs
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, token)| token.to_owned())
}

impl Visit<'_> {
    fn proof(&self) -> String {
        proof(&self.token)
    }

    fn consent(&self) -> Result<Consent> {
        Consent::open(&self.page.places, Limits::default())
    }

    /// Whether the person answered with a passkey for this very form. `what` it
    /// is about stands in the challenge, as the page computes it.
    fn is_signed(&self, doors: &Doors, path: &str, what: &str) -> Result<bool> {
        let purpose = format!("{path} {what}");
        self.page
            .recognizes(doors, &self.address, &self.form, &purpose)
    }

    /// Whether a rule may be made that lets something pass. The passkey answers
    /// for what was named, and that then holds for the next ones for a while,
    /// since one piece of work can need a rule for each tool and place.
    fn may_let_pass(&self, doors: &Doors, path: &str, what: &str, now: Timestamp) -> Result<bool> {
        let Some(challenge) = self.form.get("challenge") else {
            return doors.holds(&self.token, now);
        };
        let is_own = self.page.asked_in(&self.token, challenge);
        if !self.is_signed(doors, path, what)? {
            return Ok(false);
        }
        // One that was asked for in another login is good for what it names alone.
        let by = self.form.get("id").unwrap_or("");
        Ok(!is_own || doors.hold(by, &self.token, now)?)
    }

    /// What the person has to change in their rules.
    fn flaws(&self, consent: &mut Consent) -> Result<Flaws> {
        let known = consent.flaws(None)?;
        let is_read = known.stops.is_none();
        let Some(directory) = self.page.outside.directory().filter(|_| is_read) else {
            return Ok(known);
        };
        let accounts = directory.accounts().into_iter();
        let accounts: Vec<_> = accounts
            .map(|one| (one.name, one.connection, one.ended))
            .collect();
        let rules: Vec<_> = consent.rules_written()?;
        let about = digest(&format!("{accounts:?} {:?} {rules:?}", directory.ais()));
        {
            let checked = self.page.checked.lock().unwrap();
            let same = |one: &&Checked| one.about == about && one.at.elapsed() < CHECKED;
            if let Some(checked) = checked.as_ref().filter(same) {
                return Ok(checked.flaws.clone());
            }
        }
        // Nobody else waits for the service meanwhile.
        let flaws = consent.flaws(Some(&*directory))?;
        *self.page.checked.lock().unwrap() = Some(Checked {
            about,
            at: Instant::now(),
            flaws: flaws.clone(),
        });
        Ok(flaws)
    }

    fn inbox(&self) -> Result<Inbox> {
        Inbox::open(&self.page.places.inbox())
    }

    fn task(&self, op: &str, request: Value) -> Result<Value> {
        self.open_tasks()?.ask(op, request)
    }

    fn open_tasks(&self) -> Result<Titled> {
        let mut tasks = Tasks::open(&self.page.places.tasks())?;
        tasks.show_items_at(self.page.outside.place());
        Ok(Titled {
            tasks,
            titles: self.page.outside.titles(),
        })
    }

    /// Carries out what a form asks for.
    fn act(&self, path: &str, doors: &Doors, now: Timestamp) -> Result<Reply> {
        let wrong = || Error::Malformed("the form is not complete".into());
        let field = |name: &str| self.form.get(name).ok_or_else(wrong);
        let number = || field("item")?.parse::<i64>().map_err(|_| wrong());
        match path {
            ACTIONS => {
                let send = match field("do")? {
                    "send" => true,
                    "drop" => false,
                    _ => return Err(wrong()),
                };
                self.settle_actions(send, doors, now)
            }
            "/news" => {
                let mark = |name| self.form.get(name);
                self.consent()?.read_news(mark("rules"), mark("policy"))?;
                if let Some(n) = mark("forgotten").and_then(|n| n.parse().ok()) {
                    doors.read_forgotten(n)?;
                }
                Ok(Reply::go("/"))
            }
            LATER => self.set_aside(field("why")?, now),
            "/reports" => {
                let id = field("report")?.parse().map_err(|_| wrong())?;
                match field("do")? {
                    "read" => self.read_report(id, now),
                    "sooner" => self.wants_sooner(id, field("wait")?, now),
                    _ => Err(wrong()),
                }
            }
            // They let nothing pass, so the login is enough.
            "/settings/times" => self.set_times(field("version")?),
            "/rules" => self.drop_rule(field("at")?, field("rule")?, doors),
            // To be asked more often takes nothing but the login.
            "/rules/granted" => {
                let granted = field("granted")?.parse().map_err(|_| wrong())?;
                match self.consent()?.take_back(granted)? {
                    true => Ok(Reply::go("/rules")),
                    false => Err(Error::Unknown("consent any more")),
                }
            }
            "/tasks" => {
                let by = "person";
                if field("do")? == "read" {
                    self.read_outcome(&field("report")?.into())?;
                    return Ok(Reply::go("/"));
                }
                let task = field("task")?;
                match field("do")? {
                    "answer" => {
                        let (parts, answers) = (self.form.all("part"), self.form.all("answer"));
                        let answer = match parts.is_empty() {
                            true => {
                                json!({ "task": task, "answer": field("answer")?, "by": by })
                            }
                            false if parts.len() != answers.len() => return Err(wrong()),
                            false => {
                                let answers = parts.iter().zip(answers);
                                let answers = answers.map(
                                    |(part, answer)| json!({ "part": part, "answer": answer }),
                                );
                                let answers: Vec<Value> = answers.collect();
                                json!({ "task": task, "answers": answers, "by": by })
                            }
                        };
                        self.task("answer", answer)?;
                    }
                    "now" => {
                        self.task("edit", json!({ "task": task, "at": "now", "by": by }))?;
                    }
                    "drop" => {
                        self.task("drop", json!({ "task": task, "by": by }))?;
                    }
                    _ => return Err(wrong()),
                }
                let back = field("back").unwrap_or("/tasks");
                Ok(Reply::go(if back == "/" { "/" } else { "/tasks" }))
            }
            "/crew" => {
                let crew = Crew::open(&self.page.places)?;
                let id = |name| field(name)?.parse::<i64>().map_err(|_| wrong());
                let done = match field("do")? {
                    "drop" => crew.drop_errand(id("errand")?, now)?,
                    "stop" => crew.stop(id("errand")?, now)?,
                    "answer" => crew.answer(id("question")?, field("choice")?)?,
                    _ => return Err(wrong()),
                };
                match (done, field("run")) {
                    (false, _) => Err(Error::Unknown("errand or question any more")),
                    (true, Ok(run)) if run.parse::<i64>().is_ok() => {
                        Ok(Reply::go(&format!("/journal/{run}")))
                    }
                    (true, _) => Ok(Reply::go("/")),
                }
            }
            "/inbox" => {
                let (inbox, n) = (self.inbox()?, number()?);
                let done = match field("do")? {
                    "now" => inbox.look_now(n, now)?,
                    "needless" => inbox.comment(n, "This was not worth it.")?,
                    "missed" => {
                        inbox.comment(n, "The secretary should have been woken for this.")?
                    }
                    _ => return Err(wrong()),
                };
                match done {
                    true => Ok(Reply::go(&format!("/inbox/{n}"))),
                    false => Err(Error::Unknown("item, or it is already being looked at")),
                }
            }
            "/erase" => {
                let request = match field("do")? {
                    "find" => json!({ "find": field("text")? }),
                    _ => json!({ "ids": self.form.all("id") }),
                };
                let answer = erase::erase(&self.page.places, &request);
                // An action that waited may have ended with its texts.
                self.page.outside.look_again();
                Ok(Reply::json(&answer?))
            }
            "/passkey/register" => {
                let heard = self.page.heard(&self.address, &self.form, Act::Create, "");
                let key = unhex(field("key")?).filter(|key| passkey::is_key(key));
                let (Some((_, counter)), Some(key)) = (heard, key) else {
                    return Ok(not_accepted());
                };
                let new = Passkey {
                    id: field("id")?.to_owned(),
                    host: self.address.host.clone(),
                    key,
                    counter,
                    created: now,
                };
                // A login alone would let whoever sits at this browser in for
                // good. The first came with the code from the computer.
                let register = |by| doors.register(&new, by, &self.token, now);
                if register(By::First)? || register(By::Invite)? {
                    return Ok(Reply::go(DEVICES));
                }
                let by = self.form.under("by_");
                let known = (self.page).recognizes(doors, &self.address, &by, path)?;
                let id = by.get("id").unwrap_or("");
                Ok(match known && register(By::Passkey(id))? {
                    true => Reply::go(DEVICES),
                    false => not_accepted(),
                })
            }
            "/passkey/invite" => {
                if !self.is_signed(doors, path, "")? {
                    return Ok(not_accepted());
                }
                let code = doors.invite(field("id")?, &self.token, now)?;
                let Some(code) = code else {
                    return Ok(not_accepted());
                };
                let link = self.config.web.origin();
                let is_elsewhere = link != self.address.origin;
                Ok(Reply::json(&json!({
                    "code": code,
                    "minutes": doors::CODE / 60,
                    "link": is_elsewhere.then_some(link),
                })))
            }
            "/passkey/claim" => Ok(match doors.claim(field("code")?, &self.token, now)? {
                true => Reply::go(DEVICES),
                false => wrong_code(),
            }),
            "/passkey/remove" => {
                // Without any left, the next one would be the first again.
                let id = field("key")?;
                if !self.is_signed(doors, path, id)? {
                    return Ok(not_accepted());
                }
                doors.remove_passkey(id)?;
                Ok(Reply::go(DEVICES))
            }
            "/accounts/set-up" => self.set_up_gate(doors),
            "/accounts/connect" => self.connect_account(doors),
            "/accounts/rekey" => self.rekey_account(doors),
            "/accounts/sign-in" => self.sign_in_again(doors),
            "/accounts/disconnect" => self.disconnect_account(doors),
            "/accounts/believe" => self.believe_account(doors),
            "/accounts/describe" => self.describe_account(doors),
            TOOL => self.settle_tool(doors, now),
            "/ais/let-in" => self.let_ai_in(doors),
            "/ais/refuse" => self.refuse_ai(),
            "/ais/change" => self.change_ai(doors),
            "/ais/end" => self.end_ai(),
            "/leave" => {
                match field("do")? {
                    "all" => doors.leave_all()?,
                    _ => doors.leave(&self.token)?,
                }
                Ok(Reply {
                    cookie: Some(self.address.cookie("", 0)),
                    ..Reply::go(LOGIN)
                })
            }
            _ => Err(Error::Unknown("page")),
        }
    }

    /// Sends or drops the actions that are named, each as the person saw it.
    fn settle_actions(&self, send: bool, doors: &Doors, now: Timestamp) -> Result<Reply> {
        let named = self.form.all("ref");
        let again = self.form.get("again").filter(|_| send);
        if again.is_some() && !self.may_let_pass(doors, ACTIONS, &named.join(" "), now)? {
            return Ok(not_accepted());
        }
        let mut consent = self.consent()?;
        // Each by itself, so that one that fails keeps back no other.
        let settled: Vec<Result<Taken>> = named
            .iter()
            .map(|reference| self.settle_action(&mut consent, reference, send, again, now))
            .collect();
        let settled: Result<Vec<Taken>> = settled.into_iter().collect();
        self.page.outside.look_again();
        match settled?.iter().all(|taken| *taken == Taken::Yes) {
            true => Ok(Reply::go("/")),
            false => Err(Error::Unknown("action, or it changed meanwhile")),
        }
    }

    fn settle_action(
        &self,
        consent: &mut Consent,
        reference: &str,
        send: bool,
        again: Option<&str>,
        now: Timestamp,
    ) -> Result<Taken> {
        let named = reference.rsplit_once('@');
        let named = named.and_then(|(id, round)| Some((id, round.parse::<u32>().ok()?)));
        let (id, round) = named.ok_or(Error::Unknown("action"))?;
        if !send {
            return consent.refuse(id, round, now);
        }
        let asked = consent.asked(id)?.ok_or(Error::Unknown("action"))?;
        if asked.round != round {
            return Ok(Taken::Stale);
        }
        if let Some(how_long) = again {
            let directory = self.page.outside.directory();
            let directory = directory.ok_or_else(outside::not_running)?;
            // First: where that is not possible, nothing is sent, and the
            // person decides again.
            if how_long == "task" {
                consent.allow_for_task(id, pages::PER_DAY, &*directory, now)?;
            } else {
                consent.allow_always(id, pages::PER_DAY, None, &*directory, now)?;
            }
        }
        // Browsers send every end of a line as two characters.
        let plain = |text: &str| text.replace("\r\n", "\n");
        let there = asked.action.text().map(plain);
        let text = self.form.get(&format!("text:{reference}")).map(plain);
        let text = text.filter(|text| Some(text) != there.as_ref());
        consent.agree(id, round, text.as_deref(), now)
    }

    /// Takes a rule back, if it is still the one the person saw there.
    fn drop_rule(&self, at: &str, seen: &str, doors: &Doors) -> Result<Reply> {
        if !self.is_signed(doors, "/rules", seen)? {
            return Ok(not_accepted());
        }
        let mut consent = self.consent()?;
        let mut rules = consent.rules_written()?.into_iter().enumerate();
        let rule = rules.find(|(place, rule)| place.to_string() == at && rule.describe() == seen);
        match rule {
            Some((at, rule)) if consent.drop_rule(at, &rule)? => Ok(Reply::go("/rules")),
            _ => Err(Error::Unknown("rule, or the rules changed meanwhile")),
        }
    }
}

#[cfg(test)]
mod tests;
