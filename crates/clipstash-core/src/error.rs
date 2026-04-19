use std::io;

#[derive(Debug)]
pub enum ClipstashError {
    Io(io::Error),
    Database(rusqlite::Error),
    Ipc(String),
    Clipboard(String),
    SerdeJson(serde_json::Error),
}

impl std::fmt::Display for ClipstashError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "IO error: {e}"),
            Self::Database(e) => write!(f, "Database error: {e}"),
            Self::Ipc(msg) => write!(f, "IPC error: {msg}"),
            Self::Clipboard(msg) => write!(f, "Clipboard error: {msg}"),
            Self::SerdeJson(e) => write!(f, "JSON error: {e}"),
        }
    }
}

impl std::error::Error for ClipstashError {}

impl From<io::Error> for ClipstashError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<rusqlite::Error> for ClipstashError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e)
    }
}

impl From<serde_json::Error> for ClipstashError {
    fn from(e: serde_json::Error) -> Self {
        Self::SerdeJson(e)
    }
}
