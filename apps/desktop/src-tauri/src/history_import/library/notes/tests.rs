use rusqlite::{Connection, params};
use serde_json::json;

use super::*;
use crate::history_import::library::tests::{Workspace, fixture};
use crate::history_import::{Scope, Search};

fn imported(workspace: &Workspace) -> ImportService {
    let mut service = ImportService::new(workspace.library());
    let mut export = fixture();
    let first = export["visits"][0]["visitedAtMs"].as_i64().unwrap();
    export["allowedHosts"] = json!(["example.com", "docs.example.com"]);
    export["visits"][0]["title"] = json!("Synthetic Quartz comparison");
    export["visits"][1]["safeUrl"] = json!("https://docs.example.com/guides/option");
    export["visits"].as_array_mut().unwrap().push(json!({
        "visitKey":"103", "visitedAtMs":first + 60*60_000,
        "safeUrl":"https://docs.example.com/guides/later", "title":"Later research",
    }));
    assert_eq!(import(&mut service, workspace, &export), 3);
    service
}

fn import(service: &mut ImportService, workspace: &Workspace, export: &serde_json::Value) -> usize {
    let file = workspace.export(export.to_string());
    let preview = service.preview("main", &file).unwrap();
    service
        .confirm("main", &preview.token, true)
        .unwrap()
        .inserted
}

fn draft(kind: NoteKind, body: &str, visits: &[i64]) -> NoteDraft {
    NoteDraft {
        id: None,
        kind,
        body: body.to_owned(),
        visit_ids: visits.to_vec(),
    }
}

#[test]
fn resumes_research_after_restart_and_preserves_only_user_written_claims() {
    let workspace = Workspace::new();
    let mut service = imported(&workspace);
    assert_eq!(
        import(&mut service, &workspace, &{
            let mut replay = fixture();
            replay["allowedHosts"] = json!(["example.com", "docs.example.com"]);
            replay["visits"][1]["safeUrl"] = json!("https://docs.example.com/guides/option");
            replay
        }),
        0
    );
    drop(service);
    let mut service = ImportService::new(workspace.library());
    let page = serde_json::to_value(
        service
            .search(Search {
                query: "Quartz".into(),
                ..Search::default()
            })
            .unwrap(),
    )
    .unwrap();
    let anchor = page["rows"][0]["id"].as_i64().unwrap();
    assert_eq!(anchor, 1);
    assert!(service.session_notes(anchor, 0).unwrap().notes.is_empty());

    let statements = [
        (NoteKind::Decision, "Use Quartz for the prototype.", vec![1]),
        (
            NoteKind::Rejection,
            "Set aside the other option.",
            vec![1, 2],
        ),
        (NoteKind::Question, "What is the cold-start cost?", vec![2]),
        (NoteKind::NextStep, "Measure a clean launch.", vec![1]),
    ];
    for (kind, body, ids) in &statements {
        service.save_note(draft(*kind, body, ids)).unwrap();
    }
    drop(service);
    let mut service = ImportService::new(workspace.library());
    let notes = service.session_notes(anchor, 0).unwrap().notes;
    assert_eq!(notes.len(), 4);
    for (kind, body, ids) in statements {
        let note = notes.iter().find(|note| note.kind == kind).unwrap();
        assert_eq!(note.body, body);
        assert_eq!(
            note.citations
                .iter()
                .map(|visit| visit.id)
                .collect::<Vec<_>>(),
            ids
        );
        for visit in &note.citations {
            assert!(visit.in_session);
            assert_eq!(service.resource_url(visit.id).unwrap(), visit.url);
        }
    }
    assert!(service.session_notes(3, 0).unwrap().notes.is_empty());

    let deletion = service
        .preview_deletion(
            "main",
            Scope::Host {
                host: "example.com".into(),
            },
        )
        .unwrap();
    assert_eq!((deletion.count, deletion.note_count), (1, 3));
    service.confirm_deletion("main", &deletion.token).unwrap();
    drop(service);
    let mut service = ImportService::new(workspace.library());
    assert!(matches!(
        service.session_notes(1, 0),
        Err(ImportError::VisitUnavailable)
    ));
    let notes = service.session_notes(2, 0).unwrap().notes;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].kind, NoteKind::Question);
    assert_eq!(
        serde_json::to_value(
            service
                .search(Search {
                    query: "Quartz".into(),
                    ..Search::default()
                })
                .unwrap()
        )
        .unwrap()["matches"],
        0
    );
}

#[test]
fn validation_and_editing_replace_citations_atomically() {
    let workspace = Workspace::new();
    let mut service = imported(&workspace);
    assert_eq!(
        service.save_note(draft(NoteKind::Decision, "Text", &[])),
        Err(ImportError::InvalidNote)
    );
    assert_eq!(
        service.save_note(draft(NoteKind::Decision, "   ", &[1])),
        Err(ImportError::InvalidNote)
    );
    assert_eq!(
        service.save_note(draft(NoteKind::Question, "Missing", &[1, 900])),
        Err(ImportError::VisitUnavailable)
    );
    let id = service
        .save_note(draft(NoteKind::Decision, "Original", &[1, 1]))
        .unwrap();
    let edit = |visits: &[i64]| NoteDraft {
        id: Some(id),
        ..draft(NoteKind::NextStep, "Edited", visits)
    };
    assert_eq!(
        service.save_note(edit(&[99])),
        Err(ImportError::VisitUnavailable)
    );
    let initial = service.session_notes(1, 0).unwrap().notes.remove(0);
    assert_eq!(
        (initial.body.as_str(), initial.citations.len()),
        ("Original", 1)
    );
    assert_eq!(service.save_note(edit(&[2, 3])), Ok(id));
    let updated = service.session_notes(1, 0).unwrap().notes.remove(0);
    assert_eq!(updated.kind, NoteKind::NextStep);
    assert_eq!(updated.body, "Edited");
    assert_eq!(
        updated
            .citations
            .iter()
            .map(|visit| (visit.id, visit.in_session))
            .collect::<Vec<_>>(),
        [(2, true), (3, false)]
    );
    assert_eq!(service.session_notes(3, 0).unwrap().notes[0].id, id);
}

#[test]
fn notes_follow_visits_when_late_imports_and_deletion_regroup_sessions() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let mut export = fixture();
    let last = export["visits"][0]["visitedAtMs"].as_i64().unwrap() + 38 * 60_000;
    export["visits"][1]["visitedAtMs"] = json!(last);
    import(&mut service, &workspace, &export);
    let id = service
        .save_note(draft(NoteKind::Question, "Bridge", &[1, 2]))
        .unwrap();
    let flags = |service: &mut ImportService| {
        let note = service.session_notes(1, 0).unwrap().notes.remove(0);
        assert_eq!(note.id, id);
        note.citations
            .iter()
            .map(|c| c.in_session)
            .collect::<Vec<_>>()
    };
    assert_eq!(flags(&mut service), [true, false]);
    export["visits"] = json!([{
        "visitKey":"104", "visitedAtMs":last-19*60_000,
        "safeUrl":"https://example.com/guides/bridge"
    }]);
    import(&mut service, &workspace, &export);
    assert_eq!(flags(&mut service), [true, true]);
    let deletion = service
        .preview_deletion("main", Scope::Visit { id: 3 })
        .unwrap();
    assert_eq!(deletion.note_count, 0);
    service.confirm_deletion("main", &deletion.token).unwrap();
    assert_eq!(flags(&mut service), [true, false]);
}

#[test]
fn counts_unique_affected_notes_and_invalidates_stale_preview_on_save() {
    let workspace = Workspace::new();
    let mut service = imported(&workspace);
    let before = service.preview_deletion("main", Scope::All).unwrap();
    service
        .save_note(draft(NoteKind::Question, "Shared citations", &[1, 2]))
        .unwrap();
    service
        .save_note(draft(NoteKind::Decision, "Two notes", &[2, 3]))
        .unwrap();
    assert_eq!(
        service.confirm_deletion("main", &before.token),
        Err(ImportError::StalePreview)
    );
    let preview = service.preview_deletion("main", Scope::All).unwrap();
    assert_eq!((preview.count, preview.note_count), (3, 2));
    service.confirm_deletion("main", &preview.token).unwrap();
    let connection = Connection::open(workspace.db()).unwrap();
    for table in ["notes", "note_evidence", "visits"] {
        assert_eq!(
            connection
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn upgrades_a_version_one_library_when_saving_notes() {
    let workspace = Workspace::new();
    let mut service = imported(&workspace);
    let connection = Connection::open(workspace.db()).unwrap();
    connection
        .execute_batch("DROP TABLE note_evidence; DROP TABLE notes; PRAGMA user_version=1;")
        .unwrap();
    assert!(service.session_notes(1, 0).unwrap().notes.is_empty());
    service
        .save_note(draft(NoteKind::NextStep, "Preserve existing visits", &[1]))
        .unwrap();
    assert_eq!(
        connection
            .pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap(),
        2
    );
    let url: String = connection
        .query_row(
            "SELECT safe_url FROM visits WHERE id = ?1",
            params![1],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(service.resource_url(1).unwrap(), url);
    assert_eq!(service.session_notes(1, 0).unwrap().notes.len(), 1);
}

#[test]
fn failed_visit_deletion_restores_notes_and_every_citation() {
    let workspace = Workspace::new();
    let mut service = imported(&workspace);
    let id = service
        .save_note(draft(NoteKind::Question, "Keep both citations", &[1, 2]))
        .unwrap();
    let connection = Connection::open(workspace.db()).unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER test_block_visit_delete BEFORE DELETE ON visits
         BEGIN SELECT RAISE(ABORT, 'synthetic deletion failure'); END;",
        )
        .unwrap();
    let preview = service
        .preview_deletion("main", Scope::Visit { id: 1 })
        .unwrap();
    assert_eq!(preview.note_count, 1);
    assert_eq!(
        service.confirm_deletion("main", &preview.token),
        Err(ImportError::LibraryUnavailable)
    );
    let notes = service.session_notes(1, 0).unwrap().notes;
    assert_eq!(notes[0].id, id);
    assert_eq!(
        notes[0].citations.iter().map(|c| c.id).collect::<Vec<_>>(),
        [1, 2]
    );
}
