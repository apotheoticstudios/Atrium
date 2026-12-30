//! Starts Skyrim and tools, and follows them until they end.
use super::{beside, places, shared};
use atrium_run::{Outcome, Run, Start};
use atrium_storage::{
    events::Event,
    folders::Tidy,
    logs::{self, Level, Source},
    runs::Running,
    Failure, Target,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::{Duration, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter};

/// Whether Atrium gives Skyrim the files of a profile. See "Real game folder" in DEVELOPMENT.md.
const HANDS_OVER: bool = cfg!(feature = "game-folder");
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Set when the user comes back to Atrium, maybe from an editor.
pub static LOOK_AGAIN: AtomicBool = AtomicBool::new(false);

/// Ends the waiting for a run, by the number of its event.
static FOLLOWED: Mutex<BTreeMap<i64, Arc<AtomicBool>>> = Mutex::new(BTreeMap::new());
fn followed() -> MutexGuard<'static, BTreeMap<i64, Arc<AtomicBool>>> {
    FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Sent as `run` when something about a run changes. The page then asks for `openRuns`.
#[derive(Clone, Serialize)]
struct News {
    id: i64,
    /// What was recorded, once the run is over. Files outside of the output may still be missing.
    finished: Option<Event>,
}
fn tell(app: &AppHandle, id: i64, finished: Option<Event>) {
    let _ = app.emit("run", News { id, finished });
}

/// Starts a program and follows it on a thread of its own. This can take minutes, because Windows
/// may ask for administrator rights, so nobody may hold the library.
pub fn run(
    app: &AppHandle,
    start: &Start,
    subject: &str,
    game: bool,
    target: Option<&Target>,
) -> Result<(), Failure> {
    let places = places(app);
    let mut store = beside(app)?;
    if game && store.open_runs()?.iter().any(|run| run.game) {
        return Err(Failure::new(
            "GAME_RUNNING",
            "Skyrim is running already. Close it first.",
        ));
    }
    if let Some(target) = target.filter(|_| game && HANDS_OVER) {
        store.hand_over(target, &places)?;
    }
    let program = start.real.as_ref().unwrap_or(&start.program);
    let running = store.begin_run(game, subject, program, target, &places)?;
    let run = match atrium_run::start(start) {
        Ok(run) => run,
        Err(error) => {
            if let Some(os) = error.os {
                logs::write(Level::Info, Source::Tools, format!("Windows error {os}"));
            }
            let failure = Failure::new(error.code, error.message);
            store.cancel_run(&running, &failure);
            if game {
                store.take_back()?;
            }
            return Err(failure);
        }
    };
    follow(app, run, running);
    Ok(())
}

fn follow(app: &AppHandle, run: Run, running: Running) {
    let release = Arc::new(AtomicBool::new(false));
    followed().insert(running.id, release.clone());
    tell(app, running.id, None);
    let app = app.clone();
    // A worker of the runtime would keep Atrium from quitting.
    thread::spawn(move || wait(&app, run, running, &release));
}

fn wait(app: &AppHandle, run: Run, mut running: Running, release: &AtomicBool) {
    let events = shared(app).map(|shared| shared.events.clone());
    let outcome = run.follow(release, |event| {
        if let Ok(events) = &events {
            running.saw(events, &event);
        }
        tell(app, running.id, None);
    });
    followed().remove(&running.id);
    finish(app, running, Some(&outcome));
}

fn finish(app: &AppHandle, running: Running, outcome: Option<&Outcome>) {
    let (id, game) = (running.id, running.game);
    let mut told = false;
    let soon = |event| {
        told = true;
        tell(app, id, Some(event));
    };
    let record = || {
        // The library may have moved since the start.
        let mut store = beside(app)?;
        let event = store.finish_run_telling(running, outcome, soon);
        if game {
            store.take_back()?;
        }
        event
    };
    match record() {
        Ok(event) => tell(app, id, Some(event).filter(|_| !told)),
        Err(failure) => {
            logs::error(format!("Recording a run: {}", failure.message));
            tell(app, id, None);
        }
    }
}

/// Stops waiting for a program that keeps running in the background. It goes on.
#[tauri::command]
pub fn release_run(id: i64) {
    if let Some(release) = followed().get(&id) {
        release.store(true, Ordering::Relaxed);
    }
}

/// Whether Skyrim runs with the mods, no matter who started it.
#[tauri::command(async)]
pub fn is_playing(app: AppHandle) -> bool {
    let game = beside(&app).and_then(|store| store.deployed_game());
    game.is_ok_and(|game| game.is_some_and(|program| atrium_run::running(&program)))
}

/// Keeps the folders for people up to date for as long as Atrium runs. Everything else goes first.
fn tidy_folders(app: &AppHandle) {
    let mut tidy = Tidy::default();
    let (mut told, mut asked) = (false, false);
    loop {
        let done = beside(app).and_then(|store| {
            if LOOK_AGAIN.swap(false, Ordering::Relaxed) {
                store.look_again(&mut tidy);
            }
            store.tidy_folders(&mut tidy)
        });
        let edited = tidy.edited();
        // The page can start again at any time, so it hears about them until somebody decided.
        if asked || !edited.is_empty() {
            asked = !edited.is_empty();
            let _ = app.emit("edited", edited);
        }
        if let Err(failure) = &done {
            // This tries again and again, but one line about it is enough.
            if !std::mem::replace(&mut told, true) {
                let Failure { code, message, .. } = failure;
                logs::error(format!("Folders with names: {code} {message}"));
            }
        }
        thread::sleep(Duration::from_secs(if done.is_ok() { 5 } else { 60 }));
    }
}

/// What Atrium does by itself after it opened the library: it finishes runs whose end it missed,
/// looks for files that something else changed, names the folders of the profiles, deletes what a killed change of the version left,
/// and makes a backup once a day.
pub fn look_after(app: AppHandle) {
    thread::spawn(move || {
        let failed = |what: &str, failure: Failure| {
            logs::error(format!("{what}: {} {}", failure.code, failure.message));
        };
        match beside(&app).and_then(|store| store.open_runs()) {
            Ok(open) => {
                for running in open {
                    let left = running.processes.iter().filter(|p| p.real);
                    let mut left = left.filter(|p| p.ended.is_none());
                    let again = left.find_map(|p| {
                        let started = UNIX_EPOCH + Duration::from_millis(p.started as u64);
                        atrium_run::rejoin(&running.program, p.pid, started)
                    });
                    if let Some(run) = again {
                        follow(&app, run, running);
                    // Windows may not let Atrium look at it, or it is not the one from before.
                    } else if atrium_run::running(&running.program) {
                        let app = app.clone();
                        thread::spawn(move || {
                            while atrium_run::running(&running.program) {
                                thread::sleep(Duration::from_secs(2));
                            }
                            finish(&app, running, None);
                        });
                    } else {
                        finish(&app, running, None);
                    }
                }
            }
            Err(failure) => failed("Reading the last runs", failure),
        }
        let look = || {
            let mut store = beside(&app)?;
            if store.open_runs()?.iter().all(|run| !run.game) {
                store.settle_settings()?;
            }
            store.look_outside(&places(&app))
        };
        if let Err(failure) = look() {
            failed("Looking for changed files", failure);
        }
        if let Err(failure) = beside(&app).and_then(|mut store| store.finish_change()) {
            failed("Cleaning up after a change of the version", failure);
        }
        if let Ok(store) = beside(&app) {
            store.name_folders();
        }
        let other = app.clone();
        thread::spawn(move || tidy_folders(&other));
        loop {
            if let Err(failure) = beside(&app).and_then(|store| store.look_after()) {
                failed("The daily backup", failure);
            }
            thread::sleep(HOUR);
        }
    });
}
