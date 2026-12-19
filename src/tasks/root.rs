use super::error::{Result, TaskError};
use std::path::{Path, PathBuf};

/// The directory the tasks are kept in, as the environment names it.
pub fn directory() -> Result<PathBuf> {
    let root = match std::env::var_os("AKASHA_DATA") {
        Some(root) => {
            let root = PathBuf::from(root);
            if !root.is_absolute() {
                return Err(TaskError::Configuration(
                    "AKASHA_DATA must be an absolute directory",
                ));
            }
            root
        }
        None => std::env::home_dir()
            .filter(|home| home.is_absolute())
            .ok_or(TaskError::Configuration("there is no home directory"))?
            .join(".local/share/akasha"),
    };
    Ok(root.join("task"))
}

/// Creates the directory for this account alone, or closes it to others.
pub(crate) fn make_private(path: &Path) -> Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::metadata(path)?.permissions().mode() & 0o077 != 0 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}
