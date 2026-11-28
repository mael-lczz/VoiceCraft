//! Search across everything VoiceCraft keeps: dictations, meetings (title, summary, notes,
//! transcript) and chats, for the ⌘K window.

use crate::{Storage, StorageError, like_pattern};
use cv_domain::{HistoryId, MeetingId};
use rusqlite::params;

/// Where a result comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    Dictation(HistoryId),
    MeetingTitle(MeetingId),
    MeetingSummary(MeetingId),
    MeetingNotes(MeetingId),
    MeetingTranscript(MeetingId),
    MeetingChat(MeetingId),
    AllMeetingsChat,
}

/// One search result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub kind: HitKind,
    /// Meeting title (empty for dictations and the global chat).
    pub title: String,
    /// A short extract around the match.
    pub snippet: String,
    /// Unix ms of the dictation, meeting start or message.
    pub at_ms: i64,
}

/// Up to `radius` characters on each side of the first case-insensitive match, on one line.
pub fn snippet(text: &str, query: &str, radius: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = flat.to_lowercase();
    let q = query.trim().to_lowercase();
    let Some(byte) = (!q.is_empty()).then(|| lower.find(&q)).flatten() else {
        return flat.chars().take(2 * radius).collect();
    };
    // Lower-casing can change byte lengths: map the position through characters.
    let at = lower[..byte].chars().count();
    let chars: Vec<char> = flat.chars().collect();
    let start = at.saturating_sub(radius);
    let end = (at + q.chars().count() + radius).min(chars.len());
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out = format!("…{out}");
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

impl Storage {
    /// Searches everything; at most `limit` results per kind of source, newest first.
    pub fn search_all(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, StorageError> {
        let q = query.trim();
        if q.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let pattern = like_pattern(q);
        let conn = self.conn()?;
        let limit = limit as i64;
        let mut hits = Vec::new();

        let mut stmt = conn.prepare_cached(
            "SELECT id, created_at, text FROM history WHERE text LIKE ?1 ESCAPE '\\'
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        for row in stmt.query_map(params![pattern, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })? {
            let (id, at, text) = row?;
            hits.push(SearchHit {
                kind: HitKind::Dictation(HistoryId(id)),
                title: String::new(),
                snippet: snippet(&text, q, 60),
                at_ms: at,
            });
        }

        let mut stmt = conn.prepare_cached(
            "SELECT id, started_at, title, COALESCE(summary, ''), my_notes FROM meetings
             WHERE title LIKE ?1 ESCAPE '\\' OR summary LIKE ?1 ESCAPE '\\'
                OR my_notes LIKE ?1 ESCAPE '\\'
             ORDER BY started_at DESC LIMIT ?2",
        )?;
        for row in stmt.query_map(params![pattern, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })? {
            let (id, at, title, summary, notes) = row?;
            let lower = q.to_lowercase();
            let (kind, text) = if summary.to_lowercase().contains(&lower) {
                (HitKind::MeetingSummary(MeetingId(id)), summary)
            } else if notes.to_lowercase().contains(&lower) {
                (HitKind::MeetingNotes(MeetingId(id)), notes)
            } else {
                (HitKind::MeetingTitle(MeetingId(id)), String::new())
            };
            hits.push(SearchHit {
                kind,
                snippet: if text.is_empty() {
                    String::new()
                } else {
                    snippet(&text, q, 60)
                },
                title,
                at_ms: at,
            });
        }

        // One hit per meeting for the transcript (its first matching line).
        let mut stmt = conn.prepare_cached(
            "SELECT m.id, m.started_at, m.title, MIN(s.start_ms), s.text
             FROM meeting_segments s JOIN meetings m ON m.id = s.meeting_id
             WHERE s.text LIKE ?1 ESCAPE '\\'
             GROUP BY m.id ORDER BY m.started_at DESC LIMIT ?2",
        )?;
        for row in stmt.query_map(params![pattern, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(4)?,
            ))
        })? {
            let (id, at, title, text) = row?;
            hits.push(SearchHit {
                kind: HitKind::MeetingTranscript(MeetingId(id)),
                title,
                snippet: snippet(&text, q, 60),
                at_ms: at,
            });
        }

        let mut stmt = conn.prepare_cached(
            "SELECT m.id, c.created_at, m.title, c.text
             FROM meeting_chat c JOIN meetings m ON m.id = c.meeting_id
             WHERE c.text LIKE ?1 ESCAPE '\\' ORDER BY c.created_at DESC LIMIT ?2",
        )?;
        for row in stmt.query_map(params![pattern, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })? {
            let (id, at, title, text) = row?;
            hits.push(SearchHit {
                kind: HitKind::MeetingChat(MeetingId(id)),
                title,
                snippet: snippet(&text, q, 60),
                at_ms: at,
            });
        }

        let mut stmt = conn.prepare_cached(
            "SELECT created_at, text FROM global_chat WHERE text LIKE ?1 ESCAPE '\\'
             ORDER BY created_at DESC LIMIT ?2",
        )?;
        for row in stmt.query_map(params![pattern, limit], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })? {
            let (at, text) = row?;
            hits.push(SearchHit {
                kind: HitKind::AllMeetingsChat,
                title: String::new(),
                snippet: snippet(&text, q, 60),
                at_ms: at,
            });
        }
        Ok(hits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppPaths, NewMeeting, NewSegment, SegmentSource};

    #[test]
    fn snippets_cut_around_the_match() {
        let text = "Le budget marketing passe à quarante mille euros, validé par la direction.";
        let s = snippet(text, "QUARANTE", 10);
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("quarante"));
        assert_eq!(snippet("court", "x", 10), "court");
    }

    #[test]
    fn finds_dictations_meetings_and_chats() -> Result<(), StorageError> {
        let tmp = tempfile::tempdir().map_err(StorageError::from)?;
        let s = Storage::open(&AppPaths::new(tmp.path()))?;
        let m = s.create_meeting(NewMeeting {
            title: "Point budget".into(),
            started_at_ms: 5,
        })?;
        s.add_segment(NewSegment {
            meeting_id: m,
            source: SegmentSource::Them,
            start_ms: 0,
            end_ms: 1000,
            text: "On valide le budget marketing".into(),
            speaker: None,
        })?;
        s.add_chat_message(m, false, "Le budget est de 40 000 euros.")?;
        s.add_global_chat_message(true, "Quel budget ?")?;
        let hits = s.search_all("budget", 10)?;
        let kinds: Vec<_> = hits.iter().map(|h| h.kind).collect();
        assert!(kinds.contains(&HitKind::MeetingTitle(m)));
        assert!(kinds.contains(&HitKind::MeetingTranscript(m)));
        assert!(kinds.contains(&HitKind::MeetingChat(m)));
        assert!(kinds.contains(&HitKind::AllMeetingsChat));
        assert!(s.search_all("b", 10)?.is_empty());
        Ok(())
    }
}
