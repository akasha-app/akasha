//! What Gate is connected to, and what its tools may do.

use super::connect::{can_sign_in_again, offers, takes_keys};
use super::doors::Doors;
use super::{ALLOW, Reply, TOOL, Visit, not_accepted};
use crate::consent::{Decision, OfTool, Rule};
use crate::error::{Error, Result};
use crate::outside::{is_in_doubt, is_signed_out};
use akasha_gate::{Account, Connector, Tool};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Where the accounts are listed.
pub(super) const ACCOUNTS: &str = "/accounts";

impl Visit<'_> {
    /// The accounts the person has to sign in to again. `known` are those
    /// Akasha remembers.
    pub(super) fn signed_out(&self, known: &BTreeSet<String>) -> Vec<Account> {
        let mut accounts = self.page.outside.accounts().unwrap_or_default();
        accounts.retain(|one| {
            is_signed_out(one) || is_in_doubt(one) && known.contains(one.id.as_str())
        });
        accounts
    }

    /// The accounts with their tools and what the rules say of each. What a
    /// service says of itself is marked as such, since nobody checked it.
    pub(super) fn accounts_json(&self, doors: &Doors) -> Result<Value> {
        let site = self.config.web.origin();
        let mut all = json!({
            "has_gate": self.has_gate(),
            "keychain": cfg!(target_os = "macos"),
            "passkey": self.has_passkey(doors)?,
            // Gate takes a form from one address alone.
            "elsewhere": (self.address.origin != site).then_some(&site),
            "site": site,
            "rules_read": true,
            "accounts": [],
            "offers": null,
        });
        // While Gate starts there is nothing to tell of but that.
        let Some(services) = self.services() else {
            return Ok(all);
        };
        all["offers"] = offers(&services);
        let accounts = self.page.outside.accounts()?;
        let mut consent = self.consent()?;
        let signed_out = self.signed_out(&consent.signed_out()?);
        // The accounts are told of also where the file is not understood.
        let rules = consent.rules_written().ok();
        let mut told = Vec::new();
        for account in &accounts {
            let signed = &account.signed_in;
            let person = signed.person.as_ref();
            let person = person.map(|who| who.name.as_deref().unwrap_or(&who.id));
            let tools = self.page.outside.tools(&account.id).ok();
            let tools = tools.map(|tools| {
                let tools = tools.iter();
                let tools = tools.map(|tool| tool_json(account, tool, rules.as_deref()));
                tools.collect::<Vec<Value>>()
            });
            let description = account.description.as_ref();
            told.push(json!({
                "id": account.id,
                "name": account.name,
                "service": account.service,
                "signed_in": {
                    "workspace": signed.workspace, "app": signed.app, "person": person,
                },
                "listening": account.listening,
                "tells_news": account.tells_news,
                "trouble": account.trouble,
                "in_doubt": is_in_doubt(account),
                "signed_out": signed_out.iter().any(|one| one.id == account.id),
                "address": description.map(|one| &one["address"]),
                "can_sign_in_again": can_sign_in_again(&services, account),
                "takes_keys": takes_keys(&services, account),
                "trusts_claims": consent.trusts(account.id.as_str())?,
                "tools": tools,
            }));
        }
        all["rules_read"] = rules.is_some().into();
        all["accounts"] = told.into();
        Ok(all)
    }

    /// What can be connected, once Gate runs.
    fn services(&self) -> Option<Vec<Connector>> {
        let services = self.has_gate().then(|| self.page.outside.services());
        services?.ok()
    }

    /// Has one tool of an account pass so many times a day, asked about, or
    /// forbidden, wherever it acts, or go by what else holds.
    pub(super) fn settle_tool(&self, doors: &Doors, now: Timestamp) -> Result<Reply> {
        let wrong = || Error::Malformed("the form is not complete".into());
        let field = |name| self.form.get(name).unwrap_or_default();
        let (id, name, how) = (field("account"), field("tool"), field("how"));
        let per_day = field("per_day");
        let signed = format!("{id} {how} {per_day} {name}");
        let is_signed = match how {
            ALLOW => self.may_let_pass(doors, TOOL, &signed, now)?,
            _ => self.is_signed(doors, TOOL, &signed)?,
        };
        let most = match per_day {
            "" => None,
            number => Some(number.parse().map_err(|_| wrong())?),
        };
        let to = match how {
            ALLOW => Some((Decision::Allow, most)),
            "ask" => Some((Decision::Ask, most)),
            "never" => Some((Decision::Never, most)),
            "usual" if most.is_none() => None,
            _ => return Err(wrong()),
        };
        let accounts = self.page.outside.accounts()?;
        let account = accounts.iter().find(|one| one.id.as_str() == id);
        let account = account.ok_or(Error::Unknown("account any more"))?;
        let tools = self.page.outside.tools(&account.id)?;
        let tool = tools.iter().find(|one| one.name == name);
        let tool = tool.ok_or(Error::Unknown("tool any more"))?;
        if how == ALLOW && knows_target(tool) {
            return Err(Error::Malformed(
                "a rule that allows this tool has to name the place".into(),
            ));
        }
        let directory = self.page.outside.directory();
        let directory = directory.as_deref();
        let about = (account.name.as_str(), name);
        let mut consent = self.consent()?;
        Ok(
            match consent.settle_tool(about, to, is_signed, directory, now)? {
                true => Reply::go(ACCOUNTS),
                false => not_accepted(),
            },
        )
    }

    /// Whether a Gate was ever set up.
    pub(super) fn has_gate(&self) -> bool {
        self.page.places.component("gate").is_dir()
    }
}

/// Whether Gate says where the tool acts, so that a rule can name the place.
/// It knows a tool it has code for, and by a description only the argument.
fn knows_target(tool: &Tool) -> bool {
    tool.target.is_some() || tool.reads_only.is_some()
}

/// `rules` are missing where the file is not understood.
fn tool_json(account: &Account, tool: &Tool, rules: Option<&[Rule]>) -> Value {
    let found = rules.map(|rules| OfTool::find(rules, &account.name, &tool.name, Timestamp::now()));
    let own = found.as_ref().and_then(|found| found.own.as_ref());
    let description = account.description.as_ref();
    json!({
        "name": tool.name,
        "title": tool.claimed.title,
        "description": tool.description,
        "reads_only": tool.reads_only,
        "claims_reads": tool.claimed.reads_only,
        "knows_target": knows_target(tool),
        "target": tool.target,
        "arguments": description.map(|_| names_taken(&tool.schema)),
        "rule": own.map(|rule| rule.decision.name()),
        "per_day": own.and_then(|rule| rule.per_day),
        "other_rules": found.and_then(|found| found.others).map(Decision::name),
    })
}

/// The arguments of a tool that can hold a name. Gate takes none with a colon in
/// its own.
fn names_taken(schema: &Value) -> Vec<&str> {
    let arguments = schema["properties"].as_object().into_iter().flatten();
    let taken = arguments.filter(|(name, one)| !name.contains(':') && can_tell_name(one));
    taken.map(|(name, _)| name.as_str()).collect()
}

/// Whether Gate can read a name from a value of this schema: the value itself, or
/// the `id` or the `key` of an object.
fn can_tell_name(schema: &Value) -> bool {
    let parts = &schema["properties"];
    let choices = ["anyOf", "oneOf"].into_iter();
    let mut choices = choices.filter_map(|key| schema[key].as_array()).flatten();
    can_be_name(schema)
        || ["id", "key"].iter().any(|part| can_be_name(&parts[part]))
        || choices.any(can_tell_name)
}

/// Whether a value of this schema can be a name, also where that is one choice of
/// several, such as a name or nothing.
fn can_be_name(schema: &Value) -> bool {
    let is_name = |kind: &Value| {
        ["string", "integer", "number"]
            .iter()
            .any(|one| kind == one)
    };
    let by_type = match &schema["type"] {
        Value::Array(kinds) => kinds.iter().any(is_name),
        kind => is_name(kind),
    };
    let choices = ["anyOf", "oneOf"].into_iter();
    let mut choices = choices.filter_map(|key| schema[key].as_array()).flatten();
    by_type || choices.any(can_be_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_can_name_the_place_where_it_can_hold_a_name_and_gate_takes_it() {
        let text = json!({ "type": "string" });
        let list = json!({ "type": "array", "items": { "type": "string" } });
        let nothing = json!({ "type": "null" });
        let object = |part: &str, schema: &Value| json!({ "type": "object", "properties": { part: schema } });
        for (argument, schema, is_offered) in [
            ("team", text.clone(), true),
            ("team", json!({ "type": ["null", "integer"] }), true),
            ("team", json!({ "anyOf": [text, nothing] }), true),
            (
                "team",
                json!({ "oneOf": [nothing, { "type": "number" }] }),
                true,
            ),
            ("team", json!({ "anyOf": [list, nothing] }), false),
            ("team", list.clone(), false),
            ("team", json!({}), false),
            ("team:id", text.clone(), false),
            ("team", object("id", &text), true),
            (
                "team",
                json!({ "anyOf": [object("id", &text), object("key", &text)] }),
                true,
            ),
            (
                "team",
                json!({ "oneOf": [object("type", &text), object("id", &text)] }),
                true,
            ),
            ("team", object("name", &text), false),
            ("team", object("id", &object("id", &text)), false),
        ] {
            let schema = json!({ "properties": { argument: schema } });
            let offered = names_taken(&schema);
            assert_eq!(offered == [argument], is_offered, "{schema}");
        }
    }
}
