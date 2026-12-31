//! Where the library is. It starts next to the catalogue and can move to another drive.
//!
//! A text file next to the catalogue, with the extension `library-folder`, then names the folder.
//! If that folder is gone, most likely because its drive is, Atrium does not open the catalogue
//! instead of starting with an empty library.
use crate::{
    deployment::{free, on_one_drive},
    folders,
    journal::{checkpoint, hand_over, hand_over_folder, is_link, put, retry, sync_folder},
    library::{self, digest_of, Progress},
    logs,
    preview::real_directory,
    unpack::{
        hex, report,
        threads::{count, lock as held, Shared, FOLDER},
        Report,
    },
    Failure, Result, Store,
};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const NAME: &str = "Atrium library";
const LOCK: &str = "writer.lock";
/// A library that is on its way to this folder.
const STAGE: &str = ".atrium-library-";
const MOVING: &str = "Moving the library";
const CHUNK: usize = 1 << 20;
/// Opening a file takes about as long as reading this much, so that the time left is about right.
pub(crate) const OPENING: u64 = 256 << 10;
const MISSING: Failure = Failure::new(
    "LIBRARY_MISSING",
    "The folder of the library is gone. Connect its drive, or show Atrium where the folder is now.",
);
const PLACE: Failure = Failure::new(
    "INVALID_PLACE",
    "Choose a folder on a local drive that is not inside the library, Skyrim or the folder that you deploy to.",
);

fn pointer(catalogue: &Path) -> PathBuf {
    catalogue.with_extension("library-folder")
}
/// Names the new folder while a move gives the library its new name. See `settle`.
fn next(catalogue: &Path) -> PathBuf {
    catalogue.with_extension("library-next")
}
fn is_there(library: &Path) -> bool {
    library.is_absolute() && real_directory(&library.join("blobs"))
}
/// The folder that such a file names.
fn named(file: &Path) -> Result<Option<PathBuf>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text.trim_end_matches(['\r', '\n']).into())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}
/// The folder of the library that belongs to a catalogue.
pub(crate) fn of(catalogue: &Path) -> Result<PathBuf> {
    match named(&pointer(catalogue))? {
        Some(folder) => is_there(&folder).then_some(folder).ok_or(MISSING),
        None => Ok(catalogue.with_extension("library")),
    }
}
/// Writes such a file. It is only on the drive for good after `flush`.
fn point(file: &Path, folder: &Path) -> Result<()> {
    let text = folder.to_str().ok_or(PLACE)?;
    let parent = file.parent().unwrap_or(file);
    let mut new = tempfile::NamedTempFile::new_in(parent)?;
    new.write_all(text.as_bytes())?;
    new.as_file().sync_all()?;
    Ok(put(new, file)?)
}
fn flush(file: &Path) -> Result<()> {
    Ok(sync_folder(file.parent().unwrap_or(file))?)
}
/// Ends a move that was interrupted after the library got its new name, but before the catalogue
/// knew that. Nothing may have the catalogue open.
pub(crate) fn settle(catalogue: &Path) -> Result<()> {
    let next = next(catalogue);
    let Some(folder) = named(&next)? else {
        return Ok(());
    };
    if is_there(&folder) && !of(catalogue).is_ok_and(|old| is_there(&old)) {
        // The new name has to last before the catalogue counts on it. A drive that cannot promise
        // that is no reason to stay closed.
        let parent = folder.parent().unwrap_or(&folder);
        let lasts = hand_over_folder(parent).and_then(|()| sync_folder(&folder));
        let pointer = pointer(catalogue);
        point(&pointer, &folder)?;
        if let Err(failure) = lasts.map_err(Failure::from).and_then(|()| flush(&pointer)) {
            logs::error(format!("Place of the library: {}", failure.message));
        }
    }
    Ok(fs::remove_file(next)?)
}

/// Where the library was before it moved. Whatever still waits for it there must not make a new
/// one. Atrium starts again right after a move, which ends this.
static LEFT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
pub(crate) fn has_left(library: &Path) -> bool {
    held(&LEFT).iter().any(|left| left == library)
}
fn leave(library: &Path) {
    held(&LEFT).push(library.to_owned());
}
fn come_back(library: &Path) {
    held(&LEFT).retain(|left| left != library);
}

/// How many files to read at once. More than one only makes a hard disk slower. A drive that does
/// not say what it is counts as one.
pub(crate) fn at_once(folders: &[PathBuf]) -> usize {
    let most = match folders.iter().all(|folder| has_no_disk(folder)) {
        true => count(),
        false => 1,
    };
    let text = format!("The library is read with {most} files at once");
    logs::write(logs::Level::Info, logs::Source::Atrium, text);
    most
}
/// Whether this drive reads a file just as fast wherever it is.
#[cfg(windows)]
fn has_no_disk(folder: &Path) -> bool {
    use std::{
        os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
        path::{Component, Prefix},
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const SEEK_PENALTY: u32 = 7;
    let letter = match folder.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => char::from(letter),
            _ => return false,
        },
        _ => return false,
    };
    // This asks for no access to the drive, which only administrators have.
    let mut options = File::options();
    options.read(true).access_mode(0);
    let Ok(drive) = options.open(format!(r"\\.\{letter}:")) else {
        return false;
    };
    // The property, a zero for a usual question, and room for more that this one does not need.
    let question = [SEEK_PENALTY, 0, 0];
    // The version, the size, and whether it has to move a head, which is one byte.
    let mut answer = [0u32; 3];
    let mut length = 0;
    // SAFETY: the handle and both buffers outlive the call, with their sizes in bytes.
    let done = unsafe {
        DeviceIoControl(
            drive.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            question.as_ptr().cast(),
            size_of_val(&question) as u32,
            answer.as_mut_ptr().cast(),
            size_of_val(&answer) as u32,
            &mut length,
            std::ptr::null_mut(),
        )
    };
    done != 0 && length >= 9 && answer[2].to_le_bytes()[0] == 0
}
/// Every Mac that Atrium is made on has an SSD.
#[cfg(not(windows))]
fn has_no_disk(_: &Path) -> bool {
    true
}

/// Says where the library is now, after its drive got another letter or somebody moved the folder.
/// Nothing may have the catalogue open.
pub fn find(catalogue: &Path, folder: &Path) -> Result<()> {
    let inside = folder.join(NAME);
    let folder = if inside.is_dir() {
        inside
    } else {
        folder.to_owned()
    };
    let is_library = ["archives", "blobs"]
        .iter()
        .all(|name| real_directory(&folder.join(name)));
    if !is_library || !folder.is_absolute() {
        return Err(Failure::new(
            "NOT_A_LIBRARY",
            "This folder is no Atrium library. Choose the one that has the folders archives and blobs.",
        ));
    }
    point(&pointer(catalogue), &folder)
}

/// Every folder and file inside, folders first.
pub(crate) fn walk(root: &Path) -> Result<(Vec<PathBuf>, Vec<(PathBuf, u64)>)> {
    walk_without(root, |_, _| false)
}
/// The same without what `skip` answers true for, by its path and whether it is a link.
fn walk_without(
    root: &Path,
    skip: impl Fn(&Path, bool) -> bool,
) -> Result<(Vec<PathBuf>, Vec<(PathBuf, u64)>)> {
    let (mut folders, mut files) = (vec![PathBuf::new()], Vec::new());
    let mut at = 0;
    while let Some(folder) = folders.get(at).cloned() {
        at += 1;
        for entry in fs::read_dir(root.join(&folder))? {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            let meta = entry.metadata()?;
            if skip(&path, is_link(&meta)) {
                continue;
            }
            if meta.is_dir() {
                folders.push(path);
            } else if meta.is_file() {
                if path != Path::new(LOCK) {
                    files.push((meta.modified()?, path, meta.len()));
                }
            } else {
                return Err(Failure::new(
                    "INVALID_LIBRARY",
                    "The library has a link in it. Remove it first.",
                )
                .about(path.display()));
            }
        }
    }
    // A hard disk has the files of one mod beside each other, while their names are in no order.
    files.sort();
    let files = files.into_iter().map(|(_, path, bytes)| (path, bytes));
    Ok((folders, files.collect()))
}

/// Copies a file, and reads the copy again.
fn copy(from: &Path, to: &Path, shared: &Shared) -> Result<()> {
    let mut input = File::open(from)?;
    let mut out = File::create_new(to)?;
    let mut wrote = Sha256::new();
    let mut buffer = vec![0; CHUNK];
    loop {
        shared.go_on()?;
        let n = input.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n])?;
        wrote.update(&buffer[..n]);
        shared.add(n as u64);
    }
    out.set_modified(input.metadata()?.modified()?)?;
    hand_over(&out)?;
    drop(out);
    arrived(to, &hex(wrote), shared)
}
fn arrived(copy: &Path, digest: &str, shared: &Shared) -> Result<()> {
    match digest_of(copy, shared)? {
        Some(found) if found == digest => Ok(()),
        _ => Err(Failure::new(
            "DAMAGED_COPY",
            "The new drive did not keep a file as it was written. The library stays where it is.",
        )),
    }
}
/// Deletes what a move left here that never came to its end, such as after a power cut.
fn clear(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(STAGE);
        if ours && real_directory(&entry.path()) {
            remove(&entry.path());
        }
    }
}
fn remove(library: &Path) {
    if let Err(error) = fs::remove_dir_all(library) {
        logs::error(format!(
            "An old folder of the library is still there: {error}"
        ));
    }
}

impl Store {
    pub(crate) fn catalogue(&self) -> PathBuf {
        // Only a catalogue in memory has none, which Atrium never opens.
        self.0.path().map(PathBuf::from).unwrap_or_default()
    }
    pub fn library_folder(&self) -> &Path {
        &self.1
    }

    /// Moves the library into a folder that the user chose. On the same drive it only gets a new
    /// name. On another one, the old files go only after every file arrived, was read back and the
    /// catalogue knows the new place.
    pub fn move_library(
        &mut self,
        to: &Path,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<()> {
        let event = self.2.begin("library", "Library", None);
        let result = self.move_to(to, &mut progress);
        event.end(result)
    }
    fn move_to(&mut self, to: &Path, progress: &mut Report<'_>) -> Result<()> {
        if !self.open_runs()?.is_empty() {
            return Err(Failure::new(
                "PROGRAM_RUNNING",
                "Skyrim or a tool that Atrium started is still running. Close it, then try again.",
            ));
        }
        let mut guard = library::lock(&self.1)?;
        if !to.is_absolute() || !real_directory(to) {
            return Err(PLACE);
        }
        let to = fs::canonicalize(to)?;
        let mut taken = vec![fs::canonicalize(&self.1)?];
        let sql = "SELECT folder FROM deployment";
        let target: Option<String> = self.0.query_row(sql, [], |r| r.get(0)).optional()?;
        taken.extend(target.map(PathBuf::from));
        taken.extend(self.selected_game()?.map(|game| PathBuf::from(game.folder)));
        let new = to.join(NAME);
        if new.to_str().is_none() || taken.iter().any(|folder| to.starts_with(folder)) {
            return Err(PLACE);
        }
        if new.try_exists()? {
            return Err(Failure::new(
                "PLACE_TAKEN",
                "This folder already has an Atrium library in it. Choose another one.",
            ));
        }
        clear(&to);
        let one_drive = on_one_drive(&self.1, &to)?;
        if one_drive {
            report(progress, MOVING, 0, 0)?;
            if self.rename_library(&new, guard)? {
                return Ok(());
            }
            guard = library::lock(&self.1)?;
        }
        let links = one_drive && checkpoint("link").is_ok();
        self.bring_library(&to, &new, links, guard, progress)
    }

    /// Gives the folder of the library its new name, which takes no time however much is in it.
    /// Answers false if that does not work, such as on Windows while a file in it is open.
    fn rename_library(&mut self, new: &Path, guard: File) -> Result<bool> {
        let (catalogue, old) = (self.catalogue(), self.1.clone());
        let next = next(&catalogue);
        point(&next, new)?;
        flush(&next)?;
        // Windows renames no folder with an open file in it, and the lock is one. Nobody else gets
        // it from here on.
        leave(&old);
        drop(guard);
        let rename = || checkpoint("rename").and_then(|()| fs::rename(&old, new));
        if let Err(error) = retry(rename) {
            come_back(&old);
            let text = format!("The library gets links, since it could not be renamed: {error}");
            logs::write(logs::Level::Info, logs::Source::Atrium, text);
            fs::remove_file(next)?;
            return Ok(false);
        }
        come_back(new);
        self.1 = new.to_owned();
        // If this fails, the next start does it.
        if let Err(failure) = settle(&catalogue) {
            logs::error(format!("Place of the library: {}", failure.message));
        }
        Ok(true)
    }

    /// Copies the library, or links its files if both places are on one drive, and then deletes the
    /// old one.
    fn bring_library(
        &mut self,
        to: &Path,
        new: &Path,
        links: bool,
        guard: File,
        progress: &mut Report<'_>,
    ) -> Result<()> {
        let old = self.1.clone();
        let (folders, files) = {
            // They only are other names, and Atrium makes them again.
            let named = self.named_files()?;
            walk_without(&old, |path, link| {
                folders::is_name(path, link) || named.contains(path)
            })?
        };
        let total: u64 = files.iter().map(|(_, bytes)| bytes).sum();
        if !links && free(to).is_some_and(|free| free < total) {
            return Err(Failure::new(
                "NO_SPACE",
                "This drive does not have enough space for the library.",
            ));
        }

        // It has another name until it is complete. What a stopped move left goes with it.
        let stage = tempfile::Builder::new().prefix(STAGE).tempdir_in(to)?;
        for folder in folders.iter().skip(1) {
            fs::create_dir(stage.path().join(folder))?;
        }
        let bring = |shared: &Shared, (path, bytes): &(PathBuf, u64)| {
            let (from, to) = (old.join(path), stage.path().join(path));
            // This way a deployed file stays a link into the library.
            if links && fs::hard_link(&from, &to).is_ok() {
                shared.add(2 * bytes);
            } else {
                copy(&from, &to, shared).map_err(|failure| match failure.code {
                    "DISK_FULL" | "CANCELLED" => failure,
                    _ => failure.about(path.display()),
                })?;
            }
            shared.add(OPENING);
            Ok(())
        };
        let work = 2 * total + files.len() as u64 * OPENING;
        let most = at_once(&[old.clone(), to.to_owned()]).min(FOLDER);
        Shared::default().each(most, &files, bring, MOVING, work, progress)?;
        // One flush for all of them takes far less time than one for each. It has to be before the
        // old files go.
        for folder in &folders {
            hand_over_folder(&stage.path().join(folder))?;
        }
        let stage = stage.keep();
        if let Err(error) = retry(|| fs::rename(&stage, new)) {
            remove(&stage);
            return Err(error.into());
        }
        let pointer = pointer(&self.catalogue());
        let there = hand_over_folder(to).and_then(|()| sync_folder(new));
        let known = there
            .map_err(Failure::from)
            .and_then(|()| point(&pointer, new));
        if let Err(failure) = known {
            remove(new);
            return Err(failure);
        }
        // Another window that still looks at the old place finds it locked, and then gone.
        leave(&old);
        come_back(new);
        self.1 = new.to_owned();
        // After a power cut, the catalogue could look for the old files again.
        if let Err(failure) = flush(&pointer) {
            logs::error(format!("The old library stays: {}", failure.message));
            return Ok(());
        }
        let delete = |shared: &Shared, (path, _): &(PathBuf, u64)| {
            let _ = fs::remove_file(old.join(path));
            shared.add(1);
            Ok(())
        };
        let mut tell = |step: Progress| {
            progress(Progress {
                cancellable: false,
                ..step
            });
            true
        };
        let (what, all) = ("Removing the old files", files.len() as u64);
        Shared::default().each(FOLDER, &files, delete, what, all, &mut tell)?;
        drop(guard);
        remove(&old);
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{journal::probe::PROBE, plugins::tests::World};
    use std::time::{Duration, SystemTime};

    /// As on a drive that refuses these: `rename` for a new name, and `link` for links as well, so
    /// that everything is copied as to another drive.
    pub(crate) fn refusing<T>(what: &'static [&str], work: impl FnOnce() -> T) -> T {
        PROBE.set(Some(Box::new(move |name| match what.contains(&name) {
            true => Err(ErrorKind::Unsupported.into()),
            false => Ok(()),
        })));
        let done = work();
        PROBE.set(None);
        done
    }
    fn count_in(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn the_library_moves_and_is_found_again() {
        let mut world = World::new();
        world.add("Oak", &[("a.dds", b"one"), ("deep/b.dds", b"two")]);
        let dir = world.dir.path().canonicalize().unwrap();
        let catalogue = world.store.catalogue();
        let old = world.store.1.clone();
        let (first, second) = (dir.join("First"), dir.join("Second"));
        for folder in [&first, &second] {
            fs::create_dir(folder).unwrap();
        }
        let stopped = world.store.move_library(&first, |_| false).unwrap_err();
        assert_eq!(stopped.code, "CANCELLED");
        assert_eq!(fs::read_dir(&first).unwrap().count(), 0);
        let inside = world
            .store
            .move_library(&old.join("blobs"), |_| true)
            .unwrap_err();
        assert_eq!(inside.code, "INVALID_PLACE");

        let data = dir.join("Data");
        fs::create_dir(&data).unwrap();
        world.store.choose_target(&data).unwrap();
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        world.store.apply_deployment(&plan.id, |_| true).unwrap();

        world.store.move_library(&first, |_| true).unwrap();
        assert!(!old.exists());
        // The deployed files are still links.
        let blob = first
            .join(NAME)
            .join("blobs")
            .join(hex(Sha256::new_with_prefix("one")));
        assert!(crate::preview::is_linked(&data.join("a.dds"), &blob));
        assert_eq!(world.store.1, first.join(NAME));
        assert_eq!(world.store.verify(|_| true).unwrap().damaged, []);
        world.store.look_after().unwrap();
        assert_eq!(crate::backups::list(&catalogue).len(), 1);
        world.add("Ash", &[("c.dds", b"three")]);

        // The drive is gone, and then it has another name.
        fs::rename(first.join(NAME), second.join(NAME)).unwrap();
        assert_eq!(
            Store::open(&catalogue).err().unwrap().code,
            "LIBRARY_MISSING"
        );
        assert!(!first.join(NAME).exists() && !old.exists());
        assert_eq!(find(&catalogue, &first).unwrap_err().code, "NOT_A_LIBRARY");
        find(&catalogue, &second).unwrap();
        let store = Store::open(&catalogue).unwrap();
        assert_eq!(store.verify(|_| true).unwrap().damaged, []);
    }

    #[test]
    fn a_move_to_another_drive_copies_all_or_nothing() {
        const COPY: &[&str] = &["rename", "link"];
        let mut world = World::new();
        let files: Vec<_> = (0..40)
            .map(|n| (format!("{n}.dds"), vec![n; 5000]))
            .collect();
        let files: Vec<_> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
        world.add("Oak", &files);
        let dir = world.dir.path().canonicalize().unwrap();
        let (catalogue, old) = (world.store.catalogue(), world.store.1.clone());
        let to = dir.join("Other drive");
        // What a move left that was killed, and something of the user.
        let left = to.join(format!("{STAGE}abc"));
        fs::create_dir_all(left.join("blobs")).unwrap();
        fs::write(left.join("blobs/half"), "ha").unwrap();
        fs::write(to.join("mine.txt"), "mine").unwrap();
        let still_there = |world: &World| {
            assert_eq!(count_in(&to), 1);
            assert_eq!(world.store.1, old);
            let store = Store::open(&catalogue).unwrap();
            assert_eq!(store.1.canonicalize().unwrap(), old.canonicalize().unwrap());
            assert_eq!(store.verify(|_| true).unwrap().damaged, []);
        };

        // Cancelled when the last file has arrived, and at the start.
        for at in [0, 1] {
            let go_on = |step: Progress| at == 1 && step.done == 0;
            let stopped = refusing(COPY, || world.store.move_library(&to, go_on));
            assert_eq!(stopped.unwrap_err().code, "CANCELLED");
            still_there(&world);
        }
        // A file that cannot be copied, as on a full drive.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let blob = old
                .join("blobs")
                .join(hex(Sha256::new_with_prefix([7; 5000])));
            let allow = |mode| fs::set_permissions(&blob, fs::Permissions::from_mode(mode));
            allow(0o000).unwrap();
            let failed = refusing(COPY, || world.store.move_library(&to, |_| true));
            let message = failed.unwrap_err().message;
            assert!(message.starts_with("blobs"), "{message}");
            allow(0o644).unwrap();
            still_there(&world);
        }

        let blob = |root: &Path| {
            root.join("blobs")
                .join(hex(Sha256::new_with_prefix([1; 5000])))
        };
        let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let file = File::options().write(true).open(blob(&old)).unwrap();
        file.set_modified(date).unwrap();
        drop(file);
        let mut seen = Vec::new();
        let moved = refusing(COPY, || {
            world.store.move_library(&to, |step| {
                seen.push((step.stage, step.done, step.total, step.cancellable));
                true
            })
        });
        moved.unwrap();
        // It can be stopped until the old files go.
        let split = seen.iter().position(|step| step.0 != MOVING).unwrap();
        assert!(seen[1..split].iter().all(|step| step.3 && step.1 <= step.2));
        assert_eq!(seen[split - 1].1, seen[split - 1].2);
        assert!(seen[split..].iter().all(|step| !step.3));
        let new = to.join(NAME);
        assert!(!old.exists() && count_in(&to) == 2);
        assert_eq!(blob(&new).metadata().unwrap().modified().unwrap(), date);
        let store = Store::open(&catalogue).unwrap();
        assert_eq!(store.1, new);
        assert_eq!(store.verify(|_| true).unwrap().damaged, []);

        // Something that still waits for the old place does not make a new library there.
        assert_eq!(library::lock(&old).unwrap_err().code, "LIBRARY_BUSY");
        assert!(!old.exists());
    }

    #[test]
    fn a_copy_with_one_changed_byte_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let [from, to] = ["from", "to"].map(|name| dir.path().join(name));
        let mut bytes = vec![7; 3 << 20];
        fs::write(&from, &bytes).unwrap();
        let shared = Shared::default();
        copy(&from, &to, &shared).unwrap();
        assert!(fs::read(&to).unwrap() == bytes);
        let digest = hex(Sha256::new_with_prefix(&bytes));
        arrived(&to, &digest, &shared).unwrap();
        bytes[2 << 20] = 8;
        fs::write(&to, &bytes).unwrap();
        let failure = arrived(&to, &digest, &shared).unwrap_err();
        assert_eq!(failure.code, "DAMAGED_COPY");
    }

    #[test]
    fn a_new_name_is_enough_within_one_drive_and_survives_a_crash() {
        let mut world = World::new();
        world.add("Oak", &[("a.dds", b"one")]);
        let dir = world.dir.path().canonicalize().unwrap();
        let (catalogue, old) = (world.store.catalogue(), world.store.1.clone());
        let note = next(&catalogue);
        let open = |place: &Path| {
            let store = Store::open(&catalogue).unwrap();
            assert_eq!(
                store.1.canonicalize().unwrap(),
                place.canonicalize().unwrap()
            );
            assert_eq!(store.verify(|_| true).unwrap().damaged, []);
            assert!(!note.exists());
        };
        // Killed before the folder got its name, and right after that.
        let first = dir.join("First").join(NAME);
        fs::create_dir(dir.join("First")).unwrap();
        point(&note, &first).unwrap();
        open(&old);
        point(&note, &first).unwrap();
        fs::rename(&old, &first).unwrap();
        open(&first);
        // Another library in that place does not count while the own one is there.
        let other = dir.join("Other");
        fs::create_dir_all(other.join("blobs")).unwrap();
        point(&note, &other).unwrap();
        open(&first);

        // Windows renames no folder with an open file in it, so this gets links.
        world.store.1 = first.clone();
        let blob = |root: &Path| root.join("blobs").join(hex(Sha256::new_with_prefix("one")));
        let second = dir.join("Second");
        fs::create_dir(&second).unwrap();
        let reading = File::open(blob(&first)).unwrap();
        world.store.move_library(&second, |_| true).unwrap();
        drop(reading);
        open(&second.join(NAME));

        let own = dir.join("a.dds");
        fs::hard_link(blob(&second.join(NAME)), &own).unwrap();
        let third = dir.join("Third");
        fs::create_dir(&third).unwrap();
        refusing(&["rename"], || world.store.move_library(&third, |_| true)).unwrap();
        assert!(!second.join(NAME).exists());
        assert!(crate::preview::is_linked(&own, &blob(&third.join(NAME))));
        open(&third.join(NAME));
    }

    #[test]
    fn a_drive_says_how_many_files_to_read_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let most = at_once(std::slice::from_ref(&folder));
        println!("{most} at once");
        assert!([1, count()].contains(&most));
        assert_eq!(
            at_once(&[folder, "no drive".into()]),
            if cfg!(windows) { 1 } else { most }
        );
    }
}
