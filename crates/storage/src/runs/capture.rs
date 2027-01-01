//! Turns what a tool or the game wrote into a mod of the library, so that it can be turned off,
//! compared and undone like any other.
use super::watch::{since_1970, Folder};
use crate::{
    deployment::is_reserved,
    events::{now, Event, Happened},
    journal::{hand_over, retry},
    launcher::{is_regular, kind_of},
    library::{self, ImportResult, Metadata, NewFile, NewVersion},
    logs, mutate,
    path_key::fold,
    preview::{self, data_path, real_directory},
    priority, read_rows, select,
    unpack::{self, hex, threads},
    Action, Failure, Progress, Result, Row, Store, Target,
};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// How the ID of a version begins that Atrium made from files that something wrote.
pub(crate) const MADE: &str = "made-";
/// What the record calls the folder for the output of a profile.
pub(super) const OUTPUT: &str = "Output";
/// Tools that make all of their output again, so what the newest does not have is not wanted any
/// more. Others, such as BodySlide, can make a single file.
const COMPLETE: [&str; 8] = [
    "pandora",
    "fnis",
    "nemesis",
    "dyndolod",
    "texgen",
    "xlodgen",
    "pgpatcher",
    "synthesis",
];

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

/// The mod with everything that a tool wrote to the folder for its output.
#[derive(Debug, Serialize)]
pub struct Output {
    pub name: String,
    pub made: Made,
}
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Made {
    /// The profile did not have it before.
    Added,
    Updated,
    /// It has the same files already.
    Same,
    /// The tool wrote nothing, so the mod stays as it is.
    Nothing,
}

/// Where the files of a new version come from.
pub(crate) struct Gathered {
    pub name: String,
    pub filename: String,
    /// Its version, in milliseconds since 1970.
    pub time: i64,
    /// Somebody chose these files one by one.
    pub asked: bool,
    /// They are in the folder of the game.
    pub game: bool,
    /// Nobody ever writes into them, only new ones in their places. So the library can have the same
    /// files under other names, where a copy would take the space again.
    pub stays: bool,
}

/// What a file holds, and whether the library has this very one. If not, it also gets a name in the
/// staging folder. `None` if it has to be copied, since some drives cannot do that.
fn name_in(stage: &Path, library: &Path, source: &Path) -> Option<(String, bool)> {
    let digest = preview::digest(source)?;
    if preview::is_linked(source, &library::object(library, &digest, false).ok()?) {
        return Some((digest, true));
    }
    let name = || {
        // Windows passes nothing on to the drive without the right to write.
        hand_over(&File::options().write(true).open(source)?)?;
        fs::hard_link(source, stage.join(&digest))
    };
    match preview::keeping(source, name) {
        // Another file holds the same.
        Err(error) if error.kind() == ErrorKind::AlreadyExists => (),
        done => done.ok()?,
    }
    Some((digest, false))
}

/// Milliseconds that the clock for files can be behind on Windows.
const TICK: i64 = 16;
const NOTHING: Failure = Failure::new(
    "NOTHING_TO_CAPTURE",
    "None of these files is there any more, or none of them belongs to Skyrim.",
);
fn made_by(run: &Event) -> String {
    made_from(&run.subject)
}
pub(crate) fn made_from(subject: &str) -> String {
    format!("Files that {subject} wrote")
}
/// Says where the output of a profile is, for a tool that does not write into the library.
pub(super) fn redirect(folders: &mut Vec<Folder>, output: PathBuf) {
    folders.retain(|folder| folder.name != OUTPUT);
    folders.push(Folder {
        name: OUTPUT.into(),
        path: output,
    });
}
/// The folder that DynDOLOD and TexGen can make in the one that they get.
fn own_folder(folder: &Path) -> Option<String> {
    let entries = fs::read_dir(folder).ok()?.flatten();
    let mut names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
    names.find(|name| {
        let known = ["texgen_output", "dyndolod_output"];
        known.contains(&&*fold(name)) && real_directory(&folder.join(name))
    })
}
/// Saves and settings belong to a profile, not to a mod. Skyrim writes these beside its program.
pub(crate) fn is_clutter(key: &str) -> bool {
    let end = key.rsplit('.').next().unwrap_or_default();
    matches!(end, "log" | "tmp" | "bak" | "dmp" | "ess") || key.ends_with("thumbs.db")
}

impl Store {
    /// Empties the folder for the output of a tool that has to start without its last one.
    /// - TexGen leaves what it does not make any more, and its documentation has people delete that.
    /// - xLODGen skips each terrain texture that is there already, whatever its settings are now.
    ///   It can take hours, so everything stays while a run is not in the mod yet.
    pub(super) fn make_room(&self, program: &Path, target: &Target, output: &Path) -> Result<()> {
        let name = output.file_name().unwrap_or_default().to_string_lossy();
        match kind_of(program) {
            Some("texgen") => (),
            Some("xlodgen") if self.waiting(&target.id, &name, i64::MAX)?.is_empty() => (),
            _ => return Ok(()),
        }
        for entry in fs::read_dir(output)? {
            let path = entry?.path();
            retry(|| match real_directory(&path) {
                true => fs::remove_dir_all(&path),
                false => fs::remove_file(&path),
            })?;
        }
        Ok(())
    }
    /// What good runs before this one wrote into this folder, but the mod never got, such as after a
    /// full drive. The answer has folded paths.
    fn waiting(&self, profile: &str, output: &str, before: i64) -> Result<HashSet<String>> {
        let runs = {
            let db = self.2.db();
            let mut find = db.prepare(
                "SELECT id,json_extract(details,'$.captured') IS NOT NULL OR EXISTS(
                     SELECT 1 FROM events c WHERE c.kind='capture'
                     AND json_extract(c.details,'$.from')=e.id AND c.outcome='done'),
                 COALESCE(json_extract(details,'$.said'),json_extract(details,'$.verdict'),'unclear')
                 FROM events e WHERE kind='tool' AND profile_id=?1
                 AND json_extract(details,'$.output')=?2 AND id<?3 ORDER BY id DESC",
            )?;
            let runs = find.query_map(params![profile, output, before], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
            })?;
            runs.collect::<rusqlite::Result<Vec<(i64, bool, String)>>>()?
        };
        let folder = format!("{OUTPUT}/{output}/");
        let mut files = HashSet::new();
        for (id, captured, verdict) in runs {
            if captured {
                break;
            }
            if !matches!(&*verdict, "good" | "unclear") {
                continue;
            }
            let wrote = self.2.all_files(id)?.into_iter().filter(|change| {
                change.kind != Happened::Removed && change.path.starts_with(&folder)
            });
            files.extend(wrote.map(|change| fold(&change.path)));
        }
        Ok(files)
    }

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
        let changes = self.2.all_files(capture.event).map(|changes| {
            let there = changes.into_iter().filter(|c| c.kind != Happened::Removed);
            there.map(|c| (c.path, c.kind == Happened::Added)).collect()
        });
        let result =
            changes.and_then(|files| self.take(capture, files, &[], target, places, &mut progress));
        if let Ok(done) = &result {
            event.detail("variantId", done.variant_id.as_str());
        }
        event.end(result)
    }

    /// The same for a run of a tool that has a folder for its output, without asking anything. Then
    /// the versions before it go.
    pub fn capture_output(
        &mut self,
        event: i64,
        target: &Target,
        places: &super::Places,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Output> {
        let output = self.keep_output(event, target, places, &mut progress)?;
        // If Atrium does something else now, they go after the next run.
        if let (Ok(_guard), Ok(run)) = (library::lock(&self.1), self.2.get(event)) {
            let program = run.details.get("program").and_then(|v| v.as_str());
            let kind = kind_of(program.unwrap_or_default().as_ref());
            let stay = match kind.is_some_and(|kind| COMPLETE.contains(&kind)) {
                true => Ok(HashSet::new()),
                false => self.made_more(target, &run.subject),
            };
            match stay {
                Ok(stay) => self.replace_made(target, &run.subject, &stay),
                Err(failure) => logs::error(format!(
                    "Old output of {}: {}",
                    run.subject, failure.message
                )),
            }
        }
        Ok(output)
    }
    /// Everything in the folder counts that this run wrote, or that the last version of the mod has.
    fn keep_output(
        &mut self,
        event: i64,
        target: &Target,
        places: &super::Places,
        progress: &mut unpack::Report<'_>,
    ) -> Result<Output> {
        let run = self.2.get(event)?;
        let before = read_rows(&self.0, &target.id)?;
        let last = self.last_made(&before, &run.subject)?;
        let program = run.details.get("program").and_then(|v| v.as_str());
        let kind = kind_of(program.unwrap_or_default().as_ref());
        let mut had = HashMap::new();
        let old = last.as_ref().filter(|_| kind != Some("texgen"));
        if let Some((_, Row { variant_id: id, .. })) = old {
            let sql = "SELECT path_key,display_path,digest FROM variant_files WHERE variant_id=?1";
            let mut find = self.0.prepare(sql)?;
            let files = find.query_map([id], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
            had = files.collect::<rusqlite::Result<HashMap<String, (String, String)>>>()?;
        }
        let name = match kind {
            Some("pandora") => "Pandora Output".into(),
            _ => format!("{} Output", run.subject),
        };
        let mut output = Output {
            name: last.as_ref().map_or(name, |(name, _)| name.clone()),
            made: Made::Nothing,
        };

        let changed = self.2.all_files(event)?;
        let changed: HashSet<_> = changed.iter().map(|change| fold(&change.path)).collect();
        let folders = self.folders_of(run.id, Some(&target.id), places)?;
        let folder = folders.iter().find(|folder| folder.name == OUTPUT);
        // All tools of a profile used to share one folder.
        let own = run.details.get("output").and_then(|v| v.as_str());
        let mut own = own.unwrap_or_default().to_owned();
        let waiting = self.waiting(&target.id, &own, event)?;
        let lods = matches!(kind, Some("dyndolod" | "texgen"));
        let folder = folder.filter(|folder| {
            run.profile_id.as_ref() == Some(&target.id) && folder.path.join(&own).is_dir()
        });
        let Some(folder) = folder else {
            return Ok(output);
        };
        if let Some(inner) = own_folder(&folder.path.join(&own)).filter(|_| lods) {
            own = format!("{own}/{inner}");
        }
        let from = folder.file(&own);
        let from = from.trim_end_matches('/');
        let list = atrium_scan::list(&folder.path.join(&own), |_| false, |_| true);
        let list = list.map_err(|failure| Failure {
            code: failure.code,
            message: failure.message,
        })?;
        let (mut files, mut wrote) = (Vec::new(), false);
        let mut packed = None;
        for (inside, entries) in &list.folders {
            for entry in entries.iter().filter(|entry| !entry.link) {
                let path = match inside.as_str() {
                    "" => entry.name.to_string(),
                    inside => format!("{inside}/{}", entry.name),
                };
                // One that is the same as before did not change, but the tool wrote it.
                let spelled = format!("{from}/{path}");
                let new = since_1970(entry.written) + TICK >= run.started
                    || changed.contains(&fold(&spelled));
                // “Zip & Exit” leaves nothing but an archive of all files.
                if lods && inside.is_empty() && fold(&path).ends_with(".zip") {
                    packed = packed.max(new.then_some((entry.written, path)));
                    continue;
                }
                let old = || data_path(&path).is_some_and(|(_, key)| had.contains_key(&key));
                // `make_room` left only what is not in the mod yet.
                let missing = kind == Some("xlodgen") || waiting.contains(&fold(&spelled));
                if new || missing || old() {
                    wrote |= new && !is_clutter(&fold(&path));
                    files.push((spelled, false));
                }
            }
        }
        let packed = packed.filter(|_| !wrote);
        if !wrote && packed.is_none() {
            return Ok(output);
        }
        let capture = Capture {
            event,
            name: output.name.clone(),
            from: Some(from.into()),
            files: None,
        };
        // It makes one worldspace at a time. `make_room` took the others out of its folder.
        had.retain(|_, _| kind == Some("xlodgen"));
        let kept: Vec<_> = had.into_iter().collect();
        let done = match packed {
            Some((_, name)) => {
                let archive = folder.path.join(&own).join(name);
                self.take_packed(&capture, &archive, target, progress)
            }
            None => self.take(&capture, files, &kept, Some(target), places, progress),
        };
        let done = match done {
            // None of it belongs to Skyrim.
            Err(failure) if failure.code == NOTHING.code => return Ok(output),
            done => done?,
        };
        self.2.write(|db| {
            let sql = "UPDATE events SET details=json_set(details,'$.captured',1) WHERE id=?1";
            db.execute(sql, [event])
        });
        output.made = if read_rows(&self.0, &target.id)? == before {
            Made::Same
        } else {
            let details = json!({ "from": event, "variantId": done.variant_id });
            self.2.add("capture", &output.name, Some(target), details);
            match last {
                Some(_) => Made::Updated,
                None => Made::Added,
            }
        };
        Ok(output)
    }

    /// The version in a profile that Atrium made from what this tool wrote, with its name.
    pub(crate) fn last_made(&self, rows: &[Row], subject: &str) -> Result<Option<(String, Row)>> {
        let mut last = None;
        for row in rows {
            let sql = "SELECT v.name FROM variants v JOIN archives a ON a.variant_id=v.id
                       WHERE v.id=?1 AND a.filename=?2 AND v.id LIKE ?3||'%'";
            let args = params![row.variant_id, made_from(subject), MADE];
            let name = self.0.query_row(sql, args, |r| r.get::<_, String>(0));
            last = name.optional()?.map(|name| (name, row.clone())).or(last);
        }
        Ok(last)
    }

    /// Takes all files of an archive that a tool made of its output.
    fn take_packed(
        &mut self,
        capture: &Capture,
        archive: &Path,
        target: &Target,
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        let _guard = library::wait(&self.1, progress)?;
        let run = self.2.get(capture.event)?;
        let stage = library::stage(&self.1)?;
        let (list, contents) = unpack::open(archive, stage.path(), progress)?;
        let digests = contents.extract(&(0..list.len()).collect(), stage.path(), progress)?;
        let mut files = BTreeMap::new();
        for (at, member) in list.into_iter().enumerate() {
            let inner = member
                .path
                .split_once('/')
                .filter(|(top, _)| ["texgen_output", "dyndolod_output"].contains(&&*fold(top)));
            let path = inner.map_or(&*member.path, |(_, path)| path);
            let Some((path, key)) = data_path(path).filter(|(_, key)| !is_clutter(key)) else {
                continue;
            };
            let source = stage.path().join(&digests[&at]);
            files.insert(key, (path, source, member.path, false));
        }
        if files.is_empty() {
            return Err(NOTHING);
        }
        let from = Gathered {
            name: capture.name.clone(),
            filename: made_by(&run),
            time: run.ended.unwrap_or(now()),
            asked: false,
            game: false,
            stays: false,
        };
        self.make_version(from, files, Some(target), progress)
    }

    /// `changes` are files as the event spells them, with whether each one is new. Those of `kept`
    /// come from the library, by key, path and digest, unless there is a new one.
    fn take(
        &mut self,
        capture: &Capture,
        changes: Vec<(String, bool)>,
        kept: &[(String, (String, String))],
        target: Option<&Target>,
        places: &super::Places,
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        let _guard = library::wait(&self.1, progress)?;
        let run = self.2.get(capture.event)?;
        let folders = self.folders_of(run.id, run.profile_id.as_deref(), places)?;
        let from = capture
            .from
            .as_deref()
            .map(|from| fold(&from.replace('\\', "/")));
        let wanted = capture.files.as_ref();
        let wanted: Option<Vec<_>> = wanted.map(|files| files.iter().map(|f| fold(f)).collect());

        let mut files = BTreeMap::new();
        for (spelled, added) in changes {
            let key = fold(&spelled);
            let left_out = wanted.as_ref().is_some_and(|wanted| !wanted.contains(&key));
            if left_out || is_clutter(&key) {
                continue;
            }
            let inside = match &from {
                Some(from) => key.strip_prefix(&format!("{from}/")).map(str::len),
                // Everything else that is not in the folder of the game has a folder of ours first.
                None if folders.iter().any(|f| f.holds(&spelled)) => None,
                None => Some(key.len()),
            };
            // Folding keeps the number of folders, but not always the number of letters.
            let Some(inside) = inside else { continue };
            let depth = key[key.len() - inside..].matches('/').count() + 1;
            let parts: Vec<_> = spelled.split('/').collect();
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
            let Some(source) = locate(&folders, &spelled).filter(|path| is_regular(path)) else {
                continue;
            };
            files.insert(key, (path, source, spelled, added));
        }
        if files.is_empty() {
            return Err(NOTHING);
        }
        for (key, (path, digest)) in kept {
            let blob = library::object(&self.1, digest, false)?;
            // Nothing can bring back what the tool made, so it must not keep the rest out.
            if !blob.exists() {
                logs::error(format!("{}: the library lost {path}", capture.name));
                continue;
            }
            let old = (path.clone(), blob, path.clone(), false);
            files.entry(key.clone()).or_insert(old);
        }

        let from = Gathered {
            name: capture.name.clone(),
            filename: made_by(&run),
            time: run.ended.unwrap_or(now()),
            asked: wanted.is_some(),
            game: from.is_none(),
            stays: false,
        };
        self.make_version(from, files, target, progress)
    }

    /// Makes a version of these files, by their keys, and turns it on in the profile. For callers
    /// that hold the library lock.
    pub(crate) fn make_version(
        &mut self,
        from: Gathered,
        files: BTreeMap<String, (String, PathBuf, String, bool)>,
        target: Option<&Target>,
        progress: &mut unpack::Report<'_>,
    ) -> Result<ImportResult> {
        // Somebody wants these files, whichever mod was chosen for them before.
        let asked = files.keys().filter(|_| from.asked).cloned();
        let asked: HashSet<_> = asked.collect();
        let stage = library::stage(&self.1)?;
        let root = self.1.clone();
        let files: Vec<_> = files.into_iter().collect();
        let copy = |(_, (_, source, spelled, _)): &(_, (_, PathBuf, String, _))| {
            let mut input = File::open(source)?;
            let bytes = input.metadata()?.len();
            let named = from.stays.then(|| name_in(stage.path(), &root, source));
            if let Some((digest, there)) = named.flatten() {
                return Ok((digest, bytes, there));
            }
            let digest = unpack::unpack(&mut input, bytes, stage.path())
                .map_err(|failure| failure.about(spelled))?;
            Ok((digest, bytes, false))
        };
        // A tool can make 10,000 files, and each of them waits for the drive and a virus scanner.
        let copied = threads::look(&files, copy, "Copying files", progress)?;
        let (mut new, mut placed) = (Vec::new(), Vec::new());
        let mut hash = Sha256::new();
        for ((key, (path, _, spelled, added)), (digest, bytes, there)) in
            files.into_iter().zip(copied)
        {
            hash.update(format!("{key}\n{digest}\n"));
            placed.push((spelled, digest.clone(), added));
            new.push(NewFile {
                key,
                path,
                digest,
                bytes,
                there,
            });
        }
        let digest = hex(hash);
        let bytes = new.iter().map(|file| file.bytes).sum();
        let id = format!("{MADE}{digest}");
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let sql = "SELECT 1 FROM variants WHERE id=?1";
        let known = tx.prepare(sql)?.exists([&id])?;
        let mut published = library::Published::default();
        if known {
            // After somebody restored an older catalogue, files of it can be gone.
            let is_lost = |file: &&NewFile| {
                let blob = library::object(&root, &file.digest, false);
                !file.there && blob.is_ok_and(|blob| !blob.exists())
            };
            let lost = new.iter().filter(is_lost);
            let lost: BTreeMap<_, _> = lost.map(|file| (&*file.digest, file.bytes)).collect();
            library::mend(&root, stage.path(), lost.into_iter(), progress)?;
        } else {
            let sql = "SELECT strftime('%Y-%m-%d %H.%M',?1/1000,'unixepoch','localtime')";
            let time: String = tx.query_row(sql, [from.time], |r| r.get(0))?;
            let version = library::free_version(&tx, from.name.trim(), &time)?;
            let details = Metadata {
                name: from.name,
                version,
                author: "You".into(),
                category: "Output".into(),
            };
            let version = NewVersion {
                id: id.clone(),
                details: details.validate()?,
                digest,
                filename: from.filename,
                bytes,
                choices: None,
                files: new,
            };
            published = version
                .add(&tx, &root, (stage.path(), stage.path()), None, progress)?
                .1;
        }

        let mut changed = false;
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
            changed = at.is_none_or(|place| rows[place] != row);
            if changed {
                // Its place stays among the mods. Of two tools, the one that was used last wins.
                let last = rows.iter().rposition(|r| r.variant_id.starts_with(MADE));
                match at {
                    Some(place) => {
                        rows.remove(place);
                        rows.insert(last.unwrap_or(place), row);
                    }
                    None => rows.push(row),
                }
                let mut policy = priority::read(&tx, &target.id)?;
                // Somebody can have given a file to the version that this one replaces.
                let on = |id: &String| rows.iter().any(|row| row.enabled && row.variant_id == *id);
                policy
                    .overrides
                    .retain(|key, id| on(id) && !asked.contains(key));
                let sql = "SELECT selected_id FROM settings";
                let open: Option<String> = tx.query_row(sql, [], |r| r.get(0))?;
                let save = Action::Save {
                    target: target.clone(),
                    rows,
                    policy: Some(policy),
                };
                mutate(&tx, save)?;
                // Saving a profile opens it, but the user can be in another one.
                select(&tx, open.as_ref().unwrap_or(&target.id))?;
            }
        }
        // Only files that a deployment may take away again. A file that was there before the run
        // stays the user's own.
        let game = from.game && {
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
        if let Some(target) = target.filter(|_| changed) {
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
        let sql = "SELECT json_extract(details,'$.outputs') FROM events WHERE id=?1";
        let outputs: Option<String> = self
            .2
            .db()
            .query_row(sql, [id], |r| r.get(0))
            .optional()?
            .flatten();
        if let Some(outputs) = outputs {
            redirect(&mut folders, outputs.into());
        }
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
