use std::path::Path;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: String, source: std::io::Error },
    #[error("another SaveDock operation is using the backup folder")]
    Busy,
    #[error("no save files were found for {0}")]
    NoSaves(String),
    #[error("the file kept changing during the backup: {0}")]
    FileChanging(String),
    #[error("the backup version {0} does not exist")]
    UnknownVersion(String),
    #[error("there is no restore to undo for {0}")]
    NothingToUndo(String),
    #[error("the backup is damaged: {0}")]
    Damaged(String),
    #[error("unsafe or unsupported path: {0}")]
    BadPath(String),
    #[error("unsupported registry data: {0}")]
    Registry(String),
    #[error("{cause}; these changes could not be rolled back: {failures}")]
    RollbackFailed { cause: Box<Error>, failures: String },
}

/// Attaches the affected path to an I/O error.
pub(crate) trait At<T> {
    fn at(self, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> At<T> for std::io::Result<T> {
    fn at(self, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.as_ref().display().to_string(), source })
    }
}
