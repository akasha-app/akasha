use super::fixture::{ARCHIVE, Fixture, one};
use akasha::senses::ChangeKind::{Created, Deleted, Updated};
use serde_json::json;

pub fn entry(path: &str, reference: &str) -> serde_json::Value {
    json!({ "relative_path": path, "reference": reference })
}

/// A refresh that reports nothing but the entries named.
pub fn report(name: &str, entries: &[serde_json::Value]) -> serde_json::Value {
    let mut report = json!({
        "changed": [], "moved": [], "added": [], "removed": [],
        "unreadable": [], "ambiguous": [], "last_scan": null, "browse": null,
    });
    report[name] = entries.into();
    report
}

#[test]
fn what_was_in_the_archive_before_is_taken_in_without_being_reported() {
    let f = Fixture::new(ARCHIVE);
    f.archive_reports(report("added", &[entry("frost.md", "01a")]));
    f.archive_holds("01a", "First frost.\n");

    assert_eq!(f.sync_and_read(), []);
    assert_eq!(f.archive_asked(), ["refresh"]);
}

#[test]
fn what_the_refresh_reports_as_added_changed_or_removed_becomes_an_item() {
    let f = Fixture::new(ARCHIVE);
    f.sync_and_read();
    let mut refreshed = report("added", &[entry("winter/frost.md", "01a")]);
    refreshed["changed"] = json!([entry("plan.md", "01b")]);
    refreshed["removed"] = json!([entry("old.md", "01c")]);
    refreshed["moved"] = json!([entry("kept/moved.md", "01d")]);
    f.archive_reports(refreshed);
    f.archive_holds("01a", "First frost.\n");
    f.archive_holds("01b", "Proofs on Thursday.\n");

    let changes = f.sync_and_read();

    let seen: Vec<_> = changes
        .iter()
        .map(|c| (c.change, c.entity.as_str(), c.text.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            (Created, "winter/frost.md", Some("First frost.\n")),
            (Updated, "plan.md", Some("Proofs on Thursday.\n")),
            (Deleted, "old.md", None),
        ]
    );
    assert!(changes.iter().all(|c| c.source == "archive"));
    assert_eq!(f.archive_asked(), ["refresh", "refresh", "read"]);
}

#[test]
fn a_document_the_refresh_does_not_report_is_no_news() {
    let f = Fixture::new(ARCHIVE);
    f.sync_and_read();
    // Saved through Archive, so that its refresh has nothing to say of it.
    f.write("archive/saved.md", "Saved by the secretary.\n");
    f.archive_holds("01e", "Saved by the secretary.\n");

    assert_eq!(f.sync_and_read(), []);
    assert_eq!(f.archive_asked(), ["refresh", "refresh"]);
}

#[test]
fn edits_before_anybody_looked_are_one_item_with_the_latest_text() {
    let f = Fixture::new(ARCHIVE);
    f.sync_and_read();
    f.archive_reports(report("added", &[entry("frost.md", "01a")]));
    f.archive_holds("01a", "First frost.\n");
    f.sync();
    f.archive_reports(report("changed", &[entry("frost.md", "01a")]));
    f.archive_holds("01a", "First frost, at dawn.\n");
    f.sync();

    let c = one(f.unread());
    assert_eq!(c.change, Created);
    assert_eq!(c.text.as_deref(), Some("First frost, at dawn.\n"));

    f.archive_reports(report("removed", &[entry("frost.md", "01a")]));
    f.sync();
    assert_eq!(f.unread(), []);
}

#[test]
fn exclusions_inside_the_archive_apply_and_one_around_it_does_not() {
    let f = Fixture::new(&format!(
        "senses.exclude.paths = [\"DIR\", \"DIR/archive/private\"]\nsenses.exclude.text = [\"CLIENT-PRIVATE\"]\n{ARCHIVE}"
    ));
    f.sync_and_read();
    f.archive_reports(report(
        "added",
        &[
            entry("private/fees.md", "01f"),
            entry("client.md", "01g"),
            entry("frost.md", "01a"),
        ],
    ));
    f.archive_holds("01f", "Fee table.\n");
    f.archive_holds("01g", "CLIENT-PRIVATE terms.\n");
    f.archive_holds("01a", "First frost.\n");

    let c = one(f.sync_and_read());
    assert_eq!(c.entity, "frost.md");
}

#[test]
fn an_archive_that_cannot_be_asked_is_unreadable_and_reports_nothing() {
    let f = Fixture::new(ARCHIVE);
    f.sync_and_read();
    std::fs::remove_file(f.path("akasha-archive")).unwrap();

    let results = f.sync();

    assert_eq!(results[0].error.as_deref(), Some("unreadable"));
    assert_eq!(f.unread(), []);
}
