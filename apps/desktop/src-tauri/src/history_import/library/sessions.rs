use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::{ImportService, read_schema_version};
use crate::history_import::{ImportError, contract::validated_url};

const GAP_MS: i64 = 30 * 60 * 1_000;
const PAGE_SIZE: u32 = 25;

// Filter to the anchor's source before assigning groups for a visit lookup.
const GROUPS: &str = "
    WITH ordered AS (
        SELECT id, source_id, visited_at_ms,
            lag(visited_at_ms) OVER (PARTITION BY source_id ORDER BY visited_at_ms, id) AS previous
        FROM visits
        WHERE ?1 IS NULL OR source_id = (SELECT source_id FROM visits WHERE id = ?1)
    ),
    grouped AS (
        SELECT id, source_id, visited_at_ms,
            sum(CASE WHEN previous IS NULL OR visited_at_ms - previous >= ?2 THEN 1 ELSE 0 END)
                OVER (PARTITION BY source_id ORDER BY visited_at_ms, id ROWS UNBOUNDED PRECEDING) AS group_id
        FROM ordered
    )";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    sessions: Vec<Summary>,
    has_more: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    anchor: i64,
    source: String,
    start: i64,
    end: i64,
    visit_count: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionRequest {
    pub anchor: i64,
    pub visit_page: u32,
    pub resource_page: u32,
    pub resource_visit: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    source: String,
    start: i64,
    end: i64,
    recent: Visit,
    anchor_visit: Visit,
    visits: Vec<Visit>,
    resources: Vec<Resource>,
    selected_url: Option<String>,
    visit_count: i64,
    resource_count: i64,
    has_more_visits: bool,
    has_more_resources: bool,
}

#[derive(Serialize)]
pub struct Visit {
    id: i64,
    time: i64,
    url: String,
    title: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Resource {
    visit: Visit,
    visit_count: i64,
}

fn read_visit(row: &Row<'_>) -> rusqlite::Result<Visit> {
    Ok(Visit {
        id: row.get(0)?,
        time: row.get(1)?,
        url: row.get(2)?,
        title: row.get(3)?,
    })
}

fn offset(page: u32) -> i64 {
    i64::from(page) * i64::from(PAGE_SIZE)
}

impl ImportService {
    pub fn timeline(&mut self, page: u32) -> Result<Timeline, ImportError> {
        self.connect_if_present()?;
        let Some(connection) = self.connection.as_ref() else {
            return Ok(Timeline {
                sessions: vec![],
                has_more: false,
            });
        };
        if read_schema_version(connection).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
            return Ok(Timeline {
                sessions: vec![],
                has_more: false,
            });
        }

        let sql = format!("{GROUPS},
            bounds AS (
                SELECT source_id, min(visited_at_ms) AS start, max(visited_at_ms) AS end, count(*) AS size
                FROM grouped GROUP BY source_id, group_id
            )
            SELECT (SELECT id FROM visits
                    WHERE source_id = bounds.source_id AND visited_at_ms = bounds.end
                    ORDER BY id DESC LIMIT 1) AS anchor,
                   sources.namespace, bounds.start, bounds.end, bounds.size
            FROM bounds JOIN sources ON sources.id = bounds.source_id
            ORDER BY bounds.end DESC, anchor DESC LIMIT ?3 OFFSET ?4");
        let mut statement = connection.prepare(&sql)?;
        let mut sessions = statement
            .query_map(
                params![None::<i64>, GAP_MS, PAGE_SIZE + 1, offset(page)],
                |row| {
                    Ok(Summary {
                        anchor: row.get(0)?,
                        source: row.get(1)?,
                        start: row.get(2)?,
                        end: row.get(3)?,
                        visit_count: row.get(4)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let has_more = sessions.len() > PAGE_SIZE as usize;
        sessions.truncate(PAGE_SIZE as usize);
        Ok(Timeline { sessions, has_more })
    }

    pub fn session(&mut self, request: SessionRequest) -> Result<Session, ImportError> {
        self.connect_if_present()?;
        let connection = self
            .connection
            .as_mut()
            .ok_or(ImportError::VisitUnavailable)?;
        let snapshot = connection.transaction()?;
        if read_schema_version(&snapshot).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
            return Err(ImportError::VisitUnavailable);
        }
        read_session(&snapshot, request)
    }

    /// Resolve a live visit by ID. The caller displays the same stored destination before opening it.
    pub fn resource_url(&mut self, visit_id: i64) -> Result<String, ImportError> {
        self.connect_if_present()?;
        let connection = self
            .connection
            .as_ref()
            .ok_or(ImportError::VisitUnavailable)?;
        if read_schema_version(connection).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
            return Err(ImportError::VisitUnavailable);
        }
        let (url, host, path): (String, String, String) = connection
            .query_row(
                "SELECT safe_url, host, path FROM visits WHERE id = ?1",
                [visit_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?
            .ok_or(ImportError::VisitUnavailable)?;
        let parsed = validated_url(&url)?;
        if parsed.host_str() != Some(host.as_str()) || parsed.path() != path {
            return Err(ImportError::UnsafeRecord);
        }
        Ok(url)
    }
}

pub(super) fn session_bounds(
    connection: &Connection,
    anchor: i64,
) -> Result<(i64, String, i64, i64), ImportError> {
    connection
        .query_row(
            &format!(
                "{GROUPS}
            SELECT grouped.source_id, sources.namespace, min(visited_at_ms), max(visited_at_ms)
            FROM grouped JOIN sources ON sources.id = grouped.source_id
            WHERE group_id = (SELECT group_id FROM grouped WHERE id = ?1)
            GROUP BY grouped.source_id"
            ),
            params![anchor, GAP_MS],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .ok_or(ImportError::VisitUnavailable)
}

fn read_session(connection: &Connection, request: SessionRequest) -> Result<Session, ImportError> {
    let (source_id, source, start, end) = session_bounds(connection, request.anchor)?;
    let anchor_visit = connection.query_row(
        "SELECT id, visited_at_ms, safe_url, title FROM visits WHERE id = ?1",
        [request.anchor],
        read_visit,
    )?;
    let recent = connection.query_row(
        "SELECT id, visited_at_ms, safe_url, title FROM visits
        WHERE source_id = ?1 AND visited_at_ms = ?2 ORDER BY id DESC LIMIT 1",
        params![source_id, end],
        read_visit,
    )?;

    let selected_url = request.resource_visit.map(|visit_id| {
        connection.query_row(
            "SELECT safe_url FROM visits WHERE source_id = ?1 AND visited_at_ms BETWEEN ?2 AND ?3 AND id = ?4",
            params![source_id,start,end,visit_id], |row| row.get::<_,String>(0),
        ).optional()?.ok_or(ImportError::VisitUnavailable)
    }).transpose()?;

    let (visit_count, resource_count) = connection.query_row(
        "SELECT count(CASE WHEN ?4 IS NULL OR safe_url = ?4 THEN 1 END), count(DISTINCT safe_url)
         FROM visits WHERE source_id = ?1 AND visited_at_ms BETWEEN ?2 AND ?3",
        params![source_id, start, end, selected_url],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )?;
    let mut visits_stmt = connection.prepare(
        "SELECT id, visited_at_ms, safe_url, title FROM visits
         WHERE source_id = ?1 AND visited_at_ms BETWEEN ?2 AND ?3 AND (?4 IS NULL OR safe_url = ?4)
         ORDER BY visited_at_ms, id LIMIT ?5 OFFSET ?6",
    )?;
    let visits = visits_stmt
        .query_map(
            params![
                source_id,
                start,
                end,
                selected_url,
                PAGE_SIZE,
                offset(request.visit_page)
            ],
            read_visit,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut resources_stmt = connection.prepare(
        "WITH recent_per_url AS (
            SELECT id, visited_at_ms, safe_url, title,
                row_number() OVER (PARTITION BY safe_url ORDER BY visited_at_ms DESC, id DESC) AS rank,
                count(*) OVER (PARTITION BY safe_url) AS visit_count
            FROM visits WHERE source_id = ?1 AND visited_at_ms BETWEEN ?2 AND ?3
         )
         SELECT id, visited_at_ms, safe_url, title, visit_count FROM recent_per_url
         WHERE rank = 1 ORDER BY visited_at_ms DESC, id DESC LIMIT ?4 OFFSET ?5",
    )?;
    let resources = resources_stmt
        .query_map(
            params![
                source_id,
                start,
                end,
                PAGE_SIZE,
                offset(request.resource_page)
            ],
            |row| {
                Ok(Resource {
                    visit: read_visit(row)?,
                    visit_count: row.get(4)?,
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(Session {
        source,
        start,
        end,
        recent,
        anchor_visit,
        visits,
        resources,
        selected_url,
        visit_count,
        resource_count,
        has_more_visits: offset(request.visit_page) + i64::from(PAGE_SIZE) < visit_count,
        has_more_resources: offset(request.resource_page) + i64::from(PAGE_SIZE) < resource_count,
    })
}

#[cfg(test)]
mod tests;
