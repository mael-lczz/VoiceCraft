//! Meetings, their segments, and merging (D19).

use crate::{Storage, StorageError, like_pattern};
use cv_domain::{FolderId, MeetingId, PromptId, SegmentId};
use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params};

/// Lifecycle of a meeting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeetingStatus {
    /// Audio is being captured.
    Recording,
    /// Audio is being transcribed.
    Transcribing,
    /// Finished.
    Done,
    /// Failed.
    Failed,
}

impl MeetingStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Recording => "recording",
            Self::Transcribing => "transcribing",
            Self::Done => "done",
            Self::Failed => "failed",
        }
    }

    fn parse(s: &str) -> Result<Self, StorageError> {
        match s {
            "recording" => Ok(Self::Recording),
            "transcribing" => Ok(Self::Transcribing),
            "done" => Ok(Self::Done),
            "failed" => Ok(Self::Failed),
            other => Err(StorageError::InvalidData(format!(
                "meeting status {other:?}"
            ))),
        }
    }
}

/// Who spoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SegmentSource {
    /// The user (microphone).
    Me,
    /// Other participants (system audio).
    Them,
    /// A transcribed audio or video file (speakers not told apart).
    File,
}

impl SegmentSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Me => "me",
            Self::Them => "them",
            Self::File => "file",
        }
    }

    fn parse(s: &str) -> Result<Self, StorageError> {
        match s {
            "me" => Ok(Self::Me),
            "them" => Ok(Self::Them),
            "file" => Ok(Self::File),
            other => Err(StorageError::InvalidData(format!(
                "segment source {other:?}"
            ))),
        }
    }
}

/// A stored meeting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meeting {
    /// Row id.
    pub id: MeetingId,
    /// Title.
    pub title: String,
    /// Start time (Unix ms).
    pub started_at_ms: i64,
    /// End time (Unix ms).
    pub ended_at_ms: Option<i64>,
    /// Status.
    pub status: MeetingStatus,
    /// The user's own notes.
    pub my_notes: String,
    /// Generated summary.
    pub summary: Option<String>,
    /// Prompt used for the summary.
    pub summary_prompt_id: Option<PromptId>,
    /// Language of the summary.
    pub summary_language: Option<String>,
    /// Source meetings if this one was merged.
    pub merged_from: Vec<MeetingId>,
    /// Folder the meeting is in.
    pub folder: Option<FolderId>,
    /// Why the last summary could not be written (a `FailureKind` key), until one is.
    pub summary_error: Option<String>,
}

/// Data for a new meeting (status starts as `Recording`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMeeting {
    /// Title.
    pub title: String,
    /// Start time (Unix ms).
    pub started_at_ms: i64,
}

/// A transcribed piece of a meeting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Row id.
    pub id: SegmentId,
    /// Owning meeting.
    pub meeting_id: MeetingId,
    /// Speaker side.
    pub source: SegmentSource,
    /// Start offset from meeting start, ms.
    pub start_ms: i64,
    /// End offset from meeting start, ms.
    pub end_ms: i64,
    /// Text.
    pub text: String,
    /// Speaker index (0-based) among the other participants, when identified.
    pub speaker: Option<u32>,
}

/// Data for a new segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSegment {
    /// Owning meeting.
    pub meeting_id: MeetingId,
    /// Speaker side.
    pub source: SegmentSource,
    /// Start offset, ms.
    pub start_ms: i64,
    /// End offset, ms.
    pub end_ms: i64,
    /// Text.
    pub text: String,
    /// Speaker index (0-based) among the other participants, when identified.
    pub speaker: Option<u32>,
}

const COLS: &str = "id, title, started_at, ended_at, status, my_notes, summary, \
                    summary_prompt_id, summary_language, merged_from, folder_id, summary_error";

fn map_meeting(r: &Row<'_>) -> rusqlite::Result<Result<Meeting, StorageError>> {
    let status: String = r.get(4)?;
    let merged: String = r.get(9)?;
    let id: i64 = r.get(0)?;
    let title: String = r.get(1)?;
    let started_at_ms: i64 = r.get(2)?;
    let ended_at_ms: Option<i64> = r.get(3)?;
    let my_notes: String = r.get(5)?;
    let summary: Option<String> = r.get(6)?;
    let prompt: Option<i64> = r.get(7)?;
    let summary_language: Option<String> = r.get(8)?;
    let folder: Option<i64> = r.get(10)?;
    let summary_error: Option<String> = r.get(11)?;
    Ok((|| {
        Ok(Meeting {
            id: MeetingId(id),
            title,
            started_at_ms,
            ended_at_ms,
            status: MeetingStatus::parse(&status)?,
            my_notes,
            summary,
            summary_prompt_id: prompt.map(PromptId),
            summary_language,
            merged_from: serde_json::from_str(&merged)?,
            folder: folder.map(FolderId),
            summary_error,
        })
    })())
}

fn fetch_meeting(conn: &Connection, id: MeetingId) -> Result<Meeting, StorageError> {
    let sql = format!("SELECT {COLS} FROM meetings WHERE id = ?1");
    conn.query_row(&sql, [id.0], map_meeting)
        .optional()?
        .ok_or(StorageError::MeetingNotFound(id))?
}

fn update_one(
    conn: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
    id: MeetingId,
) -> Result<(), StorageError> {
    if conn.execute(sql, args)? == 0 {
        return Err(StorageError::MeetingNotFound(id));
    }
    Ok(())
}

impl Storage {
    /// Creates a meeting in `Recording` state.
    pub fn create_meeting(&self, m: NewMeeting) -> Result<MeetingId, StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO meetings (title, started_at, status) VALUES (?1, ?2, 'recording')",
            params![m.title, m.started_at_ms],
        )?;
        Ok(MeetingId(conn.last_insert_rowid()))
    }

    /// Fetches a meeting.
    pub fn get_meeting(&self, id: MeetingId) -> Result<Meeting, StorageError> {
        let conn = self.conn()?;
        fetch_meeting(&conn, id)
    }

    /// Lists meetings newest first; the search looks in title, summary and segment text.
    pub fn list_meetings(
        &self,
        query: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Meeting>, StorageError> {
        self.list_meetings_in(query, None, limit, offset)
    }

    /// Like [`Storage::list_meetings`], only the meetings of `folder` when one is given.
    pub fn list_meetings_in(
        &self,
        query: Option<&str>,
        folder: Option<FolderId>,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Meeting>, StorageError> {
        let conn = self.conn()?;
        let search = query.filter(|q| !q.is_empty());
        let mut filters = Vec::new();
        if folder.is_some() {
            filters.push("folder_id = ?4");
        }
        if search.is_some() {
            filters.push(
                "(title LIKE ?3 ESCAPE '\\' OR summary LIKE ?3 ESCAPE '\\'
                 OR EXISTS (SELECT 1 FROM meeting_segments s
                            WHERE s.meeting_id = meetings.id AND s.text LIKE ?3 ESCAPE '\\'))",
            );
        }
        let filter = if filters.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", filters.join(" AND "))
        };
        let sql = format!(
            "SELECT {COLS} FROM meetings {filter}
             ORDER BY started_at DESC, id DESC LIMIT ?1 OFFSET ?2"
        );
        let mut stmt = conn.prepare(&sql)?;
        let (limit, offset) = (limit as i64, offset as i64);
        let pattern = search.map(like_pattern).unwrap_or_default();
        let folder = folder.map_or(0, |f| f.0);
        // SQLite counts parameters up to the highest number used: each shape binds that many.
        let rows = match (search.is_some(), folder != 0) {
            (false, false) => stmt
                .query_map(params![limit, offset], map_meeting)?
                .collect::<Vec<_>>(),
            (true, false) => stmt
                .query_map(params![limit, offset, pattern], map_meeting)?
                .collect(),
            (_, true) => stmt
                .query_map(params![limit, offset, pattern, folder], map_meeting)?
                .collect(),
        };
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Changes the status.
    pub fn update_meeting_status(
        &self,
        id: MeetingId,
        status: MeetingStatus,
    ) -> Result<(), StorageError> {
        let conn = self.conn()?;
        update_one(
            &conn,
            "UPDATE meetings SET status = ?1 WHERE id = ?2",
            params![status.as_str(), id.0],
            id,
        )
    }

    /// Sets the end time.
    pub fn set_meeting_end(&self, id: MeetingId, ended_at_ms: i64) -> Result<(), StorageError> {
        let conn = self.conn()?;
        update_one(
            &conn,
            "UPDATE meetings SET ended_at = ?1 WHERE id = ?2",
            params![ended_at_ms, id.0],
            id,
        )
    }

    /// Renames a meeting.
    pub fn update_meeting_title(&self, id: MeetingId, title: &str) -> Result<(), StorageError> {
        let conn = self.conn()?;
        update_one(
            &conn,
            "UPDATE meetings SET title = ?1 WHERE id = ?2",
            params![title, id.0],
            id,
        )
    }

    /// Replaces the user's notes.
    pub fn update_my_notes(&self, id: MeetingId, notes: &str) -> Result<(), StorageError> {
        let conn = self.conn()?;
        update_one(
            &conn,
            "UPDATE meetings SET my_notes = ?1 WHERE id = ?2",
            params![notes, id.0],
            id,
        )
    }

    /// Stores a summary with the prompt and language that produced it.
    pub fn set_summary(
        &self,
        id: MeetingId,
        text: &str,
        prompt_id: Option<PromptId>,
        language: Option<&str>,
    ) -> Result<(), StorageError> {
        let conn = self.conn()?;
        update_one(
            &conn,
            "UPDATE meetings SET summary = ?1, summary_prompt_id = ?2, summary_language = ?3,
             summary_error = NULL WHERE id = ?4",
            params![text, prompt_id.map(|p| p.0), language, id.0],
            id,
        )
    }

    /// Records why the summary could not be written (`None` clears it).
    pub fn set_summary_error(
        &self,
        id: MeetingId,
        error: Option<&str>,
    ) -> Result<(), StorageError> {
        let conn = self.conn()?;
        update_one(
            &conn,
            "UPDATE meetings SET summary_error = ?1 WHERE id = ?2",
            params![error, id.0],
            id,
        )
    }

    /// Adds a segment.
    pub fn add_segment(&self, s: NewSegment) -> Result<SegmentId, StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO meeting_segments (meeting_id, source, start_ms, end_ms, text, speaker)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                s.meeting_id.0,
                s.source.as_str(),
                s.start_ms,
                s.end_ms,
                s.text,
                s.speaker
            ],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                StorageError::MeetingNotFound(s.meeting_id)
            }
            other => other.into(),
        })?;
        Ok(SegmentId(conn.last_insert_rowid()))
    }

    /// Sets (or clears) the speaker of a segment.
    pub fn set_segment_speaker(
        &self,
        id: SegmentId,
        speaker: Option<u32>,
    ) -> Result<(), StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE meeting_segments SET speaker = ?1 WHERE id = ?2",
            params![speaker, id.0],
        )?;
        Ok(())
    }

    /// Who said a segment, as told by the voices (the text is left alone).
    pub fn set_segment_who(
        &self,
        id: SegmentId,
        source: SegmentSource,
        speaker: Option<u32>,
    ) -> Result<(), StorageError> {
        let speaker = speaker.filter(|_| source != SegmentSource::Me);
        self.conn()?.execute(
            "UPDATE meeting_segments SET source = ?1, speaker = ?2 WHERE id = ?3",
            params![source.as_str(), speaker, id.0],
        )?;
        Ok(())
    }

    /// Replaces the names given to the speakers of a meeting.
    pub fn replace_speaker_names(
        &self,
        meeting: MeetingId,
        names: &HashMap<u32, String>,
    ) -> Result<(), StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM meeting_speakers WHERE meeting_id = ?1",
            [meeting.0],
        )?;
        for (speaker, name) in names {
            tx.execute(
                "INSERT INTO meeting_speakers (meeting_id, speaker, name) VALUES (?1, ?2, ?3)",
                params![meeting.0, speaker, name],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Names the user gave to speakers of a meeting (speaker index → name).
    pub fn speaker_names(&self, meeting: MeetingId) -> Result<HashMap<u32, String>, StorageError> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT speaker, name FROM meeting_speakers WHERE meeting_id = ?1")?;
        let rows = stmt.query_map([meeting.0], |r| {
            Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            out.insert(k, v);
        }
        Ok(out)
    }

    /// Renames a speaker; an empty name restores the default label.
    pub fn set_speaker_name(
        &self,
        meeting: MeetingId,
        speaker: u32,
        name: &str,
    ) -> Result<(), StorageError> {
        let conn = self.conn()?;
        let name = name.trim();
        if name.is_empty() {
            conn.execute(
                "DELETE FROM meeting_speakers WHERE meeting_id = ?1 AND speaker = ?2",
                params![meeting.0, speaker],
            )?;
            return Ok(());
        }
        conn.execute(
            "INSERT INTO meeting_speakers (meeting_id, speaker, name) VALUES (?1, ?2, ?3)
             ON CONFLICT(meeting_id, speaker) DO UPDATE SET name = excluded.name",
            params![meeting.0, speaker, name],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                StorageError::MeetingNotFound(meeting)
            }
            other => other.into(),
        })?;
        Ok(())
    }

    /// Corrects a segment: its text, who said it (`source`) and, for the other participants,
    /// which speaker. Returns whether the segment existed.
    pub fn update_segment(
        &self,
        id: SegmentId,
        text: &str,
        source: SegmentSource,
        speaker: Option<u32>,
    ) -> Result<bool, StorageError> {
        let conn = self.conn()?;
        let speaker = if source == SegmentSource::Me {
            None
        } else {
            speaker
        };
        Ok(conn.execute(
            "UPDATE meeting_segments SET text = ?1, source = ?2, speaker = ?3 WHERE id = ?4",
            params![text, source.as_str(), speaker, id.0],
        )? > 0)
    }

    /// Replaces every segment of a meeting in one transaction (a new transcription of its
    /// recording). The names given to speakers are dropped: the new speaker numbers may not
    /// match the old ones.
    pub fn replace_segments(
        &self,
        meeting: MeetingId,
        segments: &[NewSegment],
    ) -> Result<(), StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        if fetch_meeting(&tx, meeting).is_err() {
            return Err(StorageError::MeetingNotFound(meeting));
        }
        tx.execute(
            "DELETE FROM meeting_segments WHERE meeting_id = ?1",
            [meeting.0],
        )?;
        tx.execute(
            "DELETE FROM meeting_speakers WHERE meeting_id = ?1",
            [meeting.0],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO meeting_segments (meeting_id, source, start_ms, end_ms, text, speaker)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for s in segments {
                stmt.execute(params![
                    meeting.0,
                    s.source.as_str(),
                    s.start_ms,
                    s.end_ms,
                    s.text,
                    s.speaker
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// A cheap summary of the meetings (count, newest id, sum of their start and end times):
    /// it changes when one is added, removed or ends, not when a line is transcribed.
    pub fn meetings_fingerprint(&self) -> Result<(i64, i64, i64), StorageError> {
        let conn = self.conn()?;
        Ok(conn.query_row(
            "SELECT COUNT(*), COALESCE(MAX(id), 0),
                    COALESCE(SUM(started_at + COALESCE(ended_at, 0)), 0) FROM meetings",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
    }

    /// Meetings left recording or transcribing (the app stopped before they were finished),
    /// oldest first.
    pub fn unfinished_meetings(&self) -> Result<Vec<Meeting>, StorageError> {
        let conn = self.conn()?;
        let sql = format!(
            "SELECT {COLS} FROM meetings WHERE status IN ('recording', 'transcribing')
             ORDER BY started_at, id"
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut out = Vec::new();
        for row in stmt.query_map([], map_meeting)? {
            out.push(row??);
        }
        Ok(out)
    }

    /// Deletes one segment (e.g. a microphone echo of the other participants).
    pub fn delete_segment(&self, id: SegmentId) -> Result<bool, StorageError> {
        let conn = self.conn()?;
        Ok(conn.execute("DELETE FROM meeting_segments WHERE id = ?1", [id.0])? > 0)
    }

    /// Lists the segments of a meeting ordered by start time.
    pub fn list_segments(&self, meeting_id: MeetingId) -> Result<Vec<Segment>, StorageError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, source, start_ms, end_ms, text, speaker FROM meeting_segments
             WHERE meeting_id = ?1 ORDER BY start_ms, id",
        )?;
        let rows = stmt.query_map([meeting_id.0], |r| {
            let source: String = r.get(2)?;
            Ok((
                Segment {
                    id: SegmentId(r.get(0)?),
                    meeting_id: MeetingId(r.get(1)?),
                    source: SegmentSource::Me,
                    start_ms: r.get(3)?,
                    end_ms: r.get(4)?,
                    text: r.get(5)?,
                    speaker: r.get(6)?,
                },
                source,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (mut seg, source) = row?;
            seg.source = SegmentSource::parse(&source)?;
            out.push(seg);
        }
        Ok(out)
    }

    /// Deletes meetings (and their segments) in one transaction; returns how many existed.
    /// With `keep_stats`, their times stay in the statistics.
    pub fn delete_meetings(
        &self,
        ids: &[MeetingId],
        keep_stats: bool,
    ) -> Result<usize, StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut n = 0;
        {
            let mut stmt = tx.prepare("DELETE FROM meetings WHERE id = ?1")?;
            for id in ids {
                if keep_stats {
                    crate::stats::archive_meeting(&tx, id.0)?;
                }
                n += stmt.execute([id.0])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Merges meetings into a new `Done` meeting; the originals are kept (D19).
    ///
    /// The new meeting spans min(start)..max(end). Sources are ordered by start time and their
    /// segments are copied with offsets shifted by `source.started_at - merged.started_at`.
    pub fn create_merged_meeting(
        &self,
        title: &str,
        sources: &[MeetingId],
    ) -> Result<MeetingId, StorageError> {
        let mut unique: Vec<MeetingId> = Vec::with_capacity(sources.len());
        for id in sources {
            if !unique.contains(id) {
                unique.push(*id);
            }
        }
        if unique.len() < 2 {
            return Err(StorageError::NotEnoughMeetings);
        }
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut metas = unique
            .iter()
            .map(|id| fetch_meeting(&tx, *id))
            .collect::<Result<Vec<_>, _>>()?;
        metas.sort_by_key(|m| (m.started_at_ms, m.id));
        let started = metas.iter().map(|m| m.started_at_ms).min().unwrap_or(0);
        let ended = metas
            .iter()
            .map(|m| m.ended_at_ms.unwrap_or(m.started_at_ms))
            .max()
            .unwrap_or(started);
        let merged_from: Vec<MeetingId> = metas.iter().map(|m| m.id).collect();
        tx.execute(
            "INSERT INTO meetings (title, started_at, ended_at, status, merged_from)
             VALUES (?1, ?2, ?3, 'done', ?4)",
            params![title, started, ended, serde_json::to_string(&merged_from)?],
        )?;
        let new_id = MeetingId(tx.last_insert_rowid());
        // Speakers get new numbers; those the user gave the same name are one person.
        let mut next: u32 = 0;
        let mut named: HashMap<String, u32> = HashMap::new();
        for m in &metas {
            let names: HashMap<u32, String> = {
                let mut stmt =
                    tx.prepare("SELECT speaker, name FROM meeting_speakers WHERE meeting_id = ?1")?;
                let rows = stmt.query_map([m.id.0], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<Result<_, _>>()?
            };
            let speakers: Vec<u32> = {
                let mut stmt = tx.prepare(
                    "SELECT speaker FROM meeting_segments
                     WHERE meeting_id = ?1 AND speaker IS NOT NULL
                     GROUP BY speaker ORDER BY MIN(start_ms)",
                )?;
                let rows = stmt.query_map([m.id.0], |r| r.get(0))?;
                rows.collect::<Result<_, _>>()?
            };
            let mut new_number: HashMap<u32, u32> = HashMap::new();
            for old in speakers {
                let name = names.get(&old).map(|n| n.trim().to_owned());
                let known = name.as_ref().and_then(|n| named.get(n).copied());
                let number = known.unwrap_or_else(|| {
                    next += 1;
                    next - 1
                });
                new_number.insert(old, number);
                if let Some(name) = name.filter(|_| known.is_none()) {
                    tx.execute(
                        "INSERT INTO meeting_speakers (meeting_id, speaker, name)
                         VALUES (?1, ?2, ?3)",
                        params![new_id.0, number, name],
                    )?;
                    named.insert(name, number);
                }
            }
            tx.execute(
                "INSERT INTO meeting_segments (meeting_id, source, start_ms, end_ms, text)
                 SELECT ?1, source, start_ms + ?2, end_ms + ?2, text
                 FROM meeting_segments WHERE meeting_id = ?3 AND speaker IS NULL
                 ORDER BY start_ms, id",
                params![new_id.0, m.started_at_ms - started, m.id.0],
            )?;
            for (old, number) in new_number {
                tx.execute(
                    "INSERT INTO meeting_segments
                         (meeting_id, source, start_ms, end_ms, text, speaker)
                     SELECT ?1, source, start_ms + ?2, end_ms + ?2, text, ?5
                     FROM meeting_segments WHERE meeting_id = ?3 AND speaker = ?4
                     ORDER BY start_ms, id",
                    params![new_id.0, m.started_at_ms - started, m.id.0, old, number],
                )?;
            }
        }
        tx.commit()?;
        Ok(new_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store as store;

    fn meeting(s: &Storage, title: &str, start: i64, end: Option<i64>) -> MeetingId {
        let id = s
            .create_meeting(NewMeeting {
                title: title.into(),
                started_at_ms: start,
            })
            .unwrap();
        if let Some(e) = end {
            s.set_meeting_end(id, e).unwrap();
        }
        id
    }

    fn seg(s: &Storage, m: MeetingId, source: SegmentSource, a: i64, b: i64, text: &str) {
        s.add_segment(NewSegment {
            meeting_id: m,
            source,
            start_ms: a,
            end_ms: b,
            text: text.into(),
            speaker: None,
        })
        .unwrap();
    }

    #[test]
    fn merging_keeps_the_speakers() {
        let (_d, s) = store();
        let (a, b) = (
            meeting(&s, "a", 0, Some(5_000)),
            meeting(&s, "b", 10_000, Some(15_000)),
        );
        let add = |m: MeetingId, start: i64, speaker: Option<u32>| {
            s.add_segment(NewSegment {
                meeting_id: m,
                source: if speaker.is_some() {
                    SegmentSource::Them
                } else {
                    SegmentSource::Me
                },
                start_ms: start,
                end_ms: start + 500,
                text: format!("{start}"),
                speaker,
            })
            .unwrap();
        };
        add(a, 0, Some(0));
        add(a, 1_000, Some(1));
        add(a, 2_000, None);
        add(b, 0, Some(0));
        add(b, 1_000, Some(1));
        s.set_speaker_name(a, 1, "Anna").unwrap();
        s.set_speaker_name(b, 0, "Anna").unwrap();
        s.set_speaker_name(b, 1, "Ben").unwrap();
        let merged = s.create_merged_meeting("m", &[a, b]).unwrap();
        let got: Vec<(i64, Option<u32>)> = s
            .list_segments(merged)
            .unwrap()
            .into_iter()
            .map(|x| (x.start_ms, x.speaker))
            .collect();
        // Anna is one person; the two unnamed "0" of other meetings are not mixed up.
        assert_eq!(
            got,
            vec![
                (0, Some(0)),
                (1_000, Some(1)),
                (2_000, None),
                (10_000, Some(1)),
                (11_000, Some(2))
            ]
        );
        assert_eq!(
            s.speaker_names(merged).unwrap(),
            HashMap::from([(1, "Anna".to_owned()), (2, "Ben".to_owned())])
        );
    }

    #[test]
    fn speakers_and_names_roundtrip() {
        let (_t, s) = store();
        let m = meeting(&s, "Weekly", 1000, None);
        let id = s
            .add_segment(NewSegment {
                meeting_id: m,
                source: SegmentSource::Them,
                start_ms: 0,
                end_ms: 2000,
                text: "hello".into(),
                speaker: Some(1),
            })
            .unwrap();
        seg(&s, m, SegmentSource::Me, 3000, 4000, "mine");
        let l = s.list_segments(m).unwrap();
        assert_eq!((l[0].speaker, l[1].speaker), (Some(1), None));
        s.set_segment_speaker(id, Some(0)).unwrap();
        assert_eq!(s.list_segments(m).unwrap()[0].speaker, Some(0));
        // Who said it, from the voices: the user's own lines carry no speaker number.
        s.set_segment_who(id, SegmentSource::Me, Some(3)).unwrap();
        let first = s.list_segments(m).unwrap()[0].clone();
        assert_eq!((first.source, first.speaker), (SegmentSource::Me, None));
        s.set_segment_who(id, SegmentSource::Them, Some(2)).unwrap();
        assert_eq!(s.list_segments(m).unwrap()[0].speaker, Some(2));
        s.set_speaker_name(m, 1, "Old").unwrap();
        s.replace_speaker_names(m, &HashMap::from([(2, "Anna".to_owned())]))
            .unwrap();
        assert_eq!(
            s.speaker_names(m).unwrap(),
            HashMap::from([(2, "Anna".to_owned())])
        );
        s.replace_speaker_names(m, &HashMap::new()).unwrap();
        s.set_segment_who(id, SegmentSource::Them, Some(0)).unwrap();

        assert!(s.speaker_names(m).unwrap().is_empty());
        s.set_speaker_name(m, 1, "  Alice ").unwrap();
        s.set_speaker_name(m, 1, "Alice B").unwrap();
        s.set_speaker_name(m, 0, "Bob").unwrap();
        let names = s.speaker_names(m).unwrap();
        assert_eq!(names.get(&1).map(String::as_str), Some("Alice B"));
        assert_eq!(names.len(), 2);
        s.set_speaker_name(m, 0, " ").unwrap();
        assert_eq!(s.speaker_names(m).unwrap().len(), 1);
        assert!(s.set_speaker_name(MeetingId(999), 0, "x").is_err());
        s.delete_meetings(&[m], false).unwrap();
        let n: i64 = s
            .conn()
            .unwrap()
            .query_row("SELECT count(*) FROM meeting_speakers", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn corrects_a_segment_and_me_has_no_speaker() {
        let (_t, s) = store();
        let m = meeting(&s, "M", 0, None);
        seg(&s, m, SegmentSource::Them, 0, 1000, "helo");
        let id = s.list_segments(m).unwrap()[0].id;
        assert!(
            s.update_segment(id, "hello", SegmentSource::Them, Some(2))
                .unwrap()
        );
        let got = &s.list_segments(m).unwrap()[0];
        assert_eq!(
            (got.text.as_str(), got.source, got.speaker),
            ("hello", SegmentSource::Them, Some(2))
        );
        assert!(
            s.update_segment(id, "hello", SegmentSource::Me, Some(2))
                .unwrap()
        );
        let got = &s.list_segments(m).unwrap()[0];
        assert_eq!((got.source, got.speaker), (SegmentSource::Me, None));
        assert!(
            !s.update_segment(SegmentId(9999), "x", SegmentSource::Me, None)
                .unwrap()
        );
    }

    #[test]
    fn replace_segments_swaps_all_lines_and_forgets_speaker_names() {
        let (_t, s) = store();
        let m = meeting(&s, "M", 0, None);
        let other = meeting(&s, "Other", 0, None);
        seg(&s, m, SegmentSource::Me, 0, 1000, "old");
        seg(&s, other, SegmentSource::Me, 0, 1000, "kept");
        s.set_speaker_name(m, 0, "Ana").unwrap();
        let new = |a: i64, text: &str, source| NewSegment {
            meeting_id: m,
            source,
            start_ms: a,
            end_ms: a + 500,
            text: text.into(),
            speaker: (source == SegmentSource::Them).then_some(1),
        };
        s.replace_segments(
            m,
            &[
                new(2000, "second", SegmentSource::Them),
                new(0, "first", SegmentSource::Me),
            ],
        )
        .unwrap();
        let texts: Vec<_> = s
            .list_segments(m)
            .unwrap()
            .into_iter()
            .map(|x| (x.text, x.speaker))
            .collect();
        assert_eq!(
            texts,
            vec![("first".into(), None), ("second".into(), Some(1))]
        );
        assert!(s.speaker_names(m).unwrap().is_empty());
        assert_eq!(s.list_segments(other).unwrap()[0].text, "kept");
        assert!(matches!(
            s.replace_segments(MeetingId(999), &[]),
            Err(StorageError::MeetingNotFound(_))
        ));
    }

    #[test]
    fn unfinished_meetings_are_the_recording_and_transcribing_ones() {
        let (_t, s) = store();
        let a = meeting(&s, "A", 10, None);
        let b = meeting(&s, "B", 5, None);
        let c = meeting(&s, "C", 1, None);
        s.update_meeting_status(b, MeetingStatus::Transcribing)
            .unwrap();
        s.update_meeting_status(c, MeetingStatus::Done).unwrap();
        let ids: Vec<_> = s
            .unfinished_meetings()
            .unwrap()
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, vec![b, a]);
    }

    #[test]
    fn lifecycle_and_updates() {
        let (_t, s) = store();
        let id = meeting(&s, "Weekly", 1000, None);
        let m = s.get_meeting(id).unwrap();
        assert_eq!(m.status, MeetingStatus::Recording);
        assert!(m.ended_at_ms.is_none() && m.merged_from.is_empty());
        s.set_meeting_end(id, 5000).unwrap();
        s.update_meeting_status(id, MeetingStatus::Transcribing)
            .unwrap();
        s.update_meeting_title(id, "Weekly sync").unwrap();
        s.update_my_notes(id, "notes").unwrap();
        s.set_summary(id, "sum", None, Some("fr")).unwrap();
        let m = s.get_meeting(id).unwrap();
        assert_eq!(m.ended_at_ms, Some(5000));
        assert_eq!(m.status, MeetingStatus::Transcribing);
        assert_eq!(
            (m.title.as_str(), m.my_notes.as_str()),
            ("Weekly sync", "notes")
        );
        assert_eq!(m.summary.as_deref(), Some("sum"));
        assert_eq!(m.summary_language.as_deref(), Some("fr"));
        assert!(matches!(
            s.get_meeting(MeetingId(99)),
            Err(StorageError::MeetingNotFound(_))
        ));
        assert!(matches!(
            s.update_my_notes(MeetingId(99), "x"),
            Err(StorageError::MeetingNotFound(_))
        ));
    }

    #[test]
    fn summary_prompt_reference() {
        let (_t, s) = store();
        let p = s
            .create_prompt(crate::PromptKind::Summary, "p", "b")
            .unwrap();
        let id = meeting(&s, "m", 1, None);
        s.set_summary(id, "x", Some(p), None).unwrap();
        assert_eq!(s.get_meeting(id).unwrap().summary_prompt_id, Some(p));
        s.delete_prompt(p).unwrap();
        assert_eq!(s.get_meeting(id).unwrap().summary_prompt_id, None);
    }

    #[test]
    fn list_orders_and_searches() {
        let (_t, s) = store();
        let a = meeting(&s, "Budget review", 100, None);
        let b = meeting(&s, "Standup", 200, None);
        let c = meeting(&s, "Other", 300, None);
        s.set_summary(c, "Talked about the ROADMAP", None, None)
            .unwrap();
        seg(
            &s,
            b,
            SegmentSource::Them,
            0,
            10,
            "we need a Kubernetes upgrade",
        );
        let all = s.list_meetings(None, 10, 0).unwrap();
        assert_eq!(all.iter().map(|m| m.id).collect::<Vec<_>>(), [c, b, a]);
        assert_eq!(s.list_meetings(None, 1, 1).unwrap()[0].id, b);
        assert_eq!(s.list_meetings(Some("BUDGET"), 10, 0).unwrap()[0].id, a);
        assert_eq!(s.list_meetings(Some("roadmap"), 10, 0).unwrap()[0].id, c);
        assert_eq!(s.list_meetings(Some("kubernetes"), 10, 0).unwrap()[0].id, b);
        assert!(s.list_meetings(Some("nothing"), 10, 0).unwrap().is_empty());
    }

    #[test]
    fn segments_ordered_and_need_meeting() {
        let (_t, s) = store();
        let m = meeting(&s, "m", 0, None);
        seg(&s, m, SegmentSource::Me, 500, 900, "second");
        seg(&s, m, SegmentSource::Them, 0, 400, "first");
        let l = s.list_segments(m).unwrap();
        assert_eq!(l[0].text, "first");
        assert_eq!(l[0].source, SegmentSource::Them);
        assert!(matches!(
            s.add_segment(NewSegment {
                meeting_id: MeetingId(99),
                source: SegmentSource::Me,
                start_ms: 0,
                end_ms: 1,
                text: "x".into(),
                speaker: None
            }),
            Err(StorageError::MeetingNotFound(_))
        ));
    }

    #[test]
    fn batch_delete_cascades() {
        let (_t, s) = store();
        let a = meeting(&s, "a", 1, None);
        let b = meeting(&s, "b", 2, None);
        let c = meeting(&s, "c", 3, None);
        for m in [a, b, c] {
            seg(&s, m, SegmentSource::Me, 0, 1, "t");
        }
        assert_eq!(s.delete_meetings(&[a, b, MeetingId(99)], false).unwrap(), 2);
        assert!(s.list_segments(a).unwrap().is_empty());
        assert!(s.list_segments(b).unwrap().is_empty());
        assert_eq!(s.list_segments(c).unwrap().len(), 1);
        let total: i64 = s
            .conn()
            .unwrap()
            .query_row("SELECT count(*) FROM meeting_segments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 1);
    }

    #[test]
    fn merge_orders_shifts_and_keeps_originals() {
        let (_t, s) = store();
        // Passed in non-chronological order on purpose.
        let late = meeting(&s, "late", 10_000, Some(14_000));
        let early = meeting(&s, "early", 1_000, Some(5_000));
        seg(&s, early, SegmentSource::Me, 0, 500, "e1");
        seg(&s, early, SegmentSource::Them, 600, 900, "e2");
        seg(&s, late, SegmentSource::Them, 100, 700, "l1");

        let merged = s.create_merged_meeting("Both", &[late, early]).unwrap();
        let m = s.get_meeting(merged).unwrap();
        assert_eq!(m.status, MeetingStatus::Done);
        assert_eq!(m.started_at_ms, 1_000);
        assert_eq!(m.ended_at_ms, Some(14_000));
        assert_eq!(m.merged_from, [early, late]);
        assert_eq!(m.title, "Both");

        let segs = s.list_segments(merged).unwrap();
        let view: Vec<_> = segs
            .iter()
            .map(|g| (g.text.as_str(), g.start_ms, g.end_ms))
            .collect();
        assert_eq!(
            view,
            [("e1", 0, 500), ("e2", 600, 900), ("l1", 9_100, 9_700)]
        );
        assert_eq!(segs[2].source, SegmentSource::Them);

        // Originals untouched.
        assert_eq!(s.list_segments(early).unwrap()[0].start_ms, 0);
        assert_eq!(s.list_segments(late).unwrap()[0].start_ms, 100);
        assert_eq!(s.get_meeting(early).unwrap().title, "early");
        assert_eq!(s.get_meeting(late).unwrap().ended_at_ms, Some(14_000));

        // Deleting originals leaves the merged copy intact.
        s.delete_meetings(&[early, late], false).unwrap();
        assert_eq!(s.list_segments(merged).unwrap().len(), 3);
    }

    #[test]
    fn merge_errors() {
        let (_t, s) = store();
        let a = meeting(&s, "a", 1, None);
        assert!(matches!(
            s.create_merged_meeting("x", &[a]),
            Err(StorageError::NotEnoughMeetings)
        ));
        assert!(matches!(
            s.create_merged_meeting("x", &[a, a]),
            Err(StorageError::NotEnoughMeetings)
        ));
        assert!(matches!(
            s.create_merged_meeting("x", &[a, MeetingId(99)]),
            Err(StorageError::MeetingNotFound(MeetingId(99)))
        ));
        assert_eq!(s.list_meetings(None, 10, 0).unwrap().len(), 1);
    }
}
