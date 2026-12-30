use super::*;
use crate::{
    handover::IniChange,
    plugins::tests::{plugin, World},
    runs::{Places, Verdict},
};
use atrium_run::{End, Outcome, Process, Source as From};
use std::time::{Duration, SystemTime};

const HOUR_OF_PLAY: u64 = 3600;

struct Lab {
    world: World,
    places: Places,
    crashes: usize,
}
impl Lab {
    fn new() -> Self {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        let places = Places {
            documents: Some(world.dir.path().join("Documents")),
            local: Some(world.dir.path().join("Local")),
            ..Places::default()
        };
        world.store.collect_solved(true).unwrap();
        Self {
            world,
            places,
            crashes: 0,
        }
    }
    /// Plays for a while. With a DLL, Skyrim crashes in it.
    fn play(&mut self, dll: Option<&str>, seconds: u64) -> Event {
        let store = &self.world.store;
        let dir = self.world.dir.path();
        let program = dir.join("Skyrim Special Edition/SkyrimSE.exe");
        let target = self.world.target();
        let mut running = store
            .begin_run(true, "Skyrim", &program, Some(&target), &self.places)
            .unwrap();
        if let Some(dll) = dll {
            self.crashes += 1;
            let logs = dir.join("Documents/My Games/Skyrim Special Edition/SKSE");
            fs::create_dir_all(&logs).unwrap();
            let text = format!(
                "Skyrim SSE v1.6.1170\nCrashLoggerSSE v1-15-0-0 Dec 24 2024 00:53:02\n\n\
                 Unhandled exception \"EXCEPTION_ACCESS_VIOLATION\" at 0x7FFB25F41B2C {dll}+0001B2C\tmov rax, [rcx]\n\n\
                 PROBABLE CALL STACK:\n\t[0] 0x7FFB25F41B2C {dll}+0001B2C\n"
            );
            fs::write(logs.join(format!("crash-{}.log", self.crashes)), text).unwrap();
        }
        let now = SystemTime::now();
        let process = Process {
            pid: 7,
            path: "SkyrimSE.exe".into(),
            started: now - Duration::from_secs(seconds),
            ended: Some(now),
            code: Some(if dll.is_some() { 0xC000_0005 } else { 0 }),
            real: true,
            source: From::Run,
        };
        let started = Process {
            ended: None,
            code: None,
            ..process.clone()
        };
        running.saw(&store.events(), &atrium_run::Event::Started(started));
        let outcome = Outcome {
            end: End::Ended(process.clone()),
            at: now,
            processes: vec![process],
            complete: true,
        };
        store.finish_run(running, Some(&outcome)).unwrap()
    }
    fn crash(&mut self, dll: &str) {
        let run = self.play(Some(dll), HOUR_OF_PLAY);
        assert_eq!(run.details["verdict"], "crashed");
    }
    fn good(&mut self, times: usize) {
        for _ in 0..times {
            let run = self.play(None, HOUR_OF_PLAY);
            assert_eq!(run.details["verdict"], "good");
        }
    }
    fn turn(&mut self, id: &str, on: bool) {
        let mut rows = self.world.rows.iter_mut();
        rows.find(|row| row.variant_id == id).unwrap().enabled = on;
        self.world.save();
    }
    /// A check of the page Problems, two minutes after the last one.
    fn check(&mut self) -> Vec<String> {
        let target = self.world.target();
        let store = &mut self.world.store;
        let mut book = store.book();
        for open in &mut book.open {
            open.found -= 2 * MINUTE;
        }
        store.save_book(&book).unwrap();
        let found = store
            .problems(&target, &self.places, &mut |_| true)
            .unwrap();
        store.note_problems(&target.id, &found);
        found.into_iter().map(|problem| problem.key).collect()
    }
    fn files(&self) -> Vec<String> {
        let files = self.world.store.solved_files().into_iter();
        files
            .map(|path| fs::read_to_string(path).unwrap())
            .collect()
    }
    /// The only file, which is gone afterwards.
    fn file(&self) -> String {
        let paths = self.world.store.solved_files();
        let mut files = self.files();
        assert_eq!(files.len(), 1, "{files:#?}");
        fs::remove_file(&paths[0]).unwrap();
        files.remove(0)
    }
}
#[track_caller]
fn has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "{part} is not in {text}");
    }
}

#[test]
fn a_crash_that_the_user_solved_gets_a_file() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("SKSE/Plugins/oak.dll", b"dll")]);
    let sql = "INSERT INTO nexus_files(variant_id,mod_id,file_id) VALUES(?1,1234,1)";
    lab.world.store.0.execute(sql, [&oak]).unwrap();
    for _ in 0..3 {
        lab.crash("oak.dll");
    }
    lab.turn(&oak, false);
    // One that ends after a minute says nothing.
    lab.play(None, 60);
    lab.good(2);
    assert!(lab.files().is_empty());
    // What it knows survives a restart.
    lab.world.store = Store::open(&lab.world.store.catalogue()).unwrap();
    lab.good(1);
    let path = lab.world.store.solved_files().remove(0);
    let text = lab.file();
    has(
        &text,
        &[
            "# Solved: Skyrim crashed in oak.dll\n",
            "- Place: oak.dll+0001B2C\n",
            "- Error: EXCEPTION_ACCESS_VIOLATION\n",
            "- Exit code: 0xC0000005\n",
            "- Bad runs: 3 of 3, ",
            "- Good runs since: 3, ",
            "- Certainty: likely",
            "Skyrim crashed inside oak.dll. It is from Oak 1.",
            "## What solved it\n\n- Turned off: Oak 1 (Nexus Mods 1234)\n",
            "Nothing was repaired.",
        ],
    );
    let name = path.file_name().unwrap().to_str().unwrap().to_owned();
    let id = text.lines().find_map(|line| line.strip_prefix("- ID: "));
    assert_eq!(name, format!("{} {}.md", day(now()), id.unwrap()));
    let dir = lab.world.dir.path().to_string_lossy().into_owned();
    let home = std::env::var("USERPROFILE")
        .or(std::env::var("HOME"))
        .unwrap();
    for private in [&dir, &home, "default", "Default", "crash-1.log"] {
        assert!(!text.contains(private), "{private} is in {text}");
    }
    // It is told once.
    lab.good(3);
    assert!(lab.files().is_empty());
}

#[test]
fn nothing_is_written_until_the_user_wants_that() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("SKSE/Plugins/oak.dll", b"dll")]);
    let store = &lab.world.store;
    assert!(!store.collect_solved(false).unwrap().on);
    lab.crash("oak.dll");
    lab.turn(&oak, false);
    lab.good(3);
    // An old crash is no reason for a file either.
    assert!(lab.world.store.collect_solved(true).unwrap().on);
    let ash = lab.world.add("Ash", &[("a.dds", b"1")]);
    lab.good(4);
    assert!(lab.files().is_empty());
    let expected = Solved { on: true, files: 0 };
    assert_eq!(lab.world.store.solved(), expected);
    // A damaged book turns it off and breaks nothing.
    fs::write(lab.world.store.catalogue().with_file_name(BOOK), "{").unwrap();
    lab.turn(&ash, false);
    lab.good(1);
    assert!(!lab.world.store.solved().on);
}

#[test]
fn a_crash_that_only_comes_now_and_then_takes_more_good_runs() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("SKSE/Plugins/oak.dll", b"dll")]);
    // Two of four. The first and the last good one had the same mods.
    lab.good(1);
    lab.crash("oak.dll");
    lab.crash("oak.dll");
    lab.good(1);
    lab.turn(&oak, false);
    lab.good(5);
    assert!(lab.files().is_empty());
    lab.good(1);
    has(
        &lab.file(),
        &["- Bad runs: 2 of 4, ", "- Good runs since: 6, "],
    );
}

#[test]
fn a_crash_that_went_away_by_itself_is_not_solved() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("SKSE/Plugins/oak.dll", b"dll")]);
    lab.crash("oak.dll");
    lab.good(4);
    lab.world.add("Ash", &[("a.dds", b"1")]);
    // One of five.
    lab.good(14);
    assert!(lab.files().is_empty());
}

#[test]
fn several_changes_leave_the_solution_open() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("Oak.esp", &plugin(0, &[]))]);
    lab.crash("ash.dll");
    lab.turn(&oak, false);
    lab.world.add("Ash", &[("SKSE/Plugins/ash.dll", b"new")]);
    let change = IniChange {
        file: "Skyrim.ini".into(),
        section: "General".into(),
        key: "uExterior Cell Buffer".into(),
        value: Some("36".into()),
    };
    let target = lab.world.target();
    lab.world.store.set_ini(&target, &[change]).unwrap();
    let game = lab.world.dir.path().join("Skyrim Special Edition");
    fs::write(game.join("d3d11.dll"), "from another site").unwrap();
    lab.good(3);
    let text = lab.file();
    has(
        &text,
        &[
            "- Certainty: unconfirmed",
            "- Added: Ash 1\n",
            "- Turned off: Oak 1\n",
            "- Setting Skyrim.ini [General] uExterior Cell Buffer: from not set to 36\n",
            "- Files of the game changed without Atrium: d3d11.dll\n",
        ],
    );
    assert!(!text.contains("Nothing was repaired"));
}

#[test]
fn a_solution_that_did_not_hold_is_told_too() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("a.dds", b"1")]);
    let ash = lab.world.add("Ash", &[("b.dds", b"1")]);
    lab.crash("elm.dll");
    lab.turn(&oak, false);
    lab.good(3);
    let first = lab.file();
    let id = first.lines().find_map(|line| line.strip_prefix("- ID: "));
    lab.crash("elm.dll");
    let earlier = format!("- Earlier solution: {}\n", id.unwrap());
    has(
        &lab.file(),
        &[
            "# Not solved: Skyrim crashed in elm.dll\n",
            &earlier,
            "## What did not hold\n\n- Turned off: Oak 1\n",
        ],
    );
    lab.crash("elm.dll");
    assert!(lab.files().is_empty());
    lab.turn(&ash, false);
    // The three good runs before it came back count as well: two of five.
    lab.good(7);
    assert!(lab.files().is_empty());
    lab.good(1);
    let did_not = format!("- Earlier solution: did not hold: {}\n", id.unwrap());
    has(
        &lab.file(),
        &[&did_not, "- Bad runs: 2 of 5", "- Turned off: Ash 1\n"],
    );
}

#[test]
fn undoing_a_solution_confirms_it() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("a.dds", b"1")]);
    let ash = lab.world.add("Ash", &[("b.dds", b"1")]);
    lab.crash("elm.dll");
    lab.turn(&oak, false);
    lab.turn(&ash, false);
    lab.good(3);
    has(&lab.file(), &["- Certainty: unconfirmed"]);
    lab.turn(&oak, true);
    lab.crash("elm.dll");
    has(
        &lab.file(),
        &[
            "# Confirmed: Skyrim crashed in elm.dll\n",
            "- Certainty: confirmed",
            "## What solved it\n\n- Turned off: Oak 1\n",
            "## What made no difference\n\n- Turned off: Ash 1\n",
        ],
    );
    // The same again is nothing new.
    lab.turn(&oak, false);
    lab.good(3);
    lab.turn(&oak, true);
    lab.crash("elm.dll");
    assert!(lab.files().is_empty());
}

#[test]
fn what_a_button_of_atrium_solved_gets_no_file() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("a.dds", b"1")]);
    lab.crash("elm.dll");
    lab.world.store.helped("default", &["OAK".into()]);
    lab.turn(&oak, false);
    lab.good(3);
    assert!(lab.files().is_empty());
}

#[test]
fn the_word_of_the_user_about_a_run_counts() {
    let mut lab = Lab::new();
    let oak = lab.world.add("Oak", &[("a.dds", b"1")]);
    let bad = lab.play(None, HOUR_OF_PLAY);
    let said = Some(Verdict::Hung);
    lab.world.store.set_verdict(bad.id, said).unwrap();
    lab.turn(&oak, false);
    lab.good(2);
    let short = lab.play(None, 60);
    assert!(lab.files().is_empty());
    let said = Some(Verdict::Good);
    lab.world.store.set_verdict(short.id, said).unwrap();
    has(&lab.file(), &["# Solved: Skyrim stopped responding\n"]);
}

#[test]
fn a_problem_that_the_user_solved_gets_a_file() {
    let mut lab = Lab::new();
    lab.world
        .add("Oak", &[("Oak.esp", &plugin(0, &["Gone.esm"]))]);
    assert!(lab.check().contains(&"Gone.esm".to_owned()));
    lab.check();
    lab.world.add("Gone", &[("Gone.esm", &plugin(1, &[]))]);
    assert!(!lab.check().contains(&"Gone.esm".to_owned()));
    has(
        &lab.file(),
        &[
            "# Solved: Gone.esm is missing\n",
            "- Kind: problem that Atrium found\n",
            "- Certainty: likely",
            "## What Atrium said\n",
            "## What solved it\n\n- Added: Gone 1\n",
        ],
    );
    lab.check();
    assert!(lab.files().is_empty());
}

#[test]
fn a_problem_is_not_solved_by_turning_its_mod_off() {
    let mut lab = Lab::new();
    let deep = lab.world.add("Deep", &[("Deep files/more/a.dds", b"3")]);
    let is_there = |keys: Vec<String>| keys.contains(&"WRONG_FOLDER".to_owned());
    assert!(is_there(lab.check()));
    lab.check();
    lab.turn(&deep, false);
    assert!(!is_there(lab.check()));
    assert!(lab.files().is_empty());
    // Here, that is what Atrium suggests, and the file says so.
    let oak = [("Oak.esp", &plugin(0, &["Gone.esm"])[..])];
    let oak = lab.world.add("Oak", &oak);
    lab.check();
    lab.check();
    lab.turn(&oak, false);
    lab.check();
    has(
        &lab.file(),
        &["- Turned off: Oak 1\n", "Nothing was repaired."],
    );
}

#[test]
fn a_problem_that_a_button_solved_gets_no_file() {
    let mut lab = Lab::new();
    lab.world
        .add("Oak", &[("Oak.esp", &plugin(0, &["Gone.esm"]))]);
    lab.check();
    lab.world.store.helped("default", &["Gone.esm".into()]);
    // It may have to download something first.
    lab.check();
    lab.world.add("Gone", &[("Gone.esm", &plugin(1, &[]))]);
    lab.check();
    assert!(lab.files().is_empty());
}

#[test]
fn a_problem_of_a_moment_is_none() {
    let mut lab = Lab::new();
    lab.world
        .add("Oak", &[("Oak.esp", &plugin(0, &["Gone.esm"]))]);
    lab.check();
    lab.world.add("Gone", &[("Gone.esm", &plugin(1, &[]))]);
    let found = lab
        .world
        .store
        .problems(&lab.world.target(), &lab.places, &mut |_| true)
        .unwrap();
    lab.world.store.note_problems("default", &found);
    assert!(lab.files().is_empty());
}

#[test]
fn a_search_for_a_broken_mod_solves_nothing_yet() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("a.dds", b"1")]);
    lab.world.add("Ash", &[("b.dds", b"1")]);
    let target = lab.world.target();
    let search = lab.world.store.begin_search(&target, None).unwrap();
    assert!(lab.world.store.is_trial(&search.trial).unwrap());
    assert!(!lab.world.store.is_trial("default").unwrap());
}

#[test]
fn a_letter_has_nothing_private() {
    let lab = Lab::new();
    let store = &lab.world.store;
    let folder = store.open_solved().unwrap();
    let file = folder.join("2026-12-30 0123456789ab.md");
    let letter = |text: &str| {
        fs::write(&file, text).unwrap();
        store.letter(&file, &["made-up-token"])
    };
    let home = std::env::var("USERPROFILE")
        .or(std::env::var("HOME"))
        .unwrap();
    let text = format!(
        "# Solved: Oak\n\n- ID: 0123456789ab\n- made-up-token {}\n",
        home
    );
    let sent = letter(&text).unwrap();
    assert_eq!(
        (sent.id.as_str(), sent.title.as_str()),
        ("0123456789ab", "Solved: Oak")
    );
    has(&sent.body, &["- <secret> ", "~\n"]);
    let head = "# Solved: Oak\n\n- ID: 0123456789ab\n- ";
    for path in [
        "D:\\Mods\\Oak",
        "in E:/Mods",
        "\\\\server\\mods",
        "~/Mods",
        "~\\Mods",
        "/home/x/y",
    ] {
        let failure = letter(&format!("{head}{path}\n")).unwrap_err();
        assert_eq!(failure.code, "PRIVATE", "{path}");
    }
    letter(&format!("{head}https://example.com/a Data/Oak.esp ~5\n")).unwrap();
    let sent = letter(&format!("# {}\n- ID: 1\n", "ö".repeat(300))).unwrap();
    assert_eq!(sent.title, "ö".repeat(200));
    for text in ["", "Solved: Oak\n- ID: 1\n", "# Solved: Oak\n"] {
        assert_eq!(letter(text).unwrap_err().code, "ODD_FILE", "{text}");
    }
    let long = format!("{head}{}", "a".repeat(LONGEST as usize));
    assert_eq!(letter(&long).unwrap_err().code, "ODD_FILE");
    // Others are not for this.
    fs::write(folder.join("notes.txt"), "mine").unwrap();
    assert_eq!(store.solved_files(), [file]);
}
