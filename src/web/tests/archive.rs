//! What the pages tell of the documents of Archive.

use super::*;
use std::os::unix::fs::PermissionsExt;

/// Writes an Archive that holds one document and one in the trash.
fn kept(site: &mut Site) -> std::path::PathBuf {
    let root = site.page.places.root();
    let (program, file) = (root.join("pretend"), root.join("kiln.md"));
    std::fs::write(&file, "# The kiln\n").unwrap();
    let script = r##"#!/bin/sh
ask=$(cat)
case "$1 $ask" in
  "read "*'"k/1"'*) printf '%s\n' '{"reference":"k/1","title":"The kiln","relative_path":"kiln.md","path":"FILE","replaced":"---\nkind: plan\n---\n# The old kiln\n","text":"---\nkind: plan\n---\n# The kiln\n\nIt is **warm**. <form action=\"https://example.com\"><button>Go</button></form>\n","classification":{"date":{"value":"2027-01-02","source":"writer"},"kind":{"value":"plan","source":"writer"},"topics":[{"value":"pottery"}],"tags":[]}}' ;;
  "read "*) printf '%s\n' '{"error":{"code":"trashed","message":"x"}}'; exit 1 ;;
  "related "*) printf '%s\n' '{"links":[{"reference":"2","title":"Glaze","relative_path":"glaze.md"}],"backlinks":[],"confirmed":[],"suggested":[],"unresolved":["Clay"],"shared":[{"reference":"3","title":"Cups","relative_path":"cups.md","topics":["pottery"],"tags":["spring"]}]}' ;;
  "similar "*) printf '%s\n' '{"error":{"code":"no_model","message":"x"}}'; exit 1 ;;
  "vocabulary "*) printf '%s\n' '{"topics":[{"name":"pottery"}],"tags":[]}' ;;
  "search "*'"broken"'*) printf '%s\n' '{"error":{"code":"the person wrote this","message":"x"}}'; exit 1 ;;
  "search "*) printf '%s\n' '{"results":[{"reference":"k/1","passages":[{"heading":["The kiln"],"excerpt":"It is warm."}],"reasons":[{"source":"text","match":"words"}]}],"sources":{"semantic":"unavailable"}}' ;;
esac
"##;
    let script = script.replace("FILE", &file.display().to_string());
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    site.page.archive = program;
    file
}

#[test]
fn a_document_is_told_with_what_it_is_connected_to() {
    let mut site = Site::new();
    kept(&mut site);
    let token = site.enter();
    let told = site.told(&token, "archive/k%2F1");
    assert_eq!(told["title"], "The kiln");
    assert_eq!(
        told["text"].as_str().unwrap().lines().next(),
        Some("# The kiln")
    );
    assert_eq!(
        (&told["front"], &told["before"]),
        (&json!("kind: plan"), &json!("# The old kiln\n"))
    );
    assert_eq!(
        (&told["date"], &told["kind"]),
        (&json!("2027-01-02"), &json!("plan"))
    );
    assert!(
        told["changed"]
            .as_str()
            .unwrap()
            .parse::<Timestamp>()
            .is_ok()
    );
    let glaze = json!({ "reference": "2", "title": "Glaze", "path": "glaze.md" });
    assert_eq!(told["links"], json!([glaze]));
    assert_eq!(told["unresolved"], json!(["Clay"]));
    assert_eq!(told["shared"][0]["by"], json!(["pottery", "spring"]));
    // What failed withholds nothing else.
    assert_eq!(told["similar"], json!([]));
    let html = told["html"].as_str().unwrap();
    assert!(html.contains("<strong>warm</strong>"), "{html}");
    assert!(
        !html.contains("<form") && !html.contains("<button"),
        "{html}"
    );
}

#[test]
fn documents_are_looked_for_and_a_gone_one_says_why() {
    let mut site = Site::new();
    kept(&mut site);
    let token = site.enter();
    let told = site.told(&token, "archive?q=warm+kiln&limit=5");
    assert_eq!(
        (&told["q"], &told["semantic"]),
        (&json!("warm kiln"), &json!("unavailable"))
    );
    let one = &told["documents"][0];
    assert_eq!(
        (&one["reference"], &one["match"]),
        (&json!("k/1"), &json!("words"))
    );
    assert_eq!(one["passages"][0]["excerpt"], "It is warm.");
    assert_eq!(
        (&told["topics"], &told["kinds"]),
        (&json!(["pottery"]), &json!(["plan"]))
    );
    assert_eq!(site.told(&token, "archive/9"), json!({ "gone": "trashed" }));
    let refused = site.get(&token, "/api/archive?from=spring");
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
}

#[test]
fn what_archive_says_wrong_is_not_passed_on() {
    let mut site = Site::new();
    kept(&mut site);
    let token = site.enter();
    let failed = site.get(&token, "/api/archive?q=broken");
    assert_eq!(failed.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!failed.body.contains("the person"), "{}", failed.body);
}

#[test]
fn where_there_is_no_archive_it_is_said() {
    let site = Site::new();
    let token = site.enter();
    assert_eq!(site.told(&token, "archive"), json!({ "none": true }));
    let (_, host) = HERE.split_once("://").unwrap();
    let request = http::Request::builder()
        .uri("/api/archive")
        .header(header::HOST, host);
    let (parts, ()) = request.body(()).unwrap().into_parts();
    assert_ne!(
        site.page.answer(&parts, b"").status,
        StatusCode::OK,
        "without a login"
    );
}
