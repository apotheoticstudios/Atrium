//! `Mods/<name and version>` has the files of a version, and `Mod archives` what they came from.
//!
//! Each file there is another name for one in `blobs` or `archives`, so it takes no space. That
//! also means that writing to it changes the library, which has nothing to repair it with if no
//! archive has this file. So such files are read-only, and archives always are. The mark belongs
//! to the file, not to the name. What a deployment copies does not get it.
//!
//! All of this is made in the background and gives way to everything else.
use super::{free, safe};
use crate::{
    deployment, journal::retry, library, logs, path_key::check_path, path_key::plain_path, preview,
    unpack, Result, Store,
};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    fmt::Write as _,
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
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
}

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
        let listed = self.listed()?;
        if tidy.done.as_ref() == Some(&listed) {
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
        let finished = self.fill_all(&listed, tidy);
        preview::remember(&self.2);
        if finished? {
            tidy.done = Some(listed);
            return Ok(true);
        }
        Ok(false)
    }

    fn fill_all(&self, listed: &[Listed], tidy: &mut Tidy) -> Result<bool> {
        let go_on = || library::is_idle() && !unpack::is_busy();
        let (mut mods, mut archives) = (Vec::new(), Vec::new());
        for one in listed {
            let archive = match &one.archive {
                Some((digest, _)) => library::stored(&self.1, digest)?,
                None => None,
            };
            match (archive, &one.archive) {
                (Some((path, extension)), Some((digest, name))) => {
                    let name = name.rsplit_once('.').map_or(&**name, |(name, _)| name);
                    archives.push((digest.clone(), safe(name), path, extension));
                }
                // shortcut: only versions that nothing can restore, until an edit of the others
                // leads to a question.
                _ => mods.push((one.id.clone(), one.name.clone())),
            }
        }
        let old = Names::read(&self.1);
        let bases: Vec<_> = archives
            .iter()
            .map(|a| (a.0.clone(), a.1.clone()))
            .collect();
        let names = Names {
            mods: assign(&mods, &old.mods),
            archives: assign(&bases, &old.archives),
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

        let mut seen = HashSet::new();
        for (digest, _, path, extension) in &archives {
            if tidy.checked.contains(digest) {
                continue;
            }
            if !go_on() {
                return Ok(false);
            }
            let folder = self.1.join(ARCHIVES);
            let name = folder.join(format!("{}.{extension}", names.archives[digest]));
            if make_way(&folder, &folder, &mut seen)? {
                self.put(path, &name, true)?;
            }
            tidy.checked.insert(digest.clone());
        }
        for (id, name) in &names.mods {
            if tidy.checked.contains(id) {
                continue;
            }
            if !self.fill(id, &top.join(name), &go_on)? {
                return Ok(false);
            }
            tidy.checked.insert(id.clone());
        }
        Ok(true)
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

    /// Answers false if it was stopped.
    fn fill(&self, id: &str, folder: &Path, go_on: &dyn Fn() -> bool) -> Result<bool> {
        let sql = "SELECT digest,display_path FROM variant_files WHERE variant_id=?1";
        let mut find = self.0.prepare_cached(sql)?;
        let files = find.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let files: Vec<(String, String)> = files.collect::<rusqlite::Result<_>>()?;
        let mut seen = HashSet::new();
        for (digest, path) in files {
            if !go_on() {
                return Ok(false);
            }
            let name = folder.join(&path);
            let up = name.parent().unwrap_or(folder);
            if fits(&name) && make_way(folder.parent().unwrap_or(folder), up, &mut seen)? {
                let read_only = !self.is_restorable(&digest)?;
                self.put(&library::object(&self.1, &digest, false)?, &name, read_only)?;
            }
        }
        Ok(true)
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

fn has_links(library: &Path) -> Result<bool> {
    let stage = library::stage(library)?;
    let file = stage.path().join("one");
    fs::write(&file, "")?;
    Ok(fs::hard_link(&file, stage.path().join("two")).is_ok())
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
