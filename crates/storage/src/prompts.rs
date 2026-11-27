//! Summary, merge and ask prompts. Default prompt text lives in cv-llm, not here.

use crate::{Storage, StorageError, now_ms};
use cv_domain::PromptId;
use rusqlite::{OptionalExtension, Row, params};

/// What a prompt is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptKind {
    /// Meeting summary.
    Summary,
    /// Meeting merge.
    Merge,
    /// Question about a meeting.
    Ask,
}

impl PromptKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Summary => "summary",
            Self::Merge => "merge",
            Self::Ask => "ask",
        }
    }

    fn parse(s: &str) -> Result<Self, StorageError> {
        match s {
            "summary" => Ok(Self::Summary),
            "merge" => Ok(Self::Merge),
            "ask" => Ok(Self::Ask),
            other => Err(StorageError::InvalidData(format!("prompt kind {other:?}"))),
        }
    }
}

/// A stored prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    /// Row id.
    pub id: PromptId,
    /// Prompt kind.
    pub kind: PromptKind,
    /// Display name.
    pub name: String,
    /// Prompt text.
    pub body: String,
    /// Key of the built-in preset this row was seeded from.
    pub preset_key: Option<String>,
    /// Default prompts cannot be deleted.
    pub is_default: bool,
    /// Creation time (Unix ms).
    pub created_at_ms: i64,
    /// Last update time (Unix ms).
    pub updated_at_ms: i64,
}

const COLS: &str = "id, kind, name, body, preset_key, is_default, created_at, updated_at";

fn map_row(r: &Row<'_>) -> rusqlite::Result<Result<Prompt, StorageError>> {
    let kind: String = r.get(1)?;
    let build = |kind| -> rusqlite::Result<Prompt> {
        Ok(Prompt {
            id: PromptId(r.get(0)?),
            kind,
            name: r.get(2)?,
            body: r.get(3)?,
            preset_key: r.get(4)?,
            is_default: r.get(5)?,
            created_at_ms: r.get(6)?,
            updated_at_ms: r.get(7)?,
        })
    };
    match PromptKind::parse(&kind) {
        Ok(k) => build(k).map(Ok),
        Err(e) => Ok(Err(e)),
    }
}

impl Storage {
    /// Lists prompts of a kind: defaults first, then by name.
    pub fn list_prompts(&self, kind: PromptKind) -> Result<Vec<Prompt>, StorageError> {
        let conn = self.conn()?;
        let sql = format!(
            "SELECT {COLS} FROM prompts WHERE kind = ?1
             ORDER BY is_default DESC, name COLLATE NOCASE, id"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map([kind.as_str()], map_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Fetches one prompt.
    pub fn get_prompt(&self, id: PromptId) -> Result<Prompt, StorageError> {
        let conn = self.conn()?;
        let sql = format!("SELECT {COLS} FROM prompts WHERE id = ?1");
        conn.query_row(&sql, [id.0], map_row)
            .optional()?
            .ok_or(StorageError::NotFound("prompt"))?
    }

    /// Creates a user prompt (never default, no preset key).
    pub fn create_prompt(
        &self,
        kind: PromptKind,
        name: &str,
        body: &str,
    ) -> Result<PromptId, StorageError> {
        let conn = self.conn()?;
        let now = now_ms();
        conn.execute(
            "INSERT INTO prompts (kind, name, body, preset_key, is_default, created_at, updated_at)
             VALUES (?1, ?2, ?3, NULL, 0, ?4, ?4)",
            params![kind.as_str(), name, body, now],
        )?;
        Ok(PromptId(conn.last_insert_rowid()))
    }

    /// Renames a prompt and changes its body.
    pub fn update_prompt(&self, id: PromptId, name: &str, body: &str) -> Result<(), StorageError> {
        let n = self.conn()?.execute(
            "UPDATE prompts SET name = ?1, body = ?2, updated_at = ?3 WHERE id = ?4",
            params![name, body, now_ms(), id.0],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound("prompt"));
        }
        Ok(())
    }

    /// Deletes a prompt; default prompts are refused.
    pub fn delete_prompt(&self, id: PromptId) -> Result<(), StorageError> {
        let conn = self.conn()?;
        let is_default: Option<bool> = conn
            .query_row(
                "SELECT is_default FROM prompts WHERE id = ?1",
                [id.0],
                |r| r.get(0),
            )
            .optional()?;
        match is_default {
            None => Err(StorageError::NotFound("prompt")),
            Some(true) => Err(StorageError::CannotDeleteDefault(id)),
            Some(false) => {
                conn.execute("DELETE FROM prompts WHERE id = ?1", [id.0])?;
                Ok(())
            }
        }
    }

    /// Inserts a preset prompt only if no row with that `preset_key` exists, so user edits
    /// survive restarts. Returns the id of the existing or new row.
    pub fn upsert_seed(
        &self,
        kind: PromptKind,
        preset_key: &str,
        name: &str,
        body: &str,
        is_default: bool,
    ) -> Result<PromptId, StorageError> {
        let conn = self.conn()?;
        let existing: Option<i64> = conn
            .query_row(
                "SELECT id FROM prompts WHERE preset_key = ?1",
                [preset_key],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return Ok(PromptId(id));
        }
        let now = now_ms();
        conn.execute(
            "INSERT INTO prompts (kind, name, body, preset_key, is_default, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![kind.as_str(), name, body, preset_key, is_default, now],
        )?;
        Ok(PromptId(conn.last_insert_rowid()))
    }

    /// Restores a prompt body (for example to the built-in text).
    pub fn reset_prompt_body(&self, id: PromptId, body: &str) -> Result<(), StorageError> {
        let n = self.conn()?.execute(
            "UPDATE prompts SET body = ?1, updated_at = ?2 WHERE id = ?3",
            params![body, now_ms(), id.0],
        )?;
        if n == 0 {
            return Err(StorageError::NotFound("prompt"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_store as store;

    #[test]
    fn create_get_update_delete() {
        let (_t, s) = store();
        let id = s
            .create_prompt(PromptKind::Summary, "Mine", "body")
            .unwrap();
        let p = s.get_prompt(id).unwrap();
        assert_eq!(p.kind, PromptKind::Summary);
        assert!(!p.is_default && p.preset_key.is_none());
        s.update_prompt(id, "Renamed", "new body").unwrap();
        let p = s.get_prompt(id).unwrap();
        assert_eq!((p.name.as_str(), p.body.as_str()), ("Renamed", "new body"));
        s.delete_prompt(id).unwrap();
        assert!(matches!(s.get_prompt(id), Err(StorageError::NotFound(_))));
        assert!(matches!(
            s.delete_prompt(id),
            Err(StorageError::NotFound(_))
        ));
    }

    #[test]
    fn list_filters_by_kind_defaults_first() {
        let (_t, s) = store();
        s.create_prompt(PromptKind::Summary, "A user", "x").unwrap();
        s.upsert_seed(PromptKind::Summary, "summary.default", "Zed", "y", true)
            .unwrap();
        s.create_prompt(PromptKind::Ask, "Q", "z").unwrap();
        let l = s.list_prompts(PromptKind::Summary).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0].is_default);
        assert_eq!(s.list_prompts(PromptKind::Merge).unwrap().len(), 0);
    }

    #[test]
    fn default_prompt_cannot_be_deleted() {
        let (_t, s) = store();
        let id = s
            .upsert_seed(PromptKind::Merge, "merge.default", "Default", "b", true)
            .unwrap();
        assert!(matches!(
            s.delete_prompt(id),
            Err(StorageError::CannotDeleteDefault(_))
        ));
        assert!(s.get_prompt(id).is_ok());
    }

    #[test]
    fn seed_keeps_user_edits_and_reset_restores() {
        let (_t, s) = store();
        let id = s
            .upsert_seed(PromptKind::Summary, "k", "Name", "original", false)
            .unwrap();
        s.update_prompt(id, "Name", "edited").unwrap();
        let again = s
            .upsert_seed(PromptKind::Summary, "k", "Name", "original", false)
            .unwrap();
        assert_eq!(again, id);
        assert_eq!(s.get_prompt(id).unwrap().body, "edited");
        assert_eq!(s.list_prompts(PromptKind::Summary).unwrap().len(), 1);
        s.reset_prompt_body(id, "original").unwrap();
        assert_eq!(s.get_prompt(id).unwrap().body, "original");
        assert_eq!(s.get_prompt(id).unwrap().preset_key.as_deref(), Some("k"));
    }
}
