//! Connecting accounts. The person agrees here, with a passkey, and types the
//! keys into a form that the browser sends to Gate: none passes through here.

use super::accounts::ACCOUNTS;
use super::doors::Doors;
use super::{Reply, Visit, front, not_accepted};
use crate::error::{Error, Result};
use crate::outside::Connecting;
use crate::places::make_private;
use akasha_gate::{Account, AccountId, By, Confirmed, Connector, NewAccount, SignInAnswer, Way};
use serde_json::{Value, json};
use url::Url;

/// Where the browser comes back to, from Gate and from a service.
pub(super) const BACK: &str = "/accounts/connect";

const BELIEVE: &str = "believe";
const ASK: &str = "ask";

const SIGN_IN: &str = "sign-in";
const KEYS: &str = "keys";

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

/// What a form calls this way.
fn how(way: &Way) -> &'static str {
    match way.by {
        By::SignIn => SIGN_IN,
        By::Keys => KEYS,
    }
}

/// What can be connected, and in which ways. Gate says what the person has to
/// type; the words for it are those of the page.
pub(super) fn offers(services: &[Connector]) -> Value {
    let offers = services.iter().map(|service| {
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
    offers.collect()
}

impl Visit<'_> {
    /// Where Gate and the services lead back to. The page tells what came of it.
    pub(super) fn connect_page(&self) -> Result<Reply> {
        match self.query.get("state") {
            Some(state) => self.finish_sign_in(state),
            None => Ok(self.index()),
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
            Ok(Some(account)) => {
                let noted = self.consent();
                let noted = noted.and_then(|mut one| one.note_signed_in(account.as_str()));
                // The sign-in is done all the same, and its code works only once.
                if let Err(error) = noted {
                    eprintln!("akasha: {error}");
                }
                Reply::go(&format!("{BACK}?connected={}", account.as_str()))
            }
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
        // Joined by spaces, one list could be told as another.
        let signed = format!("{account} {}", json!(said));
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
        match address.is_some_and(is_here) {
            // No policy can name `[::1]`, and one for every http site would let the
            // form go to any of them.
            true => "https: http://localhost:* http://127.0.0.1:*",
            false => "https:",
        }
    }

    /// The page the keys are typed on. They go to Gate without passing through
    /// here.
    fn key_form(&self, what: Connecting, by: Confirmed) -> Result<Reply> {
        // Which sites a service leads through until the person can sign in is
        // its own.
        let is_sign_in = matches!(what, Connecting::SignIn(_) | Connecting::SignInAgain(_));
        let leads_to = is_sign_in.then(|| self.leads_to(&what).to_owned());
        let (service, name) = self.named(&what);
        let form = match self.page.outside.connect(what, BACK, by) {
            Ok(form) => form,
            Err(error) => return failed(error),
        };
        // The page that asks for it cannot draw this one in its place: which
        // sites a form may lead to is fixed once a page is there.
        let told = json!({ "keys": {
            "post_to": form.post_to,
            "fields": form.fields,
            "service": service,
            "name": name,
        } });
        Ok(Reply {
            leads_to,
            ..front::index(self.config.language(), &self.proof(), &told)
        })
    }

    /// The service and the account that is connected or connected anew.
    fn named(&self, what: &Connecting) -> (String, String) {
        match what {
            Connecting::SignIn(new) | Connecting::Keys(new) => {
                (new.service.clone(), new.name.clone())
            }
            Connecting::SignInAgain(id) | Connecting::NewKeys(id) => {
                let accounts = self.page.outside.accounts().unwrap_or_default();
                let account = accounts.into_iter().find(|one| one.id == *id);
                account.map_or_else(Default::default, |one| (one.service, one.name))
            }
        }
    }
}

/// Whether a service is on this computer, by the names Gate knows for it. Gate
/// reads the address in this way as well, and takes some that are no strict URI.
fn is_here(address: &str) -> bool {
    let address = Url::parse(address).ok();
    let host = address.as_ref().and_then(Url::host_str);
    host.is_some_and(|host| ["localhost", "127.0.0.1", "[::1]"].contains(&host))
}

fn failed(error: Error) -> Result<Reply> {
    match error {
        Error::Component { code, .. } => Ok(Reply::go(&format!("{BACK}?failed={code}"))),
        other => Err(other),
    }
}
