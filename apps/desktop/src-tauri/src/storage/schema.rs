use std::{fmt, path::Path};

use rusqlite::{Connection, Transaction, TransactionBehavior};

const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/0001_library.sql"),
    include_str!("../../migrations/0002_cited_notes.sql"),
];
const LIBRARY_VERSION: i64 = MIGRATIONS.len() as i64;

#[derive(Debug)]
pub enum OpenLibraryError {
    Sqlite(rusqlite::Error),
    UnsupportedVersion { found: i64, supported: i64 },
    UnversionedSchema,
}

impl fmt::Display for OpenLibraryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sqlite(_) => formatter.write_str("Could not open or migrate the SQLite library."),
            Self::UnsupportedVersion { found, supported } => {
                write!(
                    formatter,
                    "Library schema version {found} is unsupported (current version {supported})."
                )
            }
            Self::UnversionedSchema => {
                formatter.write_str("The library contains an unversioned schema.")
            }
        }
    }
}

impl std::error::Error for OpenLibraryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for OpenLibraryError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

/// Open the library at a backend-owned path in a user-private directory.
/// Call on the database worker so opening and migration stay off the UI thread.
pub fn open_library(path: &Path) -> Result<Connection, OpenLibraryError> {
    let mut connection = Connection::open(path)?;
    configure_connection(&connection)?;
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    apply_migrations(&transaction)?;
    transaction.commit()?;
    Ok(connection)
}

pub(crate) fn configure_connection(connection: &Connection) -> rusqlite::Result<()> {
    connection.pragma_update(None, "foreign_keys", true)
}

pub(crate) fn read_schema_version(connection: &Connection) -> Result<i64, OpenLibraryError> {
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if !(0..=LIBRARY_VERSION).contains(&version) {
        return Err(OpenLibraryError::UnsupportedVersion {
            found: version,
            supported: LIBRARY_VERSION,
        });
    }

    if version == 0 {
        let has_schema: bool =
            connection.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |row| {
                row.get(0)
            })?;
        if has_schema {
            return Err(OpenLibraryError::UnversionedSchema);
        }
    }

    Ok(version)
}

pub(crate) fn apply_migrations(transaction: &Transaction<'_>) -> Result<(), OpenLibraryError> {
    let version = read_schema_version(transaction)?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", (index + 1) as i64)?;
    }

    Ok(())
}

/// Regenerate FTS entries from the authoritative visits. The single SQLite
/// statement is atomic and also participates in an open caller transaction.
pub fn rebuild_visit_index(connection: &Connection) -> rusqlite::Result<()> {
    connection.execute("INSERT INTO visit_fts(visit_fts) VALUES ('rebuild')", [])?;
    Ok(())
}

#[cfg(test)]
mod tests;
