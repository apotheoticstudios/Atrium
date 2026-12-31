//! All files are synthetic and live in temporary folders.
use super::{
    disk::probe::{PROBE, SKIP_FLUSH},
    *,
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::BTreeMap,
    env,
    io::Write,
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
    process::Command,
    rc::Rc,
    time::UNIX_EPOCH,
};
use tempfile::TempDir;

const ID: &str = "operation";
const STONE: &str = "textures/stone.dds";
const OAK: &str = "meshes/oak.nif";
const MENU: &str = "Interface/menu.swf";
const FILES: [(&str, &str); 4] = [
    (STONE, "BASE"),
    (OAK, "TREE"),
    (MENU, "MOD MENU"),
    ("notes.txt", "notes"),
];

type Tree = BTreeMap<String, Option<String>>;

struct World {
    dir: TempDir,
    db: Connection,
}

/// A replacement, a removal, additions in new folders and a restored original. The files
/// that go away again are a mod's.
fn plan() -> Vec<Step> {
    vec![
        Step {
            link: true,
            ..step(STONE, Some("BASE"), Some("SNOW"))
        },
        mod_step(OAK, "TREE", None),
        Step {
            link: true,
            ..step("sound/fx/wind.wav", None, Some("WIND"))
        },
        step("sound/again.wav", None, Some("WIND")),
        Step {
            restore: true,
            ..mod_step(MENU, "MOD MENU", Some("MENU"))
        },
    ]
}

fn mod_step(path: &str, before: &str, after: Option<&str>) -> Step {
    Step {
        from_mod: true,
        ..step(path, Some(before), after)
    }
}

fn step(path: &str, before: Option<&str>, after: Option<&str>) -> Step {
    Step {
        path: path.into(),
        before: before.map(sha),
        after: after.map(sha),
        restore: false,
        from_mod: false,
        link: false,
    }
}

fn sha(text: &str) -> String {
    crate::unpack::hex(Sha256::new_with_prefix(text))
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> &'static str {
    result.unwrap_err().code
}

impl World {
    /// Leaves out flushing, which only matters for power loss and takes most of the time.
    fn new() -> Self {
        SKIP_FLUSH.set(true);
        Self::with(
            tempfile::tempdir().unwrap(),
            Connection::open_in_memory().unwrap(),
        )
    }

    fn with(dir: TempDir, db: Connection) -> Self {
        let table =
            "CREATE TABLE IF NOT EXISTS file_journal(id TEXT PRIMARY KEY, payload TEXT NOT NULL)";
        db.execute_batch(table).unwrap();
        let world = Self { dir, db };
        for folder in ["library/blobs", "library/backups", "Data/empty"] {
            fs::create_dir_all(world.dir.path().join(folder)).unwrap();
        }
        for (path, text) in FILES {
            world.put(path, text);
        }
        for text in ["SNOW", "WIND", "TREE", "MOD MENU"] {
            world.store("blobs", text);
        }
        world.store("backups", "MENU");
        for (path, text) in [(OAK, "TREE"), (MENU, "MOD MENU")] {
            let path = world.data().join(path);
            fs::remove_file(&path).unwrap();
            fs::hard_link(world.blob(text), path).unwrap();
        }
        world
    }

    fn library(&self) -> PathBuf {
        self.dir.path().join("library")
    }
    fn data(&self) -> PathBuf {
        self.dir.path().join("Data")
    }
    fn blob(&self, text: &str) -> PathBuf {
        self.library().join("blobs").join(sha(text))
    }
    /// The clock of Windows is too slow to tell this from an edit right after it.
    fn store(&self, folder: &str, text: &str) {
        let mut file = File::create(self.library().join(folder).join(sha(text))).unwrap();
        file.write_all(text.as_bytes()).unwrap();
        file.set_modified(UNIX_EPOCH).unwrap();
    }
    fn put(&self, path: &str, text: &str) {
        let path = self.data().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.data().join(path)).ok()
    }
    fn backup(&self, text: &str) -> Option<String> {
        fs::read_to_string(self.library().join("backups").join(sha(text))).ok()
    }
    /// Contents that the library can give back.
    fn kept(&self, text: &str) -> Option<String> {
        self.backup(text)
            .or_else(|| fs::read_to_string(self.blob(text)).ok())
    }

    fn execute(&self, steps: &[Step]) -> Result<Vec<String>> {
        let (library, data) = (self.library(), self.data());
        execute(&self.db, &library, &data, ID, steps, &mut |_| true)
    }
    fn rollback(&self) -> Result<Vec<String>> {
        let (library, data) = (self.library(), self.data());
        rollback(&self.db, &library, &data, ID, &mut |_| true)
    }
    /// Stands in for the caller's final transaction.
    fn commit(&self) {
        self.db.execute("DELETE FROM file_journal", []).unwrap();
    }
    fn journal(&self) -> Option<Journal> {
        Journal::load(&self.db, ID).unwrap()
    }

    /// Every file and folder in Data. Folders have no contents.
    fn tree(&self) -> Tree {
        fn walk(root: &Path, dir: &Path, tree: &mut Tree) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                let name = name.replace('\\', "/");
                if path.is_dir() {
                    tree.insert(name, None);
                    walk(root, &path, tree);
                } else {
                    tree.insert(name, Some(fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut tree = Tree::new();
        walk(&self.data(), &self.data(), &mut tree);
        tree
    }

    fn assert_originals_kept(&self) {
        for text in ["BASE", "MENU"] {
            assert_eq!(self.backup(text).as_deref(), Some(text));
        }
        let names = fs::read_dir(self.library().join("backups")).unwrap();
        for name in names.map(|entry| entry.unwrap().file_name()) {
            assert!(is_digest(name.to_str().unwrap()), "{name:?}");
        }
    }
}

fn applied() -> Tree {
    let mut tree = World::new().tree();
    tree.remove(OAK);
    for (path, text) in [
        (STONE, Some("SNOW")),
        (MENU, Some("MENU")),
        ("sound", None),
        ("sound/again.wav", Some("WIND")),
        ("sound/fx", None),
        ("sound/fx/wind.wav", Some("WIND")),
    ] {
        tree.insert(path.into(), text.map(str::to_owned));
    }
    tree
}

/// Calls `event` just before change number `at`. Returns the result of `action` and
/// whether it got that far.
fn during<T>(
    at: usize,
    mut event: impl FnMut() -> io::Result<()> + 'static,
    action: impl FnOnce() -> T,
) -> (T, bool) {
    let reached = Rc::new(Cell::new(false));
    let (flag, mut count) = (reached.clone(), 0);
    PROBE.set(Some(Box::new(move |_| {
        count += 1;
        if count - 1 != at {
            return Ok(());
        }
        flag.set(true);
        event()
    })));
    // Unwinding skips the rest of the operation, as if the process had stopped.
    let result = catch_unwind(AssertUnwindSafe(action));
    PROBE.set(None);
    match result {
        Ok(result) => (result, reached.get()),
        Err(panic) => resume_unwind(panic),
    }
}

struct Crash;

/// Returns None if `action` was interrupted.
fn crash<T>(at: usize, action: impl FnOnce() -> T) -> Option<T> {
    let run = || during(at, || resume_unwind(Box::new(Crash)), action).0;
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(result) => Some(result),
        Err(panic) if panic.is::<Crash>() => None,
        Err(panic) => resume_unwind(panic),
    }
}

#[test]
fn applies_and_undoes_every_kind_of_change() {
    let world = World::new();
    let original = world.tree();
    assert_eq!(world.execute(&plan()).unwrap(), ["sound", "sound/fx"]);
    assert_eq!(world.tree(), applied());
    world.assert_originals_kept();
    // The library already has these.
    assert!(world.backup("TREE").is_none() && world.backup("MOD MENU").is_none());

    // The caller's transaction failed. Staging is gone, so this uses the library.
    assert_eq!(world.journal().unwrap().phase, Phase::Applied);
    world.rollback().unwrap();
    assert_eq!(world.tree(), original);
    assert_eq!(world.journal().unwrap().phase, Phase::Undone);
    world.rollback().unwrap();
    assert_eq!(world.tree(), original);
    world.assert_originals_kept();

    world.commit();
    world.rollback().unwrap();
    world.execute(&plan()).unwrap();
    assert_eq!(world.tree(), applied());
}

#[test]
fn oak_and_snow_switch_and_purge_restores_the_original() {
    let world = World::new();
    fs::remove_dir_all(world.data().join("meshes")).unwrap();
    let original = world.tree();
    world.store("blobs", "OAK");
    world.store("blobs", "TREE");
    let run = |steps: &[Step]| {
        let dirs = world.execute(steps).unwrap();
        world.commit();
        dirs
    };
    let owned = run(&[
        step(STONE, Some("BASE"), Some("SNOW")),
        step(OAK, None, Some("TREE")),
    ]);
    assert_eq!(owned, ["meshes"]);
    assert!(run(&[mod_step(STONE, "SNOW", Some("OAK"))]).is_empty());
    assert!(run(&[mod_step(STONE, "OAK", Some("SNOW"))]).is_empty());
    run(&[
        Step {
            restore: true,
            ..mod_step(STONE, "SNOW", Some("BASE"))
        },
        mod_step(OAK, "TREE", None),
    ]);
    cleanup(&world.data(), &owned);
    assert_eq!(world.tree(), original);
    assert!(world.backup("BASE").is_some());
    for text in ["SNOW", "OAK", "TREE"] {
        assert!(world.backup(text).is_none());
    }
}

#[test]
fn an_interruption_anywhere_can_be_undone_even_if_the_undo_is_interrupted() {
    let (original, applied) = (World::new().tree(), applied());
    let mut points = (0, 0);
    for first in 0.. {
        for second in 0.. {
            let world = World::new();
            let finished = crash(first, || world.execute(&plan()).unwrap()).is_some();
            assert_eq!(finished, world.tree() == applied);
            for (path, text) in &original {
                let now = world.read(path);
                if text.is_some() && now != *text {
                    // Whatever is not there any more is safe in the library.
                    assert_eq!(world.kept(text.as_ref().unwrap()), *text);
                    assert!(now.is_none() || now == applied[path], "{path} {now:?}");
                }
            }
            if world.journal().is_none() {
                assert_eq!(world.tree(), original);
            }
            let undone = crash(second, || world.rollback().unwrap()).is_some();
            world.rollback().unwrap();
            assert_eq!(world.tree(), original, "{first} {second}");
            // Nothing stands in the way of another attempt.
            world.commit();
            world.execute(&plan()).unwrap();
            assert_eq!(world.tree(), applied);
            world.assert_originals_kept();
            points.1 += 1;
            if undone {
                break;
            }
        }
        points.0 += 1;
        let world = World::new();
        if crash(first, || world.execute(&plan()).unwrap()).is_some() {
            break;
        }
    }
    // Every reachable operation and rollback is interrupted above, including the last one.
    assert!(points.0 >= 40 && points.1 >= 400, "{points:?}");
}

/// Several threads move files, so a stop leaves any mix of steps that are done, half done or not begun.
#[test]
fn any_mix_of_steps_can_be_undone() {
    let original = World::new().tree();
    let steps = plan();
    for mix in 0..3_usize.pow(steps.len() as u32) {
        let world = World::new();
        // The fifth is the first one after all files moved.
        let mut left = 5;
        PROBE.set(Some(Box::new(move |name| {
            left -= usize::from(name == "journal");
            if left == 0 {
                resume_unwind(Box::new(Crash));
            }
            Ok(())
        })));
        assert!(catch_unwind(AssertUnwindSafe(|| world.execute(&steps))).is_err());
        PROBE.set(None);
        let stage = staging(&world.data()).unwrap();
        for (index, step) in steps.iter().enumerate() {
            let place = world.data().join(&step.path);
            let done = mix / 3_usize.pow(index as u32) % 3;
            if done < 2 && step.after.is_some() {
                fs::rename(&place, stage.join(format!("{index}.new"))).unwrap();
            }
            if done == 0 && step.before.is_some() {
                fs::rename(stage.join(format!("{index}.old")), &place).unwrap();
            }
        }
        world.rollback().unwrap();
        assert_eq!(world.tree(), original, "{mix}");
        assert_eq!(world.journal().unwrap().phase, Phase::Undone);
    }
}

#[test]
fn a_change_among_many_files_undoes_all_that_moved() {
    let world = World::new();
    let name = |i: usize| format!("textures/{}/{i}.dds", i % 7);
    let mut steps = Vec::new();
    for i in 0..300 {
        let (old, new) = (format!("old {i}"), format!("new {i}"));
        world.put(&name(i), &old);
        world.store("blobs", &new);
        steps.push(Step {
            link: true,
            ..step(&name(i), Some(&old), Some(&new))
        });
    }
    let mut expected = world.tree();
    let run = |edit: bool| {
        let mut progress = |now: Progress| {
            if edit && now.stage == MOVING && now.done == 0 {
                world.put(&name(250), "edit");
            }
            true
        };
        let (library, data) = (world.library(), world.data());
        execute(&world.db, &library, &data, ID, &steps, &mut progress)
    };
    assert_eq!(code(run(true)), "TARGET_CHANGED");
    world.rollback().unwrap();
    expected.insert(name(250), Some("edit".into()));
    assert_eq!(world.tree(), expected);
    world.commit();

    world.put(&name(250), "old 250");
    run(false).unwrap();
    for i in 0..300 {
        assert_eq!(world.read(&name(i)), Some(format!("new {i}")));
    }
    assert_eq!(staging(&world.data()), None);
}

#[test]
fn an_error_anywhere_can_be_undone() {
    let original = World::new().tree();
    for (kind, expected) in [
        (ErrorKind::PermissionDenied, "TARGET_LOCKED"),
        (ErrorKind::StorageFull, "DISK_FULL"),
        (ErrorKind::Other, "TARGET_IO"),
    ] {
        for at in 0.. {
            let world = World::new();
            let (result, reached) = during(at, move || Err(kind.into()), || world.execute(&plan()));
            if !reached {
                break;
            }
            // Only deleting staging may fail without failing the operation.
            match result {
                Ok(_) => assert_eq!(world.journal().unwrap().phase, Phase::Applied),
                Err(failure) => assert_eq!(failure.code, expected),
            }
            let (result, _) = during(at, move || Err(kind.into()), || world.rollback());
            if let Err(failure) = result {
                assert_eq!(failure.code, expected);
                world.rollback().unwrap();
            }
            for (path, text) in &original {
                assert_eq!(world.read(path), *text, "{at} {path}");
            }
        }
    }
}

/// Rolls back like a user who moves an edited file away when asked. Returns whether
/// "EDIT" turned up in Data on the way.
fn settle(world: &World, path: &str) -> bool {
    let mut seen = false;
    for _ in 0..4 {
        let done = match world.rollback() {
            Ok(_) => true,
            // The edit went to the library too, which `Store::heal` repairs.
            Err(failure) if failure.code == "DAMAGED_BACKUP" => {
                for text in ["TREE", "MOD MENU"] {
                    fs::remove_file(world.blob(text)).unwrap();
                    world.store("blobs", text);
                }
                false
            }
            Err(failure) => {
                assert_eq!(failure.code, "NEEDS_REVIEW");
                false
            }
        };
        seen |= world.read(path).as_deref() == Some("EDIT");
        if done {
            return seen;
        }
        let _ = fs::remove_file(world.data().join(path));
    }
    panic!("recovery never finished");
}

#[test]
fn an_edit_at_any_moment_is_never_lost() {
    let mut edits = 0;
    for path in [STONE, OAK, MENU, "sound/again.wav"] {
        for undoing in [false, true] {
            for at in 0.. {
                let world = World::new();
                let mut original = world.tree();
                if undoing {
                    world.execute(&plan()).unwrap();
                }
                let made = Rc::new(Cell::new(false));
                let (flag, target) = (made.clone(), world.data().join(path));
                // Fails while the folder is missing, or on Windows while the file is read.
                let edit = move || {
                    flag.set(fs::write(&target, "EDIT").is_ok());
                    Ok(())
                };
                let (_, reached) = during(at, edit, || {
                    if undoing {
                        drop(world.rollback());
                    } else {
                        drop(world.execute(&plan()));
                    }
                });
                if !reached {
                    break;
                }
                let seen = settle(&world, path);
                assert!(!made.get() || seen || world.backup("EDIT").is_some());
                edits += usize::from(made.get());

                // An edit that never got in the way is still there. The rest is as before.
                if world.read(path).as_deref() == Some("EDIT") {
                    original.insert(path.into(), Some("EDIT".into()));
                    if path.starts_with("sound") {
                        original.insert("sound".into(), None);
                    }
                }
                assert_eq!(world.tree(), original, "{path} {undoing} {at}");
            }
        }
    }
    assert!(edits > 200, "{edits}");
}

/// The staging folder, while there is one.
fn staging(data: &Path) -> Option<PathBuf> {
    let mut entries = fs::read_dir(data).unwrap().map(|entry| entry.unwrap());
    entries
        .find(|entry| entry.file_name().to_str().unwrap().starts_with(STAGE))
        .map(|entry| entry.path())
}

#[test]
fn losing_staging_at_any_moment_can_be_undone() {
    for at in 0.. {
        let world = World::new();
        let original = world.tree();
        let data = world.data();
        let lose = move || staging(&data).map_or(Ok(()), fs::remove_dir_all);
        let (_, reached) = during(at, lose, || drop(world.execute(&plan())));
        settle(&world, "none");
        assert_eq!(world.tree(), original, "{at}");
        if !reached {
            break;
        }
    }
}

#[test]
fn a_staged_file_that_changes_is_noticed() {
    let mut noticed = 0;
    for at in 0.. {
        let world = World::new();
        let original = world.tree();
        let data = world.data();
        let tamper = move || {
            if let Some(new) = staging(&data).map(|stage| stage.join("0.new")) {
                if new.exists() {
                    fs::write(new, "EDIT")?;
                }
            }
            Ok(())
        };
        let (result, reached) = during(at, tamper, || world.execute(&plan()));
        if !reached {
            break;
        }
        match result {
            Ok(_) => assert_eq!(world.tree(), applied()),
            Err(failure) => {
                assert_eq!(failure.code, "TARGET_CHANGED");
                noticed += 1;
            }
        }
        settle(&world, STONE);
        assert_eq!(world.tree(), original);
    }
    assert!(noticed > 0);
}

#[test]
fn a_stale_plan_changes_nothing() {
    let changes: [(&str, Option<&str>); 4] = [
        (STONE, Some("EDIT")),
        (STONE, None),
        (OAK, Some("EDIT")),
        ("sound/fx/wind.wav", Some("EDIT")),
    ];
    for (path, text) in changes {
        let world = World::new();
        match text {
            Some(text) => world.put(path, text),
            None => fs::remove_file(world.data().join(path)).unwrap(),
        }
        let tree = world.tree();
        assert_eq!(code(world.execute(&plan())), "STALE_PLAN");
        assert!(world.journal().is_none());
        world.rollback().unwrap();
        assert_eq!(world.tree(), tree);
    }
}

#[test]
fn recovery_leaves_edits_and_restores_the_rest() {
    let world = World::new();
    let original = world.tree();
    world.execute(&plan()).unwrap();
    world.put(STONE, "EDIT");
    world.put("sound/again.wav", "MINE");
    world.put("sound/extra.txt", "extra");
    fs::remove_file(world.data().join(MENU)).unwrap();
    assert!(unresolved(&world.db, ID).is_empty());
    for expected in [
        &[STONE, "sound/again.wav", MENU][..],
        &[STONE, "sound/again.wav"],
    ] {
        // The missing menu is reported once, then restored because nothing is lost.
        assert_eq!(code(world.rollback()), "NEEDS_REVIEW");
        assert_eq!(unresolved(&world.db, ID), expected);
        assert_eq!(world.read(STONE).as_deref(), Some("EDIT"));
        assert_eq!(world.read("sound/again.wav").as_deref(), Some("MINE"));
        assert_eq!(world.read(OAK).as_deref(), Some("TREE"));
        assert_eq!(world.read("sound/fx/wind.wav"), None);
        assert!(world.tree().keys().all(|path| !path.starts_with(STAGE)));
    }
    assert_eq!(world.read(MENU).as_deref(), Some("MOD MENU"));
    fs::remove_file(world.data().join(STONE)).unwrap();
    fs::remove_file(world.data().join("sound/again.wav")).unwrap();
    world.rollback().unwrap();

    // A folder that someone else used stays.
    let mut expected = original;
    expected.insert("sound".into(), None);
    expected.insert("sound/extra.txt".into(), Some("extra".into()));
    assert_eq!(world.tree(), expected);
}

/// Interrupts the plan right after its first replacement.
fn stop_after_stone() -> World {
    for at in 0.. {
        let world = World::new();
        crash(at, || world.execute(&plan()).unwrap());
        if world.read(STONE).as_deref() == Some("SNOW") {
            return world;
        }
    }
    unreachable!()
}

#[test]
fn files_that_were_never_reached_are_left_alone() {
    let world = stop_after_stone();
    world.put(MENU, "EDIT");
    world.put(OAK, "EDIT");
    world.put("sound/fx/wind.wav", "WIND");
    world.rollback().unwrap();
    assert_eq!(world.read(STONE).as_deref(), Some("BASE"));
    assert_eq!(world.read(MENU).as_deref(), Some("EDIT"));
    assert_eq!(world.read(OAK).as_deref(), Some("EDIT"));
    assert_eq!(world.read("sound/fx/wind.wav").as_deref(), Some("WIND"));
}

#[test]
fn a_journal_that_fell_behind_does_not_discard_moved_files() {
    let original = World::new().tree();
    for second in 0.. {
        let world = stop_after_stone();
        // As if power loss had undone the commit just before the first move.
        let changed = world.db.execute(
            r#"UPDATE file_journal SET payload=replace(payload,'"moving"','"staging"')"#,
            [],
        );
        assert_eq!(changed, Ok(1));
        assert_eq!(world.journal().unwrap().phase, Phase::Staging);
        let undone = crash(second, || world.rollback().unwrap()).is_some();
        world.rollback().unwrap();
        assert_eq!(world.tree(), original);
        if undone {
            break;
        }
    }
}

#[test]
fn a_folder_someone_else_created_is_not_removed() {
    for at in 0.. {
        let world = World::new();
        let folder = world.data().join("sound");
        let create = move || {
            let _ = fs::create_dir(&folder);
            Ok(())
        };
        let (result, reached) = during(at, create, || world.execute(&plan()));
        assert!(reached);
        if result.is_ok() {
            // From here on the folder is Atrium's.
            assert!(at > 0);
            break;
        }
        assert_eq!(code(result), "TARGET_CHANGED");
        world.rollback().unwrap();
        assert!(world.data().join("sound").is_dir(), "{at}");
    }
}

#[test]
fn damaged_library_files_are_never_deployed() {
    let world = World::new();
    let tree = world.tree();
    fs::remove_file(world.library().join("blobs").join(sha("WIND"))).unwrap();
    assert_eq!(code(world.execute(&plan())), "DAMAGED_OBJECT");
    assert!(world.journal().is_none());

    fs::write(world.library().join("blobs").join(sha("WIND")), "BAD!").unwrap();
    assert_eq!(code(world.execute(&plan())), "DAMAGED_OBJECT");
    world.rollback().unwrap();
    assert_eq!(world.tree(), tree);
    world.commit();

    world.store("blobs", "WIND");
    fs::write(world.library().join("backups").join(sha("MENU")), "BAD!").unwrap();
    assert_eq!(code(world.execute(&plan())), "DAMAGED_BACKUP");
    world.rollback().unwrap();
    assert_eq!(world.tree(), tree);
}

#[test]
fn damaged_backups_are_replaced_or_reported() {
    let world = World::new();
    let backups = world.library().join("backups");
    fs::write(backups.join(sha("BASE")), "BAD!").unwrap();
    fs::write(backups.join(format!("{}.partial", sha("BASE"))), "BA").unwrap();
    world.execute(&plan()).unwrap();
    world.assert_originals_kept();

    // The library has the mods' files, but nothing else has BASE.
    fs::write(backups.join(sha("BASE")), "BAD!").unwrap();
    for _ in 0..2 {
        assert_eq!(code(world.rollback()), "DAMAGED_BACKUP");
        assert_eq!(world.read(STONE).as_deref(), Some("SNOW"));
        assert_eq!(world.read(MENU).as_deref(), Some("MOD MENU"));
        assert_eq!(world.read(OAK).as_deref(), Some("TREE"));
    }
    world.store("backups", "BASE");
    world.rollback().unwrap();
    assert_eq!(world.tree(), World::new().tree());
}

#[test]
fn a_mod_file_gets_a_backup_if_the_library_cannot_give_it_back() {
    let world = World::new();
    // Deleting it first keeps the damage away from the linked file in Data.
    for text in ["TREE", "MOD MENU"] {
        fs::remove_file(world.blob(text)).unwrap();
    }
    fs::write(world.blob("TREE"), "BAD!").unwrap();
    world.execute(&plan()).unwrap();
    for text in ["TREE", "MOD MENU"] {
        assert_eq!(world.backup(text).as_deref(), Some(text));
    }
    world.rollback().unwrap();
    assert_eq!(world.tree(), World::new().tree());

    // The same contents can be an original at one path and a mod's at another.
    let world = World::new();
    world.put("a.txt", "TREE");
    world
        .execute(&[
            mod_step(OAK, "TREE", None),
            step("a.txt", Some("TREE"), None),
        ])
        .unwrap();
    assert_eq!(world.backup("TREE").as_deref(), Some("TREE"));
}

#[test]
fn invalid_plans_are_refused() {
    let world = World::new();
    let tree = world.tree();
    let bad = |change: fn(&mut Step)| {
        let mut step = step("new.txt", None, Some("SNOW"));
        change(&mut step);
        vec![step]
    };
    for steps in [
        bad(|step| step.path = "../new.txt".into()),
        bad(|step| step.path = "/new.txt".into()),
        bad(|step| step.path = "C:/new.txt".into()),
        bad(|step| step.path = "a\\new.txt".into()),
        bad(|step| step.path = "a//new.txt".into()),
        bad(|step| step.path = "a/new.txt/".into()),
        bad(|step| step.path = "NUL".into()),
        bad(|step| step.path = String::new()),
        bad(|step| step.after = None),
        bad(|step| step.before = step.after.clone()),
        bad(|step| step.after = Some("../notes.txt".into())),
        bad(|step| step.after = Some(sha("SNOW").to_uppercase())),
        vec![
            step("a.txt", None, Some("SNOW")),
            step("A.TXT", None, Some("WIND")),
        ],
        vec![
            step("a", None, Some("SNOW")),
            step("A/b.txt", None, Some("WIND")),
        ],
    ] {
        assert_eq!(code(world.execute(&steps)), "INVALID_PLAN", "{steps:?}");
    }
    assert!(world.execute(&[]).unwrap().is_empty());
    assert!(world.journal().is_none());
    assert_eq!(world.tree(), tree);
}

#[test]
fn occupied_paths_are_refused() {
    let world = World::new();
    let add = |path| world.execute(&[step(path, None, Some("SNOW"))]);
    assert_eq!(code(add("empty")), "TARGET_NOT_FILE");
    let failure = add("notes.txt/new.txt").unwrap_err();
    assert_eq!(failure.code, "TARGET_NOT_DIRECTORY");
    assert!(failure.message.starts_with("notes.txt/new.txt: "));
    assert_eq!(code(add("notes.txt")), "STALE_PLAN");
    assert!(world.journal().is_none());
}

#[test]
fn new_folders_may_be_spelled_differently_where_case_is_ignored() {
    let world = World::new();
    let original = world.tree();
    if !world.data().join("NOTES.TXT").exists() {
        return;
    }
    let steps = [
        step("Scripts/a.pex", None, Some("SNOW")),
        step("scripts/Source/b.psc", None, Some("WIND")),
        step("SCRIPTS/source/c.psc", None, Some("WIND")),
    ];
    let dirs = world.execute(&steps).unwrap();
    assert_eq!(dirs, ["Scripts", "scripts/Source"]);
    assert_eq!(world.read("Scripts/Source/c.psc").as_deref(), Some("WIND"));
    world.rollback().unwrap();
    assert_eq!(world.tree(), original);
}

#[test]
fn the_caller_must_be_ready() {
    let world = World::new();
    world.db.execute_batch("BEGIN").unwrap();
    assert_eq!(code(world.execute(&plan())), "DATABASE_BUSY");
    assert_eq!(code(world.rollback()), "DATABASE_BUSY");
    world.db.execute_batch("ROLLBACK").unwrap();

    world.execute(&plan()).unwrap();
    assert_eq!(code(world.execute(&plan())), "RECOVERY_REQUIRED");
    assert_eq!(code(world.execute(&[])), "RECOVERY_REQUIRED");
    assert_eq!(world.tree(), applied());
    // Another operation's journal is not this one's.
    rollback(
        &world.db,
        &world.library(),
        &world.data(),
        "other",
        &mut |_| true,
    )
    .unwrap();
    assert_eq!(world.tree(), applied());
}

#[test]
fn a_damaged_journal_is_never_followed() {
    let world = World::new();
    world.execute(&plan()).unwrap();
    let good: String = world
        .db
        .query_row("SELECT payload FROM file_journal", [], |r| r.get(0))
        .unwrap();
    for (from, to) in [
        ("{", ""),
        ("\"version\":1", "\"version\":2"),
        (STAGE, "../"),
        ("\"sound\"", "\"../library\""),
        (STONE, "../library/writer.lock"),
    ] {
        let bad = good.replacen(from, to, 1);
        world
            .db
            .execute("UPDATE file_journal SET payload=?1", [&bad])
            .unwrap();
        assert_ne!(bad, good);
        assert_eq!(code(world.rollback()), "DAMAGED_JOURNAL", "{from}");
        assert_eq!(world.tree(), applied());
    }
}

#[test]
fn unusable_folders_are_refused() {
    let world = World::new();
    let (library, data) = (world.library(), world.data());
    let run =
        |library: &Path, data: &Path| execute(&world.db, library, data, ID, &plan(), &mut |_| true);
    assert_eq!(code(run(&library, &data.join("none"))), "INVALID_TARGET");
    assert_eq!(
        code(run(&library, &data.join("notes.txt"))),
        "INVALID_TARGET"
    );
    assert_eq!(code(run(&library.join("none"), &data)), "INVALID_LIBRARY");
    assert_eq!(code(run(&data.join("empty"), &data)), "INVALID_LIBRARY");
    assert_eq!(
        code(run(&library, &library.join("blobs"))),
        "INVALID_LIBRARY"
    );
    assert_eq!(code(run(world.dir.path(), &data)), "INVALID_LIBRARY");
    assert!(world.journal().is_none());
    assert_eq!(world.tree(), World::new().tree());
}

#[test]
fn short_waits_for_a_busy_file_are_hidden() {
    let world = World::new();
    let mut left = 2;
    PROBE.set(Some(Box::new(move |name| {
        if name == "move" && left > 0 {
            left -= 1;
            return Err(ErrorKind::ResourceBusy.into());
        }
        Ok(())
    })));
    let result = world.execute(&plan());
    PROBE.set(None);
    result.unwrap();
    assert_eq!(world.tree(), applied());
}

#[test]
fn staging_that_was_locked_is_deleted_by_the_next_operation() {
    let world = World::new();
    let mut writes = 0;
    PROBE.set(Some(Box::new(move |name| {
        writes += usize::from(name == "journal");
        // Three phases, each written twice, and then only staging is left to delete.
        if name == "remove" && writes == 6 {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(())
    })));
    let result = world.execute(&plan());
    PROBE.set(None);
    result.unwrap();
    assert!(staging(&world.data()).unwrap().join("0.old").exists());
    world.commit();

    world.put(".atrium-other/0.old", "UNFINISHED");
    world
        .execute(&[mod_step(STONE, "SNOW", Some("TREE"))])
        .unwrap();
    let mut left = world.tree();
    left.retain(|path, _| path.starts_with(STAGE));
    assert_eq!(left.len(), 2, "{left:?}");
    assert_eq!(left[".atrium-other/0.old"].as_deref(), Some("UNFINISHED"));
}

#[test]
fn a_full_drive_keeps_no_staging() {
    let world = World::new();
    let original = world.tree();
    let data = world.data();
    PROBE.set(Some(Box::new(move |name| {
        let full = staging(&data).is_some_and(|stage| stage.join("0.new").exists());
        if full && matches!(name, "create" | "mark") {
            return Err(ErrorKind::StorageFull.into());
        }
        Ok(())
    })));
    let result = world.execute(&plan());
    let undone = world.rollback();
    PROBE.set(None);
    assert_eq!(code(result), "DISK_FULL");
    undone.unwrap();
    assert_eq!(world.tree(), original);
}

#[test]
fn cleanup_removes_only_empty_folders() {
    let world = World::new();
    fs::create_dir_all(world.data().join("a/b/c")).unwrap();
    fs::create_dir_all(world.data().join("d/e")).unwrap();
    world.put("d/keep.txt", "keep");
    fs::create_dir(world.dir.path().join("outside")).unwrap();
    let dirs = [
        "a",
        "a/b",
        "a/b/c",
        "d",
        "d/e",
        "none",
        "notes.txt",
        "",
        ".",
        "../outside",
    ];
    let mut gone = cleanup(&world.data(), &dirs.map(str::to_owned));
    gone.sort();
    // Where there is a file, no folder of Atrium is left either.
    assert_eq!(gone, ["a", "a/b", "a/b/c", "d/e", "none", "notes.txt"]);
    let mut expected = World::new().tree();
    expected.insert("d".into(), None);
    expected.insert("d/keep.txt".into(), Some("keep".into()));
    assert_eq!(world.tree(), expected);
    assert!(world.dir.path().join("outside").exists());
    let gone = cleanup(&world.data().join("none"), &["a".to_owned()]);
    assert!(
        gone.is_empty(),
        "nobody knows without the folder of the game"
    );
    // Something uses it.
    fs::create_dir(world.data().join("a")).unwrap();
    PROBE.set(Some(Box::new(|name| match name {
        "remove folder" => Err(io::ErrorKind::PermissionDenied.into()),
        _ => Ok(()),
    })));
    let gone = cleanup(&world.data(), &["a".to_owned()]);
    PROBE.set(None);
    assert!(gone.is_empty());
    assert_eq!(cleanup(&world.data(), &["a".to_owned()]), ["a"]);
}

#[test]
fn a_folder_that_cannot_go_does_not_stop_the_undoing() {
    let original = World::new().tree();
    let world = World::new();
    world.execute(&plan()).unwrap();
    PROBE.set(Some(Box::new(|name| match name {
        "remove folder" => Err(io::ErrorKind::PermissionDenied.into()),
        _ => Ok(()),
    })));
    let left = world.rollback();
    PROBE.set(None);
    let left = left.unwrap();
    assert!(!left.is_empty());
    // It knows them after an interruption too, and the caller can try again later.
    assert_eq!(world.rollback().unwrap(), left);
    assert_eq!(cleanup(&world.data(), &left).len(), left.len());
    let staging = |path: &String| path.starts_with(STAGE);
    let mut now = world.tree();
    now.retain(|path, _| !staging(path));
    assert_eq!(now, original);
}

#[test]
fn every_stage_says_how_far_it_is_until_its_end() {
    let world = World::new();
    let mut told = Vec::<Progress>::new();
    execute(
        &world.db,
        &world.library(),
        &world.data(),
        ID,
        &plan(),
        &mut |now| {
            told.push(now);
            true
        },
    )
    .unwrap();
    let of = |stage: &str| -> Vec<_> {
        let told = told.iter().filter(|now| now.stage == stage);
        told.map(|now| (now.done, now.total)).collect()
    };
    let steps = plan().len() as u64;
    assert_eq!(of("Checking the folder").last(), Some(&(steps, steps)));
    // Clearing up takes minutes after very many files. The first half deletes what was replaced,
    // and the second looks at the files of the library again that lost a link.
    let clearing = of("Cleaning up");
    let halves = |(done, total): &(u64, u64)| done * 2 == *total && *done > 0;
    assert!(clearing.iter().any(halves), "{clearing:?}");
    let (done, total) = clearing.last().unwrap();
    assert!(done == total && *total > 0, "{clearing:?}");
}

#[test]
fn only_one_file_is_linked_to_each_of_the_library() {
    let world = World::new();
    let is_link = |path, text| preview::is_linked(&world.data().join(path), &world.blob(text));
    assert!(is_link(OAK, "TREE") && !is_link(STONE, "SNOW"));
    world.execute(&plan()).unwrap();
    assert!(is_link(STONE, "SNOW") && is_link("sound/fx/wind.wav", "WIND"));
    assert!(!is_link("sound/again.wav", "WIND") && !is_link("none", "WIND"));
    // The library keeps its file when the one in Data goes.
    assert_eq!(world.kept("TREE").as_deref(), Some("TREE"));

    // As on a drive without links.
    let new = world.data().join("copy.dds");
    let mut left = 1;
    PROBE.set(Some(Box::new(move |_| match left {
        0 => Ok(()),
        _ => {
            left -= 1;
            Err(ErrorKind::Unsupported.into())
        }
    })));
    let copied = link(&world.blob("SNOW"), &new, &sha("SNOW"));
    PROBE.set(None);
    assert!(copied.unwrap() && !is_link("copy.dds", "SNOW"));
    assert_eq!(world.read("copy.dds").as_deref(), Some("SNOW"));
}

#[test]
fn large_files_are_copied_whole() {
    let world = World::new();
    let large: String = "0123456789abcdef".repeat(20_000);
    world.store("blobs", &large);
    world.put("large.bsa", &large);
    world.store("blobs", "");
    let steps = [
        step("large.bsa", Some(&large), Some("")),
        step("copy.bsa", None, Some(&large)),
    ];
    let original = world.tree();
    world.execute(&steps).unwrap();
    assert_eq!(world.read("copy.bsa"), Some(large));
    assert_eq!(world.read("large.bsa").as_deref(), Some(""));
    world.rollback().unwrap();
    assert_eq!(world.tree(), original);
}

/// Runs in a separate process, which stops without unwinding or closing anything.
#[test]
fn interrupted_child() {
    let Ok(job) = env::var("ATRIUM_JOURNAL_CHILD") else {
        return;
    };
    let (at, dir) = job.split_once(' ').unwrap();
    let (at, dir) = (at.parse().unwrap(), Path::new(dir));
    let db = Connection::open(dir.join("atrium.db")).unwrap();
    let (library, data) = (dir.join("library"), dir.join("Data"));
    let undoing = Journal::load(&db, ID).unwrap().is_some();
    let stop = || std::process::exit(86);
    during(at, stop, || {
        if undoing {
            rollback(&db, &library, &data, ID, &mut |_| true).unwrap();
        } else {
            execute(&db, &library, &data, ID, &plan(), &mut |_| true).unwrap();
        }
    });
}

#[test]
fn a_process_that_stops_anywhere_is_recovered_by_the_next_one() {
    let run = |world: &World, at: usize| {
        let status = Command::new(env::current_exe().unwrap())
            .args(["--exact", "journal::tests::interrupted_child"])
            .env(
                "ATRIUM_JOURNAL_CHILD",
                format!("{at} {}", world.dir.path().display()),
            )
            .output()
            .unwrap()
            .status;
        assert!(matches!(status.code(), Some(0 | 86)), "{status}");
        status.success()
    };
    let catalogue = |mut db: Connection| {
        crate::update(&mut db, false).unwrap();
        db
    };
    for damaged in [false, true] {
        for at in 0.. {
            let dir = tempfile::tempdir().unwrap();
            let db = catalogue(Connection::open(dir.path().join("atrium.db")).unwrap());
            let mut world = World::with(dir, db);
            let original = world.tree();
            let finished = run(&world, at);
            if world.journal().is_some() {
                run(&world, at / 2);
            }
            if damaged {
                // Only the record next to the catalogue is left.
                world.db = catalogue(Connection::open_in_memory().unwrap());
                let record = world.dir.path().join("atrium.deployed");
                if record.exists() {
                    crate::backups::adopt(&mut world.db, &record).unwrap();
                }
            }
            world.rollback().unwrap();
            assert_eq!(world.tree(), original, "{at} {damaged}");
            world.commit();
            world.execute(&plan()).unwrap();
            world.assert_originals_kept();
            if finished {
                break;
            }
        }
    }
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn links_are_never_followed_or_replaced() {
        for (path, folder) in [("textures", true), (STONE, false), ("sound", true)] {
            let world = World::new();
            let outside = world.dir.path().join("outside");
            fs::create_dir(&outside).unwrap();
            fs::write(outside.join("stone.dds"), "BASE").unwrap();
            let link = world.data().join(path);
            let destination = if folder {
                let _ = fs::remove_dir_all(&link);
                outside.clone()
            } else {
                fs::remove_file(&link).unwrap();
                outside.join("stone.dds")
            };
            symlink(&destination, &link).unwrap();
            assert_eq!(code(world.execute(&plan())), "TARGET_LINK", "{path}");
            assert!(world.journal().is_none());
            assert_eq!(fs::read_link(&link).unwrap(), destination);
            assert_eq!(fs::read_dir(&outside).unwrap().count(), 1);
        }
    }

    #[test]
    fn linked_roots_are_refused() {
        let world = World::new();
        let link = world.dir.path().join("link");
        symlink(world.data(), &link).unwrap();
        for link in [link.clone(), link.join("")] {
            let result = execute(&world.db, &world.library(), &link, ID, &plan(), &mut |_| {
                true
            });
            assert_eq!(code(result), "INVALID_TARGET");
            cleanup(&link, &["empty".to_owned()]);
        }
        let backups = world.library().join("backups");
        fs::rename(&backups, world.dir.path().join("moved")).unwrap();
        symlink(world.dir.path().join("moved"), backups).unwrap();
        assert_eq!(code(world.execute(&plan())), "INVALID_LIBRARY");
        assert_eq!(world.tree(), World::new().tree());
    }

    #[test]
    fn recovery_and_cleanup_do_not_follow_new_links() {
        let world = World::new();
        world.execute(&plan()).unwrap();
        let moved = world.dir.path().join("moved");
        for name in ["textures", "sound"] {
            fs::create_dir_all(&moved).unwrap();
            fs::rename(world.data().join(name), moved.join(name)).unwrap();
            symlink(moved.join(name), world.data().join(name)).unwrap();
        }
        assert_eq!(code(world.rollback()), "NEEDS_REVIEW");
        cleanup(&world.data(), &["sound/fx".to_owned(), "sound".to_owned()]);
        assert!(moved.join("sound/fx/wind.wav").exists());
        assert_eq!(fs::read(moved.join("textures/stone.dds")).unwrap(), b"SNOW");

        for name in ["textures", "sound"] {
            fs::remove_file(world.data().join(name)).unwrap();
            fs::rename(moved.join(name), world.data().join(name)).unwrap();
        }
        world.rollback().unwrap();
        assert_eq!(world.tree(), World::new().tree());
    }
}

/// These need NTFS and run in CI only.
#[cfg(windows)]
mod windows {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    #[test]
    fn a_locked_file_fails_and_can_be_undone() {
        let world = World::new();
        let original = world.tree();
        let lock = |path: &str, share| {
            let mut options = fs::File::options();
            let options = options.read(true).share_mode(share);
            options.open(world.data().join(path)).unwrap()
        };
        // The game lets others read an archive that it has open, which is FILE_SHARE_READ.
        for share in [0, 1] {
            let held = lock(MENU, share);
            let failure = world.execute(&plan()).unwrap_err();
            assert_eq!(failure.code, "TARGET_LOCKED");
            assert!(failure.message.starts_with(MENU));
            // Nothing was copied yet.
            assert!(world.journal().is_none());
            drop(held);
            assert_eq!(world.tree(), original);
        }

        world.execute(&plan()).unwrap();
        let held = lock(STONE, 0);
        assert_eq!(code(world.rollback()), "TARGET_LOCKED");
        drop(held);
        world.rollback().unwrap();
        assert_eq!(world.tree(), original);
    }

    #[test]
    fn a_file_that_something_holds_for_a_moment_is_replaced() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("Skyrim.ini");
        let put = |text: &str| {
            let file = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            fs::write(file.path(), text).unwrap();
            crate::put(file, &path)
        };
        put("old").unwrap();
        let mut options = fs::File::options();
        let held = options.read(true).share_mode(1).open(&path).unwrap();
        let scanner = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(held);
        });
        put("new").unwrap();
        scanner.join().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
    }

    #[test]
    fn read_only_files_can_be_replaced_and_restored() {
        let world = World::new();
        let original = world.tree();
        let path = world.data().join(STONE);
        let mut permissions = path.metadata().unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        world.execute(&plan()).unwrap();
        assert_eq!(world.tree(), applied());
        world.rollback().unwrap();
        assert_eq!(world.tree(), original);
    }

    #[test]
    fn junctions_are_never_followed() {
        let world = World::new();
        let outside = world.dir.path().join("outside");
        fs::rename(world.data().join("textures"), &outside).unwrap();
        let made = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(world.data().join("textures"))
            .arg(&outside)
            .output()
            .unwrap();
        assert!(made.status.success());
        assert_eq!(code(world.execute(&plan())), "TARGET_LINK");
        assert_eq!(fs::read(outside.join("stone.dds")).unwrap(), b"BASE");
    }

    #[test]
    fn long_paths_work() {
        let world = World::new();
        let original = world.tree();
        let folder = ["long folder name for a deep mod"; 12].join("/");
        let path = format!("{folder}/file.nif");
        let dirs = world.execute(&[step(&path, None, Some("SNOW"))]).unwrap();
        assert_eq!(dirs.len(), 12);
        world.rollback().unwrap();
        assert_eq!(world.tree(), original);
    }
}
