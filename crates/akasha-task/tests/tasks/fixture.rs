use akasha_task::{Moment, Tasks};
use jiff::tz::TimeZone;
use serde_json::{Value, json};

/// A list of its own in Tokyo, on Monday 2026-12-21 at nine in the morning.
pub struct Fixture {
    _dir: tempfile::TempDir,
    pub tasks: Tasks,
    moment: Moment,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let tasks = Tasks::open(&dir.path().join("task")).unwrap();
        let mut fixture = Self {
            _dir: dir,
            tasks,
            moment: Moment {
                now: "2026-12-21T09:00+09:00".parse().unwrap(),
                zone: TimeZone::get("Asia/Tokyo").unwrap(),
            },
        };
        fixture.clock("2026-12-21T09:00+09:00");
        fixture
    }

    pub fn clock(&mut self, now: &str) {
        self.moment.now = now.parse().unwrap();
    }

    pub fn travel(&mut self, zone: &str) {
        self.moment.zone = TimeZone::get(zone).unwrap();
    }

    pub fn call(&mut self, op: &str, request: Value) -> Value {
        let Value::Object(request) = request else {
            panic!("a request is an object");
        };
        match self.tasks.handle(op, request, || self.moment.clone()) {
            Ok(answer) => answer,
            Err(error) => error.to_response(),
        }
    }

    pub fn ok(&mut self, op: &str, request: Value) -> Value {
        let answer = self.call(op, request.clone());
        assert!(
            answer.get("error").is_none(),
            "{op} {request} failed: {answer}"
        );
        answer
    }

    /// Changes a task and returns it.
    pub fn change(&mut self, op: &str, request: Value) -> Value {
        self.ok(op, request)["task"].clone()
    }

    pub fn code(&mut self, op: &str, request: Value) -> String {
        let answer = self.call(op, request);
        answer["error"]["code"]
            .as_str()
            .unwrap_or_else(|| panic!("expected an error, got {answer}"))
            .to_string()
    }

    /// Adds a complete task, with `extra` over the defaults.
    pub fn add(&mut self, extra: Value) -> Value {
        let mut request = json!({
            "title": "Confirm the gallery pickup",
            "why": "The proofs must leave on Thursday",
            "next": "Ask the gallery for a time",
        });
        merge(&mut request, extra);
        self.change("add", request)
    }

    /// The task as it is now.
    pub fn show(&mut self, task: &Value) -> Value {
        let id = task["id"].to_string();
        self.ok("show", json!({ "task": id }))["task"].clone()
    }

    pub fn log(&mut self, task: &Value) -> Vec<Value> {
        let id = task["id"].to_string();
        let answer = self.ok("show", json!({ "task": id, "log": 1000 }));
        answer["log"].as_array().unwrap().clone()
    }

    pub fn due(&mut self) -> Vec<Value> {
        self.ok("due", json!({}))["due"].as_array().unwrap().clone()
    }

    pub fn due_ids(&mut self) -> Vec<String> {
        self.due().iter().map(|due| text(&due["id"])).collect()
    }

    /// Takes the task until `until` and returns it.
    pub fn hold(&mut self, task: &Value, until: &str) -> Value {
        self.change("hold", json!({ "task": task["ref"], "until": until }))
    }
}

pub fn merge(request: &mut Value, extra: Value) {
    if let Value::Object(extra) = extra {
        for (name, value) in extra {
            request[name] = value;
        }
    }
}

pub fn text(value: &Value) -> String {
    value
        .as_str()
        .unwrap_or_else(|| panic!("expected text, got {value}"))
        .to_string()
}
