//! The pictures of an installer in an archive that has to be unpacked to get to them. One thread
//! reads all of them in one go, since each of them alone could take as long. Nobody waits for it
//! but those who want a picture, and it ends as soon as nobody needs any.
use super::MAX_IMAGE;
use crate::{
    logs,
    unpack::{self, kept, threads::lock, CANCELLED},
    Failure, Result,
};
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    thread,
    time::Duration,
};
use tempfile::TempDir;

/// How long it takes at most until somebody who waits hears that nobody needs the picture.
const TICK: Duration = Duration::from_millis(50);

/// Ends the thread when it goes away.
pub(super) struct Pictures(Arc<Inner>);
struct Inner {
    archive: PathBuf,
    /// Their places in the list of the archive.
    wanted: BTreeSet<usize>,
    /// Where they get a folder.
    staging: PathBuf,
    state: Mutex<State>,
    news: Condvar,
}
#[derive(Default)]
struct State {
    /// Made for the first picture. The file goes first, see `Kept`.
    folder: Option<(File, TempDir)>,
    /// The names of those that are there.
    ready: HashMap<usize, String>,
    /// Ends the thread that reads them now.
    reads: Option<Arc<AtomicBool>>,
    /// Somebody went through the whole archive, so there are no more.
    over: bool,
    /// Keeps the thread from reading, so that a test can stop it at a known place.
    #[cfg(test)]
    held: bool,
}

impl Pictures {
    pub fn new(archive: PathBuf, wanted: BTreeSet<usize>, staging: PathBuf) -> Self {
        Self(Arc::new(Inner {
            archive,
            wanted,
            staging,
            state: Mutex::default(),
            news: Condvar::new(),
        }))
    }

    /// Waits for one of them. Returns nothing if the archive does not have it.
    pub fn get(&self, at: usize, mut go_on: impl FnMut() -> bool) -> Result<Option<Vec<u8>>> {
        let inner = &self.0;
        if !inner.wanted.contains(&at) {
            return Ok(None);
        }
        let mut state = lock(&inner.state);
        if state.reads.is_none() && !state.over && !state.ready.contains_key(&at) {
            let stop = Arc::<AtomicBool>::default();
            state.reads = Some(stop.clone());
            let reader = Reader(inner.clone(), stop);
            thread::spawn(move || reader.run());
        }
        let reads = state.reads.clone();
        drop(state);
        loop {
            let state = lock(&inner.state);
            if let (Some(name), Some((_, dir))) = (state.ready.get(&at), &state.folder) {
                let path = dir.path().join(name);
                drop(state);
                return Ok(Some(fs::read(path)?));
            }
            if reads.as_ref().is_some_and(|stop| stop.load(Relaxed)) {
                return Err(CANCELLED);
            }
            if state.over {
                return Ok(None);
            }
            drop(inner.news.wait_timeout(state, TICK));
            if !go_on() {
                return Err(CANCELLED);
            }
        }
    }

    /// Ends the thread and all who wait. The next one who wants a picture starts it again.
    pub fn stop(&self) {
        if let Some(stop) = lock(&self.0.state).reads.take() {
            stop.store(true, Relaxed);
        }
        self.0.news.notify_all();
    }
}
impl Drop for Pictures {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The thread, which nobody waits for once it is gone, for whatever reason.
struct Reader(Arc<Inner>, Arc<AtomicBool>);
impl Reader {
    fn run(self) {
        let done = self.read();
        if let Some(failure) = done.err().filter(|_| !self.1.load(Relaxed)) {
            logs::error(format!("Pictures of an installer: {}", failure.code));
        }
    }
    fn read(&self) -> Result<()> {
        let Self(inner, stop) = self;
        let mut go_on = |_| !stop.load(Relaxed);
        let (files, contents) = unpack::open(&inner.archive, &inner.staging, &mut go_on)?;
        let mut left = inner.wanted.clone();
        let dir = {
            let mut state = lock(&inner.state);
            left.retain(|at| !state.ready.contains_key(at));
            if state.folder.is_none() {
                state.folder = Some(kept::folder(&inner.staging)?);
            }
            let folder = state
                .folder
                .as_ref()
                .map(|folder| folder.1.path().to_owned());
            folder.unwrap_or_default()
        };
        // It can be another archive than the one that was looked into.
        let fits = |&at: &usize| files.get(at).is_some_and(|file| file.bytes <= MAX_IMAGE);
        if !left.iter().all(fits) {
            return Err(Failure::new("ARCHIVE_CHANGED", "This archive changed."));
        }
        let ready = |at, name| {
            lock(&inner.state).ready.insert(at, name);
            inner.news.notify_all();
        };
        #[cfg(test)]
        while lock(&inner.state).held && !stop.load(Relaxed) {
            thread::yield_now();
        }
        contents.unpack(&left, &dir, "Reading installer", &ready, &mut go_on)
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        let mut state = lock(&self.0.state);
        // After a stop, another one can be there already.
        if !self.1.load(Relaxed) {
            (state.reads, state.over) = (None, true);
        }
        drop(state);
        self.0.news.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use crate::{installer::Package, Metadata, Store};
    use sevenz_rust2::{encoder_options::Lzma2Options, ArchiveEntry, ArchiveWriter, SourceReader};
    use std::{fs::File, path::Path, sync::Arc, thread};
    use tempfile::tempdir;

    const COUNT: usize = 40;
    fn name(at: usize) -> String {
        format!("fomod/{at}.png")
    }
    fn picture(at: usize) -> Vec<u8> {
        let noise = (0..2_500u32).flat_map(|n| (n.wrapping_mul(2_654_435_761) >> 7).to_le_bytes());
        let start = b"\x89PNG\r\n\x1A\n".iter().copied().chain([at as u8]);
        start.chain(noise).collect()
    }
    /// One block with the installer in front of its pictures, and a plugin.
    fn pack(path: &Path) -> Package {
        let options = (0..COUNT).map(|at| {
            format!("<plugin name=\"{at}\"><description/><image path=\"{}\"/><typeDescriptor><type name=\"Optional\"/></typeDescriptor></plugin>", name(at))
        });
        let xml = format!("<config><requiredInstallFiles><file source=\"Oak.esp\"/></requiredInstallFiles><installSteps><installStep name=\"a\"><optionalFileGroups><group name=\"b\" type=\"SelectAny\"><plugins>{}</plugins></group></optionalFileGroups></installStep></installSteps></config>", options.collect::<String>());
        let mut files = vec![("fomod/ModuleConfig.xml".to_owned(), xml.into_bytes())];
        files.extend((0..COUNT).map(|at| (name(at), picture(at))));
        files.push(("Oak.esp".into(), b"plugin".into()));
        let mut writer = ArchiveWriter::new(File::create(path).unwrap()).unwrap();
        writer.set_content_methods(vec![Lzma2Options::from_level(1).into()]);
        let entries = files.iter().map(|(name, _)| ArchiveEntry::new_file(name));
        let bodies = files.iter().map(|(_, body)| SourceReader::new(&body[..]));
        writer
            .push_archive_entries(entries.collect(), bodies.collect())
            .unwrap();
        writer.finish().unwrap();
        Package::open(path, |_| true).unwrap()
    }

    #[test]
    fn all_pictures_are_read_at_once() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("Oak.7z");
        let package = pack(&path);
        let get = |at: usize| package.image(&name(at), || true).unwrap();
        thread::scope(|scope| {
            for at in [COUNT - 1, 3, 3, 0] {
                scope.spawn(move || assert!(get(at).bytes == picture(at)));
            }
        });
        // The first time read them all, so nobody needs the archive again.
        let inner = &package.pictures.as_ref().unwrap().0;
        while !super::lock(&inner.state).over {
            thread::yield_now();
        }
        std::fs::remove_file(&path).unwrap();
        for at in 0..COUNT {
            assert!(get(at).bytes == picture(at));
        }
        for bad in ["Oak.esp", "fomod/ModuleConfig.xml", "fomod/40.png"] {
            let failure = package.image(bad, || true).err().unwrap();
            assert_eq!(failure.code, "NO_IMAGE");
        }
        let folder = super::lock(&inner.state)
            .folder
            .as_ref()
            .unwrap()
            .1
            .path()
            .to_owned();
        drop(package);
        assert!(!folder.exists());
    }

    #[test]
    fn an_installer_that_closes_ends_the_reading() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("Oak.7z");
        let package = pack(&path);
        let last = name(COUNT - 1);
        let mut store = Store::open(&dir.path().join("local.db")).unwrap();
        let inner = package.pictures.as_ref().unwrap().0.clone();
        let ended = || {
            while Arc::strong_count(&inner) > 2 {
                thread::yield_now();
            }
            let state = super::lock(&inner.state);
            assert!(state.reads.is_none());
            assert!(!state.over, "it went on to the end");
        };
        super::lock(&inner.state).held = true;
        // One who waits keeps the others waiting only until the installer closes.
        let closed = package.image(&last, || {
            package.stop_pictures();
            true
        });
        assert_eq!(closed.err().unwrap().code, "CANCELLED");
        ended();
        // If only one of them gives up, the reading goes on.
        let gone = package.image(&last, || false);
        assert_eq!(gone.err().unwrap().code, "CANCELLED");
        // The import does not wait for them.
        let details = Metadata {
            name: "Oak".into(),
            version: "1".into(),
            category: String::new(),
            author: String::new(),
        };
        let done = store.import_package(&package, details, &[], None, |_| true);
        assert!(!done.unwrap().already_imported);
        ended();
        super::lock(&inner.state).held = false;
        // It starts again if somebody opens the installer again.
        let again = package.image(&last, || true).unwrap();
        assert!(again.bytes == picture(COUNT - 1));
    }

    #[test]
    fn a_damaged_archive_still_gives_an_answer() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("Oak.7z");
        let package = pack(&path);
        std::fs::write(&path, "gone").unwrap();
        for _ in 0..2 {
            let failure = package.image(&name(0), || true).err().unwrap();
            assert_eq!(failure.code, "NO_IMAGE");
        }
    }
}
