//! A record of what Atrium, Skyrim and tools did, for finding the cause of a problem.
//!
//! - It is a database of its own next to the catalogue. A run of Skyrim can be recorded while the
//!   library is busy, and a damaged or deleted record never affects any mod.
//! - Nothing here fails. What cannot be recorded goes into the log, and the work goes on.
//! - An event is written before its work starts, so one without an end was cut short.
//! - A deployment records its file changes before the first file moves, and takes them back if it
//!   is undone. The changes of events that are done did happen.
//! - Everything that is written to the log during an event carries its number.
#[cfg(test)]
mod tests;

use crate::{
    logs::{self, Level, Source, Tag},
    Failure, Result, Target,
};
use rusqlite::{
    params, types::Type, Connection, ErrorCode, OptionalExtension, Row, TransactionBehavior,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const VERSION: i64 = 1;
/// Events and files in one answer.
const MOST: usize = 1000;
/// For how long events are kept, in milliseconds.
const KEEP: i64 = 180 * DAY;
/// For how many days nothing has to need the digest of a file until it is forgotten.
const KEEP_DIGESTS: i64 = 90;
/// Game runs that stay however old they are, with everything since the first of them.
const RUNS_KEPT: i64 = 50;
/// How many crash reports stay as a whole. Of the others, what they say stays.
const REPORTS_KEPT: i64 = 200;
/// The oldest file changes go when the record gets bigger than this.
const MOST_BYTES: i64 = 400 << 20;
/// A run of Skyrim, from a table with the alias e, that went well. The user knows best.
pub(crate) const GOOD: &str = "e.kind='game'
    AND COALESCE(json_extract(e.details,'$.said'),json_extract(e.details,'$.verdict'))='good'";
/// These can go on after Atrium quits.
const RUNS: &str = "('game','tool')";

/// The record. Copies share one connection, which no work holds for long.
#[derive(Clone)]
pub struct Events(Arc<Mutex<Connection>>);

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Happened {
    Added,
    Changed,
    Removed,
    Moved,
}
impl Happened {
    fn name(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Removed => "removed",
            Self::Moved => "moved",
        }
    }
    fn named(name: &str) -> Option<Self> {
        let all = [Self::Added, Self::Changed, Self::Removed, Self::Moved];
        all.into_iter().find(|kind| kind.name() == name)
    }
}

/// What happened to one file. Digests are lowercase SHA-256.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub kind: Happened,
    /// None if there was no file, or if nobody read it.
    pub before: Option<String>,
    pub after: Option<String>,
    pub bytes: Option<u64>,
    /// When the file says it was written, in milliseconds since 1970.
    pub written: Option<i64>,
    /// The mod that the file belongs to.
    pub source: Option<String>,
    /// Where a moved file was.
    pub from: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: i64,
    pub kind: String,
    /// The mod, profile or program that it was about.
    pub subject: String,
    pub profile_id: Option<String>,
    pub revision: Option<i64>,
    /// Milliseconds since 1970.
    pub started: i64,
    /// None if it still runs, or if it was cut short at an unknown time.
    pub ended: Option<i64>,
    /// done, failed, cancelled, undone, or stopped if it was cut short. None while it runs.
    pub outcome: Option<String>,
    pub failure: Option<String>,
    /// What the user wrote about it.
    pub note: Option<String>,
    pub details: Map<String, Value>,
    pub files: usize,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EventQuery {
    /// None means every kind.
    #[serde(default)]
    pub kinds: Vec<String>,
    pub profile_id: Option<String>,
    /// Finds events whose subject, failure or note contains it, in any case.
    #[serde(default)]
    pub search: String,
    /// Milliseconds since 1970.
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// Only events before this number, for the next part of the list.
    pub before: Option<i64>,
    pub limit: usize,
}

#[derive(Debug, Serialize)]
pub struct FileChanges {
    pub files: Vec<FileChange>,
    pub total: usize,
}
/// One change of a file, and the event that made it.
#[derive(Debug, Serialize)]
pub struct Past {
    pub change: FileChange,
    pub event: Event,
}

const DAY: i64 = 24 * 60 * 60 * 1000;
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_millis() as i64)
}
pub(crate) fn today() -> i64 {
    now() / DAY
}

fn connect(path: &Path) -> rusqlite::Result<Connection> {
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(3))?;
    // The last events before a power cut may be missing. Waiting for the drive each time is not
    // worth more than that.
    // A new file takes over the first setting only before anything is written to it. Digests come
    // in no order, so without a large cache every one of them would read and write other pages.
    db.execute_batch(
        "PRAGMA auto_vacuum=INCREMENTAL; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
         PRAGMA foreign_keys=ON; PRAGMA cache_size=-65536;",
    )?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    match tx.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? {
        0 => {
            tx.execute_batch(include_str!("events.sql"))?;
            tx.pragma_update(None, "user_version", VERSION)?;
        }
        VERSION => (),
        newer => return Err(rusqlite::Error::IntegralValueOutOfRange(0, newer)),
    }
    tx.commit()?;
    Ok(db)
}

impl Events {
    pub(crate) fn open(path: &Path) -> Self {
        let db = connect(path).or_else(|error| {
            logs::error(format!("Record of events: {error}"));
            let damaged = [ErrorCode::DatabaseCorrupt, ErrorCode::NotADatabase];
            if !error
                .sqlite_error_code()
                .is_some_and(|c| damaged.contains(&c))
            {
                return Err(error);
            }
            let _ = fs::rename(path, path.with_extension("damaged"));
            for journal in ["-wal", "-shm"] {
                let _ = fs::remove_file(format!("{}{journal}", path.display()));
            }
            connect(path)
        });
        // Another window or a newer Atrium may have it. Then this one keeps its own until it ends.
        let db = db.or_else(|_| connect(Path::new(":memory:")));
        Self(Arc::new(Mutex::new(
            db.expect("SQLite can keep a database in memory"),
        )))
    }

    pub(crate) fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
    /// Writes, or logs why that did not work.
    pub(crate) fn write<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
    ) -> Option<T> {
        let result = work(&mut self.db());
        if let Err(error) = &result {
            logs::error(format!("Record of events: {error}"));
        }
        result.ok()
    }

    /// Starts an event, which ends with `Operation::end`.
    pub fn begin(&self, kind: &'static str, subject: &str, target: Option<&Target>) -> Operation {
        let id = self.write(|db| {
            db.prepare_cached(
                "INSERT INTO events(kind,subject,profile_id,revision,started) VALUES(?1,?2,?3,?4,?5)",
            )?
            .insert(params![
                kind,
                subject,
                target.map(|t| &t.id),
                target.map(|t| t.revision),
                now()
            ])
        });
        let id = id.unwrap_or(0);
        let tag = logs::tag(id);
        logs::write(
            Level::Info,
            Source::Atrium,
            format!("Start: {kind} “{subject}”"),
        );
        Operation {
            events: self.clone(),
            id,
            details: Map::new(),
            ended: false,
            _tag: tag,
        }
    }

    /// Records something that is over right away. `details` is a JSON object.
    pub fn add(&self, kind: &'static str, subject: &str, target: Option<&Target>, details: Value) {
        self.write(|db| insert(db, kind, subject, target, &details));
    }

    /// Writes down what the user says about an event, or removes that.
    pub fn set_note(&self, id: i64, text: &str) -> Result<Event> {
        let text = text.trim();
        if text.chars().count() > 1000 {
            return Err(Failure::new(
                "LONG_NOTE",
                "Use at most 1,000 characters for a note.",
            ));
        }
        let sql = "UPDATE events SET note=NULLIF(?2,'') WHERE id=?1";
        self.db().execute(sql, params![id, text])?;
        self.get(id)
    }

    /// Forgets what is too old to help, for a worker once a day.
    pub fn tidy(&self) {
        let limit = now() - KEEP;
        self.write(|db| {
            let tx = db.transaction()?;
            let limit: i64 = tx.query_row(
                "SELECT MIN(?1,COALESCE(MIN(started),?1)) FROM
                 (SELECT started FROM events WHERE kind='game' ORDER BY id DESC LIMIT ?2)",
                [limit, RUNS_KEPT],
                |r| r.get(0),
            )?;
            // What a profile was set to at the limit is needed to understand the events after it.
            let mut gone = tx.execute(
                &format!(
                    "DELETE FROM events WHERE started<?1 AND note IS NULL AND id NOT IN (
                         SELECT MAX(event_id) FROM states JOIN events ON events.id=event_id
                         WHERE started<?1 GROUP BY states.profile_id
                         UNION SELECT MAX(id) FROM events e WHERE {GOOD} GROUP BY profile_id
                     )"
                ),
                [limit],
            )?;
            while used(&tx)? > MOST_BYTES {
                let oldest = "SELECT MIN(event_id) FROM file_changes";
                let Some(event) = tx.query_row(oldest, [], |r| r.get(0))? else {
                    break;
                };
                gone += forget_files(&tx, event)?;
            }
            if gone > 0 {
                tx.execute_batch(
                    "DELETE FROM names WHERE id NOT IN (
                         SELECT path_id FROM file_changes
                         UNION SELECT source_id FROM file_changes WHERE source_id IS NOT NULL
                         UNION SELECT from_id FROM file_changes WHERE from_id IS NOT NULL
                     );
                     DELETE FROM contents WHERE id NOT IN (
                         SELECT before_id FROM file_changes WHERE before_id IS NOT NULL
                         UNION SELECT after_id FROM file_changes WHERE after_id IS NOT NULL
                     );",
                )?;
            }
            for sql in [
                "DELETE FROM known_files WHERE seen<?1",
                "DELETE FROM texts WHERE seen<?1 AND digest NOT IN (SELECT digest FROM contents)",
            ] {
                tx.execute(sql, [today() - KEEP_DIGESTS])?;
            }
            tx.execute(
                "UPDATE findings SET text=NULL WHERE text IS NOT NULL AND id NOT IN (
                     SELECT id FROM findings WHERE text IS NOT NULL ORDER BY id DESC LIMIT ?1
                 )",
                [REPORTS_KEPT],
            )?;
            tx.commit()?;
            db.execute_batch("PRAGMA incremental_vacuum;")
        });
    }

    /// Decides about deployments that nobody saw the end of, and about anything else that was cut
    /// short. `ended` says what became of the deployment with this ID, or None if it still waits.
    pub(crate) fn settle(&self, ended: impl Fn(&str) -> Option<bool>) {
        self.write(|db| {
            let tx = db.transaction()?;
            let open: Vec<(i64, Option<String>)> = tx
                .prepare(&format!(
                    "SELECT id,operation FROM events WHERE outcome IS NULL AND kind NOT IN {RUNS}"
                ))?
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (event, operation) in open {
                let outcome = match operation.and_then(|id| ended(&id)) {
                    Some(true) => "done",
                    Some(false) => "undone",
                    None => "stopped",
                };
                finish(&tx, event, outcome, None, None)?;
            }
            tx.commit()
        });
    }

    /// Takes back the file changes of a deployment that was undone later.
    pub(crate) fn undone(&self, operation: &str) {
        self.write(|db| {
            let tx = db.transaction()?;
            let event: Option<i64> = tx
                .query_row(
                    "SELECT id FROM events WHERE operation=?1 ORDER BY id DESC LIMIT 1",
                    [operation],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(event) = event {
                finish(&tx, event, "undone", None, Some(now()))?;
            }
            tx.commit()
        });
    }

    /// Adds file changes to an event. Those of the same files replace what it had.
    pub(crate) fn add_files(&self, event: i64, changes: impl Iterator<Item = FileChange>) {
        if event == 0 {
            return;
        }
        self.write(|db| {
            let tx = db.transaction()?;
            {
                let mut find_name = tx.prepare("SELECT id FROM names WHERE name=?1")?;
                let mut add_name = tx.prepare("INSERT INTO names(name) VALUES(?1)")?;
                let mut name = |text: &str| {
                    let known = find_name.query_row([text], |r| r.get(0)).optional()?;
                    known.map_or_else(|| add_name.insert([text]), Ok)
                };
                let mut find_digest = tx.prepare("SELECT id FROM contents WHERE digest=?1")?;
                let mut add_digest = tx.prepare("INSERT INTO contents(digest) VALUES(?1)")?;
                let mut digest = |hex: &Option<String>| {
                    let Some(bytes) = hex.as_deref().and_then(from_hex) else {
                        return Ok(None);
                    };
                    let known = find_digest.query_row([&bytes], |r| r.get(0)).optional()?;
                    known.map_or_else(|| add_digest.insert([&bytes]).map(Some), |id| Ok(Some(id)))
                };
                let mut insert = tx.prepare(
                    "INSERT OR REPLACE INTO file_changes VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                )?;
                for change in changes {
                    insert.execute(params![
                        event,
                        name(&change.path)?,
                        change.kind.name(),
                        digest(&change.before)?,
                        digest(&change.after)?,
                        change.bytes,
                        change.written,
                        change.source.as_deref().map(&mut name).transpose()?,
                        change.from.as_deref().map(&mut name).transpose()?,
                    ])?;
                }
            }
            tx.execute(
                "UPDATE events SET files=(SELECT COUNT(*) FROM file_changes WHERE event_id=?1)
                 WHERE id=?1",
                [event],
            )?;
            tx.commit()
        });
    }

    pub fn list(&self, query: &EventQuery) -> Result<Vec<Event>> {
        let search = like(&query.search);
        let kinds = serde_json::json!(query.kinds).to_string();
        let db = self.db();
        let mut find = db.prepare_cached(&format!(
            "SELECT {EVENT} FROM events e WHERE id<?1 AND started>=?2 AND started<=?3
             AND (?4='[]' OR kind IN (SELECT value FROM json_each(?4)))
             AND (?5 IS NULL OR profile_id=?5)
             AND (subject LIKE ?6 ESCAPE '\\' OR failure LIKE ?6 ESCAPE '\\'
                  OR note LIKE ?6 ESCAPE '\\')
             ORDER BY id DESC LIMIT ?7"
        ))?;
        let events = find.query_map(
            params![
                query.before.unwrap_or(i64::MAX),
                query.since.unwrap_or(0),
                query.until.unwrap_or(i64::MAX),
                kinds,
                query.profile_id,
                search,
                query.limit.clamp(1, MOST)
            ],
            |r| event(r, 0),
        )?;
        Ok(events.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get(&self, id: i64) -> Result<Event> {
        let db = self.db();
        let sql = format!("SELECT {EVENT} FROM events e WHERE id=?1");
        let found = db.query_row(&sql, [id], |r| event(r, 0)).optional()?;
        found.ok_or(Failure::new(
            "NO_EVENT",
            "Atrium no longer has a record of this. It keeps the last months.",
        ))
    }

    /// What an event did to files, in the order of their paths.
    pub fn files(&self, id: i64, search: &str, offset: usize, limit: usize) -> Result<FileChanges> {
        let search = like(search);
        let db = self.db();
        let total = db.query_row(
            "SELECT COUNT(*) FROM file_changes JOIN names ON names.id=path_id
             WHERE event_id=?1 AND name LIKE ?2 ESCAPE '\\'",
            params![id, search],
            |r| r.get(0),
        )?;
        // Sorts only the paths, because sorting everything else along with them takes much longer.
        let mut find = db.prepare_cached(&format!(
            "SELECT {CHANGE} FROM (
                 SELECT path_id AS id FROM file_changes JOIN names ON names.id=path_id
                 WHERE event_id=?1 AND name LIKE ?2 ESCAPE '\\'
                 ORDER BY name LIMIT ?3 OFFSET ?4
             ) page,{CHANGES} WHERE c.path_id=page.id AND c.event_id=?1 ORDER BY p.name"
        ))?;
        let files = find.query_map(params![id, search, limit.clamp(1, MOST), offset], |r| {
            change(r, 0)
        })?;
        Ok(FileChanges {
            files: files.collect::<rusqlite::Result<_>>()?,
            total,
        })
    }

    /// Every file change of an event.
    pub(crate) fn all_files(&self, id: i64) -> Result<Vec<FileChange>> {
        let db = self.db();
        let sql = format!("SELECT {CHANGE} FROM {CHANGES} WHERE c.event_id=?1 ORDER BY p.name");
        let mut find = db.prepare_cached(&sql)?;
        let files = find.query_map([id], |r| change(r, 0))?;
        Ok(files.collect::<rusqlite::Result<_>>()?)
    }

    /// Everything that is known to have happened to a file, newest first.
    pub fn file_history(&self, path: &str) -> Result<Vec<Past>> {
        let db = self.db();
        let mut find = db.prepare_cached(&format!(
            "SELECT {CHANGE},{EVENT} FROM {CHANGES} JOIN events e ON e.id=c.event_id
             WHERE c.path_id=(SELECT id FROM names WHERE name=?1) ORDER BY e.id DESC LIMIT {MOST}"
        ))?;
        let past = find.query_map([path.replace('\\', "/")], |r| {
            Ok(Past {
                change: change(r, 0)?,
                event: event(r, 8)?,
            })
        })?;
        Ok(past.collect::<rusqlite::Result<_>>()?)
    }
}

/// Adds an event that is over, and returns its number.
pub(crate) fn insert(
    db: &Connection,
    kind: &str,
    subject: &str,
    target: Option<&Target>,
    details: &Value,
) -> rusqlite::Result<i64> {
    db.prepare_cached(
        "INSERT INTO events(kind,subject,profile_id,revision,started,ended,outcome,details)
         VALUES(?1,?2,?3,?4,?5,?5,'done',?6)",
    )?
    .insert(params![
        kind,
        subject,
        target.map(|t| &t.id),
        target.map(|t| t.revision),
        now(),
        details.to_string()
    ])
}
/// Bytes of the file that hold something.
fn used(db: &Connection) -> rusqlite::Result<i64> {
    let sql = "SELECT (page_count-freelist_count)*page_size
        FROM pragma_page_count(),pragma_freelist_count(),pragma_page_size()";
    db.query_row(sql, [], |r| r.get(0))
}

/// Something that Atrium is doing. Dropping it without an end means that it was cut short.
pub struct Operation {
    events: Events,
    pub id: i64,
    details: Map<String, Value>,
    ended: bool,
    _tag: Tag,
}
impl Operation {
    /// Adds what is worth knowing later. It is saved with the next change or at the end.
    pub fn detail(&mut self, name: &str, value: impl Into<Value>) {
        self.details.insert(name.into(), value.into());
    }

    /// Saves the details right away, for work that Atrium may not see the end of.
    pub fn save(&self) {
        self.events.write(|db| self.save_details(db));
    }
    fn save_details(&self, db: &Connection) -> rusqlite::Result<usize> {
        db.prepare_cached("UPDATE events SET details=?2 WHERE id=?1")?
            .execute(params![
                self.id,
                Value::Object(self.details.clone()).to_string()
            ])
    }

    /// Records file changes. `operation` is the deployment that makes them, if it is one.
    pub fn files(&self, operation: Option<&str>, changes: impl Iterator<Item = FileChange>) {
        self.save();
        let sql = "UPDATE events SET operation=?2 WHERE id=?1";
        self.events
            .write(|db| db.execute(sql, params![self.id, operation]));
        self.events.add_files(self.id, changes);
    }

    /// Ends the event with the result of its work, and passes that on.
    pub fn end<T>(mut self, result: Result<T>) -> Result<T> {
        let failure = result.as_ref().err();
        let outcome = match failure.map(|failure| failure.code) {
            None => "done",
            Some("CANCELLED") => "cancelled",
            Some("RECOVERY_REQUIRED") => "stopped",
            Some(_) => "failed",
        };
        self.finish(outcome, failure);
        result
    }
    fn finish(&mut self, outcome: &'static str, failure: Option<&Failure>) {
        self.ended = true;
        let failure = failure.map(|failure| format!("{}: {}", failure.code, failure.message));
        let level = match outcome {
            "done" | "cancelled" => Level::Info,
            _ => Level::Warning,
        };
        let why = failure.as_deref().unwrap_or_default();
        logs::write(level, Source::Atrium, format!("End: {outcome} {why}"));
        self.events.write(|db| {
            let tx = db.transaction()?;
            self.save_details(&tx)?;
            finish(&tx, self.id, outcome, failure.as_deref(), Some(now()))?;
            tx.commit()
        });
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        if !self.ended {
            self.finish("stopped", None);
        }
    }
}

/// Of work that did not go through, only one that was cut short can have changed files.
pub(crate) fn finish(
    db: &Connection,
    event: i64,
    outcome: &str,
    failure: Option<&str>,
    ended: Option<i64>,
) -> rusqlite::Result<()> {
    db.prepare_cached(
        "UPDATE events SET outcome=?2,failure=COALESCE(?3,failure),ended=COALESCE(?4,ended)
         WHERE id=?1",
    )?
    .execute(params![event, outcome, failure, ended])?;
    if !matches!(outcome, "done" | "stopped") {
        forget_files(db, event)?;
    }
    Ok(())
}
fn forget_files(db: &Connection, event: i64) -> rusqlite::Result<usize> {
    db.prepare_cached("UPDATE events SET files=0 WHERE id=?1")?
        .execute([event])?;
    db.prepare_cached("DELETE FROM file_changes WHERE event_id=?1")?
        .execute([event])
}

/// What `event` reads, from a table with the alias e.
pub(crate) const EVENT: &str =
    "e.id,e.kind,e.subject,e.profile_id,e.revision,e.started,e.ended,e.outcome,
    e.failure,e.note,e.details,e.files";
pub(crate) fn event(row: &Row, at: usize) -> rusqlite::Result<Event> {
    let details: String = row.get(at + 10)?;
    Ok(Event {
        id: row.get(at)?,
        kind: row.get(at + 1)?,
        subject: row.get(at + 2)?,
        profile_id: row.get(at + 3)?,
        revision: row.get(at + 4)?,
        started: row.get(at + 5)?,
        ended: row.get(at + 6)?,
        outcome: row.get(at + 7)?,
        failure: row.get(at + 8)?,
        note: row.get(at + 9)?,
        details: serde_json::from_str(&details).unwrap_or_default(),
        files: row.get(at + 11)?,
    })
}
/// What `change` reads.
const CHANGES: &str = "file_changes c JOIN names p ON p.id=c.path_id
    LEFT JOIN contents b ON b.id=c.before_id LEFT JOIN contents a ON a.id=c.after_id
    LEFT JOIN names s ON s.id=c.source_id LEFT JOIN names f ON f.id=c.from_id";
const CHANGE: &str =
    "p.name,c.kind,lower(hex(b.digest)),lower(hex(a.digest)),c.bytes,c.written,s.name,f.name";
fn change(row: &Row, at: usize) -> rusqlite::Result<FileChange> {
    let kind: String = row.get(at + 1)?;
    // SQLite makes an empty text of a missing digest.
    let digest = |at| -> rusqlite::Result<_> {
        Ok(row
            .get::<_, Option<String>>(at)?
            .filter(|hex| !hex.is_empty()))
    };
    Ok(FileChange {
        path: row.get(at)?,
        kind: Happened::named(&kind).ok_or(rusqlite::Error::InvalidColumnType(
            at + 1,
            kind,
            Type::Text,
        ))?,
        before: digest(at + 2)?,
        after: digest(at + 3)?,
        bytes: row.get(at + 4)?,
        written: row.get(at + 5)?,
        source: row.get(at + 6)?,
        from: row.get(at + 7)?,
    })
}

pub(crate) fn from_hex(digest: &str) -> Option<Vec<u8>> {
    let pairs = (0..digest.len()).step_by(2);
    pairs
        .map(|at| u8::from_str_radix(digest.get(at..at + 2)?, 16).ok())
        .collect()
}
/// A pattern that finds this text anywhere.
fn like(text: &str) -> String {
    let text = text.trim().replace('\\', "\\\\");
    format!("%{}%", text.replace('%', "\\%").replace('_', "\\_"))
}
