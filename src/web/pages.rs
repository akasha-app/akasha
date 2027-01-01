//! What each page shows.

use super::accounts::AGAIN;
use super::doors::{self, Doors};
use super::html::{Html, html};
use super::{Reply, Visit, ais, api, front, version};
use crate::config::Role;
use crate::consent;
use crate::error::{Error, Result};
use crate::folders::{self, WITH_REFERENCES};
use crate::outside::ASKED_AT;
use akasha_gate::Ai;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;

/// How often a day a target is not asked about after the person said so.
pub const PER_DAY: u32 = 20;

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

/// The characters that change what a text says without being seen in it.
pub(super) fn unseen(text: &str) -> Vec<String> {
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

impl Visit<'_> {
    pub(super) fn show(&self, path: &str, doors: &Doors) -> Result<Reply> {
        match path {
            "/accounts/connect" => return self.connect_page(doors),
            AGAIN => return self.again_page(doors),
            ASKED_AT => return self.ask_page(doors),
            ais::AIS => return self.ais_page(doors),
            _ if front::draws(path) => return Ok(front::index(&self.config, &self.proof())),
            _ if path.starts_with(api::UNDER) => return self.tell(path, doors),
            _ => {}
        }
        let (page, id) = match path[1..].split_once('/') {
            Some((page, id)) => (page, Some(id)),
            None => (&path[1..], None),
        };
        let id = id.map(|id| id.parse::<i64>().map_err(|_| Error::Unknown("page")));
        let page = match (page, id.transpose()?) {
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
        };
        document(title, nav, main)
    }

    /// Whether a passkey can be asked for under this address.
    pub(super) fn has_passkey(&self, doors: &Doors) -> Result<bool> {
        let keys = doors.passkeys()?;
        Ok(keys.iter().any(|key| key.host == self.address.host))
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
            r#"<li><form method="post" action="/rules" class="ends" data-signs="{}">{}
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
                <form method="post" action="/passkey/invite" class="row" data-signs="">{}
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
                    r#"<form method="post" action="/passkey/remove" data-signs="{}">{}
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters_nobody_sees_are_named() {
        assert!(unseen("春の会議\r\n\t12:00 — ok").is_empty());
        assert_eq!(
            unseen("pay \u{202e}001\u{200b}\u{200b}"),
            ["U+200B", "U+202E"]
        );
    }
}
