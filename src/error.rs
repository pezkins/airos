use std::path::PathBuf;

#[allow(dead_code)]
#[derive(Debug, thiserror::Error)]
pub enum AirosError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("PTY error: {0}")]
    Pty(String),

    #[error("Failed to spawn process: {0}")]
    Spawn(String),

    #[error("Session not found: {0}")]
    SessionNotFound(usize),

    #[error("File watch error for {path}: {source}")]
    FileWatch {
        path: PathBuf,
        source: notify::Error,
    },

    #[error("Terminal error: {0}")]
    Terminal(String),
}

impl From<notify::Error> for AirosError {
    fn from(e: notify::Error) -> Self {
        AirosError::FileWatch {
            path: PathBuf::new(),
            source: e,
        }
    }
}

#[allow(dead_code)]
pub type Result<T> = std::result::Result<T, AirosError>;
