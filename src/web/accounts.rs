//! What Gate is connected to, as the page shows it.

use super::connect::{ASK, BACK, BELIEVE, CHANGED, can_sign_in_again, steps_again, takes_keys};
use super::doors::Doors;
use super::html::{Html, html};
use super::pages::{Kept, list};
use super::{ALLOW, Reply, TOOL, Visit, not_accepted};
use crate::consent::{Decision, OfTool, Rule};
use crate::error::{Error, Result};
use crate::outside::{is_in_doubt, is_signed_out};
use akasha_gate::{Account, Connector, Tool};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Where the Desk leads for the accounts whose sign-in has ended.
pub(super) const AGAIN: &str = "/accounts/again";

/// Where the accounts are listed.
pub(super) const ACCOUNTS: &str = "/accounts";

impl Visit<'_> {
    pub(super) fn accounts_page(&self, doors: &Doors) -> Result<Reply> {
        let main = self.accounts(doors)?;
        let page = self.frame("Accounts", ACCOUNTS, Kept::Still, main);
        Ok(Reply::page(page))
    }

    fn accounts(&self, doors: &Doors) -> Result<Html> {
        let instead = self.no_way_to_change(doors, BACK, CHANGED)?;
        let mut consent = self.consent()?;
        let services = self.page.outside.services().unwrap_or_default();
        let mut changes = |account: &Account| -> Result<Html> {
            Ok(match instead {
                Some(_) => Html::none(),
                None => {
                    let trusts = consent.trusts(account.id.as_str())?;
                    self.changes(account, trusts, &services)
                }
            })
        };
        let shown = match self.page.outside.accounts() {
            _ if !self.has_gate() => html!("<p>No account is connected.</p>"),
            Ok(accounts) => {
                let lines: Result<Vec<Html>> = accounts
                    .iter()
                    .map(|one| Ok(account(one, changes(one)?)))
                    .collect();
                list(lines?.into_iter(), "No account is connected.")
            }
            Err(error) => html!(r#"<p class="alarm">{}</p>"#, error.to_string()),
        };
        let record = match self.has_gate() {
            true => html!(r#"<p><a href="/ledger">Everything Gate did</a></p>"#),
            false => Html::none(),
        };
        let connect = instead.unwrap_or_else(|| {
            html!(r#"<p><a href="/accounts/connect">Connect an account</a></p>"#)
        });
        Ok(html!("{}{}{}", shown, connect, record))
    }

    /// Nothing where the service claims of no tool what Gate does not know.
    fn belief(&self, account: &Account, trusts: bool) -> Html {
        let tools = self.page.outside.tools(&account.id).unwrap_or_default();
        let claimed = tools.iter().filter(|tool| is_claimed(tool));
        let claimed: Vec<&str> = claimed.map(|tool| tool.name.as_str()).collect();
        // The person can take it back also while nobody can tell the tools.
        if claimed.is_empty() && !trusts {
            return Html::none();
        }
        let (now, how, words) = match trusts {
            true => (
                "You believe what this service says of its tools: those it says only read pass without a question.",
                ASK,
                "Ask me again",
            ),
            false => (
                "This service says of some tools that they only read. Nobody checked that, so you are asked. Where you believe it, these tools pass without a question, and so does each one it says that of later. A tool that changes something in spite of it would do so unasked. Your rules hold all the same.",
                BELIEVE,
                "Believe it",
            ),
        };
        let named = match claimed.is_empty() {
            true => Html::none(),
            false => html!(
                r#"<details><summary>Tools it says only read</summary><p class="said">{}</p></details>"#,
                claimed.join(", ")
            ),
        };
        let signs = match trusts {
            true => Html::none(),
            false => html!(r#" data-signs="{} {}""#, account.id.as_str(), how),
        };
        html!(
            r#"<p>{}</p>{}<form method="post" action="/accounts/believe"{}>{}
            <input type="hidden" name="account" value="{}"><input type="hidden" name="how" value="{}">
            <button>{}</button> <span class="says alarm" role="alert"></span></form>"#,
            now,
            named,
            signs,
            self.hidden(),
            account.id.as_str(),
            how,
            words
        )
    }

    /// Which argument says where a tool does what it does, for the tools that the
    /// service does not say only read. Nothing where Gate knows that by itself.
    fn targets(&self, account: &Account) -> Html {
        if account.description.is_none() {
            return Html::none();
        }
        let tools = self.page.outside.tools(&account.id).unwrap_or_default();
        let tools = tools.iter().filter(|tool| !is_claimed(tool));
        let lines = tools.filter_map(|tool| {
            let said = tool.target.as_deref();
            let names = names_taken(&tool.schema);
            let options = names.iter().map(|name| {
                let value = format!("{} {name}", tool.name);
                match said == Some(*name) {
                    true => html!(r#"<option value="{}" selected>{}</option>"#, value, *name),
                    false => html!(r#"<option value="{}">{}</option>"#, value, *name),
                }
            });
            (!names.is_empty()).then(|| {
                html!(
                    r#"<p><label>{} <select name="target"><option value="{}">not said</option>{}</select></label></p>"#,
                    tool.name.as_str(),
                    tool.name.as_str(),
                    options.collect::<Html>()
                )
            })
        });
        let lines: Vec<Html> = lines.collect();
        if lines.is_empty() {
            return Html::none();
        }
        html!(
            r#"<details><summary>Where its tools act</summary>
            <p>Say which argument of a tool names the place it acts on, such as a team or a folder. You can then make rules for one place. Gate takes the name as it is written in the call, and does not ask the service about it.</p>
            <form method="post" action="/accounts/describe" data-signs="{}" data-with="target">{}
            <input type="hidden" name="account" value="{}">{}
            <button>Keep this</button> <span class="says alarm" role="alert"></span></form></details>"#,
            account.id.as_str(),
            self.hidden(),
            account.id.as_str(),
            lines.into_iter().collect::<Html>()
        )
    }

    fn changes(&self, account: &Account, trusts: bool, services: &[Connector]) -> Html {
        let again = match can_sign_in_again(services, account) {
            false => Html::none(),
            true => {
                let service = account.service.as_str();
                let steps = steps_again(service, &self.config.web.origin());
                let steps = steps.into_iter().map(|step| html!("<li>{}</li>", step));
                let when = match service {
                    "github" => "it lacks a permission, such as the one for boards",
                    _ => "the service refuses what it should do",
                };
                html!(
                    r#"<p>Sign in again where {}. It stays the same account.</p><ol>{}</ol><div class="row">{}</div>"#,
                    when,
                    steps.collect::<Html>(),
                    self.step(account, "/accounts/sign-in", "Sign in again")
                )
            }
        };
        html!(
            r#"<details id="{}"><summary>Change</summary>{}{}{}<div class="row">{}{}</div>
            <p class="faint">Disconnecting removes its keys and drops what still waits. A rule of yours that names it waits for the next account you connect under this name. What you allowed at the service is taken back there.</p></details>"#,
            format!("account-{}", account.id.as_str()),
            self.belief(account, trusts),
            self.targets(account),
            again,
            match takes_keys(services, account) {
                true => self.step(account, "/accounts/rekey", "Give it new keys"),
                false => Html::none(),
            },
            self.step(account, "/accounts/disconnect", "Disconnect")
        )
    }

    /// A step with the account that takes the passkey.
    fn step(&self, account: &Account, path: &'static str, words: &'static str) -> Html {
        html!(
            r#"<form method="post" action="{}" data-signs="{}">{}
            <input type="hidden" name="account" value="{}"><button>{}</button> <span class="says alarm" role="alert"></span></form>"#,
            path,
            account.id.as_str(),
            self.hidden(),
            account.id.as_str(),
            words
        )
    }

    /// The accounts the person has to sign in to again. `known` are those
    /// Akasha remembers.
    pub(super) fn signed_out(&self, known: &BTreeSet<String>) -> Vec<Account> {
        let mut accounts = self.page.outside.accounts().unwrap_or_default();
        accounts.retain(|one| {
            is_signed_out(one) || is_in_doubt(one) && known.contains(one.id.as_str())
        });
        accounts
    }

    /// Where the person signs in again to what the Desk names.
    pub(super) fn again_page(&self, doors: &Doors) -> Result<Reply> {
        let known = self.consent()?.signed_out()?;
        let services = self.page.outside.services().unwrap_or_default();
        let mut shown = Vec::new();
        for account in &self.signed_out(&known) {
            let (rekey, where_keys) = match takes_keys(&services, account) {
                true => (
                    self.step(account, "/accounts/rekey", "Give it a new token"),
                    html!(
                        r#"<p class="faint">Where you connected it with a token of your own, give it a new one instead.</p>"#
                    ),
                ),
                false => (Html::none(), Html::none()),
            };
            let way = match self.no_way_to_change(doors, AGAIN, CHANGED)? {
                Some(instead) => instead,
                None => {
                    let steps = steps_again(&account.service, &self.config.web.origin());
                    let steps = steps.into_iter().map(|step| html!("<li>{}</li>", step));
                    html!(
                        r#"<ol>{}</ol><div class="row">{}{}</div>{}"#,
                        steps.collect::<Html>(),
                        self.step(account, "/accounts/sign-in", "Sign in again"),
                        rekey,
                        where_keys
                    )
                }
            };
            let stays = match account.tells_news {
                true => {
                    "so nothing goes there and nothing arrives. It stays the same account, with its history and your rules, and Gate then looks for what happened meanwhile."
                }
                false => {
                    "so nothing goes there. It stays the same account, with its history and your rules."
                }
            };
            shown.push(html!(
                r#"<section class="sheet"><h3>Sign in to {} again</h3>
                <p>The sign-in to this account has ended, {}</p>{}</section>"#,
                account.name.as_str(),
                stays,
                way
            ));
        }
        let main = match shown.is_empty() {
            true => html!(r#"<p>Every account is signed in. <a href="/">Back to the Desk</a></p>"#),
            false => shown.into_iter().collect(),
        };
        Ok(Reply::page(self.frame(
            "Sign in again",
            "/",
            Kept::Live,
            main,
        )))
    }

    /// The accounts with their tools and what the rules say of each. What a
    /// service says of itself is marked as such, since nobody checked it.
    pub(super) fn accounts_json(&self) -> Result<Value> {
        if !self.has_gate() {
            return Ok(json!({ "has_gate": false, "rules_read": true, "accounts": [] }));
        }
        let accounts = self.page.outside.accounts()?;
        let services = self.page.outside.services()?;
        let mut consent = self.consent()?;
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
                "address": description.map(|one| &one["address"]),
                "can_sign_in_again": can_sign_in_again(&services, account),
                "takes_keys": takes_keys(&services, account),
                "trusts_claims": consent.trusts(account.id.as_str())?,
                "tools": tools,
            }));
        }
        Ok(json!({ "has_gate": true, "rules_read": rules.is_some(), "accounts": told }))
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

/// The arguments of a tool that can hold a name.
fn names_taken(schema: &Value) -> Vec<&str> {
    let is_name = |kind: &Value| {
        ["string", "integer", "number"]
            .iter()
            .any(|one| kind == one)
    };
    let arguments = schema["properties"].as_object().into_iter().flatten();
    let taken = arguments.filter(|(_, one)| match &one["type"] {
        Value::Array(kinds) => kinds.iter().any(is_name),
        kind => is_name(kind),
    });
    taken.map(|(name, _)| name.as_str()).collect()
}

/// Whether only the service says of it that it reads.
fn is_claimed(tool: &Tool) -> bool {
    tool.reads_only.is_none() && tool.claimed.reads_only == Some(true)
}

fn account(account: &Account, changes: Html) -> Html {
    let signed = &account.signed_in;
    let person = signed.person.as_ref();
    let person = person.map(|who| who.name.as_deref().unwrap_or(&who.id));
    let parts = [
        ("", Some(account.service.as_str())),
        ("in ", signed.workspace.as_deref()),
        ("as ", signed.app.as_deref()),
        ("for ", person),
    ];
    let parts = parts.into_iter();
    let parts = parts.filter_map(|(before, name)| Some(format!("{before}{}", name?)));
    let state = match account.trouble.as_ref().map(|code| code.as_str()) {
        Some("sign_in_ended") => {
            "Its sign-in has ended, so nothing goes there and nothing arrives. The Desk leads you through signing in again."
        }
        Some("keys_missing") => "Its keys are missing, so nothing goes there and nothing arrives.",
        Some("service_unsupported") => "This version of Akasha does not know the service.",
        Some(_) => "It is out of order.",
        None if is_in_doubt(account) => "What happens there does not arrive at the moment.",
        None => "",
    };
    html!(
        r#"<li>{} <span class="faint">{}</span> <span class="alarm">{}</span>{}</li>"#,
        account.name.as_str(),
        parts.collect::<Vec<_>>().join(" "),
        state,
        changes
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use akasha_gate::{SignedInAs, Who};

    fn studio() -> Account {
        Account {
            id: "a1".into(),
            name: "studio".into(),
            service: "slack".into(),
            signed_in: SignedInAs {
                workspace: Some("Paper <Studio>".into()),
                app: Some("akasha".into()),
                person: Some(Who {
                    id: "U1".into(),
                    name: Some("haru".into()),
                }),
            },
            listening: true,
            tells_news: true,
            trouble: None,
            reading: None,
            description: None,
            ended: None,
        }
    }

    #[test]
    fn an_account_is_shown_with_whom_it_is_signed_in_as_and_what_is_wrong() {
        let shown = account(&studio(), Html::none()).into_string();
        assert!(shown.contains("slack in Paper &lt;Studio&gt; as akasha for haru"));
        assert!(!shown.contains("arrive"), "{shown}");
        let away = Account {
            listening: false,
            ..studio()
        };
        assert!(
            account(&away, Html::none())
                .into_string()
                .contains("does not arrive")
        );
        let mute = Account {
            tells_news: false,
            ..away.clone()
        };
        let shown = account(&mute, Html::none()).into_string();
        assert!(!shown.contains("arrive"), "{shown}");
        let locked = Account {
            trouble: Some("keys_missing".parse().unwrap()),
            signed_in: SignedInAs::default(),
            ..away
        };
        let shown = account(&locked, Html::none()).into_string();
        assert!(shown.contains("keys are missing") && shown.contains(">slack<"));
    }
}
