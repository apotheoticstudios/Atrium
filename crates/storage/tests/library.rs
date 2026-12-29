use atrium_storage::{installer::Package, Action, Metadata, NexusFile, Progress, Store};
use serde_json::json;
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

fn setup() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let store = Store::open(&dir.path().join("local.db")).unwrap();
    (dir, store)
}
fn make(dir: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join("input.zip");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for (name, content) in entries {
        zip.start_file(
            *name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap();
    path
}
fn details(version: &str) -> Metadata {
    Metadata {
        name: "Pines".into(),
        version: version.into(),
        author: String::new(),
        category: "Trees".into(),
    }
}
fn count(dir: &TempDir, sub: &str) -> usize {
    fs::read_dir(dir.path().join("local.library").join(sub))
        .unwrap()
        .count()
}
fn clean(dir: &TempDir, store: &mut Store) {
    for sub in ["archives", "blobs", "staging"] {
        assert_eq!(count(dir, sub), 0, "{sub}")
    }
    assert!(store.execute(Action::Load).unwrap().variants.is_empty());
}
#[test]
fn duplicate_zip_versions_and_profile_ownership() {
    let (dir, mut store) = setup();
    let file = make(
        dir.path(),
        &[
            ("Data/leaf.dds", b"green"),
            ("Data/bark.dds", b"brown"),
            ("Data/bark2.dds", b"brown"),
        ],
    );
    let first = store.import_zip(&file, details("1"), |_| true).unwrap();
    assert!(!first.already_imported);
    let dup = store.import_zip(&file, details("2"), |_| true).unwrap();
    assert!(dup.already_imported);
    assert_eq!(dup.variant_id, first.variant_id);
    assert_eq!(count(&dir, "blobs"), 2);
    assert_eq!(count(&dir, "archives"), 1);
    let files = store.list_files(&first.variant_id).unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(files[2].path, "leaf.dds");
    assert_eq!(
        fs::read(
            dir.path()
                .join("local.library/blobs")
                .join(&files[2].digest)
        )
        .unwrap(),
        b"green"
    );
    let file = make(
        dir.path(),
        &[("Data/leaf.dds", b"red"), ("Data/bark.dds", b"brown")],
    );
    assert_eq!(
        store
            .import_zip(&file, details("1"), |_| true)
            .unwrap_err()
            .code,
        "VERSION_EXISTS"
    );
    let second = store
        .import_zip(
            &file,
            Metadata {
                name: " pINES ".into(),
                ..details("2")
            },
            |_| true,
        )
        .unwrap();
    let before = store.execute(Action::Load).unwrap();
    assert_eq!(before.variants.len(), 2);
    assert_eq!(before.variants[0].mod_id, before.variants[1].mod_id);
    assert_eq!(before.variants[0].name, "Pines");
    assert!(before.profiles[0].rows.is_empty());
    assert_eq!(count(&dir, "blobs"), 3);
    assert_eq!(count(&dir, "archives"), 2);
    let pin = |id: &str, rev: i64, variant: &str| {
        serde_json::from_value(json!({"type":"save","target":{"id":id,"revision":rev},"rows":[{"variantId":variant,"enabled":false}]})).unwrap()
    };
    store.execute(pin("default", 1, &first.variant_id)).unwrap();
    let cloned = store
        .execute(
            serde_json::from_value(
                json!({"type":"create","name":"Clone","source":{"id":"default","revision":2}}),
            )
            .unwrap(),
        )
        .unwrap();
    let clone = cloned.selected_id.unwrap();
    store.execute(pin(&clone, 1, &second.variant_id)).unwrap();
    drop(store);
    let mut store = Store::open(&dir.path().join("local.db")).unwrap();
    let snapshot = store.execute(Action::Load).unwrap();
    assert_eq!(snapshot.profiles[0].rows[0].variant_id, first.variant_id);
    assert_eq!(snapshot.profiles[1].rows[0].variant_id, second.variant_id);
    assert_eq!(
        store.remove_version(&first.variant_id).unwrap_err().code,
        "IN_USE"
    );
    store
        .execute(pin("default", 2, &second.variant_id))
        .unwrap();
    store.remove_version(&first.variant_id).unwrap();
    assert_eq!(count(&dir, "blobs"), 2);
    assert_eq!(count(&dir, "archives"), 1);
    assert!(file.exists());
    assert_eq!(count(&dir, "staging"), 0);
}
#[test]
fn the_same_files_are_one_mod_whatever_archive_they_come_from() {
    let (dir, mut store) = setup();
    let mut import = |filename: &str, name: &str, version: &str, files: &[(&str, &[u8])]| {
        let file = dir.path().join(filename);
        fs::rename(make(dir.path(), files), &file).unwrap();
        let details = Metadata {
            name: name.into(),
            ..details(version)
        };
        let done = store.import_zip(&file, details, |_| true).unwrap();
        (done.variant_id, done.already_imported, done.repaired)
    };
    let files: [(&str, &[u8]); 2] = [("Data/leaf.dds", b"green"), ("Data/bark.dds", b"brown")];
    let packed = [("bark.dds", files[1].1), ("LEAF.dds", files[0].1)];
    let first = import("Pines-51234-1-0-1600000000.zip", "Pines", "1.0", &files).0;
    let known = (first.clone(), true, false);
    // Packed again, under this name and another.
    assert_eq!(import("a.zip", "Pines", "1.0", &packed), known);
    assert_eq!(import("b.zip", "Trees of the north", "1.0", &files), known);
    let named = import(
        "Pines again-51234-1-0-1600000001.zip",
        "Pines",
        "1.0 (2)",
        &packed,
    );
    assert_eq!(named, known);
    assert_eq!((count(&dir, "archives"), count(&dir, "blobs")), (1, 2));

    let blob = dir.path().join("local.library/blobs");
    let mut blobs = fs::read_dir(blob)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let blob = blobs
        .find(|path| fs::read(path).unwrap() == b"green")
        .unwrap();
    fs::write(&blob, "wrong").unwrap();
    assert_eq!(
        import("a.zip", "Pines", "1.0", &packed),
        (first.clone(), true, true)
    );
    assert_eq!(fs::read(&blob).unwrap(), b"green");

    // Another release, another page on Nexus Mods, and other files.
    let other = [("bark.dds", files[1].1), ("leaf.dds", b"grey_".as_slice())];
    let place = [("bark.dds", files[1].1), ("twig.dds", files[0].1)];
    let again = [("BARK.dds", files[1].1), ("LEAF.dds", files[0].1)];
    for (filename, name, version, files) in [
        ("a.zip", "Pines", "1.1", &packed),
        ("Firs-61234-1-0-1600000000.zip", "Firs", "1.0", &again),
        ("a.zip", "Oaks", "1.0", &other),
        ("a.zip", "Elms", "1.0", &place),
    ] {
        let (id, known, _) = import(filename, name, version, files);
        assert!(id != first && !known, "{name} {version}");
    }
    assert_eq!(store.execute(Action::Load).unwrap().variants.len(), 5);
    assert_eq!(count(&dir, "blobs"), 3);
}
#[test]
fn stored_members_keep_their_display_paths_without_creating_archive_directories() {
    let (dir, mut store) = setup();
    let path = dir.path().join("input.ZIP");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.add_directory("Textures/", stored).unwrap();
    zip.start_file("Textures/Oak.dds", stored).unwrap();
    zip.write_all(b"Oak").unwrap();
    zip.finish().unwrap();
    let version = store.import_zip(&path, details("1"), |_| true).unwrap();
    let files = store.list_files(&version.variant_id).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "Textures/Oak.dds");
    assert_eq!(count(&dir, "blobs"), 1);
    assert!(!dir.path().join("local.library/Textures").exists());
}
#[test]
fn names_in_a_zip_from_finder_keep_their_accents() {
    let (dir, mut store) = setup();
    let path = make(dir.path(), &[("Café.esp", b"x"), ("Why？.txt", b"y")]);
    // Finder does not set the flag that says names are UTF-8. Both headers have one.
    let mut zip = fs::read(&path).unwrap();
    for (header, flags) in [(b"PK\x03\x04", 7), (b"PK\x01\x02", 9)] {
        for start in 0..zip.len() - 9 {
            if zip[start..].starts_with(header) {
                assert_ne!(zip[start + flags] & 8, 0);
                zip[start + flags] &= !8;
            }
        }
    }
    fs::write(&path, zip).unwrap();
    let id = store.import_zip(&path, details("1"), |_| true);
    let id = id.unwrap().variant_id;
    let files = store.list_files(&id).unwrap();
    // Atrium does not allow the second name, so it stays as garbled as in earlier versions.
    assert_eq!(
        [&*files[0].path, &*files[1].path],
        ["Café.esp", "Why∩╝ƒ.txt"]
    );
}
#[test]
fn traversal_aliases_and_links_leave_no_payload() {
    let (dir, mut store) = setup();
    for path in [
        "../escape",
        "/abs",
        "A/../../../b",
        "C:\\file",
        "dev/NUL",
        "data/./mesh",
    ] {
        let file = make(dir.path(), &[(path, b"bad")]);
        assert!(
            store.import_zip(&file, details("1"), |_| true).is_err(),
            "{path}"
        );
        clean(&dir, &mut store);
    }
    for entries in [
        [("mesh/a", b"x"), ("Mesh/A", b"y")],
        [("mesh", b"x"), ("mesh/y", b"y")],
    ] {
        let file = make(
            dir.path(),
            &[(entries[0].0, entries[0].1), (entries[1].0, entries[1].1)],
        );
        assert_eq!(
            store
                .import_zip(&file, details("1"), |_| true)
                .unwrap_err()
                .code,
            "UNSAFE_ENTRY"
        );
        clean(&dir, &mut store);
    }
    let path = dir.path().join("link.zip");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    zip.add_symlink("link", "../outside", SimpleFileOptions::default())
        .unwrap();
    zip.finish().unwrap();
    assert_eq!(
        store
            .import_zip(&path, details("1"), |_| true)
            .unwrap_err()
            .code,
        "UNSAFE_ENTRY"
    );
    clean(&dir, &mut store);
}
#[test]
fn failures_name_their_cause() {
    let (dir, mut store) = setup();
    let file = make(dir.path(), &[("a", b"one")]);
    fs::remove_file(&file).unwrap();
    let import = store.import_zip(&file, details("1"), |_| true);
    assert_eq!(import.unwrap_err().code, "MISSING_ZIP");
    assert_eq!(store.bookmark_url("gone").unwrap_err().code, "MISSING_LINK");

    let db = dir.path().join("local.db");
    let other = rusqlite::Connection::open(&db).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    let action = serde_json::from_value(json!({"type":"compact","value":true})).unwrap();
    assert_eq!(store.execute(action).unwrap_err().code, "DATABASE_LOCKED");
    drop((store, other));
    fs::write(&db, [b'x'; 4096]).unwrap();
    let opened = Store::open(&db).map(drop);
    assert_eq!(opened.unwrap_err().code, "DAMAGED_DATABASE");
}
#[test]
fn cancellation_rolls_back_even_during_publication() {
    let (dir, mut store) = setup();
    let file = make(dir.path(), &[("a", b"one"), ("b", b"two")]);
    for stage in [
        "Copying archive",
        "Checking files",
        "Extracting files",
        "Indexing files",
        "Saving archive",
    ] {
        assert_eq!(
            store
                .import_zip(&file, details("1"), |p| p.stage != stage
                    || (stage == "Indexing files" && p.done == 0))
                .unwrap_err()
                .code,
            "CANCELLED"
        );
        clean(&dir, &mut store);
    }
    // The end can no longer be stopped, and says so.
    let mut last = None;
    store
        .import_zip(&file, details("1"), |p| {
            last = Some(p.clone());
            p.cancellable
        })
        .unwrap();
    assert!(!last.unwrap().cancellable);
}
#[test]
fn cancellation_during_verification_keeps_the_shared_file() {
    let (dir, mut store) = setup();
    let shared = vec![7; 150_000];
    let src = make(dir.path(), &[("shared", &shared)]);
    let first = store.import_zip(&src, details("1"), |_| true).unwrap();
    let next = make(dir.path(), &[("new", b"new"), ("shared", &shared)]);
    let error = store
        .import_zip(&next, details("2"), |p| {
            p.stage != "Verifying shared file" || p.done == 0
        })
        .unwrap_err();
    assert_eq!(error.code, "CANCELLED");
    assert_eq!(count(&dir, "staging"), 0);
    assert_eq!(count(&dir, "archives"), 1);
    assert_eq!(count(&dir, "blobs"), 1);
    let files = store.list_files(&first.variant_id).unwrap();
    let blob = dir
        .path()
        .join("local.library/blobs")
        .join(&files[0].digest);
    assert_eq!(fs::read(blob).unwrap(), shared);
    assert_eq!(store.execute(Action::Load).unwrap().variants.len(), 1);
}
#[test]
fn importing_a_known_zip_again_repairs_its_damaged_and_missing_files() {
    let (dir, mut store) = setup();
    let file = make(
        dir.path(),
        &[("a", b"green"), ("b", b"brown"), ("c", b"moss")],
    );
    let first = store.import_zip(&file, details("1"), |_| true).unwrap();
    let second = store.import_zip(&file, details("1"), |_| true).unwrap();
    assert!(!first.repaired && !second.repaired);

    let library = dir.path().join("local.library");
    let files = store.list_files(&first.variant_id).unwrap();
    let blob = |i: usize| library.join("blobs").join(&files[i].digest);
    let archive = fs::read_dir(library.join("archives")).unwrap();
    let archive = archive.last().unwrap().unwrap().path();
    fs::write(blob(0), "GREEN").unwrap();
    fs::remove_file(blob(1)).unwrap();
    fs::write(&archive, "short").unwrap();

    // Stopping the check leaves everything as it was.
    let error = store
        .import_zip(&file, details("1"), |p| p.stage != "Checking library files")
        .unwrap_err();
    assert_eq!(error.code, "CANCELLED");
    assert_eq!(fs::read(blob(0)).unwrap(), b"GREEN");

    let again = store.import_zip(&file, details("1"), |_| true).unwrap();
    assert!(again.already_imported && again.repaired);
    assert_eq!(again.variant_id, first.variant_id);
    for (i, body) in ["green", "brown", "moss"].iter().enumerate() {
        assert_eq!(fs::read_to_string(blob(i)).unwrap(), *body);
    }
    assert_eq!(fs::read(&archive).unwrap(), fs::read(&file).unwrap());
    assert_eq!(count(&dir, "staging"), 0);
    assert_eq!(count(&dir, "blobs"), 3);
}
#[test]
fn a_new_zip_repairs_a_damaged_shared_file_and_a_rollback_keeps_the_repair() {
    let (dir, mut store) = setup();
    let old = make(dir.path(), &[("shared", b"shared")]);
    let old = store.import_zip(&old, details("1"), |_| true).unwrap();
    let digest = store.list_files(&old.variant_id).unwrap()[0].digest.clone();
    let blob = dir.path().join("local.library/blobs").join(digest);
    fs::write(&blob, "broken").unwrap();
    let next = make(dir.path(), &[("new", b"new"), ("shared", b"shared")]);
    let error = store
        .import_zip(&next, details("2"), |p| p.stage != "Saving archive")
        .unwrap_err();
    assert_eq!(error.code, "CANCELLED");
    // The first version still needs this file, so only the new one goes.
    assert_eq!(fs::read(&blob).unwrap(), b"shared");
    assert_eq!(count(&dir, "blobs"), 1);
    store.import_zip(&next, details("2"), |_| true).unwrap();
    assert_eq!(count(&dir, "blobs"), 2);
}
/// Copies everything as it is now, which is what a crash at this point would leave behind.
fn snapshot(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let to = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir(&to).unwrap();
            snapshot(&entry.path(), &to);
        } else if entry.file_name() != "writer.lock" {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}
#[test]
fn a_restart_clears_what_a_stopped_import_left_and_keeps_files_in_use() {
    let (dir, mut store) = setup();
    let first = make(dir.path(), &[("shared", b"shared"), ("old", b"old")]);
    let first = store.import_zip(&first, details("1"), |_| true).unwrap();
    let files = store.list_files(&first.variant_id).unwrap();
    // A catalogue restored from a backup may not know a file yet. The import uses it, but
    // did not add it.
    let digest = Sha256::digest("known")
        .iter()
        .fold(String::new(), |s, b| s + &format!("{b:02x}"));
    fs::write(
        dir.path().join("local.library/blobs").join(&digest),
        "known",
    )
    .unwrap();
    let next = make(
        dir.path(),
        &[("shared", b"shared"), ("new", b"new"), ("known", b"known")],
    );
    let stopped = tempdir().unwrap();
    let stop = |progress: Progress| {
        if !progress.cancellable {
            snapshot(dir.path(), stopped.path());
        }
        true
    };
    store.import_zip(&next, details("2"), stop).unwrap();

    // An import can also be stopped just after it was saved. Its list then names files in use.
    let library = stopped.path().join("local.library");
    let saved = library.join("staging/import-saved");
    let zip = first.variant_id.replace("zip-", "") + ".zip";
    let names = [files[0].digest.as_str(), &files[1].digest, &zip].join("\n");
    fs::create_dir(&saved).unwrap();
    fs::write(saved.join("objects"), names).unwrap();
    assert_eq!(count(&stopped, "staging"), 2);
    assert_eq!(count(&stopped, "archives"), 2);
    assert_eq!(count(&stopped, "blobs"), 4);

    // Another window may still be importing, so its files stay while it holds the lock.
    let lock = File::create(library.join("writer.lock")).unwrap();
    lock.try_lock().unwrap();
    Store::open(&stopped.path().join("local.db")).unwrap();
    assert_eq!(count(&stopped, "staging"), 2);
    drop(lock);

    let mut store = Store::open(&stopped.path().join("local.db")).unwrap();
    assert_eq!(count(&stopped, "staging"), 0);
    assert_eq!(count(&stopped, "archives"), 1);
    assert_eq!(count(&stopped, "blobs"), 3);
    assert!(library.join("blobs").join(digest).exists());
    for file in files {
        let blob = library.join("blobs").join(file.digest);
        assert_eq!(fs::read_to_string(blob).unwrap(), file.path);
    }
    store.import_zip(&next, details("2"), |_| true).unwrap();
}
/// Puts a file where Atrium has its downloads.
fn download(store: &Store, file: &Path) -> PathBuf {
    let folder = store.downloads_folder().unwrap().join("7-8");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("Pines-7-1-0-1600000000.zip");
    fs::copy(file, &path).unwrap();
    path
}
fn names(dir: &Path, sub: &str) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir.join("local.library").join(sub)).unwrap();
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    paths
}
#[test]
fn a_download_moves_into_the_library_and_a_file_of_the_user_is_copied() {
    let outside = tempdir().unwrap();
    let file = make(outside.path(), &[("leaf", b"green"), ("bark", b"brown")]);
    let content = fs::read(&file).unwrap();
    // Opened first or not, and from outside or from Atrium's own folder.
    let results =
        [(false, false), (false, true), (true, false), (true, true)].map(|(own, open)| {
            let (dir, mut store) = setup();
            let path = match own {
                true => download(&store, &file),
                false => file.with_file_name("Pines-7-1-0-1600000000.zip"),
            };
            fs::copy(&file, &path).unwrap();
            let mut copied = false;
            let watch = |progress: Progress| {
                copied |= progress.stage == "Copying archive";
                true
            };
            let id = if open {
                let package = Package::open(&path, |_| true).unwrap();
                store.import_package(&package, details("1"), &[], None, watch)
            } else {
                store.import_zip(&path, details("1"), watch)
            };
            let id = id.unwrap().variant_id;
            assert_eq!(copied, !own);
            let [archive] = &names(dir.path(), "archives")[..] else {
                panic!("one archive");
            };
            assert_eq!(fs::read(&path).unwrap(), content);
            // Whatever happens to that file now, the library keeps what it has.
            match own {
                true => fs::remove_file(&path).unwrap(),
                false => fs::write(&path, "something else").unwrap(),
            }
            assert_eq!(fs::read(archive).unwrap(), content);
            assert_eq!(store.verify(|_| true).unwrap().damaged, []);
            assert_eq!(count(&dir, "staging"), 0);
            let archive = archive.file_name().unwrap().to_owned();
            let files = store.list_files(&id).unwrap().into_iter();
            let files: Vec<_> = files.map(|file| (file.path, file.digest)).collect();
            (id, archive, files)
        });
    assert!(results.iter().all(|result| *result == results[0]));
}
#[test]
fn a_download_that_changed_since_it_was_opened_is_read_again() {
    let (dir, mut store) = setup();
    let path = download(&store, &make(dir.path(), &[("leaf", b"green")]));
    let package = Package::open(&path, |_| true).unwrap();
    let mut import = || store.import_package(&package, details("1"), &[], None, |_| true);
    let old = fs::read(&path).unwrap();
    let mut new = old.clone();
    new[40] ^= 1;
    fs::write(&path, new).unwrap();
    assert_eq!(import().unwrap_err().code, "ARCHIVE_CHANGED");
    assert_eq!((count(&dir, "archives"), count(&dir, "staging")), (0, 0));
    // The same contents with another time.
    fs::write(&path, old).unwrap();
    assert!(!import().unwrap().already_imported);
}
#[test]
fn a_kill_while_a_download_moves_into_the_library_loses_nothing() {
    let (dir, mut store) = setup();
    let file = make(dir.path(), &[("leaf", b"green"), ("bark", b"brown")]);
    let content = fs::read(&file).unwrap();
    let path = download(&store, &file);
    let package = Package::open(&path, |_| true).unwrap();
    let mut states = Vec::new();
    let watch = |_: Progress| {
        let state = tempdir().unwrap();
        snapshot(dir.path(), state.path());
        states.push(state);
        true
    };
    store
        .import_package(&package, details("1"), &[], None, watch)
        .unwrap();
    let mut linked = [0, 0];
    for state in &states {
        let at = |path: &Path| state.path().join(path.strip_prefix(dir.path()).unwrap());
        // The copies are the same file again, as they were.
        let stages = names(state.path(), "staging").into_iter();
        let staged: Vec<_> = stages.map(|stage| stage.join("archive")).collect();
        for (i, places) in [staged, names(state.path(), "archives")].iter().enumerate() {
            for place in places.iter().filter(|place| place.exists()) {
                fs::remove_file(place).unwrap();
                fs::hard_link(at(&path), place).unwrap();
                linked[i] += 1;
            }
        }
        let mut store = Store::open(&state.path().join("local.db")).unwrap();
        for sub in ["staging", "archives", "blobs"] {
            assert_eq!(count(state, sub), 0, "{sub}");
        }
        assert_eq!(fs::read(at(&path)).unwrap(), content);
        let done = store
            .import_zip(&at(&path), details("1"), |_| true)
            .unwrap();
        assert!(!done.already_imported);
        assert_eq!(store.list_files(&done.variant_id).unwrap().len(), 2);
    }
    assert!(linked.iter().all(|times| *times > 0), "{linked:?}");
}
#[test]
fn a_restart_finishes_a_removal_that_could_not_delete_its_files() {
    let (dir, mut store) = setup();
    let file = make(dir.path(), &[("leaf", b"green")]);
    let version = store.import_zip(&file, details("1"), |_| true).unwrap();
    let digest = &store.list_files(&version.variant_id).unwrap()[0].digest;
    let blob = dir.path().join("local.library/blobs").join(digest);
    // Deleting a folder as a file fails, so it stands in for a file that is locked.
    fs::remove_file(&blob).unwrap();
    fs::create_dir(&blob).unwrap();
    store.remove_version(&version.variant_id).unwrap();
    assert_eq!(count(&dir, "staging"), 1);
    drop(store);
    fs::remove_dir(&blob).unwrap();
    fs::write(&blob, "green").unwrap();
    let mut store = Store::open(&dir.path().join("local.db")).unwrap();
    clean(&dir, &mut store);
}
#[test]
fn extreme_expansion_is_blocked_before_extraction() {
    let (dir, mut store) = setup();
    let file = make(dir.path(), &[("texture.dds", b"small")]);
    let mut bytes = fs::read(&file).unwrap();
    let at = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    bytes[at + 24..at + 28].copy_from_slice(&(20u32 << 20).to_le_bytes());
    fs::write(&file, bytes).unwrap();
    let error = store
        .import_zip(&file, details("1"), |p| {
            assert_ne!(p.stage, "Extracting files");
            true
        })
        .unwrap_err();
    assert_eq!(error.code, "ZIP_LIMIT");
    clean(&dir, &mut store);
}
#[test]
fn reject_corruption_oversize_and_duplicate_names() {
    let (dir, mut store) = setup();
    for case in [
        "size",
        "duplicate",
        "crc",
        "truncated",
        "encrypted",
        "underreported",
    ] {
        let file = make(dir.path(), &[("x", b"hello"), ("y", b"world")]);
        let mut bytes = fs::read(&file).unwrap();
        let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        match case {
            "size" => bytes[central + 24..central + 28].copy_from_slice(&u32::MAX.to_le_bytes()),
            "duplicate" => bytes[central + 46] = b'y',
            "crc" => bytes[central + 16] ^= 1,
            "encrypted" => bytes[central + 8] |= 1,
            "underreported" => {
                bytes[central + 24..central + 28].copy_from_slice(&1u32.to_le_bytes())
            }
            _ => bytes.truncate(central),
        }
        fs::write(&file, bytes).unwrap();
        assert!(
            store.import_zip(&file, details("1"), |_| true).is_err(),
            "{case}"
        );
        clean(&dir, &mut store)
    }
}
#[test]
fn bookmarks_persist_without_fetching_and_reject_credentials() {
    let (dir, mut store) = setup();
    let save = |url: &str| Action::Bookmark {
        title: "Pines".into(),
        url: url.into(),
    };
    for bad in [
        "file:///test",
        "javascript:1",
        "https://user:password@example.org",
        "https:example.org",
        "anything",
    ] {
        assert_eq!(store.execute(save(bad)).unwrap_err().code, "INVALID_URL")
    }
    let view = store.execute(save("https://example.org")).unwrap();
    assert_eq!(
        store
            .execute(save("https://example.org/"))
            .unwrap_err()
            .code,
        "DUPLICATE_LINK"
    );
    drop(store);
    let mut store = Store::open(&dir.path().join("local.db")).unwrap();
    assert_eq!(store.execute(Action::Load).unwrap(), view);
    let id = serde_json::to_value(view).unwrap()["bookmarks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(store.bookmark_url(&id).unwrap(), "https://example.org/");
    assert!(store
        .execute(Action::Unbookmark { id })
        .unwrap()
        .bookmarks
        .is_empty());
}

#[test]
fn an_older_library_keeps_its_mods_files_and_tools() {
    let versions = [
        include_str!("../src/schema.sql"),
        include_str!("../src/library.sql"),
        include_str!("../src/priority.sql"),
        include_str!("../src/deployment.sql"),
        include_str!("../src/launcher.sql"),
        include_str!("../src/installer.sql"),
        include_str!("../src/nexus.sql"),
    ];
    for version in [5, 6, 7] {
        upgrade(&versions[..version]);
    }
}
fn upgrade(versions: &[&str]) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.db");
    let old = rusqlite::Connection::open(&path).unwrap();
    for sql in versions {
        old.execute_batch(sql).unwrap();
    }
    let digest = |c: char| c.to_string().repeat(64);
    old.execute_batch(&format!(
        "INSERT INTO variants VALUES('v','pine','Pines','1','Trees','');
         INSERT INTO archives(variant_id,digest,filename,bytes,expanded_bytes,file_count)
         VALUES('v','{a}','Pines.zip',9,5,2);
         INSERT INTO variant_files VALUES('v','a.dds','A.dds','{b}',2),('v','b.dds','b.dds','{c}',3);
         INSERT INTO profiles(id,name) VALUES('p','Mine');
         INSERT INTO profile_mods VALUES('p',0,'v',1);
         INSERT INTO file_winners VALUES('p','a.dds','v');
         INSERT INTO local_tools VALUES('t','xEdit','/tools/xEdit.exe');",
        a = digest('a'),
        b = digest('b'),
        c = digest('c')
    ))
    .unwrap();
    let with_nexus = versions.len() == 7;
    if with_nexus {
        old.execute_batch("UPDATE archives SET nexus_mod=12604,nexus_file=9;")
            .unwrap();
    }
    drop(old);

    let mut store = Store::open(&path).unwrap();
    let workspace = store.execute(Action::Load).unwrap();
    let archive = workspace.variants[0].archive.as_ref().unwrap();
    assert_eq!(
        (archive.filename.as_str(), archive.bytes, archive.file_count),
        ("Pines.zip", 9, 2)
    );
    let nexus = NexusFile {
        mod_id: 12604,
        file_id: 9,
    };
    assert_eq!(archive.nexus, with_nexus.then_some(nexus));
    assert_eq!(workspace.profiles[0].rows.len(), 1);
    assert_eq!(workspace.profiles[0].policy.overrides["a.dds"], "v");
    let files = store.list_files("v").unwrap();
    let paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["A.dds", "b.dds"]);
    drop(store);

    let new = rusqlite::Connection::open(&path).unwrap();
    let number = |sql: &str| new.query_row(sql, [], |row| row.get::<_, i64>(0));
    assert_eq!(number("PRAGMA user_version").unwrap(), 9);
    let mut broken = new.prepare("PRAGMA foreign_key_check").unwrap();
    assert!(!broken.exists([]).unwrap());
    // One archive can be there with several versions now.
    let again = "INSERT INTO archives(variant_id,digest,filename,bytes,expanded_bytes,file_count)
                 SELECT 'v2',digest,filename,bytes,expanded_bytes,file_count FROM archives";
    new.execute_batch(&format!(
        "INSERT INTO variants VALUES('v2','pine','Pines','2','Trees',''); {again}"
    ))
    .unwrap();
    new.execute_batch("PRAGMA foreign_keys=ON; DELETE FROM profiles; DELETE FROM variants;")
        .unwrap();
    let left: i64 = new
        .query_row(
            "SELECT (SELECT count(*) FROM archives)+(SELECT count(*) FROM variant_files)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        left, 0,
        "files still belong to their archive, and archives to their mod"
    );
    let tool: String = new
        .query_row("SELECT name||arguments||pinned FROM local_tools", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(tool, "xEdit0");
}

#[test]
fn versions_know_their_file_on_nexus_mods() {
    let (dir, mut store) = setup();
    let zip = make(dir.path(), &[("a.esp", b"one")]);
    let id = store.import_zip(&zip, details("1"), |_| true).unwrap();
    let id = id.variant_id;
    let archive = |store: &mut Store| {
        let mut state = store.execute(Action::Load).unwrap();
        state.variants.remove(0).archive.unwrap()
    };
    assert_eq!(archive(&mut store).nexus, None);
    let file = NexusFile {
        mod_id: 12604,
        file_id: 7,
    };
    store.set_nexus_file(&id, file).unwrap();
    // The same ZIP can be on several pages. The first one stays.
    let other = NexusFile { mod_id: 5, ..file };
    store.set_nexus_file(&id, other).unwrap();
    assert_eq!(archive(&mut store).nexus, Some(file));
}

/// `cargo test -p atrium-storage --release -- --ignored`
#[test]
#[ignore = "needs 14 GB"]
fn mods_with_more_than_four_gigabytes_arrive_whole() {
    let large = || std::io::repeat(7).take(4300 << 20);
    let digests = ["zip", "7z"].map(|kind| {
        let (dir, mut store) = setup();
        let path = dir.path().join("Large");
        if kind == "zip" {
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            let options =
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
            zip.start_file("Large.bsa", options.large_file(true))
                .unwrap();
            std::io::copy(&mut large(), &mut zip).unwrap();
            zip.start_file("Behind.esp", options).unwrap();
            zip.write_all(b"plugin").unwrap();
            zip.finish().unwrap();
        } else {
            let mut seven = ArchiveWriter::create(&path).unwrap();
            seven.set_content_methods(vec![EncoderMethod::COPY.into()]);
            let entry = ArchiveEntry::new_file;
            seven
                .push_archive_entry(entry("Large.bsa"), Some(large()))
                .unwrap();
            seven
                .push_archive_entry(entry("Behind.esp"), Some(&b"plugin"[..]))
                .unwrap();
            seven.finish().unwrap();
        }
        let done = store.import_zip(&path, details("1"), |_| true).unwrap();
        let files = store.list_files(&done.variant_id).unwrap();
        let sizes: Vec<_> = files.iter().map(|f| (&*f.path, f.bytes)).collect();
        assert_eq!(sizes, [("Behind.esp", 6), ("Large.bsa", 4300 << 20)]);
        assert_eq!(store.verify(|_| true).unwrap().damaged, []);
        files[1].digest.clone()
    });
    assert_eq!(digests[0], digests[1]);
}

/// Runs with the test above.
#[test]
#[ignore = "writes 70,000 files"]
fn a_mod_with_very_many_files_arrives_whole() {
    let (dir, mut store) = setup();
    let path = dir.path().join("Many.zip");
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for i in 0..70_000 {
        let name = format!("sound/{}/{i}.fuz", i % 100);
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(i.to_string().as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let done = store.import_zip(&path, details("1"), |_| true).unwrap();
    assert_eq!(store.list_files(&done.variant_id).unwrap().len(), 70_000);
    assert_eq!(store.verify(|_| true).unwrap().damaged, []);
}
