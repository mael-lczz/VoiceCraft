//! Recordings of meetings kept on disk: `<data>/meeting-audio/<meeting id>/recording.m4a`
//! (or `recording.wav` while it is being recorded or when the conversion failed).
//!
//! Pure filesystem helpers; the database is not involved.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use cv_domain::MeetingId;

use crate::AppPaths;

/// File name (without extension) of a meeting's recording.
pub const RECORDING_STEM: &str = "recording";

fn root(paths: &AppPaths) -> PathBuf {
    paths.root().join("meeting-audio")
}

/// The audio file of a meeting: the compressed M4A when there is one, else the WAV.
pub fn audio_file(paths: &AppPaths, id: MeetingId) -> Option<PathBuf> {
    let dir = paths.meeting_audio(id);
    ["m4a", "wav"]
        .iter()
        .map(|ext| dir.join(format!("{RECORDING_STEM}.{ext}")))
        .find(|p| p.is_file())
}

/// Size in bytes of a meeting's audio (0 when there is none).
pub fn audio_size(paths: &AppPaths, id: MeetingId) -> u64 {
    audio_file(paths, id)
        .and_then(|p| std::fs::metadata(p).ok())
        .map_or(0, |m| m.len())
}

/// Removes a meeting's audio folder. Returns whether something was removed.
pub fn delete_audio(paths: &AppPaths, id: MeetingId) -> bool {
    std::fs::remove_dir_all(paths.meeting_audio(id)).is_ok()
}

/// One kept recording.
pub type AudioEntry = (MeetingId, PathBuf, u64, SystemTime);

/// Every meeting audio file with its size and last modification time, newest first.
pub fn all_audio(paths: &AppPaths) -> Vec<AudioEntry> {
    let Ok(dirs) = std::fs::read_dir(root(paths)) else {
        return Vec::new();
    };
    let mut out: Vec<AudioEntry> = dirs
        .flatten()
        .filter_map(|d| {
            let id = MeetingId(d.file_name().to_str()?.parse::<i64>().ok()?);
            let file = audio_file(paths, id)?;
            let meta = std::fs::metadata(&file).ok()?;
            Some((id, file, meta.len(), meta.modified().ok()?))
        })
        .collect();
    out.sort_by(|a, b| b.3.cmp(&a.3).then(b.0.cmp(&a.0)));
    out
}

/// Deletes all meeting audio. Returns how many recordings were removed.
pub fn delete_all_audio(paths: &AppPaths) -> usize {
    all_audio(paths)
        .into_iter()
        .filter(|(id, ..)| delete_audio(paths, *id))
        .count()
}

/// Deletes the recordings last modified more than `days` days ago; returns their meetings.
pub fn prune_audio_older_than(paths: &AppPaths, days: u32) -> Vec<MeetingId> {
    prune_before(paths, SystemTime::now(), days)
}

fn prune_before(paths: &AppPaths, now: SystemTime, days: u32) -> Vec<MeetingId> {
    let Some(limit) = now.checked_sub(Duration::from_secs(u64::from(days) * 86_400)) else {
        return Vec::new();
    };
    all_audio(paths)
        .into_iter()
        .filter(|(_, _, _, modified)| *modified < limit)
        .filter(|(id, ..)| delete_audio(paths, *id))
        .map(|(id, ..)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(paths: &AppPaths, id: i64, name: &str, bytes: usize) -> PathBuf {
        let dir = paths.meeting_audio(MeetingId(id));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join(name);
        std::fs::write(&file, vec![0u8; bytes]).expect("write");
        file
    }

    #[test]
    fn prefers_m4a_over_wav_and_reports_size() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        assert_eq!(audio_file(&paths, MeetingId(1)), None);
        assert_eq!(audio_size(&paths, MeetingId(1)), 0);
        let wav = put(&paths, 1, "recording.wav", 100);
        assert_eq!(audio_file(&paths, MeetingId(1)), Some(wav));
        let m4a = put(&paths, 1, "recording.m4a", 40);
        assert_eq!(audio_file(&paths, MeetingId(1)), Some(m4a));
        assert_eq!(audio_size(&paths, MeetingId(1)), 40);
    }

    #[test]
    fn lists_and_deletes() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        put(&paths, 1, "recording.m4a", 10);
        put(&paths, 2, "recording.wav", 20);
        put(&paths, 3, "other.txt", 5); // no recording in this folder
        std::fs::create_dir_all(paths.root().join("meeting-audio/not-a-number")).expect("mkdir");
        let all = all_audio(&paths);
        let mut ids: Vec<i64> = all.iter().map(|e| e.0.0).collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2]);
        assert_eq!(all.iter().map(|e| e.2).sum::<u64>(), 30);
        assert!(delete_audio(&paths, MeetingId(1)));
        assert!(!delete_audio(&paths, MeetingId(1)));
        assert_eq!(delete_all_audio(&paths), 1);
        assert!(all_audio(&paths).is_empty());
    }

    #[test]
    fn prune_removes_only_old_recordings() {
        let tmp = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(tmp.path());
        put(&paths, 1, "recording.m4a", 10);
        put(&paths, 2, "recording.m4a", 10);
        // Nothing is older than 7 days right now.
        assert!(prune_audio_older_than(&paths, 7).is_empty());
        // 10 days later, everything is older than 7 days but not than 30.
        let later = SystemTime::now() + Duration::from_secs(10 * 86_400);
        assert!(prune_before(&paths, later, 30).is_empty());
        let mut gone = prune_before(&paths, later, 7);
        gone.sort();
        assert_eq!(gone, vec![MeetingId(1), MeetingId(2)]);
        assert!(all_audio(&paths).is_empty());
    }
}
