//! The other AIs, and what one asks for that wants to be let in.

use crate::error::Result;
use crate::web::Visit;
use crate::web::ais::over;
use crate::web::doors::Doors;
use crate::web::pages::unseen;
use serde_json::{Value, json};

impl Visit<'_> {
    pub(super) fn ais(&self, doors: &Doors) -> Result<Value> {
        let mut told = self.to_show(doors)?;
        let ais = match self.has_gate() {
            true => self.page.outside.ais()?,
            false => Vec::new(),
        };
        let ais = ais.iter().rev().map(|ai| {
            let tools = ai.tools.iter();
            let tools = tools.map(|one| format!("{}/{}", one.account.as_str(), one.tool));
            json!({
                "id": ai.id,
                "calls_itself": ai.calls_itself,
                "unseen": unseen(ai.calls_itself.as_deref().unwrap_or_default()),
                "redirect": ai.redirect,
                "is_here": is_here(&ai.redirect),
                "let_in": ai.let_in,
                "until": ai.until,
                "ended": ai.ended,
                "tools": tools.collect::<Vec<_>>(),
            })
        });
        told["ais"] = ais.collect();
        Ok(told)
    }

    /// The AI the browser came with, and what it can be shown.
    pub(super) fn asked(&self, doors: &Doors) -> Result<Value> {
        let id = self.query.get("id").unwrap_or_default();
        let grant = self.page.outside.grant_asked(id).map_err(over)?;
        let mut told = self.to_show(doors)?;
        told["asks"] = json!({
            "id": id,
            "calls_itself": grant.calls_itself,
            "unseen": unseen(grant.calls_itself.as_deref().unwrap_or_default()),
            "redirect": grant.redirect,
            "is_here": is_here(&grant.redirect),
            "until": grant.until,
        });
        Ok(told)
    }

    /// Every tool there is, and whether an AI can be shown any from here.
    fn to_show(&self, doors: &Doors) -> Result<Value> {
        let outside = &self.page.outside;
        let has_gate = self.has_gate();
        let accounts = match has_gate {
            true => outside.accounts()?,
            false => Vec::new(),
        };
        let accounts = accounts.iter().map(|account| {
            // Of one that is out of order nobody can tell.
            let tools = outside.tools(&account.id).unwrap_or_default();
            let tools = tools.iter().map(|tool| {
                json!({
                    "id": format!("{}/{}", account.id.as_str(), tool.name),
                    "name": tool.name,
                    "reads_only": tool.reads_only,
                    "claims_reads": tool.claimed.reads_only,
                })
            });
            json!({
                "id": account.id,
                "name": account.name,
                "service": account.service,
                "tools": tools.collect::<Vec<_>>(),
            })
        });
        let site = self.config.web.origin();
        Ok(json!({
            "has_gate": has_gate,
            "passkey": self.has_passkey(doors)?,
            "elsewhere": (self.address.origin != site).then_some(&site),
            "address": format!("{site}/mcp"),
            "accounts": accounts.collect::<Vec<_>>(),
        }))
    }
}

/// Whether the answer goes to a program on the computer of the browser.
fn is_here(redirect: &str) -> bool {
    redirect.starts_with("http:")
}
