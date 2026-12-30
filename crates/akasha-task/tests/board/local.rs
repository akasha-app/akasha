use crate::fixture::{Fixture, code};
use serde_json::{Value, json};

fn format(f: &Fixture) -> i64 {
    let db = rusqlite::Connection::open(f.path.join("task.sqlite3")).unwrap();
    db.query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap()
}

/// Every byte of the database that holds tasks, as text.
fn stored(f: &Fixture) -> String {
    let db = rusqlite::Connection::open(f.path.join("task.sqlite3")).unwrap();
    let mut all = String::new();
    for query in [
        "SELECT body FROM tasks",
        "SELECT entry FROM log",
        "SELECT request || answer FROM receipts",
    ] {
        let mut statement = db.prepare(query).unwrap();
        let rows = statement.query_map([], |row| row.get::<_, String>(0));
        rows.unwrap().for_each(|row| all += &row.unwrap());
    }
    all
}

#[test]
fn a_repeating_task_and_what_was_here_before_stay_here() {
    let f = Fixture::new();
    let old = json!({ "title": "Water the ferns", "brief": true });
    let old = f.call_on(&mut f.without_a_tracker(), "add", old)["task"].clone();
    assert_eq!(old["item"], Value::Null);
    let dream = f.change(
        "add",
        json!({ "title": "Dream", "brief": true, "every": "day", "at": "2026-12-22" }),
    );
    assert_eq!(dream["item"], Value::Null);
    let edited = f.change("edit", json!({ "task": old["ref"], "next": "Buy a can" }));
    assert_eq!(edited["next"], "Buy a can");
    f.change("comment", json!({ "task": "1", "text": "Not the cactus" }));
    let log = f.ok("show", json!({ "task": "1" }))["log"].clone();
    assert_eq!(log[2]["text"], "Not the cactus");
    f.change("done", json!({ "task": edited["ref"] }));
    f.change("done", json!({ "task": dream["ref"] }));
    assert!(f.hub.called().is_empty());
    let stage = json!({ "task": dream["id"].to_string() + "@2", "stage": "in_progress" });
    assert_eq!(f.code("edit", stage), "unsupported_by_item");
    // An older version still reads what holds nothing new.
    assert_eq!(format(&f), 1);
    f.add();
    assert_eq!(format(&f), 2);
}

#[test]
fn nothing_an_item_says_is_kept_here() {
    let f = Fixture::new();
    let words = json!({ "title": "Velvet", "why": "Because of velvet", "next": "Buy velvet",
                        "key": "k1" });
    let task = f.change("add", words);
    let edit = json!({ "task": task["ref"], "next": "More velvet", "key": "k2" });
    let task = f.change("edit", edit);
    let comment = json!({ "task": "1", "text": "Velvet it is", "key": "k3" });
    f.change("comment", comment);
    f.show(&task);
    f.ok("list", json!({}));
    let stored = stored(&f).to_lowercase();
    assert!(!stored.contains("velvet"), "{stored}");
}

#[test]
fn a_key_used_for_other_words_is_refused() {
    let f = Fixture::new();
    let add = |title: &str| json!({ "title": title, "brief": true, "key": "k1" });
    f.change("add", add("Frames"));
    f.hub.called();
    assert_eq!(f.code("add", add("Glue")), "key_reused");
    assert!(f.hub.called().is_empty());
}

#[test]
fn without_a_way_to_the_board_only_the_work_on_it_can_change() {
    let f = Fixture::new();
    let task = f.add();
    let mut here = f.tasks_at_a_terminal();
    let mut call = |op: &str, request: Value| f.call_on(&mut here, op, request);
    let listed = call("list", json!({}));
    let shown = &listed["tasks"][0];
    assert_eq!(shown["title"], Value::Null);
    assert_eq!(shown["item"]["problem"], "tracker_unreachable");
    assert_eq!(shown["item"]["url"], task["item"]["url"]);
    let shown = call("show", json!({ "task": "1" }));
    assert_eq!(shown["task"]["title"], Value::Null);
    for (op, request) in [
        ("add", json!({ "title": "Buy glue", "brief": true })),
        ("edit", json!({ "task": task["ref"], "title": "Glue" })),
        (
            "edit",
            json!({ "task": task["ref"], "stage": "in_progress" }),
        ),
        ("done", json!({ "task": task["ref"] })),
        ("comment", json!({ "task": "1", "text": "Glue" })),
    ] {
        assert_eq!(code(&call(op, request)), "tracker_unreachable", "{op}");
    }
    let edited = call("edit", json!({ "task": task["ref"], "at": "+1d" }));
    assert_eq!(edited["task"]["state"], "later");
    let dropped = call("drop", json!({ "task": edited["task"]["ref"] }));
    assert_eq!(dropped["task"]["state"], "dropped");
}

#[test]
fn without_a_tracker_what_belongs_to_a_board_waits_unseen() {
    let f = Fixture::new();
    let task = f.add();
    let mut none = f.without_a_tracker();
    assert_eq!(f.call_on(&mut none, "list", json!({}))["tasks"], json!([]));
    assert_eq!(f.call_on(&mut none, "due", json!({}))["due"], json!([]));
    let add = json!({ "title": "Buy glue", "brief": true });
    let local = f.call_on(&mut none, "add", add);
    assert_eq!(local["task"]["title"], "Buy glue");
    assert_eq!(f.show(&task), task);
    assert_eq!(f.due().len(), 2);
}
