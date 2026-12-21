//! The archive, read through Archive: its refresh reports what was changed
//! without its commands. What an agent saved or revised through Archive is no
//! news, and the pages Archive generates for browsing are no documents.

use super::UNREADABLE;
use super::change::{ChangeKind, truncate};
use super::exclusion::Places;
use super::sync::{Content, Earlier, Run};
use crate::components::answer;
use crate::error::{Error, Result};
use crate::senses::config::Exclude;
use crate::senses::{RawText, json, paths};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// A refresh reads the whole archive, which can take a while.
const PATIENCE: Duration = Duration::from_secs(300);

/// What a refresh reports, and how each counts here. A move alone says
/// nothing new.
const REPORTED: [(&str, ChangeKind); 3] = [
    ("added", ChangeKind::Created),
    ("changed", ChangeKind::Updated),
    ("removed", ChangeKind::Deleted),
];

impl Run<'_> {
    pub fn archive(&mut self) -> Result<()> {
        let program = &self.engine.archive;
        let refreshed = ask(program, "refresh", "{}")?;
        let [refreshed] = <[Value; 1]>::try_from(refreshed).map_err(|_| failed("refresh"))?;
        if refreshed.get("error").is_some() {
            return Err(failed("refresh"));
        }
        if !list(&refreshed, "unreadable").is_empty() {
            self.note(UNREADABLE);
        }
        // What was there before the source was added has been taken in.
        if self.quiet {
            return Ok(());
        }
        let places = Places::new(&within(
            &self.engine.config.limits.exclude,
            self.source.root(),
        ));
        let mut reported = Vec::new();
        for (name, change) in REPORTED {
            for entry in list(&refreshed, name) {
                let Some(path) = entry["relative_path"].as_str() else {
                    continue;
                };
                if !places.cover_resolved(&paths::join(self.source.root(), path)) {
                    reported.push((change, path.to_owned(), entry["reference"].clone()));
                }
            }
        }
        let reads: Vec<String> = reported
            .iter()
            .filter(|(change, ..)| *change != ChangeKind::Deleted)
            .map(|(_, _, reference)| json!({ "reference": reference }).to_string())
            .collect();
        let mut texts = match reads.is_empty() {
            true => Vec::new(),
            false => ask(program, "read", &reads.join("\n"))?,
        }
        .into_iter();
        for (change, path, _) in reported {
            let entity = RawText(path.into_bytes());
            let text = match change {
                ChangeKind::Deleted => None,
                _ => match texts
                    .next()
                    .and_then(|read| read["text"].as_str().map(String::from))
                {
                    Some(text) => Some(text),
                    None => {
                        self.note(UNREADABLE);
                        continue;
                    }
                },
            };
            self.document(change, &entity, text)?;
        }
        Ok(())
    }

    fn document(
        &mut self,
        change: ChangeKind,
        entity: &RawText,
        text: Option<String>,
    ) -> Result<()> {
        let exclude = &self.engine.config.limits.exclude;
        if text
            .as_deref()
            .is_some_and(|text| exclude.covers_text(text))
        {
            return self.withdraw(entity);
        }
        let limit = self.engine.config.limits.max_text_bytes;
        let mut content = Content::default();
        if let Some(text) = text {
            let (shown, truncated) = truncate(text.as_bytes(), limit);
            content.text = Some(json::lossy(shown).into_owned());
            content.truncated = truncated;
        }
        self.put(change, entity, content, |earlier, change| {
            match (earlier.change, change.change) {
                (ChangeKind::Created | ChangeKind::Updated, ChangeKind::Updated) => {
                    change.change = earlier.change;
                    Earlier::Replaced
                }
                (ChangeKind::Created, ChangeKind::Deleted) => Earlier::Undone,
                (ChangeKind::Updated, ChangeKind::Deleted) => Earlier::Replaced,
                _ => Earlier::Stays,
            }
        })
    }
}

/// The exclusions of places inside the archive. One around it, such as the
/// folder of Akasha, which Archive keeps it in by default, would leave out
/// all of it.
fn within(exclude: &Exclude, root: &Path) -> Exclude {
    let inside = |path: &String| !paths::is_within(root, Path::new(path));
    let paths = exclude.paths.as_ref();
    Exclude {
        paths: paths.map(|paths| paths.iter().filter(|path| inside(path)).cloned().collect()),
        ..exclude.clone()
    }
}

fn list<'a>(answer: &'a Value, name: &str) -> &'a [Value] {
    answer[name].as_array().map_or(&[], Vec::as_slice)
}

fn failed(operation: &str) -> Error {
    Error::Component {
        command: format!("akasha-archive {operation}"),
        code: "failed".into(),
    }
}

/// Each answer of Archive, in the order of the requests.
fn ask(program: &Path, operation: &str, requests: &str) -> Result<Vec<Value>> {
    let child = Command::new(program)
        .arg(operation)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed(operation))?;
    // A request that failed has its answer among the others.
    let (_, out) = answer(child, requests, PATIENCE).ok_or_else(|| failed(operation))?;
    let lines = out
        .split(|&b| b == b'\n')
        .filter(|line| !line.trim_ascii().is_empty());
    let answers: Option<Vec<Value>> = lines
        .map(|line| serde_json::from_slice(line).ok())
        .collect();
    answers.ok_or_else(|| failed(operation))
}
