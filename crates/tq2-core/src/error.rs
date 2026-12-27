use std::path::PathBuf;
use thiserror::Error;

pub type Tq2Result<T> = Result<T, Tq2Error>;

#[derive(Debug, Error)]
pub enum Tq2Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Invalid GVAS file: {0}")]
    InvalidGvas(String),

    #[error("Unexpected EOF at offset {offset} (needed {needed} bytes, remaining {remaining})")]
    UnexpectedEof {
        offset: usize,
        needed: usize,
        remaining: usize,
    },

    #[error("Missing GrimSave section: {0}")]
    MissingSection(String),

    #[error("Missing property: {0}")]
    MissingProperty(String),

    #[error("Titan Quest II is currently running ({process}). Close the game before modifying save files.")]
    GameIsRunning { process: String },

    #[error("Save file changed outside the toolkit: {path}. Reload before applying changes.")]
    SourceModifiedExternally { path: PathBuf },

    #[error("Invalid character name: {0}")]
    InvalidCharacterName(String),

    #[error("A character save with that name already exists: {0}")]
    CharacterAlreadyExists(String),

    #[error("Character not found: {0}")]
    CharacterNotFound(String),

    #[error("Backup not found: {0}")]
    BackupNotFound(String),

    #[error("Validation error: {0}")]
    Validation(String),
}
