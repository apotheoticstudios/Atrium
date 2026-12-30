//! Which files changed in the folders of Skyrim, its settings and its tools since Atrium last looked.
//!
//! - A look lists each folder and compares that with the last list. Files are only read where a list
//!   cannot tell whether their contents changed.
//! - What Atrium changed itself is in the record already, and does not count.
//! - Settings files that no mod supplies are kept as text, to show later which lines changed.
//! - A folder that is missing or cannot be read keeps its last list. An unplugged drive is no change.
//! - Atrium's own staging and unfinished files are never in a list.
use crate::{
    events::{from_hex, now, today, Events, FileChange, Happened},
    journal::STAGE,
    launcher::is_regular,
    logs,
    path_key::fold,
    preview,
};
use atrium_scan::{Entry, Kind, Listing, Numbers};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    num::{NonZeroI64, NonZeroU128},
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

/// The largest settings file that is kept as text, and how many files in one folder.
const TEXT: u64 = 256 << 10;
const MOST_TEXTS: usize = 5000;

/// A folder to watch. Its name is the first part of all paths in it, or empty for the game itself.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub(crate) struct Folder {
    pub name: String,
    pub path: PathBuf,
}
impl Folder {
    /// Whether a path of the record is in here, unless this is the folder of the game.
    pub fn holds(&self, path: &str) -> bool {
        let name = &self.name;
        !name.is_empty()
            && path
                .strip_prefix(name.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    }
    pub fn file(&self, path: &str) -> String {
        match self.name.as_str() {
            "" => path.to_owned(),
            name => format!("{name}/{path}"),
        }
    }
}

/// How a list is saved.
#[derive(Deserialize, Serialize)]
struct Saved {
    drive: u64,
    numbers: u8,
    change_times: bool,
    folders: BTreeMap<String, Vec<(String, u64, i64, i64, u128, bool)>>,
    gaps: Vec<String>,
    /// The digests of all settings files by their path.
    settings: Settings,
}
impl Saved {
    fn new(list: &Listing, settings: Settings) -> Self {
        let files = |files: &Vec<Entry>| {
            let file = |file: &Entry| {
                (
                    file.name.to_string(),
                    file.size,
                    file.written,
                    file.changed.map_or(0, NonZeroI64::get),
                    file.number.map_or(0, NonZeroU128::get),
                    file.link,
                )
            };
            files.iter().map(file).collect()
        };
        let folders = list.folders.iter();
        Self {
            drive: list.drive,
            numbers: match list.numbers {
                Numbers::None => 0,
                Numbers::Bits64 => 64,
                Numbers::Bits128 => 128,
            },
            change_times: list.change_times,
            folders: folders
                .map(|(name, list)| (name.clone(), files(list)))
                .collect(),
            gaps: list.gaps.iter().map(|gap| gap.path.clone()).collect(),
            settings,
        }
    }
}
impl From<Saved> for Listing {
    fn from(list: Saved) -> Self {
        let folders = list.folders.into_iter().map(|(name, files)| {
            let file =
                |(name, size, written, changed, number, link): (String, _, _, _, _, _)| Entry {
                    name: name.into(),
                    size,
                    written,
                    changed: NonZeroI64::new(changed),
                    number: NonZeroU128::new(number),
                    link,
                };
            (name, files.into_iter().map(file).collect())
        });
        let gap = |path| atrium_scan::Gap { path, error: None };
        Self {
            drive: list.drive,
            numbers: match list.numbers {
                64 => Numbers::Bits64,
                128 => Numbers::Bits128,
                _ => Numbers::None,
            },
            change_times: list.change_times,
            folders: folders.collect(),
            gaps: list.gaps.into_iter().map(gap).collect(),
        }
    }
}

/// Whether a file or folder is one that Atrium itself needs for a while.
fn is_ours(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with(STAGE))
}

/// Adds to the record what the folder holds now, and returns what changed since the last look.
/// Two looks at the same time would both find the same changes, so the caller holds `LOOKING`.
/// `owned` has the digest and the mod of files that a deployment put there, by the key of their path.
pub(crate) fn look(
    events: &Events,
    folder: &Folder,
    owned: &HashMap<String, (String, Option<String>)>,
) -> Vec<FileChange> {
    let (started, list) = loop {
        // Reading files can take minutes. Whatever Atrium does from here on is not in this list.
        let started = now();
        let list = atrium_scan::list(&folder.path, |_| false, |_| true);
        // Nobody waits for the look after a tool, so a deployment can go on beside it. The files
        // are not as they will stay before that is done.
        if !folder.name.is_empty() || !is_deploying(events, started) {
            break (started, list);
        }
        thread::sleep(Duration::from_millis(100));
    };
    let mut new = match list {
        Ok(list) => list,
        Err(failure) => {
            // Not everybody has every folder.
            if folder.path.exists() {
                logs::error(format!("{}: {}", folder.path.display(), failure.message));
            } else if load(events, &folder.path).is_none() {
                // All that is there later will be new.
                save(
                    events,
                    folder,
                    &Listing::default(),
                    Settings::new(),
                    started,
                );
            }
            return Vec::new();
        }
    };
    for gap in new.gaps.iter().filter(|gap| gap.error.is_some()) {
        let error = gap.error.as_deref().unwrap_or_default();
        logs::error(format!("Looking at {}: {error}", folder.file(&gap.path)));
    }
    new.folders.retain(|name, _| !is_ours(name));
    for files in new.folders.values_mut() {
        files.retain(|file| !is_ours(&file.name));
    }
    let keep = || {
        let settings = keep_texts(events, folder, &new, owned);
        save(events, folder, &new, settings, started)
    };
    // Atrium once listed its own files too. Such a list is from the middle of a deployment, which
    // was undone since, so nothing can be compared with it.
    let halfway = |list: &Listing| {
        let mut folders = list.folders.iter();
        folders.any(|(name, files)| is_ours(name) || files.iter().any(|file| is_ours(&file.name)))
    };
    let (old, settings, taken) = match load(events, &folder.path) {
        Some((old, settings, taken))
            if !halfway(&old) && (old.drive == new.drive || old.folders.is_empty()) =>
        {
            (old, settings, taken)
        }
        _ => {
            keep();
            return Vec::new();
        }
    };

    let own = own_work(events, taken);
    let changes = atrium_scan::changes(&old, &new);
    let changes = changes.list.into_iter().filter_map(|change| {
        let path = folder.file(&change.path);
        let key = fold(&path);
        let was_owned = owned.get(&key);
        let kind = match &change.kind {
            Kind::Added => Happened::Added,
            Kind::Removed => Happened::Removed,
            Kind::Changed(_) => Happened::Changed,
            Kind::Moved { .. } => Happened::Moved,
            Kind::Unknown => return None,
        };
        let known = |entry: &Entry| {
            let (number, changed) = (entry.number?.get(), entry.changed?.get());
            preview::recalled(old.drive, number, entry.size, changed)
        };
        let after = change.after.filter(|file| !file.link && !is_large(&path));
        let after = after.and_then(|_| preview::digest(&folder.path.join(&change.path)));
        let read = settings.get(&change.path).cloned();
        let read = read.or_else(|| known(change.before?));
        // A virus scanner or a backup only touches a file. That is no change.
        let differs = |a: &Entry, b: &Entry| a.size != b.size || a.written != b.written;
        let differs = change
            .before
            .zip(change.after)
            .is_none_or(|(a, b)| differs(a, b));
        if kind == Happened::Changed
            && (read.is_some() && read == after || !differs && read.is_none())
        {
            return None;
        }
        let before = match kind {
            Happened::Added => None,
            Happened::Moved => after.clone(),
            _ => read
                .or_else(|| last_known(events, &path))
                .or_else(|| was_owned.map(|(digest, _)| digest.clone())),
        };
        // The last thing that Atrium did to a file explains it if the file still is like that.
        if own.get(&key).is_some_and(|own| *own == after) {
            return None;
        }
        Some(FileChange {
            kind,
            before,
            after,
            bytes: change.after.map(|file| file.size),
            written: change.after.map(|file| since_1970(file.written)),
            source: was_owned.and_then(|(_, label)| label.clone()),
            from: match change.kind {
                Kind::Moved { from } => Some(folder.file(&from)),
                _ => None,
            },
            path,
        })
    });
    let changes = changes.collect();
    keep();
    preview::remember(events);
    changes
}
/// Whether a deployment goes on, or did since this time.
fn is_deploying(events: &Events, since: i64) -> bool {
    let sql = "SELECT EXISTS(SELECT 1 FROM events WHERE kind IN ('deploy','purge','recover')
               AND (outcome IS NULL OR ended>=?1))";
    let found = events.write(|db| db.query_row(sql, [since], |r| r.get(0)));
    found.unwrap_or(false)
}
/// What the record says that a file last held.
fn last_known(events: &Events, path: &str) -> Option<String> {
    let found = events.write(|db| {
        let mut find = db.prepare_cached(
            "SELECT lower(hex(a.digest)) FROM file_changes c JOIN contents a ON a.id=c.after_id
             WHERE c.path_id=(SELECT id FROM names WHERE name=?1) ORDER BY c.event_id DESC LIMIT 1",
        )?;
        find.query_row([path], |r| r.get(0)).optional()
    });
    found.flatten()
}
/// Saved games change all the time, and nobody compares what is in them.
fn is_large(path: &str) -> bool {
    let end = path.rsplit('.').next().unwrap_or_default();
    ["ess", "skse", "bak", "tmp"]
        .iter()
        .any(|kind| end.eq_ignore_ascii_case(kind))
}
/// Turns steps of 100 nanoseconds since 1601 into milliseconds since 1970.
pub(super) fn since_1970(ticks: i64) -> i64 {
    ticks / 10_000 - 11_644_473_600_000
}

/// What Atrium itself left in each file since this time, by the key of its path.
fn own_work(events: &Events, since: i64) -> HashMap<String, Option<String>> {
    let found = events.write(|db| {
        let mut find = db.prepare(
            "SELECT p.name,lower(hex(a.digest)) FROM events e
             JOIN file_changes c ON c.event_id=e.id JOIN names p ON p.id=c.path_id
             LEFT JOIN contents a ON a.id=c.after_id
             WHERE COALESCE(e.ended,?2)>=?1 AND e.kind NOT IN ('game','tool','outside')
             ORDER BY e.id",
        )?;
        let files = find.query_map([since, i64::MAX], |r| {
            let digest: Option<String> = r.get(1)?;
            let digest = digest.filter(|digest| !digest.is_empty());
            Ok((fold(&r.get::<_, String>(0)?), digest))
        })?;
        files.collect()
    });
    found.unwrap_or_default()
}

type Settings = BTreeMap<String, String>;
fn load(events: &Events, folder: &Path) -> Option<(Listing, Settings, i64)> {
    let saved = events.write(|db| {
        let sql = "SELECT files,taken FROM listings WHERE folder=?1";
        let row = db.query_row(sql, [folder.to_string_lossy()], |r| {
            Ok((r.get::<_, Vec<u8>>(0)?, r.get(1)?))
        });
        row.optional()
    });
    let (files, taken) = saved.flatten()?;
    let files = BufReader::new(ZlibDecoder::new(&files[..]));
    let mut saved: Saved = serde_json::from_reader(files).ok()?;
    let settings = std::mem::take(&mut saved.settings);
    Some((saved.into(), settings, taken))
}
fn save(events: &Events, folder: &Folder, list: &Listing, settings: Settings, taken: i64) {
    let mut out = BufWriter::new(ZlibEncoder::new(Vec::new(), Compression::fast()));
    let written = serde_json::to_writer(&mut out, &Saved::new(list, settings)).map_err(Into::into);
    let files = written
        .and_then(|()| out.into_inner().map_err(|error| error.into_error()))
        .and_then(ZlibEncoder::finish);
    let files = match files {
        Ok(files) => files,
        Err(error) => return logs::error(format!("List of files: {error}")),
    };
    events.write(|db| {
        let sql = "INSERT OR REPLACE INTO listings VALUES(?1,?2,?3)";
        db.execute(sql, params![folder.path.to_string_lossy(), taken, files])
    });
}

/// Whether a file holds settings that a player may want to compare.
fn is_settings(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let end = path.rsplit('.').next().unwrap_or_default();
    let in_data = |path: &str| match path.strip_prefix("data/") {
        Some(rest) => {
            !rest.contains('/')
                || rest.starts_with("skse/plugins/")
                || rest.starts_with("mcm/settings/")
        }
        None => true,
    };
    let is_list = ["plugins.txt", "loadorder.txt", "skyrim.ccc"]
        .iter()
        .any(|name| path.ends_with(name));
    is_list || (matches!(end, "ini" | "toml" | "json") && in_data(&path))
}
/// Those that a mod supplies are in the library. Returns the digests of all.
fn keep_texts(
    events: &Events,
    folder: &Folder,
    list: &Listing,
    owned: &HashMap<String, (String, Option<String>)>,
) -> Settings {
    let files = list
        .files()
        .filter(|(path, file)| !file.link && file.size <= TEXT && is_settings(&folder.file(path)));
    let (mut texts, mut digests) = (Vec::new(), Settings::new());
    for (path, _) in files.take(MOST_TEXTS) {
        let file = folder.path.join(&path);
        let Some(digest) = preview::digest(&file) else {
            continue;
        };
        let owned = owned.get(&fold(&folder.file(&path)));
        if owned.is_none_or(|(known, _)| *known != digest) {
            texts.push((file, digest.clone()));
        }
        digests.insert(path, digest);
    }
    events.write(|db| {
        let known: HashSet<Vec<u8>> = {
            let mut find = db.prepare("SELECT digest FROM texts")?;
            let known = find.query_map([], |r| r.get(0))?;
            known.collect::<rusqlite::Result<_>>()?
        };
        let tx = db.transaction()?;
        for (file, digest) in texts {
            let digest = from_hex(&digest).unwrap_or_default();
            if known.contains(&digest) {
                let sql = "UPDATE texts SET seen=?2 WHERE digest=?1 AND seen<?2-30";
                tx.prepare_cached(sql)?.execute(params![digest, today()])?;
            } else if let Some(text) = read(&file, TEXT) {
                tx.prepare_cached("INSERT OR IGNORE INTO texts VALUES(?1,?2,?3)")?
                    .execute(params![digest, pack(&text), today()])?;
            }
        }
        tx.commit()
    });
    digests
}

/// The contents of a regular file that is not larger than this.
pub(crate) fn read(path: &Path, most: u64) -> Option<Vec<u8>> {
    if !is_regular(path) {
        return None;
    }
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(most + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}
pub(crate) fn pack(bytes: &[u8]) -> Vec<u8> {
    let mut out = ZlibEncoder::new(Vec::new(), Compression::default());
    let written = out.write_all(bytes);
    written.and_then(|()| out.finish()).unwrap_or_default()
}
pub(crate) fn unpack(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut text = Vec::new();
    ZlibDecoder::new(bytes).read_to_end(&mut text).ok()?;
    Some(text)
}

/// The text that had this digest, if Atrium still has it.
pub(crate) fn text(events: &Events, library: &Path, digest: &str) -> Option<String> {
    let raw = from_hex(digest).filter(|raw| raw.len() == 32)?;
    let kept = events.write(|db| {
        let sql = "SELECT text FROM texts WHERE digest=?1";
        db.query_row(sql, [raw], |r| r.get::<_, Vec<u8>>(0))
            .optional()
    });
    let digest = digest.to_ascii_lowercase();
    let in_library = |folder: &str| read(&library.join(folder).join(&digest), TEXT);
    let bytes = kept.flatten().and_then(|text| unpack(&text));
    let bytes = bytes
        .or_else(|| in_library("blobs"))
        .or_else(|| in_library("backups"))?;
    // Skyrim's own launcher writes UTF-16 on some PCs.
    Some(match bytes.strip_prefix(b"\xFF\xFE") {
        Some(wide) => {
            let units = wide
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]));
            char::decode_utf16(units)
                .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                .collect()
        }
        None => crate::plugins::decode(&bytes),
    })
}
