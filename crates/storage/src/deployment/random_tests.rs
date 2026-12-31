//! Does random things to made-up mods and a made-up game: deploys, purges, stops, kills, edits by
//! something else, restored backups. After each one, the folder has to be what a very simple model
//! says. It knows files only by their text.
//!
//! `SEED=100 SEEDS=50 cargo test -p atrium-storage random_steps` tries other steps.
use super::*;
use crate::{
    backups,
    folders::Tidy,
    journal::{
        probe::{PROBE, SKIP_FLUSH},
        STAGE,
    },
    plugins::tests::World,
    Action, Row,
};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs, io,
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
};

const STEPS: usize = 60;
const MODS: usize = 5;
/// Several spellings of the same folders, settings, and files beside Data.
const PATHS: [&str; 14] = [
    "Data/textures/stone.dds",
    "Data/Textures/STONE2.dds",
    "Data/meshes/a/tree.nif",
    "Data/Meshes/A/Deep/leaf.nif",
    "Data/meshes/a/deep/er/bark.nif",
    "Data/scripts/one.pex",
    "Data/SKSE/Plugins/set.ini",
    "Data/skse/plugins/Other.json",
    "Data/SKSE/Plugins/code.dll",
    "Data/readme/own.txt",
    "Data/interface/map.swf",
    "Data/sound/x.wav",
    "d3d11.dll",
    "enbseries/a.fx",
];
fn is_setting(key: &str) -> bool {
    key.ends_with(".ini") || key.ends_with(".json")
}

pub(crate) struct Random(pub(crate) u64);
impl Random {
    pub(crate) fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
    pub(crate) fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
    /// Some files are the same in different places.
    fn text(&mut self, text: String) -> String {
        if self.chance(20) {
            "same".into()
        } else {
            text
        }
    }
}

/// What a deployment writes into the catalogue.
const WRITES: [&str; 13] = [
    "INSERT ON deployment_operation",
    "DELETE ON deployment_operation",
    "DELETE ON deployment_plan",
    "UPDATE ON deployment",
    "INSERT ON managed_files",
    "DELETE ON managed_files",
    "INSERT ON created_dirs",
    "DELETE ON created_dirs",
    "INSERT ON kept_settings",
    "DELETE ON releases",
    "INSERT ON file_journal",
    "UPDATE ON file_journal",
    "DELETE ON file_journal",
];

/// Texts by lowercase path.
type Files = BTreeMap<String, String>;
/// Numbers of the mods, and whether they are on, for each profile.
type Rows = [Vec<(usize, bool)>; 2];

struct Mod {
    /// None while it is deleted.
    id: Option<String>,
    files: Vec<(String, String)>,
}
struct Placed {
    of: usize,
    text: String,
    original: Option<String>,
}
struct Lab {
    world: World,
    random: Random,
    mods: Vec<Mod>,
    profiles: Vec<Target>,
    rows: Rows,
    deployed: Option<usize>,
    /// The rows and the mods at the time of the newest backup.
    backup: Option<(Rows, Vec<Option<String>>)>,

    game: Files,
    placed: BTreeMap<String, Placed>,
    /// The originals of what a purge left because it had changed.
    released: BTreeMap<String, Option<String>>,
    /// Changed settings by profile, mod and path.
    kept: BTreeMap<(usize, usize, String), String>,
    /// Folders that something else than Atrium made.
    folders: BTreeSet<String>,
    log: Vec<String>,
}

fn walk(folder: &Path, base: &str, files: &mut Files, empty: &mut Vec<String>) {
    let entries: Vec<_> = fs::read_dir(folder).unwrap().flatten().collect();
    if entries.is_empty() {
        empty.push(base.to_owned());
    }
    for entry in entries {
        let name = format!("{base}{}", entry.file_name().to_str().unwrap()).to_lowercase();
        if entry.path().is_dir() {
            walk(&entry.path(), &format!("{name}/"), files, empty);
        } else {
            files.insert(name, fs::read_to_string(entry.path()).unwrap());
        }
    }
}

impl Lab {
    fn new(seed: u64) -> Self {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut game = vec![("Data/Skyrim.esm", "esm".to_owned())];
        for path in PATHS {
            if random.chance(35) {
                game.push((path, random.text(format!("base {path}"))));
            }
        }
        let mut world = World::new();
        let files = game.iter().map(|(path, text)| (*path, text.as_bytes()));
        world.choose_game(&files.collect::<Vec<_>>());
        world.store.choose_game().unwrap();
        let (name, source) = ("Second".into(), None);
        world
            .store
            .execute(Action::Create { name, source })
            .unwrap();
        let mut lab = Self {
            world,
            random,
            mods: Vec::new(),
            profiles: Vec::new(),
            rows: Default::default(),
            deployed: None,
            backup: None,
            game: Files::new(),
            placed: BTreeMap::new(),
            released: BTreeMap::new(),
            kept: BTreeMap::new(),
            folders: BTreeSet::new(),
            log: Vec::new(),
        };
        lab.restart();
        lab.game = lab.found().0;
        for key in lab.game.clone().keys() {
            lab.note_folders(key);
        }
        for n in 0..MODS {
            let mut files = vec![(format!("Data/meshes/{n}.nif"), n.to_string())];
            for path in PATHS {
                if lab.random.chance(40) {
                    let text = lab.random.text(format!("mod {n} {path}"));
                    files.push((path.to_owned(), text));
                }
            }
            lab.mods.push(Mod { id: None, files });
            lab.import(n);
        }
        lab
    }
    fn root(&self) -> PathBuf {
        self.world.dir.path().join("Skyrim Special Edition")
    }
    fn found(&self) -> (Files, Vec<String>) {
        let (mut files, mut empty) = (Files::new(), Vec::new());
        walk(&self.root(), "", &mut files, &mut empty);
        (files, empty)
    }
    fn note_folders(&mut self, key: &str) {
        let ends = key.match_indices('/');
        self.folders
            .extend(ends.map(|(end, _)| key[..=end].to_owned()));
    }
    fn restart(&mut self) {
        self.world.store = Store::open(&self.world.dir.path().join("local.db")).unwrap();
        // This is about stops, not about power loss.
        let db = &self.world.store.0;
        db.pragma_update(None, "synchronous", "OFF").unwrap();
        self.load();
    }
    fn load(&mut self) {
        let view = self.world.store.execute(Action::Load).unwrap();
        let profiles = view.profiles.into_iter().map(|p| Target {
            id: p.id,
            revision: p.revision,
        });
        self.profiles = profiles.collect();
        self.profiles.sort_by_key(|p| p.id != "default");
    }

    fn import(&mut self, n: usize) {
        let name = format!("Mod{n}");
        let files = self.mods[n].files.iter();
        let files: Vec<_> = files
            .map(|(path, text)| (format!("Wrapper/{path}"), text))
            .collect();
        let files = files.iter().map(|(path, text)| (&**path, text.as_bytes()));
        let zip = self.world.zip(&name, &files.collect::<Vec<_>>());
        let details = World::details(&name, "1");
        let added = self.world.store.import_zip(&zip, details, |_| true);
        self.mods[n].id = Some(added.unwrap().variant_id);
        // A mod that was deleted comes back as another one, without the settings from before.
        self.kept.retain(|(_, of, _), _| *of != n);
        for old in self.placed.values_mut().filter(|old| old.of == n) {
            old.of = MODS;
        }
        for profile in 0..2 {
            let at = self.random.below(self.rows[profile].len() + 1);
            let on = self.random.chance(60);
            self.rows[profile].insert(at, (n, on));
            self.save(profile);
        }
    }
    fn save(&mut self, profile: usize) {
        let rows = self.rows[profile].iter().map(|(n, enabled)| Row {
            variant_id: self.mods[*n].id.clone().unwrap(),
            enabled: *enabled,
        });
        let action = Action::Save {
            target: self.profiles[profile].clone(),
            rows: rows.collect(),
            policy: None,
        };
        self.world.store.execute(action).unwrap();
        self.load();
    }

    /// One random thing. Returns whether everything has to be in order afterwards.
    fn step(&mut self) -> bool {
        let profile = self.random.below(2);
        let row = self.random.below(self.rows[profile].len().max(1));
        let any = !self.rows[profile].is_empty();
        let what = self.random.below(22);
        let said = match what {
            0..=4 if any => {
                self.rows[profile][row].1 ^= true;
                self.save(profile);
                format!("switch {:?} in {profile}", self.rows[profile][row])
            }
            5 if any => {
                let moved = self.rows[profile].remove(row);
                let to = self.random.below(self.rows[profile].len() + 1);
                self.rows[profile].insert(to, moved);
                self.save(profile);
                format!("move {moved:?} in {profile} to {to}")
            }
            6..=9 => self.edit(),
            10 => {
                self.restart();
                "restart".into()
            }
            11 | 12 => {
                let n = self.random.below(MODS);
                match self.mods[n].id.take() {
                    Some(id) => {
                        self.mods[n].id = Some(id.clone());
                        for profile in 0..2 {
                            self.rows[profile].retain(|(own, _)| *own != n);
                            self.save(profile);
                        }
                        self.world.store.remove_version(&id).unwrap();
                        self.mods[n].id = None;
                        format!("delete {n}")
                    }
                    None => {
                        self.import(n);
                        format!("import {n}")
                    }
                }
            }
            20 | 21 => self.back_up_or_restore(),
            13 | 14 if self.deployed.is_some() => return self.deploy(None),
            _ => return self.deploy(Some(profile)),
        };
        self.log.push(said);
        false
    }
    /// What is deployed and the settings that somebody changed stay as they are now, whatever the
    /// backup says. The files of a mod that was deleted since would be gone.
    fn back_up_or_restore(&mut self) -> String {
        let mods: Vec<_> = self.mods.iter().map(|one| one.id.clone()).collect();
        let catalogue = self.world.store.catalogue();
        if let Some((rows, _)) = self.backup.take_if(|(_, then)| *then == mods) {
            let newest = &backups::list(&catalogue)[0].name;
            backups::restore_next_time(&catalogue, newest).unwrap();
            self.restart();
            self.rows = rows;
            return "restore".into();
        }
        backups::make(&self.world.store.0, &catalogue, None).unwrap();
        self.backup = Some((self.rows.clone(), mods));
        "back up".into()
    }
    /// Something else than Atrium changes a file.
    fn edit(&mut self) -> String {
        let path = PATHS[self.random.below(PATHS.len())];
        let (key, file) = (path.to_lowercase(), self.root().join(path));
        let text = self.random.text(format!("edit {}", self.log.len()));
        let way = self.random.below(3);
        // The second one writes into the file, which can also be one of the library.
        if way != 1 && file.exists() {
            fs::remove_file(&file).unwrap();
        }
        if way == 0 {
            self.game.remove(&key);
            return format!("remove {path}");
        }
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, &text).unwrap();
        self.note_folders(&key);
        let said = format!("write {text} to {path} in way {way}");
        self.game.insert(key, text);
        said
    }

    /// Previews until there are no questions left, and answers them like the page does when
    /// somebody wants the files of the mods.
    fn plan(&mut self, next: Option<usize>) -> String {
        loop {
            let target = next.map(|next| self.profiles[next].clone());
            let plan = self.world.store.preview_deployment(target, |_| true);
            let plan = plan.unwrap();
            let Some(first) = plan.blockers.first() else {
                return plan.id;
            };
            let action = first.action.unwrap();
            let store = &mut self.world.store;
            let settled = store.resolve_deployment(&plan.id, None, action, |_| true);
            settled.unwrap();
            for issue in plan.blockers.iter().filter(|b| b.action == Some(action)) {
                let key = issue.path.to_lowercase();
                let now = self.game.get(&key).cloned();
                if action == Resolution::Keep {
                    let old = self.placed.remove(&key).unwrap();
                    self.released.insert(key, old.original);
                    continue;
                }
                let old = match self.released.remove(&key) {
                    Some(original) => Placed {
                        of: 0,
                        text: String::new(),
                        original,
                    },
                    None => self.placed.remove(&key).unwrap(),
                };
                // Without a backup of the original, only the changed file is left of it.
                let text = old.original.clone().unwrap_or_default();
                let digest = crate::unpack::hex(Sha256::new_with_prefix(text));
                let original = match preview::verified_backup(&self.world.store.1, &digest) {
                    true => old.original,
                    false => old.original_now(&now),
                };
                let text = now.unwrap_or_default();
                let of = old.of;
                self.placed.insert(key, Placed { of, text, original });
            }
        }
    }
    /// Deploys a profile or purges, and sometimes something fails or Atrium is killed.
    fn deploy(&mut self, next: Option<usize>) -> bool {
        let id = self.plan(next);
        let refused = self.random.chance(20);
        let refused = refused.then(|| WRITES[self.random.below(WRITES.len())]);
        let disturbed = self.random.chance(40);
        let (at, kill) = (self.random.below(120), self.random.chance(60));
        let mut count = 0;
        PROBE.set(Some(Box::new(move |_| {
            count += 1;
            match disturbed && count == at {
                true if kill => resume_unwind(Box::new("killed")),
                true => Err(io::Error::other("stopped")),
                false => Ok(()),
            }
        })));
        let store = &mut self.world.store;
        if let Some(write) = refused {
            let sql = "BEGIN SELECT RAISE(ABORT,'no space'); END";
            let sql = format!("CREATE TEMP TRIGGER refuse BEFORE {write} {sql}");
            store.0.execute_batch(&sql).unwrap();
        }
        let result = catch_unwind(AssertUnwindSafe(|| {
            store.apply_deployment(&id, |_| true).is_ok()
        }));
        PROBE.set(None);
        if result.is_err() {
            self.restart();
        }
        let sql = "SELECT operation IS ?1 FROM deployment";
        let store = &mut self.world.store;
        let done: bool = store.0.query_row(sql, [&id], |r| r.get(0)).unwrap();
        self.log.push(format!(
            "deploy {next:?}, refused {refused:?}, disturbed {disturbed} at {at}, kill {kill}, done {done}"
        ));
        assert_eq!(result.unwrap_or(done), done);
        if refused.is_some() {
            // Trying again does not help yet, but must not make it worse.
            if let Some(recovery) = store.deployment_state().unwrap().recovery {
                let _ = store.recover_deployment(&recovery.id, |_| true);
            }
            store
                .0
                .execute_batch("DROP TRIGGER IF EXISTS refuse")
                .unwrap();
        }
        if let Some(recovery) = store.deployment_state().unwrap().recovery {
            assert!(!done);
            store.recover_deployment(&recovery.id, |_| true).unwrap();
        }
        if done {
            self.expect(next);
        }
        done && !disturbed && refused.is_none()
    }
    /// What a deployment makes of everything. None is a purge.
    fn expect(&mut self, next: Option<usize>) {
        let mut originals = std::mem::take(&mut self.released);
        if next.is_none() {
            std::mem::swap(&mut originals, &mut self.released);
        }
        for (key, old) in std::mem::take(&mut self.placed) {
            let now = self.game.get(&key).cloned();
            if let Some(profile) = self.deployed.filter(|_| is_setting(&key)) {
                let own = (profile, old.of, key.clone());
                match &now {
                    None => drop(self.kept.remove(&own)),
                    Some(text) if *text == old.text && !self.kept.contains_key(&own) => (),
                    Some(text) => drop(self.kept.insert(own, text.clone())),
                }
            }
            originals.insert(key, old.original_now(&now));
        }
        let mut won = BTreeMap::new();
        for (n, _) in next
            .map_or(&vec![], |p| &self.rows[p])
            .iter()
            .filter(|r| r.1)
        {
            for (path, text) in &self.mods[*n].files {
                won.insert(path.to_lowercase(), (*n, text.clone()));
            }
        }
        for (key, (of, mut text)) in won {
            let there = || self.game.get(&key).cloned();
            let original = originals.remove(&key).unwrap_or_else(there);
            if is_setting(&key) {
                let own = (next.unwrap(), of, key.clone());
                match self.kept.get(&own) {
                    Some(kept) if *kept != text => text.clone_from(kept),
                    _ => drop(self.kept.remove(&own)),
                }
            }
            self.game.insert(key.clone(), text.clone());
            self.placed.insert(key, Placed { of, text, original });
        }
        for (key, original) in originals {
            match original {
                Some(text) => drop(self.game.insert(key, text)),
                None => drop(self.game.remove(&key)),
            }
        }
        self.deployed = next;
    }

    fn check(&mut self, in_order: bool) {
        let (mut files, mut empty) = self.found();
        // What a stop left there goes with the next files that move.
        files.retain(|key, _| !key.starts_with(STAGE));
        assert_eq!(files, self.game);
        if !in_order {
            return;
        }
        empty.retain(|folder| !self.folders.contains(folder));
        assert_eq!(empty, [""; 0]);
        let state = self.world.store.deployment_state().unwrap();
        assert_eq!(state.managed, self.placed.len());
        // Nobody tells the user that anything is wrong. The library can still have what was written
        // through a link, which is repaired once a deployment needs that file.
        let damaged = self.world.store.verify(|_| true).unwrap().damaged;
        let mut damaged = damaged.iter().filter(|damage| damage.place != "blobs");
        assert!(damaged.next().is_none());
        // This works with the same files at the next idle moment.
        let _ = self.world.store.tidy_folders(&mut Tidy::default()).unwrap();
    }
}
impl Placed {
    /// If nothing was replaced, what is there now is the original.
    fn original_now(&self, now: &Option<String>) -> Option<String> {
        match self.original.as_ref() == Some(&self.text) {
            true => now.clone(),
            false => self.original.clone(),
        }
    }
}

#[test]
fn random_steps_leave_the_game_as_expected() {
    SKIP_FLUSH.set(true);
    let number = |name, other| env::var(name).map_or(other, |text| text.parse().unwrap());
    let first = number("SEED", 1);
    for seed in first..first + number("SEEDS", 1) {
        let mut lab = Lab::new(seed);
        for _ in 0..STEPS {
            let checked = catch_unwind(AssertUnwindSafe(|| {
                let in_order = lab.step();
                lab.check(in_order);
            }));
            assert!(checked.is_ok(), "Seed {seed}: {:#?}", lab.log);
        }
    }
}
