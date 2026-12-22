use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use rusqlite::{Connection, Error, ffi, params};

use super::{LIBRARY_VERSION, OpenLibraryError, open_library, rebuild_visit_index};

struct TestLibrary(PathBuf);

impl TestLibrary {
    fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        loop {
            let directory = std::env::temp_dir().join(format!(
                "recallos-schema-test-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&directory) {
                Ok(()) => return Self(directory),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("could not create test directory: {error}"),
            }
        }
    }

    fn path(&self) -> PathBuf {
        self.0.join("library.sqlite")
    }
}

impl Drop for TestLibrary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn create_fixture(path: &Path) -> Connection {
    let connection = open_library(path).unwrap();
    connection
        .execute_batch(
            "INSERT INTO sources VALUES (1, 'chrome', 'fixture-a', 0),
                                        (2, 'chrome', 'fixture-b', 0);
             INSERT INTO imports VALUES (10, 1, 0, 100, 100, 1, 0),
                                        (20, 2, 0, 100, 100, 1, 1);",
        )
        .unwrap();
    connection
}

fn insert_visit(
    connection: &Connection,
    source: i64,
    import: i64,
    key: &str,
    time: i64,
    title: &str,
) -> rusqlite::Result<usize> {
    connection.execute(
        "INSERT INTO visits (source_id, import_id, visit_key, visited_at_ms, safe_url, host, path, title)
         VALUES (?1, ?2, ?3, ?4, 'https://example.test/manual', 'example.test', '/manual', ?5)
         ON CONFLICT (source_id, visit_key) DO NOTHING",
        params![source, import, key, time, title],
    )
}

fn schema_version(connection: &Connection) -> i64 {
    connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap()
}

fn hit_ids(connection: &Connection, pattern: &str) -> Vec<i64> {
    let mut statement = connection
        .prepare("SELECT rowid FROM visit_fts WHERE visit_fts MATCH ?1 ORDER BY rowid")
        .unwrap();
    statement
        .query_map([pattern], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

#[test]
fn migrates_an_empty_file_and_preserves_visits_on_reopen() {
    let library = TestLibrary::new();
    fs::File::create(library.path()).unwrap();
    let connection = create_fixture(&library.path());
    assert_eq!(schema_version(&connection), LIBRARY_VERSION);
    insert_visit(&connection, 1, 10, "visit-a", 4, "Synthetic engine").unwrap();
    let original_id = connection.last_insert_rowid();
    drop(connection);

    let connection = open_library(&library.path()).unwrap();
    assert_eq!(schema_version(&connection), LIBRARY_VERSION);
    let foreign_keys: bool = connection
        .pragma_query_value(None, "foreign_keys", |row| row.get(0))
        .unwrap();
    assert!(foreign_keys);
    assert_eq!(hit_ids(&connection, "engine"), [original_id]);
}

#[test]
fn newer_library_is_rejected_without_modifying_its_data() {
    let library = TestLibrary::new();
    let connection = create_fixture(&library.path());
    insert_visit(&connection, 1, 10, "visit-a", 4, "Synthetic engine").unwrap();
    let original_id = connection.last_insert_rowid();
    let future = LIBRARY_VERSION + 1;
    connection
        .pragma_update(None, "user_version", future)
        .unwrap();
    drop(connection);

    assert!(matches!(
        open_library(&library.path()),
        Err(OpenLibraryError::UnsupportedVersion { found, supported })
            if found == future && supported == LIBRARY_VERSION
    ));
    let connection = Connection::open(library.path()).unwrap();
    assert_eq!(schema_version(&connection), future);
    assert_eq!(hit_ids(&connection, "engine"), [original_id]);
}

#[test]
fn refuses_to_adopt_an_unversioned_nonempty_database() {
    let library = TestLibrary::new();
    let connection = Connection::open(library.path()).unwrap();
    connection
        .execute_batch("CREATE TABLE unrelated (id INTEGER); INSERT INTO unrelated VALUES (42);")
        .unwrap();

    assert!(matches!(
        open_library(&library.path()),
        Err(OpenLibraryError::UnversionedSchema)
    ));
    assert_eq!(schema_version(&connection), 0);
    let value: i64 = connection
        .query_row("SELECT id FROM unrelated", [], |row| row.get(0))
        .unwrap();
    assert_eq!(value, 42);
}

#[test]
fn enforces_foreign_keys_and_immutable_visits() {
    let library = TestLibrary::new();
    drop(create_fixture(&library.path()));
    let connection = open_library(&library.path()).unwrap();
    let missing_source =
        connection.execute("INSERT INTO imports VALUES (30, 99, 0, 100, 100, 1, 0)", []);
    let missing_import = insert_visit(&connection, 1, 99, "visit-a", 4, "Synthetic engine");
    let wrong_source = insert_visit(&connection, 1, 20, "visit-a", 4, "Synthetic engine");
    for result in [missing_source, missing_import, wrong_source] {
        assert!(matches!(
            result,
            Err(Error::SqliteFailure(error, _))
                if error.extended_code.get() == ffi::SQLITE_CONSTRAINT_FOREIGNKEY
        ));
    }

    insert_visit(&connection, 1, 10, "visit-a", 4, "Synthetic engine").unwrap();
    assert!(matches!(
        connection.execute("UPDATE visits SET title = 'Replacement'", []),
        Err(Error::SqliteFailure(error, _))
            if error.extended_code.get() == ffi::SQLITE_CONSTRAINT_TRIGGER
    ));
    assert!(hit_ids(&connection, "replacement").is_empty());
}

#[test]
fn deduplicates_source_keys_and_preserves_revisits_and_other_sources() {
    let library = TestLibrary::new();
    let connection = create_fixture(&library.path());
    assert_eq!(
        insert_visit(&connection, 1, 10, "visit-a", 4, "Original").unwrap(),
        1
    );
    assert_eq!(
        insert_visit(&connection, 1, 10, "visit-a", 4, "Replacement").unwrap(),
        0
    );
    assert_eq!(
        insert_visit(&connection, 1, 10, "visit-b", 8, "Revisit").unwrap(),
        1
    );
    assert_eq!(
        insert_visit(&connection, 2, 20, "visit-a", 4, "Other source").unwrap(),
        1
    );

    assert_eq!(hit_ids(&connection, "original").len(), 1);
    assert!(hit_ids(&connection, "replacement").is_empty());
    assert_eq!(hit_ids(&connection, "path:manual").len(), 3);
    assert_eq!(hit_ids(&connection, "host:example").len(), 3);
}

#[test]
fn rollback_restores_rows_and_search_entries() {
    let library = TestLibrary::new();
    let mut connection = create_fixture(&library.path());
    insert_visit(&connection, 1, 10, "visit-a", 4, "Before").unwrap();
    let original_id = connection.last_insert_rowid();

    let transaction = connection.transaction().unwrap();
    transaction.execute("DELETE FROM visits", []).unwrap();
    insert_visit(&transaction, 1, 10, "visit-b", 8, "During").unwrap();
    assert!(hit_ids(&transaction, "before").is_empty());
    assert_eq!(hit_ids(&transaction, "during").len(), 1);
    transaction.rollback().unwrap();

    assert_eq!(hit_ids(&connection, "before"), [original_id]);
    assert!(hit_ids(&connection, "during").is_empty());
    let count: i64 = connection
        .query_row(
            "SELECT count(*) FROM visits WHERE visit_key = 'visit-b'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn rebuild_and_deletion_keep_fts_in_sync_across_reopen() {
    let library = TestLibrary::new();
    let connection = create_fixture(&library.path());
    insert_visit(&connection, 1, 10, "visit-a", 4, "First manual").unwrap();
    let first_id = connection.last_insert_rowid();
    insert_visit(&connection, 1, 10, "visit-b", 8, "Second manual").unwrap();
    let second_id = connection.last_insert_rowid();
    connection
        .execute("INSERT INTO visit_fts(visit_fts) VALUES ('delete-all')", [])
        .unwrap();
    assert!(hit_ids(&connection, "title:manual").is_empty());
    rebuild_visit_index(&connection).unwrap();
    assert_eq!(hit_ids(&connection, "title:manual"), [first_id, second_id]);

    connection
        .execute("DELETE FROM visits WHERE id = ?1", [second_id])
        .unwrap();
    insert_visit(&connection, 1, 10, "visit-c", 12, "Replacement").unwrap();
    let replacement_id = connection.last_insert_rowid();
    assert!(replacement_id > second_id);
    drop(connection);

    let connection = open_library(&library.path()).unwrap();
    assert_eq!(hit_ids(&connection, "title:manual"), [first_id]);
    assert_eq!(
        hit_ids(&connection, "path:manual"),
        [first_id, replacement_id]
    );
    assert!(hit_ids(&connection, "second").is_empty());
    assert!(matches!(
        connection.query_row("SELECT id FROM visits WHERE id = ?1", [second_id], |row| {
            row.get::<_, i64>(0)
        }),
        Err(Error::QueryReturnedNoRows)
    ));
}
