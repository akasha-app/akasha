use crate::fixture::Fixture;
use serde_json::{Value, json};

#[test]
fn a_list_takes_its_titles_from_the_board_in_one_reading() {
    let f = Fixture::new();
    f.hub.put("Frames", "Oak", Some("In Progress"));
    f.hub.put("Glue", "", Some("Review"));
    f.hub.put("Paper", "", None);
    f.follow();
    f.hub.called();
    let listed = f.ok("list", json!({}));
    let found: Vec<_> = listed["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| (task["title"].clone(), task["item"]["stage"].clone()))
        .collect();
    let expected = [
        ("Frames", "in_progress"),
        // A column the settings do not name lies between the others.
        ("Glue", "in_progress"),
        ("Paper", "not_started"),
    ]
    .map(|(title, stage)| (json!(title), json!(stage)));
    assert_eq!(found, expected);
    assert_eq!(
        f.hub.called(),
        [
            "get_me",
            "projects_list list_projects",
            "projects_list list_project_items"
        ]
    );
}

#[test]
fn a_task_shows_the_latest_comments() {
    let f = Fixture::new();
    let id = f.hub.put("Frames", "Oak", None);
    f.hub.alter(id, |one| {
        one.comments = (0..130)
            .map(|n| ("mika".into(), format!("Word {n}")))
            .collect();
    });
    f.follow();
    let shown = f.ok("show", json!({ "task": "1" }));
    let comments = shown["comments"].as_array().unwrap();
    assert_eq!(comments.len(), 20);
    assert_eq!(comments[19]["text"], "Word 129");
    assert_eq!(shown["comments_more"], true);
}

#[test]
fn a_board_that_does_not_answer_leaves_the_rest_readable() {
    let f = Fixture::new();
    f.add();
    f.hub.room().is_away = true;
    let task = &f.ok("list", json!({}))["tasks"][0];
    assert_eq!(task["title"], Value::Null);
    assert_eq!(task["item"]["problem"], "tracker_unreachable");
    assert_eq!(f.show(task)["item"]["problem"], "tracker_unreachable");
    assert_eq!(f.due().len(), 1);
}

#[test]
fn a_board_that_is_not_there_is_told_as_such() {
    let mut f = Fixture::new();
    f.project.board = "Attic".into();
    let add = json!({ "title": "Buy glue", "brief": true });
    assert_eq!(f.code("add", add), "unknown_board");
}

#[test]
fn the_board_of_a_named_owner_is_found() {
    let mut f = Fixture::new();
    f.project.owner = Some("rin".into());
    f.hub.put("Frames", "Oak", None);
    assert_eq!(f.follow().titles.len(), 1);
}

#[test]
fn the_board_of_an_organization_is_one_and_can_be_worked_on() {
    let mut f = Fixture::new();
    f.project.owner = Some("rin".into());
    f.hub.room().is_organization = true;
    let task = f.add();
    f.change("done", json!({ "task": task["ref"] }));
    assert_eq!(f.hub.entries()[0].status.as_deref(), Some("Done"));
}

#[test]
fn two_open_boards_of_one_name_are_told_as_such() {
    let mut f = Fixture::new();
    f.hub.room().has_twin = true;
    let add = json!({ "title": "Buy glue", "brief": true });
    assert_eq!(f.code("add", add.clone()), "several_boards");
    f.project.owner = Some("rin".into());
    assert_eq!(f.code("add", add), "several_boards");
}

#[test]
fn an_owner_without_boards_has_no_such_board() {
    let mut f = Fixture::new();
    f.project.owner = Some("mika".into());
    let add = json!({ "title": "Buy glue", "brief": true });
    assert_eq!(f.code("add", add), "unknown_board");
}

#[test]
fn a_server_that_answers_an_older_client_is_understood_as_well() {
    let f = Fixture::new();
    f.hub.room().speaks_older = true;
    let task = f.add();
    let there = f.hub.entries()[0].id;
    f.hub.alter(there, |one| {
        one.comments.push(("mika".into(), "Ten?".into()));
    });
    let shown = f.ok("show", json!({ "task": task["id"].to_string() }));
    assert_eq!(shown["task"]["title"], "Confirm the gallery pickup");
    assert_eq!(shown["comments"][0]["text"], "Ten?");
    assert_eq!(f.follow().titles.len(), 1);
}

#[test]
fn a_person_reads_where_a_task_lies() {
    let f = Fixture::new();
    f.add();
    let zone = f.moment().zone;
    let shown = akasha_task::render(&f.ok("show", json!({ "task": "1" })), &zone);
    assert!(shown.contains("Confirm the gallery pickup"), "{shown}");
    assert!(
        shown.contains("https://github.example/rin/desk/issues/1"),
        "{shown}"
    );
    let mut here = f.tasks_at_a_terminal();
    let listed = akasha_task::render(&f.call_on(&mut here, "list", json!({})), &zone);
    assert!(!listed.contains("null"), "{listed}");
    assert!(listed.contains("issues/1"), "{listed}");
}
