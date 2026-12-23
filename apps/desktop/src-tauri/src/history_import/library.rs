pub mod controls;
pub mod notes;
pub mod sessions;
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::Serialize;
use uuid::Uuid;

use super::{
    ImportError,
    contract::{Coverage, Export, read_export},
};
use crate::storage::{apply_migrations, configure_connection, read_schema_version};

const PREVIEW_LIFETIME: Duration = Duration::from_secs(300);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    token: String,
    source_namespace: String,
    starts_at_ms: i64,
    ends_at_ms: i64,
    coverage: Coverage,
    allowed_hosts: Vec<String>,
    visits: Vec<PreviewVisit>,
    repeated_in_file: usize,
    new_visits: usize,
    already_imported: usize,
    expires_in_seconds: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PreviewVisit {
    visited_at_ms: i64,
    safe_url: String,
    title: Option<String>,
    already_imported: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    inserted: usize,
    already_imported: usize,
}

struct PendingPreview {
    token: String,
    window: String,
    expires_at: Instant,
    revision: Option<i64>,
    export: Export,
}

/// Owned by the desktop backend and accessed serially off the UI thread.
pub struct ImportService {
    directory: PathBuf,
    connection: Option<Connection>,
    pending: Option<PendingPreview>,
    deletion: Option<controls::PendingDeletion>,
}

impl ImportService {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            connection: None,
            pending: None,
            deletion: None,
        }
    }

    pub fn clear_preview(&mut self) {
        self.pending = None;
    }

    pub fn preview(&mut self, window: &str, selected_path: &Path) -> Result<Preview, ImportError> {
        self.clear_preview();
        let export = read_export(selected_path)?;
        self.connect_if_present()?;
        let (revision, plan) = match &mut self.connection {
            Some(connection) => {
                let transaction = connection.transaction()?;
                let revision = data_version(&transaction)?;
                let plan = plan_import(&transaction, &export)?;
                transaction.commit()?;
                (Some(revision), plan)
            }
            None => (None, Plan::all_new(&export)),
        };
        let token = Uuid::new_v4().to_string();
        let expires_at = Instant::now() + PREVIEW_LIFETIME;
        let visits = export
            .visits
            .iter()
            .enumerate()
            .map(|(index, visit)| PreviewVisit {
                visited_at_ms: visit.visited_at_ms,
                safe_url: visit.safe_url.clone(),
                title: visit.title.clone(),
                already_imported: plan.new_indices.binary_search(&index).is_err(),
            })
            .collect();
        let preview = Preview {
            token: token.clone(),
            source_namespace: export.source_namespace.clone(),
            starts_at_ms: export.starts_at_ms,
            ends_at_ms: export.ends_at_ms,
            coverage: export.coverage,
            allowed_hosts: export.allowed_hosts.clone(),
            visits,
            repeated_in_file: export.repeated_in_file,
            new_visits: plan.new_indices.len(),
            already_imported: export.visits.len() - plan.new_indices.len(),
            expires_in_seconds: PREVIEW_LIFETIME.as_secs(),
        };
        self.pending = Some(PendingPreview {
            token,
            window: window.to_owned(),
            expires_at,
            revision,
            export,
        });
        Ok(preview)
    }

    pub fn cancel(&mut self, window: &str, token: &str) {
        if self.pending.as_ref().is_some_and(|pending| {
            pending.expires_at <= Instant::now()
                || (pending.window == window && pending.token == token)
        }) {
            self.clear_preview();
        }
    }

    pub fn confirm(
        &mut self,
        window: &str,
        token: &str,
        authorized: bool,
    ) -> Result<ImportResult, ImportError> {
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.expires_at <= Instant::now())
        {
            self.clear_preview();
        }
        let pending = self.pending.as_ref().ok_or(ImportError::StalePreview)?;
        if pending.window != window || pending.token != token {
            return Err(ImportError::StalePreview);
        }
        if !authorized {
            return Err(ImportError::ConsentRequired);
        }
        let pending = self.pending.take().ok_or(ImportError::StalePreview)?;

        self.connect_if_present()?;
        let new_library = self.connection.is_none();
        if new_library != pending.revision.is_none() {
            return Err(ImportError::StalePreview);
        }
        if new_library {
            self.create_library()?;
        }
        let connection = self
            .connection
            .as_mut()
            .ok_or(ImportError::LibraryUnavailable)?;
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if let Some(revision) = pending.revision {
            if data_version(&transaction)? != revision {
                return Err(ImportError::StalePreview);
            }
        }
        apply_migrations(&transaction).map_err(|_| ImportError::LibraryUnavailable)?;
        let plan = plan_import(&transaction, &pending.export)?;
        let result = write_import(&transaction, &pending.export, &plan)?;
        transaction.commit()?;
        self.deletion = None;
        Ok(result)
    }

    fn connect_if_present(&mut self) -> Result<(), ImportError> {
        if self.connection.is_some() {
            return Ok(());
        }
        let path = self.directory.join("library.sqlite");
        match fs::symlink_metadata(&path) {
            Ok(metadata) if private_file(&metadata) => {
                let directory = private_directory(&self.directory)?;
                let connection = Connection::open_with_flags(
                    directory.join("library.sqlite"),
                    OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
                )?;
                configure_connection(&connection)?;
                self.connection = Some(connection);
                Ok(())
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            _ => Err(ImportError::LibraryUnavailable),
        }
    }

    fn create_library(&mut self) -> Result<(), ImportError> {
        let mut directory = DirBuilder::new();
        directory.recursive(true);
        let mut file = OpenOptions::new();
        file.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
            directory.mode(0o700);
            file.mode(0o600);
        }
        directory
            .create(&self.directory)
            .map_err(|_| ImportError::LibraryUnavailable)?;
        let directory = private_directory(&self.directory)?;
        file.open(directory.join("library.sqlite"))
            .map_err(|error| {
                if error.kind() == ErrorKind::AlreadyExists {
                    ImportError::StalePreview
                } else {
                    ImportError::LibraryUnavailable
                }
            })?;
        self.connect_if_present()
    }
}

fn private_directory(path: &Path) -> Result<PathBuf, ImportError> {
    let metadata = fs::symlink_metadata(path).map_err(|_| ImportError::LibraryUnavailable)?;
    if !metadata.is_dir() || !private_permissions(&metadata) {
        return Err(ImportError::LibraryUnavailable);
    }
    // macOS can expose trusted ancestors through aliases such as /var.
    // Resolve those before passing the library filename to SQLite with NOFOLLOW.
    path.canonicalize()
        .map_err(|_| ImportError::LibraryUnavailable)
}

fn private_file(metadata: &fs::Metadata) -> bool {
    metadata.is_file() && private_permissions(metadata)
}

fn private_permissions(metadata: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o077 == 0
    }
    #[cfg(not(unix))]
    {
        let _ = metadata;
        true
    }
}

fn now_ms() -> Result<i64, ImportError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_millis()).ok())
        .ok_or(ImportError::LibraryUnavailable)
}

fn data_version(connection: &Connection) -> rusqlite::Result<i64> {
    connection.pragma_query_value(None, "data_version", |row| row.get(0))
}

impl From<rusqlite::Error> for ImportError {
    fn from(_: rusqlite::Error) -> Self {
        Self::LibraryUnavailable
    }
}

struct Plan {
    source_id: Option<i64>,
    new_indices: Vec<usize>,
}

impl Plan {
    fn all_new(export: &Export) -> Self {
        Self {
            source_id: None,
            new_indices: (0..export.visits.len()).collect(),
        }
    }
}

fn plan_import(connection: &Connection, export: &Export) -> Result<Plan, ImportError> {
    if read_schema_version(connection).map_err(|_| ImportError::LibraryUnavailable)? == 0 {
        return Ok(Plan::all_new(export));
    }
    let source_id = connection
        .query_row(
            "SELECT id FROM sources WHERE kind = 'chrome' AND namespace = ?1",
            [&export.source_namespace],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    let Some(source_id) = source_id else {
        return Ok(Plan::all_new(export));
    };

    let mut statement = connection.prepare_cached(
        "SELECT visited_at_ms, safe_url FROM visits WHERE source_id = ?1 AND visit_key = ?2",
    )?;
    let mut new_indices = Vec::new();
    for (index, visit) in export.visits.iter().enumerate() {
        let existing = statement
            .query_row(params![source_id, visit.visit_key], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })
            .optional()?;
        match existing {
            None => new_indices.push(index),
            Some((time, url)) if time == visit.visited_at_ms && url == visit.safe_url => {}
            Some(_) => return Err(ImportError::ConflictingVisit),
        }
    }
    Ok(Plan {
        source_id: Some(source_id),
        new_indices,
    })
}

fn write_import(
    transaction: &Transaction<'_>,
    export: &Export,
    plan: &Plan,
) -> Result<ImportResult, ImportError> {
    let inserted = plan.new_indices.len();
    let already_imported = export.visits.len() - inserted;
    if inserted == 0 {
        return Ok(ImportResult {
            inserted,
            already_imported,
        });
    }

    let now = now_ms()?;
    let source_id = match plan.source_id {
        Some(id) => id,
        None => {
            transaction.execute(
                "INSERT INTO sources (kind, namespace, created_at_ms) VALUES ('chrome', ?1, ?2)",
                params![export.source_namespace, now],
            )?;
            transaction.last_insert_rowid()
        }
    };
    transaction.execute(
        "INSERT INTO imports (source_id, starts_at_ms, ends_at_ms, imported_at_ms, format_version, partial)
         VALUES (?1, ?2, ?3, ?4, 1, ?5)",
        params![source_id, export.starts_at_ms, export.ends_at_ms, now, matches!(export.coverage, Coverage::Partial)],
    )?;
    let import_id = transaction.last_insert_rowid();
    let mut insert = transaction.prepare(
        "INSERT INTO visits (source_id, import_id, visit_key, visited_at_ms, safe_url, host, path, title)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for &index in &plan.new_indices {
        let visit = &export.visits[index];
        insert.execute(params![
            source_id,
            import_id,
            visit.visit_key,
            visit.visited_at_ms,
            visit.safe_url,
            visit.host,
            visit.path,
            visit.title,
        ])?;
    }
    Ok(ImportResult {
        inserted,
        already_imported,
    })
}

#[cfg(test)]
mod acceptance_perf;
#[cfg(test)]
mod tests;
