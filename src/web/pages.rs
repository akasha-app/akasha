//! What each page shows.

use super::connect::BACK;
use super::doors::Doors;
use super::{Reply, Visit, api, front};
use crate::consent;
use crate::error::{Error, Result};
use serde_json::Value;

/// How often a day a target is not asked about after the person said so.
pub const PER_DAY: u32 = 20;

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
            BACK => self.connect_page(),
            _ if front::draws(path) => Ok(self.index()),
            _ if path.starts_with(api::UNDER) => self.tell(path, doors),
            _ => Err(Error::Unknown("page")),
        }
    }

    /// The page that is drawn in the browser, whichever it is.
    pub(super) fn index(&self) -> Reply {
        front::index(self.config.language(), &self.proof(), &Value::Null)
    }

    /// Whether a passkey can be asked for under this address.
    pub(super) fn has_passkey(&self, doors: &Doors) -> Result<bool> {
        let keys = doors.passkeys()?;
        Ok(keys.iter().any(|key| key.host == self.address.host))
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
