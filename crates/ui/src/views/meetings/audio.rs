//! Meeting recordings as the interface sees them: a cached view of the audio folder (for the
//! list tags and Settings › My data) and small helpers for sizes and actions.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cv_domain::MeetingId;
use cv_storage::audio::{self, AudioEntry};

use super::display_title;
use crate::app::CraftApp;

/// How long a scan is trusted when nothing signalled a change.
const FRESH: Duration = Duration::from_secs(3);
/// Recordings listed in Settings.
pub const LISTED: usize = 20;

/// One listed recording.
#[derive(Clone, Debug)]
pub struct AudioRow {
    pub id: MeetingId,
    pub path: PathBuf,
    pub size: u64,
    pub title: String,
    pub started_ms: i64,
}

/// Cached scan of the meeting audio folder.
#[derive(Default)]
pub struct AudioCache {
    ids: HashSet<MeetingId>,
    total: u64,
    rows: Vec<AudioRow>,
    key: Option<u64>,
    at: Option<Instant>,
}

impl AudioCache {
    /// Rescans when the data changed, an action asked for it, or the scan is a few seconds old.
    /// `with_rows` also loads titles for the most recent recordings.
    pub fn refresh(&mut self, app: &CraftApp, with_rows: bool) {
        let version = app.state.data_version;
        let fresh = self.key == Some(version) && self.at.is_some_and(|at| at.elapsed() < FRESH);
        if fresh && (!with_rows || !self.rows.is_empty() || self.ids.is_empty()) {
            return;
        }
        let entries = audio::all_audio(&app.shared.paths);
        self.ids = entries.iter().map(|e| e.0).collect();
        self.total = entries.iter().map(|e| e.2).sum();
        self.rows = if with_rows {
            rows_for(app, &entries)
        } else {
            Vec::new()
        };
        self.key = Some(version);
        self.at = Some(Instant::now());
    }

    /// Forces a rescan at the next `refresh`.
    pub fn invalidate(&mut self) {
        self.key = None;
    }

    pub fn has(&self, id: MeetingId) -> bool {
        self.ids.contains(&id)
    }

    pub fn count(&self) -> usize {
        self.ids.len()
    }

    pub fn total_bytes(&self) -> u64 {
        self.total
    }

    pub fn rows(&self) -> &[AudioRow] {
        &self.rows
    }
}

fn rows_for(app: &CraftApp, entries: &[AudioEntry]) -> Vec<AudioRow> {
    entries
        .iter()
        .take(LISTED)
        .map(|(id, path, size, _)| {
            let meeting = app.shared.storage.get_meeting(*id).ok();
            AudioRow {
                id: *id,
                path: path.clone(),
                size: *size,
                title: meeting
                    .as_ref()
                    .map_or_else(|| app.t("meeting-default-title"), |m| display_title(app, m)),
                started_ms: meeting.map_or(0, |m| m.started_at_ms),
            }
        })
        .collect()
}

/// Unit of a file size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeUnit {
    Kb,
    Mb,
    Gb,
}

/// The number and unit of a file size (decimal units, like the Finder): 812 KB, 42 MB, 1.4 GB.
pub fn size_parts(bytes: u64) -> (String, SizeUnit) {
    const KB: f64 = 1_000.0;
    let b = bytes as f64;
    if b >= KB * KB * KB {
        (format!("{:.1}", b / (KB * KB * KB)), SizeUnit::Gb)
    } else if b >= KB * KB {
        (format!("{:.0}", b / (KB * KB)), SizeUnit::Mb)
    } else {
        (format!("{:.0}", (b / KB).max(1.0)), SizeUnit::Kb)
    }
}

/// A file size in the interface language ("42 MB", "42 Mo", "1,4 Go").
pub fn format_size(app: &CraftApp, bytes: u64) -> String {
    let (number, unit) = size_parts(bytes);
    let key = match unit {
        SizeUnit::Kb => "size-kb",
        SizeUnit::Mb => "size-mb",
        SizeUnit::Gb => "size-gb",
    };
    let number = number.replace('.', &app.t("decimal-point"));
    app.t_args(key, &[("n", number.into())])
}

/// File name offered when exporting a recording: the meeting title and the file's extension.
pub fn export_name(title: &str, source: &Path) -> String {
    let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("m4a");
    super::export::audio_file_name(title, ext)
}

/// Copies a recording where the user chooses; returns `None` when the dialog was cancelled.
pub fn export_to_chosen_path(title: &str, source: &Path, panel_title: &str) -> Option<bool> {
    let dest =
        cv_platform_macos::shell::choose_save_path(panel_title, &export_name(title, source))?;
    Some(std::fs::copy(source, dest).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_readable() {
        assert_eq!(size_parts(0), ("1".to_owned(), SizeUnit::Kb));
        assert_eq!(size_parts(812_000), ("812".to_owned(), SizeUnit::Kb));
        assert_eq!(size_parts(42_400_000), ("42".to_owned(), SizeUnit::Mb));
        assert_eq!(size_parts(1_450_000_000), ("1.4".to_owned(), SizeUnit::Gb));
    }

    #[test]
    fn export_name_uses_title_and_extension() {
        assert_eq!(
            export_name("Weekly: sync", Path::new("/x/recording.m4a")),
            "Weekly- sync.m4a"
        );
        assert_eq!(
            export_name("", Path::new("/x/recording.wav")),
            "VoiceCraft.wav"
        );
    }
}
