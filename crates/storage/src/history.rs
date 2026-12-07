//! Dictation history.

use crate::stats::archive_dictations;
use crate::{Storage, StorageError, like_pattern};
use cv_domain::{HistoryId, Retention};
use rusqlite::{Row, params};

const DAY_MS: i64 = 86_400_000;

/// One stored dictation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Row id.
    pub id: HistoryId,
    /// Creation time (Unix ms).
    pub created_at_ms: i64,
    /// Final text.
    pub text: String,
    /// Text as transcribed, before post-processing.
    pub raw_text: String,
    /// Engine name.
    pub engine: String,
    /// Detected language code.
    pub language: Option<String>,
    /// Audio duration in ms.
    pub duration_ms: i64,
    /// Application the text was pasted into.
    pub target_app: Option<String>,
    /// Whether the text was pasted.
    pub pasted: bool,
    /// Audio kept because the dictation could not be transcribed ("Retry").
    pub audio_path: Option<String>,
}

/// Data for a new history entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewHistoryEntry {
    /// Creation time (Unix ms).
    pub created_at_ms: i64,
    /// Final text.
    pub text: String,
    /// Raw transcription.
    pub raw_text: String,
    /// Engine name.
    pub engine: String,
    /// Language code.
    pub language: Option<String>,
    /// Audio duration in ms.
    pub duration_ms: i64,
    /// Target application.
    pub target_app: Option<String>,
    /// Whether the text was pasted.
    pub pasted: bool,
    /// Audio kept because the dictation could not be transcribed ("Retry").
    pub audio_path: Option<String>,
}

const COLS: &str =
    "id, created_at, text, raw_text, engine, language, duration_ms, target_app, pasted, audio_path";

fn map_row(r: &Row<'_>) -> rusqlite::Result<HistoryEntry> {
    Ok(HistoryEntry {
        id: HistoryId(r.get(0)?),
        created_at_ms: r.get(1)?,
        text: r.get(2)?,
        raw_text: r.get(3)?,
        engine: r.get(4)?,
        language: r.get(5)?,
        duration_ms: r.get(6)?,
        target_app: r.get(7)?,
        pasted: r.get(8)?,
        audio_path: r.get(9)?,
    })
}

impl Storage {
    /// Adds a history entry.
    pub fn add_history(&self, e: NewHistoryEntry) -> Result<HistoryId, StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO history (created_at, text, raw_text, engine, language, duration_ms, target_app, pasted, audio_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                e.created_at_ms,
                e.text,
                e.raw_text,
                e.engine,
                e.language,
                e.duration_ms,
                e.target_app,
                e.pasted,
                e.audio_path
            ],
        )?;
        Ok(HistoryId(conn.last_insert_rowid()))
    }

    /// Lists entries newest first, optionally filtered by a case-insensitive text search.
    pub fn list_history(
        &self,
        query: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<HistoryEntry>, StorageError> {
        let conn = self.conn()?;
        let pattern = query
            .filter(|q| !q.is_empty())
            .map(like_pattern)
            .unwrap_or_else(|| "%".to_string());
        let sql = format!(
            "SELECT {COLS} FROM history WHERE text LIKE ?1 ESCAPE '\\'
             ORDER BY created_at DESC, id DESC LIMIT ?2 OFFSET ?3"
        );
        let mut stmt = conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params![pattern, limit as i64, offset as i64], map_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// A cheap summary of the dictations (count, newest id, total text length): it changes
    /// when one is added, removed or rewritten, so screens can skip reloading them all.
    pub fn history_fingerprint(&self) -> Result<(i64, i64, i64), StorageError> {
        let conn = self.conn()?;
        Ok(conn.query_row(
            "SELECT COUNT(*), COALESCE(MAX(id), 0), COALESCE(SUM(LENGTH(text)), 0) FROM history",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
    }

    /// Lists every entry, oldest first (for exports and all-time statistics).
    pub fn list_all_history(&self) -> Result<Vec<HistoryEntry>, StorageError> {
        let conn = self.conn()?;
        let sql = format!("SELECT {COLS} FROM history ORDER BY created_at ASC, id ASC");
        let mut stmt = conn.prepare_cached(&sql)?;
        let rows = stmt.query_map([], map_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Replaces the text of an entry (the raw text is kept).
    /// One entry.
    pub fn get_history(&self, id: HistoryId) -> Result<Option<HistoryEntry>, StorageError> {
        let conn = self.conn()?;
        let sql = format!("SELECT {COLS} FROM history WHERE id = ?1");
        let mut stmt = conn.prepare_cached(&sql)?;
        let mut rows = stmt.query_map([id.0], map_row)?;
        Ok(rows.next().transpose()?)
    }

    /// Stores the text of a dictation that was retried, and forgets its audio.
    pub fn set_history_transcribed(
        &self,
        id: HistoryId,
        text: &str,
        raw_text: &str,
    ) -> Result<(), StorageError> {
        self.conn()?.execute(
            "UPDATE history SET text = ?1, raw_text = ?2, audio_path = NULL WHERE id = ?3",
            params![text, raw_text, id.0],
        )?;
        Ok(())
    }

    /// Forgets the audio of entries whose file no longer exists.
    pub fn forget_history_audio(&self, path: &str) -> Result<(), StorageError> {
        self.conn()?.execute(
            "UPDATE history SET audio_path = NULL WHERE audio_path = ?1",
            [path],
        )?;
        Ok(())
    }

    pub fn update_history_text(&self, id: HistoryId, text: &str) -> Result<(), StorageError> {
        let n = self.conn()?.execute(
            "UPDATE history SET text = ?1 WHERE id = ?2",
            params![text, id.0],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound("history entry"));
        }
        Ok(())
    }

    /// Deletes several entries in one transaction; returns how many existed. With
    /// `keep_stats`, their figures stay in the statistics.
    pub fn delete_history(
        &self,
        ids: &[HistoryId],
        keep_stats: bool,
    ) -> Result<usize, StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut n = 0;
        {
            let mut stmt = tx.prepare("DELETE FROM history WHERE id = ?1")?;
            for id in ids {
                if keep_stats {
                    archive_dictations(&tx, "id = ?1", [id.0])?;
                }
                n += stmt.execute([id.0])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Deletes the whole history. With `keep_stats`, its figures stay in the statistics.
    pub fn delete_all_history(&self, keep_stats: bool) -> Result<usize, StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        if keep_stats {
            archive_dictations(&tx, "1", [])?;
        }
        let n = tx.execute("DELETE FROM history", [])?;
        tx.commit()?;
        Ok(n)
    }

    /// Applies the retention policy. Does nothing if the clock went backwards
    /// (`now_ms` earlier than the newest entry). With `keep_stats`, the figures of the removed
    /// entries stay in the statistics.
    pub fn prune_history(
        &self,
        retention: Retention,
        now_ms: i64,
        keep_stats: bool,
    ) -> Result<usize, StorageError> {
        let days = match retention {
            Retention::Forever => return Ok(0),
            Retention::Last100 => None,
            Retention::Days3 => Some(3),
            Retention::Weeks2 => Some(14),
            Retention::Months3 => Some(90),
        };
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let newest: Option<i64> =
            tx.query_row("SELECT MAX(created_at) FROM history", [], |r| r.get(0))?;
        match newest {
            None => return Ok(0),
            Some(newest) if now_ms < newest => return Ok(0),
            Some(_) => {}
        }
        let n = match days {
            None => {
                let clause = "id NOT IN
                     (SELECT id FROM history ORDER BY created_at DESC, id DESC LIMIT 100)";
                if keep_stats {
                    archive_dictations(&tx, clause, [])?;
                }
                tx.execute(&format!("DELETE FROM history WHERE {clause}"), [])?
            }
            Some(d) => {
                let before = now_ms.saturating_sub(d * DAY_MS);
                if keep_stats {
                    archive_dictations(&tx, "created_at < ?1", [before])?;
                }
                tx.execute("DELETE FROM history WHERE created_at < ?1", [before])?
            }
        };
        tx.commit()?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store as store;

    fn new(at: i64, text: &str) -> NewHistoryEntry {
        NewHistoryEntry {
            created_at_ms: at,
            text: text.into(),
            raw_text: text.into(),
            engine: "parakeet".into(),
            language: Some("fr".into()),
            duration_ms: 1000,
            target_app: None,
            pasted: true,
            audio_path: None,
        }
    }

    #[test]
    fn add_list_order_and_fields() {
        let (_t, s) = store();
        s.add_history(new(10, "old")).unwrap();
        let id = s.add_history(new(20, "new")).unwrap();
        let all = s.list_history(None, 10, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, id);
        assert_eq!(all[0].language.as_deref(), Some("fr"));
        assert!(all[0].pasted && all[0].target_app.is_none());
        assert_eq!(s.list_history(None, 1, 1).unwrap()[0].text, "old");
    }

    #[test]
    fn search_is_case_insensitive_and_escaped() {
        let (_t, s) = store();
        s.add_history(new(1, "Hello World")).unwrap();
        s.add_history(new(2, "100% sure")).unwrap();
        assert_eq!(s.list_history(Some("hello"), 10, 0).unwrap().len(), 1);
        assert_eq!(s.list_history(Some("%"), 10, 0).unwrap().len(), 1);
        assert_eq!(s.list_history(Some("_"), 10, 0).unwrap().len(), 0);
        assert_eq!(s.list_history(Some(""), 10, 0).unwrap().len(), 2);
    }

    #[test]
    fn list_all_is_oldest_first() {
        let (_t, s) = store();
        s.add_history(new(20, "b")).unwrap();
        s.add_history(new(10, "a")).unwrap();
        let all = s.list_all_history().unwrap();
        assert_eq!(
            all.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn update_text_keeps_raw() {
        let (_t, s) = store();
        let id = s.add_history(new(1, "a")).unwrap();
        s.update_history_text(id, "b").unwrap();
        let e = &s.list_history(None, 1, 0).unwrap()[0];
        assert_eq!((e.text.as_str(), e.raw_text.as_str()), ("b", "a"));
        assert!(matches!(
            s.update_history_text(HistoryId(999), "x"),
            Err(StorageError::NotFound(_))
        ));
    }

    #[test]
    fn batch_and_full_delete() {
        let (_t, s) = store();
        let a = s.add_history(new(1, "a")).unwrap();
        let b = s.add_history(new(2, "b")).unwrap();
        s.add_history(new(3, "c")).unwrap();
        assert_eq!(s.delete_history(&[a, b, HistoryId(999)], false).unwrap(), 2);
        assert_eq!(s.delete_all_history(false).unwrap(), 1);
        assert!(s.list_history(None, 10, 0).unwrap().is_empty());
    }

    #[test]
    fn prune_forever_does_nothing() {
        let (_t, s) = store();
        s.add_history(new(0, "a")).unwrap();
        assert_eq!(
            s.prune_history(Retention::Forever, i64::MAX / 2, false)
                .unwrap(),
            0
        );
    }

    #[test]
    fn prune_last_100() {
        let (_t, s) = store();
        for i in 0..105 {
            s.add_history(new(i, "x")).unwrap();
        }
        assert_eq!(s.prune_history(Retention::Last100, 1000, false).unwrap(), 5);
        let left = s.list_history(None, 500, 0).unwrap();
        assert_eq!(left.len(), 100);
        assert_eq!(left.last().unwrap().created_at_ms, 5);
    }

    #[test]
    fn prune_by_age() {
        for (ret, days) in [
            (Retention::Days3, 3),
            (Retention::Weeks2, 14),
            (Retention::Months3, 90),
        ] {
            let (_t, s) = store();
            let now = 1_000 * DAY_MS;
            s.add_history(new(now - (days + 1) * DAY_MS, "old"))
                .unwrap();
            s.add_history(new(now - days * DAY_MS, "edge")).unwrap();
            s.add_history(new(now, "fresh")).unwrap();
            assert_eq!(s.prune_history(ret, now, false).unwrap(), 1);
            assert_eq!(s.list_history(None, 10, 0).unwrap().len(), 2);
        }
    }

    #[test]
    fn prune_clock_jump_guard() {
        let (_t, s) = store();
        let now = 1_000 * DAY_MS;
        s.add_history(new(now - 100 * DAY_MS, "old")).unwrap();
        s.add_history(new(now + DAY_MS, "future")).unwrap();
        assert_eq!(s.prune_history(Retention::Days3, now, false).unwrap(), 0);
        assert_eq!(s.list_history(None, 10, 0).unwrap().len(), 2);
    }
}
