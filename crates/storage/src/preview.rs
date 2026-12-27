//! Works out which enabled mod supplies each file, and optionally what applying
//! that would change in a Data directory. Nothing here writes to the catalogue,
//! the library or the target.
mod target;

use crate::{path_key::check_path, unpack, Result, Row};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::Path,
};
use target::Target;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub files: Vec<PreviewFile>,
    pub blockers: Vec<Blocker>,
}

/// `reason` is single, priority or override. `operation` is add, replace,
/// unchanged or blocked, and None when there was no target to compare.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFile {
    pub key: String,
    pub path: String,
    pub providers: Vec<Provider>,
    pub winner_id: String,
    pub reason: String,
    pub operation: Option<String>,
    pub before_digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub variant_id: String,
    pub path: String,
    pub digest: String,
    pub bytes: u64,
}

/// `path` is relative to Data. It is the override's key for INVALID_OVERRIDE, and
/// empty when the problem affects a whole mod, the library or the target directory.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blocker {
    pub code: String,
    pub path: String,
    pub message: String,
}

/// Sorted and free of repeats, so one bad folder is reported once however many
/// files sit beneath it.
#[derive(Default)]
struct Report(BTreeSet<Blocker>);
impl Report {
    fn add(&mut self, code: &str, path: &str, message: impl Into<String>) {
        self.0.insert(Blocker {
            code: code.to_owned(),
            path: path.to_owned(),
            message: message.into(),
        });
    }
}

/// Every enabled provider of one path, lowest priority first and never empty.
struct Claim {
    providers: Vec<Provider>,
    winner: usize,
    reason: &'static str,
    blocked: bool,
}
impl Claim {
    fn winner(&self) -> &Provider {
        &self.providers[self.winner]
    }
}

/// `ordered` runs from lowest to highest priority and `overrides` maps comparison
/// keys to variant IDs. Problems with mods or files become blockers. Only a
/// database failure or `progress` answering false is an error. Comparing hashes every
/// winner and the file it would replace, so call it from a worker thread.
pub fn analyze(
    db: &Connection,
    root: &Path,
    ordered: &[Row],
    overrides: &BTreeMap<String, String>,
    target: Option<&Path>,
    progress: &mut unpack::Report<'_>,
) -> Result<Analysis> {
    Winners::read(db, ordered, overrides)?.compare(root, target, progress)
}

/// What the catalogue says about every file, before a look at any disk.
pub(crate) struct Winners {
    claims: Claims,
    labels: Labels,
    report: Report,
}

impl Winners {
    pub(crate) fn read(
        db: &Connection,
        ordered: &[Row],
        overrides: &BTreeMap<String, String>,
    ) -> Result<Self> {
        let mut report = Report::default();
        let (mut claims, labels) = collect(db, ordered, &mut report)?;
        choose(&mut claims, overrides, &mut report);
        find_clashes(&mut claims, &labels, &mut report);
        Ok(Self {
            claims,
            labels,
            report,
        })
    }

    pub(crate) fn compare(
        self,
        root: &Path,
        target: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Analysis> {
        let Self {
            claims,
            labels,
            mut report,
        } = self;
        let mut target = target.map(|dir| Target::open(dir, root, claims.is_empty(), &mut report));
        let total = claims.len() as u64;
        let files = claims
            .into_iter()
            .zip(0..)
            .map(|((key, claim), done)| {
                let winner = claim.winner();
                let mut file = PreviewFile {
                    path: winner.path.clone(),
                    winner_id: winner.variant_id.clone(),
                    reason: claim.reason.to_owned(),
                    operation: None,
                    before_digest: None,
                    key,
                    providers: Vec::new(),
                };
                if let Some(target) = &mut target {
                    unpack::report(progress, "Checking files", done, total)?;
                    // Only a well-formed digest may name a file in the library.
                    let operation = if claim.blocked || !is_digest(&winner.digest) {
                        "blocked"
                    } else {
                        let label = &labels[&winner.variant_id];
                        target.compare(&mut file, winner, label, &mut report)
                    };
                    file.operation = Some(operation.to_owned());
                }
                file.providers = claim.providers;
                Ok(file)
            })
            .collect::<Result<_>>()?;
        Ok(Analysis {
            files,
            blockers: report.0.into_iter().collect(),
        })
    }
}

type Claims = BTreeMap<String, Claim>;
type Labels = HashMap<String, String>;

/// Indexes the manifests of enabled rows. Also returns a readable label for each.
fn collect(db: &Connection, ordered: &[Row], report: &mut Report) -> Result<(Claims, Labels)> {
    let mut variant = db.prepare(
        "SELECT v.name,v.version,a.file_count FROM variants v
         LEFT JOIN archives a ON a.variant_id=v.id WHERE v.id=?1",
    )?;
    let mut manifest = db.prepare(
        "SELECT display_path,digest,bytes FROM variant_files WHERE variant_id=?1 ORDER BY path_key",
    )?;
    let mut claims = Claims::new();
    let mut labels = Labels::new();
    for row in ordered.iter().filter(|row| row.enabled) {
        let id = &row.variant_id;
        let known = variant
            .query_row([id], |r| {
                let label = format!("{} {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?);
                Ok((label, r.get::<_, Option<i64>>(2)?))
            })
            .optional()?;
        let (label, expected) = known.unwrap_or_else(|| (id.clone(), None));

        let mut found = 0;
        let mut own = HashMap::new();
        let mut rows = manifest.query([id])?;
        while let Some(r) = rows.next()? {
            found += 1;
            let raw: String = r.get(0)?;
            let Some((path, key)) = data_path(&raw) else {
                report.add(
                    "INVALID_PATH",
                    &raw,
                    format!("{label} lists a file name that is unsafe on Windows."),
                );
                continue;
            };
            let digest: String = r.get(1)?;
            if !is_digest(&digest) {
                report.add(
                    "DAMAGED_INDEX",
                    &path,
                    format!("The library index entry for this file in {label} is damaged. Remove that version and import its ZIP again."),
                );
            }
            let claim = claims.entry(key.clone()).or_insert_with(|| Claim {
                providers: Vec::new(),
                winner: 0,
                reason: "single",
                blocked: false,
            });
            // List a variant once per path, or an override could not name one file.
            if let Some(first) = own.get(&key) {
                claim.blocked = true;
                report.add(
                    "AMBIGUOUS_PATH",
                    &path,
                    format!("{label} contains both “{first}” and “{raw}” for the same Data path."),
                );
                continue;
            }
            own.insert(key, raw);
            claim.providers.push(Provider {
                variant_id: id.clone(),
                path,
                digest,
                bytes: r.get(2)?,
            });
        }
        if found == 0 {
            report.add(
                "MISSING_MANIFEST",
                "",
                format!("{label} has no file list in the library. Import its ZIP or disable it."),
            );
        } else if expected != Some(found) {
            report.add(
                "MISSING_MANIFEST",
                "",
                format!("{label} has an incomplete file list. Remove it and import its ZIP again."),
            );
        }
        labels.insert(id.clone(), label);
    }
    Ok((claims, labels))
}

/// Picks the last provider unless a valid override names another one.
fn choose(claims: &mut Claims, overrides: &BTreeMap<String, String>, report: &mut Report) {
    for claim in claims.values_mut() {
        claim.winner = claim.providers.len() - 1;
        if claim.winner > 0 {
            claim.reason = "priority";
        }
    }
    for (key, id) in overrides {
        if let Some(claim) = claims.get_mut(key) {
            if let Some(i) = claim.providers.iter().position(|p| p.variant_id == *id) {
                claim.winner = i;
                claim.reason = "override";
                continue;
            }
            claim.blocked = true;
        }
        // Report the key, since clearing a choice needs it and the file may be gone.
        report.add(
            "INVALID_OVERRIDE",
            key,
            "The mod chosen for this file is disabled or no longer supplies it. Clear the choice or pick another mod.",
        );
    }
}

/// One path cannot be both a file and the parent of another file.
fn find_clashes(claims: &mut Claims, labels: &Labels, report: &mut Report) {
    let mut clashes = Vec::new();
    for key in claims.keys() {
        for (end, _) in key.match_indices('/') {
            if claims.contains_key(&key[..end]) {
                clashes.push((key[..end].to_owned(), key.clone()));
            }
        }
    }
    let mut reported = BTreeSet::new();
    for (parent, child) in clashes {
        if reported.insert(parent.clone()) {
            let (file, inner) = (claims[&parent].winner(), claims[&child].winner());
            report.add(
                "FILE_DIRECTORY_CONFLICT",
                &file.path,
                format!(
                    "{} supplies a file here, but {} needs a folder for “{}”. Disable one of them.",
                    labels[&file.variant_id], labels[&inner.variant_id], inner.path
                ),
            );
        }
        for key in [&parent, &child] {
            if let Some(claim) = claims.get_mut(key) {
                claim.blocked = true;
            }
        }
    }
}

/// Maps an archive path to its Data-relative spelling and comparison key.
pub(super) fn data_path(raw: &str) -> Option<(String, String)> {
    let (path, key) = check_path(raw, false)?;
    if let (Some((top, path)), Some((_, key))) = (path.split_once('/'), key.split_once('/')) {
        if top.eq_ignore_ascii_case("data") {
            return Some((path.to_owned(), key.to_owned()));
        }
    }
    Some((path, key))
}

/// Matches the importer's lowercase form.
fn is_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) use target::{forget, real_directory, verified_backup};
pub(crate) fn observe_paths<'a>(
    root: &Path,
    paths: impl ExactSizeIterator<Item = (&'a String, &'a String)>,
    progress: &mut unpack::Report<'_>,
) -> Result<Analysis> {
    let mut report = Report::default();
    let files = target::observe_paths(root, paths, &mut report, progress)?;
    Ok(Analysis {
        files,
        blockers: report.0.into_iter().collect(),
    })
}
