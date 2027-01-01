//! Answers `Request`s of the page. Each one has its own connection to the catalogue, so that a
//! long one keeps nothing else waiting.
use super::{
    acquire, beside, browse, database, db, dialog,
    launcher::{confirm, open_local, starting},
    places, reporter, work,
};
use atrium_run::Start;
use atrium_storage::{
    backups::{self, Backup},
    patient, place,
    requests::{Context, Pick, Request},
    Failure, Progress, Waiter,
};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};

/// Held by the one long request that `cancel_request` can stop.
static LONG: Mutex<()> = Mutex::new(());
static CANCEL: AtomicBool = AtomicBool::new(false);
/// How many that somebody can stop wait for that one, and whether they shall give up.
static QUEUED: AtomicUsize = AtomicUsize::new(0);
static GIVE_UP: AtomicBool = AtomicBool::new(false);
/// The folder of another manager that the user chose. The page never learns or sends it.
static MANAGER: Mutex<Option<PathBuf>> = Mutex::new(None);

#[tauri::command]
pub fn cancel_request() {
    // What it waits for goes on.
    let waits = QUEUED.load(Ordering::Relaxed) > 0;
    let stop = if waits { &GIVE_UP } else { &CANCEL };
    stop.store(true, Ordering::Relaxed)
}

/// Tells the windows with these titles what they wait for, until it is dropped.
struct Waiting {
    app: AppHandle,
    windows: &'static [&'static str],
    since: Instant,
    told: bool,
}
/// The windows that wait.
static TOLD: Mutex<Vec<&str>> = Mutex::new(Vec::new());
impl Waiting {
    fn start(app: &AppHandle, windows: &'static [&'static str]) -> Self {
        Self {
            app: app.clone(),
            windows,
            since: Instant::now(),
            told: false,
        }
    }
    fn tell(&mut self) {
        // Most are over in a moment.
        if self.since.elapsed() < Duration::from_millis(300) {
            return;
        }
        self.since = Instant::now();
        let mut all = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        if !std::mem::replace(&mut self.told, true) {
            all.extend(self.windows);
        }
        // What this said itself before it had to wait is not the reason.
        let own = thread::current().id();
        let what = super::now().clone().filter(|(of, _)| *of != own);
        let what = what.map(|(_, progress)| progress);
        let _ = self.app.emit("request-waiting", (&*all, what));
    }
}
impl Drop for Waiting {
    fn drop(&mut self) {
        if !self.told {
            return;
        }
        let mut all = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        for window in self.windows {
            if let Some(at) = all.iter().position(|one| one == window) {
                all.remove(at);
            }
        }
        let _ = self.app.emit("request-waiting", (&*all, None::<Progress>));
    }
}
/// Tries again for as long as something else is in the way, and nobody stops it.
fn until<T>(
    mut waiting: Waiting,
    stops: impl Fn() -> bool,
    get: impl Fn() -> Result<T, Failure>,
) -> Result<T, Failure> {
    loop {
        match get() {
            Err(failure) if failure.code == "BUSY" => {
                if stops() {
                    return Err(Failure::new("CANCELLED", "Cancelled. Nothing was changed."));
                }
                waiting.tell();
                thread::sleep(Duration::from_millis(50));
            }
            done => return done,
        }
    }
}
/// Waits for the long request that goes on now.
fn in_line(waiting: Waiting, can_stop: bool) -> Result<MutexGuard<'static, ()>, Failure> {
    if can_stop && QUEUED.fetch_add(1, Ordering::Relaxed) == 0 {
        GIVE_UP.store(false, Ordering::Relaxed);
    }
    let stops = || can_stop && GIVE_UP.load(Ordering::Relaxed);
    let long = until(waiting, stops, || acquire(&LONG));
    if can_stop {
        QUEUED.fetch_sub(1, Ordering::Relaxed);
    }
    long
}

/// Answers nothing if the user closes the dialog that some of these open.
#[tauri::command]
pub async fn request(app: AppHandle, request: Request) -> Result<Value, Failure> {
    let picked = match request.pick() {
        Some(Pick::Folder(title)) => dialog(&app).set_title(title).pick_folder().await,
        Some(Pick::NewFile(name)) => {
            let end = name.rsplit('.').next().unwrap_or_default();
            let dialog = dialog(&app).set_file_name(name);
            dialog
                .add_filter(end.to_uppercase(), &[end])
                .save_file()
                .await
        }
        None => None,
    };
    if picked.is_none() && request.pick().is_some() {
        return Ok(Value::Null);
    }
    let mut program = None;
    if request.starts_program() {
        program = beside(&app)?.program_of(&request)?;
    }
    if let Some(program) = program.clone() {
        let start = Start {
            program,
            ..Start::default()
        };
        if !confirm(&app, &start).await {
            return Ok(Value::Null);
        }
    }
    let text = format!("{request:?}");
    let name = text.split([' ', '{']).next().unwrap_or_default().to_owned();
    work(name, move || {
        let windows = request.windows();
        let waits = !windows.is_empty();
        let long = match request.is_long() {
            true if waits => Some(in_line(Waiting::start(&app, windows), request.builds())?),
            true => Some(acquire(&LONG)?),
            false => None,
        };
        if long.is_some() {
            CANCEL.store(false, Ordering::Relaxed);
        }
        let progress = reporter(&CANCEL, |progress| {
            let _ = app.emit("request-progress", progress);
        });
        // A build reads the files of a deployment for minutes, and nothing else has to wait. It
        // waits itself for the checks that the page starts after every deployment.
        let _deployed = request
            .builds()
            .then(|| {
                let stops = || CANCEL.load(Ordering::Relaxed);
                until(Waiting::start(&app, windows), stops, || {
                    db(&app).map(|_library| starting())
                })
            })
            .transpose()?;
        let looks = matches!(request, Request::LookAtManager);
        let moves = matches!(request, Request::MoveLibrary);
        let opens = request.opens_link();
        let shows = request.opens_folder();
        let restarts = moves || matches!(request, Request::RestoreBackup { .. });
        let manager = || MANAGER.lock().unwrap_or_else(PoisonError::into_inner);
        let picked = picked.map(|picked| picked.path().to_owned()).or(program);
        let picked = match request {
            Request::BringOver { .. } => manager().clone(),
            _ => picked,
        };
        let secrets = super::downloads::secrets(&app);
        let secrets: Vec<_> = secrets.iter().map(String::as_str).collect();
        let context = Context {
            places: places(&app),
            picked: picked.as_deref(),
            secrets: &secrets,
        };
        let answer = if moves {
            // Everything else has to use the new folder from then on.
            db(&app)?.answer(request, &context, progress)?
        } else if waits {
            let (app, is_long) = (app.clone(), long.is_some());
            let mut store = beside(&app)?;
            let waiter = move || -> Waiter {
                let mut waiting = Waiting::start(&app, windows);
                Box::new(move || {
                    waiting.tell();
                    !(is_long && CANCEL.load(Ordering::Relaxed))
                })
            };
            patient(waiter, || store.answer(request, &context, progress))?
        } else {
            beside(&app)?.answer(request, &context, progress)?
        };
        if looks {
            *manager() = picked;
        }
        if let Some(link) = answer.as_str().filter(|_| opens) {
            browse(link).map_err(|_| Failure::new("OPEN", "Could not open this link."))?;
        }
        if let Some(folder) = answer.as_str().filter(|_| shows) {
            open_local(Path::new(folder))?;
        }
        if restarts {
            app.request_restart();
        }
        Ok(answer)
    })
    .await
}

/// The backups, even if the catalogue is too damaged to open.
#[tauri::command]
pub async fn rescue_backups(app: AppHandle) -> Result<Vec<Backup>, Failure> {
    work("Listing the backups", move || {
        Ok(backups::list(&super::catalogue(&app)?))
    })
    .await
}
/// Puts a backup in the place of a catalogue that does not open.
#[tauri::command]
pub async fn rescue(app: AppHandle, name: String) -> Result<(), Failure> {
    work("Restoring a backup", move || {
        backups::restore_next_time(&super::catalogue(&app)?, &name)?;
        app.request_restart();
        Ok(())
    })
    .await
}
/// Asks where the library is now, for `LIBRARY_MISSING`. Answers false if the user closes the
/// dialog.
#[tauri::command]
pub async fn find_library(app: AppHandle) -> Result<bool, Failure> {
    let title = "Select the folder “Atrium library”";
    let Some(chosen) = dialog(&app).set_title(title).pick_folder().await else {
        return Ok(false);
    };
    work("Finding the library", move || {
        if database(&app).is_ok() {
            return Err(Failure::new(
                "NOT_MISSING",
                "The library is open already. To put it somewhere else, move it.",
            ));
        }
        place::find(&super::catalogue(&app)?, chosen.path())?;
        database(&app).map(|_| true)
    })
    .await
}
