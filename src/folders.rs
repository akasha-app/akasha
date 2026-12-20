//! Where Cortex and Archive keep their data and what else they read, as the
//! person wrote it into the `config.toml` of each.

use crate::error::{Error, Result};
use crate::places::{Places, expand, home};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

/// The components with such a file.
pub const WITH_REFERENCES: [&str; 2] = ["cortex", "archive"];

#[derive(Debug, PartialEq)]
pub struct Folders {
    /// The folder it writes.
    pub data: PathBuf,
    /// The folders of others that it reads, with links as they were written.
    /// One may be away.
    pub references: BTreeMap<String, PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Settings {
    data: Option<String>,
    references: BTreeMap<String, String>,
}

impl Folders {
    /// Reads as strictly as the component does: what it refuses must not open
    /// a folder to the agent.
    pub fn of(places: &Places, component: &str) -> Result<Self> {
        read(places, component, home().as_deref()).ok_or_else(|| {
            Error::configuration(format!(
                "{component}/config.toml is not of the expected form"
            ))
        })
    }
}

/// The settings of the component.
pub fn settings(places: &Places, component: &str) -> PathBuf {
    places.component(component).join("config.toml")
}

fn read(places: &Places, component: &str, home: Option<&Path>) -> Option<Folders> {
    let text = match std::fs::read_to_string(settings(places, component)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        text => text.ok()?,
    };
    let settings: Settings = toml::from_str(&text).ok()?;
    let own = places.component(component).join("data");
    let data = match &settings.data {
        Some(data) => expand(data, home).filter(|data| data.is_dir())?,
        None => own.clone(),
    };
    let mut references = BTreeMap::new();
    for (name, path) in settings.references {
        let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
        if name.is_empty() || name == "data" || !name.bytes().all(plain) {
            return None;
        }
        references.insert(name, expand(&path, home)?);
    }
    let own = real(&own)?;
    let meet = |a: &Path, b: &Path| a.starts_with(b) || b.starts_with(a);
    let written = real(&data)?;
    if written != own && meet(&written, places.root()) {
        return None;
    }
    let mut apart = vec![places.root().to_owned(), written];
    for path in references.values() {
        let path = real(path)?;
        if apart.iter().any(|other| meet(&path, other)) {
            return None;
        }
        apart.push(path);
    }
    Some(Folders { data, references })
}

/// The path with every link followed, also when its end does not exist.
pub fn real(path: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    for above in path.ancestors() {
        if let Ok(mut found) = above.canonicalize() {
            found.extend(rest.iter().rev());
            return Some(found);
        }
        match above.components().next_back() {
            Some(Component::Normal(name)) => rest.push(name.to_owned()),
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Examples {
        right: Vec<Example>,
        wrong: Vec<Example>,
    }

    #[derive(Deserialize)]
    struct Example {
        why: String,
        file: String,
        data: Option<PathBuf>,
        #[serde(default)]
        references: BTreeMap<String, PathBuf>,
    }

    #[test]
    fn a_reference_is_never_what_the_own_folder_leads_to() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        std::fs::create_dir(dir.join("shared")).unwrap();
        let places = Places::at(dir.join("akasha")).unwrap();
        let own = places.component("archive");
        std::fs::create_dir_all(&own).unwrap();
        std::os::unix::fs::symlink(dir.join("shared"), own.join("data")).unwrap();
        assert!(read(&places, "archive", None).is_some());
        let same = format!("[references]\nprivate = {:?}", dir.join("shared"));
        std::fs::write(settings(&places, "archive"), same).unwrap();
        assert_eq!(read(&places, "archive", None), None);
    }

    #[test]
    fn settings_are_read_as_the_specification_shows() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().canonicalize().unwrap();
        for folder in ["me/notes", "shared/one", "shared/two"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        std::os::unix::fs::symlink("shared", dir.join("link")).unwrap();
        let places = Places::at(dir.join("akasha")).unwrap();
        for component in WITH_REFERENCES {
            std::fs::create_dir_all(places.component(component).join("data")).unwrap();
            let examples = include_str!("../docs/spec/config-examples.toml")
                .replace("DIR/", &format!("{}/", dir.display()))
                .replace("\"DIR\"", &format!("\"{}\"", dir.display()))
                .replace("COMPONENT", component);
            let Examples { right, wrong } = toml::from_str(&examples).unwrap();
            assert!(!right.is_empty() && !wrong.is_empty());
            let read = |file: &str| {
                std::fs::write(settings(&places, component), file).unwrap();
                read(&places, component, Some(&dir.join("me")))
            };
            for Example {
                why,
                file,
                data,
                references,
            } in right
            {
                let expected = Folders {
                    data: data.unwrap(),
                    references,
                };
                assert_eq!(read(&file), Some(expected), "{why}");
            }
            for Example { why, file, .. } in wrong {
                assert_eq!(read(&file), None, "{why}");
            }
        }
    }
}
