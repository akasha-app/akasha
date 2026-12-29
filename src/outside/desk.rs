//! What the page needs of a Gate that runs. Every question blocks.

use super::Outside;
use crate::consent::Directory;
use crate::error::{Error, Result};
use akasha_gate::{Account, CallView, Entry, Filter, Gate, LedgerFilter};
use axum::Router;
use std::sync::Arc;

/// How many calls are looked through for those that did something.
const LOOKED_THROUGH: usize = 400;

pub trait Beyond: Send + Sync {
    /// The paths Gate has on the site. Nothing while it does not run.
    fn paths(&self) -> Option<Router>;

    /// The accounts and places as the rules see them. Nothing while Gate does
    /// not run.
    fn directory(&self) -> Option<Arc<dyn Directory>>;

    /// The person decided on something that waits.
    fn look_again(&self);

    fn accounts(&self) -> Result<Vec<Account>>;

    /// The latest calls of everybody that do more than read, latest first.
    fn calls(&self) -> Result<Vec<CallView>>;

    /// What happened, oldest first, and whether there is more before.
    fn ledger(&self, filter: LedgerFilter) -> Result<(Vec<Entry>, bool)>;
}

/// What is answered while Gate does not run.
pub fn not_running() -> Error {
    Error::Component {
        command: "Gate".into(),
        code: "not_running".into(),
    }
}

impl Outside {
    fn gate(&self) -> Result<Gate> {
        Ok(self.up().ok_or_else(not_running)?.gate)
    }
}

impl Beyond for Outside {
    fn paths(&self) -> Option<Router> {
        Some(self.up()?.paths)
    }

    fn directory(&self) -> Option<Arc<dyn Directory>> {
        Some(self.up()?.hook.around())
    }

    fn look_again(&self) {
        if let Some(up) = self.up() {
            up.hook.look_again();
        }
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        Ok(self.gate()?.accounts())
    }

    fn calls(&self) -> Result<Vec<CallView>> {
        let gate = self.gate()?;
        let filter = Filter {
            limit: Some(LOOKED_THROUGH),
            ..Filter::default()
        };
        let mut calls = gate.calls(&gate.akasha(), filter)?;
        calls.retain(|one| {
            let known = one.call.known.as_ref();
            known.and_then(|known| known.reads_only) != Some(true)
        });
        Ok(calls)
    }

    fn ledger(&self, filter: LedgerFilter) -> Result<(Vec<Entry>, bool)> {
        Ok(self.gate()?.ledger(filter)?)
    }
}
