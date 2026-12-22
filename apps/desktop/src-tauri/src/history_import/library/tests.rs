use std::{env, process::Command};

use serde_json::{Value, json};

use super::*;

const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../contracts/fixtures/chrome-history-v1.json"
));

pub(super) struct Workspace(PathBuf);

impl Workspace {
    pub(super) fn new() -> Self {
        let directory = env::temp_dir().join(format!("recallos-import-test-{}", Uuid::new_v4()));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    pub(super) fn library(&self) -> PathBuf {
        self.0.join("library")
    }

    pub(super) fn db(&self) -> PathBuf {
        self.library().join("library.sqlite")
    }

    pub(super) fn export(&self, contents: impl AsRef<[u8]>) -> PathBuf {
        let destination = self.0.join("history.json");
        fs::write(&destination, contents).unwrap();
        destination
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}

fn counts(path: &Path) -> (i64, i64, i64, i64) {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .unwrap()
        .query_row(
            "SELECT (SELECT count(*) FROM sources), (SELECT count(*) FROM imports),
                    (SELECT count(*) FROM visits),
                    (SELECT count(*) FROM visit_fts WHERE visit_fts MATCH 'planning')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap()
}

#[test]
fn previews_synthetic_visits_and_only_imports_the_reviewed_snapshot() {
    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let mut service = ImportService::new(workspace.library());
    let preview = service.preview("main", &path).unwrap();
    assert!(matches!(preview.coverage, Coverage::Partial));
    assert_eq!(preview.allowed_hosts, ["example.com"]);
    assert_eq!((preview.new_visits, preview.already_imported), (2, 0));
    assert_eq!(preview.visits.len(), 2);
    assert!(preview.visits[1].title.is_none());
    assert!(!workspace.library().exists());
    assert!(matches!(
        service.confirm("main", &preview.token, false),
        Err(ImportError::ConsentRequired)
    ));
    assert!(!workspace.library().exists());

    let mut changed = fixture();
    changed["visits"][0]["title"] = json!("Changed after preview");
    workspace.export(changed.to_string());
    let result = service.confirm("main", &preview.token, true).unwrap();
    assert_eq!((result.inserted, result.already_imported), (2, 0));
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
    assert!(matches!(
        service.confirm("main", &preview.token, true),
        Err(ImportError::StalePreview)
    ));
    let connection = service.connection.as_ref().unwrap();
    let (title, partial): (String, bool) = connection.query_row(
        "SELECT title, partial FROM visits JOIN imports ON imports.id = visits.import_id WHERE visit_key = '101'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    ).unwrap();
    assert_eq!(title, "Synthetic query planning guide");
    assert!(partial);
}

#[test]
fn rejects_untrusted_shapes_bounds_urls_and_titles_before_opening_a_library() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let mut cases = Vec::new();
    for (field, value) in [
        ("version", json!(2)),
        ("scope", json!("incognito")),
        ("sourceNamespace", json!("a user name")),
        ("endsAtMs", json!(1769000000000_i64)),
        ("unrecognized", json!(true)),
    ] {
        let mut data = fixture();
        data[field] = value;
        cases.push((data, ImportError::InvalidExport));
    }
    for url in [
        "http://example.com/",
        "https://example.org/",
        "https://example.com/private-research",
        "https://example.com/guides%2fquery",
        "https://example.com/?search=dummy",
        "https://example.com/#dummy",
        "https://example.com:8080/",
        "https://example.com:443/",
        "https://user:dummy@example.com/",
        "https://example.com/ghp_synthetic",
        "https://example.com/1234567890123456",
    ] {
        let mut data = fixture();
        data["visits"][0]["safeUrl"] = json!(url);
        cases.push((data, ImportError::UnsafeRecord));
    }
    for host in [
        "localhost",
        "127.0.0.1",
        "my-device.local",
        "auth.example.com",
        "example.*",
    ] {
        let mut data = fixture();
        data["allowedHosts"] = json!([host]);
        cases.push((data, ImportError::UnsafeRecord));
    }
    for title in [
        "<img src=x>",
        "Authorization: Bearer dummy",
        "title\u{202e}",
    ] {
        let mut data = fixture();
        data["visits"][0]["title"] = json!(title);
        cases.push((data, ImportError::UnsafeRecord));
    }
    let mut data = fixture();
    data["visits"][0]["visitedAtMs"] = data["endsAtMs"].clone();
    cases.push((data, ImportError::InvalidExport));
    let mut data = fixture();
    data["visits"][0]["rawUrl"] = json!("unknown field");
    cases.push((data, ImportError::InvalidExport));
    let mut data = fixture();
    data["visits"] = json!(vec![data["visits"][0].clone(); 5001]);
    cases.push((data, ImportError::InvalidExport));

    for (data, expected) in cases {
        let path = workspace.export(data.to_string());
        assert_eq!(service.preview("main", &path).err(), Some(expected));
        assert!(!workspace.library().exists());
    }
}

#[test]
fn rejects_oversized_truncated_and_nonregular_files() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    for (bytes, expected) in [
        (
            &FIXTURE.as_bytes()[..FIXTURE.len() / 2],
            ImportError::InvalidExport,
        ),
        (&vec![b' '; 5 * 1024 * 1024 + 1], ImportError::FileTooLarge),
    ] {
        let path = workspace.export(bytes);
        assert_eq!(service.preview("main", &path).err(), Some(expected));
    }
    assert_eq!(
        service.preview("main", &workspace.0).err(),
        Some(ImportError::CannotRead)
    );
    assert!(!workspace.library().exists());
}

#[cfg(unix)]
#[test]
fn refuses_symlink_exports_and_keeps_the_library_owner_only() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let link = workspace.0.join("linked.json");
    symlink(&path, &link).unwrap();
    let mut service = ImportService::new(workspace.library());
    assert_eq!(
        service.preview("main", &link).err(),
        Some(ImportError::CannotRead)
    );
    assert!(!workspace.library().exists());

    let preview = service.preview("main", &path).unwrap();
    service.confirm("main", &preview.token, true).unwrap();
    for path in [workspace.library(), workspace.db()] {
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0);
    }
}

#[test]
fn counts_repeated_keys_and_atomically_rejects_conflicting_identities() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let mut export = fixture();
    let mut duplicate = export["visits"][0].clone();
    duplicate["visitedAtMs"] = json!(1767225900001_i64);
    export["visits"].as_array_mut().unwrap().push(duplicate);
    let path = workspace.export(export.to_string());
    assert_eq!(
        service.preview("main", &path).err(),
        Some(ImportError::ConflictingVisit)
    );
    assert!(!workspace.library().exists());

    export["visits"][2] = export["visits"][0].clone();
    workspace.export(export.to_string());
    let preview = service.preview("main", &path).unwrap();
    assert_eq!(preview.repeated_in_file, 1);
    assert_eq!(
        service
            .confirm("main", &preview.token, true)
            .unwrap()
            .inserted,
        2
    );
    export["visits"][0]["safeUrl"] = json!("https://example.com/guides/another-guide");
    export["visits"].as_array_mut().unwrap().pop();
    workspace.export(export.to_string());
    assert_eq!(
        service.preview("main", &path).err(),
        Some(ImportError::ConflictingVisit)
    );
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
}

#[test]
fn canceled_replaced_expired_and_foreign_window_previews_cannot_commit() {
    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let mut service = ImportService::new(workspace.library());
    let canceled = service.preview("main", &path).unwrap();
    service.cancel("main", &canceled.token);
    assert_eq!(
        service.confirm("main", &canceled.token, true).err(),
        Some(ImportError::StalePreview)
    );

    let replaced = service.preview("main", &path).unwrap();
    let current = service.preview("main", &path).unwrap();
    assert_eq!(
        service.confirm("main", &replaced.token, true).err(),
        Some(ImportError::StalePreview)
    );
    assert_eq!(
        service.confirm("other", &current.token, true).err(),
        Some(ImportError::StalePreview)
    );
    service.pending.as_mut().unwrap().expires_at = Instant::now();
    assert_eq!(
        service.confirm("main", &current.token, true).err(),
        Some(ImportError::StalePreview)
    );
    assert!(!workspace.library().exists());
}

#[test]
fn restart_and_external_mutations_invalidate_previews() {
    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let mut service = ImportService::new(workspace.library());
    let first = service.preview("main", &path).unwrap();
    drop(service);
    let mut service = ImportService::new(workspace.library());
    assert_eq!(
        service.confirm("main", &first.token, true).err(),
        Some(ImportError::StalePreview)
    );

    let next = service.preview("main", &path).unwrap();
    service.confirm("main", &next.token, true).unwrap();
    let stale = service.preview("main", &path).unwrap();
    let external = Connection::open(workspace.db()).unwrap();
    external
        .execute("UPDATE sources SET created_at_ms = created_at_ms + 1", [])
        .unwrap();
    assert_eq!(
        service.confirm("main", &stale.token, true).err(),
        Some(ImportError::StalePreview)
    );
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
}

#[test]
fn a_library_created_by_another_instance_invalidates_an_empty_preview() {
    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let mut first = ImportService::new(workspace.library());
    let stale = first.preview("main", &path).unwrap();
    let mut second = ImportService::new(workspace.library());
    let current = second.preview("main", &path).unwrap();
    second.confirm("main", &current.token, true).unwrap();

    assert_eq!(
        first.confirm("main", &stale.token, true).err(),
        Some(ImportError::StalePreview)
    );
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
}

#[test]
fn reimport_creates_no_empty_batch_and_preserves_original_titles() {
    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let mut service = ImportService::new(workspace.library());
    let first = service.preview("main", &path).unwrap();
    service.confirm("main", &first.token, true).unwrap();
    drop(service);

    let mut export = fixture();
    export["visits"][0]["title"] = json!("Different title");
    workspace.export(export.to_string());
    let mut service = ImportService::new(workspace.library());
    let repeat = service.preview("main", &path).unwrap();
    assert_eq!((repeat.new_visits, repeat.already_imported), (0, 2));
    assert!(repeat.visits.iter().all(|visit| visit.already_imported));
    let result = service.confirm("main", &repeat.token, true).unwrap();
    assert_eq!((result.inserted, result.already_imported), (0, 2));
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
}

#[test]
fn a_write_failure_rolls_back_the_whole_batch_and_fts() {
    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let mut service = ImportService::new(workspace.library());
    let first = service.preview("main", &path).unwrap();
    service.confirm("main", &first.token, true).unwrap();
    let external = Connection::open(workspace.db()).unwrap();
    external
        .execute_batch(
            "CREATE TRIGGER test_failure BEFORE INSERT ON visits WHEN NEW.visit_key = '104'
         BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;",
        )
        .unwrap();
    let mut export = fixture();
    export["visits"][0]["visitKey"] = json!("103");
    export["visits"][1]["visitKey"] = json!("104");
    workspace.export(export.to_string());
    let preview = service.preview("main", &path).unwrap();
    assert_eq!(
        service.confirm("main", &preview.token, true).err(),
        Some(ImportError::LibraryUnavailable)
    );
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
}

#[test]
fn abrupt_process_exit_before_commit_leaves_no_partial_import() {
    const CHILD_DIRECTORY: &str = "RECALLOS_TEST_M3_CRASH_DIRECTORY";
    if let Some(directory) = env::var_os(CHILD_DIRECTORY).map(PathBuf::from) {
        let mut service = ImportService::new(directory.join("library"));
        service.create_library().unwrap();
        let export = read_export(&directory.join("history.json")).unwrap();
        let transaction = service
            .connection
            .as_mut()
            .unwrap()
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        apply_migrations(&transaction).unwrap();
        let plan = plan_import(&transaction, &export).unwrap();
        assert_eq!(
            write_import(&transaction, &export, &plan).unwrap().inserted,
            2
        );
        // Exit without dropping the connection or transaction.
        std::process::exit(81);
    }

    let workspace = Workspace::new();
    let path = workspace.export(FIXTURE);
    let exit = Command::new(env::current_exe().unwrap())
        .args(["--exact", "history_import::library::tests::abrupt_process_exit_before_commit_leaves_no_partial_import"])
        .env(CHILD_DIRECTORY, &workspace.0)
        .output()
        .unwrap();
    assert_eq!(exit.status.code(), Some(81), "{exit:?}");
    let mut service = ImportService::new(workspace.library());
    let preview = service.preview("main", &path).unwrap();
    assert_eq!((preview.new_visits, preview.already_imported), (2, 0));
    service.confirm("main", &preview.token, true).unwrap();
    assert_eq!(counts(&workspace.db()), (1, 1, 2, 2));
}

use super::controls::{Scope, Search};

fn populate(workspace: &Workspace) -> ImportService {
    let mut service = ImportService::new(workspace.library());
    let mut export = fixture();
    export["visits"][0]["title"] = json!("Café 東京");
    for index in 0..2 {
        if index == 1 {
            export["sourceNamespace"] = json!("8cc37c3e-92ee-4a36-963e-f049266dc972");
            export["allowedHosts"] = json!(["docs.example.com"]);
            for visit in export["visits"].as_array_mut().unwrap() {
                visit["safeUrl"] = json!("https://docs.example.com/guides/query-planning");
            }
        }
        let preview = service
            .preview("main", &workspace.export(export.to_string()))
            .unwrap();
        service.confirm("main", &preview.token, true).unwrap();
    }
    service
}

fn search_for(query: &str) -> Search {
    Search {
        query: query.to_owned(),
        ..Search::default()
    }
}

#[test]
fn search_handles_unicode_punctuation_exact_hosts_and_half_open_dates() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    assert_eq!(service.search(Search::default()).unwrap().total, 0);
    assert!(!workspace.library().exists());
    let mut service = populate(&workspace);
    for (text, expected) in [
        ("café 東京", 2),
        ("Cafe", 2),
        ("query-planning", 4),
        ("docs.example.com", 2),
        ("!!!", 0),
        ("missing", 0),
        ("OR *", 0),
        ("   ", 4),
    ] {
        assert_eq!(
            service.search(search_for(text)).unwrap().matches,
            expected,
            "{text}"
        );
    }
    let page = service
        .search(Search {
            host: "EXAMPLE.COM".into(),
            start: Some(1767225900000),
            end: Some(1767227400000),
            ..search_for("planning")
        })
        .unwrap();
    assert_eq!((page.total, page.matches, page.rows.len()), (4, 1, 1));
    assert_eq!(page.rows[0].host, "example.com");
    assert_eq!(
        service.search(search_for(&"x".repeat(513))).err(),
        Some(ImportError::InvalidFilter)
    );
    assert_eq!(
        service
            .search(Search {
                start: Some(20),
                end: Some(10),
                ..Search::default()
            })
            .err(),
        Some(ImportError::InvalidFilter)
    );
}

#[test]
fn paging_breaks_tied_ranks_and_times_by_id() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let mut export = fixture();
    export["visits"] = Value::Array(
        (1..=51)
            .map(|id| {
                let mut record = export["visits"][0].clone();
                record["visitKey"] = json!(id.to_string());
                record
            })
            .collect(),
    );
    let preview = service
        .preview("main", &workspace.export(export.to_string()))
        .unwrap();
    service.confirm("main", &preview.token, true).unwrap();
    for query in ["", "planning"] {
        let mut ids = vec![];
        for page in 0..4 {
            let result = service
                .search(Search {
                    page,
                    ..search_for(query)
                })
                .unwrap();
            assert_eq!(result.matches, 51);
            assert!(result.rows.len() <= 25);
            ids.extend(result.rows.into_iter().map(|hit| hit.id));
        }
        assert_eq!(ids, (1..=51).rev().collect::<Vec<_>>());
    }
}

#[test]
fn each_scope_deletes_exactly_the_reviewed_rows_and_cleans_orphans_after_restart() {
    for (scope, removed, remaining_sources, remaining_titles) in [
        (Scope::Visit { id: 1 }, 1, 2, 1),
        (
            Scope::Host {
                host: "example.com".into(),
            },
            2,
            1,
            1,
        ),
        (
            Scope::Range {
                start: 1767225900000,
                end: 1767227400000,
            },
            2,
            2,
            0,
        ),
        (
            Scope::Source {
                source: "8cc37c3e-92ee-4a36-963e-f049266dc972".into(),
            },
            2,
            1,
            1,
        ),
        (Scope::All, 4, 0, 0),
    ] {
        let workspace = Workspace::new();
        let mut service = populate(&workspace);
        let preview = service.preview_deletion("main", scope).unwrap();
        assert_eq!(preview.count, removed);
        assert_eq!(counts(&workspace.db()), (2, 2, 4, 4));
        assert_eq!(
            service.confirm_deletion("main", &preview.token).unwrap(),
            removed
        );
        assert_eq!(
            service.confirm_deletion("main", &preview.token).err(),
            Some(ImportError::StalePreview)
        );
        drop(service);
        let remaining = 4 - removed as i64;
        assert_eq!(
            counts(&workspace.db()),
            (remaining_sources, remaining_sources, remaining, remaining)
        );
        let mut reopened = ImportService::new(workspace.library());
        assert_eq!(
            reopened.search(search_for("東京")).unwrap().matches,
            remaining_titles
        );
        assert_eq!(
            reopened.search(search_for("planning")).unwrap().matches,
            remaining
        );
    }
}

#[test]
fn deletion_requires_live_window_token_and_invalidates_imports() {
    let workspace = Workspace::new();
    let mut service = populate(&workspace);
    let canceled = service.preview_deletion("main", Scope::All).unwrap();
    service.cancel_deletion("main", &canceled.token);
    assert_eq!(
        service.confirm_deletion("main", &canceled.token).err(),
        Some(ImportError::StalePreview)
    );
    let stale = service.preview_deletion("main", Scope::All).unwrap();
    let other = Connection::open(workspace.db()).unwrap();
    other
        .execute("UPDATE sources SET created_at_ms = created_at_ms + 1", [])
        .unwrap();
    assert_eq!(
        service.confirm_deletion("main", &stale.token).err(),
        Some(ImportError::StalePreview)
    );
    let import = service.preview("main", &workspace.export(FIXTURE)).unwrap();
    let deletion = service.preview_deletion("main", Scope::All).unwrap();
    assert_eq!(
        service.confirm_deletion("other", &deletion.token).err(),
        Some(ImportError::StalePreview)
    );
    assert_eq!(counts(&workspace.db()), (2, 2, 4, 4));
    service.confirm_deletion("main", &deletion.token).unwrap();
    assert_eq!(
        service.confirm("main", &import.token, true).err(),
        Some(ImportError::StalePreview)
    );
    assert_eq!(counts(&workspace.db()), (0, 0, 0, 0));
}

#[test]
fn failed_cleanup_rolls_back_visits_and_index() {
    let workspace = Workspace::new();
    let mut service = populate(&workspace);
    let other = Connection::open(workspace.db()).unwrap();
    other.execute_batch("CREATE TRIGGER fail_cleanup BEFORE DELETE ON imports BEGIN SELECT RAISE(ABORT, 'fixture'); END;").unwrap();
    let deletion = service.preview_deletion("main", Scope::All).unwrap();
    assert_eq!(
        service.confirm_deletion("main", &deletion.token).err(),
        Some(ImportError::LibraryUnavailable)
    );
    assert_eq!(counts(&workspace.db()), (2, 2, 4, 4));
}
