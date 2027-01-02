//! The pages that are drawn in the browser. They are made from `web/`, which
//! `build.rs` looks for.

use super::{Reply, digest};
use axum::http::StatusCode;
use serde_json::Value;
use std::sync::LazyLock;

#[cfg(not(feature = "new-pages"))]
macro_rules! held {
    ($file:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/dist/", $file))
    };
}
#[cfg(feature = "new-pages")]
macro_rules! held {
    ($file:literal) => {
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/dist-new/", $file))
    };
}

const HTML: &str = "text/html; charset=utf-8";
const SCRIPTS: &str = "text/javascript; charset=utf-8";
const STYLES: &str = "text/css; charset=utf-8";

const INDEX: &str = held!("index.html");

/// What a page is made of, by its address.
const FILES: &[(&str, &str, &str)] = &[
    ("/app.js", SCRIPTS, held!("app.js")),
    ("/app.css", STYLES, held!("app.css")),
    #[cfg(feature = "new-pages")]
    ("/frame/chat.css", STYLES, held!("frame/chat.css")),
    #[cfg(feature = "new-pages")]
    ("/frame/chat.js", SCRIPTS, held!("frame/chat.js")),
    #[cfg(feature = "new-pages")]
    ("/frame/arto.js", SCRIPTS, held!("frame/arto.js")),
    #[cfg(feature = "new-pages")]
    (
        "/frame/hljs-common.js",
        SCRIPTS,
        held!("frame/hljs-common.js"),
    ),
    #[cfg(feature = "new-pages")]
    ("/frame/math.js", SCRIPTS, held!("frame/math.js")),
    #[cfg(feature = "new-pages")]
    ("/frame/mermaid.js", SCRIPTS, held!("frame/mermaid.js")),
    #[cfg(feature = "new-pages")]
    ("/frame/reader.js", SCRIPTS, held!("frame/reader.js")),
    #[cfg(feature = "new-pages")]
    ("/frame/reader.css", STYLES, held!("frame/reader.css")),
];

/// The documents that stand in a page and show what others wrote, each with
/// what its scripts may do beside running.
const FRAMES: &[(&str, &str, &str)] = &[
    #[cfg(feature = "new-pages")]
    ("/frame/reader", "", held!("frame/reader.html")),
    // It turns Markdown into HTML by itself, with a program that it carries.
    #[cfg(feature = "new-pages")]
    (
        "/frame/chat",
        " 'wasm-unsafe-eval'",
        held!("frame/chat.html"),
    ),
];

/// What a page may hold beside what is its own.
pub const HOLDS: &str = if FRAMES.is_empty() {
    ""
} else {
    "; frame-src 'self'"
};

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
/// Those that only the new pages have.
const NEW: &[&str] = if cfg!(feature = "new-pages") {
    &["day", "report", "diary", "archive"]
} else {
    &[]
};

pub fn draws(path: &str) -> bool {
    path.split('/')
        .nth(1)
        .is_some_and(|page| OURS.iter().chain(NEW).any(|one| *one == page))
}

/// Names what this program serves, so that a page that an older one served
/// knows that it is out of date.
pub static VERSION: LazyLock<String> = LazyLock::new(|| {
    let files = FILES.iter().map(|(_, _, body)| *body);
    let frames = FRAMES.iter().map(|(.., body)| *body);
    digest(
        &[INDEX]
            .into_iter()
            .chain(files)
            .chain(frames)
            .collect::<String>(),
    )
});

/// What needs no login, since it holds nothing of the person's.
pub fn file(path: &str) -> Option<Reply> {
    let tag = Some(format!("\"{}\"", *VERSION));
    if let Some((_, may, body)) = FRAMES.iter().find(|(at, ..)| *at == path) {
        return Some(Reply {
            framed: Some(may),
            tag,
            ..Reply::new(StatusCode::OK, HTML, *body)
        });
    }
    let (_, kind, body) = FILES.iter().find(|(at, ..)| *at == path)?;
    Some(Reply {
        tag,
        ..Reply::new(StatusCode::OK, kind, *body)
    })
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
    Reply::new(StatusCode::OK, HTML, index)
}
