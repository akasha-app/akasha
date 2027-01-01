//! The pages that are drawn in the browser. They are made from `web/`, which
//! `build.rs` looks for.

use super::{Reply, digest};
use axum::http::StatusCode;
use serde_json::Value;
use std::sync::LazyLock;

const INDEX: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/dist/index.html"));
const SCRIPT: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/dist/app.js"));
const STYLE: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/dist/app.css"));

/// What is filled in before the page is handed out.
const LANGUAGE: &str = r#"<html lang="en">"#;
const PAGE: &str = r#"<meta name="akasha-page" content="" />"#;
const PROOF: &str = r#"<meta name="akasha-proof" content="" />"#;
const TOLD: &str = r#"<meta name="akasha-told" content="" />"#;

/// The first part of each address that is drawn in the browser.
const OURS: [&str; 13] = [
    "", "wait", "now", "more", "tasks", "inbox", "journal", "sent", "ledger", "accounts", "rules",
    "ais", "settings",
];

pub fn draws(path: &str) -> bool {
    path.split('/')
        .nth(1)
        .is_some_and(|page| OURS.contains(&page))
}

/// Names what this program serves, so that a page that an older one served
/// knows that it is out of date.
pub static VERSION: LazyLock<String> = LazyLock::new(|| digest(&[INDEX, SCRIPT, STYLE].concat()));

/// What needs no login, since it holds nothing of the person's.
pub fn file(path: &str) -> Option<Reply> {
    let (kind, body) = match path {
        "/app.js" => ("text/javascript; charset=utf-8", SCRIPT),
        "/app.css" => ("text/css; charset=utf-8", STYLE),
        _ => return None,
    };
    Some(Reply::new(StatusCode::OK, kind, body))
}

/// The one document behind every address that is drawn in the browser. It
/// carries the proof by which what it sends is known to come from there, and
/// what only this answer tells, if anything.
pub fn index(language: Option<&str>, proof: &str, told: &Value) -> Reply {
    // The settings take nothing but the letters of a language tag. Without
    // one, the page goes by the browser.
    let language = match language {
        Some(tag) => format!(r#"<html lang="{tag}">"#),
        None => "<html>".into(),
    };
    let meta = |name: &str, content: &str| {
        let content = content.replace('&', "&amp;").replace('"', "&quot;");
        let content = content.replace('<', "&lt;").replace('>', "&gt;");
        format!(r#"<meta name="akasha-{name}" content="{content}" />"#)
    };
    let told = match told {
        Value::Null => String::new(),
        told => told.to_string(),
    };
    let index = INDEX
        .replacen(LANGUAGE, &language, 1)
        .replacen(PAGE, &meta("page", &VERSION), 1)
        .replacen(PROOF, &meta("proof", proof), 1)
        .replacen(TOLD, &meta("told", &told), 1);
    Reply::new(StatusCode::OK, "text/html; charset=utf-8", index)
}
