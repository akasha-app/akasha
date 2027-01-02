//! An action somebody asks about, as far as whoever carries it out knows it.
//! What is not known is unset, and never taken for harmless.

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    /// Names this one action. Asked about again, such as after a restart, it
    /// has the same.
    pub id: String,
    /// Grows when whoever carries it out asks anew, such as after it changed.
    pub round: u32,
    pub caller: Caller,
    /// The kind of service, such as `slack`.
    pub service: String,
    /// The name the person gave the account.
    pub account: String,
    /// Which account that was when it was asked, since another can be
    /// connected under the name.
    pub connection: String,
    pub tool: String,
    pub arguments: Value,
    /// What it is done to. Empty where that is not known.
    pub targets: Vec<Target>,
    pub facts: Facts,
    /// The service says that it only reads. Nobody checked that, so it is no
    /// fact.
    #[serde(default)]
    pub claims_to_read: bool,
    /// Who sees it.
    pub reach: Option<Reach>,
    /// Whom it notifies besides those.
    pub notifies: Option<Vec<String>>,
    pub acts_as: Option<ActsAs>,
    /// What is done, such as “Post a message”.
    pub summary: Option<String>,
    /// The text as others will see it.
    pub shows: Option<String>,
    /// A JSON pointer to the argument that holds a text the person may write anew.
    pub wording: Option<String>,
    /// The task or conversation the run is for.
    pub subject: String,
    pub run: Option<String>,
    /// The conversation it answers in.
    pub replies_in: Option<String>,
    /// Why, in the words of whoever asks for it.
    pub reason: Option<String>,
    /// When it is of no use any more.
    pub until: Option<Timestamp>,
    /// The same was tried before, and nobody can tell whether it happened.
    pub may_have_happened: bool,
}

/// Who wants it done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Caller {
    /// A run of the secretary's.
    Secretary,
    /// Akasha itself, such as to show how work goes.
    Akasha,
    /// Another AI the person let in.
    Ai {
        id: String,
        /// It chose the name itself, so nothing may go by it.
        name: String,
    },
}

impl Caller {
    /// Whether it is the same one, whatever it calls itself now.
    pub(super) fn is(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ai { id, .. }, Self::Ai { id: other, .. }) => id == other,
            _ => self == other,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    /// The service's own identity, which a new name does not change.
    pub id: String,
    pub name: String,
    /// The identities of what it lies in, such as a space or an owner.
    #[serde(default)]
    pub within: Vec<String>,
    /// Whether it may lie in more than that.
    #[serde(default)]
    pub unsure: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    pub only_reads: Option<bool>,
    pub reaches_others: Option<bool>,
    pub can_be_undone: Option<bool>,
}

impl Facts {
    fn class(self) -> Class {
        match self {
            Self {
                only_reads: Some(true),
                ..
            } => Class::Read,
            Self {
                reaches_others: Some(false),
                can_be_undone: Some(true),
                ..
            } => Class::Private,
            Self {
                reaches_others: Some(false),
                ..
            } => Class::Final,
            _ => Class::Reaching,
        }
    }

    /// Whether nobody can say what it does.
    fn are_unknown(self) -> bool {
        self.only_reads.is_none() && self.reaches_others.is_none()
    }
}

/// How far an action went when it was agreed to. Its text is left out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Agreed {
    #[serde(flatten)]
    pub facts: Facts,
    /// Earlier versions wrote down the facts alone.
    extent: Option<Extent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Extent {
    targets: Vec<String>,
    reach: Option<Reach>,
    notifies: Option<Vec<String>>,
    acts_as: Option<ActsAs>,
}

impl Agreed {
    /// Takes the rest from the round it was asked about in since, where only the
    /// facts were written down.
    pub fn completed_by(self, since: &Action) -> Self {
        Self {
            extent: self.extent.or_else(|| since.agreed().extent),
            ..self
        }
    }

    /// Whom it reached, by name, as far as that is somebody's text.
    pub fn texts(&self) -> Value {
        let extent = self.extent.as_ref();
        json!(extent.map(|it| (&it.reach, &it.notifies)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActsAs {
    /// Others take it for what the person did themselves.
    Person,
    /// It appears under the name of the secretary's app.
    App,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reach {
    /// Such as “public channel”.
    pub kind: String,
    /// Whether anybody at all can see it. Nobody is counted then.
    pub public: bool,
    pub people: usize,
    /// How many of them come from outside.
    pub outside: usize,
    pub apps: usize,
    /// Everyone who may see it besides the person, programs included.
    pub members: Vec<String>,
}

impl Reach {
    /// Whether anybody but the person can see it.
    fn is_seen(&self) -> bool {
        self.public || self.people > 0 || self.apps > 0 || !self.members.is_empty()
    }

    /// Whether somebody can see it now who could not before.
    fn grew_since(&self, before: &Self) -> bool {
        self.kind != before.kind
            || self.public && !before.public
            || self.outside > before.outside
            || self.members.iter().any(|one| !before.members.contains(one))
    }
}

/// How far an action goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Read,
    /// Only the person sees it, and it can be undone.
    Private,
    /// Only the person sees it, and it cannot be undone.
    Final,
    /// Somebody else sees it or is told, which nothing takes back.
    Reaching,
}

impl Action {
    pub fn class(&self) -> Class {
        self.facts.class()
    }

    /// Whether nobody can say what it does, so that nobody but the person can
    /// answer for it.
    pub(super) fn is_unknown(&self) -> bool {
        self.facts.are_unknown()
    }

    /// Whether it holds characters that change what a text says without being
    /// seen in it.
    pub(super) fn hides_something(&self) -> bool {
        fn hides(value: &Value) -> bool {
            match value {
                Value::String(text) => text.contains(is_unseen),
                Value::Array(several) => several.iter().any(hides),
                Value::Object(named) => named
                    .iter()
                    .any(|(name, value)| name.contains(is_unseen) || hides(value)),
                _ => false,
            }
        }
        hides(&self.arguments) || self.shows.as_ref().is_some_and(|it| it.contains(is_unseen))
    }

    /// Whether only the word of the service says that it reads. What is known
    /// of it counts instead.
    pub(super) fn is_claimed_to_read(&self) -> bool {
        self.claims_to_read && self.is_unknown()
    }

    /// What nobody could find out, by name.
    pub fn unknown(&self) -> Vec<&'static str> {
        [
            (self.facts.only_reads.is_none(), "only_reads"),
            (self.facts.reaches_others.is_none(), "reaches_others"),
            (self.facts.can_be_undone.is_none(), "can_be_undone"),
            (self.targets.is_empty(), "target"),
            (self.targets.iter().any(|one| one.unsure), "within"),
            (self.reach.is_none(), "reach"),
            (self.acts_as.is_none(), "as"),
            (self.notifies.is_none(), "notifies"),
        ]
        .into_iter()
        .filter_map(|(unknown, name)| unknown.then_some(name))
        .collect()
    }

    /// Names what is done, to notice the same asked for again.
    pub(super) fn digest(&self) -> String {
        let targets: Vec<&str> = self.targets.iter().map(|one| one.id.as_str()).collect();
        let caller = match &self.caller {
            Caller::Ai { id, .. } => json!(["ai", id]),
            own => json!(own),
        };
        let named = json!([caller, self.connection, self.tool, targets, self.arguments]);
        Sha256::digest(named.to_string())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// How far it goes, to compare with it later.
    pub(super) fn agreed(&self) -> Agreed {
        Agreed {
            facts: self.facts,
            extent: Some(Extent {
                targets: self.targets.iter().map(|one| one.id.clone()).collect(),
                reach: self.reach.clone(),
                notifies: self.notifies.clone(),
                acts_as: self.acts_as,
            }),
        }
    }

    /// Whether it does more now than when it was decided on. That it can be
    /// undone less is told apart from it.
    pub(super) fn grew_since(&self, before: &Agreed) -> bool {
        let facts = Facts {
            can_be_undone: before.facts.can_be_undone,
            ..self.facts
        };
        let lost = facts.are_unknown() && !before.facts.are_unknown();
        if lost || facts.class() > before.facts.class() {
            return true;
        }
        let Some(before) = &before.extent else {
            return false;
        };
        let reach = match (&before.reach, &self.reach) {
            (Some(before), Some(now)) => now.grew_since(before),
            (Some(_), None) => true,
            (None, _) => false,
        };
        let notifies = match (&before.notifies, &self.notifies) {
            (Some(before), Some(now)) => now.iter().any(|one| !before.contains(one)),
            (Some(_), None) => true,
            (None, _) => false,
        };
        let is_new = |one: &Target| !before.targets.contains(&one.id);
        let elsewhere = self.targets.iter().any(is_new)
            || self.targets.is_empty() && !before.targets.is_empty();
        reach || notifies || elsewhere || self.acts_as != before.acts_as
    }

    /// Whether what nobody knew of it then turned out not to be harmless.
    pub(super) fn turned_out_worse_since(&self, before: &Agreed) -> bool {
        let Facts {
            only_reads,
            reaches_others,
            ..
        } = before.facts;
        let facts = only_reads.is_none() && self.facts.only_reads == Some(false)
            || reaches_others.is_none() && self.facts.reaches_others == Some(true);
        let extent = before.extent.as_ref().is_some_and(|before| {
            let is_seen = self.reach.as_ref().is_some_and(Reach::is_seen);
            let is_told = self.notifies.as_ref().is_some_and(|all| !all.is_empty());
            before.reach.is_none() && is_seen || before.notifies.is_none() && is_told
        });
        facts || extent
    }

    /// Whether less is left to hope for than by these facts, should it have to
    /// be undone.
    pub(super) fn lost_undo_since(&self, before: Facts) -> bool {
        let now = self.facts.can_be_undone;
        match before.can_be_undone {
            Some(true) => now != Some(true),
            None => now == Some(false),
            Some(false) => false,
        }
    }

    /// Everything it does, for whoever decides on it.
    pub(super) fn shown(&self) -> Value {
        let target = match self.targets.as_slice() {
            [] => Value::Null,
            [one] => json!(one),
            several => json!(several),
        };
        // Whoever decides has to see all of it, also where nobody rendered it.
        let shows = match &self.shows {
            Some(shows) => shows.clone(),
            None => format!("{:#}", self.arguments),
        };
        json!({
            "id": self.id,
            "caller": self.caller,
            "subject": self.subject,
            "service": self.service,
            "account": self.account,
            "action": self.tool,
            "summary": self.summary,
            "as": self.acts_as,
            "target": target,
            "reach": self.reach.as_ref().map(|reach| json!({
                "kind": reach.kind, "public": reach.public, "people": reach.people,
                "outside": reach.outside, "apps": reach.apps,
            })),
            "notifies": self.notifies,
            "class": self.class(),
            "can_be_undone": self.facts.can_be_undone,
            "unknown": self.unknown(),
            "claims_to_read": self.is_claimed_to_read(),
            "shows": shows,
            "reason": self.reason,
            "may_have_happened": self.may_have_happened,
            "text": self.text(),
        })
    }

    /// The text the person can write anew. What is shown can hold more.
    pub fn text(&self) -> Option<&str> {
        let place = self.arguments.pointer(self.wording.as_ref()?)?;
        place.as_str()
    }
}

/// Whether the eye misses the character, though it can change what a text says.
pub(crate) fn is_unseen(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        || matches!(u32::from(c), 0xAD | 0x61C | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
            | 0x2060..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0xE0000..=0xE007F)
}

#[cfg(test)]
mod tests {
    use super::super::tests::post;
    use super::*;

    #[test]
    fn a_fact_nobody_could_establish_counts_as_the_stricter_one() {
        let class = |only_reads, reaches_others, can_be_undone| {
            let facts = Facts {
                only_reads,
                reaches_others,
                can_be_undone,
            };
            Action { facts, ..post("a") }.class()
        };
        assert_eq!(class(Some(true), None, None), Class::Read);
        assert_eq!(class(None, Some(false), Some(true)), Class::Private);
        assert_eq!(class(Some(false), Some(false), None), Class::Final);
        assert_eq!(class(Some(false), None, Some(true)), Class::Reaching);
        assert_eq!(class(None, None, None), Class::Reaching);
    }

    #[test]
    fn whether_it_can_be_undone_is_shown_whoever_it_reaches() {
        for reaches_others in [Some(true), Some(false), None] {
            for can_be_undone in [Some(true), Some(false), None] {
                let facts = Facts {
                    only_reads: Some(false),
                    reaches_others,
                    can_be_undone,
                };
                let shown = Action { facts, ..post("a") }.shown();
                assert_eq!(shown["can_be_undone"], json!(can_be_undone), "{facts:?}");
                let unknown = shown["unknown"].as_array().unwrap();
                let is_unknown = unknown.contains(&json!("can_be_undone"));
                assert_eq!(is_unknown, can_be_undone.is_none(), "{facts:?}");
            }
        }
    }

    #[test]
    fn what_is_not_known_is_said_and_shown_as_it_was_asked() {
        let action = Action {
            facts: Facts::default(),
            targets: Vec::new(),
            reach: None,
            acts_as: None,
            shows: None,
            wording: Some("/purge".into()),
            arguments: json!({ "purge": "everything" }),
            ..post("a")
        };
        let shown = action.shown();
        let unknown = [
            "only_reads",
            "reaches_others",
            "can_be_undone",
            "target",
            "reach",
            "as",
        ];
        assert_eq!(shown["unknown"], json!(unknown));
        assert!(shown["shows"].as_str().unwrap().contains("everything"));
        assert_eq!(shown["text"], "everything");
        assert_eq!(post("a").shown()["unknown"], json!([]));
    }
}
