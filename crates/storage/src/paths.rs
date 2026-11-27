//! Location of every file the app owns.

use crate::StorageError;
use cv_domain::MeetingId;
use std::path::{Path, PathBuf};

/// Paths inside the data folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    /// `$HOME/Library/Application Support/CraftVoice`.
    pub fn default_root() -> Result<Self, StorageError> {
        let home = std::env::var_os("HOME").ok_or(StorageError::HomeMissing)?;
        if home.is_empty() {
            return Err(StorageError::HomeMissing);
        }
        Ok(Self::new(
            PathBuf::from(home).join("Library/Application Support/CraftVoice"),
        ))
    }

    /// Uses an arbitrary root (tests).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The data folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// SQLite database file.
    pub fn db(&self) -> PathBuf {
        self.root.join("craftvoice.sqlite")
    }

    /// Settings file.
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// Downloaded models folder.
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }

    /// Backups folder.
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    /// Temporary audio folder of one meeting (D20).
    pub fn meeting_audio(&self, id: MeetingId) -> PathBuf {
        self.root.join("meeting-audio").join(id.to_string())
    }

    /// Creates the root, models and backups folders.
    pub fn ensure_dirs(&self) -> Result<(), StorageError> {
        std::fs::create_dir_all(&self.root)?;
        std::fs::create_dir_all(self.models())?;
        std::fs::create_dir_all(self.backups())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_and_ensure_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let p = AppPaths::new(tmp.path().join("CraftVoice"));
        p.ensure_dirs().unwrap();
        assert!(p.models().is_dir() && p.backups().is_dir());
        assert!(p.db().ends_with("craftvoice.sqlite"));
        assert!(p.settings().ends_with("settings.json"));
        assert!(p.meeting_audio(MeetingId(5)).ends_with("meeting-audio/5"));
    }

    #[test]
    fn default_root_uses_home() {
        if let Ok(p) = AppPaths::default_root() {
            assert!(p.root().ends_with("Library/Application Support/CraftVoice"));
        }
    }
}
