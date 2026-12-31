//! Archives are always unpacked into a fresh private directory. A member name is
//! catalogue metadata, never a destination passed to the OS.
pub(crate) mod kept;
mod pieces;
mod pool;
mod rar;
mod room;
mod seven;
#[cfg(test)]
mod tests;
pub(crate) mod threads;

use crate::{
    journal::{hand_over, retry},
    library::Progress,
    path_key::check_path,
    sums::{seen, Seen},
    Failure, Result,
};
use kept::Kept;
use md5::Md5;
use pool::{ARCHIVES, POOL};
pub(crate) use room::Room;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
        Arc, Mutex,
    },
};
use threads::{lock, unlock, Shared, Work};
use zip::{CompressionMethod, ZipArchive};

/// Protects the memory. Nothing limits the size of a mod but the space on the drive and `bomb`.
pub(crate) const MAX_ENTRIES: usize = 500_000;
const MAX_DIRECTORY: u64 = 256 << 20;
const CHUNK: usize = 128 * 1024;
/// A file up to this size is unpacked in memory first.
const SMALL: u64 = 1 << 20;

/// A file in an archive. Its number is its place in the list.
pub(crate) struct Member {
    pub key: String,
    pub path: String,
    pub bytes: u64,
}

pub(crate) fn hex(hash: impl Digest) -> String {
    use std::fmt::Write;
    let mut s = String::with_capacity(64);
    for b in hash.finalize() {
        write!(&mut s, "{b:02x}").unwrap();
    }
    s
}

const BAD: &str = "The archive is damaged or has a password. Download it again, or extract it and pack the files as a ZIP.";
pub(crate) fn damaged() -> Failure {
    Failure::new("BAD_ZIP", BAD)
}
const LINK: &str = "The archive has a link or special file here, which cannot be part of a mod. Extract it, and pack the files without this one as a ZIP.";
const NAME: &str = "The archive has a name here that does not work on Windows. Extract it, rename this file or folder, and pack the files as a ZIP.";
const TWICE: &str = "The archive has this name twice, and a mod can only have one of them. Extract it, keep the right one and pack the files as a ZIP.";
fn unsafe_file(name: &str, why: &'static str) -> Failure {
    // Escaped and cut short, since such a name can hold anything.
    let name: String = name.chars().take(200).collect();
    Failure::new("UNSAFE_ENTRY", why).about(format_args!("{name:?}"))
}
pub(crate) fn limit() -> Failure {
    Failure::new(
        "ZIP_LIMIT",
        "This archive has too many files, or claims to hold far more than it can. Nothing was installed.",
    )
}

/// Where the archive in this file starts. That is 0, except in a program that unpacks itself. Those
/// are a small program with an archive behind it. Atrium takes the archive and never runs them.
// shortcut: a ZIP in a program counts as none, since its positions can mean either file. Read them
// if somebody finds such a mod, there was none among 7,000 files of Nexus Mods.
fn embedded(file: &mut File) -> Result<u64> {
    const NOTHING: Failure = Failure::new(
        "PROGRAM",
        "This is a program without an archive that Atrium can read. Atrium never runs a download. If it is a tool, add it under Tools.",
    );
    let start = |file: &mut File, at: u64, most: u64| -> Result<Vec<u8>> {
        let mut found = Vec::new();
        file.seek(SeekFrom::Start(at))?;
        file.take(most).read_to_end(&mut found)?;
        Ok(found)
    };
    let number = |bytes: &[u8], at: usize| {
        let bytes = bytes.get(at..at + 4).ok_or(NOTHING)?;
        Ok::<_, Failure>(u32::from_le_bytes(bytes.try_into().unwrap()))
    };
    let head = start(file, 0, 4096)?;
    if !head.starts_with(b"MZ") {
        file.rewind()?;
        return Ok(0);
    }
    // The program ends where the last of its sections does.
    let at = number(&head, 0x3C)? as usize;
    let sections = number(&head, at.saturating_add(4))? >> 16;
    let table = at.saturating_add(24 + (number(&head, at.saturating_add(20))? & 0xFFFF) as usize);
    let mut end = 0;
    for section in 0..sections as usize {
        let section = table.saturating_add(section * 40);
        let place = number(&head, section.saturating_add(20))?;
        let size = number(&head, section.saturating_add(16))?;
        end = end.max(u64::from(place) + u64::from(size));
    }
    // 7-Zip puts a few settings in between.
    let after = start(file, end, 1 << 20)?;
    let archive = |at: &usize| {
        let after = &after[*at..];
        after.starts_with(seven::SIGNATURE) || after.starts_with(RAR)
    };
    let at = (0..after.len()).find(archive).ok_or(NOTHING)?;
    Ok(file.seek(SeekFrom::Start(end + at as u64))?)
}

const RAR: &[u8] = b"Rar!\x1A\x07";

/// The extension that belongs to the contents, whatever the file is called.
fn kind(start: &[u8]) -> Result<&'static str> {
    if start.starts_with(seven::SIGNATURE) {
        Ok("7z")
    } else if start.starts_with(b"PK") {
        Ok("zip")
    } else if start.starts_with(RAR) {
        Ok("rar")
    } else {
        Err(Failure::new(
            "NOT_ZIP",
            "This is not a ZIP, 7z, RAR or self-extracting EXE archive, or it is damaged. Choose another file or download it again.",
        ))
    }
}

/// Whether a file begins like an archive that Atrium can read. A program never does.
pub fn is_archive(path: &Path) -> Result<bool> {
    let mut start = Vec::new();
    File::open(path)?.take(8).read_to_end(&mut start)?;
    Ok(kind(&start).is_ok())
}

pub(crate) const CHANGED: Failure = Failure::new(
    "ARCHIVE_CHANGED",
    "This archive changed since you opened it. Open it again.",
);
pub(crate) const CANCELLED: Failure = Failure::new("CANCELLED", "Cancelled. Nothing was changed.");
pub(crate) type Report<'a> = dyn FnMut(Progress) -> bool + 'a;
pub(crate) fn report(f: &mut Report<'_>, stage: &'static str, done: u64, total: u64) -> Result<()> {
    let progress = Progress {
        stage,
        done,
        total,
        cancellable: true,
    };
    if f(progress) {
        Ok(())
    } else {
        Err(CANCELLED)
    }
}
/// For a part that has to finish once it has begun.
pub(crate) fn announce(f: &mut Report<'_>, stage: &'static str, done: u64, total: u64) {
    f(Progress {
        stage,
        done,
        total,
        cancellable: false,
    });
}

#[derive(Clone)]
pub(crate) struct Copied {
    pub digest: String,
    pub bytes: u64,
    pub extension: &'static str,
    /// What the file was like before it was read.
    pub seen: Option<Seen>,
}
impl Copied {
    /// The digest of the whole file, as long as it stays like this.
    pub fn known(&self) -> Option<Known<'_>> {
        Some((&self.digest, self.seen?))
    }
}
pub(crate) type Known<'a> = (&'a str, Seen);
/// Does the work for one of several archives. There are never more than five at once, and fewer on a
/// computer with little memory or few cores. The one with the lowest `turn` goes first, and gets
/// memory and threads before the others too.
pub fn several<T>(
    turn: u64,
    go_on: impl Fn() -> bool,
    work: impl FnOnce() -> Result<T>,
) -> Result<T> {
    crate::library::go_first();
    let go_on = || go_on().then_some(()).ok_or(CANCELLED);
    let _place = ARCHIVES.share(0, turn, go_on)?;
    threads::in_turn(turn, work)
}

/// Whether an archive is being unpacked right now.
pub(crate) fn is_busy() -> bool {
    ARCHIVES.is_used()
}

/// Reads an archive once, into `dest` if there is one. Of a program that unpacks itself, only the
/// archive counts. Does not compute the digest again if it is `known` for a file that looks the
/// same, before and after this.
pub(crate) fn copy_archive(
    source: &Path,
    dest: Option<&Path>,
    known: Option<Known<'_>>,
    f: &mut Report<'_>,
) -> Result<Copied> {
    let info = source.symlink_metadata().map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            Failure::new(
                "MISSING_ZIP",
                "This archive was moved or deleted. Choose it again.",
            )
        } else {
            error.into()
        }
    })?;
    if !info.is_file() {
        return Err(Failure::new(
            "NOT_ZIP",
            "Choose a ZIP, 7z, RAR or self-extracting EXE archive on this computer. Folders and links are unsupported.",
        ));
    }
    let like = |known: &Known<'_>, info: &fs::Metadata| {
        let time = info.modified();
        time.is_ok_and(|time| known.1 == (info.len(), time))
    };
    let known = known.filter(|known| like(known, &info));
    let seen = known.map(|known| known.1).or(seen(&info));
    let size = info.len();
    let stage = match dest {
        Some(_) => "Copying archive",
        None => "Checking archive",
    };
    let mut reader = File::open(source)?;
    let start = embedded(&mut reader)?;
    let known = known.filter(|_| start == 0);
    let size = size.saturating_sub(start);
    if size < 22 {
        return Err(damaged());
    }
    let mut extension = "";
    let folder = dest.and_then(Path::parent);
    let room = folder.map(|folder| Room::new(folder, size)).transpose()?;
    let mut out = dest.map(File::create_new).transpose()?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; CHUNK];
    let mut done = 0;
    loop {
        report(f, stage, done, size)?;
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if done == 0 {
            extension = kind(&buf[..n])?;
        }
        done += n as u64;
        if done > size {
            return Err(damaged());
        }
        match (&mut out, known) {
            (Some(out), _) => {
                out.write_all(&buf[..n])?;
                room.iter().for_each(|room| room.used(n as u64));
            }
            (None, Some(_)) => {
                done = size;
                break;
            }
            (None, None) => (),
        }
        if known.is_none() {
            hash.update(&buf[..n]);
        }
    }
    if done != size {
        return Err(damaged());
    }
    if known.is_some_and(|known| {
        !source
            .symlink_metadata()
            .is_ok_and(|info| like(&known, &info))
    }) {
        return Err(CHANGED);
    }
    if let Some(out) = out {
        out.sync_all()?;
    }
    Ok(Copied {
        digest: known.map_or_else(|| hex(hash), |known| known.0.to_owned()),
        bytes: size,
        extension,
        seen,
    })
}

/// The MD5 of a file, by which Nexus Mods and Vortex know it. Proves nothing about who made it.
pub(crate) fn md5(path: &Path, f: &mut Report<'_>) -> Result<String> {
    let mut file = File::open(path)?;
    let total = file.metadata()?.len();
    let (mut done, mut stopped) = (0, None);
    let mut input = Watched {
        input: &mut file,
        stage: "Checking archive",
        done: &mut done,
        total,
        report: f,
        stopped: &mut stopped,
    };
    match read_md5(&mut input) {
        Ok((md5, _)) => Ok(md5),
        Err(error) => Err(stopped.unwrap_or_else(|| error.into())),
    }
}
/// Also returns how much there was to read.
fn read_md5(input: &mut dyn Read) -> io::Result<(String, u64)> {
    let mut buf = vec![0; CHUNK];
    let mut hash = Md5::new();
    let mut done = 0;
    loop {
        match input.read(&mut buf)? {
            0 => return Ok((hex(hash), done)),
            n => {
                hash.update(&buf[..n]);
                done += n as u64;
            }
        }
    }
}

/// Copies the rest of a file unless somebody cancels that.
fn copy_all(from: &mut File, to: &mut File, f: &mut Report<'_>) -> Result<()> {
    let (total, mut done) = (from.metadata()?.len(), 0);
    let mut buf = vec![0; CHUNK];
    loop {
        report(f, "Copying archive", done, total)?;
        let n = from.read(&mut buf)?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n])?;
        done += n as u64;
    }
}

/// Other systems allow dots and spaces at the end of a name, which Windows leaves out.
pub(crate) fn without_ends(name: &str) -> String {
    let parts = name.split(['/', '\\']);
    let parts = parts.map(|part| part.trim_end_matches(['.', ' ']));
    parts.collect::<Vec<_>>().join("/")
}

/// Collects the names in an archive and refuses the ones that cannot be told apart or could
/// lead somewhere else.
#[derive(Default)]
struct Names {
    seen: HashSet<String>,
    files: Vec<Member>,
    folders: HashSet<String>,
    total: u64,
}
impl Names {
    fn add(&mut self, names: &[&str], folder: bool, bytes: u64) -> Result<()> {
        // Some programs begin every name with the folder that they pack.
        let plain = |name: &&str| {
            let name = name.strip_prefix("./").unwrap_or(name);
            check_path(name, folder).or_else(|| check_path(&without_ends(name), folder))
        };
        if folder && matches!(names[0], "." | "./") {
            return Ok(());
        }
        let found = names.iter().find_map(plain);
        let (path, key) = found.ok_or_else(|| unsafe_file(names[0], NAME))?;
        // Windows makes one folder of `Textures` and `textures`.
        if !self.seen.insert(key.clone()) && !(folder && self.folders.contains(&key)) {
            return Err(unsafe_file(names[0], TWICE));
        }
        if !folder {
            self.total = self.total.checked_add(bytes).ok_or_else(limit)?;
            self.files.push(Member { key, path, bytes });
        } else {
            self.folders.insert(key);
        }
        Ok(())
    }
    /// The files, and the keys of all folders that the archive lists.
    fn finish(self) -> Result<Listed> {
        if self.files.is_empty() {
            return Err(damaged());
        }
        let regular: HashSet<_> = self.files.iter().map(|file| file.key.as_str()).collect();
        for key in &self.seen {
            if key
                .match_indices('/')
                .any(|(i, _)| regular.contains(&key[..i]))
            {
                return Err(unsafe_file(key, TWICE));
            }
        }
        Ok((self.files, self.folders))
    }
}

/// Whether the packed size of something this large is too small to be true.
fn bomb(bytes: u64, packed: u64) -> bool {
    bytes > 16 * 1024 * 1024 && bytes > packed.saturating_mul(1000)
}

/// An open archive whose list of files is checked.
pub(crate) struct Contents {
    /// The size of each file.
    sizes: Vec<u64>,
    /// The keys of the folders that it lists. Many archives only list the files in them.
    pub folders: HashSet<String>,
    reader: Reader,
    /// All of its files, if somebody unpacked them already.
    pub kept: Option<Arc<Kept>>,
}
enum Reader {
    /// Where each file is in the ZIP.
    Zip(ZipArchive<Buffered>, Vec<usize>),
    Seven(Box<seven::Seven>),
    /// All of it is unpacked, maybe by another program.
    Unpacked(Arc<Kept>),
}
/// Gets the number of a file and its data. Several threads do this at once.
type Take<'a> = dyn Fn(usize, &mut dyn Read) -> Result<()> + Sync + 'a;

/// A file that several threads read, each from a place of its own.
#[derive(Clone)]
struct Part {
    file: Arc<File>,
    at: u64,
    bytes: u64,
}
impl Part {
    fn new(file: File) -> io::Result<Self> {
        let bytes = file.metadata()?.len();
        let file = Arc::new(file);
        Ok(Self { file, at: 0, bytes })
    }
}
impl Read for Part {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_read(&*self.file, buf, self.at)?;
        #[cfg(not(windows))]
        let n = std::os::unix::fs::FileExt::read_at(&*self.file, buf, self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}
impl Seek for Part {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.bytes.checked_add_signed(by),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
        };
        self.at = at.ok_or(ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}
/// The decoder for ZIP asks for a few bytes at a time, and goes to a place before it reads there.
struct Buffered(BufReader<Part>);
impl Clone for Buffered {
    fn clone(&self) -> Self {
        Self(BufReader::new(self.0.get_ref().clone()))
    }
}
impl Read for Buffered {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl Seek for Buffered {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.0.seek(to)
    }
}

/// Reports what is read through it, and stops when the user cancels.
struct Watched<'a, 'b> {
    input: &'a mut dyn Read,
    stage: &'static str,
    done: &'a mut u64,
    total: u64,
    report: &'a mut Report<'b>,
    stopped: &'a mut Option<Failure>,
}
impl Read for Watched<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Err(failure) = report(self.report, self.stage, *self.done, self.total) {
            *self.stopped = Some(failure);
            return Err(ErrorKind::Other.into());
        }
        let n = self.input.read(buf)?;
        *self.done += n as u64;
        Ok(n)
    }
}

/// Notes what is read, and then written at once, as used.
struct Noted<'a> {
    input: &'a mut dyn Read,
    room: &'a Room,
}
impl Read for Noted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(buf)?;
        self.room.used(n as u64);
        Ok(n)
    }
}

/// Checks an archive and lists its files. Only one that needs another program is unpacked then, into
/// a new folder in `inside`.
pub(crate) fn open(
    path: &Path,
    inside: &Path,
    f: &mut Report<'_>,
) -> Result<(Vec<Member>, Contents)> {
    let mut file = File::open(path)?;
    let mut copy;
    let mut path = path;
    if embedded(&mut file)? > 0 {
        let _room = Room::new(&std::env::temp_dir(), file.metadata()?.len())?;
        copy = tempfile::NamedTempFile::new()?;
        copy_all(&mut file, copy.as_file_mut(), f)?;
        file = copy.reopen()?;
        path = copy.path();
    }
    let mut start = Vec::new();
    (&mut file).take(8).read_to_end(&mut start)?;
    let ((files, folders), reader) = match kind(&start)? {
        "7z" => seven::open(file, path, inside, f)?,
        "rar" => rar::open(path, inside, f)?,
        _ => open_zip(file, path, inside, f)?,
    };
    let kept = match &reader {
        Reader::Unpacked(kept) => Some(kept.clone()),
        _ => None,
    };
    let contents = Contents {
        sizes: files.iter().map(|file| file.bytes).collect(),
        folders,
        reader,
        kept,
    };
    Ok((files, contents))
}

/// Files for the library, each in `dir` under its digest.
pub(crate) struct Ready {
    pub digests: HashMap<usize, String>,
    pub dir: PathBuf,
    /// Deletes that folder.
    _kept: Option<Arc<Kept>>,
}
impl From<&Arc<Kept>> for Contents {
    fn from(kept: &Arc<Kept>) -> Self {
        Self {
            sizes: kept.sizes(),
            folders: HashSet::new(),
            reader: Reader::Unpacked(kept.clone()),
            kept: Some(kept.clone()),
        }
    }
}
impl Contents {
    /// Unpacks everything into a new folder in `inside` if it takes about as long to only get to
    /// these files.
    pub fn keep(
        &mut self,
        wanted: &BTreeSet<usize>,
        inside: &Path,
        archive: u64,
        f: &mut Report<'_>,
    ) -> Result<()> {
        /// Unpacking this much again is hardly noticed.
        const LEAST: u64 = 32 << 20;
        let total = self.sizes.iter().sum::<u64>();
        let worth = match &self.reader {
            Reader::Seven(seven) => total >= LEAST && seven.work(wanted) >= total / 2,
            Reader::Zip(..) | Reader::Unpacked(_) => false,
        };
        match worth {
            true => self.keep_all("Reading installer", inside, archive, f),
            false => Ok(()),
        }
    }
    /// Unpacks everything into a new folder in `inside`. The import can do without it, so it goes on
    /// if this fails, such as on a drive without the space for it beside a copy of the archive.
    pub fn keep_all(
        &mut self,
        stage: &'static str,
        inside: &Path,
        archive: u64,
        f: &mut Report<'_>,
    ) -> Result<()> {
        if self.kept.is_some() {
            return Ok(());
        }
        let Ok(copy) = Room::new(inside, archive) else {
            return Ok(());
        };
        let all = (0..self.sizes.len()).collect();
        let unpacked = kept::folder(inside).and_then(|folder| {
            let digests = self.digests(&all, folder.1.path(), stage, f)?;
            Ok((folder, digests))
        });
        let (folder, mut digests) = match unpacked {
            Err(failure) if failure.code != CANCELLED.code => return Ok(()),
            unpacked => unpacked?,
        };
        let files = self.sizes.iter().enumerate();
        let files = files.map(|(i, bytes)| (digests.remove(&i).unwrap_or_default(), *bytes));
        self.kept = Some(Arc::new(Kept::new(folder, files.collect(), Some(copy))));
        Ok(())
    }

    /// Reads the wanted files, in any order.
    fn read(
        &self,
        wanted: &BTreeSet<usize>,
        stage: &'static str,
        take: &Take<'_>,
        f: &mut Report<'_>,
    ) -> Result<()> {
        if let (Reader::Seven(seven), None) = (&self.reader, &self.kept) {
            return seven.read(wanted, stage, take, f);
        }
        let total = wanted.iter().map(|&i| self.sizes[i]).sum();
        let wanted: Vec<_> = wanted.iter().copied().collect();
        let next = AtomicUsize::new(0);
        let (wanted, next) = (&wanted, &next);
        let work = (0..threads::count().min(wanted.len())).map(|_| -> Work<'_> {
            let mut zip = match &self.reader {
                Reader::Zip(zip, _) => Some(zip.clone()),
                _ => None,
            };
            Box::new(move |shared| {
                while let Some(&i) = wanted.get(next.fetch_add(1, Relaxed)) {
                    let _share = POOL.share(0, shared.turn, || shared.go_on())?;
                    let input: Box<dyn Read> = match (&self.reader, &mut zip, &self.kept) {
                        (_, _, Some(kept)) => Box::new(kept.open(i)?),
                        (Reader::Zip(_, places), Some(zip), _) => {
                            Box::new(zip.by_index(places[i]).map_err(|_| damaged())?)
                        }
                        _ => unreachable!("read above"),
                    };
                    take(i, &mut shared.watch(input))?;
                }
                Ok(())
            })
        });
        Shared::default().run(work, stage, total, f)
    }

    /// Unpacks the wanted files for the library. Takes `dir` for that if they are not in the staging
    /// area already.
    pub fn ready(self, wanted: &BTreeSet<usize>, dir: &Path, f: &mut Report<'_>) -> Result<Ready> {
        if let Some(kept) = &self.kept {
            if let Some(own) = kept.beside(dir) {
                return Ok(Ready {
                    digests: kept.digests(wanted),
                    dir: own.to_owned(),
                    _kept: Some(kept.clone()),
                });
            }
        }
        Ok(Ready {
            digests: self.extract(wanted, dir, f)?,
            dir: dir.to_owned(),
            _kept: None,
        })
    }
    /// Unpacks the wanted files into `dir`, each under its digest. Returns the digests.
    pub fn extract(
        &self,
        wanted: &BTreeSet<usize>,
        dir: &Path,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, String>> {
        if let Some(kept) = &self.kept {
            return kept.give(wanted, dir, f);
        }
        self.digests(wanted, dir, "Extracting files", f)
    }
    fn digests(
        &self,
        wanted: &BTreeSet<usize>,
        dir: &Path,
        stage: &'static str,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, String>> {
        let digests = Mutex::new(HashMap::with_capacity(wanted.len()));
        let done = |i, digest| drop(lock(&digests).insert(i, digest));
        self.unpack(wanted, dir, stage, &done, f)?;
        Ok(unlock(digests))
    }
    /// Says of each file when it is there.
    pub fn unpack(
        &self,
        wanted: &BTreeSet<usize>,
        dir: &Path,
        stage: &'static str,
        done: &(dyn Fn(usize, String) + Sync),
        f: &mut Report<'_>,
    ) -> Result<()> {
        let room = Room::new(dir, wanted.iter().map(|&i| self.sizes[i]).sum())?;
        let take = |i: usize, input: &mut dyn Read| {
            // A large file is not free space any more while the rest of it still comes.
            let room = &room;
            done(i, unpack(&mut Noted { input, room }, self.sizes[i], dir)?);
            Ok(())
        };
        self.read(wanted, stage, &take, f)
    }

    /// The number of a file with each MD5 that occurs in the archive. Of several, it is the last.
    pub fn by_md5(&self, f: &mut Report<'_>) -> Result<HashMap<String, usize>> {
        let found = Mutex::new(HashMap::with_capacity(self.sizes.len()));
        let take = |i: usize, input: &mut dyn Read| {
            let mut input = input.take(self.sizes[i] + 1);
            let (md5, bytes) = read_md5(&mut input).map_err(|_| damaged())?;
            if bytes != self.sizes[i] {
                return Err(damaged());
            }
            let mut found = lock(&found);
            let last = found.entry(md5).or_insert(i);
            *last = i.max(*last);
            Ok(())
        };
        let all = (0..self.sizes.len()).collect();
        self.read(&all, "Checking files", &take, f)?;
        Ok(unlock(found))
    }

    /// What `look` finds at the start of each of these files. Leaves out all of them if it takes
    /// long to get there, since a 7z archive has to be unpacked up to them.
    pub fn starts<T: Send>(
        &self,
        wanted: &BTreeSet<usize>,
        look: impl FnMut(&mut dyn Read) -> T + Send,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, T>> {
        const MOST: u64 = 256 << 20;
        if let Reader::Seven(seven) = &self.reader {
            if seven.before(wanted) > MOST {
                return Ok(HashMap::new());
            }
        }
        let found = Mutex::new((HashMap::new(), look));
        let take = |i: usize, input: &mut dyn Read| {
            let (found, look) = &mut *lock(&found);
            found.insert(i, look(input));
            Ok(())
        };
        self.read(wanted, "Reading installer", &take, f)?;
        Ok(unlock(found).0)
    }

    /// Loads small files. The caller checks how large they are.
    pub fn load(
        &self,
        wanted: &BTreeSet<usize>,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, Vec<u8>>> {
        let loaded = Mutex::new(HashMap::new());
        let take = |i: usize, input: &mut dyn Read| {
            let bytes = whole(input, self.sizes[i])?;
            lock(&loaded).insert(i, bytes);
            Ok(())
        };
        self.read(wanted, "Reading installer", &take, f)?;
        Ok(unlock(loaded))
    }
}

/// Reads a file that has to have this size.
fn whole(input: &mut dyn Read, bytes: u64) -> Result<Vec<u8>> {
    let mut all = Vec::with_capacity(bytes.min(SMALL) as usize + 1);
    let mut input = input.take(bytes + 1);
    input.read_to_end(&mut all).map_err(|_| damaged())?;
    if all.len() as u64 != bytes {
        return Err(damaged());
    }
    Ok(all)
}

/// Writes one file under its digest, unless there is one with the same contents. Several threads can
/// do this in one folder, and everything in it is complete once all of them are done.
pub(crate) fn unpack(input: &mut dyn Read, bytes: u64, dir: &Path) -> Result<String> {
    if bytes <= SMALL {
        let all = whole(input, bytes)?;
        let digest = hex(Sha256::new_with_prefix(&all));
        match File::create_new(dir.join(&digest)) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
            out => {
                let mut out = out?;
                out.write_all(&all)?;
                hand_over(&out)?;
            }
        }
        return Ok(digest);
    }
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut buf = vec![0; CHUNK];
    let mut hash = Sha256::new();
    let tmp = dir.join(format!("{}.tmp", NEXT.fetch_add(1, Relaxed)));
    let mut out = File::create_new(&tmp)?;
    let mut written = 0;
    loop {
        let n = input.read(&mut buf).map_err(|_| damaged())?;
        if n == 0 {
            break;
        }
        written += n as u64;
        if written > bytes {
            return Err(damaged());
        }
        hash.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    if written != bytes {
        return Err(damaged());
    }
    hand_over(&out)?;
    drop(out);
    let digest = hex(hash);
    let dest = dir.join(&digest);
    let known = dest.try_exists()?;
    retry(|| {
        if known {
            fs::remove_file(&tmp)
        } else {
            fs::rename(&tmp, &dest)
        }
    })?;
    Ok(digest)
}

// Check the standard end record before allowing the decoder to allocate the
// directory. zip 4 stores entries by name, so compare its count with the
// original count to catch duplicate names that would otherwise disappear.
fn directory(input: &mut Buffered) -> Result<(usize, u64)> {
    let len = input.seek(SeekFrom::End(0))?;
    let start = len.saturating_sub(22 + 65535);
    input.seek(SeekFrom::Start(start))?;
    let mut tail = vec![0; (len - start) as usize];
    input.read_exact(&mut tail)?;
    let pos = tail
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(damaged)?;
    let e = &tail[pos..];
    if e.len() < 22 {
        return Err(damaged());
    }
    let short = |i: usize| u64::from(u16::from_le_bytes([e[i], e[i + 1]]));
    let long = |i: usize| u64::from(u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]));
    let (mut count, mut span, mut offset) = (short(10), long(12), long(16));
    // Where the directory ends.
    let mut end = start + pos as u64;
    if let Some((at, large)) = zip64(input, end)? {
        // The old record has to say the same, or that a number is too large for it.
        let fits = [(count, 0xFFFF), (span, 0xFFFF_FFFF), (offset, 0xFFFF_FFFF)];
        let mut fits = fits.into_iter().zip(large);
        if !fits.all(|((old, most), new)| old == new || old == most) {
            return Err(damaged());
        }
        ([count, span, offset], end) = (large, at);
    }
    if count > MAX_ENTRIES as u64 || span > MAX_DIRECTORY {
        return Err(limit());
    }
    if count == 0
        || short(4) != 0
        || short(6) != 0
        || short(8) != short(10)
        || e.len() as u64 != 22 + short(20)
        || offset.checked_add(span) != Some(end)
        || span < 46 * count
    {
        return Err(damaged());
    }
    input.rewind()?;
    Ok((count as usize, offset))
}

/// The record for large archives, if there is one in front of the old record at `end`. Returns
/// where it is, and the number of entries, the size of the directory and its place.
fn zip64(input: &mut Buffered, end: u64) -> Result<Option<(u64, [u64; 3])>> {
    let Some(at) = end.checked_sub(20) else {
        return Ok(None);
    };
    let mut locator = [0; 20];
    input.seek(SeekFrom::Start(at))?;
    input.read_exact(&mut locator)?;
    if !locator.starts_with(b"PK\x06\x07") {
        return Ok(None);
    }
    let number =
        |bytes: &[u8], at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap());
    // Both only fit together without anything in between.
    let place = number(&locator, 8);
    if place.checked_add(56) != Some(at) {
        return Err(damaged());
    }
    let mut record = [0; 56];
    input.seek(SeekFrom::Start(place))?;
    input.read_exact(&mut record)?;
    let count = number(&record, 32);
    // The disks are numbered from 0, and there is only one.
    if !record.starts_with(b"PK\x06\x06")
        || number(&record, 4) != 44
        || number(&record, 16) != 0
        || number(&record, 24) != count
        || locator[4..8] != [0; 4]
        || locator[16..] != [1, 0, 0, 0]
    {
        return Err(damaged());
    }
    Ok(Some((
        place,
        [count, number(&record, 40), number(&record, 48)],
    )))
}

type Listed = (Vec<Member>, HashSet<String>);
fn open_zip(
    file: File,
    path: &Path,
    inside: &Path,
    f: &mut Report<'_>,
) -> Result<(Listed, Reader)> {
    let mut reader = Buffered(BufReader::new(Part::new(file)?));
    let (count, offset) = directory(&mut reader)?;
    let mut zip = ZipArchive::new(reader).map_err(|_| damaged())?;
    if zip.len() != count || zip.central_directory_start() != offset || zip.offset() != 0 {
        return Err(damaged());
    }
    let mut names = Names::default();
    let mut ranges = Vec::new();
    let mut places = Vec::new();
    let mut promised = Vec::new();
    let mut foreign = false;
    for i in 0..count {
        if i % 64 == 0 {
            report(f, "Checking files", i as u64, count as u64)?
        }
        let file = zip.by_index_raw(i).map_err(|_| damaged())?;
        if file.encrypted() {
            return Err(Failure::new("ZIP_PASSWORD", BAD));
        }
        foreign |= !matches!(
            file.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated | CompressionMethod::Bzip2
        );
        // Finder writes UTF-8 without saying so, which would garble every accent.
        let name = std::str::from_utf8(file.name_raw()).unwrap_or(file.name());
        let folder = file.is_dir();
        let mode = file.unix_mode().unwrap_or(0) & 0o170000;
        if file.is_symlink()
            || (mode != 0 && mode != if folder { 0o040000 } else { 0o100000 })
            || (folder && file.size() != 0)
        {
            return Err(unsafe_file(name, LINK));
        }
        let end = file
            .data_start()
            .checked_add(file.compressed_size())
            .ok_or_else(damaged)?;
        if end > offset || file.header_start() >= file.data_start() {
            return Err(damaged());
        }
        ranges.push((file.header_start(), end));
        if bomb(file.size(), file.compressed_size()) {
            return Err(limit());
        }
        // Earlier versions garbled such names, and their ZIPs still have to repair the library.
        names.add(&[name, file.name()], folder, file.size())?;
        if !folder {
            places.push(i);
            promised.push((file.size(), Some(file.crc32())));
        }
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|r| r[0].1 > r[1].0) {
        return Err(damaged());
    }
    let listed = names.finish()?;
    if foreign {
        return rar::unpack(path, promised, inside, f);
    }
    Ok((listed, Reader::Zip(zip, places)))
}
