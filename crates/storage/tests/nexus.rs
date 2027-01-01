use atrium_storage::{
    nexus::{NewerFile, Outcome, Source},
    Action, Metadata, Store,
};
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipWriter};

fn setup() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let store = Store::open(&dir.path().join("local.db")).unwrap();
    (dir, store)
}
fn make(dir: &Path, name: &str, entries: &[(&str, &str)]) -> PathBuf {
    let path = dir.join(name);
    let mut zip = ZipWriter::new(File::create(&path).unwrap());
    for (name, content) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}
fn import(store: &mut Store, zip: &Path, name: &str, version: &str) -> String {
    let details = Metadata {
        name: name.into(),
        version: version.into(),
        category: String::new(),
        author: String::new(),
    };
    store.import_zip(zip, details, |_| true).unwrap().variant_id
}
fn page(store: &Store, id: &str) -> Option<(u32, Option<u32>)> {
    let sources = store.nexus_sources(None).unwrap();
    let source = sources.into_iter().find(|s| s.variant_id == id)?;
    Some((source.mod_id, source.file_id))
}

#[test]
fn imports_note_the_page_and_keep_it_for_new_versions() {
    let (dir, mut store) = setup();
    let first = make(
        dir.path(),
        "Pines-48213-1-0-1600000000.zip",
        &[("a.esp", "1")],
    );
    let first = import(&mut store, &first, "Pines", "1.0");
    assert_eq!(page(&store, &first), Some((48213, None)));

    let second = make(dir.path(), "renamed.zip", &[("a.esp", "2")]);
    let second = import(&mut store, &second, "pines", "2.0");
    assert_eq!(page(&store, &second), Some((48213, None)));

    let other = make(dir.path(), "other.zip", &[("b.esp", "1")]);
    let beside = dir.path().join("other.zip.meta");
    let other_id = import(&mut store, &other, "Other", "1");
    assert_eq!(page(&store, &other_id), None);
    // The same archive again, now with the file that Mod Organizer keeps beside it.
    fs::write(&beside, "[General]\nmodID=77\nfileID=900\n").unwrap();
    assert_eq!(import(&mut store, &other, "Other", "1"), other_id);
    assert_eq!(page(&store, &other_id), Some((77, Some(900))));
    // What is known exactly stays.
    fs::write(&beside, "[General]\nmodID=78\nfileID=901\n").unwrap();
    import(&mut store, &other, "Other", "1");
    assert_eq!(page(&store, &other_id), Some((77, Some(900))));
}

#[test]
fn installers_name_their_page_only_as_the_website() {
    let (dir, mut store) = setup();
    let page_of = "https://www.nexusmods.com/skyrimspecialedition/mods/";
    let zip = make(
        dir.path(),
        "a.zip",
        &[
            ("a.esp", "1"),
            (
                "Pines/FOMOD/Info.xml",
                &format!("<fomod><Description>Needs {page_of}1234</Description><Website>{page_of}48213</Website></fomod>"),
            ),
        ],
    );
    let id = import(&mut store, &zip, "Pines", "1");
    assert_eq!(page(&store, &id), Some((48213, None)));
    let zip = make(
        dir.path(),
        "b.zip",
        &[
            ("a.esp", "1"),
            (
                "fomod/info.xml",
                &format!("<fomod><Description>{page_of}1234</Description></fomod>"),
            ),
        ],
    );
    let id = import(&mut store, &zip, "Oaks", "1");
    assert_eq!(page(&store, &id), None);
}

#[test]
fn sources_change_and_outcomes_last_until_then() {
    let (dir, mut store) = setup();
    let zip = make(
        dir.path(),
        "Pines-48213-1-0-1600000000.zip",
        &[("a.esp", "1")],
    );
    let id = import(&mut store, &zip, "Pines", "1.0");
    let [before] = <[Source; 1]>::try_from(store.nexus_sources(None).unwrap()).unwrap();
    assert_eq!(
        before.filename.as_deref(),
        Some("Pines-48213-1-0-1600000000.zip")
    );
    let found = Source {
        file_id: Some(900),
        checked: Some(1_700_000_000),
        outcome: Some(Outcome::Newer {
            file_id: 901,
            name: "Pines".into(),
            version: "1.1".into(),
            uploaded: 1_650_000_000,
            about: Some("For 1.6.1170".into()),
            before: vec![NewerFile {
                file_id: 899,
                name: "Pines".into(),
                version: "1.0.5".into(),
                uploaded: 1_640_000_000,
                about: None,
            }],
        }),
        ..before
    };
    store
        .save_nexus_outcomes(std::slice::from_ref(&found))
        .unwrap();
    assert_eq!(
        store.nexus_sources(None).unwrap(),
        std::slice::from_ref(&found)
    );

    assert_eq!(
        store.updated_name(48213, 901).unwrap().as_deref(),
        Some("Pines")
    );
    assert_eq!(store.updated_name(48213, 902).unwrap(), None);

    store.ignore_update(&id, true).unwrap();
    assert_eq!(store.nexus_sources(None).unwrap()[0].ignored, Some(901));
    store.ignore_update(&id, false).unwrap();
    assert_eq!(store.nexus_sources(None).unwrap()[0].ignored, None);

    // The profile does not use this version yet.
    assert_eq!(store.nexus_sources(Some("default")).unwrap(), []);
    let row = atrium_storage::Row {
        variant_id: id.clone(),
        enabled: false,
    };
    let target = atrium_storage::Target {
        id: "default".into(),
        revision: 1,
    };
    let save = Action::Save {
        target,
        rows: vec![row],
        policy: None,
    };
    store.execute(save).unwrap();
    assert_eq!(store.nexus_sources(Some("default")).unwrap().len(), 1);

    // A result that comes in after the user picked another page is dropped.
    store.set_nexus_source(&id, Some((7, None))).unwrap();
    store.save_nexus_outcomes(&[found]).unwrap();
    let [after] = <[Source; 1]>::try_from(store.nexus_sources(None).unwrap()).unwrap();
    assert_eq!(
        (after.mod_id, after.file_id, after.checked, after.outcome),
        (7, None, None, None)
    );

    store.set_nexus_source(&id, None).unwrap();
    assert_eq!(store.nexus_sources(None).unwrap(), []);
    let missing = store
        .set_nexus_source("nothing", Some((7, None)))
        .unwrap_err();
    assert_eq!(missing.code, "MISSING_VERSION");
    assert_eq!(
        store.archive_path("nothing").unwrap_err().code,
        "MISSING_VERSION"
    );
    assert_eq!(
        fs::read(store.archive_path(&id).unwrap()).unwrap(),
        fs::read(zip).unwrap()
    );
    assert!(store.downloads_folder().unwrap().is_dir());
}

#[test]
fn older_databases_learn_the_pages_of_their_archives() {
    let (dir, mut store) = setup();
    let zip = make(
        dir.path(),
        "Pines-48213-1-0-1600000000.zip",
        &[("a.esp", "1")],
    );
    let id = import(&mut store, &zip, "Pines", "1.0");
    drop(store);
    let path = dir.path().join("local.db");
    rusqlite::Connection::open(&path)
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
    let store = Store::open(&path).unwrap();
    assert_eq!(page(&store, &id), Some((48213, None)));
}
