use super::change::{Change, ChangeKind, new_id};
use super::exclusion::{Places, rules};
use super::recheck::covers_arrival;
use super::{Engine, UNREADABLE};
use crate::changed::Changed;
use crate::error::{Error, Result};
use crate::inbox::{New, is_to_secretary};
use crate::senses::RawText;
use crate::senses::config::{GATE, Kind, Source};
use crate::senses::sessions::Entry;
use crate::senses::{json, paths, time};
use rusqlite::params;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceResult {
    pub source: String,
    pub changes: usize,
    pub error: Option<String>,
}

/// One source being read inside a transaction.
pub(super) struct Run<'a> {
    pub engine: &'a Engine,
    pub source: &'a Source,
    /// The first run records what exists without reporting it.
    pub quiet: bool,
    pub places: Places,
    excluded: HashMap<String, bool>,
    rules: String,
    real: PathBuf,
    observed: i64,
    /// When the source was read before.
    since: i64,
    count: usize,
    problem: Option<&'static str>,
}

/// What becomes of an item that waits when its entity changed again.
pub(super) enum Earlier {
    Stays,
    Replaced,
    /// Both cancel each other out.
    Undone,
}

/// What a change says beyond what every change has.
#[derive(Default)]
pub(super) struct Content {
    pub location: String,
    pub entries: Vec<Entry>,
    pub text: Option<String>,
    pub diff: String,
    pub truncated: bool,
}

impl Engine {
    pub fn sync(&self) -> Result<Vec<SourceResult>> {
        let sources: Vec<_> = self.config.sources.iter().collect();
        self.sync_these(&sources)
    }

    /// Only one program reads the sources at a time, which the lock of the
    /// resident program sees to.
    pub fn sync_these(&self, sources: &[&Source]) -> Result<Vec<SourceResult>> {
        self.forget_removed_sources()?;
        self.recheck()?;
        sources
            .iter()
            .map(|source| self.sync_source(source))
            .collect()
    }

    /// Whether the person wants what arrived kept nowhere. What they say to the
    /// secretary itself is always kept.
    pub fn excludes(&self, arrival: &Value) -> bool {
        !is_to_secretary(arrival) && covers_arrival(&self.config.limits.exclude, arrival)
    }

    /// Puts what Gate received into the Inbox. What is excluded goes nowhere,
    /// except for the person's words to the secretary.
    pub fn receive(&self, arrival: &Value) -> Result<bool> {
        let text = |name: &str| arrival.get(name).and_then(Value::as_str);
        let is = |name: &str| arrival.get(name) == Some(&Value::Bool(true));
        let Some(id) = text("id") else {
            return Err(Error::Malformed("an arrival has no identity".into()));
        };
        if self.excludes(arrival) {
            return Ok(false);
        }
        let exclude = &self.config.limits.exclude;
        let observed = (self.now)();
        let entity = [text("account"), text("channel"), text("ts")];
        let entity: Vec<&str> = entity.into_iter().flatten().collect();
        let entity = match entity.as_slice() {
            [_, _, _] => entity.join("/"),
            _ => Changed::of(arrival)
                .and_then(Changed::entity)
                .unwrap_or_else(|| id.to_owned()),
        };
        let change = Change {
            id: format!("{GATE}-{id}"),
            source: GATE.into(),
            kind: Kind::Gate,
            entity,
            change: ChangeKind::Arrived,
            observed_at: time::rfc3339(observed),
            location: String::new(),
            entries: Vec::new(),
            text: None,
            diff: String::new(),
            arrival: Some(arrival.clone()),
            truncated: false,
        };
        self.inbox.store(&New {
            change: &change,
            observed,
            root: "",
            real: RawText(Vec::new()),
            rules: &rules(exclude)?,
            // What came of an action names the matter it was about instead.
            conversation: text("conversation").or_else(|| {
                let subject = text("subject")?;
                subject.strip_prefix("conversation:")
            }),
            person: is("person"),
            urgent: false,
            during: None,
        })
    }

    /// An error aborts the run of a source: nothing it found is recorded and
    /// its previous state stays the baseline. Only a failure of the store ends
    /// the whole run, because no other source could be recorded either.
    fn sync_source(&self, source: &Source) -> Result<SourceResult> {
        let observed = (self.now)();
        let result = self.inbox.transaction(|| {
            let mut run = Run {
                engine: self,
                source,
                quiet: self.start_over_if_changed(source)? && !source.backfill,
                places: Places::new(&self.config.limits.exclude),
                excluded: HashMap::new(),
                rules: rules(&self.config.limits.exclude)?,
                real: paths::resolve_existing(source.root()),
                observed,
                since: self.last_run(&source.id)?,
                count: 0,
                problem: None,
            };
            match source.kind {
                Kind::Claude | Kind::Codex => run.sessions()?,
                Kind::Markdown => run.notes()?,
                Kind::Archive => run.archive()?,
                Kind::Gate => {}
            }
            Ok((run.count, run.problem))
        });
        let (changes, problem) = match result {
            Err(error @ Error::Storage(_)) => return Err(error),
            Err(_) => (0, Some(UNREADABLE)),
            Ok(found) => found,
        };
        Ok(self.finish(source, changes, problem))
    }

    fn finish(
        &self,
        source: &Source,
        changes: usize,
        problem: Option<&'static str>,
    ) -> SourceResult {
        self.record_run(&source.id, problem.unwrap_or_default());
        SourceResult {
            source: source.id.clone(),
            changes,
            error: problem.map(str::to_owned),
        }
    }

    fn start_over_if_changed(&self, source: &Source) -> Result<bool> {
        let scope = source.scope()?;
        let known = self.inbox.rows(
            "SELECT scope FROM sources WHERE id=?",
            [&source.id],
            |row| row.get::<_, String>(0),
        )?;
        if known.first() == Some(&scope) {
            return Ok(false);
        }
        self.forget_state(&source.id)?;
        self.inbox.execute(
            "INSERT INTO sources(id,scope) VALUES(?,?) ON CONFLICT(id) DO UPDATE SET scope=excluded.scope",
            [&source.id, &scope],
        )?;
        Ok(true)
    }

    fn record_run(&self, source: &str, problem: &str) {
        // An empty scope never matches, so a source whose first run failed
        // still starts quietly once it can be read. A failure here loses only
        // what `status` shows; what the run recorded stays valid.
        let _ = self.inbox.execute(
            "INSERT INTO sources(id,scope,last_run,last_error) VALUES(?,'',?,?) ON CONFLICT(id) DO UPDATE SET last_run=excluded.last_run,last_error=excluded.last_error",
            params![source, (self.now)(), problem],
        );
    }

    fn last_run(&self, source: &str) -> Result<i64> {
        let sql = "SELECT last_run FROM sources WHERE id=?";
        let known = self.inbox.rows(sql, [source], |row| row.get(0))?;
        Ok(known.first().copied().unwrap_or_default())
    }

    fn forget_removed_sources(&self) -> Result<()> {
        let known = self
            .inbox
            .rows("SELECT id FROM sources", [], |row| row.get::<_, String>(0))?;
        for id in known {
            if self.config.sources.iter().any(|source| source.id == id) {
                continue;
            }
            self.forget_state(&id)?;
            self.inbox
                .execute("DELETE FROM sources WHERE id=?", [&id])?;
        }
        Ok(())
    }

    fn forget_state(&self, source: &str) -> Result<()> {
        self.inbox
            .execute("DELETE FROM streams WHERE source=?", [source])?;
        self.inbox
            .execute("DELETE FROM snapshots WHERE source=?", [source])?;
        Ok(())
    }
}

impl Run<'_> {
    /// Keeps the first problem met.
    pub fn note(&mut self, problem: &'static str) {
        self.problem.get_or_insert(problem);
    }

    pub fn record(&mut self, change: ChangeKind, entity: &RawText, content: Content) -> Result<()> {
        self.put(change, entity, content, |_, _| Earlier::Stays)
    }

    /// Records a change. `join` is shown what is recorded of the same entity
    /// and waits untouched, and may change the new one to say both.
    pub fn put(
        &mut self,
        change: ChangeKind,
        entity: &RawText,
        content: Content,
        join: impl FnOnce(&Change, &mut Change) -> Earlier,
    ) -> Result<()> {
        let mut change = Change {
            id: new_id()?,
            source: self.source.id.clone(),
            kind: self.source.kind,
            entity: json::lossy(&entity.0).into_owned(),
            change,
            observed_at: time::rfc3339(self.observed),
            location: content.location,
            entries: content.entries,
            text: content.text,
            diff: content.diff,
            arrival: None,
            truncated: content.truncated,
        };
        let during = {
            let path = paths::join(&self.real, &change.entity);
            (self.engine.during)(&path, self.since)
        };
        let inbox = &self.engine.inbox;
        let (root, real) = (
            &self.source.root,
            RawText(paths::bytes(&self.real).to_vec()),
        );
        // A name that is no text is kept with this mark, and then two files
        // can look the same.
        let named = !change.entity.contains(char::REPLACEMENT_CHARACTER);
        let joins = matches!(self.source.kind, Kind::Markdown | Kind::Archive);
        let earlier = match named && joins {
            true => inbox.untouched(&change, root, &real, during)?,
            false => None,
        };
        let joined = earlier.map(|earlier| (join(&earlier.change, &mut change), earlier));
        let new = New {
            change: &change,
            observed: self.observed,
            root,
            real,
            rules: &self.rules,
            conversation: None,
            person: false,
            urgent: self.source.urgent,
            during,
        };
        match joined {
            Some((Earlier::Replaced, earlier)) => inbox.replace(&earlier, &new)?,
            Some((Earlier::Undone, earlier)) => return inbox.remove(earlier.n),
            Some((Earlier::Stays, _)) | None => {
                inbox.store(&new)?;
            }
        }
        self.count += 1;
        Ok(())
    }

    pub fn excludes_place(&mut self, location: &str) -> bool {
        if let Some(&excluded) = self.excluded.get(location) {
            return excluded;
        }
        let excluded = self.places.cover_resolved(Path::new(location));
        self.excluded.insert(location.to_owned(), excluded);
        excluded
    }
}

/// The entity that marks a directory the quiet first run could not list.
/// Entities are files, so the trailing separator cannot collide.
pub(super) fn pending_dir(rel: &Path) -> RawText {
    RawText([paths::bytes(rel), b"/"].concat())
}

/// Whether an entity lies below such a directory, so content it held before
/// the source was added is not reported once it can be read.
pub(super) fn is_below_pending_dir<T>(known: &BTreeMap<RawText, T>, entity: &RawText) -> bool {
    let name = &entity.0;
    let separators = (0..name.len()).filter(|&at| name[at] == b'/');
    separators
        .map(|at| RawText(name[..=at].to_vec()))
        .any(|dir| known.contains_key(&dir))
}
