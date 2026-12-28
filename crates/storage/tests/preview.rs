use atrium_storage::{
    preview::{analyze, Analysis, PreviewFile},
    Failure, Metadata, Row, Store,
};
use rusqlite::{params, Connection, OpenFlags};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipWriter};

const STONE: &str = "textures/stone.dds";
const TREE: &str = "meshes/oak.nif";

struct Lab {
    dir: TempDir,
    store: Store,
}
impl Lab {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("local.db")).unwrap();
        fs::create_dir(dir.path().join("Data")).unwrap();
        Self { dir, store }
    }
    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }
    fn library(&self) -> PathBuf {
        self.at("local.library")
    }
    fn blob(&self, content: &[u8]) -> PathBuf {
        self.library().join("blobs").join(sha(content))
    }
    fn data(&self) -> PathBuf {
        self.at("Data")
    }
    fn put(&self, path: &str, content: &[u8]) {
        let path = self.data().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fn import(&mut self, name: &str, entries: &[(&str, &[u8])]) -> String {
        let path = self.at("input.zip");
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, content) in entries {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
        let details = Metadata {
            name: name.into(),
            version: "1.0".into(),
            author: String::new(),
            category: String::new(),
        };
        self.store
            .import_zip(&path, details, |_| true)
            .unwrap()
            .variant_id
    }
    /// Earlier versions kept every path as it was packed, and their mods have to keep working.
    fn import_as_packed(&mut self, name: &str, entries: &[(&str, &[u8])]) -> String {
        let plain: Vec<_> = (0..entries.len()).map(|at| format!("file{at}")).collect();
        let files = plain.iter().zip(entries);
        let files: Vec<_> = files.map(|(plain, file)| (&**plain, file.1)).collect();
        let id = self.import(name, &files);
        for (plain, (path, _)) in plain.iter().zip(entries) {
            self.tamper(
                "UPDATE variant_files SET path_key=?1,display_path=?2 WHERE variant_id=?3 AND path_key=?4",
                params![path.to_lowercase(), path, id, plain],
            );
        }
        id
    }
    fn oak_and_snow(&mut self) -> (String, String) {
        self.put(STONE, b"BASE");
        self.put("notes.txt", b"private");
        let oak = self.import("Oak", &[(STONE, b"OAK"), (TREE, b"TREE")]);
        let snow = self.import("Snow", &[("Textures/STONE.dds", b"SNOW")]);
        (oak, snow)
    }
    fn tamper(&self, sql: &str, values: impl rusqlite::Params) {
        let db = Connection::open(self.at("local.db")).unwrap();
        db.pragma_update(None, "foreign_keys", false).unwrap();
        assert!(db.execute(sql, values).unwrap() > 0, "{sql}");
    }
    /// Uses a read-only connection and checks that nothing on disk changed.
    fn run(
        &self,
        rows: &[Row],
        overrides: &[(&str, &str)],
        target: Option<&Path>,
    ) -> Result<Analysis, Failure> {
        let before = tree(self.dir.path());
        let db = Connection::open_with_flags(self.at("local.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap();
        let overrides = overrides
            .iter()
            .map(|(key, id)| (key.to_string(), id.to_string()))
            .collect::<BTreeMap<_, _>>();
        let result = analyze(&db, &self.library(), rows, &overrides, target, &mut |_| {
            true
        });
        drop(db);
        assert_eq!(tree(self.dir.path()), before);
        result
    }
    fn winners(&self, ids: &[&str]) -> Analysis {
        self.run(&on(ids), &[], None).unwrap()
    }
    fn compare(&self, ids: &[&str]) -> Analysis {
        self.run(&on(ids), &[], Some(&self.data())).unwrap()
    }
}

fn sha(content: &[u8]) -> String {
    let hash = Sha256::digest(content);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}
fn on(ids: &[&str]) -> Vec<Row> {
    ids.iter()
        .map(|id| Row {
            variant_id: id.to_string(),
            enabled: true,
        })
        .collect()
}
/// Every path with its type, content and modification time. Links are not followed.
fn tree(root: &Path) -> BTreeMap<PathBuf, (String, Vec<u8>, Option<SystemTime>)> {
    let mut found = BTreeMap::new();
    let mut pending = vec![root.to_owned()];
    while let Some(path) = pending.pop() {
        let meta = path.symlink_metadata().unwrap();
        let mut content = Vec::new();
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(&path) {
                pending.extend(entries.map(|e| e.unwrap().path()));
            }
        } else if meta.is_file() {
            content = fs::read(&path).unwrap_or_default();
        }
        let kind = format!("{:?}", meta.file_type());
        found.insert(path, (kind, content, meta.modified().ok()));
    }
    found
}
fn file<'a>(view: &'a Analysis, key: &str) -> &'a PreviewFile {
    view.files
        .iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("{key} missing from {view:#?}"))
}
fn operation<'a>(view: &'a Analysis, key: &str) -> &'a str {
    file(view, key).operation.as_deref().unwrap()
}
/// Codes and paths of all blockers.
fn blocks(view: &Analysis) -> Vec<(&str, &str)> {
    view.blockers
        .iter()
        .map(|b| (b.code.as_str(), b.path.as_str()))
        .collect()
}
fn keys(view: &Analysis) -> Vec<&str> {
    view.files.iter().map(|f| f.key.as_str()).collect()
}

#[test]
fn oak_and_snow_follow_profile_order() {
    let mut lab = Lab::new();
    let (oak, snow) = lab.oak_and_snow();
    let a = lab.winners(&[&oak, &snow]);
    assert_eq!(keys(&a), [TREE, STONE]);
    assert!(a.blockers.is_empty());
    let stone = file(&a, STONE);
    let spellings: Vec<_> = stone.providers.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(spellings, [STONE, "Textures/STONE.dds"]);
    assert_eq!(
        (&stone.winner_id, stone.reason.as_str()),
        (&snow, "priority")
    );
    assert_eq!(stone.path, "Textures/STONE.dds");
    assert_eq!(file(&a, TREE).reason, "single");

    let b = lab.winners(&[&snow, &oak]);
    assert_eq!(file(&b, STONE).winner_id, oak);
    let mut rows = on(&[&snow, &oak]);
    rows[1].enabled = false;
    let without = lab.run(&rows, &[], None).unwrap();
    assert_eq!(keys(&without), [STONE]);
    assert_eq!(file(&without, STONE).winner_id, snow);
    assert_eq!(file(&without, STONE).reason, "single");
    assert!(lab.winners(&[]).files.is_empty());
}

#[test]
fn oak_and_snow_compare_with_the_original_and_deployed_target() {
    let mut lab = Lab::new();
    let (oak, snow) = lab.oak_and_snow();
    let a = lab.compare(&[&oak, &snow]);
    assert!(a.blockers.is_empty(), "{:?}", a.blockers);
    assert_eq!(keys(&a), [TREE, STONE]);
    let stone = file(&a, STONE);
    assert_eq!(stone.operation.as_deref(), Some("replace"));
    assert_eq!(stone.before_digest, Some(sha(b"BASE")));
    // The target keeps its own spelling while providers keep theirs.
    assert_eq!(stone.path, STONE);
    assert_eq!(stone.providers[1].path, "Textures/STONE.dds");
    assert_eq!(operation(&a, TREE), "add");
    assert_eq!(file(&a, TREE).before_digest, None);

    // Simulate A having been applied, then preview B.
    lab.put(STONE, b"SNOW");
    lab.put(TREE, b"TREE");
    let again = lab.compare(&[&oak, &snow]);
    assert!(again
        .files
        .iter()
        .all(|f| f.operation.as_deref() == Some("unchanged")));
    let b = lab.compare(&[&snow, &oak]);
    assert_eq!(operation(&b, STONE), "replace");
    assert_eq!(file(&b, STONE).before_digest, Some(sha(b"SNOW")));
    assert_eq!(operation(&b, TREE), "unchanged");
    assert_eq!(file(&b, TREE).before_digest, Some(sha(b"TREE")));
}

#[test]
fn json_matches_the_interface_types() {
    let mut lab = Lab::new();
    let id = lab.import("Oak", &[("Data/Oak.esp", b"OAK")]);
    let view = lab.run(&on(&[&id]), &[("ghost", "gone")], None).unwrap();
    assert_eq!(
        serde_json::to_value(view.summary(7)).unwrap(),
        json!({
            "id": 7,
            "totals": {
                "all": 1, "conflict": 0, "identical": 0, "single": 1, "chosen": 0,
                "changes": 0, "add": 0, "replace": 0, "unchanged": 0, "blocked": 0
            },
            "counts": {},
            "plugins": [{"key": "oak.esp", "path": "Oak.esp", "winnerId": id}],
            "archives": [],
            "blockers": [{
                "code": "INVALID_OVERRIDE",
                "path": "ghost",
                "message": view.blockers[0].message,
                "file": null
            }]
        })
    );
    let query = json!({
        "text": "", "filters": ["single"], "selected": {"key": "oak.esp"}, "around": null
    });
    let page = view.page(&serde_json::from_value(query).unwrap());
    let file = json!({
        "key": "oak.esp",
        "path": "Oak.esp",
        "providers": [
            {"variantId": id, "path": "Oak.esp", "digest": sha(b"OAK"), "bytes": 3}
        ],
        "winnerId": id,
        "reason": "single",
        "operation": null,
        "beforeDigest": null
    });
    assert_eq!(
        serde_json::to_value(page).unwrap(),
        json!({
            "total": 1, "offset": 0, "files": [file], "selected": {"index": 0, "file": file}
        })
    );
}

#[test]
fn winners_never_touch_the_filesystem() {
    let mut lab = Lab::new();
    let (oak, snow) = lab.oak_and_snow();
    fs::remove_dir_all(lab.library()).unwrap();
    let view = lab.winners(&[&oak, &snow]);
    assert!(view.blockers.is_empty());
    assert!(view
        .files
        .iter()
        .all(|f| f.operation.is_none() && f.before_digest.is_none()));
}

#[test]
fn one_data_root_is_removed_in_any_case() {
    let mut lab = Lab::new();
    let id = lab.import_as_packed(
        "Roots",
        &[
            ("dATA/Textures/A.dds", b"a"),
            ("Data/Data/b.dds", b"b"),
            ("Database/c.dds", b"c"),
            ("textures/Data/d.dds", b"d"),
        ],
    );
    let view = lab.winners(&[&id]);
    assert!(view.blockers.is_empty());
    let paths: Vec<_> = view.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "Data/b.dds",
            "Database/c.dds",
            "Textures/A.dds",
            "textures/Data/d.dds"
        ]
    );
    let plain = lab.import("Plain", &[("textures/a.dds", b"z")]);
    let view = lab.winners(&[&id, &plain]);
    assert_eq!(file(&view, "textures/a.dds").providers.len(), 2);

    // A file called Data has no root to remove.
    let odd = lab.import("Odd", &[("Data", b"file")]);
    assert_eq!(keys(&lab.winners(&[&odd])), ["data"]);
}

#[test]
fn both_spellings_of_the_data_root_in_one_mod_are_ambiguous() {
    let mut lab = Lab::new();
    let id = lab.import_as_packed(
        "Twice",
        &[
            ("Data/Leaf.dds", b"one"),
            ("leaf.dds", b"two"),
            ("ok", b"ok"),
        ],
    );
    let other = lab.import("Other", &[("LEAF.dds", b"three")]);
    let view = lab.compare(&[&id, &other]);
    assert_eq!(blocks(&view), [("AMBIGUOUS_PATH", "leaf.dds")]);
    let message = &view.blockers[0].message;
    assert!(
        message.contains("“Data/Leaf.dds” and “leaf.dds”"),
        "{message}"
    );
    // Each variant appears once, so IDs still identify a provider.
    let leaf = file(&view, "leaf.dds");
    let ids: Vec<_> = leaf.providers.iter().map(|p| &p.variant_id).collect();
    assert_eq!(ids, [&id, &other]);
    assert_eq!(leaf.operation.as_deref(), Some("blocked"));
    assert_eq!(operation(&view, "ok"), "add");
}

#[test]
fn overrides_beat_priority_or_block() {
    let mut lab = Lab::new();
    let (oak, snow) = lab.oak_and_snow();
    let rows = on(&[&oak, &snow]);
    let data = lab.data();
    let view = lab.run(&rows, &[(STONE, &oak)], Some(&data)).unwrap();
    assert!(view.blockers.is_empty());
    let stone = file(&view, STONE);
    assert_eq!(
        (&stone.winner_id, stone.reason.as_str()),
        (&oak, "override")
    );
    assert_eq!(stone.providers.len(), 2);
    // An explicit choice stays visible when it agrees with the order.
    let view = lab
        .run(&rows, &[(STONE, &snow), (TREE, &oak)], None)
        .unwrap();
    assert!(view.files.iter().all(|f| f.reason == "override"));

    let view = lab
        .run(
            &rows,
            &[
                (TREE, &snow),
                ("Textures/STONE.dds", &oak),
                ("absent.txt", &oak),
            ],
            Some(&data),
        )
        .unwrap();
    assert_eq!(
        blocks(&view),
        [
            ("INVALID_OVERRIDE", "Textures/STONE.dds"),
            ("INVALID_OVERRIDE", "absent.txt"),
            ("INVALID_OVERRIDE", TREE),
        ]
    );
    assert_eq!(operation(&view, TREE), "blocked");
    assert_eq!(file(&view, TREE).winner_id, oak);
    assert_eq!(file(&view, STONE).winner_id, snow);
    assert_eq!(operation(&view, STONE), "replace");

    let mut rows = rows;
    rows[0].enabled = false;
    let view = lab.run(&rows, &[(STONE, &oak)], None).unwrap();
    // The blocker carries the key even though Snow spells the path differently.
    assert_eq!(blocks(&view), [("INVALID_OVERRIDE", STONE)]);
    assert_eq!(file(&view, STONE).winner_id, snow);
    assert_eq!(file(&view, STONE).reason, "single");
}

#[test]
fn a_path_cannot_be_a_file_and_a_folder() {
    let mut lab = Lab::new();
    let a = lab.import("Flat", &[("Extras", b"file"), ("safe.txt", b"safe")]);
    let b = lab.import(
        "Deep",
        &[
            ("extras/one/a.txt", b"1"),
            ("extras/two.txt", b"2"),
            // These sort between the file and the folder of the same name.
            ("extras.txt", b"3"),
            ("extras-old/a.txt", b"4"),
        ],
    );
    let view = lab.compare(&[&a, &b]);
    assert_eq!(blocks(&view), [("FILE_DIRECTORY_CONFLICT", "Extras")]);
    assert!(view.blockers[0]
        .message
        .contains("Flat 1.0 supplies a file"));
    for key in ["extras", "extras/one/a.txt", "extras/two.txt"] {
        assert_eq!(operation(&view, key), "blocked", "{key}");
    }
    for key in ["safe.txt", "extras.txt", "extras-old/a.txt"] {
        assert_eq!(operation(&view, key), "add", "{key}");
    }
    assert!(lab.winners(&[&b]).blockers.is_empty());

    // Removing the Data root can create the same clash inside one archive.
    let own = lab.import_as_packed("Own", &[("Data/x", b"file"), ("x/y", b"child")]);
    let view = lab.winners(&[&own]);
    assert_eq!(blocks(&view), [("FILE_DIRECTORY_CONFLICT", "x")]);
}

#[test]
fn missing_and_incomplete_manifests_block() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("sample.db");
    drop(Store::open_sample(&path).unwrap());
    let db = Connection::open(&path).unwrap();
    let mut rows = on(&["sky-2", "never-seen", "pine-3"]);
    rows[2].enabled = false;
    let view = analyze(&db, dir.path(), &rows, &BTreeMap::new(), None, &mut |_| {
        true
    })
    .unwrap();
    assert!(view.files.is_empty());
    assert_eq!(blocks(&view), [("MISSING_MANIFEST", ""); 2]);
    assert!(view.blockers[0].message.starts_with("Aether Skies 2.4.1 "));
    assert!(view.blockers[1].message.starts_with("never-seen "));

    let mut lab = Lab::new();
    let (oak, _) = lab.oak_and_snow();
    lab.tamper("DELETE FROM variant_files WHERE path_key=?1", [TREE]);
    let view = lab.winners(&[&oak]);
    assert_eq!(keys(&view), [STONE]);
    assert_eq!(blocks(&view), [("MISSING_MANIFEST", "")]);
    assert!(view.blockers[0].message.contains("incomplete"));
}

#[test]
fn a_malformed_catalogue_blocks_without_escaping_the_library() {
    let mut lab = Lab::new();
    let id = lab.import(
        "Bad",
        &[
            ("a", b"a"),
            ("b", b"b"),
            ("c", b"c"),
            ("d", b"d"),
            ("e", b"e"),
        ],
    );
    let set = |column: &str, key: &str, value: &str| {
        lab.tamper(
            &format!("UPDATE variant_files SET {column}=?1 WHERE path_key=?2"),
            params![value, key],
        )
    };
    fs::write(lab.at("secret"), "s").unwrap();
    let escape = format!("{}/../../secret", ".".to_owned() + &"/.".repeat(25));
    assert_eq!(escape.len(), 64);
    set("display_path", "a", "../a");
    set("digest", "b", &escape);
    set("digest", "c", &sha(b"c").to_uppercase());
    set("digest", "d", &"é".repeat(64));
    let view = lab.compare(&[&id]);
    assert_eq!(
        blocks(&view),
        [
            ("DAMAGED_INDEX", "b"),
            ("DAMAGED_INDEX", "c"),
            ("DAMAGED_INDEX", "d"),
            ("INVALID_PATH", "../a"),
        ]
    );
    assert_eq!(keys(&view), ["b", "c", "d", "e"]);
    let operations: Vec<_> = keys(&view).iter().map(|k| operation(&view, k)).collect();
    assert_eq!(operations, ["blocked", "blocked", "blocked", "add"]);

    // Values of the wrong type are database errors, never panics.
    set("bytes", "e", "many");
    let error = lab.run(&on(&[&id]), &[], None).unwrap_err();
    assert_eq!(error.code, "DATABASE");
}

#[test]
fn only_verified_winning_blobs_are_accepted() {
    let mut lab = Lab::new();
    lab.put("same", b"same");
    let low = lab.import("Low", &[("size", b"loser")]);
    let id = lab.import(
        "High",
        &[
            ("size", b"size"),
            ("swap", b"swap"),
            ("gone", b"gone"),
            ("same", b"same"),
            ("twin", b"same"),
            ("index", b"index"),
        ],
    );
    fs::write(lab.blob(b"loser"), "damaged but unused").unwrap();
    fs::write(lab.blob(b"size"), "longer").unwrap();
    fs::write(lab.blob(b"swap"), "SWAP").unwrap();
    fs::remove_file(lab.blob(b"gone")).unwrap();
    lab.tamper(
        "UPDATE variant_files SET bytes=6 WHERE path_key=?1",
        ["index"],
    );
    let view = lab.compare(&[&low, &id]);
    assert_eq!(
        blocks(&view),
        ["gone", "index", "size", "swap"].map(|path| ("DAMAGED_OBJECT", path))
    );
    for key in ["gone", "index", "size", "swap"] {
        assert_eq!(operation(&view, key), "blocked", "{key}");
        assert_eq!(file(&view, key).before_digest, None);
    }
    assert_eq!(operation(&view, "same"), "unchanged");
    assert_eq!(operation(&view, "twin"), "add");

    fs::remove_dir_all(lab.library().join("blobs")).unwrap();
    let view = lab.compare(&[&id]);
    assert_eq!(blocks(&view), [("INVALID_LIBRARY", "")]);
    assert_eq!(operation(&view, "same"), "blocked");
}

#[test]
fn an_empty_profile_needs_no_library() {
    let lab = Lab::new();
    assert!(!lab.library().exists());
    let view = lab.compare(&[]);
    assert!(view.files.is_empty() && view.blockers.is_empty());
}

#[test]
fn identical_empty_and_large_files() {
    let mut lab = Lab::new();
    let large: Vec<u8> = (0..700_001u32).map(|n| (n % 251) as u8).collect();
    let mut edited = large.clone();
    edited[700_000] ^= 1;
    let a = lab.import("A", &[("big", &large), ("empty", b"")]);
    let b = lab.import("B", &[("BIG", &large), ("also", b"")]);
    lab.put("big", &large);
    lab.put("Empty", b"");
    lab.put("also", b"not empty");
    let view = lab.compare(&[&a, &b]);
    assert!(view.blockers.is_empty());
    let big = file(&view, "big");
    assert_eq!(big.providers.len(), 2);
    assert_eq!(big.providers[0].digest, big.providers[1].digest);
    assert_eq!((&big.winner_id, big.reason.as_str()), (&b, "priority"));
    assert_eq!(operation(&view, "big"), "unchanged");
    assert_eq!(operation(&view, "empty"), "unchanged");
    assert_eq!(file(&view, "empty").path, "Empty");
    assert_eq!(operation(&view, "also"), "replace");
    lab.put("big", &edited);
    let view = lab.compare(&[&a, &b]);
    assert_eq!(operation(&view, "big"), "replace");
    assert_eq!(file(&view, "big").before_digest, Some(sha(&edited)));
}

#[test]
fn new_files_adopt_existing_folder_names() {
    let mut lab = Lab::new();
    lab.put("TEXTURES/Rocks/Old.dds", b"old");
    let id = lab.import(
        "Rocks",
        &[
            ("textures/rocks/New.dds", b"new"),
            ("textures/Trees/Pine.dds", b"pine"),
            ("textures/rocks/old.dds", b"mod"),
        ],
    );
    let view = lab.compare(&[&id]);
    assert!(view.blockers.is_empty());
    let paths: Vec<_> = view.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "TEXTURES/Rocks/New.dds",
            "TEXTURES/Rocks/Old.dds",
            "TEXTURES/Trees/Pine.dds"
        ]
    );
}

#[test]
fn occupied_target_paths_block() {
    let mut lab = Lab::new();
    lab.put("Meshes", b"a file");
    fs::create_dir_all(lab.data().join("Readme.txt")).unwrap();
    let id = lab.import(
        "Mod",
        &[
            ("meshes/a.nif", b"a"),
            ("meshes/deep/b.nif", b"b"),
            ("readme.txt", b"text"),
            ("fine.txt", b"fine"),
        ],
    );
    let view = lab.compare(&[&id]);
    // The shared parent is reported once.
    assert_eq!(
        blocks(&view),
        [
            ("TARGET_NOT_DIRECTORY", "Meshes"),
            ("TARGET_NOT_FILE", "Readme.txt"),
        ]
    );
    for key in ["meshes/a.nif", "meshes/deep/b.nif", "readme.txt"] {
        assert_eq!(operation(&view, key), "blocked", "{key}");
    }
    assert_eq!(operation(&view, "fine.txt"), "add");
}

#[test]
fn similar_names_on_disk_are_ambiguous() {
    let mut lab = Lab::new();
    let id = lab.import(
        "Mod",
        &[("a.dds", b"a"), ("folder/b.dds", b"b"), ("c.dds", b"c")],
    );
    // Full-width letters share a comparison key but are separate Windows names.
    lab.put("\u{FF41}.dds", b"unrelated");
    lab.put("Folder/x", b"");
    lab.put("\u{FF46}older/x", b"");
    let view = lab.compare(&[&id]);
    assert_eq!(
        blocks(&view),
        [
            ("AMBIGUOUS_TARGET", "Folder"),
            ("AMBIGUOUS_TARGET", "\u{FF41}.dds"),
        ]
    );
    assert_eq!(operation(&view, "a.dds"), "blocked");
    assert_eq!(operation(&view, "folder/b.dds"), "blocked");
    assert_eq!(operation(&view, "c.dds"), "add");
}

/// Meaningful on case-sensitive volumes. Elsewhere the second write reuses the first file.
#[test]
fn case_variants_on_disk_are_ambiguous() {
    let mut lab = Lab::new();
    let (oak, snow) = lab.oak_and_snow();
    lab.put("textures/STONE.DDS", b"BASE");
    let view = lab.compare(&[&oak, &snow]);
    if fs::read_dir(lab.data().join("textures")).unwrap().count() == 2 {
        assert_eq!(blocks(&view), [("AMBIGUOUS_TARGET", "textures/STONE.DDS")]);
        assert_eq!(operation(&view, STONE), "blocked");
    } else {
        assert!(view.blockers.is_empty());
        assert_eq!(operation(&view, STONE), "replace");
    }
}

#[test]
fn an_unusable_target_blocks_every_file_once() {
    let mut lab = Lab::new();
    let (oak, snow) = lab.oak_and_snow();
    fs::write(lab.at("plain"), "file").unwrap();
    for target in ["missing", "plain", "plain/Data"] {
        let view = lab
            .run(&on(&[&oak, &snow]), &[], Some(&lab.at(target)))
            .unwrap();
        assert_eq!(blocks(&view), [("INVALID_TARGET", "")], "{target}");
        assert_eq!(operation(&view, STONE), "blocked");
        assert_eq!(operation(&view, TREE), "blocked");
    }
    let view = lab.run(&on(&[&oak]), &[], Some(Path::new(""))).unwrap();
    assert_eq!(blocks(&view), [("INVALID_TARGET", "")]);
}

#[cfg(unix)]
#[test]
fn links_are_never_followed() {
    use std::os::unix::fs::symlink;
    let mut lab = Lab::new();
    let id = lab.import(
        "Mod",
        &[
            ("direct.txt", b"same"),
            ("dangling.txt", b"new"),
            ("meshes/a.nif", b"a"),
            ("textures/deep/a.dds", b"a"),
        ],
    );
    fs::create_dir_all(lab.at("outside/deep")).unwrap();
    fs::write(lab.at("outside/file"), "same").unwrap();
    fs::write(lab.at("outside/deep/a.dds"), "a").unwrap();
    symlink(lab.at("outside/file"), lab.data().join("Direct.txt")).unwrap();
    symlink(lab.at("nowhere"), lab.data().join("dangling.txt")).unwrap();
    symlink(lab.at("outside"), lab.data().join("Textures")).unwrap();
    symlink(lab.at("outside"), lab.data().join("unrelated")).unwrap();
    let view = lab.compare(&[&id]);
    assert_eq!(
        blocks(&view),
        ["Direct.txt", "Textures", "dangling.txt"].map(|path| ("TARGET_LINK", path))
    );
    for key in ["direct.txt", "dangling.txt", "textures/deep/a.dds"] {
        assert_eq!(operation(&view, key), "blocked", "{key}");
        assert_eq!(file(&view, key).before_digest, None);
    }
    assert_eq!(operation(&view, "meshes/a.nif"), "add");

    // A trailing separator normally makes the OS follow the link.
    symlink(lab.data(), lab.at("alias")).unwrap();
    for path in ["alias", "alias/", "alias/."] {
        let view = lab.run(&on(&[&id]), &[], Some(&lab.at(path))).unwrap();
        assert_eq!(blocks(&view), [("INVALID_TARGET", "")], "{path}");
    }

    // A blob replaced by a link to identical bytes is still refused.
    let blob = lab.blob(b"new");
    fs::rename(&blob, lab.at("moved")).unwrap();
    symlink(lab.at("moved"), &blob).unwrap();
    // Problems on both sides of one file are listed together.
    let view = lab.compare(&[&id]);
    assert!(blocks(&view).contains(&("DAMAGED_OBJECT", "dangling.txt")));
    assert!(blocks(&view).contains(&("TARGET_LINK", "dangling.txt")));
}

#[cfg(unix)]
#[test]
fn unreadable_items_block_only_when_relevant() {
    use std::os::unix::fs::PermissionsExt;
    let mut lab = Lab::new();
    let id = lab.import(
        "Mod",
        &[
            ("locked/a", b"a"),
            ("locked/b", b"b"),
            ("file", b"file"),
            ("open", b"open"),
        ],
    );
    lab.put("Locked/a", b"a");
    lab.put("Private/diary", b"secret");
    lab.put("File", b"file");
    let mode = |path: &str, mode: u32| {
        fs::set_permissions(lab.data().join(path), fs::Permissions::from_mode(mode)).unwrap()
    };
    for path in ["Locked", "Private", "File"] {
        mode(path, 0o000);
    }
    let restricted = fs::read_dir(lab.data().join("Locked")).is_err();
    let view = lab.compare(&[&id]);
    for path in ["Locked", "Private", "File"] {
        mode(path, 0o700);
    }
    // Root ignores these permissions.
    if restricted {
        assert_eq!(
            blocks(&view),
            [
                ("TARGET_UNREADABLE", "File"),
                ("TARGET_UNREADABLE", "Locked")
            ]
        );
        for key in ["file", "locked/a", "locked/b"] {
            assert_eq!(operation(&view, key), "blocked", "{key}");
        }
    }
    assert_eq!(operation(&view, "open"), "add");
}

/// Junctions need no special privilege, unlike Windows symbolic links.
#[cfg(windows)]
#[test]
fn junctions_are_never_followed() {
    let mut lab = Lab::new();
    let id = lab.import("Mod", &[("textures/a.dds", b"a"), ("b", b"b")]);
    fs::create_dir(lab.at("outside")).unwrap();
    fs::write(lab.at("outside/a.dds"), "a").unwrap();
    let junction = |link: PathBuf, to: PathBuf| {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([link, to])
            .status()
            .unwrap();
        assert!(made.success());
    };
    junction(lab.data().join("Textures"), lab.at("outside"));
    let view = lab.compare(&[&id]);
    assert_eq!(blocks(&view), [("TARGET_LINK", "Textures")]);
    assert_eq!(operation(&view, "textures/a.dds"), "blocked");
    assert_eq!(operation(&view, "b"), "add");
    junction(lab.at("alias"), lab.data());
    let view = lab.run(&on(&[&id]), &[], Some(&lab.at("alias"))).unwrap();
    assert_eq!(blocks(&view), [("INVALID_TARGET", "")]);
}
