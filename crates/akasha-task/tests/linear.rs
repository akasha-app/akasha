//! Tasks whose items are issues of a team in Linear, which a stand-in keeps.

#[path = "support/linear.rs"]
mod workspace;

use akasha_task::{Followed, Linear, Moment, Place, Result, Stage, States, Tasks, Team, Tracker};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use workspace::{Came, PAGE, Workspace};

struct Fixture {
    dir: tempfile::TempDir,
    there: Workspace,
    team: Team,
    now: Timestamp,
}

impl Fixture {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            there: Workspace::default(),
            team: Team {
                team: "Studio".into(),
                project: None,
                states: States::default(),
            },
            now: "2026-12-21T09:00+09:00".parse().unwrap(),
        }
    }

    fn tracker(&self) -> Linear {
        Linear::new(self.team.clone(), Box::new(self.there.clone()))
    }

    fn tasks(&self) -> Tasks {
        let place = Place::new("linear", "linear/Studio");
        Tasks::open(&self.dir.path().join("task"))
            .unwrap()
            .with_items_at(place, Some(Box::new(self.tracker())))
    }

    fn call(&self, op: &str, request: Value) -> Value {
        let Value::Object(request) = request else {
            panic!("a request is an object");
        };
        let moment = || Moment {
            now: self.now,
            zone: TimeZone::get("Asia/Tokyo").unwrap(),
        };
        match self.tasks().handle(op, request, moment) {
            Ok(answer) => answer,
            Err(error) => error.to_response(),
        }
    }

    fn change(&self, op: &str, request: Value) -> Value {
        let answer = self.call(op, request);
        assert!(answer.get("error").is_none(), "{op}: {answer}");
        answer["task"].clone()
    }

    fn code(&self, op: &str, request: Value) -> String {
        let answer = self.call(op, request);
        let code = answer["error"]["code"].as_str();
        code.unwrap_or_else(|| panic!("{answer}")).to_owned()
    }

    fn follow(&self) -> Result<Followed> {
        let listed = self.tracker().list_open()?;
        self.tasks().follow(&listed, self.now, self.now)
    }

    fn add(&self) -> Value {
        self.change(
            "add",
            json!({ "title": "Confirm the gallery pickup", "why": "The proofs must leave",
                    "next": "Ask the gallery for a time" }),
        )
    }
}

#[test]
fn a_new_task_becomes_an_issue_of_the_team() {
    let f = Fixture::new();
    let task = f.add();
    let issue = f.there.only();
    assert_eq!(issue.title, "Confirm the gallery pickup");
    assert_eq!(
        issue.description,
        "The proofs must leave\n\n## Next step\n\nAsk the gallery for a time"
    );
    // The team itself says where a new one begins.
    assert_eq!(issue.state, "Backlog");
    assert_eq!(issue.project, None);
    assert_eq!(task["item"]["stage"], "not_started");
    assert_eq!(task["item"]["url"], "https://linear.example/issue/STU-1");
    assert_eq!(task["next"], "Ask the gallery for a time");
    let shown = f.change("show", json!({ "task": "1" }));
    assert_eq!(shown["ref"], task["ref"]);
}

#[test]
fn a_project_narrows_it_to_its_own_issues() {
    let mut f = Fixture::new();
    f.there.put("Glue", "Todo");
    f.team.project = Some("Spring show".into());
    f.add();
    assert_eq!(f.there.issues()[1].project.as_deref(), Some("p1"));
    let listed = f.tracker().list_open().unwrap();
    let titles: Vec<_> = listed.iter().map(|one| &*one.title).collect();
    assert_eq!(titles, ["Confirm the gallery pickup"]);
}

#[test]
fn the_kind_of_a_state_tells_the_stage_whatever_the_team_calls_it() {
    let f = Fixture::new();
    for state in [
        "Triage",
        "Backlog",
        "Todo",
        "In Review",
        "In Progress",
        "Done",
        "Canceled",
        "Duplicate",
    ] {
        f.there.put(state, state);
    }
    let listed = f.tracker().list_open().unwrap();
    let found: Vec<_> = listed.iter().map(|one| (&*one.title, one.stage)).collect();
    assert_eq!(
        found,
        [
            ("Triage", Stage::NotStarted),
            ("Backlog", Stage::NotStarted),
            ("Todo", Stage::NotStarted),
            ("In Review", Stage::InProgress),
            ("In Progress", Stage::InProgress),
        ]
    );
}

#[test]
fn an_issue_moves_and_ends_in_one_call_each() {
    let f = Fixture::new();
    let task = f.add();
    f.there.called();
    let edit = json!({ "task": task["ref"], "stage": "in_progress", "title": "Call the gallery",
                       "next": "Call at ten" });
    let task = f.change("edit", edit);
    let calls = f.there.called();
    let writes = calls.iter().filter(|tool| tool.starts_with("save"));
    assert_eq!(writes.count(), 1, "{calls:?}");
    let issue = f.there.only();
    assert_eq!(issue.title, "Call the gallery");
    assert!(issue.description.ends_with("Call at ten"));
    assert_eq!(issue.state, "In Review", "the first of its kind");

    let task = f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(f.there.only().state, "Done");
    f.change("reopen", json!({ "task": task["ref"] }));
    assert_eq!(f.there.only().state, "Todo");
}

#[test]
fn the_settings_can_name_the_states_to_move_to() {
    let mut f = Fixture::new();
    f.team.states = States {
        not_started: Some("Todo".into()),
        in_progress: Some("In Progress".into()),
        done: Some("Shipped".into()),
    };
    let task = f.add();
    assert_eq!(f.there.only().state, "Todo");
    let edit = json!({ "task": task["ref"], "stage": "in_progress" });
    let task = f.change("edit", edit);
    assert_eq!(f.there.only().state, "In Progress");
    f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(f.there.only().state, "Shipped");
}

/// A filter that matches nothing gives an empty list, which would end all.
#[test]
fn a_team_or_project_that_is_not_there_is_no_empty_one() {
    let mut f = Fixture::new();
    f.there.put("Frames", "Todo");
    assert_eq!(f.follow().unwrap().came.len(), 1);
    f.team.team = "Attic".into();
    assert_eq!(f.follow().unwrap_err().code(), "tracker_failed");
    f.team.team = "Studio".into();
    f.team.project = Some("Autumn show".into());
    assert_eq!(f.follow().unwrap_err().code(), "tracker_failed");
}

#[test]
fn every_page_is_read() {
    let f = Fixture::new();
    for n in 0..PAGE * 2 + 1 {
        f.there.put(&format!("Frame {n}"), "Todo");
    }
    assert_eq!(f.follow().unwrap().came.len(), PAGE * 2 + 1);
}

#[test]
fn an_issue_keeps_its_task_when_its_number_changes() {
    let f = Fixture::new();
    f.there.put("Frames", "Todo");
    f.follow().unwrap();
    f.there.alter(0, |one| one.number = "ART-7".into());
    let followed = f.follow().unwrap();
    assert!(followed.came.is_empty() && !followed.is_changed);
}

#[test]
fn an_archived_issue_is_gone() {
    let f = Fixture::new();
    let task = f.add();
    f.there.alter(0, |one| one.is_archived = true);
    let edit = json!({ "task": task["ref"], "next": "Wait" });
    assert_eq!(f.code("edit", edit), "item_gone");
}

#[test]
fn a_comment_goes_to_the_issue_and_the_latest_are_shown_in_order() {
    let f = Fixture::new();
    f.add();
    f.change(
        "comment",
        json!({ "task": "1", "text": "They open at ten" }),
    );
    let shown = f.call("show", json!({ "task": "1" }));
    assert_eq!(shown["comments"][0]["text"], "They open at ten");
    assert_eq!(shown["comments"][0]["by"], "Rin");
    assert_eq!(shown["comments_more"], false);
    for n in 0..30 {
        f.there
            .alter(0, |one| one.comments.push(format!("Word {n}")));
    }
    let shown = f.call("show", json!({ "task": "1" }));
    let comments = shown["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 20);
    assert_eq!(comments[19]["text"], "Word 29");
    assert_eq!(shown["comments_more"], true);
}

/// Linear keeps a text in a form of its own and writes Markdown anew from it.
#[test]
fn how_linear_spells_markdown_is_no_change_of_somebody_s() {
    let f = Fixture::new();
    let add = json!({ "title": "Frames", "why": "For:\n- oak\n- _ash_ [x]", "next": "Ask 1_000" });
    let task = f.change("add", add);
    assert!(f.there.only().description.contains("* oak"));
    let edit = json!({ "task": task["ref"], "why": "For:\n\n- oak\n- __ash__", "next": "Ask" });
    let edited = f.change("edit", edit);
    assert_eq!(
        f.change("show", json!({ "task": "1" }))["ref"],
        edited["ref"]
    );
    f.there
        .alter(0, |one| one.description = "For:\n\n* elm".into());
    let edit = json!({ "task": edited["ref"], "next": "Call" });
    assert_eq!(f.code("edit", edit), "stale_version");
}

#[test]
fn a_change_of_a_few_characters_is_somebody_s_all_the_same() {
    let bodies = [
        ("Run --dry_run", "Run --dryrun"),
        ("Ship to New York", "Ship to NewYork"),
        ("Take 2 * 3 frames", "Take 2 3 frames"),
    ];
    for (before, after) in bodies {
        let f = Fixture::new();
        let task = f.change(
            "add",
            json!({ "title": "Frames", "why": before, "next": "Ask" }),
        );
        f.there.alter(0, |one| {
            one.description = one.description.replace(before, after);
            assert!(one.description.contains(after));
        });
        let edit = json!({ "task": task["ref"], "next": "Call" });
        assert_eq!(f.code("edit", edit), "stale_version", "{after}");
    }
}

#[test]
fn what_the_person_let_pass_later_is_not_done_twice() {
    let f = Fixture::new();
    let request = json!({ "title": "Buy glue", "brief": true, "key": "k1" });
    f.there.next(Came::Waiting);
    assert_eq!(f.code("add", request.clone()), "waiting");
    assert!(f.there.issues().is_empty());
    f.there.decide();
    f.change("add", request.clone());
    f.change("add", request);
    assert_eq!(f.there.issues().len(), 1);

    let task = f.change("show", json!({ "task": "1" }));
    let edit = json!({ "task": task["ref"], "why": "- the old one dried", "key": "k2" });
    f.there.next(Came::Waiting);
    assert_eq!(f.code("edit", edit.clone()), "waiting");
    f.there.decide();
    let edited = f.change("edit", edit);
    assert_eq!(edited["why"], "- the old one dried");
    assert_eq!(f.follow().unwrap().came, Vec::<i64>::new());
}

/// Gate carries out what was approved also before the caller asks again.
#[test]
fn a_change_that_was_made_meanwhile_is_the_callers_own() {
    let f = Fixture::new();
    let task = f.add();
    let edit = json!({ "task": task["ref"], "why": "- it dried", "key": "k2" });
    f.there.next(Came::Waiting);
    assert_eq!(f.code("edit", edit.clone()), "waiting");
    f.there.carry_out();
    assert!(f.there.only().description.starts_with("* it dried"));
    f.change("edit", edit);
}
