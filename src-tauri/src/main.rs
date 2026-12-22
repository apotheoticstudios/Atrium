#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use atrium_storage::{Action, Failure, Store, Workspace};
use std::sync::Mutex;
use tauri::Manager;

#[tauri::command]
fn workspace(store: tauri::State<'_, Mutex<Store>>, action: Action) -> Result<Workspace, Failure> {
    store
        .lock()
        .map_err(|_| {
            Failure::new(
                "STORE_LOCK",
                "Restart Atrium to reconnect to your profiles.",
            )
        })?
        .execute(action)
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let store = Store::open(&dir.join("sample-skyrim-se.sqlite3"))
                .map_err(|e| std::io::Error::other(e.message))?;
            app.manage(Mutex::new(store));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![workspace])
        .run(tauri::generate_context!())
        .expect("Unable to start Atrium");
}
