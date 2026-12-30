//! A made-up Skyrim as the target of deployments.
use super::*;
use crate::{
    launcher::{fixture_of, LaunchAction},
    plugins::tests::{plugin, World},
    priority::{self, Policy},
    Action,
};
use std::{collections::BTreeMap, fs};

const GAME: [(&str, &[u8]); 5] = [
    ("Data/Skyrim.esm", b"master"),
    ("Data/textures/stone.dds", b"stone"),
    ("Data/Video/intro.bik", b"film"),
    ("d3d11.dll", b"somebody's own"),
    ("bink2w64.dll", b"video"),
];

fn root(world: &World) -> PathBuf {
    world.dir.path().join("Skyrim Special Edition")
}
/// Every file of the game with its contents.
fn found(world: &World) -> BTreeMap<String, String> {
    fn walk(folder: &Path, base: &str, found: &mut BTreeMap<String, String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let name = format!("{base}{}", entry.file_name().to_str().unwrap());
            if entry.path().is_dir() {
                walk(&entry.path(), &format!("{name}/"), found);
            } else {
                let bytes = fs::read(entry.path()).unwrap();
                found.insert(name, String::from_utf8_lossy(&bytes).into_owned());
            }
        }
    }
    let mut all = BTreeMap::new();
    walk(&root(world), "", &mut all);
    all
}
fn deploy(world: &mut World, purge: bool) -> Result<DeploymentState> {
    let target = (!purge).then(|| world.target());
    let plan = world.store.preview_deployment(target, |_| true)?;
    let blocked = plan
        .blockers
        .iter()
        .map(|b| format!("{} {}", b.code, b.path));
    assert_eq!(blocked.collect::<Vec<_>>(), [""; 0]);
    world.store.apply_deployment(&plan.id, |_| true)
}

#[test]
fn a_deployment_to_the_game_can_be_taken_back_completely() {
    let mut world = World::new();
    assert_eq!(world.store.choose_game().unwrap_err().code, "NO_GAME");
    world.choose_game(&GAME);
    let before = found(&world);
    world.add(
        "ENB",
        &[
            ("Wrapper/d3d11.dll", b"enb"),
            ("Wrapper/enbseries.ini", b"[ENB]"),
            ("Wrapper/enbseries/a.fx", b"shader"),
            ("Wrapper/Data/Oak.esp", &plugin(0, &[])),
        ],
    );
    world.add("Stone", &[("Textures/Stone.dds", b"granite")]);
    world.add("Builder", &[("Root/Data/meshes/a.nif", b"mesh")]);

    let state = world.store.choose_game().unwrap();
    assert!(state.game && !state.missing);
    assert_eq!(
        world.store.choose_target(&root(&world)).unwrap_err().code,
        "INVALID_TARGET"
    );
    let state = deploy(&mut world, false).unwrap();
    assert!(state.game && state.managed == 6);
    let after = found(&world);
    let expected = [
        ("d3d11.dll", "enb"),
        ("enbseries.ini", "[ENB]"),
        ("enbseries/a.fx", "shader"),
        ("Data/textures/stone.dds", "granite"),
        ("Data/meshes/a.nif", "mesh"),
        ("bink2w64.dll", "video"),
    ];
    for (path, text) in expected {
        assert_eq!(after[path], text, "{path}");
    }
    assert_eq!(after.len(), before.len() + 4);

    // A plugin that a deployment put into Data goes with its mod.
    let has_oak = |world: &mut World| {
        let plugins = world.plugins(None).unwrap();
        let mut plugins = plugins.iter();
        plugins.any(|plugin| plugin.name == "Oak.esp" && !plugin.mod_off)
    };
    assert!(has_oak(&mut world));
    world.rows[0].enabled = false;
    world.save();
    assert!(!has_oak(&mut world));

    deploy(&mut world, true).unwrap();
    assert_eq!(found(&world), before);
    assert!(!root(&world).join("enbseries").exists());
    let events = world.store.events();
    let past = events.file_history("Data/textures/stone.dds").unwrap();
    let kinds: Vec<_> = past.iter().map(|past| past.event.kind.as_str()).collect();
    assert_eq!(kinds, ["purge", "deploy"]);
}

#[test]
fn skyrim_only_starts_with_the_files_of_the_profile() {
    let mut world = World::new();
    world.choose_game(&GAME);
    fs::write(
        root(&world).join("SkyrimSE.exe"),
        crate::launcher::fixture(),
    )
    .unwrap();
    world.store.choose_game().unwrap();
    world.add("Oak", &[("textures/oak.dds", b"oak")]);
    let start = |world: &mut World| {
        let target = Some(world.target());
        let path = world.store.game_path(target, false, true);
        path.map_err(|failure| failure.message.into_owned())
    };
    assert!(start(&mut world).unwrap_err().contains("Deploy it first"));
    deploy(&mut world, false).unwrap();
    assert!(start(&mut world).unwrap().ends_with("SkyrimSE.exe"));
    world.rows[0].enabled = false;
    world.save();
    assert!(start(&mut world).unwrap_err().contains("Deploy it first"));
    deploy(&mut world, false).unwrap();
    assert!(start(&mut world).is_ok());
    deploy(&mut world, true).unwrap();
    assert!(start(&mut world).unwrap_err().contains("Deploy it first"));
}

#[test]
fn no_mod_replaces_the_game_and_nothing_else_stands_in_for_it() {
    let mut world = World::new();
    world.choose_game(&GAME);
    let state = world.store.choose_game().unwrap();
    // Such paths only come from installers that name them.
    let odd = world.add("Odd", &[("textures/a.dds", b"a"), ("textures/b.dds", b"b")]);
    for (path, at) in [("Root/skyrimse.EXE", "a"), ("Root/Data", "b")] {
        let sql = "UPDATE variant_files SET path_key=lower(?1),display_path=?1
            WHERE variant_id=?2 AND path_key='textures/'||?3||'.dds'";
        world.store.0.execute(sql, params![path, odd, at]).unwrap();
    }
    let blockers = |world: &mut World| {
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        let blockers = plan.blockers.into_iter().map(|b| (b.code, b.path));
        blockers.collect::<Vec<_>>()
    };
    let refused = |path: &str| ("GAME_EXECUTABLE".to_owned(), path.to_owned());
    let folder = ("TARGET_NOT_FILE".to_owned(), "Data".to_owned());
    assert_eq!(blockers(&mut world), [folder, refused("SkyrimSE.exe")]);
    // The same mod shows the same trouble in a test folder.
    let test = world.dir.path().join("Test");
    fs::create_dir(&test).unwrap();
    world.store.choose_target(&test).unwrap();
    assert_eq!(blockers(&mut world), [refused("Root/skyrimse.EXE")]);

    world.store.choose_game().unwrap();
    fs::rename(root(&world), world.dir.path().join("Old")).unwrap();
    assert!(world.store.deployment_state().unwrap().missing);
    // Another folder in its place is not the same game.
    world.choose_game(&GAME);
    let now = world.store.deployment_state().unwrap();
    assert!(now.missing && now.folder == state.folder);
    assert_eq!(world.store.forget_target().unwrap().folder, None);
    let events = world.store.events();
    let recent = events.list(&Default::default()).unwrap();
    assert_eq!(recent[0].kind, "forget");
    world.store.execute(Action::Load).unwrap();
}

#[test]
fn a_tool_that_changes_a_linked_file_keeps_nothing_from_starting() {
    let mut world = World::new();
    world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
    world.add("Oak", &[("Oak.esp", &plugin(0, &[])), ("a.dds", b"oak")]);
    world.store.choose_game().unwrap();
    deploy(&mut world, false).unwrap();
    let blocked = |world: &mut World| {
        let target = Some(world.target());
        let action = crate::launcher::LaunchAction::Check {};
        let state = world.store.launcher(target, action, None).unwrap();
        let checks = state.checks.into_iter().filter(|c| c.level == "blocked");
        checks.map(|c| (c.label, c.detail)).collect::<Vec<_>>()
    };
    let before = blocked(&mut world);

    // Windows does not replace a read-only file.
    let file = root(&world).join("Data/a.dds");
    fs::write(&file, "edited").unwrap();
    let mut permissions = file.metadata().unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).unwrap();
    let damage = |world: &World| {
        let found = world.store.verify(|_| true).unwrap().damaged;
        found.into_iter().map(|d| d.place).collect::<Vec<_>>()
    };
    assert_eq!(damage(&world), ["blobs", "game"]);
    assert_eq!(blocked(&mut world), before);
    assert_eq!(damage(&world), ["game"]);
    assert_eq!(fs::read(&file).unwrap(), b"edited");

    // Keeping the edit leaves nothing damaged behind either.
    let plan = world.store.preview_deployment(None, |_| true).unwrap();
    world
        .store
        .resolve_deployment(&plan.id, None, Resolution::Keep, |_| true)
        .unwrap();
    deploy(&mut world, true).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"edited");
    assert!(!root(&world).join("Data/Oak.esp").exists());
    assert_eq!(damage(&world), [""; 0]);
}

const KID: &str = "SKSE/Plugins/po3_KeywordItemDistributor.dll";
const FOLDER: &str = "Data/KeywordItemDistributor";

/// Every file of the profile, as the page lists it, with the mod that wins it.
fn listed(world: &mut World) -> BTreeMap<String, String> {
    let analysis = world.analysis();
    assert!(analysis.blockers.is_empty(), "{:?}", analysis.blockers);
    let label = |id: &String| analysis.labels[id].trim_end_matches(" 1").to_owned();
    let files = analysis.files.iter();
    files
        .map(|f| (f.path.clone(), label(&f.winner_id)))
        .collect()
}
fn choose(world: &mut World, key: &str, id: &str) {
    let overrides = [(key.to_owned(), id.to_owned())].into();
    let action = Action::Save {
        target: world.target(),
        rows: world.rows.clone(),
        policy: Some(Policy {
            overrides,
            ..Policy::default()
        }),
    };
    world.store.execute(action).unwrap();
    world.saved();
}

#[test]
fn settings_go_where_the_version_of_their_plugin_looks() {
    let kinds = [
        ("KeywordItemDistributor", "KID", [4, 1, 0], [5, 0, 0]),
        ("BaseObjectSwapper", "SWAP", [3, 5, 0], [4, 0, 0]),
        ("AnimObjectSwapper", "ANIO", [2, 0, 0], [3, 0, 0]),
        ("CraftingRecipeDistributor", "CRD", [4, 1, 1], [5, 0, 0]),
    ];
    for (name, ending, old, new) in kinds {
        let dll = format!("SKSE/Plugins/po3_{name}.dll");
        let settings = [
            format!("Oak_{ending}.ini"),
            format!("Oak_{ending}_2.ini"),
            format!("_{ending}S of Oak.ini"),
        ];
        // The plugins do not read these in either place.
        let stay = [
            "Oak_DISTR.ini".to_owned(),
            format!("Oak_{ending}_DISTR.ini"),
            format!("Oak{ending}.ini"),
            format!("Ash_{}.ini", ending.to_lowercase()),
            format!("Elm_{ending}.INI"),
            format!("Ash_{ending}.ini.txt"),
        ];
        let deep = format!("Extra/Deep_{ending}.ini");
        let mut world = World::new();
        let all = settings.iter().chain(&stay).chain([&deep]);
        let all: Vec<_> = all.map(|path| (path.as_str(), b"x".as_slice())).collect();
        world.add("Oak", &all);
        let check = |world: &mut World, moves: bool, what: &str| {
            let files = listed(world);
            for path in &settings {
                let inside = format!("{name}/{path}");
                assert_eq!(files.contains_key(&inside), moves, "{inside}, {what}");
                assert_eq!(files.contains_key(path), !moves, "{path}, {what}");
            }
            let mut stay = stay.iter().chain([&deep]);
            assert!(stay.all(|path| files.contains_key(path)), "{name}, {what}");
        };
        check(&mut world, false, "no DLL");
        world.add("Old", &[(&dll, &fixture_of(old))]);
        check(&mut world, false, "old version");
        world.add("New", &[(&dll, &fixture_of(new))]);
        check(&mut world, true, "new version");
        world.rows[2].enabled = false;
        world.save();
        check(&mut world, false, "new version is off");
        world.rows[2].enabled = true;
        world.add("Broken", &[(&dll, &fixture_of(new)[..600])]);
        check(&mut world, false, "version cannot be read");
        // The mod that somebody chose for the DLL counts, not the last one.
        let id = world.rows[2].variant_id.clone();
        choose(&mut world, &dll.to_lowercase(), &id);
        check(&mut world, true, "chosen version");
    }
}

#[test]
fn both_places_of_a_settings_file_are_one_file() {
    let mut world = World::new();
    let new = fixture_of([5, 0, 1]);
    world.add("KID", &[(KID, &new)]);
    let inside = "KeywordItemDistributor/Oak_KID.ini";
    let lower = "keyworditemdistributor/OAK_kid.ini";
    world.add("Top", &[("Oak_KID.ini", b"top")]);
    world.add("Folder", &[(lower, b"folder")]);
    let files = listed(&mut world);
    assert_eq!((files.len(), &*files[lower]), (2, "Folder"));
    world.rows.swap(1, 2);
    world.save();
    let analysis = world.analysis();
    let file = analysis.files.iter().find(|f| f.path == inside).unwrap();
    assert_eq!((file.providers.len(), &*file.reason), (2, "priority"));
    assert_eq!(file.also.as_deref(), Some("oak_kid.ini"));

    // In one mod, the file in the folder is the one for this version.
    world.add("Both", &[(inside, b"mine"), ("Oak_KID.ini", b"old")]);
    world.choose_game(&GAME);
    world.store.choose_game().unwrap();
    deploy(&mut world, false).unwrap();
    let files = found(&world);
    assert_eq!(files[&format!("Data/{inside}")], "mine");
    assert!(!files.contains_key("Data/Oak_KID.ini"));
}

#[test]
fn a_choice_for_a_settings_file_lasts_through_versions_of_the_plugin() {
    let mut world = World::new();
    world.add("Old", &[(KID, &fixture_of([4, 1, 0]))]);
    world.add("New", &[(KID, &fixture_of([5, 0, 1]))]);
    let oak = world.add("Oak", &[("Oak_KID.ini", b"oak")]);
    let ash = world.add("Ash", &[("Oak_KID.ini", b"ash")]);
    let elm = world.add("Elm", &[("KeywordItemDistributor/Oak_KID.ini", b"elm")]);
    let (top, inside) = ("Oak_KID.ini", "KeywordItemDistributor/Oak_KID.ini");
    let version = |world: &mut World, new: bool| {
        world.rows[1].enabled = new;
        world.save();
        listed(world)
    };
    let saved = |world: &World| {
        let policy = priority::read(&world.store.0, "default").unwrap();
        policy.overrides.into_iter().collect::<Vec<_>>()
    };

    // Made for the old place, as all of them were before.
    version(&mut world, false);
    choose(&mut world, "oak_kid.ini", &oak);
    assert_eq!(listed(&mut world)[top], "Oak");
    let files = version(&mut world, true);
    assert_eq!((files.len(), &*files[inside]), (2, "Oak"));

    // Made on the page, which shows the new place.
    let key = inside.to_lowercase();
    choose(&mut world, &key, &ash);
    assert_eq!(saved(&world), [("oak_kid.ini".to_owned(), ash.clone())]);
    assert_eq!(listed(&mut world)[inside], "Ash");
    let files = version(&mut world, false);
    assert_eq!((&*files[top], &*files[inside]), ("Ash", "Elm"));

    // A mod that only has the new place keeps its choice there.
    version(&mut world, true);
    choose(&mut world, &key, &elm);
    assert_eq!(saved(&world), [(key.clone(), elm)]);
    assert_eq!(listed(&mut world)[inside], "Elm");
    let files = version(&mut world, false);
    assert_eq!((&*files[top], &*files[inside]), ("Ash", "Elm"));

    // Before, both files could have a choice. Now the one for the new place counts.
    let db = &world.store.0;
    let sql = "INSERT INTO file_winners(profile_id,path_key,variant_id) VALUES('default',?1,?2)";
    db.execute(sql, ["oak_kid.ini", &oak]).unwrap();
    assert_eq!(version(&mut world, false)[top], "Oak");
    assert_eq!(version(&mut world, true)[inside], "Elm");
}

#[test]
fn settings_move_with_the_version_and_leave_nothing_behind() {
    let mut world = World::new();
    world.choose_game(&GAME);
    // Somebody put this one there, and gets it back whenever the file of the mod is elsewhere.
    fs::write(root(&world).join("Data/Oak_KID.ini"), "own").unwrap();
    let before = found(&world);
    world.store.choose_game().unwrap();
    world.add("Old", &[(KID, &fixture_of([4, 1, 0]))]);
    world.add("New", &[(KID, &fixture_of([5, 0, 1]))]);
    let settings: [(&str, &[u8]); 2] = [("Oak_KID.ini", b"oak"), ("Ash_KID.ini", b"ash")];
    world.add("Settings", &settings);
    for new in [false, true, false, true] {
        world.rows[1].enabled = new;
        world.save();
        let state = deploy(&mut world, false).unwrap();
        assert_eq!((state.managed, state.outdated), (3, false));
        let mut expected = before.clone();
        let folder = if new { FOLDER } else { "Data" };
        for (name, bytes) in settings {
            let text = String::from_utf8_lossy(bytes).into_owned();
            expected.insert(format!("{folder}/{name}"), text);
        }
        let mut files = found(&world);
        assert!(files.remove(&format!("Data/{KID}")).is_some());
        assert_eq!(files, expected);
        assert_eq!(root(&world).join(FOLDER).exists(), new);
    }
    deploy(&mut world, true).unwrap();
    assert_eq!(found(&world), before);
    assert!(!root(&world).join(FOLDER).exists());
    assert!(!root(&world).join("Data/SKSE").exists());
}

#[test]
fn a_deployment_of_an_older_atrium_has_to_be_done_again() {
    for game in [true, false] {
        let mut world = World::new();
        world.choose_game(&GAME);
        let (folder, data) = if game {
            world.store.choose_game().unwrap();
            (root(&world), "Data/")
        } else {
            let test = world.dir.path().join("Test");
            fs::create_dir(&test).unwrap();
            world.store.choose_target(&test).unwrap();
            (test, "")
        };
        world.add("KID", &[(KID, &fixture_of([5, 0, 1]))]);
        let stay = ["Oak_KID_DISTR.ini", "ash_kid.ini"].map(|path| (path, b"x".as_slice()));
        world.add(
            "Oak",
            &[&[("Oak_KID.ini", b"oak".as_slice())], &stay[..]].concat(),
        );
        assert!(!deploy(&mut world, false).unwrap().outdated);
        let level = |world: &mut World| {
            let target = Some(world.target());
            let state = world.store.launcher(target, LaunchAction::Status {}, None);
            let mut checks = state.unwrap().checks.into_iter();
            checks.find(|c| c.label == "Deployment").unwrap().level
        };
        assert_eq!(level(&mut world), "ok");

        // It put the file at the top of Data and made no folder.
        let top = folder.join(format!("{data}Oak_KID.ini"));
        let inside = folder.join(format!("{data}KeywordItemDistributor/Oak_KID.ini"));
        fs::rename(&inside, &top).unwrap();
        fs::remove_dir(inside.parent().unwrap()).unwrap();
        let sql =
            "UPDATE managed_files SET path=?1||'Oak_KID.ini',path_key=lower(?1)||'oak_kid.ini'
            WHERE path LIKE '%/Oak_KID.ini'";
        assert_eq!(world.store.0.execute(sql, [data]).unwrap(), 1);
        let sql = "DELETE FROM created_dirs WHERE path LIKE '%KeywordItemDistributor'";
        assert_eq!(world.store.0.execute(sql, []).unwrap(), 1);

        assert!(world.store.deployment_state().unwrap().outdated);
        let expected = if game { "blocked" } else { "warning" };
        assert_eq!(level(&mut world), expected);
        assert!(!deploy(&mut world, false).unwrap().outdated);
        assert!(inside.exists() && !top.exists());
        assert_eq!(level(&mut world), "ok");
        assert!(!deploy(&mut world, true).unwrap().outdated);
        assert!(!inside.parent().unwrap().exists());
    }
}

const TUNED: &str = "Data/SKSE/Plugins/hcInteraction.ini";
/// Two mods with settings, and the second profile, which has the same mods.
fn tuned() -> (World, Target) {
    let mut world = World::new();
    world.choose_game(&GAME);
    world.store.choose_game().unwrap();
    let files: [(&str, &[u8]); 3] = [
        ("SKSE/Plugins/hcInteraction.ini", b"depth=1"),
        ("SKSE/Plugins/hcInteraction.dll", b"code"),
        ("MCM/Settings/Oak.ini", b"oak=1"),
    ];
    world.add("Interaction", &files);
    world.add("Stone", &[("textures/stone.dds", b"granite")]);
    let copy = Action::Create {
        name: "Other".into(),
        source: Some(world.target()),
    };
    let id = world.store.execute(copy).unwrap().selected_id.unwrap();
    (world, Target { id, revision: 1 })
}
fn deploy_to(world: &mut World, target: Option<&Target>) {
    let plan = world
        .store
        .preview_deployment(target.cloned(), |_| true)
        .unwrap();
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    world.store.apply_deployment(&plan.id, |_| true).unwrap();
}

/// Atrium writes folders there before each start, and the tools when they start or close.
#[test]
fn the_settings_of_tools_are_no_question_at_the_next_deployment() {
    for path in [
        "Data/CalienteTools/BodySlide/Config.xml",
        "Data/Nemesis_Engine/nemesis.ini",
    ] {
        let (mut world, other) = tuned();
        world.add("Tool", &[(&path[5..], b"old")]);
        let target = Some(world.target());
        deploy_to(&mut world, target.as_ref());
        fs::write(root(&world).join(path), "new").unwrap();
        deploy_to(&mut world, target.as_ref());
        assert_eq!(found(&world)[path], "new");
        // The other profile does not have this mod.
        deploy_to(&mut world, Some(&other));
        assert!(!found(&world).contains_key(path));
        deploy_to(&mut world, target.as_ref());
        assert_eq!(found(&world)[path], "new");
    }
}

#[test]
fn settings_that_change_in_the_game_stay_with_their_profile() {
    let (mut world, other) = tuned();
    let clean = {
        let mut clean = World::new();
        clean.choose_game(&GAME);
        found(&clean)
    };
    let write = |world: &World, path: &str, text: &str| {
        fs::write(root(world).join(path), text).unwrap();
    };
    let read = |world: &World| found(world).remove(TUNED).unwrap_or_default();
    let mine = |world: &World| Some(world.target());
    let target = mine(&world);
    deploy_to(&mut world, target.as_ref());
    write(&world, TUNED, "depth=2");
    write(&world, "Data/MCM/Settings/Oak.ini", "oak=2");

    // Another deployment, and one more change.
    deploy_to(&mut world, target.as_ref());
    assert_eq!(read(&world), "depth=2");
    write(&world, TUNED, "depth=3");

    // The other profile has the file of the mod, and settings of its own later.
    deploy_to(&mut world, Some(&other));
    assert_eq!(read(&world), "depth=1");
    assert_eq!(found(&world)["Data/MCM/Settings/Oak.ini"], "oak=1");
    write(&world, TUNED, "depth=9");
    deploy_to(&mut world, target.as_ref());
    assert_eq!(read(&world), "depth=3");
    assert_eq!(found(&world)["Data/MCM/Settings/Oak.ini"], "oak=2");
    deploy_to(&mut world, Some(&other));
    assert_eq!(read(&world), "depth=9");

    // A purge leaves nothing, not even what changed right before it.
    write(&world, TUNED, "depth=10");
    deploy_to(&mut world, None);
    assert_eq!(found(&world), clean);
    deploy_to(&mut world, Some(&other));
    assert_eq!(read(&world), "depth=10");
    deploy_to(&mut world, target.as_ref());

    // A new version of the mod, and the mod being off for a while.
    let new: [(&str, &[u8]); 2] = [
        ("SKSE/Plugins/hcInteraction.ini", b"depth=1.5"),
        ("MCM/Settings/Oak.ini", b"oak=1"),
    ];
    let zip = world.zip("New", &new);
    let details = World::details("Interaction", "2");
    let new = world.store.import_zip(&zip, details, |_| true).unwrap();
    world.rows[0].variant_id = new.variant_id;
    world.save();
    let target = mine(&world);
    deploy_to(&mut world, target.as_ref());
    assert_eq!(read(&world), "depth=3");
    for on in [false, true] {
        world.rows[0].enabled = on;
        world.save();
        let target = mine(&world);
        deploy_to(&mut world, target.as_ref());
        assert_eq!(read(&world), if on { "depth=3" } else { "" });
    }

    // Deleting the file is the way back, and so is writing what the mod has.
    let target = mine(&world);
    fs::remove_file(root(&world).join(TUNED)).unwrap();
    deploy_to(&mut world, target.as_ref());
    assert_eq!(read(&world), "depth=1.5");
    let rows = |world: &World| {
        let sql = "SELECT COUNT(*) FROM kept_settings WHERE profile_id='default'";
        let count = world.store.0.query_row(sql, [], |r| r.get::<_, i64>(0));
        count.unwrap()
    };
    assert_eq!(rows(&world), 1);
    write(&world, "Data/MCM/Settings/Oak.ini", "oak=1");
    deploy_to(&mut world, target.as_ref());
    assert_eq!(rows(&world), 0);

    deploy_to(&mut world, None);
    assert_eq!(found(&world), clean);
    let delete = Action::Delete { target: other };
    world.store.execute(delete).unwrap();
    let sql = "SELECT 1 FROM kept_settings";
    assert!(!world.store.0.prepare(sql).unwrap().exists([]).unwrap());
}

#[test]
fn settings_outlast_a_file_of_the_user_and_a_lost_copy() {
    let (mut world, _) = tuned();
    let file = root(&world).join(TUNED);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "own").unwrap();
    let target = Some(world.target());
    deploy_to(&mut world, target.as_ref());
    // The same as before Atrium, so a purge has nothing to move there.
    fs::write(&file, "own").unwrap();
    deploy_to(&mut world, None);
    assert_eq!(fs::read(&file).unwrap(), b"own");
    fs::write(&file, "own, later").unwrap();
    deploy_to(&mut world, target.as_ref());
    assert_eq!(fs::read(&file).unwrap(), b"own");
    deploy_to(&mut world, None);
    assert_eq!(fs::read(&file).unwrap(), b"own, later");

    // Without the copy, the file of the mod is better than none.
    for copy in fs::read_dir(world.store.1.join("backups")).unwrap() {
        let copy = copy.unwrap().path();
        if fs::read(&copy).unwrap() == b"own" {
            fs::write(copy, "damaged").unwrap();
        }
    }
    deploy_to(&mut world, target.as_ref());
    assert_eq!(fs::read(&file).unwrap(), b"depth=1");
    deploy_to(&mut world, None);
    assert_eq!(fs::read(&file).unwrap(), b"own, later");
}

#[test]
fn a_mod_made_of_changed_settings_counts_from_then_on() {
    let (mut world, _) = tuned();
    let target = Some(world.target());
    deploy_to(&mut world, target.as_ref());
    let file = root(&world).join(TUNED);
    for text in ["depth=2", "depth=3"] {
        fs::write(&file, text).unwrap();
        deploy_to(&mut world, target.as_ref());
    }
    // As `capture` leaves it.
    fs::write(&file, "depth=4").unwrap();
    let new = [("SKSE/Plugins/hcInteraction.ini", b"depth=4".as_slice())];
    world.add("Made", &new);
    let sql = "UPDATE managed_files SET digest=(SELECT digest FROM variant_files f JOIN variants v
        ON v.id=f.variant_id WHERE v.name='Made') WHERE path=?1";
    assert_eq!(world.store.0.execute(sql, [TUNED]).unwrap(), 1);
    let target = Some(world.target());
    deploy_to(&mut world, target.as_ref());
    assert_eq!(fs::read(&file).unwrap(), b"depth=4");
}

#[test]
fn anything_else_that_changed_is_a_question() {
    let mut world = World::new();
    world.choose_game(&GAME);
    world.store.choose_game().unwrap();
    let paths = [
        "SKSE/Plugins/oak.dll",
        "meshes/oak.txt",
        "Interface/oak.ini",
    ];
    world.add("Oak", &paths.map(|path| (path, b"oak".as_slice())));
    let target = Some(world.target());
    deploy_to(&mut world, target.as_ref());
    for path in paths {
        fs::write(root(&world).join("Data").join(path), "changed").unwrap();
    }
    for target in [target, None] {
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        let asked = plan.blockers.iter().filter(|b| b.code == "EXTERNAL_CHANGE");
        assert_eq!(asked.count(), 3);
    }
}

/// Somebody deletes a file of a mod, wants it back, and stops that. Then something writes the file.
#[test]
fn a_deleted_file_can_be_written_again_before_it_is_back() {
    let mut world = World::new();
    world.choose_game(&GAME);
    world.store.choose_game().unwrap();
    world.add("Oak", &[("meshes/oak.nif", b"oak")]);
    let target = Some(world.target());
    deploy_to(&mut world, target.as_ref());
    let file = root(&world).join("Data/meshes/oak.nif");
    fs::remove_file(&file).unwrap();
    let plan = world.store.preview_deployment(target.clone(), |_| true);
    let settled = plan.map(|plan| {
        let store = &mut world.store;
        store.resolve_deployment(&plan.id, None, Resolution::Reclaim, |_| true)
    });
    settled.unwrap().unwrap();
    fs::write(&file, "written").unwrap();
    for target in [None, target] {
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 1);
        assert_eq!(plan.blockers[0].code, "EXTERNAL_CHANGE");
    }
}

/// Stops at every step, as if Atrium was killed there or only this step failed.
#[test]
fn no_stop_loses_settings() {
    use crate::journal::probe::{PROBE, SKIP_FLUSH};
    use std::{cell::Cell, io, rc::Rc};
    SKIP_FLUSH.set(true);
    let (mut world, other) = tuned();
    let mine = world.target();
    let file = root(&world).join(TUNED);
    let path = world.dir.path().join("local.db");
    let mut stops = 0;
    for dead in [true, false] {
        // The same profile once more, the other one, and a purge.
        for next in [Some(&mine), Some(&other), None] {
            for step in 0.. {
                deploy_to(&mut world, Some(&mine));
                let text = format!("depth={step} {dead} {next:?}");
                fs::write(&file, &text).unwrap();
                let count = Rc::new(Cell::new(0));
                let steps = count.clone();
                let plan = world.store.preview_deployment(next.cloned(), |_| true);
                PROBE.set(Some(Box::new(move |_| {
                    let now = steps.replace(steps.get() + 1);
                    match now == step || dead && now > step {
                        true => Err(io::Error::other("stopped")),
                        false => Ok(()),
                    }
                })));
                let result = world.store.apply_deployment(&plan.unwrap().id, |_| true);
                PROBE.set(None);
                world.store = Store::open(&path).unwrap();
                let state = world.store.deployment_state().unwrap();
                if let Some(recovery) = state.recovery {
                    let done = world.store.recover_deployment(&recovery.id, |_| true);
                    done.unwrap();
                }
                if result.is_err() {
                    assert_eq!(fs::read_to_string(&file).unwrap(), text, "step {step}");
                    stops += 1;
                }
                deploy_to(&mut world, next);
                deploy_to(&mut world, None);
                deploy_to(&mut world, Some(&mine));
                assert_eq!(fs::read_to_string(&file).unwrap(), text, "step {step}");
                if count.get() <= step {
                    assert!(result.is_ok());
                    break;
                }
            }
        }
    }
    assert!(stops > 60, "{stops}");
}
