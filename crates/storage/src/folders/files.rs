//! `Mods/<name and version>` has the files of a version, and `Mod archives` what they came from.
//!
//! Each file there is another name for one in `blobs` or `archives`, so it takes no space. That
//! also means that writing to it changes the library, which has nothing to repair it with if no
//! archive has this file. So such files are read-only, and archives always are. The mark belongs
//! to the file, not to the name. What a deployment copies does not get it.
//!
//! A repair of the library puts a new file in the place of a changed one. The one that somebody
//! wrote to keeps its name in `Mods`, and so does one that a program put there instead. Nothing
//! but `replace` takes it away, and that only happens once the change is somewhere else or the
//! user does not want it.
//!
//! All of this is made in the background and gives way to everything else.
use super::{free, safe};
use crate::{
    deployment,
    journal::{is_link, retry},
    library, logs,
    path_key::{check_path, plain_path},
    preview,
    runs::Gathered,
    unpack, Failure, Result, Store, Target,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fmt::Write as _,
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MODS: &str = "Mods";
/// Windows takes `Archives` for `archives`, where the files have their digests for names.
const ARCHIVES: &str = "Mod archives";
/// Which folder and file is whose. Without it, Atrium finds that out again by the names.
const NAMES: &str = "folders.json";
/// Explorer cannot open or delete anything with a longer path than this.
const LONGEST_FILE: usize = 259;
const LONGEST_FOLDER: usize = 247;

#[derive(Clone, Default, PartialEq, Deserialize, Serialize)]
struct Names {
    /// By the ID of the version.
    mods: BTreeMap<String, String>,
    /// By the digest of the archive.
    archives: BTreeMap<String, String>,
}
impl Names {
    fn read(library: &Path) -> Self {
        let text = fs::read(library.join(NAMES)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }
    fn write(&self, library: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(library.join("staging"))?;
        file.write_all(&serde_json::to_vec(self).expect("plain data"))?;
        file.persist(library.join(NAMES))
            .map_err(|error| error.error)?;
        Ok(())
    }
}

/// A version in the catalogue.
#[derive(PartialEq)]
struct Listed {
    id: String,
    /// The name that its folder should have.
    name: String,
    /// What it came from, by digest and file name. The library does not always have that.
    archive: Option<(String, String)>,
}

/// What is known about the folders since Atrium started.
#[derive(Default)]
pub struct Tidy {
    /// What the catalogue had as everything was in place.
    done: Option<Vec<Listed>>,
    checked: HashSet<String>,
    /// The drive of the library has no hard links, so there are no folders either.
    unfit: bool,
    /// Some folders have to be compared again.
    again: bool,
    /// When somebody last looked for changed files.
    looked: Option<SystemTime>,
    /// By version.
    edited: BTreeMap<String, Vec<Edited>>,
}
impl Tidy {
    /// The changed files that nobody decided about yet.
    pub fn edited(&self) -> Vec<&Edited> {
        self.edited.values().flatten().collect()
    }
}

/// A file in `Mods` that is not what the mod has.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Edited {
    pub variant_id: String,
    pub path: String,
}
/// The mod that gets the changed files, and the profile in which it is on.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    pub name: String,
    pub target: Target,
}

#[derive(Debug, PartialEq)]
enum Filled {
    Done,
    /// A program may still be writing to something.
    Again,
    Stopped,
}
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Fine,
    Again,
    Edited,
}
/// How long nobody may have written to a file before it counts as finished.
const CALM: Duration = Duration::from_secs(5);
/// Whatever is this much newer than its version was not written by the installation.
const INSTALLED: Duration = Duration::from_secs(60);

/// Names for all of these. Whoever has one that still fits keeps it.
fn assign(all: &[(String, String)], old: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let (mut taken, mut names) = (HashSet::new(), BTreeMap::new());
    for (id, base) in all {
        let fits = |name: &&String| {
            let number = name.strip_prefix(base.as_str());
            number.is_some_and(|rest| {
                let inner = rest
                    .strip_prefix(" (")
                    .and_then(|rest| rest.strip_suffix(')'));
                rest.is_empty() || inner.is_some_and(|n| n.parse::<u32>().is_ok())
            })
        };
        if let Some(name) = old.get(id).filter(fits) {
            if taken.insert(super::key(name)) {
                names.insert(id.clone(), name.clone());
            }
        }
    }
    for (id, base) in all {
        if !names.contains_key(id) {
            names.insert(id.clone(), free(base, &mut taken));
        }
    }
    names
}

/// Whether Explorer can open and delete a file at this place.
fn fits(path: &Path) -> bool {
    let units = |path: &Path| plain_path(&path.to_string_lossy()).encode_utf16().count();
    units(path) <= LONGEST_FILE && path.parent().is_none_or(|f| units(f) <= LONGEST_FOLDER)
}

/// Makes the folders down to `to`, which is inside of `root`. Answers false if there is a link or a
/// file on the way, because nothing may go to another place through one.
fn make_way(root: &Path, to: &Path, seen: &mut HashSet<PathBuf>) -> io::Result<bool> {
    if seen.contains(to) {
        return Ok(true);
    }
    if to != root
        && !to
            .parent()
            .map_or(Ok(false), |up| make_way(root, up, seen))?
    {
        return Ok(false);
    }
    match fs::create_dir(to) {
        Err(error) if error.kind() != ErrorKind::AlreadyExists => return Err(error),
        _ => (),
    }
    let real = preview::real_directory(to);
    if real {
        seen.insert(to.to_owned());
    }
    Ok(real)
}

/// Gives a file of the library a second name.
fn add_name(file: &Path, name: &Path, read_only: bool) -> io::Result<()> {
    preview::keeping(file, || {
        if read_only {
            set_read_only(file)?;
        }
        fs::hard_link(file, name)
    })
}
fn mark(file: &Path) -> io::Result<()> {
    preview::keeping(file, || set_read_only(file))
}
fn set_read_only(file: &Path) -> io::Result<()> {
    let mut mark = fs::metadata(file)?.permissions();
    mark.set_readonly(true);
    fs::set_permissions(file, mark)
}
/// Where the library keeps a file, which has an extension if it is an archive.
fn home(library: &Path, file: &str) -> PathBuf {
    let folder = if file.contains('.') {
        "archives"
    } else {
        "blobs"
    };
    library.join(folder).join(file)
}

/// The links of a version that is about to go, for `library::give_up`: the file that each one
/// belongs to, and its place in the library.
pub(crate) fn links_of(db: &Connection, library: &Path, id: &str) -> Result<String> {
    let names = Names::read(library);
    let mut lines = String::new();
    if let Some(folder) = names.mods.get(id) {
        let sql = "SELECT digest,display_path FROM variant_files WHERE variant_id=?1";
        let mut find = db.prepare(sql)?;
        let mut rows = find.query([id])?;
        while let Some(r) = rows.next()? {
            let (digest, path): (String, String) = (r.get(0)?, r.get(1)?);
            let _ = writeln!(lines, "{digest}\t{MODS}/{folder}/{path}");
        }
    }
    let sql = "SELECT digest FROM archives WHERE variant_id=?1
               AND digest NOT IN (SELECT digest FROM archives WHERE variant_id<>?1)";
    let archive: Option<String> = db.query_row(sql, [id], |r| r.get(0)).optional()?;
    if let Some(digest) = archive {
        let there = library::stored(library, &digest)?;
        if let Some(((_, end), name)) = there.zip(names.archives.get(&digest)) {
            let _ = writeln!(lines, "{digest}.{end}\t{ARCHIVES}/{name}.{end}");
        }
    }
    Ok(lines)
}
/// Deletes those that are still names of these files, and the folders that are empty then. What
/// the user put there stays.
pub(crate) fn drop_links(library: &Path, lines: &str) -> io::Result<()> {
    let (mut folders, mut locked) = (BTreeSet::new(), None);
    for (file, place) in lines.lines().filter_map(|line| line.split_once('\t')) {
        let inside = [MODS, ARCHIVES].iter().any(|top| {
            let rest = place.strip_prefix(top).and_then(|p| p.strip_prefix('/'));
            // Being stopped can cut the list short in the middle of a name.
            rest.is_some_and(|rest| check_path(rest, false).is_some())
        });
        let link = library.join(place);
        if !inside || !preview::is_linked(&home(library, file), &link) {
            continue;
        }
        match retry(|| fs::remove_file(&link)) {
            Err(error) if error.kind() != ErrorKind::NotFound => locked = Some(error),
            _ => folders.extend(link.parent().map(Path::to_owned)),
        }
    }
    let top = library.join(MODS);
    for folder in folders.into_iter().rev() {
        let mut up = Some(folder.as_path());
        while let Some(folder) = up.filter(|up| up.starts_with(&top) && *up != top) {
            if fs::remove_dir(folder).is_err() {
                break;
            }
            up = folder.parent();
        }
    }
    locked.map_or(Ok(()), Err)
}

impl Store {
    fn listed(&self) -> Result<Vec<Listed>> {
        let sql = "SELECT v.id,v.name||' '||v.version,a.digest,a.filename FROM variants v
                   LEFT JOIN archives a ON a.variant_id=v.id ORDER BY v.rowid";
        let mut find = self.0.prepare(sql)?;
        let all = find.query_map([], |r| {
            Ok(Listed {
                id: r.get(0)?,
                name: safe(&r.get::<_, String>(1)?),
                archive: r.get::<_, Option<_>>(2)?.zip(r.get(3)?),
            })
        })?;
        Ok(all.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether an archive in the library has a file with these contents.
    fn is_restorable(&self, digest: &str) -> Result<bool> {
        let sql = "SELECT DISTINCT a.digest FROM variant_files f
                   JOIN archives a ON a.variant_id=f.variant_id WHERE f.digest=?1";
        let mut find = self.0.prepare_cached(sql)?;
        for archive in find.query_map([digest], |r| r.get::<_, String>(0))? {
            if library::stored(&self.1, &archive?)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Brings `Mods` and `Mod archives` up to date, for a worker that calls this again and again.
    /// Answers false if something else needed the library or a program runs. The next call then goes
    /// on where this one stopped.
    pub fn tidy_folders(&self, tidy: &mut Tidy) -> Result<bool> {
        if tidy.unfit {
            return Ok(true);
        }
        tidy.looked.get_or_insert_with(SystemTime::now);
        let listed = self.listed()?;
        let there: HashSet<_> = listed.iter().map(|one| &*one.id).collect();
        let names = (!tidy.edited.is_empty()).then(|| Names::read(&self.1));
        tidy.edited.retain(|id, files| {
            let folder = names.as_ref().and_then(|names| names.mods.get(id));
            let folder = folder.map(|name| self.1.join(MODS).join(name));
            files.retain(|file| self.is_edited(folder.as_deref(), file).unwrap_or(true));
            there.contains(&**id) && !files.is_empty()
        });
        if tidy.done.as_ref() == Some(&listed) && !tidy.again {
            return Ok(true);
        }
        if unpack::is_busy() || !self.open_runs()?.is_empty() {
            return Ok(false);
        }
        let Some(guard) = library::spare_lock(&self.1)? else {
            return Ok(false);
        };
        let _spare = library::Spare::begin();
        // Dropped before `_spare`, so that whoever waits for that finds the library free.
        let _guard = guard;
        if deployment::idle(&self.0).is_err() {
            return Ok(false);
        }
        if tidy.checked.is_empty() && !has_links(&self.1)? {
            logs::error("Folders with names: this drive has no hard links, so there are none.");
            tidy.unfit = true;
            return Ok(true);
        }
        // An archive that comes or goes can change which files of other versions can be restored.
        let archives = |all: &[Listed]| all.iter().filter(|one| one.archive.is_some()).count();
        if tidy
            .done
            .as_ref()
            .is_some_and(|done| archives(done) != archives(&listed))
        {
            tidy.checked.clear();
        }
        preview::recall(&self.2);
        let filled = self.fill_all(&listed, tidy)?;
        tidy.again = filled != Filled::Done;
        if filled != Filled::Stopped {
            tidy.done = Some(listed);
        }
        Ok(filled == Filled::Done)
    }

    /// Has the folders compared again in which something is new since the last time. This only reads
    /// their lists, so that it can happen each time that the user comes back to Atrium.
    pub fn look_again(&self, tidy: &mut Tidy) {
        let now = SystemTime::now();
        if let Some(last) = tidy.looked.replace(now) {
            for (id, name) in Names::read(&self.1).mods {
                let folder = self.1.join(MODS).join(name);
                if tidy.checked.contains(&id) && is_newer(&folder, last - CALM) {
                    tidy.checked.remove(&id);
                    tidy.again = true;
                }
            }
        }
    }

    /// Finds a name for everything, and gives those folders new names that need one.
    fn name_all(&self, listed: &[Listed], tidy: &mut Tidy) -> Result<Names> {
        let (mut mods, mut archives) = (Vec::new(), Vec::new());
        for one in listed {
            mods.push((one.id.clone(), one.name.clone()));
            if let Some((digest, name)) = &one.archive {
                if library::stored(&self.1, digest)?.is_some() {
                    let name = name.rsplit_once('.').map_or(&**name, |(name, _)| name);
                    archives.push((digest.clone(), safe(name)));
                }
            }
        }
        let old = Names::read(&self.1);
        let names = Names {
            mods: assign(&mods, &old.mods),
            archives: assign(&archives, &old.archives),
        };
        let top = self.1.join(MODS);
        for (id, name) in &names.mods {
            let (from, to) = match old.mods.get(id) {
                Some(before) if before != name => (top.join(before), top.join(name)),
                _ => continue,
            };
            tidy.checked.remove(id);
            if !preview::real_directory(&from) {
                continue;
            }
            // Two mods can also swap their names.
            if to.symlink_metadata().is_ok() {
                drop_links(&self.1, &links_of(&self.0, &self.1, id)?)?;
            } else {
                fs::rename(from, to)?;
            }
        }
        if names != old {
            names.write(&self.1)?;
        }
        Ok(names)
    }

    fn fill_all(&self, listed: &[Listed], tidy: &mut Tidy) -> Result<Filled> {
        let go_on = || library::is_idle() && !unpack::is_busy();
        let names = self.name_all(listed, tidy)?;
        let mut seen = HashSet::new();
        for (digest, name) in &names.archives {
            if tidy.checked.contains(digest) {
                continue;
            }
            if !go_on() {
                return Ok(Filled::Stopped);
            }
            let folder = self.1.join(ARCHIVES);
            if let Some((path, extension)) = library::stored(&self.1, digest)? {
                if make_way(&folder, &folder, &mut seen)? {
                    self.put(&path, &folder.join(format!("{name}.{extension}")), true)?;
                }
            }
            tidy.checked.insert(digest.clone());
        }
        let mut all = Filled::Done;
        for one in listed {
            if tidy.checked.contains(&one.id) {
                continue;
            }
            let folder = self.1.join(MODS).join(&names.mods[&one.id]);
            let mut edited = Vec::new();
            match self.fill(&one.id, &folder, &go_on, &mut edited)? {
                Filled::Stopped => return Ok(Filled::Stopped),
                Filled::Again => all = Filled::Again,
                Filled::Done => drop(tidy.checked.insert(one.id.clone())),
            }
            // Not when it has to stop, because this takes a moment.
            preview::remember(&self.2);
            tidy.edited.insert(one.id.clone(), edited);
        }
        tidy.edited.retain(|_, files| !files.is_empty());
        Ok(all)
    }

    /// Gives a file of the library its name. What is there already stays as it is.
    fn put(&self, file: &Path, name: &Path, read_only: bool) -> Result<()> {
        if !fits(name) {
            return Ok(());
        }
        let done = match name.symlink_metadata() {
            Ok(there) if !read_only || there.permissions().readonly() => Ok(()),
            Ok(_) if preview::is_linked(file, name) => mark(file),
            Ok(_) => Ok(()),
            Err(error) if error.kind() == ErrorKind::NotFound => add_name(file, name, read_only),
            Err(error) => Err(error),
        };
        match done {
            Err(error) if error.kind() == ErrorKind::StorageFull => Err(error.into()),
            // The library lost this file, or it has 1024 names already. The others still count.
            Err(error) => {
                logs::error(format!("Folders with names: {error}"));
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }

    fn fill(
        &self,
        id: &str,
        folder: &Path,
        go_on: &dyn Fn() -> bool,
        edited: &mut Vec<Edited>,
    ) -> Result<Filled> {
        let sql = "SELECT digest,added FROM archives WHERE variant_id=?1";
        let archive = self.0.query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?)));
        let archive: Option<(String, Option<i64>)> = archive.optional()?;
        let (archived, added) = match archive {
            Some((digest, added)) => (library::stored(&self.1, &digest)?.is_some(), added),
            None => (false, None),
        };
        let added = added.and_then(|at| u64::try_from(at).ok());
        let added = added.map(|at| UNIX_EPOCH + Duration::from_millis(at) + INSTALLED);
        let sql = "SELECT digest,path_key,display_path FROM variant_files WHERE variant_id=?1";
        let mut find = self.0.prepare_cached(sql)?;
        let files = find.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let files: Vec<(String, String, String)> = files.collect::<rusqlite::Result<_>>()?;
        let mut seen = HashSet::new();
        let mut all = Filled::Done;
        for (digest, key, path) in files {
            if !go_on() {
                return Ok(Filled::Stopped);
            }
            let name = folder.join(&path);
            let up = name.parent().unwrap_or(folder);
            if !fits(&name) || !make_way(folder.parent().unwrap_or(folder), up, &mut seen)? {
                continue;
            }
            let blob = library::object(&self.1, &digest, false)?;
            let restorable = archived || self.is_restorable(&digest)?;
            let look = match name.symlink_metadata() {
                Ok(there) if there.is_file() && !is_link(&there) => {
                    let new = there
                        .modified()
                        .ok()
                        .zip(added)
                        .is_some_and(|(at, end)| at > end);
                    self.compare((&blob, &digest, &key), &name, new, restorable, go_on)?
                }
                _ => Look::Fine,
            };
            match look {
                Look::Fine => self.put(&blob, &name, !restorable)?,
                Look::Again => all = Filled::Again,
                Look::Edited => edited.push(Edited {
                    variant_id: id.to_owned(),
                    path,
                }),
            }
        }
        Ok(all)
    }

    /// Finds out whether somebody changed a file in `Mods`, and puts back what nobody has to be asked
    /// about. `new` files were written to after the installation.
    fn compare(
        &self,
        (blob, digest, key): (&Path, &String, &str),
        name: &Path,
        new: bool,
        restorable: bool,
        go_on: &dyn Fn() -> bool,
    ) -> Result<Look> {
        if preview::is_linked(blob, name) {
            let holds = preview::recognised(name);
            // Reading everything once would take hours. Most files were never read since they came.
            if holds.as_ref() == Some(digest) || (holds.is_none() && !new) || !restorable {
                return Ok(Look::Fine);
            }
            if !is_calm(name) {
                return Ok(Look::Again);
            }
            if preview::digest(name).as_ref() == Some(digest) {
                return Ok(Look::Fine);
            }
            // The library gets a file of its own again, and this one keeps the change.
            match self.heal(std::slice::from_ref(digest), &mut |_| go_on()) {
                Err(failure) if failure.code == "CANCELLED" => return Ok(Look::Again),
                healed => healed?,
            };
            if preview::is_linked(blob, name) {
                return Ok(Look::Fine);
            }
        }
        if !is_calm(name) {
            return Ok(Look::Again);
        }
        let Some(found) = preview::digest(name) else {
            return Ok(Look::Again);
        };
        let sql = "SELECT 1 FROM variant_files WHERE path_key=?1 AND digest=?2
                   AND variant_id LIKE ?3||'%'";
        let made = params![key, found, crate::runs::MADE];
        // It is a mod already if Atrium was killed right after that.
        let known = found == *digest || self.0.prepare_cached(sql)?.exists(made)?;
        if known || self.is_in_game(digest, name)? {
            return Ok(match self.replace((blob, digest), name, !restorable) {
                Ok(()) => Look::Fine,
                Err(_) => Look::Again,
            });
        }
        Ok(Look::Edited)
    }

    /// Whether this is also the file in the game. Then the next deployment asks about the change.
    fn is_in_game(&self, digest: &str, name: &Path) -> Result<bool> {
        let sql = "SELECT folder FROM deployment";
        let folder: Option<String> = self.0.query_row(sql, [], |r| r.get(0)).optional()?;
        let Some(folder) = folder else {
            return Ok(false);
        };
        let sql = "SELECT path FROM managed_files WHERE digest=?1";
        let mut find = self.0.prepare_cached(sql)?;
        for path in find.query_map([digest], |r| r.get::<_, String>(0))? {
            if preview::is_linked(&Path::new(&folder).join(path?), name) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Puts the file of the library in the place of a changed one, which is gone then.
    fn replace(
        &self,
        (blob, digest): (&Path, &String),
        name: &Path,
        read_only: bool,
    ) -> Result<()> {
        if preview::digest(blob).as_ref() != Some(digest) {
            return Err(Failure::new(
                "NO_ORIGINAL",
                "The library does not have the original file any more, so the changed one stays.",
            ));
        }
        retry(|| fs::remove_file(name))?;
        Ok(add_name(blob, name, read_only)?)
    }

    /// After a repair of these files. A changed one that is also in the game stays there, and nobody
    /// should have to decide about it twice.
    pub(crate) fn follow_repair(&self, digests: &[String]) -> Result<()> {
        let names = Names::read(&self.1);
        if names.mods.is_empty() {
            return Ok(());
        }
        let sql = "SELECT variant_id,display_path FROM variant_files WHERE digest=?1";
        let mut find = self.0.prepare(sql)?;
        for digest in digests {
            let blob = library::object(&self.1, digest, false)?;
            let files = find.query_map([digest], |r| Ok((r.get(0)?, r.get(1)?)))?;
            for file in files {
                let (id, path): (String, String) = file?;
                let Some(folder) = names.mods.get(&id) else {
                    continue;
                };
                let name = self.1.join(MODS).join(folder).join(path);
                if !preview::is_linked(&blob, &name) && self.is_in_game(digest, &name)? {
                    self.replace((&blob, digest), &name, false)?;
                }
            }
        }
        Ok(())
    }

    fn file_of(&self, file: &Edited) -> Result<Option<(String, String)>> {
        let sql =
            "SELECT digest,path_key FROM variant_files WHERE variant_id=?1 AND display_path=?2";
        let args = [&file.variant_id, &file.path];
        let found = self.0.query_row(sql, args, |r| Ok((r.get(0)?, r.get(1)?)));
        Ok(found.optional()?)
    }
    fn is_edited(&self, folder: Option<&Path>, file: &Edited) -> Result<bool> {
        let (Some(folder), Some((digest, _))) = (folder, self.file_of(file)?) else {
            return Ok(false);
        };
        let name = folder.join(&file.path);
        let blob = library::object(&self.1, &digest, false)?;
        Ok(name.is_file() && !preview::is_linked(&blob, &name))
    }

    /// What the user wants with changed files in `Mods`: a mod of their own, or not to have them.
    /// Either way, the mods that they are in get the original back, after the change is safe. Answers
    /// with those that still need a decision.
    pub(crate) fn settle_edited(
        &mut self,
        files: &[Edited],
        keep: Option<&Keep>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Vec<Edited>> {
        let _guard = library::wait(&self.1, progress)?;
        let names = Names::read(&self.1);
        let (mut kept, mut done) = (BTreeMap::new(), Vec::new());
        for file in files {
            let folder = names.mods.get(&file.variant_id);
            let folder = folder.map(|name| self.1.join(MODS).join(name));
            if !self.is_edited(folder.as_deref(), file)? {
                continue;
            }
            let (Some(folder), Some((digest, key))) = (folder, self.file_of(file)?) else {
                continue;
            };
            let name = folder.join(&file.path);
            if !is_calm(&name) {
                return Err(Failure::new(
                    "FILE_BUSY",
                    "Another program is still writing to this file. Save it there, then try again.",
                )
                .about(&file.path));
            }
            let found = preview::digest(&name);
            let source = (file.path.clone(), name.clone(), file.path.clone(), false);
            // Two mods can have different changes at one place. The other one is the next question.
            let (first, _) = kept.entry(key).or_insert((found.clone(), source));
            if keep.is_none() || *first == found {
                done.push((digest, name, found));
            }
        }
        if done.is_empty() {
            return Ok(Vec::new());
        }
        if let Some(keep) = keep {
            let mut event = self
                .2
                .begin("capture", keep.name.trim(), Some(&keep.target));
            let files = kept.into_iter().map(|(key, (_, file))| (key, file));
            let from = Gathered {
                name: keep.name.clone(),
                filename: "Files that were changed in Mods".into(),
                time: crate::events::now(),
                asked: true,
                game: false,
            };
            let made = self.make_version(from, files.collect(), Some(&keep.target), progress);
            if let Ok(made) = &made {
                event.detail("variantId", made.variant_id.as_str());
            }
            event.end(made)?;
        }
        for (digest, name, found) in done {
            // Written to since then, so this is another question.
            if preview::digest(&name) != found {
                continue;
            }
            let blob = library::object(&self.1, &digest, false)?;
            self.heal(std::slice::from_ref(&digest), &mut |_| true)?;
            self.replace((&blob, &digest), &name, !self.is_restorable(&digest)?)?;
        }
        let mut left = Vec::new();
        for file in files {
            let folder = names.mods.get(&file.variant_id);
            let folder = folder.map(|name| self.1.join(MODS).join(name));
            if self.is_edited(folder.as_deref(), file)? {
                left.push(file.clone());
            }
        }
        Ok(left)
    }

    /// The folder with the files of a version, which is made right away if it is not there yet.
    pub(crate) fn mod_folder(&self, id: &str) -> Result<String> {
        let top = self.1.join(MODS);
        let guard = library::lock(&self.1);
        let listed = self.listed()?;
        if !listed.iter().any(|one| one.id == id) {
            return Err(Failure::new(
                "MISSING_VERSION",
                "This version is no longer available.",
            ));
        }
        let folder = match (Names::read(&self.1).mods.get(id), guard.is_ok()) {
            // The worker gives it another name, if it needs one.
            (Some(name), _) => top.join(name),
            (None, true) => {
                let names = self.name_all(&listed, &mut Tidy::default())?;
                top.join(&names.mods[id])
            }
            (None, false) => top,
        };
        // What is there can be shown while something else needs the library.
        if guard.is_ok() || !folder.is_dir() {
            guard.as_ref().map_err(Failure::clone)?;
        }
        if guard.is_ok() && has_links(&self.1)? {
            self.fill(id, &folder, &|| true, &mut Vec::new())?;
        }
        if !folder.is_dir() {
            return Err(Failure::new(
                "NO_FOLDER",
                "The drive of the library cannot give files a second name, so there is no folder to open.",
            ));
        }
        Ok(plain_path(&folder.to_string_lossy()))
    }

    /// What of `Mods` and `Mod archives` can be left behind, because it is only another name.
    pub(crate) fn named_files(&self) -> Result<HashSet<PathBuf>> {
        let names = Names::read(&self.1);
        let mut found = HashSet::new();
        let mut add = |lines: String| {
            for (file, place) in lines.lines().filter_map(|line| line.split_once('\t')) {
                if preview::is_linked(&home(&self.1, file), &self.1.join(place)) {
                    found.insert(PathBuf::from(place));
                }
            }
        };
        for id in names.mods.keys() {
            add(links_of(&self.0, &self.1, id)?);
        }
        for (digest, name) in &names.archives {
            if let Some((_, extension)) = library::stored(&self.1, digest)? {
                add(format!(
                    "{digest}.{extension}\t{ARCHIVES}/{name}.{extension}"
                ));
            }
        }
        Ok(found)
    }
}

/// Whether nobody writes to a file any more.
fn is_calm(file: &Path) -> bool {
    let time = file.symlink_metadata().and_then(|meta| meta.modified());
    // The clock of the computer can go back.
    if time.is_ok_and(|time| time.elapsed().is_ok_and(|age| age < CALM)) {
        return false;
    }
    let mut options = fs::File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Fails while a program has it open for writing.
        options.share_mode(0x1);
    }
    options.open(file).is_ok()
}
/// Whether a folder has a file in it that was made or written to after `time`.
fn is_newer(folder: &Path, time: SystemTime) -> bool {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let Ok(meta) = entry.metadata() else {
                return false;
            };
            if meta.is_dir() && !is_link(&meta) {
                return is_newer(&entry.path(), time);
            }
            let times = [meta.modified(), meta.created()];
            times.into_iter().flatten().any(|at| at > time)
        })
}

fn has_links(library: &Path) -> Result<bool> {
    let stage = library::stage(library)?;
    let file = stage.path().join("one");
    fs::write(&file, "")?;
    Ok(fs::hard_link(&file, stage.path().join("two")).is_ok())
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
