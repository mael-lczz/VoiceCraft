//! Backup and restore of all VoiceCraft data in one `.voicecraft` file (a zip archive).
//!
//! The archive holds `manifest.json`, `voicecraft.sqlite` (a consistent copy made with SQLite's
//! online backup API) and `settings.json`. Speech models, failed-dictation audio, meeting audio and API keys
//! (kept in the Keychain) are not included.

use crate::{AppPaths, MIGRATIONS, Storage, StorageError, now_ms};
use rusqlite::{Connection, OpenFlags, backup::Backup};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

/// Version of the archive layout written by this build.
pub const BACKUP_FORMAT_VERSION: u32 = 1;
const APP_NAME: &str = "VoiceCraft";
const MANIFEST: &str = "manifest.json";
const DATABASE: &str = "voicecraft.sqlite";
const SETTINGS: &str = "settings.json";
/// A manifest is a few hundred bytes; refuse anything absurd.
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// What a backup file contains (the content of its manifest).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupInfo {
    /// Layout version of the archive.
    pub format_version: u32,
    /// Always "VoiceCraft".
    pub app: String,
    /// Creation time, Unix milliseconds.
    pub created_at: i64,
    /// Database schema version of the backup.
    pub schema_version: u32,
    /// Number of meetings stored.
    pub meetings: u64,
    /// Number of history entries stored.
    pub history: u64,
}

fn invalid(msg: impl std::fmt::Display) -> StorageError {
    StorageError::InvalidData(format!("backup: {msg}"))
}

fn zip_err(e: zip::result::ZipError) -> StorageError {
    match e {
        zip::result::ZipError::Io(io) => StorageError::Io(io),
        other => invalid(other),
    }
}

fn count(conn: &Connection, table: &str) -> Result<u64, StorageError> {
    let n: i64 = conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
    Ok(u64::try_from(n).unwrap_or(0))
}

/// Copies a database to `dest` with the online backup API (safe while it is in use).
fn copy_database(src: &Connection, dest: &Path) -> Result<(), StorageError> {
    let mut dst = Connection::open(dest)?;
    let backup = Backup::new(src, &mut dst)?;
    backup.run_to_completion(256, Duration::from_millis(5), None)?;
    Ok(())
}

/// Writes every VoiceCraft data file into the archive `dest`.
pub fn create_backup(
    storage: &Storage,
    paths: &AppPaths,
    dest: &Path,
) -> Result<BackupInfo, StorageError> {
    std::fs::create_dir_all(paths.root())?;
    let tmp_db = paths.root().join("backup-tmp.sqlite");
    let result = write_archive(storage, paths, dest, &tmp_db);
    let _ = std::fs::remove_file(&tmp_db);
    if result.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    result
}

fn write_archive(
    storage: &Storage,
    paths: &AppPaths,
    dest: &Path,
    tmp_db: &Path,
) -> Result<BackupInfo, StorageError> {
    let _ = std::fs::remove_file(tmp_db);
    let info = {
        let conn = storage.conn()?;
        copy_database(&conn, tmp_db)?;
        BackupInfo {
            format_version: BACKUP_FORMAT_VERSION,
            app: APP_NAME.to_owned(),
            created_at: now_ms(),
            schema_version: schema_version(&conn)?,
            meetings: count(&conn, "meetings")?,
            history: count(&conn, "history")?,
        }
    };
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(File::create(dest)?);
    zip.start_file(MANIFEST, options).map_err(zip_err)?;
    zip.write_all(&serde_json::to_vec_pretty(&info)?)?;
    zip.start_file(DATABASE, options).map_err(zip_err)?;
    std::io::copy(&mut File::open(tmp_db)?, &mut zip)?;
    if let Ok(mut settings) = File::open(paths.settings()) {
        zip.start_file(SETTINGS, options).map_err(zip_err)?;
        std::io::copy(&mut settings, &mut zip)?;
    }
    zip.finish().map_err(zip_err)?.sync_all()?;
    Ok(info)
}

fn schema_version(conn: &Connection) -> Result<u32, StorageError> {
    let v: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(u32::try_from(v).unwrap_or(0))
}

fn open_archive(src: &Path) -> Result<ZipArchive<File>, StorageError> {
    ZipArchive::new(File::open(src)?).map_err(zip_err)
}

fn read_info(archive: &mut ZipArchive<File>) -> Result<BackupInfo, StorageError> {
    let mut text = String::new();
    {
        let entry = archive.by_name(MANIFEST).map_err(zip_err)?;
        entry.take(MAX_MANIFEST_BYTES).read_to_string(&mut text)?;
    }
    let info: BackupInfo = serde_json::from_str(&text)?;
    if info.app != APP_NAME || info.format_version != BACKUP_FORMAT_VERSION {
        return Err(invalid(format!(
            "unsupported file ({} format {})",
            info.app, info.format_version
        )));
    }
    let supported = u32::try_from(MIGRATIONS.len()).unwrap_or(u32::MAX);
    if info.schema_version > supported {
        return Err(StorageError::NewerSchema {
            found: info.schema_version,
            supported,
        });
    }
    archive.by_name(DATABASE).map_err(zip_err)?;
    Ok(info)
}

/// Reads and validates a backup file without changing anything.
pub fn inspect_backup(src: &Path) -> Result<BackupInfo, StorageError> {
    read_info(&mut open_archive(src)?)
}

/// Extracts one archive entry to `dest`.
fn extract(archive: &mut ZipArchive<File>, name: &str, dest: &Path) -> Result<(), StorageError> {
    let mut entry = archive.by_name(name).map_err(zip_err)?;
    let mut file = File::create(dest)?;
    std::io::copy(&mut entry, &mut file)?;
    file.sync_all()?;
    Ok(())
}

/// Replaces the current database and settings with those of the backup `src`.
///
/// The current data is first copied into `paths.backups()` (`before-restore-<ms>.sqlite` and
/// `.json`). Call this only when the app relaunches right after, and never while a [`Storage`]
/// on the same folder may still write: its open connection would keep the replaced file.
/// Schema migrations of older backups run at the next launch.
pub fn restore_backup(paths: &AppPaths, src: &Path) -> Result<(), StorageError> {
    let mut archive = open_archive(src)?;
    let info = read_info(&mut archive)?;
    std::fs::create_dir_all(paths.root())?;
    std::fs::create_dir_all(paths.backups())?;

    // Extract and check the new files first, so a bad archive leaves everything untouched.
    let tmp_db = paths.root().join("voicecraft.sqlite.restore-tmp");
    let tmp_settings = paths.root().join("settings.json.restore-tmp");
    let _ = std::fs::remove_file(&tmp_settings);
    let prepared = prepare(&mut archive, &info, &tmp_db, &tmp_settings);
    let has_settings = match prepared {
        Ok(has) => has,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_db);
            let _ = std::fs::remove_file(&tmp_settings);
            return Err(e);
        }
    };

    // Safety copy of what is about to be replaced.
    let stamp = now_ms();
    if paths.db().exists() {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
        let current = Connection::open_with_flags(paths.db(), flags)?;
        copy_database(
            &current,
            &paths
                .backups()
                .join(format!("before-restore-{stamp}.sqlite")),
        )?;
    }
    if paths.settings().exists() {
        std::fs::copy(
            paths.settings(),
            paths.backups().join(format!("before-restore-{stamp}.json")),
        )?;
    }

    for suffix in ["-wal", "-shm"] {
        let side = paths.root().join(format!("{DATABASE}{suffix}"));
        match std::fs::remove_file(side) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    std::fs::rename(&tmp_db, paths.db())?;
    if has_settings {
        std::fs::rename(&tmp_settings, paths.settings())?;
    }
    Ok(())
}

/// Extracts the database (and settings, when present) to temp files and checks the database.
fn prepare(
    archive: &mut ZipArchive<File>,
    info: &BackupInfo,
    tmp_db: &Path,
    tmp_settings: &Path,
) -> Result<bool, StorageError> {
    extract(archive, DATABASE, tmp_db)?;
    {
        let conn = Connection::open_with_flags(tmp_db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let check: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let version = u32::try_from(version).unwrap_or(0);
        let supported = u32::try_from(MIGRATIONS.len()).unwrap_or(u32::MAX);
        if check != "ok" || version != info.schema_version {
            return Err(invalid("the database is damaged"));
        }
        if version > supported {
            return Err(StorageError::NewerSchema {
                found: version,
                supported,
            });
        }
    }
    if archive.by_name(SETTINGS).is_ok() {
        extract(archive, SETTINGS, tmp_settings)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Copies of each kind kept in the safety-copy folder, whatever their age.
const KEEP_PER_KIND: usize = 3;
/// Older copies than that go, once there are more than [`KEEP_PER_KIND`] of their kind.
const KEEP_DAYS: u64 = 30;

/// Clears out the safety-copy folder (`paths.backups()`): the copies made before a database
/// or settings upgrade, before a restore, or of a damaged settings file. For each kind of copy
/// the three newest stay, and the others too while they are less than 30 days old. Returns how
/// many files were deleted. Backups the user made elsewhere are never touched.
pub fn prune_safety_copies(paths: &AppPaths) -> usize {
    prune_safety_copies_at(paths, now_ms())
}

fn prune_safety_copies_at(paths: &AppPaths, now: i64) -> usize {
    use std::collections::HashMap;
    let Ok(entries) = std::fs::read_dir(paths.backups()) else {
        return 0;
    };
    // "voicecraft-v2-1795888378727.sqlite" → kind ("voicecraft", "sqlite"), time 1795888378727.
    let mut kinds: HashMap<(String, String), Vec<(i64, std::path::PathBuf)>> = HashMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        let Some((name, stamp)) = stem.rsplit_once('-') else {
            continue;
        };
        let Ok(stamp) = stamp.parse::<i64>() else {
            continue;
        };
        let kind = match name.rsplit_once("-v") {
            Some((base, version)) if version.chars().all(|c| c.is_ascii_digit()) => base,
            _ => name,
        };
        kinds
            .entry((kind.to_owned(), ext.to_owned()))
            .or_default()
            .push((stamp, path));
    }
    let limit = now.saturating_sub(i64::try_from(KEEP_DAYS * 86_400_000).unwrap_or(i64::MAX));
    let mut removed = 0;
    for mut copies in kinds.into_values() {
        copies.sort_by_key(|c| std::cmp::Reverse(c.0));
        for (stamp, path) in copies.into_iter().skip(KEEP_PER_KIND) {
            if stamp < limit && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewHistoryEntry;

    #[test]
    fn old_safety_copies_go_and_the_newest_stay() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        paths.ensure_dirs().expect("dirs");
        let day = 86_400_000_i64;
        let now = 1_800_000_000_000_i64;
        let names = [
            // Five database copies of different versions, two of them recent.
            format!("voicecraft-v1-{}.sqlite", now - 200 * day),
            format!("voicecraft-v2-{}.sqlite", now - 100 * day),
            format!("voicecraft-v3-{}.sqlite", now - 90 * day),
            format!("voicecraft-v4-{}.sqlite", now - 10 * day),
            format!("voicecraft-v5-{}.sqlite", now - day),
            // One old settings copy: alone of its kind, it stays.
            format!("settings-corrupt-{}.json", now - 400 * day),
            "notes.txt".to_owned(),
        ];
        for name in &names {
            std::fs::write(paths.backups().join(name), b"x").expect("write");
        }
        assert_eq!(prune_safety_copies_at(&paths, now), 2);
        let left = |name: &str| paths.backups().join(name).exists();
        assert!(!left(&names[0]) && !left(&names[1]));
        assert!(names[2..].iter().all(|n| left(n)));
    }

    fn populated() -> (tempfile::TempDir, AppPaths, Storage) {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path().join("src"));
        paths.ensure_dirs().expect("dirs");
        let storage = Storage::open(&paths).expect("open");
        storage
            .add_history(NewHistoryEntry {
                text: "hello backup".into(),
                raw_text: "hello backup".into(),
                created_at_ms: 1_000,
                engine: "test".into(),
                language: None,
                duration_ms: 1,
                target_app: None,
                pasted: false,
                audio_path: None,
            })
            .expect("add");
        std::fs::write(paths.settings(), br#"{"marker":true}"#).expect("settings");
        (tmp, paths, storage)
    }

    #[test]
    fn round_trip() {
        let (tmp, paths, storage) = populated();
        let file = tmp.path().join("b.voicecraft");
        let info = create_backup(&storage, &paths, &file).expect("create");
        assert_eq!(info.history, 1);
        assert_eq!(info.meetings, 0);
        assert_eq!(inspect_backup(&file).expect("inspect"), info);

        let other = AppPaths::new(tmp.path().join("dst"));
        other.ensure_dirs().expect("dirs");
        drop(Storage::open(&other).expect("old db"));
        std::fs::write(other.settings(), b"old").expect("old settings");
        restore_backup(&other, &file).expect("restore");

        let restored = Storage::open(&other).expect("reopen");
        let rows = restored.list_history(None, 10, 0).expect("list");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].text, "hello backup");
        assert_eq!(
            std::fs::read(other.settings()).expect("settings"),
            br#"{"marker":true}"#
        );
        let kept: Vec<_> = std::fs::read_dir(other.backups())
            .expect("dir")
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("before-restore-"))
            .collect();
        assert_eq!(kept.len(), 2, "{kept:?}");
    }

    #[test]
    fn refuses_corrupted_zip() {
        let tmp = tempfile::tempdir().expect("tmp");
        let file = tmp.path().join("bad.voicecraft");
        std::fs::write(&file, b"this is not a zip").expect("write");
        assert!(inspect_backup(&file).is_err());
        let paths = AppPaths::new(tmp.path().join("data"));
        assert!(restore_backup(&paths, &file).is_err());
        assert!(!paths.db().exists());
    }

    fn rewrite_manifest(from: &Path, to: &Path, edit: impl Fn(&mut BackupInfo)) {
        let mut archive = open_archive(from).expect("open");
        let mut info = read_info(&mut archive).expect("info");
        edit(&mut info);
        let mut db = Vec::new();
        archive
            .by_name(DATABASE)
            .expect("db")
            .read_to_end(&mut db)
            .expect("read");
        let options = SimpleFileOptions::default();
        let mut zip = ZipWriter::new(File::create(to).expect("create"));
        zip.start_file(MANIFEST, options).expect("m");
        zip.write_all(&serde_json::to_vec(&info).expect("json"))
            .expect("w");
        zip.start_file(DATABASE, options).expect("d");
        zip.write_all(&db).expect("w");
        zip.finish().expect("finish");
    }

    #[test]
    fn refuses_newer_schema_and_unknown_format() {
        let (tmp, paths, storage) = populated();
        let file = tmp.path().join("b.voicecraft");
        create_backup(&storage, &paths, &file).expect("create");

        let newer = tmp.path().join("newer.voicecraft");
        rewrite_manifest(&file, &newer, |i| i.schema_version += 1);
        assert!(matches!(
            inspect_backup(&newer),
            Err(StorageError::NewerSchema { .. })
        ));

        let future = tmp.path().join("future.voicecraft");
        rewrite_manifest(&file, &future, |i| i.format_version = 2);
        assert!(matches!(
            inspect_backup(&future),
            Err(StorageError::InvalidData(_))
        ));
        let target = AppPaths::new(tmp.path().join("t"));
        assert!(restore_backup(&target, &future).is_err());
    }
}
