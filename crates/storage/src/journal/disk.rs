//! Filesystem primitives for the journal. Every change to a disk goes through one
//! of these, so links are refused in one place and tests can interrupt each step.
//! Paths are absolute. On Windows they are also verbatim, which allows long names.
use crate::{logs, preview, unpack::hex, Failure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Metadata},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Once,
    thread,
    time::{Duration, SystemTime},
};
use tempfile::NamedTempFile;

const CHUNK: usize = 128 * 1024;
/// Pauses in milliseconds while a virus scanner or indexer lets go of a file.
const PAUSES: [u64; 6] = [20, 50, 100, 250, 500, 1000];

/// What a path holds right now.
#[derive(Debug, PartialEq)]
pub(super) enum Found {
    Absent,
    File(String),
    /// A folder, link or special file, or a file that changed while it was read.
    Other,
}
impl Found {
    pub(super) fn is(&self, digest: &Option<String>) -> bool {
        match (self, digest) {
            (Self::Absent, None) => true,
            (Self::File(found), Some(digest)) => found == digest,
            _ => false,
        }
    }
}

/// A path inside Data whose existing parents are all real folders.
pub(crate) struct Place {
    pub path: PathBuf,
    /// Relative paths of the missing parents, outermost first.
    pub absent: Vec<String>,
    /// Windows refuses to rename or delete these folders while they are open.
    _pins: Vec<File>,
}

/// Checks every folder from Data down to the parent of `relative`, which has
/// already passed `check_path`.
pub(crate) fn place(root: &Path, relative: &str) -> Result<Place> {
    let mut place = Place {
        path: root.to_path_buf(),
        absent: Vec::new(),
        _pins: Vec::new(),
    };
    let mut start = 0;
    loop {
        if place.absent.is_empty() {
            match folder(&place.path).map_err(fault)? {
                Some((meta, _)) if is_link(&meta) => return Err(linked()),
                Some((meta, pin)) if meta.is_dir() => place._pins.extend(pin),
                Some(_) => {
                    return Err(Failure::new(
                        "TARGET_NOT_DIRECTORY",
                        "Mods need a folder where the target has a file.",
                    ))
                }
                None if start == 0 => return Err(no_target()),
                None => place.absent.push(relative[..start - 1].to_owned()),
            }
        } else {
            place.absent.push(relative[..start - 1].to_owned());
        }
        let Some(length) = relative[start..].find('/') else {
            place.path.push(&relative[start..]);
            return Ok(place);
        };
        place.path.push(&relative[start..start + length]);
        start += length + 1;
    }
}

/// Resolves the Data or library folder, which must not be a link itself.
pub(super) fn real_folder(path: &Path) -> io::Result<Option<PathBuf>> {
    // A trailing separator would make the OS follow a link before we see it.
    let path: PathBuf = path.components().collect();
    match peek(&path)? {
        Some(meta) if is_folder(&meta) => fs::canonicalize(path).map(Some),
        _ => Ok(None),
    }
}

/// Reads metadata without following a link. None means nothing is there.
pub(crate) fn peek(path: &Path) -> io::Result<Option<Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub(crate) fn exists(path: &Path) -> Result<bool> {
    Ok(peek(path).map_err(fault)?.is_some())
}

#[cfg(windows)]
fn folder(path: &Path) -> io::Result<Option<(Metadata, Option<File>)>> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = File::options();
    // Share reading and writing but not deletion, as for a working directory.
    options.read(true).share_mode(0x1 | 0x2);
    // FILE_FLAG_BACKUP_SEMANTICS opens folders. FILE_FLAG_OPEN_REPARSE_POINT opens
    // a link itself, never its destination.
    options.custom_flags(0x0200_0000 | 0x0020_0000);
    match retry(|| options.open(path)) {
        Ok(pin) => Ok(Some((pin.metadata()?, Some(pin)))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}
#[cfg(not(windows))]
fn folder(path: &Path) -> io::Result<Option<(Metadata, Option<File>)>> {
    Ok(peek(path)?.map(|meta| (meta, None)))
}

/// Hashes a regular file.
pub(super) fn look(path: &Path) -> Result<Found> {
    if !exists(path)? {
        return Ok(Found::Absent);
    }
    let digest = match open(path).map_err(fault)? {
        Some(mut file) => stream(&mut file, |_| Ok(())).map_err(fault)?,
        None => None,
    };
    Ok(digest.map_or(Found::Other, Found::File))
}

pub(super) fn holds(path: &Path, digest: &str) -> Result<bool> {
    Ok(matches!(look(path)?, Found::File(found) if found == digest))
}

/// Writes a copy to a new file. Returns false if the source is unusable or its bytes do
/// not match, and then leaves the partial copy for the caller. Call `sync_folder` on the
/// same drive before relying on any number of copies.
pub(super) fn copy(source: &Path, dest: &Path, digest: &str) -> Result<bool> {
    let Some(mut input) = open(source).map_err(fault)? else {
        return Ok(false);
    };
    let mut write = || {
        checkpoint("create")?;
        let mut output = File::create_new(dest)?;
        let found = stream(&mut input, |bytes| {
            checkpoint("write")?;
            output.write_all(bytes)
        })?;
        checkpoint("flush")?;
        hand_over(&output)?;
        Ok(found)
    };
    Ok(write().map_err(fault)?.as_deref() == Some(digest))
}

/// Takes the read-only mark from a file, which all of its names have together.
fn make_writable(path: &Path) -> io::Result<()> {
    let mut permissions = path.symlink_metadata()?.permissions();
    if !permissions.readonly() {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        permissions.set_mode(permissions.mode() | 0o200);
    }
    #[cfg(not(unix))]
    permissions.set_readonly(false);
    fs::set_permissions(path, permissions)
}

/// Gives a stored file a second name, which takes no space. Returns false like `copy`.
pub(super) fn link(source: &Path, dest: &Path, digest: &str) -> Result<bool> {
    if preview::digest(source).as_deref() != Some(digest) {
        return Ok(false);
    }
    // It was the only one with these contents, and now an archive has them too. Skyrim and tools
    // have to be able to write to it.
    if source.metadata().map_err(fault)?.permissions().readonly() {
        preview::keeping(source, || make_writable(source)).map_err(fault)?;
    }
    let linked = retry(|| {
        checkpoint("create")?;
        fs::hard_link(source, dest)
    });
    match linked {
        Ok(()) => Ok(true),
        // Not every kind of drive has them.
        Err(error) => {
            static LOGGED: Once = Once::new();
            LOGGED.call_once(|| logs::error(format!("Deployment: copies files: {error}")));
            copy(source, dest, digest)
        }
    }
}

/// The size of a file and when it was last written to. Another name for it changes neither.
pub(crate) type Written = (u64, SystemTime);
pub(crate) fn written(path: &Path) -> Option<Written> {
    let meta = path.symlink_metadata().ok().filter(is_file)?;
    Some((meta.len(), meta.modified().ok()?))
}

/// Opens a regular file, or returns None for anything else.
fn open(path: &Path) -> io::Result<Option<File>> {
    let seen = match peek(path)? {
        Some(meta) if is_file(&meta) => meta,
        _ => return Ok(None),
    };
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Refuse a file that is open for writing, and never follow a link.
        options.share_mode(0x1).custom_flags(0x0020_0000);
    }
    let file = retry(|| options.open(path))?;
    // Check the handle too, in case a link took the file's place after the first look.
    let opened = file.metadata()?;
    Ok((!is_link(&opened) && same_file(&seen, &opened)).then_some(file))
}

/// Returns the digest, or None if the file's length changed on the way.
fn stream(
    file: &mut File,
    mut each: impl FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Option<String>> {
    let length = file.metadata()?.len();
    let mut hash = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    loop {
        let n = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        done += n as u64;
        if done > length {
            break;
        }
        hash.update(&buffer[..n]);
        each(&buffer[..n])?;
    }
    Ok((done == length).then(|| hex(hash)))
}

/// Renames within one volume. Fails instead of replacing whatever is at `to`.
pub(crate) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    retry(|| {
        checkpoint("move")?;
        rename_new(from, to)
    })
}

#[cfg(windows)]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    }
    // The only flag. Without the others this neither replaces a file nor copies
    // to another volume.
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both buffers end in NUL and outlive the call.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::{
        ffi::{c_char, c_int, c_uint, CString},
        os::unix::ffi::OsStrExt,
    };
    extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: c_uint) -> c_int;
    }
    const RENAME_EXCL: c_uint = 0x4;
    let (source, dest) = (
        CString::new(from.as_os_str().as_bytes())?,
        CString::new(to.as_os_str().as_bytes())?,
    );
    // SAFETY: both strings end in NUL and outlive the call.
    if unsafe { renamex_np(source.as_ptr(), dest.as_ptr(), RENAME_EXCL) } == 0 {
        return Ok(());
    }
    // Refuse a filesystem without exclusive rename support. A check followed
    // by a replacing rename could destroy an edit made between the two calls.
    Err(io::Error::last_os_error())
}
#[cfg(not(any(windows, target_os = "macos")))]
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    rename_checked(from, to)
}

/// For systems without an exclusive rename. A file created between the check and
/// the rename would be replaced.
#[cfg(not(any(windows, target_os = "macos")))]
fn rename_checked(from: &Path, to: &Path) -> io::Result<()> {
    if peek(to)?.is_some() {
        return Err(ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

pub(crate) fn create_folder(path: &Path) -> io::Result<()> {
    retry(|| {
        checkpoint("create folder")?;
        fs::create_dir(path)
    })
}

/// Removes a folder only if it is real and empty. Otherwise leaves it alone.
pub(super) fn remove_empty(path: &Path) -> io::Result<()> {
    if !peek(path)?.is_some_and(|meta| is_folder(&meta)) {
        return Ok(());
    }
    let removed = retry(|| {
        checkpoint("remove folder")?;
        fs::remove_dir(path)
    });
    match removed {
        Err(error)
            if !matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty
            ) =>
        {
            Err(error)
        }
        _ => Ok(()),
    }
}

pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        // Windows refuses to delete a read-only file.
        make_writable(path)?;
    }
    retry(|| {
        checkpoint("remove")?;
        fs::remove_file(path)
    })
}

/// Makes all that was handed over to this folder's drive survive power loss.
pub(crate) fn sync_folder(path: &Path) -> io::Result<()> {
    if cfg!(windows) {
        return flush_marker(path);
    }
    checkpoint("sync folder")?;
    flush(&File::open(path)?)
}

/// Windows cannot flush a folder. NTFS logs changes in order, so flushing a new file also
/// flushes the moves before it.
fn flush_marker(folder: &Path) -> io::Result<()> {
    let marker = folder.join(super::MARKER);
    // An interruption may have left it behind.
    if peek(&marker)?.is_some() {
        remove_file(&marker)?;
    }
    checkpoint("flush")?;
    flush(&File::create_new(&marker)?)?;
    remove_file(&marker)
}

/// `sync_folder` has to follow for any folder on the same drive. NTFS needs no more than that.
pub(crate) fn hand_over_folder(path: &Path) -> io::Result<()> {
    if cfg!(windows) {
        return Ok(());
    }
    checkpoint("sync folder")?;
    hand_over(&File::open(path)?)
}

fn flush(file: &File) -> io::Result<()> {
    #[cfg(test)]
    if probe::SKIP_FLUSH.get() {
        return Ok(());
    }
    file.sync_all()
}

/// Passes a file on to its drive, which may hold it in memory until the next `flush` of
/// anything there. That takes far longer than this does.
pub(crate) fn hand_over(file: &File) -> io::Result<()> {
    #[cfg(test)]
    if probe::SKIP_FLUSH.get() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        extern "C" {
            fn fsync(file: std::ffi::c_int) -> std::ffi::c_int;
        }
        // SAFETY: the descriptor stays open for the call.
        while unsafe { fsync(file.as_raw_fd()) } != 0 {
            let error = io::Error::last_os_error();
            if error.kind() != ErrorKind::Interrupted {
                return Err(error);
            }
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::{
            Wdk::Storage::FileSystem::NtFlushBuffersFileEx, Win32::System::IO::IO_STATUS_BLOCK,
        };
        const FLUSH_FLAGS_NO_SYNC: u32 = 0x2;
        let mut status = IO_STATUS_BLOCK::default();
        // SAFETY: the handle stays open for the call, and the flag takes no parameters.
        let code = unsafe {
            NtFlushBuffersFileEx(
                file.as_raw_handle(),
                FLUSH_FLAGS_NO_SYNC,
                std::ptr::null(),
                0,
                &mut status,
            )
        };
        if code >= 0 {
            return Ok(());
        }
    }
    // Some filesystems only know the full flush.
    #[cfg(not(target_os = "macos"))]
    file.sync_all()
}

/// Asks for the access that a move needs. Windows refuses it while another program keeps the
/// file open, and it is better to know that before copying everything.
#[cfg(windows)]
pub(crate) fn can_move(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = File::options();
    // DELETE, and FILE_FLAG_OPEN_REPARSE_POINT to never follow a link.
    options.access_mode(0x1_0000).custom_flags(0x0020_0000);
    retry(|| options.open(path)).map(drop)
}

pub(crate) fn retry<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for pause in PAUSES {
        match action() {
            Err(error) if is_busy(&error) => thread::sleep(Duration::from_millis(pause)),
            done => return done,
        }
    }
    action()
}

/// Puts a finished file in the place of another one, in one step. A virus scanner, or a program such
/// as OneDrive, can hold either of them for a moment.
pub fn put(file: NamedTempFile, path: &Path) -> io::Result<()> {
    // Waiting does not help against write protection.
    let protected = path.metadata().is_ok_and(|m| m.permissions().readonly());
    let mut left = Some(file);
    let mut put = || match left.take().map(|file| file.persist(path)) {
        Some(Err(failed)) => {
            left = Some(failed.file);
            Err(failed.error)
        }
        _ => Ok(()),
    };
    if protected {
        put()
    } else {
        retry(put)
    }
}

/// Windows reports a file in use as ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION
/// or ERROR_LOCK_VIOLATION.
fn is_busy(error: &io::Error) -> bool {
    error.kind() == ErrorKind::ResourceBusy
        || (cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33)))
}

pub(crate) fn is_link(meta: &Metadata) -> bool {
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

pub(super) fn is_folder(meta: &Metadata) -> bool {
    meta.is_dir() && !is_link(meta)
}

pub(super) fn is_file(meta: &Metadata) -> bool {
    meta.is_file() && !is_link(meta)
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}
/// The open flag already refuses links on Windows.
#[cfg(not(unix))]
fn same_file(_: &Metadata, _: &Metadata) -> bool {
    true
}

/// Explains a failure that the user has to clear before trying again.
pub(crate) fn fault(error: io::Error) -> Failure {
    logs::error(format!("Deployment: {error}"));
    if is_busy(&error) || error.kind() == ErrorKind::PermissionDenied {
        Failure::new(
            "TARGET_LOCKED",
            "A file or folder is in use or protected. Close the game and other tools, check permissions, then try again.",
        )
    } else if error.kind() == ErrorKind::StorageFull {
        crate::DISK_FULL
    } else {
        Failure::new(
            "TARGET_IO",
            "Could not read or write a file. Check that both drives are connected, then try again.",
        )
    }
}

pub(super) fn no_target() -> Failure {
    Failure::new(
        "INVALID_TARGET",
        "The Data folder is missing, a link or not a folder.",
    )
}

pub(crate) fn linked() -> Failure {
    Failure::new(
        "TARGET_LINK",
        "The target has a link or reparse point here. Atrium does not follow links.",
    )
}

/// Runs before every change to a disk or the journal, so tests can stop there.
#[cfg(not(test))]
#[inline(always)]
pub(crate) fn checkpoint(_: &str) -> io::Result<()> {
    Ok(())
}
#[cfg(test)]
pub(crate) use probe::checkpoint;

#[cfg(test)]
pub(crate) mod probe {
    use std::{
        cell::{Cell, RefCell},
        io,
    };

    type Probe = Box<dyn FnMut(&str) -> io::Result<()>>;
    thread_local! {
        pub static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
        /// Exhaustive tests simulate interruptions, not power loss.
        pub static SKIP_FLUSH: Cell<bool> = const { Cell::new(false) };
    }
    pub fn is_on() -> bool {
        PROBE.with_borrow(Option::is_some)
    }
    pub fn checkpoint(name: &str) -> io::Result<()> {
        PROBE.with_borrow_mut(|probe| probe.as_mut().map_or(Ok(()), |probe| probe(name)))
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn a_flush_marker_is_never_left_behind() {
        let dir = tempfile::tempdir().unwrap();
        // As after a power cut.
        fs::write(dir.path().join("0.flush"), "").unwrap();
        flush_marker(dir.path()).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn no_rename_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let [from, to] = ["from", "to"].map(|name| dir.path().join(name));
        {
            let rename = rename_new;
            fs::write(&from, "new").unwrap();
            fs::write(&to, "old").unwrap();
            let error = rename(&from, &to).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::AlreadyExists);
            assert_eq!(fs::read(&to).unwrap(), b"old");
            fs::remove_file(&to).unwrap();
            rename(&from, &to).unwrap();
            assert_eq!(fs::read(&to).unwrap(), b"new");
            let error = rename(&from, &from).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::NotFound);
        }
    }
}
