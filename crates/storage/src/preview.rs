//! Works out which enabled mod supplies each file, and optionally what applying
//! that would change in a Data directory. Nothing here writes to the catalogue,
//! the library or the target.
mod pages;
mod places;
mod target;

pub(crate) use pages::{at_top, PLUGINS};
pub use pages::{FilePage, FileQuery, Filter, Found, Listed, Relation, Score, Selected, Summary};
pub(crate) use places::{misplaced, own_key};

use crate::{
    path_key::check_path,
    priority::Hidden,
    unpack::{self, threads},
    Policy, Result, Row,
};
use places::{Moved, Place, PLACES};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::Path,
};
use target::Target;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub files: Vec<PreviewFile>,
    pub blockers: Vec<Blocker>,
    /// Name and version by variant ID.
    #[serde(default)]
    pub labels: HashMap<String, String>,
    /// The enabled mods by variant ID, from the lowest to the highest priority.
    #[serde(default)]
    pub order: Vec<String>,
}

impl Analysis {
    /// Contents of blocked files, which the library may have lost.
    pub(crate) fn suspects(&self) -> Vec<String> {
        let blocked = |file: &&PreviewFile| file.operation.as_deref() == Some("blocked");
        let files = self.files.iter().filter(blocked);
        let winner = |file: &PreviewFile| {
            let mut all = file.providers.iter();
            all.find(|p| p.variant_id == file.winner_id)
                .map(|p| p.digest.clone())
        };
        files
            .filter_map(winner)
            .filter(|digest| is_digest(digest))
            .collect()
    }
}

/// `reason` is single, priority or override. `operation` is add, replace,
/// unchanged or blocked, and None when there was no target to compare.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewFile {
    pub key: String,
    pub path: String,
    pub providers: Vec<Provider>,
    pub winner_id: String,
    pub reason: String,
    pub operation: Option<String>,
    pub before_digest: Option<String>,
    /// The key that this file has in most mods, if a deployment puts it elsewhere. A choice for
    /// that one counts too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub also: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub variant_id: String,
    pub path: String,
    pub digest: String,
    pub bytes: u64,
}

/// `path` is relative to Data, or to the target if that has the problem. It is the override's key
/// for INVALID_OVERRIDE, and empty when the problem affects a whole mod, the library or the target
/// directory.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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
    /// Takes over what several threads found.
    fn gather(&mut self, looked: Vec<(PreviewFile, Self)>) -> Vec<PreviewFile> {
        let files = looked.into_iter().map(|(file, found)| {
            self.0.extend(found.0);
            file
        });
        files.collect()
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
    let policy = Policy {
        overrides: overrides.clone(),
        ..Policy::default()
    };
    Winners::read(db, root, ordered, &policy)?.compare(root, target, progress)
}

/// What the catalogue says about every file, before a look at the target.
pub(crate) struct Winners {
    claims: Claims,
    moved: Moved,
    labels: Labels,
    order: Vec<String>,
    report: Report,
}

impl Winners {
    pub(crate) fn read(
        db: &Connection,
        library: &Path,
        ordered: &[Row],
        policy: &Policy,
    ) -> Result<Self> {
        let mut report = Report::default();
        let (mut listed, labels) = collect(db, ordered, policy.hidden.as_ref(), &mut report)?;
        let moved = settle(&mut listed, library, &policy.overrides);
        let mut claims = claim(listed, &labels, &mut report);
        choose(&mut claims, &moved, &policy.overrides, &mut report);
        find_clashes(&mut claims, &labels, &mut report);
        let enabled = ordered.iter().filter(|row| row.enabled);
        Ok(Self {
            claims,
            moved,
            labels,
            order: enabled.map(|row| row.variant_id.clone()).collect(),
            report,
        })
    }

    /// The file that wins each path, by its key in Data.
    pub(crate) fn files(&self) -> impl Iterator<Item = (&str, &Provider)> {
        self.claims
            .iter()
            .map(|(key, claim)| (key.as_str(), claim.winner()))
    }

    /// The plugins of mods, as the load order needs them.
    pub(crate) fn plugins(&self) -> Vec<PreviewFile> {
        let all = self.all().filter(|(key, ..)| at_top(key, &PLUGINS));
        let all = all.map(|(key, providers, winner)| PreviewFile {
            key: key.to_owned(),
            path: winner.path.clone(),
            providers: providers.to_vec(),
            winner_id: winner.variant_id.clone(),
            reason: String::new(),
            operation: None,
            before_digest: None,
            also: None,
        });
        all.collect()
    }

    /// Everything that mods have for each path, with the one that wins.
    pub(crate) fn all(&self) -> impl Iterator<Item = (&str, &[Provider], &Provider)> {
        let claims = self.claims.iter();
        claims.map(|(key, claim)| (key.as_str(), &*claim.providers, claim.winner()))
    }

    /// The mod that each file comes from, by the key of its path.
    pub(crate) fn owners(self) -> HashMap<String, String> {
        let label = |id: &String| self.labels.get(id).unwrap_or(id).clone();
        let files = self.claims.iter();
        files
            .map(|(key, claim)| (key.clone(), label(&claim.winner().variant_id)))
            .collect()
    }

    /// Turns paths in Data into paths in the folder of the game.
    pub(crate) fn in_game(mut self) -> Self {
        let place = |path: &str, data: &str| match path.get(..ROOT.len()) {
            Some(top) if top.eq_ignore_ascii_case(ROOT) => path[ROOT.len()..].to_owned(),
            _ => format!("{data}/{path}"),
        };
        for (key, claim) in &mut self.claims {
            *key = place(key, "data");
            for provider in &mut claim.providers {
                provider.path = place(&provider.path, "Data");
            }
        }
        self.claims.sort_by(|a, b| a.0.cmp(&b.0));
        self
    }

    pub(crate) fn compare(
        self,
        root: &Path,
        target: Option<&Path>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Analysis> {
        let Self {
            claims,
            moved,
            labels,
            order,
            mut report,
        } = self;
        let target = target.map(|dir| Target::open(dir, root, claims.is_empty(), &mut report));
        let file = |(key, claim): &(String, Claim)| {
            let winner = claim.winner();
            PreviewFile {
                path: winner.path.clone(),
                winner_id: winner.variant_id.clone(),
                reason: claim.reason.to_owned(),
                operation: None,
                before_digest: None,
                also: moved.outside(key).map(str::to_owned),
                key: key.clone(),
                providers: Vec::new(),
            }
        };
        let mut files: Vec<_> = if let Some(target) = target {
            let look = |item: &(String, Claim)| {
                let (mut file, mut found) = (file(item), Report::default());
                let winner = item.1.winner();
                // Only a well-formed digest may name a file in the library.
                let operation = if item.1.blocked || !is_digest(&winner.digest) {
                    "blocked"
                } else {
                    let label = &labels[&winner.variant_id];
                    target.compare(&mut file, winner, label, &mut found)
                };
                file.operation = Some(operation.to_owned());
                Ok((file, found))
            };
            let looked = threads::look(&claims, look, "Checking files", progress)?;
            report.gather(looked)
        } else {
            claims.iter().map(file).collect()
        };
        for (file, (_, claim)) in files.iter_mut().zip(claims) {
            file.providers = claim.providers;
        }
        Ok(Analysis {
            files,
            blockers: report.0.into_iter().collect(),
            labels,
            order,
        })
    }
}

/// Sorted by comparison key.
type Claims = Vec<(String, Claim)>;
type Labels = HashMap<String, String>;
/// The key of a file, its path in the archive, and what the mod has there.
type Entries = Vec<(String, String, Provider)>;

/// Reads the manifests of enabled rows, in their order. Also returns a readable label for each.
fn collect(
    db: &Connection,
    ordered: &[Row],
    hidden: Option<&Hidden>,
    report: &mut Report,
) -> Result<(Entries, Labels)> {
    let mut variant = db.prepare(
        "SELECT v.name,v.version,a.file_count,v.mod_id FROM variants v
         LEFT JOIN archives a ON a.variant_id=v.id WHERE v.id=?1",
    )?;
    let mut manifest = db.prepare(
        "SELECT display_path,digest,bytes FROM variant_files WHERE variant_id=?1 ORDER BY path_key",
    )?;
    let mut listed = Vec::new();
    let mut labels = Labels::new();
    for row in ordered.iter().filter(|row| row.enabled) {
        let id = &row.variant_id;
        let known = variant
            .query_row([id], |r| {
                let label = format!("{} {}", r.get::<_, String>(0)?, r.get::<_, String>(1)?);
                Ok((label, r.get::<_, Option<i64>>(2)?, r.get::<_, String>(3)?))
            })
            .optional()?;
        let (label, expected, family) = known.unwrap_or_else(|| (id.clone(), None, String::new()));
        let hidden = hidden.and_then(|hidden| hidden.get(&family));

        let mut found = 0;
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
            if hidden.is_some_and(|keys| keys.contains(&key)) {
                continue;
            }
            let digest: String = r.get(1)?;
            if !is_digest(&digest) {
                report.add(
                    "DAMAGED_INDEX",
                    &path,
                    format!("The library index entry for this file in {label} is damaged. Remove that version and import its archive again."),
                );
            }
            let provider = Provider {
                variant_id: id.clone(),
                path,
                digest,
                bytes: r.get(2)?,
            };
            listed.push((key, raw, provider));
        }
        if found == 0 {
            report.add(
                "MISSING_MANIFEST",
                "",
                format!("{label} has no file list in the library. Import its archive again, or disable it."),
            );
        } else if expected != Some(found) {
            report.add(
                "MISSING_MANIFEST",
                "",
                format!(
                    "{label} has an incomplete file list. Remove it and import its archive again."
                ),
            );
        }
        labels.insert(id.clone(), label);
    }
    Ok((listed, labels))
}

/// Sends settings files to the folder where the winning version of their plugin looks for them.
fn settle(listed: &mut Entries, library: &Path, overrides: &BTreeMap<String, String>) -> Moved {
    let counts = |place: &&Place| {
        let mut dlls = listed.iter().filter(|(key, ..)| key == place.dll);
        let chosen = overrides.get(place.dll);
        let chosen = dlls.clone().find(|dll| Some(&dll.2.variant_id) == chosen);
        let winner = chosen.or(dlls.next_back());
        winner.is_some_and(|(.., dll)| place.counts(library, &dll.digest))
    };
    let mut moved = Moved::default();
    for place in PLACES.iter().filter(counts) {
        let files = listed.iter().map(|(key, _, file)| (&**key, &*file.path));
        moved.add(place, files);
    }
    let there = listed
        .iter()
        .filter(|(key, ..)| moved.outside(key).is_some());
    let there = there.map(|(key, _, file)| (key.clone(), file.variant_id.clone()));
    let there: HashSet<_> = there.collect();
    listed.retain_mut(|(key, _, file)| {
        let Some(place) = moved.get(key) else {
            return true;
        };
        *key = place.inside(key);
        file.path = format!("{}/{}", place.folder, file.path);
        // A mod with both made the one in the folder for this version.
        !there.contains(&(key.clone(), file.variant_id.clone()))
    });
    moved
}

/// Brings together what the mods have for each path.
fn claim(mut listed: Entries, labels: &Labels, report: &mut Report) -> Claims {
    // Files with the same key keep the order of their mods, because this sort is stable.
    listed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut claims = Claims::new();
    let mut first = String::new();
    for (key, raw, provider) in listed {
        match claims.last_mut() {
            Some((known, claim)) if *known == key => {
                let before = claim.providers.last();
                // List a variant once per path, or an override could not name one file.
                if before.is_some_and(|before| before.variant_id == provider.variant_id) {
                    claim.blocked = true;
                    let label = &labels[&provider.variant_id];
                    report.add(
                        "AMBIGUOUS_PATH",
                        &provider.path,
                        format!(
                            "{label} contains both “{first}” and “{raw}” for the same Data path."
                        ),
                    );
                    continue;
                }
                claim.providers.push(provider);
            }
            _ => {
                let claim = Claim {
                    providers: vec![provider],
                    winner: 0,
                    reason: "single",
                    blocked: false,
                };
                claims.push((key, claim));
            }
        }
        first = raw;
    }
    claims
}

/// Picks the last provider unless a valid override names another one.
fn choose(
    claims: &mut Claims,
    moved: &Moved,
    overrides: &BTreeMap<String, String>,
    report: &mut Report,
) {
    for (_, claim) in claims.iter_mut() {
        claim.winner = claim.providers.len() - 1;
        if claim.winner > 0 {
            claim.reason = "priority";
        }
    }
    for (key, id) in overrides {
        let moved = moved.get(key).map(|place| place.inside(key));
        // Only somebody who had both files before can have a choice for each of them.
        if moved
            .as_ref()
            .is_some_and(|key| overrides.contains_key(key))
        {
            continue;
        }
        let place = moved.as_ref().unwrap_or(key);
        if let Ok(at) = claims.binary_search_by(|(known, _)| known.cmp(place)) {
            let claim = &mut claims[at].1;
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
    let mut folders = HashSet::new();
    for (key, _) in claims.iter() {
        let mut inner = key.as_str();
        while let Some((folder, _)) = inner.rsplit_once('/') {
            // The folders around a known one are known too.
            if !folders.insert(folder) {
                break;
            }
            inner = folder;
        }
    }
    let clashes: Vec<_> = (0..claims.len())
        .filter(|&at| folders.contains(claims[at].0.as_str()))
        .collect();
    for parent in clashes {
        let folder = format!("{}/", claims[parent].0);
        let start = claims.partition_point(|(key, _)| *key < folder);
        let count = claims[start..].partition_point(|(key, _)| key.starts_with(&folder));
        let (file, inner) = (claims[parent].1.winner(), claims[start].1.winner());
        report.add(
            "FILE_DIRECTORY_CONFLICT",
            &file.path,
            format!(
                "{} supplies a file here, but {} needs a folder for “{}”. Disable one of them.",
                labels[&file.variant_id], labels[&inner.variant_id], inner.path
            ),
        );
        claims[parent].1.blocked = true;
        for (_, claim) in &mut claims[start..start + count] {
            claim.blocked = true;
        }
    }
}

/// How the keys of files begin that belong beside SkyrimSE.exe. Mods for Root Builder have the same
/// folder.
pub(crate) const ROOT: &str = "root/";

/// Maps an archive path to its Data-relative spelling and comparison key.
pub(super) fn data_path(raw: &str) -> Option<(String, String)> {
    let (mut path, mut key) = check_path(raw, false)?;
    let around = ["root/data/", "data/"].into_iter().find(|top| {
        path.get(..top.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(top))
    });
    if let Some(top) = around {
        path.drain(..top.len());
        key.drain(..top.len());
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

pub(crate) use target::{
    digest, forget, is_linked, keeping, learn, real_directory, recall, recalled, recognised,
    remember, verified_backup,
};
pub(crate) fn observe_paths<'a>(
    root: &Path,
    paths: impl Iterator<Item = (&'a String, &'a String)>,
    progress: &mut unpack::Report<'_>,
) -> Result<Analysis> {
    let mut report = Report::default();
    let files = target::observe_paths(root, paths, &mut report, progress)?;
    Ok(Analysis {
        files,
        blockers: report.0.into_iter().collect(),
        labels: Labels::new(),
        order: Vec::new(),
    })
}
