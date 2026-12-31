use super::*;
use crate::{
    check, priority, read_rows,
    unpack::{self, hex},
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, BufWriter, Write},
};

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
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const BACKUPS: &str = "Checking backups";

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct Owned {
    pub path: String,
    pub digest: String,
    pub original: Option<String>,
}
impl Owned {
    /// A file that already was like the one of the mod has no backup, because nothing replaced it.
    /// So what became of it since then is the original.
    fn untouched(mut self, now: &Option<String>) -> Self {
        if self.original.as_ref() == Some(&self.digest) {
            self.original.clone_from(now);
        }
        self
    }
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

impl Issue {
    fn released(path: String, there: Option<String>) -> Self {
        Self {
            code: "RELEASED".into(),
            path,
            expected: None,
            actual: there,
            action: Some(Resolution::Reclaim),
            message: "You kept this external change. Manage the path again to replace it.".into(),
        }
    }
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
    repairable: HashSet<String>,
    /// What the library may have lost, because it cannot be read or a deployed file changed.
    pub suspects: Vec<String>,
    pub settings: Settings,
}

impl Prepared {
    pub fn steps(&self) -> Result<Vec<journal::Step>> {
        let same = self.plan.changes.iter().filter(|c| c.before == c.after);
        let mut linked: HashSet<_> = same.filter_map(|c| c.after.as_ref()).collect();
        let own = |key: &str, after: &Option<String>| {
            let profile = self.plan.next.as_ref();
            profile.is_some_and(|p| self.settings.has(&p.id, key, after.as_ref()))
        };
        self.plan
            .changes
            .iter()
            .filter(|c| c.before != c.after)
            .map(|c| {
                let key = key(&c.path)?;
                let next = self.files.get(&key);
                Ok(journal::Step {
                    path: c.path.clone(),
                    before: c.before.clone(),
                    after: c.after.clone(),
                    restore: c.operation == "restore" || own(&key, &c.after),
                    // Files that no mod supplies any more were managed and never hold an original.
                    from_mod: next.is_none_or(|file| file.original != c.before),
                    link: c.operation != "restore"
                        && !is_copied(&c.path)
                        && c.after
                            .as_ref()
                            .is_some_and(|new| self.repairable.contains(new) && linked.insert(new)),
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

/// Saves which files are deployed now. Most of a long list is the same as before.
pub(super) fn save_owned(db: &Connection, files: &BTreeMap<String, Owned>) -> Result<()> {
    let old = owned(db)?;
    let mut delete = db.prepare("DELETE FROM managed_files WHERE path_key=?1")?;
    for key in old.keys().filter(|key| !files.contains_key(*key)) {
        delete.execute([key])?;
    }
    let sql = "INSERT OR REPLACE INTO managed_files(path_key,path,digest,original)
        VALUES(?1,?2,?3,?4)";
    let mut save = db.prepare(sql)?;
    for (key, file) in files
        .iter()
        .filter(|(key, file)| old.get(*key) != Some(file))
    {
        save.execute(params![key, file.path, file.digest, file.original])?;
    }
    Ok(())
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

/// Contents that a deployment may link. A program that writes to a linked file changes the library
/// too, which then needs the archive to repair it. The rest is copied: what a tool made, and mods
/// from another manager.
fn repairable(db: &Connection, library: &Path) -> Result<HashSet<String>> {
    let mut versions = db.prepare("SELECT variant_id,digest FROM archives")?;
    let mut files = db.prepare("SELECT digest FROM variant_files WHERE variant_id=?1")?;
    let mut found = HashSet::new();
    let mut rows = versions.query([])?;
    while let Some(r) = rows.next()? {
        if crate::library::stored(library, &r.get::<_, String>(1)?)?.is_some() {
            for digest in files.query_map([r.get::<_, String>(0)?], |r| r.get(0))? {
                found.insert(digest?);
            }
        }
    }
    Ok(found)
}
/// Skyrim, SKSE plugins and ENB write to their settings and logs all the time.
fn is_copied(path: &str) -> bool {
    is_text(path) || is_log(path)
}
/// SKSE plugins write these anew whenever Skyrim runs, so a change is nobody's work to protect.
fn is_log(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let in_data = path.strip_prefix("data/").unwrap_or(&path);
    in_data.starts_with("skse/plugins/") && in_data.ends_with(".log")
}
#[cfg(test)]
#[test]
fn only_logs_of_skse_plugins_may_change() {
    assert!(is_log("Data/SKSE/Plugins/BugFixesSSE.log"));
    assert!(is_log("skse/plugins/a/b.LOG"));
    for path in [
        "Data/SKSE/Plugins/a.ini",
        "Data/a.log",
        "SKSE/Plugins/a.log.dll",
    ] {
        assert!(!is_log(path), "{path}");
    }
}

/// The changed files that a purge left, or an older Atrium when their mod was off, and that no mod
/// has now. If the backup of the original is lost, nobody knows any more what was there before.
fn left(
    db: &Connection,
    library: &Path,
    identity: &str,
    supplied: &HashSet<&String>,
) -> Result<Vec<(String, Owned)>> {
    let mut find = db.prepare("SELECT path_key,path,original FROM releases WHERE identity=?1")?;
    let rows = find.query_map([identity], |r| {
        let old = Owned {
            path: r.get(1)?,
            digest: String::new(),
            original: r.get(2)?,
        };
        Ok((r.get(0)?, old))
    })?;
    let mut found = rows.collect::<rusqlite::Result<Vec<(String, Owned)>>>()?;
    found.retain(|(key, old)| {
        let known = |original: &String| preview::verified_backup(library, original);
        !supplied.contains(key) && old.original.as_ref().is_none_or(known)
    });
    Ok(found)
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
    let state = state(db, library)?;
    let mut previous = owned(db)?;
    let deployed = state.deployed.as_ref().map(|p| p.id.as_str());
    let mut settings = Settings::read(db, deployed, target.map(|t| t.id.as_str()))?;
    settings.follow_saved(&location.path);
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
    let mut repairable = HashSet::new();
    // Older versions of Atrium linked logs, so Skyrim wrote into the library as well.
    let logs = previous.values().filter(|old| is_log(&old.path));
    let logs = logs.filter(|old| {
        let blob = library.join("blobs").join(&old.digest);
        preview::is_linked(&blob, &location.path.join(&old.path))
            && preview::digest(&blob).as_ref() != Some(&old.digest)
    });
    let mut suspects: Vec<_> = logs.map(|old| old.digest.clone()).collect();
    // The deployed files that no mod supplies any more.
    let observe = |previous: &BTreeMap<String, Owned>,
                   supplied: &HashSet<&String>,
                   progress: &mut unpack::Report<'_>| {
        let gone = previous.iter().filter(|(key, _)| !supplied.contains(key));
        preview::observe_paths(
            &location.path,
            gone.map(|(key, f)| (key, &f.path)),
            progress,
        )
    };
    let mut rest = None;
    if let Some(target) = target {
        location.check_drive(library)?;
        repairable = self::repairable(db, library)?;
        let policy = priority::read(db, &target.id)?;
        let order = priority::resolve(db, &read_rows(db, &target.id)?, &policy.rules)?;
        if !order.cycle.is_empty() {
            return Err(Failure::new(
                "RULE_CYCLE",
                "Resolve the priority loop before deploying.",
            ));
        }
        let mut winners = preview::Winners::read(db, library, &order.order, &policy)?;
        if location.game {
            winners = winners.in_game();
        }
        let analysis = winners.compare(library, Some(&location.path), progress)?;
        suspects.extend(analysis.suspects());
        plan.blockers
            .extend(analysis.blockers.into_iter().map(Issue::from));
        let supplied = analysis.files.iter().map(|file| &file.key).collect();
        previous.extend(left(db, library, &location.identity, &supplied)?);
        rest = Some(observe(&previous, &supplied, progress)?);
        let mut names = db.prepare("SELECT id,name,version,mod_id FROM variants")?;
        let labels = names
            .query_map([], |r| {
                let label = format!("{} {}", r.get::<_, String>(1)?, r.get::<_, String>(2)?);
                Ok((r.get::<_, String>(0)?, (label, r.get::<_, String>(3)?)))
            })?
            .collect::<rusqlite::Result<HashMap<_, _>>>()?;
        let total = analysis.files.len() as u64;
        let mut need = Need::default();
        for (file, done) in analysis.files.into_iter().zip(0..) {
            unpack::report(progress, BACKUPS, done, total)?;
            let old = previous.remove(&file.key);
            if file.operation.as_deref() == Some("blocked") {
                continue;
            }
            let path = align(&file.path, &file.key, &mut dirs);
            // A mod must not replace the game. It must not turn the disposable target into a
            // directory the game-installation guard would refuse to reopen during recovery either.
            let beside = file.key.strip_prefix(preview::ROOT);
            let beside = beside.filter(|_| !location.game).unwrap_or(&file.key);
            let top = beside.split('/').next().unwrap_or_default();
            if is_reserved(top) {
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
                let there = file.before_digest.clone();
                plan.blockers.push(Issue::released(path.clone(), there));
            }
            let followed = old.as_ref().is_some_and(|old| {
                settings.follow(&file.key, &path, old, file.before_digest.as_ref())
            });
            let before = file.before_digest.as_ref();
            let label = labels.get(&file.winner_id);
            if let Some((_, from)) = label {
                settings.now_from(&file.key, from);
            }
            let own = settings.instead_of(library, &target.id, &file.key, &winner.digest, before);
            let digest = own.unwrap_or_else(|| winner.digest.clone());
            if before != Some(&digest) {
                let there = fs::metadata(location.path.join(&path)).map_or(0, |meta| meta.len());
                let linked = repairable.contains(&winner.digest) && !is_copied(&path);
                need.add(if linked { 0 } else { winner.bytes }, there, old.is_none());
            }
            let original = match old {
                Some(old) => {
                    let old = old.untouched(&file.before_digest);
                    check_old(
                        library,
                        &mut verified,
                        &mut plan,
                        &old,
                        &path,
                        &file.before_digest,
                        followed,
                    );
                    old.original
                }
                None => file.before_digest.clone(),
            };
            let operation = if file.before_digest.as_ref() == Some(&digest) {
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
                after: Some(digest.clone()),
                source: label.map(|(label, _)| label.clone()),
            });
            files.insert(
                file.key,
                Owned {
                    path,
                    digest,
                    original,
                },
            );
        }
        plan.blockers
            .extend(need.check(free(&location.path), free(library)));
    }
    // Switching away from a mod restores the first displaced original, never
    // the previous mod's bytes. Rollback uses a separate per-step before hash.
    let rest = match rest {
        Some(rest) => rest,
        None => observe(&previous, &HashSet::new(), progress)?,
    };
    plan.blockers
        .extend(rest.blockers.into_iter().map(Issue::from));
    let total = rest.files.len() as u64;
    for (file, done) in rest.files.into_iter().zip(0..) {
        unpack::report(progress, BACKUPS, done, total)?;
        if file.operation.as_deref() == Some("blocked") {
            continue;
        }
        let old = previous.remove(&file.key).ok_or(INVALID)?;
        let left = target.is_some() && released.contains(&file.key);
        let before = file.before_digest.as_ref();
        let followed = !left && settings.follow(&file.key, &file.path, &old, before);
        let old = old.untouched(&file.before_digest);
        // Nothing is left to decide about a path that is how Atrium found it, or without a file.
        if left && before.is_some() && file.before_digest != old.original {
            let there = file.before_digest.clone();
            plan.blockers
                .push(Issue::released(file.path.clone(), there));
        } else if file.before_digest != old.original {
            check_old(
                library,
                &mut verified,
                &mut plan,
                &old,
                &file.path,
                &file.before_digest,
                followed || file.before_digest.is_none(),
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
    let changed = plan.blockers.iter().filter(|b| b.code == "EXTERNAL_CHANGE");
    suspects.extend(changed.filter_map(|b| b.expected.clone()));
    location.verify()?;
    Ok(Prepared {
        plan,
        location,
        files,
        repairable,
        suspects,
        settings,
    })
}

/// How much space a deployment takes until it is done.
#[derive(Default)]
struct Need {
    game: u64,
    library: u64,
    /// One file at a time is there twice.
    largest: u64,
}
impl Need {
    fn add(&mut self, new: u64, old: u64, first: bool) {
        self.game += new.saturating_sub(old);
        self.largest = self.largest.max(new);
        if first {
            self.library += old;
        }
    }
    /// The free space is None if nobody knows it.
    fn check(&self, game: Option<u64>, library: Option<u64>) -> Option<Issue> {
        let mut need = [self.game + self.largest, self.library];
        // Two drives never have exactly the same space.
        if game == library {
            need = [need[0] + need[1]; 2];
        }
        let lacks = |(need, free): (u64, Option<u64>)| need.checked_sub(free?).filter(|n| *n > 0);
        let [game, library] = [(need[0], game), (need[1], library)].map(lacks);
        let (bytes, place) = match (game, library) {
            (Some(bytes), _) => (bytes, "the drive with the target folder"),
            (None, bytes) => (bytes?, "the drive with the library of Atrium"),
        };
        // The plan is made again before it runs, and has to be the same then.
        let size = bytes.div_ceil(1 << 30);
        Some(Issue {
            code: "NO_SPACE".into(),
            path: String::new(),
            expected: None,
            actual: None,
            action: None,
            message: format!(
                "This needs {size} GB more on {place}. Make some space and preview again."
            ),
        })
    }
}
#[cfg(windows)]
pub(crate) fn free(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let path: Vec<_> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, none) = (0, std::ptr::null_mut());
    let done = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut free, none, none) };
    (done != 0).then_some(free)
}
/// Only Windows matters here. Elsewhere a full drive ends the deployment, which then rolls back.
#[cfg(not(windows))]
pub(crate) fn free(_: &Path) -> Option<u64> {
    None
}

#[cfg(test)]
#[test]
fn a_deployment_needs_space() {
    let mut need = Need::default();
    need.add(50 << 30, 0, true);
    need.add(10 << 30, 30 << 30, true);
    need.add(20 << 30, 5 << 30, false);
    let lacks = |game: u64, library: u64| {
        let issue = need.check(Some(game << 30), Some(library << 30))?;
        issue.message.split(' ').nth(2).map(str::to_owned)
    };
    // 65 for the files, 50 for the copy of the largest, and 30 for the backups.
    assert_eq!(lacks(115, 30), None);
    assert_eq!(lacks(100, 30).as_deref(), Some("15"));
    assert_eq!(lacks(115, 20).as_deref(), Some("10"));
    assert_eq!(lacks(120, 120).as_deref(), Some("25"));
    assert!(need.check(None, None).is_none());
}

fn check_old(
    library: &Path,
    verified: &mut HashMap<String, bool>,
    plan: &mut DeploymentPlan,
    old: &Owned,
    path: &str,
    actual: &Option<String>,
    followed: bool,
) {
    // The digest is empty once somebody decided to have a deleted file back.
    if actual.as_deref().unwrap_or_default() != old.digest && !followed && !is_log(path) {
        plan.blockers.push(Issue {
            code: "EXTERNAL_CHANGE".into(),
            path: path.to_owned(),
            expected: Some(old.digest.clone()).filter(|digest| !digest.is_empty()),
            actual: actual.clone(),
            action: Some(match plan.kind {
                "purge" => Resolution::Keep,
                _ => Resolution::Reclaim,
            }),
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
