fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "probe_storage",
            "preview_import",
            "cancel_import",
            "confirm_import",
        ]),
    ))
    .expect("failed to prepare RecallOS desktop build");
}
