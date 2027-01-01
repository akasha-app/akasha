//! Other AIs: letting one in, what it is shown, and its end. An AI leads the
//! person's browser here, so that they are signed in proves no wish of theirs.

use super::doors::Doors;
use super::{Reply, Visit, not_accepted};
use crate::error::{Error, Result};
use crate::outside::{ASKED_AT, Beyond};
use akasha_gate::{AiId, Confirmed, GrantAnswer, ToolRef};

/// Where the AIs are listed.
pub(super) const AIS: &str = "/ais";

/// The question of an AI the browser came with, if Gate knows one by this id.
/// Nobody is led anywhere else from the login.
pub(super) fn asked(outside: &dyn Beyond, id: Option<&str>) -> Option<String> {
    let is_plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
    let id = id.filter(|id| !id.is_empty() && id.bytes().all(is_plain))?;
    outside.grant_asked(id).ok()?;
    Some(id.to_owned())
}

pub(super) fn question(id: &str) -> String {
    format!("{ASKED_AT}?id={id}")
}

impl Visit<'_> {
    /// The marked tools, and how the page puts them together to be signed.
    fn marked(&self) -> Result<(Vec<ToolRef>, String)> {
        let marked = self.form.all("tool");
        let tools = marked.iter().map(|one| {
            let (account, tool) = one.split_once('/')?;
            Some(ToolRef {
                account: account.into(),
                tool: tool.into(),
            })
        });
        let tools = tools.collect::<Option<Vec<_>>>();
        let tools = tools.ok_or_else(|| Error::Malformed("the form is not complete".into()))?;
        Ok((tools, marked.join(" ")))
    }

    pub(super) fn let_ai_in(&self, doors: &Doors) -> Result<Reply> {
        let id = self.form.get("asks").unwrap_or_default();
        let (tools, signed) = self.marked()?;
        if !self.is_signed(doors, "/ais/let-in", &format!("{id} {signed}"))? {
            return Ok(not_accepted());
        }
        self.answer_ai(id, GrantAnswer::Allow { tools })
    }

    pub(super) fn refuse_ai(&self) -> Result<Reply> {
        let id = self.form.get("asks").unwrap_or_default();
        self.answer_ai(id, GrantAnswer::Refuse)
    }

    fn answer_ai(&self, id: &str, say: GrantAnswer) -> Result<Reply> {
        let answered = (self.page.outside).grant(id, Confirmed::by_the_person(), say);
        match answered {
            Ok(redirect) => Ok(Reply::go(&redirect.to)),
            Err(error) => Err(over(error)),
        }
    }

    pub(super) fn change_ai(&self, doors: &Doors) -> Result<Reply> {
        let id = self.form.get("ai").unwrap_or_default();
        let (tools, signed) = self.marked()?;
        if !self.is_signed(doors, "/ais/change", &format!("{id} {signed}"))? {
            return Ok(not_accepted());
        }
        let confirmed = Confirmed::by_the_person();
        match (self.page.outside).change_ai(&AiId::from(id), confirmed, tools) {
            Ok(()) => Ok(Reply::go(AIS)),
            Err(error) => Err(over(error)),
        }
    }

    pub(super) fn end_ai(&self) -> Result<Reply> {
        let id = self.form.get("ai").unwrap_or_default();
        // It may have ended by itself meanwhile, which is what the person wants.
        self.page.outside.end_ai(&AiId::from(id))?;
        Ok(Reply::go(AIS))
    }
}

pub(super) fn over(error: Error) -> Error {
    let Error::Component { code, .. } = &error else {
        return error;
    };
    match code.as_str() {
        "grant_over" => Error::Unknown("question any more; have the AI ask again"),
        "unknown_ai" => Error::Unknown("AI any more"),
        "unknown_action" | "unknown_account" => {
            Error::Unknown("tool of those you marked any more; look again")
        }
        _ => error,
    }
}
