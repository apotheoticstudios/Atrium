//! Does random things to the settings and the load order of two profiles: the user and the game
//! change them, profiles come and go, and writing fails. A simple model says who has what then.
//!
//! `SEED=100 SEEDS=50 cargo test -p atrium-storage random_settings` tries other steps.
use super::{tests::Lab, *};
use crate::deployment::random_tests::Random;
use std::panic::{catch_unwind, AssertUnwindSafe};

const STEPS: usize = 60;
const FILES: [&str; 2] = ["Skyrim.ini", "SkyrimPrefs.ini"];
const PLUGINS: [&str; 4] = ["Ash.esp", "Birch.esp", "Elm.esp", "Oak.esp"];

type Settings = BTreeMap<String, String>;
type Lines = Vec<Line>;

/// A file that is Skyrim's own or that of a profile.
struct Given<T> {
    profile: usize,
    written: T,
    original: Option<T>,
}
struct Model {
    lab: Lab,
    random: Random,
    profiles: [Target; 2],
    /// By the number of the profile.
    ini: [[Option<Settings>; 2]; 2],
    lists: [Lines; 2],
    game_ini: [Option<Settings>; 2],
    game_list: Option<Lines>,
    given_ini: [Option<Given<Settings>>; 2],
    given_list: Option<Given<Lines>>,
    log: Vec<String>,
}

fn text(settings: &Settings) -> String {
    let lines = settings
        .iter()
        .map(|(key, value)| format!("{key}={value}\r\n"));
    format!("[A]\r\n{}", lines.collect::<String>())
}
/// What the game changed goes to `own`.
fn take(own: &mut Settings, written: &Settings, now: &Settings) {
    for key in written.keys().chain(now.keys()) {
        match now.get(key) {
            value if value == written.get(key) => (),
            Some(value) => drop(own.insert(key.clone(), value.clone())),
            None => drop(own.remove(key)),
        }
    }
}

impl Model {
    fn new(seed: u64) -> Self {
        let mut lab = Lab::new();
        let plugin = crate::plugins::tests::plugin(0, &[]);
        lab.world
            .add("Trees", &PLUGINS.map(|name| (name, &plugin[..])));
        let first = lab.world.target();
        let copy = crate::Action::Create {
            name: "Other".into(),
            source: Some(first.clone()),
        };
        let id = lab.world.store.execute(copy).unwrap().selected_id.unwrap();
        let lines = PLUGINS.map(|name| Line {
            name: name.into(),
            enabled: true,
        });
        let mut model = Self {
            lab,
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            profiles: [first, Target { id, revision: 1 }],
            ini: Default::default(),
            lists: [lines.to_vec(), lines.to_vec()],
            game_ini: Default::default(),
            game_list: None,
            given_ini: Default::default(),
            given_list: None,
            log: Vec::new(),
        };
        for profile in 0..2 {
            model.save_list(profile);
        }
        for (file, name) in FILES.iter().enumerate() {
            if model.random.chance(70) {
                let shared = Settings::from([("shared".into(), "1".into())]);
                model.lab.write(name, &text(&shared));
                model.game_ini[file] = Some(shared);
            }
        }
        if model.random.chance(70) {
            model.game_list = Some(lines[..1].to_vec());
            model.write_list();
        }
        model
    }
    fn save_list(&self, profile: usize) {
        let text = plugins::write(&self.lists[profile]);
        let library = &self.lab.world.store.1;
        profile_data::save_plugin_list(library, &self.profiles[profile].id, &text).unwrap();
    }
    fn write_list(&self) {
        let text = plugins::write(self.game_list.as_ref().unwrap());
        let text = String::from_utf8(text).unwrap();
        self.lab.write("Plugins.txt", &text);
    }
    fn shuffle(random: &mut Random, lines: &mut Lines) {
        let (from, to) = (random.below(lines.len()), random.below(lines.len()));
        let mut line = lines.remove(from);
        line.enabled = random.chance(70);
        lines.insert(to, line);
    }

    fn step(&mut self) {
        let (profile, file) = (self.random.below(2), self.random.below(2));
        let key = format!("key{}", self.random.below(4));
        let value = self.random.chance(75).then(|| self.log.len().to_string());
        let what = self.random.below(12);
        self.log
            .push(format!("{what}: {profile} {file} {key}={value:?}"));
        match what {
            // The user.
            0..=2 => {
                let own = &mut self.ini[profile][file];
                if own.is_none() && value.is_none() {
                    return;
                }
                let change = IniChange {
                    file: FILES[file].into(),
                    section: "A".into(),
                    key: key.clone(),
                    value: value.clone(),
                };
                let store = &self.lab.world.store;
                store.set_ini(&self.profiles[profile], &[change]).unwrap();
                let own = own.get_or_insert_default();
                match value {
                    Some(value) => drop(own.insert(key, value)),
                    None => drop(own.remove(&key)),
                }
            }
            3 => {
                Self::shuffle(&mut self.random, &mut self.lists[profile]);
                self.save_list(profile);
            }
            // The game.
            4..=5 => {
                let Some(now) = &mut self.game_ini[file] else {
                    return;
                };
                match value {
                    Some(value) => drop(now.insert(key, value)),
                    None => drop(now.remove(&key)),
                }
                self.lab.write(FILES[file], &text(now));
            }
            6 => {
                if let Some(now) = &mut self.game_list {
                    Self::shuffle(&mut self.random, now);
                    self.write_list();
                }
            }
            7 => {
                self.game_ini[file] = None;
                let _ = fs::remove_file(self.lab.path(FILES[file]));
            }
            8 => {
                self.lab.beside().take_back().unwrap();
                self.take();
            }
            9..=10 => {
                for _ in 0..self.random.below(3) {
                    self.fail();
                }
                self.lab
                    .beside()
                    .hand_over(&self.profiles[profile], &self.lab.places, None)
                    .unwrap();
                self.take();
                self.give(profile);
            }
            _ => {
                for _ in 0..self.random.below(3) {
                    self.fail();
                }
                self.lab.beside().give_back().unwrap();
                self.take();
                for file in 0..2 {
                    if let Some(given) = self.given_ini[file].take() {
                        self.game_ini[file] = given.original;
                    }
                }
                if let Some(given) = self.given_list.take() {
                    self.game_list = given.original;
                }
            }
        }
    }
    /// Tries to give the files to or take them from a profile while something is in the way.
    fn fail(&mut self) {
        let mut store = self.lab.beside();
        let way = self.random.below(4);
        let target = self.random.chance(70).then(|| self.random.below(2));
        let blocked = store.catalogue().with_extension("deployed-partial");
        let folder = self
            .lab
            .path(["Skyrim.ini", "Plugins.txt"][self.random.below(2)]);
        let folder = folder.parent().unwrap();
        let protect = |on: bool| {
            let files = fs::read_dir(folder).into_iter().flatten().flatten();
            for path in files.map(|file| file.path()).chain([folder.to_owned()]) {
                if let Ok(meta) = fs::metadata(&path) {
                    let mut permissions = meta.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    permissions.set_readonly(on);
                    fs::set_permissions(path, permissions).unwrap();
                }
            }
        };
        match way {
            0 => protect(true),
            1 => fs::create_dir(&blocked).unwrap(),
            _ => {
                let write = ["INSERT", "DELETE"][way - 2];
                let sql = "BEGIN SELECT RAISE(ABORT,'no space'); END";
                let sql = format!("CREATE TEMP TRIGGER refuse BEFORE {write} ON handed_over {sql}");
                store.0.execute_batch(&sql).unwrap();
            }
        }
        let done = match target {
            Some(profile) => store.hand_over(&self.profiles[profile], &self.lab.places, None),
            None => store.give_back(),
        };
        match way {
            0 => protect(false),
            1 => fs::remove_dir(&blocked).unwrap(),
            _ => (),
        }
        self.log.push(format!(
            "way {way} to {target:?}: {:?}",
            done.map_err(|f| f.code)
        ));
    }

    fn take(&mut self) {
        for file in 0..2 {
            let now = &self.game_ini[file];
            if let (Some(given), Some(now)) = (&mut self.given_ini[file], now) {
                let own = self.ini[given.profile][file].as_mut().unwrap();
                take(own, &given.written, now);
                given.written = now.clone();
            }
        }
        if let (Some(given), Some(now)) = (&mut self.given_list, &self.game_list) {
            if given.written != *now {
                self.lists[given.profile].clone_from(now);
                given.written.clone_from(now);
            }
        }
    }
    fn give(&mut self, profile: usize) {
        for file in 0..2 {
            let old = self.given_ini[file].take();
            let original = match old {
                Some(given) => given.original,
                None => self.game_ini[file].clone(),
            };
            self.game_ini[file] = match &self.ini[profile][file] {
                Some(own) => {
                    self.given_ini[file] = Some(Given {
                        profile,
                        written: own.clone(),
                        original,
                    });
                    Some(own.clone())
                }
                None => original,
            };
        }
        let original = match self.given_list.take() {
            Some(given) => given.original,
            None => self.game_list.clone(),
        };
        let written = self.lists[profile].clone();
        self.game_list = Some(written.clone());
        self.given_list = Some(Given {
            profile,
            written,
            original,
        });
    }

    fn check(&self) {
        let read = |path: &Path| {
            let text = fs::read(path).ok()?;
            let all = ini::read(&plugins::decode(&text)).into_iter();
            let all = all.filter_map(|s| Some((s.key, s.value?)));
            Some(all.collect::<Settings>())
        };
        let store = &self.lab.world.store;
        for (file, name) in FILES.iter().enumerate() {
            assert_eq!(read(&self.lab.path(name)), self.game_ini[file], "{name}");
            for (profile, target) in self.profiles.iter().enumerate() {
                let folder = profile_data::folder(&store.1, &target.id, Group::Ini).unwrap();
                let own = read(&folder.join(name));
                assert_eq!(own, self.ini[profile][file], "{name} of {profile}");
            }
        }
        let list = fs::read(self.lab.path("Plugins.txt")).ok();
        assert_eq!(list.map(|text| plugins::parse(&text)), self.game_list);
        for (profile, target) in self.profiles.iter().enumerate() {
            let lines = store.saved_lines(&target.id).unwrap();
            assert_eq!(lines, self.lists[profile], "list of {profile}");
        }
    }
}

#[test]
fn random_settings_end_up_where_they_belong() {
    let number = |name, other| std::env::var(name).map_or(other, |text| text.parse().unwrap());
    let first = number("SEED", 1);
    for seed in first..first + number("SEEDS", 2) {
        let mut model = Model::new(seed);
        for _ in 0..STEPS {
            let checked = catch_unwind(AssertUnwindSafe(|| {
                model.step();
                model.check();
            }));
            assert!(checked.is_ok(), "Seed {seed}: {:#?}", model.log);
        }
    }
}
