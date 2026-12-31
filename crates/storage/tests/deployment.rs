use atrium_storage::{backups, Action, Metadata, Resolution, Row, Store, Target};
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipWriter};

struct Fixture {
    _dir: TempDir,
    data: PathBuf,
    db: PathBuf,
    store: Store,
    a: String,
    b: String,
}

fn archive(store: &mut Store, folder: &Path, name: &str, entries: &[(&str, &str)]) -> Row {
    let input = folder.join(format!("{name}.zip"));
    let mut zip = ZipWriter::new(File::create_new(&input).unwrap());
    for (path, body) in entries {
        zip.start_file(*path, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    let variant_id = store
        .import_zip(
            &input,
            Metadata {
                name: name.into(),
                version: "1".into(),
                category: String::new(),
                author: String::new(),
            },
            |_| true,
        )
        .unwrap()
        .variant_id;
    Row {
        variant_id,
        enabled: true,
    }
}
fn profile(id: &str) -> Target {
    Target {
        id: id.to_string(),
        revision: 2,
    }
}

/// Everything below a folder, with the contents of each file.
fn contents(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(contents(&path));
            found.insert(path, None);
        } else {
            found.insert(path.clone(), Some(fs::read(&path).unwrap()));
        }
    }
    found
}

impl Fixture {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let db = dir.path().join("atrium.db");
        let data = dir.path().join("Data");
        fs::create_dir_all(data.join("textures")).unwrap();
        fs::write(data.join("textures/stone.dds"), "BASE").unwrap();
        fs::write(data.join("notes.txt"), "UNRELATED").unwrap();
        let mut store = Store::open(&db).unwrap();
        let oak = archive(
            &mut store,
            dir.path(),
            "Oak",
            &[
                ("Data/textures/stone.dds", "OAK"),
                ("Data/meshes/oak.nif", "TREE"),
            ],
        );
        let snow = archive(
            &mut store,
            dir.path(),
            "Snow",
            &[("Textures/STONE.dds", "SNOW")],
        );
        let a = "default".to_string();
        store
            .execute(Action::Save {
                target: Target {
                    id: a.clone(),
                    revision: 1,
                },
                rows: vec![oak.clone(), snow.clone()],
                policy: None,
            })
            .unwrap();
        let b = store
            .execute(Action::Create {
                name: "Reversed".into(),
                source: Some(profile(&a)),
            })
            .unwrap()
            .selected_id
            .unwrap();
        store
            .execute(Action::Save {
                target: Target {
                    id: b.clone(),
                    revision: 1,
                },
                rows: vec![snow, oak],
                policy: None,
            })
            .unwrap();
        store.choose_target(&data).unwrap();
        Self {
            _dir: dir,
            db,
            data,
            store,
            a,
            b,
        }
    }
    fn texture(&self) -> PathBuf {
        self.data.join("textures/stone.dds")
    }
    fn tree(&self) -> PathBuf {
        self.data.join("meshes/oak.nif")
    }
    fn reopen(&mut self) {
        self.store = Store::open(&self.db).unwrap();
    }
    fn deploy_a(&mut self) {
        let plan = self
            .store
            .preview_deployment(Some(profile(&self.a)), |_| true)
            .unwrap();
        assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
        self.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
}

#[test]
fn deploy_switch_back_and_purge_across_restarts() {
    let mut f = Fixture::new();
    let first = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    assert_eq!(
        first
            .changes
            .iter()
            .map(|c| c.operation)
            .collect::<Vec<_>>(),
        ["add", "replace"]
    );
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
    assert!(!f.tree().exists());
    f.reopen();
    let state = f.store.apply_deployment(&first.id, |_| true).unwrap();
    assert_eq!(state.managed, 2);
    assert_eq!(state.deployed.unwrap().id, f.a);
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
    assert_eq!(fs::read(f.tree()).unwrap(), b"TREE");
    assert_eq!(
        f.store
            .apply_deployment(&first.id, |_| true)
            .unwrap_err()
            .code,
        "STALE_PLAN"
    );
    assert_eq!(
        f.store
            .execute(Action::Delete {
                target: profile(&f.a)
            })
            .unwrap_err()
            .code,
        "DEPLOYED"
    );
    assert_eq!(
        f.store.choose_target(&f.data).unwrap_err().code,
        "TARGET_IN_USE"
    );
    for (id, winner) in [(f.b.clone(), "OAK"), (f.a.clone(), "SNOW")] {
        f.reopen();
        let p = f
            .store
            .preview_deployment(Some(profile(&id)), |_| true)
            .unwrap();
        assert_eq!(
            p.changes.iter().map(|c| c.operation).collect::<Vec<_>>(),
            ["unchanged", "replace"]
        );
        let state = f.store.apply_deployment(&p.id, |_| true).unwrap();
        assert_eq!(state.deployed.unwrap().id, id);
        assert_eq!(fs::read_to_string(f.texture()).unwrap(), winner);
        assert_eq!(fs::read(f.tree()).unwrap(), b"TREE");
    }
    f.store
        .execute(Action::Delete {
            target: profile(&f.b),
        })
        .unwrap();
    let purge = f.store.preview_deployment(None, |_| true).unwrap();
    assert_eq!(
        purge
            .changes
            .iter()
            .map(|c| c.operation)
            .collect::<Vec<_>>(),
        ["remove", "restore"]
    );
    let state = f.store.apply_deployment(&purge.id, |_| true).unwrap();
    assert_eq!(state.managed, 0);
    assert!(state.deployed.is_none());
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
    assert!(!f.tree().exists());
    assert!(!f.data.join("meshes").exists());
    assert_eq!(fs::read(f.data.join("notes.txt")).unwrap(), b"UNRELATED");
    assert!(f
        .store
        .preview_deployment(None, |_| true)
        .unwrap()
        .changes
        .is_empty());
    // Only the original needs a backup. The library has the mods' files already.
    let backups = fs::read_dir(f.db.with_extension("library").join("backups")).unwrap();
    assert_eq!(backups.count(), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_folder_is_still_known_after_its_drive_was_reconnected() {
    use std::os::unix::fs::MetadataExt;
    let mut f = Fixture::new();
    f.deploy_a();
    let folder = fs::metadata(&f.data).unwrap().ino();
    Connection::open(&f.db)
        .unwrap()
        .execute(
            "UPDATE deployment SET identity=?1",
            [format!("999:{folder}:1")],
        )
        .unwrap();
    f.reopen();
    assert!(!f.store.deployment_state().unwrap().missing);
    let purge = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&purge.id, |_| true).unwrap();
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
}

#[test]
fn an_emptied_folder_gets_its_originals_back() {
    let mut f = Fixture::new();
    f.deploy_a();
    fs::remove_file(f.tree()).unwrap();
    fs::remove_file(f.texture()).unwrap();
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&p.id, |_| true).unwrap();
    assert_eq!(f.store.deployment_state().unwrap().managed, 0);
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
    assert!(!f.tree().exists());
}

#[test]
fn an_edit_of_a_file_that_was_never_replaced_stays() {
    let mut f = Fixture::new();
    // The folder already has what the mod supplies, so nothing is backed up.
    fs::write(f.texture(), "SNOW").unwrap();
    f.deploy_a();
    fs::write(f.texture(), "MY FILE").unwrap();
    for deploy in [false, true] {
        if deploy {
            let p = f.store.preview_deployment(Some(profile(&f.a)), |_| true);
            let p = p.unwrap();
            let codes: Vec<_> = p.blockers.iter().map(|b| &*b.code).collect();
            assert_eq!(codes, ["EXTERNAL_CHANGE"]);
            let done = f
                .store
                .resolve_deployment(&p.id, None, Resolution::Reclaim, |_| true);
            done.unwrap();
            f.deploy_a();
            assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
        }
        let p = f.store.preview_deployment(None, |_| true).unwrap();
        f.store.apply_deployment(&p.id, |_| true).unwrap();
        assert_eq!(fs::read(f.texture()).unwrap(), b"MY FILE");
        fs::write(f.texture(), "SNOW").unwrap();
        f.deploy_a();
        fs::write(f.texture(), "MY FILE").unwrap();
    }
}

/// Whether the library has a copy of a file that was in the folder.
fn has_backup(f: &Fixture, text: &str) -> bool {
    let folder = f.db.with_extension("library").join("backups");
    let mut files = fs::read_dir(folder).unwrap();
    files.any(|file| fs::read(file.unwrap().path()).unwrap() == text.as_bytes())
}

/// Every file of the library, by its contents. A damaged one has no name that fits.
fn blobs(f: &Fixture) -> BTreeMap<String, bool> {
    let folder = f.db.with_extension("library").join("blobs");
    let files = fs::read_dir(folder).unwrap().map(|file| file.unwrap());
    let read = files.map(|file| {
        let text = fs::read_to_string(file.path()).unwrap();
        let digest = Sha256::digest(&text);
        let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        (text, file.file_name() == digest.as_str())
    });
    read.collect()
}

#[test]
fn a_tool_that_writes_to_a_linked_file_does_not_damage_the_mod() {
    let mut f = Fixture::new();
    f.deploy_a();
    fs::write(f.tree(), "EDIT").unwrap();
    // It is the same file as the one in the library.
    assert_eq!(blobs(&f).get("EDIT"), Some(&false));
    let p = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    let codes: Vec<_> = p.blockers.iter().map(|b| &*b.code).collect();
    assert_eq!(codes, ["EXTERNAL_CHANGE"]);
    assert_eq!(blobs(&f).get("TREE"), Some(&true));
    assert!(!blobs(&f).contains_key("EDIT"));
    assert_eq!(fs::read(f.tree()).unwrap(), b"EDIT");

    // The mod's own file takes its place, and the edit is in the backups.
    f.store
        .resolve_deployment(&p.id, None, Resolution::Reclaim, |_| true)
        .unwrap();
    f.deploy_a();
    assert!(has_backup(&f, "EDIT"));
    assert_eq!(fs::read(f.tree()).unwrap(), b"TREE");
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&p.id, |_| true).unwrap();
    assert!(!f.tree().exists());
    assert!(blobs(&f).values().all(|good| *good));
}

#[test]
fn settings_and_files_without_an_archive_are_copied() {
    let mut f = Fixture::new();
    let ini = f.data.join("SKSE/Plugins/snow.INI");
    let settings = archive(
        &mut f.store,
        f.data.parent().unwrap(),
        "Settings",
        &[("SKSE/Plugins/snow.INI", "depth=1")],
    );
    let state = f.store.execute(Action::Load).unwrap();
    let profile_a = state.profiles.into_iter().find(|p| p.id == f.a).unwrap();
    f.store
        .execute(Action::Save {
            target: profile(&f.a),
            rows: profile_a.rows.into_iter().chain([settings]).collect(),
            policy: None,
        })
        .unwrap();
    let apply = |f: &mut Fixture, deployed: bool| {
        let target = deployed.then(|| Target {
            id: f.a.clone(),
            revision: 3,
        });
        let p = f.store.preview_deployment(target, |_| true).unwrap();
        assert!(p.blockers.is_empty(), "{:?}", p.blockers);
        f.store.apply_deployment(&p.id, |_| true).unwrap();
    };
    apply(&mut f, true);
    fs::write(&ini, "depth=2").unwrap();
    assert!(blobs(&f).values().all(|good| *good));
    fs::write(&ini, "depth=1").unwrap();
    apply(&mut f, false);

    // As if the mods had come from another manager.
    let archives = f.db.with_extension("library").join("archives");
    for file in fs::read_dir(archives).unwrap() {
        fs::remove_file(file.unwrap().path()).unwrap();
    }
    apply(&mut f, true);
    fs::write(f.tree(), "EDIT").unwrap();
    assert!(blobs(&f).values().all(|good| *good));
}

#[test]
fn a_log_that_skyrim_writes_blocks_nothing_and_a_purge_takes_it_away() {
    let mut f = Fixture::new();
    let plugins = f.data.join("SKSE/Plugins");
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("Old.log"), "mine").unwrap();
    let before = contents(&f.data);
    let files = [
        ("SKSE/Plugins/Fixes.LOG", "shipped"),
        ("SKSE/Plugins/Old.log", "shipped too"),
        ("SKSE/Plugins/Fixes.ini", "on=1"),
        ("SKSE/Plugins/Fixes.json", "{}"),
        ("SKSE/Plugins/Fixes.toml", "on=true"),
        ("SKSE/Plugins/Fixes.dll", "code"),
        ("Fixes.esp", "plugin"),
        ("Fixes.log", "not from SKSE"),
    ];
    let fixes = archive(&mut f.store, f.data.parent().unwrap(), "Fixes", &files);
    let rows = vec![fixes];
    let target = profile(&f.a);
    let policy = None;
    let save = Action::Save {
        target,
        rows,
        policy,
    };
    f.store.execute(save).unwrap();
    let target = || Target {
        id: "default".into(),
        revision: 3,
    };
    let blocked = |f: &mut Fixture, target| {
        let plan = f.store.preview_deployment(target, |_| true).unwrap();
        let blockers = plan.blockers.into_iter().map(|b| (b.code, b.path));
        (plan.id, blockers.collect::<Vec<_>>())
    };
    let apply = |f: &mut Fixture, target| {
        let (id, blockers) = blocked(f, target);
        assert_eq!(blockers, []);
        f.store.apply_deployment(&id, |_| true).unwrap();
    };
    apply(&mut f, Some(target()));

    // Older versions linked the log, so the library has what Skyrim wrote.
    let log = plugins.join("Fixes.LOG");
    let digest = Sha256::digest("shipped");
    let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    let blob = f.db.with_extension("library").join("blobs").join(digest);
    assert_eq!(fs::read(&blob).unwrap(), b"shipped");
    fs::remove_file(&log).unwrap();
    fs::hard_link(&blob, &log).unwrap();
    for text in ["first session", "second session"] {
        fs::write(&log, text).unwrap();
        fs::write(plugins.join("Old.log"), text).unwrap();
        apply(&mut f, Some(target()));
        assert_eq!(fs::read(&log).unwrap(), b"shipped");
        assert!(blobs(&f).values().all(|good| *good));
    }
    // Skyrim deletes one, and the player anything.
    fs::remove_file(plugins.join("Old.log")).unwrap();
    apply(&mut f, Some(target()));

    // Settings block nothing either. Everything else may be the player's own work.
    for (path, text) in &files[2..] {
        fs::write(f.data.join(path), "edited").unwrap();
        let mut changed = vec![("EXTERNAL_CHANGE".to_owned(), (*path).to_owned())];
        if [".ini", ".json", ".toml"]
            .iter()
            .any(|end| path.ends_with(end))
        {
            changed.clear();
        }
        assert_eq!(blocked(&mut f, Some(target())).1, changed);
        assert_eq!(blocked(&mut f, None).1, changed);
        fs::write(f.data.join(path), text).unwrap();
    }
    fs::write(&log, "third session").unwrap();
    fs::write(plugins.join("Old.log"), "third session").unwrap();
    apply(&mut f, None);
    assert_eq!(contents(&f.data), before);
}

#[test]
fn external_change_must_be_fresh_and_explicitly_kept_then_reclaimed() {
    let mut f = Fixture::new();
    f.deploy_a();
    fs::write(f.tree(), "MY FILE").unwrap();
    let old = f.store.preview_deployment(None, |_| true).unwrap();
    assert_eq!(old.blockers[0].code, "EXTERNAL_CHANGE");
    assert_eq!(
        f.store
            .apply_deployment(&old.id, |_| true)
            .unwrap_err()
            .code,
        "BLOCKED"
    );
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
    fs::write(f.tree(), "UPDATED").unwrap();
    let path = "meshes/oak.nif";
    assert_eq!(
        f.store
            .resolve_deployment(&old.id, Some(path), Resolution::Keep, |_| true)
            .unwrap_err()
            .code,
        "STALE_PLAN"
    );
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    assert!(f
        .store
        .resolve_deployment(&p.id, Some("notes.txt"), Resolution::Keep, |_| true)
        .is_err());
    let state = f
        .store
        .resolve_deployment(&p.id, Some(path), Resolution::Keep, |_| true)
        .unwrap();
    assert_eq!(state.released, [path]);
    assert_eq!(state.managed, 1);
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&p.id, |_| true).unwrap();
    assert_eq!(fs::read(f.tree()).unwrap(), b"UPDATED");
    f.reopen();
    let p = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    assert_eq!(p.blockers[0].action, Some(Resolution::Reclaim));
    f.store
        .resolve_deployment(&p.id, Some(path), Resolution::Reclaim, |_| true)
        .unwrap();
    f.deploy_a();
    assert_eq!(fs::read(f.tree()).unwrap(), b"TREE");
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&p.id, |_| true).unwrap();
    assert!(!f.tree().exists() && has_backup(&f, "UPDATED"));
}

#[test]
fn every_outside_change_can_be_kept_or_managed_again_at_once() {
    let mut f = Fixture::new();
    f.deploy_a();
    fs::write(f.tree(), "MY TREE").unwrap();
    fs::write(f.texture(), "MY STONE").unwrap();
    let old = f.store.preview_deployment(None, |_| true).unwrap();
    fs::write(f.tree(), "NEWER").unwrap();
    // Only what the preview showed can be settled, and none of it if anything changed.
    let failure = f
        .store
        .resolve_deployment(&old.id, None, Resolution::Keep, |_| true)
        .unwrap_err();
    assert_eq!(failure.code, "STALE_PLAN");
    assert_eq!(f.store.deployment_state().unwrap().managed, 2);

    let plan = f.store.preview_deployment(None, |_| true).unwrap();
    assert_eq!(plan.blockers.len(), 2);
    let state = f
        .store
        .resolve_deployment(&plan.id, None, Resolution::Keep, |_| true)
        .unwrap();
    assert_eq!(state.released, ["meshes/oak.nif", "textures/stone.dds"]);
    assert_eq!(state.managed, 0);

    let plan = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    assert_eq!(plan.blockers.len(), 2);
    let failure = f
        .store
        .resolve_deployment(&plan.id, None, Resolution::Keep, |_| true)
        .unwrap_err();
    assert_eq!(failure.code, "STALE_PLAN");
    let state = f
        .store
        .resolve_deployment(&plan.id, None, Resolution::Reclaim, |_| true)
        .unwrap();
    assert!(state.released.is_empty());
    f.deploy_a();
    let purge = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&purge.id, |_| true).unwrap();
    assert!(!f.tree().exists());
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
    assert!(has_backup(&f, "NEWER") && has_backup(&f, "MY STONE"));
}

#[test]
fn a_deployment_can_be_cancelled_until_its_first_file_moves() {
    let mut f = Fixture::new();
    // Adds and replaces a file, then removes and restores them.
    for target in [Some(profile(&f.a)), None] {
        let before = contents(&f.data);
        let managed = f.store.deployment_state().unwrap().managed;
        let mut cancelled = BTreeSet::new();
        for stop in 1.. {
            let plan = f
                .store
                .preview_deployment(target.clone(), |_| true)
                .unwrap();
            let (mut calls, mut asked, mut too_late) = (0, None, false);
            let result = f.store.apply_deployment(&plan.id, |progress| {
                calls += 1;
                assert!(progress.done <= progress.total);
                too_late |= !progress.cancellable;
                assert_ne!(progress.cancellable, too_late, "{}", progress.stage);
                if calls == stop {
                    asked = Some(progress.clone());
                }
                calls != stop && progress.cancellable
            });
            let asked = asked.unwrap();
            if !asked.cancellable {
                // Every answer from here on was no, and it still finished.
                assert_ne!(result.unwrap().managed, managed);
                assert_eq!((asked.stage, asked.done), ("Moving files into place", 0));
                break;
            }
            assert_eq!(result.unwrap_err().code, "CANCELLED");
            assert_eq!(contents(&f.data), before, "{}", asked.stage);
            let state = f.store.deployment_state().unwrap();
            assert!(state.recovery.is_none() && state.managed == managed);
            cancelled.insert(asked.stage);
        }
        assert!(cancelled.is_superset(&BTreeSet::from([
            "Backing up files",
            "Checking backups",
            "Checking the folder",
            "Copying files",
        ])));
        let compared = if target.is_some() {
            "Checking files"
        } else {
            "Checking deployed files"
        };
        assert!(cancelled.contains(compared));
    }
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
    assert!(!f.tree().exists());
}

#[test]
fn a_cancelled_preview_or_choice_changes_nothing() {
    let mut f = Fixture::new();
    f.deploy_a();
    fs::write(f.tree(), "MY FILE").unwrap();
    let plan = f.store.preview_deployment(None, |_| true).unwrap();
    let failure = f.store.preview_deployment(None, |_| false).unwrap_err();
    assert_eq!(failure.code, "CANCELLED");
    // So the earlier preview still counts.
    let mut settle = |go_on: bool| {
        f.store
            .resolve_deployment(&plan.id, None, Resolution::Keep, |_| go_on)
    };
    assert_eq!(settle(false).unwrap_err().code, "CANCELLED");
    assert_eq!(settle(true).unwrap().released, ["meshes/oak.nif"]);
}

#[test]
fn stale_directory_identity_and_revision_prevent_writes() {
    let mut f = Fixture::new();
    let p = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    fs::write(f.texture(), "NEW").unwrap();
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "STALE_PLAN"
    );
    assert!(!f.tree().exists());
    let p = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    f.store
        .execute(Action::Rename {
            target: profile(&f.a),
            name: "Changed".into(),
        })
        .unwrap();
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "STALE_PROFILE"
    );
    let p = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    fs::rename(&f.data, f.data.with_extension("moved")).unwrap();
    fs::create_dir_all(f.data.join("textures")).unwrap();
    fs::write(f.texture(), "NEW").unwrap();
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "TARGET_CHANGED"
    );
    assert!(!f.tree().exists());
}

#[test]
fn deletion_and_external_edits_to_unchanged_files_are_blockers() {
    let mut f = Fixture::new();
    f.deploy_a();
    let p = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    fs::remove_file(f.tree()).unwrap();
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "STALE_PLAN"
    );
    let p = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    assert_eq!(p.blockers[0].actual, None);
    assert!(p.blockers[0].expected.is_some());
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "BLOCKED"
    );
    assert!(!f.tree().exists());
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
}

#[test]
fn refuses_game_library_and_link_targets() {
    let mut f = Fixture::new();
    let library = f.db.with_extension("library");
    for path in [
        library.clone(),
        library.join("blobs"),
        f.data.parent().unwrap().to_path_buf(),
    ] {
        assert_eq!(
            f.store.choose_target(&path).unwrap_err().code,
            "INVALID_TARGET"
        );
    }
    fs::write(f.data.join("SkyrimSE.exe"), "sample").unwrap();
    assert_eq!(
        f.store.choose_target(&f.data).unwrap_err().code,
        "INVALID_TARGET"
    );
    #[cfg(unix)]
    {
        let alias = f.data.with_extension("link");
        std::os::unix::fs::symlink(&f.data, &alias).unwrap();
        assert_eq!(
            f.store.choose_target(&alias).unwrap_err().code,
            "INVALID_TARGET"
        );
    }
}

#[test]
fn missing_original_blocks_the_entire_purge() {
    let mut f = Fixture::new();
    f.deploy_a();
    let original = f.store.preview_deployment(None, |_| true).unwrap().changes[1]
        .after
        .clone()
        .unwrap();
    let backup =
        f.db.with_extension("library")
            .join("backups")
            .join(original);
    fs::write(&backup, "BROKEN").unwrap();
    let switch = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    assert!(switch.blockers.iter().any(|b| b.code == "BACKUP_MISSING"));
    assert_eq!(
        f.store
            .apply_deployment(&switch.id, |_| true)
            .unwrap_err()
            .code,
        "BLOCKED"
    );
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    assert!(p.blockers.iter().any(|b| b.code == "BACKUP_MISSING"));
    assert!(f.store.apply_deployment(&p.id, |_| true).is_err());
    assert_eq!(fs::read(f.tree()).unwrap(), b"TREE");
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
}

#[test]
fn interrupted_before_first_write_is_recoverable_and_protects_both_profiles() {
    let mut f = Fixture::new();
    f.deploy_a();
    let db = Connection::open(&f.db).unwrap();
    db.execute(
        "INSERT INTO deployment_operation VALUES(1,'interrupted',?1,'[\"textures/stone.dds\"]')",
        [&f.b],
    )
    .unwrap();
    f.reopen();
    let pending = f.store.deployment_state().unwrap().recovery.unwrap();
    assert_eq!(pending.paths, ["textures/stone.dds"]);
    assert!(!pending.review);
    assert_eq!(
        f.store.preview_deployment(None, |_| true).unwrap_err().code,
        "RECOVERY_REQUIRED"
    );
    assert!(f
        .store
        .execute(Action::Delete {
            target: profile(&f.b)
        })
        .is_err());
    assert!(f
        .store
        .execute(Action::Rename {
            target: profile(&f.a),
            name: "Edited".into()
        })
        .is_err());
    let version = f.store.execute(Action::Load).unwrap().variants[0]
        .id
        .clone();
    assert_eq!(
        f.store.remove_version(&version).unwrap_err().code,
        "RECOVERY_REQUIRED"
    );
    assert_eq!(
        f.store
            .recover_deployment("wrong", |_| true)
            .unwrap_err()
            .code,
        "STALE_PLAN"
    );
    let state = f.store.recover_deployment(&pending.id, |_| true).unwrap();
    assert!(state.recovery.is_none());
    assert_eq!(state.deployed.unwrap().id, f.a);
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
    assert_eq!(
        f.store
            .preview_deployment(None, |_| true)
            .unwrap()
            .changes
            .len(),
        2
    );
}

#[test]
fn latest_preview_wins_and_concurrent_writers_cannot_start() {
    let mut f = Fixture::new();
    let old = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    let mut other = Store::open(&f.db).unwrap();
    let p = other
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    assert_eq!(
        f.store
            .apply_deployment(&old.id, |_| true)
            .unwrap_err()
            .code,
        "STALE_PLAN"
    );
    let lock = File::options()
        .read(true)
        .write(true)
        .open(f.db.with_extension("library").join("writer.lock"))
        .unwrap();
    lock.try_lock().unwrap();
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "LIBRARY_BUSY"
    );
    assert!(!f.tree().exists());
    // An operation that is about to finish is worth a short wait.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(30));
        drop(lock);
    });
    f.store.apply_deployment(&p.id, |_| true).unwrap();
}

#[test]
fn redeploy_changed_profile_restores_files_dropped_from_mod_list() {
    let mut f = Fixture::new();
    f.deploy_a();
    let state = f.store.execute(Action::Load).unwrap();
    let mut rows = state
        .profiles
        .iter()
        .find(|p| p.id == f.a)
        .unwrap()
        .rows
        .clone();
    rows[0].enabled = false;
    f.store
        .execute(Action::Save {
            target: profile(&f.a),
            rows,
            policy: None,
        })
        .unwrap();
    assert_eq!(
        f.store
            .deployment_state()
            .unwrap()
            .deployed
            .unwrap()
            .revision,
        2
    );
    let p = f
        .store
        .preview_deployment(
            Some(Target {
                id: f.a.clone(),
                revision: 3,
            }),
            |_| true,
        )
        .unwrap();
    assert_eq!(
        p.changes.iter().map(|c| c.operation).collect::<Vec<_>>(),
        ["remove", "unchanged"]
    );
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap().managed,
        1
    );
    assert!(!f.tree().exists());
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&p.id, |_| true).unwrap();
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
}

#[test]
fn first_unchanged_file_survives_switch_and_purge() {
    let mut f = Fixture::new();
    fs::write(f.texture(), "SNOW").unwrap();
    f.deploy_a();
    let switch = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    f.store.apply_deployment(&switch.id, |_| true).unwrap();
    let purge = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&purge.id, |_| true).unwrap();
    assert_eq!(fs::read(f.texture()).unwrap(), b"SNOW");
}

#[test]
fn damaged_library_source_never_writes_a_partial_deployment() {
    let mut f = Fixture::new();
    let p = f
        .store
        .preview_deployment(Some(profile(&f.a)), |_| true)
        .unwrap();
    let object = p.changes[1].after.clone().unwrap();
    fs::write(
        f.db.with_extension("library").join("blobs").join(object),
        "CORRUPT",
    )
    .unwrap();
    assert!(f.store.apply_deployment(&p.id, |_| true).is_err());
    assert_eq!(fs::read(f.texture()).unwrap(), b"BASE");
    assert!(!f.tree().exists());
}

#[cfg(unix)]
#[test]
fn parent_symlink_on_purge_is_a_blocker() {
    use std::os::unix::fs::symlink;
    let mut f = Fixture::new();
    f.deploy_a();
    let other = f.data.join("elsewhere");
    fs::rename(f.data.join("meshes"), &other).unwrap();
    symlink(&other, f.data.join("meshes")).unwrap();
    let p = f.store.preview_deployment(None, |_| true).unwrap();
    assert!(p.blockers.iter().any(|b| b.code == "TARGET_LINK"));
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "BLOCKED"
    );
    assert_eq!(fs::read(other.join("oak.nif")).unwrap(), b"TREE");
}

#[test]
fn a_mod_cannot_create_a_target_that_locks_out_recovery() {
    let mut f = Fixture::new();
    let launcher = archive(
        &mut f.store,
        f.data.parent().unwrap(),
        "Launcher",
        &[
            ("fake.txt", "fake"),
            (
                "fomod/ModuleConfig.xml",
                r#"<config><moduleName>Launcher</moduleName><requiredInstallFiles>
                <file source="fake.txt" destination="SKYRIMSE.EXE"/>
                </requiredInstallFiles></config>"#,
            ),
        ],
    );
    f.store
        .execute(Action::Save {
            target: profile(&f.a),
            rows: vec![launcher],
            policy: None,
        })
        .unwrap();
    let p = f
        .store
        .preview_deployment(
            Some(Target {
                id: f.a.clone(),
                revision: 3,
            }),
            |_| true,
        )
        .unwrap();
    assert_eq!(p.blockers[0].code, "GAME_EXECUTABLE");
    assert_eq!(
        f.store.apply_deployment(&p.id, |_| true).unwrap_err().code,
        "BLOCKED"
    );
    assert!(!f.data.join("SKYRIMSE.EXE").exists());
    assert!(f.store.deployment_state().unwrap().recovery.is_none());
}

#[test]
fn a_test_folder_that_is_gone_can_be_forgotten() {
    let mut f = Fixture::new();
    f.deploy_a();
    let aside = f.data.with_extension("aside");
    assert!(!f.store.deployment_state().unwrap().missing);
    assert_eq!(f.store.forget_target().unwrap_err().code, "TARGET_FOUND");

    fs::rename(&f.data, &aside).unwrap();
    f.reopen();
    let state = f.store.deployment_state().unwrap();
    assert!(state.missing);
    assert_eq!(state.managed, 2);
    // Putting the folder back is still enough.
    fs::rename(&aside, &f.data).unwrap();
    assert!(!f.store.deployment_state().unwrap().missing);
    assert_eq!(
        f.store
            .preview_deployment(None, |_| true)
            .unwrap()
            .changes
            .len(),
        2
    );

    fs::rename(&f.data, &aside).unwrap();
    let state = f.store.forget_target().unwrap();
    assert!(state.folder.is_none() && state.deployed.is_none() && !state.missing);
    assert_eq!(state.managed, 0);
    assert_eq!(fs::read(aside.join("textures/stone.dds")).unwrap(), b"SNOW");
    assert_eq!(f.store.forget_target().unwrap_err().code, "NO_TARGET");

    // Everything that the lost folder blocked works again.
    f.store
        .execute(Action::Delete {
            target: profile(&f.a),
        })
        .unwrap();
    fs::create_dir(&f.data).unwrap();
    f.store.choose_target(&f.data).unwrap();
    let plan = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    f.store.apply_deployment(&plan.id, |_| true).unwrap();
    assert_eq!(fs::read(f.texture()).unwrap(), b"OAK");
    let purge = f.store.preview_deployment(None, |_| true).unwrap();
    f.store.apply_deployment(&purge.id, |_| true).unwrap();
    assert_eq!(fs::read_dir(&f.data).unwrap().count(), 0);
}

#[test]
fn an_interrupted_deployment_can_be_forgotten_with_its_folder() {
    let mut f = Fixture::new();
    f.deploy_a();
    let db = Connection::open(&f.db).unwrap();
    db.execute(
        "INSERT INTO deployment_operation VALUES(1,'interrupted',?1,'[\"textures/stone.dds\"]')",
        [&f.b],
    )
    .unwrap();
    db.execute(
        "INSERT INTO file_journal(id,payload) VALUES('interrupted','{}')",
        [],
    )
    .unwrap();
    fs::remove_dir_all(&f.data).unwrap();
    assert_eq!(
        f.store
            .recover_deployment("interrupted", |_| true)
            .unwrap_err()
            .code,
        "TARGET_CHANGED"
    );
    let state = f.store.forget_target().unwrap();
    assert!(state.recovery.is_none() && state.folder.is_none());
    f.store
        .execute(Action::Rename {
            target: profile(&f.a),
            name: "Edited".into(),
        })
        .unwrap();
    fs::create_dir(&f.data).unwrap();
    f.store.choose_target(&f.data).unwrap();
    let plan = f
        .store
        .preview_deployment(Some(profile(&f.b)), |_| true)
        .unwrap();
    f.store.apply_deployment(&plan.id, |_| true).unwrap();
}

#[test]
fn renaming_a_deployed_profile_does_not_make_the_deployment_outdated() {
    let mut f = Fixture::new();
    f.deploy_a();
    let at = |revision| Target {
        id: "default".into(),
        revision,
    };
    let rename = |revision, name: &str| Action::Rename {
        target: at(revision),
        name: name.into(),
    };
    let save = Action::Save {
        target: at(3),
        rows: vec![],
        policy: None,
    };
    // Only the save changes files, so from then on an earlier version is deployed.
    for (action, saved) in [(rename(2, "First"), 3), (save, 4), (rename(4, "Second"), 5)] {
        let view = f.store.execute(action).unwrap();
        assert_eq!(view.profiles[0].revision, saved);
        let deployed = f.store.deployment_state().unwrap().deployed.unwrap();
        assert_eq!(deployed.revision, 3);
    }
}

/// How the catalogue is when a backup of it comes back.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Present {
    Fine,
    Damaged,
    /// Atrium started with a new one before the backup came back.
    Gone,
}
const ALL: [Present; 3] = [Present::Fine, Present::Damaged, Present::Gone];
impl Fixture {
    /// Restores the only backup, like Settings and the screen of a library that does not open.
    fn restore(&mut self, present: Present) {
        // Nothing has the catalogue open while it is damaged or replaced.
        self.store = Store::open(&self._dir.path().join("other.db")).unwrap();
        if present == Present::Damaged {
            fs::write(&self.db, "x".repeat(50_000)).unwrap();
            let failure = Store::open(&self.db).err().unwrap();
            assert_eq!(failure.code, "DAMAGED_DATABASE");
        }
        if present == Present::Gone {
            fs::remove_file(&self.db).unwrap();
            drop(Store::open(&self.db).unwrap());
        }
        let copies = backups::list(&self.db);
        assert_eq!(copies.len(), 1);
        backups::restore_next_time(&self.db, &copies[0].name).unwrap();
        self.reopen();
    }
    fn purge(&mut self) -> atrium_storage::DeploymentState {
        let plan = self.store.preview_deployment(None, |_| true).unwrap();
        assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
        self.store.apply_deployment(&plan.id, |_| true).unwrap()
    }
}

#[test]
fn an_older_backup_still_knows_what_is_in_the_folder() {
    for present in ALL {
        let mut f = Fixture::new();
        let before = contents(&f.data);
        assert!(f.store.look_after().unwrap());
        f.deploy_a();
        assert_ne!(contents(&f.data), before);

        f.restore(present);
        let state = f.store.deployment_state().unwrap();
        let deployed = state.deployed.unwrap();
        assert_eq!((deployed.id.as_str(), state.managed), (f.a.as_str(), 2));
        // The profile may have been different then, although it has the same number.
        assert_ne!(deployed.revision, 2, "{present:?}");
        // The record next to the catalogue must not say otherwise if that one breaks later.
        let record = Connection::open(f.db.with_extension("deployed")).unwrap();
        let sql = "SELECT revision FROM deployment";
        let noted: i64 = record.query_row(sql, [], |r| r.get(0)).unwrap();
        assert_eq!(noted, deployed.revision, "{present:?}");
        drop(record);
        // The original is still the original after another deployment.
        f.deploy_a();
        let deployed = f.store.deployment_state().unwrap().deployed.unwrap();
        assert_eq!(deployed.revision, 2);
        f.purge();
        assert_eq!(contents(&f.data), before, "{present:?}");
    }
}

#[test]
fn a_backup_from_after_the_deployment_changes_nothing_about_it() {
    for present in ALL {
        let mut f = Fixture::new();
        let before = contents(&f.data);
        f.deploy_a();
        assert!(f.store.look_after().unwrap());
        f.restore(present);
        let state = f.store.deployment_state().unwrap();
        // The new catalogue did not know the profile, so Atrium offers to deploy it again.
        let revision = if present == Present::Gone { 0 } else { 2 };
        let deployed = state.deployed.unwrap();
        assert_eq!((deployed.revision, state.managed), (revision, 2));
        f.purge();
        assert_eq!(contents(&f.data), before, "{present:?}");
    }
}

#[test]
fn a_backup_does_not_bring_back_a_deployment_that_was_purged() {
    for present in ALL {
        let mut f = Fixture::new();
        f.deploy_a();
        assert!(f.store.look_after().unwrap());
        f.purge();
        fs::write(f.texture(), "NEW ORIGINAL").unwrap();
        let before = contents(&f.data);
        f.restore(present);
        let state = f.store.deployment_state().unwrap();
        assert!(state.deployed.is_none() && state.managed == 0);
        f.deploy_a();
        f.purge();
        assert_eq!(contents(&f.data), before, "{present:?}");
    }
}

#[test]
fn files_of_a_profile_that_the_backup_does_not_have_can_be_purged() {
    for present in ALL {
        let mut f = Fixture::new();
        let before = contents(&f.data);
        assert!(f.store.look_after().unwrap());
        let action = Action::Create {
            name: "Later".into(),
            source: Some(profile(&f.a)),
        };
        let id = f.store.execute(action).unwrap().selected_id.unwrap();
        let target = Target { id, revision: 1 };
        let plan = f.store.preview_deployment(Some(target), |_| true).unwrap();
        f.store.apply_deployment(&plan.id, |_| true).unwrap();

        f.restore(present);
        let state = f.store.deployment_state().unwrap();
        assert!(state.deployed.is_none() && state.managed == 2);
        let data = f.data.clone();
        let refused = f.store.choose_target(&data).unwrap_err();
        assert_eq!(refused.code, "TARGET_IN_USE");
        f.purge();
        assert_eq!(contents(&f.data), before, "{present:?}");
    }
}

/// The drive fails in the middle of a deployment, which is when a catalogue most likely breaks.
#[test]
fn a_deployment_that_never_ended_can_be_undone_after_a_backup_came_back() {
    // Files are moving, or all are in place and only their record is missing.
    for moment in [("Moving files into place", 1), ("Cleaning up", 0)] {
        for present in ALL {
            let mut f = Fixture::new();
            let before = contents(&f.data);
            assert!(f.store.look_after().unwrap());
            let plan = f
                .store
                .preview_deployment(Some(profile(&f.a)), |_| true)
                .unwrap();
            let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                f.store.apply_deployment(&plan.id, |progress| {
                    let (stage, done) = moment;
                    let is_now = progress.stage == stage && progress.done >= done;
                    assert!(!is_now, "Atrium ends here");
                    true
                })
            }));
            assert!(died.is_err());
            assert_ne!(contents(&f.data), before);

            f.restore(present);
            let recovery = f.store.deployment_state().unwrap().recovery.unwrap();
            let state = f.store.recover_deployment(&recovery.id, |_| true).unwrap();
            assert!(state.deployed.is_none() && state.managed == 0);
            assert_eq!(contents(&f.data), before, "{moment:?} {present:?}");
        }
    }
}

#[test]
fn an_interrupted_purge_is_not_called_a_deployment() {
    let mut f = Fixture::new();
    f.deploy_a();
    let deployed = contents(&f.data);
    for target in [None, Some(profile(&f.b))] {
        let purge = target.is_none();
        let id = f.store.preview_deployment(target, |_| true).unwrap().id;
        let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            f.store.apply_deployment(&id, |progress| {
                assert_ne!(progress.stage, "Cleaning up", "Atrium ends here");
                true
            })
        }));
        assert!(died.is_err());
        f.reopen();
        let recovery = f.store.deployment_state().unwrap().recovery.unwrap();
        assert_eq!(recovery.purge, purge);
        f.store.recover_deployment(&recovery.id, |_| true).unwrap();
        assert_eq!(contents(&f.data), deployed);
    }
}

#[test]
fn no_file_moves_without_a_record_of_the_originals() {
    let mut f = Fixture::new();
    let before = contents(&f.data);
    // Nothing can be written there.
    let blocked = f.db.with_extension("deployed-partial");
    fs::create_dir(&blocked).unwrap();
    let target = profile(&f.a);
    for _ in 0..2 {
        let plan = f.store.preview_deployment(Some(target.clone()), |_| true);
        let id = plan.unwrap().id;
        assert!(f.store.apply_deployment(&id, |_| true).is_err());
        assert_eq!(contents(&f.data), before);
        assert!(f.store.deployment_state().unwrap().recovery.is_none());
    }
    fs::remove_dir(&blocked).unwrap();
    f.deploy_a();
    f.purge();
    assert_eq!(contents(&f.data), before);
}

/// Skyrim crashes at the start if a folder has too long a path, even if it is empty.
#[test]
fn a_deployment_takes_the_folders_away_that_nothing_needs_any_more() {
    let mut f = Fixture::new();
    let deep = format!("meshes/{}leaf.nif", "a folder with a long name/".repeat(12));
    let leaf = archive(&mut f.store, f._dir.path(), "Leaf", &[(&deep, "LEAF")]);
    let deep = f.data.join(&deep);
    let target = profile(&f.b);
    let rows = vec![leaf];
    let policy = None;
    let save = Action::Save {
        target,
        rows,
        policy,
    };
    f.store.execute(save).unwrap();
    // These were there before, so they stay.
    fs::create_dir_all(f.data.join("sound/fx")).unwrap();
    let before = contents(&f.data);
    let deploy = |f: &mut Fixture, id: Option<&str>| {
        let target = id.map(|id| Target {
            revision: if id == f.b { 3 } else { 2 },
            id: id.into(),
        });
        let plan = f.store.preview_deployment(target, |_| true).unwrap();
        f.store.apply_deployment(&plan.id, |_| true).unwrap();
    };
    let [a, b] = [f.a.clone(), f.b.clone()];
    f.deploy_a();
    let with_a = contents(&f.data);
    deploy(&mut f, Some(&b));
    assert_eq!(fs::read(&deep).unwrap(), b"LEAF");
    assert!(!f.tree().exists());
    deploy(&mut f, Some(&a));
    assert_eq!(contents(&f.data), with_a);
    assert!(
        f.data.join("meshes").exists() && !f.data.join("meshes/a folder with a long name").exists()
    );

    // What somebody else puts there stays, and the folder goes as soon as it can.
    fs::write(f.data.join("meshes/mine.txt"), "MINE").unwrap();
    deploy(&mut f, None);
    assert!(f.data.join("meshes/mine.txt").exists());
    f.reopen();
    fs::remove_file(f.data.join("meshes/mine.txt")).unwrap();
    f.deploy_a();
    deploy(&mut f, None);
    assert_eq!(contents(&f.data), before);

    // Atrium ended between the last file and the folders, which a deployment without changes fixes.
    deploy(&mut f, Some(&b));
    deploy(&mut f, Some(&a));
    fs::create_dir_all(deep.parent().unwrap()).unwrap();
    let db = Connection::open(&f.db).unwrap();
    let folders = deep
        .parent()
        .unwrap()
        .strip_prefix(&f.data)
        .unwrap()
        .ancestors();
    for folder in folders.filter(|folder| folder.components().count() > 1) {
        let path = folder.to_str().unwrap().replace('\\', "/");
        db.execute("INSERT INTO created_dirs VALUES(?1)", [path])
            .unwrap();
    }
    drop(db);
    f.reopen();
    deploy(&mut f, Some(&a));
    assert_eq!(contents(&f.data), with_a);
    deploy(&mut f, None);
    assert_eq!(contents(&f.data), before);
}
