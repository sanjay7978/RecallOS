use super::{ImportError, ImportService, PREVIEW_LIFETIME, data_version, read_schema_version};
use rusqlite::{Connection, TransactionBehavior, params, types::Value};
use serde::{Deserialize, Serialize};
use std::time::Instant;
use uuid::Uuid;

const PAGE_SIZE: usize = 25;

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Search {
    pub query: String,
    pub host: String,
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub page: u32,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub total: i64,
    pub matches: i64,
    pub earliest: Option<i64>,
    pub latest: Option<i64>,
    pub rows: Vec<Hit>,
    pub page_size: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub id: i64,
    pub time: i64,
    pub title: Option<String>,
    pub url: String,
    pub host: String,
    pub source: String,
}

fn literal_query(input: &str) -> Result<Option<String>, ImportError> {
    if input.len() > 512 {
        return Err(ImportError::InvalidFilter);
    }
    if input.trim().is_empty() {
        return Ok(None);
    }
    let terms: Vec<_> = input
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{word}\""))
        .collect();
    if terms.len() > 32 {
        return Err(ImportError::InvalidFilter);
    }
    Ok(Some(terms.join(" AND ")))
}

impl ImportService {
    pub fn search(&mut self, search: Search) -> Result<Page, ImportError> {
        let query = literal_query(&search.query)?;
        let host = search.host.trim().to_ascii_lowercase();
        if host.len() > 253 || matches!((search.start, search.end), (Some(a), Some(b)) if a >= b) {
            return Err(ImportError::InvalidFilter);
        }
        let mut page = Page {
            page_size: PAGE_SIZE,
            ..Page::default()
        };
        self.connect_if_present()?;
        let Some(connection) = self.connection.as_mut() else {
            return Ok(page);
        };
        let tx = connection.transaction()?;
        if read_schema_version(&tx).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
            return Ok(page);
        }
        (page.total, page.earliest, page.latest) = tx.query_row(
            "SELECT count(*), min(visited_at_ms), max(visited_at_ms) FROM visits",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        if query.as_deref() == Some("") {
            return Ok(page);
        }
        let (from, order) = if query.is_some() {
            (
                "FROM visit_fts JOIN visits v ON v.id = visit_fts.rowid WHERE visit_fts MATCH ?1",
                "bm25(visit_fts),",
            )
        } else {
            ("FROM visits v WHERE ?1 IS NULL", "")
        };
        let filters = "AND (?2 = '' OR v.host = ?2)
                       AND (?3 IS NULL OR v.visited_at_ms >= ?3)
                       AND (?4 IS NULL OR v.visited_at_ms < ?4)";
        page.matches = tx.query_row(
            &format!("SELECT count(*) {from} {filters}"),
            params![query, host, search.start, search.end],
            |row| row.get(0),
        )?;
        let sql = format!(
            "SELECT v.id, v.visited_at_ms, v.title, v.safe_url, v.host,
                          (SELECT namespace FROM sources WHERE id = v.source_id)
                          {from} {filters}
                          ORDER BY {order} v.visited_at_ms DESC, v.id DESC LIMIT ?5 OFFSET ?6"
        );
        let mut statement = tx.prepare(&sql)?;
        page.rows = statement
            .query_map(
                params![
                    query,
                    host,
                    search.start,
                    search.end,
                    PAGE_SIZE as i64,
                    i64::from(search.page) * PAGE_SIZE as i64
                ],
                |row| {
                    Ok(Hit {
                        id: row.get(0)?,
                        time: row.get(1)?,
                        title: row.get(2)?,
                        url: row.get(3)?,
                        host: row.get(4)?,
                        source: row.get(5)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<_>>()?;
        Ok(page)
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Scope {
    Visit { id: i64 },
    Host { host: String },
    Range { start: i64, end: i64 },
    Source { source: String },
    All,
}

impl Scope {
    fn predicate(self) -> Result<(&'static str, Vec<Value>), ImportError> {
        match self {
            Self::Visit { id } if id > 0 => Ok(("id = ?", vec![id.into()])),
            Self::Host { host } if (1..=253).contains(&host.len()) => {
                Ok(("host = ?", vec![host.into()]))
            }
            Self::Range { start, end } if start < end => Ok((
                "visited_at_ms >= ? AND visited_at_ms < ?",
                vec![start.into(), end.into()],
            )),
            Self::Source { source } if source.len() == 36 => Ok((
                "source_id IN (SELECT id FROM sources WHERE kind = 'chrome' AND namespace = ?)",
                vec![source.into()],
            )),
            Self::All => Ok(("1", vec![])),
            _ => Err(ImportError::InvalidFilter),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Deletion {
    pub token: String,
    pub count: usize,
    pub note_count: usize,
}

pub(super) struct PendingDeletion {
    window: String,
    expires: Instant,
    revision: i64,
    token: String,
    predicate: &'static str,
    values: Vec<Value>,
    count: usize,
    note_count: usize,
}

fn count_matches(
    connection: &Connection,
    predicate: &str,
    values: &[Value],
) -> rusqlite::Result<usize> {
    connection.query_row(
        &format!("SELECT count(*) FROM visits WHERE {predicate}"),
        rusqlite::params_from_iter(values),
        |row| row.get::<_, i64>(0).map(|count| count as usize),
    )
}

fn affected_notes(predicate: &str) -> String {
    format!(
        "SELECT note_id FROM note_evidence WHERE visit_id IN
             (SELECT id FROM visits WHERE {predicate})"
    )
}

fn has_notes(connection: &Connection) -> Result<bool, ImportError> {
    Ok(
        read_schema_version(connection).map_err(|_| ImportError::LibraryUnavailable)?
            >= super::notes::NOTES_SCHEMA_VERSION,
    )
}

impl ImportService {
    pub fn preview_deletion(
        &mut self,
        window: &str,
        scope: Scope,
    ) -> Result<Deletion, ImportError> {
        self.deletion = None;
        let (predicate, values) = scope.predicate()?;
        self.connect_if_present()?;
        let connection = self.connection.as_mut().ok_or(ImportError::StalePreview)?;
        let tx = connection.transaction()?;
        if read_schema_version(&tx).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
            return Err(ImportError::StalePreview);
        }
        let revision = data_version(&tx)?;
        let count = count_matches(&tx, predicate, &values)?;
        let note_count = if has_notes(&tx)? {
            tx.query_row(
                &format!(
                    "SELECT count(*) FROM notes WHERE id IN ({})",
                    affected_notes(predicate)
                ),
                rusqlite::params_from_iter(&values),
                |row| row.get::<_, i64>(0),
            )? as usize
        } else {
            0
        };
        let token = Uuid::new_v4().to_string();
        if count > 0 {
            self.deletion = Some(PendingDeletion {
                window: window.into(),
                expires: Instant::now() + PREVIEW_LIFETIME,
                revision,
                token: token.clone(),
                predicate,
                values,
                count,
                note_count,
            });
        }
        Ok(Deletion {
            token,
            count,
            note_count,
        })
    }

    pub fn cancel_deletion(&mut self, window: &str, token: &str) {
        if self
            .deletion
            .as_ref()
            .is_some_and(|item| item.window == window && item.token == token)
        {
            self.deletion = None;
        }
    }

    pub fn confirm_deletion(&mut self, window: &str, token: &str) -> Result<usize, ImportError> {
        let pending = self.deletion.as_ref().ok_or(ImportError::StalePreview)?;
        if pending.window != window || pending.token != token {
            return Err(ImportError::StalePreview);
        }
        let pending = self.deletion.take().ok_or(ImportError::StalePreview)?;
        let connection = self.connection.as_mut().ok_or(ImportError::StalePreview)?;
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if pending.expires <= Instant::now() || data_version(&tx)? != pending.revision {
            return Err(ImportError::StalePreview);
        }
        let deleted_notes = if has_notes(&tx)? {
            tx.execute(
                &format!(
                    "DELETE FROM notes WHERE id IN ({})",
                    affected_notes(pending.predicate)
                ),
                rusqlite::params_from_iter(&pending.values),
            )?
        } else {
            0
        };
        if deleted_notes != pending.note_count {
            return Err(ImportError::StalePreview);
        }
        let deleted = tx.execute(
            &format!("DELETE FROM visits WHERE {}", pending.predicate),
            rusqlite::params_from_iter(&pending.values),
        )?;
        if deleted != pending.count {
            return Err(ImportError::StalePreview);
        }
        tx.execute_batch(
            "DELETE FROM imports WHERE NOT EXISTS (
            SELECT 1 FROM visits WHERE source_id = imports.source_id AND import_id = imports.id);
            DELETE FROM sources WHERE NOT EXISTS (
            SELECT 1 FROM imports WHERE source_id = sources.id);",
        )?;
        tx.commit()?;
        self.clear_preview();
        Ok(deleted)
    }
}
