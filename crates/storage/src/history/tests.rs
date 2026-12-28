use super::*;
use std::path::PathBuf;
use tempfile::{tempdir, TempDir};

fn version(mod_id: &str, version: &str) -> Version {
    Version {
        variant_id: format!("{mod_id}-{version}"),
        mod_id: mod_id.into(),
        name: mod_id.to_uppercase(),
        version: version.into(),
    }
}
fn state(mods: &[(&str, &str, bool)], plugins: &[(&str, bool)]) -> State {
    let mods = mods.iter().map(|(id, v, on)| (version(id, v), *on));
    let plugins = plugins.iter().map(|(name, on)| ((*name).to_owned(), *on));
    State {
        mods: mods.collect(),
        plugins: plugins.collect(),
        ..State::default()
    }
}

#[test]
fn a_comparison_names_the_least_that_has_to_change() {
    let mut old = state(
        &[
            ("a", "1", true),
            ("b", "1", true),
            ("c", "1", false),
            ("d", "1", true),
            ("e", "1", true),
        ],
        &[("One.esp", true), ("two.esp", true), ("three.esp", false)],
    );
    old.rules.push(Rule {
        before: "a".into(),
        after: "b".into(),
    });
    old.winners = BTreeMap::from([
        ("x.dds".into(), "a-1".into()),
        ("y.dds".into(), "b-1".into()),
    ]);
    let mut new = state(
        // E moved to the front, B went, C is on, D has a new version and F is new.
        &[
            ("e", "1", true),
            ("a", "1", true),
            ("c", "1", true),
            ("d", "2", true),
            ("f", "1", false),
        ],
        &[("two.esp", false), ("one.esp", true), ("three.esp", false)],
    );
    new.rules.push(Rule {
        before: "e".into(),
        after: "a".into(),
    });
    new.winners = BTreeMap::from([("x.dds".into(), "e-1".into())]);
    let text = |names: &[&str]| {
        names
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>()
    };
    let difference = old.compare(&new);
    assert_eq!(
        difference,
        Difference {
            mods: Changes {
                added: text(&["F 1"]),
                removed: text(&["B 1"]),
                on: text(&["C 1"]),
                off: text(&[]),
                moved: text(&["E 1"]),
            },
            updated: vec![Updated {
                name: "D".into(),
                from: "1".into(),
                to: "2".into(),
            }],
            rules_added: vec![("E".into(), "A".into())],
            hidden: vec![],
            shown: vec![],
            rules_removed: vec![("A".into(), "B".into())],
            winners: vec![
                Winner {
                    path: "x.dds".into(),
                    from: Some("A 1".into()),
                    to: Some("E 1".into()),
                },
                Winner {
                    path: "y.dds".into(),
                    from: Some("B 1".into()),
                    to: None,
                },
            ],
            plugins: Changes {
                off: text(&["two.esp"]),
                moved: text(&["two.esp"]),
                ..Changes::default()
            },
        }
    );
    assert_eq!(new.compare(&new), Difference::default());
    assert!(new.compare(&new).counts().is_empty());
    assert_eq!(difference.counts()["rules"], 2);
}

#[test]
fn as_few_as_possible_have_moved() {
    // Every order of six things, against trying out every subset.
    fn orders(left: Vec<usize>, start: Vec<usize>, all: &mut Vec<Vec<usize>>) {
        if left.is_empty() {
            return all.push(start);
        }
        for at in 0..left.len() {
            let (mut left, mut start) = (left.clone(), start.clone());
            start.push(left.remove(at));
            orders(left, start, all);
        }
    }
    let mut all = Vec::new();
    orders((0..6).collect(), Vec::new(), &mut all);
    assert_eq!(all.len(), 720);
    for order in all {
        let stays = in_place(&order);
        let kept: Vec<_> = order.iter().zip(&stays).filter(|(_, s)| **s).collect();
        assert!(
            kept.windows(2).all(|pair| pair[0].0 < pair[1].0),
            "{order:?}"
        );
        let best = (0u32..64).filter(|set| {
            let chosen: Vec<_> = (0..6).filter(|at| set & (1 << at) != 0).collect();
            chosen
                .windows(2)
                .all(|pair| order[pair[0]] < order[pair[1]])
        });
        let best = best.map(u32::count_ones).max().unwrap();
        assert_eq!(kept.len(), best as usize, "{order:?}");
    }
    assert!(in_place(&[]).is_empty());
}

fn library() -> (TempDir, PathBuf, Store) {
    let dir = tempdir().unwrap();
    let path = dir.path().join("test.db");
    let store = Store::open(&path).unwrap();
    for (id, version) in [("oak", "1"), ("oak", "2"), ("snow", "1"), ("pine", "1")] {
        let sql = "INSERT INTO variants VALUES(?1,?2,?2,?3,'','')";
        let variant = format!("{id}-{version}");
        store.0.execute(sql, params![variant, id, version]).unwrap();
    }
    (dir, path, store)
}
fn target(store: &mut Store, id: &str) -> Target {
    let view = store.execute(Action::Load).unwrap();
    let profile = view.profiles.into_iter().find(|p| p.id == id).unwrap();
    Target {
        id: profile.id,
        revision: profile.revision,
    }
}
fn save(store: &mut Store, rows: &[(&str, bool)]) {
    let rows = rows.iter().map(|(id, enabled)| Row {
        variant_id: (*id).into(),
        enabled: *enabled,
    });
    let rows = rows.collect();
    let target = target(store, "default");
    let policy = None;
    store
        .execute(Action::Save {
            target,
            rows,
            policy,
        })
        .unwrap();
}
/// The latest event about a profile, and what changed with it.
fn last(store: &Store) -> (i64, Value) {
    let query = json!({ "limit": 1, "kinds": ["profile"] });
    let query = serde_json::from_value(query).unwrap();
    let event = store.events().list(&query).unwrap().remove(0);
    (event.id, event.details.into())
}
fn rows(store: &mut Store, id: &str) -> Vec<(String, bool)> {
    let view = store.execute(Action::Load).unwrap();
    let profile = view.profiles.into_iter().find(|p| p.id == id).unwrap();
    let rows = profile.rows.into_iter();
    rows.map(|row| (row.variant_id, row.enabled)).collect()
}

#[test]
fn every_change_can_be_looked_up_and_taken_back() {
    let (_dir, path, mut store) = library();
    save(
        &mut store,
        &[("oak-1", true), ("snow-1", true), ("pine-1", false)],
    );
    let (first, details) = last(&store);
    assert_eq!(details, json!({ "action": "changed", "added": 3 }));
    profile_data::save_plugin_list(&store.1, "default", b"*oak.esp\r\nsnow.esp\r\n").unwrap();
    save(&mut store, &[("snow-1", false), ("oak-2", true)]);
    let (second, details) = last(&store);
    let expected = json!({
        "action": "changed", "removed": 1, "off": 1, "updated": 1, "moved": 1, "pluginsAdded": 2
    });
    assert_eq!(details, expected);
    // Saving the same again is not an event.
    save(&mut store, &[("snow-1", false), ("oak-2", true)]);
    assert_eq!(last(&store).0, second);

    let moment = |event| Moment {
        profile_id: "default".into(),
        event,
    };
    let difference = store.compare_profiles(&moment(Some(first)), &moment(None));
    let difference = difference.unwrap();
    assert_eq!(difference.updated[0].to, "2");
    assert_eq!(difference.mods.off, ["snow 1"]);
    let failure = store.compare_profiles(&moment(Some(0)), &moment(None));
    assert_eq!(failure.unwrap_err().code, "NO_STATE");

    // Pine is gone from the library since then.
    store
        .0
        .execute("DELETE FROM variants WHERE id='pine-1'", [])
        .unwrap();
    let now = target(&mut store, "default");
    let stale = Target {
        revision: 1,
        ..now.clone()
    };
    let failure = store.restore_profile(stale, &moment(Some(first)));
    assert_eq!(failure.unwrap_err().code, "STALE_PROFILE");
    let restored = store.restore_profile(now, &moment(Some(first))).unwrap();
    assert_eq!(restored.missing, ["pine 1"]);
    let expected = [("oak-1".to_owned(), true), ("snow-1".to_owned(), true)];
    assert_eq!(rows(&mut store, "default"), expected);
    let list = || profile_data::plugin_list(&path.with_extension("library"), "default");
    assert_eq!(list().unwrap(), Some(Vec::new()));
    let (_, details) = last(&store);
    assert_eq!(details["action"], "restored");
    assert_eq!(details["missing"], json!(["pine 1"]));

    let now = target(&mut store, "default");
    store.restore_profile(now, &moment(Some(second))).unwrap();
    assert_eq!(list().unwrap().unwrap(), b"*oak.esp\r\nsnow.esp\r\n");
}

#[test]
fn a_deleted_profile_can_come_back_in_a_new_one() {
    let (_dir, path, mut store) = library();
    let create = |store: &mut Store, name: &str| {
        let action = Action::Create {
            name: name.into(),
            source: None,
        };
        store.execute(action).unwrap().selected_id.unwrap()
    };
    let old = create(&mut store, "Old");
    let mut policy = Policy::default();
    policy.rules.push(Rule {
        before: "snow".into(),
        after: "oak".into(),
    });
    let on = |id: &str| Row {
        variant_id: id.into(),
        enabled: true,
    };
    let now = target(&mut store, &old);
    store
        .execute(Action::Save {
            target: now,
            rows: vec![on("oak-1"), on("snow-1")],
            policy: Some(policy.clone()),
        })
        .unwrap();
    let rename = Action::Rename {
        target: target(&mut store, &old),
        name: "Older".into(),
    };
    store.execute(rename).unwrap();
    let (event, details) = last(&store);
    assert_eq!(details, json!({ "action": "renamed", "from": "Old" }));
    let delete = Action::Delete {
        target: target(&mut store, &old),
    };
    store.execute(delete).unwrap();
    assert_eq!(last(&store).1["action"], "deleted");

    let new = create(&mut store, "New");
    let now = target(&mut store, &new);
    let moment = Moment {
        profile_id: old,
        event: Some(event),
    };
    let view = store.restore_profile(now, &moment).unwrap().workspace;
    let profile = view.profiles.into_iter().find(|p| p.id == new).unwrap();
    assert_eq!((profile.rows.len(), profile.policy), (2, policy));

    // An older Atrium changes a profile, but knows nothing of the record.
    let sql = "UPDATE profile_mods SET enabled=0";
    store.0.execute(sql, []).unwrap();
    drop(store);
    let store = Store::open(&path).unwrap();
    assert_eq!(last(&store).1, json!({ "action": "found", "off": 2 }));
    let found = last(&store).0;
    drop(store);
    assert_eq!(last(&Store::open(&path).unwrap()).0, found);
}
