use crate::error::{Error, Result};
use serde_json::{Value, json};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// What a run is told at its start, and then the skill of each command.
const SKILLS: [(&str, &str); 2] = [
    ("akasha", include_str!("../skills/akasha/SKILL.md")),
    (
        "akasha-task",
        include_str!("../skills/akasha-task/SKILL.md"),
    ),
];

/// The first skill without its header, for a run that is told it at its
/// start.
pub fn secretary() -> &'static str {
    let (_, skill) = SKILLS[0];
    let header = skill
        .strip_prefix("---\n")
        .and_then(|text| text.split_once("\n---\n"));
    header.map_or(skill, |(_, text)| text).trim()
}

/// Installs the skills of the commands alone, for a run that is told the
/// other one at its start.
pub(crate) fn install_commands(dir: &Path) -> Result<()> {
    for (name, text) in &SKILLS[1..] {
        write(&dir.join(name), text)?;
    }
    Ok(())
}

/// Installs the skills below `dir`. One that was edited is left alone.
pub fn install(dir: &Path) -> Result<Value> {
    let (mut installed, mut unchanged) = (Vec::new(), Vec::new());
    let mut conflict = false;
    for (name, text) in SKILLS {
        match write(&dir.join(name), text) {
            Ok(true) => installed.push(name),
            Ok(false) => unchanged.push(name),
            Err(Error::SkillConflict) => conflict = true,
            Err(error) => return Err(error),
        }
    }
    match conflict {
        true => Err(Error::SkillConflict),
        false => Ok(json!({ "installed": installed, "unchanged": unchanged })),
    }
}

/// Whether the skill was written. It was there already otherwise.
fn write(folder: &Path, text: &str) -> Result<bool> {
    let path = folder.join("SKILL.md");
    match std::fs::read(&path) {
        Ok(there) if there == text.as_bytes() => return Ok(false),
        Ok(_) => return Err(Error::SkillConflict),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    std::fs::create_dir_all(folder)?;
    // Complete or not there at all: half a skill would look edited later.
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    let readable = std::fs::Permissions::from_mode(0o644);
    file.as_file().set_permissions(readable)?;
    file.persist_noclobber(&path)
        .map_err(|error| match error.error.kind() {
            std::io::ErrorKind::AlreadyExists => Error::SkillConflict,
            kind => Error::Io(kind),
        })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skill_is_installed_once_and_an_edited_one_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let skills = dir.path().join("skills");
        let all = json!(["akasha", "akasha-task"]);
        assert_eq!(install(&skills).unwrap()["installed"], all);
        assert_eq!(install(&skills).unwrap()["unchanged"], all);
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
