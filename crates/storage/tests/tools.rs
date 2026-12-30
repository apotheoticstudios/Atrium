use atrium_storage::{
    launcher::{LaunchAction as A, Tool},
    profile_data::Group,
    Store, Target,
};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::tempdir;

/// A program of the kind that this computer could start, and which is never started.
fn program(folder: &Path, name: &str) -> PathBuf {
    if cfg!(target_os = "macos") {
        let app = folder.join(name).with_extension("app");
        fs::create_dir_all(app.join("Contents")).unwrap();
        fs::write(app.join("Contents/Info.plist"), "<plist/>").unwrap();
        return app;
    }
    let exe = folder.join(name).with_extension("exe");
    fs::write(&exe, "test only").unwrap();
    exe
}
fn act(store: &mut Store, action: A) -> Vec<Tool> {
    store.launcher(None, action, None).unwrap().tools
}
fn refused(store: &mut Store, action: A) -> &'static str {
    store.launcher(None, action, None).unwrap_err().code
}
fn add(store: &mut Store, program: &Path) -> Vec<Tool> {
    let state = store.launcher(None, A::AddTool {}, Some(program));
    state.unwrap().tools
}
fn names(tools: &[Tool]) -> Vec<&str> {
    tools.iter().map(|tool| &*tool.name).collect()
}
fn positions(db: &Path) -> Vec<i64> {
    let db = rusqlite::Connection::open(db).unwrap();
    let mut query = db
        .prepare("SELECT position FROM local_tools ORDER BY position")
        .unwrap();
    let rows = query.query_map([], |r| r.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

#[test]
fn tools_keep_their_order_names_and_four_pins() {
    let temp = tempdir().unwrap();
    let db = temp.path().join("local.db");
    let mut store = Store::open(&db).unwrap();
    for name in ["Zebra", "SSEEdit64", "NifSkope", "Alpha", "BodySlide x64"] {
        add(&mut store, &program(temp.path(), name));
    }
    let tools = add(&mut store, &program(temp.path(), "Alpha"));
    let order = ["Zebra", "SSEEdit", "NifSkope", "Alpha", "BodySlide"];
    assert_eq!(names(&tools), order);
    let known: Vec<_> = tools.iter().map(|t| (t.kind, t.needs_deployment)).collect();
    let other = ("other", false);
    assert_eq!(
        known,
        [
            other,
            ("xedit", true),
            ("nifskope", false),
            other,
            ("bodyslide", true)
        ]
    );
    assert_eq!(tools[1].arguments, r#"-SSE -D:"{data}" -P:"{plugins}""#);
    assert_eq!(tools[1].suggested, tools[1].arguments);
    let json = serde_json::to_value(&tools[1]).unwrap();
    for field in ["suggested", "needsDeployment", "pinned", "kind", "status"] {
        assert!(!json[field].is_null(), "{field}");
    }

    let ids: Vec<_> = tools.iter().map(|tool| tool.id.clone()).collect();
    let pin = |id: &str, pinned| A::PinTool {
        id: id.into(),
        pinned,
    };
    for id in &ids[..4] {
        act(&mut store, pin(id, true));
    }
    // Pinning one again is not a fifth pin.
    act(&mut store, pin(&ids[0], true));
    assert_eq!(refused(&mut store, pin(&ids[4], true)), "TOO_MANY_PINS");
    act(&mut store, pin(&ids[1], false));
    let tools = act(&mut store, pin(&ids[4], true));
    let pinned: Vec<_> = tools.iter().map(|tool| tool.pinned).collect();
    assert_eq!(pinned, [true, false, true, true, true]);

    let mut order = ids.clone();
    order.reverse();
    let order_tools = |ids: &[String]| A::OrderTools { ids: ids.to_vec() };
    let tools = act(&mut store, order_tools(&order));
    assert_eq!(names(&tools)[0], "BodySlide");
    let twice = [&ids[..4], &ids[..1]].concat();
    for wrong in [&ids[..4], &twice, &[]] {
        assert_eq!(refused(&mut store, order_tools(wrong)), "STALE_TOOLS");
    }
    let rename = |id: &str, name: &str| A::RenameTool {
        id: id.into(),
        name: name.into(),
    };
    act(&mut store, rename(&ids[3], "  My tool "));
    for wrong in ["", "  ", "a\nb", &"x".repeat(65)] {
        assert_eq!(refused(&mut store, rename(&ids[3], wrong)), "INVALID_NAME");
    }
    for action in [rename("gone", "x"), pin("gone", false)] {
        assert_eq!(refused(&mut store, action), "TOOL_GONE");
    }
    for id in [&ids[2], &ids[2], "gone"] {
        act(&mut store, A::RemoveTool { id: id.into() });
    }
    assert_eq!(positions(&db), [0, 1, 2, 3]);
    drop(store);

    let mut store = Store::open(&db).unwrap();
    let tools = act(&mut store, A::Status {});
    assert_eq!(names(&tools), ["BodySlide", "My tool", "SSEEdit", "Zebra"]);
    let tools = add(&mut store, &program(temp.path(), "Omega"));
    assert_eq!(names(&tools)[4], "Omega");
    assert_eq!(positions(&db), [0, 1, 2, 3, 4]);
}

#[test]
fn arguments_are_checked_when_they_are_saved() {
    let temp = tempdir().unwrap();
    let mut store = Store::open(&temp.path().join("local.db")).unwrap();
    let tool = add(&mut store, &program(temp.path(), "Editor")).remove(0);
    let shell = add(&mut store, &program(temp.path(), "PowerShell")).remove(1);
    let set = |id: &str, arguments: &str| A::SetArguments {
        id: id.into(),
        arguments: arguments.into(),
    };
    let tools = act(&mut store, set(&tool.id, r#" -a "b c\"  -d "#));
    assert_eq!(tools[0].arguments, r#"-a "b c\"  -d"#);
    for (id, text, code) in [
        (&*tool.id, "a\nb", "INVALID_ARGUMENTS"),
        (&tool.id, "a\0b", "INVALID_ARGUMENTS"),
        (&tool.id, &"x".repeat(1001), "LONG_ARGUMENTS"),
        (&shell.id, "-c calc", "SHELL_ARGUMENTS"),
        ("gone", "-c", "TOOL_GONE"),
    ] {
        assert_eq!(refused(&mut store, set(id, text)), code, "{text:.9}");
    }
    let tools = act(&mut store, set(&shell.id, " "));
    assert_eq!(tools[0].arguments, r#"-a "b c\"  -d"#);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_tool_starts_with_the_folders_of_the_game_and_the_profile() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut store = Store::open(&root.join("local.db")).unwrap();
    let tool = add(&mut store, &program(&root, "SSEEdit")).remove(0);
    let target = Target {
        id: "default".into(),
        revision: 1,
    };
    let plain = |path: &Path| path.to_str().unwrap().replace(r"\\?\", "");

    // Nothing is known yet, so the tool has to look for itself.
    let start = store.tool_start(Some(&target), &tool.id).unwrap();
    assert_eq!(start.arguments, "-SSE");
    assert_eq!(plain(&start.folder), plain(&root));
    let command = format!("\"{}\" -SSE", start.program.display());
    assert_eq!(start.to_string(), command);

    let game = root.join("Skyrim Special Edition");
    fs::create_dir_all(game.join("Data")).unwrap();
    fs::write(game.join("SkyrimSE.exe"), "not executable").unwrap();
    fs::write(game.join("Data/Skyrim.esm"), "marker").unwrap();
    store.launcher(None, A::Choose {}, Some(&game)).unwrap();
    let list = store
        .show_group(&target, Group::Plugins)
        .unwrap()
        .join("plugins.txt");
    let with_data = format!(r#"-SSE -D:"{}""#, plain(&game.join("Data")));
    let start = store.tool_start(Some(&target), &tool.id).unwrap();
    assert_eq!(start.arguments, with_data);
    assert!(!list.exists());
    fs::write(&list, "*Meadow.esp\r\n").unwrap();
    let start = store.tool_start(Some(&target), &tool.id).unwrap();
    assert_eq!(
        start.arguments,
        format!(r#"{with_data} -P:"{}""#, plain(&list))
    );
    // Without a profile there is no list to name.
    let start = store.tool_start(None, &tool.id).unwrap();
    assert_eq!(start.arguments, with_data);

    let set = A::SetArguments {
        id: tool.id.clone(),
        arguments: "{game} {output}".into(),
    };
    act(&mut store, set);
    let start = store.tool_start(Some(&target), &tool.id).unwrap();
    let output = store.show_group(&target, Group::Output).unwrap();
    assert!(start
        .arguments
        .starts_with(&format!("\"{}\" ", plain(&game))));
    // Every tool has a folder of its own there.
    let output = output.join("xedit_output");
    assert!(start.arguments.contains(&plain(&output)) && output.is_dir());

    let stale = Target {
        revision: 9,
        ..target.clone()
    };
    let refused = |start: Result<_, atrium_storage::Failure>| start.unwrap_err().code;
    assert_eq!(
        refused(store.tool_start(Some(&stale), &tool.id)),
        "STALE_PROFILE"
    );
    assert_eq!(refused(store.tool_start(None, "gone")), "TOOL_GONE");
    fs::remove_file(game.join("Data/Skyrim.esm")).unwrap();
    assert_eq!(refused(store.tool_start(None, &tool.id)), "INVALID_GAME");
}

#[test]
fn tools_from_before_version_six_start_as_they_did() {
    let temp = tempdir().unwrap();
    let db = temp.path().join("local.db");
    drop(Store::open(&db).unwrap());
    let path = |name: &str| {
        let path = program(temp.path(), name).canonicalize().unwrap();
        path.to_str().unwrap().to_owned()
    };
    let old = rusqlite::Connection::open(&db).unwrap();
    old.execute_batch(
        "DROP TABLE pages; DROP TABLE kept_settings; DROP TABLE needs; DROP TABLE local_tools; DROP TABLE nexus_files; DROP INDEX files_by_path;
         DROP TABLE collection_installs; DROP TABLE profile_collections; DROP TABLE collection_mods;
         DROP TABLE collections; DROP TABLE archive_md5;
             DROP TABLE handed_over; DROP TABLE own_saves; DROP TABLE mod_details;
             DROP TABLE former_names; DROP TABLE sections; DROP TABLE hidden_files; DROP TABLE silenced; DROP TABLE searches;
             ALTER TABLE archives DROP COLUMN added;
         ALTER TABLE deployment DROP COLUMN operation; ALTER TABLE deployment DROP COLUMN game;
         CREATE TABLE local_tools (id TEXT NOT NULL PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL UNIQUE);
         PRAGMA user_version=5;",
    )
    .unwrap();
    for (id, name) in [("1", "zebra"), ("2", "LOOT"), ("3", "Alpha")] {
        old.execute(
            "INSERT INTO local_tools(id,name,path) VALUES(?1,?2,?3)",
            [id, name, &path(name)],
        )
        .unwrap();
    }
    drop(old);
    let mut store = Store::open(&db).unwrap();
    let tools = act(&mut store, A::Status {});
    assert_eq!(names(&tools), ["Alpha", "LOOT", "zebra"]);
    assert_eq!(positions(&db), [0, 1, 2]);
    assert_eq!((tools[1].kind, &*tools[1].arguments), ("loot", ""));
    assert!(tools[1].suggested.contains("--game-path") && !tools[1].pinned);
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(store.tool_start(None, "2").unwrap().arguments, "");
    }
}
