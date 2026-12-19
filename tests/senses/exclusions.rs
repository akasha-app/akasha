use super::fixture::{CLAUDE, Fixture, NOTES, NOTES_WITH_EXCLUSIONS, claude, one};
use akasha::senses::ChangeKind::{Deleted, Updated};

const LONG_CLIENT_NOTE: &str = "CLIENT-PRIVATE\n\n1\n2\n3\n4\n5\n6\n7\n8\nterms v1\n";

#[test]
fn excluded_notes_are_neither_reported_nor_kept() {
    let f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    f.write("notes/client.md", "draft\n");
    f.sync_and_read();

    f.write("notes/private/fees.md", "fee table\n");
    f.write("notes/client.md", "CLIENT-PRIVATE terms\n");
    assert_eq!(f.sync_and_read(), []);
    assert_eq!(
        f.count("snapshots WHERE body LIKE '%CLIENT-PRIVATE%' OR body LIKE '%fee table%'"),
        0
    );

    f.write("notes/client.md", "public terms\n");
    let c = one(f.sync_and_read());
    assert_eq!((c.change, c.diff.as_str()), (Updated, ""));
    assert_eq!(c.text.as_deref(), Some("public terms\n"));
}

#[test]
fn sessions_drop_excluded_directories_text_and_tools() {
    let f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude","entries":["message","tool_call","tool_result"]}],
        "exclude":{"paths":["/private"],"text":["CLIENT-PRIVATE"],"tools":["Read"]}}"#,
    );
    f.write("claude/a.jsonl", "");
    f.write("claude/b.jsonl", "");
    f.sync_and_read();

    f.append(
        "claude/a.jsonl",
        &claude("user", "/private/x", "t1", r#""secret plans""#),
    );
    f.append(
        "claude/b.jsonl",
        &[
            claude("user", "/studio", "t1", r#""CLIENT-PRIVATE fee""#),
            claude("assistant", "/studio", "t2", r#"[{"type":"tool_use","id":"r","name":"Read","input":{"path":"x"}},{"type":"tool_use","id":"g","name":"Grep","input":{"q":"PX"}}]"#),
            claude("user", "/studio", "t3", r#"[{"type":"tool_result","tool_use_id":"r","content":"file body"},{"type":"tool_result","tool_use_id":"g","content":"PX-17"}]"#),
        ]
        .concat(),
    );
    let c = one(f.sync_and_read());
    assert_eq!(c.entity, "b.jsonl");
    let entries: Vec<_> = c
        .entries
        .iter()
        .map(|e| (e.tool.as_str(), e.text.as_str()))
        .collect();
    assert_eq!(entries, [("Grep", r#"{"q":"PX"}"#), ("Grep", "PX-17")]);
}

#[test]
fn results_of_forgotten_calls_are_dropped_when_tools_are_excluded() {
    let f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude","entries":["tool_result"]}],"exclude":{"tools":["Read"]}}"#,
    );
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        &claude(
            "user",
            "/studio",
            "t1",
            r#"[{"type":"tool_result","tool_use_id":"unknown","content":"file body"}]"#,
        ),
    );
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn an_exclusion_added_later_also_covers_the_kept_version() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/client.md", "CLIENT-PRIVATE terms\n");
    f.sync_and_read();
    f.configure(NOTES_WITH_EXCLUSIONS);
    f.sync_and_read();
    assert_eq!(f.count("snapshots WHERE body LIKE '%CLIENT-PRIVATE%'"), 0);
    f.write("notes/client.md", "public terms\n");
    let c = one(f.sync_and_read());
    assert_eq!(c.diff, "");
    assert_eq!(c.text.as_deref(), Some("public terms\n"));
}

#[test]
fn an_exclusion_lifted_by_the_same_edit_still_hides_the_earlier_version() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/client.md", "CLIENT-PRIVATE terms\n");
    f.sync_and_read();
    f.configure(NOTES_WITH_EXCLUSIONS);
    f.write("notes/client.md", "public terms\n");
    let c = one(f.sync_and_read());
    assert_eq!(c.diff, "");
    assert_eq!(c.text.as_deref(), Some("public terms\n"));
}

#[test]
fn exclusions_added_later_also_apply_to_recorded_changes() {
    let mut f = Fixture::new(NOTES);
    f.mkdir("notes");
    f.sync();
    f.write("notes/fees.md", "CLIENT-PRIVATE fee\n");
    f.write("notes/public.md", "hello\n");
    f.write("notes/private/plan.md", "plan\n");
    f.sync();
    f.configure(NOTES_WITH_EXCLUSIONS);
    assert_eq!(one(f.sync_and_read()).entity, "public.md");
}

#[test]
fn excluding_a_path_is_not_reported_as_deletion() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/private/plan.md", "plan\n");
    f.sync_and_read();
    f.configure(NOTES_WITH_EXCLUSIONS);
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn recorded_entries_of_a_directory_excluded_later_are_hidden() {
    let mut f = Fixture::new(CLAUDE);
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        &(claude("user", "/private/x", "t1", r#""secret plan""#)
            + &claude("user", "/studio", "t2", r#""public plan""#)),
    );
    f.sync();
    f.configure(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude"}],"exclude":{"paths":["/private"]}}"#,
    );
    let c = one(f.sync_and_read());
    assert_eq!(c.entries.len(), 1);
    assert_eq!(c.entries[0].text, "public plan");
}

#[test]
fn recorded_changes_of_a_note_excluded_later_are_withdrawn() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/client.md", LONG_CLIENT_NOTE);
    f.sync_and_read();
    f.write("notes/client.md", LONG_CLIENT_NOTE.replace("v1", "v2"));
    f.sync();
    f.configure(NOTES_WITH_EXCLUSIONS);
    assert_eq!(f.sync_and_read(), []);
    assert_eq!(f.count("items"), 0);
}

#[test]
fn a_deleted_note_excluded_later_does_not_leak_its_earlier_diff() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/client.md", LONG_CLIENT_NOTE);
    f.sync_and_read();
    f.write("notes/client.md", LONG_CLIENT_NOTE.replace("v1", "v2"));
    f.sync();
    f.configure(NOTES_WITH_EXCLUSIONS);
    f.remove("notes/client.md");
    let got: Vec<_> = f.sync_and_read().iter().map(|c| c.change).collect();
    assert_eq!(got, [Deleted]);
}

#[test]
fn a_path_exclusion_covers_notes_from_an_earlier_root() {
    let mut f = Fixture::new(&NOTES.replace("DIR/notes", "DIR/private-notes"));
    f.write("private-notes/a.md", "one\n");
    f.write("public-notes/b.md", "two\n");
    f.sync_and_read();
    f.write("private-notes/a.md", "fee=9999\n");
    f.sync();
    f.configure(
        r#"{"version":1,"sources":[{"id":"studio","kind":"markdown","root":"DIR/public-notes"}],"exclude":{"paths":["DIR/private-notes"]}}"#,
    );
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_truncated_entry_excluded_later_is_withheld() {
    let mut f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude"}],"max_text_bytes":8}"#,
    );
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        &claude("user", "/studio", "t1", r#""fee=9999 CLIENT-PRIVATE""#),
    );
    f.sync();
    f.configure(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude"}],"max_text_bytes":8,"exclude":{"text":["CLIENT-PRIVATE"]}}"#,
    );
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_note_no_longer_excluded_is_reported_when_deleted() {
    let mut f = Fixture::new(NOTES_WITH_EXCLUSIONS);
    f.write("notes/client.md", "CLIENT-PRIVATE terms\n");
    f.sync_and_read();
    f.configure(NOTES);
    f.sync_and_read();
    f.remove("notes/client.md");
    assert_eq!(one(f.sync_and_read()).change, Deleted);
}

#[test]
fn a_root_linked_into_an_excluded_path_reads_nothing_from_it() {
    let f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"studio","kind":"markdown","root":"DIR/notes","backfill":true}],"exclude":{"paths":["DIR/private"]}}"#,
    );
    f.write("private/a.md", "fee=9999\n");
    f.link("private", "notes");
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_session_directory_reached_through_a_link_is_excluded() {
    let f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude"}],"exclude":{"paths":["DIR/client"]}}"#,
    );
    f.mkdir("client");
    f.link("client", "alias");
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    let alias = f.expand("DIR/alias");
    let removed = f.expand("DIR/alias/removed");
    f.append(
        "claude/s.jsonl",
        &(claude("user", &alias, "t1", r#""fee=9999""#)
            + &claude("user", &removed, "t2", r#""fee=8888""#)),
    );
    assert_eq!(f.sync_and_read(), []);
    assert_eq!(f.count("items"), 0);
}

#[test]
fn a_change_keeps_where_its_root_pointed_when_recorded() {
    let mut f = Fixture::new(NOTES);
    f.write("private/a.md", "one\n");
    f.write("public/a.md", "one\n");
    f.link("private", "notes");
    f.sync_and_read();
    f.write("private/b.md", "fee=9999\n");
    f.sync();
    f.remove("notes");
    f.link("public", "notes");
    f.configure(
        r#"{"version":1,"sources":[{"id":"studio","kind":"markdown","root":"DIR/notes"}],"exclude":{"paths":["DIR/private"]}}"#,
    );
    // That it is gone from where the source leads now is no secret.
    let news = f.sync_and_read();
    assert!(news.iter().all(|change| change.change == Deleted));
    assert!(!format!("{news:?}").contains("9999"));
}
