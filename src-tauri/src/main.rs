#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launcher;

use atrium_storage::{
    Action, DeploymentPlan, DeploymentState, Failure, ImportResult, Inspect, LibraryFile, Metadata,
    Progress, Report, Resolution, Store, Workspace,
};
use serde::Serialize;
use std::{
    collections::VecDeque,
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError, TryLockError,
    },
    time::Instant,
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, WindowEvent};

type Database = Mutex<Store>;
/// Opens the library on first use, so that a failure reaches the page, which offers a retry.
fn database(app: &AppHandle) -> Result<&Database, Failure> {
    if app.try_state::<Database>().is_none() {
        let dir = app.path().app_data_dir().map_err(std::io::Error::other)?;
        std::fs::create_dir_all(&dir)?;
        app.manage(Mutex::new(Store::open(&dir.join("skyrim-se.sqlite3"))?));
    }
    Ok(app.state::<Database>().inner())
}
fn acquire<T>(store: &Mutex<T>) -> Result<MutexGuard<'_, T>, Failure> {
    match store.try_lock() {
        Ok(guard) => Ok(guard),
        // A panic rolls back its transaction on the way out, so later calls are safe.
        Err(TryLockError::Poisoned(guard)) => Ok(guard.into_inner()),
        Err(TryLockError::WouldBlock) => Err(Failure::new(
            "BUSY",
            "The library is busy. Finish the current operation first.",
        )),
    }
}
fn db(app: &AppHandle) -> Result<MutexGuard<'_, Store>, Failure> {
    acquire(database(app)?)
}
#[tauri::command]
async fn workspace(app: AppHandle, action: Action) -> Result<Workspace, Failure> {
    tauri::async_runtime::spawn_blocking(move || db(&app)?.execute(action))
        .await
        .map_err(worker_error)?
}

#[tauri::command]
async fn inspect_profile(app: AppHandle, request: Inspect) -> Result<Report, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        // The page starts these checks by itself, so they wait for a comparison to finish.
        let store = database(&app)?.lock();
        store
            .unwrap_or_else(PoisonError::into_inner)
            .inspect(request, None)
    })
    .await
    .map_err(worker_error)?
}

#[tauri::command]
async fn compare_folder(
    app: AppHandle,
    target: atrium_storage::Target,
) -> Result<Option<Report>, Failure> {
    let Some(chosen) = rfd::AsyncFileDialog::new()
        .set_title("Compare a test Data folder (read only)")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let folder = chosen.path().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        db(&app)?
            .inspect(
                Inspect {
                    target,
                    draft: None,
                },
                Some(&folder),
            )
            .map(Some)
    })
    .await
    .map_err(worker_error)?
}

#[tauri::command]
async fn choose_deployment_folder(app: AppHandle) -> Result<Option<DeploymentState>, Failure> {
    let Some(chosen) = rfd::AsyncFileDialog::new()
        .set_title("Select a disposable deployment folder. Do not select Skyrim.")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    tauri::async_runtime::spawn_blocking(move || db(&app)?.choose_target(chosen.path()).map(Some))
        .await
        .map_err(worker_error)?
}

#[tauri::command]
async fn preview_deployment(
    app: AppHandle,
    target: Option<atrium_storage::Target>,
) -> Result<DeploymentPlan, Failure> {
    tauri::async_runtime::spawn_blocking(move || db(&app)?.preview_deployment(target))
        .await
        .map_err(worker_error)?
}

#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum DeploymentAction {
    Status,
    Apply {
        id: String,
    },
    Resolve {
        id: String,
        path: String,
        action: Resolution,
    },
    Recover {
        id: String,
    },
    Forget,
}

#[tauri::command]
async fn deployment(app: AppHandle, request: DeploymentAction) -> Result<DeploymentState, Failure> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut store = db(&app)?;
        match request {
            DeploymentAction::Status => store.deployment_state(),
            DeploymentAction::Apply { id } => store.apply_deployment(&id),
            DeploymentAction::Resolve { id, path, action } => {
                store.resolve_deployment(&id, &path, action)
            }
            DeploymentAction::Recover { id } => store.recover_deployment(&id),
            DeploymentAction::Forget => store.forget_target(),
        }
    })
    .await
    .map_err(worker_error)?
}

// The WebView can only import the paths chosen in the native dialog or
// delivered by a real file drop. Do not accept arbitrary paths over IPC.
#[derive(Default)]
struct Offers {
    next: u64,
    entries: VecDeque<(u64, PathBuf, Arc<AtomicBool>)>,
}
#[derive(Clone, Serialize)]
struct Offer {
    token: u64,
    filename: String,
    bytes: u64,
}
#[derive(Clone, Serialize)]
struct Update {
    token: u64,
    progress: Progress,
}
type Queue = Mutex<Offers>;

fn offer(app: &AppHandle, paths: &[PathBuf]) -> Result<Vec<Offer>, Failure> {
    if paths.len() > 32 {
        return Err(Failure::new(
            "TOO_MANY",
            "Choose up to 32 ZIP archives at a time.",
        ));
    }
    let mut queue = app.state::<Queue>().inner().lock().unwrap();
    let mut result = Vec::new();
    for path in paths {
        let meta = path.symlink_metadata()?;
        if !meta.is_file()
            || !path
                .extension()
                .is_some_and(|v| v.eq_ignore_ascii_case("zip"))
        {
            return Err(Failure::new(
                "NOT_ZIP",
                "Choose ZIP archives only. Folders, links, RAR and 7z files are unsupported.",
            ));
        }
        queue.next += 1;
        let token = queue.next;
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        result.push(Offer {
            token,
            filename,
            bytes: meta.len(),
        });
        queue
            .entries
            .push_back((token, path.clone(), Arc::new(AtomicBool::new(false))));
        if queue.entries.len() > 128 {
            queue.entries.pop_front();
        }
    }
    Ok(result)
}
#[tauri::command]
async fn choose_zips(app: AppHandle) -> Result<Vec<Offer>, Failure> {
    let chosen = rfd::AsyncFileDialog::new()
        .set_title("Import ZIP archives")
        .add_filter("ZIP archives", &["zip"])
        .pick_files()
        .await
        .unwrap_or_default();
    let paths = chosen
        .iter()
        .map(|f| f.path().to_owned())
        .collect::<Vec<_>>();
    offer(&app, &paths)
}

#[tauri::command]
fn cancel_import(queue: tauri::State<'_, Queue>, token: u64) {
    if let Some((_, _, cancel)) = queue.lock().unwrap().entries.iter().find(|e| e.0 == token) {
        cancel.store(true, Ordering::Relaxed)
    }
}
fn worker_error(_: impl std::fmt::Display) -> Failure {
    Failure::new(
        "WORKER",
        "The operation stopped unexpectedly. Reload the library and try again.",
    )
}
#[tauri::command]
async fn import_zip(
    app: AppHandle,
    token: u64,
    details: Metadata,
) -> Result<ImportResult, Failure> {
    let (_, path, cancel) = app
        .state::<Queue>()
        .inner()
        .lock()
        .unwrap()
        .entries
        .iter()
        .find(|e| e.0 == token)
        .cloned()
        .ok_or_else(|| Failure::new("EXPIRED", "Choose the archive again."))?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut store = db(&app)?;
        let mut last = None;
        let mut phase = "";
        let result = store.import_zip(&path, details, |progress| {
            if cancel.load(Ordering::Relaxed) {
                return false;
            }
            let now = Instant::now();
            if phase != progress.stage
                || last.is_none_or(|at| now.duration_since(at).as_millis() >= 80)
            {
                last = Some(now);
                phase = progress.stage;
                let _ = app.emit("import-progress", Update { token, progress });
            }
            true
        });
        if result.is_ok() || cancel.load(Ordering::Relaxed) {
            app.state::<Queue>()
                .inner()
                .lock()
                .unwrap()
                .entries
                .retain(|e| e.0 != token);
        }
        result
    })
    .await
    .map_err(worker_error)?
}
#[tauri::command]
async fn library_files(app: AppHandle, id: String) -> Result<Vec<LibraryFile>, Failure> {
    tauri::async_runtime::spawn_blocking(move || db(&app)?.list_files(&id))
        .await
        .map_err(worker_error)?
}
#[tauri::command]
async fn remove_version(app: AppHandle, id: String) -> Result<(), Failure> {
    tauri::async_runtime::spawn_blocking(move || db(&app)?.remove_version(&id))
        .await
        .map_err(worker_error)?
}
#[tauri::command]
fn open_bookmark(app: AppHandle, id: String) -> Result<(), Failure> {
    // Resolve only a stored, validated HTTP(S) URL. Never use a shell string.
    let url = db(&app)?.bookmark_url(&id)?;
    #[cfg(target_os = "macos")]
    let opener = "/usr/bin/open";
    #[cfg(target_os = "windows")]
    let opener =
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join("explorer.exe");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let opener = "xdg-open";
    let mut child = Command::new(opener)
        .arg(url)
        .spawn()
        .map_err(|_| Failure::new("OPEN", "Could not open the browser. Copy the link instead."))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
fn main() {
    tauri::Builder::default()
        .manage(Queue::default())
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let _ = window.emit("zip-drop", offer(window.app_handle(), paths));
            }
        })
        .invoke_handler(tauri::generate_handler![
            workspace,
            launcher::launcher,
            inspect_profile,
            compare_folder,
            choose_deployment_folder,
            preview_deployment,
            deployment,
            choose_zips,
            import_zip,
            cancel_import,
            library_files,
            remove_version,
            open_bookmark
        ])
        .run(tauri::generate_context!())
        .expect("Unable to start Atrium");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_running_operation_keeps_the_library_busy() {
        let store = Mutex::new(());
        std::thread::scope(|scope| {
            let stopped = scope.spawn(|| {
                let _guard = store.lock();
                panic!("stops while it holds the library");
            });
            assert!(stopped.join().is_err());
        });
        let running = acquire(&store).unwrap();
        assert_eq!(acquire(&store).unwrap_err().code, "BUSY");
        drop(running);
        assert!(acquire(&store).is_ok());
    }
}
