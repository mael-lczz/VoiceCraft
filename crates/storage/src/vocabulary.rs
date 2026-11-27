//! Custom vocabulary (phrase replacements).

use crate::{Storage, StorageError, now_ms};
use cv_domain::VocabId;
use rusqlite::{Connection, params};

/// Maximum number of vocabulary entries.
pub const MAX_VOCABULARY: usize = 200;

/// One vocabulary entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VocabEntry {
    /// Row id.
    pub id: VocabId,
    /// Phrase to look for.
    pub phrase: String,
    /// Replacement text.
    pub replacement: String,
    /// Creation time (Unix ms).
    pub created_at_ms: i64,
}

fn check_phrase(
    conn: &Connection,
    phrase: &str,
    except: Option<VocabId>,
) -> Result<String, StorageError> {
    let phrase = phrase.trim();
    if phrase.is_empty() {
        return Err(StorageError::EmptyPhrase);
    }
    let lower = phrase.to_lowercase();
    let mut stmt = conn.prepare("SELECT id, phrase FROM vocabulary")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, existing) = row?;
        if Some(VocabId(id)) != except && existing.to_lowercase() == lower {
            return Err(StorageError::DuplicatePhrase);
        }
    }
    Ok(phrase.to_string())
}

impl Storage {
    /// Adds an entry (phrase is trimmed; duplicates are compared case-insensitively).
    pub fn add_vocab(&self, phrase: &str, replacement: &str) -> Result<VocabId, StorageError> {
        let conn = self.conn()?;
        let count: i64 = conn.query_row("SELECT count(*) FROM vocabulary", [], |r| r.get(0))?;
        if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_VOCABULARY {
            return Err(StorageError::VocabularyFull);
        }
        let phrase = check_phrase(&conn, phrase, None)?;
        conn.execute(
            "INSERT INTO vocabulary (phrase, replacement, created_at) VALUES (?1, ?2, ?3)",
            params![phrase, replacement, now_ms()],
        )?;
        Ok(VocabId(conn.last_insert_rowid()))
    }

    /// Updates an entry.
    pub fn update_vocab(
        &self,
        id: VocabId,
        phrase: &str,
        replacement: &str,
    ) -> Result<(), StorageError> {
        let conn = self.conn()?;
        let phrase = check_phrase(&conn, phrase, Some(id))?;
        let n = conn.execute(
            "UPDATE vocabulary SET phrase = ?1, replacement = ?2 WHERE id = ?3",
            params![phrase, replacement, id.0],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound("vocabulary entry"));
        }
        Ok(())
    }

    /// Deletes entries in one transaction; returns how many existed.
    pub fn delete_vocab(&self, ids: &[VocabId]) -> Result<usize, StorageError> {
        let mut conn = self.conn()?;
        let tx = conn.transaction()?;
        let mut n = 0;
        {
            let mut stmt = tx.prepare("DELETE FROM vocabulary WHERE id = ?1")?;
            for id in ids {
                n += stmt.execute([id.0])?;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    /// Lists entries ordered by phrase (case-insensitive).
    pub fn list_vocab(&self) -> Result<Vec<VocabEntry>, StorageError> {
        let conn = self.conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, phrase, replacement, created_at FROM vocabulary
             ORDER BY phrase COLLATE NOCASE, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(VocabEntry {
                id: VocabId(r.get(0)?),
                phrase: r.get(1)?,
                replacement: r.get(2)?,
                created_at_ms: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store as store;

    #[test]
    fn add_list_sorted() {
        let (_t, s) = store();
        s.add_vocab("zebra", "Zebra").unwrap();
        s.add_vocab("Apple", "AAPL").unwrap();
        let l = s.list_vocab().unwrap();
        assert_eq!(l[0].phrase, "Apple");
        assert_eq!(l[1].replacement, "Zebra");
    }

    #[test]
    fn rejects_empty_and_duplicates() {
        let (_t, s) = store();
        assert!(matches!(
            s.add_vocab("  ", "x"),
            Err(StorageError::EmptyPhrase)
        ));
        s.add_vocab("Hello", "x").unwrap();
        assert!(matches!(
            s.add_vocab("hELLO", "y"),
            Err(StorageError::DuplicatePhrase)
        ));
        assert!(matches!(
            s.add_vocab("Éa", "y").and_then(|_| s.add_vocab("éA", "z")),
            Err(StorageError::DuplicatePhrase)
        ));
    }

    #[test]
    fn limit_is_enforced() {
        let (_t, s) = store();
        for i in 0..MAX_VOCABULARY {
            s.add_vocab(&format!("p{i}"), "r").unwrap();
        }
        assert!(matches!(
            s.add_vocab("one more", "r"),
            Err(StorageError::VocabularyFull)
        ));
    }

    #[test]
    fn update_and_delete() {
        let (_t, s) = store();
        let a = s.add_vocab("a", "1").unwrap();
        let b = s.add_vocab("b", "2").unwrap();
        s.update_vocab(a, "A", "one").unwrap();
        assert!(matches!(
            s.update_vocab(a, "B", "x"),
            Err(StorageError::DuplicatePhrase)
        ));
        assert!(matches!(
            s.update_vocab(VocabId(99), "q", "x"),
            Err(StorageError::NotFound(_))
        ));
        assert_eq!(s.delete_vocab(&[a, b, VocabId(99)]).unwrap(), 2);
        assert!(s.list_vocab().unwrap().is_empty());
    }
}
