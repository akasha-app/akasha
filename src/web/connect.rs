//! Connecting accounts. The person agrees here, with a passkey, and types the
//! keys into a form that the browser sends to Gate: none passes through here.

use super::accounts::ACCOUNTS;
use super::doors::Doors;
use super::html::{Html, html};
use super::pages::Kept;
use super::{Reply, Visit, not_accepted};
use crate::error::{Error, Result};
use crate::outside::Connecting;
use crate::places::make_private;
use akasha_gate::{
    Account, AccountId, By, Confirmed, Connector, KeyForm, NewAccount, SignInAnswer, Way,
};
use serde_json::{Value, json};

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

pub(super) const BELIEVE: &str = "believe";
pub(super) const ASK: &str = "ask";

/// The kind of service the person says the address of.
const ANY: &str = "mcp";
/// As whom Gate signs in where the service lets no program register.
const OWN: &str = "own";

const SIGN_IN: &str = "sign-in";
const KEYS: &str = "keys";

/// How the person goes one way to connect a service, in words.
struct Words {
    title: String,
    steps: Vec<Html>,
    /// How to find out who they are there, where the keys do not say so.
    person: &'static str,
}

/// `site` is where the browser comes back to.
fn words(service: &Connector, way: &Way, site: &str) -> Words {
    let mut steps = Vec::new();
    let mut step = |words: &str| steps.push(html!("{}", words));
    let mut person = "Your id there";
    let title = match (service.service(), way.by) {
        ("slack", By::SignIn) => {
            step(
                "Open https://api.slack.com/apps. Under Your App Configuration Tokens, generate a token for the workspace and copy the access token, which begins with xoxe.",
            );
            step("Go on here, and paste the token on the next page. It is used once and not kept.");
            step("Slack asks you to allow the app, and leads you back.");
            step(INVITE);
            "Slack, with an app that is made for you".into()
        }
        ("slack", By::Keys) => {
            person = "Your member ID";
            step(
                "On the page of the app, choose Install to Workspace and allow it. Then copy the Bot User OAuth Token under OAuth & Permissions, which begins with xoxb-.",
            );
            step(
                "Under Basic Information, App-Level Tokens, generate one with the scope connections:write and copy it. It begins with xapp-.",
            );
            step("In Slack, open your profile and choose Copy member ID in its menu.");
            step("Go on here, and paste the tokens on the next page.");
            step(INVITE);
            "Slack, with an app you make yourself".into()
        }
        ("github", By::SignIn) => {
            step(&format!(
                "At https://github.com/settings/developers, under OAuth Apps, register a new app. Its Authorization callback URL is {site}{BACK}; the rest is up to you, and Expire user access tokens can stay on."
            ));
            step("Generate a client secret there, and copy it and the Client ID.");
            step(
                "Go on here, and paste both on the next page. Where the tokens of the app expire, Gate keeps both in its vault, encrypted, to renew them. Otherwise they are used once and not kept.",
            );
            step("GitHub asks you to allow the app, and leads you back.");
            step(MIGHT);
            "GitHub, with an app of your own".into()
        }
        ("github", By::Keys) => {
            step(
                "At https://github.com/settings/tokens, generate a personal access token (classic) with the scopes repo and project, and give it an end date. GitHub shows its notifications to no other kind.",
            );
            step("Go on here, and paste the token on the next page.");
            step(MIGHT);
            "GitHub, with a token of your own".into()
        }
        ("linear", By::Keys) => {
            step("In the settings of your account at Linear, make a personal API key.");
            step("Go on here, and paste the key on the next page.");
            step(NOTHING);
            step(ASKED);
            "Linear, with a key of your own".into()
        }
        (service @ ("gmail" | "google_calendar"), By::SignIn) => {
            step(&format!(
                "Leave the type at Web application and have the client used for an AI agent. Under Authorized redirect URIs, add {site}{BACK}."
            ));
            step("Agree to what Google asks, and copy the Client ID and the Client secret.");
            step(
                "Go on here, and paste both on the next page. Gate keeps them in its vault, encrypted, to renew the sign-in.",
            );
            step(
                "Google asks you to allow the client, and leads you back. Where its project is only being tested, Google ends the sign-in after seven days.",
            );
            let title = match service {
                "gmail" => {
                    step(
                        "Gate looks every few minutes at the newest conversations in the inbox, and of each with something new the beginning of its latest message arrives. After a pause in which a great many came, the older ones are missing. Mail can be read, sorted and drafted there. You send it yourself.",
                    );
                    "Gmail"
                }
                _ => {
                    step(
                        "Gate looks every few minutes, and what is new or changed in your main calendar for the next seven days arrives.",
                    );
                    "Google Calendar"
                }
            };
            step(ASKED);
            format!("{title}, by signing in at Google")
        }
        (service @ ("linear" | "clickup" | "slite"), By::SignIn) => {
            let title = match service {
                "linear" => "Linear",
                "clickup" => "ClickUp",
                _ => "Slite",
            };
            step("Go on here. There is nothing to type on the next page.");
            step(&format!(
                "{title} asks you to allow Gate, and leads you back."
            ));
            step(NOTHING);
            step(ASKED);
            format!("{title}, by signing in there")
        }
        (ANY, By::SignIn) => {
            step(
                "Say the address of its MCP server: one that begins with https, or one on the computer Akasha runs on, such as http://localhost:4000/mcp.",
            );
            step(
                "Go on here. The service asks you to allow Gate, and leads you back. One that asks nobody to sign in is connected at once.",
            );
            step(NOTHING);
            step(ASKED);
            "Any other service with an MCP server, by signing in there".into()
        }
        (ANY, By::Keys) => {
            step("Get a key or token for its MCP server at the service.");
            step("Go on here, and paste it on the next page.");
            step(NOTHING);
            step(ASKED);
            "Any other service with an MCP server, with a key you have".into()
        }
        (other, By::SignIn) => {
            step("Go on here, and type what is asked for on the next page.");
            step("The service asks you to allow it, and leads you back.");
            format!("{other}, by signing in there")
        }
        (other, By::Keys) => {
            step("Go on here, and paste the keys on the next page.");
            format!("{other}, with keys you have")
        }
    };
    if way.by == By::Keys
        && let Some(definition) = service.app_definition()
    {
        steps.insert(0, app(service.service(), definition));
    }
    if is_of_google(service.service()) && way.by == By::SignIn {
        steps.insert(0, client_at_google());
    }
    Words {
        title,
        steps,
        person,
    }
}

/// Whether the person can sign in again and it stays the same account.
pub(super) fn can_sign_in_again(services: &[Connector], account: &Account) -> bool {
    let service = services.iter().find(|one| one.service() == account.service);
    service.is_some_and(Connector::is_for_the_same)
}

/// Whether the service hands out keys the person can give to the account.
pub(super) fn takes_keys(services: &[Connector], account: &Account) -> bool {
    let service = services.iter().find(|one| one.service() == account.service);
    service.is_some_and(|one| one.ways().iter().any(|way| way.by == By::Keys))
}

/// How the person signs in again to an account there is.
pub(super) fn steps_again(service: &str, site: &str) -> Vec<String> {
    match service {
        "github" => vec![
            format!(
                "At https://github.com/settings/developers, under OAuth Apps, open the app you made. Its Authorization callback URL has to be {site}{BACK}."
            ),
            "Copy its Client ID. GitHub shows a client secret only once, so generate a new one if you did not keep it.".into(),
            "Press the button here, and paste both on the next page. GitHub leads you back.".into(),
        ],
        service if is_of_google(service) => vec![
            format!(
                "At https://console.cloud.google.com/auth/clients, open the client you made. Its Authorized redirect URIs have to name {site}{BACK}."
            ),
            "Copy its Client ID. Google shows a client secret only once, so add a new one if you did not keep it.".into(),
            "Press the button here, and paste both on the next page. Google leads you back.".into(),
        ],
        _ => vec![
            "Press the button here, and go on from the next page.".into(),
            "The service leads you back.".into(),
        ],
    }
}

/// What the secretary gets with an account of GitHub.
const MIGHT: &str = "What is done there is done in your name, with the tools GitHub offers. They can merge, push and delete files and whole repositories wherever you can. Your rules and your answers on the Desk decide what of it happens.";

/// What an account means that Gate has no code for.
const ASKED: &str = "Gate does not know what the tools there do. So you are asked about each call, until you make a rule for the tool, or choose under Accounts to believe what the service says only reads.";

const NOTHING: &str = "Nothing that happens there arrives.";

const INVITE: &str = "Afterwards, invite the app to each channel it should know of, by typing /invite @Akasha there.";

fn is_of_google(service: &str) -> bool {
    matches!(service, "gmail" | "google_calendar")
}

/// One client does for every service of Google, so the link asks for them all.
fn client_at_google() -> Html {
    html!(
        r#"<a href="{}" target="_blank" rel="noopener noreferrer">Make a client at Google</a> that only you can use: choose a new project, or one of your own. Where you have made it before, go on with that one."#,
        "https://console.cloud.google.com/auth/overview/personal?apis=ws,wsmcp,tasksmcp&clientType=web&isAgent=true"
    )
}

/// How the person makes the app the keys are those of.
fn app(service: &str, definition: &str) -> Html {
    let make = match service {
        "slack" => {
            // Slack takes no more room than it needs.
            let short = serde_json::from_str::<Value>(definition);
            let short = short.map_or_else(|_| definition.into(), |json| json.to_string());
            let link = format!(
                "https://api.slack.com/apps?new_app=1&manifest_json={}",
                coded(&short)
            );
            html!(
                r#"<a href="{}" target="_blank" rel="noopener noreferrer">Make the app at Slack</a>: choose the workspace there, look through what is filled in, and choose Create. Where you have made it before, go on with that one."#,
                link
            )
        }
        _ => html!("Make an app at the service from this definition."),
    };
    html!(
        "{}<details><summary>What the app is made from</summary><pre>{}</pre></details>",
        make,
        definition
    )
}

/// The text as a part of an address.
fn coded(text: &str) -> String {
    let coded = text.bytes().map(|byte| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
            char::from(byte).to_string()
        }
        _ => format!("%{byte:02X}"),
    });
    coded.collect()
}

/// What a form calls this way.
fn how(way: &Way) -> &'static str {
    match way.by {
        By::SignIn => SIGN_IN,
        By::Keys => KEYS,
    }
}

/// What a field of Gate's takes, in words.
fn label(field: &str) -> &str {
    match field {
        "setup" => "Access token for configurations (xoxe.…)",
        "bot" => "Bot token (xoxb-…)",
        "app" => "App-level token (xapp-…)",
        "token" => "Key or token",
        "client_id" => "Client ID",
        "client_secret" => "Client secret",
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
            "That belongs to another account there. Nothing was changed; to use it, connect it as a new one."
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
                r#"<p class="faint">This takes a passkey. First <a href="/settings/devices">register one</a>.</p>"#
            )
        }))
    }

    /// Where the MCP server is, and as whom to sign in there.
    fn address_fields(&self, way: &Way) -> Html {
        let own = match way.by {
            By::SignIn => html!(
                r#"<p><label><input type="checkbox" name="client" value="{}"> I registered a client there</label>
                <span class="faint">Only where the service lets no program register by itself. Its address to come back to is {}{}.</span></p>"#,
                OWN,
                self.config.web.origin(),
                BACK
            ),
            By::Keys => Html::none(),
        };
        html!(
            r#"<p><label>Address of its MCP server <input type="text" inputmode="url" name="address" autocomplete="off" autocapitalize="none" spellcheck="false" required></label></p>{}"#,
            own
        )
    }

    pub(super) fn connect_page(&self, doors: &Doors) -> Result<Reply> {
        if let Some(state) = self.query.get("state") {
            return self.finish_sign_in(state);
        }
        let told = self.what_came_of_it();
        let services = self.page.outside.services();
        let (kept, main) = if let Some(instead) = self.no_way_to_change(doors, BACK, CHANGED)? {
            (Kept::Still, instead)
        } else if !self.has_gate() {
            (Kept::Still, self.set_up_form())
        } else if let Ok(services) = services {
            let ways = services.iter().flat_map(|service| {
                let ways = service.ways().into_iter();
                ways.map(move |way| self.way_form(service, &way))
            });
            (Kept::Still, ways.collect())
        } else {
            let main = html!(
                r#"<p class="sheet">Gate starts. {}</p>
                <p class="faint">Where this lasts, <a href="/">the Desk</a> says what is wrong.</p>"#,
                WHILE_IT_STARTS
            );
            (Kept::Live, main)
        };
        let main = html!(
            r##"{}{}<p><a href="/accounts">All accounts</a></p>"##,
            told,
            main
        );
        let page = self.frame("Connect an account", ACCOUNTS, kept, main);
        Ok(Reply::page(page))
    }

    /// What can be connected, and in which ways. Gate says what the person has to
    /// type; the words for it are those of the page.
    pub(super) fn offers_json(&self) -> Result<Value> {
        let offers = self.page.outside.services()?;
        let offers = offers.iter().map(|service| {
            let ways = service.ways().into_iter().map(|way| {
                json!({
                    "how": how(&way),
                    "fields": way.fields,
                    "needs_person": way.needs_person,
                    "needs_address": service.takes_description(),
                })
            });
            json!({
                "service": service.service(),
                "ways": ways.collect::<Vec<_>>(),
                "app_definition": service.app_definition(),
            })
        });
        Ok(offers.collect())
    }

    fn set_up_form(&self) -> Html {
        html!(
            r#"<form method="post" action="/accounts/set-up" class="sheet" data-signs="">{}
            <p>{}</p>
            <button class="main">Set it up</button> <span class="says alarm" role="alert"></span></form>"#,
            self.hidden(),
            KEY_TO_ACCOUNTS
        )
    }

    fn way_form(&self, service: &Connector, way: &Way) -> Html {
        let words = words(service, way, &self.config.web.origin());
        let takes_description = service.takes_description();
        let service = service.service();
        let how = how(way);
        let steps = words.steps.into_iter();
        let steps = steps.map(|step| html!("<li>{}</li>", step));
        let person = match way.needs_person {
            true => html!(
                r#"<p><label>{} <input type="text" name="person" autocomplete="off" required></label></p>"#,
                words.person
            ),
            false => Html::none(),
        };
        let (address, with) = match takes_description {
            true => (self.address_fields(way), "name person address client"),
            false => (Html::none(), "name person"),
        };
        html!(
            r#"<details class="sheet"><summary>{}</summary><ol>{}</ol>
            <form method="post" action="/accounts/connect" data-signs="{}" data-with="{}">{}
            <input type="hidden" name="service" value="{}"><input type="hidden" name="how" value="{}">
            <p><label>What you call it <input type="text" name="name" autocomplete="off" autocapitalize="none" maxlength="32" pattern="[a-z0-9\-]+" title="Lower-case letters, digits and hyphens" required></label></p>{}{}
            <button class="main">Go on</button> <span class="says alarm" role="alert"></span></form></details>"#,
            words.title,
            steps.collect::<Html>(),
            format!("{service} {how}"),
            with,
            self.hidden(),
            service,
            how,
            person,
            address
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
            Some("registration_needed") => alarm(&format!(
                "This service lets no program register by itself. Register a client there, with {}{BACK} as the address to come back to. Then connect it again, and mark that you registered one.",
                self.config.web.origin()
            )),
            Some(why) => alarm(&format!("{} It said: {why}", failure(code))),
            None => alarm(failure(code)),
        }
    }

    fn finish_sign_in(&self, state: &str) -> Result<Reply> {
        let answer = match self.query.get("code") {
            Some(code) => SignInAnswer::Code {
                code: code.into(),
                issuer: self.query.get("iss").map(Into::into),
            },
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
        let mut what = format!("{service} {how} {name} {person}");
        let description = self.form.get("address").map(|address| {
            let client = field("client");
            what += &format!(" {address} {client}");
            let mut description = json!({ "address": address.trim() });
            if !client.is_empty() {
                description["client"] = client.into();
            }
            description
        });
        if !self.is_signed(doors, "/accounts/connect", &what)? {
            return Ok(not_accepted());
        }
        let new = NewAccount {
            name: name.into(),
            service: service.into(),
            person: Some(person.to_owned()).filter(|person| !person.is_empty()),
            description,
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

    pub(super) fn sign_in_again(&self, doors: &Doors) -> Result<Reply> {
        let account = self.form.get("account").unwrap_or_default();
        if !self.is_signed(doors, "/accounts/sign-in", account)? {
            return Ok(not_accepted());
        }
        let what = Connecting::SignInAgain(AccountId::from(account));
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
            true => Ok(Reply::go(ACCOUNTS)),
            false => Err(Error::Unknown("account any more")),
        }
    }

    /// Says which argument of a tool names its target.
    pub(super) fn describe_account(&self, doors: &Doors) -> Result<Reply> {
        let account = self.form.get("account").unwrap_or_default();
        let said = self.form.all("target");
        let signed = format!("{account} {}", said.join(" "));
        if !self.is_signed(doors, "/accounts/describe", &signed)? {
            return Ok(not_accepted());
        }
        let accounts = self.page.outside.accounts()?;
        let found = accounts.iter().find(|one| one.id.as_str() == account);
        let found = found.ok_or(Error::Unknown("account any more"))?;
        let mut description = found.description.clone().ok_or_else(|| {
            Error::Malformed("the targets of this service are known to Gate".into())
        })?;
        let mut tools = description["tools"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for one in said {
            match one.split_once(' ') {
                Some((tool, argument)) => {
                    tools.insert(tool.into(), json!({ "target": argument }));
                }
                None => {
                    tools.remove(one);
                }
            }
        }
        description["tools"] = tools.into();
        let confirmed = Confirmed::by_the_person();
        (self.page.outside).describe(&found.id, description, confirmed)?;
        Ok(Reply::go(ACCOUNTS))
    }

    /// Whether what the service says only reads passes from now on.
    pub(super) fn believe_account(&self, doors: &Doors) -> Result<Reply> {
        let field = |name| self.form.get(name).unwrap_or_default();
        let (account, how) = (field("account"), field("how"));
        let believes = match how {
            BELIEVE => true,
            ASK => false,
            _ => return Err(Error::Malformed("the form is not complete".into())),
        };
        // To be asked more often takes nothing but the login.
        let signed = format!("{account} {how}");
        if believes && !self.is_signed(doors, "/accounts/believe", &signed)? {
            return Ok(not_accepted());
        }
        let accounts = self.page.outside.accounts()?;
        if !accounts.iter().any(|one| one.id.as_str() == account) {
            return Err(Error::Unknown("account any more"));
        }
        self.consent()?.trust(account, believes)?;
        Ok(Reply::go(ACCOUNTS))
    }

    /// The sites a service may lead to. One the person runs here may have a
    /// page of its own that is no https one.
    fn leads_to(&self, what: &Connecting) -> &'static str {
        let description = match what {
            Connecting::SignIn(new) => new.description.clone(),
            Connecting::SignInAgain(id) => {
                let accounts = self.page.outside.accounts().unwrap_or_default();
                let account = accounts.into_iter().find(|one| one.id == *id);
                account.and_then(|one| one.description)
            }
            Connecting::Keys(_) | Connecting::NewKeys(_) => None,
        };
        let address = description.as_ref().and_then(|one| one["address"].as_str());
        // Gate takes no address that begins with http but those of this computer.
        match address {
            // The policy of a page cannot name this host.
            Some(address) if address.starts_with("http://[::1]") => "https: http:",
            Some(address) if address.starts_with("http:") => {
                "https: http://localhost:* http://127.0.0.1:*"
            }
            _ => "https:",
        }
    }

    /// The page the keys are typed on.
    fn key_form(&self, what: Connecting, by: Confirmed) -> Result<Reply> {
        // Which sites a service leads through until the person can sign in is
        // its own.
        let is_sign_in = matches!(what, Connecting::SignIn(_) | Connecting::SignInAgain(_));
        let leads_to = is_sign_in.then(|| self.leads_to(&what).to_owned());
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
        let fields: Vec<Html> = fields.collect();
        let (title, button, says) = match fields.is_empty() {
            true => (
                "Sign in at the service",
                "Go there",
                "This holds once and for 15 minutes.",
            ),
            false => (
                "Hand over the keys",
                "Hand over",
                "This goes to Gate alone, once and within 15 minutes. Nothing else in Akasha gets to see it.",
            ),
        };
        let main = html!(
            r#"<form method="post" action="{}" class="sheet">{}<button class="main">{}</button></form>
            <p class="faint">{}</p>
            <p><a href="/accounts/connect">Leave it</a></p>"#,
            post_to,
            fields.into_iter().collect::<Html>(),
            button,
            says
        );
        let page = self.frame(title, ACCOUNTS, Kept::Still, main);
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
