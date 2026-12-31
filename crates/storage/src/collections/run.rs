//! The installations that go on right now. This only decides what happens next. Whoever has the
//! downloads and the threads does that, and says how it went.
//!
//! Nothing here has to survive a restart: the library knows what is installed and what the user
//! wants, and `RunAction::Continue` makes the rest again.
use super::{Install, Plan, State};
use crate::{Failure, Result, Store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Downloads of one collection that are open at once. Each change of one tells the page about all.
const MOST_OPEN: usize = 10;
/// Mods that are unpacked or wait for the library at once.
const AT_ONCE: usize = 8;
/// What keeps every other mod from arriving as well.
const GENERAL: [&str; 10] = [
    "OFFLINE",
    "SERVER_DOWN",
    "LIMIT_REACHED",
    "NO_KEY",
    "INVALID_KEY",
    "KEY_REFUSED",
    "PREMIUM_NEEDED",
    "DISK_FULL",
    "DATABASE_LOCKED",
    "DAMAGED_DATABASE",
];
/// Without Premium, these only mean that the website has to give another link.
const NEW_LINK: [&str; 4] = ["PREMIUM_NEEDED", "LINK_EXPIRED", "LINK_REFUSED", "STOPPED"];

#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RunAction {
    Status,
    Start {
        plan: Plan,
    },
    /// Goes on, and tries everything again that failed or only the mod at this position.
    Continue {
        id: i64,
        position: Option<usize>,
    },
    Pause {
        id: i64,
    },
    /// Forgets the plan and its downloads. What is installed stays.
    Cancel {
        id: i64,
    },
    /// Leaves out a mod, or takes it back.
    Choose {
        id: i64,
        position: usize,
        wanted: bool,
    },
}

/// A file on Nexus Mods.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Wanted {
    File { mod_id: u32, file_id: u32 },
    Collection { slug: String, revision: u32 },
}
impl Wanted {
    pub fn collection(slug: &str, revision: u32) -> Self {
        let slug = slug.to_lowercase();
        Self::Collection { slug, revision }
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct Load {
    pub wanted: Wanted,
    pub state: LoadState,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LoadState {
    Going,
    Paused,
    Failed(Problem),
    Cancelled,
    /// The file is complete.
    Here,
}
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Problem {
    pub code: String,
    pub message: String,
}
impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        Self {
            code: failure.code.into(),
            message: failure.message.into(),
        }
    }
}

/// What somebody has to do now. `Runs::done` wants to know how the first two went.
#[derive(Debug, PartialEq, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Job {
    /// Installs a mod from its download, or without one from what the library has.
    Install {
        id: i64,
        collection: String,
        position: usize,
        file: Option<Wanted>,
    },
    /// Begins a download or goes on with it. Without a position, it is the collection itself.
    Fetch {
        id: i64,
        position: Option<usize>,
        file: Wanted,
    },
    Hold {
        file: Wanted,
    },
    /// Cancels a download and deletes its file.
    Drop {
        file: Wanted,
    },
}

/// How far an installation is.
#[derive(Debug, Serialize)]
pub struct RunState {
    pub id: i64,
    pub mode: Mode,
    /// The positions of the mods that are installed, of those that are at work, and of those that
    /// failed, each with the reason.
    pub done: Vec<usize>,
    pub busy: Vec<usize>,
    pub errors: Vec<(usize, String)>,
    /// Why it stopped by itself.
    pub problem: Option<Problem>,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Running,
    Paused,
    /// All that can be installed is. `Store::finish_install` comes next.
    Settled,
    Over,
    /// Only here until the last thread is done.
    Cancelled,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Runs(Vec<Run>);
#[derive(Deserialize, Serialize)]
struct Run {
    plan: i64,
    page: Option<(String, u32)>,
    collection: Option<String>,
    mode: Mode,
    /// Whether its downloads still have to stop.
    halt: bool,
    parts: Vec<Part>,
    /// The positions in the order in which they are installed.
    order: Vec<usize>,
    busy: BTreeSet<usize>,
    errors: BTreeMap<usize, String>,
    /// Those whose download goes on although it stopped before. None is the collection itself.
    again: BTreeSet<Option<usize>>,
    problem: Option<Problem>,
}
#[derive(Deserialize, Serialize)]
struct Part {
    wanted: bool,
    installed: bool,
    /// The library or the collection has it.
    ready: bool,
    file: Option<(u32, u32)>,
    phase: u32,
}
impl Part {
    fn is_open(&self) -> bool {
        self.wanted && !self.installed
    }
}
fn file((mod_id, file_id): (u32, u32)) -> Wanted {
    Wanted::File { mod_id, file_id }
}

type Loads<'a> = HashMap<&'a Wanted, &'a LoadState>;

impl Run {
    fn new(plan: Install) -> Self {
        Self {
            plan: plan.id,
            page: plan.slug.zip(plan.revision),
            collection: plan.collection,
            mode: Mode::Paused,
            halt: false,
            parts: Vec::new(),
            order: Vec::new(),
            busy: BTreeSet::new(),
            errors: BTreeMap::new(),
            again: BTreeSet::new(),
            problem: None,
        }
    }

    /// Asks the library what is installed and what the user wants.
    fn read(&mut self, store: &Store) -> Result<()> {
        self.collection = store.install_plan(self.plan)?.collection;
        let Some(id) = &self.collection else {
            return Ok(());
        };
        let parts = store.collection(id)?.into_iter().map(|member| Part {
            wanted: member.wanted,
            installed: member.state == State::Installed,
            ready: member.state == State::Ready,
            file: member.file(),
            phase: member.phase,
        });
        self.parts = parts.collect();
        self.order = (0..self.parts.len()).collect();
        self.order.sort_by_key(|&at| self.parts[at].phase);
        let parts = &self.parts;
        self.errors.retain(|&at, _| parts[at].is_open());
        Ok(())
    }

    fn go_on(&mut self, store: &Store, position: Option<usize>) -> Result<()> {
        self.read(store)?;
        store.reopen_install(self.plan)?;
        match position {
            Some(at) => {
                self.errors.remove(&at);
                self.again.insert(Some(at));
            }
            None => {
                self.errors.clear();
                self.again = (0..self.parts.len()).map(Some).collect();
                self.again.insert(None);
            }
        }
        self.mode = Mode::Running;
        self.problem = None;
        Ok(())
    }

    fn stop(&mut self, problem: impl Into<Problem>) {
        self.mode = Mode::Paused;
        self.halt = true;
        self.problem = Some(problem.into());
    }

    fn own_page(&self) -> Option<Wanted> {
        let (slug, revision) = self.page.as_ref()?;
        Some(Wanted::collection(slug, *revision))
    }

    /// Ends with the reason if all of it has to stop.
    fn next(
        &mut self,
        store: &Store,
        loads: &Loads<'_>,
        premium: Option<bool>,
        jobs: &mut Vec<Job>,
    ) -> std::result::Result<(), Problem> {
        if self.collection.is_none() {
            self.read(store)?;
        }
        let Some(collection) = self.collection.clone() else {
            let page = self.own_page().ok_or(super::GONE)?;
            let load = loads.get(&page).copied();
            // One that is complete is about to be added, unless it stayed behind earlier.
            if !matches!(load, Some(LoadState::Going)) {
                self.fetch(None, page, load, premium, &mut 0, jobs)?;
            }
            return Ok(());
        };
        let files = self.parts.iter().filter(|part| part.is_open());
        let files = files.filter_map(|part| part.file).map(file);
        let going = files.filter(|file| matches!(loads.get(file), Some(LoadState::Going)));
        let mut open = going.count();
        let mut phase = None;
        for at in self.order.clone() {
            let part = &self.parts[at];
            if !part.is_open() || self.errors.contains_key(&at) {
                continue;
            }
            let own = part.phase;
            let mut from = None;
            let busy = self.busy.contains(&at);
            let mut here = part.ready;
            if !busy && !here {
                // The user has to get the others, and nothing waits for that.
                let Some(wanted) = part.file.map(file) else {
                    continue;
                };
                match loads.get(&wanted).copied() {
                    Some(LoadState::Here) => {
                        here = true;
                        from = Some(wanted);
                    }
                    Some(LoadState::Going) => (),
                    load => self.fetch(Some(at), wanted, load, premium, &mut open, jobs)?,
                }
                if self.errors.contains_key(&at) {
                    continue;
                }
            }
            // An installer can look for the files of mods from an earlier phase.
            let phase = *phase.get_or_insert(own);
            // A download leaves once a mod came from it. After that, the library has the archive.
            let taken = |other: &usize| self.parts[*other].file == self.parts[at].file;
            let shared = from.is_some() && self.busy.iter().any(taken);
            if here && !busy && !shared && own == phase && self.busy.len() < AT_ONCE {
                self.busy.insert(at);
                jobs.push(Job::Install {
                    id: self.plan,
                    collection: collection.clone(),
                    position: at,
                    file: from,
                });
            }
        }
        if phase.is_none() {
            self.mode = Mode::Settled;
        }
        Ok(())
    }

    /// Decides about a file that is neither here nor on its way.
    fn fetch(
        &mut self,
        at: Option<usize>,
        file: Wanted,
        load: Option<&LoadState>,
        premium: Option<bool>,
        open: &mut usize,
        jobs: &mut Vec<Job>,
    ) -> std::result::Result<(), Problem> {
        let again = self.again.contains(&at);
        // Without Premium, only the website can begin the download of a mod.
        let by_hand = at.is_some() && premium == Some(false);
        match load {
            Some(LoadState::Failed(why)) if by_hand && NEW_LINK.contains(&why.code.as_str()) => {
                return Ok(())
            }
            Some(LoadState::Failed(why)) if !again => {
                return match at {
                    Some(at) if !GENERAL.contains(&why.code.as_str()) => {
                        self.errors.insert(at, why.message.clone());
                        Ok(())
                    }
                    _ => Err(why.clone()),
                }
            }
            Some(LoadState::Cancelled) if !again && !by_hand => {
                let message = "You cancelled this download.";
                return match at {
                    Some(at) => {
                        self.errors.insert(at, message.into());
                        Ok(())
                    }
                    None => Err(Failure::new("CANCELLED", message).into()),
                };
            }
            // The user stopped it on the page of downloads, or it waits to be added.
            Some(LoadState::Paused | LoadState::Here) if !again => return Ok(()),
            None | Some(LoadState::Cancelled) if by_hand => return Ok(()),
            _ => (),
        }
        if premium.is_none() {
            return Err(Failure::new(
                "NO_KEY",
                "Sign in to Nexus Mods in Settings, then continue.",
            )
            .into());
        }
        if *open < MOST_OPEN {
            *open += 1;
            self.again.remove(&at);
            jobs.push(Job::Fetch {
                id: self.plan,
                position: at,
                file,
            });
        }
        Ok(())
    }

    /// The downloads that are only for this.
    fn halt(&mut self, loads: &Loads<'_>, jobs: &mut Vec<Job>) {
        self.halt = false;
        let files = self.parts.iter().filter(|part| part.is_open());
        let files = files.filter_map(|part| part.file).map(file);
        let page = self.own_page().filter(|_| self.collection.is_none());
        for file in files.chain(page) {
            // shortcut: another collection that waits for the same file has to be continued.
            match loads.get(&file) {
                Some(LoadState::Going) if self.mode != Mode::Cancelled => {
                    jobs.push(Job::Hold { file })
                }
                Some(LoadState::Cancelled) | None => (),
                Some(_) if self.mode == Mode::Cancelled => jobs.push(Job::Drop { file }),
                Some(_) => (),
            }
        }
    }
}

impl Runs {
    pub const fn new() -> Self {
        Self(Vec::new())
    }

    fn find(&mut self, plan: i64) -> Option<&mut Run> {
        self.0.iter_mut().find(|run| run.plan == plan)
    }
    /// After a restart, an installation is not here until somebody asks for it.
    fn open(&mut self, store: &Store, plan: i64) -> Result<&mut Run> {
        let at = match self.0.iter().position(|run| run.plan == plan) {
            Some(at) => at,
            None => {
                let mut run = Run::new(store.install_plan(plan)?);
                run.read(store)?;
                self.0.push(run);
                self.0.len() - 1
            }
        };
        Ok(&mut self.0[at])
    }

    pub fn act(&mut self, store: &mut Store, action: RunAction) -> Result<()> {
        match action {
            RunAction::Status => (),
            RunAction::Start { plan } => {
                let id = store.plan_install(plan)?;
                // This one can take the place of another.
                let known: BTreeSet<_> = store.installs()?.iter().map(|plan| plan.id).collect();
                self.0.retain(|run| known.contains(&run.plan));
                self.open(store, id)?.go_on(store, None)?;
            }
            RunAction::Continue { id, position } => {
                self.open(store, id)?.go_on(store, position)?;
            }
            RunAction::Pause { id } => {
                let run = self.open(store, id)?;
                run.mode = Mode::Paused;
                run.halt = true;
            }
            RunAction::Cancel { id } => {
                let run = self.open(store, id)?;
                run.mode = Mode::Cancelled;
                run.halt = true;
                store.drop_install(id)?;
            }
            RunAction::Choose {
                id,
                position,
                wanted,
            } => {
                store.leave_out(id, position, !wanted)?;
                let over = store.install_plan(id)?.over;
                let run = self.open(store, id)?;
                if over || run.mode != Mode::Paused {
                    run.go_on(store, Some(position))?;
                } else {
                    run.read(store)?;
                }
            }
        }
        Ok(())
    }

    /// What to do now. `premium` is None if nobody is signed in.
    pub fn next(&mut self, store: &Store, loads: &[Load], premium: Option<bool>) -> Vec<Job> {
        let loads = loads.iter().map(|load| (&load.wanted, &load.state));
        let loads: Loads<'_> = loads.collect();
        let mut jobs = Vec::new();
        for run in &mut self.0 {
            if run.mode == Mode::Running {
                if let Err(problem) = run.next(store, &loads, premium, &mut jobs) {
                    // None of them began yet.
                    jobs.retain(|job| match job {
                        Job::Install { id, position, .. } if *id == run.plan => {
                            run.busy.remove(position);
                            false
                        }
                        Job::Fetch { id, .. } => *id != run.plan,
                        _ => true,
                    });
                    run.stop(problem);
                }
            }
            // A file that somebody still reads cannot be deleted everywhere.
            if run.halt && (run.mode != Mode::Cancelled || run.busy.is_empty()) {
                run.halt(&loads, &mut jobs);
            }
        }
        let ends = |run: &Run| run.mode == Mode::Cancelled && run.busy.is_empty();
        self.0.retain(|run| !ends(run));
        jobs
    }

    /// Says how a job went. Without a position, it was about the collection itself.
    pub fn done(&mut self, id: i64, position: Option<usize>, result: Result<()>) {
        let Some(run) = self.find(id) else { return };
        let at = position.filter(|&at| at < run.parts.len());
        let was_busy = at.is_some_and(|at| run.busy.remove(&at));
        let Err(failure) = result else {
            if let Some(at) = at.filter(|_| was_busy) {
                run.parts[at].installed = true;
                let file = run.parts[at].file;
                let parts = self.0.iter_mut().flat_map(|run| &mut run.parts);
                parts
                    .filter(|part| file.is_some() && part.file == file)
                    .for_each(|part| part.ready = true);
            }
            return;
        };
        match (failure.code, at) {
            // The pause itself ends what is at work.
            ("CANCELLED", _) => (),
            // The library only seemed to have it.
            ("NOT_DOWNLOADED", Some(at)) if run.parts[at].file.is_some() => {
                run.parts[at].ready = false;
            }
            // An earlier try is still ending.
            ("STILL_STOPPING", at) => drop(run.again.insert(at)),
            (code, Some(at)) if !GENERAL.contains(&code) => {
                run.errors.insert(at, failure.message.into());
            }
            _ if run.mode == Mode::Running => run.stop(failure),
            _ => (),
        }
    }

    /// Says how the archive of a collection was added, for all that wait for it.
    pub fn added(&mut self, slug: &str, revision: u32, result: Result<()>) {
        let page = Some(Wanted::collection(slug, revision));
        let Err(failure) = result else { return };
        for run in &mut self.0 {
            let waits = run.mode == Mode::Running && run.collection.is_none();
            if waits && run.own_page() == page {
                run.stop(failure.clone());
            }
        }
    }

    /// Says whether `Store::finish_install` worked.
    pub fn finished(&mut self, id: i64, result: Result<()>) {
        if let Some(run) = self.find(id).filter(|run| run.mode == Mode::Settled) {
            match result {
                Ok(()) => run.mode = Mode::Over,
                Err(failure) => run.stop(failure),
            }
        }
    }

    /// Whether an installation waits for this file, also one that is paused.
    pub fn awaits(&self, store: &Store, mod_id: u32, file_id: u32) -> Result<bool> {
        let wanted = |part: &Part| part.is_open() && part.file == Some((mod_id, file_id));
        let open = |run: &&Run| matches!(run.mode, Mode::Running | Mode::Paused);
        let live = self.0.iter().filter(open);
        Ok(live.flat_map(|run| &run.parts).any(wanted) || store.plan_awaits((mod_id, file_id))?)
    }

    /// Whether anything has to be done or stopped.
    pub fn is_idle(&self) -> bool {
        !self
            .0
            .iter()
            .any(|run| run.mode == Mode::Running || run.halt)
    }

    pub fn state(&self) -> Vec<RunState> {
        let shown = self.0.iter().filter(|run| run.mode != Mode::Cancelled);
        let state = |run: &Run| {
            let done = |&at: &usize| run.parts[at].wanted && run.parts[at].installed;
            RunState {
                id: run.plan,
                mode: run.mode,
                done: (0..run.parts.len()).filter(done).collect(),
                busy: run.busy.iter().copied().collect(),
                errors: run
                    .errors
                    .iter()
                    .map(|(at, why)| (*at, why.clone()))
                    .collect(),
                problem: run.problem.clone(),
            }
        };
        shown.map(state).collect()
    }
}
