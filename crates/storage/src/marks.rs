//! Moments of a meeting the user marked as important (offset in the meeting's timeline).

use cv_domain::{MarkId, MeetingId};
use rusqlite::params;

use crate::{Storage, StorageError, now_ms};

/// A marked moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub id: MarkId,
    pub meeting: MeetingId,
    /// Offset from the start of the meeting, ms (pauses left out, like segments).
    pub at_ms: i64,
}

/// What a mark covers: what was said a little before the press, and just after.
pub const MARK_BEFORE_MS: i64 = 30_000;
pub const MARK_AFTER_MS: i64 = 15_000;

impl Mark {
    /// Whether a line from `start_ms` to `end_ms` falls in the marked moment.
    pub fn covers(&self, start_ms: i64, end_ms: i64) -> bool {
        end_ms > self.at_ms - MARK_BEFORE_MS && start_ms < self.at_ms + MARK_AFTER_MS
    }
}

impl Storage {
    pub fn add_mark(&self, meeting: MeetingId, at_ms: i64) -> Result<MarkId, StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO meeting_marks (meeting_id, at_ms, created_at) VALUES (?1, ?2, ?3)",
            params![meeting.0, at_ms.max(0), now_ms()],
        )?;
        Ok(MarkId(conn.last_insert_rowid()))
    }

    /// Marks of a meeting, in time order.
    pub fn list_marks(&self, meeting: MeetingId) -> Result<Vec<Mark>, StorageError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, at_ms FROM meeting_marks WHERE meeting_id = ?1
             ORDER BY at_ms, id",
        )?;
        let rows = stmt.query_map([meeting.0], |r| {
            Ok(Mark {
                id: MarkId(r.get(0)?),
                meeting: MeetingId(r.get(1)?),
                at_ms: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn delete_mark(&self, id: MarkId) -> Result<(), StorageError> {
        self.conn()?
            .execute("DELETE FROM meeting_marks WHERE id = ?1", [id.0])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AppPaths, NewMeeting};

    #[test]
    fn marks_are_kept_in_order_and_cover_nearby_lines() {
        let dir = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let s = Storage::open(&paths).expect("open");
        let m = s
            .create_meeting(NewMeeting {
                title: "Cours".into(),
                started_at_ms: 0,
            })
            .unwrap();
        let late = s.add_mark(m, 600_000).unwrap();
        s.add_mark(m, 60_000).unwrap();
        let marks = s.list_marks(m).unwrap();
        assert_eq!(
            marks.iter().map(|k| k.at_ms).collect::<Vec<_>>(),
            [60_000, 600_000]
        );
        let mark = marks[0];
        assert!(mark.covers(40_000, 50_000));
        assert!(mark.covers(65_000, 80_000));
        assert!(!mark.covers(0, 20_000));
        assert!(!mark.covers(80_000, 90_000));
        s.delete_mark(late).unwrap();
        assert_eq!(s.list_marks(m).unwrap().len(), 1);
        s.delete_meetings(&[m], false).unwrap();
        assert!(s.list_marks(m).unwrap().is_empty());
    }
}
