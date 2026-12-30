use super::*;
use crate::{plugins::tests::World, preview::is_linked, Inspect};

fn tidy(world: &World) -> Tidy {
    let mut tidy = Tidy::default();
    assert!(world.store.tidy_folders(&mut tidy).unwrap());
    tidy
}
/// What a tool made or another manager had never had an archive.
fn lose_archive(world: &World, id: &str) {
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
    assert!(world.store.tidy_folders(&mut state).unwrap());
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
    assert!(world.store.tidy_folders(&mut state).unwrap());
    assert!(!folder.exists());
    let folder = root.join("Mods/CON_.. 1");
    assert_eq!(below(&folder), [ini, "a.dds", "both.dds", "mine.txt"]);

    // The other drive gets the files once, and what the user added.
    let to = world.dir.path().join("New");
    fs::create_dir(&to).unwrap();
    world.store.move_library(&to, |_| true).unwrap();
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
    assert_eq!(below(&root.join("Mods")), ["CON_.. 1/mine.txt"]);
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
    assert!(world.store.tidy_folders(&mut state).unwrap());
    assert!(!is_read_only(&blob(&world, "one")));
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
    assert!(!world.store.fill(&oak, &folder, &go_on).unwrap());
    assert_eq!(below(&folder).len(), 1);
    assert!(world.store.tidy_folders(&mut state).unwrap());
    assert_eq!(below(&folder).len(), 2);
    let target = world.target();
    let request = Inspect {
        target,
        draft: None,
    };
    assert!(world.store.inspect(request, None).is_ok());
}
