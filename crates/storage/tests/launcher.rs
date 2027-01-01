use atrium_storage::{
    launcher::LaunchAction as A, profile_data::Group, Action, Metadata, Row, Store, Target,
};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};
use tempfile::tempdir;
use zip::{write::SimpleFileOptions, ZipWriter};

fn default_profile(revision: i64) -> Option<Target> {
    Some(Target {
        id: "default".into(),
        revision,
    })
}

fn mod_profile(root: &Path, store: &mut Store) {
    let path = root.join("Meadow.zip");
    let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
    zip.start_file("Data/textures/meadow.dds", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"MEADOW").unwrap();
    zip.finish().unwrap();
    let variant_id = store
        .import_zip(
            &path,
            Metadata {
                name: "Meadow".into(),
                version: "1.0".into(),
                author: String::new(),
                category: String::new(),
            },
            |_| true,
        )
        .unwrap()
        .variant_id;
    store
        .execute(Action::Save {
            target: default_profile(1).unwrap(),
            rows: vec![Row {
                variant_id,
                enabled: true,
            }],
            policy: None,
        })
        .unwrap();
}

#[test]
fn demo_checks_are_read_only_and_binding_is_separate_from_apply() {
    let temp = tempdir().unwrap();
    let db = temp.path().join("local.db");
    let mut store = Store::open(&db).unwrap();
    mod_profile(temp.path(), &mut store);
    let state = store
        .launcher(default_profile(2), A::Demo {}, None)
        .unwrap();
    let game = state.game.unwrap();
    assert!(game.valid && game.source == "demo");
    let folder = Path::new(&game.folder).join("Data");
    assert!(store.deployment_state().unwrap().folder.is_none());
    let checked = store
        .launcher(default_profile(2), A::Check {}, None)
        .unwrap();
    assert!(checked.report.unwrap().contains("1 winning file"));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    store
        .launcher(default_profile(2), A::BindDemo {}, None)
        .unwrap();
    let file = folder.join("textures/meadow.dds");
    let p = store
        .preview_deployment(default_profile(2), |_| true)
        .unwrap();
    assert!(!file.exists());
    store.apply_deployment(&p.id, |_| true).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"MEADOW");
    drop(store);
    let mut again = Store::open(&db).unwrap();
    let checked = again
        .launcher(default_profile(2), A::Check {}, None)
        .unwrap();
    assert!(checked
        .checks
        .iter()
        .any(|c| c.detail.contains("1 unchanged")));
    let away = temp.path().join("away");
    fs::rename(&folder, &away).unwrap();
    let moved = again
        .launcher(default_profile(2), A::Status {}, None)
        .unwrap();
    assert!(moved
        .checks
        .iter()
        .any(|c| c.label == "Deployment" && c.level == "blocked"));
    fs::rename(&away, &folder).unwrap();
    again
        .launcher(default_profile(2), A::Forget {}, None)
        .unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"MEADOW");
    assert!(again.deployment_state().unwrap().deployed.is_some());
    let p = again.preview_deployment(None, |_| true).unwrap();
    again.apply_deployment(&p.id, |_| true).unwrap();
    assert!(!file.exists());
}

#[test]
fn choosing_a_real_layout_never_allows_demo_binding_or_export_into_game() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("Skyrim");
    fs::create_dir_all(root.join("Data")).unwrap();
    let mut store = Store::open(&tmp.path().join("local.db")).unwrap();
    assert_eq!(
        store
            .launcher(default_profile(1), A::Choose {}, Some(&root))
            .unwrap_err()
            .code,
        "INVALID_GAME"
    );
    fs::write(root.join("SkyrimSE.exe"), b"not executable").unwrap();
    fs::write(root.join("Data/Skyrim.esm"), b"marker").unwrap();
    let state = store
        .launcher(default_profile(1), A::Choose {}, Some(&root))
        .unwrap();
    assert!(state.game.unwrap().runtime.is_none());
    assert!(state
        .checks
        .iter()
        .any(|c| c.level == "blocked" && c.label == "Runtime"));
    assert!(store
        .launcher(default_profile(1), A::BindDemo {}, None)
        .is_err());
    assert_eq!(
        store
            .launcher(
                default_profile(1),
                A::Export {
                    group: Group::Output
                },
                Some(&root.join("Data"))
            )
            .unwrap_err()
            .code,
        "PROTECTED_FOLDER"
    );
    assert_eq!(fs::read_dir(root.join("Data")).unwrap().count(), 1);
    fs::remove_file(root.join("Data/Skyrim.esm")).unwrap();
    assert!(
        !store
            .launcher(default_profile(1), A::Status {}, None)
            .unwrap()
            .game
            .unwrap()
            .valid
    );
}

#[test]
fn stale_profile_fails_before_import_and_clones_do_not_share_saves() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("incoming");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("test.ess"), b"player").unwrap();
    let mut store = Store::open(&tmp.path().join("local.db")).unwrap();
    assert_eq!(
        store
            .launcher(
                default_profile(9),
                A::Import {
                    group: Group::Saves
                },
                Some(&root)
            )
            .unwrap_err()
            .code,
        "STALE_PROFILE"
    );
    let state = store
        .launcher(
            default_profile(1),
            A::Import {
                group: Group::Saves,
            },
            Some(&root),
        )
        .unwrap();
    let first = state.data.unwrap();
    assert_eq!(
        first
            .groups
            .iter()
            .find(|g| g.group == Group::Saves)
            .unwrap()
            .files,
        1
    );
    let clone = store
        .execute(Action::Create {
            name: "Other".into(),
            source: default_profile(1),
        })
        .unwrap()
        .selected_id
        .unwrap();
    let second = store
        .launcher(
            Some(Target {
                id: clone,
                revision: 1,
            }),
            A::Status {},
            None,
        )
        .unwrap()
        .data
        .unwrap();
    assert_ne!(first.folder, second.folder);
    assert!(second.groups.iter().all(|g| g.files == 0));
    assert_eq!(fs::read(root.join("test.ess")).unwrap(), b"player");
}

#[test]
fn tool_registration_is_idempotent_never_executes_and_removal_keeps_the_file() {
    let temp = tempdir().unwrap();
    let db = temp.path().join("local.db");
    let mut store = Store::open(&db).unwrap();
    let exe = temp.path().join("Loot.exe");
    fs::write(&exe, b"test only").unwrap();
    for _ in 0..2 {
        store.launcher(None, A::AddTool {}, Some(&exe)).unwrap();
    }
    let mut state = Store::open(&db)
        .unwrap()
        .launcher(None, A::Status {}, None)
        .unwrap();
    assert_eq!(state.tools.len(), 1);
    let tool = state.tools.pop().unwrap();
    let start = store.tool_start(None, &tool.id);
    if cfg!(windows) {
        let path = start.unwrap().program;
        assert_eq!(tool.status, "ready");
        assert_eq!(path.canonicalize().unwrap(), exe.canonicalize().unwrap());
        assert_eq!(path.to_str().unwrap(), tool.path);
        assert!(!tool.path.starts_with(r"\\?\"));
    } else {
        assert_eq!(tool.status, "unsupported");
        assert_eq!(start.unwrap_err().code, "TOOL_UNAVAILABLE");
    }
    assert!(store.tool_start(None, exe.to_str().unwrap()).is_err());
    let state = store
        .launcher(None, A::RemoveTool { id: tool.id }, None)
        .unwrap();
    assert!(state.tools.is_empty());
    assert_eq!(fs::read(&exe).unwrap(), b"test only");
}

#[test]
fn no_webview_action_accepts_a_path_or_command_line() {
    for s in [
        r#"{"type":"choose","path":"/tmp"}"#,
        r#"{"type":"addTool","path":"/tmp"}"#,
        r#"{"type":"addTool","arguments":"--unsafe"}"#,
        r#"{"type":"runTool","id":"abc","args":["--unsafe"]}"#,
        r#"{"type":"runTool","id":"abc","arguments":"--unsafe"}"#,
        r#"{"type":"renameTool","id":"abc","name":"LOOT","path":"/tmp"}"#,
        r#"{"type":"setArguments","id":"abc","arguments":"","path":"/tmp"}"#,
        r#"{"type":"setArguments","path":"/tmp","arguments":""}"#,
        r#"{"type":"runGame","skse":true,"arguments":"--unsafe"}"#,
        r#"{"type":"runGame","skse":true,"path":"/tmp"}"#,
        r#"{"type":"runGame","skse":true,"screen":"--unsafe"}"#,
        r#"{"type":"runGame","skse":true,"screen":{"own":["1","2"]}}"#,
        r#"{"type":"findTool","id":"abc","path":"/tmp"}"#,
        r#"{"type":"setUpTools","kinds":["pandora"],"path":"/tmp"}"#,
        r#"{"type":"import","group":"../saves"}"#,
    ] {
        assert!(serde_json::from_str::<A>(s).is_err(), "{s}");
    }
    // The arguments of a registered tool are the one exception. Saving them starts nothing, and
    // the question before a start shows them.
    for s in [
        r#"{"type":"runGame","skse":true}"#,
        r#"{"type":"runGame","skse":true,"screen":"monitor"}"#,
        r#"{"type":"runGame","skse":true,"screen":{"own":[2560,1440]}}"#,
        r#"{"type":"setArguments","id":"abc","arguments":"-SSE"}"#,
        r#"{"type":"renameTool","id":"abc","name":"LOOT"}"#,
        r#"{"type":"pinTool","id":"abc","pinned":true}"#,
        r#"{"type":"orderTools","ids":["abc"]}"#,
        r#"{"type":"setUpTools","kinds":["pandora"]}"#,
    ] {
        assert!(serde_json::from_str::<A>(s).is_ok(), "{s}");
    }
}

#[test]
fn a_missing_or_replaced_demo_is_not_recreated_over_user_files() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("local.db");
    let mut store = Store::open(&db).unwrap();
    let demo = db.with_extension("demo");
    fs::create_dir(&demo).unwrap();
    fs::write(demo.join("notes"), "USER").unwrap();
    assert!(store.launcher(None, A::Demo {}, None).is_err());
    assert_eq!(fs::read_dir(demo).unwrap().count(), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_saved_mac_tool_must_still_point_to_an_actual_bundle_before_opening() {
    use std::os::unix::fs::symlink;
    let temp = tempdir().unwrap();
    let db = temp.path().join("local.db");
    let mut store = Store::open(&db).unwrap();
    let app = temp.path().join("Fixture.app");
    fs::create_dir_all(app.join("Contents")).unwrap();
    assert!(store.launcher(None, A::AddTool {}, Some(&app)).is_err());
    fs::write(app.join("Contents/Info.plist"), "<plist/>").unwrap();
    let tool = store
        .launcher(None, A::AddTool {}, Some(&app))
        .unwrap()
        .tools
        .remove(0);
    assert_eq!(tool.status, "ready");
    assert_eq!(
        store.tool_start(None, &tool.id).unwrap().program,
        app.canonicalize().unwrap()
    );
    let other = temp.path().join("Moved.app");
    fs::rename(&app, &other).unwrap();
    symlink(&other, &app).unwrap();
    assert!(store.tool_start(None, &tool.id).is_err());
    assert_eq!(
        store.launcher(None, A::Status {}, None).unwrap().tools[0].status,
        "missing"
    );
}

#[test]
fn upgrading_a_phase_four_database_keeps_the_deployed_profile_and_originals() {
    let tmp = tempdir().unwrap();
    let db = tmp.path().join("history.sqlite3");
    let mut store = Store::open(&db).unwrap();
    let game = store
        .launcher(default_profile(1), A::Demo {}, None)
        .unwrap()
        .game
        .unwrap();
    store
        .launcher(default_profile(1), A::BindDemo {}, None)
        .unwrap();
    let folder = Path::new(&game.folder).join("Data/textures");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("meadow.dds"), "BASE").unwrap();
    mod_profile(tmp.path(), &mut store);
    let plan = store
        .preview_deployment(default_profile(2), |_| true)
        .unwrap();
    store.apply_deployment(&plan.id, |_| true).unwrap();
    drop(store);
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "DROP TABLE people; DROP TABLE seen; DROP TABLE clashes; DROP TABLE replaced; DROP TABLE pages; DROP TABLE kept_settings; DROP TABLE needs; DROP TABLE local_tools; DROP TABLE game_installation; DROP TABLE nexus_files;
             DROP TABLE collection_installs; DROP TABLE profile_collections; DROP TABLE collection_mods;
             DROP TABLE collections; DROP TABLE archive_md5;
             DROP TABLE handed_over; DROP TABLE own_saves; DROP TABLE mod_details;
             DROP TABLE former_names; DROP TABLE sections; DROP TABLE hidden_files; DROP TABLE silenced; DROP TABLE searches;
             ALTER TABLE archives DROP COLUMN added;
             DROP INDEX files_by_path; ALTER TABLE deployment DROP COLUMN operation; ALTER TABLE deployment DROP COLUMN game;
             PRAGMA user_version=4;",
        )
        .unwrap();
    let mut upgraded = Store::open(&db).unwrap();
    let state = upgraded
        .launcher(default_profile(2), A::Status {}, None)
        .unwrap();
    assert!(state.game.is_none() && state.tools.is_empty());
    let purge = upgraded.preview_deployment(None, |_| true).unwrap();
    upgraded.apply_deployment(&purge.id, |_| true).unwrap();
    assert_eq!(fs::read(folder.join("meadow.dds")).unwrap(), b"BASE");
}
