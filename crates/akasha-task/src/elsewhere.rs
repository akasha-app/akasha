//! Tasks whose items a tracker keeps. What concerns the item is done there
//! first and written down here after it: a task that says something the board
//! does not would mislead whoever goes on with it.

use super::content::{Content, digest, hash};
use super::error::{Result, TaskError, Trouble};
use super::list::{Change, Moment, Tasks};
use super::request::{Request, check};
use super::store::Session;
use super::task::{Begun, Closed, Finishing, Linked, Task, told};
use super::tracker::{Edit, Item, Place, Stage, Tracker};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// The tracker the settings name, and the way to it if there is one from here.
pub(crate) struct Tracked {
    pub place: Place,
    tracker: Option<Box<dyn Tracker + Send>>,
}

/// What was done at the tracker, to be written down here.
#[derive(Default)]
pub(crate) struct Went {
    /// The item that was made, for a new task.
    pub made: Option<Linked>,
    pub digest: Option<String>,
    pub moved: bool,
}

/// What a request is about.
enum Aim {
    Here,
    New,
    Item(i64, Box<Linked>),
}

/// What became of the tasks after the board was read.
#[derive(Debug, Default)]
pub struct Followed {
    /// The tasks that came up with their items.
    pub came: Vec<i64>,
    /// Whether any task came or ended.
    pub is_changed: bool,
    /// What the items of the open tasks are called.
    pub titles: HashMap<i64, String>,
}

impl Tasks {
    /// Has new tasks live there. Without a tracker those that are there can
    /// be worked on as far as that concerns only this computer.
    pub fn with_items_at(mut self, place: Place, tracker: Option<Box<dyn Tracker + Send>>) -> Self {
        self.tracked = Some(Tracked { place, tracker });
        self
    }

    /// Shows the tasks that live there without a way to it, or with nothing
    /// only those that live here.
    pub fn show_items_at(&mut self, place: Option<Place>) {
        self.tracked = place.map(|place| Tracked {
            place,
            tracker: None,
        });
    }

    /// Adds a task that lives here whatever the settings say.
    pub fn add_here(
        &mut self,
        request: Request,
        mut clock: impl FnMut() -> Moment,
    ) -> Result<Value> {
        self.here(check("add", &request)?, &request, &mut clock, None)
    }

    /// Brings the tasks in line with every open item of the board, which was
    /// read from `began` on. What changed here since is left for the next time:
    /// the board may have been read before it changed there.
    pub fn follow(
        &mut self,
        listed: &[Item],
        began: Timestamp,
        now: Timestamp,
    ) -> Result<Followed> {
        let Some(Tracked { place, .. }) = &self.tracked else {
            return Ok(Followed::default());
        };
        let now = whole(now)?;
        let is_old = |task: &Task| task.updated.as_second() < began.as_second();
        self.store.write(|session| {
            let mut followed = Followed::default();
            let mut open = HashSet::new();
            for item in listed {
                open.insert(item.id.as_str());
                let mut task = match session.linked(place.tracker, &item.id)? {
                    Some(task) => task,
                    None => {
                        let mut task = Task::new(session.create()?, String::new(), now);
                        task.item = Some(link(place, item, None));
                        task.look_at(Some(now));
                        session.save(&task, &noted("add", now))?;
                        followed.titles.insert(task.id, item.title.clone());
                        followed.came.push(task.id);
                        continue;
                    }
                };
                followed.titles.insert(task.id, item.title.clone());
                // The settings can name the board anew.
                if let Some(link) = task.item.as_mut().filter(|link| !link.is_in(place)) {
                    link.place = place.name.clone();
                    session.put(&task)?;
                }
                if task.closed == Some(Closed::Done) && is_old(&task) {
                    task.reopen_there();
                    task.look_at(Some(now));
                    task.version += 1;
                    task.updated = now;
                    session.save(&task, &noted("reopen", now))?;
                    followed.came.push(task.id);
                }
            }
            for mut task in session.tasks(false)? {
                let is_gone = |link: &Linked| link.is_in(place) && !open.contains(&*link.id);
                if !is_old(&task) || !task.item.as_ref().is_some_and(is_gone) {
                    continue;
                }
                task.closed = Some(Closed::Done);
                if let Some(link) = &mut task.item {
                    link.ended = true;
                }
                task.version += 1;
                task.updated = now;
                let waited = std::mem::take(&mut task.finishing);
                let entry = match waited.last() {
                    Some(latest) => finished(&mut task, latest, now),
                    None => noted("done", now),
                };
                session.save(&task, &entry)?;
                // Whoever repeats a request must not report a second time.
                let answer = json!({ "task": task.to_value(now) });
                for one in waited {
                    match session.receipt(&one.key, &[], now) {
                        Ok(None) => session.keep_receipt(&one.key, &one.request, &answer, now)?,
                        Ok(Some(_)) | Err(TaskError::KeyReused) => {}
                        Err(error) => return Err(error),
                    }
                }
                followed.is_changed = true;
            }
            followed.is_changed |= !followed.came.is_empty();
            Ok(followed)
        })
    }

    /// The words of an answer that only the tracker knows. Without them the
    /// answer still tells how the work stands.
    pub(crate) fn with_words(
        &mut self,
        op: &'static str,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
        mut answer: Value,
    ) -> Result<Value> {
        if op == "show" {
            let link = |answer: &Value| answer["task"]["item"]["id"].as_str().map(str::to_owned);
            let (Some(id), Some(task)) = (link(&answer), answer["task"]["id"].as_i64()) else {
                return Ok(answer);
            };
            match self
                .tracker(task)
                .and_then(|tracker| tracker.read(&id, true))
            {
                Ok(item) => {
                    if self.notice(task, &item, None, clock)? {
                        answer = self.here(op, request, clock, None)?;
                    }
                    fill(&mut answer["task"], &item);
                    let comments = item.comments.iter();
                    answer["comments"] = comments
                        .map(|one| json!({ "by": one.by, "at": one.at, "text": one.text }))
                        .collect();
                    answer["comments_more"] = item.comments_more.into();
                }
                Err(error) => answer["task"]["item"]["problem"] = error.code().into(),
            }
            return Ok(answer);
        }
        let field = if op == "due" { "due" } else { "tasks" };
        let mut shown: Vec<&mut Value> = answer[field]
            .as_array_mut()
            .into_iter()
            .flatten()
            .filter(|task| task["item"].is_object())
            .collect();
        if shown.is_empty() {
            return Ok(answer);
        }
        let tracker = self.tracked.as_ref().and_then(|one| one.tracker.as_ref());
        let listed = tracker
            .ok_or_else(unreachable)
            .and_then(|one| one.list_open());
        match listed {
            Ok(items) => {
                let items: HashMap<&str, &Item> =
                    items.iter().map(|item| (item.id.as_str(), item)).collect();
                for task in &mut shown {
                    let id = task["item"]["id"].as_str().unwrap_or_default();
                    match items.get(id) {
                        Some(item) => fill(task, item),
                        None => task["item"]["problem"] = "item_not_open".into(),
                    }
                }
            }
            Err(error) => {
                for task in &mut shown {
                    task["item"]["problem"] = error.code().into();
                }
            }
        }
        Ok(answer)
    }

    pub(crate) fn change(
        &mut self,
        op: &'static str,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
    ) -> Result<Value> {
        let aim = self.aim(op, request, clock)?;
        if let Aim::Here = aim {
            return self.here(op, request, clock, None);
        }
        let text = |field: &str| request.get(field).and_then(Value::as_str);
        let key = match text("key") {
            Some(key) => key.to_owned(),
            None => self.store.read(|session| session.new_key())?,
        };
        let done = match aim {
            Aim::Here => unreachable!("answered above"),
            Aim::New => self.make(request, clock, &key),
            Aim::Item(task, link) => self.go(op, request, clock, &key, task, &link),
        };
        done.map_err(|error| error.under(&key))
    }

    fn make(
        &mut self,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
        key: &str,
    ) -> Result<Value> {
        let Some(Tracked { place, tracker }) = &self.tracked else {
            return Err(unreachable());
        };
        let tracker = tracker.as_ref().ok_or_else(unreachable)?;
        // Stands for the item there will be, so that a request that is refused
        // here leaves none behind.
        let mut went = Went {
            made: Some(Linked {
                tracker: place.tracker.into(),
                place: place.name.clone(),
                id: String::new(),
                url: None,
                digest: None,
                title: None,
                begun: None,
                ended: false,
            }),
            ..Went::default()
        };
        self.store.rehearse(|session| {
            let change = Change::new("add", request, clock(), Some(place), Some(&went))?;
            change.apply(session).map(drop)
        })?;
        let text = |field: &str| request.get(field).and_then(Value::as_str);
        let title = text("title").unwrap_or_default();
        let body = Content {
            why: text("why").map(str::to_owned),
            next: text("next").map(str::to_owned),
        };
        let item = tracker.create(title, &body.write(), key)?;
        let body = item.body.as_deref().map(|body| tracker.compared(body));
        let digest = body.map(|body| digest(&item.title, &body));
        went.made = Some(link(place, &item, digest));
        let mut answer = self.here("add", request, clock, Some(&went))?;
        fill(&mut answer["task"], &item);
        Ok(answer)
    }

    /// Does what concerns the item, then writes down the rest.
    fn go(
        &mut self,
        op: &'static str,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
        key: &str,
        task: i64,
        link: &Linked,
    ) -> Result<Value> {
        // Under the key a reading of the board may have finished it meanwhile.
        let mut keyed = request.clone();
        keyed.insert("key".into(), key.into());
        let request = if op == "done" { &keyed } else { request };
        let mut went = Went::default();
        self.tracker(task)?;
        self.rehearse(op, request, clock, &went)?;
        let mut item = self.tracker(task)?.read(&link.id, false)?;
        if self.notice(task, &item, Some(key), clock)? {
            self.rehearse(op, request, clock, &went)?;
        }
        let mut edit = plan(op, request, &item)?;
        let tracker = self.tracker(task)?;
        if !tracker.reads_whole() {
            keep_text(tracker, &item, &mut edit)?;
        }
        let there = tracker.once_there(edit.clone());
        let (title, body) = (
            there.title.as_ref().unwrap_or(&item.title),
            there.body.as_ref().or(item.body.as_ref()),
        );
        went.digest = body.map(|body| digest(title, &tracker.compared(body)));
        if let Some(digest) = went.digest.clone().filter(|_| edit.has_words()) {
            let begun = Begun {
                digest,
                key: hash(key),
            };
            self.store.write(|session| {
                let mut task = session.find(task)?;
                if let Some(link) = &mut task.item {
                    link.begun = Some(begun);
                }
                session.put(&task)
            })?;
        }
        if op == "comment" {
            let text = request.get("text").and_then(Value::as_str);
            self.tracker(task)?
                .comment(&link.id, text.unwrap_or_default(), key)?;
        }
        if op == "done" && !edit.is_empty() {
            self.finish_there(request, clock, key, task, link, &edit)?;
        } else if !edit.is_empty() {
            self.tracker(task)?.change(&link.id, &edit, key)?;
        }
        went.moved = !edit.is_empty();
        item.title = there.title.unwrap_or(item.title);
        item.body = there.body.or(item.body);
        item.stage = there.stage.unwrap_or(item.stage);
        let tracker = self.tracker(task)?;
        if edit.body.is_some() && tracker.respells() {
            // The change is made, whether or not it can be read now.
            if let Ok(now) = tracker.read(&link.id, false) {
                let body = now.body.as_deref().map(|body| tracker.compared(body));
                went.digest = body.map(|body| digest(&now.title, &body));
                item = now;
            }
        }
        let mut answer = self.here(op, request, clock, Some(&went))?;
        fill(&mut answer["task"], &item);
        Ok(answer)
    }

    /// Moves the item to done. What came of the work is written down before:
    /// the item can get there after nobody is left to say it.
    fn finish_there(
        &mut self,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
        key: &str,
        task: i64,
        link: &Linked,
        edit: &Edit,
    ) -> Result<()> {
        let waited = self.store.write(|session| {
            let change = Change::new("done", request, clock(), None, None)?;
            let mut task = session.find(task)?;
            let waited = task.finishing.iter().any(|one| one.key == key);
            if !waited {
                task.finishing.push(change.finishing(key)?);
                session.put(&task)?;
            }
            Ok(waited)
        })?;
        let Err(error) = self.tracker(task)?.change(&link.id, edit, key) else {
            return Ok(());
        };
        let still_waits = waited && error.is_untried();
        if !error.can_be_done_yet() && !still_waits {
            self.store.write(|session| {
                let mut task = session.find(task)?;
                task.finishing.retain(|one| one.key != key);
                session.put(&task)
            })?;
        }
        Err(error)
    }

    fn rehearse(
        &mut self,
        op: &'static str,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
        went: &Went,
    ) -> Result<()> {
        let place = self.tracked.as_ref().map(|one| &one.place);
        self.store.rehearse(|session| {
            let change = Change::new(op, request, clock(), place, Some(went))?;
            change.apply(session).map(drop)
        })
    }

    /// The way to the item of a task.
    fn tracker(&mut self, task: i64) -> Result<&(dyn Tracker + Send)> {
        let Some(Tracked { place, tracker }) = &self.tracked else {
            return Err(unreachable());
        };
        let link = self.store.read(|session| Ok(session.find(task)?.item))?;
        match (link, tracker) {
            (Some(link), Some(tracker)) if link.is_in(place) => Ok(&**tracker),
            _ => Err(unreachable()),
        }
    }

    fn aim(
        &mut self,
        op: &'static str,
        request: &Request,
        clock: &mut impl FnMut() -> Moment,
    ) -> Result<Aim> {
        let has_tracker = self.tracked.is_some();
        self.store.read(|session| {
            let change = Change::new(op, request, clock(), None, None)?;
            if change.is_known(session)? {
                return Ok(Aim::Here);
            }
            match op {
                // The rhythm is kept here, and an item is there only once.
                "add" if has_tracker && !request.contains_key("every") => return Ok(Aim::New),
                "add" | "read" | "told" => return Ok(Aim::Here),
                _ => {}
            }
            let task = session.find(change.named()?.0)?;
            Ok(match &task.item {
                Some(link) if concerns_item(op, request, &task) => {
                    Aim::Item(task.id, Box::new(link.clone()))
                }
                _ => Aim::Here,
            })
        })
    }

    /// Gives the task a new version if others changed what its item says, so
    /// that nobody goes by what it said before. Returns whether it did.
    fn notice(
        &mut self,
        task: i64,
        item: &Item,
        key: Option<&str>,
        clock: &mut impl FnMut() -> Moment,
    ) -> Result<bool> {
        let Some(body) = &item.body else {
            return Ok(false);
        };
        let now = digest(&item.title, &self.tracker(task)?.compared(body));
        self.store.write(|session| {
            let mut task = session.find(task)?;
            let Some(link) = &mut task.item else {
                return Ok(false);
            };
            let is_begun =
                |begun: &Begun| begun.digest == now && key.is_none_or(|key| begun.key == hash(key));
            if link.digest.as_ref() == Some(&now) || link.begun.as_ref().is_some_and(is_begun) {
                return Ok(false);
            }
            let title = link.title.take();
            let is_first = link.digest.replace(now).is_none()
                && title.is_none_or(|title| title == hash(item.title.trim()));
            link.begun = None;
            if is_first {
                session.put(&task)?;
                return Ok(false);
            }
            task.version += 1;
            task.moved();
            session.save(&task, &noted("changed", whole(clock().now)?))?;
            Ok(true)
        })
    }
}

/// Whether the request is about what the tracker keeps.
pub(crate) fn concerns_item(op: &str, request: &Request, task: &Task) -> bool {
    match op {
        "comment" => true,
        "done" => !task.has_ended_elsewhere(),
        "reopen" => task.closed == Some(Closed::Done) || request.contains_key("next"),
        _ => ["title", "why", "next", "stage"]
            .iter()
            .any(|field| request.contains_key(*field)),
    }
}

/// The stage a request names. Done is an end of the work, not only of the item.
pub(crate) fn stage(request: &Request) -> Result<Option<Stage>> {
    let Some(named) = request.get("stage").and_then(Value::as_str) else {
        return Ok(None);
    };
    [Stage::NotStarted, Stage::InProgress]
        .into_iter()
        .find(|stage| stage.as_str() == named)
        .map(Some)
        .ok_or_else(|| {
            TaskError::malformed("stage must be not_started or in_progress; done ends a task")
        })
}

/// What has to change of the item. What says so already is left alone.
fn plan(op: &str, request: &Request, item: &Item) -> Result<Edit> {
    let text = |field: &str| {
        let text = request.get(field).and_then(Value::as_str);
        text.map(|text| text.trim().to_owned())
    };
    let before = Content::parse(item.body.as_deref().unwrap_or_default());
    let after = Content {
        why: text("why").or_else(|| before.why.clone()),
        next: text("next").or_else(|| before.next.clone()),
    };
    let stage = match op {
        "done" => Some(Stage::Done),
        "reopen" => (item.stage == Stage::Done).then_some(Stage::NotStarted),
        _ => stage(request)?,
    };
    let edit = Edit {
        title: text("title").filter(|title| *title != item.title),
        body: (after != before).then(|| after.write()),
        stage: stage.filter(|stage| *stage != item.stage),
    };
    if !item.takes_words && (edit.has_words() || op == "comment") {
        return Err(TaskError::Unsupported(
            "a draft on the board takes no words from here; make it an issue first",
        ));
    }
    Ok(edit)
}

/// Leaves the text of an item alone that may be longer than what was read of it.
fn keep_text(tracker: &dyn Tracker, item: &Item, edit: &mut Edit) -> Result<()> {
    let before = item.body.as_deref().unwrap_or_default();
    match &edit.body {
        Some(after) if tracker.compared(after) == tracker.compared(before) => edit.body = None,
        Some(_) if !before.is_empty() => {
            return Err(TaskError::Unsupported(
                "its text may be longer than what can be read of it, so why and next stay as they are; write a note or a comment instead",
            ));
        }
        _ => {}
    }
    Ok(())
}

fn fill(task: &mut Value, item: &Item) {
    task["title"] = item.title.as_str().into();
    if let Some(body) = &item.body {
        let content = Content::parse(body);
        task["why"] = json!(content.why);
        task["next"] = json!(content.next);
    }
    task["item"]["stage"] = item.stage.as_str().into();
}

fn link(place: &Place, item: &Item, digest: Option<String>) -> Linked {
    Linked {
        tracker: place.tracker.into(),
        place: place.name.clone(),
        id: item.id.clone(),
        url: item.url.clone(),
        title: digest.is_none().then(|| hash(item.title.trim())),
        digest,
        begun: None,
        ended: false,
    }
}

/// An entry of the history for what happened on the board.
fn noted(event: &str, now: Timestamp) -> Value {
    json!({ "at": now, "event": event, "by": "akasha", "hold": null, "text": null,
            "note": "on the board", "before": {} })
}

/// Completes the request that waited for the item, and returns the entry of the
/// history for it.
fn finished(task: &mut Task, finishing: &Finishing, now: Timestamp) -> Value {
    let [until, because] = told(finishing.until.as_ref());
    let mut entry = noted("done", now);
    entry["by"] = json!(finishing.by);
    entry["hold"] = json!(finishing.hold);
    entry["note"] = json!(finishing.note);
    entry["text"] = json!(finishing.report);
    entry["until"] = until;
    entry["because"] = because;
    if let Some(report) = finishing.report.clone() {
        task.report(report, now, finishing.until.clone());
        entry["report"] = task.last_report().into();
    }
    if let Some(item) = &mut task.item {
        item.ended = false;
    }
    entry
}

/// Stored times are whole seconds, so that a task set to come up now is due
/// within the same call.
pub(crate) fn whole(now: Timestamp) -> Result<Timestamp> {
    Timestamp::from_second(now.as_second())
        .map_err(|_| TaskError::malformed("the clock is out of range"))
}

fn unreachable() -> TaskError {
    TaskError::tracker(Trouble::Unreachable)
}

impl Session<'_> {
    /// The task a new item is written down in: a fresh one, or that which the
    /// item came up as while it was made.
    pub(crate) fn task_of(&self, link: &Linked, now: Timestamp) -> Result<Task> {
        let earlier = self.linked(&link.tracker, &link.id)?;
        let mut task = match &earlier {
            Some(earlier) => Task::new(earlier.id, String::new(), now),
            None => Task::new(self.create()?, String::new(), now),
        };
        if let Some(earlier) = earlier {
            task.version = earlier.version + 1;
            task.marks = earlier.marks;
        }
        task.item = Some(link.clone());
        Ok(task)
    }
}
