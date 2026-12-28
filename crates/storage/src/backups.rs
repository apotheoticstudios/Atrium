//! Copies of the catalogue, for the day when it gets damaged or an older Atrium has to open it.
//! Archives and files of mods are not in it, so a copy is small.
use crate::{
    events, journal,
    logs::{self, Level, Source},
    Failure, Result, Store,
};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// Copies that stay, besides the ones from before an update.
const KEPT: usize = 7;
const DAY: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Backup {
    pub name: String,
    /// Milliseconds since 1970.
    pub time: i64,
    pub bytes: u64,
    /// Atrium made it before an update changed the catalogue, so older versions can open it.
    pub update: bool,
}

fn folder(catalogue: &Path) -> PathBuf {
    catalogue.with_extension("backups")
}

/// The newest one comes first.
pub fn list(catalogue: &Path) -> Vec<Backup> {
    let files = fs::read_dir(folder(catalogue)).into_iter().flatten();
    let mut found: Vec<_> = files
        .flatten()
        .filter_map(|file| {
            let name = file.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".sqlite3")?;
            let meta = file.metadata().ok().filter(|meta| meta.is_file())?;
            let time = meta.modified().ok()?.duration_since(SystemTime::UNIX_EPOCH);
            Some(Backup {
                time: time.ok()?.as_millis() as i64,
                bytes: meta.len(),
                update: stem.contains("-v"),
                name,
            })
        })
        .collect();
    found.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| b.name.cmp(&a.name)));
    found
}

/// Copies an open catalogue. `version` is what an update is about to change.
pub(crate) fn make(db: &Connection, catalogue: &Path, version: Option<i64>) -> Result<()> {
    let folder = folder(catalogue);
    fs::create_dir_all(&folder)?;
    let time = logs::format_utc(events::now());
    let mut name = time[..19].replace(':', "-");
    if let Some(version) = version {
        name += &format!("-v{version}");
    }
    let partial = folder.join("partial");
    match fs::remove_file(&partial) {
        Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
        _ => (),
    }
    db.execute("VACUUM INTO ?1", [partial.to_string_lossy()])?;
    check(&partial)?;
    File::options().write(true).open(&partial)?.sync_all()?;
    journal::retry(|| fs::rename(&partial, folder.join(format!("{name}.sqlite3"))))?;
    logs::write(Level::Info, Source::Atrium, format!("Backup {name}"));

    let usual = list(catalogue).into_iter().filter(|copy| !copy.update);
    for old in usual.skip(KEPT) {
        if let Err(error) = fs::remove_file(folder.join(&old.name)) {
            logs::error(format!("Backup {}: {error}", old.name));
        }
    }
    Ok(())
}

fn check(copy: &Path) -> Result<()> {
    let db = Connection::open_with_flags(copy, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let found: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
    if found != "ok" {
        logs::error(format!("Backup: {}: {found}", copy.display()));
        return Err(Failure::new(
            "DAMAGED_BACKUP_FILE",
            "This copy of the catalogue is damaged. Choose another one.",
        ));
    }
    Ok(())
}

/// Has the next start put a copy in the place of the catalogue. Windows cannot replace a file that
/// is open, and workers can have it open at any time.
pub fn restore_next_time(catalogue: &Path, name: &str) -> Result<()> {
    check(&find(catalogue, name)?)?;
    fs::write(catalogue.with_extension("restore"), name)?;
    Ok(())
}
/// Does that. If it fails, the catalogue stays as it is.
pub(crate) fn settle(catalogue: &Path) {
    let wish = catalogue.with_extension("restore");
    let Ok(name) = fs::read_to_string(&wish) else {
        return;
    };
    let result = restore(catalogue, &name);
    // Only once, whatever came of it.
    let gone = fs::remove_file(&wish);
    if let Err(failure) = result.and(gone.map_err(Failure::from)) {
        logs::error(format!("Restoring backup {name}: {}", failure.message));
    }
}
fn find(catalogue: &Path, name: &str) -> Result<PathBuf> {
    if !list(catalogue).iter().any(|copy| copy.name == name) {
        return Err(Failure::new(
            "NO_BACKUP",
            "This copy of the catalogue is gone. Load the list again.",
        ));
    }
    Ok(folder(catalogue).join(name))
}

/// Puts a copy in the place of the catalogue, which nothing may have open. The replaced one stays
/// next to it, with the extension `replaced`.
fn restore(catalogue: &Path, name: &str) -> Result<()> {
    let copy = find(catalogue, name)?;
    check(&copy)?;
    let staged = catalogue.with_extension("restored");
    fs::copy(&copy, &staged)?;
    File::options().write(true).open(&staged)?.sync_all()?;
    let journal = |path: &Path| PathBuf::from(format!("{}-journal", path.display()));
    let replaced = catalogue.with_extension("replaced");
    // SQLite would write the unfinished changes of the old file into the new one.
    for (from, to) in [
        (journal(catalogue), journal(&replaced)),
        (catalogue.to_owned(), replaced),
        (staged, catalogue.to_owned()),
    ] {
        match journal::retry(|| fs::rename(&from, &to)) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
            _ => (),
        }
    }
    logs::write(
        Level::Info,
        Source::Atrium,
        format!("Restored backup {name}"),
    );
    Ok(())
}

impl Store {
    /// What Atrium does once a day, for a worker: copies the catalogue and tidies the record of
    /// events. Returns whether it was time for that.
    pub fn look_after(&self) -> Result<bool> {
        let catalogue = self.catalogue();
        let latest = list(&catalogue).into_iter().find(|copy| !copy.update);
        let age = |copy: Backup| (0..DAY).contains(&(events::now() - copy.time));
        if latest.is_some_and(age) {
            return Ok(false);
        }
        self.2.tidy();
        make(&self.0, &catalogue, None)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Action;
    use std::time::Duration;

    fn create(store: &mut Store, name: &str) {
        let action = Action::Create {
            name: name.into(),
            source: None,
        };
        store.execute(action).unwrap();
    }
    fn names(path: &Path) -> Vec<String> {
        let mut store = Store::open(path).unwrap();
        let profiles = store.execute(Action::Load).unwrap().profiles.into_iter();
        profiles.map(|profile| profile.name).collect()
    }

    #[test]
    fn a_damaged_catalogue_is_as_it_was_yesterday() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite3");
        let mut store = Store::open(&path).unwrap();
        create(&mut store, "Saved");
        assert!(store.look_after().unwrap());
        assert!(!store.look_after().unwrap(), "twice on one day");
        create(&mut store, "Lost");
        drop(store);
        assert_eq!(names(&path), ["Default", "Saved", "Lost"]);

        // As if the drive had written something else over it, in the middle of a change.
        fs::write(&path, "x".repeat(50_000)).unwrap();
        let failure = Store::open(&path).err().unwrap();
        assert_eq!(failure.code, "DAMAGED_DATABASE");
        fs::write(path.with_extension("sqlite3-journal"), "unfinished").unwrap();
        let copies = list(&path);
        assert_eq!(copies.len(), 1);
        assert_eq!(restore(&path, "../x").unwrap_err().code, "NO_BACKUP");
        restore(&path, &copies[0].name).unwrap();
        assert_eq!(names(&path), ["Default", "Saved"]);
        let old = fs::read_to_string(path.with_extension("replaced")).unwrap();
        assert!(old.starts_with("xxx"));
        assert!(path.with_extension("replaced-journal").exists());

        // A copy that is damaged itself does not take the place of anything.
        let copy = folder(&path).join(&copies[0].name);
        fs::write(copy, "y".repeat(50_000)).unwrap();
        assert!(restore(&path, &copies[0].name).is_err());
        assert_eq!(names(&path), ["Default", "Saved"]);
    }

    #[test]
    fn a_week_of_copies_stays_and_every_update_has_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite3");
        drop(Store::open(&path).unwrap());
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "user_version", 6).unwrap();
        make(&db, &path, Some(6)).unwrap();
        let folder = folder(&path);
        for day in 1..=9u64 {
            let file = File::create(folder.join(format!("2026-01-0{day}T00-00-00.sqlite3")));
            let time = SystemTime::now() - Duration::from_secs((10 - day) * 86_400);
            file.unwrap().set_modified(time).unwrap();
        }
        make(&db, &path, None).unwrap();
        let copies = list(&path);
        assert_eq!(copies.iter().filter(|copy| copy.update).count(), 1);
        assert_eq!(copies.len(), KEPT + 1);
        assert!(copies.iter().all(|copy| copy.name.as_str() > "2026-01-03"));
        let update = copies.iter().find(|copy| copy.update).unwrap();
        let copy = Connection::open(folder.join(&update.name)).unwrap();
        let version = copy.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0));
        assert_eq!(version.unwrap(), 6);
    }
}
