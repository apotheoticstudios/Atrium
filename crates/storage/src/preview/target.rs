//! Compares winners with an existing Data directory. Paths are matched against
//! directory listings instead of being handed to the OS, so links and unusual
//! spellings are noticed and never resolved. The result is a snapshot. Applying
//! it must check every path again.
use super::{PreviewFile, Provider, Report};
use crate::{
    events::{from_hex, today, Events},
    path_key::check_path,
    unpack::{
        self, hex,
        threads::{self, lock},
    },
};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::{self, File, Metadata},
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CHUNK: usize = 128 * 1024;

pub(super) struct Target {
    /// None when the library itself cannot be used.
    blobs: Option<PathBuf>,
    /// Listings by comparison key, with Data itself under "".
    folders: Mutex<HashMap<String, Listing>>,
    /// Library checks by digest and size, since mods often share files.
    verified: Mutex<HashMap<(String, u64), bool>>,
}

/// None is blocked. Reading a folder takes a while, so only those wait that need the same one.
type Listing = Arc<OnceLock<Option<Folder>>>;

struct Folder {
    path: PathBuf,
    /// Names on disk by comparison key. Several names can share a key.
    names: HashMap<String, Vec<String>>,
}

enum Fault {
    Link,
    Kind,
    Changed,
    Io(io::Error),
}
impl From<io::Error> for Fault {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl Target {
    /// `idle` means no file needs the library, which may not exist before the first import.
    pub(super) fn open(dir: &Path, library: &Path, idle: bool, report: &mut Report) -> Self {
        // A trailing separator would make the OS follow a link before we see it.
        let dir: PathBuf = dir.components().collect();
        let data = match Folder::read(dir) {
            Ok(folder) => Some(folder),
            Err(fault) => {
                let message = match fault {
                    Fault::Link => {
                        "The Data folder is a link or reparse point. Choose the real folder."
                            .to_owned()
                    }
                    Fault::Io(error) => format!("Could not read the Data folder: {error}."),
                    _ => "The Data location is not a folder.".to_owned(),
                };
                report.add("INVALID_TARGET", "", message);
                None
            }
        };
        let blobs = library.join("blobs");
        let usable = idle || (real_directory(library) && real_directory(&blobs));
        if !usable {
            report.add(
                "INVALID_LIBRARY",
                "",
                "The library folder is missing, unreadable or not a local directory.",
            );
        }
        Self {
            blobs: usable.then_some(blobs),
            folders: Mutex::new(HashMap::from([(String::new(), Arc::new(data.into()))])),
            verified: Mutex::default(),
        }
    }

    /// Returns the operation. Also fills in the disk spelling and existing digest.
    /// The caller has checked the format of the winner's digest.
    pub(super) fn compare(
        &self,
        file: &mut PreviewFile,
        winner: &Provider,
        label: &str,
        report: &mut Report,
    ) -> &'static str {
        // Check both sides even if one fails, so a single preview lists every problem.
        let located = self.locate(file, report);
        let stored = self.verify(winner);
        if !stored && self.blobs.is_some() {
            report.add(
                "DAMAGED_OBJECT",
                &file.path,
                format!("The library copy from {label} is missing, unreadable or damaged. Import its archive again to repair it."),
            );
        }
        let existing = match located {
            Some(existing) if stored => existing,
            _ => return "blocked",
        };
        self.observe(file, existing, report, Some(&winner.digest))
    }

    fn observe(
        &self,
        file: &mut PreviewFile,
        existing: Option<(PathBuf, Seen)>,
        report: &mut Report,
        expected: Option<&String>,
    ) -> &'static str {
        let Some((path, seen)) = existing else {
            return "add";
        };
        match read(&path, &seen, CHUNK) {
            Ok(digest) => {
                let same = Some(&digest) == expected;
                file.before_digest = Some(digest);
                if same {
                    "unchanged"
                } else {
                    "replace"
                }
            }
            Err(fault) => {
                explain(fault, false, &file.path, report);
                "blocked"
            }
        }
    }

    /// Walks from Data to the file and adopts names already on disk. Returns None
    /// when blocked and Some(None) when nothing exists there yet.
    fn locate(
        &self,
        file: &mut PreviewFile,
        report: &mut Report,
    ) -> Option<Option<(PathBuf, Seen)>> {
        let key = file.key.as_str();
        let mut start = 0;
        let mut spelling = file.path.as_str();
        let mut found = String::new();
        let mut listing = self.listing("");
        loop {
            let folder = listing.get()?.as_ref()?;
            let end = key[start..].find('/').map_or(key.len(), |i| start + i);
            let Some(names) = folder.names.get(&key[start..end]) else {
                file.path = format!("{found}{spelling}");
                return Some(None);
            };
            let (wanted, rest) = spelling.split_once('/').unwrap_or((spelling, ""));
            let name = &names[0];
            found.push_str(name);
            if names.len() > 1 {
                let message = format!(
                    "The target has several names that Atrium treats as one: “{}”. Keep one of them.",
                    names.join("”, “")
                );
                report.add("AMBIGUOUS_TARGET", &found, message);
                return None;
            }
            // The key merges some names that Windows keeps apart. Replacing one of
            // those would damage an unrelated file and leave the mod's file missing.
            if !same_name(name, wanted) {
                report.add(
                    "AMBIGUOUS_TARGET",
                    &found,
                    format!("The target name “{name}” is too similar to “{wanted}” from a mod. Rename one of them."),
                );
                return None;
            }
            let path = folder.path.join(name);
            if end == key.len() {
                file.path = found;
                return match see(&path) {
                    Ok(seen) => Some(Some((path, seen))),
                    Err(fault) => {
                        explain(fault, false, &file.path, report);
                        None
                    }
                };
            }
            let next = self.listing(&key[..end]);
            next.get_or_init(|| match Folder::read(path) {
                Ok(folder) => Some(folder),
                Err(fault) => {
                    explain(fault, true, &found, report);
                    None
                }
            });
            listing = next;
            found.push('/');
            spelling = rest;
            start = end + 1;
        }
    }
    fn listing(&self, key: &str) -> Listing {
        let mut folders = lock(&self.folders);
        if let Some(known) = folders.get(key) {
            return known.clone();
        }
        folders.entry(key.to_owned()).or_default().clone()
    }

    fn verify(&self, winner: &Provider) -> bool {
        let Some(blobs) = &self.blobs else {
            return false;
        };
        let object = (winner.digest.clone(), winner.bytes);
        if let Some(valid) = lock(&self.verified).get(&object) {
            return *valid;
        }
        let path = blobs.join(&winner.digest);
        let valid = see(&path).is_ok_and(|seen| {
            seen.meta.len() == winner.bytes
                && read(&path, &seen, CHUNK).is_ok_and(|digest| digest == winner.digest)
        });
        lock(&self.verified).insert(object, valid);
        valid
    }
}

impl Folder {
    fn read(path: PathBuf) -> Result<Self, Fault> {
        check_kind(&path.symlink_metadata()?, true)?;
        let mut names: HashMap<String, Vec<String>> = HashMap::new();
        for entry in fs::read_dir(&path)? {
            // A name that check_path refuses cannot match a path that it accepted.
            let Ok(name) = entry?.file_name().into_string() else {
                continue;
            };
            if let Some((_, key)) = check_path(&name, false) {
                names.entry(key).or_default().push(name);
            }
        }
        for group in names.values_mut() {
            group.sort_unstable();
        }
        Ok(Self { path, names })
    }
}

fn explain(fault: Fault, folder: bool, path: &str, report: &mut Report) {
    let (code, message) = match fault {
        Fault::Link => (
            "TARGET_LINK",
            "The target has a link or reparse point here. Atrium does not follow links.".to_owned(),
        ),
        Fault::Kind if folder => (
            "TARGET_NOT_DIRECTORY",
            "Mods need a folder here, but the target has something else.".to_owned(),
        ),
        Fault::Kind => (
            "TARGET_NOT_FILE",
            "A mod supplies a file here, but the target has a folder or special file.".to_owned(),
        ),
        Fault::Changed => (
            "TARGET_CHANGED",
            "This file changed while it was being read. Preview again.".to_owned(),
        ),
        Fault::Io(error) => (
            "TARGET_UNREADABLE",
            format!("Could not read this from the target: {error}."),
        ),
    };
    report.add(code, path, message);
}

/// Accepts only a real directory or a regular file.
fn check_kind(meta: &Metadata, folder: bool) -> Result<(), Fault> {
    if is_link(meta) {
        return Err(Fault::Link);
    }
    let expected = if folder {
        meta.is_dir()
    } else {
        meta.is_file()
    };
    expected.then_some(()).ok_or(Fault::Kind)
}

/// What the system says about a regular file.
struct Seen {
    meta: Metadata,
    stamp: Option<Stamp>,
}
/// Asks about a file only once and never reads it, because a long list has 100,000 of them. Whatever
/// is opened for reading also has to wait on Windows until a virus scanner is done with it.
fn see(path: &Path) -> Result<Seen, Fault> {
    #[cfg(unix)]
    let (meta, stamp) = {
        let meta = path.symlink_metadata()?;
        let stamp = stamp_of(&meta);
        (meta, stamp)
    };
    #[cfg(windows)]
    let (meta, stamp) = {
        use std::os::windows::fs::OpenOptionsExt;
        let mut options = File::options();
        // No access to the contents. FILE_FLAG_OPEN_REPARSE_POINT opens a link itself, and
        // FILE_FLAG_BACKUP_SEMANTICS a folder, so that `check_kind` can tell.
        options.read(true).access_mode(0).custom_flags(0x0220_0000);
        let file = options.open(path)?;
        (file.metadata()?, stamp_now(&file))
    };
    check_kind(&meta, false)?;
    Ok(Seen { meta, stamp })
}

/// The numbers of a drive and a file, its size and when anything about it last changed. Writing
/// to a file or replacing it changes that time, even if a program then sets the file's date back.
type Stamp = (u64, u128, u64, Duration);
/// What each file held when Atrium last read it. A large mod list takes minutes to read, so
/// files that have not changed since are read only once. The journal does not use this and
/// checks the bytes of everything it moves.
static KNOWN: Mutex<Known> = Mutex::new(Known {
    files: BTreeMap::new(),
    new: BTreeSet::new(),
    loaded: false,
});
struct Known {
    /// The digest, and the day on which it was last of use.
    files: BTreeMap<Stamp, ([u8; 32], i64)>,
    /// What the record does not know yet.
    new: BTreeSet<Stamp>,
    loaded: bool,
}
/// Days after which the record hears again that a digest is still of use.
const STILL_USED: i64 = 30;

fn known() -> MutexGuard<'static, Known> {
    lock(&KNOWN)
}
impl Known {
    fn get(&mut self, stamp: &Stamp) -> Option<String> {
        let (digest, seen) = self.files.get_mut(stamp)?;
        if *seen + STILL_USED < today() {
            *seen = today();
            self.new.insert(*stamp);
        }
        Some(to_hex(digest))
    }
    fn insert(&mut self, stamp: Stamp, digest: &str) {
        let bytes = from_hex(digest).and_then(|bytes| bytes.try_into().ok());
        if let Some(bytes) = bytes {
            self.files.insert(stamp, (bytes, today()));
            self.new.insert(stamp);
        }
    }
}

/// Brings back what earlier runs of Atrium knew.
pub(crate) fn recall(events: &Events) {
    let mut known = known();
    if std::mem::replace(&mut known.loaded, true) {
        return;
    }
    events.write(|db| load(db, &mut known));
}
fn load(db: &Connection, known: &mut Known) -> rusqlite::Result<()> {
    let mut find = db.prepare("SELECT drive,number,bytes,changed,digest,seen FROM known_files")?;
    let mut rows = find.query([])?;
    while let Some(r) = rows.next()? {
        let stamp = (
            r.get::<_, i64>(0)? as u64,
            u128::from_be_bytes(r.get(1)?),
            r.get(2)?,
            Duration::from_nanos(r.get(3)?),
        );
        known.files.entry(stamp).or_insert((r.get(4)?, r.get(5)?));
    }
    Ok(())
}

/// Keeps for later runs of Atrium what this one learned.
pub(crate) fn remember(events: &Events) {
    let new: Vec<_> = {
        let mut known = known();
        let new = std::mem::take(&mut known.new).into_iter();
        new.filter_map(|stamp| Some((stamp, *known.files.get(&stamp)?)))
            .collect()
    };
    if new.is_empty() {
        return;
    }
    events.write(|db| {
        let tx = db.transaction()?;
        {
            let sql = "INSERT OR REPLACE INTO known_files VALUES(?1,?2,?3,?4,?5,?6)";
            let mut save = tx.prepare(sql)?;
            for ((drive, number, bytes, changed), (digest, seen)) in new {
                save.execute(params![
                    drive as i64,
                    number.to_be_bytes(),
                    bytes,
                    changed.as_nanos() as i64,
                    digest,
                    seen
                ])?;
            }
        }
        tx.commit()
    });
}

/// What this file holds, or None if nobody can tell now.
pub(crate) fn digest(path: &Path) -> Option<String> {
    fingerprint(path, 256 << 10).ok()
}
/// The same without reading it.
pub(crate) fn recognised(path: &Path) -> Option<String> {
    let stamp = glance(path)?;
    known().get(&stamp)
}
/// What a file held that has changed or gone since. `changed` is in steps of 100 nanoseconds since
/// 1601, as Windows counts.
pub(crate) fn recalled(drive: u64, number: u128, bytes: u64, changed: i64) -> Option<String> {
    const FROM_1601_TO_1970: u64 = 11_644_473_600 * 10_000_000;
    let ticks = u64::try_from(changed)
        .ok()?
        .checked_sub(FROM_1601_TO_1970)?;
    let time = |ticks: u64| {
        let rest = (ticks % 10_000_000) as u32 * 100;
        (
            drive,
            number,
            bytes,
            Duration::new(ticks / 10_000_000, rest),
        )
    };
    let known = known();
    let (_, (digest, _)) = known.files.range(time(ticks)..time(ticks + 1)).next()?;
    Some(to_hex(digest))
}
/// Every file of a long list needs this several times, so it has to be fast.
fn to_hex(digest: &[u8; 32]) -> String {
    let mut text = String::with_capacity(64);
    for digit in digest.iter().flat_map(|byte| [byte >> 4, byte & 15]) {
        text.push(char::from(b"0123456789abcdef"[usize::from(digit)]));
    }
    text
}

/// Notes what the journal has just put in place and read back.
pub(crate) fn learn(file: &Path, digest: &str) {
    if let Some(stamp) = glance(file) {
        known().insert(stamp, digest);
    }
}

/// Does something to a file that changes what the system says about it, but not its contents, such
/// as giving it another name. Without this, Atrium would read all of it again.
pub(crate) fn keeping(file: &Path, change: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let written = || file.symlink_metadata()?.modified();
    let (before, time) = (glance(file), written()?);
    let digest = before.and_then(|stamp| known().get(&stamp));
    change()?;
    let after = glance(file);
    if let (Some(before), Some(after), Some(digest)) = (before, after, digest) {
        let same = (before.0, before.1, before.2) == (after.0, after.1, after.2);
        // Something else can have written to it in the meantime.
        if same && written()? == time {
            let mut known = known();
            known.files.remove(&before);
            known.insert(after, &digest);
        }
    }
    Ok(())
}

/// Has files read again next time. Programs can hide a change, for example by writing through
/// a memory map, and then every preview would repeat the mistake.
pub(crate) fn forget(events: &Events, files: impl Iterator<Item = PathBuf>) {
    let stamps = files.filter_map(|file| glance(&file));
    let stamps: Vec<_> = stamps.collect();
    let mut known = known();
    for stamp in &stamps {
        known.files.remove(stamp);
        known.new.remove(stamp);
    }
    drop(known);
    events.write(|db| {
        let tx = db.transaction()?;
        {
            let sql = "DELETE FROM known_files WHERE drive=?1 AND number=?2";
            let mut delete = tx.prepare(sql)?;
            for (drive, number, ..) in stamps {
                delete.execute(params![drive as i64, number.to_be_bytes()])?;
            }
        }
        tx.commit()
    });
}

/// Whether both are names of one file.
pub(crate) fn is_linked(a: &Path, b: &Path) -> bool {
    let number = |path: &Path| glance(path).map(|(drive, number, ..)| (drive, number));
    number(a).is_some_and(|a| Some(a) == number(b))
}

fn glance(path: &Path) -> Option<Stamp> {
    see(path).ok()?.stamp
}

/// None for a file that has to be read every time.
fn settled(stamp: Option<Stamp>) -> Option<Stamp> {
    let stamp = stamp?;
    // A second change within one tick of the clock would go unnoticed.
    let age = SystemTime::now()
        .duration_since(UNIX_EPOCH + stamp.3)
        .ok()?;
    (age > Duration::from_secs(2)).then_some(stamp)
}
#[cfg(unix)]
fn stamp_of(meta: &Metadata) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let changed = Duration::new(meta.ctime().try_into().ok()?, meta.ctime_nsec() as u32);
    Some((meta.dev(), u128::from(meta.ino()), meta.len(), changed))
}
#[cfg(unix)]
fn stamp_now(file: &File) -> Option<Stamp> {
    stamp_of(&file.metadata().ok()?)
}
#[cfg(windows)]
fn stamp_now(file: &File) -> Option<Stamp> {
    const FROM_1601_TO_1970: Duration = Duration::from_secs(11_644_473_600);
    let ticks: u64 = crate::deployment::change_time(file)?.try_into().ok()?;
    let changed = Duration::new(ticks / 10_000_000, (ticks % 10_000_000) as u32 * 100);
    let (drive, number) = crate::deployment::file_number(file)?;
    let bytes = file.metadata().ok()?.len();
    Some((
        drive,
        number,
        bytes,
        changed.checked_sub(FROM_1601_TO_1970)?,
    ))
}

/// What a regular file holds.
fn fingerprint(path: &Path, chunk: usize) -> Result<String, Fault> {
    read(path, &see(path)?, chunk)
}
/// The same for a file that was `seen` just now. Streams it through SHA-256, this many bytes at a
/// time, unless it is known.
fn read(path: &Path, seen: &Seen, chunk: usize) -> Result<String, Fault> {
    if let Some(digest) = settled(seen.stamp).and_then(|stamp| known().get(&stamp)) {
        return Ok(digest);
    }
    // Check the handle too, in case a link took the file's place after the first look.
    let check = |file: &File| match file.metadata()? {
        opened if is_link(&opened) || !same_file(&seen.meta, &opened) => Err(Fault::Changed),
        opened => Ok(opened),
    };
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT opens a link itself, never its destination.
        options.custom_flags(0x0020_0000);
    }
    let mut file = options.open(path)?;
    let opened = check(&file)?;
    let before = settled(stamp_now(&file));
    let mut buffer = vec![0; chunk];
    let mut hash = Sha256::new();
    let mut done = 0;
    loop {
        let n = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        done += n as u64;
        if done > opened.len() {
            break;
        }
        hash.update(&buffer[..n]);
    }
    if done != opened.len() {
        return Err(Fault::Changed);
    }
    let digest = hex(hash);
    if let Some(stamp) = before.filter(|_| before == stamp_now(&file)) {
        known().insert(stamp, &digest);
    }
    Ok(digest)
}

fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also covers junctions and cloud placeholders.
        if meta.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}
/// The open flag above already refuses links on Windows.
#[cfg(not(unix))]
fn same_file(_: &Metadata, _: &Metadata) -> bool {
    true
}

/// Whether Windows would treat two names as one. NTFS maps single characters to
/// upper case, so width, ligature and accent composition differences stay distinct.
fn same_name(a: &str, b: &str) -> bool {
    a.chars().map(upper).eq(b.chars().map(upper))
}

/// Skips mappings that do not reverse, such as dotless i to I. Windows may keep
/// those apart, and treating them as different is the safe answer.
fn upper(c: char) -> char {
    let mut mapped = c.to_uppercase();
    match (mapped.next(), mapped.next()) {
        (Some(up), None) if up.to_lowercase().eq([c]) => up,
        _ => c,
    }
}

pub(crate) fn real_directory(dir: &Path) -> bool {
    dir.symlink_metadata()
        .is_ok_and(|meta| check_kind(&meta, true).is_ok())
}

pub(crate) fn verified_backup(root: &Path, digest: &str) -> bool {
    let backups = root.join("backups");
    super::is_digest(digest)
        && real_directory(root)
        && real_directory(&backups)
        && fingerprint(&backups.join(digest), CHUNK).is_ok_and(|actual| actual == digest)
}

/// Check paths no longer provided by a mod, including every path during purge.
/// Share the same alias, reparse point and file checks as a normal comparison.
pub(super) fn observe_paths<'a>(
    root: &Path,
    paths: impl Iterator<Item = (&'a String, &'a String)>,
    report: &mut Report,
    progress: &mut unpack::Report<'_>,
) -> crate::Result<Vec<PreviewFile>> {
    let target = Target::open(root, root, true, report);
    let look = |&(key, path): &(&String, &String)| {
        let mut found = Report::default();
        let mut file = PreviewFile {
            key: key.clone(),
            path: path.clone(),
            providers: Vec::new(),
            winner_id: String::new(),
            reason: String::new(),
            operation: None,
            before_digest: None,
            also: None,
        };
        let operation = if check_path(path, false).as_ref() != Some(&(path.clone(), key.clone())) {
            found.add(
                "INVALID_PATH",
                path,
                "The saved path is invalid. Restore the catalogue from backup.",
            );
            "blocked"
        } else if let Some(existing) = target.locate(&mut file, &mut found) {
            target.observe(&mut file, existing, &mut found, None)
        } else {
            "blocked"
        };
        file.operation = Some(operation.to_owned());
        Ok((file, found))
    };
    let paths: Vec<_> = paths.collect();
    let looked = threads::look(&paths, look, "Checking deployed files", progress)?;
    Ok(report.gather(looked))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unchanged_files_are_not_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let [file, other] = ["stone.dds", "other.dds"].map(|name| dir.path().join(name));
        let read = |path: &Path| fingerprint(path, 64).ok().unwrap();
        // Without room to read, this only succeeds if it does not need to read.
        let recall = |path: &Path| fingerprint(path, 0).ok();
        let settle = || std::thread::sleep(Duration::from_millis(2100));

        let start = std::time::Instant::now();
        fs::write(&file, "SNOW").unwrap();
        let date = fs::metadata(&file).unwrap().modified().unwrap();
        let snow = read(&file);
        let recalled = recall(&file).is_some();
        assert!(!recalled || start.elapsed() > Duration::from_secs(2));
        settle();
        assert_eq!(read(&file), snow);
        assert_eq!(recall(&file), Some(snow.clone()));

        // As when an archive tool overwrites it with a file of the same size and date.
        let keep_date = |path: &Path| {
            let file = File::options().write(true).open(path).unwrap();
            file.set_modified(date).unwrap();
        };
        fs::write(&file, "MOSS").unwrap();
        keep_date(&file);
        fs::write(&other, "ROCK").unwrap();
        keep_date(&other);
        settle();
        assert_eq!(recall(&file), None);
        let moss = read(&file);
        assert_ne!(moss, snow);
        let rock = read(&other);
        fs::rename(&other, &file).unwrap();
        settle();
        assert_eq!(read(&file), rock);
        assert_ne!(rock, moss);
    }

    #[test]
    fn a_hidden_edit_is_found_after_a_failed_deployment() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        fs::create_dir(&data).unwrap();
        let file = data.join("stone.dds");
        fs::write(&file, "EDIT").unwrap();
        let mut store = crate::Store::open(&dir.path().join("test.db")).unwrap();
        store.choose_target(&data).unwrap();
        let [snow, base] = ["SNOW", "BASE"].map(|text| hex(Sha256::new_with_prefix(text)));
        let backups = store.1.join("backups");
        fs::create_dir_all(&backups).unwrap();
        fs::write(backups.join(&base), "BASE").unwrap();
        let sql = format!(
            "UPDATE deployment SET profile_id='default',revision=1;
             INSERT INTO managed_files VALUES('stone.dds','stone.dds','{snow}','{base}');"
        );
        store.0.execute_batch(&sql).unwrap();
        std::thread::sleep(Duration::from_millis(2100));
        // As if the edit had not changed the time of the last change.
        known().insert(glance(&file).unwrap(), &snow);

        let plan = store.preview_deployment(None, |_| true).unwrap();
        assert!(plan.blockers.is_empty());
        let failure = store.apply_deployment(&plan.id, |_| true).unwrap_err();
        assert_eq!(failure.code, "STALE_PLAN");
        assert_eq!(fs::read_to_string(&file).unwrap(), "EDIT");
        let plan = store.preview_deployment(None, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 1);
    }

    #[test]
    fn the_next_run_knows_what_this_one_read() {
        let dir = tempfile::tempdir().unwrap();
        let events = Events::open(&dir.path().join("events"));
        let [file, placed] = ["stone.dds", "placed.dds"].map(|name| dir.path().join(name));
        fs::write(&file, "SNOW").unwrap();
        std::thread::sleep(Duration::from_millis(2100));
        let snow = fingerprint(&file, 64).ok().unwrap();
        fs::write(&placed, "OAK").unwrap();
        let oak = hex(Sha256::new_with_prefix("OAK"));
        learn(&placed, &oak);
        let stamps = [&file, &placed].map(|file| stamp_now(&File::open(file).unwrap()).unwrap());
        // Another test can have saved them in the meantime, in its own library.
        known().new.extend(stamps);
        remember(&events);
        let next_run = || {
            let mut known = Known {
                files: BTreeMap::new(),
                new: BTreeSet::new(),
                loaded: true,
            };
            load(&events.db(), &mut known).unwrap();
            stamps.map(|stamp| known.get(&stamp))
        };
        assert_eq!(next_run(), [Some(snow), Some(oak.clone())]);
        forget(&events, [file.clone()].into_iter());
        assert_eq!(next_run(), [None, Some(oak)]);
        assert_eq!(fingerprint(&file, 0).ok(), None);

        // A digest that is still used stays, and any other goes at some point.
        let sql = "UPDATE known_files SET seen=seen-?1 WHERE number=?2";
        let number = stamps[1].1.to_be_bytes();
        events.db().execute(sql, params![40, number]).unwrap();
        let mut known = Known {
            files: BTreeMap::new(),
            new: BTreeSet::new(),
            loaded: true,
        };
        load(&events.db(), &mut known).unwrap();
        assert!(known.get(&stamps[1]).is_some() && known.new.contains(&stamps[1]));
        assert_eq!(known.files[&stamps[1]].1, today());
        events.db().execute(sql, params![60, number]).unwrap();
        events.tidy();
        assert_eq!(next_run(), [None, None]);
    }

    #[test]
    fn only_simple_case_differences_are_the_same_name() {
        for (a, b) in [
            ("Stone.DDS", "stone.dds"),
            ("\u{C9}t\u{E9}.txt", "\u{E9}T\u{C9}.TXT"),
            ("\u{41C}\u{418}\u{420}", "\u{43C}\u{438}\u{440}"),
            ("\u{65E5}\u{672C}.x", "\u{65E5}\u{672C}.X"),
        ] {
            assert!(same_name(a, b), "{a} {b}");
        }
        // Each pair shares a comparison key, yet Windows can store both.
        for (a, b) in [
            ("a.dds", "\u{FF41}.dds"),
            ("file.x", "\u{FB01}le.x"),
            ("caf\u{E9}", "cafe\u{301}"),
            ("strasse", "stra\u{DF}e"),
            ("k", "\u{212A}"),
            ("i", "\u{131}"),
            ("s", "\u{17F}"),
        ] {
            let key = |name| check_path(name, false).unwrap().1;
            assert_eq!(key(a), key(b), "{a} {b}");
            assert!(!same_name(a, b), "{a} {b}");
        }
        assert!(!same_name("a", "ab"));
    }

    #[test]
    fn folders_are_listed_once_and_only_along_the_way() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("Data");
        fs::create_dir_all(data.join("Textures/Rocks")).unwrap();
        fs::create_dir_all(data.join("Sound")).unwrap();
        let mut report = Report::default();
        let target = Target::open(&data, dir.path(), true, &mut report);
        let mut locate = |key: &str, path: &str| {
            let mut file = PreviewFile {
                key: key.into(),
                path: path.into(),
                providers: Vec::new(),
                winner_id: String::new(),
                reason: String::new(),
                operation: None,
                before_digest: None,
                also: None,
            };
            let found = target.locate(&mut file, &mut report);
            (file.path, found.map(|file| file.is_some()))
        };
        let first = locate("textures/rocks/a.dds", "textures/ROCKS/a.dds");
        assert_eq!(first, ("Textures/Rocks/a.dds".into(), Some(false)));
        // The cached listing predates this file.
        fs::write(data.join("Textures/Rocks/b.dds"), "new").unwrap();
        let second = locate("textures/rocks/b.dds", "textures/rocks/b.dds");
        assert_eq!(second, ("Textures/Rocks/b.dds".into(), Some(false)));
        locate("meshes/deep/a.nif", "meshes/deep/a.nif");
        let folders = lock(&target.folders);
        let mut listed: Vec<_> = folders.keys().map(String::as_str).collect();
        listed.sort_unstable();
        assert_eq!(listed, ["", "textures", "textures/rocks"]);
        assert!(report.0.is_empty());
    }
}
