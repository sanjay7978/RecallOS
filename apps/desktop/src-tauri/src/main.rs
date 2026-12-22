#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Mutex;

use recallos_desktop::{
    history_import::{
        Deletion, ImportError, ImportResult, ImportService, NoteDraft, NotesPage, Page, Preview,
        Scope, Search, Session, SessionRequest, Timeline,
    },
    storage,
};
use tauri::{Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
async fn probe_storage() -> Result<String, &'static str> {
    tauri::async_runtime::spawn_blocking(storage::probe)
        .await
        .map_err(|_| storage::PROBE_ERROR)?
}

async fn on_library_worker<T: Send + 'static>(
    window: WebviewWindow,
    work: impl FnOnce(&mut ImportService, &WebviewWindow) -> Result<T, ImportError> + Send + 'static,
) -> Result<T, ImportError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = window.state::<Mutex<ImportService>>();
        let mut service = state.lock().map_err(|_| ImportError::LibraryUnavailable)?;
        work(&mut service, &window)
    })
    .await
    .map_err(|_| ImportError::LibraryUnavailable)?
}

#[tauri::command]
async fn preview_import(window: WebviewWindow) -> Result<Option<Preview>, ImportError> {
    on_library_worker(window, |service, window| {
        service.clear_preview();
        let selected = window
            .dialog()
            .file()
            .set_parent(window)
            .set_title("Choose a RecallOS history export")
            .add_filter("RecallOS history export", &["json"])
            .blocking_pick_file();
        let Some(selected) = selected else {
            return Ok(None);
        };
        let path = selected.into_path().map_err(|_| ImportError::CannotRead)?;
        service.preview(window.label(), &path).map(Some)
    })
    .await
}

#[tauri::command]
async fn cancel_import(window: WebviewWindow, token: String) -> Result<(), ImportError> {
    on_library_worker(window, move |service, window| {
        service.cancel(window.label(), &token);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn confirm_import(
    window: WebviewWindow,
    token: String,
    authorized: bool,
) -> Result<ImportResult, ImportError> {
    on_library_worker(window, move |service, window| {
        service.confirm(window.label(), &token, authorized)
    })
    .await
}

#[tauri::command]
async fn search_library(window: WebviewWindow, search: Search) -> Result<Page, ImportError> {
    on_library_worker(window, move |service, _| service.search(search)).await
}

#[tauri::command]
async fn preview_deletion(window: WebviewWindow, scope: Scope) -> Result<Deletion, ImportError> {
    on_library_worker(window, move |service, window| {
        service.preview_deletion(window.label(), scope)
    })
    .await
}

#[tauri::command]
async fn confirm_deletion(window: WebviewWindow, token: String) -> Result<usize, ImportError> {
    on_library_worker(window, move |service, window| {
        service.confirm_deletion(window.label(), &token)
    })
    .await
}

#[tauri::command]
async fn cancel_deletion(window: WebviewWindow, token: String) -> Result<(), ImportError> {
    on_library_worker(window, move |service, window| {
        service.cancel_deletion(window.label(), &token);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn list_sessions(window: WebviewWindow, page: u32) -> Result<Timeline, ImportError> {
    on_library_worker(window, move |service, _| service.timeline(page)).await
}

#[tauri::command]
async fn recover_session(
    window: WebviewWindow,
    request: SessionRequest,
) -> Result<Session, ImportError> {
    on_library_worker(window, move |service, _| service.session(request)).await
}

#[tauri::command]
async fn open_resource(window: WebviewWindow, visit_id: i64) -> Result<(), ImportError> {
    on_library_worker(window, move |service, _| {
        let url = service.resource_url(visit_id)?;
        open::that_detached(url).map_err(|_| ImportError::CannotOpenResource)
    })
    .await
}

#[tauri::command]
async fn list_session_notes(
    window: WebviewWindow,
    anchor: i64,
    page: u32,
) -> Result<NotesPage, ImportError> {
    on_library_worker(window, move |service, _| {
        service.session_notes(anchor, page)
    })
    .await
}

#[tauri::command]
async fn save_cited_note(window: WebviewWindow, draft: NoteDraft) -> Result<i64, ImportError> {
    on_library_worker(window, move |service, _| service.save_note(draft)).await
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let directory = app.path().app_data_dir()?.join("library");
            app.manage(Mutex::new(ImportService::new(directory)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            probe_storage,
            preview_import,
            cancel_import,
            confirm_import,
            search_library,
            preview_deletion,
            confirm_deletion,
            cancel_deletion,
            list_sessions,
            recover_session,
            open_resource,
            list_session_notes,
            save_cited_note
        ])
        .run(tauri::generate_context!())
        .expect("failed to start RecallOS");
}
