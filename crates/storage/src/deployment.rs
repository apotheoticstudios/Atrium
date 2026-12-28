//! Deploy saved profiles into an explicitly chosen test directory. The client
//! never supplies destination paths, hashes, rollback bytes or a list of writes.
mod location;
mod plan;

use crate::{
    journal, library,
    path_key::{check_path, plain_path},
    preview,
    unpack::Report,
    Failure, Progress, Result, Store, Target,
};
use location::Location;
pub(crate) use location::GAME_FILES;
#[cfg(windows)]
pub(crate) use location::{change_time, file_number, path_id};
pub use plan::DeploymentPlan;
use plan::{prepare, Prepared};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior::Immediate};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const INVALID: Failure = Failure::new(
    "DEPLOYMENT_DATA",
    "The deployment record is damaged. Restore a known good catalogue.",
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
    /// Recovery was tried, and `paths` are only the files that it could not restore. Otherwise
    /// they are every file of the operation.
    pub review: bool,
}
#[derive(Debug, Serialize)]
pub struct DeploymentState {
    pub folder: Option<String>,
    /// The chosen folder is not where it was, or something else took its place.
    pub missing: bool,
    pub deployed: Option<ProfileRef>,
    pub managed: usize,
    pub released: Vec<String>,
    pub recovery: Option<Recovery>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    Keep,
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

fn state(db: &Connection) -> Result<DeploymentState> {
    let folder: Option<String> = db
        .query_row("SELECT folder FROM deployment", [], |r| r.get(0))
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
        .query_row("SELECT id,paths FROM deployment_operation", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .optional()?;
    let recovery = if let Some((id, json)) = pending {
        let mut paths = journal::unresolved(db, &id);
        let review = !paths.is_empty();
        if !review {
            paths = serde_json::from_str(&json).map_err(|_| INVALID)?;
        }
        Some(Recovery { id, paths, review })
    } else {
        None
    };
    Ok(DeploymentState {
        missing: folder.is_some() && Location::load(db).is_err(),
        folder: folder.as_deref().map(plain_path),
        deployed,
        managed,
        released,
        recovery,
    })
}

impl Store {
    pub fn deployment_state(&mut self) -> Result<DeploymentState> {
        let tx = self.0.transaction()?;
        let view = state(&tx)?;
        tx.commit()?;
        Ok(view)
    }

    pub fn choose_target(&mut self, folder: &Path) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        idle(&tx)?;
        let current = state(&tx)?;
        if current.deployed.is_some() || current.managed > 0 {
            return Err(Failure::new(
                "TARGET_IN_USE",
                "Purge the current deployment before changing the target folder.",
            ));
        }
        let location = Location::bind(folder, &self.1)?;
        tx.execute(
            "INSERT OR REPLACE INTO deployment(singleton,folder,identity) VALUES(1,?1,?2)",
            params![location.path.to_str(), location.identity],
        )?;
        tx.execute("DELETE FROM deployment_plan", [])?;
        tx.execute("DELETE FROM created_dirs", [])?;
        let view = state(&tx)?;
        tx.commit()?;
        Ok(view)
    }

    /// Ends the deployment when its folder is gone, since nothing there can be purged or
    /// recovered. No file is touched and the backups stay in the library.
    pub fn forget_target(&mut self) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        match Location::load(&tx) {
            Err(failure) if failure.code == location::MOVED.code => (),
            Err(failure) => return Err(failure),
            Ok(_) => {
                return Err(Failure::new(
                    "TARGET_FOUND",
                    "The test folder is there. Recover or purge its deployment instead.",
                ))
            }
        }
        tx.execute_batch(
            "DELETE FROM file_journal; DELETE FROM deployment_operation;
             DELETE FROM deployment_plan; DELETE FROM managed_files;
             DELETE FROM created_dirs; DELETE FROM deployment;",
        )?;
        let view = state(&tx)?;
        tx.commit()?;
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
        let tx = self.0.transaction_with_behavior(Immediate)?;
        let id = tx.query_row("SELECT lower(hex(randomblob(16)))", [], |r| r.get(0))?;
        let work = prepare(&tx, &self.1, id, target.as_ref(), &mut progress)?;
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
            .map(|b| b.path.as_str())
            .filter(|offered| path.is_none_or(|path| path == *offered))
            .collect();
        if chosen.is_empty() {
            return Err(STALE);
        }
        let identity = &work.location.identity;
        for path in chosen {
            let key = key(path)?;
            let changed = match action {
                Resolution::Keep => {
                    tx.execute("INSERT INTO releases(identity,path_key,path,original) SELECT ?1,path_key,?2,original FROM managed_files WHERE path_key=?3",params![identity,path,key])?;
                    tx.execute("DELETE FROM managed_files WHERE path_key=?1", [&key])?
                }
                Resolution::Reclaim => tx.execute(
                    "DELETE FROM releases WHERE identity=?1 AND path_key=?2",
                    params![identity, key],
                )?,
            };
            if changed != 1 {
                return Err(STALE);
            }
        }
        tx.execute("DELETE FROM deployment_plan", [])?;
        let view = state(&tx)?;
        tx.commit()?;
        Ok(view)
    }

    pub fn apply_deployment(
        &mut self,
        id: &str,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        let work = Prepared::load(&tx, &self.1, id, &mut progress)?;
        if !work.plan.blockers.is_empty() {
            return Err(Failure::new(
                "BLOCKED",
                "Resolve all blockers and preview again.",
            ));
        }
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
        tx.commit()?;

        // The operation is durable before the first write. After process death
        // ownership still reflects the previous deployment until recovery.
        let result = (|| {
            work.location.verify()?;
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
        match result {
            Ok(view) => Ok(view),
            Err(error) => {
                // Cancelling says nothing about the files, so the next preview can stay fast.
                if error.code != "CANCELLED" {
                    for step in &steps {
                        let mut file = work.location.path.clone();
                        file.extend(step.path.split('/'));
                        preview::forget(&file);
                    }
                }
                // Do not undo a transaction SQLite already marked complete.
                if self.rollback(id, &mut progress).is_err() {
                    return Err(RECOVERY);
                }
                Err(error)
            }
        }
    }

    fn finish(&mut self, work: &Prepared, created: Vec<String>) -> Result<DeploymentState> {
        let tx = self.0.transaction_with_behavior(Immediate)?;
        let next = work.plan.next.as_ref();
        tx.execute(
            "UPDATE deployment SET profile_id=?1,revision=?2",
            params![next.map(|p| &p.id), next.map(|p| p.revision)],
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
        for dir in created {
            tx.execute("INSERT OR IGNORE INTO created_dirs(path) VALUES(?1)", [dir])?;
        }
        let mut obsolete = vec![];
        if next.is_none() {
            let mut dirs =
                tx.prepare("SELECT path FROM created_dirs ORDER BY length(path) DESC")?;
            obsolete = dirs
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            tx.execute("DELETE FROM created_dirs", [])?;
        }
        clear_operation(&tx, &work.plan.id)?;
        let view = state(&tx)?;
        tx.commit()?;
        if !obsolete.is_empty() && work.location.verify().is_ok() {
            journal::cleanup(&work.location.path, &obsolete);
        }
        Ok(view)
    }

    /// Cannot be stopped, so the answers of `progress` do not matter.
    pub fn recover_deployment(
        &mut self,
        id: &str,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<DeploymentState> {
        let _guard = library::lock(&self.1)?;
        self.rollback(id, &mut progress)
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
        journal::rollback(&self.0, &self.1, &location.path, id, progress)?;
        location.verify()?;
        let tx = self.0.transaction_with_behavior(Immediate)?;
        clear_operation(&tx, id)?;
        let view = state(&tx)?;
        tx.commit()?;
        Ok(view)
    }
}

fn clear_operation(db: &Connection, id: &str) -> Result<()> {
    db.execute("DELETE FROM file_journal WHERE id=?1", [id])?;
    if db.execute("DELETE FROM deployment_operation WHERE id=?1", [id])? != 1 {
        return Err(STALE);
    }
    Ok(())
}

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

    #[test]
    fn existing_v3_catalogue_migrates_without_changing_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("v3.db");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch(include_str!("schema.sql")).unwrap();
        conn.execute_batch(include_str!("sample.sql")).unwrap();
        conn.execute_batch(include_str!("library.sql")).unwrap();
        conn.execute_batch(include_str!("priority.sql")).unwrap();
        drop(conn);
        let mut fresh = Store::open_sample(&tmp.path().join("fresh.db")).unwrap();
        let before = fresh.execute(Action::Load).unwrap();
        let mut store = Store::open(&db).unwrap();
        assert_eq!(store.execute(Action::Load).unwrap(), before);
        assert!(store.deployment_state().unwrap().folder.is_none());
    }
}
