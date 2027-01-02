//! What the person set: their rules and policy, and what is changed on the
//! computer alone.

use crate::config::{self, Config, Role, Times};
use crate::error::{Error, Result};
use crate::folders::{self, WITH_REFERENCES};
use crate::markdown;
use crate::web::doors::Doors;
use crate::web::pages::unseen;
use crate::web::{Reply, Visit, digest};
use jiff::civil::Time;
use serde_json::{Value, json};
use std::collections::HashMap;

/// How much of a digest tells the rules of one person apart.
const SHORT: usize = 12;

impl Visit<'_> {
    pub(super) fn rules(&self, doors: &Doors) -> Result<Value> {
        let mut consent = self.consent()?;
        let flaws = self.flaws(&mut consent)?;
        let today = jiff::ZonedDateTime::now().date();
        let accounts = self.page.outside.accounts().unwrap_or_default();
        let services: HashMap<&str, &str> = accounts
            .iter()
            .map(|one| (one.name.as_str(), one.service.as_str()))
            .collect();
        let ais = self.page.outside.ais().unwrap_or_default();
        // Where the file is not understood, `stops` says so.
        let named = consent.rules_named().unwrap_or_default();
        let mut rules: Vec<Value> = Vec::new();
        let mut same: HashMap<String, usize> = HashMap::new();
        for (at, named) in named.iter().enumerate() {
            let rule = &named.rule;
            let line = rule.describe();
            let ai = ais
                .iter()
                .find(|ai| rule.who.as_deref() == Some(ai.id.as_str()));
            let calls_itself = ai.and_then(|ai| ai.calls_itself.as_deref());
            let shown = [calls_itself, named.called.as_deref(), Some(&line)];
            let shown: String = shown.into_iter().flatten().collect();
            // The place in the file changes once another rule is taken back.
            let mut id = digest(&line)[..SHORT].to_owned();
            let before = same.entry(line.clone()).or_default();
            if *before > 0 {
                id += &format!("-{before}");
            }
            *before += 1;
            rules.push(json!({
                "id": id,
                "at": at,
                "line": line,
                "decision": rule.decision.name(),
                "who": rule.who,
                "calls_itself": calls_itself,
                "unseen": unseen(&shown),
                "account": rule.account,
                "service": services.get(rule.account.as_str()),
                "action": rule.action,
                "to": rule.to,
                "called": named.called,
                "for_unknown": rule.is_for_unknown(),
                "per_day": rule.per_day,
                "until": rule.until,
                "over": rule.until.is_some_and(|until| until < today),
                "lost": flaws.lost.contains(&at),
            }));
        }
        let granted = consent.granted()?;
        let granted = granted.iter().map(|one| {
            json!({
                "id": format!("task-{}", one.id),
                "granted": one.id,
                "task": one.task,
                "account": one.account,
                "service": services.get(one.account.as_str()),
                "action": one.action,
                "to": one.to,
                "per_day": one.per_day,
            })
        });
        let granted: Vec<Value> = granted.collect();
        let policy = std::fs::read_to_string(self.page.places.policy()).ok();
        let policy = policy.map(|text| json!({ "html": markdown::html(&text), "text": text }));
        Ok(json!({
            "passkey": self.has_passkey(doors)?,
            "stops": flaws.stops,
            "rules": rules,
            "granted": granted,
            "policy": policy,
        }))
    }

    /// Puts other times for the reports in the place of all there are, unless
    /// the settings changed since the person saw them.
    pub(in crate::web) fn set_times(&self, version: &str) -> Result<Reply> {
        let of = |kind| {
            let times = config::times_of(self.form.all(kind).into_iter());
            times.ok_or_else(|| Error::Malformed("a time is written such as 08:00".into()))
        };
        let times = Times {
            at: of("report")?,
            daily: of("daily")?,
        };
        let is_read = |text: &str| digest(text) == version;
        match config::set_times(&self.page.places.config(), is_read, &times)? {
            true => Ok(Reply::go("/settings")),
            false => Err(Error::Unknown("version of the settings any more")),
        }
    }

    fn times(&self) -> Result<Value> {
        let path = self.page.places.config();
        // The times are those of the very text the version names.
        let text = std::fs::read_to_string(&path)?;
        let times = Config::parse(&text)?.reports;
        let of = |times: &[Time]| times.iter().map(config::written_time).collect::<Vec<_>>();
        Ok(json!({
            "report": of(&times.at),
            "daily": of(&times.daily),
            "version": digest(&text),
            "writable": config::is_writable(&path),
        }))
    }

    pub(super) fn settings(&self) -> Result<Value> {
        let places = &self.page.places;
        let models = Role::ALL.iter().flat_map(|&role| {
            let agents = self.config.models.of(role);
            // A role without a model is told of as well.
            (0..agents.len().max(1)).map(move |place| {
                let agent = agents.get(place);
                json!({
                    "role": role.name(),
                    "place": (agents.len() > 1).then_some(place + 1),
                    "kind": agent.map(|agent| agent.kind.name()),
                    "model": agent.and_then(|agent| agent.model.as_deref()),
                    "per_day": agent.and_then(|agent| agent.per_day),
                })
            })
        });
        let crew = self.config.models.crew.as_ref();
        let crew = json!({
            "role": "crew",
            "kind": crew.map(|crew| crew.kind.name()),
            "model": crew.and_then(|crew| crew.model.as_deref()),
            "per_day": crew.and_then(|crew| crew.per_day),
            "parallel": crew.map(|crew| crew.parallel),
        });
        let own = [places.config(), places.rules(), places.policy()];
        let components = WITH_REFERENCES.map(|name| folders::settings(places, name));
        let files = own.into_iter().chain(components).map(|path| {
            let name = path.strip_prefix(places.root()).unwrap_or(&path);
            json!({
                "name": name.to_string_lossy(),
                "path": path.to_string_lossy(),
                "text": std::fs::read_to_string(&path).ok(),
            })
        });
        Ok(json!({
            "times": self.times()?,
            "models": models.chain([crew]).collect::<Vec<_>>(),
            "files": files.collect::<Vec<_>>(),
        }))
    }
}
