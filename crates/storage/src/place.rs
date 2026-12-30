//! Where the library is. It starts next to the catalogue and can move to another drive.
//!
//! A text file next to the catalogue, with the extension `library-folder`, then names the folder.
//! If that folder is gone, most likely because its drive is, Atrium does not open the catalogue
//! instead of starting with an empty library.
use crate::{
    deployment::{free, on_one_drive},
    folders,
    journal::{is_link, retry},
    library::{self, Progress},
    preview::real_directory,
    unpack::{hex, report},
    Failure, Result, Store,
};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const NAME: &str = "Atrium library";
const LOCK: &str = "writer.lock";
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
/// The folder of the library that belongs to a catalogue.
pub(crate) fn of(catalogue: &Path) -> Result<PathBuf> {
    match fs::read_to_string(pointer(catalogue)) {
        Ok(text) => {
            let folder = PathBuf::from(text.trim_end_matches(['\r', '\n']));
            let there = folder.is_absolute() && real_directory(&folder.join("blobs"));
            there.then_some(folder).ok_or(MISSING)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            Ok(catalogue.with_extension("library"))
        }
        Err(error) => Err(error.into()),
    }
}
fn point(catalogue: &Path, folder: &Path) -> Result<()> {
    let text = folder.to_str().ok_or(PLACE)?;
    let parent = catalogue.parent().unwrap_or(catalogue);
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(pointer(catalogue))
        .map_err(|error| error.error)?;
    Ok(())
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
    point(catalogue, &folder)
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
                    files.push((path, meta.len()));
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
    Ok((folders, files))
}

impl Store {
    pub(crate) fn catalogue(&self) -> PathBuf {
        // Only a catalogue in memory has none, which Atrium never opens.
        self.0.path().map(PathBuf::from).unwrap_or_default()
    }
    pub fn library_folder(&self) -> &Path {
        &self.1
    }

    /// Moves the library into a folder that the user chose. The old one goes only after every file
    /// arrived, was read back and the catalogue knows the new place.
    pub fn move_library(
        &mut self,
        to: &Path,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<()> {
        let mut event = self.2.begin("library", "Library", None);
        let result = self.move_to(to, &mut progress);
        if let Ok(files) = &result {
            event.detail("files", *files);
        }
        event.end(result.map(drop))
    }
    fn move_to(&mut self, to: &Path, progress: &mut dyn FnMut(Progress) -> bool) -> Result<usize> {
        if !self.open_runs()?.is_empty() {
            return Err(Failure::new(
                "PROGRAM_RUNNING",
                "Skyrim or a tool that Atrium started is still running. Close it, then try again.",
            ));
        }
        let guard = library::lock(&self.1)?;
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
        let (folders, files) = {
            // They only are other names, and Atrium makes them again.
            let named = self.named_files()?;
            walk_without(&self.1, |path, link| {
                folders::is_name(path, link) || named.contains(path)
            })?
        };
        let total: u64 = files.iter().map(|(_, bytes)| bytes).sum();
        let one_drive = on_one_drive(&self.1, &to)?;
        if !one_drive && free(&to).is_some_and(|free| free < total) {
            return Err(Failure::new(
                "NO_SPACE",
                "This drive does not have enough space for the library.",
            ));
        }

        // It has another name until it is complete. What a stopped move left goes with it.
        let stage = tempfile::Builder::new()
            .prefix(".atrium-library-")
            .tempdir_in(&to)?;
        for folder in folders.iter().skip(1) {
            fs::create_dir(stage.path().join(folder))?;
        }
        let mut buffer = vec![0; 1 << 20];
        let mut done = 0;
        for (path, bytes) in &files {
            let (from, to) = (self.1.join(path), stage.path().join(path));
            // This way a deployed file stays a link into the library.
            if one_drive && fs::hard_link(&from, &to).is_ok() {
                done += 2 * bytes;
                report(progress, "Moving the library", done, 2 * total)?;
                continue;
            }
            let mut input = File::open(from)?;
            let mut out = File::options()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&to)?;
            let mut wrote = Sha256::new();
            loop {
                report(progress, "Moving the library", done, 2 * total)?;
                let n = input.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buffer[..n])?;
                wrote.update(&buffer[..n]);
                done += n as u64;
            }
            out.set_modified(input.metadata()?.modified()?)?;
            out.sync_all()?;
            drop(out);
            let mut arrived = Sha256::new();
            let mut copy = File::open(&to)?;
            loop {
                report(progress, "Moving the library", done, 2 * total)?;
                let n = copy.read(&mut buffer)?;
                if n == 0 {
                    break;
                }
                arrived.update(&buffer[..n]);
                done += n as u64;
            }
            if hex(wrote) != hex(arrived) {
                return Err(Failure::new(
                    "DAMAGED_COPY",
                    "The new drive did not keep a file as it was written. The library stays where it is.",
                )
                .about(path.display()));
            }
        }
        let stage = stage.keep();
        if let Err(error) = retry(|| fs::rename(&stage, &new)) {
            let _ = fs::remove_dir_all(&stage);
            return Err(error.into());
        }
        if let Err(failure) = point(&self.catalogue(), &new) {
            let _ = fs::remove_dir_all(&new);
            return Err(failure);
        }
        // Another window that still looks at the old place finds it locked, and then gone.
        let old = std::mem::replace(&mut self.1, new);
        for (path, _) in &files {
            let _ = fs::remove_file(old.join(path));
        }
        drop(guard);
        if let Err(error) = fs::remove_dir_all(&old) {
            crate::logs::error(format!(
                "The old folder of the library is still there: {error}"
            ));
        }
        Ok(files.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::tests::World;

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
        let stopped = world
            .store
            .move_library(&first, |step| step.done == 0)
            .unwrap_err();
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
}
