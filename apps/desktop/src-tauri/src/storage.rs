mod schema;

pub use schema::{OpenLibraryError, open_library, rebuild_visit_index};
pub(crate) use schema::{apply_migrations, configure_connection, read_schema_version};

use rusqlite::Connection;

pub const PROBE_ERROR: &str = "The SQLite FTS5 diagnostic failed.";

pub fn probe() -> Result<String, &'static str> {
    let connection = Connection::open_in_memory().map_err(|_| PROBE_ERROR)?;
    verify_fts5(&connection)
}

fn verify_fts5(connection: &Connection) -> Result<String, &'static str> {
    connection
        .execute_batch(
            "CREATE VIRTUAL TABLE diagnostic USING fts5(body);
             INSERT INTO diagnostic (body) VALUES ('synthetic RecallOS record');",
        )
        .map_err(|_| PROBE_ERROR)?;

    let matches: i64 = connection
        .query_row(
            "SELECT count(*) FROM diagnostic WHERE diagnostic MATCH ?1",
            ["synthetic"],
            |row| row.get(0),
        )
        .map_err(|_| PROBE_ERROR)?;

    if matches == 1 {
        Ok(rusqlite::version().to_owned())
    } else {
        Err(PROBE_ERROR)
    }
}

#[cfg(test)]
mod tests {
    use super::{Connection, PROBE_ERROR, probe, verify_fts5};

    #[test]
    fn bundled_sqlite_matches_the_synthetic_record() {
        assert_eq!(probe(), Ok(rusqlite::version().to_owned()));
    }

    #[test]
    fn sql_failure_returns_a_fixed_diagnostic() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch("PRAGMA query_only = ON;").unwrap();
        assert_eq!(verify_fts5(&connection), Err(PROBE_ERROR));
    }
}
