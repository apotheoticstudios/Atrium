//! One offline catalogue per game. Only tests opt into the Phase 1 fixtures.
mod analysis;
mod archives;
pub mod backups;
pub mod collections;
mod deployment;
pub mod events;
pub mod folders;
pub mod history;
mod journal;
pub use journal::put;
pub mod launcher;
pub mod log;
pub mod logs;
pub mod profile_data;
pub use deployment::{DeploymentPlan, DeploymentState, Resolution};
pub mod preview;
pub use analysis::{Draft, Inspect, LastResult, Report};
mod bookmarks;
pub mod bring;
mod clashes;
mod clothing;
pub mod handover;
pub mod health;
mod helper;
pub mod ini;
pub mod installer;
mod library;
pub mod lists;
mod looks;
mod mod_settings;
pub mod needs;
pub mod nexus;
pub mod organize;
mod outfits;
mod path_key;
mod people;
pub mod place;
pub mod plugins;
mod priority;
pub use priority::{Policy, Rule};
mod unpack;
mod update;
pub use unpack::{is_archive, several};
pub mod view;
pub use bookmarks::Bookmark;
pub use library::{
    patient, Archive, ImportResult, LibraryFile, Metadata, NexusFile, Progress, Waiter,
};
mod replaced;
pub mod report;
pub mod requests;
mod rows;
pub mod runs;
pub mod saves;
pub mod screen;
pub mod search;
pub mod solved;
pub mod sums;

use events::Events;
use rows::{read_rows, replace_rows};
use rusqlite::{params, Connection, OpenFlags, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fmt::Display, fs, path::Path, time::Duration};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Row {
    pub variant_id: String,
    pub enabled: bool,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Variant {
    pub id: String,
    pub mod_id: String,
    pub name: String,
    pub version: String,
    pub category: String,
    pub author: String,
    pub archive: Option<Archive>,
    /// The page of another site than Nexus Mods that it came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub revision: i64,
    pub rows: Vec<Row>,
    pub policy: Policy,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub profiles: Vec<Profile>,
    pub variants: Vec<Variant>,
    pub selected_id: Option<String>,
    pub compact: bool,
    pub bookmarks: Vec<Bookmark>,
}

#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Action {
    Load,
    Bookmark {
        title: String,
        url: String,
    },
    Unbookmark {
        id: String,
    },
    Create {
        name: String,
        source: Option<Target>,
    },
    Select {
        id: String,
    },
    Rename {
        target: Target,
        name: String,
    },
    Delete {
        target: Target,
    },
    Save {
        target: Target,
        rows: Vec<Row>,
        policy: Option<Policy>,
    },
    Compact {
        value: bool,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub revision: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub message: Cow<'static, str>,
}
impl Failure {
    pub const fn new(code: &'static str, message: &'static str) -> Self {
        let message = Cow::Borrowed(message);
        Self { code, message }
    }
    /// Names the file or folder that the message is about.
    pub(crate) fn about(self, path: impl Display) -> Self {
        let message = format!("{path}: {}", self.message).into();
        Self { message, ..self }
    }
}
pub(crate) const DISK_FULL: Failure = Failure::new(
    "DISK_FULL",
    "The drive does not have enough space. Free some, then try again.",
);
impl From<rusqlite::Error> for Failure {
    fn from(err: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        logs::error(format!("Database: {err}"));
        match err.sqlite_error_code() {
            Some(DatabaseBusy | DatabaseLocked) => Self::new(
                "DATABASE_LOCKED",
                "Something else is using the catalogue, such as a second Atrium window. Close it or wait, then try again.",
            ),
            Some(DatabaseCorrupt | NotADatabase) => Self::new(
                "DAMAGED_DATABASE",
                "The catalogue of your mods and profiles is damaged. Restore a backup of it.",
            ),
            Some(DiskFull) => DISK_FULL,
            _ => Self::new(
                "DATABASE",
                "Could not access the local database. Check permissions and disk space, then try again.",
            ),
        }
    }
}
type Result<T> = std::result::Result<T, Failure>;
/// The version of the catalogue.
const VERSION: i64 = 16;
/// The catalogue, the folder of the library and the record of events.
pub struct Store(Connection, std::path::PathBuf, Events);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(path, false)
    }
    pub fn open_sample(path: &Path) -> Result<Self> {
        Self::init(path, true)
    }
    fn init(path: &Path, sample: bool) -> Result<Self> {
        backups::settle(path);
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        // Commits have to survive power loss. FULL does not sync the folder after a commit, and
        // a Mac needs its own flush. Windows can still lose the latest one, see `Journal::write`.
        db.execute_batch("PRAGMA synchronous=EXTRA; PRAGMA fullfsync=ON;")?;
        let schema = schema(&db)?;
        if (1..VERSION).contains(&schema) {
            // The update itself does not need it, so a full drive is no reason to stop here.
            let _ = backups::make(&db, path, Some(schema));
        }
        update(&mut db, sample)?;
        let record = backups::record(path);
        if schema == 0 && record.exists() {
            // The catalogue is gone, but not what its deployment put into the folder.
            match backups::adopt(&mut db, &record) {
                // It is made again below, for the profiles of the new catalogue.
                Ok(()) => drop(fs::remove_file(&record)),
                Err(failure) => {
                    logs::error(format!("Record of what is deployed: {}", failure.message))
                }
            }
        }
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        place::settle(path)?;
        let root = place::of(path)?;
        library::sweep(&db, &root);
        let events = Events::open(&path.with_extension("events.sqlite3"));
        events.settle(|operation| deployment::ended(&db, operation));
        history::catch_up(&db, &root, &events)?;
        let store = Self(db, root, events);
        if !record.exists() {
            store.note_outside();
        }
        Ok(store)
    }

    /// Another connection to a catalogue that is open already, with its record of events. What
    /// takes long uses one of its own, so that everything else goes on in the meantime.
    pub fn beside(catalogue: &Path, events: &Events) -> Result<Self> {
        let flags = OpenFlags::default() - OpenFlags::SQLITE_OPEN_CREATE;
        let db = Connection::open_with_flags(catalogue, flags)?;
        db.busy_timeout(Duration::from_secs(3))?;
        db.execute_batch("PRAGMA synchronous=EXTRA; PRAGMA fullfsync=ON; PRAGMA foreign_keys=ON;")?;
        Ok(Self(db, place::of(catalogue)?, events.clone()))
    }

    /// The record of what happened. It can be used while the library is busy.
    pub fn events(&self) -> Events {
        self.2.clone()
    }

    // Return the same snapshot that the command committed, without an intervening writer.
    pub fn execute(&mut self, action: Action) -> Result<Workspace> {
        let mode = if matches!(action, Action::Load) {
            TransactionBehavior::Deferred
        } else {
            TransactionBehavior::Immediate
        };
        let source = match &action {
            Action::Create { source, .. } => source.as_ref().map(|source| source.id.clone()),
            _ => None,
        };
        let renames = matches!(
            action,
            Action::Create { .. } | Action::Rename { .. } | Action::Delete { .. }
        );
        let tx = self.0.transaction_with_behavior(mode)?;
        let note = history::Note::before(&tx, &action)?;
        mutate(&tx, action)?;
        let view = snapshot(&tx)?;
        // A clone also starts with the load order, which is a file of the profile.
        if let (Some(source), Some(clone)) = (source, &view.selected_id) {
            let _guard = library::lock(&self.1)?;
            if let Some(list) = profile_data::plugin_list(&self.1, &source)? {
                profile_data::save_plugin_list(&self.1, clone, &list)?;
            }
            // And with its own rules for LOOT, if it has any.
            let own = view::loot_rules(&self.1, &source)?;
            if own.is_file() {
                fs::copy(own, view::loot_rules(&self.1, clone)?)?;
            }
            // Its saves stay apart if those of the original do, but it starts without any.
            let own = "INSERT INTO own_saves SELECT ?1 FROM own_saves WHERE profile_id=?2";
            tx.execute(own, [clone, &source])?;
            // The same mods and results need no new ones.
            let own =
                "INSERT INTO seen SELECT ?1,kind,reads,variant_id FROM seen WHERE profile_id=?2";
            tx.execute(own, [clone, &source])?;
            let own = "INSERT INTO people SELECT ?1,choices FROM people WHERE profile_id=?2";
            tx.execute(own, [clone, &source])?;
        }
        tx.commit()?;
        if renames {
            self.name_folders();
        }
        if let Some(note) = note {
            self.note(note, &view);
        }
        Ok(view)
    }
}

fn schema(db: &Connection) -> rusqlite::Result<i64> {
    db.query_row("PRAGMA user_version", [], |r| r.get(0))
}
/// Makes or changes the tables to those of this version, and leaves foreign keys off.
fn update(db: &mut Connection, sample: bool) -> Result<()> {
    // They stay off until all tables are up to date, because replacing one that others refer to
    // would delete their rows. SQLite cannot turn them off during a transaction.
    db.execute_batch("PRAGMA foreign_keys=OFF;")?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let schema = schema(&tx)?;
    match schema {
        0 => {
            tx.execute_batch(include_str!("schema.sql"))?;
            if sample {
                tx.execute_batch(include_str!("sample.sql"))?;
            } else {
                tx.execute_batch("INSERT INTO profiles(id,name) VALUES('default','Default'); UPDATE settings SET selected_id='default';")?;
            }
            tx.execute_batch(include_str!("library.sql"))?;
        }
        1 => tx.execute_batch(include_str!("library.sql"))?,
        2..=VERSION => (),
        _ => {
            return Err(Failure::new(
                "NEWER_DATABASE",
                "Open this workspace with a newer version of Atrium.",
            ))
        }
    }
    if schema < 3 {
        tx.execute_batch(include_str!("priority.sql"))?;
    }
    if schema < 4 {
        tx.execute_batch(include_str!("deployment.sql"))?;
    }
    if schema < 5 {
        tx.execute_batch(include_str!("launcher.sql"))?;
    }
    if schema < 6 {
        tx.execute_batch(include_str!("installer.sql"))?;
    }
    if schema < 7 {
        tx.execute_batch(include_str!("nexus.sql"))?;
    }
    if schema < 8 {
        tx.execute_batch(include_str!("choices.sql"))?;
        tx.execute_batch(include_str!("game.sql"))?;
        tx.execute_batch(include_str!("tools.sql"))?;
        tx.execute_batch(include_str!("sources.sql"))?;
        nexus::catch_up(&tx)?;
        tx.execute_batch(include_str!("collections.sql"))?;
        tx.execute_batch(include_str!("organize.sql"))?;
        tx.execute_batch("PRAGMA user_version=8;")?;
    }
    if schema < 9 {
        tx.execute_batch(include_str!("needs.sql"))?;
    }
    if schema < 10 {
        tx.execute_batch(include_str!("kept_settings.sql"))?;
    }
    if schema < 11 {
        tx.execute_batch(include_str!("installs.sql"))?;
    }
    if schema < 12 {
        tx.execute_batch(include_str!("pages.sql"))?;
    }
    if schema < 13 {
        tx.execute_batch(include_str!("people.sql"))?;
    }
    if schema < 14 {
        tx.execute_batch(include_str!("update.sql"))?;
    }
    if schema < 15 {
        tx.execute_batch(include_str!("clashes.sql"))?;
    }
    if schema < 16 {
        tx.execute_batch(include_str!("replaced.sql"))?;
    }
    tx.commit()?;
    Ok(())
}

fn snapshot(db: &Connection) -> Result<Workspace> {
    let (selected_id, compact) = db.query_row(
        "SELECT selected_id,compact FROM settings WHERE singleton=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut variants_query = db.prepare(
        "SELECT v.id,v.mod_id,v.name,v.version,v.category,v.author,a.filename,a.bytes,a.expanded_bytes,a.file_count,a.digest,a.choices,a.added,n.mod_id,n.file_id,p.address FROM variants v LEFT JOIN archives a ON a.variant_id=v.id LEFT JOIN nexus_files n ON n.variant_id=v.id LEFT JOIN pages p ON p.variant_id=v.id ORDER BY v.name COLLATE NOCASE,v.rowid DESC",
    )?;
    let variants = variants_query
        .query_map([], |r| {
            Ok(Variant {
                id: r.get(0)?,
                mod_id: r.get(1)?,
                name: r.get(2)?,
                version: r.get(3)?,
                category: r.get(4)?,
                author: r.get(5)?,
                archive: match r.get::<_, Option<String>>(6)? {
                    Some(filename) => Some(Archive {
                        filename,
                        bytes: r.get(7)?,
                        expanded_bytes: r.get(8)?,
                        file_count: r.get(9)?,
                        digest: r.get(10)?,
                        choices: installer::saved_choices(r.get(11)?),
                        added: r.get(12)?,
                        nexus: match (r.get(13)?, r.get(14)?) {
                            (Some(mod_id), Some(file_id)) => Some(NexusFile { mod_id, file_id }),
                            _ => None,
                        },
                    }),
                    None => None,
                },
                page: r.get(15)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut profiles_query = db.prepare("SELECT id,name,revision FROM profiles ORDER BY rowid")?;
    let profiles = profiles_query
        .query_map([], |r| {
            let id: String = r.get(0)?;
            Ok(Profile {
                rows: read_rows(db, &id)?,
                policy: priority::read(db, &id)?,
                id,
                name: r.get(1)?,
                revision: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Workspace {
        profiles,
        variants,
        selected_id,
        compact,
        bookmarks: bookmarks::list(db)?,
    })
}

fn validate_name(db: &Connection, raw: String, except: Option<&str>) -> Result<String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(Failure::new(
            "INVALID_NAME",
            "Use a profile name with 1 to 64 visible characters.",
        ));
    }
    let mut q = db.prepare("SELECT name FROM profiles WHERE id IS NOT ?1")?;
    let key = name.to_lowercase();
    for other in q.query_map([except], |r| r.get::<_, String>(0))? {
        if other?.to_lowercase() == key {
            return Err(Failure::new(
                "NAME_TAKEN",
                "A profile already uses this name. Choose another.",
            ));
        }
    }
    Ok(name.to_owned())
}

fn check(db: &Connection, target: &Target) -> Result<()> {
    if !db.query_row(
        "SELECT EXISTS(SELECT 1 FROM profiles WHERE id=?1 AND revision=?2)",
        params![target.id, target.revision],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(Failure::new(
            "STALE_PROFILE",
            "This profile changed elsewhere. Reload to see the latest version.",
        ));
    }
    Ok(())
}

fn select(db: &Connection, id: &str) -> Result<()> {
    if db.execute("UPDATE settings SET selected_id=?1 WHERE singleton=1 AND EXISTS(SELECT 1 FROM profiles WHERE id=?1)",[id])?==0{
        return Err(Failure::new("STALE_PROFILE","This profile no longer exists. Reload the profile list."))
    }
    Ok(())
}

fn mutate(tx: &Transaction<'_>, action: Action) -> Result<()> {
    if let Action::Save { target, .. } | Action::Delete { target } | Action::Rename { target, .. } =
        &action
    {
        deployment::protect(tx, &target.id, matches!(action, Action::Delete { .. }))?;
    }
    match action {
        Action::Load => (),
        Action::Bookmark { title, url } => bookmarks::save(tx, title, url)?,
        Action::Unbookmark { id } => {
            tx.execute("DELETE FROM bookmarks WHERE id=?1", [id])?;
        }
        Action::Select { id } => select(tx, &id)?,
        Action::Compact { value } => {
            tx.execute("UPDATE settings SET compact=?1 WHERE singleton=1", [value])?;
        }
        Action::Create { name, source } => {
            let name = validate_name(tx, name, None)?;
            let id: String = tx.query_row(
                "INSERT INTO profiles(id,name) VALUES(lower(hex(randomblob(16))),?1) RETURNING id",
                [name],
                |r| r.get(0),
            )?;
            if let Some(source) = source {
                check(tx, &source)?;
                replace_rows(tx, &id, &read_rows(tx, &source.id)?)?;
                priority::replace(tx, &id, &priority::read(tx, &source.id)?)?;
                organize::replace(tx, &id, &organize::read(tx, &source.id)?)?;
                let same = "INSERT INTO profile_collections SELECT ?1,collection_id,setup
                            FROM profile_collections WHERE profile_id=?2";
                tx.execute(same, [&id, &source.id])?;
            }
            select(tx, &id)?;
        }
        Action::Rename { target, name } => {
            check(tx, &target)?;
            let name = validate_name(tx, name, Some(&target.id))?;
            tx.execute(
                "UPDATE profiles SET name=?1,revision=revision+1 WHERE id=?2",
                params![name, target.id],
            )?;
            // A new name changes no files, so an up-to-date deployment stays up to date.
            tx.execute(
                "UPDATE deployment SET revision=revision+1 WHERE profile_id=?1 AND revision=?2",
                params![target.id, target.revision],
            )?;
        }
        Action::Delete { target } => {
            check(tx, &target)?;
            tx.execute("DELETE FROM profiles WHERE id=?1", [&target.id])?;
            tx.execute(
                "DELETE FROM kept_settings WHERE profile_id=?1",
                [&target.id],
            )?;
            tx.execute("UPDATE settings SET selected_id=(SELECT id FROM profiles ORDER BY rowid LIMIT 1) WHERE selected_id IS NULL",[])?;
        }
        Action::Save {
            target,
            rows,
            policy,
        } => {
            check(tx, &target)?;
            let policy = priority::complete(tx, &target.id, policy)?;
            if !priority::resolve(tx, &rows, &policy.rules)?
                .cycle
                .is_empty()
            {
                return Err(priority::CIRCLE);
            }
            priority::validate_overrides(tx, &rows, &policy)?;
            organize::follow(tx, &target.id, &rows)?;
            replace_rows(tx, &target.id, &rows)?;
            priority::replace(tx, &target.id, &policy)?;
            tx.execute(
                "UPDATE profiles SET revision=revision+1 WHERE id=?1",
                [&target.id],
            )?;
            select(tx, &target.id)?;
        }
    }
    Ok(())
}
