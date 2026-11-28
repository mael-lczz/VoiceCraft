//! Pure helpers of the Meetings section: clock text, day grouping, exports.

use std::ops::Range;

use chrono::NaiveDate;
use cv_storage::{Meeting, Segment, SegmentSource};

/// "mm:ss", or "h:mm:ss" from one hour on.
pub fn format_clock(total_secs: u64) -> String {
    let (hours, minutes, seconds) = (total_secs / 3600, total_secs / 60 % 60, total_secs % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

/// Seconds between the start of a meeting and `now_ms` (never negative).
pub fn elapsed_secs(started_at_ms: u64, now_ms: u64) -> u64 {
    now_ms.saturating_sub(started_at_ms) / 1000
}

/// Wall-clock time in Unix milliseconds.
pub fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Length of a finished meeting in seconds.
pub fn duration_secs(meeting: &Meeting) -> Option<u64> {
    let end = meeting.ended_at_ms?;
    u64::try_from(end.saturating_sub(meeting.started_at_ms) / 1000).ok()
}

/// How a day heading is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayLabel {
    Today,
    Yesterday,
    Date(NaiveDate),
}

pub fn day_label(day: NaiveDate, today: NaiveDate) -> DayLabel {
    if day == today {
        DayLabel::Today
    } else if today.pred_opt() == Some(day) {
        DayLabel::Yesterday
    } else {
        DayLabel::Date(day)
    }
}

/// Splits a newest-first list of days into runs of the same day.
pub fn group_by_day(days: &[NaiveDate]) -> Vec<(NaiveDate, Range<usize>)> {
    let mut groups: Vec<(NaiveDate, Range<usize>)> = Vec::new();
    for (index, day) in days.iter().enumerate() {
        match groups.last_mut() {
            Some((last, range)) if last == day => range.end = index + 1,
            _ => groups.push((*day, index..index + 1)),
        }
    }
    groups
}

/// Texts used by the exports (already translated).
#[derive(Debug, Clone, Copy)]
pub struct ExportLabels<'a> {
    pub summary: &'a str,
    pub my_notes: &'a str,
    pub transcript: &'a str,
    pub me: &'a str,
    pub them: &'a str,
    pub file: &'a str,
    /// Label of each identified speaker (index = speaker number, see `speaker_labels`).
    pub speakers: &'a [String],
}

/// Who said a segment: "Me", the identified speaker's label, "Them" or "Recording".
pub fn speaker<'a>(segment: &Segment, labels: &ExportLabels<'a>) -> &'a str {
    if segment.source != SegmentSource::Me
        && let Some(label) = segment
            .speaker
            .and_then(|n| labels.speakers.get(usize::try_from(n).ok()?))
    {
        return label;
    }
    match segment.source {
        SegmentSource::Me => labels.me,
        SegmentSource::Them => labels.them,
        SegmentSource::File => labels.file,
    }
}

fn segment_clock(segment: &Segment) -> String {
    format_clock(u64::try_from(segment.start_ms).unwrap_or(0) / 1000)
}

/// One line per segment: `[mm:ss] Me: text`.
pub fn transcript_text(segments: &[Segment], labels: &ExportLabels<'_>) -> String {
    segments
        .iter()
        .map(|s| {
            format!(
                "[{}] {}: {}",
                segment_clock(s),
                speaker(s, labels),
                s.text.trim()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Markdown with title, date, summary, my notes and transcript. Empty parts are left out.
pub fn markdown(
    meeting: &Meeting,
    date: &str,
    segments: &[Segment],
    labels: &ExportLabels<'_>,
) -> String {
    let mut out = format!("# {}\n\n{}\n", meeting.title.trim(), date);
    if let Some(summary) = meeting.summary.as_deref().map(str::trim)
        && !summary.is_empty()
    {
        out.push_str(&format!("\n## {}\n\n{}\n", labels.summary, summary));
    }
    let notes = meeting.my_notes.trim();
    if !notes.is_empty() {
        out.push_str(&format!("\n## {}\n\n{}\n", labels.my_notes, notes));
    }
    if !segments.is_empty() {
        out.push_str(&format!("\n## {}\n\n", labels.transcript));
        for s in segments {
            out.push_str(&format!(
                "**[{}] {}:** {}\n\n",
                segment_clock(s),
                speaker(s, labels),
                s.text.trim()
            ));
        }
    }
    out.trim_end().to_owned() + "\n"
}

/// Markdown of the transcript alone (title, date, then one line per segment).
pub fn transcript_markdown(
    meeting: &Meeting,
    date: &str,
    segments: &[Segment],
    labels: &ExportLabels<'_>,
) -> String {
    let mut only = meeting.clone();
    only.summary = None;
    only.my_notes.clear();
    markdown(&only, date, segments, labels)
}

/// Markdown of the summary alone (title, date, summary).
pub fn summary_markdown(meeting: &Meeting, date: &str, labels: &ExportLabels<'_>) -> String {
    let mut only = meeting.clone();
    only.my_notes.clear();
    markdown(&only, date, &[], labels)
}

/// A meeting title made safe for a file name: no path separators or characters macOS dislikes.
fn safe_base(title: &str) -> String {
    let clean: String = title
        .chars()
        .map(|c| {
            if matches!(c, '/' | ':' | '\\' | '\n' | '\r') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    if clean.is_empty() {
        "VoiceCraft".to_owned()
    } else {
        clean.to_owned()
    }
}

/// A file name from a meeting title: no path separators or characters macOS dislikes.
pub fn file_name(title: &str, suffix: &str) -> String {
    format!("{} - {suffix}.md", safe_base(title))
}

/// File name of a meeting's recording: the title and the audio extension.
pub fn audio_file_name(title: &str, extension: &str) -> String {
    format!("{}.{extension}", safe_base(title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cv_domain::{MeetingId, SegmentId};

    #[test]
    fn export_file_names_are_safe() {
        assert_eq!(
            file_name("28/11/2026 à 19:04", "Transcription"),
            "28-11-2026 à 19-04 - Transcription.md"
        );
        assert_eq!(file_name("  ", "Résumé"), "VoiceCraft - Résumé.md");
    }
    use cv_storage::MeetingStatus;

    const LABELS: ExportLabels<'static> = ExportLabels {
        summary: "Summary",
        my_notes: "My notes",
        transcript: "Transcript",
        me: "Me",
        them: "Them",
        file: "Recording",
        speakers: &[],
    };

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn meeting(summary: Option<&str>, notes: &str) -> Meeting {
        Meeting {
            id: MeetingId(1),
            title: "Weekly".to_owned(),
            started_at_ms: 1_000,
            ended_at_ms: Some(126_000),
            status: MeetingStatus::Done,
            my_notes: notes.to_owned(),
            summary: summary.map(str::to_owned),
            summary_prompt_id: None,
            summary_language: None,
            merged_from: Vec::new(),
        }
    }

    fn segment(source: SegmentSource, start_ms: i64, text: &str) -> Segment {
        Segment {
            id: SegmentId(1),
            meeting_id: MeetingId(1),
            source,
            start_ms,
            end_ms: start_ms + 1000,
            text: text.to_owned(),
            speaker: None,
        }
    }

    #[test]
    fn identified_speakers_replace_them_but_not_me() {
        let names = ["Person 1".to_owned(), "Alice".to_owned()];
        let labels = ExportLabels {
            speakers: &names,
            ..LABELS
        };
        let mut segs = vec![
            segment(SegmentSource::Them, 0, "a"),
            segment(SegmentSource::Them, 1000, "b"),
            segment(SegmentSource::Them, 2000, "c"),
            segment(SegmentSource::Me, 3000, "d"),
        ];
        segs[0].speaker = Some(0);
        segs[1].speaker = Some(1);
        segs[2].speaker = Some(7);
        segs[3].speaker = Some(1);
        assert_eq!(
            transcript_text(&segs, &labels),
            "[00:00] Person 1: a\n[00:01] Alice: b\n[00:02] Them: c\n[00:03] Me: d"
        );
    }

    #[test]
    fn clock_formats() {
        assert_eq!(format_clock(0), "00:00");
        assert_eq!(format_clock(65), "01:05");
        assert_eq!(format_clock(3599), "59:59");
        assert_eq!(format_clock(3600), "1:00:00");
        assert_eq!(format_clock(3725), "1:02:05");
    }

    #[test]
    fn elapsed_never_negative() {
        assert_eq!(elapsed_secs(10_000, 12_999), 2);
        assert_eq!(elapsed_secs(10_000, 5_000), 0);
    }

    #[test]
    fn duration_of_meeting() {
        assert_eq!(duration_secs(&meeting(None, "")), Some(125));
        let mut running = meeting(None, "");
        running.ended_at_ms = None;
        assert_eq!(duration_secs(&running), None);
    }

    #[test]
    fn day_labels() {
        let today = day(2026, 3, 1);
        assert_eq!(day_label(today, today), DayLabel::Today);
        assert_eq!(day_label(day(2026, 2, 28), today), DayLabel::Yesterday);
        assert_eq!(
            day_label(day(2026, 2, 27), today),
            DayLabel::Date(day(2026, 2, 27))
        );
        assert_eq!(
            day_label(day(2026, 3, 2), today),
            DayLabel::Date(day(2026, 3, 2))
        );
    }

    #[test]
    fn grouping_keeps_runs() {
        let days = [
            day(2026, 3, 1),
            day(2026, 3, 1),
            day(2026, 2, 28),
            day(2026, 2, 1),
            day(2026, 2, 1),
        ];
        let groups = group_by_day(&days);
        assert_eq!(
            groups,
            vec![
                (day(2026, 3, 1), 0..2),
                (day(2026, 2, 28), 2..3),
                (day(2026, 2, 1), 3..5)
            ]
        );
        assert!(group_by_day(&[]).is_empty());
    }

    #[test]
    fn transcript_lines() {
        let segments = [
            segment(SegmentSource::Me, 5_000, " Hello "),
            segment(SegmentSource::Them, 65_000, "Hi"),
        ];
        assert_eq!(
            transcript_text(&segments, &LABELS),
            "[00:05] Me: Hello\n[01:05] Them: Hi"
        );
    }

    #[test]
    fn markdown_full() {
        let segments = [segment(SegmentSource::Them, 61_000, "Hi")];
        let md = markdown(
            &meeting(Some("Decisions."), "Call Anna"),
            "2026-03-01 10:00",
            &segments,
            &LABELS,
        );
        assert_eq!(
            md,
            "# Weekly\n\n2026-03-01 10:00\n\n## Summary\n\nDecisions.\n\n## My notes\n\nCall Anna\n\n## Transcript\n\n**[01:01] Them:** Hi\n"
        );
    }

    #[test]
    fn markdown_skips_empty_parts() {
        let md = markdown(&meeting(Some("  "), ""), "d", &[], &LABELS);
        assert_eq!(md, "# Weekly\n\nd\n");
    }
}
