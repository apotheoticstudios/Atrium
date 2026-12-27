use super::*;
use crate::{
    check, priority, read_rows,
    unpack::{self, hex},
};
use sha2::{Digest, Sha256};
use std::io::{self, BufWriter, Write};

// Large profiles can list hundreds of thousands of paths. Hash the serialised
// plan incrementally instead of keeping a second copy of it in memory.
#[derive(Default)]
struct PlanHasher(Sha256);
impl Write for PlanHasher {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.update(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
use std::collections::{BTreeMap, BTreeSet, HashMap};

const BACKUPS: &str = "Checking backups";

#[derive(Debug, Serialize)]
pub(super) struct Owned {
    pub path: String,
    pub digest: String,
    pub original: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DeploymentPlan {
    pub id: String,
    pub kind: &'static str,
    pub folder: String,
    pub current: Option<ProfileRef>,
    pub next: Option<ProfileRef>,
    pub changes: Vec<Change>,
    pub blockers: Vec<Issue>,
}

#[derive(Debug, Serialize)]
pub struct Change {
    pub path: String,
    pub operation: &'static str,
    pub before: Option<String>,
    pub after: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Issue {
    pub code: String,
    pub path: String,
    pub message: String,
    pub expected: Option<String>,
    pub actual: Option<String>,
    pub action: Option<Resolution>,
}

impl From<preview::Blocker> for Issue {
    fn from(b: preview::Blocker) -> Self {
        Self {
            code: b.code,
            path: b.path,
            message: b.message,
            expected: None,
            actual: None,
            action: None,
        }
    }
}

pub(super) struct Prepared {
    pub plan: DeploymentPlan,
    pub location: Location,
    pub files: BTreeMap<String, Owned>,
}

impl Prepared {
    pub fn steps(&self) -> Result<Vec<journal::Step>> {
        self.plan
            .changes
            .iter()
            .filter(|c| c.before != c.after)
            .map(|c| {
                let next = self.files.get(&key(&c.path)?);
                Ok(journal::Step {
                    path: c.path.clone(),
                    before: c.before.clone(),
                    after: c.after.clone(),
                    restore: c.operation == "restore",
                    // Files that no mod supplies any more were managed and never hold an original.
                    from_mod: next.is_none_or(|file| file.original != c.before),
                })
            })
            .collect()
    }

    // The client returns only the random id. Recompute the entire proposal under
    // lock and compare it to what the user saw, including no-op files and issues.
    pub fn fingerprint(&self) -> Result<String> {
        let mut hash = PlanHasher::default();
        let mut out = BufWriter::new(&mut hash);
        serde_json::to_writer(
            &mut out,
            &(&self.location.identity, &self.plan, &self.files),
        )
        .map_err(|_| INVALID)?;
        out.flush()?;
        drop(out);
        Ok(hex(hash.0))
    }

    pub fn load(
        tx: &Connection,
        library: &Path,
        id: &str,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Self> {
        let (target, expected) = tx
            .query_row(
                "SELECT profile_id,revision,fingerprint FROM deployment_plan WHERE id=?1",
                [id],
                |row| {
                    let current: Option<String> = row.get(0)?;
                    let revision: Option<i64> = row.get(1)?;
                    Ok((
                        current
                            .zip(revision)
                            .map(|(id, revision)| Target { id, revision }),
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?
            .ok_or(STALE)?;
        let rebuilt = prepare(tx, library, id.to_owned(), target.as_ref(), progress)?;
        if rebuilt.fingerprint()? != expected {
            return Err(STALE);
        }
        Ok(rebuilt)
    }
}

fn owned(db: &Connection) -> Result<BTreeMap<String, Owned>> {
    let mut q = db.prepare("SELECT path_key,path,digest,original FROM managed_files")?;
    let items = q.query_map([], |r| {
        Ok((
            r.get(0)?,
            Owned {
                path: r.get(1)?,
                digest: r.get(2)?,
                original: r.get(3)?,
            },
        ))
    })?;
    Ok(items.collect::<rusqlite::Result<_>>()?)
}

// If a new folder has not yet been created, all providers need the same
// spelling even on a case-sensitive disk. Existing disk names take precedence.
fn align(path: &str, key: &str, dirs: &mut HashMap<String, String>) -> String {
    let mut parts = path.split('/').map(str::to_owned).collect::<Vec<_>>();
    for (i, (offset, _)) in key.match_indices('/').enumerate() {
        let name = dirs
            .entry(key[..offset].to_owned())
            .or_insert_with(|| parts[i].clone());
        parts[i].clone_from(name);
    }
    parts.join("/")
}

pub(super) fn prepare(
    db: &Connection,
    library: &Path,
    id: String,
    target: Option<&Target>,
    progress: &mut unpack::Report<'_>,
) -> Result<Prepared> {
    idle(db)?;
    let location = Location::load(db)?;
    let state = state(db)?;
    let mut previous = owned(db)?;
    let next = if let Some(target) = target {
        check(db, target)?;
        Some(ProfileRef {
            id: target.id.clone(),
            revision: target.revision,
            name: db.query_row("SELECT name FROM profiles WHERE id=?1", [&target.id], |r| {
                r.get(0)
            })?,
        })
    } else {
        None
    };
    let mut plan = DeploymentPlan {
        id,
        kind: if target.is_some() { "deploy" } else { "purge" },
        folder: state.folder.ok_or(INVALID)?,
        current: state.deployed,
        next,
        changes: vec![],
        blockers: vec![],
    };
    let released = state
        .released
        .iter()
        .map(|s| key(s))
        .collect::<Result<BTreeSet<_>>>()?;
    let mut files = BTreeMap::new();
    let mut dirs = HashMap::new();
    let mut verified = HashMap::new();
    if let Some(target) = target {
        let policy = priority::read(db, &target.id)?;
        let order = priority::resolve(db, &read_rows(db, &target.id)?, &policy.rules)?;
        if !order.cycle.is_empty() {
            return Err(Failure::new(
                "RULE_CYCLE",
                "Resolve the priority loop before deploying.",
            ));
        }
        let analysis = preview::analyze(
            db,
            library,
            &order.order,
            &policy.overrides,
            Some(&location.path),
            progress,
        )?;
        plan.blockers
            .extend(analysis.blockers.into_iter().map(Issue::from));
        let mut names = db.prepare("SELECT id,name,version FROM variants")?;
        let labels = names
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    format!("{} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?),
                ))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        let total = analysis.files.len() as u64;
        for (file, done) in analysis.files.into_iter().zip(0..) {
            unpack::report(progress, BACKUPS, done, total)?;
            let old = previous.remove(&file.key);
            if file.operation.as_deref() == Some("blocked") {
                continue;
            }
            let path = align(&file.path, &file.key, &mut dirs);
            // A mod must not turn the disposable target into a directory the
            // game-installation guard would refuse to reopen during recovery.
            if location::GAME_FILES.iter().any(|name| {
                path.split('/')
                    .next()
                    .is_some_and(|part| part.eq_ignore_ascii_case(name))
            }) {
                plan.blockers.push(Issue {
                    code: "GAME_EXECUTABLE".into(),
                    path,
                    expected: None,
                    actual: None,
                    action: None,
                    message:
                        "This path is reserved for the game. Disable the mod and preview again."
                            .into(),
                });
                continue;
            }
            let winner = file
                .providers
                .iter()
                .find(|p| p.variant_id == file.winner_id)
                .ok_or(INVALID)?;
            if released.contains(&file.key) {
                plan.blockers.push(Issue {
                    code:"RELEASED".into(),
                    path:path.clone(),
                    expected:None,
                    actual:file.before_digest.clone(),
                    action:Some(Resolution::Reclaim),
                    message:"You kept this external change. Manage the path again to use its current contents as the new original.".into()});
            }
            let original = match old {
                Some(old) => {
                    check_old(
                        library,
                        &mut verified,
                        &mut plan,
                        &old,
                        &path,
                        &file.before_digest,
                    );
                    old.original
                }
                None => file.before_digest.clone(),
            };
            let operation = if file.before_digest.as_ref() == Some(&winner.digest) {
                "unchanged"
            } else if file.before_digest.is_some() {
                "replace"
            } else {
                "add"
            };
            plan.changes.push(Change {
                path: path.clone(),
                operation,
                before: file.before_digest,
                after: Some(winner.digest.clone()),
                source: labels.get(&file.winner_id).cloned(),
            });
            files.insert(
                file.key,
                Owned {
                    path,
                    digest: winner.digest.clone(),
                    original,
                },
            );
        }
    }
    // Switching away from a mod restores the first displaced original, never
    // the previous mod's bytes. Rollback uses a separate per-step before hash.
    let rest = preview::observe_paths(
        &location.path,
        previous.iter().map(|(key, f)| (key, &f.path)),
        progress,
    )?;
    plan.blockers
        .extend(rest.blockers.into_iter().map(Issue::from));
    let total = rest.files.len() as u64;
    for (file, done) in rest.files.into_iter().zip(0..) {
        unpack::report(progress, BACKUPS, done, total)?;
        if file.operation.as_deref() == Some("blocked") {
            continue;
        }
        let old = previous.remove(&file.key).ok_or(INVALID)?;
        // Nothing is left to decide about a path that is how Atrium found it.
        if file.before_digest != old.original {
            check_old(
                library,
                &mut verified,
                &mut plan,
                &old,
                &file.path,
                &file.before_digest,
            );
        }
        let operation = if file.before_digest == old.original {
            "unchanged"
        } else if old.original.is_some() {
            "restore"
        } else {
            "remove"
        };
        plan.changes.push(Change {
            path: file.path,
            operation,
            before: file.before_digest,
            after: old.original,
            source: None,
        });
    }
    plan.changes.sort_by(|a, b| a.path.cmp(&b.path));
    location.verify()?;
    Ok(Prepared {
        plan,
        location,
        files,
    })
}

fn check_old(
    library: &Path,
    verified: &mut HashMap<String, bool>,
    plan: &mut DeploymentPlan,
    old: &Owned,
    path: &str,
    actual: &Option<String>,
) {
    if actual.as_ref() != Some(&old.digest) {
        plan.blockers.push(Issue {
            code: "EXTERNAL_CHANGE".into(),
            path: path.to_owned(),
            expected: Some(old.digest.clone()),
            actual: actual.clone(),
            action: Some(Resolution::Keep),
            message: if actual.is_none() {
                "A managed file was deleted outside Atrium."
            } else {
                "A managed file changed outside Atrium."
            }
            .into(),
        });
        return;
    }
    // A profile switch must not carry forward a broken restore point. If the
    // original is still present, execute() backs it up before displacing it.
    let Some(original) = &old.original else {
        return;
    };
    if actual.as_ref() == Some(original) {
        return;
    }
    if !*verified
        .entry(original.clone())
        .or_insert_with(|| preview::verified_backup(library, original))
    {
        plan.blockers.push(Issue {
            code:"BACKUP_MISSING".into(),
            path:path.to_owned(),
            expected:Some(original.clone()),
            actual:None,
            action:None,
            message:"The original backup is missing or damaged. Restore your library backup before continuing.".into(),
        });
    }
}
