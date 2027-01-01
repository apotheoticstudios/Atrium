use super::*;
use crate::plugins::tests::{plugin, World};
use serde_json::json;

/// The name of a file, what Atrium wrote into it, and what was there before.
type Original = (String, Vec<u8>, Option<Vec<u8>>);

pub(super) struct Lab {
    pub(super) world: World,
    pub(super) places: Places,
}
impl Lab {
    pub(super) fn new() -> Self {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        let dir = world.dir.path();
        let places = Places {
            documents: Some(dir.join("Documents")),
            local: Some(dir.join("Local")),
            ..Places::default()
        };
        Self { world, places }
    }
    pub(super) fn path(&self, name: &str) -> PathBuf {
        let folder = match name {
            "Plugins.txt" => "Local",
            _ => "Documents/My Games",
        };
        let dir = self.world.dir.path();
        dir.join(folder).join("Skyrim Special Edition").join(name)
    }
    pub(super) fn write(&self, name: &str, text: &str) {
        write(&self.path(name), text.as_bytes()).unwrap();
    }
    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.path(name)).ok()
    }
    /// A file of the default profile.
    fn mine(&self, name: &str) -> PathBuf {
        self.world
            .dir
            .path()
            .join("local.library/profiles/default")
            .join(name)
    }
    /// Runs of the game have a connection of their own.
    pub(super) fn beside(&self) -> Store {
        let store = &self.world.store;
        Store::beside(&store.catalogue(), &store.events()).unwrap()
    }
    fn hand_over(&mut self) {
        self.start(None).unwrap();
    }
    /// The same with a size for Skyrim.
    fn start(&mut self, size: Option<[u32; 2]>) -> Result<()> {
        let target = self.world.target();
        self.beside().hand_over(&target, &self.places, size)
    }
    /// The settings from before, in the catalogue and in the record next to it.
    fn originals(&self) -> [Vec<Original>; 2] {
        let catalogue = self.world.store.catalogue();
        [catalogue.clone(), crate::backups::record(&catalogue)].map(|file| {
            let db = rusqlite::Connection::open(file).unwrap();
            let sql = "SELECT name,written,original FROM handed_over ORDER BY name";
            let mut query = db.prepare(sql).unwrap();
            let rows = query.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)));
            rows.unwrap().map(|row| row.unwrap()).collect()
        })
    }
}

#[test]
fn a_profile_brings_its_settings_and_gets_the_changes() {
    let mut lab = Lab::new();
    lab.world.add(
        "Oak",
        &[("Oak.esp", &plugin(0, &[])), ("Ash.esp", &plugin(0, &[]))],
    );
    lab.write("Skyrim.ini", "[A]\nshared=1\n");
    lab.write("SkyrimPrefs.ini", "[A]\nshared=2\n");
    lab.write("Plugins.txt", "*Old.esp\r\n");
    let change = |file: &str, key: &str, value: Option<&str>| IniChange {
        file: file.into(),
        section: "A".into(),
        key: key.into(),
        value: value.map(Into::into),
    };
    let target = lab.world.target();
    let changes = [
        change("skyrim.ini", "own", Some("1")),
        change("Skyrim.ini", "two", Some("2")),
    ];
    lab.world.store.set_ini(&target, &changes).unwrap();
    let bad = lab
        .world
        .store
        .set_ini(&target, &[change("Skyrim.ini", "x", Some("1\n[B]"))]);
    assert_eq!(bad.unwrap_err().code, "INVALID_SETTING");

    lab.hand_over();
    assert_eq!(lab.read("Skyrim.ini").unwrap(), "[A]\r\nown=1\r\ntwo=2\r\n");
    // The profile has none of its own, so the shared one stays.
    assert_eq!(lab.read("SkyrimPrefs.ini").unwrap(), "[A]\nshared=2\n");
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Ash.esp\r\n*Oak.esp\r\n");

    // The game changes a setting and somebody turns a plugin off.
    lab.write("Skyrim.ini", "[A]\nown=5\ntwo=2\n[New]\nx=1\n");
    lab.write("Plugins.txt", "*Oak.esp\nAsh.esp\n");
    let target = lab.world.target();
    lab.world
        .store
        .set_ini(&target, &[change("Skyrim.ini", "two", Some("9"))])
        .unwrap();
    lab.beside().take_back().unwrap();
    let ini = fs::read_to_string(lab.mine("ini/Skyrim.ini")).unwrap();
    assert_eq!(ini, "[A]\r\nown=5\r\ntwo=9\r\n\r\n[New]\r\nx=1\r\n");
    let lines = lab.world.store.saved_lines("default").unwrap();
    let lines: Vec<_> = lines.iter().map(|l| (l.name.as_str(), l.enabled)).collect();
    assert_eq!(lines, [("Oak.esp", true), ("Ash.esp", false)]);
    // Taking back again changes nothing.
    lab.beside().take_back().unwrap();
    assert_eq!(fs::read_to_string(lab.mine("ini/Skyrim.ini")).unwrap(), ini);

    // A list that lost its plugins is damage.
    lab.write("Plugins.txt", "# nothing\n");
    lab.beside().take_back().unwrap();
    assert_eq!(lab.world.store.saved_lines("default").unwrap().len(), 2);

    lab.beside().give_back().unwrap();
    assert_eq!(lab.read("Skyrim.ini").unwrap(), "[A]\nshared=1\n");
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Old.esp\r\n");
    assert!(lab.world.store.handed().unwrap().is_empty());
    // All of that is Atrium's own work.
    let history = lab
        .world
        .store
        .events()
        .file_history("Documents/Skyrim.ini")
        .unwrap();
    assert_eq!(history.len(), 2);
}

#[test]
fn a_stop_in_the_middle_loses_nothing() {
    let mut lab = Lab::new();
    lab.write("Skyrim.ini", "[A]\nshared=1\n");
    let handed = Handed {
        path: lab.path("Skyrim.ini"),
        profile: "default".into(),
        name: "Skyrim.ini".into(),
        written: b"[A]\nown=1\n".into(),
        original: Some(b"[A]\nshared=1\n".into()),
    };
    // The record is there, but the file was never written.
    lab.world.store.record(&handed).unwrap();
    fs::create_dir_all(lab.mine("ini")).unwrap();
    fs::write(lab.mine("ini/Skyrim.ini"), "[A]\nown=1\n").unwrap();
    lab.beside().take_back().unwrap();
    assert_eq!(
        fs::read_to_string(lab.mine("ini/Skyrim.ini")).unwrap(),
        "[A]\nown=1\n"
    );
    lab.hand_over();
    assert_eq!(lab.read("Skyrim.ini").unwrap(), "[A]\nown=1\n");
    lab.beside().give_back().unwrap();
    assert_eq!(lab.read("Skyrim.ini").unwrap(), "[A]\nshared=1\n");
}

#[test]
fn a_profile_can_keep_its_saves_for_itself() {
    let mut lab = Lab::new();
    lab.write("SkyrimCustom.ini", "[General]\nsLanguage=ENGLISH\n");
    let target = lab.world.target();
    lab.world.store.set_own_saves(&target, true).unwrap();
    fs::create_dir_all(lab.mine("saves")).unwrap();
    for name in ["Save1.ess", "Save1.skse", "Save2.ess"] {
        fs::write(lab.mine("saves").join(name), name).unwrap();
    }
    lab.hand_over();
    let custom = "[General]\nsLanguage=ENGLISH\nsLocalSavePath=Saves\\Atrium\\default\\\nbUseMyGamesDirectory=1\n";
    assert_eq!(lab.read("SkyrimCustom.ini").unwrap(), custom);
    let save = |name: &str| format!("Saves/Atrium/default/{name}");
    assert_eq!(lab.read(&save("Save1.skse")).unwrap(), "Save1.skse");

    // The game saves, and removes an old save.
    lab.write(&save("Auto1.ess"), "new");
    fs::remove_file(lab.path(&save("Save2.ess"))).unwrap();
    // A setting that changed goes into the shared file, but not the place of the saves.
    lab.write("SkyrimCustom.ini", &custom.replace("ENGLISH", "GERMAN"));
    lab.beside().take_back().unwrap();
    assert!(lab.mine("saves/Auto1.ess").exists() && lab.mine("saves/Save1.ess").exists());
    assert!(!lab.mine("saves/Save2.ess").exists() && lab.mine("saves/removed/Save2.ess").exists());

    // All of them gone at once is no wish.
    fs::rename(lab.path("Saves"), lab.path("Away")).unwrap();
    lab.beside().take_back().unwrap();
    assert!(lab.mine("saves/Save1.ess").exists());
    fs::rename(lab.path("Away"), lab.path("Saves")).unwrap();

    lab.beside().give_back().unwrap();
    assert_eq!(
        lab.read("SkyrimCustom.ini").unwrap(),
        "[General]\nsLanguage=GERMAN\n"
    );
    assert!(lab.mine("saves/Save1.ess").exists());
}

#[test]
fn a_save_that_somebody_puts_into_the_profile_goes_to_the_game() {
    let mut lab = Lab::new();
    let target = lab.world.target();
    lab.world.store.set_own_saves(&target, true).unwrap();
    fs::create_dir_all(lab.mine("saves")).unwrap();
    for name in ["Quick.ess", "Auto.ess"] {
        fs::write(lab.mine("saves").join(name), "old").unwrap();
    }
    lab.hand_over();
    lab.beside().take_back().unwrap();

    // The game goes on with the other one meanwhile.
    fs::write(lab.mine("saves/Quick.ess"), "from a backup").unwrap();
    lab.write("Saves/Atrium/default/Auto.ess", "played on");
    lab.hand_over();
    for (name, text) in [("Quick.ess", "from a backup"), ("Auto.ess", "played on")] {
        let given = lab.read(&format!("Saves/Atrium/default/{name}"));
        assert_eq!(given.as_deref(), Some(text));
        let mine = lab.mine("saves").join(name);
        assert_eq!(fs::read_to_string(mine).unwrap(), text);
    }
}

/// An import can run while Skyrim ends, and nothing would ask again before the next Launch.
#[test]
fn what_the_game_changed_waits_for_the_library() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("Oak.esp", &plugin(0, &[]))]);
    lab.write("Plugins.txt", "*Old.esp\r\n");
    let busy = |lab: &Lab| {
        let guard = library::lock(&lab.world.store.1).unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(4));
            drop(guard);
        })
    };
    lab.hand_over();
    lab.write("Plugins.txt", "Oak.esp\r\n");
    let other = busy(&lab);
    lab.beside().take_back().unwrap();
    assert!(!lab.world.store.saved_lines("default").unwrap()[0].enabled);
    other.join().unwrap();

    let other = busy(&lab);
    lab.beside().give_back().unwrap();
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Old.esp\r\n");
    other.join().unwrap();
}

#[test]
fn a_copy_of_a_profile_keeps_its_saves_apart_only_if_the_profile_does() {
    let mut lab = Lab::new();
    lab.write("SkyrimCustom.ini", "[General]\nsLanguage=ENGLISH\n");
    let target = lab.world.target();
    fs::create_dir_all(lab.mine("saves")).unwrap();
    fs::write(lab.mine("saves/Save1.ess"), "mine").unwrap();
    for own in [false, true] {
        lab.world.store.set_own_saves(&target, own).unwrap();
        let copy = crate::Action::Create {
            name: format!("Copy {own}"),
            source: Some(target.clone()),
        };
        let id = lab.world.store.execute(copy).unwrap().selected_id.unwrap();
        assert_eq!(lab.world.store.has_own_saves(&id).unwrap(), own);
        assert_eq!(lab.world.store.has_own_saves(&target.id).unwrap(), own);
        let folder = profile_data::folder(&lab.world.store.1, &id, Group::Saves).unwrap();
        assert!(saves(&folder).unwrap().is_empty());

        // The game gets the folder of the copy, which is empty, or the shared one.
        let copy = Target { id, revision: 1 };
        lab.beside().hand_over(&copy, &lab.places, None).unwrap();
        let custom = lab.read("SkyrimCustom.ini").unwrap();
        let place = format!("sLocalSavePath=Saves\\Atrium\\{}\\", copy.id);
        assert_eq!(custom.contains(&place), own);
        assert_eq!(custom.contains("sLocalSavePath"), own);
        let given = lab.path(&format!("Saves/Atrium/{}", copy.id));
        assert_eq!(given.exists(), own);
        assert!(!own || saves(&given).unwrap().is_empty());
    }
    assert_eq!(fs::read(lab.mine("saves/Save1.ess")).unwrap(), b"mine");
}

#[test]
fn saves_can_leave_a_profile_and_go_to_another() {
    let mut lab = Lab::new();
    let target = lab.world.target();
    lab.world.store.set_own_saves(&target, true).unwrap();
    let mine = lab.mine("saves");
    fs::create_dir_all(&mine).unwrap();
    for name in ["Save1.ess", "Save1.skse", "Save2.ess"] {
        fs::write(mine.join(name), name).unwrap();
    }
    lab.hand_over();
    let view = lab.world.store.execute(crate::Action::Create {
        name: "Other".into(),
        source: None,
    });
    let view = view.unwrap();
    let other = view.profiles.iter().find(|p| p.name == "Other").unwrap();
    let other = Target {
        id: other.id.clone(),
        revision: other.revision,
    };
    let store = &lab.world.store;
    let first = ["save1.ess".to_owned()];
    store.copy_saves(&target, &first, &other).unwrap();
    let there = profile_data::folder(&store.1, &other.id, Group::Saves).unwrap();
    assert_eq!(fs::read(there.join("Save1.skse")).unwrap(), b"Save1.skse");
    let twice = store.copy_saves(&target, &first, &other).unwrap_err();
    assert_eq!(twice.code, "SAVE_EXISTS");

    store.remove_saves(&target, &first).unwrap();
    assert!(mine.join("removed/Save1.skse").exists());
    lab.beside().take_back().unwrap();
    let left: Vec<_> = saves(&mine).unwrap().into_keys().collect();
    assert_eq!(left, ["save2.ess"]);
    let gone = lab.world.store.remove_saves(&target, &first).unwrap_err();
    assert_eq!(gone.code, "MISSING_SAVE");
}

/// The folder of the game keeps its copies after a purge, for the next time.
#[test]
fn a_save_that_was_deleted_after_a_purge_stays_deleted() {
    let mut lab = Lab::new();
    let target = lab.world.target();
    lab.world.store.set_own_saves(&target, true).unwrap();
    fs::create_dir_all(lab.mine("saves")).unwrap();
    for name in ["Save1.ess", "Save1.skse", "Save2.ess", "Save3.ess"] {
        fs::write(lab.mine("saves").join(name), name).unwrap();
    }
    lab.hand_over();
    lab.beside().give_back().unwrap();

    let gone = ["Save1.ess".to_owned()];
    lab.world.store.remove_saves(&target, &gone).unwrap();
    // Atrium did not do this, so the copy in the game can be the last one.
    fs::remove_file(lab.mine("saves/Save3.ess")).unwrap();
    lab.hand_over();
    lab.beside().take_back().unwrap();
    for folder in [lab.mine("saves"), lab.path("Saves/Atrium/default")] {
        let left: Vec<_> = saves(&folder).unwrap().into_keys().collect();
        assert_eq!(left, ["save2.ess", "save3.ess"]);
    }
    assert!(lab.mine("saves/removed/Save1.skse").exists());
}

#[test]
fn a_purge_gives_the_settings_back() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("Oak.esp", &plugin(0, &[]))]);
    lab.write("Skyrim.ini", "[A]\nmine=1\n");
    let change = IniChange {
        file: "Skyrim.ini".into(),
        section: "A".into(),
        key: "own".into(),
        value: Some("1".into()),
    };
    let target = lab.world.target();
    lab.world.store.set_ini(&target, &[change]).unwrap();
    lab.world.store.choose_game().unwrap();
    let apply = |lab: &mut Lab, target| {
        let plan = lab.world.store.preview_deployment(target, |_| true);
        let id = plan.unwrap().id;
        lab.world.store.apply_deployment(&id, |_| true).unwrap()
    };
    apply(&mut lab, Some(target));
    lab.hand_over();
    lab.beside().settle_settings().unwrap();
    assert!(lab.read("Skyrim.ini").unwrap().contains("own=1"));

    assert!(apply(&mut lab, None).deployed.is_none());
    assert_eq!(lab.read("Skyrim.ini").unwrap(), "[A]\nmine=1\n");
    assert_eq!(lab.read("Plugins.txt"), None);
    assert!(fs::read_to_string(lab.mine("ini/Skyrim.ini"))
        .unwrap()
        .contains("own=1"));
}

/// Skyrim's own settings are nowhere else than in the catalogue while a profile is in the game.
#[test]
fn a_damaged_catalogue_does_not_take_the_settings_from_before_along() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("Oak.esp", &plugin(0, &[]))]);
    lab.write("SkyrimPrefs.ini", "[A]\nmine=1\n");
    lab.write("Plugins.txt", "*Old.esp\r\n");
    let change = IniChange {
        file: "SkyrimPrefs.ini".into(),
        section: "A".into(),
        key: "own".into(),
        value: Some("1".into()),
    };
    let target = lab.world.target();
    let action = crate::Action::Create {
        name: "Other".into(),
        source: Some(target.clone()),
    };
    let id = lab.world.store.execute(action).unwrap().selected_id;
    let other = Target {
        id: id.unwrap(),
        revision: 1,
    };
    let theirs = IniChange {
        file: "SkyrimPrefs.ini".into(),
        section: "A".into(),
        key: "theirs".into(),
        value: Some("1".into()),
    };
    lab.world.store.set_ini(&other, &[theirs]).unwrap();
    lab.world.store.set_ini(&target, &[change]).unwrap();
    assert!(lab.beside().look_after().unwrap());
    lab.world.store.choose_game().unwrap();
    let deploy = |lab: &mut Lab, target| {
        let plan = lab.world.store.preview_deployment(target, |_| true);
        let id = plan.unwrap().id;
        lab.world.store.apply_deployment(&id, |_| true).unwrap()
    };
    let restart = |lab: &mut Lab| {
        let catalogue = lab.world.store.catalogue();
        let other = lab.world.dir.path().join("other.sqlite3");
        lab.world.store = Store::open(&other).unwrap();
        fs::write(&catalogue, "x".repeat(50_000)).unwrap();
        let name = &crate::backups::list(&catalogue)[0].name;
        crate::backups::restore_next_time(&catalogue, name).unwrap();
        lab.world.store = Store::open(&catalogue).unwrap();
        lab.beside().settle_settings().unwrap();
    };
    deploy(&mut lab, Some(target));
    lab.hand_over();
    assert!(lab.read("SkyrimPrefs.ini").unwrap().contains("own=1"));
    // What another profile brought is no change of the game, so the first one does not get it.
    lab.beside().hand_over(&other, &lab.places, None).unwrap();
    restart(&mut lab);
    assert!(lab.read("SkyrimPrefs.ini").unwrap().contains("theirs=1"));
    let mine = fs::read_to_string(lab.mine("ini/SkyrimPrefs.ini")).unwrap();
    assert!(mine.contains("own=1") && !mine.contains("theirs"), "{mine}");
    assert!(deploy(&mut lab, None).deployed.is_none());
    assert_eq!(lab.read("SkyrimPrefs.ini").unwrap(), "[A]\nmine=1\n");
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Old.esp\r\n");

    // Nothing is handed over any more, so what the user changes now stays.
    lab.write("SkyrimPrefs.ini", "[A]\nmine=2\n");
    restart(&mut lab);
    assert_eq!(lab.read("SkyrimPrefs.ini").unwrap(), "[A]\nmine=2\n");
}

/// The app runs the game beside the open library, also when Skyrim itself is the target.
#[test]
fn everything_beside_the_library_keeps_the_record_up_to_date() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("Oak.esp", &plugin(0, &[]))]);
    lab.write("Plugins.txt", "*Old.esp\r\n");
    lab.world.store.choose_game().unwrap();
    let apply = |lab: &mut Lab, target| {
        let mut store = lab.beside();
        let id = store.preview_deployment(target, |_| true).unwrap().id;
        store.apply_deployment(&id, |_| true).unwrap();
    };
    let target = lab.world.target();
    apply(&mut lab, Some(target.clone()));
    lab.hand_over();
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Oak.esp\r\n");
    let [now, noted] = lab.originals();
    assert_eq!(now[0].2.as_deref(), Some(&b"*Old.esp\r\n"[..]));
    assert_eq!(noted, now);

    lab.write("Plugins.txt", "Oak.esp\r\n");
    lab.beside().take_back().unwrap();
    let [now, noted] = lab.originals();
    assert_eq!(now[0].1, b"Oak.esp\r\n");
    assert_eq!(noted, now);

    // A purge gives everything back.
    apply(&mut lab, None);
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Old.esp\r\n");
    assert_eq!(lab.originals(), [vec![], vec![]]);

    lab.hand_over();
    assert_eq!(lab.originals()[1].len(), 1);
    lab.beside().give_back().unwrap();
    assert_eq!(lab.originals(), [vec![], vec![]]);
}

#[test]
fn no_settings_are_replaced_without_a_record_of_them() {
    let mut lab = Lab::new();
    lab.world.add("Oak", &[("Oak.esp", &plugin(0, &[]))]);
    lab.write("Plugins.txt", "*Old.esp\r\n");
    let target = lab.world.target();
    // Nothing can be written there.
    let blocked = lab.world.store.catalogue();
    let blocked = blocked.with_extension("deployed-partial");
    fs::create_dir(&blocked).unwrap();
    for _ in 0..2 {
        assert!(lab.beside().hand_over(&target, &lab.places, None).is_err());
        assert_eq!(lab.read("Plugins.txt").unwrap(), "*Old.esp\r\n");
    }
    fs::remove_dir(&blocked).unwrap();
    lab.hand_over();
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Oak.esp\r\n");
    let [now, noted] = lab.originals();
    assert_eq!(now[0].2.as_deref(), Some(&b"*Old.esp\r\n"[..]));
    assert_eq!(noted, now);
}

fn protect(files: &[PathBuf], on: bool) {
    // Windows looks at the file and a Mac at its folder.
    for path in files.iter().flat_map(|path| [path, path.parent().unwrap()]) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(on);
        fs::set_permissions(path, permissions).unwrap();
    }
}
#[test]
fn what_could_not_be_written_is_no_change_of_the_game() {
    let mut lab = Lab::new();
    let files = [("Oak.esp", &plugin(0, &[])), ("Ash.esp", &plugin(0, &[]))];
    lab.world
        .add("Trees", &files.map(|(name, text)| (name, &text[..])));
    lab.write("Skyrim.ini", "[A]\nshared=1\n");
    lab.write("Plugins.txt", "*Old.esp\r\n");
    let own = |lab: &mut Lab, value: &str| {
        let change = IniChange {
            file: "Skyrim.ini".into(),
            section: "A".into(),
            key: "own".into(),
            value: Some(value.into()),
        };
        lab.world
            .store
            .set_ini(&lab.world.target(), &[change])
            .unwrap();
    };
    own(&mut lab, "1");
    lab.hand_over();

    let names = ["Skyrim.ini", "Plugins.txt"].map(|name| lab.path(name));
    let protect = |on| protect(&names, on);
    let blocked = lab.world.store.catalogue();
    let blocked = blocked.with_extension("deployed-partial");
    for (value, protected) in [("2", true), ("3", false)] {
        own(&mut lab, value);
        let lines = [("Oak.esp", value == "2"), ("Ash.esp", value == "3")];
        let lines = lines.map(|(name, enabled)| Line {
            name: name.into(),
            enabled,
        });
        lab.world.plugins(Some(lines.to_vec())).unwrap();
        let target = lab.world.target();
        match protected {
            true => protect(true),
            false => fs::create_dir(&blocked).unwrap(),
        }
        for _ in 0..2 {
            assert!(lab.beside().hand_over(&target, &lab.places, None).is_err());
        }
        match protected {
            true => protect(false),
            false => fs::remove_dir(&blocked).unwrap(),
        }
        lab.hand_over();
        assert_eq!(lab.world.store.saved_lines("default").unwrap(), lines);
        let ini = format!("[A]\r\nown={value}\r\n");
        assert_eq!(lab.read("Skyrim.ini").unwrap(), ini);
        assert_eq!(fs::read_to_string(lab.mine("ini/Skyrim.ini")).unwrap(), ini);
    }
    lab.beside().give_back().unwrap();
    assert_eq!(lab.read("Skyrim.ini").unwrap(), "[A]\nshared=1\n");
    assert_eq!(lab.read("Plugins.txt").unwrap(), "*Old.esp\r\n");
}

/// A file of Skyrim with this size, and with settings that have nothing to do with it.
fn prefs([w, h]: [u32; 2], volume: u32) -> String {
    format!("; mine\n[Display]\nbFull Screen=0\niSize W={w}\niSize H={h}\nbBorderless=1\n\n[Audio]\nfVol={volume}\n")
}
const SMALL: [u32; 2] = [1280, 720];
const WIDE: [u32; 2] = [2560, 1440];
const LARGE: [u32; 2] = [3840, 2160];

#[test]
fn the_size_of_skyrim_is_only_in_the_file_that_the_game_gets() {
    for own in [false, true] {
        let mut lab = Lab::new();
        let shared = prefs(if own { [800, 600] } else { SMALL }, 1);
        lab.write(PREFS, &shared);
        let mine = lab.mine("ini/SkyrimPrefs.ini");
        if own {
            write(&mine, prefs(SMALL, 1).as_bytes()).unwrap();
        }
        let places = lab.places.clone();
        let outside = |lab: &Lab| {
            let event = lab.world.store.look_outside(&places).unwrap();
            let files = event.map(|event| lab.world.store.events().files(event.id, "", 0, 9));
            let files = files.map(|page| json!(page.unwrap()).to_string());
            files.is_some_and(|files| files.contains(PREFS))
        };
        outside(&lab);

        // Without a choice, a start does what it always did.
        lab.hand_over();
        assert_eq!(lab.read(PREFS).unwrap(), prefs(SMALL, 1));
        // Each start can have another monitor.
        for size in [WIDE, LARGE, WIDE, WIDE] {
            lab.start(Some(size)).unwrap();
            assert_eq!(lab.read(PREFS).unwrap(), prefs(size, 1));
            // That was neither Skyrim nor somebody else.
            assert!(!outside(&lab));
            lab.beside().take_back().unwrap();
        }
        // The game changes something, and maybe the size too. Only the first one is for later.
        for (volume, size) in [(2, WIDE), (3, [1920, 1080]), (4, SMALL)] {
            lab.write(PREFS, &prefs(size, volume));
            assert!(outside(&lab));
            lab.beside().take_back().unwrap();
            lab.start(Some(WIDE)).unwrap();
            assert_eq!(lab.read(PREFS).unwrap(), prefs(WIDE, volume));
        }
        if own {
            assert_eq!(fs::read_to_string(&mine).unwrap(), prefs(SMALL, 4));
        }
        // Without the choice, the size from before is back.
        lab.hand_over();
        assert_eq!(lab.read(PREFS).unwrap(), prefs(SMALL, 4));
        // From then on, a size that the game or its launcher sets counts again.
        lab.write(PREFS, &prefs(LARGE, 4));
        lab.beside().take_back().unwrap();
        lab.start(Some(WIDE)).unwrap();
        lab.hand_over();
        assert_eq!(lab.read(PREFS).unwrap(), prefs(LARGE, 4));

        lab.start(Some(WIDE)).unwrap();
        lab.beside().give_back().unwrap();
        let before = if own { shared } else { prefs(LARGE, 4) };
        assert_eq!(lab.read(PREFS).unwrap(), before);
    }
}

#[test]
fn a_run_only_reports_what_skyrim_changed_and_not_the_size() {
    let mut lab = Lab::new();
    lab.write(PREFS, &prefs(SMALL, 1));
    lab.start(Some(WIDE)).unwrap();
    let (store, target) = (lab.beside(), lab.world.target());
    let program = lab.world.dir.path().join("SkyrimSE.exe");
    let run = store.begin_run(true, "Skyrim", &program, Some(&target), &lab.places);
    lab.write(PREFS, &prefs(WIDE, 2));
    let event = store.finish_run(run.unwrap(), None).unwrap();
    let change = store.text_change(event.id, "Documents/SkyrimPrefs.ini");
    let change = json!(change.unwrap().settings);
    let expected = json!([{ "section": "Audio", "key": "fVol", "before": "1", "after": "2" }]);
    assert_eq!(change, expected);
}

#[test]
fn a_file_in_utf_16_gets_the_size_and_comes_back() {
    let mut lab = Lab::new();
    let units = prefs(SMALL, 1);
    let units = units.encode_utf16().flat_map(u16::to_le_bytes);
    let wide = [b"\xFF\xFE".to_vec(), units.collect()].concat();
    write(&lab.path(PREFS), &wide).unwrap();
    lab.start(Some(WIDE)).unwrap();
    assert_eq!(lab.read(PREFS).unwrap(), prefs(WIDE, 1));
    lab.hand_over();
    assert_eq!(fs::read(lab.path(PREFS)).unwrap(), wide);
}

#[test]
fn skyrim_starts_without_the_size_if_it_cannot_be_set() {
    let mut lab = Lab::new();
    // The launcher of Skyrim makes the file, with much more in it than a size.
    lab.start(Some(WIDE)).unwrap();
    assert_eq!(lab.read(PREFS), None);
    let handed = lab.world.store.handed().unwrap();
    assert!(handed.iter().all(|one| one.name != PREFS));

    lab.write(PREFS, &prefs(SMALL, 1));
    let file = [lab.path(PREFS)];
    protect(&file, true);
    lab.start(Some(WIDE)).unwrap();
    assert_eq!(lab.read(PREFS).unwrap(), prefs(SMALL, 1));
    protect(&file, false);
    // Protected after a start with another size.
    lab.start(Some(WIDE)).unwrap();
    protect(&file, true);
    for size in [Some(LARGE), None] {
        lab.start(size).unwrap();
        assert_eq!(lab.read(PREFS).unwrap(), prefs(WIDE, 1));
    }
    protect(&file, false);
    lab.hand_over();
    assert_eq!(lab.read(PREFS).unwrap(), prefs(SMALL, 1));

    // The same with a file of the profile.
    let mine = lab.mine("ini/SkyrimPrefs.ini");
    write(&mine, prefs(SMALL, 1).as_bytes()).unwrap();
    lab.start(Some(WIDE)).unwrap();
    protect(&file, true);
    lab.start(Some(LARGE)).unwrap();
    assert_eq!(lab.read(PREFS).unwrap(), prefs(WIDE, 1));
    // Anything else that the profile wants still has to arrive.
    write(&mine, prefs(SMALL, 7).as_bytes()).unwrap();
    for size in [Some(LARGE), None] {
        assert_eq!(lab.start(size).unwrap_err().code, "WRITE_PROTECTED");
    }
    protect(&file, false);
    lab.start(Some(LARGE)).unwrap();
    assert_eq!(lab.read(PREFS).unwrap(), prefs(LARGE, 7));
    assert_eq!(fs::read_to_string(&mine).unwrap(), prefs(SMALL, 7));
}
