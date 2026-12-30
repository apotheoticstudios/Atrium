//! Tools that come in an archive but must not be in Data: SSEEdit, and DynDOLOD with TexGen.
//!
//! - Their archive is a version in the library whose ID begins with `tool-`. No profile ever has it.
//! - Setting one up copies its files to `<base>/<name>/<version>`. The base is `Atrium Tools` at the
//!   top of the drive that has the library, or in a folder that the user chose. A copy has another
//!   name until it is complete.
//! - `tools.json` in the library knows which folders Atrium made and what it put there. Without
//!   it, they are folders like any other, and Atrium never deletes one of those.
//! - What the two DynDOLOD programs write goes to `<base>/Output/<profile>`, because they refuse to
//!   write into AppData, where the library usually is.
//! - A program of these kinds that the user added stays as it is, and nothing is asked about it.
use super::{
    from_mods, install,
    tools::{self, recognise, startable},
};
use crate::{
    check,
    folders::{free, key, safe},
    journal::{hand_over_folder, retry},
    library::{self, object, PROGRAM},
    logs,
    path_key::{fold, plain_path},
    preview::{digest, real_directory},
    runs::{made_from, Places, MADE},
    unpack::{self, Room},
    Failure, Progress, Result, Store, Target,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

const BOOK: &str = "tools.json";
/// The folder for all of them.
pub const FOLDER: &str = "Atrium Tools";
const OUTPUT: &str = "Output";
const BACKUPS: &str = "Backups";
/// How a folder begins that is not complete, or that is about to go.
const STAGE: &str = ".atrium-";
/// Where DynDOLOD keeps what its documentation lets people take to a new version.
const PRESETS: &str = "edit scripts/dyndolod/presets/";
const SETTINGS: [&str; 2] = [
    "edit scripts/dyndolod/dyndolod_sse.ini",
    "edit scripts/dyndolod/texgen_sse.ini",
];
/// Their mods on Nexus Mods.
const RESOURCES: u32 = 52897;
const LIBRARY: u32 = 97720;

const GONE: Failure = Failure::new(
    "NO_PROGRAM_HERE",
    "This version is no longer in the library. Download it again.",
);
const DAMAGED: Failure = Failure::new(
    "DAMAGED_PROGRAM",
    "The library has lost or damaged a file of this tool. Download it again.",
);

/// Which of these an executable belongs to. TexGen and DynDOLOD are in one archive.
pub(crate) fn kind(program: &Path) -> Option<&'static str> {
    Some(match recognise(program)?.kind {
        "xedit" => "xedit",
        "dyndolod" | "texgen" => "dyndolod",
        _ => return None,
    })
}
pub(crate) fn is_for_data(program: &Path) -> bool {
    recognise(program).is_some_and(|known| from_mods::KINDS.contains(&known.kind))
}
fn name_of(kind: &str) -> &'static str {
    match kind {
        "xedit" => "SSEEdit",
        _ => "DynDOLOD",
    }
}

/// A folder that Atrium made.
#[derive(Clone, Debug, Deserialize, Serialize)]
struct Made {
    path: PathBuf,
    kind: String,
    /// The version in the library that it comes from.
    variant: String,
    version: String,
    /// The digests of what Atrium put there, by key.
    files: BTreeMap<String, String>,
}
impl Made {
    /// The folder with the tools of all names.
    fn base(&self) -> Option<&Path> {
        self.path.parent()?.parent()
    }
    fn is_there(&self) -> bool {
        real_directory(&self.path)
    }
    /// The same files as `look` finds, as whole paths.
    fn strange(&self) -> Result<Vec<String>> {
        let folder = PathBuf::from(plain_path(&self.path.to_string_lossy()));
        let whole = |file: &String| {
            file.split('/')
                .fold(folder.clone(), |all, part| all.join(part))
        };
        let files = self.look()?.0;
        Ok(files
            .iter()
            .map(|file| whole(file).display().to_string())
            .collect())
    }
    /// The files that are not as Atrium put them there, and whether one that it runs with is gone.
    fn look(&self) -> Result<(Vec<String>, bool)> {
        let list = atrium_scan::list(&self.path, |_| false, |_| true);
        let list = list.map_err(|failure| Failure {
            code: failure.code,
            message: failure.message,
        })?;
        if let Some(gap) = list.gaps.first() {
            return Err(Failure::new(
                "UNREADABLE",
                "Atrium cannot look into this folder. Check its permissions.",
            )
            .about(&gap.path));
        }
        let (mut own, mut left) = (Vec::new(), self.files.clone());
        for (folder, files) in &list.folders {
            for file in files {
                let path = match folder.as_str() {
                    "" => file.name.to_string(),
                    folder => format!("{folder}/{}", file.name),
                };
                let put = left.remove(&fold(&path));
                let same = || digest(&self.path.join(&path)) == put;
                if file.link || put.is_none() || !same() {
                    own.push(path);
                }
            }
        }
        own.sort();
        let runs = |key: &str| key.ends_with(".exe") || key.ends_with(".dll");
        let broken = !left.is_empty() || own.iter().any(|path| runs(&fold(path)));
        Ok((own, broken))
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Book {
    /// Where the user wants them, if not in the usual place.
    base: Option<PathBuf>,
    folders: Vec<Made>,
    /// Folders that were not complete, or not gone, the last time.
    stages: BTreeSet<PathBuf>,
}
impl Book {
    fn read(library: &Path) -> Self {
        let text = fs::read(library.join(BOOK)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }
    fn write(&self, library: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(library.join("staging"))?;
        file.write_all(&serde_json::to_vec(self).expect("plain data"))?;
        file.as_file().sync_all()?;
        file.persist(library.join(BOOK))
            .map_err(|error| error.error)?;
        Ok(())
    }
    /// The folder that has this program. Its path is as Windows resolves it.
    fn of(&self, program: &Path) -> Option<&Made> {
        self.folders
            .iter()
            .find(|made| program.starts_with(&made.path))
    }
    /// Deletes what a stopped operation left behind.
    fn sweep(&mut self) {
        self.stages.retain(|stage| {
            let name = stage.file_name().unwrap_or_default().to_string_lossy();
            let ours = name.starts_with(STAGE) && real_directory(stage);
            if ours {
                if let Err(error) = fs::remove_dir_all(stage) {
                    logs::error(format!("Tools cleanup: {error}"));
                }
            }
            ours && stage.exists()
        });
    }
}

/// An archive in the library that is a tool.
#[derive(Debug, PartialEq, Serialize)]
pub struct Program {
    /// Its version in the library.
    pub id: String,
    /// "xedit", or "dyndolod" with TexGen.
    pub kind: &'static str,
    pub name: &'static str,
    pub version: String,
    /// Where it would go. None if the user has to choose that.
    pub folder: Option<String>,
    /// The version that is set up now.
    pub from: Option<String>,
}
#[derive(Debug, Default, Serialize)]
pub struct Programs {
    /// Those that can be set up, without the versions that are. The page knows which are newer.
    pub offers: Vec<Program>,
    /// What each tool lacks before it should run, by its ID. The most important one comes first:
    /// "visual", "dotnet", "resources", "dll", "texgen" if that has to run, and "deploy".
    pub lacks: BTreeMap<String, Vec<&'static str>>,
    /// What the last runs of TexGen made and the profile still has on, by the ID of the tool. It must
    /// be off while that runs again.
    pub old: BTreeMap<String, String>,
}
/// What setting up a tool did.
#[derive(Debug, Serialize)]
pub struct SetUp {
    pub name: &'static str,
    pub folder: String,
    /// Settings of the old version that are not in the new one.
    pub left: Vec<String>,
}
/// The folders of a tool that Atrium made.
#[derive(Debug, Serialize)]
pub struct ToolFolders {
    pub kind: &'static str,
    pub folders: Vec<String>,
    /// The files in them that Atrium did not put there, or that changed since.
    pub files: Vec<String>,
}

/// What DynDOLOD needs of Windows and does not find there: the Visual C++ Redistributable and the
/// .NET Desktop Runtime 10, both for x64. `files` is `Program Files`.
pub fn runtimes(windows: &Path, files: &Path, arm: bool) -> Vec<&'static str> {
    let system = windows.join("System32");
    let parts = ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"];
    let visual = parts.iter().all(|file| system.join(file).is_file());
    // Windows for ARM has the one for x64 in a folder of its own.
    let dotnet = files.join(if arm { "dotnet/x64" } else { "dotnet" });
    let desktop = fs::read_dir(dotnet.join("shared/Microsoft.WindowsDesktop.App"));
    let mut versions = desktop.into_iter().flatten().flatten();
    let desktop = versions.any(|entry| entry.file_name().to_string_lossy().starts_with("10."));
    let lacks = [("visual", visual), ("dotnet", desktop)];
    let lacks = lacks.into_iter().filter(|(_, there)| !there);
    lacks.map(|(name, _)| name).collect()
}
/// The usual place: at the top of the drive that has the library. Other systems let nobody write
/// there.
fn usual(library: &Path, places: &Places) -> Option<PathBuf> {
    let top = library.ancestors().last().filter(|_| cfg!(windows));
    let top = top.map(|top| top.join(FOLDER));
    places.programs.clone().or(top)
}

fn placed(reason: String) -> Failure {
    Failure {
        code: "TOOL_PLACE",
        message: format!("{reason} Choose another folder, such as one at the top of a drive.")
            .into(),
    }
}
/// The path as Windows resolves it, also if its end is not there yet.
fn resolved(path: &Path) -> PathBuf {
    for up in path.ancestors() {
        if let Ok(real) = up.canonicalize() {
            let rest = path.strip_prefix(up).expect("one of its ancestors");
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    path.to_owned()
}
/// Why these tools do not work in a folder, as their documentation says.
fn refusal(base: &Path, places: &Places) -> Option<String> {
    let base = resolved(base);
    let known = places.refused.iter();
    if let Some((_, name)) = known
        .clone()
        .find(|(folder, _)| base.starts_with(resolved(folder)))
    {
        return Some(format!(
            "This folder is in {name}, where these tools do not work."
        ));
    }
    let named = |name: &str| {
        let mut parts = base.components();
        parts.any(|part| part.as_os_str().eq_ignore_ascii_case(name))
    };
    if named("steamapps") {
        return Some("This folder belongs to Steam, where these tools do not work.".into());
    }
    let managers = [
        "ModOrganizer.exe",
        "ModOrganizer.ini",
        "__vortex_staging_folder",
        "Vortex.exe",
    ];
    let mut above = base.ancestors();
    if above.any(|folder| managers.iter().any(|file| folder.join(file).exists())) {
        return Some("This folder belongs to a mod manager, where these tools do not work.".into());
    }
    None
}

impl Store {
    /// Whether Atrium made the folder of a program.
    pub(super) fn made_programs(&self) -> impl Fn(&Path) -> bool {
        let book = Book::read(&self.1);
        move |program| book.of(program).is_some()
    }
    /// The folder with what a tool of a folder of Atrium's writes, or that it keeps backups in.
    pub(crate) fn program_folder(
        &self,
        program: &Path,
        profile: Option<&str>,
    ) -> Result<Option<PathBuf>> {
        let book = Book::read(&self.1);
        let Some((base, made)) = book.of(program).and_then(|made| Some((made.base()?, made)))
        else {
            return Ok(None);
        };
        let folder = match profile {
            Some(id) => base.join(OUTPUT).join(id),
            None => base.join(name_of(&made.kind)).join(BACKUPS),
        };
        fs::create_dir_all(&folder)?;
        // A link could lead anywhere.
        Ok((folder.canonicalize()? == folder).then_some(folder))
    }

    fn refused_here(&self, base: &Path, places: &Places) -> Result<()> {
        if let Some(reason) = refusal(base, places) {
            return Err(placed(reason));
        }
        let base = resolved(base);
        let deployed: Option<String> = self
            .0
            .query_row("SELECT folder FROM deployment", [], |r| r.get(0))
            .optional()?;
        let game = self.selected_game()?.map(|game| game.folder);
        for folder in [game, deployed].into_iter().flatten() {
            if base.starts_with(resolved(Path::new(&folder))) {
                return Err(placed(
                    "This folder is in the one of the game, where these tools do not work.".into(),
                ));
            }
        }
        if base.starts_with(resolved(&self.1)) {
            return Err(placed("This folder is in the library of Atrium.".into()));
        }
        Ok(())
    }

    /// The tools of these kinds in the list, with their IDs.
    fn listed_programs(&self) -> Result<Vec<(String, PathBuf)>> {
        let mut query = self.0.prepare("SELECT id,path FROM local_tools")?;
        let tools = query.query_map([], |r| {
            Ok((r.get(0)?, PathBuf::from(r.get::<_, String>(1)?)))
        })?;
        let tools = tools.collect::<rusqlite::Result<Vec<_>>>()?;
        let ours = |(_, path): &(String, PathBuf)| kind(path).is_some();
        Ok(tools.into_iter().filter(ours).collect())
    }
    /// Which program a version is.
    fn kind_in(&self, id: &str) -> Result<Option<&'static str>> {
        if !id.starts_with(PROGRAM) {
            return Ok(None);
        }
        let mut query = self.0.prepare(
            "SELECT display_path FROM variant_files
             WHERE variant_id=?1 AND path_key LIKE '%.exe' AND path_key NOT LIKE '%/%'",
        )?;
        let files = query.query_map([id], |r| r.get::<_, String>(0))?;
        let files = files.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(files.iter().find_map(|file| kind(Path::new(file))))
    }

    /// What there is to set up, and what the tools in the list lack in a profile.
    pub fn programs(&mut self, target: &Target, places: &Places) -> Result<Programs> {
        check(&self.0, target)?;
        let mut book = Book::read(&self.1);
        if !book.stages.is_empty() {
            // Whoever is at work with one of them has the lock.
            if let Some(_guard) = library::spare_lock(&self.1)? {
                book = Book::read(&self.1);
                book.sweep();
                book.write(&self.1)?;
            }
        }
        let tools = self.listed_programs()?;
        let mut all = Programs::default();
        let usual = usual(&self.1, places);
        let base = book.base.as_deref().or(usual.as_deref());
        let base = base.filter(|base| self.refused_here(base, places).is_ok());
        let versions = {
            let sql = "SELECT id,version FROM variants WHERE id LIKE ?1||'%' ORDER BY rowid DESC";
            let mut query = self.0.prepare(sql)?;
            let rows = query.query_map([PROGRAM], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<(String, String)>>>()?
        };
        for (id, version) in versions {
            let Some(kind) = self.kind_in(&id)? else {
                continue;
            };
            let mut same = tools
                .iter()
                .filter(|(_, path)| self::kind(path) == Some(kind));
            let made: Option<Vec<_>> = same.try_fold(Vec::new(), |mut made, (_, path)| {
                made.push(book.of(path)?);
                Some(made)
            });
            // Somebody added one without Atrium.
            let Some(made) = made else { continue };
            if made.iter().any(|made| made.variant == id) {
                continue;
            }
            all.offers.push(Program {
                id,
                kind,
                name: match kind {
                    "xedit" => "SSEEdit",
                    _ => "DynDOLOD and TexGen",
                },
                version,
                folder: base.map(|base| {
                    let folder = base.join(name_of(kind));
                    plain_path(&folder.to_string_lossy())
                }),
                from: made.first().map(|made| made.version.clone()),
            });
        }

        let deployed = self.deployment_state()?.has(target);
        for (id, path) in tools {
            if book.of(&path).is_none() {
                continue;
            }
            let own = tools::kind_of(&path);
            let mut lacks = Vec::new();
            if self::kind(&path) == Some("dyndolod") {
                lacks.extend(places.lacks.iter().copied());
            }
            let texgen = self.output_of(&target.id, "texgen")?;
            match own {
                Some("texgen") => {
                    if let Some((variant, true)) = texgen {
                        all.old.insert(id.clone(), variant);
                    }
                }
                Some("dyndolod") => {
                    if !self.has_mod(&target.id, RESOURCES, "%dyndolod resources%", "")? {
                        lacks.push("resources");
                    }
                    if !self.has_mod(&target.id, LIBRARY, "", "skse/plugins/dyndolod.dll")? {
                        lacks.push("dll");
                    }
                    match texgen {
                        Some((_, true)) if deployed => (),
                        Some((_, true)) => lacks.push("deploy"),
                        _ => lacks.push("texgen"),
                    }
                }
                _ => (),
            }
            if !lacks.is_empty() {
                all.lacks.insert(id, lacks);
            }
        }
        Ok(all)
    }
    /// Whether a mod is on in a profile, by its page, by what its name is like, or by a file.
    fn has_mod(&self, profile: &str, page: u32, name: &str, file: &str) -> Result<bool> {
        let sql = "SELECT EXISTS(SELECT 1 FROM profile_mods p JOIN variants v ON v.id=p.variant_id
             LEFT JOIN nexus_files n ON n.variant_id=v.id
             WHERE p.profile_id=?1 AND p.enabled AND (n.mod_id=?2 OR v.name LIKE ?3 OR EXISTS(
                 SELECT 1 FROM variant_files f WHERE f.variant_id=v.id AND f.path_key=?4)))";
        let args = params![profile, page, name, file];
        Ok(self.0.query_row(sql, args, |r| r.get(0))?)
    }
    /// The version in a profile that a kind of tool made there, and whether it is on.
    pub(crate) fn output_of(&self, profile: &str, kind: &str) -> Result<Option<(String, bool)>> {
        let mut names: HashSet<String> = {
            let db = self.2.db();
            let sql = "SELECT DISTINCT subject FROM events WHERE kind='tool' AND profile_id=?1
                 AND json_extract(details,'$.tool')=?2";
            let mut query = db.prepare(sql)?;
            let rows = query.query_map([profile, kind], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        names.extend(tools::name_of(kind).map(str::to_owned));
        let files: HashSet<_> = names.iter().map(|name| made_from(name)).collect();
        let sql = "SELECT p.variant_id,p.enabled,a.filename FROM profile_mods p
             JOIN archives a USING(variant_id)
             WHERE p.profile_id=?1 AND p.variant_id LIKE ?2||'%' ORDER BY p.enabled DESC,p.position DESC";
        let mut query = self.0.prepare(sql)?;
        let rows = query.query_map([profile, MADE], |r| {
            Ok(((r.get(0)?, r.get(1)?), r.get::<_, String>(2)?))
        })?;
        for row in rows {
            let (version, file) = row?;
            if files.contains(&file) {
                return Ok(Some(version));
            }
        }
        Ok(None)
    }

    /// Gives a tool from the library a folder of its own and adds it to the list, or changes the
    /// tools of its old version to the new one. `picked` is where the user wants it.
    pub fn set_up_program(
        &mut self,
        id: &str,
        picked: Option<&Path>,
        places: &Places,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<SetUp> {
        let progress: &mut unpack::Report<'_> = &mut progress;
        let kind = self.kind_in(id)?.ok_or(GONE)?;
        let sql = "SELECT version FROM variants WHERE id=?1";
        let version: String = self.0.query_row(sql, [id], |r| r.get(0))?;
        let subject = format!("{} {version}", name_of(kind));
        let mut event = self.2.begin("setup", &subject, None);
        event.detail("variantId", id);
        let result = self.make_program(id, kind, &version, picked, places, progress);
        event.end(result)
    }
    fn make_program(
        &mut self,
        id: &str,
        kind: &'static str,
        version: &str,
        picked: Option<&Path>,
        places: &Places,
        progress: &mut unpack::Report<'_>,
    ) -> Result<SetUp> {
        let _guard = library::wait(&self.1, progress)?;
        let mut book = Book::read(&self.1);
        book.sweep();
        let tools = self.listed_programs()?;
        let tools: Vec<_> = tools
            .into_iter()
            .filter(|(_, path)| self::kind(path) == Some(kind))
            .collect();
        if tools.iter().any(|(_, path)| book.of(path).is_none()) {
            return Err(Failure::new(
                "TOOL_THERE",
                "You added this tool yourself. Remove it from the list first.",
            ));
        }
        let old = tools.first().and_then(|(_, path)| book.of(path)).cloned();

        // Somebody can have removed it from the list and kept the folder.
        let kept = book.folders.iter().find(|made| {
            made.variant == id && made.is_there() && made.look().is_ok_and(|(_, broken)| !broken)
        });
        let kept = kept.filter(|_| picked.is_none()).cloned();
        let mut left = Vec::new();
        let made = if let Some(made) = kept {
            made
        } else {
            let base = match (picked, &book.base, &usual(&self.1, places)) {
                (Some(picked), ..) if picked.file_name().is_some_and(|name| name == FOLDER) => {
                    picked.to_owned()
                }
                (Some(picked), ..) => picked.join(FOLDER),
                (_, Some(base), _) | (_, None, Some(base)) => base.clone(),
                _ => return Err(placed("Atrium cannot choose a folder here.".into())),
            };
            self.refused_here(&base, places)?;
            let folder = base.join(name_of(kind));
            let failed = |error: std::io::Error| match error.kind() {
                ErrorKind::StorageFull => error.into(),
                _ => {
                    logs::error(format!("Folder for tools: {error}"));
                    let base = plain_path(&base.to_string_lossy());
                    placed(format!("Atrium cannot write to {base}."))
                }
            };
            fs::create_dir_all(&folder).map_err(failed)?;
            let folder = folder.canonicalize().map_err(failed)?;
            // A link on the way there can lead to such a place as well.
            self.refused_here(&folder, places)?;
            let stage = tempfile::Builder::new()
                .prefix(STAGE)
                .tempdir_in(&folder)
                .map_err(failed)?;
            book.stages.insert(stage.path().to_owned());
            book.write(&self.1)?;

            let files = self.copy_program(id, stage.path(), progress)?;
            if let Some(old) = old.as_ref().filter(|old| old.is_there()) {
                left = carry_over(old, stage.path(), &files)?;
            }
            // The drive has all of it before anything says so.
            let last = File::options()
                .write(true)
                .create_new(true)
                .open(stage.path().join(".done"))?;
            last.sync_all()?;
            drop(last);
            fs::remove_file(stage.path().join(".done"))?;
            hand_over_folder(stage.path())?;

            let mut taken = HashSet::from([key(BACKUPS)]);
            for entry in fs::read_dir(&folder)? {
                taken.insert(key(&entry?.file_name().to_string_lossy()));
            }
            let made = Made {
                path: folder.join(free(&safe(version), &mut taken)),
                kind: kind.into(),
                variant: id.into(),
                version: version.into(),
                files,
            };
            if picked.is_some() {
                book.base = Some(base);
            }
            book.folders.push(made.clone());
            book.write(&self.1)?;
            // From here on it stays, or goes with the next look at the book.
            let stage = stage.keep();
            if let Err(error) = retry(|| fs::rename(&stage, &made.path)) {
                book.folders.pop();
                book.sweep();
                book.write(&self.1)?;
                return Err(error.into());
            }
            hand_over_folder(&folder)?;
            book.stages.remove(&stage);
            book.write(&self.1)?;
            made
        };

        let programs = programs_in(&made)?;
        let tx = self.0.transaction()?;
        // The name, place, pin and arguments of what is in the list stay as the user has them.
        for (tool, old) in &tools {
            let same = made.path.join(old.file_name().unwrap_or_default());
            let known = recognise(old).map(|known| known.name);
            let new = match startable(&same).filter(|_| install::regular(&same)) {
                Some(_) => Some(&same),
                None => known.and_then(|name| programs.get(name)),
            };
            if let Some(path) = new.and_then(|path| path.to_str()) {
                let sql = "UPDATE OR IGNORE local_tools SET path=?2 WHERE id=?1";
                tx.execute(sql, params![tool, path])?;
            }
        }
        if tools.is_empty() {
            // The order in which they run.
            for own in ["xedit", "texgen", "dyndolod"] {
                let name = tools::name_of(own).expect("a known tool");
                if let Some(program) = programs.get(name) {
                    let known = recognise(program).ok_or(DAMAGED)?;
                    let path = program.to_str().ok_or(DAMAGED)?;
                    from_mods::add_row(&tx, known.name, path, tools::own_arguments(known))?;
                }
            }
        }
        tx.commit()?;
        Ok(SetUp {
            name: match kind {
                "xedit" => "SSEEdit",
                _ => "DynDOLOD and TexGen",
            },
            folder: plain_path(&made.path.to_string_lossy()),
            left,
        })
    }

    /// Copies the files of a version out of the library, and reads each one again on the way.
    fn copy_program(
        &self,
        id: &str,
        stage: &Path,
        progress: &mut unpack::Report<'_>,
    ) -> Result<BTreeMap<String, String>> {
        let files = self.list_files(id)?;
        let total = files.iter().map(|file| file.bytes).sum();
        let room = Room::new(stage, total)?;
        let (mut put, mut done) = (BTreeMap::new(), 0);
        for file in files {
            unpack::report(progress, "Copying files", done, total)?;
            let Some((path, key)) = crate::path_key::check_path(&file.path, false) else {
                return Err(DAMAGED);
            };
            let blob = object(&self.1, &file.digest, false)?;
            let copy = || -> Result<bool> {
                let mut input = match File::open(&blob) {
                    Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
                    input => input?,
                };
                match unpack::unpack(&mut input, file.bytes, stage) {
                    Ok(copied) if copied == file.digest => Ok(true),
                    Ok(copied) => Ok(fs::remove_file(stage.join(copied)).map(|()| false)?),
                    Err(failure) if failure.code == unpack::damaged().code => Ok(false),
                    Err(failure) => Err(failure),
                }
            };
            if !copy()? {
                self.heal(std::slice::from_ref(&file.digest), progress)?;
                if !copy()? {
                    return Err(DAMAGED);
                }
            }
            let to = stage.join(&path);
            fs::create_dir_all(to.parent().unwrap_or(stage))?;
            retry(|| fs::rename(stage.join(&file.digest), &to))?;
            put.insert(key, file.digest);
            done += file.bytes;
            room.used(file.bytes);
        }
        Ok(put)
    }

    /// The folders that Atrium made for a tool, if no other tool in the list needs them.
    pub fn tool_folders(&self, id: &str) -> Result<Option<ToolFolders>> {
        let book = Book::read(&self.1);
        let tools = self.listed_programs()?;
        let Some(kind) = tools
            .iter()
            .find(|(tool, path)| tool == id && book.of(path).is_some())
            .and_then(|(_, path)| self::kind(path))
        else {
            return Ok(None);
        };
        let shared = |(tool, path): &(String, PathBuf)| {
            tool != id && book.of(path).is_some_and(|made| made.kind == kind)
        };
        if tools.iter().any(shared) {
            return Ok(None);
        }
        let (mut folders, mut files) = (Vec::new(), Vec::new());
        for made in book.folders.iter().filter(|made| made.kind == kind) {
            if made.is_there() {
                files.extend(made.strange()?);
                folders.push(plain_path(&made.path.to_string_lossy()));
            }
        }
        Ok((!folders.is_empty()).then_some(ToolFolders {
            kind,
            folders,
            files,
        }))
    }
    /// Deletes these folders, once no tool in the list needs them. `seen` is what the user saw in
    /// them that is not from Atrium.
    pub fn delete_tool_folders(&mut self, folders: &[String], seen: &[String]) -> Result<()> {
        let mut event = self.2.begin("setup", "Folder of a tool", None);
        event.detail("deleted", folders);
        let result = self.drop_folders(folders, seen);
        event.end(result)
    }
    fn drop_folders(&mut self, folders: &[String], seen: &[String]) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let mut book = Book::read(&self.1);
        let tools = self.listed_programs()?;
        let is = |made: &Made| folders.contains(&plain_path(&made.path.to_string_lossy()));
        let (gone, stay): (Vec<_>, Vec<_>) = book.folders.drain(..).partition(is);
        for made in gone.iter().filter(|made| made.is_there()) {
            let used = tools.iter().any(|(_, path)| path.starts_with(&made.path));
            let real = made.path.canonicalize()?;
            if used || real != made.path {
                return Err(Failure::new(
                    "TOOL_FOLDER_USED",
                    "A tool in the list still needs this folder, so it stays.",
                ));
            }
            if made.strange()?.iter().any(|file| !seen.contains(file)) {
                return Err(Failure::new(
                    "TOOL_FOLDER_CHANGED",
                    "Files in this folder changed in the meantime, so it stays. Delete it yourself if you do not need them.",
                ));
            }
        }
        let mut result = Ok(());
        book.folders = stay;
        for made in gone {
            if !made.is_there() {
                continue;
            }
            let parent = made.path.parent().unwrap_or(&made.path).to_owned();
            let stage = tempfile::Builder::new()
                .prefix(STAGE)
                .tempdir_in(&parent)?
                .keep();
            fs::remove_dir(&stage)?;
            book.stages.insert(stage.clone());
            // A program that still runs keeps all of it.
            if let Err(error) = retry(|| fs::rename(&made.path, &stage)) {
                logs::error(format!("Folder of a tool: {error}"));
                book.stages.remove(&stage);
                book.folders.push(made);
                result = Err(Failure::new(
                    "TOOL_FOLDER_BUSY",
                    "A program uses this folder, so it stays. Close the tool, then delete the folder yourself.",
                ));
                continue;
            }
            book.write(&self.1)?;
            book.sweep();
            // Only empty ones go.
            let _ = fs::remove_dir(&parent);
            let _ = parent.parent().map(fs::remove_dir);
        }
        book.write(&self.1)?;
        result
    }
}

/// The best program of each name in a folder. SSEEdit comes for 32 and for 64 bits.
fn programs_in(made: &Made) -> Result<BTreeMap<&'static str, PathBuf>> {
    let mut best: BTreeMap<&str, (bool, usize, PathBuf)> = BTreeMap::new();
    for entry in fs::read_dir(&made.path)? {
        let path = entry?.path();
        let key = fold(&path.file_name().unwrap_or_default().to_string_lossy());
        let Some(known) = recognise(&path).filter(|_| made.files.contains_key(&key)) else {
            continue;
        };
        let ours = kind(&path) == Some(&*made.kind) && install::regular(&path);
        if !ours || startable(&path).is_none() {
            continue;
        }
        let rank = (!key.contains("64"), known.rank(&path).unwrap_or(usize::MAX));
        let new = (rank.0, rank.1, path);
        match best.get(known.name) {
            Some(old) if *old <= new => (),
            _ => drop(best.insert(known.name, new)),
        }
    }
    if best.is_empty() {
        return Err(DAMAGED);
    }
    Ok(best
        .into_iter()
        .map(|(name, (.., path))| (name, path))
        .collect())
}

/// Takes over what the documentation of DynDOLOD allows: presets that the user made, and its INI
/// files as long as the new version brings the same ones as the old. Answers with what stays behind.
/// The documentation of SSEEdit says nothing. It has its settings in AppData, for all versions.
fn carry_over(old: &Made, stage: &Path, new: &BTreeMap<String, String>) -> Result<Vec<String>> {
    let mut left = Vec::new();
    if old.kind != "dyndolod" {
        return Ok(left);
    }
    for path in old.look()?.0 {
        let key = fold(&path);
        let fits = if key.starts_with(PRESETS) {
            !new.contains_key(&key)
        } else if SETTINGS.contains(&&*key) {
            new.contains_key(&key) && new.get(&key) == old.files.get(&key)
        } else {
            continue;
        };
        let from = old.path.join(&path);
        if !fits || !install::regular(&from) {
            left.push(path);
            continue;
        }
        // The new one can spell its folders in another way.
        let to = stage.join(&path);
        fs::create_dir_all(to.parent().unwrap_or(stage))?;
        fs::copy(&from, &to)?;
    }
    Ok(left)
}

#[cfg(test)]
mod tests;
