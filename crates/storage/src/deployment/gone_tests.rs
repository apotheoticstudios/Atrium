//! What is left in the game of a mod that is off or deleted. Each test compares two worlds: one that
//! had the mod, and one that never did.
use super::*;
use crate::{
    journal::probe::{PROBE, SKIP_FLUSH},
    plugins::tests::{plugin, World},
    runs::Places,
    Row,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io, thread,
};

/// By lowercase path, since Windows does not tell the spellings apart. Folders have no contents.
type Files = BTreeMap<String, Option<String>>;
/// The game, what Skyrim reads in Documents and AppData, and what Atrium takes for its own.
type State = (Files, Files, Vec<[String; 3]>);

fn root(world: &World) -> PathBuf {
    world.dir.path().join("Skyrim Special Edition")
}
fn walk(folder: &Path, base: &str, found: &mut Files) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries {
        let entry = entry.unwrap();
        let name = format!("{base}{}", entry.file_name().to_str().unwrap()).to_lowercase();
        if entry.path().is_dir() {
            walk(&entry.path(), &format!("{name}/"), found);
            found.insert(name + "/", None);
        } else {
            let bytes = fs::read(entry.path()).unwrap();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            found.insert(name, Some(text));
        }
    }
}
/// The folder of the game with everything in it.
fn game(world: &World) -> Files {
    let mut found = Files::new();
    walk(&root(world), "", &mut found);
    found
}
fn everything(world: &mut World) -> State {
    let own = |name: &str| Some(world.dir.path().join(name));
    let places = Places {
        documents: own("Documents"),
        local: own("Local"),
        ..Places::default()
    };
    let target = world.target();
    world.store.hand_over(&target, &places, None).unwrap();
    let mut outside = Files::new();
    walk(&world.dir.path().join("Documents"), "d/", &mut outside);
    walk(&world.dir.path().join("Local"), "l/", &mut outside);
    let sql = "SELECT path_key,digest,COALESCE(original,'') FROM managed_files ORDER BY 1";
    let mut find = world.store.0.prepare(sql).unwrap();
    let rows = find.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]));
    let rows = rows.unwrap().collect::<rusqlite::Result<_>>().unwrap();
    drop(find);
    assert_eq!(world.store.verify(|_| true).unwrap().damaged, []);
    (game(world), outside, rows)
}

const STONE: &str = "Data/textures/stone.dds";
const TREE: &str = "Data/meshes/Ash/Deep/tree.nif";
const TUNED: &str = "Data/SKSE/Plugins/both.ini";

/// A Skyrim with a file that both mods replace and one that only Ash does, and with Birch.
fn birch() -> World {
    let mut world = World::new();
    world.choose_game(&[
        ("SkyrimSE.exe", &crate::launcher::fixture()),
        ("Data/Skyrim.esm", &plugin(1, &[])),
        (STONE, b"stone"),
        ("Data/Interface/own.txt", b"from before"),
        ("d3d11.dll", b"somebody's own"),
    ]);
    fs::create_dir(root(&world).join("Data/Empty")).unwrap();
    let ini = world
        .dir
        .path()
        .join("Documents/My Games/Skyrim Special Edition");
    fs::create_dir_all(&ini).unwrap();
    fs::write(ini.join("SkyrimPrefs.ini"), "[Display]\r\niSize=1\r\n").unwrap();
    world.store.choose_game().unwrap();
    let files: [(&str, &[u8]); 8] = [
        ("textures/stone.dds", b"birch stone"),
        ("meshes/both/tree.nif", b"birch tree"),
        ("Birch.esp", &plugin(0, &["Skyrim.esm"])),
        ("Birch.bsa", b"birch archive"),
        ("Birch.ini", b"[Archive]\r\nbirch=1"),
        ("SKSE/Plugins/both.ini", b"depth=birch"),
        ("SKSE/Plugins/birch.dll", b"birch code"),
        ("Interface/birch.swf", b"birch menu"),
    ];
    world.add("Birch", &files);
    world
}
/// The same with Ash above Birch.
fn ash(version: &str) -> World {
    let mut world = birch();
    add_ash(&mut world, version, &[]);
    world
}
/// Without the files that have one of these in their path.
fn add_ash(world: &mut World, version: &str, without: &[&str]) {
    let text = |what: &str| format!("ash {what} {version}").into_bytes();
    let files: [(&str, &[u8]); 16] = [
        ("Wrapper/Data/Textures/Stone.DDS", &text("stone")),
        ("Wrapper/Data/Meshes/Both/Tree.NIF", &text("tree")),
        ("Wrapper/Data/meshes/Ash/Deep/tree.nif", &text("deep")),
        ("Wrapper/Data/Ash.esp", &plugin(0, &["Skyrim.esm"])),
        ("Wrapper/Data/Ash.bsa", &text("archive")),
        ("Wrapper/Data/Ash.ini", &text("ini")),
        ("Wrapper/Data/SKSE/Plugins/Both.ini", &text("both")),
        ("Wrapper/Data/SKSE/Plugins/ash.ini", &text("settings")),
        ("Wrapper/Data/SKSE/Plugins/ash.log", &text("log")),
        ("Wrapper/Data/SKSE/Plugins/ash.dll", &text("code")),
        ("Wrapper/Data/MCM/Settings/Ash.ini", &text("mcm")),
        ("Wrapper/Data/scripts/ash.pex", &text("script")),
        ("Wrapper/d3d11.dll", &text("enb")),
        ("Wrapper/enbseries.ini", &text("enbseries")),
        ("Wrapper/enbseries/a.fx", &text("shader")),
        ("Wrapper/ash.exe", &text("program")),
    ];
    let files = files.into_iter();
    let files = files.filter(|(path, _)| !without.iter().any(|part| path.contains(part)));
    let zip = world.zip(&format!("Ash-{version}"), &files.collect::<Vec<_>>());
    let details = World::details("Ash", version);
    let id = world.store.import_zip(&zip, details, |_| true);
    world.rows.push(Row {
        variant_id: id.unwrap().variant_id,
        enabled: true,
    });
    world.save();
}

/// Deploys, or purges, and answers every question the way the page does when somebody wants the
/// files of the mods.
fn deploy(world: &mut World, purge: bool) -> Result<DeploymentState> {
    let plan = settled(world, purge);
    world.store.apply_deployment(&plan, |_| true)
}
fn settled(world: &mut World, purge: bool) -> String {
    let target = |world: &World| (!purge).then(|| world.target());
    for _ in 0..5 {
        let to = target(world);
        let plan = world.store.preview_deployment(to, |_| true).unwrap();
        if plan.blockers.is_empty() {
            return plan.id;
        }
        let actions: Vec<_> = plan.blockers.iter().map(|b| b.action.unwrap()).collect();
        let keep = actions.contains(&Resolution::Keep);
        let action = if keep {
            Resolution::Keep
        } else {
            Resolution::Reclaim
        };
        let settle = world
            .store
            .resolve_deployment(&plan.id, None, action, |_| true);
        settle.unwrap();
    }
    panic!("The questions do not end");
}
fn write(world: &World, path: &str, text: &str) {
    fs::write(root(world).join(path), text).unwrap();
}
fn remove(world: &World, path: &str) {
    fs::remove_file(root(world).join(path)).unwrap();
}

/// Presses Launch without the deployment before it. Returns whether Skyrim would start.
fn starts(world: &mut World) -> bool {
    let target = Some(world.target());
    match world.store.game_path(target, false, true) {
        Ok(_) => true,
        Err(failure) => {
            assert_eq!(failure.code, "LAUNCH_BLOCKED");
            let ours = ["Deployment: ", "Recovery: "];
            assert!(
                ours.iter().any(|part| failure.message.contains(part)),
                "{}",
                failure.message
            );
            false
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Off,
    Out,
    Deleted,
    /// With a deployment that somebody stopped, and with one during which Atrium was killed.
    Stopped,
    Killed,
}
const WAYS: [Way; 5] = [Way::Off, Way::Out, Way::Deleted, Way::Stopped, Way::Killed];

/// Takes Ash away and deploys.
fn lose(world: &mut World, way: Way) {
    let id = world.rows[1].variant_id.clone();
    if way == Way::Off {
        world.rows[1].enabled = false;
    } else {
        world.rows.truncate(1);
    }
    world.save();
    if way == Way::Deleted {
        world.store.remove_version(&id).unwrap();
    }
    assert!(!starts(world), "{way:?}");
    if way == Way::Stopped {
        for stop in [1, 5, 20] {
            let plan = settled(world, false);
            let mut calls = 0;
            let stopped = world.store.apply_deployment(&plan, |_| {
                calls += 1;
                calls < stop
            });
            assert_eq!(stopped.unwrap_err().code, "CANCELLED");
            assert!(!starts(world));
        }
    }
    if way == Way::Killed {
        // One move fails, and then Atrium ends while it moves the files.
        for (at, dead) in [(3, false), (8, true)] {
            let plan = settled(world, false);
            let mut moves = 0;
            PROBE.set(Some(Box::new(move |name| {
                moves += usize::from(name == "move");
                match name == "move" && moves == at || dead && moves >= at {
                    true => Err(io::Error::other("killed")),
                    false => Ok(()),
                }
            })));
            let killed = world.store.apply_deployment(&plan, |_| true);
            PROBE.set(None);
            assert!(killed.is_err());
            world.store = Store::open(&world.dir.path().join("local.db")).unwrap();
            let recovery = world.store.deployment_state().unwrap().recovery;
            assert_eq!(recovery.is_some(), dead);
            assert!(!starts(world));
            if let Some(recovery) = recovery {
                world
                    .store
                    .recover_deployment(&recovery.id, |_| true)
                    .unwrap();
                assert!(!starts(world));
            }
        }
    }
    deploy(world, false).unwrap();
    assert!(starts(world), "{way:?}");
}

/// What can happen while Ash is there, and before it goes.
type Story = (&'static str, fn(&mut World));
const STORIES: [Story; 11] = [
    ("nothing", |_| ()),
    ("the game saved settings", |world| {
        write(world, TUNED, "depth=changed");
        write(world, "Data/SKSE/Plugins/ash.ini", "changed");
        write(world, "Data/SKSE/Plugins/ash.log", "changed");
        write(world, "Data/MCM/Settings/Ash.ini", "changed");
    }),
    ("the game saved settings before another deploy", |world| {
        write(world, TUNED, "depth=changed");
        deploy(world, false).unwrap();
        write(world, TUNED, "depth=changed again");
        deploy(world, false).unwrap();
    }),
    ("files changed", |world| {
        for path in [STONE, TREE, "enbseries.ini", "d3d11.dll", "Data/Ash.esp"] {
            write(world, path, "changed");
        }
    }),
    ("files changed and went back to the mod", |world| {
        for path in [STONE, TREE, "enbseries.ini", "d3d11.dll", "Data/Ash.esp"] {
            write(world, path, "changed");
        }
        deploy(world, false).unwrap();
    }),
    ("files were deleted", |world| {
        for path in [STONE, TREE, TUNED, "d3d11.dll"] {
            remove(world, path);
        }
    }),
    ("deleted files were put back", |world| {
        for path in [STONE, TREE, TUNED, "d3d11.dll"] {
            remove(world, path);
        }
        deploy(world, false).unwrap();
    }),
    (
        "a purge left changed files, and a deploy took them",
        |world| {
            for path in [STONE, TREE, "d3d11.dll"] {
                write(world, path, "changed");
            }
            deploy(world, true).unwrap();
            deploy(world, false).unwrap();
        },
    ),
    ("a purge came after files were deleted", |world| {
        for path in [STONE, TREE, "d3d11.dll"] {
            remove(world, path);
        }
        deploy(world, true).unwrap();
        deploy(world, false).unwrap();
    }),
    ("a purge left changed files", |world| {
        for path in [STONE, TREE, "d3d11.dll", "Data/Ash.esp"] {
            write(world, path, "changed");
        }
        deploy(world, true).unwrap();
    }),
    ("a purge was the last after files were deleted", |world| {
        for path in [STONE, TREE, "d3d11.dll"] {
            remove(world, path);
        }
        deploy(world, true).unwrap();
    }),
];

/// What differs from a world that never had the mod.
fn compare(what: &str, found: &State, expected: &State) -> Vec<String> {
    let mut wrong = BTreeSet::new();
    for (found, expected) in [(&found.0, &expected.0), (&found.1, &expected.1)] {
        for path in found.keys().chain(expected.keys()) {
            let [found, expected] = [found, expected].map(|files| files.get(path));
            if found != expected {
                wrong.insert(format!("{what}: {path} is {found:?}, not {expected:?}"));
            }
        }
    }
    if found.2 != expected.2 {
        wrong.insert(format!("{what}: other files are managed"));
    }
    wrong.into_iter().collect()
}

#[test]
fn a_mod_that_is_gone_leaves_nothing_in_the_game() {
    let mut never = birch();
    deploy(&mut never, false).unwrap();
    let expected = &everything(&mut never);
    let live = |(story, happen): Story, way: Way| {
        SKIP_FLUSH.set(true);
        let mut world = ash("1");
        deploy(&mut world, false).unwrap();
        // Skyrim ran with it.
        everything(&mut world);
        happen(&mut world);
        lose(&mut world, way);
        compare(
            &format!("{way:?}, {story}"),
            &everything(&mut world),
            expected,
        )
    };
    // A deployment that stops takes the longest, and does the same after each story.
    let ways = |at: usize| WAYS.into_iter().take(if at % 3 == 0 { 5 } else { 3 });
    let wrong: Vec<_> = thread::scope(|scope| {
        let all = STORIES.into_iter().enumerate().map(|(at, story)| {
            scope.spawn(move || {
                ways(at)
                    .flat_map(|way| live(story, way))
                    .collect::<Vec<_>>()
            })
        });
        let all: Vec<_> = all.collect();
        all.into_iter()
            .flat_map(|story| story.join().unwrap())
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn another_version_leaves_nothing_of_the_one_before() {
    SKIP_FLUSH.set(true);
    let mut second = birch();
    let without = ["ash.log", "enbseries/a.fx", "Deep"];
    add_ash(&mut second, "2", &without);
    deploy(&mut second, false).unwrap();
    let expected = everything(&mut second);
    for (story, happen) in STORIES {
        let mut world = ash("1");
        deploy(&mut world, false).unwrap();
        happen(&mut world);
        // Settings stay with the mod, whatever version it has.
        for path in [
            TUNED,
            "Data/SKSE/Plugins/ash.ini",
            "Data/MCM/Settings/Ash.ini",
        ] {
            if root(&world).join(path).exists() {
                remove(&world, path);
            }
        }
        world.rows.pop();
        add_ash(&mut world, "2", &without);
        deploy(&mut world, false).unwrap();
        let wrong = compare(story, &everything(&mut world), &expected);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}

#[test]
fn each_mod_has_its_own_settings() {
    let mut world = birch();
    let read = |world: &World| fs::read_to_string(root(world).join(TUNED)).unwrap();
    deploy(&mut world, false).unwrap();
    write(&world, TUNED, "depth=birch changed");
    add_ash(&mut world, "1", &[]);
    deploy(&mut world, false).unwrap();
    assert_eq!(read(&world), "ash both 1");
    write(&world, TUNED, "depth=ash changed");
    for on in [false, true, false] {
        world.rows[1].enabled = on;
        world.save();
        deploy(&mut world, false).unwrap();
        let expected = if on {
            "depth=ash changed"
        } else {
            "depth=birch changed"
        };
        assert_eq!(read(&world), expected);
    }
}

/// Before each file had a mod, the profile had one for each path.
#[test]
fn settings_of_an_older_atrium_go_to_the_mod_that_has_the_file() {
    let mut world = ash("1");
    let read = |world: &World| fs::read_to_string(root(world).join(TUNED)).unwrap();
    deploy(&mut world, false).unwrap();
    write(&world, TUNED, "depth=changed");
    deploy(&mut world, false).unwrap();
    let sql = "DELETE FROM kept_settings WHERE profile_id='';
        UPDATE kept_settings SET path_key=substr(path_key,1,instr(path_key,'|')-1)";
    world.store.0.execute_batch(sql).unwrap();
    for _ in 0..2 {
        deploy(&mut world, false).unwrap();
        assert_eq!(read(&world), "depth=changed");
    }
    write(&world, TUNED, "depth=changed again");
    lose(&mut world, Way::Off);
    assert_eq!(read(&world), "depth=birch");
    world.rows[1].enabled = true;
    world.save();
    deploy(&mut world, false).unwrap();
    assert_eq!(read(&world), "depth=changed again");
}

/// It did so with changed files of mods that were off or deleted, and took that for up to date.
#[test]
fn skyrim_does_not_start_with_what_an_older_atrium_left() {
    let mut never = birch();
    deploy(&mut never, false).unwrap();
    let mut world = ash("1");
    deploy(&mut world, false).unwrap();
    let sql = "INSERT INTO releases(identity,path_key,path,original)
        SELECT identity,path_key,path,original FROM managed_files,deployment WHERE path=?1";
    for path in [STONE, "Data/Ash.esp", "d3d11.dll"] {
        world.store.0.execute(sql, [path]).unwrap();
    }
    let sql = "CREATE TEMP TABLE left_there AS SELECT * FROM releases; DELETE FROM releases";
    world.store.0.execute_batch(sql).unwrap();
    lose(&mut world, Way::Off);
    let sql = "INSERT INTO releases SELECT * FROM left_there";
    world.store.0.execute_batch(sql).unwrap();
    for path in [STONE, "Data/Ash.esp", "d3d11.dll"] {
        write(&world, path, "changed");
    }
    assert!(!starts(&mut world));
    deploy(&mut world, false).unwrap();
    assert!(starts(&mut world));
    let wrong = compare("left", &everything(&mut world), &everything(&mut never));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Nothing can take the place of the changed file then, so it does not stay in the game quietly.
#[test]
fn skyrim_does_not_start_if_the_original_is_lost() {
    let mut world = ash("1");
    deploy(&mut world, false).unwrap();
    write(&world, "d3d11.dll", "changed");
    let sql = "SELECT original FROM managed_files WHERE path_key='d3d11.dll'";
    let original: String = world.store.0.query_row(sql, [], |r| r.get(0)).unwrap();
    fs::remove_file(world.store.1.join("backups").join(original)).unwrap();
    world.rows[1].enabled = false;
    world.save();
    let target = |world: &World| Some(world.target());
    let to = target(&world);
    let plan = world.store.preview_deployment(to, |_| true).unwrap();
    let settled = world
        .store
        .resolve_deployment(&plan.id, None, Resolution::Reclaim, |_| true);
    settled.unwrap();
    let to = target(&world);
    let plan = world.store.preview_deployment(to, |_| true).unwrap();
    let codes: Vec<_> = plan.blockers.iter().map(|b| &*b.code).collect();
    assert_eq!(codes, ["BACKUP_MISSING"]);
    assert!(!starts(&mut world));
    // Steam puts the files of the game back.
    write(&world, "d3d11.dll", "somebody's own");
    deploy(&mut world, false).unwrap();
    assert!(starts(&mut world));
}
