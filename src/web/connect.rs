//! Connects and disconnects Slack from the Settings page. Gate makes the app and keeps its
//! keys; all that passes here is a token that lapses within the day and the
//! code Slack gives for one use.

use super::html::{Html, html};
use super::{Reply, Visit, pages};
use crate::error::{Error, Result};
use serde_json::Value;

/// Where the form goes, and where Slack leads back to.
pub const PATH: &str = "/connect/slack";

/// Where the form that removes the account goes.
pub const OFF: &str = "/disconnect/slack";

/// The name a new account gets in Gate and its rules.
const ACCOUNT: &str = "slack";

/// The person did not give the app what it asks for.
const REFUSED: &str = "refused";

impl Visit<'_> {
    pub(super) fn begin_slack(&self) -> Result<Reply> {
        let setup = self.form.get("setup").unwrap_or("").trim();
        let back = format!("{}{PATH}", self.address.origin);
        let link = self.gate().and_then(|gate| match self.form.get("account") {
            Some(account) => gate.set_up_slack_again(account, &back, setup),
            None => gate.set_up_slack(ACCOUNT, &back, setup),
        });
        match link {
            Ok(link) => Ok(Reply::page(pages::on_to_slack(self, &link))),
            Err(error) => told(error),
        }
    }

    pub(super) fn finish_slack(&self) -> Result<Reply> {
        let state = self.query.get("state").unwrap_or("");
        let gate = self.gate()?;
        let (done, reply) = match self.query.get("code") {
            Some(code) => (
                gate.set_up_done(state, "code", code),
                Reply::go("/settings#slack"),
            ),
            None => {
                let why = self.query.get("error").unwrap_or("no_code");
                (gate.set_up_done(state, "refused", why), back_with(REFUSED))
            }
        };
        done.map_or_else(told, |()| Ok(reply))
    }

    pub(super) fn end_slack(&self) -> Result<Reply> {
        let account = self.form.get("account").unwrap_or("");
        self.gate()
            .and_then(|gate| gate.disconnect(account))
            .map_or_else(told, |()| Ok(Reply::go("/settings#slack")))
    }

    pub(super) fn slack(&self) -> Html {
        let accounts = self.gate().and_then(|gate| gate.accounts());
        let shown = match accounts {
            Err(Error::Unknown(_)) => not_running(),
            Err(Error::Component { code, .. }) if code == "not_running" => not_running(),
            Err(error) => html!(r#"<p class="alarm">{}</p>"#, error.to_string()),
            Ok(accounts) => match accounts.iter().find(|one| one["kind"] == "slack") {
                Some(account) => html!("{}{}", connected(account), self.change_slack(account)),
                None => self.slack_form(None),
            },
        };
        let why = match self.query.get("slack") {
            Some(code) => html!(r#"<p class="alarm" role="alert">{}</p>"#, words(code)),
            None => Html::none(),
        };
        html!(r#"<h2 id="slack">Slack</h2>{}{}"#, why, shown)
    }

    /// Both are folded, so that neither is done by one press.
    fn change_slack(&self, account: &Value) -> Html {
        let name = account["name"].as_str().unwrap_or_default();
        let app = match account["signed_in"]["app"].as_str() {
            Some(app) => format!("The app {app}"),
            None => "The app".into(),
        };
        html!(
            r#"<details id="slack-again"><summary>Connect again</summary>
            <p>For another workspace, or when the connection does not work any more. The one you have works until you allow the new one, and {}</p>
            <p>The rules of Gate stay. In another workspace a channel they name is the one of that name there, and one that is missing there stops everything in Gate until you mend the rules. Look through them before you change the workspace.</p>{}</details>
            <details id="slack-off"><summary>Disconnect</summary>
            <p>The secretary then neither hears nor answers you in Slack, and Gate forgets the keys. What waits to be sent there is not sent. {}</p>
            <form method="post" action="{}">{}<input type="hidden" name="account" value="{}">
            <button>Disconnect Slack</button></form></details>"#,
            left(&app.replacen('T', "t", 1)),
            self.slack_form(Some(name)),
            left(&app),
            OFF,
            self.hidden(),
            name
        )
    }

    /// The form that connects a new account, or one in the place of `instead`.
    fn slack_form(&self, instead: Option<&str>) -> Html {
        // `localhost` is the only name Gate has Slack lead back to without
        // HTTPS, and the login of one name does not hold for another.
        if self.address.host == "127.0.0.1" {
            let here = format!("http://localhost:{}/settings#slack", self.config.web.port);
            return html!(
                r#"<p>To connect Slack, open this page as <a href="{}">{}</a>.</p>"#,
                here.clone(),
                here
            );
        }
        let instead = match instead {
            Some(name) => html!(r#"<input type="hidden" name="account" value="{}">"#, name),
            None => Html::none(),
        };
        html!(
            r#"<form method="post" action="{}" class="sheet">{}{}
            <ol><li>Open <a href="https://api.slack.com/apps" target="_blank" rel="noopener">your Slack apps</a>. At the end of the page, under “Your App Configuration Tokens”, press “Generate Token” and choose the workspace.</li>
            <li>Copy the access token and paste it here. It lapses within 12 hours and is not kept.</li>
            <li>Press “Connect”, then “Allow” in Slack.</li></ol>
            <label for="setup">Access token</label>
            <input type="password" id="setup" name="setup" autocomplete="off" required>
            <p><button class="main">Connect</button></p></form>"#,
            PATH,
            self.hidden(),
            instead
        )
    }
}

fn not_running() -> Html {
    html!(
        "<p>Gate holds the connection. Start <code>akasha-gate serve</code> and open this page again.</p>"
    )
}

/// Gate has no key that could remove the app at Slack.
fn left(app: &str) -> Html {
    html!(
        r#"{} stays at Slack until you delete it among <a href="https://api.slack.com/apps" target="_blank" rel="noopener">your Slack apps</a>."#,
        app
    )
}

fn connected(account: &Value) -> Html {
    let signed = &account["signed_in"];
    let names = [
        &signed["workspace"],
        &signed["app"],
        &signed["person"]["name"],
    ]
    .map(Value::as_str);
    let to = match names {
        [Some(workspace), Some(app), Some(person)] => {
            format!("Connected to {workspace} as {app}, for {person}.")
        }
        _ => "Connected.".into(),
    };
    let state = match account["listening"] == true {
        true => Html::none(),
        false => html!(r#" <span class="alarm">It does not listen at the moment.</span>"#),
    };
    html!(r#"<p class="sheet">{}{}</p>"#, to, state)
}

/// Leaves the address that holds the code, so that it stays in no history.
fn back_with(code: &str) -> Reply {
    Reply::go(&format!("/settings?slack={code}#slack"))
}

fn told(error: Error) -> Result<Reply> {
    match error {
        Error::Component { code, .. } => Ok(back_with(&code)),
        error => Err(error),
    }
}

/// Anybody can write a link to the page, so nothing of it is repeated.
fn words(code: &str) -> &'static str {
    match code {
        REFUSED => "The app was not allowed in Slack, so nothing changed.",
        "service_refused" => {
            "Slack did not accept the token or the app. Wait a minute, generate a new token and try again."
        }
        "service_unreachable" | "no_answer" => "Slack did not answer. Try again in a while.",
        "unknown_setup" => "This attempt is over. Start again.",
        "malformed_request" => {
            "Gate did not take the token. Paste the access token, which begins with “xoxe.”, or update akasha-gate if it is older than this page."
        }
        "not_allowed" => "This Gate does not let the page do that. Please update akasha-gate.",
        "unknown_account" => "Slack is disconnected already.",
        "not_running" => "Gate stopped. Start `akasha-gate serve` and try again.",
        "account_exists" | "one_account_only" => "Slack is connected already.",
        "missing_permission" => "The app did not get every permission it needs. Try again.",
        _ => "That did not work. `akasha-gate record --text` may tell why.",
    }
}
