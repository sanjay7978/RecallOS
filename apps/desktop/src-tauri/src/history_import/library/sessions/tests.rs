use serde_json::{Value, json};

use super::*;
use crate::history_import::Scope;
use crate::history_import::library::tests::{Workspace, fixture};

const SOURCE: &str = "8cc37c3e-92ee-4a36-963e-f049266dc971";
const OTHER_SOURCE: &str = "8cc37c3e-92ee-4a36-963e-f049266dc972";
const BASE: i64 = 1767225600000;

fn import(
    workspace: &Workspace,
    service: &mut ImportService,
    source: &str,
    visits: &[(usize, i64, usize)],
) {
    let mut export = fixture();
    export["sourceNamespace"] = json!(source);
    export["startsAtMs"] = json!(visits.iter().map(|(_, time, _)| time).min().unwrap());
    export["endsAtMs"] = json!(visits.iter().map(|(_, time, _)| time).max().unwrap() + 1);
    export["visits"] = Value::Array(
        visits
            .iter()
            .map(|(key, time, resource)| {
                json!({
                    "visitKey":key.to_string(), "visitedAtMs":time,
                    "safeUrl":format!("https://example.com/guides/item-{resource}"),
                    "title":format!("Synthetic item {resource}"),
                })
            })
            .collect(),
    );
    let selected = workspace.export(export.to_string());
    let preview = service.preview("main", &selected).unwrap();
    service.confirm("main", &preview.token, true).unwrap();
}

fn request(anchor: i64) -> SessionRequest {
    SessionRequest {
        anchor,
        visit_page: 0,
        resource_page: 0,
        resource_visit: None,
    }
}

#[test]
fn groups_only_within_source_and_breaks_at_the_exact_gap() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let base = BASE;
    let almost = base + GAP_MS - 1;
    let exact = almost + GAP_MS;
    let above = exact + GAP_MS + 1;
    import(
        &workspace,
        &mut service,
        SOURCE,
        &[
            (1, base, 1),
            (2, almost, 2),
            (3, almost, 2),
            (4, exact, 3),
            (5, above, 4),
        ],
    );
    import(&workspace, &mut service, OTHER_SOURCE, &[(1, almost, 5)]);
    let timeline = service.timeline(0).unwrap();
    assert_eq!(
        timeline
            .sessions
            .iter()
            .map(|group| group.anchor)
            .collect::<Vec<_>>(),
        [5, 4, 6, 3]
    );
    assert_eq!(
        timeline
            .sessions
            .iter()
            .map(|group| group.visit_count)
            .collect::<Vec<_>>(),
        [1, 1, 1, 3]
    );
    assert_eq!(timeline.sessions[2].source, OTHER_SOURCE);
    let group = service.session(request(1)).unwrap();
    assert_eq!(
        (
            group.start,
            group.end,
            group.recent.id,
            group.resource_count
        ),
        (base, almost, 3, 2)
    );
    assert_eq!(
        group
            .visits
            .iter()
            .map(|visit| visit.id)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(group.resources[0].visit_count, 2);
    assert_eq!(
        service
            .session(SessionRequest {
                resource_visit: Some(6),
                ..request(1)
            })
            .err(),
        Some(ImportError::VisitUnavailable)
    );
}

#[test]
fn spring_and_fall_clock_changes_use_elapsed_time() {
    // UTC instants straddling the US Eastern spring gap and fall repeated hour.
    for before in [1_710_053_400_000_i64, 1_730_613_000_000] {
        let workspace = Workspace::new();
        let mut service = ImportService::new(workspace.library());
        let after = before + 20 * 60 * 1000;
        import(
            &workspace,
            &mut service,
            SOURCE,
            &[(1, before, 1), (2, after, 2)],
        );
        let group = service.session(request(2)).unwrap();
        assert_eq!(
            (group.start, group.end, group.visit_count),
            (before, after, 2)
        );
    }
}

#[test]
fn late_import_can_bridge_sessions_and_deletion_can_split_them() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let between = BASE + 20 * 60 * 1000;
    import(
        &workspace,
        &mut service,
        SOURCE,
        &[(2, between * 2 - BASE, 1), (1, BASE, 1)],
    );
    assert_eq!(service.timeline(0).unwrap().sessions.len(), 2);
    import(&workspace, &mut service, SOURCE, &[(3, between, 2)]);
    let group = service.session(request(1)).unwrap();
    assert_eq!(
        group
            .visits
            .iter()
            .map(|visit| visit.id)
            .collect::<Vec<_>>(),
        [2, 3, 1]
    );
    assert_eq!(service.timeline(0).unwrap().sessions.len(), 1);
    let deletion = service
        .preview_deletion("main", Scope::Visit { id: 3 })
        .unwrap();
    service.confirm_deletion("main", &deletion.token).unwrap();
    assert_eq!(
        service.session(request(3)).err(),
        Some(ImportError::VisitUnavailable)
    );
    assert_eq!(service.timeline(0).unwrap().sessions.len(), 2);
}

#[test]
fn search_hits_recover_complete_session_across_visit_and_resource_pages() {
    use crate::history_import::Search;
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    assert!(service.timeline(0).unwrap().sessions.is_empty());
    let visits: Vec<_> = (1..=60)
        .map(|key| (key, BASE + key as i64 * 60_000, (key % 30) + 1))
        .collect();
    import(&workspace, &mut service, SOURCE, &visits);
    let search = service
        .search(Search {
            query: "synthetic".into(),
            page: 1,
            ..Search::default()
        })
        .unwrap();
    let anchor = serde_json::to_value(search).unwrap()["rows"][0]["id"]
        .as_i64()
        .unwrap();
    let first = service.session(request(anchor)).unwrap();
    assert_eq!(
        (first.visit_count, first.resource_count, first.recent.id),
        (60, 30, 60)
    );
    assert_eq!((first.visits[0].id, first.visits.len()), (1, 25));
    assert!(first.has_more_visits && first.has_more_resources);
    let last = service
        .session(SessionRequest {
            visit_page: 2,
            resource_page: 1,
            ..request(anchor)
        })
        .unwrap();
    assert_eq!(
        (last.visits[0].id, last.visits.len(), last.resources.len()),
        (51, 10, 5)
    );
    assert!(!last.has_more_visits && !last.has_more_resources);
    let recovered = service
        .session(SessionRequest {
            resource_visit: Some(60),
            ..request(anchor)
        })
        .unwrap();
    assert_eq!(
        recovered
            .visits
            .iter()
            .map(|visit| visit.id)
            .collect::<Vec<_>>(),
        [30, 60]
    );
    assert_eq!(recovered.visit_count, 2);
}

#[test]
fn timeline_pages_have_stable_anchors() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    let visits: Vec<_> = (1..=30)
        .map(|key| (key, BASE + (key as i64 * GAP_MS), 1))
        .collect();
    import(&workspace, &mut service, SOURCE, &visits);
    let first = service.timeline(0).unwrap();
    let second = service.timeline(1).unwrap();
    assert!(first.has_more);
    assert!(!second.has_more);
    assert_eq!(
        first
            .sessions
            .into_iter()
            .chain(second.sessions)
            .map(|group| group.anchor)
            .collect::<Vec<_>>(),
        (1..=30).rev().collect::<Vec<_>>()
    );
}

#[test]
fn resource_lookup_rejects_deleted_missing_unsafe_and_inconsistent_records() {
    let workspace = Workspace::new();
    let mut service = ImportService::new(workspace.library());
    import(&workspace, &mut service, SOURCE, &[(1, BASE, 1)]);
    assert_eq!(
        service.resource_url(1).unwrap(),
        "https://example.com/guides/item-1"
    );
    assert_eq!(service.resource_url(99), Err(ImportError::VisitUnavailable));

    let connection = Connection::open(workspace.db()).unwrap();
    for (key, url) in [
        ("file", "file:///etc/passwd"),
        ("scheme", "javascript:alert(1)"),
        ("private", "https://127.0.0.1/"),
        ("query", "https://example.com/guides/item-1?secret=dummy"),
        ("route", "https://example.com/account"),
        ("mismatch", "https://example.org/guides/item-1"),
    ] {
        connection.execute(
            "INSERT INTO visits (source_id, import_id, visit_key, visited_at_ms, safe_url,host,path)
             SELECT source_id,import_id,?1,visited_at_ms,?2,host,path FROM visits WHERE id = 1",
            params![key,url],
        ).unwrap();
        assert_eq!(
            service.resource_url(connection.last_insert_rowid()),
            Err(ImportError::UnsafeRecord)
        );
    }
    let deletion = service
        .preview_deletion("main", Scope::Visit { id: 1 })
        .unwrap();
    service.confirm_deletion("main", &deletion.token).unwrap();
    assert_eq!(service.resource_url(1), Err(ImportError::VisitUnavailable));
}
