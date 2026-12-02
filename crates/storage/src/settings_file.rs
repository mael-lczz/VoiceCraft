//! `settings.json` loading, migration and atomic saving.

use crate::{AppPaths, StorageError, now_ms};
use cv_domain::{SETTINGS_SCHEMA_VERSION, Settings};
use serde_json::Value;
use std::path::Path;

/// Loads the settings, recovering from a missing, corrupted or old file.
///
/// Missing file: defaults. Corrupted file: moved to `backups/settings-corrupt-{ms}.json`,
/// defaults returned. Older schema: copied to `backups/settings-v{n}-{ms}.json`, migrated and
/// rewritten. A file from a newer app version is refused and left untouched.
/// Reads the settings without ever writing (another process, such as the MCP server, while
/// VoiceCraft runs): a missing or unreadable file gives the defaults.
pub fn peek_settings(paths: &AppPaths) -> Settings {
    std::fs::read(paths.settings())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn load_settings(paths: &AppPaths) -> Result<Settings, StorageError> {
    let file = paths.settings();
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
        Err(e) => return Err(e.into()),
    };
    let Ok(mut value) = serde_json::from_slice::<Value>(&bytes) else {
        return quarantine(paths, &file);
    };
    let Some(object) = value.as_object() else {
        return quarantine(paths, &file);
    };
    let version = match object.get("schema_version") {
        None => 0,
        Some(v) => match v.as_u64().and_then(|n| u32::try_from(n).ok()) {
            Some(n) => n,
            None => return quarantine(paths, &file),
        },
    };
    if version > SETTINGS_SCHEMA_VERSION {
        return Err(StorageError::NewerSchema {
            found: version,
            supported: SETTINGS_SCHEMA_VERSION,
        });
    }
    if version < SETTINGS_SCHEMA_VERSION {
        paths.ensure_dirs()?;
        let backup = paths
            .backups()
            .join(format!("settings-v{version}-{}.json", now_ms()));
        std::fs::copy(&file, backup)?;
        migrate_value(&mut value, version);
    }
    match serde_json::from_value::<Settings>(value) {
        Ok(settings) => {
            if version < SETTINGS_SCHEMA_VERSION {
                save_settings(paths, &settings)?;
            }
            Ok(settings)
        }
        Err(_) => quarantine(paths, &file),
    }
}

/// Upgrades a raw settings document step by step to the current schema.
fn migrate_value(value: &mut Value, from: u32) {
    // Future steps go here: `if from < 2 { ... }` rewriting fields in place.
    let _ = from;
    if let Some(object) = value.as_object_mut() {
        object.insert("schema_version".into(), SETTINGS_SCHEMA_VERSION.into());
    }
}

fn quarantine(paths: &AppPaths, file: &Path) -> Result<Settings, StorageError> {
    paths.ensure_dirs()?;
    let dest = paths
        .backups()
        .join(format!("settings-corrupt-{}.json", now_ms()));
    std::fs::rename(file, dest)?;
    Ok(Settings::default())
}

/// Writes the settings atomically (temporary file, fsync, rename).
pub fn save_settings(paths: &AppPaths, settings: &Settings) -> Result<(), StorageError> {
    use std::io::Write;
    paths.ensure_dirs()?;
    let json = serde_json::to_vec_pretty(settings)?;
    let tmp = paths.root().join("settings.json.tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(&json)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, paths.settings())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::Theme;

    fn setup() -> (tempfile::TempDir, AppPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        paths.ensure_dirs().unwrap();
        (tmp, paths)
    }

    fn backup_names(paths: &AppPaths) -> Vec<String> {
        std::fs::read_dir(paths.backups())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn missing_file_gives_defaults() {
        let (_t, paths) = setup();
        assert_eq!(load_settings(&paths).unwrap(), Settings::default());
    }

    #[test]
    fn save_then_load_round_trip() {
        let (_t, paths) = setup();
        let s = Settings {
            theme: Theme::Dark,
            onboarding_done: true,
            ..Settings::default()
        };
        save_settings(&paths, &s).unwrap();
        assert!(!paths.root().join("settings.json.tmp").exists());
        assert_eq!(load_settings(&paths).unwrap(), s);
        assert!(backup_names(&paths).is_empty());
    }

    #[test]
    fn corrupted_file_is_moved_aside() {
        let (_t, paths) = setup();
        std::fs::write(paths.settings(), b"{ not json").unwrap();
        assert_eq!(load_settings(&paths).unwrap(), Settings::default());
        assert!(!paths.settings().exists());
        let names = backup_names(&paths);
        assert_eq!(names.len(), 1);
        assert!(names[0].starts_with("settings-corrupt-"));
    }

    #[test]
    fn wrong_types_count_as_corrupted() {
        let (_t, paths) = setup();
        std::fs::write(paths.settings(), br#"{"schema_version":1,"theme":42}"#).unwrap();
        assert_eq!(load_settings(&paths).unwrap(), Settings::default());
        assert_eq!(backup_names(&paths).len(), 1);
    }

    #[test]
    fn older_schema_is_backed_up_and_migrated() {
        let (_t, paths) = setup();
        std::fs::write(paths.settings(), br#"{"schema_version":0,"theme":"dark"}"#).unwrap();
        let s = load_settings(&paths).unwrap();
        assert_eq!(s.schema_version, SETTINGS_SCHEMA_VERSION);
        assert_eq!(s.theme, Theme::Dark);
        let names = backup_names(&paths);
        assert_eq!(names.len(), 1);
        assert!(names[0].starts_with("settings-v0-"));
        let on_disk: Value =
            serde_json::from_slice(&std::fs::read(paths.settings()).unwrap()).unwrap();
        assert_eq!(on_disk["schema_version"], SETTINGS_SCHEMA_VERSION);
    }

    #[test]
    fn newer_schema_is_refused_and_untouched() {
        let (_t, paths) = setup();
        let body = br#"{"schema_version":999}"#;
        std::fs::write(paths.settings(), body).unwrap();
        assert!(matches!(
            load_settings(&paths),
            Err(StorageError::NewerSchema { found: 999, .. })
        ));
        assert_eq!(std::fs::read(paths.settings()).unwrap(), body);
        assert!(backup_names(&paths).is_empty());
    }
}
