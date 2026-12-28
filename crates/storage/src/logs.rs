//! Atrium's own log, and the newest lines of it and of the logs that Skyrim leaves behind.
//!
//! - Atrium writes `atrium.log`, one entry per line: UTC time, level, source and message.
//!   A message that starts with a number like #12 belongs to that event in the record of events.
//!   A log over `ROTATE` becomes `atrium.old.log`.
//! - Nothing here fails. A log that cannot be written or read is left out.
//! - Skyrim, SKSE and its plugins write local time, often without a date, or no time at all. A
//!   line without a time belongs to the last one that has one, such as the stack trace below an
//!   error. If a file has none at all, its lines count from when it was last changed.
//! - Only the end of a file is read, up to its last complete line, so an entry that is still
//!   being written comes with the next answer. Of a crash log only the start is read. The rest
//!   lists registers, memory and every plugin in thousands of lines.
//! - A cursor holds how far each file was read, and names no path that is ever opened. A file
//!   that starts differently than before was replaced, and is read from its start.
#[cfg(test)]
mod tests;

use crate::plugins::decode;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    collections::{hash_map::DefaultHasher, BTreeMap, HashMap},
    fmt::Display,
    fs::{self, File},
    hash::Hasher,
    io::{self, Read, Seek, SeekFrom, Write},
    marker::PhantomData,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::{SystemTime, UNIX_EPOCH},
};

const LOG: &str = "atrium.log";
const OLD: &str = "atrium.old.log";
const ROTATE: u64 = 8 << 20;
/// Characters of a line, written or read.
const LONGEST: usize = 2000;
/// What is read of one file, and of all files together.
const TAIL: u64 = 1 << 20;
const TOTAL: u64 = 16 << 20;
/// Holds the exception and the call stack of a crash log.
const HEAD: u64 = 64 << 10;
const MOST_ENTRIES: usize = 5000;
const MOST_LOGS: usize = 200;
const MOST_CRASHES: usize = 5;
/// The game's folders in Documents, from Steam and from GOG.
const GAMES: [&str; 2] = ["Skyrim Special Edition", "Skyrim Special Edition GOG"];
/// The sources that write to Atrium's own log.
const OWN: [Source; 3] = [Source::Atrium, Source::Loot, Source::Tools];
const DAY: i64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Eq, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Only written while the detailed log is on.
    Debug,
    Info,
    Warning,
    Error,
}
impl Level {
    fn name(self) -> &'static str {
        match self {
            Self::Debug => "debug",
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
    /// The names of spdlog, which most SKSE plugins use, and common short forms.
    fn named(word: &str) -> Option<Self> {
        Some(match word.to_ascii_lowercase().as_str() {
            "trace" | "debug" | "t" | "d" => Self::Debug,
            "info" | "i" => Self::Info,
            "warning" | "warn" | "w" => Self::Warning,
            "error" | "err" | "critical" | "fatal" | "e" | "c" => Self::Error,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Atrium,
    Loot,
    Tools,
    /// SKSE and its plugins.
    Skse,
    Papyrus,
    Crash,
}
impl Source {
    fn own(self) -> Option<&'static str> {
        match self {
            Self::Atrium => Some("atrium"),
            Self::Loot => Some("loot"),
            Self::Tools => Some("tools"),
            Self::Skse | Self::Papyrus | Self::Crash => None,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    /// None means all of them, as for `levels`.
    #[serde(default)]
    pub sources: Vec<Source>,
    #[serde(default)]
    pub levels: Vec<Level>,
    /// Finds entries whose message or file name contains it, in any case.
    #[serde(default)]
    pub search: String,
    /// Only what Atrium wrote during this event.
    pub event: Option<i64>,
    pub limit: usize,
    /// The cursor of the last answer, to get only what is new. Leave it out when a filter changes.
    #[serde(default)]
    pub after: Option<Cursor>,
}
/// How far each file was read, and what it started with.
pub type Cursor = BTreeMap<String, (u64, u32)>;

#[derive(Debug, Serialize)]
pub struct Answer {
    /// The newest one comes last.
    pub entries: Vec<Entry>,
    pub cursor: Cursor,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Entry {
    /// Milliseconds since 1970, UTC.
    pub time: i64,
    /// Whether the line has this time itself. If not, it is only an estimate.
    pub exact: bool,
    pub level: Level,
    pub source: Source,
    /// The name of the log file.
    pub file: String,
    /// The event during which Atrium wrote it.
    pub event: Option<i64>,
    pub message: String,
}

/// Atrium's own log, and how many bytes it has.
struct Own {
    folder: PathBuf,
    file: File,
    bytes: u64,
}
static OPEN: Mutex<Option<Own>> = Mutex::new(None);
fn open() -> MutexGuard<'static, Option<Own>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}
static DETAILED: AtomicBool = AtomicBool::new(false);
thread_local!(static EVENT: Cell<i64> = const { Cell::new(0) });

/// Turns the detailed log on or off.
pub fn set_detailed(on: bool) {
    DETAILED.store(on, Ordering::Relaxed);
}
/// Puts the number of an event in front of everything that this thread writes, until it is
/// dropped on the same thread.
pub(crate) struct Tag(i64, PhantomData<*const ()>);
pub(crate) fn tag(event: i64) -> Tag {
    Tag(EVENT.replace(event), PhantomData)
}
impl Drop for Tag {
    fn drop(&mut self) {
        EVENT.set(self.0);
    }
}

/// Starts writing to `atrium.log` in this folder. Until then messages only reach the console of
/// a debug build.
pub fn start(folder: &Path) {
    let _ = fs::create_dir_all(folder);
    *open() = begin(folder);
}
fn begin(folder: &Path) -> Option<Own> {
    let path = folder.join(LOG);
    if fs::metadata(&path).is_ok_and(|meta| meta.len() > ROTATE) {
        let _ = fs::rename(&path, folder.join(OLD));
    }
    let file = File::options().append(true).create(true).open(path).ok()?;
    Some(Own {
        folder: folder.to_owned(),
        bytes: file.metadata().ok()?.len(),
        file,
    })
}

/// Adds an entry to Atrium's log. `source` is Atrium, Loot or Tools.
pub fn write(level: Level, source: Source, message: impl Display) {
    if level == Level::Debug && !DETAILED.load(Ordering::Relaxed) {
        return;
    }
    let mut message = message.to_string();
    // People share their logs, and this folder has the name of their account.
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    if let Some(home) = home.ok().filter(|home| home.len() > 3) {
        message = message.replace(&home, "~");
    }
    let message: String = message
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LONGEST)
        .collect();
    let event = match EVENT.get() {
        0 => String::new(),
        event => format!("#{event} "),
    };
    let line = format!(
        "{} {} {} {event}{message}\n",
        format_utc(now()),
        level.name(),
        source.own().unwrap_or("atrium")
    );
    if cfg!(debug_assertions) {
        eprint!("{line}");
    }
    let mut open = open();
    let Some(own) = open.as_mut() else { return };
    let _ = own.file.write_all(line.as_bytes());
    own.bytes += line.len() as u64;
    if own.bytes > ROTATE {
        // Windows only renames it once it is closed.
        let folder = std::mem::take(&mut own.folder);
        *open = None;
        *open = begin(&folder);
    }
}

/// Adds something that went wrong in Atrium itself.
pub fn error(message: impl Display) {
    write(Level::Error, Source::Atrium, message);
}

/// Reads the newest entries of the logs. `atrium` is the folder given to `start`, `documents`
/// the user's Documents folder.
pub fn read(atrium: &Path, documents: Option<&Path>, query: &Query) -> Answer {
    let search = query.search.trim().to_lowercase();
    let limit = query.limit.clamp(1, MOST_ENTRIES);
    let wanted = |source| query.sources.is_empty() || query.sources.contains(&source);
    let mut zone = Zone::default();
    let mut budget = TOTAL;
    let mut entries = Vec::new();
    let mut cursor = Cursor::new();
    for log in logs(atrium, documents, &wanted) {
        let seen = query.after.as_ref().and_then(|after| after.get(&log.key));
        let Ok(mut part) = Part::read(&log, seen, budget) else {
            // Something may have locked it for a moment.
            cursor.extend(seen.map(|seen| (log.key, *seen)));
            continue;
        };
        budget = budget.saturating_sub(part.bytes.len() as u64);
        let (mut found, end) = parse(&part.bytes, &log, part.modified, now(), &mut zone);
        let end = part.from + end as u64;
        cursor.insert(log.key, (end, mark_of(&mut part.file, end).unwrap_or(0)));
        found.retain(|entry| {
            wanted(entry.source)
                && (query.event.is_none() || query.event == entry.event)
                && (query.levels.is_empty() || query.levels.contains(&entry.level))
                && (search.is_empty()
                    || entry.message.to_lowercase().contains(&search)
                    || entry.file.to_lowercase().contains(&search))
        });
        found.drain(..found.len().saturating_sub(limit));
        entries.append(&mut found);
    }
    // Entries of one file never change places, since their times do not go back.
    entries.sort_by_key(|entry| entry.time);
    entries.drain(..entries.len().saturating_sub(limit));
    Answer { entries, cursor }
}

struct Log {
    /// The path below the folder that the caller gave, for the cursor.
    key: String,
    path: PathBuf,
    source: Source,
    modified: SystemTime,
}

/// The logs to read, newest first, so that the oldest ones miss out if there is too much.
fn logs(atrium: &Path, documents: Option<&Path>, wanted: &dyn Fn(Source) -> bool) -> Vec<Log> {
    let mut logs = Vec::new();
    if OWN.into_iter().any(wanted) {
        let own = |name: &str| (name == LOG || name == OLD).then_some(Source::Atrium);
        list(atrium, "", own, &mut logs);
    }
    let mut found = Vec::new();
    for game in GAMES {
        let Some(documents) = documents else {
            break;
        };
        let folder = documents.join("My Games").join(game);
        list(
            &folder.join("SKSE"),
            &format!("{game}/SKSE/"),
            skse_log,
            &mut found,
        );
        let crash = |name: &str| name.ends_with(".log").then_some(Source::Crash);
        let trainwreck = folder.join("SKSE").join("Crashlogs");
        list(
            &trainwreck,
            &format!("{game}/SKSE/Crashlogs/"),
            crash,
            &mut found,
        );
        // Skyrim moves the older ones to Papyrus.1.log and so on.
        let latest = |name: &str| (name == "papyrus.0.log").then_some(Source::Papyrus);
        let scripts = folder.join("Logs").join("Script");
        list(
            &scripts,
            &format!("{game}/Logs/Script/"),
            latest,
            &mut found,
        );
    }
    found.retain(|log| wanted(log.source));
    found.sort_by_key(|log| std::cmp::Reverse(log.modified));
    let mut crashes = 0;
    found.retain(|log| {
        crashes += usize::from(log.source == Source::Crash);
        log.source != Source::Crash || crashes <= MOST_CRASHES
    });
    found.truncate(MOST_LOGS);
    logs.append(&mut found);
    logs
}
/// Crash Logger puts its reports next to the logs of all SKSE plugins.
fn skse_log(name: &str) -> Option<Source> {
    let report = ["crash-", "threaddump-", "freezedump-"]
        .iter()
        .any(|start| name.starts_with(start));
    if report && (name.ends_with(".log") || name.ends_with(".txt")) {
        Some(Source::Crash)
    } else {
        name.ends_with(".log").then_some(Source::Skse)
    }
}
/// Adds the logs that are directly in a folder. `kind` gets their names in lower case.
fn list(folder: &Path, key: &str, kind: impl Fn(&str) -> Option<Source>, logs: &mut Vec<Log>) {
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten().take(10_000) {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(source) = kind(&name.to_lowercase()) else {
            continue;
        };
        let modified = file
            .metadata()
            .ok()
            .filter(|meta| meta.is_file())
            .and_then(|meta| meta.modified().ok());
        if let Some(modified) = modified {
            logs.push(Log {
                key: format!("{key}{name}"),
                path: file.path(),
                source,
                modified,
            });
        }
    }
}

/// Complete and new lines of a file.
struct Part {
    file: File,
    bytes: Vec<u8>,
    /// Where they start in the file.
    from: u64,
    modified: i64,
}
impl Part {
    fn read(log: &Log, seen: Option<&(u64, u32)>, budget: u64) -> io::Result<Self> {
        let mut file = File::open(&log.path)?;
        // Windows updates what a folder says about a file only after the file was closed.
        let meta = file.metadata()?;
        let size = meta.len();
        let mut from = match seen {
            Some(&(end, mark)) if end <= size && mark == mark_of(&mut file, end)? => end,
            _ => 0,
        };
        let to = if log.source == Source::Crash {
            size.min(HEAD)
        } else {
            size
        };
        let least = to.saturating_sub(TAIL.min(budget));
        let cut = from < least && log.source != Source::Crash;
        if cut {
            from = least;
        }
        let mut bytes = Vec::new();
        file.seek(SeekFrom::Start(from))?;
        Read::take(&mut file, to.saturating_sub(from)).read_to_end(&mut bytes)?;
        bytes.truncate(after_newline(bytes.iter().rposition(|b| *b == b'\n')));
        if cut {
            // The first line lost its start.
            let start = after_newline(bytes.iter().position(|b| *b == b'\n'));
            bytes.drain(..start);
            from += start as u64;
        }
        Ok(Self {
            file,
            bytes,
            from,
            modified: millis(meta.modified()?),
        })
    }
}
fn after_newline(at: Option<usize>) -> usize {
    at.map_or(0, |at| at + 1)
}
/// SKSE, Papyrus and most plugins start a log with the time, so two of them hardly ever begin
/// with the same bytes. `end` is how far the file was read, and it may have grown since.
fn mark_of(file: &mut File, end: u64) -> io::Result<u32> {
    let mut start = Vec::new();
    file.rewind()?;
    file.take(end.min(256)).read_to_end(&mut start)?;
    let mut hasher = DefaultHasher::new();
    hasher.write(&start);
    Ok(hasher.finish() as u32)
}

/// Turns complete lines into entries, and says how many of the bytes are done.
fn parse(bytes: &[u8], log: &Log, modified: i64, now: i64, zone: &mut Zone) -> (Vec<Entry>, usize) {
    let file = log.key.rsplit('/').next().unwrap_or_default();
    let mut entries: Vec<Entry> = Vec::new();
    let mut last: Option<(i64, Level)> = None;
    let mut end = 0;
    for line in bytes.split_inclusive(|byte| *byte == b'\n') {
        // This also makes plain text of UTF-16, which has a zero after every such letter.
        let text: String = decode(line)
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .take(LONGEST)
            .collect();
        if log.source == Source::Crash && text.starts_with("REGISTERS") {
            break;
        }
        end += line.len();
        let text = text.trim_end();
        if text.trim_start().is_empty() {
            continue;
        }
        let (own, text) = match stamp(text) {
            Some((stamp, rest)) => (stamp.utc(modified, zone), rest),
            None => (None, text),
        };
        // A clock that was wrong would keep such a line at the end for years.
        let own = own.filter(|time| *time <= now.saturating_add(DAY));
        let (mut level, source, message) = read_line(text, log.source);
        let (event, message) = match log.source {
            Source::Atrium => read_event(message),
            _ => (None, message),
        };
        let time = match (own, last) {
            (Some(own), None) => {
                // Lines above the first time came before it.
                entries.iter_mut().for_each(|entry| entry.time = own);
                own
            }
            (Some(own), Some((time, _))) => own.max(time),
            (None, Some((time, inherited))) => {
                level = level.max(inherited);
                time
            }
            (None, None) => modified,
        };
        if own.is_some() {
            last = Some((time, level));
        }
        entries.push(Entry {
            time,
            exact: own.is_some(),
            level,
            source,
            file: file.to_owned(),
            event,
            message: message.to_owned(),
        });
    }
    (entries, end)
}

/// Takes the number of the event off the start of a message.
fn read_event(message: &str) -> (Option<i64>, &str) {
    let split = message.strip_prefix('#').and_then(|m| m.split_once(' '));
    match split.and_then(|(number, rest)| Some((number.parse().ok()?, rest))) {
        Some((event, rest)) => (Some(event), rest),
        None => (None, message),
    }
}

/// Finds the level of a line that has no time in front any more.
fn read_line(text: &str, source: Source) -> (Level, Source, &str) {
    if source == Source::Atrium {
        let mut parts = text.splitn(3, ' ');
        let level = parts.next().and_then(Level::named);
        let own = parts
            .next()
            .and_then(|word| OWN.into_iter().find(|source| source.own() == Some(word)));
        if let (Some(level), Some(own)) = (level, own) {
            return (level, own, parts.next().unwrap_or_default());
        }
    }
    let level = match source {
        Source::Skse => skse_level(text),
        Source::Crash => text.starts_with("Unhandled ").then_some(Level::Error),
        _ => None,
    };
    let level = level.or_else(|| written_level(text));
    (level.unwrap_or(Level::Info), source, text)
}
/// SKSE itself writes no levels.
fn skse_level(text: &str) -> Option<Level> {
    if text.starts_with("plugin ") && text.contains(".dll (") {
        return Some(if text.contains(") loaded correctly") {
            Level::Info
        } else if text.contains(") no version data") {
            // Not a plugin for this version of SKSE. SKSE does not tell the player about these.
            Level::Warning
        } else {
            Level::Error
        });
    }
    ["couldn't ", "failed ", "exception occurred "]
        .iter()
        .any(|start| {
            text.get(..start.len())
                .is_some_and(|text| text.eq_ignore_ascii_case(start))
        })
        .then_some(Level::Error)
}
/// Finds `[name] [warning] text`, `main.cpp(12): [error] text`, `[1234] [W] text` and
/// `error: text`.
fn written_level(text: &str) -> Option<Level> {
    let mut rest = text;
    let mut only_brackets = true;
    for _ in 0..5 {
        let Some((before, after)) = rest.split_once('[') else {
            break;
        };
        let Some((word, after)) = after.split_once(']') else {
            break;
        };
        only_brackets &= before.trim().is_empty();
        let word = word.trim();
        // Later in a line, a single letter is more likely a key to press.
        if let Some(level) = Level::named(word).filter(|_| only_brackets || word.len() > 1) {
            return Some(level);
        }
        rest = after;
    }
    let first = text
        .trim_start()
        .split(|c: char| !c.is_alphabetic())
        .next()?;
    Level::named(first).filter(|_| first.len() > 1)
}

/// The time in front of a line, as `[12/27/2026 - 03:04:05PM]` in Papyrus logs, and as
/// `[2026-12-27 15:04:05.678]` or only `[15:04:05.678]` in those of SKSE plugins.
struct Stamp {
    /// Days since 1970, if there is a date.
    day: Option<i64>,
    /// Milliseconds of that day.
    time: i64,
    utc: bool,
}
impl Stamp {
    fn utc(&self, modified: i64, zone: &mut Zone) -> Option<i64> {
        if let Some(day) = self.day {
            let time = day * DAY + self.time;
            return Some(if self.utc { time } else { zone.utc(time) });
        }
        // The day that brings it closest to when the file was last changed.
        let day = modified.div_euclid(DAY);
        (day - 1..=day + 1)
            .map(|day| zone.utc(day * DAY + self.time))
            .min_by_key(|time| time.abs_diff(modified))
    }
}
fn stamp(line: &str) -> Option<(Stamp, &str)> {
    let mut text = line.strip_prefix('[').unwrap_or(line);
    let day = match date(text) {
        Some((day, rest)) => {
            text = rest;
            Some(day)
        }
        None => None,
    };
    let (mut hour, rest) = number(text, 2)?;
    let (minute, rest) = number(rest.strip_prefix(':')?, 2)?;
    let (second, rest) = number(rest.strip_prefix(':')?, 2)?;
    text = rest;
    let mut milli = 0;
    if let Some(rest) = text.strip_prefix(['.', ',']) {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        milli = number(rest, 3)?.0;
        text = &rest[digits..];
    }
    let half = [("AM", 0), ("PM", 12)]
        .into_iter()
        .find_map(|(name, hours)| Some((text.strip_prefix(name)?, hours)));
    if let Some((rest, hours)) = half {
        text = rest;
        hour = hour % 12 + hours;
    }
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let utc = text.starts_with('Z');
    text = text.strip_prefix('Z').unwrap_or(text);
    if line.starts_with('[') {
        text = text.split_once(']')?.1;
    }
    let time = ((hour * 60 + minute) * 60 + second) * 1000 + milli;
    Some((Stamp { day, time, utc }, text.trim_start()))
}
fn date(text: &str) -> Option<(i64, &str)> {
    let (year, month, day, rest) = if let Some((year, rest)) = number(text, 4) {
        let (month, rest) = number(rest.strip_prefix('-')?, 2)?;
        let (day, rest) = number(rest.strip_prefix('-')?, 2)?;
        (year, month, day, rest.strip_prefix(['T', ' '])?)
    } else {
        let (month, rest) = number(text, 2)?;
        let (day, rest) = number(rest.strip_prefix('/')?, 2)?;
        let (year, rest) = number(rest.strip_prefix('/')?, 4)?;
        (year, month, day, rest.strip_prefix(" - ")?)
    };
    ((1970..=2200).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day))
        .then(|| (days(year, month, day), rest))
}
fn number(text: &str, digits: usize) -> Option<(i64, &str)> {
    let (number, rest) = text.split_at_checked(digits)?;
    let plain = number.bytes().all(|byte| byte.is_ascii_digit());
    Some((number.parse().ok().filter(|_| plain)?, rest))
}

/// The standard library does not know time zones, but SQLite asks the system.
#[derive(Default)]
struct Zone {
    db: Option<Connection>,
    /// The difference in each hour that came up, in milliseconds.
    shifts: HashMap<i64, i64>,
}
impl Zone {
    fn utc(&mut self, local: i64) -> i64 {
        const HOUR: i64 = 60 * 60 * 1000;
        let hour = local.div_euclid(HOUR);
        if self.db.is_none() {
            self.db = Connection::open_in_memory().ok();
        }
        let shift = *self.shifts.entry(hour).or_insert_with(|| {
            let sql = "SELECT unixepoch(?1,'unixepoch','utc')-?1";
            self.db
                .as_ref()
                .and_then(|db| {
                    let mut query = db.prepare_cached(sql).ok()?;
                    query.query_row([hour * 3600], |r| r.get(0)).ok()
                })
                .unwrap_or(0)
                * 1000
        });
        local + shift
    }
}

fn now() -> i64 {
    millis(SystemTime::now())
}
fn millis(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(0)
}
/// Days since 1970. The year starts in March here, so that a leap day is its last one.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month < 3 { year - 1 } else { year };
    let month = (month + 9) % 12;
    let leap = year / 4 - year / 100 + year / 400;
    year * 365 + leap + (month * 153 + 2) / 5 + day - 719_469
}
pub(crate) fn format_utc(time: i64) -> String {
    let day = time.div_euclid(DAY);
    let mut year = 1970 + day / 366;
    while days(year + 1, 1, 1) <= day {
        year += 1;
    }
    let month = (2..=12)
        .rev()
        .find(|month| days(year, *month, 1) <= day)
        .unwrap_or(1);
    let time = time.rem_euclid(DAY);
    format!(
        "{year:04}-{month:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        day - days(year, month, 1) + 1,
        time / 3_600_000,
        time / 60_000 % 60,
        time / 1000 % 60,
        time % 1000
    )
}
