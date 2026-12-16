//! cv-storage: data folder layout, SQLite storage with migrations, and the settings file.
#![forbid(unsafe_code)]

mod backup;
mod chat;
mod db;
pub mod diagnostic;
mod error;
mod folders;
mod history;
mod marks;
mod meeting_audio;
mod meetings;
mod paths;
mod prompts;
mod search;
mod settings_file;
mod stats;
mod vocabulary;

pub use backup::{
    BACKUP_FORMAT_VERSION, BackupInfo, create_backup, inspect_backup, prune_safety_copies,
    restore_backup,
};
pub use chat::ChatMessage;
pub use db::{MIGRATIONS, Storage};
pub use error::StorageError;
pub use folders::Folder;
pub use history::{HistoryEntry, NewHistoryEntry};
pub use marks::{MARK_AFTER_MS, MARK_BEFORE_MS, Mark};
pub mod audio {
    //! Meeting recordings kept on disk.
    pub use crate::meeting_audio::*;
}
pub use meetings::{Meeting, MeetingStatus, NewMeeting, NewSegment, Segment, SegmentSource};
pub use paths::AppPaths;
pub use prompts::{Prompt, PromptKind};
pub use search::{HitKind, SearchHit, snippet};
pub use settings_file::{load_settings, peek_settings, save_settings};
pub use stats::{DictationStat, MeetingStat, count_words};
pub use vocabulary::{MAX_VOCABULARY, VocabEntry};

/// Current wall-clock time in Unix milliseconds (0 if the clock is before 1970).
pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Escapes `%`, `_` and `\` and wraps the text for a `LIKE ... ESCAPE '\'` search.
pub(crate) fn like_pattern(query: &str) -> String {
    let mut out = String::with_capacity(query.len() + 2);
    out.push('%');
    for c in query.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

#[cfg(test)]
pub(crate) fn test_store() -> (tempfile::TempDir, Storage) {
    let tmp = tempfile::tempdir().unwrap();
    let s = Storage::open(&AppPaths::new(tmp.path())).unwrap();
    (tmp, s)
}
