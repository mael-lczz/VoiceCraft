//! Location of every file the app owns.

use crate::StorageError;
use cv_domain::MeetingId;
use std::path::{Path, PathBuf};

/// Paths inside the data folder.
/// Folder and database names used before the rename to VoiceCraft.
const LEGACY_DIR: &str = "CraftVoice";
const LEGACY_DB_STEM: &str = "craftvoice";
const CURRENT_DB_STEM: &str = "voicecraft";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    /// `$HOME/Library/Application Support/VoiceCraft`.
    /// Moves data left by the app's former name (CraftVoice, before 2026-11-28) into the
    /// current folder, once: the folder is renamed and the database file takes the new name.
    /// Does nothing when the current folder already exists.
    pub fn migrate_legacy_root(&self) -> Result<bool, StorageError> {
        let Some(parent) = self.root.parent() else {
            return Ok(false);
        };
        let legacy = parent.join(LEGACY_DIR);
        if self.root.exists() || !legacy.is_dir() {
            return Ok(false);
        }
        std::fs::rename(&legacy, &self.root)?;
        for suffix in ["", "-wal", "-shm"] {
            let old = self.root.join(format!("{LEGACY_DB_STEM}.sqlite{suffix}"));
            if old.exists() {
                let new = self.root.join(format!("{CURRENT_DB_STEM}.sqlite{suffix}"));
                std::fs::rename(old, new)?;
            }
        }
        Ok(true)
    }

    pub fn default_root() -> Result<Self, StorageError> {
        let home = std::env::var_os("HOME").ok_or(StorageError::HomeMissing)?;
        if home.is_empty() {
            return Err(StorageError::HomeMissing);
        }
        Ok(Self::new(
            PathBuf::from(home).join("Library/Application Support/VoiceCraft"),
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
        self.root.join("voicecraft.sqlite")
    }

    /// Settings file.
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// The user's own voice, learnt from their dictations (numbers only, never audio).
    pub fn my_voice(&self) -> PathBuf {
        self.root.join("my-voice.json")
    }

    /// Downloaded models folder.
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }

    /// Backups folder.
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    /// Folder of the recording of one meeting.
    pub fn meeting_audio(&self, id: MeetingId) -> PathBuf {
        self.root.join("meeting-audio").join(id.to_string())
    }

    /// When an AI app last read VoiceCraft through MCP (written by `voicecraft --mcp`).
    pub fn mcp_access(&self) -> PathBuf {
        self.root.join("mcp-last-access.json")
    }

    /// Diagnostic log folder (events and errors, never what was said).
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }

    /// Audio of dictations that could not be transcribed, kept for "Retry".
    pub fn failed_dictations(&self) -> PathBuf {
        self.root.join("failed-dictations")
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
        let p = AppPaths::new(tmp.path().join("VoiceCraft"));
        p.ensure_dirs().unwrap();
        assert!(p.models().is_dir() && p.backups().is_dir());
        assert!(p.db().ends_with("voicecraft.sqlite"));
        assert!(p.settings().ends_with("settings.json"));
        assert!(p.meeting_audio(MeetingId(5)).ends_with("meeting-audio/5"));
    }

    #[test]
    fn default_root_uses_home() {
        if let Ok(p) = AppPaths::default_root() {
            assert!(p.root().ends_with("Library/Application Support/VoiceCraft"));
        }
    }

    #[test]
    fn legacy_folder_is_moved_once() {
        let tmp = tempfile::tempdir().expect("tmp");
        let legacy = tmp.path().join(LEGACY_DIR);
        std::fs::create_dir_all(legacy.join("models")).expect("mkdir");
        std::fs::write(legacy.join("craftvoice.sqlite"), b"db").expect("write");
        std::fs::write(legacy.join("models/marker"), b"m").expect("write");
        let paths = AppPaths::new(tmp.path().join("VoiceCraft"));
        assert!(paths.migrate_legacy_root().expect("migrate"));
        assert_eq!(std::fs::read(paths.db()).expect("db"), b"db");
        assert!(paths.root().join("models/marker").exists());
        assert!(!legacy.exists());
        // Second call: nothing to do.
        assert!(!paths.migrate_legacy_root().expect("again"));
    }
}
