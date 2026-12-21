//! Has Cortex and Gate find and erase a text in what each holds, through
//! their own commands. Archive offers no erasure of a text, only of whole
//! documents, so it is named as one that was not reached.

use crate::components::Components;
use crate::error::Error;
use crate::gate::Gate;
use crate::places::Places;
use crate::program;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(60);

/// What Cortex answers for an ID it does not have.
const NOT_IN_CORTEX: [&str; 2] = ["missing_entry", "foreign_record"];

/// The components that were not asked or did not answer, each with a code.
pub type Unreached = Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Erased,
    Unknown,
    Unreached,
}

pub struct Elsewhere {
    components: Components,
    cortex: Option<PathBuf>,
    gate: Option<Gate>,
    archive: bool,
}

impl Elsewhere {
    /// The components installed beside Akasha.
    pub fn of(places: &Places) -> Self {
        let installed = |name: &str| program::find(Path::new(name)).ok().map(|found| found.path);
        Self {
            components: Components::new(places),
            cortex: installed("akasha-cortex"),
            gate: Gate::there(places),
            archive: installed("akasha-archive").is_some(),
        }
    }

    #[cfg(test)]
    pub fn with(
        places: &Places,
        cortex: Option<PathBuf>,
        gate: Option<Gate>,
        archive: bool,
    ) -> Self {
        Self {
            components: Components::new(places),
            cortex,
            gate,
            archive,
        }
    }

    /// Adds what holds the text in each component to `items`.
    pub fn find(&self, text: &str, items: &mut Vec<Value>, unreached: &mut Unreached) {
        let request = json!({ "find": text });
        if let Some(cortex) = &self.cortex {
            match self.ask_cortex(cortex, &request) {
                Ok(answer) => {
                    let found = ids(&answer).map(|(id, _)| json!({ "id": format!("cortex:{id}") }));
                    items.extend(found);
                }
                Err(code) => {
                    unreached.insert("cortex".into(), code.into());
                }
            }
        }
        if let Some(gate) = &self.gate {
            match gate.ask(&json!({ "op": "erase", "find": text })) {
                Ok(answer) => {
                    for (id, item) in ids(&answer) {
                        let mut found = json!({ "id": format!("gate:{id}") });
                        if item["under_way"] == true {
                            found["under_way"] = true.into();
                        }
                        items.push(found);
                    }
                }
                Err(error) => {
                    unreached.insert("gate".into(), code(&error).into());
                }
            }
        }
        if self.archive {
            unreached.insert("archive".into(), "unsupported".into());
        }
    }

    /// Erases the IDs of the components, each named as `find` named it.
    pub fn erase<'a>(&self, ids: &[&'a str], unreached: &mut Unreached) -> Vec<(&'a str, Outcome)> {
        let mut outcomes = Vec::new();
        let mut of_gate = Vec::new();
        for &id in ids {
            if let Some(name) = id.strip_prefix("cortex:") {
                outcomes.push((id, self.erase_in_cortex(name, unreached)));
            } else if let Some(name) = id.strip_prefix("gate:") {
                of_gate.push((id, name));
            }
        }
        if of_gate.is_empty() {
            return outcomes;
        }
        let names: Vec<&str> = of_gate.iter().map(|(_, name)| *name).collect();
        let asked = match &self.gate {
            Some(gate) => gate
                .ask(&json!({ "op": "erase", "ids": names }))
                .map_err(|error| code(&error)),
            None => Err("not_installed".into()),
        };
        match asked {
            Ok(answer) => {
                let erased = answer["erased"].as_array().cloned().unwrap_or_default();
                for (id, name) in of_gate {
                    let gone = erased.iter().any(|one| one.as_str() == Some(name));
                    let outcome = if gone {
                        Outcome::Erased
                    } else {
                        Outcome::Unknown
                    };
                    outcomes.push((id, outcome));
                }
            }
            Err(code) => {
                unreached.insert("gate".into(), code.into());
                outcomes.extend(of_gate.into_iter().map(|(id, _)| (id, Outcome::Unreached)));
            }
        }
        outcomes
    }

    /// One at a time: Cortex erases nothing of a request with an ID it does
    /// not know.
    fn erase_in_cortex(&self, name: &str, unreached: &mut Unreached) -> Outcome {
        let Some(cortex) = &self.cortex else {
            unreached.insert("cortex".into(), "not_installed".into());
            return Outcome::Unreached;
        };
        match self.ask_cortex(cortex, &json!({ "ids": [name] })) {
            Ok(_) => Outcome::Erased,
            Err(code) if NOT_IN_CORTEX.contains(&code.as_str()) => Outcome::Unknown,
            Err(code) => {
                unreached.insert("cortex".into(), code.into());
                Outcome::Unreached
            }
        }
    }

    fn ask_cortex(&self, cortex: &Path, request: &Value) -> Result<Value, String> {
        let program = cortex.to_str().ok_or("not_installed")?;
        let asked = self
            .components
            .ask(program, &["erase"], &request.to_string(), PATIENCE);
        asked.map_err(|error| code(&error))
    }
}

/// The IDs of the items of an answer, with each item.
fn ids(answer: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let items = answer["items"].as_array().into_iter().flatten();
    items.filter_map(|item| Some((item["id"].as_str()?, item)))
}

/// The code of the component, which carries no text of anybody's.
fn code(error: &Error) -> String {
    match error {
        Error::Component { code, .. } => code.clone(),
        other => other.code().into(),
    }
}
