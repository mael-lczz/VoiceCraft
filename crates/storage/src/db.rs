//! Connection handling and migrations.

use crate::{AppPaths, StorageError, now_ms};
use rusqlite::Connection;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

const MIGRATION_1: &str = "
CREATE TABLE history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at INTEGER NOT NULL,
    text TEXT NOT NULL,
    raw_text TEXT NOT NULL,
    engine TEXT NOT NULL,
    language TEXT,
    duration_ms INTEGER NOT NULL,
    target_app TEXT,
    pasted INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_history_created_at ON history(created_at);

CREATE TABLE prompts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    body TEXT NOT NULL,
    preset_key TEXT,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE UNIQUE INDEX idx_prompts_preset_key ON prompts(preset_key) WHERE preset_key IS NOT NULL;
CREATE INDEX idx_prompts_kind ON prompts(kind);

CREATE TABLE meetings (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    title TEXT NOT NULL,
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    status TEXT NOT NULL,
    my_notes TEXT NOT NULL DEFAULT '',
    summary TEXT,
    summary_prompt_id INTEGER REFERENCES prompts(id) ON DELETE SET NULL,
    summary_language TEXT,
    merged_from TEXT NOT NULL DEFAULT '[]'
);
CREATE INDEX idx_meetings_started_at ON meetings(started_at);

CREATE TABLE meeting_segments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    start_ms INTEGER NOT NULL,
    end_ms INTEGER NOT NULL,
    text TEXT NOT NULL
);
CREATE INDEX idx_segments_meeting ON meeting_segments(meeting_id, start_ms);

CREATE TABLE vocabulary (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    phrase TEXT NOT NULL,
    replacement TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
";

/// Version 2: questions and answers of the meeting chat.
const MIGRATION_2: &str = "
CREATE TABLE meeting_chat (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    from_user INTEGER NOT NULL,
    text TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_chat_meeting ON meeting_chat(meeting_id, id);
";

/// Version 3: questions asked about all meetings at once.
const MIGRATION_3: &str = "
CREATE TABLE global_chat (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    from_user INTEGER NOT NULL,
    text TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
";

/// Version 4: audio kept for dictations that could not be transcribed.
const MIGRATION_4: &str = "ALTER TABLE history ADD COLUMN audio_path TEXT;";

/// Version 5: speaker of each "them" segment and the names given to speakers.
const MIGRATION_5: &str = "
ALTER TABLE meeting_segments ADD COLUMN speaker INTEGER;
CREATE TABLE meeting_speakers (
    meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    speaker    INTEGER NOT NULL,
    name       TEXT NOT NULL,
    PRIMARY KEY (meeting_id, speaker)
);
";

/// Version 6: figures kept from deleted dictations and meetings, and statistics resets.
const MIGRATION_6: &str = "
CREATE TABLE stats_archive (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    at INTEGER NOT NULL,
    ended_at INTEGER,
    words INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    target_app TEXT,
    language TEXT
);
CREATE INDEX idx_stats_archive_kind ON stats_archive(kind, at);
";

/// Version 7: folders of meetings, moments marked important, why a summary could not be
/// written.
const MIGRATION_7: &str = "
CREATE TABLE meeting_folders (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
ALTER TABLE meetings ADD COLUMN folder_id INTEGER REFERENCES meeting_folders(id) ON DELETE SET NULL;
CREATE INDEX idx_meetings_folder ON meetings(folder_id);
ALTER TABLE meetings ADD COLUMN summary_error TEXT;
CREATE TABLE meeting_marks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    meeting_id INTEGER NOT NULL REFERENCES meetings(id) ON DELETE CASCADE,
    at_ms INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX idx_marks_meeting ON meeting_marks(meeting_id, at_ms);
";

/// Ordered SQL migrations; migration `n` (1-based) brings the schema to version `n`.
pub const MIGRATIONS: &[&str] = &[
    MIGRATION_1,
    MIGRATION_2,
    MIGRATION_3,
    MIGRATION_4,
    MIGRATION_5,
    MIGRATION_6,
    MIGRATION_7,
];

/// Handle to the database, shared through `Arc<Storage>`.
#[derive(Debug)]
pub struct Storage {
    conn: Mutex<Connection>,
}

impl Storage {
    /// Opens (and migrates) the database in the data folder.
    pub fn open(paths: &AppPaths) -> Result<Self, StorageError> {
        Self::open_with_migrations(paths, MIGRATIONS)
    }

    /// Like [`Storage::open`] with an explicit migration list (tests).
    pub fn open_with_migrations(
        paths: &AppPaths,
        migrations: &[&str],
    ) -> Result<Self, StorageError> {
        paths.ensure_dirs()?;
        let mut conn = Connection::open(paths.db())?;
        migrate(&mut conn, migrations, &paths.backups())?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Opens the database of a running VoiceCraft for reading only (another process, such as
    /// the MCP server): no migration, no folder created, and SQLite refuses every write.
    pub fn open_query_only(paths: &AppPaths) -> Result<Self, StorageError> {
        if !paths.db().is_file() {
            return Err(StorageError::InvalidData("no database yet".into()));
        }
        let conn = Connection::open(paths.db())?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "query_only", true)?;
        let found = user_version(&conn)?;
        let supported = u32::try_from(MIGRATIONS.len()).unwrap_or(u32::MAX);
        if found != supported {
            return Err(StorageError::NewerSchema { found, supported });
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Locks the connection.
    pub(crate) fn conn(&self) -> Result<MutexGuard<'_, Connection>, StorageError> {
        self.conn.lock().map_err(|_| StorageError::Poisoned)
    }

    /// Current schema version (`PRAGMA user_version`).
    pub fn schema_version(&self) -> Result<u32, StorageError> {
        let conn = self.conn()?;
        user_version(&conn)
    }
}

fn user_version(conn: &Connection) -> Result<u32, StorageError> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    u32::try_from(v).map_err(|_| StorageError::InvalidData(format!("user_version {v}")))
}

fn migrate(conn: &mut Connection, migrations: &[&str], backups: &Path) -> Result<(), StorageError> {
    let current = user_version(conn)?;
    let target = u32::try_from(migrations.len()).unwrap_or(u32::MAX);
    if current > target {
        return Err(StorageError::NewerSchema {
            found: current,
            supported: target,
        });
    }
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    if current == target {
        return Ok(());
    }
    if current > 0 {
        let dest = backups.join(format!("voicecraft-v{current}-{}.sqlite", now_ms()));
        let dest = dest
            .to_str()
            .ok_or_else(|| StorageError::InvalidData("non UTF-8 backup path".into()))?;
        conn.execute("VACUUM INTO ?1", [dest])?;
    }
    for (index, sql) in migrations.iter().enumerate().skip(current as usize) {
        let version = i64::try_from(index + 1).unwrap_or(i64::MAX);
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_only_storage_reads_and_never_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        assert!(Storage::open_query_only(&paths).is_err());
        let rw = Storage::open(&paths).unwrap();
        rw.add_vocab("a", "b").unwrap();
        let ro = Storage::open_query_only(&paths).unwrap();
        assert_eq!(ro.list_vocab().unwrap().len(), 1);
        assert!(ro.add_vocab("c", "d").is_err());
        assert_eq!(rw.list_vocab().unwrap().len(), 1);
    }

    /// The real migrations plus one more.
    fn plus(extra: &'static str) -> Vec<&'static str> {
        let mut v = MIGRATIONS.to_vec();
        v.push(extra);
        v
    }

    fn backups(paths: &AppPaths) -> Vec<String> {
        std::fs::read_dir(paths.backups())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn storage_is_send_sync() {
        fn check<T: Send + Sync>() {}
        check::<Storage>();
    }

    #[test]
    fn fresh_db_is_current_without_backup() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        let s = Storage::open(&paths).unwrap();
        assert_eq!(s.schema_version().unwrap() as usize, MIGRATIONS.len());
        assert!(backups(&paths).is_empty());
        let c = s.conn().unwrap();
        let fk: i64 = c
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        let mode: String = c
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn reopen_same_version_does_not_back_up() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        drop(Storage::open(&paths).unwrap());
        drop(Storage::open(&paths).unwrap());
        assert!(backups(&paths).is_empty());
    }

    #[test]
    fn migration_backs_up_and_preserves_data() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        let s = Storage::open(&paths).unwrap();
        s.conn()
            .unwrap()
            .execute(
                "INSERT INTO vocabulary (phrase, replacement, created_at) VALUES ('a','b',1)",
                [],
            )
            .unwrap();
        drop(s);

        let extra = plus("ALTER TABLE vocabulary ADD COLUMN note TEXT;");
        let s = Storage::open_with_migrations(&paths, &extra).unwrap();
        let current = MIGRATIONS.len() as u32;
        assert_eq!(s.schema_version().unwrap(), current + 1);
        let n: i64 = s
            .conn()
            .unwrap()
            .query_row("SELECT count(*) FROM vocabulary", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);

        let files = backups(&paths);
        assert_eq!(files.len(), 1);
        let prefix = format!("voicecraft-v{current}-");
        assert!(files[0].starts_with(&prefix) && files[0].ends_with(".sqlite"));
        let old = Connection::open(paths.backups().join(&files[0])).unwrap();
        assert_eq!(user_version(&old).unwrap(), current);
        let n: i64 = old
            .query_row("SELECT count(*) FROM vocabulary", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn failed_migration_rolls_back() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        drop(Storage::open(&paths).unwrap());
        let bad = plus("CREATE TABLE t (x); THIS IS NOT SQL;");
        assert!(Storage::open_with_migrations(&paths, &bad).is_err());
        let s = Storage::open(&paths).unwrap();
        assert_eq!(s.schema_version().unwrap() as usize, MIGRATIONS.len());
        let n: i64 = s
            .conn()
            .unwrap()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 't'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn newer_version_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        let extra = plus("CREATE TABLE t (x);");
        drop(Storage::open_with_migrations(&paths, &extra).unwrap());
        let err = Storage::open(&paths).unwrap_err();
        let current = MIGRATIONS.len() as u32;
        assert!(matches!(
            err,
            StorageError::NewerSchema { found, supported }
                if found == current + 1 && supported == current
        ));
        assert!(backups(&paths).is_empty());
    }
}
