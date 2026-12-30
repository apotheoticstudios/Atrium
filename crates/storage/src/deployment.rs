//! Deploy saved profiles into an explicitly chosen test directory. The client
//! never supplies destination paths, hashes, rollback bytes or a list of writes.
mod location;
mod plan;
mod settings;

use crate::{
    events::{FileChange, Happened},
    journal,
    launcher::{is_game, version_stopped},
    library,
    logs::{self, Level, Source},
    path_key::{check_path, plain_path},
    preview,
    unpack::Report,
    Failure, Inspect, Progress, Result, Store, Target,
};
pub(crate) use location::on_one_drive;
use location::Location;
#[cfg(windows)]
pub(crate) use location::{change_time, file_number, path_id};
pub(crate) use location::{is_reserved, GAME_FILES};
pub(crate) use plan::free;
pub use plan::DeploymentPlan;
use plan::{prepare, Prepared};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior::Immediate};
use serde::{Deserialize, Serialize};
use serde_json::json;
use settings::{is_text, Settings};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const INVALID: Failure = Failure::new(
    "DEPLOYMENT_DATA",
    "The deployment record is damaged. The files that it replaced are still in the backups folder of the library.",
);
const STALE: Failure = Failure::new(
    "STALE_PLAN",
    "The folder, profile or preview changed. Create a fresh preview.",
);
const RECOVERY: Failure = Failure::new(
    "RECOVERY_REQUIRED",
    "A deployment was interrupted. Review the affected files and run recovery before continuing.",
);

#[derive(Debug, Serialize)]
pub struct ProfileRef {
    pub id: String,
    pub name: String,
    pub revision: i64,
}
#[derive(Debug, Serialize)]
pub struct Recovery {
    pub id: String,
    pub paths: Vec<String>,
    /// It was a purge, or a deployment of a profile that a restored backup does not have.
    pub purge: bool,
    /// Recovery was tried, and `paths` are only the files that it could not restore. Otherwise
    /// they are every file of the operation.
    pub review: bool,
}
#[derive(Debug, Serialize)]
pub struct DeploymentState {
    pub folder: Option<String>,
    /// The folder is the one of Skyrim itself. Any other one stands in for Data.
    pub game: bool,
    /// The chosen folder is not where it was, or something else took its place.
    pub missing: bool,
    pub deployed: Option<ProfileRef>,
    pub managed: usize,
    pub released: Vec<String>,
    /// A new deployment of the same revision puts some files elsewhere.
    pub outdated: bool,
    pub recovery: Option<Recovery>,
}
impl DeploymentState {
    /// Whether the files of this profile are in the folder as they are now.
    pub(crate) fn has(&self, target: &Target) -> bool {
        let deployed = self.deployed.as_ref();
        deployed.is_some_and(|p| p.id == target.id && p.revision == target.revision)
            && !self.outdated
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    /// A purge leaves the changed file there.
    Keep,
    /// A deployment replaces or removes it.
    Reclaim,
}

fn key(path: &str) -> Result<String> {
    check_path(path, false)
        .filter(|(p, _)| p == path)
        .map(|(_, k)| k)
        .ok_or(INVALID)
}
pub(super) fn idle(db: &Connection) -> Result<()> {
    if db.query_row(
        "SELECT EXISTS(SELECT 1 FROM deployment_operation) OR EXISTS(SELECT 1 FROM file_journal)",
        [],
        |r| r.get::<_, bool>(0),
    )? {
        return Err(RECOVERY);
    }
    Ok(())
}
pub(super) fn protect(db: &Connection, id: &str, delete: bool) -> Result<()> {
    if delete
        && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM deployment WHERE profile_id=?1)",
            [id],
            |r| r.get::<_, bool>(0),
        )?
    {
        return Err(Failure::new(
            "DEPLOYED",
            "Deploy a different profile or purge before deleting this profile.",
        ));
    }
    // An app in another process can read the catalogue while files are being
    // written. Prevent changes to either side of a pending operation.
    if db.query_row("SELECT EXISTS(SELECT 1 FROM deployment_operation WHERE profile_id=?1 OR EXISTS(SELECT 1 FROM deployment WHERE profile_id=?1))",[id],|r|r.get::<_,bool>(0))? {
        return Err(RECOVERY)
    }
    Ok(())
}

/// A deployment manages this path again, whatever is `there` now. That goes to the backups like any
/// file of a mod that is not in the library. The original stays the one from before the first mod,
/// unless it is lost.
fn reclaim(
    tx: &Connection,
    library: &Path,
    identity: &str,
    key: &str,
    there: Option<&String>,
) -> Result<usize> {
    let of = params![identity, key];
    tx.execute("INSERT OR IGNORE INTO managed_files(path_key,path,digest,original) SELECT path_key,path,'',original FROM releases WHERE identity=?1 AND path_key=?2", of)?;
    tx.execute("DELETE FROM releases WHERE identity=?1 AND path_key=?2", of)?;
    let sql = "SELECT original FROM managed_files WHERE path_key=?1";
    let mut original: Option<String> = tx.query_row(sql, [key], |r| r.get(0))?;
    if original
        .as_ref()
        .is_some_and(|o| !preview::verified_backup(library, o))
    {
        original = there.cloned();
    }
    let sql = "UPDATE managed_files SET digest=?2,original=?3 WHERE path_key=?1";
    let there = there.map(String::as_str).unwrap_or_default();
    Ok(tx.execute(sql, params![key, there, original])?)
}

/// Whether the files of a deployment are in place. None if it still waits for recovery.
pub(super) fn ended(db: &Connection, operation: &str) -> Option<bool> {
    let sql = "SELECT EXISTS(SELECT 1 FROM deployment WHERE operation=?1)
        WHERE NOT EXISTS(SELECT 1 FROM deployment_operation WHERE id=?1)";
    db.query_row(sql, [operation], |r| r.get(0)).ok()
}

fn state(db: &Connection, library: &Path) -> Result<DeploymentState> {
    let target = db
        .query_row("SELECT folder,game FROM deployment", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?))
        })
        .optional()?;
    let deployed = db
        .query_row(
            "SELECT p.id,p.name,d.revision FROM deployment d JOIN profiles p ON p.id=d.profile_id",
            [],
            |r| {
                Ok(ProfileRef {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    revision: r.get(2)?,
                })
            },
        )
        .optional()?;
    let managed = db.query_row("SELECT COUNT(*) FROM managed_files", [], |r| r.get(0))?;
    let mut q =
        db.prepare("SELECT path FROM releases JOIN deployment USING(identity) ORDER BY path_key")?;
    let released = q
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let pending = db
        .query_row(
            "SELECT id,paths,profile_id IS NULL FROM deployment_operation",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get(2)?)),
        )
        .optional()?;
    let recovery = if let Some((id, json, purge)) = pending {
        let mut paths = journal::unresolved(db, &id);
        let review = !paths.is_empty();
        if !review {
            paths = serde_json::from_str(&json).map_err(|_| INVALID)?;
        }
        Some(Recovery {
            id,
            paths,
            purge,
            review,
        })
    } else {
        None
    };
    let game = target.as_ref().is_some_and(|(_, game)| *game);
    Ok(DeploymentState {
        missing: target.is_some() && Location::load(db).is_err(),
        game,
        outdated: preview::misplaced(db, library, if game { "data/" } else { "" })?,
        folder: target.map(|(folder, _)| plain_path(&folder)),
        deployed,
        managed,
        released,
        recovery,
    })
}

/// A file in the Data folder of the game.
pub(crate) enum InData {
    /// It belongs to the game, or something else than Atrium put it there.
    Own,
    /// A deployment put it there, in the place of the file that this is a copy of.
    Placed(Option<PathBuf>),
}

impl Store {
    /// `key` is a key in Data.
    pub(crate) fn in_data(&self, key: &str) -> Result<InData> {
        let sql = "SELECT original FROM managed_files
            WHERE path_key='data/'||?1 AND EXISTS(SELECT 1 FROM deployment WHERE game)";
        let mut query = self.0.prepare_cached(sql)?;
        let placed = query.query_row([key], |r| r.get::<_, Option<String>>(0));
        Ok(match placed.optional()? {
            None => InData::Own,
            Some(original) => {
                let backups = self.1.join("backups");
                InData::Placed(original.map(|digest| backups.join(digest)))
            }
        })
    }

    /// The program of Skyrim, if the mods are in its folder.
    pub fn deployed_game(&self) -> Result<Option<PathBuf>> {
        let sql = "SELECT folder FROM deployment WHERE game AND profile_id IS NOT NULL";
        let folder = self.0.query_row(sql, [], |r| r.get::<_, String>(0));
        Ok(folder
            .optional()?
            .map(|f| Path::new(&f).join(GAME_FILES[0])))
    }

    pub fn deployment_state(&mut self) -> Result<DeploymentState> {
        let tx = self.0.transaction()?;
        let view = state(&tx, &self.1)?;
        tx.commit()?;
        Ok(view)
    }

    /// Makes a folder that stands in for Data the target.
    pub fn choose_target(&mut self, folder: &Path) -> Result<DeploymentState> {
        self.bind(folder, false)
    }

    /// Makes the selected Skyrim the target. Whoever tests this on Windows has to build Atrium with
    /// the feature `game-folder`.
    pub fn choose_game(&mut self) -> Result<DeploymentState> {
        if !cfg!(any(test, feature = "game-folder")) {
            return Err(Failure::new(
                "GAME_DISABLED",
                "This version of Atrium does not change Skyrim itself yet. Choose a separate test folder.",
            ));
        }
        let game = self.selected_game()?;
        let game = game.filter(|game| game.valid && game.source != "demo");
        let game = game.ok_or(Failure::new(
            "NO_GAME",
            "Choose your Skyrim folder in Launcher first.",
        ))?;
        self.bind(Path::new(&game.folder), true)
    }

    fn bind(&mut self, folder: &Path, game: bool) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        let catalogue = self.catalogue();
        let tx = self.0.transaction_with_behavior(Immediate)?;
        idle(&tx)?;
        let current = state(&tx, &self.1)?;
        if current.deployed.is_some() || current.managed > 0 {
            return Err(Failure::new(
                "TARGET_IN_USE",
                "Purge the current deployment before changing the target folder.",
            ));
        }
        let location = Location::bind(folder, &self.1, &catalogue, game)?;
        tx.execute(
            "INSERT OR REPLACE INTO deployment(singleton,folder,identity,game) VALUES(1,?1,?2,?3)",
            params![location.path.to_str(), location.identity, location.game],
        )?;
        tx.execute("DELETE FROM deployment_plan", [])?;
        tx.execute("DELETE FROM created_dirs", [])?;
        let view = state(&tx, &self.1)?;
        tx.commit()?;
        let folder = view.folder.as_deref().unwrap_or_default();
        self.2.add("target", folder, None, json!({ "game": game }));
        Ok(view)
    }

    /// Ends the deployment when its folder is gone, since nothing there can be purged or
    /// recovered. No file is touched and the backups stay in the library.
    pub fn forget_target(&mut self) -> Result<DeploymentState> {
        let guard = library::lock(&self.1)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        match Location::load(&tx) {
            Err(failure) if failure.code == location::MOVED.code => (),
            Err(failure) => return Err(failure),
            Ok(_) => {
                return Err(Failure::new(
                    "TARGET_FOUND",
                    "The target folder is there. Recover or purge its deployment instead.",
                ))
            }
        }
        let old = state(&tx, &self.1)?;
        tx.execute_batch(
            "DELETE FROM file_journal; DELETE FROM deployment_operation;
             DELETE FROM deployment_plan; DELETE FROM managed_files;
             DELETE FROM created_dirs; DELETE FROM deployment;",
        )?;
        let view = state(&tx, &self.1)?;
        tx.commit()?;
        let details = json!({ "managed": old.managed, "deployed": old.deployed });
        let folder = old.folder.unwrap_or_default();
        self.2.add("forget", &folder, None, details);
        drop(guard);
        self.leave_game();
        Ok(view)
    }

    /// Answering false to `progress` stops this and `resolve_deployment` at any time, and
    /// `apply_deployment` until the first file moves. The folder is then as it was before.
    pub fn preview_deployment(
        &mut self,
        target: Option<Target>,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<DeploymentPlan> {
        let _guard = library::lock(&self.1)?;
        preview::recall(&self.2);
        let mut healed = false;
        let (tx, work) = loop {
            let tx = self.0.transaction_with_behavior(Immediate)?;
            let id = tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
            let work = prepare(&tx, &self.1, id, target.as_ref(), &mut progress);
            // Even if this was stopped, it need not read the same files again.
            preview::remember(&self.2);
            let work = work?;
            if healed || work.suspects.is_empty() {
                break (tx, work);
            }
            drop(tx);
            self.heal(&work.suspects, &mut progress)?;
            healed = true;
        };
        tx.execute("INSERT OR REPLACE INTO deployment_plan(singleton,id,profile_id,revision,fingerprint) VALUES(1,?1,?2,?3,?4)",
            params![work.plan.id,target.as_ref().map(|p|&p.id),target.as_ref().map(|p|p.revision),work.fingerprint()?])?;
        tx.commit()?;
        Ok(work.plan)
    }

    /// Settles one path of the previewed plan, or every path that offers this action.
    pub fn resolve_deployment(
        &mut self,
        id: &str,
        path: Option<&str>,
        action: Resolution,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        let work = Prepared::load(&tx, &self.1, id, &mut progress)?;
        let offered = work
            .plan
            .blockers
            .iter()
            .filter(|b| b.action == Some(action));
        let chosen: Vec<_> = offered
            .filter(|b| path.is_none_or(|path| path == b.path))
            .collect();
        if chosen.is_empty() {
            return Err(STALE);
        }
        let identity = &work.location.identity;
        for issue in &chosen {
            let (path, key) = (&issue.path, key(&issue.path)?);
            let changed = match action {
                Resolution::Keep => {
                    tx.execute("INSERT INTO releases(identity,path_key,path,original) SELECT ?1,path_key,?2,original FROM managed_files WHERE path_key=?3",params![identity,path,key])?;
                    tx.execute("DELETE FROM managed_files WHERE path_key=?1", [&key])?
                }
                Resolution::Reclaim => {
                    reclaim(&tx, &self.1, identity, &key, issue.actual.as_ref())?
                }
            };
            if changed != 1 {
                return Err(STALE);
            }
        }
        tx.execute("DELETE FROM deployment_plan", [])?;
        let view = state(&tx, &self.1)?;
        tx.commit()?;
        let paths: Vec<_> = chosen.iter().take(100).map(|b| &b.path).collect();
        let details = json!({ "action": action, "count": chosen.len(), "paths": paths });
        let folder = view.folder.as_deref().unwrap_or_default();
        self.2.add("resolve", folder, None, details);
        Ok(view)
    }

    /// Files that a purge or an older version of Atrium left in the game because something had
    /// changed them, and that no mod of the deployed profile has. Each with what it is now.
    pub(crate) fn left_over(
        &self,
        profile: &str,
        files: &[preview::PreviewFile],
        progress: &mut Report<'_>,
    ) -> Result<BTreeMap<String, String>> {
        let sql = "SELECT r.path_key,r.path,r.original FROM releases r JOIN deployment d
            USING(identity) WHERE d.profile_id=?1";
        let mut find = self.0.prepare(sql)?;
        let rows = find.query_map([profile], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        let mut rows =
            rows.collect::<rusqlite::Result<BTreeMap<String, (String, Option<String>)>>>()?;
        let Some(location) = Location::load(&self.0).ok().filter(|_| !rows.is_empty()) else {
            return Ok(BTreeMap::new());
        };
        for file in files {
            rows.remove(&match file.key.strip_prefix(preview::ROOT) {
                Some(beside) if location.game => beside.to_owned(),
                None if location.game => format!("data/{}", file.key),
                _ => file.key.clone(),
            });
        }
        // Without its backup, nobody can say what was there before.
        rows.retain(|_, (_, original)| {
            let original = original.as_ref();
            original.is_none_or(|digest| preview::verified_backup(&self.1, digest))
        });
        let paths = rows.iter().map(|(key, (path, _))| (key, path));
        let now = preview::observe_paths(&location.path, paths, progress)?.files;
        let now = now.into_iter().filter_map(|file| {
            let (path, original) = rows.remove(&file.key)?;
            let there = file
                .before_digest
                .filter(|now| Some(now) != original.as_ref())?;
            Some((path, there))
        });
        Ok(now.collect())
    }

    /// Lets the next deployment move such files to the backups and give back what was there.
    pub fn take_out(&mut self, target: &Target, paths: &[String]) -> Result<()> {
        let request = Inspect {
            target: target.clone(),
            draft: None,
        };
        let analysis = self.inspect(request, None)?.analysis;
        let files = analysis.map(|analysis| analysis.files).unwrap_or_default();
        let _guard = library::lock(&self.1)?;
        idle(&self.0)?;
        let location = Location::load(&self.0)?;
        location.check_idle()?;
        let now = self.left_over(&target.id, &files, &mut |_| true)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        for path in paths {
            let there = now.get(path).ok_or(STALE)?;
            reclaim(&tx, &self.1, &location.identity, &key(path)?, Some(there))?;
        }
        tx.execute("DELETE FROM deployment_plan", [])?;
        tx.commit()?;
        let named = &paths[..paths.len().min(100)];
        let details =
            json!({ "action": Resolution::Reclaim, "count": paths.len(), "paths": named });
        let folder = plain_path(&location.path.to_string_lossy());
        self.2.add("resolve", &folder, Some(target), details);
        Ok(())
    }

    pub fn apply_deployment(
        &mut self,
        id: &str,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<DeploymentState> {
        let guard = library::lock(&self.1)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        preview::recall(&self.2);
        let work = Prepared::load(&tx, &self.1, id, &mut progress)?;
        if !work.plan.blockers.is_empty() {
            return Err(Failure::new(
                "BLOCKED",
                "Resolve all blockers and preview again.",
            ));
        }
        work.location.check_idle()?;
        let steps = work.steps()?;
        let paths: Vec<_> = steps.iter().map(|s| &s.path).collect();
        tx.execute(
            "INSERT INTO deployment_operation(singleton,id,profile_id,paths) VALUES(1,?1,?2,?3)",
            params![
                id,
                work.plan.next.as_ref().map(|p| &p.id),
                serde_json::to_string(&paths).map_err(|_| INVALID)?
            ],
        )?;
        tx.execute("DELETE FROM deployment_plan", [])?;
        let profile = work.plan.next.as_ref().or(work.plan.current.as_ref());
        let name = profile.map_or("", |profile| &profile.name);
        let target = profile.map(|profile| Target {
            id: profile.id.clone(),
            revision: profile.revision,
        });
        let mut event = self.2.begin(work.plan.kind, name, target.as_ref());
        event.detail("folder", json!(work.plan.folder));
        let changes = work.plan.changes.iter().filter(|c| c.before != c.after);
        event.files(Some(id), changes.map(FileChange::from));
        if let Err(error) = tx.commit() {
            return event.end(Err(error.into()));
        }

        // The operation is durable before the first write. After process death
        // ownership still reflects the previous deployment until recovery.
        let result = (|| {
            work.location.verify()?;
            let changed = work.settings.changed();
            journal::preserve(&self.1, &work.location.path, changed)?;
            let created = journal::execute(
                &self.0,
                &self.1,
                &work.location.path,
                id,
                &steps,
                &mut progress,
            )?;
            work.location.verify()?;
            self.finish(&work, created)
        })();
        preview::remember(&self.2);
        match result {
            Ok(view) => {
                let view = event.end(Ok(view));
                drop(guard);
                if work.plan.next.is_none() {
                    self.leave_game();
                }
                view
            }
            Err(error) => {
                // Cancelling says nothing about the files, so the next preview can stay fast.
                if error.code != "CANCELLED" {
                    let files = steps.iter().map(|step| {
                        let mut file = work.location.path.clone();
                        file.extend(step.path.split('/'));
                        file
                    });
                    preview::forget(&self.2, files);
                }
                // Do not undo a transaction SQLite already marked complete.
                if self.rollback(id, &mut progress).is_err() {
                    logs::error(format!("Deployment: {}: {}", error.code, error.message));
                    return event.end(Err(RECOVERY));
                }
                event.end(Err(error))
            }
        }
    }

    fn finish(&mut self, work: &Prepared, created: Vec<String>) -> Result<DeploymentState> {
        let tx = self.0.transaction_with_behavior(Immediate)?;
        let next = work.plan.next.as_ref();
        tx.execute(
            "UPDATE deployment SET profile_id=?1,revision=?2,operation=?3",
            params![next.map(|p| &p.id), next.map(|p| p.revision), work.plan.id],
        )?;
        tx.execute("DELETE FROM managed_files", [])?;
        {
            let mut q = tx.prepare(
                "INSERT INTO managed_files(path_key,path,digest,original) VALUES(?1,?2,?3,?4)",
            )?;
            for (key, f) in &work.files {
                q.execute(params![key, f.path, f.digest, f.original])?;
            }
        }
        work.settings.save(&tx)?;
        remember_folders(&tx, &created)?;
        clear_operation(&tx, &work.plan.id)?;
        let view = state(&tx, &self.1)?;
        tx.commit()?;
        let paths: Vec<_> = work.settings.changed().map(|(path, _)| &**path).collect();
        if !paths.is_empty() {
            let some = paths.iter().take(5).copied().collect::<Vec<_>>().join(", ");
            let text = format!("Kept {} settings files of the game: {some}", paths.len());
            logs::write(Level::Info, Source::Atrium, text);
        }
        self.clear_folders();
        self.note_outside();
        Ok(view)
    }

    /// Removes the folders that Atrium made in the target and that no deployed file needs. Skyrim
    /// crashes at the start if the path of one is too long, even if it is empty. Those that are
    /// still there stay on the list, because something uses them or has a file in them, or because
    /// Atrium ended before. For callers that hold the library lock.
    pub(crate) fn clear_folders(&self) {
        let clear = || -> Result<()> {
            let mut find = self.0.prepare("SELECT path FROM created_dirs")?;
            let dirs = find.query_map([], |r| r.get::<_, String>(0))?;
            let dirs = dirs.collect::<rusqlite::Result<Vec<_>>>()?;
            if dirs.is_empty() {
                return Ok(());
            }
            idle(&self.0)?;
            let location = Location::load(&self.0)?;
            // All keys below a folder come between these two.
            let sql = "SELECT 1 FROM managed_files WHERE path_key>?1||'/' AND path_key<?1||'0'";
            let mut needed = self.0.prepare(sql)?;
            let mut unused = Vec::new();
            for dir in dirs {
                let (_, key) = check_path(&dir, true).ok_or(INVALID)?;
                if !needed.exists([key])? {
                    unused.push(dir);
                }
            }
            let gone = journal::cleanup(&location.path, &unused);
            let tx = self.0.unchecked_transaction()?;
            for dir in gone {
                tx.execute("DELETE FROM created_dirs WHERE path=?1", [dir])?;
            }
            Ok(tx.commit()?)
        };
        if let Err(failure) = clear() {
            logs::error(format!("Empty folders: {}", failure.code));
        }
    }

    /// Cannot be stopped, so the answers of `progress` do not matter.
    pub fn recover_deployment(
        &mut self,
        id: &str,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        let sql = "SELECT name FROM profiles
            WHERE id=(SELECT profile_id FROM deployment_operation WHERE id=?1)";
        let name: Option<String> = self.0.query_row(sql, [id], |r| r.get(0)).optional()?;
        let event = self.2.begin("recover", &name.unwrap_or_default(), None);
        let result = self.rollback(id, &mut progress);
        if result.is_ok() {
            self.2.undone(id);
        }
        event.end(result)
    }

    fn rollback(&mut self, id: &str, progress: &mut Report<'_>) -> Result<DeploymentState> {
        if !self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM deployment_operation WHERE id=?1)",
            [id],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(STALE);
        }
        let location = Location::load(&self.0)?;
        location.check_idle()?;
        let mut undo = || journal::rollback(&self.0, &self.1, &location.path, id, progress);
        let mut undone = undo();
        if undone.as_ref().is_err_and(|f| f.code == "DAMAGED_BACKUP") {
            self.heal(&journal::needed(&self.0, id)?, &mut |_| true)?;
            undone = undo();
        }
        let left = undone?;
        location.verify()?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        remember_folders(&tx, &left)?;
        clear_operation(&tx, id)?;
        let view = state(&tx, &self.1)?;
        tx.commit()?;
        self.clear_folders();
        self.note_outside();
        Ok(view)
    }
}

impl From<&plan::Change> for FileChange {
    fn from(change: &plan::Change) -> Self {
        Self {
            path: change.path.clone(),
            kind: match (&change.before, &change.after) {
                (None, _) => Happened::Added,
                (_, None) => Happened::Removed,
                _ => Happened::Changed,
            },
            before: change.before.clone(),
            after: change.after.clone(),
            bytes: None,
            written: None,
            source: change.source.clone(),
            from: None,
        }
    }
}

fn remember_folders(db: &Connection, dirs: &[String]) -> Result<()> {
    let mut add = db.prepare("INSERT OR IGNORE INTO created_dirs(path) VALUES(?1)")?;
    for dir in dirs {
        add.execute([dir])?;
    }
    Ok(())
}
fn clear_operation(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM file_journal WHERE id=?1", [id])?;
    if db.execute("DELETE FROM deployment_operation WHERE id=?1", [id])? != 1 {
        return Err(STALE);
    }
    Ok(())
}

#[cfg(test)]
mod game_tests;
#[cfg(test)]
mod gone_tests;
#[cfg(test)]
mod restart {
    use super::*;
    use crate::Action;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn digest(bytes: &[u8]) -> String {
        crate::unpack::hex(Sha256::new_with_prefix(bytes))
    }

    // Simulate losing the process after successful file writes, just before
    // publishing the ownership transaction. Reopen from disk for every repair.
    #[test]
    fn recovery_preserves_unknown_bytes_then_restores_the_previous_deployment() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("test.db");
        let data = tmp.path().join("Data");
        fs::create_dir(&data).unwrap();
        let file = data.join("stone.dds");
        fs::write(&file, b"SNOW").unwrap();
        let mut s = Store::open(&db).unwrap();
        s.choose_target(&data).unwrap();
        let (base, snow, oak) = (digest(b"BASE"), digest(b"SNOW"), digest(b"OAK"));
        let blobs = s.1.join("blobs");
        fs::write(blobs.join(&oak), b"OAK").unwrap();
        // The deployed version was removed, but this file of it was locked at the time.
        fs::write(blobs.join(&snow), b"SNOW").unwrap();
        let removal = s.1.join("staging/remove-version");
        fs::create_dir_all(&removal).unwrap();
        fs::write(removal.join("objects"), &snow).unwrap();
        s.0.execute("UPDATE deployment SET profile_id='default',revision=1", [])
            .unwrap();
        s.0.execute(
            "INSERT INTO managed_files VALUES('stone.dds','stone.dds',?1,?2)",
            params![snow, base],
        )
        .unwrap();
        let id = "a123456789abcdef0123456789abcdef";
        s.0.execute(
            "INSERT INTO deployment_operation VALUES(1,?1,'default','[\"stone.dds\"]')",
            [id],
        )
        .unwrap();
        let step = journal::Step {
            path: "stone.dds".into(),
            before: Some(snow.clone()),
            after: Some(oak),
            restore: false,
            from_mod: true,
            link: true,
        };
        journal::execute(&s.0, &s.1, &data, id, &[step], &mut |_| true).unwrap();
        drop(s);
        assert_eq!(fs::read(&file).unwrap(), b"OAK");
        fs::write(&file, b"UNEXPECTED").unwrap();
        let mut reopened = Store::open(&db).unwrap();
        assert_eq!(
            reopened.deployment_state().unwrap().recovery.unwrap().id,
            id
        );
        assert!(reopened.recover_deployment(id, |_| true).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"UNEXPECTED");
        let left = reopened.deployment_state().unwrap().recovery.unwrap();
        assert!(left.review && left.paths == ["stone.dds"]);
        drop(reopened);
        fs::write(&file, b"OAK").unwrap();
        let mut repaired = Store::open(&db).unwrap();
        // Recovery has to finish, whatever the answer.
        let mut stages = Vec::new();
        let state = repaired
            .recover_deployment(id, |progress| {
                assert!(!progress.cancellable);
                stages.push(progress.stage);
                false
            })
            .unwrap();
        assert_eq!(stages, ["Restoring files", "Cleaning up"]);
        assert!(state.recovery.is_none());
        assert_eq!(state.deployed.unwrap().id, "default");
        assert_eq!(fs::read(&file).unwrap(), b"SNOW");
        assert_eq!(
            repaired
                .0
                .query_row("SELECT original FROM managed_files", [], |r| r
                    .get::<_, String>(0))
                .unwrap(),
            base
        );
        assert!(repaired.recover_deployment(id, |_| true).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"SNOW");
        // Now that nothing needs it any more, the next start deletes it.
        assert!(blobs.join(&snow).exists());
        drop(repaired);
        Store::open(&db).unwrap();
        assert!(!blobs.join(&snow).exists());
    }

    /// Undoing a purge needs the file of the mod, which a tool changed through its link.
    #[test]
    fn recovery_repairs_the_library_from_the_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("Data");
        fs::create_dir(&data).unwrap();
        let zip = tmp.path().join("Oak.zip");
        let mut writer = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        writer.start_file("meshes/oak.nif", options).unwrap();
        std::io::Write::write_all(&mut writer, b"TREE").unwrap();
        writer.finish().unwrap();
        let mut s = Store::open(&tmp.path().join("test.db")).unwrap();
        let details = crate::Metadata {
            name: "Oak".into(),
            version: "1".into(),
            category: String::new(),
            author: String::new(),
        };
        s.import_zip(&zip, details, |_| true).unwrap();
        s.choose_target(&data).unwrap();
        fs::write(data.join("oak.nif"), b"TREE").unwrap();
        let id = "a123456789abcdef0123456789abcdef";
        let sql = "INSERT INTO deployment_operation VALUES(1,?1,NULL,'[\"oak.nif\"]')";
        s.0.execute(sql, [id]).unwrap();
        let step = journal::Step {
            path: "oak.nif".into(),
            before: Some(digest(b"TREE")),
            after: None,
            restore: false,
            from_mod: true,
            link: false,
        };
        journal::execute(&s.0, &s.1, &data, id, &[step], &mut |_| true).unwrap();
        assert!(!data.join("oak.nif").exists());
        fs::write(s.1.join("blobs").join(digest(b"TREE")), b"EDIT").unwrap();
        s.recover_deployment(id, |_| false).unwrap();
        assert_eq!(fs::read(data.join("oak.nif")).unwrap(), b"TREE");
    }

    #[test]
    fn existing_v3_catalogue_migrates_without_changing_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("v3.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(include_str!("schema.sql")).unwrap();
        conn.execute_batch(include_str!("sample.sql")).unwrap();
        conn.execute_batch(include_str!("library.sql")).unwrap();
        conn.execute_batch(include_str!("priority.sql")).unwrap();
        let mods = |db: &Connection| -> Vec<(String, String, String, bool)> {
            let sql = "SELECT p.name,v.name||v.version,position,enabled FROM profiles p
                JOIN profile_mods ON profile_id=p.id JOIN variants v ON v.id=variant_id";
            let mut find = db.prepare(sql).unwrap();
            let rows = find.query_map([], |r| {
                let place: i64 = r.get(2)?;
                Ok((r.get(0)?, r.get(1)?, place.to_string(), r.get(3)?))
            });
            rows.unwrap().collect::<rusqlite::Result<_>>().unwrap()
        };
        let before = mods(&conn);
        assert!(!before.is_empty());
        drop(conn);
        let mut store = Store::open(&db).unwrap();
        assert_eq!(mods(&store.0), before);
        assert_eq!(store.execute(Action::Load).unwrap().profiles.len(), 2);
        assert!(store.deployment_state().unwrap().folder.is_none());
    }
}
