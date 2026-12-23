use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{ImportService, controls::Search, sessions::SessionRequest, tests::Workspace};

const BATCHES: usize = 10;
const VISITS_PER_BATCH: usize = 5_000;
const QUERIES: usize = 100;
const START_MS: i64 = 1_767_225_600_000;
const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1_000;
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;
const HOSTS: [&str; 2] = ["example.com", "docs.example.org"];
const SOURCE: &str = "8cc37c3e-92ee-4a36-963e-f049266dc971";

fn export_batch(batch: usize) -> Value {
    let start = START_MS + batch as i64 * WEEK_MS;
    let visits: Vec<Value> = (0..VISITS_PER_BATCH)
        .map(|index| {
            let identifier = batch * VISITS_PER_BATCH + index + 1;
            let session = index / 25;
            let within_session = index % 25;
            let visited = start + (session as i64 * 44 * 60 + within_session as i64 * 30) * 1_000;
            let host = HOSTS[(session + within_session) % HOSTS.len()];
            let resource = identifier % 287;
            let topic = ["planning", "citations", "recovery", "workflow"][session % 4];
            json!({
                "visitKey": identifier.to_string(),
                "visitedAtMs": visited,
                "safeUrl": format!("https://{host}/guides/research-{resource}"),
                "title": format!("Synthetic {topic} guide {resource}"),
            })
        })
        .collect();
    json!({
        "format": "recallos.chrome-history",
        "version": 1,
        "scope": "regular-local",
        "sourceNamespace": SOURCE,
        "startsAtMs": start,
        "endsAtMs": start + WEEK_MS,
        "coverage": "complete",
        "allowedHosts": HOSTS,
        "visits": visits,
    })
}

fn mixed_search(index: usize) -> Search {
    let day = START_MS + (index % BATCHES) as i64 * WEEK_MS + DAY_MS;
    match index % 5 {
        0 => Search {
            query: "planning".into(),
            ..Search::default()
        },
        1 => Search {
            query: "workflow".into(),
            host: HOSTS[1].into(),
            ..Search::default()
        },
        2 => Search {
            query: "citations".into(),
            start: Some(day),
            end: Some(day + DAY_MS),
            ..Search::default()
        },
        3 => Search {
            host: HOSTS[0].into(),
            start: Some(day),
            end: Some(day + DAY_MS),
            ..Search::default()
        },
        _ => Search {
            query: "recovery".into(),
            host: HOSTS[1].into(),
            start: Some(day),
            end: Some(day + DAY_MS),
            ..Search::default()
        },
    }
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

#[test]
#[ignore = "M8 release benchmark with a 50,000-visit disposable library"]
fn synthetic_library_performance() {
    assert!(!cfg!(debug_assertions), "run with cargo test --release");
    let workspace = Workspace::new();
    let directory = workspace.library();
    let mut service = ImportService::new(directory.clone());
    for batch in 0..BATCHES {
        let path = workspace.export(serde_json::to_vec(&export_batch(batch)).unwrap());
        let preview = service.preview("main", &path).unwrap();
        assert_eq!(preview.new_visits, VISITS_PER_BATCH);
        let started = Instant::now();
        let result = service.confirm("main", &preview.token, true).unwrap();
        let elapsed = milliseconds(started.elapsed());
        assert_eq!(result.inserted, VISITS_PER_BATCH);
        println!(
            "import {:02} commit with {VISITS_PER_BATCH} visits: {elapsed:.2} ms",
            batch + 1
        );
    }
    drop(service);

    let mut service = ImportService::new(directory);
    // First search on a reopened SQLite connection. The OS file cache may
    // already be warm after fixture creation.
    let started = Instant::now();
    let first_page = service.search(mixed_search(0)).unwrap();
    let cold = milliseconds(started.elapsed());
    assert_eq!(first_page.total, (BATCHES * VISITS_PER_BATCH) as i64);
    assert_eq!(first_page.rows.len(), 25);
    println!("first backend search after reopening: {cold:.2} ms (25 rows, no rendering)");

    let mut warm = Vec::with_capacity(QUERIES);
    for index in 0..QUERIES {
        let search = mixed_search(index);
        let started = Instant::now();
        let page = service.search(search).unwrap();
        warm.push(started.elapsed());
        assert_eq!(page.rows.len(), 25);
    }
    warm.sort_unstable();
    let p95 = milliseconds(warm[(QUERIES * 95).div_ceil(100) - 1]);
    println!(
        "warm backend search p95 over {QUERIES} mixed queries: {p95:.2} ms (25 rows, no rendering)"
    );

    let started = Instant::now();
    let timeline = service.timeline(0).unwrap();
    let first_timeline = milliseconds(started.elapsed());
    let timeline = serde_json::to_value(timeline).unwrap();
    assert_eq!(timeline["sessions"].as_array().unwrap().len(), 25);
    let anchor = timeline["sessions"][0]["anchor"].as_i64().unwrap();
    println!("first backend session list page: {first_timeline:.2} ms");

    let started = Instant::now();
    let session = service
        .session(SessionRequest {
            anchor,
            visit_page: 0,
            resource_page: 0,
            resource_visit: None,
        })
        .unwrap();
    let first_detail = milliseconds(started.elapsed());
    assert_eq!(
        serde_json::to_value(session).unwrap()["visits"]
            .as_array()
            .unwrap()
            .len(),
        25
    );
    println!("first backend session detail page: {first_detail:.2} ms");
}
