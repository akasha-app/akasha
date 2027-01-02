use super::content::hash;
use super::elsewhere::{Tracked, Went, concerns_item, stage, whole};
use super::error::{Result, TaskError, Trouble};
use super::request::{Request, check};
use super::schedule::{Rule, read_time, read_zone, wall_clock};
use super::store::{Session, Store};
use super::task::{Beside, Closed, Deadline, Every, Finishing, Part, State, Task, told};
use super::tracker::Place;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};
use std::cmp::Reverse;
use std::path::Path;

const LIST_LIMIT: u64 = 100;
const LOG_LIMIT: u64 = 20;

/// The time and place a request is made at.
#[derive(Debug, Clone)]
pub struct Moment {
    pub now: Timestamp,
    pub zone: TimeZone,
}

impl Moment {
    /// This moment on this machine.
    pub fn current() -> Self {
        Self {
            now: Timestamp::now(),
            zone: TimeZone::system(),
        }
    }
}

/// The list of tasks in one directory.
pub struct Tasks {
    pub(crate) store: Store,
    pub(crate) tracked: Option<Tracked>,
}

impl Tasks {
    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self {
            store: Store::open(dir)?,
            tracked: None,
        })
    }

    /// The tasks that hold the text, with everything that was noted on them.
    pub fn find(&mut self, text: &str) -> Result<Vec<i64>> {
        self.store.read(|session| {
            let mut found = Vec::new();
            for task in session.tasks(true)? {
                let (log, _) = session.log(task.id, usize::MAX)?;
                let whole = json!([encoded(&task)?, log]);
                if holds(&whole, text) {
                    found.push(task.id);
                }
            }
            Ok(found)
        })
    }

    /// How often the task was done or dropped so far, each time of one that
    /// repeats among them. None while it is closed, or not there any more.
    pub fn endings(&mut self, task: i64) -> Result<Option<usize>> {
        self.store.read(|session| {
            match session.find(task) {
                Ok(task) if task.closed.is_none() => {}
                Ok(_) | Err(TaskError::UnknownTask) => return Ok(None),
                Err(error) => return Err(error),
            }
            let (log, _) = session.log(task, usize::MAX)?;
            let ends = |entry: &&Value| matches!(entry["event"].as_str(), Some("done" | "drop"));
            Ok(Some(log.iter().filter(ends).count()))
        })
    }

    /// Which tasks were done from the time on and when, each time of one that
    /// repeats among them. What was taken up again since then is not done.
    pub fn done_since(&mut self, from: Timestamp) -> Result<Vec<(i64, Timestamp)>> {
        self.store.read(|session| session.done_since(from))
    }

    /// The tasks into which something was written from `from` on and before `to`,
    /// each once.
    pub fn changed_within(&mut self, from: Timestamp, to: Timestamp) -> Result<Vec<i64>> {
        self.store.read(|session| session.changed_within(from, to))
    }

    /// Every task with a report the person has not read, however many.
    pub fn unread(&mut self, now: Timestamp) -> Result<Vec<Value>> {
        self.store.read(|session| {
            let tasks = session.tasks(true)?.into_iter();
            let unread = tasks.filter(|task| !task.unread.is_empty());
            Ok(unread.map(|task| task.to_value(now)).collect())
        })
    }

    /// Removes a task and its history for good.
    pub fn erase(&mut self, task: i64) -> Result<bool> {
        self.store.write(|session| session.erase(task))
    }

    /// Answers one request, at the tracker as well where that concerns it.
    pub fn handle(
        &mut self,
        op: &str,
        request: Request,
        mut clock: impl FnMut() -> Moment,
    ) -> Result<Value> {
        let op = check(op, &request)?;
        match op {
            "list" | "due" | "show" => {
                let answer = self.here(op, &request, &mut clock, None)?;
                self.with_words(op, &request, &mut clock, answer)
            }
            _ => self.change(op, &request, &mut clock),
        }
    }

    /// Answers from what is kept here, and writes only here. The clock is read
    /// only once nobody else can write: a hold that was counted from before
    /// the waiting could be over already.
    pub(crate) fn here(
        &mut self,
        op: &'static str,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
        went: Option<&Went>,
    ) -> Result<Value> {
        let place = self.tracked.as_ref().map(|one| &one.place);
        let answer = |session: &Session| {
            let change = Change::new(op, request, clock(), place, went)?;
            match op {
                "list" => change.list(session),
                "due" => change.due(session),
                "show" => change.show(session),
                _ => change.once(session),
            }
        };
        match op {
            "list" | "due" | "show" => self.store.read(answer),
            _ => self.store.write(answer),
        }
    }
}

fn encoded(task: &Task) -> Result<Value> {
    serde_json::to_value(task).map_err(|_| TaskError::Storage("unwritable record".into()))
}

/// Whether a text is somewhere in the value.
fn holds(value: &Value, text: &str) -> bool {
    match value {
        Value::String(held) => held.contains(text),
        Value::Array(values) => values.iter().any(|value| holds(value, text)),
        Value::Object(map) => map.values().any(|value| holds(value, text)),
        _ => false,
    }
}

/// One request being answered.
pub(crate) struct Change<'a> {
    op: &'static str,
    request: &'a Request,
    now: Timestamp,
    zone: TimeZone,
    /// Where the items of tasks are, if not here.
    place: Option<&'a Place>,
    /// What was done there already.
    went: Option<&'a Went>,
}

impl<'a> Change<'a> {
    pub fn new(
        op: &'static str,
        request: &'a Request,
        moment: Moment,
        place: Option<&'a Place>,
        went: Option<&'a Went>,
    ) -> Result<Self> {
        Ok(Self {
            op,
            request,
            now: whole(moment.now)?,
            zone: moment.zone,
            place,
            went,
        })
    }

    /// Whether the task is one of those the settings are about.
    fn is_shown(&self, task: &Task) -> bool {
        let is_there = |place| task.item.as_ref().is_some_and(|item| item.is_in(place));
        task.item.is_none() || self.place.is_some_and(is_there)
    }

    fn text(&self, field: &str) -> Option<&str> {
        self.request.get(field).and_then(Value::as_str)
    }

    fn owned(&self, field: &str) -> Option<String> {
        self.text(field).map(str::to_string)
    }

    fn number(&self, field: &str, default: u64) -> usize {
        let number = self.request.get(field).and_then(Value::as_u64);
        usize::try_from(number.unwrap_or(default)).unwrap_or(usize::MAX)
    }

    fn flag(&self, field: &str) -> bool {
        self.request.get(field) == Some(&Value::Bool(true))
    }

    fn list(&self, session: &Session) -> Result<Value> {
        let (unread, untold) = (self.flag("unread"), self.flag("untold"));
        let unanswered = self.flag("unanswered");
        let wanted = match self.text("state") {
            // A report is there to be read whatever became of its task.
            None if unread || untold => Some(State::ALL.to_vec()),
            None => None,
            Some("all") => Some(State::ALL.to_vec()),
            Some(name) => Some(vec![
                State::ALL
                    .into_iter()
                    .find(|state| state.as_str() == name)
                    .ok_or_else(|| TaskError::malformed("state is not one a task can have"))?,
            ]),
        };
        let closed_too = wanted
            .as_ref()
            .is_some_and(|states| states.iter().any(|state| !state.is_open()));
        let mut tasks: Vec<(State, Task)> = session
            .tasks(closed_too)?
            .into_iter()
            // A report waits to be read and told whatever the settings say.
            .filter(|task| unread || untold || self.is_shown(task))
            .map(|task| (task.state(self.now), task))
            .filter(|(state, _)| wanted.as_ref().is_none_or(|states| states.contains(state)))
            .filter(|(_, task)| !unread || !task.unread.is_empty())
            .filter(|(_, task)| !untold || !task.untold.is_empty())
            .filter(|(_, task)| !unanswered || task.is_unanswered())
            .collect();
        tasks.sort_by_cached_key(|(state, task)| {
            let since = task.occasion().map(|occasion| occasion.since);
            let latest = (!state.is_open()).then_some(Reverse(task.updated));
            (*state, latest, since, task.id)
        });
        let limit = self.number("limit", LIST_LIMIT);
        let more = tasks.len() > limit;
        let tasks: Vec<Value> = tasks
            .iter()
            .take(limit)
            .map(|(_, task)| task.to_value(self.now))
            .collect();
        Ok(json!({ "tasks": tasks, "more": more }))
    }

    fn due(&self, session: &Session) -> Result<Value> {
        let mut due = Vec::new();
        let mut next: Option<Timestamp> = None;
        for task in session.tasks(false)? {
            if !self.is_shown(&task) {
                continue;
            }
            let Some(occasion) = task.occasion() else {
                continue;
            };
            if occasion.since <= self.now {
                due.push((occasion, task));
            } else if next.is_none_or(|next| occasion.since < next) {
                next = Some(occasion.since);
            }
        }
        due.sort_by_key(|(occasion, task)| (occasion.since, task.id));
        let due: Vec<Value> = due
            .iter()
            .map(|(occasion, task)| {
                let whole = task.to_value(self.now);
                json!({
                    "id": occasion.id,
                    "task": task.id,
                    "ref": task.reference(),
                    "title": whole["title"],
                    "item": whole["item"],
                    "reason": occasion.reason,
                    "since": occasion.since,
                    "attempts": task.attempts,
                    "postponed": task.postponed,
                })
            })
            .collect();
        Ok(json!({ "due": due, "next": next }))
    }

    fn show(&self, session: &Session) -> Result<Value> {
        let (id, _) = self.named()?;
        let task = session.find(id)?;
        let (log, more) = session.log(id, self.number("log", LOG_LIMIT))?;
        Ok(json!({ "task": task.to_value(self.now), "log": log, "log_more": more }))
    }

    /// Applies the change unless its key says that this already happened.
    fn once(&self, session: &Session) -> Result<Value> {
        let Some(key) = self.text("key") else {
            return self.apply(session);
        };
        let [plain, hashed] = self.written();
        let requests = [plain.clone(), hashed.clone()];
        if let Some(mut answer) = session.receipt(key, &requests, self.now)? {
            answer["repeat"] = true.into();
            return Ok(answer);
        }
        let answer = self.apply(session)?;
        let request = match answer["task"]["item"].is_null() {
            true => plain,
            false => hashed,
        };
        session.keep_receipt(key, &request, &answer, self.now)?;
        Ok(answer)
    }

    /// The request as a receipt names it: whole, or without its words for an
    /// item whose words are not to be kept here.
    fn written(&self) -> [String; 2] {
        let whole = json!([self.op, self.request]).to_string();
        let hashed = format!("sha256:{}", hash(&whole));
        [whole, hashed]
    }

    /// What is kept of a request to finish a task while its item may still get
    /// there.
    pub fn finishing(&self, key: &str) -> Result<Finishing> {
        let [_, request] = self.written();
        Ok(Finishing {
            key: key.to_owned(),
            request,
            report: self.owned("report"),
            until: self.deadline(None)?,
            by: self.owned("by"),
            hold: self.owned("hold"),
            note: self.owned("note"),
        })
    }

    /// Whether the key was used before, for this request or another.
    pub fn is_known(&self, session: &Session) -> Result<bool> {
        match self.text("key") {
            Some(key) => session.has_receipt(key, self.now),
            None => Ok(false),
        }
    }

    pub fn apply(&self, session: &Session) -> Result<Value> {
        match self.op {
            "read" => return self.read(session),
            "told" => return self.told(session),
            "comment" => return self.comment(session),
            _ => {}
        }
        let (before, mut task) = if self.op == "add" {
            let made = self.went.and_then(|went| went.made.as_ref());
            let task = match made {
                Some(link) => session.task_of(link, self.now)?,
                None => {
                    let title = self.owned("title").unwrap_or_default();
                    Task::new(session.create()?, title, self.now)
                }
            };
            (None, task)
        } else {
            let task = self.current(session)?;
            self.went_for(&task)?;
            (Some(task.clone()), task)
        };
        match self.op {
            "add" => self.add(&mut task)?,
            "edit" => self.edit(&mut task)?,
            "hold" => self.hold(&mut task)?,
            "release" => self.release(&mut task)?,
            "ask" => self.ask(&mut task)?,
            "answer" => self.answer(&mut task)?,
            "done" => self.done(&mut task)?,
            "drop" => {
                task.closed = Some(Closed::Dropped);
                task.hold = None;
            }
            "reopen" => self.reopen(&mut task)?,
            _ => return Err(TaskError::malformed("unknown operation")),
        }
        if matches!(self.op, "done" | "drop" | "reopen") {
            task.finishing.clear();
        }
        task.updated = self.now;
        if let (Some(item), Some(went)) = (&mut task.item, self.went)
            && went.digest.is_some()
        {
            item.digest = went.digest.clone();
            item.title = None;
            item.begun = None;
        }
        if let Some(before) = &before {
            task.version += 1;
            let has_moved = self.went.is_some_and(|went| went.moved);
            if has_moved || wording(before) != wording(&task) {
                task.moved();
            }
        }
        session.save(&task, &self.entry(before.as_ref(), &task))?;
        Ok(json!({ "task": task.to_value(self.now) }))
    }

    /// Refuses what has to be done at the tracker first, and was not.
    fn went_for(&self, task: &Task) -> Result<()> {
        let is_there = task.item.is_some();
        match self.went.is_none() && is_there && concerns_item(self.op, self.request, task) {
            true => Err(TaskError::tracker(Trouble::Unreachable)),
            false => Ok(()),
        }
    }

    /// Notes what is to be said about the task, or that it was said about its
    /// item. As with reading, the version stays.
    fn comment(&self, session: &Session) -> Result<Value> {
        let (id, version) = self.named()?;
        let task = session.find(id)?;
        if version.is_some_and(|version| version != task.version) {
            return Err(TaskError::Stale);
        }
        self.went_for(&task)?;
        session.save(&task, &self.entry(None, &task))?;
        Ok(json!({ "task": task.to_value(self.now) }))
    }

    /// Takes a report the person read off the task. It names the report, whose
    /// text never changes, and leaves the version of the task alone: whoever
    /// works on its next time must not lose it to somebody reading.
    fn read(&self, session: &Session) -> Result<Value> {
        let (id, mark) = self
            .text("report")
            .and_then(|text| text.split_once('.'))
            .and_then(|(id, mark)| number(id).zip(number(mark)))
            .ok_or_else(|| TaskError::malformed("report must be its id, such as 12.5"))?;
        let mut task = session.find(id)?;
        let at = task.unread.iter().position(|report| report.mark == mark);
        task.unread.remove(at.ok_or(TaskError::UnknownReport)?);
        session.save(&task, &self.entry(None, &task))?;
        Ok(json!({ "task": task.to_value(self.now) }))
    }

    /// Takes the reports off the task that its clerk told in the flow it came
    /// from: all of them, or those up to the report named. Those that could
    /// not be told there go to the Desk instead. As with reading, the version
    /// stays: the worker of its next time must not lose it to a clerk.
    fn told(&self, session: &Session) -> Result<Value> {
        let text = self.text("task").unwrap_or_default();
        let (id, last) = match text.split_once('.') {
            None => number(text).map(|id| (id, i64::MAX)),
            Some((id, mark)) => number(id).zip(number(mark)),
        }
        .ok_or_else(|| {
            TaskError::malformed("task must be a number or a report, such as 12 or 12.5")
        })?;
        let mut task = session.find(id)?;
        let (told, untold) = std::mem::take(&mut task.untold)
            .into_iter()
            .partition::<Vec<_>, _>(|report| report.mark <= last);
        task.untold = untold;
        if told.is_empty() {
            return Err(TaskError::UnknownReport);
        }
        if self.flag("unreached") {
            task.unread.extend(told);
        }
        session.save(&task, &self.entry(None, &task))?;
        Ok(json!({ "task": task.to_value(self.now) }))
    }

    /// The number the request names, and the version if it names one.
    pub fn named(&self) -> Result<(i64, Option<i64>)> {
        let text = self.text("task").unwrap_or_default();
        let named = match text.split_once('@') {
            None => number(text).map(|id| (id, None)),
            Some((id, version)) => number(id).zip(number(version).map(Some)),
        };
        named.ok_or_else(|| TaskError::malformed("task must be a number, such as 12 or 12@3"))
    }

    /// The task to change, if the request may change it.
    fn current(&self, session: &Session) -> Result<Task> {
        let (id, version) = self.named()?;
        let version = version.ok_or_else(|| {
            TaskError::malformed("name the version you read along with the task, such as 12@3")
        })?;
        let task = session.find(id)?;
        // Whoever worked on it has only what came of that left to say.
        if self.op == "done" && task.has_ended_elsewhere() {
            return Ok(task);
        }
        match (self.op, task.closed) {
            ("reopen", None) => return Err(TaskError::NotClosed),
            ("reopen", Some(_)) | (_, None) => {}
            (_, Some(_)) => return Err(TaskError::Closed),
        }
        // Before the version: a run that lost the race for a task is told that
        // it is held, not only that something changed.
        let needs_hold = matches!(self.op, "hold" | "release" | "ask" | "done");
        if needs_hold || self.text("hold").is_some() {
            match (self.text("hold"), task.hold_id()) {
                (Some(named), Some(hold)) if named == hold => {}
                (None, None) => {}
                _ if task.held(self.now) => return Err(TaskError::Held),
                (Some(_), _) => return Err(TaskError::HoldLost),
                (None, Some(_)) => {}
            }
        }
        if task.version != version {
            return Err(TaskError::Stale);
        }
        Ok(task)
    }

    /// The time `at` asks for. Outer none: it is not in the request; inner
    /// none: never.
    fn at(&self) -> Result<Option<Option<Timestamp>>> {
        let Some(text) = self.text("at") else {
            let has_until = self.op != "hold" && self.text("until").is_some();
            if self.text("zone").is_some() && !has_until {
                return Err(TaskError::malformed("zone needs an at or an until"));
            }
            return Ok(None);
        };
        if text == "never" {
            return Ok(Some(None));
        }
        read_time("at", text, self.now, &self.zone()?).map(|at| Some(Some(at)))
    }

    fn zone(&self) -> Result<TimeZone> {
        self.text("zone")
            .map_or_else(|| Ok(self.zone.clone()), read_zone)
    }

    /// Sets the time the request names and tells whether it named one.
    fn look_at(&self, task: &mut Task) -> Result<bool> {
        let Some(at) = self.at()? else {
            return Ok(false);
        };
        if at != task.at && at.is_none_or(|at| at > self.now) {
            task.attempts = 0;
            let later = task.at.is_some_and(|old| at.is_none_or(|at| at > old));
            if self.op == "release" && later {
                task.postponed += 1;
            }
        }
        task.look_at(at);
        Ok(true)
    }

    /// The deadline the request leaves, where there was this one before.
    fn deadline(&self, before: Option<&Deadline>) -> Result<Option<Deadline>> {
        let because = self.line("because")?;
        let at = match self.text("until") {
            None => before.map(|before| before.at),
            Some("never") => None,
            Some(text) => {
                let at = read_time("until", text, self.now, &self.zone()?)?;
                if at <= self.now {
                    return Err(TaskError::malformed("until must be a time to come"));
                }
                Some(at)
            }
        };
        let Some(at) = at else {
            return match because {
                Some(_) => Err(TaskError::malformed("because needs an until")),
                None => Ok(None),
            };
        };
        let because = because
            .or_else(|| before.map(|before| before.because.clone()))
            .ok_or_else(|| TaskError::malformed("say with because what happens at until"))?;
        Ok(Some(Deadline { at, because }))
    }

    fn line(&self, field: &'static str) -> Result<Option<String>> {
        let text = self.owned(field);
        match text
            .iter()
            .flat_map(|text| text.chars())
            .any(char::is_control)
        {
            true => Err(TaskError::malformed(format!("{field} must be one line"))),
            false => Ok(text),
        }
    }

    fn word(&self, task: &mut Task) -> Result<()> {
        let title = self.line("title")?;
        task.until = self.deadline(task.until.as_ref())?;
        // The words of an item are where it lives.
        if task.item.is_none() {
            task.title = title.unwrap_or(std::mem::take(&mut task.title));
            for (field, slot) in [("why", &mut task.why), ("next", &mut task.next)] {
                if let Some(text) = self.owned(field) {
                    *slot = Some(text);
                }
            }
        }
        // A brief task may repeat before anybody said how; what is filled in
        // then must not be lost with the first occurrence.
        if let Some(every) = &mut task.every
            && every.next.is_none()
        {
            every.next = task.next.clone();
        }
        if let Some(text) = self.owned("waits_for") {
            task.waits_for = Some(text).filter(|text| !text.trim().is_empty());
        }
        Ok(())
    }

    /// Sets the rhythm. Comes after the wording and the time it starts from.
    fn every(&self, task: &mut Task) -> Result<()> {
        let Some(rule) = self.text("every") else {
            return Ok(());
        };
        if task.item.is_some() {
            return Err(TaskError::Unsupported(
                "a task whose item is on a board does not repeat",
            ));
        }
        if rule == "once" {
            task.every = None;
            return Ok(());
        }
        Rule::parse(rule)?;
        let first = self
            .at()?
            .flatten()
            .ok_or_else(|| TaskError::malformed("every needs an at with the first time"))?;
        let zone = self.zone()?;
        let name = zone.iana_name().ok_or_else(|| {
            TaskError::malformed("the machine's time zone has no name; name one with zone")
        })?;
        task.every = Some(Every {
            rule: rule.to_string(),
            zone: name.to_string(),
            first,
            start: wall_clock(self.text("at").unwrap_or_default(), first, &zone),
            planned: first,
            next: task.next.clone(),
        });
        Ok(())
    }

    fn add(&self, task: &mut Task) -> Result<()> {
        self.word(task)?;
        task.flow = self.owned("flow").filter(|flow| !flow.trim().is_empty());
        let brief = self.flag("brief");
        if !brief && (self.text("why").is_none() || self.text("next").is_none()) {
            return Err(TaskError::malformed(
                "say why and the next step, so that others can continue, or mark it brief",
            ));
        }
        if !self.look_at(task)? {
            task.look_at(Some(self.now));
        }
        self.every(task)
    }

    fn edit(&self, task: &mut Task) -> Result<()> {
        if !self
            .request
            .keys()
            .any(|field| !matches!(field.as_str(), "task" | "hold" | "by" | "key"))
        {
            return Err(TaskError::malformed("name something to change"));
        }
        if stage(self.request)?.is_some() && task.item.is_none() {
            return Err(TaskError::Unsupported(
                "only a task whose item is on a board has a stage",
            ));
        }
        self.word(task)?;
        if self.look_at(task)? && !task.held(self.now) {
            task.hold = None;
        }
        self.every(task)
    }

    fn hold(&self, task: &mut Task) -> Result<()> {
        let until = self
            .text("until")
            .ok_or_else(|| TaskError::malformed("until is missing"))?;
        let until = read_time("until", until, self.now, &self.zone)?;
        if until <= self.now {
            return Err(TaskError::malformed("until must be a time to come"));
        }
        let by = self.owned("by");
        if self.text("hold").is_some() {
            let earlier = task.hold.take().and_then(|hold| hold.by);
            task.take(by.or(earlier), until);
        } else {
            task.attempts += 1;
            task.take(by, until);
        }
        Ok(())
    }

    fn release(&self, task: &mut Task) -> Result<()> {
        if self.text("hold").is_none() {
            return Err(TaskError::malformed("hold is missing"));
        }
        let waits = task.waits_for_the_rest() && !self.flag("again");
        self.word(task)?;
        task.hold = None;
        if self.look_at(task)? {
            return Ok(());
        }
        match waits {
            true => task.look_at(None),
            false => task.look_at_again(),
        }
        Ok(())
    }

    /// The parts of the question.
    fn parts(&self) -> Result<Vec<Part>> {
        let Some(parts) = self.request.get("parts") else {
            return Ok(Vec::new());
        };
        serde_json::from_value(parts.clone())
            .ok()
            .filter(|parts: &Vec<Part>| parts.iter().all(Part::is_well_formed))
            .ok_or_else(|| {
                TaskError::malformed(
                    "each of parts is one line to ask, with choices that differ and one of them advised if any",
                )
            })
    }

    /// The parts the request answers, each with its answer.
    fn answers(&self) -> Result<Vec<(String, String)>> {
        let (part, answer) = (self.owned("part"), self.owned("answer"));
        let Some(answers) = self.request.get("answers") else {
            return Ok(part.zip(answer).into_iter().collect());
        };
        if part.is_some() || answer.is_some() {
            return Err(TaskError::malformed("give either answer or answers"));
        }
        let text = |one: &Value, field: &str| {
            let text = one.get(field)?.as_str()?;
            (!text.trim().is_empty()).then(|| text.to_owned())
        };
        let read = |one: &Value| Some((text(one, "part")?, text(one, "answer")?));
        let answers = answers.as_array().into_iter().flatten().map(read);
        answers
            .collect::<Option<_>>()
            .ok_or_else(|| TaskError::malformed("each of answers needs a part and an answer"))
    }

    fn ask(&self, task: &mut Task) -> Result<()> {
        self.word(task)?;
        task.hold = None;
        let (question, parts) = (self.owned("question"), self.parts()?);
        match (question, self.owned("beside")) {
            (_, Some(_)) if !parts.is_empty() => {
                return Err(TaskError::malformed("what is asked beside has no parts"));
            }
            (Some(question), Some(name)) => {
                let name = Beside {
                    name,
                    by: self.owned("by"),
                };
                task.ask_beside(question, name, self.now);
            }
            (question, _) => task.ask(question, parts, self.now),
        }
        if !self.look_at(task)? {
            task.look_at(None);
        }
        task.moved();
        Ok(())
    }

    fn answer(&self, task: &mut Task) -> Result<()> {
        if task.question.is_none() || task.answer.is_some() {
            return Err(TaskError::NoQuestion);
        }
        if !task.held(self.now) {
            task.hold = None;
        }
        let answers = self.answers()?;
        if answers.is_empty() {
            task.answer = self.owned("answer");
        }
        for (part, answer) in answers {
            if !task.answer_part(&part, answer) {
                return Err(TaskError::NoQuestion);
            }
        }
        task.look_at(Some(self.now));
        task.answered = true;
        task.moved();
        Ok(())
    }

    fn done(&self, task: &mut Task) -> Result<()> {
        task.hold = None;
        task.moved();
        task.question = None;
        task.answer = None;
        task.parts = Vec::new();
        task.asked = None;
        task.until = None;
        let until = self.deadline(None)?;
        match self.owned("report") {
            Some(report) => task.report(report, self.now, until),
            None if until.is_some() => {
                return Err(TaskError::malformed("until needs a report to read"));
            }
            None => {}
        }
        if task.repeat(self.now)? {
            task.waits_for = None;
        } else {
            task.closed = Some(Closed::Done);
        }
        if let Some(item) = &mut task.item {
            item.ended = false;
        }
        Ok(())
    }

    fn reopen(&self, task: &mut Task) -> Result<()> {
        self.word(task)?;
        task.closed = None;
        if let Some(item) = &mut task.item {
            item.ended = false;
        }
        task.moved();
        if !self.look_at(task)? {
            task.look_at(Some(self.now));
        }
        Ok(())
    }

    fn entry(&self, before: Option<&Task>, task: &Task) -> Value {
        let mut replaced = Map::new();
        if let Some(before) = before {
            let times = |task: &Task| {
                let every = task.every.as_ref().map(Every::to_value);
                let [until, because] = told(task.until.as_ref());
                [
                    ("until", until),
                    ("because", because),
                    ("at", json!(task.at)),
                    ("every", json!(every)),
                ]
            };
            let old = wording(before)
                .into_iter()
                .map(|(name, text)| (name, json!(text)));
            let new = wording(task)
                .into_iter()
                .map(|(name, text)| (name, json!(text)));
            for ((name, old), (_, new)) in old.chain(times(before)).zip(new.chain(times(task))) {
                if old != new {
                    replaced.insert(name.into(), old);
                }
            }
        }
        let text = match self.op {
            "done" => self.owned("report"),
            "comment" => self.owned("text").filter(|_| task.item.is_none()),
            "ask" => Some(asked(task)),
            "answer" => before.map(|before| answered(before, task)),
            _ => None,
        };
        // The report itself is gone once it was read.
        let of_report = match self.op {
            "done" => self.deadline(None).ok().flatten(),
            _ => None,
        };
        let [until, because] = told(of_report.as_ref());
        let mut entry = json!({
            "at": self.now,
            "event": self.op,
            "by": self.text("by"),
            "hold": self.text("hold"),
            "text": text,
            "until": until,
            "because": because,
            "note": self.text("note"),
            "before": replaced,
        });
        if !entry["text"].is_null() && self.op == "done" {
            // Two of them can wait to be read at once.
            entry["report"] = task.last_report().into();
        }
        entry
    }
}

/// The question with its parts, as the history keeps it.
fn asked(task: &Task) -> String {
    let parts = task.parts.iter().map(|part| match part.choices.len() {
        0 => format!("- {}", part.ask),
        _ => format!("- {} ({})", part.ask, part.choices.join(" / ")),
    });
    let question = task.question.clone().into_iter();
    question.chain(parts).collect::<Vec<_>>().join("\n")
}

/// What the person just said: to some parts, or to the question as a whole.
fn answered(before: &Task, task: &Task) -> String {
    let parts = before.parts.iter().zip(&task.parts);
    let new = parts.filter(|(before, _)| before.answer.is_none());
    let new: Vec<String> = new.filter_map(|(_, part)| part.told()).collect();
    match new.is_empty() {
        true => task.answer.clone().unwrap_or_default(),
        false => new.join("\n"),
    }
}

fn number(text: &str) -> Option<i64> {
    text.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| text.parse().ok())?
}

/// What the task says to whoever continues it.
fn wording(task: &Task) -> [(&'static str, Option<&str>); 4] {
    [
        ("title", Some(&task.title)),
        ("why", task.why.as_deref()),
        ("next", task.next.as_deref()),
        ("waits_for", task.waits_for.as_deref()),
    ]
}
