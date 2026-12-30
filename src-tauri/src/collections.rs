//! The parts of collections that need downloads, threads, a file from the import queue, a dialog
//! or LOOT. `request` answers everything else.
//!
//! `Runs` in the library decides what an installation does next. One thread here asks it whenever
//! something changed, and passes the work on.
use super::{beside, browse, dialog, downloads, imports, imports::offered, work};
use atrium_storage::{
    collections::{Added, Export, Job, Note, Origin, RunAction, RunState, Runs, Wanted},
    several, Failure, ImportResult, Inspect, Store, Target, Workspace,
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::Duration,
};
use tauri::{AppHandle, Emitter};

/// Many downloads can change at once, and one look is enough for all of them.
const PACE: Duration = Duration::from_millis(200);
/// How long it waits after it could not read the library or the downloads.
const RETRY: Duration = Duration::from_secs(3);

/// The hook in `main` has logged why.
const BROKEN: Failure = Failure::new(
    "WORKER",
    "Installing this mod stopped unexpectedly. Try it again.",
);

static RUNS: Mutex<Runs> = Mutex::new(Runs::new());
/// What ends the work on the mods of a plan, by its number.
static STOPS: Mutex<BTreeMap<i64, Arc<AtomicBool>>> = Mutex::new(BTreeMap::new());
/// Whether the thread that looks after the installations has to look once more, or nothing if
/// there is none.
static DRIVER: Mutex<Option<bool>> = Mutex::new(None);

/// None of these is held while something else is locked or while a download changes.
fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn downloads_changed(app: &AppHandle) {
    if !lock(&RUNS).is_idle() {
        wake(app);
    }
}
/// Whether an installation waits for this file.
pub fn awaits(app: &AppHandle, store: &Store, mod_id: u32, file_id: u32) -> Result<bool, Failure> {
    let awaits = lock(&RUNS).awaits(store, mod_id, file_id)?;
    if awaits {
        wake(app);
    }
    Ok(awaits)
}
/// The archive of a collection arrived, and this is whether the library has it now.
pub fn added(app: &AppHandle, slug: &str, revision: u32, result: Result<(), Failure>) {
    lock(&RUNS).added(slug, revision, result);
    wake(app);
}

fn wake(app: &AppHandle) {
    let mut driver = lock(&DRIVER);
    if let Some(again) = &mut *driver {
        *again = true;
        return;
    }
    *driver = Some(false);
    let app = app.clone();
    thread::spawn(move || loop {
        // Nothing else would go on with an installation that has no download on its way.
        let again = !look(&app) && !lock(&RUNS).is_idle();
        thread::sleep(if again { RETRY } else { PACE });
        let mut driver = lock(&DRIVER);
        if !again && *driver != Some(true) {
            *driver = None;
            break;
        }
        *driver = Some(false);
    });
}
/// Passes on what there is to do now, and tells the page how far everything is. Says whether it
/// could find that out.
fn look(app: &AppHandle) -> bool {
    let found = beside(app).and_then(|store| Ok((store, downloads::loads(app)?)));
    let read = found.is_ok();
    let jobs = match found {
        Ok((store, (loads, premium))) => lock(&RUNS).next(&store, &loads, premium),
        Err(failure) => {
            atrium_storage::logs::error(format!("Collections: {}", failure.message));
            Vec::new()
        }
    };
    for job in jobs {
        match job {
            Job::Install {
                id,
                collection,
                position,
                file,
            } => {
                let stop = lock(&STOPS).entry(id).or_default().clone();
                let (app, turn) = (app.clone(), imports::turn(app));
                thread::spawn(move || {
                    let work = || install(&app, &collection, position, file.as_ref(), turn, &stop);
                    // Or the installation would wait for this mod for ever.
                    let done = catch_unwind(AssertUnwindSafe(work)).unwrap_or(Err(BROKEN));
                    lock(&RUNS).done(id, Some(position), done);
                    wake(&app);
                });
            }
            Job::Fetch { id, position, file } => {
                if let Err(failure) = downloads::fetch(app, &file) {
                    lock(&RUNS).done(id, position, Err(failure));
                    wake(app);
                }
            }
            // If this fails, the download is over anyway or still in the list of downloads.
            Job::Hold { file } => drop(downloads::hold(app, &file)),
            Job::Drop { file } => drop(downloads::forget(app, &file)),
        }
    }
    tell(app);
    read
}
fn tell(app: &AppHandle) {
    let state = lock(&RUNS).state();
    let _ = app.emit("collection-runs", &state);
}

/// Installs a mod from its download, or without one from what the library has.
fn install(
    app: &AppHandle,
    collection: &str,
    position: usize,
    file: Option<&Wanted>,
    turn: u64,
    stop: &AtomicBool,
) -> Result<(), Failure> {
    let go_on = || !stop.load(Ordering::Relaxed);
    let mut store = beside(app)?;
    let Some(file) = file else {
        store.install_collected(collection, position, None, |_| go_on())?;
        return Ok(());
    };
    let path = downloads::ready(app, file)?.path;
    let sums = downloads::sums(app, &path);
    let staging = store.staging()?;
    // Several can do this at once. Only the rest waits for the library.
    let package = several(turn, go_on, || {
        imports::ahead(&staging, &path, sums.as_ref(), |_| go_on())
    })?;
    let archive = Some((package, sums.as_ref()));
    store.install_collected(collection, position, archive, |_| go_on())?;
    downloads::imported(app, &path);
    Ok(())
}

/// Starts, pauses or changes an installation. Answers how far all of them are.
#[tauri::command]
pub async fn collection_run(app: AppHandle, action: RunAction) -> Result<Vec<RunState>, Failure> {
    work("Installing a collection", move || {
        let ends = match &action {
            RunAction::Pause { id } | RunAction::Cancel { id } => Some(*id),
            _ => None,
        };
        if !matches!(action, RunAction::Status) {
            let mut store = beside(&app)?;
            lock(&RUNS).act(&mut store, action)?;
            if let Some(stop) = ends.and_then(|id| lock(&STOPS).remove(&id)) {
                stop.store(true, Ordering::Relaxed);
            }
            wake(&app);
        }
        Ok(lock(&RUNS).state())
    })
    .await
}

/// Puts what is installed into the profiles of a plan, once an installation has settled.
#[tauri::command]
pub async fn finish_collection(app: AppHandle, id: i64) -> Result<Workspace, Failure> {
    work("Using a collection", move || {
        let used = beside(&app)?.finish_install(id);
        let result = used.as_ref().map(drop).map_err(Clone::clone);
        lock(&RUNS).finished(id, result);
        tell(&app);
        Ok(used?.workspace)
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Page {
    Collection {
        slug: String,
    },
    /// The website that has a mod of a collection in the library.
    Mod {
        id: String,
        position: usize,
    },
}
/// Opens a page in the browser. The window only says which, so that it cannot open any other.
#[tauri::command]
pub async fn open_collection_page(app: AppHandle, page: Page) -> Result<(), Failure> {
    work("Opening a page", move || {
        let unknown = Failure::new("NO_PAGE", "The collection does not say where this is.");
        let address = match page {
            Page::Collection { slug } => {
                if slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return Err(unknown);
                }
                format!("https://www.nexusmods.com/skyrimspecialedition/collections/{slug}")
            }
            Page::Mod { id, position } => {
                let member = beside(&app)?.collection(&id)?.into_iter().nth(position);
                match member.map(|member| member.origin) {
                    Some(Origin::Page { address } | Origin::Nexus { address, .. }) => address,
                    _ => return Err(unknown),
                }
            }
        };
        browse(&address).map_err(|_| Failure::new("OPEN", "Could not open the browser."))
    })
    .await
}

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
