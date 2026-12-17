use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

/// Errors are written for the user (Spanish UI, RF-10). They never include
/// the contents of configuration files (RS-06).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("no existe: {0}")]
    NotFound(PathBuf),
    #[error("ya existe otra skill en {0}; no se sobrescribe")]
    Conflict(PathBuf),
    #[error("{path}: formato no reconocido ({reason}); el harness queda en solo lectura")]
    Format { path: PathBuf, reason: String },
    #[error("{0}")]
    Message(String),
}

impl Error {
    pub fn io(path: &Path, source: std::io::Error) -> Self {
        Error::Io { path: path.to_path_buf(), source }
    }
    pub fn format(path: &Path, reason: impl Into<String>) -> Self {
        Error::Format { path: path.to_path_buf(), reason: reason.into() }
    }
}
