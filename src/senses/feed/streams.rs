use super::change::{ChangeKind, digest, truncate};
use super::exclusion::covers_entry;
use super::sync::{Content, Run, is_below_pending_dir, pending_dir};
use super::walk::{Found, walk};
use super::{MAX_SOURCE_BYTES, TOO_LARGE, UNREADABLE};
use crate::error::{Error, Result};
use crate::senses::RawText;
use crate::senses::sessions::{Calls, Entry, decode};
use crate::senses::{json, paths};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, ErrorKind, Seek, SeekFrom};
use std::path::Path;

const MAX_CHUNK_ENTRIES: usize = 50;

/// Bounds the remembered tool names; a result that refers to an older call is
/// reported without its tool name.
const MAX_CALLS: usize = 4096;

/// The offset of a session or directory the quiet first run could not read, so
/// its earlier entries are not reported once it can be read.
const PENDING: i64 = -1;

#[derive(Clone)]
struct Stream {
    offset: i64,
    /// The digest of the first line, or empty before there was one.
    head: String,
    state: State,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct State {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    location: String,
    #[serde(default, skip_serializing_if = "Calls::is_empty")]
    calls: Calls,
}

enum Line {
    Complete(Vec<u8>),
    TooLarge,
}

impl Run<'_> {
    pub fn sessions(&mut self) -> Result<()> {
        let (source, inbox) = (self.source, &self.engine.inbox);
        if !fs::metadata(source.root())?.is_dir() {
            return Err(Error::Io(ErrorKind::NotADirectory));
        }
        let known: BTreeMap<_, _> = inbox
            .rows(
                "SELECT entity,offset,head,state FROM streams WHERE source=?",
                [&source.id],
                |row| {
                    let state: String = row.get(3)?;
                    let stream = Stream {
                        offset: row.get(1)?,
                        head: row.get(2)?,
                        state: serde_json::from_str(&state).unwrap_or_default(),
                    };
                    Ok((row.get(0)?, stream))
                },
            )?
            .into_iter()
            .collect();
        let mut seen = HashSet::new();
        let mut complete = true;
        walk(source.root(), &|_, _| false, &mut |found| match found {
            Found::Unlisted(rel) => {
                self.note(UNREADABLE);
                complete = false;
                let dir = pending_dir(rel);
                self.pending_stream(&dir, known.contains_key(&dir))
            }
            Found::File(path, rel) if paths::bytes(rel).ends_with(b".jsonl") => {
                let entity = RawText(paths::bytes(rel).to_vec());
                if (self.engine.of_crew)(&rel.to_string_lossy()) {
                    return Ok(());
                }
                seen.insert(entity.clone());
                let previous = known.get(&entity).cloned();
                let pending = match &previous {
                    Some(previous) => previous.offset < 0,
                    None => is_below_pending_dir(&known, &entity),
                };
                self.session(path, &entity, previous, pending)
            }
            Found::File(..) => Ok(()),
        })?;
        // A partial walk cannot tell a removed session from an unreadable one.
        if !complete {
            return Ok(());
        }
        for entity in known.keys().filter(|entity| !seen.contains(entity)) {
            inbox.execute(
                "DELETE FROM streams WHERE source=? AND entity=?",
                params![source.id, entity],
            )?;
        }
        Ok(())
    }

    fn session(
        &mut self,
        path: &Path,
        entity: &RawText,
        previous: Option<Stream>,
        pending: bool,
    ) -> Result<()> {
        let Ok(file) = File::open(path) else {
            self.note(UNREADABLE);
            return self.pending_stream(entity, previous.is_some());
        };
        let size = file.metadata().map_or(0, |m| m.len() as i64);
        let mut reader = BufReader::with_capacity(64 << 10, file);
        let head = match read_line(&mut reader) {
            Some((Line::Complete(line), _)) => digest(&line),
            Some((Line::TooLarge, _)) => digest(b""),
            None => String::new(),
        };
        let mut quiet = self.quiet || pending;
        let mut stream = Stream {
            offset: 0,
            head,
            state: State::default(),
        };
        if let Some(previous) = previous.filter(|_| !pending) {
            let same_start = previous.head.is_empty() || previous.head == stream.head;
            if same_start && previous.offset <= size {
                stream.offset = previous.offset;
                stream.state = previous.state;
            } else {
                // The file was rewritten rather than appended to; its old
                // entries were already reported, so take the new content as
                // the baseline.
                quiet = true;
            }
        }
        if reader.seek(SeekFrom::Start(stream.offset as u64)).is_err() {
            self.note(UNREADABLE);
            return Ok(());
        }

        let max_text = self.engine.config.limits.max_text_bytes;
        let mut entries = Vec::new();
        let mut chunk_size = 0;
        while let Some((line, length)) = read_line(&mut reader) {
            stream.offset += length as i64;
            if let Line::Complete(line) = line {
                let decoded = decode(self.source.kind, &line, &mut stream.state.calls);
                if !decoded.location.is_empty() && decoded.location != stream.state.location {
                    // One change carries one location, so entries recorded
                    // elsewhere stay separately excludable.
                    self.append(entity, &stream.state.location, &mut entries)?;
                    chunk_size = 0;
                    stream.state.location = decoded.location;
                }
                if !quiet {
                    for entry in decoded.entries {
                        if let Some(entry) = self.keep_entry(entry, &stream.state.location) {
                            chunk_size += entry.text.len() as i64;
                            entries.push(entry);
                        }
                    }
                }
            } else {
                self.note(TOO_LARGE);
            }
            if entries.len() >= MAX_CHUNK_ENTRIES || chunk_size >= max_text.saturating_mul(4) {
                self.append(entity, &stream.state.location, &mut entries)?;
                chunk_size = 0;
            }
        }
        self.append(entity, &stream.state.location, &mut entries)?;
        if stream.state.calls.len() > MAX_CALLS {
            stream.state.calls.clear();
        }
        self.engine.inbox.execute(
            "INSERT INTO streams(source,entity,offset,head,state) VALUES(?,?,?,?,?) ON CONFLICT(source,entity) DO UPDATE SET offset=excluded.offset,head=excluded.head,state=excluded.state",
            params![
                self.source.id,
                entity,
                stream.offset,
                stream.head,
                json::to_string(&stream.state)?,
            ],
        )?;
        Ok(())
    }

    fn append(&mut self, entity: &RawText, location: &str, entries: &mut Vec<Entry>) -> Result<()> {
        if entries.is_empty() {
            return Ok(());
        }
        let content = Content {
            location: location.to_owned(),
            entries: std::mem::take(entries),
            ..Content::default()
        };
        self.record(ChangeKind::Appended, entity, content)
    }

    fn keep_entry(&mut self, mut entry: Entry, location: &str) -> Option<Entry> {
        if !self.source.entries.contains(&entry.kind)
            || (!location.is_empty() && self.excludes_place(location))
            || covers_entry(&self.engine.config.limits.exclude, &entry)
        {
            return None;
        }
        let (shown, truncated) = truncate(
            entry.text.as_bytes(),
            self.engine.config.limits.max_text_bytes,
        );
        let length = shown.len();
        entry.text.truncate(length);
        entry.truncated = truncated;
        Some(entry)
    }

    fn pending_stream(&self, entity: &RawText, known: bool) -> Result<()> {
        if !self.quiet || known {
            return Ok(());
        }
        self.engine.inbox.execute(
            "INSERT INTO streams(source,entity,offset,head,state) VALUES(?,?,?,'','{}')",
            params![self.source.id, entity, PENDING],
        )?;
        Ok(())
    }
}

/// Returns one complete line and the bytes it occupies. An unfinished last
/// line is left for the next run, because the writer may still be appending to
/// it.
fn read_line(reader: &mut impl BufRead) -> Option<(Line, usize)> {
    let mut line = Vec::new();
    let mut length = 0;
    loop {
        let buffer = reader.fill_buf().ok().filter(|buffer| !buffer.is_empty())?;
        let end = buffer.iter().position(|&b| b == b'\n').map(|at| at + 1);
        let chunk = &buffer[..end.unwrap_or(buffer.len())];
        length += chunk.len();
        if length <= MAX_SOURCE_BYTES {
            line.extend_from_slice(chunk);
        } else {
            line = Vec::new();
        }
        let consumed = chunk.len();
        reader.consume(consumed);
        if end.is_some() {
            let line = if length <= MAX_SOURCE_BYTES {
                Line::Complete(line)
            } else {
                Line::TooLarge
            };
            return Some((line, length));
        }
    }
}
