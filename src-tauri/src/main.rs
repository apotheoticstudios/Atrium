#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bar;
mod collections;
mod downloads;
mod imports;
mod launcher;
mod logs;
mod nexus;
mod progress;
mod requests;
mod runs;
mod sites;
mod solved;
#[cfg(windows)]
mod webview2;

use atrium_loot::Loot;
use atrium_storage::{
    events::Events,
    log::Source,
    logs::{self as technical, Level},
    plugins::{Line, Plugin},
    preview::{Analysis, FilePage, FileQuery, Relation, Summary},
    runs::Places,
    saves::Save,
    Action, DeploymentPlan, DeploymentState, Failure, Inspect, LastResult, LibraryFile, Progress,
    Report, Resolution, Store, Target, Workspace,
};
use imports::dropped;
use rfd::AsyncFileDialog;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError, TryLockError,
    },
    thread::{self, ThreadId},
    time::{Duration, Instant},
};
use tauri::{
    ipc::Invoke, App, AppHandle, DragDropEvent, Emitter, LogicalSize, Manager, PhysicalSize,
    RunEvent, WindowEvent,
};

type Database = Mutex<Store>;
const CATALOGUE: &str = "skyrim-se.sqlite3";
/// Where the library, its catalogue and the logs are.
fn data_folder(app: &AppHandle) -> Result<PathBuf, Failure> {
    let mut dir = app.path().app_data_dir().map_err(std::io::Error::other)?;
    // Windows can copy that folder between PCs that share an account, which is no place for
    // many gigabytes. Libraries that are already there stay, and one that cannot be reached
    // is an error rather than a reason to start an empty one.
    if !dir.join(CATALOGUE).try_exists()? {
        let local = app.path().app_local_data_dir();
        dir = local.map_err(std::io::Error::other)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}
fn catalogue(app: &AppHandle) -> Result<PathBuf, Failure> {
    Ok(data_folder(app)?.join(CATALOGUE))
}
/// The folders of the user where Skyrim keeps its settings, and what tools have to know.
fn places(app: &AppHandle) -> Places {
    let paths = app.path();
    let of = |name: &str| std::env::var_os(name).map(PathBuf::from);
    // The user can have moved the first ones out of their own folder.
    let refused = [
        (paths.document_dir().ok(), "Documents"),
        (paths.desktop_dir().ok(), "Desktop"),
        (paths.download_dir().ok(), "Downloads"),
        (of("OneDrive"), "OneDrive"),
        (of("OneDriveCommercial"), "OneDrive"),
        (paths.home_dir().ok(), "your user folder"),
        (of("ProgramFiles(x86)"), "Program Files (x86)"),
        (of("ProgramFiles"), "Program Files"),
        (of("SystemRoot"), "the folder of Windows"),
    ];
    let refused = refused
        .into_iter()
        .filter_map(|(path, name)| Some((path?, name)));
    let arm = std::env::var("PROCESSOR_IDENTIFIER").is_ok_and(|name| name.contains("ARM"));
    let lacks = of("SystemRoot").zip(of("ProgramFiles"));
    let lacks =
        lacks.map(|(windows, files)| atrium_storage::launcher::runtimes(&windows, &files, arm));
    Places {
        documents: paths.document_dir().ok(),
        local: paths.local_data_dir().ok(),
        steam: atrium_storage::launcher::steam_roots(),
        programs: None,
        refused: refused.collect(),
        lacks: lacks.unwrap_or_default(),
    }
}

/// What further connections to the open library need.
struct Shared {
    catalogue: PathBuf,
    events: Events,
}
/// Opens the library on first use, so that a failure reaches the page, which offers a retry.
fn database(app: &AppHandle) -> Result<&Database, Failure> {
    static OPENING: Mutex<()> = Mutex::new(());
    let opening = OPENING.lock();
    if app.try_state::<Database>().is_none() {
        let catalogue = catalogue(app)?;
        let store = Store::open(&catalogue)?;
        let events = store.events();
        app.manage(Shared { catalogue, events });
        app.manage(Mutex::new(store));
        runs::look_after(app.clone());
        solved::look_after(app.clone());
    }
    drop(opening);
    Ok(app.state::<Database>().inner())
}
fn shared(app: &AppHandle) -> Result<&Shared, Failure> {
    database(app)?;
    Ok(app.state::<Shared>().inner())
}
/// A connection of its own for something that takes long or must not wait. The library's own
/// lock and the database still keep changes apart.
fn beside(app: &AppHandle) -> Result<Store, Failure> {
    let shared = shared(app)?;
    Store::beside(&shared.catalogue, &shared.events)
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
/// Waits for the library, unlike `db`. Only for a moment's work that must not get lost.
fn library(app: &AppHandle) -> Result<MutexGuard<'_, Store>, Failure> {
    let store = database(app)?.lock();
    Ok(store.unwrap_or_else(PoisonError::into_inner))
}
/// Does what the page asked for on a worker thread. What fails or takes long goes into the log.
async fn work<T: Send + 'static>(
    what: impl std::fmt::Display + Send + 'static,
    task: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    const LONG: Duration = Duration::from_secs(2);
    let run = move || {
        let start = Instant::now();
        let result = task();
        let took = start.elapsed();
        match &result {
            Err(failure) => {
                let level = match failure.code {
                    "CANCELLED" | "BUSY" => Level::Info,
                    _ => Level::Warning,
                };
                let text = format!("{what}: {} {} ({took:.1?})", failure.code, failure.message);
                technical::write(level, technical::Source::Atrium, text);
            }
            Ok(_) if took > LONG => {
                technical::write(
                    Level::Info,
                    technical::Source::Atrium,
                    format!("{what} took {took:.1?}"),
                );
            }
            Ok(_) => (),
        }
        result
    };
    // A panic was logged by the hook in `main`.
    tauri::async_runtime::spawn_blocking(run)
        .await
        .map_err(|_| {
            Failure::new(
                "WORKER",
                "The operation stopped unexpectedly. Reload the library and try again.",
            )
        })?
}
/// What Atrium does now and how far it is, for whoever waits for that. Of several, it is the one
/// that said something last.
static NOW: Mutex<Option<(ThreadId, Progress)>> = Mutex::new(None);
fn now() -> MutexGuard<'static, Option<(ThreadId, Progress)>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}
/// The one of a thread, until it is dropped.
struct Doing(ThreadId);
impl Doing {
    fn says(&self, progress: &Progress) {
        // One that waits itself is in nobody's way.
        if progress.stage != "Waiting for the library" {
            *now() = Some((self.0, progress.clone()));
        }
    }
}
impl Drop for Doing {
    fn drop(&mut self) {
        now().take_if(|(id, _)| *id == self.0);
    }
}

/// Passes progress on to the page, though not every one of thousands of files. Answers false
/// once `cancel` is set, for as long as the operation can still stop.
fn reporter<'a>(
    cancel: &'a AtomicBool,
    mut send: impl FnMut(Progress) + 'a,
) -> impl FnMut(Progress) -> bool + 'a {
    let (mut last, doing) = (None, Doing(thread::current().id()));
    move |progress| {
        if progress.cancellable && cancel.load(Ordering::Relaxed) {
            return false;
        }
        let kind = (progress.stage, progress.cancellable);
        let now = Instant::now();
        if last.is_none_or(|(sent, at)| sent != kind || now.duration_since(at).as_millis() >= 80) {
            last = Some((kind, now));
            doing.says(&progress);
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
    logs::named(app, "Changing the catalogue", source, profile, move |app| {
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
    logs::named(
        app,
        "Checking a profile",
        Source::Profiles,
        profile,
        move |app| {
            // The page starts these checks by itself, so they wait for a comparison to finish.
            inspect(app, library(app)?, request, None)
        },
    )
    .await
}

/// Checks the archives of a saved profile, whose last check has this `id`. `preview_files` and
/// `related_mods` answer about them if `archives` is true.
#[tauri::command]
async fn inspect_archives(app: AppHandle, id: u64, target: Target) -> Result<Summary, Failure> {
    let profile = Some(target.id.clone());
    logs::named(
        app,
        "Checking the archives of a profile",
        Source::Profiles,
        profile,
        move |app| {
            let analysis = last_result(app).get(id, false)?;
            let archives = db(app)?.archive_files(&target, &analysis)?;
            last_result(app).add_archives(id, archives)
        },
    )
    .await
}

/// Reads a kept result. This does not need the library, so it also works during a comparison.
async fn read<T: Send + 'static>(
    app: AppHandle,
    id: u64,
    archives: Option<bool>,
    part: impl FnOnce(&Analysis) -> T + Send + 'static,
) -> Result<T, Failure> {
    logs::named(
        app,
        "Reading a result",
        Source::Profiles,
        None,
        move |app| {
            let analysis = last_result(app).get(id, archives.unwrap_or(false))?;
            Ok(part(&analysis))
        },
    )
    .await
}

#[tauri::command]
async fn preview_files(
    app: AppHandle,
    id: u64,
    query: FileQuery,
    archives: Option<bool>,
) -> Result<FilePage, Failure> {
    read(app, id, archives, move |analysis| analysis.page(&query)).await
}

#[tauri::command]
async fn related_mods(
    app: AppHandle,
    id: u64,
    variant_id: String,
    archives: Option<bool>,
) -> Result<HashMap<String, Relation>, Failure> {
    read(app, id, archives, move |analysis| {
        analysis.related(&variant_id)
    })
    .await
}

/// The load order of a saved profile. `id` is the kept result of its last check. Saves `order`
/// first if there is one, which has to be complete.
#[tauri::command]
async fn plugins(
    app: AppHandle,
    id: u64,
    target: Target,
    order: Option<Vec<Line>>,
) -> Result<Vec<Plugin>, Failure> {
    let profile = Some(target.id.clone());
    logs::named(
        app,
        "Working out the load order",
        Source::Profiles,
        profile,
        move |app| {
            let analysis = last_result(app).get(id, false)?;
            let save = order.is_some();
            let list = db(app)?.plugins(&target, &analysis, order)?;
            if save {
                logs::ordered(app, &target.id);
            }
            Ok(list)
        },
    )
    .await
}

/// The saves of a profile, whose last check has this `id`, and what each one misses.
#[tauri::command]
async fn saves(app: AppHandle, id: u64, target: Target) -> Result<Vec<Save>, Failure> {
    let profile = Some(target.id.clone());
    logs::named(
        app,
        "Reading the saves",
        Source::Profiles,
        profile,
        move |app| {
            let analysis = last_result(app).get(id, false)?;
            db(app)?.saves(&target, &analysis)
        },
    )
    .await
}

/// Has LOOT look at a saved profile, whose last check has this `id`, after it saved `change` to
/// the user's rules. The order that it suggests counts once `plugins` saves it.
#[tauri::command]
async fn loot(
    app: AppHandle,
    id: u64,
    target: Target,
    change: Option<atrium_loot::Change>,
) -> Result<atrium_loot::Report, Failure> {
    let profile = Some(target.id.clone());
    logs::named(app, "Asking LOOT", Source::Profiles, profile, move |app| {
        let analysis = last_result(app).get(id, false)?;
        // Only the first part needs the library.
        let loot = Loot::open(&*db(app)?, &target, &analysis, change)?;
        loot.report()
    })
    .await
}

/// Gets the newest list of what LOOT knows about plugins. Returns whether it changed.
#[tauri::command]
async fn update_masterlist(app: AppHandle) -> Result<bool, Failure> {
    logs::named(
        app,
        "Updating the list of LOOT",
        Source::Profiles,
        None,
        move |app| {
            // The library stays free while the internet is slow.
            let list =
                atrium_online::fetch(atrium_loot::SOURCE, 16 << 20, Duration::from_secs(60))?;
            let changed = atrium_loot::update(&*db(app)?, &list)?;
            let text = if changed {
                "New list"
            } else {
                "The list is up to date"
            };
            technical::write(Level::Info, technical::Source::Loot, text);
            Ok(changed)
        },
    )
    .await
}

/// The newest lines of the logs of Atrium, Skyrim, SKSE and tools.
#[tauri::command]
async fn read_logs(app: AppHandle, query: technical::Query) -> Result<technical::Answer, Failure> {
    work("Reading the logs", move || {
        let documents = app.path().document_dir().ok();
        Ok(technical::read(
            &data_folder(&app)?,
            documents.as_deref(),
            &query,
        ))
    })
    .await
}

#[tauri::command]
async fn compare_folder(
    app: AppHandle,
    target: Target,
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
    logs::named(
        app,
        "Comparing a folder",
        Source::Profiles,
        profile,
        move |app| {
            let request = Inspect {
                target,
                draft: None,
            };
            inspect(app, db(app)?, request, Some(&folder)).map(Some)
        },
    )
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
    logs::named(
        app,
        "Choosing a deployment folder",
        Source::Deploy,
        None,
        move |app| db(app)?.choose_target(chosen.path()).map(Some),
    )
    .await
}

#[tauri::command]
async fn preview_deployment(
    app: AppHandle,
    target: Option<Target>,
) -> Result<DeploymentPlan, Failure> {
    let profile = target.as_ref().map(|target| target.id.clone());
    logs::named(
        app,
        "Previewing a deployment",
        Source::Deploy,
        profile.clone(),
        move |app| {
            logs::planning(app, profile.as_deref());
            let mut store = db(app)?;
            let _none = launcher::none_starts()?;
            let plan = store.preview_deployment(target, deployment_progress(app))?;
            logs::planned(app, &plan);
            Ok(plan)
        },
    )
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
    /// Deploys to Skyrim itself. Refused until it was tested on Windows.
    ChooseGame,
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
    let plan = logs::plan(&request);
    logs::named(app, "Deploying", Source::Deploy, plan, move |app| {
        let mut store = db(app)?;
        let changes = !matches!(request, DeploymentAction::Status);
        let _none = changes.then(launcher::none_starts).transpose()?;
        let _deploying = DEPLOYING.lock();
        logs::deploying(app, &request);
        let state = match &request {
            DeploymentAction::Status => store.deployment_state(),
            DeploymentAction::ChooseGame => store.choose_game(),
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

#[tauri::command]
async fn library_files(app: AppHandle, id: String) -> Result<Vec<LibraryFile>, Failure> {
    logs::named(
        app,
        "Listing the files of a mod",
        Source::Library,
        None,
        move |app| db(app)?.list_files(&id),
    )
    .await
}
#[tauri::command]
async fn remove_version(app: AppHandle, id: String) -> Result<(), Failure> {
    logs::named(
        app,
        "Deleting a version",
        Source::Library,
        None,
        move |app| db(app)?.remove_version(&id),
    )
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
    shell_open(url)
}
/// Has Windows open an address. Explorer would split it at its equals signs and then open
/// Documents.
#[cfg(windows)]
fn shell_open(target: &str) -> std::io::Result<()> {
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
    let target: Vec<u16> = target.encode_utf16().chain([0]).collect();
    // SAFETY: the text ends in NUL and outlives the call. Everything else is optional.
    let code = unsafe {
        ShellExecuteW(
            null(),
            null(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if code as usize > 32 {
        Ok(())
    } else {
        Err(std::io::ErrorKind::Other.into())
    }
}
/// The contents of a window that fits into the free part of a screen, or None if it does already.
fn fitting(
    free: PhysicalSize<u32>,
    window: PhysicalSize<u32>,
    contents: PhysicalSize<u32>,
) -> Option<PhysicalSize<u32>> {
    let fit =
        |free, window: u32, contents: u32| contents.saturating_sub(window.saturating_sub(free));
    let size = PhysicalSize::new(
        fit(free.width, window.width, contents.width),
        fit(free.height, window.height, contents.height),
    );
    (size != contents).then_some(size)
}
/// `preventOverflow` in tauri.conf.json keeps the first window off the taskbar, but it does not go
/// below the smallest size there. A small or strongly scaled screen can have less room than that.
fn fit(app: &App) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let Some(screen) = window.current_monitor()? else {
        return Ok(());
    };
    let free = screen.work_area().size;
    let Some(size) = fitting(free, window.outer_size()?, window.inner_size()?) else {
        return Ok(());
    };
    let config = &app.config().app.windows[0];
    let least = LogicalSize::new(
        config.min_width.unwrap_or_default(),
        config.min_height.unwrap_or_default(),
    )
    .to_physical::<u32>(screen.scale_factor());
    window.set_min_size(Some(PhysicalSize::new(
        least.width.min(size.width),
        least.height.min(size.height),
    )))?;
    window.set_size(size)?;
    window.center()
}
fn main() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        technical::error(format!("Atrium has a bug: {panic}"));
        report(panic);
    }));
    let commands: Box<dyn Fn(Invoke) -> bool + Send + Sync> = Box::new(tauri::generate_handler![
        workspace,
        launcher::launcher,
        logs::logs,
        requests::request,
        requests::cancel_request,
        requests::rescue_backups,
        requests::rescue,
        requests::find_library,
        runs::release_run,
        downloads::nexus_downloads,
        downloads::nexus_speed,
        inspect_profile,
        inspect_archives,
        preview_files,
        related_mods,
        plugins,
        saves,
        loot,
        update_masterlist,
        read_logs,
        compare_folder,
        choose_deployment_folder,
        preview_deployment,
        deployment,
        cancel_deployment,
        collections::collection_run,
        collections::finish_collection,
        collections::open_collection_page,
        collections::add_collection,
        collections::install_collected,
        collections::export_collection,
        imports::choose_zips,
        imports::reinstall,
        imports::inspect_package,
        imports::open_installer,
        imports::installer_pages,
        imports::installer_image,
        imports::close_installer,
        imports::prepare_import,
        imports::import_zip,
        imports::cancel_import,
        library_files,
        remove_version,
        open_bookmark,
        nexus::nexus_account,
        nexus::nexus_sign_in,
        nexus::nexus_sign_out,
        nexus::nexus_mods,
        nexus::nexus_facets,
        nexus::nexus_details,
        nexus::collections::nexus_sets,
        nexus::collections::nexus_set_facets,
        nexus::collections::nexus_set,
        nexus::nexus_learn,
        nexus::nexus_open,
        sites::site,
        solved::inbox_action
    ]);
    let mut context = tauri::generate_context!();
    // On Windows, F5 would load the page again, also in the middle of a build. The command line of
    // Tauri does not know this in tauri.conf.json yet.
    for window in &mut context.config_mut().app.windows {
        window.browser_accelerator_keys = false;
    }
    let app = tauri::Builder::default()
        // This one has to come first, so that a second start ends before it does anything else.
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            downloads::second_start(app, &arguments)
        }))
        .setup(|app| {
            if let Ok(folder) = data_folder(app.handle()) {
                technical::start(&folder);
            }
            if let Err(error) = fit(app) {
                technical::error(format!("Size of the window: {error}"));
            }
            downloads::open_from(app.handle(), &std::env::args().collect::<Vec<_>>());
            Ok(())
        })
        .manage(imports::Queue::default())
        .manage(nexus::Nexus::default())
        .manage(Mutex::new(LastResult::default()))
        .on_window_event(|window, event| match event {
            WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. })
                if sites::may_ask(window.label()) =>
            {
                let app = window.app_handle();
                for offers in dropped(app, paths) {
                    let offers = logs::check(app, Source::Library, None, offers);
                    let _ = window.emit("zip-drop", offers);
                }
            }
            WindowEvent::Focused(true) if sites::may_ask(window.label()) => {
                runs::LOOK_AGAIN.store(true, std::sync::atomic::Ordering::Relaxed)
            }
            WindowEvent::CloseRequested { .. } => sites::closing(window),
            WindowEvent::Destroyed => sites::closed(window),
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                bar::moved(window.app_handle(), window.label());
                progress::moved(window.app_handle(), window.label())
            }
            _ => (),
        })
        .invoke_handler(move |invoke| {
            // Tauri refuses a website already. This also holds for a page that is not one.
            if !sites::may_ask(invoke.message.webview_ref().label()) {
                invoke.resolver.reject("Not allowed.");
                return true;
            }
            commands(invoke)
        })
        .build(context)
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
    fn a_window_only_shrinks_by_what_sticks_out() {
        let size = PhysicalSize::new;
        // A frame of 16 by 39 pixels, and a taskbar of 48.
        let (contents, window) = (size(1280, 820), size(1296, 859));
        assert_eq!(fitting(size(1920, 1032), window, contents), None);
        assert_eq!(fitting(window, window, contents), None);
        assert_eq!(
            fitting(size(1366, 720), window, contents),
            Some(size(1280, 681))
        );
        assert_eq!(
            fitting(size(1024, 720), window, contents),
            Some(size(1008, 681))
        );
        // 880 by 620 at 175 % on a screen with 1080 lines.
        let fitted = fitting(size(1920, 996), size(1568, 1153), size(1540, 1085));
        assert_eq!(fitted, Some(size(1540, 928)));
        assert_eq!(fitting(size(10, 10), window, contents), Some(size(0, 0)));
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
