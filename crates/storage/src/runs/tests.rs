use super::*;
use crate::{
    events::{EventQuery, Happened},
    journal::STAGE,
    launcher::LaunchAction,
    plugins::tests::{plugin, World},
    Action, Policy, Row,
};
use atrium_run::Source as From;
use std::{
    fs,
    sync::{Arc, Barrier},
    thread::{self, JoinHandle},
    time::Duration,
};

const CRASH: &str = "Skyrim SSE v1.6.1170
CrashLoggerSSE v1-15-0-0 Dec 24 2024 00:53:02

Unhandled exception \"EXCEPTION_ACCESS_VIOLATION\" at 0x7FFB25F41B2C oakroots.dll+0001B2C\tmov rax, [rcx]

PROBABLE CALL STACK:
\t[0] 0x7FFB25F41B2C      oakroots.dll+0001B2C
\t[1] 0x7FF6A8B0D88A SkyrimSE.exe+032D88A -> 21488+0x3A\tmov rbx, rax
";

struct Lab {
    world: World,
    places: Places,
}
impl Lab {
    fn new() -> Self {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[])), ("d3d11.dll", b"old")]);
        let dir = world.dir.path();
        let places = Places {
            documents: Some(dir.join("Documents")),
            local: Some(dir.join("Local")),
            ..Places::default()
        };
        let lab = Self { world, places };
        lab.write(
            "Documents/My Games/Skyrim Special Edition/Skyrim.ini",
            "[Display]\niSize H=1080\n",
        );
        lab.write("Local/Skyrim Special Edition/plugins.txt", "*Oak.esp\n");
        lab
    }
    /// Writes a file in the PC of the player.
    fn write(&self, path: &str, text: &str) {
        let path = self.world.dir.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    fn begin(&self) -> Running {
        let program = self
            .world
            .dir
            .path()
            .join("Skyrim Special Edition/SkyrimSE.exe");
        let target = self.world.target();
        let store = &self.world.store;
        store
            .begin_run(true, "Skyrim", &program, Some(&target), &self.places)
            .unwrap()
    }
    fn process(code: Option<u32>, seconds: u64) -> Process {
        let now = SystemTime::now();
        Process {
            pid: 7,
            path: "SkyrimSE.exe".into(),
            started: now - Duration::from_secs(seconds),
            ended: code.map(|_| now),
            code,
            real: true,
            source: From::Run,
        }
    }
    /// A run of an hour that ends like this.
    fn finish(&self, running: Running, code: u32) -> Event {
        self.finish_telling(running, code, |_| ())
    }
    fn finish_telling(&self, mut running: Running, code: u32, soon: impl FnOnce(Event)) -> Event {
        let process = Self::process(Some(code), 3600);
        let started = Process {
            ended: None,
            code: None,
            ..process.clone()
        };
        let events = self.world.store.events();
        running.saw(&events, &atrium_run::Event::Started(started));
        let outcome = Outcome {
            end: End::Ended(process.clone()),
            at: SystemTime::now(),
            processes: vec![process],
            complete: true,
        };
        self.world
            .store
            .finish_run_telling(running, Some(&outcome), soon)
            .unwrap()
    }
    fn files(&self, event: &Event) -> Vec<(String, Happened)> {
        let files = self
            .world
            .store
            .events()
            .files(event.id, "", 0, 100)
            .unwrap()
            .files;
        files
            .into_iter()
            .map(|file| (file.path, file.kind))
            .collect()
    }
}

#[test]
fn a_crash_from_before_is_no_part_of_the_next_run() {
    let lab = Lab::new();
    let report = |name: &str, at: i64| {
        let time = (at + 11_644_473_600_000) * 10_000;
        lab.write(
            &format!("Local/Microsoft/Windows/WER/ReportArchive/AppCrash_SkyrimSE.exe_{name}/Report.wer"),
            &format!("EventType=APPCRASH\nEventTime={time}\nSig[3].Name=Fault Module Name\nSig[3].Value=oak.dll\n"),
        );
    };
    report("old", millis(SystemTime::now()) - 60_000);
    let found = |event: &Event| {
        let report = lab.world.store.run_report(event.id).unwrap();
        (report.findings.len(), report.causes.len())
    };
    let good = lab.begin();
    let good = lab.finish(good, 0);
    assert_eq!(found(&good), (0, 0));

    let bad = lab.begin();
    report("new", millis(SystemTime::now()));
    let bad = lab.finish(bad, 0xC000_0005);
    assert_eq!(found(&bad).0, 1);
    assert!(found(&bad).1 > 0);
}

#[test]
fn a_run_says_what_changed_and_what_crashed() {
    let mut lab = Lab::new();
    lab.world
        .add("Roots", &[("SKSE/Plugins/OakRoots.dll", b"dll")]);
    let good = lab.begin();
    let good = lab.finish(good, 0);
    assert_eq!(good.details["verdict"], "good");
    assert_eq!(good.files, 0);

    lab.world.add("Birch", &[("Birch.esp", &plugin(0, &[]))]);
    let run = lab.begin();
    let docs = "Documents/My Games/Skyrim Special Edition";
    lab.write(
        &format!("{docs}/Skyrim.ini"),
        "[Display]\niSize H=1440\nbNew=1\n",
    );
    lab.write(&format!("{docs}/SKSE/crash-2026-12-28.log"), CRASH);
    lab.write(
        &format!("{docs}/SKSE/oak.log"),
        "[error] Oak has no roots\n[info] fine\n",
    );
    lab.write("Skyrim Special Edition/Data/New.txt", "new");
    let run = lab.finish(run, 0xC000_0005);
    assert_eq!(run.details["verdict"], "crashed");
    assert_eq!(run.outcome.as_deref(), Some("done"));
    assert_eq!(
        lab.files(&run),
        [
            ("Data/New.txt", Happened::Added),
            ("Documents/SKSE/crash-2026-12-28.log", Happened::Added),
            ("Documents/SKSE/oak.log", Happened::Added),
            ("Documents/Skyrim.ini", Happened::Changed),
        ]
        .map(|(path, kind)| (path.to_owned(), kind))
    );

    let store = &lab.world.store;
    let change = store.text_change(run.id, "Documents/Skyrim.ini").unwrap();
    let settings: Vec<_> = change
        .settings
        .iter()
        .map(|s| (s.key.as_str(), s.before.as_deref(), s.after.as_deref()))
        .collect();
    let expected = [
        ("bNew", None, Some("1")),
        ("iSize H", Some("1080"), Some("1440")),
    ];
    assert_eq!(settings, expected);
    assert_eq!(change.lines.len(), 3);

    let report = store.run_report(run.id).unwrap();
    let first = &report.causes[0];
    assert_eq!(first.text, "Skyrim crashed inside oakroots.dll.");
    assert_eq!(
        (first.source.as_deref(), first.certainty),
        (Some("Roots 1"), Certainty::Strong)
    );
    assert!(!first.changed);
    // Nothing that is new was near the crash, so what is new comes as a hint.
    let hint = report.causes.iter().find(|cause| cause.changed).unwrap();
    assert_eq!(hint.text, "Birch 1 is new since Skyrim last went well.");
    assert_eq!(hint.certainty, Certainty::Hint);
    assert_eq!(report.last_good.unwrap().id, good.id);
    assert_eq!(report.since.unwrap().mods.added, ["Birch 1"]);
    let kinds: Vec<_> = report.findings.iter().map(|f| f.kind.as_str()).collect();
    assert_eq!(kinds, ["crash", "log"]);
    let file = &report.findings[0].file;
    assert_eq!(store.run_text(run.id, file).unwrap(), CRASH);

    // The same crash again, which the user says is fine.
    let again = lab.begin();
    lab.write(&format!("{docs}/SKSE/crash-2026-12-29.log"), CRASH);
    let again = lab.finish(again, 0xC000_0005);
    let same = store.run_report(again.id).unwrap().same;
    assert_eq!(
        same.iter().map(|event| event.id).collect::<Vec<_>>(),
        [run.id]
    );
    store.set_verdict(again.id, Some(Verdict::Good)).unwrap();
    let next = lab.begin();
    let next = lab.finish(next, 1);
    assert_eq!(
        store.run_report(next.id).unwrap().last_good.unwrap().id,
        again.id
    );
    store.set_verdict(again.id, None).unwrap();
    assert_eq!(
        store.run_report(next.id).unwrap().last_good.unwrap().id,
        good.id
    );
    assert_eq!(
        store.set_verdict(run.id - 1, None).unwrap_err().code,
        "NO_RUN"
    );
}

#[test]
fn changes_from_outside_are_told_from_those_of_atrium() {
    let mut lab = Lab::new();
    let outside = |lab: &Lab| lab.world.store.look_outside(&lab.places).unwrap();
    // The first look has nothing to compare with.
    assert_eq!(outside(&lab), None);
    lab.world
        .add("Reshade", &[("d3d11.dll", b"new"), ("Data/a.txt", b"a")]);
    lab.world.store.choose_game().unwrap();
    let deploy = |lab: &mut Lab, target| {
        let plan = lab
            .world
            .store
            .preview_deployment(target, |_| true)
            .unwrap();
        lab.world
            .store
            .apply_deployment(&plan.id, |_| true)
            .unwrap();
    };
    let target = lab.world.target();
    deploy(&mut lab, Some(target));
    assert_eq!(outside(&lab), None);

    lab.write("Skyrim Special Edition/d3d11.dll", "somebody else's");
    fs::remove_file(
        lab.world
            .dir
            .path()
            .join("Skyrim Special Edition/Data/a.txt"),
    )
    .unwrap();
    let event = outside(&lab).unwrap();
    assert_eq!(event.kind, "outside");
    let files = lab
        .world
        .store
        .events()
        .files(event.id, "", 0, 10)
        .unwrap()
        .files;
    let files: Vec<_> = files
        .iter()
        .map(|file| (file.path.as_str(), file.kind, file.source.as_deref()))
        .collect();
    assert_eq!(
        files,
        [
            ("d3d11.dll", Happened::Changed, Some("Reshade 1")),
            ("Data/a.txt", Happened::Removed, Some("Reshade 1"))
        ]
    );
    assert_eq!(outside(&lab), None);
    // The first one was a link into the library, which is whole again.
    assert_eq!(damaged(&lab.world.store), ["d3d11.dll", "Data/a.txt"]);

    // A drive that is not there keeps what was known.
    let game = lab.world.dir.path().join("Local/Skyrim Special Edition");
    let away = lab.world.dir.path().join("away");
    fs::rename(&game, &away).unwrap();
    assert_eq!(outside(&lab), None);
    fs::rename(&away, &game).unwrap();
    assert_eq!(outside(&lab), None);
}

/// What the record says changed from outside, over all looks.
fn from_outside(lab: &Lab) -> Vec<(String, Happened)> {
    let query = EventQuery {
        kinds: vec!["outside".into()],
        limit: 100,
        ..EventQuery::default()
    };
    let events = lab.world.store.events().list(&query).unwrap();
    events.iter().flat_map(|event| lab.files(event)).collect()
}

#[test]
fn what_an_interrupted_deployment_leaves_is_no_change_from_outside() {
    let mut lab = Lab::new();
    lab.write("Skyrim Special Edition/Data/a.txt", "the original");
    lab.world.add(
        "Oak",
        &[("a.txt", b"a"), ("b.txt", b"b"), ("oak/c.txt", b"c")],
    );
    lab.world.store.choose_game().unwrap();
    let look = |lab: &Lab| lab.world.store.look_outside(&lab.places).unwrap();
    assert_eq!(look(&lab), None);
    let oak = lab.world.target();
    for target in [Some(oak), None] {
        let plan = |lab: &mut Lab| {
            let store = &mut lab.world.store;
            store.preview_deployment(target.clone(), |_| true).unwrap()
        };
        let id = plan(&mut lab).id;
        let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            lab.world.store.apply_deployment(&id, |progress| {
                let moving = progress.stage == "Moving files into place";
                assert!(!moving || progress.done < 2, "Atrium ends here");
                true
            })
        }));
        assert!(died.is_err());
        lab.world.store = Store::open(&lab.world.dir.path().join("local.db")).unwrap();
        let state = lab.world.store.deployment_state().unwrap();
        look(&lab);
        let recovery = state.recovery.unwrap().id;
        let store = &mut lab.world.store;
        store.recover_deployment(&recovery, |_| true).unwrap();
        look(&lab);
        let id = plan(&mut lab).id;
        lab.world.store.apply_deployment(&id, |_| true).unwrap();
        look(&lab);
        assert_eq!(from_outside(&lab), []);
    }
    lab.write("Skyrim Special Edition/Data/New.txt", "new");
    look(&lab);
    let new = ("Data/New.txt".to_owned(), Happened::Added);
    assert_eq!(from_outside(&lab), [new]);
}

#[test]
fn files_that_atrium_needs_for_a_while_are_never_seen() {
    let lab = Lab::new();
    let look = |lab: &Lab| lab.world.store.look_outside(&lab.places).unwrap();
    assert_eq!(look(&lab), None);
    let ours = [
        "Skyrim Special Edition/.atrium-1f/0.old",
        "Skyrim Special Edition/.atrium-1f/deep/1.old",
        "Local/Skyrim Special Edition/.atrium-Ab12",
    ];
    ours.iter().for_each(|path| lab.write(path, "old"));
    lab.write("Skyrim Special Edition/Data/New.txt", "new");
    let event = look(&lab).unwrap();
    let new = ("Data/New.txt".to_owned(), Happened::Added);
    assert_eq!(lab.files(&event), [new]);
    let dir = lab.world.dir.path();
    fs::remove_dir_all(dir.join("Skyrim Special Edition/.atrium-1f")).unwrap();
    fs::remove_file(dir.join(ours[2])).unwrap();
    assert_eq!(look(&lab), None);
}

#[test]
fn an_older_record_with_files_of_atrium_reports_none_of_them() {
    let lab = Lab::new();
    let look = |lab: &Lab| lab.world.store.look_outside(&lab.places).unwrap();
    assert_eq!(look(&lab), None);
    // Atrium once listed its own staging too.
    let game = lab.world.store.selected_game().unwrap().unwrap().folder;
    let events = lab.world.store.events();
    let changed = events.write(|db| {
        let sql = "SELECT files FROM listings WHERE folder=?1";
        let files: Vec<u8> = db.query_row(sql, [&game], |r| r.get(0))?;
        let files = String::from_utf8(watch::unpack(&files).unwrap()).unwrap();
        let start = "\"folders\":{";
        let ours = format!("{start}\".atrium-1f\":[[\"0.old\",3,1,1,1,false]],");
        let files = watch::pack(files.replacen(start, &ours, 1).as_bytes());
        let sql = "UPDATE listings SET files=?2 WHERE folder=?1";
        db.execute(sql, params![game, files])
    });
    assert_eq!(changed, Some(1));
    // The recovery put it back.
    lab.write("Skyrim Special Edition/Data/a.txt", "a");
    assert_eq!(look(&lab), None);
    lab.write("Skyrim Special Edition/Data/b.txt", "b");
    look(&lab);
    let new = ("Data/b.txt".to_owned(), Happened::Added);
    assert_eq!(from_outside(&lab), [new]);
}

/// Looks on a thread of its own, as Atrium does after its start.
fn look_beside(lab: &Lab, wait: Arc<Barrier>) -> JoinHandle<()> {
    let (catalogue, places) = (lab.world.dir.path().join("local.db"), lab.places.clone());
    let store = Store::beside(&catalogue, &lab.world.store.events()).unwrap();
    thread::spawn(move || {
        wait.wait();
        store.look_outside(&places).unwrap();
    })
}
/// So large that a look takes a while to read it.
fn slow_file(lab: &Lab) {
    let text = "oak".repeat(16 << 20);
    lab.write("Skyrim Special Edition/Data/Slow.bsa", &text);
}

#[test]
fn looks_at_the_same_time_report_a_change_once() {
    let lab = Lab::new();
    lab.world.store.look_outside(&lab.places).unwrap();
    slow_file(&lab);
    let wait = Arc::new(Barrier::new(3));
    let looks = [(); 2].map(|()| look_beside(&lab, wait.clone()));
    wait.wait();
    // The start of a run looks too, and what it finds is no part of the run.
    let run = lab.begin();
    looks.into_iter().for_each(|look| look.join().unwrap());
    let run = lab.finish(run, 0);
    assert_eq!(lab.files(&run), []);
    let slow = ("Data/Slow.bsa".to_owned(), Happened::Added);
    assert_eq!(from_outside(&lab), [slow]);
}

#[test]
fn a_deployment_during_a_look_is_no_change_from_outside() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("a.txt", b"a")]);
    lab.world.store.choose_game().unwrap();
    lab.world.store.look_outside(&lab.places).unwrap();
    let target = Some(lab.world.target());
    let store = &mut lab.world.store;
    let plan = store.preview_deployment(target, |_| true).unwrap();
    slow_file(&lab);
    let wait = Arc::new(Barrier::new(2));
    let look = look_beside(&lab, wait.clone());
    wait.wait();
    thread::sleep(Duration::from_millis(50));
    let store = &mut lab.world.store;
    store.apply_deployment(&plan.id, |_| true).unwrap();
    look.join().unwrap();
    lab.world.store.look_outside(&lab.places).unwrap();
    let slow = ("Data/Slow.bsa".to_owned(), Happened::Added);
    assert_eq!(from_outside(&lab), [slow]);
}

/// The deployed files that are not as Atrium left them. Fails if the library has any damage.
fn damaged(store: &Store) -> Vec<String> {
    let found = store.verify(|_| true).unwrap().damaged;
    assert!(found.iter().all(|d| d.place == "game"), "{found:?}");
    found.into_iter().map(|damage| damage.name).collect()
}

#[test]
fn a_run_can_be_finished_after_a_restart() {
    let lab = Lab::new();
    let mut run = lab.begin();
    let events = lab.world.store.events();
    run.saw(&events, &atrium_run::Event::Started(Lab::process(None, 60)));
    lab.write("Skyrim Special Edition/Data/New.txt", "new");

    let store = Store::open(&lab.world.dir.path().join("local.db")).unwrap();
    // Whatever changed belongs to the run that is still open.
    assert_eq!(store.look_outside(&lab.places).unwrap(), None);
    let mut open = store.open_runs().unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].processes, run.processes);
    let event = store.finish_run(open.remove(0), None).unwrap();
    assert_eq!(
        (event.outcome.as_deref(), event.ended),
        (Some("stopped"), None)
    );
    assert_eq!(event.details["verdict"], "unclear");
    assert_eq!(event.files, 1);
    assert!(store.open_runs().unwrap().is_empty());

    let run = lab.begin();
    let declined = Failure::new("DECLINED", "You said no.");
    store.cancel_run(&run, &declined);
    assert_eq!(
        events.get(run.id).unwrap().outcome.as_deref(),
        Some("cancelled")
    );
    assert!(store.open_runs().unwrap().is_empty());
}

#[test]
fn a_restarted_atrium_records_the_crash_that_it_sees() {
    let lab = Lab::new();
    let events = lab.world.store.events();
    let mut run = lab.begin();
    let ended = Lab::process(Some(0xC000_0005), 3600);
    let game = Process {
        ended: None,
        code: None,
        ..ended.clone()
    };
    run.saw(&events, &atrium_run::Event::Started(game.clone()));
    run.saw(&events, &atrium_run::Event::Hung(true));

    let mut run = lab.world.store.open_runs().unwrap().remove(0);
    assert!(run.hung);
    run.saw(&events, &atrium_run::Event::Started(game));
    assert_eq!((run.processes.len(), run.hung), (1, false));
    let outcome = Outcome {
        end: End::Ended(ended.clone()),
        at: SystemTime::now(),
        processes: vec![ended],
        complete: false,
    };
    let event = lab.world.store.finish_run(run, Some(&outcome)).unwrap();
    assert_eq!(event.outcome.as_deref(), Some("done"));
    assert_eq!(event.details["verdict"], "crashed");
    assert_eq!(event.details["code"], 0xC000_0005_u32);
}

#[test]
fn a_code_from_steam_has_to_be_of_the_same_start() {
    let lab = Lab::new();
    let store = &lab.world.store;
    let mut process = Seen::from(&Lab::process(None, 3600));
    // What Steam writes if it notices process 7 this many seconds after it started.
    let log = |seconds: i64| {
        let at = |seconds: i64| {
            let sql = "SELECT datetime(?1,'unixepoch','localtime')";
            let at = process.started / 1000 + seconds;
            store.0.query_row(sql, [at], |r| r.get::<_, String>(0))
        };
        let (start, end) = (at(seconds).unwrap(), at(seconds + 60).unwrap());
        format!(
            "[{start}] AppID 489830 adding PID 7 as a tracked process \"\"C:\\SkyrimSE.exe\"\"\n\
             [{end}] AppID 489830 no longer tracking PID 7, exit code -1073741819\n"
        )
    };
    let (old, own) = (log(-86400), log(5));
    let mut code = |log: &str| {
        store.steam_codes(log.as_bytes(), std::slice::from_mut(&mut process));
        process.code.take()
    };
    assert_eq!(code(&own), Some(0xC000_0005));
    assert_eq!(code(&(old.clone() + &own)), Some(0xC000_0005));
    // Another program had this number the day before, so nobody knows.
    assert_eq!(code(&old), None);
}

#[test]
fn what_a_tool_wrote_becomes_a_mod() {
    let mut lab = Lab::new();
    lab.world.add(
        "Oak",
        &[("Oak.esp", &plugin(0, &[])), ("scripts/oak.pex", b"1")],
    );
    lab.world.store.choose_game().unwrap();
    let deploy = |lab: &mut Lab, target| {
        let plan = lab
            .world
            .store
            .preview_deployment(target, |_| true)
            .unwrap();
        let blocked: Vec<_> = plan.blockers.iter().map(|b| (&b.code, &b.path)).collect();
        assert!(blocked.is_empty(), "{blocked:?}");
        lab.world
            .store
            .apply_deployment(&plan.id, |_| true)
            .unwrap();
    };
    let target = lab.world.target();
    deploy(&mut lab, Some(target));

    let tool = lab.world.dir.path().join("Tools/Forge.exe");
    lab.write("Tools/Forge.exe", "tool");
    let run = |lab: &mut Lab, text: &str| {
        let target = lab.world.target();
        let run = lab
            .world
            .store
            .begin_run(false, "Forge", &tool, Some(&target), &lab.places);
        lab.write("Skyrim Special Edition/Data/meshes/new.nif", text);
        lab.write("Skyrim Special Edition/Data/scripts/oak.pex", text);
        lab.write("Skyrim Special Edition/Data/Skyrim.esm", text);
        lab.write("Skyrim Special Edition/forge.log", text);
        lab.write("Skyrim Special Edition/enb.ini", text);
        lab.write("Tools/Out/textures/a.dds", text);
        lab.finish(run.unwrap(), 0)
    };
    let event = run(&mut lab, "one");
    assert_eq!(event.details["verdict"], "good");
    assert_eq!(event.files, 6);
    let mut capture = Capture {
        event: event.id,
        name: "Output of Forge".into(),
        from: None,
        files: Some(vec![
            "data/meshes/new.nif".into(),
            "Data/scripts/oak.pex".into(),
            "Data/Skyrim.esm".into(),
            "forge.log".into(),
            "enb.ini".into(),
        ]),
    };
    let target = lab.world.target();
    let made = lab
        .world
        .store
        .capture(&capture, Some(&target), &lab.places, |_| true)
        .unwrap();
    lab.world.saved();
    let files = lab.world.store.list_files(&made.variant_id).unwrap();
    let paths: Vec<_> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "meshes/new.nif",
            "Root/enb.ini",
            "scripts/oak.pex",
            "Skyrim.esm"
        ]
    );

    // It is on in the profile, and turning it off takes away what the tool wrote. A file that was
    // there before stays.
    let game = lab.world.dir.path().join("Skyrim Special Edition");
    let read = |path: &str| fs::read_to_string(game.join(path)).ok();
    let target = lab.world.target();
    deploy(&mut lab, Some(target));
    assert_eq!(read("Data/scripts/oak.pex").as_deref(), Some("one"));
    let mut rows = lab.world.rows.clone();
    rows.push(Row {
        variant_id: made.variant_id.clone(),
        enabled: false,
    });
    lab.world.rows = rows;
    lab.world.save();
    let target = lab.world.target();
    deploy(&mut lab, Some(target));
    assert_eq!(read("Data/meshes/new.nif"), None);
    assert_eq!(read("enb.ini"), None);
    assert_eq!(read("Data/scripts/oak.pex").as_deref(), Some("1"));
    assert_eq!(read("Data/Skyrim.esm").as_deref(), Some("one"));

    // A folder of the tool can stand for Data, and the next output replaces the last one.
    capture.from = Some("Tool/out".into());
    capture.files = None;
    let target = lab.world.target();
    let second = lab
        .world
        .store
        .capture(&capture, Some(&target), &lab.places, |_| true);
    let second = second.unwrap();
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    let versions = view.variants.iter().filter(|v| v.name == "Output of Forge");
    let versions: Vec<_> = versions.map(|v| v.version.as_str()).collect();
    assert_eq!(versions, [&format!("{} (2)", versions[1]), versions[1]]);
    let rows = &view.profiles[0].rows;
    let rows: Vec<_> = rows.iter().map(|r| (&r.variant_id, r.enabled)).collect();
    assert_eq!(rows[1..], [(&second.variant_id, true)]);
    let files = lab.world.store.list_files(&second.variant_id).unwrap();
    assert_eq!(files[0].path, "textures/a.dds");
    capture.files = Some(vec!["gone".into()]);
    let none = lab
        .world
        .store
        .capture(&capture, None, &lab.places, |_| true);
    assert_eq!(none.unwrap_err().code, "NOTHING_TO_CAPTURE");
}

/// What the page does for "Keep the change".
#[test]
fn a_changed_file_that_somebody_keeps_wins_from_then_on() {
    let mut lab = Lab::new();
    lab.world.store.choose_game().unwrap();
    let oak = lab.world.add("Oak", &[("scripts/oak.pex", b"oak")]);
    lab.world.add("Ash", &[("scripts/oak.pex", b"ash")]);
    let overrides = [("scripts/oak.pex".to_owned(), oak)].into();
    let save = Action::Save {
        target: lab.world.target(),
        rows: lab.world.rows.clone(),
        policy: Some(Policy {
            overrides,
            ..Policy::default()
        }),
    };
    lab.world.store.execute(save).unwrap();
    lab.world.saved();
    let deploy = |lab: &mut Lab| {
        let target = Some(lab.world.target());
        let store = &mut lab.world.store;
        let plan = store.preview_deployment(target, |_| true).unwrap();
        let blocked: Vec<_> = plan.blockers.into_iter().map(|b| b.path).collect();
        if blocked.is_empty() {
            store.apply_deployment(&plan.id, |_| true).unwrap();
        }
        blocked
    };
    let file = "Skyrim Special Edition/Data/scripts/oak.pex";
    let read = |lab: &Lab| fs::read_to_string(lab.world.dir.path().join(file)).unwrap();
    assert_eq!(deploy(&mut lab), [""; 0]);
    assert_eq!(read(&lab), "oak");
    lab.world.store.look_outside(&lab.places).unwrap();

    lab.write(file, "cleaned");
    let asked = deploy(&mut lab);
    assert_eq!(asked, ["Data/scripts/oak.pex"]);
    let event = lab.world.store.look_outside(&lab.places).unwrap().unwrap();
    let capture = Capture {
        event: event.id,
        name: "Changed files".into(),
        from: None,
        files: Some(asked),
    };
    let target = lab.world.target();
    let store = &mut lab.world.store;
    store
        .capture(&capture, Some(&target), &lab.places, |_| true)
        .unwrap();
    lab.world.saved();
    assert_eq!(deploy(&mut lab), [""; 0]);
    assert_eq!(read(&lab), "cleaned");
}

#[test]
fn a_tool_in_the_folder_of_the_game_is_not_looked_at_twice() {
    let lab = Lab::new();
    let game = lab.world.store.selected_game().unwrap().unwrap().folder;
    // On a Mac, the folder for temporary files has two spellings, like every folder on Windows.
    let long = Path::new(&game).canonicalize().unwrap();
    let short = PathBuf::from(long.to_str().unwrap().replacen("/private/", "/", 1));
    for folder in [long, short] {
        let tools = folder.join("Data/Tools");
        std::fs::create_dir_all(&tools).unwrap();
        let program = tools.join("xEdit.exe");
        let store = &lab.world.store;
        let run = store
            .begin_run(false, "xEdit", &program, None, &lab.places)
            .unwrap();
        assert!(run.folders.iter().all(|folder| folder.name != "Tool"));
    }
}

#[test]
fn what_our_own_builder_wrote_is_no_change_from_outside() {
    let mut lab = Lab::new();
    lab.add_pandora();
    let write = |lab: &Lab, name: &str| {
        lab.write(
            &format!("local.library/profiles/default/output/{name}"),
            "new",
        );
    };
    write(&lab, "outfits_output/meshes/old.nif");
    lab.finish(lab.begin_pandora(), 0);
    write(&lab, "outfits_output/meshes/robe.nif");
    write(&lab, "outfits_output/Atrium build.txt");
    write(&lab, "other_output/a.txt");
    lab.begin_pandora();
    let other = "Output/other_output/a.txt".into();
    assert_eq!(from_outside(&lab), [(other, Happened::Added)]);
}

const PANDORA: &str = "Tools/Pandora Behaviour Engine+.exe";
const MADE_THERE: &str = "local.library/profiles/default/output/pandora_output";
impl Lab {
    /// A second connection, such as the page has.
    fn beside(&self) -> Store {
        let catalogue = self.world.dir.path().join("local.db");
        Store::beside(&catalogue, &self.world.store.events()).unwrap()
    }
    fn add_pandora(&mut self) {
        self.write(PANDORA, "tool");
        let tool = self.world.dir.path().join(PANDORA);
        let add = LaunchAction::AddTool {};
        self.world.store.launcher(None, add, Some(&tool)).unwrap();
    }
    fn begin_pandora(&self) -> Running {
        let tool = self.world.dir.path().join(PANDORA);
        let target = Some(self.world.target());
        let store = &self.world.store;
        let run = store.begin_run(false, "Pandora", &tool, target.as_ref(), &self.places);
        run.unwrap()
    }
    /// Pandora writes these files into the folder for its output and ends with this code.
    fn pandora(&self, target: &Target, files: &[(&str, &str)], code: u32) -> Event {
        let tool = self.world.dir.path().join(PANDORA);
        let store = &self.world.store;
        let run = store.begin_run(false, "Pandora", &tool, Some(target), &self.places);
        let folder = format!("local.library/profiles/{}/output/pandora_output", target.id);
        for (path, text) in files {
            self.write(&format!("{folder}/{path}"), text);
        }
        self.finish(run.unwrap(), code)
    }
    fn output(&mut self, event: &Event, target: &Target) -> (String, Made) {
        let store = &mut self.world.store;
        let output = store.capture_output(event.id, target, &self.places, |_| true);
        let output = output.unwrap();
        (output.name, output.made)
    }
    fn profile(&mut self, id: &str) -> crate::Profile {
        let view = self.world.store.execute(crate::Action::Load).unwrap();
        view.profiles.into_iter().find(|p| p.id == id).unwrap()
    }
    fn paths(&self, id: &str) -> Vec<String> {
        let files = self.world.store.list_files(id).unwrap();
        files.into_iter().map(|file| file.path).collect()
    }
}
fn target_of(profile: &crate::Profile) -> Target {
    Target {
        id: profile.id.clone(),
        revision: profile.revision,
    }
}

/// Its own setting counts more than the folder that it is in, and it does not check that one.
#[test]
fn nemesis_works_in_the_game_that_atrium_uses() {
    let lab = Lab::new();
    let store = &lab.world.store;
    let game = store.selected_game().unwrap().unwrap().folder;
    let data = Path::new(&game).join("Data");
    let folder = data.join("Nemesis_Engine");
    fs::create_dir_all(&folder).unwrap();
    let program = folder.join("Nemesis Unlimited Behavior Engine.exe");
    fs::write(&program, "tool").unwrap();
    let settings = folder.join("nemesis.ini");
    fs::write(
        &settings,
        "SkyrimDataDirectory=Z:\\Other\\Data\\\r\nfirst=false\r\n",
    )
    .unwrap();

    let target = lab.world.target();
    let begin = |target| store.begin_run(false, "Nemesis", &program, target, &lab.places);
    store.cancel_run(
        &begin(Some(&target)).unwrap(),
        &Failure::new("DECLINED", "No"),
    );
    let data = crate::path_key::plain_path(data.to_str().unwrap());
    let expected = format!(
        "SkyrimDataDirectory={data}{}\r\nfirst=false\r\n",
        std::path::MAIN_SEPARATOR
    );
    assert_eq!(fs::read_to_string(&settings).unwrap(), expected);

    // It must not start with a setting that nobody could correct.
    fs::remove_file(&settings).unwrap();
    fs::create_dir(&settings).unwrap();
    for target in [Some(&target), None] {
        assert_eq!(begin(target).err().unwrap().code, "UNREADABLE");
    }
    assert!(store.open_runs().unwrap().is_empty());
}

#[test]
fn the_output_of_pandora_keeps_its_mod_up_to_date() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("meshes/a.hkx", b"oak")]);
    lab.write(PANDORA, "tool");
    let tool = lab.world.dir.path().join(PANDORA);
    let add = LaunchAction::AddTool {};
    lab.world.store.launcher(None, add, Some(&tool)).unwrap();

    let target = lab.world.target();
    let files = [("meshes/a.hkx", "one"), ("meshes/b.hkx", "one")];
    let event = lab.pandora(&target, &files, 0);
    assert_eq!(event.details["output"], "pandora_output");
    assert_eq!(event.details["verdict"], "good");
    // Both places of its settings lead to the folders of the profile.
    let folder = lab
        .world
        .dir
        .path()
        .join("local.library/profiles/default/output/pandora_output");
    let game = lab.world.store.selected_game().unwrap().unwrap().folder;
    let data = crate::path_key::plain_path(Path::new(&game).join("Data").to_str().unwrap());
    let beside = "Tools/Settings.json";
    for path in [beside, "Local/Pandora Behaviour Engine/Settings.json"] {
        let text = fs::read(lab.world.dir.path().join(path)).unwrap();
        let settings: Value = serde_json::from_slice(&text).unwrap();
        let own = &settings["games"]["SkyrimSE"];
        assert_eq!(own["gameDataPath"], data);
        let output = Path::new(own["outputPath"].as_str().unwrap());
        assert_eq!(
            output.canonicalize().unwrap(),
            folder.canonicalize().unwrap()
        );
    }

    let name = || "Pandora Output".to_owned();
    assert_eq!(lab.output(&event, &target), (name(), Made::Added));
    let profile = lab.profile("default");
    let first = profile.rows[1].variant_id.clone();
    assert_eq!(profile.rows[0].variant_id, oak);
    assert_eq!(lab.paths(&first), ["meshes/a.hkx", "meshes/b.hkx"]);
    lab.world.saved();

    // It wins over a mod that comes later, and its place stays.
    lab.world.rows = profile.rows;
    let late = lab.world.add("Late", &[("meshes/a.hkx", b"late")]);
    let owners = lab.world.store.owners("default").unwrap();
    assert_eq!(owners["data/meshes/a.hkx"], owners["data/meshes/b.hkx"]);
    // Somebody gave a file to this very version.
    let target = lab.world.target();
    let mut policy = priority::read(&lab.world.store.0, "default").unwrap();
    policy
        .overrides
        .insert("meshes/a.hkx".into(), first.clone());
    let save = crate::Action::Save {
        target,
        rows: lab.world.rows.clone(),
        policy: Some(policy),
    };
    lab.world.store.execute(save).unwrap();
    lab.world.saved();

    // The same files again are no new version.
    let target = lab.world.target();
    let event = lab.pandora(&target, &files, 0);
    assert_eq!(lab.output(&event, &target), (name(), Made::Same));
    assert_eq!(lab.profile("default").revision, target.revision);

    // A run that wrote nothing changes nothing, whatever another tool left there before.
    let others = [
        "local.library/profiles/default/output/pandora_output/other.txt",
        // From when all of them had the same folder, and from one that runs at the same time.
        "local.library/profiles/default/output/meshes/old.nif",
        "local.library/profiles/default/output/xlodgen_output/meshes/a.lod",
    ];
    for path in others {
        lab.write(path, "other");
    }
    std::thread::sleep(Duration::from_millis(100));
    let event = lab.pandora(&target, &[], 0);
    assert_eq!(lab.output(&event, &target), (name(), Made::Nothing));

    std::thread::sleep(Duration::from_millis(100));
    // A file that it did not write again still belongs to its output, and one that it took away
    // does not.
    let both = [("meshes/a.hkx", "two"), ("meshes/c.hkx", "two")];
    let event = lab.pandora(&target, &both, 0);
    fs::remove_file(folder.join("meshes/c.hkx")).unwrap();
    assert_eq!(lab.output(&event, &target), (name(), Made::Updated));
    let rows = lab.profile("default").rows;
    let ids: Vec<_> = rows.iter().map(|row| &row.variant_id).collect();
    assert_eq!((ids[0], ids[2], ids.len()), (&oak, &late, 3));
    assert_ne!(ids[1], &first);
    assert_eq!(lab.paths(ids[1]), ["meshes/a.hkx", "meshes/b.hkx"]);
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    let made = view.variants.iter().filter(|v| v.name == name());
    let families: HashSet<_> = made.clone().map(|v| &v.mod_id).collect();
    assert_eq!((made.count(), families.len()), (1, 1));
}

/// Three of everything would be three times the space.
#[test]
fn a_new_output_replaces_the_one_before() {
    let mut lab = Lab::new();
    lab.add_pandora();
    lab.world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
    lab.world.store.choose_game().unwrap();
    // The versions that are there, and whether the library has their files and no others.
    let there = |lab: &Lab| {
        let all = |sql| {
            let mut find = lab.world.store.0.prepare(sql).unwrap();
            let all = find.query_map([], |r| r.get(0)).unwrap();
            all.collect::<rusqlite::Result<Vec<String>>>().unwrap()
        };
        let blobs = fs::read_dir(lab.world.store.1.join("blobs")).unwrap();
        let blobs = blobs.map(|file| file.unwrap().file_name().into_string().unwrap());
        let files: HashSet<_> = all("SELECT digest FROM variant_files")
            .into_iter()
            .collect();
        assert_eq!(blobs.collect::<HashSet<_>>(), files);
        all("SELECT variant_id FROM archives ORDER BY rowid")
    };
    let run = |lab: &mut Lab, profile: &str, text: &str| {
        let target = target_of(&lab.profile(profile));
        std::thread::sleep(Duration::from_millis(100));
        let files = [("meshes/a.hkx", text), ("meshes/b.hkx", "always")];
        let event = lab.pandora(&target, &files, 0);
        let (_, made) = lab.output(&event, &target);
        let rows = lab.profile(profile).rows;
        (made, rows.last().unwrap().variant_id.clone())
    };
    let deploy = |lab: &mut Lab| {
        let target = Some(target_of(&lab.profile("default")));
        let store = &mut lab.world.store;
        let plan = store.preview_deployment(target, |_| true).unwrap();
        store.apply_deployment(&plan.id, |_| true).unwrap();
    };
    for text in ["one", "two", "three"] {
        let (_, last) = run(&mut lab, "default", text);
        assert_eq!(there(&lab), [last]);
    }

    // The game has the last one until the next deployment, which needs no copy of it then.
    deploy(&mut lab);
    let (_, last) = run(&mut lab, "default", "four");
    assert_eq!(there(&lab).len(), 2);
    deploy(&mut lab);
    assert_eq!(there(&lab), [&*last]);
    let backups = fs::read_dir(lab.world.store.1.join("backups")).unwrap();
    assert_eq!(backups.count(), 0);

    // Another profile keeps its own, until it has a new one too.
    let copy = crate::Action::Create {
        name: "Other".into(),
        source: Some(target_of(&lab.profile("default"))),
    };
    let other = lab.world.store.execute(copy).unwrap().selected_id.unwrap();
    let (_, five) = run(&mut lab, "default", "five");
    deploy(&mut lab);
    assert_eq!(there(&lab), [last, five.clone()]);
    let (_, six) = run(&mut lab, &other, "six");
    assert_eq!(there(&lab), [five, six.clone()]);

    // If an old one cannot go, the new one is there all the same, and the next run tries again.
    deploy(&mut lab);
    let refuse = "CREATE TEMP TRIGGER refuse BEFORE DELETE ON variants
        BEGIN SELECT RAISE(ABORT,'refused'); END";
    lab.world.store.0.execute_batch(refuse).unwrap();
    let (made, seven) = run(&mut lab, &other, "seven");
    assert_eq!(made, Made::Updated);
    assert_eq!(there(&lab).len(), 3);
    let sql = "DROP TRIGGER refuse";
    lab.world.store.0.execute_batch(sql).unwrap();
    assert_eq!(run(&mut lab, &other, "seven"), (Made::Same, seven.clone()));
    let all = there(&lab);
    assert_eq!((all.len(), &all[1]), (2, &seven));
    // A restored catalogue can name one whose files are gone. Making it again brings them back.
    let blobs = lab.world.store.1.join("blobs");
    fs::remove_dir_all(&blobs).unwrap();
    fs::create_dir(&blobs).unwrap();
    assert_eq!(run(&mut lab, &other, "seven").0, Made::Same);
    assert_eq!(fs::read_dir(blobs).unwrap().count(), 2);
}

/// What is in use stays, and so does all that no run of this tool made.
#[test]
fn only_old_output_that_nothing_uses_goes() {
    let mut lab = Lab::new();
    lab.add_pandora();
    let run = |lab: &mut Lab, text: &str| {
        let target = target_of(&lab.profile("default"));
        std::thread::sleep(Duration::from_millis(100));
        let event = lab.pandora(&target, &[("meshes/a.hkx", text)], 0);
        lab.output(&event, &target);
        let rows = lab.profile("default").rows;
        rows.last().unwrap().variant_id.clone()
    };
    let is_there = |lab: &Lab, id: &str| {
        let sql = "SELECT digest FROM variant_files WHERE variant_id=?1";
        let digest = lab
            .world
            .store
            .0
            .query_row(sql, [id], |r| r.get::<_, String>(0));
        digest.is_ok_and(|digest| lab.world.store.1.join("blobs").join(digest).is_file())
    };
    let sql = |lab: &Lab, sql: &str, id: &str| {
        let done = lab.world.store.0.execute(sql, [id]).unwrap();
        assert_eq!(done, 1, "{sql}");
    };
    // Versions of the same mod that somebody brought along, such as from Vortex.
    let imported = lab.world.add("Theirs", &[("meshes/a.hkx", b"theirs")]);
    let other = lab.world.add("Nemesis", &[("meshes/a.hkx", b"nemesis")]);
    lab.world.rows.clear();
    lab.world.save();
    let one = run(&mut lab, "one");
    let family = "UPDATE variants SET version=name,mod_id=(SELECT mod_id FROM variants WHERE id=?1)
        WHERE name IN ('Theirs','Nemesis')";
    assert_eq!(lab.world.store.0.execute(family, [&one]).unwrap(), 2);
    let theirs = "UPDATE archives SET filename='Files that Pandora wrote' WHERE variant_id=?1";
    sql(&lab, theirs, &imported);
    // Atrium made this one, but not of a run of Pandora.
    let db = &lab.world.store.0;
    db.execute_batch("PRAGMA foreign_keys=OFF").unwrap();
    for (table, column) in [
        ("variants", "id"),
        ("archives", "variant_id"),
        ("variant_files", "variant_id"),
    ] {
        let rename = format!("UPDATE {table} SET {column}='made-'||{column} WHERE {column}=?1");
        sql(&lab, &rename, &other);
    }
    db.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    let other = format!("made-{other}");

    let collection = "a".repeat(64);
    let add = "INSERT INTO collections(id,content) VALUES(?1,'{}')";
    sql(&lab, add, &collection);
    let uses = "INSERT INTO collection_mods SELECT id,0,?1,NULL FROM collections";
    sql(&lab, uses, &one);
    let two = run(&mut lab, "two");
    // In another profile, since each run saves the choices of its own one again.
    let create = crate::Action::Create {
        name: "Other".into(),
        source: None,
    };
    lab.world.store.execute(create).unwrap();
    let chosen = "INSERT INTO file_winners SELECT id,'meshes/a.hkx',?1 FROM profiles
        WHERE name='Other'";
    sql(&lab, chosen, &two);
    let three = run(&mut lab, "three");
    assert_eq!([&one, &two, &three].map(|id| is_there(&lab, id)), [true; 3]);

    // Once nothing uses them any more, they go with the next run, also if it changes nothing.
    sql(&lab, "DELETE FROM collections WHERE id=?1", &collection);
    sql(&lab, "DELETE FROM file_winners WHERE variant_id=?1", &two);
    assert_eq!(run(&mut lab, "three"), three);
    assert_eq!([&one, &two].map(|id| is_there(&lab, id)), [false; 2]);
    let stay = [&imported, &other, &three];
    assert_eq!(stay.map(|id| is_there(&lab, id)), [true; 3]);
}

/// BodySlide can build a single outfit, and somebody can have emptied the folder for its output.
#[test]
fn old_output_stays_while_it_has_more_than_the_new_one() {
    for (name, program) in [
        ("BodySlide", "BodySlide x64.exe"),
        ("TexGen", "TexGenx64.exe"),
    ] {
        let mut lab = Lab::new();
        let tool = lab.world.dir.path().join("Tools").join(program);
        lab.write(&format!("Tools/{program}"), "tool");
        let add = LaunchAction::AddTool {};
        lab.world.store.launcher(None, add, Some(&tool)).unwrap();
        let folder = format!(
            "local.library/profiles/default/output/{}_output",
            name.to_lowercase()
        );
        // The files of each version that is there after such a run, from the oldest to the newest.
        let mut run = |files: &[(&str, &str)]| {
            let _ = fs::remove_dir_all(lab.world.dir.path().join(&folder));
            std::thread::sleep(Duration::from_millis(100));
            let target = target_of(&lab.profile("default"));
            let store = &lab.world.store;
            let run = store.begin_run(false, name, &tool, Some(&target), &lab.places);
            for (path, text) in files {
                lab.write(&format!("{folder}/meshes/{path}"), text);
            }
            let event = lab.finish(run.unwrap(), 0);
            lab.output(&event, &target);
            let sql = "SELECT variant_id FROM archives ORDER BY rowid";
            let mut find = lab.world.store.0.prepare(sql).unwrap();
            let all = find.query_map([], |r| r.get::<_, String>(0)).unwrap();
            let all = all.map(|id| lab.paths(&id.unwrap()).len());
            all.collect::<Vec<_>>()
        };
        // TexGen makes everything again.
        let left: &[usize] = match name {
            "BodySlide" => &[2, 1],
            _ => &[1],
        };
        assert_eq!(run(&[("a.nif", "1"), ("b.nif", "1")]), [2]);
        // Each run compares with its own result, so the first one stays and the second one goes.
        assert_eq!(run(&[("a.nif", "2")]), left, "{name}");
        assert_eq!(run(&[("a.nif", "3")]), left, "{name}");
        assert_eq!(run(&[("a.nif", "4"), ("b.nif", "4")]), [2], "{name}");
    }
}

/// Such as after a full drive, or when nobody saw how it ended.
#[test]
fn a_mod_gets_what_it_lacks_from_the_runs_before() {
    let mut lab = Lab::new();
    lab.add_pandora();
    let target = lab.world.target();
    let pause = || std::thread::sleep(Duration::from_millis(100));
    lab.pandora(&target, &[("meshes/failed.hkx", "one")], 1);
    pause();
    lab.pandora(&target, &[("meshes/a.hkx", "one")], 0);
    pause();
    let event = lab.pandora(&target, &[("meshes/b.hkx", "one")], 0);
    assert_eq!(lab.output(&event, &target).1, Made::Added);
    let made = lab.profile("default").rows[0].variant_id.clone();
    assert_eq!(lab.paths(&made), ["meshes/a.hkx", "meshes/b.hkx"]);

    // Somebody took that mod away, so nothing waits for it any more.
    lab.world.saved();
    lab.world.save();
    pause();
    let target = lab.world.target();
    let event = lab.pandora(&target, &[("meshes/c.hkx", "one")], 0);
    assert_eq!(lab.output(&event, &target).1, Made::Added);
    let made = lab.profile("default").rows[0].variant_id.clone();
    assert_eq!(lab.paths(&made), ["meshes/c.hkx"]);
}

const XLODGEN: &str = "local.library/profiles/default/output/xlodgen_output/textures";

/// xLODGen skips every terrain texture that is there already, and TexGen has to start without the
/// old ones.
#[test]
fn old_output_is_out_of_the_way_before_textures_are_made_again() {
    let mut lab = Lab::new();
    for (name, program) in [("xLODGen", "xLODGenx64.exe"), ("TexGen", "TexGenx64.exe")] {
        let tool = lab.world.dir.path().join("Tools").join(program);
        lab.write(&format!("Tools/{program}"), "tool");
        let add = LaunchAction::AddTool {};
        lab.world.store.launcher(None, add, Some(&tool)).unwrap();
        let folder = format!(
            "local.library/profiles/default/output/{}_output/textures",
            name.to_lowercase()
        );
        let mut run = |files: &[(&str, &str)], code| {
            let target = target_of(&lab.profile("default"));
            let store = &lab.world.store;
            let run = store.begin_run(false, name, &tool, Some(&target), &lab.places);
            for (path, text) in files {
                let path = format!("{folder}/{path}");
                if !lab.world.dir.path().join(&path).exists() {
                    lab.write(&path, &format!("{name} {text}"));
                }
            }
            let event = lab.finish(run.unwrap(), code);
            (code == 0).then(|| lab.output(&event, &target).1)
        };
        assert_eq!(run(&[("a.dds", "1"), ("b.dds", "1")], 0), Some(Made::Added));
        std::thread::sleep(Duration::from_millis(100));
        // What a run left that failed is no output, and must not be in the way either.
        run(&[("a.dds", "broken")], 1);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(run(&[], 0), Some(Made::Nothing));
        assert_eq!(run(&[("a.dds", "2")], 0), Some(Made::Updated));
        let rows = lab.profile("default").rows;
        let made = &rows.last().unwrap().variant_id;
        let files = lab.world.store.list_files(made).unwrap();
        let read = |file: &crate::LibraryFile| {
            let blob = lab.world.store.1.join("blobs").join(&file.digest);
            (file.path.clone(), fs::read_to_string(blob).unwrap())
        };
        let files: Vec<_> = files.iter().map(read).collect();
        let file = |path: &str, text: &str| (format!("textures/{path}"), format!("{name} {text}"));
        // xLODGen makes one worldspace at a time, so the other ones stay in its mod.
        let others = (name == "xLODGen").then(|| file("b.dds", "1"));
        let expected: Vec<_> = [file("a.dds", "2")].into_iter().chain(others).collect();
        assert_eq!(files, expected, "{name}");
    }
}

/// The next version of its mod takes the other worldspaces from the library, which can lose one.
#[test]
fn a_file_that_the_library_lost_does_not_keep_new_output_out_of_its_mod() {
    let mut lab = Lab::new();
    lab.write("Tools/xLODGenx64.exe", "tool");
    let dir = lab.world.dir.path().to_owned();
    let tool = dir.join("Tools/xLODGenx64.exe");
    let add = LaunchAction::AddTool {};
    lab.world.store.launcher(None, add, Some(&tool)).unwrap();
    let mut run = |files: &[&str]| {
        let target = target_of(&lab.profile("default"));
        let store = &lab.world.store;
        let run = store.begin_run(false, "xLODGen", &tool, Some(&target), &lab.places);
        for file in files {
            lab.write(&format!("{XLODGEN}/{file}"), file);
        }
        let event = lab.finish(run.unwrap(), 0);
        let made = lab.output(&event, &target).1;
        std::thread::sleep(Duration::from_millis(100));
        let id = lab
            .profile("default")
            .rows
            .last()
            .unwrap()
            .variant_id
            .clone();
        (made, lab.world.store.list_files(&id).unwrap())
    };
    let (_, files) = run(&["a.dds", "b.dds", "c.dds"]);
    let lost = files.iter().find(|file| file.path == "textures/b.dds");
    let lost = format!("local.library/blobs/{}", lost.unwrap().digest);
    fs::remove_file(dir.join(lost)).unwrap();
    let (made, files) = run(&["d.dds"]);
    assert_eq!(made, Made::Updated);
    let files: Vec<_> = files.into_iter().map(|file| file.path).collect();
    assert_eq!(
        files,
        ["a.dds", "c.dds", "d.dds"].map(|file| format!("textures/{file}"))
    );
}

/// It can take hours, so what is not in the mod yet stays, such as after a full drive.
#[test]
fn xlodgen_loses_nothing_that_is_not_in_its_mod() {
    let mut lab = Lab::new();
    lab.write("Tools/xLODGenx64.exe", "tool");
    let tool = lab.world.dir.path().join("Tools/xLODGenx64.exe");
    let add = LaunchAction::AddTool {};
    lab.world.store.launcher(None, add, Some(&tool)).unwrap();
    let mut run = |file: &str, code| {
        let target = target_of(&lab.profile("default"));
        let store = &lab.world.store;
        let run = store.begin_run(false, "xLODGen", &tool, Some(&target), &lab.places);
        lab.write(&format!("{XLODGEN}/{file}"), file);
        let event = lab.finish(run.unwrap(), code);
        std::thread::sleep(Duration::from_millis(100));
        event
    };
    run("a.dds", 0);
    run("broken.dds", 1);
    let event = run("b.dds", 0);
    let target = target_of(&lab.profile("default"));
    assert_eq!(lab.output(&event, &target).1, Made::Added);
    let made = lab
        .profile("default")
        .rows
        .last()
        .unwrap()
        .variant_id
        .clone();
    let files = lab.world.store.list_files(&made).unwrap();
    let files: Vec<_> = files.into_iter().map(|file| file.path).collect();
    let all = ["a.dds", "b.dds", "broken.dds"].map(|file| format!("textures/{file}"));
    assert_eq!(files, all);
}

#[test]
fn the_output_of_a_tool_does_not_wait_for_the_look_at_the_game() {
    let mut lab = Lab::new();
    lab.add_pandora();
    let target = lab.world.target();
    let run = lab.begin_pandora();
    let id = run.id;
    assert!(run.awaited);
    lab.write(&format!("{MADE_THERE}/meshes/a.hkx"), "one");
    lab.write("Skyrim Special Edition/Data/New.txt", "new");
    lab.write(
        "Documents/My Games/Skyrim Special Edition/SKSE/crash-2026-12-30.log",
        CRASH,
    );
    let made = ("Output/pandora_output/meshes/a.hkx", Happened::Added);
    let new = ("Data/New.txt", Happened::Added);
    // Atrium writes this for the first start.
    let settings = ("Tool/Settings.json", Happened::Added);
    let crash = ("Documents/SKSE/crash-2026-12-30.log", Happened::Added);
    let named = |files: &[(&str, Happened)]| -> Vec<_> {
        let files = files.iter();
        files
            .map(|(path, kind)| (path.to_string(), *kind))
            .collect()
    };

    let (mut store, places) = (lab.beside(), lab.places.clone());
    let mut late = None;
    let event = lab.finish_telling(run, 0, |event| {
        assert_eq!(event.details["verdict"], "good");
        assert_eq!(event.outcome.as_deref(), Some("done"));
        assert!(event.ended.is_some());
        assert_eq!(lab.files(&event), named(&[made]));
        let output = store.capture_output(event.id, &target, &places, |_| true);
        assert_eq!(output.unwrap().made, Made::Added);
        // Who asks for changes meanwhile gets all of them.
        late = Some(thread::spawn(move || {
            store.look_outside(&places).unwrap();
            store.events().all_files(event.id).unwrap().len()
        }));
        thread::sleep(Duration::from_millis(50));
    });
    assert_eq!(late.unwrap().join().unwrap(), 4);
    assert_eq!(lab.files(&event), named(&[new, crash, made, settings]));
    // That Skyrim crashed at the same time says nothing about the tool, but is in its report.
    assert_eq!(event.details["verdict"], "good");
    let findings = lab.world.store.run_report(id).unwrap().findings;
    assert_eq!(findings[0].kind, "crash");
    assert!(lab.world.store.open_runs().unwrap().is_empty());
    assert_eq!(from_outside(&lab), []);

    // One that failed keeps its output to itself.
    let run = lab.begin_pandora();
    lab.write(&format!("{MADE_THERE}/meshes/a.hkx"), "broken");
    let event = lab.finish_telling(run, 1, |_| panic!("nobody may take this"));
    assert_eq!(event.details["verdict"], "failed");
    let changed = ("Output/pandora_output/meshes/a.hkx", Happened::Changed);
    assert_eq!(lab.files(&event), named(&[changed]));
}

/// Whether a deployment waits for the output of a run.
fn awaited(events: &Events) -> bool {
    let sql = "SELECT EXISTS(SELECT 1 FROM running WHERE json_extract(state,'$.awaited'))";
    events.db().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn a_deployment_right_after_a_tool_is_no_part_of_its_run() {
    for fails in [false, true] {
        let mut lab = Lab::new();
        lab.write("Skyrim Special Edition/Data/a.txt", "the original");
        lab.world.add("Oak", &[("a.txt", b"a"), ("b.txt", b"b")]);
        lab.world.store.choose_game().unwrap();
        lab.add_pandora();
        let run = lab.begin_pandora();
        lab.write(&format!("{MADE_THERE}/meshes/a.hkx"), "one");
        lab.write("Skyrim Special Edition/Data/New.txt", "new");

        let (mut store, target) = (lab.beside(), lab.world.target());
        let game = lab.world.dir.path().join("Skyrim Special Edition");
        let mut deploys = None;
        let event = lab.finish_telling(run, 0, |_| {
            let (halfway, wait) = std::sync::mpsc::channel();
            deploys = Some(thread::spawn(move || {
                let plan = store.preview_deployment(Some(target), |_| true).unwrap();
                let events = store.events();
                let done = store.apply_deployment(&plan.id, |progress| {
                    let moving = progress.stage == "Moving files into place";
                    if fails && moving && progress.done == 0 {
                        // Then it cannot move the second file, and takes the first one back.
                        let stage = fs::read_dir(&game).unwrap().flatten();
                        let mut stage = stage.map(|entry| entry.path());
                        let name = |path: &PathBuf| path.file_name().unwrap().to_owned();
                        let ours = |path: &PathBuf| name(path).to_string_lossy().starts_with(STAGE);
                        // The stage begins with two reports.
                        let _ = fs::remove_file(stage.find(ours).unwrap().join("1.new"));
                    }
                    let halfway_there = match fails {
                        true => progress.stage == "Restoring files",
                        false => moving && progress.done > 0,
                    };
                    if halfway_there {
                        // The look at the game begins now, and nothing waits for the output any more.
                        halfway.send(()).unwrap_or_default();
                        while awaited(&events) {
                            thread::sleep(Duration::from_millis(5));
                        }
                        thread::sleep(Duration::from_millis(200));
                    }
                    true
                });
                done.map(drop).map_err(|failure| failure.code)
            }));
            wait.recv().unwrap();
        });
        let done = deploys.unwrap().join().unwrap();
        assert_eq!(done.is_err(), fails, "{done:?}");
        let files = [
            "Data/New.txt",
            "Output/pandora_output/meshes/a.hkx",
            "Tool/Settings.json",
        ];
        let files = files.map(|path| (path.to_owned(), Happened::Added));
        assert_eq!(lab.files(&event), files);
        lab.world.store.look_outside(&lab.places).unwrap();
        assert_eq!(from_outside(&lab), []);
    }
}

#[test]
fn every_profile_has_its_own_output() {
    let mut lab = Lab::new();
    lab.write(PANDORA, "tool");
    let tool = lab.world.dir.path().join(PANDORA);
    let add = LaunchAction::AddTool {};
    lab.world.store.launcher(None, add, Some(&tool)).unwrap();
    let create = crate::Action::Create {
        name: "Second".into(),
        source: None,
    };
    let view = lab.world.store.execute(create).unwrap();
    let second = view.selected_id.unwrap();
    let own = target_of(&lab.profile("default"));
    let other = target_of(&lab.profile(&second));

    let event = lab.pandora(&own, &[("meshes/a.hkx", "first")], 0);
    assert_eq!(lab.output(&event, &own).1, Made::Added);
    // The other profile is still open.
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    assert_eq!(view.selected_id.as_ref(), Some(&second));
    let event = lab.pandora(&other, &[("meshes/b.hkx", "second")], 0);
    assert_eq!(lab.output(&event, &own).1, Made::Nothing);
    assert_eq!(lab.output(&event, &other).1, Made::Added);
    let made = |lab: &mut Lab, id: &str| {
        let row = lab.profile(id).rows.remove(0);
        lab.paths(&row.variant_id)
    };
    assert_eq!(made(&mut lab, "default"), ["meshes/a.hkx"]);
    assert_eq!(made(&mut lab, &second), ["meshes/b.hkx"]);
}

#[test]
fn pandora_does_not_start_without_its_settings() {
    let lab = Lab::new();
    lab.write(PANDORA, "tool");
    lab.write("Tools/Settings.json", "{");
    let tool = lab.world.dir.path().join(PANDORA);
    let mut world = lab.world;
    let add = LaunchAction::AddTool {};
    let id = world.store.launcher(None, add, Some(&tool)).unwrap();
    let id = id.tools[0].id.clone();
    let target = world.target();
    let begin = |world: &World| {
        let store = &world.store;
        store.begin_run(false, "Pandora", &tool, Some(&target), &lab.places)
    };
    assert_eq!(begin(&world).unwrap_err().code, "PANDORA_SETTINGS");
    let runs = EventQuery {
        kinds: vec!["tool".into()],
        limit: 5,
        ..EventQuery::default()
    };
    assert!(world.store.events().list(&runs).unwrap().is_empty());
    // Somebody who took the folder out of the arguments wants it elsewhere.
    let arguments = String::new();
    let set = LaunchAction::SetArguments { id, arguments };
    world.store.launcher(None, set, None).unwrap();
    let run = begin(&world).unwrap();
    assert_eq!(
        world
            .store
            .events()
            .get(run.id)
            .unwrap()
            .details
            .get("output"),
        None
    );
}
