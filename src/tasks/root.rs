use super::error::{Result, TaskError};
use std::path::{Path, PathBuf};

/// The directory the tasks are kept in, as the environment names it.
pub fn directory() -> Result<PathBuf> {
    let root = crate::places::directory()
        .map_err(|_| TaskError::Configuration("AKASHA_DIR must be an absolute directory"))?;
    Ok(crate::places::tasks(&root))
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
