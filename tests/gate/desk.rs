//! The browser of the person, with a passkey of its own.

use crate::wire::{self, Answer};
use akasha::places::Places;
use akasha::web;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::cell::Cell;

const HOST: &str = "localhost";
/// The person was there, and the device made sure of who it is.
const PRESENT_AND_VERIFIED: u8 = 0x05;

pub struct Browser {
    port: u16,
    cookie: String,
    device: SigningKey,
    counter: Cell<u32>,
}

impl Browser {
    /// One the person is logged in with, and has registered a passkey of.
    pub fn of(places: &Places, port: u16) -> Self {
        let mut browser = Self {
            port,
            cookie: String::new(),
            device: SigningKey::from_slice(&[7; 32]).unwrap(),
            counter: Cell::new(0),
        };
        let code = web::login(places).unwrap()["code"].clone();
        let form = [("code", code.as_str().unwrap())];
        let answer = browser.post("/login", &form);
        let cookie = answer.header("set-cookie").expect(&answer.body);
        browser.cookie = cookie.split(';').next().unwrap().into();
        browser.register();
        browser
    }

    fn origin(&self) -> String {
        format!("http://{HOST}:{}", self.port)
    }

    pub fn open(&self, path: &str) -> Answer {
        let path = path.strip_prefix(&self.origin()).unwrap_or(path);
        let head = format!("GET {path} HTTP/1.1\r\nCookie: {}", self.cookie);
        wire::ask(self.port, &head, "")
    }

    pub fn post(&self, path: &str, fields: &[(&str, &str)]) -> Answer {
        let head = format!(
            "POST {path} HTTP/1.1\r\nOrigin: {}\r\nCookie: {}\r\nContent-Type: application/x-www-form-urlencoded",
            self.origin(),
            self.cookie
        );
        let fields = fields.iter().map(|(name, value)| {
            let value: String = value.bytes().map(|b| format!("%{b:02X}")).collect();
            format!("{name}={value}")
        });
        wire::ask(self.port, &head, &fields.collect::<Vec<_>>().join("&"))
    }

    /// Sends a step with the answer of the passkey to `signs`, as the page does.
    pub fn step(&self, path: &str, fields: &[(&str, &str)], signs: &str) -> Answer {
        let mut all = vec![("proof".to_owned(), self.proof())];
        let fields = fields.iter();
        all.extend(fields.map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
        all.extend(self.signed("webauthn.get", &format!("{path} {signs}")));
        let all: Vec<_> = all.iter().map(|(one, two)| (&**one, &**two)).collect();
        self.post(path, &all)
    }

    /// Hands the keys over on the page that asks for them.
    pub fn hand_over(&self, page: &Answer, keys: &[(&str, &str)]) -> Answer {
        let asked = &only_here(page)["keys"];
        let to = asked["post_to"].as_str();
        self.post(to.unwrap_or_else(|| panic!("{}", page.body)), keys)
    }

    /// The accounts, as the page reads them.
    pub fn accounts(&self) -> Vec<Value> {
        let all: Value = serde_json::from_str(&self.open("/api/accounts").body).unwrap();
        all["accounts"].as_array().unwrap().clone()
    }

    pub fn account(&self, name: &str) -> Option<Value> {
        let mut all = self.accounts().into_iter();
        all.find(|one| one["name"] == name)
    }

    /// What waits for the person, as the page reads it.
    pub fn desk(&self) -> Value {
        serde_json::from_str(&self.open("/api/desk").body).unwrap()
    }

    /// Whether something in what waits says it.
    pub fn is_asked(&self, says: &str) -> bool {
        self.desk()["actions"].to_string().contains(says)
    }

    /// The action that waits and says it.
    pub fn action(&self, says: &str) -> Value {
        let desk = self.desk();
        let mut actions = desk["actions"].as_array().unwrap().iter();
        let action = actions.find(|one| one.to_string().contains(says));
        action
            .unwrap_or_else(|| panic!("nothing says {says}: {desk}"))
            .clone()
    }

    /// Settles the action that says it, as the page does.
    pub fn settle(&self, says: &str, typed: &[(&str, &str)]) -> Answer {
        let action = self.action(says);
        let reference = action["ref"].as_str().unwrap();
        let mut fields = vec![("proof".to_owned(), self.proof())];
        fields.push(("ref".into(), reference.into()));
        fields.extend(typed.iter().map(|(name, value)| {
            let name = match *name {
                "text" => format!("text:{reference}"),
                name => name.into(),
            };
            (name, (*value).into())
        }));
        if typed.iter().any(|(name, _)| *name == "again") {
            fields.extend(self.signed("webauthn.get", &format!("/actions {reference}")));
        }
        let fields: Vec<_> = fields.iter().map(|(one, two)| (&**one, &**two)).collect();
        self.post("/actions", &fields)
    }

    /// Shows the other AI that asks or was let in these tools, as the page does.
    pub fn show_ai(&self, path: &str, field: &str, id: &str, tools: &[&str]) -> Answer {
        let mut fields = vec![(field, id)];
        fields.extend(tools.iter().map(|tool| ("tool", *tool)));
        self.step(path, &fields, &format!("{id} {}", tools.join(" ")))
    }

    /// By which a form is known to come from the page.
    pub fn proof(&self) -> String {
        let page = self.open("/").body;
        between(&page, r#"<meta name="akasha-proof" content=""#, "\"").to_owned()
    }

    fn register(&self) {
        let mut fields = self.signed("webauthn.create", "");
        let key = self.device.verifying_key().to_public_key_der().unwrap();
        fields.push(("key".into(), hex(key.as_bytes())));
        fields.push(("proof".into(), self.proof()));
        let fields: Vec<_> = fields.iter().map(|(one, two)| (&**one, &**two)).collect();
        let answer = self.post("/passkey/register", &fields);
        assert_eq!(answer.status, 303, "{}", answer.body);
    }

    /// How often the passkey answered.
    pub fn answered(&self) -> u32 {
        self.counter.get()
    }

    /// What the passkey answers to that purpose. Nothing where the page says
    /// that an earlier answer holds.
    fn signed(&self, act: &str, purpose: &str) -> Vec<(String, String)> {
        let asked = self.post("/passkey/challenge", &[("purpose", purpose)]);
        let asked: Value = serde_json::from_str(&asked.body).unwrap();
        if asked["holds"] == true {
            return Vec::new();
        }
        let challenge = asked["challenge"].as_str().unwrap();
        let client = json!({
            "type": act, "challenge": base_of_url(&unhex(challenge)),
            "origin": self.origin(), "crossOrigin": false,
        });
        let client = client.to_string();
        self.counter.set(self.counter.get() + 1);
        let mut data = Sha256::digest(HOST).to_vec();
        data.push(PRESENT_AND_VERIFIED);
        data.extend(self.counter.get().to_be_bytes());
        let mut signs = data.clone();
        signs.extend(Sha256::digest(&client));
        let signature: Signature = self.device.sign(&signs);
        let fields = [
            ("challenge", challenge.into()),
            ("id", "a1".into()),
            ("client_data", hex(client.as_bytes())),
            ("authenticator_data", hex(&data)),
            ("signature", hex(signature.to_der().as_bytes())),
        ];
        fields.map(|(name, value)| (name.to_owned(), value)).into()
    }
}

pub fn between<'a>(text: &'a str, before: &str, after: &str) -> &'a str {
    let rest = text
        .split_once(before)
        .unwrap_or_else(|| panic!("no {before}: {text}"))
        .1;
    rest.split(after).next().unwrap()
}

/// What the server told with this very page.
fn only_here(page: &Answer) -> Value {
    let told = between(&page.body, r#"name="akasha-told" content=""#, "\"");
    let told = told.replace("&quot;", "\"").replace("&lt;", "<");
    serde_json::from_str(&told.replace("&gt;", ">").replace("&amp;", "&")).unwrap_or_default()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    let two = |at| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(two).collect()
}

/// As the browser writes a challenge down.
fn base_of_url(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let bits: Vec<u8> = bytes
        .iter()
        .flat_map(|byte| (0..8).rev().map(move |at| byte >> at & 1))
        .collect();
    let letter = |six: &[u8]| {
        let value = (0..6).fold(0, |value, at| value << 1 | six.get(at).unwrap_or(&0));
        char::from(LETTERS[usize::from(value)])
    };
    bits.chunks(6).map(letter).collect()
}
