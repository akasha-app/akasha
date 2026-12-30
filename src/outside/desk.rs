//! What the page needs of a Gate that runs. Every question blocks.

use super::Outside;
use crate::consent::Directory;
use crate::error::{Error, Result};
use akasha_gate::{
    Account, AccountId, CallView, Confirmed, Entry, Filter, Gate, KeyForm, LedgerFilter,
    NewAccount, SignInAnswer,
};
use axum::Router;
use std::sync::Arc;

/// How many calls are looked through for those that did something.
const LOOKED_THROUGH: usize = 400;

/// What the person hands keys over for.
#[derive(Debug)]
pub enum Connecting {
    /// They allow it at the service, which leads them back.
    SignIn(NewAccount),
    Keys(NewAccount),
    NewKeys(AccountId),
}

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

    /// The form the browser sends the keys to Gate with, which then sends it
    /// to `back`.
    fn connect(&self, what: Connecting, back: &str, by: Confirmed) -> Result<KeyForm>;

    /// Nothing where the person did not allow it at the service.
    fn finish_sign_in(&self, state: &str, answer: SignInAnswer) -> Result<Option<AccountId>>;

    /// False where there is no such account any more.
    fn disconnect(&self, account: &AccountId, by: Confirmed) -> Result<bool>;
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

    fn connect(&self, what: Connecting, back: &str, by: Confirmed) -> Result<KeyForm> {
        let gate = self.gate()?;
        Ok(match what {
            Connecting::SignIn(new) => gate.begin_sign_in(new, back, by),
            Connecting::Keys(new) => gate.begin_keys(new, back, by),
            Connecting::NewKeys(account) => gate.begin_rekey(&account, back, by),
        }?)
    }

    fn finish_sign_in(&self, state: &str, answer: SignInAnswer) -> Result<Option<AccountId>> {
        let up = self.up().ok_or_else(not_running)?;
        Ok(up.wait(up.gate.finish_sign_in(state, answer))?)
    }

    fn disconnect(&self, account: &AccountId, by: Confirmed) -> Result<bool> {
        let up = self.up().ok_or_else(not_running)?;
        Ok(up.wait(up.gate.disconnect(account, by))?)
    }
}
