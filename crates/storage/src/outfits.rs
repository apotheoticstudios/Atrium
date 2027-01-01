//! Clothing in the shape of the body, which the program `atrium-outfits` builds with the BodySlide
//! of the profile. It is not a part of Atrium. Without it, the page for that is not there.
use crate::{
    check, clothing,
    deployment::free,
    folders,
    helper::Helper,
    journal::retry,
    library, logs,
    path_key::{fold, plain_path},
    preview::{self, at_top, data_path, Analysis, Winners},
    priority,
    profile_data::{self, Group},
    read_rows,
    runs::{is_clutter, made_from, Gathered, Made},
    unpack::{self, threads},
    update, Failure, Progress, Result, Row, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write,
    fs::{self, File},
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
    "No mod of this profile has files for BodySlide, so there is nothing to build. Install a body, such as CBBE 3BA for women or HIMBO for men.",
);
const NO_BODYSLIDE: Failure = Failure::new(
    "NO_BODYSLIDE",
    "These outfits need the mod “BodySlide and Outfit Studio”. Install it or enable it in this profile, press Deploy, then build again.",
);
const NOT_CONFIRMED: Failure = Failure::new(
    "STALE_TOOL",
    "BodySlide only starts after you confirm it, and if it is still the same one. Try again.",
);
const NO_EARLIER: Failure = Failure::new(
    "NO_EARLIER",
    "The build before this one is gone, so press Build to make its outfits again.",
);
/// Usually it takes a second, but a slow drive with thousands of outfits needs more.
const PATIENCE: Duration = Duration::from_secs(120);
/// It is done, or it could not build everything.
const FINE: [i32; 2] = [0, 2];
pub(crate) const SUBJECT: &str = "Outfits";
/// What the user decided, and what the clothing tool wants to know, in the mod with the outfits.
pub(crate) const LIST: &str = "Atrium outfits.json";
/// The program notes here what it built from what.
const RECORD: &str = "Atrium build.txt";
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
/// Where it builds, in the folder of the profile for the output of tools.
pub(crate) const FOLDER: &str = "outfits_output";
/// The version of the build before that one, see `last_outfits`.
const BEFORE: &str = "Atrium before.txt";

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
    /// Parts that an outfit does not get, such as a hood: the name of the outfit, and the one that
    /// the part has in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    off: Vec<(String, String)>,
}

impl Answers {
    /// Those in the list of a profile. A damaged one has none, so that the program chooses.
    pub(crate) fn saved(list: &[u8]) -> Self {
        let mut all: Map<_, _> = serde_json::from_slice(list).unwrap_or_default();
        let own = ["bodies", "presets", "sets", "prefer", "leave", "off"];
        all.retain(|key, _| own.contains(&&**key));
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
    /// How many wait for a yes to BodySlide, since nothing else can build them.
    pub(crate) fn waiting(&self) -> u64 {
        let waiting = self.rest.get("bodySlide").and_then(Value::as_u64);
        waiting.unwrap_or_default()
    }
    /// How many could not be built.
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

/// The choices for the build before the last one.
#[derive(Debug, Serialize)]
pub struct Back {
    answers: Answers,
    /// Nothing but these is left of it, so it has to be built again.
    build: bool,
}
/// Its version, when it was made, and the answers if nothing else is left of it.
type Before = (String, Option<i64>, Option<Answers>);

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
        let earlier = self.build_before(&ready.output, ready.on.as_deref())?;
        let made = earlier.and_then(|(_, made, _)| made);
        all.rest.insert("earlier".into(), json!(made));
        // The library has each file once, and the folder has the same ones, see `share_outfits`.
        let sql = "SELECT TOTAL(bytes) FROM (SELECT DISTINCT f.digest,f.bytes
            FROM variant_files f JOIN archives a USING(variant_id) WHERE a.filename=?1)";
        let bytes: f64 = self.0.query_row(sql, [made_from(SUBJECT)], |r| r.get(0))?;
        all.rest.insert("bytes".into(), json!(bytes as u64));
        all.rest
            .insert("hidden".into(), json!(self.hidden(target, &ready)?));
        Ok(all)
    }

    /// This outfit in 3D as the next build makes it, or why nobody can know that yet.
    pub(crate) fn outfit_model(
        &mut self,
        [outfits, clothing]: [Option<PathBuf>; 2],
        target: &Target,
        answers: &Answers,
        mesh: &str,
    ) -> Result<Value> {
        let file = tempfile::NamedTempFile::new()?.into_temp_path();
        let ready = self.ready_outfits(outfits, target, false)?;
        let mut command = ready.command("shape", answers)?;
        command.arg(mesh).arg(&file);
        PROGRAM.ask(&mut command, &FINE, &ready.data, PATIENCE)?;
        if fs::metadata(&file)?.len() == 0 {
            return Ok(json!({ "why": "can only be shown after the build" }));
        }
        self.clothing_model(clothing, target, mesh, true, Some(&file))
    }

    /// The program covers each body before it gives anything away, so nothing here looks at it.
    pub(crate) fn outfit_figures(
        &mut self,
        program: Option<PathBuf>,
        target: &Target,
        answers: &Answers,
        shapes: &[[String; 2]],
        turns: bool,
    ) -> Result<Value> {
        let list = tempfile::NamedTempFile::new()?.into_temp_path();
        let lines = shapes
            .iter()
            .map(|[body, preset]| format!("{body}\t{preset}\n"));
        fs::write(&list, lines.collect::<String>())?;
        let ready = self.ready_outfits(program, target, false)?;
        let mut command = ready.command(if turns { "figure" } else { "figures" }, answers)?;
        command.arg(&list);
        PROGRAM.parse(&PROGRAM.ask(&mut command, &FINE, &ready.data, PATIENCE)?)
    }

    /// What a thing with one of these meshes is in the game: its name, its type, for whom it is and how
    /// many wear it, by the path of the mesh in small letters. Nothing without the program for clothing,
    /// which reads the plugins.
    pub(crate) fn outfit_names(
        &mut self,
        clothing: Option<PathBuf>,
        target: &Target,
    ) -> Result<HashMap<String, Value>> {
        let Some(program) = clothing else {
            return Ok(HashMap::new());
        };
        let ready = self.ready_for(&clothing::PROGRAM, program, target, false)?;
        ready.parse(&ready.ask(ready.command("names"))?)
    }

    /// The meshes of the last build that are not in the game, since the file of another mod wins, and
    /// that mod.
    fn hidden(&self, target: &Target, ready: &Ready) -> Result<BTreeMap<String, String>> {
        // PGPatcher makes its meshes from ours.
        let patched = self.output_of(&target.id, "pgpatcher")?;
        let sql = "SELECT f.path_key FROM variant_files f
            JOIN managed_files m ON m.path_key IN (f.path_key,'data/'||f.path_key)
            WHERE f.variant_id=?1 AND f.path_key LIKE '%.nif' AND m.digest<>f.digest
            AND NOT EXISTS (SELECT 1 FROM variant_files p
                WHERE p.variant_id=?2 AND p.path_key=f.path_key AND p.digest=m.digest)
            -- Before the next deploy, it can also be one of an older build.
            AND EXISTS (SELECT 1 FROM variant_files o JOIN profile_mods USING (variant_id)
                WHERE profile_id=?3 AND o.path_key=f.path_key AND o.digest=m.digest)";
        let mut find = self.0.prepare(sql)?;
        let args = params![ready.on, patched.map(|(id, _)| id), target.id];
        let mut all = BTreeMap::new();
        for key in find.query_map(args, |r| r.get::<_, String>(0))? {
            let key = key?;
            let Some(owner) = ready.owners.get(&key) else {
                continue;
            };
            let mesh = key.trim_end_matches(".nif");
            let slim = mesh.strip_suffix("_0");
            let mesh = slim.or(mesh.strip_suffix("_1")).unwrap_or(mesh);
            all.insert(mesh.replace('/', "\\"), owner.clone());
        }
        Ok(all)
    }

    /// The BodySlide of the profile, which builds what nothing else can. It is from a mod, so the
    /// desktop asks the user first, as for every tool.
    pub(crate) fn outfits_start(&self, target: &Target) -> Result<PathBuf> {
        check(&self.0, target)?;
        let data = plain(&self.deployed_data(&target.id, true)?);
        let folder = data.join("CalienteTools").join("BodySlide");
        // Only up to 5.x there was one for 64 bits beside it. It can be left from then.
        let own = ["BodySlide.exe", "BodySlide x64.exe"].map(|name| folder.join(name));
        let own = own.into_iter().find(|program| program.is_file());
        own.ok_or(NO_BODYSLIDE)
    }

    /// Builds what has changed. BodySlide only does the rest of it if the user `confirmed` this very
    /// one. This can take minutes, so it holds nothing back but a deployment, which the caller has to
    /// do. Closing Atrium stops it.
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
        let bodyslide = confirmed.map(|_| self.outfits_start(target)).transpose()?;
        if confirmed != bodyslide.as_deref() {
            return Err(NOT_CONFIRMED);
        }
        leave(&ready.output)?;
        let mut command = ready.command("build", answers)?;
        match bodyslide {
            Some(program) => command.arg("--bodyslide").arg(program),
            None => command.arg("--alone"),
        };
        // The library is on the same drive as this folder.
        if let Some(free) = free(&ready.output) {
            command.arg("--free").arg(free.to_string());
        }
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
        let file = self.outfits_folder(target)?.join(LIST);
        // The library can have the last one.
        gone(fs::remove_file(&file))?;
        fs::write(file, list)?;
        self.saw(&target.id, &update::OWN[0], Some(reads), None)
    }

    /// Makes a mod of everything that was built and turns it on in the profile, in place of the
    /// last one. Also if nothing had to be built, so that the answers of the user stay.
    pub(crate) fn keep_outfits(
        &mut self,
        target: &Target,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Kept> {
        let guard = library::wait(&self.1, &mut progress)?;
        let folder = self.outfits_folder(target)?;
        let last = self.last_made(&read_rows(&self.0, &target.id)?, SUBJECT)?;
        let last = last.map(|(_, row)| row.variant_id);
        // Without a build, only the answers are new.
        let built = fs::read_to_string(folder.join(KEPT)).ok() != last;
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
        preview::recall(&self.2);
        let kept = self.keep_files(target, SUBJECT, files, &mut progress)?;
        // Without its record, the last one was never built here, see `Store::again`.
        let was_built = |id: &String| built && record(&folder, id).is_file();
        if let Some(last) = last.filter(|last| was_built(last) && Some(&**last) != kept.on()) {
            fs::write(folder.join(BEFORE), last)?;
        }
        fs::write(folder.join(KEPT), kept.on().unwrap_or_default())?;
        let sql = "UPDATE seen SET variant_id=?3 WHERE profile_id=?1 AND kind=?2";
        let args = params![target.id, update::OWN[0].kind, kept.on()];
        self.0.execute(sql, args)?;
        // The outfits are safe, so a problem here only means that they take up space twice, or old
        // ones for longer.
        let id = kept.on().unwrap_or_default();
        if let Err(failure) = self.share_outfits(&folder, id, &mut progress) {
            logs::error(format!("Outfits: {}", failure.message));
        }
        preview::remember(&self.2);
        match self.unlike() {
            Ok(stay) => self.replace_made(target, SUBJECT, &stay),
            Err(failure) => logs::error(format!("Old outfits: {}", failure.message)),
        }
        drop(guard);
        if let Err(failure) = self.forget_records(&folder) {
            logs::error(format!("Records of old outfits: {}", failure.message));
        }
        Ok(kept)
    }

    /// The files of a version, in the library and in the folder. The last one says whether both can
    /// be one file: what an archive has too is also linked into the game, where programs write.
    fn files_of(&self, folder: &Path, id: &str) -> Result<Vec<(PathBuf, PathBuf, bool)>> {
        let sql = "SELECT digest,display_path FROM variant_files WHERE variant_id=?1";
        let mut find = self.0.prepare(sql)?;
        let all = find.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        // Hundreds of them can hold the same.
        let mut known = HashMap::new();
        let all = all.map(|file| {
            let (digest, path): (String, String) = file?;
            let blob = library::object(&self.1, &digest, false)?;
            let shared = match known.get(&digest) {
                Some(shared) => *shared,
                None => !self.is_restorable(&digest)?,
            };
            known.insert(digest, shared);
            Ok((blob, folder.join(path), shared))
        });
        all.collect()
    }

    /// Has the library and the folder of the program hold the files of this version only once. Both
    /// programs make new files and never write into these, and a mark keeps all others from it.
    fn share_outfits(
        &self,
        folder: &Path,
        id: &str,
        progress: &mut unpack::Report<'_>,
    ) -> Result<()> {
        let mut all = self.files_of(folder, id)?;
        all.retain(|(_, _, shared)| *shared);
        let share = |(blob, file, _): &(PathBuf, PathBuf, bool)| -> std::io::Result<()> {
            if preview::is_linked(blob, file) {
                if !blob.metadata()?.permissions().readonly() {
                    folders::mark(blob)?;
                }
                return Ok(());
            }
            // With this ending it never gets into a mod.
            let mut beside = file.clone().into_os_string();
            beside.push(".tmp");
            let _ = fs::remove_file(&beside);
            preview::keeping(blob, || {
                folders::add_name(blob, beside.as_ref(), true)?;
                // Windows does not put it in the place of one with the mark.
                retry(|| fs::remove_file(file))?;
                retry(|| fs::rename(&beside, file))
            })
        };
        // One that stays a copy, since something uses it or has too many names, stops no other.
        let share = |one: &_| Ok(share(one).err());
        let failed = threads::look(&all, share, "Indexing files", progress)?;
        failed
            .into_iter()
            .flatten()
            .next()
            .map_or(Ok(()), |error| Err(error.into()))
    }

    /// Says what the user had decided for the build before the last one, and puts it back if all of it
    /// is still there. Its files go back into the folder too, so BodySlide has nothing to do. Doing
    /// this again brings the last one back.
    pub(crate) fn last_outfits(
        &mut self,
        target: &Target,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Back> {
        check(&self.0, target)?;
        let folder = self.outfits_folder(target)?;
        let last = self.last_made(&read_rows(&self.0, &target.id)?, SUBJECT)?;
        let on = last.as_ref().map(|(_, row)| &*row.variant_id);
        let (id, _, answers) = self.build_before(&folder, on)?.ok_or(NO_EARLIER)?;
        if let Some(answers) = answers {
            return Ok(Back {
                answers,
                build: true,
            });
        }
        let record = fs::read(record(&folder, &id))?;
        let guard = library::wait(&self.1, &mut progress)?;
        let files = self.files_of(&folder, &id)?;
        if !files.iter().all(|(blob, ..)| blob.is_file()) {
            return Err(NO_EARLIER);
        }
        leave(&folder)?;
        // If this ends too early, nobody knows what is in the folder, and a build makes it all again.
        gone(fs::remove_file(folder.join(RECORD)))?;
        for entry in fs::read_dir(&folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            }
        }
        let bring = |(blob, file, shared): &(PathBuf, PathBuf, bool)| {
            fs::create_dir_all(file.parent().unwrap_or(&folder))?;
            gone(fs::remove_file(file))?;
            // Not every drive can give a file two names.
            if !shared || folders::add_name(blob, file, true).is_err() {
                std::io::copy(&mut File::open(blob)?, &mut File::create_new(file)?)?;
            }
            Ok(())
        };
        threads::look(&files, bring, "Copying files", &mut progress)?;
        drop(guard);
        fs::write(folder.join(RECORD), record)?;
        // The user wants these, whatever has changed since then.
        let reads = self.sees(&target.id, &update::OWN[0])?;
        self.saw(&target.id, &update::OWN[0], reads.as_deref(), None)?;
        self.keep_outfits(target, progress)?;
        Ok(Back {
            answers: Answers::saved(&fs::read(folder.join(LIST))?),
            build: false,
        })
    }

    /// The build before the one that the profile has, and when it was made. If a new one replaced
    /// it, only the answers for it are left.
    fn build_before(&self, folder: &Path, on: Option<&str>) -> Result<Option<Before>> {
        let id = fs::read_to_string(folder.join(BEFORE)).ok();
        let Some(id) = id.filter(|id| on.is_some_and(|on| on != id)) else {
            return Ok(None);
        };
        let sql = "SELECT added FROM archives WHERE variant_id=?1";
        let made = self.0.query_row(sql, [&id], |r| r.get(0)).optional()?;
        if let Some(made) = made.filter(|_| record(folder, &id).is_file()) {
            return Ok(Some((id, made, None)));
        }
        let left = self.replaced(&id)?;
        Ok(left.map(|(list, made, _)| (id, made, Some(Answers::saved(list.as_bytes())))))
    }

    /// For each profile the build before the last one, if the user chose the same for both. Then the
    /// mods were others, and no new build makes it again. Most of its files are in the last one too.
    fn unlike(&self) -> Result<HashSet<String>> {
        let mut all = self.0.prepare("SELECT id FROM profiles")?;
        let mut builds = HashSet::new();
        for id in all.query_map([], |r| r.get(0))? {
            let id: String = id?;
            // Looking would make the folder of a profile that never had one.
            if !self.1.join("profiles").join(&id).is_dir() {
                continue;
            }
            let last = self.last_made(&read_rows(&self.0, &id)?, SUBJECT)?;
            let file = self.outfits_folder(&Target { id, revision: 0 })?;
            let before = match fs::read_to_string(file.join(BEFORE)) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                before => before?,
            };
            let last = last.map(|(_, row)| row.variant_id).unwrap_or_default();
            if self.answers_of(&before)? == self.answers_of(&last)? {
                builds.insert(before);
            }
        }
        Ok(builds)
    }
    /// What the user had decided for a build.
    fn answers_of(&self, id: &str) -> Result<Option<Value>> {
        let sql = "SELECT digest FROM variant_files WHERE variant_id=?1 AND path_key=?2";
        let list = self.0.query_row(sql, [id, &fold(LIST)], |r| r.get(0));
        let list: Option<String> = list.optional()?;
        let list = list.map(|digest| fs::read(self.1.join("blobs").join(digest)));
        let list: Option<Vec<u8>> = list.transpose()?;
        Ok(list.map(|list| json!(Answers::saved(&list))))
    }

    /// Deletes the records of builds that are gone.
    fn forget_records(&self, folder: &Path) -> Result<()> {
        let mut find = self.0.prepare("SELECT 1 FROM variants WHERE id=?1")?;
        for entry in fs::read_dir(folder)? {
            let name = entry?.file_name().to_string_lossy().into_owned();
            let id = name.strip_prefix("Atrium build ");
            if let Some(id) = id.and_then(|id| id.strip_suffix(".txt")) {
                if !find.exists([id])? {
                    gone(fs::remove_file(record(folder, id)))?;
                }
            }
        }
        Ok(())
    }

    /// Makes a mod of these files, by their keys, and turns it on in the profile, in place of the
    /// last one with this subject, which goes. For callers that hold the library lock.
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
                stays: subject == SUBJECT,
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
        // `keep_outfits` knows which ones have to stay.
        if subject != SUBJECT {
            self.replace_made(target, subject, &HashSet::new());
        }
        Ok(kept)
    }

    /// The program builds only what has changed since the last time, so this stays.
    fn outfits_folder(&self, target: &Target) -> Result<PathBuf> {
        let folder = profile_data::folder(&self.1, &target.id, Group::Output)?;
        let folder = folder.join(FOLDER);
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
        // Data has the meshes of the last build, or those with patches, where the program looks for
        // those of the mods.
        let below: HashMap<_, _> = winners.files().map(|(key, p)| (key, &p.digest)).collect();
        let mut list = String::new();
        for on in ours.iter().flatten() {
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
        let named = named.filter(|(key, _)| {
            let is_named = NAMED.iter().any(|folder| key.starts_with(folder));
            is_named || is_worn(key) || at_top(key, &[".bsa"])
        });
        let named =
            named.map(|(key, file)| (place(&file.variant_id), file.path.clone(), key.to_owned()));
        let mut named: Vec<_> = named.collect();
        named.sort();
        let enabled = order.order.iter().filter(|row| row.enabled);
        let analysis = Analysis {
            files: winners.plugins(),
            order: enabled.map(|row| row.variant_id.clone()).collect(),
            ..Analysis::default()
        };
        // An archive that loads later wins over those before it.
        let loaded = self.load_order(&target.id, &analysis)?.into_iter();
        let loaded = loaded.filter(|plugin| plugin.enabled);
        let loaded: Vec<_> = loaded.map(|plugin| plugin.name).collect();
        let plugins = tempfile::NamedTempFile::new()?.into_temp_path();
        fs::write(&plugins, loaded.join("\n"))?;
        let owners = winners.owners();
        let mut list = String::new();
        for (_, path, key) in named {
            let owner = owners[&key].replace(char::is_control, " ");
            let _ = writeln!(list, "{path}\t{owner}");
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
            plugins,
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
    /// The plugins that are on, in their order.
    plugins: tempfile::TempPath,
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
        command.arg("--plugins").arg(&self.plugins);
        for body in &answers.bodies {
            command.args(["--body", body]);
        }
        for preset in &answers.presets {
            command.args(["--preset", preset]);
        }
        for kind in &answers.prefer {
            command.args(["--prefer", kind]);
        }
        let plain = |name: &str| name.replace(char::is_control, " ");
        let mut list = String::new();
        for (what, names) in [("set", &answers.sets), ("leave", &answers.leave)] {
            for name in names {
                let _ = writeln!(list, "{what}\t{}", plain(name));
            }
        }
        for (set, part) in &answers.off {
            let _ = writeln!(list, "off\t{}\t{}", plain(set), plain(part));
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

/// Where the program's record of a build is while the folder has another one.
fn record(folder: &Path, id: &str) -> PathBuf {
    folder.join(format!("Atrium build {id}.txt"))
}

/// What is in the folder is about to change, so it is no longer the version that was made of it.
fn leave(folder: &Path) -> Result<()> {
    let now = folder.join(RECORD);
    if let Ok(id) = fs::read_to_string(folder.join(KEPT)) {
        if !id.is_empty() && now.is_file() {
            fs::copy(now, record(folder, &id))?;
        }
    }
    gone(fs::remove_file(folder.join(KEPT)))
}
fn gone(removed: std::io::Result<()>) -> Result<()> {
    match removed {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

fn how_far(file: &Path) -> Option<(u64, u64)> {
    let text = fs::read_to_string(file).ok()?;
    let (done, all) = text.split_once(' ')?;
    Some((done.parse().ok()?, all.parse().ok()?))
}

/// Whether a file can be something that somebody wears, by its key.
fn is_worn(key: &str) -> bool {
    key.starts_with("meshes/") && key.ends_with("_1.nif") && !key.contains("/facegendata/")
}

/// BodySlide does not know the long form of a path on Windows.
fn plain(path: &Path) -> PathBuf {
    plain_path(&path.to_string_lossy()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        plugins::{
            tests::{plugin, World},
            Line,
        },
        Action,
    };

    use sha2::{Digest, Sha256};

    const IRON: &str = "meshes/iron/robe_1.nif";
    const SILK: &str = "meshes/silk/robe_1.nif";
    const GOLD: &str = "meshes/gold/robe_1.nif";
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
        let (target, answers, store) = (world.target(), answers(presets), &world.store);
        let all = store.build_outfits(stand_in(), None, &target, &answers, &mut |_| true);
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

    /// The versions with outfits that the library has.
    fn builds(world: &World) -> Vec<String> {
        let sql = "SELECT variant_id FROM archives WHERE filename=?1 ORDER BY variant_id";
        let mut find = world.store.0.prepare(sql).unwrap();
        let all = find.query_map([made_from(SUBJECT)], |r| r.get(0)).unwrap();
        all.collect::<rusqlite::Result<_>>().unwrap()
    }
    /// Restores like the window. The answer says whether that took a new build.
    fn back(world: &mut World) -> Result<(Value, bool)> {
        let (target, store) = (world.target(), &mut world.store);
        let Back { answers, build } = store.last_outfits(&target, |_| true)?;
        if build {
            store.build_outfits(stand_in(), None, &target, &answers, &mut |_| true)?;
            store.keep_outfits(&target, |_| true)?;
        }
        world.rows = read_rows(&store.0, &target.id).unwrap();
        world.saved();
        Ok((json!(answers), build))
    }
    /// Two builds with the same choices. Before the second one came another mod.
    fn builds_of_other_mods(world: &mut World) -> [String; 2] {
        build(world, &["Mine"]).unwrap();
        let first = keep(world).id.unwrap();
        world.add("Gold", &[(&format!("{SETS}/gold.osp"), GOLD.as_bytes())]);
        deploy(world);
        build(world, &["Mine"]).unwrap();
        let second = keep(world).id.unwrap();
        deploy(world);
        [first, second]
    }

    #[test]
    fn shapes_have_figures() {
        let mut world = world();
        let target = world.target();
        let shapes = ["Mine", "Gone"].map(|name| ["3BA".to_owned(), name.to_owned()]);
        let mut ask = |turns| {
            let (store, answers) = (&mut world.store, answers(&["Mine"]));
            let all = store.outfit_figures(stand_in(), &target, &answers, &shapes, turns);
            all.unwrap()
        };
        assert_eq!(ask(false), json!([{ "picture": "3BA Mine" }, {}]));
        assert_eq!(ask(true), json!([{ "model": ["3BA Mine", "", ""] }, {}]));
    }

    #[test]
    fn an_outfit_can_be_seen_before_it_is_built() {
        let mut world = world();
        let target = world.target();
        let mut ask = |mesh: &str, preset: &str| {
            let programs = [stand_in(), crate::helper::stand_in("atrium-clothing")];
            let store = &mut world.store;
            let model = store.outfit_model(programs, &target, &answers(&[preset]), mesh);
            model.unwrap()
        };
        // The stand-in for clothing only knows a mesh that is made for this shape.
        let mesh = "meshes\\iron\\robe";
        assert_eq!(ask(mesh, "Other")["shapes"][0]["triangles"], "AAABAAIA");
        assert_eq!(ask(mesh, "Mine"), json!({ "why": "is not there" }));
        let unknown = json!({ "why": "can only be shown after the build" });
        assert_eq!(ask("meshes\\strange", "Other"), unknown);
    }

    #[test]
    fn outfits_have_their_names_from_the_game() {
        let mut world = world();
        world.add("Gowns", &[("Gowns.esp", &plugin(0, &["Skyrim.esm"]))]);
        deploy(&mut world);
        let target = world.target();
        let mut ask = |program| world.store.outfit_names(program, &target).unwrap();
        // The stand-in has a gown for each active plugin.
        let names = ask(crate::helper::stand_in("atrium-clothing"));
        let gown = json!({ "name": "Gown", "people": 1 });
        assert_eq!(names["meshes\\gowns.esp"], gown);
        assert!(ask(None).is_empty());
    }

    #[test]
    fn the_choices_before_the_last_ones_can_come_back() {
        let mut world = world();
        assert_eq!(back(&mut world).unwrap_err().code, "NO_EARLIER");
        build(&world, &["Mine"]).unwrap();
        let mine = keep(&mut world).id.unwrap();
        deploy(&mut world);
        // There was none before the first one.
        assert_eq!(ask(&world, &["Mine"]).unwrap()["earlier"], Value::Null);
        assert_eq!(back(&mut world).unwrap_err().code, "NO_EARLIER");
        build(&world, &["Other"]).unwrap();
        let other = keep(&mut world).id.unwrap();
        // The first one is still in the game, so it can come back without a build.
        let mut both = [mine.clone(), other.clone()];
        both.sort();
        assert_eq!(builds(&world), both);
        let expected = json!({ "bodies": ["3BA"], "presets": ["3BA=Mine"] });
        assert_eq!(back(&mut world).unwrap(), (expected.clone(), false));
        assert!(back(&mut world).unwrap().1);
        deploy(&mut world);
        assert_eq!(builds(&world), [&*other]);
        let now = ask(&world, &["Other"]).unwrap();
        assert!(
            now["earlier"].as_i64().unwrap() > 1_700_000_000_000,
            "{now}"
        );

        // It is the same one again.
        assert_eq!(back(&mut world).unwrap(), (expected.clone(), true));
        assert_eq!(world.rows.last().unwrap().variant_id, mine);
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "Mine: iron");
        assert_eq!(builds(&world), [&*mine]);
        let now = ask(&world, &["Mine"]).unwrap();
        assert_eq!((&now["needed"], &now["saved"]), (&json!(false), &expected));
        // And so is the other one after that.
        assert!(back(&mut world).unwrap().1);
        assert_eq!(world.rows.last().unwrap().variant_id, other);
        deploy(&mut world);
        assert_eq!(read(&world, SILK), "Other: silk");
        assert_eq!(builds(&world), [&*other]);
    }

    #[test]
    fn a_build_of_other_mods_comes_back_as_it_was() {
        let mut world = world();
        let [first, second] = builds_of_other_mods(&mut world);
        // No build can make the first one again, so it stays.
        assert_eq!(builds(&world).len(), 2);
        // Its files, its answers and its record are back.
        let mine = json!({ "bodies": ["3BA"], "presets": ["3BA=Mine"] });
        assert_eq!(back(&mut world).unwrap(), (mine.clone(), false));
        let last = |world: &World| world.rows[2].variant_id.clone();
        assert_eq!(last(&world), first);
        deploy(&mut world);
        assert!(!data(&world).join(GOLD).exists());
        // An update does not want to build the other one again.
        let sql = "SELECT reads,variant_id FROM seen WHERE kind='outfits'";
        let seen = |r: &rusqlite::Row<'_>| Ok((r.get(0)?, r.get(1)?));
        let seen = world.store.0.query_row(sql, [], seen).unwrap();
        let reads = world.store.sees("default", &update::OWN[0]).unwrap();
        assert_eq!(seen, (reads, Some(first.clone())));
        // The same again brings back the other one.
        assert!(!back(&mut world).unwrap().1);
        assert_eq!(last(&world), second);
        deploy(&mut world);
        assert_eq!(read(&world, GOLD), "Mine: gold");
        assert_eq!(ask(&world, &["Mine"]).unwrap()["needed"], false);
        assert_eq!(builds(&world).len(), 2);

        // Also after a build that was stopped, when nobody knows what is in the folder.
        fs::write(data(&world).join(SETS).join("hang"), "").unwrap();
        let target = world.target();
        let program = world.store.outfits_start(&target).unwrap();
        let answers = self::answers(&["Third"]);
        let stopped =
            world
                .store
                .build_outfits(stand_in(), Some(&program), &target, &answers, &mut |now| {
                    now.done == 0
                });
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
        fs::remove_file(data(&world).join(SETS).join("hang")).unwrap();
        assert_eq!(back(&mut world).unwrap(), (mine, false));
        assert_eq!(last(&world), first);

        // Without all of its files, nothing changes.
        let sql = "SELECT digest FROM variant_files WHERE variant_id=?1 AND path_key=?2";
        let find = |r: &rusqlite::Row<'_>| r.get::<_, String>(0);
        let digest = world.store.0.query_row(sql, params![second, GOLD], find);
        fs::remove_file(world.store.1.join("blobs").join(digest.unwrap())).unwrap();
        assert_eq!(back(&mut world).unwrap_err().code, "NO_EARLIER");
        assert_eq!(last(&world), first);
    }

    /// How many files of the last build the library and the folder share, and how many there are. All
    /// files of the library still have to be what their names say.
    fn shared(world: &World) -> (usize, usize) {
        for blob in fs::read_dir(world.store.1.join("blobs")).unwrap() {
            let blob = blob.unwrap();
            let digest = unpack::hex(Sha256::new_with_prefix(fs::read(blob.path()).unwrap()));
            assert_eq!(blob.file_name().to_string_lossy(), digest);
        }
        let folder = world.store.outfits_folder(&world.target()).unwrap();
        let (_, last) = world
            .store
            .last_made(&world.rows, SUBJECT)
            .unwrap()
            .unwrap();
        let files = world.store.files_of(&folder, &last.variant_id).unwrap();
        let same = files.iter().filter(|(blob, file, _)| {
            let marked = fs::metadata(blob).unwrap().permissions().readonly();
            preview::is_linked(blob, file) && marked
        });
        (same.count(), files.len())
    }

    #[test]
    fn a_build_takes_its_space_once_and_the_library_stays_as_it_is() {
        let mut world = world();
        build(&world, &["Mine"]).unwrap();
        keep(&mut world);
        // Two meshes and the list.
        assert_eq!(shared(&world), (3, 3));
        // In the game they are others, since programs write there.
        deploy(&mut world);
        fs::write(data(&world).join(IRON), "by a program").unwrap();
        assert_eq!(shared(&world), (3, 3));
        fs::write(data(&world).join(IRON), "Mine: iron").unwrap();

        // The folder of an older Atrium has copies. They go without a build too, and nothing changes.
        let folder = world.store.outfits_folder(&world.target()).unwrap();
        let apart = |world: &World| {
            for file in [IRON, SILK, LIST].map(|file| folder.join(file)) {
                let own = fs::read(&file).unwrap();
                fs::remove_file(&file).unwrap();
                fs::write(file, own).unwrap();
            }
            assert_eq!(shared(world), (0, 3));
        };
        apart(&world);
        assert_eq!(keep(&mut world).made, Made::Same);
        assert_eq!(shared(&world), (3, 3));
        // What a stop in the middle left is no file of the mod.
        apart(&world);
        fs::write(folder.join(format!("{IRON}.tmp")), "half").unwrap();
        assert_eq!(keep(&mut world).made, Made::Same);
        assert_eq!(shared(&world), (3, 3));
        assert!(!folder.join(format!("{IRON}.tmp")).exists());

        // Everything that writes there leaves the library alone.
        build(&world, &["Other"]).unwrap();
        keep(&mut world);
        assert_eq!(shared(&world), (3, 3));
        back(&mut world).unwrap();
        assert_eq!(shared(&world), (3, 3));
        let target = world.target();
        world.store.note_outfits(&target, "{}", "").unwrap();
        assert_eq!(shared(&world), (2, 3));
        back(&mut world).unwrap();
        assert_eq!(shared(&world), (3, 3));
        assert_eq!(
            fs::read_dir(world.store.1.join("staging")).unwrap().count(),
            0
        );

        // An archive has this one too. Then programs in the game write into the file of the library,
        // which comes back from the archive, but the folder would not.
        world.add("Third", &[(IRON, b"Third: iron")]);
        deploy(&mut world);
        build(&world, &["Third"]).unwrap();
        keep(&mut world);
        assert_eq!(shared(&world), (2, 3));
    }

    #[test]
    fn going_back_can_be_stopped() {
        let mut world = world();
        builds_of_other_mods(&mut world);
        let target = world.target();
        let stopped = world
            .store
            .last_outfits(&target, |now| now.stage != "Copying files");
        assert_eq!(stopped.unwrap_err().code, "CANCELLED");
        // The folder has parts of both, so the next build makes everything.
        let folder = world.store.outfits_folder(&target).unwrap();
        assert!(!folder.join(RECORD).exists());
        deploy(&mut world);
        assert_eq!(read(&world, GOLD), "Mine: gold");
        assert_eq!(ask(&world, &["Mine"]).unwrap()["needed"], true);
        back(&mut world).unwrap();
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "Mine: iron");
        assert!(!data(&world).join(GOLD).exists());
    }

    #[test]
    fn older_builds_are_deleted_unless_a_profile_needs_them() {
        let mut world = world();
        build(&world, &["Mine"]).unwrap();
        let first = keep(&mut world).id.unwrap();
        deploy(&mut world);
        let bytes = |all: &Value| all["bytes"].as_u64().unwrap();
        let one = bytes(&ask(&world, &["Mine"]).unwrap());
        // Another profile has this one, and stays as it is.
        let copy = Action::Create {
            name: "Other".into(),
            source: Some(world.target()),
        };
        world.store.execute(copy).unwrap();
        let mut last = vec![first.clone()];
        for preset in ["B", "C", "D"] {
            build(&world, &[preset]).unwrap();
            last.push(keep(&mut world).id.unwrap());
        }
        let mut expected = [&last[0], &last[3]].map(Clone::clone);
        expected.sort();
        assert_eq!(builds(&world), expected);
        let folder = world.store.outfits_folder(&world.target()).unwrap();
        let there = |id: &String| record(&folder, id).exists();
        assert_eq!(
            last.iter().map(there).collect::<Vec<_>>(),
            [true, false, false, false]
        );
        deploy(&mut world);
        // Two of them, and the folder has the same files as the last one.
        let all = bytes(&ask(&world, &["D"]).unwrap());
        assert!(one > 0 && all > one && all <= 2 * one, "{one} {all}");

        // A mod that somebody made of them by hand is no build.
        let mesh = world.dir.path().join("by hand.nif");
        fs::write(&mesh, "by hand").unwrap();
        let file = (IRON.to_owned(), mesh, IRON.to_owned(), false);
        let target = world.target();
        let files = [(IRON.to_owned(), file)].into();
        let own = world
            .store
            .keep_files(&target, "BodySlide x64", files, &mut |_| true);
        let own = own.unwrap().id.unwrap();
        world.rows = read_rows(&world.store.0, &target.id).unwrap();
        world.saved();
        world.rows.pop();
        world.save();
        deploy(&mut world);
        build(&world, &["E"]).unwrap();
        keep(&mut world);
        let sql = "SELECT 1 FROM variants WHERE id=?1";
        assert!(world.store.0.prepare(sql).unwrap().exists([own]).unwrap());
        // The one before is still in the game.
        assert_eq!(builds(&world).len(), 3);
        deploy(&mut world);
        assert_eq!(builds(&world).len(), 2);
    }

    #[test]
    fn a_profile_from_before_gets_the_build_that_is_there() {
        let mut world = world();
        let mut events = Vec::new();
        for preset in ["A", "B", "C", "D"] {
            build(&world, &[preset]).unwrap();
            keep(&mut world);
            let sql = "SELECT MAX(id) FROM events WHERE kind='profile'";
            let last = world.store.2.db().query_row(sql, [], |r| r.get(0));
            events.push(last.unwrap());
        }
        let now = world.rows.last().unwrap().variant_id.clone();
        world.rows.pop();
        world.save();
        let target = world.target();
        let moment = |event| crate::history::Moment {
            profile_id: target.id.clone(),
            event: Some(event),
        };
        // Nobody knows what was chosen for the first one, so it is the newest that there is.
        let sql = "UPDATE replaced SET list=NULL WHERE added=(SELECT MIN(added) FROM replaced)";
        assert_eq!(world.store.0.execute(sql, []).unwrap(), 1);
        let first = world
            .store
            .restore_profile(target.clone(), &moment(events[0]))
            .unwrap();
        assert_eq!(first.missing, [""; 0]);
        assert_eq!(first.newer, ["Outfits Output"]);
        let rows = &first.workspace.profiles[0].rows;
        assert_eq!((rows.len(), &rows.last().unwrap().variant_id), (3, &now));

        // The next one is made again after the next deployment.
        world.rows.clone_from(rows);
        world.saved();
        let target = world.target();
        let second = world.store.restore_profile(target, &moment(events[1]));
        let second = second.unwrap();
        assert_eq!((second.missing.len(), second.newer.len()), (0, 0));
        world.rows.clone_from(&second.workspace.profiles[0].rows);
        world.saved();
        deploy(&mut world);
        let (target, build) = (world.target(), update::Build::Without);
        let programs = [stand_in(), None, None];
        let done = world
            .store
            .update(programs, &target, build, None, &mut |_| true);
        assert_eq!(json!(done.unwrap())["made"], "outfits");
        world.rows = read_rows(&world.store.0, "default").unwrap();
        world.saved();
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "B: iron");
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
    fn says_which_mod_hides_an_outfit() {
        let mut world = world();
        build(&world, &["Mine"]).unwrap();
        keep(&mut world);
        deploy(&mut world);
        assert_eq!(ask(&world, &["Mine"]).unwrap()["hidden"], json!({}));
        // Somebody picked the file of the mod in Conflicts.
        let iron = &world.rows[0].variant_id;
        let sql =
            "INSERT INTO file_winners(profile_id,path_key,variant_id) VALUES('default',?1,?2)";
        world.store.0.execute(sql, [IRON, iron]).unwrap();
        deploy(&mut world);
        assert_eq!(read(&world, IRON), "iron");
        let hidden = &ask(&world, &["Mine"]).unwrap()["hidden"];
        assert_eq!(hidden, &json!({ "meshes\\iron\\robe": "Iron 1" }));
        // A build that is not deployed yet is hidden by nobody.
        world
            .store
            .0
            .execute("DELETE FROM file_winners", [])
            .unwrap();
        deploy(&mut world);
        build(&world, &["Other"]).unwrap();
        keep(&mut world);
        assert_eq!(read(&world, IRON), "Mine: iron");
        assert_eq!(ask(&world, &["Other"]).unwrap()["hidden"], json!({}));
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
        assert_eq!(again["hidden"], json!({}));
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
    fn the_program_learns_which_archives_the_game_loads() {
        let mut world = world();
        let esp = plugin(0, &["Skyrim.esm"]);
        for (name, file) in [("Linen", "Linen.esp"), ("Wool", "Wool.esp")] {
            let archive = file.replace("esp", "bsa");
            world.add(name, &[(file, &esp), (&archive, name.as_bytes())]);
        }
        deploy(&mut world);
        let given = |world: &World, what: &str| -> Vec<String> {
            let all = ask(world, &["Mine"]).unwrap();
            let lines = all[format!("{what} given")].as_str().unwrap().lines();
            lines.map(str::to_owned).collect()
        };
        let plugins = given(&world, "plugins");
        assert_eq!(plugins, ["Skyrim.esm", "Linen.esp", "Wool.esp"]);
        let mods = given(&world, "mods");
        assert!(mods.contains(&"Linen.bsa\tLinen 1".into()), "{mods:?}");
        let line = |name: &str, enabled| Line {
            name: name.into(),
            enabled,
        };
        let order = vec![line("Wool.esp", true), line("Linen.esp", false)];
        world.plugins(Some(order)).unwrap();
        deploy(&mut world);
        assert_eq!(given(&world, "plugins"), ["Skyrim.esm", "Wool.esp"]);
    }

    #[test]
    fn the_program_learns_the_mods_in_their_order_and_all_answers() {
        let mut world = world();
        let presets = "CalienteTools/BodySlide/SliderPresets";
        let mine = format!("{presets}/Mine.xml");
        let files: [(&str, &[u8]); 5] = [
            (&mine, b"mine"),
            ("textures/a.dds", b"other"),
            // These can be clothes without files for BodySlide.
            ("Meshes/Old/Coat_1.nif", b"coat"),
            ("Meshes/Old/Coat_0.nif", b"coat"),
            ("Meshes/FaceGenData/a_1.nif", b"face"),
        ];
        world.add("Mine", &files);
        world.add(
            "Iron again",
            &[(&format!("{SETS}/iron.osp"), IRON.as_bytes())],
        );
        deploy(&mut world);
        let mods = |world: &World| {
            let all = ask(world, &["Mine"]).unwrap();
            let lines = all["mods given"].as_str().unwrap().lines();
            let line = |line: &str| {
                line.trim_start_matches("CalienteTools/BodySlide/")
                    .to_owned()
            };
            // The finished meshes of these mods, which have files for BodySlide.
            let lines = lines.filter(|line| !line.contains("/robe_1.nif\t"));
            lines.map(line).collect::<Vec<_>>()
        };
        let (silk, mine) = (
            "SliderSets/silk.osp\tShapes 1",
            "SliderPresets/Mine.xml\tMine 1",
        );
        let coat = "Meshes/Old/Coat_1.nif\tMine 1";
        let iron = "SliderSets/iron.osp\tIron again 1";
        assert_eq!(mods(&world), [silk, mine, coat, iron]);
        world.rows.rotate_right(1);
        world.save();
        deploy(&mut world);
        // Now the first mod with these outfits wins again.
        let iron = "SliderSets/iron.osp\tShapes 1";
        assert_eq!(mods(&world), [iron, silk, mine, coat]);

        let own = Answers {
            sets: vec!["Iron 3BA".into()],
            prefer: vec!["physics".into(), "no-heels".into()],
            leave: vec!["meshes\\silk\\robe".into()],
            off: vec![("Iron 3BA".into(), "No Hood".into())],
            ..answers(&["Mine"])
        };
        let all = world.store.outfits(stand_in(), &world.target(), &own);
        let mut all = all.unwrap();
        let program = all.rest["answers"].as_array().unwrap().iter();
        let program: Vec<_> = program.map(|one| one.as_str().unwrap()).collect();
        let expected = "--body 3BA --preset 3BA=Mine --prefer physics --prefer no-heels";
        assert_eq!(program.join(" "), expected);
        let given = "set\tIron 3BA\nleave\tmeshes\\silk\\robe\noff\tIron 3BA\tNo Hood\n";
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
        let answers = answers(&["Mine"]);
        let (mut asked, mut last) = (0, (0, 0));
        let stopped = world
            .store
            .build_outfits(stand_in(), None, &target, &answers, &mut |now| {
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
        let mut world = world();
        let odd = (format!("{SETS}/Odd.osp"), "meshes/odd/robe_1.nif");
        world.add("Odd", &[(&odd.0, odd.1.as_bytes())]);
        deploy(&mut world);
        let (target, answers) = (world.target(), answers(&["Mine"]));
        let build = |yes: Option<&Path>| {
            let store = &world.store;
            let built = store.build_outfits(stand_in(), yes, &target, &answers, &mut |_| true);
            built
                .map(|all| all.waiting())
                .map_err(|failure| failure.code)
        };
        let own = world.store.outfits_start(&target).unwrap();
        assert!(own.ends_with(BODYSLIDE));
        let other = own.with_file_name("Other.exe");
        assert_eq!(build(Some(&other)), Err("STALE_TOOL"));
        let written = world.store.outfits_folder(&target).unwrap();
        assert_eq!(fs::read_dir(&written).unwrap().count(), 0);
        // Without a yes, all others are built.
        assert_eq!(build(None), Ok(1));
        let is_there = |mesh: &str| written.join(mesh).exists();
        assert_eq!((is_there(SILK), is_there(odd.1)), (true, false));
        assert_eq!(build(Some(&own)), Ok(0));
        assert_eq!((is_there(SILK), is_there(odd.1)), (true, true));
        // It is another one by the time of the yes.
        let new = own.with_file_name("BodySlide.exe");
        fs::copy(&own, &new).unwrap();
        assert_eq!(build(Some(&own)), Err("STALE_TOOL"));
        assert_eq!(build(Some(&new)), Ok(0));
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
