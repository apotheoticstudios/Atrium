use super::*;
use crate::{
    plugins::tests::{plugin, World},
    Row,
};
use std::fs;

fn keys(problems: &[Problem]) -> Vec<&str> {
    problems
        .iter()
        .map(|problem| problem.key.as_str())
        .collect()
}
fn find<'a>(problems: &'a [Problem], key: &str) -> &'a Problem {
    let found = problems.iter().find(|problem| problem.key == key);
    found.unwrap_or_else(|| panic!("{key} is not in {:?}", keys(problems)))
}

#[test]
fn problems_name_the_mods_and_can_be_silenced() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let old = world.add("Old", &[("textures/a.dds", b"1")]);
    world.add(
        "New",
        &[("textures/a.dds", b"2"), ("SKSE/Plugins/new.dll", b"2")],
    );
    let deep = world.add("Deep", &[("Deep files/more/a.dds", b"3")]);
    world.add(
        "Moves",
        &[("meshes/actors/character/animations/FNIS_x_list.txt", b"4")],
    );
    let places = Places {
        documents: Some("C:\\Users\\me\\OneDrive - Work\\Documents".into()),
        local: None,
        steam: Vec::new(),
    };
    let target = world.target();
    let problems = world
        .store
        .problems(&target, &places, &mut |_| true)
        .unwrap();
    assert_eq!(find(&problems, "IDLE_MODS").mods, [old]);
    assert_eq!(find(&problems, "WRONG_FOLDER").mods, [deep]);
    for key in ["NO_CRASH_LOGGER", "NEEDS_BEHAVIOUR", "ONEDRIVE"] {
        find(&problems, key);
    }
    assert!(!keys(&problems).contains(&"PROGRAM_FILES"));

    world.store.silence(&target, "IDLE_MODS", true).unwrap();
    let problems = world
        .store
        .problems(&target, &places, &mut |_| true)
        .unwrap();
    assert_eq!(
        problems.last().map(|p| (p.key.as_str(), p.silenced)),
        Some(("IDLE_MODS", true))
    );
    world.store.silence(&target, "IDLE_MODS", false).unwrap();
    let problems = world
        .store
        .problems(&target, &places, &mut |_| true)
        .unwrap();
    assert!(problems.iter().all(|problem| !problem.silenced));
}

#[test]
fn a_tool_should_run_again_after_its_input_changed() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    world.add(
        "Moves",
        &[("meshes/actors/character/animations/a.hkx", b"1")],
    );
    let places = Places::default();
    let tool = world.dir.path().join("Tools/Pandora Behaviour Engine+.exe");
    fs::create_dir_all(tool.parent().unwrap()).unwrap();
    fs::write(&tool, "tool").unwrap();
    let target = world.target();
    let run = world
        .store
        .begin_run(false, "Pandora", &tool, Some(&target), &places)
        .unwrap();
    let run = world.store.finish_run(run, None).unwrap();
    assert_eq!(run.details["tool"], "pandora");
    world
        .store
        .set_verdict(run.id, Some(crate::runs::Verdict::Good))
        .unwrap();
    let outdated = |world: &mut World| {
        let problems = world
            .store
            .problems(&world.target(), &places, &mut |_| true)
            .unwrap();
        keys(&problems).contains(&"OUTDATED_OUTPUT:pandora")
    };
    world.add("Stone", &[("textures/a.dds", b"1")]);
    assert!(!outdated(&mut world));
    world.add(
        "More moves",
        &[("meshes/actors/character/animations/a.hkx", b"2")],
    );
    assert!(outdated(&mut world));
}

#[test]
fn a_mod_without_effect_says_why() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let files: [(&str, &[u8]); 3] = [
        ("Oak.esp", &plugin(0, &["Gone.esm"])),
        ("a.dds", b"1"),
        ("b.dds", b"1"),
    ];
    let oak = world.add("Oak", &files);
    world.add("Ash", &[("a.dds", b"2"), ("b.dds", b"1")]);
    let target = world.target();
    let story = world.store.explain_mod(&target, &oak).unwrap();
    assert_eq!(
        (story.files, story.wins, story.same, story.hidden),
        (3, 1, 1, 0)
    );
    assert_eq!(story.lost, [("Ash 1".to_owned(), 1)]);
    assert_eq!(
        story.reasons,
        [
            "Other mods replace 1 of its 3 files, Ash 1 most of them (1).",
            "Its plugin Oak.esp needs Gone.esm, which is missing.",
            "Nothing is deployed, so Skyrim does not see any mod."
        ]
    );
    world.rows[0] = Row {
        variant_id: oak.clone(),
        enabled: false,
    };
    world.save();
    let target = world.target();
    let story = world.store.explain_mod(&target, &oak).unwrap();
    assert_eq!(story.reasons[0], "It is off in this profile.");
    let none = world.store.explain_mod(&target, "gone").unwrap_err();
    assert_eq!(none.code, "MISSING_MOD");
}

#[test]
fn every_file_is_read_again() {
    let mut world = World::new();
    world.add("Oak", &[("a.dds", b"one"), ("b.dds", b"two")]);
    let folder = world.dir.path().join("Data");
    fs::create_dir(&folder).unwrap();
    world.store.choose_target(&folder).unwrap();
    let plan = world
        .store
        .preview_deployment(Some(world.target()), |_| true)
        .unwrap();
    world.store.apply_deployment(&plan.id, |_| true).unwrap();
    let found = world.store.verify(|_| true).unwrap();
    assert_eq!((found.files, found.damaged), (5, vec![]));

    let blob = |text: &str| {
        let digest = hex(Sha256::new_with_prefix(text));
        world.store.1.join("blobs").join(digest)
    };
    fs::write(blob("one"), "0ne").unwrap();
    fs::remove_file(blob("two")).unwrap();
    fs::write(folder.join("b.dds"), "mine").unwrap();
    let found = world.store.verify(|_| true).unwrap().damaged;
    let damage = |place, name: &str, missing| Damage {
        place,
        name: name.into(),
        missing,
        mods: vec!["Oak 1".into()],
    };
    let mut found = found;
    found.sort_by_key(|damage| (damage.place, damage.name.clone()));
    let expected = [
        damage("blobs", "a.dds", false),
        damage("blobs", "b.dds", true),
        // It is a link to the one in the library.
        damage("game", "a.dds", false),
        damage("game", "b.dds", false),
    ];
    assert_eq!(found, expected);
    let stopped = world.store.verify(|_| false).unwrap_err();
    assert_eq!(stopped.code, "CANCELLED");
}

#[test]
fn skyrims_own_files_are_compared_with_steams_list() {
    fn field(number: u8, value: &[u8]) -> Vec<u8> {
        [&[(number << 3) | 2, value.len() as u8], value].concat()
    }
    fn section(kind: u32, body: &[u8]) -> Vec<u8> {
        [
            &kind.to_le_bytes(),
            &(body.len() as u32).to_le_bytes(),
            body,
        ]
        .concat()
    }
    let mut world = World::new();
    assert_eq!(world.store.check_game_files().unwrap_err().code, "NO_GAME");
    let apps = world.dir.path().join("steamapps");
    let game = apps.join("common/Skyrim Special Edition");
    fs::create_dir_all(game.join("Data")).unwrap();
    for file in ["SkyrimSE.exe", "Data/Skyrim.esm", "Data/Mine.esp"] {
        fs::write(game.join(file), "made up").unwrap();
    }
    let choose = crate::launcher::LaunchAction::Choose {};
    world.store.launcher(None, choose, Some(&game)).unwrap();
    let other = world.store.check_game_files().unwrap_err();
    assert_eq!(other.code, "NOT_FROM_STEAM");

    let files: Vec<u8> = [
        ("SkyrimSE.exe", 8),
        ("Data\\Skyrim.esm", 7),
        ("Data\\Update.esm", 5),
    ]
    .iter()
    .flat_map(|(name, size)| {
        let file = [
            &field(1, name.as_bytes())[..],
            &[2 << 3, *size],
            &field(5, &[1; 20]),
        ];
        field(1, &file.concat())
    })
    .collect();
    let mut hash = crc32fast::Hasher::new();
    hash.update(&(files.len() as u32).to_le_bytes());
    hash.update(&files);
    let mut about = vec![1 << 3, 7, 2 << 3, 9, 4 << 3, 0, 9 << 3];
    let mut rest = hash.finalize();
    while rest > 0x7F {
        about.push(rest as u8 | 0x80);
        rest >>= 7;
    }
    about.push(rest as u8);
    let manifest = [
        section(0x71F6_17D0, &files),
        section(0x1F48_12BE, &about),
        section(0x1B81_B817, &[]),
        0x32C4_15ABu32.to_le_bytes().to_vec(),
    ];
    fs::create_dir_all(apps.join("depotcache")).unwrap();
    fs::write(apps.join("depotcache/7_9.manifest"), manifest.concat()).unwrap();
    let acf = "\"AppState\"\n{\n\"appid\" \"489830\"\n\"StateFlags\" \"4\"\n\"InstalledDepots\"\n{\n\"7\"\n{\n\"manifest\" \"9\"\n}\n}\n}\n";
    fs::write(apps.join("appmanifest_489830.acf"), acf).unwrap();
    let files = world.store.check_game_files().unwrap();
    assert_eq!(files.missing, ["Data/Update.esm"]);
    assert_eq!(files.changed, ["SkyrimSE.exe"]);
    assert_eq!(files.same, 1);
    // A whole program of another size is another version, which nothing should repair.
    fs::write(game.join("SkyrimSE.exe"), crate::launcher::fixture()).unwrap();
    let other = world.store.check_game_files().unwrap_err();
    assert_eq!(other.code, "OTHER_VERSION");
}

#[test]
fn the_check_gives_way_to_whatever_needs_the_library() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    world.add("Trees", &[("textures/a.dds", b"1")]);
    let library = world.store.1.clone();
    let (target, places) = (world.target(), Places::default());
    let mut other = None;
    let stopped = world.store.problems(&target, &places, &mut |_| {
        // Something else wants the library as soon as the check has it, and gets it.
        let library = library.clone();
        other.get_or_insert_with(|| std::thread::spawn(move || library::lock(&library).map(drop)));
        while library::is_idle() {
            std::thread::yield_now();
        }
        false
    });
    assert_eq!(stopped.unwrap_err().code, "CANCELLED");
    other.unwrap().join().unwrap().unwrap();

    // The next one does not mind.
    let again = world.store.problems(&target, &places, &mut |_| true);
    assert!(again.is_ok());
}
