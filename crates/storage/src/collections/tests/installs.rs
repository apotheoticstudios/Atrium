//! What the user wants of a collection, and what an installation does next.
use super::*;

/// Three mods and an optional one, which is the second. The last one comes in a later phase.
fn four(world: &World) -> (Value, Vec<PathBuf>) {
    let archives = ["Oak", "Ash", "Elm", "Fir"].map(|name| {
        let own = format!("textures/{name}.dds");
        world.pack(&format!("{name}.zip"), &[(&own, name.as_bytes())])
    });
    let mods = json!([
        member("Oak", 1, &archives[0]),
        with(member("Ash", 2, &archives[1]), json!({"optional": true})),
        member("Elm", 3, &archives[2]),
        with(member("Fir", 4, &archives[3]), json!({"phase": 1})),
    ]);
    (mods, archives.into())
}
fn arrive(world: &mut World, mods: Value, revision: u32) -> String {
    let content = json!({
        "info": {"name": "Trees", "author": "Ash", "domainName": "skyrimspecialedition"},
        "mods": mods,
    });
    let content = content.to_string();
    let path = world.pack(
        "collection.zip",
        &[
            ("collection.json", content.as_bytes()),
            ("INI Tweaks/a.ini", b""),
        ],
    );
    let added = world
        .store
        .add_collection(&path, Some(("AbC", revision)), |_| true);
    added.unwrap().id
}
fn plan(more: Value) -> Plan {
    let plan = json!({
        "collection": null, "slug": "abc", "revision": 1, "name": "Trees",
        "profile": null, "newProfile": null, "without": [],
    });
    serde_json::from_value(with(plan, more)).unwrap()
}
fn names(world: &mut World) -> Vec<String> {
    let all = world.store.execute(Action::Load).unwrap().profiles;
    all.into_iter().map(|profile| profile.name).collect()
}

#[test]
fn a_plan_waits_for_its_collection_and_makes_the_profile_once() {
    let mut world = World::new();
    let (mods, archives) = four(&world);
    // Nexus Mods knows the mod by its file. The other one is not in this collection.
    let without = json!([{"file": 20, "name": "Ash tree"}, {"file": null, "name": "Yew"}]);
    let number = world
        .store
        .plan_install(plan(json!({"newProfile": "default", "without": without})))
        .unwrap();
    world.reopen();
    assert_eq!(world.store.installs().unwrap()[0].collection, None);
    assert_eq!(
        code(world.store.finish_install(number)),
        "MISSING_COLLECTION"
    );

    let id = arrive(&mut world, mods.clone(), 1);
    let install = world.store.install_plan(number).unwrap();
    assert_eq!(install.collection.as_ref(), Some(&id));
    assert!(install.notes[0].message.contains("INI") && !install.over);
    let members = world.store.collection(&id).unwrap();
    let wanted: Vec<_> = members.iter().map(|member| member.wanted).collect();
    assert_eq!(wanted, [true, false, true, true]);

    // Nothing is installed, so there is nothing to make a profile of.
    let used = world.store.finish_install(number).unwrap();
    assert_eq!(used.workspace.profiles.len(), 1);
    world.put(&id, 0, &archives[0]);
    assert!(!world.store.install_plan(number).unwrap().over);
    let used = world.store.finish_install(number).unwrap();
    assert_eq!(used.workspace.selected_id.as_deref(), Some("default"));
    assert_eq!(names(&mut world), ["Default", "default 2"]);
    let all = world.store.collections().unwrap();
    assert_eq!((all[0].mods, all[0].wanted, all[0].installed), (4, 3, 1));
    assert_eq!(all[0].profiles.len(), 1);

    // What comes later goes into the same profile. A mod that was left out does not, although the
    // library has it.
    world.put(&id, 1, &archives[1]);
    world.put(&id, 2, &archives[2]);
    world.store.finish_install(number).unwrap();
    assert!(world.store.install_plan(number).unwrap().over);
    assert_eq!(names(&mut world), ["Default", "default 2"]);
    assert_eq!(world.order("default 2"), ["Oak 1.0", "Elm 1.0"]);
    world.store.leave_out(number, 1, false).unwrap();
    world.store.finish_install(number).unwrap();
    assert_eq!(world.order("default 2").len(), 3);

    // The same revision once more keeps nothing of the first plan, but says the same about itself.
    let again = world
        .store
        .plan_install(plan(json!({"profile": "default", "without": [0]})))
        .unwrap();
    assert_ne!(again, number);
    let installs = world.store.installs().unwrap();
    assert_eq!(installs.len(), 1);
    assert!(installs[0].notes[0].message.contains("INI"));
    world.store.finish_install(again).unwrap();
    assert_eq!(world.order("Default"), ["Ash 1.0", "Elm 1.0"]);
}

#[test]
fn an_update_goes_into_every_profile_that_has_the_collection() {
    let mut world = World::new();
    let (mods, archives) = four(&world);
    let old = arrive(&mut world, mods.clone(), 1);
    for (at, archive) in archives.iter().enumerate() {
        world.put(&old, at, archive);
    }
    world.create(&old, "One");
    world.create(&old, "Two");
    let open = world.target("Default").id;
    world
        .store
        .execute(Action::Select { id: open.clone() })
        .unwrap();

    // The new revision lacks Elm, and the user does not want Ash any more.
    let mods = json!([mods[0], mods[1], mods[3]]);
    let change = json!({"revision": 2, "without": [{"file": 20, "name": "Ash"}]});
    let number = world.store.plan_install(plan(change)).unwrap();
    let new = arrive(&mut world, mods, 2);
    assert_eq!(world.states(&new), [State::Installed; 3]);
    let used = world.store.finish_install(number).unwrap();
    assert_eq!(used.workspace.selected_id, Some(open));
    assert_eq!(used.notes[0].names, ["Ash", "Elm"]);
    for profile in ["One", "Two"] {
        assert_eq!(world.order(profile), ["Oak 1.0", "Fir 1.0"]);
    }
    let left = world.store.collections().unwrap();
    assert_eq!(left.len(), 1, "nobody needs the old revision");
    assert_eq!((left[0].id.as_str(), left[0].profiles.len()), (&*new, 2));
}

/// Downloads, by the number of the mod. Number 0 is the collection itself.
fn loads(list: &[(u32, LoadState)]) -> Vec<Load> {
    let load = |(number, state): &(u32, LoadState)| Load {
        wanted: match number {
            0 => Wanted::collection("ABC", 1),
            number => file(*number),
        },
        state: state.clone(),
    };
    list.iter().map(load).collect()
}
fn file(number: u32) -> Wanted {
    Wanted::File {
        mod_id: number,
        file_id: number * 10,
    }
}
fn failed(code: &str) -> LoadState {
    LoadState::Failed(serde_json::from_value(json!({"code": code, "message": "No."})).unwrap())
}
/// The mods that are installed next, and those that are fetched.
fn work(jobs: &[Job]) -> (Vec<usize>, Vec<usize>) {
    let mut work = (Vec::new(), Vec::new());
    for job in jobs {
        match job {
            Job::Install { position, .. } => work.0.push(*position),
            Job::Fetch { position, .. } => work.1.push(position.unwrap_or(99)),
            other => panic!("{other:?}"),
        }
    }
    work
}
fn mode(runs: &Runs) -> Mode {
    runs.state()[0].mode
}
/// An installation of `four`, whose collection is here already.
fn begin(world: &mut World, more: Value) -> (Runs, i64, Vec<PathBuf>) {
    let (mods, archives) = four(world);
    arrive(world, mods, 1);
    let mut runs = Runs::new();
    let plan = plan(with(json!({"newProfile": "Trees"}), more));
    runs.act(&mut world.store, RunAction::Start { plan })
        .unwrap();
    let id = runs.state()[0].id;
    (runs, id, archives)
}

#[test]
fn an_installation_runs_by_itself() {
    let mut world = World::new();
    let (mods, archives) = four(&world);
    let mut runs = Runs::new();
    let plan = plan(json!({"newProfile": "Trees"}));
    runs.act(&mut world.store, RunAction::Start { plan })
        .unwrap();
    let id = runs.state()[0].id;
    // First, the collection itself. A free account can have that as well.
    let next = runs.next(&world.store, &[], Some(false));
    assert_eq!(work(&next), (vec![], vec![99]));
    let next = runs.next(&world.store, &loads(&[(0, LoadState::Going)]), Some(true));
    assert_eq!(next, []);
    let collection = arrive(&mut world, mods, 1);

    // All mods are fetched, but Fir waits for those of the phase before it.
    assert!(runs.awaits(&world.store, 4, 40).unwrap());
    let next = runs.next(&world.store, &[], Some(true));
    assert_eq!(work(&next), (vec![], vec![0, 1, 2, 3]));
    let all = [1, 2, 3, 4].map(|number| (number, LoadState::Here));
    let next = runs.next(&world.store, &loads(&all), Some(true));
    assert_eq!(work(&next), (vec![0, 1, 2], vec![]));
    assert_eq!(runs.state()[0].busy, [0, 1, 2]);
    assert_eq!(
        runs.next(&world.store, &loads(&all), Some(true)),
        [],
        "nothing twice"
    );
    for at in [0, 1, 2] {
        world.put(&collection, at, &archives[at]);
        runs.done(id, Some(at), Ok(()));
    }
    let next = runs.next(&world.store, &loads(&all), Some(true));
    assert_eq!(work(&next), (vec![3], vec![]));
    world.put(&collection, 3, &archives[3]);
    runs.done(id, Some(3), Ok(()));
    assert_eq!(runs.next(&world.store, &[], Some(true)), []);
    assert_eq!(mode(&runs), Mode::Settled);
    let done = world.store.finish_install(id).map(drop);
    runs.finished(id, done);
    assert_eq!(mode(&runs), Mode::Over);
    assert!(runs.is_idle() && !runs.awaits(&world.store, 4, 40).unwrap());
    assert_eq!(world.order("Trees").len(), 4);
}

#[test]
fn a_failure_stops_one_mod_or_all_of_them() {
    let mut world = World::new();
    let (mut runs, id, archives) = begin(&mut world, json!({"without": [1]}));
    let next = runs.next(&world.store, &[], Some(true));
    assert_eq!(work(&next), (vec![], vec![0, 2, 3]));
    // Oak has a reason of its own, and Fir does not have to wait for it.
    let some = [
        (1, failed("NOT_FOUND")),
        (3, LoadState::Going),
        (4, LoadState::Here),
    ];
    assert_eq!(runs.next(&world.store, &loads(&some), Some(true)), []);
    assert_eq!(runs.state()[0].errors, [(0, "No.".into())]);
    let some = [
        (1, failed("NOT_FOUND")),
        (3, failed("SERVER_DOWN")),
        (4, LoadState::Going),
    ];
    let next = runs.next(&world.store, &loads(&some), Some(true));
    assert_eq!(next, [Job::Hold { file: file(4) }]);
    assert_eq!(mode(&runs), Mode::Paused);
    assert_eq!(
        runs.state()[0].problem.as_ref().unwrap().code,
        "SERVER_DOWN"
    );
    // A download that goes on by itself on another page changes nothing here.
    assert_eq!(runs.next(&world.store, &loads(&some), Some(true)), []);

    // Going on tries all of it again, but each only once.
    let again = RunAction::Continue { id, position: None };
    runs.act(&mut world.store, again).unwrap();
    let some = [
        (1, failed("NOT_FOUND")),
        (3, failed("OFFLINE")),
        (4, LoadState::Paused),
    ];
    let next = runs.next(&world.store, &loads(&some), Some(true));
    assert_eq!(work(&next), (vec![], vec![0, 2, 3]));
    let some = [
        (1, failed("NOT_FOUND")),
        (3, LoadState::Cancelled),
        (4, LoadState::Paused),
    ];
    assert_eq!(runs.next(&world.store, &loads(&some), Some(true)), []);
    assert_eq!(runs.state()[0].errors.len(), 2);
    assert_eq!(mode(&runs), Mode::Running, "Fir is only paused");
    let some = [(4, LoadState::Here)];
    let next = runs.next(&world.store, &loads(&some), Some(true));
    assert_eq!(work(&next), (vec![3], vec![]));
    let refused = world.install(
        &world.store.collections().unwrap()[0].id.clone(),
        3,
        Some(&archives[0]),
    );
    runs.done(id, Some(3), refused.map(drop));
    assert_eq!(runs.next(&world.store, &loads(&some), Some(true)), []);
    assert_eq!(mode(&runs), Mode::Settled);
    assert_eq!(runs.state()[0].errors.len(), 3);

    // One of them once more, and another one is not wanted any more.
    let one = RunAction::Continue {
        id,
        position: Some(0),
    };
    runs.act(&mut world.store, one).unwrap();
    let next = runs.next(
        &world.store,
        &loads(&[(1, failed("NOT_FOUND"))]),
        Some(true),
    );
    assert_eq!(work(&next), (vec![], vec![0]));
    let leave = RunAction::Choose {
        id,
        position: 2,
        wanted: false,
    };
    runs.act(&mut world.store, leave).unwrap();
    assert_eq!(runs.state()[0].errors.len(), 1);
    assert_eq!(world.store.collections().unwrap()[0].wanted, 2);
}

#[test]
fn a_free_account_brings_the_files_itself() {
    let mut world = World::new();
    let (mut runs, id, _) = begin(&mut world, json!({}));
    assert_eq!(runs.next(&world.store, &[], Some(false)), []);
    assert_eq!(mode(&runs), Mode::Running);
    // The link for Elm ran out, and somebody closed the window that downloaded the other one. Only
    // the website can change that.
    let some = [
        (1, LoadState::Here),
        (2, failed("STOPPED")),
        (3, failed("LINK_EXPIRED")),
    ];
    let next = runs.next(&world.store, &loads(&some), Some(false));
    assert_eq!(work(&next), (vec![0], vec![]));
    assert!(runs.state()[0].errors.is_empty());
    // The library had something of the same size, but it is another file.
    let lacking = Failure::new("NOT_DOWNLOADED", "");
    runs.done(id, Some(0), Err(lacking));
    assert!(runs.state()[0].busy.is_empty() && runs.state()[0].errors.is_empty());

    // Without any account, nothing can arrive.
    assert_eq!(runs.next(&world.store, &[], None), []);
    assert_eq!(runs.state()[0].problem.as_ref().unwrap().code, "NO_KEY");
}

#[test]
fn an_installation_can_pause_restart_and_end() {
    let mut world = World::new();
    let (mut runs, id, archives) = begin(&mut world, json!({}));
    let some = [(1, LoadState::Here), (2, LoadState::Going)];
    let next = runs.next(&world.store, &loads(&some), Some(true));
    assert_eq!(work(&next), (vec![0], vec![2, 3]));
    runs.act(&mut world.store, RunAction::Pause { id }).unwrap();
    assert!(!runs.is_idle());
    let next = runs.next(&world.store, &loads(&some), Some(true));
    assert_eq!(next, [Job::Hold { file: file(2) }]);
    assert!(runs.is_idle());
    runs.done(id, Some(0), Err(Failure::new("CANCELLED", "")));
    assert!(runs.state()[0].errors.is_empty());

    // Atrium starts again. The files that are still here are not fetched again.
    world.reopen();
    let mut runs = Runs::new();
    assert!(runs.awaits(&world.store, 2, 20).unwrap());
    let again = RunAction::Continue { id, position: None };
    runs.act(&mut world.store, again).unwrap();
    let some = [(1, LoadState::Here), (2, LoadState::Paused)];
    let next = runs.next(&world.store, &loads(&some), Some(true));
    assert_eq!(work(&next), (vec![0], vec![1, 2, 3]));
    let collection = world.store.collections().unwrap()[0].id.clone();
    world.put(&collection, 0, &archives[0]);

    // The end waits for what is at work, and then nothing of it is left but the mod.
    runs.act(&mut world.store, RunAction::Cancel { id })
        .unwrap();
    assert_eq!(runs.next(&world.store, &loads(&some), Some(true)), []);
    assert!(runs.state().is_empty() && !runs.is_idle());
    runs.done(id, Some(0), Ok(()));
    let next = runs.next(&world.store, &loads(&some), Some(true));
    let drops = [2].map(|number| Job::Drop { file: file(number) });
    assert_eq!(next, drops);
    assert!(runs.is_idle());
    assert!(world.store.installs().unwrap().is_empty());
    let all = world.store.collections().unwrap();
    assert_eq!((all[0].wanted, all[0].installed), (3, 1));
}

#[test]
fn two_mods_can_come_from_one_file() {
    let mut world = World::new();
    let (mut mods, archives) = four(&world);
    mods[1] = with(mods[0].clone(), json!({"name": "Oak once more"}));
    let collection = arrive(&mut world, mods, 1);
    let mut runs = Runs::new();
    let start = RunAction::Start {
        plan: plan(json!({})),
    };
    runs.act(&mut world.store, start).unwrap();
    let id = runs.state()[0].id;
    let some = [(1, LoadState::Here)];
    let next = runs.next(&world.store, &loads(&some), Some(false));
    assert_eq!(work(&next), (vec![0], vec![]));
    assert_eq!(runs.next(&world.store, &loads(&some), Some(false)), []);
    world.put(&collection, 0, &archives[0]);
    runs.done(id, Some(0), Ok(()));
    // The download is gone now.
    let next = runs.next(&world.store, &[], Some(false));
    let from_library = Job::Install {
        id,
        collection,
        position: 1,
        file: None,
    };
    assert_eq!(next, [from_library]);
}

#[test]
fn others_wait_while_a_mod_goes_into_the_library() {
    let dir = tempfile::tempdir().unwrap();
    let guard = crate::library::lock(dir.path()).unwrap();
    let brief = crate::library::Brief::begin();
    std::thread::scope(|scope| {
        let other = scope.spawn(|| crate::library::lock(dir.path()).is_ok());
        // Without it, the other one would have given up by now.
        std::thread::sleep(std::time::Duration::from_millis(2300));
        assert!(!other.is_finished());
        drop(guard);
        drop(brief);
        assert!(other.join().unwrap());
    });
}
