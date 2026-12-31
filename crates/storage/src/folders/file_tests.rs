use super::*;
use crate::{
    place::tests::refusing, plugins::tests::World, preview::is_linked, read_rows, Inspect,
};

fn tidy(world: &World) -> Tidy {
    let mut tidy = Tidy::default();
    finish(world, &mut tidy);
    tidy
}
/// Calls it again and again like the worker, because the other tests also count as something that
/// goes first.
pub(super) fn finish(world: &World, tidy: &mut Tidy) {
    for _ in 0..2000 {
        if world.store.tidy_folders(tidy).unwrap() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the folders are never done");
}
/// What a tool made or another manager had never had an archive.
pub(super) fn lose_archive(world: &World, id: &str) {
    let digest: String = world
        .store
        .0
        .query_row(
            "SELECT digest FROM archives WHERE variant_id=?1",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    let (path, _) = library::stored(&world.store.1, &digest).unwrap().unwrap();
    fs::remove_file(path).unwrap();
}
fn blob(world: &World, text: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    let digest = unpack::hex(Sha256::new_with_prefix(text));
    library::object(&world.store.1, &digest, false).unwrap()
}
fn is_read_only(path: &Path) -> bool {
    fs::metadata(path).unwrap().permissions().readonly()
}
/// Everything below a folder that is no folder.
fn below(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().unwrap().is_dir() {
            found.extend(
                below(&entry.path())
                    .iter()
                    .map(|file| format!("{name}/{file}")),
            );
        } else {
            found.push(name);
        }
    }
    found.sort();
    found
}

#[test]
fn who_has_a_name_keeps_it() {
    let all = |list: &[(&str, &str)]| -> Vec<(String, String)> {
        let own = |(id, name): &(&str, &str)| ((*id).into(), (*name).into());
        list.iter().map(own).collect()
    };
    let shown = |names: &BTreeMap<String, String>| {
        let all: Vec<_> = names
            .iter()
            .map(|(id, name)| format!("{id}={name}"))
            .collect();
        all.join(" ")
    };
    let first = assign(
        &all(&[("a", "Oak"), ("b", "OAK"), ("c", "Oak (2)")]),
        &BTreeMap::new(),
    );
    assert_eq!(shown(&first), "a=Oak b=OAK (2) c=Oak (2) (2)");
    // The first one is gone, which is no reason to rename the others.
    let next = assign(
        &all(&[("b", "OAK"), ("c", "Oak (2)"), ("d", "Oak")]),
        &first,
    );
    assert_eq!(shown(&next), "b=OAK (2) c=Oak (2) (2) d=Oak");
    let renamed = assign(&all(&[("b", "Ash"), ("d", "Oak x")]), &next);
    assert_eq!(shown(&renamed), "b=Ash d=Oak x");
}

#[test]
fn files_that_nothing_can_restore_are_shown_read_only() {
    let mut world = World::new();
    let ini = "SKSE/Plugins/Oak.ini";
    let oak = world.add(
        "Oak",
        &[("a.dds", b"one"), (ini, b"set"), ("both.dds", b"both")],
    );
    let ash = world.add("Ash", &[("b.dds", b"two"), ("both.dds", b"both")]);
    let root = world.store.1.clone();
    lose_archive(&world, &oak);
    // Reading everything again would take minutes with a large library.
    preview::learn(&blob(&world, "one"), "0".repeat(64).as_str());
    let mut state = tidy(&world);
    let folder = root.join("Mods/Oak 1");
    assert_eq!(below(&folder), [ini, "a.dds", "both.dds"]);
    assert!(is_linked(&folder.join("a.dds"), &blob(&world, "one")));
    // Before that, a second change could go unnoticed.
    std::thread::sleep(std::time::Duration::from_millis(2100));
    assert_eq!(preview::digest(&folder.join("a.dds")), Some("0".repeat(64)));
    preview::learn(
        &blob(&world, "one"),
        blob(&world, "one").file_name().unwrap().to_str().unwrap(),
    );
    assert!(is_read_only(&folder.join("a.dds")) && is_read_only(&blob(&world, "one")));
    // The archive of Ash has it too, and Skyrim may get it as a link.
    assert!(!is_read_only(&folder.join("both.dds")));
    let archives = root.join("Mod archives");
    assert_eq!(below(&archives), ["Ash.zip"]);
    assert!(is_read_only(&archives.join("Ash.zip")));

    // What a deployment copies can be written to, and goes away again.
    let data = world.dir.path().canonicalize().unwrap().join("Data");
    fs::create_dir(&data).unwrap();
    world.store.choose_target(&data).unwrap();
    let deploy = |world: &mut World, target| {
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert!(plan.blockers.is_empty(), "{:?}", plan.blockers.len());
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    };
    let target = Some(world.target());
    deploy(&mut world, target);
    for name in ["a.dds", "both.dds", "b.dds", ini] {
        fs::OpenOptions::new()
            .append(true)
            .open(data.join(name))
            .unwrap();
        assert!(!is_read_only(&data.join(name)), "{name}");
    }
    assert!(!is_linked(&data.join("a.dds"), &blob(&world, "one")));
    deploy(&mut world, None);
    assert_eq!(below(&data), [""; 0]);

    // Somebody deletes some of it, and adds something.
    fs::remove_file(folder.join("a.dds")).unwrap();
    fs::remove_dir_all(&archives).unwrap();
    fs::write(folder.join("mine.txt"), "mine").unwrap();
    finish(&world, &mut state);
    assert!(
        !folder.join("a.dds").exists(),
        "it only looks at everything after a start"
    );
    tidy(&world);
    assert_eq!(below(&folder), [ini, "a.dds", "both.dds", "mine.txt"]);
    assert_eq!(below(&archives), ["Ash.zip"]);
    assert_eq!(
        world.store.verify(|_| true).unwrap().damaged.len(),
        1,
        "only the lost archive"
    );

    // The folder takes the new name, with what the user has in it.
    let sql = "UPDATE variants SET name='CON/..' WHERE id=?1";
    world.store.0.execute(sql, [&oak]).unwrap();
    finish(&world, &mut state);
    assert!(!folder.exists());
    let folder = root.join("Mods/CON_.. 1");
    assert_eq!(below(&folder), [ini, "a.dds", "both.dds", "mine.txt"]);

    // The other drive gets the files once, and what the user added.
    let to = world.dir.path().join("New");
    fs::create_dir(&to).unwrap();
    refusing(&["rename"], || world.store.move_library(&to, |_| true)).unwrap();
    assert!(!root.exists());
    let root = world.store.1.clone();
    let folder = root.join("Mods/CON_.. 1");
    assert_eq!(below(&folder), ["mine.txt"]);
    assert_eq!(below(&root.join("Mod archives")), [""; 0]);
    tidy(&world);
    assert_eq!(below(&folder), [ini, "a.dds", "both.dds", "mine.txt"]);
    assert!(is_read_only(&blob(&world, "one")));

    // Deleting a version frees its space, and leaves what is not from Atrium.
    world.rows.clear();
    world.save();
    world.store.remove_version(&oak).unwrap();
    assert!(!blob(&world, "one").exists() && blob(&world, "both").exists());
    assert_eq!(
        below(&root.join("Mods")),
        ["Ash 1/b.dds", "Ash 1/both.dds", "CON_.. 1/mine.txt"]
    );
    world.store.remove_version(&ash).unwrap();
    assert_eq!(below(&root.join("Mod archives")), [""; 0]);
    assert_eq!(below(&root.join("blobs")), [""; 0]);
    assert_eq!(below(&root.join("archives")), [""; 0]);
}

#[test]
fn a_file_that_an_archive_has_again_is_not_read_only_in_the_game() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.dds", b"one")]);
    let ash = world.add("Ash", &[("b.dds", b"one")]);
    for id in [&oak, &ash] {
        lose_archive(&world, id);
    }
    let mut state = tidy(&world);
    assert!(is_read_only(&blob(&world, "one")));
    // A damaged one goes away for a good one, also if it is read-only.
    let bad = blob(&world, "one");
    fs::remove_file(&bad).unwrap();
    fs::write(&bad, "bad").unwrap();
    set_read_only(&bad).unwrap();
    world.add("Elm", &[("c.dds", b"one")]);
    assert_eq!(fs::read(&bad).unwrap(), b"one");
    set_read_only(&bad).unwrap();

    let data = world.dir.path().canonicalize().unwrap().join("Data");
    fs::create_dir(&data).unwrap();
    world.store.choose_target(&data).unwrap();
    let target = Some(world.target());
    let plan = world.store.preview_deployment(target, |_| true).unwrap();
    world.store.apply_deployment(&plan.id, |_| true).unwrap();
    let linked = |name: &str| is_linked(&data.join(name), &blob(&world, "one"));
    assert!(["a.dds", "b.dds", "c.dds"].into_iter().any(linked));
    for name in ["a.dds", "b.dds", "c.dds"] {
        assert!(!is_read_only(&data.join(name)), "{name}");
    }
    finish(&world, &mut state);
    assert!(!is_read_only(&blob(&world, "one")));
}

#[test]
fn the_only_copy_of_a_file_is_read_only_once_the_other_mod_is_gone() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.dds", b"one")]);
    let ash = world.add("Ash", &[("b.dds", b"one")]);
    lose_archive(&world, &oak);
    let mut state = tidy(&world);
    assert!(!is_read_only(&blob(&world, "one")));
    world.rows.retain(|row| row.variant_id != ash);
    world.save();
    world.store.remove_version(&ash).unwrap();
    finish(&world, &mut state);
    assert!(is_read_only(&blob(&world, "one")));
}

#[test]
fn a_mod_that_goes_repairs_what_others_have_from_it() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.dds", b"one")]);
    let ash = world.add("Ash", &[("b.dds", b"one"), ("c.dds", b"two")]);
    lose_archive(&world, &oak);
    age(&world);
    let mut state = tidy(&world);
    // This is also the file of Oak, and only the archive of Ash still has the original.
    edit(&world.store.1.join("Mods/Ash 1/b.dds"), "new", true);
    world.rows.retain(|row| row.variant_id != ash);
    world.save();
    world.store.remove_version(&ash).unwrap();
    assert_eq!(read(&blob(&world, "one")), "one");
    assert!(!blob(&world, "two").exists());
    state.checked.clear();
    state.again = true;
    finish(&world, &mut state);
    assert_eq!(state.edited(), [&file_in(&oak, "a.dds")]);
}

#[test]
fn nothing_leaves_the_folders() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("deep/a.dds", b"one"), ("deep/long.dds", b"two")]);
    lose_archive(&world, &oak);
    let root = world.store.1.clone();
    // The user has a link to another place where a folder of the mod should be.
    let other = world.dir.path().join("Other");
    fs::create_dir_all(root.join("Mods/Oak 1")).unwrap();
    fs::create_dir(&other).unwrap();
    let there = plain_path(other.canonicalize().unwrap().to_str().unwrap());
    super::super::link(&root.join("Mods/Oak 1/deep"), &there).unwrap();
    tidy(&world);
    assert_eq!(below(&other), [""; 0]);
    super::super::unlink(&root.join("Mods/Oak 1/deep")).unwrap();

    // Windows can open longer paths, but Explorer cannot.
    let length = plain_path(root.join("Mods/Oak 1/deep/a.dds").to_str().unwrap()).len();
    let sql = "UPDATE variant_files SET display_path=?1 WHERE display_path LIKE '%long.dds'";
    let long = format!("deep/{}.dds", "x".repeat(LONGEST_FILE + 2 - length));
    world.store.0.execute(sql, [&long]).unwrap();
    tidy(&world);
    assert_eq!(below(&root.join("Mods/Oak 1")), ["deep/a.dds"]);
    let long = format!("deep/{}.dds", "x".repeat(LONGEST_FILE + 1 - length));
    let sql = "UPDATE variant_files SET display_path=?1 WHERE display_path LIKE '%xx.dds'";
    world.store.0.execute(sql, [&long]).unwrap();
    tidy(&world);
    assert_eq!(below(&root.join("Mods/Oak 1")).len(), 2);

    // Lines from a list that was cut short, or that somebody changed.
    let file = blob(&world, "one");
    let digest = file.file_name().unwrap().to_str().unwrap();
    fs::hard_link(&file, other.join("a.dds")).unwrap();
    for place in [
        "../Other/a.dds",
        "Mods/../../Other/a.dds",
        "blobs",
        "Mods",
        "Mods/",
        "",
    ] {
        drop_links(&root, &format!("{digest}\t{place}")).unwrap();
    }
    assert!(file.exists() && other.join("a.dds").exists());
}

#[test]
fn everything_else_goes_first() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.dds", b"one"), ("b.dds", b"two")]);
    lose_archive(&world, &oak);
    let mut state = Tidy::default();
    let guard = library::lock(&world.store.1).unwrap();
    assert!(!world.store.tidy_folders(&mut state).unwrap());
    drop(guard);
    let mut left = 1;
    let folder = world.store.1.join("Mods/Oak 1");
    let left = std::cell::RefCell::new(&mut left);
    let go_on = || std::mem::replace(&mut **left.borrow_mut(), 0) > 0;
    let mut edited = Vec::new();
    let filled = world.store.fill(&oak, &folder, false, &go_on, &mut edited);
    assert_eq!(filled.unwrap(), Filled::Stopped);
    assert_eq!(below(&folder).len(), 1);
    finish(&world, &mut state);
    assert_eq!(below(&folder).len(), 2);
    let target = world.target();
    let request = Inspect {
        target,
        draft: None,
    };
    assert!(world.store.inspect(request, None).is_ok());
}

/// Somebody saves this text long enough ago, into the same file or as a new one in its place.
pub(super) fn edit(file: &Path, text: &str, in_place: bool) {
    if !in_place {
        fs::remove_file(file).unwrap();
    }
    fs::write(file, text).unwrap();
    let file = fs::File::options().write(true).open(file).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(20))
        .unwrap();
}
pub(super) fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}
/// As if everything was installed long ago.
pub(super) fn age(world: &World) {
    let sql = "UPDATE archives SET added=1000";
    world.store.0.execute(sql, []).unwrap();
}
pub(super) fn keep(world: &World, name: &str) -> Keep {
    let mut target = world.target();
    let sql = "SELECT revision FROM profiles WHERE id=?1";
    let revision = world.store.0.query_row(sql, [&target.id], |r| r.get(0));
    target.revision = revision.unwrap();
    Keep {
        name: name.into(),
        target,
    }
}
fn texts(world: &World, name: &str) -> Vec<String> {
    let sql = "SELECT f.display_path||' '||f.digest FROM variant_files f JOIN variants v
               ON v.id=f.variant_id WHERE v.name=?1 ORDER BY 1";
    let mut find = world.store.0.prepare(sql).unwrap();
    let all = find.query_map([name], |r| r.get::<_, String>(0)).unwrap();
    let text = |line: String| {
        let (path, digest) = line.rsplit_once(' ').unwrap();
        let file = library::object(&world.store.1, digest, false).unwrap();
        format!("{path}={}", read(&file))
    };
    all.map(|line| text(line.unwrap())).collect()
}

#[test]
fn a_changed_file_waits_for_a_decision() {
    for in_place in [true, false] {
        let mut world = World::new();
        let oak = world.add("Oak", &[("a.txt", b"one"), ("b.txt", b"two")]);
        // Both mods have this file, which is one file on the drive.
        let ash = world.add("Ash", &[("a.txt", b"one"), ("c.txt", b"three")]);
        age(&world);
        let mut state = tidy(&world);
        assert!(state.edited().is_empty());
        let root = world.store.1.clone();
        let (first, second) = (root.join("Mods/Oak 1/a.txt"), root.join("Mods/Ash 1/a.txt"));
        assert!(!is_read_only(&first) && is_linked(&first, &second));

        // A program that saved something a moment ago may not be done.
        edit(&first, "new", in_place);
        fs::File::options()
            .append(true)
            .open(&first)
            .unwrap()
            .set_modified(SystemTime::now())
            .unwrap();
        state.looked = Some(SystemTime::now() - Duration::from_secs(60));
        world.store.look_again(&mut state);
        assert!(!world.store.tidy_folders(&mut state).unwrap());
        assert!(state.edited().is_empty());
        edit(&first, "new", true);

        // Whatever repairs the library first, the change is still there.
        let request = Inspect {
            target: world.target(),
            draft: None,
        };
        world.store.inspect(request, None).unwrap();
        world.store.verify(|_| true).unwrap();
        finish(&world, &mut state);
        let of = |id: &String| Edited {
            variant_id: id.clone(),
            path: "a.txt".into(),
        };
        let both = if in_place {
            vec![of(&ash), of(&oak)]
        } else {
            vec![of(&oak)]
        };
        let mut found: Vec<_> = state.edited().into_iter().cloned().collect();
        found.sort_by_key(|file| file.variant_id != ash);
        assert_eq!(found, both);
        assert_eq!(
            (read(&blob(&world, "one")), read(&first)),
            ("one".into(), "new".into())
        );
        // The next start finds it as well.
        assert_eq!(tidy(&world).edited().len(), both.len());

        // Stopping leaves everything as it was.
        let wanted = keep(&world, "Changed files");
        let stopped = world
            .store
            .settle_edited(&both, Some(&wanted), &mut |_| false);
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
        assert_eq!(read(&first), "new");
        assert_eq!(texts(&world, "Changed files"), [""; 0]);

        let left = world
            .store
            .settle_edited(&both, Some(&wanted), &mut |_| true);
        assert_eq!(left.unwrap(), []);
        assert_eq!(texts(&world, "Changed files"), ["a.txt=new"]);
        assert_eq!((read(&first), read(&second)), ("one".into(), "one".into()));
        assert!(is_linked(&first, &blob(&world, "one")));
        let rows = read_rows(&world.store.0, "default").unwrap();
        assert!(
            rows.last().unwrap().enabled
                && rows
                    .last()
                    .unwrap()
                    .variant_id
                    .starts_with(crate::runs::MADE)
        );
        finish(&world, &mut state);
        assert!(state.edited().is_empty());
        // Nothing can restore that one, so it is read-only.
        let made = below(&root.join("Mods"));
        let made = made
            .iter()
            .find(|path| path.starts_with("Changed"))
            .unwrap();
        assert!(is_read_only(&root.join("Mods").join(made)));

        // Atrium was killed after the new mod was there, and before the original was back.
        edit(&first, "new", false);
        assert!(tidy(&world).edited().is_empty());
        assert_eq!(read(&first), "one");

        // The user wants the original.
        edit(&first, "bad", false);
        assert_eq!(tidy(&world).edited(), [&of(&oak)]);
        assert_eq!(
            world
                .store
                .settle_edited(&[of(&oak)], None, &mut |_| true)
                .unwrap(),
            []
        );
        assert_eq!(read(&first), "one");
        assert!(!blob(&world, "bad").exists());
    }
}

#[test]
fn two_changes_of_one_path_are_two_questions() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one")]);
    let ash = world.add("Ash", &[("a.txt", b"two")]);
    tidy(&world);
    let root = world.store.1.clone();
    edit(&root.join("Mods/Oak 1/a.txt"), "red", false);
    edit(&root.join("Mods/Ash 1/a.txt"), "blue", false);
    let state = tidy(&world);
    let files: Vec<_> = state.edited().into_iter().cloned().collect();
    assert_eq!(files.len(), 2);
    let wanted = keep(&world, "First");
    let left = world
        .store
        .settle_edited(&files, Some(&wanted), &mut |_| true)
        .unwrap();
    assert_eq!(left, files[1..]);
    let wanted = keep(&world, "Second");
    assert_eq!(
        world
            .store
            .settle_edited(&left, Some(&wanted), &mut |_| true)
            .unwrap(),
        []
    );
    let mut both = [texts(&world, "First"), texts(&world, "Second")].concat();
    both.sort();
    assert_eq!(both, ["a.txt=blue", "a.txt=red"]);
    for (id, text) in [(oak, "one"), (ash, "two")] {
        let folder = plain_path(&world.store.mod_folder(&id).unwrap());
        assert_eq!(read(&Path::new(&folder).join("a.txt")), text);
    }
}

#[test]
fn a_change_that_is_in_the_game_is_only_asked_about_there() {
    let mut world = World::new();
    world.add("Oak", &[("a.dds", b"one"), ("a.ini", b"set")]);
    age(&world);
    tidy(&world);
    let data = world.dir.path().canonicalize().unwrap().join("Data");
    fs::create_dir(&data).unwrap();
    world.store.choose_target(&data).unwrap();
    let target = Some(world.target());
    let plan = world
        .store
        .preview_deployment(target.clone(), |_| true)
        .unwrap();
    world.store.apply_deployment(&plan.id, |_| true).unwrap();
    let folder = world.store.1.join("Mods/Oak 1");
    assert!(is_linked(&data.join("a.dds"), &folder.join("a.dds")));

    // Before and after something else repaired the library.
    for repair in [false, true] {
        edit(&folder.join("a.dds"), "new", true);
        if repair {
            let plan = world
                .store
                .preview_deployment(target.clone(), |_| true)
                .unwrap();
            assert_eq!(plan.blockers.len(), 1);
        }
        assert!(tidy(&world).edited().is_empty());
        assert_eq!(read(&folder.join("a.dds")), "one");
        assert_eq!(read(&data.join("a.dds")), "new");
        let plan = world
            .store
            .preview_deployment(target.clone(), |_| true)
            .unwrap();
        assert_eq!(plan.blockers.len(), 1);
        let mut plan = plan;
        while let Some(action) = plan.blockers.first().map(|issue| issue.action.unwrap()) {
            let store = &mut world.store;
            store
                .resolve_deployment(&plan.id, None, action, |_| true)
                .unwrap();
            plan = store.preview_deployment(target.clone(), |_| true).unwrap();
        }
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
        assert_eq!(read(&data.join("a.dds")), "one");
    }

    // The game has a copy of this one, so nothing else would notice.
    edit(&folder.join("a.ini"), "changed", true);
    assert_eq!(tidy(&world).edited().len(), 1);
    assert_eq!(read(&data.join("a.ini")), "set");
}

/// Prints how long the folders take. `ATRIUM_FILES` is the number of files for each of 10 mods.
#[test]
#[ignore = "a measurement"]
fn how_long_the_folders_take() {
    use std::io::Write;
    let files: usize = std::env::var("ATRIUM_FILES").unwrap().parse().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("library.sqlite3")).unwrap();
    let import = |store: &mut Store, name: &str| {
        let path = dir.path().join(format!("{name}.zip"));
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for i in 0..files {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(format!("textures/{}/{i}.dds", i % 50), options)
                .unwrap();
            zip.write_all(format!("{name}{i}").repeat(100).as_bytes())
                .unwrap();
        }
        zip.finish().unwrap();
        let details = crate::Metadata {
            name: name.into(),
            version: "1".into(),
            category: String::new(),
            author: String::new(),
        };
        let start = std::time::Instant::now();
        store.import_zip(&path, details, |_| true).unwrap();
        start.elapsed()
    };
    let mut times: Vec<_> = (0..10)
        .map(|n| import(&mut store, &format!("Mod{n}")))
        .collect();
    times.sort();
    eprintln!("import into an empty library: median {:?}", times[5]);
    let mut tidy = Tidy::default();
    for what in ["first run", "nothing new"] {
        let start = std::time::Instant::now();
        assert!(store.tidy_folders(&mut tidy).unwrap());
        eprintln!("{what}: {:?} for {} files", start.elapsed(), files * 10);
    }
    let start = std::time::Instant::now();
    store.look_again(&mut tidy);
    eprintln!("coming back to Atrium: {:?}", start.elapsed());
    let mut tidy = Tidy::default();
    let start = std::time::Instant::now();
    assert!(store.tidy_folders(&mut tidy).unwrap());
    eprintln!("next start: {:?}", start.elapsed());

    // The worker has something large to do while the user installs more. Taking turns keeps the size
    // of the library the same for both.
    let path = dir.path().join("library.sqlite3");
    let on = std::sync::atomic::AtomicU8::new(0);
    let relaxed = std::sync::atomic::Ordering::Relaxed;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let other = Store::open(&path).unwrap();
            while on.load(relaxed) < 2 {
                if on.load(relaxed) == 1 {
                    other.tidy_folders(&mut Tidy::default()).unwrap();
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let mut times = [Vec::new(), Vec::new()];
        for n in 10..30 {
            on.store(n % 2, relaxed);
            if n % 2 == 1 {
                fs::remove_dir_all(store.1.join(MODS)).ok();
            }
            std::thread::sleep(Duration::from_millis(500));
            times[usize::from(n % 2)].push(import(&mut store, &format!("Mod{n}")));
        }
        on.store(2, relaxed);
        for (mut times, what) in times.into_iter().zip(["without", "with"]) {
            times.sort();
            eprintln!(
                "import {what} the worker: median {:?}, longest {:?}",
                times[5], times[9]
            );
        }
    });
}

fn rename(world: &World, id: &str, name: &str) {
    let sql = "UPDATE variants SET name=?2 WHERE id=?1";
    world.store.0.execute(sql, [id, name]).unwrap();
}
fn found(state: &Tidy) -> Vec<Edited> {
    state.edited().into_iter().cloned().collect()
}
fn file_in(id: &str, path: &str) -> Edited {
    Edited {
        variant_id: id.into(),
        path: path.into(),
    }
}

#[test]
fn mods_can_swap_their_names_while_a_change_waits() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one"), ("oak.txt", b"o")]);
    let ash = world.add("Ash", &[("a.txt", b"two"), ("ash.txt", b"a")]);
    let mut state = tidy(&world);
    let root = world.store.1.join(MODS);
    edit(&root.join("Oak 1/a.txt"), "mine", false);
    fs::write(root.join("Ash 1/notes.txt"), "notes").unwrap();
    rename(&world, &oak, "Ash");
    rename(&world, &ash, "Oak");
    finish(&world, &mut state);
    // The change still belongs to the same mod, and so does what the user put there.
    assert_eq!(found(&state), [file_in(&oak, "a.txt")]);
    let folder = |id| PathBuf::from(world.store.mod_folder(id).unwrap());
    assert_eq!(read(&folder(&oak).join("a.txt")), "mine");
    assert_eq!(below(&folder(&oak)), ["a.txt", "oak.txt"]);
    assert_eq!(below(&folder(&ash)), ["a.txt", "ash.txt", "notes.txt"]);

    // Windows takes both spellings for one folder.
    let before = folder(&ash);
    let name = before.file_name().unwrap().to_str().unwrap().to_owned();
    assert_eq!(name, "Oak 1");
    rename(&world, &ash, "OAK");
    finish(&world, &mut state);
    assert_eq!(folder(&ash).file_name().unwrap(), "OAK 1");
    assert_eq!(below(&folder(&ash)), ["a.txt", "ash.txt", "notes.txt"]);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn a_folder_that_is_in_use_keeps_its_name_for_now() {
    use std::os::unix::fs::PermissionsExt;
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one")]);
    let ash = world.add("Ash", &[("a.txt", b"two")]);
    let mut state = tidy(&world);
    let root = world.store.1.join(MODS);
    let mode = |mode| fs::set_permissions(&root, fs::Permissions::from_mode(mode)).unwrap();
    rename(&world, &oak, "Elm");
    edit(&root.join("Ash 1/a.txt"), "mine", false);
    state.checked.remove(&ash);
    mode(0o555);
    for _ in 0..20 {
        world.store.tidy_folders(&mut state).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    // Everything else goes on.
    assert_eq!(found(&state), [file_in(&ash, "a.txt")]);
    assert!(world.store.mod_folder(&oak).unwrap().ends_with("Oak 1"));
    mode(0o755);
    finish(&world, &mut state);
    assert_eq!(below(&root), ["Ash 1/a.txt", "Elm 1/a.txt"]);
}

#[test]
fn an_import_does_not_look_at_everything_again() {
    let mut world = World::new();
    world.add("Oak", &[("a.txt", b"one")]);
    let mut state = tidy(&world);
    let link = world.store.1.join("Mods/Oak 1/a.txt");
    fs::remove_file(&link).unwrap();
    world.add("Ash", &[("b.txt", b"two")]);
    finish(&world, &mut state);
    assert!(world.store.1.join("Mods/Ash 1/b.txt").exists());
    assert!(!link.exists());
}

#[test]
fn an_archive_with_another_name_has_only_that_one() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one")]);
    let mut state = tidy(&world);
    let sql = "UPDATE archives SET filename='Other.zip'";
    world.store.0.execute(sql, []).unwrap();
    finish(&world, &mut state);
    let archives = world.store.1.join(ARCHIVES);
    assert_eq!(below(&archives), ["Other.zip"]);
    world.rows.clear();
    world.save();
    world.store.remove_version(&oak).unwrap();
    assert_eq!(below(&archives), [""; 0]);
}

#[test]
fn a_change_with_an_old_date_is_found_too() {
    let mut world = World::new();
    // All tests share the list of what a repair finds, so no other one has the same mod.
    let oak = world.add("Oak", &[("a.txt", b"first"), ("b.txt", b"two")]);
    let mut state = tidy(&world);
    let root = world.store.1.clone();
    let old = |path: &str, text: &str| {
        // Explorer writes into the file that is there, and gives it the date of the other one.
        let path = root.join("Mods/Oak 1").join(path);
        fs::write(&path, text).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(UNIX_EPOCH + Duration::from_secs(9999))
            .unwrap();
    };
    old("a.txt", "longer");
    assert_eq!(found(&tidy(&world)), [file_in(&oak, "a.txt")]);

    // The same size as before. Whatever repairs the library then finds it.
    old("b.txt", "owt");
    let data = world.dir.path().canonicalize().unwrap().join("Data");
    fs::create_dir(&data).unwrap();
    world.store.choose_target(&data).unwrap();
    let target = Some(world.target());
    let plan = world.store.preview_deployment(target, |_| true).unwrap();
    world.store.apply_deployment(&plan.id, |_| true).unwrap();
    assert_eq!(read(&data.join("b.txt")), "two");
    assert_eq!(read(&root.join("Mods/Oak 1/b.txt")), "owt");
    assert_eq!(read(&blob(&world, "two")), "two");
    finish(&world, &mut state);
    let both = [file_in(&oak, "a.txt"), file_in(&oak, "b.txt")];
    assert_eq!(found(&state), both);
}

#[test]
fn a_change_that_was_taken_back_is_no_question() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one")]);
    let mut state = tidy(&world);
    let name = world.store.1.join("Mods/Oak 1/a.txt");
    edit(&name, "mine", false);
    let mut state = {
        state.checked.clear();
        state.again = true;
        finish(&world, &mut state);
        state
    };
    let files = found(&state);
    assert_eq!(files, [file_in(&oak, "a.txt")]);
    edit(&name, "one", false);
    let wanted = keep(&world, "Changed files");
    let left = world
        .store
        .settle_edited(&files, Some(&wanted), &mut |_| true);
    assert_eq!(left.unwrap(), []);
    assert_eq!(texts(&world, "Changed files"), [""; 0]);
    finish(&world, &mut state);
    assert!(state.edited().is_empty());
}

#[test]
fn a_change_outlives_its_mod_and_the_place_of_the_library() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one"), ("b.txt", b"two")]);
    world.add("Ash", &[("c.txt", b"three")]);
    age(&world);
    tidy(&world);
    let to = world.dir.path().join("New");
    fs::create_dir(&to).unwrap();
    // Nobody looked at Atrium since then.
    edit(&world.store.1.join("Mods/Ash 1/c.txt"), "mine", true);
    world.store.move_library(&to, |_| true).unwrap();
    assert_eq!(tidy(&world).edited().len(), 1);
    assert_eq!(read(&blob(&world, "three")), "three");

    edit(&world.store.1.join("Mods/Oak 1/a.txt"), "mine", true);
    world.rows.clear();
    world.save();
    world.store.remove_version(&oak).unwrap();
    let folder = world.store.1.join("Mods/Oak 1");
    assert_eq!(below(&folder), ["a.txt"]);
    assert_eq!(read(&folder.join("a.txt")), "mine");
    assert!(!blob(&world, "one").exists());
}

#[test]
fn folders_that_a_restored_catalogue_does_not_know_are_no_changes() {
    let mut world = World::new();
    world.add("Oak", &[("a.txt", b"one"), ("b.txt", b"two")]);
    tidy(&world);
    let folder = world.store.1.join("Mods/Oak 1");
    // One change was made before that, which nobody decided about.
    edit(&folder.join("b.txt"), "mine", false);
    fs::remove_file(world.store.1.join(NAMES)).unwrap();
    world.rows.clear();
    world.save();
    let sql = "DELETE FROM variants";
    world.store.0.execute(sql, []).unwrap();
    let oak = world.add("Oak", &[("a.txt", b"new"), ("b.txt", b"other")]);
    let state = tidy(&world);
    assert_eq!(read(&folder.join("a.txt")), "new");
    assert_eq!(found(&state), [file_in(&oak, "b.txt")]);
    assert_eq!(read(&blob(&world, "one")), "one");
}

#[test]
fn the_folder_of_a_mod_opens_while_something_else_needs_the_library() {
    let mut world = World::new();
    let oak = world.add("Oak", &[("a.txt", b"one")]);
    let guard = library::lock(&world.store.1).unwrap();
    let busy = world.store.mod_folder(&oak).unwrap_err();
    assert_eq!(busy.code, "LIBRARY_BUSY");
    drop(guard);
    tidy(&world);
    // Nothing more fits on the drive, or a file is in the way.
    let folder = world.store.1.join("Mods/Oak 1");
    fs::remove_dir_all(&folder).unwrap();
    fs::create_dir(&folder).unwrap();
    let _guard = library::lock(&world.store.1).unwrap();
    assert!(world.store.mod_folder(&oak).unwrap().ends_with("Oak 1"));
}

#[test]
fn what_is_only_half_done_can_be_deleted_and_moved() {
    let mut world = World::new();
    let files = [
        ("a.txt", b"one".as_slice()),
        ("b.txt", b"two"),
        ("c.txt", b"six"),
    ];
    let oak = world.add("Oak", &files);
    let names = Names {
        mods: BTreeMap::from([(oak.clone(), "Oak 1".into())]),
        archives: BTreeMap::new(),
    };
    names.write(&world.store.1).unwrap();
    let half = |world: &World| {
        let left = std::cell::Cell::new(2);
        let go_on = || left.replace(left.get().max(1) - 1) > 0;
        let folder = world.store.1.join("Mods/Oak 1");
        let mut edited = Vec::new();
        let filled = world.store.fill(&oak, &folder, false, &go_on, &mut edited);
        assert_eq!(filled.unwrap(), Filled::Stopped);
        assert!(below(&folder).len() < 3);
    };
    half(&world);
    let to = world.dir.path().join("New");
    fs::create_dir(&to).unwrap();
    world.store.move_library(&to, |_| true).unwrap();
    half(&world);
    world.rows.clear();
    world.save();
    world.store.remove_version(&oak).unwrap();
    assert_eq!(below(&world.store.1.join(MODS)), [""; 0]);
    assert_eq!(below(&world.store.1.join("blobs")), [""; 0]);
}
