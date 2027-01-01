//! Takes over the mods and profiles of Mod Organizer 2, or the deployed mods of Vortex. Both stay
//! as they are, since everything is copied.
//!
//! - Every mod folder becomes a version without an archive. One that is in the library already is
//!   not copied again, so that a stopped import goes on where it was. The same files are the same
//!   mod, also if they came from an archive.
//! - MO2 hides a file by adding `.mohidden` to its name. Here the profile leaves it out instead.
//! - Vortex keeps its rules in a database of its own, but writes down which mod each deployed file
//!   came from. The order of the mods follows from that, and what no order can give is chosen for
//!   the single file.
//!
//! shortcut: the programs that MO2 starts are not taken over. They are few and quickly added.
use crate::{
    deployment::free,
    ini::{self, IniSetting},
    library::{self, key, Metadata, NewFile, NewVersion, Progress, Same},
    nexus,
    organize::{ModEdit, Section},
    path_key::fold,
    plugins::{self, Line},
    preview::{data_path, real_directory},
    priority::Hidden,
    profile_data::{self, Group},
    unpack::{
        self, hex,
        threads::{Shared, FOLDER},
        Report,
    },
    Action, Failure, Policy, Result, Row, Store, Target, Workspace,
};
use rusqlite::{Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::{self, File},
    path::{Path, PathBuf},
    sync::OnceLock,
};

const HIDDEN: &str = ".mohidden";
const SEPARATOR: &str = "_separator";
const VORTEX: &str = "__vortex_staging_folder";
const NOTHING: Failure = Failure::new(
    "NO_MANAGER",
    "This is neither the folder of a Mod Organizer 2 instance nor the staging folder of Vortex. In MO2, choose Tools, then Open Instance folder. In Vortex, it is under Settings, Mods.",
);

/// What another manager has.
#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    /// mo2 or vortex.
    pub manager: &'static str,
    pub mods: usize,
    pub bytes: u64,
    pub profiles: Vec<String>,
}

/// What came of it.
#[derive(Debug, Serialize)]
pub struct Brought {
    pub workspace: Workspace,
    pub mods: usize,
    /// What was left out, in words.
    pub notes: Vec<String>,
}

struct Mod {
    /// The name of its folder, by which lists refer to it.
    folder: String,
    path: PathBuf,
    details: Metadata,
    note: String,
    archive: String,
    page: Option<(u32, Option<u32>)>,
    /// Put before each path: nothing for Data, or `Root/`.
    top: &'static str,
}
struct Source {
    manager: &'static str,
    mods: Vec<Mod>,
    /// The folders of the profiles, which Vortex does not have.
    profiles: Vec<PathBuf>,
    /// Which mod folder each deployed file came from, by its key.
    winners: HashMap<String, String>,
}

/// Qt's INI files put odd values in quotes, or in `@ByteArray(…)`, and double each backslash.
fn plain(value: &str) -> String {
    let value = value.trim();
    let inside = value
        .strip_prefix("@ByteArray(")
        .and_then(|v| v.strip_suffix(')'));
    let value = inside.unwrap_or(value).trim_matches('"');
    value.replace("\\\\", "\\")
}
struct Settings(Vec<IniSetting>);
impl Settings {
    fn read(path: &Path) -> Self {
        let text = crate::runs::watch::read(path, 16 << 20).unwrap_or_default();
        Self(ini::read(&plugins::decode(&text)))
    }
    fn get(&self, section: &str, name: &str) -> Option<String> {
        let mut all = self.0.iter();
        let found = all.find(|setting| {
            setting.section.eq_ignore_ascii_case(section) && setting.key.eq_ignore_ascii_case(name)
        });
        let value = found
            .and_then(|setting| setting.value.as_deref())
            .map(plain);
        value.filter(|value| !value.is_empty())
    }
    fn is_on(&self, name: &str) -> bool {
        self.get("General", name)
            .is_some_and(|value| value == "true")
    }
}

fn folders(path: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(path)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned);
        if let Some(name) = name.filter(|_| real_directory(&path)) {
            found.push((name, path));
        }
    }
    found.sort();
    Ok(found)
}
fn cut(text: &str, most: usize) -> String {
    let visible = text
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c });
    visible.take(most).collect::<String>().trim().to_owned()
}
fn details(name: &str, version: &str, author: &str, category: &str) -> Metadata {
    let or = |text: String, other: &str| {
        if text.is_empty() {
            other.to_owned()
        } else {
            text
        }
    };
    Metadata {
        name: or(cut(name, 64), "Mod"),
        version: or(cut(version, 36), "1"),
        author: cut(author, 80),
        category: cut(category, 40),
    }
}

impl Source {
    fn read(folder: &Path, game: Option<&Path>) -> Result<Self> {
        if folder.join(VORTEX).is_file() {
            return Self::vortex(folder, game);
        }
        let settings = Settings::read(&folder.join("ModOrganizer.ini"));
        let base = settings
            .get("Settings", "base_directory")
            .map(PathBuf::from);
        let base = base.unwrap_or_else(|| folder.to_owned());
        let place = |name: &str, default: &str| {
            let path = settings.get("Settings", name);
            path.map_or_else(
                || base.join(default),
                |path| PathBuf::from(path.replace("%BASE_DIR%", &base.to_string_lossy())),
            )
        };
        let (mods, profiles) = (
            place("mod_directory", "mods"),
            place("profiles_directory", "profiles"),
        );
        if !real_directory(&mods) || !real_directory(&profiles) {
            return Err(NOTHING);
        }
        let game = settings.get("General", "gameName");
        if game.is_some_and(|game| game != "Skyrim Special Edition") {
            return Err(Failure::new(
                "OTHER_GAME",
                "This Mod Organizer 2 instance is for another game.",
            ));
        }
        let categories = fs::read_to_string(base.join("categories.dat")).unwrap_or_default();
        let categories: HashMap<_, _> = categories
            .lines()
            .filter_map(|line| line.split_once('|'))
            .map(|(id, rest)| (id, rest.split('|').next().unwrap_or_default()))
            .collect();
        let mut found = Vec::new();
        let overwrite = place("overwrite_directory", "overwrite");
        let mut all = folders(&mods)?;
        if real_directory(&overwrite) {
            all.push(("Overwrite".into(), overwrite));
        }
        for (folder, path) in all {
            if folder.ends_with(SEPARATOR) {
                continue;
            }
            let meta = Settings::read(&path.join("meta.ini"));
            let get = |name: &str| meta.get("General", name).unwrap_or_default();
            let number = |text: Option<String>| text?.parse().ok().filter(|id| *id > 0);
            // Versions with a scheme that MO2 was told about have a letter in front.
            let version = get("version");
            let version = match version.strip_prefix(['d', 'f']) {
                Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest.to_owned(),
                _ => version,
            };
            let category = get("category");
            let category = category.split(',').next().unwrap_or_default();
            let archive = get("installationFile").replace('\\', "/");
            found.push(Mod {
                details: details(
                    &folder,
                    &version,
                    &get("author"),
                    categories.get(category).copied().unwrap_or_default(),
                ),
                note: get("comments"),
                archive: archive.rsplit('/').next().unwrap_or_default().to_owned(),
                page: number(meta.get("General", "modid"))
                    .map(|page| (page, number(meta.get("installedFiles", "1\\fileid")))),
                top: "",
                folder,
                path,
            });
        }
        let profiles = folders(&profiles)?.into_iter().map(|(_, path)| path);
        Ok(Self {
            manager: "mo2",
            mods: found,
            profiles: profiles
                .filter(|path| path.join("modlist.txt").is_file())
                .collect(),
            winners: HashMap::new(),
        })
    }

    fn vortex(folder: &Path, game: Option<&Path>) -> Result<Self> {
        #[derive(Deserialize)]
        struct Manifest {
            files: Vec<Deployed>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Deployed {
            rel_path: String,
            source: String,
            #[serde(default)]
            target: Option<String>,
        }
        let mut winners = HashMap::new();
        let mut beside = HashSet::new();
        let data = game.map(|game| game.join("Data"));
        // What belongs beside Skyrim's program has a type of its own.
        for (kind, place, top) in [
            ("", data.as_deref(), ""),
            ("dinput.", game, "root/"),
            ("enb.", game, "root/"),
        ] {
            let name = format!("vortex.deployment.{kind}json");
            let places = [
                place.map(|place| place.join(&name)),
                Some(folder.join(&name)),
            ];
            let mut places = places.into_iter().flatten();
            let Some(text) = places.find_map(|path| fs::read_to_string(path).ok()) else {
                continue;
            };
            let manifest: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}'))
                .map_err(|_| Failure::new("BAD_MANIFEST", "Atrium cannot read what Vortex wrote about its deployment. Deploy in Vortex, then try again."))?;
            for file in manifest.files {
                let target = file.target.filter(|target| !target.is_empty());
                let path = target.map_or(String::new(), |target| target + "/") + &file.rel_path;
                if !top.is_empty() {
                    beside.insert(file.source.clone());
                }
                winners.insert(
                    format!("{top}{}", fold(&path.replace('\\', "/"))),
                    file.source,
                );
            }
        }
        let mods = folders(folder)?.into_iter().map(|(name, path)| {
            let archive = format!("{name}.7z");
            let origin = nexus::from_name(&archive);
            Mod {
                details: match &origin {
                    Some(origin) => details(&origin.name, &origin.version, "", ""),
                    None => details(&name, "", "", ""),
                },
                note: String::new(),
                page: origin.map(|origin| (origin.mod_id, origin.file_id)),
                top: if beside.contains(&name) { "Root/" } else { "" },
                archive: name.clone(),
                folder: name,
                path,
            }
        });
        Ok(Self {
            manager: "vortex",
            mods: mods.collect(),
            profiles: Vec::new(),
            winners,
        })
    }
}

/// The files of a mod folder with where each goes in Data, and whether MO2 hides it.
struct Listed(BTreeMap<String, (String, PathBuf, bool)>, u64, usize);
fn files_of(found: &Mod) -> Result<Listed> {
    let list = atrium_scan::list(&found.path, |_| false, |_| true)
        .map_err(|failure| Failure::from(std::io::Error::other(failure.message)))?;
    let mut files: BTreeMap<String, (String, PathBuf, bool)> = BTreeMap::new();
    let (mut bytes, mut odd) = (0, list.gaps.len());
    for (path, entry) in list.files() {
        if path.eq_ignore_ascii_case("meta.ini") || path == VORTEX {
            continue;
        }
        let parts = path.split('/').map(|part| {
            let at = part.len().saturating_sub(HIDDEN.len());
            let hides = part
                .get(at..)
                .is_some_and(|end| end.eq_ignore_ascii_case(HIDDEN));
            if hides {
                (&part[..at], true)
            } else {
                (part, false)
            }
        });
        let parts: Vec<_> = parts.collect();
        let hidden = parts.iter().any(|(_, hides)| *hides);
        let name = parts
            .iter()
            .map(|(part, _)| *part)
            .collect::<Vec<_>>()
            .join("/");
        let place = data_path(&format!("{}{name}", found.top)).filter(|_| !entry.link);
        let Some((shown, key)) = place else {
            odd += 1;
            continue;
        };
        bytes += entry.size;
        // The one that MO2 shows wins over a hidden one of the same name.
        if files.get(&key).is_none_or(|(_, _, other)| *other) {
            files.insert(key, (shown, found.path.join(&path), hidden));
        }
    }
    Ok(Listed(files, bytes, odd))
}

/// The mods that the folders so far became: the version of each, and what is hidden in it.
type Taken = HashMap<String, (String, BTreeSet<String>)>;
/// Whether a folder can be this mod of the library. A profile takes one version of each mod, so
/// no other folder may be another version of it.
fn fits(
    db: &Connection,
    same: &Same,
    own: &str,
    hides: &BTreeSet<String>,
    names: &HashSet<String>,
    taken: &Taken,
) -> Result<bool> {
    if let Some((id, hidden)) = taken.get(&same.family) {
        return Ok(*id == same.id && hidden == hides);
    }
    let sql = "SELECT name FROM variants WHERE mod_id=?1
        UNION SELECT name_key FROM former_names WHERE mod_id=?1";
    let mut find = db.prepare(sql)?;
    let mut rows = find.query([&same.family])?;
    while let Some(row) = rows.next()? {
        let name = key(&row.get::<_, String>(0)?);
        if name != own && names.contains(&name) {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Store {
    fn source(&self, folder: &Path) -> Result<Source> {
        if !folder.is_absolute() || !real_directory(folder) {
            return Err(NOTHING);
        }
        let game = self.selected_game()?.filter(|game| game.valid);
        Source::read(folder, game.as_ref().map(|game| Path::new(&game.folder)))
    }

    /// Looks into the folder of another manager.
    pub fn look_at_manager(&self, folder: &Path) -> Result<Found> {
        let source = self.source(folder)?;
        let mut bytes = 0;
        for found in &source.mods {
            bytes += files_of(found)?.1;
        }
        let name = |path: &PathBuf| path.file_name().map(|name| name.to_string_lossy().into());
        Ok(Found {
            manager: source.manager,
            mods: source.mods.len(),
            bytes,
            profiles: source.profiles.iter().filter_map(name).collect(),
        })
    }

    /// Copies all mods into the library and makes a profile out of each one that is wanted. Of
    /// Vortex, there is one with what it deployed.
    pub fn bring_over(
        &mut self,
        folder: &Path,
        profiles: &[String],
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Brought> {
        let mut event = self.2.begin("bring", "Mods of another manager", None);
        let result = self.bring(folder, profiles, &mut progress);
        if let Ok(done) = &result {
            event.detail("mods", done.mods);
            event.detail("notes", done.notes.clone());
        }
        event.end(result)
    }

    fn bring(&mut self, folder: &Path, wanted: &[String], f: &mut Report<'_>) -> Result<Brought> {
        let source = self.source(folder)?;
        let mut notes = Vec::new();
        let mut listed = Vec::new();
        for (found, done) in source.mods.iter().zip(0..) {
            unpack::report(f, "Looking at mods", done, source.mods.len() as u64)?;
            listed.push(files_of(found)?);
        }
        let total: u64 = listed.iter().map(|list| list.1).sum();
        if free(&self.1).is_some_and(|free| free < total) {
            return Err(Failure::new(
                "NO_SPACE",
                "The drive of the library does not have enough space for these mods.",
            ));
        }

        let mut ids: HashMap<String, String> = HashMap::new();
        let mut hidden = Hidden::new();
        let mut keys: HashMap<String, Vec<String>> = HashMap::new();
        let mut names = HashSet::new();
        let mut mods = Vec::new();
        for (mut found, Listed(files, _, odd)) in source.mods.into_iter().zip(listed) {
            if odd > 0 {
                notes.push(format!("{}: {odd} files have a link or a name that Skyrim cannot use, and were left out.", found.folder));
            }
            if files.is_empty() {
                if found.folder != "Overwrite" {
                    notes.push(format!("{}: has no files, and was left out.", found.folder));
                }
                continue;
            }
            // Two folders of Vortex can hold parts of the same page on Nexus Mods.
            let name = found.details.name.clone();
            let mut n = 1;
            while !names.insert(key(&found.details.name)) {
                n += 1;
                found.details.name = format!("{} ({n})", cut(&name, 58));
            }
            mods.push((found, files));
        }
        let mut done = 0;
        let mut taken = Taken::new();
        for (found, files) in mods {
            let hides = files.iter().filter(|(_, (_, _, hides))| *hides);
            let hides: BTreeSet<_> = hides.map(|(key, _)| key.clone()).collect();
            let fits = |db: &Connection, same: &Same| {
                let own = key(&found.details.name);
                fits(db, same, &own, &hides, &names, &taken)
            };
            let id = self.bring_mod(&found, &files, &fits, &mut done, total, f)?;
            let family = self.family_of(&id)?;
            if !hides.is_empty() {
                hidden.insert(family.clone(), hides.clone());
            }
            taken.insert(family, (id.clone(), hides));
            if source.manager == "vortex" {
                keys.insert(id.clone(), files.into_keys().collect());
            }
            ids.insert(fold(&found.folder), id);
        }

        let mods = ids.len();
        let mut workspace = None;
        if source.manager == "vortex" {
            let (rows, overrides) = order(&ids, &keys, &source.winners);
            let policy = Policy {
                overrides,
                ..Policy::default()
            };
            workspace = Some(self.new_profile("Vortex", rows, policy)?.0);
        }
        for path in source.profiles {
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if wanted.contains(&name) {
                workspace = Some(self.bring_profile(&name, &path, &ids, &hidden, &mut notes)?);
            }
        }
        Ok(Brought {
            workspace: match workspace {
                Some(workspace) => workspace,
                None => self.execute(Action::Load)?,
            },
            mods,
            notes,
        })
    }

    fn bring_mod(
        &mut self,
        found: &Mod,
        files: &BTreeMap<String, (String, PathBuf, bool)>,
        fits: &dyn Fn(&Connection, &Same) -> Result<bool>,
        done: &mut u64,
        total: u64,
        f: &mut Report<'_>,
    ) -> Result<String> {
        let _guard = library::lock(&self.1)?;
        let stage = library::stage(&self.1)?;
        let before = *done;
        // The bar shows the bytes of all mods.
        let mut tell = |step: Progress| {
            f(Progress {
                done: before + step.done,
                ..step
            })
        };
        let copied: Vec<_> = files.values().map(|file| (file, OnceLock::new())).collect();
        let copy = |shared: &Shared, ((_, source, _), answer): &(&(_, PathBuf, _), OnceLock<_>)| {
            let input = File::open(source)?;
            let bytes = input.metadata()?.len();
            let digest = unpack::unpack(&mut shared.watch(input), bytes, stage.path())
                .map_err(|failure| failure.about(source.display()))?;
            let _ = answer.set((digest, bytes));
            Ok(())
        };
        Shared::default().each(FOLDER, &copied, copy, "Copying mods", total, &mut tell)?;
        let mut new = Vec::new();
        let mut hash = Sha256::new_with_prefix(format!("{}\n", fold(&found.folder)));
        let copied = copied
            .into_iter()
            .filter_map(|(_, answer)| answer.into_inner());
        for ((key, (path, ..)), (digest, bytes)) in files.iter().zip(copied) {
            hash.update(format!("{key}\n{digest}\n"));
            *done += bytes;
            new.push(NewFile {
                key: key.clone(),
                path: path.clone(),
                digest,
                bytes,
                there: false,
            });
        }
        let digest = hex(hash);
        let id = format!("folder-{digest}");
        let root = self.1.clone();
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx
            .prepare("SELECT 1 FROM variants WHERE id=?1")?
            .exists([&id])?
        {
            return Ok(id);
        }
        let mut report = |step: Progress| {
            // The bar already shows the bytes of all mods.
            !step.cancellable
                || f(Progress {
                    stage: "Copying mods",
                    done: *done,
                    total,
                    cancellable: true,
                })
        };
        // The same mod, such as from an archive.
        let page = found.page.map(|(page, _)| page);
        for same in library::with_files(&tx, &new, page)? {
            if fits(&tx, &same)? {
                let files = new.iter().map(|file| (&*file.digest, file.bytes));
                library::mend(&root, stage.path(), files, &mut report)?;
                return Ok(same.id);
            }
        }
        let details = &found.details;
        let version = library::free_version(&tx, &details.name, &details.version)?;
        let new = NewVersion {
            id,
            details: Metadata {
                name: details.name.clone(),
                version,
                author: details.author.clone(),
                category: details.category.clone(),
            }
            .validate()?,
            digest,
            filename: match cut(&found.archive, 200) {
                name if name.is_empty() => found.folder.clone(),
                name => name,
            },
            bytes: new.iter().map(|file| file.bytes).sum(),
            choices: None,
            files: new,
        };
        let (id, published) =
            new.add(&tx, &root, (stage.path(), stage.path()), None, &mut report)?;
        if let Some((page, file)) = found.page {
            nexus::link(&tx, &id, page, file)?;
        }
        tx.commit()?;
        published.keep();
        if !found.note.is_empty() {
            let edit = ModEdit {
                mod_ids: vec![self.family_of(&id)?],
                note: Some(cut(&found.note, 10_000)),
                ..ModEdit::default()
            };
            self.edit_mods(&edit)?;
        }
        Ok(id)
    }

    /// The mod that a version belongs to.
    fn family_of(&self, id: &str) -> Result<String> {
        let sql = "SELECT mod_id FROM variants WHERE id=?1";
        Ok(self.0.query_row(sql, [id], |r| r.get(0))?)
    }

    fn new_profile(
        &mut self,
        name: &str,
        rows: Vec<Row>,
        policy: Policy,
    ) -> Result<(Workspace, Target)> {
        let name = self.free_name(&cut(name, 58))?;
        let view = self.execute(Action::Create { name, source: None })?;
        let id = view.selected_id.unwrap_or_default();
        let revision = |view: &Workspace| {
            let profile = view.profiles.iter().find(|profile| profile.id == id);
            profile.map_or(1, |profile| profile.revision)
        };
        let target = Target {
            revision: view
                .profiles
                .iter()
                .find(|p| p.id == id)
                .map_or(1, |p| p.revision),
            id: id.clone(),
        };
        let policy = Some(policy);
        let view = self.execute(Action::Save {
            target,
            rows,
            policy,
        })?;
        let target = Target {
            revision: revision(&view),
            id: id.clone(),
        };
        Ok((view, target))
    }

    fn bring_profile(
        &mut self,
        name: &str,
        path: &Path,
        ids: &HashMap<String, String>,
        hidden: &Hidden,
        notes: &mut Vec<String>,
    ) -> Result<Workspace> {
        let text = |name: &str| -> Result<String> {
            Ok(plugins::decode(
                &fs::read(path.join(name)).unwrap_or_default(),
            ))
        };
        let (mut rows, mut sections, mut waiting) = (Vec::new(), Vec::new(), Vec::new());
        let mut gone = 0;
        let list = text("modlist.txt")?;
        // MO2 writes the mod that wins first.
        for line in list.lines().rev() {
            let (enabled, folder) = match (line.strip_prefix('+'), line.strip_prefix('-')) {
                (Some(folder), _) => (true, folder.trim_end()),
                (_, Some(folder)) => (false, folder.trim_end()),
                // Comments, and what comes with the game.
                _ => continue,
            };
            if let Some(name) = folder.strip_suffix(SEPARATOR) {
                waiting.push(name.to_owned());
                continue;
            }
            let Some(id) = ids.get(&fold(folder)) else {
                gone += usize::from(enabled);
                continue;
            };
            let before = Some(self.family_of(id)?);
            for name in waiting.drain(..) {
                sections.push((name, before.clone()));
            }
            // Two folders can be the same mod. The one that wins counts.
            if let Some(at) = rows.iter().position(|row: &Row| row.variant_id == *id) {
                if rows[at].enabled && !enabled {
                    continue;
                }
                rows.remove(at);
            }
            rows.push(Row {
                variant_id: id.clone(),
                enabled,
            });
        }
        sections.extend(waiting.into_iter().map(|name| (name, None)));
        if let Some(id) = ids.get("overwrite") {
            rows.retain(|row| row.variant_id != *id);
            rows.push(Row {
                variant_id: id.clone(),
                enabled: true,
            });
        }
        if gone > 0 {
            notes.push(format!("{name}: {gone} mods that are on have no files."));
        }
        let sections: Vec<_> = sections
            .into_iter()
            .map(|(name, before)| Section {
                name: Some(cut(&name, 64))
                    .filter(|name| !name.is_empty())
                    .unwrap_or("Section".into()),
                mark: String::new(),
                closed: false,
                before,
            })
            .collect();
        let policy = Policy {
            hidden: Some(hidden.clone()),
            ..Policy::default()
        };
        let (view, target) = self.new_profile(name, rows, policy)?;
        self.set_sections(&target, &sections)?;

        let on = plugins::parse(text("plugins.txt")?.as_bytes());
        let enabled: HashSet<_> = on
            .iter()
            .filter(|line| line.enabled)
            .map(Line::key)
            .collect();
        let order = text("loadorder.txt")?;
        let names = order
            .lines()
            .map(str::trim)
            .filter(|name| plugins::is_plugin(name));
        let lines = names.map(|name| Line {
            name: name.to_owned(),
            enabled: enabled.contains(&fold(name)),
        });
        let lines = plugins::with_rest(lines.collect(), on, |line| line.key());
        let settings = Settings::read(&path.join("settings.ini"));
        let guard = library::lock(&self.1)?;
        if !lines.is_empty() {
            profile_data::save_plugin_list(&self.1, &target.id, &plugins::write(&lines))?;
        }
        drop(guard);
        let own = [
            (
                settings.is_on("LocalSettings"),
                Group::Ini,
                path.to_owned(),
                "INI files",
            ),
            (
                settings.is_on("LocalSaves"),
                Group::Saves,
                path.join("saves"),
                "saves",
            ),
        ];
        for (own, group, folder, what) in own {
            if !own || !real_directory(&folder) {
                continue;
            }
            match self.import_from(&target, group, &folder) {
                Ok(()) if group == Group::Saves => self.set_own_saves(&target, true)?,
                Ok(()) => (),
                Err(failure) => notes.push(format!(
                    "{name}: no {what} were taken over. {}",
                    failure.message
                )),
            }
        }
        self.remember_now(&target.id, "brought over")?;
        Ok(view)
    }
    /// Only what this group takes, whatever else is in the folder.
    fn import_from(&self, target: &Target, group: Group, folder: &Path) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let dest = profile_data::folder(&self.1, &target.id, group)?;
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !group.takes(&name) || !crate::launcher::is_regular(&entry.path()) {
                continue;
            }
            // MO2 writes the names of INI files in lower case.
            let known = profile_data::INI
                .iter()
                .find(|known| known.eq_ignore_ascii_case(&name));
            crate::handover::copy(&entry.path(), &dest.join(known.copied().unwrap_or(&name)))?;
        }
        Ok(())
    }
}

/// An order of the deployed mods in which as many files as possible come from the mod that Vortex
/// took them from, and the choices for the others. Mods that Vortex did not deploy are off.
fn order(
    ids: &HashMap<String, String>,
    keys: &HashMap<String, Vec<String>>,
    winners: &HashMap<String, String>,
) -> (Vec<Row>, BTreeMap<String, String>) {
    let id_of = |folder: &String| ids.get(&fold(folder));
    let on: BTreeSet<&String> = winners.values().filter_map(id_of).collect();
    let mut wins: BTreeMap<&String, usize> = on.iter().map(|id| (*id, 0)).collect();
    // How many files each mod takes from each other one.
    let mut over: BTreeMap<(&String, &String), usize> = BTreeMap::new();
    let mut claims: BTreeMap<&String, Vec<&String>> = BTreeMap::new();
    for id in &on {
        for key in &keys[*id] {
            claims.entry(key).or_default().push(id);
        }
    }
    claims.retain(|_, ids| ids.len() > 1);
    for (key, claimed) in &claims {
        let Some(winner) = winners.get(*key).and_then(id_of) else {
            continue;
        };
        for loser in claimed.iter().filter(|id| **id != winner) {
            *over.entry((winner, loser)).or_default() += 1;
        }
    }
    for ((winner, _), count) in &over {
        *wins.entry(winner).or_default() += count;
    }
    let mut rows = Vec::new();
    // The next one loses all of its files to those still to come. In a circle, as many as possible.
    while let Some(next) = wins.iter().min_by_key(|(_, count)| **count) {
        let next = *next.0;
        wins.remove(next);
        for ((winner, _), count) in over.iter().filter(|((_, loser), _)| *loser == next) {
            if let Some(left) = wins.get_mut(winner) {
                *left -= count;
            }
        }
        rows.push(Row {
            variant_id: next.clone(),
            enabled: true,
        });
    }
    let places: HashMap<_, _> = rows
        .iter()
        .zip(0..)
        .map(|(row, at)| (&row.variant_id, at))
        .collect();
    let mut overrides = BTreeMap::new();
    for (key, claimed) in claims {
        let Some(winner) = winners.get(key).and_then(id_of) else {
            continue;
        };
        let last = claimed.iter().max_by_key(|id| places[**id]);
        if last.is_some_and(|last| *last != winner) && claimed.contains(&winner) {
            overrides.insert(key.clone(), winner.clone());
        }
    }
    let off: BTreeSet<_> = ids.values().filter(|id| !on.contains(id)).collect();
    let off = off.into_iter().map(|id| Row {
        variant_id: id.clone(),
        enabled: false,
    });
    (off.chain(rows.clone()).collect(), overrides)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::tests::{plugin, World};
    use crate::Inspect;

    fn put(root: &Path, files: &[(&str, &[u8])]) {
        for (path, bytes) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
    }
    fn winners(world: &mut World, view: &Workspace) -> Vec<(String, String)> {
        let id = view.selected_id.clone().unwrap();
        let revision = view.profiles.iter().find(|p| p.id == id).unwrap().revision;
        let request = Inspect {
            target: Target { id, revision },
            draft: None,
        };
        let analysis = world
            .store
            .inspect(request, None)
            .unwrap()
            .analysis
            .unwrap();
        let files = analysis.files.iter();
        files
            .map(|file| (file.key.clone(), analysis.labels[&file.winner_id].clone()))
            .collect()
    }
    fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect()
    }

    #[test]
    fn an_mo2_instance_becomes_mods_and_profiles() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        let mo2 = world.dir.path().join("MO2");
        put(&mo2, &[
            ("ModOrganizer.ini", b"[General]\ngameName=@ByteArray(Skyrim Special Edition)\n[Settings]\nmod_directory=%BASE_DIR%/my mods\n"),
            ("categories.dat", b"7|Trees|12|0\n"),
            ("my mods/Trees_separator/meta.ini", b""),
            ("my mods/Oak/meta.ini", b"[General]\nmodid=48213\nversion=d2020.1.2\ncategory=\"7,\"\ncomments=Mine\ninstallationFile=D:\\\\Downloads\\\\Oak-48213.7z\n[installedFiles]\n1\\fileid=99\nsize=1\n"),
            ("my mods/Oak/textures/a.dds", b"oak"),
            ("my mods/Oak/Oak.esp", &plugin(0, &[])),
            ("my mods/Ash/textures/A.dds", b"ash"),
            ("my mods/Ash/textures/b.dds.mohidden", b"ash"),
            ("my mods/Empty/meta.ini", b""),
            ("overwrite/SKSE/a.log", b"log"),
            ("profiles/Main/modlist.txt", b"# Made up\n+Oak\n-Trees_separator\n+Ash\n-Empty\n*DLC: Dawnguard\n"),
            ("profiles/Main/plugins.txt", b"*Oak.esp\n"),
            ("profiles/Main/loadorder.txt", b"Skyrim.esm\nOak.esp\n"),
            ("profiles/Main/settings.ini", b"[General]\nLocalSaves=true\nLocalSettings=true\n"),
            ("profiles/Main/skyrimprefs.ini", b"[Display]\niSize W=1920\n"),
            ("profiles/Main/saves/Save1.ess", b"save"),
            ("profiles/Other/modlist.txt", b"-Ash\n"),
        ]);
        let found = world.store.look_at_manager(&mo2).unwrap();
        assert_eq!(
            (found.manager, found.mods, found.profiles.len()),
            ("mo2", 4, 2)
        );

        let done = world
            .store
            .bring_over(&mo2, &["Main".into()], |_| true)
            .unwrap();
        assert_eq!(done.mods, 3);
        assert_eq!(done.notes, ["Empty: has no files, and was left out."]);
        let view = &done.workspace;
        assert_eq!(view.profiles.last().unwrap().name, "Main");
        let expected = [
            ("oak.esp", "Oak 2020.1.2"),
            ("skse/a.log", "Overwrite 1"),
            ("textures/a.dds", "Oak 2020.1.2"),
        ];
        assert_eq!(winners(&mut world, view), pairs(&expected));
        let oak = view
            .variants
            .iter()
            .find(|variant| variant.name == "Oak")
            .unwrap();
        assert_eq!(oak.category, "Trees");
        assert_eq!(oak.archive.as_ref().unwrap().filename, "Oak-48213.7z");
        assert_eq!(world.store.mod_details().unwrap()[&oak.mod_id].note, "Mine");
        let page = "SELECT mod_id,file_id FROM nexus_files WHERE variant_id=?1";
        let page = world
            .store
            .0
            .query_row(page, [&oak.id], |r| Ok((r.get(0)?, r.get(1)?)));
        assert_eq!(page.unwrap(), (48213, 99));
        let id = view.selected_id.clone().unwrap();
        let sections = world.store.sections(&id).unwrap();
        assert_eq!(
            (sections[0].name.as_str(), &sections[0].before),
            ("Trees", &Some(oak.mod_id.clone()))
        );
        let lines = world.store.saved_lines(&id).unwrap();
        assert!(lines
            .iter()
            .any(|line| line.name == "Oak.esp" && line.enabled));
        assert!(world.store.has_own_saves(&id).unwrap());
        let ini = profile_data::folder(&world.store.1, &id, Group::Ini).unwrap();
        assert!(ini.join("SkyrimPrefs.ini").exists());
        assert_eq!(world.store.verify(|_| true).unwrap().damaged, []);

        // Again, with the other profile. No mod comes twice.
        let again = world
            .store
            .bring_over(&mo2, &["Other".into()], |_| true)
            .unwrap();
        assert_eq!(
            again.workspace.variants.len(),
            done.workspace.variants.len()
        );
        assert!(mo2.join("my mods/Ash/textures/b.dds.mohidden").exists());
        let none = world.store.look_at_manager(world.dir.path()).unwrap_err();
        assert_eq!(none.code, "NO_MANAGER");
    }

    #[test]
    fn a_mod_that_the_library_has_is_not_brought_again() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        let oak: [(&str, &[u8]); 2] = [("Oak.esp", b"oak"), ("textures/a.dds", b"oak")];
        let mine = world.add("Oak", &oak);
        let elm = world.add("Elm", &[("elm.dds", b"elm")]);
        let count = world.store.execute(Action::Load).unwrap().variants.len();

        let mo2 = world.dir.path().join("MO2");
        put(
            &mo2,
            &[
                ("ModOrganizer.ini", b"[General]\n"),
                ("mods/Oak from a list/meta.ini", b"[General]\nversion=2.0\n"),
                ("mods/Oak from a list/oak.esp", b"oak"),
                ("mods/Oak from a list/textures/a.dds", b"oak"),
                ("mods/Oak copy/oak.esp", b"oak"),
                ("mods/Oak copy/textures/a.dds", b"oak"),
                ("mods/Oak without a/oak.esp", b"oak"),
                ("mods/Oak without a/textures/a.dds.mohidden", b"oak"),
                // The profile cannot have two versions of Elm.
                ("mods/Elm/elm.dds", b"new elm"),
                ("mods/Elm of old/elm.dds", b"elm"),
                ("mods/Ash/a.dds", b"ash"),
                (
                    "profiles/Main/modlist.txt",
                    b"-Oak copy\n+Elm\n+Ash\n+Oak from a list\n+Elm of old\n+Oak without a\n",
                ),
            ],
        );
        let done = world
            .store
            .bring_over(&mo2, &["Main".into()], |_| true)
            .unwrap();
        let view = &done.workspace;
        // Elm, Elm of old, Ash, and one Oak that hides something else.
        assert_eq!(view.variants.len(), count + 4);
        let rows = &view.profiles.last().unwrap().rows;
        let on: Vec<_> = rows
            .iter()
            .filter(|row| row.enabled)
            .map(|row| {
                let variant = view.variants.iter().find(|v| v.id == row.variant_id);
                variant.unwrap().name.as_str()
            })
            .collect();
        assert_eq!(rows.len(), 5);
        let expected = ["Oak without a", "Elm of old", "Oak", "Ash", "Elm"];
        assert_eq!(on, expected);
        assert!(rows.iter().any(|row| row.variant_id == mine));
        assert!(!rows.iter().any(|row| row.variant_id == elm));
        let again = world.store.bring_over(&mo2, &[], |_| true).unwrap();
        assert_eq!(again.workspace.variants.len(), count + 4);
    }

    #[test]
    fn what_vortex_deployed_becomes_a_profile() {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", &plugin(1, &[]))]);
        let staging = world.dir.path().join("Vortex/skyrimse/mods");
        put(
            &staging,
            &[
                ("__vortex_staging_folder", b"{}"),
                ("Oak-48213-1-2-1600000000/a.dds", b"oak"),
                ("Oak-48213-1-2-1600000000/b.dds", b"oak"),
                ("Oak-48213-1-2-1600000000/c.dds", b"oak"),
                ("Ash/A.dds", b"ash"),
                ("Ash/b.dds", b"ash"),
                ("Ash/c.dds", b"ash"),
                ("Loader/d3dx9_42.dll", b"dll"),
                ("Off/a.dds", b"off"),
                ("Off too/a.dds", b"off"),
            ],
        );
        let file = |path: &str, source: &str| serde_json::json!({ "relPath": path, "source": source, "time": 1 });
        let oak = "Oak-48213-1-2-1600000000";
        let data = serde_json::json!({ "version": 1, "instance": "x", "files": [file("a.dds", oak), file("b.dds", oak), file("c.dds", "Ash")] });
        let beside = serde_json::json!({ "files": [file("d3dx9_42.dll", "Loader")] });
        put(
            &world.dir.path().join("Skyrim Special Edition"),
            &[
                ("Data/vortex.deployment.json", data.to_string().as_bytes()),
                (
                    "vortex.deployment.dinput.json",
                    beside.to_string().as_bytes(),
                ),
            ],
        );
        let done = world.store.bring_over(&staging, &[], |_| true).unwrap();
        assert_eq!((done.mods, done.notes.len()), (5, 0));
        let expected = [
            ("a.dds", "Oak 1.2"),
            ("b.dds", "Oak 1.2"),
            ("c.dds", "Ash 1"),
            ("root/d3dx9_42.dll", "Loader 1"),
        ];
        assert_eq!(winners(&mut world, &done.workspace), pairs(&expected));
        let profile = done.workspace.profiles.last().unwrap();
        assert_eq!((profile.rows.len(), profile.policy.overrides.len()), (4, 1));
    }
}
