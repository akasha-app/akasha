//! The passkeys, and what can be done with them at this address.

use super::super::Visit;
use super::super::doors::Doors;
use crate::error::Result;
use jiff::Timestamp;
use serde_json::{Value, json};

impl Visit<'_> {
    pub(super) fn devices(&self, doors: &Doors) -> Result<Value> {
        let keys = doors.passkeys()?;
        let here = self.address.host.as_str();
        Ok(json!({
            "here": here,
            "is_known": keys.iter().any(|key| key.host == here),
            // A code was typed in this login, and is good for one more.
            "is_invited": doors.is_invited(&self.token, Timestamp::now())?,
            "passkeys": keys.iter().map(|key| json!({
                "id": key.id,
                "host": key.host,
                "created": key.created,
            })).collect::<Vec<_>>(),
        }))
    }
}
