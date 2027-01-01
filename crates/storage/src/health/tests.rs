use super::*;
use crate::{
    installer::Choice,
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
    // Skyrim does not read the lists of the tools of Atrium, but these do.
    world.add("Lists", &[("Atrium lists/looks.json", b"5")]);
    world.add("Only the list", &[(crate::clothing::LIST, b"6")]);
    // Spell Perk Item Distributor reads this at the top of Data.
    world.add("Gifts", &[("Gifts_DISTR.ini", b"7")]);
    world.add(
        "Moves",
        &[("meshes/actors/character/animations/FNIS_x_list.txt", b"4")],
    );
    let places = Places {
        documents: Some("C:\\Users\\me\\OneDrive - Work\\Documents".into()),
        local: None,
        ..Places::default()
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
    // Launch deploys by itself.
    assert!(!keys(&problems).contains(&"Deployment"));
    assert_eq!(find(&problems, "SKSE").title, "SKSE is not installed");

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
fn a_missing_master_is_turned_on_or_what_needs_it_is_turned_off() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let oak = world.add("Oak", &[("Oak.esp", &plugin(0, &["Gone.esm"]))]);
    let ash = world.add("Ash", &[("Ash.esp", b"no plugin")]);
    let found = |world: &mut World, key: &str| {
        let target = world.target();
        let all = world
            .store
            .problems(&target, &Places::default(), &mut |_| true);
        let problem = find(&all.unwrap(), key).clone();
        (problem.level, problem.title, problem.fix, problem.mods)
    };
    let missing = "Gone.esm is missing".to_owned();
    assert_eq!(
        found(&mut world, "Gone.esm"),
        ("blocked", missing.clone(), Some("disable"), vec![oak])
    );
    let damaged = "Ash.esp can’t be loaded".to_owned();
    assert_eq!(
        found(&mut world, "Ash.esp"),
        ("blocked", damaged, Some("disable"), vec![ash])
    );
    let gone = world.add("Gone", &[("Gone.esm", &plugin(1, &[]))]);
    world.rows.pop();
    world.save();
    assert_eq!(
        found(&mut world, "Gone.esm"),
        ("blocked", missing, Some("enable"), vec![gone])
    );
}

#[test]
fn a_page_that_helps_is_turned_on_if_the_library_has_it() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    world.add("New", &[("SKSE/Plugins/new.dll", b"2")]);
    let found = |world: &mut World| {
        let target = world.target();
        let all = world
            .store
            .problems(&target, &Places::default(), &mut |_| true);
        let problem = find(&all.unwrap(), "NO_CRASH_LOGGER").clone();
        (problem.page, problem.fix)
    };
    assert_eq!(found(&mut world), (Some(CRASH_LOGGER), None));
    let logger = world.add("Logger", &[("readme.txt", b"no DLL")]);
    let source = Some((CRASH_LOGGER, None));
    world.store.set_nexus_source(&logger, source).unwrap();
    // It is on and does not help, so there may be a newer one.
    assert_eq!(found(&mut world), (Some(CRASH_LOGGER), None));
    world.rows[1].enabled = false;
    world.save();
    assert_eq!(found(&mut world), (Some(CRASH_LOGGER), Some("enable")));
}

#[test]
fn any_crash_logger_is_enough() {
    let has_none = |files: &[(&str, &[u8])], game: &[(&str, &[u8])]| {
        let mut world = World::new();
        let skyrim = plugin(1, &[]);
        world.choose_game(&[&[("Data/Skyrim.esm", &skyrim[..])], game].concat());
        world.add("New", &[("SKSE/Plugins/new.dll", b"2")]);
        world.add("Logger", files);
        let (target, places) = (world.target(), Places::default());
        let all = world.store.problems(&target, &places, &mut |_| true);
        keys(&all.unwrap()).contains(&"NO_CRASH_LOGGER")
    };
    assert!(has_none(&[("textures/a.dds", b"1")], &[]));
    for logger in [
        "SKSE/Plugins/CrashLogger.dll",
        "SKSE/Plugins/Trainwreck.dll",
        "DLLPlugins/NetScriptFramework.Runtime.dll",
    ] {
        assert!(!has_none(&[(logger, b"1")], &[]), "{logger}");
        let other = [("textures/a.dds", &b"1"[..])];
        let there = format!("Data/{logger}");
        assert!(!has_none(&other, &[(&there, b"1")]), "{there}");
    }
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

/// A tool runs, it goes well, and a mod of what it wrote wins over the others.
fn runs(world: &mut World, name: &str, program: &str, wrote: &[(&str, &[u8])]) {
    let tool = world.dir.path().join("Tools").join(program);
    fs::create_dir_all(tool.parent().unwrap()).unwrap();
    fs::write(&tool, "tool").unwrap();
    let (target, places) = (world.target(), Places::default());
    let store = &mut world.store;
    let run = store.begin_run(false, name, &tool, Some(&target), &places);
    let run = store.finish_run(run.unwrap(), None).unwrap();
    let good = Some(crate::runs::Verdict::Good);
    store.set_verdict(run.id, good).unwrap();
    made(world, name, wrote);
}
fn made(world: &mut World, name: &str, wrote: &[(&str, &[u8])]) {
    let folder = tempfile::tempdir().unwrap();
    let files = wrote.iter().zip(0..).map(|((path, bytes), at)| {
        let file = folder.path().join(format!("{at}"));
        fs::write(&file, bytes).unwrap();
        (
            fold(path),
            (path.to_string(), file, path.to_string(), false),
        )
    });
    let (files, target) = (files.collect(), world.target());
    let store = &mut world.store;
    store
        .keep_files(&target, name, files, &mut |_| true)
        .unwrap();
    world.rows = read_rows(&world.store.0, &target.id).unwrap();
    world.saved();
    // The page saves the load order with what is new in it.
    let order = world.plugins(None).unwrap();
    let order = order.iter().filter(|plugin| !plugin.fixed);
    let order = order.map(crate::plugins::Line::from).collect();
    world.plugins(Some(order)).unwrap();
}
fn out_of_date(world: &mut World) -> Vec<String> {
    let target = world.target();
    let all = world
        .store
        .problems(&target, &Places::default(), &mut |_| true);
    let keys = all.unwrap().into_iter().map(|problem| problem.key);
    keys.filter_map(|key| Some(key.strip_prefix("OUTDATED_OUTPUT:")?.to_owned()))
        .collect()
}

#[test]
fn only_some_results_make_a_tool_run_again() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    const ROBE: &str = "meshes/robe_1.nif";
    let esp = plugin(0, &["Skyrim.esm"]);
    let cape = ("meshes/cape_1.nif", &b"cape"[..]);
    world.add("Robes", &[(ROBE, b"robe"), cape, ("Robes.esp", &esp)]);
    // Its own result is no reason, also if it is in the place of what it read.
    let patched: [(&str, &[u8]); 2] = [(ROBE, b"patched robe"), ("PGPatcher.esp", &esp)];
    runs(&mut world, "Patcher", "PGPatcher.exe", &patched);
    assert_eq!(out_of_date(&mut world), [""; 0]);
    let far: [(&str, &[u8]); 2] = [("meshes/far.nif", b"far"), ("DynDOLOD.esp", &esp)];
    runs(&mut world, "Far", "DynDOLODx64.exe", &far);
    assert_eq!(out_of_date(&mut world), [""; 0]);
    let moves: [(&str, &[u8]); 1] = [("meshes/actors/character/behaviors/0_master.hkx", b"moves")];
    runs(&mut world, "Moves", "Pandora Behaviour Engine+.exe", &moves);
    assert_eq!(out_of_date(&mut world), [""; 0]);

    // DynDOLOD takes an hour, so clothes and their plugin are none for it.
    made(&mut world, "Clothing", &[("Atrium clothing.esp", &esp)]);
    assert_eq!(out_of_date(&mut world), [""; 0]);
    // PGPatcher works with the meshes of new outfits, but never with its own.
    made(&mut world, "Outfits", &[(ROBE, b"robe that fits")]);
    assert_eq!(out_of_date(&mut world), ["pgpatcher"]);
    let patched: [(&str, &[u8]); 2] = [(ROBE, b"patched, fits"), ("PGPatcher.esp", &esp)];
    runs(&mut world, "Patcher", "PGPatcher.exe", &patched);
    assert_eq!(out_of_date(&mut world), [""; 0]);

    // The mods themselves count for all, also below a result.
    let more = plugin(0, &["Skyrim.esm", "Robes.esp"]);
    let id = world.add("More", &[(ROBE, b"other robe"), ("More.esp", &more)]);
    world.rows.rotate_right(1);
    assert_eq!(world.rows[0].variant_id, id);
    world.save();
    assert_eq!(out_of_date(&mut world), ["dyndolod"]);
    world.rows.swap(0, 1);
    world.save();
    assert_eq!(out_of_date(&mut world), ["dyndolod"]);
    // Without the outfits, the robe of the mod counts.
    let at = |row: &Row| row.variant_id == id;
    let own = world.rows.iter().position(at).unwrap();
    assert_eq!(own, 1);
    world.rows.retain(|row| !at(row));
    world.save();
    assert_eq!(out_of_date(&mut world), [""; 0]);
}

#[test]
fn a_tool_whose_result_is_not_used_need_not_run_again() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let step = "meshes/actors/character/animations/a.hkx";
    const MASTER: &str = "meshes/actors/character/behaviors/0_master.hkx";
    world.add("Moves", &[(step, b"1")]);
    let nemesis = "Nemesis Unlimited Behavior Engine.exe";
    runs(&mut world, "Old", nemesis, &[(MASTER, b"old")]);
    world.add("More moves", &[(step, b"2")]);
    assert_eq!(out_of_date(&mut world), ["nemesis"]);
    // Pandora does the same work, so nobody needs both.
    let pandora = "Pandora Behaviour Engine+.exe";
    runs(&mut world, "New", pandora, &[(MASTER, b"new")]);
    assert_eq!(out_of_date(&mut world), [""; 0]);
    world.add("Even more moves", &[(step, b"3")]);
    assert_eq!(out_of_date(&mut world), ["pandora"]);

    let sql = "UPDATE events SET details=json_set(details,'$.captured',1) WHERE kind='tool'";
    world.store.2.db().execute(sql, []).unwrap();
    assert_eq!(out_of_date(&mut world), ["pandora"]);
    let made = world.rows.iter_mut();
    let made = made.filter(|row| row.variant_id.starts_with(MADE));
    made.for_each(|row| row.enabled = false);
    world.save();
    assert_eq!(out_of_date(&mut world), [""; 0]);
}

#[test]
fn outfits_only_ask_whether_atrium_has_shapes_for_people() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let robe = "meshes/robe_1.nif";
    world.add("Robes", &[(robe, b"robe")]);
    let reads = |world: &World| {
        let basis = world.store.basis("default").unwrap();
        let reads = world.store.reads(&basis, "outfits", "default");
        reads.unwrap().unwrap()
    };
    let before = reads(&world);
    made(&mut world, "Outfits", &[(robe, b"robe that fits")]);
    let list = ("SKSE/Plugins/AtriumLooks.txt", &b"list"[..]);
    made(&mut world, "Looks", &[list]);
    assert_eq!(reads(&world), before);
    let shapes = "SKSE/Plugins/AtriumLooks.dll";
    made(&mut world, "Looks", &[list, (shapes, b"one")]);
    let with = reads(&world);
    assert_ne!(with, before);
    // Another version of it is no reason to build for hours.
    made(&mut world, "Looks", &[list, (shapes, b"another")]);
    assert_eq!(reads(&world), with);
    // There can be clothes in archives, but not among textures.
    world.add("Textures", &[("Robes - Textures.bsa", b"red")]);
    assert_eq!(reads(&world), with);
    world.add("Packed", &[("Robes.bsa", b"robe")]);
    assert_ne!(reads(&world), with);
}

#[test]
fn clothes_only_ask_which_meshes_there_are() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let (robe, esp) = ("meshes/robe_1.nif", plugin(0, &["Skyrim.esm"]));
    world.add("Robes", &[(robe, b"robe"), ("Robes.esp", &esp)]);
    let reads = |world: &World| {
        let basis = world.store.basis("default").unwrap();
        let reads = world.store.reads(&basis, "clothing", "default");
        reads.unwrap().unwrap()
    };
    let before = reads(&world);
    world.add("Fits", &[(robe, b"robe that fits")]);
    assert_eq!(reads(&world), before);
    world.add("Capes", &[("meshes/cape_1.nif", b"cape")]);
    let with = reads(&world);
    assert_ne!(with, before);
    let more = plugin(0, &["Skyrim.esm", "Robes.esp"]);
    world.add("Other", &[("Robes.esp", &more)]);
    assert_ne!(reads(&world), with);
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
            "Ash 1 replaces 1 of its 3 files.",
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
    assert_eq!(story.reasons[0], "It is disabled in this profile.");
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
fn one_changed_byte_is_found_among_many_files() {
    let mut world = World::new();
    let large = vec![5; 3 << 20];
    let files: Vec<_> = (0..200)
        .map(|n| (format!("{n}.dds"), vec![n; 300]))
        .collect();
    let mut files: Vec<_> = files.iter().map(|(a, b)| (&**a, &**b)).collect();
    files.push(("large.bsa", &large));
    world.add("Oak", &files);
    let mut steps = Vec::new();
    let found = world.store.verify(|step| {
        steps.push((step.done, step.total, step.cancellable));
        true
    });
    let found = found.unwrap();
    let archive = world.dir.path().join("Oak.zip").metadata().unwrap().len();
    assert_eq!(found.bytes, 200 * 300 + large.len() as u64 + archive);
    assert_eq!((found.files, found.damaged), (202, vec![]));
    assert!(steps.iter().all(|step| step.0 <= step.1 && step.2));
    assert_eq!(
        steps.last().map(|step| step.0),
        steps.last().map(|step| step.1)
    );

    // The size and the date stay as they were.
    let change = |path: &Path, at: usize| {
        let date = path.metadata().unwrap().modified().unwrap();
        let mut bytes = fs::read(path).unwrap();
        bytes[at] ^= 1;
        fs::write(path, bytes).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(date).unwrap();
    };
    let root = world.store.1.clone();
    let blob = |bytes: &[u8]| root.join("blobs").join(hex(Sha256::new_with_prefix(bytes)));
    change(&blob(&large), 2 << 20);
    change(&blob(&[77; 300]), 299);
    let stored = fs::read_dir(root.join("archives")).unwrap().next().unwrap();
    change(&stored.unwrap().path(), 1000);
    let mut found = world.store.verify(|_| true).unwrap().damaged;
    found.sort_by_key(|damage| (damage.place, damage.name.clone()));
    let names: Vec<_> = found
        .iter()
        .map(|damage| (damage.place, &*damage.name))
        .collect();
    let expected = [
        ("archives", "Oak.zip"),
        ("blobs", "77.dds"),
        ("blobs", "large.bsa"),
    ];
    assert_eq!(names, expected);
    assert!(found
        .iter()
        .all(|damage| !damage.missing && damage.mods == ["Oak 1"]));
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

#[test]
fn keys_that_a_mod_resets_at_each_start_are_a_problem() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let found = |world: &mut World| {
        let target = world.target();
        let places = Places {
            documents: None,
            local: None,
            ..Places::default()
        };
        let all = world.store.problems(&target, &places, &mut |_| true);
        let mut all = all.unwrap().into_iter();
        all.find(|problem| problem.key == "LOST_KEYS")
    };
    let keys = world.add("Keys", &[("ControlMap_Custom.txt", b"theirs")]);
    // Nobody changed a key in the game yet, or they are the same.
    assert!(found(&mut world).is_none());
    let own = world
        .dir
        .path()
        .join("Skyrim Special Edition/ControlMap_Custom.txt");
    fs::write(&own, "theirs").unwrap();
    assert!(found(&mut world).is_none());
    fs::write(&own, "mine").unwrap();
    let problem = found(&mut world).unwrap();
    assert_eq!((problem.level, problem.fix), ("warning", Some("disable")));
    assert_eq!(problem.mods, [keys.as_str()]);
    // Another one wins, but it does more than that.
    let more: [(&str, &[u8]); 2] = [("controlmap_custom.txt", b"other"), ("a.txt", b"1")];
    let more = world.add("More", &more);
    let problem = found(&mut world).unwrap();
    assert_eq!((problem.mods, problem.fix), (vec![more], None));
    world.rows.iter_mut().for_each(|row| row.enabled = false);
    world.save();
    assert!(found(&mut world).is_none());
}

const SKYHUD: &[u8] = br#"<config><moduleName>SkyHUD</moduleName>
<requiredInstallFiles><file source="SkyHUD.bsa"/><file source="SkyHUD.esp"/></requiredInstallFiles>
<installSteps><installStep name="Example Presets"><optionalFileGroups>
<group name="Preset" type="SelectExactlyOne"><plugins order="Explicit">
<plugin name="None"><description/><typeDescriptor><type name="Optional"/></typeDescriptor></plugin>
<plugin name="SkyHUD Default"><description/>
<files><file source="skyhud.txt" destination="Interface/skyhud/skyhud.txt"/></files>
<typeDescriptor><type name="Optional"/></typeDescriptor></plugin>
</plugins></group></optionalFileGroups></installStep></installSteps></config>"#;

#[test]
fn skyhud_without_a_preset_leads_to_its_installer() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    let esp = plugin(0, &[]);
    let found = |world: &mut World| {
        let target = world.target();
        let places = Places {
            documents: None,
            local: None,
            ..Places::default()
        };
        let all = world.store.problems(&target, &places, &mut |_| true);
        let mut all = all.unwrap().into_iter();
        all.find(|problem| problem.key == "SKYHUD_PRESET")
    };
    // The name of a mod says nothing.
    world.add("SkyHUD", &[("textures/a.dds", b"1")]);
    assert!(found(&mut world).is_none());

    // What the installer suggests has no preset.
    let files: [(&str, &[u8]); 4] = [
        ("fomod/ModuleConfig.xml", SKYHUD),
        ("SkyHUD.bsa", b"hud"),
        ("SkyHUD.esp", &esp),
        ("skyhud.txt", b"preset"),
    ];
    let hud = world.add("Bars", &files);
    let problem = found(&mut world).unwrap();
    assert_eq!((problem.level, problem.fix), ("warning", Some("reinstall")));
    assert_eq!(problem.mods, [hud.as_str()]);
    // A patch replaces its files, but only SkyHUD has the presets.
    world.add("Patch", &[("SKYHUD.BSA", b"patched")]);
    assert_eq!(found(&mut world).unwrap().mods, [hud.as_str()]);

    world.add("Preset", &[("interface/SkyHUD/SkyHUD.txt", b"mine")]);
    assert!(found(&mut world).is_none());
    world.rows[3].enabled = false;
    world.save();
    assert!(found(&mut world).is_some());

    // Another choice in its installer helps.
    let package = world.store.stored_package(&hud, |_| true).unwrap();
    let choice = Choice {
        step: 0,
        group: 0,
        options: vec![1],
        names: Vec::new(),
    };
    let details = World::details("Bars", "1");
    let again = world
        .store
        .import_package(&package, details, &[choice], None, |_| true)
        .unwrap();
    world.rows[1].variant_id = again.variant_id;
    world.save();
    assert!(found(&mut world).is_none());

    // Without the archive or an installer in it, only the page of the mod is left.
    world.rows[1].variant_id = hud;
    world.save();
    drop(package);
    fs::remove_dir_all(world.dir.path().join("local.library/archives")).unwrap();
    let problem = found(&mut world).unwrap();
    assert_eq!((problem.fix, problem.mods.len()), (None, 0));
    world.rows.truncate(1);
    world.save();
    assert!(found(&mut world).is_none());
    world.add("Other", &[("Interface/hudmenu.swf", b"other")]);
    assert!(found(&mut world).is_none());
    let loose = [
        ("Interface/hudmenu.swf", b"hud".as_slice()),
        ("Interface/skyhud/CompassMarkerArt.swf", b"art"),
    ];
    world.add("Loose", &loose);
    assert_eq!(found(&mut world).unwrap().fix, None);
}
