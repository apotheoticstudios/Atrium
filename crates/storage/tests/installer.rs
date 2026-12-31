use atrium_storage::{
    installer::{Choice, Inspection, Kind, Package},
    launcher::LaunchAction,
    profile_data::Group,
    Action, Metadata, Progress, Row, Store, Target,
};
use rusqlite::Connection;
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipWriter};

const FOREST: &str = include_str!("../src/installer/forest.xml");
const PNG: &[u8] = b"\x89PNG\r\n\x1A\nnot much of a picture";
/// What the installer in `FOREST` picks from.
const FILES: [(&str, &[u8]); 16] = [
    ("fomod/info.xml", b"<fomod><Name>Forest</Name><Version>1.2</Version><Author>Ash</Author><Website>https://example.org/forest</Website><Description>Trees.</Description></fomod>"),
    ("fomod/ModuleConfig.xml", FOREST.as_bytes()),
    ("fomod/main.png", PNG),
    ("fomod/notes.png", b"no picture at all"),
    ("00 Core/Forest.esp", b"plugin"),
    ("00 Core/meshes/tree.nif", b"mesh"),
    ("2K/textures/bark.dds", b"small"),
    ("4K/textures/bark.dds", b"large"),
    ("4K/textures/leaf.dds", b"large leaf"),
    ("Extra/Readme.txt", b"read me"),
    ("Extra/Shared.ini", b"shared"),
    ("Extra/Snow.esp", b"snow"),
    ("Extra/Autumn.esp", b"autumn"),
    ("Extra/Parallax.ini", b"parallax"),
    ("Patches/Pine Patch.esp", b"patch"),
    ("Patches/4K/bark.dds", b"large pine"),
];
const CORE: [&str; 4] = [
    "Docs/Readme.txt",
    "Forest.esp",
    "meshes/tree.nif",
    "Shared.ini",
];
const SMALL: Pick = (0, 0, &[0]);
const LARGE: Pick = (0, 0, &[1]);
type Pick = (usize, usize, &'static [usize]);

fn picks(picks: &[Pick]) -> Vec<Choice> {
    let picks = picks.iter().map(|&(step, group, options)| Choice {
        step,
        group,
        options: options.to_vec(),
        names: Vec::new(),
    });
    picks.collect()
}
fn details(name: &str, version: &str) -> Metadata {
    Metadata {
        name: name.into(),
        version: version.into(),
        category: String::new(),
        author: String::new(),
    }
}

struct World {
    dir: TempDir,
    store: Store,
    revision: i64,
}
impl World {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let store = Store::open(&dir.path().join("local.db")).unwrap();
        Self {
            dir,
            store,
            revision: 1,
        }
    }
    fn reopen(&mut self) {
        self.store = Store::open(&self.dir.path().join("local.db")).unwrap();
    }
    fn sql(&self, sql: &str) {
        let db = Connection::open(self.dir.path().join("local.db")).unwrap();
        db.execute_batch(&format!("PRAGMA foreign_keys=ON;{sql}"))
            .unwrap();
    }
    /// A ZIP, or a 7z archive with one block if the name says so.
    fn pack(&self, name: &str, base: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = self.dir.path().join(name);
        let out = File::create(&path).unwrap();
        let named = files
            .iter()
            .map(|(name, body)| (format!("{base}{name}"), *body));
        if name.ends_with(".7z") {
            let mut writer = ArchiveWriter::new(out).unwrap();
            let entries = named.clone().map(|(name, _)| ArchiveEntry::new_file(&name));
            let bodies = named.map(|(_, body)| SourceReader::new(body));
            writer
                .push_archive_entries(entries.collect(), bodies.collect())
                .unwrap();
            writer.finish().unwrap();
        } else {
            let mut zip = ZipWriter::new(out);
            for (name, body) in named {
                zip.start_file(name, SimpleFileOptions::default()).unwrap();
                zip.write_all(body).unwrap();
            }
            zip.finish().unwrap();
        }
        path
    }
    fn open(&self, path: &Path) -> Package {
        Package::open(path, |_| true).unwrap()
    }
    fn look(&self, package: &Package, choices: &[Pick]) -> Inspection {
        let choices = picks(choices);
        self.store.inspect_package(package, None, &choices).unwrap()
    }
    fn import(&mut self, package: &Package, choices: &[Pick]) -> (String, bool) {
        let details = details("Forest", "1.2");
        let result = self
            .store
            .import_package(package, details, &picks(choices), None, |_| true)
            .unwrap();
        (result.variant_id, result.already_imported)
    }
    fn simple(&mut self, path: &Path, name: &str) -> atrium_storage::ImportResult {
        self.store
            .import_zip(path, details(name, "1"), |_| true)
            .unwrap()
    }
    fn paths(&self, id: &str) -> Vec<String> {
        let files = self.store.list_files(id).unwrap().into_iter();
        files.map(|file| file.path).collect()
    }
    fn enable(&mut self, variants: &[(&str, bool)]) {
        let rows = variants.iter().map(|&(id, enabled)| Row {
            variant_id: id.into(),
            enabled,
        });
        let action = Action::Save {
            target: self.target(),
            rows: rows.collect(),
            policy: None,
        };
        self.store.execute(action).unwrap();
        self.revision += 1;
    }
    fn target(&self) -> Target {
        Target {
            id: "default".into(),
            revision: self.revision,
        }
    }
    /// The names of everything that the library keeps.
    fn kept(&self, folder: &str) -> BTreeSet<String> {
        let entries = fs::read_dir(self.dir.path().join("local.library").join(folder));
        let entries = entries.unwrap().map(Result::unwrap);
        entries
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect()
    }
    fn blobs(&self, id: &str) -> BTreeSet<String> {
        let files = self.store.list_files(id).unwrap().into_iter();
        files.map(|file| file.digest).collect()
    }
}
fn sorted(paths: &[&[&str]]) -> Vec<String> {
    let mut paths: Vec<_> = paths.concat().into_iter().map(str::to_owned).collect();
    paths.sort_by_key(|path| path.to_lowercase());
    paths
}

#[test]
fn a_page_and_an_import_agree_about_an_installer() {
    for name in ["Forest-1234-1-2.7z", "Forest.zip"] {
        let mut world = World::new();
        let path = world.pack(name, "Forest 1.2/", &FILES);
        let package = world.open(&path);
        let seen = world.look(&package, &[]);
        assert_eq!(seen.filename, name);
        assert_eq!(seen.info.name.as_deref(), Some("Forest"));
        assert_eq!(seen.info.version.as_deref(), Some("1.2"));
        assert_eq!(seen.info.author.as_deref(), Some("Ash"));
        assert_eq!(
            seen.info.website.as_deref(),
            Some("https://example.org/forest")
        );
        assert!(seen.left_out.is_empty() && seen.installed.is_empty());
        let installer = &seen.installer;
        assert_eq!(installer.kind, "fomod");
        assert_eq!(installer.name.as_deref(), Some("Forest"));
        assert_eq!(installer.file_count, CORE.len() + 2);
        // It asks for a version of the game, but nobody knows the one of this user.
        assert!(installer.problems.is_empty());
        let options = &installer.steps[0].groups[0].options;
        assert_eq!(options[0].description, "Small textures");
        assert_eq!(options[1].description, "Large <b>textures</b>");
        assert!(options[1].selected && options[1].kind == Kind::Recommended);
        assert_eq!(options[1].image, None, "the archive has no such picture");
        for image in [&installer.image, &options[0].image] {
            let image = image.as_deref().unwrap();
            assert_eq!(image, "Forest 1.2/fomod/main.png");
            let image = package.image(image, || true).unwrap();
            assert!(image.mime == "image/png" && image.bytes == PNG);
        }
        for bad in ["Forest 1.2/fomod/notes.png", "fomod/main.png", "../x", ""] {
            let failure = package.image(bad, || true).err().unwrap();
            assert_eq!(failure.code, "NO_IMAGE");
        }

        let small = world.look(&package, &[SMALL, (0, 1, &[1])]);
        assert!(!small.installer.steps[1].visible);
        let (id, known) = world.import(&package, &[SMALL, (0, 1, &[1])]);
        assert!(!known && id.starts_with("zip-"));
        let expected = sorted(&[&CORE, &["Snow.esp", "textures/bark.dds"]]);
        assert_eq!(world.paths(&id), expected);
        assert_eq!(small.installer.file_count, expected.len());
        let snapshot = world.store.execute(Action::Load).unwrap();
        let archive = snapshot.variants.iter().find(|v| v.id == id).unwrap();
        let archive = archive.archive.as_ref().unwrap();
        assert_eq!(archive.file_count, expected.len());
        assert_eq!(archive.expanded_bytes, small.installer.bytes);
        let choices = archive.choices.as_ref().unwrap();
        assert_eq!(choices[0].names, ["2K"]);
        assert_eq!((choices[1].group, &*choices[1].options), (1, &[1][..]));
        let extension = Path::new(name).extension().unwrap().to_str().unwrap();
        let stored = format!("{}.{extension}", archive.digest);
        assert_eq!(world.kept("archives"), [stored].into());
        assert_eq!(
            world.kept("blobs"),
            world.blobs(&id),
            "only what is installed"
        );
        assert!(world.kept("staging").is_empty());

        // The saved choices lead to the same version, as does the page without a wizard.
        let seen = world.look(&package, &[]);
        assert_eq!(seen.installed[0].choices.as_ref(), Some(choices));
        let again =
            world
                .store
                .import_package(&package, details("Other", "9"), choices, None, |_| true);
        let again = again.unwrap();
        assert!(again.already_imported && again.variant_id == id);
        let again = world.simple(&path, "Other");
        assert!(again.already_imported && !again.repaired && again.variant_id == id);
    }
}

#[test]
fn an_archive_in_the_library_can_be_installed_again() {
    let mut world = World::new();
    let path = world.pack("Forest.7z", "", &FILES);
    let package = world.open(&path);
    let (small, _) = world.import(&package, &[SMALL]);
    fs::remove_file(&path).unwrap();

    let (at, name, bytes) = world.store.stored_archive(&small).unwrap();
    assert_eq!((&*name, bytes), ("Forest.7z", at.metadata().unwrap().len()));
    let stored = world.store.stored_package(&small, |_| true).unwrap();
    let seen = world.look(&stored, &[LARGE]);
    assert_eq!(seen.filename, "Forest.7z");
    assert_eq!(seen.installed[0].variant_id, small);
    assert!(seen.installer.steps[1].visible);
    let (large, known) = world.import(&stored, &[LARGE]);
    assert!(!known && large != small);
    assert!(world.import(&stored, &[LARGE]).1);
    let (extra, _) = world.import(&stored, &[LARGE, (1, 0, &[0])]);
    let mut paths = world.paths(&extra);
    paths.retain(|path| path != "Parallax.ini");
    assert_eq!(paths, world.paths(&large));
    assert_ne!(extra, large);

    let snapshot = world.store.execute(Action::Load).unwrap();
    let find = |id: &str| snapshot.variants.iter().find(|v| v.id == id).unwrap();
    assert_eq!(find(&small).version, "1.2");
    assert_eq!(find(&large).version, "1.2 (2)");
    assert_eq!(find(&small).mod_id, find(&large).mod_id);
    assert_eq!(world.kept("archives").len(), 1);

    let failure = world.store.stored_package("gone", |_| true).err().unwrap();
    assert_eq!(failure.code, "MISSING_VERSION");
    let archives = world.dir.path().join("local.library/archives");
    for name in world.kept("archives") {
        fs::remove_file(archives.join(name)).unwrap();
    }
    let failure = world.store.stored_package(&small, |_| true).err().unwrap();
    assert_eq!(failure.code, "MISSING_ARCHIVE");
    let failure = world.store.stored_archive(&small).err().unwrap();
    assert_eq!(failure.code, "MISSING_ARCHIVE");
}

#[test]
fn conditions_see_the_mods_of_a_profile_and_the_game_folder() {
    let mut world = World::new();
    let forest = world.pack("Forest.zip", "", &FILES);
    let forest = world.open(&forest);
    let pine: [(&str, &[u8]); 2] = [("Pine.esp", b"TES4"), ("readme.txt", b"pine")];
    let pine = world.pack("Pine.zip", "Pine/Data/", &pine);
    let pine = world.simple(&pine, "Pine").variant_id;
    let patch = |world: &World, profile: Option<&str>| {
        let seen = world.store.inspect_package(&forest, profile, &[]).unwrap();
        let option = &seen.installer.steps[2].groups[0].options[0];
        (option.kind, option.selected, seen.installer.file_count)
    };
    let count = CORE.len() + 2;
    assert_eq!(patch(&world, None), (Kind::NotUsable, false, count));
    world.enable(&[(&pine, false)]);
    assert_eq!(patch(&world, None), (Kind::NotUsable, false, count));
    world.enable(&[(&pine, true)]);
    // The patch comes on top, and another file replaces the large bark.
    assert_eq!(patch(&world, None), (Kind::Recommended, true, count + 1));
    assert_eq!(patch(&world, Some("default")).0, Kind::Recommended);
    assert_eq!(patch(&world, Some("other")).0, Kind::NotUsable);
    let (id, _) = world.import(&forest, &[]);
    let bark = world.store.list_files(&id).unwrap().into_iter();
    let mut bark = bark.filter(|file| file.path == "textures/bark.dds");
    assert_eq!(bark.next().unwrap().bytes, b"large pine".len() as u64);
    // Older imports kept a Data folder in front.
    world.sql("UPDATE variant_files SET path_key='data/'||path_key,display_path='Data/'||display_path WHERE path_key='pine.esp'");
    assert_eq!(patch(&world, None).0, Kind::Recommended);

    // Switched off in the load order.
    let lists = world.dir.path().join("lists");
    fs::create_dir(&lists).unwrap();
    fs::write(lists.join("plugins.txt"), "Pine.esp\n").unwrap();
    let import = LaunchAction::Import {
        group: Group::Plugins,
    };
    let target = Some(world.target());
    world.store.launcher(target, import, Some(&lists)).unwrap();
    assert_eq!(patch(&world, None), (Kind::CouldBeUsable, false, count));

    // A mod that was copied into the game folder by hand counts as well.
    world.enable(&[]);
    assert_eq!(patch(&world, None).0, Kind::NotUsable);
    let game = world.dir.path().join("Skyrim Special Edition");
    fs::create_dir_all(game.join("Data")).unwrap();
    for name in ["SkyrimSE.exe", "Data/Skyrim.esm", "Data/Pine.esp"] {
        fs::write(game.join(name), "made up").unwrap();
    }
    let choose = LaunchAction::Choose {};
    world.store.launcher(None, choose, Some(&game)).unwrap();
    assert_eq!(patch(&world, None).0, Kind::CouldBeUsable);
}

#[test]
fn packages_are_choices_of_the_same_kind() {
    let mut world = World::new();
    let files: [(&str, &[u8]); 5] = [
        ("00 Core/textures/leaf.dds", b"green"),
        ("00 Core/Oak.esp", b"plugin"),
        ("10 Autumn/textures/leaf.dds", b"red"),
        ("20 Seasons Patch/Patch.esp", b"patch"),
        ("readme.txt", b"read me"),
    ];
    let path = world.pack("Oak.7z", "Oak/", &files);
    let package = world.open(&path);
    let seen = world.look(&package, &[]);
    assert_eq!(seen.installer.kind, "packages");
    assert_eq!(seen.left_out[0].path, "Oak/readme.txt");
    let id = world.simple(&path, "Forest").variant_id;
    assert_eq!(world.paths(&id), ["Oak.esp", "textures/leaf.dds"]);
    let (red, _) = world.import(&package, &[(0, 0, &[0, 1])]);
    assert_eq!(world.paths(&red), world.paths(&id));
    let leaf = |id: &str| world.store.list_files(id).unwrap()[1].bytes;
    assert_eq!((leaf(&id), leaf(&red)), (5, 3));
}

#[test]
fn plain_archives_are_unwrapped_and_older_imports_stay_as_they_are() {
    let mut world = World::new();
    let files: [(&str, &[u8]); 4] = [
        ("Data/textures/leaf.dds", b"green"),
        ("Data/Data/leaf.txt", b"odd"),
        ("skse64_loader.exe", b"loader"),
        ("src/main.cpp", b"code"),
    ];
    let path = world.pack("Oak.zip", "Oak 1.0/", &files);
    let seen = world.look(&world.open(&path), &[]);
    assert_eq!(seen.installer.kind, "plain");
    assert!(seen.installer.steps.is_empty());
    let left = seen.left_out.iter().map(|left| left.path.as_str());
    let left: Vec<_> = left.collect();
    assert_eq!(left, ["Oak 1.0/src"]);

    let paths = ["leaf.txt", "Root/skse64_loader.exe", "textures/leaf.dds"];
    let old = world.simple(&path, "Oak");
    assert!(old.notes.is_empty());
    assert_eq!(old.variant_id.len(), "zip-".len() + 64);
    assert_eq!(world.paths(&old.variant_id), paths);
    let snapshot = world.store.execute(Action::Load).unwrap();
    let archive = snapshot.variants[0].archive.as_ref().unwrap();
    assert_eq!(archive.choices, None);
    assert!(world.simple(&path, "Oak").already_imported);

    // An older Atrium has imported it just as it is packed.
    world.sql("UPDATE variant_files SET path_key='oak 1.0/'||path_key,display_path='Oak 1.0/'||display_path");
    let new = world.simple(&path, "Oak");
    assert!(!new.already_imported && new.variant_id != old.variant_id);
    assert_eq!(world.paths(&new.variant_id), paths);
    assert!(world.paths(&old.variant_id)[0].starts_with("Oak 1.0/"));
    for _ in 0..2 {
        let again = world.simple(&path, "Oak");
        assert!(again.already_imported && again.variant_id == new.variant_id);
        let _ = world.store.remove_version(&old.variant_id);
    }

    // The same with a Data folder in front, which already ends up in the right place.
    let path = world.pack("Elm.zip", "Data/", &[("Elm.esp", b"plugin")]);
    let elm = world.simple(&path, "Elm");
    world.sql("UPDATE variant_files SET path_key='data/elm.esp',display_path='Data/Elm.esp' WHERE path_key='elm.esp'");
    let again = world.simple(&path, "Elm");
    assert!(again.already_imported && again.variant_id == elm.variant_id);
}

#[test]
fn an_installer_finds_a_folder_with_a_dot_at_the_end() {
    let xml = FOREST.replace("00 Core", "00 Core.");
    assert_ne!(xml, FOREST);
    let dotted = FILES.map(|(name, body)| match name {
        "fomod/ModuleConfig.xml" => (name.to_owned(), xml.as_bytes()),
        _ => (name.replace("00 Core", "00 Core."), body),
    });
    let dotted: Vec<_> = dotted.iter().map(|(name, body)| (&**name, *body)).collect();
    let mut world = World::new();
    let [with, without] = [("Dots.zip", &*dotted), ("Forest.zip", &FILES)].map(|(name, files)| {
        let path = world.pack(name, "", files);
        let package = world.open(&path);
        let id = world.import(&package, &[SMALL]).0;
        world.paths(&id)
    });
    assert_eq!(with, without);
}

#[test]
fn whatever_atrium_had_to_guess_is_said() {
    let mut world = World::new();
    let texture = ("Data/textures/a.dds", b"a" as &[u8]);
    for (extra, starts, paths) in [
        (
            ("fomod/script.cs", b"class Script {}" as &[u8]),
            "This mod has an installer script",
            "textures/a.dds",
        ),
        (
            ("fomod/ModuleConfig.xml", b"<config>"),
            "The installer of this mod is damaged",
            "textures/a.dds",
        ),
    ] {
        let path = world.pack("Oak.zip", "Oak/", &[texture, extra]);
        let result = world.simple(&path, starts);
        assert_eq!(result.notes.len(), 1);
        assert!(result.notes[0].starts_with(starts));
        assert_eq!(world.paths(&result.variant_id), [paths]);
    }
    let path = world.pack("Notes.zip", "Notes/", &[("a.txt", b"a note")]);
    let result = world.simple(&path, "Notes");
    assert!(result.notes[0].starts_with("Nothing in this archive"));
    assert_eq!(world.paths(&result.variant_id), ["Notes/a.txt"]);
}

#[test]
fn versions_of_one_archive_go_one_by_one() {
    for (first, stopped) in [(0, false), (1, false), (0, true), (1, true)] {
        let mut world = World::new();
        let path = world.pack("Forest.7z", "", &FILES);
        let package = world.open(&path);
        let ids = [
            world.import(&package, &[SMALL]).0,
            world.import(&package, &[LARGE]).0,
        ];
        let (gone, stays) = (&ids[first], &ids[1 - first]);
        let both = world.kept("blobs");
        let archives = world.kept("archives");
        if stopped {
            // Everything but the clean-up is done, and its list names more than it may delete.
            let stage = world
                .dir
                .path()
                .join("local.library/staging/remove-made-up");
            let names: Vec<_> = both.iter().chain(&archives).cloned().collect();
            world.sql(&format!("DELETE FROM variants WHERE id='{gone}'"));
            fs::create_dir(&stage).unwrap();
            fs::write(stage.join("objects"), names.join("\n")).unwrap();
            world.reopen();
        } else {
            world.store.remove_version(gone).unwrap();
        }
        assert_eq!(world.kept("archives"), archives);
        assert_eq!(world.kept("blobs"), world.blobs(stays));
        assert!(world.kept("blobs").len() < both.len());
        assert!(world.kept("staging").is_empty());
        assert!(world.store.stored_package(stays, |_| true).is_ok());
        world.store.remove_version(stays).unwrap();
        for folder in ["archives", "blobs", "staging"] {
            assert!(world.kept(folder).is_empty(), "{folder}");
        }
    }
}

#[test]
fn importing_an_archive_again_repairs_all_its_versions() {
    let mut world = World::new();
    let path = world.pack("Forest.7z", "", &FILES);
    let package = world.open(&path);
    let small = world.import(&package, &[SMALL]).0;
    let large = world.import(&package, &[LARGE]).0;
    let library = world.dir.path().join("local.library");
    let (blobs, archives) = (world.kept("blobs"), world.kept("archives"));
    let only = |world: &World, a: &str, b: &str| {
        let found = world.blobs(a).difference(&world.blobs(b)).next().cloned();
        library.join("blobs").join(found.unwrap())
    };
    fs::write(only(&world, &small, &large), "wrong").unwrap();
    fs::remove_file(only(&world, &large, &small)).unwrap();
    fs::remove_file(library.join("archives").join(archives.first().unwrap())).unwrap();
    let result = world.simple(&path, "Forest");
    assert!(result.already_imported && result.repaired);
    assert_eq!(world.kept("blobs"), blobs);
    assert_eq!(world.kept("archives"), archives);
    assert_eq!(fs::read(only(&world, &small, &large)).unwrap(), b"small");
    assert!(!world.simple(&path, "Forest").repaired);

    // Also if the installer suggests nothing, so that this could not be imported now.
    let mut world = World::new();
    let xml = b"<config><installSteps><installStep name=\"\"><optionalFileGroups><group name=\"\" type=\"SelectAny\"><plugins><plugin name=\"Oak\"><files><file source=\"Oak.esp\"/></files><typeDescriptor><type name=\"Optional\"/></typeDescriptor></plugin></plugins></group></optionalFileGroups></installStep></installSteps></config>";
    let files = [("fomod/ModuleConfig.xml", &xml[..]), ("Oak.esp", b"plugin")];
    let path = world.pack("Oak.zip", "", &files);
    let failure = world.store.import_zip(&path, details("Oak", "1"), |_| true);
    assert_eq!(failure.unwrap_err().code, "INSTALLER");
    let package = world.open(&path);
    let id = world.import(&package, &[SMALL]).0;
    let again = world.simple(&path, "Oak");
    assert!(again.already_imported && again.variant_id == id);
}

#[test]
fn a_refused_or_cancelled_import_leaves_nothing_behind() {
    let mut world = World::new();
    let path = world.pack("Forest.7z", "", &FILES);
    let package = world.open(&path);
    let empty = |world: &World| {
        let folders = ["archives", "blobs", "staging"];
        folders.iter().all(|folder| world.kept(folder).is_empty())
    };
    let import = |world: &mut World, choices: &[Pick], stop: usize| {
        let mut asked = 0;
        let go_on = |progress: Progress| {
            asked += usize::from(progress.cancellable);
            asked <= stop || !progress.cancellable
        };
        let details = details("Forest", "1");
        world
            .store
            .import_package(&package, details, &picks(choices), None, go_on)
            .map_err(|failure| failure.code)
    };
    let never = usize::MAX;
    let no_size = &[(0, 0, &[] as &[usize])];
    assert_eq!(import(&mut world, no_size, never).unwrap_err(), "INSTALLER");
    let unknown = &[(7, 0, &[] as &[usize])];
    assert_eq!(
        import(&mut world, unknown, never).unwrap_err(),
        "INVALID_CHOICES"
    );
    assert!(empty(&world));
    let mut stops = 0;
    while let Err(code) = import(&mut world, &[], stops) {
        assert_eq!(code, "CANCELLED");
        assert!(empty(&world), "stopped after {stops}");
        stops += 1;
    }
    // Each stage asks at its start and its end.
    assert!(stops >= 8, "{stops}");

    world.pack("Forest.7z", "", &FILES[..5]);
    assert_eq!(
        import(&mut world, &[], never).unwrap_err(),
        "ARCHIVE_CHANGED"
    );
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
    let cut = import(&mut world, &[], never).unwrap_err();
    assert_eq!(
        cut, "ARCHIVE_CHANGED",
        "nobody has to read what is left of it"
    );
    assert!(world.kept("staging").is_empty());
}

#[test]
fn only_an_archive_without_anything_for_skyrim_is_foreign() {
    let mut world = World::new();
    let foreign = |world: &World, name: &str, files: &[&str]| {
        let files: Vec<_> = files.iter().map(|name| (*name, &b"x"[..])).collect();
        let path = world.pack(name, "", &files);
        world.open(&path).is_foreign()
    };
    assert!(foreign(
        &world,
        "a.zip",
        &["pack.mcmeta", "assets/a.json", "readme.txt"]
    ));
    assert!(foreign(&world, "b.zip", &["photo.png"]));
    // Atrium finds no place for these by itself, but the user can know one.
    for odd in [
        "Presets/Ash.jslot",
        "docs/Oak.esp",
        "Optional.7z",
        "deep/er/a.dds",
    ] {
        assert!(!foreign(&world, "c.zip", &["readme.txt", odd]), "{odd}");
    }
    for good in [
        "Oak.esp",
        "textures/a.png",
        "SKSE/Plugins/a.json",
        "settings.ini",
        "d3d11.dll",
    ] {
        assert!(!foreign(&world, "d.zip", &[good, "readme.txt"]), "{good}");
    }

    // The page of another site stays with a version until that goes.
    let path = world.pack("Oak.zip", "", &[("Oak.esp", b"x")]);
    let id = world.simple(&path, "Oak").variant_id;
    let page = |world: &mut World| {
        let all = world.store.execute(Action::Load).unwrap().variants;
        all.into_iter().find(|v| v.id == id).and_then(|v| v.page)
    };
    assert_eq!(page(&mut world), None);
    world
        .store
        .set_page(&id, "https://mods.example/files/1")
        .unwrap();
    world
        .store
        .set_page("nothing", "https://mods.example/")
        .unwrap();
    assert!(world.store.set_page(&id, "javascript:alert(1)").is_err());
    world.reopen();
    assert_eq!(page(&mut world).unwrap(), "https://mods.example/files/1");
    world.store.remove_version(&id).unwrap();
    world.reopen();
    assert_eq!(page(&mut world), None);
}
