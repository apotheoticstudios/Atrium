//! Single-game store for the isolated Phase 1 workspace.
mod rows;

use rows::{read_rows, replace_rows};
use rusqlite::{params, Connection, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path, time::Duration};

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
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub revision: i64,
    pub rows: Vec<Row>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub profiles: Vec<Profile>,
    pub variants: Vec<Variant>,
    pub selected_id: Option<String>,
    pub compact: bool,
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
    },
    Compact {
        value: bool,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub id: String,
    pub revision: i64,
}

#[derive(Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub message: &'static str,
}
impl Failure {
    pub fn new(code: &'static str, message: &'static str) -> Self {
        Self { code, message }
    }
}
impl From<rusqlite::Error> for Failure {
    fn from(err: rusqlite::Error) -> Self {
        eprintln!("Atrium database error: {err}");
        Self::new(
            "DATABASE",
            "Could not access the local database. Check disk space and try again.",
        )
    }
}
type Result<T> = std::result::Result<T, Failure>;
pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        match tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
            0 => {
                tx.execute_batch(include_str!("schema.sql"))?;
                tx.execute_batch(include_str!("sample.sql"))?;
            }
            1 => (),
            _ => {
                return Err(Failure::new(
                    "NEWER_DATABASE",
                    "Open this workspace with a newer version of Atrium.",
                ))
            }
        }
        tx.commit()?;
        Ok(Self(db))
    }

    // Return the same snapshot that the command committed, without an intervening writer.
    pub fn execute(&mut self, action: Action) -> Result<Workspace> {
        let mode = if matches!(action, Action::Load) {
            TransactionBehavior::Deferred
        } else {
            TransactionBehavior::Immediate
        };
        let tx = self.0.transaction_with_behavior(mode)?;
        mutate(&tx, action)?;
        let view = snapshot(&tx)?;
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
        "SELECT id,mod_id,name,version,category,author FROM variants ORDER BY name, rowid",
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
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut profiles_query = db.prepare("SELECT id,name,revision FROM profiles ORDER BY rowid")?;
    let profiles = profiles_query
        .query_map([], |r| {
            let id: String = r.get(0)?;
            Ok(Profile {
                rows: read_rows(db, &id)?,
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
    match action {
        Action::Load => (),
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
        }
        Action::Delete { target } => {
            check(tx, &target)?;
            tx.execute("DELETE FROM profiles WHERE id=?1", [&target.id])?;
            tx.execute("UPDATE settings SET selected_id=(SELECT id FROM profiles ORDER BY rowid LIMIT 1) WHERE selected_id IS NULL",[])?;
        }
        Action::Save { target, rows } => {
            check(tx, &target)?;
            let mut families = HashSet::new();
            let mut lookup = tx.prepare("SELECT mod_id FROM variants WHERE id=?1")?;
            for row in &rows {
                use rusqlite::OptionalExtension;
                let family = lookup
                    .query_row([&row.variant_id], |r| r.get::<_, String>(0))
                    .optional()?
                    .ok_or(Failure::new(
                        "UNKNOWN_VARIANT",
                        "That version is unavailable. Reload the library.",
                    ))?;
                if !families.insert(family) {
                    return Err(Failure::new(
                        "DUPLICATE_MOD",
                        "Choose one version of each mod.",
                    ));
                }
            }
            replace_rows(tx, &target.id, &rows)?;
            tx.execute(
                "UPDATE profiles SET revision=revision+1 WHERE id=?1",
                [&target.id],
            )?;
            select(tx, &target.id)?;
        }
    }
    Ok(())
}
