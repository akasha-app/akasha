//! The documents of Archive.

use crate::error::{Error, Result};
use crate::library::{Asks, Library};
use crate::web::Visit;
use crate::web::request::decoded;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};

/// How many documents a list tells of when it does not say.
const USUAL: usize = 50;

impl Visit<'_> {
    pub(super) fn archive(&self, reference: Option<&str>) -> Result<Value> {
        let Some(library) = Library::of(&self.page.places, &self.page.archive) else {
            return Ok(json!({ "none": true }));
        };
        if let Some(reference) = reference {
            return library.one(&decoded(reference.as_bytes()));
        }
        let asked = |name: &str| self.query.get(name).filter(|value| !value.is_empty());
        let malformed = |_| Error::Malformed("a day is written as 2027-01-02".into());
        let from = asked("from").map(|day| day.parse().map_err(malformed));
        let limit = asked("limit").and_then(|limit| limit.parse().ok());
        let asks = Asks {
            words: asked("q").unwrap_or_default(),
            from: from.transpose()?,
            topic: asked("topic"),
            kind: asked("kind"),
            tag: asked("tag"),
            limit: limit.unwrap_or(USUAL),
        };
        let now = Timestamp::now().to_zoned_datetime(TimeZone::system());
        library.list(&asks, now.date())
    }
}
