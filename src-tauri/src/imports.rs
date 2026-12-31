//! Archives that the user chose, dropped or downloaded, until they are in the library.
//!
//! The page names them by a token and never passes a path on, so that it can only import what the
//! user picked in the dialog of the system or dropped on the window.
use super::{beside, db, dialog, downloads, logs, progress, reporter};
use atrium_storage::{
    installer::{Choice, Inspection, Package},
    log::Source,
    several,
    sums::Sums,
    Failure, ImportResult, Metadata, NexusFile, Progress, Target,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
};
use tauri::{ipc::Response, AppHandle, Emitter, Manager};

/// The file types of mods on Nexus Mods. An EXE only counts if there is an archive in it.
pub const ARCHIVES: [&str; 4] = ["zip", "7z", "rar", "exe"];
/// More than most people have in their folder for downloads.
const MOST: usize = 500;

#[derive(Default)]
pub struct Offers {
    next: u64,
    entries: VecDeque<Entry>,
}
pub type Queue = Mutex<Offers>;
#[derive(Clone)]
pub struct Entry {
    token: u64,
    pub path: PathBuf,
    /// The version that has this archive in the library, if it comes from there.
    stored: Option<String>,
    cancel: Arc<AtomicBool>,
    /// Set once somebody looked into it. It can have a folder with everything in the archive.
    package: Option<Arc<Package>>,
    /// Whoever unpacks it has this, so that nobody else does the same.
    alone: Arc<Mutex<()>>,
    /// The profile that the open installer asks about.
    profile: Option<String>,
}
#[derive(Clone, Serialize)]
pub struct Offer {
    token: u64,
    pub filename: String,
    bytes: u64,
    /// What the archive or its download says about itself, for the form.
    pub details: Option<downloads::Suggestion>,
    /// The ID of its download, if it came through the window of a site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}
#[derive(Clone, Serialize)]
struct Update {
    token: u64,
    progress: Progress,
}

impl Offers {
    fn add(&mut self, path: PathBuf, stored: Option<String>) -> u64 {
        self.next += 1;
        self.entries.push_back(Entry {
            token: self.next,
            path,
            stored,
            cancel: Arc::default(),
            package: None,
            alone: Arc::default(),
            profile: None,
        });
        self.next
    }
}
fn queue(app: &AppHandle) -> MutexGuard<'_, Offers> {
    let queue = app.state::<Queue>().inner().lock();
    queue.unwrap_or_else(PoisonError::into_inner)
}

fn is_archive(path: &Path) -> bool {
    let extension = path.extension().unwrap_or_default();
    let is_file = path.symlink_metadata().is_ok_and(|meta| meta.is_file());
    is_file && ARCHIVES.iter().any(|e| extension.eq_ignore_ascii_case(e))
}
/// Says which files cannot be mods, if there are any.
fn refuse(paths: &[PathBuf]) -> Result<(), Failure> {
    let mut others = paths.iter().filter(|path| !is_archive(path));
    let Some(first) = others.next() else {
        return Ok(());
    };
    let first = first.file_name().unwrap_or_default().to_string_lossy();
    let what = match others.count() {
        0 => format!("{first} is not an archive"),
        1 => format!("{first} and one more are not archives"),
        more => format!("{first} and {more} more are not archives"),
    };
    Err(Failure {
        code: "NOT_ZIP",
        message: format!("{what}. Choose ZIP, 7z, RAR or self-extracting EXE files. Folders and links do not work here.").into(),
    })
}
/// Offers what was dropped on the window. The archives do not have to wait for a drop without the
/// other files.
pub fn dropped(app: &AppHandle, paths: &[PathBuf]) -> Vec<Result<Vec<Offer>, Failure>> {
    let paths = paths.iter().cloned();
    let (archives, others): (Vec<_>, Vec<_>) = paths.partition(|path| is_archive(path));
    let parts = [archives, others].into_iter();
    let parts = parts.filter(|part| !part.is_empty());
    parts.map(|part| offer(app, &part)).collect()
}
pub fn offer(app: &AppHandle, paths: &[PathBuf]) -> Result<Vec<Offer>, Failure> {
    if paths.len() > MOST {
        return Err(Failure {
            code: "TOO_MANY",
            message: format!("Choose up to {MOST} archives at a time.").into(),
        });
    }
    refuse(paths)?;
    let mut result = Vec::new();
    for path in paths {
        let meta = path.symlink_metadata()?;
        let filename = path.file_name().unwrap_or_default().to_string_lossy();
        result.push(Offer {
            token: queue(app).add(path.clone(), None),
            filename: filename.into_owned(),
            bytes: meta.len(),
            details: downloads::suggestion(path),
            site: None,
        });
    }
    Ok(result)
}
/// Whether the file of this download is about to be installed.
pub fn is_offered(app: &AppHandle, id: &str) -> bool {
    let queue = queue(app);
    let own = |entry: &Entry| progress::id_of(&entry.path).as_deref() == Some(id);
    queue.entries.iter().any(own)
}
pub fn offered(app: &AppHandle, token: u64) -> Result<Entry, Failure> {
    let queue = queue(app);
    let entry = queue.entries.iter().find(|entry| entry.token == token);
    let entry = entry.cloned();
    entry.ok_or_else(|| Failure::new("EXPIRED", "Choose the archive again."))
}

#[tauri::command]
pub async fn choose_zips(app: AppHandle) -> Result<Vec<Offer>, Failure> {
    let chosen = dialog(&app)
        .set_title("Import archives")
        .add_filter("Archives", &ARCHIVES)
        .pick_files()
        .await
        .unwrap_or_default();
    let paths: Vec<_> = chosen.iter().map(|f| f.path().to_owned()).collect();
    logs::check(&app, Source::Library, None, offer(&app, &paths))
}

/// Offers the library's own copy of an archive, to install it again with other choices. It is
/// opened once its turn comes, since many of them unpacked at once could fill the drive.
#[tauri::command]
pub async fn reinstall(app: AppHandle, id: String) -> Result<Offer, Failure> {
    logs::named(
        app,
        "Opening a stored archive",
        Source::Library,
        None,
        move |app| {
            let (path, filename, bytes) = beside(app)?.stored_archive(&id)?;
            Ok(Offer {
                filename,
                bytes,
                token: queue(app).add(path, Some(id)),
                details: None,
                site: None,
            })
        },
    )
    .await
}

#[tauri::command]
pub fn cancel_import(app: AppHandle, token: u64) {
    let mut queue = queue(&app);
    let at = queue.entries.iter().position(|e| e.token == token);
    if let Some(entry) = at.and_then(|at| queue.entries.remove(at)) {
        entry.cancel.store(true, Ordering::Relaxed);
        entry.forget();
    }
}

impl Entry {
    /// Tells the page how far the work on this archive is.
    pub fn progress<'a>(&'a self, app: &'a AppHandle) -> impl FnMut(Progress) -> bool + 'a {
        let token = self.token;
        reporter(&self.cancel, move |progress| {
            let _ = app.emit("import-progress", Update { token, progress });
        })
    }
    /// Deleting what is unpacked can take a moment, and nobody has to wait for that.
    fn forget(self) {
        std::thread::spawn(move || drop(self));
    }
    /// Only the first question about an archive reads all of it.
    fn open(&self, app: &AppHandle) -> Result<Arc<Package>, Failure> {
        if let Some(package) = &self.package {
            return Ok(package.clone());
        }
        let _alone = self.alone.lock().unwrap_or_else(PoisonError::into_inner);
        // Somebody else can have opened it since then.
        if let Some(package) = offered(app, self.token)?.package {
            return Ok(package);
        }
        // The library can be busy with the archive before this one.
        let store = beside(app);
        let progress = self.progress(app);
        let opened = match &self.stored {
            Some(id) => store.and_then(|store| store.stored_package(id, progress)),
            None => {
                let staging = store.and_then(|store| store.staging()).ok();
                let sums = downloads::sums(app, &self.path);
                Package::open_in(staging.as_deref(), &self.path, sums.as_ref(), progress)
            }
        };
        let opened = opened.and_then(|package| {
            let foreign = downloads::is_from_site(app, &self.path) && package.is_foreign();
            (!foreign).then_some(package).ok_or(downloads::NOTHING)
        });
        let opened = downloads::judged(app, &self.path, opened).map(Arc::new);
        if opened.is_err() {
            self.finish(app, &opened);
        }
        let package = opened?;
        self.update(app, |kept| kept.package = Some(package.clone()));
        Ok(package)
    }
    fn update(&self, app: &AppHandle, change: impl FnOnce(&mut Entry)) {
        let mut queue = queue(app);
        let kept = queue.entries.iter_mut().find(|e| e.token == self.token);
        if let Some(kept) = kept {
            change(kept);
        }
    }
    /// Forgets an archive that is done with, or that the user gave up on.
    pub fn finish<T>(&self, app: &AppHandle, result: &Result<T, Failure>) {
        if result.is_ok() || self.cancel.load(Ordering::Relaxed) {
            queue(app).entries.retain(|entry| entry.token != self.token);
        }
    }
}

/// Opens an archive and unpacks it if nobody has to choose what, all without the library.
pub fn ahead(
    staging: &Path,
    archive: &Path,
    sums: Option<&Sums>,
    mut progress: impl FnMut(Progress) -> bool,
) -> Result<Package, Failure> {
    let package = Package::open_in(Some(staging), archive, sums, &mut progress)?;
    package.unpack(staging, false, progress)?;
    Ok(package)
}
/// The place of an archive in the order in which all of them came.
pub fn turn(app: &AppHandle) -> u64 {
    let mut queue = queue(app);
    queue.next += 1;
    queue.next
}

/// Unpacks an archive that the user looks at or gets to soon, so that its import only has to put
/// the files into the library. Several can do this at once. Ends when the import is cancelled.
#[tauri::command]
pub async fn prepare_import(app: AppHandle, token: u64) -> Result<(), Failure> {
    super::work("Unpacking ahead", move || {
        let entry = offered(&app, token)?;
        let go_on = || !entry.cancel.load(Ordering::Relaxed);
        several(token, go_on, || {
            let package = entry.open(&app)?;
            // Otherwise, the import does it already.
            let Ok(_alone) = entry.alone.try_lock() else {
                return Ok(());
            };
            offered(&app, token)?;
            let staging = beside(&app)?.staging()?;
            package.unpack(&staging, true, entry.progress(&app))
        })
    })
    .await
}

/// What is in an archive, and what these choices in its installer install. The installer can ask
/// what the saved profile contains.
#[tauri::command]
pub async fn inspect_package(
    app: AppHandle,
    token: u64,
    profile: Option<String>,
    choices: Vec<Choice>,
) -> Result<Inspection, Failure> {
    let about = profile.clone();
    logs::named(
        app,
        "Looking into an archive",
        Source::Library,
        about,
        move |app| {
            let package = offered(app, token)?.open(app)?;
            db(app)?.inspect_package(&package, profile.as_deref(), &choices)
        },
    )
    .await
}

/// The first pages of the installer of an archive, or nothing if it has none. It can ask what the
/// saved profile `target` contains, here and in the import.
#[tauri::command]
pub async fn open_installer(
    app: AppHandle,
    token: u64,
    target: Option<Target>,
) -> Result<Option<Value>, Failure> {
    let profile = target.map(|target| target.id);
    let about = profile.clone();
    logs::named(
        app,
        "Opening an installer",
        Source::Library,
        about,
        move |app| {
            let entry = offered(app, token)?;
            let package = entry.open(app)?;
            entry.update(app, |kept| kept.profile = profile.clone());
            db(app)?.wizard(&package, profile.as_deref(), &[])
        },
    )
    .await
}

/// The pages of an open installer after these choices.
#[tauri::command]
pub async fn installer_pages(
    app: AppHandle,
    token: u64,
    choices: Vec<Choice>,
) -> Result<Option<Value>, Failure> {
    logs::named(
        app,
        "Following an installer",
        Source::Library,
        None,
        move |app| {
            let entry = offered(app, token)?;
            let package = entry.package.as_ref().ok_or_else(expired)?;
            db(app)?.wizard(package, entry.profile.as_deref(), &choices)
        },
    )
    .await
}

/// The bytes of a picture, by the path that its installer has for it.
#[tauri::command]
pub async fn installer_image(
    app: AppHandle,
    token: u64,
    image: String,
) -> Result<Response, Failure> {
    logs::named(
        app,
        "Reading a picture",
        Source::Library,
        None,
        move |app| {
            let entry = offered(app, token)?;
            let package = entry.package.as_ref().ok_or_else(expired)?;
            let go_on = || !entry.cancel.load(Ordering::Relaxed);
            Ok(Response::new(package.image(&image, go_on)?.bytes))
        },
    )
    .await
}
/// Nobody looks at the pages of this installer any more, so nobody needs its pictures.
#[tauri::command]
pub fn close_installer(app: AppHandle, token: u64) {
    if let Some(package) = offered(&app, token).ok().and_then(|entry| entry.package) {
        package.stop_pictures();
    }
}
fn expired() -> Failure {
    Failure::new("EXPIRED", "Open the installer of this archive again.")
}

/// Imports an archive with these choices, or with what its installer suggests.
#[tauri::command]
pub async fn import_zip(
    app: AppHandle,
    token: u64,
    details: Metadata,
    profile: Option<String>,
    choices: Option<Vec<Choice>>,
    nexus: Option<NexusFile>,
) -> Result<ImportResult, Failure> {
    let entry = logs::check(&app, Source::Library, None, offered(&app, token))?;
    let title = format!("{} {}", details.name.trim(), details.version.trim());
    let path = entry.path.clone();
    logs::importing(&app, &path);
    let handle = app.clone();
    // The sentence about an import says more than its failure alone, so `named` is not for this.
    let result = super::work("Importing an archive", move || {
        // It can still be unpacked ahead, which tells the page how far that is.
        let alone = entry.alone.clone();
        let alone = alone.lock().unwrap_or_else(PoisonError::into_inner);
        let mut store = db(&handle)?;
        // Without choices, nobody has to have looked into it before.
        let package = match (&entry.package, &entry.stored) {
            (None, Some(id)) => store
                .stored_package(id, entry.progress(&handle))
                .map(|package| Some(Arc::new(package))),
            (package, _) => Ok(package.clone()),
        };
        let result = package.and_then(|package| match &package {
            Some(package) => store.import_package(
                package,
                details,
                choices.as_deref().unwrap_or_default(),
                profile.as_deref().or(entry.profile.as_deref()),
                entry.progress(&handle),
            ),
            None if choices.is_some() => Err(expired()),
            None => store.import_zip(&entry.path, details, entry.progress(&handle)),
        });
        let result = downloads::judged(&handle, &entry.path, result);
        if let (Ok(done), Some(page)) = (&result, downloads::page(&handle, &entry.path)) {
            if let Err(failure) = store.set_page(&done.variant_id, &page) {
                atrium_storage::logs::error(format!("Page of a mod: {}", failure.code));
            }
        }
        if let (Ok(done), Some(file)) = (&result, nexus) {
            // The import is done. Without this, the file name still says which mod it is.
            if let Err(failure) = store.set_nexus_file(&done.variant_id, file) {
                atrium_storage::logs::error(format!("Nexus file: {}", failure.code));
            }
        }
        drop(store);
        if result.is_ok() {
            downloads::imported(&handle, &entry.path);
        }
        entry.finish(&handle, &result);
        drop(alone);
        entry.forget();
        result
    })
    .await;
    logs::import(&app, &path, &title, &result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_no_archive_is_named() {
        // The sources of this package stand in for a folder with files of any kind.
        let at = |name: &str| Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        let said = |names: &[&str]| {
            let paths: Vec<_> = names.iter().map(|name| at(name)).collect();
            let refused = refuse(&paths).err();
            refused.map(|failure| failure.message.split_once(". ").unwrap().0.to_owned())
        };
        let packed = "../crates/storage/src/unpack/bzip2.zip";
        assert_eq!(said(&[packed]), None);
        for (names, text) in [
            (&["Cargo.toml"][..], "Cargo.toml is not an archive"),
            (&[packed, "gone.zip"], "gone.zip is not an archive"),
            (&["src", "build.rs"], "src and one more are not archives"),
            (
                &["src", "build.rs", "gone.zip"],
                "src and 2 more are not archives",
            ),
        ] {
            assert_eq!(said(names).as_deref(), Some(text));
        }
    }
}
