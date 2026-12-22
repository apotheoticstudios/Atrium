use atrium_storage::{Action, Metadata, Store};
use serde_json::json;
use std::{
    fs::{self, File},
    io::Write,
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
            ("bark.dds", b"brown"),
            ("bark2.dds", b"brown"),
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
    assert_eq!(files[2].path, "Data/leaf.dds");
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
        &[("Data/leaf.dds", b"red"), ("bark.dds", b"brown")],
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
fn extreme_expansion_is_blocked_before_extraction() {
    let (dir, mut store) = setup();
    let file = make(dir.path(), &[("texture.dds", b"small")]);
    let mut bytes = fs::read(&file).unwrap();
    let central = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    bytes[central + 24..central + 28].copy_from_slice(&(20u32 << 20).to_le_bytes());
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
