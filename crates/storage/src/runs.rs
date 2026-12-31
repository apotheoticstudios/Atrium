//! What happens while Skyrim or a tool runs: how it ended, which files changed, and what the logs
//! and crash reports say about it.
//!
//! - `begin_run` looks at the files right before a start, and `finish_run` after the end. In between
//!   nothing here holds the library, so that everything else in Atrium goes on.
//! - After a tool, the folder for its output comes first. A deployment waits only for that, and may
//!   go on beside the look at everything else.
//! - A run is saved when it starts. If Atrium quits first, `open_runs` returns it at the next start,
//!   and it can still be finished. Only what nobody saw is missing then.
//! - Nobody can tell which program wrote a file. All changes between the two looks go to the run,
//!   and it says which other runs there were at the same time.
//! - What changed while nothing ran that Atrium started becomes an event of its own, `outside`.
//! - Whether a run went well is a guess until the user says so. Their word also wins later.
mod capture;
mod causes;
mod evidence;
#[cfg(test)]
mod tests;
pub(crate) mod watch;

pub(crate) use capture::{is_clutter, made_from, Gathered, MADE};
pub use capture::{Capture, Made, Output};
pub use causes::{Cause, Certainty};
pub use evidence::Finding;

use crate::{
    events::{self, now, Event, Events, FileChange},
    history::{Difference, Moment},
    launcher::{kind_of, steam_roots, tail},
    library,
    logs::{self, Level, Source},
    path_key::fold,
    preview::{self, Winners},
    priority, read_rows, Failure, Result, Store, Target,
};
use atrium_run::{End, Outcome, Process};
use atrium_traces::log::Position;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};
use watch::Folder;

/// Processes of a run that are recorded.
const MOST_PROCESSES: usize = 50;
/// From this exit code on, Windows ended the program because of an error.
const FAULT: u32 = 0xC000_0000;
/// Shorter runs that end normally say nothing about the mods.
const LONG_ENOUGH: i64 = 5 * 60 * 1000;

/// Held from before a look until its changes are saved. A look that starts earlier would compare
/// with the same old list and report everything again.
static LOOKING: Mutex<()> = Mutex::new(());
fn looking() -> MutexGuard<'static, ()> {
    LOOKING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The user's Documents folder, %LOCALAPPDATA%, and where Steam may be.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub documents: Option<PathBuf>,
    pub local: Option<PathBuf>,
    pub steam: Vec<PathBuf>,
    /// Where tools such as SSEEdit get their folders, unless the user chose another place.
    pub programs: Option<PathBuf>,
    /// Folders where such tools do not work, with what the user knows them as.
    pub refused: Vec<(PathBuf, &'static str)>,
    /// What DynDOLOD needs of Windows and does not find: "visual" and "dotnet".
    pub lacks: Vec<&'static str>,
}

/// How a run went.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    Good,
    Crashed,
    Hung,
    /// The program never appeared, or ended right away with an error.
    NotStarted,
    /// A tool that reported an error.
    Failed,
    Unclear,
}

/// How the program ended whose end counts.
struct Ended {
    code: Option<u32>,
    verdict: Verdict,
}

/// A process of a run. Times are milliseconds since 1970.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Seen {
    pub pid: u32,
    pub name: String,
    pub started: i64,
    pub ended: Option<i64>,
    pub code: Option<u32>,
    /// Whether this is the program whose end counts.
    pub real: bool,
}
impl From<&Process> for Seen {
    fn from(process: &Process) -> Self {
        let name = process.path.file_name().unwrap_or_default();
        Self {
            pid: process.pid,
            name: name.to_string_lossy().into_owned(),
            started: millis(process.started),
            ended: process.ended.map(millis),
            code: process.code,
            real: process.real,
        }
    }
}
fn millis(time: SystemTime) -> i64 {
    let since = time.duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_millis() as i64)
}

/// A run that is not finished yet.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Running {
    /// The number of its event.
    pub id: i64,
    /// Whether this is Skyrim and not a tool.
    pub game: bool,
    /// What the user knows it as.
    pub subject: String,
    /// The program whose end counts.
    pub program: PathBuf,
    pub processes: Vec<Seen>,
    pub hung: bool,
    /// The next deployment waits for its output, once it has ended.
    #[serde(default)]
    pub awaited: bool,
    folders: Vec<Folder>,
    /// How far each log was written before.
    logs: Vec<(PathBuf, Position)>,
}
impl Running {
    /// Notes what the run reported. Atrium may quit at any time, so this is saved right away.
    pub fn saw(&mut self, events: &Events, event: &atrium_run::Event) {
        match event {
            atrium_run::Event::Started(process) => {
                let new = Seen::from(process);
                // After a restart, Atrium meets a process again.
                let known = |old: &Seen| old.pid == new.pid && old.started == new.started;
                if self.processes.iter().any(known) {
                    self.hung = false;
                } else if process.real || self.processes.len() < MOST_PROCESSES {
                    self.processes.push(new);
                }
            }
            atrium_run::Event::Ended(process) => {
                let new = Seen::from(process);
                let old = self.processes.iter_mut();
                match old
                    .rev()
                    .find(|old| old.pid == new.pid && old.started == new.started)
                {
                    Some(old) => *old = new,
                    None => return,
                }
            }
            atrium_run::Event::Hung(hung) => self.hung = *hung,
        }
        self.save(events);
    }
    fn save(&self, events: &Events) {
        let state = json!(self).to_string();
        events.write(|db| {
            let sql = "INSERT OR REPLACE INTO running VALUES(?1,?2)";
            db.execute(sql, params![self.id, state])
        });
    }
}

/// Everything that is known about a run.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunReport {
    pub event: Event,
    /// The most certain ones first.
    pub causes: Vec<Cause>,
    pub findings: Vec<Finding>,
    /// Earlier runs that crashed in the same place.
    pub same: Vec<Event>,
    /// The last run of this profile before it that went well.
    pub last_good: Option<Event>,
    /// How the profile changed since then.
    pub since: Option<Difference>,
    /// What else happened since then: deployments, tools, and changes from outside.
    pub between: Vec<Event>,
}

/// The names that the stores give to Skyrim's folders in Documents and AppData.
pub(crate) fn store_name(game: &Path) -> &'static str {
    match () {
        () if game.join("Galaxy64.dll").exists() => "Skyrim Special Edition GOG",
        () if game.join("EOSSDK-Win64-Shipping.dll").exists() => "Skyrim Special Edition EPIC",
        () if game.join("appxmanifest.xml").exists() => "Skyrim Special Edition MS",
        () => "Skyrim Special Edition",
    }
}

const UNKNOWN_RUN: Failure = Failure::new("NO_RUN", "Atrium has no record of this run.");

impl Store {
    /// The folders where Skyrim and its tools leave something.
    fn folders(&self, places: &Places, profile: Option<&str>) -> Result<Vec<Folder>> {
        let game = self.selected_game()?.filter(|game| game.valid);
        let mut folders = Vec::new();
        let mut add = |name: &str, path: Option<PathBuf>| {
            folders.extend(path.map(|path| Folder {
                name: name.into(),
                path,
            }));
        };
        let root = game.map(|game| PathBuf::from(game.folder));
        let name = root.as_deref().map(store_name);
        let documents = places.documents.as_ref();
        let settings = documents.and_then(|dir| Some(dir.join("My Games").join(name?)));
        let local = places.local.as_ref().and_then(|dir| Some(dir.join(name?)));
        add("", root);
        add("Documents", settings);
        add("AppData", local);
        let output = |id| self.1.join("profiles").join(id).join("output");
        add(
            capture::OUTPUT,
            profile.map(output).filter(|path| path.is_dir()),
        );
        Ok(folders)
    }

    /// What a deployment put into the folder of the game, with the mod that each file is from.
    fn owned(&self) -> Result<HashMap<String, (String, Option<String>)>> {
        let deployed: Option<(bool, Option<String>)> = self
            .0
            .query_row("SELECT game,profile_id FROM deployment", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((true, profile)) = deployed else {
            return Ok(HashMap::new());
        };
        let owners = profile.map(|id| self.owners(&id)).transpose()?;
        let owners = owners.unwrap_or_default();
        let mut find = self
            .0
            .prepare("SELECT path_key,digest FROM managed_files")?;
        let files = find.query_map([], |r| {
            let key: String = r.get(0)?;
            let owner = owners.get(&key).cloned();
            Ok((key, (r.get(1)?, owner)))
        })?;
        Ok(files.collect::<rusqlite::Result<_>>()?)
    }
    /// The mod that every file of a profile comes from, by its key in the folder of the game.
    fn owners(&self, profile: &str) -> Result<HashMap<String, String>> {
        let policy = priority::read(&self.0, profile)?;
        let order = priority::resolve(&self.0, &read_rows(&self.0, profile)?, &policy.rules)?;
        let winners = Winners::read(&self.0, &self.1, &order.order, &policy)?;
        Ok(winners.in_game().owners())
    }

    fn look(&self, folders: &[Folder]) -> Result<Vec<FileChange>> {
        let owned = self.owned()?;
        let look = |folder| watch::look(&self.2, folder, &owned);
        let changes: Vec<_> = folders.iter().flat_map(look).collect();
        // Writing to a deployed file changes the library too.
        let ours = changes.iter().filter_map(|c| owned.get(&fold(&c.path)));
        let ours = ours.map(|(digest, _)| digest.clone());
        let blobs = self.1.join("blobs");
        let damaged =
            |digest: &String| preview::digest(&blobs.join(digest)).as_ref() != Some(digest);
        let damaged: Vec<_> = ours.filter(damaged).collect();
        if !damaged.is_empty() {
            let guard = library::lock(&self.1);
            let healed = guard.and_then(|_guard| self.heal(&damaged, &mut |_| true));
            // The next deployment or launch tries again.
            if let Err(failure) = healed {
                logs::error(format!("Repair: {}", failure.message));
            }
        }
        Ok(changes)
    }

    /// Finds what changed while nothing ran that Atrium started, such as an update by Steam or a
    /// file that the user deleted. Returns that as an event of its own.
    pub fn look_outside(&self, places: &Places) -> Result<Option<Event>> {
        let _looking = looking();
        // A run that still goes on, or that nobody finished, did this.
        if !self.open_runs()?.is_empty() {
            return Ok(None);
        }
        let folders = self.folders(places, None)?;
        self.outside(&folders)
    }
    fn outside(&self, folders: &[Folder]) -> Result<Option<Event>> {
        // Halfway through a deployment the files are not as they will stay. The next look sees all.
        let sql = "SELECT EXISTS(SELECT 1 FROM deployment_operation)";
        if self.0.query_row(sql, [], |r| r.get(0))? {
            return Ok(None);
        }
        let changes = self.look(folders)?;
        if changes.is_empty() {
            return Ok(None);
        }
        let details = json!({ "build": steam_build(folders) });
        let id = self
            .2
            .write(|db| events::insert(db, "outside", "Changes from outside", None, &details));
        let id = id.unwrap_or(0);
        let _tag = logs::tag(id);
        let text = format!(
            "{} files changed that Atrium did not change itself",
            changes.len()
        );
        logs::write(Level::Info, Source::Atrium, text);
        self.2.add_files(id, changes.into_iter());
        self.2.get(id).map(Some)
    }

    /// Call this right before a start. `program` is the one whose end counts, and `subject` what
    /// the user knows it as.
    pub fn begin_run(
        &self,
        game: bool,
        subject: &str,
        program: &Path,
        target: Option<&Target>,
        places: &Places,
    ) -> Result<Running> {
        // This also makes the folder, or the tool would not take it.
        let tool = target.filter(|_| !game);
        let output = tool.map(|target| self.output_for(program, target));
        let output = output.transpose()?.flatten();
        let mut folders = self.folders(places, target.map(|target| target.id.as_str()))?;
        // Some tools cannot write into the library, which is in AppData.
        let real = program.canonicalize().unwrap_or(program.to_owned());
        let outputs = tool.filter(|_| output.is_some());
        let outputs = outputs.map(|target| self.program_folder(&real, Some(&target.id)));
        let outputs = outputs.transpose()?.flatten();
        if let Some(outputs) = &outputs {
            capture::redirect(&mut folders, outputs.clone());
        }
        // A tool keeps its logs and settings beside itself. Windows has two spellings of a path, and
        // the folder of the game has the other one.
        let real = |path: &Path| path.canonicalize().unwrap_or(path.to_owned());
        let beside = program.parent().filter(|dir| dir.parent().is_some());
        let beside = beside
            .filter(|dir| !game && !folders.iter().any(|f| real(dir).starts_with(real(&f.path))));
        if let Some(path) = beside {
            folders.push(Folder {
                name: "Tool".into(),
                path: path.to_owned(),
            });
        }
        // Until the run is saved, so that no other look takes what it does for a change from outside.
        let _looking = looking();
        let open = self.open_runs()?;
        if open.is_empty() {
            self.outside(&folders)?;
        }
        if let (Some(target), Some(output)) = (tool, &output) {
            if open.iter().all(|run| run.program != program) {
                self.make_room(program, target, Path::new(output))?;
            }
            match kind_of(program) {
                Some("pandora") => self.settle_pandora(program, target, output, places)?,
                Some("bodyslide") => self.settle_bodyslide(program, target, output)?,
                _ => (),
            }
        }
        if !game && kind_of(program) == Some("nemesis") {
            self.settle_nemesis(program)?;
        }
        let name = program.file_name().unwrap_or_default();
        let mut details = json!({ "program": name.to_string_lossy(), "folder": beside });
        if game {
            let installed = self.selected_game()?;
            details["version"] = json!(installed.and_then(|game| game.runtime));
            details["build"] = json!(steam_build(&folders));
            details["skse"] = json!(self.skse_version());
        }
        if let Some(output) = output.as_deref().map(Path::new) {
            details["output"] = json!(output.file_name().map(|name| name.to_string_lossy()));
        }
        if let Some(outputs) = &outputs {
            details["outputs"] = json!(outputs);
        }
        if let Some(target) = tool {
            // Its output is out of date once that changes.
            if let Ok((kind, inputs)) = self.tool_inputs(program, &target.id) {
                details["tool"] = json!(kind);
                details["reads"] = json!(inputs);
            }
        }
        let kind = if game { "game" } else { "tool" };
        let id = self.2.write(|db| {
            db.execute(
                "INSERT INTO events(kind,subject,profile_id,revision,started,details)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    kind,
                    subject,
                    target.map(|t| &t.id),
                    target.map(|t| t.revision),
                    now(),
                    details.to_string()
                ],
            )?;
            Ok(db.last_insert_rowid())
        });
        let running = Running {
            id: id.unwrap_or(0),
            game,
            subject: subject.into(),
            program: program.to_owned(),
            processes: Vec::new(),
            hung: false,
            awaited: output.is_some(),
            logs: evidence::logs(&folders)
                .into_iter()
                .filter_map(|path| {
                    let position = Position::of(&mut File::open(&path).ok()?).ok()?;
                    Some((path, position))
                })
                .collect(),
            folders,
        };
        running.save(&self.2);
        let _tag = logs::tag(running.id);
        logs::write(Level::Info, Source::Tools, format!("Start: {subject}"));
        Ok(running)
    }

    /// Forgets a run whose program did not start.
    pub fn cancel_run(&self, running: &Running, failure: &Failure) {
        let _tag = logs::tag(running.id);
        let declined = failure.code == "DECLINED";
        let level = if declined { Level::Info } else { Level::Error };
        let text = format!("{} did not start: {}", running.subject, failure.message);
        logs::write(level, Source::Tools, text);
        let outcome = if declined { "cancelled" } else { "failed" };
        let text = format!("{}: {}", failure.code, failure.message);
        self.2.write(|db| {
            events::finish(db, running.id, outcome, Some(&text), Some(now()))?;
            db.execute("DELETE FROM running WHERE event_id=?1", [running.id])
        });
    }

    /// Runs that nobody saw the end of. Ask `atrium_run::running` whether they still go on.
    pub fn open_runs(&self) -> Result<Vec<Running>> {
        let db = self.2.db();
        let mut find = db.prepare("SELECT state FROM running ORDER BY event_id")?;
        let runs = find.query_map([], |r| r.get::<_, String>(0))?;
        let runs = runs.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(runs
            .iter()
            .filter_map(|run| serde_json::from_str(run).ok())
            .collect())
    }

    /// Records how a run ended and what it did. Without an outcome, Atrium was not there to see it.
    pub fn finish_run(&self, running: Running, outcome: Option<&Outcome>) -> Result<Event> {
        self.finish_run_telling(running, outcome, |_| ())
    }
    /// The same, but `soon` hears of a tool that went well as soon as its output is in the record.
    /// The look at all other folders comes after that, because it can take many seconds.
    pub fn finish_run_telling(
        &self,
        mut running: Running,
        outcome: Option<&Outcome>,
        soon: impl FnOnce(Event),
    ) -> Result<Event> {
        let id = running.id;
        let _tag = logs::tag(id);
        let together = self.open_runs()?;
        let together: Vec<_> = together.iter().map(|r| r.id).filter(|r| *r != id).collect();
        if let Some(outcome) = outcome {
            for process in &outcome.processes {
                if process.ended.is_some() {
                    let known = |old: &&mut Seen| {
                        old.pid == process.pid && old.started == millis(process.started)
                    };
                    if let Some(old) = running.processes.iter_mut().find(known) {
                        *old = process.into();
                    }
                }
            }
        } else {
            let log = steam_log().unwrap_or_default();
            self.steam_codes(&log, &mut running.processes);
        }

        // Until all changes are saved, so that who looks now also finds those of this run.
        // shortcut: the output waits for a look that goes on already, needs a lock for each folder
        // once people run several tools at the same time.
        let looking = looking();
        let first = self.finish_output(&running, outcome, &together);
        if let Ok(Some((_, Ended { verdict, .. }))) = &first {
            if *verdict == Verdict::Good {
                soon(self.2.get(id)?);
            }
        }
        // Also if that failed, or no deployment would ever go on. The page heard of it before.
        running.awaited = false;
        running.save(&self.2);
        let (output, end) = first?.unzip();
        let mut rest = running.folders.clone();
        rest.retain(|folder| end.is_none() || folder.name != capture::OUTPUT);
        let others = self.look(&rest)?;
        self.2.add_files(id, others.iter().cloned());
        drop(looking);

        let changes = [output.unwrap_or_default(), others].concat();
        let event = self.2.get(id)?;
        let owners = match &event.profile_id {
            Some(profile) => self.owners(profile).unwrap_or_default(),
            None => HashMap::new(),
        };
        let (mut findings, mut causes) = evidence::collect(
            &running.folders,
            &running.logs,
            &changes,
            &owners,
            event.started,
        );
        // Crash reports are about Skyrim, so they say nothing about how such a tool went.
        let end = match end {
            Some(end) => end,
            None => self.conclude(&running, outcome, event, &findings, &together)?,
        };
        if causes.is_empty() {
            causes.extend(end.code.and_then(causes::of_exit));
        }
        findings.extend(causes.iter().map(|cause| Finding {
            kind: "cause".into(),
            file: cause.file.clone().unwrap_or_default(),
            key: None,
            data: json!(cause),
            text: None,
        }));
        self.2.write(|db| {
            let tx = db.transaction()?;
            {
                let mut add = tx.prepare(
                    "INSERT INTO findings(event_id,kind,file,key,data,text) VALUES(?1,?2,?3,?4,?5,?6)",
                )?;
                for finding in &findings {
                    let text = finding.text.as_deref().map(watch::pack);
                    let data = finding.data.to_string();
                    add.execute(params![id, finding.kind, finding.file, finding.key, data, text])?;
                }
            }
            tx.execute("DELETE FROM running WHERE event_id=?1", [id])?;
            tx.commit()
        });
        let level = match end.verdict {
            Verdict::Good | Verdict::Unclear => Level::Info,
            _ => Level::Warning,
        };
        let code = end
            .code
            .map_or_else(|| "unknown".into(), |code| format!("0x{code:X}"));
        let text = format!(
            "End: {} ({:?}, exit code {code}, {} files changed)",
            running.subject,
            end.verdict,
            changes.len()
        );
        logs::write(level, Source::Tools, text);
        for cause in causes {
            logs::write(
                Level::Info,
                Source::Tools,
                format!("{:?}: {}", cause.certainty, cause.text),
            );
        }
        let event = self.2.get(id)?;
        self.note_runs(&event, true);
        Ok(event)
    }

    /// Records what a tool wrote into the folder for its output, and how it went. None if it has no
    /// such folder, or if nobody saw it end.
    fn finish_output(
        &self,
        running: &Running,
        outcome: Option<&Outcome>,
        together: &[i64],
    ) -> Result<Option<(Vec<FileChange>, Ended)>> {
        let event = self.2.get(running.id)?;
        if running.game || outcome.is_none() || !event.details.contains_key("output") {
            return Ok(None);
        }
        let output = running.folders.iter().filter(|f| f.name == capture::OUTPUT);
        // No deployment puts anything there.
        let look = |folder| watch::look(&self.2, folder, &HashMap::new());
        let changes: Vec<_> = output.flat_map(look).collect();
        self.2.add_files(running.id, changes.iter().cloned());
        let end = self.conclude(running, outcome, event, &[], together)?;
        Ok(Some((changes, end)))
    }

    /// Works out how a run went and writes that into its event.
    fn conclude(
        &self,
        running: &Running,
        outcome: Option<&Outcome>,
        event: Event,
        findings: &[Finding],
        together: &[i64],
    ) -> Result<Ended> {
        let id = running.id;
        let last = running.processes.iter().rfind(|p| p.real);
        let last = last.or(running.processes.first());
        let code = last.and_then(|process| process.code);
        let ended = match outcome {
            Some(outcome) => Some(last.and_then(|p| p.ended).unwrap_or(millis(outcome.at))),
            None => last.and_then(|p| p.ended),
        };
        let never = outcome.is_some_and(|outcome| outcome.end == End::NeverSeen);
        let seen = |kind: &str| findings.iter().any(|finding| finding.kind == kind);
        let started = last.map_or(event.started, |process| process.started);
        let lasted = ended.map(|ended| ended - started);
        let verdict = match code {
            _ if never => Verdict::NotStarted,
            _ if seen("crash") => Verdict::Crashed,
            _ if seen("freeze") => Verdict::Hung,
            // Windows could not even load it.
            Some(0xC000_0135 | 0xC000_0142 | 0xC000_007B) => Verdict::NotStarted,
            Some(FAULT..) => Verdict::Crashed,
            Some(code) if code != 0 && running.hung => Verdict::Hung,
            Some(0) if !running.game || lasted.is_some_and(|time| time >= LONG_ENOUGH) => {
                Verdict::Good
            }
            Some(code) if code != 0 && !running.game => Verdict::Failed,
            _ => Verdict::Unclear,
        };
        let mut details = event.details;
        let mut set = |name: &str, value: Value| details.insert(name.into(), value);
        set("verdict", json!(verdict));
        set("code", json!(code));
        set("meaning", json!(code.and_then(atrium_run::explain)));
        set("milliseconds", json!(lasted));
        set("processes", json!(running.processes));
        set("complete", json!(outcome.is_some_and(|o| o.complete)));
        if !together.is_empty() {
            set("together", json!(together));
        }
        self.2.write(|db| {
            let tx = db.transaction()?;
            let details = Value::Object(details).to_string();
            tx.execute(
                "UPDATE events SET details=?2 WHERE id=?1",
                params![id, details],
            )?;
            let outcome = if outcome.is_some() { "done" } else { "stopped" };
            events::finish(&tx, id, outcome, None, ended)?;
            tx.commit()
        });
        Ok(Ended { code, verdict })
    }

    /// Takes the exit codes of Skyrim from Steam's log, for a run that Atrium did not see the end
    /// of. Windows uses the numbers of processes again, so the time has to fit as well.
    fn steam_codes(&self, log: &[u8], processes: &mut [Seen]) {
        let runs = atrium_traces::steam::game_runs(log);
        for process in processes.iter_mut().filter(|process| process.real) {
            let run = runs.iter().rfind(|run| {
                // Steam writes local time, and only notices the game once that asks it something.
                let sql = "SELECT unixepoch(?1,'utc')*1000-?2 BETWEEN -1000 AND 120000";
                let args = params![run.started, process.started];
                let fits = || self.0.query_row(sql, args, |r| r.get::<_, Option<bool>>(0));
                run.pid == process.pid && fits() == Ok(Some(true))
            });
            process.code = process.code.or(run.and_then(|run| run.code));
        }
    }

    /// Writes down what the user says about a run. None goes back to what Atrium thinks.
    pub fn set_verdict(&self, id: i64, verdict: Option<Verdict>) -> Result<Event> {
        self.run(id)?;
        self.2.db().execute(
            "UPDATE events SET details=json_set(details,'$.said',json(?2)) WHERE id=?1",
            params![id, json!(verdict).to_string()],
        )?;
        let event = self.2.get(id)?;
        self.note_runs(&event, false);
        Ok(event)
    }
    fn run(&self, id: i64) -> Result<Event> {
        let event = self.2.get(id)?;
        match event.kind.as_str() {
            "game" | "tool" => Ok(event),
            _ => Err(UNKNOWN_RUN),
        }
    }

    pub fn run_report(&self, id: i64) -> Result<RunReport> {
        let event = self.run(id)?;
        let findings = self.findings(id)?;
        let (findings, causes): (Vec<_>, Vec<_>) =
            findings.into_iter().partition(|f| f.kind != "cause");
        let causes = causes.into_iter();
        let mut causes: Vec<Cause> = causes
            .filter_map(|cause| serde_json::from_value(cause.data).ok())
            .collect();

        let (last_good, same, between) = {
            let db = self.2.db();
            let find = |sql: &str, args: &[&dyn rusqlite::ToSql]| {
                let mut find = db.prepare_cached(&format!("SELECT {} {sql}", events::EVENT))?;
                let events = find.query_map(args, |r| events::event(r, 0))?;
                events.collect::<rusqlite::Result<Vec<_>>>()
            };
            let good = format!(
                "FROM events e WHERE {} AND profile_id IS ?1 AND id<?2 ORDER BY id DESC LIMIT 1",
                events::GOOD
            );
            let last_good = find(&good, &[&event.profile_id, &id])?.pop();
            let same = find(
                "FROM events e WHERE id<?1 AND id IN (
                     SELECT event_id FROM findings WHERE kind='crash' AND key IN (
                         SELECT key FROM findings WHERE event_id=?1 AND kind='crash'
                     )
                 ) ORDER BY id DESC LIMIT 100",
                &[&id],
            )?;
            let since = last_good.as_ref().map(|event| event.id);
            let between = match since {
                Some(since) => find(
                    "FROM events e WHERE id>?1 AND id<?2 AND kind IN
                     ('deploy','purge','tool','outside','recover','capture','import','remove')
                     ORDER BY id DESC LIMIT 200",
                    &[&since, &id],
                )?,
                None => Vec::new(),
            };
            (last_good, same, between)
        };
        let moment = |event: &Event| {
            Some(Moment {
                profile_id: event.profile_id.clone()?,
                event: Some(event.id),
            })
        };
        let since = last_good.as_ref().and_then(moment).zip(moment(&event));
        // The record of a profile can start later than its first run.
        let since = since.and_then(|(from, to)| self.compare_profiles(&from, &to).ok());
        if let Some(good) = &last_good {
            // The same complaint did not stop the last good run.
            let old = self.findings(good.id)?;
            let old: HashSet<_> = old.iter().filter_map(|f| f.key.as_deref()).collect();
            let known = |cause: &Cause| cause.key.as_deref().is_some_and(|key| old.contains(key));
            causes.iter_mut().for_each(|cause| cause.old = known(cause));
        }
        if let (Some(since), Some(good)) = (&since, &last_good) {
            causes::weigh(&mut causes, since, &event, good);
        }
        causes.sort_by_key(|cause| (cause.old, cause.certainty, !cause.changed));
        Ok(RunReport {
            event,
            causes,
            findings,
            same,
            last_good,
            since,
            between,
        })
    }

    pub(crate) fn findings(&self, id: i64) -> Result<Vec<Finding>> {
        let db = self.2.db();
        let mut find = db.prepare_cached(
            "SELECT kind,file,key,data FROM findings WHERE event_id=?1 ORDER BY id",
        )?;
        let findings = find.query_map([id], |r| {
            Ok(Finding {
                kind: r.get(0)?,
                file: r.get(1)?,
                key: r.get(2)?,
                data: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default(),
                text: None,
            })
        })?;
        Ok(findings.collect::<rusqlite::Result<_>>()?)
    }

    /// A crash report of a run as it was written.
    pub fn run_text(&self, id: i64, file: &str) -> Result<String> {
        let db = self.2.db();
        let sql = "SELECT text FROM findings WHERE event_id=?1 AND file=?2 AND text IS NOT NULL";
        let text = db
            .query_row(sql, params![id, file], |r| r.get::<_, Vec<u8>>(0))
            .optional()?;
        let text = text.and_then(|text| watch::unpack(&text));
        text.map(|text| crate::plugins::decode(&text))
            .ok_or(Failure::new(
                "NO_REPORT",
                "Atrium no longer has this report. It keeps the newest ones.",
            ))
    }

    /// Which settings or lines of a small text file an event changed.
    pub fn text_change(&self, id: i64, path: &str) -> Result<TextChange> {
        let changes = self.2.files(id, path, 0, 1000)?.files;
        let key = fold(path);
        let change = changes.into_iter().find(|change| fold(&change.path) == key);
        let change = change.ok_or(NO_TEXT)?;
        // A file that was not there is empty. One that nobody read or kept is unknown.
        let text = |digest: &Option<String>, missing: bool| match digest {
            Some(digest) => watch::text(&self.2, &self.1, digest).ok_or(NO_TEXT),
            None if missing => Ok(String::new()),
            None => Err(NO_TEXT),
        };
        let before = text(&change.before, change.kind == events::Happened::Added)?;
        let after = text(&change.after, change.kind == events::Happened::Removed)?;
        let refused = |failure: atrium_scan::Failure| Failure {
            code: failure.code,
            message: failure.message,
        };
        let settings = match path.to_ascii_lowercase().ends_with(".ini") {
            true => atrium_scan::settings(&before, &after).map_err(refused)?,
            false => Vec::new(),
        };
        let lines = atrium_scan::lines(&before, &after).map_err(refused)?;
        Ok(TextChange {
            settings: settings
                .iter()
                .map(|setting| SettingChange {
                    section: setting.section.into(),
                    key: setting.key.into(),
                    before: setting.before.map(Into::into),
                    after: setting.after.map(Into::into),
                })
                .collect(),
            lines: lines
                .iter()
                .filter(|line| line.before.is_none() || line.after.is_none())
                .map(|line| LineChange {
                    before: line.before,
                    after: line.after,
                    text: line.text.into(),
                })
                .collect(),
        })
    }
}

const NO_TEXT: Failure = Failure::new(
    "NO_TEXT",
    "Atrium does not have both versions of this file. It keeps settings up to 256 KB.",
);

/// How a settings file changed. Only an INI file has settings.
#[derive(Debug, PartialEq, Serialize)]
pub struct TextChange {
    pub settings: Vec<SettingChange>,
    pub lines: Vec<LineChange>,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct SettingChange {
    pub section: String,
    pub key: String,
    pub before: Option<String>,
    pub after: Option<String>,
}
/// A line with its number in the old text if it is gone, or in the new one if it was added.
#[derive(Debug, PartialEq, Serialize)]
pub struct LineChange {
    pub before: Option<u32>,
    pub after: Option<u32>,
    pub text: String,
}

/// The build of Skyrim that Steam installed, to notice an update.
fn steam_build(folders: &[Folder]) -> Option<String> {
    let game = folders.iter().find(|folder| folder.name.is_empty())?;
    let apps = game.path.parent()?.parent()?;
    let bytes = watch::read(&apps.join("appmanifest_489830.acf"), 1 << 20)?;
    atrium_traces::steam::manifest(&bytes)?.build
}

/// The end of the log in which Steam writes how Skyrim ended.
fn steam_log() -> Option<Vec<u8>> {
    let mut roots = steam_roots().into_iter();
    roots.find_map(|root| tail(&root.join("logs/gameprocess_log.txt"), 512 << 10))
}
