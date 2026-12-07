//! Questions asked about one meeting, and the AI's answers.

use crate::{Storage, StorageError, now_ms};
use cv_domain::MeetingId;
use rusqlite::params;

/// One message of a meeting chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    /// Row id (messages are ordered by it).
    pub id: i64,
    /// Meeting the conversation is about.
    pub meeting_id: MeetingId,
    /// `true` for the user's question, `false` for the AI's answer.
    pub from_user: bool,
    /// Text (Markdown for answers).
    pub text: String,
    /// Creation time (Unix ms).
    pub created_at_ms: i64,
}

impl Storage {
    /// Adds a message to the chat of a meeting.
    pub fn add_chat_message(
        &self,
        meeting_id: MeetingId,
        from_user: bool,
        text: &str,
    ) -> Result<i64, StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO meeting_chat (meeting_id, from_user, text, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![meeting_id.0, from_user, text, now_ms()],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                StorageError::MeetingNotFound(meeting_id)
            }
            other => other.into(),
        })?;
        Ok(conn.last_insert_rowid())
    }

    /// The chat of a meeting, oldest first.
    pub fn list_chat(&self, meeting_id: MeetingId) -> Result<Vec<ChatMessage>, StorageError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, meeting_id, from_user, text, created_at FROM meeting_chat
             WHERE meeting_id = ?1 ORDER BY id",
        )?;
        let rows = stmt.query_map([meeting_id.0], |r| {
            Ok(ChatMessage {
                id: r.get(0)?,
                meeting_id: MeetingId(r.get(1)?),
                from_user: r.get(2)?,
                text: r.get(3)?,
                created_at_ms: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Erases the chat of a meeting; returns how many messages were removed.
    pub fn clear_chat(&self, meeting_id: MeetingId) -> Result<usize, StorageError> {
        let conn = self.conn()?;
        Ok(conn.execute(
            "DELETE FROM meeting_chat WHERE meeting_id = ?1",
            [meeting_id.0],
        )?)
    }
}

impl Storage {
    /// Adds a message to the chat about all meetings.
    pub fn add_global_chat_message(
        &self,
        from_user: bool,
        text: &str,
    ) -> Result<i64, StorageError> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO global_chat (from_user, text, created_at) VALUES (?1, ?2, ?3)",
            params![from_user, text, now_ms()],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// The chat about all meetings, oldest first (`meeting_id` is 0).
    pub fn list_global_chat(&self) -> Result<Vec<ChatMessage>, StorageError> {
        let conn = self.conn()?;
        let mut stmt =
            conn.prepare("SELECT id, from_user, text, created_at FROM global_chat ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(ChatMessage {
                id: r.get(0)?,
                meeting_id: MeetingId(0),
                from_user: r.get(1)?,
                text: r.get(2)?,
                created_at_ms: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Erases the chat about all meetings.
    pub fn clear_global_chat(&self) -> Result<usize, StorageError> {
        let conn = self.conn()?;
        Ok(conn.execute("DELETE FROM global_chat", [])?)
    }
}

#[cfg(test)]
mod tests {
    use crate::{AppPaths, NewMeeting, Storage};
    use cv_domain::MeetingId;

    fn storage() -> (tempfile::TempDir, Storage) {
        let tmp = tempfile::tempdir().expect("temp dir");
        let s = Storage::open(&AppPaths::new(tmp.path())).expect("open");
        (tmp, s)
    }

    fn meeting(s: &Storage) -> MeetingId {
        s.create_meeting(NewMeeting {
            title: "Point".into(),
            started_at_ms: 1,
        })
        .expect("meeting")
    }

    #[test]
    fn messages_are_kept_in_order_per_meeting() {
        let (_tmp, s) = storage();
        let a = meeting(&s);
        let b = meeting(&s);
        s.add_chat_message(a, true, "Qui a décidé ?").expect("q");
        s.add_chat_message(a, false, "Anna.").expect("a");
        s.add_chat_message(b, true, "Autre").expect("b");
        let chat = s.list_chat(a).expect("list");
        assert_eq!(chat.len(), 2);
        assert!(chat[0].from_user && !chat[1].from_user);
        assert_eq!(chat[1].text, "Anna.");
        assert_eq!(s.clear_chat(a).expect("clear"), 2);
        assert!(s.list_chat(a).expect("list").is_empty());
        assert_eq!(s.list_chat(b).expect("list").len(), 1);
    }

    #[test]
    fn global_chat_round_trip() {
        let (_tmp, s) = storage();
        s.add_global_chat_message(true, "Quoi de neuf ?")
            .expect("q");
        s.add_global_chat_message(false, "Rien.").expect("a");
        let chat = s.list_global_chat().expect("list");
        assert_eq!(chat.len(), 2);
        assert!(chat[0].from_user);
        assert_eq!(s.clear_global_chat().expect("clear"), 2);
    }

    #[test]
    fn deleting_a_meeting_deletes_its_chat() {
        let (_tmp, s) = storage();
        let a = meeting(&s);
        s.add_chat_message(a, true, "?").expect("q");
        s.delete_meetings(&[a], false).expect("delete");
        assert!(s.list_chat(a).expect("list").is_empty());
        assert!(s.add_chat_message(MeetingId(999), true, "?").is_err());
    }
}
