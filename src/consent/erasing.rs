//! Finds and removes a text in what was asked about and what was said for it.

use super::{Action, Agreed, Asked, Consent, Decided, State, granted, reconsider, select, words};
use crate::error::Result;
use crate::journal::holds;
use jiff::Timestamp;
use rusqlite::params;
use serde_json::{Value, json};
use std::collections::BTreeSet;

impl Consent {
    /// Names what holds the text: `action:` with the id of an action, `said:`
    /// with the name of a message at the service, or `granted:` with the id of
    /// what passes until a task ends.
    pub fn find(&mut self, text: &str) -> Result<Vec<String>> {
        let tx = self.begin()?;
        let actions = select(&tx, "true", [])?;
        let actions = actions.iter().filter(|one| holds(&one.texts(), text));
        let mut found: Vec<String> = actions
            .map(|one| format!("action:{}", one.action.id))
            .collect();
        // Every round has a row of its own.
        found.dedup();
        for said in words::holding_text(&tx, text)? {
            found.push(format!("said:{said}"));
        }
        for one in granted::all(&tx)? {
            if holds(&json!(one.texts()), text) {
                found.push(format!("granted:{}", one.id));
            }
        }
        let mut seen = BTreeSet::new();
        found.retain(|id| seen.insert(id.clone()));
        Ok(found)
    }

    /// Removes the texts of an action in every round. One that waits ends with
    /// it, since nobody could decide on it any more.
    pub fn erase_action(&mut self, id: &str, now: Timestamp) -> Result<bool> {
        let tx = self.begin()?;
        let rounds = select(&tx, "id=?", [id])?;
        for mut asked in rounds.iter().cloned() {
            let is_open = asked.state.is_undecided() || asked.state == State::Approved;
            let since = if is_open { now } else { asked.updated };
            if is_open {
                asked.put(State::Withdrawn, Some("erased"), None);
            }
            asked.erase_texts();
            super::save(&tx, &mut asked, since)?;
        }
        tx.commit()?;
        self.flush()?;
        Ok(!rounds.is_empty())
    }

    /// Removes a message from everything it was said for.
    pub fn erase_said(&mut self, source: &str) -> Result<bool> {
        let tx = self.begin()?;
        let subjects = words::remove(&tx, source)?;
        reconsider(&tx, &subjects)?;
        tx.commit()?;
        self.flush()?;
        Ok(!subjects.is_empty())
    }

    /// Takes what was removed out of the log beside the database as well.
    pub(super) fn flush(&self) -> Result<()> {
        let truncate = "PRAGMA wal_checkpoint(TRUNCATE)";
        Ok(self.connection.query_row(truncate, params![], |_| Ok(()))?)
    }
}

impl Asked {
    /// Everything of it that somebody wrote.
    fn texts(&self) -> Value {
        let Action {
            caller,
            arguments,
            targets,
            reach,
            notifies,
            summary,
            shows,
            reason,
            ..
        } = &self.action;
        let targets: Vec<&str> = targets.iter().map(|one| one.name.as_str()).collect();
        let caller = match caller {
            super::Caller::Ai { name, .. } => Some(name),
            _ => None,
        };
        let decided = match &self.decided {
            Some(Decided::Rule { rule: text } | Decided::Model { why: text }) => Some(text),
            _ => None,
        };
        json!([
            caller,
            arguments,
            targets,
            reach,
            notifies,
            summary,
            shows,
            reason,
            self.before,
            decided,
            self.doubt,
            self.agreed_to.as_ref().map(Agreed::texts),
        ])
    }

    /// Whether it may have been erased, and not only forgotten. Of one that was
    /// forgotten nobody can tell that from what was never known.
    pub(super) fn is_erased(&self) -> bool {
        let Action {
            reach, notifies, ..
        } = &self.action;
        self.forgotten && reach.is_none() && notifies.is_none()
    }

    fn erase_texts(&mut self) {
        self.forget_texts();
        self.doubt = None;
        self.agreed_to = None;
        if let Some(Decided::Rule { rule }) = &mut self.decided {
            rule.clear();
        }
        let action = &mut self.action;
        action.reach = None;
        action.notifies = None;
        action.targets.iter_mut().for_each(|one| one.name.clear());
        if let super::Caller::Ai { name, .. } = &mut action.caller {
            name.clear();
        }
    }
}
