//! Folders of meetings (a subject, a client…). A meeting is in one folder at most.

use cv_domain::{FolderId, MeetingId};
use rusqlite::params;

use crate::{Storage, StorageError, now_ms};

/// A folder and how many meetings it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: FolderId,
    pub name: String,
    pub meetings: usize,
}

impl Storage {
    /// Folders by name (case ignored), with their number of meetings.
    pub fn list_folders(&self) -> Result<Vec<Folder>, StorageError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT f.id, f.name, (SELECT count(*) FROM meetings m WHERE m.folder_id = f.id)
             FROM meeting_folders f ORDER BY f.name COLLATE NOCASE, f.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Folder {
                id: FolderId(r.get(0)?),
                name: r.get(1)?,
                meetings: usize::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Creates a folder; an empty name is refused.
    pub fn create_folder(&self, name: &str) -> Result<FolderId, StorageError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(StorageError::InvalidData("empty folder name".into()));
        }
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO meeting_folders (name, created_at) VALUES (?1, ?2)",
            params![name, now_ms()],
        )?;
        Ok(FolderId(conn.last_insert_rowid()))
    }

    pub fn rename_folder(&self, id: FolderId, name: &str) -> Result<(), StorageError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(StorageError::InvalidData("empty folder name".into()));
        }
        let n = self.conn()?.execute(
            "UPDATE meeting_folders SET name = ?1 WHERE id = ?2",
            params![name, id.0],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound("folder"));
        }
        Ok(())
    }

    /// Deletes a folder; its meetings stay, outside any folder.
    pub fn delete_folder(&self, id: FolderId) -> Result<(), StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE meetings SET folder_id = NULL WHERE folder_id = ?1",
            [id.0],
        )?;
        tx.execute("DELETE FROM meeting_folders WHERE id = ?1", [id.0])?;
        tx.commit()?;
        Ok(())
    }

    /// Puts meetings in a folder (`None`: out of any folder).
    pub fn move_to_folder(
        &self,
        meetings: &[MeetingId],
        folder: Option<FolderId>,
    ) -> Result<(), StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        for id in meetings {
            tx.execute(
                "UPDATE meetings SET folder_id = ?1 WHERE id = ?2",
                params![folder.map(|f| f.0), id.0],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{AppPaths, NewMeeting, Storage};

    fn storage() -> (tempfile::TempDir, Storage) {
        let dir = tempfile::tempdir().expect("tmp");
        let paths = AppPaths::new(dir.path());
        paths.ensure_dirs().expect("dirs");
        let s = Storage::open(&paths).expect("open");
        (dir, s)
    }

    fn meeting(s: &Storage, title: &str, at: i64) -> cv_domain::MeetingId {
        s.create_meeting(NewMeeting {
            title: title.into(),
            started_at_ms: at,
        })
        .expect("meeting")
    }

    #[test]
    fn folders_hold_meetings_and_filter_the_list() {
        let (_d, s) = storage();
        let chemistry = s.create_folder("  Chimie ").unwrap();
        let history = s.create_folder("Histoire").unwrap();
        assert!(s.create_folder("   ").is_err());
        let a = meeting(&s, "Cours 1", 1);
        let b = meeting(&s, "Cours 2", 2);
        let c = meeting(&s, "Réunion", 3);
        s.move_to_folder(&[a, b], Some(chemistry)).unwrap();
        s.move_to_folder(&[c], Some(history)).unwrap();
        let folders = s.list_folders().unwrap();
        assert_eq!(folders[0].name, "Chimie");
        assert_eq!(folders[0].meetings, 2);
        let in_chemistry = s.list_meetings_in(None, Some(chemistry), 10, 0).unwrap();
        assert_eq!(
            in_chemistry.iter().map(|m| m.id).collect::<Vec<_>>(),
            [b, a]
        );
        let searched = s
            .list_meetings_in(Some("1"), Some(chemistry), 10, 0)
            .unwrap();
        assert_eq!(searched.iter().map(|m| m.id).collect::<Vec<_>>(), [a]);
        assert_eq!(s.list_meetings(Some("Cours"), 10, 0).unwrap().len(), 2);
        assert_eq!(s.get_meeting(c).unwrap().folder, Some(history));
        s.rename_folder(history, "Histoire-géo").unwrap();
        s.delete_folder(chemistry).unwrap();
        assert_eq!(s.get_meeting(a).unwrap().folder, None);
        assert_eq!(s.list_folders().unwrap().len(), 1);
        assert_eq!(s.list_meetings(None, 10, 0).unwrap().len(), 3);
    }
}
