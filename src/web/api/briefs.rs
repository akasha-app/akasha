//! What cannot wait, and what the person set aside.

use crate::attention::{Aside, Attention, Found, Waits};
use crate::crew::Crew;
use crate::error::{Error, Result};
use crate::tasks::Tasks;
use crate::web::{Reply, Visit};
use jiff::Timestamp;
use serde_json::{Value, json};

impl Visit<'_> {
    pub(super) fn briefs(&self) -> Result<Value> {
        let now = Timestamp::now();
        let view = self.attention()?.view(&self.waits(now)?, now)?;
        Ok(json!({
            "urgent": { "at": now, "waits": view.urgent },
            "later": view.later,
        }))
    }

    /// Sets aside what the person chose, or nothing of it where one cannot be.
    pub(in crate::web) fn set_aside(&self, why: &str, now: Timestamp) -> Result<Reply> {
        let why: Aside = serde_json::from_value(why.into())
            .map_err(|_| Error::Malformed("why is put_off or can_wait".into()))?;
        let waits = self.waits(now)?;
        let find = |id: &str| waits.iter().find(|one| one.id == id);
        let chosen = self.form.all("wait");
        let chosen: Option<Vec<&Waits>> = chosen.iter().map(|id| find(id)).collect();
        let chosen = chosen.filter(|chosen| !chosen.is_empty());
        let chosen = chosen.ok_or(Error::Unknown("thing that waits any more"))?;
        let is_possible = match why {
            Aside::PutOff => self.attention()?.put_off(&chosen, now)?,
            Aside::CanWait => {
                self.attention()?.let_wait(&chosen, now)?;
                true
            }
        };
        match is_possible {
            true => Ok(Reply::go("/")),
            false => Err(Error::Unknown("time left to be told once more")),
        }
    }

    fn attention(&self) -> Result<Attention> {
        Attention::open(&self.page.places)
    }

    fn waits(&self, now: Timestamp) -> Result<Vec<Waits>> {
        let crew = Crew::open(&self.page.places)?;
        let mut consent = self.consent()?;
        let mut open = self.task("list", json!({ "limit": u32::MAX }))?;
        let found = Found {
            open: serde_json::from_value(open["tasks"].take())?,
            reported: Tasks::open(&self.page.places.tasks())?.unread(now)?,
            actions: consent.waiting(now)?,
            heard: consent.told_in_private()?,
            questions: crew.questions()?,
            errands: crew.open_ones()?,
            signed_out: consent.signed_out()?,
            silent: consent.silent()?,
        };
        Ok(found.waits())
    }
}
