//! The records of other secretaries that this one may read, as the person
//! wrote them down for every component.

use crate::error::{Error, Result};
use crate::places::Places;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Others {
    version: u32,
    /// What this secretary is called.
    pub name: String,
    #[serde(default)]
    read: BTreeMap<String, Folders>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Folders {
    cortex: Option<PathBuf>,
    archive: Option<PathBuf>,
}

impl Others {
    /// Without the file there are none, and the secretary has no name.
    pub fn read(places: &Places) -> Result<Option<Self>> {
        let wrong = || Error::configuration("records.json is not of the expected form");
        let text = match std::fs::read(places.others()) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let others: Self = serde_json::from_slice(&text).map_err(|_| wrong())?;
        let named = |name: &str| !name.trim().is_empty() && !name.contains(['/', ':']);
        let fine = others.version == 1
            && named(&others.name)
            && others.read.iter().all(|(name, folders)| {
                let empty = folders.cortex.is_none() && folders.archive.is_none();
                named(name) && *name != others.name && !empty
            })
            && others.folders().all(Path::is_absolute);
        fine.then_some(Some(others)).ok_or_else(wrong)
    }

    fn folders(&self) -> impl Iterator<Item = &Path> {
        let folders = self.read.values();
        folders
            .flat_map(|folders| folders.cortex.iter().chain(&folders.archive))
            .map(PathBuf::as_path)
    }

    /// The folders that can be opened now, each as written and as it lies.
    /// One on a disk that is away is left out, as the components do.
    pub fn open(&self, places: &Places) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for folder in self.folders() {
            let Ok(real) = folder.canonicalize() else {
                continue;
            };
            let root = places.root();
            if real.starts_with(root) || root.starts_with(&real) {
                return Err(Error::ForeignRecord(
                    "it lies inside the data root of this secretary or around it".into(),
                ));
            }
            if real != folder {
                found.push(folder.to_owned());
            }
            found.push(real);
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<PathBuf>> {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        for folder in ["data/inside", "shared/home"] {
            std::fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        let dir = dir.path().canonicalize().unwrap();
        let text = text.replace("DIR", dir.to_str().unwrap());
        std::fs::write(places.others(), text).unwrap();
        let open = Others::read(&places)?.unwrap().open(&places)?;
        let below = |path: &PathBuf| path.strip_prefix(&dir).unwrap().to_owned();
        Ok(open.iter().map(below).collect())
    }

    #[test]
    fn a_record_outside_is_opened_and_one_that_is_away_left_out() {
        let text = r#"{"version":1,"name":"work","read":{
            "home":{"cortex":"DIR/shared/home","archive":"DIR/away"}}}"#;
        assert_eq!(read(text).unwrap(), [PathBuf::from("shared/home")]);
    }

    #[test]
    fn a_record_inside_the_own_root_or_around_it_is_refused() {
        for folder in ["DIR/data/inside", "DIR", "DIR/data"] {
            let text = format!(
                r#"{{"version":1,"name":"work","read":{{"home":{{"cortex":"{folder}"}}}}}}"#
            );
            assert!(
                matches!(read(&text), Err(Error::ForeignRecord(_))),
                "{folder}"
            );
        }
    }

    #[test]
    fn a_file_of_another_form_is_refused_without_quoting_it() {
        for text in [
            "{}",
            r#"{"version":2,"name":"work"}"#,
            r#"{"version":1,"name":"a/SECRET"}"#,
            r#"{"version":1,"name":"work","read":{"work":{}}}"#,
            r#"{"version":1,"name":"work","read":{"home":{"cortex":"SECRET"}}}"#,
            r#"{"version":1,"name":"work","read":{"home":{}}}"#,
            r#"{"version":1,"name":"work","SECRET":1}"#,
        ] {
            let error = read(text).unwrap_err();
            assert!(matches!(error, Error::Configuration(_)), "{text}");
            assert!(!error.to_string().contains("SECRET"));
        }
    }
}
