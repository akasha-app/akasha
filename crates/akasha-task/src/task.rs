use super::error::{Result, TaskError};
use super::schedule::{Rule, read_zone};
use super::tracker::Place;
use jiff::Timestamp;
use jiff::civil::DateTime;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A task as it is stored. Times are whole seconds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Task {
    #[serde(skip)]
    pub id: i64,
    pub version: i64,
    pub title: String,
    pub why: Option<String>,
    pub next: Option<String>,
    pub waits_for: Option<String>,
    pub question: Option<String>,
    pub answer: Option<String>,
    /// What the question asks about one by one, where it does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// The name the question itself was asked under, where nothing was open for
    /// it to stand beside. With parts, it is the first of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<Beside>,
    /// Nothing for a question an earlier version noted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<Asked>,
    /// Until when the person's answer is of use. It makes nothing come up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Deadline>,
    /// When to look again.
    pub at: Option<Timestamp>,
    /// What makes coming up at `at` different from every other time.
    pub at_mark: i64,
    /// Whether `at` is the moment a question was answered.
    pub answered: bool,
    pub every: Option<Every>,
    /// Stays after it ran out, until somebody handles the task.
    pub hold: Option<Hold>,
    /// The last mark given out, for a time, a hold, a question or a report.
    pub marks: i64,
    pub attempts: i64,
    /// Releases to a later time since the task last moved otherwise.
    #[serde(default)]
    pub postponed: i64,
    pub closed: Option<Closed>,
    /// What the person has not read yet. The history keeps every report.
    #[serde(default)]
    pub unread: Vec<Report>,
    /// The flow it came from, where its clerk tells what came of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
    /// The reports nobody has told in that flow yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untold: Vec<Report>,
    /// The item it is about, where that lives elsewhere. Its words are then
    /// nowhere in here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<Linked>,
    /// The ends somebody gave the work while nobody knows yet whether its item
    /// gets there, the latest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finishing: Vec<Finishing>,
    pub created: Timestamp,
    pub updated: Timestamp,
}

/// The way to an item elsewhere.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Linked {
    pub tracker: String,
    /// The board, as the settings name it.
    pub place: String,
    pub id: String,
    pub url: Option<String>,
    /// Names what the item said when it was read last, to notice when others
    /// changed it.
    pub digest: Option<String>,
    /// Names the title alone while nothing more was read of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What a change is about to have it say, which can end after that alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub begun: Option<Begun>,
    /// Whether the task was closed because the item was, and not by who works
    /// on it.
    #[serde(default)]
    pub ended: bool,
}

/// The words a change wrote, before the rest of it was done.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Begun {
    pub digest: String,
    /// Names the key of the request.
    pub key: String,
}

/// A request to finish a task, whose item the tracker may move to done after
/// whoever made it is gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Finishing {
    /// The key of the request.
    pub key: String,
    /// The request as its receipt names it.
    pub request: String,
    pub report: Option<String>,
    /// Until when reading the report is of use.
    pub until: Option<Deadline>,
    pub by: Option<String>,
    pub hold: Option<String>,
    pub note: Option<String>,
}

impl Linked {
    pub fn is_in(&self, place: &Place) -> bool {
        self.tracker == place.tracker && self.place == place.name
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Every {
    pub rule: String,
    pub zone: String,
    pub first: Timestamp,
    /// The first time as it reads on the wall, which differs from `first` when
    /// summer time skipped it.
    pub start: DateTime,
    /// The occurrence the task is now about, even if it was postponed.
    pub planned: Timestamp,
    /// The step each occurrence starts with.
    pub next: Option<String>,
}

impl Every {
    pub fn to_value(&self) -> Value {
        json!({
            "rule": self.rule,
            "zone": self.zone,
            "first": self.first,
            "next": self.next,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Hold {
    pub mark: i64,
    pub by: Option<String>,
    pub until: Timestamp,
}

/// Until when something of the person is of use, and why.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Deadline {
    pub at: Timestamp,
    pub because: String,
}

/// One of several things a question asks at once. The choices only make an
/// answer quick, and the person can give another.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Part {
    pub ask: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advised: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// The name it was asked under beside what was open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<Beside>,
}

/// Two callers can use one word without knowing of each other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Beside {
    pub name: String,
    pub by: Option<String>,
}

impl Part {
    /// One without choices, in one line.
    fn asking(text: &str, beside: Option<Beside>) -> Self {
        let text = text.replace(char::is_control, " ");
        Self {
            ask: text.split_whitespace().collect::<Vec<_>>().join(" "),
            choices: Vec::new(),
            advised: None,
            answer: None,
            beside,
        }
    }

    /// Whether the person can be asked this: short lines that say something.
    pub fn is_well_formed(&self) -> bool {
        let is_line =
            |text: &String| !text.trim().is_empty() && !text.chars().any(char::is_control);
        let mut others = self.choices.iter().enumerate();
        is_line(&self.ask)
            && others.all(|(n, choice)| is_line(choice) && !self.choices[..n].contains(choice))
            && self.advised.iter().all(|one| self.choices.contains(one))
            && self.answer.is_none()
            && self.beside.is_none()
    }

    /// Its answer with what was asked.
    pub fn told(&self) -> Option<String> {
        let answer = self.answer.as_ref()?;
        Some(format!("{}: {answer}", self.ask))
    }
}

/// Tells one question of a task from the next.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Asked {
    pub mark: i64,
    pub at: Timestamp,
}

/// What came of the work, for the person.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Report {
    pub mark: i64,
    pub at: Timestamp,
    pub text: String,
    /// Until when reading it is of use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Deadline>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Closed {
    Done,
    Dropped,
}

/// Where a task stands at some moment, in the order a list shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum State {
    Due,
    Asking,
    Held,
    Later,
    Parked,
    Done,
    Dropped,
}

impl State {
    pub const ALL: [Self; 7] = [
        Self::Due,
        Self::Asking,
        Self::Held,
        Self::Later,
        Self::Parked,
        Self::Done,
        Self::Dropped,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::Asking => "asking",
            Self::Held => "held",
            Self::Later => "later",
            Self::Parked => "parked",
            Self::Done => "done",
            Self::Dropped => "dropped",
        }
    }

    pub fn is_open(self) -> bool {
        !matches!(self, Self::Done | Self::Dropped)
    }
}

/// Why and since when a task is due.
pub(crate) struct Due {
    pub id: String,
    pub reason: &'static str,
    pub since: Timestamp,
}

impl Task {
    pub fn new(id: i64, title: String, now: Timestamp) -> Self {
        Self {
            id,
            version: 1,
            title,
            why: None,
            next: None,
            waits_for: None,
            question: None,
            answer: None,
            parts: Vec::new(),
            beside: None,
            asked: None,
            until: None,
            at: None,
            at_mark: 0,
            answered: false,
            every: None,
            hold: None,
            marks: 0,
            attempts: 0,
            postponed: 0,
            closed: None,
            unread: Vec::new(),
            flow: None,
            untold: Vec::new(),
            item: None,
            finishing: Vec::new(),
            created: now,
            updated: now,
        }
    }

    /// Nothing where only the tracker knows it.
    pub fn title(&self) -> Option<&str> {
        self.item.is_none().then_some(&self.title)
    }

    pub fn has_ended_elsewhere(&self) -> bool {
        self.item.as_ref().is_some_and(|item| item.ended)
    }

    pub fn reference(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }

    fn marked(&self, mark: i64) -> String {
        format!("{}.{mark}", self.id)
    }

    pub fn hold_id(&self) -> Option<String> {
        self.hold.as_ref().map(|hold| self.marked(hold.mark))
    }

    pub fn held(&self, now: Timestamp) -> bool {
        self.hold.as_ref().is_some_and(|hold| hold.until > now)
    }

    fn mark(&mut self) -> i64 {
        self.marks += 1;
        self.marks
    }

    /// Opens the task because its item is open again.
    pub fn reopen_there(&mut self) {
        self.closed = None;
        self.hold = None;
        self.finishing.clear();
        self.moved();
        if let Some(item) = &mut self.item {
            item.ended = false;
        }
    }

    /// Sets when to look again. Any time set is a new occasion, even the same.
    pub fn look_at(&mut self, at: Option<Timestamp>) {
        self.at = at;
        self.at_mark = self.mark();
        self.answered = false;
    }

    /// Makes the time already set a new occasion.
    pub fn look_at_again(&mut self) {
        self.at_mark = self.mark();
    }

    /// Starts counting anew, because the work moved.
    pub fn moved(&mut self) {
        self.attempts = 0;
        self.postponed = 0;
    }

    pub fn ask(&mut self, question: Option<String>, parts: Vec<Part>, at: Timestamp) {
        let mark = self.mark();
        self.question = question;
        self.parts = parts;
        self.beside = None;
        self.answer = None;
        self.asked = Some(Asked { mark, at });
    }

    /// Asks one thing more, which leaves what is open to be answered. Another
    /// one of the name that is still open no longer holds.
    pub fn ask_beside(&mut self, question: String, name: Beside, at: Timestamp) {
        let is_itself = self.beside.as_ref() == Some(&name);
        if !self.is_unanswered() || (self.parts.is_empty() && is_itself) {
            self.ask(Some(question), Vec::new(), at);
            self.beside = Some(name);
            return;
        }
        let mark = self.mark();
        if self.parts.is_empty() {
            self.parts.push(Part::asking("The question itself", None));
        }
        if is_itself && self.parts[0].answer.is_none() {
            self.question = Some(question);
        } else {
            let mut open = self.parts.iter_mut().filter(|part| part.answer.is_none());
            let earlier = open.find(|part| part.beside.as_ref() == Some(&name));
            let part = Part::asking(&question, Some(name));
            match earlier {
                Some(earlier) => *earlier = part,
                None => self.parts.push(part),
            }
        }
        self.asked = Some(Asked { mark, at });
    }

    /// Answers one part, and with the last one the question. Tells whether it
    /// was open.
    pub fn answer_part(&mut self, id: &str, answer: String) -> bool {
        let mut parts = self.parts.iter_mut().zip(1..);
        let part = parts.find(|(part, n)| part.answer.is_none() && n.to_string() == id);
        let Some((part, _)) = part else {
            return false;
        };
        part.answer = Some(answer);
        if self.parts.iter().all(|part| part.answer.is_some()) {
            let answers: Vec<String> = self.parts.iter().filter_map(Part::told).collect();
            self.answer = Some(answers.join("\n"));
        }
        true
    }

    /// Whether the person answered some of it, and whoever holds the task saw
    /// that, so that it waits for the rest.
    pub fn waits_for_the_rest(&self) -> bool {
        let came_before = |hold: &Hold| self.at_mark < hold.mark;
        self.answered && self.is_unanswered() && self.hold.as_ref().is_some_and(came_before)
    }

    pub fn take(&mut self, by: Option<String>, until: Timestamp) {
        let mark = self.mark();
        self.hold = Some(Hold { mark, by, until });
    }

    /// A report of a task from a flow is told there, where the person asked
    /// for the work, and reaches the Desk only if it cannot be.
    pub fn report(&mut self, text: String, at: Timestamp, until: Option<Deadline>) {
        let mark = self.mark();
        let report = Report {
            mark,
            at,
            text,
            until,
        };
        match self.flow {
            Some(_) => self.untold.push(report),
            None => self.unread.push(report),
        }
    }

    /// The id of the report that was written last, of those still to be told.
    pub fn last_report(&self) -> Option<String> {
        let marks = self.unread.iter().chain(&self.untold);
        let last = marks.map(|report| report.mark).max();
        last.map(|mark| self.marked(mark))
    }

    /// Whether the person has a question to answer, whatever else the task is
    /// at: one whose time came, or that a run took up, waits for them as well.
    pub fn is_unanswered(&self) -> bool {
        self.closed.is_none() && self.question.is_some() && self.answer.is_none()
    }

    fn asked(&self) -> Option<Value> {
        let (mark, at) = match &self.asked {
            Some(asked) => (asked.mark, Some(asked.at)),
            None => (0, None),
        };
        let asked = json!({ "id": self.marked(mark), "at": at });
        self.question.as_ref().map(|_| asked)
    }

    /// What would make the task come up, with the moment it does.
    pub fn occasion(&self) -> Option<Due> {
        if self.closed.is_some() {
            return None;
        }
        if let Some(hold) = &self.hold {
            return Some(Due {
                id: self.marked(hold.mark),
                reason: "hold_expired",
                since: hold.until,
            });
        }
        self.at.map(|at| Due {
            id: self.marked(self.at_mark),
            reason: if self.answered { "answered" } else { "time" },
            since: at,
        })
    }

    pub fn due(&self, now: Timestamp) -> Option<Due> {
        self.occasion().filter(|occasion| occasion.since <= now)
    }

    pub fn state(&self, now: Timestamp) -> State {
        match self.closed {
            Some(Closed::Done) => return State::Done,
            Some(Closed::Dropped) => return State::Dropped,
            None => {}
        }
        if self.held(now) {
            State::Held
        } else if self.due(now).is_some() {
            State::Due
        } else if self.is_unanswered() {
            State::Asking
        } else if self.at.is_some() {
            State::Later
        } else {
            State::Parked
        }
    }

    /// Turns to the next occurrence, if the task repeats.
    pub fn repeat(&mut self, now: Timestamp) -> Result<bool> {
        let Some(every) = &mut self.every else {
            return Ok(false);
        };
        let corrupt = |_| TaskError::Storage("unreadable repetition".into());
        let rule = Rule::parse(&every.rule).map_err(corrupt)?;
        let zone = read_zone(&every.zone).map_err(corrupt)?;
        every.planned = rule.next(every.start, every.planned.max(now), &zone)?;
        let planned = every.planned;
        self.next = every.next.clone();
        self.look_at(Some(planned));
        Ok(true)
    }

    fn reports(&self, reports: &[Report]) -> Vec<Value> {
        let report = |report: &Report| {
            let [until, because] = told(report.until.as_ref());
            json!({
                "id": self.marked(report.mark),
                "at": report.at,
                "text": report.text,
                "until": until,
                "because": because,
            })
        };
        reports.iter().map(report).collect()
    }

    pub fn to_value(&self, now: Timestamp) -> Value {
        let [until, because] = told(self.until.as_ref());
        json!({
            "id": self.id,
            "ref": self.reference(),
            "state": self.state(now).as_str(),
            "title": self.title(),
            "why": self.why,
            "next": self.next,
            "waits_for": self.waits_for,
            "question": self.question,
            "answer": self.answer,
            "parts": self.parts.iter().zip(1..).map(|(part, n)| json!({
                "id": n.to_string(),
                "ask": part.ask,
                "choices": part.choices,
                "advised": part.advised,
                "answer": part.answer,
            })).collect::<Vec<_>>(),
            "asked": self.asked(),
            "until": until,
            "because": because,
            "at": self.at,
            "every": self.every.as_ref().map(Every::to_value),
            "hold": self.hold.as_ref().map(|hold| json!({
                "id": self.marked(hold.mark),
                "by": hold.by,
                "until": hold.until,
            })),
            "due": self.due(now).map(|due| json!({
                "id": due.id,
                "reason": due.reason,
                "since": due.since,
            })),
            "attempts": self.attempts,
            "postponed": self.postponed,
            "unread": self.reports(&self.unread),
            "flow": self.flow,
            "untold": self.reports(&self.untold),
            "item": self.item.as_ref().map(|item| json!({
                "id": item.id,
                "tracker": item.tracker,
                "url": item.url,
                "stage": null,
                "problem": null,
            })),
            "created": self.created,
            "updated": self.updated,
        })
    }
}

/// A deadline as the fields `until` and `because`.
pub(crate) fn told(until: Option<&Deadline>) -> [Value; 2] {
    [
        json!(until.map(|until| until.at)),
        json!(until.map(|until| &until.because)),
    ]
}
