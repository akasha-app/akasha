//! Tasks whose items are issues of a team in Linear, which a stand-in keeps.

#[path = "support/linear_tools.rs"]
mod linear_tools;
#[path = "support/linear.rs"]
mod workspace;

use akasha_task::{Followed, Linear, Moment, Place, Result, Stage, States, Tasks, Team, Tracker};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use workspace::{Came, PAGE, PROJECT, Workspace};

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
    assert_eq!(f.there.issues()[1].project.as_deref(), Some(PROJECT));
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
    let edit = json!({ "task": task["ref"], "stage": "in_progress", "title": "Call the gallery" });
    let task = f.change("edit", edit);
    let calls = f.there.called();
    let writes = calls
        .iter()
        .filter(|tool| !["ListTeams", "RetrieveEntities"].contains(&&***tool));
    assert_eq!(writes.count(), 1, "{calls:?}");
    let issue = f.there.only();
    assert_eq!(issue.title, "Call the gallery");
    assert_eq!(issue.state, "In Review", "the first of its kind");

    let task = f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(f.there.only().state, "Done");
    f.change("reopen", json!({ "task": task["ref"] }));
    assert_eq!(f.there.only().state, "Todo");
}

/// Whether a long text comes whole is not known, and what was read of it would
/// take the place of all of it.
#[test]
fn a_text_that_may_have_come_in_part_is_never_written_over() {
    let f = Fixture::new();
    let task = f.add();
    let before = f.there.only();
    f.there.called();
    for words in [
        json!({ "next": "Call at ten" }),
        json!({ "why": "They asked" }),
        json!({ "why": "They asked", "next": "Call at ten" }),
        json!({ "next": "Call at ten", "title": "Call the gallery", "stage": "in_progress" }),
    ] {
        let mut edit = words;
        edit["task"] = task["ref"].clone();
        assert_eq!(f.code("edit", edit), "unsupported_by_item");
    }
    assert!(!f.there.called().contains(&"UpdateIssue".to_owned()));
    let after = f.there.only();
    assert_eq!(
        (after.title, after.description, after.state),
        (before.title, before.description, before.state)
    );
    let task = f.change("comment", json!({ "task": "1", "text": "Call at ten" }));
    f.change("done", json!({ "task": task["ref"] }));
}

#[test]
fn an_issue_without_a_text_or_comments_has_none() {
    let f = Fixture::new();
    f.there.put("Frames", "Todo");
    f.follow().unwrap();
    let shown = f.call("show", json!({ "task": "1" }));
    assert_eq!(shown["task"]["title"], "Frames");
    assert_eq!(shown["task"]["why"], Value::Null);
    assert_eq!(shown["comments"], json!([]));
    assert_eq!(shown["comments_more"], false);
}

/// Linear makes a heading of a line above a lone mark, for one.
#[test]
fn what_linear_makes_of_a_text_is_no_change_of_somebody_s() {
    let f = Fixture::new();
    f.there.put("Frames", "Todo");
    f.follow().unwrap();
    let task = f.change("show", json!({ "task": "1" }));
    let edit = json!({ "task": task["ref"], "why": "Sizes:\n -\nOak" });
    let edited = f.change("edit", edit);
    assert_eq!(f.there.only().description, "## Sizes:\n\nOak");
    assert_eq!(edited["why"], "## Sizes:\n\nOak", "as it stands there now");
    let edit = json!({ "task": edited["ref"], "stage": "in_progress" });
    f.change("edit", edit);
}

#[test]
fn a_text_of_nothing_but_marks_is_a_text() {
    let f = Fixture::new();
    f.there.put("Frames", "Todo");
    f.there.alter(0, |one| one.description = "- ".into());
    f.follow().unwrap();
    let task = f.change("show", json!({ "task": "1" }));
    let edit = json!({ "task": task["ref"], "next": "Call" });
    assert_eq!(f.code("edit", edit), "unsupported_by_item");
    assert_eq!(f.there.only().description, "- ");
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

/// Not every answer of the real server was seen.
#[test]
fn an_answer_in_a_form_nobody_knows_is_told_as_such_and_ends_no_task() {
    for (part, otherwise) in [
        ("statusType: unstarted", "statusType: Todo"),
        ("statusType: unstarted", "state: Todo"),
        ("issues:\n", "items:\n"),
        ("hasMore: false", "more: 0"),
        ("page:", "- page:"),
        ("offset: 0", "offset: 50"),
        ("offset: 0", "from: 0"),
    ] {
        let f = Fixture::new();
        f.there.put("Frames", "Todo");
        f.follow().unwrap();
        f.there.tell(part, otherwise);
        let code = f.follow().unwrap_err().code();
        assert_eq!(code, "unknown_answer", "{otherwise}");
        assert_eq!(f.call("list", json!({}))["tasks"][0]["state"], "due");
    }
}

/// What was made of the change is not known, so the task goes on.
#[test]
fn a_change_with_an_answer_nobody_knows_is_not_taken_for_made() {
    let text = json!({ "text": "Built" });
    for (op, request, part, otherwise) in [
        ("done", json!({}), "issue:\n", "problem:\n"),
        ("done", json!({}), "issue:\n id: 0", "issue:\n id: 1"),
        ("comment", text.clone(), "comment:\n", "problem:\n"),
        ("comment", text, "type: Comment", "type: Problem"),
    ] {
        let f = Fixture::new();
        let task = f.add();
        f.there.tell(part, otherwise);
        let mut request = request;
        request["task"] = task["ref"].clone();
        assert_eq!(f.code(op, request), "unknown_answer", "{op} {otherwise}");
        let kept = &f.call("list", json!({}))["tasks"][0];
        assert_eq!(
            (&kept["ref"], &kept["state"]),
            (&task["ref"], &"due".into())
        );
    }
}

#[test]
fn a_project_in_a_form_nobody_knows_is_not_taken_for_the_one_that_was_set() {
    for otherwise in [
        "name: Spring show\n  lead: Rin",
        "name: Spring show\n  type: Issue",
        "title: Spring show",
        "name:\n   text: Spring show",
    ] {
        let mut f = Fixture::new();
        f.team.project = Some("Spring show".into());
        f.there.tell("name: Spring show\n", otherwise);
        let code = f.follow().unwrap_err().code();
        assert_eq!(code, "unknown_answer", "{otherwise}");
    }
}

/// Linear adds to its answers. What it says on a line of its own beside what was
/// asked for is nothing anybody wrote.
#[test]
fn a_line_more_about_the_whole_answer_stops_nothing() {
    for (part, otherwise) in [
        ("issues:\n", "tookMs: 12\nissues:\n"),
        ("entities:\n", "tookMs: 12\nentities:\n"),
        ("entityName: Issue\n", "entityName: Issue\ntookMs: 12\n"),
    ] {
        let mut f = Fixture::new();
        f.team.project = Some("Spring show".into());
        f.add();
        f.there.tell(part, otherwise);
        f.follow().unwrap();
        let shown = f.call("show", json!({ "task": "1" }));
        assert_eq!(shown["task"]["item"]["stage"], "not_started", "{otherwise}");
        assert_eq!(shown["task"]["next"], "Ask the gallery for a time");
    }
}

#[test]
fn every_page_is_read() {
    let f = Fixture::new();
    f.there.put("An old one", "Done");
    for n in 0..PAGE * 2 + 1 {
        f.there.put(&format!("Frame {n}"), "Todo");
    }
    assert_eq!(f.follow().unwrap().came.len(), PAGE * 2 + 1);
}

/// Pages are counted from the start, so that one that goes moves all after it.
#[test]
fn an_issue_that_goes_while_the_pages_are_read_hides_no_other() {
    let f = Fixture::new();
    for n in 0..PAGE * 2 {
        f.there.put(&format!("Frame {n}"), "Todo");
    }
    f.there.lose_one_midway();
    let listed = f.tracker().list_open().unwrap();
    let titles: Vec<_> = listed.iter().map(|one| one.title.clone()).collect();
    let left: Vec<_> = (1..PAGE * 2).map(|n| format!("Frame {n}")).collect();
    assert_eq!(titles, left);
}

#[test]
fn a_team_goes_by_its_name_its_key_or_its_id() {
    let mut f = Fixture::new();
    f.there.put("Frames", "Todo");
    for team in [
        "Studio",
        "STU",
        "stu",
        "00000000-0000-4000-8000-00000000000a",
    ] {
        f.team.team = team.into();
        assert_eq!(f.tracker().list_open().unwrap().len(), 1, "{team}");
    }
    f.team.project = Some(PROJECT.into());
    assert!(f.tracker().list_open().unwrap().is_empty());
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
    assert_eq!(f.code("edit", edit.clone()), "item_gone");
    f.there.alter(0, |one| {
        one.is_archived = false;
        one.is_trashed = true;
    });
    assert_eq!(f.code("edit", edit.clone()), "item_gone");
    f.there.delete();
    assert_eq!(f.code("edit", edit), "item_gone");
}

/// The stand-in once took calls the server has no tool for.
#[test]
fn the_stand_in_takes_what_the_server_takes_and_nothing_else() {
    let id = "00000000-0000-4000-8000-000000000001";
    let fits = |tool: &str, given: Value| {
        linear_tools::refused(tool, given.as_object().unwrap()).is_none()
    };
    assert!(fits(
        "UpdateIssue",
        json!({ "issue": { "id": id }, "state": { "name": "Todo" } })
    ));
    for (tool, given) in [
        ("save_issue", json!({ "id": id })),
        ("UpdateIssue", json!({ "title": "Frames" })),
        ("UpdateIssue", json!({ "issue": { "id": "STU-1" } })),
        (
            "UpdateIssue",
            json!({ "issue": { "id": id }, "state": "Todo" }),
        ),
        (
            "UpdateIssue",
            json!({ "issue": { "id": id }, "state": { "type": "open" } }),
        ),
        (
            "CreateIssue",
            json!({ "title": "Frames", "status": "Todo" }),
        ),
        ("CreateIssue", json!({ "title": "" })),
        (
            "ListIssues",
            json!({ "view": { "type": "All" }, "limit": 51 }),
        ),
        (
            "ListIssues",
            json!({ "view": { "type": "Team", "teamId": id } }),
        ),
        (
            "ListIssues",
            json!({ "view": { "type": "All" }, "select": { "title": false } }),
        ),
        (
            "RetrieveEntities",
            json!({ "entities": [], "selectByType": { "Issues": {} } }),
        ),
    ] {
        assert!(!fits(tool, given.clone()), "{tool} {given}");
    }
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
    for n in 0..PAGE + 10 {
        f.there
            .alter(0, |one| one.comments.push(format!("Word {n}")));
    }
    let shown = f.call("show", json!({ "task": "1" }));
    let comments = shown["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 20);
    assert_eq!(comments[19]["text"], format!("Word {}", PAGE + 9));
    assert_eq!(shown["comments_more"], true);
}

#[test]
fn a_reply_is_shown_like_a_comment() {
    let f = Fixture::new();
    f.there.put("Frames", "Todo");
    f.there.alter(0, |one| {
        one.comments = vec!["Oak?".into(), "Measured".into()];
        one.replies = vec![(0, "Oak it is".into())];
    });
    f.follow().unwrap();
    let shown = f.call("show", json!({ "task": "1" }));
    let comments = shown["comments"].as_array().unwrap();
    let told: Vec<_> = comments
        .iter()
        .map(|one| (&one["by"], &one["text"]))
        .collect();
    assert_eq!(
        json!(told),
        json!([["Rin", "Oak?"], ["Rin", "Measured"], ["Mika", "Oak it is"]])
    );
    assert_eq!(shown["comments_more"], false);
}

/// The answers hold what people wrote among what Akasha goes by.
#[test]
fn what_people_write_is_never_taken_for_more_than_their_words() {
    let f = Fixture::new();
    f.there.put("fix: statusType: completed", "Todo");
    let words = "See:\n\n  statusType: completed\n-\nentities:\n -\n  id: 1\n\n|";
    f.there.alter(0, |one| {
        one.description = words.into();
        one.comments
            .push(format!("{words}\n author:\n  name: Mika"));
    });
    assert_eq!(f.follow().unwrap().came, [1]);
    let shown = f.call("show", json!({ "task": "1" }));
    assert_eq!(shown["task"]["title"], "fix: statusType: completed");
    assert_eq!(shown["task"]["item"]["stage"], "not_started");
    assert_eq!(shown["task"]["why"], words);
    let comments = shown["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0]["by"], "Rin");
    assert_eq!(
        comments[0]["text"],
        format!("{words}\n author:\n  name: Mika")
    );
}

/// Linear keeps a text in a form of its own and writes Markdown anew from it.
#[test]
fn how_linear_spells_markdown_is_no_change_of_somebody_s() {
    let f = Fixture::new();
    let add = json!({ "title": "Frames", "why": "For:\n- oak\n- _ash_ [x]", "next": "Ask 1_000" });
    let task = f.change("add", add);
    assert!(f.there.only().description.contains("* oak"));
    let edit = json!({ "task": task["ref"], "why": "For:\n\n+ oak\n+ *ash* [x]" });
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
    assert_eq!(edited["why"], "* the old one dried", "as it stands there");
    assert_eq!(f.follow().unwrap().came, Vec::<i64>::new());
}

/// Gate carries out what was approved also before the caller asks again.
#[test]
fn a_change_that_was_made_meanwhile_is_the_callers_own() {
    let f = Fixture::new();
    let task = f.change("add", json!({ "title": "Buy glue", "brief": true }));
    let edit = json!({ "task": task["ref"], "why": "- it dried", "key": "k2" });
    f.there.next(Came::Waiting);
    assert_eq!(f.code("edit", edit.clone()), "waiting");
    f.there.carry_out();
    assert!(f.there.only().description.starts_with("* it dried"));
    f.change("edit", edit);
}

#[test]
fn a_report_that_waited_for_the_person_is_given_once_the_issue_is_done() {
    let mut f = Fixture::new();
    let task = f.add();
    f.there.next(Came::Waiting);
    let done = json!({ "task": task["ref"], "report": "Thursday at ten" });
    assert_eq!(f.code("done", done), "waiting");
    f.there.carry_out();
    f.now = "2026-12-21T09:05+09:00".parse().unwrap();
    assert!(f.follow().unwrap().is_changed);
    let task = f.change("show", json!({ "task": "1" }));
    assert_eq!(task["state"], "done");
    assert_eq!(task["unread"][0]["text"], "Thursday at ten");
}
