//! Durable write-ahead record for one deployment. Operations journal only
//! changed paths. Backups remain immutable for both rollback and later purge.
use crate::{path_key::check_path, preview::real_directory, unpack::hex, Failure, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub restore: bool,
}
#[derive(Deserialize, Serialize)]
struct Record {
    steps: Vec<Step>,
    directories: Vec<String>,
}

const CHANGED: Failure = Failure::new(
    "TARGET_CHANGED",
    "A target changed during deployment. Make a fresh preview.",
);
const REVIEW:Failure=Failure::new("NEEDS_REVIEW","A file has unexpected contents. Preserve your edits elsewhere and restore the expected file before retrying recovery.");
const DAMAGED: Failure = Failure::new(
    "DAMAGED_BACKUP",
    "A source file or backup failed verification. Restore it from a trusted copy and retry.",
);
const UNSAFE: Failure = Failure::new(
    "UNSAFE_PATH",
    "The deployment contains a link or unsafe path. Check the target and library.",
);

fn safe_file(path: &Path) -> Result<File> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() {
        return Err(UNSAFE);
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        if meta.file_attributes() & 0x400 != 0 {
            return Err(UNSAFE);
        }
        options.custom_flags(0x0020_0000);
    }
    let file = options.open(path)?;
    let opened = file.metadata()?;
    if !opened.is_file() {
        return Err(UNSAFE);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.dev() != opened.dev() || meta.ino() != opened.ino() {
            return Err(CHANGED);
        }
    }
    Ok(file)
}
fn digest(path: &Path) -> Result<Option<String>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        _ => (),
    }
    let mut file = safe_file(path)?;
    let mut hash = Sha256::default();
    io::copy(&mut file, &mut hash)?;
    Ok(Some(hex(hash)))
}
fn copy(source: &Path, destination: &Path, expected: &str) -> Result<()> {
    let mut input = safe_file(source)?;
    let mut tmp = tempfile::NamedTempFile::new_in(destination.parent().ok_or(UNSAFE)?)?;
    io::copy(&mut input, &mut tmp)?;
    tmp.as_file().sync_all()?;
    if digest(tmp.path())?.as_deref() != Some(expected) {
        return Err(DAMAGED);
    }
    tmp.persist_noclobber(destination)
        .map_err(|e| Failure::from(e.error))?;
    Ok(())
}
fn backup(library: &Path, source: &Path, hash: &str) -> Result<()> {
    let dest = library.join("backups").join(hash);
    if !real_directory(library) || !real_directory(&library.join("backups")) {
        return Err(UNSAFE);
    }
    match digest(&dest)? {
        None => copy(source, &dest, hash),
        Some(found) if found == hash => Ok(()),
        _ => Err(DAMAGED),
    }
}
fn validate(step: &Step) -> Result<()> {
    if check_path(&step.path, false).is_none_or(|(path, _)| path != step.path)
        || step.before == step.after
        || step
            .before
            .iter()
            .chain(&step.after)
            .any(|s| s.len() != 64 || !s.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f')))
    {
        return Err(UNSAFE);
    }
    Ok(())
}
fn destination(root: &Path, step: &Step) -> Result<PathBuf> {
    validate(step)?;
    if !real_directory(root) {
        return Err(UNSAFE);
    }
    let mut dir = root.to_owned();
    for part in step.path.split('/').take(step.path.matches('/').count()) {
        dir.push(part);
        if !real_directory(&dir) {
            return Err(UNSAFE);
        }
    }
    Ok(root.join(&step.path))
}
fn missing(root: &Path, steps: &[Step]) -> Result<Vec<String>> {
    let mut dirs = BTreeSet::new();
    for s in steps {
        validate(s)?;
        for (offset, _) in s.path.match_indices('/') {
            let part = &s.path[..offset];
            let dir = root.join(part);
            match dir.symlink_metadata() {
                Ok(_) if real_directory(&dir) => (),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    dirs.insert(part.to_owned());
                }
                _ => return Err(UNSAFE),
            }
        }
    }
    Ok(dirs.into_iter().collect())
}

pub fn cleanup(root: &Path, dirs: &[String]) {
    let mut dirs = dirs.to_vec();
    dirs.sort_by_key(|s| std::cmp::Reverse(s.len()));
    for dir in dirs {
        if check_path(&dir, true).is_none_or(|(p, _)| p != dir) || !real_directory(root) {
            continue;
        }
        let mut path = root.to_owned();
        if dir.split('/').all(|s| {
            path.push(s);
            real_directory(&path)
        }) {
            let _ = fs::remove_dir(&path);
        }
    }
}

fn workdir(root: &Path, id: &str) -> Result<PathBuf> {
    if id.len() != 32 || !id.bytes().all(|n| n.is_ascii_hexdigit()) || !real_directory(root) {
        return Err(UNSAFE);
    }
    Ok(root.join(format!(".atrium-{id}")))
}
fn moved(file: &Path, slot: &Path, hash: &str) -> Result<()> {
    if slot.symlink_metadata().is_ok() || digest(file)?.as_deref() != Some(hash) {
        return Err(CHANGED);
    }
    for attempt in 0..=3 {
        match fs::rename(file, slot) {
            Ok(()) => break,
            Err(e)
                if attempt < 3
                    && (e.kind() == ErrorKind::PermissionDenied
                        || e.raw_os_error() == Some(32)) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e.into()),
        }
    }
    if digest(slot)?.as_deref() != Some(hash) {
        // Preserve a late external edit even when the rename raced a writer.
        if fs::hard_link(slot, file).is_ok() {
            let _ = fs::remove_file(slot);
        }
        return Err(REVIEW);
    }
    Ok(())
}

pub fn execute(
    db: &Connection,
    library: &Path,
    root: &Path,
    id: &str,
    steps: &[Step],
) -> Result<Vec<String>> {
    if steps.is_empty() {
        return Ok(Vec::new());
    }
    let working = workdir(root, id)?;
    if working.symlink_metadata().is_ok() || !real_directory(library) {
        return Err(UNSAFE);
    }
    let record = Record {
        steps: steps.to_vec(),
        directories: missing(root, steps)?,
    };
    let backups = library.join("backups");
    if !backups.try_exists()? {
        fs::create_dir(&backups)?
    }
    if !real_directory(&backups) {
        return Err(UNSAFE);
    }
    for step in steps {
        if let Some(hash) = &step.before {
            let path = destination(root, step)?;
            if digest(&path)?.as_ref() != Some(hash) {
                return Err(CHANGED);
            }
            backup(library, &path, hash)?;
        }
    }
    let payload = serde_json::to_string(&record).map_err(|_| UNSAFE)?;
    db.execute(
        "INSERT INTO file_journal(id,payload) VALUES(?1,?2)",
        params![id, payload],
    )?;
    checkpoint();
    fs::create_dir(&working)?;
    checkpoint();
    // Stage on the same volume, without exposing a link to the library.
    for (index, step) in steps.iter().enumerate() {
        if let Some(hash) = &step.after {
            let source = library.join(if step.restore { "backups" } else { "blobs" });
            if !real_directory(&source) || !real_directory(&working) {
                return Err(UNSAFE);
            }
            copy(
                &source.join(hash),
                &working.join(format!("{index}.new")),
                hash,
            )?;
            checkpoint();
        }
    }
    for (n, dir) in record.directories.iter().enumerate() {
        let path = root.join(dir);
        if !path.parent().is_some_and(real_directory) {
            return Err(UNSAFE);
        }
        fs::create_dir(path)?;
        db.execute(
            "UPDATE file_journal SET dirs=?1 WHERE id=?2",
            params![n + 1, id],
        )?;
        checkpoint();
    }
    for (i, step) in steps.iter().enumerate() {
        let dest = destination(root, step)?;
        if !real_directory(&working) || digest(&dest)? != step.before {
            return Err(CHANGED);
        }
        db.execute(
            "UPDATE file_journal SET started=?1 WHERE id=?2",
            params![i + 1, id],
        )?;
        checkpoint();
        if let Some(hash) = &step.before {
            moved(&dest, &working.join(format!("{i}.old")), hash)?;
            checkpoint();
        }
        if let Some(hash) = &step.after {
            // An exclusive link from private staging refuses any new occupant.
            let staged = working.join(format!("{i}.new"));
            if digest(&staged)?.as_ref() != Some(hash) {
                return Err(DAMAGED);
            }
            fs::hard_link(&staged, destination(root, step)?)?;
            checkpoint();
            fs::remove_file(staged)?;
        }
        if digest(&dest)? != step.after {
            return Err(CHANGED);
        }
        checkpoint();
    }
    for (i, step) in steps.iter().enumerate() {
        if digest(&destination(root, step)?)? != step.after {
            return Err(CHANGED);
        }
        if let Some(hash) = &step.before {
            let old = working.join(format!("{i}.old"));
            if digest(&old)?.as_ref() != Some(hash) {
                return Err(REVIEW);
            }
            fs::remove_file(old)?;
            checkpoint();
        }
    }
    fs::remove_dir(working)?;
    checkpoint();
    Ok(record.directories)
}

pub fn rollback(db: &Connection, library: &Path, root: &Path, id: &str) -> Result<()> {
    let Some((json, started, dirs)) = db
        .query_row(
            "SELECT payload,started,dirs FROM file_journal WHERE id=?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, usize>(1)?,
                    r.get::<_, usize>(2)?,
                ))
            },
        )
        .optional()?
    else {
        return Ok(());
    };
    let record: Record = serde_json::from_str(&json).map_err(|_| REVIEW)?;
    let working = workdir(root, id)?;
    if started > record.steps.len() || dirs > record.directories.len() {
        return Err(REVIEW);
    }
    if !working.try_exists()? {
        fs::create_dir(&working)?
    }
    if !real_directory(&working) {
        return Err(UNSAFE);
    }
    for (i, step) in record.steps[..started].iter().enumerate().rev() {
        let dest = destination(root, step)?;
        let actual = digest(&dest)?;
        let old = working.join(format!("{i}.old"));
        let undo = working.join(format!("{i}.undo"));
        let held = digest(&old)?;
        let reversed = digest(&undo)?;
        if held.is_some() && held != step.before || reversed.is_some() && reversed != step.after {
            return Err(REVIEW);
        }
        if actual == step.before {
            continue;
        }
        // Absence during replacement is explainable only when one of the
        // displaced files is still present in our journalled staging directory.
        if actual != step.after && !(actual.is_none() && (held.is_some() || reversed.is_some())) {
            return Err(REVIEW);
        }
        let backups = library.join("backups");
        if let Some(hash) = &step.before {
            if !real_directory(library)
                || !real_directory(&backups)
                || digest(&backups.join(hash))?.as_ref() != Some(hash)
            {
                return Err(DAMAGED);
            }
        }
        if let Some(hash) = actual {
            moved(&dest, &undo, &hash)?;
            checkpoint();
        }
        if let Some(hash) = &step.before {
            copy(&backups.join(hash), &destination(root, step)?, hash)?;
            checkpoint();
        }
        if digest(&dest)? != step.before {
            return Err(REVIEW);
        }
    }
    // Never recursively delete even this private directory. An unknown file
    // here may be a user's edit.
    for (i, step) in record.steps.iter().enumerate() {
        for (ext, expected) in [
            ("old", &step.before),
            ("new", &step.after),
            ("undo", &step.after),
        ] {
            let slot = working.join(format!("{i}.{ext}"));
            if let Some(hash) = digest(&slot)? {
                if expected.as_ref() != Some(&hash) {
                    return Err(REVIEW);
                }
                fs::remove_file(slot)?;
                checkpoint();
            }
        }
    }
    fs::remove_dir(working)?;
    db.execute("UPDATE file_journal SET started=0 WHERE id=?1", [id])?;
    cleanup(root, &record.directories[..dirs]);
    Ok(())
}

#[cfg(not(test))]
fn checkpoint() {}
#[cfg(test)]
thread_local! { static STOP:std::cell::Cell<usize>=const{std::cell::Cell::new(0)}; }
#[cfg(test)]
fn checkpoint() {
    STOP.with(|stop| {
        let left = stop.get();
        if left > 0 {
            stop.set(left - 1);
            assert_ne!(left, 1, "simulated interruption")
        }
    });
}
