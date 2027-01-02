use super::error::Result;

/// Where the item of a task lives, if not here: what it says, how far it is and
/// what is said about it. When to look at it again, who holds it, what was asked
/// and what came of it is never told to a tracker.
///
/// A step that changes something takes a key of its own. Made again under it,
/// after nobody learned how it ended, it is not done twice.
pub trait Tracker {
    /// Every item that is not done, or an error: a part of them would look as
    /// if the others were gone.
    fn list_open(&self) -> Result<Vec<Item>>;

    /// One item with its words, and with the latest comments if they are wanted.
    fn read(&self, id: &str, comments: bool) -> Result<Item>;

    fn create(&self, title: &str, body: &str, key: &str) -> Result<Item>;

    /// What reads back once the edit was made. A service can leave something out
    /// of the words, which is then no change of somebody else's. What is not
    /// foreseen looks like one, and whoever goes on has to read the item again.
    fn once_there(&self, edit: Edit) -> Edit;

    /// Whether the body that is read is surely all there is. If not, it is never
    /// written back: a part of it would take the place of the whole.
    fn reads_whole(&self) -> bool {
        true
    }

    /// Whether a body can read back in other words than `compared` leaves out. Then
    /// it has to be read again once it was written.
    fn respells(&self) -> bool {
        false
    }

    /// What tells one body from another. A service can spell the same text in
    /// another way than it was given.
    fn compared(&self, body: &str) -> String {
        body.to_owned()
    }

    fn change(&self, id: &str, edit: &Edit, key: &str) -> Result<()>;

    fn comment(&self, id: &str, text: &str, key: &str) -> Result<()>;
}

/// How far an item is, whatever its tracker calls that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    NotStarted,
    InProgress,
    Done,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NotStarted => "not_started",
            Self::InProgress => "in_progress",
            Self::Done => "done",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub url: Option<String>,
    pub title: String,
    /// Nothing where only a list was read.
    pub body: Option<String>,
    pub stage: Stage,
    /// Whether its title and body can change and it can be commented on.
    pub takes_words: bool,
    /// The latest, oldest first.
    pub comments: Vec<Comment>,
    pub comments_more: bool,
}

#[derive(Debug, Clone)]
pub struct Comment {
    pub by: Option<String>,
    pub at: Option<String>,
    pub text: String,
}

/// What is to change of an item. The rest stays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Edit {
    pub title: Option<String>,
    pub body: Option<String>,
    pub stage: Option<Stage>,
}

impl Edit {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn has_words(&self) -> bool {
        self.title.is_some() || self.body.is_some()
    }
}

/// Which tracker, and what in it. A task whose item is elsewhere is not shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub tracker: &'static str,
    pub name: String,
}

impl Place {
    pub fn new(tracker: &'static str, name: impl Into<String>) -> Self {
        let name = name.into();
        Self { tracker, name }
    }
}
