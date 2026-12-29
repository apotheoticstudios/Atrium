//! The test program starts copies of itself. Each copy learns from its environment what to do.
use super::*;
use std::{
    env, fs,
    process::Command,
    sync::Arc,
    thread::{self, sleep},
    time::UNIX_EPOCH,
};
use tempfile::TempDir;

const LOADER: &str = "skse64_loader.exe";
const GAME: &str = "SkyrimSE.exe";
const CHILD: [&str; 3] = ["tests::child", "--exact", "--nocapture"];
/// What a copy does, and the code that it ends with.
const ROLE: &str = "ATRIUM_RUN_ROLE";
/// A copy waits for this file, or writes it.
const FILE: &str = "ATRIUM_RUN_FILE";
const WORDS: &str = "ATRIUM_RUN_WORDS";

/// This only does something in a copy.
#[test]
fn child() {
    let Ok(role) = env::var(ROLE) else { return };
    let (role, code) = role.split_once(' ').unwrap();
    let file = PathBuf::from(env::var_os(FILE).unwrap());
    match role {
        "exit" => {}
        "wait" => wait_for(|| file.exists()),
        "load" => drop(copy(
            &env::current_exe().unwrap().with_file_name(GAME),
            "wait 7",
            &file,
        )),
        "tell" => fs::write(file, tell()).unwrap(),
        #[cfg(windows)]
        "many" => (0..2 * LISTED).for_each(|count| {
            let helper = env::current_exe().unwrap();
            let stop = file.with_extension(count.to_string());
            copy(&helper, "wait 0", &stop).wait().unwrap();
        }),
        #[cfg(windows)]
        "hang" => windows::hang(&file),
        _ => unreachable!(),
    }
    std::process::exit(code.parse().unwrap());
}

/// Starts a copy without Atrium's help, as Steam or a loader would.
fn copy(program: &Path, role: &str, file: &Path) -> std::process::Child {
    let mut command = Command::new(program);
    command.args(CHILD).env(ROLE, role).env(FILE, file);
    command.spawn().unwrap()
}

/// What a copy got from the program that started it. On Windows that is the whole text.
fn tell() -> String {
    #[cfg(windows)]
    let line = windows::line();
    #[cfg(not(windows))]
    let line = env::args().skip(1).collect::<Vec<_>>().join("|");
    let mut told = vec![env::current_dir().unwrap().to_str().unwrap().into(), line];
    let words = env::vars().filter(|(name, _)| name.eq_ignore_ascii_case(WORDS));
    told.extend(words.map(|(_, words)| words));
    told.join("\n")
}

fn wait_for(done: impl Fn() -> bool) {
    for _ in 0..3000 {
        if done() {
            return;
        }
        sleep(Duration::from_millis(20));
    }
    panic!("waited for a minute");
}

/// A folder with this program under the names of the game. macOS checks each new program before it
/// runs, and that service crashes on many at once, so a Mac gets links. Windows cannot delete the
/// links of a program that runs, so it gets copies.
fn game() -> (TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("Skyrim Spécial Édition");
    fs::create_dir(&folder).unwrap();
    let program = env::current_exe().unwrap();
    for name in [LOADER, GAME].map(|name| folder.join(name)) {
        // There are no links to another drive.
        if cfg!(windows) || fs::hard_link(&program, &name).is_err() {
            fs::copy(&program, name).unwrap();
        }
    }
    (temp, folder)
}

/// A copy that waits does so until `stop` exists in the folder.
fn plan(folder: &Path, name: &str, role: &str) -> Start {
    // A copy that lost its arguments runs all tests. They must not start copies in turn, for ever.
    assert!(env::var_os(ROLE).is_none(), "this is a copy");
    let stop = folder.join("stop").to_str().unwrap().into();
    Start {
        program: folder.join(name),
        arguments: CHILD.join(" "),
        folder: folder.into(),
        environment: vec![(ROLE.into(), role.into()), (FILE.into(), stop)],
        ..Default::default()
    }
}

/// Follows a run, but not for ever if there is a mistake in it.
fn follow(run: Run, report: impl FnMut(Event)) -> Outcome {
    let release = Arc::new(AtomicBool::new(false));
    let late = release.clone();
    thread::spawn(move || {
        sleep(Duration::from_secs(60));
        late.store(true, Ordering::Relaxed);
    });
    run.follow(&release, report)
}

/// The process whose end counted.
fn last(outcome: &Outcome) -> &Process {
    match &outcome.end {
        End::Ended(process) => process,
        other => panic!("{other:?} with {:?}", outcome.processes),
    }
}

/// Only Windows tells the code of a program that something else started.
fn code_of_the_game() -> Option<u32> {
    cfg!(windows).then_some(7)
}

#[test]
fn a_program_reports_its_start_its_end_and_its_code() {
    let (_temp, folder) = game();
    let before = SystemTime::now() - Duration::from_secs(1);
    let run = start(&plan(&folder, GAME, "exit 3")).unwrap();
    let mut events = Vec::new();
    let outcome = follow(run, |event| events.push(event));
    let process = last(&outcome);
    assert_eq!((process.code, process.real), (Some(3), true));
    assert_eq!(process.path, folder.join(GAME));
    assert_eq!(process.source, Source::Run);
    assert!(before < process.started && process.started <= process.ended.unwrap());
    let running = Process {
        ended: None,
        code: None,
        ..process.clone()
    };
    assert_eq!(events[0], Event::Started(running));
    assert!(events.contains(&Event::Ended(process.clone())));
    assert_eq!(&outcome.processes[0], process);
    assert!(outcome.at >= process.ended.unwrap());
}

/// Follows a loader. The game ends as soon as Atrium knows it and has seen the loader end.
fn follow_loader(folder: &Path, real: Option<PathBuf>) -> Outcome {
    let mut plan = plan(folder, LOADER, "load 0");
    plan.real = real;
    let mut left = 2;
    follow(start(&plan).unwrap(), |event| {
        left -= match event {
            Event::Ended(process) if process.path.ends_with(LOADER) => 1,
            Event::Started(process) if process.path.ends_with(GAME) => 1,
            _ => return,
        };
        if left == 0 {
            fs::write(folder.join("stop"), "").unwrap();
        }
    })
}

#[test]
fn the_real_program_counts_and_not_its_loader() {
    let (_temp, folder) = game();
    let real = folder.join(GAME);
    let outcome = follow_loader(&folder, Some(real.clone()));
    let process = last(&outcome);
    assert!(process.real && same(&process.path, &real));
    assert_eq!(process.code, code_of_the_game());
    assert_eq!(outcome.at, process.ended.unwrap());
    let loader = &outcome.processes[0];
    assert_eq!((loader.code, loader.real), (Some(0), false));
    // Only Windows tells what a program starts in turn.
    assert_eq!(outcome.complete, cfg!(windows));
}

#[test]
fn a_second_start_by_steam_belongs_to_the_run() {
    let (_temp, folder) = game();
    let (real, stop) = (folder.join(GAME), folder.join("stop"));
    let mut plan = plan(&folder, GAME, "exit 0");
    plan.real = Some(real.clone());
    let mut steam = None;
    let outcome = follow(start(&plan).unwrap(), |event| match event {
        Event::Ended(_) if steam.is_none() => steam = Some(copy(&real, "wait 7", &stop)),
        Event::Started(process) if process.source == Source::Found => {
            fs::write(&stop, "").unwrap();
        }
        _ => {}
    });
    let mut steam = steam.unwrap();
    assert_eq!(last(&outcome).pid, steam.id());
    assert_eq!(last(&outcome).code, code_of_the_game());
    assert_eq!(steam.wait().unwrap().code(), Some(7));
    assert!(!outcome.complete);
}

#[test]
fn a_loader_that_fails_ends_the_run() {
    let (_temp, folder) = game();
    let mut plan = plan(&folder, LOADER, "exit 1");
    plan.real = Some(folder.join(GAME));
    let outcome = follow(start(&plan).unwrap(), |_| {});
    assert_eq!(outcome.end, End::NeverSeen);
    assert_eq!(outcome.processes[0].code, Some(1));
}

#[test]
fn a_release_ends_the_waiting_and_not_the_program() {
    let (_temp, folder) = game();
    let run = start(&plan(&folder, GAME, "wait 0")).unwrap();
    let release = AtomicBool::new(false);
    let outcome = run.follow(&release, |_| release.store(true, Ordering::Relaxed));
    assert_eq!((outcome.end, outcome.complete), (End::Released, false));
    assert_eq!(outcome.processes[0].ended, None);
    assert!(running(&folder.join(GAME)));
    fs::write(folder.join("stop"), "").unwrap();
    wait_for(|| !running(&folder.join(GAME)));
}

#[test]
fn a_restarted_atrium_learns_how_the_game_ends() {
    let (_temp, folder) = game();
    let run = start(&plan(&folder, GAME, "wait 7")).unwrap();
    let Process { pid, started, .. } = run.seen[0].0;
    drop(run);
    // The records of Atrium keep milliseconds.
    let since = started.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let started = UNIX_EPOCH + Duration::from_millis(since);
    let game = folder.join(GAME);
    assert!(rejoin(&folder.join(LOADER), pid, started).is_none());
    if cfg!(windows) {
        let earlier = started - Duration::from_secs(1);
        assert!(rejoin(&game, pid, earlier).is_none());
    }
    let run = rejoin(&game, pid, started).unwrap();
    let outcome = follow(run, |event| {
        if let Event::Started(process) = event {
            assert_eq!(process.pid, pid);
            fs::write(folder.join("stop"), "").unwrap();
        }
    });
    assert_eq!(last(&outcome).code, code_of_the_game());
    assert!(last(&outcome).ended.is_some() && !outcome.complete);
    wait_for(|| rejoin(&game, pid, started).is_none());
}

#[test]
fn two_runs_do_not_mix() {
    let ((_here, one), (_there, other)) = (game(), game());
    let runs = [(&one, 3), (&other, 4)].map(|(folder, code)| {
        let run = start(&plan(folder, GAME, &format!("wait {code}"))).unwrap();
        (folder, run, code)
    });
    thread::scope(|scope| {
        for (folder, run, code) in runs {
            scope.spawn(move || {
                fs::write(folder.join("stop"), "").unwrap();
                let outcome = follow(run, |_| {});
                assert_eq!(last(&outcome).code, Some(code));
                let games = outcome
                    .processes
                    .iter()
                    .filter(|process| process.path.ends_with(GAME));
                assert_eq!(games.collect::<Vec<_>>(), [last(&outcome)]);
            });
        }
    });
}

#[test]
fn running_is_about_this_very_file() {
    let ((_here, folder), (_there, other)) = (game(), game());
    // No other test has a program with this name.
    let [program, twin] = [folder.join("Alone.exe"), other.join("Alone.exe")];
    fs::rename(folder.join(GAME), &program).unwrap();
    fs::rename(other.join(GAME), &twin).unwrap();
    assert!(!running(&program));
    let run = start(&plan(&folder, "Alone.exe", "wait 0")).unwrap();
    assert!(running(&program) && running(&folder.join(".").join("Alone.exe")));
    let started = since(&program).unwrap();
    let age = SystemTime::now().duration_since(started).unwrap();
    assert!(age < Duration::from_secs(30));
    assert!(!running(&twin));
    fs::write(folder.join("stop"), "").unwrap();
    // The run still has a handle to the program. One that has ended does not count all the same.
    wait_for(|| !running(&program));
    follow(run, |_| {});
    // Where the system cannot resolve a path, its text decides.
    let lost = |path: &str| same(Path::new("/lost/Alone.exe"), Path::new(path));
    assert!(lost("/Lost/alone.EXE") && !lost("/other/Alone.exe"));
}

#[test]
fn folder_arguments_and_environment_arrive_as_they_are() {
    let (_temp, folder) = game();
    let mut plan = plan(&folder, GAME, "tell 0");
    plan.folder = folder.join("Données du jeu");
    fs::create_dir(&plan.folder).unwrap();
    // DynDOLOD wants a backslash before the quotation mark, which others read as part of the text.
    plan.arguments += r#" -- -SSE -D:"C:\Jeux vidéo\Data\" "two words""#;
    if cfg!(windows) {
        plan.environment
            .push((WORDS.to_lowercase(), "replaced".into()));
    }
    let words = r#"é = "%PATH%" "#;
    plan.environment.push((WORDS.into(), words.into()));
    assert_eq!(last(&follow(start(&plan).unwrap(), |_| {})).code, Some(0));
    let told = fs::read_to_string(folder.join("stop")).unwrap();
    let told: Vec<_> = told.split('\n').collect();
    assert!(Path::new(told[0]).ends_with("Données du jeu"), "{told:?}");
    let line = if cfg!(windows) {
        format!("\"{}\" {}", plan.program.display(), plan.arguments)
    } else {
        CHILD.join("|") + r"|--|-SSE|-D:C:\Jeux vidéo\Data\|two words"
    };
    assert_eq!(told[1..], [&*line, words]);
}

#[test]
fn a_program_that_cannot_start_says_why() {
    let (_temp, folder) = game();
    let why = |plan: &Start| start(plan).err().unwrap();
    assert_eq!(why(&plan(&folder, "missing.exe", "exit 0")), GONE);
    let mut lost = plan(&folder, GAME, "exit 0");
    lost.folder = folder.join("missing");
    assert_eq!(why(&lost), NO_FOLDER);
    let mut cut = plan(&folder, GAME, "exit 0");
    cut.arguments.push('\0');
    assert_eq!(why(&cut), BAD_TEXT);
    // For a broken file, Windows may show a message and wait for a click. For a folder it does not.
    fs::create_dir(folder.join("folder.exe")).unwrap();
    let refused = why(&plan(&folder, "folder.exe", "exit 0"));
    assert_eq!(refused.code, "START");
    assert!(refused.os.is_some(), "{refused:?}");
}

#[test]
fn the_verdict_waits_for_the_right_process() {
    let at = |seconds| UNIX_EPOCH + Duration::from_secs(seconds);
    let process = |name: &str, started, end: Option<(u64, u32)>| Process {
        pid: started as u32,
        path: name.into(),
        started: at(started),
        ended: end.map(|(ended, _)| at(ended)),
        code: end.map(|(_, code)| code),
        real: name == GAME,
        source: Source::Run,
    };
    let (short, patience) = (SHORT.as_secs(), PATIENCE.as_secs());
    let loader = process(LOADER, 100, Some((101, 0)));
    let game = process(GAME, 101, None);
    let over = |process: &Process, ended| Some((End::Ended(process.clone()), at(ended)));

    // The game counts for as long as it runs, and then at once.
    assert_eq!(verdict(&[&loader, &game], true, at(9999)), None);
    let played = process(GAME, 101, Some((101 + short, 0)));
    assert_eq!(
        verdict(&[&loader, &played], true, at(101 + short)),
        over(&played, 101 + short)
    );
    // After a short life, Steam gets time to start it again.
    let first = process(GAME, 101, Some((103, 0xC000_0005)));
    assert_eq!(verdict(&[&first], true, at(102 + patience)), None);
    assert_eq!(
        verdict(&[&first], true, at(103 + patience)),
        over(&first, 103)
    );
    let second = process(GAME, 110, None);
    assert_eq!(verdict(&[&first, &second], true, at(9999)), None);
    let second = process(GAME, 110, Some((9000, 1)));
    assert_eq!(
        verdict(&[&first, &second], true, at(9000)),
        over(&second, 9000)
    );
    // The game never came.
    let never = |ended| Some((End::NeverSeen, at(ended)));
    assert_eq!(
        verdict(&[&process(LOADER, 100, None)], true, at(9999)),
        None
    );
    assert_eq!(verdict(&[&loader], true, at(100 + patience)), None);
    assert_eq!(verdict(&[&loader], true, at(101 + patience)), never(101));
    let failed = process(LOADER, 100, Some((102, 1)));
    assert_eq!(verdict(&[&failed], true, at(102)), never(102));
    // Without a real program, all of them count.
    let helper = process("helper.exe", 101, None);
    assert_eq!(verdict(&[&loader, &helper], false, at(9999)), None);
    let helper = process("helper.exe", 101, Some((120, 5)));
    assert_eq!(
        verdict(&[&loader, &helper], false, at(120)),
        over(&loader, 120)
    );
}

#[test]
fn well_known_codes_have_an_explanation() {
    assert_eq!(explain(0), Some("It ended normally."));
    assert!(explain(-1_073_741_819_i32 as u32)
        .unwrap()
        .starts_with("It crashed"));
    assert_eq!(explain(259), None);
}

#[cfg(windows)]
mod windows {
    use super::*;
    use std::{
        ptr::{null, null_mut},
        time::Instant,
    };
    use windows_sys::{
        w,
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, PeekMessageW, MSG, PM_REMOVE, WS_OVERLAPPEDWINDOW,
            WS_VISIBLE,
        },
    };

    /// The arguments of this process as one text.
    pub fn line() -> String {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCommandLineW() -> *const u16;
        }
        // SAFETY: Windows keeps this text for as long as the process runs, and it ends in NUL.
        unsafe {
            let line = GetCommandLineW();
            let length = (0..).take_while(|place| *line.add(*place) != 0).count();
            String::from_utf16(std::slice::from_raw_parts(line, length)).unwrap()
        }
    }

    /// Shows a window that does not respond until the file exists.
    pub fn hang(file: &Path) {
        let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        // SAFETY: both texts end in NUL, and STATIC is a class that Windows has itself.
        let window = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                w!("Skyrim Special Edition"),
                style,
                0,
                0,
                300,
                200,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!window.is_null());
        let respond = || {
            let end = Instant::now() + Duration::from_secs(3);
            let mut message = MSG::default();
            while Instant::now() < end {
                // SAFETY: `message` outlives both calls.
                unsafe {
                    while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&message);
                    }
                }
                sleep(Duration::from_millis(10));
            }
        };
        respond();
        wait_for(|| file.exists());
        respond();
    }

    #[test]
    fn a_window_that_hangs_is_reported_until_it_responds() {
        let (_temp, folder) = game();
        let mut hung = Vec::new();
        let outcome = follow(start(&plan(&folder, GAME, "hang 7")).unwrap(), |event| {
            if let Event::Hung(now) = event {
                hung.push(now);
                fs::write(folder.join("stop"), "").unwrap();
            }
        });
        assert_eq!((last(&outcome).code, &*hung), (Some(7), &[true, false][..]));
    }

    #[test]
    fn a_tool_that_hands_over_lasts_until_everything_has_ended() {
        let (_temp, folder) = game();
        let outcome = follow_loader(&folder, None);
        assert_eq!(last(&outcome).code, Some(0));
        let mut all = outcome.processes.iter();
        let game = all.find(|process| process.path.ends_with(GAME)).unwrap();
        assert_eq!(
            (game.code, game.real, game.source),
            (Some(7), false, Source::Run)
        );
        assert!(outcome.at >= game.ended.unwrap() && outcome.complete);
    }

    #[test]
    fn many_helpers_leave_the_list() {
        let (_temp, folder) = game();
        let (mut started, mut ended) = (0, 0);
        let run = start(&plan(&folder, GAME, "many 3")).unwrap();
        let outcome = follow(run, |event| match event {
            Event::Started(process) if !process.real && process.path.ends_with(GAME) => {
                fs::write(folder.join(format!("stop.{started}")), "").unwrap();
                started += 1;
            }
            Event::Ended(process) if process.path.ends_with(GAME) => ended += 1,
            _ => {}
        });
        assert_eq!((started, ended), (2 * LISTED, 2 * LISTED + 1));
        assert_eq!((last(&outcome).code, outcome.complete), (Some(3), false));
        assert_eq!(&outcome.processes[0], last(&outcome));
        assert!(outcome.processes.len() <= LISTED);
    }

    #[test]
    fn long_paths_work() {
        let temp = tempfile::tempdir().unwrap();
        // Windows spells a path that it resolved with `\\?\`, and Atrium takes that away.
        let top = temp.path().canonicalize().unwrap();
        let top = PathBuf::from(top.to_str().unwrap().trim_start_matches(r"\\?\"));
        let deep = (0..5).fold(top.clone(), |path, _| path.join("é".repeat(60)));
        fs::create_dir_all(&deep).unwrap();
        fs::copy(env::current_exe().unwrap(), deep.join(GAME)).unwrap();
        let mut plan = plan(&deep, GAME, "exit 3");
        plan.folder = top;
        assert_eq!(last(&follow(start(&plan).unwrap(), |_| {})).code, Some(3));
        // A long folder only works on a drive that has 8.3 names.
        plan.folder = deep;
        match start(&plan) {
            Ok(run) => assert_eq!(last(&follow(run, |_| {})).code, Some(3)),
            Err(failure) => assert_eq!(failure.message, NO_FOLDER.message),
        }
    }
}
