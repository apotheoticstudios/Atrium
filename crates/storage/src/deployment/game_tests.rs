//! A made-up Skyrim as the target of deployments.
use super::*;
use crate::{
    plugins::tests::{plugin, World},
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
