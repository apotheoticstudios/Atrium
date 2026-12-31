//! What an archive installs: a plain mod goes into Data as far as it belongs there, a FOMOD asks
//! questions, and so does an archive with several packages. The page shows the questions, and
//! the import evaluates the same answers again.
//!
//! No script of a mod ever runs.
mod choose;
mod config;
mod layout;
pub(crate) use layout::is_known;
mod pictures;
mod suggest;
#[cfg(test)]
mod tests;
mod wizard;
mod xml;

pub use choose::{GroupState, Kind, OptionState, Problem, StepState};
pub use config::{Info, Rule};

use crate::{
    deployment::InData,
    journal::retry,
    launcher::small_text,
    library,
    path_key::fold,
    plugins::{Line, OFFICIAL},
    preview::{at_top, PLUGINS},
    sums::Sums,
    unpack::{
        self,
        kept::{self, Kept},
        Contents, Copied, Member,
    },
    Failure, Progress, Result, Store,
};
use choose::{evaluate, Facts, Plan, State};
use config::{Config, Item};
use pictures::Pictures;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};
use suggest::{Has, Masters, Names, Profile};
use tempfile::TempDir;

/// The largest real installers have a few megabytes.
const MAX_XML: u64 = 8 << 20;
const MAX_IMAGE: u64 = 32 << 20;
/// The name of the copy that is made ahead.
const COPY: &str = "archive";

/// The options chosen in one group. Positions count from 0 in the lists that `inspect_package` returns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub step: usize,
    pub group: usize,
    pub options: Vec<usize>,
    /// What the options are called, for showing a choice later. Not needed to make one.
    #[serde(default)]
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installer {
    /// "fomod", "packages" for folders to choose from, or "plain" without anything to choose.
    pub kind: &'static str,
    pub name: Option<String>,
    pub image: Option<String>,
    pub steps: Vec<StepState>,
    pub problems: Vec<Problem>,
    /// What these choices install.
    pub file_count: usize,
    pub bytes: u64,
}

/// A file or folder of an archive that never gets installed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LeftOut {
    pub path: String,
    pub files: usize,
    pub reason: &'static str,
}

/// A version that comes from the same archive.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub variant_id: String,
    pub name: String,
    pub version: String,
    pub choices: Option<Vec<Choice>>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspection {
    pub filename: String,
    pub bytes: u64,
    pub info: Info,
    pub installer: Installer,
    pub left_out: Vec<LeftOut>,
    pub installed: Vec<Installed>,
}

/// A picture out of an archive, as it is in there.
pub struct Image {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The files of an archive, and the folder that an installer counts from.
pub(crate) struct Files {
    pub list: Vec<Member>,
    /// Their numbers, sorted by key.
    order: Vec<usize>,
    /// The keys of folders that the archive lists, which can be empty.
    folders: HashSet<String>,
    /// The key of that folder with a slash at the end, or nothing.
    base: String,
}
impl Files {
    fn new(list: Vec<Member>, folders: HashSet<String>) -> Self {
        let mut order: Vec<_> = (0..list.len()).collect();
        order.sort_unstable_by(|&a, &b| list[a].key.cmp(&list[b].key));
        Self {
            list,
            order,
            folders,
            base: String::new(),
        }
    }
    fn has_folder(&self, key: &str) -> bool {
        self.folders.contains(&format!("{}{key}", self.base))
    }
    fn file(&self, key: &str) -> Option<usize> {
        let key = format!("{}{key}", self.base);
        let at = self
            .order
            .binary_search_by(|&at| self.list[at].key.cmp(&key));
        Some(self.order[at.ok()?])
    }
    /// The number of the file with this path.
    fn place(&self, path: &str) -> Option<usize> {
        let key = fold(path);
        let at = self
            .order
            .binary_search_by(|&at| self.list[at].key.cmp(&key));
        Some(self.order[at.ok()?])
    }
    /// All files in a folder and the folders in it.
    fn below(&self, folder: &str) -> impl Iterator<Item = usize> + '_ {
        let mut start = format!("{}{folder}", self.base);
        if !folder.is_empty() {
            start.push('/');
        }
        let first = self.order.partition_point(|&at| self.list[at].key < start);
        let rest = self.order[first..].iter().copied();
        rest.take_while(move |&at| self.list[at].key.starts_with(&start))
    }
}

/// An archive that was looked into. It only keeps the list of files and what the installer says,
/// so that every further question about it is quick.
pub struct Package {
    pub path: PathBuf,
    /// Whether it is the library's own copy.
    pub(crate) stored: bool,
    pub filename: String,
    pub(crate) archive: Copied,
    pub(crate) files: Files,
    pub(crate) kind: &'static str,
    config: Config,
    /// What each plugin needs, if an installer asks what to do with them.
    masters: HashMap<usize, Masters>,
    pub(crate) info: Info,
    left_out: Vec<LeftOut>,
    notes: Vec<&'static str>,
    /// Why the installer that the archive has cannot be used.
    refused: Option<Failure>,
    pub(crate) member: Option<Membership>,
    /// Which program it is, if it must not go into Data. Its files are those of its folder then.
    pub(crate) program: Option<&'static str>,
    /// Its files, if finding out the rest took unpacking all of them, or if somebody did it ahead.
    kept: OnceLock<Arc<Kept>>,
    /// The copy for the library, if somebody made it ahead, in a folder like that of `kept`.
    copy: OnceLock<(File, TempDir)>,
    /// Those of the installer, if the archive has to be unpacked to get to them.
    pictures: Option<Pictures>,
}
/// The collection that an archive is installed for. Its other mods answer the conditions of the
/// installer then, instead of those in a profile.
pub(crate) struct Membership {
    pub collection: String,
    /// The load order of whoever made it.
    pub plugins: Vec<Line>,
}

impl Package {
    /// Looks into an archive anywhere on the computer. Reads the whole file once.
    pub fn open(source: &Path, progress: impl FnMut(Progress) -> bool) -> Result<Self> {
        Self::open_in(None, source, None, progress)
    }
    /// Can leave unpacked files in a folder inside `staging` for as long as the package lives, so
    /// that nothing has to unpack them again. See `Store::staging`. Does not read all of a file whose
    /// checksums are known.
    pub fn open_in(
        staging: Option<&Path>,
        source: &Path,
        sums: Option<&Sums>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Self> {
        let known = sums.map(Sums::known);
        let archive = unpack::copy_archive(source, None, known, &mut progress)?;
        let system = std::env::temp_dir();
        let inside = staging.unwrap_or(&system);
        let (files, contents) = unpack::open(source, inside, &mut progress)?;
        Self::read(source, archive, files, contents, staging, &mut progress).map(|read| read.0)
    }

    /// Whether not a single file in it could be for Skyrim. Leaves any doubt to the user.
    pub fn is_foreign(&self) -> bool {
        const GAME: &str =
            "esp esm esl bsa nif dds tga hkx pex psc tri bto btr btt lod fuz lip wav \
            xwm swf seq strings dlstrings ilstrings dll bik jslot osp osd zip 7z rar";
        let known = |key: &str| {
            let end = key.rsplit_once('.').map(|(_, end)| end);
            end.is_some_and(|end| GAME.split_whitespace().any(|known| known == end))
        };
        self.notes.contains(&layout::AS_PACKED) && !self.files.list.iter().any(|f| known(&f.key))
    }

    /// Unpacks and copies the archive before its import, which then only has to move the files.
    /// Does not unpack more than the import could need: an installer often takes a part of a ZIP,
    /// and nobody knows of what as long as somebody `chooses`.
    pub fn unpack(
        &self,
        staging: &Path,
        chooses: bool,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<()> {
        let part = !self.config.steps.is_empty() && (chooses || self.archive.extension == "zip");
        if !part && self.kept.get().is_none() {
            self.unpack_all(staging, &mut progress)?;
        }
        self.importing();
        if self.stored || self.copy.get().is_some() {
            return Ok(());
        }
        let copied = kept::folder(staging).and_then(|folder| {
            let to = folder.1.path().join(COPY);
            let known = self.archive.known();
            let copied = unpack::copy_archive(&self.path, Some(&to), known, &mut progress)?;
            (copied.digest == self.archive.digest)
                .then_some(folder)
                .ok_or(unpack::CHANGED)
        });
        match copied {
            Ok(folder) => drop(self.copy.set(folder)),
            Err(failure) if failure.code == unpack::CANCELLED.code => return Err(failure),
            // The import tries it again, and says why it does not work.
            Err(_) => (),
        }
        Ok(())
    }
    /// Moves the copy that was made ahead to `dest`. Returns whether there was one.
    pub(crate) fn give_copy(&self, dest: &Path) -> bool {
        let Some((_, folder)) = self.copy.get() else {
            return false;
        };
        let from = folder.path().join(COPY);
        let whole = from.metadata().is_ok_and(|m| m.len() == self.archive.bytes);
        whole && retry(|| fs::rename(&from, dest)).is_ok()
    }
    fn unpack_all(&self, staging: &Path, progress: &mut unpack::Report<'_>) -> Result<()> {
        let (files, mut contents) = unpack::open(&self.path, staging, progress)?;
        let sizes = files.iter().map(|file| file.bytes);
        if !sizes.eq(self.files.list.iter().map(|file| file.bytes)) {
            return Err(unpack::CHANGED);
        }
        let bytes = self.archive.bytes;
        contents.keep_all("Extracting files", staging, bytes, progress)?;
        if let Some(kept) = contents.kept {
            let _ = self.kept.set(kept);
        }
        Ok(())
    }
    /// The import looks for the space for its files itself now.
    pub(crate) fn importing(&self) {
        if let Some(kept) = self.kept.get() {
            kept.copying();
        }
    }

    /// The files of the archive, which is also at `path`.
    pub(crate) fn contents(
        &self,
        path: &Path,
        inside: &Path,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Contents> {
        match self.kept.get().filter(|kept| kept.is_whole()) {
            Some(kept) => Ok(kept.into()),
            None => Ok(unpack::open(path, inside, progress)?.1),
        }
    }

    pub(crate) fn read(
        source: &Path,
        archive: Copied,
        files: Vec<Member>,
        mut contents: Contents,
        staging: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<(Self, Contents)> {
        let mut files = Files::new(files, std::mem::take(&mut contents.folders));
        // Archives often have a folder around everything, so the ones nearest to the top count.
        let find = |name: &str| {
            let inner = format!("/{name}");
            let is =
                |&at: &usize| files.list[at].key == name || files.list[at].key.ends_with(&inner);
            let depth = |at: &usize| files.list[*at].key.matches('/').count();
            let mut found: Vec<_> = files.order.iter().copied().filter(is).collect();
            let top = found.iter().map(depth).min();
            found.retain(|at| Some(depth(at)) == top);
            found
        };
        let configs = find("fomod/moduleconfig.xml");
        let several = configs.len() > 1;
        let config = configs.first().copied().filter(|_| !several);
        let info = find("fomod/info.xml").first().copied().filter(|_| !several);
        let script = !find("fomod/script.cs").is_empty();
        let wanted: BTreeSet<_> = [config, info]
            .into_iter()
            .flatten()
            .filter(|&at| files.list[at].bytes <= MAX_XML)
            .collect();
        if let Some(staging) = staging {
            contents.keep(&wanted, staging, archive.bytes, progress)?;
        }
        let loaded = contents.load(&wanted, progress)?;
        let get = |at: Option<usize>| at.and_then(|at| loaded.get(&at));

        let mut package = Self {
            path: source.to_owned(),
            stored: false,
            filename: source
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            archive,
            kind: "fomod",
            config: Config::default(),
            masters: HashMap::new(),
            info: get(info)
                .map(|bytes| config::info(bytes))
                .unwrap_or_default(),
            left_out: Vec::new(),
            notes: Vec::new(),
            refused: None,
            member: None,
            program: None,
            kept: contents
                .kept
                .clone()
                .map(OnceLock::from)
                .unwrap_or_default(),
            copy: OnceLock::new(),
            pictures: None,
            files: Files::new(Vec::new(), HashSet::new()),
        };
        if let Some(at) = config {
            let key = &files.list[at].key;
            files.base = key[..key.len() - "fomod/moduleconfig.xml".len()].to_owned();
            if let Some(config) = get(config).and_then(|bytes| config::read(bytes, &files)) {
                let plugins = files.list.iter().enumerate().filter(|(_, file)| {
                    let name = file.key.rsplit('/').next();
                    name.is_some_and(|name| at_top(name, &PLUGINS))
                });
                let plugins = plugins.map(|(at, _)| at).collect();
                package.masters = suggest::read_masters(&plugins, &contents, progress)?;
                if package.kept.get().is_none() && package.archive.extension != "zip" {
                    let images = config.images().filter_map(|path| files.place(path));
                    let images = images.filter(|&at| files.list[at].bytes <= MAX_IMAGE);
                    let staging = staging.map_or_else(std::env::temp_dir, Path::to_owned);
                    let pictures = Pictures::new(source.to_owned(), images.collect(), staging);
                    package.pictures = Some(pictures);
                }
                package.config = config;
                package.files = files;
                return Ok((package, contents));
            }
            files.base.clear();
            package.refused = Some(wizard::UNREADABLE);
            package.notes.push("The installer of this mod is damaged or empty, so Atrium chose the files by their folders. Check them before you use this mod.");
        } else if several {
            package.notes.push("This archive has several mods with an installer each. Pack each mod as an archive of its own to use its installer.");
        } else if script {
            package.refused = Some(wizard::SCRIPTED);
            package.notes.push("This mod has an installer script, which Atrium does not run. It chose the files by their folders. Check them before you use this mod.");
        }
        // Whatever has an installer is a mod.
        let program = layout::program(&files).filter(|_| package.notes.is_empty());
        if let Some((program, own)) = program {
            package.program = Some(program);
            package.files = files;
            return Ok((package.with_files("plain", own), contents));
        }
        let (kind, config, left_out, unknown) = layout::guess(&files);
        if unknown {
            let packed = |file: &Member| {
                [".zip", ".7z", ".rar"]
                    .iter()
                    .any(|end| file.key.ends_with(end))
            };
            package.notes.push(match files.list.iter().any(packed) {
                true => layout::PACKED_TWICE,
                false => layout::AS_PACKED,
            });
        }
        if left_out.iter().any(|left| left.reason == layout::BESIDE) {
            package.notes.push("This archive has files that may belong beside SkyrimSE.exe. Copy them there yourself if the mod needs them.");
        }
        let package = Self {
            kind,
            config,
            left_out,
            files,
            ..package
        };
        Ok((package, contents))
    }

    pub fn bytes(&self) -> u64 {
        self.archive.bytes
    }

    /// For an archive whose files are where they belong already.
    pub(crate) fn as_is(source: &Path, progress: &mut unpack::Report<'_>) -> Result<Self> {
        let package = Self::open(source, &mut *progress)?;
        let files = package.files.list.iter().map(|file| file.path.clone());
        let files = files.enumerate().collect();
        Ok(package.with_files("plain", files))
    }

    /// Installs the files with these MD5s to the paths beside them, whatever the installer says.
    /// Also returns the paths whose files the archive does not have.
    pub(crate) fn exact(
        self,
        wanted: &[(String, String)],
        staging: &Path,
        progress: &mut unpack::Report<'_>,
    ) -> Result<(Self, Vec<String>)> {
        let mut contents = self.contents(&self.path, staging, progress)?;
        let all = (0..self.files.list.len()).collect();
        contents.keep(&all, staging, self.archive.bytes, progress)?;
        if let Some(kept) = &contents.kept {
            let _ = self.kept.set(kept.clone());
        }
        let known = contents.by_md5(progress)?;
        let (mut found, mut lacking) = (Vec::new(), Vec::new());
        for (path, md5) in wanted {
            match known.get(&md5.to_ascii_lowercase()) {
                Some(&at) => found.push((at, path.clone())),
                None => lacking.push(path.clone()),
            }
        }
        Ok((self.with_files("exact", found), lacking))
    }

    fn with_files(mut self, kind: &'static str, files: Vec<(usize, String)>) -> Self {
        self.files.base.clear();
        let items = files.into_iter().map(|(at, dest)| Item {
            name: dest.clone(),
            source: self.files.list[at].key.clone(),
            dest,
            ..Item::default()
        });
        self.config = Config {
            required: items.collect(),
            ..Config::default()
        };
        self.kind = kind;
        self.left_out.clear();
        self.notes.clear();
        self
    }

    /// Ends everybody who reads or waits for a picture.
    pub fn stop_pictures(&self) {
        if let Some(pictures) = &self.pictures {
            pictures.stop();
        }
    }

    /// One picture of the installer, by a path that `inspect_package` returned. This can take as long
    /// as unpacking everything, but only once for all of them.
    pub fn image(&self, path: &str, mut go_on: impl FnMut() -> bool) -> Result<Image> {
        const NO_IMAGE: Failure = Failure::new(
            "NO_IMAGE",
            "This picture is missing in the archive, too large or damaged.",
        );
        let at = self.files.place(path);
        let at = at
            .filter(|&at| self.files.list[at].bytes <= MAX_IMAGE)
            .ok_or(NO_IMAGE)?;
        let bytes = match (self.kept.get(), &self.pictures) {
            (_, Some(pictures)) => pictures.get(at, go_on)?,
            (kept, _) => {
                let go_on = &mut |_: Progress| go_on();
                // The import can have taken the files away.
                let contents = match kept.filter(|kept| kept.open(at).is_ok()) {
                    Some(kept) => kept.into(),
                    None => unpack::open(&self.path, &std::env::temp_dir(), go_on)?.1,
                };
                contents.load(&BTreeSet::from([at]), go_on)?.remove(&at)
            }
        };
        let bytes = bytes.ok_or(NO_IMAGE)?;
        let mime = match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1A, b'\n', ..] => "image/png",
            [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
            [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => "image/gif",
            [b'B', b'M', _, _, _, _, 0, 0, 0, 0, ..] => "image/bmp",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
            _ => return Err(NO_IMAGE),
        };
        Ok(Image { mime, bytes })
    }
}

impl Store {
    /// Where the library keeps the archive of a version, with its own name and size.
    pub fn stored_archive(&self, id: &str) -> Result<(PathBuf, String, u64)> {
        let (path, filename, archive) = self.find_archive(id)?;
        Ok((path, filename, archive.bytes))
    }
    fn find_archive(&self, id: &str) -> Result<(PathBuf, String, Copied)> {
        let row = self.0.query_row(
            "SELECT digest,bytes,filename FROM archives WHERE variant_id=?1",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)),
        );
        let (digest, bytes, filename) = row.optional()?.ok_or_else(|| {
            Failure::new("MISSING_VERSION", "This version is no longer available.")
        })?;
        let Some((path, extension)) = library::stored(&self.1, &digest)? else {
            return Err(Failure::new(
                "MISSING_ARCHIVE",
                "The library has lost this archive. Import it again to repair it.",
            ));
        };
        let archive = Copied {
            digest,
            bytes,
            extension,
            seen: None,
        };
        Ok((path, filename, archive))
    }
    /// Looks into an archive that is in the library, to install it again with other choices.
    pub fn stored_package(
        &self,
        id: &str,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Package> {
        let (path, filename, archive) = self.find_archive(id)?;
        let staging = self.staging()?;
        let (files, contents) = unpack::open(&path, &staging, &mut progress)?;
        let staging = Some(&*staging);
        let (package, _) = Package::read(&path, archive, files, contents, staging, &mut progress)?;
        Ok(Package {
            stored: true,
            filename,
            ..package
        })
    }

    /// The state of an installer after some choices. Groups without one get what the installer
    /// suggests. File conditions look at the saved mods of `profile`, or of the selected one.
    pub fn inspect_package(
        &self,
        package: &Package,
        profile: Option<&str>,
        choices: &[Choice],
    ) -> Result<Inspection> {
        let plan = self.plan(package, profile, choices)?;
        let files = plan.files.values();
        let mut query = self.0.prepare(
            "SELECT v.id,v.name,v.version,a.choices FROM archives a
             JOIN variants v ON v.id=a.variant_id WHERE a.digest=?1 ORDER BY v.rowid",
        )?;
        let installed = query.query_map([&package.archive.digest], |r| {
            Ok(Installed {
                variant_id: r.get(0)?,
                name: r.get(1)?,
                version: r.get(2)?,
                choices: saved_choices(r.get(3)?),
            })
        })?;
        Ok(Inspection {
            filename: package.filename.clone(),
            bytes: package.archive.bytes,
            info: package.info.clone(),
            installer: Installer {
                kind: package.kind,
                name: package.config.name.clone(),
                image: package.config.image.clone(),
                file_count: plan.files.len(),
                bytes: files.map(|(_, at)| package.files.list[*at].bytes).sum(),
                steps: plan.steps,
                problems: plan.problems,
            },
            left_out: package.left_out.clone(),
            installed: installed.collect::<rusqlite::Result<_>>()?,
        })
    }

    pub(crate) fn plan(
        &self,
        package: &Package,
        profile: Option<&str>,
        choices: &[Choice],
    ) -> Result<Plan> {
        let facts = match package.kind {
            "fomod" => self.facts(package, profile)?,
            _ => Facts::default(),
        };
        let mut plan = evaluate(&package.config, &package.files, &facts, choices)?;
        let notes = package.notes.iter().map(|note| Problem {
            message: (*note).into(),
            blocking: false,
        });
        plan.problems.splice(0..0, notes);
        Ok(plan)
    }

    fn facts(&self, package: &Package, profile: Option<&str>) -> Result<Facts> {
        let config = &package.config;
        let game = self.selected_game()?;
        let game = game.filter(|game| game.valid && game.source != "demo");
        let mut facts = Facts {
            files: HashMap::new(),
            game: game
                .as_ref()
                .and_then(|game| Some(config::version(game.runtime.as_ref()?))),
            script_extender: game.as_ref().map(|game| game.skse),
            advice: Vec::new(),
        };
        let mut first: BTreeSet<_> = OFFICIAL.map(fold).into();
        let game = game.map(|game| PathBuf::from(game.folder));
        if let Some(game) = &game {
            let listed = small_text(&game.join("Skyrim.ccc")).unwrap_or_default();
            first.extend(listed.lines().map(|name| fold(name.trim())));
        }
        let selected;
        let (id, mods, saved) = if let Some(member) = &package.member {
            let mods = "collection_mods m WHERE m.collection_id=?1";
            (Some(&*member.collection), mods, member.plugins.clone())
        } else {
            let query = "SELECT selected_id FROM settings";
            selected = match profile {
                Some(id) => Some(id.to_owned()),
                None => self.0.query_row(query, [], |r| r.get(0))?,
            };
            let saved = selected
                .as_ref()
                .map(|id| self.saved_lines(id))
                .transpose()?;
            let mods = "profile_mods m WHERE m.profile_id=?1 AND m.enabled=1";
            (selected.as_deref(), mods, saved.unwrap_or_default())
        };
        let lines = saved.iter().map(|line| (fold(&line.name), line.enabled));
        let lines: HashMap<_, _> = lines.collect();
        // Every option of “Campfire Patches” is about Campfire, so that says nothing about one.
        let mut names = self.0.prepare(&format!(
            "SELECT name FROM variants v WHERE EXISTS(SELECT 1 FROM {mods} AND m.variant_id=v.id)"
        ))?;
        let names = names.query_map([id], |r| r.get::<_, String>(0))?;
        let mut names = names.collect::<rusqlite::Result<Vec<_>>>()?;
        let title = config.name.as_deref().unwrap_or_default();
        let whole = Names::new(names.iter().map(String::as_str)).find(title);
        let whole: HashSet<_> = whole.into_iter().map(str::to_owned).collect();
        names.retain(|name| !whole.contains(name));

        // Older imports kept a Data folder in front of the path.
        let mut supplier = self.0.prepare(&format!(
            "SELECT v.name FROM variant_files f JOIN variants v ON v.id=f.variant_id
             JOIN {mods} AND m.variant_id=f.variant_id
             AND f.path_key IN (?2,'data/'||?2,'root/data/'||?2) ORDER BY m.position DESC LIMIT 1"
        ))?;
        let mut has = Profile::new();
        let asked = config.asked.iter().map(|(key, name)| (&**key, &**name));
        let wanted: BTreeMap<_, _> = package.needed().into_iter().chain(asked).collect();
        for (key, name) in wanted {
            // A mod of the collection can come later than the ones that look for its plugin.
            let expected = package.member.is_some() && lines.get(key) == Some(&true);
            let supplier = supplier.query_row(params![id, key], |r| r.get::<_, String>(0));
            let supplier = supplier.optional()?;
            let supplied = expected || supplier.is_some();
            let there = match (&game, self.in_data(key)?) {
                // Atrium would put this original back.
                (Some(_), InData::Placed(original)) => original.is_some(),
                (Some(game), InData::Own) => game.join("Data").join(name).is_file(),
                (None, _) => first.contains(key),
            };
            if !supplied && !there {
                continue;
            }
            // The rules of the load order: a new plugin is on if it comes from a mod.
            let on = !at_top(key, &PLUGINS)
                || first.contains(key)
                || lines.get(key).copied().unwrap_or(supplied);
            let state = if on { State::Active } else { State::Inactive };
            facts.files.insert(key.to_owned(), state);
            // Everybody has the files of the game. Any other that no mod has stands for itself.
            let from = match supplier {
                None if first.contains(key) => None,
                None => Some(name.to_owned()),
                Some(name) => Some(name).filter(|name| !whole.contains(name)),
            };
            has.insert(key.to_owned(), Has { on, from });
        }
        // A collection says itself what to choose.
        if id.is_some() && package.member.is_none() {
            let names = Names::new(names.iter().map(String::as_str));
            facts.advice = package.advice(&facts, &has, &names);
        }
        Ok(facts)
    }
}

/// Choices as the library keeps them.
pub(crate) fn saved_choices(text: Option<String>) -> Option<Vec<Choice>> {
    serde_json::from_str(&text?).ok()
}
