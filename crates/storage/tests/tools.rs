use atrium_storage::{
    launcher::{LaunchAction as A, Tool},
    profile_data::Group,
    Action, Metadata, Row, Store, Target,
};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::tempdir;
use zip::{write::SimpleFileOptions, ZipWriter};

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
        "DROP TABLE people; DROP TABLE seen; DROP TABLE clashes; DROP TABLE replaced; DROP TABLE pages; DROP TABLE kept_settings; DROP TABLE needs; DROP TABLE local_tools; DROP TABLE nexus_files; DROP INDEX files_by_path;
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

/// Adds a mod with these files to the library.
fn import(store: &mut Store, root: &Path, name: &str, files: &[&str]) -> String {
    let path = root.join(name).with_extension("zip");
    let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
    for file in files {
        zip.start_file(*file, SimpleFileOptions::default()).unwrap();
        zip.write_all(format!("{name} {file}").as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let about = Metadata {
        name: name.into(),
        version: "1.0".into(),
        author: String::new(),
        category: String::new(),
    };
    store.import_zip(&path, about, |_| true).unwrap().variant_id
}
/// Saves the profile with these mods, and returns it as it is then.
fn save(store: &mut Store, target: &Target, mods: &[(&String, bool)]) -> Target {
    let rows = mods.iter().map(|(id, enabled)| Row {
        variant_id: (*id).clone(),
        enabled: *enabled,
    });
    let action = Action::Save {
        target: target.clone(),
        rows: rows.collect(),
        policy: None,
    };
    store.execute(action).unwrap();
    Target {
        revision: target.revision + 1,
        ..target.clone()
    }
}

#[test]
fn a_tool_from_a_mod_is_there_while_its_mod_is_on() {
    let temp = tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let mut store = Store::open(&root.join("local.db")).unwrap();
    let shapes = import(
        &mut store,
        &root,
        "Shapes",
        &[
            "CalienteTools/BodySlide/BodySlide.exe",
            "CalienteTools/BodySlide/BodySlide x64.exe",
            "CalienteTools/BodySlide/OutfitStudio x64.exe",
            "CalienteTools/BodySlide/Config.xml",
        ],
    );
    // Its name says nothing, and these programs are no tools for Data.
    let walking = import(
        &mut store,
        &root,
        "Walking",
        &[
            "Pandora Behaviour Engine+.exe",
            "Tools/SSEEdit.exe",
            "Tools/readme.exe",
        ],
    );
    let old = import(
        &mut store,
        &root,
        "Old",
        &["tools/GenerateFNIS_for_Users/GenerateFNISforUsers.exe"],
    );
    let first = Target {
        id: "default".into(),
        revision: 1,
    };
    let status = |store: &mut Store, target: &Target, action: A| {
        store.launcher(Some(target.clone()), action, None).unwrap()
    };
    let offered = |store: &mut Store, target: &Target| {
        let state = status(store, target, A::Status {});
        assert!(state.tools.iter().all(|tool| tool.kind != "other"));
        let kinds = state.offers.iter().map(|offer| offer.kind);
        kinds.collect::<Vec<_>>()
    };
    // A new library has none, and nothing adds one unasked.
    let state = status(&mut store, &first, A::Status {});
    assert!(state.tools.is_empty() && state.offers.is_empty());
    let on = save(
        &mut store,
        &first,
        &[(&shapes, true), (&walking, true), (&old, false)],
    );
    let all = ["pandora", "bodyslide", "outfitstudio"];
    assert_eq!(offered(&mut store, &on), all);
    assert!(status(&mut store, &on, A::Status {}).tools.is_empty());

    // Only what the profile has can be set up.
    let kinds = ["pandora", "bodyslide", "fnis", "xedit", "C:/evil.exe"];
    let set_up = || A::SetUpTools {
        kinds: kinds.map(String::from).to_vec(),
    };
    for _ in 0..2 {
        let tools = status(&mut store, &on, set_up()).tools;
        assert_eq!(names(&tools), ["Pandora Behaviour Engine+", "BodySlide"]);
        assert!(tools.iter().all(|tool| tool.status == "undeployed"));
    }
    assert_eq!(offered(&mut store, &on), ["outfitstudio"]);

    let game = root.join("Skyrim Special Edition");
    let folder = game.join("Data/CalienteTools/BodySlide");
    fs::create_dir_all(&folder).unwrap();
    fs::write(game.join("SkyrimSE.exe"), "not executable").unwrap();
    fs::write(game.join("Data/Skyrim.esm"), "marker").unwrap();
    store.launcher(None, A::Choose {}, Some(&game)).unwrap();
    let slide = status(&mut store, &on, A::Status {}).tools.remove(1);
    assert_eq!(slide.status, "undeployed");
    assert!(slide.path.ends_with("BodySlide x64.exe"));
    assert_eq!(slide.arguments, r#"--targetdir "{output}""#);
    let refused = |start: Result<_, atrium_storage::Failure>| start.unwrap_err().code;
    let start = store.tool_start(Some(&on), &slide.id);
    assert_eq!(refused(start), "NOT_DEPLOYED");

    // As a deployment leaves it.
    let program = folder.join("BodySlide x64.exe");
    fs::write(&program, "test only").unwrap();
    let state = status(&mut store, &on, A::Status {});
    let there = if cfg!(windows) {
        "ready"
    } else {
        "unsupported"
    };
    assert_eq!(state.tools[1].status, there);
    let start = store.tool_start(Some(&on), &slide.id);
    if cfg!(windows) {
        let start = start.unwrap();
        assert_eq!(start.program.canonicalize().unwrap(), program);
        assert!(start.arguments.ends_with("bodyslide_output\""));
        assert_eq!(start.folder.canonicalize().unwrap(), folder);
    } else {
        assert_eq!(refused(start), "TOOL_UNAVAILABLE");
    }
    // The same program by hand is no second one.
    let add = store.launcher(Some(on.clone()), A::AddTool {}, Some(&program));
    assert_eq!(add.unwrap().tools.len(), 2);

    // Off in the profile, it is not in the list, and it waits with its name, pin and place.
    let id = || slide.id.clone();
    let rename = A::RenameTool {
        id: id(),
        name: "Bodies".into(),
    };
    status(&mut store, &on, rename);
    let pin = A::PinTool {
        id: id(),
        pinned: true,
    };
    status(&mut store, &on, pin);
    let off = save(
        &mut store,
        &on,
        &[(&shapes, false), (&walking, true), (&old, true)],
    );
    let state = status(&mut store, &off, A::Status {});
    assert_eq!(names(&state.tools), ["Pandora Behaviour Engine+"]);
    assert_eq!(offered(&mut store, &off), ["fnis"]);
    let start = store.tool_start(Some(&off), &slide.id);
    assert_eq!(refused(start), "TOOL_UNAVAILABLE");
    // Nothing is known without a profile.
    let state = store.launcher(None, A::Status {}, None).unwrap();
    assert!(state.tools.is_empty() && state.offers.is_empty());

    // The tools around it can change their order and be pinned meanwhile.
    let kinds = vec!["fnis".into()];
    let state = status(&mut store, &off, A::SetUpTools { kinds });
    assert_eq!(state.tools[1].arguments, r#"RedirectFiles="{output}""#);
    let ids: Vec<_> = state.tools.iter().rev().map(|t| t.id.clone()).collect();
    let tools = status(&mut store, &off, A::OrderTools { ids: ids.clone() }).tools;
    assert_eq!(names(&tools), ["FNIS", "Pandora Behaviour Engine+"]);
    let short = A::OrderTools {
        ids: ids[..1].to_vec(),
    };
    // Those from mods may be missing in what the page sends, so this only moves nothing.
    status(&mut store, &off, short);
    let on = save(
        &mut store,
        &off,
        &[(&shapes, true), (&walking, true), (&old, true)],
    );
    let state = status(&mut store, &on, A::Status {});
    let expected = ["FNIS", "Bodies", "Pandora Behaviour Engine+"];
    assert_eq!(names(&state.tools), expected);
    assert!(state.tools[1].pinned);
    assert_eq!(positions(&root.join("local.db")), [0, 1, 2]);
}

#[test]
fn a_tool_that_moved_keeps_its_settings() {
    let temp = tempdir().unwrap();
    let mut store = Store::open(&temp.path().join("local.db")).unwrap();
    let first = program(temp.path(), "Editor");
    let tool = add(&mut store, &first).remove(0);
    add(&mut store, &program(temp.path(), "Other"));
    let pin = A::PinTool {
        id: tool.id.clone(),
        pinned: true,
    };
    act(&mut store, pin);
    let moved = temp.path().join("New place");
    fs::create_dir(&moved).unwrap();
    let moved = moved.join(first.file_name().unwrap());
    fs::rename(&first, &moved).unwrap();
    // It stays in the list, because a drive can be missing for a while.
    assert_eq!(act(&mut store, A::Status {})[0].status, "missing");
    let mut find = |path: &Path| {
        let id = tool.id.clone();
        store.launcher(None, A::FindTool { id }, Some(path))
    };
    let other = program(temp.path(), "Other");
    assert_eq!(find(&other).unwrap_err().code, "TOOL_THERE");
    assert_eq!(find(&first).unwrap_err().code, "INVALID_TOOL");
    let tools = find(&moved).unwrap().tools;
    assert_ne!(tools[0].status, "missing");
    assert!(tools[0].pinned && tools[0].id == tool.id);
}

#[test]
fn a_tool_of_atrium_is_only_there_with_its_program() {
    let temp = tempdir().unwrap();
    let mut store = Store::open(&temp.path().join("local.db")).unwrap();
    let kinds = ["clothing", "outfits", "looks", "settings"]
        .map(String::from)
        .to_vec();
    let state = store.launcher(None, A::SetUpTools { kinds }, None).unwrap();
    assert!(state.tools.is_empty() && state.offers.is_empty());
    // One in another folder is not the one that Atrium asks.
    for (kind, name) in [
        ("clothing", "NPC clothing"),
        ("outfits", "Outfit builder"),
        ("settings", "Mod settings"),
    ] {
        let old = temp.path().join(format!("atrium-{kind}.exe"));
        fs::write(&old, "test only").unwrap();
        let tools = add(&mut store, &old);
        let tool = tools.iter().find(|tool| tool.name == name).unwrap();
        assert_eq!((tool.kind, tool.status), (kind, "missing"));
        assert_eq!(
            store.tool_start(None, &tool.id).unwrap_err().code,
            "TOOL_UNAVAILABLE"
        );
    }
}
