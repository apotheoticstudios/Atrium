//! Turns what a tool or the game wrote into a mod of the library, so that it can be turned off,
//! compared and undone like any other.
use super::watch::Folder;
use crate::{
    deployment::is_reserved,
    events::{now, Happened},
    launcher::is_regular,
    library::{self, ImportResult, Metadata, NewFile, NewVersion},
    mutate,
    path_key::fold,
    preview::data_path,
    read_rows,
    unpack::{self, hex},
    Action, Failure, Progress, Result, Row, Store, Target,
};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs::File, path::PathBuf};

/// Which files of an event to take.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Capture {
    /// The run, or the changes from outside.
    pub event: i64,
    pub name: String,
    /// The folder that stands for Data, as the event spells it, such as `Tool/DynDOLOD_Output`.
    /// Without one, the files of the game itself count.
    pub from: Option<String>,
    /// Only these files. None means all of them.
    pub files: Option<Vec<String>>,
}

const NOTHING: Failure = Failure::new(
    "NOTHING_TO_CAPTURE",
    "None of these files is there any more, or none of them belongs to Skyrim.",
);
/// Saves and settings belong to a profile, not to a mod. Skyrim writes these beside its program.
fn is_clutter(key: &str) -> bool {
    let end = key.rsplit('.').next().unwrap_or_default();
    matches!(end, "log" | "tmp" | "bak" | "dmp" | "ess") || key.ends_with("thumbs.db")
}

impl Store {
    /// Adds the files as a new version of a mod with this name and turns it on in the profile, in
    /// place of an older version. The files stay where they are. In the folder of the game they
    /// belong to the deployment from then on, so the next one takes them away if the mod is off.
    pub fn capture(
        &mut self,
        capture: &Capture,
        target: Option<&Target>,
        places: &super::Places,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<ImportResult> {
        let mut event = self.2.begin("capture", capture.name.trim(), target);
        event.detail("from", capture.event);
        let result = self.take(capture, target, places, &mut progress);
        if let Ok(done) = &result {
            event.detail("variantId", done.variant_id.as_str());
        }
        event.end(result)
    }

    fn take(
        &mut self,
        capture: &Capture,
        target: Option<&Target>,
        places: &super::Places,
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        let _guard = library::lock(&self.1)?;
        let run = self.2.get(capture.event)?;
        let folders = self.folders_of(run.id, run.profile_id.as_deref(), places)?;
        let from = capture
            .from
            .as_deref()
            .map(|from| fold(&from.replace('\\', "/")));
        let wanted = capture.files.as_ref();
        let wanted: Option<Vec<_>> = wanted.map(|files| files.iter().map(|f| fold(f)).collect());

        let mut files = BTreeMap::new();
        for change in self.2.all_files(run.id)? {
            let key = fold(&change.path);
            let left_out = wanted.as_ref().is_some_and(|wanted| !wanted.contains(&key));
            if change.kind == Happened::Removed || left_out || is_clutter(&key) {
                continue;
            }
            let inside = match &from {
                Some(from) => key.strip_prefix(&format!("{from}/")).map(str::len),
                // Everything else that is not in the folder of the game has a folder of ours first.
                None if folders.iter().any(|f| f.holds(&change.path)) => None,
                None => Some(key.len()),
            };
            // Folding keeps the number of folders, but not always the number of letters.
            let Some(inside) = inside else { continue };
            let depth = key[key.len() - inside..].matches('/').count() + 1;
            let parts: Vec<_> = change.path.split('/').collect();
            let inside = parts[parts.len() - depth..].join("/");
            let path = match (&from, inside.split_once('/')) {
                (None, Some((top, rest))) if top.eq_ignore_ascii_case("data") => rest.to_owned(),
                (None, _) if is_reserved(&inside) => continue,
                (None, _) => format!("Root/{inside}"),
                _ => inside,
            };
            let Some((path, key)) = data_path(&path) else {
                continue;
            };
            let Some(source) = locate(&folders, &change.path).filter(|path| is_regular(path))
            else {
                continue;
            };
            let added = change.kind == Happened::Added;
            files.insert(key, (path, source, change.path, added));
        }
        if files.is_empty() {
            return Err(NOTHING);
        }

        let stage = library::stage(&self.1)?;
        let mut buffer = vec![0; 1 << 20];
        let (mut new, mut placed) = (Vec::new(), Vec::new());
        let mut hash = Sha256::new();
        let total = files.len() as u64;
        for ((key, (path, source, spelled, added)), done) in files.into_iter().zip(0..) {
            unpack::report(progress, "Copying files", done, total)?;
            let mut input = File::open(&source)?;
            let bytes = input.metadata()?.len();
            let digest = unpack::unpack(&mut input, bytes, stage.path(), &mut buffer)
                .map_err(|failure| failure.about(&spelled))?;
            hash.update(format!("{key}\n{digest}\n"));
            placed.push((spelled, digest.clone(), added));
            new.push(NewFile {
                key,
                path,
                digest,
                bytes,
            });
        }
        let digest = hex(hash);
        let bytes = new.iter().map(|file| file.bytes).sum();
        let id = format!("made-{digest}");
        let root = self.1.clone();
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sql = "SELECT 1 FROM variants WHERE id=?1";
        let known = tx.prepare(sql)?.exists([&id])?;
        let mut published = library::Published::default();
        if !known {
            let sql = "SELECT strftime('%Y-%m-%d %H.%M',?1/1000,'unixepoch','localtime')";
            let time: String = tx.query_row(sql, [run.ended.unwrap_or(now())], |r| r.get(0))?;
            let version = library::free_version(&tx, capture.name.trim(), &time)?;
            let details = Metadata {
                name: capture.name.clone(),
                version,
                author: "You".into(),
                category: "Output".into(),
            };
            let version = NewVersion {
                id: id.clone(),
                details: details.validate()?,
                digest,
                filename: format!("Files that {} wrote", run.subject),
                bytes,
                choices: None,
                files: new,
            };
            published = version.add(&tx, &root, stage.path(), None, progress)?.1;
        }

        if let Some(target) = target {
            let family = "SELECT mod_id FROM variants WHERE id=?1";
            let family: String = tx.query_row(family, [&id], |r| r.get(0))?;
            let same = |row: &Row| {
                let sql = "SELECT 1 FROM variants WHERE id=?1 AND mod_id=?2";
                tx.prepare_cached(sql)?.exists([&row.variant_id, &family])
            };
            let mut rows = read_rows(&tx, &target.id)?;
            let row = Row {
                variant_id: id.clone(),
                enabled: true,
            };
            let mut at = None;
            for (row, place) in rows.iter().zip(0..) {
                if same(row)? {
                    at = Some(place);
                }
            }
            match at {
                Some(place) => rows[place] = row,
                None => rows.push(row),
            }
            let target = target.clone();
            mutate(
                &tx,
                Action::Save {
                    target,
                    rows,
                    policy: None,
                },
            )?;
        }
        // Only files that a deployment may take away again. A file that was there before the run
        // stays the user's own.
        let game = from.is_none() && {
            let sql = "SELECT 1 FROM deployment WHERE game=1 AND profile_id IS NOT NULL";
            tx.prepare(sql)?.exists([])?
        };
        if game {
            for (path, digest, added) in placed {
                let key = fold(&path);
                let changed = tx.execute(
                    "UPDATE managed_files SET digest=?2 WHERE path_key=?1",
                    params![key, digest],
                )?;
                if changed == 0 && added {
                    tx.execute(
                        "INSERT INTO managed_files(path_key,path,digest,original) VALUES(?1,?2,?3,NULL)",
                        params![key, path, digest],
                    )?;
                }
            }
        }
        tx.commit()?;
        published.keep();
        if let Some(target) = target {
            self.remember_now(&target.id, "changed")?;
        }
        Ok(ImportResult {
            variant_id: id,
            already_imported: known,
            repaired: false,
            notes: Vec::new(),
        })
    }

    /// The folders that a run watched.
    fn folders_of(
        &self,
        id: i64,
        profile: Option<&str>,
        places: &super::Places,
    ) -> Result<Vec<Folder>> {
        let mut folders = self.folders(places, profile)?;
        let beside: Option<String> = self
            .2
            .db()
            .query_row(
                "SELECT json_extract(details,'$.folder') FROM events WHERE id=?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .flatten();
        folders.extend(beside.map(|path| Folder {
            name: "Tool".into(),
            path: PathBuf::from(path),
        }));
        Ok(folders)
    }
}

/// Where a file of an event is.
pub(super) fn locate(folders: &[Folder], path: &str) -> Option<PathBuf> {
    let (top, rest) = path.split_once('/').unwrap_or(("", path));
    let named = folders
        .iter()
        .find(|folder| folder.holds(path) && folder.name == top);
    let game = || folders.iter().find(|folder| folder.name.is_empty());
    named
        .map(|folder| folder.path.join(rest))
        .or_else(|| game().map(|folder| folder.path.join(path)))
}
