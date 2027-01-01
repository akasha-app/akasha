//! What the page needs of a Gate that runs. Every question blocks.

use super::notice::STATUS;
use super::{Outside, connected};
use crate::consent::Directory;
use crate::error::{Error, Result};
use crate::tasks::Place;
use akasha_gate::{
    Account, AccountId, Ai, AiId, CallView, Confirmed, Connector, Entry, Filter, Gate, Grant,
    GrantAnswer, KeyForm, LedgerFilter, NewAccount, Redirect, SignInAnswer, Tool, ToolRef,
};
use axum::Router;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

/// What the person hands keys over for.
#[derive(Debug)]
pub enum Connecting {
    /// They allow it at the service, which leads them back.
    SignIn(NewAccount),
    Keys(NewAccount),
    NewKeys(AccountId),
    /// The account stays the same. Not every service has this.
    SignInAgain(AccountId),
}

/// Whether the person has to sign in to it again before it works. Gate says so
/// only where the service has a way to do that.
pub fn is_signed_out(account: &Account) -> bool {
    let trouble = account.trouble.as_ref();
    trouble.is_some_and(|code| code.as_str() == "sign_in_ended")
}

/// Nothing is heard of it and no trouble is known, so Gate cannot tell whether
/// its sign-in still holds. Where nothing ever arrives, silence says
/// nothing, and the sign-in counts as good until Gate reached the service.
pub fn is_in_doubt(account: &Account) -> bool {
    account.tells_news && !account.listening && account.trouble.is_none()
}

pub trait Beyond: Send + Sync {
    /// The paths Gate has on the site. Nothing while it does not run.
    fn paths(&self) -> Option<Router>;

    /// The accounts and places as the rules see them. Nothing while Gate does
    /// not run.
    fn directory(&self) -> Option<Arc<dyn Directory>>;

    /// The person decided on something that waits.
    fn look_again(&self);

    /// The board items of tasks live on, if one is set.
    fn place(&self) -> Option<Place>;

    /// What the items there are called, by their tasks.
    fn titles(&self) -> HashMap<i64, String>;

    /// What accounts can be connected of.
    fn services(&self) -> Result<Vec<Connector>>;

    /// Those that are connected.
    fn accounts(&self) -> Result<Vec<Account>>;

    /// The latest calls of everybody that do more than read, latest first, and
    /// no more of them than `most`.
    fn calls(&self, most: usize) -> Result<Vec<CallView>>;

    /// What happened, oldest first, and whether there is more before.
    fn ledger(&self, filter: LedgerFilter) -> Result<(Vec<Entry>, bool)>;

    /// The form the browser sends the keys to Gate with, which then sends it
    /// to `back`.
    fn connect(&self, what: Connecting, back: &str, by: Confirmed) -> Result<KeyForm>;

    /// Nothing where the person did not allow it at the service.
    fn finish_sign_in(&self, state: &str, answer: SignInAnswer) -> Result<Option<AccountId>>;

    /// False where there is no such account any more.
    fn disconnect(&self, account: &AccountId, by: Confirmed) -> Result<bool>;

    fn tools(&self, account: &AccountId) -> Result<Vec<Tool>>;

    /// Gives an account another description that has one.
    fn describe(&self, account: &AccountId, description: Value, by: Confirmed) -> Result<()>;

    /// What an AI that asks to be let in says of itself.
    fn grant_asked(&self, id: &str) -> Result<Grant>;

    /// Where the browser goes with the answer. The address lets the AI in.
    fn grant(&self, id: &str, by: Confirmed, say: GrantAnswer) -> Result<Redirect>;

    /// Those that ended as well.
    fn ais(&self) -> Result<Vec<Ai>>;

    fn change_ai(&self, id: &AiId, by: Confirmed, tools: Vec<ToolRef>) -> Result<()>;

    /// False where it had ended before.
    fn end_ai(&self, id: &AiId) -> Result<bool>;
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

/// The first of them that are wanted. The list is asked for longer and longer,
/// since it can hold any number of others in between.
fn first<T>(
    most: usize,
    is_wanted: impl Fn(&T) -> bool,
    list: impl Fn(usize) -> Result<Vec<T>>,
) -> Result<Vec<T>> {
    let mut limit = most;
    loop {
        let mut found = list(limit)?;
        let is_all = found.len() < limit;
        found.retain(&is_wanted);
        if is_all || found.len() >= most {
            found.truncate(most);
            return Ok(found);
        }
        limit *= 4;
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

    fn place(&self) -> Option<Place> {
        Outside::place(self)
    }

    fn titles(&self) -> HashMap<i64, String> {
        Outside::titles(self)
    }

    fn services(&self) -> Result<Vec<Connector>> {
        Ok(self.up().ok_or_else(not_running)?.services)
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        Ok(connected(&self.gate()?))
    }

    fn calls(&self, most: usize) -> Result<Vec<CallView>> {
        let gate = self.gate()?;
        // It comes and goes with every step.
        let is_wanted = |one: &CallView| one.call.tool != STATUS;
        first(most, is_wanted, |limit| {
            let filter = Filter {
                but_readings: true,
                limit: Some(limit),
                ..Filter::default()
            };
            Ok(gate.calls(&gate.akasha(), filter)?)
        })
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
            Connecting::SignInAgain(account) => gate.begin_sign_in_again(&account, back, by),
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

    fn tools(&self, account: &AccountId) -> Result<Vec<Tool>> {
        Ok(self.gate()?.tools(account)?)
    }

    fn describe(&self, account: &AccountId, description: Value, by: Confirmed) -> Result<()> {
        let up = self.up().ok_or_else(not_running)?;
        Ok(up.wait(up.gate.describe(account, description, by))?)
    }

    fn grant_asked(&self, id: &str) -> Result<Grant> {
        Ok(self.gate()?.grant_asked(id)?)
    }

    fn grant(&self, id: &str, by: Confirmed, say: GrantAnswer) -> Result<Redirect> {
        Ok(self.gate()?.grant(id, by, say)?)
    }

    fn ais(&self) -> Result<Vec<Ai>> {
        Ok(self.gate()?.ais())
    }

    fn change_ai(&self, id: &AiId, by: Confirmed, tools: Vec<ToolRef>) -> Result<()> {
        Ok(self.gate()?.change_ai(id, by, tools)?)
    }

    fn end_ai(&self, id: &AiId) -> Result<bool> {
        Ok(self.gate()?.end_ai(id)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_wanted_is_found_however_much_lies_before_it() {
        let all: Vec<u32> = (0..1000).chain([2000, 2001, 3, 2002]).collect();
        let list = |limit: usize| Ok(all.iter().copied().take(limit).collect());
        let wanted = |one: &u32| *one >= 2000;
        assert_eq!(first(2, wanted, list).unwrap(), [2000, 2001]);
        assert_eq!(first(9, wanted, list).unwrap(), [2000, 2001, 2002]);
        assert!(first(9, |_| false, list).unwrap().is_empty());
    }
}
