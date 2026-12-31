//! Changes made-up mods in `Mods` at random, while they are deployed, deleted, repaired and decided
//! about. What the user wrote has to stay somewhere until they replace it or do not want it.
//!
//! `SEED=100 SEEDS=50 cargo test -p atrium-storage random_changes` tries other steps.
use super::{
    tests::{age, edit, finish, keep, lose_archive, read},
    *,
};
use crate::{
    deployment::{random_tests::Random, Resolution},
    journal::probe::SKIP_FLUSH,
    plugins::tests::World,
    read_rows, Action, Row,
};
use std::{
    env,
    panic::{catch_unwind, AssertUnwindSafe},
};

const STEPS: usize = 40;
const PATHS: [&str; 5] = [
    "a.dds",
    "Deep/b.dds",
    "c.txt",
    "SKSE/Plugins/d.ini",
    "e.dds",
];

struct Lab {
    world: World,
    random: Random,
    tidy: Tidy,
    data: PathBuf,
    /// The versions of mods that are there.
    mods: Vec<String>,
    /// What the user wrote and still wants.
    wanted: BTreeSet<String>,
    count: usize,
    log: Vec<String>,
}

fn walk(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        match entry.path().is_dir() {
            true => walk(&entry.path(), files),
            false => files.push(entry.path()),
        }
    }
}

impl Lab {
    fn new(seed: u64) -> Self {
        let mut world = World::new();
        let data = world.dir.path().canonicalize().unwrap().join("Data");
        fs::create_dir(&data).unwrap();
        fs::write(data.join("a.dds"), "of the game").unwrap();
        world.store.choose_target(&data).unwrap();
        let mut lab = Self {
            world,
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            tidy: Tidy::default(),
            data,
            mods: Vec::new(),
            wanted: BTreeSet::new(),
            count: 0,
            log: Vec::new(),
        };
        for _ in 0..3 {
            lab.import();
        }
        lab
    }
    fn import(&mut self) {
        self.count += 1;
        let n = self.count;
        let mut files = vec![(format!("own {n}.dds"), format!("own {n}"))];
        for path in PATHS {
            if self.random.chance(60) {
                let same = self.random.chance(40);
                let text = if same {
                    "same".into()
                } else {
                    format!("mod {n} {path}")
                };
                files.push((path.to_owned(), text));
            }
        }
        let files: Vec<_> = files
            .iter()
            .map(|(path, text)| (&**path, text.as_bytes()))
            .collect();
        let name = format!("Mod {n}");
        let zip = self.world.zip(&name, &files);
        let details = World::details(&name, "1");
        let added = self.world.store.import_zip(&zip, details, |_| true);
        let id = added.unwrap().variant_id;
        self.save(|rows| {
            rows.push(Row {
                variant_id: id.clone(),
                enabled: true,
            })
        });
        if self.random.chance(20) {
            lose_archive(&self.world, &id);
        }
        age(&self.world);
        self.mods.push(id);
    }
    fn save(&mut self, change: impl FnOnce(&mut Vec<Row>)) {
        let mut rows = read_rows(&self.world.store.0, "default").unwrap();
        change(&mut rows);
        let action = Action::Save {
            target: self.target(),
            rows,
            policy: None,
        };
        self.world.store.execute(action).unwrap();
    }
    fn folder(&self, id: &str) -> Option<PathBuf> {
        let names = Names::read(&self.world.store.1);
        Some(self.world.store.1.join(MODS).join(names.mods.get(id)?))
    }
    /// Everything that is in the library or in the game now.
    fn texts(&self) -> BTreeSet<String> {
        let mut files = Vec::new();
        for folder in [MODS, "blobs", "backups"] {
            walk(&self.world.store.1.join(folder), &mut files);
        }
        walk(&self.data, &mut files);
        files
            .iter()
            .filter_map(|file| fs::read_to_string(file).ok())
            .collect()
    }
    fn versions(&self) -> Vec<String> {
        self.world
            .store
            .listed()
            .unwrap()
            .into_iter()
            .map(|one| one.id)
            .collect()
    }

    fn change(&mut self) -> String {
        let all = self.versions();
        let id = &all[self.random.below(all.len())];
        let Some(folder) = self.folder(id) else {
            return "nothing".into();
        };
        let mut files = Vec::new();
        walk(&folder, &mut files);
        files.sort();
        if files.is_empty() {
            return "nothing".into();
        }
        let file = files[self.random.below(files.len())].clone();
        let old = read(&file);
        let in_place = self.random.chance(50);
        if in_place && fs::metadata(&file).unwrap().permissions().readonly() {
            return "read-only".into();
        }
        self.count += 1;
        let text = format!("user {}", self.count);
        if self.random.chance(15) {
            fs::remove_file(&file).unwrap();
            self.wanted.remove(&old);
            return format!("delete {file:?}");
        }
        edit(&file, &text, in_place);
        self.wanted.remove(&old);
        self.wanted.insert(text.clone());
        format!("{text} in {file:?}, in place {in_place}")
    }
    fn target(&self) -> Target {
        keep(&self.world, "").target
    }
    fn deploy(&mut self, purge: bool) -> String {
        let target = (!purge).then(|| self.target());
        let stop = self.random.chance(20).then(|| self.random.below(40));
        let mut said = format!("deploy, purge {purge}, stop {stop:?}");
        loop {
            let store = &mut self.world.store;
            let plan = store.preview_deployment(target.clone(), |_| true).unwrap();
            let Some(issue) = plan.blockers.first() else {
                let mut left = stop.unwrap_or(usize::MAX);
                let go_on = |_: _| {
                    left = left.saturating_sub(1);
                    left > 0
                };
                let done = store.apply_deployment(&plan.id, go_on).is_ok();
                let state = store.deployment_state().unwrap();
                assert!(state.recovery.is_none());
                assert!(done || stop.is_some());
                return said;
            };
            let Some(action) = issue.action else {
                // A file that nothing can repair. The page asks to install the mod again.
                return format!("{said}, blocked by {} {}", issue.code, issue.path);
            };
            let _ =
                std::fmt::Write::write_fmt(&mut said, format_args!(", {action:?} {}", issue.path));
            if action != Resolution::Keep {
                for issue in plan.blockers.iter().filter(|b| b.action == Some(action)) {
                    if let Ok(text) = fs::read_to_string(self.data.join(&issue.path)) {
                        self.wanted.remove(&text);
                    }
                }
            }
            store
                .resolve_deployment(&plan.id, None, action, |_| true)
                .unwrap();
        }
    }
    fn remove(&mut self) -> String {
        if self.mods.len() < 2 {
            self.import();
            return "import".into();
        }
        let at = self.random.below(self.mods.len());
        let id = self.mods.swap_remove(at);
        self.save(|rows| rows.retain(|row| row.variant_id != id));
        self.world.store.remove_version(&id).unwrap();
        format!("remove {id}")
    }
    /// The user decides about some of the changed files.
    fn settle(&mut self) -> String {
        let all: Vec<_> = self.tidy.edited().into_iter().cloned().collect();
        let some: Vec<_> = all.into_iter().filter(|_| self.random.chance(70)).collect();
        if some.is_empty() {
            return "nothing to decide".into();
        }
        self.count += 1;
        let keep = self
            .random
            .chance(50)
            .then(|| keep(&self.world, &format!("Kept {}", self.count)));
        let mut texts = Vec::new();
        for file in &some {
            let folder = self.folder(&file.variant_id);
            texts.push(folder.and_then(|f| fs::read_to_string(f.join(&file.path)).ok()));
        }
        let left = self
            .world
            .store
            .settle_edited(&some, keep.as_ref(), &mut |_| true)
            .unwrap();
        if keep.is_none() {
            for (file, text) in some.iter().zip(&texts) {
                if !left.contains(file) {
                    text.as_ref().map(|text| self.wanted.remove(text));
                }
            }
        }
        format!(
            "decide {some:?} {texts:?}, keep {}, left {left:?}",
            keep.is_some()
        )
    }

    fn step(&mut self) {
        let said = match self.random.below(14) {
            0..=4 => self.change(),
            5 => self.deploy(false),
            6 => self.deploy(true),
            7 => {
                let ready = self.world.store.tidy_folders(&mut self.tidy);
                format!("tidy {}", ready.unwrap())
            }
            8 => {
                self.tidy = Tidy::default();
                "restart".into()
            }
            9 => {
                self.import();
                "import".into()
            }
            10 => self.remove(),
            11 | 12 => self.settle(),
            _ => {
                let request = crate::Inspect {
                    target: self.target(),
                    draft: None,
                };
                self.world.store.inspect(request, None).unwrap();
                "inspect".into()
            }
        };
        self.log.push(said);
        let texts = self.texts();
        let lost: Vec<_> = self.wanted.difference(&texts).collect();
        assert!(lost.is_empty(), "lost {lost:?}");
    }
    /// The user decides about everything that Atrium asks. Then all is as it should be.
    fn settle_all(&mut self) {
        for _ in 0..20 {
            self.tidy = Tidy::default();
            finish(&self.world, &mut self.tidy);
            if self.tidy.edited().is_empty() {
                break;
            }
            let said = self.settle();
            self.log.push(said);
        }
        assert!(self.tidy.edited().is_empty());
        let store = &self.world.store;
        let sql = "SELECT variant_id,display_path,digest FROM variant_files";
        let mut find = store.0.prepare(sql).unwrap();
        let rows = find
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap();
        for row in rows {
            let (id, path, digest): (String, String, String) = row.unwrap();
            let name = self.folder(&id).unwrap().join(&path);
            let blob = library::object(&store.1, &digest, false).unwrap();
            assert_eq!(preview::digest(&name), Some(digest.clone()), "{name:?}");
            assert_eq!(preview::digest(&blob), Some(digest), "{blob:?}");
        }
    }
}

#[test]
fn random_changes_in_the_folders_are_never_lost() {
    SKIP_FLUSH.set(true);
    let number = |name, other| env::var(name).map_or(other, |text| text.parse().unwrap());
    let first = number("SEED", 1);
    for seed in first..first + number("SEEDS", 1) {
        let mut lab = Lab::new(seed);
        let checked = catch_unwind(AssertUnwindSafe(|| {
            finish(&lab.world, &mut lab.tidy);
            for _ in 0..STEPS {
                lab.step();
            }
            lab.settle_all();
            lab.deploy(false);
            lab.deploy(true);
        }));
        assert!(checked.is_ok(), "Seed {seed}: {:#?}", lab.log);
    }
}
