fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "probe_storage",
            "preview_import",
            "cancel_import",
            "confirm_import",
            "search_library",
            "preview_deletion",
            "confirm_deletion",
            "cancel_deletion",
            "list_sessions",
            "recover_session",
            "open_resource",
            "list_session_notes",
            "save_cited_note",
        ]),
    ))
    .expect("failed to prepare RecallOS desktop build");
}
