//! One offline catalogue per game. Only tests opt into the Phase 1 fixtures.
mod analysis;
mod deployment;
pub mod fomod;
mod journal;
pub mod launcher;
pub mod log;
pub mod profile_data;
pub use deployment::{DeploymentPlan, DeploymentState, Resolution};
pub mod preview;
pub use analysis::{Draft, Inspect, LastResult, Report};
mod bookmarks;
mod library;
mod path_key;
pub mod plugins;
mod priority;
pub use priority::{Policy, Rule};
mod unpack;
pub use bookmarks::Bookmark;
pub use library::{Archive, ImportResult, LibraryFile, Metadata, NexusFile, Progress};
mod rows;

use rows::{read_rows, replace_rows};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fmt::Display, path::Path, time::Duration};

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
    "The drive is full. Free some space, then try again.",
);
impl From<rusqlite::Error> for Failure {
    fn from(err: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        eprintln!("Atrium database error: {err}");
        match err.sqlite_error_code() {
            Some(DatabaseBusy | DatabaseLocked) => Self::new(
                "DATABASE_LOCKED",
                "Something else is using the catalogue, such as a second Atrium window. Close it or wait, then try again.",
            ),
            Some(DatabaseCorrupt | NotADatabase) => Self::new(
                "DAMAGED_DATABASE",
                "The catalogue file is damaged. Quit Atrium, then restore the file from a backup.",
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
pub struct Store(Connection, std::path::PathBuf);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(path, false)
    }
    pub fn open_sample(path: &Path) -> Result<Self> {
        Self::init(path, true)
    }
    fn init(path: &Path, sample: bool) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        // Commits have to survive power loss. FULL does not sync the folder after a commit, and
        // a Mac needs its own flush. Windows can still lose the latest one, see `Journal::write`.
        // Foreign keys stay off until all tables are up to date, because replacing one that others
        // refer to would delete their rows. SQLite cannot turn them off during a transaction.
        db.execute_batch(
            "PRAGMA foreign_keys=OFF; PRAGMA synchronous=EXTRA; PRAGMA fullfsync=ON;",
        )?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let schema = tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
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
            2..=7 => (),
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
        tx.commit()?;
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        let root = path.with_extension("library");
        library::sweep(&db, &root);
        Ok(Self(db, root))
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
        let tx = self.0.transaction_with_behavior(mode)?;
        mutate(&tx, action)?;
        let view = snapshot(&tx)?;
        // A clone also starts with the load order, which is a file of the profile.
        if let (Some(source), Some(clone)) = (source, &view.selected_id) {
            let _guard = library::lock(&self.1)?;
            if let Some(list) = profile_data::plugin_list(&self.1, &source)? {
                profile_data::save_plugin_list(&self.1, clone, &list)?;
            }
        }
        tx.commit()?;
        Ok(view)
    }
}

fn snapshot(db: &Connection) -> Result<Workspace> {
    let (selected_id, compact) = db.query_row(
        "SELECT selected_id,compact FROM settings WHERE singleton=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut variants_query = db.prepare(
        "SELECT v.id,v.mod_id,v.name,v.version,v.category,v.author,a.filename,a.bytes,a.expanded_bytes,a.file_count,a.digest,a.nexus_mod,a.nexus_file FROM variants v LEFT JOIN archives a ON a.variant_id=v.id ORDER BY v.name COLLATE NOCASE,v.rowid DESC",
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
                        nexus: match (r.get(11)?, r.get(12)?) {
                            (Some(mod_id), Some(file_id)) => Some(NexusFile { mod_id, file_id }),
                            _ => None,
                        },
                    }),
                    None => None,
                },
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
            tx.execute("UPDATE settings SET selected_id=(SELECT id FROM profiles ORDER BY rowid LIMIT 1) WHERE selected_id IS NULL",[])?;
        }
        Action::Save {
            target,
            rows,
            policy,
        } => {
            check(tx, &target)?;
            let policy = match policy {
                Some(value) => value,
                None => priority::read(tx, &target.id)?,
            };
            if !priority::resolve(tx, &rows, &policy.rules)?
                .cycle
                .is_empty()
            {
                return Err(Failure::new(
                    "RULE_CYCLE",
                    "Priority rules form a loop. Open Conflicts to review the cycle before saving.",
                ));
            }
            priority::validate_overrides(tx, &rows, &policy)?;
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
