use crate::error::{Error, Result};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;

const NAME: &str = "akasha";
const SKILL: &str = include_str!("../skills/akasha/SKILL.md");

/// The skill without its header, for a run that is told it at its start.
pub fn secretary() -> &'static str {
    let header = SKILL
        .strip_prefix("---\n")
        .and_then(|text| text.split_once("\n---\n"));
    header.map_or(SKILL, |(_, text)| text).trim()
}

/// Installs the skill below `dir`. One that was edited is left alone.
pub fn install(dir: &Path) -> Result<Value> {
    let path = dir.join(NAME).join("SKILL.md");
    match std::fs::read(&path) {
        Ok(there) if there == SKILL.as_bytes() => {
            return Ok(json!({ "installed": [], "unchanged": [NAME] }));
        }
        Ok(_) => return Err(Error::SkillConflict),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    std::fs::create_dir_all(dir.join(NAME))?;
    // Complete or not there at all: half a skill would look edited later.
    let mut file = tempfile::NamedTempFile::new_in(dir.join(NAME))?;
    file.write_all(SKILL.as_bytes())?;
    file.persist_noclobber(&path)
        .map_err(|error| match error.error.kind() {
            std::io::ErrorKind::AlreadyExists => Error::SkillConflict,
            kind => Error::Io(kind),
        })?;
    Ok(json!({ "installed": [NAME], "unchanged": [] }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skill_is_installed_once_and_an_edited_one_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let skills = dir.path().join("skills");
        assert_eq!(install(&skills).unwrap()["installed"][0], NAME);
        assert_eq!(install(&skills).unwrap()["unchanged"][0], NAME);
        let path = skills.join("akasha/SKILL.md");
        std::fs::write(&path, "mine").unwrap();
        assert!(matches!(install(&skills), Err(Error::SkillConflict)));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "mine");
    }

    #[test]
    fn a_run_is_told_the_skill_without_its_header() {
        assert!(secretary().starts_with("# Work as a secretary"));
    }
}
