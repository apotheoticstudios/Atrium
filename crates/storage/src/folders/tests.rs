use super::*;
use crate::{place::tests::refusing, plugins::tests::World, Action, Target};

fn target(store: &mut Store, name: &str) -> Target {
    let view = store.execute(Action::Load).unwrap();
    let profile = view.profiles.into_iter().find(|p| p.name == name).unwrap();
    Target {
        id: profile.id,
        revision: profile.revision,
    }
}
fn create(world: &mut World, name: &str) -> String {
    let (name, source) = (name.to_owned(), None);
    let action = Action::Create { name, source };
    world.store.execute(action).unwrap().selected_id.unwrap()
}
fn rename(world: &mut World, from: &str, to: &str) {
    let target = target(&mut world.store, from);
    let name = to.to_owned();
    let action = Action::Rename { target, name };
    world.store.execute(action).unwrap();
}
/// The links by name, with the ID that each leads to.
fn links(world: &World) -> Vec<(String, String)> {
    let entries = fs::read_dir(world.store.1.join(PROFILES));
    let paths = entries
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path());
    let found = paths.filter_map(|path| {
        let name = path.file_name()?.to_str()?.to_owned();
        leads_to(&path).map(|id| (name, id))
    });
    let mut found: Vec<_> = found.collect();
    found.sort();
    found
}
fn save(world: &World, id: &str) -> PathBuf {
    let file = world
        .store
        .1
        .join(PROFILES)
        .join(id)
        .join("saves/Save1.ess");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "save").unwrap();
    file
}

#[test]
fn names_from_the_internet_stay_one_safe_name() {
    for (name, expected) in [
        ("Winter", "Winter"),
        ("  Vanilla+ (2024)  ", "Vanilla+ (2024)"),
        ("../../Windows", ".._.._Windows"),
        ("..", "Unnamed"),
        ("", "Unnamed"),
        (r"C:\Windows", "C__Windows"),
        ("a/b", "a_b"),
        ("a：b／c", "a_b_c"),
        ("What? <Now>|\"*\"", "What_ _Now_____"),
        ("CON", "_CON"),
        ("nul.txt", "_nul.txt"),
        ("COM¹", "_COM¹"),
        ("TEXTUR~1", "_TEXTUR~1"),
        ("Dots...", "Dots"),
        ("Wait…", "Wait_"),
        ("dot. . ", "dot"),
        ("tab\tline\n", "tab_line_"),
        ("over\u{202E}exe", "over_exe"),
        ("Зима ❄ 冬", "Зима ❄ 冬"),
    ] {
        assert_eq!(safe(name), expected, "{name:?}");
    }
    let long = safe(&format!("{}. {}", "x".repeat(99), "y".repeat(400)));
    assert_eq!(long, "x".repeat(99));
    assert_eq!(safe(&"❄️🐉".repeat(200)).encode_utf16().count(), 100);
    // Whatever comes in, it is one part of a path that Windows takes.
    for c in ('\0'..='\u{FFFF}').step_by(7).chain('\0'..='\u{3000}') {
        for name in [format!("{c}"), format!("a{c}b"), format!("b{c}")] {
            let safe = safe(&name);
            let checked = check_path(&safe, false).map(|(shown, _)| shown);
            assert_eq!(checked.as_ref(), Some(&safe), "{name:?}");
            assert_eq!(Path::new(&safe).components().count(), 1, "{name:?}");
        }
    }
}

#[test]
fn every_profile_has_a_folder_with_its_name() {
    let mut world = World::new();
    let folder = world.store.1.join(PROFILES);
    world.store.name_folders();
    // Its ID is its name already.
    assert_eq!(links(&world), []);
    let winter = create(&mut world, "Winter");
    let odd = create(&mut world, "A/B");
    let same = create(&mut world, "A_B");
    let expected = |list: &[(&str, &String)]| {
        let list = list.iter();
        list.map(|(name, id)| ((*name).to_owned(), (*id).clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        links(&world),
        expected(&[("A_B", &odd), ("A_B (2)", &same), ("Winter", &winter)])
    );
    let file = save(&world, &winter);
    assert_eq!(
        fs::read(folder.join("Winter/saves/Save1.ess")).unwrap(),
        b"save"
    );
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let hidden = |name: &str| fs::metadata(folder.join(name)).unwrap().file_attributes() & 2;
        assert_ne!(hidden(&winter), 0);
        profile_data::root(&world.store.1, "default").unwrap();
        assert_eq!(hidden("default"), 0);
        assert_eq!(
            fs::symlink_metadata(folder.join("Winter"))
                .unwrap()
                .file_attributes()
                & 2,
            0
        );
    }

    // The name of another ID, and of something that is there.
    fs::create_dir(folder.join("Summer")).unwrap();
    rename(&mut world, "Default", "Summer");
    rename(&mut world, "Winter", "Default");
    assert_eq!(links(&world)[2], ("Default (2)".into(), winter.clone()));
    assert_eq!(links(&world)[3], ("Summer (2)".into(), "default".into()));
    assert_eq!(fs::read(&file).unwrap(), b"save");
    fs::remove_dir(folder.join("Summer")).unwrap();
    rename(&mut world, "Summer", "Autumn");
    rename(&mut world, "Default", "Winter");
    assert_eq!(links(&world)[2], ("Autumn".into(), "default".into()));
    assert_eq!(links(&world)[3], ("Winter".into(), winter.clone()));

    let shown = world.store.profile_folder(&winter).unwrap();
    assert_eq!(Path::new(&shown).file_name().unwrap(), "Winter");
    assert!(world.store.profile_folder("../..").is_err());

    // Its files stay, as they always did.
    let target = target(&mut world.store, "Winter");
    world.store.execute(Action::Delete { target }).unwrap();
    assert_eq!(links(&world).len(), 3);
    assert_eq!(fs::read(&file).unwrap(), b"save");
}

#[test]
fn links_come_back_and_nothing_follows_them() {
    let mut world = World::new();
    let winter = create(&mut world, "Winter");
    let folder = world.store.1.join(PROFILES);
    let file = save(&world, &winter);
    let link = folder.join("Winter");

    // The user deletes it, in the ways that programs do that.
    unlink(&link).unwrap();
    world.store.name_folders();
    fs::remove_dir_all(&link).unwrap();
    assert!(link.symlink_metadata().is_err() && file.is_file());
    world.store.name_folders();
    #[cfg(windows)]
    {
        let mut delete = std::process::Command::new("cmd");
        let delete = delete.args(["/C", "rmdir", "/S", "/Q"]).arg(&link);
        assert!(delete.status().unwrap().success());
        assert!(link.symlink_metadata().is_err() && file.is_file());
        world.store.name_folders();
        let command = format!(
            "Remove-Item -Recurse -Force -LiteralPath '{}'",
            link.display()
        );
        let mut delete = std::process::Command::new("powershell");
        assert!(delete
            .args(["-NoProfile", "-Command", &command])
            .status()
            .unwrap()
            .success());
        assert!(link.symlink_metadata().is_err() && file.is_file());
        world.store.name_folders();
    }

    // One that leads to the place of the library before it moved.
    unlink(&link).unwrap();
    let old = world.dir.path().join("old").join("profiles");
    fs::create_dir_all(old.join(&winter)).unwrap();
    super::link(&link, &plain(old.to_str().unwrap(), &winter)).unwrap();
    // This one belongs to the user.
    let own = world.dir.path().join("Mine");
    fs::create_dir(&own).unwrap();
    super::link(&folder.join("Mine"), own.to_str().unwrap()).unwrap();
    world.store.name_folders();
    assert_eq!(fs::read(link.join("saves/Save1.ess")).unwrap(), b"save");
    assert!(folder.join("Mine").is_dir() && old.join(&winter).is_dir());

    let data = profile_data::summary(&world.store.1, &winter).unwrap();
    assert_eq!(data.groups[0].files, 1);
    let to = world.dir.path().join("New drive");
    fs::create_dir(&to).unwrap();
    let mut total = 0;
    let moved = refusing(&["rename"], || {
        world.store.move_library(&to, |now| {
            total = now.total;
            true
        })
    });
    moved.unwrap();
    // Each file once, not again through its name.
    assert_eq!(total, 1);
    assert!(!folder.exists() && own.is_dir() && old.join(&winter).is_dir());
    let folder = world.store.1.join(PROFILES);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
    world.store.name_folders();
    let moved = folder.join("Winter/saves/Save1.ess");
    assert_eq!(fs::read(moved).unwrap(), b"save");
}
