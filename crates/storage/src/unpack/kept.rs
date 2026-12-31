//! Everything in an archive, unpacked before anybody asked for it. In a 7z archive, the installer
//! often comes after everything else, and another program only unpacks a RAR archive as a whole.
//! The import takes the files from here then, instead of unpacking the archive again.
//!
//! They are in a folder of their own in the library, with a file in it that stays locked for as
//! long as somebody needs them. After Atrium was killed, the next start deletes the folder.
use super::{
    threads::{lock, Shared, FOLDER},
    unpack, Report, Room,
};
use crate::{journal::retry, Result};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::ErrorKind,
    path::Path,
    sync::Mutex,
};
use tempfile::TempDir;

pub(crate) const PREFIX: &str = "open-";
const LOCK: &str = "lock";

pub(crate) struct Kept {
    /// The digest and size of each file.
    files: Vec<(String, u64)>,
    /// For the copy of the archive that the import makes.
    copy: Mutex<Option<Room>>,
    // Goes first, since Windows does not delete a folder with an open file.
    _lock: File,
    dir: TempDir,
}

/// Whether somebody still needs the files in this folder.
pub(crate) fn in_use(dir: &Path) -> bool {
    File::open(dir.join(LOCK)).is_ok_and(|file| file.try_lock().is_err())
}

/// A new folder for `Kept::new`.
pub(crate) fn folder(inside: &Path) -> Result<(File, TempDir)> {
    let dir = tempfile::Builder::new().prefix(PREFIX).tempdir_in(inside)?;
    let file = File::create_new(dir.path().join(LOCK))?;
    file.try_lock().map_err(std::io::Error::from)?;
    Ok((file, dir))
}

impl Kept {
    pub(super) fn new(
        (file, dir): (File, TempDir),
        files: Vec<(String, u64)>,
        copy: Option<Room>,
    ) -> Self {
        Self {
            files,
            copy: Mutex::new(copy),
            _lock: file,
            dir,
        }
    }
    /// The import makes the copy now, and looks for the space itself.
    pub fn copying(&self) {
        lock(&self.copy).take();
    }
    pub(super) fn sizes(&self) -> Vec<u64> {
        self.files.iter().map(|(_, bytes)| *bytes).collect()
    }
    pub(crate) fn open(&self, i: usize) -> Result<File> {
        Ok(File::open(self.dir.path().join(&self.files[i].0))?)
    }
    /// Whether all files are still there. An import takes those that it needs.
    pub fn is_whole(&self) -> bool {
        let there = |(digest, bytes): &(String, u64)| {
            let meta = self.dir.path().join(digest).symlink_metadata();
            meta.is_ok_and(|meta| meta.is_file() && meta.len() == *bytes)
        };
        self.files.iter().all(there)
    }
    pub(super) fn digests(&self, wanted: &BTreeSet<usize>) -> HashMap<usize, String> {
        let digests = wanted.iter().map(|&i| (i, self.files[i].0.clone()));
        digests.collect()
    }
    /// Where the files are, if that is in the same staging area as this folder.
    pub(super) fn beside(&self, dir: &Path) -> Option<&Path> {
        let own = self.dir.path();
        (own.parent() == dir.parent()).then_some(own)
    }
    /// Moves the wanted files into another folder. Returns their digests.
    pub(super) fn give(
        &self,
        wanted: &BTreeSet<usize>,
        dir: &Path,
        f: &mut Report<'_>,
    ) -> Result<HashMap<usize, String>> {
        let files: HashSet<_> = wanted.iter().map(|&i| &self.files[i]).collect();
        let files: Vec<_> = files.into_iter().collect();
        let total = files.iter().map(|(_, bytes)| *bytes).sum();
        let work = |shared: &Shared, (digest, bytes): &&(String, u64)| {
            let from = self.dir.path().join(digest);
            match retry(|| fs::rename(&from, dir.join(digest))) {
                // Without a library, they are in the folder of the system.
                Err(error) if error.kind() == ErrorKind::CrossesDevices => {
                    unpack(&mut File::open(from)?, *bytes, dir)?;
                }
                moved => moved?,
            }
            shared.add(*bytes);
            Ok(())
        };
        Shared::default().each(FOLDER, &files, work, "Extracting files", total, f)?;
        Ok(self.digests(wanted))
    }
}

#[cfg(test)]
mod tests {
    use crate::{installer::Package, Metadata, Progress, Result, Store};
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod, SourceReader};
    use std::{
        fs::{self, File},
        path::{Path, PathBuf},
    };
    use tempfile::{tempdir, TempDir};

    const XML: &[u8] = b"<config><requiredInstallFiles><file source=\"Oak.esp\"/><folder source=\"textures\"/></requiredInstallFiles></config>";

    /// A 7z archive with one block, which has the installer behind everything else.
    fn pack(dir: &Path) -> PathBuf {
        let large: Vec<u8> = (0..9_000_000u32).flat_map(u32::to_le_bytes).collect();
        let files: [(&str, &[u8]); 6] = [
            ("textures/large.dds", &large),
            ("textures/a.dds", b"same"),
            ("textures/b.dds", b"same"),
            ("textures/empty.dds", b""),
            ("Oak.esp", b"plugin"),
            ("fomod/ModuleConfig.xml", XML),
        ];
        let path = dir.join("Oak.7z");
        let mut writer = ArchiveWriter::new(File::create(&path).unwrap()).unwrap();
        writer.set_content_methods(vec![EncoderMethod::COPY.into()]);
        let entries = files.map(|(name, _)| ArchiveEntry::new_file(name));
        let bodies = files.map(|(_, body)| SourceReader::new(body));
        writer
            .push_archive_entries(entries.into(), bodies.into())
            .unwrap();
        writer.finish().unwrap();
        path
    }
    struct World {
        dir: TempDir,
        store: Store,
    }
    impl World {
        fn new() -> Self {
            let dir = tempdir().unwrap();
            let store = Store::open(&dir.path().join("local.db")).unwrap();
            Self { dir, store }
        }
        fn staged(&self) -> usize {
            fs::read_dir(self.store.staging().unwrap()).unwrap().count()
        }
        fn open(&self, path: &Path, f: impl FnMut(Progress) -> bool) -> Result<Package> {
            Package::open_in(Some(&self.store.staging().unwrap()), path, None, f)
        }
        fn import(&mut self, package: &Package, version: &str) -> Result<String> {
            let details = Metadata {
                name: "Oak".into(),
                version: version.into(),
                author: String::new(),
                category: String::new(),
            };
            let done = self
                .store
                .import_package(package, details, &[], None, |_| true)?;
            Ok(done.variant_id)
        }
        /// What a version consists of, with the files in the library behind it.
        fn files(&self, id: &str) -> Vec<(String, u64, String)> {
            let files = self.store.list_files(id).unwrap().into_iter();
            let blobs = self.dir.path().join("local.library/blobs");
            files
                .map(|file| {
                    let blob = fs::metadata(blobs.join(&file.digest)).unwrap();
                    assert_eq!(blob.len(), file.bytes);
                    (file.path, file.bytes, file.digest)
                })
                .collect()
        }
    }

    #[test]
    fn what_was_unpacked_for_the_installer_becomes_the_mod() {
        let dir = tempdir().unwrap();
        let path = pack(dir.path());
        let (mut old, mut new) = (World::new(), World::new());
        let before = Package::open(&path, |_| true).unwrap();
        let after = new.open(&path, |_| true).unwrap();
        assert_eq!((old.staged(), new.staged()), (0, 1));
        assert_eq!(
            old.store.inspect_package(&before, None, &[]).unwrap(),
            new.store.inspect_package(&after, None, &[]).unwrap()
        );
        let id = old.import(&before, "1").unwrap();
        assert_eq!(new.import(&after, "1").unwrap(), id);
        assert_eq!(old.files(&id).len(), 5);
        assert_eq!(old.files(&id), new.files(&id));
        assert_eq!(new.store.verify(|_| true).unwrap().damaged, []);

        // Most files are gone from there, so this unpacks the archive again.
        new.store.remove_version(&id).unwrap();
        assert_eq!(new.import(&after, "1").unwrap(), id);
        assert_eq!(old.files(&id), new.files(&id));
        drop(after);
        assert_eq!(new.staged(), 0);
    }

    #[test]
    fn the_copy_for_the_library_is_made_ahead() {
        let dir = tempdir().unwrap();
        let path = pack(dir.path());
        let mut world = World::new();
        let staging = world.store.staging().unwrap();
        let package = world.open(&path, |_| true).unwrap();
        for stops in [0, 1, 20, usize::MAX] {
            let mut asked = 0;
            let done = package.unpack(&staging, true, |step| {
                assert_eq!(step.stage, "Copying archive");
                asked += 1;
                asked <= stops
            });
            // The first folder has the files.
            assert_eq!(world.staged(), 1 + usize::from(done.is_ok()));
            let stopped = done.is_err_and(|failure| failure.code == "CANCELLED");
            assert_eq!(stopped, stops < usize::MAX);
        }
        // Once is enough.
        package.unpack(&staging, true, |_| false).unwrap();

        // An import that was stopped has used it up, so the next one makes its own.
        let details = || Metadata {
            name: "Oak".into(),
            version: "1".into(),
            author: String::new(),
            category: String::new(),
        };
        let stopped = world
            .store
            .import_package(&package, details(), &[], None, |_| false);
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
        let mut copied = 0;
        let done = world
            .store
            .import_package(&package, details(), &[], None, |step| {
                copied += usize::from(step.stage == "Copying archive");
                true
            });
        assert!(copied > 0);
        world
            .store
            .remove_version(&done.unwrap().variant_id)
            .unwrap();
        drop(package);

        // Nothing reads the archive again after that.
        let package = world.open(&path, |_| true).unwrap();
        package.unpack(&staging, true, |_| true).unwrap();
        fs::remove_file(&path).unwrap();
        let id = world.import(&package, "1").unwrap();
        assert_eq!(world.files(&id).len(), 5);
        assert_eq!(world.store.verify(|_| true).unwrap().damaged, []);
        drop(package);

        // Many can wait to be installed again, and only the one that is open takes up space.
        world.store.stored_archive(&id).unwrap();
        assert_eq!(world.staged(), 0);
        let again = world.store.stored_package(&id, |_| true).unwrap();
        assert_eq!(world.staged(), 1);
        again.unpack(&staging, true, |_| true).unwrap();
        // The library has the archive, so nobody copies it.
        assert_eq!(world.staged(), 1);
        drop(again);
        assert_eq!(world.staged(), 0);
    }

    #[test]
    fn nothing_stays_behind_after_a_stop_or_a_kill() {
        let dir = tempdir().unwrap();
        let path = pack(dir.path());
        let mut world = World::new();
        let mut stops = 0;
        let package = loop {
            let mut asked = 0;
            let opened = world.open(&path, |step| {
                // The archive is read in many steps before, and all of them do the same.
                asked += usize::from(step.stage == "Reading installer");
                asked <= stops
            });
            match opened {
                Ok(package) => break package,
                Err(failure) => assert_eq!(failure.code, "CANCELLED"),
            }
            assert_eq!(world.staged(), 0, "stopped after {stops}");
            stops += 1;
        };
        assert!(stops >= 2);

        // A kill at any point leaves a folder that nobody holds the lock of, or without one.
        let staging = world.store.staging().unwrap();
        for (folder, file) in [("open-1", super::LOCK), ("open-2", "digest")] {
            fs::create_dir(staging.join(folder)).unwrap();
            fs::write(staging.join(folder).join(file), "").unwrap();
        }
        // Another window clears those, but not what this one has open.
        Store::open(&world.dir.path().join("local.db")).unwrap();
        assert_eq!(world.staged(), 1);
        let id = world.import(&package, "1").unwrap();
        assert_eq!(world.files(&id).len(), 5);
    }

    #[test]
    fn a_damaged_archive_fails_as_it_did_before() {
        let dir = tempdir().unwrap();
        let path = pack(dir.path());
        let mut bytes = fs::read(&path).unwrap();
        bytes[1_000_000] ^= 1;
        fs::write(&path, bytes).unwrap();
        let mut world = World::new();
        let old = Package::open(&path, |_| true);
        let new = world.open(&path, |_| true);
        assert_eq!(world.staged(), 0);
        let mut code = |opened: Result<Package>| {
            let done = opened.and_then(|package| world.import(&package, "1"));
            done.unwrap_err().code
        };
        assert_eq!(code(old), "BAD_ZIP");
        assert_eq!(code(new), "BAD_ZIP");
        assert_eq!(world.staged(), 0);
    }
}
