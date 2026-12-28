//! Reads the dumps that Crash Logger SSE writes of all threads: `freezedump-*.log` when the game
//! hangs, and `threaddump-*.log` when the player asks for one.
//!
//! Only the main thread is read. It runs the game, so it is the one that hangs.
#[cfg(test)]
mod tests;

use crate::{
    crash::{frame, of_a_mod, Frame},
    text::{add, decode, patterns, plain, some},
};
use serde::Serialize;

const MOST_FRAMES: usize = 500;
/// Milliseconds of work in each second from which on a thread was busy. Crash Logger draws the
/// line there as well.
const BUSY: u64 = 250;

patterns! {
    MAIN = r"main thread \(id (\d{1,10})\)";
    THREAD = r"^=+ THREAD (\d{1,6}) \(ID: (\d{1,10})\)(.*)$";
    WORK = r"^\s*Main thread CPU while stalled: (\d{1,9}) ms over (\d{1,9}) s(?: \((waiting|running))?";
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dump {
    /// Whether the game hung. If not, the player asked for the dump.
    pub hang: bool,
    /// Local time, as the report has it.
    pub time: Option<String>,
    /// Whether the game was starting or loading a save. None if the dump does not say.
    pub loading: Option<bool>,
    pub main_thread: Option<MainThread>,
    /// The call stack of the main thread. Older versions do not mark that thread. It is then the
    /// first one, which Windows made first.
    pub frames: Vec<Frame>,
    /// The first module on it that belongs neither to Windows nor to the game.
    pub module: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MainThread {
    /// For another thread, the graphics card or a file.
    Waiting,
    /// Busy, such as in a loop without end.
    Running,
}

/// Reads a dump. None if it is not one.
pub fn read(bytes: &[u8]) -> Option<Dump> {
    let mut dump = Dump::default();
    let mut known = false;
    let mut main = None;
    // How sure it is that the frames belong to the main thread, and whether more of them follow.
    let mut best = 0;
    let mut inside = false;
    for line in plain(bytes).split(|byte| *byte == b'\n') {
        let line = decode(line);
        if let Some(thread) = THREAD.captures(&line) {
            let sure = if thread[3].contains("[MAIN THREAD]") {
                3
            } else if main.as_deref() == Some(&thread[2]) {
                2
            } else {
                u8::from(best == 0)
            };
            inside = sure > best;
            if inside {
                best = sure;
                dump.frames.clear();
            }
            known = true;
        } else if best > 0 {
            if let Some(frame) = frame(&line, true).filter(|_| inside) {
                add(&mut dump.frames, frame, MOST_FRAMES);
            }
        } else if line.starts_with("THREAD DUMP (") || line.starts_with("FREEZE DUMP (") {
            known = true;
            dump.hang |= line.contains("Automatic");
            main = MAIN.captures(&line).map(|id| id[1].to_owned());
        } else if let Some(time) = line.strip_prefix("TIME:") {
            dump.time = some(time);
        } else if let Some(state) = line.trim_start().strip_prefix("Loading: ") {
            let signs = ["load in progress", "menu open", "still starting"];
            dump.loading = Some(signs.iter().any(|sign| state.contains(sign)));
        } else if let Some(work) = WORK.captures(&line) {
            let number = |at: usize| work[at].parse::<u64>().unwrap_or(0);
            let running = match work.get(3) {
                Some(state) => state.as_str() == "running",
                None => number(1) >= BUSY * number(2).max(1),
            };
            dump.main_thread = Some(if running {
                MainThread::Running
            } else {
                MainThread::Waiting
            });
        }
    }
    // Leftovers in memory only count if there is nothing better.
    dump.module = [true, false].into_iter().find_map(|probable| {
        let frames = dump
            .frames
            .iter()
            .filter(|frame| frame.probable == probable);
        let mut modules = frames.filter_map(|frame| frame.module.as_deref());
        modules.find(|module| of_a_mod(module)).map(str::to_owned)
    });
    known.then_some(dump)
}
