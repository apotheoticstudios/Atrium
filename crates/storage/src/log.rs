//! What Atrium did, for the Logs page. The entries are lines in a file of their own, so writing
//! one never waits for the library, and a library that does not open can still be in the log.
//! Only pass on sentences that Atrium wrote itself, never addresses or the text of an error from
//! somewhere else, because those can contain keys.
use crate::{path_key::fold, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

/// Bytes in a file. A full one replaces the older one, so there are never more than two.
const LIMIT: u64 = 512 * 1024;
/// Characters in a message. A name in a ZIP can have thousands.
const LENGTH: usize = 1000;
/// Entries in one answer.
const ROWS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Source {
    Atrium,
    Library,
    Profiles,
    Deploy,
    Tools,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    /// Milliseconds since 1970.
    pub time: u64,
    pub level: Level,
    pub source: Source,
    pub message: String,
    /// Name of the profile at the time.
    pub profile: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogQuery {
    pub level: Option<Level>,
    pub source: Option<Source>,
    /// Part of a message or of the name of a profile.
    pub text: Option<String>,
    /// `next` of the page before this one. Counting entries instead would repeat some of them
    /// when new ones arrive in the meantime.
    pub before: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct LogPage {
    /// Newest first.
    pub entries: Vec<Entry>,
    /// Asks for the next page, if there is one.
    pub next: Option<u64>,
}

pub struct Log {
    path: PathBuf,
    home: String,
    /// ID of the last entry. Held while the files are in use.
    last: Mutex<u64>,
}

impl Log {
    /// Nothing is read or written yet. `home` is the folder that messages must not spell out.
    pub fn new(folder: &Path, home: Option<PathBuf>) -> Self {
        let home = home.unwrap_or_default().to_string_lossy().into_owned();
        Self {
            path: folder.join("atrium.log"),
            home: home.trim_end_matches(['/', '\\']).to_owned(),
            last: Mutex::new(0),
        }
    }
    fn older(&self) -> PathBuf {
        self.path.with_extension("old.log")
    }

    /// Does nothing if the log cannot be written. What it is about has to go on. Returns the ID of
    /// the entry.
    pub fn write(&self, level: Level, source: Source, profile: Option<&str>, message: &str) -> u64 {
        let message = shorten(message, &self.home);
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.unwrap_or_default();
        // Differs from the IDs of earlier runs and of a second window.
        *last = (now.as_micros() as u64).max(*last + 1);
        let _ = self.append(&Entry {
            id: *last,
            time: now.as_millis() as u64,
            level,
            source,
            message: message.chars().take(LENGTH).collect(),
            profile: profile.map(str::to_owned),
        });
        *last
    }
    fn append(&self, entry: &Entry) -> io::Result<()> {
        // The break comes first, so that an entry cut off by a crash does not spoil this one.
        let line = format!("\n{}", serde_json::to_string(entry)?);
        if let Some(folder) = self.path.parent() {
            fs::create_dir_all(folder)?;
        }
        let size = fs::metadata(&self.path).map_or(0, |meta| meta.len());
        if size + line.len() as u64 > LIMIT {
            fs::rename(&self.path, self.older())?;
        }
        let mut file = File::options().append(true).create(true).open(&self.path)?;
        file.write_all(line.as_bytes())
    }

    pub fn page(&self, query: &LogQuery) -> Result<LogPage> {
        let read = |path: &Path| match fs::read(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            done => done,
        };
        let (older, newer) = {
            let _last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
            (read(&self.older())?, read(&self.path)?)
        };
        let (older, newer) = (
            String::from_utf8_lossy(&older),
            String::from_utf8_lossy(&newer),
        );
        let lines = newer.lines().rev().chain(older.lines().rev());
        // Skips damaged lines.
        let mut entries = lines.filter_map(|line| serde_json::from_str::<Entry>(line).ok());
        if let Some(before) = query.before {
            // If that entry is gone by now, so are all older ones.
            entries.find(|entry| entry.id == before);
        }
        let text = fold(query.text.as_deref().unwrap_or_default().trim());
        let has = |field: &str| fold(field).contains(&text);
        let mut entries: Vec<_> = entries
            .filter(|entry| {
                query.level.is_none_or(|level| level == entry.level)
                    && query.source.is_none_or(|source| source == entry.source)
                    && (has(&entry.message) || entry.profile.as_deref().is_some_and(has))
            })
            .take(ROWS + 1)
            .collect();
        let more = entries.len() > ROWS;
        entries.truncate(ROWS);
        let next = entries.last().filter(|_| more).map(|entry| entry.id);
        Ok(LogPage { entries, next })
    }
}

/// Puts `~` in place of the user's home folder, which usually has their name in it. Windows also
/// finds it in another case, with other slashes and in the long form that starts with `\\?\`.
fn shorten(text: &str, home: &str) -> String {
    let text = text.replace(r"\\?\UNC\", r"\\").replace(r"\\?\", "");
    if home.is_empty() {
        return text;
    }
    let slash = |c| matches!(c, '/' | '\\');
    let same = |a: char, b: char| (slash(a) && slash(b)) || a.to_lowercase().eq(b.to_lowercase());
    let mut short = String::with_capacity(text.len());
    let mut rest = text.chars();
    loop {
        let mut after = rest.clone();
        // Neither `/Volumes/Old/Users/sam` nor `/Users/samantha` is the home of sam.
        let found = !short.ends_with(char::is_alphanumeric)
            && home
                .chars()
                .all(|c| after.next().is_some_and(|d| same(c, d)))
            && !after.as_str().starts_with(char::is_alphanumeric);
        if found {
            short.push('~');
            rest = after;
        } else if let Some(c) = rest.next() {
            short.push(c);
        } else {
            return short;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{tempdir, TempDir};
    use Level::*;
    use Source::*;

    fn setup() -> (TempDir, Log) {
        let dir = tempdir().unwrap();
        let log = Log::new(&dir.path().join("logs"), Some("/Users/sam".into()));
        (dir, log)
    }
    fn messages(log: &Log, query: LogQuery) -> Vec<String> {
        let entries = log.page(&query).unwrap().entries;
        entries.into_iter().map(|entry| entry.message).collect()
    }
    fn size(log: &Log) -> u64 {
        let size = |path: &Path| fs::metadata(path).map_or(0, |meta| meta.len());
        size(&log.path) + size(&log.older())
    }

    #[test]
    fn pages_go_back_in_time_without_gaps_or_repeats_while_new_entries_arrive() {
        let (_dir, log) = setup();
        assert!(messages(&log, LogQuery::default()).is_empty());
        for i in 0..2 * ROWS {
            log.write(Info, Atrium, None, &i.to_string());
        }
        let first = log.page(&LogQuery::default()).unwrap();
        assert_eq!(first.entries.len(), ROWS);
        log.write(Info, Atrium, None, "later");
        let before = |before| LogQuery {
            before,
            ..Default::default()
        };
        let second = log.page(&before(first.next)).unwrap();
        // Exactly full, and still the last one.
        assert_eq!((second.entries.len(), second.next), (ROWS, None));
        let all = first.entries.iter().chain(&second.entries);
        let all: Vec<_> = all.map(|entry| entry.message.clone()).collect();
        let expected: Vec<_> = (0..2 * ROWS).rev().map(|i| i.to_string()).collect();
        assert_eq!(all, expected);
        assert!(messages(&log, before(Some(1))).is_empty());
    }

    #[test]
    fn each_filter_works_alone_and_with_the_others() {
        let (_dir, log) = setup();
        log.write(Info, Deploy, Some("Winter"), "Deployed the profile Winter.");
        log.write(Error, Deploy, Some("Winter"), "meshes/tree.nif: Changed.");
        log.write(Error, Library, None, "The ZIP is damaged.");
        log.write(Warning, Tools, Some("Ödland"), "The library is busy.");
        // The way the page sends it.
        let find = |query| messages(&log, serde_json::from_value(query).unwrap());
        use serde_json::json;
        assert_eq!(find(json!({})).len(), 4);
        assert_eq!(
            find(json!({ "level": "warning" })),
            ["The library is busy."]
        );
        assert_eq!(
            find(json!({ "source": "Deploy" })),
            ["meshes/tree.nif: Changed.", "Deployed the profile Winter."]
        );
        assert_eq!(
            find(json!({ "text": " THE zip " })),
            ["The ZIP is damaged."]
        );
        assert_eq!(find(json!({ "text": r"Meshes\Tree" })).len(), 1);
        assert_eq!(find(json!({ "text": "winter" })).len(), 2);
        assert_eq!(find(json!({ "text": "ödl" })), ["The library is busy."]);
        assert_eq!(
            find(json!({ "level": "error", "source": "Deploy", "text": "winter" })),
            ["meshes/tree.nif: Changed."]
        );
        assert!(find(json!({ "source": "Atrium" })).is_empty());
        assert!(serde_json::from_value::<LogQuery>(json!({ "path": "x" })).is_err());
    }

    #[test]
    fn entries_outlast_a_restart_and_a_damaged_line() {
        let (dir, log) = setup();
        log.write(Error, Profiles, Some("Winter"), "First.");
        let first = log.page(&LogQuery::default()).unwrap().entries.remove(0);
        drop(log);
        // A power cut can leave half an entry and bytes that are no text.
        let folder = dir.path().join("logs");
        let mut file = File::options()
            .append(true)
            .open(folder.join("atrium.log"))
            .unwrap();
        file.write_all(b"\n{\"id\":5,\"message\":\"Ha\0\xff")
            .unwrap();
        let log = Log::new(&folder, None);
        log.write(Info, Atrium, None, "Second.");
        let entries = log.page(&LogQuery::default()).unwrap().entries;
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].message, "Second.");
        assert!(entries[0].id > first.id && entries[0].time >= first.time);
        assert_eq!(format!("{:?}", entries[1]), format!("{first:?}"));
        assert_eq!(entries[1].profile.as_deref(), Some("Winter"));
    }

    #[test]
    fn the_log_stops_growing_and_drops_the_oldest_entries() {
        let (_dir, log) = setup();
        // A control character takes six bytes, which is the most that one can take.
        let long = "\u{1}".repeat(LENGTH * 2);
        let mut largest = 0;
        for i in 0..300 {
            log.write(Info, Library, None, &format!("{i} {long}"));
            largest = size(&log).max(largest);
        }
        assert!(largest > LIMIT && largest <= 2 * LIMIT, "{largest}");
        let mut query = LogQuery::default();
        let mut kept = Vec::new();
        loop {
            let page = log.page(&query).unwrap();
            kept.extend(page.entries);
            query.before = page.next;
            if page.next.is_none() {
                break;
            }
        }
        assert!(kept.len() < 300 && kept.len() as u64 * 6100 > LIMIT);
        assert!(kept.iter().all(|e| e.message.chars().count() == LENGTH));
        for (i, entry) in kept.iter().enumerate() {
            assert!(entry.message.starts_with(&format!("{} ", 299 - i)));
        }
    }

    #[test]
    fn home_folders_are_shortened() {
        let mac = |text| shorten(text, "/Users/sam");
        assert_eq!(mac("/Users/sam/Data: In use."), "~/Data: In use.");
        assert_eq!(mac("Purged /Users/sam."), "Purged ~.");
        assert_eq!(
            mac("/Users/sam/a and /Users/sam/b"),
            "~/a and ~/b",
            "every one of them"
        );
        for other in ["/Users/samantha/Data", "/Volumes/Old/Users/sam/Data", ""] {
            assert_eq!(mac(other), other);
        }
        let windows = |text| shorten(text, r"C:\Users\Jörg K");
        for text in [
            r"C:\Users\Jörg K\Mods\a.zip",
            r"\\?\C:\Users\Jörg K\Mods\a.zip",
            r"c:\users\JÖRG K\Mods\a.zip",
        ] {
            assert_eq!(windows(text), r"~\Mods\a.zip");
        }
        assert_eq!(windows("C:/Users/Jörg K/Mods"), "~/Mods");
        assert_eq!(windows(r"D:\Games\Skyrim"), r"D:\Games\Skyrim");
        assert_eq!(shorten("/Users/sam", ""), "/Users/sam");

        // A slash at the end of the home folder makes no difference.
        let dir = tempdir().unwrap();
        let log = Log::new(dir.path(), Some(r"C:\Users\Sam\".into()));
        log.write(Error, Tools, None, r"C:\Users\Sam\LOOT.exe is gone.");
        assert_eq!(
            messages(&log, LogQuery::default()),
            [r"~\LOOT.exe is gone."]
        );
        let raw = fs::read_to_string(&log.path).unwrap();
        assert!(!raw.contains("Sam"));
    }

    #[test]
    fn actions_go_on_when_the_log_cannot_be_written() {
        let dir = tempdir().unwrap();
        let mut store = crate::Store::open(&dir.path().join("local.db")).unwrap();
        let blocked = dir.path().join("file");
        fs::write(&blocked, "not a folder").unwrap();
        let log = Log::new(&blocked, None);
        let create = crate::Action::Create {
            name: "Winter".into(),
            source: None,
        };
        let view = store.execute(create).unwrap();
        log.write(Info, Profiles, Some("Winter"), "Created.");
        assert_eq!(view.profiles.len(), 2);
        assert_eq!(fs::read_to_string(&blocked).unwrap(), "not a folder");

        // The file itself cannot be written, or cannot make room for a new one.
        let log = Log::new(dir.path(), None);
        fs::create_dir(&log.path).unwrap();
        log.write(Info, Profiles, None, "Lost.");
        assert!(log.page(&LogQuery::default()).is_err());
        fs::remove_dir(&log.path).unwrap();
        fs::write(&log.path, vec![b' '; LIMIT as usize]).unwrap();
        fs::create_dir_all(log.older().join("in the way")).unwrap();
        log.write(Info, Profiles, None, "Lost.");
        assert_eq!(fs::metadata(&log.path).unwrap().len(), LIMIT);
    }

    #[test]
    fn a_library_that_is_in_use_does_not_hold_up_the_log() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("local.db");
        let store = crate::Store::open(&db).unwrap();
        let _files = crate::library::lock(&store.1).unwrap();
        let other = rusqlite::Connection::open(&db).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        // Both would make a library operation wait for seconds.
        let log = Log::new(dir.path(), None);
        let start = std::time::Instant::now();
        for _ in 0..50 {
            log.write(Info, Library, None, "Still here.");
        }
        assert_eq!(messages(&log, LogQuery::default()).len(), 50);
        assert!(start.elapsed().as_millis() < 1500);
    }
}
