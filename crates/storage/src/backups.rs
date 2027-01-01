//! Copies of the catalogue, for the day when it gets damaged or an older Atrium has to open it.
//! Archives and files of mods are not in it, so a copy is small.
//!
//! What a deployment put into the folder, and what was there before, stays true whatever copy comes
//! back. So that part always comes from the present catalogue. In case that one is damaged, it is
//! also in a small file next to it, with the extension `deployed`.
use crate::{
    events, journal,
    logs::{self, Level, Source},
    Failure, Result, Store,
};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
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
    keep_outside(&staged, catalogue)?;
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
    // The next start makes a new one, because the copy may have a different profile.
    let _ = fs::remove_file(record(catalogue));
    logs::write(
        Level::Info,
        Source::Atrium,
        format!("Restored backup {name}"),
    );
    Ok(())
}

/// The tables about files outside the library.
const OUTSIDE: [&str; 8] = [
    "deployment",
    "managed_files",
    "created_dirs",
    "releases",
    "deployment_operation",
    "file_journal",
    "handed_over",
    "kept_settings",
];
/// Where a copy of these tables is.
pub(crate) fn record(catalogue: &Path) -> PathBuf {
    catalogue.with_extension("deployed")
}
/// Copies these tables next to the catalogue, which has to happen before the first file there is
/// replaced. It does not work in a transaction.
pub(crate) fn note(db: &Connection) -> Result<()> {
    // Some tests have a catalogue in memory.
    let Some(catalogue) = db.path().filter(|path| !path.is_empty()).map(Path::new) else {
        return Ok(());
    };
    let partial = catalogue.with_extension("deployed-partial");
    // `Store::beside` may not make files, and that goes for what it attaches too. An empty file is
    // an empty database.
    journal::retry(|| File::create(&partial))?;
    db.execute("ATTACH ?1 AS noted", [partial.to_string_lossy()])?;
    let copies = OUTSIDE
        .map(|table| format!("CREATE TABLE noted.{table} AS SELECT * FROM main.{table};"))
        .concat();
    // Nobody reads it before it is complete, so it needs no file to undo changes. A long list of
    // files takes seconds in many small writes, so it gets large pages and 32 MB to collect them.
    let copied = db.execute_batch(&format!(
        "PRAGMA noted.page_size=65536; PRAGMA noted.cache_size=-32768;
         PRAGMA noted.journal_mode=MEMORY; BEGIN; {copies} COMMIT;"
    ));
    if !db.is_autocommit() {
        db.execute_batch("ROLLBACK")?;
    }
    db.execute_batch("DETACH noted")?;
    copied?;
    journal::retry(|| fs::rename(&partial, record(catalogue)))?;
    Ok(())
}

/// Gives a copy that is about to come back these tables as they are now.
fn keep_outside(copy: &Path, catalogue: &Path) -> Result<()> {
    let mut db = Connection::open(copy)?;
    // After an interruption this starts again with a new copy.
    db.execute_batch("PRAGMA journal_mode=MEMORY;")?;
    // An older copy may not have all of them yet.
    crate::update(&mut db, false)?;
    let sources = [catalogue.to_owned(), record(catalogue)];
    match sources.iter().find(|file| check(file).is_ok()) {
        Some(source) => adopt(&mut db, source),
        None => {
            // The catalogue broke before a version of Atrium that keeps the record opened it.
            logs::error("Nobody knows what is deployed now, so the backup decides");
            Ok(())
        }
    }
}
/// Replaces these tables with those of another file. Foreign keys have to be off.
pub(crate) fn adopt(db: &mut Connection, source: &Path) -> Result<()> {
    db.execute("ATTACH ?1 AS present", [source.to_string_lossy()])?;
    let copied = (|| {
        let tx = db.transaction()?;
        let sql = "SELECT operation,revision FROM deployment WHERE operation IS NOT NULL";
        let known = tx.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)));
        let (operation, revision): (Option<String>, Option<i64>) =
            known.optional()?.unwrap_or_default();
        for table in OUTSIDE {
            tx.execute(&format!("DELETE FROM {table}"), [])?;
            // What an older Atrium left there does not have all of them.
            let sql = "SELECT 1 FROM present.sqlite_master WHERE name=?1";
            if tx.prepare(sql)?.exists([table])? {
                let copy = format!("INSERT INTO {table} SELECT * FROM present.{table}");
                tx.execute(&copy, [])?;
            }
        }
        // The deployed profile can be newer than this catalogue. Its revision only means the same
        // mods if this catalogue already knew that deployment. A new name can have raised it since.
        tx.execute(
            "UPDATE deployment SET revision=IIF(operation=?1,COALESCE(MIN(revision,?2),0),0)
             WHERE profile_id IS NOT NULL",
            params![operation, revision],
        )?;
        tx.execute_batch(
            "UPDATE deployment SET profile_id=NULL,revision=NULL
              WHERE profile_id NOT IN (SELECT id FROM profiles);
             UPDATE deployment_operation SET profile_id=NULL
              WHERE profile_id NOT IN (SELECT id FROM profiles);
             DELETE FROM deployment_plan;",
        )?;
        tx.commit()
    })();
    db.execute_batch("DETACH present")?;
    Ok(copied?)
}

impl Store {
    /// For when the files are in place already. A failure is no reason to stop then, because the
    /// record from before can still undo what happened since.
    pub(crate) fn note_outside(&self) {
        if let Err(failure) = note(&self.0) {
            logs::error(format!("Record of what is deployed: {}", failure.message));
        }
    }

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
    use crate::{Action, Target};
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
    fn a_copy_from_before_an_update_keeps_what_is_deployed_now() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite3");
        let store = Store::open(&path).unwrap();
        let sql = "INSERT INTO managed_files VALUES('a.dds','a.dds','1','2');
            INSERT INTO handed_over VALUES('Skyrim.ini','default','Skyrim.ini','new','old');
            INSERT INTO kept_settings VALUES('default','a.ini','3');";
        store.0.execute_batch(sql).unwrap();
        drop(store);
        // The third version had no deployments yet.
        fs::create_dir(folder(&path)).unwrap();
        let old = Connection::open(folder(&path).join("old-v3.sqlite3")).unwrap();
        for sql in [
            include_str!("schema.sql"),
            include_str!("sample.sql"),
            include_str!("library.sql"),
            include_str!("priority.sql"),
        ] {
            old.execute_batch(sql).unwrap();
        }
        drop(old);
        restore_next_time(&path, "old-v3.sqlite3").unwrap();
        let store = Store::open(&path).unwrap();
        let sql = "SELECT (SELECT COUNT(*) FROM profiles),m.original,h.original||s.digest
            FROM managed_files m,handed_over h,kept_settings s";
        let found = store.0.query_row(sql, [], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        });
        assert_eq!(found.unwrap(), (2, "2".into(), "old3".into()));

        // The catalogue and the record next to it are from an Atrium that kept no settings yet.
        make(&store.0, &path, None).unwrap();
        drop(store);
        for file in [path.clone(), record(&path)] {
            let old = Connection::open(file).unwrap();
            let sql = "DROP TABLE kept_settings; DROP TABLE IF EXISTS collection_installs;
                DROP TABLE IF EXISTS pages; DROP TABLE IF EXISTS people; DROP TABLE IF EXISTS seen;
                DROP TABLE IF EXISTS clashes; DROP TABLE IF EXISTS replaced;
                PRAGMA user_version=9;";
            old.execute_batch(sql).unwrap();
        }
        let copy = list(&path).into_iter().find(|copy| !copy.update).unwrap();
        restore_next_time(&path, &copy.name).unwrap();
        let count = |store: Store| {
            let sql = "SELECT (SELECT COUNT(*) FROM managed_files),COUNT(*) FROM kept_settings";
            let count = store.0.query_row(sql, [], |r| Ok((r.get(0)?, r.get(1)?)));
            count.unwrap()
        };
        assert_eq!(count(Store::open(&path).unwrap()), (1, 0));
        let old = Connection::open(record(&path)).unwrap();
        old.execute_batch("DROP TABLE kept_settings").unwrap();
        drop(old);
        fs::remove_file(&path).unwrap();
        assert_eq!(count(Store::open(&path).unwrap()), (1, 0));
    }

    /// Revisions count up from where the copy is, so they can meet the deployed one again.
    #[test]
    fn a_change_after_a_restored_backup_does_not_count_as_deployed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.sqlite3");
        let mut store = Store::open(&path).unwrap();
        let sql =
            "INSERT INTO deployment(singleton,folder,identity,game,profile_id,revision,operation)
            SELECT 1,'gone','x',1,id,revision,'1' FROM profiles";
        store.0.execute(sql, []).unwrap();
        make(&store.0, &path, None).unwrap();
        let rename = |store: &mut Store, name: &str| {
            let profile = store.execute(Action::Load).unwrap().profiles.remove(0);
            let (id, revision) = (profile.id, profile.revision);
            let action = Action::Rename {
                target: Target { id, revision },
                name: name.into(),
            };
            store.execute(action).unwrap();
        };
        let up_to_date = |store: &mut Store| {
            let profile = store.execute(Action::Load).unwrap().profiles.remove(0);
            let (id, revision) = (profile.id, profile.revision);
            let state = store.deployment_state().unwrap();
            state.has(&Target { id, revision })
        };
        rename(&mut store, "Later");
        assert!(up_to_date(&mut store));
        drop(store);
        let copy = list(&path).into_iter().find(|copy| !copy.update).unwrap();
        restore_next_time(&path, &copy.name).unwrap();
        let mut store = Store::open(&path).unwrap();
        assert!(up_to_date(&mut store));
        let sql = "UPDATE profiles SET revision=revision+1";
        store.0.execute(sql, []).unwrap();
        assert!(!up_to_date(&mut store));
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
