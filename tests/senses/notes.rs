use super::fixture::{Fixture, NOTES, one};
use akasha::senses::ChangeKind::{Created, Deleted, Updated};

const BACKFILL: &str = r#"{"version":1,"sources":[{"id":"studio","kind":"markdown","root":"DIR/notes","backfill":true}]}"#;

#[test]
fn first_run_records_existing_notes_without_reporting_them() {
    let f = Fixture::new(NOTES);
    f.write("notes/plan.md", "Proofs use blue paper.\n");
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn backfill_reports_existing_notes_on_the_first_run() {
    let f = Fixture::new(BACKFILL);
    f.write("notes/plan.md", "Proofs use blue paper.\n");
    let c = one(f.sync_and_read());
    assert_eq!(c.change, Created);
    assert_eq!(c.text.as_deref(), Some("Proofs use blue paper.\n"));
}

#[test]
fn note_edits_are_reported_as_diffs_of_the_changed_lines() {
    let f = Fixture::new(NOTES);
    f.write("notes/px17.md", "# PX-17\n\nPickup on Friday.\n");
    f.sync_and_read();

    f.write("notes/px17.md", "# PX-17\n\nPickup on Thursday.\n");
    let c = one(f.sync_and_read());
    assert_eq!(c.change, Updated);
    assert_eq!(
        (c.entity.as_str(), c.source.as_str()),
        ("px17.md", "studio")
    );
    assert_eq!(
        c.diff,
        "@@ -1,3 +1,3 @@\n # PX-17\n \n-Pickup on Friday.\n+Pickup on Thursday.\n"
    );
    assert_eq!(c.text, None);
    assert_eq!(c.observed_at, "2026-12-18T09:00:00Z");
}

#[test]
fn new_and_removed_notes_are_reported() {
    let f = Fixture::new(NOTES);
    f.write("notes/old.md", "old\n");
    f.sync_and_read();

    f.write(
        "notes/winter/show.md",
        "White paper for exhibition copies.\n",
    );
    f.remove("notes/old.md");
    let got = f.sync_and_read();
    let got: Vec<_> = got.iter().map(|c| (c.entity.as_str(), c.change)).collect();
    assert_eq!(got, [("winter/show.md", Created), ("old.md", Deleted)]);
}

#[test]
fn only_markdown_files_are_notes() {
    let f = Fixture::new(BACKFILL);
    f.write("notes/plan.txt", "text\n");
    f.write("notes/folder.md/inner.txt", "text\n");
    f.write("notes/.md", "nameless\n");
    f.write("outside.md", "linked\n");
    f.link("outside.md", "notes/link.md");
    assert_eq!(one(f.sync_and_read()).entity, ".md");
}

#[test]
fn a_change_of_only_the_final_newline_is_not_reported() {
    let f = Fixture::new(NOTES);
    f.write("notes/a.md", "a\n");
    f.sync_and_read();
    f.write("notes/a.md", "a");
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_recreated_note_is_reported_again_with_a_new_identity() {
    let f = Fixture::new(NOTES);
    f.mkdir("notes");
    f.sync();
    f.write("notes/a.md", "a\n");
    let created = one(f.sync_and_read());
    f.remove("notes/a.md");
    one(f.sync_and_read());
    f.write("notes/a.md", "a\n");
    let again = one(f.sync_and_read());
    assert_eq!(again.change, Created);
    assert_ne!(again.id, created.id);
}

#[test]
fn long_text_is_cut_at_a_character_boundary_within_the_limit() {
    let f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"studio","kind":"markdown","root":"DIR/notes"}],"max_text_bytes":8}"#,
    );
    f.mkdir("notes");
    f.sync_and_read();
    f.write("notes/long.md", "あいうえお\n");
    let c = one(f.sync_and_read());
    assert!(c.truncated);
    assert_eq!(c.text.as_deref(), Some("あい"));
}

#[test]
fn a_note_that_is_not_valid_text_is_still_reported_and_compared() {
    let f = Fixture::new(NOTES);
    f.mkdir("notes");
    f.sync();
    f.write("notes/a.md", b"one\nP\xe3\x81X\n");
    assert_eq!(
        one(f.sync_and_read()).text.as_deref(),
        Some("one\nP\u{fffd}\u{fffd}X\n")
    );
    f.write("notes/a.md", b"two\nP\xe3\x81X\n");
    assert_eq!(
        one(f.sync_and_read()).diff,
        "@@ -1,2 +1,2 @@\n-one\n+two\n P\u{fffd}\u{fffd}X\n"
    );
}

#[test]
fn a_note_over_the_size_limit_is_skipped_and_not_reported_deleted() {
    let f = Fixture::new(NOTES);
    f.write("notes/a.md", "small\n");
    f.sync_and_read();
    f.write("notes/a.md", vec![b'a'; (16 << 20) + 1]);
    assert_eq!(f.sync()[0].error.as_deref(), Some("too_large"));
    assert_eq!(f.sync_and_read(), []);
    f.write("notes/a.md", "small again\n");
    assert_eq!(one(f.sync_and_read()).change, Updated);
}

#[test]
fn an_unreadable_root_reports_an_error_and_keeps_the_baseline() {
    let f = Fixture::new(NOTES);
    f.write("notes/a.md", "a\n");
    f.sync_and_read();

    std::fs::rename(f.path("notes"), f.path("moved")).unwrap();
    assert_eq!(f.sync()[0].error.as_deref(), Some("unreadable"));
    std::fs::rename(f.path("moved"), f.path("notes")).unwrap();
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn no_deletion_is_reported_while_part_of_the_source_is_unreadable() {
    let f = Fixture::new(NOTES);
    f.write("notes/old/a.md", "a\n");
    f.write("notes/b.md", "b\n");
    f.sync_and_read();
    f.remove("notes/b.md");
    f.chmod("notes/old", 0);
    let results = f.sync();
    f.chmod("notes/old", 0o700);
    assert_eq!(results[0].error.as_deref(), Some("unreadable"));
    assert_eq!(f.unread(), []);
    assert_eq!(one(f.sync_and_read()).entity, "b.md");
}

#[test]
fn a_failed_first_run_is_visible_in_status_and_the_next_stays_quiet() {
    let f = Fixture::new(NOTES);
    f.sync();
    let known = f.inbox().sources().unwrap();
    assert_eq!(known[0].error.as_deref(), Some("unreadable"));
    let nine = "2026-12-18T09:00:00Z".parse().unwrap();
    assert_eq!(known[0].last_run, Some(nine));
    f.write("notes/a.md", "a\n");
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_note_unreadable_at_the_quiet_start_stays_quiet_when_readable() {
    let f = Fixture::new(NOTES);
    f.write("notes/a.md", "existing terms\n");
    f.chmod("notes/a.md", 0);
    f.sync_and_read();
    f.chmod("notes/a.md", 0o600);
    assert_eq!(f.sync_and_read(), []);
    f.write("notes/a.md", "changed terms\n");
    assert_eq!(one(f.sync_and_read()).change, Updated);
}

#[test]
fn a_directory_unreadable_at_the_quiet_start_stays_quiet_when_readable() {
    let f = Fixture::new(NOTES);
    f.write("notes/old/a.md", "existing terms\n");
    f.chmod("notes/old", 0);
    f.sync_and_read();
    f.chmod("notes/old", 0o700);
    assert_eq!(f.sync_and_read(), []);
    f.write("notes/old/a.md", "changed terms\n");
    assert_eq!(one(f.sync_and_read()).change, Updated);
}

#[test]
fn changing_what_a_source_reads_starts_it_over_quietly() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/a.md", "a\n");
    f.write("other/b.md", "b\n");
    f.sync_and_read();
    f.configure(&NOTES.replace("DIR/notes", "DIR/other"));
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn removing_a_source_and_adding_it_back_starts_it_over_quietly() {
    let mut f = Fixture::new(NOTES);
    f.write("notes/a.md", "a\n");
    f.write("other/b.md", "b\n");
    f.sync_and_read();
    f.configure(
        &NOTES
            .replace("DIR/notes", "DIR/other")
            .replace("studio", "other"),
    );
    f.sync_and_read();
    f.write("notes/a.md", "edited meanwhile\n");
    f.configure(NOTES);
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_symlinked_root_is_read() {
    let f = Fixture::new(NOTES);
    f.write("real/a.md", "one\n");
    f.link("real", "notes");
    f.sync_and_read();
    f.write("real/a.md", "two\n");
    let c = one(f.sync_and_read());
    assert_eq!((c.entity.as_str(), c.change), ("a.md", Updated));
}
