//! Reads what Steam knows about Skyrim: `logs\gameprocess_log.txt` and
//! `steamapps\appmanifest_489830.acf`.
#[cfg(test)]
mod tests;

use crate::text::{add, code, decode, kept, patterns, plain, some, time};
use serde::Serialize;
use std::collections::HashMap;

const MOST_DEPOTS: usize = 200;
/// A manifest has three levels.
const DEEPEST: usize = 16;

patterns! {
    STARTED = r"^ ?AppID 489830 adding PID (\d{1,10}) as a tracked process(.*)$";
    ENDED = r"^ ?AppID 489830 no longer tracking PID (\d{1,10}), exit code (-?\d{1,10})";
}

/// From the start of the game to its end. Steam writes local time.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRun {
    /// Windows uses it again for another program later.
    pub pid: u32,
    /// Such as `2026-12-27 15:04:05`.
    pub started: String,
    /// None if the game still runs, or if Steam was closed before it ended.
    pub ended: Option<String>,
    /// 0 if the game ended by itself, 0xC0000005 or another such number after a crash, and 1 if a
    /// crash logger wrote a report.
    pub code: Option<u32>,
}

/// Reads the end of `gameprocess_log.txt`, which grows for years: 512 KB of it are enough. Other
/// programs that Steam starts for Skyrim, such as the SKSE loader, are left out.
pub fn game_runs(bytes: &[u8]) -> Vec<GameRun> {
    let mut runs: Vec<GameRun> = Vec::new();
    // Which run a process belongs to. The number can already be that of another program.
    let mut running: HashMap<u32, usize> = HashMap::new();
    for line in plain(bytes).split(|byte| *byte == b'\n') {
        let line = decode(line);
        let Some((time, line)) = time(&line) else {
            continue;
        };
        if let Some(start) = STARTED.captures(line) {
            let Ok(pid) = start[1].parse() else {
                continue;
            };
            running.remove(&pid);
            if is_game(&start[2]) {
                running.insert(pid, runs.len());
                runs.push(GameRun {
                    pid,
                    started: time.to_string(),
                    ended: None,
                    code: None,
                });
            }
        } else if let Some(end) = ENDED.captures(line) {
            let run = end[1].parse().ok().and_then(|pid| running.remove(&pid));
            if let Some(run) = run {
                runs[run].ended = Some(time.to_string());
                runs[run].code = code(&end[2]);
            }
        }
    }
    runs
}
/// Whether a command line starts Skyrim itself. Others can name it as an argument. Steam writes
/// `""C:\Games\SkyrimSE.exe" -argument"`, or `"C:\Games\SkyrimSE.exe -argument"`.
fn is_game(command: &str) -> bool {
    let command = command.trim_start_matches([' ', '"']);
    let command = command
        .split('"')
        .next()
        .unwrap_or(command)
        .to_ascii_lowercase();
    let program = command.split(".exe").next().unwrap_or(&command);
    program.rsplit(['\\', '/']).next() == Some("skyrimse")
}

#[derive(Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// Changes with every update.
    pub build: Option<String>,
    /// Seconds since 1970, UTC.
    pub updated: Option<i64>,
    /// 4 if the game is complete and up to date. Anything else means that Steam has work to do.
    pub state: Option<u32>,
    pub depots: Vec<Depot>,
}
/// A part of the game.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Depot {
    pub id: String,
    /// Names the list of its files: `depotcache\<id>_<manifest>.manifest`.
    pub manifest: String,
}

/// Reads `appmanifest_489830.acf`. None if it is not one.
pub fn manifest(bytes: &[u8]) -> Option<Manifest> {
    let bytes = plain(bytes);
    let text = String::from_utf8_lossy(&bytes);
    let mut manifest = Manifest::default();
    let mut path: Vec<String> = Vec::new();
    let mut key: Option<String> = None;
    let mut known = false;
    let mut rest = &*text;
    while let Some(start) = rest.find(['"', '{', '}']) {
        let (mark, after) = rest[start..].split_at(1);
        rest = after;
        match mark {
            "{" if path.len() == DEEPEST => return None,
            "{" => path.push(key.take().unwrap_or_default()),
            "}" => {
                path.pop();
                key = None;
            }
            _ => {
                let (word, after) = quoted(rest);
                rest = after;
                let Some(name) = key.take() else {
                    // Valve reads keys in any case.
                    key = Some(word.to_ascii_lowercase());
                    continue;
                };
                let folders: Vec<&str> = path.iter().map(String::as_str).collect();
                match (&folders[..], name.as_str()) {
                    (["appstate"], "buildid") => manifest.build = some(&word),
                    (["appstate"], "lastupdated") => manifest.updated = word.parse().ok(),
                    (["appstate"], "stateflags") => manifest.state = word.parse().ok(),
                    (["appstate"], "appid") => known = word == "489830",
                    (["appstate", "installeddepots", depot], "manifest") => {
                        let depot = Depot {
                            id: kept(depot),
                            manifest: kept(&word),
                        };
                        add(&mut manifest.depots, depot, MOST_DEPOTS);
                    }
                    _ => {}
                }
            }
        }
    }
    known.then_some(manifest)
}
/// Reads up to the closing quote. A quote or backslash in the text has a backslash in front.
fn quoted(text: &str) -> (String, &str) {
    let mut word = String::new();
    let mut letters = text.char_indices();
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return (word, &text[at + 1..]),
            '\\' => word.extend(letters.next().map(|(_, letter)| letter)),
            _ => word.push(letter),
        }
    }
    (word, "")
}
