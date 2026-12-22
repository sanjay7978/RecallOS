#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use recallos_desktop::storage;

#[tauri::command]
async fn probe_storage() -> Result<String, &'static str> {
    tauri::async_runtime::spawn_blocking(storage::probe)
        .await
        .map_err(|_| storage::PROBE_ERROR)?
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![probe_storage])
        .run(tauri::generate_context!())
        .expect("failed to start RecallOS");
}
