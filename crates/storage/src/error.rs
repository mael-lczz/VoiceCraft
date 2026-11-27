//! Storage errors.

use cv_domain::{MeetingId, PromptId};

/// Everything that can go wrong in this crate.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// The HOME environment variable is not set.
    #[error("the HOME environment variable is not set")]
    HomeMissing,
    /// File system error.
    #[error("file system error: {0}")]
    Io(#[from] std::io::Error),
    /// SQLite error.
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// JSON error.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// The connection mutex was poisoned by a panic in another thread.
    #[error("the database lock is poisoned")]
    Poisoned,
    /// The data was written by a newer version of the app.
    #[error("data schema version {found} is newer than the supported version {supported}")]
    NewerSchema {
        /// Version found on disk.
        found: u32,
        /// Highest version this build knows.
        supported: u32,
    },
    /// A stored value could not be interpreted.
    #[error("invalid stored data: {0}")]
    InvalidData(String),
    /// A row does not exist.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// The vocabulary already holds the maximum number of entries.
    #[error("the vocabulary is full")]
    VocabularyFull,
    /// The vocabulary phrase is empty.
    #[error("the phrase is empty")]
    EmptyPhrase,
    /// The vocabulary phrase already exists (case-insensitive).
    #[error("the phrase already exists")]
    DuplicatePhrase,
    /// A merge needs at least two distinct meetings.
    #[error("a merge needs at least two meetings")]
    NotEnoughMeetings,
    /// A meeting id does not exist.
    #[error("meeting {0} not found")]
    MeetingNotFound(MeetingId),
    /// Default prompts cannot be deleted.
    #[error("prompt {0} is a default prompt and cannot be deleted")]
    CannotDeleteDefault(PromptId),
}
