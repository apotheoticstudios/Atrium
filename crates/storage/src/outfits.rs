//! Clothing in the shape of the body, which the program `atrium-outfits` builds with the BodySlide
//! of the profile. It is not a part of Atrium. Without it, the page for that is not there.
use crate::{
    check,
    helper::Helper,
    library,
    path_key::{fold, plain_path},
    preview::{data_path, Winners},
    priority,
    profile_data::{self, Group},
    read_rows,
    runs::{is_clutter, made_from, Gathered, Made},
    unpack, update, Failure, Progress, Result, Row, Store, Target,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(crate) const PROGRAM: Helper = Helper {
    file: "atrium-outfits",
    called: "The outfit builder",
    code: "OUTFITS",
};
const MISSING: Failure = Failure::new(
    "NO_OUTFITS_PROGRAM",
    "The program that builds outfits is not beside Atrium.",
);
const NO_SETS: Failure = Failure::new(
    "NO_SETS",
    "No mod of this profile has files for BodySlide, so there is nothing to build. Install BodySlide and a body, such as CBBE 3BA for women or HIMBO for men.",
);
const NO_BODYSLIDE: Failure = Failure::new(
    "NO_BODYSLIDE",
    "Building needs the mod “BodySlide and Outfit Studio”. Install it or enable it in this profile, press Deploy, then build again.",
);
const NOT_CONFIRMED: Failure = Failure::new(
    "STALE_TOOL",
    "BodySlide only starts after you confirm it, and if it is still the same one. Try again.",
);
/// Usually it takes a second, but a slow drive with thousands of outfits needs more.
const PATIENCE: Duration = Duration::from_secs(120);
/// It is done, or it could not build everything.
const FINE: [i32; 2] = [0, 2];
pub(crate) const SUBJECT: &str = "Outfits";
/// What the user decided, and what the clothing tool wants to know, in the mod with the outfits.
pub(crate) const LIST: &str = "Atrium outfits.json";
/// The program notes here what it built from what.
const RECORD: &str = "atrium build.txt";
/// How many outfits a build has finished, and of how many, such as `137 412`.
const PROGRESS: &str = "Atrium progress.txt";
/// How often that is read.
const LOOK: Duration = Duration::from_millis(250);
/// Files for BodySlide that say which mod something is from.
const NAMED: [&str; 2] = [
    "calientetools/bodyslide/slidersets/",
    "calientetools/bodyslide/sliderpresets/",
];
/// The version that Atrium made of the last build. A new build takes it away first.
const KEPT: &str = "Atrium mod.txt";

/// What the user decided. Old answers can name what is not there any more.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Answers {
    bodies: Vec<String>,
    presets: Vec<String>,
    /// Which one to build where several outfits make the same mesh.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    sets: Vec<String>,
    /// Which versions all other outfits have, such as `physics` or `no-physics`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    prefer: Vec<String>,
    /// Meshes that stay as their mod made them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    leave: Vec<String>,
}

impl Answers {
    /// Those in the list of a profile. A damaged one has none, so that the program chooses.
    pub(crate) fn saved(list: &[u8]) -> Self {
        let mut all: Map<_, _> = serde_json::from_slice(list).unwrap_or_default();
        all.retain(|key, _| ["bodies", "presets", "sets", "prefer", "leave"].contains(&&**key));
        serde_json::from_value(all.into()).unwrap_or_default()
    }
    /// The list for the mod with the outfits.
    pub(crate) fn list(&self, all: &Outfits) -> String {
        let mut list = json!(self);
        // The page gets more about each of them, but the clothing tool only reads these two.
        let without = all.without.iter();
        list["without"] = without
            .map(|one| json!({ "mesh": one.mesh, "sets": one.sets }))
            .collect();
        list["noFiles"] = json!(all.no_files.as_deref().unwrap_or_default());
        list.to_string()
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outfits {
    /// A build would change something.
    pub needed: bool,
    /// Meshes that only have files for other bodies.
    without: Vec<Without>,
    /// Meshes that the user does not want to be built.
    #[serde(default)]
    left: Vec<Without>,
    /// Meshes that have none for BodySlide at all, if there was a build already.
    no_files: Option<Vec<String>>,
    /// The mods that these meshes are from.
    #[serde(default)]
    mods: BTreeMap<String, String>,
    /// The answers that the profile has already, such as after somebody copied it.
    #[serde(default)]
    saved: Option<Answers>,
    /// Only the page needs to know these.
    #[serde(flatten)]
    rest: Map<String, Value>,
}
impl Outfits {
    /// How many are new or not as they were.
    pub(crate) fn changed(&self) -> u64 {
        let builds = self.rest.get("builds").and_then(Value::as_array);
        let changed = |build: &Value| build["changed"].as_u64();
        builds.into_iter().flatten().filter_map(changed).sum()
    }
    /// How many BodySlide could not build.
    pub(crate) fn failed(&self) -> usize {
        let failed = self.rest.get("failed").and_then(Value::as_array);
        failed.map_or(0, Vec::len)
    }
}
#[derive(Debug, Deserialize, Serialize)]
struct Without {
    mesh: String,
    sets: Vec<String>,
    /// Only the page needs to know these.
    #[serde(flatten)]
    rest: Map<String, Value>,
}

/// The mod with everything that a program made.
#[derive(Debug, Serialize)]
pub struct Kept {
    pub name: String,
    pub made: Made,
    /// The version in the profile, also if nothing is left to be in it.
    pub id: Option<String>,
}
impl Kept {
    /// The version that the profile has now, unless nothing was made.
    pub(crate) fn on(&self) -> Option<&str> {
        self.id.as_deref().filter(|_| self.made != Made::Nothing)
    }
}

impl Store {
    /// What can be built for the deployed profile, and whether that is needed.
    pub(crate) fn outfits(
        &self,
        program: Option<PathBuf>,
        target: &Target,
        answers: &Answers,
    ) -> Result<Outfits> {
        let ready = self.ready_outfits(program, target, false)?;
        let mut command = ready.command("plan", answers)?;
        let answer = PROGRAM.ask(&mut command, &FINE, &ready.data, PATIENCE)?;
        let mut all = ready.read(&answer)?;
        // A build that is not in the profile, or another version of it, does not count.
        let kept = fs::read_to_string(ready.output.join(KEPT)).ok();
        let built = ready.output.join(RECORD).exists();
        if built && kept.as_deref() != Some(ready.on.as_deref().unwrap_or_default()) {
            all.needed = true;
        }
        let list = self.list_of(&target.id, &update::OWN[0])?;
        all.saved = list.map(|list| Answers::saved(&list.text));
        Ok(all)
    }

    /// The BodySlide of the profile, which a build starts. It is from a mod, so the desktop asks the
    /// user first, as for every tool.
    pub(crate) fn outfits_start(&self, target: &Target) -> Result<PathBuf> {
        check(&self.0, target)?;
        let data = plain(&self.deployed_data(&target.id, true)?);
        let folder = data.join("CalienteTools").join("BodySlide");
        // Only up to 5.x there was one for 64 bits beside it. It can be left from then.
        let own = ["BodySlide.exe", "BodySlide x64.exe"].map(|name| folder.join(name));
        let own = own.into_iter().find(|program| program.is_file());
        own.ok_or(NO_BODYSLIDE)
    }

    /// Lets BodySlide build what has changed, if it is the one that the user confirmed. This can take minutes, so it holds nothing back but
    /// a deployment, which the caller has to do. Closing Atrium stops it.
    pub(crate) fn build_outfits(
        &self,
        program: Option<PathBuf>,
        confirmed: Option<&Path>,
        target: &Target,
        answers: &Answers,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Outfits> {
        check(&self.0, target)?;
        let reads = self.sees(&target.id, &update::OWN[0])?;
        let ready = self.ready_outfits(program, target, true)?;
        let bodyslide = self.outfits_start(target)?;
        if confirmed != Some(&bodyslide) {
            return Err(NOT_CONFIRMED);
        }
        match fs::remove_file(ready.output.join(KEPT)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => (),
        }
        let mut command = ready.command("build", answers)?;
        command.arg("--bodyslide").arg(bodyslide);
        command.arg("--until-closed").stdin(Stdio::piped());
        let file = ready.output.join(PROGRESS);
        let (mut now, mut next) = ((0, 0), Instant::now());
        let answer = PROGRAM.run(&mut command, &FINE, &ready.data, || {
            if Instant::now() >= next {
                next = Instant::now() + LOOK;
                now = how_far(&file).unwrap_or(now);
            }
            unpack::report(progress, "Building outfits", now.0, now.1)
        })?;
        let all = ready.read(&answer)?;
        let reads = reads.unwrap_or_default();
        self.note_outfits(target, &answers.list(&all), &reads)?;
        Ok(all)
    }

    /// Says what the next `keep_outfits` is made of.
    pub(crate) fn note_outfits(&self, target: &Target, list: &str, reads: &str) -> Result<()> {
        fs::write(self.outfits_folder(target)?.join(LIST), list)?;
        self.saw(&target.id, &update::OWN[0], Some(reads), None)
    }

    /// Makes a mod of everything that was built and turns it on in the profile, in place of the
    /// last one. Also if nothing had to be built, so that the answers of the user stay.
    pub(crate) fn keep_outfits(
        &mut self,
        target: &Target,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Kept> {
        let _guard = library::wait(&self.1, &mut progress)?;
        let folder = self.outfits_folder(target)?;
        let list = atrium_scan::list(&folder, |_| false, |_| true);
        let list = list.map_err(|failure| Failure {
            code: failure.code,
            message: failure.message,
        })?;
        let mut files = BTreeMap::new();
        for (inside, entries) in &list.folders {
            // Notes of the program and of Atrium are not in a folder.
            let own = |name: &str| !inside.is_empty() || name == LIST;
            for entry in entries.iter().filter(|e| !e.link && own(&e.name)) {
                let file = format!("{inside}/{}", entry.name);
                let file = file.trim_start_matches('/').to_owned();
                if let Some((path, key)) = data_path(&file).filter(|(_, key)| !is_clutter(key)) {
                    files.insert(key, (path, folder.join(&file), file, false));
                }
            }
        }
        let kept = self.keep_files(target, SUBJECT, files, &mut progress)?;
        fs::write(folder.join(KEPT), kept.on().unwrap_or_default())?;
        let sql = "UPDATE seen SET variant_id=?3 WHERE profile_id=?1 AND kind=?2";
        let args = params![target.id, update::OWN[0].kind, kept.on()];
        self.0.execute(sql, args)?;
        Ok(kept)
    }

    /// Makes a mod of these files, by their keys, and turns it on in the profile, in place of the
    /// last one with this subject. For callers that hold the library lock.
    pub(crate) fn keep_files(
        &mut self,
        target: &Target,
        subject: &str,
        files: BTreeMap<String, (String, PathBuf, String, bool)>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Kept> {
        let before = read_rows(&self.0, &target.id)?;
        let last = self.last_made(&before, subject)?;
        let mut kept = Kept {
            name: last
                .as_ref()
                .map_or(format!("{subject} Output"), |(name, _)| name.clone()),
            made: Made::Nothing,
            id: last.as_ref().map(|(_, row)| row.variant_id.clone()),
        };
        if !files.is_empty() {
            let from = Gathered {
                name: kept.name.clone(),
                filename: made_from(subject),
                time: crate::events::now(),
                asked: false,
                game: false,
            };
            let done = self.make_version(from, files, Some(target), progress)?;
            kept.made = match last {
                _ if read_rows(&self.0, &target.id)? == before => Made::Same,
                Some(_) => Made::Updated,
                None => Made::Added,
            };
            if kept.made != Made::Same {
                let details = json!({ "variantId": done.variant_id });
                self.2.add("capture", &kept.name, Some(target), details);
            }
            kept.id = Some(done.variant_id);
        }
        Ok(kept)
    }

    /// The program builds only what has changed since the last time, so this stays.
    fn outfits_folder(&self, target: &Target) -> Result<PathBuf> {
        let folder = profile_data::folder(&self.1, &target.id, Group::Output)?;
        let folder = folder.join("outfits_output");
        profile_data::ensure(&folder)?;
        Ok(plain(&folder))
    }

    fn ready_outfits(
        &self,
        program: Option<PathBuf>,
        target: &Target,
        change: bool,
    ) -> Result<Ready> {
        let program = program.ok_or(MISSING)?;
        let data = plain(&self.deployed_data(&target.id, change)?);
        if !data.join("CalienteTools/BodySlide/SliderSets").is_dir() {
            return Err(NO_SETS);
        }
        let mut rows = read_rows(&self.0, &target.id)?;
        let last = self.last_made(&rows, SUBJECT)?;
        let on = last.map(|(_, row)| row).filter(|row| row.enabled);
        let on = on.map(|Row { variant_id, .. }| variant_id);
        // PGPatcher patched the last build, so its meshes are none of a mod either.
        let patched = self.output_of(&target.id, "pgpatcher")?;
        let ours = [on.clone(), patched.map(|(id, _)| id)];
        for row in &mut rows {
            row.enabled &= !ours.iter().flatten().any(|id| *id == row.variant_id);
        }
        let policy = priority::read(&self.0, &target.id)?;
        let order = priority::resolve(&self.0, &rows, &policy.rules)?;
        let winners = Winners::read(&self.0, &self.1, &order.order, &policy)?;
        // Data has the meshes of the last build where the program looks for those of the mods.
        let below: HashMap<_, _> = winners.files().map(|(key, p)| (key, &p.digest)).collect();
        let mut list = String::new();
        if let Some(on) = &on {
            let blobs = plain(&self.1.join("blobs"));
            let sql = "SELECT path_key FROM variant_files WHERE variant_id=?1 ORDER BY path_key";
            let mut find = self.0.prepare(sql)?;
            let keys = find.query_map([on], |r| r.get::<_, String>(0))?;
            for key in keys {
                let key = key?;
                let file = below.get(key.as_str()).map(|digest| blobs.join(digest));
                let file = file.unwrap_or_default();
                let _ = writeln!(list, "{key}\t{}", file.display());
            }
        }
        let beneath = tempfile::NamedTempFile::new()?.into_temp_path();
        fs::write(&beneath, list)?;
        let place = |id: &String| order.order.iter().position(|row| row.variant_id == *id);
        let named = winners.files();
        let named = named.filter(|(key, _)| NAMED.iter().any(|folder| key.starts_with(folder)));
        let named = named.map(|(key, file)| (place(&file.variant_id), key.to_owned()));
        let mut named: Vec<_> = named.collect();
        named.sort();
        let owners = winners.owners();
        let mut list = String::new();
        for (_, key) in named {
            let owner = owners[&key].replace(char::is_control, " ");
            let _ = writeln!(list, "{key}\t{owner}");
        }
        let mods = tempfile::NamedTempFile::new()?.into_temp_path();
        fs::write(&mods, list)?;
        let answers = tempfile::NamedTempFile::new()?.into_temp_path();
        Ok(Ready {
            program,
            data,
            output: self.outfits_folder(target)?,
            on,
            beneath,
            mods,
            answers,
            owners,
        })
    }
}

/// Everything that the program needs to know.
struct Ready {
    program: PathBuf,
    data: PathBuf,
    output: PathBuf,
    /// The version of the last build that the profile has on.
    on: Option<String>,
    beneath: tempfile::TempPath,
    /// The mods of the outfits and presets for BodySlide. The last one wins.
    mods: tempfile::TempPath,
    /// What the user decided about single outfits. A command on Windows only has room for some.
    answers: tempfile::TempPath,
    /// The mod of each file, without the last build.
    owners: HashMap<String, String>,
}
impl Ready {
    fn command(&self, what: &str, answers: &Answers) -> Result<Command> {
        let mut command = Command::new(&self.program);
        command.arg(what).arg(&self.data).arg(&self.output);
        command.arg("--json").arg("--beneath").arg(&self.beneath);
        command.arg("--mods").arg(&self.mods);
        for body in &answers.bodies {
            command.args(["--body", body]);
        }
        for preset in &answers.presets {
            command.args(["--preset", preset]);
        }
        for kind in &answers.prefer {
            command.args(["--prefer", kind]);
        }
        let sets = answers.sets.iter().map(|set| ("set", set));
        let mut list = String::new();
        for (what, name) in sets.chain(answers.leave.iter().map(|mesh| ("leave", mesh))) {
            let _ = writeln!(list, "{what}\t{}", name.replace(char::is_control, " "));
        }
        if !list.is_empty() {
            fs::write(&self.answers, list)?;
            command.arg("--answers").arg(&self.answers);
        }
        Ok(command)
    }

    fn read(&self, answer: &[u8]) -> Result<Outfits> {
        let mut all: Outfits = PROGRAM.parse(answer)?;
        let without = all.without.iter().chain(&all.left).map(|one| &one.mesh);
        for mesh in without.chain(all.no_files.iter().flatten()) {
            let ends = ["_1.nif", ".nif", "_0.nif"];
            let mut keys = ends.iter().map(|end| fold(&format!("{mesh}{end}")));
            if let Some(owner) = keys.find_map(|key| self.owners.get(&key)) {
                all.mods.insert(mesh.clone(), owner.clone());
            }
        }
        Ok(all)
    }
}

fn how_far(file: &Path) -> Option<(u64, u64)> {
    let text = fs::read_to_string(file).ok()?;
    let (done, all) = text.split_once(' ')?;
    Some((done.parse().ok()?, all.parse().ok()?))
}

/// BodySlide does not know the long form of a path on Windows.
fn plain(path: &Path) -> PathBuf {
    plain_path(&path.to_string_lossy()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{plugins::tests::World, Action};

    const IRON: &str = "meshes/iron/robe_1.nif";
    const SILK: &str = "meshes/silk/robe_1.nif";
    const SETS: &str = "CalienteTools/BodySlide/SliderSets";
    const BODYSLIDE: &str = "CalienteTools/BodySlide/BodySlide x64.exe";

    fn stand_in() -> Option<PathBuf> {
        crate::helper::stand_in("atrium-outfits")
    }
    fn deploy(world: &mut World) {
        let target = Some(world.target());
        let plan = world.store.preview_deployment(target, |_| true).unwrap();
        assert_eq!(plan.blockers.len(), 0, "{:?}", plan.blockers);
        world.store.apply_deployment(&plan.id, |_| true).unwrap();
    }
    fn data(world: &World) -> PathBuf {
        world.dir.path().join("Skyrim Special Edition/Data")
    }
    /// Two mods with clothing. Only one of them has files for BodySlide, for both.
    fn world() -> World {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        world.store.choose_game().unwrap();
        world.add("Iron", &[(IRON, b"iron")]);
        let sets = [("iron.osp", IRON), ("silk.osp", SILK)];
        let sets = sets.map(|(name, mesh)| (format!("{SETS}/{name}"), mesh.as_bytes()));
        let sets = sets.each_ref().map(|(name, mesh)| (&**name, *mesh));
        let own: [(&str, &[u8]); 2] = [(SILK, b"silk"), (BODYSLIDE, b"made up")];
        world.add("Shapes", &[&sets[..], &own].concat());
        deploy(&mut world);
        world
    }
    fn answers(presets: &[&str]) -> Answers {
        Answers {
            bodies: vec!["3BA".into()],
            presets: presets.iter().map(|name| format!("3BA={name}")).collect(),
            ..Answers::default()
        }
    }
    fn ask(world: &World, presets: &[&str]) -> Result<Value> {
        let all = world
            .store
            .outfits(stand_in(), &world.target(), &answers(presets));
        Ok(json!(all?))
    }
    fn build(world: &World, presets: &[&str]) -> Result<Value> {
        let target = world.target();
        let bodyslide = world.store.outfits_start(&target)?;
        let (yes, answers) = (Some(&*bodyslide), answers(presets));
        let store = &world.store;
        let all = store.build_outfits(stand_in(), yes, &target, &answers, &mut |_| true);
        Ok(json!(all?))
    }
    fn keep(world: &mut World) -> Kept {
        let target = world.target();
        let kept = world.store.keep_outfits(&target, |_| true).unwrap();
        if matches!(kept.made, Made::Added | Made::Updated) {
            world.rows = read_rows(&world.store.0, &target.id).unwrap();
            world.saved();
        }
        kept
    }
    fn read(world: &World, file: &str) -> String {
        fs::read_to_string(data(world).join(file)).unwrap()
    }

    #[test]
    fn what_was_built_is_a_mod_that_wins() {
        let mut world = world();
        let first = ask(&world, &["Mine"]).unwrap();
        assert_eq!(first["needed"], true);
        assert_eq!(
            first["answers"],
            json!(["--body", "3BA", "--preset", "3BA=Mine"])
        );
        assert_eq!(first["beneath"], "");
        assert_eq!(build(&world, &["Mine"]).unwrap()["needed"], false);
        // The build alone changes nothing in the profile.
        assert_eq!(ask(&world, &["Mine"]).unwrap()["needed"], true);
        let kept = keep(&mut world);
        assert_eq!((&*kept.name, kept.made), ("Outfits Output", Made::Added));
        assert_eq!(ask(&world, &["Mine"]).unwrap()["needed"], false);
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "Mine: iron");
        assert_eq!(read(&world, SILK), "Mine: silk");
        assert!(!data(&world).join("Atrium build.txt").exists());

        // Now Data has the meshes of the build, but the program learns what is below them.
        let again = ask(&world, &["Mine"]).unwrap();
        assert_eq!(again["needed"], false);
        let below: Vec<_> = again["beneath"].as_str().unwrap().lines().collect();
        // The list of the builder is there too, and no mod has one.
        assert_eq!((below.len(), below[0]), (3, "atrium outfits.json\t"));
        for (line, (mesh, text)) in below[1..].iter().zip([(IRON, "iron"), (SILK, "silk")]) {
            let (key, file) = line.split_once('\t').unwrap();
            assert_eq!((key, &*fs::read_to_string(file).unwrap()), (mesh, text));
        }
        // A build that changes nothing makes no other version.
        build(&world, &["Mine"]).unwrap();
        assert_eq!(keep(&mut world).made, Made::Same);

        assert_eq!(ask(&world, &["Other"]).unwrap()["needed"], true);
        build(&world, &["Other"]).unwrap();
        assert_eq!(keep(&mut world).made, Made::Updated);
        assert_eq!(world.rows.len(), 3);
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "Other: iron");

        // Whoever turns it off can have it back.
        world.rows.last_mut().unwrap().enabled = false;
        world.save();
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "iron");
        assert_eq!(ask(&world, &["Other"]).unwrap()["needed"], true);
        build(&world, &["Other"]).unwrap();
        assert_eq!(keep(&mut world).made, Made::Updated);
        assert_eq!(ask(&world, &["Other"]).unwrap()["needed"], false);
    }

    #[test]
    fn they_win_over_what_bodyslide_wrote_later() {
        let mut world = world();
        build(&world, &["Mine"]).unwrap();
        keep(&mut world);
        let mesh = world.dir.path().join("by hand.nif");
        fs::write(&mesh, "by hand").unwrap();
        let file = |key: &str| {
            let file = (key.to_owned(), mesh.clone(), key.to_owned(), false);
            (key.to_owned(), file)
        };
        let files = [file(IRON), file("meshes/only by hand.nif")].into();
        let target = world.target();
        let kept = world
            .store
            .keep_files(&target, "BodySlide x64", files, &mut |_| true);
        assert_eq!(kept.unwrap().made, Made::Added);
        world.rows = read_rows(&world.store.0, &target.id).unwrap();
        world.saved();
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "Mine: iron");
        assert_eq!(read(&world, "meshes/only by hand.nif"), "by hand");
    }

    #[test]
    fn pgpatcher_wins_until_the_next_build_and_is_no_mod_for_it() {
        let mut world = world();
        build(&world, &["Mine"]).unwrap();
        keep(&mut world);
        let mesh = world.dir.path().join("patched.nif");
        fs::write(&mesh, "patched").unwrap();
        let file = (IRON.to_owned(), mesh, IRON.to_owned(), false);
        let files = [(IRON.to_owned(), file)].into();
        let target = world.target();
        let kept = world
            .store
            .keep_files(&target, "PGPatcher", files, &mut |_| true);
        assert_eq!(kept.unwrap().made, Made::Added);
        world.rows = read_rows(&world.store.0, &target.id).unwrap();
        world.saved();
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "patched");
        let again = ask(&world, &["Mine"]).unwrap();
        assert_eq!(again["needed"], false);
        let mut below = again["beneath"].as_str().unwrap().lines();
        let mesh = below.find_map(|line| line.strip_prefix(IRON)).unwrap();
        assert_eq!(fs::read_to_string(mesh.trim()).unwrap(), "iron");

        build(&world, &["Other"]).unwrap();
        keep(&mut world);
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "Other: iron");
    }

    #[test]
    fn a_build_without_outfits_still_keeps_the_answers() {
        let mut world = world();
        build(&world, &["Mine"]).unwrap();
        keep(&mut world);
        deploy(&mut world);
        for name in ["iron.osp", "silk.osp"] {
            fs::write(data(&world).join(SETS).join(name), "").unwrap();
        }
        build(&world, &["Mine"]).unwrap();
        assert_eq!(keep(&mut world).made, Made::Updated);
        let id = &world.rows.last().unwrap().variant_id;
        let sql = "SELECT group_concat(display_path) FROM variant_files WHERE variant_id=?1";
        let files = world.store.0.query_row(sql, [id], |r| r.get(0));
        assert_eq!(files, Ok(LIST.to_owned()));
        let all = ask(&world, &["Mine"]).unwrap();
        assert_eq!(all["needed"], false);
        let mine = json!({ "bodies": ["3BA"], "presets": ["3BA=Mine"] });
        assert_eq!(all["saved"], mine);
    }

    #[test]
    fn the_list_of_a_tool_is_in_its_mod_or_in_one_with_settings() {
        let mut world = world();
        let own = &update::OWN[0];
        let list = |world: &World, id: &str| {
            let list = world.store.list_of(id, own).unwrap();
            list.map(|list| (serde_json::from_slice(&list.text).unwrap(), list.made))
        };
        assert_eq!(list(&world, "default"), None);
        assert_eq!(ask(&world, &["Mine"]).unwrap()["saved"], Value::Null);
        let without = "meshes\\iron\\Robe";
        fs::write(data(&world).join(SETS).join("without"), without).unwrap();
        build(&world, &["Mine"]).unwrap();
        // Only a build is not in the profile yet.
        assert_eq!(list(&world, "default"), None);
        let id = keep(&mut world).id;
        let mine: Value = json!({
            "bodies": ["3BA"], "presets": ["3BA=Mine"], "without": [], "noFiles": [without],
        });
        assert_eq!(list(&world, "default"), Some((mine.clone(), id.clone())));
        // A copy of the profile has the same mod.
        let copy = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let other = world.store.execute(copy).unwrap().selected_id.unwrap();
        assert_eq!(list(&world, &other), Some((mine.clone(), id.clone())));

        // One of a mod with settings only counts while there is no other.
        let theirs = json!({ "bodies": ["CBBE"], "presets": [] });
        let text = theirs.to_string();
        let shared = [("Atrium lists/outfits.json", text.as_bytes())];
        let at = world.rows.len() - 1;
        world.add("Setup", &shared);
        assert_eq!(list(&world, "default"), Some((mine, id)));
        world.rows[at].enabled = false;
        world.save();
        assert_eq!(list(&world, "default"), Some((theirs.clone(), None)));
        deploy(&mut world);
        assert_eq!(ask(&world, &["Mine"]).unwrap()["saved"], theirs);
        world.rows.last_mut().unwrap().enabled = false;
        world.save();
        assert_eq!(list(&world, "default"), None);
        // Nobody can start with a damaged one.
        world.add("Odd", &[("atrium lists/OUTFITS.json", b"{ odd")]);
        deploy(&mut world);
        let none = json!({ "bodies": [], "presets": [] });
        assert_eq!(ask(&world, &["Mine"]).unwrap()["saved"], none);
    }

    #[test]
    fn meshes_have_the_name_of_their_mod() {
        let world = world();
        let list = "meshes\\iron\\Robe\nmeshes\\nobody";
        fs::write(data(&world).join(SETS).join("without"), list).unwrap();
        let all = ask(&world, &["Mine"]).unwrap();
        assert_eq!(
            all["noFiles"],
            json!(["meshes\\iron\\Robe", "meshes\\nobody"])
        );
        assert_eq!(all["mods"], json!({ "meshes\\iron\\Robe": "Iron 1" }));
    }

    #[test]
    fn the_program_learns_the_mods_in_their_order_and_all_answers() {
        let mut world = world();
        let presets = "CalienteTools/BodySlide/SliderPresets";
        let mine = format!("{presets}/Mine.xml");
        let files: [(&str, &[u8]); 2] = [(&mine, b"mine"), ("textures/a.dds", b"other")];
        world.add("Mine", &files);
        world.add(
            "Iron again",
            &[(&format!("{SETS}/iron.osp"), IRON.as_bytes())],
        );
        deploy(&mut world);
        let mods = |world: &World| {
            let all = ask(world, &["Mine"]).unwrap();
            let lines = all["mods given"].as_str().unwrap().lines();
            let line = |line: &str| line.split_once("bodyslide/").unwrap().1.to_owned();
            lines.map(line).collect::<Vec<_>>()
        };
        let (silk, mine) = (
            "slidersets/silk.osp\tShapes 1",
            "sliderpresets/mine.xml\tMine 1",
        );
        let iron = "slidersets/iron.osp\tIron again 1";
        assert_eq!(mods(&world), [silk, mine, iron]);
        world.rows.rotate_right(1);
        world.save();
        deploy(&mut world);
        // Now the first mod with these outfits wins again.
        let iron = "slidersets/iron.osp\tShapes 1";
        assert_eq!(mods(&world), [iron, silk, mine]);

        let own = Answers {
            sets: vec!["Iron 3BA".into()],
            prefer: vec!["physics".into(), "no-heels".into()],
            leave: vec!["meshes\\silk\\robe".into()],
            ..answers(&["Mine"])
        };
        let all = world.store.outfits(stand_in(), &world.target(), &own);
        let mut all = all.unwrap();
        let program = all.rest["answers"].as_array().unwrap().iter();
        let program: Vec<_> = program.map(|one| one.as_str().unwrap()).collect();
        let expected = "--body 3BA --preset 3BA=Mine --prefer physics --prefer no-heels";
        assert_eq!(program.join(" "), expected);
        let given = "set\tIron 3BA\nleave\tmeshes\\silk\\robe\n";
        assert_eq!(all.rest["answers given"], given);
        assert_eq!(all.mods["meshes\\silk\\robe"], "Shapes 1");
        // What only the page needs gets there, and not into the list for the clothing tool.
        assert_eq!(json!(all)["left"][0]["part"], "body");
        let boots = json!({ "mesh": "meshes\\a\\boots", "sets": ["Boots UNP"], "part": "boots" });
        all.without = serde_json::from_value(json!([boots])).unwrap();
        assert_eq!(json!(all)["without"][0], boots);
        let list = own.list(&all);
        assert!(!list.contains("part"), "{list}");
        assert_eq!(json!(Answers::saved(list.as_bytes())), json!(own));
    }

    #[test]
    fn without_an_answer_the_program_chooses() {
        let mut world = world();
        let all = ask(&world, &[]).unwrap();
        assert_eq!(
            (&all["needed"], &all["builds"][0]["preset"]),
            (&json!(true), &json!("Mine"))
        );
        build(&world, &[]).unwrap();
        keep(&mut world);
        assert_eq!(ask(&world, &[]).unwrap()["needed"], false);
    }

    #[test]
    fn a_build_can_be_stopped() {
        let world = world();
        fs::write(data(&world).join(SETS).join("hang"), "").unwrap();
        let (start, target) = (Instant::now(), world.target());
        let bodyslide = world.store.outfits_start(&target).unwrap();
        let (yes, answers) = (Some(&*bodyslide), answers(&["Mine"]));
        let (mut asked, mut last) = (0, (0, 0));
        let stopped = world
            .store
            .build_outfits(stand_in(), yes, &target, &answers, &mut |now| {
                assert_eq!(now.stage, "Building outfits");
                asked += 1;
                last = (now.done, now.total);
                // It needs a moment to begin.
                asked < 2000 && last == (0, 0)
            });
        assert_eq!(last, (1, 2));
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
        assert!(start.elapsed() < Duration::from_secs(20));
        // It ended by itself, so it could end BodySlide too.
        assert!(data(&world).join(SETS).join("ended").exists());
    }

    #[test]
    fn bodyslide_only_starts_after_a_yes_to_that_very_program() {
        let world = world();
        let (target, answers) = (world.target(), answers(&["Mine"]));
        let build = |yes: Option<&Path>| {
            let store = &world.store;
            let built = store.build_outfits(stand_in(), yes, &target, &answers, &mut |_| true);
            built.map(|_| ()).map_err(|failure| failure.code)
        };
        let own = world.store.outfits_start(&target).unwrap();
        assert!(own.ends_with(BODYSLIDE));
        let other = own.with_file_name("Other.exe");
        assert_eq!(build(None), Err("STALE_TOOL"));
        assert_eq!(build(Some(&other)), Err("STALE_TOOL"));
        let written = world.store.outfits_folder(&target).unwrap();
        assert_eq!(fs::read_dir(written).unwrap().count(), 0);
        assert_eq!(build(Some(&own)), Ok(()));
        // It is another one by the time of the yes.
        let new = own.with_file_name("BodySlide.exe");
        fs::copy(&own, &new).unwrap();
        assert_eq!(build(Some(&own)), Err("STALE_TOOL"));
        assert_eq!(build(Some(&new)), Ok(()));
        fs::remove_file(new).unwrap();
        fs::remove_file(&own).unwrap();
        assert_eq!(build(Some(&own)), Err("NO_BODYSLIDE"));
    }

    #[test]
    fn it_says_why_nothing_can_be_built() {
        let mut world = world();
        let gone = world.store.outfits(None, &world.target(), &answers(&[]));
        assert_eq!(gone.unwrap_err().code, "NO_OUTFITS_PROGRAM");
        let refuse = data(&world).join(SETS).join("refuse");
        fs::write(&refuse, "").unwrap();
        let refused = build(&world, &["Mine"]).unwrap_err();
        let said = Path::new(SETS).join("refuse");
        let said = format!("There is a file {}.", said.display());
        assert_eq!((refused.code, &*refused.message), ("OUTFITS", &*said));
        fs::remove_file(refuse).unwrap();

        // The files of the open profile have to be the ones in the game.
        let copy = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        let id = world.store.execute(copy).unwrap().selected_id.unwrap();
        let other = Target { id, revision: 1 };
        let refused = world.store.outfits(stand_in(), &other, &answers(&[]));
        assert_eq!(refused.unwrap_err().code, "NOT_DEPLOYED");
        world.rows.truncate(1);
        let old = world.target();
        world.save();
        let refused = world.store.outfits_start(&old).unwrap_err();
        assert_eq!(refused.code, "STALE_PROFILE");
        deploy(&mut world);
        assert_eq!(ask(&world, &[]).unwrap_err().code, "NO_SETS");
    }
}
