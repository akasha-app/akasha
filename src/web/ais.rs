//! Other AIs: letting one in, what it is shown, and its end. An AI leads the
//! person's browser here, so that they are signed in proves no wish of theirs.

use super::doors::Doors;
use super::html::{Html, html};
use super::pages::{Kept, hidden_characters, list, time};
use super::{Reply, Visit, not_accepted};
use crate::error::{Error, Result};
use crate::outside::{ASKED_AT, Beyond};
use akasha_gate::{Account, Ai, AiId, Confirmed, Grant, GrantAnswer, ToolRef};
use axum::http::Uri;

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

/// What a tool is called in a form.
fn named(tool: &ToolRef) -> String {
    format!("{}/{}", tool.account.as_str(), tool.tool)
}

impl Visit<'_> {
    pub(super) fn ask_page(&self, doors: &Doors) -> Result<Reply> {
        let id = self.query.get("id").unwrap_or_default();
        let grant = match self.page.outside.grant_asked(id) {
            Ok(grant) => grant,
            Err(error) => return over(error),
        };
        let (leads_to, main) = match self.no_way_to_change(doors, AIS, "Other AIs are let in")? {
            Some(instead) => (None, instead),
            None => (Some(sites(&grant.redirect)), self.ask_form(id)?),
        };
        let main = html!("{}{}", what_it_says(&grant), main);
        let page = self.frame(
            "Another AI asks to be let in",
            "/settings",
            Kept::Still,
            main,
        );
        Ok(Reply {
            leads_to,
            ..Reply::page(page)
        })
    }

    fn ask_form(&self, id: &str) -> Result<Html> {
        Ok(html!(
            r#"<form method="post" action="/ais/let-in" class="sheet" data-signs="{}" data-with="tool" data-always>{}
            <input type="hidden" name="asks" value="{}">{}
            <button class="main">Let it in</button> <span class="says alarm" role="alert"></span></form>
            <form method="post" action="/ais/refuse">{}<input type="hidden" name="asks" value="{}">
            <button>Refuse</button></form>"#,
            id,
            self.hidden(),
            id,
            self.tools(&[])?,
            self.hidden(),
            id
        ))
    }

    /// Every tool there is, those marked that an AI is shown.
    fn tools(&self, shown: &[ToolRef]) -> Result<Html> {
        let outside = &self.page.outside;
        let mut gone = shown.to_vec();
        let mut accounts = Vec::new();
        for account in outside.accounts()? {
            // Of one that is out of order nobody can tell.
            let tools = outside.tools(&account.id).unwrap_or_default();
            let mut kinds = [Vec::new(), Vec::new()];
            for tool in tools {
                let tool_ref = ToolRef {
                    account: account.id.clone(),
                    tool: tool.name,
                };
                let before = gone.len();
                gone.retain(|one| *one != tool_ref);
                let line = mark(&tool_ref, &tool_ref.tool, gone.len() < before);
                kinds[usize::from(tool.reads_only != Some(true))].push(line);
            }
            accounts.push(account_tools(&account, kinds));
        }
        let gone = match gone.is_empty() {
            true => Html::none(),
            false => html!(
                "<fieldset><legend>Not there at the moment</legend>{}</fieldset>",
                gone.iter()
                    .map(|one| mark(one, &named(one), true))
                    .collect::<Html>()
            ),
        };
        let none = match accounts.is_empty() {
            true => html!("<p>No account is connected, so there is nothing to show it yet.</p>"),
            false => html!(
                r#"<p>It is shown what you mark, and nothing else. It reads at once, unless a rule of yours forbids it. Whatever it does beyond that waits for you on the Desk, unless you let it pass by a rule for this AI.</p>"#
            ),
        };
        Ok(html!(
            "{}{}{}",
            none,
            accounts.into_iter().collect::<Html>(),
            gone
        ))
    }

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
            Err(error) => over(error),
        }
    }

    pub(super) fn ais_page(&self, doors: &Doors) -> Result<Reply> {
        let instead = self.no_way_to_change(doors, AIS, "What an AI is shown is changed")?;
        let mut ais = self.page.outside.ais()?;
        ais.reverse();
        let (ended, there): (Vec<_>, Vec<_>) = ais.iter().partition(|ai| ai.ended.is_some());
        let mut lines = Vec::new();
        for ai in there {
            let change = match instead {
                Some(_) => Html::none(),
                None => self.change_form(ai)?,
            };
            lines.push(self.ai_line(ai, change));
        }
        let ended = match ended.is_empty() {
            true => Html::none(),
            false => html!(
                r#"<details id="ended"><summary>Those that are let in no more</summary>{}</details>"#,
                list(ended.into_iter().map(ended_line), "")
            ),
        };
        let main = html!(
            r##"<p>To let one in, give it the address <code>{}/mcp</code>. It then asks for you here.</p>
            {}{}{}<p><a href="/settings#ais">Settings</a></p>"##,
            self.config.web.origin(),
            instead.unwrap_or_else(Html::none),
            list(lines.into_iter(), "No other AI is let in."),
            ended
        );
        let page = self.frame("Other AIs", "/settings", Kept::Still, main);
        Ok(Reply::page(page))
    }

    fn ai_line(&self, ai: &Ai, change: Html) -> Html {
        html!(
            r#"<li><div class="ends"><span>One that {}</span><form method="post" action="/ais/end">{}
            <input type="hidden" name="ai" value="{}"><button>End it</button></form></div>
            <span class="faint">Let in {}, for as long as it does not stay away until {}. It gets its answers at <code>{}</code>. In a rule, <code>who = "{}"</code> means it.</span>{}</li>"#,
            called(ai.calls_itself.as_deref()),
            self.hidden(),
            ai.id.as_str(),
            time(ai.let_in),
            time(ai.until),
            ai.redirect.as_str(),
            ai.id.as_str(),
            change
        )
    }

    fn change_form(&self, ai: &Ai) -> Result<Html> {
        let count = match ai.tools.len() {
            0 => "It is shown nothing".to_owned(),
            1 => "It is shown one tool".to_owned(),
            many => format!("It is shown {many} tools"),
        };
        Ok(html!(
            r#"<details id="{}"><summary>{}</summary>
            <form method="post" action="/ais/change" data-signs="{}" data-with="tool" data-always>{}
            <input type="hidden" name="ai" value="{}">{}
            <button class="main">Show it these</button> <span class="says alarm" role="alert"></span></form></details>"#,
            format!("ai-{}", ai.id.as_str()),
            count,
            ai.id.as_str(),
            self.hidden(),
            ai.id.as_str(),
            self.tools(&ai.tools)?
        ))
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
            Err(error) => over(error),
        }
    }

    pub(super) fn end_ai(&self) -> Result<Reply> {
        let id = self.form.get("ai").unwrap_or_default();
        // It may have ended by itself meanwhile, which is what the person wants.
        self.page.outside.end_ai(&AiId::from(id))?;
        Ok(Reply::go(AIS))
    }

    /// How many there are, and where they are.
    pub(super) fn ais(&self) -> Html {
        let there = match self.page.outside.ais() {
            _ if !self.has_gate() => {
                return html!("<p>Connect an account first.</p>");
            }
            Ok(ais) => ais.iter().filter(|ai| ai.ended.is_none()).count(),
            Err(error) => return html!(r#"<p class="alarm">{}</p>"#, error.to_string()),
        };
        let there = match there {
            0 => "None is let in.".to_owned(),
            1 => "One is let in.".to_owned(),
            many => format!("{many} are let in."),
        };
        html!(
            r#"<p>{} <a href="{}">Let one in, or change what one is shown</a></p>"#,
            there,
            AIS
        )
    }
}

/// What an AI is called, as something it says and nobody checked.
pub(super) fn called(name: Option<&str>) -> Html {
    match name {
        Some(name) => html!("calls itself <q>{}</q>{}", name, hidden_characters(name)),
        None => html!("gives no name"),
    }
}

fn what_it_says(grant: &Grant) -> Html {
    let here = match is_here(&grant.redirect) {
        true => {
            " That is on the computer this browser runs on, and any program there may be behind it."
        }
        false => "",
    };
    html!(
        r#"<div class="sheet"><p>It {}. Nobody checked that: anybody can give this name.</p>
        <p>Whoever gets the answer at <code>{}</code> is let in.{}</p>
        <p><strong>Go on only if you have just told an AI of yours to connect here.</strong> The question is open until {}.</p></div>"#,
        called(grant.calls_itself.as_deref()),
        grant.redirect.as_str(),
        here,
        time(grant.until)
    )
}

fn account_tools(account: &Account, [reads, acts]: [Vec<Html>; 2]) -> Html {
    let kind = |words: &'static str, lines: Vec<Html>| match lines.is_empty() {
        true => Html::none(),
        false => html!(
            r#"<p class="faint">{}</p>{}"#,
            words,
            lines.into_iter().collect::<Html>()
        ),
    };
    html!(
        "<fieldset><legend>{} ({})</legend>{}{}</fieldset>",
        account.name.as_str(),
        account.service.as_str(),
        kind("Only reads", reads),
        kind("Does something", acts)
    )
}

fn mark(tool: &ToolRef, words: &str, is_shown: bool) -> Html {
    let checked = match is_shown {
        true => html!(" checked"),
        false => Html::none(),
    };
    html!(
        r#"<label><input type="checkbox" name="tool" value="{}"{}> {}</label> "#,
        named(tool),
        checked,
        words
    )
}

fn ended_line(ai: &Ai) -> Html {
    html!(
        r#"<li>One that {} <span class="faint"><code>{}</code>, let in {}, ended {}</span></li>"#,
        called(ai.calls_itself.as_deref()),
        ai.id.as_str(),
        time(ai.let_in),
        ai.ended.map(time).unwrap_or_default()
    )
}

fn is_here(redirect: &str) -> bool {
    redirect.starts_with("http:")
}

/// The sites a form may lead to that lets an AI in. A browser holds the page
/// also to what the AI's own site leads on to, which nobody knows here.
fn sites(redirect: &str) -> String {
    let site = redirect.parse::<Uri>().ok().filter(|_| is_here(redirect));
    let site = site.and_then(|uri| {
        // A policy cannot name an address of the sixth version.
        let host = uri.host().filter(|host| !host.starts_with('['))?;
        let port = uri
            .port()
            .map_or_else(String::new, |port| format!(":{port}"));
        Some(format!("http://{host}{port}"))
    });
    match site {
        Some(site) => format!("https: {site}"),
        None if is_here(redirect) => "https: http:".into(),
        None => "https:".into(),
    }
}

fn over(error: Error) -> Result<Reply> {
    let Error::Component { code, .. } = &error else {
        return Err(error);
    };
    Err(match code.as_str() {
        "grant_over" => Error::Unknown("question any more; have the AI ask again"),
        "unknown_ai" => Error::Unknown("AI any more"),
        "unknown_action" | "unknown_account" => {
            Error::Unknown("tool of those you marked any more; look again")
        }
        _ => error,
    })
}
