use crate::hub::{Came, Entry, Hub};
use akasha_task::{
    Calls, Columns, Followed, GithubProject, Moment, Place, Project, Result, TaskError, Tasks,
    Tracker, Trouble,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// What others do on the page of the board.
impl Hub {
    /// Somebody puts an issue on the board.
    pub fn put(&self, title: &str, body: &str, status: Option<&str>) -> u64 {
        self.enter("Issue", title, body, status)
    }

    pub fn enter(&self, kind: &'static str, title: &str, body: &str, status: Option<&str>) -> u64 {
        let mut room = self.room();
        room.last += 1;
        let id = 1000 + room.last;
        let issue = (!kind.to_lowercase().starts_with("draft")).then_some(room.last);
        room.entries.push(Entry {
            id,
            issue,
            kind,
            title: title.into(),
            body: body.into(),
            status: status.map(str::to_owned),
            archived: false,
            comments: Vec::new(),
        });
        id
    }

    /// Changes an item as somebody on the page of the board does.
    pub fn alter(&self, id: u64, how: impl FnOnce(&mut Entry)) {
        let mut room = self.room();
        how(room.entries.iter_mut().find(|one| one.id == id).unwrap());
    }

    pub fn take(&self, id: u64) {
        self.room().entries.retain(|one| one.id != id);
    }

    pub fn entry(&self, id: u64) -> Entry {
        let room = self.room();
        room.entries
            .iter()
            .find(|one| one.id == id)
            .unwrap()
            .clone()
    }
}

impl Calls for Hub {
    fn call(&self, tool: &str, given: Map<String, Value>, key: Option<&str>) -> Result<Value> {
        let trouble = |trouble| TaskError::tracker(trouble).of_call("c7");
        if self.room().is_away {
            return Err(TaskError::tracker(Trouble::Unreachable));
        }
        match Hub::call(self, tool, &given, key) {
            Came::Done(answer) => Ok(answer),
            Came::Failed => Err(trouble(Trouble::Failed)),
            Came::NotAllowed => Err(TaskError::tracker(Trouble::NotAllowed)),
            Came::Waiting => Err(trouble(Trouble::Waiting)),
            Came::Stopped => Err(trouble(Trouble::Refused)),
            Came::Unknown => Err(trouble(Trouble::Unknown)),
        }
    }
}

pub fn project() -> Project {
    Project {
        board: "Studio".into(),
        owner: None,
        repository: Some("rin/desk".into()),
        columns: Columns::default(),
    }
}

pub fn place() -> Place {
    Place::new("github-project", "github/Studio")
}

/// Tasks whose items live on the board of a hub, on Monday 2026-12-21 at nine.
pub struct Fixture {
    _dir: tempfile::TempDir,
    pub path: PathBuf,
    pub hub: Hub,
    pub project: Project,
    now: Timestamp,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        Self {
            path: dir.path().join("task"),
            _dir: dir,
            hub: Hub::default(),
            project: project(),
            now: "2026-12-21T09:00+09:00".parse().unwrap(),
        }
    }

    pub fn clock(&mut self, now: &str) {
        self.now = now.parse().unwrap();
    }

    pub fn moment(&self) -> Moment {
        Moment {
            now: self.now,
            zone: TimeZone::get("Asia/Tokyo").unwrap(),
        }
    }

    pub fn tracker(&self) -> GithubProject {
        GithubProject::new(self.project.clone(), Box::new(self.hub.clone()))
    }

    /// The tasks as a run finds them.
    fn tasks(&self) -> Tasks {
        let tasks = Tasks::open(&self.path).unwrap();
        tasks.with_items_at(place(), Some(Box::new(self.tracker())))
    }

    /// The same without a way to the board, as the person has them.
    pub fn tasks_at_a_terminal(&self) -> Tasks {
        Tasks::open(&self.path)
            .unwrap()
            .with_items_at(place(), None)
    }

    /// The same without a tracker in the settings.
    pub fn without_a_tracker(&self) -> Tasks {
        Tasks::open(&self.path).unwrap()
    }

    pub fn call_on(&self, tasks: &mut Tasks, op: &str, request: Value) -> Value {
        let Value::Object(request) = request else {
            panic!("a request is an object");
        };
        match tasks.handle(op, request, || self.moment()) {
            Ok(answer) => answer,
            Err(error) => error.to_response(),
        }
    }

    pub fn call(&self, op: &str, request: Value) -> Value {
        self.call_on(&mut self.tasks(), op, request)
    }

    pub fn ok(&self, op: &str, request: Value) -> Value {
        let answer = self.call(op, request.clone());
        assert!(answer.get("error").is_none(), "{op} {request}: {answer}");
        answer
    }

    pub fn change(&self, op: &str, request: Value) -> Value {
        self.ok(op, request)["task"].clone()
    }

    pub fn code(&self, op: &str, request: Value) -> String {
        code(&self.call(op, request))
    }

    pub fn show(&self, task: &Value) -> Value {
        self.change("show", json!({ "task": task["id"].to_string() }))
    }

    pub fn due(&self) -> Vec<Value> {
        self.ok("due", json!({}))["due"].as_array().unwrap().clone()
    }

    /// Reads the board as `akasha serve` does.
    pub fn follow(&self) -> Followed {
        let began = self.now;
        let listed = self.tracker().list_open().unwrap();
        let mut tasks = self.tasks_at_a_terminal();
        tasks.follow(&listed, began, self.now).unwrap()
    }

    /// Adds a complete task, which an item on the board comes of.
    pub fn add(&self) -> Value {
        self.change(
            "add",
            json!({
                "title": "Confirm the gallery pickup",
                "why": "The proofs must leave on Thursday",
                "next": "Ask the gallery for a time",
            }),
        )
    }
}

pub fn code(answer: &Value) -> String {
    let code = answer["error"]["code"].as_str();
    code.unwrap_or_else(|| panic!("expected an error, got {answer}"))
        .into()
}
