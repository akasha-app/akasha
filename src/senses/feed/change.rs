use crate::error::{Error, Result};
use crate::senses::config::Kind;
use crate::senses::sessions::Entry;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ops::Not;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Appended,
    Created,
    Updated,
    Deleted,
    /// Something came from a service outside.
    Arrived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub id: String,
    pub source: String,
    pub kind: Kind,
    pub entity: String,
    pub change: ChangeKind,
    pub observed_at: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub location: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub diff: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// What Gate said about it, as Gate said it.
    pub arrival: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Not::not")]
    pub truncated: bool,
}

impl Change {
    /// What stays of it once it was erased: which one it is, and nothing it
    /// says.
    pub fn bare(&self) -> Self {
        let kept = ["id", "kind", "account", "channel", "ts"];
        Self {
            location: String::new(),
            entries: Vec::new(),
            text: None,
            diff: String::new(),
            arrival: self.arrival.as_ref().map(|arrival| {
                let kept = kept.iter();
                let kept = kept.filter_map(|name| Some((*name, arrival.get(*name)?)));
                kept.map(|(name, value)| (name.to_owned(), value.clone()))
                    .collect::<serde_json::Map<_, _>>()
                    .into()
            }),
            ..self.clone()
        }
    }

    pub fn is_bare(&self) -> bool {
        *self == self.bare()
    }
}

/// Identifies one recorded change. It is stored with the change, so a repeated
/// delivery keeps it, while a later change of the same note is distinct.
pub(super) fn new_id() -> Result<String> {
    let mut id = [0; 8];
    getrandom::fill(&mut id).map_err(|_| Error::Storage("no identity".into()))?;
    Ok(hex(&id))
}

pub(super) fn digest(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Cuts at a character boundary so the result stays valid text.
pub(super) fn truncate(text: &[u8], limit: i64) -> (&[u8], bool) {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    if text.len() <= limit {
        return (text, false);
    }
    let is_start = |&at: &usize| text[at] & 0b1100_0000 != 0b1000_0000;
    let cut = (1..=limit).rev().find(is_start).unwrap_or(0);
    (&text[..cut], true)
}
