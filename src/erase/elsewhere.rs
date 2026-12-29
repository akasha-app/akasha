//! Has Cortex and Archive find and erase a text in what each holds, through
//! their own commands, and Gate through its library.

use crate::components::Components;
use crate::error::Error;
use crate::inbox::unrepeated;
use crate::places::Places;
use crate::program;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(60);

/// What Cortex answers for an ID it does not have.
const NOT_IN_CORTEX: [&str; 2] = ["missing_entry", "foreign_record"];

/// What an Archive answers that cannot erase a text yet.
const NO_ERASE: &str = "invalid_command";

/// The components that were not asked or did not answer, each with a code.
pub type Unreached = Map<String, Value>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Erased,
    /// Still needed there, so that it was left as it is.
    UnderWay,
    Unknown,
    Unreached,
}

pub struct Elsewhere {
    components: Components,
    cortex: Option<PathBuf>,
    /// The folder of Gate, where one was set up. It need not run.
    gate: Option<PathBuf>,
    archive: Option<PathBuf>,
}

impl Elsewhere {
    /// The components installed beside Akasha.
    pub fn of(places: &Places) -> Self {
        let installed = |name: &str| program::find(Path::new(name)).ok().map(|found| found.path);
        Self {
            components: Components::new(places),
            cortex: installed("akasha-cortex"),
            gate: Some(places.component("gate")).filter(|gate| gate.is_dir()),
            archive: installed("akasha-archive"),
        }
    }

    #[cfg(test)]
    pub fn with(
        places: &Places,
        cortex: Option<PathBuf>,
        gate: Option<PathBuf>,
        archive: Option<PathBuf>,
    ) -> Self {
        Self {
            components: Components::new(places),
            cortex,
            gate,
            archive,
        }
    }

    /// Adds what holds the text in each component to `items`, and to
    /// `still_in` where a component holds it in a name it does not change.
    pub fn find(
        &self,
        text: &str,
        items: &mut Vec<Value>,
        still_in: &mut Vec<String>,
        unreached: &mut Unreached,
    ) {
        let request = json!({ "find": text });
        if let Some(cortex) = &self.cortex {
            match self.ask(cortex, &request) {
                Ok(answer) => {
                    let found = ids(&answer).map(|(id, _)| json!({ "id": format!("cortex:{id}") }));
                    items.extend(found);
                }
                Err(code) => {
                    unreached.insert("cortex".into(), code.into());
                }
            }
        }
        if let Some(archive) = &self.archive {
            match self.ask_archive(archive, &request) {
                Ok(answer) => {
                    let found =
                        ids(&answer).map(|(id, _)| json!({ "id": format!("archive:{id}") }));
                    items.extend(found);
                    let left = answer["still_in"].as_array().into_iter().flatten();
                    let mut named: Vec<String> = left
                        .map(|left| format!("archive: {}", left_in(left, text)))
                        .collect();
                    let unread = answer["unreadable"].as_array().into_iter().flatten();
                    let unread = unread.filter_map(Value::as_str);
                    named.extend(unread.map(|reference| match reference.contains(text) {
                        true => "archive: a reference that could not be read".into(),
                        false => {
                            format!("archive: the reference {reference}, which could not be read")
                        }
                    }));
                    let instead = "archive: something whose name holds it";
                    still_in.extend(unrepeated(named, text, instead));
                }
                Err(code) => {
                    unreached.insert("archive".into(), code.into());
                }
            }
        }
        if let Some(gate) = &self.gate {
            match akasha_gate::erase::find(gate, text) {
                Ok(all) => {
                    for one in all {
                        let mut found = json!({ "id": format!("gate:{}", one.id) });
                        if one.under_way {
                            found["under_way"] = true.into();
                        }
                        items.push(found);
                    }
                }
                Err(error) => {
                    unreached.insert("gate".into(), code(&error.into()).into());
                }
            }
        }
    }

    /// Erases the IDs of the components, each named as `find` named it, and
    /// adds to `still_in` what kept the text though they were erased.
    pub fn erase<'a>(
        &self,
        ids: &[&'a str],
        still_in: &mut Vec<String>,
        unreached: &mut Unreached,
    ) -> Vec<(&'a str, Outcome)> {
        let mut outcomes = Vec::new();
        let mut of_archive = Vec::new();
        let mut of_gate = Vec::new();
        for &id in ids {
            if let Some(name) = id.strip_prefix("cortex:") {
                outcomes.push((id, self.erase_in_cortex(name, unreached)));
            } else if let Some(name) = id.strip_prefix("archive:") {
                of_archive.push((id, name));
            } else if let Some(name) = id.strip_prefix("gate:") {
                of_gate.push((id, name));
            }
        }
        if !of_archive.is_empty() {
            let names: Vec<&str> = of_archive.iter().map(|(_, name)| *name).collect();
            let asked = match &self.archive {
                Some(archive) => self.ask_archive(archive, &json!({ "ids": names })),
                None => Err("not_installed".into()),
            };
            if asked
                .as_ref()
                .is_ok_and(|answer| answer["browse"]["error"].is_object())
            {
                still_in.push("archive: its Browse pages".into());
            }
            settle(asked, of_archive, "archive", &mut outcomes, unreached);
        }
        if !of_gate.is_empty() {
            let names: Vec<String> = of_gate.iter().map(|(_, name)| (*name).into()).collect();
            let asked = match &self.gate {
                Some(gate) => akasha_gate::erase::remove(gate, &names)
                    .map(|removed| json!(removed))
                    .map_err(|error| code(&error.into())),
                None => Err("not_installed".into()),
            };
            settle(asked, of_gate, "gate", &mut outcomes, unreached);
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
        match self.ask(cortex, &json!({ "ids": [name] })) {
            Ok(_) => Outcome::Erased,
            Err(code) if NOT_IN_CORTEX.contains(&code.as_str()) => Outcome::Unknown,
            Err(code) => {
                unreached.insert("cortex".into(), code.into());
                Outcome::Unreached
            }
        }
    }

    fn ask_archive(&self, archive: &Path, request: &Value) -> Result<Value, String> {
        match self.ask(archive, request) {
            Err(code) if code == NO_ERASE => Err("unsupported".into()),
            asked => asked,
        }
    }

    fn ask(&self, component: &Path, request: &Value) -> Result<Value, String> {
        let program = component.to_str().ok_or("not_installed")?;
        let asked = self
            .components
            .ask(program, &["erase"], &request.to_string(), PATIENCE);
        asked.map_err(|error| code(&error))
    }
}

/// Each ID asked of a component is erased, still under way, unknown to it, or
/// not reached, with the component's code.
fn settle<'a>(
    asked: Result<Value, String>,
    of: Vec<(&'a str, &str)>,
    component: &str,
    outcomes: &mut Vec<(&'a str, Outcome)>,
    unreached: &mut Unreached,
) {
    match asked {
        Ok(answer) => {
            for (id, name) in of {
                let among = |list: &str| {
                    let mut names = answer[list].as_array().into_iter().flatten();
                    names.any(|one| one.as_str() == Some(name))
                };
                let outcome = match () {
                    () if among("erased") => Outcome::Erased,
                    () if among("under_way") => Outcome::UnderWay,
                    () => Outcome::Unknown,
                };
                outcomes.push((id, outcome));
            }
        }
        Err(code) => {
            unreached.insert(component.into(), code.into());
            outcomes.extend(of.into_iter().map(|(id, _)| (id, Outcome::Unreached)));
        }
    }
}

/// Where Archive still holds the text and cannot erase it, as the person
/// finds it. A name that holds the text itself is not repeated.
fn left_in(left: &Value, text: &str) -> String {
    let reference = left["reference"]
        .as_str()
        .filter(|name| !name.contains(text));
    match (left["in"].as_str(), reference) {
        (Some("name"), Some(reference)) => format!("a name, topic or tag of {reference}"),
        (Some("name"), None) => "a name, topic or tag".into(),
        (Some("reference"), Some(reference)) => format!("{reference}, of a reference"),
        (Some("reference"), None) => "a document of a reference".into(),
        (_, Some(reference)) => format!("{reference}, which could not be read"),
        (_, None) => "a file that could not be read".into(),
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
