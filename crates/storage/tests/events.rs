//! What the record of events says about real imports, profiles and deployments.
use atrium_storage::{
    events::{Event, FileChange, Happened},
    Action, Metadata, Resolution, Row, Store, Target,
};
use serde_json::json;
use std::{fs, fs::File, io::Write, path::Path};
use zip::{write::SimpleFileOptions, ZipWriter};

fn import(store: &mut Store, folder: &Path, name: &str, files: &[(&str, &str)]) -> Row {
    let input = folder.join(format!("{name}.zip"));
    let mut zip = ZipWriter::new(File::create_new(&input).unwrap());
    for (path, body) in files {
        zip.start_file(*path, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let details = Metadata {
        name: name.into(),
        version: "1".into(),
        category: String::new(),
        author: String::new(),
    };
    let done = store.import_zip(&input, details, |_| true).unwrap();
    Row {
        variant_id: done.variant_id,
        enabled: true,
    }
}
fn save(store: &mut Store, rows: Vec<Row>) -> Target {
    let find = |view: atrium_storage::Workspace| Target {
        id: view.profiles[0].id.clone(),
        revision: view.profiles[0].revision,
    };
    let target = find(store.execute(Action::Load).unwrap());
    let policy = None;
    let action = Action::Save {
        target,
        rows,
        policy,
    };
    find(store.execute(action).unwrap())
}
fn deploy(store: &mut Store, target: Option<Target>) {
    let plan = store.preview_deployment(target, |_| true).unwrap();
    store.apply_deployment(&plan.id, |_| true).unwrap();
}
/// The newest one comes last.
fn events(store: &Store) -> Vec<Event> {
    let query = serde_json::from_value(json!({ "limit": 100 })).unwrap();
    let mut events = store.events().list(&query).unwrap();
    events.reverse();
    events
}

#[test]
fn the_history_of_a_file_names_every_mod_that_it_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    fs::create_dir_all(data.join("textures")).unwrap();
    let stone = data.join("textures/stone.dds");
    fs::write(&stone, "BASE").unwrap();
    let mut store = Store::open(&dir.path().join("test.db")).unwrap();
    let oak = [("textures/stone.dds", "OAK"), ("meshes/oak.nif", "TREE")];
    let oak = import(&mut store, dir.path(), "Oak", &oak);
    let snow = import(
        &mut store,
        dir.path(),
        "Snow",
        &[("Textures/STONE.dds", "SNOW")],
    );
    store.choose_target(&data).unwrap();
    let both = save(&mut store, vec![oak.clone(), snow]);
    deploy(&mut store, Some(both));
    let one = save(&mut store, vec![oak]);
    deploy(&mut store, Some(one.clone()));
    deploy(&mut store, None);

    let found = events(&store);
    let kinds: Vec<_> = found
        .iter()
        .map(|e| (&*e.kind, &*e.subject, e.files))
        .collect();
    // Windows adds a prefix here that Atrium does not show.
    let folder = fs::canonicalize(&data).unwrap();
    let folder = folder.to_str().unwrap().trim_start_matches(r"\\?\");
    assert_eq!(
        kinds,
        [
            ("profile", "Default", 0),
            ("import", "Oak 1", 0),
            ("import", "Snow 1", 0),
            ("target", folder, 0),
            ("profile", "Default", 0),
            ("deploy", "Default", 2),
            ("profile", "Default", 0),
            ("deploy", "Default", 1),
            ("purge", "Default", 2),
        ]
    );
    assert!(found.iter().all(|e| e.outcome.as_deref() == Some("done")));
    assert!(found.iter().all(|e| e.ended >= Some(e.started)));
    assert_eq!(found[7].revision, Some(one.revision));
    assert_eq!(found[1].details["archive"], "Oak.zip");

    let past = store.events().file_history("textures/stone.dds").unwrap();
    let past: Vec<_> = past.into_iter().map(|past| past.change).collect();
    let source = |change: &FileChange| change.source.clone().unwrap_or_default();
    assert_eq!(
        past.iter().map(source).collect::<Vec<_>>(),
        ["", "Oak 1", "Snow 1"]
    );
    assert!(past.iter().all(|change| change.kind == Happened::Changed));
    // Each change starts from what the one before it left, and the last one brings back the first.
    assert_eq!(past[0].before, past[1].after);
    assert_eq!(past[1].before, past[2].after);
    assert_eq!(past[0].after, past[2].before);
    let tree = store.events().file_history("meshes/oak.nif").unwrap();
    let kinds: Vec<_> = tree.into_iter().map(|past| past.change.kind).collect();
    assert_eq!(kinds, [Happened::Removed, Happened::Added]);
    assert_eq!(fs::read_to_string(&stone).unwrap(), "BASE");
}

#[test]
fn work_that_was_stopped_or_failed_changed_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("Data");
    fs::create_dir_all(&data).unwrap();
    let mut store = Store::open(&dir.path().join("test.db")).unwrap();
    let oak = import(&mut store, dir.path(), "Oak", &[("a.dds", "OAK")]);
    let id = oak.variant_id.clone();
    store.choose_target(&data).unwrap();
    let target = save(&mut store, vec![oak]);
    assert_eq!(store.remove_version(&id).unwrap_err().code, "IN_USE");
    let plan = store.preview_deployment(Some(target.clone()), |_| true);
    let plan = plan.unwrap().id;
    let failure = store.apply_deployment(&plan, |progress| progress.stage != "Checking the folder");
    assert_eq!(failure.unwrap_err().code, "CANCELLED");
    let found = events(&store);
    let ends: Vec<_> = found[found.len() - 2..]
        .iter()
        .map(|e| (&*e.kind, e.outcome.as_deref().unwrap(), e.files))
        .collect();
    assert_eq!(ends, [("remove", "failed", 0), ("deploy", "cancelled", 0)]);
    assert!(store.events().file_history("a.dds").unwrap().is_empty());

    // Someone edits a file that Atrium manages, and keeps that.
    deploy(&mut store, Some(target));
    fs::write(data.join("a.dds"), "EDITED").unwrap();
    let plan = store.preview_deployment(None, |_| true).unwrap();
    assert_eq!(plan.blockers[0].code, "EXTERNAL_CHANGE");
    store
        .resolve_deployment(&plan.id, None, Resolution::Keep, |_| true)
        .unwrap();
    let last = events(&store).pop().unwrap();
    assert_eq!(last.kind, "resolve");
    assert_eq!(last.details["action"], "keep");
    assert_eq!(last.details["paths"], json!(["a.dds"]));
}
