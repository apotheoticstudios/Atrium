//! Steam, its folders and Skyrim are all made up and live in temporary folders.
use super::*;
use crate::{
    journal::probe::{PROBE, SKIP_FLUSH},
    launcher::{version::fixture_of, LaunchAction},
    plugins::tests::World,
};
use std::{
    cell::Cell,
    io,
    process::Command,
    rc::Rc,
    sync::{PoisonError, RwLock, RwLockReadGuard},
    time::{Duration, SystemTime},
};

type Tree = BTreeMap<String, Vec<u8>>;

const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"489830\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"installdir\"\t\t\"Skyrim Special Edition\"\n\t\"buildid\"\t\t\"13189953\"\n\t\"AutoUpdateBehavior\"\t\t\"0\"\n}\n";
const LIST: &str = "AppData/Skyrim Special Edition/ContentCatalog.txt";

fn program(version: &str) -> Vec<u8> {
    fixture_of(number(version)[..3].try_into().unwrap())
}

/// While a program ends, Windows does not say which one it is, so any test could take it for its
/// own. The test that starts Steam and SKSE waits until it is alone.
static STEAM: RwLock<()> = RwLock::new(());

struct Lab {
    world: World,
    places: Places,
    no_steam: Option<RwLockReadGuard<'static, ()>>,
}
impl Lab {
    /// Skyrim 1.6.1170, and the complete download of 1.5.97.
    fn new() -> Self {
        SKIP_FLUSH.set(true);
        let world = World::new();
        let root = world.dir.path();
        let places = Places {
            documents: None,
            local: Some(root.join("AppData")),
            steam: vec![root.join("missing"), root.join("Steam")],
            ..Places::default()
        };
        let no_steam = STEAM.read().unwrap_or_else(PoisonError::into_inner);
        let mut lab = Self {
            world,
            places,
            no_steam: Some(no_steam),
        };
        lab.fill();
        let game = lab.game();
        let action = LaunchAction::Choose {};
        let store = &mut lab.world.store;
        store.launcher(None, action, Some(&game)).unwrap();
        lab
    }
    fn fill(&self) {
        let _ = steam::manifest(&self.game()).map(|path| self.lock(&path, false));
        for folder in ["Games", "Steam", "AppData"] {
            let _ = fs::remove_dir_all(self.path(folder));
        }
        self.put("Games/steamapps/appmanifest_489830.acf", MANIFEST);
        self.put(LIST, "Creations");
        for (path, content) in [
            ("SkyrimSE.exe", program("1.6.1170")),
            ("steam_api64.dll", b"the same".to_vec()),
            ("Data/Skyrim.esm", b"new".to_vec()),
            ("Data/Textures.bsa", b"the same".to_vec()),
            ("Data/Creation.esl", b"only in the new one".to_vec()),
        ] {
            self.put(&format!("{GAME}/{path}"), content);
        }
        self.fetch("1.5.97");
        self.say("Logged in as somebody");
    }
    fn fetch(&self, version: &str) {
        for (depot, path, content) in [
            (489831, "Data/Skyrim.esm", version.into()),
            (489831, "Data/Textures.bsa", b"the same".to_vec()),
            (489832, "Data/Video/Old/Intro.bik", version.into()),
            (489833, "SkyrimSE.exe", program(version)),
            (489833, "steam_api64.dll", b"the same".to_vec()),
        ] {
            self.put(&format!("{CONTENT}/depot_{depot}/{path}"), content);
        }
        for part in 0..3 {
            self.finished(version, part, 0);
        }
    }
    /// The local time, this many seconds ago.
    fn time(&self, ago: u32) -> String {
        let sql = "SELECT datetime('now','localtime',?1)";
        let ago = [format!("-{ago} seconds")];
        let time = self.world.store.0.query_row(sql, ago, |r| r.get(0));
        time.unwrap()
    }
    /// Writes the line of Steam for a part, which ended this many seconds ago.
    fn finished(&self, version: &str, part: usize, ago: u32) {
        let time = self.time(ago);
        let command =
            &steam::parts(&self.world.store.0, &[], None, release(version).unwrap())[part];
        let words: Vec<_> = command.command.split(' ').collect();
        let (depot, manifest) = (words[2], words[3]);
        self.line(&format!("[{time}] Depot download complete : \"C:\\Steam\\steamapps\\content\\app_489830\\depot_{depot}\" (manifest {manifest})"));
    }
    fn say(&self, text: &str) {
        self.line(&format!("[{}] {text}", self.time(0)));
    }
    fn line(&self, line: &str) {
        let path = self.path("Steam/logs/console_log.txt");
        let log = fs::read_to_string(&path).unwrap_or_default();
        self.put("Steam/logs/console_log.txt", format!("{log}{line}\r\n"));
    }

    fn path(&self, path: &str) -> PathBuf {
        below(self.world.dir.path(), path)
    }
    fn game(&self) -> PathBuf {
        self.path(GAME)
    }
    fn put(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fn lock(&self, path: &Path, on: bool) {
        let mut permissions = path.metadata().unwrap().permissions();
        permissions.set_readonly(on);
        fs::set_permissions(path, permissions).unwrap();
    }
    fn is_locked(&self) -> bool {
        let path = self.path("Games/steamapps/appmanifest_489830.acf");
        path.metadata().unwrap().permissions().readonly()
    }
    /// Every file of the game, of Steam's library next to it and of the settings.
    fn tree(&self) -> Tree {
        let mut tree = Tree::new();
        for folder in ["Games", "AppData"] {
            for (path, _) in walk(&self.path(folder)).unwrap().1 {
                let name = path.to_str().unwrap().replace('\\', "/");
                let content = fs::read(self.path(folder).join(path)).unwrap();
                tree.insert(format!("{folder}/{name}"), content);
            }
        }
        tree
    }

    fn change(&mut self, version: &str) -> Result<()> {
        let places = self.places.clone();
        self.world.store.change_version(version, &places, |_| true)
    }
    fn back(&mut self) -> Result<()> {
        let places = self.places.clone();
        self.world.store.change_back(false, &places, |_| true)
    }
    fn state(&mut self) -> VersionState {
        self.world.store.version_state(&self.places).unwrap()
    }
    /// While a Steam runs that started an hour ago.
    fn arrivals(&self, version: &str) -> [Arrival; 3] {
        self.arrivals_since(version, Some(3600))
    }
    fn arrivals_since(&self, version: &str, ago: Option<u64>) -> [Arrival; 3] {
        let since = ago.map(|ago| SystemTime::now() - Duration::from_secs(ago));
        let release = release(version).unwrap();
        let parts = steam::parts(&self.world.store.0, &self.places.steam, since, release);
        let states: Vec<_> = parts.into_iter().map(|part| part.state).collect();
        states.try_into().unwrap()
    }
    /// What the launch check says about a change that stopped.
    fn blocked(&mut self) -> bool {
        let target = Some(self.world.target());
        let state = self
            .world
            .store
            .launcher(target, LaunchAction::Status {}, None);
        let mut checks = state.unwrap().checks.into_iter();
        checks.any(|check| check.label == "Skyrim version" && check.level == "blocked")
    }
}
const GAME: &str = "Games/steamapps/common/Skyrim Special Edition";
const SHELF: &str = "Games/steamapps/common/Skyrim Special Edition (kept by Atrium)";
const CONTENT: &str = "Steam/steamapps/content/app_489830";

fn code<T: std::fmt::Debug>(result: Result<T>) -> &'static str {
    result.unwrap_err().code
}

#[test]
fn another_version_and_back() {
    let mut lab = Lab::new();
    let before = lab.tree();
    let state = lab.state();
    assert_eq!(state.version.as_deref(), Some("1.6.1170"));
    assert_eq!((state.refusal, state.steam), (None, false));
    assert_eq!(lab.arrivals("1.5.97"), [Arrival::Done; 3]);
    let download = lab.world.store.version_download("1.5.97", &lab.places);
    let download = download.unwrap();
    // The two files that differ, and the two that are the same.
    assert_eq!((download.keeps, download.needs), (1024 + 3 + 8 + 8, 0));

    lab.change("1.5.97").unwrap();
    let mut now = lab.tree();
    let kept: Vec<_> = now
        .keys()
        .filter(|path| path.starts_with(SHELF))
        .cloned()
        .collect();
    let names: Vec<_> = kept.iter().map(|path| &path[SHELF.len() + 1..]).collect();
    let expected = [
        "ContentCatalog.txt",
        "change.json",
        "old/Data/Skyrim.esm",
        "old/SkyrimSE.exe",
    ];
    assert_eq!(names, expected);
    now.retain(|path, _| !path.starts_with(SHELF));
    let mut expected = before.clone();
    expected.remove(LIST);
    let game = |path: &str| format!("{GAME}/{path}");
    expected.insert(game("SkyrimSE.exe"), program("1.5.97"));
    expected.insert(game("Data/Skyrim.esm"), b"1.5.97".into());
    expected.insert(game("Data/Video/Old/Intro.bik"), b"1.5.97".into());
    let updates = MANIFEST.replace(
        "\"AutoUpdateBehavior\"\t\t\"0\"",
        "\"AutoUpdateBehavior\"\t\t\"1\"",
    );
    expected.insert(
        "Games/steamapps/appmanifest_489830.acf".into(),
        updates.into(),
    );
    assert_eq!(now, expected);
    assert!(lab.is_locked());
    assert!(!lab.path(CONTENT).join("depot_489831").exists());

    let state = lab.state();
    assert_eq!(state.version.as_deref(), Some("1.5.97"));
    let old = state.kept.unwrap();
    assert_eq!(
        (old.from.as_str(), old.bytes, old.fits),
        ("1.6.1170", 1027, true)
    );
    assert_eq!(old.changed, [""; 0]);

    lab.back().unwrap();
    assert_eq!(lab.tree(), before);
    assert!(!lab.is_locked());
    assert!(!lab.game().join("Data/Video").exists());
    assert!(lab.state().kept.is_none());
    assert_eq!(code(lab.back()), "NO_OLD_FILES");
}

/// Fails at this step and at every later one, as if Atrium was killed there, or only at this one.
/// Answers whether it got that far.
fn stop_at(step: usize, dead: bool, run: impl FnOnce()) -> bool {
    let count = Rc::new(Cell::new(0));
    let steps = count.clone();
    PROBE.set(Some(Box::new(move |_| {
        let now = steps.replace(steps.get() + 1);
        match now == step || dead && now > step {
            true => Err(io::Error::other("stopped")),
            false => Ok(()),
        }
    })));
    run();
    PROBE.set(None);
    count.get() > step
}

#[test]
fn a_stop_at_any_step_ends_in_one_of_the_two_versions() {
    let mut lab = Lab::new();
    let old = lab.tree();
    lab.change("1.5.97").unwrap();
    let new = lab.tree();
    // The record has times in it, and the folder for what was replaced only matters as a whole.
    let only_game = |tree: &Tree| {
        let mut tree = tree.clone();
        tree.retain(|path, _| !path.contains("(kept by Atrium)"));
        tree
    };
    let mut stops = 0;
    // The next change has to cope with what is left too, so only one of these starts Atrium again.
    for (dead, restart) in [(true, true), (true, false), (false, false)] {
        for back in [false, true] {
            for step in 0.. {
                lab.fill();
                if back {
                    lab.change("1.5.97").unwrap();
                }
                let mut result = Ok(());
                let reached = stop_at(step, dead, || {
                    result = if back {
                        lab.back()
                    } else {
                        lab.change("1.5.97")
                    };
                });
                let what = format!("step {step}, dead {dead}, back {back}: {result:?}");
                let stopped = lab.state().stopped.is_some();
                assert_eq!(lab.blocked(), stopped, "{what}");
                if stopped {
                    stops += 1;
                    assert_eq!(code(lab.change("1.5.97")), "VERSION_STOPPED", "{what}");
                    let deleted = lab.world.store.delete_old_version();
                    assert_eq!(code(deleted), "VERSION_STOPPED", "{what}");
                    lab.back()
                        .unwrap_or_else(|error| panic!("{what}: {error:?}"));
                    assert_eq!(lab.tree(), old, "{what}");
                } else {
                    let now = only_game(&lab.tree());
                    let is_old = now == old;
                    assert!(is_old || now == only_game(&new), "{what}");
                    // The old files are there for as long as the new version is.
                    let kept = lab.state().kept;
                    assert_eq!(is_old, kept.is_none(), "{what}");
                    assert!(is_old || kept.unwrap().fits, "{what}");
                    assert_eq!(lab.is_locked(), !is_old, "{what}");
                }
                if restart {
                    let kept = lab.state().kept.is_some();
                    let files = lab.tree();
                    lab.world.store.finish_change().unwrap();
                    assert_eq!(lab.path(SHELF).exists(), kept, "{what}");
                    let old = |tree: &Tree| {
                        let mut tree = tree.clone();
                        tree.retain(|path, _| path.contains("/old/"));
                        tree
                    };
                    assert_eq!(old(&lab.tree()), old(&files), "{what}");
                    assert!(!kept || is_empty(&lab.path(CONTENT)), "{what}");
                    assert_eq!(only_game(&lab.tree()), only_game(&files), "{what}");
                }
                // The next change does not mind what a stop left.
                if lab.state().kept.is_none() {
                    let shelf = lab.path(SHELF);
                    if shelf.exists() {
                        // Only Windows needs this file.
                        fs::write(shelf.join(journal::MARKER), "").unwrap();
                    }
                    lab.fetch("1.5.97");
                    lab.change("1.5.97")
                        .unwrap_or_else(|error| panic!("{what}: {error:?}"));
                }
                if !reached {
                    assert!(result.is_ok(), "{what}");
                    assert!(step > 15, "{what}");
                    break;
                }
            }
        }
    }
    assert!(stops > 20, "{stops}");
}

#[test]
fn a_cancelled_change_leaves_nothing_behind() {
    let mut lab = Lab::new();
    let before = lab.tree();
    let places = lab.places.clone();
    for stage in ["Comparing files", "Copying files", MOVING] {
        let result = lab
            .world
            .store
            .change_version("1.5.97", &places, |p| p.stage != stage || !p.cancellable);
        assert_eq!(code(result), "CANCELLED", "{stage}");
        assert_eq!(lab.tree(), before, "{stage}");
        assert_eq!(lab.arrivals("1.5.97"), [Arrival::Done; 3]);
    }
}

#[test]
fn from_another_drive_the_files_are_copied() {
    let mut lab = Lab::new();
    // Another drive refuses links.
    PROBE.set(Some(Box::new(|name| match name {
        "link" => Err(io::ErrorKind::CrossesDevices.into()),
        _ => Ok(()),
    })));
    let result = lab.change("1.5.97");
    PROBE.set(None);
    result.unwrap();
    assert_eq!(
        fs::read(lab.game().join("Data/Skyrim.esm")).unwrap(),
        b"1.5.97"
    );
    lab.back().unwrap();

    check_space(None, u64::MAX).unwrap();
    check_space(Some(5), 5).unwrap();
    let failure = check_space(Some(1 << 30), 17 << 30).unwrap_err();
    assert_eq!(failure.code, "NO_SPACE");
    assert!(failure.message.contains("16 GB more"));
}

#[test]
fn the_log_tells_which_parts_are_there() {
    let mut lab = Lab::new();
    use Arrival::*;
    // The files are those of another version.
    assert_eq!(lab.arrivals("1.6.640"), [Waiting; 3]);
    assert_eq!(code(lab.change("1.6.640")), "NOT_DOWNLOADED");
    // It began once more, and failed.
    lab.say("Downloading depot 489831 (12 files, 7500 MB) ... ");
    assert_eq!(lab.arrivals("1.5.97"), [Downloading, Done, Done]);
    assert_eq!(code(lab.change("1.5.97")), "NOT_DOWNLOADED");
    // A download ends together with Steam.
    assert_eq!(lab.arrivals_since("1.5.97", None), [Waiting, Done, Done]);
    lab.line(&format!(
        "[{}] Downloading depot 489831 (12 files, 7500 MB) ... ",
        lab.time(60)
    ));
    assert_eq!(
        lab.arrivals_since("1.5.97", Some(30)),
        [Waiting, Done, Done]
    );
    assert_eq!(
        lab.arrivals_since("1.5.97", Some(90)),
        [Downloading, Done, Done]
    );
    lab.say("Depot download failed : error downloading manifest (Access Denied)");
    assert_eq!(lab.arrivals("1.5.97"), [Waiting, Done, Done]);
    lab.finished("1.5.97", 0, 0);
    assert_eq!(lab.arrivals("1.5.97"), [Done; 3]);

    // An old line does not count for files that came later, and not without any.
    fs::remove_file(lab.path("Steam/logs/console_log.txt")).unwrap();
    for part in 0..3 {
        lab.finished("1.5.97", part, 3600);
    }
    fs::remove_dir_all(lab.path(CONTENT).join("depot_489832")).unwrap();
    assert_eq!(lab.arrivals("1.5.97"), [Waiting; 3]);
    // A new start of Steam moved the lines to another file.
    fs::remove_file(lab.path("Steam/logs/console_log.txt")).unwrap();
    lab.fetch("1.5.97");
    let [log, previous] =
        ["", ".previous"].map(|n| lab.path(&format!("Steam/logs/console_log{n}.txt")));
    fs::rename(log, previous).unwrap();
    assert_eq!(lab.arrivals("1.5.97"), [Done; 3]);
    // Without Steam, nothing is there.
    lab.places.steam.clear();
    assert_eq!(lab.arrivals("1.5.97"), [Waiting; 3]);
}

#[test]
fn a_wrong_or_incomplete_download_changes_nothing() {
    let mut lab = Lab::new();
    let before = lab.tree();
    let program_of = format!("{CONTENT}/depot_489833/SkyrimSE.exe");
    lab.put(&program_of, program("1.6.640"));
    assert_eq!(code(lab.change("1.5.97")), "WRONG_DOWNLOAD");
    fs::remove_file(lab.path(&program_of)).unwrap();
    assert_eq!(code(lab.change("1.5.97")), "WRONG_DOWNLOAD");
    lab.put(&program_of, program("1.5.97"));
    fs::remove_dir_all(lab.path(CONTENT).join("depot_489832/Data")).unwrap();
    assert_eq!(code(lab.change("1.5.97")), "DOWNLOAD_INCOMPLETE");
    lab.fetch("1.5.97");
    #[cfg(unix)]
    {
        let link = lab.path(CONTENT).join("depot_489832/link");
        std::os::unix::fs::symlink(lab.game(), &link).unwrap();
        let result = lab.change("1.5.97");
        assert!(result.is_err(), "{result:?}");
        fs::remove_file(link).unwrap();
        let data = lab.game().join("Data/Video");
        std::os::unix::fs::symlink(lab.world.dir.path(), &data).unwrap();
        assert_eq!(code(lab.change("1.5.97")), "TARGET_LINK");
        fs::remove_file(data).unwrap();
    }
    assert_eq!(code(lab.change("1.4.2")), "INVALID_VERSION");
    assert_eq!(lab.tree(), before);
    // Something else has the name of the folder for the old files.
    lab.put(&format!("{GAME} (kept by Atrium)/mine.txt"), "mine");
    assert_eq!(code(lab.change("1.5.97")), "FOLDER_TAKEN");
    assert!(lab
        .path(&format!("{GAME} (kept by Atrium)/mine.txt"))
        .exists());
}

/// Not a test, but what the next one starts as another program.
#[test]
#[ignore = "waits to be ended"]
fn waits() {
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
fn nothing_changes_while_something_is_in_the_way() {
    let mut lab = Lab::new();
    let start = |path: &Path| {
        fs::copy(std::env::current_exe().unwrap(), path).unwrap();
        let mut command = Command::new(path);
        command.args(["--exact", "launcher::change::tests::waits", "--ignored"]);
        command.stdout(std::process::Stdio::null()).spawn().unwrap()
    };
    lab.no_steam = None;
    let alone = STEAM.write().unwrap_or_else(PoisonError::into_inner);
    let mut steam = start(&lab.path("Steam/steam.exe"));
    let state = lab.state();
    // Steam only gets the parts that are not there and not on their way, one after the other.
    lab.fetch("1.6.640");
    lab.say("Downloading depot 489831 (16 files, 4271 MB) ... ");
    lab.finished("1.5.97", 1, 0);
    let mut orders = Vec::new();
    let mut order = |version: &str| {
        lab.world
            .store
            .download_version(version, &lab.places, |program, part| {
                assert_eq!(program, lab.world.dir.path().join("Steam/steam.exe"));
                orders.push(part.command.clone());
                Ok(())
            })
    };
    order("1.5.97").unwrap();
    assert_eq!(code(order("1.4.2")), "INVALID_VERSION");
    assert_eq!(orders, ["download_depot 489830 489833 2289561010626853674"]);
    let download = lab.world.store.version_download("1.5.97", &lab.places);
    let download = download.unwrap();
    assert!(download.steam && download.bytes.is_none());
    let known = lab.world.store.version_download("1.6.640", &lab.places);
    assert_eq!(known.unwrap().bytes, Some(15_345_519_558));
    lab.fetch("1.5.97");
    let results = [
        lab.change("1.5.97"),
        lab.back(),
        lab.world.store.update_version(&lab.places).map(drop),
    ];
    steam.kill().unwrap();
    steam.wait().unwrap();
    let result = lab
        .world
        .store
        .download_version("1.5.97", &lab.places, |_, _| unreachable!());
    assert_eq!(code(result), "STEAM_CLOSED");
    assert!(state.steam);
    assert_eq!(results.map(code), ["STEAM_RUNNING"; 3]);
    let mut loader = start(&lab.game().join("skse64_loader.exe"));
    let result = lab.change("1.5.97");
    loader.kill().unwrap();
    loader.wait().unwrap();
    drop((steam, loader, alone));
    assert_eq!(code(result), "PROGRAM_RUNNING");
    fs::remove_file(lab.game().join("skse64_loader.exe")).unwrap();

    // Mods of a deployment have the place of files of the game.
    lab.world.add("Oak", &[("Data/Skyrim.esm", b"cleaned")]);
    let target = lab.world.target();
    let store = &mut lab.world.store;
    store.choose_game().unwrap();
    let plan = store.preview_deployment(Some(target), |_| true).unwrap();
    store.apply_deployment(&plan.id, |_| true).unwrap();
    assert_eq!(code(lab.change("1.5.97")), "TARGET_IN_USE");
    let store = &mut lab.world.store;
    let plan = store.preview_deployment(None, |_| true).unwrap();
    store.apply_deployment(&plan.id, |_| true).unwrap();
    lab.change("1.5.97").unwrap();

    // And nothing deploys while the game is between two versions.
    let mut steps = 0..;
    while lab.state().stopped.is_none() {
        stop_at(steps.next().unwrap(), true, || drop(lab.back()));
    }
    // No file moved so far, so the folder still looks like Skyrim.
    assert!(crate::launcher::is_game(&lab.game()));
    let target = lab.world.target();
    let store = &mut lab.world.store;
    let result = store.preview_deployment(Some(target), |_| true);
    assert_eq!(code(result), "VERSION_STOPPED");
    assert_eq!(code(store.forget_target()), "VERSION_STOPPED");
}

#[test]
fn only_the_edition_of_steam_can_change() {
    let mut lab = Lab::new();
    let mut from = |remove: &str, add: &str| {
        fs::remove_file(lab.game().join(remove)).unwrap();
        lab.put(&format!("{GAME}/{add}"), "made up");
        assert_eq!(code(lab.change("1.5.97")), "VERSION_FIXED");
        lab.state().refusal.unwrap()
    };
    assert!(from("steam_api64.dll", "Galaxy64.dll").ends_with("is from GOG"));
    assert!(from("Galaxy64.dll", "EOSSDK-Win64-Shipping.dll").ends_with("is from Epic"));
    let other = from("EOSSDK-Win64-Shipping.dll", "nothing.txt");
    assert!(other.ends_with("is from somewhere else"));
}

#[test]
fn files_that_changed_since_are_not_replaced_unasked() {
    let mut lab = Lab::new();
    lab.change("1.5.97").unwrap();
    let after = lab.tree();
    lab.put(&format!("{GAME}/Data/Skyrim.esm"), "cleaned by somebody");
    let changed = lab.state().kept.unwrap();
    assert_eq!(
        (changed.fits, changed.changed),
        (true, vec!["Data/Skyrim.esm".into()])
    );
    assert_eq!(code(lab.back()), "GAME_CHANGED");
    lab.fetch("1.6.640");
    assert_eq!(code(lab.change("1.6.640")), "GAME_CHANGED");
    let places = lab.places.clone();
    lab.world
        .store
        .change_back(true, &places, |_| true)
        .unwrap();
    assert_eq!(lab.state().version.as_deref(), Some("1.6.1170"));

    // Steam updated the game, so the old files would only make a mix.
    lab.fill();
    lab.change("1.5.97").unwrap();
    lab.put(&format!("{GAME}/SkyrimSE.exe"), program("1.7.104"));
    assert!(!lab.state().kept.unwrap().fits);
    assert_eq!(
        code(lab.world.store.change_back(true, &places, |_| true)),
        "OLD_FILES"
    );
    lab.fetch("1.6.640");
    assert_eq!(code(lab.change("1.6.640")), "OLD_FILES");
    lab.world.store.delete_old_version().unwrap();
    assert!(lab.state().kept.is_none());
    lab.change("1.6.640").unwrap();

    // A kept file is gone.
    lab.fill();
    lab.world.store.delete_old_version().unwrap();
    lab.change("1.5.97").unwrap();
    fs::remove_file(lab.path(&format!("{GAME} (kept by Atrium)/old/Data/Skyrim.esm"))).unwrap();
    assert_eq!(code(lab.back()), "OLD_FILES_CHANGED");
    assert_eq!(
        lab.tree()[&format!("{GAME}/Data/Skyrim.esm")],
        after[&format!("{GAME}/Data/Skyrim.esm")]
    );
}

#[test]
fn a_new_start_keeps_the_old_files_whose_record_is_lost() {
    let mut lab = Lab::new();
    lab.change("1.5.97").unwrap();
    fs::remove_file(lab.path(SHELF).join(RECORD)).unwrap();
    let before = lab.tree();
    lab.world.store.finish_change().unwrap();
    assert_eq!(lab.tree(), before);
}

/// Another program can have a file of the download open. The game has the same files, so they have
/// to be gone before Steam writes into that folder again.
#[test]
fn a_download_that_stayed_goes_before_the_next_one() {
    let mut lab = Lab::new();
    let stay = |lab: &mut Lab| {
        PROBE.set(Some(Box::new(|name| match name {
            "clear" => Err(io::Error::other("open")),
            _ => Ok(()),
        })));
        let changed = lab.change("1.5.97");
        PROBE.set(None);
        changed.unwrap();
        assert!(!is_empty(&lab.path(CONTENT)));
        assert!(lab.state().kept.unwrap().fits);
    };
    // At the next start of Atrium.
    stay(&mut lab);
    lab.world.store.finish_change().unwrap();
    assert!(is_empty(&lab.path(CONTENT)));

    // Before Steam gets the next order.
    lab.fill();
    stay(&mut lab);
    let places = lab.places.clone();
    let order = |_: &Path, _: &Part| Ok(());
    let asked = lab.world.store.download_version("1.6.640", &places, order);
    assert_eq!(code(asked), "STEAM_CLOSED");
    assert!(is_empty(&lab.path(CONTENT)));

    // Somebody made room and downloaded another version without Atrium.
    lab.fill();
    stay(&mut lab);
    fs::remove_dir_all(lab.path(CONTENT)).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    lab.fetch("1.6.640");
    lab.world.store.finish_change().unwrap();
    assert!(!is_empty(&lab.path(CONTENT)));

    // Nobody can say how old it is while Steam moves files in there.
    #[cfg(unix)]
    {
        lab.fill();
        stay(&mut lab);
        let odd = lab.path(CONTENT).join("depot_489831/odd");
        std::os::unix::fs::symlink("nowhere", &odd).unwrap();
        assert_eq!(code(lab.world.store.finish_change()), "TARGET_IO");
        assert!(!is_empty(&lab.path(CONTENT).join("depot_489833")));
        fs::remove_file(odd).unwrap();
        lab.world.store.finish_change().unwrap();
        assert!(is_empty(&lab.path(CONTENT)));
    }
}
fn is_empty(folder: &Path) -> bool {
    walk(folder).map_or(true, |(_, files)| files.is_empty())
}

#[test]
fn a_second_change_still_goes_back_to_the_first_version() {
    let mut lab = Lab::new();
    let before = lab.tree();
    lab.change("1.5.97").unwrap();
    // A download that is not complete does not even begin.
    assert_eq!(code(lab.change("1.6.640")), "NOT_DOWNLOADED");
    assert_eq!(lab.state().version.as_deref(), Some("1.5.97"));
    lab.fetch("1.6.640");
    lab.change("1.6.640").unwrap();
    let state = lab.state();
    assert_eq!(state.version.as_deref(), Some("1.6.640"));
    assert_eq!(state.kept.unwrap().from, "1.6.1170");
    lab.back().unwrap();
    assert_eq!(lab.tree(), before);
}

#[test]
fn the_newest_version_comes_from_steam_itself() {
    let mut lab = Lab::new();
    let path = lab.path("Games/steamapps/appmanifest_489830.acf");
    let behavior = || steam::updates(&path).unwrap().behavior.unwrap();
    let write = |value: &str| {
        let line = format!("\"AutoUpdateBehavior\"\t\t\"{value}\"");
        fs::write(
            &path,
            MANIFEST.replace("\"AutoUpdateBehavior\"\t\t\"0\"", &line),
        )
        .unwrap();
    };
    // Another tool stopped the updates, so nobody knows what was there before.
    write("1");
    lab.lock(&path, true);
    let link = lab.world.store.update_version(&lab.places).unwrap();
    assert_eq!(link, "steam://validate/489830");
    assert_eq!((behavior().as_str(), lab.is_locked()), ("0", false));

    // What was there before Atrium comes back, and the old files are of no use any more.
    write("2");
    lab.change("1.5.97").unwrap();
    assert_eq!((behavior().as_str(), lab.is_locked()), ("1", true));
    lab.world.store.update_version(&lab.places).unwrap();
    assert_eq!((behavior().as_str(), lab.is_locked()), ("2", false));
    assert!(!lab.state().kept.unwrap().fits);
    assert_eq!(code(lab.back()), "OLD_FILES");

    // Steam downloads. Nothing says how far it is before it begins.
    let state = |lab: &mut Lab| lab.state().update.unwrap();
    assert_eq!(
        state(&mut lab),
        steam::Progress {
            idle: true,
            done: 0,
            total: 0
        }
    );
    let busy = MANIFEST.replace("\"StateFlags\"\t\t\"4\"", "\"StateFlags\"\t\t\"1026\"\n\t\"BytesToDownload\"\t\t\"900\"\n\t\"BytesDownloaded\"\t\t\"300\"");
    fs::write(&path, &busy).unwrap();
    assert_eq!(
        state(&mut lab),
        steam::Progress {
            idle: false,
            done: 300,
            total: 900
        }
    );
    lab.world.store.delete_old_version().unwrap();
    assert_eq!(code(lab.change("1.5.97")), "STEAM_BUSY");

    // Steam does not know a copy in another folder.
    fs::write(
        &path,
        MANIFEST.replace("Skyrim Special Edition", "Skyrim copy"),
    )
    .unwrap();
    assert!(lab.state().update.is_none());
    let result = lab.world.store.update_version(&lab.places);
    assert_eq!(code(result), "NOT_IN_STEAM");
    lab.fetch("1.5.97");
    lab.change("1.5.97").unwrap();
    assert!(!lab.is_locked());
}
