use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use super::{ImportError, ImportService, now_ms, read_schema_version, sessions::session_bounds};
use crate::storage::apply_migrations;

pub(super) const NOTES_SCHEMA_VERSION: i64 = 2;
const PAGE_SIZE: i64 = 10;
const MAX_CITATIONS: usize = 20;

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NoteKind {
    Decision,
    Rejection,
    Question,
    NextStep,
}

impl NoteKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Rejection => "rejection",
            Self::Question => "question",
            Self::NextStep => "next_step",
        }
    }

    fn from_str(value: &str) -> Result<Self, ImportError> {
        match value {
            "decision" => Ok(Self::Decision),
            "rejection" => Ok(Self::Rejection),
            "question" => Ok(Self::Question),
            "next_step" => Ok(Self::NextStep),
            _ => Err(ImportError::LibraryUnavailable),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NoteDraft {
    pub id: Option<i64>,
    pub kind: NoteKind,
    pub body: String,
    pub visit_ids: Vec<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotesPage {
    notes: Vec<Note>,
    has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    id: i64,
    kind: NoteKind,
    body: String,
    edited_at_ms: i64,
    citations: Vec<Citation>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Citation {
    id: i64,
    time: i64,
    url: String,
    title: Option<String>,
    in_session: bool,
}

impl ImportService {
    pub fn save_note(&mut self, draft: NoteDraft) -> Result<i64, ImportError> {
        let body = draft.body.trim();
        if body.is_empty()
            || body.len() > 4_000
            || body.contains('\0')
            || draft.visit_ids.is_empty()
            || draft.visit_ids.len() > MAX_CITATIONS
            || draft.visit_ids.iter().any(|&id| id <= 0)
        {
            return Err(ImportError::InvalidNote);
        }
        let visit_ids: BTreeSet<_> = draft.visit_ids.into_iter().collect();
        self.connect_if_present()?;
        let connection = self
            .connection
            .as_mut()
            .ok_or(ImportError::VisitUnavailable)?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if read_schema_version(&tx).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
            return Err(ImportError::VisitUnavailable);
        }
        apply_migrations(&tx).map_err(|_| ImportError::LibraryUnavailable)?;
        {
            let mut exists = tx.prepare("SELECT EXISTS(SELECT 1 FROM visits WHERE id = ?1)")?;
            for id in &visit_ids {
                if !exists.query_row([id], |row| row.get::<_, bool>(0))? {
                    return Err(ImportError::VisitUnavailable);
                }
            }
        }
        let timestamp = now_ms()?;
        let note_id = if let Some(id) = draft.id {
            let updated = tx.execute(
                "UPDATE notes SET kind = ?1, body = ?2, edited_at_ms = max(edited_at_ms, ?3)
                 WHERE id = ?4",
                params![draft.kind.as_str(), body, timestamp, id],
            )?;
            if updated == 0 {
                return Err(ImportError::NoteUnavailable);
            }
            tx.execute("DELETE FROM note_evidence WHERE note_id = ?1", [id])?;
            id
        } else {
            tx.execute(
                "INSERT INTO notes (kind,body,created_at_ms,edited_at_ms) VALUES (?1,?2,?3,?3)",
                params![draft.kind.as_str(), body, timestamp],
            )?;
            tx.last_insert_rowid()
        };
        {
            let mut insert =
                tx.prepare("INSERT INTO note_evidence (note_id,visit_id) VALUES (?1,?2)")?;
            for visit_id in visit_ids {
                insert.execute(params![note_id, visit_id])?;
            }
        }
        tx.commit()?;
        self.deletion = None;
        self.clear_preview();
        Ok(note_id)
    }

    pub fn session_notes(&mut self, anchor: i64, page: u32) -> Result<NotesPage, ImportError> {
        self.connect_if_present()?;
        let connection = self
            .connection
            .as_mut()
            .ok_or(ImportError::VisitUnavailable)?;
        let snapshot = connection.transaction()?;
        let version =
            read_schema_version(&snapshot).map_err(|_| ImportError::LibraryUnavailable)?;
        if version == 0 {
            return Err(ImportError::VisitUnavailable);
        }
        let (source, _, start, end) = session_bounds(&snapshot, anchor)?;
        if version < NOTES_SCHEMA_VERSION {
            return Ok(NotesPage {
                notes: vec![],
                has_more: false,
            });
        }
        let mut statement = snapshot.prepare(
            "SELECT n.id, n.kind, n.body, n.edited_at_ms
             FROM notes n
             WHERE n.id IN (
                 SELECT e.note_id FROM visits v JOIN note_evidence e ON e.visit_id = v.id
                 WHERE v.source_id = ?1 AND v.visited_at_ms BETWEEN ?2 AND ?3
             )
             ORDER BY n.edited_at_ms DESC, n.id DESC LIMIT ?4 OFFSET ?5",
        )?;
        let rows = statement
            .query_map(
                params![
                    source,
                    start,
                    end,
                    PAGE_SIZE + 1,
                    i64::from(page) * PAGE_SIZE
                ],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = rows.len() > PAGE_SIZE as usize;
        let mut notes = Vec::with_capacity(rows.len().min(PAGE_SIZE as usize));
        for (id, kind, body, edited_at_ms) in rows.into_iter().take(PAGE_SIZE as usize) {
            notes.push(Note {
                id,
                kind: NoteKind::from_str(&kind)?,
                body,
                edited_at_ms,
                citations: citations(&snapshot, id, source, start, end)?,
            });
        }
        Ok(NotesPage { notes, has_more })
    }
}

fn citations(
    connection: &Connection,
    note_id: i64,
    source: i64,
    start: i64,
    end: i64,
) -> rusqlite::Result<Vec<Citation>> {
    let mut statement = connection.prepare_cached(
        "SELECT v.id, v.visited_at_ms, v.safe_url, v.title,
                v.source_id = ?2 AND v.visited_at_ms BETWEEN ?3 AND ?4
         FROM note_evidence e JOIN visits v ON v.id = e.visit_id
         WHERE e.note_id = ?1 ORDER BY v.visited_at_ms, v.id",
    )?;
    statement
        .query_map(params![note_id, source, start, end], |row| {
            Ok(Citation {
                id: row.get(0)?,
                time: row.get(1)?,
                url: row.get(2)?,
                title: row.get(3)?,
                in_session: row.get(4)?,
            })
        })?
        .collect()
}

#[cfg(test)]
mod tests;
