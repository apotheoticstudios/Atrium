//! Downloads into a private folder of the library, with one folder for each file. A file has the
//! name `part` until it is complete, so nothing half done can be imported. What was cancelled or
//! imported has no folder any more and is only in the log.
use crate::{
    api::{Api, Revision, LINK_EXPIRED},
    http::{self, OFFLINE, UNEXPECTED},
    links::Pass,
    pieces::{Rest, Source, LEAST},
    speed::Meter,
    Failure, Result,
};
use atrium_storage::{
    is_archive,
    nexus::{patient, safe_name, same_download},
    sums::{Sum, Sums},
};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    ops::RangeInclusive,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, MutexGuard, PoisonError,
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};
use url::Url;

/// How many downloads run at once until the user chooses another number of these.
const AT_ONCE: usize = 5;
const CHOICES: RangeInclusive<usize> = 1..=10;
/// The file with that number.
const LIMIT: &str = "limit.json";
const TRIES: u32 = 3;
/// About an hour, in which a server can come back while a collection arrives at night. The page
/// says why nothing happens.
const TRIES_OFFLINE: u32 = if cfg!(test) { 20 } else { 120 };
const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 5 } else { 1000 });
pub(crate) const TICK: Duration = Duration::from_millis(100);
const PART: &str = "part";
const DETAILS: &str = "details.json";
const LOG: &str = "log.json";
/// How often this looks how much a window has of a file.
const MEASURED: Duration = Duration::from_millis(500);
/// How many entries without a file the log keeps. The oldest go first.
const KEPT: usize = 500;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Waiting,
    Running,
    /// Also after a restart of Atrium, until the user goes on.
    Paused,
    Failed,
    Finished,
    /// These two have no file any more.
    Cancelled,
    Imported,
}
impl State {
    fn is_past(self) -> bool {
        matches!(self, Self::Cancelled | Self::Imported)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub id: String,
    pub state: State,
    /// The bytes that are here, and all bytes as soon as that is known.
    pub done: u64,
    pub total: Option<u64>,
    /// The window of a site downloads it, which cannot pause.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    #[serde(flatten)]
    pub details: Details,
}
/// How fast files arrive.
#[derive(Debug, Default, Serialize)]
pub struct Speed {
    /// The bytes of all downloads together in each of the last 300 seconds, the newest last.
    pub seconds: Vec<u64>,
    pub running: Vec<Far>,
}
/// How far a running download is, and its bytes a second.
#[derive(Debug, Serialize)]
pub struct Far {
    pub id: String,
    pub done: u64,
    pub total: Option<u64>,
    pub speed: u64,
}

/// Kept beside the part, so that a download can go on after a restart. The pass and the address
/// of the server work like a key, so they stay out of it.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Details {
    pub mod_id: u32,
    pub file_id: u32,
    pub filename: String,
    pub name: String,
    pub version: String,
    pub author: String,
    /// When it ended, in seconds since 1970.
    pub at: Option<u64>,
    /// Why it failed, or while it runs, what it waits for.
    pub error: Option<Reason>,
    /// Instead of a file of a mod, this is the archive of a collection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<Revision>,
    /// Instead of a file of a mod on Nexus Mods, this comes from another site.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    #[serde(skip_serializing_if = "Option::is_none")]
    listed: Option<Listed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    partial: Option<Partial>,
    /// Of the complete file.
    #[serde(skip_serializing_if = "Option::is_none")]
    sums: Option<Sums>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Site {
    /// Its number among those from sites, which have no other.
    number: u64,
    /// The page that the user was on, without anything after the path.
    pub page: String,
}
/// Why a download failed, in a form that can be read again.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Reason {
    pub code: String,
    pub message: String,
}
/// What Nexus Mods says about the contents.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Listed {
    bytes: Option<u64>,
    md5: Option<String>,
}
/// What the server said about the file that `part` is the beginning of.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Partial {
    total: u64,
    validator: Option<String>,
}

/// A complete download that can be imported.
#[derive(Clone, Debug)]
pub struct Ready {
    pub path: PathBuf,
    pub details: Details,
}

pub enum Event {
    /// The list looks different.
    Changed,
    Progress {
        id: String,
        done: u64,
        total: u64,
    },
    Ready(Ready),
}

/// What stays of a download without its file.
#[derive(Deserialize, Serialize)]
struct Past {
    state: State,
    details: Details,
}

/// How often something failed in a row.
#[derive(Default)]
struct Tries {
    offline: u32,
    other: u32,
}

struct Entry {
    details: Details,
    state: State,
    done: u64,
    meter: Meter,
    pass: Option<Pass>,
    stop: Arc<AtomicBool>,
    /// A thread works on the folder. After a pause this can take a moment to end.
    busy: bool,
    /// A window works on the folder instead.
    outside: bool,
    removed: bool,
}

pub struct Downloads {
    folder: PathBuf,
    api: Arc<Api>,
    entries: Mutex<Vec<Entry>>,
    /// The others wait.
    at_once: AtomicUsize,
    /// Of all downloads together, in seconds since `began`.
    meter: Mutex<Meter>,
    began: Instant,
    tell: Box<dyn Fn(Event) + Send + Sync>,
}

impl Details {
    fn id(&self) -> String {
        match &self.collection {
            Some(Revision { slug, revision }) => {
                format!("collection-{}-{revision}", slug.to_ascii_lowercase())
            }
            None => match &self.site {
                Some(site) => format!("site-{}", site.number),
                None => format!("{}-{}", self.mod_id, self.file_id),
            },
        }
    }
}
impl Entry {
    fn new(details: Details) -> Self {
        Self {
            details,
            state: State::Waiting,
            done: 0,
            meter: Meter::default(),
            pass: None,
            stop: Arc::default(),
            busy: false,
            outside: false,
            removed: false,
        }
    }
    fn total(&self) -> Option<u64> {
        let Details {
            partial, listed, ..
        } = &self.details;
        let partial = partial.as_ref().map(|partial| partial.total);
        partial.or_else(|| listed.as_ref()?.bytes)
    }
}

/// The files of a download in its folder. A browser can have another name for one until it is
/// complete.
fn parts(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let parts = files.filter(|file| file.file_name() != DETAILS);
    parts.map(|file| file.path())
}
fn length(path: &Path) -> u64 {
    path.symlink_metadata().map_or(0, |meta| meta.len())
}
pub(crate) fn stopped() -> Failure {
    Failure::new("CANCELLED", "Cancelled. Nothing was changed.")
}
fn missing() -> Failure {
    Failure::new(
        "MISSING_DOWNLOAD",
        "This download is gone. Start it again from its page.",
    )
}

/// Reads one folder of an earlier start. Ignores anything that Atrium did not put there.
fn restore(folder: &Path) -> Option<Entry> {
    let mut text = Vec::new();
    let file = File::open(folder.join(DETAILS)).ok()?;
    file.take(64 * 1024).read_to_end(&mut text).ok()?;
    let details: Details = serde_json::from_slice(&text).ok()?;
    let name = &details.filename;
    let named = name.is_empty() || is_usable(name);
    if !named || folder.file_name()?.to_str()? != details.id() {
        return None;
    }
    let complete = folder.join(name);
    let finished = !name.is_empty() && complete.is_file();
    let done = length(&if finished {
        complete
    } else {
        folder.join(PART)
    });
    Some(Entry {
        state: if finished {
            State::Finished
        } else if details.error.is_some() {
            State::Failed
        } else {
            State::Paused
        },
        done,
        ..Entry::new(details)
    })
}

/// Reads what an earlier start noted, without anything that has a folder again.
fn log(folder: &Path, entries: &[Entry]) -> Vec<Entry> {
    let mut text = Vec::new();
    let read = File::open(folder.join(LOG))
        .and_then(|file| file.take(8 * 1024 * 1024).read_to_end(&mut text));
    let past: Vec<Past> = read
        .ok()
        .and_then(|_| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    past.into_iter()
        .filter(|past| {
            // The ID can name a folder to delete.
            let id = past.details.id();
            past.state.is_past() && is_usable(&id) && !entries.iter().any(|e| e.details.id() == id)
        })
        .map(|Past { state, details }| Entry {
            state,
            ..Entry::new(details)
        })
        .collect()
}

/// Writes a file in one step, since a half written one would lose what it is about.
pub(crate) fn put(folder: &Path, name: &str, what: &impl Serialize) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(&serde_json::to_vec(what).map_err(io::Error::other)?)?;
    let file = file.into_temp_path();
    Ok(patient(|| fs::rename(&file, folder.join(name)))?)
}

fn now() -> Option<u64> {
    Some(UNIX_EPOCH.elapsed().ok()?.as_secs())
}

/// Whether a file from the internet can keep its name beside the files of Atrium.
fn is_usable(name: &str) -> bool {
    name.len() <= 240
        && safe_name(name).as_deref() == Some(name)
        && ![PART, DETAILS]
            .iter()
            .any(|own| own.eq_ignore_ascii_case(name))
}

/// The import has the same limits for these fields.
fn short(text: &str, limit: usize) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text: String = text.trim().chars().take(limit).collect();
    text.trim().to_owned()
}

/// Computes the MD5 of a file, which is how Nexus Mods finds one.
pub fn md5(path: &Path, stop: &AtomicBool) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Md5::new();
    let mut buffer = vec![0; 256 * 1024];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(stopped());
        }
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Reads the start and the total of `bytes 100-199/200`.
pub(crate) fn content_range(text: &str) -> Option<(u64, u64)> {
    let (range, total) = text.strip_prefix("bytes ")?.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.parse().ok()?, total.parse().ok()?))
}

impl Downloads {
    /// `tell` gets called from other threads.
    pub fn open(
        folder: PathBuf,
        api: Arc<Api>,
        tell: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        let mut folders: Vec<_> = fs::read_dir(&folder)?
            .flatten()
            .map(|entry| entry.path())
            .collect();
        folders.sort();
        let mut entries: Vec<_> = folders.iter().filter_map(|at| restore(at)).collect();
        entries.extend(log(&folder, &entries));
        let limit = fs::read(folder.join(LIMIT)).ok();
        let limit = limit.and_then(|text| serde_json::from_slice(&text).ok());
        let limit = limit.filter(|limit| CHOICES.contains(limit));
        Ok(Arc::new(Self {
            at_once: AtomicUsize::new(limit.unwrap_or(AT_ONCE)),
            entries: Mutex::new(entries),
            meter: Mutex::default(),
            began: Instant::now(),
            folder,
            api,
            tell: Box::new(tell),
        }))
    }

    fn entries(&self) -> MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Changes one download, if it is still there.
    fn with<T>(&self, id: &str, change: impl FnOnce(&mut Entry) -> T) -> Result<T> {
        self.entries()
            .iter_mut()
            .find(|entry| !entry.removed && entry.details.id() == id)
            .map(change)
            .ok_or_else(missing)
    }
    fn changed(&self) {
        (self.tell)(Event::Changed)
    }

    pub fn list(&self) -> Vec<Download> {
        self.entries()
            .iter()
            .filter(|entry| !entry.removed)
            .map(|entry| Download {
                id: entry.details.id(),
                state: entry.state,
                done: entry.done,
                total: entry.total(),
                outside: entry.outside,
                details: entry.details.clone(),
            })
            .collect()
    }

    pub fn at_once(&self) -> usize {
        self.at_once.load(Ordering::Relaxed)
    }
    /// Lets this many downloads run at once. Those that run already go on.
    pub fn set_at_once(self: &Arc<Self>, limit: usize) -> Result<()> {
        if !CHOICES.contains(&limit) {
            return Err(Failure::new(
                "INVALID_LIMIT",
                "Choose a number from 1 to 10.",
            ));
        }
        put(&self.folder, LIMIT, &limit)?;
        self.at_once.store(limit, Ordering::Relaxed);
        self.start();
        self.changed();
        Ok(())
    }

    fn second(&self) -> u64 {
        self.began.elapsed().as_secs()
    }
    fn meter(&self) -> MutexGuard<'_, Meter> {
        self.meter.lock().unwrap_or_else(PoisonError::into_inner)
    }
    pub fn speed(&self) -> Speed {
        let now = self.second();
        let running = |entry: &mut Entry| Far {
            id: entry.details.id(),
            done: entry.done,
            total: entry.total(),
            speed: entry.meter.speed(now),
        };
        let mut entries = self.entries();
        let all = entries.iter_mut().filter(|e| e.state == State::Running);
        Speed {
            running: all.map(running).collect(),
            seconds: self.meter().seconds(now),
        }
    }

    /// Downloads a file, or goes on with it. One that is complete already is offered again.
    pub fn add(self: &Arc<Self>, mod_id: u32, file_id: u32, pass: Option<Pass>) -> Result<()> {
        let details = Details {
            mod_id,
            file_id,
            ..Details::default()
        };
        self.begin(details, pass)
    }

    /// The same for the archive of a collection. Without a number, this first asks Nexus Mods for
    /// the newest revision.
    pub fn add_collection(self: &Arc<Self>, slug: &str, revision: Option<u32>) -> Result<()> {
        let collection = match revision {
            Some(revision) => Revision {
                slug: slug.to_owned(),
                revision,
            },
            None => self.api.collection(slug, None)?.revision,
        };
        let details = Details {
            collection: Some(collection),
            ..Details::default()
        };
        self.begin(details, None)
    }

    fn begin(self: &Arc<Self>, details: Details, pass: Option<Pass>) -> Result<()> {
        let id = details.id();
        {
            let mut entries = self.entries();
            let known = entries.iter().position(|e| e.details.id() == id);
            match known.map(|at| &mut entries[at]) {
                Some(entry) if entry.busy && (entry.removed || entry.state.is_past()) => {
                    return Err(Failure::new(
                        "STILL_STOPPING",
                        "This download is still being removed. Try again in a moment.",
                    ))
                }
                Some(entry) if !entry.state.is_past() => {
                    entry.pass = pass.or(entry.pass.take());
                }
                _ => {
                    // The page asks again what the file is, and shows the old name until then.
                    let old = known.map(|at| entries[at].details.clone());
                    let Details { name, version, .. } = old.unwrap_or_default();
                    let details = Details {
                        name,
                        version,
                        ..details
                    };
                    fs::create_dir_all(self.folder.join(&id))?;
                    self.write(&details)?;
                    if let Some(at) = known {
                        entries.remove(at);
                    }
                    entries.push(Entry {
                        pass,
                        ..Entry::new(details)
                    });
                }
            }
        }
        match self.ready(&id) {
            Ok(ready) => (self.tell)(Event::Ready(ready)),
            Err(_) => self.resume(&id)?,
        }
        Ok(())
    }

    pub fn resume(self: &Arc<Self>, id: &str) -> Result<()> {
        self.with(id, |entry| {
            // Only its page can start one from a site again.
            if entry.state != State::Running && entry.details.site.is_none() {
                entry.state = State::Waiting;
                if entry.details.error.take().is_some() {
                    // Or it would look failed again after a restart.
                    let _ = self.write(&entry.details);
                }
            }
        })?;
        self.start();
        self.changed();
        Ok(())
    }
    /// Pauses all downloads that are not over, or goes on with them.
    pub fn pause_all(self: &Arc<Self>, on: bool) {
        for entry in self.entries().iter_mut().filter(|entry| !entry.removed) {
            match entry.state {
                State::Waiting | State::Running if on && !entry.outside => {
                    entry.state = State::Paused;
                    entry.stop.store(true, Ordering::Relaxed);
                    entry.details.error = None;
                }
                State::Paused if !on => entry.state = State::Waiting,
                _ => (),
            }
        }
        self.start();
        self.changed();
    }

    pub fn pause(&self, id: &str) -> Result<()> {
        self.with(id, |entry| {
            if matches!(entry.state, State::Waiting | State::Running) && !entry.outside {
                entry.state = State::Paused;
                entry.stop.store(true, Ordering::Relaxed);
                // It does not wait for the connection any more.
                entry.details.error = None;
            }
        })?;
        self.changed();
        Ok(())
    }

    /// Deletes the file of a download. One that was not over stays in the list as cancelled, and
    /// any other leaves it.
    pub fn remove(&self, id: &str) -> Result<()> {
        self.with(id, |entry| {
            match entry.state {
                State::Waiting | State::Running | State::Paused => entry.state = State::Cancelled,
                _ => entry.removed = true,
            }
            entry.stop.store(true, Ordering::Relaxed);
        })?;
        let result = self.clean(|own| own == id);
        self.changed();
        result
    }

    /// Takes everything off the list that is over, but no file that can still be imported.
    pub fn clear(&self) -> Result<()> {
        let mut over = Vec::new();
        for entry in self.entries().iter_mut() {
            if entry.state == State::Failed || entry.state.is_past() {
                entry.removed = true;
                over.push(entry.details.id());
            }
        }
        let result = self.clean(|id| over.iter().any(|own| own == id));
        self.changed();
        result
    }

    /// Deletes the folders of those that have no use for them any more, unless a thread still has
    /// to do that, and notes what stays of them.
    fn clean(&self, wanted: impl Fn(&str) -> bool) -> Result<()> {
        let mut entries = self.entries();
        let mut result = Ok(());
        let mut some = false;
        for entry in entries.iter_mut() {
            let id = entry.details.id();
            if entry.busy || !(entry.removed || entry.state.is_past()) || !wanted(&id) {
                continue;
            }
            some = true;
            let folder = self.folder.join(&id);
            if let Err(error) = patient(|| fs::remove_dir_all(&folder)) {
                if error.kind() != io::ErrorKind::NotFound {
                    // The list keeps showing one that could not be deleted.
                    entry.removed = false;
                    let name = &entry.details.filename;
                    let whole = !name.is_empty() && folder.join(name).is_file();
                    entry.state = if whole {
                        State::Finished
                    } else if entry.details.site.is_some() {
                        State::Failed
                    } else {
                        State::Paused
                    };
                    result = Err(error.into());
                    continue;
                }
            }
            let bytes = entry.total();
            entry.details = Details {
                at: now(),
                listed: bytes.map(|bytes| Listed {
                    bytes: Some(bytes),
                    md5: None,
                }),
                partial: None,
                sums: None,
                ..entry.details.clone()
            };
            entry.done = 0;
            entry.pass = None;
        }
        if !some {
            return Ok(());
        }
        entries.retain(|entry| !entry.removed || entry.busy);
        result.and(self.note(&mut entries))
    }

    /// Saves the log.
    fn note(&self, entries: &mut Vec<Entry>) -> Result<()> {
        let mut past: Vec<_> = entries.iter().filter(|e| e.state.is_past()).collect();
        past.sort_by_key(|entry| entry.details.at);
        let old = past.len().saturating_sub(KEPT);
        let gone: Vec<_> = past.drain(..old).map(|e| e.details.id()).collect();
        let kept = past.iter().map(|entry| Past {
            state: entry.state,
            details: entry.details.clone(),
        });
        let kept: Vec<_> = kept.collect();
        entries.retain(|entry| !gone.contains(&entry.details.id()));
        put(&self.folder, LOG, &kept)
    }

    /// A complete download, to be offered for import.
    pub fn ready(&self, id: &str) -> Result<Ready> {
        let details = self.with(id, |entry| {
            (entry.state == State::Finished).then(|| entry.details.clone())
        })?;
        let details = details.ok_or_else(missing)?;
        let path = self.folder.join(id).join(&details.filename);
        if !path.is_file() {
            return Err(missing());
        }
        Ok(Ready { path, details })
    }

    /// The folder of a complete download, or without an ID the one that has all of them.
    pub fn folder(&self, id: Option<&str>) -> Result<PathBuf> {
        Ok(match id {
            Some(id) => {
                self.ready(id)?;
                self.folder.join(id)
            }
            None => self.folder.clone(),
        })
    }

    /// Which download has this file, if it is one.
    fn owner<'a>(&self, path: &'a Path) -> Option<&'a str> {
        let folder = path.parent().filter(|at| at.parent() == Some(&self.folder));
        folder?.file_name()?.to_str()
    }
    /// The checksums of a download, unless some of it came before a restart.
    pub fn sums(&self, path: &Path) -> Option<Sums> {
        let details = self.with(self.owner(path)?, |entry| entry.details.clone());
        details.ok().filter(|d| path.ends_with(&d.filename))?.sums
    }
    /// Deletes the download that an import came from, since the library has its own copy.
    pub fn imported(&self, path: &Path) {
        let Some(id) = self.owner(path) else { return };
        let imported = |entry: &mut Entry| {
            entry.state = State::Imported;
            entry.details.error = None;
        };
        if self.with(id, imported).is_ok() {
            let _ = self.clean(|own| own == id);
            self.changed();
        }
    }

    /// Starts as many waiting downloads as may run at once.
    fn start(self: &Arc<Self>) {
        let mut entries = self.entries();
        let own = |entry: &&Entry| entry.busy && !entry.outside;
        while entries.iter().filter(own).count() < self.at_once() {
            let waiting = |entry: &&mut Entry| entry.state == State::Waiting && !entry.busy;
            let Some(entry) = entries.iter_mut().find(waiting) else {
                return;
            };
            entry.busy = true;
            entry.state = State::Running;
            entry.meter = Meter::starting(self.second());
            entry.stop = Arc::default();
            let (this, id, stop) = (self.clone(), entry.details.id(), entry.stop.clone());
            thread::spawn(move || {
                // Otherwise it would look as if it still ran, and take a place for ever.
                let result = catch_unwind(AssertUnwindSafe(|| this.run(&id, &stop)));
                this.finish(&id, result.unwrap_or(Err(UNEXPECTED)));
            });
        }
    }

    fn finish(self: &Arc<Self>, id: &str, result: Result<()>) {
        let finished = result.is_ok();
        {
            let mut entries = self.entries();
            let Some(entry) = entries.iter_mut().find(|e| e.details.id() == id) else {
                return;
            };
            (entry.busy, entry.outside) = (false, false);
            match result {
                _ if entry.state == State::Cancelled => (),
                Ok(()) => entry.state = State::Finished,
                // Otherwise the user paused it, and maybe went on already.
                Err(Failure { code, message }) if entry.state == State::Running => {
                    entry.state = State::Failed;
                    entry.details.at = now();
                    entry.details.error = Some(Failure { code, message }.into());
                    // After a restart it would only look paused without this.
                    let _ = self.write(&entry.details);
                }
                Err(_) => (),
            }
        }
        let _ = self.clean(|own| own == id);
        self.start();
        self.changed();
        if let Some(ready) = finished.then(|| self.ready(id).ok()).flatten() {
            (self.tell)(Event::Ready(ready));
        }
    }

    fn write(&self, details: &Details) -> Result<()> {
        put(&self.folder.join(details.id()), DETAILS, details)
    }
    fn save(&self, details: &Details) -> Result<()> {
        self.write(details)?;
        self.with(&details.id(), |entry| entry.details = details.clone())
    }

    fn run(&self, id: &str, stop: &AtomicBool) -> Result<()> {
        let (mut details, pass) =
            self.with(id, |entry| (entry.details.clone(), entry.pass.clone()))?;
        let mut tries = Tries::default();
        let (mod_id, file_id) = (details.mod_id, details.file_id);
        let collection = details.collection.clone();
        let links = || match &collection {
            Some(collection) => self.api.collection_mirrors(collection),
            None => self.api.mirrors(mod_id, file_id, pass.as_ref()),
        };
        let mut early = None;
        while details.filename.is_empty() {
            // Together, since a small mod takes longer to ask about than to fetch.
            let described = thread::scope(|scope| {
                let asked = scope.spawn(links);
                let described = self.describe(&mut details);
                early = asked.join().ok();
                described
            });
            match described {
                Ok(()) => {
                    self.save(&details)?;
                    self.changed();
                }
                Err(failure) => self.pause_after(failure, id, &mut tries, stop)?,
            }
        }
        let mut ask = |tries: &mut Tries| loop {
            match early.take().unwrap_or_else(links) {
                // Only the website can give another link.
                Err(failure) if failure.code != LINK_EXPIRED.code => {
                    self.pause_after(failure, id, tries, stop)?
                }
                mirrors => break mirrors,
            }
        };
        let mut mirrors = ask(&mut tries)?;
        let folder = self.folder.join(id);
        let part = folder.join(PART);
        let mut best = length(&part);
        let (mut server, mut damaged) = (0, false);
        // How often several connections may break off before one has to do. Nexus Mods limits the
        // speed of a free account, which gets mods with a pass and can also get a collection.
        let most: u8 = match pass.is_none() && collection.is_none() {
            true => 3,
            false => 0,
        };
        let mut chances = most;
        let mut sum = Sum::default();
        loop {
            let from = &mirrors[server % mirrors.len()];
            let received = self.receive(&part, from, &mut details, &mut sum, &mut chances, stop);
            let Err(failure) = received.and_then(|()| {
                details.sums = std::mem::take(&mut sum).finish(&part.symlink_metadata()?);
                self.complete(&part, details.clone(), stop)
            }) else {
                return Ok(());
            };
            let now = length(&part);
            if failure.code == "DAMAGED_DOWNLOAD" && !damaged {
                // On its way or by a power cut, but hardly twice.
                (damaged, best, server) = (true, 0, server + 1);
                continue;
            }
            if now > best {
                (best, tries) = (now, Tries::default());
            } else {
                // Not sooner, since another server can have the file with another date, and then
                // everything starts over.
                server += 1;
            }
            if failure.code == UNEXPECTED.code {
                chances = 0;
            }
            // The servers stop accepting their addresses after a few hours.
            let expired = failure.code == LINK_EXPIRED.code;
            self.pause_after(failure, id, &mut tries, stop)?;
            if expired {
                mirrors = ask(&mut tries)?;
                // Several connections do not say that this was all.
                chances = most;
            }
        }
    }

    /// Waits before the next try, longer each time. Ends with the failure if there is none.
    fn pause_after(
        &self,
        failure: Failure,
        id: &str,
        tries: &mut Tries,
        stop: &AtomicBool,
    ) -> Result<()> {
        let offline = matches!(failure.code, "OFFLINE" | "SERVER_DOWN");
        let (tried, most) = match failure.code {
            _ if offline => (&mut tries.offline, TRIES_OFFLINE),
            "UNEXPECTED_ANSWER" | "LINK_EXPIRED" => (&mut tries.other, TRIES),
            _ => return Err(failure),
        };
        *tried += 1;
        if *tried >= most {
            return Err(failure);
        }
        // A single one is not worth a word.
        if offline && *tried > 1 {
            let why = Some(failure.into());
            if self.with(id, |entry| {
                entry.state == State::Running
                    && std::mem::replace(&mut entry.details.error, why).is_none()
            })? {
                self.changed();
            }
        }
        let until = Instant::now() + PAUSE * 2u32.pow((*tried).min(5));
        while Instant::now() < until {
            if stop.load(Ordering::Relaxed) {
                return Err(stopped());
            }
            thread::sleep(PAUSE.min(TICK));
        }
        Ok(())
    }

    /// Checks a file that arrived, and gives it its name.
    fn complete(&self, part: &Path, mut details: Details, stop: &AtomicBool) -> Result<()> {
        self.verify(part, &details, stop)?;
        if details.site.is_some() {
            details.listed = Some(Listed {
                bytes: Some(length(part)),
                md5: None,
            });
        }
        let folder = self.folder.join(details.id());
        let (mod_id, file_id) = (details.mod_id, details.file_id);
        if details.collection.is_none() && details.site.is_none() {
            // The import reads this file, which is the way Mod Organizer keeps the same facts.
            fs::write(
                folder.join(format!("{}.meta", details.filename)),
                format!(
                    "[General]\ngameName=SkyrimSE\nrepository=Nexus\nmodID={mod_id}\nfileID={file_id}\n"
                ),
            )?;
        }
        details.at = now();
        details.error = None;
        self.save(&details)?;
        Ok(patient(|| {
            fs::rename(part, folder.join(&details.filename))
        })?)
    }

    /// What a file on Nexus Mods is, for a window that is about to download it. See `catch`.
    pub fn expect(&self, mod_id: u32, file_id: u32) -> Result<Details> {
        let mut details = Details {
            mod_id,
            file_id,
            ..Details::default()
        };
        self.describe(&mut details)?;
        Ok(details)
    }
    /// Lists a file that a window begins to download, and answers with the path that it has to
    /// get. `caught` has to follow. The file is the one that somebody `expected` if it has its name.
    pub fn catch(
        self: &Arc<Self>,
        name: &str,
        page: &str,
        expected: Option<&Details>,
    ) -> Result<PathBuf> {
        let extension = Path::new(name).extension().unwrap_or_default();
        let extension = extension.to_ascii_lowercase();
        let extension = extension.to_str().unwrap_or_default();
        if !["zip", "7z", "rar"].contains(&extension) {
            return Err(NO_MOD);
        }
        let mut entries = self.entries();
        let same = |details: &&Details| same_download(&details.filename, name);
        let mut details = match expected.filter(same) {
            Some(expected) => expected.clone(),
            None => {
                let numbers = entries
                    .iter()
                    .filter_map(|e| Some(e.details.site.as_ref()?.number));
                let number = numbers.max().unwrap_or(0) + 1;
                // It could be left over, and then somebody else has the next one.
                let taken = |n: &u64| self.folder.join(format!("site-{n}")).exists();
                let number = (number..).find(|n| !taken(n)).unwrap_or(number);
                Details {
                    filename: match is_usable(name) {
                        true => name.to_owned(),
                        false => format!("download.{extension}"),
                    },
                    site: Some(Site {
                        number,
                        page: page.to_owned(),
                    }),
                    ..Details::default()
                }
            }
        };
        let id = details.id();
        if entries.iter().any(|e| e.details.id() == id && e.busy) {
            return Err(Failure::new(
                "STILL_STOPPING",
                "Atrium is downloading this file already.",
            ));
        }
        let folder = self.folder.join(&id);
        if let Err(error) = patient(|| fs::remove_dir_all(&folder)) {
            if error.kind() != io::ErrorKind::NotFound {
                return Err(error.into());
            }
        }
        fs::create_dir_all(&folder)?;
        // What is true if nothing more happens, such as after a restart of Atrium.
        details.error = Some(STOPPED.into());
        self.write(&details)?;
        details.error = None;
        entries.retain(|entry| entry.details.id() != id);
        entries.push(Entry {
            state: State::Running,
            busy: true,
            outside: true,
            meter: Meter::starting(self.second()),
            ..Entry::new(details)
        });
        drop(entries);
        // The window waits for this answer, and nothing else may keep it waiting.
        let this = Arc::downgrade(self);
        thread::spawn(move || {
            if let Some(this) = this.upgrade() {
                this.changed();
            }
            while this.upgrade().is_some_and(|this| this.measure(&id)) {
                thread::sleep(MEASURED);
            }
        });
        Ok(folder.join(PART))
    }
    /// Looks how much of a file a window has, and says whether it still works on it.
    fn measure(&self, id: &str) -> bool {
        let done = parts(&self.folder.join(id)).map(|part| length(&part)).sum();
        self.received(id, done, None)
    }
    /// Notes how much of a file a window has, and how large it will be if somebody knows that.
    /// Says whether the window still works on it.
    pub fn received(&self, id: &str, done: u64, total: Option<u64>) -> bool {
        let now = self.second();
        let more = self.with(id, |entry| {
            let more = done.saturating_sub(entry.done);
            entry.outside.then(|| {
                // Of the folder and the browser, one can be behind the other.
                entry.done += more;
                entry.meter.add(now, more);
                if total.is_some() && entry.total().is_none() {
                    let md5 = entry.details.listed.take().and_then(|listed| listed.md5);
                    entry.details.listed = Some(Listed { bytes: total, md5 });
                }
                more
            })
        });
        let Ok(Some(more)) = more else { return false };
        self.meter().add(now, more);
        true
    }
    /// The window is done with the file that it got this path for.
    pub fn caught(self: &Arc<Self>, path: &Path, whole: bool) {
        let Some(id) = self.owner(path) else { return };
        self.measure(id);
        let Ok((details, stop)) = self.with(id, |e| (e.details.clone(), e.stop.clone())) else {
            return;
        };
        let check = || {
            if !whole {
                return Err(STOPPED);
            }
            match is_archive(path) {
                Ok(true) => self.complete(path, details, &stop),
                Ok(false) => Err(NO_MOD),
                Err(error) => Err(error),
            }
        };
        let result = check();
        if result.is_err() {
            // Nothing can go on with it.
            for part in parts(&self.folder.join(id)) {
                let _ = fs::remove_file(part);
            }
        }
        self.finish(id, result);
    }
    /// Notes why a file from a site is not in the library yet.
    pub fn refused(&self, path: &Path, failure: &Failure) {
        let Some(id) = self.owner(path) else { return };
        let noted = self.with(id, |entry| {
            if entry.details.site.is_some() {
                entry.details.error = Some(failure.clone().into());
                let _ = self.write(&entry.details);
            }
            entry.details.site.is_some()
        });
        if noted.unwrap_or(false) {
            self.changed();
        }
    }
    /// Where a download comes from, if that is another site than Nexus Mods.
    pub fn site(&self, path: &Path) -> Option<Site> {
        let id = self.owner(path)?;
        self.with(id, |entry| entry.details.site.clone()).ok()?
    }

    /// Asks Nexus Mods what the file is.
    fn describe(&self, details: &mut Details) -> Result<()> {
        if let Some(of) = &details.collection {
            let page = self.api.collection(&of.slug, Some(of.revision))?;
            details.name = short(&page.name, 64);
            details.version = page.revision.revision.to_string();
            details.filename = format!("{}.7z", details.id());
            details.collection = Some(page.revision);
            return Ok(());
        }
        let (mod_id, file_id) = (details.mod_id, details.file_id);
        let (file, page) = thread::scope(|scope| {
            let page = scope.spawn(|| self.api.mod_page(mod_id));
            (self.api.file(mod_id, file_id), page.join())
        });
        let (file, page) = (file?, page.unwrap_or(Err(UNEXPECTED))?);
        let or = |first: &str, second: &str| {
            if first.trim().is_empty() {
                second.to_owned()
            } else {
                first.to_owned()
            }
        };
        // Main files are often called things like "Main file", and others are not the mod.
        let name = if file.category_id == 1 {
            or(&page.name, &file.name)
        } else {
            or(&file.name, &page.name)
        };
        details.name = short(&name, 64);
        details.version = short(&or(&file.version, &page.version), 40);
        details.author = short(&page.author, 80);
        details.filename = if is_usable(&file.file_name) {
            file.file_name
        } else {
            let extension = file.file_name.rsplit_once('.').map_or("", |(_, e)| e);
            let plain = (1..=8).contains(&extension.len())
                && extension.bytes().all(|b| b.is_ascii_alphanumeric());
            format!("{}.{}", details.id(), if plain { extension } else { "bin" })
        };
        details.listed = Some(Listed {
            bytes: file.size_in_bytes.filter(|&bytes| bytes > 0),
            md5: file.md5.filter(|md5| !md5.is_empty()),
        });
        Ok(())
    }

    /// Fetches what is missing of the file, over several connections if that is worth it and
    /// there are `chances` left.
    fn receive(
        &self,
        part: &Path,
        server: &Url,
        details: &mut Details,
        sum: &mut Sum,
        chances: &mut u8,
        stop: &AtomicBool,
    ) -> Result<()> {
        let mut done = length(part);
        let known = details.partial.clone().filter(|known| done <= known.total);
        if known.as_ref().is_some_and(|known| known.total == done) {
            return Ok(());
        }
        // The server only sends the rest if it still has the same file.
        let known = known.and_then(|known| Some((known.total, known.validator?)));
        let range = format!("bytes={done}-");
        let headers = match &known {
            Some((_, validator)) if done > 0 => {
                vec![("range", range.as_str()), ("if-range", validator)]
            }
            _ => vec![],
        };
        let answer = http::follow(server, &headers, None)?;
        let header = |name| answer.headers().get(name)?.to_str().ok();
        let (total, mut file) = match (answer.status().as_u16(), &known) {
            (206, Some((total, _))) if !headers.is_empty() => {
                if header("content-range").and_then(content_range) != Some((done, *total)) {
                    return Err(self.start_over(part));
                }
                (*total, File::options().append(true).open(part)?)
            }
            (200, _) => {
                let listed = details.listed.as_ref().and_then(|listed| listed.bytes);
                let total = header("content-length").and_then(|length| length.parse().ok());
                let total = total.or(listed).ok_or(UNEXPECTED)?;
                if listed.is_some_and(|listed| listed != total) {
                    return Err(damaged());
                }
                // A weak tag does not promise that every byte is the same.
                let tag = header("etag").filter(|tag| tag.starts_with('"'));
                let validator = tag.or(header("last-modified"));
                let file = File::create(part)?;
                done = 0;
                details.partial = Some(Partial {
                    total,
                    validator: validator.filter(|v| v.len() <= 256).map(str::to_owned),
                });
                self.save(details)?;
                (total, file)
            }
            (416, _) => return Err(self.start_over(part)),
            (403 | 404 | 410, _) => return Err(LINK_EXPIRED),
            (status, _) => return Err(http::odd(status)),
        };
        // Windows reserves the space at once, so this fails early instead of after hours.
        let missing = total.saturating_sub(done);
        tempfile::tempfile_in(&self.folder)?.set_len(missing)?;

        let id = details.id();
        let ranges = answer.status() == 206 || header("accept-ranges") == Some("bytes");
        let known = details.partial.as_ref();
        let validator = known.and_then(|known| known.validator.clone());
        let validator = validator.filter(|_| *chances > 0 && ranges && missing >= LEAST);
        let rest = validator.map(|validator| {
            *chances -= 1;
            Rest {
                server: server.clone(),
                validator,
                from: done,
                total,
            }
        });
        let mut source = Source::new(answer, rest);
        let mut buffer = vec![0; 128 * 1024];
        let (mut told, mut first) = (None::<Instant>, true);
        let mut counted = done;
        let mut count = |done: u64| {
            let (now, bytes) = (self.second(), done.saturating_sub(counted));
            counted += bytes;
            self.meter().add(now, bytes);
            self.with(&id, |entry| {
                entry.done = done;
                entry.meter.add(now, bytes);
            })
        };
        let end = loop {
            if stop.load(Ordering::Relaxed) {
                break Err(stopped());
            }
            if told.is_none_or(|told| told.elapsed() >= TICK) {
                told = Some(Instant::now());
                let done = done + source.ahead();
                count(done)?;
                let id = id.clone();
                (self.tell)(Event::Progress { id, done, total });
            }
            match source.read(&mut buffer, stop) {
                Ok(0) if done == total => break Ok(()),
                Ok(0) => break Err(OFFLINE),
                Err(failure) => break Err(failure),
                Ok(n) if n as u64 > total - done => return Err(self.start_over(part)),
                Ok(n) => {
                    // The connection is back.
                    if std::mem::take(&mut first)
                        && self.with(&id, |entry| entry.details.error.take().is_some())?
                    {
                        self.changed();
                    }
                    file.write_all(&buffer[..n])?;
                    sum.add(done, &buffer[..n]);
                    done += n as u64;
                }
            }
        };
        // shortcut: a power cut can leave the end of a part damaged, which only the MD5 or the
        // import notices. Sync now and then, and note how far, if that turns out to happen.
        file.sync_all()?;
        count(done)?;
        end
    }

    /// The server has another file now, or none that fits. The next try begins at the start.
    fn start_over(&self, part: &Path) -> Failure {
        match File::create(part) {
            Err(error) => error.into(),
            Ok(_) => UNEXPECTED,
        }
    }

    fn verify(&self, part: &Path, details: &Details, stop: &AtomicBool) -> Result<()> {
        let expected = details.listed.as_ref().and_then(|l| l.md5.as_deref());
        let Some(expected) = expected else {
            return Ok(());
        };
        let found = match &details.sums {
            Some(sums) => sums.md5.clone(),
            None => md5(part, stop)?,
        };
        if !found.eq_ignore_ascii_case(expected) {
            File::create(part)?;
            self.with(&details.id(), |entry| entry.done = 0)?;
            return Err(damaged());
        }
        Ok(())
    }
}

impl From<Failure> for Reason {
    fn from(Failure { code, message }: Failure) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }
}

/// Why a file from a site gets no further.
pub const NO_MOD: Failure = Failure::new("NO_MOD", "This file isn't a mod Atrium can install.");
const STOPPED: Failure = Failure::new("STOPPED", "The download stopped. Try again.");
fn damaged() -> Failure {
    Failure::new(
        "DAMAGED_DOWNLOAD",
        "The file that arrived is not the one that Nexus Mods lists. Start the download again.",
    )
}
