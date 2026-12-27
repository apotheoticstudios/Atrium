use super::*;
use std::fs;

pub(crate) const GAME_FILES: [&str; 4] = [
    "SkyrimSE.exe",
    "Skyrim.exe",
    "SkyrimVR.exe",
    "SkyrimSELauncher.exe",
];

const INVALID: Failure = Failure::new(
    "INVALID_TARGET",
    "Choose a local disposable folder outside Skyrim and the Atrium library. Links and drive roots are not supported.",
);
pub(super) const MOVED: Failure = Failure::new(
    "TARGET_CHANGED",
    "The test folder moved or was replaced. Put it back, or stop using it in Deployment.",
);

#[derive(Debug)]
pub(super) struct Location {
    pub path: PathBuf,
    pub identity: String,
}

impl Location {
    pub fn bind(chosen: &Path, library: &Path) -> Result<Self> {
        // Resolve system aliases such as /var on macOS once. Never follow a
        // link at the selected leaf. Recheck the canonical chain on every use.
        let selected: PathBuf = chosen.components().collect();
        if !selected.is_absolute() || !preview::real_directory(&selected) {
            return Err(INVALID);
        }
        let path = fs::canonicalize(selected).map_err(|_| INVALID)?;
        let identity = identify(&path)?;
        let local = fs::canonicalize(library)?;
        let db = local.with_extension("sqlite3");
        if overlaps(&local, &path) || db.starts_with(&path) || path.to_str().is_none() {
            return Err(INVALID);
        }
        Ok(Self { path, identity })
    }
    pub fn load(db: &Connection) -> Result<Self> {
        let location = db
            .query_row("SELECT folder,identity FROM deployment", [], |r| {
                Ok(Self {
                    path: PathBuf::from(r.get::<_, String>(0)?),
                    identity: r.get(1)?,
                })
            })
            .optional()?
            .ok_or_else(|| Failure::new("NO_TARGET", "Choose a disposable folder first."))?;
        location.verify()?;
        Ok(location)
    }
    pub fn verify(&self) -> Result<()> {
        match identify(&self.path) {
            Ok(found) if is_same_folder(&found, &self.identity) => Ok(()),
            _ => Err(MOVED),
        }
    }
}

/// A Mac renumbers a drive when it is connected again, and copying files into a folder can move
/// its creation time. Only the folder's own number lasts there.
/// shortcut: another drive with the same name and folder number passes too, compare drive UUIDs
/// if people use Macs for more than development.
fn is_same_folder(a: &str, b: &str) -> bool {
    if cfg!(target_os = "macos") {
        a.split(':').nth(1) == b.split(':').nth(1)
    } else {
        a == b
    }
}

fn overlaps(a: &Path, b: &Path) -> bool {
    if a.starts_with(b) || b.starts_with(a) {
        return true;
    }
    // Account for case-insensitive volumes with differently spelled prefixes.
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let (a, b) = (lower(a), lower(b));
    a.starts_with(&b) || b.starts_with(&a)
}

fn identify(path: &Path) -> Result<String> {
    if !path.is_absolute()
        || path.parent().is_none()
        || !path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .all(preview::real_directory)
        || fs::canonicalize(path).ok().as_deref() != Some(path)
    {
        return Err(INVALID);
    }
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::VerbatimDisk(_)|std::path::Prefix::Disk(_)))
    {
        return Err(INVALID);
    }
    for dir in path.ancestors().take(2) {
        for exe in GAME_FILES {
            if dir.join(exe).try_exists().unwrap_or(true) {
                return Err(INVALID);
            }
        }
    }
    for var in ["HOME", "USERPROFILE", "SystemRoot"] {
        if std::env::var_os(var)
            .and_then(|s| fs::canonicalize(s).ok())
            .as_deref()
            == Some(path)
        {
            return Err(INVALID);
        }
    }
    path_id(path)
}

#[cfg(unix)]
pub(crate) fn path_id(path: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let info = path.symlink_metadata()?;
    let created = info
        .created()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Ok(format!("{}:{}:{created}", info.dev(), info.ino()))
}

#[cfg(windows)]
pub(crate) fn path_id(path: &Path) -> Result<String> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    let handle = fs::File::options()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    handle_id(&handle)
}

#[cfg(windows)]
pub(crate) fn handle_id(handle: &fs::File) -> Result<String> {
    let (drive, file) = file_number(handle).ok_or(Failure::new(
        "INVALID_TARGET",
        "This drive has an unsupported format. Choose a folder on an NTFS drive.",
    ))?;
    Ok(format!("{drive}:{file:x}"))
}

/// The numbers of a drive and of a file on it. FAT32 and exFAT have none that last.
#[cfg(windows)]
pub(crate) fn file_number(handle: &fs::File) -> Option<(u64, u128)> {
    use windows_sys::Win32::Storage::FileSystem::{FileIdInfo, FILE_ID_INFO};
    // SAFETY: FileIdInfo fills a FILE_ID_INFO.
    let info: FILE_ID_INFO = unsafe { query(handle, FileIdInfo) }?;
    let file = u128::from_le_bytes(info.FileId.Identifier);
    Some((info.VolumeSerialNumber, file))
}

/// When anything about a file last changed, in steps of 100 nanoseconds since 1601.
#[cfg(windows)]
pub(crate) fn change_time(handle: &fs::File) -> Option<i64> {
    use windows_sys::Win32::Storage::FileSystem::{FileBasicInfo, FILE_BASIC_INFO};
    // SAFETY: FileBasicInfo fills a FILE_BASIC_INFO.
    let info: FILE_BASIC_INFO = unsafe { query(handle, FileBasicInfo) }?;
    Some(info.ChangeTime)
}

/// # Safety
/// `class` has to be the one that fills a `T`.
#[cfg(windows)]
unsafe fn query<T>(handle: &fs::File, class: i32) -> Option<T> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::GetFileInformationByHandleEx;
    let mut info = std::mem::MaybeUninit::<T>::uninit();
    let ok = GetFileInformationByHandleEx(
        handle.as_raw_handle(),
        class,
        info.as_mut_ptr().cast(),
        std::mem::size_of::<T>() as u32,
    );
    // Never read an unsuccessful output.
    if ok == 0 {
        return None;
    }
    Some(info.assume_init())
}
