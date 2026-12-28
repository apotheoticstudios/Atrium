use atrium_storage::{
    preview::Analysis, Action, Failure, Inspect, LastResult, Metadata, Store, Workspace,
};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
};
use tempfile::tempdir;
use zip::{write::SimpleFileOptions, ZipWriter};

fn send(store: &mut Store, action: Value) -> Result<Workspace, Failure> {
    store.execute(serde_json::from_value(action).unwrap())
}
fn inspect(store: &mut Store, req: Value, folder: Option<&Path>) -> Result<Value, Failure> {
    let request: Inspect = serde_json::from_value(req).unwrap();
    Ok(serde_json::to_value(store.inspect(request, folder)?).unwrap())
}
fn import(store: &mut Store, dir: &Path, name: &str, files: &[(&str, &[u8])]) -> String {
    let path = dir.join(format!("{name}.zip"));
    let mut zip = ZipWriter::new(File::create_new(&path).unwrap());
    for (path, contents) in files {
        zip.start_file(*path, SimpleFileOptions::default()).unwrap();
        zip.write_all(contents).unwrap();
    }
    zip.finish().unwrap();
    store
        .import_zip(
            &path,
            Metadata {
                name: name.into(),
                version: "1".into(),
                author: "".into(),
                category: "".into(),
            },
            |_| true,
        )
        .unwrap()
        .variant_id
}
fn winner(report: &Value) -> &Value {
    report["analysis"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == "textures/stone.dds")
        .unwrap()
}

#[test]
fn disposable_preview_with_independent_profiles_order_rules_and_file_choices() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    let data = dir.join("Data");
    fs::create_dir_all(data.join("textures")).unwrap();
    fs::write(data.join("textures/stone.dds"), b"BASE").unwrap();
    fs::write(data.join("notes.txt"), b"private").unwrap();
    let db = dir.join("local.db");
    let mut store = Store::open(&db).unwrap();
    let oak = import(
        &mut store,
        dir,
        "Oak",
        &[
            ("Data/textures/stone.dds", b"OAK"),
            ("Data/meshes/oak.nif", b"TREE"),
        ],
    );
    let snow = import(&mut store, dir, "Snow", &[("Textures/STONE.dds", b"SNOW")]);
    let row = |id: &str| json!({"variantId":id,"enabled":true});
    let target = json!({"id":"default","revision":1});
    let rows = json!([row(&oak), row(&snow)]);
    let base = send(
        &mut store,
        json!({"type":"save","target":target,"rows":rows}),
    )
    .unwrap();
    let a = json!({"id":"default","revision":2});
    let preview = inspect(&mut store, json!({"target":a}), Some(&data)).unwrap();
    assert_eq!(winner(&preview)["winnerId"], snow);
    assert_eq!(winner(&preview)["operation"], "replace");
    assert_eq!(winner(&preview)["providers"].as_array().unwrap().len(), 2);
    assert_eq!(preview["analysis"]["files"][0]["operation"], "add");
    assert_eq!(preview["analysis"]["blockers"], json!([]));
    assert_eq!(
        inspect(&mut store, json!({"target":target}), None)
            .unwrap_err()
            .code,
        "STALE_PROFILE"
    );

    let cloned = send(&mut store, json!({"type":"create","name":"B","source":a})).unwrap();
    let id = cloned.selected_id.unwrap();
    let b = json!({"id":id,"revision":1});
    let reverse = json!([row(&snow), row(&oak)]);
    send(&mut store, json!({"type":"save","target":b,"rows":reverse})).unwrap();
    let b = json!({"id":id,"revision":2});
    let second = inspect(&mut store, json!({"target":b}), Some(&data)).unwrap();
    assert_eq!(winner(&second)["winnerId"], oak);
    assert_eq!(winner(&second)["reason"], "priority");
    let rule = json!({"before":base.variants[0].mod_id,"after":base.variants[1].mod_id});
    let policy = json!({"rules":[rule],"overrides":{}});
    let draft = json!({"target":b,"draft":{"rows":reverse,"policy":policy}});
    assert_eq!(
        winner(&inspect(&mut store, draft.clone(), None).unwrap())["winnerId"],
        snow
    );
    assert_eq!(
        inspect(&mut store, draft, Some(&data)).unwrap_err().code,
        "UNSAVED"
    );
    let policy = json!({"rules":[rule],"overrides":{"textures/stone.dds":oak}});
    send(
        &mut store,
        json!({"type":"save","target":b,"rows":reverse,"policy":policy}),
    )
    .unwrap();
    let b = json!({"id":id,"revision":3});
    let c = send(&mut store, json!({"type":"create","name":"C","source":b})).unwrap();
    assert_eq!(c.profiles[1].policy, c.profiles[2].policy);
    let cid = c.selected_id.unwrap();
    send(&mut store,json!({"type":"save","target":{"id":cid,"revision":1},"rows":[],"policy":{"rules":[],"overrides":{}}})).unwrap();
    drop(store);
    let mut store = Store::open(&db).unwrap();
    let after = inspect(&mut store, json!({"target":b}), Some(&data)).unwrap();
    assert_eq!(after["order"], rows);
    assert_eq!(winner(&after)["winnerId"], oak);
    assert_eq!(winner(&after)["reason"], "override");
    assert_eq!(
        winner(&inspect(&mut store, json!({"target":a}), None).unwrap())["winnerId"],
        snow
    );
    assert_eq!(fs::read(data.join("textures/stone.dds")).unwrap(), b"BASE");
    assert_eq!(fs::read(data.join("notes.txt")).unwrap(), b"private");
    assert!(!data.join("meshes").exists());
    assert_eq!(fs::read_dir(&data).unwrap().count(), 2);
}

#[test]
fn cycle_and_invalid_file_choices_cannot_replace_saved_data() {
    let dir = tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("local.db")).unwrap();
    let left = import(&mut store, dir.path(), "Left", &[("shared", b"L")]);
    let right = import(&mut store, dir.path(), "Right", &[("shared", b"R")]);
    let snapshot = store.execute(Action::Load).unwrap();
    let x = &snapshot.variants[0].mod_id;
    let y = &snapshot.variants[1].mod_id;
    let target = json!({"id":"default","revision":1});
    let rows = json!([{"variantId":left,"enabled":true},{"variantId":right,"enabled":true}]);
    let rules = json!([{"before":x,"after":y},{"before":y,"after":x}]);
    let policy = json!({"rules":rules,"overrides":{}});
    let draft = json!({"rows":rows,"policy":policy});
    let blocked = inspect(&mut store, json!({"target":target,"draft":draft}), None).unwrap();
    assert_eq!(blocked["cycle"], json!([left, right, left]));
    assert_eq!(blocked["analysis"], Value::Null);
    for (policy, code) in [
        (policy, "RULE_CYCLE"),
        (
            json!({"rules":[],"overrides":{"missing":left}}),
            "INVALID_OVERRIDE",
        ),
        (
            json!({"rules":[],"overrides":{"shared":"unknown"}}),
            "INVALID_OVERRIDE",
        ),
        (
            json!({"rules":[{"before":x,"after":"absent"}],"overrides":{}}),
            "INVALID_RULE",
        ),
    ] {
        assert_eq!(
            send(
                &mut store,
                json!({"type":"save","target":target,"rows":rows,"policy":policy})
            )
            .unwrap_err()
            .code,
            code
        );
        assert_eq!(store.execute(Action::Load).unwrap(), snapshot);
    }
}

#[test]
fn only_the_last_result_can_be_read_in_parts() {
    let dir = tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("local.db")).unwrap();
    let id = import(&mut store, dir.path(), "Oak", &[("Oak.esp", b"OAK")]);
    let mut last = LastResult::default();
    let mut check = |last: &mut LastResult, enabled: bool| {
        let draft = json!({
            "rows":[{"variantId":id,"enabled":enabled}],
            "policy":{"rules":[],"overrides":{}}
        });
        let request = json!({"target":{"id":"default","revision":1},"draft":draft});
        let request = serde_json::from_value(request).unwrap();
        last.replace(store.inspect(request, None).unwrap())
    };
    let first = check(&mut last, true).analysis.unwrap();
    assert_eq!(first.plugins[0].path, "Oak.esp");
    let analysis = last.get(first.id, false).unwrap();
    assert_eq!(analysis.files.len(), 1);
    // The check of the archives belongs to the same result, and goes with it.
    let archives = || Analysis {
        files: Vec::new(),
        ..(*analysis).clone()
    };
    let missing = last.get(first.id, true).unwrap_err();
    assert_eq!(missing.code, "STALE_PREVIEW");
    assert_eq!(
        last.add_archives(first.id, archives()).unwrap().id,
        first.id
    );
    assert!(last.get(first.id, true).unwrap().files.is_empty());
    let second = check(&mut last, false).analysis.unwrap();
    assert!(last.get(second.id, false).unwrap().files.is_empty());
    for failure in [
        last.get(first.id, false).unwrap_err(),
        last.get(second.id, true).unwrap_err(),
        last.add_archives(first.id, archives()).unwrap_err(),
    ] {
        assert_eq!(failure.code, "STALE_PREVIEW");
    }
}

#[test]
fn migration_preserves_phase_two_profiles_and_bookmarks() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("old.db");
    let old = rusqlite::Connection::open(&db).unwrap();
    old.execute_batch(include_str!("../src/schema.sql"))
        .unwrap();
    old.execute_batch(include_str!("../src/library.sql"))
        .unwrap();
    old.execute_batch(
        "INSERT INTO profiles(id,name,revision) VALUES('a','My old profile',5);
      UPDATE settings SET selected_id='a';
      INSERT INTO bookmarks(id,title,url) VALUES('b','Old bookmark','https://example.org/');",
    )
    .unwrap();
    drop(old);
    let mut store = Store::open(&db).unwrap();
    let saved = store.execute(Action::Load).unwrap();
    assert_eq!(saved.profiles[0].revision, 5);
    assert_eq!(saved.profiles[0].policy, Default::default());
    assert_eq!(saved.bookmarks.len(), 1);
    drop(store);
    assert_eq!(
        Store::open(&db).unwrap().execute(Action::Load).unwrap(),
        saved
    );
}

#[test]
fn file_choices_use_the_exact_same_data_prefix_and_alias_checks_as_preview() {
    let dir = tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("local.db")).unwrap();
    let id = import(
        &mut store,
        dir.path(),
        "Ambiguous",
        &[
            ("1", b"left"),
            ("2", b"right"),
            ("3", b"one"),
            ("4", b"two"),
        ],
    );
    // Earlier versions kept every path as it was packed.
    let db = rusqlite::Connection::open(dir.path().join("local.db")).unwrap();
    for (name, key, path) in [
        ("1", "x", "x"),
        ("2", "data/x", "DATA/X"),
        ("3", "data/data/foo", "Data/Data/foo"),
        ("4", "data/bar", "Ｄａｔａ/bar"),
    ] {
        let sql = "UPDATE variant_files SET path_key=?1,display_path=?2 WHERE path_key=?3";
        assert_eq!(db.execute(sql, [key, path, name]).unwrap(), 1);
    }
    let save = |revision: i64, key: &str| {
        json!({
            "type":"save",
            "target":{"id":"default","revision":revision},
            "rows":[{"enabled":true,"variantId":id}],
            "policy":{"rules":[],"overrides":{(key):id}}
        })
    };
    for invalid in ["x", "foo", "bar"] {
        assert_eq!(
            send(&mut store, save(1, invalid)).unwrap_err().code,
            "INVALID_OVERRIDE"
        );
    }
    send(&mut store, save(1, "data/foo")).unwrap();
    send(&mut store, save(2, "data/bar")).unwrap();
}
