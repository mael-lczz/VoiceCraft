//! Diagnostic log: one line per important step or error, in `<data>/logs/voicecraft.log`.
//!
//! Callers only write events ("meeting started"), error kinds and numbers: no dictation text,
//! transcript, notes, prompt, name, file name, nor any message made by the system or by an AI
//! provider (it can quote such text). When the file
//! passes [`MAX_BYTES`] it becomes `voicecraft.1.log` (the previous one is dropped), so the
//! log never takes more than about 1 MB.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::AppPaths;

/// Size after which the log is rotated.
pub const MAX_BYTES: u64 = 512 * 1024;
const FILE: &str = "voicecraft.log";
const OLD_FILE: &str = "voicecraft.1.log";

struct Log {
    dir: PathBuf,
    file: Option<File>,
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// Starts writing to the log of `paths` (call once at startup; later calls switch folders).
pub fn init(paths: &AppPaths) {
    let dir = paths.logs();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut slot) = LOG.lock() {
        *slot = Some(Log { dir, file: None });
    }
}

/// The current log file.
pub fn log_file(paths: &AppPaths) -> PathBuf {
    paths.logs().join(FILE)
}

/// Writes one line (`area: message`), with the UTC date and time. Does nothing before
/// [`init`] or when the disk refuses; never panics.
pub fn log(area: &str, message: &str) {
    let line = format!(
        "{} {area}: {}\n",
        utc_stamp(now_secs()),
        message.replace('\n', " ")
    );
    let Ok(mut slot) = LOG.lock() else {
        return;
    };
    let Some(log) = slot.as_mut() else {
        return;
    };
    let path = log.dir.join(FILE);
    let too_big = std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES);
    if too_big {
        log.file = None;
        let _ = std::fs::rename(&path, log.dir.join(OLD_FILE));
    }
    if log.file.is_none() {
        log.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok();
    }
    if let Some(f) = log.file.as_mut()
        && f.write_all(line.as_bytes()).is_err()
    {
        log.file = None;
    }
}

/// Lines written before 0.4.4 could hold a system or provider message: what is kept of them.
fn scrub(line: &str) -> String {
    let cut = |marker: &str, keep: usize| {
        line.find(marker).map(|at| {
            let end = at + keep;
            line.get(..end).unwrap_or(line).trim_end().to_owned()
        })
    };
    // "2026-11-29 12:47:51Z area: message"
    let area = line
        .split_once("Z ")
        .and_then(|(_, rest)| rest.split_once(": "))
        .map_or("", |(area, _)| area);
    let message_cut = match area {
        "crash" => cut(" stopped at ", " stopped at ".len()).map(|head| {
            // The place ends at the line number; a message may follow.
            let rest = line.get(head.len() + 1..).unwrap_or("");
            let place: String = match rest.split_once(": ") {
                Some((place, _)) => place.to_owned(),
                None => rest.trim().to_owned(),
            };
            format!("{head} {place}")
        }),
        "ai" => {
            // A bare "(HTTP 500)" at the end is a number, not a message.
            let status = line
                .rsplit_once(" (HTTP ")
                .and_then(|(_, end)| end.strip_suffix(')'))
                .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
            cut(" (", 0).filter(|_| !status)
        }
        "file" => cut("cannot decode the file", "cannot decode the file".len()),
        "retranscribe" => cut(
            "cannot read the recording",
            "cannot read the recording".len(),
        ),
        "model" => cut("could not be loaded", "could not be loaded".len()),
        "meeting" => cut("unavailable", "unavailable".len()),
        _ => None,
    };
    message_cut.unwrap_or_else(|| line.to_owned())
}

/// The last `n` lines of the log (older file included when the current one is short), without
/// the free text that versions before 0.4.4 could write.
pub fn tail(paths: &AppPaths, n: usize) -> Vec<String> {
    let dir = paths.logs();
    let mut lines = read_lines(&dir.join(OLD_FILE));
    lines.extend(read_lines(&dir.join(FILE)));
    let skip = lines.len().saturating_sub(n);
    lines.split_off(skip).iter().map(|l| scrub(l)).collect()
}

fn read_lines(path: &Path) -> Vec<String> {
    File::open(path)
        .map(|f| BufReader::new(f).lines().map_while(Result::ok).collect())
        .unwrap_or_default()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// "2026-11-29 13:05:09Z" from seconds since the Unix epoch.
fn utc_stamp(secs: u64) -> String {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // Civil date from days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}Z",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_are_utc_calendar_dates() {
        assert_eq!(utc_stamp(0), "1970-01-01 00:00:00Z");
        assert_eq!(utc_stamp(951_782_400), "2000-02-29 00:00:00Z");
        assert_eq!(utc_stamp(1_795_957_509), "2026-11-29 13:05:09Z");
    }

    #[test]
    fn free_text_of_older_versions_is_left_out() {
        let keep = |line: &str| assert_eq!(scrub(line), line);
        let secret = "SECRET: rendez-vous (chez) Claire";
        for (line, kept) in [
            (
                format!("2026-11-29 12:00:00Z crash: thread a stopped at x.rs:12: {secret}"),
                "2026-11-29 12:00:00Z crash: thread a stopped at x.rs:12",
            ),
            (
                format!("2026-11-29 12:00:00Z ai: Mistral failed: AiOther ({secret})"),
                "2026-11-29 12:00:00Z ai: Mistral failed: AiOther",
            ),
            (
                format!("2026-11-29 12:00:00Z ai: Mistral failed: AiOther (HTTP 500 — {secret})"),
                "2026-11-29 12:00:00Z ai: Mistral failed: AiOther",
            ),
            (
                format!("2026-11-29 12:00:00Z file: cannot decode the file: Decode({secret})"),
                "2026-11-29 12:00:00Z file: cannot decode the file",
            ),
            (
                format!("2026-11-29 12:00:00Z meeting: microphone unavailable: {secret}"),
                "2026-11-29 12:00:00Z meeting: microphone unavailable",
            ),
        ] {
            assert_eq!(scrub(&line), kept);
        }
        keep("2026-11-29 12:00:00Z ai: Mistral failed: AiOther (HTTP 500)");
        keep("2026-11-29 12:00:00Z crash: thread a stopped at x.rs:12");
        keep("2026-11-29 12:00:00Z meeting: meeting 3 started");
        keep("anything else");
    }

    #[test]
    fn writes_rotates_and_reads_the_tail() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = AppPaths::new(tmp.path());
        assert!(tail(&paths, 10).is_empty());
        init(&paths);
        log("test", "first\nline");
        log("test", "second");
        let lines = tail(&paths, 10);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("test: first line"));
        assert!(lines[1].ends_with("test: second"));
        assert_eq!(tail(&paths, 1).len(), 1);

        // Past the size limit the file is rotated, and the tail spans both files.
        let filler = "x".repeat(1000);
        for _ in 0..(MAX_BYTES / 1000 + 2) {
            log("fill", &filler);
        }
        log("test", "after rotation");
        assert!(paths.logs().join(OLD_FILE).is_file());
        assert!(std::fs::metadata(log_file(&paths)).unwrap().len() < MAX_BYTES);
        let lines = tail(&paths, 3);
        assert!(lines[2].ends_with("test: after rotation"));
        assert!(lines[0].contains("fill: x"));
    }
}
