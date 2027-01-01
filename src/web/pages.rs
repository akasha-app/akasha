//! What each page shows.

use super::doors::{self, Doors};
use super::html::{Html, html};
use super::{Reply, Visit, ais, version, with_title};
use crate::changed::{Changed, host};
use crate::config::Role;
use crate::consent::{self, Consent, Decision, News};
use crate::crew::{Asked, Crew, Errand, Stage};
use crate::error::{Error, Result};
use crate::folders::{self, WITH_REFERENCES};
use crate::inbox::{Decided, Inbox, Item, State};
use crate::journal::{Entry, Journal, Kind, shown_words};
use crate::outside::{self, ASKED_AT};
use crate::records::{Job, Outcome, Records};
use crate::status::{self, about, explain, what_waits};
use crate::tasks::Tasks;
use crate::triage;
use crate::wake::Waiting;
use akasha_gate::Ai;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

/// How often a day a target is not asked about after the person said so.
pub const PER_DAY: u32 = 20;

pub const LISTED: u32 = 50;
/// How many entries of its history the page of a task shows.
const HISTORY: usize = 200;
/// How much of an item a list shows.
const EXCERPT: usize = 280;

const PAGES: [(&str, &str); 7] = [
    ("/", "Desk"),
    ("/now", "Now"),
    ("/inbox", "Inbox"),
    ("/tasks", "Tasks"),
    ("/journal", "Journal"),
    ("/sent", "Sent"),
    ("/settings", "Settings"),
];

fn document(title: &str, nav: Html, main: Html) -> Html {
    html!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{} · Akasha</title><link rel="stylesheet" href="/style.css">
<script src="/page.js" defer></script></head>
<body><header><strong>Akasha</strong>{}</header>{}</body></html>"#,
        title,
        nav,
        main
    )
}

/// How a page goes on by itself.
#[derive(Clone, Copy, PartialEq)]
pub enum Kept {
    Still,
    Live,
    /// Live, and it stays at its end.
    Followed,
}

/// `asks` is the question of an AI the person came with, which they are led to
/// next.
pub fn login(passkeys: bool, wrong: bool, asks: Option<&str>) -> Html {
    let wrong = match wrong {
        true => html!(r#"<p class="alarm" role="alert">That code is wrong or over.</p>"#),
        false => Html::none(),
    };
    let passkey = match passkeys {
        true => html!(
            r#"<p><button class="main" id="passkey-login" type="button" data-then="{}">Open with a passkey</button>
            <span id="passkey-says" class="alarm" role="alert"></span></p>"#,
            asks.map_or_else(|| "/".to_owned(), ais::question)
        ),
        false => Html::none(),
    };
    let asks = match asks {
        Some(id) => html!(r#"<input type="hidden" name="asks" value="{}">"#, id),
        None => Html::none(),
    };
    let main = html!(
        r#"<main><h1>Open the page</h1>{}{}<form method="post" action="/login" class="sheet">{}
        <label for="code">Code</label>
        <input type="text" id="code" name="code" autocomplete="one-time-code" autocapitalize="characters" required>
        <p class="faint">Run <code>akasha web login</code> on the computer Akasha runs on. If every passkey is lost, <code>akasha web login --forget-passkeys</code> begins anew.</p>
        <button>Open</button></form></main>"#,
        wrong,
        passkey,
        asks
    );
    document("Login", Html::none(), main)
}

pub fn failed(why: &str) -> Html {
    let main = html!(
        r#"<main><h1>That did not work</h1><p class="sheet">{}</p><p><a href="/">Back to the Desk</a></p></main>"#,
        why
    );
    document("Failed", Html::none(), main)
}

/// The page that finds and removes texts, with what an earlier step said.
pub fn erase(visit: &Visit, answer: Option<&Value>) -> Html {
    let list = |name: &str| {
        let names = answer.and_then(|answer| answer[name].as_array());
        names.cloned().unwrap_or_default()
    };
    let found = match answer.and_then(|answer| answer["items"].as_array()) {
        None => Html::none(),
        Some(items) if items.is_empty() => html!("<p>Nothing holds it.</p>"),
        Some(items) => {
            let boxes: Html = items
                .iter()
                .filter_map(|item| item["id"].as_str())
                .map(|id| html!(
                    r#"<li><label><input type="checkbox" name="id" value="{}" checked> {}</label></li>"#,
                    id,
                    id
                ))
                .collect();
            html!(
                r#"<form method="post" action="/erase" class="sheet">{}<ul class="list">{}</ul>
                <button name="do" value="remove">Remove the marked for good</button></form>"#,
                visit.hidden(),
                boxes
            )
        }
    };
    let lines = |title: &'static str, names: Vec<Value>| match names.is_empty() {
        true => Html::none(),
        false => {
            let names = names
                .iter()
                .map(|name| html!("<li>{}</li>", name.as_str().unwrap_or("")));
            html!("<h2>{}</h2><ul>{}</ul>", title, names.collect::<Html>())
        }
    };
    let unreached = answer.and_then(|answer| answer["unreached"].as_object());
    let unreached = unreached.into_iter().flatten();
    let unreached = unreached.map(|(name, code)| format!("{name}: {}", word(code)).into());
    let main = html!(
        r#"<p>This removes for good what must not be kept, from the Inbox, the Tasks, the errands, the Journal, what was asked before something went outside and what the agent left, and has Cortex, Archive and Gate erase it from what they hold. An action that waits for you and holds it does not happen.</p>
        <form method="post" action="/erase" class="sheet">{}<label for="text">Text to find</label>
        <input type="text" id="text" name="text" autocomplete="off" required>
        <p><button name="do" value="find">Find</button></p></form>{}{}{}{}{}{}"#,
        visit.hidden(),
        found,
        lines("Removed", list("erased")),
        lines(
            "Still needed for a call under way. Remove them once it is over",
            list("under_way")
        ),
        lines("Not found", list("unknown")),
        lines(
            "These sources still say it. Change them first",
            list("still_in")
        ),
        lines(
            "Not reached. What they hold stays there",
            unreached.collect()
        ),
    );
    visit.frame("Erase", "/settings", Kept::Still, main)
}

pub fn time(at: Timestamp) -> String {
    let at = at.to_zoned_datetime(TimeZone::system());
    let today = jiff::ZonedDateTime::now().date() == at.date();
    let form = if today { "%H:%M" } else { "%b %-d %H:%M" };
    at.strftime(form).to_string()
}

fn word(value: &Value) -> &str {
    value.as_str().unwrap_or("")
}

fn told_time(value: &Value) -> String {
    word(value).parse().map(time).unwrap_or_default()
}

fn excerpt(text: &str) -> String {
    match text.char_indices().nth(EXCERPT) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.into(),
    }
}

/// The characters that change what a text says without being seen in it.
fn unseen(text: &str) -> Vec<String> {
    let hidden = text.chars().filter(|c| consent::is_unseen(*c));
    let found: std::collections::BTreeSet<char> = hidden.collect();
    found
        .into_iter()
        .map(|c| format!("U+{:04X}", u32::from(c)))
        .collect()
}

/// A value of Gate in words, such as where an action goes.
pub fn words(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Object(map) if map.get("name").is_some_and(Value::is_string) => {
            word(&map["name"]).to_owned()
        }
        Value::Object(map) => {
            let pairs = map
                .iter()
                .filter(|(_, value)| !matches!(value, Value::Null | Value::Bool(false)));
            let pairs = pairs.map(|(name, value)| format!("{name}: {}", words(value)));
            pairs.collect::<Vec<_>>().join(", ")
        }
        Value::Array(values) => values.iter().map(words).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// Who can see an action.
fn reach(value: &Value) -> String {
    let count = |name: &str| value[name].as_u64().unwrap_or(0);
    let counted = |n: u64, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    let kind = value["kind"].as_str().map(String::from);
    let public = (value["public"] == true).then(|| "anybody can see it".into());
    let parts = [
        kind,
        public,
        counted(count("people"), "person", "people"),
        counted(count("outside"), "from outside", "from outside"),
        counted(count("apps"), "app", "apps"),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Why the person is asked, by the code of it.
fn why_asked(code: &str) -> &'static str {
    match code {
        "rule" => "One of your rules says that you are asked.",
        "model" => "The model did not let it pass.",
        "not_judged" => "The model did not decide in time.",
        "unheard" => "What was said before could not be read yet, so the model was not asked.",
        "another_ai" => "Another AI asks for it, and no rule of yours allows that.",
        "unknown" => "Nobody could tell what this action does.",
        "may_have_happened" => {
            "The same was tried before, and nobody can tell whether it happened. Look there first."
        }
        "it_changed" => "It changed since it was agreed to, or more people would see it now.",
        _ => "",
    }
}

/// What could not be found out about an action, by the name of it.
fn not_known(name: &str) -> &str {
    match name {
        "only_reads" => "whether it changes anything",
        "reaches_others" => "whether others learn of it",
        "can_be_undone" => "whether it can be undone",
        "target" => "what it is done to",
        "within" => "where that lies",
        "reach" => "who can see it",
        "as" => "in whose name it goes out",
        "notifies" => "who is notified",
        other => other,
    }
}

impl Visit<'_> {
    pub(super) fn show(&self, path: &str, doors: &Doors) -> Result<Reply> {
        match path {
            "/accounts/connect" => return self.connect_page(doors),
            ASKED_AT => return self.ask_page(doors),
            ais::AIS => return self.ais_page(doors),
            _ => {}
        }
        let (page, id) = match path[1..].split_once('/') {
            Some((page, id)) => (page, Some(id)),
            None => (&path[1..], None),
        };
        let id = id.map(|id| id.parse::<i64>().map_err(|_| Error::Unknown("page")));
        let page = match (page, id.transpose()?) {
            ("", None) => self.desk(doors),
            ("now", None) => self.now(),
            ("inbox", None) => self.items(),
            ("inbox", Some(n)) => self.item(n),
            ("tasks", None) => self.tasks(),
            ("tasks", Some(task)) => self.one_task(task),
            ("journal", None) => self.runs(),
            ("journal", Some(run)) => self.run(run),
            ("sent", None) => self.sent(),
            ("ledger", None) => self.ledger(),
            ("settings", None) => self.settings(doors),
            ("erase", None) => Ok(erase(self, None)),
            _ => Err(Error::Unknown("page")),
        };
        page.map(Reply::page)
    }

    pub(super) fn hidden(&self) -> Html {
        html!(
            r#"<input type="hidden" name="proof" value="{}">"#,
            self.proof()
        )
    }

    pub(super) fn frame(&self, title: &str, at: &str, kept: Kept, main: Html) -> Html {
        let links = PAGES.iter().map(|&(path, name)| match path == at {
            true => html!(r#"<a href="{}" aria-current="page">{}</a>"#, path, name),
            false => html!(r#"<a href="{}">{}</a>"#, path, name),
        });
        let nav = html!("<nav>{}</nav>", links.collect::<Html>());
        let main = html!("<h1>{}</h1>{}", title, main).into_string();
        let version = version(&main);
        let main = Html::made(main);
        let main = match kept {
            Kept::Still => html!("<main>{}</main>", main),
            Kept::Live => html!(
                r#"<main data-live data-version="{}">{}</main>"#,
                version,
                main
            ),
            Kept::Followed => html!(
                r#"<main data-live data-follow data-version="{}">{}</main>"#,
                version,
                main
            ),
        };
        document(title, nav, main)
    }

    /// Whether a passkey can be asked for under this address.
    pub(super) fn has_passkey(&self, doors: &Doors) -> Result<bool> {
        let keys = doors.passkeys()?;
        Ok(keys.iter().any(|key| key.host == self.address.host))
    }

    fn desk(&self, doors: &Doors) -> Result<Html> {
        let mut consent = self.consent()?;
        consent.tidy(Timestamp::now())?;
        let actions = consent.pending(consent::State::Waiting)?;
        let passkey = self.has_passkey(doors)?;
        let report = status::report(&self.page.places);
        let outside = report
            .as_ref()
            .and_then(|report| report.problems.get(outside::PART))
            .map(|code| {
                let words = status::trouble(outside::PART, code);
                html!(r#"<p class="alarm">{}</p>"#, words)
            });
        let asking = self.task("list", json!({ "state": "asking" }))?;
        let asking = asking["tasks"].as_array().cloned().unwrap_or_default();
        let mut reported = Tasks::open(&self.page.places.tasks())?.unread(Timestamp::now())?;
        let titles = self.page.outside.titles();
        for task in &mut reported {
            with_title(task, &titles);
        }
        let reports: Vec<Html> = reported
            .iter()
            .flat_map(|task| {
                let unread = task["unread"].as_array().into_iter().flatten();
                unread.map(|report| self.report(task, report))
            })
            .collect();
        let crew = Crew::open(&self.page.places)?;
        let errands = crew.open_ones()?;
        let held = report.map(|report| held(&report.waiting, &errands));
        let mut crews = Vec::new();
        for asked in crew.questions()? {
            let errand = errands.iter().find(|one| one.id == asked.errand);
            crews.extend(errand.map(|errand| self.asked(errand, &asked)));
        }
        let together = match actions.len() {
            0 | 1 => Html::none(),
            _ => html!(
                r#"<form method="post" action="/actions" id="together" class="row">{}
                <button name="do" value="send">Send the marked</button>
                <button name="do" value="drop">Drop the marked</button></form>"#,
                self.hidden()
            ),
        };
        let flaws = self.flaws(&mut consent)?;
        let lost = lost(&flaws.lost, &mut consent)?;
        let news = consent.news()?;
        let several = actions.len() > 1;
        let signed_out = self.signed_out(doors, &consent.signed_out()?)?;
        let none_waits =
            signed_out.is_empty() && actions.is_empty() && asking.is_empty() && crews.is_empty();
        let forgotten = doors.forgotten()?;
        let is_read = news.rules.is_none() && news.policy.is_none() && forgotten.is_empty();
        let nothing = match none_waits && reports.is_empty() && is_read {
            true => html!("<p>Nothing waits for you.</p>"),
            false => Html::none(),
        };
        let main = html!(
            "{}{}{}{}{}{}{}{}{}{}{}{}",
            outside.unwrap_or_else(Html::none),
            flaws.stops.map_or_else(Html::none, mended),
            lost,
            self.news(news, &forgotten),
            nothing,
            signed_out.into_iter().collect::<Html>(),
            actions
                .iter()
                .map(|action| self.action(action, several, passkey))
                .collect::<Html>(),
            together,
            crews.into_iter().collect::<Html>(),
            asking
                .iter()
                .map(|task| self.question(task, "/"))
                .collect::<Html>(),
            reports.into_iter().collect::<Html>(),
            held.unwrap_or_else(Html::none),
        );
        Ok(self.frame("Desk", "/", Kept::Live, main))
    }

    /// What changed in the person's limits and in who may open the page, until
    /// they have read it.
    fn news(&self, news: News, forgotten: &[(i64, Timestamp)]) -> Html {
        let mark = |name: &'static str, mark: String| {
            html!(r#"<input type="hidden" name="{}" value="{}">"#, name, mark)
        };
        let rules = news.rules.map(|(at, rules)| {
            let lines = rules
                .iter()
                .map(|rule| html!("<li>{}</li>", rule.describe()));
            html!(
                "<p>Your rules changed. These hold now:</p>{}{}",
                list(lines, "No rules."),
                mark("rules", at)
            )
        });
        let policy = news.policy.map(|at| {
            html!(
                r#"<p>Your <a href="/settings#rules">policy</a> changed.</p>{}"#,
                mark("policy", at)
            )
        });
        let passkeys = forgotten.last().map(|(last, _)| {
            let times = forgotten.iter();
            let times = times.map(|(_, at)| html!("<li><time>{}</time></li>", time(*at)));
            html!(
                r#"<p class="alarm">All passkeys were removed and every login ended, on the computer Akasha runs on. If that was not you, somebody or some program there did it.</p>{}{}"#,
                list(times, ""),
                mark("forgotten", last.to_string())
            )
        });
        let told = passkeys.into_iter().chain(rules).chain(policy);
        let told: Vec<Html> = told.collect();
        match told.is_empty() {
            true => Html::none(),
            false => html!(
                r#"<form method="post" action="/news" class="sheet">{}{}<div class="row"><button>Read</button></div></form>"#,
                self.hidden(),
                told.into_iter().collect::<Html>()
            ),
        }
    }

    fn action(&self, action: &Value, several: bool, passkey: bool) -> Html {
        let reference = format!("{}@{}", word(&action["id"]), action["round"]);
        let reference = reference.as_str();
        let shows = word(&action["shows"]);
        let mark = match several {
            true => html!(
                r#"<label class="faint"><input type="checkbox" name="ref" value="{}" form="together"> Mark</label>"#,
                reference
            ),
            false => Html::none(),
        };
        let own = action["text"].as_str();
        let whole = match own {
            Some(text) if text == shows => Html::none(),
            _ if action["changed"] == true => html!(
                "<pre>{}</pre><p>Your own text goes out in the place of the one above:</p>",
                shows
            ),
            _ => html!("<pre>{}</pre>", shows),
        };
        let text = own.map_or_else(Html::none, |text| {
            html!(
                r#"<textarea name="text" aria-label="The text as it will be sent">{}</textarea>"#,
                // A browser drops the first end of a line in there.
                format!("\n{text}")
            )
        });
        let text = html!("{}{}", whole, text);
        let said = action["words"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|words| {
                html!(
                    r#"<blockquote>{}</blockquote><p class="faint">You, {}</p>"#,
                    word(&words["text"]),
                    told_time(&words["at"])
                )
            });
        let said = match said.collect::<Html>().into_string() {
            said if said.is_empty() => {
                html!(r#"<p class="faint">It rests on none of your words.</p>"#)
            }
            said => Html::made(said),
        };
        let asked = match (word(&action["doubt"]), why_asked(word(&action["why"]))) {
            ("", "") => Html::none(),
            ("", why) => html!("<p>{}</p>", why),
            (doubt, why) => html!("<p>{} It says: <q>{}</q></p>", why, doubt),
        };
        let caller = match action["caller"]["is"] == "ai" {
            true => html!(
                "<p>Another AI asks for this. It calls itself <q>{}</q>.</p>",
                word(&action["caller"]["name"])
            ),
            false => Html::none(),
        };
        let unknown = action["unknown"].as_array().into_iter().flatten();
        let unknown: Vec<&str> = unknown.map(word).map(not_known).collect();
        let unknown = match unknown.is_empty() {
            true => Html::none(),
            false => html!(
                r#"<p class="alarm">Nobody could find out {}.</p>"#,
                unknown.join(", ")
            ),
        };
        let reason = match word(&action["reason"]) {
            "" => Html::none(),
            reason => html!("<p>The reason it gives: <q>{}</q></p>", reason),
        };
        let summary = match word(&action["summary"]) {
            "" => Html::none(),
            summary => html!("<p>{}</p>", summary),
        };
        let name = match action["as"] == "person" {
            true => html!("<p>It goes out in your name. Others take it for yours.</p>"),
            false => Html::none(),
        };
        let notified = action["notifies"].as_array().into_iter().flatten();
        let notified: Vec<&str> = notified.filter_map(Value::as_str).collect();
        let notified = match notified.is_empty() {
            true => Html::none(),
            false => html!("<p>It also reaches {}.</p>", notified.join(", ")),
        };
        let claimed = match action["claims_to_read"] == true {
            true => html!(
                r#"<p>The service says that it only reads. Nobody checked that. Whether you go by it is set for each account, <a href="/settings#accounts">under Settings</a>.</p>"#
            ),
            false => Html::none(),
        };
        let meanwhile = match action["task"].as_i64().filter(|_| passkey) {
            Some(task) => html!(
                r#"<label><input type="checkbox" name="again" value="task"> Do not ask about the like until task {} ends, up to {} a day</label>"#,
                task,
                i64::from(PER_DAY)
            ),
            None => Html::none(),
        };
        let again = match (passkey, action["target"].is_null()) {
            (true, true) => html!(
                r#"<label><input type="checkbox" name="again" value="1"> Do not ask about {} again, whatever it does and wherever, up to {} a day. Nobody knows what it is done to, so this cannot be narrowed to one place.</label>"#,
                word(&action["action"]),
                i64::from(PER_DAY)
            ),
            (true, false) => html!(
                r#"<label><input type="checkbox" name="again" value="1"> Do not ask about {} to {} again, whatever it does there, up to {} a day</label>"#,
                word(&action["action"]),
                words(&action["target"]),
                i64::from(PER_DAY)
            ),
            (false, _) => html!(
                r#"<span class="faint">To stop being asked about the like, <a href="/settings#passkeys">register this device</a>.</span>"#
            ),
        };
        let again = html!("{}{}", meanwhile, again);
        let to = match words(&action["target"]) {
            nowhere if nowhere.is_empty() => nowhere,
            there => format!(" to {there}"),
        };
        let unseen = hidden_characters(&format!("{shows}{}", own.unwrap_or_default()));
        let earlier = match action["class"] == "final" {
            true => html!(r#"<p class="alarm">This cannot be undone.</p>"#),
            false => Html::none(),
        };
        html!(
            r#"<form method="post" action="/actions" class="action sheet" data-signs="{}">{}<input type="hidden" name="ref" value="{}">
            <div class="ends"><h3>{}{}</h3>{}</div>
            <p class="faint">{} · {} · waits since {}</p>{}{}{}{}{}{}{}{}{}{}{}{}
            <div class="row"><button class="main" name="do" value="send">Send</button>
            <button name="do" value="drop">Drop</button>{}</div><span class="says alarm" role="alert"></span></form>"#,
            reference,
            self.hidden(),
            reference,
            word(&action["action"]),
            to,
            mark,
            word(&action["account"]),
            reach(&action["reach"]),
            told_time(&action["created"]),
            summary,
            caller,
            name,
            notified,
            unknown,
            claimed,
            earlier,
            text,
            unseen,
            said,
            asked,
            reason,
            again
        )
    }

    /// What the crew asks in the middle of its work.
    fn asked(&self, errand: &Errand, asked: &Asked) -> Html {
        let choices = asked.question.options.iter().map(|choice| {
            html!(
                r#"<button name="choice" value="{}">{}</button> "#,
                choice.id.as_str(),
                choice.name.as_str()
            )
        });
        let run = errand.run.unwrap_or_default();
        html!(
            r#"<form method="post" action="/crew" class="sheet">{}<input type="hidden" name="do" value="answer">
            <input type="hidden" name="question" value="{}">
            <h3>The crew asks, in <a href="/journal/{}">errand {}</a></h3><p class="said">{}</p>{}
            <details id="question-{}"><summary>All it said</summary><pre>{}</pre></details>
            <p class="faint">In {} · waits since {}</p><div class="row">{}</div></form>"#,
            self.hidden(),
            asked.id,
            run,
            errand.id,
            asked.question.what.as_str(),
            hidden_characters(&format!("{}{}", asked.question.what, asked.question.detail)),
            asked.id,
            asked.question.detail.as_str(),
            errand.wish.folder.as_str(),
            time(asked.at),
            choices.collect::<Html>()
        )
    }

    fn question(&self, task: &Value, back: &'static str) -> Html {
        html!(
            r#"<form method="post" action="/tasks" class="sheet">{}<input type="hidden" name="task" value="{}">
            <input type="hidden" name="back" value="{}">
            <h3><a href="/tasks/{}">{}</a></h3><p class="said">{}</p>
            <textarea name="answer" aria-label="Answer" required></textarea>
            <div class="row"><button class="main" name="do" value="answer">Answer</button>
            <button name="do" value="drop" formnovalidate>Drop the task</button></div></form>"#,
            self.hidden(),
            word(&task["ref"]),
            back,
            task["id"].as_i64().unwrap_or(0),
            word(&task["title"]),
            word(&task["question"])
        )
    }

    /// What came of work that has ended.
    fn report(&self, task: &Value, report: &Value) -> Html {
        html!(
            r#"<form method="post" action="/tasks" class="sheet">{}<input type="hidden" name="report" value="{}">
            <div class="ends"><h3><a href="/tasks/{}">{}</a></h3><span class="faint">Done, {}</span></div>
            <div class="said">{}</div>
            <div class="row"><button name="do" value="read">I have read it</button></div></form>"#,
            self.hidden(),
            word(&report["id"]),
            task["id"].as_i64().unwrap_or(0),
            word(&task["title"]),
            told_time(&report["at"]),
            word(&report["text"])
        )
    }

    fn now(&self) -> Result<Html> {
        let status = status::status(&self.page.places)?;
        let serving = match status.serving {
            Some(since) => html!("<p>Akasha runs since {}.</p>", time(since)),
            None => html!(r#"<p class="alarm">Akasha does not run, so nothing starts.</p>"#),
        };
        let problems = status
            .problems
            .iter()
            .map(|(what, code)| html!(r#"<p class="alarm">{}</p>"#, status::trouble(what, code)));
        let running = status.running.iter().map(|run| {
            html!(
                r#"<li><a href="/journal/{}">Run {}</a> for {}, since {}</li>"#,
                run.run,
                run.run,
                about(&run.job),
                time(run.started)
            )
        });
        let questions = match status.questions {
            None | Some(0) => None,
            Some(1) => Some("1 question".to_owned()),
            Some(n) => Some(format!("{n} questions")),
        };
        let questions = questions
            .map(|words| html!(r#"<li>{} for you on <a href="/">the Desk</a></li>"#, words));
        let waiting = status.waiting.iter().map(|waiting| {
            let until = waiting.until.map(|at| format!(", until {}", time(at)));
            html!(
                "<li>{}, {}{}</li>",
                what_waits(waiting),
                waiting.why.map_or("", explain),
                until.unwrap_or_default()
            )
        });
        let today = status.today.iter().map(|(role, today)| {
            let used = match today.limit {
                Some(limit) => format!("{} of {limit}", today.used),
                None => today.used.to_string(),
            };
            html!("<li>{}: {}</li>", *role, used)
        });
        let spent = status.usage.iter().flat_map(|(whose, spent)| {
            spent.usage.limits.iter().map(move |limit| {
                let until = limit.resets.map(|at| format!(", until {}", time(at)));
                let words = format!(
                    "{whose}: {}% of a window spent{}, as read at {}; held back past {}%",
                    limit.percent,
                    until.unwrap_or_default(),
                    time(spent.usage.at),
                    spent.share * 100.0
                );
                html!("<li>{}</li>", words)
            })
        });
        let main = html!(
            "{}{}<h2>Running</h2>{}<h2>Waiting</h2>{}<h2>Used today</h2>{}<h2>Last runs</h2>{}",
            serving,
            problems.collect::<Html>(),
            list(running, "Nothing runs."),
            list(questions.into_iter().chain(waiting), "Nothing waits."),
            list(today.chain(spent), ""),
            list(status.latest.iter().map(run_line), "Nothing ran yet."),
        );
        Ok(self.frame("Now", "/now", Kept::Live, main))
    }

    fn items(&self) -> Result<Html> {
        let state = self.query.get("state").and_then(State::parse);
        let before = self.query.get("before").and_then(|n| n.parse().ok());
        let items = self.inbox()?.latest(state, before, LISTED)?;
        let states = State::ALL.iter().map(|one| {
            let name = one.name().replace('_', " ");
            match Some(*one) == state {
                true => html!(r#"<strong>{}</strong> "#, name),
                false => html!(r#"<a href="/inbox?state={}">{}</a> "#, one.name(), name),
            }
        });
        let more = match items.last().filter(|_| items.len() == LISTED as usize) {
            Some(last) => {
                let state =
                    state.map_or_else(String::new, |state| format!("&state={}", state.name()));
                html!(
                    r#"<p><a href="/inbox?before={}{}">Older</a></p>"#,
                    last.n,
                    state
                )
            }
            None => Html::none(),
        };
        let main = html!(
            r#"<p class="faint"><a href="/inbox">all</a> {}</p>{}{}"#,
            states.collect::<Html>(),
            list(items.iter().map(item_line), "Nothing here."),
            more
        );
        Ok(self.frame("Inbox", "/inbox", Kept::Live, main))
    }

    fn item(&self, n: i64) -> Result<Html> {
        let item = self.inbox()?.item(n)?.ok_or(Error::Unknown("item"))?;
        let mut details = json!(item.change);
        if let Some(arrival) = item.change.arrival.as_ref().and_then(Value::as_object) {
            for shown in ["text", "material"] {
                if arrival.contains_key(shown) {
                    details["arrival"]
                        .as_object_mut()
                        .map(|fields| fields.remove(shown));
                }
            }
        }
        let material = item
            .change
            .arrival
            .as_ref()
            .map(|arrival| words(&arrival["material"]));
        let material = match material.filter(|text| !text.is_empty()) {
            Some(text) => html!("<h2>Quoted or attached</h2><pre>{}</pre>", text),
            None => Html::none(),
        };
        let said = match &item.said {
            Some(said) => html!("<p>You said: {}</p>", said.as_str()),
            None => Html::none(),
        };
        let main = html!(
            r#"<ul class="list sheet">{}</ul>{}<pre class="sheet">{}</pre>{}
            <form method="post" action="/inbox" class="row">{}<input type="hidden" name="item" value="{}">
            <button class="main" name="do" value="now">Look at this now</button>
            <button name="do" value="needless">This was not worth it</button>
            <button name="do" value="missed">You should have woken up for this</button></form>
            <h2>As it was recorded</h2><pre>{}</pre>"#,
            item_line(&item),
            said,
            triage::cue(&item),
            material,
            self.hidden(),
            item.n,
            serde_json::to_string_pretty(&details).unwrap_or_default()
        );
        Ok(self.frame("Item", "/inbox", Kept::Still, main))
    }

    fn tasks(&self) -> Result<Html> {
        let closed = self.query.get("closed").is_some();
        let request = if closed {
            json!({ "state": "all" })
        } else {
            json!({})
        };
        let answer = self.task("list", request)?;
        let tasks = answer["tasks"].as_array().cloned().unwrap_or_default();
        let lines = tasks.iter().map(|task| {
            let at = match told_time(&task["at"]) {
                at if at.is_empty() => String::new(),
                at => format!(", {at}"),
            };
            html!(
                r#"<li><div class="ends"><a href="/tasks/{}">{}</a><span class="faint">{}{}</span></div>
                <span class="faint">{}</span></li>"#,
                task["id"].as_i64().unwrap_or(0),
                word(&task["title"]),
                word(&task["state"]),
                at,
                word(&task["next"])
            )
        });
        let other = match closed {
            true => html!(r#"<a href="/tasks">only open ones</a>"#),
            false => html!(r#"<a href="/tasks?closed">closed ones too</a>"#),
        };
        let main = html!(
            r#"<p class="faint">{}</p>{}"#,
            other,
            list(lines, "Nothing is open.")
        );
        Ok(self.frame("Tasks", "/tasks", Kept::Live, main))
    }

    fn one_task(&self, id: i64) -> Result<Html> {
        let shown = self
            .task("show", json!({ "task": id.to_string(), "log": u32::MAX }))
            .map_err(|_| Error::Unknown("task"))?;
        let task = &shown["task"];
        let open = !matches!(word(&task["state"]), "done" | "dropped");
        let log = shown["log"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let reported = |entry: &&Value| entry["event"] == "done" && entry["text"].is_string();
        let report = log.iter().rfind(reported).map(|entry| &entry["text"]);
        let facts = [
            ("State", word(&task["state"]).to_owned()),
            ("Why", word(&task["why"]).to_owned()),
            ("Next", word(&task["next"]).to_owned()),
            ("Waits for", word(&task["waits_for"]).to_owned()),
            ("Comes up", told_time(&task["at"])),
            ("Repeats", word(&task["every"]["rule"]).to_owned()),
            ("Held by", word(&task["hold"]["by"]).to_owned()),
            ("Question", word(&task["question"]).to_owned()),
            ("Answer", word(&task["answer"]).to_owned()),
            ("Report", report.map(word).unwrap_or_default().to_owned()),
        ];
        let there = match task["item"]["url"].as_str().and_then(host) {
            Some((link, host)) => html!(
                r#"<p><a href="{}" target="_blank" rel="noopener noreferrer">Open at {}</a>, where the item of this task lives.</p>"#,
                link,
                host
            ),
            None => Html::none(),
        };
        let facts = facts
            .iter()
            .filter(|(_, what)| !what.is_empty())
            .map(|(name, what)| {
                html!(
                    r#"<li><span class="faint">{}</span><div class="said">{}</div></li>"#,
                    *name,
                    what.as_str()
                )
            });
        let question = match word(&task["state"]) == "asking" {
            true => self.question(task, "/tasks"),
            false if open => html!(
                r#"<form method="post" action="/tasks" class="row">{}<input type="hidden" name="task" value="{}">
                <button name="do" value="now">Work on it now</button>
                <button name="do" value="drop">Drop it</button></form>"#,
                self.hidden(),
                word(&task["ref"])
            ),
            false => Html::none(),
        };
        let records = Records::open(&self.page.places)?;
        let run = match records.last_of_task(id)? {
            Some(run) => html!(
                r#"<p>Last worked on in <a href="/journal/{}">run {}</a>.</p>"#,
                run.id,
                run.id
            ),
            None => Html::none(),
        };
        let errands = Crew::open(&self.page.places)?.of_task(id)?;
        let errands = match errands.is_empty() {
            true => Html::none(),
            false => html!(
                "<h2>Handed to the crew</h2>{}",
                list(errands.iter().map(errand_line), "")
            ),
        };
        let log = log.iter().rev().take(HISTORY).map(|entry| {
            html!(
                "<li><pre>{}</pre></li>",
                serde_json::to_string_pretty(entry).unwrap_or_default()
            )
        });
        let main = html!(
            r#"<h2>{}</h2>{}<ul class="list sheet">{}</ul>{}{}{}<h2>History</h2>{}"#,
            word(&task["title"]),
            there,
            facts.collect::<Html>(),
            question,
            run,
            errands,
            list(log, "")
        );
        Ok(self.frame("Task", "/tasks", Kept::Live, main))
    }

    fn runs(&self) -> Result<Html> {
        let before = self.query.get("before").and_then(|n| n.parse().ok());
        let runs = Records::open(&self.page.places)?.before(before, LISTED)?;
        let more = match runs.last().filter(|_| runs.len() == LISTED as usize) {
            Some(last) => html!(r#"<p><a href="/journal?before={}">Older</a></p>"#, last.id),
            None => Html::none(),
        };
        let lines = runs.into_iter().map(|run| run_line(&run.into()));
        let main = html!("{}{}", list(lines, "Nothing ran yet."), more);
        Ok(self.frame("Journal", "/journal", Kept::Live, main))
    }

    fn run(&self, id: i64) -> Result<Html> {
        let places = &self.page.places;
        let run = Records::open(places)?
            .run(id)?
            .ok_or(Error::Unknown("run"))?;
        let entries = Journal::open(places)?.of_run(id, 1)?;
        let items = Inbox::open(&places.inbox())?.of_run(id)?;
        let items = match items.is_empty() {
            true => Html::none(),
            false => {
                let links = items
                    .iter()
                    .map(|item| html!(r#"<a href="/inbox/{}">{}</a> "#, item.n, item.n));
                html!("<p>Items: {}</p>", links.collect::<Html>())
            }
        };
        let kept = match run.ended {
            None => Kept::Followed,
            Some(_) => Kept::Still,
        };
        let stop = match run.job {
            Job::Errand { errand, .. } if run.ended.is_none() => html!(
                r#"<form method="post" action="/crew" class="row">{}<input type="hidden" name="errand" value="{}">
                <input type="hidden" name="run" value="{}"><button name="do" value="stop">Stop it</button></form>"#,
                self.hidden(),
                errand,
                id
            ),
            _ => Html::none(),
        };
        let main = html!(
            r#"<ul class="list sheet">{}</ul>{}{}{}"#,
            run_line(&run.into()),
            stop,
            items,
            entries.iter().map(entry_block).collect::<Html>()
        );
        Ok(self.frame("Run", "/journal", kept, main))
    }

    /// The person's rules, each with a way to take it back, and their policy.
    fn rules(&self, doors: &Doors) -> Result<Html> {
        let passkey = self.has_passkey(doors)?;
        let mut consent = self.consent()?;
        let ais = self.page.outside.ais().unwrap_or_default();
        let rules = match consent.rules_named() {
            Ok(rules) => {
                let rules = rules.iter().enumerate();
                let rules = rules.map(|(at, rule)| self.rule(at, rule, &ais, passkey));
                list(rules, "No rules.")
            }
            Err(error) => mended(error.to_string()),
        };
        let hint = match passkey {
            true => Html::none(),
            false => html!(
                r#"<p class="faint">A rule is taken back with a passkey. Register this device below.</p>"#
            ),
        };
        let places = &self.page.places;
        let files = [("rules", places.rules()), ("policy", places.policy())];
        let files = files.map(|(id, path)| {
            let name = path.file_name().unwrap_or_default();
            let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "not there".into());
            html!(
                r#"<details id="file-{}"><summary>{}</summary><pre>{}</pre></details>"#,
                id,
                name.to_string_lossy().into_owned(),
                text
            )
        });
        let granted = consent.granted()?.into_iter().map(|one| {
            html!(
                r#"<li><form method="post" action="/rules/granted" class="ends">{}<input type="hidden" name="granted" value="{}"><span>{}</span><button>Take back</button></form></li>"#,
                self.hidden(),
                one.id,
                one.describe()
            )
        });
        let granted = match granted.len() {
            0 => Html::none(),
            _ => list(granted, ""),
        };
        Ok(html!(
            "{}{}{}{}",
            rules,
            hint,
            granted,
            files.into_iter().collect::<Html>()
        ))
    }

    fn rule(&self, at: usize, named: &consent::Named, ais: &[Ai], passkey: bool) -> Html {
        // What the person signs is the rule. What it is called is a remark.
        let rule = named.rule.describe();
        let button = match passkey {
            true => html!("<button>Take back</button>"),
            false => Html::none(),
        };
        let who = named.rule.who.as_deref();
        let ai = ais.iter().find(|ai| who == Some(ai.id.as_str()));
        let ai = ai.map_or_else(Html::none, |ai| {
            html!(
                r#" <span class="faint">It {}</span>"#,
                ais::called(ai.calls_itself.as_deref())
            )
        });
        html!(
            r#"<li><form method="post" action="/rules" class="ends" data-signs="{}" data-always>{}
            <input type="hidden" name="at" value="{}"><input type="hidden" name="rule" value="{}">
            <span>{}{} <span class="says alarm" role="alert"></span></span>{}</form></li>"#,
            rule.clone(),
            self.hidden(),
            at.to_string(),
            rule,
            named.describe(),
            ai,
            button
        )
    }

    /// The code for a passkey elsewhere, shown this once.
    pub fn invited(&self, code: &str) -> Html {
        let origin = self.config.web.origin();
        let there = match origin == self.address.origin {
            true => Html::none(),
            false => html!(
                r#" The page is published at <a href="{}/login">{}</a>."#,
                origin.as_str(),
                origin.as_str()
            ),
        };
        let main = html!(
            r#"<p>Open the page on the other device, or at the other address, and type this code where it asks for one:</p>
            <p class="sheet"><code class="code">{}</code></p>
            <p class="faint">It registers one passkey, within {} minutes. If you are logged in there, type it on the Settings page.{}</p>
            <p><a href="/settings#passkeys">Back to the Settings</a></p>"#,
            code,
            (doors::CODE / 60).to_string(),
            there
        );
        self.frame("A code for another device", "/settings", Kept::Still, main)
    }

    fn settings(&self, doors: &Doors) -> Result<Html> {
        let places = &self.page.places;
        let models = Role::ALL.iter().map(|&role| {
            let set = match self.config.models.of(role) {
                Some(agent) => {
                    let model = agent.model.as_deref().unwrap_or("its usual model");
                    let often = match agent.per_day {
                        Some(limit) => format!("up to {limit} a day"),
                        None => "with no number a day".into(),
                    };
                    format!("{}, {model}, {often}", agent.kind.name())
                }
                None => "not set".into(),
            };
            html!("<li>{}: {}</li>", role.name(), set)
        });
        let crew = match &self.config.models.crew {
            Some(crew) => {
                let model = crew.model.as_deref().unwrap_or("its usual model");
                let often = match crew.per_day {
                    Some(limit) => format!("up to {limit} a day"),
                    None => "with no number a day".into(),
                };
                format!(
                    "{}, {model}, {often} and {} at once, as your own agent and not confined",
                    crew.kind.name(),
                    crew.parallel
                )
            }
            None => "not set".into(),
        };
        let models = models.chain([html!("<li>crew: {}</li>", crew)]);
        let components = WITH_REFERENCES.map(|name| folders::settings(places, name));
        let files = std::iter::once(places.config()).chain(components);
        let files = files.map(|path| {
            let name = path.strip_prefix(places.root()).unwrap_or(&path);
            let name = name.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(path).unwrap_or_else(|_| "not there".into());
            html!(
                r#"<details id="{}"><summary>{}</summary><pre>{}</pre></details>"#,
                name.clone(),
                name,
                text
            )
        });
        let keys = doors.passkeys()?;
        let known = self.has_passkey(doors)?;
        let invited = doors.is_invited(&self.token, Timestamp::now())?;
        let button = |further: Html| {
            html!(
                r#"<div class="row"><button type="button" id="passkey-register" data-proof="{}"{}>Register this device</button>
                <span id="passkey-says" class="alarm" role="alert"></span></div>"#,
                self.proof(),
                further
            )
        };
        let claim = || {
            let wrong = match self.query.get("wrong") {
                Some(_) => {
                    html!(r#"<p class="alarm" role="alert">That code is wrong or over.</p>"#)
                }
                None => Html::none(),
            };
            html!(
                r#"{}<form method="post" action="/passkey/claim" class="row">{}<label for="code">Code</label>
                <input type="text" id="code" name="code" autocomplete="one-time-code" autocapitalize="characters" required>
                <button>Go on</button></form>"#,
                wrong,
                self.hidden()
            )
        };
        let register = match keys.first() {
            None => button(Html::none()),
            Some(_) if invited => html!(
                r#"<p class="faint">Your code lets one device in here, for a few minutes.</p>{}"#,
                button(Html::none())
            ),
            Some(_) if known => html!(
                r#"<p class="faint">Another is added, and one is removed, with a passkey that is registered here. A device that has none, or another address, such as that for the phone, needs a code instead.</p>{}
                <form method="post" action="/passkey/invite" class="row" data-signs="" data-always>{}
                <button>Get a code for another device</button><span class="says alarm" role="alert"></span></form>{}"#,
                button(html!(" data-further")),
                self.hidden(),
                claim()
            ),
            Some(first) => html!(
                r#"<p class="faint">They belong to {}. To register this device here as well, get a code on the Settings page there.</p>{}"#,
                first.host.as_str(),
                claim()
            ),
        };
        let keys = keys.iter().map(|key| {
            let remove = match known {
                true => html!(
                    r#"<form method="post" action="/passkey/remove" data-signs="{}" data-always>{}
                    <input type="hidden" name="key" value="{}"><span class="says alarm" role="alert"></span>
                    <button>Remove</button></form>"#,
                    key.id.as_str(),
                    self.hidden(),
                    key.id.as_str()
                ),
                false => Html::none(),
            };
            html!(
                r#"<li class="ends"><span>{}, since {}</span>{}</li>"#,
                key.host.as_str(),
                time(key.created),
                remove
            )
        });
        let main = html!(
            r#"<h2 id="accounts">Accounts</h2>{}<h2 id="ais">Other AIs</h2>{}<h2 id="rules">What may go out</h2>{}<h2>Models</h2>{}<h2>Files</h2><p class="faint">They are changed on the computer, not here.</p>{}
            <h2 id="passkeys">Passkeys</h2>{}{}
            <h2>Sessions</h2><form method="post" action="/leave" class="row">{}
            <button name="do" value="this">Log out</button><button name="do" value="all">Log out everywhere</button></form>
            <h2>Erase</h2><p><a href="/erase">Remove for good what must not be kept</a></p>"#,
            self.accounts(doors)?,
            self.ais(),
            self.rules(doors)?,
            list(models, ""),
            files.collect::<Html>(),
            list(keys, "None is registered."),
            register,
            self.hidden()
        );
        Ok(self.frame("Settings", "/settings", Kept::Still, main))
    }
}

fn mended(why: String) -> Html {
    html!(
        r#"<p class="alarm">Nothing goes out until the rules are mended: {}</p>"#,
        why
    )
}

/// The rules whose action is gone, and what holds in their place.
fn lost(places: &[usize], consent: &mut Consent) -> Result<Html> {
    if places.is_empty() {
        return Ok(Html::none());
    }
    let today = jiff::ZonedDateTime::now().date();
    let rules = consent.rules_named()?;
    let rules = places.iter().filter_map(|at| rules.get(*at));
    let rules = rules.filter(|one| one.rule.until.is_none_or(|until| today <= until));
    let told = rules.map(|named| {
        let holds = match named.rule.decision {
            Decision::Never => "Until you change it, it forbids everything there.",
            Decision::Ask => {
                "Until you change it, you are asked about everything there, and the secretary cannot look anything up there."
            }
            Decision::Allow => "It allows nothing.",
        };
        let who = match named.rule.account.as_str() {
            "*" => "An account has",
            _ => "The account has",
        };
        html!(
            r#"<p class="alarm">{} no action of the name in your rule “{}”. {} See the <a href="/settings#rules">rules</a>.</p>"#,
            who,
            named.describe(),
            holds
        )
    });
    Ok(told.collect())
}

pub fn list(lines: impl Iterator<Item = Html>, none: &'static str) -> Html {
    match lines.collect::<Html>().into_string() {
        lines if lines.is_empty() => html!("<p>{}</p>", none),
        lines => html!(r#"<ul class="list sheet">{}</ul>"#, Html::made(lines)),
    }
}

/// Warns of what the eye misses in a text the person is asked about.
pub(super) fn hidden_characters(text: &str) -> Html {
    let unseen = unseen(text);
    match unseen.is_empty() {
        true => Html::none(),
        false => html!(
            r#"<p class="alarm">The text holds characters that cannot be seen: {}</p>"#,
            unseen.join(", ")
        ),
    }
}

/// The errands no work under way will let start, so that the person does not
/// take the silence for progress. They are asked for nothing by it.
fn held(waiting: &[Waiting], open: &[Errand]) -> Html {
    // The report can be a moment older than what the person just stopped.
    let waits = |one: &Errand| one.state == Stage::Waiting;
    let still = |held: &Waiting| {
        let mut open = open.iter().filter(|one| waits(one));
        open.any(|one| Some(one.id) == held.errand)
    };
    let waiting: Vec<Waiting> = waiting.iter().filter(|one| still(one)).cloned().collect();
    let groups = status::held_errands(&waiting).into_iter();
    let groups = groups.map(|held| {
        let errands = open.iter().filter(|one| held.errands.contains(&one.id));
        let lines = errands.map(|one| {
            html!(
                r#"<li><a href="/tasks/{}">Errand {}</a> <span class="said">{}</span></li>"#,
                one.wish.task,
                one.id,
                excerpt(one.wish.about.as_ref().unwrap_or(&one.wish.text))
            )
        });
        html!(
            "<h3>The crew has to wait</h3><p>{}</p>{}",
            held.text(time),
            list(lines, "")
        )
    });
    groups.collect()
}

fn errand_line(errand: &Errand) -> Html {
    let run = match errand.run {
        Some(run) => html!(r#"<a href="/journal/{}">Errand {}</a>"#, run, errand.id),
        None => html!("Errand {}", errand.id),
    };
    let mut state = errand.state.name().to_owned();
    if let Some(outcome) = errand.outcome {
        state = outcome.name().replace('_', " ");
    }
    if let Some(error) = &errand.error {
        state.push_str(&format!(" ({error})"));
    }
    html!(
        r#"<li><div class="ends"><span>{} in {}</span><span class="faint">{}, {}</span></div>
        <div class="said">{}</div></li>"#,
        run,
        errand.wish.folder.as_str(),
        state,
        time(errand.updated),
        excerpt(&errand.wish.text)
    )
}

fn run_line(run: &status::Shown) -> Html {
    let (class, result) = match &run.result {
        None => ("faint", "running".to_owned()),
        Some(result) => {
            let mut text = result.outcome.name().replace('_', " ");
            if let Some(error) = &result.error {
                text.push_str(&format!(" ({error})"));
            }
            if result.refused > 0 {
                text.push_str(&format!(", {} refused", result.refused));
            }
            if !result.hosts.is_empty() {
                text.push_str(&format!(", not let through to {}", result.hosts.join(", ")));
            }
            let well = result.outcome == Outcome::Finished && result.refused == 0;
            (if well { "faint" } else { "alarm" }, text)
        }
    };
    html!(
        r#"<li><div class="ends"><a href="/journal/{}">Run {}</a><span class="faint">{}</span></div>
        <div>{}</div><span class="{}">{}</span></li>"#,
        run.run,
        run.run,
        time(run.started),
        about(&run.job),
        class,
        result
    )
}

/// What happened to a thing in a service, by whom, and the way there.
fn happened(changed: Changed) -> Html {
    let by = changed.by().map(|by| format!(" by {by}"));
    let link = match changed.link() {
        Some((link, host)) => html!(
            r#" · <a href="{}" target="_blank" rel="noopener noreferrer">Open at {}</a>"#,
            link,
            host
        ),
        None => Html::none(),
    };
    html!(
        r#"<div class="faint">{}{}{}</div>"#,
        changed.what(),
        by.unwrap_or_default(),
        link
    )
}

fn item_line(item: &Item) -> Html {
    let by = match item.decided {
        Some(Decided::Rule) => "by rule",
        Some(Decided::Model) => "by the model",
        Some(Decided::Prefilter) => "by the local model",
        Some(Decided::Person) => "by you",
        None => "",
    };
    let run = match item.run {
        Some(run) => html!(r#" · <a href="/journal/{}">run {}</a>"#, run, run),
        None => Html::none(),
    };
    let task = match item.task {
        Some(task) => html!(r#" · <a href="/tasks/{}">task {}</a>"#, task, task),
        None => Html::none(),
    };
    let arrival = item.change.arrival.as_ref();
    let happened = arrival.and_then(Changed::of).map(happened);
    html!(
        r#"<li><div class="ends"><a href="/inbox/{}">{} · {}</a><span class="faint">{}</span></div>
        <div class="said">{}</div>{}<span class="faint">{} {}: {}{}{}</span></li>"#,
        item.n,
        item.change.source.as_str(),
        item.change.entity.as_str(),
        told_time(&json!(item.change.observed_at)),
        excerpt(&triage::cue(item)),
        happened.unwrap_or_else(Html::none),
        item.state.name().replace('_', " "),
        by,
        item.why.as_deref().unwrap_or(""),
        run,
        task
    )
}

fn entry_block(entry: &Entry) -> Html {
    let kind = json!(entry.kind);
    let class = match entry.kind {
        Kind::Permission if entry.body["allowed"] != true => "alarm",
        Kind::Host => "alarm",
        _ => "",
    };
    let words = shown_words(entry);
    let whole = match entry.kind {
        Kind::Prompt | Kind::Result | Kind::Thought if words.len() > 4 * EXCERPT => html!(
            r#"<details id="entry-{}"><summary>{}</summary><pre>{}</pre></details>"#,
            entry.n,
            excerpt(&words),
            words.as_str()
        ),
        Kind::Message => html!(r#"<div class="said">{}</div>"#, words.as_str()),
        _ => html!(r#"<pre class="{}">{}</pre>"#, class, words.as_str()),
    };
    html!(
        r#"<section><p class="faint">{} · {}</p>{}</section>"#,
        time(entry.at),
        word(&kind),
        whole
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changed;

    #[test]
    fn characters_nobody_sees_are_named() {
        assert!(unseen("春の会議\r\n\t12:00 — ok").is_empty());
        assert_eq!(
            unseen("pay \u{202e}001\u{200b}\u{200b}"),
            ["U+200B", "U+202E"]
        );
    }

    fn line(with: Value) -> String {
        item_line(&changed::tests::item(7, with)).into_string()
    }

    #[test]
    fn the_inbox_shows_what_happened_to_what_and_leads_there() {
        let shown = line(json!({}));
        for part in [
            "acme/press#12",
            "Proof PX-17 is torn",
            "It tears at the fold.",
            "commented by mika",
            r#"href="https://github.example/acme/press/issues/12#issuecomment-991""#,
            "github.example</a>",
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        let thing = json!({ "id": "task:9", "kind": "task", "title": "Order <b>paper</b>",
                            "link": "https://tasks.example/9" });
        let with = json!({ "what": "transferred", "user_name": null, "text": "", "link": null,
                           "item": thing, "place": { "id": "l:1", "name": "Print queue" } });
        let shown = line(with);
        for part in [
            "Print queue",
            "Order &lt;b&gt;paper&lt;/b&gt;",
            r#"href="https://tasks.example/9""#,
        ] {
            assert!(shown.contains(part), "{part}: {shown}");
        }
        assert!(shown.contains("changed") && !shown.contains("transferred"));
    }

    #[test]
    fn the_inbox_leads_nowhere_by_a_link_that_is_not_what_it_seems() {
        for link in [
            "javascript:alert(1)",
            "http://github.example/1",
            "https://github.example@evil.example/1",
            "https://github.example\\@evil.example/1",
            "https:///1",
            "//evil.example/1",
            " https://github.example/1",
            "",
        ] {
            let shown = line(json!({ "link": link, "item": { "id": "issue:55" } }));
            assert_eq!(shown.matches("href=").count(), 1, "{link}: {shown}");
        }
    }

    #[test]
    fn a_place_anybody_can_read_is_told_as_such() {
        let value = json!({ "kind": "repository", "people": 0, "outside": 0, "public": true });
        assert_eq!(reach(&value), "repository, anybody can see it");
        let value = json!({ "kind": "private channel", "people": 2, "public": false });
        assert_eq!(reach(&value), "private channel, 2 people");
    }

    #[test]
    fn who_can_see_an_action_is_told_in_words() {
        let value = json!({ "kind": "public channel", "people": 3, "outside": 1, "apps": 0 });
        assert_eq!(reach(&value), "public channel, 3 people, 1 from outside");
        assert_eq!(reach(&Value::Null), "");
    }
}
