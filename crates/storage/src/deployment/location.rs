use super::*;
use std::fs;

pub(crate) const GAME_FILES: [&str; 4] = [
    "SkyrimSE.exe",
    "Skyrim.exe",
    "SkyrimVR.exe",
    "SkyrimSELauncher.exe",
];

/// They start the game or show a store that it was paid for.
const STORE_FILES: [&str; 3] = [
    "steam_api64.dll",
    "Galaxy64.dll",
    "EOSSDK-Win64-Shipping.dll",
];
/// Whether no mod may have a file with this name in the folder of the game.
pub(crate) fn is_reserved(name: &str) -> bool {
    let mut names = GAME_FILES.iter().chain(&STORE_FILES);
    names.any(|known| known.eq_ignore_ascii_case(name))
}

const INVALID: Failure = Failure::new(
    "INVALID_TARGET",
    "Choose a local disposable folder outside Skyrim and the Atrium library. Links and drive roots are not supported.",
);
const INVALID_GAME: Failure = Failure::new(
    "INVALID_TARGET",
    "Atrium cannot deploy to this Skyrim. It has to be a complete game in a folder of its own on a local drive, apart from the Atrium library and without links.",
);
pub(super) const MOVED: Failure = Failure::new(
    "TARGET_CHANGED",
    "The target folder moved or was replaced. Put it back, or stop using it in Deployment.",
);

const OTHER_DRIVE: Failure = Failure::new(
    "OTHER_DRIVE",
    "The library of Atrium and this folder are on different drives. Atrium links mods instead of copying them, which only works on one drive. Move the library to the drive of this folder, then try again.",
);

#[derive(Debug)]
pub(super) struct Location {
    pub path: PathBuf,
    pub identity: String,
    /// The folder of Skyrim itself. Any other one stands in for Data.
    pub game: bool,
}

impl Location {
    pub fn bind(chosen: &Path, library: &Path, catalogue: &Path, game: bool) -> Result<Self> {
        let refused = || if game { INVALID_GAME } else { INVALID };
        // Resolve system aliases such as /var on macOS once. Never follow a
        // link at the selected leaf. Recheck the canonical chain on every use.
        let selected: PathBuf = chosen.components().collect();
        if !selected.is_absolute() || !preview::real_directory(&selected) {
            return Err(refused());
        }
        let path = fs::canonicalize(selected).map_err(|_| refused())?;
        let identity = identify(&path, game).ok_or_else(refused)?;
        let local = fs::canonicalize(library)?;
        let db = fs::canonicalize(catalogue)?;
        if overlaps(&local, &path) || db.starts_with(&path) || path.to_str().is_none() {
            return Err(refused());
        }
        let location = Self {
            path,
            identity,
            game,
        };
        location.check_drive(library)?;
        Ok(location)
    }
    /// Files can only be linked within one drive.
    pub fn check_drive(&self, library: &Path) -> Result<()> {
        match on_one_drive(&self.path, library)? {
            true => Ok(()),
            false => Err(OTHER_DRIVE),
        }
    }
    pub fn load(db: &Connection) -> Result<Self> {
        let location = db
            .query_row("SELECT folder,identity,game FROM deployment", [], |r| {
                Ok(Self {
                    path: PathBuf::from(r.get::<_, String>(0)?),
                    identity: r.get(1)?,
                    game: r.get(2)?,
                })
            })
            .optional()?
            .ok_or_else(|| Failure::new("NO_TARGET", "Choose a disposable folder first."))?;
        location.verify()?;
        Ok(location)
    }
    pub fn verify(&self) -> Result<()> {
        // Files of two versions can be there then, or none that make it look like Skyrim.
        if let Some(failure) = version_stopped(&self.path).filter(|_| self.game) {
            return Err(failure);
        }
        match identify(&self.path, self.game) {
            Some(found) if is_same_folder(&found, &self.identity) => Ok(()),
            _ => Err(MOVED),
        }
    }
    /// Skyrim keeps some files open and reads others only once, so it must not run while they
    /// change.
    pub fn check_idle(&self) -> Result<()> {
        if self.game && is_running(&self.path.join(GAME_FILES[0])) {
            return Err(Failure::new(
                "GAME_RUNNING",
                "Skyrim is running. Close it, then try again.",
            ));
        }
        Ok(())
    }
}

impl Store {
    /// The Data folder with the files of this profile. A `change` in it has to wait until Skyrim
    /// is closed.
    pub(crate) fn deployed_data(&self, profile: &str, change: bool) -> Result<PathBuf> {
        super::idle(&self.0)?;
        let location = Location::load(&self.0)?;
        let sql = "SELECT EXISTS(SELECT 1 FROM deployment WHERE profile_id=?1)";
        if !self.0.query_row(sql, [profile], |r| r.get(0))? {
            return Err(Failure::new(
                "NOT_DEPLOYED",
                "Deploy this profile first. This needs its mods in the game folder.",
            ));
        }
        if change {
            location.check_idle()?;
        }
        Ok(match location.game {
            true => location.path.join("Data"),
            false => location.path,
        })
    }
}

pub(crate) fn on_one_drive(a: &Path, b: &Path) -> Result<bool> {
    let [a, b] = [path_id(a)?, path_id(b)?];
    // The number of the drive comes first.
    Ok(a.split(':').next() == b.split(':').next())
}

/// Windows lets nobody write to a program while it runs. Virus scanners only block it for a moment.
fn is_running(program: &Path) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    let open = || fs::File::options().write(true).open(program);
    cfg!(windows)
        && journal::retry(open)
            .is_err_and(|error| error.raw_os_error() == Some(ERROR_SHARING_VIOLATION))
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

fn identify(path: &Path, game: bool) -> Option<String> {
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
        return None;
    }
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(prefix)) if matches!(prefix.kind(),std::path::Prefix::VerbatimDisk(_)|std::path::Prefix::Disk(_)))
    {
        return None;
    }
    if game {
        if !is_game(path) {
            return None;
        }
    } else {
        for dir in path.ancestors().take(2) {
            for exe in GAME_FILES {
                if dir.join(exe).try_exists().unwrap_or(true) {
                    return None;
                }
            }
        }
    }
    for var in ["HOME", "USERPROFILE", "SystemRoot"] {
        if std::env::var_os(var)
            .and_then(|s| fs::canonicalize(s).ok())
            .as_deref()
            == Some(path)
        {
            return None;
        }
    }
    path_id(path).ok()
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

#[cfg(all(test, unix))]
#[test]
fn the_library_has_to_be_on_the_drive_of_the_target() {
    let library = tempfile::tempdir().unwrap();
    let on = |path: &Path| Location {
        path: path.into(),
        identity: String::new(),
        game: false,
    };
    on(library.path()).check_drive(library.path()).unwrap();
    // Devices are on a drive of their own.
    let failure = on(Path::new("/dev")).check_drive(library.path());
    assert_eq!(failure.unwrap_err().code, "OTHER_DRIVE");
}
