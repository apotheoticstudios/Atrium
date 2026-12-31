//! Applies file changes to Data so that stopping at any moment can be undone.
//!
//! `execute` works in this order:
//! 1. Compare every path with its expected contents, and make sure the library has a
//!    verified copy of each file that will be replaced or removed. Originals go to
//!    `library/backups`. A mod's file only does if its copy in `library/blobs` is damaged.
//! 2. Save the plan in `file_journal`, then link or copy the new files into a staging folder
//!    inside Data. That keeps them on the same volume.
//! 3. For each step, move the old file into staging, check its bytes, then move the
//!    new file into place. A move is a single rename that never replaces anything.
//! 4. Record that everything is in place, then delete staging.
//!
//! The journal row is written between phases, not for every file. During step 3 the
//! files still in staging show how far each path got, because each rename either
//! happened or did not. `rollback` relies on that, then on file contents. It only
//! takes away bytes that the plan put there. Unknown contents stay where they are
//! and are reported as NEEDS_REVIEW.
//!
//! A linked file in Data is the file in `library/blobs` under a second name. It is not read
//! again while its size and date stay the same, since nothing is lost if its name goes. Programs
//! that write to it change the library too, which `Store::heal` repairs.
//!
//! Limits:
//! - The caller holds the game lock and vouches for the root. Other programs do not
//!   take that lock, so files are checked again after each move.
//! - Windows holds parent folders open during a move. Elsewhere, a parent swapped for
//!   a link between its check and the move would be followed.
//! - Surviving power loss needs a journaling filesystem such as NTFS or APFS. On
//!   exFAT, expect damaged files to be reported for review.
//! - Backups hold contents only. A file restored from one gets new timestamps and
//!   permissions, and loses alternate data streams.
//! - Until `execute` returns, the drive holds both the old and the new files.
//! - `rollback` copies a mod's file if staging does not have it any more.
mod disk;
#[cfg(test)]
mod tests;

use crate::{
    backups,
    logs::{self, Level, Source},
    path_key::check_path,
    preview,
    unpack::{
        announce, report,
        threads::{self, Shared},
        Report,
    },
    Failure, Progress, Result,
};
#[cfg(windows)]
pub(crate) use disk::can_move;
#[cfg(test)]
pub(crate) use disk::probe;
pub use disk::put;
pub(crate) use disk::{
    checkpoint, create_folder, exists, fault, hand_over, hand_over_folder, is_link, linked,
    move_new, peek, place, remove_file, retry, sync_folder, written, Written,
};
use disk::{
    copy, holds, is_file, is_folder, link, look, no_target, real_folder, remove_empty, Found,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::Mutex,
};

/// One file to change. Digests are lowercase SHA-256 and None means no file.
/// `path` is relative to Data, uses `/` and matches the spelling on disk. `after`
/// comes from `library/backups` if `restore` is set, otherwise `library/blobs`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub restore: bool,
    /// `before` is a mod's file, not an original. It gets no backup while `library/blobs`
    /// has a good copy.
    #[serde(default)]
    pub from_mod: bool,
    /// `after` is linked instead of copied. No two files may link the same contents, or writing to
    /// one would change the other.
    #[serde(default)]
    pub link: bool,
}

const VERSION: u32 = 1;
const UPDATE: &str = "UPDATE file_journal SET payload=?2 WHERE id=?1";
pub(crate) const STAGE: &str = ".atrium-";

// Staged files are named by step and purpose, never after a mod's file.
/// Waiting to be moved into place.
const NEW: &str = "new";
/// Moved out of the way by `execute`.
const OLD: &str = "old";
/// Taken back out of Data by `rollback`.
const GONE: &str = "gone";
/// Copied from the library by `rollback`.
const BACK: &str = "back";
/// An empty folder waiting to be moved into place.
const DIR: &str = "dir";
/// An empty file that only exists to be flushed.
const FLUSH: &str = "flush";
/// What `sync_folder` leaves behind if Atrium is killed in it.
pub(crate) const MARKER: &str = "0.flush";
/// An empty file that marks staging whose operation has ended.
const DONE: &str = "done";

// Stages of `execute` and `rollback` that more than one place reports.
const COPYING: &str = "Copying files";
const MOVING: &str = "Moving files into place";
const CLEARING: &str = "Cleaning up";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Phase {
    /// Nothing has changed except the staging folder.
    Staging,
    /// Any step may be done or half done. Staging shows which.
    Moving,
    /// Every step may be done and staging proves nothing. Judge by contents.
    Applied,
    /// Rolled back. Only staging is left to delete.
    Undone,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    version: u32,
    phase: Phase,
    stage: String,
    /// Folders that were missing before, outermost first.
    dirs: Vec<String>,
    steps: Vec<Step>,
    /// Steps that the last rollback could not undo.
    reported: BTreeSet<usize>,
}

/// Applies the steps and returns the folders it created, outermost first. The journal
/// row stays until the caller deletes it along with recording ownership. After an
/// error the caller runs `rollback`, which does nothing if no row was written.
/// `progress` can stop it until the first file moves.
pub fn execute(
    db: &Connection,
    library: &Path,
    root: &Path,
    id: &str,
    steps: &[Step],
    progress: &mut Report<'_>,
) -> Result<Vec<String>> {
    check_idle(db)?;
    if db.query_row("SELECT EXISTS(SELECT 1 FROM file_journal)", [], |r| {
        r.get::<_, bool>(0)
    })? {
        return Err(Failure::new(
            "RECOVERY_REQUIRED",
            "An earlier operation did not finish. Recover it before applying changes.",
        ));
    }
    if !are_valid(steps) {
        return Err(Failure::new(
            "INVALID_PLAN",
            "The list of file changes is not valid. No game files were changed. Preview again.",
        ));
    }
    if steps.is_empty() {
        return Ok(Vec::new());
    }
    let token: String = db.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
    let stage = format!("{STAGE}{token}");
    let area = Area::open(library, root, &stage)?;
    if let Err(error) = clear_finished(&area.root) {
        logs::error(format!("Staging: {error}"));
    }
    let (dirs, old) = area.survey(steps, progress)?;
    let mut journal = Journal {
        version: VERSION,
        phase: Phase::Staging,
        stage,
        dirs,
        steps: steps.to_vec(),
        reported: BTreeSet::new(),
    };
    area.keep_originals(steps, &old, progress)?;
    journal.write(db, id, "INSERT INTO file_journal(id,payload) VALUES(?1,?2)")?;
    let new = area.fill(&journal, progress)?;
    announce(progress, MOVING, 0, steps.len() as u64);
    journal.advance(db, id, Phase::Moving)?;
    // From here on, a damaged catalogue must not be the only one that knows the originals.
    backups::note(db)?;
    area.apply(&journal, [&old, &new], progress)?;
    journal.advance(db, id, Phase::Applied)?;
    announce(progress, CLEARING, 0, 0);
    // This is only the first half.
    clear(&area.stage, &mut |done, total| {
        announce(progress, CLEARING, done, total * 2)
    });
    // Losing a name counts as a change. Without this, the next preview would read them all again.
    let old: Vec<_> = old.into_iter().collect();
    let learn = |shared: &Shared, (index, before): &(usize, Written)| {
        if let Some(digest) = &steps[*index].before {
            let blob = area.blobs.join(digest);
            if written(&blob) == Some(*before) {
                preview::learn(&blob, digest);
            }
        }
        shared.add(1);
        Ok(())
    };
    let shared = Shared::default();
    let half = old.len() as u64;
    shared.add(half);
    let mut tell = |now: Progress| {
        announce(progress, CLEARING, now.done, now.total);
        true
    };
    // Everything is in place, so nothing here may undo it.
    let _ = shared.each(threads::count(), &old, learn, CLEARING, half * 2, &mut tell);
    Ok(journal.dirs)
}

/// Undoes everything the operation changed, and succeeds if it has no journal row.
/// Safe to repeat after an error or interruption. Files that changed since stay as
/// they are and give NEEDS_REVIEW, while the rest are still restored.
///
/// Paths the operation never reached are left alone even if they no longer match
/// `before`. The next preview reports those as external changes.
///
/// Returns the folders that the operation created and that are still there, because something
/// else is in them or uses them.
pub fn rollback(
    db: &Connection,
    library: &Path,
    root: &Path,
    id: &str,
    progress: &mut Report<'_>,
) -> Result<Vec<String>> {
    check_idle(db)?;
    let Some(mut journal) = Journal::load(db, id)? else {
        return Ok(Vec::new());
    };
    let area = Area::open(library, root, &journal.stage)?;
    if journal.phase == Phase::Staging && area.has_moved(&journal)? {
        // The files are ahead of the journal, so staging is not disposable after all.
        journal.advance(db, id, Phase::Moving)?;
    }
    if matches!(journal.phase, Phase::Moving | Phase::Applied) {
        journal.dirs = area.undo_all(db, id, &mut journal, progress)?;
        journal.advance(db, id, Phase::Undone)?;
    }
    announce(progress, CLEARING, 0, 0);
    clear(&area.stage, &mut |done, total| {
        announce(progress, CLEARING, done, total)
    });
    Ok(match journal.phase {
        Phase::Undone => journal.dirs,
        _ => Vec::new(),
    })
}

/// Makes sure that backups hold these files, each given by its path and digest. Changes nothing else.
pub fn preserve<'a>(
    library: &Path,
    root: &Path,
    files: impl Iterator<Item = (&'a String, &'a String)>,
) -> Result<()> {
    let mut files = files.peekable();
    if files.peek().is_none() {
        return Ok(());
    }
    let area = Area::open(library, root, STAGE)?;
    let mut verified = HashSet::new();
    for (path, digest) in files {
        let place = place(&area.root, path)?;
        if !area.keep(&place.path, digest, &mut verified)? {
            return Err(stale().about(path));
        }
    }
    sync_folder(&area.backups).map_err(fault)
}

/// The files of mods that `rollback` may need from the library.
pub fn needed(db: &Connection, id: &str) -> Result<Vec<String>> {
    let steps = Journal::load(db, id)?.map_or_else(Vec::new, |journal| journal.steps);
    let steps = steps.into_iter().filter(|step| step.from_mod);
    Ok(steps.filter_map(|step| step.before).collect())
}

/// The files that the last `rollback` could not undo. Empty if it was not tried yet, or if
/// the record is damaged, which the next `rollback` explains.
pub fn unresolved(db: &Connection, id: &str) -> Vec<String> {
    let journal = Journal::load(db, id).ok().flatten();
    journal.map_or_else(Vec::new, |journal| {
        let steps = journal.reported.iter();
        steps
            .filter_map(|index| Some(journal.steps.get(*index)?.path.clone()))
            .collect()
    })
}

/// Removes the given folders if they are real and empty, innermost first. Anything
/// else stays, and problems are only logged. Returns the ones that are gone.
pub fn cleanup(root: &Path, dirs: &[String]) -> Vec<String> {
    let Ok(Some(root)) = real_folder(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<_> = dirs
        .iter()
        .filter(|dir| path_key(dir, true).is_some())
        .collect();
    // A folder's path is always longer than its parent's.
    dirs.sort_by_key(|dir| std::cmp::Reverse(dir.len()));
    dirs.retain(|dir| remove_owned(&root, dir));
    dirs.into_iter().cloned().collect()
}

impl Journal {
    fn load(db: &Connection, id: &str) -> Result<Option<Self>> {
        let payload = db
            .query_row("SELECT payload FROM file_journal WHERE id=?1", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?;
        let Some(payload) = payload else {
            return Ok(None);
        };
        // These paths are about to be moved or deleted, so trust none of them.
        match serde_json::from_str::<Self>(&payload) {
            Ok(journal) if journal.is_valid() => Ok(Some(journal)),
            _ => Err(damaged_journal()),
        }
    }

    fn is_valid(&self) -> bool {
        self.version == VERSION
            && self.stage.strip_prefix(STAGE).is_some_and(|token| {
                token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
            })
            && self.dirs.iter().all(|dir| path_key(dir, true).is_some())
            && are_valid(&self.steps)
    }

    fn advance(&mut self, db: &Connection, id: &str, phase: Phase) -> Result<()> {
        self.phase = phase;
        self.write(db, id, UPDATE)
    }

    /// Commits twice. After power loss on Windows, SQLite can lose its latest commit
    /// because it cannot flush the deletion of its own rollback file. The second
    /// commit flushes the first, and both hold the same row.
    fn write(&self, db: &Connection, id: &str, sql: &str) -> Result<()> {
        let payload = serde_json::to_string(self).map_err(|_| damaged_journal())?;
        for sql in [sql, UPDATE] {
            checkpoint("journal").map_err(fault)?;
            if db.execute(sql, params![id, payload])? != 1 {
                return Err(damaged_journal());
            }
        }
        Ok(())
    }
}

type Links = HashMap<usize, Written>;

/// The folders one operation works in.
struct Area {
    root: PathBuf,
    library: PathBuf,
    blobs: PathBuf,
    backups: PathBuf,
    stage: PathBuf,
}

impl Area {
    fn open(library: &Path, root: &Path, stage: &str) -> Result<Self> {
        let root = real_folder(root).map_err(fault)?.ok_or_else(no_target)?;
        let library = real_folder(library)
            .map_err(fault)?
            .filter(|library| !library.starts_with(&root) && !root.starts_with(library))
            .ok_or_else(bad_library)?;
        let area = Self {
            blobs: library.join("blobs"),
            backups: library.join("backups"),
            stage: root.join(stage),
            root,
            library,
        };
        if !exists(&area.backups)? {
            create_folder(&area.backups).map_err(fault)?;
            sync_folder(&area.library).map_err(fault)?;
        }
        for (path, required) in [(&area.backups, true), (&area.blobs, false)] {
            match peek(path).map_err(fault)? {
                Some(meta) if is_folder(&meta) => (),
                None if !required => (),
                _ => return Err(bad_library()),
            }
        }
        Ok(area)
    }

    fn staged(&self, index: usize, kind: &str) -> PathBuf {
        self.stage.join(format!("{index}.{kind}"))
    }

    fn source(&self, step: &Step, digest: &str) -> PathBuf {
        let folder = if step.restore {
            &self.backups
        } else {
            &self.blobs
        };
        folder.join(digest)
    }

    /// Checks what is where before anything is written. Returns missing folders, and the files that
    /// are links into the library, by step.
    fn survey(&self, steps: &[Step], progress: &mut Report<'_>) -> Result<(Vec<String>, Links)> {
        let check = |step: &Step| at(step, self.check(step));
        let found = threads::look(steps, check, "Checking the folder", progress)?;
        let (mut dirs, mut links) = (Vec::new(), Links::new());
        let mut planned = HashSet::new();
        for (index, (absent, link)) in found.into_iter().enumerate() {
            links.extend(link.map(|link| (index, link)));
            // Mods may spell a new folder differently. Windows sees one folder.
            for dir in absent {
                if path_key(&dir, true).is_some_and(|key| planned.insert(key)) {
                    dirs.push(dir);
                }
            }
        }
        Ok((dirs, links))
    }

    /// Returns the folders that this step needs and that do not exist yet, and what its old file is
    /// like if that is a good link into the library.
    fn check(&self, step: &Step) -> Result<(Vec<String>, Option<Written>)> {
        let place = place(&self.root, &step.path)?;
        match peek(&place.path).map_err(fault)? {
            Some(meta) if is_link(&meta) => return Err(linked()),
            Some(meta) if !meta.is_file() => {
                return Err(Failure::new(
                    "TARGET_NOT_FILE",
                    "The target has a folder or special file where a mod supplies a file.",
                ))
            }
            found if found.is_some() != step.before.is_some() => return Err(stale()),
            #[cfg(windows)]
            Some(_) => disk::can_move(&place.path).map_err(fault)?,
            _ => (),
        }
        let digest = step.before.as_ref().filter(|_| step.from_mod);
        let link = digest.and_then(|digest| {
            let found = written(&place.path);
            let good = preview::is_linked(&self.blobs.join(digest), &place.path)
                && preview::digest(&place.path).as_ref() == Some(digest);
            found.filter(|_| good)
        });
        let absent = match step.after {
            Some(_) => place.absent,
            None => Vec::new(),
        };
        Ok((absent, link))
    }

    /// Makes sure that the library has the contents of every old file. It has those of `links`.
    fn keep_originals(
        &self,
        steps: &[Step],
        links: &Links,
        progress: &mut Report<'_>,
    ) -> Result<()> {
        let mut verified = HashSet::new();
        // Kept apart from `verified`, since another step may need the same bytes as an original.
        let mut stocked = HashSet::new();
        for (index, step) in steps.iter().enumerate() {
            report(
                progress,
                "Backing up files",
                index as u64,
                steps.len() as u64,
            )?;
            if let Some(digest) = step.before.as_ref().filter(|_| !links.contains_key(&index)) {
                let place = at(step, place(&self.root, &step.path))?;
                if step.from_mod
                    && !stocked.contains(digest)
                    && matches!(holds(&self.blobs.join(digest), digest), Ok(true))
                {
                    stocked.insert(digest);
                }
                let safe = if step.from_mod && stocked.contains(digest) {
                    holds(&place.path, digest)
                } else {
                    self.keep(&place.path, digest, &mut verified)
                };
                if !at(step, safe)? {
                    return at(step, Err(stale()));
                }
            }
        }
        sync_folder(&self.backups).map_err(fault)?;
        for step in steps {
            if let Some(digest) = &step.after {
                if !exists(&self.source(step, digest))? {
                    return at(step, Err(damaged_source(step)));
                }
            }
        }
        Ok(())
    }

    /// Makes sure that backups hold a file's contents. Returns false if the file does
    /// not match `digest`. `verified` lists backups that need no further check.
    fn keep(&self, file: &Path, digest: &str, verified: &mut HashSet<String>) -> Result<bool> {
        let kept = self.backups.join(digest);
        if verified.contains(digest) || holds(&kept, digest)? {
            verified.insert(digest.to_owned());
            return holds(file, digest);
        }
        // An interrupted copy may have left this behind.
        let partial = self.backups.join(format!("{digest}.partial"));
        remove_if_present(&partial)?;
        if !copy(file, &partial, digest)? {
            remove_if_present(&partial)?;
            return Ok(false);
        }
        // Whatever has this name does not have the contents it promises.
        remove_if_present(&kept)?;
        move_new(&partial, &kept).map_err(fault)?;
        verified.insert(digest.to_owned());
        Ok(true)
    }

    /// Returns the new files that are links into the library, by step.
    fn fill(&self, journal: &Journal, progress: &mut Report<'_>) -> Result<Links> {
        create_folder(&self.stage).map_err(fault)?;
        for index in 0..journal.dirs.len() {
            create_folder(&self.staged(index, DIR)).map_err(fault)?;
        }
        let steps: Vec<_> = journal.steps.iter().enumerate().collect();
        let links = Mutex::new(Links::new());
        let bring = |(index, step): &(usize, &Step)| {
            let Some(digest) = &step.after else {
                return Ok(());
            };
            let source = self.source(step, digest);
            let found = written(&source).filter(|_| step.link);
            let bring = if step.link { link } else { copy };
            if !at(step, bring(&source, &self.staged(*index, NEW), digest))? {
                return at(step, Err(damaged_source(step)));
            }
            threads::lock(&links).extend(found.map(|found| (*index, found)));
            Ok(())
        };
        side_by_side(&steps, bring, COPYING, progress)?;
        hand_over_folder(&self.root).map_err(fault)?;
        sync_folder(&self.stage).map_err(fault)?;
        // Flushing takes a while. This is the last moment to stop.
        let total = steps.len() as u64;
        report(progress, COPYING, total, total)?;
        Ok(threads::unlock(links))
    }

    fn apply(
        &self,
        journal: &Journal,
        links: [&Links; 2],
        progress: &mut Report<'_>,
    ) -> Result<()> {
        let mut touched = BTreeSet::new();
        for (index, dir) in journal.dirs.iter().enumerate() {
            let place = place(&self.root, dir)?;
            move_new(&self.staged(index, DIR), &place.path)
                .map_err(|error| conflict(error, changed).about(dir))?;
            touch(&mut touched, &place.path);
        }
        for step in &journal.steps {
            touch(&mut touched, &self.under(&step.path));
        }
        let steps: Vec<_> = journal.steps.iter().enumerate().collect();
        let swap = |(index, step): &(usize, &Step)| {
            let links = links.map(|links| links.get(index).copied());
            at(step, self.swap(*index, step, links))
        };
        let mut tell = |now: Progress| {
            announce(progress, now.stage, now.done, now.total);
            true
        };
        // Every step can be undone without the others, so their order does not matter.
        side_by_side(&steps, swap, MOVING, &mut tell)?;
        self.flush_moves(&touched)
    }

    /// Takes the old file away and puts the new one in its place, checking both. `links` says how
    /// they were if they are links.
    fn swap(&self, index: usize, step: &Step, links: [Option<Written>; 2]) -> Result<()> {
        let is_same = |path: &Path, digest: &str, link: Option<Written>| -> Result<bool> {
            Ok(link.is_some() && written(path) == link || holds(path, digest)?)
        };
        let move_file =
            |from: &Path, to: &Path| move_new(from, to).map_err(|error| conflict(error, changed));
        let mut target = place(&self.root, &step.path)?;
        if let Some(before) = &step.before {
            if !peek(&target.path)
                .map_err(fault)?
                .is_some_and(|meta| is_file(&meta))
            {
                return Err(changed());
            }
            // Checking after the move leaves no gap in which an edit could be lost.
            let old = self.staged(index, OLD);
            move_file(&target.path, &old)?;
            let unchanged = is_same(&old, before, links[0])?;
            // Reading a large file takes a while, so look at the parents again.
            target = place(&self.root, &step.path)?;
            if !unchanged {
                move_file(&old, &target.path)?;
                return Err(changed());
            }
        }
        if let Some(after) = &step.after {
            move_file(&self.staged(index, NEW), &target.path)?;
            if !is_same(&target.path, after, links[1])? {
                return Err(changed());
            }
            preview::learn(&target.path, after);
        }
        Ok(())
    }

    /// Makes every move so far survive power loss.
    fn flush_moves(&self, touched: &BTreeSet<PathBuf>) -> Result<()> {
        for folder in touched {
            match hand_over_folder(folder) {
                // A folder that is gone was removed, and its parent is listed too.
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(fault(error)),
                _ => (),
            }
        }
        sync_folder(&self.stage).map_err(fault)
    }

    /// Whether any file from Data is in staging.
    fn has_moved(&self, journal: &Journal) -> Result<bool> {
        for index in 0..journal.steps.len() {
            if exists(&self.staged(index, OLD))? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn undo_all(
        &self,
        db: &Connection,
        id: &str,
        journal: &mut Journal,
        progress: &mut Report<'_>,
    ) -> Result<Vec<String>> {
        match peek(&self.stage).map_err(fault)? {
            Some(meta) if is_folder(&meta) => remove_if_present(&self.stage.join(DONE))?,
            Some(_) => return Err(linked()),
            None => {
                // Someone deleted staging, so it no longer proves anything. Record that
                // before an empty one takes its place.
                if journal.phase == Phase::Moving {
                    journal.advance(db, id, Phase::Applied)?;
                }
                create_folder(&self.stage).map_err(fault)?;
            }
        }
        let mut touched = BTreeSet::new();
        let mut problem = None;
        let mut reported = BTreeSet::new();
        let total = journal.steps.len();
        for index in (0..total).rev() {
            let done = total - 1 - index;
            announce(progress, "Restoring files", done as u64, total as u64);
            match self.undo(journal, index, &mut touched) {
                Ok(()) => (),
                Err(failure) if matches!(failure.code, "NEEDS_REVIEW" | "DAMAGED_BACKUP") => {
                    let path = &journal.steps[index].path;
                    logs::error(format!("Recovery: {path}: {}", failure.code));
                    reported.insert(index);
                    problem.get_or_insert(failure);
                }
                // A full drive or a running game would stop the other steps too.
                Err(failure) => return at(&journal.steps[index], Err(failure)),
            }
        }
        let mut left = Vec::new();
        for (index, dir) in journal.dirs.iter().enumerate().rev() {
            // A folder that is still staged never reached Data. Any there is not ours.
            if journal.phase == Phase::Applied || !exists(&self.staged(index, DIR))? {
                if !remove_owned(&self.root, dir) {
                    left.push(dir.clone());
                }
                touch(&mut touched, &self.under(dir));
            }
        }
        self.flush_moves(&touched)?;
        let Some(failure) = problem else {
            return Ok(left);
        };
        if reported != journal.reported {
            journal.reported = reported;
            journal.advance(db, id, journal.phase)?;
        }
        if journal.phase == Phase::Applied {
            // Do not leave an empty folder in Data while the user decides.
            let _ = remove_empty(&self.stage);
        }
        Err(failure)
    }

    /// Returns one path to its earlier state, from wherever an interruption left it.
    fn undo(&self, journal: &Journal, index: usize, touched: &mut BTreeSet<PathBuf>) -> Result<()> {
        let step = &journal.steps[index];
        let [new, old, gone] = [NEW, OLD, GONE].map(|kind| self.staged(index, kind));
        let traced = journal.phase == Phase::Moving;
        let unplaced = traced && exists(&new)?;
        let displaced = exists(&old)?;
        if unplaced && !displaced {
            return Ok(());
        }
        let mut place = self.place_or_review(&step.path)?;
        let found = look(&place.path)?;
        // A removal leaves no staged file to wait for, but a file that is still in its
        // place was not removed or is back already.
        if traced && step.after.is_none() && !displaced && found != Found::Absent {
            return Ok(());
        }
        let retreating = exists(&gone)?;
        if retreating && found == Found::Absent && !look(&gone)?.is(&step.after) {
            // An edit landed just before the last attempt took the file away.
            move_new(&gone, &place.path).map_err(|error| conflict(error, review))?;
            return Err(review());
        }
        if !found.is(&step.before) {
            // Atrium empties a path only while its staged files say so. Once reported,
            // a path that is still empty can be filled without losing anything.
            let explained = found.is(&step.after)
                || (found == Found::Absent
                    && (retreating
                        || (unplaced && displaced)
                        || journal.reported.contains(&index)));
            if !explained {
                return Err(review());
            }
            // Have the old bytes ready before taking the new ones away.
            let source = match &step.before {
                None => None,
                // The interruption may have come before the check, so this could be an
                // edit. Either way it goes back where it was.
                Some(_) if displaced && traced && (unplaced || step.after.is_none()) => {
                    Some(old.clone())
                }
                Some(digest) if displaced && holds(&old, digest)? => Some(old.clone()),
                Some(digest) => Some(self.retrieve(index, digest)?),
            };
            if found != Found::Absent {
                self.discard(&gone, &step.after)?;
                move_new(&place.path, &gone).map_err(|error| conflict(error, review))?;
                if !look(&gone)?.is(&step.after) {
                    move_new(&gone, &place.path).map_err(|error| conflict(error, review))?;
                    return Err(review());
                }
            }
            if let Some(source) = source {
                if !place.absent.is_empty() {
                    for dir in &place.absent {
                        create_folder(&self.under(dir)).map_err(|error| conflict(error, review))?;
                        touch(touched, &self.under(dir));
                    }
                    place = self.place_or_review(&step.path)?;
                }
                move_new(&source, &place.path).map_err(|error| conflict(error, review))?;
            }
            touch(touched, &place.path);
        }
        self.discard(&old, &step.before)?;
        self.discard(&gone, &step.after)
    }

    fn place_or_review(&self, relative: &str) -> Result<disk::Place> {
        place(&self.root, relative).map_err(|failure| {
            if is_obstacle(&failure) {
                review()
            } else {
                failure
            }
        })
    }

    /// Copies earlier contents from the library into staging. A mod's file is also in
    /// blobs, which helps if its backup is damaged.
    fn retrieve(&self, index: usize, digest: &str) -> Result<PathBuf> {
        let back = self.staged(index, BACK);
        if holds(&back, digest)? {
            return Ok(back);
        }
        for folder in [&self.backups, &self.blobs] {
            remove_if_present(&back)?;
            if copy(&folder.join(digest), &back, digest)? {
                sync_folder(&self.stage).map_err(fault)?;
                return Ok(back);
            }
        }
        Err(damaged_backup())
    }

    /// Deletes a staged file. The library has the expected contents, and gets a copy
    /// of anything else first because it may be someone's edit.
    fn discard(&self, path: &Path, expected: &Option<String>) -> Result<()> {
        match look(path)? {
            Found::Absent => return Ok(()),
            found if found.is(expected) => (),
            Found::File(digest) => {
                if !self.keep(path, &digest, &mut HashSet::new())? {
                    return Err(review());
                }
                sync_folder(&self.backups).map_err(fault)?;
                let kept = format!("Recovery: kept an unexpected file as backup {digest}");
                logs::write(Level::Warning, Source::Atrium, kept);
            }
            Found::Other => return Err(review()),
        }
        remove_file(path).map_err(fault)
    }

    fn under(&self, relative: &str) -> PathBuf {
        let mut path = self.root.clone();
        path.extend(relative.split('/'));
        path
    }
}

/// Deletes staging as far as possible. Its files are all in the library too, so one that
/// is locked is no reason to fail. The mark lets the next operation try again. It comes last
/// because a full drive has no room for it before.
fn clear(stage: &Path, each: &mut dyn FnMut(u64, u64)) {
    if let Err(error) = try_clear(stage, each) {
        logs::error(format!("Staging: {}: {error}", stage.display()));
        // There may be one already.
        let _ = checkpoint("mark").and_then(|()| File::create_new(stage.join(DONE)));
    }
}

fn try_clear(stage: &Path, each: &mut dyn FnMut(u64, u64)) -> io::Result<()> {
    if !peek(stage)?.is_some_and(|meta| is_folder(&meta)) {
        return Ok(());
    }
    // Finish listing first, since some systems skip names while others are deleted.
    let entries: Vec<_> = fs::read_dir(stage)?.collect::<io::Result<_>>()?;
    let result = Mutex::new(Ok(()));
    let remove = |entry: &fs::DirEntry| {
        let name = entry.file_name();
        let part = name.to_str().and_then(|name| name.split_once('.'));
        let removed = match part.filter(|(index, _)| index.parse::<usize>().is_ok()) {
            Some((_, DIR)) => remove_empty(&entry.path()),
            Some((_, NEW | OLD | GONE | BACK | FLUSH)) => remove_file(&entry.path()),
            _ => Ok(()),
        };
        // One that is locked does not keep the others.
        if let Err(error) = removed {
            *threads::lock(&result) = Err(error);
        }
        Ok(())
    };
    let mut tell = |now: Progress| {
        each(now.done, now.total);
        true
    };
    // `remove` never fails.
    let _ = side_by_side(&entries, remove, CLEARING, &mut tell);
    threads::unlock(result)?;
    let done = stage.join(DONE);
    if peek(&done)?.is_some() {
        remove_file(&done)?;
    }
    remove_empty(stage)
}

/// Deletes what a virus scanner or another program held when earlier operations ended.
/// Staging without a mark may belong to an unfinished operation of another library.
fn clear_finished(root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let is_stage = entry.file_name().to_string_lossy().starts_with(STAGE);
        if is_stage && peek(&entry.path().join(DONE))?.is_some() {
            clear(&entry.path(), &mut |_, _| ());
        }
    }
    Ok(())
}

/// Does this for each of them, several at once. Links and moves mostly wait for the drive.
fn side_by_side<T: Sync>(
    items: &[T],
    work: impl Fn(&T) -> Result<()> + Sync,
    stage: &'static str,
    progress: &mut Report<'_>,
) -> Result<()> {
    let total = items.len() as u64;
    // Only this thread has the probe of a test.
    #[cfg(test)]
    if probe::is_on() {
        for (item, done) in items.iter().zip(0..) {
            report(progress, stage, done, total)?;
            work(item)?;
        }
        return Ok(());
    }
    let work = |shared: &Shared, item: &T| {
        work(item)?;
        shared.add(1);
        Ok(())
    };
    Shared::default().each(threads::FOLDER, items, work, stage, total, progress)
}

/// Inside a transaction, journal writes would vanish with it.
fn check_idle(db: &Connection) -> Result<()> {
    if db.is_autocommit() {
        return Ok(());
    }
    Err(Failure::new(
        "DATABASE_BUSY",
        "Another database change is still open. Restart Atrium and try again.",
    ))
}

/// Returns the comparison key of a safe path that is already in its final form.
fn path_key(path: &str, directory: bool) -> Option<String> {
    check_path(path, directory)
        .filter(|(display, _)| display == path)
        .map(|(_, key)| key)
}

/// Also rejects two steps for one file, and a file that is another step's folder.
fn are_valid(steps: &[Step]) -> bool {
    let mut keys = HashSet::new();
    steps.iter().all(|step| {
        let mut digests = [&step.before, &step.after].into_iter().flatten();
        step.before != step.after
            && digests.all(|digest| is_digest(digest))
            && path_key(&step.path, false).is_some_and(|key| keys.insert(key))
    }) && !keys.iter().any(|key| {
        key.match_indices('/')
            .any(|(i, _)| keys.contains(&key[..i]))
    })
}

fn is_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Removes a folder if it is real and empty. Returns whether nothing of ours is there any more. A
/// folder that something uses is no reason to stop.
fn remove_owned(root: &Path, dir: &str) -> bool {
    let removed = place(root, dir).and_then(|place| {
        remove_empty(&place.path).map_err(fault)?;
        let left = peek(&place.path).map_err(fault)?;
        Ok(!left.is_some_and(|meta| is_folder(&meta)))
    });
    removed.unwrap_or_else(|failure| {
        logs::error(format!("Folder {dir}: {}", failure.code));
        // Someone replaced a parent, so nothing beneath it is ours.
        is_obstacle(&failure)
    })
}

fn remove_if_present(path: &Path) -> Result<()> {
    if exists(path)? {
        remove_file(path).map_err(fault)?;
    }
    Ok(())
}

/// Notes that something in the parent of `path` moved.
fn touch(touched: &mut BTreeSet<PathBuf>, path: &Path) {
    touched.extend(path.parent().map(Path::to_owned));
}

fn at<T>(step: &Step, result: Result<T>) -> Result<T> {
    result.map_err(|failure| failure.about(&step.path))
}

fn is_obstacle(failure: &Failure) -> bool {
    matches!(failure.code, "TARGET_LINK" | "TARGET_NOT_DIRECTORY")
}

/// A path that filled or emptied since it was checked is someone else's change.
fn conflict(error: io::Error, explain: fn() -> Failure) -> Failure {
    match error.kind() {
        ErrorKind::AlreadyExists | ErrorKind::NotFound => explain(),
        _ => fault(error),
    }
}

fn stale() -> Failure {
    Failure::new(
        "STALE_PLAN",
        "The target changed after the preview. No game files were changed. Preview again.",
    )
}
fn changed() -> Failure {
    Failure::new(
        "TARGET_CHANGED",
        "Something else changed the target while Atrium was applying. That change was kept and the rest was undone. Preview again.",
    )
}
fn review() -> Failure {
    Failure::new(
        "NEEDS_REVIEW",
        "Some files were changed or removed outside Atrium and were left as they are. Move any edited copies elsewhere, then recover again.",
    )
}
fn bad_library() -> Failure {
    Failure::new(
        "INVALID_LIBRARY",
        "The library must be a local folder outside Data.",
    )
}
fn damaged_source(step: &Step) -> Failure {
    if step.restore {
        return damaged_backup();
    }
    Failure::new(
        "DAMAGED_OBJECT",
        "A library file is missing or damaged. Import the archive of that version again to repair it.",
    )
}
fn damaged_backup() -> Failure {
    Failure::new(
        "DAMAGED_BACKUP",
        "The saved copy of an earlier file is missing or damaged. The current file was left in place.",
    )
}
fn damaged_journal() -> Failure {
    Failure::new(
        "DAMAGED_JOURNAL",
        "The record of this operation is damaged. No files were touched.",
    )
}
