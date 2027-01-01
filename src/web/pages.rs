//! What each page shows.

use super::accounts::{ACCOUNTS, AGAIN};
use super::doors::Doors;
use super::html::{Html, html};
use super::{Reply, Visit, ais, api, front, version};
use crate::consent;
use crate::error::{Error, Result};
use crate::outside::ASKED_AT;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;

/// How often a day a target is not asked about after the person said so.
pub const PER_DAY: u32 = 20;

const PAGES: [(&str, &str); 10] = [
    ("/", "Desk"),
    ("/now", "Now"),
    ("/inbox", "Inbox"),
    ("/tasks", "Tasks"),
    ("/journal", "Journal"),
    ("/sent", "Sent"),
    (ACCOUNTS, "Accounts"),
    ("/rules", "Rules"),
    (ais::AIS, "Other AIs"),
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
pub fn failed(why: &str) -> Html {
    let main = html!(
        r#"<main><h1>That did not work</h1><p class="sheet">{}</p><p><a href="/">Back to the Desk</a></p></main>"#,
        why
    );
    document("Failed", Html::none(), main)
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
            "/accounts/connect" => self.connect_page(doors),
            AGAIN => self.again_page(doors),
            ASKED_AT => self.ask_page(doors),
            ais::AIS => self.ais_page(doors),
            ACCOUNTS => self.accounts_page(doors),
            _ if front::draws(path) => Ok(front::index(&self.config, &self.proof())),
            _ if path.starts_with(api::UNDER) => self.tell(path, doors),
            _ => Err(Error::Unknown("page")),
        }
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
