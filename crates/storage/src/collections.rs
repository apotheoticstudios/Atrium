//! Collections: sets of mods that someone put together, in the format that Vortex made for Nexus
//! Mods. A collection says which mods to get, what to choose in their installers and which of
//! them wins. It only holds what its author made. All else has to be downloaded.
//!
//! - The library keeps the archive of a collection like those of mods.
//! - Each mod of a collection is installed on its own, and only counts once all of it is there. So
//!   an installation goes on after a restart with the mods that still are missing.
//! - Files that a collection changes become a small version of their own right above the mod. Every
//!   version can still be repaired from an archive that way.
//! - No profile changes before `use_collection`.
mod export;
mod install;
mod manifest;
mod patch;
mod profile;
mod run;
#[cfg(test)]
mod tests;

pub use export::Export;
pub use install::{Install, Left, Plan};
pub use manifest::{Info, Origin, PluginRule, PluginRules};
pub use profile::{Note, Place, Used};
pub use run::{Job, Load, LoadState, Mode, Problem, RunAction, RunState, Runs, Wanted};

use crate::{
    installer::{Membership, Package},
    journal::retry,
    library, nexus,
    path_key::check_path,
    preview::data_path,
    sums::Sums,
    unpack, Failure, ImportResult, LibraryFile, Metadata, Progress, Result, Store,
};
use manifest::{choose, ending, Entry, Manifest};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, CompressionMethod, DateTime, ZipWriter};

/// Archives that nobody can download, because Atrium made them from a collection.
const MADE: &str = "Made by Atrium - ";
const CHANGES: &str = " changes.zip";
/// Whether an archive only has what a collection changes in a mod. Its place in the order counts,
/// so it is never the same as another mod.
pub(crate) fn is_change(filename: &str) -> bool {
    filename.starts_with(MADE) && filename.ends_with(CHANGES)
}
const BUNDLE: &str = "bundle";
/// How the versions begin that `bring` made.
const FOLDER: &str = "folder-";

const GONE: Failure = Failure::new(
    "MISSING_COLLECTION",
    "This collection is no longer in the library. Reload the list.",
);
const BAD: Failure = Failure::new(
    "BAD_COLLECTION",
    "This collection is damaged. Download it again.",
);
const OTHER_ARCHIVE: Failure = Failure::new(
    "OTHER_ARCHIVE",
    "This is not the file that the collection was made with. Get the right one. If it is gone, import another one as usual and choose that for the collection.",
);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: String,
    /// Its name and number on Nexus Mods, if it comes from there.
    pub slug: Option<String>,
    pub revision: Option<u32>,
    pub info: Info,
    pub mods: usize,
    /// How many of its mods the user wants, and how many of these are installed.
    pub wanted: usize,
    pub installed: usize,
    /// Whether it brings rules for LOOT.
    pub plugin_rules: bool,
    /// The profiles that it was used in.
    pub profiles: Vec<String>,
}

/// A mod of a collection. Its position in the list names it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub name: String,
    pub version: String,
    pub author: String,
    pub category: String,
    /// Whether the collection works without it.
    pub optional: bool,
    /// Whether the user did not leave it out.
    pub wanted: bool,
    pub instructions: String,
    pub origin: Origin,
    /// What the archive is called there, as far as the collection says so.
    pub filename: Option<String>,
    pub bytes: Option<u64>,
    /// Mods with a lower number go first, since installers can look for the files of others.
    pub phase: u32,
    pub state: State,
    /// The version that stands for it, and one for the files that the collection changes in it.
    pub versions: Vec<String>,
}
impl Member {
    /// Its mod and file on Nexus Mods, if Atrium can download it.
    fn file(&self) -> Option<(u32, u32)> {
        match self.origin {
            Origin::Nexus {
                mod_id, file_id, ..
            } => Some((mod_id, file_id)),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Installed,
    /// The library or the collection has its archive, so nobody has to download it.
    Ready,
    Missing,
}

#[derive(Debug, Serialize)]
pub struct Added {
    pub id: String,
    /// What Atrium leaves out of this collection.
    pub notes: Vec<String>,
}

/// An archive in the library.
struct Stored {
    variant_id: String,
    digest: String,
    /// The numbers of the mod and the file on Nexus Mods.
    page: Option<u32>,
    file: Option<u32>,
    md5: Option<String>,
}
impl Stored {
    /// Whether it came from the folder of another manager, so that there is no archive of it.
    fn is_folder(&self) -> bool {
        self.variant_id.starts_with(FOLDER)
    }
    /// Whether it is the archive that a collection asks for. None if only its MD5 can tell.
    fn fits(&self, entry: &Entry) -> Option<bool> {
        match (&entry.source.md5, &self.md5) {
            (Some(wanted), Some(md5)) => Some(wanted == md5),
            (Some(_), None) => None,
            (None, _) => Some(self.file.is_some() && self.file == entry.on_nexus().map(|on| on.1)),
        }
    }
}
/// The archives in the library, by what a collection can know about them.
struct Shelf {
    archives: Vec<Stored>,
    known: HashMap<Mark, Vec<usize>>,
}
#[derive(PartialEq, Eq, Hash)]
enum Mark {
    File(u32),
    Md5(String),
    Size(u64),
}
impl Shelf {
    fn read(db: &Connection) -> Result<Self> {
        let mut query = db.prepare(
            "SELECT min(a.variant_id),a.digest,max(n.file_id),m.md5,a.bytes,n.mod_id FROM archives a
             LEFT JOIN nexus_files n ON n.variant_id=a.variant_id
             LEFT JOIN archive_md5 m ON m.digest=a.digest GROUP BY a.digest",
        )?;
        let mut shelf = Self {
            archives: Vec::new(),
            known: HashMap::new(),
        };
        let mut rows = query.query([])?;
        while let Some(r) = rows.next()? {
            let stored = Stored {
                variant_id: r.get(0)?,
                digest: r.get(1)?,
                file: r.get(2)?,
                md5: r.get(3)?,
                page: r.get(5)?,
            };
            let file = stored.file.map(Mark::File);
            let mark = stored.md5.clone().map(Mark::Md5);
            // The size only helps to find an archive whose MD5 nobody worked out yet.
            let mark = mark.unwrap_or(Mark::Size(r.get(4)?));
            for mark in file.into_iter().chain([mark]) {
                let at = shelf.archives.len();
                shelf.known.entry(mark).or_default().push(at);
            }
            shelf.archives.push(stored);
        }
        Ok(shelf)
    }

    fn candidates(&self, entry: &Entry) -> impl Iterator<Item = &Stored> {
        let marks = [
            entry.source.md5.clone().map(Mark::Md5),
            entry.on_nexus().map(|(_, file)| Mark::File(file)),
            entry.source.file_size.map(Mark::Size),
        ];
        let found = marks.into_iter().flatten();
        let found = found.filter_map(|mark| self.known.get(&mark)).flatten();
        found.map(|&at| &self.archives[at])
    }
}

/// Packs files into a new ZIP.
fn pack(
    zip: &mut ZipWriter<impl Write + io::Seek>,
    method: CompressionMethod,
    files: Vec<(String, PathBuf)>,
    progress: &mut unpack::Report<'_>,
) -> Result<()> {
    let total = files.len() as u64;
    for ((name, path), done) in files.into_iter().zip(0..) {
        unpack::report(progress, "Packing files", done, total)?;
        let mut file = File::open(path)?;
        let large = file.metadata()?.len() > u32::MAX.into();
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(DateTime::default())
            .large_file(large);
        zip.start_file(name, options).map_err(io::Error::from)?;
        io::copy(&mut file, zip)?;
    }
    Ok(())
}
/// The same files always make the same archive, so that they are one version however often a
/// collection is installed.
fn new_zip(
    path: &Path,
    files: Vec<(String, PathBuf)>,
    progress: &mut unpack::Report<'_>,
) -> Result<()> {
    let mut zip = ZipWriter::new(File::create_new(path)?);
    pack(&mut zip, CompressionMethod::Stored, files, progress)?;
    zip.finish().map_err(io::Error::from)?;
    Ok(())
}

/// What Atrium does not do for the archive of a collection.
fn left_to_user(files: &[unpack::Member]) -> Vec<String> {
    let changes = files.iter().any(|file| file.key.starts_with("ini tweaks/"));
    let note = "This collection also changes the INI files of the game. Atrium leaves that to you. You find the changes in the folder “INI Tweaks” of its archive.";
    changes.then(|| note.into()).into_iter().collect()
}

/// Whether two collections are revisions of one, by their names on Nexus Mods if both have one.
fn related(one: (Option<&str>, &Info), other: (Option<&str>, &Info)) -> bool {
    match (one.0, other.0) {
        (Some(one), Some(other)) => one == other,
        _ => (&one.1.name, &one.1.author) == (&other.1.name, &other.1.author),
    }
}

impl Store {
    fn manifest(&self, id: &str) -> Result<Manifest> {
        let content = "SELECT content FROM collections WHERE id=?1";
        let content = self.0.query_row(content, [id], |r| r.get::<_, String>(0));
        Manifest::read(content.optional()?.ok_or(GONE)?.as_bytes())
    }

    /// The versions that stand for the mods of a collection, by position.
    fn collected(&self, id: &str) -> Result<HashMap<usize, Vec<String>>> {
        let query =
            "SELECT position,variant_id,changes_id FROM collection_mods WHERE collection_id=?1";
        let mut query = self.0.prepare(query)?;
        let mods = query.query_map([id], |r| {
            let versions = [Some(r.get(1)?), r.get(2)?];
            Ok((r.get(0)?, versions.into_iter().flatten().collect()))
        })?;
        Ok(mods.collect::<rusqlite::Result<_>>()?)
    }

    /// The files of a version by their comparison key within Data, each with its path there.
    fn data_files(&self, version: &str) -> Result<HashMap<String, (String, LibraryFile)>> {
        let files = self.list_files(version)?.into_iter().filter_map(|file| {
            let (path, key) = data_path(&file.path)?;
            Some((key, (path, file)))
        });
        Ok(files.collect())
    }

    /// The newest first.
    pub fn collections(&self) -> Result<Vec<Collection>> {
        let mut profiles = self
            .0
            .prepare("SELECT profile_id FROM profile_collections WHERE collection_id=?1")?;
        let query = "SELECT id,slug,revision,content FROM collections ORDER BY rowid DESC";
        let mut query = self.0.prepare(query)?;
        let mut rows = query.query([])?;
        let mut all = Vec::new();
        while let Some(r) = rows.next()? {
            let manifest = Manifest::read(r.get::<_, String>(3)?.as_bytes())?;
            let id: String = r.get(0)?;
            let used = profiles.query_map([&id], |r| r.get(0))?;
            let there = self.collected(&id)?;
            let left = self.left_out(&id, &manifest.mods, |at| there.contains_key(&at))?;
            all.push(Collection {
                profiles: used.collect::<rusqlite::Result<_>>()?,
                id,
                slug: r.get(1)?,
                revision: r.get(2)?,
                mods: manifest.mods.len(),
                wanted: manifest.mods.len() - left.len(),
                installed: there.keys().filter(|at| !left.contains(at)).count(),
                plugin_rules: manifest.plugin_rules != PluginRules::default(),
                info: manifest.info,
            });
        }
        Ok(all)
    }

    /// The mods of a collection, in the order that names them.
    pub fn collection(&self, id: &str) -> Result<Vec<Member>> {
        let manifest = self.manifest(id)?;
        let mut mods = self.collected(id)?;
        let left = self.left_out(id, &manifest.mods, |at| mods.contains_key(&at))?;
        let shelf = Shelf::read(&self.0)?;
        let members = manifest.mods.into_iter().enumerate().map(|(at, entry)| {
            let versions = mods.remove(&at).unwrap_or_default();
            // Two archives of the same size are nearly always the same one. The installation makes
            // sure of that, which would take too long here.
            let mut there = entry.source.kind == BUNDLE;
            for stored in shelf.candidates(&entry) {
                there |= match stored.is_folder() {
                    true => self.unsure(stored, &entry)?.is_some(),
                    false => stored.fits(&entry) != Some(false),
                };
            }
            let instructions = [&entry.instructions, &entry.source.instructions];
            let instructions = instructions.into_iter().find(|text| !text.is_empty());
            let name = entry.source.logical_filename.as_ref();
            Ok(Member {
                state: match there {
                    _ if !versions.is_empty() => State::Installed,
                    true => State::Ready,
                    false => State::Missing,
                },
                versions,
                origin: entry.origin(),
                instructions: instructions.cloned().unwrap_or_default(),
                filename: name
                    .or(entry.source.file_expression.as_ref())
                    .map(|name| manifest::tidy(name, 200, "?")),
                bytes: entry.source.file_size,
                phase: entry.phase,
                name: entry.title,
                version: entry.version,
                author: entry.author,
                category: entry.details.category,
                optional: entry.optional,
                wanted: !left.contains(&at),
            })
        });
        members.collect()
    }

    /// Adds a collection. `page` is its name and revision on Nexus Mods. This installs none of its
    /// mods, but knows the ones that an earlier revision has in just the same way.
    pub fn add_collection(
        &mut self,
        source: &Path,
        page: Option<(&str, u32)>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Added> {
        let progress: &mut unpack::Report<'_> = &mut progress;
        let _guard = library::lock(&self.1)?;
        let stage = library::stage(&self.1)?;
        let staged = stage.path().join("archive");
        let archive = unpack::copy_archive(source, Some(&staged), None, progress)?;
        let (files, contents) = unpack::open(&staged, stage.path(), progress)?;
        let at = files.iter().position(|file| file.key == manifest::FILE);
        let at = at.ok_or(Failure::new(
            "NOT_COLLECTION",
            "This archive is not a collection. To add a mod, import it instead.",
        ))?;
        if files[at].bytes > manifest::LONGEST {
            return Err(unpack::limit());
        }
        let content = contents.load(&BTreeSet::from([at]), progress)?.remove(&at);
        drop(contents);
        let content = String::from_utf8(content.ok_or(BAD)?).map_err(|_| BAD)?;
        let manifest = Manifest::read(content.as_bytes())?;
        let notes = left_to_user(&files);

        let (slug, revision) = page.unzip();
        let known = self.unchanged(&archive.digest, slug, &manifest)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO collections(id,content,slug,revision) VALUES(?1,?2,?3,?4)
             ON CONFLICT(id) DO UPDATE SET slug=ifnull(excluded.slug,slug),
             revision=ifnull(excluded.revision,revision)",
            params![archive.digest, content, slug, revision],
        )?;
        for (position, version) in known {
            tx.execute(
                "INSERT OR IGNORE INTO collection_mods(collection_id,position,variant_id)
                 VALUES(?1,?2,?3)",
                params![archive.digest, position, version],
            )?;
        }
        if let Some(page) = page {
            install::link(&tx, &archive.digest, page, &manifest, &notes)?;
        }
        library::keep_archive(tx, &self.1, stage.path(), &archive, progress)?;
        Ok(Added {
            id: archive.digest,
            notes,
        })
    }

    /// The versions of other revisions for the mods that need the same files. To install them
    /// again would read each of these files.
    fn unchanged(
        &self,
        id: &str,
        slug: Option<&str>,
        manifest: &Manifest,
    ) -> Result<HashMap<usize, String>> {
        let mut query = self
            .0
            .prepare("SELECT id,slug,content FROM collections WHERE id<>?1 ORDER BY rowid DESC")?;
        let mut rows = query.query([id])?;
        let mut known = HashMap::new();
        while let Some(r) = rows.next()? {
            let other = Manifest::read(r.get::<_, String>(2)?.as_bytes())?;
            let page: Option<String> = r.get(1)?;
            if !related((slug, &manifest.info), (page.as_deref(), &other.info)) {
                continue;
            }
            let versions = self.collected(&r.get::<_, String>(0)?)?;
            let before = profile::pair(&other.mods, &manifest.mods);
            for (at, before) in before.into_iter().enumerate() {
                let same = |old: &usize| manifest.mods[at].same_files(&other.mods[*old]);
                let version = before.filter(same).and_then(|old| versions.get(&old));
                if let Some(version) = version {
                    known.entry(at).or_insert_with(|| version[0].clone());
                }
            }
        }
        Ok(known)
    }

    /// Takes a collection out of a profile, whose mods stay as they are. It leaves the library with
    /// the last profile that has it.
    pub fn leave_collection(&mut self, id: &str, profile: &str) -> Result<()> {
        let sql = "DELETE FROM profile_collections WHERE collection_id=?1 AND profile_id=?2";
        self.0.execute(sql, [id, profile])?;
        let sql = "SELECT 1 FROM profile_collections WHERE collection_id=?1";
        if self.0.prepare(sql)?.exists([id])? {
            return Ok(());
        }
        self.remove_collection(id)
    }
    /// Its mods stay in the library and in every profile. Its rules for LOOT do not count any more.
    pub fn remove_collection(&mut self, id: &str) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tx.execute("DELETE FROM collections WHERE id=?1", [id])? == 0 {
            return Err(GONE);
        }
        let names = library::EXTENSIONS.map(|extension| format!("{id}.{extension}"));
        let stage = library::give_up(&self.1, &names, "")?;
        tx.commit()?;
        library::clear(&self.0, &self.1, &stage);
        Ok(())
    }

    /// Lets a version that the user installed stand for a mod of a collection, or none.
    pub fn set_collected(
        &mut self,
        id: &str,
        position: usize,
        version: Option<&str>,
    ) -> Result<()> {
        if position >= self.manifest(id)?.mods.len() {
            return Err(GONE);
        }
        let Some(version) = version else {
            let sql = "DELETE FROM collection_mods WHERE collection_id=?1 AND position=?2";
            self.0.execute(sql, params![id, position])?;
            return Ok(());
        };
        let mut known = self.0.prepare("SELECT 1 FROM variants WHERE id=?1")?;
        if !known.exists([version])? {
            return Err(Failure::new(
                "MISSING_VERSION",
                "This version is no longer available.",
            ));
        }
        self.collect(id, position, version, None)
    }

    fn collect(
        &self,
        id: &str,
        position: usize,
        version: &str,
        changes: Option<&str>,
    ) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO collection_mods(collection_id,position,variant_id,changes_id)
             VALUES(?1,?2,?3,?4)",
            params![id, position, version, changes],
        )?;
        Ok(())
    }

    /// Installs a mod the way the collection wants it: from `archive`, whose checksums can be known,
    /// or without one from what is in the library or in the collection.
    pub fn install_collected(
        &mut self,
        id: &str,
        position: usize,
        archive: Option<(Package, Option<&Sums>)>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        let progress: &mut unpack::Report<'_> = &mut progress;
        let manifest = self.manifest(id)?;
        let entry = manifest.mods.get(position).ok_or(GONE)?;
        let _guard = library::wait(&self.1, progress)?;
        let _brief = library::Brief::begin();
        let stage = library::stage(&self.1)?;
        let stage = stage.path();
        let mut notes = Vec::new();

        let mut md5 = None;
        let mut same = true;
        let mut package = if entry.source.kind == BUNDLE {
            self.unbundle(id, position, entry, stage, progress)?
        } else if let Some((package, sums)) = archive {
            same = if entry.source.md5.is_some() {
                let path = &package.path;
                let info = path.symlink_metadata()?;
                let known = sums.filter(|sums| sums.fit(&info));
                md5 = Some(match known {
                    Some(sums) => sums.md5.clone(),
                    None => unpack::md5(path, progress)?,
                });
                md5 == entry.source.md5
            } else {
                let bytes = package.archive.bytes;
                entry.source.file_size.is_none_or(|size| size == bytes)
            };
            if !same && entry.exact() {
                return Err(OTHER_ARCHIVE);
            }
            if !same {
                notes.push("The collection was made with another file of this mod, but allows newer ones. Check this mod before you play.".into());
            }
            package
        } else {
            let version = self.archive_for(entry, progress)?;
            let version = version.ok_or(Failure::new(
                "NOT_DOWNLOADED",
                "Download this mod first. The library does not have it yet.",
            ))?;
            if version.starts_with(FOLDER) {
                self.collect(id, position, &version, None)?;
                self.note_installed(id, &entry.title, &[])?;
                return Ok(ImportResult {
                    variant_id: version,
                    already_imported: true,
                    repaired: false,
                    notes,
                });
            }
            self.stored_package(&version, &mut *progress)?
        };
        package.member = Some(Membership {
            collection: id.to_owned(),
            plugins: manifest.lines(),
        });

        let mut choices = Vec::new();
        let wanted = entry.choices.as_ref().filter(|all| all.kind == "fomod");
        if package.program.is_some() {
            // It gets a folder of its own with all its files, whatever was in the mod of the author.
        } else if !entry.hashes.is_empty() {
            let files = entry.hashes.iter();
            let wanted = files.map(|file| (entry.own_path(&file.path), file.md5.clone()));
            let wanted: Vec<_> = wanted.collect();
            let lacking;
            (package, lacking) = package.exact(&wanted, stage, progress)?;
            if lacking.len() == wanted.len() {
                return Err(OTHER_ARCHIVE);
            }
            if let Some(first) = entry.log("not in the archive", &lacking) {
                notes.push(format!("The archive lacks {} of the files that the collection asks for, such as “{first}”. Check this mod before you play.", lacking.len()));
            }
        } else if let (Some(wanted), "fomod") = (wanted, package.kind) {
            let steps = self.plan(&package, None, &[])?.steps;
            let mut lacking;
            (choices, lacking) = choose(&steps, &wanted.options);
            let steps = self.plan(&package, None, &choices)?.steps;
            for choice in &choices {
                let options = &steps[choice.step].groups[choice.group].options;
                let refused = choice.options.iter().map(|&at| &options[at]);
                let refused = refused.filter(|option| !option.selected);
                lacking.extend(refused.map(|option| option.name.clone()));
            }
            if let Some(first) = entry.log("not possible in the installer", &lacking) {
                notes.push(format!("The installer of this mod does not allow everything that the collection asks for, such as “{first}”. Check this mod before you play."));
            }
        } else if wanted.is_some() {
            notes.push("The collection chose options in an installer that this archive does not have. Atrium took what the archive suggests. Check this mod before you play.".into());
        } else if package.kind != "plain" {
            notes.push("The collection does not say what to choose in this archive, so Atrium took what it suggests. Check this mod before you play.".into());
        }

        let details = entry.metadata(entry.title.clone());
        let mut result = self.import_collected(&package, details, &choices, progress)?;
        if let Some((mod_id, file_id)) = entry.on_nexus() {
            let file_id = same.then_some(file_id);
            nexus::link(&self.0, &result.variant_id, mod_id, file_id)?;
        }
        if let Some(md5) = md5 {
            self.know_md5(&package.archive.digest, &md5)?;
        }
        let version = &result.variant_id;
        let changes = match package.program {
            Some(_) => None,
            None => self.change(id, position, entry, version, stage, &mut notes, progress)?,
        };
        self.collect(id, position, version, changes.as_deref())?;
        self.note_installed(id, &entry.title, &notes)?;
        result.notes.extend(notes);
        Ok(result)
    }

    fn import_collected(
        &mut self,
        package: &Package,
        details: Metadata,
        choices: &[crate::installer::Choice],
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        let done = self.install(
            &package.path,
            Some(package),
            details,
            Some(choices),
            None,
            progress,
        );
        done.map_err(|failure| match failure.code {
            "INSTALLER" if package.kind != "plain" => Failure {
                message: format!("The choices of the collection do not fit this installer. {} Import this archive as usual, then choose the new version for the collection.", failure.message).into(),
                ..failure
            },
            _ => failure,
        })
    }

    /// The files of a version from another manager whose MD5 has to be worked out before it can
    /// stand for a mod of a collection. None if it cannot. Nobody knows what was chosen in its
    /// installer, or whether the changes of a collection are in it already.
    fn unsure(&self, stored: &Stored, entry: &Entry) -> Result<Option<Vec<String>>> {
        let from = stored.page.zip(stored.file);
        if from.is_none()
            || from != entry.on_nexus()
            || entry.choices.is_some()
            || !entry.patches.is_empty()
        {
            return Ok(None);
        }
        let mut unsure = Vec::new();
        if entry.hashes.is_empty() {
            // Another manager can have the files of an ENB in Data, where they do nothing.
            return Ok((!entry.beside_game()).then_some(unsure));
        }
        let wanted = entry.hashes.iter().map(|file| {
            let (_, key) = data_path(&entry.own_path(&file.path))?;
            Some((key, &file.md5))
        });
        let Some(mut wanted) = wanted.collect::<Option<HashMap<_, _>>>() else {
            return Ok(None);
        };
        let mut query = self.0.prepare(
            "SELECT f.path_key,f.digest,m.md5 FROM variant_files f
             LEFT JOIN archive_md5 m ON m.digest=f.digest WHERE f.variant_id=?1",
        )?;
        let mut rows = query.query([&stored.variant_id])?;
        while let Some(r) = rows.next()? {
            let md5: Option<String> = r.get(2)?;
            match (wanted.remove(&r.get::<_, String>(0)?), md5) {
                (Some(_), None) => unsure.push(r.get(1)?),
                (Some(wanted), Some(md5)) if wanted.eq_ignore_ascii_case(&md5) => (),
                _ => return Ok(None),
            }
        }
        Ok(wanted.is_empty().then_some(unsure))
    }

    /// A version that comes from the archive which a collection asks for, or else from the same
    /// file on Nexus Mods by way of another manager.
    fn archive_for(
        &self,
        entry: &Entry,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Option<String>> {
        let shelf = Shelf::read(&self.0)?;
        for stored in shelf.candidates(entry).filter(|all| !all.is_folder()) {
            let fits = match stored.fits(entry) {
                Some(fits) => fits,
                None => self.archive_md5(&stored.digest, progress)? == entry.source.md5,
            };
            if fits {
                return Ok(Some(stored.variant_id.clone()));
            }
        }
        for stored in shelf.candidates(entry).filter(|all| all.is_folder()) {
            for digest in self.unsure(stored, entry)?.unwrap_or_default() {
                let blob = library::object(&self.1, &digest, false)?;
                // A tool can have written to it. Its MD5 would then stay wrong for good.
                if crate::preview::digest(&blob).as_ref() == Some(&digest) {
                    self.know_md5(&digest, &unpack::md5(&blob, progress)?)?;
                }
            }
            if self
                .unsure(stored, entry)?
                .is_some_and(|all| all.is_empty())
            {
                return Ok(Some(stored.variant_id.clone()));
            }
        }
        Ok(None)
    }

    /// The MD5 of an archive in the library, which is only worked out once.
    fn archive_md5(
        &self,
        digest: &str,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Option<String>> {
        let sql = "SELECT md5 FROM archive_md5 WHERE digest=?1";
        let known = self.0.query_row(sql, [digest], |r| r.get(0)).optional()?;
        if known.is_some() {
            return Ok(known);
        }
        let Some((path, _)) = library::stored(&self.1, digest)? else {
            return Ok(None);
        };
        let md5 = unpack::md5(&path, progress)?;
        self.know_md5(digest, &md5)?;
        Ok(Some(md5))
    }
    fn know_md5(&self, digest: &str, md5: &str) -> Result<()> {
        let sql = "INSERT OR IGNORE INTO archive_md5(digest,md5) VALUES(?1,?2)";
        self.0.execute(sql, [digest, md5])?;
        Ok(())
    }

    /// The files in the archive of a collection.
    fn inside(
        &self,
        id: &str,
        progress: &mut unpack::Report<'_>,
    ) -> Result<(Vec<unpack::Member>, unpack::Contents)> {
        let (path, _) = library::stored(&self.1, id)?.ok_or(Failure::new(
            "MISSING_ARCHIVE",
            "The library has lost the archive of this collection. Add the collection again to repair it.",
        ))?;
        unpack::open(&path, &self.staging()?, progress)
    }

    /// Makes an archive of the files that a collection has for one of its mods, and opens it.
    fn unbundle(
        &self,
        id: &str,
        position: usize,
        entry: &Entry,
        stage: &Path,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Package> {
        let folder = entry.source.file_expression.as_ref();
        let folder = format!("bundled/{}", folder.unwrap_or(&entry.name));
        let (_, key) = check_path(&folder, false).ok_or(BAD)?;
        let (files, contents) = self.inside(id, progress)?;
        // The first collections had an archive there instead of a folder.
        let packed = files.iter().position(|file| file.key == key);
        let start = format!("{key}/");
        let wanted = (0..files.len()).filter(|&at| match packed {
            Some(packed) => at == packed,
            None => files[at].key.starts_with(&start),
        });
        let wanted: BTreeSet<_> = wanted.collect();
        if wanted.is_empty() {
            return Err(BAD);
        }
        let digests = contents.extract(&wanted, stage, progress)?;
        let dest = stage.join(format!("{MADE}{position}.zip"));
        if let Some(packed) = packed {
            retry(|| fs::rename(stage.join(&digests[&packed]), &dest))?;
            return Package::open_in(Some(&self.staging()?), &dest, None, progress);
        }
        let depth = start.matches('/').count();
        let inner = wanted.iter().filter_map(|at| {
            let rest = files[*at].path.splitn(depth + 1, '/').nth(depth)?;
            Some((entry.own_path(rest), stage.join(&digests[at])))
        });
        new_zip(&dest, inner.collect(), progress)?;
        Package::as_is(&dest, progress)
    }

    /// Makes a version of the files that a collection changes in another one, if there are any.
    #[allow(clippy::too_many_arguments)]
    fn change(
        &mut self,
        id: &str,
        position: usize,
        entry: &Entry,
        version: &str,
        stage: &Path,
        notes: &mut Vec<String>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Option<String>> {
        if entry.patches.is_empty() {
            return Ok(None);
        }
        let installed = self.data_files(version)?;
        let (files, contents) = self.inside(id, progress)?;
        let places = files.iter().map(|file| file.key.as_str()).zip(0..);
        let places: HashMap<_, usize> = places.collect();

        let mut found = Vec::new();
        let [mut unknown, mut other, mut damaged] = [const { Vec::new() }; 3];
        for (file, crc) in &entry.patches {
            let own = data_path(&entry.own_path(file));
            let own = own.and_then(|(_, key)| installed.get(&key));
            let own = own.filter(|(_, file)| file.bytes <= patch::MAX);
            let patch = check_path(&format!("patches/{}/{file}.diff", entry.name), false);
            let patch = patch.and_then(|(_, key)| places.get(key.as_str()).copied());
            let patch = patch.filter(|&at| files[at].bytes <= patch::MAX);
            match own.zip(patch).zip(u32::from_str_radix(crc, 16).ok()) {
                Some(((own, patch), crc)) => found.push((file, own, patch, crc)),
                None => unknown.push(file.clone()),
            }
        }
        let wanted = found.iter().map(|(_, _, patch, _)| *patch).collect();
        let patches = contents.extract(&wanted, stage, progress)?;
        let mut changed = Vec::new();
        for (at, (file, (path, old), patch, crc)) in found.iter().enumerate() {
            unpack::report(progress, "Changing files", at as u64, found.len() as u64)?;
            let old = fs::read(library::object(&self.1, &old.digest, false)?)?;
            if crc32fast::hash(&old) != *crc {
                other.push((*file).clone());
                continue;
            }
            let patch = fs::read(stage.join(&patches[patch]))?;
            let Some(new) = patch::apply(&old, &patch) else {
                damaged.push((*file).clone());
                continue;
            };
            let place = stage.join(format!("changed-{at}"));
            fs::write(&place, new)?;
            changed.push((path.clone(), place));
        }
        let left = [
            entry.log("nothing to change, or no change for it", &unknown),
            entry.log("not the file that the change was made for", &other),
            entry.log("the change is damaged", &damaged),
        ];
        if let Some(file) = left.into_iter().flatten().next() {
            notes.push(format!("The collection changes files of this mod, but some of the changes do not fit this archive, such as those of “{file}”. Atrium left these files as they are. Check this mod before you play."));
        }
        if changed.is_empty() {
            return Ok(None);
        }
        let dest = stage.join(format!("{MADE}{position}{CHANGES}"));
        new_zip(&dest, changed, progress)?;
        let package = Package::as_is(&dest, progress)?;
        let details = entry.metadata(ending(&entry.title, " (changes)", 64));
        let made = self.import_collected(&package, details, &[], progress)?;
        Ok(Some(made.variant_id))
    }

    /// The rules for LOOT that the collections of a profile bring, each with the name of the
    /// collection.
    pub fn collected_rules(&self, profile: &str) -> Result<Vec<(String, PluginRules)>> {
        let mut query = self.0.prepare(
            "SELECT content FROM collections JOIN profile_collections ON collection_id=id
             WHERE profile_id=?1 ORDER BY collections.rowid",
        )?;
        let mut rows = query.query([profile])?;
        let mut all = Vec::new();
        while let Some(r) = rows.next()? {
            let manifest = Manifest::read(r.get::<_, String>(0)?.as_bytes())?;
            all.push((manifest.info.name, manifest.plugin_rules));
        }
        Ok(all)
    }
}
