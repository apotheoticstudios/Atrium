//! Lists a whole folder from what its folders say about their files. No file is opened.
#[cfg(any(windows, test))]
mod entries;

use crate::{key, Failure, Result};
use std::{
    collections::{BTreeMap, HashSet},
    fmt::Display,
    fs, io,
    num::{NonZeroI64, NonZeroU128},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
        Condvar, Mutex, MutexGuard, PoisonError,
    },
    thread::{self, Thread},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Enough for about ten million files. A game with thousands of mods has under a million.
const MAX_MEMORY: usize = 1 << 30;
/// Bytes of a path below the listed folder. Skyrim cannot open more than 260 letters.
const MAX_PATH: usize = 1024;
/// A tenth of a second in steps of 100 nanoseconds. Clocks for files may tick only 64 times a
/// second, and two changes within a tick get the same time.
const FRESH: i64 = 1_000_000;

const NOT_A_FOLDER: Failure = Failure::new(
    "INVALID_FOLDER",
    "This is a link or not a folder. Choose the real folder.",
);
const TOO_MANY: Failure = Failure::new(
    "TOO_MANY_FILES",
    "This folder holds more files than Atrium can keep track of. Check that it is the game folder.",
);

/// What a folder held. All fields are open, so that a stored listing can be put together again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    /// The number of the drive. File numbers mean nothing on another one.
    pub drive: u64,
    pub numbers: Numbers,
    /// Whether the drive keeps the time of the last change of any kind. If not, a file that was
    /// changed and got its old date back looks untouched.
    pub change_times: bool,
    /// Files by the folder they are in, "" for the listed folder itself. Only folders with files.
    pub folders: BTreeMap<String, Vec<Entry>>,
    /// Where nobody looked. Nothing is known about files there.
    pub gaps: Vec<Gap>,
}

/// The kind of number that the drive gives a file. It stays when the file gets another name, and
/// a file that replaces another one has its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Numbers {
    /// None that last, as on FAT32, exFAT and some network drives.
    #[default]
    None,
    Bits64,
    Bits128,
}

/// One file. Times are in steps of 100 nanoseconds since 1601, as Windows counts them.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: Box<str>,
    pub size: u64,
    pub written: i64,
    /// When anything about the file last changed: contents, name, attributes or hard links. Unlike
    /// `written`, programs hardly ever set it. None if the drive does not tell, or if that was only
    /// a moment ago: the next change could get the same time.
    pub changed: Option<NonZeroI64>,
    pub number: Option<NonZeroU128>,
    /// A link to a file or folder, another reparse point, or a device. Never open one of these.
    pub link: bool,
}

/// A folder that could not be read to its end or a name that cannot be used, with the reason.
/// Without a reason, the caller left the folder out.
#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    pub path: String,
    pub error: Option<String>,
}

impl Listing {
    /// Every file with its path.
    pub fn files(&self) -> impl Iterator<Item = (String, &Entry)> {
        self.folders
            .iter()
            .flat_map(|(folder, files)| files.iter().map(|file| (join(folder, &file.name), file)))
    }

    /// Paths where this listing says nothing about files: gaps, and whatever links lead to.
    pub(crate) fn unseen(&self) -> Unseen {
        let mut paths: HashSet<_> = self.gaps.iter().map(|gap| key(&gap.path)).collect();
        for (folder, files) in &self.folders {
            let links = files.iter().filter(|file| file.link);
            paths.extend(links.map(|link| key(&join(folder, &link.name))));
        }
        Unseen(paths)
    }
}

pub(crate) struct Unseen(HashSet<String>);
impl Unseen {
    /// Whether the path or a folder above it is one of them.
    pub(crate) fn covers(&self, path: &str) -> bool {
        let path = key(path);
        let mut ends = path
            .match_indices('/')
            .map(|(end, _)| end)
            .chain([path.len()]);
        ends.any(|end| self.0.contains(&path[..end]))
    }
}

pub(crate) fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        [folder, "/", name].concat()
    }
}

/// Lists every file below `root`. `leave_out` gets the path of each folder, spelled as on disk, and
/// says whether to skip it. `report` hears about 20 times a second how many files were found, and
/// stops the listing with `false`.
///
/// Windows updates what a folder says about a file when the file is closed, and only for the name
/// under which it was opened. A change to a file that is still open, or through another hard link,
/// shows up later or not at all. Files can also change while the listing runs.
pub fn list(
    root: &Path,
    leave_out: impl Fn(&str) -> bool + Sync,
    report: impl FnMut(u64) -> bool,
) -> Result<Listing> {
    let threads = thread::available_parallelism().map_or(1, usize::from);
    walk(root, threads.min(8), MAX_MEMORY, leave_out, report)
}

fn walk(
    root: &Path,
    threads: usize,
    most: usize,
    leave_out: impl Fn(&str) -> bool + Sync,
    mut report: impl FnMut(u64) -> bool,
) -> Result<Listing> {
    // With a separator at the end, the system would follow a link before anybody sees it.
    let root: PathBuf = root.components().collect();
    let info = root.symlink_metadata().map_err(unreadable)?;
    if !info.is_dir() || describe(&info).link {
        return Err(NOT_A_FOLDER);
    }
    // Windows needs the complete form for long paths.
    let root = fs::canonicalize(&root).unwrap_or(root);
    let listing = examine(&root).map_err(unreadable)?;
    let walk = Walk {
        root,
        numbers: listing.numbers,
        leave_out,
        found: AtomicU64::new(0),
        limits: Limits {
            stop: AtomicBool::new(false),
            used: AtomicUsize::new(0),
            most,
        },
        work: Mutex::new(Work {
            open: vec![String::new()],
            busy: 0,
            listing,
        }),
        more: Condvar::new(),
        caller: thread::current(),
    };
    let wanted = thread::scope(|scope| {
        let start = |_| {
            thread::Builder::new()
                .spawn_scoped(scope, || walk.work())
                .ok()
        };
        if (0..threads).map_while(start).count() == 0 {
            walk.work();
        }
        loop {
            let done = walk.done();
            if !report(walk.found.load(Relaxed)) {
                walk.limits.stop.store(true, Relaxed);
                return false;
            }
            if done {
                return true;
            }
            thread::park_timeout(Duration::from_millis(50));
        }
    });
    if !wanted {
        return Err(Failure::new("CANCELLED", "Cancelled. Nothing was changed."));
    }
    if walk.limits.stop.load(Relaxed) {
        return Err(TOO_MANY);
    }
    let work = walk.work.into_inner();
    let mut listing = work.unwrap_or_else(PoisonError::into_inner).listing;
    // An empty listing would look as if every file were gone.
    if let Some(gap) = listing.gaps.iter().find(|gap| gap.path.is_empty()) {
        return Err(unreadable(gap.error.as_deref().unwrap_or_default()));
    }
    listing.gaps.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(listing)
}

fn unreadable(error: impl Display) -> Failure {
    Failure {
        code: "UNREADABLE_FOLDER",
        message: format!("Could not read the folder: {error}. Check that its drive is connected and that you may open it, then try again.").into(),
    }
}

/// What the threads share. Each one takes a folder that nobody has read yet.
struct Walk<F> {
    root: PathBuf,
    numbers: Numbers,
    leave_out: F,
    found: AtomicU64,
    limits: Limits,
    work: Mutex<Work>,
    /// Folders to read were added, or a thread is done with one.
    more: Condvar,
    caller: Thread,
}
struct Work {
    open: Vec<String>,
    /// How many folders are being read. Each can bring further ones.
    busy: usize,
    listing: Listing,
}

impl<F: Fn(&str) -> bool + Sync> Walk<F> {
    fn lock(&self) -> MutexGuard<'_, Work> {
        self.work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn done(&self) -> bool {
        let work = self.lock();
        self.limits.stop.load(Relaxed) || (work.busy == 0 && work.open.is_empty())
    }

    fn work(&self) {
        let mut buffer = Vec::new();
        while let Some(folder) = self.next() {
            let _busy = Busy(self);
            let content = self.read(folder, &mut buffer);
            self.keep(content);
        }
    }

    fn next(&self) -> Option<String> {
        let mut work = self.lock();
        loop {
            if self.limits.stop.load(Relaxed) {
                return None;
            }
            if let Some(folder) = work.open.pop() {
                work.busy += 1;
                return Some(folder);
            }
            if work.busy == 0 {
                return None;
            }
            work = self.more.wait(work).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn read(&self, folder: String, buffer: &mut Vec<u64>) -> Content<'_> {
        let mut path = self.root.clone();
        path.extend(folder.split('/').filter(|name| !name.is_empty()));
        let mut content = Content::new(folder, &self.limits);
        let start = now();
        if let Err(error) = read_folder(&path, self.numbers, buffer, &mut content) {
            // What was read until then still counts.
            content.gaps.push(Gap {
                path: content.path.clone(),
                error: Some(error.to_string()),
            });
        }
        let fresh = start - FRESH..=now();
        for file in &mut content.files {
            file.changed = file.changed.filter(|time| !fresh.contains(&time.get()));
        }
        content.files.sort_unstable_by(|a, b| a.name.cmp(&b.name));
        content.files.shrink_to_fit();
        let gaps = &mut content.gaps;
        content.folders.retain(|path| {
            let left_out = (self.leave_out)(path);
            if left_out {
                let path = path.clone();
                gaps.push(Gap { path, error: None });
            }
            !left_out
        });
        content
    }

    fn keep(&self, content: Content) {
        self.found.fetch_add(content.files.len() as u64, Relaxed);
        let mut work = self.lock();
        if !content.files.is_empty() {
            work.listing.folders.insert(content.path, content.files);
        }
        work.listing.gaps.extend(content.gaps);
        work.open.extend(content.folders);
    }
}

/// Counts a folder as read. If that panics, for example in `leave_out`, it also ends the listing,
/// because the others would wait forever.
struct Busy<'a, F: Fn(&str) -> bool + Sync>(&'a Walk<F>);
impl<F: Fn(&str) -> bool + Sync> Drop for Busy<'_, F> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.limits.stop.store(true, Relaxed);
        }
        self.0.lock().busy -= 1;
        self.0.more.notify_all();
        if self.0.done() {
            self.0.caller.unpark();
        }
    }
}

/// Ends the listing when the caller wants that, or when it takes too much memory.
struct Limits {
    stop: AtomicBool,
    used: AtomicUsize,
    most: usize,
}
impl Limits {
    /// Counts memory for one more entry, unless the listing has to end.
    fn take(&self, bytes: usize) -> io::Result<()> {
        if self.used.fetch_add(bytes, Relaxed) > self.most {
            self.stop.store(true, Relaxed);
        }
        if self.stop.load(Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }
}

/// What one folder holds.
struct Content<'a> {
    path: String,
    limits: &'a Limits,
    files: Vec<Entry>,
    folders: Vec<String>,
    gaps: Vec<Gap>,
}

impl<'a> Content<'a> {
    fn new(path: String, limits: &'a Limits) -> Self {
        Self {
            path,
            limits,
            files: Vec::new(),
            folders: Vec::new(),
            gaps: Vec::new(),
        }
    }

    /// Takes one entry. A name that is not valid Unicode comes as an error with the nearest text.
    fn add(
        &mut self,
        name: std::result::Result<String, String>,
        is_folder: bool,
        mut file: Entry,
    ) -> io::Result<()> {
        if matches!(name.as_deref(), Ok("." | "..")) {
            return Ok(());
        }
        // In a path, any other name could stand for another file.
        let usable =
            matches!(&name, Ok(name) if !name.is_empty() && !name.contains(['/', '\\', ':', '\0']));
        let name = name.unwrap_or_else(|name| name);
        let error = if !usable {
            Some("The name has characters that Atrium cannot use")
        } else if self.path.len() + name.len() > MAX_PATH {
            Some("The path is too long")
        } else {
            None
        };
        let is_file = error.is_none() && (!is_folder || file.link);
        let text = if is_file {
            name
        } else {
            join(&self.path, &name)
        };
        self.limits.take(size_of::<Entry>() + text.len())?;
        if is_file {
            file.name = text.into();
            self.files.push(file);
        } else if error.is_none() {
            self.folders.push(text);
        } else {
            let error = error.map(str::to_owned);
            self.gaps.push(Gap { path: text, error });
        }
        Ok(())
    }
}

/// Seconds since 1970 as the time of a file.
fn time(seconds: i64, nanoseconds: i64) -> i64 {
    seconds
        .saturating_add(11_644_473_600)
        .saturating_mul(10_000_000)
        .saturating_add(nanoseconds / 100)
}

fn now() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    time(now.as_secs() as i64, now.subsec_nanos().into())
}

/// The way that works everywhere. On Windows it knows neither numbers nor times of changes.
fn read_plain(path: &Path, content: &mut Content) -> io::Result<()> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name().into_string();
        let name = name.map_err(|name| name.to_string_lossy().into_owned());
        match entry.metadata() {
            Ok(info) => content.add(name, info.is_dir(), describe(&info))?,
            // Removed a moment ago.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

/// An entry that still needs its name.
#[cfg(unix)]
fn describe(info: &fs::Metadata) -> Entry {
    use std::os::unix::fs::MetadataExt;
    Entry {
        name: Box::default(),
        size: info.len(),
        written: time(info.mtime(), info.mtime_nsec()),
        changed: NonZeroI64::new(time(info.ctime(), info.ctime_nsec())),
        number: NonZeroU128::new(info.ino().into()),
        link: !info.is_file() && !info.is_dir(),
    }
}
#[cfg(windows)]
fn describe(info: &fs::Metadata) -> Entry {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    Entry {
        name: Box::default(),
        size: info.file_size(),
        written: info.last_write_time() as i64,
        changed: None,
        number: None,
        link: info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0,
    }
}

/// Finds out what the drive can say about files. Returns a listing without any.
/// shortcut: FAT drives on a Mac have no lasting numbers either, look at the file system if people
/// use Macs for more than development.
#[cfg(unix)]
fn examine(root: &Path) -> io::Result<Listing> {
    use std::os::unix::fs::MetadataExt;
    Ok(Listing {
        drive: root.metadata()?.dev(),
        numbers: Numbers::Bits64,
        change_times: true,
        ..Listing::default()
    })
}
#[cfg(unix)]
fn read_folder(path: &Path, _: Numbers, _: &mut Vec<u64>, content: &mut Content) -> io::Result<()> {
    read_plain(path, content)
}

#[cfg(windows)]
use detailed::{examine, read_folder};

/// The quick way on Windows: one call returns all facts about hundreds of files.
#[cfg(windows)]
mod detailed {
    use super::{
        entries::{unpack, BITS128, BITS64},
        fs, io, read_plain, Content, Listing, Numbers, Path,
    };
    use std::mem::offset_of;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES},
        Storage::FileSystem::{
            FileBasicInfo, FileIdBothDirectoryInfo, FileIdExtdDirectoryInfo, FileIdInfo,
            GetFileInformationByHandleEx, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_ID_EXTD_DIR_INFO,
            FILE_ID_INFO, FILE_LIST_DIRECTORY,
        },
    };

    /// In units of eight bytes, because Windows wants the entries to begin at a multiple of that.
    const BUFFER: usize = 64 * 1024 / 8;

    /// The numbers used here and in entries.rs fit the real structures.
    macro_rules! check {
        ($entry:ident, $shape:ident) => {
            const _: () = assert!(
                offset_of!($entry, LastWriteTime) == 24
                    && offset_of!($entry, ChangeTime) == 32
                    && offset_of!($entry, EndOfFile) == 40
                    && offset_of!($entry, FileAttributes) == 56
                    && offset_of!($entry, FileNameLength) == 60
                    && offset_of!($entry, FileId) == $shape.number.start
                    && offset_of!($entry, FileName) == $shape.name
            );
        };
    }
    check!(FILE_ID_EXTD_DIR_INFO, BITS128);
    check!(FILE_ID_BOTH_DIR_INFO, BITS64);
    const _: () = assert!(
        size_of::<FILE_ID_INFO>() == 24
            && offset_of!(FILE_ID_INFO, VolumeSerialNumber) == 0
            && size_of::<FILE_BASIC_INFO>() == 40
            && offset_of!(FILE_BASIC_INFO, ChangeTime) == 24
    );

    pub(super) fn examine(root: &Path) -> io::Result<Listing> {
        let mut listing = Listing::default();
        let folder = open(root)?;
        // FILE_ID_INFO begins with the number of the drive. Drives without lasting numbers, such
        // as exFAT, do not have it.
        let mut id = [0; 3];
        if !fill(&folder, FileIdInfo, &mut id).unwrap_or(false) {
            return Ok(listing);
        }
        for (numbers, class) in [
            (Numbers::Bits128, FileIdExtdDirectoryInfo),
            (Numbers::Bits64, FileIdBothDirectoryInfo),
        ] {
            // Every answer moves on in the folder, so this needs its own handle.
            if fill(&open(root)?, class, &mut vec![0; BUFFER]).is_ok() {
                // The fourth number of FILE_BASIC_INFO is the time of the last change.
                let mut basic = [0; 5];
                listing.change_times =
                    fill(&folder, FileBasicInfo, &mut basic).is_ok() && basic[3] != 0;
                listing.drive = id[0];
                listing.numbers = numbers;
                break;
            }
        }
        Ok(listing)
    }

    pub(super) fn read_folder(
        path: &Path,
        numbers: Numbers,
        buffer: &mut Vec<u64>,
        content: &mut Content,
    ) -> io::Result<()> {
        let (class, shape) = match numbers {
            Numbers::Bits128 => (FileIdExtdDirectoryInfo, &BITS128),
            Numbers::Bits64 => (FileIdBothDirectoryInfo, &BITS64),
            Numbers::None => return read_plain(path, content),
        };
        let folder = open(path)?;
        buffer.resize(BUFFER, 0);
        while fill(&folder, class, buffer)? {
            // SAFETY: All of the buffer has a value, and nothing writes to it meanwhile.
            let bytes = unsafe {
                std::slice::from_raw_parts(buffer.as_ptr().cast(), size_of_val(buffer.as_slice()))
            };
            unpack(bytes, shape, content)?;
        }
        Ok(())
    }

    /// Opens a folder to list it. If a link took its place, that opens the link itself.
    fn open(path: &Path) -> io::Result<fs::File> {
        fs::File::options()
            .access_mode(FILE_LIST_DIRECTORY)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    /// Asks Windows about a folder. `false` after its last entry.
    fn fill(folder: &fs::File, class: i32, buffer: &mut [u64]) -> io::Result<bool> {
        // SAFETY: Windows writes no more than the given number of bytes.
        let filled = unsafe {
            GetFileInformationByHandleEx(
                folder.as_raw_handle(),
                class,
                buffer.as_mut_ptr().cast(),
                size_of_val(buffer) as u32,
            )
        };
        if filled != 0 {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error().map(|code| code as u32) {
            // An empty drive has not even the entries for itself and the folder above.
            Some(ERROR_NO_MORE_FILES | ERROR_FILE_NOT_FOUND) => Ok(false),
            _ => Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    pub(super) fn unlimited() -> Limits {
        Limits {
            stop: AtomicBool::new(false),
            used: AtomicUsize::new(0),
            most: MAX_MEMORY,
        }
    }

    fn lab() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for folder in 0..40 {
            let folder = dir.path().join(format!("{}/{folder}", folder % 7));
            fs::create_dir_all(&folder).unwrap();
            for file in 0..5 {
                fs::write(folder.join(format!("a file with number {file}")), "").unwrap();
            }
        }
        thread::sleep(Duration::from_millis(150));
        dir
    }

    #[test]
    fn the_number_of_threads_makes_no_difference() {
        let lab = lab();
        let with = |threads| {
            let mut told = 0;
            let report = |found| {
                assert!(found >= told);
                told = found;
                true
            };
            let listing = walk(lab.path(), threads, MAX_MEMORY, |_| false, report).unwrap();
            assert_eq!((told, listing.files().count()), (200, 200));
            listing
        };
        let one = with(1);
        assert!([0, 2, 8, 32]
            .into_iter()
            .all(|threads| with(threads) == one));
    }

    #[test]
    fn memory_has_a_limit() {
        let lab = lab();
        let with = |most| walk(lab.path(), 4, most, |_| false, |_| true);
        assert_eq!(with(10_000).unwrap_err().code, "TOO_MANY_FILES");
        assert!(with(30_000).is_ok());
    }

    #[test]
    fn a_panic_of_the_caller_is_not_waited_for() {
        let lab = lab();
        for threads in [1, 4] {
            let leave_out = |path: &str| {
                assert!(!path.contains('/'), "expected in this test");
                false
            };
            let walk = || walk(lab.path(), threads, MAX_MEMORY, leave_out, |_| true);
            assert!(catch_unwind(AssertUnwindSafe(walk)).is_err());
        }
    }

    #[test]
    fn a_change_a_moment_ago_is_not_settled() {
        let lab = lab();
        let mut tries = (0..20).map(|_| {
            fs::write(lab.path().join("new"), "").unwrap();
            list(lab.path(), |_| false, |_| true).unwrap()
        });
        // A busy computer can take too long for one try.
        let listing = tries
            .find(|listing| listing.folders[""][0].changed.is_none())
            .unwrap();
        assert!(listing
            .files()
            .all(|(path, file)| file.changed.is_some() || path == "new"));
        // Nobody can tell whether it changed again, so it has to be read.
        let changes = crate::changes(&listing, &listing);
        assert_eq!((changes.list.len(), changes.unchanged), (1, 200));
        assert!(changes.list[0].read);
    }
}
