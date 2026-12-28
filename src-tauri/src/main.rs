#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod launcher;
mod logs;
mod nexus;

use atrium_storage::{
    fomod::{self, Choice, Installer, Wizard},
    log::Source,
    plugins::{Line, Plugin},
    preview::{Analysis, FilePage, FileQuery, Relation, Summary},
    Action, DeploymentPlan, DeploymentState, Failure, ImportResult, Inspect, LastResult,
    LibraryFile, Metadata, NexusFile, Progress, Report, Resolution, Store, Workspace,
};
use rfd::AsyncFileDialog;
use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError, TryLockError,
    },
    time::Instant,
};
use tauri::{ipc::Response, AppHandle, DragDropEvent, Emitter, Manager, RunEvent, WindowEvent};

type Database = Mutex<Store>;
/// Opens the library on first use, so that a failure reaches the page, which offers a retry.
fn database(app: &AppHandle) -> Result<&Database, Failure> {
    if app.try_state::<Database>().is_none() {
        const NAME: &str = "skyrim-se.sqlite3";
        let mut dir = app.path().app_data_dir().map_err(std::io::Error::other)?;
        // Windows can copy that folder between PCs that share an account, which is no place for
        // many gigabytes. Libraries that are already there stay, and one that cannot be reached
        // is an error rather than a reason to start an empty one.
        if !dir.join(NAME).try_exists()? {
            let local = app.path().app_local_data_dir();
            dir = local.map_err(std::io::Error::other)?;
        }
        std::fs::create_dir_all(&dir)?;
        app.manage(Mutex::new(Store::open(&dir.join(NAME))?));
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
/// Passes progress on to the page, though not every one of thousands of files. Answers false
/// once `cancel` is set, for as long as the operation can still stop.
fn reporter<'a>(
    cancel: &'a AtomicBool,
    mut send: impl FnMut(Progress) + 'a,
) -> impl FnMut(Progress) -> bool + 'a {
    let mut last = None;
    move |progress| {
        if progress.cancellable && cancel.load(Ordering::Relaxed) {
            return false;
        }
        let kind = (progress.stage, progress.cancellable);
        let now = Instant::now();
        if last.is_none_or(|(sent, at)| sent != kind || now.duration_since(at).as_millis() >= 80) {
            last = Some((kind, now));
            send(progress);
        }
        true
    }
}
/// A dialog that stays in front of the window. The page waits for its answer, so Atrium would
/// look frozen if the dialog ended up behind it.
fn dialog(app: &AppHandle) -> AsyncFileDialog {
    let dialog = AsyncFileDialog::new();
    match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

#[tauri::command]
async fn workspace(app: AppHandle, action: Action) -> Result<Workspace, Failure> {
    let (source, profile) = logs::subject(&action);
    logs::run(app, source, profile, move |app| {
        logs::workspace(app, action, |action| db(app)?.execute(action))
    })
    .await
}

/// Runs a check and keeps its complete result for `preview_files` and `related_mods`. The
/// library stays locked until then, so the one kept is always the latest.
fn inspect(
    app: &AppHandle,
    mut store: MutexGuard<'_, Store>,
    request: Inspect,
    folder: Option<&Path>,
) -> Result<Report<Summary>, Failure> {
    let report = store.inspect(request, folder)?;
    Ok(last_result(app).replace(report))
}
fn last_result(app: &AppHandle) -> MutexGuard<'_, LastResult> {
    let last = app.state::<Mutex<LastResult>>().inner();
    last.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
async fn inspect_profile(app: AppHandle, request: Inspect) -> Result<Report<Summary>, Failure> {
    let profile = Some(request.target.id.clone());
    logs::run(app, Source::Profiles, profile, move |app| {
        // The page starts these checks by itself, so they wait for a comparison to finish.
        let store = database(&app)?.lock();
        let store = store.unwrap_or_else(PoisonError::into_inner);
        inspect(&app, store, request, None)
    })
    .await
}

/// Reads the kept result. This does not need the library, so it also works during a comparison.
async fn read<T: Send + 'static>(
    app: AppHandle,
    id: u64,
    part: impl FnOnce(&Analysis) -> T + Send + 'static,
) -> Result<T, Failure> {
    logs::run(app, Source::Profiles, None, move |app| {
        let analysis = last_result(app).get(id)?;
        Ok(part(&analysis))
    })
    .await
}

#[tauri::command]
async fn preview_files(app: AppHandle, id: u64, query: FileQuery) -> Result<FilePage, Failure> {
    read(app, id, move |analysis| analysis.page(&query)).await
}

#[tauri::command]
async fn related_mods(
    app: AppHandle,
    id: u64,
    variant_id: String,
) -> Result<HashMap<String, Relation>, Failure> {
    read(app, id, move |analysis| analysis.related(&variant_id)).await
}

/// The load order of a saved profile. `id` is the kept result of its last check. Saves `order`
/// first if there is one, which has to be complete.
#[tauri::command]
async fn plugins(
    app: AppHandle,
    id: u64,
    target: atrium_storage::Target,
    order: Option<Vec<Line>>,
) -> Result<Vec<Plugin>, Failure> {
    let profile = Some(target.id.clone());
    logs::run(app, Source::Profiles, profile, move |app| {
        let analysis = last_result(app).get(id)?;
        let save = order.is_some();
        let list = db(app)?.plugins(&target, &analysis, order)?;
        if save {
            logs::ordered(app, &target.id);
        }
        Ok(list)
    })
    .await
}

#[tauri::command]
async fn compare_folder(
    app: AppHandle,
    target: atrium_storage::Target,
) -> Result<Option<Report<Summary>>, Failure> {
    let Some(chosen) = dialog(&app)
        .set_title("Compare a test Data folder (read only)")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    let folder = chosen.path().to_owned();
    let profile = Some(target.id.clone());
    logs::run(app, Source::Profiles, profile, move |app| {
        let request = Inspect {
            target,
            draft: None,
        };
        inspect(&app, db(&app)?, request, Some(&folder)).map(Some)
    })
    .await
}

#[tauri::command]
async fn choose_deployment_folder(app: AppHandle) -> Result<Option<DeploymentState>, Failure> {
    let Some(chosen) = dialog(&app)
        .set_title("Select a disposable deployment folder. Do not select Skyrim.")
        .pick_folder()
        .await
    else {
        return Ok(None);
    };
    logs::run(app, Source::Deploy, None, move |app| {
        db(app)?.choose_target(chosen.path()).map(Some)
    })
    .await
}

#[tauri::command]
async fn preview_deployment(
    app: AppHandle,
    target: Option<atrium_storage::Target>,
) -> Result<DeploymentPlan, Failure> {
    let profile = target.as_ref().map(|target| target.id.clone());
    logs::run(app, Source::Deploy, profile.clone(), move |app| {
        logs::planning(app, profile.as_deref());
        let plan = db(app)?.preview_deployment(target, deployment_progress(app))?;
        logs::planned(app, &plan);
        Ok(plan)
    })
    .await
}

/// Set by the page. Only one deployment task runs at a time, and each one clears it first.
// shortcut: read between files, pass it on to the hashing and copying if single files take too long
static CANCEL_DEPLOYMENT: AtomicBool = AtomicBool::new(false);

#[tauri::command]
fn cancel_deployment() {
    CANCEL_DEPLOYMENT.store(true, Ordering::Relaxed)
}
/// Call this with the library held, so that it cannot revive a task that is being cancelled.
fn deployment_progress(app: &AppHandle) -> impl FnMut(Progress) -> bool + '_ {
    CANCEL_DEPLOYMENT.store(false, Ordering::Relaxed);
    reporter(&CANCEL_DEPLOYMENT, |progress| {
        let _ = app.emit("deployment-progress", progress);
    })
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
        /// Without one, this settles every path that offers the action.
        path: Option<String>,
        action: Resolution,
    },
    Recover {
        id: String,
    },
    Forget,
}

/// Quitting waits for this, so that closing the window does not leave a deployment half done.
static DEPLOYING: Mutex<()> = Mutex::new(());

#[tauri::command]
async fn deployment(app: AppHandle, request: DeploymentAction) -> Result<DeploymentState, Failure> {
    logs::run(app, Source::Deploy, logs::plan(&request), move |app| {
        let mut store = db(app)?;
        let _deploying = DEPLOYING.lock();
        logs::deploying(app, &request);
        let state = match &request {
            DeploymentAction::Status => store.deployment_state(),
            DeploymentAction::Apply { id } => store.apply_deployment(id, deployment_progress(app)),
            DeploymentAction::Resolve { id, path, action } => {
                store.resolve_deployment(id, path.as_deref(), *action, deployment_progress(app))
            }
            DeploymentAction::Recover { id } => {
                store.recover_deployment(id, deployment_progress(app))
            }
            DeploymentAction::Forget => store.forget_target(),
        }?;
        logs::deployment(app, &request, &state);
        Ok(state)
    })
    .await
}

// The WebView can only import the paths chosen in the native dialog, delivered by a real file
// drop or downloaded by `nexus`. Do not accept arbitrary paths over IPC.
#[derive(Default)]
struct Offers {
    next: u64,
    entries: VecDeque<Entry>,
}
#[derive(Clone)]
struct Entry {
    token: u64,
    path: PathBuf,
    cancel: Arc<AtomicBool>,
    /// Set once the page has opened it.
    // shortcut: a skipped ZIP keeps it until Atrium closes, drop it on skip if large ones add up.
    installer: Option<Arc<Installer>>,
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
        queue.entries.push_back(Entry {
            token,
            path: path.clone(),
            cancel: Arc::default(),
            installer: None,
        });
    }
    Ok(result)
}
fn offered(app: &AppHandle, token: u64) -> Result<Entry, Failure> {
    let queue = app.state::<Queue>().inner().lock().unwrap();
    let entry = queue.entries.iter().find(|entry| entry.token == token);
    entry.cloned().ok_or_else(expired)
}
fn expired() -> Failure {
    Failure::new("EXPIRED", "Choose the archive again.")
}
#[tauri::command]
async fn choose_zips(app: AppHandle) -> Result<Vec<Offer>, Failure> {
    let chosen = dialog(&app)
        .set_title("Import ZIP archives")
        .add_filter("ZIP archives", &["zip"])
        .pick_files()
        .await
        .unwrap_or_default();
    let paths = chosen
        .iter()
        .map(|f| f.path().to_owned())
        .collect::<Vec<_>>();
    logs::check(&app, Source::Library, None, offer(&app, &paths))
}

#[tauri::command]
fn cancel_import(queue: tauri::State<'_, Queue>, token: u64) {
    let queue = queue.lock().unwrap();
    if let Some(entry) = queue.entries.iter().find(|entry| entry.token == token) {
        entry.cancel.store(true, Ordering::Relaxed)
    }
}
fn worker_error(_: impl std::fmt::Display) -> Failure {
    Failure::new(
        "WORKER",
        "The operation stopped unexpectedly. Reload the library and try again.",
    )
}
/// Opens the installer of a ZIP and returns its pages, or nothing if it has none. The installer
/// can ask what the saved profile `target` contains.
#[tauri::command]
async fn open_installer(
    app: AppHandle,
    token: u64,
    target: Option<atrium_storage::Target>,
) -> Result<Option<Wizard>, Failure> {
    let profile = target.as_ref().map(|target| target.id.clone());
    logs::run(app, Source::Library, profile, move |app| {
        let path = offered(app, token)?.path;
        let Some(installer) = db(app)?.installer(&path, target.as_ref())? else {
            return Ok(None);
        };
        let wizard = installer.wizard(&[])?;
        let mut queue = app.state::<Queue>().inner().lock().unwrap();
        let mut entries = queue.entries.iter_mut();
        let entry = entries.find(|entry| entry.token == token);
        entry.ok_or_else(expired)?.installer = Some(Arc::new(installer));
        Ok(Some(wizard))
    })
    .await
}

/// The pages of an open installer after these choices.
#[tauri::command]
async fn installer_pages(
    app: AppHandle,
    token: u64,
    choices: Vec<Choice>,
) -> Result<Wizard, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        let installer = offered(app, token)?.installer.ok_or_else(expired)?;
        installer.wizard(&choices)
    })
    .await
}

/// The bytes of an image, by the key that the pages have for it.
#[tauri::command]
async fn installer_image(app: AppHandle, token: u64, image: String) -> Result<Response, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        let path = offered(app, token)?.path;
        fomod::image(&path, &image).map(Response::new)
    })
    .await
}

/// Imports everything in a ZIP or, with choices, what its open installer copies for them.
#[tauri::command]
async fn import_zip(
    app: AppHandle,
    token: u64,
    details: Metadata,
    choices: Option<Vec<Choice>>,
    nexus: Option<NexusFile>,
) -> Result<ImportResult, Failure> {
    let Entry {
        path,
        cancel,
        installer,
        ..
    } = logs::check(&app, Source::Library, None, offered(&app, token))?;
    let title = format!("{} {}", details.name.trim(), details.version.trim());
    let (handle, zip) = (app.clone(), path.clone());
    logs::importing(&handle, &zip);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let progress = reporter(&cancel, |progress| {
            let _ = app.emit("import-progress", Update { token, progress });
        });
        let mut store = db(&app)?;
        let result = match choices {
            None => store.import_zip(&path, details, progress),
            Some(choices) => {
                let installer = installer.ok_or_else(expired)?;
                store.import_chosen(&path, details, &installer, &choices, progress)
            }
        };
        if let (Ok(done), Some(file)) = (&result, nexus) {
            // The import is done. Without this, the file name still says which mod it is.
            if let Err(failure) = store.set_nexus_file(&done.variant_id, file) {
                eprintln!("Atrium library: {}", failure.code);
            }
        }
        drop(store);
        if result.is_ok() || cancel.load(Ordering::Relaxed) {
            let mut queue = app.state::<Queue>().inner().lock().unwrap();
            queue.entries.retain(|entry| entry.token != token);
        }
        result
    })
    .await
    .unwrap_or_else(|error| Err(worker_error(error)));
    logs::import(&handle, &zip, &title, &result);
    if result.is_ok() {
        nexus::imported(&handle, &zip);
    }
    result
}
#[tauri::command]
async fn library_files(app: AppHandle, id: String) -> Result<Vec<LibraryFile>, Failure> {
    logs::run(app, Source::Library, None, move |app| {
        db(app)?.list_files(&id)
    })
    .await
}
#[tauri::command]
async fn remove_version(app: AppHandle, id: String) -> Result<(), Failure> {
    logs::run(app, Source::Library, None, move |app| {
        db(app)?.remove_version(&id)
    })
    .await
}
#[tauri::command]
fn open_bookmark(app: AppHandle, id: String) -> Result<(), Failure> {
    // Resolve only a stored, validated HTTP(S) URL. Never use a shell string.
    let url = db(&app).and_then(|store| store.bookmark_url(&id));
    let opened = url.and_then(|url| {
        browse(&url)
            .map_err(|_| Failure::new("OPEN", "Could not open the browser. Copy the link instead."))
    });
    logs::check(&app, Source::Library, None, opened)
}

#[cfg(not(windows))]
fn browse(url: &str) -> std::io::Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(opener).arg(url).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
#[cfg(windows)]
fn browse(url: &str) -> std::io::Result<()> {
    shell_open(url, None)
}
/// Has Windows open an address, or start a program in a folder. Explorer splits an address at its
/// equals signs and then opens Documents. A process that Atrium creates itself cannot ask for
/// administrator rights, which some tools need.
#[cfg(windows)]
fn shell_open(target: &str, folder: Option<&std::path::Path>) -> std::io::Result<()> {
    use std::{ffi::c_void, ptr::null};
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            window: *const c_void,
            verb: *const u16,
            file: *const u16,
            parameters: *const u16,
            folder: *const u16,
            show: i32,
        ) -> *mut c_void;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let target = wide(target);
    let folder = folder.map(|path| wide(&path.to_string_lossy()));
    // SAFETY: both texts end in NUL and outlive the call. Everything else is optional.
    let code = unsafe {
        ShellExecuteW(
            null(),
            null(),
            target.as_ptr(),
            null(),
            folder.as_ref().map_or(null(), |text| text.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    if code as usize > 32 {
        Ok(())
    } else {
        Err(std::io::ErrorKind::Other.into())
    }
}
fn main() {
    let app = tauri::Builder::default()
        .manage(Queue::default())
        .manage(nexus::Nexus::default())
        .manage(Mutex::new(LastResult::default()))
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let app = window.app_handle();
                let offers = logs::check(app, Source::Library, None, offer(app, paths));
                let _ = window.emit("zip-drop", offers);
            }
        })
        .invoke_handler(tauri::generate_handler![
            workspace,
            launcher::launcher,
            logs::logs,
            inspect_profile,
            preview_files,
            related_mods,
            plugins,
            compare_folder,
            choose_deployment_folder,
            preview_deployment,
            deployment,
            cancel_deployment,
            choose_zips,
            open_installer,
            installer_pages,
            installer_image,
            import_zip,
            cancel_import,
            library_files,
            remove_version,
            open_bookmark,
            nexus::nexus_account,
            nexus::nexus_sign_in,
            nexus::nexus_sign_out,
            nexus::nexus_mods,
            nexus::nexus_facets,
            nexus::nexus_details,
            nexus::nexus_open,
            nexus::nexus_get,
            nexus::nexus_cancel
        ])
        .build(tauri::generate_context!())
        .expect("Unable to start Atrium");
    logs::start(app.handle());
    app.run(|_, event| {
        if let RunEvent::Exit = event {
            drop(DEPLOYING.lock());
        }
    });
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

    #[test]
    fn the_page_hears_of_every_stage_and_cancels_only_while_that_works() {
        let cancel = AtomicBool::new(false);
        let mut sent = Vec::new();
        let mut report = reporter(&cancel, |p| sent.push((p.stage, p.done, p.cancellable)));
        let mut at = |stage, done, cancellable| {
            report(Progress {
                stage,
                done,
                total: 1000,
                cancellable,
            })
        };
        for done in 0..1000 {
            assert!(at("Copying files", done, true));
        }
        assert!(at("Saving", 0, true));
        assert!(at("Saving", 1, false));
        cancel.store(true, Ordering::Relaxed);
        assert!(at("Moving files", 0, false));
        assert!(!at("Copying files", 0, true));
        drop(report);
        assert!(sent.len() < 100, "{}", sent.len());
        assert_eq!(sent[0], ("Copying files", 0, true));
        assert_eq!(
            sent[sent.len() - 3..],
            [
                ("Saving", 0, true),
                ("Saving", 1, false),
                ("Moving files", 0, false)
            ]
        );
    }
}
