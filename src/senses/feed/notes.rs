use super::change::{Change, ChangeKind, digest, truncate};
use super::exclusion::Places;
use super::sync::{Content, Earlier, Run, is_below_pending_dir, pending_dir};
use super::walk::{Found, walk};
use super::{MAX_SOURCE_BYTES, TOO_LARGE, UNREADABLE};
use crate::error::{Error, Result};
use crate::senses::RawText;
use crate::senses::{json, paths, textdiff};
use crate::triage::shows_all;
use rusqlite::params;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// A note the quiet first run could not read has no hash, so the content it
/// held before the source was added is not reported once it can be read.
const PENDING: &str = "";

struct Snapshot {
    hash: String,
    /// `None` when the content was excluded and therefore never kept.
    body: Option<RawText>,
}

impl Run<'_> {
    pub fn notes(&mut self) -> Result<()> {
        let (source, engine) = (self.source, self.engine);
        if !fs::metadata(source.root())?.is_dir() {
            return Err(Error::Io(ErrorKind::NotADirectory));
        }
        let mut known: BTreeMap<_, _> = engine
            .inbox
            .rows(
                "SELECT entity,hash,body FROM snapshots WHERE source=?",
                [&source.id],
                |row| {
                    let (hash, body) = (row.get(1)?, row.get(2)?);
                    Ok((row.get(0)?, Snapshot { hash, body }))
                },
            )?
            .into_iter()
            .collect();
        let places = Places::new(&engine.config.limits.exclude);
        let skip = |resolved: &Path, path: &Path| places.cover(resolved) || places.cover(path);
        let mut seen = HashSet::new();
        let mut complete = true;
        walk(source.root(), &skip, &mut |found| {
            let (path, rel) = match found {
                Found::Unlisted(rel) => {
                    self.note(UNREADABLE);
                    complete = false;
                    let dir = pending_dir(rel);
                    return self.pending(&dir, known.contains_key(&dir));
                }
                Found::File(_, rel) if !paths::bytes(rel).ends_with(b".md") => return Ok(()),
                Found::File(path, rel) => (path, rel),
            };
            let entity = RawText(paths::bytes(rel).to_vec());
            seen.insert(entity.clone());
            if fs::symlink_metadata(path).is_ok_and(|m| m.len() > MAX_SOURCE_BYTES as u64) {
                self.note(TOO_LARGE);
                return self.pending(&entity, known.contains_key(&entity));
            }
            let Ok(text) = fs::read(path) else {
                self.note(UNREADABLE);
                complete = false;
                return self.pending(&entity, known.contains_key(&entity));
            };
            let previous = known.remove(&entity).or_else(|| {
                is_below_pending_dir(&known, &entity).then(|| Snapshot {
                    hash: PENDING.into(),
                    body: None,
                })
            });
            self.note_file(&entity, text, previous)
        })?;
        // A partial walk cannot tell a missing note from an unreadable one.
        if !complete {
            return Ok(());
        }
        for (entity, previous) in known {
            if seen.contains(&entity) {
                continue;
            }
            let path = paths::join(source.root(), paths::from_bytes(entity.0.clone()));
            if !self.quiet && previous.body.is_some() && !places.cover_resolved(&path) {
                self.put(
                    ChangeKind::Deleted,
                    &entity,
                    Content::default(),
                    |earlier, _| match earlier.change {
                        ChangeKind::Created => Earlier::Undone,
                        ChangeKind::Updated => Earlier::Replaced,
                        _ => Earlier::Stays,
                    },
                )?;
            }
            engine.inbox.execute(
                "DELETE FROM snapshots WHERE source=? AND entity=?",
                params![source.id, entity],
            )?;
        }
        Ok(())
    }

    fn note_file(
        &mut self,
        entity: &RawText,
        text: Vec<u8>,
        previous: Option<Snapshot>,
    ) -> Result<()> {
        let exclude = &self.engine.config.limits.exclude;
        let covers = |text: &[u8]| exclude.covers_text(&json::lossy(text));
        let hash = digest(&text);
        let excluded = covers(&text);
        let previous = previous.map(|previous| Snapshot {
            body: previous.body.filter(|body| !covers(&body.0)),
            ..previous
        });
        if excluded {
            self.withdraw(entity)?;
        }
        let text = RawText(text);
        let body = (!excluded).then_some(&text);
        if let Some(previous) = &previous
            && previous.hash == hash
        {
            if excluded || previous.body.is_none() {
                self.keep(entity, &hash, body)?;
            }
            return Ok(());
        }
        self.keep(entity, &hash, body)?;
        let started_pending = previous.as_ref().is_some_and(|p| p.hash == PENDING);
        if self.quiet || excluded || started_pending {
            return Ok(());
        }
        let limit = self.engine.config.limits.max_text_bytes;
        let change = match previous {
            None => ChangeKind::Created,
            Some(_) => ChangeKind::Updated,
        };
        let content = match previous.and_then(|previous| previous.body) {
            Some(before) => {
                let diff = textdiff::unified(&before.0, &text.0);
                let (shown, truncated) = truncate(&diff, limit);
                if shown.is_empty() {
                    return Ok(());
                }
                Content {
                    diff: json::lossy(shown).into_owned(),
                    truncated,
                    ..Content::default()
                }
            }
            None => whole(&text, limit),
        };
        self.put(change, entity, content, |earlier, change| {
            join(earlier, change, &text, limit)
        })
    }

    /// Removes recorded changes of a note that now matches an exclusion; even
    /// lines that do not contain the excluded text belong to that note.
    pub(super) fn withdraw(&self, entity: &RawText) -> Result<()> {
        self.engine.inbox.execute(
            "DELETE FROM items WHERE source=? AND json_extract(body,'$.entity')=?",
            params![self.source.id, json::lossy(&entity.0)],
        )?;
        Ok(())
    }

    fn pending(&self, entity: &RawText, known: bool) -> Result<()> {
        if !self.quiet || known {
            return Ok(());
        }
        self.keep(entity, PENDING, None)
    }

    fn keep(&self, entity: &RawText, hash: &str, body: Option<&RawText>) -> Result<()> {
        self.engine.inbox.execute(
            "INSERT INTO snapshots(source,entity,hash,body) VALUES(?,?,?,?) ON CONFLICT(source,entity) DO UPDATE SET hash=excluded.hash,body=excluded.body",
            params![self.source.id, entity, hash, body],
        )?;
        Ok(())
    }
}

fn whole(text: &RawText, limit: i64) -> Content {
    let (shown, truncated) = truncate(&text.0, limit);
    Content {
        text: Some(json::lossy(shown).into_owned()),
        truncated,
        ..Content::default()
    }
}

/// Has an edit of the note, which now holds `text`, also say what `earlier`
/// said. Two diffs are put one after the other, as the text between them is
/// not kept. What Triage would not be shown to its end stays apart, since the
/// latest edit is often there.
fn join(earlier: &Change, change: &mut Change, text: &RawText, limit: i64) -> Earlier {
    if change.change != ChangeKind::Updated {
        return Earlier::Stays;
    }
    let fits = |text: &str| {
        i64::try_from(text.len()).is_ok_and(|len| len <= limit) && shows_all(&earlier.entity, text)
    };
    if earlier.text.is_some() {
        if !fits(&json::lossy(&text.0)) {
            return Earlier::Stays;
        }
        let whole = whole(text, limit);
        change.change = earlier.change;
        change.text = whole.text;
        change.diff = String::new();
        change.truncated = whole.truncated;
        return Earlier::Replaced;
    }
    let diff = format!("{}{}", earlier.diff, change.diff);
    if earlier.change != ChangeKind::Updated || !fits(&diff) {
        return Earlier::Stays;
    }
    change.diff = diff;
    Earlier::Replaced
}
