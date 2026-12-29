//! Connecting accounts. The person agrees here, with a passkey, and types the
//! keys into a form that the browser sends to Gate: none passes through here.

use super::doors::Doors;
use super::html::{Html, html};
use super::pages::Kept;
use super::{Reply, Visit, not_accepted};
use crate::error::{Error, Result};
use crate::outside::Connecting;
use crate::places::make_private;
use akasha_gate::{AccountId, Confirmed, KeyForm, NewAccount, SignInAnswer};

/// Where the browser comes back to, from Gate and from a service.
pub(super) const BACK: &str = "/accounts/connect";

pub(super) const CHANGED: &str = "Accounts are changed";

const KEY_TO_ACCOUNTS: &str = match cfg!(target_os = "macos") {
    true => {
        "Gate holds your accounts and their keys, encrypted. The key to them is made now and kept in the keychain of the computer Akasha runs on, which may ask you for it there."
    }
    false => {
        "Gate holds your accounts and their keys, encrypted. The key to them has to be in AKASHA_GATE_KEY where `akasha serve` was started."
    }
};
const WHILE_IT_STARTS: &str = match cfg!(target_os = "macos") {
    true => {
        "The computer may ask there whether Akasha may use the keychain, which holds the key to your accounts."
    }
    false => "This takes a moment.",
};

/// Gate does not tell how a service can be connected.
struct Way {
    service: &'static str,
    how: &'static str,
    title: &'static str,
    steps: &'static [&'static str],
    /// How to find out who the person is there, where the keys do not say so.
    person: Option<&'static str>,
}

const SIGN_IN: &str = "sign-in";
const KEYS: &str = "keys";

const WAYS: &[Way] = &[
    Way {
        service: "slack",
        how: SIGN_IN,
        title: "Slack, with an app that is made for you",
        steps: &[
            "Open https://api.slack.com/apps. Under Your App Configuration Tokens, generate a token for the workspace and copy the access token, which begins with xoxe.",
            "Go on here, and paste the token on the next page. It is used once and not kept.",
            "Slack asks you to allow the app, and leads you back.",
        ],
        person: None,
    },
    Way {
        service: "slack",
        how: KEYS,
        title: "Slack, with an app you have",
        steps: &[
            "At https://api.slack.com/apps, open the app and copy its bot token, which begins with xoxb-, and an app-level token with the scope connections:write, which begins with xapp-.",
            "Copy your member ID from your Slack profile.",
            "Go on here, and paste the tokens on the next page.",
        ],
        person: Some("Your member ID"),
    },
    Way {
        service: "github",
        how: KEYS,
        title: "GitHub, with a token of your own",
        steps: &[
            "At https://github.com/settings/tokens, generate a personal access token (classic) with the scope repo, and give it an end date. GitHub shows its notifications to no other kind.",
            "Go on here, and paste the token on the next page. What is done with it is done in your name.",
        ],
        person: None,
    },
];

/// What a field of Gate's takes, in words.
fn label(field: &str) -> &str {
    match field {
        "setup" => "Access token for configurations (xoxe.…)",
        "bot" => "Bot token (xoxb-…)",
        "app" => "App-level token (xapp-…)",
        "token" => "Token",
        other => other,
    }
}

/// What came of it, in words. Whoever makes the person open a link chooses the
/// code in it, so an unknown one is not repeated.
fn failure(code: &str) -> &'static str {
    match code {
        "account_exists" => "An account already has this name. Choose another, or disconnect it.",
        "one_account_only" => "Only one account of this service can be connected.",
        "account_differs" => {
            "These keys belong to another account. Nothing was changed; to use them, connect it as a new one."
        }
        "unknown_account" => "This account is not connected any more.",
        "malformed_request" => "Something is missing, or is not of the kind that is asked for.",
        "missing_permission" => "The app or token lacks a permission it needs.",
        "service_refused" => "The service refused.",
        "service_unreachable" => "The service could not be reached.",
        "unknown_setup" => "The time to finish is over, or it was finished before. Begin again.",
        "not_running" => "Gate does not run at the moment.",
        _ => "That did not work.",
    }
}

impl Visit<'_> {
    /// Why nothing of Gate's can be changed from here, if so. `what` is, there
    /// and at the address the page has on the site.
    pub(super) fn no_way_to_change(
        &self,
        doors: &Doors,
        page: &str,
        what: &'static str,
    ) -> Result<Option<Html>> {
        let site = self.config.web.origin();
        if self.address.origin != site {
            let link = format!("{site}{page}");
            return Ok(Some(html!(
                r#"<p class="faint">{} at <a href="{}">{}</a>.</p>"#,
                what,
                link,
                site
            )));
        }
        let missing = !self.has_passkey(doors)?;
        Ok(missing.then(|| {
            html!(
                r#"<p class="faint">This takes a passkey. First <a href="/settings#passkeys">register one</a>.</p>"#
            )
        }))
    }

    pub(super) fn connect_page(&self, doors: &Doors) -> Result<Reply> {
        if let Some(state) = self.query.get("state") {
            return self.finish_sign_in(state);
        }
        let told = self.what_came_of_it();
        let (kept, main) = if let Some(instead) = self.no_way_to_change(doors, BACK, CHANGED)? {
            (Kept::Still, instead)
        } else if !self.has_gate() {
            (Kept::Still, self.set_up_form())
        } else if self.page.outside.accounts().is_err() {
            let main = html!(
                r#"<p class="sheet">Gate starts. {}</p>
                <p class="faint">Where this lasts, <a href="/">the Desk</a> says what is wrong.</p>"#,
                WHILE_IT_STARTS
            );
            (Kept::Live, main)
        } else {
            (
                Kept::Still,
                WAYS.iter().map(|way| self.way_form(way)).collect(),
            )
        };
        let main = html!(
            r##"{}{}<p><a href="/settings#accounts">All accounts</a></p>"##,
            told,
            main
        );
        let page = self.frame("Connect an account", "/settings", kept, main);
        Ok(Reply::page(page))
    }

    fn set_up_form(&self) -> Html {
        html!(
            r#"<form method="post" action="/accounts/set-up" class="sheet" data-signs="" data-always>{}
            <p>{}</p>
            <button class="main">Set it up</button> <span class="says alarm" role="alert"></span></form>"#,
            self.hidden(),
            KEY_TO_ACCOUNTS
        )
    }

    fn way_form(&self, way: &Way) -> Html {
        let steps = way.steps.iter().map(|step| html!("<li>{}</li>", *step));
        let person = match way.person {
            Some(label) => html!(
                r#"<p><label>{} <input type="text" name="person" autocomplete="off" required></label></p>"#,
                label
            ),
            None => Html::none(),
        };
        html!(
            r#"<details class="sheet"><summary>{}</summary><ol>{}</ol>
            <form method="post" action="/accounts/connect" data-signs="{}" data-with="name person" data-always>{}
            <input type="hidden" name="service" value="{}"><input type="hidden" name="how" value="{}">
            <p><label>What you call it <input type="text" name="name" autocomplete="off" autocapitalize="none" maxlength="32" pattern="[a-z0-9\-]+" title="Lower-case letters, digits and hyphens" required></label></p>{}
            <button class="main">Go on</button> <span class="says alarm" role="alert"></span></form></details>"#,
            way.title,
            steps.collect::<Html>(),
            format!("{} {}", way.service, way.how),
            self.hidden(),
            way.service,
            way.how,
            person
        )
    }

    fn what_came_of_it(&self) -> Html {
        let alarm = |words: &str| html!(r#"<p class="alarm" role="alert">{}</p>"#, words);
        if let Some(id) = self.query.get("connected") {
            let accounts = self.page.outside.accounts().unwrap_or_default();
            let account = accounts.iter().find(|one| one.id.as_str() == id);
            return account.map_or_else(Html::none, |one| {
                html!(
                    r#"<p class="sheet" role="status">{} is connected.</p>"#,
                    one.name.as_str()
                )
            });
        }
        if self.query.get("refused").is_some() {
            return alarm("It was not allowed at the service, so nothing was connected.");
        }
        let Some(code) = self.query.get("failed") else {
            return Html::none();
        };
        let is_word = |why: &&str| {
            let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
            (1..=64).contains(&why.len()) && why.bytes().all(word)
        };
        match self.query.get("why").filter(is_word) {
            Some(why) => alarm(&format!("{} It said: {why}", failure(code))),
            None => alarm(failure(code)),
        }
    }

    fn finish_sign_in(&self, state: &str) -> Result<Reply> {
        let answer = match self.query.get("code") {
            Some(code) => SignInAnswer::Code(code.into()),
            None => SignInAnswer::Refused,
        };
        // On to an address without the code, which the browser keeps.
        Ok(match self.page.outside.finish_sign_in(state, answer) {
            Ok(Some(account)) => Reply::go(&format!("{BACK}?connected={}", account.as_str())),
            Ok(None) => Reply::go(&format!("{BACK}?refused")),
            Err(error) => failed(error)?,
        })
    }

    pub(super) fn set_up_gate(&self, doors: &Doors) -> Result<Reply> {
        if !self.is_signed(doors, "/accounts/set-up", "")? {
            return Ok(not_accepted());
        }
        make_private(&self.page.places.component("gate"))?;
        Ok(Reply::go(BACK))
    }

    pub(super) fn connect_account(&self, doors: &Doors) -> Result<Reply> {
        let field = |name| self.form.get(name).unwrap_or_default();
        let (service, how) = (field("service"), field("how"));
        let (name, person) = (field("name"), field("person"));
        // As the page puts it together.
        let what = format!("{service} {how} {name} {person}");
        if !self.is_signed(doors, "/accounts/connect", &what)? {
            return Ok(not_accepted());
        }
        let new = NewAccount {
            name: name.into(),
            service: service.into(),
            person: Some(person.to_owned()).filter(|person| !person.is_empty()),
            replace: false,
        };
        let what = match how {
            SIGN_IN => Connecting::SignIn(new),
            KEYS => Connecting::Keys(new),
            _ => return Err(Error::Malformed("the form is not complete".into())),
        };
        self.key_form(what, Confirmed::by_the_person())
    }

    pub(super) fn rekey_account(&self, doors: &Doors) -> Result<Reply> {
        let account = self.form.get("account").unwrap_or_default();
        if !self.is_signed(doors, "/accounts/rekey", account)? {
            return Ok(not_accepted());
        }
        let what = Connecting::NewKeys(AccountId::from(account));
        self.key_form(what, Confirmed::by_the_person())
    }

    pub(super) fn disconnect_account(&self, doors: &Doors) -> Result<Reply> {
        let account = self.form.get("account").unwrap_or_default();
        if !self.is_signed(doors, "/accounts/disconnect", account)? {
            return Ok(not_accepted());
        }
        let account = AccountId::from(account);
        let confirmed = Confirmed::by_the_person();
        match self.page.outside.disconnect(&account, confirmed)? {
            true => Ok(Reply::go("/settings#accounts")),
            false => Err(Error::Unknown("account any more")),
        }
    }

    /// The page the keys are typed on.
    fn key_form(&self, what: Connecting, by: Confirmed) -> Result<Reply> {
        // Which sites a service leads through until the person can sign in is
        // its own.
        let leads_to = matches!(what, Connecting::SignIn(_)).then(|| "https:".to_owned());
        let form = match self.page.outside.connect(what, BACK, by) {
            Ok(form) => form,
            Err(error) => return failed(error),
        };
        let KeyForm {
            fields, post_to, ..
        } = form;
        let fields = fields.iter().enumerate().map(|(n, field)| {
            let id = format!("key-{n}");
            html!(
                r#"<p><label for="{}">{}</label><input type="password" id="{}" name="{}" autocomplete="off" required></p>"#,
                id.clone(),
                label(field),
                id,
                field.as_str()
            )
        });
        let main = html!(
            r#"<form method="post" action="{}" class="sheet">{}<button class="main">Hand over</button></form>
            <p class="faint">This goes to Gate alone, once and within 15 minutes. Nothing else in Akasha gets to see it.</p>
            <p><a href="/accounts/connect">Leave it</a></p>"#,
            post_to,
            fields.collect::<Html>()
        );
        let page = self.frame("Hand over the keys", "/settings", Kept::Still, main);
        Ok(Reply {
            leads_to,
            ..Reply::page(page)
        })
    }
}

fn failed(error: Error) -> Result<Reply> {
    match error {
        Error::Component { code, .. } => Ok(Reply::go(&format!("{BACK}?failed={code}"))),
        other => Err(other),
    }
}
