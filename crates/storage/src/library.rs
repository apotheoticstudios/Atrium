use crate::{
    clashes, folders,
    installer::{Choice, Package},
    journal::{hand_over_folder, retry},
    logs, nexus, organize,
    place::has_left,
    preview::data_path,
    unpack::{
        self, kept,
        threads::{count, lock as held, unlock, Shared, FOLDER},
        Contents,
    },
    Failure, Result, Store,
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File, TryLockError},
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        Mutex,
    },
    thread,
    time::Duration,
};
use tempfile::TempDir;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Archive {
    pub filename: String,
    pub bytes: u64,
    pub expanded_bytes: u64,
    pub file_count: usize,
    pub digest: String,
    /// What was chosen in its installer. None if it has none.
    pub choices: Option<Vec<Choice>>,
    /// When it came into the library, in milliseconds since 1970, if anybody noted it.
    pub added: Option<i64>,
    pub nexus: Option<NexusFile>,
}
/// A file on Nexus Mods, by the numbers that it has there.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NexusFile {
    pub mod_id: u32,
    pub file_id: u32,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metadata {
    pub name: String,
    pub version: String,
    pub category: String,
    pub author: String,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub variant_id: String,
    pub already_imported: bool,
    /// The library had lost or damaged files of this archive and has them again.
    pub repaired: bool,
    /// What to tell the user about how the files were chosen.
    pub notes: Vec<String>,
}
#[derive(Clone, Serialize)]
pub struct Progress {
    pub stage: &'static str,
    pub done: u64,
    /// 0 if unknown.
    pub total: u64,
    /// Whether answering false still stops the operation and leaves everything as it was.
    pub cancellable: bool,
}
#[derive(Debug, Serialize)]
pub struct LibraryFile {
    pub path: String,
    pub bytes: u64,
    pub digest: String,
}
impl From<std::io::Error> for Failure {
    fn from(error: std::io::Error) -> Self {
        logs::error(format!("Files: {error}"));
        if error.kind() == ErrorKind::StorageFull {
            return crate::DISK_FULL;
        }
        Self::new(
            "IO",
            "Could not read or write a file. Close other programs that use it, and check permissions and free space.",
        )
    }
}

/// How the ID of a version begins that is a program, such as SSEEdit. No profile ever has one.
pub(crate) const PROGRAM: &str = "tool-";
const LONGEST_VERSION: usize = 40;
impl Metadata {
    pub(super) fn validate(self) -> Result<Self> {
        let field = |s: String, n: usize, default: &str| -> Result<String> {
            let trimmed = s.trim();
            let value = if trimmed.is_empty() { default } else { trimmed };
            if value.is_empty() || value.chars().count() > n || value.chars().any(char::is_control)
            {
                return Err(Failure::new(
                    "INVALID_METADATA",
                    "Enter a mod name and version within the field limits.",
                ));
            }
            Ok(value.to_owned())
        };
        Ok(Self {
            name: field(self.name, 64, "")?,
            version: field(self.version, LONGEST_VERSION, "")?,
            author: field(self.author, 80, "Unknown")?,
            category: field(self.category, 40, "Other")?,
        })
    }
}
/// Names with the same key are the same mod.
pub(super) fn key(s: &str) -> String {
    s.nfkc().flat_map(char::to_lowercase).collect()
}

// No archive-controlled component is ever used to name a disk object.
pub(super) fn object(root: &Path, digest: &str, archive: bool) -> Result<PathBuf> {
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Failure::new(
            "INVALID_HASH",
            "The library index is damaged.",
        ));
    }
    Ok(if archive {
        root.join("archives").join(format!("{digest}.zip"))
    } else {
        root.join("blobs").join(digest)
    })
}
pub(super) const EXTENSIONS: [&str; 3] = ["zip", "7z", "rar"];
/// The library's copy of an archive, and its extension.
pub(super) fn stored(root: &Path, digest: &str) -> Result<Option<(PathBuf, &'static str)>> {
    let path = object(root, digest, true)?;
    let mut copies = EXTENSIONS.map(|e| (path.with_extension(e), e)).into_iter();
    Ok(copies.find(|(path, _)| path.is_file()))
}
pub(super) fn directory(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    if !crate::preview::real_directory(dir) {
        return Err(Failure::new(
            "INVALID_LIBRARY",
            "The library must use local directories.",
        ));
    }
    Ok(())
}

/// Asked again and again while something waits, and dropped once that is over. Answers false if it
/// shall not wait any longer.
pub type Waiter = Box<dyn FnMut() -> bool>;
thread_local! {
    static PATIENCE: RefCell<Option<Rc<dyn Fn() -> Waiter>>> = const { RefCell::new(None) };
}
/// Whatever `work` does on this thread waits for the library if something else has it, where it
/// would fail otherwise.
pub fn patient<T>(waiter: impl Fn() -> Waiter + 'static, work: impl FnOnce() -> T) -> T {
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            PATIENCE.take();
        }
    }
    PATIENCE.set(Some(Rc::new(waiter)));
    let _end = End;
    work()
}

// Serialize filesystem changes across app instances. Keep this lock until
// cleanup finishes, including when an operation returns early.
pub(super) fn lock(root: &Path) -> Result<File> {
    const BUSY: Failure = Failure::new(
        "LIBRARY_BUSY",
        "Another library operation is running. Try again shortly.",
    );
    if has_left(root) {
        return Err(BUSY);
    }
    directory(root)?;
    let guard = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("writer.lock"))?;
    let try_it = || match guard.try_lock() {
        Err(TryLockError::WouldBlock) => {
            go_first();
            Err(io::Error::from(ErrorKind::ResourceBusy))
        }
        done => Ok(done?),
    };
    // On a Mac, a program that is just being started shares the lock for a moment.
    let locked = || retry(try_it);
    let mut result = if let Some(patience) = PATIENCE.with_borrow(Clone::clone) {
        let mut waiter = patience();
        loop {
            match try_it() {
                Err(error) if error.kind() == ErrorKind::ResourceBusy && !has_left(root) => {
                    if !waiter() {
                        return Err(unpack::CANCELLED);
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                done => break done,
            }
        }
    } else {
        locked()
    };
    // A check that gives way can still have to finish reading a large file, and so can a mod.
    while result.is_err() && (SPARE.load(Relaxed) > 0 || BRIEF.load(Relaxed) > 0) {
        result = locked();
    }
    // The library can have moved while this waited.
    if result.is_err() || has_left(root) {
        return Err(BUSY);
    }
    for name in ["archives", "blobs", "staging"] {
        directory(&root.join(name))?
    }
    Ok(guard)
}

/// How many mods of collections have the lock.
static BRIEF: AtomicUsize = AtomicUsize::new(0);
/// Exists while the mod of a collection goes into the library. There can be hundreds in a row, so
/// that anything else would often fail. It waits for the end of one instead.
pub(super) struct Brief;
impl Brief {
    pub fn begin() -> Self {
        BRIEF.fetch_add(1, Relaxed);
        Self
    }
}
impl Drop for Brief {
    fn drop(&mut self) {
        BRIEF.fetch_sub(1, Relaxed);
    }
}

/// How many checks that give way have the lock.
static SPARE: AtomicUsize = AtomicUsize::new(0);
/// Whether anything else needed the library since the last of them began.
static WANTED: AtomicBool = AtomicBool::new(false);
/// Exists while such a check has the lock. Whoever needs the library waits for its end.
pub(super) struct Spare;
impl Spare {
    pub fn begin() -> Self {
        SPARE.fetch_add(1, Relaxed);
        WANTED.store(false, Relaxed);
        Self
    }
}
impl Drop for Spare {
    fn drop(&mut self) {
        SPARE.fetch_sub(1, Relaxed);
    }
}
/// Whether such a check may go on.
pub(super) fn is_idle() -> bool {
    !WANTED.load(Relaxed)
}
/// Ends such a check.
pub(super) fn go_first() {
    WANTED.store(true, Relaxed);
}

/// The lock for work that nobody waits for, unless anything else has it.
pub(super) fn spare_lock(root: &Path) -> Result<Option<File>> {
    directory(&root.join("staging"))?;
    let mut options = File::options();
    let guard = options.read(true).write(true).create(true).truncate(false);
    let guard = guard.open(root.join("writer.lock"))?;
    match guard.try_lock() {
        Ok(()) => Ok(Some(guard)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error.into()),
    }
}

/// The lock for an import, which waits for it until the user cancels. Another import only has it for
/// a moment, since most of its work is done before.
pub(super) fn wait(root: &Path, progress: &mut unpack::Report<'_>) -> Result<File> {
    loop {
        match lock(root) {
            Err(failure) if failure.code == "LIBRARY_BUSY" => {
                unpack::report(progress, "Waiting for the library", 0, 0)?;
                thread::sleep(Duration::from_millis(50));
            }
            locked => return locked,
        }
    }
}

/// A private folder for an import, which goes away when it is dropped.
pub(super) fn stage(root: &Path) -> Result<TempDir> {
    let mut stage = tempfile::Builder::new();
    Ok(stage.prefix("import-").tempdir_in(root.join("staging"))?)
}

// Before it changes the library, an import lists the file names of the objects it adds in
// its staging folder, and a removal lists the ones it deletes.
const OBJECTS: &str = "objects";
/// What a removal takes out of `Mods` and `Mod archives`.
const LINKS: &str = "links";
fn record(stage: &Path, names: &[String]) -> Result<()> {
    Ok(fs::write(stage.join(OBJECTS), names.join("\n"))?)
}

/// Cleans up after an operation that was stopped, which leaves its staging folder behind.
/// Only deletes objects listed there that no version uses. Opening the library does not
/// depend on any of this, so problems are logged and tried again on the next start.
pub(super) fn sweep(db: &Connection, root: &Path) {
    let log = |result: Result<()>| {
        if let Err(failure) = result {
            logs::error(format!("Library cleanup: {}", failure.message));
        }
    };
    let stages: Vec<_> = fs::read_dir(root.join("staging"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            ["import-", "profile-", "remove-", "loot-", kept::PREFIX]
                .iter()
                .any(|prefix| name.to_string_lossy().starts_with(prefix))
        })
        .collect();
    if stages.is_empty() {
        return;
    }
    // Another window may be using these, and it holds the lock for as long as it does. An open
    // archive has a lock of its own, since the user can take their time with an installer.
    let (open, stages): (Vec<_>, Vec<_>) = stages.into_iter().partition(|entry| {
        let name = entry.file_name();
        name.to_string_lossy().starts_with(kept::PREFIX)
    });
    for stage in open {
        if !kept::in_use(&stage.path()) {
            log(fs::remove_dir_all(stage.path()).map_err(Failure::from));
        }
    }
    if stages.is_empty() {
        return;
    }
    let _guard = match lock(root) {
        Ok(guard) => guard,
        Err(failure) => return log(Err(failure)),
    };
    // Undoing a deployment can need files of a version that no profile has any more.
    if let Err(failure) = crate::deployment::idle(db) {
        return log(Err(failure));
    }
    for stage in stages {
        log(discard(db, root, &stage.path()));
    }
}

/// Lists objects that nothing uses any more once the caller commits, and `links`, which are the
/// names for people that go with them.
pub(super) fn give_up(root: &Path, names: &[String], links: &str) -> Result<PathBuf> {
    let stage = tempfile::Builder::new()
        .prefix("remove-")
        .tempdir_in(root.join("staging"))?
        .keep();
    fs::write(stage.join(LINKS), links)?;
    record(&stage, names)?;
    Ok(stage)
}
/// Deletes them after that. No source ZIP or other user's file is ever a removal target. What was
/// removed is gone whatever happens here, and the next start finishes with a file that is locked now.
pub(super) fn clear(db: &Connection, root: &Path, stage: &Path) {
    if let Err(failure) = discard(db, root, stage) {
        logs::error(format!("Library cleanup: {}", failure.message));
    }
}

fn discard(db: &Connection, root: &Path, stage: &Path) -> Result<()> {
    // The archives of mods and of collections are in the same folder.
    let mut archives = db.prepare(
        "SELECT 1 FROM archives WHERE digest=?1 UNION ALL SELECT 1 FROM collections WHERE id=?1",
    )?;
    let mut files = db.prepare("SELECT 1 FROM variant_files WHERE digest=?1")?;
    let listed = fs::read_to_string(stage.join(OBJECTS)).unwrap_or_default();
    // As long as they are there, no space gets free.
    let links = fs::read_to_string(stage.join(LINKS)).unwrap_or_default();
    let mut locked = folders::drop_links(root, &links).err();
    for name in listed.lines() {
        let (digest, extension) = match name.split_once('.') {
            Some((digest, extension)) => (digest, Some(extension)),
            None => (name, None),
        };
        let archive = extension.is_some();
        // Being stopped can also cut the list short in the middle of a name.
        let Ok(mut path) = object(root, digest, archive) else {
            continue;
        };
        if let Some(extension) = extension {
            if !EXTENSIONS.contains(&extension) {
                continue;
            }
            path.set_extension(extension);
        }
        let used = if archive { &mut archives } else { &mut files };
        if used.exists([digest])? {
            continue;
        }
        match fs::remove_file(path) {
            Err(error) if error.kind() != ErrorKind::NotFound => locked = Some(error),
            _ => (),
        }
    }
    // Keep the list for another try if a file could not be deleted.
    match locked {
        Some(error) => Err(error.into()),
        None => Ok(fs::remove_dir_all(stage)?),
    }
}

const CHUNK: usize = 64 * 1024;
/// Whether an object has the contents that its name promises.
fn intact(path: &Path, digest: &str, bytes: u64, shared: &Shared) -> Result<bool> {
    let meta = path.symlink_metadata();
    if !meta.is_ok_and(|meta| meta.is_file() && meta.len() == bytes) {
        return Ok(false);
    }
    Ok(digest_of(path, shared)?.is_some_and(|found| found == digest))
}
/// What a file holds, or nothing if the drive cannot read all of it.
pub(super) fn digest_of(path: &Path, shared: &Shared) -> Result<Option<String>> {
    let Ok(mut file) = File::open(path) else {
        return Ok(None);
    };
    let mut hash = Sha256::new();
    let mut buf = [0; CHUNK];
    loop {
        shared.go_on()?;
        match file.read(&mut buf) {
            Ok(0) => return Ok(Some(unpack::hex(hash))),
            Ok(n) => {
                shared.add(n as u64);
                hash.update(&buf[..n]);
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => (),
            Err(_) => return Ok(None),
        }
    }
}

/// A version that the library does not have yet. Its files are in a staging folder, by digest.
pub(super) struct NewVersion {
    pub id: String,
    pub details: Metadata,
    /// Of the archive.
    pub digest: String,
    pub filename: String,
    pub bytes: u64,
    pub choices: Option<String>,
    pub files: Vec<NewFile>,
}
pub(super) struct NewFile {
    pub key: String,
    pub path: String,
    pub digest: String,
    pub bytes: u64,
    /// The library has this very file, which was looked at just now.
    pub there: bool,
}
impl NewVersion {
    /// Adds the version and moves its files from the second folder into the library, with a copy of
    /// the archive if there is one. The first folder notes what to clean up after a kill. Once the
    /// caller has committed, it has to keep what this returns.
    pub fn add(
        mut self,
        tx: &Transaction<'_>,
        root: &Path,
        (stage, from): (&Path, &Path),
        archive: Option<(PathBuf, PathBuf)>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<(String, Published)> {
        let (id, details) = (self.id, &mut self.details);
        let family = family(tx, details)?;
        tx.execute(
            "INSERT INTO variants(id,mod_id,name,version,category,author) VALUES(?1,?2,?3,?4,?5,?6)",
            params![id,family,details.name,details.version,details.category,details.author],
        )?;
        let expanded: u64 = self.files.iter().map(|file| file.bytes).sum();
        tx.execute(
            "INSERT INTO archives(variant_id,digest,filename,bytes,expanded_bytes,file_count,choices,added)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                id,
                self.digest,
                self.filename,
                self.bytes,
                expanded,
                self.files.len(),
                self.choices,
                crate::events::now()
            ],
        )?;
        let files = self.files.iter().filter(|file| !file.there);
        let files = files.map(|file| (&*file.digest, file.bytes));
        let mut moves = blobs(root, from, files)?;
        moves.extend(archive.map(|(from, to)| Staged {
            from,
            to,
            digest: &self.digest,
            bytes: self.bytes,
        }));
        let moves = Moves::new(moves, progress)?;
        let names = moves.new.iter().filter_map(|new| new.to.file_name());
        let names: Vec<_> = names.map(|n| n.to_string_lossy().into_owned()).collect();
        record(stage, &names)?;
        let mut published = Published::default();
        published.put(&moves, progress)?;
        let mut insert = tx.prepare(
            "INSERT INTO variant_files(variant_id,path_key,display_path,digest,bytes)
             VALUES(?1,?2,?3,?4,?5)",
        )?;
        for file in &self.files {
            insert.execute(params![id, file.key, file.path, file.digest, file.bytes])?;
        }
        unpack::report(progress, "Saving archive", 0, 1)?;
        unpack::announce(progress, "Saving archive", 1, 1);
        // The commit flushes the drive, and these with it.
        for folder in ["blobs", "archives"] {
            hand_over_folder(&root.join(folder))?;
        }
        Ok((id, published))
    }
}

/// A verified file in a staging folder, and its place in the library.
struct Staged<'a> {
    from: PathBuf,
    to: PathBuf,
    digest: &'a str,
    bytes: u64,
}
/// Unpacked files, each of them once.
fn blobs<'a>(
    root: &Path,
    stage: &Path,
    files: impl Iterator<Item = (&'a str, u64)>,
) -> Result<Vec<Staged<'a>>> {
    let files: BTreeMap<_, _> = files.collect();
    let staged = files.into_iter().map(|(digest, bytes)| {
        Ok(Staged {
            from: stage.join(digest),
            to: object(root, digest, false)?,
            digest,
            bytes,
        })
    });
    staged.collect()
}
struct Moves<'a> {
    new: Vec<Staged<'a>>,
    /// The library has something in their places already.
    there: Vec<Staged<'a>>,
}
impl<'a> Moves<'a> {
    fn new(files: Vec<Staged<'a>>, progress: &mut unpack::Report<'_>) -> Result<Self> {
        let found = Mutex::new(HashSet::new());
        let look = |_: &Shared, file: &Staged<'_>| {
            match file.to.symlink_metadata() {
                Ok(_) => drop(held(&found).insert(file.to.clone())),
                Err(error) if error.kind() == ErrorKind::NotFound => (),
                Err(error) => return Err(error.into()),
            }
            Ok(())
        };
        Shared::default().each(FOLDER, &files, look, "Indexing files", 0, progress)?;
        let found = unlock(found);
        let (there, new) = files.into_iter().partition(|file| found.contains(&file.to));
        Ok(Self { new, there })
    }
}

/// Puts unpacked files into the library where it lost or damaged those of a version that it has.
/// Returns whether it did.
pub(super) fn mend<'a>(
    root: &Path,
    stage: &Path,
    files: impl Iterator<Item = (&'a str, u64)>,
    progress: &mut unpack::Report<'_>,
) -> Result<bool> {
    let moves = Moves::new(blobs(root, stage, files)?, progress)?;
    let mut published = Published::default();
    let mended = published.put(&moves, progress)?;
    published.0.clear();
    Ok(mended)
}

/// Files that go away again unless they are kept.
#[derive(Default)]
pub(super) struct Published(Vec<PathBuf>);
impl Published {
    pub fn keep(mut self) {
        self.0.clear();
    }
    fn put_one(
        &mut self,
        from: PathBuf,
        to: PathBuf,
        archive: &unpack::Copied,
        progress: &mut unpack::Report<'_>,
    ) -> Result<bool> {
        let staged = Staged {
            from,
            to,
            digest: &archive.digest,
            bytes: archive.bytes,
        };
        self.put(&Moves::new(vec![staged], progress)?, progress)
    }
    /// Moves verified staged files into the library unless good copies are there already.
    /// Returns whether the library needed any.
    fn put(&mut self, moves: &Moves<'_>, progress: &mut unpack::Report<'_>) -> Result<bool> {
        let damaged = Mutex::new(Vec::new());
        if !moves.there.is_empty() {
            let check = |shared: &Shared, file: &Staged<'_>| {
                if !intact(&file.to, file.digest, file.bytes, shared)? {
                    held(&damaged).push((file.from.clone(), file.to.clone()));
                }
                Ok(())
            };
            let total = moves.there.iter().map(|file| file.bytes).sum();
            let stage = "Verifying shared file";
            Shared::default().each(count(), &moves.there, check, stage, total, progress)?;
        }
        // Another version may use a damaged object, so a rollback must not take back its repair.
        let damaged = unlock(damaged);
        for (from, to) in &damaged {
            // Windows does not replace a read-only file, which a deployed one can be.
            retry(|| fs::remove_file(to))?;
            retry(|| fs::rename(from, to))?;
        }
        let published = Mutex::new(&mut self.0);
        let put = |shared: &Shared, file: &Staged<'_>| {
            retry(|| fs::rename(&file.from, &file.to))?;
            held(&published).push(file.to.clone());
            shared.add(1);
            Ok(())
        };
        let total = moves.new.len() as u64;
        Shared::default().each(FOLDER, &moves.new, put, "Indexing files", total, progress)?;
        Ok(!damaged.is_empty() || !moves.new.is_empty())
    }
}
impl Drop for Published {
    fn drop(&mut self) {
        for path in &self.0 {
            if let Err(e) = retry(|| fs::remove_file(path)) {
                logs::error(format!("Import rollback: {e}"))
            }
        }
    }
}

/// Moves the staged archive of a collection into the library, and commits what the caller says
/// about it.
pub(super) fn keep_archive(
    tx: Transaction<'_>,
    root: &Path,
    stage: &Path,
    archive: &unpack::Copied,
    progress: &mut unpack::Report<'_>,
) -> Result<()> {
    let name = format!("{}.{}", archive.digest, archive.extension);
    let folder = root.join("archives");
    let dest = folder.join(&name);
    if !dest.try_exists()? {
        record(stage, &[name])?;
    }
    let mut published = Published::default();
    published.put_one(stage.join("archive"), dest, archive, progress)?;
    hand_over_folder(&folder)?;
    tx.commit()?;
    published.0.clear();
    Ok(())
}

/// A version that the library has already.
pub(super) struct Same {
    pub id: String,
    pub family: String,
    version: String,
}
impl Same {
    /// Atrium puts a number behind a version that a mod has already.
    fn is_version(&self, version: &str) -> bool {
        let plain = |version: &str| {
            let numbered = version.strip_suffix(')').and_then(|v| v.rsplit_once(" ("));
            let numbered = numbered.filter(|(_, n)| n.parse::<u32>().is_ok());
            key(numbered.map_or(version, |(version, _)| version))
        };
        plain(&self.version) == plain(version)
    }
}
/// The versions with exactly these files, the latest first. Nothing that is known to come from
/// another page on Nexus Mods, and nothing that programs wrote.
pub(super) fn with_files(
    db: &Connection,
    files: &[NewFile],
    page: Option<u32>,
) -> Result<Vec<Same>> {
    let mut find = db.prepare(
        "SELECT v.id,v.mod_id,v.version,a.filename FROM archives a
         JOIN variants v ON v.id=a.variant_id LEFT JOIN nexus_files n ON n.variant_id=v.id
         WHERE a.file_count=?1 AND a.expanded_bytes=?2 AND v.id NOT LIKE 'made-%'
         AND (?3 IS NULL OR n.mod_id IS NULL OR n.mod_id=?3) ORDER BY v.rowid DESC",
    )?;
    let bytes: u64 = files.iter().map(|file| file.bytes).sum();
    let mut rows = find.query(params![files.len(), bytes, page])?;
    let mut read = db.prepare("SELECT path_key,digest FROM variant_files WHERE variant_id=?1")?;
    let mut all = Vec::new();
    while let Some(row) = rows.next()? {
        let same = Same {
            id: row.get(0)?,
            family: row.get(1)?,
            version: row.get(2)?,
        };
        if crate::collections::is_change(&row.get::<_, String>(3)?) {
            continue;
        }
        let mut left: HashMap<&str, &str> = files.iter().map(|f| (&*f.key, &*f.digest)).collect();
        let mut own = read.query([&same.id])?;
        let mut fits = true;
        while let Some(file) = own.next()?.filter(|_| fits) {
            let (key, digest): (String, String) = (file.get(0)?, file.get(1)?);
            // Atrium used to import archives just as they are packed.
            let key = key.strip_prefix("data/").unwrap_or(&key);
            fits = left.remove(key) == Some(&*digest);
        }
        if fits && left.is_empty() {
            all.push(same);
        }
    }
    Ok(all)
}

/// The version, or one with a number behind it if the mod has it already.
pub(crate) fn free_version(db: &Connection, name: &str, version: &str) -> Result<String> {
    let sql = "SELECT 1 FROM variants WHERE name=?1 COLLATE NOCASE AND version=?2 COLLATE NOCASE";
    let mut taken = db.prepare(sql)?;
    let (mut free, mut n) = (version.to_owned(), 1);
    while taken.exists([name, &free])? {
        n += 1;
        free = format!("{version} ({n})");
    }
    Ok(free)
}

/// The mod that a new version belongs to, by its name. A version that the mod has already gets a
/// number behind it, so that nobody has to be asked.
pub(super) fn family(db: &Connection, details: &mut Metadata) -> Result<String> {
    let name_key = key(&details.name);
    let mut family = None;
    let mut versions = HashSet::new();
    let mut stmt = db.prepare("SELECT mod_id,name,version FROM variants")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let name: String = r.get(1)?;
        if key(&name) == name_key {
            versions.insert(key(&r.get::<_, String>(2)?));
            details.name = name;
            family = Some(r.get(0)?);
        }
    }
    if family.is_none() {
        if let Some(name) = organize::renamed(db, &details.name)? {
            details.name = name;
            return self::family(db, details);
        }
    }
    if versions.contains(&key(&details.version)) {
        let free = (2..).map(|n| {
            let end = format!(" ({n})");
            let start = details.version.chars().take(LONGEST_VERSION - end.len());
            start.collect::<String>() + &end
        });
        let mut free = free.filter(|version| !versions.contains(&key(version)));
        details.version = free.next().unwrap_or_default();
    }
    match family {
        Some(id) => Ok(id),
        None => Ok(db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?),
    }
}

impl Store {
    /// Where an operation keeps its files until they are complete.
    pub fn staging(&self) -> Result<PathBuf> {
        directory(&self.1)?;
        let staging = self.1.join("staging");
        directory(&staging)?;
        Ok(staging)
    }

    pub fn list_files(&self, id: &str) -> Result<Vec<LibraryFile>> {
        let mut stmt = self.0.prepare(
            "SELECT display_path,bytes,digest FROM variant_files
             WHERE variant_id=?1 ORDER BY path_key",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok(LibraryFile {
                path: r.get(0)?,
                bytes: r.get(1)?,
                digest: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Imports an archive with what its installer suggests.
    pub fn import_zip(
        &mut self,
        source: &Path,
        details: Metadata,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        let _guard = lock(&self.1)?;
        self.record_import(source, None, details, None, None, &mut progress)
    }

    /// Imports an archive that was looked into, with these choices in its installer. One that is
    /// in the library already becomes another version of the mod, unless it has the same files.
    pub fn import_package(
        &mut self,
        package: &Package,
        details: Metadata,
        choices: &[Choice],
        profile: Option<&str>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        // Nobody chooses any more, and the import can use the threads.
        package.stop_pictures();
        let _guard = wait(&self.1, &mut progress)?;
        let choices = Some(choices);
        self.record_import(
            &package.path,
            Some(package),
            details,
            choices,
            profile,
            &mut progress,
        )
    }

    fn record_import(
        &mut self,
        source: &Path,
        package: Option<&Package>,
        details: Metadata,
        choices: Option<&[Choice]>,
        profile: Option<&str>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        let label = format!("{} {}", details.name.trim(), details.version.trim());
        let mut event = self.2.begin("import", &label, None);
        let file = package.map(|package| package.filename.clone().into());
        event.detail(
            "archive",
            file.or(source.file_name().map(|n| n.to_string_lossy())),
        );
        let result = self.install(source, package, details, choices, profile, progress);
        if let Ok(done) = &result {
            event.detail("variantId", done.variant_id.as_str());
            event.detail("known", done.already_imported);
            event.detail("repaired", done.repaired);
        }
        event.end(result)
    }

    /// For callers that hold the library lock.
    pub(super) fn install(
        &mut self,
        source: &Path,
        package: Option<&Package>,
        details: Metadata,
        choices: Option<&[Choice]>,
        profile: Option<&str>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        let details = details.validate()?;
        let root = &self.1;
        let stage = stage(root)?;
        let staged = stage.path().join("archive");
        let stored = package.is_some_and(|package| package.stored);
        if let Some(package) = package {
            package.importing();
        }
        let opened;
        let (package, contents) = if let (true, Some(package)) = (stored, package) {
            (package, package.contents(source, stage.path(), progress)?)
        } else {
            match package {
                Some(package) => {
                    if !package.give_copy(&staged) {
                        let known = package.archive.known();
                        let copy = unpack::copy_archive(source, Some(&staged), known, progress)?;
                        if package.archive.digest != copy.digest {
                            return Err(unpack::CHANGED);
                        }
                    }
                    (package, package.contents(&staged, stage.path(), progress)?)
                }
                None => {
                    let copy = unpack::copy_archive(source, Some(&staged), None, progress)?;
                    let (files, contents) = unpack::open(&staged, stage.path(), progress)?;
                    let inside = Some(stage.path());
                    let read = Package::read(source, copy, files, contents, inside, progress)?;
                    opened = read.0;
                    (&opened, read.1)
                }
            }
        };
        let archive = &package.archive;
        let digest = &archive.digest;
        let plan = self.plan(package, profile, choices.unwrap_or_default())?;
        let asks = package.kind != "plain";

        // One archive can be here several times, each with other files.
        let mut hash = Sha256::new();
        for (key, (_, at)) in &plan.files {
            hash.update(format!("{key}\n{}\n", package.files.list[*at].key));
        }
        let mut id = format!("zip-{digest}");
        let mut special = format!("{id}-{}", &unpack::hex(hash)[..16]);
        // Atrium used to import archives just as they are packed.
        let old = self.list_files(&id)?.into_iter();
        let old: HashSet<_> = old.filter_map(|f| Some(data_path(&f.path)?.1)).collect();
        if package.program.is_some() {
            id = format!("{PROGRAM}{digest}");
            special = id.clone();
        } else if asks || !(old.is_empty() || plan.files.keys().all(|key| old.contains(key))) {
            id = special.clone();
        }
        let query = "SELECT id FROM variants WHERE id IN (?1,?2)";
        let mut known: Option<String> = self
            .0
            .query_row(query, [&id, &special], |r| r.get(0))
            .optional()?;
        // What an installer suggests changes with the profile. Nobody asked for another version.
        if known.is_none() && asks && choices.is_none() {
            known = self
                .0
                .query_row(
                    "SELECT variant_id FROM archives WHERE digest=?1 AND choices IS NOT NULL",
                    [digest],
                    |r| r.get(0),
                )
                .optional()?;
        }
        // Only now, since a known archive has to repair the library whatever its installer wants.
        let blocking = plan.problems.iter().find(|problem| problem.blocking);
        if let (None, Some(problem)) = (&known, blocking) {
            return Err(Failure {
                code: "INSTALLER",
                message: problem.message.clone().into(),
            });
        }
        let notes = plan.problems.into_iter().map(|p| p.message).collect();
        let archived = object(root, digest, true)?.with_extension(archive.extension);
        // The library's own copy has another name.
        let named = source.with_file_name(&package.filename);
        if let Some(variant_id) = known {
            nexus::remember(&self.0, &variant_id, &named, None)?;
            let all = package.files.list.len();
            let mut repaired = self.repair(digest, &contents, all, stage.path(), progress)?;
            drop(contents);
            if !stored {
                let mut published = Published::default();
                repaired |= published.put_one(staged, archived, archive, progress)?;
                published.0.clear();
            }
            return Ok(ImportResult {
                variant_id,
                already_imported: true,
                repaired,
                notes,
            });
        }

        let wanted: BTreeSet<_> = plan.files.values().map(|(_, at)| *at).collect();
        let ready = contents.ready(&wanted, stage.path(), progress)?;
        let bytes = |at: &usize| package.files.list[*at].bytes;
        let choices = asks.then(|| serde_json::json!(plan.choices).to_string());
        let files = plan.files.into_iter();
        let files: Vec<_> = files
            .map(|(key, (path, at))| NewFile {
                key,
                path,
                digest: ready.digests[&at].clone(),
                bytes: bytes(&at),
                there: false,
            })
            .collect();
        let website = package.info.website.as_deref();
        if package.program.is_none() && !crate::collections::is_change(&package.filename) {
            // The same mod from another archive.
            let page = nexus::named(&named, website).map(|origin| origin.mod_id);
            let same = with_files(&self.0, &files, page)?;
            if let Some(same) = same.into_iter().find(|v| v.is_version(&details.version)) {
                let list = files.iter().map(|file| (&*file.digest, file.bytes));
                let repaired = mend(root, &ready.dir, list, progress)?;
                nexus::remember(&self.0, &same.id, &named, website)?;
                return Ok(ImportResult {
                    variant_id: same.id,
                    already_imported: true,
                    repaired,
                    notes,
                });
            }
        }
        let new = NewVersion {
            id,
            details,
            digest: digest.clone(),
            filename: package.filename.clone(),
            bytes: archive.bytes,
            choices,
            files,
        };
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let copy = (!stored).then_some((staged, archived));
        let (id, published) = new.add(&tx, root, (stage.path(), &ready.dir), copy, progress)?;
        nexus::remember(&tx, &id, &named, website)?;
        tx.commit()?;
        published.keep();
        Ok(ImportResult {
            variant_id: id,
            already_imported: false,
            repaired: false,
            notes,
        })
    }

    /// Checks every file that the library has from an archive, and unpacks them again if one is
    /// missing or damaged.
    fn repair(
        &self,
        archive: &str,
        contents: &Contents,
        all: usize,
        stage: &Path,
        progress: &mut unpack::Report<'_>,
    ) -> Result<bool> {
        let mut query = self.0.prepare(
            "SELECT DISTINCT f.digest,f.bytes FROM archives a
             JOIN variant_files f ON f.variant_id=a.variant_id WHERE a.digest=?1",
        )?;
        let files = query.query_map([archive], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let files: HashMap<String, u64> = files.collect::<rusqlite::Result<_>>()?;
        let root = &self.1;
        let total = files.values().sum();
        let damaged = AtomicBool::new(false);
        let check = |shared: &Shared, (digest, bytes): &(&String, &u64)| {
            let blob = object(root, digest, false)?;
            if !damaged.load(Relaxed) && !intact(&blob, digest, **bytes, shared)? {
                damaged.store(true, Relaxed);
            }
            Ok(())
        };
        let list: Vec<_> = files.iter().collect();
        Shared::default().each(
            count(),
            &list,
            check,
            "Checking library files",
            total,
            progress,
        )?;
        let damaged = damaged.into_inner();
        if damaged {
            let digests = contents.extract(&(0..all).collect(), stage, progress)?;
            let found = digests.values().map(|digest| &**digest);
            let found = found.filter_map(|digest| Some((digest, *files.get(digest)?)));
            mend(root, stage, found, progress)?;
        }
        Ok(damaged)
    }

    /// Unpacks the given files again if they are missing or damaged, and an archive has them. A tool
    /// that writes to a deployed file also changes the library, because both are one file. The file
    /// in the game keeps what the tool wrote. For callers that hold the library lock. Returns
    /// whether anything was repaired.
    pub(super) fn heal(
        &self,
        digests: &[String],
        progress: &mut unpack::Report<'_>,
    ) -> Result<bool> {
        let mut find = self.0.prepare(
            "SELECT a.digest FROM variant_files f JOIN archives a USING(variant_id) WHERE f.digest=?1",
        )?;
        let (mut tried, mut healed) = (HashSet::new(), false);
        for digest in digests {
            let blob = object(&self.1, digest, false)?;
            let archives = find.query_map([digest], |r| r.get(0))?;
            for archive in archives.collect::<rusqlite::Result<BTreeSet<String>>>()? {
                if crate::preview::digest(&blob).as_ref() == Some(digest) {
                    break;
                }
                let Some((path, _)) = stored(&self.1, &archive)? else {
                    continue;
                };
                if !tried.insert(archive.clone()) {
                    continue;
                }
                let stage = stage(&self.1)?;
                let result =
                    unpack::open(&path, stage.path(), progress).and_then(|(files, contents)| {
                        self.repair(&archive, &contents, files.len(), stage.path(), progress)
                    });
                match result {
                    Err(failure) if failure.code == "CANCELLED" => return Err(failure),
                    // The caller still finds the damage, and says what to do.
                    Err(failure) => logs::error(format!("Repair: {}", failure.message)),
                    Ok(repaired) => healed |= repaired,
                }
            }
        }
        if healed {
            if let Err(failure) = self.follow_repair(digests) {
                logs::error(format!("Folders with names: {}", failure.message));
            }
        }
        Ok(healed)
    }

    /// Remembers where the ZIP of a version came from, unless that is known already.
    pub fn set_nexus_file(&mut self, id: &str, file: NexusFile) -> Result<()> {
        nexus::link(&self.0, id, file.mod_id, Some(file.file_id))
    }

    pub fn remove_version(&mut self, id: &str) -> Result<()> {
        self.remove(id, lock)
    }
    /// For callers that hold the library lock.
    pub(crate) fn remove_now(&mut self, id: &str) -> Result<()> {
        self.remove(id, |_| Ok(()))
    }
    fn remove<L>(&mut self, id: &str, lock: impl Fn(&Path) -> Result<L>) -> Result<()> {
        let sql = "SELECT name||' '||version FROM variants WHERE id=?1";
        let label: Option<String> = self.0.query_row(sql, [id], |r| r.get(0)).optional()?;
        let mut event = self.2.begin("remove", label.as_deref().unwrap_or(id), None);
        event.detail("variantId", id);
        let guard = lock(&self.1);
        let result = guard.and_then(|_guard| self.delete_version(id));
        event.end(result)
    }
    fn delete_version(&mut self, id: &str) -> Result<()> {
        // Other versions have some of these files too. If something wrote to one, this can be the last
        // archive with the original. Reading all of them would take minutes.
        let shared = {
            let sql = "SELECT DISTINCT f.digest,f.bytes,a.added FROM variant_files f
                JOIN archives a USING(variant_id) WHERE f.variant_id=?1 AND EXISTS(
                    SELECT 1 FROM variant_files o WHERE o.digest=f.digest AND o.variant_id<>?1)";
            let mut find = self.0.prepare(sql)?;
            let mut rows = find.query([id])?;
            let mut shared = Vec::new();
            while let Some(r) = rows.next()? {
                let digest: String = r.get(0)?;
                let blob = object(&self.1, &digest, false)?;
                if !blob.exists() || folders::is_touched(&blob, r.get(1)?, r.get(2)?) {
                    shared.push(digest);
                }
            }
            shared
        };
        self.heal(&shared, &mut |_| true)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Undoing a deployment can need files of a version that no profile has any more.
        crate::deployment::idle(&tx)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM profile_mods WHERE variant_id=?1)",
            [id],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(Failure::new(
                "IN_USE",
                "Remove this version from every profile and save before deleting it.",
            ));
        }
        let digest = tx
            .query_row(
                "SELECT digest FROM archives WHERE variant_id=?1",
                [id],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .ok_or_else(|| {
                Failure::new("MISSING_VERSION", "This version is no longer available.")
            })?;
        let mut names = EXTENSIONS.map(|e| format!("{digest}.{e}")).to_vec();
        {
            let mut q = tx.prepare(
                "SELECT f.digest FROM
                 (SELECT DISTINCT digest FROM variant_files WHERE variant_id=?1) f
                 WHERE NOT EXISTS(
                     SELECT 1 FROM variant_files other
                     WHERE other.digest=f.digest AND other.variant_id<>?1
                 )",
            )?;
            for item in q.query_map([id], |r| r.get(0))? {
                names.push(item?)
            }
        }
        let links = folders::links_of(&tx, &self.1, id)?;
        tx.execute("DELETE FROM variants WHERE id=?1", [id])?;
        clashes::tidy(&tx)?;
        let stage = give_up(&self.1, &names, &links)?;
        tx.commit()?;
        clear(&self.0, &self.1, &stage);
        Ok(())
    }
}
