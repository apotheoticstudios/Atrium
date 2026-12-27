//! All files are synthetic and live in temporary folders.
use super::*;
use crate::{Action, Store, Target};
use serde_json::json;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

const ID: &str = "default";
const OTHER: &str = "3f9a0c5e7b1d4826a0c4e8f2b6d01357";

struct World(TempDir);

impl World {
    fn new() -> Self {
        let world = Self(tempfile::tempdir().unwrap());
        for folder in ["atrium.library", "picked", "exports"] {
            fs::create_dir(world.path(folder)).unwrap();
        }
        world
    }
    fn path(&self, relative: &str) -> PathBuf {
        let mut path = self.0.path().to_path_buf();
        path.extend(relative.split('/').filter(|part| !part.is_empty()));
        path
    }
    fn library(&self) -> PathBuf {
        self.path("atrium.library")
    }
    fn vault(&self, relative: &str) -> PathBuf {
        self.path(&format!("atrium.library/profiles/{relative}"))
    }
    /// Adds files to the folder that the user picks for an import.
    fn pick(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            put(&self.path(&format!("picked/{path}")), text);
        }
    }
    fn import(&self, group: Group) -> Result<ProfileData> {
        import(&self.library(), ID, group, &self.path("picked"))
    }
    fn export(&self, group: Group) -> Result<ProfileData> {
        export(&self.library(), ID, group, &self.path("exports"))
    }
    /// Nothing may stay behind in staging, whether a call worked or not.
    fn assert_no_leftovers(&self) {
        let staging = self.path("atrium.library/staging");
        assert!(!staging.exists() || tree(&staging).is_empty());
        for (path, _) in tree(&self.path("exports")) {
            assert!(!path.starts_with(".atrium"), "{path}");
        }
    }
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Every file with its contents. Folders end in a slash.
fn tree(root: &Path) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if entry.file_type().unwrap().is_dir() {
            for (path, text) in tree(&entry.path()) {
                found.insert(format!("{name}/{path}"), text);
            }
            found.insert(format!("{name}/"), String::new());
        } else {
            let bytes = fs::read(entry.path()).unwrap_or_default();
            found.insert(name, String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    found
}

fn files(expected: &[(&str, &str)]) -> BTreeMap<String, String> {
    expected
        .iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect()
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> &'static str {
    result.unwrap_err().code
}

/// File counts and sizes in the order of `GROUPS`.
fn counts(data: &ProfileData) -> [(usize, u64); 4] {
    let groups: Vec<_> = data.groups.iter().map(|info| info.group).collect();
    assert_eq!(groups, GROUPS);
    [0, 1, 2, 3].map(|i| (data.groups[i].files, data.groups[i].bytes))
}

#[test]
fn summary_creates_folders_and_matches_the_interface() {
    let world = World::new();
    fs::remove_dir(world.library()).unwrap();
    let data = summary(&world.library(), ID).unwrap();
    assert_eq!(
        serde_json::to_value(&data).unwrap(),
        json!({
            "folder": world.vault(ID).to_str().unwrap(),
            "groups": [
                { "group": "saves", "files": 0, "bytes": 0, "problem": null },
                { "group": "ini", "files": 0, "bytes": 0, "problem": null },
                { "group": "plugins", "files": 0, "bytes": 0, "problem": null },
                { "group": "output", "files": 0, "bytes": 0, "problem": null },
            ],
        })
    );
    let created = files(&[
        ("ini/", ""),
        ("output/", ""),
        ("plugins/", ""),
        ("saves/", ""),
    ]);
    assert_eq!(tree(&world.vault(ID)), created);

    put(&world.vault("default/saves/Save1.ess"), "12345");
    put(&world.vault("default/output/meshes/a.nif"), "123");
    let data = summary(&world.library(), ID).unwrap();
    assert_eq!(counts(&data), [(1, 5), (0, 0), (0, 0), (1, 3)]);
    // A missing parent usually means a drive that is not connected.
    assert_eq!(code(summary(&world.path("absent/x.library"), ID)), "IO");
    assert!(!world.path("absent").exists());
}

#[test]
fn folder_returns_the_groups_real_folder() {
    let world = World::new();
    for group in GROUPS {
        let name = serde_json::to_value(group).unwrap();
        let parsed: Group = serde_json::from_value(name.clone()).unwrap();
        assert_eq!(parsed, group);
        let path = folder(&world.library(), OTHER, group).unwrap();
        assert_eq!(path, world.vault(OTHER).join(name.as_str().unwrap()));
        assert!(path.is_dir());
    }
    assert!(serde_json::from_value::<Group>(json!("Saves")).is_err());
}

#[test]
fn ids_name_exactly_one_folder() {
    let world = World::new();
    for id in [ID, OTHER, "a", "winter-run_2", &"f".repeat(64)] {
        let data = summary(&world.library(), id).unwrap();
        assert_eq!(Path::new(&data.folder), world.vault(id));
    }
    let before = tree(&world.library());
    let long = "f".repeat(65);
    for id in [
        "",
        ".",
        "..",
        "../x",
        "a/b",
        "a/",
        "/a",
        "a\\b",
        "..\\x",
        "C:",
        "C:x",
        "a\0b",
        "a\nb",
        "a.",
        "a ",
        "con",
        "NUL.txt",
        "PROGRA~1",
        "a\u{202E}b",
        &long,
        // These would share a folder with an ID above on most drives.
        "Default",
        "DEFAULT",
        "A",
        "\u{FF41}",
    ] {
        assert_eq!(
            code(summary(&world.library(), id)),
            "INVALID_PROFILE",
            "{id:?}"
        );
        assert_eq!(
            code(folder(&world.library(), id, Group::Saves)),
            "INVALID_PROFILE"
        );
        let picked = world.path("picked");
        for action in [import, export] {
            let result = action(&world.library(), id, Group::Saves, &picked);
            assert_eq!(code(result), "INVALID_PROFILE", "{id:?}");
        }
    }
    assert_eq!(tree(&world.library()), before);
    assert_eq!(code(summary(Path::new("relative"), ID)), "INVALID_LIBRARY");
    assert!(!Path::new("relative").exists());
}

#[test]
fn a_flat_group_takes_only_its_own_files() {
    let world = World::new();
    world.pick(&[
        ("Save 1 - Lydia  Whiterun.ess", "save"),
        ("Save 1 - Lydia  Whiterun.SKSE", "cosave"),
        ("Save 1.ess.bak", "x"),
        ("ess", "x"),
        ("._Save 1.ess", "x"),
        ("nested/Save 2.ess", "x"),
        ("SKYRIM.ini", "[General]"),
        ("SkyrimPrefs.ini", "[Display]"),
        ("skyrimcustom.ini", "[Archive]"),
        ("SkyrimVR.ini", "x"),
        ("Plugins.txt", "*a.esp"),
        ("loadorder.txt", "a.esp"),
        ("plugins.txt.bak", "x"),
        // Harmless here, since the name is not one that any group takes.
        ("PROGRA~1.log", "x"),
    ]);
    let picked = tree(&world.path("picked"));
    let data = world.import(Group::Saves).unwrap();
    assert_eq!(counts(&data), [(2, 10), (0, 0), (0, 0), (0, 0)]);
    world.import(Group::Ini).unwrap();
    let data = world.import(Group::Plugins).unwrap();
    assert_eq!(counts(&data), [(2, 10), (3, 27), (2, 11), (0, 0)]);
    let expected = [
        ("ini/", ""),
        ("ini/SKYRIM.ini", "[General]"),
        ("ini/SkyrimPrefs.ini", "[Display]"),
        ("ini/skyrimcustom.ini", "[Archive]"),
        ("output/", ""),
        ("plugins/", ""),
        ("plugins/Plugins.txt", "*a.esp"),
        ("plugins/loadorder.txt", "a.esp"),
        ("saves/", ""),
        ("saves/Save 1 - Lydia  Whiterun.SKSE", "cosave"),
        ("saves/Save 1 - Lydia  Whiterun.ess", "save"),
    ];
    assert_eq!(tree(&world.vault(ID)), files(&expected));
    assert_eq!(tree(&world.path("picked")), picked);
    world.assert_no_leftovers();
}

#[test]
fn output_takes_nested_files_and_joins_existing_folders() {
    let world = World::new();
    put(&world.vault("default/output/Meshes/Actors/old.hkx"), "old");
    world.pick(&[
        ("meshes/actors/new.hkx", "new"),
        ("meshes/other/deep/file.nif", "deep"),
        ("log.txt", ""),
        (".DS_Store", "x"),
        ("meshes/._new.hkx", "x"),
        ("meshes/Thumbs.db", "x"),
    ]);
    fs::create_dir_all(world.path("picked/empty/inner")).unwrap();
    let data = world.import(Group::Output).unwrap();
    assert_eq!(counts(&data)[3], (4, 10));
    let expected = [
        ("Meshes/", ""),
        ("Meshes/Actors/", ""),
        ("Meshes/Actors/new.hkx", "new"),
        ("Meshes/Actors/old.hkx", "old"),
        ("Meshes/other/", ""),
        ("Meshes/other/deep/", ""),
        ("Meshes/other/deep/file.nif", "deep"),
        ("log.txt", ""),
    ];
    assert_eq!(tree(&world.vault("default/output")), files(&expected));
    world.assert_no_leftovers();
}

#[test]
fn importing_again_adds_only_what_is_new() {
    let world = World::new();
    world.pick(&[("Save1.ess", "one"), ("Save2.ess", "two")]);
    world.import(Group::Saves).unwrap();
    let existing = world.vault("default/saves/Save1.ess");
    #[cfg(unix)]
    let before = existing.metadata().unwrap();
    #[cfg(windows)]
    let before = crate::deployment::path_id(&existing).unwrap();
    world.pick(&[("Save3.ess", "three")]);
    let data = world.import(Group::Saves).unwrap();
    assert_eq!(counts(&data)[0], (3, 11));
    #[cfg(unix)]
    assert!(same_file(&before, &existing.metadata().unwrap()));
    #[cfg(windows)]
    assert_eq!(before, crate::deployment::path_id(&existing).unwrap());

    // The same save with its name in another case, as an older tool might write it.
    fs::remove_file(world.path("picked/Save1.ess")).unwrap();
    world.pick(&[("SAVE1.ESS", "one")]);
    assert_eq!(counts(&world.import(Group::Saves).unwrap())[0], (3, 11));

    // Copying a save to an older Mac drive and back can split its accents.
    put(&world.vault("default/saves/Zo\u{EB}.ess"), "four");
    world.pick(&[("Zoe\u{308}.ess", "four")]);
    assert_eq!(counts(&world.import(Group::Saves).unwrap())[0], (4, 15));
}

#[test]
fn an_interrupted_import_can_be_repeated() {
    let world = World::new();
    world.pick(&[("a/1.txt", "one"), ("a/2.txt", "two"), ("b/3.txt", "three")]);
    // A crash stops between two files, so one is in place and staging is still there.
    let stale = world.path("atrium.library/staging/profile-crash/0");
    put(&stale, "one");
    fs::create_dir_all(world.vault("default/output/a")).unwrap();
    fs::hard_link(&stale, world.vault("default/output/a/1.txt")).unwrap();
    let data = world.import(Group::Output).unwrap();
    assert_eq!(counts(&data)[3], (3, 11));
    assert_eq!(
        tree(&world.vault("default/output")),
        tree(&world.path("picked"))
    );
    assert!(stale.exists());
}

#[test]
fn a_different_file_blocks_the_whole_import() {
    let world = World::new();
    // One has another size. The other can only be told apart by its contents.
    for text in ["longer than before", "ONE"] {
        let saves = world.vault("default/saves");
        put(&saves.join("Save5.ess"), "one");
        let before = tree(&saves);
        world.pick(&[
            ("Save1.ess", "new"),
            ("save5.ess", text),
            ("Save9.ess", "new"),
        ]);
        assert_eq!(code(world.import(Group::Saves)), "FILE_EXISTS");
        assert_eq!(tree(&saves), before);
    }
    // Similar names that Windows keeps apart are not the same file.
    let world = World::new();
    put(&world.vault("default/output/file.txt"), "same");
    world.pick(&[("\u{FB01}le.txt", "same")]);
    assert_eq!(code(world.import(Group::Output)), "FILE_EXISTS");
    world.assert_no_leftovers();
}

#[test]
fn a_file_and_a_folder_cannot_share_a_name() {
    for (existing, picked) in [
        ("tools", "Tools/log.txt"),
        ("tools/log.txt", "Tools"),
        // The drive would allow these, but the names are too similar for Windows.
        ("file", "\u{FF46}ile/log.txt"),
        ("file/log.txt", "\u{FF46}ile"),
    ] {
        let world = World::new();
        put(&world.vault(&format!("default/output/{existing}")), "kept");
        world.pick(&[("a.txt", "new"), (picked, "new")]);
        let output = world.vault("default/output");
        let before = tree(&output);
        assert_eq!(code(world.import(Group::Output)), "FILE_EXISTS");
        assert_eq!(tree(&output), before);
    }
    let world = World::new();
    put(&world.vault("default/output/files/a.txt"), "kept");
    world.pick(&[
        ("0.txt", "new"),
        ("new/1.txt", "new"),
        ("\u{FB01}les/b.txt", "new"),
    ]);
    let output = world.vault("default/output");
    let before = tree(&output);
    assert_eq!(code(world.import(Group::Output)), "AMBIGUOUS_NAME");
    assert_eq!(tree(&output), before);
    world.assert_no_leftovers();
}

#[test]
fn a_bad_file_blocks_only_its_own_group() {
    let world = World::new();
    put(&world.vault("default/output/PROGRA~1/x.txt"), "1");
    world.pick(&[("Save1.ess", "12345")]);
    for data in [
        world.import(Group::Saves),
        world.export(Group::Saves),
        summary(&world.library(), ID),
    ] {
        let data = data.unwrap();
        assert_eq!(counts(&data), [(1, 5), (0, 0), (0, 0), (0, 0)]);
        let blocked: Vec<_> = data.groups.iter().filter(|g| g.problem.is_some()).collect();
        assert_eq!((blocked.len(), blocked[0].group), (1, Group::Output));
    }
    assert_eq!(code(world.export(Group::Output)), "UNSAFE_NAME");
}

#[test]
fn names_that_windows_cannot_keep_are_refused() {
    let world = World::new();
    world.pick(&[("a.ess", "1"), ("\u{FF41}.ess", "2")]);
    assert_eq!(code(world.import(Group::Saves)), "AMBIGUOUS_NAME");
    let world = World::new();
    world.pick(&[("ok.txt", "1"), ("tools/PROGRA~1/x.txt", "2")]);
    assert_eq!(code(world.import(Group::Output)), "UNSAFE_NAME");
    #[cfg(unix)]
    for name in ["a:b.ess", "a\\b.ess", "NUL.ess", "a\u{202E}.ess", "a\n.ess"] {
        let world = World::new();
        world.pick(&[("ok.ess", "1"), (name, "2")]);
        for group in [Group::Saves, Group::Output] {
            assert_eq!(code(world.import(group)), "UNSAFE_NAME", "{name:?}");
        }
        assert_eq!(counts(&summary(&world.library(), ID).unwrap()), [(0, 0); 4]);
        // The same goes for a file that something else put into the profile.
        put(&world.vault("default/saves").join(name), "3");
        assert_eq!(code(world.export(Group::Saves)), "UNSAFE_NAME");
        world.assert_no_leftovers();
    }
}

#[test]
fn an_import_needs_a_folder_with_matching_files() {
    let world = World::new();
    world.pick(&[("nested/Save1.ess", "x"), ("notes.md", "x")]);
    for group in [Group::Saves, Group::Ini, Group::Plugins] {
        assert_eq!(code(world.import(group)), "NOTHING_TO_IMPORT");
    }
    fs::create_dir_all(world.path("empty/inner")).unwrap();
    put(&world.path("empty/.DS_Store"), "x");
    let library = world.library();
    let result = import(&library, ID, Group::Output, &world.path("empty"));
    assert_eq!(code(result), "NOTHING_TO_IMPORT");
    for path in [
        world.path("missing"),
        world.path("picked/notes.md"),
        PathBuf::from("picked"),
        PathBuf::new(),
    ] {
        for action in [import, export] {
            let result = action(&library, ID, Group::Output, &path);
            assert_eq!(code(result), "INVALID_FOLDER", "{path:?}");
        }
    }
}

#[test]
fn chosen_folders_must_be_apart_from_the_library() {
    let world = World::new();
    put(&world.vault("default/saves/Save1.ess"), "one");
    fs::create_dir(world.vault("another")).unwrap();
    summary(&world.library(), ID).unwrap();
    let before = tree(world.0.path());
    let mut overlapping = vec![
        world.library(),
        world.library().join(""),
        world.vault("default/saves"),
        world.vault("another"),
        world.path(""),
        world.path("picked/../atrium.library"),
    ];
    // A second spelling of the library, on drives that ignore case.
    if world.path("ATRIUM.LIBRARY").exists() {
        overlapping.push(world.path("ATRIUM.LIBRARY/profiles"));
    }
    for path in overlapping {
        for action in [import, export] {
            let result = action(&world.library(), ID, Group::Saves, &path);
            assert_eq!(code(result), "FOLDER_OVERLAP", "{path:?}");
        }
    }
    assert_eq!(tree(world.0.path()), before);
}

#[test]
fn imports_are_bounded() {
    let limits = |entries, bytes, text| Limits {
        entries,
        bytes,
        text,
    };
    let world = World::new();
    world.pick(&[("Skyrim.ini", "12345"), ("SkyrimPrefs.ini", "12345")]);
    let attempt = |limits: Limits| {
        import_within(
            &world.library(),
            ID,
            Group::Ini,
            &world.path("picked"),
            &limits,
        )
    };
    for refused in [limits(1, 10, 5), limits(2, 9, 5), limits(2, 10, 4)] {
        assert_eq!(code(attempt(refused)), "PROFILE_LIMIT");
        assert_eq!(counts(&summary(&world.library(), ID).unwrap())[1], (0, 0));
    }
    attempt(limits(2, 10, 5)).unwrap();
    // Nothing is added this time, so the limits still hold.
    attempt(limits(2, 10, 5)).unwrap();

    // A folder full of other things is not searched to the end.
    world.pick(&[("notes.md", "")]);
    assert_eq!(code(attempt(limits(2, 10, 5))), "PROFILE_LIMIT");
    attempt(limits(3, 10, 5)).unwrap();

    // Files already in the profile count too.
    put(&world.path("more/SkyrimCustom.ini"), "1");
    for (bounds, allowed) in [
        (limits(2, 99, 99), false),
        (limits(3, 10, 99), false),
        (limits(3, 11, 99), true),
    ] {
        let more = world.path("more");
        let result = import_within(&world.library(), ID, Group::Ini, &more, &bounds);
        assert_eq!(result.is_ok(), allowed);
    }
    world.assert_no_leftovers();
}

#[test]
fn an_import_that_fails_halfway_takes_its_files_back() {
    let world = World::new();
    let dir = folder(&world.library(), ID, Group::Output).unwrap();
    put(&dir.join("kept/old.txt"), "old");
    let stage = world.path("stage");
    let fresh: Vec<_> = ["a.txt", "kept/b.txt", "new/deep/c.txt", "z.txt"]
        .iter()
        .enumerate()
        .map(|(index, path)| {
            put(&stage.join(index.to_string()), "new");
            let entry = Entry {
                path: path.to_string(),
                bytes: 3,
            };
            (*path, entry)
        })
        .collect();
    let fresh: Vec<_> = fresh.iter().map(|(key, entry)| (*key, entry)).collect();
    let mut folders = scan(&dir, Group::Output, 99).unwrap().folders;

    // This one appears after the check for existing files.
    put(&dir.join("z.txt"), "someone else's");
    let before = tree(&dir);
    let result = publish(&stage, &dir, &mut folders.clone(), &fresh);
    assert_eq!(code(result), "FILE_EXISTS");
    assert_eq!(tree(&dir), before);

    // So does this folder.
    fs::remove_file(dir.join("z.txt")).unwrap();
    fs::create_dir(dir.join("new")).unwrap();
    let before = tree(&dir);
    let result = publish(&stage, &dir, &mut folders.clone(), &fresh);
    assert_eq!(code(result), "FILE_EXISTS");
    assert_eq!(tree(&dir), before);

    fs::remove_dir(dir.join("new")).unwrap();
    publish(&stage, &dir, &mut folders, &fresh).unwrap();
    assert_eq!(tree(&dir)["new/deep/c.txt"], "new");
}

#[test]
fn undoing_an_import_keeps_files_that_replaced_its_own() {
    let world = World::new();
    let [staged, dest] = ["staged", "dest"].map(|name| world.path(name));
    put(&staged, "ours");
    put(&dest, "theirs");
    let folder = world.path("folder");
    put(&folder.join("theirs.txt"), "theirs");
    drop(Added {
        files: vec![(staged, dest.clone())],
        folders: vec![folder.clone()],
    });
    assert_eq!(fs::read_to_string(dest).unwrap(), "theirs");
    assert!(folder.join("theirs.txt").exists());
}

#[test]
fn a_file_that_changes_while_it_is_read_is_refused() {
    let world = World::new();
    let path = world.path("picked/Save1.ess");
    put(&path, "12345");
    assert_eq!(code(read(&path, 4, |_| Ok(()))), "FILE_CHANGED");
    let edits: [fn(&Path); 4] = [
        |path| fs::write(path, "1234567").unwrap(),
        |path| fs::write(path, "1").unwrap(),
        // Some drives store dates too coarsely to show a quick change.
        |path| {
            let date = path.metadata().unwrap().modified().unwrap();
            fs::write(path, "1").unwrap();
            let file = File::options().write(true).open(path).unwrap();
            file.set_modified(date).unwrap();
        },
        |path| {
            fs::write(path, "54321").unwrap();
            let file = File::options().write(true).open(path).unwrap();
            let later = SystemTime::now() + Duration::from_secs(9);
            file.set_modified(later).unwrap();
        },
    ];
    for edit in edits {
        put(&path, "12345");
        let result = read(&path, 5, |_| {
            edit(&path);
            Ok(())
        });
        assert_eq!(code(result), "FILE_CHANGED");
    }
    put(&path, "12345");
    let (first, _) = read(&path, 5, |_| Ok(())).unwrap();
    let mut copied = Vec::new();
    let (second, _) = read(&path, 5, |chunk| copied.write_all(chunk)).unwrap();
    assert_eq!((first, copied.as_slice()), (second, &b"12345"[..]));
}

#[test]
fn copies_keep_dates_and_share_nothing() {
    let world = World::new();
    let large = "0123456789abcdef".repeat(CHUNK / 8);
    world.pick(&[("Save1.ess", "one"), ("Save2.ess", &large)]);
    let source = world.path("picked/Save1.ess");
    let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
    let file = File::options().write(true).open(&source).unwrap();
    file.set_modified(date).unwrap();
    drop(file);
    // A read-only original must not stop the game from updating the copy.
    let mut permissions = source.metadata().unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&source, permissions).unwrap();

    world.import(Group::Saves).unwrap();
    import(&world.library(), OTHER, Group::Saves, &world.path("picked")).unwrap();
    world.export(Group::Saves).unwrap();
    let copies = [
        world.vault("default/saves"),
        world.vault(&format!("{OTHER}/saves")),
        world.path("exports/Atrium saves default"),
    ];
    for copy in &copies {
        let meta = copy.join("Save1.ess").metadata().unwrap();
        assert_eq!(meta.modified().unwrap(), date);
        assert!(!meta.permissions().readonly());
        assert_eq!(fs::read_to_string(copy.join("Save2.ess")).unwrap(), large);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            assert_eq!(meta.nlink(), 1);
        }
    }
    fs::write(copies[0].join("Save1.ess"), "played on").unwrap();
    for path in [
        &source,
        &copies[1].join("Save1.ess"),
        &copies[2].join("Save1.ess"),
    ] {
        assert_eq!(fs::read_to_string(path).unwrap(), "one");
    }
}

#[test]
fn exports_go_to_new_folders_and_can_be_imported() {
    let world = World::new();
    assert_eq!(code(world.export(Group::Output)), "NOTHING_TO_EXPORT");
    assert!(tree(&world.path("exports")).is_empty());

    let output = world.vault("default/output");
    put(&output.join("Meshes/a.nif"), "mesh");
    put(&output.join("log.txt"), "log");
    put(&output.join("Meshes/.DS_Store"), "x");
    fs::create_dir(output.join("empty")).unwrap();
    // Neither a file nor a folder may be reused, even an empty one.
    put(&world.path("exports/Atrium output default"), "mine");
    fs::create_dir(world.path("exports/Atrium output default (2)")).unwrap();
    let before = tree(&output);
    for _ in 0..2 {
        let data = world.export(Group::Output).unwrap();
        assert_eq!(Path::new(&data.folder), world.vault(ID));
        assert_eq!(counts(&data)[3], (2, 7));
    }
    let expected = [
        ("Atrium output default", "mine"),
        ("Atrium output default (2)/", ""),
        ("Atrium output default (3)/", ""),
        ("Atrium output default (3)/Meshes/", ""),
        ("Atrium output default (3)/Meshes/a.nif", "mesh"),
        ("Atrium output default (3)/log.txt", "log"),
        ("Atrium output default (4)/", ""),
        ("Atrium output default (4)/Meshes/", ""),
        ("Atrium output default (4)/Meshes/a.nif", "mesh"),
        ("Atrium output default (4)/log.txt", "log"),
    ];
    assert_eq!(tree(&world.path("exports")), files(&expected));
    assert_eq!(tree(&output), before);

    let exported = world.path("exports/Atrium output default (3)");
    let data = import(&world.library(), OTHER, Group::Output, &exported).unwrap();
    assert_eq!(counts(&data)[3], (2, 7));
    assert_eq!(tree(&world.vault(OTHER).join("output")), tree(&exported));
}

#[test]
fn exports_stay_out_of_game_folders() {
    let world = World::new();
    put(&world.vault("default/ini/Skyrim.ini"), "x");
    put(&world.path("game/SkyrimSE.exe"), "");
    fs::create_dir_all(world.path("game/Data/meshes")).unwrap();
    let before = tree(&world.path("game"));
    for path in ["game", "game/Data", "game/Data/meshes"] {
        let result = export(&world.library(), ID, Group::Ini, &world.path(path));
        assert_eq!(code(result), "GAME_FOLDER", "{path}");
    }
    assert_eq!(tree(&world.path("game")), before);
}

#[test]
fn deleting_a_profile_keeps_its_files() {
    let world = World::new();
    let mut store = Store::open(&world.path("atrium.sqlite3")).unwrap();
    let create = |name: &str| Action::Create {
        name: name.into(),
        source: None,
    };
    let view = store.execute(create("Test")).unwrap();
    let id = view.selected_id.unwrap();
    let revision = view.profiles.iter().find(|p| p.id == id).unwrap().revision;
    world.pick(&[("Save1.ess", "one")]);
    import(&world.library(), &id, Group::Saves, &world.path("picked")).unwrap();
    let target = Target {
        id: id.clone(),
        revision,
    };
    let left = store.execute(Action::Delete { target }).unwrap();
    assert!(left.profiles.iter().all(|profile| profile.id != id));
    assert_eq!(counts(&summary(&world.library(), &id).unwrap())[0], (1, 3));
    // A new profile gets a new ID, so it cannot pick these up.
    let next = store.execute(create("Test")).unwrap().selected_id.unwrap();
    assert_eq!(
        counts(&summary(&world.library(), &next).unwrap())[0],
        (0, 0)
    );
}

#[test]
fn finder_aliases_are_refused() {
    let world = World::new();
    let alias = String::from_utf8([FINDER_ALIAS, &[56, 0, 0, 0]].concat()).unwrap();
    world.pick(&[("Skyrim.ini", "[General]"), ("SkyrimPrefs.ini", &alias)]);
    assert_eq!(code(world.import(Group::Ini)), "UNSAFE_FILE");
    assert_eq!(counts(&summary(&world.library(), ID).unwrap())[1], (0, 0));
    put(&world.vault("default/ini/SkyrimPrefs.ini"), &alias);
    assert_eq!(code(world.export(Group::Ini)), "UNSAFE_FILE");
    assert!(tree(&world.path("exports")).is_empty());
    world.assert_no_leftovers();
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::{os::unix::fs::symlink, process::Command};

    #[test]
    fn links_in_the_chosen_folder_are_refused() {
        for (group, name) in [
            (Group::Saves, "Save2.ess"),
            (Group::Ini, "SkyrimPrefs.ini"),
            (Group::Plugins, "loadorder.txt"),
            (Group::Output, "meshes/link"),
        ] {
            let world = World::new();
            put(&world.path("outside/file"), "private");
            world.pick(&[
                ("Save1.ess", "1"),
                ("Skyrim.ini", "2"),
                ("plugins.txt", "3"),
                ("meshes/a.nif", "4"),
            ]);
            let link = world.path(&format!("picked/{name}"));
            for target in ["outside/file", "outside", "missing"] {
                symlink(world.path(target), &link).unwrap();
                assert_eq!(code(world.import(group)), "UNSAFE_FILE", "{name}");
                fs::remove_file(&link).unwrap();
            }
            assert_eq!(counts(&summary(&world.library(), ID).unwrap()), [(0, 0); 4]);
            // A link that the group would not take anyway is ignored.
            if group != Group::Output {
                symlink(world.path("outside"), world.path("picked/shortcut")).unwrap();
                world.import(group).unwrap();
            }
            world.assert_no_leftovers();
        }
    }

    #[test]
    fn special_files_are_refused_without_opening_them() {
        let world = World::new();
        // Opening a pipe would wait for a writer forever.
        let pipe = world.path("picked/Save1.ess");
        let status = Command::new("mkfifo").arg(&pipe).status().unwrap();
        assert!(status.success());
        for group in [Group::Saves, Group::Output] {
            assert_eq!(code(world.import(group)), "UNSAFE_FILE");
        }
        assert_eq!(code(read(&pipe, 0, |_| Ok(()))), "UNSAFE_FILE");
        fs::remove_file(&pipe).unwrap();
        fs::create_dir(&pipe).unwrap();
        assert_eq!(code(world.import(Group::Saves)), "UNSAFE_FILE");
    }

    #[test]
    fn a_link_cannot_be_chosen() {
        let world = World::new();
        world.pick(&[("Save1.ess", "one")]);
        put(&world.vault("default/saves/Save2.ess"), "two");
        let link = world.path("link");
        symlink(world.path("picked"), &link).unwrap();
        // The separator would otherwise make the system follow it.
        for path in [link.clone(), link.join("")] {
            for action in [import, export] {
                let result = action(&world.library(), ID, Group::Saves, &path);
                assert_eq!(code(result), "INVALID_FOLDER");
            }
        }
        // A link further up is resolved first, which must not hide the library.
        fs::remove_file(&link).unwrap();
        symlink(world.0.path(), &link).unwrap();
        for action in [import, export] {
            let inside = link.join("atrium.library/profiles");
            let result = action(&world.library(), ID, Group::Saves, &inside);
            assert_eq!(code(result), "FOLDER_OVERLAP");
        }
    }

    #[test]
    fn links_in_the_library_are_refused() {
        let world = World::new();
        world.pick(&[("Save1.ess", "one")]);
        let outside = world.path("outside");
        fs::create_dir_all(&outside).unwrap();
        for relative in ["", "profiles", "profiles/default", "profiles/default/saves"] {
            let path = world.path(&format!("atrium.library/{relative}"));
            summary(&world.library(), ID).unwrap();
            fs::remove_dir_all(&path).unwrap();
            symlink(&outside, &path).unwrap();
            assert_eq!(
                code(summary(&world.library(), ID)),
                "INVALID_LIBRARY",
                "{relative}"
            );
            assert_eq!(code(world.import(Group::Saves)), "INVALID_LIBRARY");
            assert_eq!(code(world.export(Group::Saves)), "INVALID_LIBRARY");
            let opened = folder(&world.library(), ID, Group::Saves);
            assert_eq!(code(opened), "INVALID_LIBRARY");
            fs::remove_file(&path).unwrap();
            // A file is no better.
            fs::write(&path, "").unwrap();
            assert_eq!(code(summary(&world.library(), ID)), "INVALID_LIBRARY");
            fs::remove_file(&path).unwrap();
        }
        symlink(&outside, world.path("atrium.library/staging")).unwrap();
        assert_eq!(code(world.import(Group::Saves)), "INVALID_LIBRARY");
        assert!(tree(&outside).is_empty());

        let save = world.vault("default/saves/Save9.ess");
        put(&world.path("private.txt"), "private");
        symlink(world.path("private.txt"), save).unwrap();
        let data = summary(&world.library(), ID).unwrap();
        assert!(data.groups[0].problem.as_ref().unwrap().contains("link"));
        assert_eq!(code(world.export(Group::Saves)), "UNSAFE_FILE");
        assert!(tree(&world.path("exports")).is_empty());
    }

    #[test]
    fn an_unreadable_file_leaves_nothing_behind() {
        use std::os::unix::fs::PermissionsExt;
        let world = World::new();
        world.pick(&[("a.txt", "1"), ("b/locked.txt", "2")]);
        put(&world.vault("default/output/b/locked.txt"), "2");
        put(&world.vault("default/output/kept.txt"), "3");
        let locked = ["picked/b", "atrium.library/profiles/default/output/b"]
            .map(|folder| world.path(folder).join("locked.txt"));
        for path in &locked {
            fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        }
        if File::open(&locked[0]).is_ok() {
            return; // Root can read everything.
        }
        let output = world.vault("default/output");
        let before = tree(&output);
        assert_eq!(code(world.import(Group::Output)), "IO");
        assert_eq!(code(world.export(Group::Output)), "IO");
        assert_eq!(tree(&output), before);
        assert!(tree(&world.path("exports")).is_empty());
        world.assert_no_leftovers();
    }
}
