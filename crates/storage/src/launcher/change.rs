//! Puts the files of another version of Skyrim into its folder, and takes them out again.
//!
//! The console of Steam downloaded them before. `change_version` works in this order:
//! 1. Compare them with the files of the game, and leave out those that are the same. Files that
//!    only the game has stay where they are.
//! 2. Link or copy the others into `new` of a folder next to the game, on the same drive.
//! 3. Write down all of them. Then, for each one, move the old file into `old` and the new one
//!    into its place. A move is a single rename that never replaces anything.
//! 4. Move the list of Creations away and have Steam update the game only when it starts it.
//! 5. Write down that everything is in place, and delete the download. If that fails, the next
//!    start of Atrium tries it again.
//!
//! What is in `old` and `new` shows how far each file got, so `undo` needs nothing else. It is the
//! same after an error, after Atrium was killed, and when the user wants the old version back. So
//! a stop at any moment ends in one of the two versions, as long as nothing starts Skyrim before.
#[cfg(test)]
mod tests;

use super::{
    compat::Fit,
    install::{self, Installation},
    small_text,
    steam::{self, Arrival, Part, Release, Updates, DOWNLOADS},
    INVALID_VERSION,
};
use crate::{
    deployment::{free, on_one_drive},
    journal::{
        self, checkpoint, create_folder, exists, fault, hand_over, linked, move_new, peek, place,
        remove_file, retry, sync_folder, written, Written,
    },
    library, logs,
    path_key::{check_path, plain_path},
    place::walk,
    preview::real_directory,
    priority,
    runs::Places,
    unpack::{announce, report, Report},
    Failure, Inspect, Progress, Result, Store, Target,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const FORMAT: u32 = 1;
const RECORD: &str = "change.json";
const NEW: &str = "new";
const OLD: &str = "old";
/// The game writes the Creations into it that it knows. An older version can crash on that of a
/// newer one.
const CATALOGUE: &str = "ContentCatalog.txt";
const MOVING: &str = "Changing files";

const DISABLED: &str = "This version of Atrium does not change Skyrim itself yet";
const STOPPED: Failure = Failure::new(
    "VERSION_STOPPED",
    "The change to another version of Skyrim stopped in between. Put the old files back in Settings.",
);
const KEPT: Failure = Failure::new(
    "OLD_FILES",
    "The files of an older change are still there and do not fit any more. Delete them first.",
);
const DAMAGED: Failure = Failure::new(
    "VERSION_RECORD",
    "Atrium cannot read what it wrote about the last change of the version. Nothing was changed.",
);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    /// The game has all of its files. What is here can go.
    Idle,
    /// Every file may be in either place.
    Moving,
    /// The new version is complete.
    Done,
    /// Steam was asked for the newest version since, so what is in `old` does not fit any more.
    Outdated,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    format: u32,
    phase: Phase,
    from: String,
    to: String,
    files: Vec<Entry>,
    /// Folders that were missing before, outermost first.
    dirs: Vec<String>,
    /// How Steam updated the game before.
    updates: Option<Updates>,
    /// The folders of Steam that this version came from, until they are deleted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    downloads: Vec<PathBuf>,
}
/// Paths are relative to the game and use `/`.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    /// None if the old version did not have it.
    old: Option<Written>,
    new: Written,
}

/// What the page shows about the version.
#[derive(Debug, Serialize)]
pub struct VersionState {
    /// Such as 1.6.1170.
    pub version: Option<String>,
    pub choices: Vec<&'static str>,
    /// Why Atrium cannot change it.
    pub refusal: Option<String>,
    /// Steam runs right now.
    pub steam: bool,
    /// What Steam does with this copy. None if it does not know this one.
    pub update: Option<steam::Progress>,
    pub kept: Option<Kept>,
    /// The version that a change did not get to.
    pub stopped: Option<String>,
}
/// The files that the last change replaced.
#[derive(Debug, Serialize)]
pub struct Kept {
    pub from: String,
    pub bytes: u64,
    /// They still make the old version again.
    pub fits: bool,
    /// Files of the new version that something else changed since. No more than 20 of them.
    pub changed: Vec<String>,
}
/// How far the download of a version is.
#[derive(Debug, Serialize)]
pub struct Download {
    pub parts: Vec<Part>,
    /// Steam runs right now.
    pub steam: bool,
    /// The size of the whole version, if it is known. Steam gives its files their full size right
    /// away and takes the parts at the same time, so only a complete part says how far it is.
    pub bytes: Option<u64>,
    /// How much of the drive the replaced files take afterwards, at most.
    pub keeps: u64,
    /// How much the change needs on that drive besides, at most.
    pub needs: u64,
}

fn below(folder: &Path, relative: &str) -> PathBuf {
    let mut path = folder.to_owned();
    path.extend(relative.split('/'));
    path
}

fn number(version: &str) -> Vec<u32> {
    version
        .split('.')
        .map_while(|part| part.parse().ok())
        .collect()
}

/// The game, and the folder next to it with what a change replaced.
struct Shelf {
    game: PathBuf,
    folder: PathBuf,
}
impl Shelf {
    fn of(game: &Path) -> Option<Self> {
        let name = format!("{} (kept by Atrium)", game.file_name()?.to_str()?);
        Some(Self {
            folder: game.with_file_name(name),
            game: game.to_owned(),
        })
    }
    fn old(&self, relative: &str) -> PathBuf {
        below(&self.folder.join(OLD), relative)
    }
    fn new(&self, relative: &str) -> PathBuf {
        below(&self.folder.join(NEW), relative)
    }

    /// None if there is no record, or only one of something that is over.
    fn load(&self) -> Result<Option<Record>> {
        Ok(self.record()?.filter(|record| record.phase != Phase::Idle))
    }
    fn record(&self) -> Result<Option<Record>> {
        let path = self.folder.join(RECORD);
        if !exists(&path)? {
            return Ok(None);
        }
        // These paths are about to be moved, so trust none of them.
        let safe = |path: &str| check_path(path, false).is_some_and(|(same, _)| same == path);
        let text = small_text(&path).filter(|_| real_directory(&self.folder));
        let record: Option<Record> = text.and_then(|text| serde_json::from_str(&text).ok());
        let record = record.filter(|record| {
            let files = record.files.iter().map(|entry| &entry.path);
            record.format == FORMAT && files.chain(&record.dirs).all(|path| safe(path))
        });
        record.ok_or(DAMAGED).map(Some)
    }

    fn save(&self, record: &Record) -> Result<()> {
        let text = serde_json::to_string(record).map_err(|_| DAMAGED)?;
        let part = self.folder.join("change.part");
        let write = || {
            checkpoint("record")?;
            let mut file = File::create(&part)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            checkpoint("record")?;
            retry(|| fs::rename(&part, self.folder.join(RECORD)))?;
            sync_folder(&self.folder)
        };
        write().map_err(fault)
    }

    /// Deletes everything here. The record goes last, so that this can start again.
    fn clear(&self) -> Result<()> {
        if !exists(&self.folder)? {
            return Ok(());
        }
        if !real_directory(&self.folder) {
            return Err(linked());
        }
        for name in [NEW, OLD] {
            let folder = self.folder.join(name);
            if exists(&folder)? {
                checkpoint("clear").map_err(fault)?;
                fs::remove_dir_all(folder).map_err(fault)?;
            }
        }
        for name in [
            CATALOGUE,
            "carry.part",
            "change.part",
            journal::MARKER,
            RECORD,
        ] {
            let file = self.folder.join(name);
            if exists(&file)? {
                remove_file(&file).map_err(fault)?;
            }
        }
        // Somebody may have put something of their own here.
        journal::cleanup(self.folder.parent().unwrap_or(&self.folder), &self.name());
        Ok(())
    }
    fn name(&self) -> Vec<String> {
        let name = self.folder.file_name().unwrap_or_default();
        vec![name.to_string_lossy().into_owned()]
    }

    /// Moves every new file into its place, and the old one out of it before.
    fn place(&self, record: &Record, progress: &mut Report<'_>) -> Result<()> {
        for (entry, done) in record.files.iter().zip(0..) {
            announce(progress, MOVING, done, record.files.len() as u64);
            let place = place(&self.game, &entry.path)?;
            for dir in &place.absent {
                create_folder(&below(&self.game, dir)).map_err(fault)?;
            }
            if entry.old.is_some() {
                let old = self.old(&entry.path);
                fs::create_dir_all(old.parent().unwrap_or(&old))?;
                move_new(&place.path, &old).map_err(fault)?;
            }
            move_new(&self.new(&entry.path), &place.path).map_err(fault)?;
        }
        Ok(())
    }

    /// Brings the old version back from any state between the two, and can start again after a
    /// stop. The new files end up in `new`, which `clear` deletes.
    fn undo(
        &self,
        record: &mut Record,
        catalogue: Option<&Path>,
        progress: &mut Report<'_>,
    ) -> Result<()> {
        if record.phase != Phase::Moving {
            record.phase = Phase::Moving;
            self.save(record)?;
        }
        for (entry, done) in record.files.iter().zip(0..) {
            announce(progress, MOVING, done, record.files.len() as u64);
            let (old, new) = (self.old(&entry.path), self.new(&entry.path));
            let waits = exists(&old)?;
            // The old file never left, or the new one never came.
            let settled = match entry.old {
                Some(_) => !waits,
                None => exists(&new)?,
            };
            if settled {
                continue;
            }
            let place = place(&self.game, &entry.path)?;
            if exists(&place.path)? {
                if exists(&new)? {
                    return Err(Failure::new(
                        "VERSION_REVIEW",
                        "Something else put this file into the folder of Skyrim in the meantime. Move it away, then try again.",
                    )
                    .about(&entry.path));
                }
                fs::create_dir_all(new.parent().unwrap_or(&new))?;
                move_new(&place.path, &new).map_err(fault)?;
            }
            if waits {
                for dir in &place.absent {
                    create_folder(&below(&self.game, dir)).map_err(fault)?;
                }
                move_new(&old, &place.path).map_err(fault)?;
            }
        }
        let kept = self.folder.join(CATALOGUE);
        if let Some(path) = catalogue.filter(|_| kept.exists()) {
            carry(&kept, path)?;
        }
        if let (Some(updates), Some(manifest)) = (&record.updates, steam::manifest(&self.game)) {
            steam::set_updates(&manifest, updates)?;
        }
        journal::cleanup(&self.game, &record.dirs);
        sync_folder(&self.game).map_err(fault)?;
        record.phase = Phase::Idle;
        self.save(record)
    }

    /// Deletes the download of a complete change, unless Steam put something new there since. Its
    /// files can be the ones of the game under a second name, so Steam must never write to them.
    fn clear_download(&self, record: &mut Record) -> Result<()> {
        let complete = matches!(record.phase, Phase::Done | Phase::Outdated);
        if !complete || record.downloads.is_empty() {
            return Ok(());
        }
        let done = written(&self.folder.join(RECORD)).map(|(_, time)| time);
        for folder in &record.downloads {
            let ours = folder.parent().is_some_and(|up| up.ends_with(DOWNLOADS));
            if !ours || !real_directory(folder) {
                continue;
            }
            let unknown = || fault(io::Error::other("the download changes right now"));
            if Some(steam::touched(folder).ok_or_else(unknown)?) <= done {
                checkpoint("clear").map_err(fault)?;
                retry(|| fs::remove_dir_all(folder)).map_err(fault)?;
            }
        }
        record.downloads.clear();
        self.save(record)
    }

    /// Whether the kept files are all as they were.
    fn check(&self, record: &Record) -> Result<()> {
        let mut files = record.files.iter();
        let bad = files.find(|entry| {
            let kept = written(&self.old(&entry.path));
            entry.old.is_some() && kept != entry.old
        });
        match bad {
            None => Ok(()),
            Some(entry) => Err(Failure::new(
                "OLD_FILES_CHANGED",
                "A file that Atrium kept of the old version is missing or changed, so it cannot come back. Nothing was changed.",
            )
            .about(&entry.path)),
        }
    }
}

/// Moves a small file, also to another drive. A stop leaves at least one whole copy.
fn carry(from: &Path, to: &Path) -> Result<()> {
    let folder = to.parent().unwrap_or(to);
    fs::create_dir_all(folder)?;
    let part = folder.join("carry.part");
    let copy = || {
        checkpoint("carry")?;
        fs::write(&part, fs::read(from)?)?;
        File::options().write(true).open(&part)?.sync_all()?;
        checkpoint("carry")?;
        retry(|| fs::rename(&part, to))
    };
    copy().map_err(fault)?;
    remove_file(from).map_err(fault)
}

/// A file of the new version that the game does not have like this.
struct Incoming {
    path: String,
    from: PathBuf,
    bytes: u64,
    replaces: bool,
}

/// Compares the download with the game. Also returns the folders that the game lacks.
fn compare(
    game: &Path,
    parts: &[Part],
    progress: &mut Report<'_>,
) -> Result<(Vec<Incoming>, Vec<String>)> {
    let incomplete = |path: &dyn std::fmt::Display| {
        Failure::new(
            "DOWNLOAD_INCOMPLETE",
            "The download from Steam is not complete. Delete the folder app_489830 in steamapps\\content of Steam, then download again.",
        )
        .about(path)
    };
    let mut files = BTreeMap::new();
    for part in parts {
        let folder = &part.folder;
        let (_, found) = walk(folder).map_err(|_| incomplete(&folder.display()))?;
        if found.is_empty() {
            return Err(incomplete(&folder.display()));
        }
        for (path, bytes) in found {
            let safe = path.to_str().and_then(|path| check_path(path, false));
            let (name, key) = safe.ok_or_else(|| incomplete(&path.display()))?;
            files.insert(key, (name, folder.join(path), bytes));
        }
    }
    if !files.contains_key("skyrimse.exe") {
        return Err(incomplete(&install::GAME));
    }

    let total = files.values().map(|(.., bytes)| bytes).sum();
    let (mut done, mut incoming, mut dirs) = (0, Vec::new(), Vec::new());
    for (path, from, bytes) in files.into_values() {
        report(progress, "Comparing files", done, total)?;
        let place = place(game, &path)?;
        let found = peek(&place.path).map_err(fault)?;
        match &found {
            Some(meta) if journal::is_link(meta) => return Err(linked().about(&path)),
            Some(meta) if !meta.is_file() => {
                return Err(Failure::new(
                    "TARGET_NOT_FILE",
                    "Skyrim has a folder where the other version has a file.",
                )
                .about(&path))
            }
            Some(meta) => {
                if meta.len() == bytes && is_same(&from, &place.path, done, total, progress)? {
                    done += bytes;
                    continue;
                }
                #[cfg(windows)]
                journal::can_move(&place.path).map_err(|error| fault(error).about(&path))?;
            }
            None => (),
        }
        for dir in &place.absent {
            if !dirs.contains(dir) {
                dirs.push(dir.clone());
            }
        }
        done += bytes;
        incoming.push(Incoming {
            path,
            from,
            bytes,
            replaces: found.is_some(),
        });
    }
    Ok((incoming, dirs))
}
fn is_same(a: &Path, b: &Path, done: u64, total: u64, progress: &mut Report<'_>) -> Result<bool> {
    const CHUNK: usize = 1 << 20;
    let mut files = [File::open(a)?, File::open(b)?];
    let mut read = 0;
    loop {
        report(progress, "Comparing files", done + read, total)?;
        let mut chunks = [Vec::with_capacity(CHUNK), Vec::with_capacity(CHUNK)];
        for (file, chunk) in files.iter_mut().zip(&mut chunks) {
            file.take(CHUNK as u64).read_to_end(chunk)?;
        }
        if chunks[0] != chunks[1] {
            return Ok(false);
        }
        if chunks[0].is_empty() {
            return Ok(true);
        }
        read += chunks[0].len() as u64;
    }
}

/// Fails before a long copy instead of after it.
fn check_space(free: Option<u64>, needed: u64) -> Result<()> {
    let Some(lacks) = free.and_then(|free| needed.checked_sub(free)) else {
        return Ok(());
    };
    if lacks == 0 {
        return Ok(());
    }
    let size = lacks.div_ceil(1 << 30);
    let message = format!(
        "This needs {size} GB more on the drive of Skyrim. Make some space, then try again."
    );
    Err(Failure {
        code: "NO_SPACE",
        message: message.into(),
    })
}

/// Fills `new`. A link takes no space and leaves the download as it is.
fn stage(shelf: &Shelf, files: &[Incoming], one_drive: bool, f: &mut Report<'_>) -> Result<()> {
    let total = files.iter().map(|file| file.bytes).sum();
    let mut done = 0;
    let mut buffer = vec![0; 1 << 20];
    for file in files {
        report(f, "Copying files", done, total)?;
        let to = shelf.new(&file.path);
        fs::create_dir_all(to.parent().unwrap_or(&to))?;
        let link = || checkpoint("link").and_then(|()| fs::hard_link(&file.from, &to));
        // Not every kind of drive has links.
        if one_drive && link().is_ok() {
            done += file.bytes;
            continue;
        }
        checkpoint("copy").map_err(fault)?;
        let mut input = File::open(&file.from)?;
        let mut output = File::create_new(&to).map_err(fault)?;
        let mut copied = 0;
        loop {
            report(f, "Copying files", done + copied, total)?;
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            output.write_all(&buffer[..n]).map_err(fault)?;
            copied += n as u64;
        }
        hand_over(&output).map_err(fault)?;
        if copied != file.bytes {
            return Err(Failure::new(
                "DOWNLOAD_CHANGED",
                "The download from Steam changed while it was copied. Try again.",
            )
            .about(&file.path));
        }
        done += file.bytes;
    }
    sync_folder(&shelf.folder).map_err(fault)
}

/// Whether the version of the game in this folder is neither the old nor the new one.
pub(crate) fn stopped(game: &Path) -> Option<Failure> {
    let record = Shelf::of(game)?.load().transpose()?;
    match record {
        Ok(record) if record.phase == Phase::Moving => Some(STOPPED),
        _ => None,
    }
}

/// Why Atrium cannot change the version of this Skyrim, wherever it runs.
fn refusal(game: &Installation) -> Option<String> {
    let has = |name| install::regular(&Path::new(&game.folder).join(name));
    let from = match game.source.as_str() {
        "demo" => return Some("The demo folder has no version to change".into()),
        _ if !game.valid => return Some("Choose the folder of Skyrim first".into()),
        "gog" => "is from GOG",
        "epic" => "is from Epic",
        _ if has("steam_api64.dll") => {
            let allowed = cfg!(any(test, feature = "game-folder"));
            return (!allowed).then(|| DISABLED.into());
        }
        _ if has("Galaxy64.dll") => "is from GOG",
        _ if has("EOSSDK-Win64-Shipping.dll") => "is from Epic",
        _ => "is from somewhere else",
    };
    Some(format!(
        "Only Skyrim from Steam can change its version. This one {from}"
    ))
}

fn changeable(game: &Installation) -> Result<()> {
    match refusal(game) {
        None => Ok(()),
        Some(message) => Err(Failure {
            code: "VERSION_FIXED",
            message: message.into(),
        }),
    }
}

fn told(what: String) {
    logs::write(logs::Level::Info, logs::Source::Atrium, what);
}

fn short(game: &Installation) -> Option<String> {
    let parts: Vec<_> = game.runtime.as_ref()?.split('.').take(3).collect();
    Some(parts.join("."))
}

fn release(version: &str) -> Result<&'static Release> {
    let mut all = steam::RELEASES.iter();
    all.find(|release| release.version == version)
        .ok_or(INVALID_VERSION)
}

/// Where the game keeps its list of Creations.
fn catalogue(places: &Places) -> Option<PathBuf> {
    let local = places.local.as_ref()?;
    Some(local.join("Skyrim Special Edition").join(CATALOGUE))
}

impl Store {
    /// Never changes anything.
    pub fn version_state(&mut self, places: &Places) -> Result<VersionState> {
        let game = self.selected_game()?.ok_or(install::INVALID)?;
        let folder = Path::new(&game.folder);
        let shelf = Shelf::of(folder).ok_or(install::INVALID)?;
        let record = shelf.load()?;
        let stopped = record
            .as_ref()
            .filter(|record| record.phase == Phase::Moving);
        let version = short(&game);
        let deployed = self.deployment_state()?;
        // Files of mods are in the place of those of the game then.
        let deployed = deployed.game && (deployed.deployed.is_some() || deployed.managed > 0);
        let kept = record
            .as_ref()
            .filter(|record| record.phase != Phase::Moving);
        let kept = kept.map(|record| {
            let old = record.files.iter().filter_map(|entry| entry.old);
            let changed = record.files.iter().filter(|entry| {
                !deployed && written(&below(folder, &entry.path)) != Some(entry.new)
            });
            Kept {
                from: record.from.clone(),
                bytes: old.map(|(bytes, _)| bytes).sum(),
                fits: record.phase == Phase::Done && version.as_ref() == Some(&record.to),
                changed: changed.take(20).map(|entry| entry.path.clone()).collect(),
            }
        });
        Ok(VersionState {
            refusal: refusal(&game).filter(|_| stopped.is_none()),
            choices: steam::RELEASES.iter().map(|r| r.version).collect(),
            steam: steam::running(&places.steam).is_some(),
            update: steam::manifest(folder).and_then(|path| steam::progress(&path)),
            stopped: stopped.map(|record| record.to.clone()),
            kept,
            version,
        })
    }

    /// The mods of a profile that would not work with a version of Skyrim.
    pub fn check_version(&mut self, target: Target, version: &str) -> Result<Fit> {
        let game = self.selected_game()?.ok_or(install::INVALID)?;
        let game = Installation {
            runtime: Some(version.to_owned()),
            ..game
        };
        let id = target.id.clone();
        let draft = None;
        let report = self.inspect(Inspect { target, draft }, None)?;
        let analysis = report.analysis.ok_or(priority::CIRCLE)?;
        let plugins = self.load_order(&id, &analysis)?;
        self.misfits(&game, &plugins, &analysis)
            .ok_or(INVALID_VERSION)
    }

    pub fn version_download(&mut self, version: &str, places: &Places) -> Result<Download> {
        let game = self.selected_game()?.ok_or(install::INVALID)?;
        let game = Path::new(&game.folder);
        let running = steam::running(&places.steam);
        let since = running.map(|(_, since)| since);
        let release = release(version)?;
        let parts = steam::parts(&self.0, &places.steam, since, release);
        let (mut keeps, mut needs) = (0, 0);
        for part in parts.iter().filter(|part| part.state == Arrival::Done) {
            let copies = !on_one_drive(&part.folder, game)?;
            for (path, bytes) in walk(&part.folder)?.1 {
                keeps += written(&game.join(path)).map_or(0, |(bytes, _)| bytes);
                needs += if copies { bytes } else { 0 };
            }
        }
        Ok(Download {
            parts,
            steam: since.is_some(),
            bytes: release.bytes,
            keeps,
            needs,
        })
    }

    /// Has Steam download the parts of a version that are not there yet. `order` asks it for one.
    pub fn download_version(
        &mut self,
        version: &str,
        places: &Places,
        mut order: impl FnMut(&Path, &Part) -> io::Result<()>,
    ) -> Result<()> {
        let game = self.selected_game()?.ok_or(install::INVALID)?;
        changeable(&game)?;
        let release = release(version)?;
        let shelf = Shelf::of(Path::new(&game.folder)).ok_or(install::INVALID)?;
        let left = shelf.load()?.filter(|old| !old.downloads.is_empty());
        if let Some(mut record) = left {
            let _guard = library::lock(&self.1)?;
            shelf.clear_download(&mut record)?;
        }
        let (program, since) = steam::running(&places.steam)
            .ok_or(Failure::new("STEAM_CLOSED", "Steam has to be open first"))?;
        for part in steam::parts(&self.0, &places.steam, Some(since), release) {
            if part.state == Arrival::Waiting {
                order(&program, &part)?;
            }
        }
        Ok(())
    }

    /// Everything that has to be true before a file of the game may change.
    fn ready(&mut self, places: &Places) -> Result<(Installation, Shelf)> {
        let game = self.selected_game()?.ok_or(install::INVALID)?;
        let folder = Path::new(&game.folder).to_owned();
        let shelf = Shelf::of(&folder).ok_or(install::INVALID)?;
        // Files can be missing in between, and then it no longer looks like Skyrim.
        if stopped(&folder).is_none() {
            changeable(&game)?;
        }
        let state = self.deployment_state()?;
        if state.game && state.recovery.is_some() {
            return Err(Failure::new(
                "RECOVERY_REQUIRED",
                "A deployment was interrupted. Recover it first.",
            ));
        }
        if state.game && (state.deployed.is_some() || state.managed > 0) {
            return Err(Failure::new(
                "TARGET_IN_USE",
                "Mods are still in this folder. Purge them first.",
            ));
        }
        let mut programs = [install::GAME, install::SKSE, "SkyrimSELauncher.exe"].into_iter();
        if !self.open_runs()?.is_empty()
            || programs.any(|name| atrium_run::running(&folder.join(name)))
        {
            return Err(Failure::new(
                "PROGRAM_RUNNING",
                "Skyrim or a tool that Atrium started is still running. Close it, then try again.",
            ));
        }
        if steam::running(&places.steam).is_some() {
            return Err(Failure::new(
                "STEAM_RUNNING",
                "Steam has to be closed first",
            ));
        }
        Ok((game, shelf))
    }

    /// Answering false to `progress` stops this until the first file moves.
    pub fn change_version(
        &mut self,
        version: &str,
        places: &Places,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let release = release(version)?;
        let (game, shelf) = self.ready(places)?;
        if let Some(failure) = stopped(&shelf.game) {
            return Err(failure);
        }
        let list = catalogue(places);
        let manifest = steam::manifest(&shelf.game);
        let steam_works = manifest.as_deref().and_then(steam::progress);
        if steam_works.is_some_and(|update| !update.idle && update.total > update.done) {
            return Err(Failure::new(
                "STEAM_BUSY",
                "Steam has not finished its last update of Skyrim. Let it do that first.",
            ));
        }
        let parts = steam::parts(&self.0, &places.steam, None, release);
        if parts.iter().any(|part| part.state != Arrival::Done) {
            return Err(Failure::new(
                "NOT_DOWNLOADED",
                "Steam has not downloaded all three parts yet.",
            ));
        }
        let program = parts.iter().map(|part| part.folder.join(install::GAME));
        let mut program = program.filter_map(|path| File::open(path).ok());
        let is = program.find_map(|mut file| super::version::runtime(&mut file));
        if !is.is_some_and(|is| number(&is).get(..3) == Some(&number(version)[..])) {
            return Err(Failure::new(
                "WRONG_DOWNLOAD",
                "The SkyrimSE.exe that Steam downloaded has another version. Delete the folder app_489830 in steamapps\\content of Steam, then download again.",
            ));
        }

        if let Some(mut record) = shelf.load()? {
            // The files of the first version are the ones to keep, so begin with that one.
            self.check_back(&record, false, places)?;
            shelf.check(&record)?;
            shelf.undo(&mut record, list.as_deref(), &mut progress)?;
        }
        // What an earlier change left.
        shelf.clear()?;
        if exists(&shelf.folder)? {
            return Err(Failure::new(
                "FOLDER_TAKEN",
                "Atrium keeps the old files in this folder, which has something else in it. Move that away, then try again.",
            )
            .about(plain_path(&shelf.folder.to_string_lossy())));
        }
        let from = short(&install::inspect(&shelf.game, &game.source)).ok_or(Failure::new(
            "NO_VERSION",
            "Atrium cannot read the version of Skyrim.",
        ))?;
        let (files, dirs) = compare(&shelf.game, &parts, &mut progress)?;
        let one_drive = parts
            .iter()
            .map(|part| on_one_drive(&part.folder, &shelf.game));
        let one_drive = one_drive.collect::<Result<Vec<_>>>()?;
        let one_drive = one_drive.into_iter().all(|same| same);
        if !one_drive {
            let needed = files.iter().map(|file| file.bytes).sum();
            check_space(free(&shelf.game), needed)?;
        }

        let mut record = Record {
            format: FORMAT,
            phase: Phase::Idle,
            from,
            to: version.to_owned(),
            files: Vec::new(),
            dirs,
            updates: manifest.as_deref().map(steam::updates).transpose()?,
            downloads: parts.iter().map(|part| part.folder.clone()).collect(),
        };
        create_folder(&shelf.folder).map_err(fault)?;
        let mut run = || {
            shelf.save(&record)?;
            stage(&shelf, &files, one_drive, &mut progress)?;
            for file in &files {
                let old = file
                    .replaces
                    .then(|| written(&below(&shelf.game, &file.path)));
                let new = written(&shelf.new(&file.path));
                record.files.push(Entry {
                    old: old.map(|old| old.ok_or_else(linked)).transpose()?,
                    new: new.ok_or_else(linked)?,
                    path: file.path.clone(),
                });
            }
            // The last moment to stop.
            report(&mut progress, MOVING, 0, files.len() as u64)?;
            record.phase = Phase::Moving;
            shelf.save(&record)?;
            shelf.place(&record, &mut progress)?;
            if let Some(list) = list
                .as_deref()
                .filter(|list| number(version) < number(&record.from) && install::regular(list))
            {
                carry(list, &shelf.folder.join(CATALOGUE))?;
            }
            if let (Some(manifest), Some(before)) = (&manifest, &record.updates) {
                let updates = Updates {
                    behavior: before.behavior.as_ref().map(|_| "1".to_owned()),
                    read_only: true,
                };
                steam::set_updates(manifest, &updates)?;
            }
            sync_folder(&shelf.game).map_err(fault)?;
            record.phase = Phase::Done;
            shelf.save(&record)
        };
        if let Err(error) = run() {
            // The record on the drive decides. Without one, no file has moved.
            let undone = shelf.load().and_then(|record| match record {
                Some(mut record) => shelf.undo(&mut record, list.as_deref(), &mut progress),
                None => Ok(()),
            });
            if let Err(failure) = undone {
                logs::error(format!("Version: {}: {}", error.code, error.message));
                logs::error(format!("Version: {}: {}", failure.code, failure.message));
                return Err(STOPPED);
            }
            if let Err(failure) = shelf.clear() {
                logs::error(format!("Version: {}", failure.message));
            }
            return Err(error);
        }
        told(format!("Skyrim changed from {} to {version}", record.from));
        // Nothing depends on any of this.
        let _ = fs::remove_dir_all(shelf.folder.join(NEW));
        if let Err(failure) = shelf.clear_download(&mut record) {
            logs::error(format!("Version: the download stays: {}", failure.message));
        }
        Ok(())
    }

    /// Whether the old files still make the version from before.
    fn check_back(&mut self, record: &Record, anyway: bool, places: &Places) -> Result<()> {
        if record.phase == Phase::Moving {
            return Err(STOPPED);
        }
        let kept = self.version_state(places)?.kept;
        let kept = kept.filter(|kept| kept.fits).ok_or(KEPT)?;
        match kept.changed.first().filter(|_| !anyway) {
            None => Ok(()),
            Some(path) => Err(Failure::new(
                "GAME_CHANGED",
                "This file of Skyrim changed since the last change of the version. Change back first.",
            )
            .about(path)),
        }
    }

    /// Brings the old version back, also after a change that stopped in between. `anyway` says that
    /// the user knows of files that changed since.
    pub fn change_back(
        &mut self,
        anyway: bool,
        places: &Places,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let (_, shelf) = self.ready(places)?;
        let mut record = shelf.load()?.ok_or(Failure::new(
            "NO_OLD_FILES",
            "Atrium has no files of another version.",
        ))?;
        if record.phase != Phase::Moving {
            self.check_back(&record, anyway, places)?;
            shelf.check(&record)?;
        }
        shelf.undo(&mut record, catalogue(places).as_deref(), &mut progress)?;
        told(format!("Skyrim changed back to {}", record.from));
        if let Err(failure) = shelf.clear() {
            logs::error(format!("Version: {}", failure.message));
        }
        Ok(())
    }

    /// Deletes what is left if Atrium was killed right before or after the files moved, or if a
    /// program had the download open. The page says nothing about it, since the game has all of its
    /// files.
    pub fn finish_change(&mut self) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let Some(game) = self.selected_game()?.filter(|game| refusal(game).is_none()) else {
            return Ok(());
        };
        let shelf = Shelf::of(Path::new(&game.folder)).ok_or(install::INVALID)?;
        let over = match shelf.record()? {
            Some(mut record) => {
                shelf.clear_download(&mut record)?;
                record.phase == Phase::Idle
            }
            // The record goes last, so only next to nothing is left without one. Whatever else is
            // there may be the old files, whose record somebody lost.
            None => !exists(&shelf.folder.join(OLD))? && !exists(&shelf.folder.join(NEW))?,
        };
        if over {
            shelf.clear()?;
        }
        Ok(())
    }

    /// Deletes what the last change replaced. The game stays as it is.
    pub fn delete_old_version(&mut self) -> Result<()> {
        let _guard = library::lock(&self.1)?;
        let game = self.selected_game()?.ok_or(install::INVALID)?;
        let shelf = Shelf::of(Path::new(&game.folder)).ok_or(install::INVALID)?;
        match shelf.load()? {
            None => Ok(()),
            Some(record) if record.phase == Phase::Moving => Err(STOPPED),
            Some(_) => shelf.clear(),
        }
    }

    /// Lets Steam update Skyrim again, and answers the link that has it do so.
    pub fn update_version(&mut self, places: &Places) -> Result<&'static str> {
        let _guard = library::lock(&self.1)?;
        let (_, shelf) = self.ready(places)?;
        let manifest = steam::manifest(&shelf.game).ok_or(Failure::new(
            "NOT_IN_STEAM",
            "Steam does not know this copy of Skyrim, so it cannot update it.",
        ))?;
        let now = steam::updates(&manifest)?;
        let mut record = shelf.load()?;
        if let Some(record) = &mut record {
            if record.phase == Phase::Moving {
                return Err(STOPPED);
            }
            record.phase = Phase::Outdated;
            shelf.save(record)?;
        }
        let before = record.and_then(|record| record.updates?.behavior);
        // Another tool did not leave the value from before. "0" is what Steam begins with.
        let default = || {
            now.behavior
                .map(|is| if is == "1" { "0".into() } else { is })
        };
        let updates = Updates {
            behavior: before.or_else(default),
            read_only: false,
        };
        steam::set_updates(&manifest, &updates)?;
        Ok(steam::VALIDATE)
    }
}
