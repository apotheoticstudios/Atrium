//! Keeps saves, INI files, plugin lists and tool output separate for each profile.
//!
//! Each profile has its own folders in `library/profiles/<id>`, and every function
//! here creates the ones that are missing. Files only enter and leave as copies, so a
//! profile never shares a file with another profile or with a folder the user picked.
//!
//! - A group only sees its own files. Saves are `.ess` and `.skse` files, `ini` is
//!   Skyrim.ini, SkyrimPrefs.ini and SkyrimCustom.ini, and `plugins` is plugins.txt and
//!   loadorder.txt. These must be directly inside the folder. `output` is every file at
//!   any depth, except those that Finder and Explorer add. Counts, imports and exports
//!   all ignore anything else.
//! - `import` only adds files. One that the profile already has with the same contents
//!   is left alone, so importing a folder again adds what is new. If the contents
//!   differ, the whole import is refused.
//! - `import` first copies everything to `library/staging`. It then links each finished
//!   copy into the profile, which fails instead of replacing a file. An error takes
//!   back what was added. After a crash the profile may have some of the files, all
//!   complete, and importing again adds the rest.
//! - `export` always makes a new folder, named after the group and profile ID. The
//!   folder gets that name once it is complete.
//! - Links, Finder aliases, special files, names that are unsafe on Windows and names
//!   that Windows could confuse are refused if the group would otherwise take them.
//!   `summary` reports this for the one group, so the others still work.
//! - Nothing here deletes a profile's files. They stay on disk after the profile is
//!   deleted from the catalogue. A cloned profile starts with the same plugins.txt and
//!   no other files.
//! - The one file that Atrium itself writes here is plugins.txt, the profile's load order.
//!
//! Limits:
//! - The caller holds the library lock for `import` and `export`, and calls from a
//!   worker thread. Copying many files takes a while.
//! - A crash can leave copies in `library/staging/profile-*` or in a hidden
//!   `.atrium-export-*` folder at the destination. Neither is needed again. The next
//!   start deletes the first, but nothing cleans up the second.
//! - Output is not flushed to the drive, because that takes several milliseconds per
//!   file and tools can make it again. It may be damaged if the power fails soon after
//!   a copy. The other groups are flushed.
//! - Nobody may move the library or the chosen folder during a call. A folder swapped
//!   for a link between its check and its use would be followed.
//! - The library needs a filesystem with hard links, such as APFS or NTFS.
//! - Copies keep their modification time, so saves still sort by date. Permissions and
//!   extended attributes are not kept.
//! - `LIMITS` applies to imports. Files that the game or a tool wrote into the profile
//!   can exceed it and are still counted and exported.
#[cfg(test)]
mod tests;

use crate::{
    deployment::GAME_FILES,
    journal::{hand_over, is_link, move_new, retry},
    logs,
    path_key::{check_path, plain_path},
    preview::real_directory,
    unpack::hex,
    Failure, Result,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt::Display,
    fs::{self, File, Metadata},
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use unicode_normalization::UnicodeNormalization;

const CHUNK: usize = 128 * 1024;
const GROUPS: [Group; 4] = [Group::Saves, Group::Ini, Group::Plugins, Group::Output];
const SAVES: [&str; 2] = ["ess", "skse"];
pub(crate) const INI: [&str; 3] = ["Skyrim.ini", "SkyrimPrefs.ini", "SkyrimCustom.ini"];
const PLUGINS: [&str; 2] = ["plugins.txt", "loadorder.txt"];
/// How every Finder alias begins. The system reports one as a regular file.
const FINDER_ALIAS: &[u8] = b"book\0\0\0\0mark\0\0\0\0";

struct Limits {
    /// Files in a group after an import, and entries to look at in the chosen folder.
    entries: usize,
    /// Total size of a group after an import.
    bytes: u64,
    /// Size of one INI file or plugin list.
    text: u64,
}
const LIMITS: Limits = Limits {
    entries: 50_000,
    bytes: 32 << 30,
    text: 16 << 20,
};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Saves,
    Ini,
    Plugins,
    Output,
}

/// `folder` is the profile's own folder, including after an export.
#[derive(Debug, Serialize)]
pub struct ProfileData {
    pub folder: String,
    pub groups: Vec<GroupInfo>,
}

#[derive(Debug, Serialize)]
pub struct GroupInfo {
    pub group: Group,
    pub files: usize,
    pub bytes: u64,
    /// Why this group cannot be counted or copied.
    pub problem: Option<Cow<'static, str>>,
}

/// Counts the files in every group.
pub fn summary(library: &Path, id: &str) -> Result<ProfileData> {
    Vault::open(library, id)?.summary()
}

/// Returns the real folder of one group, ready to show in Finder.
pub fn folder(library: &Path, id: &str, group: Group) -> Result<PathBuf> {
    Ok(Vault::open(library, id)?.folder(group))
}

/// The folder with all groups of a profile.
pub(crate) fn root(library: &Path, id: &str) -> Result<PathBuf> {
    Ok(Vault::open(library, id)?.root)
}

/// Copies a group's files from `source` into the profile. Adds all of them or none,
/// and never changes `source` or a file that the profile already has.
pub fn import(library: &Path, id: &str, group: Group, source: &Path) -> Result<ProfileData> {
    import_within(library, id, group, source, &LIMITS)
}

/// The profile's own plugins.txt, if there is one.
pub(crate) fn plugin_list(library: &Path, id: &str) -> Result<Option<Vec<u8>>> {
    let dir = folder(library, id, Group::Plugins)?;
    let mut tree = scan(&dir, Group::Plugins, usize::MAX)?;
    let Some(file) = tree.files.remove(PLUGINS[0]) else {
        return Ok(None);
    };
    if file.bytes > LIMITS.text {
        return Err(refuse(&file.path, too_large()));
    }
    let mut text = Vec::new();
    read(&dir.join(&file.path), file.bytes, |chunk| {
        text.extend_from_slice(chunk);
        Ok(())
    })?;
    Ok(Some(text))
}

/// Replaces the profile's own plugins.txt in one step. The caller holds the library lock.
pub(crate) fn save_plugin_list(library: &Path, id: &str, text: &[u8]) -> Result<()> {
    let vault = Vault::open(library, id)?;
    let dir = vault.folder(Group::Plugins);
    let mut tree = scan(&dir, Group::Plugins, usize::MAX)?;
    // An imported list can be named Plugins.txt, and some drives would keep both.
    let known = tree.files.remove(PLUGINS[0]).map(|file| file.path);
    let staging = vault.library.join("staging");
    ensure(&staging)?;
    let stage = tempfile::Builder::new()
        .prefix("profile-")
        .tempdir_in(staging)?;
    let staged = stage.path().join(PLUGINS[0]);
    let mut file = File::create_new(&staged)?;
    file.write_all(text)?;
    file.sync_all()?;
    drop(file);
    let dest = dir.join(known.as_deref().unwrap_or(PLUGINS[0]));
    Ok(retry(|| fs::rename(&staged, &dest))?)
}

/// Copies a group's files into a new folder inside `destination`.
pub fn export(library: &Path, id: &str, group: Group, destination: &Path) -> Result<ProfileData> {
    let vault = Vault::open(library, id)?;
    let destination = vault.chosen(destination)?;
    if destination
        .ancestors()
        .any(|dir| GAME_FILES.iter().any(|exe| dir.join(exe).exists()))
    {
        return Err(Failure::new(
            "GAME_FOLDER",
            "This folder belongs to a Skyrim installation. Choose a folder outside the game.",
        ));
    }
    let origin = vault.folder(group);
    let tree = scan(&origin, group, usize::MAX)?;
    if tree.files.is_empty() {
        return Err(Failure::new(
            "NOTHING_TO_EXPORT",
            "This profile has no files of this kind yet. Nothing was exported.",
        ));
    }

    let stage = tempfile::Builder::new()
        .prefix(".atrium-export-")
        .tempdir_in(&destination)?;
    // The temporary folder itself is private to this user. The export should not be.
    let files = stage.path().join("files");
    fs::create_dir(&files)?;
    for (index, file) in tree.files.values().enumerate() {
        let dest = files.join(&file.path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let last = index + 1 == tree.files.len();
        copy(group, &origin.join(&file.path), file.bytes, &dest, last)?;
    }

    let label = format!("Atrium {} {id}", group.name());
    for number in 1..1000 {
        let dest = destination.join(match number {
            1 => label.clone(),
            _ => format!("{label} ({number})"),
        });
        if is_taken(&dest) {
            continue;
        }
        match move_new(&files, &dest) {
            Ok(()) => return vault.summary(),
            // Something else took the name since the check.
            Err(_) if is_taken(&dest) => (),
            Err(error) => return Err(error.into()),
        }
    }
    Err(Failure::new(
        "TOO_MANY_EXPORTS",
        "This folder already has too many exports of this profile. Choose another folder.",
    ))
}

fn import_within(
    library: &Path,
    id: &str,
    group: Group,
    source: &Path,
    limits: &Limits,
) -> Result<ProfileData> {
    let vault = Vault::open(library, id)?;
    let source = vault.chosen(source)?;
    let dir = vault.folder(group);
    let incoming = scan(&source, group, limits.entries)?;
    if incoming.files.is_empty() {
        return Err(group.nothing_found());
    }
    let mut current = scan(&dir, group, usize::MAX)?;

    // Find every problem that names and sizes can show before reading any contents.
    let mut shared = Vec::new();
    let mut fresh = Vec::new();
    for (key, file) in &incoming.files {
        if let Some(kept) = current.files.get(key) {
            if kept.bytes != file.bytes || !same_name(&kept.path, &file.path) {
                return Err(refuse(&file.path, name_taken()));
            }
            shared.push((kept, file));
        } else if current.folders.contains_key(key)
            || key
                .match_indices('/')
                .any(|(end, _)| current.files.contains_key(&key[..end]))
        {
            return Err(refuse(&file.path, name_taken()));
        } else {
            fresh.push((key.as_str(), file));
        }
    }
    let bytes = fresh.iter().fold(current.bytes, |sum, (_, file)| {
        sum.saturating_add(file.bytes)
    });
    let is_text = matches!(group, Group::Ini | Group::Plugins);
    if current.files.len() + fresh.len() > limits.entries
        || bytes > limits.bytes
        || (is_text && fresh.iter().any(|(_, file)| file.bytes > limits.text))
    {
        return Err(too_large());
    }
    for (kept, file) in shared {
        let [ours, theirs] = [(&dir, kept), (&source, file)]
            .map(|(root, file)| read(&root.join(&file.path), file.bytes, |_| Ok(())));
        if ours?.0 != theirs?.0 {
            return Err(refuse(&file.path, name_taken()));
        }
    }

    let staging = vault.library.join("staging");
    ensure(&staging)?;
    let stage = tempfile::Builder::new()
        .prefix("profile-")
        .tempdir_in(staging)?;
    for (index, (_, file)) in fresh.iter().enumerate() {
        let staged = stage.path().join(index.to_string());
        let last = index + 1 == fresh.len();
        copy(group, &source.join(&file.path), file.bytes, &staged, last)?;
    }
    publish(stage.path(), &dir, &mut current.folders, &fresh)?;
    vault.summary()
}

impl Group {
    /// Also names the group's folder.
    fn name(self) -> &'static str {
        match self {
            Self::Saves => "saves",
            Self::Ini => "ini",
            Self::Plugins => "plugins",
            Self::Output => "output",
        }
    }

    /// Whether a file with this name belongs to the group.
    pub(crate) fn takes(self, name: &str) -> bool {
        let is_one_of =
            |known: &[&str], text: &str| known.iter().any(|k| k.eq_ignore_ascii_case(text));
        !is_clutter(name)
            && match self {
                Self::Saves => name
                    .rsplit_once('.')
                    .is_some_and(|(_, extension)| is_one_of(&SAVES, extension)),
                Self::Ini => is_one_of(&INI, name),
                Self::Plugins => is_one_of(&PLUGINS, name),
                Self::Output => true,
            }
    }

    fn nothing_found(self) -> Failure {
        Failure::new(
            "NOTHING_TO_IMPORT",
            match self {
                Self::Saves => "No .ess or .skse files here. Choose the folder that directly contains the saves.",
                Self::Ini => "No Skyrim.ini, SkyrimPrefs.ini or SkyrimCustom.ini here. Choose the folder that directly contains them.",
                Self::Plugins => "No plugins.txt or loadorder.txt here. Choose the folder that directly contains them.",
                Self::Output => "There are no files in this folder. Choose the folder that contains the tool's output.",
            },
        )
    }
}

/// One profile's folders, which all exist and are not links.
struct Vault {
    library: PathBuf,
    root: PathBuf,
}

impl Vault {
    fn open(library: &Path, id: &str) -> Result<Self> {
        let key = check_path(id, false)
            .filter(|(shown, _)| shown == id && !id.contains('/') && id.len() <= 64)
            .map(|(_, key)| key)
            .ok_or_else(bad_id)?;
        // A trailing separator would make the OS follow a link before we see it.
        let library: PathBuf = library.components().collect();
        if !library.is_absolute() {
            return Err(refuse(library.display(), bad_library()));
        }
        ensure(&library)?;
        let profiles = library.join("profiles");
        ensure(&profiles)?;
        // On most Mac and Windows drives, IDs that differ by case would share a folder.
        for entry in fs::read_dir(&profiles)? {
            let name = entry?.file_name();
            let Some(name) = name.to_str().filter(|name| *name != id) else {
                continue;
            };
            if check_path(name, false).is_some_and(|(_, other)| other == key) {
                return Err(refuse(name, bad_id()));
            }
        }
        let vault = Self {
            root: profiles.join(id),
            library,
        };
        ensure(&vault.root)?;
        for group in GROUPS {
            ensure(&vault.folder(group))?;
        }
        Ok(vault)
    }

    fn folder(&self, group: Group) -> PathBuf {
        self.root.join(group.name())
    }

    fn summary(&self) -> Result<ProfileData> {
        let groups = GROUPS.map(|group| {
            let scanned = scan(&self.folder(group), group, usize::MAX);
            let (tree, problem) = match scanned {
                Ok(tree) => (tree, None),
                Err(failure) => (Tree::default(), Some(failure.message)),
            };
            GroupInfo {
                group,
                files: tree.files.len(),
                bytes: tree.bytes,
                problem,
            }
        });
        Ok(ProfileData {
            folder: self.root.to_str().ok_or_else(bad_library)?.to_owned(),
            groups: groups.into(),
        })
    }

    /// Resolves a folder that the user picked, which must be apart from the library.
    fn chosen(&self, folder: &Path) -> Result<PathBuf> {
        let folder: PathBuf = folder.components().collect();
        if !folder.is_absolute() || !real_directory(&folder) {
            return Err(refuse(
                folder.display(),
                Failure::new(
                    "INVALID_FOLDER",
                    "Choose an existing local folder. Links and aliases are not supported.",
                ),
            ));
        }
        let folder = fs::canonicalize(folder)?;
        let library = fs::canonicalize(&self.library)?;
        if is_inside(&folder, &library) || is_inside(&library, &folder) {
            return Err(refuse(
                folder.display(),
                Failure::new(
                    "FOLDER_OVERLAP",
                    "This folder is part of the Atrium library or contains it. Choose a separate folder.",
                ),
            ));
        }
        Ok(folder)
    }
}

/// The files of one group by comparison key. Paths are relative and use `/`.
#[derive(Default)]
struct Tree {
    files: BTreeMap<String, Entry>,
    folders: BTreeMap<String, String>,
    bytes: u64,
}
struct Entry {
    path: String,
    bytes: u64,
}

/// Lists a group's files without opening them. Looks at no more than `most` entries.
fn scan(root: &Path, group: Group, most: usize) -> Result<Tree> {
    let mut tree = Tree::default();
    let mut seen = 0;
    let mut pending = vec![String::new()];
    while let Some(parent) = pending.pop() {
        for entry in fs::read_dir(root.join(&parent))? {
            let entry = entry?;
            seen += 1;
            if seen > most {
                return Err(too_large());
            }
            let name = entry.file_name();
            if !group.takes(&name.to_string_lossy()) {
                continue;
            }
            let refuse = |failure| refuse(entry.path().display(), failure);
            let (path, key) = name
                .to_str()
                .map(|name| join(&parent, name))
                .and_then(|path| check_path(&path, false).filter(|(shown, _)| *shown == path))
                .ok_or_else(|| refuse(unsafe_name()))?;
            if tree.files.contains_key(&key) || tree.folders.contains_key(&key) {
                return Err(refuse(ambiguous()));
            }
            // This does not follow a link, which is neither a file nor a folder here.
            let meta = entry.metadata()?;
            if is_link(&meta) {
                return Err(refuse(not_a_file()));
            }
            if meta.is_file() {
                let bytes = meta.len();
                tree.bytes = tree.bytes.saturating_add(bytes);
                tree.files.insert(key, Entry { path, bytes });
            } else if meta.is_dir() && group == Group::Output {
                pending.push(path.clone());
                tree.folders.insert(key, path);
            } else {
                return Err(refuse(not_a_file()));
            }
        }
    }
    Ok(tree)
}

/// Streams a regular file and returns its digest. Fails unless the file has the size
/// that `scan` saw and stays unchanged until the end.
fn read(
    path: &Path,
    bytes: u64,
    mut each: impl FnMut(&[u8]) -> io::Result<()>,
) -> Result<(String, Metadata)> {
    let refuse = |failure| refuse(path.display(), failure);
    let seen = path.symlink_metadata()?;
    if !seen.is_file() || is_link(&seen) {
        return Err(refuse(not_a_file()));
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let mut file = options.open(path).map_err(|error| refuse(error.into()))?;
    // The handle must point to the expected regular file, even on Windows.
    let opened = file.metadata()?;
    #[cfg(unix)]
    let same = same_file(&seen, &opened);
    #[cfg(not(unix))]
    let same = true; // The open flag never follows a link, and exFAT has no file IDs.
    if !same || !opened.is_file() || is_link(&opened) || opened.len() != bytes {
        return Err(refuse(changed()));
    }
    let mut hash = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    let mut done = 0;
    loop {
        let n = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        if done == 0 && buffer[..n].starts_with(FINDER_ALIAS) {
            return Err(refuse(not_a_file()));
        }
        done += n as u64;
        if done > bytes {
            break;
        }
        hash.update(&buffer[..n]);
        each(&buffer[..n])?;
    }
    let after = file.metadata()?;
    if done != bytes || after.len() != bytes || after.modified().ok() != opened.modified().ok() {
        return Err(refuse(changed()));
    }
    Ok((hex(hash), opened))
}

/// Writes a copy to a new file, and flushes it unless a tool can make it again. A full flush
/// takes much longer and covers the whole drive, so only the `last` copy needs one.
fn copy(group: Group, source: &Path, bytes: u64, dest: &Path, last: bool) -> Result<()> {
    let mut output = File::create_new(dest)?;
    let (_, meta) = read(source, bytes, |chunk| output.write_all(chunk))?;
    if let Ok(modified) = meta.modified() {
        output.set_modified(modified)?;
    }
    if group == Group::Output {
        return Ok(());
    }
    if last {
        output.sync_all()?;
    } else {
        hand_over(&output)?;
    }
    Ok(())
}

/// Links staged files, which are named by position, into the profile. `folders` lists
/// the ones already there, so new files join them whatever the case of their names.
fn publish(
    stage: &Path,
    dir: &Path,
    folders: &mut BTreeMap<String, String>,
    fresh: &[(&str, &Entry)],
) -> Result<()> {
    let mut added = Added::default();
    for (index, (key, file)) in fresh.iter().enumerate() {
        let mut parent = String::new();
        let mut names = file.path.split('/');
        // The key has one separator less than names, which leaves the file's own name.
        for (end, _) in key.match_indices('/') {
            let name = names.next().unwrap_or_default();
            parent = match folders.get(&key[..end]) {
                Some(known) if same_name(known, &join(&parent, name)) => known.clone(),
                Some(_) => return Err(refuse(&file.path, ambiguous())),
                None => {
                    let new = join(&parent, name);
                    let path = dir.join(&new);
                    fs::create_dir(&path).map_err(|error| explain(&file.path, error))?;
                    added.folders.push(path);
                    folders.insert(key[..end].to_owned(), new.clone());
                    new
                }
            };
        }
        let staged = stage.join(index.to_string());
        let dest = dir.join(join(&parent, names.next().unwrap_or_default()));
        fs::hard_link(&staged, &dest).map_err(|error| explain(&file.path, error))?;
        added.files.push((staged, dest));
    }
    added.files.clear();
    added.folders.clear();
    Ok(())
}

/// Files and folders that an unfinished import has added. Takes them back when dropped.
#[derive(Default)]
struct Added {
    files: Vec<(PathBuf, PathBuf)>,
    folders: Vec<PathBuf>,
}
impl Drop for Added {
    fn drop(&mut self) {
        for (staged, dest) in &self.files {
            // Leave a file that something else has put there since.
            #[cfg(unix)]
            let ours = matches!(
                (staged.symlink_metadata(), dest.symlink_metadata()),
                (Ok(a), Ok(b)) if same_file(&a, &b)
            );
            #[cfg(windows)]
            let ours = matches!(
                (crate::deployment::path_id(staged), crate::deployment::path_id(dest)),
                (Ok(a), Ok(b)) if a == b
            );
            if ours {
                if let Err(error) = fs::remove_file(dest) {
                    logs::error(format!("Profile data: {}: {error}", dest.display()));
                }
            }
        }
        for folder in self.folders.iter().rev() {
            // This only removes empty folders.
            if let Err(error) = fs::remove_dir(folder) {
                logs::error(format!("Profile data: {}: {error}", folder.display()));
            }
        }
    }
}

/// Creates one folder if it is missing. Its parent must exist.
pub(crate) fn ensure(dir: &Path) -> Result<()> {
    match fs::create_dir(dir) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => Err(error.into()),
        _ if real_directory(dir) => Ok(()),
        _ => Err(refuse(dir.display(), bad_library())),
    }
}

/// Files that Finder and Explorer add to folders by themselves.
fn is_clutter(name: &str) -> bool {
    name.starts_with("._")
        || [".DS_Store", "Icon\r", "desktop.ini", "Thumbs.db"]
            .iter()
            .any(|known| known.eq_ignore_ascii_case(name))
}

fn is_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// Comparison keys also merge names that are only similar. This allows for case, and
/// for accents that some Mac drives store in another form.
fn same_name(a: &str, b: &str) -> bool {
    let fold = |name: &str| name.nfc().flat_map(char::to_lowercase).collect::<String>();
    fold(a) == fold(b)
}

/// Both paths are canonical.
fn is_inside(path: &Path, folder: &Path) -> bool {
    path.ancestors().any(|dir| same_folder(dir, folder))
}

/// Compares identities, since one folder can have several spellings.
#[cfg(unix)]
fn same_folder(a: &Path, b: &Path) -> bool {
    matches!((a.metadata(), b.metadata()), (Ok(a), Ok(b)) if same_file(&a, &b))
}
#[cfg(not(unix))]
fn same_folder(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

#[cfg(unix)]
fn same_file(a: &Metadata, b: &Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev() && a.ino() == b.ino()
}

fn refuse(path: impl Display, failure: Failure) -> Failure {
    failure.about(plain_path(&path.to_string()))
}

fn explain(path: &str, error: io::Error) -> Failure {
    if error.kind() == ErrorKind::AlreadyExists {
        refuse(path, name_taken())
    } else {
        error.into()
    }
}

fn bad_id() -> Failure {
    Failure::new(
        "INVALID_PROFILE",
        "This profile cannot have its own folder. Reload the profile list or create a new profile.",
    )
}
fn bad_library() -> Failure {
    Failure::new(
        "INVALID_LIBRARY",
        "A library or profile folder is a link or a file. Put a real folder in its place.",
    )
}
fn not_a_file() -> Failure {
    Failure::new(
        "UNSAFE_FILE",
        "This folder has a link, alias or special file where a regular file belongs. Nothing here can be copied until it is gone.",
    )
}
fn unsafe_name() -> Failure {
    Failure::new(
        "UNSAFE_NAME",
        "A file or folder name here does not work on Windows. Nothing here can be copied until you rename it.",
    )
}
fn ambiguous() -> Failure {
    Failure::new(
        "AMBIGUOUS_NAME",
        "Some names here are too similar for Windows to tell apart. Nothing here can be copied until you rename one.",
    )
}
fn name_taken() -> Failure {
    Failure::new(
        "FILE_EXISTS",
        "The profile already has something else under one of these names. Move either copy elsewhere and try again. Nothing was imported.",
    )
}
fn changed() -> Failure {
    Failure::new(
        "FILE_CHANGED",
        "A file changed while it was being copied. Close the game and other tools, then try again.",
    )
}
fn too_large() -> Failure {
    Failure::new(
        "PROFILE_LIMIT",
        "This would exceed 50,000 files, 32 GB, or 16 MB for an INI file or plugin list. Choose a smaller folder. Nothing was imported.",
    )
}
