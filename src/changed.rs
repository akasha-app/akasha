//! What happened to a thing in a service that is not a chat, such as a comment
//! on an issue, as Gate hands it over.

use axum::http::Uri;
use serde_json::{Value, json};

/// An arrival of the kind `change`. What was erased of it is null.
#[derive(Clone, Copy)]
pub struct Changed<'a>(&'a Value);

impl<'a> Changed<'a> {
    pub fn of(arrival: &'a Value) -> Option<Self> {
        (arrival["kind"] == "change").then_some(Self(arrival))
    }

    fn text(self, value: &'a Value) -> Option<&'a str> {
        value.as_str().filter(|text| !text.is_empty())
    }

    fn item(self) -> &'a Value {
        &self.0["item"]
    }

    /// Names the thing it happened to, among all accounts.
    pub fn entity(self) -> Option<String> {
        let account = self.text(&self.0["account"])?;
        Some(format!("{account}/{}", self.text(&self.item()["id"])?))
    }

    /// When it happened.
    pub fn at(self) -> Option<&'a str> {
        self.text(&self.0["at"])
    }

    /// What was written there.
    pub fn written(self) -> &'a str {
        self.0["text"].as_str().unwrap_or_default()
    }

    /// Whether only the beginning of it came.
    pub fn is_cut(self) -> bool {
        self.0["cut"] == true
    }

    /// What happened. Services add words of their own for it.
    pub fn what(self) -> &'static str {
        match self.0["what"].as_str() {
            Some("created") => "created",
            Some("commented") => "commented",
            Some("reviewed") => "reviewed",
            _ => "changed",
        }
    }

    /// Who did it, as the service names them.
    pub fn by(self) -> Option<&'a str> {
        self.text(&self.0["user_name"])
    }

    /// What it happened to, in one line.
    pub fn thing(self) -> String {
        let (place, name) = (&self.0["place"]["name"], &self.item()["name"]);
        let (place, name) = (self.text(place), self.text(name));
        // Many a name begins with the place.
        let place = place.filter(|place| !name.is_some_and(|name| name.contains(place)));
        let title = self.text(&self.item()["title"]);
        let parts: Vec<&str> = [place, name, title].into_iter().flatten().collect();
        parts.join(" · ")
    }

    /// What it is about and what was written.
    pub fn cue(self) -> String {
        format!("{}\n{}", self.thing(), self.written())
            .trim()
            .into()
    }

    /// Everything a model is shown of it beside the text, under names that
    /// stand beside those of any item. Others chose most of the words in it.
    pub fn facts(self) -> Vec<(&'static str, Value)> {
        let item = self.item();
        let assignees = item["assignees"].as_array().into_iter().flatten();
        let names: Vec<&Value> = assignees.clone().map(|one| &one["name"]).collect();
        let is_the_persons = assignees.clone().any(|one| one["is_the_person"] == true);
        let made_for = self.text(&self.0["about"]["subject"]);
        let made_for = made_for.filter(|subject| subject.starts_with("task:"));
        vec![
            ("service", self.0["service"].clone()),
            ("what", self.what().into()),
            ("item_kind", item["kind"].clone()),
            ("name", item["name"].clone()),
            ("title", item["title"].clone()),
            ("place", self.0["place"]["name"].clone()),
            ("state", item["state"].clone()),
            ("closed", item["closed"].clone()),
            ("assignees", json!((!names.is_empty()).then_some(names))),
            (
                "assigned_to_the_person",
                json!(is_the_persons.then_some(true)),
            ),
            ("due", item["due"].clone()),
            ("for_person", self.0["for_person"].clone()),
            ("reason", self.0["reason"].clone()),
            ("made_for", json!(made_for)),
            ("cut", json!(self.is_cut().then_some(true))),
        ]
    }

    /// Where to look at it, with the host that leads to. Only what a browser
    /// opens there and nowhere else counts.
    pub fn link(self) -> Option<(&'a str, String)> {
        let link = self.text(&self.0["link"]);
        host(link.or_else(|| self.text(&self.item()["link"]))?)
    }
}

/// The link with the host it leads to, where a browser opens it there and
/// nowhere else.
pub(crate) fn host(link: &str) -> Option<(&str, String)> {
    let uri: Uri = link.parse().ok()?;
    let host = uri.host().filter(|host| !host.is_empty())?;
    // What stands before an @ looks like the host and is none.
    let is_plain = !uri.authority()?.as_str().contains('@');
    let is_safe = uri.scheme_str() == Some("https") && is_plain;
    is_safe.then(|| (link, host.to_owned()))
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::inbox::Item;
    use serde_json::{Value, json};

    /// A comment on an issue as Gate hands it over, unless `with` says
    /// otherwise.
    pub(crate) fn arrival(with: Value) -> Value {
        let mut arrival = json!({
            "id": "work-github:comment:991", "kind": "change", "account": "work-github",
            "arrived": "2026-12-21T09:00:40Z", "at": "2026-12-21T08:10:00Z",
            "service": "github", "what": "commented",
            "item": {
                "id": "issue:55", "kind": "issue", "name": "acme/press#12",
                "title": "Proof PX-17 is torn", "state": "open", "closed": false,
                "assignees": [{ "id": "7", "name": "rin", "is_the_person": true }],
                "due": null, "link": "https://github.example/acme/press/issues/12",
            },
            "place": { "id": "repo:3", "name": "acme/press" },
            "user": "8", "user_name": "mika", "by": "other",
            "text": "It tears at the fold.",
            "link": "https://github.example/acme/press/issues/12#issuecomment-991",
            "for_person": true, "reason": "mention", "person": false, "direct": false,
        });
        for (name, value) in with.as_object().unwrap() {
            arrival[name] = value.clone();
        }
        arrival
    }

    /// The same as an item of the Inbox.
    pub(crate) fn item(n: i64, with: Value) -> Item {
        serde_json::from_value(json!({
            "n": n, "id": format!("gate-{n}"), "source": "gate", "kind": "gate",
            "entity": "work-github/issue:55", "change": "arrived",
            "observed_at": "2026-12-21T09:00:41Z", "state": "unread",
            "updated": "2026-12-21T09:00:41Z", "flow": "gate:work-github/issue:55",
            "arrival": arrival(with),
        }))
        .unwrap()
    }
}
