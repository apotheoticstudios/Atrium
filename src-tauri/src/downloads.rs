//! Downloads, links, updates and collections from Nexus Mods. `nexus` has the account and Browse.
//! Requests run on worker threads and never while the library is locked.
use super::{
    beside, browse, collections, database, db,
    imports::offer,
    launcher::open_local,
    nexus::{needs, NEEDS_AT_ONCE},
    progress, work,
};
use atrium_online::{
    check_updates, handles_links, md5, parse_link, set_handles_links, Account, Api, Details,
    Download, Downloads, Event, Files, Limits, Link, ModPage, Ready, Speed, State,
};
use atrium_storage::{
    collections::{Load, LoadState, Problem, Wanted},
    nexus::{from_address, origin, Source, GAME},
    sums::Sums,
    Failure, Store,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError, TryLockError,
    },
};
use tauri::{AppHandle, Emitter, Manager};

struct Nexus {
    api: Arc<Api>,
    downloads: Arc<Downloads>,
    /// Held by the one task that `stop` can end.
    task: Mutex<()>,
    stop: AtomicBool,
}
/// Why the last link from the website did not start a download.
static PROBLEM: Mutex<Option<Failure>> = Mutex::new(None);

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum NexusAction {
    Status,
    /// Asks whose key this is and whether the account is Premium.
    CheckKey,
    /// Takes the address of a page or a file, or nothing to forget where a version came from.
    SetSource {
        variant_id: String,
        address: Option<String>,
    },
    /// Finds the page and file of a version by the MD5 of its archive.
    Identify {
        variant_id: String,
    },
    /// Looks for updates of one profile or of the whole library.
    CheckUpdates {
        profile_id: Option<String>,
    },
    /// Reads on the pages of these mods what they need. The request `needs` has it afterwards.
    LearnNeeds {
        profile_id: Option<String>,
    },
    /// Ends `Identify`, `CheckUpdates` or `LearnNeeds`, which keeps what it found so far.
    Stop,
    Files {
        mod_id: u32,
    },
    /// For Premium accounts, and to offer a download once more that is complete.
    Download {
        mod_id: u32,
        file_id: u32,
    },
    /// For links that the user pastes.
    OpenLink {
        link: String,
    },
    /// Opens the website, where free accounts start their downloads.
    OpenPage {
        mod_id: u32,
        file_id: Option<u32>,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    /// All that are not over, or goes on with them.
    PauseAll {
        on: bool,
    },
    /// Cancels a download, or takes one that is over off the list.
    Remove {
        id: String,
    },
    /// How many downloads run at once.
    AtOnce {
        most: usize,
    },
    /// Offers a complete download for import once more.
    Offer {
        id: String,
    },
    /// Offers all complete downloads for import.
    ImportAll,
    /// Takes all off the list that have nothing left to import.
    Clear,
    /// Shows the file of a download in its folder, or without an ID the folder of all.
    OpenFolder {
        id: Option<String>,
    },
    HandleLinks {
        on: bool,
    },
    /// Only after a click of the user, like `Track`.
    Endorse {
        mod_id: u32,
        version: String,
        on: bool,
    },
    Track {
        mod_id: u32,
        on: bool,
    },
    Tracked,
    Changelog {
        mod_id: u32,
    },
    /// The newest revision of a collection.
    Collection {
        slug: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NexusState {
    account: Option<Account>,
    limits: Option<Limits>,
    /// Nothing where links cannot open in Atrium.
    handles_links: Option<bool>,
    at_once: usize,
    downloads: Vec<Download>,
    /// Nothing while another operation uses the library. The last list still counts then.
    sources: Option<Vec<Source>>,
    problem: Option<Failure>,
    /// The answer to `Files`.
    page: Option<Page>,
    /// The answer to `Tracked`, `Changelog` or `Collection`.
    answer: Option<Value>,
}
#[derive(Serialize)]
struct Page {
    #[serde(rename = "mod")]
    details: ModPage,
    #[serde(flatten)]
    files: Files,
}

/// Sent whenever a download changes. It has no part of the library, so that a download that ends
/// never gets in the way of other work there.
#[derive(Clone, Serialize)]
struct NexusDownloads {
    downloads: Vec<Download>,
    problem: Option<Failure>,
}
/// How far the check for updates is, or the download with this ID.
#[derive(Clone, Serialize)]
struct NexusProgress {
    id: Option<String>,
    done: u64,
    total: u64,
}

/// What an archive says about itself, for the form of the import.
#[derive(Clone, Serialize)]
pub struct Suggestion {
    name: String,
    version: String,
    author: String,
}
pub fn suggestion(archive: &Path) -> Option<Suggestion> {
    let origin = origin(archive)?;
    Some(Suggestion {
        name: origin.name,
        version: origin.version,
        author: String::new(),
    })
}

/// Waits for the library, unlike `db`. Only for a moment's work that must not get lost.
fn library(app: &AppHandle) -> Result<MutexGuard<'_, Store>, Failure> {
    let store = database(app)?.lock();
    Ok(store.unwrap_or_else(PoisonError::into_inner))
}

fn nexus(app: &AppHandle) -> Result<&Nexus, Failure> {
    if app.try_state::<Nexus>().is_none() {
        let folder = library(app)?.downloads_folder()?;
        let api = Arc::new(Api::default());
        let handle = app.clone();
        let tell = move |event| match event {
            Event::Changed => changed(&handle),
            Event::Progress { id, done, total } => progress(&handle, Some(id), done, total),
            Event::Ready(ready) => announce(&handle, ready),
        };
        let downloads = Downloads::open(folder, api.clone(), tell)?;
        app.manage(Nexus {
            api,
            downloads,
            task: Mutex::default(),
            stop: AtomicBool::default(),
        });
    }
    Ok(app.state::<Nexus>().inner())
}

fn changed(app: &AppHandle) {
    let nexus = app.try_state::<Nexus>();
    let list = NexusDownloads {
        downloads: nexus.map_or_else(Vec::new, |nexus| nexus.downloads.list()),
        problem: problem().clone(),
    };
    let _ = app.emit("nexus-downloads", list);
    collections::downloads_changed(app);
}
fn progress(app: &AppHandle, id: Option<String>, done: u64, total: u64) {
    let _ = app.emit("nexus-work", NexusProgress { id, done, total });
}

/// Adds a collection, or leaves a file to the installation that waits for it. Answers whether it
/// did one of these.
fn collect(app: &AppHandle, ready: &Ready) -> Result<bool, Failure> {
    let mut store = beside(app)?;
    let Some(of) = &ready.details.collection else {
        let (mod_id, file_id) = (ready.details.mod_id, ready.details.file_id);
        return collections::awaits(app, &store, mod_id, file_id);
    };
    let added = store.add_collection(&ready.path, Some((&of.slug, of.revision)), |_| true);
    if let Ok(added) = &added {
        imported(app, &ready.path);
        let _ = app.emit("collected", &added.id);
    }
    let result = added.map(drop);
    collections::added(app, &of.slug, of.revision, result.clone());
    result.map(|()| true)
}

/// The downloads as an installation of a collection sees them, and whether the account is
/// Premium. Nobody is signed in without the latter.
pub fn loads(app: &AppHandle) -> Result<(Vec<Load>, Option<bool>), Failure> {
    let nexus = nexus(app)?;
    let load = |download: Download| {
        let details = download.details;
        if details.site.is_some() {
            return None;
        }
        let wanted = match &details.collection {
            Some(of) => Wanted::collection(&of.slug, of.revision),
            None => Wanted::File {
                mod_id: details.mod_id,
                file_id: details.file_id,
            },
        };
        let state = match download.state {
            State::Waiting | State::Running => LoadState::Going,
            State::Paused => LoadState::Paused,
            State::Finished => LoadState::Here,
            State::Cancelled => LoadState::Cancelled,
            State::Imported => return None,
            State::Failed => {
                let (code, message) = details.error.map_or_else(
                    || (String::new(), "This download failed.".into()),
                    |why| (why.code, why.message),
                );
                LoadState::Failed(Problem { code, message })
            }
        };
        Some(Load { wanted, state })
    };
    let all = nexus.downloads.list().into_iter().filter_map(load);
    Ok((all.collect(), nexus.api.account().map(|own| own.premium)))
}
fn id_of(app: &AppHandle, wanted: &Wanted) -> Option<String> {
    let list = nexus(app).ok()?.downloads.list();
    let own = |load: &Download| match (wanted, &load.details.collection) {
        (Wanted::File { mod_id, file_id }, None) => {
            (*mod_id, *file_id) == (load.details.mod_id, load.details.file_id)
        }
        (_, Some(of)) => *wanted == Wanted::collection(&of.slug, of.revision),
        _ => false,
    };
    list.into_iter().find(own).map(|load| load.id)
}
/// Begins a download or goes on with it.
pub fn fetch(app: &AppHandle, wanted: &Wanted) -> Result<(), Failure> {
    let downloads = &nexus(app)?.downloads;
    match wanted {
        Wanted::File { mod_id, file_id } => downloads.add(*mod_id, *file_id, None),
        Wanted::Collection { slug, revision } => downloads.add_collection(slug, Some(*revision)),
    }
}
pub fn hold(app: &AppHandle, wanted: &Wanted) -> Result<(), Failure> {
    let id = id_of(app, wanted);
    id.map_or(Ok(()), |id| nexus(app)?.downloads.pause(&id))
}
/// Cancels a download and deletes its file.
pub fn forget(app: &AppHandle, wanted: &Wanted) -> Result<(), Failure> {
    let id = id_of(app, wanted);
    id.map_or(Ok(()), |id| nexus(app)?.downloads.remove(&id))
}
/// The file of a complete download.
pub fn ready(app: &AppHandle, wanted: &Wanted) -> Result<Ready, Failure> {
    let id = id_of(app, wanted).ok_or(Failure::new(
        "NOT_DOWNLOADED",
        "Download this mod first. The library does not have it yet.",
    ))?;
    nexus(app)?.downloads.ready(&id)
}

/// Call this when the user signs in or out.
pub fn key_changed(app: &AppHandle) {
    if let Some(nexus) = app.try_state::<Nexus>() {
        nexus.api.reload_key();
    }
}

/// Texts of the account that no report may have.
pub fn secrets(app: &AppHandle) -> Vec<String> {
    let nexus = app.try_state::<Nexus>();
    let account = nexus.and_then(|nexus| nexus.api.account());
    let name = account.map(|account| account.name);
    name.into_iter().chain(super::solved::secrets()).collect()
}

/// Offers a complete download for import, the way a dropped file is.
fn announce(app: &AppHandle, ready: Ready) {
    if ready.details.site.is_some() {
        let id = progress::id_of(&ready.path);
        let offers = offer(app, &[ready.path]).map(|mut offers| {
            for offer in &mut offers {
                offer.site.clone_from(&id);
            }
            offers
        });
        let _ = app.emit("zip-drop", offers);
        return;
    }
    match collect(app, &ready) {
        Ok(true) => return,
        Ok(false) => (),
        // It stays in the list of downloads, and an ordinary import is still possible.
        Err(failure) => {
            *problem() = Some(failure);
            changed(app);
            if ready.details.collection.is_some() {
                return;
            }
        }
    }
    let details = ready.details;
    let updated =
        library(app).and_then(|store| store.updated_name(details.mod_id, details.file_id));
    let suggestion = Suggestion {
        name: updated.ok().flatten().unwrap_or(details.name),
        version: details.version,
        author: details.author,
    };
    let offers = offer(app, &[ready.path]).map(|mut offers| {
        for offer in &mut offers {
            offer.details = Some(suggestion.clone());
        }
        offers
    });
    let _ = app.emit("zip-drop", offers);
}

/// The checksums of an archive, if it is a download that computed them while it arrived.
pub fn sums(app: &AppHandle, archive: &Path) -> Option<Sums> {
    app.try_state::<Nexus>()?.downloads.sums(archive)
}

/// Deletes the download that an import came from, if it was one.
pub fn imported(app: &AppHandle, archive: &Path) {
    if let Some(nexus) = app.try_state::<Nexus>() {
        nexus.downloads.imported(archive);
    }
}

/// The page of a mod on Nexus Mods. With a file, it has the button that makes an nxm link.
pub fn page_of(mod_id: u32, file_id: Option<u32>) -> String {
    let file = file_id.map_or(String::new(), |id| format!("&file_id={id}&nmm=1"));
    format!("https://www.nexusmods.com/{GAME}/mods/{mod_id}?tab=files{file}")
}
/// What a file on Nexus Mods is, if it says so.
pub fn expect(app: &AppHandle, mod_id: u32, file_id: u32) -> Option<Details> {
    nexus(app).ok()?.downloads.expect(mod_id, file_id).ok()
}
/// Opens the list of downloads, so that `catch` never has to wait for the library.
pub fn prepare(app: &AppHandle) -> Result<(), Failure> {
    nexus(app).map(drop)
}
/// Lists a file that the window of a site begins to download. See `Downloads::catch`.
pub fn catch(
    app: &AppHandle,
    name: &str,
    page: &str,
    expected: Option<&Details>,
) -> Result<PathBuf, Failure> {
    let path = nexus(app)?.downloads.catch(name, page, expected)?;
    *problem() = None;
    Ok(path)
}
pub fn caught(app: &AppHandle, path: &Path, whole: bool) {
    if let Some(nexus) = app.try_state::<Nexus>() {
        nexus.downloads.caught(path, whole);
    }
}
/// How much of a file a window has, and how large it will be if somebody knows that.
#[cfg(windows)]
pub fn received(app: &AppHandle, id: &str, done: u64, total: Option<u64>) {
    if let Some(nexus) = app.try_state::<Nexus>() {
        nexus.downloads.received(id, done, total);
    }
}
/// Tells the page why a click on a website did not start a download.
pub fn refuse(app: &AppHandle, failure: Failure) {
    *problem() = Some(failure);
    changed(app);
}
/// The page of a site that an archive came from, if it did.
pub fn page(app: &AppHandle, archive: &Path) -> Option<String> {
    let nexus = app.try_state::<Nexus>()?;
    Some(nexus.downloads.site(archive)?.page)
}
/// Says in plain words what is wrong with a file from a site, and notes that beside it.
pub fn judged<T>(
    app: &AppHandle,
    archive: &Path,
    result: Result<T, Failure>,
) -> Result<T, Failure> {
    let nexus = app.try_state::<Nexus>();
    let nexus = nexus.filter(|nexus| nexus.downloads.site(archive).is_some());
    result.map_err(|failure| {
        let failure = match failure.code {
            "CANCELLED" | "BUSY" => return failure,
            "BAD_ZIP" | "NOT_ZIP" if nexus.is_some() => DAMAGED,
            _ => failure,
        };
        if let Some(nexus) = nexus {
            nexus.downloads.refused(archive, &failure);
        }
        progress::refused(archive, &failure);
        failure
    })
}
pub fn is_from_site(app: &AppHandle, archive: &Path) -> bool {
    let nexus = app.try_state::<Nexus>();
    nexus.is_some_and(|nexus| nexus.downloads.site(archive).is_some())
}
const DAMAGED: Failure = Failure::new("DAMAGED", "The download is damaged. Try again.");
pub const NOTHING: Failure = Failure::new(
    "NO_SKYRIM_FILES",
    "No Skyrim files were found in this download.",
);

/// Brings the window to the front, and downloads the file if a click on the website led here.
pub fn second_start(app: &AppHandle, arguments: &[String]) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    open_from(app, arguments);
}

/// Downloads the file of an nxm link among the arguments that a program was started with.
pub fn open_from(app: &AppHandle, arguments: &[String]) {
    let is_link = |text: &&String| {
        text.get(..4)
            .is_some_and(|start| start.eq_ignore_ascii_case("nxm:"))
    };
    let Some(link) = arguments.iter().find(is_link).cloned() else {
        return;
    };
    follow(app, link, |_| ());
}
/// Downloads the file of an nxm link, and then passes the ID of that on.
pub fn follow(app: &AppHandle, link: String, then: impl FnOnce(String) + Send + 'static) {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = nexus(&app).and_then(|nexus| open(nexus, &link));
        if let (
            Ok(()),
            Ok(Link::File {
                mod_id, file_id, ..
            }),
        ) = (&result, parse_link(&link))
        {
            then(format!("{mod_id}-{file_id}"));
        }
        *problem() = result.err();
        changed(&app);
    });
}
fn open(nexus: &Nexus, link: &str) -> Result<(), Failure> {
    match parse_link(link)? {
        Link::File {
            mod_id,
            file_id,
            pass,
        } => nexus.downloads.add(mod_id, file_id, pass),
        Link::Collection { slug, revision } => nexus.downloads.add_collection(&slug, revision),
    }
}
fn problem() -> MutexGuard<'static, Option<Failure>> {
    PROBLEM.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Nexus {
    /// Makes sure that only one task runs that takes long, and clears an earlier stop.
    fn begin(&self) -> Result<MutexGuard<'_, ()>, Failure> {
        let task = match self.task.try_lock() {
            Ok(task) => task,
            Err(TryLockError::Poisoned(task)) => task.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Failure::new(
                "NEXUS_BUSY",
                "Atrium is still looking something up on Nexus Mods. Wait for that, or stop it.",
            )),
        };
        self.stop.store(false, Ordering::Relaxed);
        Ok(task)
    }

    fn check_updates(&self, app: &AppHandle, profile: Option<&str>) -> Result<(), Failure> {
        let _task = self.begin()?;
        let sources = db(app)?.nexus_sources(profile)?;
        let (found, failure) = check_updates(&self.api, sources, &self.stop, |done, total| {
            progress(app, None, done, total)
        });
        // An error can come after a part of the answers, which are good to keep.
        library(app)?.save_nexus_outcomes(&found)?;
        failure.map_or(Ok(()), Err)
    }

    fn learn_needs(&self, app: &AppHandle, profile: Option<&str>) -> Result<(), Failure> {
        let _task = self.begin()?;
        let sources = db(app)?.nexus_sources(profile)?;
        let mut pages: Vec<_> = sources.iter().map(|source| source.mod_id).collect();
        pages.sort_unstable();
        pages.dedup();
        for (some, at) in pages.chunks(NEEDS_AT_ONCE).zip(0..) {
            if self.stop.load(Ordering::Relaxed) {
                break;
            }
            progress(app, None, at * NEEDS_AT_ONCE as u64, pages.len() as u64);
            let found = needs(app, some)?;
            library(app)?.save_page_needs(&found)?;
        }
        Ok(())
    }

    fn identify(&self, app: &AppHandle, variant: &str) -> Result<(), Failure> {
        let _task = self.begin()?;
        let (archive, known) = {
            let store = db(app)?;
            let sources = store.nexus_sources(None)?;
            let known = sources.into_iter().find(|s| s.variant_id == variant);
            (store.archive_path(variant)?, known.map(|s| s.mod_id))
        };
        let found = self.api.find(&md5(&archive, &self.stop)?)?;
        // Some authors put the same archive on several pages.
        let (page, file) = match &found[..] {
            [only] => only,
            several => several
                .iter()
                .find(|(page, _)| Some(page.mod_id) == known)
                .ok_or_else(|| {
                    Failure::new(
                        "SEVERAL_PAGES",
                        "Several pages have this file. Enter the address of the right one.",
                    )
                })?,
        };
        library(app)?.set_nexus_source(variant, Some((page.mod_id, Some(file.file_id))))
    }
}

fn state(app: &AppHandle, nexus: &Nexus) -> Result<NexusState, Failure> {
    let sources = match db(app) {
        Ok(store) => Some(store.nexus_sources(None)?),
        Err(failure) if failure.code == "BUSY" => None,
        Err(failure) => return Err(failure),
    };
    Ok(NexusState {
        account: nexus.api.account(),
        limits: nexus.api.limits(),
        handles_links: handles_links(),
        at_once: nexus.downloads.at_once(),
        downloads: nexus.downloads.list(),
        sources,
        problem: problem().clone(),
        page: None,
        answer: None,
    })
}

fn act(app: &AppHandle, action: NexusAction) -> Result<NexusState, Failure> {
    let nexus = nexus(app)?;
    let mut page = None;
    let mut answer = None;
    match action {
        NexusAction::Status => (),
        NexusAction::CheckKey => {
            nexus.api.check_key()?;
        }
        NexusAction::SetSource {
            variant_id,
            address,
        } => {
            let source = match address {
                Some(address) => Some(from_address(&address).ok_or_else(|| {
                    Failure::new(
                        "INVALID_ADDRESS",
                        "This is not the page of a mod for Skyrim Special Edition. Copy its address from the browser.",
                    )
                })?),
                None => None,
            };
            let source = source.map(|origin| (origin.mod_id, origin.file_id));
            db(app)?.set_nexus_source(&variant_id, source)?;
        }
        NexusAction::Identify { variant_id } => nexus.identify(app, &variant_id)?,
        NexusAction::CheckUpdates { profile_id } => {
            nexus.check_updates(app, profile_id.as_deref())?
        }
        NexusAction::LearnNeeds { profile_id } => nexus.learn_needs(app, profile_id.as_deref())?,
        NexusAction::Stop => nexus.stop.store(true, Ordering::Relaxed),
        NexusAction::Files { mod_id } => {
            page = Some(Page {
                details: nexus.api.mod_page(mod_id)?,
                files: nexus.api.files(mod_id)?,
            })
        }
        NexusAction::Download { mod_id, file_id } => nexus.downloads.add(mod_id, file_id, None)?,
        NexusAction::OpenLink { link } => {
            open(nexus, &link)?;
            *problem() = None;
        }
        NexusAction::OpenPage { mod_id, file_id } => {
            browse(&page_of(mod_id, file_id)).map_err(|_| {
                Failure::new(
                    "OPEN",
                    "Could not open the browser. Open it yourself, then go to the page of the mod.",
                )
            })?;
        }
        NexusAction::Pause { id } => nexus.downloads.pause(&id)?,
        NexusAction::Resume { id } => nexus.downloads.resume(&id)?,
        NexusAction::PauseAll { on } => nexus.downloads.pause_all(on),
        NexusAction::Remove { id } => {
            nexus.downloads.remove(&id)?;
            #[cfg(windows)]
            super::webview2::stop(app, &id);
        }
        NexusAction::AtOnce { most } => nexus.downloads.set_at_once(most)?,
        NexusAction::Offer { id } => announce(app, nexus.downloads.ready(&id)?),
        NexusAction::ImportAll => {
            // One with a reason was refused already.
            let all = nexus.downloads.list().into_iter();
            for download in all.filter(|one| one.details.error.is_none()) {
                if let Ok(ready) = nexus.downloads.ready(&download.id) {
                    announce(app, ready);
                }
            }
        }
        NexusAction::Clear => nexus.downloads.clear()?,
        NexusAction::OpenFolder { id } => open_local(&nexus.downloads.folder(id.as_deref())?)?,
        NexusAction::HandleLinks { on } => set_handles_links(on)?,
        NexusAction::Endorse {
            mod_id,
            version,
            on,
        } => nexus.api.endorse(mod_id, &version, on)?,
        NexusAction::Track { mod_id, on } => nexus.api.track(mod_id, on)?,
        NexusAction::Tracked => answer = Some(json!(nexus.api.tracked()?)),
        NexusAction::Changelog { mod_id } => answer = Some(json!(nexus.api.changelog(mod_id)?)),
        NexusAction::Collection { slug } => {
            answer = Some(json!(nexus.api.collection(&slug, None)?))
        }
    }
    let state = state(app, nexus)?;
    Ok(NexusState {
        page,
        answer,
        ..state
    })
}

#[tauri::command]
pub async fn nexus_downloads(app: AppHandle, action: NexusAction) -> Result<NexusState, Failure> {
    work("Asking Nexus Mods", move || act(&app, action)).await
}

/// All downloads with their bytes a second.
pub fn far(app: &AppHandle) -> Vec<(Download, u64)> {
    let Some(nexus) = app.try_state::<Nexus>() else {
        return Vec::new();
    };
    let running = nexus.downloads.speed().running;
    let speed = |id: &str| running.iter().find(|far| far.id == id).map(|far| far.speed);
    let all = nexus.downloads.list().into_iter();
    all.map(|load| (speed(&load.id).unwrap_or(0), load))
        .map(|(speed, load)| (load, speed))
        .collect()
}

/// How fast files arrive, for the page to ask each second. The numbers are there without it.
#[tauri::command]
pub async fn nexus_speed(app: AppHandle) -> Speed {
    let nexus = app.try_state::<Nexus>();
    nexus.map_or_else(Speed::default, |nexus| nexus.downloads.speed())
}

#[cfg(test)]
mod tests {
    #[test]
    fn nexus_mods_hears_the_version_of_the_app() {
        assert_eq!(atrium_online::VERSION, env!("CARGO_PKG_VERSION"));
        let config: &str = include_str!("../tauri.conf.json");
        let line = format!("\"version\": \"{}\"", atrium_online::VERSION);
        assert!(config.contains(&line));
    }
}
