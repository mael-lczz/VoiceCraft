//! Figures behind the statistics: live dictations and meetings, plus the figures kept from
//! deleted ones (`stats_archive`, never any text). "Reset my statistics" empties the archive and
//! leaves a `reset` row: what started before it no longer counts.

use crate::{Storage, StorageError};
use rusqlite::{Connection, Params};

/// What a dictation counts for in the statistics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictationStat {
    /// Creation time (Unix ms).
    pub created_at_ms: i64,
    /// Words of the final text.
    pub words: usize,
    /// Audio duration in ms.
    pub duration_ms: i64,
    /// Application the text was pasted into.
    pub target_app: Option<String>,
    /// Detected language code.
    pub language: Option<String>,
}

/// What a meeting counts for in the statistics: `(started_at_ms, ended_at_ms)`.
pub type MeetingStat = (i64, Option<i64>);

/// Words of a text (runs of non-blank characters).
pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Copies the figures of the dictations matching `clause` into the archive.
pub(crate) fn archive_dictations(
    conn: &Connection,
    clause: &str,
    params: impl Params,
) -> Result<(), StorageError> {
    let sql = format!(
        "SELECT created_at, text, duration_ms, target_app, language FROM history WHERE {clause}"
    );
    let rows: Vec<DictationStat> = {
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(params, |r| {
            let text: String = r.get(1)?;
            Ok(DictationStat {
                created_at_ms: r.get(0)?,
                words: count_words(&text),
                duration_ms: r.get(2)?,
                target_app: r.get(3)?,
                language: r.get(4)?,
            })
        })?;
        rows.collect::<Result<_, _>>()?
    };
    let mut insert = conn.prepare_cached(
        "INSERT INTO stats_archive (kind, at, words, duration_ms, target_app, language)
         VALUES ('dictation', ?1, ?2, ?3, ?4, ?5)",
    )?;
    for d in rows {
        insert.execute(rusqlite::params![
            d.created_at_ms,
            i64::try_from(d.words).unwrap_or(i64::MAX),
            d.duration_ms,
            d.target_app,
            d.language
        ])?;
    }
    Ok(())
}

/// Copies the times of the meeting `id` into the archive (merged meetings do not count).
pub(crate) fn archive_meeting(conn: &Connection, id: i64) -> Result<(), StorageError> {
    conn.execute(
        "INSERT INTO stats_archive (kind, at, ended_at)
         SELECT 'meeting', started_at, ended_at FROM meetings
         WHERE id = ?1 AND merged_from = '[]'",
        [id],
    )?;
    Ok(())
}

/// Start of the counted period: the last reset, or 0.
fn reset_at(conn: &Connection) -> Result<i64, StorageError> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(at), 0) FROM stats_archive WHERE kind = 'reset'",
        [],
        |r| r.get(0),
    )?)
}

impl Storage {
    /// Every dictation that counts in the statistics, kept figures included, oldest first.
    pub fn dictation_stats(&self) -> Result<Vec<DictationStat>, StorageError> {
        let conn = self.conn()?;
        let since = reset_at(&conn)?;
        let mut out: Vec<DictationStat> = {
            let mut stmt = conn.prepare_cached(
                "SELECT at, words, duration_ms, target_app, language FROM stats_archive
                 WHERE kind = 'dictation' AND at >= ?1",
            )?;
            let rows = stmt.query_map([since], |r| {
                Ok(DictationStat {
                    created_at_ms: r.get(0)?,
                    words: usize::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                    duration_ms: r.get(2)?,
                    target_app: r.get(3)?,
                    language: r.get(4)?,
                })
            })?;
            rows.collect::<Result<_, _>>()?
        };
        let mut stmt = conn.prepare_cached(
            "SELECT created_at, text, duration_ms, target_app, language FROM history
             WHERE created_at >= ?1",
        )?;
        let rows = stmt.query_map([since], |r| {
            let text: String = r.get(1)?;
            Ok(DictationStat {
                created_at_ms: r.get(0)?,
                words: count_words(&text),
                duration_ms: r.get(2)?,
                target_app: r.get(3)?,
                language: r.get(4)?,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
        out.sort_by_key(|d| d.created_at_ms);
        Ok(out)
    }

    /// Every meeting that counts in the statistics (merged meetings repeat their sources, so
    /// they do not count), kept figures included.
    pub fn meeting_stats(&self) -> Result<Vec<MeetingStat>, StorageError> {
        let conn = self.conn()?;
        let since = reset_at(&conn)?;
        let mut stmt = conn.prepare_cached(
            "SELECT at, ended_at FROM stats_archive WHERE kind = 'meeting' AND at >= ?1
             UNION ALL
             SELECT started_at, ended_at FROM meetings WHERE merged_from = '[]'
             AND started_at >= ?1",
        )?;
        let rows = stmt.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Starts the statistics again from `now_ms`: kept figures are dropped and what exists
    /// stops counting. Dictations and meetings themselves are not touched.
    pub fn reset_stats(&self, now_ms: i64) -> Result<(), StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM stats_archive", [])?;
        tx.execute(
            "INSERT INTO stats_archive (kind, at) VALUES ('reset', ?1)",
            [now_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// A cheap summary of the kept figures (count, newest id): it changes when figures are
    /// kept or the statistics are reset.
    pub fn stats_fingerprint(&self) -> Result<(i64, i64), StorageError> {
        let conn = self.conn()?;
        Ok(conn.query_row(
            "SELECT COUNT(*), COALESCE(MAX(id), 0) FROM stats_archive",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }
}

#[cfg(test)]
mod tests {
    use crate::test_store as store;
    use crate::{NewHistoryEntry, NewMeeting};
    use cv_domain::Retention;

    fn dictation(at: i64, text: &str) -> NewHistoryEntry {
        NewHistoryEntry {
            created_at_ms: at,
            text: text.into(),
            raw_text: text.into(),
            engine: "e".into(),
            language: Some("fr".into()),
            duration_ms: 1_000,
            target_app: Some("app".into()),
            pasted: true,
            audio_path: None,
        }
    }

    #[test]
    fn deleted_dictations_keep_their_figures_only_when_asked() {
        let (_t, s) = store();
        let a = s.add_history(dictation(1, "un deux trois")).unwrap();
        let b = s.add_history(dictation(2, "quatre")).unwrap();
        s.add_history(dictation(3, "cinq six")).unwrap();
        s.delete_history(&[a], true).unwrap();
        s.delete_history(&[b], false).unwrap();
        let stats = s.dictation_stats().unwrap();
        assert_eq!(
            stats
                .iter()
                .map(|d| (d.created_at_ms, d.words))
                .collect::<Vec<_>>(),
            [(1, 3), (3, 2)]
        );
        assert_eq!(stats[0].target_app.as_deref(), Some("app"));
        assert_eq!(stats[0].language.as_deref(), Some("fr"));
        assert_eq!(stats[0].duration_ms, 1_000);
        // The archive holds no text.
        let texts: i64 = s
            .conn()
            .unwrap()
            .query_row(
                "SELECT COUNT(*) FROM stats_archive WHERE language = 'fr'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(texts, 1);

        s.delete_all_history(true).unwrap();
        assert!(s.list_history(None, 10, 0).unwrap().is_empty());
        assert_eq!(s.dictation_stats().unwrap().len(), 2);
        s.add_history(dictation(4, "x")).unwrap();
        s.delete_all_history(false).unwrap();
        assert_eq!(s.dictation_stats().unwrap().len(), 2);
    }

    #[test]
    fn retention_keeps_figures_when_asked() {
        let (_t, s) = store();
        for i in 0..103 {
            s.add_history(dictation(i, "a b")).unwrap();
        }
        assert_eq!(s.prune_history(Retention::Last100, 1_000, true).unwrap(), 3);
        assert_eq!(s.dictation_stats().unwrap().len(), 103);
        s.add_history(dictation(200, "c")).unwrap();
        assert_eq!(
            s.prune_history(Retention::Last100, 1_000, false).unwrap(),
            1
        );
        assert_eq!(s.dictation_stats().unwrap().len(), 103);
    }

    #[test]
    fn deleted_meetings_keep_their_times_and_merges_never_count() {
        let (_t, s) = store();
        let new = |at| NewMeeting {
            title: "m".into(),
            started_at_ms: at,
        };
        let a = s.create_meeting(new(10)).unwrap();
        let b = s.create_meeting(new(20)).unwrap();
        s.set_meeting_end(a, 15).unwrap();
        s.set_meeting_end(b, 30).unwrap();
        let merged = s.create_merged_meeting("f", &[a, b]).unwrap();
        let mut live = s.meeting_stats().unwrap();
        live.sort();
        assert_eq!(live, [(10, Some(15)), (20, Some(30))]);
        s.delete_meetings(&[a, merged], true).unwrap();
        s.delete_meetings(&[b], false).unwrap();
        assert_eq!(s.meeting_stats().unwrap(), [(10, Some(15))]);
    }

    #[test]
    fn reset_starts_again_and_keeps_the_data() {
        let (_t, s) = store();
        let a = s.add_history(dictation(1, "a b")).unwrap();
        s.add_history(dictation(2, "c")).unwrap();
        s.delete_history(&[a], true).unwrap();
        let m = s
            .create_meeting(NewMeeting {
                title: "m".into(),
                started_at_ms: 3,
            })
            .unwrap();
        let before = s.stats_fingerprint().unwrap();
        s.reset_stats(10).unwrap();
        assert_ne!(s.stats_fingerprint().unwrap(), before);
        assert!(s.dictation_stats().unwrap().is_empty());
        assert!(s.meeting_stats().unwrap().is_empty());
        assert_eq!(s.list_history(None, 10, 0).unwrap().len(), 1);
        assert!(s.get_meeting(m).is_ok());
        // What comes after the reset counts; a later reset wins.
        s.add_history(dictation(11, "d")).unwrap();
        assert_eq!(s.dictation_stats().unwrap().len(), 1);
        s.reset_stats(20).unwrap();
        assert!(s.dictation_stats().unwrap().is_empty());
    }
}
