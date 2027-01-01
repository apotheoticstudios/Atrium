//! Folders with names that people understand, beside those that Atrium works with.
//!
//! `profiles/<name>` is a link to `profiles/<id>`. On Windows it is a junction, which needs no
//! administrator rights. Atrium never reads anything through these names, and makes them again
//! when they are missing or wrong. They are in the same folder as the IDs, because `Profiles` and
//! `profiles` are one folder on Windows.
use crate::{
    journal::is_link, logs, path_key::check_path, path_key::plain_path, profile_data, Failure,
    Result, Store,
};
use rusqlite::OptionalExtension;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};
use unicode_normalization::UnicodeNormalization;

mod files;
pub(crate) use files::{add_name, drop_links, is_touched, links_of, mark};
pub use files::{Edited, Keep, Tidy};

const PROFILES: &str = "profiles";
/// The longest name of a folder that Atrium makes, in the units that Windows counts.
const LONGEST: usize = 100;

/// Whether this is the name of a profile folder. `path` starts in the library.
pub(crate) fn is_name(path: &Path, is_link: bool) -> bool {
    is_link && path.parent() == Some(Path::new(PROFILES))
}

/// A name for a file or folder that every program on Windows can use. It never has a separator in
/// it and is never `..`, whatever `name` is.
pub(crate) fn safe(name: &str) -> String {
    let forbidden = |c: char| {
        // Some letters only turn into forbidden ones when a program normalizes them.
        let hidden =
            |n: char| c != n && (n == '.' || check_path(&format!("a{n}a"), false).is_none());
        c.is_control() || check_path(&format!("a{c}a"), false).is_none() || c.nfkc().any(hidden)
    };
    let name: String = name
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || forbidden(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let end = |name: &str| {
        let name = name.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
        name.trim_start().to_owned()
    };
    let mut name = end(&name);
    while name.encode_utf16().count() > LONGEST {
        name.pop();
        name = end(&name);
    }
    if name.is_empty() {
        return "Unnamed".into();
    }
    let good = |name: &String| check_path(name, false).is_some();
    // Names of devices, and those that Windows itself makes up, such as TEXTUR~1.
    [name.clone(), format!("_{name}"), name.replace('~', "-")]
        .into_iter()
        .find(good)
        .unwrap_or_else(|| "Unnamed".into())
}

/// How Windows compares names of one folder.
pub(crate) fn key(name: &str) -> String {
    check_path(name, false).map_or_else(|| name.to_lowercase(), |(_, key)| key)
}

/// The first of `name`, `name (2)` and so on that nothing has yet.
pub(crate) fn free(name: &str, taken: &mut HashSet<String>) -> String {
    let mut names = (2..).map(|n| format!("{name} ({n})"));
    let mut name = name.to_owned();
    while !taken.insert(key(&name)) {
        name = names.next().expect("endless");
    }
    name
}

/// Where a link in the folder of the profiles leads, if it is one of these.
fn leads_to(link: &Path) -> Option<String> {
    let to = fs::read_link(link).ok()?;
    let ours = to.parent()?.file_name()? == PROFILES;
    ours.then(|| Some(to.file_name()?.to_str()?.to_owned()))?
}

/// Gives every profile a link with its name, and takes away those that no profile needs any more.
fn name_profiles(library: &Path, profiles: &[(String, String)]) -> Result<()> {
    // Two pages can change something at the same time.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = library.join(PROFILES);
    let (mut links, mut taken) = (HashMap::new(), HashSet::new());
    // The folder is not there before the first profile needs it.
    for entry in fs::read_dir(&folder).into_iter().flatten() {
        let (entry, name) = entry.map(|entry| (entry.path(), entry.file_name()))?;
        let name = name.to_string_lossy().into_owned();
        let link = is_link(&entry.symlink_metadata()?);
        match leads_to(&entry).filter(|_| link) {
            Some(id) => drop(links.insert(name, id)),
            // The folder of a profile, or something that the user put there.
            None => drop(taken.insert(key(&name))),
        }
    }
    taken.extend(profiles.iter().map(|(id, _)| key(id)));
    let mut wanted = Vec::new();
    for (id, name) in profiles {
        let name = safe(name);
        // The first profile has the ID `default` and the name Default.
        if key(&name) != key(id) {
            wanted.push((free(&name, &mut taken), id));
        }
    }

    let real = plain_path(&folder.to_string_lossy());
    let right = |name: &String, id: &String| {
        wanted.iter().any(|(n, i)| n == name && *i == id)
            && fs::read_link(folder.join(name))
                .is_ok_and(|to| plain_path(&to.to_string_lossy()) == plain(&real, id))
    };
    links.retain(|name, id| {
        let stays = right(name, id);
        if !stays {
            if let Err(error) = unlink(&folder.join(&*name)) {
                logs::error(format!("Name of a profile folder: {error}"));
            }
        }
        stays
    });
    for (name, id) in &wanted {
        if !links.contains_key(name) {
            let own = profile_data::root(library, id)?;
            link(&folder.join(name), &plain(&real, id))?;
            hide(&own, true);
        }
    }
    // Without a name beside it, the folder itself has to be seen.
    for (id, _) in profiles {
        if !wanted.iter().any(|(_, other)| *other == id) {
            hide(&folder.join(id), false);
        }
    }
    Ok(())
}
fn plain(folder: &str, id: &str) -> String {
    let path = Path::new(folder).join(id);
    path.to_string_lossy().into_owned()
}

/// Deletes a link, never what it leads to. A folder with something in it stays.
fn unlink(link: &Path) -> io::Result<()> {
    if cfg!(windows) {
        fs::remove_dir(link)
    } else {
        fs::remove_file(link)
    }
}

#[cfg(unix)]
fn link(link: &Path, to: &str) -> io::Result<()> {
    std::os::unix::fs::symlink(to, link)
}
/// Makes a junction. The standard library does not have this yet, and a symbolic link would need
/// administrator rights.
#[cfg(windows)]
fn link(link: &Path, to: &str) -> io::Result<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::System::IO::DeviceIoControl;
    const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
    // FILE_FLAG_BACKUP_SEMANTICS opens folders, and FILE_FLAG_OPEN_REPARSE_POINT the link itself.
    const FLAGS: u32 = 0x0200_0000 | 0x0020_0000;
    let wide = |text: &str| text.encode_utf16().collect::<Vec<u16>>();
    let (real, shown) = (wide(&format!(r"\??\{to}")), wide(to));
    let bytes = |text: &[u16]| (text.len() * 2) as u16;
    // Where both texts are and how long, then the texts, each with a zero behind it.
    let places = [0, bytes(&real), bytes(&real) + 2, bytes(&shown)];
    let data = [&places[..], &real, &[0], &shown, &[0]].concat();
    let mut buffer = IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes().to_vec();
    buffer.extend(bytes(&data).to_le_bytes());
    buffer.extend([0, 0]);
    buffer.extend(data.iter().flat_map(|unit| unit.to_le_bytes()));

    fs::create_dir(link)?;
    let set = || {
        let mut options = fs::File::options();
        let folder = options.write(true).custom_flags(FLAGS).open(link)?;
        let mut answer = 0;
        // SAFETY: the handle and the buffer outlive the call, and this code answers nothing.
        let done = unsafe {
            DeviceIoControl(
                folder.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                buffer.as_ptr().cast(),
                buffer.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut answer,
                std::ptr::null_mut(),
            )
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    // A drive that does not know them, such as one with exFAT, keeps only the folder with the ID.
    set().inspect_err(|_| drop(fs::remove_dir(link)))
}

/// Keeps a folder with an ID for a name out of sight. This is only for looks, so it may fail.
#[cfg(windows)]
fn hide(folder: &Path, hidden: bool) {
    use std::os::windows::{ffi::OsStrExt, fs::MetadataExt};
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
    let Ok(meta) = folder.symlink_metadata() else {
        return;
    };
    let before = meta.file_attributes();
    let after = if hidden {
        before | FILE_ATTRIBUTE_HIDDEN
    } else {
        before & !FILE_ATTRIBUTE_HIDDEN
    };
    if after != before {
        let path: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the path ends in NUL and outlives the call.
        unsafe { SetFileAttributesW(path.as_ptr(), after) };
    }
}
#[cfg(not(windows))]
fn hide(_: &Path, _: bool) {}

impl Store {
    /// Brings the names of the profile folders up to date. Nothing depends on them, so a failure
    /// only goes to the log.
    pub fn name_folders(&self) {
        let names = || {
            let mut all = self
                .0
                .prepare("SELECT id,name FROM profiles ORDER BY rowid")?;
            let rows = all.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            name_profiles(&self.1, &rows.collect::<rusqlite::Result<Vec<_>>>()?)
        };
        if let Err(failure) = names() {
            logs::error(format!("Names of the profile folders: {}", failure.message));
        }
    }

    /// The folder of a profile, by its name if it has one.
    pub(crate) fn profile_folder(&self, id: &str) -> Result<String> {
        let sql = "SELECT 1 FROM profiles WHERE id=?1";
        let there: Option<i64> = self.0.query_row(sql, [id], |r| r.get(0)).optional()?;
        there.ok_or(Failure::new(
            "NO_PROFILE",
            "This profile is no longer available.",
        ))?;
        let own = profile_data::root(&self.1, id)?;
        self.name_folders();
        let named = fs::read_dir(self.1.join(PROFILES))?.flatten();
        let named = named.map(|entry| entry.path());
        let named = named.filter(|path| path.symlink_metadata().is_ok_and(|meta| is_link(&meta)));
        let mut named = named.filter(|path| leads_to(path).as_deref() == Some(id));
        let folder: PathBuf = named.next().unwrap_or(own);
        Ok(plain_path(&folder.to_string_lossy()))
    }
}

#[cfg(test)]
mod tests;
