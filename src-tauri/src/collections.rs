//! The parts of collections that need a file from the import queue, a dialog or LOOT. `request`
//! answers everything else.
use super::{beside, dialog, downloads, imports, imports::offered, work};
use atrium_storage::{
    collections::{Added, Export, Note},
    Failure, ImportResult, Inspect, Target,
};
use tauri::AppHandle;

/// Adds the collection in a file that the user chose or downloaded. `NOT_COLLECTION` means that
/// it is an ordinary mod.
#[tauri::command]
pub async fn add_collection(app: AppHandle, token: u64) -> Result<Added, Failure> {
    let entry = offered(&app, token)?;
    work("Adding a collection", move || {
        let added = beside(&app)?.add_collection(&entry.path, None, entry.progress(&app));
        entry.finish(&app, &added);
        added
    })
    .await
}

/// Installs one mod of a collection from a file that the user chose.
#[tauri::command]
pub async fn install_collected(
    app: AppHandle,
    id: String,
    position: usize,
    token: u64,
) -> Result<ImportResult, Failure> {
    let entry = offered(&app, token)?;
    work("Installing a mod of a collection", move || {
        let mut store = beside(&app)?;
        let sums = downloads::sums(&app, &entry.path);
        let mut progress = entry.progress(&app);
        let staging = store.staging()?;
        let package = imports::ahead(&staging, &entry.path, sums.as_ref(), &mut progress);
        let result = package.and_then(|package| {
            let archive = Some((package, sums.as_ref()));
            store.install_collected(&id, position, archive, &mut progress)
        });
        drop(progress);
        entry.finish(&app, &result);
        result
    })
    .await
}

/// Writes a saved profile as a collection. Answers nothing if the user closes the dialog.
#[tauri::command]
pub async fn export_collection(
    app: AppHandle,
    target: Target,
    about: Export,
) -> Result<Option<Vec<Note>>, Failure> {
    let dialog = dialog(&app)
        .set_title("Save the collection")
        .set_file_name("Collection.7z")
        .add_filter("Collections", &["7z"]);
    let Some(chosen) = dialog.save_file().await else {
        return Ok(None);
    };
    work("Exporting a collection", move || {
        let mut store = beside(&app)?;
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = store.inspect(request, None)?.analysis.unwrap_or_default();
        let rules = atrium_loot::rules(&store, &target, &analysis)?;
        let to = chosen.path();
        store
            .export_collection(&target, &analysis, about, rules, to, |_| true)
            .map(Some)
    })
    .await
}
