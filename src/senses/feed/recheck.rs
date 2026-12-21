use super::Engine;
use super::change::Change;
use super::exclusion::{Places, covers_entry, rules};
use crate::error::Result;
use crate::inbox::SAID_TO_SECRETARY;
use crate::senses::config::{Exclude, Kind};
use crate::senses::{RawText, json, paths};
use rusqlite::params;

const RULES: &str = "exclude";

struct Recorded {
    change: Change,
    root: RawText,
    real: RawText,
    rules: String,
}

impl Engine {
    /// Applies exclusions that changed to everything in the Inbox, so that
    /// material excluded later does not stay there.
    pub(super) fn recheck(&self) -> Result<()> {
        let exclude = &self.config.limits.exclude;
        let current = rules(exclude)?;
        if self.inbox.meta(RULES)?.as_deref() == Some(&current) {
            return Ok(());
        }
        let places = Places::new(exclude);
        self.inbox.transaction(|| {
            // The words the person spoke to the secretary are no material.
            let rows = self.inbox.rows(
                &format!(
                    "SELECT n,body,root,real,rules FROM items WHERE NOT ({SAID_TO_SECRETARY})"
                ),
                [],
                |row| {
                    let body: String = row.get(1)?;
                    Ok((
                        row.get::<_, i64>(0)?,
                        body,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )?;
            for (n, body, root, real, recorded_rules) in rows {
                let recorded = Recorded {
                    change: serde_json::from_str(&body)?,
                    root,
                    real,
                    rules: recorded_rules,
                };
                match self.allowed(recorded, exclude, &places, &current)? {
                    Some(change) => self.inbox.execute(
                        "UPDATE items SET body=?,rules=? WHERE n=?",
                        params![json::to_string(&change)?, current, n],
                    )?,
                    None => self.inbox.execute("DELETE FROM items WHERE n=?", [n])?,
                };
            }
            self.inbox.keep_meta(RULES, &current)
        })
    }

    /// What is left of a change. A diff or cut text that was recorded under
    /// other exclusions cannot be checked in full and is dropped.
    fn allowed(
        &self,
        recorded: Recorded,
        exclude: &Exclude,
        places: &Places,
        rules: &str,
    ) -> Result<Option<Change>> {
        let checked = recorded.rules == rules;
        let change = &recorded.change;
        let hidden = (!checked && (!change.diff.is_empty() || change.truncated))
            || (!change.location.is_empty() && places.cover_resolved(change.location.as_ref()))
            || (change.kind == Kind::Markdown && self.excludes_note(&recorded, exclude, places)?)
            || change.text.as_ref().is_some_and(|t| exclude.covers_text(t))
            || exclude.covers_text(&change.diff)
            || change
                .arrival
                .as_ref()
                .is_some_and(|arrival| covers_arrival(exclude, arrival));
        if hidden {
            return Ok(None);
        }
        let mut change = recorded.change;
        if change.entries.is_empty() {
            return Ok(Some(change));
        }
        change
            .entries
            .retain(|entry| !covers_entry(exclude, entry) && (checked || !entry.truncated));
        Ok((!change.entries.is_empty()).then_some(change))
    }

    /// Judges the whole current note, because a diff shows only the lines near
    /// an edit and may omit the text that excludes the note. `real` is where
    /// `root` pointed when the change was recorded; the link may point
    /// elsewhere now.
    fn excludes_note(
        &self,
        recorded: &Recorded,
        exclude: &Exclude,
        places: &Places,
    ) -> Result<bool> {
        let Change { source, entity, .. } = &recorded.change;
        for root in [&recorded.root, &recorded.real] {
            let root = paths::from_bytes(root.0.clone());
            if places.cover_resolved(&paths::join(&root, entity)) {
                return Ok(true);
            }
        }
        let bodies: Vec<Option<RawText>> = self.inbox.rows(
            "SELECT body FROM snapshots WHERE source=? AND entity=?",
            [source, entity],
            |row| row.get(0),
        )?;
        Ok(match bodies.first() {
            None => false,
            Some(None) => true,
            Some(Some(body)) => exclude.covers_text(&json::lossy(&body.0)),
        })
    }
}

/// Whether any text in what Gate received is excluded.
pub(super) fn covers_arrival(exclude: &Exclude, arrival: &serde_json::Value) -> bool {
    use serde_json::Value;
    match arrival {
        Value::String(text) => exclude.covers_text(text),
        Value::Array(all) => all.iter().any(|value| covers_arrival(exclude, value)),
        Value::Object(all) => all.values().any(|value| covers_arrival(exclude, value)),
        _ => false,
    }
}
