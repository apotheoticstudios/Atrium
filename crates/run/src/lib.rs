//! Starts a program, follows it until the game or tool has really ended, and says how it ended.
//!
//! The process that Atrium starts is often not the one that matters. SKSE's loader starts Skyrim
//! and ends at once, and Steam may end the game to start it again itself. So a run is a group of
//! processes, and the caller says which program counts.
//!
//! Nothing here ever ends a program. When Atrium quits, the game goes on.
#[cfg(not(windows))]
#[path = "unix.rs"]
mod sys;
#[cfg(windows)]
#[path = "windows.rs"]
mod sys;
#[cfg(test)]
mod tests;

use std::{
    collections::BTreeSet,
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};

/// How often to look at the processes of a run. Windows reports a new one at once.
const PASS: Duration = Duration::from_millis(250);
/// How often to search the whole PC for the real program, or to look at its windows.
const SEARCH: Duration = Duration::from_secs(1);
/// A game that Steam starts again itself ends within this time.
const SHORT: Duration = Duration::from_secs(5);
/// How long to wait for the real program after its loader ended, or for Steam to start it again.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 60 });
/// Tools can start thousands of helpers. From here on, those that ended leave the list.
const LISTED: usize = if cfg!(test) { 10 } else { 1000 };

/// What to start, and whose end counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Start {
    /// An absolute path.
    pub program: PathBuf,
    /// One text, exactly as in a Windows shortcut. Windows gets it as it is.
    pub arguments: String,
    pub folder: PathBuf,
    /// Added to the environment of Atrium. A program that needs administrator rights does not get
    /// them, because Windows starts it.
    pub environment: Vec<(String, String)>,
    /// The program whose end counts, such as SkyrimSE.exe for SKSE's loader. Without it, the run
    /// lasts until everything that the program started has ended.
    pub real: Option<PathBuf>,
    /// The window (HWND) in front of which Windows asks for administrator rights.
    pub window: Option<isize>,
}

/// How Atrium knows a process, and so what it can say about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Started by the run. Atrium sees everything that it starts in turn.
    Run,
    /// Started by the run as administrator. What it starts in turn stays unknown.
    Administrator,
    /// The real program, started by something else such as Steam, and found by its path.
    Found,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    /// Windows uses these numbers again. Only together with `started` they mean one process.
    pub pid: u32,
    pub path: PathBuf,
    pub started: SystemTime,
    pub ended: Option<SystemTime>,
    /// The exit code. Missing while the process runs, and where the system does not tell it.
    pub code: Option<u32>,
    /// Whether this is the program whose end counts, not a loader or a helper.
    pub real: bool,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The first one is the program itself.
    Started(Process),
    Ended(Process),
    /// Whether the window of the real program stopped responding. A game with many mods also does
    /// that for a while when it loads.
    Hung(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// The process that counts, with its exit code: the last one of the real program, or the
    /// program itself.
    Ended(Process),
    /// The program ended, and the real one never appeared.
    NeverSeen,
    /// The caller stopped waiting.
    Released,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub end: End,
    pub at: SystemTime,
    /// All processes of the run, oldest first. Those without an end still run.
    pub processes: Vec<Process>,
    /// False if there may have been more processes, or if the waiting stopped early.
    pub complete: bool,
}

/// Why a program did not start. The code is `DECLINED` if the user refused administrator rights,
/// which is not a fault, and else `START`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: &'static str,
    pub message: &'static str,
    /// The error number of the system, for the log.
    pub os: Option<i32>,
}
impl Failure {
    const fn new(message: &'static str) -> Self {
        Self {
            code: "START",
            message,
            os: None,
        }
    }
}
const GONE: Failure =
    Failure::new("This program was not found. Check that it is still installed, then try again.");
const NO_FOLDER: Failure = Failure::new(
    "This program cannot start in its folder. The folder is gone, or its path is too long. Check the folder, then try again.",
);
const BAD_TEXT: Failure = Failure::new(
    "The arguments contain a character that no program accepts. Type them again, then try again.",
);

/// A started program. Dropping this only ends the watching.
pub struct Run {
    group: sys::Group,
    real: Option<PathBuf>,
    /// The program itself first. Each process has a handle for as long as it runs.
    seen: Vec<(Process, Option<sys::Handle>)>,
    complete: bool,
}

/// Starts a program. This blocks while Windows asks the user for administrator rights.
pub fn start(start: &Start) -> Result<Run, Failure> {
    let environment = start
        .environment
        .iter()
        .flat_map(|(name, value)| [name, value]);
    // The system would take only the part before a NUL.
    if environment
        .chain([&start.arguments])
        .any(|text| text.contains('\0'))
    {
        return Err(BAD_TEXT);
    }
    if !start.program.is_absolute() || !start.program.exists() {
        return Err(GONE);
    }
    if !start.folder.is_dir() {
        return Err(NO_FOLDER);
    }
    let (group, mut process, handle) = sys::start(start)?;
    process.real = start
        .real
        .as_deref()
        .is_none_or(|real| same(real, &process.path));
    Ok(Run {
        complete: group.sees_all() && process.source == Source::Run,
        group,
        real: start.real.clone(),
        seen: vec![(process, Some(handle))],
    })
}

/// Follows this very process again after a restart of Atrium, unless it is gone. Windows tells how a
/// process ended to whoever opened it before. `started` is exact to the millisecond.
pub fn rejoin(program: &Path, pid: u32, started: SystemTime) -> Option<Run> {
    let group = sys::Group::default();
    let (mut process, handle) = group.open(pid)?;
    // Windows uses the numbers again. Other systems do not say here when a process started.
    let late = process.started.duration_since(started);
    let other = cfg!(windows) && !late.is_ok_and(|late| late < Duration::from_millis(1));
    if other || !same(program, &process.path) {
        return None;
    }
    process.real = true;
    Some(Run {
        group,
        real: Some(program.to_owned()),
        seen: vec![(process, Some(handle))],
        complete: false,
    })
}

impl Run {
    /// Blocks until the run is over, so it belongs on a thread of its own. `report` hears of
    /// everything at once. The outcome of a game that ended within seconds comes a minute later,
    /// because Steam may be about to start it again. Setting `release` ends the waiting within a
    /// moment and leaves all programs alone.
    pub fn follow(mut self, release: &AtomicBool, mut report: impl FnMut(Event)) -> Outcome {
        report(Event::Started(self.seen[0].0.clone()));
        let mut hung = false;
        let mut search = Instant::now();
        // The number of every process that the group told about.
        let mut told = BTreeSet::new();
        let (end, at) = loop {
            if release.load(Ordering::Relaxed) {
                self.complete = false;
                break (End::Released, SystemTime::now());
            }
            // Ends come first. Then the news holds everything that a process started before it.
            let mut wait = PASS;
            for (process, handle) in &mut self.seen {
                let Some((at, code)) = handle.as_mut().and_then(sys::Handle::ended) else {
                    continue;
                };
                (process.ended, process.code, *handle) = (Some(at), code, None);
                report(Event::Ended(process.clone()));
                wait = Duration::ZERO;
            }
            let mut pids = self.group.news(wait);
            told.extend(&pids);
            if Instant::now() >= search {
                search = Instant::now() + SEARCH;
                let real = self.seen.iter_mut().filter(|(process, _)| process.real);
                let hangs = real.filter_map(|(_, handle)| Some(handle.as_mut()?.hung()));
                match (hangs.reduce(|one, other| one | other), &self.real) {
                    (None, Some(real)) => pids.extend(sys::named(real)),
                    (Some(now), _) if now != hung => {
                        hung = now;
                        report(Event::Hung(now));
                    }
                    _ => {}
                }
            }
            for pid in pids {
                if let Some(process) = self.meet(pid) {
                    report(Event::Started(process));
                }
            }
            let seen: Vec<_> = self.seen.iter().map(|(process, _)| process).collect();
            if let Some(over) = verdict(&seen, self.real.is_some(), SystemTime::now()) {
                break over;
            }
        };
        let processes: Vec<_> = self.seen.into_iter().map(|(process, _)| process).collect();
        // Some end before Atrium can look at them, and Windows protects others.
        let listed = processes.iter().map(|process| process.pid).collect();
        Outcome {
            end,
            at,
            complete: self.complete && told.is_subset(&listed),
            processes,
        }
    }

    /// Adds a process to the run, unless it is known already or does not belong there.
    fn meet(&mut self, pid: u32) -> Option<Process> {
        let known = || self.seen.iter().filter(|(old, _)| old.pid == pid);
        if known().any(|(_, handle)| handle.is_some()) {
            return None;
        }
        let (mut process, handle) = self.group.open(pid)?;
        if known().any(|(old, _)| old.started == process.started) {
            return None;
        }
        process.real = self
            .real
            .as_deref()
            .is_some_and(|real| same(real, &process.path));
        if process.source == Source::Found {
            // One that ran before is not ours. Neither is one that got the number of a helper.
            if !process.real || process.started < self.seen[0].0.started {
                return None;
            }
            self.complete = false;
        }
        if self.seen.len() >= LISTED {
            let first = self.seen.remove(0);
            self.seen
                .retain(|(old, handle)| old.real || handle.is_some());
            self.seen.insert(0, first);
            self.complete = false;
        }
        self.seen.push((process.clone(), Some(handle)));
        Some(process)
    }
}

/// How and when a run ended, or nothing while it goes on. `seen` starts with the program itself.
/// With `for_real`, only the real program counts.
fn verdict(seen: &[&Process], for_real: bool, now: SystemTime) -> Option<(End, SystemTime)> {
    let first = seen[0];
    if !for_real {
        let ends: Option<Vec<_>> = seen.iter().map(|process| process.ended).collect();
        return Some((End::Ended(first.clone()), ends?.into_iter().max()?));
    }
    let long_ago = |at: SystemTime| now.duration_since(at).unwrap_or_default() >= PATIENCE;
    let real = || seen.iter().filter(|process| process.real);
    let Some(last) = real().next_back() else {
        // A loader that failed starts nothing any more.
        let ended = first.ended?;
        let failed = first.code.is_some_and(|code| code != 0);
        return (failed || long_ago(ended)).then_some((End::NeverSeen, ended));
    };
    if real().any(|process| process.ended.is_none()) {
        return None;
    }
    let ended = last.ended?;
    let lived = ended.duration_since(last.started).unwrap_or_default();
    (lived >= SHORT || long_ago(ended)).then(|| (End::Ended((*last).clone()), ended))
}

/// Whether both paths lead to the same file. Links and old 8.3 names give it more than one path.
fn same(one: &Path, other: &Path) -> bool {
    if one.file_name().map(lower) != other.file_name().map(lower) {
        return false;
    }
    match (one.canonicalize(), other.canonicalize()) {
        (Ok(one), Ok(other)) => one == other,
        // Some RAM disks cannot resolve a path.
        _ => lower(one.as_os_str()) == lower(other.as_os_str()),
    }
}

/// Windows does not tell upper and lower case apart in names.
fn lower(name: &OsStr) -> String {
    name.to_string_lossy().to_lowercase()
}

/// Whether this program is running right now, no matter who started it.
pub fn running(program: &Path) -> bool {
    since(program).is_some()
}
/// When this program started, if it is running right now. The first one counts if there are more.
/// If the system does not tell, it is long ago.
pub fn since(program: &Path) -> Option<SystemTime> {
    sys::since(program)
}

/// What a well-known exit code means, to be read after the name of the program.
pub fn explain(code: u32) -> Option<&'static str> {
    Some(match code {
        0 => "It ended normally.",
        1 => "It stopped because of an error, or somebody ended it in Task Manager. Crash Logger also ends the game this way after a crash.",
        0x4001_0004 => "It was ended from outside, for example by Task Manager or when Windows shut down.",
        0xC000_0005 => "It crashed because it used memory that is not its own. Most crashes look like this, so only a crash report shows the cause.",
        0xC000_0017 => "It ran out of memory. Close other programs and let Windows choose the size of the page file.",
        0xC000_007B => "It could not start because one of its DLL files is damaged, or mixes up 32-bit and 64-bit.",
        0xC000_00FD => "It crashed because something in it called itself without end (stack overflow).",
        0xC000_0135 => "It could not start because a DLL file is missing, often one from Microsoft's Visual C++ Redistributable.",
        0xC000_013A => "It was closed from outside, for example together with its console window.",
        0xC000_0142 => "It could not start because one of its DLL files failed to load.",
        0xC000_0374 => "It crashed because something had damaged its memory (heap corruption).",
        0xC000_0409 => "It stopped itself because it found a serious error in its own data.",
        _ => return None,
    })
}
